"""Read a regional OpenStreetMap extract (.osm.gz, the XML that osmium
writes: one element per line) and keep what one city box needs.

Two passes over the file, standard library only:

1. ways and relations: every way's node list and tags, every relation's tags
   and members;
2. nodes: the coordinates of every node inside the box, and of every node of
   a way that a water or island feature needs wherever it lies (a harbour's
   outline runs far outside a city window).

Coordinates stay OpenStreetMap's own integers (1e-7 degree), so geometry
built from them is exact. Contributor names, ids, versions and timestamps in
the file are never read.

The result can be cached under the city's git-ignored work folder, keyed by
the extract's digest and the box; the cache is only a faster path to the same
values.
"""
import gzip
import html
import json
import os
import re
from array import array

from .common import BuildError, E7, gzip_bytes, json_bytes, write_atomic

CACHE_VERSION = 2

_ID = re.compile(rb' id="(-?\d+)"')
_LAT = re.compile(rb' lat="(-?[\d.]+)"')
_LON = re.compile(rb' lon="(-?[\d.]+)"')
_TAG = re.compile(rb'<tag k="([^"]*)" v="([^"]*)"')
_ND = re.compile(rb'<nd ref="(-?\d+)"')
_MEM = re.compile(rb'<member type="(\w+)" ref="(-?\d+)" role="([^"]*)"')


def _text(b):
    return html.unescape(b.decode("utf-8"))


def _e7(b):
    """A decimal degree string as an exact 1e-7 degree integer."""
    s = b.decode("ascii")
    neg = s.startswith("-")
    if neg:
        s = s[1:]
    whole, _, frac = s.partition(".")
    if len(frac) > 7:
        raise BuildError(f"coordinate {s} has more than 7 decimals")
    v = int(whole) * E7 + int((frac + "0000000")[:7])
    return -v if neg else v


def is_wide_water(tags):
    """Features whose whole outline is needed wherever it lies: water areas,
    bays, coastline, islands, docks."""
    return (
        tags.get("natural") in ("water", "bay", "coastline", "strait")
        or tags.get("place") in ("island", "islet")
        or tags.get("waterway") in ("riverbank", "dock")
    )


class Region:
    """The part of an extract one box needs.

    nodes:     {node id: (lon_e7, lat_e7)}
    node_tags: {node id: {key: value}} for tagged nodes inside the box
    ways:      {way id: (node id list, {key: value})}
    relations: {relation id: ({key: value}, [(type, ref, role), ...])}
    """

    def __init__(self, box, nodes, node_tags, ways, relations):
        self.box = box
        self.nodes = nodes
        self.node_tags = node_tags
        self.ways = ways
        self.relations = relations

    def way_points(self, way_id):
        """The way's points (lon_e7, lat_e7), or None if a node is unknown."""
        refs = self.ways[way_id][0]
        pts = []
        for n in refs:
            p = self.nodes.get(n)
            if p is None:
                return None
            pts.append(p)
        return pts

    def way_runs(self, way_id):
        """The way's points as runs of consecutive known nodes (a way that
        leaves the box has unknown nodes far outside it)."""
        runs, cur = [], []
        for n in self.ways[way_id][0]:
            p = self.nodes.get(n)
            if p is None:
                if len(cur) > 1:
                    runs.append(cur)
                cur = []
            else:
                cur.append(p)
        if len(cur) > 1:
            runs.append(cur)
        return runs


