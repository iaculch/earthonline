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
//! George Street's records and the corridor's pedestrian ways are held in
//! the world with pedestrian streets ON (the contract's declared flush
//! classes drawn; the fixture sets the opt-in for that one load, as
//! `EO_PEDESTRIAN_STREETS=1` would), as are the junctions where a flush
//! run meets the streets and Martin Place's own junctions. The other tests
//! read the state the environment gives (off by default).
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
/// mall from Hunter Street to Alfred Street and south of Martin Place. They
/// have no width tag, so the contract's builder holds them (rule
/// `no-width`: the street-standards table has no width for a pedestrian
/// street, a mall or a plaza; the width is the owner's decision), and they
/// are not drawn even with pedestrian streets on. The connector between
/// Bond Street and Grosvenor Street has no way in OpenStreetMap and no
/// record here.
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
    /// The street world with pedestrian streets on.
    on: Arc<StreetWorld>,
    /// The ways the plan with pedestrian streets on draws.
    drawn_on: BTreeSet<u64>,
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
        let world = Arc::new(StreetWorld::from_plan(o, sc, plan, eo_street::Terrain { grid: grid.clone(), carpet_lift: lift }, eo_street::BuildingIndex::new(rings)));
        // the same with pedestrian streets on, the switch set for this one load and given back to the environment after.
        contract::set_pedestrian_switches(true, false);
        let contract::Loaded { options: o, city: sc, flush_highways, .. } = contract::load_file(&file, &contract::option_edits(source)).unwrap();
        contract::set_pedestrian_switches(false, false);
        assert!(!flush_highways.is_empty(), "Sydney's contract declares a flush class");
        let plan = eo_street::plan::build_plan(&sc, &o);
        let drawn_on: BTreeSet<u64> = plan.entries.iter().flat_map(|e| e.pieces.iter()).map(|&p| way_of_street_id(sc.segments[p].street_id.as_deref().unwrap()).unwrap().parse().unwrap()).collect();
        let rings = c.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
        let lift = o.open_ground_lift;
        let on = Arc::new(StreetWorld::from_plan(o, sc, plan, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings)));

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
        Fx { paths, world, on, drawn_on, ways, corridor: [x("minLon"), x("maxLon"), z("maxLat"), z("minLat")], entries_of }
    })
}

fn set(lists: &[&[u64]]) -> BTreeSet<u64> {
    lists.iter().flat_map(|l| l.iter().copied()).collect()
}

/// The coverage bar, from the city file: every at-grade vehicle way with a
/// point in the corridor, and every George Street record there, has a drawn
/// plan entry. The vehicle ways miss it by exactly the listed ones. George
/// Street's records are held with pedestrian streets on and to the bar as
/// stated (stage 5 held the undrawn set to the mall's five records; the bar
/// is none): a record not drawn is printed as NOT MET with its reason and
/// the test fails.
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

    // George Street: its street records (a vehicle class or `pedestrian`) in the corridor, with pedestrian streets on.
    let george: Vec<(u64, &Way)> = fx.ways.iter().filter(|(_, w)| w.name == "George Street" && !w.structure && (is_vehicle_way(&w.highway) || w.highway == "pedestrian") && fx.in_corridor(w)).map(|(id, w)| (*id, w)).collect();
    let g_undrawn: BTreeSet<u64> = george.iter().filter(|(id, _)| !fx.drawn_on.contains(id)).map(|(id, _)| *id).collect();
    println!(
        "George Street in the corridor, pedestrian streets on: {} street records ({:.0} m), {} drawn ({:.0} m), {} undrawn ({:.0} m); the Bond Street to Grosvenor Street connector has no record",
        george.len(),
        george.iter().map(|(_, w)| length(w)).sum::<f64>(),
        george.len() - g_undrawn.len(),
        george.iter().filter(|(id, _)| fx.drawn_on.contains(id)).map(|(_, w)| length(w)).sum::<f64>(),
        g_undrawn.len(),
        km(&g_undrawn) * 1000.0
    );
    for (id, w) in &george {
        assert!(w.highway == "pedestrian" || fx.drawn(*id), "{id}: a vehicle record of George Street is not drawn");
        assert!(w.highway == "pedestrian" || fx.drawn_on.contains(id), "{id}: a vehicle record of George Street is not drawn with pedestrian streets on");
    }
    assert!(george.len() > GEORGE_STREET_MALL.len(), "George Street has drawn vehicle records in the corridor");
    let not_met: Vec<String> = g_undrawn
        .iter()
        .map(|id| {
            let w = &fx.ways[id];
            let why = if GEORGE_STREET_MALL.contains(id) { "the mall: no width tag, held by the builder (rule no-width: no width in survey or table; the owner's decision)" } else { "not a listed mall record" };
            format!("George Street record {id} ({}, {:.0} m) has no drawn street with pedestrian streets on: {why}", w.highway, length(w))
        })
        .collect();
    println!("bar, every George Street record in the corridor has a drawn street: {} ({} of {})", if not_met.is_empty() { "met" } else { "NOT MET" }, george.len() - g_undrawn.len(), george.len());
    for n in &not_met {
        println!("NOT MET: {n}");
    }
    assert!(not_met.is_empty(), "{} George Street records not drawn:\n{}", not_met.len(), not_met.join("\n"));
}

