//! Sydney's pedestrian streets (the contract's declared flush classes,
//! eo-street `Entry::flush`) as the props and the street paint treat them,
//! with pedestrian streets ON, held to bars that are each 0:
//!
//! * no marking triangle within a flush run (between its trims) or within a
//!   junction whose legs are all flush;
//! * no crosswalk or limit line on a flush approach (planned or drawn);
//! * no vehicle signal head facing a flush leg, and no pedestrian crossing
//!   (with its heads) across one;
//! * no parked car on a flush run, and no parking stall planned on one;
//! * no tactile pad inside a flush run away from its ends: pads only where
//!   a flush leg meets a junction with a kerbed leg;
//! * at every junction with a flush leg, the vehicle legs' crosswalks and
//!   limit lines are the ones the same place has with pedestrian streets
//!   OFF (where the junction does not exist off, none); each difference is
//!   printed with the contract's crossing evidence near it, and a
//!   difference without evidence is a failure.
//!
//! The denominator is printed: the drawn flush runs, their contract
//! segments and length, and the walk corridor's subset. Both states are
//! loaded in this one process by setting the switch (eo-structures
//! `contract::set_pedestrian_switches`) inside the one fixture; no other
//! test in this binary reads it. It checks where things are planned; it
//! says nothing about how the streets look.
//!
//!   cargo test --release -p eo-props --test sydney_pedestrian_streets -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_props::{JsProps, Model, PropsWorld, Standards};
use eo_street::plan::{Entry, Node};
use eo_street::{Layer, StreetWorld};
use eo_structures::contract;
use std::collections::BTreeSet;
use std::sync::{Arc, Once, OnceLock};

type P2 = [f64; 2];

struct Fx {
    paths: eo_data::DataPaths,
    on: Arc<StreetWorld>,
    off: Arc<StreetWorld>,
    /// The walk corridor (min x, max x, min z, max z), game metres.
    corridor: [f64; 4],
}

fn world(paths: &eo_data::DataPaths, keep: bool) -> Arc<StreetWorld> {
    contract::set_pedestrian_switches(keep, !keep);
    let source = StreetContract::CityFile(city::STREET_CONTRACT_KIND);
    let file = source.file(&paths.city, &paths.repo_root);
    let contract::Loaded { options: o, city: sc, flush_highways, flush_stripped, .. } = contract::load_file(&file, &contract::option_edits(source)).unwrap();
    assert!(!flush_highways.is_empty(), "Sydney's contract declares a flush class");
    assert_eq!(flush_stripped > 0, !keep, "the strip runs only with pedestrian streets off");
    let plan = eo_street::plan::build_plan(&sc, &o);
    let c = eo_data::City::load(paths).unwrap();
    let grid = Arc::new(eo_data::ElevationGrid::load(paths).unwrap());
    let rings = c.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    Arc::new(StreetWorld::from_plan(o, sc, plan, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings)))
}

fn fx() -> &'static Fx {
    static ONCE: Once = Once::new();
    // before anything reads the city: one process, one city.
    ONCE.call_once(|| unsafe { std::env::set_var("EO_CITY", city::SYDNEY) });
    static FX: OnceLock<Fx> = OnceLock::new();
    FX.get_or_init(|| {
        let paths = eo_data::DataPaths::discover().unwrap();
        assert_eq!(paths.city.as_str(), city::SYDNEY);
        let on = world(&paths, true);
        let off = world(&paths, false);
        // back to what the environment says.
        contract::set_pedestrian_switches(false, false);
        let cfg: serde_json::Value = serde_json::from_slice(&std::fs::read(paths.repo_root.join("scripts/world-data/cities/sydney.json")).unwrap()).unwrap();
        let b = &cfg["streets"]["walkCorridor"];
        let f = eo_data::Frame::city();
        let x = |k: &str| (b[k].as_f64().unwrap() - f.center_lon) * f.m_per_deg_lon;
        let z = |k: &str| -(b[k].as_f64().unwrap() - f.center_lat) * f.m_per_deg_lat;
        Fx { paths, on, off, corridor: [x("minLon"), x("maxLon"), z("maxLat"), z("minLat")] }
    })
}

