//! Sydney's drawn streets, held to its city file inside the first walk's
//! corridor (`walkCorridor` of `scripts/world-data/cities/sydney.json`:
//! George Street from Martin Place to Circular Quay and the blocks beside
//! it): which ways have a drawn street, whether the drawn surface is closed,
//! and what the props rules stand on it.
//!
//! The tracked contract is read by its path through the contract loader
//! (`eo_structures::contract::load_file`, with the option edits a city file
//! gets), in a process that runs Sydney, so the test holds whether or not
//! Sydney's definition names the file. Every denominator is taken from the
//! city file (`sydney-city.json.gz`), never from the contract: a way the
//! builder leaves undrawn stays in the count, and the ways the corridor is
//! known to lose are listed here by OpenStreetMap way id, so undrawing one
//! more fails the test instead of shrinking it.
//!
//! The surface test is the probe loop of `eo-street/tests/surface.rs` with
//! San Francisco's ratios as they stand there; its probes start from the
//! city file's centrelines. It checks that a surface is there and where; it
//! says nothing about how a street looks.
//!
//!   cargo test --release -p eo-props --test sydney_streets -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_data::sim_source::way_of_road_id;
use eo_data::standards::is_vehicle_way;
use eo_data::street_contract::way_of_street_id;
use eo_props::{JsProps, Live, Model, PropsWorld, Standards};
use eo_street::{Layer, StreetWorld};
use eo_structures::contract;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Once, OnceLock};

/// At-grade vehicle ways with a point in the corridor that the builder's
/// selection rules leave undrawn (`street-contract-rules.json`, `selection`;
/// the contract's NOTICE counts each rule). They lose their stage 4 ribbon
/// once the street world exists, so the bar "every at-grade vehicle way of
/// the corridor has a drawn street" is NOT MET by exactly these.
///
/// Service ways: driveway stubs, ways inside building outlines and enclosed
/// levels.
const UNDRAWN_SERVICE: &[u64] = &[
    151974143, 477238605, 527689020, 527689021, 527689022, 527689024, 527698602, 528267178, 621407559, 625501632,
    644697407, 702219825, 1033102307, 1107272850, 1107272851, 1107272865, 1107272867, 1107272872, 1107272877, 1107272878,
    1118335905, 1145610006, 1218918068, 1218918069, 1238793346, 1259577400, 1261547301, 1262903770, 1266746386, 1266755840,
    1279524969, 1280556046, 1280556047, 1280558645, 1280558646, 1302645419, 1302654795, 1308804843, 1308804844, 1308804846,
    1308804847, 1320212536, 1355135318, 1356657966, 1383278119, 1441566891, 1450266905, 1451602843, 1460008917, 1460008918,
    1463896661, 1467243106, 1467243107, 1467243108, 1467243392, 1467243393, 1486008868, 1486008896, 1486011445, 1486011446,
    1493376837, 1493376838, 1513966126, 1513966127, 1531168860, 1537667379, 1537667380, 1568469048, 1568469049, 1568469050,
    1568469051, 1568469052, 1568469061, 1571295619, 1571298990, 1571298991, 1574163840, 1574163845,
];
/// The two of them that carry a name: a level of Wynyard Lane and the
/// passage of Bridge Lane through a building.
const UNDRAWN_NAMED_LANES: &[u64] = &[1095408754, 1158573963];
/// Pieces of the Cahill Expressway, the Bradfield Highway and the Western
/// Distributor joined only to bridges, tunnels and each other (stage 6).
const UNDRAWN_EXPRESSWAY: &[u64] = &[172774931, 222399605, 295951935, 385523796, 650388086, 704509511, 1107272847, 1538940322, 1538940327];

/// George Street's records of the class `pedestrian` in the corridor: the
/// mall from Hunter Street to Alfred Street and south of Martin Place. No
/// city draws a pedestrian street (native/README.md, "Pedestrian streets are
/// not drawn"), so the bar "every George Street record in the corridor has a
/// drawn street" is NOT MET by these. The connector between Bond Street and
/// Grosvenor Street has no way in OpenStreetMap and no record here.
const GEORGE_STREET_MALL: &[u64] = &[83074980, 169913458, 762585943, 843338821, 1131909515];

fn json(path: &Path) -> Value {
    serde_json::from_slice(&eo_data::read_maybe_gzip(path).unwrap()).unwrap()
}

