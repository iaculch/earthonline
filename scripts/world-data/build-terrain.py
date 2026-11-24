#!/usr/bin/env python3
"""Build a city's elevation grid and land-cover raster from its pinned
rasters and its built city file.

    python3 -I scripts/world-data/build-terrain.py --city sydney
    python3 -I scripts/world-data/build-terrain.py --city sydney --only land-cover

Writes public/data/<id>/<id>-elevation.bin.gz and <id>-land-cover.bin.gz in
the containers the engine reads (`ElevationGrid`, `LandCover` in
native/eo-data/src/lib.rs), each with a NOTICE beside it. Run build-city.py
first: the land rings that say which cell is land and which is sea are read
from the built city file, the same rings the engine reads.

Every raw input is checked against the sources lock before it is read. The
build reads no clock: the same inputs give the same bytes. A fuller report of
each run goes to the git-ignored external/world-data/<id>/work/.

--local-ground writes a second elevation grid whose land heights come from the
bathymetry compilation's own land cells. That file is NOT tracked: it goes
to the git-ignored external/world-data/<id>/local/ and must never be
committed (see the city's README, 'Elevation').

Standard library only. Run with -I: raw inputs are untrusted data.
"""
import argparse
import gzip
import json
import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from eo_citydata import common, osm, shoreline, terrain, tiff  # noqa: E402

NODE_MARGIN_M = 500.0  # as build-city.py: the same region, so the same work cache
WORLDCOVER_TREE = 10   # ESA WorldCover class code: tree cover
AHD = ("Australian Height Datum (AHD): its zero is mean sea level for 1966-1968 at thirty tide gauges round the "
       "mainland coast (Geoscience Australia, 'Australian Height Datum'), so mean sea level above the datum is 0 here")
COPERNICUS_NOTICES = (
    "produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 "
    "provided under COPERNICUS by the European Union and ESA; all rights reserved",
    "The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability "
    "for any use of the Copernicus WorldDEM-30.",
)


def wrap(text, width=96, indent=""):
    out, line = [], indent
    for word in text.split():
        if len(line) + len(word) + 1 > width and line.strip():
            out.append(line.rstrip())
            line = indent
        line += word + " "
    if line.strip():
        out.append(line.rstrip())
    return "\n".join(out)


def notice_source(entry, lines=()):
    return {
        "name": entry["name"],
        "url": entry["url"],
        "retrieved": entry["retrieved"] + (f" (server file dated {entry['serverLastModified']})" if entry.get("serverLastModified") else ""),
        "sha256": entry["sha256"],
        "bytes": entry["bytes"],
        "licence": entry["licence"],
        "licenceUrl": entry["licenceUrl"],
        "attribution": f"{entry['attribution']} - {entry['attributionUrl']}",
        "lines": list(lines),
    }


def source_meta(entry):
    return {k: entry[k] for k in ("name", "url", "sha256", "bytes", "retrieved", "licence", "licenceUrl", "attribution")}


