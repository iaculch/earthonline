//! Sydney's props against its own road decks (the viaducts of its
//! structures file, behind `--city-landmarks`), in a process whose city is
//! Sydney with the landmark opt-in from the environment (`EO_CITY=sydney`,
//! `EO_CITY_LANDMARKS=1`): on the joined street, in every tile with a
//! structure in it, nothing the props rules place meets a deck, girder,
//! barrier, cap or column; no parked car stands on a column; what keeping
//! clear of the decks dropped or made smaller is counted.
//!
//! It is the real-city check of `structures.rs` (`meets`, the clearance
//! extents of every placed item, pole and wire) on Sydney's world, with the
//! props world built as the Sydney street test builds it (no furniture or
//! overhead survey: Sydney has none).
//!
//! One test, alone in its process: it sets the environment.
//!
//!   cargo test --release -p eo-props --test city_decks_sydney_process -- --nocapture

use eo_props::clearance::{self, Extent};
use eo_props::overhead;
use eo_props::{JsProps, Model, Prop, PropsWorld, Standards};
use eo_structures::StructureWorld;
use std::collections::BTreeMap;
use std::sync::Arc;

fn meets(s: &StructureWorld, d: &clearance::Dims, p: &Prop, except: Option<u32>) -> bool {
    let mut ex = vec![];
    clearance::extents(d, p, &mut ex);
    !clearance::all_clear(s, &ex, except)
}

fn deck_lamp_chain(w: &PropsWorld, foot: [f64; 3]) -> Option<u32> {
    w.deck_lamps().get(&eo_street::tile_key(foot[0], foot[2]))?.iter().find(|l| l.prop.pos == foot).map(|l| l.chain)
}

#[test]
fn on_sydney_nothing_placed_meets_a_built_deck() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(eo_data::city::ENV, eo_data::city::SYDNEY);
        std::env::set_var(eo_landmarks::features::CITY_LANDMARKS_ENV, "1");
    }
    let paths = eo_data::DataPaths::discover().unwrap();
    let city = eo_data::City::load(&paths).unwrap();
    let ca = eo_data::CaStandards::load(&paths).unwrap();
    let first = eo_props::load_street_world(&paths).unwrap();
    let j = eo_structures::build_joined(&first, &city, &ca, eo_landmarks::LandmarksJs::get(), Default::default()).unwrap();
    let street = j.streets.map(Arc::new).unwrap_or(first);
    let s = Arc::new(j.structures);
    let world = |structures: Option<Arc<StructureWorld>>| PropsWorld::new(street.clone(), Arc::new(JsProps::load().unwrap()), Standards::load(&ca).unwrap()).with_structures(structures);
    let (none, with) = (world(None), world(Some(s.clone())));
    let d = with.clear_dims();
    let mut keys: Vec<(i32, i32)> = s.tile_keys();
    keys.sort_unstable();
    let (mut before, mut after): (BTreeMap<String, usize>, BTreeMap<String, usize>) = (BTreeMap::new(), BTreeMap::new());
    let mut stats = clearance::ClearStats::default();
    let (mut parked_before, mut parked_after) = (0usize, 0usize);
    let (mut meeting, mut deck_lamps, mut checked) = (vec![], 0usize, 0usize);
    for &k in &keys {
        let a = none.plan_tile(k);
        let (b, st) = with.plan_tile_stats(k);
        stats.add(&st);
        for p in &a.props {
            *before.entry(format!("{:?}", p.model)).or_default() += 1;
        }
        parked_before += a.parked.len();
        parked_after += b.parked.len();
        for p in &b.props {
            checked += 1;
            let lamp = if p.model == Model::LampCobra { deck_lamp_chain(&with, p.pos) } else { None };
            if lamp.is_some() {
                deck_lamps += 1;
            } else {
                *after.entry(format!("{:?}", p.model)).or_default() += 1;
            }
            if meets(&s, d, p, lamp) {
                meeting.push((p.model, p.pos));
            }
        }
        for c in &b.parked {
            for dk in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                for f in s.column_footprints((k.0 + dk.0, k.1 + dk.1)) {
                    assert!((c.pos[0] - f.x).hypot(c.pos[2] - f.z) > f.radius + 0.5, "parked car {} at {:?} on a column at ({:.1}, {:.1})", c.spec, c.pos, f.x, f.z);
                }
            }
        }
        let (o, ost) = overhead::plan_tile_stats(&with, k);
        stats.add(&ost);
        for p in &o.poles {
            checked += 1;
            if clearance::blocked(&s, &Extent { x: p.pos[0], z: p.pos[2], r: p.radius_base, y0: p.pos[1], y1: p.pos[1] + p.height }, None) {
                meeting.push((Model::SignalPole, p.pos));
            }
        }
        for wr in &o.wires {
            checked += 1;
            for q in &wr.points {
                let q = q.map(|v| v as f64);
                if s.blocked(q[0], q[2], wr.radius_m as f64, q[1], q[1]) {
                    meeting.push((Model::SignPost, q));
                    break;
                }
            }
        }
    }
    let total_lamps: usize = with.deck_lamps().values().map(|v| v.len()).sum();
    println!("{} structure tiles: {checked} placed items checked, {} meeting a structure", keys.len(), meeting.len());
    println!("dropped or made smaller, by kind (before -> after):");
    for (k, v) in &before {
        let a = after.get(k).copied().unwrap_or(0);
        if a != *v {
            println!("  {k:<15} {v} -> {a}");
        }
    }
    println!("clearance: {stats:?}");
    println!("parked cars {parked_before} -> {parked_after}; {deck_lamps} deck luminaires in these tiles, {total_lamps} in the city");
    assert!(checked > 0, "nothing was placed in any structure tile");
    assert!(meeting.is_empty(), "{} placed items meet a structure: {:?}", meeting.len(), &meeting[..meeting.len().min(10)]);
    assert!(parked_after <= parked_before);
}
