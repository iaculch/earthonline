//! Sydney's road decks in the collision world (the harbour bridge's deck
//! and the viaducts of its structures file), in a process whose city is
//! Sydney with the landmark opt-in from the environment (`EO_CITY=sydney`,
//! `EO_CITY_LANDMARKS=1`), on the world a server and a client load
//! (`GameWorld::load_with` without `--structures`):
//!
//! * the world holds the built roads, claims no `--structures` of its own
//!   and carries them in the handshake's landmark bits;
//! * THE LANDMARKS FILE HOLDS THE BRIDGE'S DECK (`bridge.held`; final
//!   review of stage 6): the world has no chain on it and no level for a
//!   way it carries, and over its line, every 20 m outside its no-soffit
//!   stretches, nothing is within a metre under its top: no invisible
//!   deck is driven on. (Before the hold, a car was driven along its
//!   carriageways 171978153 and 388949144.);
//! * a walker on a drawn street under a built viaduct stays on the street;
//! * a car driven at every dead end of a built deck is stopped by its
//!   barrier and is still on the deck;
//! * two worlds with different numbers of cooking threads stream the same
//!   tiles into the same handles along the bridge;
//! * with the opt-in turned off (`--no-landmarks`' setting) the same world
//!   has no deck: nothing is under a car put over the bridge's deck but the
//!   ground far below, and the world is the one without structures.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-net --test city_decks_sydney_process -- --nocapture

use eo_landmarks::arch_bridge::{self, Line};
use eo_landmarks::city_set;
use eo_net::game::GameWorld;
use eo_net::landmark_features as features;
use eo_net::proto;
use eo_player::routes::{DrivePilot, WalkPilot};
use eo_player::street_ground::StreetGround;
use eo_player::world::{self, CollisionWorld, LEVEL_REACH_M};
use eo_player::{Mode, Player, StepInput};
use eo_structures::{Chain, ChainKind};
use glam::DVec3;
use std::sync::Arc;

type P2 = [f64; 2];

/// Put a car on the surface under `at` (from `y` + 1 m), heading `yaw`, and the player in it.
fn car_at(world: &mut CollisionWorld, at: P2, y: f64, yaw: f64, side: P2) -> Option<Player> {
    world.load_blocking(DVec3::new(at[0], y, at[1]), world::LOAD_RADIUS_M);
    let mut player = Player::new(DVec3::new(at[0], y, at[1]), 0.0);
    player.spawn_vehicle_below(world, DVec3::new(at[0], y + 1.0, at[1]), yaw);
    let d = player.vehicles[0].datum(world);
    player.character.teleport_feet(d + DVec3::new(side[0] * 2.0, 0.0, side[1] * 2.0));
    for _ in 0..60 {
        player.fixed_step(world, &StepInput::default());
    }
    player.fixed_step(world, &StepInput { vehicle_toggle: true, ..Default::default() });
    matches!(player.mode, Mode::Driving(0)).then_some(player)
}

fn handles(w: &CollisionWorld) -> Vec<(u32, u32, [u32; 3])> {
    let mut v: Vec<(u32, u32, [u32; 3])> = w
        .physics
        .colliders
        .iter()
        .map(|(h, c)| {
            let (i, g) = h.into_raw_parts();
            let t = c.translation();
            (i, g, [t.x, t.y, t.z].map(f32::to_bits))
        })
        .collect();
    v.sort();
    v
}

