//! Flush runs (`StreetOptions::flush_highways`, pedestrian streets) on a
//! small synthetic city over flat ground: a kerbless paved strip at kerb-top
//! level with no carriageway, kerb or paint inside it, no crosswalk, limit
//! line or crossing ramp on its legs, the kerbed legs' junction paint as it
//! is without the flush legs, a ramp down to every junction with a kerbed
//! leg within the table's ramp slope, paving under every step along it, and
//! without the declaration exactly the street drawn without its segments.
//!
//! The city (each junction 150 m or more from the next):
//!   N1 (0, 0)       a kerbed T (three tertiary legs, paint earned) and a flush fourth leg
//!   N2 (450, 0)     a kerbed street running straight through the vertex a flush leg ends at
//!                   (two runs end to end: no junction without the flush leg)
//!   N3 (0, -400)    a kerbed street through, a flush leg each side (the mall crossing a street)
//!   N4 (0, -550)    three flush legs and no kerbed one
//!   N5 (450, -300)  a kerbed corner (two legs at 90 degrees) and a flush leg
//!   dead ends       the flush legs' far ends (F3b at (0, -250), F4, F5, F1, F2, F6)
//!
//!   cargo test --release -p eo-street --test flush_streets -- --nocapture

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use eo_data::{ElevationGrid, ElevationMeta};
use eo_street::city::Segment;
use eo_street::plan::Entry;
use eo_street::{BuildingIndex, Layer, StreetCity, StreetOptions, StreetWorld, Terrain, TileMesh};

const FLUSH: &str = "pedestrian";

fn grid() -> ElevationGrid {
    let (cell, origin, cells) = (8.0, -800.0, 200usize);
    let nodata = -32768;
    ElevationGrid {
        meta: ElevationMeta { version: "synthetic".into(), origin_x: origin, origin_z: origin, cell_size: cell, width: cells, height: cells, nodata, vertical_datum: None, msl_above_datum_m: None },
        lidar: vec![0.0; cells * cells],
        topobathy: vec![nodata as i16; cells * cells],
        datum_to_game_y: eo_data::NAVD88_TO_GAME_Y,
        height_scale: 1.0,
    }
}

fn seg(id: &str, highway: &str, width: f64, walk: f64, points: &[[f64; 2]]) -> Segment {
    Segment {
        key: Some(format!("syn-street-{id}:0")),
        id: format!("syn-seg-{id}"),
        street_name: format!("Way {id}"),
        street_id: Some(format!("syn-street-{id}")),
        highway: highway.into(),
        width,
        lanes: Some(2.0),
        oneway: "both".into(),
        sidewalk_w: Some(walk),
        sidewalk_left: Some(walk),
        sidewalk_right: Some(walk),
        points: points.to_vec(),
        separated: false,
        lane_layout: None,
        parking: [0.0; 2],
        cycle: [0.0; 2],
        cycle_kerbside: [false; 2],
        cycle_buffer: [0.0; 2],
        shoulder: [0.0; 2],
        median: 0.0,
        street_type: None,
        maxspeed_kmh: None,
        maxspeed: String::new(),
        right_of_way: None,
        pedestrian_eligible: true,
    }
}

/// The kerbed segments, then the flush ones (last, so the kerbed segments'
/// indices are the same with and without them).
fn kerbed() -> Vec<Segment> {
    vec![
        // N1: a T of tertiary streets.
        seg("v1", "tertiary", 12.0, 3.0, &[[-150.0, 0.0], [0.0, 0.0]]),
        seg("v2", "tertiary", 12.0, 3.0, &[[0.0, 0.0], [150.0, 0.0]]),
        seg("c1", "tertiary", 12.0, 3.0, &[[0.0, 0.0], [0.0, -150.0]]),
        // N2: one street in two runs, end to end.
        seg("w1", "tertiary", 12.0, 3.0, &[[300.0, 0.0], [450.0, 0.0]]),
        seg("w2", "tertiary", 12.0, 3.0, &[[450.0, 0.0], [600.0, 0.0]]),
        // N3: a residential street through.
        seg("x1", "residential", 10.0, 2.5, &[[-150.0, -400.0], [0.0, -400.0]]),
        seg("x2", "residential", 10.0, 2.5, &[[0.0, -400.0], [150.0, -400.0]]),
        // N5: a corner.
        seg("y1", "residential", 10.0, 2.5, &[[300.0, -300.0], [450.0, -300.0]]),
        seg("y2", "residential", 10.0, 2.5, &[[450.0, -300.0], [450.0, -450.0]]),
    ]
}

