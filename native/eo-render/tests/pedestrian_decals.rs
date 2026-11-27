//! Sydney's pedestrian streets (the contract's flush classes, eo-street
//! `Entry::flush`) with pedestrian streets ON carry no carriageway wear
//! decal (`cc0_decals`: wheel paths, oil, patches, cracks, manholes,
//! vaults, tyre marks, grates, kerb paint) inside their strip: the bar is 0.
//! A decal of a kerbed street whose own carriageway the strip overlaps is
//! counted apart, with the place (the strip reaching a carriageway away from
//! any junction is a contract fault, eo-props
//! `sydney_pedestrian_streets`). It checks where decals are placed; it says
//! nothing about how they look.
//!
//!   cargo test --release -p eo-render --test pedestrian_decals -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_render::cc0_decals::{self, Decal};
use eo_street::plan::Entry;
use eo_street::StreetWorld;
use eo_structures::contract;
use std::collections::BTreeSet;
use std::sync::Arc;

type P2 = [f64; 2];

/// Wear of a carriageway or its kerb (not of a footway).
const CARRIAGEWAY_KINDS: &[u32] = &[
    cc0_decals::DK_WHEEL,
    cc0_decals::DK_OIL_LINE,
    cc0_decals::DK_OIL_SPOT,
    cc0_decals::DK_PATCH,
    cc0_decals::DK_CRACK,
    cc0_decals::DK_MANHOLE,
    cc0_decals::DK_VAULT,
    cc0_decals::DK_TYRE,
    cc0_decals::DK_GRATE,
    cc0_decals::DK_KERB_PAINT,
];

fn world(paths: &eo_data::DataPaths) -> Arc<StreetWorld> {
    contract::set_pedestrian_switches(true, false);
    let source = StreetContract::CityFile(city::STREET_CONTRACT_KIND);
    let contract::Loaded { options: o, city: sc, .. } = contract::load_file(&source.file(&paths.city, &paths.repo_root), &contract::option_edits(source)).unwrap();
    contract::set_pedestrian_switches(false, false);
    let plan = eo_street::plan::build_plan(&sc, &o);
    let c = eo_data::City::load(paths).unwrap();
    let grid = Arc::new(eo_data::ElevationGrid::load(paths).unwrap());
    let rings = c.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    Arc::new(StreetWorld::from_plan(o, sc, plan, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings)))
}

/// Beside the run's centreline (not in the round beyond either end) within its half.
fn inside(e: &Entry, p: P2) -> bool {
    let n = e.points.len();
    if n < 2 {
        return false;
    }
    let ahead = |a: P2, b: P2| (p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1]) >= 0.0;
    if !ahead(e.points[0], e.points[1]) || !ahead(e.points[n - 1], e.points[n - 2]) {
        return false;
    }
    e.points.windows(2).any(|q| {
        let (a, b) = (q[0], q[1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dz * dz;
        let t = if l2 > 1e-12 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0) } else { 0.0 };
        (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dz * t) <= e.half
    })
}

#[test]
fn pedestrian_streets_carry_no_carriageway_wear() {
    unsafe { std::env::set_var("EO_CITY", city::SYDNEY) };
    let paths = eo_data::DataPaths::discover().unwrap();
    assert_eq!(paths.city.as_str(), city::SYDNEY);
    let w = world(&paths);
    let runs: Vec<&Entry> = w.plan.entries.iter().filter(|e| e.flush).collect();
    assert!(!runs.is_empty(), "pedestrian streets on draw no flush run");
    let mut keys: BTreeSet<(i32, i32)> = BTreeSet::new();
    for e in &runs {
        for p in &e.points {
            keys.insert(eo_street::tile_key(p[0], p[1]));
        }
    }
    let have: BTreeSet<(i32, i32)> = w.tile_keys().into_iter().collect();
    let (mut all, mut on_strip, mut on_shared) = (0usize, 0usize, 0usize);
    let mut at: Vec<String> = vec![];
    for k in keys.iter().filter(|k| have.contains(k)) {
        let decals: Vec<Decal> = cc0_decals::place_with(&w, *k, true);
        for d in decals.iter().filter(|d| CARRIAGEWAY_KINDS.contains(&(d.kind & 255))) {
            all += 1;
            let p = [d.c[0] as f64, d.c[1] as f64];
            if eo_street::tile_key(p[0], p[1]) != *k || !runs.iter().any(|e| inside(e, p)) {
                continue;
            }
            // the kerbed street's own carriageway under the strip: its wear, where the strip overlaps it.
            let shared = w.plan.entries.iter().any(|e| !e.flush && inside(e, p));
            if shared {
                on_shared += 1;
            } else {
                on_strip += 1;
            }
            at.push(format!("kind {} at ({:.1}, {:.1}){}", d.kind & 255, p[0], p[1], if shared { " on a kerbed run's band too" } else { "" }));
        }
    }
    println!(
        "{} flush runs over {} tiles: carriageway wear decals {all}; inside a flush strip {on_strip}, inside one where a kerbed run's band overlaps it {on_shared} {:?}",
        runs.len(),
        keys.len(),
        &at[..at.len().min(30)]
    );
    assert_eq!(on_strip, 0, "carriageway wear on a pedestrian street: {at:?}");
}
