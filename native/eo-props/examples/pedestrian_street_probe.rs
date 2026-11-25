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
//!     many earn junction paint, and on how many of their legs the built
//!     tile mesh (`StreetWorld::tile_mesh`) holds a marking in the crosswalk
//!     tint or in the white of a limit line. A marking triangle is a leg's
//!     when its centre lies within the leg's width, between the leg's trim
//!     and its other end's, and nearer this junction than the other. Nothing
//!     of the mesh's own room checks is repeated here;
//!   * at the signalised ones, the vehicle signal heads that hold the
//!     traffic of the leg (`Live::Vehicle`: the junction and the bearing of
//!     the traffic) and the pedestrian heads of the junction;
//!   * the surface layer at their centreline, on the kerb line and behind
//!     the kerb;
//!   * the props, by model, and the parked cars the rules place within their
//!     width and within a kerb's width beside it.
//!
//! It prints counts; it draws nothing and says nothing about how a street
//! looks.

use eo_props::{JsProps, Live, Model, PropsWorld, Standards};
use eo_street::{Layer, StreetWorld};
use std::collections::{BTreeMap, HashMap, HashSet};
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

    // the world: what lies at the centreline and just past each edge.
    let city = eo_data::City::load(&paths)?;
    let grid = Arc::new(eo_data::ElevationGrid::load(&paths)?);
    let rings = city.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    let world = Arc::new(StreetWorld::from_plan(o, sc, plan, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings)));
    let name = |l: Option<Layer>| l.map(|l| format!("{l:?}")).unwrap_or_else(|| "none".into());
    let mut at: [BTreeMap<String, usize>; 3] = Default::default();
    let ped: Vec<usize> = (0..world.plan.entries.len()).filter(|&i| world.plan.entries[i].highway == CLASS).collect();
    let behind = world.o.curb_top_width;
    for &i in &ped {
        let e = &world.plan.entries[i];
        let f = e.frame(e.length / 2.0, false);
        for (k, lat) in [0.0, e.half + behind / 2.0, e.half + behind + behind / 2.0].into_iter().enumerate() {
            let p = f.at(lat);
            *at[k].entry(name(world.paved_layer_at(p[0], p[1]))).or_default() += 1;
        }
    }
    println!(
        "surface at mid-length of each of the {} {CLASS} entries: centreline {:?}; on the kerb line (half a kerb's width {behind} m past the edge) {:?}; half a kerb's width behind the kerb {:?}",
        ped.len(),
        at[0],
        at[1],
        at[2]
    );

    // the junctions the class is a leg of, and the junction paint the built
    // mesh holds on its legs.
    let (crosswalk_tint, white_tint) = (eo_street::mesh::rgba(eo_street::material::StreetMaterial::get().tint("crosswalk")), eo_street::mesh::rgba(eo_street::material::StreetMaterial::get().tint("markingWhite")));
    anyhow::ensure!(crosswalk_tint != white_tint, "the crosswalk tint equals the limit line's: the mesh cannot tell them apart by colour");
    let is_ped = |entry: usize| world.plan.entries[entry].highway == CLASS;
    let mut meshes: HashMap<(i32, i32), eo_street::TileMesh> = HashMap::new();
    let (mut nodes, mut only, mut signalised, mut earns) = (0, 0, 0, 0);
    let (mut legs, mut crosswalks, mut limit_lines, mut legs_at_painted, mut other_tint) = (0, 0, 0, 0, 0);
    let mut mouths = vec![];
    let mut signal_nodes = vec![];
    for n in &world.plan.nodes {
        let mine: Vec<_> = n.approaches.iter().filter(|a| is_ped(a.entry)).collect();
        if mine.is_empty() {
            continue;
        }
        nodes += 1;
        only += usize::from(mine.len() == n.approaches.len());
        signalised += usize::from(n.signalised());
        earns += usize::from(n.earns_paint);
        legs += mine.len();
        if n.signalised() {
            signal_nodes.push(n);
        }
        let k = eo_street::tile_key(n.position[0], n.position[1]);
        let around: Vec<(i32, i32)> = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (k.0 + dx, k.1 + dz))).filter(|key| world.tiles.contains_key(key)).collect();
        for key in &around {
            meshes.entry(*key).or_insert_with(|| world.tile_mesh(*key));
        }
        for a in &mine {
            let e = &world.plan.entries[a.entry];
            legs_at_painted += usize::from(n.earns_paint);
            let far = e.length - if a.at_start { e.trim_end } else { e.trim_start };
            let (mut crosswalk, mut limit, mut other) = (0usize, 0usize, 0usize);
            for key in &around {
                let m = &meshes[key];
                for (t, layer) in m.layers.iter().enumerate() {
                    if *layer != Layer::Marking {
                        continue;
                    }
                    let v = [m.indices[t * 3] as usize, m.indices[t * 3 + 1] as usize, m.indices[t * 3 + 2] as usize];
                    let c = v.iter().fold([0.0f64; 2], |c, &i| [c[0] + m.positions[i][0] as f64 / 3.0, c[1] + m.positions[i][2] as f64 / 3.0]);
                    let Some((s, dist, _)) = eo_props::project(e, c[0], c[1]) else { continue };
                    let d = if a.at_start { s } else { e.length - s };
                    if dist > a.half || d < a.trim || d > far || d > e.length - d {
                        continue;
                    }
                    match m.colors[v[0]] {
                        x if x == crosswalk_tint => crosswalk += 1,
                        x if x == white_tint => limit += 1,
                        _ => other += 1,
                    }
                }
            }
            crosswalks += usize::from(crosswalk > 0);
            limit_lines += usize::from(limit > 0);
            other_tint += usize::from(other > 0);
            if (crosswalk > 0 || limit > 0 || other > 0) && mine.len() < n.approaches.len() {
                mouths.push(format!(
                    "  ({:.1}, {:.1}) {} signalised {} legs {} of them {CLASS} {}: marking triangles on the leg: crosswalk tint {crosswalk}, white {limit}, another tint {other}",
                    n.position[0],
                    n.position[1],
                    world.city.segments[e.road].street_name,
                    n.signalised(),
                    n.approaches.len(),
                    mine.len()
                ));
            }
        }
    }
    println!(
        "junctions with a {CLASS} leg: {nodes} ({only} of {CLASS} legs only), signalised {signalised}, earning junction paint {earns}\n{CLASS} legs: {legs}; at a junction that earns paint {legs_at_painted}; \
         in the built mesh a crosswalk lies across {crosswalks}, a white junction marking (the limit line) on {limit_lines}, a marking of another tint on {other_tint}"
    );
    println!("mouths onto other streets with a marking on the {CLASS} leg: {}", mouths.len());
    for m in &mouths {
        println!("{m}");
    }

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
    let mut beside: BTreeMap<String, usize> = BTreeMap::new();
    let (mut parked, mut parked_all, mut props_all) = (0, 0, 0);
    let mut tiles = 0;
    // per signalised junction with a leg of the class: vehicle heads holding
    // each leg's traffic, and pedestrian heads.
    let mut heads: Vec<(BTreeMap<usize, usize>, usize)> = signal_nodes.iter().map(|_| (BTreeMap::new(), 0)).collect();
    let turn = |a: f64, b: f64| (a - b).sin().atan2((a - b).cos()).abs();
    for key in keys.iter().filter(|k| all.contains(k)) {
        tiles += 1;
        let t = props.plan_tile(*key);
        props_all += t.props.len();
        parked_all += t.parked.len();
        for p in &t.props {
            if near(p.pos[0], p.pos[2], 0.0) {
                *models.entry(format!("{:?}", p.model)).or_default() += 1;
            } else if near(p.pos[0], p.pos[2], behind) {
                *beside.entry(format!("{:?}", p.model)).or_default() += 1;
            }
            let (node, bearing) = match p.live {
                Live::Vehicle { node, bearing } => (node, Some(bearing)),
                Live::Pedestrian { node, .. } => (node, None),
                Live::None => continue,
            };
            let Some(k) = signal_nodes.iter().position(|n| n.position == node) else { continue };
            match bearing {
                None => heads[k].1 += usize::from(p.model == Model::PedHead),
                // the leg whose traffic (arriving along -u) the head holds.
                Some(b) => {
                    let leg = (0..signal_nodes[k].approaches.len())
                        .min_by(|&i, &j| {
                            let at = |i: usize| turn(b, (-signal_nodes[k].approaches[i].u[1]).atan2(-signal_nodes[k].approaches[i].u[0]));
                            at(i).total_cmp(&at(j))
                        })
                        .expect("a junction has a leg");
                    *heads[k].0.entry(leg).or_default() += 1;
                }
            }
        }
        parked += t.parked.iter().filter(|c| near(c.pos[0], c.pos[2], 0.0) || world.plan.entries[c.entry as usize].highway == CLASS).count();
    }
    println!(
        "props over {tiles} tiles round the {CLASS} entries ({props_all} props, {parked_all} parked cars in them): within the width of a {CLASS} entry {models:?}; \
         within a kerb's width ({behind} m) beside one {beside:?}; parked cars on or beside one {parked}"
    );
    println!("signalised junctions with a {CLASS} leg: {}", signal_nodes.len());
    for (n, (vehicle, ped_heads)) in signal_nodes.iter().zip(&heads) {
        let per_leg: Vec<String> = n
            .approaches
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let e = &world.plan.entries[a.entry];
                format!("{} [{}{}] {}", world.city.segments[e.road].street_name, e.highway, if a.flows_toward { ", traffic arrives" } else { "" }, vehicle.get(&i).copied().unwrap_or(0))
            })
            .collect();
        let on_class: usize = n.approaches.iter().enumerate().filter(|(_, a)| is_ped(a.entry)).map(|(i, _)| vehicle.get(&i).copied().unwrap_or(0)).sum();
        println!("  ({:.1}, {:.1}) vehicle heads holding each leg's traffic: {}; holding a {CLASS} leg's {on_class}; pedestrian heads {ped_heads}", n.position[0], n.position[1], per_leg.join("; "));
    }
    Ok(())
}
