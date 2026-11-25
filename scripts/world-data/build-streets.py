#!/usr/bin/env python3
"""Build a city's drawn-street contract (`eo-street-city-v1`) from its city file.

    python3 -I scripts/world-data/build-streets.py --city sydney --write
    python3 -I scripts/world-data/build-streets.py --city sydney --out <folder>
    python3 -I scripts/world-data/build-streets.py --score-sf --out <folder>

Reads the city's tracked city file (public/data/<id>/<id>-city.json.gz), the
street-standards table, the builder's rules
(eo_citydata/street-contract-rules.json) and the city's definition
(scripts/world-data/cities/<id>.json), and nothing else: no raw download and
no network.

`--city <id> --write` writes the city's tracked contract and its NOTICE,

    public/data/<id>/<id>-street-city.json.gz      the contract, as the engine's loader reads it
    public/data/<id>/<id>-street-city.NOTICE.txt   source, licence, attribution, digests, rules and counts

and the build report (counts, tiers, the table values read, the selection)
into the city's work folder under external/, which is not tracked.
`--city <id> --out <folder>` writes the same contract and the report into a
folder outside public/ and no NOTICE: a scratch build. `--all-ways` (with
`--out` only) skips the selection and writes a segment for every way of the
city file, which is what the builder's core gives and no city's contract.

A city's contract is written as RUNS of edges: the edges of a way are joined
into one segment through every vertex where no other segment ends, so a bend
lies inside a segment and the engine mitres it (eo_citydata/streets.py
`join_runs`; the NOTICE counts what was joined and what was left). The
engine draws each segment as a strip with square ends, so a bend between two
segments is a wedge with no paving. `--edge-segments` (with `--out` only)
writes one two-point segment per centreline edge instead, the shape of the
frozen export, with every such bend left open.

`--city` first checks the city file: its digest must be the one its NOTICE
records, and the OpenStreetMap extract it names must be the one the city's
sources lock pins. A city file from another extract, or one edited by hand,
is refused. The contract's NOTICE carries that extract's digest as its
source; the sources lock itself is not changed (a contract is a built file,
not a raw input).

Which ways get a drawn street is `selection` of the rules file: at-grade
vehicle streets, with each rule that leaves a way undrawn counted in the
NOTICE. Bridges and tunnels are never drawn.

`--score-sf` runs the same core, without the selection and with a segment
per edge, on San Francisco's
city file read as OpenStreetMap alone, so the result can be scored against
the frozen contract the engine ships
(scripts/verify/score-street-contract.py). San Francisco's own contract is
that frozen file and is never written by this script.

Every kerb-to-kerb width written is an ESTIMATE (see
eo_citydata/streets.py). The same inputs give the same bytes.

Python 3 standard library only. Run with -I.
"""
import argparse
import gzip
import json
import os
import re
import sys
import textwrap

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from eo_citydata import common, streets  # noqa: E402

SCRIPT = "scripts/world-data/build-streets.py"
SF_CITY_FILE = "public/data/sf/sf-city.json.gz"
OUTPUT_LINE = re.compile(r"^Output sha256:\s+([0-9a-f]{64})\b", re.M)
RULE_INDENT = "          "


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


def walk_corridor(city):
    """The city definition's walk corridor in the city's frame (min x, min z,
    max x, max z), or None: the box the selection reports lost road inside."""
    box = city.config.get("streets", {}).get("walkCorridor")
    if box is None:
        return None
    x0, z1 = city.frame.project(box["minLat"], box["minLon"])
    x1, z0 = city.frame.project(box["maxLat"], box["maxLon"])
    return tuple(common.num(v) for v in (x0, z0, x1, z1))


def wrap(text, indent=""):
    """`text` as lines of textwrap's own default width, each after `indent`."""
    return "\n".join(textwrap.wrap(text, initial_indent=indent, subsequent_indent=indent, break_long_words=False, break_on_hyphens=False))


