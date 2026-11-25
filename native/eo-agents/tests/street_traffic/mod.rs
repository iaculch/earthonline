//! Where the simulation's traffic and walkers are against a drawn street
//! world: shared by `tests/sydney_traffic.rs`, which holds Sydney's walk
//! corridor to it, and `examples/street_traffic_probe.rs`, which prints the
//! same counts for any city and contract file.
//!
//! Geometry only, with no measured threshold: a point is inside a way's
//! drawn carriageway when it lies within the half-width of a plan entry of
//! that way, and on the layout's side when the contract's lane layout has a
//! lane of the same direction of travel on that side of the segment's
//! centreline. The numbers come from the contract, the plan and the street
//! options.

use eo_agents::feed::Carriageways;
use eo_data::street_contract::way_of_street_id;
use eo_sim::native::{JUNCTION_NODE_MAX_M, NativeSource};
use eo_street::{Layer, StreetWorld};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The OSM way a built lane or footway came from (`n<way id>:<piece>...`).
pub fn way_of_key(key: &str) -> &str {
    eo_data::sim_source::way_of_road_id(key.strip_prefix('n').and_then(|k| k.split(':').next()).expect("a native lane key"))
}

#[derive(Default, Debug)]
pub struct Report {
    pub tiles: usize,
    pub lanes: usize,
    /// Lanes of a way the street world has no plan entry for.
    pub lanes_undrawn: BTreeSet<String>,
    pub lane_points: usize,
    /// Lane points farther from every plan entry of their way than its half-width.
    pub lane_points_outside: usize,
    pub outside_at: Vec<String>,
    /// Lane points on a segment whose layout has a lane of their direction to one side.
    pub side_points: usize,
    /// ... that lie on the other side of the centreline.
    pub wrong_side: usize,
    pub wrong_side_at: Vec<String>,
    /// Lane points whose direction's lanes straddle or sit on the centreline (no side to hold them to).
    pub centre_points: usize,
    pub signalised_nodes: usize,
    /// Signalised plan nodes with no junction of the simulation within `JUNCTION_NODE_MAX_M`.
    pub nodes_without_junction: Vec<String>,
    pub junctions: usize,
    /// Junctions of the simulation with no signalised plan node within `JUNCTION_NODE_MAX_M`.
    pub junctions_without_node: Vec<String>,
    pub footways: usize,
    pub walker_points: usize,
    /// Walker points the feed's rule moved off a carriageway onto the footway beside it.
    pub walker_moved: usize,
    /// Walker points that are on a drawn carriageway after the rule.
    pub walker_on_carriageway: usize,
    pub walker_on_at: Vec<String>,
    /// What lies under the walker points after the rule.
    pub walker_layers: BTreeMap<String, usize>,
}

/// Distance from `p` to the segment a-b, the parameter along it and the
/// signed offset to the left of a->b in eo-street's frame (`plan::frame_at`:
/// the normal is (-dz, dx)).
fn offset(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, f64, f64) {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dz).max(1e-12);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / (len * len)).clamp(0.0, 1.0);
    let q = [a[0] + dx * t, a[1] + dz * t];
    ((p[0] - q[0]).hypot(p[1] - q[1]), t, ((p[0] - a[0]) * -dz + (p[1] - a[1]) * dx) / len)
}

