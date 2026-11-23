//! A city without the street survey tables (`eo_data::city::Pack::StreetSurvey`):
//! San Francisco's streets are planned here with that one pack pinned off (its
//! own test binary: the packs are process-wide), as another city's would be.
//! Every export loads with its survey tables empty and its constants whole,
//! and the placement runs over a citywide sample of tiles without them: no
//! surveyed tree, sign post or meter from San Francisco's lists, no trolley
//! wire or streetcar track, and no panic.

use std::sync::Arc;

use eo_data::city::Pack;
use eo_props::{Model, PropsWorld, overhead};

#[test]
fn the_exports_load_empty_and_the_placement_runs_without_the_survey() {
    let packs: Vec<Pack> = Pack::ALL.iter().copied().filter(|p| *p != Pack::StreetSurvey).collect();
    eo_data::city::pin_packs(Box::leak(packs.into_boxed_slice()));
    assert!(!eo_props::street_survey());

    // with the survey (what San Francisco loads) the tables are there...
    let full = eo_props::JsProps::load_with(true).unwrap();
    assert!(!full.trees.data.is_empty() && !full.signs.posts.is_empty() && !full.signs.plates.is_empty());
    // ...and this process's `load` is the one without.
    let js = eo_props::JsProps::load().unwrap();
    assert!(js.trees.data.is_empty() && js.signs.posts.is_empty() && js.signs.plates.is_empty());
    assert_eq!(js.trees.forms, full.trees.forms, "the rules' vocabulary stands");
    assert_eq!(js.signs.faces, full.signs.faces);
    assert_eq!(js.vehicle_specs.len(), full.vehicle_specs.len());
    assert_eq!(js.street_props.len(), full.street_props.len());
    assert_eq!(js.consts, full.consts);

    let f = eo_props::furniture::data::FurnitureJs::load().unwrap();
    let f_full = eo_props::furniture::data::FurnitureJs::load_with(true).unwrap();
    assert!(!f_full.meters.data.is_empty() && !f_full.bike_racks.data.is_empty() && !f_full.street_lights.ways.is_empty() && !f_full.overlays.is_empty() && !f_full.buildings.ids.is_empty());
    assert!(f.meters.data.is_empty() && f.bike_racks.data.is_empty() && f.street_lights.ways.is_empty() && f.distribution_ways.is_empty());
    assert!(f.tree_overrides.is_empty() && f.overlays.is_empty() && f.buildings.ids.is_empty() && f.buildings.attrs.is_empty());
    assert!(f.street_points.bbox.is_none() && f.street_points.features.values().all(|p| p.xz.is_empty()));
    assert_eq!(f.kinds.len(), f_full.kinds.len());

    let p = eo_props::parking_rules::ParkingJs::load().unwrap();
    let p_full = eo_props::parking_rules::ParkingJs::load_with(true).unwrap();
    assert!(!p_full.hydrants.is_empty() && !p_full.bus_stops.is_empty() && !p_full.lot_frontages.is_empty() && !p_full.closed_ways.is_empty() && !p_full.turn_lanes.is_empty() && !p_full.overlays.is_empty());
    assert!(p.hydrants.is_empty() && p.bus_stops.is_empty() && p.lot_frontages.is_empty() && p.closed_ways.is_empty() && p.turn_lanes.is_empty() && p.overlays.is_empty());
    assert_eq!(p.consts, p_full.consts);

    let o = overhead::OverheadJs::load().unwrap();
    let o_full = overhead::OverheadJs::load_with(true).unwrap();
    for k in ["trolleyWireYes", "distributionWays", "lanternWays", "observed"] {
        assert!(!o_full.tables[k].as_array().unwrap().is_empty(), "{k}");
        assert!(o.tables[k].as_array().unwrap().is_empty(), "{k}");
    }
    for k in ["xs", "zs", "txs", "tzs", "trackOf", "ranges"] {
        assert!(!o_full.tables["streetcar"][k].as_array().unwrap().is_empty(), "{k}");
        assert!(o.tables["streetcar"][k].as_array().unwrap().is_empty(), "{k}");
    }
    assert_eq!(o.consts, o_full.consts);

    // the placement over San Francisco's streets, with none of its surveys.
    let paths = eo_data::DataPaths::discover().unwrap();
    let city = eo_data::City::load(&paths).unwrap();
    let street = eo_props::load_street_world(&paths).unwrap();
    let std = eo_props::Standards::load(&eo_data::CaStandards::load(&paths).unwrap()).unwrap();
    let w = PropsWorld::new(street, Arc::new(js), std);
    w.install_furniture(&city.buildings).unwrap();
    overhead::install(&w, overhead::DropBuilding::from_city(&city.buildings)).unwrap();
    let mut keys: Vec<(i32, i32)> = w.street.tiles.keys().copied().collect();
    keys.sort();
    let keys: Vec<(i32, i32)> = keys.into_iter().step_by(40).collect();
    assert!(keys.len() > 100, "{} tiles", keys.len());
    let mut census = std::collections::BTreeMap::new();
    let (mut parked, mut lights, mut poles, mut wires) = (0usize, 0usize, 0usize, 0usize);
    for &k in &keys {
        let t = w.plan_tile(k);
        for p in &t.props {
            *census.entry(format!("{:?}", p.model)).or_insert(0usize) += 1;
        }
        parked += t.parked.len();
        lights += t.lights.len();
        let oh = overhead::plan_tile(&w, k);
        poles += oh.poles.len();
        wires += oh.wires.len();
    }
    println!("{} tiles without the survey: {census:?}; parked {parked}, lights {lights}, overhead poles {poles}, wires {wires}", keys.len());
    let n = |m: Model| census.get(&format!("{m:?}")).copied().unwrap_or(0);
    // the surveyed meters and pay stations are San Francisco's list: none.
    assert_eq!(n(Model::ParkingMeter), 0, "a meter from the survey");
    assert_eq!(n(Model::PayStation), 0, "a pay station from the survey");
    // the rules that need no survey still place: signals at the junctions, cars at the kerb.
    assert!(parked > 0, "parked cars");
}
