#!/usr/bin/env python3
"""Build a city's data pack under public/data/<id>/ from its locked raw inputs.

    python3 -I scripts/world-data/fetch-sources.py --city sydney   # once: the raw inputs
    python3 -I scripts/world-data/build-city.py --city sydney      # every tracked file

The city is a small tracked config, scripts/world-data/cities/<id>.json: its
extent, projection centre and probes. Raw inputs are pinned by size and
SHA-256 in scripts/world-data/cities/<id>.sources.lock.json and are checked
before anything is built; a different file is refused.

Each file is written with a `<file>.NOTICE.txt` beside it: sources, licence,
required attribution, input and output digests. The digests are computed
here, never typed. The same inputs give the same bytes: no clock, no random
choice, sorted keys, fixed gzip header.

Kinds built today, all from the one pinned OpenStreetMap extract:

  city          <id>-city.json.gz: roads, rail, signals, street points, the
                land rings, and the buildings with their heights (from the
                OpenStreetMap height tags; a roof height in the city's
                tall-building table, cities/<id>.tall-buildings.json, is
                read before them). Outlines that are not buildings
                (canopies, ships, and the ids the city config lists) are
                kept apart in nonBuildingOutlines
  lots-parks    <id>-lots-parks.json.gz: green areas, car parks, inland water
  map-citywide  <id>-map-citywide.json.gz: the pier layers

Python 3 standard library only. Run with -I: raw inputs are untrusted data.
"""
import argparse
import json
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from eo_citydata import areas, buildings, cityfile, common, lotsparks, osm, overlay, piers, shoreline  # noqa: E402

SCRIPT = "scripts/world-data/build-city.py"
CITY_FILE_VERSION = "city-file-v2"
LOTS_PARKS_VERSION = "lots-parks-v1"
MAP_VERSION = "map-citywide-piers-v1"
NODE_MARGIN_M = 500.0  # how far past the land box nodes are kept, so ways end well outside it


class Build:
    """One run: the verified extract, its region and the land rings, each
    made once and shared by the kinds."""

    def __init__(self, city, lock, use_cache):
        self.city = city
        self.lock = lock
        self.use_cache = use_cache
        self.apron_m = city.config["landApronM"]
        self._region = None
        self._shore = None
        self.src_path, self.src = common.verify_source(city, lock, city.config["osmSource"])
        print(f"{city.config['osmSource']} verified ({self.src['bytes']} bytes, sha256 {self.src['sha256']})")

    def region(self):
        if self._region is None:
            self._region, cached = osm.load_region(self.city, self.src_path, self.src["sha256"], self.city.box_e7(self.apron_m + NODE_MARGIN_M), self.use_cache)
            r = self._region
            print(f"extract read{' (from the work cache)' if cached else ''}: {len(r.nodes)} nodes, {len(r.ways)} ways, {len(r.relations)} relations")
        return self._region

    def shore(self):
        """(boundary rings, shoreline info), after the overlay's self-test."""
        if self._shore is None:
            cases = overlay.self_test()
            print(f"overlay self-test passed ({cases} cases)")
            self._shore = shoreline.build(self.city, self.region(), self.apron_m)
        return self._shore

    def source_meta(self):
        src = self.src
        return {"name": src["name"], "license": "ODbL 1.0", "licenseUrl": src["licenceUrl"], "attribution": src["attribution"], "url": src["url"],
                "sha256": src["sha256"], "bytes": src["bytes"], "retrieved": src["retrieved"]}

    def notice_source(self):
        src = self.src
        return {
            "name": src["name"],
            "url": src["url"],
            "retrieved": src["retrieved"] + (f" (server file dated {src['serverLastModified']})" if src.get("serverLastModified") else ""),
            "sha256": src["sha256"],
            "bytes": src["bytes"],
            "licence": src["licence"],
            "licenceUrl": src["licenceUrl"],
            "attribution": f"{src['attribution']} - {src['attributionUrl']}",
            "lines": [
                "               Contains information from OpenStreetMap, which is made available here under the",
                "               Open Database License (ODbL) 1.0.",
            ],
        }

    def odbl_paragraph(self, what):
        city = self.city
        min_lat, max_lat, min_lon, max_lon = city.extent
        return (f"This file is a Derivative Database of OpenStreetMap: {what}, re-projected to local\n"
                f"metres (x east, z south, {city.id}-frame-south-v1) for the extent lat {min_lat}..{max_lat},\n"
                f"lon {min_lon}..{max_lon}. The derived database is offered under the ODbL 1.0. Any public use\n"
                "must keep the attribution above and share derivative databases under the ODbL.\n"
                "No contributor name, user id or changeset of the extract is read or kept.")

    def repin_paragraph(self):
        return ("The pinned extract is one dated file of a URL whose content its publisher replaces. To rebuild\n"
                f"byte for byte you need that file (see {common.rel(self.city.data_dir)}/README.md, 'Re-pinning').")

    def report(self, kind, report):
        os.makedirs(self.city.work_dir, exist_ok=True)
        path = os.path.join(self.city.work_dir, f"build-report-{kind}.json")
        common.write_atomic(path, (json.dumps(report, indent=1, sort_keys=True, ensure_ascii=False) + "\n").encode("utf-8"))


