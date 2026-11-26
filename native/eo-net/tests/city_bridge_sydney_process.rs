//! Sydney's harbour bridge in the collision world and against the drawn
//! street, in a process whose city is Sydney with the landmark opt-in from
//! the environment (`EO_CITY=sydney`, `EO_CITY_LANDMARKS=1`):
//!
//! * a body walked at every face of every pylon tower and base piece is
//!   stopped by it;
//! * a body walked along every way the bridge carries, through both pylon
//!   outlines, is not stopped by any pylon part;
//! * with `--no-harbour-bridge` the same walks at the faces go through:
//!   no pylon is in the collision world;
//! * the deck's two ends against the drawn street (the street as built
//!   without the bridge joined to it), and the piers against its
//!   carriageways, and the drawn carriageways under the deck's closed
//!   fill (none buried in it).
//!
//! The north end is read here against the nearest paved carriageway, 0.25 m
//! from the touch-down point: the street has no paving at the point itself.
//! That reading is this test's, not the bar's. The bar as written (the
//! street's surface at the point) is NOT MET at the north end and is held,
//! failing, by `city_bridge_not_met_sydney_process.rs` beside this file,
//! with the other bars the bridge does not meet.
//!
//! The walks are on a flat test floor at the height they need (a tower
//! starts 59 m over the pylon's ground; the deck is not walkable yet), so
//! they test the walls, not the bridge's floor. A bar that is not met is
//! printed as `NOT MET` and fails the test at its end.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-net --test city_bridge_sydney_process -- --nocapture

use eo_landmarks::arch_bridge::{self, Guard, Line, Plan, inside};
use eo_landmarks::city_set::{self, BridgeStandards};
use eo_net::landmark_features::{self as features, CityFeature};
use eo_player::world::{self, BuildingSet, CollisionWorld, GroundProvider, TileKey};
use eo_player::{Player, StepInput};
use glam::DVec3;
use std::collections::BTreeMap;
use std::sync::Arc;

type P2 = [f64; 2];

struct Flat(f64);

impl GroundProvider for Flat {
    fn ground_y(&self, _x: f64, _z: f64) -> f64 {
        self.0
    }
    fn surface_tile(&self, _key: TileKey) -> Option<world::SurfaceMesh> {
        None
    }
}

/// A collision world with the city's landmark decks over a flat floor at `y`, loaded round `at`.
fn flat_world(y: f64, decks: &eo_player::Decks, at: P2) -> CollisionWorld {
    let mut cw = CollisionWorld::new(Arc::new(Flat(y)), Arc::new(BuildingSet::new(vec![], 0.0).with_decks(decks.clone())), 2);
    cw.load_blocking(DVec3::new(at[0], y, at[1]), 200.0);
    cw
}

/// Walk from `from` toward `to` for at most `steps` fixed steps, heading for `to` each step; where the body ends.
fn walk(cw: &mut CollisionWorld, y: f64, from: P2, to: P2, steps: usize) -> P2 {
    let heading = |p: P2| (to[0] - p[0]).atan2(to[1] - p[1]);
    let mut p = Player::new(DVec3::new(from[0], y, from[1]), heading(from));
    for _ in 0..steps {
        let f = p.character.feet();
        if (f.x - to[0]).hypot(f.z - to[1]) < 0.3 {
            break;
        }
        p.yaw = heading([f.x, f.z]);
        p.fixed_step(cw, &StepInput { move_y: 1.0, ..Default::default() });
    }
    let f = p.character.feet();
    [f.x, f.z]
}