/// One OpenStreetMap way of the city file: every record cut from it.
struct Way {
    name: String,
    highway: String,
    structure: bool,
    records: Vec<Vec<[f64; 2]>>,
}

struct Fx {
    paths: eo_data::DataPaths,
    world: Arc<StreetWorld>,
    ways: BTreeMap<u64, Way>,
    /// The walk corridor in local metres: (min x, max x, min z, max z).
    corridor: [f64; 4],
    /// The plan entries that hold a segment of each way.
    entries_of: HashMap<u64, Vec<usize>>,
}

impl Fx {
    fn inside(&self, p: [f64; 2]) -> bool {
        let [x0, x1, z0, z1] = self.corridor;
        (x0..=x1).contains(&p[0]) && (z0..=z1).contains(&p[1])
    }
    fn in_corridor(&self, w: &Way) -> bool {
        w.records.iter().flatten().any(|p| self.inside(*p))
    }
    /// The at-grade vehicle ways with a point in the corridor.
    fn corridor_vehicle_ways(&self) -> Vec<(u64, &Way)> {
        self.ways.iter().filter(|(_, w)| is_vehicle_way(&w.highway) && !w.structure && self.in_corridor(w)).map(|(id, w)| (*id, w)).collect()
    }
    fn drawn(&self, way: u64) -> bool {
        self.entries_of.get(&way).is_some_and(|e| !e.is_empty())
    }
}

fn fx() -> &'static Fx {
    static ONCE: Once = Once::new();
    // before anything reads the city: one process, one city.
    ONCE.call_once(|| unsafe { std::env::set_var("EO_CITY", city::SYDNEY) });
    static FX: OnceLock<Fx> = OnceLock::new();
    FX.get_or_init(|| {
        let paths = eo_data::DataPaths::discover().unwrap();
        assert_eq!(paths.city.as_str(), city::SYDNEY);
        let source = StreetContract::CityFile(city::STREET_CONTRACT_KIND);
        let file = source.file(&paths.city, &paths.repo_root);
        let contract::Loaded { options: o, city: sc, .. } = contract::load_file(&file, &contract::option_edits(source)).unwrap();
        let plan = eo_street::plan::build_plan(&sc, &o);
        let mut entries_of: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, e) in plan.entries.iter().enumerate() {
            let ways: BTreeSet<u64> = e.pieces.iter().map(|&p| way_of_street_id(sc.segments[p].street_id.as_deref().unwrap()).unwrap().parse().unwrap()).collect();
            for w in ways {
                entries_of.entry(w).or_default().push(i);
            }
        }
        let c = eo_data::City::load(&paths).unwrap();
        let grid = Arc::new(eo_data::ElevationGrid::load(&paths).unwrap());
        let rings = c.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
        let lift = o.open_ground_lift;
        let world = Arc::new(StreetWorld::from_plan(o, sc, plan, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings)));

        let raw = json(&paths.city.file(&paths.repo_root, "city.json.gz"));
        let mut ways: BTreeMap<u64, Way> = BTreeMap::new();
        for r in raw["roads"].as_array().unwrap() {
            let id = r["id"].as_str().map(str::to_string).unwrap_or_else(|| r["id"].to_string());
            let way: u64 = way_of_road_id(&id).parse().unwrap_or_else(|_| panic!("road record {id} names no way id"));
            let p: Vec<f64> = r["points"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let w = ways.entry(way).or_insert_with(|| Way { name: r["name"].as_str().unwrap_or("").to_string(), highway: r["highway"].as_str().unwrap().to_string(), structure: false, records: vec![] });
            w.structure |= r["bridge"].as_bool().unwrap() || r["tunnel"].as_bool().unwrap();
            w.records.push(p.chunks(2).map(|q| [q[0], q[1]]).collect());
        }
        let cfg = json(&paths.repo_root.join("scripts/world-data/cities/sydney.json"));
        let b = &cfg["streets"]["walkCorridor"];
        let f = eo_data::Frame::city();
        let x = |k: &str| (b[k].as_f64().unwrap() - f.center_lon) * f.m_per_deg_lon;
        // z runs south.
        let z = |k: &str| -(b[k].as_f64().unwrap() - f.center_lat) * f.m_per_deg_lat;
        Fx { paths, world, ways, corridor: [x("minLon"), x("maxLon"), z("maxLat"), z("minLat")], entries_of }
    })
}

fn set(lists: &[&[u64]]) -> BTreeSet<u64> {
    lists.iter().flat_map(|l| l.iter().copied()).collect()
}

