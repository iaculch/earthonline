#!/usr/bin/env python3
"""Build a city's drawn-street contract (`eo-street-city-v1`) from its city file.

    python3 -I scripts/world-data/build-streets.py --city sydney --out <folder>
    python3 -I scripts/world-data/build-streets.py --score-sf --out <folder>

Reads the city's tracked city file (public/data/<id>/<id>-city.json.gz), the
street-standards table and the builder's rules
(eo_citydata/street-contract-rules.json), and nothing else: no raw download
and no network. Writes into `--out`

    <id>-street-city.json.gz        the contract, as the engine's loader reads it
    <id>-street-city.report.json    counts, tiers, the table values read, digests

`--city` first checks the city file: its digest must be the one its NOTICE
records, and the OpenStreetMap extract it names must be the one the city's
sources lock pins. A city file from another extract, or one edited by hand,
is refused.

`--score-sf` runs the same rules on San Francisco's city file read as
OpenStreetMap alone, so the result can be scored against the frozen contract
the engine ships (scripts/verify/score-street-contract.py). San Francisco's
own contract is that frozen file and is never written by this script.

The folder must be outside public/: this script does not yet write a city's
tracked contract or its NOTICE. Every kerb-to-kerb width it writes is an
ESTIMATE (see eo_citydata/streets.py). The same inputs give the same bytes.

Python 3 standard library only. Run with -I.
"""
import argparse
import gzip
import json
import os
import re
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from eo_citydata import common, streets  # noqa: E402

SCRIPT = "scripts/world-data/build-streets.py"
SF_CITY_FILE = "public/data/sf/sf-city.json.gz"
OUTPUT_LINE = re.compile(r"^Output sha256:\s+([0-9a-f]{64})\b", re.M)


def read_city_file(path):
    with gzip.open(path, "rb") as f:
        return json.load(f)


def checked_city_file(city):
    """The city's city file, after its digest is checked against its NOTICE
    and the extract it names against the sources lock. Returns (path, digest,
    the lock's entry of the extract)."""
    path = city.file("city.json.gz")
    notice = city.file("city.NOTICE.txt")
    for needed in (path, notice):
        if not os.path.isfile(needed):
            raise common.BuildError(f"{common.rel(needed)} is missing; build it first: python3 -I scripts/world-data/build-city.py --city {city.id}")
    digest = common.sha256_file(path)
    with open(notice, encoding="utf-8") as f:
        recorded = OUTPUT_LINE.search(f.read())
    if recorded is None or recorded.group(1) != digest:
        raise common.BuildError(f"{common.rel(path)} has sha256 {digest}, which is not the Output sha256 of {common.rel(notice)}: not the built file")
    lock = common.load_lock(city)
    source_id = city.config["osmSource"]
    entry = lock.get("sources", {}).get(source_id)
    if entry is None or not entry.get("sha256"):
        raise common.BuildError(f'{common.rel(city.lock_path)} pins no "{source_id}"')
    return path, digest, entry


def check_extract(city, city_file, entry):
    named = [s.get("sha256") for s in city_file["meta"].get("sources", [])]
    if entry["sha256"] not in named:
        raise common.BuildError(f"{common.rel(city.file('city.json.gz'))} was not built from the extract the lock pins (sha256 {entry['sha256']}); "
                                f"rebuild it: python3 -I scripts/world-data/build-city.py --city {city.id}")


def main():
    ap = argparse.ArgumentParser(description="Build a city's drawn-street contract from its city file.")
    which = ap.add_mutually_exclusive_group(required=True)
    which.add_argument("--city", help="a city of scripts/world-data/cities/")
    which.add_argument("--score-sf", action="store_true", help="San Francisco's city file read as OpenStreetMap alone, for scoring")
    ap.add_argument("--out", required=True, help="folder to write into (outside public/)")
    ap.add_argument("--no-footprint-clamp", action="store_true", help="leave every footway at its table width, even into a building")
    args = ap.parse_args()
    try:
        out_dir = os.path.abspath(args.out)
        public = os.path.join(common.REPO_ROOT, "public")
        if out_dir == public or out_dir.startswith(public + os.sep):
            raise common.BuildError("--out is inside public/: this script does not write a tracked contract")
        rules = streets.Rules()
        table = streets.Table(os.path.join(common.REPO_ROOT, rules.doc["standardsTable"]["file"]))
        inputs = {}
        if args.score_sf:
            path = os.path.join(common.REPO_ROOT, SF_CITY_FILE)
            digest = common.sha256_file(path)
            source = streets.source_of_sf_city_file(read_city_file(path), rules)
        else:
            city = common.City(args.city)
            path, digest, entry = checked_city_file(city)
            city_file = read_city_file(path)
            check_extract(city, city_file, entry)
            inputs["extract"] = {"source": city.config["osmSource"], "sha256": entry["sha256"], "bytes": entry["bytes"], "lock": common.rel(city.lock_path)}
            print(f"{common.rel(path)} verified (sha256 {digest}; extract {entry['sha256']})")
            source = streets.source_of_osm_city_file(city_file, rules)
        inputs["cityFile"] = {"file": common.rel(path), "sha256": digest}
        inputs["standardsTable"] = {"file": common.rel(table.path), "sha256": table.sha256}
        inputs["rules"] = {"file": common.rel(rules.path), "sha256": rules.sha256}
        inputs["streetOptions"] = {"file": rules.options_file, "sha256": rules.options_sha256}
        contract, report = streets.build(source, rules, table, clamp=not args.no_footprint_clamp)
        packed, raw = streets.contract_bytes(contract)
        name = f"{source['city']}-street-city"
        common.write_atomic(os.path.join(out_dir, name + ".json.gz"), packed)
        report["producedBy"] = SCRIPT
        report["inputs"] = inputs
        report["output"] = {"file": name + ".json.gz", "sha256": common.sha256_bytes(packed), "bytes": len(packed), "jsonSha256": common.sha256_bytes(raw), "jsonBytes": len(raw)}
        common.write_atomic(os.path.join(out_dir, name + ".report.json"), (json.dumps(report, indent=1, sort_keys=True, ensure_ascii=False) + "\n").encode("utf-8"))
        c = report["counts"]
        print(f"{name}.json.gz: {c['segments']} segments of {c['ways']} ways, {c['intersections']} signalised junctions, {c['crossings']} crossings, "
              f"{c['crossingNodes']} crossing nodes; identities held on {report['identities']['checkedSegments']} segments")
        for what, n in report["topology"].items():
            print(f"  {what}: {n}")
        print(f"  widths are estimates; sha256 {report['output']['sha256']} ({len(packed)} bytes)")
    except common.BuildError as e:
        print(f"build-streets: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
