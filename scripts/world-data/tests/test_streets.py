"""Tests of the street-contract builder (eo_citydata/streets.py, build-streets.py).

    python3 -I -m unittest discover -s scripts/world-data/tests -v

`AgreesWithTheEngine` asks the engine's own code, through
`cargo run -p eo-data --example street_standards_probe`, what it computes
for every table id, highway class and maxspeed the builder meets, and fails
on any difference; it needs cargo. Nothing here writes outside a temporary
folder.
"""
import gzip
import importlib.util
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tokenize
import unittest

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
WORLD_DATA = os.path.dirname(HERE)
sys.path.insert(0, WORLD_DATA)

from eo_citydata import common, streets  # noqa: E402

REPO = common.REPO_ROOT
BUILDER_FILES = (os.path.join(WORLD_DATA, "eo_citydata", "streets.py"), os.path.join(WORLD_DATA, "build-streets.py"))
# Integers that are structure or a power of ten for a unit, never a street
# value: none, one, a pair (an edge's two ends, half of something), the last
# index of an edge's flat [x0, z0, x1, z1], and 10/100/1000.
STRUCTURAL_INTEGERS = {"0", "1", "2", "3", "10", "100", "1000"}
CITY_FILES = {"sf": "public/data/sf/sf-city.json.gz", "sydney": "public/data/sydney/sydney-city.json.gz"}


def city_file(city):
    with gzip.open(os.path.join(REPO, CITY_FILES[city]), "rb") as f:
        return json.load(f)


def way(way_id, points, **over):
    w = {"way": str(way_id), "name": f"Street {way_id}", "highway": "residential", "oneway": 0, "lanes": None, "maxspeed": "", "sep": False,
         "width": None, "sidewalk": {"left": None, "right": None}, "parking": {}, "parkingInferred": {}, "cycle": {}, "polylines": [points]}
    w.update(over)
    return w


def source(ways, signals=(), buildings=()):
    return {"city": "testville", "ways": ways, "signals": list(signals), "unnamed": "", "crossings": [], "crossingNodes": [], "buildings": list(buildings),
            "adapter": {"shape": "test"}}


