//! Sydney's land rings (`public/data/sydney/sydney-city.json.gz`, `boundary`)
//! through the engine's own shoreline oracle: the 2 m parity rows of
//! `eo_water::shoreline::Oracle`, not a copy of them.
//!
//! The named probe points are in the city's builder config
//! (`scripts/world-data/cities/sydney.json`, `shorelineProbes`). They were
//! typed before any ring was built. A probe that turned out wrong keeps its
//! place there with a `miss` note, and this test holds it to that note: a
//! missed probe that starts to agree, or an agreeing one that stops, fails.
//!
//!   cargo test --release -p eo-water --test sydney_shoreline

use eo_data::DataPaths;
use eo_water::shoreline::{Oracle, WATER_APRON_M};
use serde_json::Value;

struct Sydney {
    city: Value,
    config: Value,
    frame: eo_data::Frame,
    boundary: Vec<Vec<f64>>,
}

fn sydney() -> Sydney {
    let root = DataPaths::discover_root().expect("the repository root");
    let paths = DataPaths::for_city(&root, "sydney").expect("public/data/sydney");
    let file = paths.city_file("city.json.gz");
    assert!(file.ends_with("public/data/sydney/sydney-city.json.gz"), "{}", file.display());
    let city: Value = serde_json::from_slice(&eo_data::read_maybe_gzip(&file).unwrap()).unwrap();
    let config: Value = serde_json::from_slice(&std::fs::read(root.join("scripts/world-data/cities/sydney.json")).unwrap()).unwrap();
    // the rings as the file holds them (real metres; `eo_water::load_boundary`
    // would put them on this process's ground plan, San Francisco's).
    let boundary: Vec<Vec<f64>> = serde_json::from_value(city["boundary"].clone()).unwrap();
    let frame = eo_data::Frame::load(&paths).expect("the projection in the city file's meta");
    Sydney { city, config, frame, boundary }
}

fn project(f: &eo_data::Frame, lat: f64, lon: f64) -> (f64, f64) {
    ((lon - f.center_lon) * f.m_per_deg_lon, -(lat - f.center_lat) * f.m_per_deg_lat)
}

#[test]
fn the_named_probes_are_land_or_water_as_recorded() {
    let s = sydney();
    let oracle = Oracle::citywide(&s.boundary).expect("land rings");
    let probes = s.config["shorelineProbes"]["points"].as_array().unwrap();
    assert!(probes.len() >= 12, "the probe list shrank to {}", probes.len());
    let (mut first, mut first_ok, mut misses) = (0, 0, vec![]);
    for p in probes {
        let name = p["name"].as_str().unwrap();
        let (lat, lon, want_land) = (p["lat"].as_f64().unwrap(), p["lon"].as_f64().unwrap(), p["land"].as_bool().unwrap());
        let (x, z) = project(&s.frame, lat, lon);
        let agrees = oracle.is_land(x, z) == want_land;
        let recorded_miss = p.get("miss").is_some();
        if p.get("addedAfter").is_none() {
            first += 1;
            first_ok += agrees as usize;
        }
        if !agrees {
            misses.push(name.to_string());
        }
        assert_eq!(
            agrees, !recorded_miss,
            "{name} ({lat}, {lon}) at ({x:.1}, {z:.1}): the config says {}, the oracle says {}; the config records {}",
            if want_land { "land" } else { "water" },
            if oracle.is_land(x, z) { "land" } else { "water" },
            if recorded_miss { "a miss here" } else { "no miss here" }
        );
    }
    eprintln!("sydney shoreline: {first_ok} of {first} probes fixed before the build agree with the oracle; misses: {misses:?}");
    // the builder's own mirror of the oracle said the same of every probe.
    let mirrored = s.city["meta"]["shoreline"]["selfCheck"]["probes"].as_array().unwrap();
    assert_eq!(mirrored.len(), probes.len());
    for (m, p) in mirrored.iter().zip(probes) {
        assert_eq!(m["name"], p["name"]);
        let (x, z) = project(&s.frame, p["lat"].as_f64().unwrap(), p["lon"].as_f64().unwrap());
        assert_eq!(m["got"].as_str().unwrap() == "land", oracle.is_land(x, z), "{}: the builder's mirror and the oracle differ", p["name"]);
    }
}

