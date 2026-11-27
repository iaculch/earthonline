//! A city's tracked walk route: one named street of the city file, chained
//! end to end inside a box, with a waypoint at every vertex. Where the
//! drawn-street plan has a footway beside the vertex the waypoint is the
//! middle of that footway (the plan's own half width, kerb top and footway
//! width); where the way is not drawn, or the street has no record at all,
//! it is the centreline point and says so. Nothing is snapped: a waypoint
//! names the line it claims, and how far it lies from it can be measured
//! (`claim_distance`).
//!
//! The file is `native/shots/<city>-walk.json`, written by
//! `cargo run --release -p eo-player --example walk_route` and held to that
//! command's output by `tests/sydney_first_walk.rs`. A city with no such
//! file has no tracked route (San Francisco, the fixture): `load` is None
//! and everything that walks keeps the route found from the data
//! (`routes::find_walk_route`).
//!
//! The route is a built file derived from OpenStreetMap, so it has a NOTICE
//! beside it (`native/shots/<city>-walk.NOTICE.txt`, `notice`): the source,
//! licence and attribution of the extract the city file was built from, the
//! digest of every tracked file the route was built from, and its own. The
//! same command writes both and the same test holds both.
//!
//! `SurfaceKinds` says what a body stands on at a step, from the street
//! world's own surface query. It says nothing about how a street looks.

use anyhow::{Context, Result, anyhow, ensure};
use eo_street::plan::{Entry, Plan};
use eo_street::{Layer, StreetCity, StreetOptions, StreetWorld};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

pub const VERSION: &str = "eo-walk-route-v1";
/// Waypoints are written to the centimetre.
pub const WAYPOINT_GRID_M: f64 = 0.01;
/// A connector (a straight line where the street's records do not meet) is
/// taken only where no record leads on: its length counts this many times
/// in the chain search.
const CONNECTOR_COST: f64 = 1000.0;
/// The class of a street closed to vehicles, which the chain follows beside
/// the vehicle classes (drawn only as a flush run, eo-street `Entry::flush`,
/// where a contract declares it and pedestrian streets are on).
pub const PEDESTRIAN_CLASS: &str = "pedestrian";

/// What a waypoint stands on, by its own claim.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Claim {
    /// The middle of the drawn footway beside the way's centreline point.
    Footway,
    /// The way's centreline point in the city file, on a drawn way with no footway there.
    Carriageway,
    /// The way's centreline point in the city file: the way is not drawn.
    UndrawnCentreline,
    /// A point of a connector: the street has no record here.
    Connector,
    /// The way's centreline point in the city file, on the paved surface of
    /// a drawn pedestrian street (a flush run, eo-street `Entry::flush`).
    PedestrianStreet,
}