class Build:
    def __init__(self, city, lock, use_cache):
        self.city, self.lock, self.use_cache = city, lock, use_cache
        self.t = city.config.get("terrain")
        if not self.t:
            raise common.BuildError(f"{common.rel(city.config_path)} has no `terrain` block")
        self.grid = terrain.Grid(city)
        self._verified = {}
        self._city_file = None
        self._cover = None

    def source(self, key):
        """(path, lock entry) of the source the config names under `key`, verified once."""
        sid = self.t[key] if key in self.t else self.city.config[key]
        if sid not in self._verified:
            self._verified[sid] = common.verify_source(self.city, self.lock, sid)
            e = self._verified[sid][1]
            print(f"{sid} verified ({e['bytes']} bytes, sha256 {e['sha256']})")
        return self._verified[sid]

    def city_file(self):
        """(boundary rings, sha256 of the built city file)."""
        if self._city_file is None:
            path = self.city.file("city.json.gz")
            if not os.path.isfile(path):
                raise common.BuildError(f"{common.rel(path)} is not built; run build-city.py --city {self.city.id} first")
            with gzip.open(path, "rb") as f:
                doc = json.load(f)
            meta = doc["meta"]
            want = self.city.frame.meta()
            if meta.get("center") != want["center"] or meta.get("projection") != want["projection"]:
                raise common.BuildError(f"{common.rel(path)} is not in this city's frame; rebuild it")
            rings = doc.get("boundary") or []
            if not rings:
                raise common.BuildError(f"{common.rel(path)} has no land rings")
            self._city_file = (rings, common.sha256_file(path))
        return self._city_file

    def cover(self):
        """The land-cover pixels over the grid, two pixels wider on each side."""
        if self._cover is None:
            path, _ = self.source("landCoverSource")
            raster = tiff.Raster(path)
            self._cover = terrain.LandCoverWindow(raster, self.grid.lat_lon_box(self.city.frame, pad_deg=2.0 * raster.d_lon))
        return self._cover

    def report(self, kind, report):
        os.makedirs(self.city.work_dir, exist_ok=True)
        path = os.path.join(self.city.work_dir, f"build-report-{kind}.json")
        common.write_atomic(path, (json.dumps(report, indent=1, sort_keys=True, ensure_ascii=False) + "\n").encode("utf-8"))
        return path


def quantiles(values, qs=(0.5, 0.9, 0.99)):
    s = sorted(values)
    return {f"p{int(q * 100)}": round(s[min(len(s) - 1, int(q * len(s)))], 2) for q in qs} if s else {}


def spot_checks(city, header, ground_cm, seabed_cm):
    out = []
    for p in city.config["terrain"].get("spotHeights", {}).get("points", []):
        x, z = city.frame.project(p["lat"], p["lon"])
        got = terrain.sample_surveyed(header, ground_cm, seabed_cm, x, z)
        lo, hi = p["expected"]
        rec = {"name": p["name"], "lat": p["lat"], "lon": p["lon"], "expected": [lo, hi], "basis": p["basis"],
               "inExtent": city.extent[0] <= p["lat"] <= city.extent[1] and city.extent[2] <= p["lon"] <= city.extent[3]}
        if got is None:
            rec["built"] = None
            rec["note"] = "off the grid, or at the water's edge"
        else:
            rec["built"] = round(got, 1)
            rec["error"] = round(got - (lo if got < lo else hi if got > hi else got), 1)
        if "addedAfter" in p:
            rec["addedAfter"] = True
        out.append(rec)
    return out


