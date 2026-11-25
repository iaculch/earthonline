//! Where the simulation's lanes, junctions and walkers are against a drawn
//! street world, for this process's city and a contract file:
//!
//!   cargo run --release -p eo-agents --example street_traffic_probe -- <contract.json.gz> [x z radius]
//!   EO_CITY=sydney cargo run --release -p eo-agents --example street_traffic_probe -- ../public/data/sydney/sydney-street-city.json.gz
//!
//! The counts of `tests/street_traffic/mod.rs` (the Sydney test asserts them
//! on the walk corridor): lane points outside their way's drawn carriageway
//! and on the wrong side of the contract's lane layout, signalised plan
//! nodes without a controller of the simulation, and walker points the
//! feed's rule leaves on a drawn carriageway. With `x z radius` only points
//! within that distance count. A city on the exported contract keeps every
//! way's traffic; a city file's undrawn ways are left out as the game does.
//! It prints counts; it draws nothing and says nothing about how a street
//! looks.

#[path = "../tests/street_traffic/mod.rs"]
mod street_traffic;

use eo_street::StreetWorld;
use std::path::Path;
use std::sync::Arc;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = args.first().ok_or_else(|| anyhow::anyhow!("usage: street_traffic_probe <contract.json.gz> [x z radius]"))?;
    let disc: Option<[f64; 3]> = if args.len() >= 4 { Some([args[1].parse()?, args[2].parse()?, args[3].parse()?]) } else { None };
    let paths = eo_data::DataPaths::discover()?;
    let eo_structures::contract::Loaded { options: o, city: sc, .. } = eo_structures::contract::load_file(Path::new(file), &[])?;
    let c = eo_data::City::load(&paths)?;
    let grid = Arc::new(eo_data::ElevationGrid::load(&paths)?);
    let rings = c.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    let world = StreetWorld::build(o, sc, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings));
    let mut sim = eo_sim::native::load(&paths)?;
    sim.without_unbuilt_structures(&paths.city);
    if paths.city.street_contract() != Some(eo_data::city::StreetContract::Exported) {
        sim.without_undrawn_ways(Some(&eo_data::street_contract::drawn_way_ids_in(Path::new(file))?));
    }
    let r = street_traffic::measure(&world, &sim, |p| disc.is_none_or(|d| (p[0] - d[0]).hypot(p[1] - d[1]) <= d[2]));
    street_traffic::say(&format!("city {} file {file}{}", eo_data::city::name(), disc.map(|d| format!(" within {} m of ({}, {})", d[2], d[0], d[1])).unwrap_or_default()), &r);
    Ok(())
}