def notice(city, entry, report, rules, table):
    """The contract's NOTICE: what verify-city-data.py checks (the output
    digests, the source digest the lock pins, the digest of every tracked
    input named) and what a reader needs to judge the file."""
    out, inputs, sel, c = report["output"], report["inputs"], report["selection"], report["counts"]
    whole, drawn = sel["cityFile"], sel["drawn"]
    min_lat, max_lat, min_lon, max_lon = city.extent
    source = {
        "name": entry["name"], "url": entry["url"],
        "retrieved": entry["retrieved"] + (f" (server file dated {entry['serverLastModified']})" if entry.get("serverLastModified") else ""),
        "sha256": entry["sha256"], "bytes": entry["bytes"], "licence": entry["licence"], "licenceUrl": entry["licenceUrl"],
        "attribution": f"{entry['attribution']} - {entry['attributionUrl']}",
        "lines": ["               Contains information from OpenStreetMap, which is made available here under the",
                  "               Open Database License (ODbL) 1.0."],
    }
    rule_lines = []
    for u in sel["undrawn"]:
        inside = f"; {u['atGradeVehicleMetresInCorridor']} m of that in the walk corridor" if "atGradeVehicleMetresInCorridor" in u else ""
        rule_lines.append(f"  {u['rule']:<17} {u['ways']:>6} ways {u['km']:>9} km   losing a ribbon: {u['atGradeVehicleWays']} ways, {u['atGradeVehicleKm']} km{inside}\n"
                          + wrap(u["what"], RULE_INDENT))
    layer = sel["drawnAtGradeWithALayerTag"]
    tiers = []
    for field, cells in report["tiers"].items():
        tiers.append(f"  {field:<14} " + ", ".join(f"{tier} {cells[tier]['segments']} segments ({cells[tier]['km']} km)" for tier in streets.TIERS if tier in cells))
    topo = report["topology"]
    runs, bends = report["runs"], report["openBends"]
    joined = runs["counts"]
    corridor = sel.get("corridor")
    moved = report["signalMoveMetres"]
    paragraphs = [
        wrap(f"This file is a Derivative Database of OpenStreetMap: the at-grade vehicle streets of {common.rel(city.file('city.json.gz'))}, as centreline segments "
             f"(runs of a way's edges), each with a cross-section, in local metres (x east, z south, {city.id}-frame-south-v1) for the extent lat {min_lat}..{max_lat}, "
             f"lon {min_lon}..{max_lon}. The derived database is offered under the ODbL 1.0. Any public use must keep the attribution above and share derivative "
             "databases under the ODbL. No contributor name, user id or changeset of the extract is read or kept."),
        "Inputs, all tracked (the extract above is read only through the city file\nbuilt from it):\n"
        + "\n".join(f"  ({inputs[key]['file']}, sha256 {inputs[key]['sha256']})" for key in ("cityFile", "standardsTable", "rules", "streetOptions"))
        + f"\n  {common.rel(city.config_path)}, for the walk corridor named below and nothing else",
        wrap(f"Kept: {c['segments']} segments of {c['ways']} ways, {c['intersections']} signalised junction records, {c['crossings']} crossing ways and "
             f"{c['crossingNodes']} crossing nodes (crossings as the city file carries them, unchanged)."),
        wrap("WIDTHS ARE ESTIMATES. No carriageway was measured. A kerb-to-kerb width is the way's lane count times a lane width of the street-standards table, plus the "
             "parking and cycle bands its tags name, each a table width. The same rules run on San Francisco's OpenStreetMap data give the kerb-to-kerb "
             "width of San Francisco's own surveyed contract on about three street segments in ten (native/README.md, 'The street-contract builder')."),
        wrap(f"Borrowed values. Every street dimension and default speed is an entry of {inputs['standardsTable']['file']}, California's table, which this city reads "
             "under the one 'jurisdiction table not yet authored' record of native/eo-data/src/standards.rs: the values are California's, not New South "
             "Wales's. A way of a trunk or motorway class takes California's State-route lane width, because the engine's rule for a State route reads the "
             "class (eo_data::standards::is_sf_state_route); that is no statement about who maintains the road."),
        wrap("Where each value comes from, by segments and length. survey: the way's own OpenStreetMap tag. borrowed: an entry of the table. inferred: a rule of "
             "the builder where the survey says nothing.") + "\n" + "\n".join(tiers),
        wrap(f"Selection. {whole['ways']} ways ({whole['km']} km) are in the city file; {drawn['ways']} ({drawn['km']} km) are drawn. Of the {whole['atGradeVehicleWays']} "
             f"at-grade vehicle ways ({whole['atGradeVehicleKm']} km: a vehicle class with neither bridge nor tunnel), {drawn['atGradeVehicleWays']} ({drawn['atGradeVehicleKm']} km) "
             "are drawn. The engine draws an at-grade vehicle way as a plain ribbon for a city with no contract and draws no ribbon once the city has one, so an "
             "at-grade vehicle way left undrawn here is road the city shows without streets and loses with them."
             + (f" The walk corridor is the box \"{city.config['streets']['walkCorridor']['name']}\" of the city definition "
                f"(x {corridor['minX']}..{corridor['maxX']}, z {corridor['minZ']}..{corridor['maxZ']})." if corridor else "")
             + " Undrawn, by the first rule that takes the way:") + "\n" + "\n".join(rule_lines),
        wrap(f"Drawn at grade with a layer tag: {len(layer)} ways carry a layer other than 0 with neither bridge nor tunnel; each is drawn on the ground. "
             "Their OpenStreetMap way ids: " + (", ".join(w["way"] for w in layer) or "none") + "."),
        wrap(f"Footways (inferred). A footway is held back to the nearest building outline of the city file ({topo.get('footway sides held back to a building', 0)} segment sides; "
             f"{topo.get('footway sides with no room before a building', 0)} with no room left, written as none), to the other carriageway of a dual road, a one-way way of the same name "
             f"running the other way ({topo.get('footway sides held back to the other carriageway of a dual road', 0)} sides), and left out on the inside of a roundabout "
             f"({topo.get('footway sides left out inside a roundabout', 0)} sides). On {topo.get('segment sides whose carriageway meets a building outline', 0)} segment sides the estimated "
             "carriageway itself reaches a building outline; nothing is narrowed for that."),
        wrap(f"Segments and bends (inferred joints). The engine draws each segment as its own strip with square ends and mitres a bend only inside a segment, so a "
             f"bend between two segments leaves a wedge with no paving on its outside. The {runs['edgePieces']} centreline edges are therefore joined into "
             f"{runs['segments']} segments: {joined.get('bends inside a segment', 0)} vertices lie inside a segment. Where the two sides of a bend keep different footways, "
             f"both take the narrower and the joint is moved onto the straight beside the bend ({joined.get('joints within a way moved off a bend', 0)} times); where two "
             f"ways meet at a bend, one of them draws the bend and the other's first stretch, at most {common.num(rules.joins['jointOffBendM'])} m, with its own cross-section "
             f"({joined.get('joints between two ways moved off a bend', 0)} times). A moved joint is a place the survey has no vertex at. Left as a joint between two "
             f"segments: {joined.get('bends sharper than the limit, left at a joint', 0)} bends sharper than {common.num(rules.joins['maxMitredTurnDeg'])} degrees and "
             f"{joined.get('bends between two ways left at a joint (no edge beside it has room for a joint)', 0)} bends between two ways with no room for a joint beside them. "
             f"In all {bends['bendsBetweenTwoSegments']} bends between two segments stay open by {common.num(rules.joins['countedGapM'])} m or more at the edge of the paving, "
             f"{bends['ofThemWithAFootway']} of them beside a footway (a segment per edge would leave {report['openBendsPerEdge']['bendsBetweenTwoSegments']} and "
             f"{report['openBendsPerEdge']['ofThemWithAFootway']})."),
        wrap(f"Signals (inferred positions). The city file carries {c['signalsInCityFile']} traffic-signal nodes, most of them mapped on an approach and not on the junction. "
             "Each is given to the nearest vertex where three or more drawn segment ends meet, within the simulation's own junction distance: "
             f"{topo.get('signals on their junction vertex (survey)', 0)} already lie on such a vertex (resolved, survey), {topo.get('signals moved onto a junction vertex (inferred)', 0)} "
             f"are moved onto one (resolved, inferred; median {common.num(moved['median'] or 0)} m, at most {common.num(moved['max'] or 0)} m) and "
             f"{topo.get('signals with no junction of paved segments in reach (left out)', 0)} have no such vertex in reach (unresolved, left out). They make {c['intersections']} "
             "junction records. On each record `moved` is how many signals were moved onto it and `tier` is `survey` where a signal node lies on the vertex itself, else `inferred`; "
             "the engine reads neither."),
        "Rebuild: python3 -I scripts/world-data/build-streets.py --city " + city.id + " --write\n         (the same inputs give the same bytes)\n"
        f"Check:   python3 -I scripts/verify/verify-city-data.py --city {city.id}",
    ]
    return common.notice_text(
        f"{city.id}-street-city.json.gz - {city.name} drawn streets: the at-grade vehicle streets the selection rules leave drawn, as centreline segments with an estimated cross-section, the signalised junctions and the crossings",
        [source],
        f"{SCRIPT} ({rules.contract['version']}, rules {rules.doc['version']}), from {common.rel(city.file('city.json.gz'))}",
        [("Output sha256", f"{out['sha256']} ({out['file']}, {out['bytes']} bytes)"),
         ("JSON sha256", f"{out['jsonSha256']} (the JSON inside, {out['jsonBytes']} bytes)")],
        paragraphs)


