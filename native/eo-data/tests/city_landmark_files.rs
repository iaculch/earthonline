//! The two files a city may name for its landmarks and its grade-separated
//! roads (`CityId::landmarks_file`, `CityId::structures_file`): Sydney names
//! both, San Francisco (whose landmark set is its content pack and whose
//! separated segments are in its exported contract) and every other city
//! name none, and naming them changes nothing else of a city's definition.
//!
//!   cargo test --release -p eo-data --test city_landmark_files

use eo_data::city::{self, CityId, Pack, StreetContract};
use eo_data::{DataPaths, fixture};
use std::path::PathBuf;

#[test]
fn sydney_names_both_files_in_its_own_folder() {
    let c = CityId::parse(city::SYDNEY).unwrap();
    assert_eq!(c.landmarks_file(), Some(city::LANDMARKS_KIND));
    assert_eq!(c.structures_file(), Some(city::STRUCTURES_KIND));
    assert_eq!(c.rel_file(c.landmarks_file().unwrap()), "public/data/sydney/sydney-landmarks.json.gz");
    assert_eq!(c.rel_file(c.structures_file().unwrap()), "public/data/sydney/sydney-structures.json.gz");
    let nowhere = DataPaths { repo_root: PathBuf::from("/nowhere"), city: c.clone() };
    assert_eq!(nowhere.city.file(&nowhere.repo_root, city::LANDMARKS_KIND), PathBuf::from("/nowhere/public/data/sydney/sydney-landmarks.json.gz"));
    // neither is one of the city's other files.
    for kind in [city::LANDMARKS_KIND, city::STRUCTURES_KIND] {
        assert_ne!(kind, city::STREET_CONTRACT_KIND);
        assert!(kind.ends_with(".json.gz") && !kind.contains('/'), "{kind}");
    }
    // the rest of Sydney's definition is what it was: no pack, its own contract, no structures built over it.
    assert!(c.packs().is_empty() && !c.has(Pack::Landmarks));
    assert_eq!(c.street_contract(), Some(StreetContract::CityFile(city::STREET_CONTRACT_KIND)));
    assert!(c.drawn_streets() && !c.structures_built());
}

#[test]
fn san_francisco_names_neither() {
    let sf = CityId::sf();
    assert_eq!((sf.landmarks_file(), sf.structures_file()), (None, None));
    // its landmark set is its pack and its separated segments are in its exported contract, as before.
    assert!(sf.has(Pack::Landmarks) && sf.packs() == Pack::ALL);
    assert_eq!(sf.street_contract(), Some(StreetContract::Exported));
    assert!(sf.structures_built());
}

#[test]
fn the_fixture_and_an_undefined_city_name_neither() {
    for id in [fixture::CITY_ID, "testville", "sydney2", "new-sydney"] {
        let c = CityId::parse(id).unwrap();
        assert_eq!((c.landmarks_file(), c.structures_file()), (None, None), "{id}");
        assert!(!c.has(Pack::Landmarks) && !c.structures_built(), "{id}");
    }
}

/// The process-wide forms follow the process's city (`EO_CITY`, unset in a
/// test run: San Francisco).
#[test]
fn the_process_forms_follow_the_process_city() {
    let c = city::requested().unwrap();
    assert_eq!(city::landmarks_file(), c.landmarks_file());
    assert_eq!(city::structures_file(), c.structures_file());
    if c == CityId::sf() {
        assert_eq!((city::landmarks_file(), city::structures_file()), (None, None));
    }
}