/// The coverage bar, from the city file: every at-grade vehicle way with a
/// point in the corridor, and every George Street record there, has a drawn
/// plan entry. It is NOT MET; what misses it is exactly the listed ways.
#[test]
fn the_corridors_ways_have_a_drawn_street_but_for_the_listed_ones() {
    let fx = fx();
    let ways = fx.corridor_vehicle_ways();
    let length = |w: &Way| w.records.iter().flat_map(|r| r.windows(2)).map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1])).sum::<f64>();
    let undrawn: BTreeSet<u64> = ways.iter().filter(|(id, _)| !fx.drawn(*id)).map(|(id, _)| *id).collect();
    let km = |ids: &BTreeSet<u64>| ids.iter().map(|id| length(&fx.ways[id])).sum::<f64>() / 1000.0;
    let all: BTreeSet<u64> = ways.iter().map(|(id, _)| *id).collect();
    println!(
        "corridor x {:.1}..{:.1} z {:.1}..{:.1}: {} at-grade vehicle ways ({:.2} km whole), {} with a drawn plan entry, {} without ({:.2} km whole): bar NOT MET by the listed ways",
        fx.corridor[0],
        fx.corridor[1],
        fx.corridor[2],
        fx.corridor[3],
        all.len(),
        km(&all),
        all.len() - undrawn.len(),
        undrawn.len(),
        km(&undrawn)
    );
    let listed = set(&[UNDRAWN_SERVICE, UNDRAWN_NAMED_LANES, UNDRAWN_EXPRESSWAY]);
    assert_eq!(listed.len(), UNDRAWN_SERVICE.len() + UNDRAWN_NAMED_LANES.len() + UNDRAWN_EXPRESSWAY.len(), "a way is listed twice");
    let fresh: Vec<_> = undrawn.difference(&listed).map(|id| format!("{id} {} {:?}", fx.ways[id].highway, fx.ways[id].name)).collect();
    assert!(fresh.is_empty(), "at-grade vehicle ways of the corridor with no drawn street that are not listed: {fresh:?}");
    let stale: Vec<_> = listed.difference(&undrawn).collect();
    assert!(stale.is_empty(), "listed as undrawn, but drawn or gone from the corridor: {stale:?}");
    for id in UNDRAWN_EXPRESSWAY {
        assert!(fx.ways[id].highway.starts_with("motorway"), "{id}");
    }
    for id in UNDRAWN_SERVICE.iter().chain(UNDRAWN_NAMED_LANES) {
        assert_eq!(fx.ways[id].highway, "service", "{id}");
        assert_eq!(fx.ways[id].name.is_empty(), UNDRAWN_SERVICE.contains(id), "{id}");
    }

    // George Street: its street records (a vehicle class or `pedestrian`) in the corridor.
    let george: Vec<(u64, &Way)> = fx.ways.iter().filter(|(_, w)| w.name == "George Street" && !w.structure && (is_vehicle_way(&w.highway) || w.highway == "pedestrian") && fx.in_corridor(w)).map(|(id, w)| (*id, w)).collect();
    let g_undrawn: BTreeSet<u64> = george.iter().filter(|(id, _)| !fx.drawn(*id)).map(|(id, _)| *id).collect();
    println!(
        "George Street in the corridor: {} street records ({:.0} m), {} drawn ({:.0} m), {} undrawn ({:.0} m, all of the class pedestrian): bar NOT MET by the mall; the Bond Street to Grosvenor Street connector has no record",
        george.len(),
        george.iter().map(|(_, w)| length(w)).sum::<f64>(),
        george.len() - g_undrawn.len(),
        george.iter().filter(|(id, _)| fx.drawn(*id)).map(|(_, w)| length(w)).sum::<f64>(),
        g_undrawn.len(),
        km(&g_undrawn) * 1000.0
    );
    assert_eq!(g_undrawn, set(&[GEORGE_STREET_MALL]), "George Street's undrawn records are the mall's");
    for (id, w) in &george {
        assert_eq!(w.highway == "pedestrian", GEORGE_STREET_MALL.contains(id), "{id}: every vehicle record of George Street is drawn and every mall record is listed");
    }
    assert!(george.len() > GEORGE_STREET_MALL.len(), "George Street has drawn vehicle records in the corridor");
}