/// One record of the chain, or a connector between two records.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Leg {
    /// The OpenStreetMap way of the record; None for a connector (inferred, not surveyed).
    pub way: Option<String>,
    /// The record's class; "connector" for a connector.
    pub highway: String,
    pub length_m: f64,
    /// Whether the drawn-street plan holds a street of this way.
    pub drawn: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Waypoint {
    pub x: f64,
    pub z: f64,
    /// Index into `legs`.
    pub leg: usize,
    pub claims: Claim,
    /// The centreline point of the city file the waypoint was placed from.
    pub line: [f64; 2],
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Corridor {
    pub min_lat: f64,
    pub max_lat: f64,
    pub min_lon: f64,
    pub max_lon: f64,
}

impl Corridor {
    /// The box in the city's plan metres: (min x, max x, min z, max z); z runs south.
    pub fn plan_box(&self, f: &eo_data::Frame) -> [f64; 4] {
        let x = |lon: f64| (lon - f.center_lon) * f.m_per_deg_lon;
        let z = |lat: f64| -(lat - f.center_lat) * f.m_per_deg_lat;
        [x(self.min_lon), x(self.max_lon), z(self.max_lat), z(self.min_lat)]
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WalkRouteFile {
    pub version: String,
    pub city: String,
    pub name: String,
    pub what: String,
    pub source: String,
    pub frame: String,
    pub street: String,
    /// Compass heading of the walk, degrees (0 north, 90 east).
    pub heading_deg: f64,
    pub corridor: Corridor,
    pub legs: Vec<Leg>,
    pub waypoints: Vec<Waypoint>,
}

/// Where a city's tracked route is, in a checkout and in a packaged build.
pub fn tracked_file(city: &str) -> PathBuf {
    eo_data::native_dir().join("shots").join(format!("{city}-walk.json"))
}

/// Where the NOTICE of a city's tracked route is: beside the route.
pub fn notice_file(city: &str) -> PathBuf {
    eo_data::native_dir().join("shots").join(format!("{city}-walk.NOTICE.txt"))
}

/// The OpenStreetMap extract a city file was built from, as the city file's
/// own `meta.sources` records it.
#[derive(Clone, Debug, PartialEq)]
pub struct Extract {
    pub name: String,
    pub url: String,
    pub retrieved: String,
    pub sha256: String,
    pub bytes: u64,
    pub licence: String,
    pub licence_url: String,
    pub attribution: String,
}

/// What a route's NOTICE records besides the route's own digest.
#[derive(Clone, Debug, PartialEq)]
pub struct Provenance {
    pub extract: Extract,
    /// Every tracked file the route is built from: (path from the repository's root, SHA-256, what it is read for).
    pub inputs: Vec<(String, String, &'static str)>,
}

impl Provenance {
    /// Read from the files themselves: the extract from the city file's
    /// `meta.sources`, each input's digest from its bytes. `contract` is the
    /// drawn-street contract the plan was built from.
    pub fn read(paths: &eo_data::DataPaths, contract: &std::path::Path) -> Result<Self> {
        let city_file = paths.city.file(&paths.repo_root, "city.json.gz");
        let raw: serde_json::Value = serde_json::from_slice(&eo_data::read_maybe_gzip(&city_file)?).with_context(|| format!("parsing {}", city_file.display()))?;
        let text = |v: &serde_json::Value, k: &str| v[k].as_str().map(str::to_string);
        let extract = raw["meta"]["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|v| {
                Some(Extract {
                    name: text(v, "name")?,
                    url: text(v, "url")?,
                    retrieved: text(v, "retrieved")?,
                    sha256: text(v, "sha256")?,
                    bytes: v["bytes"].as_u64()?,
                    licence: text(v, "license")?,
                    licence_url: text(v, "licenseUrl")?,
                    attribution: text(v, "attribution")?,
                })
            })
            .ok_or_else(|| anyhow!("{}: meta.sources names no extract with a url, a digest, a licence and an attribution", city_file.display()))?;
        let rel = |p: &std::path::Path| p.strip_prefix(&paths.repo_root).unwrap_or(p).to_string_lossy().replace('\\', "/");
        let mut inputs = vec![];
        for (path, what) in [
            (city_file.clone(), "the street's records: its ways, their classes and vertices"),
            (contract.to_path_buf(), "the drawn streets: which ways are drawn, and the footway beside each vertex"),
            (paths.repo_root.join("native/eo-street/data/street-options.json"), "the street plan's options: the kerb top and the narrowest footway drawn"),
            (paths.repo_root.join(format!("scripts/world-data/cities/{}.json", paths.city)), "the walk corridor (streets.walkCorridor)"),
        ] {
            inputs.push((rel(&path), crate::sha256::hex(&std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?), what));
        }
        Ok(Provenance { extract, inputs })
    }
}

/// The NOTICE of a tracked route whose bytes are `route_bytes`, in the form
/// of the NOTICE files beside the city's data
/// (scripts/world-data/eo_citydata/common.py `notice_text`), so
/// scripts/verify/verify-city-data.py checks its digests the same way.
/// `pedestrian_streets` is the state the plan was built in (eo-structures
/// `contract::pedestrian_streets`): the NOTICE records it, and its Rebuild
/// line gives it.
pub fn notice(route: &WalkRouteFile, route_bytes: &[u8], p: &Provenance, pedestrian_streets: bool) -> String {
    let x = &p.extract;
    let file = format!("{}-walk.json", route.city);
    let mut out = vec![
        format!("{file} - the tracked walk route of {}: {} through the walk corridor \"{}\", a waypoint at every vertex of the street's records", route.city, route.street, route.name),
        String::new(),
        format!("Source:        {}", x.name),
        format!("Source file:   {}", x.url),
        format!("Retrieved:     {}", x.retrieved),
        format!("Source sha256: {} ({} bytes)", x.sha256, x.bytes),
        format!("Licence:       {}, {}", x.licence, x.licence_url),
        format!("Attribution:   {}", x.attribution),
        "               Contains information from OpenStreetMap, which is made available here under the".to_string(),
        "               Open Database License (ODbL) 1.0.".to_string(),
        String::new(),
        format!("Produced by:   native/eo-player/examples/walk_route.rs ({VERSION}), from the tracked files below"),
        format!("Output sha256: {} ({file}, {} bytes)", crate::sha256::hex(route_bytes), route_bytes.len()),
        String::new(),
        "This file is a Derivative Database of OpenStreetMap: the vertices of one".to_string(),
        "named street, in the city's local metres, each moved onto the footway the".to_string(),
        "drawn-street plan has beside it where it has one. It is offered under the".to_string(),
        "ODbL 1.0. Any public use must keep the attribution above and share".to_string(),
        "derivative databases under the ODbL. The extract above is read only through".to_string(),
        "the city file built from it.".to_string(),
        String::new(),
        if pedestrian_streets {
            "Plan state:    pedestrian streets on (EO_PEDESTRIAN_STREETS=1): the contract's flush classes drawn".to_string()
        } else {
            "Plan state:    pedestrian streets off (the default): the contract's flush classes left out".to_string()
        },
        String::new(),
        "Inputs, all tracked:".to_string(),
    ];
    for (path, digest, what) in &p.inputs {
        out.push(format!("  ({path}, sha256 {digest})"));
        out.push(format!("      {what}"));
    }
    out.extend([
        String::new(),
        "A footway waypoint follows the contract's estimated cross-section: it is".to_string(),
        "where the plan draws a footway, not where a surveyed footway is. A".to_string(),
        "connector joins two records that share no vertex and is inferred.".to_string(),
        String::new(),
        format!("Rebuild: {}EO_CITY={} cargo run --release -p eo-player --example walk_route -- --street \"{}\" --heading {} --write", if pedestrian_streets { "EO_PEDESTRIAN_STREETS=1 " } else { "" }, route.city, route.street, route.heading_deg),
        "         (from native/; the same inputs give the same bytes, and the NOTICE with them)".to_string(),
        "Check:   cargo test --release -p eo-player --test sydney_first_walk".to_string(),
        format!("         python3 -I scripts/verify/verify-city-data.py --city {}", route.city),
    ]);
    out.join("\n") + "\n"
}

/// The city's tracked route; None where the city has no such file.
pub fn load(city: &str) -> Result<Option<WalkRouteFile>> {
    let path = tracked_file(city);
    if !path.is_file() {
        return Ok(None);
    }
    let route: WalkRouteFile = serde_json::from_slice(&std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?).with_context(|| format!("parsing {}", path.display()))?;
    ensure!(route.version == VERSION, "{}: version {} is not {VERSION}", path.display(), route.version);
    ensure!(route.city == city, "{}: written for city {}, not {city}", path.display(), route.city);
    ensure!(route.waypoints.len() >= 2 && route.waypoints.iter().all(|w| w.leg < route.legs.len()), "{}: fewer than two waypoints, or one names no leg", path.display());
    Ok(Some(route))
}

impl WalkRouteFile {
    /// The waypoints as a path, in order.
    pub fn path(&self) -> Vec<[f64; 2]> {
        self.waypoints.iter().map(|w| [w.x, w.z]).collect()
    }

    /// The file's bytes: pretty JSON and a final newline.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = serde_json::to_vec_pretty(self)?;
        out.push(b'\n');
        Ok(out)
    }

    /// The longest run of consecutive waypoints that claim a footway, as a
    /// path; None where no two in a row do.
    pub fn longest_footway_run(&self) -> Option<Vec<[f64; 2]>> {
        let mut best: Option<Vec<[f64; 2]>> = None;
        let mut run: Vec<[f64; 2]> = vec![];
        for w in self.waypoints.iter().map(Some).chain([None]) {
            match w {
                Some(w) if w.claims == Claim::Footway => run.push([w.x, w.z]),
                _ => {
                    if run.len() >= 2 && best.as_ref().is_none_or(|b| crate::routes::polyline_length(b) < crate::routes::polyline_length(&run)) {
                        best = Some(std::mem::take(&mut run));
                    }
                    run.clear();
                }
            }
        }
        best
    }

    /// The legs the plan draws no street for, as "way <id> (<class>, <m> m)"
    /// or "a connector (<m> m)": the stretch a walk cannot stand on a drawn
    /// surface.
    pub fn undrawn_legs(&self) -> Vec<String> {
        self.legs
            .iter()
            .filter(|l| !l.drawn)
            .map(|l| match &l.way {
                Some(w) => format!("way {w} ({}, {:.0} m)", l.highway, l.length_m),
                None => format!("a connector with no record ({:.0} m)", l.length_m),
            })
            .collect()
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn length(p: &[[f64; 2]]) -> f64 {
    p.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// The unit vector of a compass heading in plan metres (x east, z south).
pub fn heading_vector(deg: f64) -> [f64; 2] {
    let r = deg.to_radians();
    [r.sin(), -r.cos()]
}

/// One leg of the chain with its points in walking order.
#[derive(Clone, Debug)]
pub struct ChainLeg {
    pub way: Option<String>,
    pub highway: String,
    pub points: Vec<[f64; 2]>,
}

/// The street `street` of the city file inside `plan_box`, chained from its
/// end furthest against `heading` to its end furthest along it: its
/// at-grade records of a vehicle class or the pedestrian class, each cut to
/// its vertices inside the box, joined at the vertices they share, and by a
/// connector where they share none.
pub fn chain(city: &eo_data::City, street: &str, plan_box: [f64; 4], heading: [f64; 2]) -> Result<Vec<ChainLeg>> {
    let [x0, x1, z0, z1] = plan_box;
    let inside = |p: &[f64; 2]| (x0..=x1).contains(&p[0]) && (z0..=z1).contains(&p[1]);
    // each record's runs of consecutive vertices inside the box.
    let mut runs: Vec<ChainLeg> = vec![];
    for r in city.roads.iter().filter(|r| r.name == street && !r.bridge && !r.tunnel && (eo_data::standards::is_vehicle_way(&r.highway) || r.highway == PEDESTRIAN_CLASS)) {
        let mut run: Vec<[f64; 2]> = vec![];
        for p in r.points64.iter().map(Some).chain([None]) {
            match p {
                Some(p) if inside(p) => run.push(*p),
                _ => {
                    if run.len() >= 2 {
                        runs.push(ChainLeg { way: Some(eo_data::sim_source::way_of_road_id(&r.id).to_string()), highway: r.highway.clone(), points: std::mem::take(&mut run) });
                    }
                    run.clear();
                }
            }
        }
    }
    ensure!(!runs.is_empty(), "the city file has no at-grade record of {street} inside the box");
    // the ends of the runs are the nodes; a vertex two runs share is one node.
    let mut nodes: Vec<[f64; 2]> = vec![];
    let mut node_of = |p: [f64; 2]| nodes.iter().position(|q| *q == p).unwrap_or_else(|| {
        nodes.push(p);
        nodes.len() - 1
    });
    let ends: Vec<(usize, usize)> = runs.iter().map(|r| (node_of(r.points[0]), node_of(*r.points.last().unwrap()))).collect();
    let along = |p: [f64; 2]| p[0] * heading[0] + p[1] * heading[1];
    let start = (0..nodes.len()).min_by(|a, b| along(nodes[*a]).total_cmp(&along(nodes[*b]))).unwrap();
    let end = (0..nodes.len()).max_by(|a, b| along(nodes[*a]).total_cmp(&along(nodes[*b]))).unwrap();
    ensure!(start != end, "{street} has one end inside the box");
    // the cheapest way through: a run costs its length, a connector its length many times over.
    let n = nodes.len();
    let mut cost = vec![f64::INFINITY; n];
    let mut via: Vec<Option<(usize, Option<usize>)>> = vec![None; n]; // (from node, run or None for a connector)
    let mut done = vec![false; n];
    cost[start] = 0.0;
    while let Some(u) = (0..n).filter(|i| !done[*i] && cost[*i].is_finite()).min_by(|a, b| cost[*a].total_cmp(&cost[*b])) {
        done[u] = true;
        for (k, (a, b)) in ends.iter().enumerate() {
            let v = if *a == u {
                *b
            } else if *b == u {
                *a
            } else {
                continue;
            };
            let c = cost[u] + length(&runs[k].points);
            if c < cost[v] {
                cost[v] = c;
                via[v] = Some((u, Some(k)));
            }
        }
        for v in 0..n {
            let c = cost[u] + dist(nodes[u], nodes[v]) * CONNECTOR_COST;
            if v != u && c < cost[v] {
                cost[v] = c;
                via[v] = Some((u, None));
            }
        }
    }
    let mut legs = vec![];
    let mut at = end;
    while at != start {
        let (from, run) = via[at].ok_or_else(|| anyhow!("{street}: no chain between its ends"))?;
        legs.push(match run {
            Some(k) => {
                let mut leg = runs[k].clone();
                if leg.points[0] != nodes[from] {
                    leg.points.reverse();
                }
                leg
            }
            None => ChainLeg { way: None, highway: "connector".into(), points: vec![nodes[from], nodes[at]] },
        });
        at = from;
    }
    legs.reverse();
    Ok(legs)
}

/// The way a plan entry is a street of: the way of its roadway's segment.
fn entry_way<'a>(sc: &'a StreetCity, e: &Entry) -> Option<&'a str> {
    sc.segments[e.road].street_id.as_deref().and_then(eo_data::street_contract::way_of_street_id)
}

/// The point of the entry's centreline nearest `p`: (distance, station).
fn nearest_on(e: &Entry, p: [f64; 2]) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for i in 0..e.points.len().saturating_sub(1) {
        let (a, b) = (e.points[i], e.points[i + 1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dz);
        if l == 0.0 {
            continue;
        }
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / (l * l)).clamp(0.0, 1.0);
        let d = (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dz * t);
        if best.is_none_or(|x| d < x.0) {
            best = Some((d, e.cum[i] + l * t));
        }
    }
    best
}

/// The plan entry of `way` whose centreline passes `p` (within the plan's
/// node snap), and the station of `p` on it.
pub fn entry_of_way<'a>(plan: &'a Plan, sc: &StreetCity, o: &StreetOptions, way: &str, p: [f64; 2]) -> Option<(&'a Entry, f64)> {
    plan.entries
        .iter()
        .filter(|e| entry_way(sc, e) == Some(way))
        .filter_map(|e| nearest_on(e, p).map(|(d, s)| (e, d, s)))
        .filter(|x| x.1 <= o.node_snap)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _, s)| (e, s))
}