#[test]
fn sydneys_decks_hold_nothing_of_the_held_bridge_deck_and_stop_a_car_at_every_dead_end() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(eo_data::city::ENV, eo_data::city::SYDNEY);
        std::env::set_var(features::CITY_LANDMARKS_ENV, "1");
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    let ca = eo_data::CaStandards::load(&paths).unwrap();

    // ---- (a) the world a server and a client load.
    let game = GameWorld::load_with(&paths, true, None).unwrap();
    let sw = game.decks.clone().expect("the city's own structures are built without --structures");
    assert_eq!(game.structures, None, "the world claims no --structures of its own");
    assert_eq!(proto::world_structures_code(game.structures), proto::STRUCTURES_CITY_BITS);
    assert_eq!(game.way_levels(), *sw.way_levels());
    let c = sw.census();
    println!("(a) GameWorld: {} chains ({} built, {} on the bridge's deck, {} held), {} ways levelled, {} dead ends, handshake byte {}", c.chains, c.built, c.landmark, c.held, sw.way_levels().len(), sw.dead_ends().len(), proto::world_structures_code(None));
    let elevation = game.elevation.clone();
    let ground = |x: f64, z: f64| elevation.sample(x, z);
    let b = city_set::load(&paths).unwrap().bridge_on(&ground).unwrap().unwrap();
    let line = Line::new(&b.deck.centreline);

    // ---- (b) the held deck carries nothing.
    assert!(b.deck_held(), "the file no longer holds the deck: this test is to be read again");
    assert_eq!(c.landmark, 0, "a chain on the held deck");
    assert!(sw.unlevelled_ways().is_empty(), "a way left unlevelled for the held deck");
    for way in b.carried.iter().filter(|w| w.kind == "carriageway") {
        assert!(!sw.way_levels().contains_key(&way.id), "way {} of the held deck has a level", way.id);
    }
    let in_strip = |s: f64| b.deck.surface_strip.iter().any(|r| s >= r[0] && s <= r[1]);
    let (mut probed, mut under_top) = (0usize, vec![]);
    let mut world = game.collision_world(4);
    let mut s_at = 0.0;
    while s_at <= line.length() {
        let (p, s) = (line.point(s_at), s_at);
        s_at += 20.0;
        if in_strip(s) {
            continue;
        }
        let top = arch_bridge::deck_top(&b, s);
        world.load_blocking(DVec3::new(p[0], top, p[1]), 60.0);
        let under = world.surface_below(p[0], p[1], top + 1.0);
        probed += 1;
        if top - under < 1.0 {
            under_top.push(format!("station {s:.0} ({:.1}, {:.1}): a surface at {under:.2} m under a top of {top:.2} m", p[0], p[1]));
        }
    }
    println!("(b) the held deck: no chain on it, no way of it levelled; {probed} points of its line outside its no-soffit stretches, {} with a surface within a metre under its top {under_top:?}", under_top.len());
    assert!(probed > 0 && under_top.is_empty(), "something is stood on where the held deck would be: {under_top:?}");

    // ---- (c) a walker under a built viaduct stays on the street.
    let sg = Arc::new(StreetGround::build_joined(&game.city, elevation.clone(), Some(Default::default())).unwrap());
    let own = sg.decks().expect("built decks");
    assert_eq!(own.chains(), sw.chains(), "the ground built here is the world's");
    // a crossing of a built deck over a paved street (eo-player's own test's rule): the one with the least
    // clearance whose street runs on 25 m either side within its own run.
    let mut best = None;
    for ch in own.chains().iter().filter(|ch| ch.is_built() && ch.kind == ChainKind::Deck) {
        for x in ch.crossings.iter().filter(|x| x.chain.is_none() && x.achieved.is_finite()) {
            let Some(id) = x.over.rsplit_once(" (").map(|(_, id)| id.trim_end_matches(')')) else { continue };
            let Some(e) = sg.world.plan.entries.iter().find(|e| e.id == id) else { continue };
            let f = ch.frame((x.s0 + x.s1) / 2.0);
            let mut on = (f64::INFINITY, 0.0);
            for i in 0..e.points.len() - 1 {
                let (a, b) = (e.points[i], e.points[i + 1]);
                let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
                let t = (((f.x - a[0]) * dx + (f.z - a[1]) * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
                let d = (a[0] + dx * t - f.x).hypot(a[1] + dz * t - f.z);
                if d < on.0 {
                    on = (d, e.cum[i] + t * (e.cum[i + 1] - e.cum[i]));
                }
            }
            if on.0 > 1.0 || on.1 - 25.0 < e.s0() || on.1 + 25.0 > e.s1() {
                continue;
            }
            if best.as_ref().is_none_or(|b: &(f64, &Chain, _, f64)| x.achieved < b.0) {
                best = Some((x.achieved, ch, e, on.1));
            }
        }
    }
    let (achieved, deck, e, s) = best.expect("a built deck over a drawn street");
    {
        let a = e.frame(s - 25.0, false);
        let mut world = CollisionWorld::new(sg.clone(), game.buildings.clone(), 4);
        world.load_blocking(DVec3::new(a.x, 0.0, a.z), 150.0);
        let start = DVec3::new(a.x, world.surface_below(a.x, a.z, sg.world.paved_at(a.x, a.z).unwrap() + LEVEL_REACH_M), a.z);
        let mut player = Player::new(start, 0.0);
        let waypoints: Vec<P2> = (0..=10).map(|k| e.frame(s - 25.0 + 5.0 * k as f64, false)).map(|f| [f.x, f.z]).collect();
        let mut pilot = WalkPilot::new(waypoints, false);
        let (mut under, mut max_dev, mut lowest_gap) = (0usize, 0f64, f64::INFINITY);
        for step in 0..60 * 90 {
            let i = pilot.input(&mut player, &world);
            if pilot.done() {
                break;
            }
            player.fixed_step(&mut world, &i);
            let f = player.character.feet();
            world.pump(f);
            let street = sg.world.paved_at(f.x, f.z).unwrap_or(world.floor_y(f.x, f.z));
            max_dev = max_dev.max((f.y - street).abs());
            assert!((f.y - street).abs() < 0.3, "step {step}: feet {f:?}, the street is at {street:.3}");
            let (ds, dd) = deck.project(f.x, f.z);
            if dd <= deck.half_at(ds) {
                under += 1;
                let soffit = deck.y_at(ds) - deck.depth_at(ds);
                lowest_gap = lowest_gap.min(soffit - f.y);
                assert!(f.y < soffit - 1.0, "step {step}: feet {f:?} up at the deck (soffit {soffit:.3})");
            }
        }
        println!("(c) walked {} under {} (chain {}, the least clearance of a centreline crossing, {achieved:.2} m): {under} steps under the deck, feet within {max_dev:.3} m of the street, the soffit {lowest_gap:.2} m over them at the least", e.id, deck.name(), deck.id);
        assert!(pilot.done(), "did not walk the street under the deck");
        assert!(under > 30, "only {under} steps under the deck");
    }

    // ---- (d) a car driven at every dead end is stopped on the deck.
    let bh = ca.metric("concrete-barrier-type-60m-height").unwrap();
    let (mut stopped, mut short) = (0usize, vec![]);
    for d in sw.dead_ends() {
        let ch = sw.chain(d.chain).unwrap();
        // from 30 m before the end (a shorter chain: from its other end less 6 m), toward 20 m past it.
        let run = (ch.length() - 6.0).min(30.0);
        if run < 8.0 {
            short.push((d.chain, d.end, ch.length()));
            continue;
        }
        let s0 = if d.end == 0 { run } else { ch.length() - run };
        let f = ch.frame(s0);
        let past = [d.at[0] + d.out[0] * 20.0, d.at[1] + d.out[1] * 20.0];
        let mut world = game.collision_world(2);
        let Some(mut player) = car_at(&mut world, [f.x, f.z], ch.y_at(s0), d.out[0].atan2(d.out[1]), [f.nx, f.nz]) else { panic!("chain {} end {}: could not enter the car", d.chain, d.end) };
        let mut pilot = DrivePilot::new(vec![[f.x, f.z], d.at, past], 8.0);
        let mut beyond = f64::NEG_INFINITY;
        for _ in 0..60 * 20 {
            let input = pilot.input(&player, &world);
            player.fixed_step(&mut world, &input);
            let p = player.vehicles[0].datum(&world);
            world.pump(p);
            beyond = beyond.max((p.x - d.at[0]) * d.out[0] + (p.z - d.at[1]) * d.out[1]);
        }
        let p = player.vehicles[0].datum(&world);
        let along = (p.x - d.at[0]) * d.out[0] + (p.z - d.at[1]) * d.out[1];
        let (cs, _) = ch.project(p.x, p.z);
        assert!(beyond < 0.0, "chain {} ({}) end {}: the car's datum passed the end by {beyond:.2} m (now {along:.2} m, at {p:?}; deck {:.2} m, barrier {bh:.2} m)", d.chain, ch.name(), d.end, d.y);
        assert!((p.y - ch.y_at(cs)).abs() < 0.5, "chain {} end {}: the car is {:.2} m off the deck top at {p:?}", d.chain, d.end, p.y - ch.y_at(cs));
        stopped += 1;
    }
    println!("(d) dead ends: {} closed; a car driven at {stopped} of them from up to 30 m back is stopped before the end and stays on the deck; {} on a chain too short to drive at ({short:?})", sw.dead_ends().len(), short.len());
    assert!(stopped > 0);

    // ---- (e) two worlds stream the same tiles into the same handles along the bridge.
    {
        let mut worlds: Vec<CollisionWorld> = [1usize, 4].iter().map(|&n| game.collision_world(n)).collect();
        assert!(worlds.iter().all(|w| w.multi_level()));
        let p0 = line.point(0.0);
        for w in worlds.iter_mut() {
            w.load_blocking(DVec3::new(p0[0], 0.0, p0[1]), world::LOAD_RADIUS_M);
        }
        assert_eq!(handles(&worlds[0]), handles(&worlds[1]), "loaded alike");
        let (mut s, mut pumps, mut checks) = (0.0, 0usize, 0usize);
        while s < line.length() {
            let p = line.point(s);
            for w in worlds.iter_mut() {
                w.pump(DVec3::new(p[0], 0.0, p[1]));
            }
            pumps += 1;
            if pumps % 120 == 0 {
                assert_eq!(handles(&worlds[0]), handles(&worlds[1]), "after {pumps} pumps, {s:.0} m along the deck");
                checks += 1;
            }
            s += 20.0 / 60.0;
        }
        println!("(e) two worlds (1 and 4 cooking threads) pumped {:.0} m along the deck at 20 m/s: the same colliders at {checks} checks, {} at the end", line.length(), handles(&worlds[0]).len());
    }

    // ---- (f) with the landmarks turned off the world has no deck.
    features::set_city_landmarks_allowed(false);
    let off = GameWorld::load_with(&paths, true, None).unwrap();
    assert!(off.decks.is_none() && off.structures.is_none());
    assert_eq!(proto::world_structures_code(off.structures), 0);
    assert!(off.way_levels().is_empty());
    let mid = line.point(line.length() / 2.0);
    let top = arch_bridge::deck_top(&b, line.length() / 2.0);
    let mut world = off.collision_world(2);
    world.load_blocking(DVec3::new(mid[0], top, mid[1]), world::LOAD_RADIUS_M);
    assert!(!world.multi_level());
    let under = world.surface_below(mid[0], mid[1], top + 1.0);
    println!("(f) the landmarks off: no structures, byte 0; under the middle of the bridge's deck (top {top:.1} m) the surface is at {under:.1} m");
    assert!(top - under > 30.0, "something is under the deck's middle at {under:.2} m with the landmarks off");
}