fn flush() -> Vec<Segment> {
    vec![
        seg("f1", FLUSH, 10.0, 0.0, &[[0.0, 0.0], [0.0, 150.0]]),
        seg("f2", FLUSH, 8.0, 0.0, &[[450.0, 0.0], [450.0, 150.0]]),
        seg("f3a", FLUSH, 20.0, 0.0, &[[0.0, -400.0], [0.0, -550.0]]),
        seg("f3b", FLUSH, 20.0, 0.0, &[[0.0, -400.0], [0.0, -250.0]]),
        seg("f4", FLUSH, 9.0, 0.0, &[[0.0, -550.0], [-150.0, -550.0]]),
        seg("f5", FLUSH, 9.0, 0.0, &[[0.0, -550.0], [150.0, -550.0]]),
        seg("f6", FLUSH, 10.0, 0.0, &[[450.0, -300.0], [600.0, -300.0]]),
    ]
}

fn world(segments: Vec<Segment>, flush_classes: &[&str]) -> StreetWorld {
    let mut o = StreetOptions::load().unwrap();
    for c in flush_classes {
        o.flush_highways.insert(c.to_string());
        o.unmarked_highways.insert(c.to_string());
    }
    let city = StreetCity { segments, intersections: vec![], crossings: vec![], crossing_nodes: vec![], continental: vec![] };
    let lift = o.open_ground_lift;
    StreetWorld::build(o, city, Terrain { grid: Arc::new(grid()), carpet_lift: lift }, BuildingIndex::new(vec![]))
}

fn all() -> Vec<Segment> {
    [kerbed(), flush()].concat()
}

fn near(w: &StreetWorld) -> Vec<TileMesh> {
    w.tile_keys().into_iter().map(|k| w.tile_mesh(k)).collect()
}

/// Every bit of the plan's runs and nodes and of every near, far and coarse
/// tile mesh (positions, normals, colours, indices, layers, kerb coords).
fn digest(w: &StreetWorld) -> u64 {
    let mut h = DefaultHasher::new();
    for e in &w.plan.entries {
        (&e.id, &e.pieces, e.trim_start.to_bits(), e.trim_end.to_bits(), e.approach_start, e.approach_end, e.marking_trim_start.to_bits(), e.marking_trim_end.to_bits()).hash(&mut h);
    }
    for n in &w.plan.nodes {
        (n.position[0].to_bits(), n.position[1].to_bits(), n.approaches.len(), n.earns_paint, n.paths.len()).hash(&mut h);
    }
    for k in w.tile_keys() {
        k.hash(&mut h);
        for m in [w.tile_mesh(k), w.far_tile_mesh(k), w.coarse_tile_mesh(k)] {
            for p in &m.positions {
                p.map(f32::to_bits).hash(&mut h);
            }
            for p in &m.normals {
                p.map(f32::to_bits).hash(&mut h);
            }
            m.indices.hash(&mut h);
            m.colors.hash(&mut h);
            m.layers.iter().map(|l| *l as u8).collect::<Vec<u8>>().hash(&mut h);
            m.kerb.iter().map(|v| v.to_bits()).collect::<Vec<u32>>().hash(&mut h);
        }
    }
    h.finish()
}