/// The ways named in the contract NOTICE's `no-width` paragraph ("No width
/// in survey or table"): the builder lists the held ways by street name.
fn no_width_names(paths: &eo_data::DataPaths) -> String {
    let notice = std::fs::read_to_string(paths.city.file(&paths.repo_root, "street-city.NOTICE.txt")).unwrap();
    let at = notice.find("No width in survey or table.").expect("the NOTICE's no-width paragraph");
    let tail = &notice[at..];
    tail[..tail.find("\n\n").unwrap_or(tail.len())].split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The corridor's pedestrian ways (class `pedestrian`, a point in the
/// corridor), with pedestrian streets on: which are drawn, and each one
/// that is not by way id with the reason the builder's rules give. The bar
/// asserted is that every undrawn one has a reason: a bridge or tunnel
/// (rule `structure`), a level other than the ground's (`enclosed`), or a
/// street the NOTICE lists by name as held for no width (`no-width`); an
/// unnamed way is held by a rule the NOTICE counts and cannot name (it is
/// listed as such, not asserted). The share
/// drawn is printed; every pedestrian way of the corridor drawn is NOT MET
/// while the ways without a width tag are held (the owner's decision).
#[test]
fn the_corridors_pedestrian_ways_drawn_or_held_with_a_reason() {
    let fx = fx();
    let names = no_width_names(&fx.paths);
    let raw = json(&fx.paths.city.file(&fx.paths.repo_root, "city.json.gz"));
    let layer_of: HashMap<u64, String> = raw["roads"].as_array().unwrap().iter().map(|r| (way_of_road_id(&r["id"].as_str().map(str::to_string).unwrap_or_else(|| r["id"].to_string())).parse::<u64>().unwrap(), r["layer"].as_str().unwrap_or("0").to_string())).collect();
    let length = |w: &Way| w.records.iter().flat_map(|r| r.windows(2)).map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1])).sum::<f64>();
    let ways: Vec<(u64, &Way)> = fx.ways.iter().filter(|(_, w)| w.highway == "pedestrian" && fx.in_corridor(w)).map(|(id, w)| (*id, w)).collect();
    let mut unexplained = vec![];
    let mut drawn = (0usize, 0.0f64);
    let mut held: Vec<String> = vec![];
    for (id, w) in &ways {
        if fx.drawn_on.contains(id) {
            drawn = (drawn.0 + 1, drawn.1 + length(w));
            continue;
        }
        let layer = layer_of.get(id).map(String::as_str).unwrap_or("0");
        let why = if w.structure {
            "a bridge or a tunnel (rule structure)".to_string()
        } else if layer != "0" && !layer.is_empty() {
            format!("on layer {layer} (rule enclosed)")
        } else if !w.name.is_empty() && names.contains(&format!("{} (", w.name)) {
            format!("no width tag: {} is listed held for no width in survey or table (rule no-width; the owner's decision)", w.name)
        } else if w.name.is_empty() {
            "unnamed: held by a rule the NOTICE counts and does not list by name (no-width, inside-buildings or sliver)".to_string()
        } else {
            unexplained.push(*id);
            "NO REASON FOUND: named, and not in the NOTICE's no-width list".to_string()
        };
        held.push(format!("{id} {:?} ({:.0} m): {why}", w.name, length(w)));
    }
    let all_m: f64 = ways.iter().map(|(_, w)| length(w)).sum();
    println!(
        "corridor pedestrian ways, pedestrian streets on: {} ({all_m:.0} m), drawn {} ({:.0} m), not drawn {}; bar, every pedestrian way of the corridor drawn: {}",
        ways.len(),
        drawn.0,
        drawn.1,
        held.len(),
        if held.is_empty() { "met" } else { "NOT MET (printed, not asserted: the no-width ways are held by the owner's open decision)" }
    );
    for h in &held {
        println!("  not drawn: {h}");
    }
    assert!(ways.iter().any(|(id, _)| fx.drawn_on.contains(id)), "pedestrian streets on draw a pedestrian way of the corridor");
    assert!(unexplained.is_empty(), "pedestrian ways of the corridor not drawn with no reason the builder's rules give: {unexplained:?}");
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

