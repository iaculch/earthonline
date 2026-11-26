//! The Opera House's record keeps its prism in the collision world under
//! `--city-landmarks` (the podium and shells of `eo_landmarks::shells` are
//! drawn, not collided): a walker steered at the building from the
//! forecourt is stopped at the record's outline with the opt-in off and on,
//! and the collision world's buildings are the same in both.
//!
//! The forecourt point is this test's: 15 m south (+z) of the outline's
//! southernmost vertex, checked to be outside every building record. The
//! walker heads for the outline's area centroid.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-app --test city_opera_house_walk_sydney_process -- --nocapture

use eo_data::city;
use eo_landmarks::features;
use eo_landmarks::geometry::pairs;
use eo_net::game::GameWorld;
use eo_player::world::CollisionWorld;
use eo_player::{Player, StepInput};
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

/// Walk from `from` toward `to` for at most `steps` fixed steps, heading for `to` each step; where the body ends.
fn walk(world: &GameWorld, from: P2, to: P2, steps: usize) -> P2 {
    let mut cw: CollisionWorld = world.collision_world(2);
    let y = world.ground.ground_y(from[0], from[1]);
    cw.load_blocking(DVec3::new(from[0], y, from[1]), 300.0);
    let heading = |p: P2| (to[0] - p[0]).atan2(to[1] - p[1]);
    let mut p = Player::new(DVec3::new(from[0], y, from[1]), heading(from));
    for _ in 0..steps {
        let f = p.character.feet();
        p.yaw = heading([f.x, f.z]);
        p.fixed_step(&mut cw, &StepInput { move_y: 1.0, ..Default::default() });
    }
    let f = p.character.feet();
    [f.x, f.z]
}

#[test]
fn a_walker_at_the_opera_house_is_stopped_by_its_record_with_the_opt_in_off_and_on() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(city::ENV, city::SYDNEY);
        std::env::remove_var(features::CITY_LANDMARKS_ENV);
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    assert_eq!(paths.city.as_str(), city::SYDNEY);
    let file = eo_landmarks::city_set::load(&paths).unwrap();
    let opera = file.opera_house.expect("the landmarks file has an Opera House");
    let outline = pairs(&opera.outline);
    let south = outline.iter().copied().fold([0.0, f64::NEG_INFINITY], |a, p| if p[1] > a[1] { p } else { a });
    let forecourt = [south[0], south[1] + 15.0];
    let centre = eo_landmarks::shells::area_centroid(&outline);

    let mut found = vec![];
    for (state, on) in [("opt-in off", false), ("opt-in on", true)] {
        if on {
            // SAFETY: as above.
            unsafe { std::env::set_var(features::CITY_LANDMARKS_ENV, "1") };
        }
        assert_eq!(features::city_feature(features::CityFeature::OperaHouse), on);
        assert_eq!(eo_landmarks::city_set::claimed_records().contains(&opera.record), on, "{state}: the claim");
        let world = GameWorld::load(&paths, true).unwrap();
        let record = world.city.buildings.iter().find(|b| b.id.trim_start_matches("sf-building-") == opera.record).expect("the record is a building of the city");
        let ring: Vec<P2> = record.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        let inside_any = world.city.buildings.iter().filter(|b| inside(forecourt, &b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect::<Vec<_>>())).count();
        assert_eq!(inside_any, 0, "{state}: the forecourt point is inside a building");
        // the buildings of the collision world: the same records and heights in both states.
        let prisms: Vec<(String, u32, u32)> = world.city.buildings.iter().map(|b| (b.id.clone(), b.ring.len() as u32, b.height.to_bits())).collect();
        let end = walk(&world, forecourt, centre, 600);
        let gap = dist_to_ring(end, &ring);
        println!("{state}: from the forecourt ({:.1}, {:.1}) toward ({:.1}, {:.1}): stopped at ({:.2}, {:.2}), {gap:.2} m from the record's outline, inside it: {}; {} building prisms, the record's {} m tall", forecourt[0], forecourt[1], centre[0], centre[1], end[0], end[1], inside(end, &ring), prisms.len(), record.height);
        assert!(!inside(end, &ring), "{state}: the walker went into the Opera House's record");
        assert!(gap < 1.0, "{state}: the walker stopped {gap} m short of the record's outline (something else stopped it)");
        found.push((end, prisms));
    }
    assert_eq!(found[0].1, found[1].1, "the collision world's buildings differ with the opt-in");
    let d = (found[0].0[0] - found[1].0[0]).hypot(found[0].0[1] - found[1].0[1]);
    println!("the two stops are {d:.3} m apart");
}