/// The faces of a guard: (a point 2.5 m outside the face's middle, a point 2.5 m inside it).
fn faces(g: &Guard) -> Vec<(P2, P2)> {
    let c = eo_landmarks::geometry::ring_centroid(&g.ring);
    (0..g.ring.len())
        .filter_map(|i| {
            let (a, b) = (g.ring[i], g.ring[(i + 1) % g.ring.len()]);
            let (e, mid) = ([b[0] - a[0], b[1] - a[1]], [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
            let l = e[0].hypot(e[1]);
            if l < 1.0 {
                return None; // a face shorter than the body is wide
            }
            let mut n = [e[1] / l, -e[0] / l];
            if n[0] * (mid[0] - c[0]) + n[1] * (mid[1] - c[1]) < 0.0 {
                n = [-n[0], -n[1]];
            }
            Some(([mid[0] + n[0] * 2.5, mid[1] + n[1] * 2.5], [mid[0] - n[0] * 2.5, mid[1] - n[1] * 2.5]))
        })
        .collect()
}

#[test]
fn the_pylons_stop_a_body_the_carried_ways_pass_and_the_deck_meets_the_street() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(eo_data::city::ENV, eo_data::city::SYDNEY);
        std::env::set_var(features::CITY_LANDMARKS_ENV, "1");
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    // the bridge alone among the landmark decks: the quay edge is off here (`--no-quay-edge`);
    // tests/city_quay_sydney_process.rs holds the other decks the same with and without it.
    features::set_city_feature(CityFeature::QuayEdge, false);
    let ca = eo_data::CaStandards::load(&paths).unwrap();
    let elevation = Arc::new(eo_data::ElevationGrid::load(&paths).unwrap());
    let ground = |x: f64, z: f64| elevation.sample(x, z);
    let file = city_set::load(&paths).unwrap();
    let lifted = file.bridge_on(&ground).unwrap().unwrap(); // in the game's y
    let b = &lifted;
    let guards = city_set::guards(&paths, &ground).unwrap();
    let decks = eo_net::game::landmark_decks(&elevation);
    // the pylon walls, and the deck as drawn (one part).
    assert_eq!(decks.parts.iter().filter(|p| !p.name.starts_with("bridge:deck:")).count(), guards.len());
    assert_eq!(decks.parts.len(), guards.len() + 1);
    let mut not_met: Vec<String> = vec![];

    // ---- (a) every face of every tower and base piece stops a body walked at it.
    let (mut tested, mut skipped, mut passed_through) = (0usize, 0usize, vec![]);
    let mut routes: Vec<(f64, P2, P2, String)> = vec![];
    for g in &guards {
        let y = (g.bottom + g.top) / 2.0;
        for (k, (outside, within)) in faces(g).into_iter().enumerate() {
            // a start that is itself inside another wall at this height tests nothing.
            if guards.iter().any(|o| y > o.bottom && y < o.top && inside(outside, &o.ring)) {
                skipped += 1;
                continue;
            }
            routes.push((y, outside, within, format!("{} face {k}", g.name)));
        }
    }
    let mut worlds: BTreeMap<i64, CollisionWorld> = BTreeMap::new();
    for (y, outside, within, name) in &routes {
        let cw = worlds.entry((y * 1000.0) as i64).or_insert_with(|| flat_world(*y, &decks, b.axis.origin));
        cw.load_blocking(DVec3::new(outside[0], *y, outside[1]), 60.0);
        let end = walk(cw, *y, *outside, *within, 600);
        tested += 1;
        if (end[0] - within[0]).hypot(end[1] - within[1]) < 1.0 {
            passed_through.push(name.clone());
        }
    }
    println!("(a) pylon walls: {} parts ({} towers, {} base pieces), {tested} faces walked at, {skipped} skipped (the start is inside another wall), {} not stopped {passed_through:?}", guards.len(), b.pylons.towers.len(), guards.len() - b.pylons.towers.len(), passed_through.len());
    if !passed_through.is_empty() || tested == 0 {
        not_met.push(format!("{} of {tested} pylon faces do not stop a body: {passed_through:?}", passed_through.len()));
    }

    // ---- (b) every carried way passes both pylon outlines.
    let outlines: Vec<Vec<P2>> = b.pylons.bases.iter().map(|x| eo_landmarks::geometry::pairs(&x.mapped_ring)).collect();
    let deck_y = b.deck.top.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut cw = flat_world(deck_y, &decks, b.axis.origin);
    let (mut crossings, mut blocked) = (0usize, vec![]);
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    for way in &b.carried {
        for pl in &way.polylines {
            let line = Line::new(pl);
            if line.pts.len() < 2 {
                continue;
            }
            // the stretches of the way inside each pylon outline, sampled every half metre.
            let n = (line.length() / 0.5).ceil() as usize;
            for ring in &outlines {
                let ins: Vec<f64> = (0..=n).map(|i| line.length() * i as f64 / n as f64).filter(|s| inside(line.point(*s), ring)).collect();
                let (Some(first), Some(last)) = (ins.first(), ins.last()) else { continue };
                if last - first < 2.0 {
                    continue;
                }
                let (from, to) = ((first - 3.0).max(0.0), (last + 3.0).min(line.length()));
                // waypoints every 2 m, so a bend of the way is followed.
                let m = ((to - from) / 2.0).ceil().max(1.0) as usize;
                let mut at = line.point(from);
                cw.load_blocking(DVec3::new(at[0], deck_y, at[1]), 120.0);
                let mut ok = true;
                for i in 1..=m {
                    let next = line.point(from + (to - from) * i as f64 / m as f64);
                    let end = walk(&mut cw, deck_y, at, next, 400);
                    if (end[0] - next[0]).hypot(end[1] - next[1]) > 0.5 {
                        ok = false;
                        blocked.push(format!("{} {} stopped at ({:.1}, {:.1}) on the way to ({:.1}, {:.1})", way.kind, way.id, end[0], end[1], next[0], next[1]));
                        break;
                    }
                    at = next;
                }
                crossings += 1;
                *by_kind.entry(way.kind.clone()).or_default() += usize::from(ok);
            }
        }
    }
    println!("(b) carried ways: {crossings} passages of a pylon outline walked at the deck's level ({deck_y:.2} m), passed by kind {by_kind:?}, {} stopped {blocked:?}", blocked.len());
    if !blocked.is_empty() || crossings == 0 {
        not_met.push(format!("{} of {crossings} passages of a carried way through a pylon outline are stopped: {blocked:?}", blocked.len()));
    }

    // ---- (c) the drawn street, built without the bridge joined to it.
    let city = eo_data::City::load(&paths).unwrap();
    let street = eo_player::street_ground::StreetGround::build(&city, elevation.clone()).unwrap();
    let kerb = ca.metric("curb-height-sf-standard").unwrap();
    let table = BridgeStandards::load(&ca).unwrap();
    let plan = Plan::new(b, table.lane_w).unwrap();
    let tolerance = kerb + 0.03;
    for td in &b.deck.touch_down {
        let drawn = plan.surface_at(td.at).or_else(|| plan.sections.iter().flatten().find(|s| (s.p[0] - td.at[0]).hypot(s.p[1] - td.at[1]) < 0.01).map(|s| s.top));
        let paved = street.world.paved_at(td.at[0], td.at[1]);
        let surface = street.world.surface_at(td.at[0], td.at[1], None);
        println!("(c) touch-down at the deck's {} ({:.1}, {:.1}): the file's deck top {:.3} m, the drawn deck {:?}, the street's surface {surface:.3} m ({}), the grid {:?}; tolerance {tolerance:.3} m", td.end, td.at[0], td.at[1], td.deck_top, drawn, if paved.is_some() { "paved" } else { "no paving here: the ground carpet" }, ground(td.at[0], td.at[1]));
        // The street the deck meets: the paving at the touch-down itself, or, where the drawn
        // street has a hole at that very point, the nearest paved carriageway within one lane of it.
        let mut street_y = paved.map(|y| (y, 0.0));
        if street_y.is_none() {
            let steps = (table.lane_w / 0.25).ceil() as i64;
            let mut best: Option<(f64, f64)> = None;
            for i in -steps..=steps {
                for j in -steps..=steps {
                    let (dx, dz) = (i as f64 * 0.25, j as f64 * 0.25);
                    let d = dx.hypot(dz);
                    let q = [td.at[0] + dx, td.at[1] + dz];
                    if d <= table.lane_w && street.world.paved_layer_at(q[0], q[1]).is_some_and(|l| format!("{l:?}") == "Carriageway") && best.is_none_or(|b| d < b.1) {
                        best = street.world.paved_at(q[0], q[1]).map(|y| (y, d));
                    }
                }
            }
            println!("    no paving at the touch-down point itself (surface_at gives the ground carpet, {surface:.3} m); the nearest paved carriageway within one lane ({} m): {best:?} as (height, metres away)", table.lane_w);
            street_y = best;
        }
        match (drawn, street_y) {
            (Some(y), Some((sy, away))) if (y - sy).abs() <= tolerance => println!("    the deck's {} is {:+.3} m from the street {away:.2} m away", td.end, y - sy),
            (Some(y), Some((sy, _))) => not_met.push(format!("the deck's {} is {:.3} m off the drawn street's surface ({y:.3} against {sy:.3} m; tolerance {tolerance:.3})", td.end, y - sy)),
            (Some(_), None) => not_met.push(format!("no carriageway is drawn within a lane of the deck's {}", td.end)),
            (None, _) => not_met.push(format!("no deck is drawn at the {} touch-down", td.end)),
        }
    }
    let parts = arch_bridge::Parts::build(b, &plan, &ground, &table, true);
    let mut on_road = vec![];
    for w in &parts.pier_walls {
        let c = eo_landmarks::geometry::ring_centroid(&w.ring);
        if w.ring.iter().chain([&c]).any(|p| street.world.paved_layer_at(p[0], p[1]).is_some_and(|l| format!("{l:?}") == "Carriageway")) {
            on_road.push(format!("{:.0}", w.s));
        }
    }
    println!("    piers: {} walls, {} with a corner or the middle on a drawn carriageway (stations {on_road:?})", parts.pier_walls.len(), on_road.len());
    if !on_road.is_empty() {
        not_met.push(format!("{} piers stand on a drawn carriageway, at stations {on_road:?}", on_road.len()));
    }

    // no drawn carriageway is buried in the closed fill: under a closed span (no soffit, sides down
    // to the ground) the deck's top is within the tolerance of every carriageway sample under it.
    let grid = 0.5; // metres between the samples of a span, along and across
    let (mut closed_spans, mut fill_samples, mut buried, mut deepest) = (0usize, 0usize, 0usize, 0.0f64);
    for ((a, c, _), _) in plan.spans().zip(&parts.closed).filter(|(_, closed)| **closed) {
        closed_spans += 1;
        let nu = ((a.right[0] - a.left[0]).hypot(a.right[1] - a.left[1]).max((c.right[0] - c.left[0]).hypot(c.right[1] - c.left[1])) / grid).ceil().max(1.0) as usize;
        let nv = ((c.s - a.s) / grid).ceil().max(1.0) as usize;
        for j in 0..=nv {
            let v = j as f64 / nv as f64;
            let (l, r) = ([a.left[0] + (c.left[0] - a.left[0]) * v, a.left[1] + (c.left[1] - a.left[1]) * v], [a.right[0] + (c.right[0] - a.right[0]) * v, a.right[1] + (c.right[1] - a.right[1]) * v]);
            let top = a.top + (c.top - a.top) * v;
            for i in 0..=nu {
                let u = i as f64 / nu as f64;
                let p = [l[0] + (r[0] - l[0]) * u, l[1] + (r[1] - l[1]) * u];
                if street.world.paved_layer_at(p[0], p[1]).is_some_and(|l| format!("{l:?}") == "Carriageway") {
                    let y = street.world.paved_at(p[0], p[1]).unwrap();
                    fill_samples += 1;
                    buried += usize::from(top - y > tolerance);
                    deepest = deepest.max(top - y);
                }
            }
        }
    }
    println!("    closed fill: {closed_spans} closed spans sampled {grid} m apart, {fill_samples} samples on a drawn carriageway, {buried} with the deck's top over {tolerance:.3} m above it (the most {deepest:.3} m)");
    if buried > 0 || closed_spans == 0 {
        not_met.push(format!("{buried} of {fill_samples} drawn carriageway samples under the closed fill are buried by over {tolerance:.3} m (the most {deepest:.3} m)"));
    }

    // ---- (d) the control: without the bridge nothing stops the same walks at the faces.
    features::set_city_feature(CityFeature::HarbourBridge, false);
    let none = eo_net::game::landmark_decks(&elevation);
    assert!(none.parts.is_empty() && none.cuts.is_empty() && none.lifts.is_empty(), "--no-harbour-bridge: a pylon in the collision world");
    let mut worlds: BTreeMap<i64, CollisionWorld> = BTreeMap::new();
    let mut stopped = vec![];
    for (y, outside, within, name) in &routes {
        let cw = worlds.entry((y * 1000.0) as i64).or_insert_with(|| flat_world(*y, &none, b.axis.origin));
        cw.load_blocking(DVec3::new(outside[0], *y, outside[1]), 60.0);
        let end = walk(cw, *y, *outside, *within, 600);
        if (end[0] - within[0]).hypot(end[1] - within[1]) >= 1.0 {
            stopped.push(name.clone());
        }
    }
    println!("(d) --no-harbour-bridge: 0 parts; of the same {} walks {} are stopped {stopped:?}", routes.len(), stopped.len());
    assert!(stopped.is_empty(), "with the bridge off something still stops a body: {stopped:?}");
    features::set_city_feature(CityFeature::HarbourBridge, true);

    println!("\n{} bars not met", not_met.len());
    for n in &not_met {
        println!("NOT MET: {n}");
    }
    assert!(not_met.is_empty(), "{} bars not met:\n{}", not_met.len(), not_met.join("\n"));
}
