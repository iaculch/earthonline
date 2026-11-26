//! Sydney's grade-separated roads from its own structures file
//! (`public/data/sydney/sydney-structures.json.gz`), in a process whose city
//! is Sydney with the landmark opt-in from the environment
//! (`EO_CITY=sydney`, `EO_CITY_LANDMARKS=1`):
//!
//! * the segments the loader appends are the file's, by part, and the
//!   NOTICE's count; with neither part nothing is appended;
//! * the street built from the longer list, before any join, is the street
//!   built from the contract alone: the same plan and the same mesh in
//!   every tile;
//! * the chains gathered are built or held, and nothing else; no tunnel is
//!   solved; every levelled way is a way of the file. The landmarks file
//!   holds the harbour bridge's deck (`bridge.held`), so this process's
//!   parts are the viaducts alone (`CityStructures::of_process`): the
//!   bridge's carried carriageways are not appended, no chain is on its
//!   deck and none is left unlevelled for it, as with the bridge off;
//! * every built deck's paved end meets the joined street's surface within
//!   the kerb height + 3 cm, 0.15 m or less from the end;
//! * every built deck clears every drawn carriageway under it by the
//!   table's clearance, sampled over the deck's width (not only where the
//!   centrelines cross, which is what the solve's own census counts);
//! * no built deck stands in a building of the city; the chain through
//!   the station record the landmarks file names as a floor is held, with
//!   every record standing in it named;
//! * every deck the engine's readings held (`eo_structures::city_hold`) is
//!   printed with its reason, is not built, has no level and no collision
//!   triangle; the engine's readings of the final build find nothing;
//! * every dead end has its barrier, in the collision triangles of its tile;
//! * a second build is the first.
//!
//! A bar that is not met is printed as `NOT MET` with its way ids and
//! fails this test: the list as found is held empty, here and in
//! `city_structures_not_met_sydney_process.rs` beside it.
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-structures --test city_structures_sydney_process -- --nocapture

#[path = "city_structures_common/mod.rs"]
mod common;

use common::*;
use eo_structures::contract::{self, CityStructures};
use eo_structures::{ChainKind, EndKind};
use std::collections::BTreeSet;