def json_pointer(doc, pointer, where):
    for key in pointer:
        if not isinstance(doc, dict) or key not in doc:
            raise common.BuildError(f"{where}: no {'.'.join(pointer)}")
        doc = doc[key]
    return doc


def road_surface_lift(city):
    """meta.streetDesign.roadSurfaceLift, read from the game's street options
    (the value San Francisco's city file also carries); never a literal here."""
    spec = city.config["roadSurfaceLift"]
    path = os.path.join(common.REPO_ROOT, spec["file"])
    with open(path, encoding="utf-8") as f:
        value = json_pointer(json.load(f), spec["pointer"], spec["file"])
    if not isinstance(value, (int, float)) or isinstance(value, bool):
        raise common.BuildError(f"{spec['file']}: {'.'.join(spec['pointer'])} is not a number")
    return value, {"file": spec["file"], "pointer": ".".join(spec["pointer"]), "sha256": common.sha256_file(path)}


def buildings_on_water(city, records, boundary, apron_m, pier_rings):
    """Buildings whose centroid the land rings read as water, and how many of
    those stand in a mapped pier."""
    oracle = shoreline.Oracle(boundary, apron_m)
    index = areas.Index()
    for ring in pier_rings:
        index.add(ring, True)
    wet = [r for r in records if not oracle.is_land(r["centroid"][0], r["centroid"][1])]
    on_pier = [r for r in wet if index.holding(r["centroid"][0], r["centroid"][1])]
    return {"buildings": len(wet), "footprintM2": sum(r["area"] for r in wet), "inAMappedPier": len(on_pier),
            "ids": [r["id"] for r in wet]}


