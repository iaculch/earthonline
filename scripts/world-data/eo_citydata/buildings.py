"""The buildings of `<id>-city.json.gz`: every OpenStreetMap building of the
extent as a footprint record in the schema the engine reads for San
Francisco (native/eo-data/src/lib.rs `RawBuilding`), and the building parts
mapped inside them.

HEIGHTS
-------
A record's `height` is written only where something says what it is, and
`heightSource` says which rule gave it:

1. `override`: a roof height in the city's tall-building table
   (scripts/world-data/cities/<id>.tall-buildings.json), a small hand-made
   list keyed by OpenStreetMap id. A row with no roof height changes
   nothing; it only keeps the match of a named tower to its outline. The
   table holds OpenStreetMap figures alone: a row with a `publishedHeightM`
   is refused, because no published source of heights is cleared.
2. `osm:height`: the outline's own `height` tag.
   `osm:part-height`: the `height` of a `building:part` that lies within the
   outline, where that is the greater. Mappers put a tower's height on the
   part and a podium's on the outline, so the greatest of them is the
   building's. One guard: a part's height counts only where the parts that
   reach `PART_NEAR` of it cover at least `PART_SHARE_MIN` of the outline's
   area, so a spire, a mast or a clock tower mapped as a part does not lift
   the whole footprint to its tip (`governing`).
3. No `height` at all. The engine's loader then applies its own rule
   (`resolve_height`: `levels` times its storey height, else a default by
   footprint area), so that rule lives in one place. No storey height is
   typed here.

`levels` is the greatest `building:levels` of the outline and of the parts
within it, under the same guard (`levelsSource` is `osm:part-levels` where a
part gave it); absent where none is tagged.

UNDER CONSTRUCTION
------------------
An outline tagged `building=construction` gets no `height` and no `levels`,
from its own tags, from its parts or from the table: what is tagged on a
site is the planned building, and the loader would draw it at full height.
The loader's default by footprint area applies. `underConstruction` in the
build information lists each such record with what was withheld.

PARTS
-----
The engine draws one volume per record: the outline, extruded. So a part is
not a record of its own. Each part is kept apart, in `buildingParts`, with
the id of the outline it lies within, its own `height`, `minHeight`,
`levels` and `minLevel`, for a loader that will draw parts. Nothing reads
`buildingParts` today.

A part that lies within no building outline is a building its mappers drew
without one. The largest such part of each group is taken as the outline
(`fromPart` on the record, `building` its `building:part` value) and the
others fold into it like any part; unless `ORPHAN_OVERLAP_MAX` or more of it
lies over outlines that are there, when it stays a part with no outline.

NOT BUILDINGS
-------------
Some outlines tagged `building=*` are not buildings the engine should draw as
a storeyed volume. They are taken out of `detailBuildings` and written, with
the same fields, to `nonBuildingOutlines`, which no loader reads; `why` on
each says which of two rules took it:

1. `tag`: its `building` value is one of `NOT_BUILDING_VALUES`. A
   `building=roof` is a cover on posts with open air under it (a canopy, an
   awning, a platform shelter); a `building=ship` is a vessel at a berth.
2. `listed`: its OpenStreetMap id is in the city definition's
   `structuresNotBuildings` (scripts/world-data/cities/<id>.json), a list for
   outlines whose tags do not tell them from a building. Each row gives the
   id, the outline's `name` in the extract and the reason. A row whose id is
   not an outline of the extent, or whose name is not the extract's, is
   refused, so the list cannot go stale without the build saying so.

Such an outline still holds its parts (a part within it points at it with
`of` and is never promoted to a building), and its `height` and `levels` are
what the tags state, by the rules above. A row of the tall-building table
that names one is refused. No number is typed for any of them.

A building is in the file when a point inside its outline is inside the
extent; it is never cut. Standard library only.
"""
import json
import os
import re

from . import areas
from .common import BuildError, CITIES_DIR, num, rel, sha256_file

_METRES = re.compile(r"^\s*(\d+(?:\.\d+)?)\s*m?\s*$")
_NUMBER = re.compile(r"^\s*(\d+(?:\.\d+)?)\s*$")

