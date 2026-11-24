//! Sydney's elevation grid against its land rings, through the engine's own
//! shoreline oracle: the sea must meet the shore where the rings say it does.
//!
//! `scripts/world-data/build-terrain.py` decides land or water per cell with
//! a Python copy of the oracle. This test asks the oracle itself, at every
//! cell centre: a ground cell exactly where the rings say land, a seabed cell
//! exactly where they say water.
//!
//!   cargo test --release -p eo-water --test sydney_terrain

use eo_data::{DataPaths, ElevationGrid};
use eo_water::shoreline::Oracle;
use serde_json::Value;

#[test]
fn every_cell_is_ground_or_seabed_as_the_rings_say() {
    let root = DataPaths::discover_root().expect("the repository root");
    let paths = DataPaths::for_city(&root, "sydney").expect("public/data/sydney");
    let city: Value = serde_json::from_slice(&eo_data::read_maybe_gzip(&paths.city_file("city.json.gz")).unwrap()).unwrap();
    // the rings as the file holds them (real metres), and the grid as surveyed.
    let boundary: Vec<Vec<f64>> = serde_json::from_value(city["boundary"].clone()).unwrap();
    let oracle = Oracle::citywide(&boundary).expect("land rings");
    let g = ElevationGrid::decode(&eo_data::read_maybe_gzip(&paths.city_file("elevation.bin.gz")).unwrap()).expect("the EOEL container");
    let m = &g.meta;
    let (mut land, mut water) = (0usize, 0usize);
    for cz in 0..m.height {
        for cx in 0..m.width {
            let (x, z) = (m.origin_x + (cx as f64 + 0.5) * m.cell_size, m.origin_z + (cz as f64 + 0.5) * m.cell_size);
            let ground = g.is_lidar_ground_cell(cx, cz);
            assert_eq!(ground, oracle.is_land(x, z), "cell {cx}, {cz} at ({x}, {z}): the grid holds {}, the rings say {}", if ground { "ground" } else { "seabed" }, if oracle.is_land(x, z) { "land" } else { "water" });
            land += ground as usize;
            water += !ground as usize;
            // and the sampler answers on the right side of the sea at the cell's centre.
            let y = g.sample_surveyed(x, z).expect("inside the grid");
            if ground {
                assert!(y > eo_data::SEA_LEVEL_Y, "land at ({x}, {z}) samples at game y {y}");
            }
        }
    }
    assert!(land > 0 && water > 0);
    eprintln!("sydney grid against the rings: {land} ground cells on land, {water} seabed cells in water, none crossed");
}