def build_city_file(b):
    city, src, apron_m = b.city, b.src, b.apron_m
    region = b.region()
    boundary, shore = b.shore()
    checked = shoreline.check(city, boundary, shore, apron_m)
    ways = cityfile.build_ways(city, region)
    signals, street_points = cityfile.build_points(city, region)
    lift, lift_source = road_surface_lift(city)
    records, others, part_records, binfo = buildings.build(city, region)
    nb = binfo["notBuildings"]
    _pier_layers, pier_info = piers.build(city, region)
    on_water = buildings_on_water(city, records, boundary, apron_m, pier_info["rings"])
    bc = binfo["counts"]
    table = binfo["overrides"]

    min_lat, max_lat, min_lon, max_lon = city.extent
    x0, z0, x1, z1 = city.window_m()
    roads = ways["roads"]
    by_class = {}
    for r in roads:
        by_class[r["highway"]] = by_class.get(r["highway"], 0) + 1
    source_meta = b.source_meta()
    table_meta = {"name": "Tall-building table (hand-made; the tallest buildings matched to their OpenStreetMap outlines, with roof heights from OpenStreetMap tags)", "file": table["path"], "sha256": table["sha256"],
                  "status": table["status"], "figuresFrom": table["sources"]}
    omitted = [
        "coarseBuildings: empty; every building of the extent is a detailBuildings record with its footprint.",
        f"outlines that are not buildings ({nb['counts']['records']}: building=" + " or ".join(nb["values"]) + f", and {len(nb['listed'])} outlines the city definition lists): not in detailBuildings and drawn by nothing; kept in nonBuildingOutlines for a loader that will draw canopies, moored vessels and bridge structures. Their sites are bare ground or water.",
        "building parts as volumes: the engine draws one volume per record, so parts are folded into their outline's height and kept, undrawn, in buildingParts.",
        "building heights from a survey: none is ingested. A record has a height only from an OpenStreetMap height tag (the tall-building table picks one for a few towers); otherwise the loader's own fallback applies.",
        "published building heights: none is read. No published source of heights is cleared, so a tower with no OpenStreetMap height tag stands at the loader's fallback from its levels.",
        "buildings under construction (building=construction): kept as records with no height and no levels; meta.buildings.underConstruction lists what was withheld.",
        "detailBuildings[].tradeSource (a shop or cafe inside the footprint), meta.tenancy and the building-metadata packs: not built.",
        "roads[].lanes: present only where the way carries a lanes tag (San Francisco's file fills a class default; this one invents none).",
        "meta.streetDesign scales, sections and summary (streetScale, sidewalkScale, curbScale, building* and the per-class sections): values of the earlier San Francisco pipeline; not built.",
        "meta.streetDesign.overrides (DataSF sidewalk-width survey): no Sydney survey is ingested; absent.",
        "meta.streetDesign.civicAttributes (DataSF centrelines, bikeways, parking census, meters): no Sydney equivalent is ingested; absent.",
        "meta.streetDesign.composition (parking and cycle elements sized by a standards table): not built; the OpenStreetMap parking and cycleway tags are in wayTags instead, unsized.",
        "meta.buildingLevels, meta.buildingLocation: San Francisco's notes on levels, location and layer; here they are in meta.buildings.",
        "meta.linkWays, meta.bridgeEnds, meta.frameMigration: San Francisco pipeline records with no Sydney counterpart.",
        "signals: OpenStreetMap highway=traffic_signals nodes, one per mapped node (not one per junction); no agency signal inventory is ingested.",
        "pedestrian areas (highway ways with area=yes: squares and malls mapped as polygons): left out of roads; no area layer is built yet.",
        "wharves and piers (man_made=pier): over water in the land rings; their outlines are in the citywide map file's pier layers, and no deck is land here.",
        "inland water (ponds, lakes): land in the boundary; the areas are in the lots-and-parks file.",
    ]
    meta = {
        "generator": {"script": SCRIPT, "version": CITY_FILE_VERSION},
        "city": {"id": city.id, "name": city.name},
        "frame": f"{city.id}-frame-south-v1: x = (lon - center.lon) * metersPerDegreeLon, z = -(lat - center.lat) * metersPerDegreeLat; real metres, before any ground scale",
        "extent": {"name": city.config["extent"]["name"], "minLat": min_lat, "maxLat": max_lat, "minLon": min_lon, "maxLon": max_lon,
                   "minX": common.num(x0, 3), "maxX": common.num(x1, 3), "minZ": common.num(z0, 3), "maxZ": common.num(z1, 3)},
        "detailBBox": {"minLat": min_lat, "maxLat": max_lat, "minLon": min_lon, "maxLon": max_lon},
        "groundScale": city.config["groundScale"],
        "boundaryRings": len(boundary),
        "counts": {
            "roads": len(roads),
            "detailRoads": len(roads),
            "detailBuildings": len(records),
            "coarseBuildings": 0,
            "buildingParts": len(part_records),
            "nonBuildingOutlines": len(others),
            "signals": len(signals),
            "sidewalkWays": len(ways["sidewalkWays"]),
            "crossingWays": len(ways["crossingWays"]),
            "railWays": len(ways["railWays"]),
            "roadsByClass": by_class,
        },
        "sources": [source_meta, table_meta],
        "buildings": {
            "selection": "every closed way or multipolygon relation tagged building=* (not 'no') with a point inside its outline inside the extent, less the outlines that are not buildings (notBuildings); never cut. A way keeps its OpenStreetMap way id; a relation's outline is 'r<relation id>' ('r<id>-<n>' for each outer ring of several) with the relation id in `relation`; inner rings are in `holes`, which no loader reads yet.",
            "fields": "id, name, addr (house number and street), building, amenity, area (m2), centroid, points; levels, height, layer and location only where tagged or ruled; heightSource, levelsSource, relation, holes, fromPart are this file's own.",
            "height": "priority: (1) heightSource=override, a roof height in the tall-building table, itself an OpenStreetMap height tag; (2) osm:height, the outline's height tag, or osm:part-height, the height of a building:part within the outline where greater; (3) no height key: the loader applies its own fallback (levels, else a default by footprint area). No storey height is in this file or its builder. An outline tagged building=construction has no height and no levels (underConstruction).",
            "partRule": f"a part's height or storey count counts for its outline only where the parts reaching {buildings.PART_NEAR} of it cover at least {buildings.PART_SHARE_MIN} of the outline's area, so a spire or a clock tower does not lift the whole footprint. Refused part heights are in partHeightsRefused.",
            "levels": "the greatest building:levels of the outline and (under partRule) of the parts within it; levelsSource=osm:part-levels where a part gave it; absent where none is tagged.",
            "parts": "buildingParts holds each building:part of the extent with `of`, the id of the outline it lies within (null where there is none), and its own height, minHeight, levels, minLevel and roofShape. A part within no outline is taken as an outline itself (`fromPart`) unless half of it or more lies over outlines that are there.",
            "counts": {k: v for k, v in bc.items() if k != "byBuilding"},
            "byBuilding": bc["byBuilding"],
            "partCounts": binfo["parts"],
            "outlinesNotAreas": binfo["notAreas"],
            "unparsedTags": binfo["unparsed"],
            "noHeightInformationByArea": binfo["noHeightInformationByArea"],
            "singleStoreyByArea": binfo["singleStoreyByArea"],
            "underConstruction": binfo["underConstruction"],
            "notBuildings": {
                "rule": "an outline whose building value is one of `values` (a roof is a cover with open air under it, a ship is a vessel at a berth), or whose OpenStreetMap id the city definition lists under structuresNotBuildings (`listed`), is not a detailBuildings record. It is a nonBuildingOutlines record with the same fields and `why` (tag or listed; `reason` on a listed one). Its height and levels are what the tags state; a part within it keeps it as `of`. No loader reads the list.",
                "definition": common.rel(city.config_path),
                "values": nb["values"],
                "listed": nb["listed"],
                "counts": nb["counts"],
            },
            "partHeightsRefused": binfo["partHeightsRefused"],
            "heightOverASmallPart": binfo["heightOverASmallPart"],
            "partsInNoOutline": binfo["partsInNoOutline"],
            "onWater": on_water,
            "tallBuildingTable": {"file": table["path"], "sha256": table["sha256"], "status": table["status"], "matched": table["matched"], "applied": table["applied"], "rows": table["rows"]},
        },
        "roadRecords": {
            "clip": "Every way is cut at the extent; a piece ends on the extent's edge. A way left in one piece keeps its OpenStreetMap way id; further pieces are '<way id>-p<n>' with the way id in `way`.",
            "classes": "highway = " + ", ".join(cityfile.ROAD_CLASSES) + "; area=yes ways are left out.",
            "oneway": "true along the way, -1 against it, false otherwise; an untagged motorway or roundabout is true.",
            "lanes": "the lanes tag where the way has one; no key otherwise.",
            "maxspeed": "the maxspeed tag verbatim; in OpenStreetMap a bare number is km/h.",
            "sidewalk": "the sidewalk tag, else folded from sidewalk:left / :right / :both (the record then has sidewalkFolded and the keys themselves).",
            "bridgeTunnel": "true for any value but 'no'; tunnel=building_passage is false.",
            "detailRoads": "the same records as roads: the whole extent is the detail area.",
            "stats": ways["stats"],
        },
        "shoreline": {
            "method": "boundary = (extent grown by apronM) minus the union of OpenStreetMap open-water polygons; exact integer overlay (scripts/world-data/eo_citydata/overlay.py); rings at 0.1 m, closed by repeating the first point; even-odd parity gives land.",
            "openWaterRule": "closed way or multipolygon tagged natural=water with water=harbour|river|canal, or natural=water with tidal=yes, or natural=bay, or natural=strait. Every other water feature (ponds, lakes, fountains, pools, graving docks) stays land here.",
            "apronM": apron_m,
            "features": shore["features"],
            "rings": shore["rings"],
            "enclosedWaterRings": shore["holes"],
            "vertices": shore["vertices"],
            "droppedAfterRounding": shore["droppedAfterRounding"],
            "landKm2": shore["landKm2"],
            "boxKm2": shore["boxKm2"],
            "selfCheck": {
                "note": "The built rings read through a mirror of the engine's land test (2 m rows): the named probes of the city config, and fixed sample points of the extent against the exact definition.",
                "probes": checked["probes"],
                "samples": checked["samples"],
                "sampleMismatches": checked["sampleMismatches"],
                "sampleLandShare": checked["sampleLandShare"],
            },
        },
        "streetDesign": {
            "version": 1,
            "roadSurfaceLift": lift,
            "roadSurfaceLiftSource": lift_source,
            "wayTags": {
                "version": 2,
                "source": "osm-way-tags-v2",
                "note": "Way tags the road record does not carry, verbatim under their OpenStreetMap keys (San Francisco's v1 renames them), keyed by record id. Present only where the way carries them.",
                "keys": list(cityfile.WAY_TAG_KEYS),
                "byId": ways["wayTags"],
            },
            "laneTags": {
                "version": 1,
                "source": "osm-lane-tags-v1",
                "note": "OpenStreetMap lane tags per record: lanes, forward (lanes:forward), backward (lanes:backward), bothWays (lanes:both_ways). A record with no entry carries no lane tag.",
                "byId": ways["laneTags"],
            },
        },
        "notBuilt": omitted,
    }
    doc = {
        "meta": {**meta, **city.frame.meta()},
        "boundary": boundary,
        "roads": roads,
        "detailRoads": roads,
        "detailBuildings": records,
        "nonBuildingOutlines": others,
        "coarseBuildings": [],
        "buildingParts": part_records,
        "signals": signals,
        "sidewalkWays": ways["sidewalkWays"],
        "crossingWays": ways["crossingWays"],
        "streetPoints": street_points,
        "railWays": ways["railWays"],
    }
    out_path = city.file("city.json.gz")
    out = common.write_json_gz(out_path, doc)

    first = [p for p in checked["probes"] if not p.get("addedAfter")]
    later = [p for p in checked["probes"] if p.get("addedAfter")]
    failed = [p for p in checked["probes"] if not p["ok"]]
    probe_lines = [
        f"Shoreline self-check (a mirror of the engine's 2 m row land test): {sum(p['ok'] for p in first)} of {len(first)} named probes fixed before the build agree"
        + (f", {sum(p['ok'] for p in later)} of {len(later)} added afterwards agree" if later else "")
        + f";\n{checked['sampleMismatches']} of {checked['samples']} fixed sample points of the extent differ from the exact land definition."
    ]
    for p in failed:
        probe_lines.append(f"  PROBE DISAGREES: {p['name']} ({p['lat']}, {p['lon']}): expected {p['want']}, rings say {p['got']}.")
    hs = bc["heightBySource"]
    figure_lines = []
    for key in sorted(table["sources"]):
        fs = table["sources"][key]
        figure_lines.append(f"  - {fs['name']}, {fs['url']}, retrieved {fs['retrieved']}.\n    {fs['licence']}.")
    notice = common.notice_text(
        f"{city.id}-city.json.gz - {city.name} roads, rail ways, signals, sidewalks, crossings, street points, the land boundary and the buildings",
        [b.notice_source()],
        f"{SCRIPT} ({CITY_FILE_VERSION}), from the lock {common.rel(city.lock_path)}",
        [("Output sha256", f"{out['sha256']} ({city.id}-city.json.gz, {out['bytes']} bytes)"),
         ("JSON sha256", f"{out['jsonSha256']} (the JSON inside, {out['jsonBytes']} bytes)")],
        [
            b.odbl_paragraph("its roads, rail, street points, shore and buildings"),
            f"Kept: {len(roads)} road records ({ways['stats']['clippedWays']} ways cut at the extent), {len(ways['sidewalkWays'])} sidewalk ways,\n"
            f"{len(ways['crossingWays'])} crossing ways, {len(ways['railWays'])} rail ways, {len(signals)} traffic-signal nodes, {sum(street_points['counts'].values())} street points,\n"
            f"{len(boundary)} land rings ({shore['vertices']} vertices), {len(records)} buildings, {len(part_records)} building parts and\n"
            f"{len(others)} outlines that are not buildings.",
            f"Buildings: every OpenStreetMap building with a point inside its outline inside the extent, never cut.\n"
            f"A height is written only where something states it, and `heightSource` on the record says what:\n"
            f"  override         {hs['override']:>6}  a roof height in the tall-building table (below)\n"
            f"  osm:height       {hs['osm:height']:>6}  the outline's own height tag\n"
            f"  osm:part-height  {hs['osm:part-height']:>6}  the height tag of a building:part within the outline\n"
            f"  (no height)      {bc['levelsOnly'] + bc['neither']:>6}  {bc['levelsOnly']} with building:levels, {bc['neither']} with neither; the game's loader applies\n"
            f"                           its own fallback. No storey height is in this file or its builder.\n"
            f"A part's height counts only where the parts reaching {buildings.PART_NEAR} of it cover at least {buildings.PART_SHARE_MIN} of the\n"
            f"outline ({len(binfo['partHeightsRefused'])} part heights refused, listed in meta.buildings.partHeightsRefused). The game\n"
            f"draws one volume per record, so a tower on a podium is drawn over the whole outline\n"
            f"(meta.buildings.heightOverASmallPart); the parts themselves are kept in buildingParts, undrawn.",
            f"Tall-building table: {table['path']}\n"
            f"Table sha256:  {table['sha256']}\n"
            f"Status:        {table['status']}\n"
            f"A hand-made list that matches {table['matched']} of the tallest buildings to their OpenStreetMap outlines.\n"
            f"{table['applied']} of its rows set a height, each an OpenStreetMap height tag the row names; the others\n"
            f"change nothing. No published height is read: the table's figures are from\n" + "\n".join(figure_lines),
            f"Under construction: {bc['underConstruction']} outlines tagged building=construction are kept with no height and no\n"
            f"levels, whatever is tagged on them or on their parts (the tags describe the planned\n"
            f"building); meta.buildings.underConstruction lists each with what was withheld.",
            f"Not buildings: {nb['counts']['records']} outlines tagged building=* are kept out of the buildings and written to\n"
            f"nonBuildingOutlines, which nothing draws: {nb['counts']['byWhy']['tag']} by their tag (" + ", ".join(f"{v} building={k}" for k, v in sorted(nb["counts"]["byBuilding"].items()) if k in nb["values"]) + f") and\n"
            f"{nb['counts']['byWhy']['listed']} that the city definition lists by OpenStreetMap id, where no tag tells them from a building:\n"
            + "\n".join(f"  - {row['osm']}  {row['name']}" for row in nb["listed"]) + "\n"
            "Each keeps its outline, its tags' height and levels and the parts within it; no number is typed for any.",
            "Land boundary: the extent grown by " + str(apron_m) + " m, minus the union of the OpenStreetMap open-water\n"
            "polygons listed in the file's meta.shoreline.features (natural=water with water=harbour, river\n"
            "or canal, or tidal=yes; natural=bay; natural=strait). Ponds, lakes, fountains, pools and graving\n"
            "docks stay land. Straight ring edges on the grown extent's sides are cuts, not shore.\n"
            + "\n".join(probe_lines),
            f"meta.streetDesign.roadSurfaceLift is the game's own value, read from {lift_source['file']}\n"
            f"({lift_source['pointer']}; sha256 {lift_source['sha256']}); it is not from OpenStreetMap.",
            b.repin_paragraph(),
        ],
    )
    notice_path = city.file("city.NOTICE.txt")
    common.write_atomic(notice_path, notice.encode("utf-8"))

    report = {
        "output": {"path": common.rel(out_path), **out},
        "notice": common.rel(notice_path),
        "counts": meta["counts"],
        "buildings": {k: v for k, v in binfo.items()},
        "buildingsOnWater": on_water,
        "streetPoints": street_points["counts"],
        "roadStats": ways["stats"],
        "wayTagRecords": len(ways["wayTags"]),
        "laneTagRecords": len(ways["laneTags"]),
        "shoreline": {k: v for k, v in meta["shoreline"].items() if k not in ("method", "openWaterRule")},
    }
    b.report("city", report)
    print(f"city: wrote {common.rel(out_path)} ({out['bytes']} bytes, sha256 {out['sha256']})")
    print(f"city: wrote {common.rel(notice_path)}")
    print(f"city: {len(roads)} roads, {len(ways['railWays'])} rail ways, {len(signals)} signals, {len(boundary)} land rings, land {shore['landKm2']} km2 of {shore['boxKm2']} km2")
    print(f"city: {len(records)} buildings ({hs['override']} heights from the table, {bc['underConstruction']} under construction, {hs['osm:height'] + hs['osm:part-height']} from height tags, {bc['levelsOnly']} levels only, {bc['neither']} neither), {len(part_records)} parts; {len(others)} outlines are not buildings ({nb['counts']['byWhy']['tag']} by tag, {nb['counts']['byWhy']['listed']} listed); {on_water['buildings']} buildings stand on water, {on_water['inAMappedPier']} of them in a mapped pier")
    print("city: " + probe_lines[0].replace("\n", " "))
    for line in probe_lines[1:]:
        print("city:" + line)
    return report