/// (arc length, signed lateral offset) of (x, z) on run `e`'s centreline,
/// the nearest piece's.
fn project(e: &Entry, x: f64, z: f64) -> (f64, f64) {
    let mut best = (f64::INFINITY, 0.0, 0.0);
    for i in 0..e.points.len() - 1 {
        let (a, b) = (e.points[i], e.points[i + 1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dz);
        let t = (((x - a[0]) * dx + (z - a[1]) * dz) / (len * len)).clamp(0.0, 1.0);
        let (px, pz) = (a[0] + dx * t, a[1] + dz * t);
        let d = (x - px).hypot(z - pz);
        if d < best.0 {
            // +lateral on the +n side (perpCCW of the direction: (-dz, dx)).
            let side = if (x - px) * -dz + (z - pz) * dx >= 0.0 { 1.0 } else { -1.0 };
            best = (d, e.cum[i] + len * t, side * d);
        }
    }
    (best.1, best.2)
}

fn point_at(e: &Entry, s: f64, lat: f64) -> [f64; 2] {
    let f = e.frame(s, false);
    [f.x + f.nx * lat, f.z + f.nz * lat]
}

/// What a kerbed approach paints at its node (as `emit_approach_paint`
/// decides): (crosswalk, its stripe count, limit line).
fn approach_paint(w: &StreetWorld, ni: usize, ai: usize) -> (bool, usize, bool) {
    let o = &w.o;
    let node = &w.plan.nodes[ni];
    let app = &node.approaches[ai];
    let e = &w.plan.entries[app.entry];
    if !node.earns_paint {
        return (false, 0, false);
    }
    let available = app.run_length - if app.at_start { e.trim_end } else { e.trim_start };
    let band1 = app.trim + o.crosswalk_clearance + node.band_depth;
    let cross = app.crossing_painted && band1 + 0.4 <= available;
    let stripes = if cross { eo_street::paint::crossing_stripes(app.half, o).stripes.len() } else { 0 };
    let limit = app.flows_toward && band1 + o.stop_bar_clearance + o.stop_bar_depth + 0.2 <= available;
    (cross, stripes, limit)
}

/// Every kerbed approach's paint by (run id, which end): absent ends (no
/// junction there) paint nothing.
fn kerbed_paint(w: &StreetWorld) -> std::collections::BTreeMap<(String, bool), (bool, usize, bool)> {
    let mut out = std::collections::BTreeMap::new();
    for (ni, n) in w.plan.nodes.iter().enumerate() {
        for (ai, a) in n.approaches.iter().enumerate() {
            if !a.flush {
                out.insert((w.plan.entries[a.entry].id.clone(), a.at_start), approach_paint(w, ni, ai));
            }
        }
    }
    out
}

#[test]
fn without_the_declaration_the_street_is_drawn_as_without_its_flush_segments() {
    let none = world(kerbed(), &[]);
    let undeclared = world(all(), &[]);
    assert!(undeclared.plan.entries.iter().all(|e| !e.flush));
    assert_eq!(digest(&none), digest(&undeclared), "a contract's pedestrian segments, undeclared, change nothing");
    // the declaration of a class the city has no segment of changes nothing either.
    assert_eq!(digest(&none), digest(&world(kerbed(), &[FLUSH])));
    // and one that is declared does.
    let on = world(all(), &[FLUSH]);
    assert_ne!(digest(&none), digest(&on));
    assert_eq!(digest(&on), digest(&world(all(), &[FLUSH])), "the same street twice");
    println!("digests: kerbed alone {:016x}, undeclared {:016x}, flush {:016x}", digest(&none), digest(&undeclared), digest(&on));
}

#[test]
fn flush_streets_are_kerbless_paved_strips_with_no_junction_paint_and_a_step_free_join() {
    let on = world(all(), &[FLUSH]);
    let off = world(kerbed(), &[]);
    let o = &on.o;
    let flush_runs: Vec<usize> = (0..on.plan.entries.len()).filter(|&i| on.plan.entries[i].flush).collect();
    assert_eq!(flush_runs.len(), flush().len(), "each flush segment is one run");
    for &fi in &flush_runs {
        let e = &on.plan.entries[fi];
        assert_eq!(e.walks, [0.0, 0.0], "a flush run has no footways of its own");
        assert!(on.lines[fi].is_empty(), "no lane paint on a flush run");
    }
    // the junctions: N1..N5, as described above.
    let node_at = |x: f64, z: f64| on.plan.nodes.iter().position(|n| (n.position[0] - x).hypot(n.position[1] - z) < 0.5);
    let legs = |ni: usize| {
        let n = &on.plan.nodes[ni];
        (n.approaches.iter().filter(|a| !a.flush).count(), n.approaches.iter().filter(|a| a.flush).count())
    };
    let n1 = node_at(0.0, 0.0).expect("N1");
    let n2 = node_at(450.0, 0.0).expect("N2: the continuation became a junction");
    let n3 = node_at(0.0, -400.0).expect("N3");
    let n4 = node_at(0.0, -550.0).expect("N4");
    let n5 = node_at(450.0, -300.0).expect("N5");
    assert_eq!([legs(n1), legs(n2), legs(n3), legs(n4), legs(n5)], [(3, 1), (2, 1), (2, 2), (0, 3), (2, 1)]);
    assert!(on.plan.nodes[n1].earns_paint, "the kerbed T keeps its paint");
    for ni in [n2, n3, n4, n5] {
        assert!(!on.plan.nodes[ni].earns_paint, "node {ni}: fewer than three kerbed legs, no paint");
    }

    // --- bar 1: no carriageway, kerb face or marking inside a flush half. ---
    let ms = near(&on);
    let mut inside = [0usize; 3];
    for m in &ms {
        for (t, l) in m.indices.chunks_exact(3).zip(&m.layers) {
            let k = match l {
                Layer::Carriageway => 0,
                Layer::CurbFace => 1,
                Layer::Marking => 2,
                _ => continue,
            };
            let c = t.iter().fold([0.0f64; 2], |a, &i| {
                let p = m.positions[i as usize];
                [a[0] + p[0] as f64 / 3.0, a[1] + p[2] as f64 / 3.0]
            });
            for &fi in &flush_runs {
                let e = &on.plan.entries[fi];
                let (s, lat) = project(e, c[0], c[1]);
                if s > e.s0() + 0.05 && s < e.s1() - 0.05 && lat.abs() < e.half - 0.05 {
                    inside[k] += 1;
                }
            }
        }
    }
    println!("bar 1: carriageway, kerb face, marking triangles inside a flush half: {inside:?}");
    assert_eq!(inside, [0, 0, 0]);
    // and no marking anywhere over a flush run's corridor out to its node.
    let mut marks_on_flush = 0;
    for m in &ms {
        for (t, l) in m.indices.chunks_exact(3).zip(&m.layers) {
            if *l != Layer::Marking {
                continue;
            }
            let c = t.iter().fold([0.0f64; 2], |a, &i| {
                let p = m.positions[i as usize];
                [a[0] + p[0] as f64 / 3.0, a[1] + p[2] as f64 / 3.0]
            });
            for &fi in &flush_runs {
                let e = &on.plan.entries[fi];
                let (s, lat) = project(e, c[0], c[1]);
                if s > 0.0 && s < e.length && lat.abs() < e.half {
                    marks_on_flush += 1;
                }
            }
        }
    }
    // --- bars 2 and 3: no crosswalk, limit line or crossing ramp on a flush leg. ---
    let mut painted_flush_legs = 0;
    let mut ramped_flush_legs = 0;
    for n in &on.plan.nodes {
        for a in n.approaches.iter().filter(|a| a.flush) {
            painted_flush_legs += a.crossing_painted as usize;
            ramped_flush_legs += a.crossing_ramps.iter().filter(|r| **r).count();
        }
    }
    for &fi in &flush_runs {
        ramped_flush_legs += on.plan.entries[fi].kerb_ramps.iter().map(Vec::len).sum::<usize>();
    }
    println!("bar 2: marking triangles over a flush corridor {marks_on_flush}, flush legs marked for a crosswalk {painted_flush_legs}");
    println!("bar 3: crossing-ramp windows on flush legs {ramped_flush_legs}");
    assert_eq!((marks_on_flush, painted_flush_legs, ramped_flush_legs), (0, 0, 0));

    // --- bar 4: the kerbed legs' paint is the paint without the flush legs. ---
    let (pa, pb) = (kerbed_paint(&on), kerbed_paint(&off));
    let mut differ = 0;
    for key in pa.keys().chain(pb.keys()) {
        let none = (false, 0, false);
        let (x, y) = (pa.get(key).copied().unwrap_or(none), pb.get(key).copied().unwrap_or(none));
        if x != y {
            println!("  kerbed leg {key:?}: with flush legs {x:?}, without {y:?}");
            differ += 1;
        }
    }
    let painted: usize = pa.values().filter(|p| p.0 || p.2).count();
    println!("bar 4: kerbed legs whose crosswalk or limit line differs from the street without flush legs: {differ} (of {} kerbed legs at junctions, {painted} painted)", pa.len().max(pb.len()));
    assert!(painted >= 3, "the T still paints its legs");
    assert_eq!(differ, 0);

    // --- bars 5 and 6: the join, over a box round each flush end at a
    // junction with a kerbed leg: from 1 m before its ramp to the node, out
    // to 1.5 m past each edge.
    //   bar 5: no open edge: no edge of a paving triangle (carriageway, kerb
    //          top, footway, ramp) in the box that no other triangle shares
    //          (every edge is closed by paving, a kerb face or a bank), and
    //          no hole (unpaved sample) within 1 m of the strip's edge or in
    //          its mouth;
    //   bar 6: samples every 0.25 m: no step over the walk's 0.182 m between
    //          neighbouring samples on paving (a verge bank is graded ground,
    //          its slope the table's verge grade, and is left out), no kerb
    //          face standing over 0.182 m above the walk in front of it, and
    //          along the centreline no slope over the ramp's design slope
    //          curbFaceHeight / rampRun.
    let design = o.curb_face_height / o.ramp_run;
    let paving = |l: Layer| matches!(l, Layer::Carriageway | Layer::CurbTop | Layer::Sidewalk | Layer::Ramp);
    let q = |p: [f32; 3]| [(p[0] as f64 * 1e3).round() as i64, (p[1] as f64 * 1e3).round() as i64, (p[2] as f64 * 1e3).round() as i64];
    let mut edge_uses: std::collections::HashMap<([i64; 3], [i64; 3]), usize> = std::collections::HashMap::new();
    let mut paving_edges: Vec<([i64; 3], [i64; 3], [f64; 2])> = vec![];
    let mut faces: Vec<([f64; 2], [f64; 2], f64)> = vec![];
    for m in &ms {
        for (t, l) in m.indices.chunks_exact(3).zip(&m.layers) {
            let v: Vec<[f32; 3]> = t.iter().map(|&i| m.positions[i as usize]).collect();
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let (ka, kb) = (q(v[a]), q(v[b]));
                let key = if ka <= kb { (ka, kb) } else { (kb, ka) };
                *edge_uses.entry(key).or_insert(0) += 1;
                if paving(*l) {
                    paving_edges.push((key.0, key.1, [(v[a][0] + v[b][0]) as f64 / 2.0, (v[a][2] + v[b][2]) as f64 / 2.0]));
                }
            }
            if *l == Layer::CurbFace {
                let c = [v.iter().map(|p| p[0] as f64).sum::<f64>() / 3.0, v.iter().map(|p| p[2] as f64).sum::<f64>() / 3.0];
                let n = m.normals[t[0] as usize];
                faces.push((c, [n[0] as f64, n[2] as f64], v.iter().map(|p| p[1] as f64).fold(f64::MIN, f64::max)));
            }
        }
    }
    let (mut holes, mut open, mut steps, mut tall, mut worst_step, mut worst_slope, mut samples) = (0, 0, 0, 0, 0.0f64, 0.0f64, 0);
    for &fi in &flush_runs {
        let e = &on.plan.entries[fi];
        let ramps = eo_street::mesh::flush_ramp_ends(&on.plan, fi);
        for (k, at_start) in [(0usize, true), (1, false)] {
            if !ramps[k] {
                continue;
            }
            assert!(if at_start { e.approach_start } else { e.approach_end }.is_some());
            // distance from the node along the run (d), lateral (lat).
            let to_s = |d: f64| if at_start { d } else { e.length - d };
            let trim = if at_start { e.trim_start } else { e.trim_end };
            let far = trim + o.ramp_run + 1.0;
            let lat_max = e.half + 1.5;
            let in_box = |x: f64, z: f64| {
                let (s, lat) = project(e, x, z);
                let d = if at_start { s } else { e.length - s };
                d > 0.05 && d <= far && lat.abs() <= lat_max
            };
            for (a, b, mid) in &paving_edges {
                if in_box(mid[0], mid[1]) && edge_uses[&(*a, *b)] < 2 {
                    open += 1;
                    let (s, lat) = project(e, mid[0], mid[1]);
                    println!("  open edge: run {} end {k} at s {s:.2} lat {lat:.2}", e.id);
                }
            }
            for (c, n, top) in &faces {
                if !in_box(c[0], c[1]) {
                    continue;
                }
                let p = [c[0] + n[0] * 0.15, c[1] + n[1] * 0.15];
                let front = on.paved_at(p[0], p[1]).unwrap_or_else(|| on.carpet_y(p[0], p[1]));
                if top - front > 0.182 {
                    tall += 1;
                    let (s, lat) = project(e, c[0], c[1]);
                    println!("  face {:.3} m over the walk: run {} end {k} at s {s:.2} lat {lat:.2}", top - front, e.id);
                }
            }
            let n_d = (far / 0.25).round() as i64;
            let n_l = (lat_max / 0.25).round() as i64;
            let mut grid: Vec<Vec<Option<(f64, Layer)>>> = vec![];
            for i in 0..=n_d {
                let d = i as f64 * 0.25;
                let mut row = vec![];
                for j in -n_l..=n_l {
                    let lat = j as f64 * 0.25;
                    let p = point_at(e, to_s(d), lat);
                    let h = on.paved_at(p[0], p[1]).zip(on.paved_layer_at(p[0], p[1]));
                    samples += 1;
                    if h.is_none() && ((lat.abs() <= e.half + 1.0 && d >= trim - 0.01) || (lat.abs() < e.half && d > 0.3)) {
                        holes += 1;
                        println!("  hole: run {} end {k} d {d:.2} lat {lat:.2}", e.id);
                    }
                    row.push(h);
                }
                grid.push(row);
            }
            for i in 0..grid.len() {
                for j in 0..grid[i].len() {
                    for (ii, jj) in [(i + 1, j), (i, j + 1)] {
                        if ii >= grid.len() || jj >= grid[i].len() {
                            continue;
                        }
                        if let (Some((a, la)), Some((b, lb))) = (grid[i][j], grid[ii][jj]) {
                            if !paving(la) || !paving(lb) {
                                continue;
                            }
                            let dh = (a - b).abs();
                            worst_step = worst_step.max(dh);
                            if dh > 0.182 {
                                steps += 1;
                                println!("  step {dh:.3} m: run {} end {k} at d {:.2} lat {:.2}", e.id, i as f64 * 0.25, (j as i64 - n_l) as f64 * 0.25);
                            }
                        }
                    }
                }
            }
            // the centreline, every 0.1 m from the strip to the node.
            let mut prev: Option<f64> = None;
            let mut d = far;
            while d > 0.3 {
                let p = point_at(e, to_s(d), 0.0);
                let h = on.paved_at(p[0], p[1]);
                if let (Some(a), Some(b)) = (prev, h) {
                    worst_slope = worst_slope.max((a - b).abs() / 0.1);
                }
                prev = h;
                d -= 0.1;
            }
        }
    }
    // and a dead end is closed across its end.
    for &fi in &flush_runs {
        let e = &on.plan.entries[fi];
        for (k, app) in [(0usize, e.approach_start), (1, e.approach_end)] {
            if app.is_some() {
                continue;
            }
            for (a, b, mid) in &paving_edges {
                let (s, lat) = project(e, mid[0], mid[1]);
                let d = if k == 0 { s } else { e.length - s };
                if d < 0.3 && lat.abs() <= e.half + 0.5 && edge_uses[&(*a, *b)] < 2 {
                    open += 1;
                    println!("  open edge at a dead end: run {} end {k} at s {s:.2} lat {lat:.2}", e.id);
                }
            }
        }
    }
    // and the node of flush legs alone is closed round its edge.
    {
        let n = &on.plan.nodes[n4];
        let r = n.approaches.iter().map(|a| a.trim.hypot(a.half)).fold(0.0, f64::max) + 0.5;
        for (a, b, mid) in &paving_edges {
            if (mid[0] - n.position[0]).hypot(mid[1] - n.position[1]) <= r && edge_uses[&(*a, *b)] < 2 {
                open += 1;
                println!("  open edge at the flush node: ({:.2}, {:.2})", mid[0], mid[1]);
            }
        }
    }
    println!("bar 5: open paving edges at the joins, the dead ends and the flush node {open}; holes within 1 m of a flush edge at its join, or in its mouth {holes} ({samples} samples)");
    println!("bar 6: steps over 0.182 m between paving samples at the joins {steps} (worst {worst_step:.3} m); kerb faces over 0.182 m above the walk {tall}; worst slope along the centreline {worst_slope:.4} against the ramp's design slope {design:.4}");
    assert_eq!((open, holes), (0, 0));
    assert_eq!((steps, tall), (0, 0));
    assert!(worst_slope <= design + 1e-3, "the walk from the strip to the pad climbs {worst_slope:.4}, over {design:.4}");

    // --- bar 7: paving under every 0.5 m along each flush centreline and at its nodes. ---
    let mut unpaved = 0;
    let mut layers = std::collections::BTreeMap::new();
    for &fi in &flush_runs {
        let e = &on.plan.entries[fi];
        let mut s = 0.0;
        while s <= e.length + 1e-9 {
            let p = point_at(e, s.min(e.length), 0.0);
            match on.paved_layer_at(p[0], p[1]) {
                None => {
                    unpaved += 1;
                    println!("  unpaved: run {} s {s:.2}", e.id);
                }
                Some(l) => *layers.entry(format!("{l:?}")).or_insert(0usize) += 1,
            }
            s += 0.5;
        }
        // the strip's own level, between its ramps: the kerb top.
        let mid = point_at(e, (e.s0() + e.s1()) / 2.0, 0.0);
        let want = o.curb_top_y(on.ground(mid[0], mid[1]) + o.road_lift);
        assert!((on.paved_at(mid[0], mid[1]).unwrap() - want).abs() < 1e-4, "run {}: the strip at kerb-top level", e.id);
    }
    for n in &on.plan.nodes {
        if on.paved_at(n.position[0], n.position[1]).is_none() {
            unpaved += 1;
        }
    }
    println!("bar 7: unpaved samples along flush centrelines and at their nodes: {unpaved}; top layers {layers:?}");
    assert_eq!(unpaved, 0);

    // the all-flush node is flat paving at kerb-top level; a dead end ends level.
    let p4 = on.plan.nodes[n4].position;
    assert_eq!(on.paved_layer_at(p4[0], p4[1]), Some(Layer::Sidewalk));
    let want4 = o.curb_top_y(on.ground(p4[0], p4[1]) + o.road_lift);
    assert!((on.paved_at(p4[0], p4[1]).unwrap() - want4).abs() < 1e-4);
    let dead = on.plan.entries.iter().find(|e| e.id == "syn-seg-f3b").unwrap();
    let tip = point_at(dead, dead.length - 0.1, 0.0);
    assert!((on.paved_at(tip[0], tip[1]).unwrap() - o.curb_top_y(on.ground(tip[0], tip[1]) + o.road_lift)).abs() < 1e-4, "the dead end is level to its tip");
    // the corridor queries: a flush run is no carriageway.
    let f1 = on.plan.entries.iter().position(|e| e.id == "syn-seg-f1").unwrap();
    let q = point_at(&on.plan.entries[f1], 80.0, 0.0);
    assert!(!on.on_other_carriageway(q[0], q[1], usize::MAX));
}
