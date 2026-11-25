//! Where a city's drawn-street contract comes from
//! (`city::CityId::street_contract`) and which ways a city's own contract
//! file draws (`street_contract::drawn_way_ids`).
//!
//!   cargo test --release -p eo-data --test street_contract -- --nocapture

use eo_data::city::{self, CityId, Pack, StreetContract};
use eo_data::street_contract::{drawn_way_ids, drawn_way_ids_in, drawn_way_ids_of, way_of_street_id};
use eo_data::{DataPaths, fixture};
use flate2::{Compression, write::GzEncoder};
use std::io::Write;
use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-data-street-contract-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write_gz(path: &Path, text: &str) {
    let mut e = GzEncoder::new(Vec::new(), Compression::default());
    e.write_all(text.as_bytes()).unwrap();
    std::fs::write(path, e.finish().unwrap()).unwrap();
}

/// San Francisco's contract is the export beside eo-street and nothing of a
/// city folder; its grade-separated roads can be built; no way is left out.
#[test]
fn san_franciscos_contract_is_the_frozen_export() {
    let sf = CityId::sf();
    assert_eq!(sf.street_contract(), Some(StreetContract::Exported));
    assert!(sf.drawn_streets() && sf.structures_built());
    assert_eq!(StreetContract::Exported.rel_file(&sf), "native/eo-street/data/street-city.json.gz");
    let root = DataPaths::discover_root().unwrap();
    let file = StreetContract::Exported.file(&sf, &root);
    assert!(file.is_file() && file.ends_with("eo-street/data/street-city.json.gz"), "{}", file.display());
    let paths = DataPaths::for_city(&root, "sf").unwrap();
    // a build hash covers the export: no cache hashes it as a city file, and no way is dropped.
    assert_eq!(paths.street_contract_file(), None);
    assert_eq!(drawn_way_ids(&paths).unwrap(), None);
    assert_eq!(drawn_way_ids_of(&paths, Some(StreetContract::Exported)).unwrap(), None);
}

/// The generated fixture and a city this build does not define have no
/// contract: no drawn streets, no structures, no file named, no way left
/// out. The pack lists are as they were.
#[test]
fn a_city_without_a_contract_draws_no_streets() {
    for id in [fixture::CITY_ID, "testville"] {
        let c = CityId::parse(id).unwrap();
        assert_eq!(c.street_contract(), None, "{id}");
        assert!(!c.drawn_streets() && !c.structures_built(), "{id}");
        let paths = DataPaths { repo_root: PathBuf::from("/nowhere"), city: c };
        assert_eq!(paths.street_contract_file(), None, "{id}");
        assert_eq!(drawn_way_ids(&paths).unwrap(), None, "{id}");
    }
    assert!(city::SYDNEY_PACKS.is_empty());
    assert!(Pack::ALL.contains(&Pack::StreetContract) && CityId::sf().packs() == Pack::ALL);
}

/// Sydney's contract is the file of its own data folder: its streets are
/// drawn, no grade-separated road is built over them, the file is named
/// from Sydney's folder and never San Francisco's, and the ways it draws
/// are read from it. Sydney still holds no content pack: the
/// `StreetContract` pack means the frozen export alone.
#[test]
fn sydneys_contract_is_the_file_of_its_own_folder() {
    let c = CityId::parse(city::SYDNEY).unwrap();
    assert_eq!(c.street_contract(), Some(StreetContract::CityFile(city::STREET_CONTRACT_KIND)));
    assert!(c.drawn_streets() && !c.structures_built());
    assert!(!c.has(Pack::StreetContract) && c.packs().is_empty());
    // named without reading anything.
    let nowhere = DataPaths { repo_root: PathBuf::from("/nowhere"), city: c.clone() };
    let (rel, file) = nowhere.street_contract_file().unwrap();
    assert_eq!(rel, "public/data/sydney/sydney-street-city.json.gz");
    assert_eq!(file, PathBuf::from("/nowhere/public/data/sydney/sydney-street-city.json.gz"));
    assert!(!rel.contains("/sf/") && !rel.contains("eo-street"));
    // the tracked file: the ways it draws, as the simulation's rule reads them.
    let root = DataPaths::discover_root().unwrap();
    let paths = DataPaths::for_city(&root, city::SYDNEY).unwrap();
    let ids = drawn_way_ids(&paths).unwrap().expect("Sydney's contract is a city file");
    assert!(!ids.is_empty());
    assert_eq!(ids, drawn_way_ids_in(&paths.street_contract_file().unwrap().1).unwrap());
}

