//! A contract that declares a flush class (`flushHighways`, pedestrian
//! streets) through the loader (`contract::load_parsed`, as `load_file`
//! takes a file): off by default and under the kill switch, every segment of
//! the class is stripped and the options and their tag are untouched, so the
//! street built from it is, bit for bit, the street built from the contract
//! without those segments; on, the segments are kept, the options gain
//! `FlushHighway` and `UnmarkHighway` for the class, the tag names both, and
//! eo-street draws them flush. A contract without the key loads the same in
//! every state.
//!
//! One test in its own binary: the switch is process-wide state.
//!
//!   cargo test --release -p eo-structures --test flush_declared -- --nocapture

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use eo_data::{ElevationGrid, ElevationMeta};
use eo_street::{BuildingIndex, StreetCity, StreetWorld, Terrain};
use eo_structures::contract::{self, Loaded, OptionEdit};

fn set_env(name: &str, v: Option<&str>) {
    // SAFETY: the only test of this binary; no other thread reads the environment.
    unsafe {
        match v {
            Some(v) => std::env::set_var(name, v),
            None => std::env::remove_var(name),
        }
    }
}

/// A kerbed T at (0, 0) with a flush fourth leg, and a kerbed street through
/// (300, 0) with a flush leg ending there; `flush` adds the declaration,
/// `with_flush_segments` the pedestrian segments (last).
fn json(flush: Option<&str>, with_flush_segments: bool) -> String {
    let seg = |id: &str, hw: &str, w: f64, walk: f64, p: [f64; 4]| {
        format!(r#"{{"k":"syn-{id}:0","id":"syn-seg-{id}","n":"Way {id}","sid":"syn-{id}","hw":"{hw}","w":{w},"ln":2,"ow":"both","sw":{walk},"sl":{walk},"sr":{walk},"p":[{},{},{},{}]}}"#, p[0], p[1], p[2], p[3])
    };
    let mut segs = vec![
        seg("v1", "tertiary", 12.0, 3.0, [-150.0, 0.0, 0.0, 0.0]),
        seg("v2", "tertiary", 12.0, 3.0, [0.0, 0.0, 150.0, 0.0]),
        seg("c1", "tertiary", 12.0, 3.0, [0.0, 0.0, 0.0, -150.0]),
        seg("w1", "residential", 10.0, 2.5, [200.0, 0.0, 300.0, 0.0]),
        seg("w2", "residential", 10.0, 2.5, [300.0, 0.0, 400.0, 0.0]),
    ];
    if with_flush_segments {
        segs.push(seg("f1", "pedestrian", 10.0, 0.0, [0.0, 0.0, 0.0, 150.0]));
        segs.push(seg("f2", "pedestrian", 8.0, 0.0, [300.0, 0.0, 300.0, 120.0]));
    }
    let key = flush.map(|c| format!(r#","flushHighways":["{c}"]"#)).unwrap_or_default();
    format!(r#"{{"segments":[{}],"intersections":[]{key}}}"#, segs.join(","))
}

fn load(text: &str) -> Loaded {
    let (city, flush) = StreetCity::parse_with_flush(text.as_bytes()).unwrap();
    contract::load_parsed(city, flush, &contract::option_edits(eo_data::city::StreetContract::CityFile(eo_data::city::STREET_CONTRACT_KIND))).unwrap()
}

fn grid() -> ElevationGrid {
    let (cell, origin, cells) = (8.0, -800.0, 200usize);
    let nodata = -32768;
    ElevationGrid {
        meta: ElevationMeta { version: "synthetic".into(), origin_x: origin, origin_z: origin, cell_size: cell, width: cells, height: cells, nodata, vertical_datum: None, msl_above_datum_m: None },
        lidar: vec![0.0; cells * cells],
        topobathy: vec![nodata as i16; cells * cells],
        datum_to_game_y: eo_data::NAVD88_TO_GAME_Y,
        height_scale: 1.0,
    }
}

/// The street built from a load: (flush runs, a digest of the plan and of
/// every near, far and coarse tile mesh).
fn street(l: Loaded) -> (usize, u64) {
    let lift = l.options.open_ground_lift;
    let w = StreetWorld::build(l.options, l.city, Terrain { grid: Arc::new(grid()), carpet_lift: lift }, BuildingIndex::new(vec![]));
    let mut h = DefaultHasher::new();
    for e in &w.plan.entries {
        (&e.id, &e.pieces, e.trim_start.to_bits(), e.trim_end.to_bits(), e.approach_start, e.approach_end).hash(&mut h);
    }
    for n in &w.plan.nodes {
        (n.position[0].to_bits(), n.position[1].to_bits(), n.approaches.len(), n.earns_paint).hash(&mut h);
    }
    for k in w.tile_keys() {
        for m in [w.tile_mesh(k), w.far_tile_mesh(k), w.coarse_tile_mesh(k)] {
            for p in &m.positions {
                p.map(f32::to_bits).hash(&mut h);
            }
            m.indices.hash(&mut h);
            m.colors.hash(&mut h);
            m.layers.iter().map(|l| *l as u8).collect::<Vec<u8>>().hash(&mut h);
            m.kerb.iter().map(|v| v.to_bits()).collect::<Vec<u32>>().hash(&mut h);
        }
    }
    (w.plan.entries.iter().filter(|e| e.flush).count(), h.finish())
}

fn ids(l: &Loaded) -> Vec<String> {
    l.city.segments.iter().map(|s| s.id.clone()).collect()
}

#[test]
fn a_declared_flush_class_is_stripped_while_off_and_drawn_flush_while_on() {
    set_env(contract::PEDESTRIAN_STREETS_ENV, None);
    set_env(contract::NO_PEDESTRIAN_STREETS_ENV, None);
    let declared = json(Some("Pedestrian"), true);
    let (_, flush) = StreetCity::parse_with_flush(declared.as_bytes()).unwrap();
    assert_eq!(flush, vec!["pedestrian".to_string()], "the declaration, lower-cased as the classes are");
    let (_, none) = StreetCity::parse_with_flush(json(None, true).as_bytes()).unwrap();
    assert!(none.is_empty(), "no key, no flush class");

    // the reference: the contract without its pedestrian segments.
    contract::set_pedestrian_switches(false, false);
    let without = load(&json(None, false));
    let (_, reference) = street(load(&json(None, false)));

    // off (the default) and killed: stripped, options and tag untouched, the street the reference's.
    for (on, off) in [(false, false), (true, true), (false, true)] {
        contract::set_pedestrian_switches(on, off);
        let l = load(&declared);
        println!("on {on} off {off}: {} segments, {} stripped, tag {:?}", l.city.segments.len(), l.flush_stripped, l.option_tag);
        assert_eq!(l.flush_highways, vec!["pedestrian".to_string()]);
        assert_eq!(l.flush_stripped, 2);
        assert_eq!(l.option_tag, "");
        assert!(l.options.flush_highways.is_empty());
        assert_eq!(ids(&l), ids(&without));
        assert_eq!(street(l), (0, reference), "stripped: the street without the pedestrian segments, bit for bit");
    }

    // on: kept, the options edited, the tag naming both edits, drawn flush.
    contract::set_pedestrian_switches(true, false);
    let l = load(&declared);
    println!("on: {} segments, {} stripped, tag {:?}", l.city.segments.len(), l.flush_stripped, l.option_tag);
    assert_eq!(l.flush_stripped, 0);
    assert_eq!(l.city.segments.len(), ids(&without).len() + 2);
    assert!(l.options.flush_highways.contains("pedestrian") && l.options.unmarked_highways.contains("pedestrian"));
    assert_eq!(l.option_tag, "street-options-v1:unmarked_highways=+pedestrian;flush_highways=+pedestrian");
    let (flush_runs, digest) = street(l);
    assert_eq!(flush_runs, 2);
    assert_ne!(digest, reference);
    // the same option edits by hand give the same options' tag.
    let mut o = eo_street::StreetOptions::load().unwrap();
    contract::apply_edits(&mut o, &[OptionEdit::FlushHighway("pedestrian".into()), OptionEdit::UnmarkHighway("pedestrian".into())]);
    assert_eq!(contract::option_tag(&o).unwrap(), "street-options-v1:unmarked_highways=+pedestrian;flush_highways=+pedestrian");

    // a contract without the key: the same load in every state, nothing stripped, no tag.
    let plain = json(None, true);
    let mut seen = vec![];
    for (on, off) in [(false, false), (true, false), (true, true)] {
        contract::set_pedestrian_switches(on, off);
        let l = load(&plain);
        assert!(l.flush_highways.is_empty() && l.flush_stripped == 0 && l.option_tag.is_empty());
        seen.push((ids(&l), street(l)));
    }
    assert!(seen.windows(2).all(|w| w[0] == w[1]), "no declaration: every state the same street");
    // (and undeclared pedestrian segments are excluded, as they always were.)
    assert_eq!(seen[0].1, (0, reference));
    contract::set_pedestrian_switches(false, false);
}
