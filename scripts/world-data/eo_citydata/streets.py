"""The drawn-street contract (`eo-street-city-v1`) of a city, from its city file.

The engine draws streets from one file per city: every centreline edge of
every way as a two-point segment with its cross-section (lanes, parking and
cycle bands, shoulders, footways), the signalised junctions, and the mapped
crossings. San Francisco's is a frozen export whose exporter is gone; this
module writes the same schema from a city file alone.

Where each value comes from, in three tiers that the build report counts:

  survey     the way's own OpenStreetMap tag, as the city file carries it
             (lanes, oneway, maxspeed, sidewalk, parking, cycleway, width)
  borrowed   an entry of the jurisdiction's street-standards table, named by
             id in street-contract-rules.json (every width and default speed)
  INFERRED   a rule of the builder where the survey says nothing: the lane
             count of an untagged way, a lane count that is not the way's
             `lanes` tag (the simulation's lane rule gives a two-way way a
             lane each way whatever its tag says; counted on its own in the
             report as `lanesTagNotWritten`), a footway on an untagged street, the
             street type of a class, a parking orientation, a footway held
             back to the building line, a signal moved onto its junction

No street dimension is written in this file. A number is a table entry, a
tag, an engine option, or a named rule of street-contract-rules.json; the
integers below are structure (an edge has two ends) and unit powers of ten.
Every kerb-to-kerb width is therefore an ESTIMATE: lanes times the table's
lane width plus the tagged bands, not a measured carriageway.

Sides. A lane's `lateral` is measured to the driver's left of the way's
direction, so the forward lanes sit on the negative side. The contract's
`l` fields (`sl`, `pl`, `cl`, `shl`, ...) are that negative side: the
RIGHT-hand side of the way's direction as OpenStreetMap names it, and `r`
is OpenStreetMap's left. The frozen file is written the same way.

Python 3 standard library only.
"""
import collections
import json
import math
import os

from . import common

RULES_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "street-contract-rules.json")
SEGMENT_KEYS = ("cbl", "cbr", "ckl", "ckr", "cl", "cr", "hw", "id", "k", "kmh", "ll", "ln", "med", "ms", "n", "ow", "p", "ped", "pl", "pr",
                "row", "sep", "shl", "shr", "sid", "sl", "sr", "st", "sw", "w")
IDENTITIES = (
    "I1 lanes: `ll` has `ln` lanes, at least one",
    "I2 width: `w` is the lane widths plus parking, cycle bands and shoulders (buffers are inside the cycle band's side, not added)",
    "I3 order: lane centres ascend and each lane abuts the next",
    "I4 centre: the travelled way sits off the centreline by half the difference of the two sides' bands",
    "I5 directions: forward lanes first, then lanes of no direction, then backward lanes",
    "I6 one way: a one-way segment carries lanes of its own direction only; a two-way motor segment carries both",
    "I7 footways: `sw` is the wider of `sl` and `sr`, none negative, and `ped` is the opposite of `sep`",
    "I8 bands: no band is negative, a kerbside flag or a buffer needs its cycle band, a buffer needs the kerbside flag",
)
TIERS = ("survey", "borrowed", "inferred")

# Units and structure, never a street value.
CM_PER_M = 100
MM_PER_M = 1000
DM_PER_M = 10
MM_PER_CM = MM_PER_M // CM_PER_M
HALF_CM_IN_MM = MM_PER_CM // 2
ONEWAY_NAMES = {1: "increasing", -1: "decreasing", 0: "both"}
LANE_FIELDS = ("dir", "role", "width", "lateral", "motor")


def pointer(doc, path, where):
    for key in path:
        if not isinstance(doc, dict) or key not in doc:
            raise common.BuildError(f"{where}: no {'.'.join(path)}")
        doc = doc[key]
    return doc


class Table:
    """The street-standards table, read by entry id. A value that is not a
    verified number is a refusal, as `eo_data::CaStandards::metric` refuses."""

    def __init__(self, path):
        self.path = path
        self.sha256 = common.sha256_file(path)
        with open(path, encoding="utf-8") as f:
            self.metric = {e["id"]: e.get("metricValue") for e in json.load(f)["entries"]}
        self.used = {}

    def value(self, ref):
        entry_id, key = ref["id"], ref.get("key")
        v = self.metric.get(entry_id)
        if key is not None:
            v = v.get(key) if isinstance(v, dict) else None
        if isinstance(v, bool) or not isinstance(v, (int, float)):
            raise common.BuildError(f'street standard "{entry_id}"{f" [{key}]" if key else ""} has no verified scalar metric value')
        self.used[(entry_id, key or "")] = v
        return v


class Rules:
    """street-contract-rules.json, with the engine options it points at."""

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
        self.node_snap = pointer(options, engine["nodeSnap"], self.options_file)
        self.min_sidewalk = pointer(options, engine["minSidewalkWidth"], self.options_file)
        self.unpaved_classes = frozenset(pointer(options, engine["excludeHighways"], self.options_file))
        self.mirrors = self.doc["mirrors"]
        self.ids = self.doc["tableIds"]
        self.classes = self.doc["classes"]
        self.survey = self.doc["survey"]
        self.joins = self.doc["joins"]
        self.contract = self.doc["contract"]
        self.selection = self.doc["selection"]
        self.vehicle_classes = frozenset(self.mirrors["vehicleClasses"])
        self.drawn_non_vehicle = frozenset(self.selection["drawnNonVehicleClasses"])
        self.flush_classes = sorted(self.selection["flushClasses"])
        if not set(self.flush_classes) <= self.drawn_non_vehicle or self.drawn_non_vehicle & self.vehicle_classes:
            raise common.BuildError("street-contract-rules.json: every flush class is a drawn non-vehicle class, and no drawn non-vehicle class is a vehicle class")
        self.controlled_access = frozenset(pointer(self.doc, self.selection["controlledAccessClasses"], "street-contract-rules.json"))

    def fold(self, highway):
        hw = highway.strip().lower()
        return self.classes["fold"].get(hw, hw)

    def paved(self, highway, separated):
        """Whether the engine paves a segment of this class at grade."""
        return not separated and highway not in self.unpaved_classes


# --------------------------------------------------------------------------
# values: the engine's own arithmetic, mirrored
# --------------------------------------------------------------------------

def round_half_up(x):
    """`f64::round` for a value that is not negative."""
    return math.floor(x * 2 + 1) // 2


def number_and_unit(raw):
    """The leading number of a tag and what follows it, lower-cased, as
    `parse_speed_limit_kmh` splits one; None where there is no number."""
    v = raw.strip()
    end = 0
    while end < len(v) and (v[end] == "." or (v[end].isascii() and v[end].isdigit())):
        end += 1
    try:
        return float(v[:end]), v[end:].strip().lower()
    except ValueError:
        return None


def speed_kmh(rules, raw):
    """`eo_data::standards::parse_speed_limit_kmh`: 0 where the tag gives no speed."""
    v = raw.strip()
    if len(v) > 2 and v[0].isascii() and v[0].isupper() and v[1].isascii() and v[1].isupper() and v[2] == ":":
        return 0
    parsed = number_and_unit(v)
    if parsed is None:
        return 0
    factor = rules.mirrors["speedUnitsToKmh"].get(parsed[1])
    return 0 if factor is None else round_half_up(parsed[0] * factor)


def ceil_cm(rules, metres):
    """`CaStandards::ceil_to_cm`, in whole centimetres: never under the standard."""
    return math.ceil(metres * CM_PER_M - rules.mirrors["ceilToCmEpsilon"])


def is_state_route(rules, highway, name):
    """`eo_data::standards::is_sf_state_route`."""
    m = rules.mirrors
    return highway in m["stateRouteClasses"] or (highway == "primary" and name.strip().lower() in m["stateRouteNamedPrimary"])


def lane_id(rules, highway, name, maxspeed):
    """Which table entry is the lane width of a way: `CaStandards::class_lane_width`."""
    ids, m = rules.ids["lane"], rules.mirrors
    if not is_state_route(rules, highway, name):
        return ids["city"]
    if highway in m["stateRouteFullLaneClasses"]:
        return ids["stateRoute"]
    posted = speed_kmh(rules, maxspeed) if maxspeed else 0
    return ids["stateRoute"] if posted > speed_kmh(rules, m["stateUrbanLaneMaxPosted"]) else ids["stateRouteUrbanLowSpeed"]


def lane_split(rules, oneway, tagged):
    """(forward, backward) lanes of a way as the simulation drives it, so the
    drawn lanes are the driven ones: the `lanes` tag, else the untagged
    count; a two-way way carries (n + 1) / 2 forward and at least one back."""
    untagged = rules.mirrors["untaggedLanes"]
    n = max(tagged if tagged else (untagged["twoWay"] if oneway == 0 else untagged["oneWay"]), 1)
    if oneway > 0:
        return n, 0
    if oneway < 0:
        return 0, n
    return (n + 1) // 2, max(n // 2, 1)