def main():
    ap = argparse.ArgumentParser(description="Build a city's drawn-street contract from its city file.")
    which = ap.add_mutually_exclusive_group(required=True)
    which.add_argument("--city", help="a city of scripts/world-data/cities/")
    which.add_argument("--score-sf", action="store_true", help="San Francisco's city file read as OpenStreetMap alone, for scoring")
    where = ap.add_mutually_exclusive_group(required=True)
    where.add_argument("--out", help="folder to write a scratch build into (outside public/)")
    where.add_argument("--write", action="store_true", help="write the city's tracked contract and its NOTICE (with --city)")
    ap.add_argument("--all-ways", action="store_true", help="with --out: no selection, a segment for every way of the city file")
    ap.add_argument("--no-footprint-clamp", action="store_true", help="with --out: leave every footway at its table width, even into a building")
    ap.add_argument("--edge-segments", action="store_true", help="with --out: one two-point segment per centreline edge, every bend between two left open")
    args = ap.parse_args()
    try:
        if args.write and (args.score_sf or args.all_ways or args.no_footprint_clamp or args.edge_segments):
            raise common.BuildError("--write builds a city's tracked contract: it takes --city and no variant")
        public = os.path.join(common.REPO_ROOT, "public")
        if args.out:
            out_dir = os.path.abspath(args.out)
            if out_dir == public or out_dir.startswith(public + os.sep):
                raise common.BuildError("--out is inside public/: a tracked contract is written with --write")
        rules = streets.Rules()
        table = streets.Table(os.path.join(common.REPO_ROOT, rules.doc["standardsTable"]["file"]))
        inputs = {}
        city = selection = None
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
            if not args.all_ways:
                source, selection = streets.select(source, rules, corridor=walk_corridor(city))
        inputs["cityFile"] = {"file": common.rel(path), "sha256": digest}
        inputs["standardsTable"] = {"file": common.rel(table.path), "sha256": table.sha256}
        inputs["rules"] = {"file": common.rel(rules.path), "sha256": rules.sha256}
        inputs["streetOptions"] = {"file": rules.options_file, "sha256": rules.options_sha256}
        runs = not (args.score_sf or args.edge_segments)
        contract, report = streets.build(source, rules, table, clamp=not args.no_footprint_clamp, runs=runs)
        if runs:
            # what a segment per edge would leave open, for the NOTICE's comparison.
            report["openBendsPerEdge"] = streets.build(source, rules, table, clamp=not args.no_footprint_clamp)[1]["openBends"]
        packed, raw = streets.contract_bytes(contract)
        name = f"{source['city']}-street-city"
        report["producedBy"] = SCRIPT
        report["inputs"] = inputs
        report["output"] = {"file": name + ".json.gz", "sha256": common.sha256_bytes(packed), "bytes": len(packed), "jsonSha256": common.sha256_bytes(raw), "jsonBytes": len(raw)}
        if selection is not None:
            report["selection"] = selection
        report_bytes = (json.dumps(report, indent=1, sort_keys=True, ensure_ascii=False) + "\n").encode("utf-8")
        if args.write:
            common.write_atomic(city.file("street-city.json.gz"), packed)
            common.write_atomic(city.file("street-city.NOTICE.txt"), notice(city, entry, report, rules, table).encode("utf-8"))
            common.write_atomic(os.path.join(city.work_dir, "build-report-street-city.json"), report_bytes)
        else:
            common.write_atomic(os.path.join(out_dir, name + ".json.gz"), packed)
            common.write_atomic(os.path.join(out_dir, name + ".report.json"), report_bytes)
        c = report["counts"]
        print(f"{name}.json.gz: {c['segments']} segments of {c['ways']} ways, {c['intersections']} signalised junctions, {c['crossings']} crossings, "
              f"{c['crossingNodes']} crossing nodes; identities held on {report['identities']['checkedSegments']} segments")
        for what, n in report["topology"].items():
            print(f"  {what}: {n}")
        if runs:
            print(f"  runs: {report['runs']['edgePieces']} centreline edges joined into {report['runs']['segments']} segments")
            for what, n in report["runs"]["counts"].items():
                print(f"  runs: {what}: {n}")
        bends = report["openBends"]
        print(f"  bends between two segments left open: {bends['bendsBetweenTwoSegments']}, {bends['ofThemWithAFootway']} of them beside a footway"
              + (f" (a segment per edge would leave {report['openBendsPerEdge']['bendsBetweenTwoSegments']} and {report['openBendsPerEdge']['ofThemWithAFootway']})" if runs else ""))
        if selection is not None:
            d, whole = selection["drawn"], selection["cityFile"]
            print(f"  drawn: {d['ways']} of {whole['ways']} ways, {d['km']} of {whole['km']} km; at-grade vehicle ways {d['atGradeVehicleWays']} of {whole['atGradeVehicleWays']} "
                  f"({d['atGradeVehicleKm']} of {whole['atGradeVehicleKm']} km); {len(selection['drawnAtGradeWithALayerTag'])} drawn at grade with a layer tag")
            for u in selection["undrawn"]:
                inside = f", {u['atGradeVehicleMetresInCorridor']} m of it in the walk corridor" if "atGradeVehicleMetresInCorridor" in u else ""
                print(f"  undrawn [{u['rule']}]: {u['ways']} ways, {u['km']} km; at-grade vehicle road that loses its ribbon: {u['atGradeVehicleWays']} ways, {u['atGradeVehicleKm']} km{inside}")
        print(f"  widths are estimates; sha256 {report['output']['sha256']} ({len(packed)} bytes)")
    except common.BuildError as e:
        print(f"build-streets: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
