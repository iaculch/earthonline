"""Land rings for a box: the box minus the union of water polygons, exactly.

The engine reads land as closed rings under even-odd parity
(native/eo-water/src/shoreline.rs). OpenStreetMap maps a harbour as water
polygons that overlap one another and share edges (a harbour, the port it
belongs to, its named coves), so their rings cannot be handed over as they
are: parity over overlapping rings is wrong. This module computes

    land = box  minus  (polygon 1 or polygon 2 or ...)

where each polygon is the even-odd area of its own rings (the multipolygon
model), and returns the boundary of `land` as closed rings with the land on
the left.

Everything is exact: inputs are integers (OpenStreetMap's 1e-7 degree),
intersection points are rationals, and no tolerance is used anywhere, so
coincident and shared edges are handled like any others. Method:

1. every ring edge that can touch the box is cut at every point where
   another edge crosses or touches it;
2. each distinct piece is classified by what lies on its two sides: a ray
   from the piece's midpoint counts, per polygon, the edges it crosses
   (parity gives the near side) and the polygon's own edges lying on the
   piece (which flip parity to the far side);
3. pieces with land on exactly one side are the boundary; they are chained
   into rings, turning as far left as possible where several meet.

Standard library only.
"""
import math
from fractions import Fraction

from .common import BuildError

_ROW = 2048  # index pitch, in doubled input units
_CELL = 2048  # pair-search grid, input units


def _norm(v):
    return v.numerator if isinstance(v, Fraction) and v.denominator == 1 else v


def _orient(a, b, c):
    return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])


def _strictly_between(p, a, b):
    """p is on the line ab: is it strictly inside the segment?"""
    if a[0] != b[0]:
        return min(a[0], b[0]) < p[0] < max(a[0], b[0])
    return min(a[1], b[1]) < p[1] < max(a[1], b[1])


