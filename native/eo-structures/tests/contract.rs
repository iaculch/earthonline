//! The contract loader (`eo_structures::contract`): San Francisco gets its
//! frozen export and the compiled options, a contract file is read by its
//! own path and is never San Francisco's, the option tag names what an edit
//! changed. (The scan that keeps every other crate's source off the frozen
//! export is eo-app's `tests/street_contract_seam.rs`: eo-app sees them all.)
//!
//!   cargo test --release -p eo-structures --test contract -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_data::fixture;
use eo_street::{StreetCity, StreetOptions};
use eo_structures::contract::{self, OptionEdit};
use std::path::PathBuf;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-structures-contract-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// San Francisco (this process's city unless `EO_CITY` says otherwise): the
/// loader's contract is the frozen export, segment for segment, the options
/// are the compiled ones and the tag is empty.
#[test]
fn san_francisco_loads_its_frozen_export_with_an_empty_tag() {
    if city::requested().unwrap().as_str() != city::DEFAULT {
        return;
    }
    assert_eq!(city::street_contract(), Some(StreetContract::Exported));
    assert!(contract::option_edits(StreetContract::Exported).is_empty());
    let got = contract::load().unwrap();
    let was = StreetCity::load().unwrap();
    assert_eq!(got.option_tag, "");
    assert_eq!(got.city.segments.len(), was.segments.len());
    assert!(got.city.segments.len() > 90_000);
    assert_eq!(got.city.intersections.len(), was.intersections.len());
    assert_eq!(got.city.crossings.len(), was.crossings.len());
    for (a, b) in got.city.segments.iter().zip(&was.segments) {
        assert_eq!((&a.key, &a.street_id, &a.points, a.width.to_bits()), (&b.key, &b.street_id, &b.points, b.width.to_bits()));
    }
    let base = StreetOptions::load().unwrap();
    assert_eq!(got.options.exclude_highways, base.exclude_highways);
    assert_eq!(got.options.unmarked_highways, base.unmarked_highways);
    assert_eq!(got.options.road_lift.to_bits(), base.road_lift.to_bits());
    assert_eq!(contract::option_tag(&got.options).unwrap(), "");
}

/// A city in a temporary root with a contract of its own: the loader reads
/// that file by its path, on this process's ground plan, and nothing of San
/// Francisco's comes with it.
#[test]
fn a_contract_file_is_read_by_its_own_path() {
    let root = scratch("own");
    fixture::write(&root, fixture::CITY_ID, None).unwrap();
    let ways = fixture::vehicle_way_ids();
    let ways: Vec<&str> = ways.iter().map(String::as_str).collect();
    let file = fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &ways).unwrap();
    assert!(file.starts_with(&root));
    let got = contract::load_file(&file, &[]).unwrap();
    assert_eq!(got.option_tag, "");
    // ten ways of four edges, every one the fixture's.
    assert_eq!(got.city.segments.len(), 40);
    assert!(got.city.segments.iter().all(|s| s.street_id.as_deref().is_some_and(|id| id.starts_with("fixture-street-9"))));
    assert!(got.city.segments.iter().all(|s| !s.id.starts_with("sf-") && s.key.as_deref().is_some_and(|k| k.starts_with("fixture-street-"))));
    assert!(got.city.intersections.is_empty() && got.city.crossings.is_empty() && got.city.continental.is_empty());
    // on the process's ground plan, as `StreetCity::load` puts San Francisco's.
    let s = eo_data::groundscale::scale();
    let reach = got.city.segments.iter().flat_map(|g| g.points.iter().flat_map(|p| [p[0].abs(), p[1].abs()])).fold(0.0, f64::max);
    assert!((reach - 2.0 * fixture::BLOCK_M * s).abs() < 1e-9, "the streets reach {reach} m at ground scale {s}");
    // a path with no file is an error that names it.
    let e = format!("{:#}", contract::load_file(&root.join("public/data/fixture/absent.json.gz"), &[]).err().expect("no file"));
    assert!(e.contains("absent.json.gz"), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The option tag: empty for the compiled options, and for an edit that
/// changes nothing; otherwise the fields changed, in a fixed order, whatever
/// order the edits came in.
#[test]
fn the_option_tag_names_every_field_an_edit_changed() {
    let base = StreetOptions::load().unwrap();
    assert_eq!(contract::option_tag(&base).unwrap(), "");
    let held = base.exclude_highways.iter().next().cloned();
    if let Some(h) = held {
        let mut o = base.clone();
        contract::apply_edits(&mut o, &[OptionEdit::ExcludeHighway(h)]);
        assert_eq!(contract::option_tag(&o).unwrap(), "", "a class already excluded is no change");
    }
    let (a, b) = ("test-class-a".to_string(), "test-class-b".to_string());
    assert!(!base.exclude_highways.contains(&a) && !base.unmarked_highways.contains(&a));
    let edits = [OptionEdit::UnmarkHighway(b.clone()), OptionEdit::ExcludeHighway(b.clone()), OptionEdit::ExcludeHighway(a.clone())];
    let mut o = base.clone();
    contract::apply_edits(&mut o, &edits);
    assert!(o.exclude_highways.contains(&a) && o.exclude_highways.contains(&b) && o.unmarked_highways.contains(&b));
    let tag = contract::option_tag(&o).unwrap();
    assert_eq!(tag, "street-options-v1:exclude_highways=+test-class-a,+test-class-b;unmarked_highways=+test-class-b");
    let mut rev = base.clone();
    let mut back = edits.to_vec();
    back.reverse();
    contract::apply_edits(&mut rev, &back);
    assert_eq!(contract::option_tag(&rev).unwrap(), tag);
    // one field alone, and a different class, are different tags.
    let mut one = base.clone();
    contract::apply_edits(&mut one, &[OptionEdit::UnmarkHighway(a.clone())]);
    assert_eq!(contract::option_tag(&one).unwrap(), "street-options-v1:unmarked_highways=+test-class-a");
    // a class taken out of a field is named too (whoever changed the options).
    if let Some(h) = base.unmarked_highways.iter().min().cloned() {
        let mut less = base.clone();
        less.unmarked_highways.remove(&h);
        assert_eq!(contract::option_tag(&less).unwrap(), format!("street-options-v1:unmarked_highways=-{h}"));
    }
    // the loader's tag is the tag of the options it returns.
    let root = scratch("tag");
    fixture::write(&root, fixture::CITY_ID, None).unwrap();
    let file = fixture::write_street_contract(&root, fixture::CITY_ID, city::STREET_CONTRACT_KIND, &[]).unwrap();
    let got = contract::load_file(&file, &edits).unwrap();
    assert_eq!(got.option_tag, tag);
    assert_eq!(contract::option_tag(&got.options).unwrap(), tag);
    let _ = std::fs::remove_dir_all(&root);
}