class Base(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rules = streets.Rules()

    def table(self):
        return streets.Table(os.path.join(REPO, self.rules.doc["standardsTable"]["file"]))

    def build(self, ways, **kw):
        clamp = kw.pop("clamp", True)
        flush = kw.pop("flush", ())
        return streets.build(source(ways, **kw), self.rules, self.table(), clamp=clamp, flush=flush)


class NoStreetLiteral(Base):
    def test_the_builder_holds_no_number_but_structure(self):
        """A grep-style guard: every number in the builder's Python is one of
        a few structural integers. A width, a speed, a tolerance or a
        conversion factor has to come from the table, a tag, the engine's
        options or the rules file."""
        for path in BUILDER_FILES:
            with open(path, "rb") as f:
                for tok in tokenize.tokenize(f.readline):
                    if tok.type == tokenize.NUMBER:
                        self.assertIn(tok.string, STRUCTURAL_INTEGERS, f"{os.path.relpath(path, REPO)}:{tok.start[0]}: the number {tok.string}")

    def test_the_rules_file_keeps_numbers_out_of_the_street_values(self):
        """Numbers of the rules file live under `mirrors` (engine constants,
        each compared with the engine below), `joins` (the builder's own
        tolerances) and the contract's decimals. Nowhere else: a street
        dimension is a table id."""
        def numbers(node, path):
            if isinstance(node, dict):
                for k, v in node.items():
                    yield from numbers(v, path + (k,))
            elif isinstance(node, list):
                for v in node:
                    yield from numbers(v, path)
            elif isinstance(node, (int, float)) and not isinstance(node, bool):
                yield path
        allowed = {("mirrors",), ("joins",), ("contract", "metresDecimals")}
        for path in numbers(self.rules.doc, ()):
            self.assertTrue(any(path[:len(a)] == a for a in allowed), f"a number at {'.'.join(path)}")

    def test_every_table_id_of_the_rules_is_in_the_table(self):
        table = self.table()
        for ref in refs(self.rules.doc["tableIds"]):
            self.assertGreater(table.value(ref), 0, ref)


def refs(node):
    """Every {"id": ...} of a rules subtree."""
    if isinstance(node, dict):
        if "id" in node:
            yield node
        else:
            for v in node.values():
                yield from refs(v)


class Topology(Base):
    def test_two_ways_that_cross_with_no_shared_vertex_are_cut_at_one_point(self):
        contract, report = self.build([way(1, [0, 0, 100, 0]), way(2, [50.3, -40, 50.3, 40])])
        keys = [s["k"] for s in contract["segments"]]
        self.assertEqual(keys, ["sf-street-1:0[0,503]", "sf-street-1:0[503,1000]", "sf-street-2:0[0,400]", "sf-street-2:0[400,800]"])
        ends = [tuple(s["p"][2:]) for s in contract["segments"][::2]] + [tuple(s["p"][:2]) for s in contract["segments"][1::2]]
        self.assertEqual(set(ends), {(50.3, 0)})
        self.assertEqual(report["topology"]["crossings cut at a computed point"], 1)

    def test_a_way_that_ends_on_another_ways_edge_cuts_it_at_its_own_end(self):
        end = (40.0, 0.3)  # inside the engine's node snap of the first way's edge
        self.assertLess(end[1], self.rules.node_snap)
        contract, _ = self.build([way(1, [0, 0, 100, 0]), way(2, [40, 30, end[0], end[1]])])
        first = [s for s in contract["segments"] if s["sid"] == "sf-street-1"]
        self.assertEqual(len(first), 2)
        self.assertEqual(tuple(first[0]["p"][2:]), end)
        self.assertEqual(tuple(first[1]["p"][:2]), end)

    def test_ways_that_share_a_vertex_or_do_not_touch_are_left_whole(self):
        contract, report = self.build([way(1, [0, 0, 50, 0, 100, 0]), way(2, [50, 0, 50, 40]), way(3, [0, 20, 30, 20])])
        self.assertEqual([s["k"] for s in contract["segments"]], ["sf-street-1:0", "sf-street-1:1", "sf-street-2:0", "sf-street-3:0"])
        self.assertNotIn("edges cut", report["topology"])

    def test_a_class_the_engine_does_not_pave_and_a_bridge_cut_nothing(self):
        footway = way(2, [50, -40, 50, 40], highway="footway")
        bridge = way(3, [70, -40, 70, 40], sep=True)
        contract, _ = self.build([way(1, [0, 0, 100, 0]), footway, bridge])
        self.assertEqual(len(contract["segments"]), 3)
        self.assertIn("footway", self.rules.unpaved_classes)

    def test_keys_are_unique_sorted_and_name_the_way(self):
        contract, _ = self.build([way(10, [0, 0, 10, 0, 20, 0]), way(9, [0, 5, 10, 5]), way(100, [0, 9, 0, 9, 4, 9])])
        keys = [s["k"] for s in contract["segments"]]
        self.assertEqual(keys, sorted(keys))
        self.assertEqual(len(set(keys)), len(keys))
        self.assertEqual([s["id"] for s in contract["segments"]], [f"testville-seg-{i}" for i in range(len(keys))])
        # the edge of no length is not written, and the next edge keeps its own index.
        self.assertIn("sf-street-100:1", keys)
        self.assertNotIn("sf-street-100:0", keys)
        for s in contract["segments"]:
            self.assertEqual(tuple(sorted(s)), streets.SEGMENT_KEYS)
            self.assertEqual(len(streets.SEGMENT_KEYS), 30)

    def test_a_signal_is_moved_onto_its_junction_or_left_out(self):
        ways = [way(1, [0, 0, 50, 0, 100, 0]), way(2, [50, 0, 50, 40])]
        reach = self.rules.mirrors["signalJunctionMaxM"]
        contract, report = self.build(ways, signals=[(50, 0), (50 - reach / 2, 0), (50 + reach * 2, 0)])
        self.assertEqual([(i["x"], i["z"], i["k"]) for i in contract["intersections"]], [(50, 0, "q:500:0")])
        # one signal lies on the vertex and one was moved onto it: the position is a surveyed signal node's.
        self.assertEqual([(i["tier"], i["moved"]) for i in contract["intersections"]], [("survey", 1)])
        moved_only, _ = self.build(ways, signals=[(50 - reach / 2, 0), (50, reach / 2)])
        self.assertEqual([(i["x"], i["z"], i["tier"], i["moved"]) for i in moved_only["intersections"]], [(50, 0, "inferred", 2)])
        self.assertTrue(all(i["sig"] for i in contract["intersections"]))
        t = report["topology"]
        self.assertEqual((t["signals on their junction vertex (survey)"], t["signals moved onto a junction vertex (inferred)"],
                          t["signals with no junction of paved segments in reach (left out)"]), (1, 1, 1))


class CrossSection(Base):
    def lane_m(self):
        return streets.ceil_cm(self.rules, self.table().value(self.rules.ids["lane"]["city"])) / streets.CM_PER_M

    def one(self, **over):
        contract, _ = self.build([way(1, [0, 0, 100, 0], **over)], clamp=False)
        return contract["segments"][0]

    def test_lanes_follow_the_simulations_count(self):
        """eo-sim: the tag, else 2 two-way and 1 one-way; two-way (n+1)/2 forward and at least one back."""
        for oneway, tagged, dirs in ((0, None, [1, -1]), (0, 1, [1, -1]), (0, 3, [1, 1, -1]), (0, 4, [1, 1, -1, -1]), (1, None, [1]), (1, 3, [1, 1, 1]), (-1, 2, [-1, -1])):
            seg = self.one(oneway=oneway, lanes=tagged)
            self.assertEqual([l[0] for l in seg["ll"]], dirs, (oneway, tagged))
            self.assertEqual(seg["ln"], len(dirs))
            self.assertEqual(seg["ow"], {0: "both", 1: "increasing", -1: "decreasing"}[oneway])
            self.assertAlmostEqual(seg["w"], len(dirs) * self.lane_m())
            self.assertEqual(streets.identity_failures(seg), [])

    def test_a_lane_count_that_is_not_the_tag_is_inferred_not_survey(self):
        """A two-way way tagged lanes=1 is written with a lane each way (the
        simulation's rule). That count is the builder's, so its tier is
        inferred and it is counted on its own; a tag written as it stands is
        survey, and a way with no tag is inferred and not in that count."""
        for oneway, tagged, origin, tier in ((0, 1, "tag-not-written", "inferred"), (0, 2, "tag", "survey"), (0, 3, "tag", "survey"), (1, 1, "tag", "survey"),
                                             (-1, 2, "tag", "survey"), (0, None, "untagged", "inferred"), (1, None, "untagged", "inferred")):
            self.assertEqual(streets.lanes_origin(self.rules, oneway, tagged), origin, (oneway, tagged))
            contract, report = self.build([way(1, [0, 0, 100, 0, 200, 0], oneway=oneway, lanes=tagged)], clamp=False)
            self.assertEqual(set(report["tiers"]["lanes"]), {tier}, (oneway, tagged))
            self.assertEqual(report["tiers"]["lanes"][tier]["segments"], 2)
            other = report["lanesTagNotWritten"]
            if origin == "tag-not-written":
                self.assertEqual((other["ways"], other["segments"], other["km"]), (1, 2, 0.2))
                self.assertEqual([(r["class"], r["lanesTag"], r["lanesWritten"]) for r in other["byClass"]], [("residential", tagged, contract["segments"][0]["ln"])])
                self.assertNotEqual(contract["segments"][0]["ln"], tagged)
            else:
                self.assertEqual((other["ways"], other["segments"], other["byClass"]), (0, 0, []))
                if tagged:
                    self.assertEqual(contract["segments"][0]["ln"], tagged)

    def test_sides_are_the_contracts_not_openstreetmaps(self):
        """OpenStreetMap's right of the way is the contract's `l` (the negative lateral side)."""
        seg = self.one(parking={"right": "parallel"}, sidewalk={"left": True, "right": False}, cycle={"left": "track"})
        self.assertGreater(seg["pl"], 0)
        self.assertEqual(seg["pr"], 0)
        self.assertEqual((seg["sl"] > 0, seg["sr"] > 0), (False, True))
        self.assertEqual((seg["cl"], seg["ckl"], seg["cbl"]), (0, 0, 0))
        self.assertTrue(seg["cr"] > 0 and seg["ckr"] == 1 and seg["cbr"] > 0)
        # the forward lane sits on the negative side, pushed inward by the parking band.
        self.assertLess(seg["ll"][0][3], seg["ll"][1][3])
        self.assertEqual(streets.identity_failures(seg), [])

    def test_a_band_is_drawn_only_where_tagged_and_where_the_table_has_a_depth(self):
        plain = self.one()
        self.assertEqual([plain[k] for k in ("pl", "pr", "cl", "cr", "shl", "shr")], [0] * 6)
        _, report = self.build([way(1, [0, 0, 100, 0], parking={"left": "diagonal"})])
        self.assertEqual(report["topology"]["parking side with an orientation the table has no depth for"], 1)

    def test_an_untagged_street_gets_inferred_footways_and_a_service_way_none(self):
        self.assertTrue(self.one()["sl"] > 0 and self.one()["sr"] > 0)
        service = self.one(highway="service")
        self.assertEqual((service["sl"], service["sr"], service["sw"], service["st"]), (0, 0, 0, "service-drive"))
        self.assertEqual(self.one(sidewalk={"left": False, "right": False})["sw"], 0)

    def test_a_way_with_no_traffic_is_one_lane_of_no_direction(self):
        seg = self.one(highway="footway", width=4.0)
        self.assertEqual(seg["ll"], [[0, "footway", 4, 0, 0]])
        self.assertEqual((seg["w"], seg["kmh"], seg["sl"], seg["sr"]), (4, None, 0, 0))
        self.assertEqual(streets.identity_failures(seg), [])

    def test_speed_is_the_tag_else_the_tables_default(self):
        self.assertEqual(self.one(maxspeed="40")["kmh"], 40)
        factor = self.rules.mirrors["metresPerSecondToKmh"]
        self.assertAlmostEqual(self.one()["kmh"], self.table().value(self.rules.ids["speedMetresPerSecond"]["default"]) * factor, places=3)

    def test_the_identity_check_sees_a_broken_segment(self):
        """Negative control: each identity fails on a segment made to break it."""
        good = self.one(parking={"right": "parallel"}, cycle={"left": "track"}, lanes=3)
        self.assertEqual(streets.identity_failures(good), [])
        breaks = {1: {"ln": 9}, 2: {"w": good["w"] + 1}, 3: {"ll": [good["ll"][0], good["ll"][2], good["ll"][1]]}, 5: {"ll": list(reversed(good["ll"]))},
                  6: {"ow": "increasing"}, 7: {"sw": good["sw"] + 1}, 8: {"cbl": 1}}
        for number, change in breaks.items():
            self.assertIn(number, streets.identity_failures(dict(good, **change)), number)
        shifted = [[l[0], l[1], l[2], l[3] + 1, l[4]] for l in good["ll"]]
        self.assertIn(4, streets.identity_failures(dict(good, ll=shifted)))
        self.assertEqual(len(streets.IDENTITIES), 8)

    def test_a_footway_is_held_back_to_the_building_line_on_its_own_side(self):
        open_street = self.one()
        half = open_street["w"] / 2
        # a building whose wall runs 2 m behind the kerb of the `l` side (z positive: the right of an eastbound way).
        wall = half + 2
        building = [10, wall, 90, wall, 90, wall + 20, 10, wall + 20]
        contract, report = self.build([way(1, [0, 0, 100, 0])], buildings=[building])
        seg = contract["segments"][0]
        self.assertAlmostEqual(seg["sl"], 2, places=2)
        self.assertEqual(seg["sr"], open_street["sr"])
        self.assertEqual(seg["w"], open_street["w"])
        self.assertEqual(report["topology"]["footway sides held back to a building"], 1)
        self.assertIn("inferred", report["tiers"]["sidewalkWidth"])
        unclamped, _ = self.build([way(1, [0, 0, 100, 0])], buildings=[building], clamp=False)
        self.assertEqual(unclamped["segments"][0]["sl"], open_street["sl"])


    def test_a_footway_is_held_back_to_the_other_carriageway_of_a_dual_road(self):
        alone = self.one(oneway=1)
        gap = alone["w"] + 1  # the two centrelines: a metre of ground between the kerbs
        north = way(1, [0, 0, 100, 0], oneway=1, name="Dual Road")
        south = way(2, [100, gap, 0, gap], oneway=1, name="Dual Road")
        contract, report = self.build([north, south])
        a, b = contract["segments"]
        # z grows to the right of an eastbound way: the `l` side of the first faces the second, and of the second the first.
        self.assertAlmostEqual(a["sl"], 1, places=2)
        self.assertAlmostEqual(b["sl"], 1, places=2)
        self.assertEqual((a["sr"], b["sr"]), (alone["sr"], alone["sr"]))
        self.assertEqual(report["topology"]["footway sides held back to the other carriageway of a dual road"], 2)
        self.assertGreater(1, self.rules.min_sidewalk)
        # another name, the same direction, or a two-way street is no other half.
        for other in (way(2, [100, gap, 0, gap], oneway=1, name="Another Road"), way(2, [0, gap, 100, gap], oneway=1, name="Dual Road"),
                      way(2, [100, gap, 0, gap], name="Dual Road")):
            contract, report = self.build([north, other])
            self.assertEqual(contract["segments"][0]["sl"], alone["sl"])
            self.assertNotIn("footway sides held back to the other carriageway of a dual road", report["topology"])

    def test_a_roundabout_has_no_footway_on_its_inside(self):
        ring = [10, 0, 0, 10, -10, 0, 0, -10, 10, 0]
        contract, report = self.build([way(1, ring, oneway=1, junction="roundabout")])
        open_street = self.one(oneway=1)
        for seg in contract["segments"]:
            p = seg["p"]
            # which side faces the middle (0, 0): the contract's `l` side lies toward (-dz, dx) of the edge (z positive for an eastbound one).
            toward_l = -(p[3] - p[1]) * (0 - p[0]) + (p[2] - p[0]) * (0 - p[1]) > 0
            inside, outside = ("sl", "sr") if toward_l else ("sr", "sl")
            self.assertEqual(seg[inside], 0, seg["k"])
            self.assertEqual(seg[outside], open_street[outside], seg["k"])
        self.assertEqual(report["topology"]["footway sides left out inside a roundabout"], len(contract["segments"]))
        plain, _ = self.build([way(1, ring, oneway=1)])
        self.assertTrue(all(seg["sl"] and seg["sr"] for seg in plain["segments"]))


def sway(way_id, points, **over):
    """A way as the city-file adapter hands it to the selection."""
    w = way(way_id, points, bridge=False, tunnel=False, layer="0", junction="", tags={})
    w.update(over)
    return w


class Measures(Base):
    """`streets.measures`: what the written carriageways run into. It reads the contract back and changes nothing."""

    def measured(self, ways, buildings=(), corridor=None, **kw):
        contract, report = self.build(ways, buildings=buildings, **kw)
        before = streets.contract_bytes(contract)[0]
        out = streets.measures(contract, list(buildings), self.rules, corridor=corridor,
                               origins={w["way"]: streets.lanes_origin(self.rules, w["oneway"], w["lanes"]) for w in ways})
        self.assertEqual(streets.contract_bytes(contract)[0], before)
        return contract, report, out

    def test_a_side_with_no_footway_is_measured_against_buildings(self):
        """A service way has no footway, so the footway rule never tests it
        (its counter stays at nothing); the measure does. The building
        covers 20 m of one kerb line and reaches more than the deep distance
        inside the carriageway, not the centreline."""
        half = self.build([way(1, [0, 0, 100, 0], highway="service")])[0]["segments"][0]["w"] / 2
        deep = self.rules.joins["measure"]["deepInsideM"]
        self.assertGreater(half, deep)
        building = [40, half - deep - 0.5, 60, half - deep - 0.5, 60, half + 5, 40, half + 5]
        contract, report, out = self.measured([way(1, [0, 0, 100, 0], highway="service"), way(2, [0, 500, 100, 500], lanes=1)], [building],
                                              corridor=(0, -10, 50, 10))
        self.assertEqual((contract["segments"][0]["sl"], contract["segments"][0]["sr"]), (0, 0))
        self.assertNotIn("segment sides whose carriageway meets a building outline", report["topology"])
        b = out["againstBuildings"]
        self.assertEqual((b["all"]["segmentSides"], b["all"]["segments"]), (1, 1))
        self.assertAlmostEqual(b["all"]["kerbLineInsideKm"], 0.02)
        self.assertAlmostEqual(b["all"]["insideByDeepOrMoreKm"], 0.02)
        self.assertEqual(b["all"]["centrelineInsideKm"], 0)
        self.assertAlmostEqual(b["all"]["drawnKm"], 0.2)
        # the corridor holds half of the first way and half of the building's length.
        self.assertAlmostEqual(b["corridor"]["kerbLineInsideKm"], 0.01)
        self.assertAlmostEqual(b["corridor"]["drawnKm"], 0.05)
        self.assertEqual(b["corridor"]["segmentSides"], 1)
        self.assertEqual(b["byClass"]["service"]["kerbLineInsideKm"], b["all"]["kerbLineInsideKm"])
        self.assertEqual(b["byClass"]["residential"]["kerbLineInsideKm"], 0)
        self.assertEqual(b["byLanesOrigin"]["untagged"]["kerbLineInsideKm"], b["all"]["kerbLineInsideKm"])
        self.assertEqual(b["byLanesOrigin"]["tag-not-written"]["kerbLineInsideKm"], 0)
        self.assertEqual([(w["way"], w["kerbLineInsideMetres"]) for w in b["ways"]], [("1", 20.0)])

    def test_a_building_clear_of_the_kerb_line_is_not_counted(self):
        half = self.build([way(1, [0, 0, 100, 0], highway="service")])[0]["segments"][0]["w"] / 2
        _, _, out = self.measured([way(1, [0, 0, 100, 0], highway="service")], [[40, half + 0.5, 60, half + 0.5, 60, half + 5, 40, half + 5]])
        self.assertEqual((out["againstBuildings"]["all"]["segmentSides"], out["againstBuildings"]["all"]["kerbLineInsideKm"]), (0, 0))
        self.assertEqual(out["againstBuildings"]["ways"], [])

    def test_carriageways_that_overlap_are_counted_by_how_their_ways_meet(self):
        m = self.rules.joins["measure"]
        w = self.build([way(1, [0, 0, 100, 0], oneway=1)])[0]["segments"][0]["w"]
        # two parallel ways with no vertex in common, their bands overlapping by more than the least: both lengths count.
        apart = w - m["overlapMinM"] - 0.5
        _, _, out = self.measured([way(1, [0, 0, 100, 0], oneway=1), way(2, [100, apart, 0, apart], oneway=1)])
        c = out["againstCarriageways"]
        self.assertAlmostEqual(c["all"]["noSharedVertex"], 0.2)
        self.assertEqual((c["all"]["beyondSharedVertex"], c["all"]["atSharedVertex"]), (0, 0))
        self.assertEqual([(r["ways"], r["kind"], r["allMetres"]) for r in c["pairs"]], [(["1", "2"], "noSharedVertex", 200.0)])
        # bands that touch by less than the least, and ways that cross square, are not counted.
        _, _, out = self.measured([way(1, [0, 0, 100, 0], oneway=1), way(2, [100, w - m["overlapMinM"] + 0.1, 0, w - m["overlapMinM"] + 0.1], oneway=1),
                                   way(3, [50, -50, 50, 50], oneway=1)])
        self.assertEqual(out["againstCarriageways"]["all"], {kind: 0 for kind in streets.OVERLAP_KINDS})
        # two ways leaving one vertex at a narrow angle: an overlap near the vertex is two streets meeting, further off it is not.
        reach = m["junctionReachM"]
        far = 4 * reach
        _, _, out = self.measured([way(1, [0, 0, far, 0], oneway=1), way(2, [0, 0, far, w / 4], oneway=1)])
        c = out["againstCarriageways"]["all"]
        self.assertEqual(c["noSharedVertex"], 0)
        self.assertAlmostEqual(c["atSharedVertex"], 2 * reach / 1000, delta=2 * m["sampleSpacingM"] / 1000)
        self.assertAlmostEqual(c["beyondSharedVertex"], 2 * (far - reach) / 1000, delta=2 * m["sampleSpacingM"] / 1000)

    def test_a_held_back_footway_is_a_width_of_no_table(self):
        table = self.table()
        full = self.build([way(1, [0, 0, 100, 0])])[0]["segments"][0]
        self.assertGreater(full["sl"], 0)
        self.assertEqual(streets.footways_off_the_table({"segments": [full]}, self.rules, table)["segmentSides"], 0)
        edge = full["w"] / 2 + full["sl"] - 1
        contract, _ = self.build([way(1, [0, 0, 100, 0])], buildings=[[-10, edge, 110, edge, 110, edge + 20, -10, edge + 20], [-10, -edge, 110, -edge, 110, -edge - 20, -10, -edge - 20]])
        off = streets.footways_off_the_table(contract, self.rules, table)
        self.assertEqual((off["segmentSides"], off["distinctWidths"]), (2, 1))
        self.assertAlmostEqual(off["narrowestM"], full["sl"] - 1, places=2)
        self.assertIn(full["sl"], off["tableWidthsM"])


class Selection(Base):
    def pick(self, ways, **kw):
        buildings = kw.pop("buildings", ())
        chosen, report = streets.select(source(ways, buildings=buildings), self.rules, **kw)
        return [w["way"] for w in chosen["ways"]], {u["rule"]: u for u in report["undrawn"]}, report, chosen

    def test_every_rule_is_named_in_order_and_counted(self):
        sel = self.rules.selection
        self.assertEqual(set(sel["order"]), set(sel["rules"]))
        _, undrawn, report, _ = self.pick([sway(1, [0, 0, 100, 0])])
        self.assertEqual(list(undrawn), sel["order"])
        self.assertTrue(all(u["ways"] == 0 for u in undrawn.values()))
        self.assertEqual(report["drawn"]["ways"], 1)

    def test_a_class_that_is_no_vehicle_way_is_undrawn_and_loses_no_ribbon(self):
        street = sway(1, [0, 0, 100, 0])
        # a width tag draws none of them: only a drawn non-vehicle class passes the class rule.
        others = [sway(2 + i, [0, 10 + i, 100, 10 + i], highway=hw, width=5.0) for i, hw in enumerate(("footway", "steps", "cycleway", "path", "corridor", "busway", "track"))]
        drawn, undrawn, _, _ = self.pick([street] + others)
        self.assertEqual(drawn, ["1"])
        self.assertEqual(undrawn["class"]["ways"], len(others))
        self.assertEqual(undrawn["class"]["atGradeVehicleWays"], 0)
        self.assertEqual(self.rules.drawn_non_vehicle, {"pedestrian"})
        self.assertIn("pedestrian", self.rules.unpaved_classes, "the engine's own options leave the class unpaved")

    def test_a_pedestrian_street_is_drawn_only_with_its_own_width_tag(self):
        street = sway(1, [0, 0, 100, 0])
        tagged = sway(2, [0, 0, 0, 80], highway="pedestrian", width=12.5, name="Mall")
        untagged = sway(3, [100, 0, 100, 80], highway="pedestrian", name="Lane Mall")
        drawn, undrawn, report, chosen = self.pick([street, tagged, untagged])
        self.assertEqual(drawn, ["1", "2"])
        self.assertEqual((undrawn["no-width"]["ways"], undrawn["class"]["ways"]), (1, 0))
        ped = report["drawnNonVehicle"]
        self.assertEqual((ped["ways"], ped["segments"], ped["km"]), (1, 1, 0.08))
        self.assertEqual(ped["heldForWidth"], [{"way": "3", "name": "Lane Mall", "metres": 80}])
        self.assertIn("no width in survey or table", self.rules.selection["rules"]["no-width"])
        # the segment: one lane of no direction as wide as the tag, no motor lane, no footway, street type none, numbered after the vehicle segments.
        contract, report = streets.build(chosen, self.rules, self.table(), flush=self.rules.flush_classes)
        self.assertEqual(contract["flushHighways"], ["pedestrian"])
        seg = next(s for s in contract["segments"] if s["hw"] == "pedestrian")
        self.assertEqual((seg["w"], seg["ll"], seg["sl"], seg["sr"], seg["sw"], seg["st"], seg["kmh"]), (12.5, [[0, "pedestrian", 12.5, 0, 0]], 0, 0, 0, "none", None))
        self.assertEqual(seg["id"], "testville-seg-1")
        self.assertEqual(report["tiers"]["width"], {"survey": {"segments": 1, "km": 0.08}})
        self.assertEqual(report["flushHighways"], ["pedestrian"])
        # it is not paved by the engine's options: it cuts no vehicle edge and makes no junction record.
        alone, _ = streets.build(dict(chosen, ways=[w for w in chosen["ways"] if w["highway"] != "pedestrian"]), self.rules, self.table())
        self.assertEqual([s for s in contract["segments"] if s["hw"] != "pedestrian"], alone["segments"])
        self.assertNotIn("flushHighways", alone)

    def test_a_flush_segment_without_its_own_width_is_refused(self):
        with self.assertRaises(common.BuildError):
            self.build([way(1, [0, 0, 100, 0]), way(2, [0, 0, 0, 80], highway="pedestrian")], flush=["pedestrian"])
        # a scratch build of every way (no flush class) still writes the placeholder, INFERRED.
        contract, report = self.build([way(1, [0, 0, 100, 0]), way(2, [0, 0, 0, 80], highway="pedestrian")])
        self.assertNotIn("flushHighways", contract)
        self.assertEqual(report["tiers"]["width"], {"inferred": {"segments": 1, "km": 0.08}})

    def test_vehicle_segments_keep_their_ids_when_pedestrian_streets_are_drawn(self):
        ways = [way(10, [0, 0, 50, 0, 100, 0]), way(30, [100, 0, 100, 50]), way(20, [50, 0, 50, -60], highway="pedestrian", width=8.0)]
        contract, _ = self.build(ways, flush=["pedestrian"])
        keys = [s["k"] for s in contract["segments"]]
        self.assertEqual(keys, sorted(keys))
        ids = {s["k"]: s["id"] for s in contract["segments"]}
        self.assertEqual(ids, {"sf-street-10:0": "testville-seg-0", "sf-street-10:1": "testville-seg-1", "sf-street-30:0": "testville-seg-2", "sf-street-20:0": "testville-seg-3"})
        without, _ = self.build(ways[:2])
        self.assertEqual([s for s in contract["segments"] if s["hw"] != "pedestrian"], without["segments"])

    def test_a_pedestrian_street_across_a_carriageway_away_from_a_node_is_held(self):
        snap = self.rules.node_snap
        street = sway(1, [0, 0, 100, 0])
        across = sway(2, [50, -40, 50, 40], highway="pedestrian", width=6.0)  # crosses the street's one edge mid-way
        onto = sway(3, [70, 40, 70, snap / 2], highway="pedestrian", width=6.0)  # ends on it, mid-edge, within the snap
        at_vertex = sway(4, [100, 0, 100, 60], highway="pedestrian", width=6.0)  # meets it at its end: a node
        near_end = sway(5, [0, 40, snap / 2, snap / 2], highway="pedestrian", width=6.0)  # ends within the snap of the street's end
        drawn, undrawn, report, _ = self.pick([street, across, onto, at_vertex, near_end])
        self.assertEqual(drawn, ["1", "4", "5"])
        self.assertEqual(undrawn["crossing-off-node"]["ways"], 2)
        self.assertEqual([r["way"] for r in report["drawnNonVehicle"]["heldOffNode"]], ["2", "3"])
        # the rule reads drawn vehicle ways only: a footway or an undrawn street crossed is no carriageway.
        indoor = sway(6, [0, 200, 100, 200], tags={"indoor": "yes"})
        over = sway(7, [50, 160, 50, 240], highway="pedestrian", width=6.0)
        drawn, undrawn, report, _ = self.pick([indoor, over])
        self.assertEqual(drawn, ["7"])
        # a way an earlier rule took is listed as crossing, by that rule.
        indoor_ped = sway(8, [50, -40, 50, 40], highway="pedestrian", width=6.0, tags={"indoor": "yes"})
        _, undrawn, report, _ = self.pick([street, indoor_ped])
        self.assertEqual(undrawn["crossing-off-node"]["ways"], 0)
        self.assertEqual(report["drawnNonVehicle"]["crossingOffNodeBeforeOtherRules"]["list"], [{"way": "8", "name": "Street 8", "metres": 80, "heldBy": "enclosed"}])

    def test_a_pedestrian_street_changes_no_vehicle_way(self):
        """`structure-only` and `driveway-stub` read the vehicle ways alone: a
        pedestrian street joined to a driveway's loose end or to a group of
        controlled-access ways leaves each as it is without it."""
        a = sway(1, [0, 0, 50, 0, 100, 0])
        stub = sway(3, [50, 0, 50, 20], highway="service", tags={"service": "driveway"})
        mall = sway(4, [50, 20, 50, 80], highway="pedestrian", width=10.0)
        deck = sway(5, [0, 500, 100, 500], highway="motorway", bridge=True, sep=True)
        between = sway(6, [100, 500, 200, 500], highway="motorway")
        plaza = sway(7, [200, 500, 300, 500], highway="pedestrian", width=10.0)
        street = sway(8, [300, 500, 400, 500])
        drawn, undrawn, _, _ = self.pick([a, stub, mall, deck, between, plaza, street])
        self.assertEqual(drawn, ["1", "4", "7", "8"])
        self.assertEqual((undrawn["driveway-stub"]["ways"], undrawn["structure-only"]["ways"]), (1, 1))

    def test_a_bridge_or_a_tunnel_of_every_class_is_undrawn_and_was_never_a_ribbon(self):
        ways = [sway(1, [0, 0, 100, 0]), sway(2, [0, 10, 100, 10], bridge=True, sep=True, layer="1"), sway(3, [0, 20, 100, 20], tunnel=True, sep=True, highway="motorway"),
                sway(4, [0, 30, 100, 30], bridge=True, sep=True, highway="service")]
        drawn, undrawn, _, _ = self.pick(ways)
        self.assertEqual(drawn, ["1"])
        self.assertEqual((undrawn["structure"]["ways"], undrawn["structure"]["atGradeVehicleWays"]), (3, 0))

    def test_a_layer_tag_alone_is_drawn_at_grade_and_listed(self):
        drawn, _, report, chosen = self.pick([sway(1, [0, 0, 100, 0], sep=True, layer="1", name="Raised Street")])
        self.assertEqual(drawn, ["1"])
        self.assertEqual(report["drawnAtGradeWithALayerTag"], [{"way": "1", "name": "Raised Street", "class": "residential", "layer": "1"}])
        self.assertFalse(chosen["ways"][0]["sep"])
        contract, _ = streets.build(chosen, self.rules, self.table())
        self.assertEqual([seg["sep"] for seg in contract["segments"]], [0])

    def test_indoor_and_a_level_off_the_ground_are_undrawn_and_covered_is_not(self):
        ways = [sway(1, [0, 0, 100, 0], tags={"covered": "yes"}), sway(2, [0, 10, 100, 10], tags={"indoor": "yes"}), sway(3, [0, 20, 100, 20], tags={"level": "-1"}),
                sway(4, [0, 30, 100, 30], tags={"level": "0"}), sway(5, [0, 40, 100, 40], tags={"indoor": "no"})]
        drawn, undrawn, _, _ = self.pick(ways)
        self.assertEqual(drawn, ["1", "4", "5"])
        self.assertEqual((undrawn["enclosed"]["ways"], undrawn["enclosed"]["atGradeVehicleWays"]), (2, 2))

    def test_a_way_through_a_building_is_undrawn_by_its_tag_or_by_its_share_inside(self):
        hall = [20, -5, 80, -5, 80, 5, 20, 5]
        share = self.rules.joins["insideBuildingsShare"]
        through = sway(1, [0, 0, 100, 0])  # 60 of its 100 m inside
        self.assertGreater(60 / 100, share)
        beside = sway(2, [0, 0, 30, 0])  # 10 of its 30 m inside
        self.assertLess(10 / 30, share)
        passage = sway(3, [0, 50, 100, 50], tags={"tunnel": "building_passage"})
        drawn, undrawn, _, _ = self.pick([through, beside, passage], buildings=[hall])
        self.assertEqual(drawn, ["2"])
        self.assertEqual(undrawn["inside-buildings"]["ways"], 2)

    def test_a_way_shorter_than_the_node_snap_is_a_sliver(self):
        snap = self.rules.node_snap
        drawn, undrawn, _, _ = self.pick([sway(1, [0, 0, snap / 2, 0]), sway(2, [0, 10, snap * 2, 10])])
        self.assertEqual(drawn, ["2"])
        self.assertEqual(undrawn["sliver"]["ways"], 1)

    def test_controlled_access_ways_joined_only_to_structures_are_undrawn(self):
        deck = sway(1, [0, 0, 100, 0], highway="motorway", bridge=True, sep=True)
        between = sway(2, [100, 0, 200, 0], highway="motorway")
        ramp = sway(3, [200, 0, 300, 20], highway="motorway_link")
        # the same shape with a street on the end of the ramp: an at-grade road, drawn.
        deck2 = sway(4, [0, 500, 100, 500], highway="motorway", bridge=True, sep=True)
        between2 = sway(5, [100, 500, 200, 500], highway="motorway")
        ramp2 = sway(6, [200, 500, 300, 520], highway="motorway_link")
        street = sway(7, [300, 520, 400, 520])
        # controlled access that touches no structure: drawn.
        alone = sway(8, [0, 900, 100, 900], highway="motorway")
        drawn, undrawn, _, _ = self.pick([deck, between, ramp, deck2, between2, ramp2, street, alone])
        self.assertEqual(drawn, ["5", "6", "7", "8"])
        self.assertEqual((undrawn["structure-only"]["ways"], undrawn["structure-only"]["atGradeVehicleWays"]), (2, 2))

    def test_a_driveway_with_a_loose_end_is_a_stub_and_a_through_one_is_not(self):
        a, b = sway(1, [0, 0, 20, 0, 50, 0, 80, 0, 100, 0]), sway(2, [0, 50, 80, 50, 100, 50])
        tag = {"service": "driveway"}
        stub = sway(3, [50, 0, 50, 20], highway="service", tags=tag)
        through = sway(4, [80, 0, 80, 50], highway="service", tags=tag)
        alley = sway(5, [20, 0, 20, 20], highway="service", tags={"service": "alley"})
        drawn, undrawn, _, _ = self.pick([a, b, stub, through, alley])
        self.assertEqual(drawn, ["1", "2", "4", "5"])
        self.assertEqual(undrawn["driveway-stub"]["ways"], 1)

    def test_lost_ribbon_is_reported_whole_and_inside_the_corridor(self):
        inside = sway(1, [0, 0, 40, 0, 100, 0], tags={"indoor": "yes"})
        outside = sway(2, [0, 500, 100, 500], tags={"indoor": "yes"})
        _, undrawn, report, _ = self.pick([inside, outside, sway(3, [0, 10, 100, 10])], corridor=(-10, -10, 60, 60))
        u = undrawn["enclosed"]
        self.assertEqual((u["atGradeVehicleWays"], u["atGradeVehicleKm"]), (2, 0.2))
        # the first way's first edge has its middle in the box; its second, from x 40 to 100, does not.
        self.assertEqual((u["atGradeVehicleMetresInCorridor"], u["atGradeVehicleWaysInCorridor"]), (40, ["1"]))
        self.assertEqual(report["corridor"], {"minX": -10, "minZ": -10, "maxX": 60, "maxZ": 60})
        self.assertEqual(report["cityFile"]["atGradeVehicleWays"], 3)


class TrackedContract(Base):
    """Sydney's tracked contract (public/data/sydney/sydney-street-city.json.gz) against its builder and its city file."""

    FILE = os.path.join(REPO, "public", "data", "sydney", "sydney-street-city.json.gz")
    NOTICE = os.path.join(REPO, "public", "data", "sydney", "sydney-street-city.NOTICE.txt")

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.doc = city_file("sydney")
        with gzip.open(cls.FILE, "rb") as f:
            cls.contract = json.load(f)
        spec = importlib.util.spec_from_file_location("build_streets", os.path.join(WORLD_DATA, "build-streets.py"))
        cls.cli = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.cli)
        cls.corridor = cls.cli.walk_corridor(common.City("sydney"))
        cls.chosen, cls.selection = streets.select(streets.source_of_osm_city_file(cls.doc, cls.rules), cls.rules, corridor=cls.corridor)

    def test_the_tracked_file_is_what_the_builder_writes_today(self):
        contract, _ = streets.build(self.chosen, self.rules, self.table(), flush=self.rules.flush_classes)
        with open(self.FILE, "rb") as f:
            tracked = f.read()
        self.assertEqual(common.sha256_bytes(streets.contract_bytes(contract)[0]), common.sha256_bytes(tracked), "rebuild: python3 -I scripts/world-data/build-streets.py --city sydney --write")
        with open(self.NOTICE, encoding="utf-8") as f:
            notice = f.read()
        self.assertIn(f"Output sha256: {common.sha256_bytes(tracked)} (sydney-street-city.json.gz, {len(tracked)} bytes)", notice)
        lock = common.load_lock(common.City("sydney"))
        self.assertIn(f"Source sha256: {lock['sources']['osm-extract']['sha256']}", notice)
        flat = " ".join(notice.split())
        for needed in ("ODbL", "OpenStreetMap contributors", "WIDTHS ARE ESTIMATES", "jurisdiction table not yet authored", "State-route lane width", "inferred", "walk corridor"):
            self.assertIn(needed, flat)
        # a lane count the tag does not give is never counted as survey: the survey line is the ways written as tagged.
        roads = {str(r.get("way", r["id"])): r for r in self.doc["roads"]}
        prefix = self.rules.contract["streetIdPrefix"]
        # a pedestrian street's one lane is no lane count: only vehicle segments are counted.
        vehicle = [s for s in self.contract["segments"] if s["hw"] in self.rules.vehicle_classes]
        as_tagged = [s for s in vehicle if roads[s["sid"][len(prefix):]].get("lanes") == s["ln"]]
        tagged = [s for s in vehicle if roads[s["sid"][len(prefix):]].get("lanes")]
        self.assertRegex(flat, rf"lanes survey {len(as_tagged)} segments ")
        self.assertGreater(len(tagged), len(as_tagged))
        self.assertIn(f"Lane counts that are not the way's tag. {len(tagged) - len(as_tagged)} segments ", flat)
        for rule in self.rules.selection["order"]:
            self.assertRegex(notice, rf"(?m)^  {re.escape(rule)}\s+\d+ ways")

    def test_the_notice_carries_the_measures_of_the_tracked_file(self):
        """Carriageways against buildings and against each other, and footway
        widths of no table: the NOTICE's figures are the measures of the
        tracked contract, every segment side, footway or none."""
        rings, _ = streets.building_rings(self.doc, {"building outlines below ground (not a building line)": 0})
        measured = streets.measures(self.contract, rings, self.rules, corridor=self.corridor)
        b, c = measured["againstBuildings"], measured["againstCarriageways"]
        off = streets.footways_off_the_table(self.contract, self.rules, self.table())
        with open(self.NOTICE, encoding="utf-8") as f:
            flat = " ".join(f.read().split())
        for needed in (
            f"inside a building outline on {b['all']['segmentSides']} segment sides of {b['all']['segments']} segments: {b['all']['kerbLineInsideKm']} km of the {b['all']['drawnKm']} km drawn",
            f"In the walk corridor: {b['corridor']['segmentSides']} sides of {b['corridor']['segments']} segments, {b['corridor']['kerbLineInsideKm']} km of {b['corridor']['drawnKm']} km",
            "whether or not it has a footway",
            f"Counted from both ways: {c['all']['noSharedVertex']} km where the two ways share no vertex",
            f"In the walk corridor: {c['corridor']['noSharedVertex']} km, {c['corridor']['beyondSharedVertex']} km and {c['corridor']['atSharedVertex']} km.",
            f"so {off['segmentSides']} segment sides carry a footway width that is no entry of the table and no surveyed value: {off['distinctWidths']} distinct widths",
            "nothing is narrowed or moved for it",
        ):
            self.assertIn(needed, flat)
        # the footway rule's own counter is far under the measure: it never tests a side without a footway.
        self.assertGreater(b["all"]["segmentSides"], 0)
        footwayless = sum(1 for s in self.contract["segments"] if not (s["sl"] or s["sr"]))
        self.assertGreater(footwayless, 0)

    def test_every_segment_is_an_at_grade_vehicle_way_or_pedestrian_street_of_the_city_file(self):
        roads = {}
        for r in self.doc["roads"]:
            roads.setdefault(str(r.get("way", r["id"])), r)
        prefix = self.rules.contract["streetIdPrefix"]
        extent = self.doc["meta"]["extent"]
        keys = [s["k"] for s in self.contract["segments"]]
        self.assertEqual(keys, sorted(keys))
        self.assertEqual(len(set(keys)), len(keys))
        for s in self.contract["segments"]:
            self.assertTrue(s["sid"].startswith(prefix), s["sid"])
            road = roads.get(s["sid"][len(prefix):])
            self.assertIsNotNone(road, f"{s['sid']} is no way of the city file")
            self.assertFalse(road["bridge"] or road["tunnel"], s["k"])
            self.assertEqual(self.rules.fold(road["highway"]), s["hw"], s["k"])
            if s["hw"] in self.rules.vehicle_classes:
                self.assertNotIn(s["hw"], self.rules.unpaved_classes, s["k"])
                # every lane of a vehicle segment is a moving lane.
                self.assertTrue(s["ll"] and all(lane[4] == 1 and lane[1] == "through" for lane in s["ll"]), s["k"])
            else:
                # no other class: a segment that is no vehicle way is of a flush class.
                self.assertIn(s["hw"], self.contract["flushHighways"], s["k"])
            self.assertEqual((s["sep"], s["ped"]), (0, 1), s["k"])
            self.assertEqual(streets.identity_failures(s), [], s["k"])
            # the city file writes a coordinate to its tenth of a metre: a vertex cut on the extent's edge may round that far past it.
            for x, z in (s["p"][:2], s["p"][2:]):
                self.assertTrue(common.num(extent["minX"]) <= x <= common.num(extent["maxX"]) and common.num(extent["minZ"]) <= z <= common.num(extent["maxZ"]), (s["k"], x, z))

    def test_the_selections_counts_have_the_city_files_denominators(self):
        sel = self.selection
        ways = {str(r.get("way", r["id"])) for r in self.doc["roads"]}
        self.assertEqual(sel["cityFile"]["ways"], len(ways))
        self.assertEqual(sel["drawn"]["ways"] + sum(u["ways"] for u in sel["undrawn"]), len(ways))
        at_grade = {str(r.get("way", r["id"])) for r in self.doc["roads"] if self.rules.fold(r["highway"]) in self.rules.vehicle_classes and not (r["bridge"] or r["tunnel"])}
        self.assertEqual(sel["cityFile"]["atGradeVehicleWays"], len(at_grade))
        self.assertEqual(sel["drawn"]["atGradeVehicleWays"] + sum(u["atGradeVehicleWays"] for u in sel["undrawn"]), len(at_grade))
        self.assertEqual({s["sid"].rsplit("-", 1)[1] for s in self.contract["segments"]}, {w["way"] for w in self.chosen["ways"]})
        by_rule = {u["rule"]: u for u in sel["undrawn"]}
        # a bridge or a tunnel was never a ribbon, and a class that is no vehicle way never one either.
        self.assertEqual((by_rule["structure"]["atGradeVehicleWays"], by_rule["class"]["atGradeVehicleWays"]), (0, 0))
        drawable = self.rules.vehicle_classes | self.rules.drawn_non_vehicle
        self.assertEqual(by_rule["structure"]["ways"], sum(1 for w in ways if any((r["bridge"] or r["tunnel"]) and self.rules.fold(r["highway"]) in drawable
                                                                                 for r in self.doc["roads"] if str(r.get("way", r["id"])) == w)))

    def test_every_junction_record_says_whether_its_position_is_surveyed(self):
        signals = {(x, z) for x, z in self.doc["signals"]}
        records = self.contract["intersections"]
        self.assertGreater(len(records), 0)
        for i in records:
            self.assertIn(i["tier"], ("survey", "inferred"), i["id"])
            self.assertEqual(i["tier"] == "survey", (i["x"], i["z"]) in signals, i["id"])
            self.assertGreaterEqual(i["moved"], 0 if i["tier"] == "survey" else 1, i["id"])
        with open(self.NOTICE, encoding="utf-8") as f:
            flat = " ".join(f.read().split())
        on_vertex = sum(1 for s in signals if any((i["x"], i["z"]) == s for i in records))
        moved = sum(i["moved"] for i in records)
        # resolved and unresolved signals add up to the city file's, and the NOTICE says each.
        self.assertIn(f"The city file carries {len(self.doc['signals'])} traffic-signal nodes", flat)
        self.assertIn(f"{moved} are moved onto one", flat)
        self.assertIn(f"{len(self.doc['signals']) - moved - on_vertex} have no such vertex in reach (unresolved, left out)", flat)
        self.assertIn(f"They make {len(records)} junction records", flat)

    def test_pedestrian_streets_are_drawn_flush_at_their_surveyed_width_only(self):
        """The contract declares the class flush, and every segment of it is a
        surface of no traffic as wide as its way's own width tag: no
        footway, no motor lane, street type none. No other class that is no
        vehicle way is in it. See native/README.md, 'Pedestrian streets'."""
        self.assertEqual(self.contract["flushHighways"], ["pedestrian"])
        self.assertEqual({s["hw"] for s in self.contract["segments"]} - self.rules.vehicle_classes, {"pedestrian"})
        widths = {w["way"]: w["width"] for w in self.chosen["ways"]}
        prefix = self.rules.contract["streetIdPrefix"]
        vehicle = [s for s in self.contract["segments"] if s["hw"] in self.rules.vehicle_classes]
        ped = [s for s in self.contract["segments"] if s["hw"] == "pedestrian"]
        self.assertGreater(len(ped), 0)
        for s in ped:
            tag = widths[s["sid"][len(prefix):]]
            self.assertTrue(tag, f"{s['k']}: drawn with no width tag")
            self.assertEqual(round(s["w"] * streets.CM_PER_M), streets.ceil_cm(self.rules, tag), s["k"])
            self.assertEqual((s["sl"], s["sr"], s["sw"], s["st"], s["ln"]), (0, 0, 0, "none", 1), s["k"])
            self.assertEqual([lane[0] for lane in s["ll"]] + [lane[4] for lane in s["ll"]], [0, 0], s["k"])
            self.assertEqual(sum(s[key] for key in ("pl", "pr", "cl", "cr", "cbl", "cbr", "shl", "shr")), 0, s["k"])
        # vehicle segments are numbered first, in key order; pedestrian streets after them.
        number = lambda s: int(s["id"].rsplit("-", 1)[1])  # noqa: E731
        self.assertEqual(sorted(number(s) for s in vehicle), list(range(len(vehicle))))
        self.assertEqual(sorted(number(s) for s in ped), list(range(len(vehicle), len(vehicle) + len(ped))))
        self.assertEqual([s["id"] for s in sorted(ped, key=lambda s: s["k"])], [s["id"] for s in sorted(ped, key=number)])
        # every pedestrian way of the city file is drawn or held by a named rule; none drawn at the placeholder lane width.
        ped_report = self.selection["drawnNonVehicle"]
        self.assertEqual((ped_report["ways"], ped_report["segments"]), (len({s["sid"] for s in ped}), len(ped)))
        self.assertEqual(self.selection["cityFile"]["byClass"]["pedestrian"]["ways"],
                         ped_report["ways"] + sum(u["byClass"].get("pedestrian", {}).get("ways", 0) for u in self.selection["undrawn"]))
        self.assertNotIn("pedestrian", next(u for u in self.selection["undrawn"] if u["rule"] == "class")["byClass"])
        with open(self.NOTICE, encoding="utf-8") as f:
            flat = " ".join(f.read().split())
        self.assertIn(f"{ped_report['ways']} ways ({ped_report['km']} km, {ped_report['segments']} segments) are drawn", flat)
        self.assertIn("No width in survey or table.", flat)
        for row in ped_report["heldForWidth"]:
            self.assertTrue(row["name"] in flat or row["way"] in flat, row)


