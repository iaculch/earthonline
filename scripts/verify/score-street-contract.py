#!/usr/bin/env python3
"""Score a built drawn-street contract against a reference one.

    python3 -I scripts/verify/score-street-contract.py <built.json.gz> <reference.json.gz> [--json <out.json>]

Made for one question: how close does scripts/world-data/build-streets.py,
run on San Francisco's city file, come to the frozen contract the engine
ships (native/eo-street/data/street-city.json.gz), whose exporter is gone?
It measures and changes nothing. There is no pass mark here: the numbers
say what the builder's rules reproduce and what they do not, and a later
reader decides what that is worth.

Both files are `eo-street-city-v1`. Segments are joined on the way and edge
their key names (`<prefix><way>:<edge>`), so a way cut differently still
compares attribute for attribute: a reference segment is read against the
built file's first segment on the same edge, or of the same way where the
edge is not built. Reported:

  * each file by itself: segments, unique and sorted keys, the 30 keys, the
    eight cross-section identities (eo_citydata/streets.py), and how many
    paved segment ends meet at each end point (the degree histogram);
  * geometry: reference segments with a built segment on the same edge whose
    two ends are within 0.1, 0.5, 1 and 3 m;
  * every field per highway class: the share of reference segments whose
    built way agrees exactly, and for a width the share within 0.5 m and
    the absolute error. A kerb-to-kerb width of the builder is an ESTIMATE
    (lanes times a table lane width plus tagged bands), and is scored as one;
  * signalised junctions matched within 3, 10 and 25 m; crossings and
    crossing nodes as sets.

Exit status 0 when both files could be read and scored, whatever the score.

Python 3 standard library only.
"""
import argparse
import collections
import gzip
import json
import math
import os
import re
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "world-data"))

from eo_citydata import streets  # noqa: E402

KEY = re.compile(r"^.*?(\d+):(\d+)(?:\[(-?\d+),(-?\d+)\])?$")
END_TOLERANCES_M = (0.1, 0.5, 1.0, 3.0)
JUNCTION_TOLERANCES_M = (3, 10, 25)
EXACT_M = 0.011   # two widths written to the centimetre are the same width
NEAR_M = 0.5
CELL_M = 30.0


def pct(n, d):
    return round(100.0 * n / d, 2) if d else None


def summary(values):
    v = sorted(values)
    if not v:
        return None
    q = lambda f: round(v[min(len(v) - 1, int(len(v) * f))], 3)  # noqa: E731
    return {"n": len(v), "mean": round(sum(v) / len(v), 3), "p50": q(0.5), "p90": q(0.9), "p99": q(0.99), "max": round(v[-1], 3)}


def edge_of(seg):
    m = KEY.match(seg.get("k") or "")
    return (m.group(1), int(m.group(2))) if m else None


def own_checks(doc, unpaved):
    """What one file says about itself."""
    segs = doc["segments"]
    keys = [s.get("k") for s in segs]
    failures = collections.Counter()
    shapes = collections.Counter()
    for s in segs:
        shapes[tuple(sorted(s))] += 1
        if tuple(sorted(s)) == streets.SEGMENT_KEYS:
            for number in streets.identity_failures(s):
                failures[number] += 1
    degree, paved = collections.Counter(), 0
    for s in segs:
        if not s["sep"] and s["hw"] not in unpaved:
            paved += 1
            p = s["p"]
            degree[(p[0], p[1])] += 1
            degree[(p[2], p[3])] += 1
    hist = collections.Counter(degree.values())
    return {
        "segments": len(segs),
        "keysUnique": len(set(keys)) == len(keys),
        "keysSorted": keys == sorted(keys),
        "keysNotParsed": sum(1 for s in segs if edge_of(s) is None),
        "segmentsWithThe30Keys": shapes.get(streets.SEGMENT_KEYS, 0),
        "identityFailures": {streets.IDENTITIES[n - 1]: c for n, c in sorted(failures.items())},
        "segmentsOfNoLength": sum(1 for s in segs if s["p"][0] == s["p"][2] and s["p"][1] == s["p"][3]),
        "pavedSegments": paved,
        "pavedEndPoints": len(degree),
        "pavedEndDegreeHistogram": {str(k): hist[k] for k in sorted(hist)},
        "intersections": len(doc["intersections"]),
        "signalised": sum(1 for i in doc["intersections"] if i.get("sig")),
    }