def read_region(path, box):
    """Parse the extract at `path` for `box` = (min_lon, min_lat, max_lon,
    max_lat) in 1e-7 degree integers."""
    min_lon, min_lat, max_lon, max_lat = box
    way_refs = {}
    way_tags = {}
    rels = {}
    kind = None
    cur = None
    ctags = None
    cmem = None
    # pass 1: ways and relations (the file lists nodes first; skip them fast)
    with gzip.open(path, "rb") as f:
        for line in f:
            s = line.lstrip()
            if kind is None:
                if s.startswith(b"<way"):
                    kind = "w"
                    cur = int(_ID.search(s).group(1))
                    way_refs[cur] = array("q")
                    ctags = {}
                    if s.rstrip().endswith(b"/>"):
                        kind = None
                elif s.startswith(b"<relation"):
                    kind = "r"
                    cur = int(_ID.search(s).group(1))
                    ctags = {}
                    cmem = []
                    if s.rstrip().endswith(b"/>"):
                        kind = None
                continue
            if s.startswith(b"<nd"):
                way_refs[cur].append(int(_ND.search(s).group(1)))
            elif s.startswith(b"<tag"):
                m = _TAG.search(s)
                ctags[_text(m.group(1))] = _text(m.group(2))
            elif s.startswith(b"<member"):
                m = _MEM.search(s)
                cmem.append((m.group(1).decode("ascii"), int(m.group(2)), _text(m.group(3))))
            elif s.startswith(b"</way"):
                if ctags:
                    way_tags[cur] = ctags
                kind = None
            elif s.startswith(b"</relation"):
                rels[cur] = (ctags, cmem)
                kind = None
    if not way_refs:
        raise BuildError(f"{path}: no ways found; not an osmium .osm.gz extract?")

    # nodes needed wherever they are: the outlines of wide water features
    need_any = set()
    for wid, tags in way_tags.items():
        if is_wide_water(tags):
            need_any.update(way_refs[wid])
    for tags, members in rels.values():
        if is_wide_water(tags):
            for mtype, ref, _role in members:
                if mtype == "way" and ref in way_refs:
                    need_any.update(way_refs[ref])

    # pass 2: nodes
    coords = {}
    node_tags = {}
    cur = None
    with gzip.open(path, "rb") as f:
        for line in f:
            s = line.lstrip()
            if s.startswith(b"<node"):
                nid = int(_ID.search(s).group(1))
                lat = _e7(_LAT.search(s).group(1))
                lon = _e7(_LON.search(s).group(1))
                inside = min_lat <= lat <= max_lat and min_lon <= lon <= max_lon
                if inside or nid in need_any:
                    coords[nid] = (lon, lat)
                if inside and not s.rstrip().endswith(b"/>"):
                    cur = nid
                    node_tags[cur] = {}
                else:
                    cur = None
            elif s.startswith(b"<tag"):
                if cur is not None:
                    m = _TAG.search(s)
                    node_tags[cur][_text(m.group(1))] = _text(m.group(2))
            elif s.startswith(b"</node"):
                cur = None
            elif s.startswith(b"<way"):
                break
    if not coords:
        raise BuildError(f"{path}: no node inside the box {box}")

    def in_box(nid):
        p = coords.get(nid)
        return p is not None and min_lon <= p[0] <= max_lon and min_lat <= p[1] <= max_lat

    keep_ways = set()
    for wid, tags in way_tags.items():
        refs = way_refs[wid]
        if any(in_box(n) for n in refs) or (is_wide_water(tags) and all(n in coords for n in refs)):
            keep_ways.add(wid)
    keep_rels = {}
    for rid, (tags, members) in rels.items():
        member_ways = [ref for mtype, ref, _role in members if mtype == "way" and ref in way_refs]
        if is_wide_water(tags) or any(any(in_box(n) for n in way_refs[w]) for w in member_ways):
            keep_rels[rid] = (tags, members)
            keep_ways.update(member_ways)
    ways = {wid: (list(way_refs[wid]), way_tags.get(wid, {})) for wid in keep_ways}
    used = set()
    for refs, _tags in ways.values():
        used.update(n for n in refs if n in coords)
    used.update(node_tags)
    nodes = {n: coords[n] for n in used}
    node_tags = {n: t for n, t in node_tags.items() if t}
    return Region(box, nodes, node_tags, ways, keep_rels)


def _cache_path(city, source_sha256, box):
    key = "{}-{}-{}".format(source_sha256[:16], "_".join(str(v) for v in box), CACHE_VERSION)
    return os.path.join(city.work_dir, f"osm-region-{key}.json.gz")


