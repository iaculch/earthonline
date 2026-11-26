//! Sydney's traffic on its own road decks (the viaducts of its structures
//! file, behind `--city-landmarks`), in a process whose city is Sydney with
//! the landmark opt-in from the environment (`EO_CITY=sydney`,
//! `EO_CITY_LANDMARKS=1`). The simulation's source is the one every host
//! builds: the level table of the built decks, no lane on a bridge or
//! tunnel way nobody built, no lane on a way the contract does not draw.
//!
//! At two places, the Bradfield Highway approach and the Cahill Expressway
//! at the Quay (the places of eo-app's `sydney_city` traffic test), over ten
//! minutes each, read every second:
//!
//! * no lane runs on a bridge or tunnel way without a level, none on a way
//!   the harbour bridge's own deck carries (its deck is over the grade
//!   limit and carries no traffic);
//! * every sampled point of every lane on a level other than 0 has a built
//!   deck of that level under it (a way that a held chain carries part of
//!   gets no level, `StructureWorld::part_held_ways`). Over the whole
//!   extent this is NOT MET at four lane-end points, held to a REGRESSION
//!   PIN; at the two places it is met;
//! * every car on such a lane that has a deck under it is set within 5 cm
//!   of that deck's profile, away from a paved end's blend;
//! * lanes on a level other than 0 that end at a signal are counted;
//! * no car on such a lane stands still longer than `STAND_MAX_S`.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-agents --test city_decks_traffic_sydney_process -- --nocapture

use eo_agents::feed::{Ground, car_ground};
use eo_sim::native;
use eo_sim::network::ControlKind;
use eo_sim::output::level_of_flags;
use eo_sim::region::{Focus, Region, RegionConfig};
use eo_sim::{Network, World};
use eo_street::{BuildingIndex, StreetWorld, Terrain};
use eo_structures::contract;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// A car on a deck lane may stand still this long (a queue at a junction's light); longer is a car stuck on a deck.
const STAND_MAX_S: f64 = 120.0;
/// Lane points are read this far apart.
const LANE_STEP_M: f64 = 2.0;
/// REGRESSION PIN (the bar is 0, and it is NOT MET): sampled points of
/// lanes on a level other than 0, over the whole extent, with no built deck
/// of their level under them. Every one is within `LANE_STEP_M` of its
/// lane's end (the test asks that of each): lanes of way 47108006 at a
/// deck's end, where the lane's line lies outside the deck. A car there is
/// set on the street's surface for those metres. It was 6 on the first run
/// (2026-11-26), with way 655335985's outer lanes; that way's deck is held
/// since the engine holds a deck that reads wrong
/// (`eo_structures::city_hold`), and 4 are left. A pin is not an acceptance
/// figure.
const PIN_LANE_END_POINTS_WITHOUT_A_DECK: usize = 4;

