//! Traffic runs only on the ways a city's own drawn-street contract draws
//! (`NativeSource::without_undrawn_ways`): nothing for San Francisco (the
//! exported contract) or a city without a contract; for a city with a
//! contract file, exactly the vehicle ways it does not draw are dropped.
//!
//!   cargo test --release -p eo-sim --test drawn_ways -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_data::street_contract::{drawn_way_ids, drawn_way_ids_of};
use eo_data::{DataPaths, fixture};
use eo_sim::native::{self, NativeSource};
use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

/// The OSM way a built lane came from (`n<way id>:<piece>-<direction>-<lane>`).
fn way_of(lane_key: &str) -> &str {
    lane_key.strip_prefix('n').and_then(|k| k.split(':').next()).expect("a native lane key")
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-sim-drawn-ways-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The fixture city's source, built with the repository's standards table
/// (the fixture id is the one unassigned city `table_for` lets read it).
fn fixture_source(root: &std::path::Path) -> (DataPaths, NativeSource) {
    fixture::write(root, fixture::CITY_ID, None).unwrap();
    // the standards table is read from the root the paths name: the test's root gets the repository's.
    let repo = DataPaths::discover_root().unwrap();
    let table = "scripts/world-data/sources/california-street-standards.json";
    std::fs::create_dir_all(root.join(table).parent().unwrap()).unwrap();
    std::fs::copy(repo.join(table), root.join(table)).unwrap();
    let paths = DataPaths::for_city(root, fixture::CITY_ID).unwrap();
    let src = native::load(&paths).unwrap();
    (paths, src)
}

/// San Francisco: the rule reads no file, drops nothing, says nothing, and
/// the network is the one it was.
#[test]
fn san_francisco_keeps_every_way() {
    let root = DataPaths::discover_root().unwrap();
    let paths = DataPaths::for_city(&root, "sf").unwrap();
    assert_eq!(paths.city.street_contract(), Some(StreetContract::Exported));
    assert_eq!(drawn_way_ids(&paths).unwrap(), None);
    let mut src = native::load(&paths).unwrap();
    let ways = src.road_count();
    let tiles = native::tiles_around(1596.6, -318.4, 600.0);
    let before: Vec<String> = src.build(&tiles).lanes.iter().map(|l| l.key.clone()).collect();
    assert_eq!(src.without_undrawn_ways_of(&paths, true).unwrap(), None);
    assert_eq!(src.without_undrawn_ways_of(&paths, false).unwrap(), None);
    assert_eq!(src.without_undrawn_ways(None), None);
    assert_eq!(src.road_count(), ways);
    let after: Vec<String> = src.build(&tiles).lanes.iter().map(|l| l.key.clone()).collect();
    assert_eq!(after, before);
    assert!(!before.is_empty());
}

/// A city in a temporary root: with no contract (its own definition) nothing
/// is dropped; with a contract file that draws some of its vehicle ways,
/// exactly the others go, and no lane is left on one.
#[test]
fn a_city_with_its_own_contract_drops_exactly_the_undrawn_vehicle_ways() {
    let root = scratch("own");
    let (paths, mut plain) = fixture_source(&root);
    let all = fixture::vehicle_way_ids();
    assert_eq!(plain.road_count(), all.len());
    // its own definition: no contract, so no rule.
    assert_eq!(paths.city.street_contract(), None);
    assert_eq!(plain.without_undrawn_ways_of(&paths, true).unwrap(), None);
    assert_eq!(plain.without_undrawn_ways_of(&paths, false).unwrap(), None);
    assert_eq!(plain.road_count(), all.len());
    let tiles = native::tiles_around(0.0, 0.0, 400.0);
    let lanes_of = |s: &NativeSource| s.build(&tiles).lanes.iter().map(|l| way_of(&l.key).to_string()).collect::<HashSet<String>>();
    assert_eq!(lanes_of(&plain), all.iter().cloned().collect::<HashSet<_>>(), "every vehicle way carries lanes");

    // a contract that draws seven of the ten.
    let drawn: Vec<&str> = all.iter().map(String::as_str).filter(|id| ![all[1].as_str(), all[4].as_str(), all[8].as_str()].contains(id)).collect();
    fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &drawn).unwrap();
    let ids = drawn_way_ids_of(&paths, Some(StreetContract::CityFile(city::STREET_CONTRACT_KIND))).unwrap().unwrap();
    assert_eq!(ids, drawn.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>());
    let (_, mut some) = fixture_source(&root);
    assert_eq!(some.without_undrawn_ways(Some(&ids)), Some(3));
    assert_eq!(some.road_count(), 7);
    assert_eq!(lanes_of(&some), ids.iter().cloned().collect::<HashSet<_>>(), "lanes on the drawn ways and on no other");
    // a second call finds nothing more.
    assert_eq!(some.without_undrawn_ways(Some(&ids)), Some(0));

    // an undrawn way somebody built (it is in the level table) is kept.
    let (_, built) = fixture_source(&root);
    let mut built = built.with_levels([(all[4].clone(), 1i8)].into_iter().collect());
    assert_eq!(built.without_undrawn_ways(Some(&ids)), Some(2));
    assert!(lanes_of(&built).contains(&all[4]));

    // a contract that draws nothing leaves no traffic at all.
    let (_, mut none) = fixture_source(&root);
    assert_eq!(none.without_undrawn_ways(Some(&BTreeSet::new())), Some(all.len()));
    assert_eq!(none.road_count(), 0);
    assert!(none.build(&tiles).lanes.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
