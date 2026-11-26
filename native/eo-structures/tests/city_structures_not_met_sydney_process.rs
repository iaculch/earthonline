//! The bars every built deck of Sydney's own structures file meets (behind
//! `--city-landmarks`), as written, with no list of exceptions:
//!
//! * every built deck clears every drawn carriageway under it by the
//!   table's local clearance, soffit to surface, over the deck's whole
//!   roadway width (the solve's own census reads a crossing along the
//!   centrelines and counts none under it);
//! * no drawn carriageway lies in a built deck's body or over its top,
//!   other than flush with it at a join;
//! * no building of the city stands in a built deck. The station record
//!   the landmarks file names as a floor is a building like any other here.
//!
//! This test failed by design while the engine built every deck the solve
//! kept (37 lines). The engine now holds a deck that reads wrong
//! (`eo_structures::city_hold`), and the test passes without a change to
//! its bars. The readings are `city_structures_common`'s, written apart
//! from the engine's, the same the test beside this one prints.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-structures --test city_structures_not_met_sydney_process -- --nocapture

#[path = "city_structures_common/mod.rs"]
mod common;

use common::*;
use eo_structures::contract;

#[test]
fn every_built_deck_clears_the_streets_under_it_and_the_citys_buildings() {
    as_sydney_with_landmarks();
    let paths = eo_data::DataPaths::discover().unwrap();
    let ca = eo_data::CaStandards::load(&paths).unwrap();
    let city = eo_data::City::load(&paths).unwrap();
    let first = street_of(&paths, &city, contract::load().unwrap());
    let j = eo_structures::build_joined(&first, &city, &ca, eo_landmarks::LandmarksJs::get(), Default::default()).unwrap();
    let streets = j.streets.as_ref().unwrap_or(&first);
    let w = &j.structures;
    let ends = paved_ends(w, streets, &ca);
    let cl = clearances(w, streets, &ca);
    let hits = buildings_in_decks(w, &city, &paths, &ca);
    let [low, inside, under] = cl.totals();
    let built = w.chains().iter().filter(|c| c.is_built() && c.kind == eo_structures::ChainKind::Deck).count();
    println!("{built} built decks; {} samples on a drawn carriageway: {low} under the clearance, {inside} in a deck's body, {under} over a deck's top; {} chains; {} building/deck pairs", cl.samples, cl.low.len(), hits.len());
    let lines = found_lines(&ends, &cl, &hits);
    for l in &lines {
        println!("NOT MET: {l}");
    }
    assert!(lines.is_empty(), "{} bars NOT MET by Sydney's built decks (listed above; the figures are printed by city_structures_sydney_process)", lines.len());
}
