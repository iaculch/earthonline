"""A city's land rings from OpenStreetMap water polygons, and a mirror of the
engine's land test to check them with.

Why polygons and not the coastline: inside a harbour OpenStreetMap has no
natural=coastline (in Sydney the coastline way runs straight across the
Heads), so the shore is the edge of the harbour's water polygons.

THE RULE: which water is the sea's
----------------------------------
A closed way or a multipolygon relation is *open water* (cut out of the
land) when it is tagged

    natural=water with water=harbour, water=river or water=canal, or
    natural=water with tidal=yes, or
    natural=bay, or natural=strait.

Every other water feature stays land in this file: natural=water with no
water=* value or with any other value (pond, lake, reservoir, basin,
fountain, reflecting_pool, wastewater, stream, drain, fishpond, ...),
waterway=dock (a graving dock), swimming pools, fountains. Those belong to a
later inland-water layer, as San Francisco keeps them in its lots-and-parks
file. The rule reads tags only: no names, no ids and no size threshold.

Its known limits: a river polygon is open water along its whole length, with
no test of where the tide stops (in the first Sydney extent every river
polygon is an estuary arm of the harbour); and a graving dock is land.

The land is then (box minus the union of the open water), the box being the
city extent grown by the apron on every side (`overlay.land_rings`).
"""
import math

from . import osm, overlay
from .common import BuildError, num

OPEN_WATER_KINDS = ("harbour", "river", "canal")


def is_open_water(tags):
    natural = tags.get("natural")
    if natural in ("bay", "strait"):
        return True
    if natural == "water":
        return tags.get("water") in OPEN_WATER_KINDS or tags.get("tidal") == "yes"
    return False


def _bbox(rings):
    xs = [p[0] for r in rings for p in r]
    ys = [p[1] for r in rings for p in r]
    return (min(xs), min(ys), max(xs), max(ys))


def open_water_polygons(region, box):
    """The open-water features that reach `box`: (polygons, records). Each
    polygon is a list of rings of (lon_e7, lat_e7); each record says which
    OpenStreetMap feature it came from."""
    def reaches(bounds):
        return not (bounds[2] < box[0] or bounds[0] > box[2] or bounds[3] < box[1] or bounds[1] > box[3])

    polygons, records = [], []

    def add(kind, fid, tags, rings):
        polygons.append(rings)
        rec = {"type": kind, "id": fid, "rings": len(rings), "vertices": sum(len(r) for r in rings)}
        for key in ("name", "natural", "water", "tidal"):
            if key in tags:
                rec[key] = tags[key]
        records.append(rec)

    for rid in sorted(region.relations):
        tags, members = region.relations[rid]
        if tags.get("type") not in ("multipolygon", "boundary", None) or not is_open_water(tags):
            continue
        rings, bad = osm.relation_rings(region, rid)
        if bad:
            # an outline the extract holds only part of (cut at the extract's
            # own edge, far away) is no polygon: harmless unless it reaches the box.
            known = [region.nodes[n] for mtype, ref, _role in members if mtype == "way" and ref in region.ways for n in region.ways[ref][0] if n in region.nodes]
            if known and reaches(_bbox([known])):
                raise BuildError(f"open-water relation {rid} ({tags.get('name', 'unnamed')}) reaches the land box but its outline does not close in the extract")
            continue
        if rings and reaches(_bbox(rings)):
            add("relation", rid, tags, rings)
    for wid in sorted(region.ways):
        _refs, tags = region.ways[wid]
        if not is_open_water(tags):
            continue
        ring = osm.way_ring(region, wid)
        if ring is not None and reaches(_bbox([ring])):
            add("way", wid, tags, [ring])
    return polygons, records


def coastline_ways_in(region, box):
    """natural=coastline ways with a node inside `box` (this builder does not
    assemble an open coast; a city extent that meets one must say so)."""
    n = 0
    for _wid, (refs, tags) in region.ways.items():
        if tags.get("natural") != "coastline":
            continue
        for r in refs:
            p = region.nodes.get(r)
            if p is not None and box[0] <= p[0] <= box[2] and box[1] <= p[1] <= box[3]:
                n += 1
                break
    return n


def build(city, region, apron_m):
    """The city's land rings in its metre frame.

    Returns (rings, info): rings are flat [x, z, ...] lists at 0.1 m, each
    closed by repeating its first point as San Francisco's are; info holds
    the features used, counts and the exact shapes for checking."""
    box = city.box_e7(apron_m)
    coast = coastline_ways_in(region, box)
    if coast:
        raise BuildError(f"{coast} natural=coastline ways lie inside the land box: this extent meets the open coast, which this builder does not assemble")
    polygons, records = open_water_polygons(region, box)
    if not polygons:
        raise BuildError("no open-water feature reaches the land box; a city with no shore needs its boundary from another rule")
    exact = overlay.land_rings(box, polygons)
    rings = []
    dropped = 0
    for ring in exact:
        flat = []
        for lon, lat in ring:
            x, z = city.frame.project_e7(lon, lat)
            p = (num(x), num(z))
            if not flat or flat[-1] != p:
                flat.append(p)
        if len(flat) > 1 and flat[0] == flat[-1]:
            flat.pop()
        if len(flat) < 3 or signed_area(flat) == 0:
            dropped += 1
            continue
        flat.append(flat[0])
        rings.append(flat)
    # largest first, then by first point: a stable order
    rings.sort(key=lambda r: (-abs(signed_area(r)), r[0][0], r[0][1], len(r)))
    land_m2 = -sum(signed_area(r) for r in rings)  # z runs south: the frame flips the turn direction
    x0, z0, x1, z1 = city.window_m()
    box_m2 = (x1 - x0 + 2 * apron_m) * (z1 - z0 + 2 * apron_m)
    info = {
        "features": records,
        "rings": len(rings),
        "holes": sum(1 for r in rings if signed_area(r) > 0),
        "vertices": sum(len(r) - 1 for r in rings),
        "droppedAfterRounding": dropped,
        "landKm2": round(land_m2 / 1e6, 3),
        "boxKm2": round(box_m2 / 1e6, 3),
        "exact": (box, polygons),
    }
    return [[v for p in r for v in p] for r in rings], info


