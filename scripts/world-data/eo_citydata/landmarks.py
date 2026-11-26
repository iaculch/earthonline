"""A city's landmark and structure data, built from cleared data alone.

Two files (scripts/world-data/build-landmarks.py writes them):

    <id>-structures.json.gz   the grade-separated road segments the at-grade
                              street contract leaves out and this builder
                              keeps, in the contract's own layout
                              (`eo-street-city-v1`, every segment separated)
    <id>-landmarks.json.gz    the harbour bridge (outlines, axis, pylon parts,
                              carried ways, a deck-top table, arch figures,
                              pier stations), the Opera House (podium and
                              shell rings), the quay (shore edges, piers) and
                              the station that stands on a viaduct

Where a figure comes from. There are three tiers and nothing else:

    survey    an OpenStreetMap tag or geometry of the pinned extract, or of
              the tracked city file built from it
    borrowed  an entry of the street-standards table, by id
    INFERRED  a formula of landmark-rules.json (`dimensions`), every constant
              of which is a tag, a measurement of cleared geometry, a table
              id or a structural integer

No dimension is a literal of this file: tests/test_landmarks.py holds its
numbers to a few structural integers, and the numbers of the rules file to
element ids, sampling steps, tolerances and typed selection boxes. A thing a
rule cannot give is left out and counted, never guessed.

Heights are metres above the elevation grid's vertical datum (its header
names it); the engine adds its own datum offset. Every point whose ground is
sampled is first rounded to the decimals it is written with, so the engine's
sampler, asked at the written point, answers the written height
(native/eo-data/tests/sydney_landmark_samples.rs).

Standard library only.
"""
import collections
import gzip
import json
import math
import os

from . import areas, common, streets, terrain

RULES_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "landmark-rules.json")
LANDMARKS_VERSION = "eo-city-landmarks-v1"
MM_PER_M = 1000
CM_PER_M = 100
PAIR = 2
PARABOLA_POINTS = 3
VEHICLE = "carriageway"
RAIL = "rail"
WALK_KINDS = ("footway", "cycleway", "steps", "path", "pedestrian")
ROUND_SHAPES = ("round", "circular")
CAP_SHAPES = ("spherical",)


class Rules:
    """landmark-rules.json, with the engine options it points at."""

    def __init__(self, path=RULES_FILE, repo_root=common.REPO_ROOT):
        self.path = path
        self.sha256 = common.sha256_file(path)
        with open(path, encoding="utf-8") as f:
            self.doc = json.load(f)
        engine = self.doc["engine"]
        self.options_file = engine["streetOptionsFile"]
        options_path = os.path.join(repo_root, self.options_file)
        self.options_sha256 = common.sha256_file(options_path)
        with open(options_path, encoding="utf-8") as f:
            options = json.load(f)
        self.road_lift = streets.pointer(options, engine["roadLift"], self.options_file)
        self.node_snap = streets.pointer(options, engine["nodeSnap"], self.options_file)
        self.marking_lift = streets.pointer(options, engine["markingLift"], self.options_file)
        for key in ("mirrors", "elements", "steps", "decimals", "typed", "partition", "held"):
            setattr(self, key, self.doc[key])
        self.tol = self.doc["tolerances"]
        self.ids = self.doc["tableIds"]

    def m(self, value):
        """A height or width as written: to the file's metre decimals."""
        return common.num(value, self.decimals["metres"])

    def up(self, value):
        """A height written no lower than it is (a floor must hold after rounding)."""
        unit = 10 ** self.decimals["metres"]
        return common.num(math.ceil(value * unit - self.tol["concaveM"] / unit) / unit, self.decimals["metres"])

    def xz(self, point):
        """A computed plan point as written."""
        return (common.num(point[0], self.decimals["plan"]), common.num(point[1], self.decimals["plan"]))


# --------------------------------------------------------------------------
# the elevation grid, sampled as the engine samples it
# --------------------------------------------------------------------------

class Ground:
    """The tracked elevation grid. `sample` is `eo_data::ElevationGrid::
    sample_surveyed` step for step, in metres above the grid's datum."""

    def __init__(self, path, rules):
        with gzip.open(path, "rb") as f:
            self.header, self.ground, self.seabed = terrain.decode_elevation(f.read())
        h = self.header
        self.w, self.h, self.cell, self.ox, self.oz = h["width"], h["height"], h["cellSize"], h["originX"], h["originZ"]
        self.weight_floor = rules.mirrors["sampleWeightFloor"]
        self.storey = h["method"]["constants"]["storeyM"]
        self.datum = h["verticalDatum"]
        self.samples = {}

    def cell_of(self, x, z):
        i, j = math.floor((x - self.ox) / self.cell), math.floor((z - self.oz) / self.cell)
        return (i, j) if 0 <= i < self.w and 0 <= j < self.h else None

    def is_land(self, x, z):
        c = self.cell_of(x, z)
        return c is not None and self.ground[c[1] * self.w + c[0]] is not None

    def sample(self, x, z):
        if not (self.ox <= x <= self.ox + self.w * self.cell and self.oz <= z <= self.oz + self.h * self.cell):
            return None
        inv = 1 / self.cell
        fx, fz = (x - self.ox) * inv - 1 / PAIR, (z - self.oz) * inv - 1 / PAIR
        x0, z0 = math.floor(fx), math.floor(fz)
        tx, tz = fx - x0, fz - z0
        x1, z1 = min(x0 + 1, self.w - 1), min(z0 + 1, self.h - 1)
        x0, z0 = min(max(x0, 0), self.w - 1), min(max(z0, 0), self.h - 1)
        idx = (z0 * self.w + x0, z0 * self.w + x1, z1 * self.w + x0, z1 * self.w + x1)
        ws = ((1 - tx) * (1 - tz), tx * (1 - tz), (1 - tx) * tz, tx * tz)
        land = [self.ground[i] for i in idx]
        water = [self.seabed[i] for i in idx]
        if any(g is not None and s is None for g, s in zip(land, water)):
            if all(g is not None for g in land):
                return sum(g * wt for g, wt in zip(land, ws)) / CM_PER_M
            acc = sum(g * wt for g, wt in zip(land, ws) if g is not None)
            total = sum(wt for g, wt in zip(land, ws) if g is not None)
            if total > self.weight_floor:
                return acc / total / CM_PER_M
        acc = sum(s * wt for s, wt in zip(water, ws) if s is not None)
        total = sum(wt for s, wt in zip(water, ws) if s is not None)
        return acc / total / CM_PER_M if total > self.weight_floor else None

    def at(self, point, rules):
        """(the written point, its sampled height): the point rounded to the
        file's plan decimals first, then sampled; remembered for the file's
        list of samples."""
        p = rules.xz(point)
        if p not in self.samples:
            self.samples[p] = self.sample(p[0], p[1])
        return p, self.samples[p]

    def nearest(self, plane, x, z):
        """The height of the cell of `plane` (ground or seabed) nearest the
        point among its own cell and the eight round it, by centre distance
        then by row and column; None where none of them has one."""
        c = self.cell_of(x, z)
        if c is None:
            return None
        best = None
        for dj in (-1, 0, 1):
            for di in (-1, 0, 1):
                i, j = c[0] + di, c[1] + dj
                if not (0 <= i < self.w and 0 <= j < self.h) or plane[j * self.w + i] is None:
                    continue
                cx, cz = self.ox + (i + 1 / PAIR) * self.cell, self.oz + (j + 1 / PAIR) * self.cell
                key = (math.hypot(cx - x, cz - z), j, i)
                if best is None or key < best[0]:
                    best = (key, plane[j * self.w + i] / CM_PER_M)
        return best[1] if best else None

    def crest(self, x, z):
        return self.nearest(self.ground, x, z)

    def foot(self, x, z):
        return self.nearest(self.seabed, x, z)


