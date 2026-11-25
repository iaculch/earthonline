//! What does the walkers' carriageway rule make of a pedestrian street that
//! is drawn?
//!
//!   EO_CITY=sydney cargo run --release -p eo-agents --example pedestrian_carriageways_probe -- <contract.json.gz>
//!
//! The agent feed draws a walker the simulation puts on a drawn carriageway,
//! away from a crossing, on the drawn footway beside it
//! (`feed::Carriageways::footway_beside`). This probe loads a contract file
//! by its path through the contract loader
//! (`eo_structures::contract::load_file`), paves the class `pedestrian` and
//! leaves it unmarked as `eo-props`' `pedestrian_street_probe` does (public
//! fields of `StreetOptions`; no file of eo-street is changed), builds the
//! street world for this process's city and `Carriageways` over it, and asks
//! the rule about points on every entry of the class: at mid-length, on the
//! centreline and half way to each edge.
//!
//! It prints counts; it draws nothing and says nothing about how a street
//! looks.

use eo_agents::feed::Carriageways;
use eo_street::StreetWorld;
use std::path::Path;
use std::sync::Arc;

const CLASS: &str = "pedestrian";

fn main() -> anyhow::Result<()> {
    let file = std::env::args().nth(1).ok_or_else(|| anyhow::anyhow!("usage: pedestrian_carriageways_probe <contract.json.gz>"))?;
    let paths = eo_data::DataPaths::discover()?;
    let mut loaded = eo_structures::contract::load_file(Path::new(&file), &[eo_structures::contract::OptionEdit::UnmarkHighway(CLASS.into())])?;
    loaded.options.exclude_highways.remove(CLASS);
    let (o, sc) = (loaded.options, loaded.city);
    let city = eo_data::City::load(&paths)?;
    let grid = Arc::new(eo_data::ElevationGrid::load(&paths)?);
    let rings = city.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    let world = StreetWorld::build(o, sc, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings));
    let ways = Carriageways::build(&world);

    let (mut entries, mut with_footway, mut points, mut moved, mut moved_out, mut kept) = (0, 0, 0, 0, 0, 0);
    let mut kept_layers: std::collections::BTreeMap<String, usize> = Default::default();
    for e in world.plan.entries.iter().filter(|e| e.highway == CLASS) {
        entries += 1;
        with_footway += usize::from(e.walks[0] > 0.0 || e.walks[1] > 0.0);
        let f = e.frame(e.length / 2.0, false);
        for lat in [0.0, e.half / 2.0, -e.half / 2.0] {
            let p = f.at(lat);
            points += 1;
            match ways.footway_beside(p[0], p[1]) {
                Some(q) => {
                    moved += 1;
                    // moved off this entry's own width altogether?
                    let (dx, dz) = (q[0] - f.x, q[1] - f.z);
                    moved_out += usize::from((dx * f.nx + dz * f.nz).abs() > e.half);
                }
                None => {
                    kept += 1;
                    *kept_layers.entry(world.paved_layer_at(p[0], p[1]).map(|l| format!("{l:?}")).unwrap_or_else(|| "none".into())).or_default() += 1;
                }
            }
        }
    }
    println!("city {} file {file}", eo_data::city::name());
    println!("{CLASS} entries {entries}; with a drawn footway on a side {with_footway}");
    println!(
        "points asked (mid-length: centreline and half way to each edge) {points}: the rule moves a walker off {moved} ({moved_out} of them to beyond the entry's own width) and leaves a walker where the simulation put it on {kept}"
    );
    println!("surface layer under the points it leaves: {kept_layers:?}");
    Ok(())
}