/// How far from the entry's centreline the middle of its footway `k` lies.
pub fn footway_middle(e: &Entry, k: usize, o: &StreetOptions) -> f64 {
    e.half + o.curb_top_width + (e.walks[k] - o.curb_top_width) / 2.0
}

fn grid(v: f64) -> f64 {
    // the nearest multiple, as the decimal a reader sees (a product with the grid is not one).
    (v / WAYPOINT_GRID_M).round() / (1.0 / WAYPOINT_GRID_M).round()
}

/// What a route file says of itself: the city's id, the route's name, what
/// it is, where it comes from and the frame its metres are in.
#[derive(Clone, Debug)]
pub struct Text {
    pub city: String,
    pub name: String,
    pub what: String,
    pub source: String,
    pub frame: String,
}

/// The route of `street` through `corridor`, walked along `heading_deg`:
/// the chain of the city file, and a waypoint at every vertex, on the
/// footway the plan draws beside it (the one further to the right of the
/// heading where it has two), else on the centreline.
pub fn generate(text: &Text, city: &eo_data::City, street: &str, heading_deg: f64, corridor: Corridor, plan: &Plan, sc: &StreetCity, o: &StreetOptions) -> Result<WalkRouteFile> {
    let frame = eo_data::Frame::city();
    let heading = heading_vector(heading_deg);
    let right = [-heading[1], heading[0]];
    let chain = chain(city, street, corridor.plan_box(&frame), heading)?;
    let mut legs = vec![];
    let mut waypoints: Vec<Waypoint> = vec![];
    for (i, leg) in chain.iter().enumerate() {
        let drawn = leg.way.as_deref().is_some_and(|w| plan.entries.iter().any(|e| entry_way(sc, e) == Some(w)));
        legs.push(Leg { way: leg.way.clone(), highway: leg.highway.clone(), length_m: grid(length(&leg.points)), drawn });
        for p in &leg.points {
            let (q, claims) = match leg.way.as_deref() {
                None => (*p, Claim::Connector),
                Some(_) if !drawn => (*p, Claim::UndrawnCentreline),
                Some(way) => match entry_of_way(plan, sc, o, way, *p) {
                    // a flush run is paved across its width: the centreline point is on it.
                    Some((e, _)) if e.flush => (*p, Claim::PedestrianStreet),
                    Some((e, s)) => {
                        let f = e.frame(s, false);
                        [(0usize, 1.0f64), (1, -1.0)]
                            .into_iter()
                            .filter(|(k, _)| e.walks[*k] >= o.min_sidewalk_width)
                            .map(|(k, side)| f.at(side * footway_middle(e, k, o)))
                            .max_by(|a, b| (a[0] * right[0] + a[1] * right[1]).total_cmp(&(b[0] * right[0] + b[1] * right[1])))
                            .map_or((*p, Claim::Carriageway), |q| (q, Claim::Footway))
                    }
                    None => (*p, Claim::Carriageway),
                },
            };
            let w = Waypoint { x: grid(q[0]), z: grid(q[1]), leg: i, claims, line: *p };
            // the vertex two legs share is written once where both put it at the same place.
            if waypoints.last().is_none_or(|l| (l.x, l.z) != (w.x, w.z)) {
                waypoints.push(w);
            }
        }
    }
    Ok(WalkRouteFile { version: VERSION.into(), city: text.city.clone(), name: text.name.clone(), what: text.what.clone(), source: text.source.clone(), frame: text.frame.clone(), street: street.into(), heading_deg, corridor, legs, waypoints })
}

