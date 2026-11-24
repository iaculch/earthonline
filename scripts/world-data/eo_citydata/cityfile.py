"""The layers of `<id>-city.json.gz` that come from OpenStreetMap ways and
nodes: roads, separately mapped sidewalks and crossings, rail, signals and
street points, clipped to the city extent, in the schema the engine reads
for San Francisco (native/eo-data/src/lib.rs `RawCity` / `RawRoad`,
sim_source.rs `RawSimRoad`).

OpenStreetMap tags are copied through as data. Nothing here is a street
dimension: no width, no lane default, no speed default. Where a way has no
`lanes` tag the record has no `lanes` key.
"""
from .common import E7, num

# The classes eo_data::standards::is_vehicle_way draws as carriageways.
VEHICLE_CLASSES = (
    "motorway", "trunk", "primary", "secondary", "tertiary", "unclassified", "residential", "service", "living_street",
    "motorway_link", "trunk_link", "primary_link", "secondary_link", "tertiary_link", "residential_link",
)
# Ways people walk or cycle, as San Francisco's file has them...
PATH_CLASSES = ("footway", "path", "cycleway", "pedestrian")
# ...and the classes San Francisco's file never had. The loaders keep any
# `highway` string and draw only the vehicle classes.
EXTRA_CLASSES = ("steps", "corridor", "track", "bridleway", "busway")
ROAD_CLASSES = VEHICLE_CLASSES + PATH_CLASSES + EXTRA_CLASSES

RAIL_CLASSES = ("rail", "light_rail", "tram", "subway", "funicular", "monorail", "narrow_gauge")

# Way tags the road record itself does not carry, copied verbatim under their
# OpenStreetMap keys into meta.streetDesign.wayTags.byId.
WAY_TAG_KEYS = (
    "access", "motor_vehicle", "vehicle", "bicycle", "foot", "bus", "psv", "taxi", "hgv",
    "service", "footway", "cycleway", "cycleway:left", "cycleway:right", "cycleway:both", "oneway:bicycle",
    "crossing", "crossing:markings", "crossing:island", "crossing:signals", "tactile_paving", "kerb",
    "covered", "indoor", "level", "incline", "step_count", "handrail", "ramp", "conveying",
    "traffic_calming", "tracktype", "busway", "busway:left", "busway:right", "lanes:bus", "lanes:psv",
    "turn:lanes", "turn:lanes:forward", "turn:lanes:backward",
    "parking:left", "parking:right", "parking:both",
    "parking:left:orientation", "parking:right:orientation", "parking:both:orientation",
    "parking:lane:left", "parking:lane:right", "parking:lane:both",
    "bridge", "tunnel", "bridge:name", "tunnel:name", "ref", "toll", "lit", "width", "maxheight", "segregated",
)
LANE_TAG_KEYS = (("lanes", "lanes"), ("lanes:forward", "forward"), ("lanes:backward", "backward"), ("lanes:both_ways", "bothWays"))


def clip_runs(runs, box):
    """Clip runs of (lon_e7, lat_e7) points to `box` (1e-7 degree integers).
    Returns (pieces, cut): pieces of (lon, lat) in 1e-7 degree floats, a
    piece ending on the box's edge where the line leaves the box; `cut` says
    whether anything was trimmed off."""
    min_x, min_y, max_x, max_y = box
    pieces = []
    cut = False
    for run in runs:
        cur = []
        for i in range(len(run) - 1):
            (x0, y0), (x1, y1) = run[i], run[i + 1]
            dx, dy = x1 - x0, y1 - y0
            t0, t1 = 0.0, 1.0
            ok = True
            for p, q in ((-dx, x0 - min_x), (dx, max_x - x0), (-dy, y0 - min_y), (dy, max_y - y0)):
                if p == 0:
                    if q < 0:
                        ok = False
                        break
                else:
                    t = q / p
                    if p < 0:
                        if t > t1:
                            ok = False
                            break
                        t0 = max(t0, t)
                    else:
                        if t < t0:
                            ok = False
                            break
                        t1 = min(t1, t)
            if not ok:
                cut = True
                if len(cur) > 1:
                    pieces.append(cur)
                cur = []
                continue
            if t0 > 0.0 or t1 < 1.0:
                cut = True
            a = (x0 + t0 * dx, y0 + t0 * dy) if t0 > 0.0 else (float(x0), float(y0))
            b = (x0 + t1 * dx, y0 + t1 * dy) if t1 < 1.0 else (float(x1), float(y1))
            if not cur:
                cur = [a]
            cur.append(b)
            if t1 < 1.0:
                if len(cur) > 1:
                    pieces.append(cur)
                cur = []
        if len(cur) > 1:
            pieces.append(cur)
    return pieces, cut