# A part's height (or storey count) counts for its outline where the parts
# reaching PART_NEAR of it cover at least PART_SHARE_MIN of the outline.
PART_SHARE_MIN = 0.1
PART_NEAR = 0.9
# A part in no outline becomes one unless this share of it lies over outlines.
ORPHAN_OVERLAP_MAX = 0.5

# `building` values that are not a building to draw as a storeyed volume
# (module doc, 'Not buildings').
NOT_BUILDING_VALUES = ("roof", "ship")

# Area classes of the report on buildings with no height information (m2).
AREA_CLASSES = ((0, 50), (50, 150), (150, 450), (450, 1200), (1200, 2600), (2600, None))


def metres(value):
    """A `height` / `min_height` tag in metres: a number, with or without a
    trailing 'm'. Anything else (feet, ranges, text) is None."""
    m = _METRES.match(value or "")
    if not m:
        return None
    v = float(m.group(1))
    return v if v > 0.0 else None


def number(value):
    m = _NUMBER.match(value or "")
    return float(m.group(1)) if m else None


def is_building(tags):
    return tags.get("building") not in (None, "no")


def is_part(tags):
    return tags.get("building:part") not in (None, "no")


def address(tags):
    """`addr` as San Francisco's records write it: house number, then street."""
    return " ".join(v for v in (tags.get("addr:housenumber", ""), tags.get("addr:street", "")) if v)


def load_overrides(city):
    """The city's tall-building table, checked for shape. Returns
    (path, document, {osm ref: row})."""
    path = os.path.join(CITIES_DIR, f"{city.id}.tall-buildings.json")
    if not os.path.isfile(path):
        raise BuildError(f"no tall-building table {rel(path)}")
    with open(path, encoding="utf-8") as f:
        doc = json.load(f)
    if doc.get("city") != city.id:
        raise BuildError(f"{rel(path)}: city is not \"{city.id}\"")
    rows = {}
    for row in doc.get("buildings", []):
        name = row.get("name")
        for key in ("name", "checked"):
            if not row.get(key):
                raise BuildError(f"{rel(path)}: row {name!r} has no {key}")
        if "publishedHeightM" in row:
            raise BuildError(f"{rel(path)}: row {name!r} has a publishedHeightM; no published source of heights is cleared, so the table holds OpenStreetMap figures only")
        v = row.get("roofHeightM")
        if v is not None and (isinstance(v, bool) or not isinstance(v, (int, float)) or not 3 <= v <= 1000):
            raise BuildError(f"{rel(path)}: row {name!r}: roofHeightM is not a height in metres")
        if v is not None and row.get("roofSource") not in doc.get("sources", {}):
            raise BuildError(f"{rel(path)}: row {name!r} has a roof height and no roofSource the table defines")
        ref = row.get("osm")
        if ref is None:
            if not row.get("note"):
                raise BuildError(f"{rel(path)}: row {name!r} has no osm id and no note saying why")
            continue
        if not re.fullmatch(r"(way|relation)/\d+", ref):
            raise BuildError(f"{rel(path)}: row {name!r}: osm is not way/<id> or relation/<id>")
        if ref in rows:
            raise BuildError(f"{rel(path)}: {ref} is in two rows")
        rows[ref] = row
    return path, doc, rows


def load_listed(city):
    """The city definition's `structuresNotBuildings`, checked for shape:
    {osm ref: row}. A city with no such list has none."""
    block = city.config.get("structuresNotBuildings")
    if block is None:
        return {}
    where = f"{city.id}.json structuresNotBuildings"
    rows = {}
    for row in block.get("records", []):
        ref = row.get("osm")
        if not isinstance(ref, str) or not re.fullmatch(r"(way|relation)/\d+", ref):
            raise BuildError(f"{where}: osm is not way/<id> or relation/<id>: {ref!r}")
        for key in ("name", "reason"):
            if not row.get(key):
                raise BuildError(f"{where}: {ref} has no {key}")
        if ref in rows:
            raise BuildError(f"{where}: {ref} is in two rows")
        rows[ref] = row
    return rows


def governing(values, outline_area):
    """The greatest part value that passes the guard: `values` are (value,
    part area) pairs. Returns (value or None, greatest value refused)."""
    refused = None
    for v in sorted({v for v, _a in values}, reverse=True):
        cover = sum(a for u, a in values if u >= PART_NEAR * v)
        if cover >= PART_SHARE_MIN * outline_area:
            return v, refused
        if refused is None:
            refused = v
    return None, refused


