"""A city's elevation grid (the engine's `EOEL` container) and land-cover
raster (`LCOV`), built from pinned rasters with the standard library only.

Elevation, in short (the NOTICE written beside the file says it in full):

- The grid is the extent plus a margin, in whole cells of the city frame. A
  cell is land or water by the engine's own shoreline rule applied to the
  city file's land rings at the cell's centre (`shoreline.Oracle`), so the
  grid and the rings never disagree about a cell.
- Land cells take their height from a surface model (Copernicus GLO-30: it
  includes buildings and trees). `ground_from_surface` turns that surface
  into an estimate of the ground under it; the estimate is poor under tall
  buildings and the builder says how poor.
- Water cells take a seabed depth from a bathymetry grid, read only where
  that grid is itself below the water.

Nothing here reads a clock, a random source or the environment: the same
inputs give the same bytes.
"""
import math
import struct
import zipfile
from array import array

from . import areas, buildings
from .common import AXES, BuildError, json_bytes

ELEVATION_VERSION = "eo-elevation-grid-v2"  # ELEVATION_GRID_VERSION, native/eo-data/src/lib.rs
BUILDER_VERSION = "terrain-v1"
NODATA = -32768
LAND_COVER_MAGIC = 0x564F434C  # 'LCOV', LAND_COVER_MAGIC in native/eo-data/src/lib.rs
LAND_COVER_VERSION = 1

# ---- the ground estimate's assumptions (all of them this builder's own) ----
SUB = 2                  # building sub-cells per grid cell, each way (4 m at an 8 m cell)
STOREY_M = 3.2           # a storey, as `resolve_height` in native/eo-data/src/lib.rs takes it
SURFACE_SIGMA_M = 2.0    # the surface model on open ground: GLO-30 states < 4 m (90 %) absolute vertical accuracy
ROOF_SIGMA = 0.6         # doubt added per metre of mean roof height removed from a pixel
TREE_CANOPY_M = 10.0     # what closed tree cover is taken to add to the radar surface
TREE_SIGMA = 0.5         # doubt added per metre of canopy removed
WATER_SIGMA_M = 6.0      # doubt added for a pixel by its water share (a shore pixel is part quay, part cliff, part sea)
SMOOTH = 0.02            # membrane weight between neighbouring pixels (1 / m2, as 1 / sigma^2)
BOUND_SLACK_M = 1.0      # how far the ground may stand above the surface model before it is pulled under
LAND_FLOOR_M = 1.0       # no land cell lower than this above the datum (a harbour's edge stands above the tide)
SEABED_MAX_M = -0.5      # no water cell shallower than this
OPEN_SIGMA_M = 3.0       # a pixel with no more doubt than this is open ground: it is believed as it stands
ROBUST_M = 5.0           # a built or wooded pixel this far above the ground so far counts half; further, less (1 / (1 + (d / ROBUST_M)^2))
ROBUST_ROUNDS = 8
SOLVE_PLAN = ((4, 900), (2, 400), (1, 160))  # (coarsening, sweeps), coarse to fine
ROBUST_PLAN = ((4, 300), (2, 150), (1, 80))
BOUND_ROUNDS = 2
BOUND_SWEEPS = 80
SOR = 1.7


class Grid:
    """The elevation grid's lattice in the city frame: cell (i, j) has its
    centre at origin + (i + 0.5, j + 0.5) * cell."""

    def __init__(self, city):
        t = city.config.get("terrain")
        if not t:
            raise BuildError(f"city \"{city.id}\" has no `terrain` block in its config")
        self.cell = float(t["cellM"])
        margin = float(t["marginM"])
        x0, z0, x1, z1 = city.window_m()
        c = self.cell
        # whole cells inside the extent plus the margin
        self.origin_x = math.ceil((x0 - margin) / c) * c
        self.origin_z = math.ceil((z0 - margin) / c) * c
        self.width = int(math.floor((x1 + margin) / c) - self.origin_x / c)
        self.height = int(math.floor((z1 + margin) / c) - self.origin_z / c)
        if not (0 < self.width <= 8192 and 0 < self.height <= 8192):
            raise BuildError("the elevation grid's size is unreasonable")
        self.margin = margin

    def x(self, i):
        return self.origin_x + (i + 0.5) * self.cell

    def z(self, j):
        return self.origin_z + (j + 0.5) * self.cell

    def lat_lon_box(self, frame, pad_deg=0.0):
        """(min_lat, max_lat, min_lon, max_lon) of the grid's outer edge."""
        lat_n, lon_w = frame.unproject(self.origin_x, self.origin_z)
        lat_s, lon_e = frame.unproject(self.origin_x + self.width * self.cell, self.origin_z + self.height * self.cell)
        return (lat_s - pad_deg, lat_n + pad_deg, lon_w - pad_deg, lon_e + pad_deg)


