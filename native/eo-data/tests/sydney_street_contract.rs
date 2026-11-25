//! Sydney's tracked drawn-street contract
//! (`public/data/sydney/sydney-street-city.json.gz`, written by
//! `scripts/world-data/build-streets.py --city sydney --write`) against
//! Sydney's city file, read by path. No city is resolved here: the file is
//! data, whichever city this process runs, and Sydney's definition does not
//! name it yet (`CityId::street_contract` is still None for Sydney).
//!
//! What is held: every segment names a way of the city file (`sid`, through
//! `street_contract::way_of_street_id` and `sim_source::way_of_road_id`), a
//! vehicle way that is neither a bridge nor a tunnel; keys are unique and
//! sorted; every point is inside the city file's extent; no segment is
//! marked grade-separated; the reader the simulation uses
//! (`street_contract::drawn_way_ids_in`) gives the same ways. The counts
//! come from the two files, never from a number typed here. Nothing here
//! says how a street looks, and every width in the file is an estimate.
//!
//!   cargo test --release -p eo-data --test sydney_street_contract -- --nocapture

use eo_data::sim_source::way_of_road_id;
use eo_data::standards::is_vehicle_way;
use eo_data::street_contract::{drawn_way_ids_in, way_of_street_id};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-data is two levels down").join("public/data/sydney").join(name)
}

fn json(name: &str) -> Value {
    serde_json::from_slice(&eo_data::read_maybe_gzip(&data(name)).unwrap()).unwrap()
}

/// A road record's id as text (a number, or `<way>-p<n>` for a further piece).
fn id_text(v: &Value) -> String {
    v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())
}

#[test]
fn every_segment_is_an_at_grade_vehicle_way_of_the_city_file() {
    let city = json("sydney-city.json.gz");
    let contract = json("sydney-street-city.json.gz");
    // way id -> (vehicle class, bridge or tunnel), over every record of the way.
    let mut ways: BTreeMap<String, (bool, bool)> = BTreeMap::new();
    for r in city["roads"].as_array().unwrap() {
        let way = way_of_road_id(&id_text(&r["id"])).to_string();
        let e = ways.entry(way).or_insert((true, false));
        e.0 &= is_vehicle_way(r["highway"].as_str().unwrap());
        e.1 |= r["bridge"].as_bool().unwrap() || r["tunnel"].as_bool().unwrap();
    }
    let extent = &city["meta"]["extent"];
    // the city file writes a coordinate to a tenth of a metre: a vertex cut on the extent's edge may round that far past it.
    let tenth = |k: &str, up: bool| {
        let v = extent[k].as_f64().unwrap() * 10.0;
        (if up { v.ceil() } else { v.floor() }) / 10.0
    };
    let (x0, x1, z0, z1) = (tenth("minX", false), tenth("maxX", true), tenth("minZ", false), tenth("maxZ", true));
    let segments = contract["segments"].as_array().unwrap();
    assert!(!segments.is_empty());
    let mut drawn = BTreeSet::new();
    let mut last: Option<&str> = None;
    for s in segments {
        let key = s["k"].as_str().unwrap();
        assert!(last.is_none_or(|l| l < key), "keys are not unique and sorted at {key}");
        last = Some(key);
        let sid = s["sid"].as_str().unwrap();
        let way = way_of_street_id(sid).unwrap_or_else(|| panic!("{key}: sid {sid} names no way id"));
        let (vehicle, structure) = *ways.get(way).unwrap_or_else(|| panic!("{key}: way {way} is not in the city file"));
        assert!(vehicle, "{key}: way {way} is not a vehicle way");
        assert!(!structure, "{key}: way {way} is a bridge or a tunnel");
        assert!(key.starts_with(&format!("{sid}:")), "{key} does not name {sid}");
        assert_eq!(s["sep"].as_u64(), Some(0), "{key}");
        assert!(is_vehicle_way(s["hw"].as_str().unwrap()), "{key}");
        let p: Vec<f64> = s["p"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert_eq!(p.len(), 4, "{key}");
        assert!((p[0], p[1]) != (p[2], p[3]), "{key}: no length");
        for q in p.chunks(2) {
            assert!((x0..=x1).contains(&q[0]) && (z0..=z1).contains(&q[1]), "{key}: ({}, {}) is outside the extent", q[0], q[1]);
        }
        drawn.insert(way.to_string());
    }
    // the simulation's reader gives the same ways.
    assert_eq!(drawn_way_ids_in(&data("sydney-street-city.json.gz")).unwrap(), drawn);
    // every junction record lies on a segment end.
    let ends: BTreeSet<(u64, u64)> = segments
        .iter()
        .flat_map(|s| {
            let p = s["p"].as_array().unwrap();
            [(p[0].as_f64().unwrap().to_bits(), p[1].as_f64().unwrap().to_bits()), (p[2].as_f64().unwrap().to_bits(), p[3].as_f64().unwrap().to_bits())]
        })
        .collect();
    for i in contract["intersections"].as_array().unwrap() {
        assert!(ends.contains(&(i["x"].as_f64().unwrap().to_bits(), i["z"].as_f64().unwrap().to_bits())), "junction record {} is on no segment end", i["id"]);
    }
    let at_grade = ways.values().filter(|w| w.0 && !w.1).count();
    println!("sydney-street-city.json.gz: {} segments of {} ways; the city file has {} ways, {} of them at-grade vehicle ways", segments.len(), drawn.len(), ways.len(), at_grade);
    assert!(drawn.len() <= at_grade);
}

/// The NOTICE beside the file records the file's bytes and the extract the
/// sources lock pins (the full check is `scripts/verify/verify-city-data.py`).
#[test]
fn the_notice_names_the_extract_the_lock_pins() {
    let notice = std::fs::read_to_string(data("sydney-street-city.NOTICE.txt")).unwrap();
    let lock: Value = serde_json::from_slice(&std::fs::read(data("../../../scripts/world-data/cities/sydney.sources.lock.json")).unwrap()).unwrap();
    let pinned = lock["sources"]["osm-extract"]["sha256"].as_str().unwrap();
    assert!(notice.contains(&format!("Source sha256: {pinned}")), "the NOTICE does not name the pinned extract");
    let bytes = std::fs::metadata(data("sydney-street-city.json.gz")).unwrap().len();
    assert!(notice.contains(&format!("(sydney-street-city.json.gz, {bytes} bytes)")), "the NOTICE does not record the file's size");
    for needed in ["ODbL", "OpenStreetMap contributors", "WIDTHS ARE ESTIMATES"] {
        assert!(notice.contains(needed), "{needed}");
    }
}
