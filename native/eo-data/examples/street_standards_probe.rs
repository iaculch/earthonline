//! What this crate's street standards give for a list of questions, as JSON:
//! the Rust side of the agreement test of the street-contract builder
//! (`scripts/world-data/tests/test_streets.py`), which computes the same
//! answers in Python and fails on any difference.
//!
//!   cargo run --release -q -p eo-data --example street_standards_probe < request.json
//!
//! The request, on standard input:
//!
//!   {"cities": ["sf", "sydney"],
//!    "ids": [["travel-lane-width-state-highway-min", ""], ["ramp-shoulder-width", "right"]],
//!    "ways": [["primary", "Skyline Boulevard", "45 mph"]],
//!    "classes": ["footway", "service"],
//!    "maxspeeds": ["40", "25 mph"]}
//!
//! The answer names, per city, the table file the city reads
//! (`standards::table_file`) and each id's metric value through
//! `CaStandards` (a scalar where the key is empty, else the number under the
//! key; null where the table has no verified number or the city may not read
//! it); per way (class, name, maxspeed) whether it is a State route and its
//! class lane width (`CaStandards::class_lane_width`); per class whether it
//! is a vehicle way (`standards::is_vehicle_way`); per maxspeed its km/h
//! (`standards::parse_speed_limit_kmh`); the three lane ids; and the classes
//! of this file's own probe list that are vehicle ways, so a class Rust maps
//! and the request forgot is still seen.

use anyhow::{Context, Result};
use eo_data::standards::{self, CITY_LANE_ID, STATE_LANE_ID, STATE_URBAN_LANE_ID};
use eo_data::{CaStandards, DataPaths, Road};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;

/// Every OpenStreetMap highway class a city file of this repository may
/// carry (`meta.roadRecords.classes` of a built city file) and the frozen
/// contract's, asked of `is_vehicle_way` whatever the request lists.
const PROBE_CLASSES: &[&str] = &[
    "motorway", "trunk", "primary", "secondary", "tertiary", "unclassified", "residential", "service", "living_street", "motorway_link", "trunk_link",
    "primary_link", "secondary_link", "tertiary_link", "residential_link", "footway", "path", "cycleway", "pedestrian", "steps", "corridor", "track",
    "bridleway", "busway", "platform", "road", "construction",
];

#[derive(Deserialize)]
struct Request {
    cities: Vec<String>,
    #[serde(default)]
    ids: Vec<(String, String)>,
    #[serde(default)]
    ways: Vec<(String, String, String)>,
    #[serde(default)]
    classes: Vec<String>,
    #[serde(default)]
    maxspeeds: Vec<String>,
}

fn main() -> Result<()> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    let req: Request = serde_json::from_str(&text).context("the request on standard input")?;
    let root = DataPaths::discover_root()?;
    let mut cities = serde_json::Map::new();
    for id in &req.cities {
        let paths = DataPaths::for_city(&root, id)?;
        let table = standards::table_file(&paths)?;
        let ca = CaStandards::load(&paths)?;
        let ids: Vec<Value> = req
            .ids
            .iter()
            .map(|(id, key)| {
                let v = if key.is_empty() { ca.metric(id) } else { ca.metric_key(id, key) };
                json!([id, key, v.ok()])
            })
            .collect();
        let ways: Vec<Value> = req
            .ways
            .iter()
            .map(|(highway, name, maxspeed)| {
                let road = Road { id: String::new(), name: name.clone(), highway: highway.clone(), lanes: 1, maxspeed: maxspeed.clone(), bridge: false, tunnel: false, layer: 0, points: vec![], points64: vec![] };
                let hw = highway.trim().to_ascii_lowercase();
                json!([highway, name, maxspeed, standards::is_sf_state_route(&hw, name), ca.class_lane_width(&road).ok()])
            })
            .collect();
        let rel = table.strip_prefix(&root).unwrap_or(&table).to_string_lossy().replace('\\', "/");
        cities.insert(id.clone(), json!({"tableFile": rel, "ids": ids, "ways": ways}));
    }
    let classes: Vec<Value> = req.classes.iter().map(|c| json!([c, standards::is_vehicle_way(c)])).collect();
    let maxspeeds: Vec<Value> = req.maxspeeds.iter().map(|m| json!([m, standards::parse_speed_limit_kmh(m)])).collect();
    let own: Vec<&str> = PROBE_CLASSES.iter().copied().filter(|c| standards::is_vehicle_way(c)).collect();
    let out = json!({
        "cities": cities,
        "classes": classes,
        "maxspeeds": maxspeeds,
        "laneIds": {"city": CITY_LANE_ID, "stateRoute": STATE_LANE_ID, "stateRouteUrbanLowSpeed": STATE_URBAN_LANE_ID},
        "vehicleClassesOfTheProbeList": own,
        "probeClasses": PROBE_CLASSES,
    });
    println!("{}", serde_json::to_string(&out)?);
    Ok(())
}