def lanes_origin(rules, oneway, tagged):
    """Where the written lane count of a way comes from: "tag" where it is
    the way's `lanes` tag, "untagged" where the way has none, and
    "tag-not-written" where the way has one and `lane_split` writes another
    count. Only the first is the survey's value."""
    if not tagged:
        return "untagged"
    return "tag" if sum(lane_split(rules, oneway, tagged)) == tagged else "tag-not-written"


def default_kmh(rules, table, highway):
    ids = rules.ids["speedMetresPerSecond"]
    mps = table.value(ids["byClass"].get(highway, ids["default"]))
    return round(mps * rules.mirrors["metresPerSecondToKmh"], rules.contract["metresDecimals"])


# --------------------------------------------------------------------------
# one way's cross-section
# --------------------------------------------------------------------------

def cross_section(way, rules, table):
    """The attributes every segment of `way` shares, widths in whole
    centimetres (`_cm` keys) and lane centres in millimetres, and the tier of
    each field. `way` is an adapter's record (see `ways_of_*`)."""
    hw = rules.fold(way["highway"])
    oneway = way["oneway"]
    sep = 1 if way["sep"] else 0
    tiers = {}
    posted = speed_kmh(rules, way["maxspeed"])
    vehicle = hw in rules.vehicle_classes
    if posted > 0:
        kmh, tiers["speed"] = posted, "survey"
    elif vehicle:
        kmh, tiers["speed"] = default_kmh(rules, table, hw), "borrowed"
    else:
        kmh = None
    lanes_tag = None
    out = {"hw": hw, "ow": ONEWAY_NAMES[oneway], "sep": sep, "ped": 1 - sep, "ms": way["maxspeed"], "kmh": kmh, "row": 0, "med": None,
           "st": rules.classes["streetType"].get(hw, rules.classes["streetTypeOther"]) if vehicle else rules.classes["streetTypeOther"]}
    bands = {key: 0 for key in ("pl", "pr", "cl", "cr", "cbl", "cbr", "shl", "shr", "sl", "sr")}
    flags = {"ckl": 0, "ckr": 0}
    notes = collections.Counter()
    if not vehicle:
        # carries no traffic: one lane of no direction, as wide as its width tag says.
        if way.get("width"):
            lane_cm, tiers["width"] = ceil_cm(rules, way["width"]), "survey"
        else:
            lane_cm, tiers["width"] = ceil_cm(rules, table.value(rules.ids["placeholderWidth"])), "inferred"
        lanes = [(0, hw, lane_cm, 0)]
    else:
        forward, backward = lane_split(rules, oneway, way["lanes"])
        origin = lanes_origin(rules, oneway, way["lanes"])
        tiers["lanes"] = "survey" if origin == "tag" else "inferred"
        if origin == "tag-not-written":
            lanes_tag = way["lanes"]
        lane_cm = ceil_cm(rules, table.value(lane_id(rules, hw, way["name"], way["maxspeed"])))
        tiers["laneWidth"] = "borrowed"
        # contract side `l` is OpenStreetMap's right of the way, `r` its left.
        for side, osm in (("l", "right"), ("r", "left")):
            orientation = way["parking"].get(osm)
            if orientation:
                ref = rules.ids["parking"].get(orientation)
                if ref is None:
                    notes["parking side with an orientation the table has no depth for"] += 1
                else:
                    bands["p" + side] = ceil_cm(rules, table.value(ref))
                    tiers["parking"] = "inferred" if way["parkingInferred"].get(osm) else tiers.get("parking", "borrowed")
            kind = way["cycle"].get(osm)
            if kind == "track":
                bands["c" + side] = ceil_cm(rules, table.value(rules.ids["cycle"]["track"]))
                bands["cb" + side] = ceil_cm(rules, table.value(rules.ids["cycle"]["trackBuffer"]))
                flags["ck" + side] = 1
                tiers["cycle"] = "borrowed"
            elif kind == "lane":
                ref = rules.ids["cycle"]["laneBesideParking" if bands["p" + side] else "lane"]
                bands["c" + side] = ceil_cm(rules, table.value(ref))
                tiers["cycle"] = "borrowed"
        shoulder = rules.ids["rampShoulder"]
        if hw in shoulder["classes"]:
            bands["shl"] = ceil_cm(rules, table.value(shoulder["driverRight"]))
            bands["shr"] = ceil_cm(rules, table.value(shoulder["driverLeft"]))
            tiers["shoulder"] = "borrowed"
        # footways: the tag where the way has one, else the class rule.
        stated = way["sidewalk"]
        inferred = hw in rules.classes["inferredSidewalkBothSides"]
        walk_cm = None
        for side, osm in (("l", "right"), ("r", "left")):
            present = stated.get(osm)
            if present is None:
                present, tier = inferred, "inferred"
            else:
                tier = "survey"
            tiers["sidewalk" + side.upper()] = tier
            if present:
                if walk_cm is None:
                    walk_cm = ceil_cm(rules, table.value(rules.ids["sidewalkByStreetType"][out["st"]]))
                    tiers["sidewalkWidth"] = "borrowed"
                bands["s" + side] = walk_cm
        x = bands["shl"] + bands["pl"] + bands["cl"]
        width_cm = lane_cm * (forward + backward) + sum(bands[key] for key in ("pl", "pr", "cl", "cr", "shl", "shr"))
        lanes = []
        for direction in [1] * forward + [-1] * backward:
            lanes.append((direction, "through", lane_cm, -HALF_CM_IN_MM * width_cm + MM_PER_CM * x + HALF_CM_IN_MM * lane_cm))
            x += lane_cm
    out.update(lanes=lanes, bands=bands, flags=flags, tiers=tiers, notes=notes, vehicle=vehicle, lanesTagNotWritten=lanes_tag)
    return out


def metres(count, per):
    """`count` units as metres, a whole number written as one (12, never 12.0)."""
    return count // per if count % per == 0 else count / per


def segment_record(section, bands):
    """The 30 keys of one segment, without `k`, `id`, `n`, `sid` and `p`."""
    lanes = section["lanes"]
    width_cm = sum(l[2] for l in lanes) + sum(bands[key] for key in ("pl", "pr", "cl", "cr", "shl", "shr"))
    rec = {key: section[key] for key in ("hw", "ow", "sep", "ped", "ms", "kmh", "row", "med", "st")}
    rec["ln"] = len(lanes)
    rec["w"] = metres(width_cm, CM_PER_M)
    rec["ll"] = [[d, role, metres(cm, CM_PER_M), metres(mm, MM_PER_M), 1 if section["vehicle"] else 0] for d, role, cm, mm in lanes]
    for key, cm in bands.items():
        rec[key] = metres(cm, CM_PER_M)
    rec.update(section["flags"])
    rec["sw"] = max(rec["sl"], rec["sr"])
    return rec


def identity_failures(seg):
    """Which of the eight identities a written segment breaks (their numbers,
    from 1). Read from the written values, in whole centimetres and millimetres."""
    cm = lambda v: round((v or 0) * CM_PER_M)  # noqa: E731
    mm = lambda v: round((v or 0) * MM_PER_M)  # noqa: E731
    lanes = [dict(zip(LANE_FIELDS, lane)) for lane in seg["ll"]]
    left = cm(seg["pl"]) + cm(seg["cl"]) + cm(seg["shl"])
    right = cm(seg["pr"]) + cm(seg["cr"]) + cm(seg["shr"])
    dirs = [l["dir"] for l in lanes]
    motor = [l["dir"] for l in lanes if l["motor"]]
    if seg["ow"] == "increasing":
        one_way = all(d > 0 for d in motor)
    elif seg["ow"] == "decreasing":
        one_way = all(d < 0 for d in motor)
    else:
        one_way = not motor or (max(motor) > 0 and min(motor) < 0) or motor == [0]
    bands = all(cm(seg[key]) >= 0 for key in ("pl", "pr", "cl", "cr", "cbl", "cbr", "shl", "shr"))
    for side in ("l", "r"):
        if seg["ck" + side] and not cm(seg["c" + side]) > 0:
            bands = False
        if cm(seg["cb" + side]) > 0 and not seg["ck" + side]:
            bands = False
    outer = 0
    if lanes:
        first, last = lanes[0], lanes[-1]
        outer = (mm(first["lateral"]) - HALF_CM_IN_MM * cm(first["width"])) + (mm(last["lateral"]) + HALF_CM_IN_MM * cm(last["width"]))
    held = [
        len(lanes) == seg["ln"] and seg["ln"] > 0,
        sum(cm(l["width"]) for l in lanes) + left + right == cm(seg["w"]),
        all(mm(b["lateral"]) - mm(a["lateral"]) == HALF_CM_IN_MM * (cm(a["width"]) + cm(b["width"])) and cm(a["width"]) > 0 for a, b in zip(lanes, lanes[1:])),
        not lanes or outer == MM_PER_CM * (left - right),
        all(a >= b for a, b in zip(dirs, dirs[1:])),
        one_way,
        cm(seg["sw"]) == max(cm(seg["sl"]), cm(seg["sr"])) and min(cm(seg["sl"]), cm(seg["sr"])) >= 0 and seg["ped"] == 1 - seg["sep"],
        bands,
    ]
    return [number + 1 for number, ok in enumerate(held) if not ok]


