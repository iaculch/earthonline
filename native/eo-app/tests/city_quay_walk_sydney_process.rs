//! A walk along Sydney's quay edge in the collision world of a Sydney
//! process with the landmark opt-in (`EO_CITY=sydney`, `EO_CITY_LANDMARKS=1`;
//! the quay edge's pier decks in, its wall held out, `eo_landmarks::quay`
//! `WALL_HELD`), and the same walk with `--no-quay-edge` as the control.
//!
//! The waypoints are this test's, computed from the city file and the
//! landmarks file, nothing typed but the steps of the reading:
//!
//! * the promenade strip north of the Circular Quay station's outline
//!   (record 51065527): at every grid cell of x along the outline (less a
//!   cell at either end, where the shore turns south past it), the
//!   point of the strip between the outline and the first selected (held) piece of
//!   the quay edge north of it (1 m steps, 2 m off either side) nearest
//!   the strip's middle whose straight leg from the last waypoint keeps
//!   over 0.6 m (the body) from every building ring;
//! * the vertices of the pedestrian way 5026309 (Cahill Walk);
//! * the Opera House forecourt: 15 m south (+z) of the outline of the
//!   landmarks file's Opera House record at its southernmost vertex (the
//!   point `city_opera_house_walk_sydney_process.rs` walks from).
//!
//! Measured over every fixed step of a `WalkPilot` walking them: the feet
//! never more than 0.03 m under the walkable surface below them (the
//! collision world's `surface_below`), never inside a building ring, never
//! over a water cell (grid ground below `eo_water::shoreline::SEA_LEVEL_Y`)
//! unless on a pier deck, grounded over 90 % of the steps, and the worst
//! height step between two steps printed against the kerb bar (the table's
//! 'curb-height-sf-standard' + 0.03 m). Then a walker steered from the
//! promenade straight at the nearest selected piece and 10 m past it: stopped
//! if its feet end landward of the piece's line above sea level. While the
//! wall is held nothing is there to stop it, and the bar is NOT MET.
//! Last, what a wall on the selected pieces would meet on the drawn ground
//! (the reason it is held): its crest over the ground 1 m landward, and
//! the pieces whose ground 1 m landward is under sea level.
//!
//! A bar that is not met is printed `NOT MET` and fails the test at its end.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-app --test city_quay_walk_sydney_process -- --nocapture

use eo_data::city;
use eo_landmarks::features::{self, CityFeature};
use eo_landmarks::geometry::pairs;
use eo_landmarks::quay;
use eo_net::game::GameWorld;
use eo_player::routes::WalkPilot;
use eo_player::world::CollisionWorld;
use eo_player::{Player, StepInput};
use eo_water::shoreline::SEA_LEVEL_Y;
use glam::DVec3;

type P2 = [f64; 2];

fn inside(p: P2, ring: &[P2]) -> bool {
    eo_landmarks::arch_bridge::inside(p, ring)
}

fn dist_to_ring(p: P2, ring: &[P2]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let k = (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
        best = best.min((p[0] - a[0] - e[0] * k).hypot(p[1] - a[1] - e[1] * k));
    }
    best
}

/// Where the segment a-b crosses the vertical line x = `x`, its z.
fn z_at(a: P2, b: P2, x: f64) -> Option<f64> {
    if (a[0] - x) * (b[0] - x) > 0.0 || a[0] == b[0] {
        return None;
    }
    Some(a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]))
}

#[derive(Debug, Default)]
struct Walk {
    steps: usize,
    reached: bool,
    under: usize,
    deepest_under: f64,
    in_building: usize,
    over_water: usize,
    grounded: usize,
    worst_step: f64,
    end: [f64; 3],
}