def signed_area(points):
    a = 0.0
    n = len(points)
    for i in range(n):
        x0, z0 = points[i]
        x1, z1 = points[(i + 1) % n]
        a += x0 * z1 - x1 * z0
    return a / 2.0


# --------------------------------------------------------------------------
# the engine's land test, mirrored (native/eo-water/src/shoreline.rs)
# --------------------------------------------------------------------------

ROW_PITCH_M = 2.0  # ROW_PITCH_M there


class Oracle:
    """`Oracle::citywide` then `is_land`, line for line: the region is the
    rings' bounding box plus the apron; a query is snapped to the centre of
    its 2 m row; land is an odd number of ring crossings to its left; a
    point outside the region is land."""

    def __init__(self, rings, apron_m):
        xs = [v for r in rings for v in r[0::2]]
        zs = [v for r in rings for v in r[1::2]]
        self.min_x, self.max_x = min(xs) - apron_m, max(xs) + apron_m
        self.min_z, self.max_z = min(zs) - apron_m, max(zs) + apron_m
        self.rings = rings
        self.row_count = max(1, math.ceil((self.max_z - self.min_z) / ROW_PITCH_M))
        self._rows = {}

    def _crossings(self, z):
        out = []
        for ring in self.rings:
            n = len(ring)
            x0, z0 = ring[n - 2], ring[n - 1]
            start = 0
            if abs(x0 - ring[0]) < 1e-9 and abs(z0 - ring[1]) < 1e-9:
                x0, z0 = ring[0], ring[1]
                start = 2
            for i in range(start, n - 1, 2):
                x1, z1 = ring[i], ring[i + 1]
                if (z0 <= z) != (z1 <= z):
                    out.append(x0 + ((z - z0) / (z1 - z0)) * (x1 - x0))
                x0, z0 = x1, z1
        out.sort()
        return out

    def is_land(self, x, z):
        if x < self.min_x or x > self.max_x or z < self.min_z or z > self.max_z:
            return True
        index = math.floor((z - self.min_z) / ROW_PITCH_M)
        if index < 0 or index >= self.row_count:
            return False
        row = self._rows.get(index)
        if row is None:
            row = self._crossings(self.min_z + (index + 0.5) * ROW_PITCH_M)
            self._rows[index] = row
        lo, hi = 0, len(row)
        while lo < hi:
            mid = (lo + hi) // 2
            if row[mid] < x:
                lo = mid + 1
            else:
                hi = mid
        return lo & 1 == 1


def check(city, rings, info, apron_m, samples=20000):
    """Probe the built rings through the mirrored oracle: the named probes of
    the city config, and `samples` fixed pseudo-random points of the extent
    against the exact definition (in the box and in no open-water polygon)."""
    oracle = Oracle(rings, apron_m)
    probes = []
    for p in city.config.get("shorelineProbes", {}).get("points", []):
        x, z = city.frame.project(p["lat"], p["lon"])
        got = oracle.is_land(x, z)
        rec = {"name": p["name"], "lat": p["lat"], "lon": p["lon"], "want": "land" if p["land"] else "water", "got": "land" if got else "water", "ok": got == p["land"]}
        if "addedAfter" in p:
            rec["addedAfter"] = True
        probes.append(rec)
    box, polygons = info["exact"]
    shapes = [overlay.Polygon(r) for r in polygons]
    min_lat, max_lat, min_lon, max_lon = city.extent
    state = 20261124
    mismatches = 0
    land = 0
    for _ in range(samples):
        # a fixed linear congruential sequence: the same points on every run
        state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        u = (state >> 11) / float(1 << 53)
        state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        v = (state >> 11) / float(1 << 53)
        lat = min_lat + u * (max_lat - min_lat)
        lon = min_lon + v * (max_lon - min_lon)
        x, z = city.frame.project(lat, lon)
        # the exact answer at the same point, in 1e-7 degree halves
        px2, py2 = round(lon * 2e7) | 1, round(lat * 2e7) | 1  # odd: never on an integer vertex row
        want = not any(s.crossings_x(px2, py2) & 1 for s in shapes)
        if oracle.is_land(x, z) != want:
            mismatches += 1
        land += want
    return {"probes": probes, "samples": samples, "sampleMismatches": mismatches, "sampleLandShare": round(land / samples, 4)}