# --------------------------------------------------------------------------
# topology: edges, and where one paved edge is cut by another
# --------------------------------------------------------------------------

class Grid:
    """A uniform grid over segments, for neighbour queries."""

    def __init__(self, cell):
        self.cell = cell
        self.cells = collections.defaultdict(list)
        self.items = []

    def _span(self, lo, hi):
        return range(math.floor(lo / self.cell), math.floor(hi / self.cell) + 1)

    def add(self, ax, az, bx, bz, item):
        index = len(self.items)
        self.items.append(item)
        for gx in self._span(min(ax, bx), max(ax, bx)):
            for gz in self._span(min(az, bz), max(az, bz)):
                self.cells[(gx, gz)].append(index)

    def query(self, x0, z0, x1, z1):
        seen = set()
        for gx in self._span(x0, x1):
            for gz in self._span(z0, z1):
                for index in self.cells.get((gx, gz), ()):
                    if index not in seen:
                        seen.add(index)
                        yield index


def way_edges(way):
    """(edge index, a, b) for every edge of a way; the index runs on across
    the records a cut way is held in, so a segment key names one edge."""
    index = 0
    for points in way["polylines"]:
        for i in range(len(points) // 2 - 1):
            j = 2 * i
            yield index, (points[j], points[j + 1]), (points[j + 2], points[j + 3])
            index += 1


def along(a, b, p):
    """(distance of p along a->b, its distance from the edge's line within the edge)."""
    dx, dz = b[0] - a[0], b[1] - a[1]
    length = math.hypot(dx, dz)
    s = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / length
    c = min(max(s, 0), length)
    return s, math.hypot(p[0] - (a[0] + dx * c / length), p[1] - (a[1] + dz * c / length))


def crossing_point(a, b, c, d):
    """Where edge a-b meets edge c-d, or None (parallel edges do not cross)."""
    rx, rz, sx, sz = b[0] - a[0], b[1] - a[1], d[0] - c[0], d[1] - c[1]
    den = rx * sz - rz * sx
    if den == 0:
        return None
    t = ((c[0] - a[0]) * sz - (c[1] - a[1]) * sx) / den
    u = ((c[0] - a[0]) * rz - (c[1] - a[1]) * rx) / den
    if 0 <= t <= 1 and 0 <= u <= 1:
        return (a[0] + rx * t, a[1] + rz * t)
    return None


def split_marks(ways, sections, rules, stats):
    """Where each paved edge is cut: {(way index, edge index): [(distance
    along the edge, point)]}, in order.

    The street plan makes a junction only where segment ENDS meet (within its
    node snap). Two paved ways that cross, or one that ends on another, with
    no vertex in common would lie on each other with no junction, so both
    are cut there. The cut is an existing vertex wherever one is within the
    snap, else one computed point given to both edges: the ends that must
    meet are the same numbers."""
    snap, places = rules.node_snap, rules.contract["metresDecimals"]
    grid = Grid(rules.joins["indexCellM"])
    edges = []
    for wi, way in enumerate(ways):
        if rules.paved(sections[wi]["hw"], way["sep"]):
            for ei, a, b in way_edges(way):
                if a != b:
                    grid.add(a[0], a[1], b[0], b[1], len(edges))
                    edges.append((wi, ei, a, b))
    marks = collections.defaultdict(dict)

    def mark(edge, point):
        wi, ei, a, b = edge
        if math.hypot(point[0] - a[0], point[1] - a[1]) <= snap or math.hypot(point[0] - b[0], point[1] - b[1]) <= snap:
            return False
        marks[(wi, ei)][point] = along(a, b, point)[0]
        return True

    for i, edge in enumerate(edges):
        wi, _, a, b = edge
        for j in grid.query(min(a[0], b[0]) - snap, min(a[1], b[1]) - snap, max(a[0], b[0]) + snap, max(a[1], b[1]) + snap):
            other = edges[j]
            if j <= i or other[0] == wi:
                continue
            c, d = other[2], other[3]
            if a in (c, d) or b in (c, d):
                continue
            hit = crossing_point(a, b, c, d)
            if hit is not None:
                ends = [p for p in (a, b, c, d) if math.hypot(p[0] - hit[0], p[1] - hit[1]) <= snap]
                point = ends[0] if ends else (common.num(hit[0], places), common.num(hit[1], places))
                cut = mark(edge, point) + mark(other, point)
                stats["crossings without a shared vertex"] += 1
                stats["crossings cut at an existing vertex" if ends else "crossings cut at a computed point"] += 1 if cut else 0
                continue
            for end_of, onto in ((edge, other), (other, edge)):
                for p in (end_of[2], end_of[3]):
                    if along(onto[2], onto[3], p)[1] <= snap and mark(onto, p):
                        stats["ends lying on another way's edge"] += 1
    out = {}
    for key, found in marks.items():
        kept = []
        for point, s in sorted(found.items(), key=lambda item: (item[1], item[0])):
            if kept and s - kept[-1][0] <= snap:
                stats["cuts merged into a nearer one"] += 1
                continue
            kept.append((s, point))
        out[key] = kept
    return out


# --------------------------------------------------------------------------
# footways held back to the building line
# --------------------------------------------------------------------------

def building_grid(rings, rules):
    grid = Grid(rules.joins["indexCellM"])
    for ring in rings:
        n = len(ring) // 2
        for i in range(n):
            j = (i + 1) % n
            a, b = (ring[2 * i], ring[2 * i + 1]), (ring[2 * j], ring[2 * j + 1])
            if a != b:
                grid.add(a[0], a[1], b[0], b[1], (a, b))
    return grid


def free_reach(grid, a, b, normal, reach, spacing, held=None):
    """How far from the centreline a-b, toward `normal`, the ground is free
    of the grid's edges, sampled along the edge; `reach` where nothing is
    met. `held(item, distance)` gives the free distance an edge of the grid
    leaves when the sample ray meets it at `distance`, or None for an edge
    that holds nothing back; without it every edge holds at its distance."""
    length = math.hypot(b[0] - a[0], b[1] - a[1])
    count = max(math.ceil(length / spacing), 1)
    free = reach
    for i in range(count):
        f = (2 * i + 1) / (2 * count)
        p = (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f)
        q = (p[0] + normal[0] * reach, p[1] + normal[1] * reach)
        for index in grid.query(min(p[0], q[0]), min(p[1], q[1]), max(p[0], q[0]), max(p[1], q[1])):
            item = grid.items[index]
            hit = crossing_point(p, q, item[0], item[1])
            if hit is not None:
                d = math.hypot(hit[0] - p[0], hit[1] - p[1])
                if held is not None:
                    d = held(item, d)
                if d is not None:
                    free = min(free, d)
    return free


def twin_grid(ways, sections, rules):
    """The edges of every named one-way vehicle way, each with its way's
    index, name, direction and half its kerb-to-kerb width in metres: what
    the carriageway of a dual road's other half is, for `clamp_footways`."""
    grid = Grid(rules.joins["indexCellM"])
    for wi, way in enumerate(ways):
        section = sections[wi]
        if not (section["vehicle"] and way["oneway"] and way["name"]) or way["sep"]:
            continue
        half = (sum(l[2] for l in section["lanes"]) + sum(section["bands"][key] for key in ("pl", "pr", "cl", "cr", "shl", "shr"))) / (2 * CM_PER_M)
        for _, a, b in way_edges(way):
            length = math.hypot(b[0] - a[0], b[1] - a[1])
            if length > 0:
                sign = way["oneway"]
                grid.add(a[0], a[1], b[0], b[1], (a, b, {"way": wi, "name": way["name"], "dir": (sign * (b[0] - a[0]) / length, sign * (b[1] - a[1]) / length), "half": half}))
    return grid


def roundabout_centres(ways, rules):
    """{way index: the centre of its roundabout} for every way tagged as a
    roundabout: the mean vertex of the roundabout ways joined to it."""
    ring = [wi for wi, way in enumerate(ways) if way.get("junction") in rules.selection["roundabout"]["junction"]]
    parent = {wi: wi for wi in ring}

    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x
    at = {}
    points = {wi: [p for _, a, b in way_edges(ways[wi]) for p in (a, b)] for wi in ring}
    for wi in ring:
        for p in points[wi]:
            if p in at:
                parent[find(wi)] = find(at[p])
            else:
                at[p] = wi
    groups = collections.defaultdict(set)
    for wi in ring:
        groups[find(wi)].update(points[wi])
    out = {}
    for wi in ring:
        group = sorted(groups[find(wi)])
        if group:
            out[wi] = (math.fsum(p[0] for p in group) / len(group), math.fsum(p[1] for p in group) / len(group))
    return out


def clamp_footways(section, bands, a, b, grid, rules, stats, twins=None, own=None, centre=None):
    """`bands` with each footway of the edge a-b no wider than the ground
    between the kerb and the nearest building outline (never wider than the
    table's width). A footway the engine would not draw becomes none.

    With `twins` (`twin_grid`) and `own`, the way's (index, name, direction):
    a footway is also held back to the carriageway of the other half of a
    dual road, a one-way way of the same name running the other way. With
    `centre`, the centre of the way's roundabout: no footway on that side
    (the middle of a roundabout is not walked). All three are INFERRED."""
    length = math.hypot(b[0] - a[0], b[1] - a[1])
    if not (bands["sl"] or bands["sr"]) or length == 0:
        return bands
    ux, uz = (b[0] - a[0]) / length, (b[1] - a[1]) / length
    half_cm = (sum(l[2] for l in section["lanes"]) + sum(bands[key] for key in ("pl", "pr", "cl", "cr", "shl", "shr"))) / 2
    out = dict(bands)

    def other_half(item, d):
        other = item[2]
        if other["way"] == own[0] or other["name"] != own[1] or other["dir"][0] * own[2][0] + other["dir"][1] * own[2][1] > -rules.joins["twinMinOpposingCos"]:
            return None
        return max(d - other["half"], 0)
    # the travelled way's centre is off the centreline by half the difference of the bands (identity I4);
    # the kerbs are not: `w` is centred on the centreline.
    for key, normal in (("sl", (-uz, ux)), ("sr", (uz, -ux))):
        if not bands[key]:
            continue
        if centre is not None and normal[0] * (centre[0] - (a[0] + b[0]) / 2) + normal[1] * (centre[1] - (a[1] + b[1]) / 2) > 0:
            out[key] = 0
            stats["footway sides left out inside a roundabout"] += 1
            continue
        reach = (half_cm + bands[key]) / CM_PER_M
        free = free_reach(grid, a, b, normal, reach, rules.joins["footprintSampleSpacingM"])
        if twins is not None and own is not None and own[1]:
            # the other carriageway may lie further off than this side's own bands reach: look as far as its half width too.
            across = free_reach(twins, a, b, normal, reach + max((item[2]["half"] for item in twins.items), default=0), rules.joins["footprintSampleSpacingM"], other_half)
            if across < min(free, reach):
                free = across
                stats["footway sides held back to the other carriageway of a dual road"] += 1
        if free < reach:
            room = max(math.floor(free * CM_PER_M - half_cm), 0)
            if room < rules.min_sidewalk * CM_PER_M:
                room = 0
                stats["footway sides with no room before a building"] += 1
            else:
                stats["footway sides held back to a building"] += 1
            out[key] = room
            if free * CM_PER_M < half_cm:
                stats["segment sides whose carriageway meets a building outline"] += 1
    return out


# --------------------------------------------------------------------------
# the contract
# --------------------------------------------------------------------------

def segment_key(prefix, way_id, edge, interval=None):
    key = f"{prefix}{way_id}:{edge}"
    return key if interval is None else f"{key}[{interval[0]},{interval[1]}]"


def signalised_junctions(signals, segments, rules, city_id, stats):
    """One record per junction vertex a surveyed signal belongs to. The plan
    marks a node signalised where such a record lies on its segment ends, so
    a signal mapped on an approach is MOVED to the nearest vertex where three
    or more paved segment ends meet (INFERRED); one with no such vertex
    within the simulation's own junction distance is left out.

    A record says what its position is: `tier` is `survey` where a signal
    node of the city file lies on the vertex itself and `inferred` where
    every signal it stands for was moved there, and `moved` counts those.
    The engine's loader reads neither field."""
    degree = collections.Counter()
    for seg in segments:
        if rules.paved(seg["hw"], seg["sep"]):
            p = seg["p"]
            degree[(p[0], p[1])] += 1
            degree[(p[2], p[3])] += 1
    reach = rules.mirrors["signalJunctionMaxM"]
    cells = collections.defaultdict(list)
    for point, n in degree.items():
        if n > 2:
            cells[(math.floor(point[0] / reach), math.floor(point[1] / reach))].append(point)
    chosen = {}
    for x, z in signals:
        best = None
        gx, gz = math.floor(x / reach), math.floor(z / reach)
        for i in (-1, 0, 1):
            for j in (-1, 0, 1):
                for point in cells.get((gx + i, gz + j), ()):
                    d = math.hypot(point[0] - x, point[1] - z)
                    if d <= reach and (best is None or (d, point) < best):
                        best = (d, point)
        if best is None:
            stats["signals with no junction of paved segments in reach (left out)"] += 1
            continue
        stats["signals on their junction vertex (survey)" if best[0] == 0 else "signals moved onto a junction vertex (inferred)"] += 1
        chosen.setdefault(best[1], []).append(best[0])
    out = []
    for i, point in enumerate(sorted(chosen)):
        key = f"q:{round(point[0] * DM_PER_M)}:{round(point[1] * DM_PER_M)}"
        moved_here = sum(1 for d in chosen[point] if d > 0)
        out.append({"id": f"{city_id}-int-{i}", "k": key, "x": point[0], "z": point[1], "sig": f"{city_id}-sig-{i}",
                    "tier": "survey" if moved_here < len(chosen[point]) else "inferred", "moved": moved_here})
    moved = sorted(d for ds in chosen.values() for d in ds if d > 0)
    return out, moved


def build(source, rules, table, clamp=True, flush=()):
    """(contract, report) for an adapter's `source` (see `source_of_*`).

    `flush`, the classes the contract declares drawn flush, is written as
    its top-level `flushHighways` (left out when empty). A segment of a
    flush class must carry its way's own width tag: the builder refuses one
    whose width is not the survey's.

    Segments are written in key order. Their ids number the vehicle
    segments first, in key order, then the others, in key order, so
    drawing a class that carries no traffic leaves every vehicle segment's
    id as it was."""
    city_id, ways = source["city"], source["ways"]
    prefix = rules.contract["streetIdPrefix"]
    stats = collections.Counter()
    sections = [cross_section(way, rules, table) for way in ways]
    marks = split_marks(ways, sections, rules, stats)
    grid = building_grid(source["buildings"], rules) if clamp else None
    twins = twin_grid(ways, sections, rules) if clamp else None
    centres = roundabout_centres(ways, rules) if clamp else {}
    tiers = collections.defaultdict(lambda: collections.defaultdict(lambda: [0, 0]))
    by_class = collections.defaultdict(lambda: [0, 0, 0])
    not_written = collections.defaultdict(lambda: [0, 0, 0])
    segments = []
    for wi, way in enumerate(ways):
        section = sections[wi]
        for note, n in section["notes"].items():
            stats[note] += n
        name = way["name"] or source["unnamed"].format(way=way["way"])
        row = by_class[section["hw"]]
        row[0] += 1
        other = not_written[(section["hw"], section["lanesTagNotWritten"], len(section["lanes"]))] if section["lanesTagNotWritten"] else None
        if other is not None:
            other[0] += 1
        for ei, a, b in way_edges(way):
            if a == b:
                stats["edges of no length (not written)"] += 1
                continue
            cuts = marks.get((wi, ei), [])
            points = [a] + [point for _, point in cuts] + [b]
            length = math.hypot(b[0] - a[0], b[1] - a[1])
            stops = [0] + [round(s * DM_PER_M) for s, _ in cuts] + [round(length * DM_PER_M)]
            for i in range(len(points) - 1):
                p, q = points[i], points[i + 1]
                bands = section["bands"]
                if grid is not None and section["vehicle"]:
                    sign = way["oneway"]
                    own = (wi, way["name"], (sign * (b[0] - a[0]) / length, sign * (b[1] - a[1]) / length)) if sign and way["name"] and not way["sep"] else None
                    bands = clamp_footways(section, bands, p, q, grid, rules, stats, twins, own, centres.get(wi))
                seg = segment_record(section, bands)
                seg.update(k=segment_key(prefix, way["way"], ei, (stops[i], stops[i + 1]) if cuts else None), n=name, sid=prefix + way["way"],
                           p=[p[0], p[1], q[0], q[1]])
                metres = math.hypot(q[0] - p[0], q[1] - p[1])
                row[1] += 1
                row[2] += metres
                if other is not None:
                    other[1] += 1
                    other[2] += metres
                if section["hw"] in flush and section["tiers"].get("width") != "survey":
                    raise common.BuildError(f"way {way['way']}: a segment of the flush class {section['hw']} with no width tag of its own (selection rule no-width)")
                held = bands is not section["bands"] and (bands["sl"], bands["sr"]) != (section["bands"]["sl"], section["bands"]["sr"])
                for field, tier in section["tiers"].items():
                    cell = tiers[field]["inferred" if held and field == "sidewalkWidth" else tier]
                    cell[0] += 1
                    cell[1] += metres
                segments.append(seg)
            if cuts:
                stats["edges cut"] += 1
    segments.sort(key=lambda seg: seg["k"])
    failures = collections.Counter()
    numbered = [seg for seg in segments if seg["hw"] in rules.vehicle_classes] + [seg for seg in segments if seg["hw"] not in rules.vehicle_classes]
    for i, seg in enumerate(numbered):
        seg["id"] = f"{city_id}-seg-{i}"
    for seg in segments:
        if tuple(sorted(seg)) != SEGMENT_KEYS:
            raise common.BuildError(f"segment {seg['k']}: keys {sorted(seg)} are not the contract's {len(SEGMENT_KEYS)}")
        for number in identity_failures(seg):
            failures[number] += 1
    keys = [seg["k"] for seg in segments]
    if len(set(keys)) != len(keys):
        raise common.BuildError("two segments share a key")
    if failures:
        raise common.BuildError("cross-section identities broken: " + ", ".join(f"{IDENTITIES[n - 1]} ({c} segments)" for n, c in sorted(failures.items())))
    intersections, moved = signalised_junctions(source["signals"], segments, rules, city_id, stats)
    contract = {
        "version": rules.contract["version"],
        "note": f"Drawn-street contract of {city_id}, built from its city file by eo_citydata/streets.py under {rules.doc['version']}. "
                "Kerb-to-kerb widths are estimates (lanes times the standards table's lane width plus tagged bands), not surveys.",
        "segments": segments,
        "intersections": intersections,
        "crossings": [{"p": c["points"], "c": c["crossing"]} for c in source["crossings"]],
        "crossingNodes": source["crossingNodes"],
        "continental": [],
    }
    if flush:
        contract["flushHighways"] = sorted(flush)
    report = {
        "city": city_id,
        "rules": rules.doc["version"],
        "widths": "ESTIMATES: every kerb-to-kerb width is lanes times a table lane width plus tagged bands; no carriageway was measured",
        "counts": {"ways": len(ways), "segments": len(segments), "intersections": len(intersections), "crossings": len(contract["crossings"]),
                   "crossingNodes": len(contract["crossingNodes"]), "signalsInCityFile": len(source["signals"])},
        "byClass": {hw: {"ways": row[0], "segments": row[1], "km": round(row[2] / MM_PER_M, rules.contract["metresDecimals"])} for hw, row in sorted(by_class.items())},
        "classesPavedByTheEngineThatCarryNoTraffic": sorted({s["hw"] for s in sections if not s["vehicle"] and s["hw"] not in rules.unpaved_classes}),
        "tiers": {field: {tier: {"segments": cells[tier][0], "km": round(cells[tier][1] / MM_PER_M, rules.contract["metresDecimals"])} for tier in TIERS if tier in cells}
                  for field, cells in sorted(tiers.items())},
        "lanesTagNotWritten": {
            "note": "Segments of a way that carries a `lanes` tag the builder did not write: the simulation's lane rule (mirrors.untaggedLanesOf) gives a two-way way "
                    "at least one lane each way. Their lane count is counted as inferred in `tiers.lanes`, never as survey.",
            "ways": sum(row[0] for row in not_written.values()), "segments": sum(row[1] for row in not_written.values()),
            "km": round(math.fsum(row[2] for row in not_written.values()) / MM_PER_M, rules.contract["metresDecimals"]),
            "byClass": [{"class": hw, "lanesTag": tag, "lanesWritten": written, "ways": row[0], "segments": row[1], "km": round(row[2] / MM_PER_M, rules.contract["metresDecimals"])}
                        for (hw, tag, written), row in sorted(not_written.items())]},
        "topology": dict(sorted(stats.items())),
        "signalMoveMetres": {"n": len(moved), "median": moved[len(moved) // 2] if moved else None, "max": moved[-1] if moved else None},
        "identities": {"checkedSegments": len(segments), "failures": 0, "list": list(IDENTITIES)},
        "tableValuesRead": [{"id": entry_id, "key": key, "metricValue": value} for (entry_id, key), value in sorted(table.used.items())],
        "footprintClamp": bool(clamp),
        "flushHighways": sorted(flush),
        "adapter": source["adapter"],
    }
    return contract, report


# --------------------------------------------------------------------------
# measures: what the written carriageways run into (report only)
# --------------------------------------------------------------------------

OVERLAP_KINDS = ("noSharedVertex", "beyondSharedVertex", "atSharedVertex")
SIDE_NAMES = ("l", "r")


def measures(contract, buildings, rules, corridor=None, origins=None):
    """What the estimated kerb-to-kerb bands of the written segments run
    into, read back from the contract itself. It changes nothing: the
    figures go to the report and the NOTICE.

    Every segment is sampled along its centreline (`joins.measure`), every
    side of it, whether or not it has a footway:

      buildings      the kerb line (centreline plus or minus half of `w`)
                     inside a building outline; the carriageway inside by
                     `deepInsideM` or more; the centreline itself inside
      carriageways   another way's segment running nearly parallel whose
                     kerb-to-kerb band overlaps this one's by more than
                     `overlapMinM`, by whether the two ways share a vertex
                     and how far off it is. Each length is counted from
                     both ways.

    Lengths are metres of centreline. `corridor` (min x, min z, max x, max z)
    gives the same figures for the samples inside a box; `origins`
    ({way id: `lanes_origin`}) splits the building figures by where the lane
    count, and so the width, comes from."""
    m, places, prefix = rules.joins["measure"], rules.contract["metresDecimals"], rules.contract["streetIdPrefix"]
    spacing, deep, least, min_cos, reach = m["sampleSpacingM"], m["deepInsideM"], m["overlapMinM"], m["parallelMinCos"], m["junctionReachM"]
    inside = inside_rings(buildings, rules)
    grid = Grid(rules.joins["indexCellM"])
    geo, vertices = [], collections.defaultdict(set)
    for seg in contract["segments"]:
        a, b = (seg["p"][0], seg["p"][1]), (seg["p"][2], seg["p"][3])
        length = math.hypot(b[0] - a[0], b[1] - a[1])
        way = seg["sid"][len(prefix):]
        vertices[way].update((a, b))
        grid.add(a[0], a[1], b[0], b[1], len(geo))
        geo.append((way, a, b, length, ((b[0] - a[0]) / length, (b[1] - a[1]) / length), seg["w"] / 2, seg))
    widest = max((half for _, _, _, _, _, half, _ in geo), default=0)
    scopes = ("all", "corridor") if corridor is not None else ("all",)

    def building_tally():
        return {"sides": 0, "segments": 0, "kerb": 0, "deep": 0, "centre": 0, "drawn": 0}
    against = {scope: building_tally() for scope in scopes}
    by_class = collections.defaultdict(building_tally)
    by_origin = collections.defaultdict(building_tally)
    by_way = collections.defaultdict(lambda: [0, 0, ""])
    over = {scope: {kind: 0 for kind in OVERLAP_KINDS} for scope in scopes}
    over_class = collections.defaultdict(lambda: {kind: 0 for kind in OVERLAP_KINDS})
    pairs = collections.defaultdict(lambda: {scope: 0 for scope in scopes})
    shared = {}

    def shared_vertices(x, y):
        key = (x, y) if x < y else (y, x)
        if key not in shared:
            shared[key] = sorted(vertices[x] & vertices[y])
        return shared[key]

    for index, (way, a, b, length, unit, half, seg) in enumerate(geo):
        count = max(math.ceil(length / spacing), 1)
        step = length / count
        normal = (-unit[1], unit[0])
        origin = (origins or {}).get(way)
        hit_sides = {scope: set() for scope in scopes}
        by_way[way][2] = seg["n"]
        for i in range(count):
            f = (2 * i + 1) / (2 * count)
            p = (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f)
            here = [scope for scope in scopes if scope == "all" or (corridor[0] <= p[0] <= corridor[2] and corridor[1] <= p[1] <= corridor[3])]
            # buildings: each side's kerb point, the point `deep` inside it, and the centreline.
            kerb = [side for side, sign in zip(SIDE_NAMES, (1, -1)) if inside((p[0] + sign * normal[0] * half, p[1] + sign * normal[1] * half))]
            deeper = half > deep and any(inside((p[0] + sign * normal[0] * (half - deep), p[1] + sign * normal[1] * (half - deep))) for sign in (1, -1))
            centre = inside(p)
            tallies = [against[scope] for scope in here] + [by_class[seg["hw"]]] + ([by_origin[origin]] if origin else [])
            for tally in tallies:
                tally["drawn"] += step
                tally["kerb"] += step if kerb else 0
                tally["deep"] += step if deeper or centre else 0
                tally["centre"] += step if centre else 0
            for scope in here:
                hit_sides[scope].update(kerb)
            by_way[way][0] += step
            by_way[way][1] += step if kerb else 0
            # carriageways: the worst kind of overlap at this sample, and each pair's length.
            found = {}
            around = half + widest
            for j in grid.query(p[0] - around, p[1] - around, p[0] + around, p[1] + around):
                other_way, c, d, other_length, other_unit, other_half, _ = geo[j]
                if other_way == way or abs(unit[0] * other_unit[0] + unit[1] * other_unit[1]) < min_cos:
                    continue
                s = (p[0] - c[0]) * other_unit[0] + (p[1] - c[1]) * other_unit[1]
                if not 0 <= s <= other_length:
                    continue
                apart = abs((p[0] - c[0]) * other_unit[1] - (p[1] - c[1]) * other_unit[0])
                if half + other_half - apart <= least:
                    continue
                common_vertices = shared_vertices(way, other_way)
                if not common_vertices:
                    kind = 0
                else:
                    kind = 1 if min(math.hypot(v[0] - p[0], v[1] - p[1]) for v in common_vertices) > reach else 2
                found[other_way] = min(found.get(other_way, kind), kind)
            if found:
                worst = OVERLAP_KINDS[min(found.values())]
                for scope in here:
                    over[scope][worst] += step
                over_class[seg["hw"]][worst] += step
                for other_way, kind in found.items():
                    cell = pairs[(min(way, other_way, key=int), max(way, other_way, key=int), OVERLAP_KINDS[kind])]
                    for scope in here:
                        cell[scope] += step
        for scope in scopes:
            if hit_sides[scope]:
                against[scope]["sides"] += len(hit_sides[scope])
                against[scope]["segments"] += 1

    def km(metres_):
        return round(metres_ / MM_PER_M, places)

    def building_row(tally, counts=True):
        row = {"drawnKm": km(tally["drawn"]), "kerbLineInsideKm": km(tally["kerb"]), "insideByDeepOrMoreKm": km(tally["deep"]), "centrelineInsideKm": km(tally["centre"])}
        if counts:
            row = dict(row, segmentSides=tally["sides"], segments=tally["segments"])
        return row
    names = {way: row[2] for way, row in by_way.items()}
    worst_ways = sorted(((way, row) for way, row in by_way.items() if row[1] > 0), key=lambda item: (-item[1][1], int(item[0])))
    pair_rows = [dict({"ways": [x, y], "names": [names[x], names[y]], "kind": kind}, **{f"{scope}Metres": round(cell[scope], 1) for scope in scopes})
                 for (x, y, kind), cell in pairs.items()]
    pair_rows.sort(key=lambda r: (-r["allMetres"], [int(w) for w in r["ways"]], r["kind"]))
    return {
        "note": "Measured on the written segments; nothing is narrowed or moved for any of it. Lengths are centreline lengths. A carriageway overlap is counted from both ways.",
        "tolerances": {key: value for key, value in m.items() if key != "note"},
        "againstBuildings": dict({scope: building_row(against[scope]) for scope in scopes},
                                 byClass={hw: building_row(t, False) for hw, t in sorted(by_class.items())},
                                 byLanesOrigin={o: building_row(t, False) for o, t in sorted(by_origin.items())},
                                 ways=[{"way": way, "name": row[2], "drawnMetres": round(row[0], 1), "kerbLineInsideMetres": round(row[1], 1)} for way, row in worst_ways]),
        "againstCarriageways": dict({scope: {kind: km(over[scope][kind]) for kind in OVERLAP_KINDS} for scope in scopes},
                                    byClass={hw: {kind: km(t[kind]) for kind in OVERLAP_KINDS} for hw, t in sorted(over_class.items())},
                                    pairs=pair_rows),
    }


def footways_off_the_table(contract, rules, table):
    """The footway widths written that are no entry of the table: how many
    segment sides, how many distinct widths, the narrowest and the widest.
    Each is a footway held back by `clamp_footways` (INFERRED)."""
    entries = {ceil_cm(rules, table.value(ref)) for ref in rules.ids["sidewalkByStreetType"].values()}
    found = [round(seg[key] * CM_PER_M) for seg in contract["segments"] for key in ("sl", "sr") if seg[key] and round(seg[key] * CM_PER_M) not in entries]
    return {"segmentSides": len(found), "distinctWidths": len(set(found)), "narrowestM": metres(min(found), CM_PER_M) if found else None,
            "widestM": metres(max(found), CM_PER_M) if found else None, "tableWidthsM": [metres(cm, CM_PER_M) for cm in sorted(entries)]}


# --------------------------------------------------------------------------
# selection: which ways of a city file are streets of its tracked contract
# --------------------------------------------------------------------------

def way_length(way):
    return math.fsum(math.hypot(b[0] - a[0], b[1] - a[1]) for _, a, b in way_edges(way))


def length_in(way, box):
    """The length of the way's edges whose midpoint is inside `box`
    (min x, min z, max x, max z)."""
    return math.fsum(math.hypot(b[0] - a[0], b[1] - a[1]) for _, a, b in way_edges(way)
                     if box[0] <= (a[0] + b[0]) / 2 <= box[2] and box[1] <= (a[1] + b[1]) / 2 <= box[3])


def tag_rule(rule, tags):
    """Whether a way's tags meet a rule of the selection: any `tagIs` key
    with one of its values, or any `tagPresentExcept` key with a value that
    is not one of its exceptions."""
    return (any(tags.get(key) in values for key, values in rule.get("tagIs", {}).items())
            or any(key in tags and tags[key] not in values for key, values in rule.get("tagPresentExcept", {}).items()))


def inside_rings(rings, rules):
    """A point-in-outline test over the building outlines: `inside(p)`."""
    cell = rules.joins["indexCellM"]
    cells = collections.defaultdict(list)
    for ring in rings:
        points = [(ring[i], ring[i + 1]) for i in range(0, len(ring) - 1, 2)]
        xs, zs = [p[0] for p in points], [p[1] for p in points]
        box = (min(xs), min(zs), max(xs), max(zs))
        for gx in range(math.floor(box[0] / cell), math.floor(box[2] / cell) + 1):
            for gz in range(math.floor(box[1] / cell), math.floor(box[3] / cell) + 1):
                cells[(gx, gz)].append((box, points))

    def inside(p):
        for box, points in cells.get((math.floor(p[0] / cell), math.floor(p[1] / cell)), ()):
            if not (box[0] <= p[0] <= box[2] and box[1] <= p[1] <= box[3]):
                continue
            odd = False
            for i, a in enumerate(points):
                b = points[i - 1]
                if (a[1] > p[1]) != (b[1] > p[1]) and p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]):
                    odd = not odd
            if odd:
                return True
        return False
    return inside


def share_inside(way, inside, spacing):
    """The share of the way's samples (edge midpoints, no further apart than
    `spacing`) that lie inside a building outline."""
    total = hits = 0
    for _, a, b in way_edges(way):
        count = max(math.ceil(math.hypot(b[0] - a[0], b[1] - a[1]) / spacing), 1)
        for i in range(count):
            f = (2 * i + 1) / (2 * count)
            total += 1
            hits += inside((a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f))
    return hits / total if total else 0


def way_points(way):
    return {p for _, a, b in way_edges(way) for p in (a, b)}


def select(source, rules, corridor=None, reasons=None):
    """(the source with only the ways that get a drawn street, the selection
    report). Rules and their order are `selection` of the rules file; the
    first rule that takes a way leaves it undrawn. A drawn way is written at
    grade: a layer tag with neither bridge nor tunnel moves nothing off the
    ground, and each such way is listed.

    Each rule reports the ways and length it took, by class, and how much of
    that is an at-grade vehicle way (a vehicle class with neither bridge nor
    tunnel): the engine draws such a way as a plain ribbon for a city with
    no street contract and draws no ribbon once it has one, so that length
    is road the city shows without streets and loses with them. `corridor`
    (min x, min z, max x, max z) reports the same length inside a box.

    A way of `drawnNonVehicleClasses` (a pedestrian street) passes the
    class rule and meets the same rules as a vehicle way, then two of its
    own: `no-width` (no width tag) and `crossing-off-node`. The rules that
    read the drawn network (`structure-only`, `driveway-stub`) read the
    vehicle ways alone, so every vehicle way is drawn or left out exactly
    as it is without pedestrian streets.

    `reasons`, a dict the caller hands in, is filled with the rule that
    took each undrawn way, by way id; it changes nothing that is returned."""
    sel, ways = rules.selection, source["ways"]
    reason = {}
    classes = [rules.fold(way["highway"]) for way in ways]
    lengths = [way_length(way) for way in ways]
    inside = inside_rings(source["buildings"], rules)
    spacing = rules.joins["footprintSampleSpacingM"]
    for wi, way in enumerate(ways):
        if classes[wi] not in rules.vehicle_classes and classes[wi] not in rules.drawn_non_vehicle:
            reason[wi] = "class"
        elif any(way[flag] for flag in sel["structureFlags"]):
            reason[wi] = "structure"
        elif tag_rule(sel["enclosed"], way["tags"]):
            reason[wi] = "enclosed"
        elif tag_rule(sel["buildingPassage"], way["tags"]) or share_inside(way, inside, spacing) >= rules.joins["insideBuildingsShare"]:
            reason[wi] = "inside-buildings"
        elif lengths[wi] <= rules.node_snap:
            reason[wi] = "sliver"
        elif classes[wi] in rules.drawn_non_vehicle and not way.get("width"):
            reason[wi] = "no-width"
    # groups of the vehicle ways still standing, joined where they share a vertex.
    standing = [wi for wi in range(len(ways)) if wi not in reason and classes[wi] in rules.vehicle_classes]
    points = {wi: way_points(ways[wi]) for wi in standing}
    parent = {wi: wi for wi in standing}

    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x
    at = {}
    for wi in standing:
        for p in sorted(points[wi]):
            if p in at:
                parent[find(wi)] = find(at[p])
            else:
                at[p] = wi
    groups = collections.defaultdict(list)
    for wi in standing:
        groups[find(wi)].append(wi)
    structure_points = set()
    for wi, why in reason.items():
        if why == "structure" and classes[wi] in rules.vehicle_classes:
            structure_points |= way_points(ways[wi])
    for members in groups.values():
        if all(classes[wi] in rules.controlled_access for wi in members) and any(points[wi] & structure_points for wi in members):
            for wi in members:
                reason[wi] = "structure-only"
    # driveway stubs, read once against the ways still standing (taking one never makes another).
    standing = [wi for wi in standing if wi not in reason]
    shared = collections.Counter(p for wi in standing for p in points[wi])
    stub = sel["drivewayStub"]
    for wi in standing:
        if classes[wi] == stub["class"] and tag_rule(stub, ways[wi]["tags"]):
            edges = list(way_edges(ways[wi]))
            if edges and (shared[edges[0][1]] < 2 or shared[edges[-1][2]] < 2):
                reason[wi] = "driveway-stub"
    # a drawn non-vehicle way that crosses a drawn vehicle way, or ends on one, away from a node.
    snap = rules.node_snap
    carriageways = Grid(rules.joins["indexCellM"])
    for wi in standing:
        if wi not in reason:
            for _, c, d in way_edges(ways[wi]):
                if c != d:
                    carriageways.add(c[0], c[1], d[0], d[1], (c, d))

    def off_node(c, d, p):
        return math.hypot(p[0] - c[0], p[1] - c[1]) > snap and math.hypot(p[0] - d[0], p[1] - d[1]) > snap

    def crosses_off_node(way):
        edges = [(a, b) for _, a, b in way_edges(way) if a != b]
        ends = {edges[0][0], edges[-1][1]} if edges else set()
        for a, b in edges:
            for index in carriageways.query(min(a[0], b[0]) - snap, min(a[1], b[1]) - snap, max(a[0], b[0]) + snap, max(a[1], b[1]) + snap):
                c, d = carriageways.items[index]
                hit = crossing_point(a, b, c, d)
                if (hit is not None and off_node(c, d, hit)) or any(along(c, d, p)[1] <= snap and off_node(c, d, p) for p in (a, b) if p in ends):
                    return True
        return False
    # every at-grade way of a drawn non-vehicle class is tested, so the report can say what the rule would take before the others.
    crossing_any = [wi for wi, way in enumerate(ways) if classes[wi] in rules.drawn_non_vehicle and reason.get(wi) != "structure" and crosses_off_node(way)]
    for wi in crossing_any:
        if wi not in reason:
            reason[wi] = "crossing-off-node"
    if reasons is not None:
        reasons.update((ways[wi]["way"], why) for wi, why in reason.items())
    drawn, at_grade_layer = [], []
    for wi, way in enumerate(ways):
        if wi in reason:
            continue
        if way["sep"]:
            at_grade_layer.append({"way": way["way"], "name": way["name"], "class": classes[wi], "layer": way["layer"]})
        drawn.append(dict(way, sep=False))

    def ribbon(wi):
        return classes[wi] in rules.vehicle_classes and not (ways[wi]["bridge"] or ways[wi]["tunnel"])

    def tally(indices):
        indices = list(indices)
        by_class = collections.defaultdict(lambda: [0, 0])
        for wi in indices:
            by_class[classes[wi]][0] += 1
            by_class[classes[wi]][1] += lengths[wi]
        places = rules.contract["metresDecimals"]
        out = {"ways": len(indices), "km": round(math.fsum(lengths[wi] for wi in indices) / MM_PER_M, places),
               "byClass": {hw: {"ways": row[0], "km": round(row[1] / MM_PER_M, places)} for hw, row in sorted(by_class.items())},
               "atGradeVehicleWays": sum(1 for wi in indices if ribbon(wi)),
               "atGradeVehicleKm": round(math.fsum(lengths[wi] for wi in indices if ribbon(wi)) / MM_PER_M, places)}
        if corridor is not None:
            inside_box = {ways[wi]["way"]: length_in(ways[wi], corridor) for wi in indices if ribbon(wi)}
            inside_box = {way: m for way, m in inside_box.items() if m > 0}
            out["atGradeVehicleMetresInCorridor"] = round(math.fsum(inside_box.values()), 1)
            out["atGradeVehicleWaysInCorridor"] = sorted(inside_box, key=int)
        return out
    def row(wi):
        return {"way": ways[wi]["way"], "name": ways[wi]["name"], "metres": round(lengths[wi], rules.contract["metresDecimals"])}

    def non_vehicle_report():
        drawn_here = [wi for wi in range(len(ways)) if wi not in reason and classes[wi] in rules.drawn_non_vehicle]
        places = rules.contract["metresDecimals"]
        return {
            "classes": sorted(rules.drawn_non_vehicle), "flushClasses": list(rules.flush_classes),
            "ways": len(drawn_here), "km": round(math.fsum(lengths[wi] for wi in drawn_here) / MM_PER_M, places),
            "segments": sum(1 for wi in drawn_here for _, a, b in way_edges(ways[wi]) if a != b),
            "heldForWidth": [row(wi) for wi, why in sorted(reason.items()) if why == "no-width"],
            "heldOffNode": [row(wi) for wi, why in sorted(reason.items()) if why == "crossing-off-node"],
            "crossingOffNodeBeforeOtherRules": {"ways": len(crossing_any), "list": [dict(row(wi), heldBy=reason[wi]) for wi in crossing_any]},
        }
    report = {
        "note": sel["note"],
        "cityFile": tally(range(len(ways))),
        "drawn": tally(wi for wi in range(len(ways)) if wi not in reason),
        "undrawn": [dict(rule=name, what=sel["rules"][name], **tally(wi for wi, why in sorted(reason.items()) if why == name)) for name in sel["order"]],
        "drawnAtGradeWithALayerTag": at_grade_layer,
        "drawnNonVehicle": non_vehicle_report(),
    }
    if corridor is not None:
        report["corridor"] = {"minX": corridor[0], "minZ": corridor[1], "maxX": corridor[2], "maxZ": corridor[3]}
    return dict(source, ways=drawn), report


# --------------------------------------------------------------------------
# adapters: a city file's shape -> the builder's way records
# --------------------------------------------------------------------------

def oneway_of(value):
    """1 along the way, -1 against it, 0 both: `eo_data::sim_source`'s reading."""
    if value is True or value in (1, "yes", "true", "1"):
        return 1
    if value in (-1, "-1"):
        return -1
    return 0


def separated(road):
    return bool(road.get("bridge") or road.get("tunnel") or str(road.get("layer", "0")) not in ("0", ""))


def sidewalk_sides(rules, tag, left=None, right=None):
    """{"left", "right"}: True, False, or None where the way does not say,
    by OpenStreetMap's sides. A per-side key is read before the folded tag."""
    s = rules.survey
    if tag in s["sidewalkAbsent"]:
        sides = {"left": False, "right": False}
    elif tag in s["sidewalkPresent"]:
        sides = {"left": tag != "right", "right": tag != "left"}
    else:
        sides = {"left": None, "right": None}
    for side, value in (("left", left), ("right", right)):
        if value in s["sidePresent"]:
            sides[side] = True
        elif value in s["sideAbsent"]:
            sides[side] = False
    return sides


def tag_number(rules, raw):
    """A width tag in metres, or None."""
    parsed = number_and_unit(raw or "")
    return parsed[0] if parsed and parsed[1] in rules.survey["widthUnits"] and parsed[0] > 0 else None


def building_rings(city_file, stats):
    """(the building outlines at or above the ground, the ones below it)."""
    rings, below = [], []
    for b in city_file.get("detailBuildings", []):
        if len(b.get("points", [])) > 2 * 2:
            (below if str(b.get("layer", "0")).startswith("-") else rings).append(b["points"])
        if str(b.get("layer", "0")).startswith("-"):
            stats["building outlines below ground (not a building line)"] += 1
    return rings, below


def crossing_nodes(city_file):
    nodes = city_file["streetPoints"]["features"]["crossingNode"]
    return [[nodes["xz"][2 * i], nodes["xz"][2 * i + 1], nodes["attr"][i]] for i in range(nodes["n"])]


def source_of_osm_city_file(city_file, rules):
    """Adapter for a city file of scripts/world-data/build-city.py (Sydney's
    shape): tags under their OpenStreetMap keys, a cut way in several records."""
    design = city_file["meta"]["streetDesign"]
    way_tags, s = design["wayTags"]["byId"], rules.survey
    stats = collections.Counter()
    groups = collections.OrderedDict()
    for road in city_file["roads"]:
        groups.setdefault(str(road.get("way", road["id"])), []).append(road)
    ways = []
    for way_id, records in groups.items():
        if not (way_id.isascii() and way_id.isdigit()):
            raise common.BuildError(f'road record "{records[0]["id"]}": its way "{way_id}" is not an OpenStreetMap way id')
        records.sort(key=lambda r: (str(r["id"]) != way_id, str(r["id"])))
        first = records[0]
        if any(r["highway"] != first["highway"] for r in records):
            raise common.BuildError(f"way {way_id}: its records disagree on the class")
        tags = way_tags.get(str(first["id"]), {})
        oneway = oneway_of(first["oneway"])
        parking, parking_inferred, cycle = {}, {}, {}
        for side in ("left", "right"):
            value = tags.get(f"parking:{side}", tags.get("parking:both"))
            if value in s["parkingOnCarriageway"]:
                orientation = tags.get(f"parking:{side}:orientation", tags.get("parking:both:orientation"))
                parking_inferred[side] = orientation not in s["parkingOrientations"]
                parking[side] = s["parkingOrientationUnstated"] if parking_inferred[side] else orientation
            value = tags.get(f"cycleway:{side}", tags.get("cycleway:both"))
            if value is None and oneway == 0:
                value = tags.get("cycleway")
            if value in s["cycleLane"]:
                cycle[side] = "lane"
            elif value in s["cycleTrack"]:
                cycle[side] = "track"
        if oneway != 0 and (tags.get("cycleway") in s["cycleLane"] or tags.get("cycleway") in s["cycleTrack"]) and not cycle:
            stats["one-way ways whose cycleway tag names no side (no band)"] += 1
        ways.append({
            "way": way_id, "name": first.get("name", ""), "highway": first["highway"], "oneway": oneway, "lanes": first.get("lanes"),
            "maxspeed": first.get("maxspeed", ""), "sep": separated(first), "width": tag_number(rules, tags.get("width")),
            "sidewalk": sidewalk_sides(rules, first.get("sidewalk", ""), first.get("sidewalk:left", first.get("sidewalk:both")),
                                       first.get("sidewalk:right", first.get("sidewalk:both"))),
            "parking": parking, "parkingInferred": parking_inferred, "cycle": cycle, "polylines": [r["points"] for r in records],
            "bridge": bool(first.get("bridge")), "tunnel": bool(first.get("tunnel")), "layer": str(first.get("layer", "")),
            "junction": first.get("junction", ""), "tags": {key: tags[key] for key in rules.selection["wayTagKeys"] if key in tags},
        })
    ways.sort(key=lambda w: int(w["way"]))
    rings, below = building_rings(city_file, stats)
    return {"city": city_file["meta"]["city"]["id"], "ways": ways, "signals": city_file["signals"], "unnamed": "",
            "crossings": [{"points": c["points"], "crossing": c.get("crossing") or ""} for c in city_file["crossingWays"]],
            "crossingNodes": crossing_nodes(city_file), "buildings": rings, "buildingsBelowGround": below,
            "adapter": {"shape": "city-file-v2 (OpenStreetMap keys)", "notes": dict(sorted(stats.items())), "buildingOutlines": len(rings)}}


def source_of_sf_city_file(city_file, rules):
    """Adapter for San Francisco's city file, read as OpenStreetMap alone so
    the same rules can be scored against the frozen contract: the lanes tag
    only where the way carries one (`laneTags`; `roads[].lanes` is otherwise
    a class default of the old atlas), and one-way and kerb bands as
    OpenStreetMap had them before the city's street survey replaced them
    (`civicAttributes.original`). The survey itself (DataSF) is NOT read:
    Sydney has nothing like it."""
    design = city_file["meta"]["streetDesign"]
    lane_tags, composition, original = design["laneTags"]["byId"], design["composition"]["byId"], design["civicAttributes"]["original"]
    kinds = {width: kind for kind, width in design["composition"]["elementWidths"].items() if kind in rules.survey["parkingOrientations"]}
    stats = collections.Counter()
    ways = []
    for road in city_file["roads"]:
        way_id = str(road["id"])
        oneway, comp = oneway_of(road["oneway"]), composition.get(way_id)
        if way_id in original:
            before = original[way_id]
            # the record keeps "against the way" only on the road itself.
            oneway = oneway if (oneway == -1 and before["oneway"] is True) else oneway_of(before["oneway"])
            comp = before["composition"]
            stats["ways read as OpenStreetMap had them before the city survey"] += 1
        comp = comp or {}
        sidewalk = sidewalk_sides(rules, road.get("sidewalk", ""))
        for side, key in (("left", "sidewalkLeft"), ("right", "sidewalkRight")):
            if key in comp and sidewalk[side] is not False:
                sidewalk[side] = bool(comp[key]) if sidewalk[side] is None else (sidewalk[side] and bool(comp[key]))
        parking, cycle = {}, {}
        for side, name in (("left", "Left"), ("right", "Right")):
            kind = kinds.get(comp.get(f"parking{name}M"))
            if kind in rules.survey["parkingOrientations"]:
                parking[side] = kind
            if comp.get(f"cycle{name}M"):
                cycle[side] = "track" if comp.get("cycleKind") == "track" else "lane"
        ways.append({
            "way": way_id, "name": road.get("name", ""), "highway": road["highway"], "oneway": oneway, "lanes": lane_tags.get(way_id, {}).get("lanes"),
            "maxspeed": road.get("maxspeed", ""), "sep": separated(road), "width": None, "sidewalk": sidewalk,
            "parking": parking, "parkingInferred": {}, "cycle": cycle, "polylines": [road["points"]],
            "bridge": bool(road.get("bridge")), "tunnel": bool(road.get("tunnel")), "layer": str(road.get("layer", "")), "junction": "", "tags": {},
        })
    ways.sort(key=lambda w: int(w["way"]))
    rings, below = building_rings(city_file, stats)
    return {"city": "sf", "ways": ways, "signals": city_file["signals"], "unnamed": "SF Rd {way}",
            "crossings": [{"points": c["points"], "crossing": c.get("crossing") or ""} for c in city_file["crossingWays"]],
            "crossingNodes": crossing_nodes(city_file), "buildings": rings, "buildingsBelowGround": below,
            "adapter": {"shape": "San Francisco's city file, OpenStreetMap layers only", "notes": dict(sorted(stats.items())), "buildingOutlines": len(rings)}}


def contract_bytes(contract):
    """(the gzip file, the JSON inside it): canonical JSON, a gzip header with no name and no time."""
    raw = common.json_bytes(contract)
    return common.gzip_bytes(raw), raw
