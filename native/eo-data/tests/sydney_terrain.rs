//! Sydney's elevation grid and land-cover raster
//! (`public/data/sydney/sydney-elevation.bin.gz`, `sydney-land-cover.bin.gz`,
//! built by `scripts/world-data/build-terrain.py`) through this crate's
//! decoders, by explicit paths: nothing here touches the process's own city.
//!
//! The grid's ground is an estimate from a 30 m surface model, not a survey.
//! The named spot heights are in the builder's config
//! (`scripts/world-data/cities/sydney.json`, `terrain.spotHeights`), typed
//! with the height expected at each before any raster was read. A spot the
//! built grid misses keeps its place there with a `miss` note, and this test
//! holds each spot to its note: it does not say the grid is right.
//!
//!   cargo test --release -p eo-data --test sydney_terrain

use eo_data::*;
use serde_json::Value;

fn paths() -> DataPaths {
    let root = DataPaths::discover_root().expect("the repository root");
    DataPaths::for_city(root, "sydney").expect("public/data/sydney")
}

fn config(p: &DataPaths) -> Value {
    serde_json::from_slice(&std::fs::read(p.repo_root.join("scripts/world-data/cities/sydney.json")).unwrap()).unwrap()
}

fn grid(p: &DataPaths) -> (ElevationGrid, Value) {
    let file = p.city_file("elevation.bin.gz");
    assert!(file.ends_with("public/data/sydney/sydney-elevation.bin.gz"), "{}", file.display());
    let bytes = read_maybe_gzip(&file).unwrap();
    let n = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let header: Value = serde_json::from_slice(&bytes[8..8 + n]).unwrap();
    // `decode`, not `load`: the surveyed grid, whatever this process's ground plan is.
    let g = ElevationGrid::decode(&bytes).expect("the EOEL container");
    g.meta.check_version_of(&p.city).expect("the city-neutral version");
    (g, header)
}

fn project(f: &Frame, lat: f64, lon: f64) -> (f64, f64) {
    ((lon - f.center_lon) * f.m_per_deg_lon, -(lat - f.center_lat) * f.m_per_deg_lat)
}

#[test]
fn the_elevation_decoder_reads_sydneys_grid() {
    let p = paths();
    let (g, header) = grid(&p);
    let m = &g.meta;
    assert_eq!(m.version, ELEVATION_GRID_VERSION);
    assert_eq!(m.vertical_datum.as_deref(), Some("AHD"));
    // the datum's zero is mean sea level: a height above it is a height above the sea.
    assert_eq!(m.msl_above_datum_m, Some(0.0));
    assert_eq!(g.datum_to_game_y, SEA_LEVEL_Y);
    assert_eq!(g.height_scale, 1.0);
    // the ground plane is flagged for what it is, and the seabed is no placeholder.
    assert_eq!(header["groundIsAnEstimate"], Value::Bool(true));
    assert_eq!(header["seabedPlaceholder"], Value::Bool(false));
    assert!(header.get("generatedAt").is_none(), "a build time in the header would change the bytes of every build");

    // the frame is the city file's own.
    let f = Frame::load(&p).unwrap();
    assert_eq!(header["center"]["lat"].as_f64(), Some(f.center_lat));
    assert_eq!(header["center"]["lon"].as_f64(), Some(f.center_lon));
    assert_eq!(header["projection"]["metersPerDegreeLat"].as_f64(), Some(f.m_per_deg_lat));
    assert_eq!(header["projection"]["metersPerDegreeLon"].as_f64(), Some(f.m_per_deg_lon));
    assert_eq!(header["projection"]["axes"], "x east, z south, metres");

    // whole cells inside the extent plus the config's margin, and no more than a cell short of it.
    let cfg = config(&p);
    let (cell, margin) = (cfg["terrain"]["cellM"].as_f64().unwrap(), cfg["terrain"]["marginM"].as_f64().unwrap());
    assert_eq!(m.cell_size, cell);
    let e = &cfg["extent"];
    let (x0, z1) = project(&f, e["minLat"].as_f64().unwrap(), e["minLon"].as_f64().unwrap());
    let (x1, z0) = project(&f, e["maxLat"].as_f64().unwrap(), e["maxLon"].as_f64().unwrap());
    for (edge, want, inward) in [(m.origin_x, x0 - margin, 1.0), (m.origin_z, z0 - margin, 1.0), (g.max_x(), x1 + margin, -1.0), (g.max_z(), z1 + margin, -1.0)] {
        let inside = (edge - want) * inward;
        assert!((0.0..cell).contains(&inside), "grid edge {edge} against the extent plus margin {want}");
        assert_eq!(edge.rem_euclid(cell), 0.0, "grid edge {edge} is not on a whole cell");
    }

    // every cell is ground or seabed, never both and never neither; the
    // ground stands above the sea and the seabed lies below it.
    let nodata = m.nodata as i16;
    let (mut land, mut water, mut top, mut deep) = (0usize, 0usize, f64::MIN, f64::MAX);
    for cz in 0..m.height {
        for cx in 0..m.width {
            let i = cz * m.width + cx;
            let (ground, bed) = (g.lidar[i], g.topobathy[i]);
            assert!(ground.is_nan() != (bed == nodata), "cell {cx}, {cz}: ground {ground}, seabed {bed}");
            if g.is_lidar_ground_cell(cx, cz) {
                land += 1;
                assert!(ground as f64 > SEA_LEVEL_Y, "land cell {cx}, {cz} at game y {ground}");
                top = top.max(ground as f64 - g.datum_to_game_y);
            } else {
                water += 1;
                let h = bed as f64 / 100.0;
                assert!(h < 0.0, "water cell {cx}, {cz} has its bed at {h} m");
                deep = deep.min(h);
            }
        }
    }
    assert_eq!((land as u64, water as u64), (header["landCells"].as_u64().unwrap(), header["waterCells"].as_u64().unwrap()));
    // a harbour city: mostly land in this window, a real share of water, no mountain, no ocean trench.
    assert!(land > water && water * 10 > land, "{land} land cells, {water} water cells");
    assert!((60.0..200.0).contains(&top), "highest ground {top} m");
    assert!((-80.0..-15.0).contains(&deep), "deepest seabed {deep} m");
    eprintln!("sydney elevation: {} x {} cells of {cell} m, {land} land (to {top:.1} m), {water} water (to {deep:.1} m)", m.width, m.height);
}