def flat_points(frame, piece, places):
    """A piece as a flat [x, z, ...] list at `places` decimals, repeated
    points removed; None when fewer than two points are left."""
    out = []
    last = None
    for lon, lat in piece:
        x, z = frame.project_e7(lon, lat)
        p = (num(x, places), num(z, places))
        if p != last:
            out.extend(p)
            last = p
    return out if len(out) >= 4 else None


def piece_id(way_id, index):
    """One record per id: a way that clipping leaves in one piece keeps its
    OpenStreetMap way id (a number); further pieces of a way cut in several
    are `<way id>-p<n>` (n from 2)."""
    return way_id if index == 0 else f"{way_id}-p{index + 1}"


def oneway_of(tags):
    """The record's `oneway`: true (along the way), -1 (against it) or
    false. An untagged motorway or roundabout is one-way, as OpenStreetMap
    defines those."""
    v = tags.get("oneway")
    if v in ("yes", "true", "1"):
        return True
    if v in ("-1", "reverse"):
        return -1
    if v is None and (tags.get("highway") == "motorway" or tags.get("junction") == "roundabout"):
        return True
    return False


def sidewalk_of(tags):
    """The record's `sidewalk` and whether it was folded from the per-side
    keys. OpenStreetMap writes the same fact two ways: sidewalk=both|left|
    right|no|separate, or sidewalk:left / :right / :both = yes|no|separate.
    The engine reads only the first, so the second is folded into it."""
    v = tags.get("sidewalk")
    if v:
        return v, False
    both, left, right = tags.get("sidewalk:both"), tags.get("sidewalk:left"), tags.get("sidewalk:right")
    if both in ("yes", "no", "separate"):
        return ("both" if both == "yes" else both), True
    if left or right:
        ly, ry = left == "yes", right == "yes"
        if ly and ry:
            return "both", True
        if ly:
            return "left", True
        if ry:
            return "right", True
        if "separate" in (left, right):
            return "separate", True
        if left == "no" or right == "no":
            return "no", True
    return "", False


def lanes_of(value):
    try:
        n = float(value)
    except (TypeError, ValueError):
        return None
    return int(n) if n >= 1 and n == int(n) else None


def layer_of(tags):
    try:
        return str(int(tags.get("layer", "0")))
    except ValueError:
        return "0"


def flag(tags, key):
    """bridge / tunnel as the boolean the engine reads: any value but `no`.
    tunnel=building_passage is a way through a building at street level, not
    a bored or cut tunnel, so it is not one (the raw value stays in
    meta.streetDesign.wayTags)."""
    v = tags.get(key)
    if v is None or v == "no":
        return False
    return not (key == "tunnel" and v == "building_passage")


