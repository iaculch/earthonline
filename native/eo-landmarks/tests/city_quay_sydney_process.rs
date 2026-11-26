//! Sydney's quay edge (`eo_landmarks::quay`, built from
//! `public/data/sydney/sydney-landmarks.json.gz` behind `--city-landmarks`)
//! against the data it is built from, in a process whose city is Sydney
//! with the opt-in from the environment:
//!
//! * the switches: off by default, gone with `--no-quay-edge`,
//!   `--no-landmarks` and `--no-landmarks2`, and the rest of the set the
//!   same bytes with and without it; no collision part from it while off;
//! * the wall held out (`quay::WALL_HELD`, fix round of step s6): no wall
//!   or lip draw, no wall part in the collision world, none built in the
//!   report, the held rule's words in it;
//! * every piece of the file's shore edges accounted as selected (held) or
//!   left out by reason, every pier as drawn (by its floating tag) or left out, and
//!   the pier lines left out, each with its denominator;
//! * of the selected pieces (what a later wall would stand on): every foot below sea level (`eo_water::shoreline::SEA_LEVEL_Y`)
//!   and every crest at or above the ground at its own point;
//! * no walled piece on an extent-clip edge (the bounding box of the city
//!   file's boundary rings) and none with land on both sides at 1 to 8 m
//!   across it; the share of walled pieces whose ground 1 to 8 m seaward
//!   is all below sea level, printed with its denominator (a measure, no
//!   bar);
//! * every pier deck top above sea level, and each drawn pier's top plan
//!   equals its outline (areas within a square centimetre, no vertex off
//!   the outline by a centimetre);
//! * two builds are equal bit for bit.
//!
//! What this says nothing about: how it looks. The crest, foot and deck
//! heights are the builder's readings of the elevation grid, not a survey
//! of the real wall.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-landmarks --test city_quay_sydney_process -- --nocapture

use eo_data::city;
use eo_landmarks::LandmarkSet;
use eo_landmarks::city_set;
use eo_landmarks::features::{self, CityFeature};
use eo_landmarks::geometry::{pairs, signed_area};
use eo_landmarks::quay::{self, Pier, QuayStandards};
use eo_landmarks::set::Options;
use eo_water::shoreline::SEA_LEVEL_Y;
use std::collections::BTreeMap;
use std::io::Read;

type P2 = [f64; 2];

const QUAY: &str = "circular-quay-and-sydney-cove";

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

fn without(set: &LandmarkSet, id: &str) -> Vec<u8> {
    let mut out = vec![];
    for l in set.landmarks.iter().filter(|l| l.id != id) {
        out.extend(frozen_bytes(set, Some(&l.id)));
    }
    out
}

fn ids(set: &LandmarkSet) -> Vec<String> {
    set.landmarks.iter().map(|l| l.id.clone()).collect()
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

/// The city file's boundary rings (flat [x, z, ...] each), read raw.
fn boundary_rings(paths: &eo_data::DataPaths) -> Vec<Vec<P2>> {
    let bytes = std::fs::read(paths.city_file("city.json.gz")).unwrap();
    let mut text = String::new();
    flate2::read::GzDecoder::new(bytes.as_slice()).read_to_string(&mut text).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&text).unwrap();
    raw["boundary"].as_array().expect("the city file's boundary rings").iter().map(|r| pairs(&r.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>())).collect()
}

