//! Stage 6's acceptance pins: what a Sydney process with the landmark
//! opt-in (`EO_CITY=sydney`, `EO_CITY_LANDMARKS=1`, every part on) holds
//! that a process without it does not. Tightening only: every number here
//! was read from a run of this build (2026-11-26) and is held so a change
//! to it is seen; none of them is a bar of the stage. A number marked
//! `regression pin` was fixed after a first run of this test, not taken
//! from a source.
//!
//! * the buildings drawn as kit or far boxes: the city's 10,774 records
//!   less the one the set claims (the Opera House's, while its podium has
//!   a top), 10,773, the bench report's `loaded.buildings` with the opt-in;
//! * the structures built (`structures.built: true` in the bench report):
//!   the game world holds the city's own road decks without `--structures`;
//! * the structure world's census and the ways levelled for traffic
//!   (`StructureWorld::way_levels`), the dead ends closed and the ways the
//!   bridge's deck leaves unlevelled: none, and no chain on it, since the
//!   landmarks file holds the deck (`bridge.held`, the final review's fix
//!   round; the pins were read again from a run of that build, 2026-11-26,
//!   and are those of a run with the bridge's carried ways left out);
//! * the handshake's structures byte: the three landmark bits (4, 8, 16).
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-app --test city_landmarks_acceptance_sydney_process -- --nocapture

use eo_data::city;
use eo_landmarks::features::{self, CityFeature};
use eo_net::game::GameWorld;

#[test]
fn a_sydney_process_with_every_landmark_part_on_holds_the_stage_6_counts() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(city::ENV, city::SYDNEY);
        std::env::set_var(features::CITY_LANDMARKS_ENV, "1");
        for v in ["EO_GROUND_SCALE", "EO_HEIGHT_SCALE", "EO_ROOF_COLOURS", "EO_REPO_ROOT"] {
            std::env::remove_var(v);
        }
    }
    assert_eq!(city::check_at_start().unwrap().as_str(), city::SYDNEY);
    assert!(features::city_landmarks(), "the opt-in from the environment");
    for f in [CityFeature::HarbourBridge, CityFeature::Viaducts, CityFeature::OperaHouse, CityFeature::QuayEdge] {
        assert!(features::city_feature(f), "{f:?} is on with the opt-in and no part switch");
    }
    let paths = eo_data::DataPaths::discover().unwrap();

    // the buildings drawn: the city's records less the one the set claims.
    let claimed = eo_landmarks::city_set::claimed_records();
    let world = GameWorld::load(&paths, true).expect("Sydney's game world on its streets with the opt-in");
    let records = world.city.buildings.len();
    let drawn = world.city.buildings.iter().filter(|b| !claimed.contains(b.id.trim_start_matches("sf-building-"))).count();
    println!("buildings: {records} records, {} claimed by the set, {drawn} drawn as kit or far boxes", claimed.len());
    assert_eq!(records, 10_774, "the city file's records, as without the opt-in");
    assert_eq!(claimed.len(), 1, "the Opera House's record alone");
    assert_eq!(drawn, 10_773, "the bench report's loaded.buildings with the opt-in");

    // the structures built, without --structures.
    assert!(world.streets && world.structures.is_none(), "its own streets, no --structures");
    let decks = world.decks.as_ref().expect("structures.built: the city's own road decks");
    assert!(!decks.is_empty());
    let c = decks.census();
    let levels = world.way_levels();
    println!("{}", decks.city_line().unwrap_or_default());
    println!(
        "census: {} segments, {} chains, {} built, {} on the landmark deck, {} held {:?}; {} ways levelled; {} dead ends; {} bridge-deck ways unlevelled; {} part-held ways",
        c.segments,
        c.chains,
        c.built,
        c.landmark,
        c.held,
        c.held_by_reason,
        levels.len(),
        decks.dead_ends().len(),
        decks.unlevelled_ways().len(),
        decks.part_held_ways().len()
    );
    assert_eq!(c.chains, 84, "the structures file's chains, the bridge's carried ways left out (its deck held)");
    assert_eq!(c.built, 26, "chains built by the solve, as the README and the opt-in's line say");
    // regression pins: read from the first run of this test on this build.
    assert_eq!(c.landmark, PIN_LANDMARK, "regression pin: chains on the landmark bridge's deck");
    assert_eq!(c.held, PIN_HELD, "regression pin: chains held");
    assert_eq!(levels.len(), PIN_LEVELLED, "regression pin: ways levelled for traffic");
    assert_eq!(decks.dead_ends().len(), PIN_DEAD_ENDS, "regression pin: dead ends closed by a barrier");
    assert_eq!(decks.unlevelled_ways().len(), PIN_BRIDGE_UNLEVELLED, "regression pin: the bridge's deck ways given no level");
    assert_eq!(decks.part_held_ways().len(), PIN_PART_HELD, "regression pin: ways a held chain carries part of");
    assert!(levels.values().all(|l| *l != 0), "a levelled way is off the ground's level");

    // the handshake: the three landmark bits and no --structures bit.
    assert_eq!(eo_net::proto::structures_code(world.structures), 0);
    assert_eq!(eo_net::proto::world_structures_code(world.structures), 4 | 8 | 16);
}

// regression pins, read again from a run of the build that holds the bridge's deck (2026-11-26,
// the final review's fix round): no chain on the bridge's deck, 58 held, 36 ways with a level,
// 20 dead ends closed (before the hold: 6, 59, 36, 19).
const PIN_LANDMARK: usize = 0;
const PIN_HELD: usize = 58;
const PIN_LEVELLED: usize = 36;
const PIN_DEAD_ENDS: usize = 20;
// regression pins of the same run: no way of the bridge's deck left unlevelled (none is a
// structure while the deck is held; before the hold, 28 over the table's grade limit), 1 way a
// held chain carries part of.
const PIN_BRIDGE_UNLEVELLED: usize = 0;
const PIN_PART_HELD: usize = 1;
