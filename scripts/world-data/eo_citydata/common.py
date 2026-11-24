"""Shared pieces of the city-data builders: the city config and its frame, the
sources lock, deterministic JSON and gzip, digests, downloads and NOTICE files.
"""
import datetime
import gzip
import hashlib
import io
import json
import math
import os
import ssl
import urllib.request

REPO_ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
WORLD_DATA_DIR = os.path.join(REPO_ROOT, "scripts", "world-data")
CITIES_DIR = os.path.join(WORLD_DATA_DIR, "cities")
USER_AGENT = "city-data-fetch/1.0"
AXES = "x east, z south, metres"
E7 = 10_000_000  # OpenStreetMap's coordinate unit: 1e-7 degree


class BuildError(Exception):
    """A refusal with a message for the person running the build."""


def rel(path):
    """A path from the repository root, forward slashes."""
    return os.path.relpath(path, REPO_ROOT).replace(os.sep, "/")


# --------------------------------------------------------------------------
# city config and frame
# --------------------------------------------------------------------------

class Frame:
    """The city's local metre frame: equirectangular about the centre, x east,
    z south (the convention of every city file; `eo_data::Frame` in Rust)."""

    def __init__(self, lat, lon, m_per_deg_lat, m_per_deg_lon_equator):
        self.lat = lat
        self.lon = lon
        self.m_lat = m_per_deg_lat
        self.m_lon = m_per_deg_lon_equator * math.cos(math.radians(lat))

    def project(self, lat, lon):
        return ((lon - self.lon) * self.m_lon, -(lat - self.lat) * self.m_lat)

    def project_e7(self, lon_e7, lat_e7):
        """From 1e-7 degree values (ints or exact fractions)."""
        return ((float(lon_e7) / E7 - self.lon) * self.m_lon, -(float(lat_e7) / E7 - self.lat) * self.m_lat)

    def unproject(self, x, z):
        return (self.lat - z / self.m_lat, self.lon + x / self.m_lon)

    def meta(self):
        return {
            "center": {"lat": self.lat, "lon": self.lon},
            "projection": {"metersPerDegreeLat": self.m_lat, "metersPerDegreeLon": self.m_lon, "axes": AXES},
        }


class City:
    """One city's tracked config (scripts/world-data/cities/<id>.json)."""

    def __init__(self, city_id):
        if not city_id or any(not (c.islower() or c.isdigit() or c == "-") or not c.isascii() for c in city_id):
            raise BuildError(f'city id "{city_id}" may hold only lowercase letters, digits and hyphens')
        self.id = city_id
        self.config_path = os.path.join(CITIES_DIR, f"{city_id}.json")
        self.lock_path = os.path.join(CITIES_DIR, f"{city_id}.sources.lock.json")
        if not os.path.isfile(self.config_path):
            raise BuildError(f"no city config {rel(self.config_path)}")
        with open(self.config_path, encoding="utf-8") as f:
            self.config = json.load(f)
        if self.config.get("id") != city_id:
            raise BuildError(f"{rel(self.config_path)}: id is not \"{city_id}\"")
        c, p = self.config["centre"], self.config["projection"]
        if p.get("kind") != "equirectangular" or p.get("axes") != AXES:
            raise BuildError(f"{rel(self.config_path)}: only an equirectangular frame with axes '{AXES}' is built")
        self.frame = Frame(c["lat"], c["lon"], p["metersPerDegreeLat"], p["metersPerDegreeLonAtEquator"])
        e = self.config["extent"]
        self.extent = (e["minLat"], e["maxLat"], e["minLon"], e["maxLon"])
        if not (e["minLat"] < c["lat"] < e["maxLat"] and e["minLon"] < c["lon"] < e["maxLon"]):
            raise BuildError(f"{rel(self.config_path)}: the centre is outside the extent")
        self.name = self.config["name"]
        self.data_dir = os.path.join(REPO_ROOT, "public", "data", city_id)
        self.raw_dir = os.path.join(REPO_ROOT, "external", "world-data", city_id, "raw")
        self.work_dir = os.path.join(REPO_ROOT, "external", "world-data", city_id, "work")

    def file(self, kind):
        """public/data/<id>/<id>-<kind>: the pattern the engine's city seam resolves."""
        return os.path.join(self.data_dir, f"{self.id}-{kind}")

    def window_m(self):
        """The extent in the frame: (min_x, min_z, max_x, max_z)."""
        min_lat, max_lat, min_lon, max_lon = self.extent
        x0, z1 = self.frame.project(min_lat, min_lon)
        x1, z0 = self.frame.project(max_lat, max_lon)
        return (x0, z0, x1, z1)

    def box_e7(self, margin_m=0.0):
        """The extent grown by `margin_m` on every side, as 1e-7 degree
        integers (min_lon, min_lat, max_lon, max_lat)."""
        min_lat, max_lat, min_lon, max_lon = self.extent
        d_lat = margin_m / self.frame.m_lat
        d_lon = margin_m / self.frame.m_lon
        return (
            round((min_lon - d_lon) * E7),
            round((min_lat - d_lat) * E7),
            round((max_lon + d_lon) * E7),
            round((max_lat + d_lat) * E7),
        )


# --------------------------------------------------------------------------
# digests, deterministic JSON and gzip
# --------------------------------------------------------------------------

def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def num(v, places=1):
    """A coordinate at `places` decimals, an int where it is whole (as the
    city files write them: 12 and not 12.0; never -0)."""
    r = round(v, places)
    i = int(r)
    return i if r == i else r


def json_bytes(obj):
    """Canonical JSON: sorted keys, no spaces, UTF-8, no NaN."""
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")


