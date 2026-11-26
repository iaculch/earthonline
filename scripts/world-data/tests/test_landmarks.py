"""Tests of the landmark and structure builder (eo_citydata/landmarks.py,
build-landmarks.py).

    python3 -I -m unittest discover -s scripts/world-data/tests -v

The unit tests run on made-up geometry. `TrackedFiles` reads the two
tracked Sydney files and the tracked inputs they were built from, and needs
nothing else. `CommandLine` builds the files again and needs the pinned
extract (or the city builder's cached region of it) under external/; it is
skipped where neither is there. Nothing here writes outside a temporary
folder.
"""
import collections
import gzip
import importlib.util
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tokenize
import types
import unittest

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
WORLD_DATA = os.path.dirname(HERE)
sys.path.insert(0, WORLD_DATA)

from eo_citydata import areas, common, landmarks, streets, terrain  # noqa: E402

REPO = common.REPO_ROOT
BUILDER_FILES = (os.path.join(WORLD_DATA, "eo_citydata", "landmarks.py"), os.path.join(WORLD_DATA, "build-landmarks.py"))
# The same structural integers the street builder is held to
# (tests/test_streets.py): none, one, a pair, three, and 10/100/1000 for a unit.
STRUCTURAL_INTEGERS = {"0", "1", "2", "3", "10", "100", "1000"}
# Where a number may stand in landmark-rules.json. None of them is a dimension.
NUMBER_PATHS = {("elements",), ("steps",), ("tolerances",), ("decimals",), ("mirrors",), ("typed",), ("gate",)}
# How a constant of a formula may say where it comes from.
ORIGINS = ("OpenStreetMap tag", "OpenStreetMap tags", "OpenStreetMap way", "OpenStreetMap ways", "cleared measurement", "table id", "table ids", "structural integer",
           "see ", "engine option ", "city builder's storey rule")
CITY = "sydney"


def read_gz(path):
    with gzip.open(path, "rb") as f:
        return json.load(f)


def data(kind):
    return os.path.join(REPO, "public", "data", CITY, f"{CITY}-{kind}")


