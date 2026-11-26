//! The structures byte and the landmark decks in a process whose city is
//! Sydney with the landmark opt-in from the environment (`EO_CITY=sydney`,
//! `EO_CITY_LANDMARKS=1`, set here before anything reads them): the byte
//! carries the bits of the parts that are on, and what the opt-in adds to
//! the collision world is the harbour bridge's pylon walls (four towers,
//! four base pieces) and its deck, and the quay edge's wall and pier decks
//! (`tests/city_quay_sydney_process.rs` holds those): no cut, no lift.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-net --test city_landmark_bits_sydney_process

use eo_net::landmark_features::{self as features, CityFeature};
use eo_net::proto;
use eo_structures::StructureOptions;

#[test]
fn sydneys_byte_carries_the_parts_that_are_on_and_its_decks_are_the_pylon_walls() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(eo_data::city::ENV, eo_data::city::SYDNEY);
        std::env::remove_var(features::CITY_LANDMARKS_ENV);
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    assert_eq!(paths.city.as_str(), eo_data::city::SYDNEY);
    let elevation = eo_data::ElevationGrid::load(&paths).unwrap();
    let count = |d: &eo_player::Decks| (d.parts.len(), d.cuts.len(), d.lifts.len());

    // the opt-in off: code 0, the byte every Sydney world had, and no deck.
    assert_eq!(proto::city_landmark_bits(), 0);
    assert_eq!(proto::world_structures_code(None), 0);
    assert_eq!(count(&eo_net::game::landmark_decks(&elevation)), (0, 0, 0));

    // SAFETY: as above.
    unsafe { std::env::set_var(features::CITY_LANDMARKS_ENV, "1") };
    assert_eq!(proto::city_landmark_bits(), 28);
    assert_eq!(proto::world_structures_code(None), 28);
    // the grade-separated roads' own bits ride beside them as they did.
    assert_eq!(proto::world_structures_code(Some(StructureOptions { tunnels: true })), 28 | 3);
    assert_eq!(proto::structures_code(Some(StructureOptions { tunnels: true })), 3, "structures_code itself is not this process's world");
    // behind the opt-in: the bridge's eight pylon walls, none of them walkable, its deck as drawn
    // (a floor and its solids), and nothing else.
    let decks = eo_net::game::landmark_decks(&elevation);
    // the quay edge's parts (one wall, one per drawn pier) are counted apart.
    let quay = decks.parts.iter().filter(|p| p.name.starts_with("quay:")).count();
    assert!(quay > 0, "no quay part behind the opt-in");
    assert_eq!(count(&decks), (9 + quay, 0, 0));
    let (deck, walls): (Vec<_>, Vec<_>) = decks.parts.iter().filter(|p| !p.name.starts_with("quay:")).partition(|p| p.name.starts_with("bridge:deck:"));
    assert_eq!((deck.len(), walls.len()), (1, 8));
    assert!(walls.iter().all(|p| p.walk.is_empty() && !p.barrier.is_empty() && p.name.starts_with("bridge:")));
    assert!(deck.iter().all(|p| !p.walk.is_empty() && !p.barrier.is_empty()));
    assert_eq!(count(&eo_net::game::city_landmark_decks(&elevation)), (9 + quay, 0, 0));
    // without the bridge: the quay's parts alone; without both, none, as without the opt-in.
    features::set_city_feature(CityFeature::HarbourBridge, false);
    assert_eq!(count(&eo_net::game::landmark_decks(&elevation)), (quay, 0, 0));
    features::set_city_feature(CityFeature::QuayEdge, false);
    assert_eq!(count(&eo_net::game::landmark_decks(&elevation)), (0, 0, 0));
    features::set_city_feature(CityFeature::QuayEdge, true);
    features::set_city_feature(CityFeature::HarbourBridge, true);

    // each part's switch clears its bit; the Opera House has none.
    features::set_city_feature(CityFeature::OperaHouse, false);
    assert_eq!(proto::city_landmark_bits(), 28);
    features::set_city_feature(CityFeature::Viaducts, false);
    assert_eq!(proto::city_landmark_bits(), 4 | 16);
    assert_eq!(proto::city_landmark_switches(proto::world_structures_code(None)).as_deref(), Some("--city-landmarks --no-viaducts"));
    features::set_city_feature(CityFeature::HarbourBridge, false);
    features::set_city_feature(CityFeature::QuayEdge, false);
    assert_eq!(proto::world_structures_code(None), 0);
    for f in CityFeature::ALL {
        features::set_city_feature(f, true);
    }
    // the landmarks' own switches turn every bit off.
    features::set_city_landmarks_allowed(false);
    assert_eq!(proto::world_structures_code(None), 0);
    assert_eq!(count(&eo_net::game::landmark_decks(&elevation)), (0, 0, 0));
}
