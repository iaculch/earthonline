//! Sydney's street contract against the tables compiled into this crate for
//! San Francisco.
//!
//! Sydney's contract (`public/data/sydney/sydney-street-city.json.gz`) names
//! each segment's way `sf-street-<OpenStreetMap way id>`, the one form the
//! street and props code parses, and Sydney has streets that share a name
//! with one of San Francisco's (a Market Street, for one). The survey tables
//! of this crate are keyed by exactly those two things: way ids under the
//! `sf-street-` prefix (the closed ways and turn lanes of the parking
//! export; the trolley-wire, distribution and lantern ways and the observed
//! blocks of the overhead export) and, inside the placement, street names
//! (`overhead.rs` joins runs of one street name, `parking_rules.rs` reads
//! "the same street" from a name). The name joins only ever compare entries
//! of the one contract loaded. This holds the rest:
//!
//!   * no way of Sydney's contract is in a San Francisco table, loaded in
//!     full (an OpenStreetMap way id is one way in the world; this fails if
//!     a builder ever wrote another kind of number after the prefix);
//!   * what a city without the street survey loads holds no way id and no
//!     street name at all, so nothing of San Francisco's can meet a Sydney
//!     street by its name.
//!
//! The contract is read by path; no city is resolved.
//!
//!   cargo test --release -p eo-props --test sydney_names -- --nocapture

use eo_props::overhead::OverheadJs;
use eo_props::parking_rules::ParkingJs;
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

const WAY_TABLES: [&str; 4] = ["trolleyWireYes", "distributionWays", "lanternWays", "observed"];

fn contract() -> Value {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().join("public/data/sydney/sydney-street-city.json.gz");
    let mut s = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(&file).unwrap()).read_to_string(&mut s).unwrap();
    serde_json::from_str(&s).unwrap()
}

/// Every string and every whole number of a JSON value, as text.
fn leaves(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::String(s) => {
            out.insert(s.clone());
        }
        Value::Number(n) if n.is_u64() => {
            out.insert(n.to_string());
        }
        Value::Array(a) => a.iter().for_each(|x| leaves(x, out)),
        Value::Object(o) => o.iter().for_each(|(k, x)| {
            out.insert(k.clone());
            leaves(x, out)
        }),
        _ => {}
    }
}

#[test]
fn no_san_francisco_table_meets_a_sydney_street() {
    let c = contract();
    let segments = c["segments"].as_array().unwrap();
    let sids: BTreeSet<String> = segments.iter().map(|s| s["sid"].as_str().unwrap().to_string()).collect();
    let ways: BTreeSet<String> = sids.iter().map(|s| s.rsplit('-').next().unwrap().to_string()).collect();
    let names: BTreeSet<String> = segments.iter().map(|s| s["n"].as_str().unwrap().to_lowercase()).filter(|n| !n.is_empty()).collect();
    assert!(sids.len() > 1000 && names.len() > 100, "the contract is read");

    // San Francisco's tables in full: no way of Sydney's is in one.
    let parking = ParkingJs::load_with(true).unwrap();
    assert!(!parking.closed_ways.is_empty() && !parking.turn_lanes.is_empty());
    assert!(parking.closed_ways.iter().all(|w| w.starts_with("sf-street-")) && parking.turn_lanes.keys().all(|w| w.starts_with("sf-street-")), "the tables are keyed as the contract's sid is written");
    for sid in &sids {
        assert!(!parking.closed_ways.contains(sid), "{sid} is a closed way of San Francisco's parking export");
        assert!(!parking.turn_lanes.contains_key(sid), "{sid} has San Francisco turn lanes");
    }
    let overhead = OverheadJs::load_with(true).unwrap();
    let mut full = BTreeSet::new();
    for k in WAY_TABLES {
        assert!(!overhead.tables[k].as_array().unwrap().is_empty(), "{k}");
        leaves(&overhead.tables[k], &mut full);
    }
    let shared_ways: Vec<&String> = ways.iter().filter(|w| full.contains(*w) || full.contains(&format!("sf-street-{w}"))).collect();
    assert!(shared_ways.is_empty(), "ways of Sydney's contract in San Francisco's overhead tables: {shared_ways:?}");
    // names the two cities share, were the tables loaded for Sydney (they are not: below).
    let shared_names = full.iter().filter(|s| names.contains(&s.to_lowercase())).count();

    // what a city without the survey loads: no way id and no street name to meet.
    let parking = ParkingJs::load_with(false).unwrap();
    assert!(parking.closed_ways.is_empty() && parking.turn_lanes.is_empty() && parking.overlays.is_empty() && parking.lot_frontages.is_empty());
    let overhead = OverheadJs::load_with(false).unwrap();
    let mut bare = BTreeSet::new();
    leaves(&overhead.tables, &mut bare);
    for k in WAY_TABLES {
        assert!(overhead.tables[k].as_array().unwrap().is_empty(), "{k}");
    }
    let met: Vec<&String> = bare.iter().filter(|s| names.contains(&s.to_lowercase()) || sids.contains(*s) || (s.len() > 6 && ways.contains(*s))).collect();
    assert!(met.is_empty(), "a table loaded without the survey holds a Sydney street name or way: {met:?}");
    println!(
        "Sydney's contract: {} ways, {} street names; San Francisco's overhead way tables in full hold {} of those names as text and none of the ways; without the survey every such table is empty",
        ways.len(),
        names.len(),
        shared_names
    );
}
