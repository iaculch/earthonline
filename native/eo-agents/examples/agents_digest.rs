//! A digest of the agents' feed against this process's street world, to
//! prove that a change leaves it as it was (or to say what it changed): the
//! simulation's lanes and footways over every tile the loaded contract
//! touches, built as the game builds them (`NativeSource::load`, the unbuilt
//! structures and the undrawn ways left out: `without_undrawn_ways_of`),
//! and what the feed reads from the street world for them: each lane point
//! with the drawn surface under it, each footway point between its crossing
//! trims moved by the feed's rule (`feed::Carriageways::footway_beside`)
//! with the drawn surface and paved layer under it. Points are quantised to
//! the millimetre and hashed in the build's order.
//!
//! It needs no cache: the street world is built from `contract::load` (this
//! process's switches) as eo-props' loader builds it. Companion of
//! `eo-structures --example street_digest`.
//!
//! Build all three digests with ONE pinned command, from native/:
//!
//!   cargo build --release -p eo-app -p eo-structures -p eo-agents -p eo-render --examples
//!
//! That selection resolves every crate's features exactly as the game's
//! `cargo build --release` does (serde_json without `float_roundtrip`, with
//! `preserve_order`), so the contract is parsed as eo-app parses it. A crate
//! whose dev-dependencies turn `float_roundtrip` on (eo-props, eo-sim,
//! eo-landmarks, eo-water) must not be selected: building
//! `-p eo-props --examples` moves some parsed coordinates by an ulp and
//! with them San Francisco's plan digest (0a11cc1c... becomes 384964e4...). Each digest prints a `contract float
//! parse` line; a plan or mesh digest is only comparable with one whose
//! build printed the same line.
//!
//!   ./target/release/examples/agents_digest
//!   EO_CITY=sydney ./target/release/examples/agents_digest

use eo_street::StreetWorld;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::sync::Arc;

fn q(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() -> anyhow::Result<()> {
    let paths = eo_data::DataPaths::discover()?;
    let eo_structures::contract::Loaded { options: o, city: sc, .. } = eo_structures::contract::load()?;
    println!("city {}", eo_data::city::name());
    println!("{}", eo_structures::contract::pedestrian_streets_line());
    println!("{}", eo_structures::contract::contract_float_parse_line());
    let c = eo_data::City::load(&paths)?;
    let grid = Arc::new(eo_data::ElevationGrid::load(&paths)?);
    let rings = c.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    let world = StreetWorld::build(o, sc, eo_street::Terrain { grid, carpet_lift: lift }, eo_street::BuildingIndex::new(rings));
    let mut sim = eo_sim::native::load(&paths)?;
    sim.without_unbuilt_structures(&paths.city);
    let undrawn = sim.without_undrawn_ways_of(&paths, true)?;
    println!("undrawn ways left out: {undrawn:?}");
    let tiles: BTreeSet<(i32, i32)> = world.city.segments.iter().flat_map(|s| s.points.iter()).map(|p| eo_sim::TileKey::of(p[0], p[1])).map(|t| (t.x, t.z)).collect();
    let tiles: Vec<eo_sim::TileKey> = tiles.into_iter().map(|(x, z)| eo_sim::TileKey { x, z }).collect();
    let build = sim.build(&tiles);

    let mut lanes = Sha256::new();
    let mut lane_points = 0usize;
    for lane in &build.lanes {
        lanes.update(lane.key.as_bytes());
        lanes.update((lane.points.len() as u32).to_le_bytes());
        for p in &lane.points {
            lane_points += 1;
            lanes.update(q(p[0]).to_le_bytes());
            lanes.update(q(p[1]).to_le_bytes());
            lanes.update(q(world.surface_at(p[0], p[1], None)).to_le_bytes());
        }
    }
    let rule = eo_agents::feed::Carriageways::build(&world);
    let mut walkers = Sha256::new();
    let (mut walker_points, mut moved, mut on_carriageway) = (0usize, 0usize, 0usize);
    for f in &build.footways {
        walkers.update(f.segment.as_bytes());
        walkers.update(f.highway.as_bytes());
        let len: f64 = f.points.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        let mut s = 0.0;
        for w in f.points.windows(2) {
            let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            let mid = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
            let at = s + l / 2.0;
            s += l;
            if at < f.ends[0].crossing_arc || at > len - f.ends[1].crossing_arc {
                continue;
            }
            walker_points += 1;
            let p = match rule.footway_beside(mid[0], mid[1]) {
                Some(p) => {
                    moved += 1;
                    p
                }
                None => mid,
            };
            let layer = world.paved_layer_at(p[0], p[1]);
            on_carriageway += usize::from(layer == Some(eo_street::Layer::Carriageway));
            walkers.update(q(p[0]).to_le_bytes());
            walkers.update(q(p[1]).to_le_bytes());
            walkers.update(q(world.surface_at(p[0], p[1], None)).to_le_bytes());
            walkers.update([layer.map(|l| l as u8).unwrap_or(255)]);
        }
    }
    println!("agents: {} tiles, {} lanes ({lane_points} points), {} junctions, {} footways ({walker_points} walker points, {moved} moved by the feed's rule, {on_carriageway} on a drawn carriageway)", tiles.len(), build.lanes.len(), build.junctions.len(), build.footways.len());
    println!("agents lane points sha256 {}", hex(&lanes.finalize()));
    println!("agents walker points sha256 {}", hex(&walkers.finalize()));
    Ok(())
}
