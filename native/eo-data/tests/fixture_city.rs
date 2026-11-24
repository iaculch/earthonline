//! The generated fixture city (`eo_data::fixture`) through this crate's
//! loaders, by explicit paths: nothing here touches the process's own city,
//! so it runs beside the San Francisco tests. The whole load path, with the
//! process itself running the fixture, is eo-app's `tests/fixture_city.rs`.
//!
//!   cargo test --release -p eo-data --test fixture_city

use eo_data::*;
use std::path::PathBuf;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-data-fixture-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn the_fixture_city_loads_from_its_two_files_alone() {
    let root = scratch("loads");
    let s = fixture::write(&root, fixture::CITY_ID, None).unwrap();
    let names: Vec<String> = std::fs::read_dir(root.join("public/data/fixture")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(!root.join("public/data/sf").exists());
    let p = DataPaths::for_city(&root, fixture::CITY_ID).unwrap();
    assert!(!p.city.requires_footprint_pack() && p.city.packs().is_empty());

    // the extract alone: no footprint pack, no supplement.
    let city = City::load_at(&p, 1.0).expect("a city without a footprint pack");
    assert_eq!((city.roads.len(), city.buildings.len(), city.signals), (s.roads, s.buildings, s.signals));
    assert_eq!((city.merge.pack_records, city.merge.supplement_records, city.merge.dropped_degenerate), (0, 0, 0));
    assert!(city.meta.street_design.is_none());
    // (the simulation's reader scales points by the process's plan; the tags are what is checked here)
    let sim = sim_source::SimSource::load(&p).unwrap();
    assert_eq!(sim.roads.len(), s.roads);
    assert_eq!(sim.roads.iter().filter(|r| r.oneway == sim_source::Oneway::Forward).count(), 1);
    assert!(sim.roads.iter().all(|r| r.layer == 0 && !r.bridge && !r.tunnel));
    assert_eq!(sim.signals.len(), s.signals);

    // its start: a vertex of a vehicle way at grade, the nearest to the map origin.
    let spawn = eo_data::spawn_at_grade(&city.roads, 1.0).expect("the fixture has streets");
    assert!(city.roads.iter().any(|r| r.is_spawn_way() && r.points64.contains(&spawn)), "{spawn:?}");
    // a deck or a tunnel through the origin is not a place to start, nor is a footpath.
    let mut with_deck = city.roads.clone();
    for (highway, bridge, tunnel) in [("motorway", true, false), ("primary", false, true), ("footway", false, false)] {
        let mut r = with_deck[0].clone();
        (r.highway, r.bridge, r.tunnel) = (highway.into(), bridge, tunnel);
        r.points64 = vec![[-1.0, 0.0], [0.0, 0.0], [1.0, 0.0]];
        assert!(!r.is_spawn_way(), "{highway}");
        with_deck.push(r);
    }
    assert_eq!(eo_data::spawn_at_grade(&with_deck, 1.0), Some(spawn));
    if spawn != [0.0, 0.0] {
        let mut r = with_deck[0].clone();
        (r.highway, r.bridge, r.tunnel) = ("residential".into(), false, false);
        r.points64 = vec![[0.0, 0.0], [5.0, 0.0]];
        with_deck.push(r);
        assert_eq!(eo_data::spawn_at_grade(&with_deck, 1.0), Some([0.0, 0.0]), "an at-grade street through the origin is");
    }
    // only bridges and tunnels: no start is found (the map origin stands).
    let none: Vec<eo_data::Road> = city.roads.iter().cloned().map(|mut r| { r.bridge = true; r }).collect();
    assert_eq!(eo_data::spawn_at_grade(&none, 1.0), None);

    // its own projection, in the southern hemisphere, and a site east of Greenwich.
    let f = Frame::load(&p).unwrap();
    assert_eq!(f, Frame::from_meta(&city.meta));
    assert!(f.center_lat < 0.0 && f.center_lon > 0.0);
    assert_eq!(city::Site::load(&p).unwrap().utc_offset_hours, 10.0);

    // the elevation container, city-neutral version, datum offset 0.
    let g = ElevationGrid::decode(&read_maybe_gzip(&p.city_file("elevation.bin.gz")).unwrap()).unwrap();
    assert_eq!(g.meta.version, ELEVATION_GRID_VERSION);
    assert_eq!(g.datum_to_game_y, SEA_LEVEL_Y);
    let y = g.sample(0.0, 0.0).unwrap();
    assert!((y - (fixture::land_height_m(0.0, 0.0) + SEA_LEVEL_Y)).abs() < 0.05, "{y}");
    assert_eq!(g.sample(fixture::SHORE_X_M + 60.0, 0.0), Some(fixture::SEA_BED_M + SEA_LEVEL_Y));

    // land cover: absent; the error names this city's file.
    let e = format!("{:#}", LandCover::load(&p).err().unwrap());
    assert!(e.contains("fixture-land-cover.bin.gz"), "{e}");

    // a pack that is there is read, and must parse.
    std::fs::write(p.city_file("footprints.json.gz"), br#"{"detailBuildings":[{"id":"fp1","building":"yes","height":9,"centroid":[150,-150],"points":[140,-160,160,-160,160,-140,140,-140]}]}"#).unwrap();
    let with_pack = City::load_at(&p, 1.0).unwrap();
    assert_eq!((with_pack.merge.pack_records, with_pack.buildings.len()), (1, s.buildings + 1));
    std::fs::write(p.city_file("footprints.json.gz"), b"not json").unwrap();
    assert!(City::load_at(&p, 1.0).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

/// San Francisco's footprint pack is part of its definition: the same two
/// files under the id `sf` do not load without it, as before this seam.
#[test]
fn san_francisco_still_needs_its_footprint_pack() {
    let root = scratch("sf");
    fixture::write(&root, "sf", None).unwrap();
    let p = DataPaths::for_city(&root, "sf").unwrap();
    assert!(p.city.requires_footprint_pack());
    let e = format!("{:#}", City::load_at(&p, 1.0).err().expect("no footprint pack"));
    assert!(e.contains("sf-footprints.json.gz"), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}