class Polygon:
    """The even-odd area of a set of rings, with ray-crossing counts."""

    def __init__(self, rings):
        self.edges = []
        for ring in rings:
            n = len(ring)
            for i in range(n):
                a, b = ring[i], ring[(i + 1) % n]
                if a != b:
                    self.edges.append((a[0], a[1], b[0], b[1]))
        if not self.edges:
            self.min_x = self.min_y = self.max_x = self.max_y = 0
        else:
            self.min_x = min(min(e[0], e[2]) for e in self.edges)
            self.max_x = max(max(e[0], e[2]) for e in self.edges)
            self.min_y = min(min(e[1], e[3]) for e in self.edges)
            self.max_y = max(max(e[1], e[3]) for e in self.edges)
        self._rows = None
        self._cols = None

    @staticmethod
    def _index(edges, axis):
        """Edges by the rows (axis 1) or columns (axis 0) of doubled
        coordinates they span, half-open, each list sorted by the far end on
        the other axis, descending."""
        other = 1 - axis
        table = {}
        for e in edges:
            lo, hi = sorted((2 * e[axis], 2 * e[axis + 2]))
            if lo == hi:
                continue
            far = 2 * max(e[other], e[other + 2])
            for r in range(lo // _ROW, (hi - 1) // _ROW + 1):
                table.setdefault(r, []).append((far, e))
        for lst in table.values():
            lst.sort(key=lambda t: -t[0])
        return table

    def crossings_x(self, mx2, my2):
        """Edges a ray from the point (mx2, my2)/2 toward +x crosses, with
        the half-open rule; an edge through the point itself is not counted."""
        if my2 < 2 * self.min_y or my2 >= 2 * self.max_y or mx2 >= 2 * self.max_x:
            return 0
        if self._rows is None:
            self._rows = self._index(self.edges, 1)
        n = 0
        for far, (ax, ay, bx, by) in self._rows.get(math.floor(my2) // _ROW, ()):
            if far <= mx2:
                break
            if (2 * ay <= my2) != (2 * by <= my2):
                dy = by - ay
                lhs = (mx2 - 2 * ax) * dy
                rhs = (my2 - 2 * ay) * (bx - ax)
                if (lhs < rhs) if dy > 0 else (lhs > rhs):
                    n += 1
        return n

    def crossings_y(self, mx2, my2):
        """The same for a ray toward +y."""
        if mx2 < 2 * self.min_x or mx2 >= 2 * self.max_x or my2 >= 2 * self.max_y:
            return 0
        if self._cols is None:
            self._cols = self._index(self.edges, 0)
        n = 0
        for far, (ax, ay, bx, by) in self._cols.get(math.floor(mx2) // _ROW, ()):
            if far <= my2:
                break
            if (2 * ax <= mx2) != (2 * bx <= mx2):
                dx = bx - ax
                lhs = (my2 - 2 * ay) * dx
                rhs = (mx2 - 2 * ax) * (by - ay)
                if (lhs < rhs) if dx > 0 else (lhs > rhs):
                    n += 1
        return n

    def contains(self, x, y):
        """Even-odd membership of a point not on the boundary."""
        return self.crossings_x(2 * x, 2 * y) & 1 == 1


def _split_points(cands):
    """For each candidate edge (a, b), the points strictly inside it where
    another candidate crosses or touches it."""
    splits = [set() for _ in cands]
    grid = {}
    for i, (a, b) in enumerate(cands):
        x0, x1 = sorted((a[0], b[0]))
        y0, y1 = sorted((a[1], b[1]))
        for cx in range(x0 // _CELL, x1 // _CELL + 1):
            for cy in range(y0 // _CELL, y1 // _CELL + 1):
                grid.setdefault((cx, cy), []).append(i)
    done = set()
    for members in grid.values():
        m = len(members)
        if m < 2:
            continue
        for u in range(m):
            i = members[u]
            a, b = cands[i]
            for v in range(u + 1, m):
                j = members[v]
                key = (i, j) if i < j else (j, i)
                if key in done:
                    continue
                done.add(key)
                c, d = cands[j]
                if max(a[0], b[0]) < min(c[0], d[0]) or max(c[0], d[0]) < min(a[0], b[0]):
                    continue
                if max(a[1], b[1]) < min(c[1], d[1]) or max(c[1], d[1]) < min(a[1], b[1]):
                    continue
                o1, o2 = _orient(a, b, c), _orient(a, b, d)
                o3, o4 = _orient(c, d, a), _orient(c, d, b)
                if o1 * o2 < 0 and o3 * o4 < 0:
                    t = Fraction(o3, o3 - o4)
                    p = (_norm(a[0] + t * (b[0] - a[0])), _norm(a[1] + t * (b[1] - a[1])))
                    splits[i].add(p)
                    splits[j].add(p)
                    continue
                if o1 == 0 and _strictly_between(c, a, b):
                    splits[i].add(c)
                if o2 == 0 and _strictly_between(d, a, b):
                    splits[i].add(d)
                if o3 == 0 and _strictly_between(a, c, d):
                    splits[j].add(a)
                if o4 == 0 and _strictly_between(b, c, d):
                    splits[j].add(b)
    return splits


def land_rings(box, polygons):
    """The boundary of (box minus the union of `polygons`) as closed rings.

    box:      (min_x, min_y, max_x, max_y), integers.
    polygons: each a list of rings; a ring is a list of (x, y) integer
              points with no closing repeat.
    Returns rings as lists of (x, y) (integers or Fractions), no closing
    repeat, the land on the left (x right, y up: outer rings run
    anticlockwise, holes clockwise).
    """
    min_x, min_y, max_x, max_y = box
    if not (min_x < max_x and min_y < max_y):
        raise BuildError("overlay: empty box")
    frame = Polygon([[(min_x, min_y), (max_x, min_y), (max_x, max_y), (min_x, max_y)]])
    waters = [p for p in (Polygon(rings) for rings in polygons) if p.edges]
    waters = [p for p in waters if not (p.max_x < min_x or p.min_x > max_x or p.max_y < min_y or p.min_y > max_y)]
    polys = [frame] + waters

    # 1. the edges that can touch the box, cut at every crossing and touch
    cands = []
    owner = []
    for pi, p in enumerate(polys):
        for ax, ay, bx, by in p.edges:
            if max(ax, bx) < min_x or min(ax, bx) > max_x or max(ay, by) < min_y or min(ay, by) > max_y:
                continue
            cands.append(((ax, ay), (bx, by)))
            owner.append(pi)
    splits = _split_points(cands)
    pieces = {}
    for i, (a, b) in enumerate(cands):
        pts = [a, b]
        if splits[i]:
            dx, dy = b[0] - a[0], b[1] - a[1]
            inner = sorted(splits[i], key=lambda p: (p[0] - a[0]) * dx + (p[1] - a[1]) * dy)
            pts = [a] + inner + [b]
        for k in range(len(pts) - 1):
            p, q = pts[k], pts[k + 1]
            key = (p, q) if p < q else (q, p)
            counts = pieces.setdefault(key, {})
            counts[owner[i]] = counts.get(owner[i], 0) + 1

    # 2. classify each piece by its two sides
    directed = []
    min_x2, min_y2, max_x2, max_y2 = 2 * min_x, 2 * min_y, 2 * max_x, 2 * max_y
    for (a, b), counts in pieces.items():
        mx2, my2 = _norm(Fraction(a[0]) + b[0]), _norm(Fraction(a[1]) + b[1])
        if mx2 < min_x2 or mx2 > max_x2 or my2 < min_y2 or my2 > max_y2:
            continue
        horizontal = a[1] == b[1]
        near = [False, False]  # [in box, in water] on the ray's side
        far = [False, False]
        for pi, p in enumerate(polys):
            slot = 0 if pi == 0 else 1
            if slot == 1 and near[1] and far[1]:
                break
            c = p.crossings_y(mx2, my2) if horizontal else p.crossings_x(mx2, my2)
            k = counts.get(pi, 0)
            if c & 1:
                near[slot] = True
            if (c + k) & 1:
                far[slot] = True
        land_near = near[0] and not near[1]
        land_far = far[0] and not far[1]
        if land_near == land_far:
            continue
        # the ray's side is +x (or +y for a horizontal piece); put land on the left
        if horizontal:
            lo, hi = (a, b) if a[0] < b[0] else (b, a)
            directed.append((lo, hi) if land_near else (hi, lo))
        else:
            lo, hi = (a, b) if a[1] < b[1] else (b, a)
            directed.append((hi, lo) if land_near else (lo, hi))

    # 3. chain into rings
    directed.sort(key=lambda e: (float(e[0][0]), float(e[0][1]), float(e[1][0]), float(e[1][1])))
    out = {}
    balance = {}
    for i, (a, b) in enumerate(directed):
        out.setdefault(a, []).append(i)
        balance[a] = balance.get(a, 0) + 1
        balance[b] = balance.get(b, 0) - 1
    if any(balance.values()):
        raise BuildError("overlay: the land boundary does not close (a vertex has unequal edges in and out)")
    used = [False] * len(directed)
    rings = []
    for start in range(len(directed)):
        if used[start]:
            continue
        ring = []
        cur = start
        while True:
            used[cur] = True
            a, b = directed[cur]
            ring.append(a)
            if b == directed[start][0]:
                break
            choices = [j for j in out.get(b, ()) if not used[j]]
            if not choices:
                raise BuildError("overlay: the land boundary does not close (a chain ran out)")
            if len(choices) == 1:
                cur = choices[0]
            else:
                back = math.atan2(float(a[1] - b[1]), float(a[0] - b[0]))

                def turn(j):
                    c = directed[j][1]
                    t = (back - math.atan2(float(c[1] - b[1]), float(c[0] - b[0]))) % (2 * math.pi)
                    return t if t > 1e-12 else 2 * math.pi

                cur = min(choices, key=turn)
        rings.append(_drop_collinear(ring))
    return [r for r in rings if len(r) >= 3]


def _drop_collinear(ring):
    """Remove vertices that lie exactly on the straight line between their
    neighbours (pieces of one cut edge)."""
    changed = True
    while changed and len(ring) >= 3:
        changed = False
        n = len(ring)
        keep = []
        for i in range(n):
            a, b, c = ring[i - 1], ring[i], ring[(i + 1) % n]
            if _orient(a, b, c) == 0 and (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]) > 0:
                changed = True
                continue
            keep.append(b)
        ring = keep
    return ring


def even_odd(rings, x, y):
    """Even-odd parity of a point over rings (exact for exact inputs)."""
    inside = False
    for ring in rings:
        n = len(ring)
        for i in range(n):
            ax, ay = ring[i]
            bx, by = ring[(i + 1) % n]
            if (ay <= y) != (by <= y):
                dy = by - ay
                lhs = (x - ax) * dy
                rhs = (y - ay) * (bx - ax)
                if (lhs < rhs) if dy > 0 else (lhs > rhs):
                    inside = not inside
    return inside


def self_test():
    """Synthetic cases with overlaps, shared edges, holes and frame cuts,
    each checked point by point against the definition."""
    def square(x0, y0, x1, y1):
        return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]

    box = (0, 0, 100, 80)
    cases = {
        "disjoint": [[square(10, 10, 30, 30)], [square(50, 40, 70, 60)]],
        "overlapping": [[square(10, 10, 50, 50)], [square(30, 30, 70, 70)]],
        "same polygon twice": [[square(20, 20, 60, 60)], [square(20, 20, 60, 60)], [list(reversed(square(20, 20, 60, 60)))]],
        "shared edge": [[square(10, 10, 40, 40)], [square(40, 10, 70, 40)]],
        "partly shared edge": [[square(10, 10, 40, 40)], [square(40, 20, 70, 60)]],
        "island in water": [[square(10, 10, 90, 70), square(30, 30, 50, 50)]],
        "island covered by another water": [[square(10, 10, 90, 70), square(30, 30, 50, 50)], [square(25, 25, 55, 55)]],
        "across the frame": [[square(-20, -20, 30, 30)], [square(80, 60, 140, 120)], [square(40, -10, 60, 90)]],
        "on the frame": [[square(0, 20, 20, 40)], [square(60, 0, 80, 80)]],
        "touching corner": [[square(10, 10, 30, 30)], [square(30, 30, 50, 50)]],
        "slanted": [[[(5, 5), (95, 15), (60, 75), (20, 40)]], [[(50, 1), (99, 79), (1, 60)]]],
        "nothing": [],
        "all water": [[square(-5, -5, 105, 85)]],
    }
    for name, polygons in cases.items():
        rings = land_rings(box, polygons)
        shapes = [Polygon(r) for r in polygons]
        for i in range(-3, 207, 3):
            for j in range(-3, 167, 2):
                x, y = Fraction(2 * i + 1, 4), Fraction(2 * j + 1, 4)  # never on an integer edge or a diagonal's lattice point
                want = 0 < x < 100 and 0 < y < 80 and not any(s.contains(x, y) for s in shapes)
                # a slanted edge can pass through a quarter point: skip points on a boundary
                if any(_on_boundary(r, x, y) for p in polygons for r in p):
                    continue
                if even_odd(rings, x, y) != want:
                    raise BuildError(f"overlay self-test '{name}' failed at ({x}, {y})")
    return len(cases)


def _on_boundary(ring, x, y):
    n = len(ring)
    for i in range(n):
        a, b = ring[i], ring[(i + 1) % n]
        if _orient(a, b, (x, y)) == 0 and min(a[0], b[0]) <= x <= max(a[0], b[0]) and min(a[1], b[1]) <= y <= max(a[1], b[1]):
            return True
    return False