/// Measure `source`'s network over the tiles that hold a street point for
/// which `keep` is true, against `world`. Only points `keep` accepts count.
pub fn measure(world: &StreetWorld, source: &NativeSource, keep: impl Fn([f64; 2]) -> bool) -> Report {
    let mut r = Report::default();
    let sc = &world.city;
    let way_of_seg = |i: usize| way_of_street_id(sc.segments[i].street_id.as_deref().unwrap_or("")).unwrap_or("").to_string();
    let mut entries_of: HashMap<String, Vec<usize>> = HashMap::new();
    let mut segments_of: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, e) in world.plan.entries.iter().enumerate() {
        let ways: BTreeSet<String> = e.pieces.iter().map(|&p| way_of_seg(p)).collect();
        for w in ways {
            entries_of.entry(w).or_default().push(i);
        }
    }
    for i in 0..sc.segments.len() {
        segments_of.entry(way_of_seg(i)).or_default().push(i);
    }
    let tiles: BTreeSet<(i32, i32)> = sc.segments.iter().flat_map(|s| s.points.iter()).filter(|p| keep(**p)).map(|p| eo_sim::TileKey::of(p[0], p[1])).map(|t| (t.x, t.z)).collect();
    let tiles: Vec<eo_sim::TileKey> = tiles.into_iter().map(|(x, z)| eo_sim::TileKey { x, z }).collect();
    r.tiles = tiles.len();
    let build = source.build(&tiles);

    // lanes: inside the way's drawn carriageway, on the layout's side.
    for lane in &build.lanes {
        let way = way_of_key(&lane.key);
        let pts = &lane.points;
        // every vertex and the middle of every edge, each with the direction of travel there.
        let mut samples: Vec<([f64; 2], [f64; 2])> = vec![];
        for (i, w) in pts.windows(2).enumerate() {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            if i == 0 {
                samples.push((w[0], d));
            }
            samples.push(([(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0], d));
            samples.push((w[1], d));
        }
        samples.retain(|(p, _)| keep(*p));
        if samples.is_empty() {
            continue;
        }
        r.lanes += 1;
        let Some(entries) = entries_of.get(way) else {
            r.lanes_undrawn.insert(way.to_string());
            continue;
        };
        for (p, d) in samples {
            r.lane_points += 1;
            let nearest = entries.iter().filter_map(|&ei| centreline_distance(&world.plan.entries[ei], p).map(|d| (d, world.plan.entries[ei].half))).min_by(|a, b| (a.0 - a.1).total_cmp(&(b.0 - b.1)));
            if !nearest.is_some_and(|(d, half)| d <= half) {
                r.lane_points_outside += 1;
                if r.outside_at.len() < 30 {
                    let (d, half) = nearest.unwrap_or((f64::NAN, f64::NAN));
                    r.outside_at.push(format!("{} ({:.1}, {:.1}) {d:.2} m from a centreline of half-width {half:.2}", lane.key, p[0], p[1]));
                }
                continue;
            }
            // the contract segment of the way under the point (the nearest one), and the layout's lanes of this direction.
            let Some((si, dist, off)) = segments_of[way].iter().map(|&si| (si, offset(p, sc.segments[si].points[0], sc.segments[si].points[1]))).map(|(si, o)| (si, o.0, o.2)).min_by(|a, b| a.1.total_cmp(&b.1)) else { continue };
            if dist > sc.segments[si].width / 2.0 {
                continue;
            }
            let seg = &sc.segments[si];
            let (a, b) = (seg.points[0], seg.points[1]);
            let along = d[0] * (b[0] - a[0]) + d[1] * (b[1] - a[1]);
            let Some(layout) = seg.lane_layout.as_ref() else { continue };
            // a layout lane's centre is drawn at -lateral in the frame (eo-street `paint`).
            let mine: Vec<f64> = layout.iter().filter(|l| l.motor && (l.dir as f64) * along > 0.0).map(|l| -l.lateral).collect();
            if mine.is_empty() {
                continue;
            }
            let (lo, hi) = (mine.iter().copied().fold(f64::INFINITY, f64::min), mine.iter().copied().fold(f64::NEG_INFINITY, f64::max));
            // lanes of this direction on both sides of the centreline, or the point on the centreline itself: no side to hold it to.
            if (lo <= 0.0 && hi >= 0.0) || off.abs() < 1e-6 {
                r.centre_points += 1;
                continue;
            }
            r.side_points += 1;
            if (off > 0.0) != (lo > 0.0) {
                r.wrong_side += 1;
                if r.wrong_side_at.len() < 30 {
                    r.wrong_side_at.push(format!("{} ({:.1}, {:.1}) offset {off:.2}, the layout's lanes of that direction at {lo:.2}..{hi:.2}", lane.key, p[0], p[1]));
                }
            }
        }
    }

    // junctions: a signalised plan node and the simulation's controller within the distance the simulation itself joins a signal to its node.
    let centres: Vec<[f64; 2]> = build.junctions.iter().filter(|j| !j.orphan).map(|j| j.centre).filter(|c| keep(*c)).collect();
    let nodes: Vec<&eo_street::plan::Node> = world.plan.nodes.iter().filter(|n| n.signalised() && keep(n.position)).collect();
    let all_centres: Vec<[f64; 2]> = build.junctions.iter().filter(|j| !j.orphan).map(|j| j.centre).collect();
    r.signalised_nodes = nodes.len();
    r.junctions = centres.len();
    for n in &nodes {
        let d = all_centres.iter().map(|c| (c[0] - n.position[0]).hypot(c[1] - n.position[1])).fold(f64::INFINITY, f64::min);
        if d > JUNCTION_NODE_MAX_M {
            r.nodes_without_junction.push(format!("({:.1}, {:.1}) {} legs, nearest junction {d:.1} m", n.position[0], n.position[1], n.approaches.len()));
        }
    }
    for c in &centres {
        let d = world.plan.nodes.iter().filter(|n| n.signalised()).map(|n| (c[0] - n.position[0]).hypot(c[1] - n.position[1])).fold(f64::INFINITY, f64::min);
        if d > JUNCTION_NODE_MAX_M {
            r.junctions_without_node.push(format!("({:.1}, {:.1}) nearest signalised node {d:.1} m", c[0], c[1]));
        }
    }

    // walkers: the simulation's footways between their kerb trims, after the feed's rule (`Carriageways::footway_beside`).
    let rule = Carriageways::build(world);
    for f in &build.footways {
        let len: f64 = f.points.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        let mut s = 0.0;
        let mut counted = false;
        for w in f.points.windows(2) {
            let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            let mid = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
            let at = s + l / 2.0;
            s += l;
            // past a trim the walker is on a crossing, where the rule does not apply.
            if at < f.ends[0].crossing_arc || at > len - f.ends[1].crossing_arc || !keep(mid) {
                continue;
            }
            counted = true;
            r.walker_points += 1;
            let p = match rule.footway_beside(mid[0], mid[1]) {
                Some(q) => {
                    r.walker_moved += 1;
                    q
                }
                None => mid,
            };
            let layer = world.paved_layer_at(p[0], p[1]);
            *r.walker_layers.entry(layer.map(|l| format!("{l:?}")).unwrap_or_else(|| "none".into())).or_default() += 1;
            if layer == Some(Layer::Carriageway) {
                r.walker_on_carriageway += 1;
                if r.walker_on_at.len() < 12 {
                    r.walker_on_at.push(format!("{} ({:.1}, {:.1})", f.segment, p[0], p[1]));
                }
            }
        }
        r.footways += usize::from(counted);
    }
    r
}