def build_ways(city, region):
    """roads, sidewalkWays, crossingWays, railWays and the way-tag tables."""
    frame = city.frame
    window = city.box_e7(0.0)
    roads, sidewalks, crossings, rails = [], [], [], []
    way_tags, lane_tags = {}, {}
    stats = {
        "highwayNotShipped": {}, "areas": 0, "clippedWays": 0, "multiPieceWays": 0, "lanesUnparsed": 0, "onewayOther": {},
        "sidewalkFolded": 0, "buildingPassage": 0, "railNotShipped": {},
    }
    for wid in sorted(region.ways):
        _refs, tags = region.ways[wid]
        hw = tags.get("highway")
        rw = tags.get("railway")
        if hw is None and rw is None:
            continue
        runs = region.way_runs(wid)
        if not runs:
            continue
        pieces, cut = clip_runs(runs, window)
        if not pieces:
            continue
        if hw is not None:
            if hw not in ROAD_CLASSES:
                stats["highwayNotShipped"][hw] = stats["highwayNotShipped"].get(hw, 0) + 1
            elif tags.get("area") == "yes":
                stats["areas"] += 1
            else:
                recs = []
                for piece in pieces:
                    pts = flat_points(frame, piece, 1)
                    if pts is not None:
                        recs.append((piece, pts))
                if len(recs) > 1:
                    stats["multiPieceWays"] += 1
                if recs and cut:
                    stats["clippedWays"] += 1
                sidewalk, folded = sidewalk_of(tags)
                ow = tags.get("oneway")
                if ow is not None and ow not in ("yes", "true", "1", "-1", "reverse", "no", "false", "0"):
                    stats["onewayOther"][ow] = stats["onewayOther"].get(ow, 0) + 1
                lanes = lanes_of(tags.get("lanes"))
                if "lanes" in tags and lanes is None:
                    stats["lanesUnparsed"] += 1
                if tags.get("tunnel") == "building_passage":
                    stats["buildingPassage"] += 1
                for k, (piece, pts) in enumerate(recs):
                    rid = piece_id(wid, k)
                    rec = {
                        "id": rid,
                        "name": tags.get("name", ""),
                        "highway": hw,
                        "oneway": oneway_of(tags),
                        "maxspeed": tags.get("maxspeed", ""),
                        "surface": tags.get("surface", ""),
                        "sidewalk": sidewalk,
                        "layer": layer_of(tags),
                        "bridge": flag(tags, "bridge"),
                        "tunnel": flag(tags, "tunnel"),
                        "points": pts,
                    }
                    if lanes is not None:
                        rec["lanes"] = lanes
                    if "junction" in tags:
                        rec["junction"] = tags["junction"]
                    for key in ("sidewalk:left", "sidewalk:right", "sidewalk:both"):
                        if key in tags:
                            rec[key] = tags[key]
                    if folded:
                        rec["sidewalkFolded"] = True
                    if k > 0:
                        rec["way"] = wid
                    roads.append(rec)
                    extra = {key: tags[key] for key in WAY_TAG_KEYS if key in tags}
                    if extra:
                        way_tags[str(rid)] = extra
                    lt = {}
                    for key, name in LANE_TAG_KEYS:
                        n = lanes_of(tags.get(key))
                        if n is not None:
                            lt[name] = n
                    if lt:
                        lane_tags[str(rid)] = lt
                    fine = flat_points(frame, piece, 2)
                    if hw == "footway" and tags.get("footway") == "sidewalk" and fine is not None:
                        s = {"id": rid, "points": fine}
                        if tags.get("name"):
                            s["name"] = tags["name"]
                        sidewalks.append(s)
                    if hw in ("footway", "cycleway", "path") and "crossing" in (tags.get("footway"), tags.get("cycleway"), tags.get("path")) and fine is not None:
                        c = {"id": rid, "points": fine}
                        if tags.get("crossing"):
                            c["crossing"] = tags["crossing"]
                        if tags.get("name"):
                            c["name"] = tags["name"]
                        crossings.append(c)
                if folded and recs:
                    stats["sidewalkFolded"] += 1
        if rw is not None:
            if rw not in RAIL_CLASSES:
                stats["railNotShipped"][rw] = stats["railNotShipped"].get(rw, 0) + 1
            elif tags.get("area") != "yes":
                k = 0
                for piece in pieces:
                    pts = flat_points(frame, piece, 1)
                    if pts is None:
                        continue
                    rec = {"id": piece_id(wid, k), "railway": rw, "points": pts}
                    for key in ("usage", "service"):
                        if key in tags:
                            rec[key] = tags[key]
                    # San Francisco's rail records carry no grade; Sydney's rail is half underground
                    if flag(tags, "tunnel"):
                        rec["tunnel"] = True
                    if flag(tags, "bridge"):
                        rec["bridge"] = True
                    if layer_of(tags) != "0":
                        rec["layer"] = layer_of(tags)
                    rails.append(rec)
                    k += 1
    return {"roads": roads, "sidewalkWays": sidewalks, "crossingWays": crossings, "railWays": rails, "wayTags": way_tags, "laneTags": lane_tags, "stats": stats}


# --------------------------------------------------------------------------
# nodes: signals and street points
# --------------------------------------------------------------------------

def _number(value):
    try:
        return float(str(value).split()[0])
    except (TypeError, ValueError, IndexError):
        return None


def _tree(t):
    d = _number(t.get("diameter_crown"))
    return "-" if d is None else "s" if d < 6 else "m" if d <= 12 else "l"


def _bus_stop(t):
    shelter, bench = t.get("shelter"), t.get("bench")
    if shelter == "yes":
        return "S" if bench == "yes" else "s"
    if bench == "yes":
        return "b"
    return "f" if shelter == "no" else "-"


def _kerb(t):
    tactile = t.get("tactile_paving") == "yes"
    k = t.get("kerb")
    if k == "lowered":
        return "L" if tactile else "l"
    if k == "flush":
        return "F" if tactile else "f"
    if k in ("raised", "rolled", "no", "yes"):
        return {"raised": "r", "rolled": "o", "no": "n", "yes": "y"}[k]
    return "T" if tactile else "-"


