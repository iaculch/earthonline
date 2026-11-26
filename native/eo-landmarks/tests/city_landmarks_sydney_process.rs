//! The opt-in of a city's landmark set from the environment, in a process
//! whose city is Sydney (`EO_CITY=sydney`, `EO_CITY_LANDMARKS=1`, set here
//! before anything reads them): the process-wide forms are on, one record
//! is claimed, the Opera House's (the bridge takes none; `--no-opera-house`
//! and the landmarks' own switches give it back), and no walkable deck of
//! San Francisco's access set is built.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-landmarks --test city_landmarks_sydney_process

use eo_data::city::{self, Pack};
use eo_landmarks::features::{self, CityFeature, OptIn};
use eo_landmarks::set::{self, Options};

#[test]
fn sydney_with_the_environment_opt_in_is_on_and_claims_the_opera_house_record_alone() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(city::ENV, city::SYDNEY);
        std::env::remove_var(features::CITY_LANDMARKS_ENV);
    }
    assert!(!city::has(Pack::Landmarks) && city::landmarks_file() == Some(city::LANDMARKS_KIND));
    // off by default on Sydney too.
    assert_eq!(features::city_landmarks_asked(), None);
    assert!(!features::city_landmarks() && CityFeature::ALL.iter().all(|f| !features::city_feature(*f)));
    let off = (set::claimed_records(), set::claimed_records_with(Options::default()), set::claimed_records_with(Options::off()));
    assert!(off.0.is_empty() && off.1.is_empty() && off.2.is_empty());

    // SAFETY: as above.
    unsafe { std::env::set_var(features::CITY_LANDMARKS_ENV, "1") };
    assert_eq!(features::city_landmarks_asked(), Some(OptIn::Environment));
    assert!(features::city_landmarks() && CityFeature::ALL.iter().all(|f| features::city_feature(*f)));
    let sydney = city::requested().unwrap();
    assert!(features::city_landmarks_line(&sydney).unwrap().starts_with("city: sydney landmark set on (EO_CITY_LANDMARKS=1): the harbour bridge on (its pylons; its deck and arch held out by the landmarks file), "));
    // one claim, the Opera House's record (the file's `operaHouse.record`), whatever the
    // options; San Francisco's own claims stay empty; no walkable deck, none of San Francisco's features.
    let opera: std::collections::HashSet<String> = ["r9596872".to_string()].into();
    assert_eq!((set::claimed_records(), set::claimed_records_with(Options::default()), set::claimed_records_with(Options::off())), (off.0.clone(), opera.clone(), opera.clone()));
    assert!(eo_landmarks::access::AccessSet::build(&|_, _| Some(0.0)).decks.is_empty());
    assert!(!features::landmarks_pack() && !features::ferry_building() && !features::tram_tracks() && !features::corridor_palms());

    // a part's switch and the landmarks' own switches reach the process-wide forms.
    features::apply_city_switches(&["--no-opera-house".to_string()]);
    assert!(features::city_landmarks() && !features::city_feature(CityFeature::OperaHouse) && features::city_feature(CityFeature::HarbourBridge));
    assert_eq!((set::claimed_records(), set::claimed_records_with(Options::default()), set::claimed_records_with(Options::off())), off, "--no-opera-house: a record claimed");
    features::set_city_feature(CityFeature::OperaHouse, true);
    features::apply_city_switches(&["--no-landmarks2".to_string()]);
    assert!(!features::city_landmarks() && CityFeature::ALL.iter().all(|f| !features::city_feature(*f)));
    assert_eq!((set::claimed_records(), set::claimed_records_with(Options::default()), set::claimed_records_with(Options::off())), off, "--no-landmarks2: a record claimed");

    // another value in the environment is not the opt-in.
    features::set_city_landmarks_allowed(true);
    // SAFETY: as above.
    unsafe { std::env::set_var(features::CITY_LANDMARKS_ENV, "0") };
    assert_eq!(features::city_landmarks_asked(), None);
    assert!(!features::city_landmarks());
}
