//! Counts, over a whole city's drawn streets, the footway vertices that
//! have no drawn footway under them: for every run of the street plan,
//! every vertex of its centreline and each side with a footway, the middle
//! of that footway (the point `walk_route` puts a waypoint on) is asked of
//! the street world's own surface query. A vertex inside a junction's trim
//! is counted apart (the junction's corner is drawn there, not the run's
//! footway). It measures where a body would find paving; it says nothing
//! about how a street looks. The city is the process's (`EO_CITY`).
//!
//!   EO_CITY=sydney cargo run --release -p eo-player --example footway_cover                    # the city's own contract
//!   EO_CITY=sydney cargo run --release -p eo-player --example footway_cover -- --contract FILE # another contract file of the same city
//!   ... --list N                                                                               # and the first N uncovered places

use anyhow::{Result, anyhow};
use eo_player::walk_route::footway_middle;
use eo_street::{Layer, StreetWorld};
use std::sync::Arc;

/// How far along the run from an uncovered place the listing looks again.
const PACE_M: f64 = 0.75;
/// The standing tolerance of `tests/sydney_first_walk.rs`: a place with a
/// footway this near on both sides along the run is a line two strips share.
const STAND_M: f64 = 0.03;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let paths = eo_data::DataPaths::discover()?;
    let source = eo_data::city::street_contract().ok_or_else(|| anyhow!("city {} has no drawn-street contract", paths.city))?;
    let file = value("--contract").map(std::path::PathBuf::from).unwrap_or_else(|| source.file(&paths.city, &paths.repo_root));
    let list: usize = value("--list").map(|v| v.parse()).transpose()?.unwrap_or(0);
    let city = eo_data::City::load(&paths)?;
    let elevation = Arc::new(eo_data::ElevationGrid::load(&paths)?);
    let eo_structures::contract::Loaded { options: o, city: sc, .. } = eo_structures::contract::load_file(&file, &eo_structures::contract::option_edits(source))?;
    let rings = city.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    let segments = sc.segments.len();
    let w = StreetWorld::build(o, sc, eo_street::Terrain { grid: elevation, carpet_lift: lift }, eo_street::BuildingIndex::new(rings));
    // how many run ends lie at each run end (within the plan's node snap).
    let ends: Vec<[f64; 2]> = w.plan.entries.iter().flat_map(|e| [e.points[0], *e.points.last().unwrap()]).collect();
    let cell = |p: [f64; 2]| ((p[0] / 8.0).floor() as i64, (p[1] / 8.0).floor() as i64);
    let mut grid: std::collections::HashMap<(i64, i64), Vec<[f64; 2]>> = Default::default();
    for p in &ends {
        grid.entry(cell(*p)).or_default().push(*p);
    }
    let ends_near = |p: [f64; 2]| {
        let (cx, cz) = cell(p);
        (-1..=1).flat_map(|i| (-1..=1).map(move |j| (cx + i, cz + j))).filter_map(|k| grid.get(&k)).flatten().filter(|q| (q[0] - p[0]).hypot(q[1] - p[1]) <= w.o.node_snap).count()
    };
    // by where the vertex is: footway sides; with no footway under the middle of the footway; of those with another drawn
    // layer there (a carriageway or a verge over it); with nothing drawn there; and of those last, on a line two strips
    // share (a footway on both sides within the standing tolerance along the run).
    const WHERE: [&str; 4] = [
        "inside a run (a bend or a straight vertex of its centreline)",
        "where two runs meet end to end with no junction",
        "where a run ends and no other run does (the end of the street: the footway's own edge)",
        "inside a junction's trim (a corner is drawn there, not the run's footway)",
    ];
    let footway = |l: Option<Layer>| matches!(l, Some(Layer::Sidewalk | Layer::CurbTop | Layer::Ramp));
    let mut counts = [[0usize; 5]; 4];
    let mut shown = 0;
    for e in &w.plan.entries {
        for (i, s) in e.cum.iter().enumerate() {
            let f = e.frame(*s, false);
            let at = if *s < e.s0() - 1e-9 || *s > e.s1() + 1e-9 || (i == 0 && e.approach_start.is_some()) || (i + 1 == e.cum.len() && e.approach_end.is_some()) {
                3
            } else if i > 0 && i + 1 < e.cum.len() {
                0
            } else if ends_near(e.points[i]) >= 2 {
                1
            } else {
                2
            };
            for (k, side) in [(0usize, 1.0f64), (1, -1.0)] {
                if e.walks[k] < w.o.min_sidewalk_width {
                    continue;
                }
                let p = f.at(side * footway_middle(e, k, &w.o));
                let here = w.paved_layer_at(p[0], p[1]);
                counts[at][0] += 1;
                if footway(here) {
                    continue;
                }
                counts[at][1] += 1;
                let beside = |d: f64| w.paved_layer_at(p[0] + f.tx * d, p[1] + f.tz * d);
                let seam = here.is_none() && footway(beside(-STAND_M)) && footway(beside(STAND_M));
                counts[at][if here.is_some() { 2 } else { 3 }] += 1;
                counts[at][4] += usize::from(seam);
                if here.is_none() && !seam && at < 2 && shown < list {
                    shown += 1;
                    println!("  nothing drawn under ({:.2}, {:.2}): run {} vertex {i} of {}, side {k}, {}; {:?} a pace back and {:?} a pace on", p[0], p[1], e.id, e.points.len(), WHERE[at], beside(-PACE_M), beside(PACE_M));
                }
            }
        }
    }
    println!("{}: {segments} segments, {} runs, {} junctions", file.strip_prefix(&paths.repo_root).unwrap_or(&file).display(), w.plan.entries.len(), w.plan.nodes.len());
    println!("footway vertices: a vertex of a run's centreline, on each side with a footway, asked at the middle of that footway.");
    println!("  sides | no footway there | another drawn layer there | nothing drawn there | of those, on a line two strips share (a footway within {STAND_M} m both ways)");
    for (what, c) in WHERE.iter().zip(counts) {
        println!("  {:>6} {:>6} {:>6} {:>6} {:>6}  {what}", c[0], c[1], c[2], c[3], c[4]);
    }
    let holes: usize = counts[..2].iter().map(|c| c[3] - c[4]).sum();
    println!("holes (nothing drawn under a footway vertex on a run or where two runs meet, lines two strips share left out): {holes} of {} sides", counts[0][0] + counts[1][0]);
    Ok(())
}
