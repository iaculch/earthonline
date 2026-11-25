//! What does the street code make of a pedestrian street that is drawn?
//!
//!   EO_CITY=sydney cargo run --release -p eo-props --example pedestrian_street_probe -- <contract.json.gz>
//!
//! The street options leave the class `pedestrian` out of the paved classes
//! (`excludeHighways`). This probe loads a contract file by its path through
//! the contract loader (`eo_structures::contract::load_file`), takes
//! `pedestrian` out of `exclude_highways` and puts it into
//! `unmarked_highways` (both public fields of `StreetOptions`; no file of
//! eo-street is changed), builds the street plan, the street world and the
//! props world for this process's city, and prints for the entries of the
//! class:
//!
//!   * the paint the lane rules give them (`paint::segment_markings`) and the
//!     parking term (`paint::parking_term`);
//!   * the junctions they are a leg of: how many, how many signalised, how
//!     many earn junction paint, and on how many of their legs the mesh
//!     paints a crosswalk (`Approach::crossing_painted`) or a limit line
//!     (`Approach::flows_toward` at a junction that earns paint; the test of
//!     `mesh.rs` `emit_approach_paint`, which reads no class);
//!   * the surface layer at their centreline and just past each edge;
//!   * the props and parked cars the rules place within their width.
//!
//! It prints counts; it draws nothing and says nothing about how a street
//! looks.

use eo_props::{JsProps, PropsWorld, Standards};
use eo_street::{Layer, StreetWorld};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

const CLASS: &str = "pedestrian";

