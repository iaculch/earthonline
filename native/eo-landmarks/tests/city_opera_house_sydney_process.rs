//! Sydney's Opera House (`eo_landmarks::shells`, built from
//! `public/data/sydney/sydney-landmarks.json.gz` behind `--city-landmarks`)
//! against the data it is built from, in a process whose city is Sydney
//! with the opt-in from the environment:
//!
//! * the switches: off by default, gone with `--no-opera-house`,
//!   `--no-landmarks` and `--no-landmarks2`, and its record claimed (taken
//!   from the kit and the far layer) exactly while it is built;
//! * every one of the file's 90 rings accounted as drawn or left out, by
//!   roof:shape 42 round, 34 spherical, 10 circular, 4 untagged (left out);
//! * each drawn shell's plan is its OpenStreetMap ring (its top's plan
//!   area equals the ring's to a square centimetre and no vertex is off the
//!   ring by more than a centimetre: their symmetric difference is under a
//!   square centimetre), and the podium's plan is the record's outline;
//! * the rule's circle reproduces the file's rise (the generator and the
//!   builder agree on the long axis and the centre);
//! * no shell vertex is below the podium top or the ground;
//! * two builds are equal bit for bit.
//!
//! What this says nothing about: how it looks. Every height is INFERRED
//! (landmark-rules.json `operaHouse.*`) and the surfaces are the rules',
//! not the building's.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-landmarks --test city_opera_house_sydney_process -- --nocapture

use eo_data::city;
use eo_landmarks::city_set;
use eo_landmarks::features::{self, CityFeature};
use eo_landmarks::geometry::{MeshArrays, pairs, signed_area};
use eo_landmarks::set::{self, Options};
use eo_landmarks::shells::{self, Shell, ShellStandards};
use eo_landmarks::{LandmarkSet, Role};
use std::collections::{BTreeMap, HashSet};

type P2 = [f64; 2];

const OPERA: &str = "sydney-opera-house";
const BRIDGE: &str = "sydney-harbour-bridge";

fn frozen_bytes(set: &LandmarkSet, id: Option<&str>) -> Vec<u8> {
    let mut out = vec![];
    for l in set.landmarks.iter().filter(|l| id.is_none_or(|i| l.id == i)) {
        out.extend(l.id.as_bytes());
        for d in &l.draws {
            out.extend(d.key.as_bytes());
            for v in d.mesh.positions.iter().chain(&d.mesh.normals).chain(&d.mesh.colors) {
                out.extend(v.to_le_bytes());
            }
            for i in &d.mesh.indices {
                out.extend(i.to_le_bytes());
            }
        }
    }
    out
}

fn ids(set: &LandmarkSet) -> Vec<String> {
    set.landmarks.iter().map(|l| l.id.clone()).collect()
}

