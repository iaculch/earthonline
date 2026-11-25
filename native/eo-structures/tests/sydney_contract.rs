//! Sydney's tracked drawn-street contract through the engine's own loader,
//! by its path (`contract::load_file`), with this process running Sydney so
//! the ground plan is Sydney's (scale 1): it loads, every segment holds the
//! cross-section identities the street surface reads, the street plan
//! builds, and nothing in it meets a table compiled for San Francisco.
//!
//! Its own test binary: the city is one per process, and `EO_CITY` is set
//! once before anything reads it. Sydney's definition does not name the file
//! yet (`city::street_contract` is None for Sydney), so this is the file by
//! path, as a tool loads it. It loads and plans; it draws nothing and says
//! nothing about how a street looks. The counts printed are the loader
//! check's (`examples/street_contract_check.rs`).
//!
//!   cargo test --release -p eo-structures --test sydney_contract -- --nocapture

use eo_structures::contract;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Once;

fn file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-structures is two levels down").join("public/data/sydney/sydney-street-city.json.gz")
}

fn as_sydney() {
    static ONCE: Once = Once::new();
    // before any test reads the city: one process, one city.
    ONCE.call_once(|| unsafe { std::env::set_var("EO_CITY", eo_data::city::SYDNEY) });
}

#[test]
fn the_tracked_file_loads_holds_its_identities_and_plans() {
    as_sydney();
    assert_eq!(eo_data::groundscale::scale(), 1.0, "Sydney's ground plan is the surveyed one");
    let loaded = contract::load_file(&file(), &[]).unwrap();
    assert_eq!(loaded.option_tag, "", "no option is edited for the file read by path");
    let (o, city) = (&loaded.options, &loaded.city);
    assert!(!city.segments.is_empty());
    let mut keys = HashSet::new();
    for s in &city.segments {
        let key = s.key.as_deref().expect("every segment has a key");
        assert!(keys.insert(key), "{key} twice");
        assert!(!s.separated, "{key}: grade-separated");
        assert!(s.pedestrian_eligible, "{key}");
        assert!(!o.exclude_highways.contains(&s.highway), "{key}: class {} is one the street options do not pave", s.highway);
        assert_eq!(s.points.len(), 2, "{key}");
        let lanes = s.lane_layout.as_ref().expect("a lane layout");
        assert_eq!(Some(lanes.len() as f64), s.lanes, "{key}: lanes");
        assert!(!lanes.is_empty() && lanes.iter().all(|l| l.motor && l.role == "through" && l.width > 0.0), "{key}: every lane is a moving lane");
        // kerb to kerb is the lanes and the bands (to the centimetre the file is written in).
        let bands: f64 = s.parking.iter().chain(&s.cycle).chain(&s.shoulder).sum();
        let lane_w: f64 = lanes.iter().map(|l| l.width).sum();
        assert!((lane_w + bands - s.width).abs() < 0.005, "{key}: width {} is not lanes {lane_w} + bands {bands}", s.width);
        // lanes abut, in order, forward lanes first.
        for w in lanes.windows(2) {
            assert!((w[1].lateral - w[0].lateral - (w[0].width + w[1].width) / 2.0).abs() < 0.002, "{key}: lanes do not abut");
            assert!(w[0].dir >= w[1].dir, "{key}: lane directions out of order");
        }
        let one_way = s.is_oneway();
        assert_eq!(one_way, lanes.iter().all(|l| l.dir > 0) || lanes.iter().all(|l| l.dir < 0), "{key}: one-way and its lanes disagree");
        let (l, r) = (s.sidewalk_left.unwrap(), s.sidewalk_right.unwrap());
        assert!(l >= 0.0 && r >= 0.0 && (s.sidewalk_w.unwrap() - l.max(r)).abs() < 1e-9, "{key}: footways");
        assert!((l == 0.0 || l >= o.min_sidewalk_width) && (r == 0.0 || r >= o.min_sidewalk_width), "{key}: a footway narrower than the street draws");
    }
    // San Francisco's list of two-way ways with three or more lanes is compiled into the options of every city:
    // an OpenStreetMap way id is one way in the world, so none of Sydney's may be on it.
    let multi: HashSet<u64> = o.multi_lane_two_way.iter().copied().collect();
    let mine: HashSet<u64> = city.segments.iter().map(|s| eo_data::street_contract::way_of_street_id(s.street_id.as_deref().unwrap()).unwrap().parse().unwrap()).collect();
    assert_eq!(multi.intersection(&mine).count(), 0, "a Sydney way is on San Francisco's multi-lane list");

    let plan = eo_street::plan::build_plan(city, o);
    let signalised = plan.nodes.iter().filter(|n| n.signalised()).count();
    println!(
        "sydney-street-city.json.gz\n  file: segments {} junction records {} crossings {} crossing nodes {}\n  plan: entries {} nodes {} signalised nodes {}",
        city.segments.len(),
        city.intersections.len(),
        city.crossings.len(),
        city.crossing_nodes.len(),
        plan.entries.len(),
        plan.nodes.len(),
        signalised
    );
    assert!(!plan.entries.is_empty() && !plan.nodes.is_empty());
    // a junction record marks the plan node at its vertex signalised, and nothing else does: no more
    // signalised nodes than records. A record whose vertex the plan joins into a neighbouring node (two
    // records within the node snap of one node) or makes no node of (its runs merged or too short to draw)
    // marks none; each is printed.
    let lost: Vec<String> = city
        .intersections
        .iter()
        .filter(|i| !plan.nodes.iter().any(|n| n.signalised() && (n.position[0] - i.x).hypot(n.position[1] - i.z) <= o.node_snap))
        .map(|i| {
            let near = plan.nodes.iter().map(|n| (n.position[0] - i.x).hypot(n.position[1] - i.z)).fold(f64::INFINITY, f64::min);
            format!("{} ({}, {}) nearest plan node {near:.2} m", i.id, i.x, i.z)
        })
        .collect();
    println!("  junction records with no signalised node at their vertex: {}", lost.len());
    for l in &lost {
        println!("    {l}");
    }
    assert!(signalised <= city.intersections.len(), "more signalised nodes than junction records");
    assert!(signalised + lost.len() >= city.intersections.len(), "a junction record is neither a signalised node nor listed as lost");
    // every way of the file is paved by the plan, but for runs too short to draw.
    let planned: HashSet<&str> = plan.entries.iter().flat_map(|e| e.pieces.iter().map(|&i| city.segments[i].street_id.as_deref().unwrap())).collect();
    let all: HashSet<&str> = city.segments.iter().map(|s| s.street_id.as_deref().unwrap()).collect();
    println!("  ways with a paved run {} of {}", planned.len(), all.len());
    assert!(planned.len() * 100 >= all.len() * 99, "more than one way in a hundred has no paved run: {} of {}", planned.len(), all.len());
}