/// How far a waypoint lies from the line it claims, and how far the claim
/// allows: a footway waypoint from its way's plan centreline (at most the
/// middle of that footway), any other from its own centreline point (at
/// most the rounding of the file). None where a footway is claimed and the
/// plan has no street of the way there.
pub fn claim_distance(route: &WalkRouteFile, w: &Waypoint, plan: &Plan, sc: &StreetCity, o: &StreetOptions) -> Option<(f64, f64)> {
    let rounding = WAYPOINT_GRID_M * std::f64::consts::FRAC_1_SQRT_2;
    match w.claims {
        Claim::Footway => {
            let way = route.legs[w.leg].way.as_deref()?;
            let (e, s) = entry_of_way(plan, sc, o, way, w.line)?;
            let widest = [0usize, 1].into_iter().filter(|k| e.walks[*k] >= o.min_sidewalk_width).map(|k| footway_middle(e, k, o)).fold(f64::NAN, f64::max);
            // the nearest point of the centreline to the waypoint itself, not to the vertex it was placed from.
            let d = nearest_on(e, [w.x, w.z]).map(|x| x.0).unwrap_or(dist([w.x, w.z], e.frame(s, false).at(0.0)));
            Some((d, widest + rounding))
        }
        _ => Some((dist([w.x, w.z], w.line), rounding)),
    }
}

