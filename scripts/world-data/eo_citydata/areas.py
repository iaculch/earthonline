"""Area features of an OpenStreetMap extract in a city's metre frame: closed
ways and multipolygon relations as outer rings with their holes, and the
plane geometry the area layers need (area, a point inside, containment, a
cut at the extent).

Rings here are lists of (x, z) floats in the city frame, without a closing
repeat. Which ring of a multipolygon is an outer one is read from the
geometry, not from the member roles (roles are often missing or wrong): a
ring inside an even number of the relation's other rings is an outer ring,
one inside an odd number is a hole of the smallest ring that holds it.

Standard library only.
"""
from . import osm
from .common import num


def signed_area(ring):
    a = 0.0
    n = len(ring)
    for i in range(n):
        x0, z0 = ring[i]
        x1, z1 = ring[(i + 1) % n]
        a += x0 * z1 - x1 * z0
    return a / 2.0


def area_of(ring):
    return abs(signed_area(ring))


def centroid(ring):
    """The area centroid of a ring; its vertex mean when the area is zero."""
    a = 0.0
    cx = cz = 0.0
    n = len(ring)
    for i in range(n):
        x0, z0 = ring[i]
        x1, z1 = ring[(i + 1) % n]
        w = x0 * z1 - x1 * z0
        a += w
        cx += (x0 + x1) * w
        cz += (z0 + z1) * w
    if a == 0.0:
        return (sum(p[0] for p in ring) / n, sum(p[1] for p in ring) / n)
    return (cx / (3.0 * a), cz / (3.0 * a))


def bounds(ring):
    xs = [p[0] for p in ring]
    zs = [p[1] for p in ring]
    return (min(xs), min(zs), max(xs), max(zs))


def point_in_ring(ring, x, z):
    """Even-odd: is (x, z) inside the ring?"""
    inside = False
    n = len(ring)
    x0, z0 = ring[n - 1]
    for i in range(n):
        x1, z1 = ring[i]
        if (z0 > z) != (z1 > z) and x < x0 + (z - z0) / (z1 - z0) * (x1 - x0):
            inside = not inside
        x0, z0 = x1, z1
    return inside


def interior_point(ring):
    """A point strictly inside the ring: the middle of the widest run of a
    row through it. The row is the middle of the ring's z range, moved off
    any vertex row. None for a ring with no inside."""
    _x0, z0, _x1, z1 = bounds(ring)
    span = z1 - z0
    if span <= 0.0:
        return None
    rows = {p[1] for p in ring}
    for k in (0.5, 0.4375, 0.5625, 0.375, 0.625, 0.3125, 0.6875, 0.25, 0.75, 0.125, 0.875):
        z = z0 + span * k
        if z in rows:
            continue
        xs = []
        n = len(ring)
        ax, az = ring[n - 1]
        for i in range(n):
            bx, bz = ring[i]
            if (az > z) != (bz > z):
                xs.append(ax + (z - az) / (bz - az) * (bx - ax))
            ax, az = bx, bz
        xs.sort()
        best = None
        for i in range(0, len(xs) - 1, 2):
            w = xs[i + 1] - xs[i]
            if w > 0.0 and (best is None or w > best[0]):
                best = (w, (xs[i] + xs[i + 1]) / 2.0)
        if best is not None:
            return (best[1], z)
    return None


def clip_ring(ring, box):
    """The ring cut to `box` = (min_x, min_z, max_x, max_z), one side at a
    time. A ring that is not convex can leave a run along the box's edge
    where two of its pieces are joined; its area is still the cut area."""
    min_x, min_z, max_x, max_z = box
    out = list(ring)
    for axis, limit, keep_below in ((0, min_x, False), (0, max_x, True), (1, min_z, False), (1, max_z, True)):
        if not out:
            break
        src, out = out, []
        a = src[-1]
        a_in = a[axis] <= limit if keep_below else a[axis] >= limit
        for b in src:
            b_in = b[axis] <= limit if keep_below else b[axis] >= limit
            if a_in != b_in:
                t = (limit - a[axis]) / (b[axis] - a[axis])
                p = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
                p[axis] = limit
                out.append((p[0], p[1]))
            if b_in:
                out.append(b)
            a, a_in = b, b_in
    return out


def inside_box(ring, box):
    min_x, min_z, max_x, max_z = box
    return all(min_x <= x <= max_x and min_z <= z <= max_z for x, z in ring)


def touches_box(ring, box):
    min_x, min_z, max_x, max_z = box
    return any(min_x <= x <= max_x and min_z <= z <= max_z for x, z in ring)


def flat(ring, places):
    """The ring as a flat [x, z, ...] list at `places` decimals: repeated
    points and a closing repeat removed. None when fewer than three points
    or no area are left."""
    pts = []
    for x, z in ring:
        p = (num(x, places), num(z, places))
        if not pts or pts[-1] != p:
            pts.append(p)
    while len(pts) > 1 and pts[0] == pts[-1]:
        pts.pop()
    if len(pts) < 3 or signed_area(pts) == 0.0:
        return None
    return [v for p in pts for v in p]


class Feature:
    """One mapped area: `kind` is "way" or "relation", `polygons` a list of
    (outer ring, [hole rings]) with the largest outer first."""

    __slots__ = ("kind", "id", "tags", "polygons")

    def __init__(self, kind, fid, tags, polygons):
        self.kind = kind
        self.id = fid
        self.tags = tags
        self.polygons = polygons

    @property
    def osm(self):
        return f"{self.kind}/{self.id}"

    def record_id(self, index=0):
        """`w<id>` for a way, `r<id>` for a relation with one outer ring,
        `r<id>-<n>` (n from 1) for each outer ring of one with several."""
        if self.kind == "way":
            return f"w{self.id}"
        return f"r{self.id}" if len(self.polygons) == 1 else f"r{self.id}-{index + 1}"

    def area(self):
        return sum(area_of(o) - sum(area_of(h) for h in hs) for o, hs in self.polygons)


