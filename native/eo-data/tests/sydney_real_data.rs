//! Tests against the real files in public/data/sydney/, with this process
//! running Sydney as its city: the registered city (`eo_data::city::SYDNEY`)
//! through the same loaders that read San Francisco, by the process's own
//! paths, ground plan and standards table.
//!
//! This is its own test binary because the city is one per process: the
//! first use points `EO_REPO_ROOT` and `EO_CITY` at a temporary root, once,
//! before any test reads either. That root links `public/data/sydney`, the
//! workspace's own folders and `scripts/` from the repository and holds no
//! `public/data/sf`, so nothing here can open a San Francisco file: a loader
//! that still asked for one would fail (the way `tests/fixture_city.rs` of
//! eo-app holds the generated fixture).
//!
//! The expected counts are the builders' own reports
//! (`scripts/world-data/build-city.py`, `build-terrain.py`; the pinned
//! OpenStreetMap extract of `scripts/world-data/cities/sydney.sources.lock.json`).
//! A rebuild from another extract changes them and must change them here.
//! The elevation grid's ground is an estimate, not a survey: the spot heights
//! below hold the grid to what was built, and say nothing of its accuracy.
//!
//!   cargo test --release -p eo-data --test sydney_real_data -- --nocapture
#![cfg(unix)]

use eo_data::city::{Pack, SeaReach, Site};
use eo_data::standards::{self, BorrowedIds, CaStandards, TableUse};
use eo_data::*;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const ID: &str = eo_data::city::SYDNEY;

/// The real repository, from this crate's folder (never from the environment).
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-data is two levels down").to_path_buf()
}

/// A root that holds Sydney's data folder and nothing of San Francisco's.
fn build_root(root: &Path) {
    let real = workspace_root();
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root.join("native")).unwrap();
    std::fs::create_dir_all(root.join("public/data")).unwrap();
    let link = |from: PathBuf, to: PathBuf| {
        if from.exists() {
            std::os::unix::fs::symlink(&from, &to).unwrap_or_else(|e| panic!("link {} -> {}: {e}", to.display(), from.display()));
        }
    };
    for e in std::fs::read_dir(real.join("native")).unwrap().flatten() {
        let name = e.file_name();
        if !["cache", "target", "bench-out"].contains(&name.to_string_lossy().as_ref()) {
            link(e.path(), root.join("native").join(&name));
        }
    }
    link(real.join("scripts"), root.join("scripts"));
    link(real.join("public/data").join(ID), root.join("public/data").join(ID));
    // a made-up city with a folder and no definition, for the standards test.
    std::fs::create_dir_all(root.join("public/data/atlantis")).unwrap();
    assert!(root.join("public/data/sydney/sydney-city.json.gz").is_file(), "public/data/sydney is not built");
    assert!(!root.join("public/data/sf").exists(), "the root must hold no San Francisco data");
}

/// The root, written once, and this process pointed at it.
fn root() -> &'static PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join("eo-data-sydney-real-data");
        build_root(&root);
        // SAFETY: set once, inside the lock every test takes before it reads
        // anything, so no other test thread reads the environment meanwhile.
        unsafe {
            std::env::set_var("EO_REPO_ROOT", &root);
            std::env::set_var(eo_data::city::ENV, ID);
            for v in ["EO_GROUND_SCALE", "EO_HEIGHT_SCALE", "EO_ROOF_COLOURS"] {
                std::env::remove_var(v);
            }
        }
        root
    })
}

fn paths() -> DataPaths {
    let r = root();
    let p = DataPaths::discover().expect("the root and the city");
    assert_eq!(&p.repo_root, r);
    assert_eq!(p.city.as_str(), ID);
    p
}

fn city() -> &'static City {
    static C: OnceLock<City> = OnceLock::new();
    C.get_or_init(|| City::load(&paths()).expect("sydney loads through City::load"))
}

fn raw(kind: &str) -> Value {
    serde_json::from_slice(&read_maybe_gzip(&paths().city_file(kind)).unwrap()).unwrap()
}

fn config() -> Value {
    serde_json::from_slice(&std::fs::read(paths().repo_root.join("scripts/world-data/cities/sydney.json")).unwrap()).unwrap()
}

fn project(f: &Frame, lat: f64, lon: f64) -> (f64, f64) {
    ((lon - f.center_lon) * f.m_per_deg_lon, -(lat - f.center_lat) * f.m_per_deg_lat)
}