def load_region(city, path, source_sha256, box, use_cache=True):
    """`read_region`, through the work-folder cache when allowed."""
    cache = _cache_path(city, source_sha256, box)
    if use_cache and os.path.isfile(cache):
        with gzip.open(cache, "rb") as f:
            d = json.load(f)
        if d.get("version") == CACHE_VERSION and d.get("source") == source_sha256 and tuple(d.get("box", ())) == tuple(box):
            return Region(
                tuple(d["box"]),
                {int(k): (v[0], v[1]) for k, v in d["nodes"].items()},
                {int(k): v for k, v in d["nodeTags"].items()},
                {int(k): (v[0], v[1]) for k, v in d["ways"].items()},
                {int(k): (v[0], [tuple(m) for m in v[1]]) for k, v in d["relations"].items()},
            ), True
    region = read_region(path, box)
    if use_cache:
        d = {
            "version": CACHE_VERSION,
            "source": source_sha256,
            "box": list(box),
            "nodes": {str(k): list(v) for k, v in region.nodes.items()},
            "nodeTags": {str(k): v for k, v in region.node_tags.items()},
            "ways": {str(k): [v[0], v[1]] for k, v in region.ways.items()},
            "relations": {str(k): [v[0], [list(m) for m in v[1]]] for k, v in region.relations.items()},
        }
        write_atomic(cache, gzip_bytes(json_bytes(d)))
    return region, False


# --------------------------------------------------------------------------
# multipolygons
# --------------------------------------------------------------------------

def stitch_rings(region, way_ids):
    """Join member ways end to end into closed rings of node ids. Returns
    (rings, open): rings are node id lists without the closing repeat; `open`
    counts the chains that did not close or had unknown ways."""
    segs = []
    missing = 0
    for w in way_ids:
        if w not in region.ways:
            missing += 1
            continue
        refs = region.ways[w][0]
        if len(refs) > 1:
            segs.append(list(refs))
    ends = {}
    for i, s in enumerate(segs):
        ends.setdefault(s[0], []).append(i)
        ends.setdefault(s[-1], []).append(i)
    used = [False] * len(segs)
    rings = []
    open_chains = missing
    for i, s in enumerate(segs):
        if used[i]:
            continue
        used[i] = True
        cur = list(s)
        while cur[0] != cur[-1]:
            nxt = None
            for j in ends.get(cur[-1], ()):
                if not used[j]:
                    nxt = j
                    break
            if nxt is None:
                break
            used[nxt] = True
            t = segs[nxt]
            cur.extend(t[1:] if t[0] == cur[-1] else t[-2::-1])
        if cur[0] == cur[-1] and len(cur) >= 4:
            rings.append(cur[:-1])
        else:
            open_chains += 1
    return rings, open_chains


def _ring_points(region, ring):
    pts = []
    for n in ring:
        p = region.nodes.get(n)
        if p is None:
            return None
        pts.append(p)
    return pts


def relation_rings(region, rel_id):
    """A multipolygon relation's rings as point lists (outer and inner alike:
    the area is their even-odd union, as the multipolygon model defines it).
    Returns (rings, open chains or rings with unknown nodes)."""
    _tags, members = region.relations[rel_id]
    way_ids = [ref for mtype, ref, role in members if mtype == "way" and role in ("outer", "inner", "")]
    rings, bad = stitch_rings(region, way_ids)
    out = []
    for r in rings:
        pts = _ring_points(region, r)
        if pts is None or len(pts) < 3:
            bad += 1
        else:
            out.append(pts)
    return out, bad


def way_ring(region, way_id):
    """A closed way as a ring of points (no closing repeat), else None."""
    refs = region.ways[way_id][0]
    if len(refs) < 4 or refs[0] != refs[-1]:
        return None
    pts = _ring_points(region, refs[:-1])
    return pts if pts is not None and len(pts) >= 3 else None