fn tris(m: &MeshArrays) -> Vec<[[f64; 3]; 3]> {
    let p = |i: u32| [m.positions[3 * i as usize], m.positions[3 * i as usize + 1], m.positions[3 * i as usize + 2]];
    m.indices.chunks_exact(3).map(|t| [p(t[0]), p(t[1]), p(t[2])]).collect()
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

/// (plan area of the up-facing triangles, plan area of the down-facing ones,
/// the farthest a vertex lies outside the ring, the farthest a wall vertex lies off the ring's boundary).
fn plan_of(m: &MeshArrays, ring: &[P2]) -> (f64, f64, f64, f64) {
    let (mut up, mut down, mut outside, mut off_wall) = (0.0, 0.0, 0.0f64, 0.0f64);
    for t in tris(m) {
        let a = ((t[1][2] - t[0][2]) * (t[2][0] - t[0][0]) - (t[1][0] - t[0][0]) * (t[2][2] - t[0][2])) / 2.0;
        let plan = a.abs();
        let wall = plan < 1e-9;
        for p in &t {
            let q = [p[0], p[2]];
            if !eo_landmarks::arch_bridge::inside(q, ring) {
                outside = outside.max(dist_to_ring(q, ring));
            }
            if wall {
                off_wall = off_wall.max(dist_to_ring(q, ring));
            }
        }
        if !wall {
            if a > 0.0 { up += plan } else { down += plan }
        }
    }
    (up, down, outside, off_wall)
}

#[test]
fn the_opera_house_stands_on_its_data_and_is_gone_with_its_switches() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(city::ENV, city::SYDNEY);
        std::env::remove_var(features::CITY_LANDMARKS_ENV);
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    assert_eq!(paths.city.as_str(), city::SYDNEY);
    let ca = eo_data::CaStandards::load(&paths).unwrap();
    let elevation = eo_data::ElevationGrid::load(&paths).unwrap();
    let ground = |x: f64, z: f64| elevation.sample(x, z);
    // the quay edge is off here (`--no-quay-edge`); tests/city_quay_sydney_process.rs
    // builds it and holds the rest of the set the same with and without it.
    features::set_city_feature(CityFeature::QuayEdge, false);
    let build = || LandmarkSet::build_with(&paths, &ground, &ca, Options::default()).unwrap();
    let claims = || (set::claimed_records_with(Options::default()), city_set::claimed_records());
    let none = (HashSet::new(), HashSet::new());

    let file = city_set::load(&paths).unwrap();
    let raw = file.opera_house.clone().expect("the landmarks file has an Opera House");
    let record: HashSet<String> = [raw.record.clone()].into();
    assert_eq!(raw.record, "r9596872", "the file's record is the Opera House's building record of the city file");

    // ---- the switches and the claim.
    let off = build();
    assert!(off.landmarks.is_empty(), "the opt-in off: {:?}", ids(&off));
    assert_eq!(claims(), none, "the opt-in off: a record claimed");
    // SAFETY: as above.
    unsafe { std::env::set_var(features::CITY_LANDMARKS_ENV, "1") };
    let on = build();
    assert_eq!(ids(&on), [BRIDGE, OPERA], "the opt-in on: the bridge, then the Opera House");
    assert_eq!(claims(), (record.clone(), record.clone()), "the opt-in on: the Opera House's record alone is claimed");
    let l = on.landmarks.iter().find(|l| l.id == OPERA).unwrap();
    assert!(on.lights.is_empty() && on.tower_lights.is_empty() && l.colliders.is_empty(), "the Opera House carries no light and no collider box");
    assert_eq!(l.draws.iter().map(|d| (d.key.as_str(), d.role)).collect::<Vec<_>>(), [("podium", Role::Near), ("shells", Role::Near), ("far", Role::Far)]);
    let (near, far): (usize, usize) = l.draws.iter().fold((0, 0), |(n, f), d| if d.role == Role::Far { (n, f + d.mesh.triangles()) } else { (n + d.mesh.triangles(), f) });
    assert!(far > 0 && far < near, "the far draw is not a smaller model: near {near}, far {far}");

    features::set_city_feature(CityFeature::OperaHouse, false); // what --no-opera-house does
    let no_opera = build();
    assert_eq!(ids(&no_opera), [BRIDGE], "--no-opera-house");
    assert_eq!(frozen_bytes(&no_opera, Some(BRIDGE)), frozen_bytes(&on, Some(BRIDGE)), "--no-opera-house changed the bridge");
    assert_eq!(claims(), none, "--no-opera-house: a record claimed");
    features::set_city_feature(CityFeature::HarbourBridge, false);
    assert_eq!(frozen_bytes(&build(), None), frozen_bytes(&off, None), "--no-opera-house --no-harbour-bridge is not the set without the opt-in");
    features::set_city_feature(CityFeature::OperaHouse, true);
    let opera_alone = build();
    assert_eq!(ids(&opera_alone), [OPERA], "--no-harbour-bridge");
    assert_eq!(frozen_bytes(&opera_alone, Some(OPERA)), frozen_bytes(&on, Some(OPERA)), "--no-harbour-bridge changed the Opera House");
    assert_eq!(claims(), (record.clone(), record.clone()), "--no-harbour-bridge: the Opera House's claim");
    features::set_city_feature(CityFeature::HarbourBridge, true);
    for switch in ["--no-landmarks", "--no-landmarks2", "--no-opera-house"] {
        features::apply_city_switches(&[switch.to_string()]);
        assert!(!ids(&build()).iter().any(|i| i == OPERA), "{switch}: an Opera House");
        assert_eq!(claims(), none, "{switch}: a record claimed");
        features::set_city_landmarks_allowed(true);
        features::set_city_feature(CityFeature::OperaHouse, true);
    }
    assert_eq!(claims(), (record.clone(), record.clone()));
    println!("switches: opt-in off: no landmark, no claim; on: {:?}, claims {record:?}; --no-opera-house, --no-landmarks, --no-landmarks2: no Opera House, no claim; the bridge's bytes the same with and without the Opera House", ids(&on));

    // ---- bit for bit.
    assert_eq!(frozen_bytes(&build(), Some(OPERA)), frozen_bytes(&on, Some(OPERA)), "two builds differ");
    println!("rebuild: {} bytes of mesh equal in two builds; near {near} / far {far} triangles; draws {:?}", frozen_bytes(&on, Some(OPERA)).len(), l.draws.iter().map(|d| (d.key.as_str(), d.mesh.triangles())).collect::<Vec<_>>());
    println!("stats: {}", l.stats);

    // ---- the rings, accounted.
    let shift = file.datum_shift(&ground).unwrap();
    let o = file.opera_house_on(&ground).unwrap().unwrap();
    let top = o.podium.top.expect("a podium top");
    assert!((top - raw.podium.top.unwrap() - shift).abs() < 1e-9);
    let table = ShellStandards::load(&ca).unwrap();
    let mut by_shape: BTreeMap<String, usize> = BTreeMap::new();
    let mut drawn_by_shape: BTreeMap<String, usize> = BTreeMap::new();
    let mut left: BTreeMap<String, usize> = BTreeMap::new();
    let (mut worst_rise, mut worst_area, mut worst_out, mut worst_wall, mut lowest_over_podium, mut lowest_over_ground) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, f64::INFINITY, f64::INFINITY);
    for r in &o.rings {
        let shape = r.roof_shape.clone().unwrap_or_else(|| "none".into());
        *by_shape.entry(shape.clone()).or_default() += 1;
        match shells::shell_of(r, top) {
            Shell::LeftOut(why) => {
                assert!(r.left_out.is_some(), "ring {} left out by the generator, not the builder: {why}", r.id);
                *left.entry(why).or_default() += 1;
            }
            Shell::Drawn { surface, base, rise, ring, tris } => {
                *drawn_by_shape.entry(shape).or_default() += 1;
                assert_eq!(ring, pairs(&r.ring));
                // the rule's circle is the file's rise (written to a millimetre).
                let d = (surface.radius_over(&ring) - rise).abs();
                worst_rise = worst_rise.max(d);
                assert!(d <= 5e-4 + 1e-9, "ring {}: the rule's radius {} is not the file's rise {rise}", r.id, surface.radius_over(&ring));
                let mut m = MeshArrays::new("ring");
                shells::loft(&mut m, &surface, base, rise, &ring, &tris, table.lane_w, [1.0; 3]);
                let (up, down, outside, off_wall) = plan_of(&m, &ring);
                let area = signed_area(&ring).abs();
                worst_area = worst_area.max((up - area).abs());
                worst_out = worst_out.max(outside);
                worst_wall = worst_wall.max(off_wall);
                assert!((up - area).abs() < 1e-4 && down < 1e-4, "ring {}: its top's plan is {up} m² up and {down} m² down, its ring {area} m²", r.id);
                assert!(outside < 0.01 && off_wall < 0.01, "ring {}: a vertex {outside} m outside the ring, a wall vertex {off_wall} m off it", r.id);
                for p in m.positions.chunks_exact(3) {
                    lowest_over_podium = lowest_over_podium.min(p[1] - top);
                    if let Some(g) = ground(p[0], p[2]) {
                        lowest_over_ground = lowest_over_ground.min(p[1] - g);
                    }
                }
            }
        }
    }
    let n = |m: &BTreeMap<String, usize>, k: &str| m.get(k).copied().unwrap_or(0);
    println!("rings: {} by roof:shape {by_shape:?}; drawn {drawn_by_shape:?}; left out {left:?}", o.rings.len());
    assert_eq!(o.rings.len(), 90);
    assert_eq!([n(&by_shape, "round"), n(&by_shape, "spherical"), n(&by_shape, "circular"), n(&by_shape, "none")], [42, 34, 10, 4]);
    assert_eq!([n(&drawn_by_shape, "round"), n(&drawn_by_shape, "spherical"), n(&drawn_by_shape, "circular"), n(&drawn_by_shape, "none")], [42, 34, 10, 0]);
    assert_eq!(left.values().sum::<usize>(), 4);
    assert_eq!(drawn_by_shape.values().sum::<usize>() + left.values().sum::<usize>(), o.rings.len(), "a ring neither drawn nor left out");
    let stats = &l.stats;
    assert_eq!(stats["drawn"].as_u64(), Some(86));
    assert_eq!(stats["rings"].as_u64(), Some(90));
    println!("shells: the rule's radius within {worst_rise:.4} m of the file's rise; plan area within {worst_area:.2e} m² of the ring's; vertices at most {worst_out:.2e} m outside their ring, wall vertices at most {worst_wall:.2e} m off it");
    println!("        lowest vertex {lowest_over_podium:.3} m over the podium top ({top:.3} m), {lowest_over_ground:.3} m over the ground under it");
    assert!(lowest_over_podium >= -1e-6, "a shell vertex below the podium top");
    assert!(lowest_over_ground >= 0.0, "a shell vertex below the ground");

    // ---- the podium: its plan is the record's outline, its walls stand on the ground.
    let outline = pairs(&o.outline);
    let mut m = MeshArrays::new("podium");
    let odd = shells::podium(&mut m, &outline, top, &ground, [1.0; 3]);
    let (up, down, outside, off_wall) = plan_of(&m, &outline);
    let area = signed_area(&outline).abs();
    println!("podium: top {top:.3} m; plan {up:.1} m² up / {down:.1} down against the outline's {area:.1} m²; vertices at most {outside:.2e} m outside it, wall vertices {off_wall:.2e} m off it; {odd} outline vertices off the ground or above the top");
    assert!((up - area).abs() < 1e-3 && down < 1e-6 && outside < 0.01 && off_wall < 0.01);
    assert_eq!(odd, 0, "an outline vertex whose ground is off the grid or above the podium top");
    for p in m.positions.chunks_exact(3) {
        let g = ground(p[0], p[2]).unwrap();
        assert!(p[1] <= top + 1e-9);
        assert!(p[1] >= g - 1e-6 || (p[1] - top).abs() < 1e-9, "a podium wall foot below the ground");
    }
    // every wall foot is the ground at its vertex: the lowest vertex of each outline vertex is on the ground.
    for q in &outline {
        let g = ground(q[0], q[1]).unwrap();
        let foot = m.positions.chunks_exact(3).filter(|p| (p[0] - q[0]).abs() < 1e-9 && (p[2] - q[1]).abs() < 1e-9).map(|p| p[1]).fold(f64::INFINITY, f64::min);
        assert!((foot - g).abs() < 1e-9, "the podium's wall at ({}, {}) stands at {foot}, the ground is {g}", q[0], q[1]);
    }
}