def build_elevation(b, local_ground=False):
    city, grid = b.city, b.grid
    frame = city.frame
    rings, city_sha = b.city_file()
    surf_path, surf = b.source("groundSource")
    bathy_path, bathy_src = b.source("seabedSource")
    osm_path, osm_src = b.source("osmSource")
    region, cached = osm.load_region(city, osm_path, osm_src["sha256"], city.box_e7(city.config["landApronM"] + NODE_MARGIN_M), b.use_cache)
    print(f"extract read{' (from the work cache)' if cached else ''}: {len(region.ways)} ways, {len(region.relations)} relations")

    oracle = shoreline.Oracle(rings, city.config["landApronM"])
    land = terrain.land_mask(grid, oracle)
    n = grid.width * grid.height
    land_cells = sum(land)
    print(f"grid {grid.width} x {grid.height} cells of {grid.cell:g} m from ({grid.origin_x:g}, {grid.origin_z:g}): {land_cells} land, {n - land_cells} water")

    roof, roof_info = terrain.roof_raster(grid, city, region)
    cover = b.cover()
    trees = bytearray(n)
    for j in range(grid.height):
        lat = frame.lat - grid.z(j) / frame.m_lat
        for i in range(grid.width):
            if cover.class_of(lat, frame.lon + grid.x(i) / frame.m_lon) == WORLDCOVER_TREE:
                trees[j * grid.width + i] = 1
    lattice = terrain.Lattice(tiff.Raster(surf_path), grid, frame)
    nodes, solve, fields = terrain.ground_from_surface(lattice, grid, land, roof, lambda i, j: trees[j * grid.width + i])
    print(f"ground: {solve['pixelsWithAnEstimate']} surface pixels gave an estimate ({solve['pixelsOpen']} open ground, {solve['pixelsSetAsideAsBuildings']} set aside as buildings), {sum(solve['pulledUnderTheSurface'])} pulled under the surface")
    ground = terrain.sample_lattice(lattice, nodes, grid, land)
    floored = 0
    for p in range(n):
        if ground[p] is not None and ground[p] < terrain.LAND_FLOOR_M:
            ground[p] = terrain.LAND_FLOOR_M
            floored += 1

    box = grid.lat_lon_box(frame, pad_deg=0.001)
    bathy = terrain.AsciiGrid(bathy_path, b.t["seabedGrid"], *box)
    bed, bed_info = terrain.seabed(grid, frame, land, bathy)
    print(f"seabed: {bed_info['fromTheBathymetry']} of {bed_info['waterCells']} water cells from the bathymetry, {bed_info['filledFromNeighbours']} filled from neighbours")

    # doubt classes of the land cells, from the pixel weights (for the report)
    doubt = terrain.sample_lattice(lattice, [None if v is None else (fields["sigma"][p] if fields["sigma"][p] is not None else 99.0) for p, v in enumerate(nodes)], grid, land)

    # a local check against the compilation's own land heights (never written to a tracked file)
    lons = [frame.lon + grid.x(i) / frame.m_lon for i in range(grid.width)]
    x0, z0, x1, z1 = city.window_m()
    reference = [None] * n
    for j in range(grid.height):
        lat = frame.lat - grid.z(j) / frame.m_lat
        for i in range(grid.width):
            p = j * grid.width + i
            if land[p]:
                reference[p] = bathy.bilinear(lat, lons[i], lambda d: d > 0.0)

    def compare(select):
        diffs = [ground[p] - reference[p] for p in range(n) if land[p] and reference[p] is not None and select(p)]
        if not diffs:
            return {"cells": 0}
        ab = [abs(d) for d in diffs]
        return {"cells": len(diffs), "meanDifferenceM": round(sum(diffs) / len(diffs), 2), "meanAbsoluteM": round(sum(ab) / len(ab), 2),
                "rmsM": round(math.sqrt(sum(d * d for d in diffs) / len(diffs)), 2), "absolute": quantiles(ab), "largestAbsoluteM": round(max(ab), 1)}

    def in_extent(p):
        j, i = divmod(p, grid.width)
        return x0 <= grid.x(i) <= x1 and z0 <= grid.z(j) <= z1

    local_check = {
        "note": "Built ground minus the land cells of the bathymetry compilation (its topography, which no tracked file is built from). For this report only.",
        "grid": compare(lambda p: True),
        "extent": compare(in_extent),
        "extentDoubtUnder3m": compare(lambda p: in_extent(p) and doubt[p] < 3.0),
        "extentDoubt3to8m": compare(lambda p: in_extent(p) and 3.0 <= doubt[p] < 8.0),
        "extentDoubtOver8m": compare(lambda p: in_extent(p) and doubt[p] >= 8.0),
    }

    for s_ in city.config["terrain"].get("spotHeights", {}).get("points", []):
        v = bathy.bilinear(s_["lat"], s_["lon"], lambda d: True)
        local_check.setdefault("atTheSpotHeights", []).append({"name": s_["name"], "compilationM": None if v is None else round(v, 1)})

    label = None
    if local_ground:
        replaced = 0
        for p in range(n):
            if land[p] and reference[p] is not None:
                ground[p] = max(reference[p], terrain.LAND_FLOOR_M)
                replaced += 1
        label = (f"LOCAL ONLY, NOT FOR COMMIT: {replaced} of {land_cells} land cells take their height from the land cells of "
                 f"{bathy_src['name']}, whose land part this project has not cleared for a tracked file.")

    ground_cm, bed_cm = terrain.to_cm(ground), terrain.to_cm(bed)
    lo_g, hi_g = min(v for v in ground_cm if v is not None), max(v for v in ground_cm if v is not None)
    lo_b, hi_b = min(v for v in bed_cm if v is not None), max(v for v in bed_cm if v is not None)
    method = {
        "landOrWater": "a cell is land where the engine's shoreline rule (native/eo-water/src/shoreline.rs, mirrored in scripts/world-data/eo_citydata/shoreline.py) calls its centre land on the boundary rings of the city file; every other cell is water",
        "ground": ("the surface model's pixels, each read as ground + mean roof height + tree canopy (a pixel it holds at exactly zero is its own flattened water and is not read), with roof heights from the "
                   "OpenStreetMap buildings and parts (height tag, else levels x storey, else the loader's default) and tree cover from the land-cover raster; "
                   "the ground is found from below: the smoothest surface through the open pixels, then the other pixels let in by their doubt and by how far they stand above the ground so far, "
                   "then pulled under the surface wherever it stands more than the slack above it; bilinear to cell centres; floored"),
        "seabed": "the bathymetry bilinear at the cell centre from its cells at or below the shallowest depth; water cells it does not sound take the mean of their sounded neighbours, ring by ring; capped at the shallowest depth",
        "constants": {"subCellsPerCell": terrain.SUB, "storeyM": terrain.STOREY_M, "surfaceSigmaM": terrain.SURFACE_SIGMA_M, "roofSigmaPerM": terrain.ROOF_SIGMA,
                      "treeCanopyM": terrain.TREE_CANOPY_M, "treeSigmaPerM": terrain.TREE_SIGMA, "waterSigmaM": terrain.WATER_SIGMA_M,
                      "openSigmaM": terrain.OPEN_SIGMA_M, "robustM": terrain.ROBUST_M, "robustRounds": terrain.ROBUST_ROUNDS, "robustPlan": [list(s) for s in terrain.ROBUST_PLAN],
                      "smooth": terrain.SMOOTH, "boundSlackM": terrain.BOUND_SLACK_M, "landFloorM": terrain.LAND_FLOOR_M, "seabedMaxM": terrain.SEABED_MAX_M,
                      "solvePlan": [list(s) for s in terrain.SOLVE_PLAN], "boundRounds": terrain.BOUND_ROUNDS, "boundSweeps": terrain.BOUND_SWEEPS, "overRelaxation": terrain.SOR},
    }
    extra = {
        "verticalDatum": "AHD",
        "mslAboveDatumM": 0.0,
        "mslReference": AHD,
        "verticalDatumNote": ("The seabed plane is in AHD as its source publishes it. The ground plane is the surface model's EGM2008 heights taken as AHD "
                              "with no conversion: no offset between the two at this city was measured or applied; it is small beside the ground estimate's own error."),
        "groundIsAnEstimate": True,
        "groundNote": "The ground plane is estimated from a 30 m radar surface model that includes buildings and trees. It is not a survey: see the NOTICE for the method and the checked errors.",
        "seabedPlaceholder": False,
        "extent": {"minLat": city.extent[0], "maxLat": city.extent[1], "minLon": city.extent[2], "maxLon": city.extent[3], "marginM": grid.margin},
        "landCells": land_cells,
        "waterCells": n - land_cells,
        "minElevation": lo_g / 100.0,
        "maxElevation": hi_g / 100.0,
        "minSeabed": lo_b / 100.0,
        "maxSeabed": hi_b / 100.0,
        "method": method,
        "source": dict(source_meta(surf), role="ground plane (surface model)", notices=list(COPERNICUS_NOTICES)),
        "topobathySource": dict(source_meta(bathy_src), role="seabed plane", grid=b.t["seabedGrid"], verticalDatum="AHD"),
        "maskSources": [
            dict(source_meta(osm_src), role=f"land rings (through {city.id}-city.json.gz, sha256 {city_sha}) and building outlines"),
            dict(source_meta(b.source("landCoverSource")[1]), role="tree cover"),
        ],
    }
    if label:
        extra["localOnly"] = label
    header = terrain.elevation_header(city, grid, extra)
    raw = terrain.encode_elevation(header, ground_cm, bed_cm, grid.width, grid.height)
    packed = common.gzip_bytes(raw)

    # what was written, read back the way the engine reads it
    h2, g2, s2 = terrain.decode_elevation(gzip.decompress(packed))
    if g2 != ground_cm or s2 != bed_cm or h2 != json.loads(common.json_bytes(header)):
        raise common.BuildError("the container does not read back as written")
    both = sum(1 for p in range(n) if (g2[p] is None) == (s2[p] is None))
    wet_land = sum(1 for p in range(n) if land[p] and (g2[p] is None or g2[p] <= 0))
    dry_sea = sum(1 for p in range(n) if not land[p] and (s2[p] is None or s2[p] >= 0))
    if both or wet_land or dry_sea:
        raise common.BuildError(f"{both} cells have both planes or neither, {wet_land} land cells are not above the datum, {dry_sea} water cells are not below it")
    spots = spot_checks(city, h2, g2, s2)

    report = {
        "grid": {"originX": grid.origin_x, "originZ": grid.origin_z, "cellM": grid.cell, "width": grid.width, "height": grid.height},
        "landCells": land_cells, "waterCells": n - land_cells, "landCellsFloored": floored,
        "roofRaster": roof_info, "solve": solve, "seabed": bed_info,
        "treeCells": sum(1 for p in range(n) if trees[p] and land[p]),
        "groundM": {"min": lo_g / 100.0, "max": hi_g / 100.0}, "seabedM": {"min": lo_b / 100.0, "max": hi_b / 100.0},
        "doubtOfLandCellsInExtentM": quantiles([doubt[p] for p in range(n) if land[p] and in_extent(p)], (0.25, 0.5, 0.75, 0.9)),
        "spotHeights": spots,
        "localCheckAgainstTheCompilationsLand": local_check,
        "output": {"bytes": len(packed), "sha256": common.sha256_bytes(packed), "rawBytes": len(raw), "rawSha256": common.sha256_bytes(raw)},
    }

    if local_ground:
        out_dir = os.path.join(os.path.dirname(city.raw_dir), "local")
        path = os.path.join(out_dir, f"{city.id}-elevation.bin.gz")
        common.write_atomic(path, packed)
        common.write_atomic(os.path.join(out_dir, "LOCAL-ONLY.txt"), (wrap(label) + "\n\n" + wrap(
            "Built by scripts/world-data/build-terrain.py --local-ground. This folder is git-ignored. Do not copy this file into public/data/ or commit it: "
            "the tracked grid is public/data/" + city.id + "/" + city.id + "-elevation.bin.gz.") + "\n").encode("utf-8"))
        print(f"wrote {common.rel(path)} ({len(packed)} bytes): {label}")
        print(f"report: {common.rel(b.report('elevation-local', report))}")
        return

    path = city.file("elevation.bin.gz")
    common.write_atomic(path, packed)
    spot_lines = []
    for s in spots:
        got = "off the grid" if s["built"] is None else f"{s['built']:.1f} m"
        err = "" if s["built"] is None else ("  inside" if s["error"] == 0 else f"  {s['error']:+.1f} m outside")
        spot_lines.append(f"  {s['name']}: expected {s['expected'][0]:g}-{s['expected'][1]:g} m, built {got}{err}"
                          + ("" if s["inExtent"] else "  [in the margin]") + ("  [added after results were seen]" if s.get("addedAfter") else ""))
        spot_lines.append(wrap(f"basis: {s['basis']}", indent="      "))
    inside = sum(1 for s in spots if s["built"] is not None and s["error"] == 0)
    worst = max((abs(s["error"]) for s in spots if s["built"] is not None), default=0.0)
    paragraphs = [
        wrap(f"Grid: {grid.width} x {grid.height} cells of {grid.cell:g} m from x {grid.origin_x:g}, z {grid.origin_z:g} in the city frame (x east, z south, metres about "
             f"lat {frame.lat}, lon {frame.lon}): the extent lat {city.extent[0]}..{city.extent[1]}, lon {city.extent[2]}..{city.extent[3]} plus {grid.margin:g} m, in whole cells. "
             f"{land_cells} land cells (ground {lo_g / 100.0:.2f} to {hi_g / 100.0:.2f} m), {n - land_cells} water cells (seabed {lo_b / 100.0:.2f} to {hi_b / 100.0:.2f} m). "
             "Each cell has one plane: its ground or its seabed."),
        "Vertical datum: " + wrap(AHD + ". " + extra["verticalDatumNote"]).replace("\n", "\n  ").strip(),
        wrap(f"Land or water: {method['landOrWater'].capitalize()} ({city.id}-city.json.gz, sha256 {city_sha}). The rings and the building outlines are OpenStreetMap's: "
             "to that extent this file contains information from OpenStreetMap, made available under the ODbL 1.0, and is offered as a Derivative Database of it."),
        "THE GROUND IS AN ESTIMATE, NOT A SURVEY.\n" + wrap(
            "The surface model is a 30 m radar surface that includes buildings and trees. Per pixel the builder removes the mean roof height over the pixel's land "
            f"(OpenStreetMap height tag, else levels x {terrain.STOREY_M:g} m, else the loader's default for the footprint) and {terrain.TREE_CANOPY_M:g} m of canopy per unit of tree cover, "
            f"and gives the result a doubt of {terrain.SURFACE_SIGMA_M:g} m plus {terrain.ROOF_SIGMA:g} m per metre of roof removed, "
            f"{terrain.TREE_SIGMA:g} m per metre of canopy removed and up to {terrain.WATER_SIGMA_M:g} m by the pixel's water share. A pixel the surface model holds at exactly zero "
            f"(its own flattened water: {solve['pixelsFlattenedToZeroBySurfaceModel']} pixels that have land by the rings, wharves and filled land among them) gives no estimate. The mapped roof heights understate the centre badly (most towers "
            "carry no height), so the ground is found from below: first the smoothest surface through the open pixels alone (doubt no more than "
            f"{terrain.OPEN_SIGMA_M:g} m: {solve['pixelsOpen']} of {solve['pixelsWithAnEstimate']} pixels); then in {terrain.ROBUST_ROUNDS} rounds every other pixel is let in by its doubt and by how far it "
            f"stands above the ground so far (weight divided by 1 + (d / {terrain.ROBUST_M:g} m)^2: a little above is a rise in the ground, far above is a building; "
            f"{solve['pixelsSetAsideAsBuildings']} pixels end at under half their weight); last the ground is pulled under the surface model wherever it stands more than "
            f"{terrain.BOUND_SLACK_M:g} m above it. Heights are bilinear at cell centres; land is nowhere below {terrain.LAND_FLOOR_M:g} m ({floored} cells raised to it). "
            "Under the towers of the centre the pixels say almost nothing about the ground, and the surface there is carried in from the parks, streets and shores around it: "
            "a ridge or a valley that lies wholly under tall buildings is not in this file. "
            "Every number in this paragraph is this builder's assumption (`method.constants` in the header); none is measured."),
        "Expected error: " + wrap(
            "the surface model's stated absolute vertical accuracy is under 4 m (90 %) on open ground. This builder expects a few metres on open and low-rise ground and "
            "10 m or more under and between tall buildings, on steep ground and at cuttings and cliffs, which a 30 m pixel cannot hold. Named spot heights fixed before the "
            f"first build ({common.rel(city.config_path)}, terrain.spotHeights) against the built grid: {inside} of {len(spots)} inside the expected range, the worst {worst:.1f} m outside it.").strip()
        + "\n" + "\n".join(spot_lines),
        wrap(f"Seabed: {method['seabed'].capitalize()} ({terrain.SEABED_MAX_M:g} m). {bed_info['fromTheBathymetry']} of {bed_info['waterCells']} water cells are read from the bathymetry; "
             f"{bed_info['filledFromNeighbours']} (under wharves, and where its shore lies inside the rings' water) are filled. Only cells of the compilation that are below the water "
             "are read: none of its land heights is in this file. Not for navigation."),
        "Copernicus DEM notices (both required wherever this file goes):\n" + "\n".join(wrap(t, indent="  ") for t in COPERNICUS_NOTICES)
        + "\n" + wrap("Anyone who passes this file on must keep these two notices and pass on the same duty.", indent="  "),
    ]
    sources = [
        notice_source(surf, ["               Role: the ground plane (a surface model; heights above the EGM2008 geoid)."]),
        notice_source(bathy_src, ["               Role: the seabed plane (grid " + b.t["seabedGrid"] + " of the archive; heights in AHD).",
                                  "               Licence note: CC BY 3.0 requires this credit and a note that the data were changed (resampled, cut)."]),
        notice_source(osm_src, ["               Role: land rings and building outlines.",
                                "               Contains information from OpenStreetMap, which is made available here under the",
                                "               Open Database License (ODbL) 1.0."]),
        notice_source(b.source("landCoverSource")[1], ["               Role: tree cover, for the ground estimate only."]),
    ]
    notice = common.notice_text(
        f"{city.id}-elevation.bin.gz - {city.name} ground (estimated) and seabed elevation, {grid.cell:g} m grid, AHD",
        sources,
        f"scripts/world-data/build-terrain.py ({terrain.BUILDER_VERSION}, container {terrain.ELEVATION_VERSION}), from the lock {common.rel(city.lock_path)}",
        [("Output sha256", f"{common.sha256_bytes(packed)} ({city.id}-elevation.bin.gz, {len(packed)} bytes)"),
         ("Inside sha256", f"{common.sha256_bytes(raw)} (the container inside the gzip, {len(raw)} bytes)")],
        paragraphs,
    )
    common.write_atomic(city.file("elevation.NOTICE.txt"), notice.encode("utf-8"))
    print(f"wrote {common.rel(path)} ({len(packed)} bytes, sha256 {common.sha256_bytes(packed)})")
    for s in spots:
        print(f"  spot {s['name']}: expected {s['expected']}, built {s['built']}")
    print(f"report: {common.rel(b.report('elevation', report))}")


