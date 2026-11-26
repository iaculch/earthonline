//! What the two Sydney structure tests share (`city_structures_sydney_process.rs`,
//! `city_structures_not_met_sydney_process.rs`): the process's setting, the
//! street as a host builds it, and the three readings of the built decks
//! against the joined street and the city's buildings. The readings are
//! written here, apart from the engine's own (`eo_structures::city_hold`),
//! which holds the decks that would fail them.
#![allow(dead_code)]

use eo_data::standards::CaStandards;
use eo_street::{BuildingIndex, Layer, StreetWorld, Terrain};
use eo_structures::contract::Loaded;
use eo_structures::{ChainKind, EndKind, StructureWorld};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A paved end is read against the paving at most this far from the end point.
pub const PAVED_END_REACH_M: f64 = 0.15;
/// The decks are sampled this far apart, along and across, against the street.
pub const CLEAR_GRID_M: f64 = 0.5;
/// And this far apart against the buildings.
pub const BUILDING_GRID_M: f64 = 1.0;

/// The bars of the built decks that Sydney's decks do not meet, as
/// `found_lines` writes them: none. A deck that would not meet one is held
/// by the engine (`eo_structures::city_hold`), so no line is expected; the
/// two tests hold this list so a change is seen.
pub const EXPECTED_NOT_MET: &[&str] = &[];

/// Sydney, with the landmark opt-in from the environment. Call first, once, in a test alone in its process.
pub fn as_sydney_with_landmarks() {
    // SAFETY: the only test of its process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(eo_data::city::ENV, eo_data::city::SYDNEY);
        std::env::set_var(eo_landmarks::features::CITY_LANDMARKS_ENV, "1");
    }
}

/// `Kept: <n> segments of <m> ways` of the structures file's NOTICE.
pub fn notice_kept(paths: &eo_data::DataPaths) -> (usize, usize) {
    let file = paths.city_file(paths.city.structures_file().unwrap());
    let notice = file.with_file_name(file.file_name().unwrap().to_str().unwrap().replace(".json.gz", ".NOTICE.txt"));
    let text = std::fs::read_to_string(&notice).unwrap_or_else(|e| panic!("{}: {e}", notice.display()));
    let line = text.lines().find(|l| l.starts_with("Kept: ")).expect("the NOTICE says what it keeps");
    let n: Vec<usize> = line.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    (n[0], n[1])
}

/// The street world of a loaded contract, as eo-app's streets.rs builds it.
pub fn street_of(paths: &eo_data::DataPaths, city: &eo_data::City, loaded: Loaded) -> StreetWorld {
    let grid = Arc::new(eo_data::ElevationGrid::load(paths).unwrap());
    let Loaded { options: o, city: sc, .. } = loaded;
    let plan = eo_street::plan::build_plan(&sc, &o);
    let rings = city.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    StreetWorld::from_plan(o, sc, plan, Terrain { grid, carpet_lift: lift }, BuildingIndex::new(rings))
}

fn carriageway_at(streets: &StreetWorld, x: f64, z: f64) -> Option<f64> {
    streets.paved_layer_at(x, z).filter(|l| *l == Layer::Carriageway).and_then(|_| streets.paved_at(x, z))
}

pub struct PavedEnds {
    pub read: usize,
    pub met: usize,
    pub tolerance: f64,
    /// (stable key, line)
    pub off: Vec<String>,
    pub unpaved: Vec<String>,
    pub keys: Vec<String>,
}