def build_lots_parks(b):
    city = b.city
    boundary, _shore = b.shore()
    layers, info = lotsparks.build(city, b.region(), boundary, b.apron_m)
    min_lat, max_lat, min_lon, max_lon = city.extent
    box = {"minLat": min_lat, "maxLat": max_lat, "minLon": min_lon, "maxLon": max_lon}
    c = info["counts"]
    meta = {
        "version": f"{city.id}-{LOTS_PARKS_VERSION}",
        "generator": {"script": SCRIPT, "version": LOTS_PARKS_VERSION},
        "city": {"id": city.id, "name": city.name},
        # the keys San Francisco's file uses here (metersPerDegLat, not metersPerDegreeLat)
        "projection": {"center": {"lat": city.frame.lat, "lon": city.frame.lon}, "metersPerDegLat": city.frame.m_lat, "metersPerDegLon": city.frame.m_lon, "axes": common.AXES},
        "greensBbox": box, "lotsBbox": box, "shoreBbox": box,
        "rules": {
            "greenKinds": {key: list(values) for key, values in lotsparks.GREEN_KINDS},
            "ground": "sand: beach, sand or surface=sand; rock: bare_rock; bare: construction, brownfield, or a pitch or playground with an earth-like surface tag; paved: a hard surface tag; mixed: a pitch or playground with no surface tag or an unlisted one; vegetated: everything else.",
            "pavedSurfaces": list(lotsparks.PAVED_SURFACES),
            "bareSurfaces": list(lotsparks.BARE_SURFACES),
            "lots": "amenity=parking areas; mouths and frontage are not derived (empty, null).",
            "water": "natural=water that is not open water of the city file's shoreline rule, with water absent, pond, lake, reservoir, basin or lagoon, kept where a point inside stands on the land of the city file's boundary rings.",
            "cut": "every area is cut at the extent (`cut` on the record); a ring that is not convex can keep a run along the extent's edge.",
        },
        "counts": c,
        "cutAtTheExtent": info["cut"],
        "notAreas": info["notAreas"],
        "sources": [{**b.source_meta(), "producedBy": SCRIPT}],
        "notBuilt": [
            "lots[].mouths and lots[].frontage: San Francisco's builder found each car park's driveway mouths and street frontage on the road network; not derived here.",
            "greens: no park is marked paved from the paths inside it, and sand inside a golf course is sand, not a bunker.",
            "no cross-check of the water bodies against a government hydrography layer.",
        ],
    }
    out_path = city.file("lots-parks.json.gz")
    out = common.write_json_gz(out_path, {"meta": meta, **layers})
    kinds = ", ".join(f"{k} {v}" for k, v in sorted(c["greensByKind"].items(), key=lambda kv: (-kv[1], kv[0])))
    notice = common.notice_text(
        f"{city.id}-lots-parks.json.gz - {city.name} green areas, car parks and inland water",
        [b.notice_source()],
        f"{SCRIPT} ({LOTS_PARKS_VERSION}), from the lock {common.rel(city.lock_path)}",
        [("Output sha256", f"{out['sha256']} ({city.id}-lots-parks.json.gz, {out['bytes']} bytes)"),
         ("JSON sha256", f"{out['jsonSha256']} (the JSON inside, {out['jsonBytes']} bytes)")],
        [
            b.odbl_paragraph("leisure, landuse and natural green areas, amenity=parking areas and inland standing water"),
            f"Kept: {c['greens']} green areas ({kinds}),\n{c['lots']} car parks and {c['water']} inland water bodies ({c['waterM2']} m2). No names are carried. Every area is cut at the extent.",
            "Inland water is natural=water that the city file's shoreline rule does not count as open water,\n"
            f"kept where a point inside stands on the land of {city.id}-city.json.gz's boundary rings (built in the same\n"
            f"run from the same extract): {c['waterLeftOut']['openWater']} open-water areas, {c['waterLeftOut']['offLand']} areas off the land and {sum(c['waterLeftOut']['otherKinds'].values())} of other kinds\n"
            "(fountains, pools, streams, drains) are left out.",
            "The `ground` of a green and the kinds kept are this builder's own tag rules (meta.rules). Car-park\n"
            "driveway mouths and frontages, which San Francisco's file carries, are not derived.",
            b.repin_paragraph(),
        ],
    )
    notice_path = city.file("lots-parks.NOTICE.txt")
    common.write_atomic(notice_path, notice.encode("utf-8"))
    b.report("lots-parks", {"output": {"path": common.rel(out_path), **out}, "notice": common.rel(notice_path), **info})
    print(f"lots-parks: wrote {common.rel(out_path)} ({out['bytes']} bytes, sha256 {out['sha256']})")
    print(f"lots-parks: {c['greens']} greens, {c['lots']} car parks, {c['water']} inland water bodies")
    return info


