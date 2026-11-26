//! THIS TEST FAILS TODAY, and is meant to: it holds the bars Sydney's
//! harbour bridge (`eo_landmarks::arch_bridge`, behind `--city-landmarks`)
//! does NOT meet, as they are written, so the suite is not green on them.
//!
//! The landmarks file HOLDS the bridge's deck and arch (`bridge.held`,
//! final review of stage 6): none of either is built, drawn or collided,
//! and these failing bars are why. This test measures the whole form the
//! file describes (`Parts::build`, which still builds it), not what the
//! engine builds (`Parts::as_built`).
//! Nothing here is a tolerance to tune: each bar goes green when the
//! landmarks file (or the generator) is changed so that the bridge meets
//! it, and the test then needs no edit.
//!
//! The bars, each with its denominator printed:
//!
//! 1. Under every span of the deck that has a soffit, over every drawn
//!    carriageway (the street as built, over its whole paved width, not
//!    its centreline), the soffit is at least the file's clearance of the
//!    nearest crossing above the street's surface. The file's profile
//!    gives that clearance where a street's centreline crosses the deck's
//!    centreline and nowhere else; the deck is 43 to 72 m wide and its
//!    ends are ramps.
//! 2. Each end of the deck is at the drawn street's surface at the file's
//!    touch-down point, within the table's kerb height + 3 cm. (The
//!    passing test `city_bridge_sydney_process` reads the north end
//!    against the nearest paved carriageway instead; this is the bar as
//!    written.)
//! 3. No building of the city stands in the bridge. (`eo-landmarks`'s
//!    `city_bridge_sydney_process` holds the list to what it is today so
//!    a change is seen; this is the bar itself.)
//! 4. Nothing of the bridge stands within the table's clearance over any
//!    way it carries, over the way's whole width. (`eo-landmarks`'s test
//!    samples the ways' centrelines.)
//!
//! The street's surface is the engine's: `eo_player::street_ground`, built
//! without the bridge joined to it.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-net --test city_bridge_not_met_sydney_process -- --nocapture

use eo_landmarks::arch_bridge::{self, Line, Parts, Plan, inside};
use eo_landmarks::city_set::{self, BridgeStandards};
use eo_landmarks::geometry::MeshArrays;
use eo_net::landmark_features as features;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

type P2 = [f64; 2];
type Tri = [[f64; 3]; 3];

fn tris(m: &MeshArrays) -> Vec<Tri> {
    let p = |i: u32| [m.positions[3 * i as usize], m.positions[3 * i as usize + 1], m.positions[3 * i as usize + 2]];
    m.indices.chunks_exact(3).map(|t| [p(t[0]), p(t[1]), p(t[2])]).collect()
}

/// Where the vertical line through `q` meets the triangle, if it does (never a vertical triangle).
fn height_in(t: &Tri, q: P2) -> Option<f64> {
    let (a, b, c) = (t[0], t[1], t[2]);
    let (e0, e1, e2) = ([b[0] - a[0], b[2] - a[2]], [c[0] - a[0], c[2] - a[2]], [q[0] - a[0], q[1] - a[2]]);
    let den = e0[0] * e1[1] - e0[1] * e1[0];
    if den.abs() < 1e-12 {
        return None;
    }
    let u = (e2[0] * e1[1] - e2[1] * e1[0]) / den;
    let v = (e0[0] * e2[1] - e0[1] * e2[0]) / den;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| a[1] + (b[1] - a[1]) * u + (c[1] - a[1]) * v)
}

fn segments_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    let o = |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0
}

fn rings_overlap(a: &[P2], b: &[P2]) -> bool {
    if a.iter().any(|p| inside(*p, b)) || b.iter().any(|p| inside(*p, a)) {
        return true;
    }
    (0..a.len()).any(|i| (0..b.len()).any(|j| segments_cross(a[i], a[(i + 1) % a.len()], b[j], b[(j + 1) % b.len()])))
}

fn bounds(r: &[P2]) -> [f64; 4] {
    r.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |m, p| [m[0].min(p[0]), m[1].min(p[1]), m[2].max(p[0]), m[3].max(p[1])])
}

const CELL: f64 = 8.0;

fn cell(x: f64, z: f64) -> (i64, i64) {
    ((x / CELL).floor() as i64, (z / CELL).floor() as i64)
}