#[test]
fn the_quay_edge_stands_on_its_data_and_is_gone_with_its_switches() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(city::ENV, city::SYDNEY);
        std::env::remove_var(features::CITY_LANDMARKS_ENV);
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    assert_eq!(paths.city.as_str(), city::SYDNEY);
    let ca = eo_data::CaStandards::load(&paths).unwrap();
    let elevation = eo_data::ElevationGrid::load(&paths).unwrap();
    let cell = elevation.meta.cell_size;
    let ground = |x: f64, z: f64| elevation.sample(x, z);
    let build = || LandmarkSet::build_with(&paths, &ground, &ca, Options::default()).unwrap();
    let parts = || city_set::quay_parts(&paths, &ground, cell, &ca).unwrap();

    // ---- the switches.
    let off = build();
    assert!(off.landmarks.is_empty(), "the opt-in off: {:?}", ids(&off));
    assert!(parts().is_empty(), "the opt-in off: a quay part in the collision world");
    // SAFETY: as above.
    unsafe { std::env::set_var(features::CITY_LANDMARKS_ENV, "1") };
    let on = build();
    assert!(ids(&on).iter().any(|i| i == QUAY), "the opt-in on: no quay edge in {:?}", ids(&on));
    let l = on.landmarks.iter().find(|l| l.id == QUAY).unwrap();
    assert!(l.colliders.is_empty(), "the quay carries no collider box (its collision is quay_parts)");
    let on_parts = parts();
    assert!(!on_parts.is_empty(), "the opt-in on: no quay part in the collision world");
    features::set_city_feature(CityFeature::QuayEdge, false); // what --no-quay-edge does
    let no_quay = build();
    assert!(!ids(&no_quay).iter().any(|i| i == QUAY), "--no-quay-edge: {:?}", ids(&no_quay));
    assert_eq!(frozen_bytes(&no_quay, None), without(&on, QUAY), "--no-quay-edge changed the rest of the set");
    assert!(parts().is_empty(), "--no-quay-edge: a quay part in the collision world");
    for f in [CityFeature::HarbourBridge, CityFeature::OperaHouse] {
        features::set_city_feature(f, false);
    }
    assert_eq!(frozen_bytes(&build(), None), frozen_bytes(&off, None), "every part off behind the opt-in is not the set without it");
    for f in CityFeature::ALL {
        features::set_city_feature(f, true);
    }
    for switch in ["--no-landmarks", "--no-landmarks2", "--no-quay-edge"] {
        features::apply_city_switches(&[switch.to_string()]);
        assert!(!ids(&build()).iter().any(|i| i == QUAY), "{switch}: a quay edge");
        assert!(parts().is_empty(), "{switch}: a quay part");
        features::set_city_landmarks_allowed(true);
        features::set_city_feature(CityFeature::QuayEdge, true);
    }
    println!("switches: opt-in off: no landmark, no part; on: {:?} and {} quay parts; --no-quay-edge, --no-landmarks, --no-landmarks2: no quay, no part; the rest of the set the same bytes without it", ids(&on), on_parts.len());

    // ---- bit for bit.
    assert_eq!(frozen_bytes(&build(), Some(QUAY)), frozen_bytes(&on, Some(QUAY)), "two builds differ");
    println!("draws {:?}", l.draws.iter().map(|d| (d.key.as_str(), d.mesh.triangles())).collect::<Vec<_>>());
    println!("stats: {}", l.stats);

    // ---- accounted.
    let file = city_set::load(&paths).unwrap();
    let q = file.quay_on(&ground).unwrap().expect("the landmarks file has a quay");
    let raw = file.quay.clone().unwrap();
    let total_pieces: usize = raw.edges.iter().map(|e| e.points.len() - 1).sum();
    let (walls, piers, report) = quay::plan(&q, &ground, cell);
    assert_eq!(report.pieces, total_pieces);
    assert_eq!(report.walled + report.pieces_left_out.values().sum::<usize>(), total_pieces, "a piece neither walled nor left out");
    assert_eq!(walls.len(), report.walled);
    let pier_lines = raw.piers.iter().filter(|p| !p.area).count();
    assert_eq!(report.pier_lines, pier_lines);
    assert_eq!(report.piers, raw.piers.len());
    assert_eq!(report.piers_drawn + report.piers_left_out.values().sum::<usize>() + report.pier_lines, raw.piers.len(), "a pier neither drawn nor left out");
    let mut join: BTreeMap<String, usize> = BTreeMap::new();
    for p in &raw.piers {
        *join.entry(match p.floating { Some(true) => "floating=yes", Some(false) => "floating=no", None => "untagged or unmatched" }.into()).or_default() += 1;
    }
    println!(
        "edges: {} of {total_pieces} pieces selected for a wall, all held ({:.1} m), left out {:?}\npiers: {} in the box: {} drawn {:?}, left out {:?}, {} pier lines left out; the file's join of the floating tag over all {}: {join:?}",
        report.walled, report.walled_m, report.pieces_left_out, raw.piers.len(), report.piers_drawn, report.piers_drawn_by_floating, report.piers_left_out, pier_lines, raw.piers.len()
    );
    assert!(report.walled > 0 && report.piers_drawn > 0);

    // ---- the wall held: selected, reported, not built.
    assert_eq!(report.wall_built, 0, "a wall piece built while the wall is held");
    assert_eq!(report.wall_held, quay::WALL_HELD);
    let keys: Vec<&str> = l.draws.iter().map(|d| d.key.as_str()).collect();
    assert_eq!(keys, ["quay-piers", "far"], "the quay's draws: a wall or lip drawn while the wall is held");
    assert_eq!(l.stats["wall_built"], 0);
    println!("wall: held ({}); {} pieces selected ({:.1} m), {} built", quay::WALL_HELD, report.walled, report.walled_m, report.wall_built);

    // ---- the wall against the ground.
    let rings = boundary_rings(&paths);
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in rings.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let on_extent = |p: P2| (0..2).any(|k| (p[k] - lo[k]).abs() < 0.05 || (p[k] - hi[k]).abs() < 0.05);
    let (mut foot_above, mut crest_below, mut on_clip, mut land_both, mut seaward_water, mut worst_crest) = (vec![], vec![], 0usize, 0usize, 0usize, f64::INFINITY);
    for w in &walls {
        for k in 0..2 {
            let p = if k == 0 { w.a } else { w.b };
            if w.foot[k] >= SEA_LEVEL_Y {
                foot_above.push(format!("({:.1}, {:.1}) foot {:.3}", p[0], p[1], w.foot[k]));
            }
            let g = ground(p[0], p[1]).expect("a wall point on the grid");
            worst_crest = worst_crest.min(w.crest[k] - g);
            if w.crest[k] < g {
                crest_below.push(format!("({:.1}, {:.1}) crest {:.3} under the ground {:.3}", p[0], p[1], w.crest[k], g));
            }
        }
        if on_extent(w.a) && on_extent(w.b) {
            on_clip += 1;
        }
        let mid = [(w.a[0] + w.b[0]) / 2.0, (w.a[1] + w.b[1]) / 2.0];
        let at = |d: f64| ground(mid[0] + w.seaward[0] * d, mid[1] + w.seaward[1] * d);
        let land = |d: f64| at(d).is_some_and(|y| y > SEA_LEVEL_Y);
        if (1..=8).all(|d| land(d as f64) && land(-(d as f64))) {
            land_both += 1;
        }
        if (1..=8).all(|d| at(d as f64).is_some_and(|y| y < SEA_LEVEL_Y)) {
            seaward_water += 1;
        }
    }
    println!(
        "selected pieces (held): {} pieces; feet at or above sea level ({SEA_LEVEL_Y} m): {}; crests under the ground at their point: {} (the least crest over ground {worst_crest:.3} m); on an extent-clip edge (box {lo:?}..{hi:?}): {on_clip}; land on both sides at 1 to 8 m: {land_both}; ground 1 to 8 m seaward all below sea level: {seaward_water} of {} ({:.1} %), the rest a slope cell seaward of the wall (no terrain press)",
        walls.len(),
        foot_above.len(),
        crest_below.len(),
        walls.len(),
        100.0 * seaward_water as f64 / walls.len() as f64
    );
    assert!(foot_above.is_empty(), "wall feet at or above sea level: {foot_above:?}");
    assert!(crest_below.is_empty(), "wall crests under the ground: {crest_below:?}");
    assert_eq!(on_clip, 0, "a walled piece on an extent-clip edge");
    assert_eq!(land_both, 0, "a walled piece with land on both sides");

    // ---- the piers.
    // eo-net's quay test reads eo-data's sea level (it has no eo-water dependency): the two are one.
    assert_eq!(eo_data::SEA_LEVEL_Y.to_bits(), SEA_LEVEL_Y.to_bits(), "eo-data's sea level is not eo_water::shoreline's");
    let table = QuayStandards::load(&ca).unwrap();
    assert!((table.kerb - ca.metric("curb-height-sf-standard").unwrap()).abs() < 1e-12);
    let (mut worst_area, mut worst_out) = (0.0f64, 0.0f64);
    for p in &piers {
        assert!(p.deck > SEA_LEVEL_Y, "{}: deck {} not above sea level", p.osm, p.deck);
        assert!(p.bottom < SEA_LEVEL_Y, "{}: bottom {} not below sea level", p.osm, p.bottom);
        let raw_p = raw.piers.iter().find(|r| r.osm == p.osm).unwrap();
        let outline = pairs(&raw_p.points);
        let top: f64 = p.tris.iter().map(|t| ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])).abs() / 2.0).sum();
        worst_area = worst_area.max((top - signed_area(&outline).abs()).abs());
        for t in &p.tris {
            for v in t {
                worst_out = worst_out.max(dist_to_ring(*v, &outline));
            }
        }
        println!("pier {} {:?}: floating {:?}, {} vertices, deck {:.3} m, bottom {:.3} m, top {:.2} m2", p.osm, p.name, p.floating, outline.len(), p.deck, p.bottom, top);
    }
    println!("pier tops against their outlines: the worst area difference {worst_area:.2e} m2, the farthest vertex off its outline {worst_out:.2e} m");
    assert!(worst_area < 1e-4 && worst_out < 0.01, "a pier's top plan is not its outline");
    for p in &q.piers {
        if let Pier::LeftOut(why) = quay::pier_of(p, &ground) {
            println!("pier {} left out: {why}", p.osm);
        }
    }
    // the collision parts: one per drawn pier, each with a floor and walls; no wall part (held).
    assert_eq!(on_parts.len(), piers.len());
    assert!(on_parts.iter().all(|p| p.name.starts_with("quay:pier:") && !p.walk.is_empty() && !p.barrier.is_empty()), "a quay part that is not a pier deck");
}