#[derive(Default, Debug)]
struct Probes {
    edges: usize,
    /// Edges of a way with no plan entry under their middle.
    unmatched: usize,
    /// Edges whose middle lies in a junction mouth or a yield span (the pads own them).
    mouths: usize,
    probes: usize,
    holes: usize,
    fights: usize,
    off: usize,
    ground: usize,
    walk_probes: usize,
    walk_holes: usize,
    hole_at: Vec<[f64; 2]>,
    /// Where two surfaces fight: the street and the point.
    fight_at: Vec<String>,
}

/// The probe loop of `eo-street/tests/surface.rs`, started from the city
/// file: at the middle of every centreline edge of `ways` that lies in
/// `keep`, 7 probes across the carriageway (|u| <= 0.9 half) and the middle
/// of each footway, away from junction mouths and yield spans. An edge with
/// no plan entry of its own way under it (within the plan's node snap) is 7
/// holes: the way is in the city file and nothing is drawn for it.
fn probe(fx: &Fx, ways: &[(u64, &Way)], keep: impl Fn([f64; 2]) -> bool) -> Probes {
    let w = &fx.world;
    let mut r = Probes::default();
    for (id, way) in ways {
        for s in way.records.iter().flat_map(|rec| rec.windows(2)) {
            let mid = [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0];
            if s[0] == s[1] || !keep(mid) {
                continue;
            }
            r.edges += 1;
            let at = fx.entries_of.get(id).into_iter().flatten().filter_map(|&ei| eo_props::project(&w.plan.entries[ei], mid[0], mid[1]).map(|(st, d, _)| (ei, st, d))).filter(|x| x.2 <= w.o.node_snap).min_by(|a, b| a.2.total_cmp(&b.2));
            let Some((ei, st, _)) = at else {
                r.unmatched += 1;
                r.probes += 7;
                r.holes += 7;
                if r.hole_at.len() < 5 {
                    r.hole_at.push(mid);
                }
                continue;
            };
            let e = &w.plan.entries[ei];
            // Away from the junction mouths (pads and corner returns own them).
            if st < e.s0() + 1.0 || st > e.s1() - 1.0 || e.in_yield_span(st) {
                r.mouths += 1;
                continue;
            }
            let g = &w.geoms[ei];
            let i = g.stations.windows(2).position(|q| st >= q[0].s && st <= q[1].s);
            let f = e.frame(st, false);
            for k in -3..=3 {
                let u = e.half * 0.9 * k as f64 / 3.0;
                let p = f.at(u);
                r.probes += 1;
                let hs = w.paved_heights(p[0], p[1]);
                if hs.is_empty() {
                    r.holes += 1;
                    if r.hole_at.len() < 5 {
                        r.hole_at.push(p);
                    }
                    continue;
                }
                let mut hs2 = hs.clone();
                hs2.sort_by(|x, y| x.partial_cmp(y).unwrap());
                if hs2.windows(2).any(|q| q[1] - q[0] > 0.0005 && q[1] - q[0] < 0.008) {
                    r.fights += 1;
                    r.fight_at.push(format!("{} ({:.1}, {:.1}) heights {:?}", w.city.segments[e.road].street_name, p[0], p[1], hs2.iter().map(|h| (h * 1000.0).round() / 1000.0).collect::<Vec<_>>()));
                }
                if let Some(i) = i {
                    let t = (st - g.stations[i].s) / (g.stations[i + 1].s - g.stations[i].s).max(1e-9);
                    let want = w.o.cross_section_y(g.datums[i] + (g.datums[i + 1] - g.datums[i]) * t, u, e.half);
                    if hs.iter().map(|h| (h - want).abs()).fold(f64::MAX, f64::min) > 0.02 {
                        r.off += 1;
                    }
                }
                if w.carpet_y(p[0], p[1]) > hs2[hs2.len() - 1] {
                    r.ground += 1;
                }
            }
            for (kk, side) in [(0usize, 1.0f64), (1, -1.0)] {
                let walk = e.walks[kk];
                if walk < w.o.min_sidewalk_width || e.walk_yield_spans[kk].iter().any(|sp| st >= sp[0] && st <= sp[1]) {
                    continue;
                }
                let p = f.at(side * (e.half + walk * 0.5));
                r.walk_probes += 1;
                if w.paved_heights(p[0], p[1]).is_empty() {
                    r.walk_holes += 1;
                }
            }
        }
    }
    r
}

