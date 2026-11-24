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

Kinds built today: `city` (<id>-city.json.gz: roads, rail, signals, street
points and the land rings; no buildings yet).

Python 3 standard library only. Run with -I: raw inputs are untrusted data.
"""
import argparse
import json
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from eo_citydata import cityfile, common, osm, overlay, shoreline  # noqa: E402

SCRIPT = "scripts/world-data/build-city.py"
CITY_FILE_VERSION = "city-file-v1"
NODE_MARGIN_M = 500.0  # how far past the land box nodes are kept, so ways end well outside it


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


def build_city_file(city, lock, use_cache):
    apron_m = city.config["landApronM"]
    source_id = city.config["osmSource"]
    src_path, src = common.verify_source(city, lock, source_id)
    print(f"city: {source_id} verified ({src['bytes']} bytes, sha256 {src['sha256']})")
    cases = overlay.self_test()
    print(f"city: overlay self-test passed ({cases} cases)")
    region, cached = osm.load_region(city, src_path, src["sha256"], city.box_e7(apron_m + NODE_MARGIN_M), use_cache)
    print(f"city: extract read{' (from the work cache)' if cached else ''}: {len(region.nodes)} nodes, {len(region.ways)} ways, {len(region.relations)} relations")

    boundary, shore = shoreline.build(city, region, apron_m)
    checked = shoreline.check(city, boundary, shore, apron_m)
    ways = cityfile.build_ways(city, region)
    signals, street_points = cityfile.build_points(city, region)
    lift, lift_source = road_surface_lift(city)

    min_lat, max_lat, min_lon, max_lon = city.extent
    x0, z0, x1, z1 = city.window_m()
    roads = ways["roads"]
    by_class = {}
    for r in roads:
        by_class[r["highway"]] = by_class.get(r["highway"], 0) + 1
    source_meta = {
        "name": src["name"],
        "license": "ODbL 1.0",
        "licenseUrl": src["licenceUrl"],
        "attribution": src["attribution"],
        "url": src["url"],
        "sha256": src["sha256"],
        "bytes": src["bytes"],
        "retrieved": src["retrieved"],
    }
    omitted = [
        "detailBuildings / coarseBuildings: empty in this version; the buildings step fills them.",
        "roads[].lanes: present only where the way carries a lanes tag (San Francisco's file fills a class default; this one invents none).",
        "meta.streetDesign scales, sections and summary (streetScale, sidewalkScale, curbScale, building* and the per-class sections): values of the earlier San Francisco pipeline; not built.",
        "meta.streetDesign.overrides (DataSF sidewalk-width survey): no Sydney survey is ingested; absent.",
        "meta.streetDesign.civicAttributes (DataSF centrelines, bikeways, parking census, meters): no Sydney equivalent is ingested; absent.",
        "meta.streetDesign.composition (parking and cycle elements sized by a standards table): not built; the OpenStreetMap parking and cycleway tags are in wayTags instead, unsized.",
        "meta.tenancy, meta.buildingLevels, meta.buildingLocation: building layers; with the buildings step.",
        "meta.linkWays, meta.bridgeEnds, meta.frameMigration: San Francisco pipeline records with no Sydney counterpart.",
        "signals: OpenStreetMap highway=traffic_signals nodes, one per mapped node (not one per junction); no agency signal inventory is ingested.",
        "pedestrian areas (highway ways with area=yes: squares and malls mapped as polygons): left out of roads; no area layer is built yet.",
        "wharves and piers (man_made=pier): over water in the land rings and not yet a layer of their own.",
        "inland water (ponds, lakes, fountains): land in the boundary; no inland-water layer is built yet.",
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
            "detailBuildings": 0,
            "coarseBuildings": 0,
            "signals": len(signals),
            "sidewalkWays": len(ways["sidewalkWays"]),
            "crossingWays": len(ways["crossingWays"]),
            "railWays": len(ways["railWays"]),
            "roadsByClass": by_class,
        },
        "sources": [source_meta],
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
        "detailBuildings": [],
        "coarseBuildings": [],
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
    notice = common.notice_text(
        f"{city.id}-city.json.gz - {city.name} roads, rail ways, signals, sidewalks, crossings, street points and the land boundary (no buildings yet)",
        [{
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
        }],
        f"{SCRIPT} ({CITY_FILE_VERSION}), from the lock {common.rel(city.lock_path)}",
        [("Output sha256", f"{out['sha256']} ({city.id}-city.json.gz, {out['bytes']} bytes)"),
         ("JSON sha256", f"{out['jsonSha256']} (the JSON inside, {out['jsonBytes']} bytes)")],
        [
            "This file is a Derivative Database of OpenStreetMap, re-projected to local metres\n"
            f"(x east, z south, {city.id}-frame-south-v1) and cut to the extent lat {min_lat}..{max_lat},\n"
            f"lon {min_lon}..{max_lon}. The derived database is offered under the ODbL 1.0. Any public use\n"
            "must keep the attribution above and share derivative databases under the ODbL.",
            f"Kept: {len(roads)} road records ({ways['stats']['clippedWays']} ways cut at the extent), {len(ways['sidewalkWays'])} sidewalk ways,\n"
            f"{len(ways['crossingWays'])} crossing ways, {len(ways['railWays'])} rail ways, {len(signals)} traffic-signal nodes, {sum(street_points['counts'].values())} street points,\n"
            f"{len(boundary)} land rings ({shore['vertices']} vertices). No building is in this version.\n"
            "No contributor name, user id or changeset of the extract is read or kept.",
            "Land boundary: the extent grown by " + str(apron_m) + " m, minus the union of the OpenStreetMap open-water\n"
            "polygons listed in the file's meta.shoreline.features (natural=water with water=harbour, river\n"
            "or canal, or tidal=yes; natural=bay; natural=strait). Ponds, lakes, fountains, pools and graving\n"
            "docks stay land. Straight ring edges on the grown extent's sides are cuts, not shore.\n"
            + "\n".join(probe_lines),
            f"meta.streetDesign.roadSurfaceLift is the game's own value, read from {lift_source['file']}\n"
            f"({lift_source['pointer']}; sha256 {lift_source['sha256']}); it is not from OpenStreetMap.",
            "The pinned extract is one dated file of a URL whose content its publisher replaces. To rebuild\n"
            f"byte for byte you need that file (see {common.rel(city.data_dir)}/README.md, 'Re-pinning').",
        ],
    )
    notice_path = city.file("city.NOTICE.txt")
    common.write_atomic(notice_path, notice.encode("utf-8"))

    report = {
        "output": {"path": common.rel(out_path), **out},
        "notice": common.rel(notice_path),
        "counts": meta["counts"],
        "streetPoints": street_points["counts"],
        "roadStats": ways["stats"],
        "wayTagRecords": len(ways["wayTags"]),
        "laneTagRecords": len(ways["laneTags"]),
        "shoreline": {k: v for k, v in meta["shoreline"].items() if k not in ("method", "openWaterRule")},
    }
    os.makedirs(city.work_dir, exist_ok=True)
    common.write_atomic(os.path.join(city.work_dir, "build-report-city.json"), (json.dumps(report, indent=1, sort_keys=True, ensure_ascii=False) + "\n").encode("utf-8"))
    print(f"city: wrote {common.rel(out_path)} ({out['bytes']} bytes, sha256 {out['sha256']})")
    print(f"city: wrote {common.rel(notice_path)}")
    print(f"city: {len(roads)} roads, {len(ways['railWays'])} rail ways, {len(signals)} signals, {len(boundary)} land rings, land {shore['landKm2']} km2 of {shore['boxKm2']} km2")
    print("city: " + probe_lines[0].replace("\n", " "))
    for line in probe_lines[1:]:
        print("city:" + line)
    return report


KINDS = {"city": build_city_file}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--city", required=True, help="the city id (scripts/world-data/cities/<id>.json)")
    ap.add_argument("--only", choices=sorted(KINDS), action="append", help="build only this kind (repeatable)")
    ap.add_argument("--no-cache", action="store_true", help="read the raw extract again instead of the work cache")
    args = ap.parse_args()
    city = common.City(args.city)
    lock = common.load_lock(city)
    for kind in sorted(args.only or KINDS):
        KINDS[kind](city, lock, not args.no_cache)


if __name__ == "__main__":
    try:
        main()
    except common.BuildError as e:
        print(f"error: {e}", file=sys.stderr)
        sys.exit(1)