def lanes_equal(a, b, lateral):
    return len(a) == len(b) and all(
        x[0] == y[0] and x[1] == y[1] and abs((x[2] or 0) - (y[2] or 0)) <= EXACT_M and x[4] == y[4] and (not lateral or abs((x[3] or 0) - (y[3] or 0)) <= EXACT_M)
        for x, y in zip(a, b))


# field -> (agrees exactly, error in metres or None)
FIELDS = collections.OrderedDict([
    ("class (hw)", lambda r, b: (r["hw"] == b["hw"], None)),
    ("name (n)", lambda r, b: (r["n"] == b["n"], None)),
    ("one way (ow)", lambda r, b: (r["ow"] == b["ow"], None)),
    ("separated (sep)", lambda r, b: (r["sep"] == b["sep"], None)),
    ("maxspeed tag (ms)", lambda r, b: (r["ms"] == b["ms"], None)),
    ("speed (kmh)", lambda r, b: (r["kmh"] == b["kmh"] if r["kmh"] is None or b["kmh"] is None else abs(r["kmh"] - b["kmh"]) <= EXACT_M, None)),
    ("street type (st)", lambda r, b: (r["st"] == b["st"], None)),
    ("lane count (ln)", lambda r, b: (r["ln"] == b["ln"], None)),
    ("lane roles and directions", lambda r, b: ([(x[0], x[1]) for x in r["ll"]] == [(x[0], x[1]) for x in b["ll"]], None)),
    ("lane widths", lambda r, b: (len(r["ll"]) == len(b["ll"]) and all(abs((x[2] or 0) - (y[2] or 0)) <= EXACT_M for x, y in zip(r["ll"], b["ll"])), None)),
    ("lane layout (ll)", lambda r, b: (lanes_equal(r["ll"], b["ll"], True), None)),
    ("ESTIMATE kerb-to-kerb width (w)", lambda r, b: (abs(r["w"] - b["w"]) <= EXACT_M, abs(r["w"] - b["w"]))),
    ("parking both sides (pl, pr)", lambda r, b: (abs(r["pl"] - b["pl"]) <= EXACT_M and abs(r["pr"] - b["pr"]) <= EXACT_M, None)),
    ("parking presence by side", lambda r, b: ((r["pl"] > 0, r["pr"] > 0) == (b["pl"] > 0, b["pr"] > 0), None)),
    ("cycle both sides (cl, cr)", lambda r, b: (abs(r["cl"] - b["cl"]) <= EXACT_M and abs(r["cr"] - b["cr"]) <= EXACT_M, None)),
    ("cycle presence by side", lambda r, b: ((r["cl"] > 0, r["cr"] > 0) == (b["cl"] > 0, b["cr"] > 0), None)),
    ("cycle kerbside and buffer", lambda r, b: ((r["ckl"], r["ckr"]) == (b["ckl"], b["ckr"]) and abs(r["cbl"] - b["cbl"]) <= EXACT_M and abs(r["cbr"] - b["cbr"]) <= EXACT_M, None)),
    ("shoulders (shl, shr)", lambda r, b: (abs(r["shl"] - b["shl"]) <= EXACT_M and abs(r["shr"] - b["shr"]) <= EXACT_M, None)),
    ("footway presence by side", lambda r, b: ((r["sl"] > 0, r["sr"] > 0) == (b["sl"] > 0, b["sr"] > 0), None)),
    ("ESTIMATE footway widths (sl, sr)", lambda r, b: (abs(r["sl"] - b["sl"]) <= EXACT_M and abs(r["sr"] - b["sr"]) <= EXACT_M, max(abs(r["sl"] - b["sl"]), abs(r["sr"] - b["sr"])))),
    ("whole cross-section", lambda r, b: (abs(r["w"] - b["w"]) <= EXACT_M and lanes_equal(r["ll"], b["ll"], True) and all(abs(r[k] - b[k]) <= EXACT_M for k in ("pl", "pr", "cl", "cr", "shl", "shr", "sl", "sr")), None)),
])


