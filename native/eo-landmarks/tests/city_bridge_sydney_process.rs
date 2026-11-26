//! Sydney's harbour bridge (`eo_landmarks::arch_bridge`, built from
//! `public/data/sydney/sydney-landmarks.json.gz` behind `--city-landmarks`)
//! against the data it is built from, in a process whose city is Sydney
//! with the opt-in from the environment.
//!
//! THE FILE HOLDS THE DECK AND THE ARCH (`bridge.held`; final review of
//! stage 6): only the pylons are built, each tower on its base's whole
//! mapped ring. Bars (1) to (9) measure the whole form the file describes
//! (`Parts::build`), held and all, so what is held and why stays measured;
//! bar (10) holds what is built (`Parts::as_built`, the landmark's draws,
//! the collision world): nothing of a held part, and every tower triangle
//! over its base.
//!
//! Every bar prints its denominator. A bar that is not met is printed as
//! `NOT MET` with what was found, and the test fails at its end listing all
//! of them. One bar is NOT MET today (`BUILDINGS_IN_THE_BRIDGE`: four
//! building records intersect the deck). This test holds that list to
//! exactly what it is, so a change either way is seen; it is not the bar.
//! The bar itself, and the others the bridge does not meet (the soffit
//! over the drawn streets' width, the north touch-down as written, the
//! clearance over the carried ways' whole width), are held by a test that
//! FAILS today: `eo-net/tests/city_bridge_not_met_sydney_process.rs`.
//!
//! Bar (4) here samples the carried ways' centrelines only.
//!
//! What this says nothing about: how the bridge looks. Its levels are
//! inferred on an estimated ground, its members are strips one barrier wide
//! and it has no bracing (the file has none).
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-landmarks --test city_bridge_sydney_process -- --nocapture

use eo_data::city;
use eo_landmarks::arch_bridge::{self, Parts, Plan, Region, axis_frame, inside};
use eo_landmarks::city_set::{self, BridgeStandards};
use eo_landmarks::features::{self, CityFeature};
use eo_landmarks::geometry::{MeshArrays, pairs, signed_area};
use eo_landmarks::set::Options;
use eo_landmarks::{LandmarkSet, Role};
use std::collections::{BTreeMap, HashSet};
use std::io::Read;

/// The building records that intersect the bridge's whole form (bar 7, NOT
/// MET), all four in its deck, which the file holds (none of it is built):
/// the bridge's levels are inferred, and nothing here moves a building. The
/// pylons as built (towers and whole bases, among the solids of bar 7) strike none.
const BUILDINGS_IN_THE_BRIDGE: [&str; 4] = ["1069460235", "1069460237", "1441556448", "152762463"];

type P2 = [f64; 2];
type Tri = [[f64; 3]; 3];

fn tris(m: &MeshArrays) -> Vec<Tri> {
    let p = |i: u32| [m.positions[3 * i as usize], m.positions[3 * i as usize + 1], m.positions[3 * i as usize + 2]];
    m.indices.chunks_exact(3).map(|t| [p(t[0]), p(t[1]), p(t[2])]).collect()
}

/// Where the vertical line through `q` meets the triangle, if it does.
fn height_in(t: &Tri, q: P2) -> Option<f64> {
    let (a, b, c) = (t[0], t[1], t[2]);
    let (e0, e1, e2) = ([b[0] - a[0], b[2] - a[2]], [c[0] - a[0], c[2] - a[2]], [q[0] - a[0], q[1] - a[2]]);
    let den = e0[0] * e1[1] - e0[1] * e1[0];
    if den.abs() < 1e-12 {
        return None; // a vertical triangle: a wall, which a vertical line does not cross
    }
    let u = (e2[0] * e1[1] - e2[1] * e1[0]) / den;
    let v = (e0[0] * e2[1] - e0[1] * e2[0]) / den;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| a[1] + (b[1] - a[1]) * u + (c[1] - a[1]) * v)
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

fn segments_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    let o = |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0
}

/// Whether two plan rings share any area.
fn rings_overlap(a: &[P2], b: &[P2]) -> bool {
    if a.iter().any(|p| inside(*p, b)) || b.iter().any(|p| inside(*p, a)) {
        return true;
    }
    (0..a.len()).any(|i| (0..b.len()).any(|j| segments_cross(a[i], a[(i + 1) % a.len()], b[j], b[(j + 1) % b.len()])))
}

fn bounds(r: &[P2]) -> [f64; 4] {
    r.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |m, p| [m[0].min(p[0]), m[1].min(p[1]), m[2].max(p[0]), m[3].max(p[1])])
}

