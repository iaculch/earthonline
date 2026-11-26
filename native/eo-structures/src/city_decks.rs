//! The landmark deck of a city whose landmark set is built from its own
//! data file (`eo_landmarks::city_set`; Sydney's harbour bridge), as the
//! solve sees it: the ways it carries, the stretch its deck is drawn over
//! and its deck top there. San Francisco's two are `landmark.rs`; a city
//! with the landmark pack never comes here.
//!
//! Everything is the landmarks file's: the carried carriageways
//! (`bridge.carried` of kind [`CARRIAGEWAY`]), the deck's centreline (the
//! chainage is the station along it, `arch_bridge::Line`) and its table of
//! tops (`arch_bridge::deck_top`, the same function the bridge's own mesh
//! is drawn from, on the same ground: `CityLandmarks::bridge_on`). The ways
//! become landmark chains: collision along each carriageway at the deck's
//! own height, no mesh (the landmark draws the deck), and a structure that
//! meets them takes the deck's height at the meeting.
//!
//! No traffic while the file says the deck is steeper than the table's
//! grade limit (`bridge.deck.overTheGradeLimit`): [`CityDecks::unlevelled`]
//! lists the ways, and `StructureWorld::way_levels` then leaves them out,
//! so the simulation gives them no lane.
//!
//! No figure is typed here (`tests/city_decks_source.rs` reads this file's
//! tokens: no float literal and no integer).

use std::collections::BTreeSet;
use std::rc::Rc;

use anyhow::Result;
use eo_data::ElevationGrid;
use eo_landmarks::arch_bridge::{Line, deck_top};
use eo_landmarks::features::{CityFeature, city_feature};

use crate::LandmarkDeck;
use crate::landmark::LandmarkSpec;

/// The kind of a carried way that is a road for vehicles, as the landmarks file writes it.
pub(crate) const CARRIAGEWAY: &str = "carriageway";

/// What a city's own landmark set hands the solve.
#[derive(Default)]
pub(crate) struct CityDecks {
    pub specs: Vec<LandmarkSpec>,
    /// Ways of those decks that are to get no level (no traffic).
    pub unlevelled: Vec<String>,
}

/// The way ids of the carriageways the city's landmark bridge carries, by
/// its landmarks file; empty for a city without such a file or a bridge in
/// it. It reads the file whatever the switches say: which segments are the
/// bridge's does not depend on whether the bridge is on.
pub(crate) fn carried_ways(paths: &eo_data::DataPaths) -> Result<BTreeSet<String>> {
    if paths.city.landmarks_file().is_none() {
        return Ok(BTreeSet::new());
    }
    let file = eo_landmarks::city_set::load(paths)?;
    Ok(file.bridge.iter().flat_map(|b| b.carried.iter().filter(|c| c.kind == CARRIAGEWAY).map(|c| c.id.clone())).collect())
}

/// The deck of the city's landmark bridge on the ground `grid`, when the
/// bridge is on (`CityFeature::HarbourBridge` behind the opt-in) and its
/// deck is built (`eo_landmarks::city_set::bridge_deck_built`: the
/// landmarks file does not hold it); nothing otherwise, and nothing for a
/// city with the landmark pack.
pub(crate) fn specs(grid: &ElevationGrid) -> Result<CityDecks> {
    if !city_feature(CityFeature::HarbourBridge) || !eo_landmarks::city_set::bridge_deck_built() {
        return Ok(CityDecks::default());
    }
    let paths = eo_data::DataPaths::discover()?;
    let file = eo_landmarks::city_set::load(&paths)?;
    let Some(bridge) = file.bridge_on(&|x: f64, z: f64| grid.sample(x, z))? else { return Ok(CityDecks::default()) };
    let ways: Vec<String> = bridge.carried.iter().filter(|c| c.kind == CARRIAGEWAY).map(|c| c.id.clone()).collect();
    let line = Rc::new(Line::new(&bridge.deck.centreline));
    let unlevelled = if bridge.deck.over_the_grade_limit { ways.clone() } else { vec![] };
    let (l, c1) = (line.clone(), line.length());
    let spec = LandmarkSpec {
        deck: LandmarkDeck::CityBridge,
        ways,
        corridor: vec![],
        corridor_half: f64::default(),
        c0: f64::default(),
        c1,
        chainage: Box::new(move |x, z| l.station_of([x, z])),
        top: Box::new(move |c| deck_top(&bridge, c)),
    };
    Ok(CityDecks { specs: vec![spec], unlevelled })
}
