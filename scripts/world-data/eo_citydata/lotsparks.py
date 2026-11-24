"""`<id>-lots-parks.json.gz`: green areas, car parks and inland standing
water from OpenStreetMap areas, in the schema the engine reads for San
Francisco (native/eo-landmarks/src/plaza.rs `load_areas`, grove.rs
`load_lots`, shore.rs `load_beaches`; native/eo-water/src/lib.rs
`load_beaches`).

San Francisco's file came from a builder that is not in the repository. The
rules below are this builder's own, read from tags only, and say where they
do less than that one did.

GREENS  `kind` is the first of these the area carries (leisure, then
landuse, then natural):

    leisure = park, garden, pitch, playground, golf_course, dog_park,
              nature_reserve, common
    landuse = grass, forest, meadow, recreation_ground, village_green,
              allotments, cemetery, construction, brownfield
    natural = wood, scrub, heath, grassland, wetland, beach, sand, bare_rock

`ground` is what the engine's ground cover reads:

    sand       beach, sand, or any kind with surface=sand
    rock       bare_rock
    bare       construction, brownfield, or a pitch / playground whose
               surface tag is earth-like (BARE_SURFACES)
    paved      any kind whose surface tag is a hard one (PAVED_SURFACES)
    mixed      a pitch or playground with no surface tag, or one this list
               does not know
    vegetated  everything else

The `surface` tag is carried where the area has one. San Francisco's file
also marks a park as paved from the paths inside it and sand inside a golf
course as a bunker; this builder does neither.

LOTS  amenity=parking areas with their `parking`, `access`, `capacity`,
`fee` and `surface` tags. `mouths` (driveway mouths on the road network) and
`frontage` are not derived: `mouths` is empty and `frontage` null.

WATER  natural=water areas that are not the sea's (shoreline.is_open_water)
and whose `water` tag is absent, pond, lake, reservoir, basin or lagoon,
kept only where a point inside stands on the land of the city's boundary
rings. Fountains, pools, streams, drains and docks are left out.

Every area is cut at the extent. Standard library only.
"""
from . import areas, shoreline
from .common import BuildError, num

GREEN_KINDS = (
    ("leisure", ("park", "garden", "pitch", "playground", "golf_course", "dog_park", "nature_reserve", "common")),
    ("landuse", ("grass", "forest", "meadow", "recreation_ground", "village_green", "allotments", "cemetery", "construction", "brownfield")),
    ("natural", ("wood", "scrub", "heath", "grassland", "wetland", "beach", "sand", "bare_rock")),
)
PAVED_SURFACES = ("asphalt", "concrete", "paved", "paving_stones", "sett", "cobblestone", "unhewn_cobblestone", "concrete:plates", "concrete:lanes",
                  "bricks", "brick", "tartan", "acrylic", "rubber", "metal", "wood", "tiles", "hard", "synthetic", "plastic")
BARE_SURFACES = ("dirt", "earth", "ground", "clay", "gravel", "fine_gravel", "compacted", "unpaved", "mud", "pebblestone", "woodchips", "bark")
WATER_KINDS = (None, "pond", "lake", "reservoir", "basin", "lagoon")


def green_kind(tags):
    for key, values in GREEN_KINDS:
        v = tags.get(key)
        if v in values:
            return v
    return None


def ground_of(kind, tags):
    surface = tags.get("surface")
    if kind in ("beach", "sand") or surface == "sand":
        return "sand"
    if kind == "bare_rock":
        return "rock"
    if kind in ("construction", "brownfield"):
        return "bare"
    if surface in PAVED_SURFACES:
        return "paved"
    if kind in ("pitch", "playground"):
        if surface == "grass":
            return "vegetated"
        if surface in BARE_SURFACES:
            return "bare"
        return "mixed"
    return "vegetated"


def _pieces(feature, window, places):
    """The feature cut to the extent as (index, polygon, holes, area, a point
    inside, was it cut) for each outer ring that is left."""
    polygons, cut = areas.cut_to_box(feature, window)
    out = []
    for k, (outer, holes) in enumerate(polygons):
        flat = areas.flat(outer, places)
        if flat is None:
            continue
        flat_holes = [h for h in (areas.flat(h, places) for h in holes) if h is not None]
        area = areas.area_of(outer) - sum(areas.area_of(h) for h in holes)
        out.append((k, flat, flat_holes, area, areas.interior_point(outer), cut))
    return out


def _reaches(feature, window):
    b = [areas.bounds(o) for o, _h in feature.polygons]
    return any(not (x1 < window[0] or x0 > window[2] or z1 < window[1] or z0 > window[3]) for x0, z0, x1, z1 in b)