def land_mask(grid, oracle):
    """bytearray, 1 where the cell's centre is land by the engine's rule."""
    mask = bytearray(grid.width * grid.height)
    for j in range(grid.height):
        z = grid.z(j)
        row = j * grid.width
        for i in range(grid.width):
            if oracle.is_land(grid.x(i), z):
                mask[row + i] = 1
    return mask


# --------------------------------------------------------------------------
# buildings as a roof-height raster
# --------------------------------------------------------------------------

def _default_levels(area):
    """`default_levels` in native/eo-data/src/lib.rs."""
    if area > 2600.0:
        return 8.0
    if area > 1200.0:
        return 5.0
    if area > 450.0:
        return 3.0
    return 2.0


def roof_height(tags, area, is_outline):
    """The height the ground estimate assumes for a building or a part: its
    `height` tag, else its levels, else (an outline only) the loader's own
    default for its area. None for a part that states neither."""
    h = buildings.metres(tags.get("height"))
    if h is not None:
        return h
    levels = buildings.number(tags.get("building:levels"))
    if levels is not None and levels > 0.0:
        return levels * STOREY_M
    return _default_levels(area) * STOREY_M if is_outline else None


def roof_raster(grid, city, region):
    """array('H') of roof heights in decimetres on the sub-cell lattice
    (0: no building), the highest of every outline and part over a
    sub-cell's centre; and counts for the report."""
    sub = grid.cell / SUB
    w, h = grid.width * SUB, grid.height * SUB
    roof = array("H", bytes(2 * w * h))
    outlines, _ = areas.features(city, region, buildings.is_building)
    parts, _ = areas.features(city, region, lambda t: buildings.is_part(t) and not buildings.is_building(t))
    used = 0
    for feats, is_outline in ((outlines, True), (parts, False)):
        for f in feats:
            for outer, holes in f.polygons:
                height = roof_height(f.tags, areas.area_of(outer), is_outline)
                if height is None:
                    continue
                value = max(1, min(65535, int(round(height * 10.0))))
                if _fill(roof, w, h, grid.origin_x, grid.origin_z, sub, [outer] + list(holes), value):
                    used += 1
    return roof, {"outlines": len(outlines), "parts": len(parts), "polygonsRasterised": used, "subCellM": sub}


def _fill(raster, w, h, ox, oz, s, rings, value):
    """Raise to `value` every sub-cell whose centre is inside the polygon
    (even-odd over its rings). True if any sub-cell was inside."""
    z_lo = min(p[1] for r in rings for p in r)
    z_hi = max(p[1] for r in rings for p in r)
    j0 = max(0, int(math.ceil((z_lo - oz) / s - 0.5)))
    j1 = min(h - 1, int(math.floor((z_hi - oz) / s - 0.5)))
    hit = False
    for j in range(j0, j1 + 1):
        zc = oz + (j + 0.5) * s
        xs = []
        for ring in rings:
            n = len(ring)
            x0, z0 = ring[n - 1]
            for k in range(n):
                x1, z1 = ring[k]
                if (z0 <= zc) != (z1 <= zc):
                    xs.append(x0 + (zc - z0) / (z1 - z0) * (x1 - x0))
                x0, z0 = x1, z1
        xs.sort()
        row = j * w
        for k in range(0, len(xs) - 1, 2):
            i0 = max(0, int(math.ceil((xs[k] - ox) / s - 0.5)))
            i1 = min(w - 1, int(math.floor((xs[k + 1] - ox) / s - 0.5)))
            for i in range(i0, i1 + 1):
                if raster[row + i] < value:
                    raster[row + i] = value
                hit = True
    return hit


