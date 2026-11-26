#!/usr/bin/env python3
"""Build a city's landmark data and its grade-separated road segments.

    python3 -I scripts/world-data/build-landmarks.py --city sydney --write
    python3 -I scripts/world-data/build-landmarks.py --city sydney --out <folder>

Reads the pinned OpenStreetMap extract (through the region the city builder
caches in the city's work folder; its digest is checked against the sources
lock first), the city's tracked city file, elevation grid, drawn-street
contract and pier file, the street-standards table, the engine's street
options and the two rules files (eo_citydata/landmark-rules.json,
eo_citydata/street-contract-rules.json). No network, and no input that is
not locked or tracked.

`--city <id> --write` writes the two tracked files and their NOTICEs,

    public/data/<id>/<id>-landmarks.json.gz        the harbour bridge, the Opera House, the quay, the station floor
    public/data/<id>/<id>-landmarks.NOTICE.txt
    public/data/<id>/<id>-structures.json.gz       the kept bridge ways as separated segments (eo-street-city-v1)
    public/data/<id>/<id>-structures.NOTICE.txt

and the build report into the city's work folder under external/, which is
not tracked. `--city <id> --out <folder>` writes the two files and the
report into a folder outside public/ and no NOTICE: a scratch build.

Every tracked input is checked first: its digest must be the one its own
NOTICE records, the city file must come from the extract the lock pins, and
the street contract must hold exactly the ways the selection draws.

Every height that is not an OpenStreetMap tag is INFERRED by a rule of
landmark-rules.json and every width is an estimate (see
eo_citydata/landmarks.py). The same inputs give the same bytes.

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

from eo_citydata import common, landmarks, osm, streets  # noqa: E402

SCRIPT = "scripts/world-data/build-landmarks.py"
OUTPUT_LINE = re.compile(r"^Output sha256:\s+([0-9a-f]{64})\b", re.M)
TRACKED_INPUTS = (("cityFile", "city.json.gz", "city.NOTICE.txt"), ("elevation", "elevation.bin.gz", "elevation.NOTICE.txt"),
                  ("streetContract", "street-city.json.gz", "street-city.NOTICE.txt"), ("pierFile", "map-citywide.json.gz", "map-citywide.NOTICE.txt"))
INDENT = "  "
RULE_INDENT = "          "


def read_gz(path):
    with gzip.open(path, "rb") as f:
        return json.load(f)


def checked(city, kind, notice):
    """A tracked built file of the city, after its digest is checked against
    its own NOTICE. Returns (path, digest)."""
    path, notice_path = city.file(kind), city.file(notice)
    for needed in (path, notice_path):
        if not os.path.isfile(needed):
            raise common.BuildError(f"{common.rel(needed)} is missing; build it first")
    digest = common.sha256_file(path)
    with open(notice_path, encoding="utf-8") as f:
        recorded = OUTPUT_LINE.search(f.read())
    if recorded is None or recorded.group(1) != digest:
        raise common.BuildError(f"{common.rel(path)} has sha256 {digest}, which is not the Output sha256 of {common.rel(notice_path)}: not the built file")
    return path, digest


def wrap(text, indent=""):
    return "\n".join(textwrap.wrap(text, initial_indent=indent, subsequent_indent=indent, break_long_words=False, break_on_hyphens=False))


def source_block(entry, osm_source=True):
    block = {
        "name": entry["name"], "url": entry["url"],
        "retrieved": entry["retrieved"] + (f" (server file dated {entry['serverLastModified']})" if entry.get("serverLastModified") else ""),
        "sha256": entry["sha256"], "bytes": entry["bytes"], "licence": entry["licence"], "licenceUrl": entry["licenceUrl"],
        "attribution": f"{entry['attribution']} - {entry['attributionUrl']}",
    }
    if osm_source:
        block["lines"] = ["               Contains information from OpenStreetMap, which is made available here under the",
                          "               Open Database License (ODbL) 1.0."]
    else:
        block["lines"] = ["               Read only through the tracked elevation grid built from it (its heights are in this file's heights)."]
    return block


def inputs_paragraph(inputs, keys, lead):
    return lead + "\n" + "\n".join(f"{INDENT}({inputs[key]['file']}, sha256 {inputs[key]['sha256']})" for key in keys)


def dimension_lines(rules, prefix):
    out = []
    for d in rules.doc["dimensions"]:
        if not d["name"].startswith(prefix):
            continue
        out.append(wrap(f"{d['name']} ({d['tier']}): {d['formula']}.", INDENT))
        for c in d["constants"]:
            out.append(wrap(f"- {c['what']}: {c['origin']}", INDENT * 2))
        for r in d.get("rejected", []):
            out.append(wrap(f"- rejected: {r}", INDENT * 2))
    return "\n".join(out)


def uncleared_lines(rules, prefix):
    return "\n".join(wrap(f"{u['for']}: {u['source']}.", INDENT) for u in rules.doc["uncleared"] if prefix in u["for"])


def gate_paragraphs(rules):
    gate = rules.doc.get("gate")
    if not gate:
        return [wrap("The engine gate. No run of the engine's structures census on this file is recorded in the rules file yet: nothing here says what the engine builds of it.")]
    out = [wrap(f"The engine gate ({gate['recorded']}, engine at commit {gate['engineCommit']}; a record of one run of the engine's structures census on this file's segments, "
                "added to the at-grade contract, kept in the rules file and printed here; it is not a property of the data and a later engine may build more or less). "
                + gate["summary"])]
    out.append("Chains by family (built / held by reason, metres):\n" + "\n".join(wrap(f"{row['family']}: {row['result']}", INDENT) for row in gate["families"]))
    out.append("Decisions taken at the gate:\n" + "\n".join(wrap(f"- {d}", INDENT) for d in gate["decisions"]))
    return out


def structures_notice(city, entry, report, rules, srules, outputs, inputs):
    p, s = report["partition"], report["structures"]
    rule_lines = "\n".join(f"{INDENT}{u['rule']:<26} {u['ways']:>4} ways {u['km']:>8} km\n" + wrap(u["what"], RULE_INDENT) for u in p["leftOut"])
    only = p["structureOnly"]
    lanes = s["lanesOrigin"]
    paragraphs = [
        wrap(f"This file is a Derivative Database of OpenStreetMap: the grade-separated vehicle ways of {inputs['cityFile']['file']} that the at-grade drawn-street contract "
             f"({inputs['streetContract']['file']}) leaves out and the rules below keep, cut into one segment per centreline edge, each with a cross-section and every one "
             f"marked separated, in the contract's own layout ({srules.contract['version']}) and frame. The derived database is offered under the ODbL 1.0. Any public use must "
             "keep the attribution above and share derivative databases under the ODbL. No contributor name, user id or changeset of the extract is read or kept."),
        inputs_paragraph(inputs, ("cityFile", "streetContract", "elevation", "standardsTable", "rules", "streetRules", "streetOptions"),
                         "Inputs, all tracked (the extract above is read through the city file built from it, and directly\nfor the tags the city file does not carry):"),
        wrap(f"Kept: {s['counts']['segments']} segments of {s['counts']['ways']} ways. Segment ids are `{city.id}-structure-<n>`, so none repeats an id of the at-grade contract; "
             "no junction record, crossing or crossing node is in this file."),
        wrap(f"The partition. The city file has {p['structureWays']['ways']} bridge and tunnel ways of a vehicle class ({p['structureWays']['km']} km). "
             f"{p['kept']['ways']} ({p['kept']['km']} km) are kept. Left out, by the first rule that takes the way:") + "\n" + rule_lines,
        wrap(f"Kept and left out add up: {p['kept']['ways']} + {' + '.join(str(u['ways']) for u in p['leftOut'])} = {p['structureWays']['ways']} ways, "
             f"{p['kept']['metres']} + {' + '.join(str(u['metres']) for u in p['leftOut'])} m of {p['structureWays']['metres']} m."),
        wrap(f"At-grade pieces. {only['note']} Of the {only['inTheContractsRule']['ways']} such ways ({only['inTheContractsRule']['km']} km), {only['kept']['ways']} "
             f"({only['kept']['km']} km) are kept and {len(only['leftOutIds'])} left out ("
             + ("; ".join(f"{why}: {n}" for why, n in only["leftOut"].items()) or "none") + "). The engine reads a separated segment whose road is neither a bridge nor a tunnel "
             "as a deck on layer 1 (eo-structures chains.rs `level_of`), which follows the ground where nothing is under it."),
        wrap("Through a building. The swept deck is tested against " + str(p["obstacles"].get("obstacles", 0)) + " building outlines of the city file ("
             + "; ".join(f"{n} {what}" for what, n in p["obstacles"].items() if what != "obstacles") + "). Left out by the rule: "
             + ("; ".join(f"way {way} (share {d['share']}, outlines {', '.join(d['outlines'])})" for way, d in p["leftOutThroughABuilding"].items()) or "none")
             + f". Kept with part of their swept deck inside an outline: {len(p['sweptAgainstBuildings'])} ways, the largest share "
             + (str(max(d["share"] for d in p["sweptAgainstBuildings"].values())) if p["sweptAgainstBuildings"] else "0") + "."),
        wrap("Ends. " + p["endRule"] + " Ends of kept ways: " + "; ".join(f"{n} {what}" for what, n in p["deadEnds"].items()) + "."),
        wrap("WIDTHS ARE ESTIMATES AND INHERIT THE STREET CONTRACT'S UNSETTLED RULES. No deck was measured. A kerb-to-kerb width is the way's lane count times a lane width of "
             "the street-standards table plus ramp shoulders, by the same function the street contract uses (eo_citydata/streets.py `cross_section`), with no footway "
             "held back to a building line. Where the lane count comes from: "
             + "; ".join(f"{streets_origin(o)}: {row['ways']} ways, {row['segments']} segments ({row['km']} km)" for o, row in lanes.items())
             + f". Two-way ways tagged lanes=1, which the street contract writes two lanes wide: {s['twoWayWaysTaggedOneLane']['ways']} ways, "
             f"{s['twoWayWaysTaggedOneLane']['segments']} segments. Lane counts written that are not the way's tag: {s['lanesTagNotWritten']['ways']} ways, "
             f"{s['lanesTagNotWritten']['segments']} segments. Both rules are open questions of the street contract "
             f"({common.rel(city.file('street-city.NOTICE.txt'))}); this file takes whatever they are settled as when it is rebuilt."),
        wrap(f"Borrowed values. Every dimension is an entry of {inputs['standardsTable']['file']}, California's table, read under the one 'jurisdiction table not yet "
             "authored' record of native/eo-data/src/standards.rs: the values are California's, not New South Wales's. Table values read: "
             + "; ".join(f"{v['id']}{' [' + v['key'] + ']' if v['key'] else ''} = {v['metricValue']}" for v in s["tableValuesRead"]) + "."),
    ] + gate_paragraphs(rules) + [
        "Rebuild: python3 -I scripts/world-data/build-landmarks.py --city " + city.id + " --write\n         (the same inputs give the same bytes)\n"
        f"Check:   python3 -I scripts/verify/verify-city-data.py --city {city.id}",
    ]
    return common.notice_text(
        f"{city.id}-structures.json.gz - {city.name} grade-separated road segments: the bridge ways the at-grade drawn-street contract leaves out and the partition rules keep, as separated centreline segments with an estimated cross-section",
        [source_block(entry)],
        f"{SCRIPT} ({srules.contract['version']}, rules {rules.doc['version']} and {srules.doc['version']}), from {inputs['cityFile']['file']}",
        [("Output sha256", f"{outputs['sha256']} ({outputs['file']}, {outputs['bytes']} bytes)"),
         ("JSON sha256", f"{outputs['jsonSha256']} (the JSON inside, {outputs['jsonBytes']} bytes)")],
        paragraphs)


def streets_origin(origin):
    return {"tag": "the way's lanes tag", "untagged": "no lanes tag (the untagged rule, INFERRED)", "tag-not-written": "a lanes tag not written (INFERRED)"}[origin]


def landmarks_notice(city, entry, grid_entries, report, rules, outputs, inputs, doc):
    b, o, q = report["bridge"], report["operaHouse"], report["quay"]
    deck = doc["bridge"]["deck"]
    arch = doc["bridge"]["arch"]
    pylons = doc["bridge"]["pylons"]
    touch = "; ".join(f"{t['end']} at ({t['at'][0]}, {t['at'][1]}): ground {t['ground']} + roadLift {t['roadLift']}, deck top {t['deckTop']}" for t in deck["touchDown"])
    paragraphs = [
        wrap(f"This file is a Derivative Database of OpenStreetMap: outlines, ways and tags of the pinned extract (through {inputs['cityFile']['file']} and directly), with "
             f"heights worked out from the tracked elevation grid by the rules below, in the city's frame ({doc['frame'].split(':')[0]}). The derived database is offered under "
             "the ODbL 1.0. Any public use must keep the attribution above and share derivative databases under the ODbL. No contributor name, user id or changeset of the "
             "extract is read or kept. The elevation grid and the pier file are tracked files with their own sources and NOTICEs beside them (the grid: a radar surface model "
             "and a harbour bathymetry, each under its own licence and attribution, which this file's heights inherit)."),
        inputs_paragraph(inputs, ("cityFile", "elevation", "streetContract", "pierFile", "standardsTable", "rules", "streetRules", "streetOptions"), "Inputs, all tracked:"),
        wrap(f"NOTHING HERE IS A SURVEY OF THE REAL STRUCTURES. Three tiers: survey (an OpenStreetMap tag or geometry), borrowed (an entry of {inputs['standardsTable']['file']}, "
             "California's table, under the one 'jurisdiction table not yet authored' record of native/eo-data/src/standards.rs) and INFERRED (a formula of "
             f"{inputs['rules']['file']}, each constant of which is a tag, a measurement of cleared geometry, a table id or a structural integer). Heights are metres above "
             f"the elevation grid's datum ({doc['verticalDatum']}); the ground under them is that grid's ESTIMATE (see its NOTICE), so every height that stands on the ground "
             f"carries the estimate's error. {report['gridSamples']} sampled ground points are listed in the file (`gridSamples`), each rounded before it was sampled, so the "
             "engine's sampler gives the written height at the written point (native/eo-data/tests/sydney_landmark_samples.rs)."),
        wrap(f"The harbour bridge (relation {doc['bridge']['relation']}, bridge:structure={doc['bridge']['structureTag']}). {len(doc['bridge']['outlines'])} outlines; "
             f"{b['carriedWays']} carried ways, every way of the extract whose bridge:name is the relation's name ("
             + "; ".join(f"{n} {kind}" for kind, n in b["carried"].items()) + "), widths from: " + "; ".join(f"{origin}: {n}" for origin, n in b["widthOrigins"].items())
             + f". Pylon parts accounted: {pylons['partsAccounted']} ({len(pylons['towers'])} towers, {len(pylons['bases'])} bases written"
             + ("".join(f", {n} {why}" for why, n in pylons["basesLeftOut"].items())) + "). Each base is its mapped ring less the transport corridor: "
             + "; ".join(f"part {x['id']} keeps {x['areaM2']} of {x['mappedAreaM2']} m2 in {len(x['rings'])} pieces outside offsets {x['corridor']['from']}..{x['corridor']['to']} m" for x in pylons["bases"])
             + "."),
        wrap(f"The deck top (INFERRED). Laid along {b['profileM']} m of centreline (ways {', '.join(b['profileWays'])}) as {len(deck['stations'])} rows, straight between them. "
             f"Highest {b['highestDeckTop']} m. Deck depth {deck['depth']['value']} m = {deck['depth']['ratio']} x {deck['depth']['longestMappedSpanOutsideTheMainSpan']} m, "
             f"barrier {deck['barrier']['width']} m wide and {deck['barrier']['height']} m high (table). Touch-downs: {touch}. Floors from drawn streets crossed ({b['crossings']}): "
             + "; ".join(f"{c['street']} at {c['s']} m (ground {c['ground']}, clearance {c['clearance']}, floor {c['floor']})" for c in deck["crossings"])
             + f". Surface strip (the deck top within a deck depth of the ground: no soffit and no pier, its sides closed down to the ground; it does not lie on the ground): {b['surfaceStripM']} m, stations " + (", ".join(f"{a}..{z}" for a, z in b["surfaceStrip"]) or "none")
             + f". STEEPEST GRADE {b['steepestGrade']} against the table's limits {b['gradeLimits']['rolling']} (rolling) and {b['gradeLimits']['mountainous']} (mountainous): "
             + ("OVER THE LIMIT. A touch-down is ground + roadLift and the floor over a drawn street is that street's ground + roadLift + clearance + deck depth; the "
                f"nearest crossed street is {nearest_crossing(deck)}, so on the estimated ground the rule cannot both touch down and clear it within the limit. The deck is "
                "held (below): no traffic level is to be given to a way it carries." if b["overTheGradeLimit"] else "within the limit.")),
        wrap("The arch (INFERRED). " + (
            f"Top chord through {arch['topChord']}, lower chord through {arch['lowerChord']} (stations along the axis, heights above the datum); crown from the ele tag "
            f"{arch['crownEleTag']['value']} of way {arch['crownEleTag']['way']} ({arch['crownEleTag']['note']}); truss depth at the pylon line {arch['trussDepthAtPylonLine']} m, "
            f"carried unchanged to the crown, which is this builder's assumption and no source's. Members are strips {arch['memberWidth']} m wide (the table's barrier width); "
            f"no bracing. Panel members at the profile way's mapped vertices between the pylon lines: {counted(b['panelPoints'])}." if "topChord" in arch else "No chord is written.")
             + (" Left out: " + "; ".join(f"{what}: {n}" for what, n in arch["leftOut"].items()) + "." if arch["leftOut"] else "")
             + f" Approach piers at mapped vertices outside the pylon lines: {b['piers']} written; dropped: " + ("; ".join(f"{n} {why}" for why, n in b["piersDropped"].items()) or "none") + "."),
        wrap("WHAT IS HELD (rules file `held`, written as `bridge.held`; the engine builds nothing a held part names). "
             f"{doc['bridge']['held']['deck']['rule']} Reasons, measured: " + "; ".join(f"{k}: {v}" for k, v in doc["bridge"]["held"]["deck"]["reasons"].items())
             + f". Held with it: {doc['bridge']['held']['deck']['deckM']} m of deck centreline, {doc['bridge']['held']['deck']['approachPiers']} approach piers, "
             f"the {doc['bridge']['held']['deck']['crossings']} crossed streets' floors. {doc['bridge']['held']['arch']['rule']} Held: "
             f"{doc['bridge']['held']['arch']['chordsARib']} chords a rib and {doc['bridge']['held']['arch']['panelPoints']} panel points; the longest stretch "
             f"of the main span without a member is {doc['bridge']['held']['arch']['longestStretchWithoutAMemberM']} m against the deck's longest mapped span "
             f"{doc['bridge']['held']['arch']['deckLongestMappedSpanM']} m. {doc['bridge']['held']['pylons']['rule']}"),
        "Bridge rules, with where each constant comes from:\n" + dimension_lines(rules, "bridge."),
        wrap(f"The Opera House (record {doc['operaHouse']['record']}). Podium top {o['podiumTop']} m = ground {doc['operaHouse']['podium']['ground']} + level "
             f"{doc['operaHouse']['podium']['levelTag']} x storey {doc['operaHouse']['podium']['storey']}. {o['rings']} shell rings by roof:shape: "
             + "; ".join(f"{shape} {n}" for shape, n in o["byRoofShape"].items()) + ". Written with a rise: "
             + "; ".join(f"{shape} {n}" for shape, n in o["drawnByRoofShape"].items()) + ". Left out: " + ("; ".join(f"{n} ({why})" for why, n in o["leftOut"].items()) or "none")
             + f". {o['groups']} groups of rings that share vertices, tiers (layer tags) {o['tiers']}: {o['onThePodium']} rings stand on the podium, {o['onTheTierBelow']} on the tier "
             f"below. Highest top {o['highestTop']} m. The shape rules give a rise from a ring's plan alone; no profile of a real shell is in any cleared source."),
        "Opera House rules:\n" + dimension_lines(rules, "operaHouse."),
        wrap(f"The quay. The box '{doc['quay']['box']['name']}' is TYPED BY HAND ({doc['quay']['box']['typed']}) to select the place. {q['edges']} shore run(s) of the city file's "
             f"boundary rings inside it, {q['edgeM']} m, crest {q['crest']['min']}..{q['crest']['max']} m, foot {q['foot']['min']}..{q['foot']['max']} m. {q['piers']} piers of "
             f"{inputs['pierFile']['file']} with a vertex in the box, joined to the extract by the OpenStreetMap id the pier file carries for each: "
             + "; ".join(f"{n} {what}" for what, n in q["counts"].items()) + ". A pier with no deck height is written with its outline and nothing to build it from."),
        "Quay rules:\n" + dimension_lines(rules, "quay."),
        wrap(f"The station floor. {report['stationFloor']} building record of the city file stands on a viaduct ({', '.join(x['record'] for x in doc['stationFloor'])}): its outline "
             "is handed over as a floor over the street. No railway structure is in this file."),
        "What would give the true figures (public sources that are NOT cleared for this repository; the owner clears a source before it is read):\n" + uncleared_lines(rules, ""),
        "Rebuild: python3 -I scripts/world-data/build-landmarks.py --city " + city.id + " --write\n         (the same inputs give the same bytes)\n"
        f"Check:   python3 -I scripts/verify/verify-city-data.py --city {city.id}",
    ]
    return common.notice_text(
        f"{city.id}-landmarks.json.gz - {city.name} landmark data: the harbour bridge (outlines, pylon parts, carried ways, an inferred deck top and arch), the Opera House (podium and shell rings with inferred rises), the quay's shore edges and piers, and the station that stands on a viaduct",
        [source_block(entry)] + [source_block(e, osm_source=False) for e in grid_entries],
        f"{SCRIPT} ({landmarks.LANDMARKS_VERSION}, rules {rules.doc['version']}), from the pinned extract and {inputs['cityFile']['file']}",
        [("Output sha256", f"{outputs['sha256']} ({outputs['file']}, {outputs['bytes']} bytes)"),
         ("JSON sha256", f"{outputs['jsonSha256']} (the JSON inside, {outputs['jsonBytes']} bytes)")],
        paragraphs)


def nearest_crossing(deck):
    """The crossed street nearest an end of the deck table, in words."""
    rows = [(min(c["s"], deck["lengthM"] - c["s"]), c) for c in deck["crossings"]]
    if not rows:
        return "none"
    d, c = min(rows, key=lambda row: (row[0], row[1]["segment"]))
    return f"{c['street']}, {common.num(d)} m from a touch-down"


def counted(counts):
    return ", ".join(f"{n} {what}" for what, n in counts.items()) or "none"


def packed(obj, name):
    raw = common.json_bytes(obj)
    data = common.gzip_bytes(raw)
    return data, {"file": name, "sha256": common.sha256_bytes(data), "bytes": len(data), "jsonSha256": common.sha256_bytes(raw), "jsonBytes": len(raw)}


def main():
    ap = argparse.ArgumentParser(description="Build a city's landmark data and its grade-separated road segments.")
    ap.add_argument("--city", required=True, help="a city of scripts/world-data/cities/")
    where = ap.add_mutually_exclusive_group(required=True)
    where.add_argument("--out", help="folder to write a scratch build into (outside public/)")
    where.add_argument("--write", action="store_true", help="write the city's two tracked files and their NOTICEs")
    ap.add_argument("--no-cache", action="store_true", help="parse the extract again instead of reading the work folder's region cache")
    args = ap.parse_args()
    try:
        public = os.path.join(common.REPO_ROOT, "public")
        if args.out:
            out_dir = os.path.abspath(args.out)
            if out_dir == public or out_dir.startswith(public + os.sep):
                raise common.BuildError("--out is inside public/: the tracked files are written with --write")
        city = common.City(args.city)
        rules, srules = landmarks.Rules(), streets.Rules()
        if rules.doc["standardsTable"]["file"] != srules.doc["standardsTable"]["file"]:
            raise common.BuildError("the two rules files name different standards tables")
        table = streets.Table(os.path.join(common.REPO_ROOT, rules.doc["standardsTable"]["file"]))
        lock = common.load_lock(city)
        src_path, entry = common.verify_source(city, lock, city.config["osmSource"])
        print(f"{city.config['osmSource']} verified ({entry['bytes']} bytes, sha256 {entry['sha256']})")
        terrain_config = city.config["terrain"]
        grid_entries = []
        for key in ("groundSource", "seabedSource"):
            grid_entry = lock.get("sources", {}).get(terrain_config[key])
            if grid_entry is None or not grid_entry.get("sha256"):
                raise common.BuildError(f'{common.rel(city.lock_path)} pins no "{terrain_config[key]}"')
            grid_entries.append(grid_entry)
        inputs = {}
        paths = {}
        for key, kind, notice in TRACKED_INPUTS:
            paths[key], digest = checked(city, kind, notice)
            inputs[key] = {"file": common.rel(paths[key]), "sha256": digest}
        inputs["standardsTable"] = {"file": common.rel(table.path), "sha256": table.sha256}
        inputs["rules"] = {"file": common.rel(rules.path), "sha256": rules.sha256}
        inputs["streetRules"] = {"file": common.rel(srules.path), "sha256": srules.sha256}
        inputs["streetOptions"] = {"file": rules.options_file, "sha256": rules.options_sha256}
        if rules.options_file != srules.options_file:
            raise common.BuildError("the two rules files name different street options")
        city_file = read_gz(paths["cityFile"])
        if entry["sha256"] not in [s.get("sha256") for s in city_file["meta"].get("sources", [])]:
            raise common.BuildError(f"{inputs['cityFile']['file']} was not built from the extract the lock pins (sha256 {entry['sha256']})")
        box = city.box_e7(city.config["landApronM"] + rules.mirrors["nodeMarginM"])
        region, cached = osm.load_region(city, src_path, entry["sha256"], box, not args.no_cache)
        print(f"extract read{' (from the work cache)' if cached else ''}: {len(region.nodes)} nodes, {len(region.ways)} ways, {len(region.relations)} relations")
        ground = landmarks.Ground(paths["elevation"], rules)
        doc, contract, report = landmarks.build(city, region, city_file, read_gz(paths["streetContract"]), read_gz(paths["pierFile"]), ground, srules, rules, table)
        marks_bytes, marks_out = packed(doc, f"{city.id}-landmarks.json.gz")
        struct_bytes, struct_out = packed(contract, f"{city.id}-structures.json.gz")
        report["producedBy"] = SCRIPT
        report["inputs"] = dict(inputs, extract={"source": city.config["osmSource"], "sha256": entry["sha256"], "bytes": entry["bytes"], "lock": common.rel(city.lock_path)})
        report["outputs"] = {"landmarks": marks_out, "structures": struct_out}
        report_bytes = (json.dumps(report, indent=1, sort_keys=True, ensure_ascii=False) + "\n").encode("utf-8")
        if args.write:
            common.write_atomic(city.file("landmarks.json.gz"), marks_bytes)
            common.write_atomic(city.file("landmarks.NOTICE.txt"), landmarks_notice(city, entry, grid_entries, report, rules, marks_out, inputs, doc).encode("utf-8"))
            common.write_atomic(city.file("structures.json.gz"), struct_bytes)
            common.write_atomic(city.file("structures.NOTICE.txt"), structures_notice(city, entry, report, rules, srules, struct_out, inputs).encode("utf-8"))
            common.write_atomic(os.path.join(city.work_dir, "build-report-landmarks.json"), report_bytes)
        else:
            common.write_atomic(os.path.join(out_dir, marks_out["file"]), marks_bytes)
            common.write_atomic(os.path.join(out_dir, struct_out["file"]), struct_bytes)
            common.write_atomic(os.path.join(out_dir, f"{city.id}-landmarks.report.json"), report_bytes)
        p, b, o, q = report["partition"], report["bridge"], report["operaHouse"], report["quay"]
        print(f"{struct_out['file']}: {report['structures']['counts']['segments']} segments of {report['structures']['counts']['ways']} ways; "
              f"of {p['structureWays']['ways']} bridge and tunnel ways ({p['structureWays']['km']} km) {p['kept']['ways']} kept ({p['kept']['km']} km)")
        for u in p["leftOut"]:
            print(f"  left out [{u['rule']}]: {u['ways']} ways, {u['km']} km")
        print(f"  at-grade pieces of the contract's structure-only rule: {p['structureOnly']['kept']['ways']} of {p['structureOnly']['inTheContractsRule']['ways']} kept; "
              f"ends: {p['deadEnds']}")
        print(f"{marks_out['file']}: bridge: {b['carriedWays']} carried ways, {b['towers']} towers, {b['bases']} bases (left out: {b['basesLeftOut'] or 'none'}), "
              f"deck {b['profileM']} m, depth {b['deckDepthM']} m, highest top {b['highestDeckTop']} m, surface strip {b['surfaceStripM']} m")
        print(f"  bridge deck: steepest grade {b['steepestGrade']} against the table's {b['gradeLimits']['rolling']} (rolling) and {b['gradeLimits']['mountainous']} (mountainous)"
              + (": OVER THE LIMIT, the deck carries no traffic level" if b["overTheGradeLimit"] else ""))
        print(f"  bridge arch: panel members {counted(b['panelPoints'])}, left out {counted(b['archLeftOut'])}; approach piers {b['piers']}, dropped {counted(b['piersDropped'])}")
        print(f"  bridge HELD (rules file `held`): the deck ({b['held']['deck']['deckM']} m, {b['held']['deck']['approachPiers']} piers; {', '.join(b['held']['deck']['reasons'])}) "
              f"and the arch ({b['held']['arch']['chordsARib']} chords a rib, {b['held']['arch']['panelPoints']} panel points; {b['held']['arch']['longestStretchWithoutAMemberM']} m "
              f"without a member against {b['held']['arch']['deckLongestMappedSpanM']} m); the pylons built on their whole mapped bases")
        print(f"  opera house: {o['rings']} rings {o['byRoofShape']}, with a rise {o['drawnByRoofShape']}, left out {o['leftOut'] or 'none'}; podium top {o['podiumTop']} m, highest top {o['highestTop']} m")
        print(f"  quay: {q['edges']} shore run(s), {q['edgeM']} m; {q['piers']} piers: {counted(q['counts'])}")
        print(f"  every height is inferred on an estimated ground; sha256 {marks_out['sha256']} ({marks_out['bytes']} bytes) and {struct_out['sha256']} ({struct_out['bytes']} bytes)")
    except common.BuildError as e:
        print(f"build-landmarks: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
