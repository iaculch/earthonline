"""Read a window of a tiled, deflate-compressed GeoTIFF with the standard
library only: the layout of the cloud-optimised tiles this pipeline pins
(Copernicus DEM GLO-30: float32 with the floating-point predictor; ESA
WorldCover: uint8, no predictor).

Only what those files use is read: classic (not Big) TIFF, one sample per
pixel, tiles, compression 8 (deflate), predictor 1 or 3, a geographic
ModelPixelScale and ModelTiepoint. Anything else is refused by name, never
guessed. The file is untrusted data: every offset and count is checked
against the file's size before it is used.
"""
import struct
import zlib

from .common import BuildError

_TYPES = {1: "B", 2: "c", 3: "H", 4: "I", 12: "d"}
_MAX_TILE = 4096  # pixels a side
_MAX_INFLATED = _MAX_TILE * _MAX_TILE * 4


class Raster:
    """An open GeoTIFF. `west`/`north` are the outer edge of pixel (0, 0);
    `d_lon`/`d_lat` the pixel size in degrees (both positive; rows run south)."""

    def __init__(self, path):
        self.path = path
        self.f = open(path, "rb")
        self.f.seek(0, 2)
        self.size = self.f.tell()
        head = self._read(0, 8)
        if head[:2] == b"II":
            self.bo = "<"
        elif head[:2] == b"MM":
            self.bo = ">"
        else:
            raise BuildError(f"{path}: not a TIFF")
        if struct.unpack(self.bo + "H", head[2:4])[0] != 42:
            raise BuildError(f"{path}: not a classic TIFF (BigTIFF is not read)")
        tags = self._ifd(struct.unpack(self.bo + "I", head[4:8])[0])

        def one(tag, default=None):
            v = tags.get(tag)
            if v is None:
                if default is None:
                    raise BuildError(f"{path}: TIFF tag {tag} is missing")
                return default
            return v[0]

        self.width, self.height = one(256), one(257)
        self.bits = one(258)
        self.sample_format = one(339, 1)
        self.predictor = one(317, 1)
        self.tile_w, self.tile_h = one(322), one(323)
        if one(259) != 8:
            raise BuildError(f"{path}: compression {one(259)} is not deflate (8)")
        if one(277, 1) != 1:
            raise BuildError(f"{path}: more than one sample per pixel")
        if (self.bits, self.sample_format, self.predictor) not in ((32, 3, 3), (8, 1, 1)):
            raise BuildError(f"{path}: {self.bits}-bit samples of format {self.sample_format} with predictor {self.predictor} are not read")
        if not (0 < self.tile_w <= _MAX_TILE and 0 < self.tile_h <= _MAX_TILE and 0 < self.width <= 1 << 20 and 0 < self.height <= 1 << 20):
            raise BuildError(f"{path}: unreasonable raster or tile size")
        self.offsets, self.counts = tags[324], tags[325]
        self.tiles_x = -(-self.width // self.tile_w)
        self.tiles_y = -(-self.height // self.tile_h)
        if len(self.offsets) != self.tiles_x * self.tiles_y or len(self.counts) != len(self.offsets):
            raise BuildError(f"{path}: tile table does not match the raster size")
        scale, tie = tags.get(33550), tags.get(33922)
        if not scale or not tie or len(tie) != 6 or tie[0] != 0 or tie[1] != 0:
            raise BuildError(f"{path}: no simple ModelPixelScale / ModelTiepoint")
        self.d_lon, self.d_lat = scale[0], scale[1]
        keys = tags.get(34735, ())
        geo = {keys[i]: keys[i + 3] for i in range(4, len(keys) - 3, 4) if keys[i + 1] == 0}
        if geo.get(2048) != 4326:
            raise BuildError(f"{path}: not WGS 84 geographic coordinates (GeographicTypeGeoKey {geo.get(2048)})")
        # RasterType 2: the tiepoint is the centre of pixel (0, 0), else its corner.
        self.pixel_is_point = geo.get(1025) == 2
        half = 0.5 if self.pixel_is_point else 0.0
        self.west = tie[3] - half * self.d_lon
        self.north = tie[4] + half * self.d_lat
        self._cache = {}

    def _read(self, offset, count):
        if offset < 0 or count < 0 or offset + count > self.size:
            raise BuildError(f"{self.path}: a read of {count} bytes at {offset} runs past the file")
        self.f.seek(offset)
        return self.f.read(count)

    def _ifd(self, offset):
        n = struct.unpack(self.bo + "H", self._read(offset, 2))[0]
        tags = {}
        for i in range(n):
            entry = self._read(offset + 2 + 12 * i, 12)
            tag, typ, count = struct.unpack(self.bo + "HHI", entry[:8])
            code = _TYPES.get(typ)
            if code is None or count > 1 << 22:
                continue
            size = struct.calcsize(code) * count
            raw = entry[8:8 + size] if size <= 4 else self._read(struct.unpack(self.bo + "I", entry[8:12])[0], size)
            tags[tag] = struct.unpack(f"{self.bo}{count}{code}", raw)
        return tags

    def _tile(self, tx, ty):
        """The rows of tile (tx, ty) as a list of bytes objects (8-bit) or of
        float tuples (32-bit)."""
        key = (tx, ty)
        if key in self._cache:
            return self._cache[key]
        index = ty * self.tiles_x + tx
        packed = self._read(self.offsets[index], self.counts[index])
        d = zlib.decompressobj()
        data = d.decompress(packed, _MAX_INFLATED)
        if d.unconsumed_tail:
            raise BuildError(f"{self.path}: tile {index} inflates past {_MAX_INFLATED} bytes")
        w, h = self.tile_w, self.tile_h
        bytes_per = self.bits // 8
        if len(data) != w * h * bytes_per:
            raise BuildError(f"{self.path}: tile {index} holds {len(data)} bytes, expected {w * h * bytes_per}")
        rows = []
        if self.bits == 8:
            for r in range(h):
                rows.append(data[r * w:(r + 1) * w])
        else:
            # floating-point predictor: each row is its bytes, most significant
            # byte plane first, differenced along the whole row.
            for r in range(h):
                row = bytearray(data[r * w * 4:(r + 1) * w * 4])
                acc = 0
                for i in range(len(row)):
                    acc = (acc + row[i]) & 255
                    row[i] = acc
                inter = bytearray(w * 4)
                inter[0::4] = row[0:w]
                inter[1::4] = row[w:2 * w]
                inter[2::4] = row[2 * w:3 * w]
                inter[3::4] = row[3 * w:4 * w]
                rows.append(struct.unpack(f">{w}f", inter))
        if len(self._cache) >= 4:
            self._cache.pop(next(iter(self._cache)))
        self._cache[key] = rows
        return rows

    def pixel_range(self, min_lat, max_lat, min_lon, max_lon):
        """(col0, row0, col1, row1), exclusive ends: every pixel whose cell
        meets the box, clipped to the raster."""
        c0 = int((min_lon - self.west) // self.d_lon)
        c1 = int(-(-(max_lon - self.west) // self.d_lon))
        r0 = int((self.north - max_lat) // self.d_lat)
        r1 = int(-(-(self.north - min_lat) // self.d_lat))
        c0, r0 = max(0, c0), max(0, r0)
        c1, r1 = min(self.width, c1), min(self.height, r1)
        if c0 >= c1 or r0 >= r1:
            raise BuildError(f"{self.path}: the box lat {min_lat}..{max_lat}, lon {min_lon}..{max_lon} is outside the raster")
        return c0, r0, c1, r1

    def window(self, c0, r0, c1, r1):
        """Rows r0..r1 of columns c0..c1 (exclusive ends): a list of bytes
        (8-bit) or of float lists (32-bit)."""
        if not (0 <= c0 < c1 <= self.width and 0 <= r0 < r1 <= self.height):
            raise BuildError(f"{self.path}: window {c0},{r0}..{c1},{r1} is outside the raster")
        out = []
        for r in range(r0, r1):
            ty, rr = divmod(r, self.tile_h)
            parts = []
            for tx in range(c0 // self.tile_w, (c1 - 1) // self.tile_w + 1):
                row = self._tile(tx, ty)[rr]
                a = max(c0, tx * self.tile_w) - tx * self.tile_w
                b = min(c1, (tx + 1) * self.tile_w) - tx * self.tile_w
                parts.append(row[a:b])
            if self.bits == 8:
                out.append(b"".join(parts))
            else:
                line = []
                for p in parts:
                    line.extend(p)
                out.append(line)
        return out

    def centre(self, col, row):
        """(lat, lon) of the centre of pixel (col, row)."""
        return (self.north - (row + 0.5) * self.d_lat, self.west + (col + 0.5) * self.d_lon)