/// A city's own contract file is named from its own folder, never San
/// Francisco's, and the ways it draws are the way ids of its segments.
#[test]
fn a_citys_own_contract_file_names_the_ways_it_draws() {
    let root = scratch("own");
    fixture::write(&root, fixture::CITY_ID, None).unwrap();
    let paths = DataPaths::for_city(&root, fixture::CITY_ID).unwrap();
    let own = StreetContract::CityFile(city::STREET_CONTRACT_KIND);
    let (rel, file) = paths.street_contract_file_of(Some(own)).unwrap();
    assert_eq!(rel, "public/data/fixture/fixture-street-city.json.gz");
    assert_eq!(file, root.join("public/data/fixture/fixture-street-city.json.gz"));
    assert_eq!(own.rel_file(&paths.city), rel);
    assert!(!rel.contains("/sf/") && !rel.contains("eo-street"));
    // no file yet: an error that names it, never another city's streets.
    let e = format!("{:#}", drawn_way_ids_of(&paths, Some(own)).unwrap_err());
    assert!(e.contains("fixture-street-city.json.gz"), "{e}");
    // three segments of two ways (one way cut in two), keys the loader ignores left in.
    write_gz(
        &file,
        r#"{"version":1,"segments":[
            {"k":"fixture-street-9000001:0","id":"a","sid":"fixture-street-9000001","hw":"primary","p":[0,0,10,0]},
            {"k":"fixture-street-9000001:1","id":"b","sid":"fixture-street-9000001","hw":"primary","p":[10,0,20,0]},
            {"k":"fixture-street-9000007:0","id":"c","sid":"fixture-street-9000007","hw":"secondary","p":[0,0,0,10]}
        ],"intersections":[]}"#,
    );
    let ids = drawn_way_ids_of(&paths, Some(own)).unwrap().unwrap();
    assert_eq!(ids.iter().map(String::as_str).collect::<Vec<_>>(), ["9000001", "9000007"]);
    assert_eq!(drawn_way_ids_in(&file).unwrap(), ids);
    // every id is a road of the city file.
    let roads = eo_data::sim_source::SimSource::load(&paths).unwrap().roads;
    assert!(ids.iter().all(|id| roads.iter().any(|r| &r.id == id)));
    // the city's own definition still names no contract, so its rule drops nothing.
    assert_eq!(drawn_way_ids(&paths).unwrap(), None);
    let _ = std::fs::remove_dir_all(&root);
}

/// The fixture's contract writer draws exactly the ways it is given, each
/// edge one segment, and nothing with a width.
#[test]
fn the_fixture_contract_draws_the_ways_it_is_given() {
    let root = scratch("fixture");
    fixture::write(&root, fixture::CITY_ID, None).unwrap();
    let all = fixture::vehicle_way_ids();
    assert_eq!(all.len(), 10);
    let some: Vec<&str> = all.iter().step_by(2).map(String::as_str).collect();
    let file = fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &some).unwrap();
    assert_eq!(file, root.join("public/data/fixture/fixture-street-city.json.gz"));
    let ids = drawn_way_ids_in(&file).unwrap();
    assert_eq!(ids.iter().map(String::as_str).collect::<Vec<_>>(), some);
    let text = String::from_utf8(eo_data::read_maybe_gzip(&file).unwrap()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    // five ways of four edges each; only the keys named in the writer.
    let segs = v["segments"].as_array().unwrap();
    assert_eq!(segs.len(), 20);
    for s in segs {
        let keys: Vec<&str> = s.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["hw", "id", "k", "n", "p", "sid"]);
        assert_eq!(s["p"].as_array().unwrap().len(), 4);
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// A segment that names no way stops the read with the file and the segment.
#[test]
fn a_segment_that_names_no_way_is_an_error() {
    let root = scratch("bad");
    let none = root.join("none.json.gz");
    write_gz(&none, r#"{"segments":[{"id":"a","sid":"x-street-7","p":[0,0,1,0]},{"id":"b","p":[0,0,1,0]}]}"#);
    let e = format!("{:#}", drawn_way_ids_in(&none).unwrap_err());
    assert!(e.contains("none.json.gz") && e.contains("segment 1") && e.contains("no \"sid\""), "{e}");
    let bad = root.join("bad.json.gz");
    write_gz(&bad, r#"{"segments":[{"id":"a","sid":"x-street-main","p":[0,0,1,0]}]}"#);
    let e = format!("{:#}", drawn_way_ids_in(&bad).unwrap_err());
    assert!(e.contains("bad.json.gz") && e.contains("segment 0") && e.contains("x-street-main"), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_way_id_is_the_digits_after_the_last_hyphen() {
    assert_eq!(way_of_street_id("sf-street-8921938"), Some("8921938"));
    assert_eq!(way_of_street_id("sydney-street-1884057"), Some("1884057"));
    assert_eq!(way_of_street_id("1884057"), Some("1884057"));
    for bad in ["", "sf-street-", "sf-street-12a", "street", "-"] {
        assert_eq!(way_of_street_id(bad), None, "{bad:?}");
    }
}

/// The frozen export's own segments all name a way of San Francisco's city
/// file's id form (the rule is the export's, read back).
#[test]
fn every_segment_of_the_frozen_export_names_a_way() {
    let sf = CityId::sf();
    let root = DataPaths::discover_root().unwrap();
    let ids = drawn_way_ids_in(&StreetContract::Exported.file(&sf, &root)).unwrap();
    assert!(ids.len() > 10_000, "{} ways", ids.len());
}
