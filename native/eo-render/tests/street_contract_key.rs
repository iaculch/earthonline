//! The drawn-street contract in the kit tile cache key
//! (`kit::inputs_key_with`): San Francisco's frozen export and a city
//! without a contract add nothing to the key (their cooked tiles stay
//! theirs), and a city's own contract file is in it, name and bytes, with
//! the contract loader's option tag, whenever the floors stand on streets.
//!
//!   cargo test --release -p eo-render --test street_contract_key -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_data::{DataPaths, fixture};
use eo_render::kit::{inputs_key, inputs_key_with, inputs_key_with_contract};
use std::path::PathBuf;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-render-street-contract-key-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// San Francisco, on the repository's own files: the key with its contract
/// (the frozen export) is the key with none, streets on or off, with or
/// without a street tag. Nothing was added to what it hashes.
#[test]
fn san_franciscos_key_takes_nothing_from_its_contract() {
    let root = DataPaths::discover_root().unwrap();
    let sf = DataPaths::for_city(&root, "sf").unwrap();
    assert_eq!(sf.city.street_contract(), Some(StreetContract::Exported));
    assert_eq!(sf.street_contract_file(), None);
    let palette = vec!["a".to_string(), "b".to_string()];
    for streets in [true, false] {
        for tag in ["", "street-structure-joins-v1:0123456789abcdef"] {
            let k = inputs_key_with(&sf, &palette, streets, tag);
            assert_eq!(k, inputs_key_with_contract(&sf, &palette, streets, tag, None), "streets {streets} tag {tag:?}");
            assert_eq!(k, inputs_key_with_contract(&sf, &palette, streets, tag, Some(StreetContract::Exported)), "streets {streets} tag {tag:?}");
        }
        assert_eq!(inputs_key(&sf, &palette, streets), inputs_key_with(&sf, &palette, streets, ""));
    }
    assert_ne!(inputs_key(&sf, &palette, true), inputs_key(&sf, &palette, false));
}

/// A city with a contract file of its own, in a temporary root: its key
/// moves with the file's bytes and with the option tag, and only when the
/// floors stand on streets.
#[test]
fn a_citys_own_contract_file_and_option_tag_are_in_its_key() {
    let root = scratch("own");
    fixture::write(&root, fixture::CITY_ID, None).unwrap();
    let paths = DataPaths::for_city(&root, fixture::CITY_ID).unwrap();
    let own = Some(StreetContract::CityFile(city::STREET_CONTRACT_KIND));
    let palette = vec!["a".to_string()];
    // the city's own definition names no contract: its key is the key without one.
    assert_eq!(paths.city.street_contract(), None);
    let none_on = inputs_key_with(&paths, &palette, true, "");
    assert_eq!(none_on, inputs_key_with_contract(&paths, &palette, true, "", None));

    let ways = fixture::vehicle_way_ids();
    let all: Vec<&str> = ways.iter().map(String::as_str).collect();
    // no file yet: the name alone is in the key.
    let absent = inputs_key_with_contract(&paths, &palette, true, "", own);
    assert_ne!(absent, none_on);
    fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &all).unwrap();
    let first = inputs_key_with_contract(&paths, &palette, true, "", own);
    assert_ne!(first, absent);
    assert_eq!(first, inputs_key_with_contract(&paths, &palette, true, "", own), "the key is deterministic");
    // other bytes: one way fewer drawn.
    fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &all[1..]).unwrap();
    let second = inputs_key_with_contract(&paths, &palette, true, "", own);
    assert_ne!(second, first);
    // the same bytes again: the same key.
    fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &all).unwrap();
    assert_eq!(inputs_key_with_contract(&paths, &palette, true, "", own), first);
    // the option tag, as the caller appends it to the street tag.
    let tagged = inputs_key_with_contract(&paths, &palette, true, "street-options-v1:unmarked_highways=+pedestrian", own);
    assert_ne!(tagged, first);
    assert_ne!(tagged, inputs_key_with_contract(&paths, &palette, true, "street-options-v1:exclude_highways=+pedestrian", own));
    // streets off: no floor stands on the contract, and neither it nor the tag is in the key.
    let off = inputs_key_with(&paths, &palette, false, "");
    assert_eq!(off, inputs_key_with_contract(&paths, &palette, false, "", own));
    assert_eq!(off, inputs_key_with_contract(&paths, &palette, false, "street-options-v1:unmarked_highways=+pedestrian", own));
    assert_ne!(off, first);
    let _ = std::fs::remove_dir_all(&root);
}