fn say(what: &str, r: &Probes) {
    println!(
        "{what}: {} centreline edges ({} with no drawn street under them, {} in a junction mouth); carriageway probes {}, holes {} {:?}, fights {}, off-section {}, ground above street {}; footway probes {}, holes {}",
        r.edges, r.unmatched, r.mouths, r.probes, r.holes, r.hole_at, r.fights, r.off, r.ground, r.walk_probes, r.walk_holes
    );
}

/// The corridor's drawn ways of the city file that are not listed above as
/// undrawn, probed.
fn held_probes(fx: &Fx) -> Probes {
    let listed = set(&[UNDRAWN_SERVICE, UNDRAWN_NAMED_LANES, UNDRAWN_EXPRESSWAY]);
    let held: Vec<(u64, &Way)> = fx.corridor_vehicle_ways().into_iter().filter(|(id, _)| !listed.contains(id)).collect();
    probe(fx, &held, |p| fx.inside(p))
}

/// The drawn surface in the corridor: no holes in the carriageway or the
/// footways and no ground over the street, at San Francisco's ratios
/// (`eo-street/tests/surface.rs`, unchanged), on the ways of the city file
/// that are not listed above as undrawn. The same loop over every at-grade
/// vehicle way of the corridor, the listed ones included, and over the whole
/// extent, is printed and not asserted: the listed ways are holes by rule.
#[test]
fn the_corridors_drawn_surface_is_closed() {
    let fx = fx();
    let r = held_probes(fx);
    say("corridor, ways not listed as undrawn", &r);
    let whole = probe(fx, &fx.corridor_vehicle_ways(), |p| fx.inside(p));
    say("corridor, every at-grade vehicle way of the city file (recorded, not asserted)", &whole);
    println!(
        "  with the listed ways counted, carriageway holes are {} of {} probes ({:.1} per 1,000 against San Francisco's bar of 1): NOT MET, by the ways listed as undrawn",
        whole.holes,
        whole.probes,
        whole.holes as f64 * 1000.0 / whole.probes.max(1) as f64
    );
    let city: Vec<(u64, &Way)> = fx.ways.iter().filter(|(_, w)| is_vehicle_way(&w.highway) && !w.structure).map(|(id, w)| (*id, w)).collect();
    let extent = probe(fx, &city, |_| true);
    say("whole extent, every at-grade vehicle way of the city file (recorded, not asserted)", &extent);
    println!("  whole extent: fights {} of the {} probes with a surface ({:.1} per 10,000)", extent.fights, extent.probes - extent.holes, extent.fights as f64 * 10_000.0 / (extent.probes - extent.holes).max(1) as f64);

    assert!(r.probes > 0 && r.walk_probes > 0, "nothing was probed");
    // San Francisco's ratios, as `eo-street/tests/surface.rs` asserts them.
    assert!(r.holes * 1000 <= r.probes, "carriageway holes {} of {}", r.holes, r.probes);
    assert!(r.walk_holes * 1000 <= r.walk_probes, "footway holes {} of {}", r.walk_holes, r.walk_probes);
    assert!(r.ground * 10_000 <= r.probes * 12, "ground above the street {} of {}", r.ground, r.probes);
}

/// No two walkable surfaces fight in one place, at San Francisco's ratio
/// (25 probes in 10,000, `eo-street/tests/surface.rs`, unchanged). San
/// Francisco's own test fails this ratio today (native/README.md, "Known
/// failing tests": ribbons of different streets overlapping where no node
/// joins them), and so does Sydney's corridor: this test FAILS and is listed
/// there; the bar "no fighting surfaces" is NOT MET. Each place is printed.
#[test]
fn no_two_surfaces_fight_in_the_corridor() {
    let fx = fx();
    let r = held_probes(fx);
    println!("corridor: two walkable surfaces between 0.5 mm and 8 mm apart at {} of {} carriageway probes ({:.1} per 10,000 against San Francisco's bar of 25)", r.fights, r.probes, r.fights as f64 * 10_000.0 / r.probes.max(1) as f64);
    for f in &r.fight_at {
        println!("  {f}");
    }
    assert!(r.probes > 0, "nothing was probed");
    assert!(r.fights * 10_000 <= r.probes * 25, "fighting surfaces {} of {}", r.fights, r.probes);
}

