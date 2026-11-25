//! Which way a road record of a city file belongs to
//! (`sim_source::way_of_road_id`), against what a drawn-street contract
//! names in `sid` (`street_contract::way_of_street_id`): a city builder that
//! cuts a way at its extent writes the further pieces as `<way id>-p<n>`,
//! and Sydney's tracked city file holds such records.
//!
//!   cargo test --release -p eo-data --test road_way_ids -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_data::sim_source::{SimSource, way_of_road_id};
use eo_data::street_contract::{drawn_way_ids_in, drawn_way_ids_of, way_of_street_id};
use eo_data::{DataPaths, fixture, standards};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-data-road-way-ids-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

#[test]
fn a_piece_id_names_the_way_it_was_cut_from() {
    assert_eq!(way_of_road_id("172389021"), "172389021");
    assert_eq!(way_of_road_id("172389021-p2"), "172389021");
    assert_eq!(way_of_road_id("172389021-p13"), "172389021");
    // not a piece suffix: the id is its own way.
    for own in ["", "-p2", "172389021-p", "172389021-px", "172389021-q2", "172389021p2", "a-b"] {
        assert_eq!(way_of_road_id(own), own, "{own:?}");
    }
    // a contract names the way, never the piece: a piece id in `sid` is refused.
    assert_eq!(way_of_street_id("sydney-street-172389021"), Some("172389021"));
    assert_eq!(way_of_street_id("sydney-street-172389021-p2"), None);
}

/// Sydney's tracked city file: every road record maps to an OpenStreetMap
/// way id a contract's `sid` can carry and the reader returns; the cut
/// pieces are there (so this is not an empty claim), each beside the first
/// piece of its way, and the file's own `way` field agrees with the mapping.
#[test]
fn every_road_of_sydneys_city_file_maps_to_a_way_a_contract_can_name() {
    let root = DataPaths::discover_root().unwrap();
    let paths = DataPaths::for_city(&root, city::SYDNEY).unwrap();
    let roads = SimSource::load(&paths).unwrap().roads;
    assert!(!roads.is_empty());
    let ids: BTreeSet<&str> = roads.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids.len(), roads.len(), "road ids are unique");
    let (mut pieces, mut vehicle_pieces) = (0, 0);
    for r in &roads {
        let way = r.way_id();
        assert!(digits(way), "road {} maps to way {way:?}", r.id);
        let sid = format!("{}-street-{way}", city::SYDNEY);
        assert_eq!(way_of_street_id(&sid), Some(way), "{sid}");
        if way != r.id {
            pieces += 1;
            vehicle_pieces += standards::is_vehicle_way(&r.highway) as usize;
            assert!(ids.contains(way), "piece {} has no first piece {way}", r.id);
            // its id as it stands could not be a contract's `sid`.
            assert_eq!(way_of_street_id(&format!("{}-street-{}", city::SYDNEY, r.id)), None);
        }
    }
    assert!(pieces > 0 && vehicle_pieces > 0, "{pieces} cut pieces, {vehicle_pieces} of vehicle ways");
    // the file's own `way` field (written on the cut pieces) is the same mapping.
    let raw: serde_json::Value = serde_json::from_slice(&eo_data::read_maybe_gzip(&paths.city_file("city.json.gz")).unwrap()).unwrap();
    let mut with_way = 0;
    for r in raw["roads"].as_array().unwrap() {
        if let Some(way) = r["way"].as_u64() {
            with_way += 1;
            assert_eq!(way_of_road_id(r["id"].as_str().expect("a cut piece has a text id")), way.to_string());
        }
    }
    assert_eq!(with_way, pieces);
}

/// San Francisco's file cuts no way: every record is its own way, so the
/// mapping changes nothing there.
#[test]
fn every_road_of_san_franciscos_city_file_is_its_own_way() {
    let root = DataPaths::discover_root().unwrap();
    let paths = DataPaths::for_city(&root, "sf").unwrap();
    let roads = SimSource::load(&paths).unwrap().roads;
    assert!(roads.len() > 10_000);
    assert!(roads.iter().all(|r| r.way_id() == r.id && digits(&r.id)));
}

/// A temp-root city with a way cut in two (`<n>` and `<n>-p2`): a contract
/// that draws either record names the way, once, in a `sid` the reader
/// returns; the fixture's contract writer never writes a piece id there.
#[test]
fn a_contract_over_a_cut_way_names_the_way_not_the_piece() {
    let root = scratch("cut");
    let all = fixture::vehicle_way_ids();
    let (json, piece) = fixture::city_json_with_cut_way(&all[2], 2).unwrap();
    assert_eq!(piece, format!("{}-p2", all[2]));
    fixture::write_city(&root, fixture::CITY_ID, &json).unwrap();
    let paths = DataPaths::for_city(&root, fixture::CITY_ID).unwrap();
    let roads = SimSource::load(&paths).unwrap().roads;
    assert_eq!(roads.len(), fixture::city_json(None).1.roads + 1);
    let (first, second) = (roads.iter().find(|r| r.id == all[2]).unwrap(), roads.iter().find(|r| r.id == piece).unwrap());
    // four edges cut two and two, the second piece starting where the first ends.
    assert_eq!((first.points.len(), second.points.len()), (3, 3));
    assert_eq!(first.points[2], second.points[0]);
    assert_eq!((first.way_id(), second.way_id()), (all[2].as_str(), all[2].as_str()));
    assert_eq!(second.highway, first.highway);

    let own = StreetContract::CityFile(city::STREET_CONTRACT_KIND);
    let only_way: BTreeSet<String> = [all[2].clone()].into_iter().collect();
    for (drawn, segments) in [(vec![piece.as_str()], 2), (vec![all[2].as_str()], 2), (vec![all[2].as_str(), piece.as_str()], 4)] {
        let file = fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &drawn).unwrap();
        assert_eq!(drawn_way_ids_in(&file).unwrap(), only_way, "{drawn:?}");
        assert_eq!(drawn_way_ids_of(&paths, Some(own)).unwrap().unwrap(), only_way);
        let v: serde_json::Value = serde_json::from_slice(&eo_data::read_maybe_gzip(&file).unwrap()).unwrap();
        let segs = v["segments"].as_array().unwrap();
        assert_eq!(segs.len(), segments, "{drawn:?}");
        assert!(segs.iter().all(|s| s["sid"] == format!("fixture-street-{}", all[2])));
        // segment keys stay unique across the pieces.
        assert_eq!(segs.iter().map(|s| s["k"].as_str().unwrap()).collect::<BTreeSet<_>>().len(), segments);
    }
    let _ = std::fs::remove_dir_all(&root);
}