/// What a body stands on at one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SurfaceKind {
    /// A drawn footway, kerb top or kerb ramp, stood on.
    Footway,
    /// A drawn verge, stood on.
    Verge,
    /// The paved surface of a drawn pedestrian street (a flush run, eo-street
    /// `Entry::flush`: its strip and its ramps), stood on; not a footway.
    PedestrianStreet,
    /// A drawn vehicle carriageway inside a junction of the plan or its crossing bands, stood on.
    CarriagewayInCrossing,
    /// A drawn vehicle carriageway anywhere else, stood on.
    Carriageway,
    /// A drawn surface under the feet which the feet are not on (a step onto or off a kerb, a fall, or the terrain under a street).
    NotStoodOn,
    /// No drawn street under the feet.
    Terrain,
}

impl SurfaceKind {
    pub const ALL: [SurfaceKind; 7] = [SurfaceKind::Footway, SurfaceKind::Verge, SurfaceKind::PedestrianStreet, SurfaceKind::CarriagewayInCrossing, SurfaceKind::Carriageway, SurfaceKind::NotStoodOn, SurfaceKind::Terrain];
    pub fn name(self) -> &'static str {
        match self {
            SurfaceKind::Footway => "footway",
            SurfaceKind::Verge => "verge",
            SurfaceKind::PedestrianStreet => "pedestrian_street_surface",
            SurfaceKind::CarriagewayInCrossing => "vehicle_carriageway_in_crossing",
            SurfaceKind::Carriageway => "vehicle_carriageway_outside_crossing",
            SurfaceKind::NotStoodOn => "drawn_surface_not_stood_on",
            SurfaceKind::Terrain => "terrain",
        }
    }
}