/// What the props rules stand on the corridor's tiles: signal heads only at
/// signalised junctions of the plan, trees off the carriageway, no parking
/// meter (Sydney has no meter survey and no tagged parking), parked cars
/// only on a side the way's tags give a parking band, and no panic on
/// Sydney's ids.
#[test]
fn props_on_the_corridors_tiles_follow_the_contract() {
    let fx = fx();
    let w = &fx.world;
    assert!(!eo_props::street_survey(), "Sydney has no street survey pack");
    let js = Arc::new(JsProps::load().unwrap());
    assert!(js.trees.data.is_empty() && js.signs.posts.is_empty(), "no surveyed tree or sign for Sydney");
    let std = Standards::load(&eo_data::CaStandards::load(&fx.paths).unwrap()).unwrap();
    let props = PropsWorld::new(w.clone(), js, std);

    let mut keys: BTreeSet<(i32, i32)> = BTreeSet::new();
    for e in &w.plan.entries {
        keys.extend(e.points.iter().filter(|p| fx.inside(**p)).map(|p| eo_street::tile_key(p[0], p[1])));
    }
    let have: HashSet<(i32, i32)> = props.tile_keys().into_iter().collect();
    let keys: Vec<(i32, i32)> = keys.into_iter().filter(|k| have.contains(k)).collect();
    assert!(!keys.is_empty());

    let signalised: Vec<&eo_street::plan::Node> = w.plan.nodes.iter().filter(|n| n.signalised()).collect();
    let at_signal = |node: [f64; 2]| signalised.iter().position(|n| n.position == node);
    let mut models: BTreeMap<String, usize> = BTreeMap::new();
    let mut heads: HashMap<usize, [usize; 2]> = HashMap::new();
    let (mut parked, mut trees, mut trees_on_road) = (0, 0, 0);
    for k in &keys {
        let t = props.plan_tile(*k);
        for p in &t.props {
            *models.entry(format!("{:?}", p.model)).or_default() += 1;
            match p.live {
                Live::Vehicle { node, .. } => heads.entry(at_signal(node).unwrap_or_else(|| panic!("a vehicle head at {:?} holds traffic at {node:?}, which is no signalised node of the plan", p.pos))).or_default()[0] += 1,
                Live::Pedestrian { node, .. } => heads.entry(at_signal(node).unwrap_or_else(|| panic!("a pedestrian head at {:?} serves {node:?}, which is no signalised node of the plan", p.pos))).or_default()[1] += 1,
                Live::None => {}
            }
            if matches!(p.model, Model::Tree | Model::Palm) {
                trees += 1;
                trees_on_road += usize::from(w.paved_layer_at(p.pos[0], p.pos[2]) == Some(Layer::Carriageway));
            }
        }
        for c in &t.parked {
            parked += 1;
            let e = &w.plan.entries[c.entry as usize];
            let seg = props.segment_of(e);
            assert!(seg.parking.iter().any(|b| *b > 0.0), "a parked car on {} ({}), whose tags give no parking band", seg.street_name, seg.seed());
            assert_ne!(w.paved_layer_at(c.pos[0], c.pos[2]), None, "a parked car at {:?} stands off the drawn street", c.pos);
        }
    }
    let tagged = w.city.segments.iter().filter(|s| s.parking.iter().any(|b| *b > 0.0)).count();
    let in_box: Vec<usize> = (0..signalised.len()).filter(|&i| fx.inside(signalised[i].position)).collect();
    let bare: Vec<String> = in_box.iter().filter(|i| heads.get(i).is_none_or(|h| h[0] == 0)).map(|&i| format!("({:.1}, {:.1}) {} legs", signalised[i].position[0], signalised[i].position[1], signalised[i].approaches.len())).collect();
    println!("props over {} corridor tiles: {models:?}", keys.len());
    println!("  signalised plan nodes in the corridor {}: with a vehicle head {}, without {} {bare:?}", in_box.len(), in_box.len() - bare.len(), bare.len());
    println!("  trees and palms {trees} (rule-placed: no survey), on a carriageway {trees_on_road}; parked cars {parked}; segments of the contract with a parking band {tagged}");
    assert!(!in_box.is_empty(), "the corridor has signalised junctions");
    assert!(bare.is_empty(), "signalised junctions of the corridor without a vehicle head: {bare:?}");
    assert_eq!(trees_on_road, 0, "a tree stands on a carriageway");
    assert_eq!(models.get("ParkingMeter").copied().unwrap_or(0) + models.get("PayStation").copied().unwrap_or(0), 0, "a parking meter without a meter survey or a parking band");
    if tagged == 0 {
        assert_eq!(parked, 0, "parked cars, and no way of the contract has a parking band");
    }
}
