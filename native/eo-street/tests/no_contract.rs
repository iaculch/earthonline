//! A city without a drawn-street contract (`eo_data::city::Pack::StreetContract`).
//! The contract beside this crate (`data/street-city.json.gz`) is San
//! Francisco's; a process whose city has none (its own test binary: the packs
//! are pinned for the whole process) gets an error that says so, never San
//! Francisco's streets, and runs as with `--no-streets`. San Francisco's own
//! load is what every other test of this crate runs.
//!
//!   cargo test --release -p eo-street --test no_contract

use eo_street::{StreetCity, StreetOptions};

#[test]
fn a_city_without_a_street_contract_draws_no_streets() {
    eo_data::city::pin_packs(&[]);
    assert!(!StreetCity::available());
    let e = format!("{:#}", StreetCity::load().err().expect("no contract"));
    assert!(e.contains("no drawn-street contract"), "{e}");
    // the file itself is still San Francisco's contract, readable by its path.
    let sf = StreetCity::load_gz(&eo_data::native_dir().join("eo-street/data/street-city.json.gz")).unwrap();
    assert!(!sf.segments.is_empty());
    // the surface options are rules, not a city's streets: they load for any city.
    assert!(StreetOptions::load().is_ok());
}
