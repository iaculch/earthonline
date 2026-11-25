//! A process whose city has no drawn-street contract (its own test binary:
//! the packs are pinned for the whole process): the loader refuses in the
//! words `StreetCity::load` has always used, and names the city.
//!
//!   cargo test --release -p eo-structures --test contract_none

use eo_structures::contract;

#[test]
fn a_city_without_a_contract_is_refused_in_eo_streets_own_words() {
    eo_data::city::pin_packs(&[]);
    assert_eq!(eo_data::city::street_contract(), None);
    let was = format!("{:#}", eo_street::StreetCity::load().err().expect("no contract"));
    let now = format!("{:#}", contract::load().err().expect("no contract"));
    assert_eq!(now, was);
    assert!(now.contains("no drawn-street contract for this city") && now.contains(&eo_data::city::name()), "{now}");
    // a contract file is still read by its path, whatever the process's city has.
    let frozen = eo_data::native_dir().join(eo_data::city::EXPORTED_STREET_CONTRACT);
    assert!(contract::load_file(&frozen, &[]).unwrap().city.segments.len() > 90_000);
}