class Adapters(Base):
    def test_a_cut_ways_pieces_are_one_way_with_one_run_of_edges(self):
        roads = [
            {"id": "77-p2", "way": 77, "highway": "primary", "oneway": True, "name": "Cut Street", "points": [20, 0, 30, 0], "layer": "0", "bridge": False, "tunnel": False},
            {"id": 77, "highway": "primary", "oneway": True, "name": "Cut Street", "lanes": 2, "points": [0, 0, 10, 0], "layer": "0", "bridge": False, "tunnel": False},
            {"id": 5, "highway": "service", "oneway": False, "name": "", "points": [0, 9, 9, 9], "layer": "-1", "bridge": False, "tunnel": True},
        ]
        tags = {"77": {"parking:both": "lane", "parking:both:orientation": "parallel", "cycleway:left": "lane", "width": "7.5 m"}}
        doc = {"meta": {"city": {"id": "testville"}, "streetDesign": {"wayTags": {"byId": tags}}}, "roads": roads, "signals": [], "crossingWays": [],
               "streetPoints": {"features": {"crossingNode": {"n": 1, "xz": [1, 2], "attr": "S"}}}, "detailBuildings": [{"points": [0, 0, 1, 0, 1, 1], "layer": "-1"}]}
        src = streets.source_of_osm_city_file(doc, self.rules)
        self.assertEqual([w["way"] for w in src["ways"]], ["5", "77"])
        cut = src["ways"][1]
        self.assertEqual(cut["polylines"], [[0, 0, 10, 0], [20, 0, 30, 0]])
        self.assertEqual((cut["oneway"], cut["lanes"], cut["width"], cut["parking"], cut["cycle"]), (1, 2, 7.5, {"left": "parallel", "right": "parallel"}, {"left": "lane"}))
        self.assertTrue(src["ways"][0]["sep"])
        self.assertEqual(src["buildings"], [])
        self.assertEqual(src["crossingNodes"], [[1, 2, "S"]])
        contract, _ = streets.build(src, self.rules, self.table())
        self.assertEqual([(s["k"], s["sid"]) for s in contract["segments"] if s["hw"] == "primary"], [("sf-street-77:0", "sf-street-77"), ("sf-street-77:1", "sf-street-77")])

    def test_a_record_whose_way_is_not_a_way_id_is_refused(self):
        doc = {"meta": {"city": {"id": "t"}, "streetDesign": {"wayTags": {"byId": {}}}}, "roads": [{"id": "abc", "highway": "primary", "oneway": False, "points": [0, 0, 1, 0]}]}
        with self.assertRaises(common.BuildError):
            streets.source_of_osm_city_file(doc, self.rules)

    def test_sidewalk_tags_by_side(self):
        s = lambda *a: streets.sidewalk_sides(self.rules, *a)  # noqa: E731
        self.assertEqual(s("both"), {"left": True, "right": True})
        self.assertEqual(s("left"), {"left": True, "right": False})
        self.assertEqual(s("no"), {"left": False, "right": False})
        self.assertEqual(s(""), {"left": None, "right": None})
        self.assertEqual(s("separate", "separate", "no"), {"left": True, "right": False})


