//! Sydney's tracked drawn-street contract
//! (`public/data/sydney/sydney-street-city.json.gz`, written by
//! `scripts/world-data/build-streets.py --city sydney --write`) against
//! Sydney's city file, read by path. No city is resolved here: the file is
//! data, whichever city this process runs. It is the file Sydney's
//! definition names (`CityId::street_contract`).
//!
//! What is held: every segment names a way of the city file (`sid`, through
//! `street_contract::way_of_street_id` and `sim_source::way_of_road_id`), a
//! vehicle way, or a way of a class the file declares flush
//! (`flushHighways`: pedestrian streets, drawn only behind
//! `--pedestrian-streets`), of the class its records carry, and neither a
//! bridge nor a tunnel; keys are unique and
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
    let flush: Vec<&str> = contract["flushHighways"].as_array().map(|a| a.iter().map(|h| h.as_str().unwrap()).collect()).unwrap_or_default();
    assert!(flush.iter().all(|h| !is_vehicle_way(h)), "a flush class is a vehicle class: {flush:?}");
    // way id -> (vehicle class, bridge or tunnel, its class), over every record of the way.
    let mut ways: BTreeMap<String, (bool, bool, String)> = BTreeMap::new();
    for r in city["roads"].as_array().unwrap() {
        let way = way_of_road_id(&id_text(&r["id"])).to_string();
        let hw = r["highway"].as_str().unwrap();
        let e = ways.entry(way).or_insert((true, false, hw.to_string()));
        e.0 &= is_vehicle_way(hw);
        e.1 |= r["bridge"].as_bool().unwrap() || r["tunnel"].as_bool().unwrap();
        assert_eq!(e.2, hw, "the records of one way disagree on its class");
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
    let mut drawn_flush = BTreeSet::new();
    let mut last: Option<&str> = None;
    for s in segments {
        let key = s["k"].as_str().unwrap();
        assert!(last.is_none_or(|l| l < key), "keys are not unique and sorted at {key}");
        last = Some(key);
        let sid = s["sid"].as_str().unwrap();
        let way = way_of_street_id(sid).unwrap_or_else(|| panic!("{key}: sid {sid} names no way id"));
        let (vehicle, structure, class) = ways.get(way).unwrap_or_else(|| panic!("{key}: way {way} is not in the city file")).clone();
        let hw = s["hw"].as_str().unwrap();
        if vehicle {
            assert!(is_vehicle_way(hw), "{key}");
        } else {
            // not a vehicle way: a way of a flush class, written with its own class.
            assert!(flush.contains(&class.as_str()) && hw == class, "{key}: way {way} ({class}, written {hw}) is neither a vehicle way nor of a flush class {flush:?}");
            drawn_flush.insert(way.to_string());
        }
        assert!(!structure, "{key}: way {way} is a bridge or a tunnel");
        assert!(key.starts_with(&format!("{sid}:")), "{key} does not name {sid}");
        assert_eq!(s["sep"].as_u64(), Some(0), "{key}");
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
    let at_grade_flush = ways.values().filter(|w| !w.0 && !w.1 && flush.contains(&w.2.as_str())).count();
    println!(
        "sydney-street-city.json.gz: {} segments of {} ways ({} of a flush class {flush:?}); the city file has {} ways, {} of them at-grade vehicle ways, {} at-grade ways of a flush class",
        segments.len(),
        drawn.len(),
        drawn_flush.len(),
        ways.len(),
        at_grade,
        at_grade_flush
    );
    assert!(drawn.len() - drawn_flush.len() <= at_grade);
    assert!(drawn_flush.len() <= at_grade_flush);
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