#[allow(clippy::too_many_arguments)]
fn walk(world: &GameWorld, waypoints: &[P2], rings: &[Vec<P2>], piers: &[quay::PierDeck], max_steps: usize) -> Walk {
    let mut cw: CollisionWorld = world.collision_world(2);
    let from = waypoints[0];
    let y = world.ground.ground_y(from[0], from[1]);
    cw.load_blocking(DVec3::new(from[0], y, from[1]), 300.0);
    let start = DVec3::new(from[0], cw.surface_below(from[0], from[1], y + 1.0), from[1]);
    let mut player = Player::new(start, 0.0);
    let mut pilot = WalkPilot::new(waypoints.to_vec(), false);
    let mut w = Walk::default();
    let mut prev = start.y;
    for _ in 0..max_steps {
        let i = pilot.input(&mut player, &cw);
        if pilot.done() {
            w.reached = true;
            break;
        }
        player.fixed_step(&mut cw, &i);
        let f = player.character.feet();
        cw.pump(f);
        w.steps += 1;
        let surface = cw.surface_below(f.x, f.z, f.y + 0.5);
        if surface - f.y > 0.03 {
            w.under += 1;
            w.deepest_under = w.deepest_under.max(surface - f.y);
        }
        let p = [f.x, f.z];
        if rings.iter().any(|r| inside(p, r)) {
            w.in_building += 1;
        }
        let on_pier = piers.iter().any(|d| inside(p, &d.ring) && (f.y - d.deck).abs() < 0.05);
        if world.elevation.sample(f.x, f.z).is_some_and(|g| g < SEA_LEVEL_Y) && !on_pier {
            w.over_water += 1;
        }
        w.grounded += usize::from(player.character.grounded);
        w.worst_step = w.worst_step.max((f.y - prev).abs());
        prev = f.y;
        w.end = [f.x, f.y, f.z];
    }
    w
}

/// Steer from `from` at `to` for `steps` fixed steps; where the feet end.
fn steer(world: &GameWorld, from: P2, to: P2, steps: usize) -> DVec3 {
    let mut cw: CollisionWorld = world.collision_world(2);
    let y = world.ground.ground_y(from[0], from[1]);
    cw.load_blocking(DVec3::new(from[0], y, from[1]), 200.0);
    let mut p = Player::new(DVec3::new(from[0], cw.surface_below(from[0], from[1], y + 1.0), from[1]), 0.0);
    for _ in 0..steps {
        let f = p.character.feet();
        p.yaw = (to[0] - f.x).atan2(to[1] - f.z);
        p.fixed_step(&mut cw, &StepInput { move_y: 1.0, ..Default::default() });
        cw.pump(p.character.feet());
    }
    p.character.feet()
}

