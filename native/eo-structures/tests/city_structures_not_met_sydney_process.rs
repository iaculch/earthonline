//! The bars Sydney's built decks do NOT meet (behind `--city-landmarks`),
//! as written. This test FAILS today and is meant to: it goes green,
//! without an edit, when the structures file or the solve is changed so
//! that every built deck meets them. It is listed under "Known failing
//! tests" in native/README.md.
//!
//! * every built deck clears every drawn carriageway under it by the
//!   table's local clearance, soffit to surface, over the deck's whole
//!   roadway width (the solve's own census reads a crossing along the
//!   centrelines and counts none under it);
//! * no drawn carriageway lies in a built deck's body or over its top,
//!   other than flush with it at a join;
//! * no building of the city stands in a built deck, other than the
//!   station record the landmarks file names as a floor.
//!
//! The readings are `city_structures_common`'s, the same the passing test
//! beside this one prints and holds to the list as found.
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
    let hits = buildings_in_decks(w, &city, &paths);
    let [low, inside, under] = cl.totals();
    let built = w.chains().iter().filter(|c| c.is_built() && c.kind == eo_structures::ChainKind::Deck).count();
    println!("{built} built decks; {} samples on a drawn carriageway: {low} under the clearance, {inside} in a deck's body, {under} over a deck's top; {} chains; {} buildings in a deck (the station floor apart)", cl.samples, cl.low.len(), hits.iter().filter(|h| !h.station).count());
    let lines = found_lines(&ends, &cl, &hits);
    for l in &lines {
        println!("NOT MET: {l}");
    }
    assert!(lines.is_empty(), "{} bars NOT MET by Sydney's built decks (listed above; the figures are printed by city_structures_sydney_process)", lines.len());
}
