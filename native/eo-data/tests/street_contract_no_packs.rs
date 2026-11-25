//! A process whose city is pinned to no content pack (its own test binary,
//! as `city_no_packs`): the process has no drawn-street contract, so every
//! `streets` default is off and no grade-separated road is built, while San
//! Francisco's own definition still names the frozen export.
//!
//!   cargo test --release -p eo-data --test street_contract_no_packs

use eo_data::city::{self, CityId, StreetContract};

#[test]
fn a_process_without_the_contract_pack_has_no_contract() {
    city::pin_packs(&[]);
    assert_eq!(city::street_contract(), None);
    assert!(!city::drawn_streets() && !city::structures_built());
    assert_eq!(CityId::sf().street_contract(), Some(StreetContract::Exported));
}