#[test]
fn the_process_runs_sydney_and_opens_nothing_of_san_franciscos() {
    let p = paths();
    assert!(p.city.is_known());
    assert_eq!(eo_data::city::check_at_start().unwrap().as_str(), ID);
    assert_eq!(p.city_file("city.json.gz"), root().join("public/data/sydney/sydney-city.json.gz"));
    for kind in ["city.json.gz", "elevation.bin.gz", "land-cover.bin.gz", "lots-parks.json.gz", "map-citywide.json.gz"] {
        assert!(p.city_file(kind).is_file(), "{kind}");
        let notice = p.city_dir().join(format!("sydney-{}.NOTICE.txt", kind.split('.').next().unwrap()));
        assert!(notice.is_file(), "{} has no NOTICE beside it", kind);
    }
    // nothing of San Francisco's is under this root, by any name.
    assert!(!root().join("public/data/sf").exists() && !p.sf("sf-city.json.gz").exists());
    // what the pack does not ship is absent, not borrowed.
    for kind in ["footprints.json.gz", "footprint-supplement.json", "storm-drains.json.gz"] {
        assert!(!p.city_file(kind).exists(), "{kind} is not part of Sydney's pack");
    }
    assert!(p.building_metadata_rel_dirs().iter().all(|d| !root().join(d).exists()));
    assert!(!p.city.requires_footprint_pack());
    // no content pack: every San Francisco table is off for this process.
    for pack in Pack::ALL {
        assert!(!p.city.has(*pack) && !eo_data::city::has(*pack), "{pack:?}");
    }
    assert_eq!(eo_data::city::display_name(), "Sydney");
    assert_eq!(eo_data::city::sea_reach(), SeaReach::NONE);
    // the ground plan is the surveyed one (the owner's ground scale 1.0): no deviation is this city's.
    assert_eq!(groundscale::scale(), 1.0);
    assert_eq!(groundscale::source(), groundscale::SURVEYED_CITY);
    assert_eq!(groundscale::height_scale(), 1.0);
    assert_eq!(groundscale::cache_tag(), "");
    assert_eq!(raw("city.json.gz")["meta"]["groundScale"].as_f64(), Some(1.0));
    assert_eq!(config()["groundScale"].as_f64(), Some(1.0));
}

#[test]
fn the_city_file_loads_with_the_builders_counts() {
    let c = city();
    let raw = raw("city.json.gz");
    let counts = &raw["meta"]["counts"];
    // the builder's report of the pinned extract.
    assert_eq!(c.meta.counts.roads, 19_796);
    assert_eq!(c.roads.len(), c.meta.counts.roads);
    assert_eq!(c.roads.iter().filter(|r| standards::is_vehicle_way(&r.highway)).count(), 5_937);
    assert_eq!(c.signals, 1_016);
    assert_eq!(c.signals, c.meta.counts.signals);
    assert_eq!((c.meta.counts.detail_buildings, c.meta.counts.coarse_buildings), (10_779, 0));
    for (key, n) in [("sidewalkWays", 2_522), ("crossingWays", 1_848), ("railWays", 658), ("buildingParts", 878), ("detailRoads", 19_796), ("nonBuildingOutlines", 298)] {
        assert_eq!(raw[key].as_array().map(Vec::len), Some(n), "{key}");
        assert_eq!(counts[key].as_u64(), Some(n as u64), "meta.counts.{key}");
    }
    assert_eq!(raw["boundary"].as_array().map(Vec::len), Some(14));
    // the buildings are the extract's alone, less the five mapped underground. The 298 outlines
    // that are not buildings (292 roofs, 4 ships, the two Harbour Bridge pylon outlines) are in a
    // list of their own that the loader does not read: 11,077 building outlines in all, as before.
    let m = &c.merge;
    assert_eq!((m.extract_records, m.pack_records, m.supplement_records), (10_779, 0, 0));
    assert_eq!((m.dropped_not_at_grade, m.dropped_degenerate, m.dropped_landmark_excluded, m.superseded_ids), (5, 0, 0, 0));
    assert_eq!(c.buildings.len(), 10_774);
    assert!(c.buildings.iter().all(|b| b.source == BuildingSource::Extract));
    assert!(c.ground_plan.is_none(), "no ground plan at scale 1");
    // a height only where something states it: 2 from the table, 71 from the outline, 70 from a part
    // (ten more outline heights are on outlines that are not buildings: two pylon outlines, eight roofs).
    let source = |s: &str| raw["detailBuildings"].as_array().unwrap().iter().filter(|b| b["heightSource"] == s).count();
    assert_eq!((source("override"), source("osm:height"), source("osm:part-height")), (2, 71, 70));
    // as surveyed, not scaled: the loaded points are the file's.
    let first = raw["roads"][0]["points"].as_array().unwrap();
    assert_eq!(c.roads[0].points64[0], [first[0].as_f64().unwrap(), first[1].as_f64().unwrap()]);
    // the spawn is found on the city's own roads, at the vertex nearest the centre.
    assert!(paths().city.pinned_spawn().is_none());
    let spawn = eo_data::city::spawn_surveyed();
    assert!(spawn != [0.0, 0.0] && spawn[0].hypot(spawn[1]) < 60.0, "spawn {spawn:?}");
    // it is the vertex the loader's own rule gives, on a vehicle way at grade: no bridge or tunnel
    // way holds it (the Sydney extract has 370 vehicle ways on a bridge or in a tunnel).
    assert_eq!(Some(spawn), eo_data::spawn_at_grade(&c.roads, 1.0));
    assert_eq!([(spawn[0] * 10.0).round() / 10.0, (spawn[1] * 10.0).round() / 10.0], [15.0, -2.9], "the start moved: {spawn:?}");
    let holders: Vec<&eo_data::Road> = c.roads.iter().filter(|r| standards::is_vehicle_way(&r.highway) && r.points64.contains(&spawn)).collect();
    assert!(!holders.is_empty(), "no vehicle way holds {spawn:?}");
    assert!(holders.iter().any(|r| r.is_spawn_way()), "{spawn:?} is only on bridge or tunnel ways");
    let off_grade = c.roads.iter().filter(|r| standards::is_vehicle_way(&r.highway) && !r.is_spawn_way()).count();
    assert_eq!(off_grade, 370, "vehicle ways on a bridge or in a tunnel");
    eprintln!("sydney: {} roads ({} vehicle ways), {} signals, {} buildings loaded of {} records, spawn {spawn:?}", c.roads.len(), 5_937, c.signals, c.buildings.len(), m.extract_records);
}