/// Triangles by the plan cells their bounds touch.
fn index(list: &[(Tri, &'static str)]) -> HashMap<(i64, i64), Vec<usize>> {
    let mut out: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, (t, _)) in list.iter().enumerate() {
        let (lo, hi) = (cell(t.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min), t.iter().map(|v| v[2]).fold(f64::INFINITY, f64::min)), cell(t.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max), t.iter().map(|v| v[2]).fold(f64::NEG_INFINITY, f64::max)));
        for i in lo.0..=hi.0 {
            for j in lo.1..=hi.1 {
                out.entry((i, j)).or_default().push(k);
            }
        }
    }
    out
}

#[test]
fn the_harbour_bridge_clears_the_streets_under_it_the_buildings_and_the_ways_it_carries() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(eo_data::city::ENV, eo_data::city::SYDNEY);
        std::env::set_var(features::CITY_LANDMARKS_ENV, "1");
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    let ca = eo_data::CaStandards::load(&paths).unwrap();
    let elevation = Arc::new(eo_data::ElevationGrid::load(&paths).unwrap());
    let ground = |x: f64, z: f64| elevation.sample(x, z);
    let file = city_set::load(&paths).unwrap();
    let lifted = file.bridge_on(&ground).unwrap().unwrap(); // in the game's y
    let b = &lifted;
    let table = BridgeStandards::load(&ca).unwrap();
    let plan = Plan::new(b, table.lane_w).unwrap();
    let parts = Parts::build(b, &plan, &ground, &table, true);
    let (depth, bh) = (b.deck.depth.value, b.deck.barrier.height);
    let spans: Vec<_> = plan.spans().zip(&parts.closed).map(|((a, c, _), closed)| (a, c, *closed)).collect();
    assert_eq!(spans.len(), parts.closed.len());
    let city = eo_data::City::load(&paths).unwrap();
    let street = eo_player::street_ground::StreetGround::build(&city, elevation.clone()).unwrap();
    let carriageway_at = |p: P2| street.world.paved_layer_at(p[0], p[1]).filter(|l| format!("{l:?}") == "Carriageway").and_then(|_| street.world.paved_at(p[0], p[1]));
    let mut not_met: Vec<String> = vec![];

    // ---- (1) the soffit over the drawn carriageways.
    assert!(!b.deck.crossings.is_empty(), "the file lists no street under the deck");
    let grid = 0.5; // metres between the samples of a span, along and across
    // by the nearest crossing of the file: [carriageway samples under a soffit, under its clearance], the lowest and where.
    let mut rows: BTreeMap<String, ([usize; 2], f64, String)> = BTreeMap::new();
    let (mut open_spans, mut samples) = (0usize, 0usize);
    for (a, c, _) in spans.iter().filter(|s| !s.2) {
        open_spans += 1;
        let nu = ((a.right[0] - a.left[0]).hypot(a.right[1] - a.left[1]).max((c.right[0] - c.left[0]).hypot(c.right[1] - c.left[1])) / grid).ceil().max(1.0) as usize;
        let nv = ((c.s - a.s) / grid).ceil().max(1.0) as usize;
        for j in 0..=nv {
            let v = j as f64 / nv as f64;
            let (l, r) = ([a.left[0] + (c.left[0] - a.left[0]) * v, a.left[1] + (c.left[1] - a.left[1]) * v], [a.right[0] + (c.right[0] - a.right[0]) * v, a.right[1] + (c.right[1] - a.right[1]) * v]);
            let top = a.top + (c.top - a.top) * v;
            for i in 0..=nu {
                let u = i as f64 / nu as f64;
                let p = [l[0] + (r[0] - l[0]) * u, l[1] + (r[1] - l[1]) * u];
                samples += 1;
                let Some(y) = carriageway_at(p) else { continue };
                let x = b.deck.crossings.iter().min_by(|m, n| (m.at[0] - p[0]).hypot(m.at[1] - p[1]).total_cmp(&(n.at[0] - p[0]).hypot(n.at[1] - p[1]))).unwrap();
                let clear = top - depth - y;
                let row = rows.entry(format!("{} ({}, needs {} m)", x.street, x.segment, x.clearance)).or_insert(([0, 0], f64::INFINITY, String::new()));
                row.0[0] += 1;
                row.0[1] += usize::from(clear < x.clearance);
                if clear < row.1 {
                    row.1 = clear;
                    row.2 = format!("({:.1}, {:.1}), station {:.1}: soffit {:.2} m, street {y:.2} m", p[0], p[1], a.s + (c.s - a.s) * v, top - depth);
                }
            }
        }
    }
    println!("(1) soffit over the drawn carriageways: {open_spans} spans with a soffit of {}, {samples} deck samples {grid} m apart; by the file's nearest crossing [carriageway samples, under the clearance], the lowest:", spans.len());
    let (mut under_soffit, mut low) = (0usize, 0usize);
    for (name, (n, lowest, at)) in &rows {
        println!("      {name}: {n:?}, lowest {lowest:.2} m at {at}");
        under_soffit += n[0];
        low += n[1];
        if n[1] > 0 {
            not_met.push(format!("(1) {name}: {} of {} carriageway samples under the soffit have less than the clearance; the lowest {lowest:.2} m at {at}", n[1], n[0]));
        }
    }
    println!("      {low} of {under_soffit} carriageway samples under a soffit are under the clearance");
    assert!(under_soffit > 0, "no drawn carriageway under any soffit: the bar tested nothing");

    // ---- (2) the touch-downs, as written: the drawn street's surface at the point itself.
    let tolerance = ca.metric("curb-height-sf-standard").unwrap() + 0.03;
    for td in &b.deck.touch_down {
        let drawn = plan.surface_at(td.at).or_else(|| plan.sections.iter().flatten().find(|s| (s.p[0] - td.at[0]).hypot(s.p[1] - td.at[1]) < 0.01).map(|s| s.top));
        let surface = street.world.surface_at(td.at[0], td.at[1], None);
        let paved = street.world.paved_at(td.at[0], td.at[1]).is_some();
        println!("(2) touch-down, the deck's {} at ({:.1}, {:.1}): drawn deck {drawn:?}, the street's surface {surface:.3} m ({}); tolerance {tolerance:.3} m", td.end, td.at[0], td.at[1], if paved { "paved" } else { "no paving at the point: the ground carpet" });
        match drawn {
            Some(y) if (y - surface).abs() <= tolerance => {}
            Some(y) => not_met.push(format!("(2) the deck's {} is {:+.3} m from the drawn street's surface at its touch-down ({y:.3} against {surface:.3} m, {}; tolerance {tolerance:.3})", td.end, y - surface, if paved { "paved" } else { "no paving at the point" })),
            None => not_met.push(format!("(2) no deck is drawn at the {} touch-down", td.end)),
        }
    }

    // ---- (3) no building of the city stands in the bridge.
    let mut solids: Vec<(String, Vec<P2>, f64, f64)> = vec![];
    for (a, c, closed) in &spans {
        let ring = vec![a.left, a.right, c.right, c.left];
        let low = if *closed { ring.iter().filter_map(|p| ground(p[0], p[1])).fold(a.top.min(c.top), f64::min) } else { a.top.min(c.top) - depth };
        solids.push((format!("deck and barriers at station {:.0}{}", a.s, if *closed { " (closed fill)" } else { "" }), ring, low, a.top.max(c.top) + bh));
    }
    for w in &parts.pier_walls {
        solids.push((format!("pier at station {:.0}", w.s), w.ring.clone(), w.bottom, w.top));
    }
    for g in arch_bridge::guards(b, &ground) {
        solids.push((g.name.clone(), g.ring.clone(), g.bottom, g.top));
    }
    let boxes: Vec<[f64; 4]> = solids.iter().map(|s| bounds(&s.1)).collect();
    let mut struck: BTreeMap<String, String> = BTreeMap::new();
    for bld in &city.buildings {
        let ring: Vec<P2> = bld.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        let bb = bounds(&ring);
        let gs: Vec<f64> = ring.iter().filter_map(|p| ground(p[0], p[1])).collect();
        if gs.is_empty() {
            continue;
        }
        let (y0, y1) = (gs.iter().copied().fold(f64::INFINITY, f64::min), gs.iter().copied().fold(f64::NEG_INFINITY, f64::max) + bld.height as f64);
        for (s, sb) in solids.iter().zip(&boxes) {
            if bb[0] > sb[2] || bb[2] < sb[0] || bb[1] > sb[3] || bb[3] < sb[1] || !(y1 > s.2 && y0 < s.3) || !rings_overlap(&ring, &s.1) {
                continue;
            }
            struck.entry(bld.id.clone()).or_insert_with(|| format!("{} ({:.1} to {:.1} m against the building's {y0:.1} to {y1:.1} m)", s.0, s.2, s.3));
        }
    }
    println!("(3) buildings: {} tested against {} solids of the bridge; {} intersect one", city.buildings.len(), solids.len(), struck.len());
    for (id, what) in &struck {
        println!("      {id}: {what}");
    }
    if !struck.is_empty() {
        not_met.push(format!("(3) {} buildings stand in the bridge: {:?}", struck.len(), struck.keys().collect::<Vec<_>>()));
    }

    // ---- (4) nothing within the clearance over a carried way, over its whole width.
    let clearance = ca.metric("structure-vertical-clearance-freeway").unwrap();
    let obstacles: Vec<(Tri, &'static str)> = [(&parts.soffit, "soffit"), (&parts.sides, "side"), (&parts.fill, "fill"), (&parts.barriers, "barrier"), (&parts.piers, "pier"), (&parts.towers, "tower"), (&parts.bases, "base"), (&parts.arch, "arch")].iter().flat_map(|(m, n)| tris(m).into_iter().map(|t| (t, *n))).collect();
    let cells = index(&obstacles);
    let across = 0.3; // metres between the samples across a way
    let mut by_kind: BTreeMap<String, [usize; 3]> = BTreeMap::new(); // ways, samples on the deck, of them obstructed
    let mut by_way: BTreeMap<(String, String, &'static str), (usize, f64, f64)> = BTreeMap::new(); // count, nearest and farthest offset from the way's line
    for way in b.carried.iter().filter(|w| ["carriageway", "rail", "footway", "cycleway"].contains(&w.kind.as_str())) {
        let row = by_kind.entry(way.kind.clone()).or_default();
        row[0] += 1;
        let no = (way.width / across).ceil().max(1.0) as usize;
        for pl in &way.polylines {
            let line = Line::new(pl);
            if line.pts.len() < 2 {
                continue;
            }
            let n = (line.length() / (table.lane_w / 2.0)).ceil().max(1.0) as usize;
            for i in 0..=n {
                let s = line.length() * i as f64 / n as f64;
                let (c, t) = (line.point(s), line.tangent(s));
                for k in 0..=no {
                    let o = way.width * (k as f64 / no as f64 - 0.5);
                    let q = [c[0] - t[1] * o, c[1] + t[0] * o];
                    let Some(y) = plan.surface_at(q) else { continue };
                    row[1] += 1;
                    let hit = cells.get(&cell(q[0], q[1])).into_iter().flatten().find(|i| height_in(&obstacles[**i].0, q).is_some_and(|h| h > y + 0.03 && h < y + clearance));
                    if let Some(i) = hit {
                        row[2] += 1;
                        let e = by_way.entry((way.kind.clone(), way.id.clone(), obstacles[*i].1)).or_insert((0, f64::INFINITY, 0.0));
                        e.0 += 1;
                        e.1 = e.1.min(o.abs());
                        e.2 = e.2.max(o.abs());
                    }
                }
            }
        }
    }
    println!("(4) clearance {clearance} m over the carried ways' whole width, samples {across} m apart across and half a lane along, {} obstacle triangles; by kind [ways, samples on the deck, obstructed]: {by_kind:?}", obstacles.len());
    for ((kind, id, part), (n, near, far)) in &by_way {
        let half = b.carried.iter().find(|w| &w.id == id).map_or(0.0, |w| w.width / 2.0);
        println!("      {kind} {id}: {n} samples under the {part}, {near:.2} to {far:.2} m from the way's line (half its width is {half:.2} m)");
    }
    assert!(by_kind.values().map(|r| r[1]).sum::<usize>() > 0, "no sample of a carried way on the deck: the bar tested nothing");
    let obstructed: usize = by_kind.values().map(|r| r[2]).sum();
    if obstructed > 0 {
        let ways: BTreeSet<String> = by_way.keys().map(|k| format!("{} {} ({})", k.0, k.1, k.2)).collect();
        not_met.push(format!("(4) {obstructed} of {} samples over the carried ways' width have something within the clearance over them: {ways:?}", by_kind.values().map(|r| r[1]).sum::<usize>()));
    }

    println!("\n{} bars not met", not_met.len());
    for n in &not_met {
        println!("NOT MET: {n}");
    }
    assert!(not_met.is_empty(), "{} bars not met:\n{}", not_met.len(), not_met.join("\n"));
}
