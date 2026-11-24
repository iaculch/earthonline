//! Sydney's lots-and-parks file and the pier layers of its citywide map
//! (`public/data/sydney/sydney-lots-parks.json.gz`,
//! `sydney-map-citywide.json.gz`, built by `scripts/world-data/build-city.py`)
//! through the loaders that read San Francisco's, by explicit paths.
//!
//! What it holds the builder to is the schema: the same readers find the
//! greens, the car parks, the inland water, the beaches and the piers the
//! files say they hold. It says nothing of how any of them is drawn: the
//! landmark set, which builds decks on piers, is San Francisco's pack.
//!
//!   cargo test --release -p eo-landmarks --test sydney_areas

use eo_data::DataPaths;
use serde_json::Value;

fn paths() -> DataPaths {
    // real size: the loaders multiply by the process's ground-plan scale.
    eo_data::groundscale::pin(1.0);
    let root = DataPaths::discover_root().expect("the repository root");
    DataPaths::for_city(root, "sydney").expect("public/data/sydney")
}

fn raw(p: &DataPaths, kind: &str) -> Value {
    serde_json::from_slice(&eo_data::read_maybe_gzip(&p.city_file(kind)).unwrap()).unwrap()
}

fn project(f: &eo_data::Frame, lat: f64, lon: f64) -> (f64, f64) {
    ((lon - f.center_lon) * f.m_per_deg_lon, -(lat - f.center_lat) * f.m_per_deg_lat)
}

fn area(ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    (0..n).map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1]).sum::<f64>().abs() / 2.0
}