#[test]
fn the_rings_are_closed_kept_whole_and_reach_one_apron_past_the_extent() {
    let s = sydney();
    assert_eq!(s.config["landApronM"].as_f64().unwrap(), WATER_APRON_M, "the builder's land apron is the engine's WATER_APRON_M");
    assert_eq!(s.city["meta"]["boundaryRings"].as_u64().unwrap() as usize, s.boundary.len());
    for (i, r) in s.boundary.iter().enumerate() {
        assert!(r.len() >= 8 && r.len() % 2 == 0, "ring {i}: {} numbers", r.len());
        assert!(r.iter().all(|v| v.is_finite()), "ring {i}");
        assert_eq!((r[0], r[1]), (r[r.len() - 2], r[r.len() - 1]), "ring {i} is not closed by its first point");
    }
    // no ring is out of the citywide oracle's reach or outside its region.
    let oracle = Oracle::citywide(&s.boundary).unwrap();
    assert_eq!(oracle.ring_count, s.boundary.len());
    // the region is the extent, the builder's apron, then the oracle's own.
    let e = &s.city["meta"]["extent"];
    let (min_x, max_x, min_z, max_z) = (e["minX"].as_f64().unwrap(), e["maxX"].as_f64().unwrap(), e["minZ"].as_f64().unwrap(), e["maxZ"].as_f64().unwrap());
    let r = oracle.region;
    for (got, want) in [(r.min_x, min_x - 2.0 * WATER_APRON_M), (r.max_x, max_x + 2.0 * WATER_APRON_M), (r.min_z, min_z - 2.0 * WATER_APRON_M), (r.max_z, max_z + 2.0 * WATER_APRON_M)] {
        assert!((got - want).abs() <= 0.1, "region edge {got} against {want}");
    }
    // the extent's corners project where the file says (the frame is the file's own).
    let (x, z) = project(&s.frame, e["minLat"].as_f64().unwrap(), e["minLon"].as_f64().unwrap());
    assert!((x - min_x).abs() < 1e-3 && (z - max_z).abs() < 1e-3, "south-west corner at ({x}, {z})");
}

#[test]
fn the_extent_is_a_harbour_city_about_a_third_water() {
    let s = sydney();
    let oracle = Oracle::citywide(&s.boundary).unwrap();
    let e = &s.city["meta"]["extent"];
    let (min_x, max_x, min_z, max_z) = (e["minX"].as_f64().unwrap(), e["maxX"].as_f64().unwrap(), e["minZ"].as_f64().unwrap(), e["maxZ"].as_f64().unwrap());
    // a 10 m lattice over the extent, offset off the row centres.
    let (mut land, mut n) = (0usize, 0usize);
    let mut z = min_z + 5.3;
    while z < max_z {
        let mut x = min_x + 5.3;
        while x < max_x {
            n += 1;
            land += oracle.is_land(x, z) as usize;
            x += 10.0;
        }
        z += 10.0;
    }
    let share = land as f64 / n as f64;
    // what the builder measured on its own sample points against the exact
    // polygons (meta.shoreline.selfCheck), within a hundredth.
    let built = s.city["meta"]["shoreline"]["selfCheck"]["sampleLandShare"].as_f64().unwrap();
    eprintln!("sydney shoreline: land share of the extent {share:.4} on {n} lattice points (the builder's sample: {built:.4})");
    assert!((share - built).abs() < 0.01, "land share {share:.4} against the builder's {built:.4}");
    assert!(share > 0.5 && share < 0.8, "land share {share:.4}");
}
