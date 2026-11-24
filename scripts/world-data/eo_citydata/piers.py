"""The pier layers of `<id>-map-citywide.json.gz`, in the encoding the engine
reads from San Francisco's citywide map (native/eo-landmarks/src/waterfront.rs
`load_pier_rings`, floating_docks.rs `load_pier_lines`):

    piers      man_made=pier or man_made=breakwater mapped as an area (a
               closed way, or the outer rings of a multipolygon)
    pierLines  man_made=pier mapped as a line (an open way)

Each layer is `len` (vertices per feature) and `xy` (one flat integer
array, the first vertex of a feature absolute and the rest deltas, times
`meta.quantum` metres). Rings carry no closing repeat. `osm` names the
OpenStreetMap feature of each entry, in the same order.

A feature is in the file whole when one of its vertices is inside the
extent; nothing is cut. San Francisco's file carries the 2D map's other
layers (land, water, greens, roads, buildings, places, a routing graph);
this one carries the pier layers alone.

Standard library only.
"""
from . import areas

QUANTUM_M = 0.5
PIER_AREAS = ("pier", "breakwater")


def _quantise(points):
    out = []
    for x, z in points:
        p = (int(round(x / QUANTUM_M)), int(round(z / QUANTUM_M)))
        if not out or out[-1] != p:
            out.append(p)
    return out


def _encode(features):
    lens, xy, osm = [], [], []
    for ref, pts in features:
        lens.append(len(pts))
        osm.append(ref)
        xy.extend(pts[0])
        for a, b in zip(pts, pts[1:]):
            xy.extend((b[0] - a[0], b[1] - a[1]))
    return {"len": lens, "xy": xy, "osm": osm}


def build(city, region):
    """({"piers": layer, "pierLines": layer}, info)."""
    window = city.window_m()
    frame = city.frame
    feats, stats = areas.features(city, region, lambda t: t.get("man_made") in PIER_AREAS)
    rings = []
    info = {"notAreas": stats, "holesDropped": 0, "tooSmall": 0, "byTag": {}, "areaM2": 0.0, "floating": 0}
    for f in feats:
        kept = False
        for outer, holes in f.polygons:
            if not areas.touches_box(outer, window):
                continue
            q = _quantise(outer)
            while len(q) > 1 and q[0] == q[-1]:
                q.pop()
            if len(q) < 3 or areas.signed_area(q) == 0:
                info["tooSmall"] += 1
                continue
            rings.append((f.osm, q))
            info["holesDropped"] += len(holes)
            info["areaM2"] += areas.area_of(outer)
            kept = True
        if kept:
            tag = f.tags["man_made"]
            info["byTag"][tag] = info["byTag"].get(tag, 0) + 1
            if f.tags.get("floating") == "yes":
                info["floating"] += 1

    lines = []
    length = 0.0
    for wid in sorted(region.ways):
        refs, tags = region.ways[wid]
        if tags.get("man_made") != "pier" or len(refs) < 2 or refs[0] == refs[-1]:
            continue
        pts = region.way_points(wid)
        if pts is None:
            continue
        run = [frame.project_e7(lon, lat) for lon, lat in pts]
        if not areas.touches_box(run, window):
            continue
        q = _quantise(run)
        if len(q) < 2:
            info["tooSmall"] += 1
            continue
        lines.append((f"way/{wid}", q))
        length += sum(((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2) ** 0.5 for a, b in zip(run, run[1:]))

    xs = [p[0] * QUANTUM_M for _r, pts in rings + lines for p in pts]
    zs = [p[1] * QUANTUM_M for _r, pts in rings + lines for p in pts]
    info["areaM2"] = int(round(info["areaM2"]))
    info["lineKm"] = round(length / 1000.0, 3)
    info["bbox"] = {"minX": min(xs), "minZ": min(zs), "maxX": max(xs), "maxZ": max(zs)} if xs else None
    info["rings"] = [[(x * QUANTUM_M, z * QUANTUM_M) for x, z in pts] for _r, pts in rings]
    return {"piers": _encode(rings), "pierLines": _encode(lines)}, info