/// Cell of the junction grid.
const ZONE_CELL_M: f64 = 64.0;

/// Reads the kind of surface under a body from a street world: the layer
/// its surface query gives, whether the feet are on it, and for a
/// carriageway whether the place is inside a junction of the plan (within
/// the longest trim of the junction's legs plus its crossing band); a place
/// on a flush run (a drawn pedestrian street, eo-street `Entry::flush`) is
/// its pedestrian street surface.
pub struct SurfaceKinds {
    /// (centre, radius) of every junction of the plan, by grid cell.
    zones: HashMap<(i64, i64), Vec<([f64; 2], f64)>>,
    /// The flush entries (drawn pedestrian streets).
    pedestrian: Vec<usize>,
}

impl SurfaceKinds {
    pub fn new(street: &StreetWorld) -> Self {
        let mut zones: HashMap<(i64, i64), Vec<([f64; 2], f64)>> = HashMap::new();
        for n in street.plan.nodes.iter().filter(|n| n.approaches.len() >= 2) {
            let r = n.approaches.iter().map(|a| a.trim).fold(0.0, f64::max) + n.band_depth;
            let reach = (r / ZONE_CELL_M).ceil() as i64;
            let (cx, cz) = ((n.position[0] / ZONE_CELL_M).floor() as i64, (n.position[1] / ZONE_CELL_M).floor() as i64);
            for i in -reach..=reach {
                for j in -reach..=reach {
                    zones.entry((cx + i, cz + j)).or_default().push((n.position, r));
                }
            }
        }
        let pedestrian = (0..street.plan.entries.len()).filter(|i| street.plan.entries[*i].flush).collect();
        SurfaceKinds { zones, pedestrian }
    }