/// Distance from `p` to the centreline of `e`.
fn centreline_distance(e: &eo_street::plan::Entry, p: [f64; 2]) -> Option<f64> {
    e.points.windows(2).map(|w| offset(p, w[0], w[1]).0).min_by(|a, b| a.total_cmp(b))
}

pub fn say(what: &str, r: &Report) {
    println!("{what}: {} simulation tiles", r.tiles);
    println!(
        "  lanes {} ({} ways of them have no plan entry: {:?}); lane points {}: outside their way's drawn carriageway {} {:?}",
        r.lanes,
        r.lanes_undrawn.len(),
        r.lanes_undrawn.iter().take(8).collect::<Vec<_>>(),
        r.lane_points,
        r.lane_points_outside,
        r.outside_at
    );
    println!("  lane points held to a side by the contract's lane layout {}: on the other side {} {:?}; on a centre lane (no side) {}", r.side_points, r.wrong_side, r.wrong_side_at, r.centre_points);
    println!(
        "  signalised plan nodes {}: without a junction of the simulation within {JUNCTION_NODE_MAX_M} m {} {:?}; junctions {}: without a signalised node within it {} {:?}",
        r.signalised_nodes,
        r.nodes_without_junction.len(),
        r.nodes_without_junction,
        r.junctions,
        r.junctions_without_node.len(),
        r.junctions_without_node
    );
    println!(
        "  footways {}; walker points between the crossings {}: moved by the feed's rule {}, on a drawn carriageway after it {} {:?}; under them {:?}",
        r.footways, r.walker_points, r.walker_moved, r.walker_on_carriageway, r.walker_on_at, r.walker_layers
    );
}