#[test]
fn the_frame_is_the_files_meta_and_puts_three_stations_where_they_stand() {
    let p = paths();
    let f = Frame::load(&p).unwrap();
    assert_eq!(f, Frame::from_meta(&city().meta));
    assert_eq!(f, Frame::city());
    assert_ne!(f, Frame::sf());
    assert!(p.city.pinned_frame().is_none());
    assert_eq!((f.center_lat, f.center_lon, f.m_per_deg_lat), (-33.866, 151.2085, 110_574.0));
    assert!((f.m_per_deg_lon - 111_320.0 * (-33.866f64).to_radians().cos()).abs() < 1e-6, "{}", f.m_per_deg_lon);
    // the file's detail extent is the window the builder cut, about the projection centre.
    let b = city().meta.detail_bbox.expect("sydney's meta names its detail extent");
    assert_eq!((b.min_lat, b.max_lat, b.min_lon, b.max_lon), (-33.89, -33.842, 151.185, 151.232));
    assert!((0.5 * (b.min_lat + b.max_lat) - f.center_lat).abs() < 1e-9 && (0.5 * (b.min_lon + b.max_lon) - f.center_lon).abs() < 1e-9);
    // the site is pinned: the projection centre on a fixed UTC+11.
    assert_eq!(Site::load(&p).unwrap(), Site::SYDNEY);
    assert_eq!(Site::SYDNEY.utc_offset_hours, 11.0);
    assert_eq!((Site::SYDNEY.latitude_deg, Site::SYDNEY.longitude_deg), (f.center_lat, f.center_lon));

    // three railway stations, by latitude and longitude from general
    // knowledge, and the plan coordinates worked out by hand from the
    // owner's centre (x east, z south, metres): the frame agrees to a metre,
    // and the file's own railway passes each.
    let raw = raw("city.json.gz");
    let rails: Vec<Vec<f64>> = raw["railWays"].as_array().unwrap().iter().map(|r| serde_json::from_value(r["points"].clone()).unwrap()).collect();
    for (name, lat, lon, x, z) in [("Circular Quay", -33.8613, 151.2109, 222.0, -520.0), ("Central station", -33.8832, 151.2067, -166.0, 1902.0), ("Milsons Point", -33.8459, 151.2118, 305.0, -2223.0)] {
        let (px, pz) = project(&f, lat, lon);
        assert!((px - x).abs() < 1.0 && (pz - z).abs() < 1.0, "{name}: the frame puts it at ({px:.1}, {pz:.1}), expected ({x}, {z})");
        let (ulat, ulon) = f.unproject(px, pz);
        assert!((ulat - lat).abs() < 1e-9 && (ulon - lon).abs() < 1e-9, "{name}");
        let near = rails.iter().flat_map(|r| r.chunks_exact(2)).map(|q| (q[0] - x).hypot(q[1] - z)).fold(f64::MAX, f64::min);
        eprintln!("sydney frame: {name} at ({px:.1}, {pz:.1}); the nearest railway vertex of the file is {near:.1} m away");
        assert!(near < 40.0, "{name}: no railway of the file within 40 m of ({x}, {z}); the nearest is {near:.1} m");
    }
    // Central is south of Circular Quay, Milsons Point north across the harbour: z grows south.
    assert!(project(&f, -33.8832, 151.2067).1 > 0.0 && project(&f, -33.8459, 151.2118).1 < project(&f, -33.8613, 151.2109).1);
}

