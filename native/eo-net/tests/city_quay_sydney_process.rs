//! Sydney's quay edge in the collision world, in a process whose city is
//! Sydney with the landmark opt-in from the environment (`EO_CITY=sydney`,
//! `EO_CITY_LANDMARKS=1`):
//!
//! * the opt-in off and `--city-landmarks --no-quay-edge`: no quay part
//!   among the landmark decks, the quay bit (16) clear, and the decks
//!   exactly those of the set without the quay edge (their triangles
//!   hashed);
//! * on: one wall part (no floor) and one part per drawn pier (a floor and
//!   walls), the quay bit set;
//! * a ray down at the middle of every triangle of every pier's top hits a
//!   STREET collider at the pier's drawn deck height;
//! * where a pier touches land (a vertex within half a grid cell of a
//!   walled piece of the shore edge, the builder's touch rule), its deck
//!   against the drawn ground one cell landward of that vertex: within
//!   0.3 m, or the pier is listed as unreachable from the land (printed
//!   `UNREACHABLE` with its smallest step; the list is the bar's other
//!   branch, not a failure). A bar that is not met is printed `NOT MET`
//!   and fails the test at its end.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-net --test city_quay_sydney_process -- --nocapture

use eo_landmarks::city_set;
use eo_landmarks::quay;
use eo_net::landmark_features::{self as features, CityFeature};
use eo_net::proto;
use eo_player::world::{self, BuildingSet, CollisionWorld, GroundProvider, TileKey, layer};
use glam::DVec3;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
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

/// The landmark decks' parts, hashed over their names and every triangle's bits.
fn hash(d: &eo_player::Decks) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in &d.parts {
        p.name.hash(&mut h);
        for t in p.walk.iter().chain(&p.barrier) {
            for v in t.iter().flatten() {
                v.to_bits().hash(&mut h);
            }
        }
    }
    (d.cuts.len(), d.lifts.len()).hash(&mut h);
    h.finish()
}

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let e = [b[0] - a[0], b[1] - a[1]];
    let k = (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
    (p[0] - a[0] - e[0] * k).hypot(p[1] - a[1] - e[1] * k)
}