class RealCityFiles(Base):
    """The two city files of the repository, built in memory."""

    def check(self, contract, road_ways):
        keys = [s["k"] for s in contract["segments"]]
        self.assertEqual(keys, sorted(keys))
        self.assertEqual(len(set(keys)), len(keys))
        prefix = self.rules.contract["streetIdPrefix"]
        for s in contract["segments"]:
            self.assertEqual(tuple(sorted(s)), streets.SEGMENT_KEYS)
            self.assertEqual(streets.identity_failures(s), [], s["k"])
            self.assertTrue(s["sid"].startswith(prefix) and s["sid"][len(prefix):] in road_ways, s["sid"])
            self.assertTrue(s["k"].startswith(s["sid"] + ":"))
            self.assertEqual(len(s["p"]), 4)
            self.assertNotEqual(s["p"][:2], s["p"][2:])
        ends = {(s["p"][0], s["p"][1]) for s in contract["segments"]} | {(s["p"][2], s["p"][3]) for s in contract["segments"]}
        for i in contract["intersections"]:
            self.assertIn((i["x"], i["z"]), ends)

    def test_sydney(self):
        doc = city_file("sydney")
        src = streets.source_of_osm_city_file(doc, self.rules)
        first, report = streets.build(src, self.rules, self.table())
        # every `sid` is a way of the city file: a record's own id, or the way a piece names.
        road_ways = {str(r.get("way", r["id"])) for r in doc["roads"]}
        self.assertTrue(all(w.isdigit() for w in road_ways))
        self.check(first, road_ways)
        self.assertEqual({s["sid"] for s in first["segments"]}, {"sf-street-" + w for w in road_ways})
        self.assertEqual(len(first["crossings"]), len(doc["crossingWays"]))
        self.assertEqual(report["identities"]["failures"], 0)
        # the same input gives the same bytes, and the gzip header carries no time.
        again, _ = streets.build(streets.source_of_osm_city_file(city_file("sydney"), self.rules), self.rules, self.table())
        a, b = streets.contract_bytes(first)[0], streets.contract_bytes(again)[0]
        self.assertEqual(a, b)
        self.assertEqual(a[4:8], bytes(4))

    def test_san_francisco_read_as_openstreetmap(self):
        doc = city_file("sf")
        contract, report = streets.build(streets.source_of_sf_city_file(doc, self.rules), self.rules, self.table())
        self.check(contract, {str(r["id"]) for r in doc["roads"]})
        self.assertEqual(len(contract["crossingNodes"]), doc["streetPoints"]["features"]["crossingNode"]["n"])
        self.assertIn("ESTIMATES", report["widths"])