# --------------------------------------------------------------------------
# the ground under a surface model
# --------------------------------------------------------------------------

class Lattice:
    """The surface model's pixels over the grid: `cols` x `rows` nodes at
    pixel centres, row 0 north."""

    def __init__(self, raster, grid, frame):
        box = grid.lat_lon_box(frame, pad_deg=2.0 * max(raster.d_lon, raster.d_lat))
        self.c0, self.r0, c1, r1 = raster.pixel_range(*box)
        self.cols, self.rows = c1 - self.c0, r1 - self.r0
        self.raster = raster
        rows = raster.window(self.c0, self.r0, c1, r1)
        self.surface = [v for row in rows for v in row]
        if any(not math.isfinite(v) or v < -500.0 or v > 9000.0 for v in self.surface):
            raise BuildError("the surface model has no-data or absurd heights over the grid; this builder fills none")
        self.frame = frame
        self.grid = grid

    def col_of_x(self, x):
        lon = self.frame.lon + x / self.frame.m_lon
        return int((lon - self.raster.west) // self.raster.d_lon) - self.c0

    def row_of_z(self, z):
        lat = self.frame.lat - z / self.frame.m_lat
        return int((self.raster.north - lat) // self.raster.d_lat) - self.r0

    def fx(self, x):
        """Fractional column of x among the node centres."""
        lon = self.frame.lon + x / self.frame.m_lon
        return (lon - self.raster.west) / self.raster.d_lon - 0.5 - self.c0

    def fz(self, z):
        lat = self.frame.lat - z / self.frame.m_lat
        return (self.raster.north - lat) / self.raster.d_lat - 0.5 - self.r0


def _blur(values, cols, rows):
    """(1 2 1) x (1 2 1) / 16, edges repeated: a pixel's value answers for
    more ground than its own cell."""
    tmp = [0.0] * (cols * rows)
    for r in range(rows):
        base = r * cols
        for c in range(cols):
            a = values[base + (c - 1 if c > 0 else c)]
            b = values[base + (c + 1 if c < cols - 1 else c)]
            tmp[base + c] = a + 2.0 * values[base + c] + b
    out = [0.0] * (cols * rows)
    for r in range(rows):
        up = (r - 1 if r > 0 else r) * cols
        dn = (r + 1 if r < rows - 1 else r) * cols
        base = r * cols
        for c in range(cols):
            out[base + c] = (tmp[up + c] + 2.0 * tmp[base + c] + tmp[dn + c]) / 16.0
    return out


def _relax(g, e, w, valid, cols, rows, sweeps):
    """Successive over-relaxation of: minimise sum w (g - e)^2 + SMOOTH sum
    over neighbouring valid nodes of (g - g')^2. Returns the largest change
    of the last sweep."""
    last = 0.0
    for sweep in range(sweeps):
        last = 0.0
        for r in range(rows):
            base = r * cols
            for c in range(cols):
                p = base + c
                if not valid[p]:
                    continue
                s = 0.0
                k = 0
                if c > 0 and valid[p - 1]:
                    s += g[p - 1]
                    k += 1
                if c < cols - 1 and valid[p + 1]:
                    s += g[p + 1]
                    k += 1
                if r > 0 and valid[p - cols]:
                    s += g[p - cols]
                    k += 1
                if r < rows - 1 and valid[p + cols]:
                    s += g[p + cols]
                    k += 1
                den = w[p] + SMOOTH * k
                if den <= 0.0:
                    continue
                d = SOR * ((w[p] * e[p] + SMOOTH * s) / den - g[p])
                g[p] += d
                if d < 0.0:
                    d = -d
                if d > last:
                    last = d
    return last


def _solve(e, w, valid, cols, rows, plan, start, residuals):
    """`_relax` coarse to fine over `plan`. `start` is a first guess on the
    full lattice, or None for the weighted mean of the estimates."""
    g, prev = None, None
    for f, sweeps in plan:
        if f == 1:
            le, lw, lv, lc, lr = e, w, valid, cols, rows
        else:
            le, lw, lv, lc, lr = _coarsen(e, w, valid, cols, rows, f)
        if g is not None:
            pc, pf = prev
            lg = [g[(r * f // pf) * pc + c * f // pf] for r in range(lr) for c in range(lc)]
        elif start is None:
            mean = sum(lw[q] * le[q] for q in range(lc * lr)) / sum(lw)
            lg = [mean] * (lc * lr)
        elif f == 1:
            lg = list(start)
        else:
            ones = [1.0 if valid[p] else 0.0 for p in range(cols * rows)]
            lg, _w, _v, _c, _r = _coarsen(start, ones, valid, cols, rows, f)
        residuals.append(round(_relax(lg, le, lw, lv, lc, lr, sweeps), 5))
        g, prev = lg, (lc, f)
    return g


def _coarsen(e, w, valid, cols, rows, f):
    cc, cr = -(-cols // f), -(-rows // f)
    ce, cw, cv = [0.0] * (cc * cr), [0.0] * (cc * cr), bytearray(cc * cr)
    for r in range(rows):
        for c in range(cols):
            p = r * cols + c
            if valid[p]:
                q = (r // f) * cc + c // f
                cv[q] = 1
                cw[q] += w[p]
                ce[q] += w[p] * e[p]
    for q in range(cc * cr):
        if cw[q] > 0.0:
            ce[q] /= cw[q]
    return ce, cw, cv, cc, cr


def ground_from_surface(lattice, grid, land, roof, tree_at):
    """An estimate of the ground at every lattice node that has land.

    Per pixel, from the sub-cells whose centres fall in it (then blurred over
    its neighbours): the share that is water, the mean roof height over its
    land, the share of its land under tree cover. The surface model is read
    as  surface = ground + mean roof + canopy x tree share; that gives a
    ground estimate and, from how much was removed and how much of the pixel
    is water, a doubt. A pixel the surface model holds at exactly zero is its
    own flattened water and gives no estimate, whatever the rings say.

    The mapped roof heights understate a city centre badly (most towers carry
    no height), so a built pixel's estimate can stand tens of metres above
    the ground. The ground is therefore found from below: first the
    smoothest surface through the open pixels alone; then, round by round,
    every other pixel is let in by its doubt and by how far its estimate
    stands above the ground so far (a little: a rise in the ground; a lot: a
    building); last, the ground is pulled under the surface model wherever it
    stands more than BOUND_SLACK_M above it.

    Returns (ground list with None off the land, report dict, per-pixel
    fields: the model's terms, for the report)."""
    cols, rows = lattice.cols, lattice.rows
    n = cols * rows
    count, water, roofsum, trees = [0.0] * n, [0.0] * n, [0.0] * n, [0.0] * n
    sub = grid.cell / SUB
    sw = grid.width * SUB
    col_of = [lattice.col_of_x(grid.origin_x + (i + 0.5) * sub) for i in range(sw)]
    for j in range(grid.height * SUB):
        z = grid.origin_z + (j + 0.5) * sub
        r = lattice.row_of_z(z)
        if not 0 <= r < rows:
            raise BuildError("the surface-model window does not cover the grid")
        cell_row = (j // SUB) * grid.width
        roof_row = j * sw
        base = r * cols
        for i in range(sw):
            p = base + col_of[i]
            count[p] += 1.0
            if not land[cell_row + i // SUB]:
                water[p] += 1.0
                continue
            v = roof[roof_row + i]
            if v:
                roofsum[p] += v / 10.0
            if tree_at is not None and tree_at(i // SUB, j // SUB):
                trees[p] += 1.0
    has_land = bytearray(1 if count[p] > water[p] else 0 for p in range(n))
    count, water, roofsum, trees = (_blur(v, cols, rows) for v in (count, water, roofsum, trees))

    e, w, top = [0.0] * n, [0.0] * n, [None] * n
    fields = {"meanRoof": [0.0] * n, "canopy": [0.0] * n, "landShare": [0.0] * n}
    observed = 0
    flattened = 0
    for p in range(n):
        if not has_land[p] or count[p] <= 0.0:
            continue
        surface = lattice.surface[p]
        if surface == 0.0:
            # the surface model's own water: it flattens what it takes for
            # water to exactly zero, wharves and reclaimed land included
            flattened += 1
            continue
        land_n = count[p] - water[p]
        share = land_n / count[p]
        mean_roof = roofsum[p] / land_n
        canopy = TREE_CANOPY_M * trees[p] / land_n
        sigma = SURFACE_SIGMA_M + ROOF_SIGMA * mean_roof + TREE_SIGMA * canopy + WATER_SIGMA_M * (1.0 - share)
        # more roof and canopy than there is surface: the land is still land
        e[p] = max(surface - mean_roof - canopy, LAND_FLOOR_M)
        w[p] = 1.0 / (sigma * sigma)
        top[p] = surface
        fields["meanRoof"][p], fields["canopy"][p], fields["landShare"][p] = mean_roof, canopy, share
        observed += 1
    if observed == 0:
        raise BuildError("no surface-model pixel over land: nothing to build the ground from")

    # 1. the ground that the open pixels alone give, carried smoothly across the rest
    sigma = [1.0 / math.sqrt(w[p]) if w[p] > 0.0 else None for p in range(n)]
    is_open = bytearray(1 if s is not None and s <= OPEN_SIGMA_M else 0 for s in sigma)
    if not any(is_open):
        raise BuildError("no surface-model pixel is open ground: nothing to start the ground from")
    residuals = []
    g = _solve(e, [w[p] if is_open[p] else 0.0 for p in range(n)], has_land, cols, rows, SOLVE_PLAN, None, residuals)
    # 2. let the other pixels in, each by how far it stands above the ground
    #    so far: a pixel a little above it is a rise in the ground, a pixel far
    #    above it is a building the roof heights did not account for
    used = w
    for _ in range(ROBUST_ROUNDS):
        used = list(w)
        for p in range(n):
            if w[p] > 0.0 and not is_open[p] and e[p] > g[p]:
                r = (e[p] - g[p]) / ROBUST_M
                used[p] = w[p] / (1.0 + r * r)
        g = _solve(e, used, has_land, cols, rows, ROBUST_PLAN, g, residuals)
    # 3. nowhere above the surface itself
    e, w = list(e), used
    pulled = []
    for _ in range(BOUND_ROUNDS):
        k = 0
        for p in range(n):
            if top[p] is not None and g[p] > top[p] + BOUND_SLACK_M:
                e[p] = top[p]
                w[p] = max(w[p], 1.0 / (SURFACE_SIGMA_M * SURFACE_SIGMA_M))
                k += 1
        pulled.append(k)
        if k:
            residuals.append(round(_relax(g, e, w, has_land, cols, rows, BOUND_SWEEPS), 5))
    set_aside = sum(1 for p in range(n) if sigma[p] is not None and not is_open[p] and used[p] < 0.5 / (sigma[p] * sigma[p]))
    out = [g[p] if has_land[p] else None for p in range(n)]
    report = {
        "pixels": n,
        "pixelsWithLand": sum(has_land),
        "pixelsWithAnEstimate": observed,
        "pixelsFlattenedToZeroBySurfaceModel": flattened,
        "pixelsOpen": sum(is_open),
        "pixelsSetAsideAsBuildings": set_aside,
        "pulledUnderTheSurface": pulled,
        "lastSweepLargestChangeM": residuals,
    }
    fields["sigma"], fields["used"], fields["estimate"], fields["surface"] = sigma, used, e, top
    return out, report, fields


def _fill_none(values, cols, rows):
    """Give every None node the mean of its filled neighbours, ring by ring."""
    values = list(values)
    todo = [p for p in range(cols * rows) if values[p] is None]
    while todo:
        new = {}
        for p in todo:
            r, c = divmod(p, cols)
            s, k = 0.0, 0
            for dr in (-1, 0, 1):
                for dc in (-1, 0, 1):
                    rr, cc = r + dr, c + dc
                    if (dr or dc) and 0 <= rr < rows and 0 <= cc < cols and values[rr * cols + cc] is not None:
                        s += values[rr * cols + cc]
                        k += 1
            if k:
                new[p] = s / k
        if not new:
            raise BuildError("a raster to fill has no value at all")
        for p, v in new.items():
            values[p] = v
        todo = [p for p in todo if p not in new]
    return values


def sample_lattice(lattice, values, grid, mask):
    """Bilinear heights at the centres of the grid's `mask` cells, from node
    values (None nodes filled from their neighbours first)."""
    cols, rows = lattice.cols, lattice.rows
    filled = _fill_none(values, cols, rows)
    out = [None] * (grid.width * grid.height)
    fxs = [lattice.fx(grid.x(i)) for i in range(grid.width)]
    for j in range(grid.height):
        fz = lattice.fz(grid.z(j))
        r0 = min(max(int(math.floor(fz)), 0), rows - 2)
        tz = min(max(fz - r0, 0.0), 1.0)
        a, b = r0 * cols, (r0 + 1) * cols
        row = j * grid.width
        for i in range(grid.width):
            if not mask[row + i]:
                continue
            fx = fxs[i]
            c0 = min(max(int(math.floor(fx)), 0), cols - 2)
            tx = min(max(fx - c0, 0.0), 1.0)
            top = filled[a + c0] * (1.0 - tx) + filled[a + c0 + 1] * tx
            bot = filled[b + c0] * (1.0 - tx) + filled[b + c0 + 1] * tx
            out[row + i] = top * (1.0 - tz) + bot * tz
    return out


# --------------------------------------------------------------------------
# an ESRI ASCII grid in geographic coordinates, inside a zip
# --------------------------------------------------------------------------

class AsciiGrid:
    """The rows of an ESRI ASCII grid that cover a latitude range; the rest
    of the file is passed over. Values are metres; `nodata` cells are None."""

    def __init__(self, zip_path, member, min_lat, max_lat, min_lon, max_lon):
        with zipfile.ZipFile(zip_path) as z:
            names = z.namelist()
            if member not in names:
                raise BuildError(f"{zip_path}: no member {member}")
            with z.open(member) as f:
                head = {}
                for _ in range(6):
                    parts = f.readline(200).split()
                    if len(parts) != 2:
                        raise BuildError(f"{member}: not an ESRI ASCII grid header")
                    head[parts[0].decode("ascii", "replace").lower()] = float(parts[1])
                try:
                    ncols, nrows = int(head["ncols"]), int(head["nrows"])
                    self.d = head["cellsize"]
                    self.west, south, nodata = head["xllcorner"], head["yllcorner"], head["nodata_value"]
                except KeyError as k:
                    raise BuildError(f"{member}: header has no {k}") from None
                if not (0 < ncols <= 20000 and 0 < nrows <= 20000 and 0.0 < self.d < 1.0):
                    raise BuildError(f"{member}: unreasonable grid size")
                north = south + nrows * self.d
                r0 = max(0, int((north - max_lat) // self.d))
                r1 = min(nrows, int(-(-(north - min_lat) // self.d)))
                c0 = max(0, int((min_lon - self.west) // self.d))
                c1 = min(ncols, int(-(-(max_lon - self.west) // self.d)))
                if r0 >= r1 or c0 >= c1:
                    raise BuildError(f"{member}: the grid does not cover the city")
                self.rows = []
                limit = ncols * 24 + 64
                for r in range(r1):
                    line = f.readline(limit)
                    if not line.endswith(b"\n") and r < nrows - 1:
                        raise BuildError(f"{member}: row {r} is longer than a row of {ncols} values can be")
                    if r < r0:
                        continue
                    tokens = line.split()
                    if len(tokens) != ncols:
                        raise BuildError(f"{member}: row {r} has {len(tokens)} values, expected {ncols}")
                    vals = [float(t) for t in tokens[c0:c1]]
                    self.rows.append([None if v == nodata or not math.isfinite(v) else v for v in vals])
        self.north = north - r0 * self.d
        self.west += c0 * self.d
        self.ncols, self.nrows = c1 - c0, r1 - r0

    def bilinear(self, lat, lon, keep):
        """The bilinear value at a point from the up-to-four cells around it
        that `keep` accepts (weights renormalised); None if none does."""
        fx = (lon - self.west) / self.d - 0.5
        fz = (self.north - lat) / self.d - 0.5
        c0, r0 = int(math.floor(fx)), int(math.floor(fz))
        tx, tz = fx - c0, fz - r0
        acc, wsum = 0.0, 0.0
        for rr, wz in ((r0, 1.0 - tz), (r0 + 1, tz)):
            if not 0 <= rr < self.nrows:
                continue
            row = self.rows[rr]
            for cc, wx in ((c0, 1.0 - tx), (c0 + 1, tx)):
                if 0 <= cc < self.ncols:
                    v = row[cc]
                    if v is not None and keep(v):
                        acc += v * wx * wz
                        wsum += wx * wz
        return acc / wsum if wsum > 1e-9 else None


def seabed(grid, frame, land, bathy):
    """Seabed heights (metres, negative) at the centres of the water cells:
    the bathymetry where it is itself below SEABED_MAX_M, the rest filled
    from the nearest cells that are. Returns (list, report)."""
    n = grid.width * grid.height
    out = [None] * n
    lons = [frame.lon + grid.x(i) / frame.m_lon for i in range(grid.width)]
    direct = 0
    water = 0
    for j in range(grid.height):
        lat = frame.lat - grid.z(j) / frame.m_lat
        row = j * grid.width
        for i in range(grid.width):
            if land[row + i]:
                continue
            water += 1
            v = bathy.bilinear(lat, lons[i], lambda d: d <= SEABED_MAX_M)
            if v is not None:
                out[row + i] = v
                direct += 1
    if water and not direct:
        raise BuildError("the bathymetry is below the water in no water cell of the grid")
    filled = 0
    todo = [p for p in range(n) if not land[p] and out[p] is None]
    w, h = grid.width, grid.height
    rounds = 0
    while todo:
        rounds += 1
        new = {}
        for p in todo:
            j, i = divmod(p, w)
            s, k = 0.0, 0
            for dj in (-1, 0, 1):
                for di in (-1, 0, 1):
                    jj, ii = j + dj, i + di
                    if (dj or di) and 0 <= jj < h and 0 <= ii < w:
                        v = out[jj * w + ii]
                        if v is not None and not land[jj * w + ii]:
                            s += v
                            k += 1
            if k:
                new[p] = s / k
        if not new:
            # water with no path over water to any sounded cell (a pond the rings call sea)
            for p in todo:
                new[p] = SEABED_MAX_M
        for p, v in new.items():
            out[p] = v
        filled += len(new)
        todo = [p for p in todo if p not in new]
    for p in range(n):
        if out[p] is not None and out[p] > SEABED_MAX_M:
            out[p] = SEABED_MAX_M
    return out, {"waterCells": water, "fromTheBathymetry": direct, "filledFromNeighbours": filled, "fillRings": rounds}


# --------------------------------------------------------------------------
# the containers
# --------------------------------------------------------------------------

def _plane(values_cm, width, height):
    """One int16 plane: each row the differences along it, a no-data cell
    written as NODATA and passed over (`ElevationGrid::decode`)."""
    out = array("h")
    for j in range(height):
        prev = 0
        for i in range(width):
            v = values_cm[j * width + i]
            if v is None:
                out.append(NODATA)
                continue
            d = v - prev
            if not -32767 <= d <= 32767:
                raise BuildError(f"a height step of {d} cm does not fit the container")
            out.append(d)
            prev = v
    if out.itemsize != 2:
        raise BuildError("this Python's array('h') is not 16 bits")
    import sys
    if sys.byteorder != "little":
        out.byteswap()
    return out.tobytes()


def to_cm(values):
    return [None if v is None else int(round(v * 100.0)) for v in values]


def encode_elevation(header, ground_cm, seabed_cm, width, height):
    """`EOEL`, the header's length, the JSON header, the ground plane, the
    seabed plane (the engine's names for them are lidar and topobathy)."""
    for v in seabed_cm:
        if v is not None and not -32767 <= v <= 32767:
            raise BuildError("a seabed height does not fit 16 bits")
    head = json_bytes(header)
    return b"EOEL" + struct.pack("<I", len(head)) + head + _plane(ground_cm, width, height) + _plane(seabed_cm, width, height)


def decode_elevation(data):
    """The inverse, as `ElevationGrid::decode` reads it: (header, ground cm
    list, seabed cm list) with None for no data. Used to check what was written."""
    import json
    if data[:4] != b"EOEL":
        raise BuildError("not an EOEL container")
    n = struct.unpack("<I", data[4:8])[0]
    header = json.loads(data[8:8 + n])
    w, h = header["width"], header["height"]
    body = data[8 + n:]
    if len(body) != w * h * 4:
        raise BuildError("EOEL body has the wrong size")
    planes = []
    for k in range(2):
        raw = struct.unpack(f"<{w * h}h", body[k * w * h * 2:(k + 1) * w * h * 2])
        vals = [None] * (w * h)
        for j in range(h):
            prev = 0
            for i in range(w):
                d = raw[j * w + i]
                if d == NODATA:
                    continue
                prev += d
                vals[j * w + i] = prev
        planes.append(vals)
    return header, planes[0], planes[1]


def sample_surveyed(header, ground_cm, seabed_cm, x, z):
    """`ElevationGrid::sample_surveyed` in metres above the datum, for a
    point whose four neighbours are all land or all water; None otherwise or
    off the grid. Enough for the spot heights."""
    w, h, c = header["width"], header["height"], header["cellSize"]
    ox, oz = header["originX"], header["originZ"]
    if not (ox <= x <= ox + w * c and oz <= z <= oz + h * c):
        return None
    fx, fz = (x - ox) / c - 0.5, (z - oz) / c - 0.5
    x0, z0 = int(math.floor(fx)), int(math.floor(fz))
    tx, tz = fx - x0, fz - z0
    x1, z1 = min(x0 + 1, w - 1), min(z0 + 1, h - 1)
    x0, z0 = max(x0, 0), max(z0, 0)
    idx = (z0 * w + x0, z0 * w + x1, z1 * w + x0, z1 * w + x1)
    ws = ((1 - tx) * (1 - tz), tx * (1 - tz), (1 - tx) * tz, tx * tz)
    for plane in (ground_cm, seabed_cm):
        vals = [plane[i] for i in idx]
        if all(v is not None for v in vals):
            return sum(v * wt for v, wt in zip(vals, ws)) / 100.0
    return None


def elevation_header(city, grid, extra):
    header = {
        "version": ELEVATION_VERSION,
        "builder": BUILDER_VERSION,
        "city": city.id,
        "originX": grid.origin_x,
        "originZ": grid.origin_z,
        "cellSize": grid.cell,
        "width": grid.width,
        "height": grid.height,
        "nodata": NODATA,
        "sampling": "cell-centre; runtime samples bilinearly between cell centres",
        "encoding": "two int16-le planes (ground, then seabed), centimetres above the vertical datum, row delta-coded, -32768 = no data",
        "planes": ["lidar", "topobathy"],
        "planeNote": "The engine's names for the two planes. Here the first is the ground of every land cell (no lidar is in it) and the second the seabed of every water cell; each cell has exactly one.",
    }
    header.update(city.frame.meta())
    assert header["projection"]["axes"] == AXES
    header.update(extra)
    return header


def encode_land_cover(width, height, west, north, d_lon, d_lat, classes):
    """`LCOV`: eight uint32 [magic, version, width, height, 0, 0, 0, 0],
    four float64 [west, north, dLon, dLat], then the class bytes, row 0 north
    (`LandCover::decode`)."""
    if len(classes) != width * height:
        raise BuildError("land cover: class bytes do not match the size")
    return struct.pack("<8I", LAND_COVER_MAGIC, LAND_COVER_VERSION, width, height, 0, 0, 0, 0) + struct.pack("<4d", west, north, d_lon, d_lat) + bytes(classes)


class LandCoverWindow:
    """The land-cover raster's pixels over a lat/lon box, unchanged."""

    def __init__(self, raster, box):
        self.c0, self.r0, c1, r1 = raster.pixel_range(*box)
        self.width, self.height = c1 - self.c0, r1 - self.r0
        self.classes = b"".join(raster.window(self.c0, self.r0, c1, r1))
        # the outer edge of the window's first pixel, from whole pixel counts
        self.west = raster.west + self.c0 * raster.d_lon
        self.north = raster.north - self.r0 * raster.d_lat
        self.d_lon, self.d_lat = raster.d_lon, raster.d_lat

    def class_of(self, lat, lon):
        """The class of the pixel holding a point; 0 off the window."""
        c = int((lon - self.west) // self.d_lon)
        r = int((self.north - lat) // self.d_lat)
        if 0 <= c < self.width and 0 <= r < self.height:
            return self.classes[r * self.width + c]
        return 0