#[test]
fn sydneys_traffic_runs_on_its_built_decks() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(eo_data::city::ENV, eo_data::city::SYDNEY);
        std::env::set_var(eo_landmarks::features::CITY_LANDMARKS_ENV, "1");
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    let city = eo_data::City::load(&paths).unwrap();
    let ca = eo_data::CaStandards::load(&paths).unwrap();
    let grid = Arc::new(eo_data::ElevationGrid::load(&paths).unwrap());
    let contract::Loaded { options: o, city: sc, .. } = contract::load().unwrap();
    let plan = eo_street::plan::build_plan(&sc, &o);
    let rings = city.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    let first = StreetWorld::from_plan(o, sc, plan, Terrain { grid, carpet_lift: lift }, BuildingIndex::new(rings));
    let j = eo_structures::build_joined(&first, &city, &ca, eo_landmarks::LandmarksJs::get(), Default::default()).unwrap();
    let streets = Arc::new(j.streets.unwrap_or(first));
    let sw = Arc::new(j.structures);
    let levels = sw.way_levels().clone();
    let mut source = native::load(&paths).unwrap().with_levels(levels.clone());
    let dropped = source.without_unbuilt_structures(&paths.city).unwrap();
    source.without_undrawn_ways_of(&paths, true).unwrap();
    let extract = eo_data::sim_source::SimSource::load(&paths).unwrap();
    let structure: HashSet<&str> = extract.roads.iter().filter(|r| r.bridge || r.tunnel).map(|r| r.id.as_str()).collect();
    let bridge: HashSet<&str> = sw.unlevelled_ways().iter().map(String::as_str).collect();
    println!("{} ways levelled, {dropped} bridge and tunnel ways dropped, {} ways of the bridge's deck unlevelled", levels.len(), bridge.len());
    let way_of = |key: &str| key.strip_prefix('n').and_then(|k| k.split(':').next()).expect("a native lane key").to_string();
    let frame = eo_data::Frame::load(&paths).unwrap();
    let at = |lat: f64, lon: f64| [(lon - frame.center_lon) * frame.m_per_deg_lon, -(lat - frame.center_lat) * frame.m_per_deg_lat];
    let ground = Ground::Street(streets.clone());
    let blend = 12.0; // eo-structures' CROWN_BLEND_M: the deck top blends to a paved end's street over this.

    // the whole extent: every levelled lane's points over a built deck of its level; no lane on an unbuilt structure way.
    {
        let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in extract.roads.iter().flat_map(|r| r.points.iter()) {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let half = ((max[0] - min[0]) / 2.0).max((max[1] - min[1]) / 2.0);
        let mut net = Network::new(source.timing.clone());
        net.add(source.build(&native::tiles_around((min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, half)));
        let (mut lanes, mut deck_lanes, mut points, mut none) = (0usize, 0usize, 0usize, 0usize);
        let mut lane_ways: BTreeSet<String> = BTreeSet::new();
        for l in net.lanes.iter().filter(|l| l.alive) {
            lanes += 1;
            let way = way_of(&l.key);
            assert!(!structure.contains(way.as_str()) || levels.contains_key(&way), "a lane on the unbuilt structure way {way}");
            assert_eq!(l.level != 0, levels.contains_key(&way), "lane {}: level {}", l.key, l.level);
            if l.level == 0 {
                continue;
            }
            deck_lanes += 1;
            lane_ways.insert(way);
            let n = (l.length / LANE_STEP_M).ceil().max(1.0) as usize;
            for i in 0..=n {
                let s = l.length * i as f64 / n as f64;
                let k = l.cum.partition_point(|c| *c <= s).clamp(1, l.cum.len() - 1);
                let t = (s - l.cum[k - 1]) / (l.cum[k] - l.cum[k - 1]).max(1e-9);
                let (x, z) = (l.pts[k - 1][0] + (l.pts[k][0] - l.pts[k - 1][0]) * t, l.pts[k - 1][1] + (l.pts[k][1] - l.pts[k - 1][1]) * t);
                points += 1;
                if sw.deck_at(x, z, l.level).is_none() {
                    none += 1;
                    assert!(s <= LANE_STEP_M || s >= l.length - LANE_STEP_M, "lane {}: no deck under it {s:.1} m along its {:.1} m, away from its ends", l.key, l.length);
                    let near = sw.decks_at(x, z).iter().map(|(lv, d)| format!("level {lv} chain {}", d.chain)).collect::<Vec<_>>();
                    println!("    no deck of level {} under lane {} ({}) at ({x:.1}, {z:.1}), {s:.1} m of {:.1} m along it; decks there: {near:?}", l.level, l.key, way_of(&l.key), l.length);
                }
            }
        }
        println!("the whole extent: {lanes} lanes, {deck_lanes} on a structure level on {} ways (of {} levelled); {points} lane points {LANE_STEP_M} m apart, {none} with no built deck of their level under them", lane_ways.len(), levels.len());
        assert_eq!(none, PIN_LANE_END_POINTS_WITHOUT_A_DECK, "REGRESSION PIN: lane points of levelled lanes with no built deck under them, over the whole extent (the bar is 0)");
        assert!(deck_lanes > 0);
    }

    let mut without_a_deck = 0usize;
    let mut ways_without: BTreeMap<String, usize> = BTreeMap::new();
    for (place, focus) in [("Bradfield Highway approach", at(-33.8550, 151.2093)), ("Cahill Expressway at the Quay", at(-33.86125, 151.2110))] {
        let mut net = Network::new(source.timing.clone());
        net.add(source.build(&native::tiles_around(focus[0], focus[1], 600.0)));
        let alive: Vec<_> = net.lanes.iter().filter(|l| l.alive).collect();
        // no lane on an unbuilt structure way, none on the bridge's deck.
        let on_unbuilt: BTreeSet<String> = alive.iter().map(|l| way_of(&l.key)).filter(|w| structure.contains(w.as_str()) && !levels.contains_key(w)).collect();
        assert!(on_unbuilt.is_empty(), "{place}: lanes on bridge or tunnel ways without a level: {on_unbuilt:?}");
        assert!(alive.iter().all(|l| !bridge.contains(way_of(&l.key).as_str())), "{place}: a lane on a way of the bridge's deck");
        assert!(alive.iter().all(|l| (l.level != 0) == levels.contains_key(&way_of(&l.key))), "{place}: a lane's level is not its way's");
        let deck_lanes: Vec<_> = alive.iter().filter(|l| l.level != 0).collect();
        let signalled = deck_lanes.iter().filter(|l| matches!(l.control, ControlKind::Signal { .. })).count();
        // every lane point of a levelled lane against the built decks of its level.
        let (mut points, mut none) = (0usize, 0usize);
        for l in &deck_lanes {
            let n = (l.length / LANE_STEP_M).ceil().max(1.0) as usize;
            for i in 0..=n {
                let s = l.length * i as f64 / n as f64;
                let k = l.cum.partition_point(|c| *c <= s).clamp(1, l.cum.len() - 1);
                let t = (s - l.cum[k - 1]) / (l.cum[k] - l.cum[k - 1]).max(1e-9);
                let (x, z) = (l.pts[k - 1][0] + (l.pts[k][0] - l.pts[k - 1][0]) * t, l.pts[k - 1][1] + (l.pts[k][1] - l.pts[k - 1][1]) * t);
                points += 1;
                if sw.deck_at(x, z, l.level).is_none() {
                    none += 1;
                    assert!(s <= LANE_STEP_M || s >= l.length - LANE_STEP_M, "lane {}: no deck under it {s:.1} m along its {:.1} m, away from its ends", l.key, l.length);
                    *ways_without.entry(way_of(&l.key)).or_default() += 1;
                }
            }
        }
        without_a_deck += none;
        assert!(!deck_lanes.is_empty(), "{place}: no lane on a structure level");
        let (n_alive, n_deck) = (alive.len(), deck_lanes.len());
        drop(deck_lanes);
        drop(alive);

        let mut world = World::new(net);
        let f = |t: f64| {
            let a = t * 1.4 / 40.0;
            Focus { x: focus[0] + 40.0 * a.cos(), z: focus[1] + 40.0 * a.sin(), yaw: a + std::f64::consts::FRAC_PI_2 }
        };
        world.regions.push(Region::new(&world.net, 0, RegionConfig::game_default(1), f(0.0)));
        let mut stood: HashMap<u32, f64> = HashMap::new();
        let (mut placements, mut fallback, mut near_end, mut centre, mut longest) = (0usize, 0usize, 0usize, 0.0f64, 0.0f64);
        let mut ids: BTreeSet<u32> = BTreeSet::new();
        let mut moving_sum = 0usize;
        for s in 0..600 * 60 {
            world.set_focus(0, f(s as f64 / 60.0));
            world.step();
            if s % 60 != 59 {
                continue;
            }
            let r = &world.regions[0];
            moving_sum += r.fleet.cars.iter().filter(|c| c.speed > 0.5).count();
            let [ox, oz] = r.out.origin;
            for a in &r.out.vehicles {
                let level = level_of_flags(a.flags);
                let t = stood.entry(a.id).or_default();
                *t = if level != 0 && a.speed < 0.05 { *t + 1.0 } else { 0.0 };
                longest = longest.max(*t);
                if level == 0 {
                    continue;
                }
                ids.insert(a.id);
                let (x, z) = (ox + a.pos[0] as f64, oz + a.pos[2] as f64);
                let h = [(a.heading as f64).sin(), (a.heading as f64).cos()];
                let (y, _) = car_ground(&ground, Some(&sw), level, x, z, h, 1.4);
                let Some(d) = sw.deck_at(x, z, level) else {
                    fallback += 1;
                    continue;
                };
                placements += 1;
                let ch = sw.chain(d.chain).unwrap();
                let paved = |e: usize| ch.ends[e].kind == eo_structures::EndKind::Paved;
                if (paved(0) && d.s < blend) || (paved(1) && d.s > ch.length() - blend) {
                    near_end += 1;
                    continue;
                }
                centre = centre.max((y - d.y).abs());
            }
        }
        let cars = world.regions[0].fleet.cars.len();
        println!(
            "{place}: {} lanes, {} on a structure level ({signalled} of them end at a signal); {points} lane points {LANE_STEP_M} m apart, {none} with no built deck of their level under them; over 600 s: {cars} cars, {:.1} moving on average, {} cars drove on a deck lane, {placements} placements on a deck ({near_end} within {blend} m of a paved end), {fallback} with no deck under the car (set on the street); away from paved ends within {centre:.3} m of the deck's profile; the longest stand of a car on a deck lane {longest:.0} s",
            n_alive,
            n_deck,
            moving_sum as f64 / 600.0,
            ids.len()
        );
        assert!(centre <= 0.05, "{place}: a car {centre:.3} m off its deck's profile");
        assert!(longest <= STAND_MAX_S, "{place}: a car stood {longest:.0} s on a deck lane (at most {STAND_MAX_S} s)");
    }
    println!("lane points with no built deck of their level under them: {without_a_deck}, by way: {ways_without:?}");
    assert_eq!(without_a_deck, 0, "lane points of levelled lanes with no built deck under them");
}