# --------------------------------------------------------------------------
# plane geometry
# --------------------------------------------------------------------------

def pairs(flat):
    return [(flat[i], flat[i + 1]) for i in range(0, len(flat) - 1, PAIR)]


def flat(points):
    return [v for p in points for v in p]


def arc(points):
    """Cumulative length at each vertex."""
    out = [0]
    for a, b in zip(points, points[1:]):
        out.append(out[-1] + math.hypot(b[0] - a[0], b[1] - a[1]))
    return out


def point_at(points, cum, s):
    for i in range(len(points) - 1):
        if s <= cum[i + 1] or i == len(points) - PAIR:
            span = cum[i + 1] - cum[i]
            t = (s - cum[i]) / span if span else 0
            a, b = points[i], points[i + 1]
            return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
    return points[-1]


def project(points, cum, p):
    """(station, signed lateral offset: positive to the right of travel in
    x east, z south) of the nearest point of the polyline."""
    best = None
    for i in range(len(points) - 1):
        a, b = points[i], points[i + 1]
        dx, dz = b[0] - a[0], b[1] - a[1]
        span = cum[i + 1] - cum[i]
        if not span:
            continue
        t = min(max(((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / (span * span), 0), 1)
        q = (a[0] + dx * t, a[1] + dz * t)
        d = math.hypot(p[0] - q[0], p[1] - q[1])
        if best is None or d < best[0]:
            side = (p[0] - a[0]) * -dz + (p[1] - a[1]) * dx
            best = (d, cum[i] + span * t, d if side > 0 else -d)
    return best[1], best[2]


def sampled(points, step):
    """(station, point) along a polyline: every vertex, and points between
    no further apart than `step`."""
    cum = arc(points)
    out = []
    for i in range(len(points) - 1):
        a, b = points[i], points[i + 1]
        count = max(math.ceil((cum[i + 1] - cum[i]) / step), 1)
        for k in range(count):
            t = k / count
            out.append((cum[i] + (cum[i + 1] - cum[i]) * t, (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)))
    out.append((cum[-1], points[-1]))
    return out


def majorant(constraints):
    """The least concave function over a set of (station, height) floors:
    the upper hull's vertices, by station."""
    best = {}
    for s, h in constraints:
        if s not in best or h > best[s]:
            best[s] = h
    hull = []
    for p in sorted(best.items()):
        while len(hull) >= PAIR:
            a, b = hull[-PAIR], hull[-1]
            if (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0:
                hull.pop()
            else:
                break
        hull.append(p)
    return hull


def on_hull(hull, s):
    if s <= hull[0][0]:
        return hull[0][1]
    for a, b in zip(hull, hull[1:]):
        if s <= b[0]:
            return a[1] + (b[1] - a[1]) * (s - a[0]) / (b[0] - a[0])
    return hull[-1][1]


def check_deck_table(table, floors, slack):
    """A deck-top table (station, top) is concave, straight between its
    rows, and under no floor, each within `slack` (the rounding of what is
    written). A refusal otherwise."""
    for i in range(1, len(table) - 1):
        (s0, h0), (s1, h1), (s2, h2) = table[i - 1], table[i], table[i + 1]
        if (h2 - h1) / (s2 - s1) > (h1 - h0) / (s1 - s0) + PAIR * slack / min(s1 - s0, s2 - s1):
            raise common.BuildError(f"the deck table is not concave at station {s1}")
    for s, floor in floors:
        if on_hull(table, s) < floor - slack:
            raise common.BuildError(f"the deck table is under a floor at station {s}")


def corridor_overlap(pieces, lateral, lo, hi, unit):
    """Whether a piece of a pylon base reaches into the corridor band
    [lo, hi] (offsets across the axis) by more than `unit`, the step its
    vertices are written with: each piece must lie wholly on one side."""
    for piece in pieces:
        across = [lateral(q) for q in piece]
        if not (max(across) <= lo + unit or min(across) >= hi - unit):
            return True
    return False


def parabola(points):
    """The parabola through three (station, height) points, as a function."""
    (x0, y0), (x1, y1), (x2, y2) = points

    def value(x):
        return (y0 * (x - x1) * (x - x2) / ((x0 - x1) * (x0 - x2)) + y1 * (x - x0) * (x - x2) / ((x1 - x0) * (x1 - x2))
                + y2 * (x - x0) * (x - x1) / ((x2 - x0) * (x2 - x1)))
    return value


def clip(ring, origin, normal, keep):
    """The part of a ring on one side of a line: where the signed distance
    from the line through `origin` with unit `normal` times `keep` is at
    least `keep` times nothing (Sutherland-Hodgman, one half-plane)."""
    def d(p):
        return ((p[0] - origin[0]) * normal[0] + (p[1] - origin[1]) * normal[1]) * keep
    out = []
    for i, a in enumerate(ring):
        b = ring[(i + 1) % len(ring)]
        da, db = d(a), d(b)
        if da >= 0:
            out.append(a)
        if (da > 0 > db) or (da < 0 < db):
            t = da / (da - db)
            out.append((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t))
    return out


def is_simple(ring):
    """No two edges of the ring that are not neighbours cross."""
    n = len(ring)
    if n < PARABOLA_POINTS:
        return False
    for i in range(n):
        a, b = ring[i], ring[(i + 1) % n]
        for j in range(i + 1, n):
            if j == i or (j + 1) % n == i or (i + 1) % n == j:
                continue
            if streets.crossing_point(a, b, ring[j], ring[(j + 1) % n]) is not None:
                return False
    return True


def long_axis(ring):
    """The unit direction of a ring's greatest spread (its vertices' principal axis)."""
    c = (sum(p[0] for p in ring) / len(ring), sum(p[1] for p in ring) / len(ring))
    sxx = sum((p[0] - c[0]) ** PAIR for p in ring)
    szz = sum((p[1] - c[1]) ** PAIR for p in ring)
    sxz = sum((p[0] - c[0]) * (p[1] - c[1]) for p in ring)
    angle = math.atan2(PAIR * sxz, sxx - szz) / PAIR
    return (math.cos(angle), math.sin(angle))


def span_across(ring, axis):
    across = [-(p[0]) * axis[1] + p[1] * axis[0] for p in ring]
    return max(across) - min(across)


# --------------------------------------------------------------------------
# which structure ways are kept
# --------------------------------------------------------------------------

def way_width(way, srules, table):
    """A vehicle way's estimated kerb-to-kerb width, metres: the street
    contract's own cross-section, shoulders in."""
    section = streets.cross_section(way, srules, table)
    return streets.segment_record(section, section["bands"])["w"], section


def obstacle_index(city_file, rules, table, ground):
    """The building outlines a deck cannot run through: every outline at or
    above the ground except the station records and those lower than the
    table's local vertical clearance. (index, counts)."""
    index = areas.Index(rules.steps["indexCellM"])
    clearance = table.value(rules.ids["clearanceLocal"])
    stations = {str(i) for i in rules.elements["stationRecords"]}
    counts = collections.Counter()
    for b in city_file.get("detailBuildings", []):
        ring = pairs(b.get("points", []))
        if len(ring) < PARABOLA_POINTS or str(b.get("layer", "0")).startswith("-"):
            counts["below ground or degenerate (not counted)"] += 1
            continue
        if str(b["id"]) in stations:
            counts["station records (not counted)"] += 1
            continue
        height = b.get("height")
        if height is None and b.get("levels") is not None:
            height = b["levels"] * ground.storey
        if height is not None and height < clearance:
            counts["lower than the local vertical clearance (not counted)"] += 1
            continue
        counts["obstacles"] += 1
        index.add(ring, str(b["id"]))
    return index, dict(sorted(counts.items()))


def swept_share(way, half, index, spacing):
    """The share of the way's samples (edge midpoints no further apart than
    `spacing`) at which its centre or either edge of its swept deck lies in
    an outline of `index`; and the outlines met."""
    total = hits = 0
    met = set()
    for _, a, b in streets.way_edges(way):
        length = math.hypot(b[0] - a[0], b[1] - a[1])
        if not length:
            continue
        normal = (-(b[1] - a[1]) / length, (b[0] - a[0]) / length)
        count = max(math.ceil(length / spacing), 1)
        for i in range(count):
            f = (PAIR * i + 1) / (PAIR * count)
            p = (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f)
            found = set()
            for side in (-1, 0, 1):
                found.update(index.holding(p[0] + normal[0] * half * side, p[1] + normal[1] * half * side))
            total += 1
            hits += 1 if found else 0
            met |= found
    return (hits / total if total else 0), sorted(met)


def partition(source, street_reasons, drawn_ids, window, carried_ids, srules, rules, table, index):
    """Which bridge and tunnel vehicle ways are kept, and which of the
    at-grade ways the street contract's `structure-only` rule left out.

    Returns (kept ways in way-id order, each with `sep` set; report)."""
    order = rules.partition["order"]
    vehicle = [w for w in source["ways"] if srules.fold(w["highway"]) in srules.vehicle_classes]
    structure = [w for w in vehicle if w["bridge"] or w["tunnel"]]
    reason, detail = {}, {}
    barrier = table.value(rules.ids["barrierWidth"])
    edge = rules.tol["extentEdgeM"]
    for w in structure:
        points = streets.way_points(w)
        if w["tunnel"]:
            reason[w["way"]] = "tunnel-undrawn"
        elif srules.fold(w["highway"]) == srules.selection["drivewayStub"]["class"]:
            reason[w["way"]] = "service-structure"
        elif any(not (window[0] + edge < p[0] < window[PAIR] - edge and window[1] + edge < p[1] < window[PAIR + 1] - edge) for p in points):
            reason[w["way"]] = "cut-by-extent"
        else:
            width, _ = way_width(w, srules, table)
            share, met = swept_share(w, width / PAIR + barrier, index, rules.steps["sweepM"])
            detail[w["way"]] = {"share": round(share, PARABOLA_POINTS), "outlines": met}
            if share >= rules.tol["throughBuildingShare"]:
                reason[w["way"]] = "through-a-building"
    # groups of the ways still standing and the structure-only ways, joined where they share a vertex.
    only = [w for w in vehicle if street_reasons.get(w["way"]) == "structure-only" and not (w["bridge"] or w["tunnel"])]
    standing = [w for w in structure if w["way"] not in reason] + only
    points = {w["way"]: streets.way_points(w) for w in standing}
    parent = {w["way"]: w["way"] for w in standing}

    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x
    at = {}
    for w in standing:
        for p in sorted(points[w["way"]]):
            if p in at:
                parent[find(w["way"])] = find(at[p])
            else:
                at[p] = w["way"]
    drawn_points = set()
    for w in source["ways"]:
        if w["way"] in drawn_ids:
            drawn_points |= streets.way_points(w)
    groups = collections.defaultdict(list)
    for w in standing:
        groups[find(w["way"])].append(w)
    only_ids = {w["way"] for w in only}
    only_out = {}
    for members in groups.values():
        bridges = [w for w in members if w["way"] not in only_ids]
        anchored = any(points[w["way"]] & drawn_points for w in members) or any(w["way"] in carried_ids for w in members)
        for w in members:
            if w["way"] in only_ids:
                if not bridges:
                    only_out[w["way"]] = "joined to no kept bridge"
                elif not anchored:
                    only_out[w["way"]] = "in a group nothing leads onto"
            elif not anchored:
                reason[w["way"]] = "unconnected-after-pruning"
    kept = [w for w in structure if w["way"] not in reason] + [w for w in only if w["way"] not in only_out]
    kept.sort(key=lambda w: int(w["way"]))
    places = srules.contract["metresDecimals"]

    def tally(ways):
        ways = list(ways)
        by_class = collections.defaultdict(lambda: [0, 0])
        for w in ways:
            row = by_class[srules.fold(w["highway"])]
            row[0] += 1
            row[1] += streets.way_length(w)
        return {"ways": len(ways), "km": round(math.fsum(streets.way_length(w) for w in ways) / MM_PER_M, places),
                "metres": round(math.fsum(streets.way_length(w) for w in ways), 1),
                "byClass": {hw: {"ways": row[0], "km": round(row[1] / MM_PER_M, places)} for hw, row in sorted(by_class.items())},
                "ids": sorted((w["way"] for w in ways), key=int)}
    kept_ids = {w["way"] for w in kept}
    ends = dead_ends(kept, source, drawn_points)
    report = {
        "structureWays": tally(structure),
        "kept": tally(w for w in structure if w["way"] not in reason),
        "leftOut": [dict(rule=name, what=rules.partition["rules"][name], **tally(w for w in structure if reason.get(w["way"]) == name)) for name in order],
        "structureOnly": {"note": rules.partition["structureOnly"], "inTheContractsRule": tally(only), "kept": tally(w for w in only if w["way"] not in only_out),
                          "leftOut": dict(sorted(collections.Counter(only_out.values()).items())), "leftOutIds": sorted(only_out, key=int)},
        "sweptAgainstBuildings": {way: d for way, d in sorted(detail.items(), key=lambda kv: int(kv[0])) if d["share"] > 0 and way in kept_ids},
        "leftOutThroughABuilding": {way: d for way, d in sorted(detail.items(), key=lambda kv: int(kv[0])) if reason.get(way) == "through-a-building"},
        "deadEnds": ends,
        "endRule": rules.partition["endRule"],
    }
    return [dict(w, sep=True) for w in kept], report


def dead_ends(kept, source, drawn_points):
    """The ends of kept ways that meet nothing kept and nothing drawn: how
    many, and how many of those meet a way that was left out."""
    kept_ids = {w["way"] for w in kept}
    count = collections.Counter(p for w in kept for p in streets.way_points(w))
    others = set()
    for w in source["ways"]:
        if w["way"] not in kept_ids:
            others |= streets.way_points(w)
    out = collections.Counter()
    for w in kept:
        edges = list(streets.way_edges(w))
        if not edges:
            continue
        for p in (edges[0][1], edges[-1][PAIR]):
            if count[p] > 1:
                out["meet another kept way"] += 1
            elif p in drawn_points:
                out["meet a drawn street"] += 1
            elif p in others:
                out["dead ends at a way that is left out or undrawn"] += 1
            else:
                out["dead ends at nothing"] += 1
    return dict(sorted(out.items()))


def structures_contract(kept, source, srules, table, city_id):
    """The kept ways as a contract of separated segments, and the builder's
    report of it. Segment ids are this file's own (`<city>-structure-<n>`),
    so they never repeat an id of the at-grade contract."""
    contract, report = streets.build(dict(source, ways=kept, signals=[], crossings=[], crossingNodes=[]), srules, table, clamp=False)
    for i, seg in enumerate(contract["segments"]):
        seg["id"] = f"{city_id}-structure-{i}"
        if seg["sep"] != 1:
            raise common.BuildError(f"segment {seg['k']} is not separated")
    contract["note"] = (f"Grade-separated road segments of {city_id}: the bridge ways the at-grade drawn-street contract leaves out and eo_citydata/landmarks.py keeps, "
                        "every one separated. Kerb-to-kerb widths are estimates (lanes times the standards table's lane width plus shoulders), not surveys.")
    return contract, report


# --------------------------------------------------------------------------
# the harbour bridge
# --------------------------------------------------------------------------

def carried_ways(region, name, source, city_file, srules, rules, table):
    """Every way of the extract whose bridge:name is the bridge's name, with
    its kind, its points (the city file's) and its width with where the
    width comes from. (ways, counts)."""
    by_id = {w["way"]: w for w in source["ways"]}
    rail = {str(r["id"]): r for r in city_file.get("railWays", [])}
    footway = table.value(rules.ids["footway"])
    out, counts = [], collections.Counter()
    for wid in sorted(region.ways):
        tags = region.ways[wid][1]
        if tags.get("bridge:name") != name:
            continue
        key = str(wid)
        if "highway" in tags and key in by_id:
            way = by_id[key]
            hw = srules.fold(way["highway"])
            polylines = [pairs(p) for p in way["polylines"]]
            if hw in srules.vehicle_classes:
                width, section = way_width(way, srules, table)
                origin = "lanes tag x table lane width" if section["tiers"].get("lanes") == "survey" else "untagged-lanes rule x table lane width (INFERRED)"
                rec = {"kind": VEHICLE, "class": hw, "lanes": len(section["lanes"]), "lanesTag": way["lanes"], "oneway": way["oneway"], "width": width, "widthOrigin": origin}
            elif hw in WALK_KINDS:
                if way["width"]:
                    rec = {"kind": hw, "width": rules.m(way["width"]), "widthOrigin": "width tag"}
                else:
                    rec = {"kind": hw, "width": rules.m(footway), "widthOrigin": "table footway (borrowed)"}
            else:
                counts[f"class {hw} (left out)"] += 1
                continue
        elif tags.get("railway") and key in rail:
            polylines = [pairs(rail[key]["points"])]
            gauge = streets.tag_number(srules, tags.get("gauge"))
            if gauge is None:
                counts["rail with no gauge tag (left out)"] += 1
                continue
            rec = {"kind": RAIL, "width": rules.m(gauge / MM_PER_M), "widthOrigin": "gauge tag"}
        else:
            counts["not in the city file (left out)"] += 1
            continue
        rec.update(id=key, name=tags.get("name", ""), bridge=bool(tags.get("bridge")), layer=tags.get("layer", ""), polylines=polylines)
        if tags.get("ele"):
            rec["eleTag"] = tags["ele"]
        counts[rec["kind"]] += 1
        out.append(rec)
    return out, dict(sorted(counts.items()))


def profile_chain(carried, start):
    """The profile centreline: the way `start` extended at both ends through
    the carried carriageways that continue it (same name, sharing its end
    vertex, exactly one of them). (points, the way ids in order)."""
    roads = {c["id"]: c for c in carried if c["kind"] == VEHICLE and len(c["polylines"]) == 1}
    first = roads.get(str(start))
    if first is None:
        raise common.BuildError(f"the bridge's profile way {start} is not a carried carriageway of the city file")
    points, ids = list(first["polylines"][0]), [first["id"]]
    for end in (-1, 0):
        while True:
            tip = points[end]
            found = [c for c in roads.values() if c["id"] not in ids and c["name"] == first["name"] and c["lanes"] == first["lanes"]
                     and tip in (c["polylines"][0][0], c["polylines"][0][-1])]
            if len(found) != 1:
                break
            line = list(found[0]["polylines"][0])
            if end == -1:
                points.extend(line[1:] if line[0] == tip else line[-PAIR::-1])
                ids.append(found[0]["id"])
            else:
                points[0:0] = line[:-1] if line[-1] == tip else line[:0:-1]
                ids.insert(0, found[0]["id"])
    return points, ids


def bridge(region, city, city_file, source, contract_segments, ground, srules, rules, table, building_index):
    el = rules.elements
    rel_tags, members = region.relations[el["bridgeRelation"]]
    name = rel_tags["name"]
    outlines = []
    for mtype, ref, _role in members:
        if mtype != "way" or ref not in region.ways:
            continue
        refs = region.ways[ref][0]
        pts = region.way_points(ref)
        if pts is None or refs[0] != refs[-1]:
            continue
        outlines.append({"id": str(ref), "ring": [rules.xz(city.frame.project_e7(p[0], p[1])) for p in pts[:-1]]})
    non_buildings = {o["id"]: o for o in city_file["nonBuildingOutlines"]}
    pylon_rings = [pairs(non_buildings[i]["points"]) for i in el["bridgePylonOutlines"]]
    centres = [areas.centroid(r) for r in pylon_rings]
    origin = rules.xz(centres[0])
    span = math.hypot(centres[1][0] - origin[0], centres[1][1] - origin[1])
    # the direction as it is written, so the engine's stations along the axis are the builder's.
    direction = (round((centres[1][0] - origin[0]) / span, rules.decimals["unit"]), round((centres[1][1] - origin[1]) / span, rules.decimals["unit"]))
    normal = (-direction[1], direction[0])

    def station(p):
        return (p[0] - origin[0]) * direction[0] + (p[1] - origin[1]) * direction[1]

    def lateral(p):
        return (p[0] - origin[0]) * normal[0] + (p[1] - origin[1]) * normal[1]

    def on_axis(s):
        return (origin[0] + direction[0] * s, origin[1] + direction[1] * s)
    middle = on_axis(span / PAIR)
    main = [o for o in outlines if areas.point_in_ring(o["ring"], middle[0], middle[1])]
    if len(main) != 1:
        raise common.BuildError(f"{len(main)} outlines of relation {el['bridgeRelation']} hold the middle of the axis; one is the main span")
    main = main[0]
    for o in outlines:
        o["role"] = "main span" if o is main else ("approach, first pylon side" if station(areas.centroid(o["ring"])) < span / PAIR else "approach, second pylon side")

    carried, carried_counts = carried_ways(region, name, source, city_file, srules, rules, table)
    barrier = table.value(rules.ids["barrierWidth"])
    for c in carried:
        between = [lateral(p) for line in c["polylines"] for _s, p in sampled(line, rules.steps["carriedM"]) if 0 <= station(p) <= span]
        c["offset"] = rules.m(sum(between) / len(between)) if between else None

    # ---- the deck-top table ---------------------------------------------------------------
    line, chain_ids = profile_chain(carried, el["bridgeProfileWay"])
    cum = arc(line)
    length = cum[-1]
    lift = rules.road_lift
    floors, ground_rows = [], []
    for s, p in sampled(line, rules.steps["profileM"]):
        q, g = ground.at(p, rules)
        if g is not None and ground.is_land(q[0], q[1]):
            floors.append((s, g + lift))
            ground_rows.append((s, g))
    depth_ratio = table.value(rules.ids["depthRatio"])
    outside = [cum[i + 1] - cum[i] for i in range(len(line) - 1)
               if not areas.point_in_ring(main["ring"], (line[i][0] + line[i + 1][0]) / PAIR, (line[i][1] + line[i + 1][1]) / PAIR)]
    longest = max(outside)
    depth = depth_ratio * longest
    state = set(srules.mirrors["stateRouteClasses"])
    crossings = []
    for seg in contract_segments:
        if seg["sep"]:
            continue
        a, b = (seg["p"][0], seg["p"][1]), (seg["p"][PAIR], seg["p"][PAIR + 1])
        for i in range(len(line) - 1):
            hit = streets.crossing_point(line[i], line[i + 1], a, b)
            if hit is None:
                continue
            s = cum[i] + math.hypot(hit[0] - line[i][0], hit[1] - line[i][1])
            if s <= rules.node_snap or s >= length - rules.node_snap:
                continue
            q, g = ground.at(hit, rules)
            if g is None or not ground.is_land(q[0], q[1]):
                continue
            clearance = table.value(rules.ids["clearanceFreeway" if seg["hw"] in state else "clearanceLocal"])
            crossings.append({"s": rules.m(s), "at": list(q), "street": seg["n"], "segment": seg["id"], "class": seg["hw"], "ground": rules.m(g),
                              "clearance": clearance, "floor": rules.m(g + lift + clearance + depth)})
            floors.append((s, g + lift + clearance + depth))
    crossings.sort(key=lambda c: (c["s"], c["segment"]))
    hull = majorant(floors)
    # the table is the hull itself: its vertices, straight between them.
    stations = [rules.m(s) for s, _h in hull]
    tops = [rules.up(h) for _s, h in hull]
    table_hull = list(zip(stations, tops))
    slack = PAIR * rules.tol["concaveM"]
    check_deck_table(table_hull, floors, slack)
    # where the deck lies on the ground.
    strip, run = [], None
    for s, g in ground_rows:
        low = on_hull(table_hull, s) - (g + lift) < depth
        if low and run is None:
            run = [s, s]
        elif low:
            run[1] = s
        elif run is not None:
            strip.append(run)
            run = None
    if run is not None:
        strip.append(run)
    strip = [[rules.m(a), rules.m(b)] for a, b in strip if b > a]
    grades = [abs(tops[i + 1] - tops[i]) / (stations[i + 1] - stations[i]) for i in range(len(tops) - 1) if stations[i + 1] > stations[i]]
    steepest = max(grades)
    limit = {"rolling": table.value(rules.ids["gradeRolling"]), "mountainous": table.value(rules.ids["gradeMountainous"])}
    touch = []
    for end, s in (("start", 0), ("end", length)):
        q, g = ground.at(point_at(line, cum, s), rules)
        touch.append({"end": end, "at": list(q), "ground": rules.m(g) if g is not None else None, "roadLift": lift, "deckTop": tops[0 if end == "start" else -1]})

    def top_at(p):
        s, _ = project(line, cum, p)
        return on_hull(table_hull, s), s

    # ---- pylons ---------------------------------------------------------------------------
    parts = [p for p in city_file["buildingParts"] if p.get("of") in el["bridgePylonOutlines"]]
    pylon_ground = {}
    for oid, centre in zip(el["bridgePylonOutlines"], centres):
        q, g = ground.at(centre, rules)
        pylon_ground[oid] = {"outline": str(oid), "at": list(q), "ground": rules.m(g)}
    towers, bases, left = [], [], collections.Counter()
    tower_floor = {}
    for p in parts:
        if p.get("minHeight") is not None:
            g = pylon_ground[p["of"]]["ground"]
            tower_floor.setdefault(p["of"], set()).add(p["minHeight"])
            towers.append({"id": str(p["id"]), "of": str(p["of"]), "ring": p["points"], "heightTag": p["height"], "minHeightTag": p["minHeight"],
                           "bottom": rules.m(g + p["minHeight"]), "top": rules.m(g + p["height"])})
    half_of = {c["id"]: c["width"] / PAIR + barrier for c in carried}
    swept = [(station(p), lateral(p), half_of[c["id"]]) for c in carried for l in c["polylines"] for _s, p in sampled(l, rules.steps["sweepM"])]
    for p in parts:
        if p.get("minHeight") is not None:
            continue
        ring = pairs(p["points"])
        s_lo, s_hi = min(station(q) for q in ring), max(station(q) for q in ring)
        inside = [(u - h, u + h) for s, u, h in swept if s_lo <= s <= s_hi]
        floors_of = tower_floor.get(p["of"], set())
        if not inside or len(floors_of) != 1:
            left["base with no carried way across it or no one tower floor"] += 1
            continue
        lo, hi = min(a for a, _ in inside), max(b for _, b in inside)
        pieces = [clip(ring, (origin[0] + normal[0] * lo, origin[1] + normal[1] * lo), normal, -1),
                  clip(ring, (origin[0] + normal[0] * hi, origin[1] + normal[1] * hi), normal, 1)]
        pieces = [[rules.xz(q) for q in piece] for piece in pieces if piece]
        clean = [piece for piece in pieces if len(piece) >= PARABOLA_POINTS and is_simple(piece) and areas.area_of(piece) >= rules.tol["sliverM2"]]
        if len(clean) != len(pieces) or not clean:
            left["base whose remainder is a sliver or not a clean polygon set"] += 1
            continue
        if corridor_overlap(clean, lateral, lo, hi, 1 / 10 ** rules.decimals["plan"]):
            left["base whose remainder still overlaps the corridor"] += 1
            continue
        g = pylon_ground[p["of"]]["ground"]
        bases.append({"id": str(p["id"]), "of": str(p["of"]), "mappedRing": p["points"], "rings": [flat(piece) for piece in clean],
                      "corridor": {"from": rules.m(lo), "to": rules.m(hi), "note": "offsets across the axis, metres"},
                      "bottom": rules.m(g), "top": rules.m(g + next(iter(floors_of))), "areaM2": rules.m(sum(areas.area_of(piece) for piece in clean)),
                      "mappedAreaM2": rules.m(areas.area_of(ring))})

    # ---- the arch -------------------------------------------------------------------------
    ele = [c for c in carried if c.get("eleTag")]
    arch = {"axis": {"origin": list(origin), "direction": [direction[0], direction[1]], "pylonLines": [0, rules.m(span)],
                     "note": "stations are metres along the axis from the first pylon outline's centroid toward the second's"},
            "memberWidth": barrier, "bracing": "none drawn", "leftOut": {}}
    if len(ele) == 1 and len(tower_floor) == PAIR and all(len(v) == 1 for v in tower_floor.values()):
        crown = streets.tag_number(srules, ele[0]["eleTag"])
        at_pylon = [pylon_ground[oid]["ground"] + next(iter(tower_floor[oid])) for oid in el["bridgePylonOutlines"]]
        top = [(0, at_pylon[0]), (span / PAIR, crown), (span, at_pylon[1])]
        ends = [min(station(q) for q in main["ring"]), max(station(q) for q in main["ring"])]
        springs = []
        for s in ends:
            q = rules.xz(on_axis(s))
            springs.append({"s": rules.m(s), "at": list(q), "ground": ground.crest(q[0], q[1])})
        if all(sp["ground"] is not None for sp in springs):
            depth_at_pylon = sum(at_pylon) / PAIR - sum(sp["ground"] for sp in springs) / PAIR
            low = [(ends[0], springs[0]["ground"]), ((ends[0] + ends[1]) / PAIR, crown - depth_at_pylon), (ends[1], springs[1]["ground"])]
            arch.update(crownEleTag={"way": ele[0]["id"], "value": ele[0]["eleTag"], "note": "AMBIGUOUS: an ele tag on a footway the bridge carries; read as the top chord's crown"},
                        topChord=[[rules.m(s), rules.m(h)] for s, h in top], lowerChord=[[rules.m(s), rules.m(h)] for s, h in low],
                        springings=[dict(sp, ground=rules.m(sp["ground"])) for sp in springs], trussDepthAtPylonLine=rules.m(depth_at_pylon))
            lower = parabola(low)
            way = next(c for c in carried if c["id"] == str(el["bridgeProfileWay"]))
            panels = []
            for q in way["polylines"][0]:
                s = station(q)
                if 0 < s < span:
                    deck, _ = top_at(q)
                    chord = lower(s)
                    panels.append({"s": rules.m(s), "at": [q[0], q[1]], "deckTop": rules.m(deck), "chord": rules.m(chord),
                                   "member": "hanger" if chord > deck else "post"})
            if len(panels) >= PAIR:
                arch["panelPoints"] = panels
                arch["panelNote"] = ("one member at each mapped vertex of the profile way between the pylon lines, between the lower chord and the deck top: "
                                     "a hanger where the chord is above the deck, a post where it is below")
            else:
                arch["leftOut"]["panel members (fewer than two mapped vertices between the pylon lines)"] = len(panels)
        else:
            arch["leftOut"]["chords (a springing has no land cell beside it)"] = 1
    else:
        arch["leftOut"]["chords (not exactly one ele tag on a carried way, or the towers disagree on their floor)"] = 1

    # ---- approach piers -------------------------------------------------------------------
    drawn = [((seg["p"][0], seg["p"][1]), (seg["p"][PAIR], seg["p"][PAIR + 1]), seg["w"] / PAIR) for seg in contract_segments if not seg["sep"]]
    piers, dropped = [], collections.Counter()
    for i, q in enumerate(line[1:-1], 1):
        s_axis = station(q)
        if 0 <= s_axis <= span:
            continue
        s = cum[i]
        if any(a <= s <= b for a, b in strip):
            dropped["in a surface-strip stretch"] += 1
        elif building_index.holding(q[0], q[1]):
            dropped["inside a building outline"] += 1
        elif any(streets.along(a, b, q)[1] <= half for a, b, half in drawn):
            dropped["on a drawn carriageway"] += 1
        else:
            w, g = ground.at(q, rules)
            piers.append({"s": rules.m(s), "at": list(w), "ground": rules.m(g) if g is not None else None, "deckTop": rules.up(on_hull(table_hull, s))})

    # ---- what is held (landmark-rules.json `held`): words of the rules file, figures measured here.
    words = rules.held
    reasons = {"clearance": words["deckReasons"]["clearance"], "support": words["deckReasons"]["support"]}
    if steepest > limit["mountainous"]:
        reasons["grade"] = f"{words['deckReasons']['grade']} ({round(steepest, PARABOLA_POINTS + 1)} against {limit['mountainous']})"
    members = sorted(p["s"] for p in arch.get("panelPoints", []))
    marks = [0] + members + [span]
    gap = max(b - a for a, b in zip(marks, marks[1:]))
    held = {
        "deck": {"rule": words["deck"], "reasons": dict(sorted(reasons.items())), "deckM": rules.m(length), "approachPiers": len(piers), "crossings": len(crossings)},
        "arch": {"rule": words["arch"], "panelPoints": len(members), "longestStretchWithoutAMemberM": rules.m(gap), "deckLongestMappedSpanM": rules.m(longest),
                 "chordsARib": PAIR if "topChord" in arch else 0},
        "pylons": {"rule": words["pylons"], "built": True},
    }

    for c in carried:
        c["polylines"] = [flat(l) for l in c["polylines"]]
    doc = {
        "name": name, "relation": str(el["bridgeRelation"]), "structureTag": rel_tags.get("bridge:structure", ""),
        "outlines": [dict(o, ring=flat(o["ring"])) for o in outlines],
        "axis": arch["axis"],
        "pylons": {"ground": [pylon_ground[oid] for oid in el["bridgePylonOutlines"]], "towers": towers, "bases": bases, "basesLeftOut": dict(sorted(left.items())),
                   "partsAccounted": len(towers) + len(bases) + sum(left.values())},
        "carried": carried,
        "deck": {
            "profileWays": chain_ids, "centreline": flat(line), "lengthM": rules.m(length), "stations": stations, "top": tops,
            "tableNote": "the deck top is straight between the rows of `stations` (metres along `centreline`) and `top`",
            "depth": {"value": rules.m(depth), "ratio": depth_ratio, "longestMappedSpanOutsideTheMainSpan": rules.m(longest)},
            "barrier": {"width": barrier, "height": table.value(rules.ids["barrierHeight"])},
            "roadLift": lift, "crossings": crossings, "surfaceStrip": strip, "surfaceStripM": rules.m(sum(b - a for a, b in strip)),
            "touchDown": touch, "steepestGrade": round(steepest, PARABOLA_POINTS + 1), "gradeLimits": limit,
            "overTheGradeLimit": steepest > limit["mountainous"], "paintLift": rules.marking_lift,
        },
        "arch": {k: v for k, v in arch.items() if k != "axis"},
        "approachPiers": {"piers": piers, "dropped": dict(sorted(dropped.items()))},
        "held": held,
    }
    report = {"carried": carried_counts, "carriedWays": len(carried), "profileWays": chain_ids, "profileM": rules.m(length), "deckDepthM": rules.m(depth),
              "surfaceStripM": doc["deck"]["surfaceStripM"], "surfaceStrip": strip, "steepestGrade": doc["deck"]["steepestGrade"], "gradeLimits": limit,
              "overTheGradeLimit": doc["deck"]["overTheGradeLimit"], "crossings": len(crossings), "towers": len(towers), "bases": len(bases),
              "basesLeftOut": dict(sorted(left.items())), "panelPoints": dict(sorted(collections.Counter(p["member"] for p in arch.get("panelPoints", [])).items())), "archLeftOut": arch["leftOut"],
              "piers": len(piers), "piersDropped": dict(sorted(dropped.items())), "highestDeckTop": max(tops), "touchDown": touch, "held": held,
              "widthOrigins": dict(sorted(collections.Counter(c["widthOrigin"] for c in carried).items()))}
    return doc, report, {c["id"] for c in carried if c["kind"] == VEHICLE}


# --------------------------------------------------------------------------
# the Opera House
# --------------------------------------------------------------------------

def opera_house(region, city_file, ground, srules, rules):
    el = rules.elements
    of = f"r{el['operaHouseRelation']}"
    record = next(b for b in city_file["detailBuildings"] if str(b["id"]) == of)
    outline = pairs(record["points"])
    at, g = ground.at(areas.centroid(outline), rules)
    level = streets.tag_number(srules, region.relations[el["operaUpperPodiumRelation"]][0].get("level"))
    podium = None if level is None or g is None else rules.m(g + level * ground.storey)
    rings = []
    for p in city_file["buildingParts"]:
        if str(p.get("of")) != of:
            continue
        if p.get("relation") is not None:
            tags = region.relations[p["relation"]][0]
            element = f"relation/{p['relation']}"
        else:
            tags = region.ways[int(p["id"])][1]
            element = f"way/{p['id']}"
        layer = tags.get("layer")
        rings.append({"id": str(p["id"]), "element": element, "roofShape": p.get("roofShape"), "layer": int(layer) if layer and layer.lstrip("-").isdigit() else None,
                      "heightTag": tags.get("height"), "ring": pairs(p["points"])})
    # groups: rings joined where they share a vertex.
    parent = list(range(len(rings)))

    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x
    at_vertex = {}
    for i, r in enumerate(rings):
        for q in r["ring"]:
            if q in at_vertex:
                parent[find(i)] = find(at_vertex[q])
            else:
                at_vertex[q] = i
    roots = {find(i) for i in range(len(rings))}
    group_of = {root: n for n, root in enumerate(sorted(roots, key=lambda root: min(rings[i]["id"] for i in range(len(rings)) if find(i) == root)))}
    left = collections.Counter()
    for i, r in enumerate(rings):
        r["group"] = group_of[find(i)]
        ring = r["ring"]
        r["rise"] = None
        if podium is None:
            r["leftOut"] = "no podium level"
        elif r["roofShape"] is None and not r["heightTag"]:
            r["leftOut"] = "no roof:shape tag and no height tag"
        elif r["layer"] is None:
            r["leftOut"] = "no layer tag"
        elif not is_simple(ring):
            r["leftOut"] = "a ring that crosses itself"
        elif r["roofShape"] in ROUND_SHAPES:
            r["rise"] = rules.m(span_across(ring, long_axis(ring)) / PAIR)
        elif r["roofShape"] in CAP_SHAPES:
            c = areas.centroid(ring)
            r["rise"] = rules.m(max(math.hypot(q[0] - c[0], q[1] - c[1]) for q in ring))
        else:
            r["leftOut"] = f"a roof:shape with no rule ({r['roofShape']})"
        if r["rise"] is not None and r["rise"] <= 0:
            r["rise"], r["leftOut"] = None, "a rise that is not above its base"
    # bases, tier by tier.
    layers = sorted({r["layer"] for r in rings if r["rise"] is not None})
    vertices = [set(r["ring"]) for r in rings]
    for n, layer in enumerate(layers):
        for i, r in enumerate(rings):
            if r["rise"] is None or r["layer"] != layer:
                continue
            below = [o["base"] + o["rise"] for j, o in enumerate(rings)
                     if n and o["rise"] is not None and o["layer"] == layers[n - 1] and o["group"] == r["group"] and vertices[i] & vertices[j]]
            r["base"] = rules.m(max(below)) if below else podium
            r["standsOn"] = "the tier below" if below else "the podium"
    out = []
    for r in rings:
        rec = {"id": r["id"], "element": r["element"], "roofShape": r["roofShape"], "layer": r["layer"], "group": r["group"], "ring": flat(r["ring"])}
        if r["rise"] is None:
            rec["leftOut"] = r["leftOut"]
            left[r["leftOut"]] += 1
        else:
            rec.update(base=r["base"], rise=r["rise"], top=rules.m(r["base"] + r["rise"]), standsOn=r["standsOn"])
        out.append(rec)
    shapes = collections.Counter(str(r["roofShape"]) for r in rings)
    drawn = collections.Counter(str(r["roofShape"]) for r in rings if r["rise"] is not None)
    doc = {"name": record.get("name", ""), "record": of, "outline": record["points"], "levelsTag": record.get("levels"),
           "podium": {"at": list(at), "ground": rules.m(g) if g is not None else None, "levelTag": region.relations[el["operaUpperPodiumRelation"]][0].get("level"),
                      "levelOf": f"relation/{el['operaUpperPodiumRelation']}", "storey": ground.storey, "top": podium},
           "rings": out}
    tops = [r["top"] for r in out if "top" in r]
    report = {"rings": len(out), "byRoofShape": dict(sorted(shapes.items())), "drawnByRoofShape": dict(sorted(drawn.items())), "leftOut": dict(sorted(left.items())),
              "groups": len(group_of), "tiers": layers, "podiumTop": doc["podium"]["top"], "highestTop": max(tops) if tops else None,
              "onThePodium": sum(1 for r in out if r.get("standsOn") == "the podium"), "onTheTierBelow": sum(1 for r in out if r.get("standsOn") == "the tier below")}
    return doc, report


# --------------------------------------------------------------------------
# the quay
# --------------------------------------------------------------------------

def decode_layer(layer, quantum):
    out, k = [], 0
    for n, osm_ref in zip(layer["len"], layer["osm"]):
        x = z = 0
        pts = []
        for _ in range(n):
            x, z = x + layer["xy"][k], z + layer["xy"][k + 1]
            k += PAIR
            pts.append((common.num(x * quantum), common.num(z * quantum)))
        out.append((osm_ref, pts))
    return out


def quay(region, city_file, pier_file, city, ground, rules):
    box = rules.typed["quayBox"]
    x0, z1 = city.frame.project(box["minLat"], box["minLon"])
    x1, z0 = city.frame.project(box["maxLat"], box["maxLon"])

    def inside(p):
        return x0 <= p[0] <= x1 and z0 <= p[1] <= z1
    edges, counts = [], collections.Counter()
    for ri, ring_flat in enumerate(city_file["boundary"]):
        ring = pairs(ring_flat)
        run = []
        for i in range(len(ring) + 1):
            a, b = ring[i % len(ring)], ring[(i + 1) % len(ring)]
            mid = ((a[0] + b[0]) / PAIR, (a[1] + b[1]) / PAIR)
            if i < len(ring) and inside(mid):
                if not run:
                    run.append(a)
                run.append(b)
            else:
                if len(run) > 1:
                    edges.append((ri, run))
                run = []
    out_edges, crest_samples = [], []
    for ri, run in edges:
        rows = []
        for s, p in sampled(run, rules.steps["quayM"]):
            q = rules.xz(p)
            crest, foot = ground.crest(q[0], q[1]), ground.foot(q[0], q[1])
            if crest is None or foot is None:
                counts["edge samples with no land cell or no water cell beside them (not written)"] += 1
                continue
            rows.append([q[0], q[1], rules.m(crest), rules.m(foot)])
            crest_samples.append((q, crest))
        if len(rows) > 1:
            out_edges.append({"boundaryRing": ri, "points": rows, "lengthM": rules.m(arc([(r[0], r[1]) for r in rows])[-1])})
        else:
            counts["shore runs with fewer than two samples (not written)"] += 1
    quantum = pier_file["meta"]["quantum"]
    piers = []
    for layer, closed in (("piers", True), ("pierLines", False)):
        for ref, pts in decode_layer(pier_file[layer], quantum):
            if not any(inside(p) for p in pts):
                continue
            kind, _, num_id = ref.partition("/")
            tags = None
            if kind == "way" and int(num_id) in region.ways:
                tags = region.ways[int(num_id)][1]
            elif kind == "relation" and int(num_id) in region.relations:
                tags = region.relations[int(num_id)][0]
            rec = {"osm": ref, "area": closed, "points": flat(pts), "name": (tags or {}).get("name", ""), "tag": (tags or {}).get("man_made", "")}
            if tags is None:
                rec["floating"] = None
                counts["piers not matched to an element of the extract"] += 1
            else:
                rec["floating"] = {"yes": True, "no": False}.get(tags.get("floating"))
                counts[f"piers with floating={tags.get('floating', 'untagged')}"] += 1
            near = None
            for q, crest in crest_samples:
                d = min(math.hypot(p[0] - q[0], p[1] - q[1]) for p in pts)
                if d <= rules.tol["quayTouchM"] and (near is None or d < near[0]):
                    near = (d, crest)
            if near is None:
                rec["deck"] = None
                rec["leftOut"] = "touches no shore edge of the box"
                counts["piers with no deck height (touch no shore edge)"] += 1
            else:
                rec["deck"] = rules.m(near[1])
                counts["piers with a deck height"] += 1
            piers.append(rec)
    doc = {"box": {"name": box["name"], "minX": common.num(x0), "minZ": common.num(z0), "maxX": common.num(x1), "maxZ": common.num(z1), "typed": box["typed"]},
           "edges": out_edges, "edgeNote": "points are [x, z, crest, foot]: the shore edge of the city file's boundary rings inside the box, the land cell's ground and the water cell's seabed beside it",
           "piers": piers}
    crests = [r[PAIR] for e in out_edges for r in e["points"]]
    feet = [r[PAIR + 1] for e in out_edges for r in e["points"]]
    report = {"edges": len(out_edges), "edgeM": rules.m(sum(e["lengthM"] for e in out_edges)), "piers": len(piers), "counts": dict(sorted(counts.items())),
              "crest": {"min": min(crests), "max": max(crests)} if crests else None, "foot": {"min": min(feet), "max": max(feet)} if feet else None}
    return doc, report


def station_floor(city_file, rules):
    wanted = {str(i) for i in rules.elements["stationRecords"]}
    out = []
    for b in city_file["detailBuildings"]:
        if str(b["id"]) in wanted:
            out.append({"record": str(b["id"]), "building": b.get("building", ""), "layerTag": b.get("layer"), "levelsTag": b.get("levels"), "ring": b["points"],
                        "note": "a building record that stands on a viaduct: its outline is a floor over the street, not a volume from the ground"})
    return out


# --------------------------------------------------------------------------
# the build
# --------------------------------------------------------------------------

def build(city, region, city_file, street_contract, pier_file, ground, srules, rules, table):
    """(landmarks document, structures contract, report)."""
    source = streets.source_of_osm_city_file(city_file, srules)
    reasons = {}
    drawn, _selection = streets.select(source, srules, reasons=reasons)
    drawn_ids = {w["way"] for w in drawn["ways"]}
    contract_ways = {seg["sid"][len(srules.contract["streetIdPrefix"]):] for seg in street_contract["segments"]}
    if contract_ways != drawn_ids:
        raise common.BuildError("the tracked street contract does not hold the ways the selection draws: rebuild it (build-streets.py) before this file")
    index, obstacles = obstacle_index(city_file, rules, table, ground)
    all_buildings = areas.Index(rules.steps["indexCellM"])
    for b in city_file.get("detailBuildings", []):
        ring = pairs(b.get("points", []))
        if len(ring) >= PARABOLA_POINTS and not str(b.get("layer", "0")).startswith("-"):
            all_buildings.add(ring, str(b["id"]))
    bridge_doc, bridge_report, carried_ids = bridge(region, city, city_file, source, street_contract["segments"], ground, srules, rules, table, all_buildings)
    kept, part_report = partition(source, reasons, drawn_ids, city.window_m(), carried_ids, srules, rules, table, index)
    part_report["obstacles"] = obstacles
    if {w["way"] for w in kept} & drawn_ids:
        raise common.BuildError("a kept structure way is also a drawn street")
    contract, street_report = structures_contract(kept, source, srules, table, city.id)
    kept_ids = {w["way"] for w in kept}
    for c in bridge_doc["carried"]:
        if c["kind"] == VEHICLE:
            c["inStructuresFile"] = c["id"] in kept_ids
    opera_doc, opera_report = opera_house(region, city_file, ground, srules, rules)
    quay_doc, quay_report = quay(region, city_file, pier_file, city, ground, rules)
    samples = [[p[0], p[1], rules.m(v)] for p, v in sorted(ground.samples.items()) if v is not None]
    origins = collections.defaultdict(lambda: [0, 0, 0])
    lanes_origin = {w["way"]: streets.lanes_origin(srules, w["oneway"], w["lanes"]) for w in kept}
    for seg in contract["segments"]:
        row = origins[lanes_origin[seg["sid"][len(srules.contract["streetIdPrefix"]):]]]
        row[0] += 1
        row[1] += math.hypot(seg["p"][PAIR] - seg["p"][0], seg["p"][PAIR + 1] - seg["p"][1])
    for way, origin in lanes_origin.items():
        origins[origin][PAIR] += 1
    two_way_one = [w for w in kept if w["oneway"] == 0 and w["lanes"] == 1]
    doc = {
        "version": LANDMARKS_VERSION,
        "city": city.id,
        "note": "Landmark data of the city, built from cleared data by eo_citydata/landmarks.py under " + rules.doc["version"] + ". Heights are metres above the elevation "
                "grid's vertical datum. Every height that is not an OpenStreetMap tag is INFERRED by a rule of the rules file; none is a survey of the real thing.",
        "frame": city_file["meta"]["frame"],
        "verticalDatum": ground.datum,
        "bridge": bridge_doc,
        "operaHouse": opera_doc,
        "quay": quay_doc,
        "stationFloor": station_floor(city_file, rules),
        "gridSamples": {"note": "every point whose ground height feeds a written figure, as [x, z, metres above the datum]: the elevation grid sampled bilinearly at the written point",
                        "points": samples},
    }
    report = {
        "city": city.id, "rules": rules.doc["version"],
        "partition": part_report, "structures": {"counts": street_report["counts"], "byClass": street_report["byClass"], "tiers": street_report["tiers"],
                                                 "lanesOrigin": {o: {"segments": row[0], "km": round(row[1] / MM_PER_M, srules.contract["metresDecimals"]), "ways": row[PAIR]}
                                                                 for o, row in sorted(origins.items())},
                                                 "twoWayWaysTaggedOneLane": {"ways": len(two_way_one),
                                                                             "segments": sum(1 for seg in contract["segments"] if seg["sid"][len(srules.contract["streetIdPrefix"]):] in {w["way"] for w in two_way_one})},
                                                 "lanesTagNotWritten": street_report["lanesTagNotWritten"], "tableValuesRead": street_report["tableValuesRead"]},
        "bridge": bridge_report, "operaHouse": opera_report, "quay": quay_report, "stationFloor": len(doc["stationFloor"]), "gridSamples": len(samples),
        "tableValuesRead": [{"id": entry_id, "key": key, "metricValue": value} for (entry_id, key), value in sorted(table.used.items())],
    }
    return doc, contract, report