def _crossing(t):
    c = t.get("crossing")
    markings = t.get("crossing:markings")
    island = t.get("crossing:island") == "yes"
    if c == "traffic_signals" or t.get("crossing:signals") == "yes":
        return "I" if island else "S"
    if c in ("marked", "zebra", "uncontrolled") or (markings is not None and markings != "no"):
        return "J" if island else "m"
    if c == "unmarked" or markings == "no":
        return "u"
    return "-"


def _lamp(t):
    m = t.get("lamp_mount", "")
    if "bent" in m:
        return "b"
    if "wall" in m:
        return "w"
    return "p" if ("mast" in m or "pole" in m) else "-"


def _pole(t):
    if t.get("power") == "tower":
        return "t"
    return "x" if t.get("transformer") not in (None, "no") else "p"


def _capacity(t):
    c = _number(t.get("capacity"))
    return "-" if c is None else "s" if c <= 2 else "m" if c <= 8 else "l"


def _pick(key, table):
    return lambda t: table.get(t.get(key), "-")


def _none(_t):
    return "-"


# kind -> (test, attribute code, note, legend). The kinds, their order and
# their code letters are San Francisco's (`streetPoints.legend` there); the
# notes say what this builder reads.
STREET_POINTS = [
    ("tree", lambda t: t.get("natural") == "tree", _tree, "natural=tree; code from diameter_crown.",
     {"s": "crown < 6 m", "m": "crown 6-12 m", "l": "crown > 12 m", "-": "crown not surveyed"}),
    ("busStop", lambda t: t.get("highway") == "bus_stop" or (t.get("public_transport") == "platform" and t.get("bus") == "yes"), _bus_stop,
     "highway=bus_stop, or public_transport=platform with bus=yes; code from shelter and bench.",
     {"S": "shelter + bench", "s": "shelter", "b": "bench, no shelter", "f": "flag only (shelter=no)", "-": "not surveyed"}),
    ("hydrant", lambda t: t.get("emergency") == "fire_hydrant", _pick("fire_hydrant:type", {"pillar": "p", "underground": "u", "wall": "w"}),
     "emergency=fire_hydrant; code from fire_hydrant:type.",
     {"p": "pillar", "u": "underground", "w": "wall", "-": "type not surveyed"}),
    ("kerb", lambda t: t.get("barrier") == "kerb", _kerb, "barrier=kerb nodes; code from kerb and tactile_paving.",
     {"L": "lowered + tactile pad", "l": "lowered", "F": "flush + tactile pad", "f": "flush", "r": "raised", "o": "rolled", "n": "kerb=no",
      "y": "kerb=yes, height not stated", "T": "tactile pad, kerb height not stated", "-": "not surveyed"}),
    ("crossingNode", lambda t: t.get("highway") == "crossing", _crossing,
     "highway=crossing nodes; code from crossing, crossing:signals, crossing:markings and crossing:island.",
     {"S": "signalised", "I": "signalised + refuge island", "m": "marked, unsignalised", "J": "marked + refuge island", "u": "unmarked", "-": "not surveyed"}),
    ("streetLamp", lambda t: t.get("highway") == "street_lamp", _lamp, "highway=street_lamp; code from lamp_mount.",
     {"p": "pole", "w": "wall mounted", "b": "bent mast", "-": "mount not surveyed"}),
    ("utilityPole", lambda t: t.get("power") in ("pole", "tower"), _pole, "power=pole / power=tower; a pole with a transformer tag is x.",
     {"p": "timber/utility pole", "t": "lattice tower", "x": "pole with transformer"}),
    ("stopSign", lambda t: t.get("highway") == "stop", _pick("direction", {"both": "b", "forward": "d", "backward": "d"}),
     "highway=stop; code from direction.",
     {"b": "both directions", "d": "one direction", "-": "direction not surveyed"}),
    ("giveWay", lambda t: t.get("highway") == "give_way", _none, "highway=give_way.", {"-": "no attribute published"}),
    ("bench", lambda t: t.get("amenity") == "bench", _pick("backrest", {"yes": "b", "no": "f"}), "amenity=bench; code from backrest.",
     {"b": "with backrest", "f": "backless", "-": "not surveyed"}),
    ("bicycleParking", lambda t: t.get("amenity") == "bicycle_parking", _capacity, "amenity=bicycle_parking nodes; code from capacity.",
     {"s": "capacity <= 2", "m": "capacity 3-8", "l": "capacity > 8", "-": "capacity not surveyed"}),
    ("wasteBasket", lambda t: t.get("amenity") == "waste_basket", _none, "amenity=waste_basket.", {"-": "no attribute published"}),
    ("postBox", lambda t: t.get("amenity") == "post_box", _none, "amenity=post_box.", {"-": "no attribute published"}),
    ("bollard", lambda t: t.get("barrier") == "bollard", _pick("bollard", {"flexible": "f", "removable": "r", "rising": "x"}),
     "barrier=bollard nodes; code from bollard.",
     {"f": "flexible", "r": "removable", "x": "rising", "-": "fixed / not surveyed"}),
    ("streetCabinet", lambda t: t.get("man_made") == "street_cabinet", _pick("street_cabinet", {"telecom": "t", "power": "e", "traffic_control": "c"}),
     "man_made=street_cabinet; code from street_cabinet.",
     {"t": "telecom", "e": "power", "c": "traffic control", "-": "not surveyed"}),
    ("trafficCalming", lambda t: "traffic_calming" in t,
     _pick("traffic_calming", {"hump": "h", "table": "t", "bump": "b", "cushion": "c", "choker": "k", "island": "i"}),
     "traffic_calming=* nodes.",
     {"h": "hump", "t": "table", "b": "bump", "c": "cushion", "k": "choker", "i": "island", "-": "other"}),
    ("drinkingFountain", lambda t: t.get("amenity") == "drinking_water" or t.get("man_made") == "drinking_fountain", _none,
     "amenity=drinking_water / man_made=drinking_fountain.", {"-": "no attribute published"}),
    ("fireAlarmBox", lambda t: t.get("emergency") == "fire_alarm_box", _none, "emergency=fire_alarm_box.", {"-": "no attribute published"}),
    ("parkingMeter", lambda t: t.get("amenity") == "parking_meter" or (t.get("amenity") == "vending_machine" and t.get("vending") == "parking_tickets"), _none,
     "amenity=vending_machine with vending=parking_tickets, or amenity=parking_meter.", {"-": "no attribute published"}),
    ("flagpole", lambda t: t.get("man_made") == "flagpole", _none, "man_made=flagpole.", {"-": "no attribute published"}),
    ("planter", lambda t: t.get("man_made") == "planter", _none, "man_made=planter.", {"-": "no attribute published"}),
]