fn inside(ring: &[[f64; 2]], x: f64, z: f64) -> bool {
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (a, c) = (ring[i], ring[j]);
        if (a[1] > z) != (c[1] > z) && x < (c[0] - a[0]) * (z - a[1]) / (c[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[test]
fn the_area_loaders_read_sydneys_greens_car_parks_and_water() {
    let p = paths();
    assert_eq!(p.city_rel_file("lots-parks.json.gz"), "public/data/sydney/sydney-lots-parks.json.gz");
    let file = raw(&p, "lots-parks.json.gz");
    let counts = &file["meta"]["counts"];
    let n = |k: &str| counts[k].as_u64().unwrap() as usize;

    let (greens, water) = eo_landmarks::plaza::load_areas(&p).unwrap();
    let lots = eo_landmarks::grove::load_lots(&p).unwrap();
    let beaches = eo_landmarks::shore::load_beaches(&p).unwrap();
    assert_eq!((greens.len(), water.len(), lots.len()), (n("greens"), n("water"), n("lots")));
    assert_eq!(beaches.len() as u64, counts["greensByKind"]["beach"].as_u64().unwrap());
    assert_eq!(eo_water::load_beaches(&p).unwrap().len(), beaches.len());
    assert!(greens.len() > 2000 && lots.len() > 300 && water.len() > 50, "{} greens, {} car parks, {} water bodies", greens.len(), lots.len(), water.len());

    // every ground the file writes is one the ground cover knows, and every
    // kind with trees is one its tree rule knows.
    for g in &greens {
        assert!(["vegetated", "paved", "mixed", "sand", "bare", "rock"].contains(&g.ground.as_str()), "{}: ground {}", g.id, g.ground);
        assert!(g.polygon.len() >= 3 && g.polygon.iter().all(|q| q[0].is_finite() && q[1].is_finite()), "{}", g.id);
    }
    for kind in ["park", "garden", "wood", "scrub", "grass"] {
        assert!(eo_landmarks::ground_cover::tree_class_of(kind) > 0 && greens.iter().any(|g| g.kind == kind), "{kind}");
    }

    // every area is inside the extent the city file declares (cut on its edge).
    let city = raw(&p, "city.json.gz");
    let e = &city["meta"]["extent"];
    let (min_x, max_x, min_z, max_z) = (e["minX"].as_f64().unwrap(), e["maxX"].as_f64().unwrap(), e["minZ"].as_f64().unwrap(), e["maxZ"].as_f64().unwrap());
    for q in greens.iter().chain(&water).flat_map(|a| a.polygon.iter()).chain(lots.iter().flatten()) {
        assert!(q[0] >= min_x - 0.051 && q[0] <= max_x + 0.051 && q[1] >= min_z - 0.051 && q[1] <= max_z + 0.051, "{q:?} is outside the extent");
    }

    // the city's large greens are there, by the place each is: a point typed
    // from general knowledge of the city, projected by the city's own frame.
    let frame = eo_data::Frame::load(&p).unwrap();
    for (name, lat, lon, min_m2) in [
        ("Royal Botanic Garden", -33.8642, 151.2166, 200_000.0),
        ("The Domain", -33.8690, 151.2165, 50_000.0),
        ("Hyde Park", -33.8731, 151.2113, 50_000.0),
        ("Barangaroo Reserve", -33.8570, 151.2015, 40_000.0),
        ("Observatory Hill", -33.8590, 151.2050, 10_000.0),
    ] {
        let (x, z) = project(&frame, lat, lon);
        let best = greens.iter().filter(|g| inside(&g.polygon, x, z)).map(|g| area(&g.polygon)).fold(0.0, f64::max);
        assert!(best >= min_m2, "{name}: the largest green at ({lat}, {lon}) is {best:.0} m2");
    }
    // inland water stands on land: the Chinese Garden's lake.
    let (x, z) = project(&frame, -33.8765, 151.2028);
    assert!(water.iter().any(|w| inside(&w.polygon, x, z)), "no inland water at the Chinese Garden of Friendship");
}

#[test]
fn the_pier_loaders_read_sydneys_wharves() {
    let p = paths();
    assert_eq!(p.city_rel_file("map-citywide.json.gz"), "public/data/sydney/sydney-map-citywide.json.gz");
    let file = raw(&p, "map-citywide.json.gz");
    let counts = &file["meta"]["counts"];
    let rings = eo_landmarks::waterfront::load_pier_rings(&p).unwrap();
    let lines = eo_landmarks::floating_docks::load_pier_lines(&p).unwrap();
    assert_eq!((rings.len() as u64, lines.len() as u64), (counts["piers"].as_u64().unwrap(), counts["pierLines"].as_u64().unwrap()));
    assert!(rings.len() > 300 && lines.len() > 10, "{} pier rings, {} pier lines", rings.len(), lines.len());
    let total: f64 = rings.iter().map(|r| area(r)).sum();
    let want = counts["piersAreaM2"].as_f64().unwrap();
    assert!((total - want).abs() < 0.02 * want, "pier rings cover {total:.0} m2, the file says {want}");

    // most stand over the water of the city's own land rings; the wharves of
    // Walsh Bay and Circular Quay are among them (points typed from general
    // knowledge of the harbour).
    let oracle = eo_water::shoreline::Oracle::citywide(&eo_water::load_boundary(&p).unwrap()).unwrap();
    let wet = rings.iter().filter(|r| {
        let n = r.len() as f64;
        let (cx, cz) = r.iter().fold((0.0, 0.0), |(x, z), q| (x + q[0] / n, z + q[1] / n));
        oracle.is_water(cx, cz)
    });
    assert!(wet.count() * 10 >= rings.len() * 8, "fewer than eight piers in ten stand over water");
    let frame = eo_data::Frame::load(&p).unwrap();
    for (name, lat, lon) in [("Walsh Bay, Pier 2/3", -33.8556, 151.2052), ("Circular Quay, Wharf 4", -33.8603, 151.2110)] {
        let (x, z) = project(&frame, lat, lon);
        let near = rings.iter().any(|r| r.iter().any(|q| (q[0] - x).hypot(q[1] - z) < 120.0));
        assert!(near, "no pier within 120 m of {name}");
    }
}