#[test]
fn the_elevation_grid_loads_and_holds_the_spot_heights_as_built() {
    let p = paths();
    let g = ElevationGrid::load(&p).expect("the grid through the process's loader");
    assert_eq!(g.meta.version, ELEVATION_GRID_VERSION);
    assert_ne!(g.meta.version, SF_ELEVATION_GRID_VERSION);
    assert_eq!(g.meta.vertical_datum.as_deref(), Some("AHD"));
    assert_eq!(g.meta.msl_above_datum_m, Some(0.0));
    assert_eq!(g.datum_to_game_y, SEA_LEVEL_Y);
    assert_ne!(g.datum_to_game_y, NAVD88_TO_GAME_Y);
    assert_eq!((g.meta.cell_size, g.meta.width, g.meta.height, g.height_scale), (8.0, 918, 1038, 1.0));

    // the eight spots of the builder's config, each at the height the build
    // recorded (the `miss` notes), within the grid's 0.1 m of rounding and
    // the notes' own; a spot with no note is inside its expected range.
    let f = Frame::load(&p).unwrap();
    let cfg = config();
    let spots = cfg["terrain"]["spotHeights"]["points"].as_array().unwrap();
    let built = [37.3, 37.7, 30.7, f64::NAN, 13.5, 33.8, 30.7, 46.6];
    assert_eq!(spots.len(), built.len());
    for (s, built) in spots.iter().zip(built) {
        let name = s["name"].as_str().unwrap();
        let (x, z) = project(&f, s["lat"].as_f64().unwrap(), s["lon"].as_f64().unwrap());
        let h = g.sample(x, z).unwrap_or_else(|| panic!("{name} is off the grid")) - g.datum_to_game_y;
        let (lo, hi) = (s["expected"][0].as_f64().unwrap(), s["expected"][1].as_f64().unwrap());
        eprintln!("sydney spot height: {name}: expected {lo}-{hi} m, the grid says {h:.2} m");
        match s.get("miss").and_then(Value::as_str) {
            Some(note) => {
                assert!(note.starts_with(&format!("Built {built} m")), "{name}: the note is \"{note}\"");
                assert!((h - built).abs() < 0.15, "{name}: the note says {built} m, the grid {h:.2} m");
                assert!(!(lo..=hi).contains(&h), "{name}: recorded as a miss, but {h:.2} m is inside {lo}-{hi}");
            }
            None => assert!((lo..=hi).contains(&h), "{name}: {h:.2} m is outside {lo}-{hi} and no miss is recorded"),
        }
    }
    // the harbour's bed is below the sea and the grid ends past the extent.
    let (x, z) = project(&f, -33.8520, 151.2280);
    assert!(g.sample(x, z).unwrap() < SEA_LEVEL_Y - 5.0, "the channel north-east of Fort Denison");
    assert!(g.sample(g.max_x() + 100.0, 0.0).is_none());
}

#[test]
fn the_land_cover_loads_and_reads_a_park_a_street_and_the_harbour() {
    let p = paths();
    let lc = LandCover::load(&p).expect("the raster through the process's loader");
    assert_eq!((lc.width, lc.height), (958, 906));
    assert_eq!(lc.frame, Frame::load(&p).unwrap(), "at scale 1 the raster's frame is the city's");
    let f = lc.frame;
    let at = |lat: f64, lon: f64| {
        let (x, z) = project(&f, lat, lon);
        lc.class_at(x, z)
    };
    // ESA WorldCover's codes: 10 tree cover, 30 grassland, 50 built-up, 80 permanent water.
    let park = at(-33.8731, 151.2113); // Hyde Park
    assert!(park == 10 || park == 30, "Hyde Park reads class {park}");
    let garden = at(-33.8642, 151.2166); // a Royal Botanic Garden lawn
    assert!(garden == 10 || garden == 30, "the Botanic Garden reads class {garden}");
    assert_eq!(at(-33.8688, 151.2070), 50, "George Street by the Queen Victoria Building is built-up");
    assert_eq!(at(-33.8690, 151.1950), 50, "Pyrmont is built-up");
    assert_eq!(at(-33.8520, 151.2280), 80, "the harbour channel is permanent water");
    assert_eq!(at(-33.8605, 151.2195), 80, "Farm Cove is permanent water");
    eprintln!("sydney land cover: Hyde Park {park}, Botanic Garden {garden}, George Street 50, harbour 80");
}