/// The distance from `p` to the entry's centreline, and the station there.
fn centreline_at(e: &eo_street::plan::Entry, p: [f64; 2]) -> (f64, f64) {
    let mut best = (f64::INFINITY, 0.0);
    for i in 0..e.points.len().saturating_sub(1) {
        let (a, b) = (e.points[i], e.points[i + 1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dz * dz;
        if l2 < 1e-12 {
            continue;
        }
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
        let d = (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dz * t);
        if d < best.0 {
            best = (d, e.cum[i] + t * l2.sqrt());
        }
    }
    best
}

/// The junctions where a pedestrian street meets the streets, with
/// pedestrian streets on: every plan node with a flush approach on Martin
/// Place or inside the corridor. Each bar is 0, as stated: on a flush
/// approach no crosswalk or limit line is planned, no marking triangle of
/// the drawn mesh lies in its mouth (from the node out past where a
/// crosswalk band and a limit line would end, across its whole width), and
/// at a signalised one no vehicle signal head faces it. The nodes are
/// printed with their legs; where Martin Place has none (its runs end at
/// the cross streets with no plan node) that is printed.
#[test]
fn junctions_of_martin_place_and_the_corridors_pedestrian_streets_carry_no_paint_or_head() {
    let fx = fx();
    let w = &fx.on;
    let o = &w.o;
    let nodes: Vec<usize> = (0..w.plan.nodes.len())
        .filter(|&ni| {
            let n = &w.plan.nodes[ni];
            n.approaches.iter().any(|a| a.flush && (w.city.segments[w.plan.entries[a.entry].road].street_name == "Martin Place" || fx.inside(n.position)))
        })
        .collect();
    let martin = nodes.iter().filter(|&&ni| w.plan.nodes[ni].approaches.iter().any(|a| a.flush && w.city.segments[w.plan.entries[a.entry].road].street_name == "Martin Place")).count();
    // Martin Place's flush runs end at the cross streets' kerbs with no plan node (the contract writes no junction
    // record for a pedestrian way and the plan joins segment ends only): said, not assumed.
    let mp_runs = w.plan.entries.iter().filter(|e| e.flush && w.city.segments[e.road].street_name == "Martin Place").count();
    println!("Martin Place: {mp_runs} drawn flush runs, {martin} plan junctions with a Martin Place leg{}", if martin == 0 { ": its runs meet Pitt, Castlereagh and Elizabeth Streets with no junction of the plan, so there is no Martin Place junction to hold (eo-player sydney_walk reports what is under the feet there)" } else { "" });
    assert!(mp_runs > 0, "pedestrian streets on draw Martin Place");
    let js = Arc::new(JsProps::load().unwrap());
    let std = Standards::load(&eo_data::CaStandards::load(&fx.paths).unwrap()).unwrap();
    let props = PropsWorld::new(w.clone(), js, std);
    let (mut painted, mut marks, mut facing) = (vec![], vec![], vec![]);
    let mut meshes: HashMap<(i32, i32), eo_street::TileMesh> = HashMap::new();
    let have: HashSet<(i32, i32)> = w.tile_keys().into_iter().collect();
    for &ni in &nodes {
        let n = &w.plan.nodes[ni];
        let legs: Vec<String> = n.approaches.iter().map(|a| format!("{}{}", w.city.segments[w.plan.entries[a.entry].road].street_name, if a.flush { " (flush)" } else { "" })).collect();
        println!("  junction ({:.1}, {:.1}){}: {legs:?}", n.position[0], n.position[1], if n.signalised() { " signalised" } else { "" });
        for a in n.approaches.iter().filter(|a| a.flush) {
            if a.crossing_painted {
                painted.push(format!("crosswalk planned on the flush leg {} of ({:.1}, {:.1})", w.plan.entries[a.entry].id, n.position[0], n.position[1]));
            }
            // the mouth: from the node out past a crosswalk band and a limit line, across the leg's width.
            let reach = a.trim + o.crosswalk_clearance + n.band_depth.max(o.crosswalk_band_depth) + o.stop_bar_clearance + o.stop_bar_depth + 1.0;
            let e = &w.plan.entries[a.entry];
            let mut keys = BTreeSet::new();
            for k in 0..=(reach.ceil() as usize) {
                let p = [n.position[0] + a.u[0] * k as f64, n.position[1] + a.u[1] * k as f64];
                let t = eo_street::tile_key(p[0], p[1]);
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        keys.insert((t.0 + dx, t.1 + dz));
                    }
                }
            }
            for k in keys {
                if !have.contains(&k) {
                    continue;
                }
                let m = meshes.entry(k).or_insert_with(|| w.tile_mesh(k));
                for (t, l) in m.layers.iter().enumerate() {
                    if *l != Layer::Marking {
                        continue;
                    }
                    let v = |j: usize| m.positions[m.indices[3 * t + j] as usize];
                    let (p0, p1, p2) = (v(0), v(1), v(2));
                    let p = [((p0[0] + p1[0] + p2[0]) / 3.0) as f64, ((p0[2] + p1[2] + p2[2]) / 3.0) as f64];
                    let along = (p[0] - n.position[0]) * a.u[0] + (p[1] - n.position[1]) * a.u[1];
                    let (d, _) = centreline_at(e, p);
                    if along >= a.trim && along <= reach && d <= a.half {
                        marks.push(format!("marking at ({:.1}, {:.1}) in the mouth of the flush leg {} of ({:.1}, {:.1}), {along:.1} m out", p[0], p[1], e.id, n.position[0], n.position[1]));
                    }
                }
            }
        }
        if n.signalised() {
            let np = eo_props::signals::plan_node_parts(&props, ni);
            for h in &np.heads {
                let arriving = |u: [f64; 2]| (-u[1]).atan2(-u[0]);
                let off = |x: f64| ((h.bearing - x + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI).abs();
                let best = n.approaches.iter().min_by(|x, y| off(arriving(x.u)).total_cmp(&off(arriving(y.u)))).unwrap();
                if best.flush {
                    facing.push(format!("vehicle head at ({:.1}, {:.1}) faces the flush leg of ({:.1}, {:.1})", h.x, h.z, n.position[0], n.position[1]));
                }
            }
        }
    }
    marks.dedup();
    println!(
        "junctions with a flush leg on Martin Place or in the corridor: {} ({martin} on Martin Place); crosswalks or limit lines planned on a flush leg {}, marking triangles in a flush leg's mouth {}, vehicle heads facing a flush leg {}",
        nodes.len(),
        painted.len(),
        marks.len(),
        facing.len()
    );
    for x in painted.iter().chain(&marks).chain(&facing) {
        println!("    {x}");
    }
    assert!(painted.is_empty() && marks.is_empty() && facing.is_empty(), "paint or heads on flush legs: {painted:?} {marks:?} {facing:?}");
}