    fn in_crossing(&self, x: f64, z: f64) -> bool {
        self.zones.get(&((x / ZONE_CELL_M).floor() as i64, (z / ZONE_CELL_M).floor() as i64)).is_some_and(|v| v.iter().any(|(c, r)| dist(*c, [x, z]) <= *r))
    }

    fn on_pedestrian_street(&self, street: &StreetWorld, x: f64, z: f64) -> bool {
        self.pedestrian.iter().any(|i| {
            let e = &street.plan.entries[*i];
            nearest_on(e, [x, z]).is_some_and(|(d, _)| d <= e.half)
        })
    }

    /// The kind under feet at (x, y, z); the feet are on a surface within `stand_m` of it.
    pub fn at(&self, street: &StreetWorld, x: f64, y: f64, z: f64, stand_m: f64) -> SurfaceKind {
        let Some(layer) = street.paved_layer_at(x, z) else { return SurfaceKind::Terrain };
        if !street.paved_at(x, z).is_some_and(|h| (y - h).abs() <= stand_m) {
            return SurfaceKind::NotStoodOn;
        }
        match layer {
            // a flush run's strip and its ramps are its pedestrian street surface.
            Layer::Sidewalk | Layer::Ramp if self.on_pedestrian_street(street, x, z) => SurfaceKind::PedestrianStreet,
            Layer::Sidewalk | Layer::CurbTop | Layer::Ramp => SurfaceKind::Footway,
            Layer::Verge => SurfaceKind::Verge,
            Layer::Carriageway | Layer::Marking | Layer::CurbFace => {
                if self.on_pedestrian_street(street, x, z) {
                    SurfaceKind::PedestrianStreet
                } else if self.in_crossing(x, z) {
                    SurfaceKind::CarriagewayInCrossing
                } else {
                    SurfaceKind::Carriageway
                }
            }
        }
    }
}