def build_map_citywide(b):
    city = b.city
    layers, info = piers.build(city, b.region())
    boundary, _shore = b.shore()
    oracle = shoreline.Oracle(boundary, b.apron_m)
    over_water = 0
    for ring in info["rings"]:
        p = areas.interior_point(ring)
        if p is not None and not oracle.is_land(p[0], p[1]):
            over_water += 1
    n_rings, n_lines = len(layers["piers"]["len"]), len(layers["pierLines"]["len"])
    meta = {
        "version": f"{city.id}-{MAP_VERSION}",
        "generator": {"script": SCRIPT, "version": MAP_VERSION},
        "city": {"id": city.id, "name": city.name},
        "frame": common.AXES,
        "center": {"lat": city.frame.lat, "lon": city.frame.lon},
        "quantum": piers.QUANTUM_M,
        "encoding": "Each layer: len[i] vertices per feature; xy is one flat int array, feature-delta encoded (first vertex absolute, then deltas), times quantum = world metres. osm[i] names the OpenStreetMap feature.",
        "bbox": info["bbox"],
        "rules": {
            "piers": "man_made=" + " or ".join(piers.PIER_AREAS) + " mapped as an area (a closed way, or each outer ring of a multipolygon; inner rings dropped); whole where a vertex is inside the extent.",
            "pierLines": "man_made=pier mapped as an open way; whole where a vertex is inside the extent.",
        },
        "counts": {"piers": n_rings, "pierLines": n_lines, "piersByTag": info["byTag"], "piersFloating": info["floating"], "piersAreaM2": info["areaM2"], "pierLinesKm": info["lineKm"],
                   "piersOverWater": over_water, "holesDropped": info["holesDropped"], "tooSmall": info["tooSmall"]},
        "notAreas": info["notAreas"],
        "sources": [{**b.source_meta(), "producedBy": SCRIPT}],
        "notBuilt": [
            "names, land, water, greens, roads, buildings, pois, places, graph: the 2D map layers of San Francisco's file. Only the pier layers the engine's waterfront reads are built.",
        ],
    }
    out_path = city.file("map-citywide.json.gz")
    out = common.write_json_gz(out_path, {"meta": meta, **layers})
    notice = common.notice_text(
        f"{city.id}-map-citywide.json.gz - {city.name} piers and wharves (the pier layers of the citywide map)",
        [b.notice_source()],
        f"{SCRIPT} ({MAP_VERSION}), from the lock {common.rel(city.lock_path)}",
        [("Output sha256", f"{out['sha256']} ({city.id}-map-citywide.json.gz, {out['bytes']} bytes)"),
         ("JSON sha256", f"{out['jsonSha256']} (the JSON inside, {out['jsonBytes']} bytes)")],
        [
            b.odbl_paragraph("man_made=pier and man_made=breakwater outlines and pier lines"),
            f"Kept: {n_rings} pier and breakwater outlines ({info['areaM2']} m2; {over_water} with their middle over the water of\n"
            f"{city.id}-city.json.gz's boundary rings) and {n_lines} piers mapped as lines ({info['lineKm']} km), at {piers.QUANTUM_M} m. A feature is\n"
            "whole where one of its vertices is inside the extent. No names are carried.",
            "Only the `piers` and `pierLines` layers of San Francisco's citywide map are built; the 2D map's\n"
            "other layers are not in this file.",
            b.repin_paragraph(),
        ],
    )
    notice_path = city.file("map-citywide.NOTICE.txt")
    common.write_atomic(notice_path, notice.encode("utf-8"))
    report = {k: v for k, v in info.items() if k != "rings"}
    b.report("map-citywide", {"output": {"path": common.rel(out_path), **out}, "notice": common.rel(notice_path), "counts": meta["counts"], **report})
    print(f"map-citywide: wrote {common.rel(out_path)} ({out['bytes']} bytes, sha256 {out['sha256']})")
    print(f"map-citywide: {n_rings} pier outlines ({over_water} over water), {n_lines} pier lines")
    return info


KINDS = {"city": build_city_file, "lots-parks": build_lots_parks, "map-citywide": build_map_citywide}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--city", required=True, help="the city id (scripts/world-data/cities/<id>.json)")
    ap.add_argument("--only", choices=list(KINDS), action="append", help="build only this kind (repeatable)")
    ap.add_argument("--no-cache", action="store_true", help="read the raw extract again instead of the work cache")
    args = ap.parse_args()
    city = common.City(args.city)
    lock = common.load_lock(city)
    b = Build(city, lock, not args.no_cache)
    for kind in KINDS:
        if not args.only or kind in args.only:
            KINDS[kind](b)


if __name__ == "__main__":
    try:
        main()
    except common.BuildError as e:
        print(f"error: {e}", file=sys.stderr)
        sys.exit(1)
