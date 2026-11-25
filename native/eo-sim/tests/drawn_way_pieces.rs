//! A way a city builder cut at its extent is several road records
//! (`<way id>` and `<way id>-p<n>`), and a drawn-street contract names the
//! way: `NativeSource::without_undrawn_ways` keeps every record of a drawn
//! way and drops every record of an undrawn one.
//!
//!   cargo test --release -p eo-sim --test drawn_way_pieces -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_data::street_contract::drawn_way_ids_of;
use eo_data::{DataPaths, fixture};
use eo_sim::native::{self, NativeSource};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// The road record a built lane came from (`n<record id>:<piece>-<direction>-<lane>`).
fn record_of(lane_key: &str) -> &str {
    lane_key.strip_prefix('n').and_then(|k| k.split(':').next()).expect("a native lane key")
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-sim-drawn-way-pieces-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The fixture city with the way `way` cut in two, and its source (the
/// standards table is read from the root the paths name: the repository's).
fn cut_city(root: &Path, way: &str) -> (DataPaths, String) {
    let (json, piece) = fixture::city_json_with_cut_way(way, 2).unwrap();
    fixture::write_city(root, fixture::CITY_ID, &json).unwrap();
    let repo = DataPaths::discover_root().unwrap();
    let table = "scripts/world-data/sources/california-street-standards.json";
    std::fs::create_dir_all(root.join(table).parent().unwrap()).unwrap();
    std::fs::copy(repo.join(table), root.join(table)).unwrap();
    (DataPaths::for_city(root, fixture::CITY_ID).unwrap(), piece)
}

#[test]
fn every_piece_of_a_drawn_way_keeps_its_traffic_and_no_piece_of_an_undrawn_one() {
    let root = scratch("cut");
    let all = fixture::vehicle_way_ids();
    let way = all[2].clone();
    let (paths, piece) = cut_city(&root, &way);
    let own = StreetContract::CityFile(city::STREET_CONTRACT_KIND);
    let tiles = native::tiles_around(0.0, 0.0, 400.0);
    let records = |s: &NativeSource| s.build(&tiles).lanes.iter().map(|l| record_of(&l.key).to_string()).collect::<HashSet<String>>();
    let load = || native::load(&paths).unwrap();
    let every: HashSet<String> = all.iter().cloned().chain([piece.clone()]).collect();
    assert_eq!(load().road_count(), all.len() + 1);
    assert_eq!(records(&load()), every, "both records of the cut way carry lanes");

    // the contract draws one record of the cut way (either one), and one other way: both records are kept.
    for one in [way.as_str(), piece.as_str()] {
        fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &[one, all[7].as_str()]).unwrap();
        let ids = drawn_way_ids_of(&paths, Some(own)).unwrap().unwrap();
        assert_eq!(ids, [way.clone(), all[7].clone()].into_iter().collect::<BTreeSet<_>>(), "drawing {one}");
        let mut src = load();
        assert_eq!(src.without_undrawn_ways(Some(&ids)), Some(all.len() - 2), "drawing {one}");
        assert_eq!(src.road_count(), 3);
        assert_eq!(records(&src), [way.clone(), piece.clone(), all[7].clone()].into_iter().collect::<HashSet<_>>(), "drawing {one}");
    }

    // the contract draws neither record: both go, and nothing else does.
    let others: Vec<&str> = all.iter().map(String::as_str).filter(|id| *id != way).collect();
    fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &others).unwrap();
    let ids = drawn_way_ids_of(&paths, Some(own)).unwrap().unwrap();
    assert!(!ids.contains(&way) && !ids.contains(&piece));
    let mut src = load();
    assert_eq!(src.without_undrawn_ways(Some(&ids)), Some(2));
    assert_eq!(records(&src), others.iter().map(|s| s.to_string()).collect::<HashSet<_>>());

    // an undrawn piece somebody built (the level table lists the record) is kept alone.
    let mut built = load().with_levels([(piece.clone(), 1i8)].into_iter().collect());
    assert_eq!(built.without_undrawn_ways(Some(&ids)), Some(1));
    let left = records(&built);
    assert!(left.contains(&piece) && !left.contains(&way));
    let _ = std::fs::remove_dir_all(&root);
}
