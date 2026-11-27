//! What a body stands on where a flush run (a drawn pedestrian street,
//! eo-street `Entry::flush`) meets a kerbed street, on a small synthetic
//! city over flat ground: the flush strip and its ramp are the pedestrian
//! street surface (decided by the flush bit, not the class), the kerbed
//! street's footway a footway and its carriageway a carriageway; and with
//! the class not declared flush its segment is not drawn, so the same place
//! is no pedestrian street.
//!
//!   cargo test --release -p eo-player --test pedestrian_surface -- --nocapture

use std::sync::Arc;

use eo_data::{ElevationGrid, ElevationMeta};
use eo_player::walk_route::{SurfaceKind, SurfaceKinds};
use eo_street::city::Segment;
use eo_street::{BuildingIndex, Layer, StreetCity, StreetOptions, StreetWorld, Terrain};

fn grid() -> ElevationGrid {
    let (cell, origin, cells) = (8.0, -400.0, 100usize);
    let nodata = -32768;
    ElevationGrid {
        meta: ElevationMeta { version: "synthetic".into(), origin_x: origin, origin_z: origin, cell_size: cell, width: cells, height: cells, nodata, vertical_datum: None, msl_above_datum_m: None },
        lidar: vec![0.0; cells * cells],
        topobathy: vec![nodata as i16; cells * cells],
        datum_to_game_y: eo_data::NAVD88_TO_GAME_Y,
        height_scale: 1.0,
    }
}

fn seg(id: &str, highway: &str, width: f64, walk: f64, points: &[[f64; 2]]) -> Segment {
    Segment {
        key: Some(format!("syn-street-{id}:0")),
        id: format!("syn-seg-{id}"),
        street_name: format!("Way {id}"),
        street_id: Some(format!("syn-street-{id}")),
        highway: highway.into(),
        width,
        lanes: Some(2.0),
        oneway: "both".into(),
        sidewalk_w: Some(walk),
        sidewalk_left: Some(walk),
        sidewalk_right: Some(walk),
        points: points.to_vec(),
        separated: false,
        lane_layout: None,
        parking: [0.0; 2],
        cycle: [0.0; 2],
        cycle_kerbside: [false; 2],
        cycle_buffer: [0.0; 2],
        shoulder: [0.0; 2],
        median: 0.0,
        street_type: None,
        maxspeed_kmh: None,
        maxspeed: String::new(),
        right_of_way: None,
        pedestrian_eligible: true,
    }
}

/// A tertiary T at (0, 0) and a pedestrian street north of it (z falls north here as elsewhere: -z).
fn world(flush: bool) -> StreetWorld {
    let mut o = StreetOptions::load().unwrap();
    if flush {
        o.flush_highways.insert("pedestrian".into());
        o.unmarked_highways.insert("pedestrian".into());
    }
    let segments = vec![
        seg("v1", "tertiary", 12.0, 3.0, &[[-150.0, 0.0], [0.0, 0.0]]),
        seg("v2", "tertiary", 12.0, 3.0, &[[0.0, 0.0], [150.0, 0.0]]),
        seg("c1", "tertiary", 12.0, 3.0, &[[0.0, 0.0], [0.0, 150.0]]),
        seg("f1", "pedestrian", 10.0, 0.0, &[[0.0, 0.0], [0.0, -150.0]]),
    ];
    let city = StreetCity { segments, intersections: vec![], crossings: vec![], crossing_nodes: vec![], continental: vec![] };
    let lift = o.open_ground_lift;
    StreetWorld::build(o, city, Terrain { grid: Arc::new(grid()), carpet_lift: lift }, BuildingIndex::new(vec![]))
}

fn kind(w: &StreetWorld, k: &SurfaceKinds, x: f64, z: f64) -> (Option<Layer>, SurfaceKind) {
    let y = w.paved_at(x, z).unwrap_or(f64::NAN);
    (w.paved_layer_at(x, z), k.at(w, x, y, z, 0.03))
}

#[test]
fn a_flush_strip_is_the_pedestrian_street_surface() {
    let w = world(true);
    assert!(w.plan.entries.iter().any(|e| e.flush), "the pedestrian segment is drawn flush");
    let k = SurfaceKinds::new(&w);
    let strip = kind(&w, &k, 0.0, -75.0);
    let edge = kind(&w, &k, 4.5, -75.0);
    let footway = kind(&w, &k, 75.0, 7.5);
    let road = kind(&w, &k, 75.0, 2.0);
    println!("flush strip {strip:?}, its edge {edge:?}, the tertiary's footway {footway:?}, its carriageway {road:?}");
    assert_eq!(strip, (Some(Layer::Sidewalk), SurfaceKind::PedestrianStreet));
    assert_eq!(edge.1, SurfaceKind::PedestrianStreet);
    assert_eq!(footway.1, SurfaceKind::Footway);
    assert_eq!(road, (Some(Layer::Carriageway), SurfaceKind::Carriageway));
    // the ramp down to the junction is the pedestrian street's too.
    let ramps: Vec<f64> = (0..400).map(|i| -(i as f64) * 0.1).filter(|z| w.paved_layer_at(0.0, *z) == Some(Layer::Ramp)).collect();
    assert!(!ramps.is_empty(), "a ramp joins the flush strip to the junction");
    for z in &ramps {
        assert_eq!(kind(&w, &k, 0.0, *z).1, SurfaceKind::PedestrianStreet, "the ramp at z {z}");
    }
}

#[test]
fn without_the_declaration_the_place_is_no_pedestrian_street() {
    let w = world(false);
    assert!(w.plan.entries.iter().all(|e| !e.flush && e.highway != "pedestrian"), "an undeclared pedestrian segment is not drawn");
    let k = SurfaceKinds::new(&w);
    assert_ne!(kind(&w, &k, 0.0, -75.0).1, SurfaceKind::PedestrianStreet);
    assert_eq!(kind(&w, &k, 75.0, 7.5).1, SurfaceKind::Footway);
}
