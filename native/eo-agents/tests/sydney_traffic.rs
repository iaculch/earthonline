//! Sydney's traffic and walkers against its drawn streets, inside the first
//! walk's corridor (`walkCorridor` of
//! `scripts/world-data/cities/sydney.json`). The bars, stated before
//! anything was measured: every sampled point of every lane the simulation
//! builds lies inside the drawn carriageway of its own way, on the side the
//! contract's lane layout gives its direction; every signalised junction of
//! the street plan has the simulation's controller within the distance the
//! simulation joins a signal to its node (`JUNCTION_NODE_MAX_M`); no walker
//! between crossings is on a drawn carriageway after the feed's rule
//! (`feed::Carriageways`).
//!
//! NONE OF THE FOUR IS MET. Each test prints what misses its bar and holds
//! the count to a REGRESSION PIN, the number of the first run (2026-11-25):
//! a pin is not an acceptance figure, it only stops the count growing
//! unseen. San Francisco misses the same bars by more on its own surveyed
//! contract (`examples/street_traffic_probe.rs`, whole city, same day: lane
//! points outside 5,865 of 261,034, on the other side 3,934 of 92,574,
//! signalised nodes without a controller 145 of 1,073, walker points on a
//! carriageway 7,443 of 82,467); those are context, not a bar.
//!
//! The tracked contract is read by its path, in a process that runs Sydney,
//! and the simulation's source leaves out the ways it does not draw as the
//! game does (`NativeSource::without_undrawn_ways`). Traffic keeps to the
//! right here as in San Francisco: left-hand traffic is a later stage, and
//! this test holds the lanes to the contract's layout, whichever hand it is.
//! It checks positions; it says nothing about how a street looks.
//!
//!   cargo test --release -p eo-agents --test sydney_traffic -- --nocapture

mod street_traffic;

use eo_data::city::{self, StreetContract};
use eo_street::StreetWorld;
use eo_structures::contract;
use std::sync::{Arc, OnceLock};

/// REGRESSION PINS (first run, 2026-11-25; the bar for each is 0).
/// Lane points outside their way's drawn carriageway: two-way ways with an
/// odd tagged lane count, where the simulation runs one more lane than the
/// contract draws and the outer lane's centre is on the kerb line.
const PIN_LANE_POINTS_OUTSIDE: usize = 23;
/// Lane points on the other side of the centreline from the layout's lanes
/// of their direction (three ways).
const PIN_LANE_POINTS_WRONG_SIDE: usize = 7;
/// Signalised plan nodes with no controller of the simulation within
/// `JUNCTION_NODE_MAX_M`.
const PIN_NODES_WITHOUT_JUNCTION: usize = 4;
/// Walker points between crossings on a drawn carriageway after the rule.
const PIN_WALKER_POINTS_ON_CARRIAGEWAY: usize = 70;

/// The corridor's measure, taken once.
fn corridor() -> &'static street_traffic::Report {
    static R: OnceLock<street_traffic::Report> = OnceLock::new();
    R.get_or_init(|| {
        // before anything reads the city: one process, one city.
        unsafe { std::env::set_var("EO_CITY", city::SYDNEY) };
        let paths = eo_data::DataPaths::discover().unwrap();
        let source = StreetContract::CityFile(city::STREET_CONTRACT_KIND);
        let file = source.file(&paths.city, &paths.repo_root);
        let contract::Loaded { options: o, city: sc, .. } = contract::load_file(&file, &contract::option_edits(source)).unwrap();
        let c = eo_data::City::load(&paths).unwrap();
        let grid = Arc::new(eo_data::ElevationGrid::load(&paths).unwrap());
        let rings = c.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
        let lift = o.open_ground_lift;
        let world = StreetWorld::build(o, sc, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings));

        let mut sim = eo_sim::native::load(&paths).unwrap();
        sim.without_unbuilt_structures(&paths.city);
        let drawn = eo_data::street_contract::drawn_way_ids_in(&file).unwrap();
        assert!(sim.without_undrawn_ways(Some(&drawn)).is_some_and(|n| n > 0), "the contract leaves ways undrawn");

        let cfg: serde_json::Value = serde_json::from_slice(&std::fs::read(paths.repo_root.join("scripts/world-data/cities/sydney.json")).unwrap()).unwrap();
        let b = &cfg["streets"]["walkCorridor"];
        let f = eo_data::Frame::city();
        let x = |k: &str| (b[k].as_f64().unwrap() - f.center_lon) * f.m_per_deg_lon;
        // z runs south.
        let z = |k: &str| -(b[k].as_f64().unwrap() - f.center_lat) * f.m_per_deg_lat;
        let (x0, x1, z0, z1) = (x("minLon"), x("maxLon"), z("maxLat"), z("minLat"));
        let r = street_traffic::measure(&world, &sim, |p| (x0..=x1).contains(&p[0]) && (z0..=z1).contains(&p[1]));
        street_traffic::say("sydney, walk corridor", &r);
        street_traffic::say("sydney, whole extent (recorded, not asserted)", &street_traffic::measure(&world, &sim, |_| true));
        r
    })
}