/// Steps of a walk by kind of surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KindHistogram(pub BTreeMap<SurfaceKind, usize>);

impl KindHistogram {
    pub fn add(&mut self, k: SurfaceKind) {
        *self.0.entry(k).or_default() += 1;
    }
    pub fn of(&self, k: SurfaceKind) -> usize {
        self.0.get(&k).copied().unwrap_or(0)
    }
    pub fn total(&self) -> usize {
        self.0.values().sum()
    }
    /// Steps stood on a drawn surface of any kind.
    pub fn stood_on_street(&self) -> usize {
        self.total() - self.of(SurfaceKind::NotStoodOn) - self.of(SurfaceKind::Terrain)
    }
    /// Every kind with its count, zero counts too, by the kinds' names.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::Value::Object(SurfaceKind::ALL.iter().map(|k| (k.name().to_string(), serde_json::json!(self.of(*k)))).collect())
    }
    /// The bar a walk on drawn streets is held to: no step on the terrain,
    /// and no step on a vehicle carriageway outside a crossing. Err says
    /// which count is not zero.
    pub fn on_the_street(&self) -> std::result::Result<(), String> {
        let (terrain, road) = (self.of(SurfaceKind::Terrain), self.of(SurfaceKind::Carriageway));
        if terrain == 0 && road == 0 && self.stood_on_street() > 0 {
            Ok(())
        } else {
            Err(format!("{terrain} steps on the terrain, {road} on a vehicle carriageway outside a crossing, {} stood on a drawn surface, of {}", self.stood_on_street(), self.total()))
        }
    }
}

impl std::fmt::Display for KindHistogram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let parts: Vec<String> = SurfaceKind::ALL.iter().map(|k| format!("{} {}", k.name(), self.of(*k))).collect();
        f.write_str(&parts.join(", "))
    }
}