def is_construction(tags):
    return tags.get("building") == "construction"


def _levels(tags):
    v = number(tags.get("building:levels"))
    return v if v is not None and v > 0.0 else None


def build(city, region):
    """(records, others, parts, info): `detailBuildings`,
    `nonBuildingOutlines`, `buildingParts` and the counts and lists the meta,
    the NOTICE and the build report carry."""
    window = city.window_m()
    override_path, override_doc, overrides = load_overrides(city)
    listed = load_listed(city)

    outlines, stats = areas.features(city, region, is_building)
    part_feats, part_stats = areas.features(city, region, lambda t: is_part(t) and not is_building(t))

    def in_window(p):
        return window[0] <= p[0] <= window[2] and window[1] <= p[1] <= window[3]

    # the outlines of the extent, one entry per outer ring
    entries = []
    index = areas.Index()
    outside = 0
    for f in outlines:
        for k, (outer, holes) in enumerate(f.polygons):
            p = areas.interior_point(outer)
            if p is None or not in_window(p):
                outside += 1
                continue
            e = {"feature": f, "index": k, "outer": outer, "holes": holes, "area": areas.area_of(outer), "parts": [], "fromPart": False}
            index.add(outer, len(entries))
            entries.append(e)

    # parts of the extent that lie within no outline: the largest of each
    # group becomes an outline (module doc), largest first
    candidates = []
    for f in part_feats:
        for k, (outer, holes) in enumerate(f.polygons):
            p = areas.interior_point(outer)
            if p is not None:
                candidates.append((areas.area_of(outer), f, k, outer, holes, p))
    roots = set()
    from_part = []
    for area, f, k, outer, holes, p in sorted((c for c in candidates if in_window(c[5]) and not index.holding(c[5][0], c[5][1])), key=lambda c: (-c[0], c[1].id, c[2])):
        if index.holding(p[0], p[1]):
            continue  # inside a part already taken as an outline
        share, met = areas.share_inside(outer, index)
        note = {"osm": f.osm, "name": f.tags.get("name", ""), "part": f.tags["building:part"], "footprintM2": int(round(area)), "shareOverOutlines": round(share, 3),
                "over": [entries[i]["feature"].osm for i in met], "taken": share < ORPHAN_OVERLAP_MAX}
        from_part.append(note)
        if not note["taken"]:
            continue
        e = {"feature": f, "index": k, "outer": outer, "holes": holes, "area": area, "parts": [], "fromPart": True}
        index.add(outer, len(entries))
        entries.append(e)
        roots.add((f.kind, f.id, k))

    # each other part belongs to the smallest outline that holds a point inside it
    parts = []
    for area, f, k, outer, _holes, p in candidates:
        if (f.kind, f.id, k) in roots:
            continue
        holders = index.holding(p[0], p[1])
        if not holders and not in_window(p):
            continue  # outside the extent
        owner = min(holders, key=lambda i: (entries[i]["area"], i)) if holders else None
        part = {"feature": f, "index": k, "outer": outer, "owner": owner, "area": area}
        parts.append(part)
        if owner is not None:
            entries[owner]["parts"].append(part)

    unparsed = {"height": [], "levels": []}

    def height_of(tags, ref):
        raw = tags.get("height")
        if raw is None:
            return None
        v = metres(raw)
        if v is None:
            unparsed["height"].append(f"{ref}: {raw}")
        return v

    def levels_of(tags, ref):
        raw = tags.get("building:levels")
        if raw is None:
            return None
        v = _levels(tags)
        if v is None:
            unparsed["levels"].append(f"{ref}: {raw}")
        return v

    records = []
    others = []
    seen_listed = set()
    other_counts = {"records": 0, "byWhy": {"tag": 0, "listed": 0}, "byBuilding": {}, "footprintM2": 0, "withHeight": 0, "withLevels": 0, "fromPart": 0}
    seen_overrides = set()
    counts = {"records": 0, "degenerate": 0, "withHoles": 0, "heightBySource": {"override": 0, "osm:height": 0, "osm:part-height": 0},
              "heightOnly": 0, "levelsOnly": 0, "both": 0, "neither": 0, "underConstruction": 0, "levelsFromPart": 0, "singleStorey": 0, "fromPart": 0, "byBuilding": {},
              "underground": 0, "area": {"all": 0.0, "withHeight": 0.0, "withLevelsOnly": 0.0, "neither": 0.0}}
    neither = []
    tallest = []
    podium = []
    refused = []
    single = []
    construction = []
    for e in entries:
        f = e["feature"]
        tags = f.tags
        pts = areas.flat(e["outer"], 1)
        if pts is None:
            counts["degenerate"] += 1
            continue
        rid = f.id if f.kind == "way" else f.record_id(e["index"])
        # not a building to draw (module doc): a listed outline, else a tag value
        kind = tags["building:part"] if e["fromPart"] else tags["building"]
        why = None
        if f.osm in listed:
            if tags.get("name", "") != listed[f.osm]["name"]:
                raise BuildError(f"{city.id}.json structuresNotBuildings: {f.osm} is named {tags.get('name', '')!r} in the extract, not {listed[f.osm]['name']!r}; look the outline up again")
            seen_listed.add(f.osm)
            why = "listed"
        elif kind in NOT_BUILDING_VALUES:
            why = "tag"
        if why is not None and f.osm in overrides:
            raise BuildError(f"{rel(override_path)}: {f.osm} ({overrides[f.osm]['name']}) is not a building here ({why}); it cannot be a row of the tall-building table")
        own_h = height_of(tags, f.osm)
        own_l = levels_of(tags, f.osm)
        part_h = [(height_of(p["feature"].tags, p["feature"].osm), p["area"]) for p in e["parts"]]
        part_h = [(h, a) for h, a in part_h if h is not None]
        part_l = [(levels_of(p["feature"].tags, p["feature"].osm), p["area"]) for p in e["parts"]]
        part_l = [(l, a) for l, a in part_l if l is not None]
        best_h, refused_h = governing(part_h, e["area"])
        best_l, refused_l = governing(part_l, e["area"])

        height = source = None
        if own_h is not None:
            height, source = own_h, "osm:height"
        if best_h is not None and (height is None or best_h > height):
            height, source = best_h, "osm:part-height"
        if why is None and refused_h is not None and (height is None or refused_h > height):
            refused.append({"id": rid, "name": tags.get("name", ""), "partHeight": num(refused_h, 2), "emittedOsmHeight": None if height is None else num(height, 2),
                            "outlineM2": int(round(e["area"])), "partsM2": int(round(sum(a for h, a in part_h if h >= PART_NEAR * refused_h)))})
        row = overrides.get(f.osm)
        osm_height, osm_source = height, source
        if row is not None:
            if f.osm in seen_overrides:
                raise BuildError(f"{rel(override_path)}: {f.osm} ({row['name']}) is a relation with several outlines; the table needs one footprint per row")
            seen_overrides.add(f.osm)
            if row.get("roofHeightM") is not None:
                height, source = float(row["roofHeightM"]), "override"

        levels = own_l
        levels_source = None
        if best_l is not None and (levels is None or best_l > levels):
            levels, levels_source = best_l, "osm:part-levels"

        if why is None and is_construction(tags):
            # a site: nothing tagged on it is a built height (module doc)
            counts["underConstruction"] += 1
            construction.append({"id": rid, "osm": f.osm, "name": tags.get("name", ""), "footprintM2": int(round(e["area"])),
                                 "withheldHeight": None if height is None else num(height, 2), "withheldHeightSource": source,
                                 "withheldLevels": None if levels is None else num(levels, 2), "table": None if row is None else row["name"]})
            height = source = levels = levels_source = None

        cx, cz = areas.centroid(e["outer"])
        area = e["area"] - sum(areas.area_of(h) for h in e["holes"])
        rec = {
            "id": rid,
            "name": tags.get("name", ""),
            "addr": address(tags),
            "building": kind,
            "amenity": tags.get("amenity", ""),
            "area": int(round(area)),
            "centroid": [num(cx), num(cz)],
            "points": pts,
        }
        if levels is not None:
            rec["levels"] = num(levels, 2)
        if height is not None:
            rec["height"] = num(height, 2)
            rec["heightSource"] = source
        if levels_source:
            rec["levelsSource"] = levels_source
        for key in ("layer", "location"):
            if key in tags:
                rec[key] = tags[key]
        if f.kind == "relation":
            rec["relation"] = f.id
        if e["fromPart"]:
            rec["fromPart"] = True
        holes = [h for h in (areas.flat(h, 1) for h in e["holes"]) if h is not None]
        if holes:
            rec["holes"] = holes
        e["record"] = rec
        if why is not None:
            # kept apart, with the same fields; no loader reads the list
            rec["why"] = why
            if why == "listed":
                rec["reason"] = listed[f.osm]["reason"]
            others.append(rec)
            other_counts["records"] += 1
            other_counts["byWhy"][why] += 1
            other_counts["byBuilding"][kind] = other_counts["byBuilding"].get(kind, 0) + 1
            other_counts["footprintM2"] += area
            other_counts["withHeight"] += height is not None
            other_counts["withLevels"] += levels is not None
            other_counts["fromPart"] += e["fromPart"]
            continue
        records.append(rec)
        if e["fromPart"]:
            counts["fromPart"] += 1
        if holes:
            counts["withHoles"] += 1

        counts["records"] += 1
        counts["byBuilding"][rec["building"]] = counts["byBuilding"].get(rec["building"], 0) + 1
        counts["area"]["all"] += area
        if tags.get("location") == "underground":
            counts["underground"] += 1
        if height is not None:
            counts["heightBySource"][source] += 1
            counts["area"]["withHeight"] += area
            counts["both" if levels is not None else "heightOnly"] += 1
        elif levels is not None:
            counts["levelsOnly"] += 1
            counts["area"]["withLevelsOnly"] += area
            if levels <= 1:
                counts["singleStorey"] += 1
                single.append(area)
        else:
            counts["neither"] += 1
            counts["area"]["neither"] += area
            neither.append((area, rid, rec["building"], tags.get("name", "")))
        if levels_source:
            counts["levelsFromPart"] += 1
        tallest.append({"id": rid, "osm": f.osm, "name": tags.get("name", ""), "height": rec.get("height"), "heightSource": rec.get("heightSource"),
                        "levels": rec.get("levels"), "osmHeight": None if osm_height is None else num(osm_height, 2), "osmHeightSource": osm_source,
                        "table": None if row is None else row["name"]})
        if height is not None and source != "osm:height" and (part_h or part_l):
            # how much of the outline its tallest parts cover: the footprint is
            # drawn to `height` over all of it
            of = part_h if part_h else part_l
            top = max(v for v, _a in of)
            tall = sum(a for v, a in of if v >= PART_NEAR * top)
            podium.append({"id": rid, "name": tags.get("name", ""), "height": num(height, 2), "outlineHeight": None if own_h is None else num(own_h, 2),
                           "source": source, "outlineM2": int(round(e["area"])), "tallestPartsM2": int(round(tall)), "share": round(min(1.0, tall / e["area"]), 3)})

    missing = sorted(ref for ref in overrides if ref not in seen_overrides)
    if missing:
        raise BuildError(f"{rel(override_path)}: no building of the extent is {', '.join(missing)}; the table and the extract disagree (see the city's README, 'The tall-building table')")

    absent = sorted(ref for ref in listed if ref not in seen_listed)
    if absent:
        raise BuildError(f"{city.id}.json structuresNotBuildings: no building outline of the extent is {', '.join(absent)}; the list and the extract disagree")
    other_ids = {str(r["id"]) for r in others}
    other_counts["footprintM2"] = int(round(other_counts["footprintM2"]))

    part_records = []
    part_counts = {"records": 0, "inNoOutline": 0, "inANonBuildingOutline": 0, "withHeight": 0, "withLevels": 0, "withMinHeight": 0, "degenerate": 0}
    for p in parts:
        f = p["feature"]
        pts = areas.flat(p["outer"], 1)
        if pts is None:
            part_counts["degenerate"] += 1
            continue
        tags = f.tags
        owner = entries[p["owner"]].get("record") if p["owner"] is not None else None
        rec = {"id": f.id if f.kind == "way" else f.record_id(p["index"]), "of": owner["id"] if owner else None, "part": tags["building:part"], "points": pts}
        h, mh, lv, ml = metres(tags.get("height")), metres(tags.get("min_height")), _levels(tags), number(tags.get("building:min_level"))
        if h is not None:
            rec["height"] = num(h, 2)
            part_counts["withHeight"] += 1
        if mh is not None:
            rec["minHeight"] = num(mh, 2)
            part_counts["withMinHeight"] += 1
        if lv is not None:
            rec["levels"] = num(lv, 2)
            part_counts["withLevels"] += 1
        if ml is not None:
            rec["minLevel"] = num(ml, 2)
        if "roof:shape" in tags:
            rec["roofShape"] = tags["roof:shape"]
        if f.kind == "relation":
            rec["relation"] = f.id
        part_records.append(rec)
        part_counts["records"] += 1
        if owner is None:
            part_counts["inNoOutline"] += 1
        elif str(owner["id"]) in other_ids:
            part_counts["inANonBuildingOutline"] += 1

    ids = [str(r["id"]) for r in records] + sorted(other_ids)
    if len(set(ids)) != len(ids) or len(other_ids) != len(others):
        raise BuildError("two building records share an id")

    # buildings with no height information, by footprint area
    by_class = []
    for lo, hi in AREA_CLASSES:
        members = [n for n in neither if n[0] >= lo and (hi is None or n[0] < hi)]
        by_class.append({"fromM2": lo, "toM2": hi, "buildings": len(members), "footprintM2": int(round(sum(n[0] for n in members)))})
    single_by_class = []
    for lo, hi in AREA_CLASSES:
        members = [a for a in single if a >= lo and (hi is None or a < hi)]
        single_by_class.append({"fromM2": lo, "toM2": hi, "buildings": len(members), "footprintM2": int(round(sum(members)))})
    neither.sort(key=lambda n: (-n[0], str(n[1])))
    tallest.sort(key=lambda t: (-(t["height"] or 0.0), str(t["id"])))
    podium.sort(key=lambda t: (-t["height"], t["share"], str(t["id"])))
    for key in counts["area"]:
        counts["area"][key] = int(round(counts["area"][key]))
    table_rows = []
    for row in override_doc.get("buildings", []):
        ref = row.get("osm")
        entry = {"name": row["name"], "osm": ref, "roofHeightM": row.get("roofHeightM")}
        if ref is not None:
            t = next(t for t in tallest if t["osm"] == ref)
            entry.update({"emitted": t["height"], "emittedSource": t["heightSource"], "osmHeight": t["osmHeight"], "osmHeightSource": t["osmHeightSource"], "osmName": t["name"], "levels": t["levels"]})
        table_rows.append(entry)
    info = {
        "counts": counts,
        "outlinesOutsideTheExtent": outside,
        "notAreas": stats,
        "partsNotAreas": part_stats,
        "parts": part_counts,
        "unparsed": {k: sorted(set(v)) for k, v in unparsed.items()},
        "noHeightInformationByArea": by_class,
        "largestWithNoHeightInformation": [{"id": n[1], "building": n[2], "name": n[3], "footprintM2": int(round(n[0]))} for n in neither[:40]],
        "tallest": tallest[:60],
        "heightOverASmallPart": [p for p in podium if p["share"] < 0.5],
        "partHeightsRefused": sorted(refused, key=lambda r: (-r["partHeight"], str(r["id"]))),
        "partRule": {"shareMin": PART_SHARE_MIN, "near": PART_NEAR, "orphanOverlapMax": ORPHAN_OVERLAP_MAX},
        "partsInNoOutline": from_part,
        "singleStoreyByArea": single_by_class,
        "underConstruction": sorted(construction, key=lambda c: str(c["id"])),
        "notBuildings": {"values": list(NOT_BUILDING_VALUES), "counts": other_counts,
                         "listed": [{"osm": ref, "name": row["name"], "reason": row["reason"]} for ref, row in sorted(listed.items())]},
        "overrides": {"path": rel(override_path), "sha256": sha256_file(override_path), "status": override_doc.get("status", ""), "rows": table_rows,
                      "matched": len(seen_overrides), "applied": counts["heightBySource"]["override"], "sources": override_doc.get("sources", {})},
    }
    return records, others, part_records, info