class CommandLine(unittest.TestCase):
    def run_builder(self, *args):
        return subprocess.run([sys.executable, "-I", os.path.join(WORLD_DATA, "build-streets.py"), *args], capture_output=True, text=True)

    def test_it_writes_nothing_under_public(self):
        before = sorted(os.listdir(os.path.join(REPO, "public", "data", "sydney")))
        r = self.run_builder("--city", "sydney", "--out", os.path.join(REPO, "public", "data", "sydney"))
        self.assertEqual(r.returncode, 1)
        self.assertIn("inside public/", r.stderr)
        self.assertEqual(sorted(os.listdir(os.path.join(REPO, "public", "data", "sydney"))), before)

    def test_write_takes_a_city_and_no_variant(self):
        before = sorted(os.listdir(os.path.join(REPO, "public", "data", "sydney")))
        for extra in (["--all-ways"], ["--no-footprint-clamp"]):
            r = self.run_builder("--city", "sydney", "--write", *extra)
            self.assertEqual(r.returncode, 1, extra)
            self.assertIn("no variant", r.stderr)
        r = self.run_builder("--score-sf", "--write")
        self.assertEqual(r.returncode, 1)
        self.assertEqual(sorted(os.listdir(os.path.join(REPO, "public", "data", "sydney"))), before)

    def test_a_scratch_build_is_the_tracked_contract_and_all_ways_is_not(self):
        tracked = common.sha256_file(os.path.join(REPO, "public", "data", "sydney", "sydney-street-city.json.gz"))
        with tempfile.TemporaryDirectory() as tmp:
            r = self.run_builder("--city", "sydney", "--out", tmp)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertIn("undrawn [structure]", r.stdout)
            self.assertEqual(common.sha256_file(os.path.join(tmp, "sydney-street-city.json.gz")), tracked)
            self.assertEqual(os.listdir(tmp).count("sydney-street-city.NOTICE.txt"), 0)
            r = self.run_builder("--city", "sydney", "--all-ways", "--out", tmp)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertNotEqual(common.sha256_file(os.path.join(tmp, "sydney-street-city.json.gz")), tracked)

    def test_two_runs_write_the_same_bytes_and_a_report(self):
        with tempfile.TemporaryDirectory() as tmp:
            digests = []
            for name in ("a", "b"):
                r = self.run_builder("--city", "sydney", "--out", os.path.join(tmp, name))
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertIn("widths are estimates", r.stdout)
                digests.append(common.sha256_file(os.path.join(tmp, name, "sydney-street-city.json.gz")))
            self.assertEqual(digests[0], digests[1])
            with open(os.path.join(tmp, "a", "sydney-street-city.report.json"), encoding="utf-8") as f:
                report = json.load(f)
            self.assertEqual(report["output"]["sha256"], digests[0])
            with open(os.path.join(WORLD_DATA, "cities", "sydney.sources.lock.json"), encoding="utf-8") as f:
                lock = json.load(f)
            self.assertEqual(report["inputs"]["extract"]["sha256"], lock["sources"]["osm-extract"]["sha256"])
            for value in json.dumps(report).split('"'):
                self.assertFalse(value.startswith(os.sep), f"an absolute path in the report: {value}")

    def test_a_city_file_of_another_extract_is_refused(self):
        sys.path.insert(0, WORLD_DATA)
        import importlib.util
        spec = importlib.util.spec_from_file_location("build_streets", os.path.join(WORLD_DATA, "build-streets.py"))
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        city = common.City("sydney")
        with self.assertRaises(common.BuildError):
            mod.check_extract(city, {"meta": {"sources": [{"sha256": "0" * 64}]}}, {"sha256": "1" * 64})
        mod.check_extract(city, {"meta": {"sources": [{"sha256": "1" * 64}]}}, {"sha256": "1" * 64})