/// (distance, station, signed lateral +left) of `p` from the entry's centreline.
fn nearest(e: &Entry, p: P2) -> Option<(f64, f64, f64)> {
    let mut best: Option<(f64, f64, f64)> = None;
    for i in 0..e.points.len().saturating_sub(1) {
        let (a, b) = (e.points[i], e.points[i + 1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dz * dz;
        if l2 < 1e-12 {
            continue;
        }
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
        let q = [a[0] + dx * t, a[1] + dz * t];
        let d = (p[0] - q[0]).hypot(p[1] - q[1]);
        let l = l2.sqrt();
        let lat = ((p[0] - q[0]) * -dz + (p[1] - q[1]) * dx) / l;
        if best.is_none_or(|bb| d < bb.0) {
            best = Some((d, e.cum[i] + t * l, lat));
        }
    }
    best
}

/// On the flush run `e` between its trims, at least `inset` from either trim, within its half less `edge`
/// (beside its centreline: not in the round beyond either end, where the strip stops).
fn inside_run(e: &Entry, p: P2, inset: f64, edge: f64) -> bool {
    let n = e.points.len();
    if n < 2 {
        return false;
    }
    let ahead = |a: P2, b: P2, q: P2| (q[0] - a[0]) * (b[0] - a[0]) + (q[1] - a[1]) * (b[1] - a[1]) >= 0.0;
    if !ahead(e.points[0], e.points[1], p) || !ahead(e.points[n - 1], e.points[n - 2], p) {
        return false;
    }
    nearest(e, p).is_some_and(|(d, s, _)| d <= e.half - edge && s >= e.trim_start + inset && s <= e.length - e.trim_end - inset)
}

fn node_reach(n: &Node) -> f64 {
    n.approaches.iter().map(|a| a.trim).fold(0.0, f64::max) + n.band_depth.max(0.0)
}

fn flush_runs(w: &StreetWorld) -> Vec<usize> {
    (0..w.plan.entries.len()).filter(|&i| w.plan.entries[i].flush).collect()
}

/// The tiles a flush run or its nodes touch, with their neighbours.
fn flush_tiles(w: &StreetWorld) -> Vec<(i32, i32)> {
    let mut keys: BTreeSet<(i32, i32)> = BTreeSet::new();
    for &i in &flush_runs(w) {
        for p in &w.plan.entries[i].points {
            let k = eo_street::tile_key(p[0], p[1]);
            for dz in -1..=1 {
                for dx in -1..=1 {
                    keys.insert((k.0 + dx, k.1 + dz));
                }
            }
        }
    }
    let have: BTreeSet<(i32, i32)> = w.tile_keys().into_iter().collect();
    keys.into_iter().filter(|k| have.contains(k)).collect()
}

/// A junction's crosswalks ('C') and limit lines ('L') on its kerbed legs,
/// by the rule eo-street's mesh draws them with (`emit_approach_paint`):
/// the kind, the place on the leg's axis, and the leg's direction.
fn junction_paint(w: &StreetWorld, n: &Node) -> Vec<(char, P2, P2)> {
    let o = &w.o;
    let mut out = vec![];
    if !n.earns_paint {
        return out;
    }
    for app in &n.approaches {
        let e = &w.plan.entries[app.entry];
        if app.flush || e.structure_leg.is_some() {
            continue;
        }
        let available = app.run_length - if app.at_start { e.trim_end } else { e.trim_start };
        let band0 = app.trim + o.crosswalk_clearance;
        let band1 = band0 + n.band_depth;
        let at = |d: f64| [n.position[0] + app.u[0] * d, n.position[1] + app.u[1] * d];
        if app.crossing_painted && band1 + 0.4 <= available {
            out.push(('C', at((band0 + band1) / 2.0), app.u));
        }
        if app.flows_toward && band1 + o.stop_bar_clearance + o.stop_bar_depth + 0.2 <= available {
            out.push(('L', at(band1 + o.stop_bar_clearance + o.stop_bar_depth / 2.0), app.u));
        }
    }
    out
}

/// Every bar's count, measured once and printed once.
struct Report {
    marks_on_runs: usize,
    marks_at_pure: usize,
    marks_unexplained: usize,
    marks_at: Vec<String>,
    painted: Vec<String>,
    heads_flush: usize,
    ped_flush: usize,
    facing: Vec<String>,
    parked_flush: usize,
    parked_unexplained: usize,
    stalls: usize,
    pads_inside: usize,
    where_: Vec<String>,
    unexplained: usize,
    diffs: Vec<String>,
    crossings: Vec<String>,
}

fn report() -> &'static Report {
    static R: OnceLock<Report> = OnceLock::new();
    R.get_or_init(measure)
}

fn measure() -> Report {
    let fx = fx();
    let w = &fx.on;
    let runs = flush_runs(w);
    let in_corridor = |p: P2| p[0] >= fx.corridor[0] && p[0] <= fx.corridor[1] && p[1] >= fx.corridor[2] && p[1] <= fx.corridor[3];
    let segs: Vec<usize> = (0..w.city.segments.len()).filter(|&i| w.o.flush_highways.contains(&w.city.segments[i].highway)).collect();
    let seg_len = |i: usize| w.city.segments[i].points.windows(2).map(|q| (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1])).sum::<f64>();
    let all_m: f64 = segs.iter().map(|&i| seg_len(i)).sum();
    let corr: Vec<usize> = segs.iter().copied().filter(|&i| w.city.segments[i].points.iter().any(|p| in_corridor(*p))).collect();
    let corr_m: f64 = corr.iter().map(|&i| seg_len(i)).sum();
    let runs_m: f64 = runs.iter().map(|&i| w.plan.entries[i].length).sum();
    println!(
        "denominator: {} flush runs ({:.0} m) from {} contract segments of the flush classes {:?} ({:.0} m); in the walk corridor {} segments ({:.0} m)",
        runs.len(),
        runs_m,
        segs.len(),
        w.o.flush_highways,
        all_m,
        corr.len(),
        corr_m
    );
    assert!(!runs.is_empty(), "pedestrian streets on draw no flush run");
    let flush_nodes: Vec<usize> = (0..w.plan.nodes.len()).filter(|&ni| w.plan.nodes[ni].approaches.iter().any(|a| a.flush)).collect();
    let pure: Vec<usize> = flush_nodes.iter().copied().filter(|&ni| w.plan.nodes[ni].approaches.iter().all(|a| a.flush)).collect();
    let mixed: Vec<usize> = flush_nodes.iter().copied().filter(|&ni| w.plan.nodes[ni].approaches.iter().any(|a| !a.flush)).collect();
    let signalised: Vec<usize> = mixed.iter().copied().filter(|&ni| w.plan.nodes[ni].signalised()).collect();
    println!("  junctions with a flush leg {}: all legs flush {}, with a kerbed leg {} (signalised {})", flush_nodes.len(), pure.len(), mixed.len(), signalised.len());

    // where a flush run lies on a kerbed run's carriageway away from every junction.
    let at_unjoined = |p: P2| {
        w.plan.entries.iter().any(|e| !e.flush && e.structure_leg.is_none() && nearest(e, p).is_some_and(|x| x.0 <= e.half))
            && w.plan.nodes.iter().all(|n| (p[0] - n.position[0]).hypot(p[1] - n.position[1]) > node_reach(n) + 2.0)
    };
    let mut crossings: Vec<String> = vec![];
    for &i in &runs {
        let e = &w.plan.entries[i];
        let mut s = 0.0;
        let mut last_hit = f64::NEG_INFINITY;
        while s <= e.length + 0.999 {
            let s_at = s.min(e.length);
            let f = e.frame(s_at, false);
            // the centreline and both edges of the strip (less 0.3 m).
            let hit = [0.0, e.half - 0.3, 0.3 - e.half].into_iter().map(|u| f.at(u)).find(|q| at_unjoined(*q));
            if let Some(p) = hit {
                if s - last_hit > 5.0 {
                    crossings.push(format!("{} at {s_at:.1} of {:.1} m, ({:.1}, {:.1}), on {}", e.id, e.length, p[0], p[1], under(w, p)));
                }
                last_hit = s;
            }
            s += 1.0;
        }
    }

    // 1. marking triangles within a flush run or a junction of flush legs alone.
    let keys = flush_tiles(w);
    let mut marks_unexplained = 0usize;
    let (mut marks, mut marks_on_runs, mut marks_at_pure) = (0usize, 0usize, 0usize);
    let mut marks_at: Vec<String> = vec![];
    for k in &keys {
        let m = w.tile_mesh(*k);
        for (t, l) in m.layers.iter().enumerate() {
            if *l != Layer::Marking {
                continue;
            }
            marks += 1;
            let v = |j: usize| m.positions[m.indices[3 * t + j] as usize];
            let (a, b, c) = (v(0), v(1), v(2));
            let p = [((a[0] + b[0] + c[0]) / 3.0) as f64, ((a[2] + b[2] + c[2]) / 3.0) as f64];
            if runs.iter().any(|&i| inside_run(&w.plan.entries[i], p, 0.0, 0.0)) {
                marks_on_runs += 1;
                marks_unexplained += usize::from(!at_unjoined(p));
                marks_at.push(format!("run ({:.1}, {:.1}) under {}", p[0], p[1], under(w, p)));
            } else if pure.iter().any(|&ni| (p[0] - w.plan.nodes[ni].position[0]).hypot(p[1] - w.plan.nodes[ni].position[1]) <= node_reach(&w.plan.nodes[ni])) {
                marks_at_pure += 1;
                marks_at.push(format!("flush junction ({:.1}, {:.1})", p[0], p[1]));
            }
        }
    }
    println!("  bar 1: marking triangles within a flush run {marks_on_runs}, within a junction of flush legs alone {marks_at_pure} (of {marks} marking triangles over {} tiles) {:?}", keys.len(), &marks_at[..marks_at.len().min(20)]);

    // 2. crosswalks and limit lines planned on a flush approach.
    let painted: Vec<String> = flush_nodes
        .iter()
        .flat_map(|&ni| w.plan.nodes[ni].approaches.iter().filter(|a| a.flush && a.crossing_painted).map(move |_| ni))
        .map(|ni| format!("({:.1}, {:.1})", w.plan.nodes[ni].position[0], w.plan.nodes[ni].position[1]))
        .collect();
    println!("  bar 2: flush approaches planned with a crosswalk {} {painted:?}", painted.len());

    // 3. vehicle signal heads facing a flush leg; pedestrian crossings across one.
    let js = Arc::new(JsProps::load().unwrap());
    let std = Standards::load(&eo_data::CaStandards::load(&fx.paths).unwrap()).unwrap();
    let props = PropsWorld::new(w.clone(), js, std);
    let (mut heads, mut heads_flush, mut ped_heads, mut ped_flush) = (0usize, 0usize, 0usize, 0usize);
    let mut facing: Vec<String> = vec![];
    for &ni in &signalised {
        let n = &w.plan.nodes[ni];
        let np = eo_props::signals::plan_node_parts(&props, ni);
        for h in &np.heads {
            heads += 1;
            let arriving = |u: P2| (-u[1]).atan2(-u[0]);
            let off = |a: f64| ((h.bearing - a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI).abs();
            let best = n.approaches.iter().min_by(|a, b| off(arriving(a.u)).total_cmp(&off(arriving(b.u)))).unwrap();
            if best.flush {
                heads_flush += 1;
                facing.push(format!("head at ({:.1}, {:.1}) of ({:.1}, {:.1})", h.x, h.z, n.position[0], n.position[1]));
            }
        }
        for h in &np.ped_heads {
            ped_heads += 1;
            // a crossing across a flush leg runs square to it, over its band.
            let across = n.approaches.iter().filter(|a| a.flush).any(|a| {
                let e = &w.plan.entries[a.entry];
                (h.bearing.cos() * a.u[0] + h.bearing.sin() * a.u[1]).abs() < 0.3 && nearest(e, [h.x, h.z]).is_some_and(|(d, _, _)| d <= e.half + 1.5)
            });
            if across {
                ped_flush += 1;
                facing.push(format!("pedestrian head at ({:.1}, {:.1}) of ({:.1}, {:.1})", h.x, h.z, n.position[0], n.position[1]));
            }
        }
    }
    println!("  bar 3: vehicle heads facing a flush leg {heads_flush} of {heads}; pedestrian heads of a crossing across a flush leg {ped_flush} of {ped_heads}, at {} signalised junctions with a flush leg {facing:?}", signalised.len());

    // 4 and 5. parked cars and stalls on flush runs; tactile pads inside them.
    let (mut parked, mut parked_flush, mut pads, mut pads_inside, mut pads_at_joins) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut parked_unexplained = 0usize;
    let mut where_: Vec<String> = vec![];
    let reach = w.o.ramp_run + w.o.curb_top_width + 0.5;
    for k in props.tile_keys().into_iter().filter(|k| keys.contains(k)) {
        let t = props.plan_tile(k);
        for c in &t.parked {
            parked += 1;
            let p = [c.pos[0], c.pos[2]];
            if w.plan.entries[c.entry as usize].flush || runs.iter().any(|&i| inside_run(&w.plan.entries[i], p, 0.0, 0.0)) {
                parked_flush += 1;
                parked_unexplained += usize::from(!at_unjoined(p));
                where_.push(format!("car ({:.1}, {:.1}) of {} under {}", p[0], p[1], w.plan.entries[c.entry as usize].id, under(w, p)));
            }
        }
        for pr in t.props.iter().filter(|p| p.model == Model::TactilePad) {
            pads += 1;
            let p = [pr.pos[0], pr.pos[2]];
            if runs.iter().any(|&i| inside_run(&w.plan.entries[i], p, reach, 0.0)) {
                pads_inside += 1;
                where_.push(format!("pad ({:.1}, {:.1})", p[0], p[1]));
            } else if mixed.iter().any(|&ni| (p[0] - w.plan.nodes[ni].position[0]).hypot(p[1] - w.plan.nodes[ni].position[1]) <= node_reach(&w.plan.nodes[ni]) + reach) {
                pads_at_joins += 1;
            }
        }
    }
    let stalls: usize = runs.iter().map(|&i| eo_props::parking::plan_entry(&props, i).len()).sum();
    let frontage = eo_props::parking_rules::ParkingJs::load().unwrap().lot_frontages.len();
    println!(
        "  bar 4: parked cars on a flush run {parked_flush} of {parked} on its tiles, cars planned for a flush run {stalls}; lot frontages read for Sydney {frontage} (no street survey: none is carried by a flush segment)"
    );
    println!("  bar 5: tactile pads inside a flush run away from its ends {pads_inside} of {pads} on its tiles; at junctions where a flush leg meets a kerbed leg {pads_at_joins} {where_:?}");

    // 6. the vehicle legs' junction paint at every junction with a flush leg, against the same place off.
    let off = &fx.off;
    let evidence = |p: P2| -> Option<String> {
        let near_node = w.city.crossing_nodes.iter().map(|(q, a)| ((q[0] - p[0]).hypot(q[1] - p[1]), a.clone())).filter(|x| x.0 <= 6.0).min_by(|a, b| a.0.total_cmp(&b.0));
        let near_line = w.city.crossings.iter().filter_map(|(pts, _)| pts.windows(2).map(|q| seg_dist(p, q[0], q[1])).reduce(f64::min)).filter(|d| *d <= 6.0).reduce(f64::min);
        match (near_node, near_line) {
            (Some((d, a)), _) => Some(format!("crossing node {a:?} {d:.1} m away")),
            (None, Some(d)) => Some(format!("mapped crossing {d:.1} m away")),
            _ => None,
        }
    };
    let (mut compared, mut same, mut differ, mut unexplained) = (0usize, 0usize, 0usize, 0usize);
    let mut diffs: Vec<String> = vec![];
    for &ni in &mixed {
        let n = &w.plan.nodes[ni];
        let mine = junction_paint(w, n);
        let theirs: Vec<(char, P2, P2)> = off.plan.nodes.iter().filter(|m| (m.position[0] - n.position[0]).hypot(m.position[1] - n.position[1]) < 0.05).flat_map(|m| junction_paint(off, m)).collect();
        let matched = |a: &(char, P2, P2), list: &[(char, P2, P2)]| list.iter().any(|b| b.0 == a.0 && (a.1[0] - b.1[0]).hypot(a.1[1] - b.1[1]) < 0.25);
        compared += 1;
        let mut here = vec![];
        for a in &mine {
            if !matched(a, &theirs) {
                here.push((format!("{} on ({:.1}, {:.1}) only with pedestrian streets on", a.0, a.1[0], a.1[1]), a.1));
            }
        }
        for b in &theirs {
            if !matched(b, &mine) {
                here.push((format!("{} on ({:.1}, {:.1}) only with them off", b.0, b.1[0], b.1[1]), b.1));
            }
        }
        if here.is_empty() {
            same += 1;
            continue;
        }
        differ += 1;
        for (what, p) in here {
            let ev = evidence(p);
            unexplained += usize::from(ev.is_none());
            diffs.push(format!("junction ({:.1}, {:.1}): {what}; evidence: {}", n.position[0], n.position[1], ev.unwrap_or_else(|| "none".into())));
        }
    }
    println!("  bar 6: junctions with a flush and a kerbed leg {compared}: vehicle paint as with pedestrian streets off {same}, differing {differ}; differences without contract crossing evidence {unexplained}");
    for d in &diffs {
        println!("    {d}");
    }

    Report { marks_on_runs, marks_at_pure, marks_unexplained, marks_at, painted, heads_flush, ped_flush, facing, parked_flush, parked_unexplained, stalls, pads_inside, where_, unexplained, diffs, crossings }
}

/// The bars this state meets, each 0: no crosswalk planned on a flush
/// approach, no signal head or pedestrian crossing for a flush leg, no car
/// planned for a flush run, no tactile pad inside one, and the vehicle legs'
/// junction paint at every junction with a flush leg as it is off.
#[test]
fn pedestrian_streets_carry_no_vehicle_paint_heads_or_parking() {
    let r = report();
    assert!(r.painted.is_empty(), "crosswalks planned on flush approaches at {:?}", r.painted);
    assert_eq!(r.heads_flush + r.ped_flush, 0, "signal heads for a flush leg: {:?}", r.facing);
    assert_eq!(r.stalls, 0, "cars planned for flush runs");
    assert_eq!(r.pads_inside, 0, "tactile pads inside a flush run: {:?}", r.where_);
    assert_eq!(r.unexplained, 0, "vehicle-leg paint at junctions with a flush leg differs from the off state without crossing evidence: {:?}", r.diffs);
}

/// WRITTEN TO FAIL (the bars are 0 and are NOT MET): no marking triangle
/// within a flush run or a junction of flush legs alone, and no parked car
/// on a flush run. Where a flush run's strip lies on a vehicle carriageway
/// away from any plan junction, the vehicle street's own lane lines and
/// parked cars lie within the flush band. The places are printed; a failure
/// that is not at such a place is counted apart. The causes, measured place
/// by place from the contract (native/README.md, "Pedestrian streets"), are
/// the street plan's, not the props' and mostly not the contract's: a wide
/// strip's edge reaching a carriageway its centreline does not (Martin
/// Place's 20690 and 20577, The Goods Line's 20633), and a kerbed run
/// continuing as a flush run through a two-segment end with no transition
/// (20607, 20631, 20646); `plan_carriageway_yield` lets a flush and a
/// kerbed run never yield to each other and probes centrelines only, and
/// the builder's `crossing-off-node` rule tests centrelines only, so a
/// contract rebuild would not remove them. The engine change is the
/// owner's decision.
#[test]
fn pedestrian_streets_marking_and_parking_bars_not_met() {
    let r = report();
    println!("NOT MET: marking triangles within a flush run {} (within a junction of flush legs alone {}), {} of them not where a flush run crosses a carriageway away from a junction", r.marks_on_runs, r.marks_at_pure, r.marks_unexplained);
    println!("NOT MET: parked cars on a flush run {}, {} of them not at such a crossing", r.parked_flush, r.parked_unexplained);
    println!("places where a flush run's strip lies on a vehicle carriageway away from any junction (sampled every metre on its centreline and both edges): {}", r.crossings.len());
    for c in &r.crossings {
        println!("  {c}");
    }
    assert_eq!(r.marks_on_runs + r.marks_at_pure, 0, "marking triangles on flush runs: {:?}", &r.marks_at[..r.marks_at.len().min(20)]);
    assert_eq!(r.parked_flush, 0, "parked cars on flush runs: {:?}", r.where_);
}

/// The runs whose band holds `p` (id, class, flush, station, run length) and the nearest junction: what a failure stands on.
fn under(w: &StreetWorld, p: P2) -> String {
    let runs: Vec<String> = w
        .plan
        .entries
        .iter()
        .filter_map(|e| nearest(e, p).filter(|x| x.0 <= e.half).map(|x| format!("{} {}{} at {:.1} of {:.1} m", e.id, e.highway, if e.flush { " flush" } else { "" }, x.1, e.length)))
        .collect();
    let node = w.plan.nodes.iter().map(|n| ((n.position[0] - p[0]).hypot(n.position[1] - p[1]), n)).min_by(|a, b| a.0.total_cmp(&b.0));
    let node = node.map(|(d, n)| format!("junction ({:.1}, {:.1}) {d:.1} m away, {} legs ({} flush)", n.position[0], n.position[1], n.approaches.len(), n.approaches.iter().filter(|a| a.flush).count())).unwrap_or_default();
    format!("{runs:?}; {node}")
}

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dz * dz;
    let t = if l2 > 1e-12 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dz * t)
}
