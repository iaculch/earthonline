//! The opt-in seam of a city's landmark set built from its own data file
//! (`eo_landmarks::features`, `--city-landmarks` / `EO_CITY_LANDMARKS=1`),
//! in a process whose city is San Francisco (`EO_CITY` unset): the opt-in
//! and the four part switches change nothing for a city with the landmark
//! pack; for Sydney they turn the (still empty) set on and off.
//!
//! The settings are process-wide, so one test holds every step in order.
//!
//!   cargo test --release -p eo-landmarks --test city_landmarks

use eo_data::city::{self, CityId, Pack};
use eo_data::{DataPaths, fixture};
use eo_landmarks::features::{self, CityFeature, OptIn};
use eo_landmarks::set::{self, Options};

fn is_empty(s: &eo_landmarks::LandmarkSet) -> bool {
    s.landmarks.is_empty() && s.lights.is_empty() && s.tower_lights.is_empty() && s.walls.is_empty() && s.wall_material.is_none() && s.structures.is_empty() && s.press.is_none() && s.census.is_none() && s.access.is_none() && s.docks.is_empty() && s.berths.is_empty() && s.piers_built == (0, 0) && s.docks_built == (0, 0, 0.0)
}

#[test]
fn the_opt_in_is_off_by_default_changes_nothing_with_the_pack_and_gives_sydney_an_empty_set() {
    if std::env::var_os(city::ENV).is_some() || std::env::var_os(features::CITY_LANDMARKS_ENV).is_some() {
        eprintln!("skipped: {} or {} is set; this test is San Francisco's process without the opt-in", city::ENV, features::CITY_LANDMARKS_ENV);
        return;
    }
    let sf = CityId::sf();
    let sydney = CityId::parse(city::SYDNEY).unwrap();
    let others = [CityId::parse(fixture::CITY_ID).unwrap(), CityId::parse("testville").unwrap()];
    let all = |c: &CityId| CityFeature::ALL.map(|f| features::city_feature_in(c, f));

    // The switches' names, as eo-app and eo-server accept them.
    assert_eq!(features::CITY_SWITCHES, ["--city-landmarks", "--no-harbour-bridge", "--no-viaducts", "--no-opera-house", "--no-quay-edge"]);
    assert_eq!(CityFeature::ALL.map(CityFeature::switch), ["--no-harbour-bridge", "--no-viaducts", "--no-opera-house", "--no-quay-edge"]);
    assert_eq!(features::CITY_LANDMARKS_ENV, "EO_CITY_LANDMARKS");

    // Which city can have a set of its own data: Sydney alone.
    assert!(features::city_landmarks_defined_for(&sydney));
    assert!(!features::city_landmarks_defined_for(&sf) && sf.has(Pack::Landmarks));
    assert!(others.iter().all(|c| !features::city_landmarks_defined_for(c)));

    // Default: not asked for, off for every city and every part, no line.
    assert_eq!(features::city_landmarks_asked(), None);
    for c in [&sf, &sydney].into_iter().chain(&others) {
        assert!(!features::city_landmarks_in(c) && all(c) == [false; 4], "{c}");
        assert_eq!(features::city_landmarks_line(c), None, "{c}");
    }
    assert!(!features::city_landmarks() && CityFeature::ALL.iter().all(|f| !features::city_feature(*f)));

    // San Francisco's claims and decks before the opt-in.
    let claims_before = (set::claimed_records(), set::claimed_records_with(Options::default()), set::claimed_records_with(Options::off()));
    assert!(claims_before.0.contains(eo_landmarks::ferry_building::RECORD) && claims_before.1.len() > claims_before.0.len() && claims_before.2.is_empty());
    let flat = |_: f64, _: f64| Some(0.0);
    let decks_before = eo_landmarks::access::AccessSet::build(&flat).decks.len();
    assert!(decks_before > 0);

    // Sydney's set with the opt-in off: empty, as every city without the pack.
    let root = DataPaths::discover_root().unwrap();
    let ca = eo_data::CaStandards::load(&DataPaths::for_city(&root, "sf").unwrap()).unwrap();
    let sydney_paths = DataPaths::for_city(&root, city::SYDNEY).unwrap();
    assert!(is_empty(&eo_landmarks::LandmarkSet::build_with(&sydney_paths, &flat, &ca, Options::default()).unwrap()));

    // Only "1" in the environment is the opt-in.
    for (v, on) in [(None, false), (Some(""), false), (Some("0"), false), (Some("on"), false), (Some("true"), false), (Some("1"), true), (Some(" 1 "), true), (Some("11"), false)] {
        assert_eq!(features::city_landmarks_env_in(v), on, "{v:?}");
    }

    // A command line without the switches changes nothing.
    features::apply_city_switches(&["eo-app".to_string(), "--city".to_string(), "sydney".to_string(), "--bench".to_string(), "--no-streets".to_string()]);
    assert_eq!(features::city_landmarks_asked(), None);
    assert!(!features::city_landmarks_in(&sydney));

    // The opt-in by the switch.
    features::apply_city_switches(&["eo-app".to_string(), "--city-landmarks".to_string()]);
    assert_eq!(features::city_landmarks_asked(), Some(OptIn::Switch));
    // Sydney: the set and its four parts are on.
    assert!(features::city_landmarks_in(&sydney) && all(&sydney) == [true; 4]);
    assert_eq!(
        features::city_landmarks_line(&sydney).as_deref(),
        Some("city: sydney landmark set on (--city-landmarks): the harbour bridge on, the viaducts on, the Opera House on, the quay edge on; of them the harbour bridge and the viaducts are built, the Opera House and the quay edge build nothing yet")
    );
    // ... and one part is built from it, the harbour bridge, on the grid its file was built
    // on and on no other ground: here (a flat ground, in a process whose city is San
    // Francisco) it is an error, not a bridge on the wrong ground, under every option.
    // tests/city_bridge_sydney_process.rs builds it in a Sydney process and holds it to its data.
    for opts in [Options::default(), Options::off()] {
        let e = eo_landmarks::LandmarkSet::build_with(&sydney_paths, &flat, &ca, opts).expect_err("a bridge on a ground that is not the file's grid");
        assert!(format!("{e:#}").contains("not the grid the file was built on"), "{e:#}");
    }
    assert!(eo_landmarks::city_set::claimed_records().is_empty());
    // A city with the pack, the fixture and an undefined city: off, one line that says so.
    assert!(!features::city_landmarks_in(&sf) && all(&sf) == [false; 4]);
    assert_eq!(features::city_landmarks_line(&sf).as_deref(), Some("city: sf has no landmark set of its own data: --city-landmarks has no effect"));
    for c in &others {
        assert!(!features::city_landmarks_in(c) && all(c) == [false; 4], "{c}");
        assert_eq!(features::city_landmarks_line(c), Some(format!("city: {c} has no landmark set of its own data: --city-landmarks has no effect")));
    }
    // This process is San Francisco: its process-wide forms stay off and its claims and decks are what they were.
    assert!(!features::city_landmarks() && CityFeature::ALL.iter().all(|f| !features::city_feature(*f)));
    assert!(features::landmarks_pack() && features::ferry_building() && features::tram_tracks() && features::corridor_palms());
    assert_eq!((set::claimed_records(), set::claimed_records_with(Options::default()), set::claimed_records_with(Options::off())), claims_before);
    assert_eq!(eo_landmarks::access::AccessSet::build(&flat).decks.len(), decks_before);

    // Each part's switch turns that part off and no other.
    for (i, f) in CityFeature::ALL.into_iter().enumerate() {
        features::apply_city_switches(&[f.switch().to_string()]);
        let want: [bool; 4] = std::array::from_fn(|k| k > i);
        assert_eq!(all(&sydney), want, "{f:?}");
        assert!(features::city_landmarks_in(&sydney), "a part's switch leaves the set on");
        assert_eq!(all(&sf), [false; 4]);
    }
    assert_eq!(
        features::city_landmarks_line(&sydney).as_deref(),
        Some("city: sydney landmark set on (--city-landmarks): the harbour bridge off (--no-harbour-bridge), the viaducts off (--no-viaducts), the Opera House off (--no-opera-house), the quay edge off (--no-quay-edge); of them the harbour bridge and the viaducts are built, the Opera House and the quay edge build nothing yet")
    );
    // with every part off the set is the empty one again, the opt-in still on.
    assert!(is_empty(&eo_landmarks::LandmarkSet::build_with(&sydney_paths, &flat, &ca, Options::default()).unwrap()));
    for f in CityFeature::ALL {
        features::set_city_feature(f, true);
    }
    assert_eq!(all(&sydney), [true; 4]);

    // `--no-landmarks` and `--no-landmarks2` turn the whole set off, and the line says so.
    for off in ["--no-landmarks", "--no-landmarks2"] {
        features::apply_city_switches(&[off.to_string()]);
        assert!(!features::city_landmarks_in(&sydney) && all(&sydney) == [false; 4], "{off}");
        assert_eq!(features::city_landmarks_line(&sydney).as_deref(), Some("city: sydney landmark set asked for (--city-landmarks) and off: --no-landmarks and --no-landmarks2 turn it off"));
        assert!(is_empty(&eo_landmarks::LandmarkSet::build_with(&sydney_paths, &flat, &ca, Options::default()).unwrap()));
        features::set_city_landmarks_allowed(true);
        assert!(features::city_landmarks_in(&sydney));
    }

    // The opt-in by the environment alone reads the same and names itself.
    features::set_city_landmarks(false);
    assert_eq!(features::city_landmarks_asked(), None);
    assert_eq!(features::city_landmarks_line_of(&sydney, OptIn::Environment, true, [true, false, true, true]).as_deref(), Some("city: sydney landmark set on (EO_CITY_LANDMARKS=1): the harbour bridge on, the viaducts off (--no-viaducts), the Opera House on, the quay edge on; of them the harbour bridge and the viaducts are built, the Opera House and the quay edge build nothing yet"));
    assert_eq!(features::city_landmarks_line_of(&sf, OptIn::Environment, true, [true; 4]).as_deref(), Some("city: sf has no landmark set of its own data: EO_CITY_LANDMARKS=1 has no effect"));
    for line in [features::city_landmarks_line_of(&sydney, OptIn::Switch, true, [true; 4]), features::city_landmarks_line_of(&sydney, OptIn::Switch, false, [true; 4]), features::city_landmarks_line_of(&sf, OptIn::Switch, true, [true; 4])] {
        assert_eq!(line.unwrap().lines().count(), 1);
    }
}