/// A solid of the bridge for the building test: a plan ring over a height range.
struct Solid {
    what: String,
    ring: Vec<P2>,
    y0: f64,
    y1: f64,
}

fn frozen_bytes(set: &LandmarkSet) -> Vec<u8> {
    let mut out = vec![];
    for l in &set.landmarks {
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

#[test]
fn the_harbour_bridge_stands_on_its_data_and_is_gone_with_its_switches() {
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
    // the bridge alone: the Opera House is off here (`--no-opera-house`);
    // tests/city_opera_house_sydney_process.rs builds both and holds the
    // bridge's bytes the same with and without it. The quay edge is off
    // too (`--no-quay-edge`); tests/city_quay_sydney_process.rs builds it
    // and holds the rest of the set the same with and without it.
    features::set_city_feature(CityFeature::OperaHouse, false);
    features::set_city_feature(CityFeature::QuayEdge, false);
    let build = || LandmarkSet::build_with(&paths, &ground, &ca, Options::default()).unwrap();
    let mut not_met: Vec<String> = vec![];

    // ---- the switches: no bridge without the opt-in, with --no-harbour-bridge, with the landmarks off.
    let off = build();
    assert!(off.landmarks.is_empty() && off.structures.is_empty() && off.walls.is_empty(), "the opt-in off: a set that is not the default one");
    assert!(city_set::guards(&paths, &ground).unwrap().is_empty(), "the opt-in off: a pylon in the collision world");
    // SAFETY: as above.
    unsafe { std::env::set_var(features::CITY_LANDMARKS_ENV, "1") };
    let on = build();
    assert_eq!(on.landmarks.len(), 1, "the opt-in on: one landmark, the bridge");
    assert_eq!(on.landmarks[0].id, "sydney-harbour-bridge");
    assert!(on.lights.is_empty() && on.tower_lights.is_empty() && on.landmarks[0].colliders.is_empty(), "the bridge carries no light and no collider box");
    assert!(eo_landmarks::set::claimed_records().is_empty(), "the bridge takes no building record");
    let n_guards = city_set::guards(&paths, &ground).unwrap().len();
    features::set_city_feature(CityFeature::HarbourBridge, false);
    let no_bridge = build();
    assert!(no_bridge.landmarks.is_empty() && city_set::guards(&paths, &ground).unwrap().is_empty(), "--no-harbour-bridge: a bridge");
    assert_eq!(frozen_bytes(&no_bridge), frozen_bytes(&off), "--no-harbour-bridge is not the set without the opt-in");
    features::set_city_feature(CityFeature::HarbourBridge, true);
    features::set_city_landmarks_allowed(false); // what --no-landmarks and --no-landmarks2 do (features::apply_city_switches)
    assert!(build().landmarks.is_empty() && city_set::guards(&paths, &ground).unwrap().is_empty(), "--no-landmarks / --no-landmarks2: a bridge");
    features::set_city_landmarks_allowed(true);
    for switch in ["--no-landmarks", "--no-landmarks2", "--no-harbour-bridge"] {
        features::apply_city_switches(&[switch.to_string()]);
        assert!(build().landmarks.is_empty(), "{switch}: a bridge");
        features::set_city_landmarks_allowed(true);
        features::set_city_feature(CityFeature::HarbourBridge, true);
    }
    println!("switches: opt-in off 0 landmarks; on 1 landmark and {n_guards} pylon walls; --no-harbour-bridge, --no-landmarks, --no-landmarks2: 0 landmarks, 0 walls");

    // ---- bit for bit.
    let again = build();
    assert_eq!(frozen_bytes(&on), frozen_bytes(&again), "two builds differ");
    let l = &on.landmarks[0];
    let (near, far): (usize, usize) = l.draws.iter().fold((0, 0), |(n, f), d| if d.role == Role::Far { (n, f + d.mesh.triangles()) } else { (n + d.mesh.triangles(), f) });
    println!("rebuild: {} bytes of mesh equal in two builds; near {near} / far {far} triangles; draws {:?}", frozen_bytes(&on).len(), l.draws.iter().map(|d| (d.key.as_str(), d.mesh.triangles())).collect::<Vec<_>>());
    if lifted_held(&paths, &ground) {
        // the pylons alone: the far model's prisms are the near model's (its barriers, lines and
        // fewer sections are of the held deck).
        assert!(far > 0 && far == near, "the far draw of the pylons is not the near one");
    } else {
        assert!(far > 0 && far < near, "the far draw is not a smaller model");
    }
    println!("stats: {}", l.stats);

    // ---- the parts, as built.
    let file = city_set::load(&paths).unwrap();
    let shift = file.datum_shift(&ground).unwrap();
    assert!((shift - elevation.datum_to_game_y).abs() < 1e-3, "the file's heights are {shift} m from the game's y, the grid says {}", elevation.datum_to_game_y);
    assert!(file.datum_shift(&|x, z| ground(x, z).map(|y| y * 1.01)).is_err() && file.datum_shift(&|_, _| Some(0.0)).is_err(), "a ground that is not the file's grid was taken");
    let lifted = file.bridge_on(&ground).unwrap().unwrap();
    let b = &lifted;
    println!("datum: the file's heights are metres above the grid's datum; the game's y is {shift:+.3} m from them, at all {} of the file's ground samples to a centimetre", file.grid_samples.points.len());
    let table = BridgeStandards::load(&ca).unwrap();
    let plan = Plan::new(b, table.lane_w).unwrap();
    let parts = Parts::build(b, &plan, &ground, &table, true);
    let clearance = ca.metric("structure-vertical-clearance-freeway").unwrap();
    let (depth, bh) = (b.deck.depth.value, b.deck.barrier.height);
    let in_strip = |s: f64| b.deck.surface_strip.iter().any(|r| s >= r[0] && s <= r[1]);
    // every drawn span with whether it is closed down to the ground (no soffit): the file's
    // no-soffit stretches, and the spans whose soffit would be under the ground.
    let spans: Vec<_> = plan.spans().zip(&parts.closed).map(|((a, c, strip), closed)| (a, c, *closed, strip)).collect();
    assert_eq!(spans.len(), parts.closed.len());
    assert!(spans.iter().all(|s| s.2 || !s.3), "a span of a no-soffit stretch of the file is not closed");
    let beyond: f64 = spans.iter().filter(|s| s.2 && !s.3).map(|s| s.1.s - s.0.s).sum();
    println!("closed stretches: {} of {} spans, {:.1} m; {beyond:.1} m of that beyond the file's no-soffit stretches (the soffit would be under the ground at an edge)", spans.iter().filter(|s| s.2).count(), spans.len(), parts.closed_m);

    // (1) the towers' footprints are their part rings, as the city file maps them.
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(paths.city_file("city.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
    let city_json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let part_ring = |id: &str| -> Vec<P2> {
        let p = city_json["buildingParts"].as_array().unwrap().iter().find(|p| p["id"].to_string() == id).unwrap_or_else(|| panic!("part {id} is not in the city file"));
        pairs(&p["points"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>())
    };
    let tower_caps: Vec<Tri> = tris(&parts.towers);
    for t in &b.pylons.towers {
        let ring = pairs(&t.ring);
        let mapped = part_ring(&t.id);
        assert_eq!(ring.len(), mapped.len(), "tower {}: the file's ring is not the part's", t.id);
        assert!(ring.iter().zip(&mapped).all(|(a, c)| (a[0] - c[0]).abs() < 1e-9 && (a[1] - c[1]).abs() < 1e-9), "tower {}: the file's ring is not the part's", t.id);
        // its top face: the triangles at the tower's top over this ring, by area and by corner.
        let cap: Vec<&Tri> = tower_caps.iter().filter(|x| x.iter().all(|v| (v[1] - t.top).abs() < 1e-9 && (inside([v[0], v[2]], &ring) || dist_to_ring([v[0], v[2]], &ring) < 1e-9))).collect();
        let area: f64 = cap.iter().map(|x| signed_area(&[[x[0][0], x[0][2]], [x[1][0], x[1][2]], [x[2][0], x[2][2]]]).abs()).sum();
        let want = signed_area(&ring).abs();
        if (area - want).abs() > 1e-6 * want {
            not_met.push(format!("tower {}: its top face covers {area:.3} m2 of a {want:.3} m2 ring", t.id));
        }
        let (lo, hi) = tower_caps.iter().flatten().filter(|v| dist_to_ring([v[0], v[2]], &ring) < 1e-9).fold((f64::INFINITY, f64::NEG_INFINITY), |m, v| (m.0.min(v[1]), m.1.max(v[1])));
        assert!((lo - t.bottom).abs() < 1e-9 && (hi - t.top).abs() < 1e-9, "tower {}: drawn from {lo} to {hi}, the file says {} to {}", t.id, t.bottom, t.top);
    }
    let base_pieces: usize = b.pylons.bases.iter().map(|x| x.rings.len()).sum();
    println!("(1) towers: {} of {} footprints equal their part rings of the city file; {} bases in {base_pieces} corridor-cut pieces; {} pylon parts accounted in the file", b.pylons.towers.len(), b.pylons.towers.len(), b.pylons.bases.len(), b.pylons.parts_accounted);
    assert_eq!(b.pylons.towers.len() + b.pylons.bases.len(), b.pylons.parts_accounted);

    // (2) the deck over the main span lies inside the main span's outline and covers it.
    let outline = pairs(&b.outlines[plan.main_span].ring);
    let (mut slab, mut outside, mut worst) = (0.0, 0usize, 0.0f64);
    let mut slab_spans = 0;
    for (a, c, _) in plan.spans().filter(|(a, c, _)| a.region == Region::Outline(plan.main_span) && c.region == Region::Outline(plan.main_span)) {
        slab += signed_area(&[a.left, a.right, c.right, c.left]).abs();
        slab_spans += 1;
        for p in [a.left, a.right, c.left, c.right] {
            let d = if inside(p, &outline) { 0.0 } else { dist_to_ring(p, &outline) };
            worst = worst.max(d);
            outside += usize::from(d > 0.001);
        }
    }
    let want = signed_area(&outline).abs();
    let tolerance = 0.01; // a hundredth of the outline's area
    println!("(2) main span: {slab_spans} deck spans cover {slab:.1} m2 of the outline's {want:.1} m2 ({:.3} % short); {outside} corners outside it by over a millimetre (worst {worst:.6} m); tolerance {tolerance}", 100.0 * (want - slab) / want);
    if outside > 0 || (want - slab).abs() > tolerance * want {
        not_met.push(format!("the main span's deck is not its outline: {outside} corners outside, {slab:.1} of {want:.1} m2"));
    }

    // (3) the arch is its own mirror image about the axis.
    let key = |t: f64, o: f64, y: f64| ((t * 1e3).round() as i64, (o * 1e3).round() as i64, (y * 1e3).round() as i64);
    let verts: Vec<(f64, f64, f64)> = parts.arch.positions.chunks_exact(3).map(|p| { let (t, o) = axis_frame(b, [p[0], p[2]]); (t, o, p[1]) }).collect();
    let have: HashSet<(i64, i64, i64)> = verts.iter().map(|v| key(v.0, v.1, v.2)).collect();
    let unmatched = verts.iter().filter(|v| { let k = key(v.0, -v.1, v.2); !(-1..=1).any(|da| (-1..=1).any(|db| (-1..=1).any(|dc| have.contains(&(k.0 + da, k.1 + db, k.2 + dc))))) }).count();
    println!("(3) arch: {} vertices, {unmatched} without a mirror image across the axis within a millimetre; ribs {:.3} m either side", verts.len(), plan.rib_offset);
    if unmatched > 0 || verts.is_empty() {
        not_met.push(format!("the arch is not symmetric about the axis: {unmatched} of {} vertices", verts.len()));
    }

    // (4) nothing stands in the way over any carried way's centreline, between the deck top and the
    // table's clearance. Over the ways' whole width the bar is NOT MET for three footways and a
    // cycleway (eo-net's city_bridge_not_met_sydney_process holds that, failing).
    let obstacles: Vec<Tri> = [&parts.soffit, &parts.sides, &parts.fill, &parts.barriers, &parts.piers, &parts.towers, &parts.bases, &parts.arch].iter().flat_map(|m| tris(m)).collect();
    let pylon_rings: Vec<Vec<P2>> = b.pylons.bases.iter().map(|x| pairs(&x.mapped_ring)).collect();
    let mut by_kind: BTreeMap<String, [usize; 5]> = BTreeMap::new(); // ways, samples on the deck, of them inside a pylon outline, between the pylons, off the deck
    let mut hits: Vec<String> = vec![];
    let named = ["171978153", "388949144", "1452495983", "142518143", "1452495985", "142518144", "142518151", "142518159", "142518146", "142518149", "1579152742", "142518156", "169914141"];
    let mut named_rows: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    for way in b.carried.iter().filter(|w| ["carriageway", "rail", "footway", "cycleway"].contains(&w.kind.as_str())) {
        let row = by_kind.entry(way.kind.clone()).or_default();
        row[0] += 1;
        for pl in &way.polylines {
            let line = arch_bridge::Line::new(pl);
            let n = (line.length() / (table.lane_w / 2.0)).ceil().max(1.0) as usize;
            let stations: Vec<f64> = (0..=n).map(|i| line.length() * i as f64 / n as f64).chain(line.cum.iter().copied()).collect();
            for s in stations {
                let q = line.point(s);
                let Some(y) = plan.surface_at(q) else {
                    row[4] += 1;
                    if let Some(r) = named.iter().find(|i| **i == way.id) { named_rows.entry(r).or_default()[3] += 1; }
                    continue;
                };
                row[1] += 1;
                let in_pylon = pylon_rings.iter().any(|r| inside(q, r));
                let between = inside(q, &outline);
                row[2] += usize::from(in_pylon);
                row[3] += usize::from(between);
                if let Some(r) = named.iter().find(|i| **i == way.id) {
                    let e = named_rows.entry(r).or_default();
                    e[0] += 1;
                    e[1] += usize::from(in_pylon);
                    e[2] += usize::from(between);
                }
                for t in &obstacles {
                    if let Some(h) = height_in(t, q).filter(|h| *h > y + 0.03 && *h < y + clearance) {
                        hits.push(format!("{} {} at ({:.1}, {:.1}): something {:.2} m over the deck top", way.kind, way.id, q[0], q[1], h - y));
                        break;
                    }
                }
            }
        }
    }
    println!("(4) clearance {clearance} m over the deck top along the carried ways' centrelines, {} obstacle triangles; by kind [ways, samples on the deck, inside a pylon outline, between the pylons, samples off the drawn deck]: {by_kind:?}", obstacles.len());
    println!("    the named ways [on the deck, inside a pylon outline, between the pylons, off the deck]: {named_rows:?}; not carried by the file: {:?}", named.iter().filter(|i| !b.carried.iter().any(|w| w.id == **i)).collect::<Vec<_>>());
    println!("    {} samples with something in the way", hits.len());
    if !hits.is_empty() {
        not_met.push(format!("{} samples of a carried way have something within the clearance over them; the first: {}", hits.len(), hits[0]));
        for h in hits.iter().take(12) { println!("      {h}"); }
    }
    assert!(by_kind.values().map(|r| r[1]).sum::<usize>() > 0 && by_kind.values().map(|r| r[2]).sum::<usize>() > 0 && by_kind.values().map(|r| r[3]).sum::<usize>() > 0, "no sample on the deck, inside a pylon outline or between the pylons: the bar tested nothing");

    // (4c) no barrier stands on a carriageway: no corner of a barrier is nearer a carried
    // carriageway's line than half its width less a line's width.
    let barrier_pts: Vec<P2> = parts.barriers.positions.chunks_exact(3).map(|p| [p[0], p[2]]).collect();
    let mut on_lanes: BTreeMap<String, usize> = BTreeMap::new();
    for way in b.carried.iter().filter(|w| w.kind == "carriageway") {
        for pl in &way.polylines {
            let line = pairs(pl);
            let reach = way.width / 2.0 - table.deck.line_w;
            let n = barrier_pts.iter().filter(|p| line.windows(2).any(|w| dist_to_ring(**p, w) < reach)).count();
            if n > 0 {
                *on_lanes.entry(way.id.clone()).or_default() += n;
            }
        }
    }
    println!("(4c) barriers: {} corners, on a carriageway by way {on_lanes:?}", barrier_pts.len());
    if !on_lanes.is_empty() || barrier_pts.is_empty() {
        not_met.push(format!("barrier corners stand on carriageways: {on_lanes:?}"));
    }

    // (4b) the towers are over the corridor in plan (they bridge it), so they must clear the deck by more than the clearance.
    let deck_under: f64 = b.pylons.bases.iter().map(|x| b.deck.top.iter().copied().fold(f64::NEG_INFINITY, f64::max).max(x.bottom)).fold(f64::NEG_INFINITY, f64::max);
    let lowest_tower = b.pylons.towers.iter().map(|t| t.bottom).fold(f64::INFINITY, f64::min);
    println!("(4b) towers: the lowest tower bottom is {lowest_tower:.3} m, the highest deck top {deck_under:.3} m + clearance {clearance} m = {:.3} m", deck_under + clearance);
    if lowest_tower < deck_under + clearance {
        not_met.push(format!("a tower's bottom ({lowest_tower:.3} m) is inside the clearance over the deck ({:.3} m)", deck_under + clearance));
    }
    // the bases stay out of the corridor in plan.
    let mut base_in_corridor = 0;
    for base in &b.pylons.bases {
        for ring in &base.rings {
            for p in pairs(ring) {
                let o = axis_frame(b, p).1;
                base_in_corridor += usize::from(o > base.corridor.from + 0.011 && o < base.corridor.to - 0.011);
            }
        }
    }
    println!("     bases: {base_in_corridor} corners of {base_pieces} pieces inside their corridor (the file's figures are written to a centimetre)");
    if base_in_corridor > 0 {
        not_met.push(format!("{base_in_corridor} corners of a pylon base are inside the corridor"));
    }

    // (5) outside the closed stretches: no soffit, barrier or pier top below the tracked ground; inside them: no soffit, no pier.
    let (mut soffit_pts, mut soffit_low, mut soffit_worst, mut soffit_low_m) = (0usize, 0usize, 0.0f64, 0.0f64);
    let (mut barrier_pts, mut barrier_low) = (0usize, 0usize);
    let (mut strip_spans, mut strip_soffit) = (0usize, 0usize);
    let mut low_regions: BTreeMap<String, usize> = BTreeMap::new();
    for &(a, c, strip, _) in &spans {
        if strip {
            strip_spans += 1;
            // the generator draws a soffit only outside these stretches: any soffit triangle over this span's middle is a failure.
            let mid = [(a.p[0] + c.p[0]) / 2.0, (a.p[1] + c.p[1]) / 2.0];
            strip_soffit += usize::from(tris(&parts.soffit).iter().any(|t| height_in(t, mid).is_some()));
            continue;
        }
        for (p, top) in [(a.left, a.top), (a.right, a.top), (c.left, c.top), (c.right, c.top), ([(a.p[0] + c.p[0]) / 2.0, (a.p[1] + c.p[1]) / 2.0], (a.top + c.top) / 2.0)] {
            let Some(g) = ground(p[0], p[1]) else { continue };
            soffit_pts += 1;
            if top - depth < g {
                soffit_low += 1;
                soffit_worst = soffit_worst.max(g - (top - depth));
                *low_regions.entry(format!("{:?}", a.region)).or_default() += 1;
            }
            barrier_pts += 1;
            barrier_low += usize::from(top + bh < g);
        }
        if [a.left, a.right].iter().any(|p| ground(p[0], p[1]).is_some_and(|g| a.top - depth < g)) {
            soffit_low_m += c.s - a.s;
        }
    }
    println!("(5) outside the closed stretches: {soffit_pts} soffit points, {soffit_low} below the tracked ground (worst {soffit_worst:.2} m under it, along {soffit_low_m:.0} m of deck, by region {low_regions:?}); {barrier_pts} barrier tops, {barrier_low} below the ground");
    if soffit_low > 0 || barrier_low > 0 {
        not_met.push(format!("{soffit_low} of {soffit_pts} soffit points are below the tracked ground (worst {soffit_worst:.2} m, {soffit_low_m:.0} m of deck) and {barrier_low} barrier tops"));
    }
    let piers_low: Vec<String> = parts.pier_walls.iter().filter(|w| w.ring.iter().any(|p| ground(p[0], p[1]).is_some_and(|g| w.top < g))).map(|w| format!("{:.1}", w.s)).collect();
    let piers_in_strip = parts.pier_walls.iter().filter(|w| in_strip(w.s) || spans.iter().filter(|s| w.s >= s.0.s && w.s <= s.1.s).all(|s| s.2)).count();
    println!("    piers: {} built of the file's {} ({} dropped by the generator); tops below the ground at stations {piers_low:?}; inside a closed stretch {piers_in_strip}; closed stretches: {strip_spans} spans, {strip_soffit} with a soffit", parts.pier_walls.len(), b.approach_piers.piers.len(), parts.piers_dropped);
    if !piers_low.is_empty() || piers_in_strip > 0 || strip_soffit > 0 {
        not_met.push(format!("piers with a top below the ground {piers_low:?}; {piers_in_strip} piers and {strip_soffit} soffit spans in a no-soffit stretch"));
    }

    // (6) in the no-soffit stretches the deck's sides and ends go down to the ground: no open air under it.
    let fill = tris(&parts.fill);
    let (mut edges, mut open, mut open_worst) = (0usize, 0usize, 0.0f64);
    for &(a, c, _, _) in spans.iter().filter(|x| x.2) {
        for (pa, pc) in [(a.left, c.left), (a.right, c.right)] {
            for k in [0.0, 0.5, 1.0] {
                let p = [pa[0] + (pc[0] - pa[0]) * k, pa[1] + (pc[1] - pa[1]) * k];
                let top = a.top + (c.top - a.top) * k;
                let Some(g) = ground(p[0], p[1]) else { continue };
                // the lowest point of the fill's faces on this edge here.
                let low = fill.iter().filter_map(|t| {
                    let on_edge = t.iter().filter(|v| dist_to_ring([v[0], v[2]], &[pa, pc]) < 1e-6).count() == 3;
                    on_edge.then(|| t.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min))
                }).fold(f64::INFINITY, f64::min);
                edges += 1;
                if g < top && low > g + 0.05 {
                    open += 1;
                    open_worst = open_worst.max(low - g);
                }
            }
        }
    }
    println!("(6) closed stretches: {edges} edge points of {strip_spans} spans, {open} with the side ending over 5 cm above the ground (worst {open_worst:.2} m)");
    if open > 0 || edges == 0 {
        not_met.push(format!("{open} of {edges} edge points of the closed stretches have open air under the deck's side (worst {open_worst:.2} m)"));
    }

    // (7) no building of the city stands in the bridge.
    let city_data = eo_data::City::load(&paths).unwrap();
    let mut solids: Vec<Solid> = vec![];
    for &(a, c, strip, _) in &spans {
        let ring = vec![a.left, a.right, c.right, c.left];
        let low = if strip { ring.iter().filter_map(|p| ground(p[0], p[1])).fold(a.top.min(c.top), f64::min) } else { a.top.min(c.top) - depth };
        solids.push(Solid { what: format!("deck and barriers at station {:.0}{}", a.s, if strip { " (closed fill)" } else { "" }), ring, y0: low, y1: a.top.max(c.top) + bh });
    }
    for w in &parts.pier_walls {
        solids.push(Solid { what: format!("pier at station {:.0}", w.s), ring: w.ring.to_vec(), y0: w.bottom, y1: w.top });
    }
    for g in arch_bridge::guards(b, &ground) {
        solids.push(Solid { what: g.name.clone(), ring: g.ring.clone(), y0: g.bottom, y1: g.top });
    }
    let mut struck: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut pier_struck: Vec<String> = vec![];
    let boxes: Vec<[f64; 4]> = solids.iter().map(|s| bounds(&s.ring)).collect();
    for bld in &city_data.buildings {
        let ring: Vec<P2> = bld.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        let bb = bounds(&ring);
        let gs: Vec<f64> = ring.iter().filter_map(|p| ground(p[0], p[1])).collect();
        if gs.is_empty() {
            continue;
        }
        let (y0, y1) = (gs.iter().copied().fold(f64::INFINITY, f64::min), gs.iter().copied().fold(f64::NEG_INFINITY, f64::max) + bld.height as f64);
        for (s, sb) in solids.iter().zip(&boxes) {
            if bb[0] > sb[2] || bb[2] < sb[0] || bb[1] > sb[3] || bb[3] < sb[1] || !rings_overlap(&ring, &s.ring) {
                continue;
            }
            if s.what.starts_with("pier") {
                pier_struck.push(format!("{} under the {}", bld.id, s.what));
            }
            if y1 > s.y0 && y0 < s.y1 {
                struck.entry(bld.id.clone()).or_default().push(format!("{} ({:.1} to {:.1} m against the building's {:.1} to {:.1} m)", s.what, s.y0, s.y1, y0, y1));
            }
        }
    }
    println!("(7) buildings: {} tested against {} solids of the bridge (deck spans with their barriers, piers, towers, base pieces); {} intersect one", city_data.buildings.len(), solids.len(), struck.len());
    for (id, what) in &struck {
        println!("      {id}: {} solids, the first: {}", what.len(), what[0]);
    }
    // This bar is NOT MET, and the test does not pretend otherwise: it holds the list to the
    // four records it is today, so one more building in the bridge, or one fewer, fails here.
    // Three stand beside the Bradfield Highway in the northern closed stretch, where no outline
    // gives the deck a width and the fill goes down to the ground; the fourth (152762463, in
    // The Rocks) is taller on the estimated ground than the inferred soffit over it.
    // The bar itself fails in eo-net's city_bridge_not_met_sydney_process.
    println!("NOT MET (held to this list here; the bar fails in eo-net's city_bridge_not_met_sydney_process): {} buildings stand in the bridge: {:?}", struck.len(), struck.keys().collect::<Vec<_>>());
    assert_eq!(struck.keys().map(String::as_str).collect::<Vec<_>>(), BUILDINGS_IN_THE_BRIDGE, "the buildings that stand in the bridge are not the recorded four");
    println!("(8) piers: {} walls, {} over a building's outline {pier_struck:?}", parts.pier_walls.len(), pier_struck.len());
    if !pier_struck.is_empty() {
        not_met.push(format!("{} piers stand inside a building outline", pier_struck.len()));
    }

    // (9) the soffit is above the sea over every water point.
    let oracle = eo_water::shoreline::Oracle::citywide(&eo_water::load_boundary(&paths).unwrap()).expect("the city has a shoreline");
    let sea = eo_water::shoreline::SEA_LEVEL_Y;
    let (mut wet, mut drowned, mut lowest) = (0usize, 0usize, f64::INFINITY);
    for &(a, c, strip, _) in &spans {
        for p in [a.left, a.right, a.p, c.left, c.right, c.p] {
            if oracle.is_water(p[0], p[1]) {
                wet += 1;
                let under = if strip { a.top.min(c.top) } else { a.top.min(c.top) - depth };
                lowest = lowest.min(under);
                drowned += usize::from(under <= sea || strip);
            }
        }
    }
    println!("(9) water: {wet} deck points over water, the lowest soffit there {lowest:.2} m against the sea at {sea} m; {drowned} at or under it or in a closed stretch");
    if drowned > 0 || wet == 0 {
        not_met.push(format!("{drowned} of {wet} deck points over water are not clear of the sea"));
    }

    // (10) as built: nothing of a held part, and every tower triangle stands over its base.
    assert!(b.deck_held() && b.arch_held(), "the file no longer holds the deck and the arch: bar (10) is to be read again");
    let built = Parts::build(b, &plan, &ground, &table, true).as_built(b, &ground);
    for (name, m) in [("deck top", &built.deck_top), ("soffit", &built.soffit), ("sides", &built.sides), ("fill", &built.fill), ("barriers", &built.barriers), ("lines", &built.paint), ("piers", &built.piers), ("arch", &built.arch)] {
        assert_eq!(m.triangles(), 0, "held, yet the {name} is built");
    }
    assert!(built.pier_walls.is_empty(), "held, yet a pier wall is built");
    assert!(arch_bridge::floor(b, &ground, &table).unwrap().is_none() && city_set::deck_floor(&paths, &ground, &ca).unwrap().is_none(), "the held deck is a floor of the collision world");
    assert_eq!(l.draws.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), ["stone", "far"], "a held part is drawn");
    let pieces = arch_bridge::base_pieces(b, &ground);
    assert_eq!(pieces.len(), b.pylons.bases.len(), "a base is not one whole piece");
    let guards = arch_bridge::guards(b, &ground);
    assert_eq!(guards.len(), b.pylons.towers.len() + pieces.len(), "the collision world's pylon walls are not the towers and the whole bases");
    let (mut tower_tris, mut unsupported) = (0usize, 0usize);
    for t in &b.pylons.towers {
        let base = b.pylons.bases.iter().find(|x| x.of == t.of).expect("a tower with no base");
        let piece = pieces.iter().find(|p| p.0 == format!("bridge:base:{}:whole", base.id)).expect("the base's whole piece");
        assert!((piece.3 - t.bottom).abs() < 1e-9, "tower {}: its bottom {} is not its base's top {}", t.id, t.bottom, piece.3);
        assert!(piece.2 < t.bottom, "tower {}: its base has no height under it", t.id);
        let ring = pairs(&t.ring);
        for tri in tris(&built.towers).iter().filter(|x| x.iter().all(|v| inside([v[0], v[2]], &ring) || dist_to_ring([v[0], v[2]], &ring) < 1e-9)) {
            tower_tris += 1;
            unsupported += usize::from(!tri.iter().all(|v| inside([v[0], v[2]], &piece.1) || dist_to_ring([v[0], v[2]], &piece.1) < 1e-9));
        }
    }
    println!("(10) as built: no deck, pier, line or arch drawn or collided; {} base pieces (whole mapped rings), {} pylon walls; {tower_tris} tower triangles, {unsupported} with a corner outside their base's ring", pieces.len(), guards.len());
    assert!(tower_tris > 0, "no tower triangle: the bar tested nothing");
    if unsupported > 0 {
        not_met.push(format!("{unsupported} of {tower_tris} tower triangles have a corner over no base"));
    }

    println!("\n{} bars not met", not_met.len());
    for n in &not_met {
        println!("NOT MET: {n}");
    }
    assert!(not_met.is_empty(), "{} bars not met:\n{}", not_met.len(), not_met.join("\n"));
}

/// Whether the file holds the bridge's deck (read on its own, before the parts are built).
fn lifted_held(paths: &eo_data::DataPaths, ground: &dyn Fn(f64, f64) -> Option<f64>) -> bool {
    city_set::load(paths).unwrap().bridge_on(ground).unwrap().unwrap().deck_held()
}