#[test]
fn a_walk_along_the_quay_edge_stays_on_its_surfaces() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(city::ENV, city::SYDNEY);
        std::env::set_var(features::CITY_LANDMARKS_ENV, "1");
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    assert_eq!(paths.city.as_str(), city::SYDNEY);
    let ca = eo_data::CaStandards::load(&paths).unwrap();
    let kerb_bar = ca.metric("curb-height-sf-standard").unwrap() + 0.03;
    let elevation = eo_data::ElevationGrid::load(&paths).unwrap();
    let ground = |x: f64, z: f64| elevation.sample(x, z);
    let file = eo_landmarks::city_set::load(&paths).unwrap();
    let q = file.quay_on(&ground).unwrap().expect("the landmarks file has a quay");
    let (walls, piers, _) = quay::plan(&q, &ground, elevation.meta.cell_size);
    let opera = file.opera_house.clone().expect("the landmarks file has an Opera House");
    let mut not_met: Vec<String> = vec![];

    // ---- the waypoints, from the city file.
    let city = eo_data::City::load(&paths).unwrap();
    let station = city.buildings.iter().find(|b| b.id.trim_start_matches("sf-building-").trim_start_matches('r').trim_start_matches('w') == "51065527").expect("the station record 51065527");
    let ring: Vec<P2> = station.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
    let (x0, x1) = ring.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[0]), hi.max(p[0])));
    let rings: Vec<Vec<P2>> = city
        .buildings
        .iter()
        .map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect::<Vec<P2>>())
        .filter(|r: &Vec<P2>| r.iter().any(|p| p[0] > x0 - 400.0 && p[0] < x1 + 800.0 && p[1] > -1200.0 && p[1] < -300.0))
        .collect();
    // a straight leg is clear when every point of it 0.5 m apart is outside every building ring by over the body's 0.6 m.
    let clear = |a: P2, b: P2| {
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / 0.5).ceil().max(1.0) as usize;
        (0..=n).all(|k| {
            let t = k as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            rings.iter().all(|r| !inside(p, r) && dist_to_ring(p, r) > 0.6)
        })
    };
    // the promenade strip: at every grid cell of x from the outline's west end to its east end, the point of
    // the strip (1 m steps from 2 m off the wall to 2 m off the outline) nearest its middle whose leg from the
    // last waypoint is clear; a cell with none is skipped.
    let cell = elevation.meta.cell_size;
    let mut waypoints: Vec<P2> = vec![];
    let (mut strips, mut skipped) = (0usize, 0usize);
    let mut x = x0 + cell;
    while x <= x1 - cell {
        let north = (0..ring.len()).filter_map(|i| z_at(ring[i], ring[(i + 1) % ring.len()], x)).fold(f64::INFINITY, f64::min);
        let shore = walls.iter().filter_map(|w| z_at(w.a, w.b, x)).filter(|z| *z < north).fold(f64::NEG_INFINITY, f64::max);
        x += cell;
        if !(north.is_finite() && shore.is_finite()) {
            skipped += 1;
            continue;
        }
        strips += 1;
        let mid = (north + shore) / 2.0;
        let mut cands: Vec<f64> = (0..).map(|k| shore + 2.0 + k as f64).take_while(|z| *z <= north - 2.0).collect();
        cands.sort_by(|a, b| (a - mid).abs().total_cmp(&(b - mid).abs()));
        let pick = cands.into_iter().map(|z| [x - cell, z]).find(|p| rings.iter().all(|r| !inside(*p, r) && dist_to_ring(*p, r) > 0.6) && waypoints.last().is_none_or(|l| clear(*l, *p)));
        match pick {
            Some(p) => waypoints.push(p),
            None => skipped += 1,
        }
    }
    let promenade = waypoints.len();
    println!("promenade: {} waypoints over {strips} cells of the strip north of the station outline ({skipped} cells skipped: no strip, or no clear point)", waypoints.len());
    assert!(waypoints.len() >= 2, "no promenade strip north of the station");
    let cahill = city.roads.iter().find(|r| r.id.trim_start_matches('w').ends_with("5026309")).map(|r| r.points.iter().map(|p| [p[0] as f64, p[1] as f64]).collect::<Vec<P2>>());
    let cahill = cahill.expect("the pedestrian way 5026309");
    waypoints.extend(&cahill);
    let outline = pairs(&opera.outline);
    let south = outline.iter().copied().fold([0.0, f64::NEG_INFINITY], |a, p| if p[1] > a[1] { p } else { a });
    waypoints.push([south[0], south[1] + 15.0]);
    println!("waypoints: {} (the promenade's, {} of Cahill Walk, the forecourt at ({:.1}, {:.1}))", waypoints.len(), cahill.len(), south[0], south[1] + 15.0);


    // ---- the walk, with the quay edge and without it.
    let mut results = vec![];
    for (state, on) in [("--city-landmarks", true), ("--city-landmarks --no-quay-edge", false)] {
        features::set_city_feature(CityFeature::QuayEdge, on);
        let world = GameWorld::load(&paths, true).unwrap();
        let w = walk(&world, &waypoints, &rings, if on { &piers } else { &[] }, 60 * 60 * 6);
        println!(
            "{state}: {} steps, the last waypoint reached: {}; feet over 0.03 m under the surface on {} steps (the most {:.3} m); inside a building ring on {}; over a water cell off a pier on {}; grounded on {} ({:.1} %); the worst height step {:.3} m against the kerb bar {kerb_bar:.3} m; ended at ({:.1}, {:.2}, {:.1})",
            w.steps,
            w.reached,
            w.under,
            w.deepest_under,
            w.in_building,
            w.over_water,
            w.grounded,
            100.0 * w.grounded as f64 / w.steps.max(1) as f64,
            w.worst_step,
            w.end[0],
            w.end[1],
            w.end[2]
        );
        results.push((state, w));
    }
    features::set_city_feature(CityFeature::QuayEdge, true);
    for (state, w) in &results {
        if !w.reached {
            not_met.push(format!("{state}: the walk did not reach its last waypoint in {} steps (ended at ({:.1}, {:.1}))", w.steps, w.end[0], w.end[2]));
        }
        if w.under > 0 {
            not_met.push(format!("{state}: feet over 0.03 m under the surface on {} of {} steps (the most {:.3} m)", w.under, w.steps, w.deepest_under));
        }
        if w.in_building > 0 {
            not_met.push(format!("{state}: inside a building ring on {} steps", w.in_building));
        }
        if w.over_water > 0 {
            not_met.push(format!("{state}: over a water cell off a pier on {} steps", w.over_water));
        }
        if (w.grounded as f64) < 0.9 * w.steps as f64 {
            not_met.push(format!("{state}: grounded on {} of {} steps", w.grounded, w.steps));
        }
        if w.worst_step > kerb_bar {
            not_met.push(format!("{state}: the worst height step {:.3} m is over the kerb bar {kerb_bar:.3} m", w.worst_step));
        }
    }

    // ---- a walker steered at the quay edge.
    let world = GameWorld::load(&paths, true).unwrap();
    let from = waypoints[promenade / 2];
    let (_, w) = walls
        .iter()
        .map(|w| {
            let m = [(w.a[0] + w.b[0]) / 2.0, (w.a[1] + w.b[1]) / 2.0];
            ((m[0] - from[0]).hypot(m[1] - from[1]), w)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    let mid = [(w.a[0] + w.b[0]) / 2.0, (w.a[1] + w.b[1]) / 2.0];
    let crest = (w.crest[0] + w.crest[1]) / 2.0;
    let target = [mid[0] + w.seaward[0] * 10.0, mid[1] + w.seaward[1] * 10.0];
    let start = [mid[0] - w.seaward[0] * 6.0, mid[1] - w.seaward[1] * 6.0];
    let end = steer(&world, start, target, 600);
    let past = (end.x - mid[0]) * w.seaward[0] + (end.z - mid[1]) * w.seaward[1];
    println!("edge: from ({:.1}, {:.1}) at the wall piece ({:.1}, {:.1}) (crest {crest:.2} m) and 10 m past it: the feet end at ({:.1}, {:.2}, {:.1}), {past:+.2} m seaward of the wall's line", start[0], start[1], mid[0], mid[1], end.x, end.y, end.z);
    if past > 0.0 || end.y < SEA_LEVEL_Y {
        not_met.push(format!("a walker steered at the quay edge is not stopped (the wall is held out): its feet end {past:+.2} m seaward of the selected piece's line at {:.2} m (its crest would be {crest:.2} m)", end.y));
    }
    // a wall's top on the selected pieces against the drawn ground 1 m landward of each piece's middle (the crest is the
    // land cell's ground): why the wall is held.
    let ridges: Vec<f64> = walls
        .iter()
        .map(|w| {
            let m = [(w.a[0] + w.b[0]) / 2.0 - w.seaward[0], (w.a[1] + w.b[1]) / 2.0 - w.seaward[1]];
            (w.crest[0] + w.crest[1]) / 2.0 - world.ground.ground_y(m[0], m[1])
        })
        .collect();
    let over = |h: f64| ridges.iter().filter(|r| **r > h).count();
    let wet_behind = walls
        .iter()
        .filter(|w| world.ground.ground_y((w.a[0] + w.b[0]) / 2.0 - w.seaward[0], (w.a[1] + w.b[1]) / 2.0 - w.seaward[1]) < SEA_LEVEL_Y)
        .count();
    println!("held: the drawn ground 1 m landward of the selected piece is under sea level on {wet_behind} of {} pieces", walls.len());
    println!(
        "ridge (held, not built): a wall's top over the drawn ground 1 m landward, over {} selected pieces: the most {:.3} m, the least {:.3} m; over the kerb bar {kerb_bar:.3} m on {}, over the body's step ({} m) on {}",
        ridges.len(),
        ridges.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ridges.iter().copied().fold(f64::INFINITY, f64::min),
        over(kerb_bar),
        eo_player::tuning::capsule::MAX_STEP_HEIGHT_M,
        over(eo_player::tuning::capsule::MAX_STEP_HEIGHT_M)
    );

    println!("\n{} bars not met", not_met.len());
    for n in &not_met {
        println!("NOT MET: {n}");
    }
    assert!(not_met.is_empty(), "{} bars not met:\n{}", not_met.len(), not_met.join("\n"));
}