#[test]
fn the_lots_parks_and_pier_files_hold_the_builders_counts() {
    // (eo-landmarks holds the loaders of these two files: its `tests/sydney_areas.rs` reads them.)
    let lp = raw("lots-parks.json.gz");
    let n = |v: &Value, key: &str| v[key].as_array().map(Vec::len).unwrap_or_else(|| panic!("no {key}"));
    assert_eq!((n(&lp, "greens"), n(&lp, "lots"), n(&lp, "water")), (2_316, 351, 69));
    for g in lp["greens"].as_array().unwrap() {
        let pts = g["polygon"].as_array().unwrap().len();
        assert!(pts >= 6 && pts % 2 == 0 && g["kind"].is_string() && g["ground"].is_string() && g["id"].is_string(), "green {}", g["id"]);
    }
    // the Royal Botanic Garden and the Domain make a green far larger than any other city block.
    let largest = lp["greens"].as_array().unwrap().iter().filter_map(|g| g["area"].as_f64()).fold(0.0, f64::max);
    assert!(largest > 100_000.0, "the largest green is {largest} m2");
    let map = raw("map-citywide.json.gz");
    assert_eq!((map["meta"]["counts"]["piers"].as_u64(), map["meta"]["counts"]["pierLines"].as_u64()), (Some(370), Some(21)));
}

#[test]
fn sydney_reads_the_standards_under_the_blanket_record_and_a_made_up_city_reads_none() {
    let p = paths();
    assert_eq!(p.city.jurisdiction(), Some("nsw"));
    let record = match standards::table_of(&p.city).unwrap() {
        TableUse::Borrowed { record, file } => {
            assert_eq!(file, "scripts/world-data/sources/california-street-standards.json");
            record
        }
        other => panic!("{other:?}"),
    };
    assert_eq!((record.jurisdiction, record.borrowed_table, record.borrowed), ("nsw", "california", BorrowedIds::AllConsumed));
    assert_eq!((record.approved_by, record.approved_on), ("repository owner", "2026-11-23"));
    assert_eq!(standards::JURISDICTION_TABLE_DEVIATIONS.len(), 1);
    assert_eq!(standards::table_file(&p).unwrap(), p.repo_root.join("scripts/world-data/sources/california-street-standards.json"));
    // the values are the borrowed table's own, to the bit: none is Sydney's and none is changed.
    let borrowed = CaStandards::load(&p).expect("the borrowed table");
    borrowed.check_table_record(record).unwrap();
    let california = CaStandards::load_in(&p, Some("california"), &[]).unwrap();
    for id in [standards::CITY_LANE_ID, standards::STATE_LANE_ID, standards::STATE_URBAN_LANE_ID] {
        assert_eq!(borrowed.metric(id).unwrap().to_bits(), california.metric(id).unwrap().to_bits(), "{id}");
    }
    // without the record, Sydney reads nothing.
    let e = format!("{:#}", CaStandards::load_in(&p, p.city.jurisdiction(), &[]).err().expect("no record"));
    assert!(e.contains("city \"sydney\"") && e.contains("\"nsw\"") && e.contains(standards::TABLE_NOT_YET_AUTHORED), "{e}");

    // a made-up city, with a data folder and the table's file in reach, still reads no table.
    let other = DataPaths::for_city(root().clone(), "atlantis").expect("a city with a folder");
    assert!(!other.city.is_known());
    assert_eq!(other.city.jurisdiction(), None);
    for e in [
        format!("{:#}", standards::table_of(&other.city).err().expect("no jurisdiction")),
        format!("{:#}", standards::table_file(&other).err().expect("no jurisdiction")),
        format!("{:#}", CaStandards::load(&other).err().expect("no jurisdiction")),
    ] {
        assert!(e.contains("city \"atlantis\"") && e.contains("CityId::jurisdiction") && e.contains("reads no table"), "{e}");
    }
    // and one whose folder does not exist does not resolve at all.
    assert!(DataPaths::for_city(root().clone(), "sf2").is_err());
}