/// Every lane of the corridor is a lane of a drawn way (the undrawn ways
/// carry no traffic), and its points lie inside that way's carriageway.
#[test]
fn lanes_run_inside_their_ways_drawn_carriageway() {
    let r = corridor();
    assert!(r.lanes > 0 && r.lane_points > 0, "no lane was measured");
    assert!(r.lanes_undrawn.is_empty(), "lanes on ways with no drawn street: {:?}", r.lanes_undrawn);
    println!("bar NOT MET: {} of {} lane points lie outside their way's drawn carriageway (regression pin {PIN_LANE_POINTS_OUTSIDE})", r.lane_points_outside, r.lane_points);
    assert!(r.lane_points_outside <= PIN_LANE_POINTS_OUTSIDE, "lane points outside their way's drawn carriageway grew to {}: {:?}", r.lane_points_outside, r.outside_at);
}

#[test]
fn lanes_keep_to_the_side_the_lane_layout_gives() {
    let r = corridor();
    assert!(r.side_points > 0, "no lane point could be held to a side");
    println!("bar NOT MET: {} of {} lane points lie across the centreline from the layout's lanes of their direction (regression pin {PIN_LANE_POINTS_WRONG_SIDE})", r.wrong_side, r.side_points);
    assert!(r.wrong_side <= PIN_LANE_POINTS_WRONG_SIDE, "lane points on the wrong side grew to {}: {:?}", r.wrong_side, r.wrong_side_at);
}

#[test]
fn signalised_plan_nodes_have_the_simulations_controller() {
    let r = corridor();
    assert!(r.signalised_nodes > 0);
    println!(
        "bar NOT MET: {} of {} signalised plan nodes have no controller of the simulation within {} m (regression pin {PIN_NODES_WITHOUT_JUNCTION}): {:?}",
        r.nodes_without_junction.len(),
        r.signalised_nodes,
        eo_sim::native::JUNCTION_NODE_MAX_M,
        r.nodes_without_junction
    );
    assert!(r.nodes_without_junction.len() <= PIN_NODES_WITHOUT_JUNCTION, "signalised plan nodes with no controller grew: {:?}", r.nodes_without_junction);
}

#[test]
fn walkers_between_crossings_are_off_the_drawn_carriageway() {
    let r = corridor();
    assert!(r.walker_points > 0, "no walker point was measured");
    println!("bar NOT MET: {} of {} walker points are on a drawn carriageway after the feed's rule (regression pin {PIN_WALKER_POINTS_ON_CARRIAGEWAY}); under all of them {:?}", r.walker_on_carriageway, r.walker_points, r.walker_layers);
    assert!(r.walker_on_carriageway <= PIN_WALKER_POINTS_ON_CARRIAGEWAY, "walker points on a drawn carriageway grew to {}: {:?}", r.walker_on_carriageway, r.walker_on_at);
}