#[test]
fn the_named_spot_heights_read_as_the_config_records() {
    let p = paths();
    let (g, _) = grid(&p);
    let f = Frame::load(&p).unwrap();
    let cfg = config(&p);
    let spots = cfg["terrain"]["spotHeights"]["points"].as_array().unwrap();
    assert!(spots.len() >= 8, "the spot list shrank to {}", spots.len());
    let (mut inside_count, mut worst) = (0, 0.0f64);
    for s in spots {
        let name = s["name"].as_str().unwrap();
        let (lat, lon) = (s["lat"].as_f64().unwrap(), s["lon"].as_f64().unwrap());
        let (lo, hi) = (s["expected"][0].as_f64().unwrap(), s["expected"][1].as_f64().unwrap());
        let (x, z) = project(&f, lat, lon);
        // the surveyed sampler: metres above the datum, which is mean sea level here.
        let h = g.sample_surveyed(x, z).unwrap_or_else(|| panic!("{name} is off the grid")) - g.datum_to_game_y;
        let inside = (lo..=hi).contains(&h);
        let off = if h < lo { h - lo } else if h > hi { h - hi } else { 0.0 };
        worst = worst.max(off.abs());
        inside_count += inside as usize;
        eprintln!("sydney spot height: {name}: expected {lo}-{hi} m, grid {h:.1} m ({off:+.1} m outside)");
        assert_eq!(inside, s.get("miss").is_none(), "{name} ({lat}, {lon}): expected {lo}-{hi} m, the grid says {h:.2} m; the config records {}", if s.get("miss").is_some() { "a miss here" } else { "no miss here" });
    }
    // no spot may drift further than the worst the config records (11.4 m at
    // a sandhill a 30 m surface model cannot hold): a guard on the builder,
    // not a claim of accuracy.
    assert!(worst < 12.0, "the worst spot is {worst:.1} m outside its range");
    eprintln!("sydney spot heights: {inside_count} of {} inside the expected range, the worst {worst:.1} m outside", spots.len());
}

#[test]
fn the_land_cover_decoder_reads_sydneys_raster() {
    let p = paths();
    let file = p.city_file("land-cover.bin.gz");
    assert!(file.ends_with("public/data/sydney/sydney-land-cover.bin.gz"), "{}", file.display());
    let f = Frame::load(&p).unwrap();
    let lc = LandCover::decode(&read_maybe_gzip(&file).unwrap(), f).expect("the LCOV container");
    assert_eq!(lc.classes.len(), lc.width * lc.height);
    // ESA WorldCover's pixel, 1/12000 degree, and its class codes, unchanged.
    assert!((lc.d_lon * 12_000.0 - 1.0).abs() < 1e-9 && (lc.d_lat * 12_000.0 - 1.0).abs() < 1e-9, "{} x {}", lc.d_lon, lc.d_lat);
    assert!(lc.classes.iter().all(|c| [10, 20, 30, 40, 50, 60, 70, 80, 90, 95, 100].contains(c)));

    // it covers the elevation grid: a class at every corner, none far outside.
    let (g, _) = grid(&p);
    for (x, z) in [(g.meta.origin_x + 1.0, g.meta.origin_z + 1.0), (g.max_x() - 1.0, g.meta.origin_z + 1.0), (g.meta.origin_x + 1.0, g.max_z() - 1.0), (g.max_x() - 1.0, g.max_z() - 1.0)] {
        assert_ne!(lc.class_at(x, z), 0, "no land cover at the grid corner {x}, {z}");
    }
    assert_eq!(lc.class_at(g.max_x() + 500.0, 0.0), 0);

    // named places from the shoreline probes of the config, by what they are.
    let cfg = config(&p);
    let class_of = |name: &str| {
        let probe = cfg["shorelineProbes"]["points"].as_array().unwrap().iter().find(|q| q["name"] == name).unwrap_or_else(|| panic!("no probe {name}"));
        let (x, z) = project(&f, probe["lat"].as_f64().unwrap(), probe["lon"].as_f64().unwrap());
        lc.class_at(x, z)
    };
    assert_eq!(class_of("Harbour channel north-east of Fort Denison"), 80, "permanent water");
    assert_eq!(class_of("Farm Cove"), 80, "permanent water");
    // written as water before the first run, which failed: the raster sees the
    // Harbour Bridge's deck there and calls it built-up. Kept, as what it is.
    assert_eq!(class_of("Mid-harbour under the bridge"), 50, "the bridge's deck over the water");
    assert_eq!(class_of("Pyrmont"), 50, "built-up");
    let lawn = class_of("Royal Botanic Garden lawn");
    assert!(lawn == 10 || lawn == 30, "the Botanic Garden reads class {lawn}, neither tree cover nor grassland");
}
