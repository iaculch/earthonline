//! A city's projection, vertical datum and site come from the city, not from
//! San Francisco's constants: San Francisco keeps its numbers bit for bit,
//! and another city's grid (another version string, another datum, a
//! southern-hemisphere frame) loads through the same code.
//!
//!   cargo test --release -p eo-data --test city_frame -- --nocapture

use eo_data::city::Site;
use eo_data::*;
use std::path::PathBuf;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-data-city-frame-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// An `EOEL` file: `header` (JSON), then the ground plane and the topobathy
/// plane, each `rows` of int16 centimetres above the datum (None: no data),
/// each row delta coded.
fn eoel(header: &str, ground: &[Vec<Option<i16>>], topobathy: &[Vec<Option<i16>>]) -> Vec<u8> {
    let mut out = b"EOEL".to_vec();
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    for plane in [ground, topobathy] {
        for row in plane {
            let mut prev = 0i32;
            for v in row {
                let d = match v {
                    Some(v) => {
                        let d = *v as i32 - prev;
                        prev = *v as i32;
                        d as i16
                    }
                    None => i16::MIN,
                };
                out.extend_from_slice(&d.to_le_bytes());
            }
        }
    }
    out
}

fn header(version: &str, datum: &str) -> String {
    format!(r#"{{"version":"{version}","originX":-8,"originZ":-8,"cellSize":8,"width":2,"height":2,"nodata":-32768{datum}}}"#)
}

/// A 2 x 2 grid: ground at 10 m and 20 m above the datum in the north row, a
/// sea bed 3 m below it in the south row.
fn planes() -> (Vec<Vec<Option<i16>>>, Vec<Vec<Option<i16>>>) {
    (vec![vec![Some(1000), Some(2000)], vec![None, None]], vec![vec![None, None], vec![Some(-300), Some(-300)]])
}

#[test]
fn san_francisco_keeps_its_datum_and_its_frame_bit_for_bit() {
    let p = DataPaths::discover().expect("repo data");
    assert_eq!(p.city, CityId::sf(), "this test is San Francisco's fixture");
    // the header's own numbers, read now, give the constant the loader used.
    let g = ElevationGrid::load(&p).expect("elevation loads");
    assert_eq!(g.meta.version, SF_ELEVATION_GRID_VERSION);
    assert_eq!(g.meta.vertical_datum.as_deref(), Some("NAVD88"));
    // the header writes 0.9690000000000001; either that or 0.969 (the JSON
    // reader may round to it) gives the constant exactly.
    let msl = g.meta.msl_above_datum_m.expect("the header names it");
    assert!(msl == 0.969 || msl == 0.9690000000000001, "{msl:?}");
    assert_eq!((-(0.9690000000000001f64 + 0.55)).to_bits(), NAVD88_TO_GAME_Y.to_bits());
    assert_eq!((-(0.9690000000000001f64 - SEA_LEVEL_Y)).to_bits(), NAVD88_TO_GAME_Y.to_bits());
    assert_eq!(g.datum_to_game_y.to_bits(), NAVD88_TO_GAME_Y.to_bits(), "{} vs {NAVD88_TO_GAME_Y}", g.datum_to_game_y);
    assert_eq!(g.meta.datum_to_game_y().to_bits(), NAVD88_TO_GAME_Y.to_bits());
    assert_eq!(NAVD88_TO_GAME_Y.to_bits(), (-(0.969f64 + 0.55)).to_bits());
    // the frame of the process, of the paths and of the definition are Frame::sf() to the bit.
    let sf = Frame::sf();
    let bits = |f: &Frame| [f.center_lat.to_bits(), f.center_lon.to_bits(), f.m_per_deg_lat.to_bits(), f.m_per_deg_lon.to_bits()];
    assert_eq!(bits(&Frame::load(&p).unwrap()), bits(&sf));
    assert_eq!(bits(&Frame::city()), bits(&sf));
    assert_eq!(bits(&Frame::try_city().unwrap()), bits(&sf));
    assert_eq!(Frame::source_name(&p.city), "eo_data::Frame::sf()");
    let city = City::load(&p).expect("city loads");
    assert_eq!(bits(&Frame::of_city(&p.city, &city.meta)), bits(&sf));
    // the city file's own projection is the same one to within the last bit
    // of the metres per degree of longitude (why the definition pins it).
    let m = Frame::from_meta(&city.meta);
    assert_eq!((m.center_lat, m.center_lon, m.m_per_deg_lat), (sf.center_lat, sf.center_lon, sf.m_per_deg_lat));
    assert!((m.m_per_deg_lon - sf.m_per_deg_lon).abs() < 1e-6, "{} {}", m.m_per_deg_lon, sf.m_per_deg_lon);
    eprintln!("city_frame: metres per degree of longitude: Frame::sf() {:?}, sf-city.json meta as read {:?}", sf.m_per_deg_lon, m.m_per_deg_lon);
    // the land cover is on it, times the plan.
    let lc = LandCover::load(&p).expect("land cover loads");
    let s = groundscale::scale();
    assert_eq!(bits(&lc.frame), [sf.center_lat.to_bits(), sf.center_lon.to_bits(), (sf.m_per_deg_lat * s).to_bits(), (sf.m_per_deg_lon * s).to_bits()]);
    // and the site is the sun's.
    assert_eq!(Site::load(&p).unwrap(), Site::SF);
    assert_eq!(Site::SF, Site { latitude_deg: 37.7749, longitude_deg: -122.4194, utc_offset_hours: -7.0 });
}

#[test]
fn the_san_francisco_version_and_a_header_without_a_datum_decode_as_before() {
    let (g, t) = planes();
    for datum in ["", r#","verticalDatum":"NAVD88","mslAboveNavd88M":0.9690000000000001"#] {
        let grid = ElevationGrid::decode(&eoel(&header(SF_ELEVATION_GRID_VERSION, datum), &g, &t)).expect("decodes");
        assert_eq!(grid.datum_to_game_y.to_bits(), NAVD88_TO_GAME_Y.to_bits(), "{datum}");
        assert_eq!(grid.lidar[0].to_bits(), ((10.0 + NAVD88_TO_GAME_Y) as f32).to_bits());
        assert_eq!(grid.lidar[1].to_bits(), ((20.0 + NAVD88_TO_GAME_Y) as f32).to_bits());
        assert!(grid.lidar[2].is_nan() && grid.lidar[3].is_nan());
        assert_eq!(grid.topobathy, vec![i16::MIN, i16::MIN, -300, -300]);
        // over the sea bed the sampler reads the topobathy plane on the same datum.
        assert_eq!(grid.sample_surveyed(0.0, 4.0).unwrap().to_bits(), (-300.0 / 100.0 + NAVD88_TO_GAME_Y).to_bits());
    }
}

#[test]
fn another_citys_grid_loads_on_its_own_version_datum_and_frame() {
    let (g, t) = planes();
    // a datum that is mean sea level itself (0 m), under the city-neutral version.
    let bytes = eoel(&header(ELEVATION_GRID_VERSION, r#","verticalDatum":"AHD","mslAboveDatumM":0.0"#), &g, &t);
    let grid = ElevationGrid::decode(&bytes).expect("the container is the same");
    assert_eq!(grid.meta.version, ELEVATION_GRID_VERSION);
    assert_eq!(grid.meta.vertical_datum.as_deref(), Some("AHD"));
    assert_eq!(grid.meta.msl_above_datum_m, Some(0.0));
    // the datum's zero is mean sea level: game y SEA_LEVEL_Y, not San Francisco's offset.
    assert_eq!(grid.datum_to_game_y, SEA_LEVEL_Y);
    assert_ne!(grid.datum_to_game_y, NAVD88_TO_GAME_Y);
    assert_eq!(grid.lidar[0], (10.0 + SEA_LEVEL_Y) as f32);
    assert_eq!(grid.lidar[1], (20.0 + SEA_LEVEL_Y) as f32);
    // a southern-hemisphere frame: a point north of the centre is toward -z,
    // and lands in the grid's north row (the ground), one south of it in the sea row.
    let f = Frame { center_lat: -33.87, center_lon: 151.21, m_per_deg_lat: 110_900.0, m_per_deg_lon: 92_400.0 };
    let xz = |lat: f64, lon: f64| ((lon - f.center_lon) * f.m_per_deg_lon, -(lat - f.center_lat) * f.m_per_deg_lat);
    let (x, z) = xz(-33.87 + 4.0 / 110_900.0, 151.21 - 4.0 / 92_400.0);
    assert!((x + 4.0).abs() < 1e-6 && (z + 4.0).abs() < 1e-6, "{x} {z}");
    let north = grid.sample_surveyed(x, z).expect("inside");
    assert!((north - (10.0 + SEA_LEVEL_Y)).abs() < 1e-5, "{north}");
    let (x, z) = xz(-33.87 - 4.0 / 110_900.0, 151.21 - 4.0 / 92_400.0);
    let south = grid.sample_surveyed(x, z).expect("inside");
    // the lidar row above still weighs in at the cell boundary; at the sea row's centre it is the bed.
    assert!(south <= north);
    assert_eq!(grid.sample_surveyed(-4.0, 4.0).unwrap(), -3.0 + SEA_LEVEL_Y);
    let (lat, lon) = f.unproject(x, z);
    assert!(lat < -33.87 && (lon - (151.21 - 4.0 / 92_400.0)).abs() < 1e-12, "{lat} {lon}");
    // a version this build does not know is still refused, and says which it reads.
    let e = format!("{:#}", ElevationGrid::decode(&eoel(&header("someone-elses-grid-v9", ""), &g, &t)).err().expect("refused"));
    assert!(e.contains("someone-elses-grid-v9") && e.contains(SF_ELEVATION_GRID_VERSION) && e.contains(ELEVATION_GRID_VERSION), "{e}");
    // and a file that is not the container at all.
    let mut bad = bytes.clone();
    bad[0] = b'X';
    assert!(ElevationGrid::decode(&bad).is_err());
    // a header may not name both spellings of the offset, nor a non-number.
    assert!(ElevationGrid::decode(&eoel(&header(ELEVATION_GRID_VERSION, r#","mslAboveDatumM":0.0,"mslAboveNavd88M":0.969"#), &g, &t)).is_err());
}

/// A header of the city-neutral version names its own datum and mean sea
/// level above it: without them it is refused, never set on San Francisco's
/// offset. San Francisco's version alone may leave them out (the test above).
#[test]
fn a_city_neutral_header_without_its_datum_offset_is_refused() {
    let (g, t) = planes();
    let refused = |datum: &str| format!("{:#}", ElevationGrid::decode(&eoel(&header(ELEVATION_GRID_VERSION, datum), &g, &t)).err().unwrap_or_else(|| panic!("refused: {datum:?}")));
    // no offset, with or without a datum's name.
    for datum in ["", r#","verticalDatum":"AHD""#, r#","verticalDatum":"AHD","mslAboveDatumM":null"#] {
        let e = refused(datum);
        assert!(e.contains(ELEVATION_GRID_VERSION), "{datum}: {e}");
        assert!(e.contains(if datum.is_empty() { "verticalDatum" } else { "mslAboveDatumM" }), "{datum}: {e}");
    }
    // an offset on a datum the header does not name.
    for datum in [r#","mslAboveDatumM":0.0"#, r#","verticalDatum":"","mslAboveDatumM":0.0"#, r#","verticalDatum":" ","mslAboveDatumM":0.0"#] {
        let e = refused(datum);
        assert!(e.contains("verticalDatum") && e.contains(ELEVATION_GRID_VERSION), "{datum}: {e}");
    }
    // both named: it loads on its own offset, zero included.
    let grid = ElevationGrid::decode(&eoel(&header(ELEVATION_GRID_VERSION, r#","verticalDatum":"AHD","mslAboveDatumM":0.25"#), &g, &t)).expect("named");
    assert_eq!(grid.datum_to_game_y, -(0.25 - SEA_LEVEL_Y));
    assert_ne!(grid.datum_to_game_y, NAVD88_TO_GAME_Y);
}

/// A city's grid is of its own version: San Francisco reads San Francisco's
/// alone, as before the city-neutral one existed, and no other city reads
/// San Francisco's (whose header may leave the offset to its constant).
#[test]
fn a_citys_grid_is_of_that_citys_version() {
    let (g, t) = planes();
    let sf = CityId::sf();
    let other = CityId::parse("testville").unwrap();
    assert_eq!(ElevationMeta::version_of(&sf), SF_ELEVATION_GRID_VERSION);
    assert_eq!(ElevationMeta::version_of(&other), ELEVATION_GRID_VERSION);
    let sf_grid = ElevationGrid::decode(&eoel(&header(SF_ELEVATION_GRID_VERSION, ""), &g, &t)).unwrap();
    let neutral = ElevationGrid::decode(&eoel(&header(ELEVATION_GRID_VERSION, r#","verticalDatum":"AHD","mslAboveDatumM":0.0"#), &g, &t)).unwrap();
    sf_grid.meta.check_version_of(&sf).unwrap();
    neutral.meta.check_version_of(&other).unwrap();
    let e = format!("{:#}", sf_grid.meta.check_version_of(&other).unwrap_err());
    assert!(e.contains("\"testville\"") && e.contains(SF_ELEVATION_GRID_VERSION) && e.contains(ELEVATION_GRID_VERSION), "{e}");
    let e = format!("{:#}", neutral.meta.check_version_of(&sf).unwrap_err());
    assert!(e.contains("\"sf\"") && e.contains(SF_ELEVATION_GRID_VERSION) && e.contains(ELEVATION_GRID_VERSION), "{e}");
    // through the loader: the real San Francisco grid passes, and a
    // San Francisco-versioned file in another city's folder does not.
    let p = DataPaths::discover().expect("repo data");
    assert_eq!(ElevationGrid::load(&p).expect("san francisco's grid").meta.version, SF_ELEVATION_GRID_VERSION);
    let root = scratch("grid-version");
    std::fs::create_dir_all(root.join("public/data/testville")).unwrap();
    let paths = DataPaths::for_city(&root, "testville").unwrap();
    std::fs::write(paths.city_file("elevation.bin.gz"), eoel(&header(SF_ELEVATION_GRID_VERSION, ""), &g, &t)).unwrap();
    let e = format!("{:#}", ElevationGrid::load(&paths).err().expect("not this city's version"));
    assert!(e.contains("\"testville\"") && e.contains(ELEVATION_GRID_VERSION), "{e}");
    std::fs::write(paths.city_file("elevation.bin.gz"), eoel(&header(ELEVATION_GRID_VERSION, r#","verticalDatum":"AHD","mslAboveDatumM":0.0"#), &g, &t)).unwrap();
    assert_eq!(ElevationGrid::load(&paths).expect("its own version").datum_to_game_y, SEA_LEVEL_Y);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn another_citys_frame_and_site_come_from_its_own_city_file() {
    let root = scratch("testville");
    let dir = root.join("public/data/testville");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(root.join("public/data/sf")).unwrap();
    let paths = DataPaths::for_city(&root, "testville").expect("the folder exists");
    // no city file yet: an error that names testville's own file, not San Francisco's frame.
    let e = format!("{:#}", Frame::load(&paths).expect_err("no city file"));
    assert!(e.contains("testville-city.json.gz"), "{e}");
    assert!(Site::load(&paths).is_err());
    assert!(LandCover::load(&paths).is_err());
    let meta = r#"{"meta":{"center":{"lat":-33.87,"lon":151.21},"projection":{"metersPerDegreeLat":110900,"metersPerDegreeLon":92400,"axes":"x east, z south, metres"}},"roads":[]}"#;
    std::fs::write(dir.join("testville-city.json.gz"), meta).unwrap();
    let f = Frame::load(&paths).expect("the city file's meta");
    assert_eq!(f, Frame { center_lat: -33.87, center_lon: 151.21, m_per_deg_lat: 110_900.0, m_per_deg_lon: 92_400.0 });
    assert_ne!(f, Frame::sf());
    assert_eq!(Frame::source_name(&paths.city), "eo_data::Frame::load(testville)");
    assert!(paths.city.pinned_frame().is_none() && paths.city.pinned_site().is_none());
    // the site follows the centre; the clock is the longitude's mean solar hour.
    let site = Site::load(&paths).unwrap();
    assert_eq!(site, Site { latitude_deg: -33.87, longitude_deg: 151.21, utc_offset_hours: 10.0 });
    assert_eq!(Site::of_frame(&Frame::sf()).utc_offset_hours, -8.0); // San Francisco's pinned -7 is daylight time: why it is pinned
    // its land cover unprojects through its own frame: a 3 x 3 raster round the centre
    // (pixel centres at 151.20, 151.21, 151.22 E and 33.86, 33.87, 33.88 S).
    let mut lc = Vec::new();
    for v in [LAND_COVER_MAGIC, LAND_COVER_VERSION, 3, 3, 0, 0, 0, 0] {
        lc.extend_from_slice(&v.to_le_bytes());
    }
    for v in [151.195f64, -33.855, 0.01, 0.01] {
        lc.extend_from_slice(&v.to_le_bytes());
    }
    lc.extend_from_slice(&[10, 20, 30, 40, 50, 60, 70, 80, 90]);
    std::fs::write(dir.join("testville-land-cover.bin.gz"), &lc).unwrap();
    let cover = LandCover::load(&paths).expect("land cover loads");
    let s = groundscale::scale();
    assert_eq!((cover.frame.center_lat, cover.frame.center_lon), (-33.87, 151.21));
    assert_eq!((cover.frame.m_per_deg_lat, cover.frame.m_per_deg_lon), (110_900.0 * s, 92_400.0 * s));
    let at = |lat: f64, lon: f64| cover.class_at((lon - 151.21) * 92_400.0 * s, -(lat + 33.87) * 110_900.0 * s);
    assert_eq!(at(-33.8601, 151.2001), 10, "just south-east of the north-west pixel's centre");
    assert_eq!(at(-33.8701, 151.2101), 50, "the centre is the middle pixel");
    assert_eq!(at(-33.8799, 151.2199), 90, "just north-west of the south-east pixel's centre");
    assert_eq!(at(-33.8601, 151.2199), 30, "east is +x, north is -z, south of the equator too");
    // a frame that is not x east, z south is refused.
    std::fs::write(dir.join("testville-city.json.gz"), meta.replace("x east, z south, metres", "x east, z north, metres")).unwrap();
    assert!(Frame::load(&paths).is_err());
    let _ = std::fs::remove_dir_all(&root);
}