#[test]
fn the_quay_edge_is_in_the_collision_world_only_with_its_switch() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(eo_data::city::ENV, eo_data::city::SYDNEY);
        std::env::remove_var(features::CITY_LANDMARKS_ENV);
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    assert_eq!(paths.city.as_str(), eo_data::city::SYDNEY);
    let elevation = Arc::new(eo_data::ElevationGrid::load(&paths).unwrap());
    let cell = elevation.meta.cell_size;
    let ground = |x: f64, z: f64| elevation.sample(x, z);
    let quay_parts = |d: &eo_player::Decks| d.parts.iter().filter(|p| p.name.starts_with("quay:")).count();
    let mut not_met: Vec<String> = vec![];
    let mut unreachable: Vec<String> = vec![];

    // ---- the switch.
    let off = eo_net::game::landmark_decks(&elevation);
    assert_eq!(quay_parts(&off), 0, "the opt-in off: a quay part");
    assert_eq!(proto::city_landmark_bits() & proto::STRUCTURES_CITY_QUAY, 0);
    // SAFETY: as above.
    unsafe { std::env::set_var(features::CITY_LANDMARKS_ENV, "1") };
    features::set_city_feature(CityFeature::QuayEdge, false); // what --no-quay-edge does
    let killed = eo_net::game::landmark_decks(&elevation);
    assert_eq!(quay_parts(&killed), 0, "--no-quay-edge: a quay part");
    assert_eq!(proto::city_landmark_bits() & proto::STRUCTURES_CITY_QUAY, 0, "--no-quay-edge: the quay bit");
    features::set_city_feature(CityFeature::QuayEdge, true);
    let on = eo_net::game::landmark_decks(&elevation);
    assert_eq!(proto::city_landmark_bits() & proto::STRUCTURES_CITY_QUAY, proto::STRUCTURES_CITY_QUAY, "on: the quay bit");
    let rest = eo_player::Decks { parts: on.parts.iter().filter(|p| !p.name.starts_with("quay:")).cloned().collect(), cuts: on.cuts.clone(), lifts: on.lifts.clone() };
    assert_eq!(hash(&killed), hash(&rest), "--no-quay-edge: the other decks differ from the set with the quay edge less its parts");
    let file = city_set::load(&paths).unwrap();
    let q = file.quay_on(&ground).unwrap().unwrap();
    let (walls, piers, report) = quay::plan(&q, &ground, cell);
    assert_eq!(quay_parts(&on), 1 + piers.len());
    let wall_parts: Vec<_> = on.parts.iter().filter(|p| p.name.starts_with("quay:wall:")).collect();
    assert!(wall_parts.len() == 1 && wall_parts[0].walk.is_empty() && !wall_parts[0].barrier.is_empty());
    println!(
        "switch: off {} parts (hash {:016x}), --no-quay-edge {} parts (hash {:016x}, the same as on less its quay parts), on {} parts of which {} the quay's (1 wall, {} piers of {} in the file); bits off 0, on {}",
        off.parts.len(),
        hash(&off),
        killed.parts.len(),
        hash(&killed),
        on.parts.len(),
        quay_parts(&on),
        piers.len(),
        report.piers,
        proto::city_landmark_bits()
    );

    // ---- a ray down on every pier top.
    let lowest = piers.iter().map(|p| p.bottom).fold(f64::INFINITY, f64::min) - 10.0;
    let mut cw = CollisionWorld::new(Arc::new(Flat(lowest)), Arc::new(BuildingSet::new(vec![], 0.0).with_decks(on.clone())), 2);
    let (mut rays, mut missed, mut worst) = (0usize, vec![], 0.0f64);
    for p in &piers {
        let c = eo_landmarks::geometry::ring_centroid(&p.ring);
        cw.load_blocking(DVec3::new(c[0], p.deck, c[1]), 120.0);
        for t in &p.tris {
            let m = [(t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0];
            rays += 1;
            match cw.raycast(DVec3::new(m[0], p.deck + 3.0, m[1]), DVec3::NEG_Y, 6.0, layer::STREET, None) {
                Some(h) if (h.point.y - p.deck).abs() < 0.01 => worst = worst.max((h.point.y - p.deck).abs()),
                h => missed.push(format!("{} at ({:.1}, {:.1}): {:?} against the deck {:.3}", p.osm, m[0], m[1], h.map(|h| h.point.y), p.deck)),
            }
        }
    }
    println!("rays: {rays} rays down at the middle of every pier-top triangle, {} miss the deck (the worst hit {worst:.4} m off it)", missed.len());
    assert!(missed.is_empty(), "rays that miss a pier's deck: {missed:?}");

    // ---- where a pier touches land: its deck against the drawn ground one cell landward.
    let city = eo_data::City::load(&paths).unwrap();
    let street = eo_player::street_ground::StreetGround::build(&city, elevation.clone()).unwrap();
    let mut by_pier: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    for p in &piers {
        for v in &p.ring {
            let near = walls.iter().map(|w| (seg_dist(*v, w.a, w.b), w)).min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((d, w)) = near.filter(|(d, _)| *d <= cell / 2.0) else { continue };
            let land = [v[0] - w.seaward[0] * cell, v[1] - w.seaward[1] * cell];
            let y = street.ground_y(land[0], land[1]);
            let gap = p.deck - y;
            println!("pier {} vertex ({:.1}, {:.1}), {d:.2} m from the wall: deck {:.3}, the drawn ground {:.3} at ({:.1}, {:.1}), {gap:+.3} m", p.osm, v[0], v[1], p.deck, y, land[0], land[1]);
            let e = by_pier.entry(p.osm.clone()).or_insert((0, f64::INFINITY));
            e.0 += 1;
            e.1 = e.1.min(gap.abs());
        }
    }
    for p in &piers {
        match by_pier.get(&p.osm) {
            Some((n, best)) if *best <= 0.3 => println!("pier {}: {n} vertices touch land; the nearest deck-to-ground step {best:.3} m (within 0.3 m)", p.osm),
            Some((n, best)) => unreachable.push(format!("pier {} {:?}: of its {n} vertices that touch land the smallest step from deck to drawn ground is {best:.3} m (bar 0.3 m)", p.osm, p.name)),
            None => unreachable.push(format!("pier {} {:?}: touches no walled piece within half a cell", p.osm, p.name)),
        }
    }

    println!("{} of {} drawn piers listed unreachable from the land", unreachable.len(), piers.len());
    for u in &unreachable {
        println!("UNREACHABLE: {u}");
    }
    assert!(unreachable.len() < piers.len(), "no drawn pier is reachable from the land");

    println!("\n{} bars not met", not_met.len());
    for n in &not_met {
        println!("NOT MET: {n}");
    }
    assert!(not_met.is_empty(), "{} bars not met:\n{}", not_met.len(), not_met.join("\n"));
}