/// Every paved end of a built deck or open road against the street's carriageway nearest it within reach.
pub fn paved_ends(w: &StructureWorld, streets: &StreetWorld, ca: &CaStandards) -> PavedEnds {
    let tolerance = ca.metric("curb-height-sf-standard").unwrap() + 0.03;
    let mut out = PavedEnds { read: 0, met: 0, tolerance, off: vec![], unpaved: vec![], keys: vec![] };
    for c in w.chains().iter().filter(|c| c.is_built() && matches!(c.kind, ChainKind::Deck | ChainKind::Below)) {
        for (e, _) in c.ends.iter().enumerate().filter(|(_, x)| x.kind == EndKind::Paved) {
            out.read += 1;
            let s = if e == 0 { 0.0 } else { c.length() };
            let (f, y) = (c.frame(s), c.y_at(s));
            // the end point, then eight points round it at the reach.
            let mut best: Option<(f64, f64)> = carriageway_at(streets, f.x, f.z).map(|sy| (0.0, sy));
            if best.is_none() {
                for k in 0..8 {
                    let a = k as f64 * std::f64::consts::FRAC_PI_4;
                    if let Some(sy) = carriageway_at(streets, f.x + a.cos() * PAVED_END_REACH_M, f.z + a.sin() * PAVED_END_REACH_M) {
                        if best.is_none_or(|b| (sy - y).abs() < (b.1 - y).abs()) {
                            best = Some((PAVED_END_REACH_M, sy));
                        }
                    }
                }
            }
            let name = format!("the {} of chain {} ({}, ways {})", if e == 0 { "start" } else { "end" }, c.id, c.name(), c.ways().join(","));
            let key = format!("paved end: ways {} {}", c.ways().join(","), if e == 0 { "start" } else { "end" });
            match best {
                Some((_, sy)) if (y - sy).abs() <= tolerance => out.met += 1,
                Some((d, sy)) => {
                    out.off.push(format!("{name} at ({:.1}, {:.1}) is {:+.3} m off the street's carriageway {d:.2} m away (deck {y:.3}, street {sy:.3})", f.x, f.z, y - sy));
                    out.keys.push(key);
                }
                None => {
                    out.unpaved.push(format!("{name} at ({:.1}, {:.1}): no carriageway is drawn within {PAVED_END_REACH_M} m (deck {y:.3}, the street's surface there {:.3})", f.x, f.z, streets.surface_at(f.x, f.z, None)));
                    out.keys.push(key);
                }
            }
        }
    }
    out
}

pub struct Clearances {
    pub samples: usize,
    pub flush: usize,
    pub over: usize,
    /// By chain: the samples under the clearance, in the deck's body and over the deck top, the least soffit - surface, and where.
    pub low: BTreeMap<String, ([usize; 3], f64, String)>,
    pub keys: Vec<String>,
}

impl Clearances {
    /// Samples under the clearance, in a deck's body, over a deck's top.
    pub fn totals(&self) -> [usize; 3] {
        self.low.values().fold([0; 3], |a, v| [a[0] + v.0[0], a[1] + v.0[1], a[2] + v.0[2]])
    }
}

/// Every built deck sampled over its roadway's width against the drawn
/// carriageways. A sample on a carriageway is one of:
///
/// * flush with it (a join: the deck top within the kerb height + 3 cm);
/// * over it by the table's local clearance or more, soffit to surface;
/// * over it by less (`low[0]`: the bar "every built deck clears every
///   drawn carriageway under it");
/// * a carriageway inside the deck's body, between soffit and top (`low[1]`);
/// * a carriageway over the deck's top by more than the join's tolerance
///   (`low[2]`: the deck is under the street's surface there).
pub fn clearances(w: &StructureWorld, streets: &StreetWorld, ca: &CaStandards) -> Clearances {
    let tolerance = ca.metric("curb-height-sf-standard").unwrap() + 0.03;
    let clearance = ca.metric("structure-vertical-clearance-local").unwrap();
    let mut out = Clearances { samples: 0, flush: 0, over: 0, low: BTreeMap::new(), keys: vec![] };
    for c in w.chains().iter().filter(|c| c.is_built() && c.kind == ChainKind::Deck) {
        let n = (c.length() / CLEAR_GRID_M).ceil().max(1.0) as usize;
        for i in 0..=n {
            let s = c.length() * i as f64 / n as f64;
            let (f, top, half) = (c.frame(s), c.y_at(s), c.half_at(s));
            let soffit = top - c.depth_at(s);
            let m = (2.0 * half / CLEAR_GRID_M).ceil().max(1.0) as usize;
            for k in 0..=m {
                let u = -half + 2.0 * half * k as f64 / m as f64;
                let (x, z) = (f.x + f.nx * u, f.z + f.nz * u);
                let Some(sy) = carriageway_at(streets, x, z) else { continue };
                out.samples += 1;
                if (top - sy).abs() <= tolerance {
                    out.flush += 1;
                } else if soffit - sy >= clearance - 1e-6 {
                    out.over += 1;
                } else {
                    let which = if sy < soffit { 0 } else if sy < top { 1 } else { 2 };
                    let key = format!("chain {} ({}, level {}, ways {})", c.id, c.name(), c.level, c.ways().join(","));
                    let e = out.low.entry(key).or_insert(([0; 3], f64::INFINITY, String::new()));
                    e.0[which] += 1;
                    if soffit - sy < e.1 {
                        e.1 = soffit - sy;
                        e.2 = format!("({x:.1}, {z:.1}), station {s:.0} of {:.0} m: soffit {soffit:.2}, deck top {top:.2}, street {sy:.2}", c.length());
                    }
                    let k = format!("{}: ways {}", ["clearance", "street in the deck", "deck under the street"][which], c.ways().join(","));
                    if !out.keys.contains(&k) {
                        out.keys.push(k);
                    }
                }
            }
        }
    }
    out
}