class Scorer(Base):
    """scripts/verify/score-street-contract.py on a small contract."""

    def score(self, tmp, built, reference):
        paths = []
        for name, doc in (("built", built), ("reference", reference)):
            paths.append(os.path.join(tmp, name + ".json.gz"))
            common.write_atomic(paths[-1], streets.contract_bytes(doc)[0])
        out = os.path.join(tmp, "score.json")
        r = subprocess.run([sys.executable, "-I", os.path.join(REPO, "scripts", "verify", "score-street-contract.py"), *paths, "--json", out], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("ESTIMATE", r.stdout)
        with open(out, encoding="utf-8") as f:
            return json.load(f)

    def test_a_file_agrees_with_itself_and_a_changed_width_is_seen(self):
        ways = [way(1, [0, 0, 50, 0, 100, 0], parking={"right": "parallel"}), way(2, [50, 0, 50, 40], oneway=1), way(3, [0, 9, 9, 9], highway="footway")]
        contract, _ = self.build(ways, signals=[(50, 0)])
        with tempfile.TemporaryDirectory() as tmp:
            same = self.score(tmp, contract, contract)
            for field, per in same["fields"].items():
                self.assertEqual(per["ALL"]["exact"], 100.0, field)
            self.assertEqual((same["geometry"]["sameKey"], same["geometry"]["endsWithin0.1m"]), (100.0, 100.0))
            self.assertTrue(same["built"]["keysUnique"] and same["built"]["keysSorted"])
            self.assertEqual(same["built"]["identityFailures"], {})
            self.assertEqual(same["built"]["pavedEndDegreeHistogram"], {"1": 3, "3": 1})
            self.assertEqual(same["signalisedJunctions"]["referenceMatchedWithin3m"], 100.0)
            # negative control: one way made a lane wider is seen as a width that differs, and as a broken identity.
            changed = json.loads(json.dumps(contract))
            for seg in changed["segments"]:
                if seg["sid"] == "sf-street-2":
                    seg["w"] += 1
            other = self.score(tmp, changed, contract)
            width = other["fields"]["ESTIMATE kerb-to-kerb width (w)"]
            self.assertEqual(width["residential"]["exact"], 66.67)
            self.assertEqual(width["residential"]["within0.5m"], 66.67)
            self.assertEqual(sum(other["built"]["identityFailures"].values()), 1)


class AgreesWithTheEngine(Base):
    """Python against Rust: the table ids, the class rules and the speed parser."""

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.files = {city: city_file(city) for city in CITY_FILES}
        roads = [r for doc in cls.files.values() for r in doc["roads"]]
        cls.classes = sorted({r["highway"] for r in roads} | set(cls.rules.vehicle_classes) | set(cls.rules.unpaved_classes))
        cls.maxspeeds = sorted({r.get("maxspeed", "") for r in roads} | {"", " 40 ", "25 mph", "40 mph", "41 mph", "45mph", "5 knots", "AU:urban", "walk", "12.5", "50;60", "none", "signals", "7.5 mph"})
        names = ["", "George Street"] + [n.title() for n in cls.rules.mirrors["stateRouteNamedPrimary"]]
        cls.ways = [[c, n, m] for c in cls.classes for n in names for m in cls.maxspeeds]
        cls.ids = sorted({(ref["id"], ref.get("key", "")) for ref in refs(cls.rules.doc["tableIds"])})
        request = {"cities": sorted(CITY_FILES), "ids": [list(i) for i in cls.ids], "ways": cls.ways, "classes": cls.classes, "maxspeeds": cls.maxspeeds}
        cargo = shutil.which("cargo") or os.path.join(os.path.expanduser("~"), ".cargo", "bin", "cargo")
        r = subprocess.run([cargo, "run", "--release", "-q", "-p", "eo-data", "--example", "street_standards_probe"], input=json.dumps(request),
                           capture_output=True, text=True, cwd=os.path.join(REPO, "native"))
        if r.returncode != 0:
            raise AssertionError(f"the engine's probe did not run (cargo is needed for this test):\n{r.stderr}")
        cls.rust = json.loads(r.stdout)

    def test_each_city_reads_the_table_the_builder_reads(self):
        for city, answer in self.rust["cities"].items():
            self.assertEqual(answer["tableFile"], self.rules.doc["standardsTable"]["file"], city)

    def test_every_table_value(self):
        self.assertGreater(len(self.ids), 10)
        for city, answer in self.rust["cities"].items():
            table = self.table()
            for entry_id, key, value in answer["ids"]:
                ref = {"id": entry_id, "key": key} if key else {"id": entry_id}
                self.assertIsNotNone(value, f"{city}: the engine reads no number for {entry_id} [{key}]")
                self.assertEqual(table.value(ref), value, (city, entry_id, key))

    def test_the_lane_ids(self):
        self.assertEqual({k: v["id"] for k, v in self.rules.ids["lane"].items()}, self.rust["laneIds"])

    def test_every_class_is_a_vehicle_way_in_both_or_in_neither(self):
        for highway, vehicle in self.rust["classes"]:
            self.assertEqual(self.rules.fold(highway) in self.rules.vehicle_classes or highway in self.rules.vehicle_classes, vehicle, highway)
        # a class the engine maps and the builder does not is a failure, whatever the city files hold today.
        self.assertEqual(sorted(self.rust["vehicleClassesOfTheProbeList"]), sorted(self.rules.vehicle_classes))
        for folded_from, folded_to in self.rules.classes["fold"].items():
            self.assertIn(folded_from, self.rules.vehicle_classes)
            self.assertIn(folded_to, self.rules.vehicle_classes)
        present = {r["highway"] for doc in self.files.values() for r in doc["roads"]}
        self.assertLessEqual(present, set(self.rust["probeClasses"]), "a class of a city file the engine's probe list does not ask about")

    def test_every_maxspeed(self):
        for raw, kmh in self.rust["maxspeeds"]:
            self.assertEqual(streets.speed_kmh(self.rules, raw), kmh, repr(raw))

    def test_state_routes_and_lane_widths(self):
        self.assertGreater(len(self.ways), 1000)
        for city, answer in self.rust["cities"].items():
            table = self.table()
            for highway, name, maxspeed, state, width in answer["ways"]:
                hw = highway.strip().lower()
                self.assertEqual(streets.is_state_route(self.rules, hw, name), state, (highway, name))
                mine = streets.ceil_cm(self.rules, table.value(streets.lane_id(self.rules, hw, name, maxspeed)))
                self.assertEqual(mine, round(width * streets.CM_PER_M), (city, highway, name, maxspeed))
                self.assertAlmostEqual(mine / streets.CM_PER_M, width, places=9)

    def test_the_simulations_constants(self):
        with open(os.path.join(REPO, "native", "eo-sim", "src", "native.rs"), encoding="utf-8") as f:
            text = f.read()
        reach = re.search(r"const JUNCTION_NODE_MAX_M: f64 = ([0-9.]+);", text)
        self.assertEqual(float(reach.group(1)), self.rules.mirrors["signalJunctionMaxM"])
        lanes = re.findall(r"lanes\.unwrap_or\(if \w+\.oneway == Oneway::Both \{ (\d+) \} else \{ (\d+) \}\)\.max\(1\)", text)
        self.assertTrue(lanes, "the simulation's untagged lane rule was not found where it was")
        untagged = self.rules.mirrors["untaggedLanes"]
        self.assertEqual(set(lanes), {(str(untagged["twoWay"]), str(untagged["oneWay"]))})
        self.assertIn("Oneway::Both => ((n + 1) / 2, (n / 2).max(1))", text)
        for oneway, tagged, split in ((0, None, (1, 1)), (0, 1, (1, 1)), (0, 5, (3, 2)), (1, None, (1, 0)), (-1, 4, (0, 4))):
            self.assertEqual(streets.lane_split(self.rules, oneway, tagged), split)

    def test_the_engines_options_are_read_not_copied(self):
        with open(os.path.join(REPO, self.rules.options_file), encoding="utf-8") as f:
            options = json.load(f)
        self.assertEqual(self.rules.node_snap, options["options"]["nodeSnap"])
        self.assertEqual(self.rules.min_sidewalk, options["options"]["minSidewalkWidth"])
        self.assertEqual(set(self.rules.unpaved_classes), set(options["lists"]["excludeHighways"]))


if __name__ == "__main__":
    unittest.main()
