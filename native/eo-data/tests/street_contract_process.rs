//! The process-level contract predicates agree with the process's city
//! (its own test binary: nothing here pins a pack).
//!
//!   cargo test --release -p eo-data --test street_contract_process

use eo_data::city::{self, Pack, StreetContract};

#[test]
fn the_process_predicates_follow_the_process_city() {
    let c = city::requested().unwrap();
    assert_eq!(city::street_contract(), c.street_contract());
    assert_eq!(city::drawn_streets(), c.drawn_streets());
    assert_eq!(city::structures_built(), c.structures_built());
    // the exported contract and its pack are one fact.
    assert_eq!(city::street_contract() == Some(StreetContract::Exported), city::has(Pack::StreetContract));
    if c.as_str() == city::DEFAULT {
        assert!(city::drawn_streets() && city::structures_built());
    }
}