pub struct Hit {
    pub station: bool,
    pub line: String,
    pub key: String,
}

/// Every building of the city a built deck's volume (soffit to barrier
/// top, over the roadway and both barriers' bases) stands in: the
/// building's footprint under a deck sample and its top (the ground there
/// plus its height) over the deck's soffit there. Every record is read, a
/// record whose footprint lies over another's too. A record the landmarks
/// file names as a floor over the street (`stationFloor`) is marked, and is
/// a bar not met like any other: nothing is excused.
pub fn buildings_in_decks(w: &StructureWorld, city: &eo_data::City, paths: &eo_data::DataPaths, ca: &CaStandards) -> Vec<Hit> {
    let barrier = ca.metric("concrete-barrier-type-60m-base-width").unwrap();
    let rings: Vec<Vec<[f64; 2]>> = city.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let boxes: Vec<[f64; 4]> = rings.iter().map(|r| r.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])).collect();
    let grid = eo_data::ElevationGrid::load(paths).unwrap();
    let floors = station_floor_records(paths);
    let is_floor = |id: &str| floors.iter().any(|r| id.trim_start_matches(|c: char| !c.is_ascii_digit()) == r);
    let mut found: BTreeMap<(String, u32), (usize, f64, f64)> = BTreeMap::new();
    for c in w.chains().iter().filter(|c| c.is_built() && c.kind == ChainKind::Deck) {
        // the buildings whose box the chain's own box (grown by its width) meets.
        let reach = c.max_half() + barrier;
        let cb = c.points.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0] - reach), b[1].min(p[1] - reach), b[2].max(p[0] + reach), b[3].max(p[1] + reach)]);
        let near: Vec<usize> = (0..rings.len()).filter(|&i| rings[i].len() >= 3 && boxes[i][0] <= cb[2] && boxes[i][2] >= cb[0] && boxes[i][1] <= cb[3] && boxes[i][3] >= cb[1]).collect();
        let n = (c.length() / BUILDING_GRID_M).ceil().max(1.0) as usize;
        for i in 0..=n {
            let s = c.length() * i as f64 / n as f64;
            let (f, top, half) = (c.frame(s), c.y_at(s), c.half_at(s) + barrier);
            let soffit = top - c.depth_at(s);
            let m = (2.0 * half / BUILDING_GRID_M).ceil().max(1.0) as usize;
            for k in 0..=m {
                let u = -half + 2.0 * half * k as f64 / m as f64;
                let (x, z) = (f.x + f.nx * u, f.z + f.nz * u);
                for &bi in near.iter().filter(|&&bi| x >= boxes[bi][0] && x <= boxes[bi][2] && z >= boxes[bi][1] && z <= boxes[bi][3] && eo_street::point_in_ring(x, z, &rings[bi])) {
                    let b = &city.buildings[bi];
                    let roof = grid.sample(x, z).unwrap_or(f64::NEG_INFINITY) + b.height as f64;
                    if roof > soffit {
                        let e = found.entry((b.id.clone(), c.id)).or_insert((0, roof, soffit));
                        e.0 += 1;
                        if roof - soffit > e.1 - e.2 {
                            (e.1, e.2) = (roof, soffit);
                        }
                    }
                }
            }
        }
    }
    found
        .into_iter()
        .map(|((id, chain), (n, roof, soffit))| {
            let c = w.chain(chain).unwrap();
            Hit { station: is_floor(&id), line: format!("building {id} in chain {chain} ({}, ways {}): {n} samples {BUILDING_GRID_M} m apart, roof {roof:.1} m over a soffit at {soffit:.1} m", c.name(), c.ways().join(",")), key: format!("building {id} in ways {}", c.ways().join(",")) }
        })
        .collect()
}

/// The records the landmarks file names as a floor over the street (`stationFloor`).
pub fn station_floor_records(paths: &eo_data::DataPaths) -> Vec<String> {
    let file = eo_landmarks::city_set::load(paths).unwrap();
    file.station_floor.as_array().map(|a| a.iter().filter_map(|r| r["record"].as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// The bars not met, one stable line each (no measured figure), sorted.
pub fn found_lines(ends: &PavedEnds, cl: &Clearances, hits: &[Hit]) -> Vec<String> {
    let mut v: Vec<String> = ends.keys.iter().cloned().chain(cl.keys.iter().cloned()).chain(hits.iter().map(|h| h.key.clone())).collect();
    v.sort();
    v
}