#[test]
fn the_citys_own_structures_build_join_the_street_and_close_their_dead_ends() {
    as_sydney_with_landmarks();
    let paths = eo_data::DataPaths::discover().unwrap();
    let ca = eo_data::CaStandards::load(&paths).unwrap();

    // ---- (a) what the loader appends.
    let none = contract::load_with(CityStructures::NONE).unwrap();
    let all = contract::load_with(CityStructures { bridge: true, viaducts: true }).unwrap();
    let bridge_only = contract::load_with(CityStructures { bridge: true, viaducts: false }).unwrap();
    let viaducts_only = contract::load_with(CityStructures { bridge: false, viaducts: true }).unwrap();
    let (notice_segments, notice_ways) = notice_kept(&paths);
    println!("(a) contract {} segments; appended: all {:?}, bridge only {:?}, viaducts only {:?}; the NOTICE keeps {notice_segments} segments of {notice_ways} ways", none.city.segments.len(), all.appended, bridge_only.appended, viaducts_only.appended);
    assert_eq!(none.appended, Default::default());
    assert!(none.city.segments.iter().all(|s| !s.separated), "the at-grade contract holds a separated segment");
    assert_eq!(all.appended.bridge + all.appended.viaducts, notice_segments, "the segments loaded are the NOTICE's kept segments");
    assert_eq!(all.appended.left_out, 0);
    assert_eq!((bridge_only.appended.bridge, bridge_only.appended.viaducts, bridge_only.appended.left_out), (all.appended.bridge, 0, all.appended.viaducts));
    assert_eq!((viaducts_only.appended.bridge, viaducts_only.appended.viaducts, viaducts_only.appended.left_out), (0, all.appended.viaducts, all.appended.bridge));
    assert_eq!(all.city.segments.len(), none.city.segments.len() + notice_segments);
    let appended_ways: BTreeSet<String> = all.city.segments[none.city.segments.len()..].iter().map(|s| s.street_id.clone().unwrap().trim_start_matches("sf-street-").to_string()).collect();
    assert_eq!(appended_ways.len(), notice_ways, "the ways loaded are the NOTICE's kept ways");
    assert!(all.city.segments[none.city.segments.len()..].iter().all(|s| s.separated));
    // this process's own parts (the opt-in is on, no part switch is set): the viaducts; the
    // bridge's carried carriageways are left out while the landmarks file holds its deck.
    assert!(!eo_landmarks::city_set::bridge_deck_built(), "the landmarks file no longer holds the bridge's deck: this test is to be read again");
    assert_eq!(CityStructures::of_process(), CityStructures { bridge: false, viaducts: true });
    let process = contract::load_with(CityStructures::of_process()).unwrap();
    assert_eq!(process.appended, viaducts_only.appended);

    // ---- (b) the street before any join is the contract's own.
    let city = eo_data::City::load(&paths).unwrap();
    let plain = street_of(&paths, &city, none);
    let longer = street_of(&paths, &city, all);
    assert_eq!(format!("{:?}", plain.plan.entries), format!("{:?}", longer.plan.entries), "the plan's runs differ");
    assert_eq!(format!("{:?}", plain.plan.nodes), format!("{:?}", longer.plan.nodes), "the plan's junctions differ");
    let keys = plain.tile_keys();
    assert_eq!(keys, longer.tile_keys());
    let mut vertices = 0usize;
    for &k in &keys {
        let (a, b) = (plain.tile_mesh(k), longer.tile_mesh(k));
        assert!(a.positions == b.positions && a.indices == b.indices && a.colors == b.colors && a.normals == b.normals && a.layers == b.layers, "tile {k:?} differs");
        vertices += a.positions.len();
    }
    println!("(b) the unjoined street: {} runs, {} junctions, {} tiles, {vertices} vertices: the same with the {} separated segments behind the contract's", plain.plan.entries.len(), plain.plan.nodes.len(), keys.len(), notice_segments);
    drop(plain);

    drop(longer);
    // ---- (c) the joined build of this process's parts: every chain accounted.
    let appended = process.appended;
    let longer = street_of(&paths, &city, process);
    let j = eo_structures::build_joined(&longer, &city, &ca, eo_landmarks::LandmarksJs::get(), Default::default()).unwrap();
    let streets = j.streets.as_ref().expect("the structures ask the street for joins");
    let w = &j.structures;
    let c = w.census();
    println!("{c}");
    println!("{}", w.city_line().unwrap());
    assert_eq!(c.segments, appended.viaducts, "segments gathered: the viaducts' (the bridge's deck held)");
    assert_eq!((c.unjoined, c.degenerate), (0, 0));
    assert_eq!(c.built + c.landmark + c.held, c.chains, "chains built + on the bridge + held are the chains gathered");
    assert_eq!(c.tunnels_off, 0);
    assert!(w.chains().iter().all(|ch| ch.kind != ChainKind::Tunnel), "a tunnel chain was gathered");
    assert_eq!((c.landmark_segments, appended.bridge), (0, 0), "a segment of the bridge's ways while its deck is held");
    let landmark_chains: Vec<_> = w.chains().iter().filter(|ch| ch.kind == ChainKind::Landmark).collect();
    assert!(landmark_chains.is_empty(), "a chain on the held deck of the bridge");
    // levels: none for a way of the bridge, none for a way only on held chains, every one a way of the file.
    let levels = w.way_levels();
    let bridge_ways: BTreeSet<&str> = landmark_chains.iter().flat_map(|ch| ch.ways()).collect();
    assert!(w.unlevelled_ways().is_empty(), "a way left unlevelled for the held deck of the bridge");
    assert!(bridge_ways.iter().all(|wy| !levels.contains_key(*wy)), "a way of the bridge's deck has a level");
    assert!(levels.keys().all(|wy| appended_ways.contains(wy)), "a way outside the file has a level");
    let built_ways: BTreeSet<&str> = w.chains().iter().filter(|ch| ch.is_built() && ch.kind != ChainKind::Landmark).flat_map(|ch| ch.ways()).collect();
    let held_ways: BTreeSet<&str> = w.held().flat_map(|ch| ch.ways()).collect();
    // a way a built chain and a held chain both carry gets no level: no lane runs onto a deck nobody built.
    let both: BTreeSet<&str> = built_ways.intersection(&held_ways).copied().collect();
    assert_eq!(w.part_held_ways().iter().map(String::as_str).collect::<BTreeSet<_>>(), both);
    assert!(both.iter().all(|wy| !levels.contains_key(*wy)));
    let want: BTreeSet<&str> = built_ways.iter().filter(|wy| !bridge_ways.contains(*wy) && !both.contains(*wy)).copied().collect();
    assert_eq!(levels.keys().map(String::as_str).collect::<BTreeSet<_>>(), want, "the levelled ways are the ways only built chains carry, the bridge's apart");
    println!("(c) {} ways levelled, {} of the bridge unlevelled, {} ways only on held chains; {} ways on a built chain and a held one, given no level: {both:?}", levels.len(), bridge_ways.len(), held_ways.difference(&built_ways).count(), both.len());

    // ---- (d) paved ends against the joined street.
    let ends = paved_ends(w, streets, &ca);
    println!("(d) paved ends of built chains: {} read, {} within {:.3} m of the street's surface at most {PAVED_END_REACH_M} m away, {} off, {} with no paving within reach", ends.read, ends.met, ends.tolerance, ends.off.len(), ends.unpaved.len());
    for line in ends.off.iter().chain(&ends.unpaved) {
        println!("    NOT MET: {line}");
    }

    // ---- (e) clearance over drawn carriageways, across the deck's width.
    let cl = clearances(w, streets, &ca);
    let [low, inside, under] = cl.totals();
    println!("(e) built decks over drawn carriageways: {} samples {CLEAR_GRID_M} m apart on a carriageway: {} flush with it at a join, {} over it by the clearance; {low} over it by less, {inside} with the carriageway in the deck's body, {under} with the deck under the carriageway's surface", cl.samples, cl.flush, cl.over);
    for (k, (n, least, at)) in &cl.low {
        println!("    NOT MET: {k}: {} under the clearance, {} in the deck, {} deck under the street; the least soffit - street {least:.2} m at {at}", n[0], n[1], n[2]);
    }

    // ---- (f) decks against the city's buildings.
    let hits = buildings_in_decks(w, &city, &paths, &ca);
    println!("(f) built decks against {} buildings, every record read: {} building/deck pairs intersect ({} of them a record the landmarks file names as a station floor)", city.buildings.len(), hits.len(), hits.iter().filter(|h| h.station).count());
    for h in &hits {
        println!("    NOT MET{}: {}", if h.station { " (a station floor record, not excused)" } else { "" }, h.line);
    }

    // ---- (f2) the decks the engine's readings held.
    let read: Vec<_> = w.held().filter(|ch| ch.city_hold().is_some()).collect();
    let by_reason: std::collections::BTreeMap<&str, usize> = read.iter().fold(Default::default(), |mut m, ch| {
        *m.entry(ch.city_hold().unwrap().code()).or_default() += 1;
        m
    });
    println!("(f2) {} decks solved and then held by the engine's readings in {} rounds of solve and reading: {by_reason:?}", read.len(), w.city_rounds());
    for ch in &read {
        println!("    held: chain {} ({}, {:.0} m, ways {}): {}", ch.id, ch.name(), ch.length(), ch.ways().join(","), ch.city_hold().unwrap());
    }
    assert!(w.city_rounds() >= 1);
    assert_eq!(c.held_by_reason.iter().filter(|(k, _)| by_reason.contains_key(k.as_str())).map(|(_, n)| *n).sum::<usize>(), read.len(), "the census counts the readings' holds by reason");
    for ch in &read {
        assert!(!ch.is_built() && ch.kind == ChainKind::Deck && ch.hold().is_none() && ch.held_why().is_some());
        assert!(ch.ways().iter().all(|wy| !levels.contains_key(*wy)), "chain {}: a way of a deck the readings held has a level", ch.id);
        // nothing of it collides: no deck of its level under its middle unless another built chain's.
        let f = ch.frame(ch.length() / 2.0);
        assert!(w.deck_top(ch.id, f.x, f.z).is_none(), "chain {}: a held deck has a top", ch.id);
    }
    // the engine's own readings of what it built: nothing.
    let again = eo_structures::city_hold::readings(w, streets, &city, &ca).unwrap();
    assert!(again.is_empty(), "the engine's readings of its final build: {again:?}");
    // the station floor: every chain through a record the landmarks file names is held, its records named.
    let floors = station_floor_records(&paths);
    let through: Vec<_> = read.iter().filter(|ch| matches!(ch.city_hold(), Some(eo_structures::CityHold::Building { records }) if records.iter().any(|r| floors.contains(r)))).collect();
    for ch in &through {
        println!("    the station floor ({}): chain {} (ways {}) is held; the records standing in its deck: {}", floors.join(", "), ch.id, ch.ways().join(","), ch.city_hold().unwrap());
    }
    assert!(!floors.is_empty() && !through.is_empty(), "no held chain names the station floor record {floors:?}");
    assert!(hits.iter().all(|h| !h.station), "a built deck stands in a station floor record");

    // ---- (g) dead ends.
    let dead = w.dead_ends();
    let by: std::collections::BTreeMap<&str, usize> = dead.iter().fold(Default::default(), |mut m, d| {
        *m.entry(d.met.name()).or_default() += 1;
        m
    });
    println!("(g) dead ends closed by a barrier: {} ({by:?})", dead.len());
    assert!(!dead.is_empty());
    for d in dead {
        let ch = w.chain(d.chain).unwrap();
        assert!(ch.is_built() && matches!(ch.kind, ChainKind::Deck | ChainKind::Below) && ch.ends[d.end as usize].kind != EndKind::Paved);
        // the barrier's triangles in the collision tile of its middle: some within its length, reaching the barrier's height over the deck.
        let mid = [d.at[0] - d.out[0] * 0.3, d.at[1] - d.out[1] * 0.3];
        let tile = w.surface_tile(eo_street::tile_key(mid[0], mid[1])).expect("the dead end's tile collides");
        let top = tile.barrier.iter().flatten().filter(|p| (p[0] - d.at[0]).hypot(p[2] - d.at[1]) <= d.half + 1.0).map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        assert!(top >= d.y + ca.metric("concrete-barrier-type-60m-height").unwrap() - 0.01, "chain {} end {}: no barrier across it (highest barrier point {top:.2} over a deck at {:.2})", d.chain, d.end, d.y);
    }
    // every built deck end that is not paved either meets a built chain or is a dead end.
    for ch in w.chains().iter().filter(|ch| ch.is_built() && matches!(ch.kind, ChainKind::Deck | ChainKind::Below)) {
        for (e, end) in ch.ends.iter().enumerate() {
            let closed = dead.iter().any(|d| d.chain == ch.id && d.end as usize == e);
            let meets = w.chains().iter().any(|o| o.id != ch.id && o.is_built() && o.ends.iter().any(|x| x.node == end.node));
            assert!(end.kind == EndKind::Paved || meets != closed, "chain {} end {e} ({}): meets a built chain {meets}, closed {closed}", ch.id, end.kind.name());
        }
    }

    // ---- (h) a second build is the first.
    let j2 = eo_structures::build_joined(&longer, &city, &ca, eo_landmarks::LandmarksJs::get(), Default::default()).unwrap();
    assert_eq!(j2.structures.chains(), w.chains());
    assert_eq!(j2.structures.way_levels(), w.way_levels());
    assert_eq!(j2.structures.dead_ends(), w.dead_ends());
    let mut tris = 0usize;
    for k in w.tile_keys() {
        let (a, b) = (w.surface_tile(k), j2.structures.surface_tile(k));
        assert_eq!(a.as_ref().map(|s| (&s.street, &s.barrier)), b.as_ref().map(|s| (&s.street, &s.barrier)), "tile {k:?}");
        tris += a.map_or(0, |s| s.street.len() + s.barrier.len());
    }
    println!("(h) a second build: the same chains, levels, dead ends and {tris} collision triangles in {} tiles", w.tile_keys().len());

    // ---- the lists as found (a change is seen); the bars themselves are in the not-met test.
    assert_eq!(found_lines(&ends, &cl, &hits), EXPECTED_NOT_MET.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "the bars not met changed");
}