def _id(feature, n, count):
    """`w<id>` / `r<id>` for an area left in one piece, `<that>-<n>` (n from
    1) for each piece of one in several (San Francisco's `r17716196-1`)."""
    base = ("w" if feature.kind == "way" else "r") + str(feature.id)
    return base if count == 1 else f"{base}-{n + 1}"


def _capacity(value):
    try:
        n = int(value)
    except (TypeError, ValueError):
        return None
    return n if n >= 0 else None


def build(city, region, boundary, apron_m):
    """({"lots": [...], "greens": [...], "water": [...]}, info)."""
    window = city.window_m()
    oracle = shoreline.Oracle(boundary, apron_m)
    info = {"notAreas": {}, "cut": {"greens": 0, "lots": 0, "water": 0}}

    # greens
    feats, stats = areas.features(city, region, lambda t: green_kind(t) is not None)
    info["notAreas"]["greens"] = stats
    greens = []
    by_kind, by_ground = {}, {}
    green_m2 = 0.0
    for f in feats:
        if not _reaches(f, window):
            continue
        kind = green_kind(f.tags)
        ground = ground_of(kind, f.tags)
        pieces = _pieces(f, window, 1)
        for n, (_k, flat, holes, area, _p, cut) in enumerate(pieces):
            rec = {"id": _id(f, n, len(pieces)), "osm": f.osm, "kind": kind, "ground": ground,
                   "area": num(area), "polygon": flat, "holes": holes}
            if "surface" in f.tags:
                rec["surface"] = f.tags["surface"]
            if cut:
                rec["cut"] = True
            greens.append(rec)
            by_kind[kind] = by_kind.get(kind, 0) + 1
            by_ground[ground] = by_ground.get(ground, 0) + 1
            green_m2 += area
        if pieces and pieces[0][5]:
            info["cut"]["greens"] += 1

    # car parks
    feats, stats = areas.features(city, region, lambda t: t.get("amenity") == "parking")
    info["notAreas"]["lots"] = stats
    lots = []
    by_subtype = {}
    for f in feats:
        if not _reaches(f, window):
            continue
        t = f.tags
        pieces = _pieces(f, window, 2)
        for n, (_k, flat, holes, area, _p, cut) in enumerate(pieces):
            rec = {"id": _id(f, n, len(pieces)), "osm": f.osm,
                   "parking": t.get("parking", ""), "access": t.get("access", ""), "capacity": _capacity(t.get("capacity")), "fee": t.get("fee", ""),
                   "surface": t.get("surface", ""), "building": "building" in t, "area": num(area), "polygon": flat, "holes": holes,
                   "mouths": [], "frontage": None}
            if cut:
                rec["cut"] = True
            lots.append(rec)
            sub = t.get("parking", "") or "(unset)"
            by_subtype[sub] = by_subtype.get(sub, 0) + 1
        if pieces and pieces[0][5]:
            info["cut"]["lots"] += 1

    # inland standing water
    feats, stats = areas.features(city, region, lambda t: t.get("natural") == "water")
    info["notAreas"]["water"] = stats
    water = []
    water_m2 = 0.0
    left_out = {"openWater": 0, "otherKinds": {}, "offLand": 0}
    by_water = {}
    for f in feats:
        if not _reaches(f, window):
            continue
        t = f.tags
        pieces = _pieces(f, window, 1)
        if not pieces:
            continue
        if shoreline.is_open_water(t):
            left_out["openWater"] += 1
            continue
        if t.get("water") not in WATER_KINDS:
            left_out["otherKinds"][t["water"]] = left_out["otherKinds"].get(t["water"], 0) + 1
            continue
        kind = t.get("water") or "water"
        for n, (_k, flat, holes, area, p, cut) in enumerate(pieces):
            if p is None or not oracle.is_land(p[0], p[1]):
                left_out["offLand"] += 1
                continue
            rec = {"id": _id(f, n, len(pieces)), "osm": f.osm, "kind": kind,
                   "area": num(area), "polygon": flat, "holes": holes}
            if cut:
                rec["cut"] = True
            water.append(rec)
            by_water[kind] = by_water.get(kind, 0) + 1
            water_m2 += area
        if pieces[0][5]:
            info["cut"]["water"] += 1

    for name, recs in (("greens", greens), ("lots", lots), ("water", water)):
        ids = [r["id"] for r in recs]
        if len(set(ids)) != len(ids):
            raise BuildError(f"two {name} records share an id")
    info["counts"] = {
        "lots": len(lots), "lotsBySubtype": by_subtype, "lotsWithMouth": 0, "mouths": 0,
        "greens": len(greens), "greensByKind": by_kind, "greensByGround": by_ground, "greensM2": int(round(green_m2)),
        "water": len(water), "waterByKind": by_water, "waterM2": int(round(water_m2)), "waterLeftOut": left_out,
    }
    return {"lots": lots, "greens": greens, "water": water}, info