def nest(rings):
    """Rings sorted into polygons by how they nest (module doc)."""
    info = []
    for r in rings:
        a = area_of(r)
        p = interior_point(r)
        if a > 0.0 and p is not None:
            info.append((a, r, p, bounds(r)))
    info.sort(key=lambda t: (-t[0], t[1][0]))
    outers = []  # [area, ring, holes]
    for i, (a, r, p, _b) in enumerate(info):
        holders = [j for j in range(i) if info[j][3][0] <= p[0] <= info[j][3][2] and info[j][3][1] <= p[1] <= info[j][3][3] and point_in_ring(info[j][1], p[0], p[1])]
        if len(holders) % 2 == 0:
            outers.append((i, r, []))
        else:
            parent = holders[-1]  # the smallest ring that holds it
            for k, _ring, holes in outers:
                if k == parent:
                    holes.append(r)
                    break
    return [(r, holes) for _i, r, holes in outers]


def features(city, region, want):
    """Every closed way and multipolygon relation whose tags `want` accepts,
    in the city frame, ways first then relations, each by id. Returns
    (features, stats): stats counts what could not be made into an area."""
    frame = city.frame
    stats = {"openWays": 0, "waysWithUnknownNodes": 0, "relationsNotClosed": 0, "relationsNotMultipolygon": 0, "waysThatAreRelationOuters": 0}

    def project(ring):
        return [frame.project_e7(lon, lat) for lon, lat in ring]

    out = []
    relation_feats = []
    member_ways = set()
    for rid in sorted(region.relations):
        tags, members = region.relations[rid]
        if not want(tags):
            continue
        if tags.get("type") != "multipolygon":
            stats["relationsNotMultipolygon"] += 1
            continue
        rings, bad = osm.relation_rings(region, rid)
        if bad or not rings:
            stats["relationsNotClosed"] += 1
            continue
        polygons = nest([project(r) for r in rings])
        if not polygons:
            stats["relationsNotClosed"] += 1
            continue
        relation_feats.append(Feature("relation", rid, tags, polygons))
        member_ways.update(ref for mtype, ref, role in members if mtype == "way" and role in ("outer", ""))
    for wid in sorted(region.ways):
        refs, tags = region.ways[wid]
        if not want(tags):
            continue
        if len(refs) < 4 or refs[0] != refs[-1]:
            stats["openWays"] += 1
            continue
        if wid in member_ways:
            # the same area mapped twice: as this way and as the relation it is the outline of
            stats["waysThatAreRelationOuters"] += 1
            continue
        ring = osm.way_ring(region, wid)
        if ring is None:
            stats["waysWithUnknownNodes"] += 1
            continue
        r = project(ring)
        if area_of(r) <= 0.0 or interior_point(r) is None:
            continue
        out.append(Feature("way", wid, tags, [(r, [])]))
    out.extend(relation_feats)
    return out, stats


def cut_to_box(feature, box):
    """The feature's polygons cut to the box: (polygons, was it cut)."""
    polygons = []
    cut = False
    for outer, holes in feature.polygons:
        if inside_box(outer, box):
            polygons.append((outer, holes))
            continue
        cut = True
        o = clip_ring(outer, box)
        if len(o) < 3 or area_of(o) <= 0.0:
            continue
        hs = []
        for h in holes:
            c = h if inside_box(h, box) else clip_ring(h, box)
            if len(c) >= 3 and area_of(c) > 0.0:
                hs.append(c)
        polygons.append((o, hs))
    return polygons, cut


def share_inside(ring, index, n=12):
    """The share of the ring's inside that lies in a ring of `index`, read
    on an n by n lattice over its bounds: (share, payloads met). A fixed
    lattice, so the same answer on every run."""
    b = bounds(ring)
    inside = held = 0
    met = set()
    for i in range(n):
        x = b[0] + (i + 0.5) / n * (b[2] - b[0])
        for j in range(n):
            z = b[1] + (j + 0.5) / n * (b[3] - b[1])
            if point_in_ring(ring, x, z):
                inside += 1
                holders = index.holding(x, z)
                if holders:
                    held += 1
                    met.update(holders)
    return (held / inside if inside else 0.0), sorted(met)


class Index:
    """Rings on a grid, for 'which ring holds this point'."""

    def __init__(self, cell_m=64.0):
        self.cell = cell_m
        self.cells = {}
        self.items = []

    def add(self, ring, payload):
        b = bounds(ring)
        k = len(self.items)
        self.items.append((ring, b, payload))
        for cx in range(int(b[0] // self.cell), int(b[2] // self.cell) + 1):
            for cz in range(int(b[1] // self.cell), int(b[3] // self.cell) + 1):
                self.cells.setdefault((cx, cz), []).append(k)

    def holding(self, x, z):
        """The payloads of every ring that holds (x, z), in the order added."""
        out = []
        for k in self.cells.get((int(x // self.cell), int(z // self.cell)), ()):
            ring, b, payload = self.items[k]
            if b[0] <= x <= b[2] and b[1] <= z <= b[3] and point_in_ring(ring, x, z):
                out.append(payload)
        return out