def gzip_bytes(data):
    """gzip with no name and no time in the header, so the same input gives
    the same bytes on the same zlib."""
    buf = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", compresslevel=9, fileobj=buf, mtime=0) as g:
        g.write(data)
    return buf.getvalue()


def write_atomic(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "wb") as f:
        f.write(data)
    os.replace(tmp, path)


def write_json_gz(path, obj):
    """Write canonical JSON gzipped; returns (sha256 of the file, sha256 of
    the JSON inside it, bytes of the file, bytes of the JSON)."""
    raw = json_bytes(obj)
    packed = gzip_bytes(raw)
    write_atomic(path, packed)
    return {"sha256": sha256_bytes(packed), "jsonSha256": sha256_bytes(raw), "bytes": len(packed), "jsonBytes": len(raw)}


# --------------------------------------------------------------------------
# the sources lock
# --------------------------------------------------------------------------

LOCK_FIELDS = ("url", "file", "bytes", "sha256", "retrieved")


def load_lock(city):
    if not os.path.isfile(city.lock_path):
        raise BuildError(f"no sources lock {rel(city.lock_path)}")
    with open(city.lock_path, encoding="utf-8") as f:
        lock = json.load(f)
    if lock.get("city") != city.id:
        raise BuildError(f"{rel(city.lock_path)}: city is not \"{city.id}\"")
    return lock


def save_lock(city, lock):
    text = json.dumps(lock, indent=2, sort_keys=True, ensure_ascii=False) + "\n"
    write_atomic(city.lock_path, text.encode("utf-8"))


def source_path(city, entry):
    """Where a locked raw input lives: under the city's raw folder, never above it."""
    name = entry["file"]
    path = os.path.normpath(os.path.join(city.raw_dir, name))
    if os.path.isabs(name) or not path.startswith(city.raw_dir + os.sep):
        raise BuildError(f"sources lock: \"{name}\" is not a path inside {rel(city.raw_dir)}")
    return path


def verify_source(city, lock, source_id):
    """The locked raw input `source_id`, checked byte for byte against the
    lock. Returns (path, entry). A missing or different file is a refusal."""
    entry = lock.get("sources", {}).get(source_id)
    if entry is None:
        raise BuildError(f"{rel(city.lock_path)} has no source \"{source_id}\"")
    for field in LOCK_FIELDS:
        if not entry.get(field):
            raise BuildError(f"{rel(city.lock_path)}: source \"{source_id}\" has no {field}; pin it with fetch-sources.py --pin {source_id}")
    path = source_path(city, entry)
    fetch = f"python3 -I scripts/world-data/fetch-sources.py --city {city.id}"
    if not os.path.isfile(path):
        raise BuildError(f"raw input {rel(path)} is missing; run: {fetch}")
    size = os.path.getsize(path)
    if size != entry["bytes"]:
        raise BuildError(f"raw input {rel(path)} is {size} bytes, the lock pins {entry['bytes']}: not the pinned file (see the city's README, 'Re-pinning')")
    digest = sha256_file(path)
    if digest != entry["sha256"]:
        raise BuildError(f"raw input {rel(path)} has sha256 {digest}, the lock pins {entry['sha256']}: not the pinned file (see the city's README, 'Re-pinning')")
    return path, entry


def today_utc():
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")


def download(url, dest):
    """Fetch `url` to `dest` (through a .part file), TLS verified against the
    default trust store (SSL_CERT_FILE names a bundle where Python has none).
    Returns (bytes, sha256, Last-Modified header or '')."""
    if not url.startswith("https://"):
        raise BuildError(f"refusing a download that is not https: {url}")
    os.makedirs(os.path.dirname(dest), exist_ok=True)
    part = dest + ".part"
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    ctx = ssl.create_default_context()
    h = hashlib.sha256()
    size = 0
    with urllib.request.urlopen(req, context=ctx, timeout=120) as resp, open(part, "wb") as out:
        modified = resp.headers.get("Last-Modified", "")
        for block in iter(lambda: resp.read(1 << 20), b""):
            out.write(block)
            h.update(block)
            size += len(block)
    os.replace(part, dest)
    return size, h.hexdigest(), modified


def head(url):
    """(Content-Length or None, Last-Modified or '') of `url`, one HEAD request."""
    if not url.startswith("https://"):
        raise BuildError(f"refusing a request that is not https: {url}")
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT}, method="HEAD")
    with urllib.request.urlopen(req, context=ssl.create_default_context(), timeout=60) as resp:
        length = resp.headers.get("Content-Length")
        return (int(length) if length and length.isdigit() else None, resp.headers.get("Last-Modified", ""))


# --------------------------------------------------------------------------
# NOTICE files
# --------------------------------------------------------------------------

def notice_text(title, sources, produced_by, outputs, paragraphs):
    """A `<file>.NOTICE.txt` in the form the San Francisco files use.

    sources: dicts with name, url, retrieved, licence, licenceUrl,
             attribution, sha256, bytes and optional `lines` (extra text).
    outputs: (label, sha256) pairs.
    """
    lines = [title, ""]
    for s in sources:
        lines.append(f"Source:        {s['name']}")
        lines.append(f"Source file:   {s['url']}")
        lines.append(f"Retrieved:     {s['retrieved']}")
        lines.append(f"Source sha256: {s['sha256']} ({s['bytes']} bytes)")
        lines.append(f"Licence:       {s['licence']}, {s['licenceUrl']}")
        lines.append(f"Attribution:   {s['attribution']}")
        for extra in s.get("lines", []):
            lines.append(extra)
        lines.append("")
    lines.append(f"Produced by:   {produced_by}")
    for label, digest in outputs:
        lines.append(f"{label + ':':<14} {digest}")
    for p in paragraphs:
        lines.append("")
        lines.extend(p.split("\n"))
    return "\n".join(lines) + "\n"