def build_land_cover(b):
    city, grid = b.city, b.grid
    _, src = b.source("landCoverSource")
    cover = b.cover()
    raw = terrain.encode_land_cover(cover.width, cover.height, cover.west, cover.north, cover.d_lon, cover.d_lat, cover.classes)
    packed = common.gzip_bytes(raw)
    path = city.file("land-cover.bin.gz")
    common.write_atomic(path, packed)
    names = {10: "tree", 20: "shrub", 30: "grass", 40: "crop", 50: "built", 60: "bare", 70: "snow", 80: "water", 90: "wetland", 95: "mangrove", 100: "moss"}
    counts = {}
    for c in cover.classes:
        counts[c] = counts.get(c, 0) + 1
    unknown = sorted(c for c in counts if c not in names)
    if unknown:
        raise common.BuildError(f"land cover: class codes {unknown} are not ESA WorldCover's")
    total = len(cover.classes)
    shares = ", ".join(f"{names[c]} {100.0 * k / total:.1f}%" for c, k in sorted(counts.items(), key=lambda t: (-t[1], t[0])))
    south = cover.north - cover.height * cover.d_lat
    east = cover.west + cover.width * cover.d_lon
    paragraphs = [
        wrap(f"Kept: the source pixels unchanged (class codes), cut to lat {south:.6f}..{cover.north:.6f}, lon {cover.west:.6f}..{east:.6f} "
             f"(the elevation grid's extent and two pixels more on each side): {cover.width} x {cover.height} pixels of 1/{round(1.0 / cover.d_lon)} degree, "
             f"columns {cover.c0}..{cover.c0 + cover.width - 1} and rows {cover.r0}..{cover.r0 + cover.height - 1} of the tile. Class shares: {shares}."),
        wrap("The game reads a class only where no mapped polygon, car park or derived yard has claimed the ground; the classifier is coarse "
             "(about 9 x 8 m a pixel here) and dated 2021. The same pixels give the tree cover that the elevation grid's ground estimate allows for."),
    ]
    notice = common.notice_text(
        f"{city.id}-land-cover.bin.gz - {city.name} land-cover classes for unmapped open ground",
        [notice_source(src, ["               Cite as: Zanaga, D. et al., 2022. ESA WorldCover 10 m 2021 v200. https://doi.org/10.5281/zenodo.7254221",
                             "               The pixels are cut from the tile and otherwise unchanged."])],
        f"scripts/world-data/build-terrain.py ({terrain.BUILDER_VERSION}, LCOV version {terrain.LAND_COVER_VERSION}), from the lock {common.rel(city.lock_path)}",
        [("Output sha256", f"{common.sha256_bytes(packed)} ({city.id}-land-cover.bin.gz, {len(packed)} bytes)"),
         ("Inside sha256", f"{common.sha256_bytes(raw)} (the container inside the gzip, {len(raw)} bytes)")],
        paragraphs,
    )
    common.write_atomic(city.file("land-cover.NOTICE.txt"), notice.encode("utf-8"))
    print(f"wrote {common.rel(path)} ({len(packed)} bytes, sha256 {common.sha256_bytes(packed)}): {cover.width} x {cover.height} pixels; {shares}")
    b.report("land-cover", {"width": cover.width, "height": cover.height, "west": cover.west, "north": cover.north, "dLon": cover.d_lon, "dLat": cover.d_lat,
                            "tileColumns": [cover.c0, cover.c0 + cover.width], "tileRows": [cover.r0, cover.r0 + cover.height],
                            "classCounts": {names[c]: k for c, k in sorted(counts.items())},
                            "output": {"bytes": len(packed), "sha256": common.sha256_bytes(packed), "rawBytes": len(raw), "rawSha256": common.sha256_bytes(raw)}})


KINDS = {"elevation": build_elevation, "land-cover": build_land_cover}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--city", required=True, help="the city id (scripts/world-data/cities/<id>.json)")
    ap.add_argument("--only", choices=list(KINDS), action="append", help="build only this kind (repeatable)")
    ap.add_argument("--no-cache", action="store_true", help="read the raw OpenStreetMap extract again instead of the work cache")
    ap.add_argument("--local-ground", action="store_true",
                    help="write ONLY an untracked elevation grid, under external/, whose land heights come from the bathymetry compilation's land cells")
    args = ap.parse_args()
    city = common.City(args.city)
    lock = common.load_lock(city)
    b = Build(city, lock, not args.no_cache)
    if args.local_ground:
        build_elevation(b, local_ground=True)
        return
    for kind in KINDS:
        if not args.only or kind in args.only:
            KINDS[kind](b)


if __name__ == "__main__":
    try:
        main()
    except common.BuildError as e:
        print(f"error: {e}", file=sys.stderr)
        sys.exit(1)
