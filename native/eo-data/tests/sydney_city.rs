//! Sydney's city file (`public/data/sydney/sydney-city.json.gz`, built by
//! `scripts/world-data/build-city.py`) through this crate's loaders, by
//! explicit paths: nothing here touches the process's own city, so it runs
//! beside the San Francisco tests.
//!
//! What it holds the builder to is the schema: the same loaders that read
//! San Francisco's file read this one, from the file name the city seam
//! resolves, and find the tags the simulation's reader keeps.
//!
//!   cargo test --release -p eo-data --test sydney_city

use eo_data::sim_source::{Oneway, SimSource};
use eo_data::*;
use serde_json::Value;

fn paths() -> DataPaths {
    let root = DataPaths::discover_root().expect("the repository root");
    DataPaths::for_city(root, "sydney").expect("public/data/sydney")
}

fn raw(p: &DataPaths) -> Value {
    serde_json::from_slice(&read_maybe_gzip(&p.city_file("city.json.gz")).unwrap()).unwrap()
}

#[test]
fn the_city_loader_reads_sydneys_extract() {
    let p = paths();
    assert_eq!(p.city_rel_file("city.json.gz"), "public/data/sydney/sydney-city.json.gz");
    let raw = raw(&p);
    let counts = &raw["meta"]["counts"];
    let city = City::load_at(&p, 1.0).expect("the extract alone: no footprint pack, no supplement");
    assert_eq!(city.roads.len() as u64, counts["roads"].as_u64().unwrap());
    assert_eq!(city.signals as u64, counts["signals"].as_u64().unwrap());
    assert_eq!((city.meta.counts.roads, city.meta.counts.signals), (city.roads.len(), city.signals));
    assert!(city.roads.len() > 10_000 && city.signals > 500, "{} roads, {} signals", city.roads.len(), city.signals);
    // the buildings step has not run: the file says so and the loader finds none.
    assert_eq!((city.meta.counts.detail_buildings, city.meta.counts.coarse_buildings, city.buildings.len()), (0, 0, 0));
    assert_eq!((city.merge.extract_records, city.merge.pack_records, city.merge.supplement_records), (0, 0, 0));
    assert!(city.ground_plan.is_none());

    // its own projection: the owner's centre, the same rule as every city file.
    let f = Frame::load(&p).unwrap();
    assert_eq!((f.center_lat, f.center_lon, f.m_per_deg_lat), (-33.866, 151.2085, 110_574.0));
    assert!((f.m_per_deg_lon - 111_320.0 * (-33.866f64).to_radians().cos()).abs() < 1e-6, "{}", f.m_per_deg_lon);
    assert_eq!(Frame::from_meta(&city.meta), f);

    // every road point is inside the extent the file declares (ways are cut on its edge).
    let e = &raw["meta"]["extent"];
    let (min_x, max_x, min_z, max_z) = (e["minX"].as_f64().unwrap(), e["maxX"].as_f64().unwrap(), e["minZ"].as_f64().unwrap(), e["maxZ"].as_f64().unwrap());
    let (lat, lon) = f.unproject(min_x, max_z);
    assert!((lat - e["minLat"].as_f64().unwrap()).abs() < 1e-7 && (lon - e["minLon"].as_f64().unwrap()).abs() < 1e-7, "south-west corner at {lat}, {lon}");
    for r in &city.roads {
        assert!(r.points64.len() >= 2, "road {} has {} points", r.id, r.points64.len());
        for q in &r.points64 {
            assert!(q[0] >= min_x - 0.051 && q[0] <= max_x + 0.051 && q[1] >= min_z - 0.051 && q[1] <= max_z + 0.051, "road {} at {q:?} is outside the extent", r.id);
        }
    }
    // one record per id.
    let mut ids: Vec<&str> = city.roads.iter().map(|r| r.id.as_str()).collect();
    ids.sort_unstable();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "road ids repeat");

    // the street value the scene build requires is the game's own, read by the
    // builder from eo-street's options: equal to it, and typed nowhere.
    let options: Value = serde_json::from_slice(&std::fs::read(native_dir().join("eo-street/data/street-options.json")).unwrap()).unwrap();
    let lift = city.meta.street_design.as_ref().and_then(|d| d.road_surface_lift).expect("meta.streetDesign.roadSurfaceLift");
    assert_eq!(lift, options["options"]["roadLift"].as_f64().unwrap());

    // a harbour city's roads: classes San Francisco's file never had are kept
    // and are not carriageways; grade separation is the file's own tags.
    let class = |c: &str| city.roads.iter().filter(|r| r.highway == c).count();
    assert!(class("steps") > 1000 && class("corridor") > 100, "{} steps, {} corridors", class("steps"), class("corridor"));
    assert!(!standards::is_vehicle_way("steps") && !standards::is_vehicle_way("corridor") && !standards::is_vehicle_way("busway"));
    let vehicle: Vec<&Road> = city.roads.iter().filter(|r| standards::is_vehicle_way(&r.highway)).collect();
    assert!(vehicle.len() > 5000, "{} vehicle ways", vehicle.len());
    assert!(vehicle.iter().filter(|r| r.tunnel).count() > 100 && vehicle.iter().filter(|r| r.bridge).count() > 150);
    let (lo, hi) = city.roads.iter().fold((0, 0), |(lo, hi), r| (lo.min(r.layer), hi.max(r.layer)));
    assert!(lo <= -3 && hi >= 2, "layers {lo}..{hi}");
}