def build_points(city, region):
    """signals and streetPoints from tagged nodes inside the extent."""
    frame = city.frame
    min_x, min_y, max_x, max_y = city.box_e7(0.0)
    features = {kind: {"n": 0, "xz": [], "attr": []} for kind, *_ in STREET_POINTS}
    signals = []
    for nid in sorted(region.node_tags):
        lon, lat = region.nodes[nid]
        if not (min_x <= lon <= max_x and min_y <= lat <= max_y):
            continue
        tags = region.node_tags[nid]
        x, z = frame.project_e7(lon, lat)
        p = [num(x), num(z)]
        if tags.get("highway") == "traffic_signals":
            signals.append(p)
        for kind, test, code, _note, _legend in STREET_POINTS:
            if test(tags):
                f = features[kind]
                f["n"] += 1
                f["xz"].extend(p)
                f["attr"].append(code(tags))
    for f in features.values():
        f["attr"] = "".join(f["attr"])
    min_lat, max_lat, min_lon, max_lon = city.extent
    street_points = {
        "version": 1,
        "source": "osm-street-points-v1",
        "note": "Mapped positions of street furniture in the map local frame, from OpenStreetMap nodes inside the extent (features mapped only as ways or areas are not here). `xz` is a flat [x,z,...] array at 0.1 m; `attr` is one character per feature, decoded by `legend`. A `-` means the source did not say, which is NOT the same as none.",
        "bbox": {"minLat": min_lat, "maxLat": max_lat, "minLon": min_lon, "maxLon": max_lon},
        "counts": {kind: features[kind]["n"] for kind, *_ in STREET_POINTS},
        "legend": {kind: {"note": note, "codes": legend} for kind, _test, _code, note, legend in STREET_POINTS},
        "features": features,
    }
    return signals, street_points


def e7_box_as_degrees(box):
    return {"minLon": box[0] / E7, "minLat": box[1] / E7, "maxLon": box[2] / E7, "maxLat": box[3] / E7}