def score(built, ref, unpaved):
    out = {"built": own_checks(built, unpaved), "reference": own_checks(ref, unpaved)}
    b_edges, r_edges = collections.defaultdict(list), collections.defaultdict(list)
    for s in built["segments"]:
        if edge_of(s):
            b_edges[edge_of(s)].append(s)
    for s in ref["segments"]:
        if edge_of(s):
            r_edges[edge_of(s)].append(s)
    b_way = {}
    for (way, _), segs in b_edges.items():
        b_way.setdefault(way, segs[0])
    out["edges"] = {"reference": len(r_edges), "built": len(b_edges), "inBoth": len(set(r_edges) & set(b_edges)),
                    "referenceWays": len({k[0] for k in r_edges}), "builtWays": len({k[0] for k in b_edges}),
                    "cutIntoTheSameNumberOfPieces": sum(1 for k, v in r_edges.items() if len(b_edges.get(k, ())) == len(v))}
    # geometry, per class of the reference
    total, exact_key = collections.Counter(), collections.Counter()
    within = {t: collections.Counter() for t in END_TOLERANCES_M}
    b_keys = {s["k"] for s in built["segments"]}
    end_error = []
    for key, r_list in r_edges.items():
        for r in r_list:
            total[r["hw"]] += 1
            exact_key[r["hw"]] += r["k"] in b_keys
            best = None
            for b in b_edges.get(key, ()):
                d = max(math.hypot(r["p"][0] - b["p"][0], r["p"][1] - b["p"][1]), math.hypot(r["p"][2] - b["p"][2], r["p"][3] - b["p"][3]))
                best = d if best is None else min(best, d)
            if best is not None:
                for t in END_TOLERANCES_M:
                    within[t][r["hw"]] += best <= t
                if best <= END_TOLERANCES_M[-1]:
                    end_error.append(best)
    n = sum(total.values())
    out["geometry"] = {
        "sameKey": pct(sum(exact_key.values()), n),
        **{f"endsWithin{t}m": pct(sum(within[t].values()), n) for t in END_TOLERANCES_M},
        "endErrorOfMatchedM": summary(end_error),
        "byClass": {hw: {"reference": total[hw], "built": sum(1 for s in built["segments"] if s["hw"] == hw), "sameKey": pct(exact_key[hw], total[hw]),
                         **{f"endsWithin{t}m": pct(within[t][hw], total[hw]) for t in END_TOLERANCES_M}} for hw, _ in total.most_common()},
    }
    # fields, per class of the reference: each reference segment against the built file's first segment
    # on the same edge (a footway held back to a building differs along a way), else its way's first.
    agree = collections.defaultdict(lambda: collections.defaultdict(lambda: [0, 0, 0]))  # field -> class -> [exact, near, n]
    errors = collections.defaultdict(lambda: collections.defaultdict(list))
    missing = collections.Counter()
    for key, r_list in r_edges.items():
        on_edge = b_edges.get(key)
        b = on_edge[0] if on_edge else b_way.get(key[0])
        for r in r_list:
            if b is None:
                missing[r["hw"]] += 1
                continue
            for field, fn in FIELDS.items():
                ok, err = fn(r, b)
                for cls in (r["hw"], "ALL"):
                    cell = agree[field][cls]
                    cell[0] += bool(ok)
                    cell[1] += bool(ok) if err is None else err <= NEAR_M
                    cell[2] += 1
                    if err is not None:
                        errors[field][cls].append(err)
    out["referenceSegmentsWhoseWayIsNotBuilt"] = dict(missing)
    out["fields"] = {
        field: {cls: {"exact": pct(c[0], c[2]), **({"within0.5m": pct(c[1], c[2]), "absErrorM": summary(errors[field][cls])} if field in errors else {}), "n": c[2]}
                for cls, c in sorted(per.items(), key=lambda kv: -kv[1][2])}
        for field, per in agree.items()}
    # signalised junctions
    cells = collections.defaultdict(list)
    for i in built["intersections"]:
        cells[(math.floor(i["x"] / CELL_M), math.floor(i["z"] / CELL_M))].append(i)
    hits, used, dist = collections.Counter(), set(), []
    for i in ref["intersections"]:
        best = None
        gx, gz = math.floor(i["x"] / CELL_M), math.floor(i["z"] / CELL_M)
        for a in (-1, 0, 1):
            for c in (-1, 0, 1):
                for j in cells.get((gx + a, gz + c), ()):
                    d = math.hypot(i["x"] - j["x"], i["z"] - j["z"])
                    if best is None or d < best[0]:
                        best = (d, j["id"])
        if best:
            for t in JUNCTION_TOLERANCES_M:
                hits[t] += best[0] <= t
            if best[0] <= JUNCTION_TOLERANCES_M[-1]:
                used.add(best[1])
                dist.append(best[0])
    out["signalisedJunctions"] = {"reference": len(ref["intersections"]), "built": len(built["intersections"]),
                                  **{f"referenceMatchedWithin{t}m": pct(hits[t], len(ref["intersections"])) for t in JUNCTION_TOLERANCES_M},
                                  "builtWithNoReferenceWithin25m": len(built["intersections"]) - len(used), "matchDistanceM": summary(dist)}
    same = lambda a, b: sorted(a) == sorted(b)  # noqa: E731
    out["crossings"] = {
        "reference": len(ref.get("crossings", [])), "built": len(built.get("crossings", [])),
        "sameSet": same([(tuple(c["p"]), c.get("c", "")) for c in ref.get("crossings", [])], [(tuple(c["p"]), c.get("c", "")) for c in built.get("crossings", [])]),
        "crossingNodesReference": len(ref.get("crossingNodes", [])), "crossingNodesBuilt": len(built.get("crossingNodes", [])),
        "crossingNodesSameSet": same([tuple(n) for n in ref.get("crossingNodes", [])], [tuple(n) for n in built.get("crossingNodes", [])]),
        "continentalPointsReference": len(ref.get("continental", [])) // 2, "continentalPointsBuilt": len(built.get("continental", [])) // 2,
    }
    return out


