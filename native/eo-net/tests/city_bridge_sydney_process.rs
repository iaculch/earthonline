//! Sydney's harbour bridge in the collision world and against the drawn
//! street, in a process whose city is Sydney with the landmark opt-in from
//! the environment (`EO_CITY=sydney`, `EO_CITY_LANDMARKS=1`):
//!
//! * a body walked at every face of every pylon tower and base is stopped
//!   by it;
//! * THE LANDMARKS FILE HOLDS THE DECK (`bridge.held`; final review of
//!   stage 6): nothing of it is in the collision world, the pylon bases
//!   are their whole mapped rings, and a body let go over the deck's line
//!   at the deck's level falls through to the floor under it: no
//!   invisible deck is stood on. (Before the hold, a body walked along
//!   every carried way through both pylon outlines at the deck's level;
//!   with no deck the bases are solid there, and nothing is walked.);
//! * with `--no-harbour-bridge` the same walks at the faces go through:
//!   no pylon is in the collision world;
//! * the held deck's whole form (`Parts::build`, as the file describes it;
//!   none of it built): its two ends against the drawn street (the street
//!   as built without the bridge joined to it), and the piers against its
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
//! starts 59 m over the pylon's ground; the deck is held), so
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
fn the_pylons_stop_a_body_the_held_deck_holds_up_nothing_and_its_form_meets_the_street() {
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
    // the pylon walls alone: the file holds the deck, so no deck part.
    assert!(b.deck_held(), "the file no longer holds the deck: this test is to be read again");
    assert!(decks.parts.iter().all(|p| !p.name.starts_with("bridge:deck:")), "the held deck is in the collision world");
    assert_eq!(decks.parts.len(), guards.len());
    assert_eq!(guards.len(), b.pylons.towers.len() + b.pylons.bases.len(), "the pylon walls are not the towers and one whole piece a base");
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

    // ---- (b) the held deck is stood on by nothing: a body let go over the deck's line, at the
    // deck's level, falls to a floor 20 m under it, at every 50 m of the line outside the pylons.
    let outlines: Vec<Vec<P2>> = b.pylons.bases.iter().map(|x| eo_landmarks::geometry::pairs(&x.mapped_ring)).collect();
    let line = Line::new(&b.deck.centreline);
    let (mut dropped, mut held_up) = (0usize, vec![]);
    let mut s_at = 0.0;
    while s_at <= line.length() {
        let p = line.point(s_at);
        s_at += 50.0;
        if outlines.iter().any(|r| inside(p, r)) {
            continue;
        }
        let top = arch_bridge::deck_top(b, line.station_of(p));
        let floor = top - 20.0;
        let mut cw = flat_world(floor, &decks, p);
        let mut body = Player::new(DVec3::new(p[0], top + 0.1, p[1]), 0.0);
        for _ in 0..240 {
            body.fixed_step(&mut cw, &StepInput::default());
        }
        dropped += 1;
        let y = body.character.feet().y;
        if y > floor + 1.0 {
            held_up.push(format!("({:.1}, {:.1}): feet at {y:.2} m over a floor at {floor:.2} m", p[0], p[1]));
        }
    }
    println!("(b) the held deck: no deck part in the collision world; {dropped} bodies let go at the deck's level over its line, {} held up by something {held_up:?}", held_up.len());
    if !held_up.is_empty() || dropped == 0 {
        not_met.push(format!("{} of {dropped} bodies let go over the held deck are held up: {held_up:?}", held_up.len()));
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
    println!("    piers of the held form: {} walls, {} with a corner or the middle on a drawn carriageway (stations {on_road:?})", parts.pier_walls.len(), on_road.len());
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