#[test]
fn the_simulations_reader_finds_sydneys_tags() {
    let p = paths();
    let raw = raw(&p);
    let sim = SimSource::load(&p).unwrap();
    let records = raw["roads"].as_array().unwrap();
    assert_eq!(sim.roads.len(), records.len());
    assert_eq!(sim.signals.len() as u64, raw["meta"]["counts"]["signals"].as_u64().unwrap());
    // one-way ways, and every roundabout among them (the record's `junction`).
    let forward = sim.roads.iter().filter(|r| r.oneway == Oneway::Forward).count();
    assert!(forward > 2000, "{forward} one-way ways");
    let mut roundabouts = 0;
    for (r, rec) in sim.roads.iter().zip(records) {
        assert_eq!(r.id, RecordId::deserialize_key(&rec["id"]));
        if rec.get("junction").and_then(Value::as_str) == Some("roundabout") {
            roundabouts += 1;
            assert_ne!(r.oneway, Oneway::Both, "roundabout {} is two-way", r.id);
        }
        // `lanes` is the way's own tag or nothing: no class default in the file.
        assert_eq!(r.lanes.map(|l| l as u64), rec.get("lanes").and_then(Value::as_u64), "road {}", r.id);
        // the sidewalk tag, with the per-side keys folded into it.
        assert_eq!(r.sidewalk, rec["sidewalk"].as_str().unwrap());
        if rec.get("sidewalkFolded").is_some() {
            assert!(!r.sidewalk.is_empty() && ["sidewalk:left", "sidewalk:right", "sidewalk:both"].iter().any(|k| rec.get(*k).is_some()), "road {}", r.id);
        }
    }
    assert!(roundabouts > 50, "{roundabouts} roundabout ways");
    assert!(sim.roads.iter().any(|r| r.lanes.is_none() && standards::is_vehicle_way(&r.highway)));
    assert!(sim.roads.iter().any(|r| r.sidewalk == "separate") && sim.roads.iter().any(|r| r.sidewalk == "both"));
    // posted limits are OpenStreetMap's: bare numbers, which the standards reader takes as km/h.
    let posted: Vec<&str> = sim.roads.iter().map(|r| r.maxspeed.as_str()).filter(|m| !m.is_empty()).collect();
    assert!(posted.len() > 2000 && posted.iter().all(|m| !m.contains("mph")), "{} posted limits", posted.len());
    assert_eq!(standards::parse_speed_limit_kmh("40"), standards::parse_speed_limit_kmh("40 km/h"));
}

/// A record id as the loaders key it (`RecordId::key`).
trait DeserializeKey {
    fn deserialize_key(v: &Value) -> String;
}

impl DeserializeKey for RecordId {
    fn deserialize_key(v: &Value) -> String {
        serde_json::from_value::<RecordId>(v.clone()).unwrap().key()
    }
}