class Base(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rules = landmarks.Rules()
        cls.srules = streets.Rules()

    def table(self):
        return streets.Table(os.path.join(REPO, self.rules.doc["standardsTable"]["file"]))


def way(way_id, points, **over):
    w = {"way": str(way_id), "name": f"Road {way_id}", "highway": "motorway", "oneway": 1, "lanes": 2, "maxspeed": "", "sep": True, "width": None,
         "sidewalk": {"left": None, "right": None}, "parking": {}, "parkingInferred": {}, "cycle": {}, "polylines": [points], "bridge": True, "tunnel": False,
         "layer": "1", "junction": "", "tags": {}}
    w.update(over)
    return w


class NoLiteral(Base):
    def test_the_builder_holds_no_number_but_structure(self):
        """No float and no integer but a few structural ones in the
        builder's Python: a height, a width, a step or a tolerance has to
        come from a tag, the grid, the table or the rules file."""
        for path in BUILDER_FILES:
            with open(path, "rb") as f:
                for tok in tokenize.tokenize(f.readline):
                    if tok.type == tokenize.NUMBER:
                        self.assertIn(tok.string, STRUCTURAL_INTEGERS, f"{os.path.relpath(path, REPO)}:{tok.start[0]}: the number {tok.string}")

    def test_every_number_of_the_rules_file_is_under_a_path_that_holds_no_dimension(self):
        def numbers(node, path):
            if isinstance(node, dict):
                for k, v in node.items():
                    yield from numbers(v, path + (k,))
            elif isinstance(node, list):
                for v in node:
                    yield from numbers(v, path)
            elif isinstance(node, (int, float)) and not isinstance(node, bool):
                yield path
        for path in numbers(self.rules.doc, ()):
            self.assertTrue(any(path[:len(a)] == a for a in NUMBER_PATHS), f"a number at {'.'.join(path)}")

    def test_every_constant_of_every_formula_names_its_origin(self):
        names = set()
        for d in self.rules.doc["dimensions"]:
            self.assertNotIn(d["name"], names)
            names.add(d["name"])
            self.assertTrue(d["formula"] and d["tier"] and d["constants"], d["name"])
            self.assertIsNone(re.search(r"\d+\.\d", d["formula"]), f"{d['name']}: a figure typed into a formula")
            for c in d["constants"]:
                self.assertTrue(c["origin"].startswith(ORIGINS), f"{d['name']}: {c['what']} comes from '{c['origin']}'")
                if c["origin"].startswith("see "):
                    self.assertIn(c["origin"][len("see "):], {x["name"] for x in self.rules.doc["dimensions"]})
        for wanted in ("bridge.deckTop", "bridge.pylonTower", "bridge.pylonBase", "bridge.archTopChord", "bridge.archLowerChord", "operaHouse.podiumTop",
                       "operaHouse.ringRise", "quay.crest", "quay.foot", "quay.pierDeck"):
            self.assertIn(wanted, names)

    def test_every_table_id_of_the_rules_is_in_the_table_the_street_builder_reads(self):
        table = self.table()
        for key, ref in self.rules.ids.items():
            if isinstance(ref, dict):
                self.assertGreater(table.value(ref), 0, key)
        self.assertEqual(self.rules.doc["standardsTable"]["file"], self.srules.doc["standardsTable"]["file"])
        self.assertEqual(self.rules.options_file, self.srules.options_file)
        self.assertEqual(self.rules.node_snap, self.srules.node_snap)

    def test_the_typed_box_says_it_is_typed_and_when(self):
        for name, box in self.rules.typed.items():
            self.assertRegex(box["typed"], r"^\d{4}-\d{2}-\d{2}$", name)
            self.assertIn("TYPED BY HAND", box["note"], name)

    def test_the_mirrors_are_what_the_mirrored_code_holds(self):
        spec = importlib.util.spec_from_file_location("build_city", os.path.join(WORLD_DATA, "build-city.py"))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        self.assertEqual(self.rules.mirrors["nodeMarginM"], module.NODE_MARGIN_M)
        with open(os.path.join(REPO, "native", "eo-data", "src", "lib.rs"), encoding="utf-8") as f:
            body = f.read()
        sampler = body[body.index("pub fn sample_surveyed"):]
        sampler = sampler[:sampler.index("\n    }\n")]
        floors = set(re.findall(r"wsum > ([0-9.e-]+)", sampler))
        self.assertEqual(floors, {"1e-6"})
        self.assertEqual(self.rules.mirrors["sampleWeightFloor"], float(floors.pop()))

    def test_the_road_lift_is_read_from_the_engines_options(self):
        with open(os.path.join(REPO, self.rules.options_file), encoding="utf-8") as f:
            self.assertEqual(self.rules.road_lift, json.load(f)["options"]["roadLift"])


class Geometry(Base):
    def test_the_majorant_is_the_lowest_concave_line_over_its_floors(self):
        floors = [(0, 10), (10, 10), (20, 30), (30, 12), (40, 31), (60, 5), (60, 7)]
        hull = landmarks.majorant(floors)
        self.assertEqual(hull, [(0, 10), (20, 30), (40, 31), (60, 7)])
        for s, floor in floors:
            self.assertGreaterEqual(landmarks.on_hull(hull, s) + 1e-12, floor)
        slopes = [(b[1] - a[1]) / (b[0] - a[0]) for a, b in zip(hull, hull[1:])]
        self.assertEqual(slopes, sorted(slopes, reverse=True))
        # lowest: every vertex of the hull is one of the floors.
        self.assertTrue(set(hull) <= set(floors))
        self.assertEqual(landmarks.on_hull(hull, 30), 30.5)

    def test_a_deck_table_that_sags_or_dips_under_a_floor_is_refused(self):
        slack = 2 * self.rules.tol["concaveM"]
        good = [(0, 10), (20, 30), (40, 31), (60, 7)]
        landmarks.check_deck_table(good, [(0, 10), (30, 30.5), (60, 7)], slack)
        with self.assertRaises(common.BuildError):
            landmarks.check_deck_table([(0, 10), (20, 12), (40, 31), (60, 7)], [], slack)
        with self.assertRaises(common.BuildError):
            landmarks.check_deck_table(good, [(30, 30.6)], slack)

    def test_a_written_height_is_never_under_its_floor(self):
        for v in (48.1716, 37.2069999, 5, 12.0004):
            self.assertGreaterEqual(self.rules.up(v), v - 1e-9)
            self.assertLess(self.rules.up(v) - v, 0.001 + 1e-9)
        self.assertEqual(self.rules.up(5), 5)

    def test_a_parabola_passes_through_its_three_points(self):
        f = landmarks.parabola([(0, 64), (280, 141), (560, 64)])
        for x, y in ((0, 64), (280, 141), (560, 64)):
            self.assertAlmostEqual(f(x), y)
        self.assertLess(f(140), 141)
        self.assertGreater(f(140), 64)

    def test_projection_gives_station_and_side(self):
        line = [(0, 0), (100, 0), (100, 50)]
        cum = landmarks.arc(line)
        self.assertEqual(cum, [0, 100, 150])
        s, off = landmarks.project(line, cum, (40, 3))
        self.assertEqual((s, off), (40, 3))  # z south: +z is to the right of travel east
        s, off = landmarks.project(line, cum, (97, 20))
        self.assertEqual((s, off), (120, 3))
        self.assertEqual(landmarks.point_at(line, cum, 120), (100, 20))
        stations = [s for s, _ in landmarks.sampled(line, 30)]
        self.assertEqual(stations[0], 0)
        self.assertEqual(stations[-1], 150)
        self.assertIn(100, stations)
        self.assertTrue(all(b - a <= 30 for a, b in zip(stations, stations[1:])))

    def test_a_ring_that_crosses_itself_is_not_simple(self):
        self.assertTrue(landmarks.is_simple([(0, 0), (10, 0), (10, 10), (0, 10)]))
        self.assertFalse(landmarks.is_simple([(0, 0), (10, 10), (10, 0), (0, 10)]))


class PylonBase(Base):
    def test_a_base_less_the_corridor_is_the_two_pieces_outside_the_band(self):
        ring = [(-30, 0), (30, 0), (30, 20), (-30, 20)]
        origin, normal = (0, 0), (1, 0)  # the axis runs along z; offsets across it are x
        lo, hi = -22, 24
        left = landmarks.clip(ring, (origin[0] + normal[0] * lo, 0), normal, -1)
        right = landmarks.clip(ring, (origin[0] + normal[0] * hi, 0), normal, 1)
        self.assertEqual(areas.area_of(left), 8 * 20)
        self.assertEqual(areas.area_of(right), 6 * 20)
        lateral = lambda p: p[0]  # noqa: E731
        self.assertFalse(landmarks.corridor_overlap([left, right], lateral, lo, hi, 0.01))
        # a piece that reaches into the band is seen, and so is the whole ring.
        self.assertTrue(landmarks.corridor_overlap([[(-30, 0), (-21, 0), (-21, 20), (-30, 20)]], lateral, lo, hi, 0.01))
        self.assertTrue(landmarks.corridor_overlap([ring], lateral, lo, hi, 0.01))
        # a band wider than the ring leaves nothing.
        self.assertEqual(landmarks.clip(ring, (-40, 0), normal, -1), [])


class Swept(Base):
    def index(self, rings):
        idx = areas.Index(self.rules.steps["indexCellM"])
        for i, ring in enumerate(rings):
            idx.add(ring, str(i))
        return idx

    def test_a_deck_is_tested_at_its_swept_width_not_at_its_centreline(self):
        building = [(0, 4), (100, 4), (100, 30), (0, 30)]
        w = way(1, [0, 0, 100, 0])
        idx = self.index([building])
        # the centreline is 4 m clear of the outline: a half width of 3 m misses it, one of 5 m is inside it all along.
        self.assertEqual(landmarks.swept_share(w, 3, idx, self.rules.steps["sweepM"]), (0, []))
        self.assertEqual(landmarks.swept_share(w, 5, idx, self.rules.steps["sweepM"]), (1, ["0"]))
        half = landmarks.swept_share(way(2, [-100, 0, 100, 0]), 5, idx, self.rules.steps["sweepM"])
        self.assertAlmostEqual(half[0], 0.5)

    def test_an_outline_lower_than_the_clearance_or_a_station_is_no_obstacle(self):
        ground = types.SimpleNamespace(storey=3.2)
        square = [0, 0, 10, 0, 10, 10, 0, 10]
        station = self.rules.elements["stationRecords"][0]
        city_file = {"detailBuildings": [
            {"id": 1, "points": square}, {"id": 2, "points": square, "levels": 1}, {"id": 3, "points": square, "height": 30}, {"id": 4, "points": square, "layer": "-1"},
            {"id": station, "points": square, "levels": 4, "layer": "1"}, {"id": 6, "points": square, "levels": 2}]}
        idx, counts = landmarks.obstacle_index(city_file, self.rules, self.table(), ground)
        self.assertEqual(sorted(idx.holding(5, 5)), ["1", "3", "6"])
        self.assertEqual(counts, {"below ground or degenerate (not counted)": 1, "lower than the local vertical clearance (not counted)": 1, "obstacles": 3,
                                  "station records (not counted)": 1})


class Partition(Base):
    def run_partition(self, ways, reasons=None, drawn=(), carried=(), buildings=()):
        idx = areas.Index(self.rules.steps["indexCellM"])
        for i, ring in enumerate(buildings):
            idx.add(ring, f"b{i}")
        source = {"city": "testville", "ways": ways, "signals": [], "unnamed": "", "crossings": [], "crossingNodes": [], "buildings": [], "adapter": {"shape": "test"}}
        window = (-1000, -1000, 1000, 1000)
        return landmarks.partition(source, reasons or {}, set(drawn), window, set(carried), self.srules, self.rules, self.table(), idx)

    def test_every_rule_takes_its_way_in_order_and_the_counts_add_up(self):
        street = way(10, [0, 0, 0, -50], bridge=False, sep=False, highway="residential", oneway=0, lanes=None)
        ways = [
            street,
            way(1, [0, 0, 100, 0]),                                  # kept: meets the drawn street at (0, 0)
            way(2, [100, 0, 200, 0], tunnel=True, bridge=False),     # a tunnel
            way(3, [100, 0, 100, 80], highway="service", oneway=0),  # a service bridge
            way(4, [900, 0, 1000, 0]),                               # a vertex on the extent
            way(5, [0, 0, -100, 0]),                                 # through the building
            way(6, [500, 500, 600, 500]),                            # reaches nothing
            way(7, [400, 400, 500, 500], tunnel=True, bridge=False, highway="footway"),  # not a vehicle way: not counted at all
        ]
        kept, report = self.run_partition(ways, drawn={"10"}, buildings=[[(-100, -20), (0, -20), (0, 20), (-100, 20)]])
        self.assertEqual([w["way"] for w in kept], ["1"])
        self.assertTrue(all(w["sep"] for w in kept))
        self.assertEqual(report["structureWays"]["ways"], 6)
        self.assertEqual([(u["rule"], u["ids"]) for u in report["leftOut"]],
                         [("tunnel-undrawn", ["2"]), ("service-structure", ["3"]), ("cut-by-extent", ["4"]), ("through-a-building", ["5"]), ("unconnected-after-pruning", ["6"])])
        self.assertEqual(report["kept"]["ways"] + sum(u["ways"] for u in report["leftOut"]), report["structureWays"]["ways"])
        self.assertAlmostEqual(report["kept"]["metres"] + sum(u["metres"] for u in report["leftOut"]), report["structureWays"]["metres"])
        self.assertEqual([u["rule"] for u in report["leftOut"]], self.rules.partition["order"])
        self.assertEqual(report["deadEnds"], {"dead ends at a way that is left out or undrawn": 1, "meet a drawn street": 1})

    def test_a_group_the_bridge_carries_is_kept_though_no_street_leads_onto_it(self):
        kept, report = self.run_partition([way(1, [0, 0, 100, 0]), way(2, [100, 0, 200, 0])], carried={"2"})
        self.assertEqual([w["way"] for w in kept], ["1", "2"])
        kept, report = self.run_partition([way(1, [0, 0, 100, 0]), way(2, [100, 0, 200, 0])])
        self.assertEqual(kept, [])
        self.assertEqual(report["leftOut"][-1]["ways"], 2)

    def test_an_at_grade_piece_is_kept_only_with_a_kept_bridge(self):
        street = way(10, [0, 0, 0, -50], bridge=False, sep=False, highway="residential", oneway=0, lanes=None)
        piece = dict(bridge=False, sep=False, layer="")
        ways = [street, way(1, [0, 0, 100, 0]), way(20, [100, 0, 150, 0], **piece), way(21, [150, 0, 180, 0], **piece), way(22, [700, 0, 750, 0], **piece)]
        reasons = {"20": "structure-only", "21": "structure-only", "22": "structure-only"}
        kept, report = self.run_partition(ways, reasons=reasons, drawn={"10"})
        self.assertEqual([w["way"] for w in kept], ["1", "20", "21"])
        self.assertEqual(report["structureOnly"]["leftOutIds"], ["22"])
        self.assertEqual(report["structureOnly"]["leftOut"], {"joined to no kept bridge": 1})
        # they are not bridge or tunnel ways: the partition's own count does not hold them.
        self.assertEqual(report["structureWays"]["ways"], 1)

    def test_kept_ways_become_separated_segments_with_ids_of_their_own(self):
        kept, _ = self.run_partition([way(1, [0, 0, 100, 0, 200, 0]), way(2, [50, -50, 50, 50], layer="2")], carried={"1", "2"})
        source = {"city": "testville", "ways": kept, "signals": [], "unnamed": "", "crossings": [], "crossingNodes": [], "buildings": [], "adapter": {"shape": "test"}}
        contract, _ = landmarks.structures_contract(kept, source, self.srules, self.table(), "testville")
        self.assertEqual([s["id"] for s in contract["segments"]], ["testville-structure-0", "testville-structure-1", "testville-structure-2"])
        self.assertTrue(all(s["sep"] == 1 and s["ped"] == 0 for s in contract["segments"]))
        # two decks that cross with no shared vertex are not cut into each other: they are on different levels.
        self.assertEqual(sorted(s["k"] for s in contract["segments"]), ["sf-street-1:0", "sf-street-1:1", "sf-street-2:0"])
        self.assertEqual(contract["intersections"], [])


def fake_region(relations=None, ways=None):
    return types.SimpleNamespace(relations=relations or {}, ways=ways or {})


class FlatGround:
    """A ground of one height, for the rules that stand on it."""
    storey = 3.0
    datum = "test"

    def __init__(self, height=1.0):
        self.height = height
        self.samples = {}

    def at(self, point, rules):
        p = rules.xz(point)
        self.samples[p] = self.height
        return p, self.height


class OperaHouse(Base):
    def build(self, parts, relations, ways=None, level="2"):
        el = self.rules.elements
        relations = dict(relations)
        relations[el["operaUpperPodiumRelation"]] = ({"level": level}, [])
        of = f"r{el['operaHouseRelation']}"
        city_file = {"detailBuildings": [{"id": of, "name": "Hall", "points": [0, 0, 100, 0, 100, 100, 0, 100], "levels": 5}],
                     "buildingParts": [dict(p, of=of) for p in parts]}
        return landmarks.opera_house(fake_region(relations, ways), city_file, FlatGround(1.0), self.srules, self.rules)

    def test_each_roof_shape_has_its_rule_and_a_ring_with_none_is_left_out(self):
        barrel = [0, 0, 20, 0, 20, 8, 0, 8]          # 20 long, 8 across: a half barrel rises 4
        cap = [40, 0, 46, 0, 46, 8, 40, 8]           # circumradius 5
        arc = [60, 0, 70, 0, 70, 6, 60, 6]           # circular: as round, 3
        bare = [80, 0, 90, 0, 90, 6, 80, 6]
        parts = [{"id": "r1-1", "relation": 1, "roofShape": "round", "points": barrel}, {"id": "r2-1", "relation": 2, "roofShape": "spherical", "points": cap},
                 {"id": "r3-1", "relation": 3, "roofShape": "circular", "points": arc}, {"id": 4, "points": bare}, {"id": "r5-1", "relation": 5, "roofShape": "gabled", "points": bare}]
        relations = {1: ({"layer": "3"}, []), 2: ({"layer": "3"}, []), 3: ({"layer": "3"}, []), 5: ({"layer": "3"}, [])}
        doc, report = self.build(parts, relations, ways={4: ([], {"layer": "2"})})
        rings = {r["id"]: r for r in doc["rings"]}
        self.assertEqual(doc["podium"]["top"], 7)  # ground 1 + level 2 x storey 3
        self.assertEqual((rings["r1-1"]["base"], rings["r1-1"]["rise"], rings["r1-1"]["top"]), (7, 4, 11))
        self.assertEqual(rings["r2-1"]["rise"], 5)
        self.assertEqual(rings["r3-1"]["rise"], 3)
        self.assertEqual(rings["4"]["leftOut"], "no roof:shape tag and no height tag")
        self.assertEqual(rings["r5-1"]["leftOut"], "a roof:shape with no rule (gabled)")
        self.assertEqual(report["byRoofShape"], {"None": 1, "circular": 1, "gabled": 1, "round": 1, "spherical": 1})
        self.assertEqual(report["drawnByRoofShape"], {"circular": 1, "round": 1, "spherical": 1})
        self.assertEqual(sum(report["byRoofShape"].values()), len(doc["rings"]))
        self.assertEqual(sum(report["drawnByRoofShape"].values()) + sum(report["leftOut"].values()), len(doc["rings"]))

    def test_rings_that_share_a_vertex_are_one_group_and_a_higher_tier_stands_on_the_one_below(self):
        low = [0, 0, 20, 0, 20, 8, 0, 8]
        high = [20, 8, 30, 8, 30, 12, 20, 12]        # shares (20, 8) with `low`, a tier up
        apart = [60, 60, 80, 60, 80, 70, 60, 70]     # a tier up too, touching nothing
        parts = [{"id": "r1-1", "relation": 1, "roofShape": "round", "points": low}, {"id": "r2-1", "relation": 2, "roofShape": "round", "points": high},
                 {"id": "r3-1", "relation": 3, "roofShape": "round", "points": apart}]
        doc, report = self.build(parts, {1: ({"layer": "3"}, []), 2: ({"layer": "4"}, []), 3: ({"layer": "4"}, [])})
        rings = {r["id"]: r for r in doc["rings"]}
        self.assertEqual(rings["r1-1"]["group"], rings["r2-1"]["group"])
        self.assertNotEqual(rings["r1-1"]["group"], rings["r3-1"]["group"])
        self.assertEqual((rings["r2-1"]["base"], rings["r2-1"]["standsOn"]), (rings["r1-1"]["top"], "the tier below"))
        self.assertEqual((rings["r3-1"]["base"], rings["r3-1"]["standsOn"]), (doc["podium"]["top"], "the podium"))
        self.assertEqual(report["groups"], 2)
        self.assertEqual(report["tiers"], [3, 4])

    def test_a_ring_with_no_layer_or_one_that_crosses_itself_is_left_out(self):
        parts = [{"id": "r1-1", "relation": 1, "roofShape": "round", "points": [0, 0, 20, 0, 20, 8, 0, 8]},
                 {"id": "r2-1", "relation": 2, "roofShape": "round", "points": [40, 0, 60, 10, 60, 0, 40, 10]}]
        doc, report = self.build(parts, {1: ({}, []), 2: ({"layer": "3"}, [])})
        self.assertEqual(report["leftOut"], {"a ring that crosses itself": 1, "no layer tag": 1})
        doc, report = self.build(parts[:1], {1: ({"layer": "3"}, [])}, level=None)
        self.assertEqual(report["leftOut"], {"no podium level": 1})


class Quay(Base):
    def test_a_pier_takes_its_floating_tag_by_its_id_and_a_deck_only_where_it_touches_the_shore(self):
        box = self.rules.typed["quayBox"]
        city = common.City(CITY)
        x0, z1 = city.frame.project(box["minLat"], box["minLon"])
        x1, z0 = city.frame.project(box["maxLat"], box["maxLon"])
        cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
        shore = [x0 - 500, cz, x1 + 500, cz, x1 + 500, z1 + 500, x0 - 500, z1 + 500]  # land south of the box's middle

        class Shore(FlatGround):
            def crest(self, x, z):
                return 2.5

            def foot(self, x, z):
                return -6.0

        def layer(features):
            lens, xy, refs = [], [], []
            for ref, pts in features:
                q = [(round(p[0] * 2), round(p[1] * 2)) for p in pts]
                lens.append(len(q))
                refs.append(ref)
                xy.extend(q[0])
                for a, b in zip(q, q[1:]):
                    xy.extend((b[0] - a[0], b[1] - a[1]))
            return {"len": lens, "xy": xy, "osm": refs}
        touching = [(cx, cz), (cx + 10, cz), (cx + 10, cz - 30), (cx, cz - 30)]
        adrift = [(cx + 100, cz - 60), (cx + 110, cz - 60), (cx + 110, cz - 80), (cx + 100, cz - 80)]
        outside = [(x1 + 300, cz - 60), (x1 + 310, cz - 60), (x1 + 310, cz - 80)]
        pier_file = {"meta": {"quantum": 0.5}, "piers": layer([("way/1", touching), ("way/2", adrift), ("way/3", outside), ("way/9", adrift)]), "pierLines": layer([])}
        region = fake_region(ways={1: ([], {"man_made": "pier", "floating": "no", "name": "Wharf 1"}), 2: ([], {"man_made": "pier", "floating": "yes"}), 3: ([], {"man_made": "pier"})})
        doc, report = landmarks.quay(region, {"boundary": [shore]}, pier_file, city, Shore(), self.rules)
        piers = {p["osm"]: p for p in doc["piers"]}
        self.assertEqual(sorted(piers), ["way/1", "way/2", "way/9"])  # way/3 has no vertex in the box
        self.assertEqual((piers["way/1"]["floating"], piers["way/1"]["deck"], piers["way/1"]["name"]), (False, 2.5, "Wharf 1"))
        self.assertEqual((piers["way/2"]["floating"], piers["way/2"]["deck"], piers["way/2"]["leftOut"]), (True, None, "touches no shore edge of the box"))
        self.assertIsNone(piers["way/9"]["floating"])
        self.assertEqual(report["counts"]["piers not matched to an element of the extract"], 1)
        self.assertEqual(report["counts"]["piers with a deck height"], 1)
        self.assertEqual(len(doc["edges"]), 1)
        for x, z, crest, foot in doc["edges"][0]["points"]:
            self.assertEqual((z, crest, foot), (common.num(cz, 2), 2.5, -6))
            self.assertTrue(x0 - 501 <= x <= x1 + 501)  # an edge is taken whole where its middle is in the box
        steps = [b[0] - a[0] for a, b in zip(doc["edges"][0]["points"], doc["edges"][0]["points"][1:])]
        self.assertTrue(all(abs(d) <= self.rules.steps["quayM"] + 0.02 for d in steps))


class GroundSampler(Base):
    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.ground = landmarks.Ground(data("elevation.bin.gz"), cls.rules)

    def test_it_is_the_terrain_builders_own_sampler_where_that_one_answers(self):
        g = self.ground
        checked = 0
        for i in range(0, int(g.w * g.cell), 97):
            for j in range(0, int(g.h * g.cell), 131):
                x, z = g.ox + i + 0.37, g.oz + j + 0.61
                want = terrain.sample_surveyed(g.header, g.ground, g.seabed, x, z)
                if want is not None:
                    self.assertAlmostEqual(g.sample(x, z), want, places=9)
                    checked += 1
        self.assertGreater(checked, 1000)

    def test_at_a_shore_it_takes_the_land_corners_alone(self):
        g = self.ground
        found = 0
        for j in range(1, g.h - 1):
            for i in range(1, g.w - 1):
                k = j * g.w + i
                if g.ground[k] is not None and g.ground[k + 1] is None and g.ground[k + g.w] is not None and g.ground[k + g.w + 1] is not None:
                    x, z = g.ox + (i + 1) * g.cell, g.oz + (j + 1) * g.cell  # the corner the four cells share
                    want = (g.ground[k] + g.ground[k + g.w] + g.ground[k + g.w + 1]) / 3 / 100
                    self.assertAlmostEqual(g.sample(x, z), want, places=9)
                    found += 1
                    if found == 20:
                        return
        self.fail("no shore corner found")

    def test_outside_the_grid_there_is_no_height_and_a_point_is_rounded_before_it_is_sampled(self):
        g = self.ground
        self.assertIsNone(g.sample(g.ox - 1, g.oz + 10))
        p, v = g.at((70.2949, -1267.3051), self.rules)
        self.assertEqual(p, (70.29, -1267.31))
        self.assertEqual(v, g.sample(70.29, -1267.31))


class TrackedFiles(Base):
    """The two tracked Sydney files against the tracked inputs."""

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.marks = read_gz(data("landmarks.json.gz"))
        cls.structures = read_gz(data("structures.json.gz"))
        cls.city_file = read_gz(data("city.json.gz"))
        cls.contract = read_gz(data("street-city.json.gz"))
        cls.ground = landmarks.Ground(data("elevation.bin.gz"), cls.rules)
        cls.source = streets.source_of_osm_city_file(cls.city_file, cls.srules)
        cls.reasons = {}
        cls.drawn, _ = streets.select(cls.source, cls.srules, reasons=cls.reasons)
        with open(data("structures.NOTICE.txt"), encoding="utf-8") as f:
            cls.structures_notice = " ".join(f.read().split())
        with open(data("landmarks.NOTICE.txt"), encoding="utf-8") as f:
            cls.marks_notice = " ".join(f.read().split())

    def partition(self):
        table = self.table()
        index, _ = landmarks.obstacle_index(self.city_file, self.rules, table, self.ground)
        carried = {c["id"] for c in self.marks["bridge"]["carried"] if c["kind"] == landmarks.VEHICLE}
        return landmarks.partition(self.source, self.reasons, {w["way"] for w in self.drawn["ways"]}, common.City(CITY).window_m(), carried, self.srules, self.rules, table, index)

    def test_the_partition_accounts_for_every_bridge_and_tunnel_way(self):
        kept, report = self.partition()
        self.assertEqual(report["structureWays"]["ways"], 370)
        self.assertEqual(report["structureWays"]["km"], 44.771)
        left = {u["rule"]: u for u in report["leftOut"]}
        self.assertEqual(left["tunnel-undrawn"]["ways"], 162)
        self.assertEqual(report["kept"]["ways"] + sum(u["ways"] for u in report["leftOut"]), 370)
        self.assertAlmostEqual(report["kept"]["metres"] + sum(u["metres"] for u in report["leftOut"]), report["structureWays"]["metres"], places=6)
        ids = [i for u in report["leftOut"] for i in u["ids"]] + report["kept"]["ids"]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertEqual(sorted(ids, key=int), report["structureWays"]["ids"])
        # the tracked file holds exactly the kept ways, each a road of the city file or an at-grade piece of the contract's structure-only rule.
        prefix = self.srules.contract["streetIdPrefix"]
        in_file = {s["sid"][len(prefix):] for s in self.structures["segments"]}
        self.assertEqual(in_file, {w["way"] for w in kept})
        roads = {str(r.get("way", r["id"])) for r in self.city_file["roads"]}
        only = {w for w, why in self.reasons.items() if why == "structure-only"}
        self.assertEqual(len(only), 33)
        bridges = set(report["kept"]["ids"])
        self.assertTrue(in_file <= roads)
        self.assertEqual(in_file - bridges, set(report["structureOnly"]["kept"]["ids"]))
        self.assertTrue(in_file - bridges <= only)
        # and the NOTICE says the same counts.
        self.assertIn(f"has 370 bridge and tunnel ways of a vehicle class (44.771 km). {report['kept']['ways']} ({report['kept']['km']} km) are kept", self.structures_notice)
        for u in report["leftOut"]:
            self.assertRegex(self.structures_notice, rf"{u['rule']} +{u['ways']} ways +{re.escape(str(u['km']))} km")

    def test_every_segment_is_separated_drawn_nowhere_else_and_keyed_apart(self):
        segs = self.structures["segments"]
        self.assertEqual(self.structures["version"], self.contract["version"])
        self.assertTrue(all(s["sep"] == 1 for s in segs))
        mine, theirs = {s["id"] for s in segs}, {s["id"] for s in self.contract["segments"]}
        self.assertEqual(len(mine), len(segs))
        self.assertFalse(mine & theirs)
        self.assertFalse({s["k"] for s in segs} & {s["k"] for s in self.contract["segments"]})
        self.assertFalse({s["sid"] for s in segs} & {s["sid"] for s in self.contract["segments"]})
        self.assertEqual((self.structures["intersections"], self.structures["crossings"], self.structures["crossingNodes"]), ([], [], []))
        for s in segs:
            self.assertEqual(streets.identity_failures(s), [], s["k"])

    def test_the_six_pylon_parts_are_accounted_and_no_base_reaches_into_the_corridor(self):
        b = self.marks["bridge"]
        pylons = b["pylons"]
        parts = [p for p in self.city_file["buildingParts"] if p.get("of") in self.rules.elements["bridgePylonOutlines"]]
        self.assertEqual(len(parts), 6)
        self.assertEqual(pylons["partsAccounted"], 6)
        self.assertEqual(len(pylons["towers"]), 4)
        self.assertEqual(len(pylons["bases"]) + sum(pylons["basesLeftOut"].values()), 2)
        by_id = {str(p["id"]): p for p in parts}
        grounds = {g["outline"]: g["ground"] for g in pylons["ground"]}
        for t in pylons["towers"]:
            part = by_id[t["id"]]
            self.assertEqual(t["ring"], part["points"])  # no taper: the mapped ring
            self.assertAlmostEqual(t["bottom"], grounds[t["of"]] + part["minHeight"], places=3)
            self.assertAlmostEqual(t["top"], grounds[t["of"]] + part["height"], places=3)
        origin, direction = b["axis"]["origin"], b["axis"]["direction"]
        normal = (-direction[1], direction[0])
        station = lambda p: (p[0] - origin[0]) * direction[0] + (p[1] - origin[1]) * direction[1]  # noqa: E731
        lateral = lambda p: (p[0] - origin[0]) * normal[0] + (p[1] - origin[1]) * normal[1]  # noqa: E731
        barrier = self.table().value(self.rules.ids["barrierWidth"])
        unit = 1 / 10 ** self.rules.decimals["plan"]
        for base in pylons["bases"]:
            ring = landmarks.pairs(base["mappedRing"])
            pieces = [landmarks.pairs(r) for r in base["rings"]]
            s_lo, s_hi = min(station(q) for q in ring), max(station(q) for q in ring)
            crossed = 0
            for c in b["carried"]:
                half = c["width"] / 2 + barrier
                for line in c["polylines"]:
                    for _s, p in landmarks.sampled(landmarks.pairs(line), self.rules.steps["sweepM"]):
                        if not s_lo <= station(p) <= s_hi:
                            continue
                        crossed += 1
                        u = lateral(p)
                        for piece in pieces:
                            across = [lateral(q) for q in piece]
                            # zero plan overlap: the piece lies wholly to one side of the way's swept width.
                            self.assertTrue(max(across) <= u - half + unit or min(across) >= u + half - unit, f"base {base['id']} under way {c['id']}")
            self.assertGreater(crossed, 100)
            self.assertAlmostEqual(base["bottom"], grounds[base["of"]], places=3)
            self.assertLess(base["areaM2"], base["mappedAreaM2"])
            for piece in pieces:
                self.assertTrue(landmarks.is_simple(piece))
                box, own = areas.bounds(ring), areas.bounds(piece)
                self.assertTrue(box[0] - unit <= own[0] and box[1] - unit <= own[1] and own[2] <= box[2] + unit and own[3] <= box[3] + unit)

    def test_the_deck_table_is_concave_over_every_floor_and_says_where_it_lies_on_the_ground(self):
        deck = self.marks["bridge"]["deck"]
        table = list(zip(deck["stations"], deck["top"]))
        line = landmarks.pairs(deck["centreline"])
        cum = landmarks.arc(line)
        self.assertAlmostEqual(cum[-1], deck["lengthM"], places=2)
        self.assertEqual((table[0][0], table[-1][0]), (0, deck["lengthM"]))
        lift, depth = self.rules.road_lift, deck["depth"]["value"]
        self.assertEqual(deck["roadLift"], lift)
        floors, low = [], 0
        strip = deck["surfaceStrip"]
        samples = landmarks.sampled(line, self.rules.steps["profileM"])
        for (s, p), (s_next, _p) in zip(samples, samples[1:] + [samples[-1]]):
            q, g = self.ground.at(p, self.rules)
            if g is None or not self.ground.is_land(q[0], q[1]):
                continue
            floors.append((s, g + lift))
            on_ground = landmarks.on_hull(table, s) - (g + lift) < depth
            self.assertEqual(on_ground, any(a - 0.001 <= s <= z + 0.001 for a, z in strip), f"station {s}")
        for c in deck["crossings"]:
            floors.append((c["s"], c["floor"]))
            self.assertAlmostEqual(c["floor"], c["ground"] + lift + c["clearance"] + depth, places=2)
        slack = 2 * self.rules.tol["concaveM"]
        landmarks.check_deck_table(table, floors, slack + 0.001)
        self.assertGreater(len(floors), 200)
        self.assertEqual(deck["surfaceStripM"], round(sum(z - a for a, z in strip), 3))
        self.assertIn(f"Surface strip (the deck top within a deck depth of the ground: no soffit and no pier, its sides closed down to the ground; it does not lie on the ground): {deck['surfaceStripM']} m", self.marks_notice)
        self.assertNotIn("the deck on the ground", self.marks_notice)
        # the touch-downs are the ground and the lift, and the lowest concave line: every row of the table is a floor.
        for t, row in zip(deck["touchDown"], (table[0], table[-1])):
            self.assertAlmostEqual(row[1], t["ground"] + lift, places=2)
        for s, top in table:
            self.assertTrue(any(abs(s - fs) < 0.01 and abs(top - f) < 0.002 for fs, f in floors), f"row at {s} is no floor")
        # the depth is the table's ratio times a mapped span.
        self.assertAlmostEqual(depth, deck["depth"]["ratio"] * deck["depth"]["longestMappedSpanOutsideTheMainSpan"], places=3)
        self.assertEqual(deck["depth"]["ratio"], self.table().value(self.rules.ids["depthRatio"]))
        self.assertIn(deck["depth"]["longestMappedSpanOutsideTheMainSpan"], [round(b - a, 3) for a, b in zip(cum, cum[1:])])

    def test_the_steepest_grade_is_printed_against_the_tables_limit(self):
        deck = self.marks["bridge"]["deck"]
        grades = [abs(b - a) / (sb - sa) for (sa, a), (sb, b) in zip(zip(deck["stations"], deck["top"]), list(zip(deck["stations"], deck["top"]))[1:])]
        self.assertAlmostEqual(deck["steepestGrade"], max(grades), places=4)
        self.assertEqual(deck["gradeLimits"]["mountainous"], self.table().value(self.rules.ids["gradeMountainous"]))
        self.assertEqual(deck["overTheGradeLimit"], max(grades) > deck["gradeLimits"]["mountainous"])
        self.assertIn(f"STEEPEST GRADE {deck['steepestGrade']} against the table's limits", self.marks_notice)
        if deck["overTheGradeLimit"]:
            self.assertIn("OVER THE LIMIT", self.marks_notice)
            self.assertIn("no traffic level is to be given to a way it carries", self.marks_notice)

    def test_the_deck_and_the_arch_are_held_with_their_reasons_and_the_pylons_built_whole(self):
        b = self.marks["bridge"]
        held, words = b["held"], self.rules.doc["held"]
        deck, arch = b["deck"], b["arch"]
        # the deck: the rules file's words, every reason the builder can state, the grade measured.
        self.assertEqual(held["deck"]["rule"], words["deck"])
        self.assertEqual(set(held["deck"]["reasons"]) - {"grade"}, {"clearance", "support"})
        self.assertEqual("grade" in held["deck"]["reasons"], deck["overTheGradeLimit"])
        if deck["overTheGradeLimit"]:
            self.assertIn(f"({deck['steepestGrade']} against {deck['gradeLimits']['mountainous']})", held["deck"]["reasons"]["grade"])
        self.assertEqual((held["deck"]["deckM"], held["deck"]["approachPiers"], held["deck"]["crossings"]), (deck["lengthM"], len(b["approachPiers"]["piers"]), len(deck["crossings"])))
        # the arch: its longest stretch without a member, measured from the pylon lines and the panel points.
        marks = [0] + sorted(p["s"] for p in arch["panelPoints"]) + [b["axis"]["pylonLines"][1]]
        self.assertAlmostEqual(held["arch"]["longestStretchWithoutAMemberM"], max(z - a for a, z in zip(marks, marks[1:])), places=2)
        self.assertGreater(held["arch"]["longestStretchWithoutAMemberM"], held["arch"]["deckLongestMappedSpanM"])
        self.assertEqual(held["arch"]["deckLongestMappedSpanM"], deck["depth"]["longestMappedSpanOutsideTheMainSpan"])
        self.assertEqual((held["arch"]["rule"], held["pylons"]["rule"]), (words["arch"], words["pylons"]))
        # the lines' lift is the engine's own, read from its options.
        self.assertEqual(deck["paintLift"], self.rules.marking_lift)
        # every tower stands inside its base's whole mapped ring, on its top.
        for t in b["pylons"]["towers"]:
            base = next(x for x in b["pylons"]["bases"] if x["of"] == t["of"])
            ring = landmarks.pairs(base["mappedRing"])
            self.assertTrue(all(areas.point_in_ring(ring, p[0], p[1]) for p in landmarks.pairs(t["ring"])), t["id"])
            self.assertAlmostEqual(base["top"], t["bottom"], places=3)
        # and the NOTICE says all of it.
        self.assertIn("WHAT IS HELD", self.marks_notice)
        self.assertIn(f"Held with it: {deck['lengthM']} m of deck centreline, {len(b['approachPiers']['piers'])} approach piers", self.marks_notice)
        self.assertIn(f"the longest stretch of the main span without a member is {held['arch']['longestStretchWithoutAMemberM']} m", self.marks_notice)

    def test_the_arch_is_three_points_a_chord_from_tags_and_ground_alone(self):
        b = self.marks["bridge"]
        arch = b["arch"]
        towers = b["pylons"]["towers"]
        grounds = [g["ground"] for g in b["pylons"]["ground"]]
        floor = {t["minHeightTag"] for t in towers}
        self.assertEqual(len(floor), 1)
        top = arch["topChord"]
        self.assertEqual(len(top), 3)
        self.assertEqual(len(arch["lowerChord"]), 3)
        self.assertEqual(top[1][1], float(arch["crownEleTag"]["value"]))
        carried = {c["id"]: c for c in b["carried"]}
        self.assertEqual(carried[arch["crownEleTag"]["way"]]["eleTag"], arch["crownEleTag"]["value"])
        self.assertEqual(sum(1 for c in b["carried"] if c.get("eleTag")), 1)
        self.assertAlmostEqual(top[0][1], grounds[0] + floor.copy().pop(), places=3)
        self.assertAlmostEqual(top[2][1], grounds[1] + floor.copy().pop(), places=3)
        self.assertAlmostEqual(top[1][0], (top[0][0] + top[2][0]) / 2, places=2)
        low = arch["lowerChord"]
        self.assertEqual([low[0][1], low[2][1]], [s["ground"] for s in arch["springings"]])
        depth = (top[0][1] + top[2][1]) / 2 - (low[0][1] + low[2][1]) / 2
        self.assertAlmostEqual(arch["trussDepthAtPylonLine"], depth, places=2)
        self.assertAlmostEqual(low[1][1], top[1][1] - depth, places=2)
        self.assertEqual(arch["memberWidth"], self.table().value(self.rules.ids["barrierWidth"]))
        self.assertEqual(arch["bracing"], "none drawn")
        # panel members stand on mapped vertices of the profile way, between the pylon lines.
        way_points = set(landmarks.pairs(carried[str(self.rules.elements["bridgeProfileWay"])]["polylines"][0]))
        lower = landmarks.parabola([tuple(p) for p in low])
        for p in arch.get("panelPoints", []):
            self.assertIn(tuple(p["at"]), way_points)
            self.assertTrue(0 < p["s"] < b["axis"]["pylonLines"][1])
            self.assertAlmostEqual(p["chord"], lower(p["s"]), places=2)
            self.assertEqual(p["member"], "hanger" if p["chord"] > p["deckTop"] else "post")
        self.assertTrue(len(arch.get("panelPoints", [])) >= 2 or arch["leftOut"])

    def test_every_carried_way_has_a_width_and_says_where_it_comes_from(self):
        b = self.marks["bridge"]
        table = self.table()
        footway = table.value(self.rules.ids["footway"])
        kinds = collections.Counter(c["kind"] for c in b["carried"])
        self.assertEqual(kinds[landmarks.VEHICLE], 28)
        self.assertGreater(kinds[landmarks.RAIL], 0)
        segments = {s["sid"][len(self.srules.contract["streetIdPrefix"]):]: s for s in self.structures["segments"]}
        for c in b["carried"]:
            self.assertGreater(c["width"], 0, c["id"])
            if c["kind"] == landmarks.VEHICLE:
                self.assertTrue(c["inStructuresFile"], c["id"])
                self.assertEqual(c["width"], segments[c["id"]]["w"], c["id"])  # the width the segment is written with
                self.assertIn("table lane width", c["widthOrigin"])
            elif c["kind"] == landmarks.RAIL:
                self.assertEqual(c["widthOrigin"], "gauge tag")
            elif c["widthOrigin"] != "width tag":
                self.assertEqual((c["width"], c["widthOrigin"]), (footway, "table footway (borrowed)"))
        self.assertEqual(b["deck"]["profileWays"].count(str(self.rules.elements["bridgeProfileWay"])), 1)
        self.assertTrue(set(b["deck"]["profileWays"]) <= {c["id"] for c in b["carried"] if c["kind"] == landmarks.VEHICLE})

    def test_the_approach_piers_stand_on_mapped_vertices_clear_of_buildings_and_streets(self):
        b = self.marks["bridge"]
        line = set(landmarks.pairs(b["deck"]["centreline"]))
        strip = b["deck"]["surfaceStrip"]
        table = list(zip(b["deck"]["stations"], b["deck"]["top"]))
        for p in b["approachPiers"]["piers"]:
            self.assertIn(tuple(p["at"]), line)
            self.assertFalse(any(a <= p["s"] <= z for a, z in strip))
            self.assertAlmostEqual(p["deckTop"], landmarks.on_hull(table, p["s"]), places=2)
            self.assertGreaterEqual(p["deckTop"] - p["ground"], b["deck"]["depth"]["value"] - 0.01)
        interior = len(line) - 2 if len(line) == len(landmarks.pairs(b["deck"]["centreline"])) else None
        if interior is not None:
            origin, direction, span = b["axis"]["origin"], b["axis"]["direction"], b["axis"]["pylonLines"][1]
            outside = sum(1 for q in landmarks.pairs(b["deck"]["centreline"])[1:-1]
                          if not 0 <= (q[0] - origin[0]) * direction[0] + (q[1] - origin[1]) * direction[1] <= span)
            self.assertEqual(len(b["approachPiers"]["piers"]) + sum(b["approachPiers"]["dropped"].values()), outside)

    def test_the_ninety_rings_are_accounted_by_their_roof_shape(self):
        o = self.marks["operaHouse"]
        of = f"r{self.rules.elements['operaHouseRelation']}"
        parts = [p for p in self.city_file["buildingParts"] if str(p.get("of")) == of]
        self.assertEqual(len(parts), 90)
        self.assertEqual(len(o["rings"]), 90)
        shapes = collections.Counter(str(r["roofShape"]) for r in o["rings"])
        self.assertEqual(dict(shapes), {"round": 42, "spherical": 34, "circular": 10, "None": 4})
        self.assertEqual(shapes, collections.Counter(str(p.get("roofShape")) for p in parts))
        for r in o["rings"]:
            self.assertTrue(("rise" in r) != ("leftOut" in r), r["id"])
            if "rise" in r:
                self.assertGreater(r["rise"], 0)
                self.assertGreaterEqual(r["base"], o["podium"]["top"])
                self.assertIsNotNone(r["layer"])
                self.assertAlmostEqual(r["top"], r["base"] + r["rise"], places=3)
        self.assertEqual(sum(1 for r in o["rings"] if "leftOut" in r), 4)
        self.assertEqual({r["leftOut"] for r in o["rings"] if "leftOut" in r}, {"no roof:shape tag and no height tag"})
        self.assertAlmostEqual(o["podium"]["top"], o["podium"]["ground"] + float(o["podium"]["levelTag"]) * self.ground.storey, places=3)
        self.assertIn("round 42; spherical 34", self.marks_notice)

    def test_every_listed_sample_is_the_grid_at_the_written_point(self):
        points = self.marks["gridSamples"]["points"]
        self.assertGreater(len(points), 100)
        for x, z, v in points:
            self.assertEqual((x, z), self.rules.xz((x, z)))
            self.assertAlmostEqual(self.ground.sample(x, z), v, delta=0.00051)  # written to the millimetre

    def test_the_station_on_the_viaduct_is_handed_over_as_a_floor(self):
        floors = self.marks["stationFloor"]
        self.assertEqual([f["record"] for f in floors], [str(i) for i in self.rules.elements["stationRecords"]])
        record = next(b for b in self.city_file["detailBuildings"] if str(b["id"]) == floors[0]["record"])
        self.assertEqual((floors[0]["ring"], floors[0]["levelsTag"], floors[0]["layerTag"]), (record["points"], record["levels"], record["layer"]))

    def test_the_notices_carry_the_tiers_the_inherited_rules_and_what_is_not_cleared(self):
        for text in ("NOTHING HERE IS A SURVEY OF THE REAL STRUCTURES", "INFERRED", "AMBIGUOUS", "TYPED BY HAND", "NOT cleared for this repository",
                     "rejected: a straight chord between the two touch-downs", "Copernicus", "PANGAEA"):
            self.assertIn(text, self.marks_notice)
        for text in ("WIDTHS ARE ESTIMATES AND INHERIT THE STREET CONTRACT'S UNSETTLED RULES", "Two-way ways tagged lanes=1", "no lanes tag (the untagged rule, INFERRED)",
                     "The engine gate", "Decisions taken at the gate", "jurisdiction table not yet authored"):
            self.assertIn(text, self.structures_notice)
        for d in self.rules.doc["dimensions"]:
            self.assertIn(d["name"], self.marks_notice)


def extract_available():
    raw = os.path.join(REPO, "external", "world-data", CITY, "raw", "osm", "Sydney.osm.gz")
    return os.path.isfile(raw)


@unittest.skipUnless(extract_available(), "the pinned extract is not under external/ (python3 -I scripts/world-data/fetch-sources.py --city sydney)")
class CommandLine(unittest.TestCase):
    def run_builder(self, *args):
        return subprocess.run([sys.executable, "-I", os.path.join(WORLD_DATA, "build-landmarks.py"), *args], capture_output=True, text=True)

    def test_it_writes_nothing_under_public_with_out(self):
        r = self.run_builder("--city", CITY, "--out", os.path.join(REPO, "public", "data", CITY))
        self.assertEqual(r.returncode, 1)
        self.assertIn("--out is inside public/", r.stderr)

    def test_two_scratch_builds_are_the_tracked_files_byte_for_byte(self):
        folders = [tempfile.mkdtemp(prefix="eo-landmarks-") for _ in range(2)]
        try:
            for folder in folders:
                r = self.run_builder("--city", CITY, "--out", folder)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertIn("of 370 bridge and tunnel ways (44.771 km)", r.stdout)
                self.assertEqual(sorted(os.listdir(folder)), [f"{CITY}-landmarks.json.gz", f"{CITY}-landmarks.report.json", f"{CITY}-structures.json.gz"])
            for kind in ("landmarks.json.gz", "structures.json.gz"):
                with open(data(kind), "rb") as f:
                    tracked = f.read()
                for folder in folders:
                    with open(os.path.join(folder, f"{CITY}-{kind}"), "rb") as f:
                        self.assertEqual(f.read(), tracked, kind)
            with open(os.path.join(folders[0], f"{CITY}-landmarks.report.json"), "rb") as a, open(os.path.join(folders[1], f"{CITY}-landmarks.report.json"), "rb") as b:
                self.assertEqual(a.read(), b.read())
        finally:
            for folder in folders:
                shutil.rmtree(folder)

    def test_the_street_contract_is_still_what_its_builder_writes(self):
        folder = tempfile.mkdtemp(prefix="eo-streets-")
        try:
            r = subprocess.run([sys.executable, "-I", os.path.join(WORLD_DATA, "build-streets.py"), "--city", CITY, "--out", folder], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            with open(os.path.join(folder, f"{CITY}-street-city.json.gz"), "rb") as a, open(data("street-city.json.gz"), "rb") as b:
                self.assertEqual(a.read(), b.read())
        finally:
            shutil.rmtree(folder)


if __name__ == "__main__":
    unittest.main()