fn main() -> anyhow::Result<()> {
    let file = std::env::args().nth(1).ok_or_else(|| anyhow::anyhow!("usage: pedestrian_street_probe <contract.json.gz>"))?;
    let paths = eo_data::DataPaths::discover()?;
    let mut loaded = eo_structures::contract::load_file(Path::new(&file), &[eo_structures::contract::OptionEdit::UnmarkHighway(CLASS.into())])?;
    let was_excluded = loaded.options.exclude_highways.remove(CLASS);
    println!("city {} file {file}\noptions: {CLASS} was in exclude_highways: {was_excluded}; now paved, and in unmarked_highways", eo_data::city::name());
    let (o, sc) = (loaded.options, loaded.city);
    let plan = eo_street::plan::build_plan(&sc, &o);
    let multi: HashSet<u64> = o.multi_lane_two_way.iter().copied().collect();

    let ped: Vec<usize> = (0..plan.entries.len()).filter(|&i| plan.entries[i].highway == CLASS).collect();
    let km: f64 = ped.iter().map(|&i| plan.entries[i].length).sum::<f64>() / 1000.0;
    println!("plan: {} entries, {} nodes; {CLASS} entries {} ({km:.2} km)", plan.entries.len(), plan.nodes.len(), ped.len());

    // paint and parking of the lane rules.
    let mut roles: BTreeMap<&'static str, usize> = BTreeMap::new();
    let (mut painted, mut parking) = (0, 0);
    for &i in &ped {
        let e = &plan.entries[i];
        let seg = &sc.segments[e.road];
        let lines = eo_street::paint::segment_markings(seg, &e.highway, e.half * 2.0, e.lanes, &o, &multi);
        painted += usize::from(!lines.is_empty());
        for l in &lines {
            *roles.entry(l.role).or_default() += 1;
        }
        parking += usize::from(eo_street::paint::parking_term(seg, &e.highway, e.half * 2.0, e.lanes, &o).is_some());
    }
    println!("lane paint: {painted} entries with a line, by role {roles:?}; parking term on {parking} entries");

    // the junctions the class is a leg of.
    let is_ped = |entry: usize| plan.entries[entry].highway == CLASS;
    let (mut nodes, mut only, mut signalised, mut earns) = (0, 0, 0, 0);
    let (mut legs, mut crosswalks, mut limit_lines, mut legs_at_painted) = (0, 0, 0, 0);
    let mut mouths = vec![];
    for n in &plan.nodes {
        let mine: Vec<_> = n.approaches.iter().filter(|a| is_ped(a.entry)).collect();
        if mine.is_empty() {
            continue;
        }
        nodes += 1;
        only += usize::from(mine.len() == n.approaches.len());
        signalised += usize::from(n.signalised());
        earns += usize::from(n.earns_paint);
        legs += mine.len();
        for a in &mine {
            let e = &plan.entries[a.entry];
            // the two tests of mesh.rs emit_approach_paint, with its room checks.
            let available = a.run_length - if a.at_start { e.trim_end } else { e.trim_start };
            let band1 = a.trim + o.crosswalk_clearance + n.band_depth;
            let crosswalk = n.earns_paint && a.crossing_painted && band1 + 0.4 <= available;
            let limit = n.earns_paint && a.flows_toward && band1 + o.stop_bar_clearance + o.stop_bar_depth + 0.2 <= available;
            legs_at_painted += usize::from(n.earns_paint);
            crosswalks += usize::from(crosswalk);
            limit_lines += usize::from(limit);
            if (crosswalk || limit) && mine.len() < n.approaches.len() {
                mouths.push(format!(
                    "  ({:.1}, {:.1}) {} signalised {} legs {} of them {CLASS} {}: crosswalk {crosswalk} limit line {limit}",
                    n.position[0],
                    n.position[1],
                    sc.segments[e.road].street_name,
                    n.signalised(),
                    n.approaches.len(),
                    mine.len()
                ));
            }
        }
    }
    println!(
        "junctions with a {CLASS} leg: {nodes} ({only} of {CLASS} legs only), signalised {signalised}, earning junction paint {earns}\n{CLASS} legs: {legs}; at a junction that earns paint {legs_at_painted}; \
         the mesh paints a crosswalk across {crosswalks} and a limit line on {limit_lines}"
    );
    println!("mouths onto other streets with paint on the {CLASS} leg: {}", mouths.len());
    for m in mouths.iter().take(40) {
        println!("{m}");
    }

    // the world: what lies at the centreline and just past each edge.
    let city = eo_data::City::load(&paths)?;
    let grid = Arc::new(eo_data::ElevationGrid::load(&paths)?);
    let rings = city.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    let world = Arc::new(StreetWorld::from_plan(o, sc, plan, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings)));
    let name = |l: Option<Layer>| l.map(|l| format!("{l:?}")).unwrap_or_else(|| "none".into());
    let mut at: [BTreeMap<String, usize>; 3] = Default::default();
    let ped: Vec<usize> = (0..world.plan.entries.len()).filter(|&i| world.plan.entries[i].highway == CLASS).collect();
    for &i in &ped {
        let e = &world.plan.entries[i];
        if e.length < 8.0 {
            continue;
        }
        let f = e.frame(e.length / 2.0, false);
        let edge = e.half + world.o.curb_top_width / 2.0;
        for (k, lat) in [0.0, edge, e.half + world.o.curb_top_width + 0.3].into_iter().enumerate() {
            let p = f.at(lat);
            *at[k].entry(name(world.paved_layer_at(p[0], p[1]))).or_default() += 1;
        }
    }
    println!("surface at mid-length of each {CLASS} entry of 8 m or more: centreline {:?}; on the kerb line {:?}; 0.3 m behind the kerb {:?}", at[0], at[1], at[2]);

    // the props the rules place within the width of an entry of the class.
    let std = Standards::load(&eo_data::CaStandards::load(&paths)?)?;
    let props = PropsWorld::new(world.clone(), Arc::new(JsProps::load()?), std);
    let near = |x: f64, z: f64, pad: f64| {
        ped.iter().any(|&i| {
            let e = &world.plan.entries[i];
            eo_props::project(e, x, z).is_some_and(|(_, d, _)| d <= e.half + pad)
        })
    };
    let mut keys: HashSet<(i32, i32)> = HashSet::new();
    for &i in &ped {
        for p in &world.plan.entries[i].points {
            let k = eo_street::tile_key(p[0], p[1]);
            for dz in -1..=1 {
                for dx in -1..=1 {
                    keys.insert((k.0 + dx, k.1 + dz));
                }
            }
        }
    }
    let all: HashSet<(i32, i32)> = props.tile_keys().into_iter().collect();
    let mut models: BTreeMap<String, usize> = BTreeMap::new();
    let (mut parked, mut parked_all, mut props_all) = (0, 0, 0);
    let mut tiles = 0;
    for key in keys.iter().filter(|k| all.contains(k)) {
        tiles += 1;
        let t = props.plan_tile(*key);
        props_all += t.props.len();
        parked_all += t.parked.len();
        for p in &t.props {
            if near(p.pos[0], p.pos[2], 0.0) {
                *models.entry(format!("{:?}", p.model)).or_default() += 1;
            }
        }
        parked += t.parked.iter().filter(|c| near(c.pos[0], c.pos[2], 0.0) || world.plan.entries[c.entry as usize].highway == CLASS).count();
    }
    println!("props over {tiles} tiles round the {CLASS} entries ({props_all} props, {parked_all} parked cars in them): within the width of a {CLASS} entry {models:?}; parked cars on or beside one {parked}");
    Ok(())
}