def table(result):
    lines = []
    for name in ("built", "reference"):
        o = result[name]
        lines.append(f"{name}: {o['segments']} segments, keys unique {o['keysUnique']}, sorted {o['keysSorted']}, with the 30 keys {o['segmentsWithThe30Keys']}, "
                     f"of no length {o['segmentsOfNoLength']}; {o['intersections']} junction records ({o['signalised']} signalised)")
        lines.append(f"  identity failures: {o['identityFailures'] or 'none'}")
        lines.append(f"  paved segments {o['pavedSegments']}, end points {o['pavedEndPoints']}, ends meeting per point {o['pavedEndDegreeHistogram']}")
    e, g = result["edges"], result["geometry"]
    lines.append(f"edges: reference {e['reference']}, built {e['built']}, in both {e['inBoth']}, cut into the same number of pieces {e['cutIntoTheSameNumberOfPieces']}")
    lines.append(f"geometry (% of reference segments): same key {g['sameKey']}, " + ", ".join(f"ends within {t} m {g[f'endsWithin{t}m']}" for t in END_TOLERANCES_M))
    classes = [c for c in result["geometry"]["byClass"]]
    head = ["field", "ALL"] + classes
    rows = [head, ["segments in the reference", str(sum(v["reference"] for v in g["byClass"].values()))] + [str(g["byClass"][c]["reference"]) for c in classes],
            ["ends within 1.0 m", str(g["endsWithin1.0m"])] + [str(g["byClass"][c]["endsWithin1.0m"]) for c in classes]]
    for field, per in result["fields"].items():
        rows.append([field + " exact"] + [str(per.get(c, {}).get("exact", "")) for c in ["ALL"] + classes])
        if "within0.5m" in per.get("ALL", {}):
            rows.append([field + " within 0.5 m"] + [str(per.get(c, {}).get("within0.5m", "")) for c in ["ALL"] + classes])
            rows.append([field + " median abs error m"] + [str((per.get(c, {}).get("absErrorM") or {}).get("p50", "")) for c in ["ALL"] + classes])
    lines.append("")
    lines.append("agreement per field and class, % of the reference's segments (widths are ESTIMATES in the built file)")
    lines.extend("\t".join(r) for r in rows)
    lines.append("")
    lines.append(f"signalised junctions: {result['signalisedJunctions']}")
    lines.append(f"crossings: {result['crossings']}")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description="Score a built drawn-street contract against a reference one. Measures; has no pass mark.")
    ap.add_argument("built")
    ap.add_argument("reference")
    ap.add_argument("--json", help="also write the full result here")
    args = ap.parse_args()
    docs = []
    for path in (args.built, args.reference):
        with gzip.open(path, "rb") as f:
            docs.append(json.load(f))
    result = score(docs[0], docs[1], streets.Rules().unpaved_classes)
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            f.write(json.dumps(result, indent=1, ensure_ascii=False) + "\n")
    sys.stdout.write(table(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
