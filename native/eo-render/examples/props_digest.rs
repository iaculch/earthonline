//! A digest of what the props place on this process's street world, to
//! prove that a change leaves it as it was (or to say what it changed):
//! every street tile planned (`PropsWorld::plan_tile`: signal heads and
//! poles, furniture, tactile pads, trees, signs, parking stalls' cars and
//! the district lights) and its overhead (`overhead::plan_tile`: poles,
//! wires, cabinets, sign assemblies, corner signs, lanterns), counted by
//! kind and hashed with positions quantised to the millimetre, tiles in key
//! order; and the kerb rules' counts (`parking_rules::KerbRules::build`:
//! lot frontages carried, crossovers, stalls).
//!
//! It needs no cache: the world is eo-props' loader's (`load_world`, the
//! contract of `eo_structures::contract::load` under this process's
//! switches). Companion of `eo-structures --example street_digest`.
//!
//! It lives in eo-render, which depends on eo-props, and not in eo-props:
//! an eo-props example is built with eo-props' dev-dependencies, which turn
//! serde_json's `float_roundtrip` on, so it would not parse the contract as
//! the game does.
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
//!   ./target/release/examples/props_digest
//!   EO_CITY=sydney ./target/release/examples/props_digest

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

fn q(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

fn put3(h: &mut Sha256, p: [f64; 3]) {
    for v in p {
        h.update(q(v).to_le_bytes());
    }
}

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() -> anyhow::Result<()> {
    let paths = eo_data::DataPaths::discover()?;
    let w = std::sync::Arc::new(eo_props::load_world(&paths)?);
    println!("city {}", eo_data::city::name());
    println!("{}", eo_structures::contract::pedestrian_streets_line());
    println!("{}", eo_structures::contract::contract_float_parse_line());
    let keys = w.tile_keys();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let chunk = keys.len().div_ceil(threads).max(1);
    // per tile, in key order: (digest of the placement, digest of the overhead, counts).
    let per: Vec<([u8; 32], [u8; 32], BTreeMap<String, usize>)> = std::thread::scope(|s| {
        let hs: Vec<_> = keys
            .chunks(chunk)
            .map(|ks| {
                let w = w.clone();
                s.spawn(move || {
                    ks.iter()
                        .map(|&k| {
                            let mut n: BTreeMap<String, usize> = BTreeMap::new();
                            let t = w.plan_tile(k);
                            let mut h = Sha256::new();
                            for p in &t.props {
                                *n.entry(format!("prop {:?}", p.model)).or_default() += 1;
                                h.update([p.model as u8]);
                                put3(&mut h, p.pos);
                                h.update(q(p.yaw).to_le_bytes());
                                for v in p.scale {
                                    h.update(q(v as f64).to_le_bytes());
                                }
                                h.update(p.variant.to_le_bytes());
                            }
                            for c in &t.parked {
                                *n.entry("parked car".into()).or_default() += 1;
                                h.update(c.spec.as_bytes());
                                put3(&mut h, c.pos);
                                h.update(q(c.yaw).to_le_bytes());
                                h.update(c.paint.to_le_bytes());
                                h.update(c.entry.to_le_bytes());
                                h.update([c.side as u8]);
                                h.update(q(c.station).to_le_bytes());
                            }
                            for l in &t.lights {
                                *n.entry("lamp light".into()).or_default() += 1;
                                put3(&mut h, l.pos);
                                put3(&mut h, l.base);
                            }
                            let o = eo_props::overhead::plan_tile(&w, k);
                            let mut g = Sha256::new();
                            *n.entry("overhead pole".into()).or_default() += o.poles.len();
                            *n.entry("overhead wire".into()).or_default() += o.wires.len();
                            *n.entry("overhead cabinet".into()).or_default() += o.cabinets.len();
                            *n.entry("overhead sign assembly".into()).or_default() += o.signs.len();
                            *n.entry("overhead corner sign".into()).or_default() += o.corner_signs.len();
                            *n.entry("overhead lantern".into()).or_default() += o.lanterns.len();
                            for p in &o.poles {
                                put3(&mut g, p.pos);
                            }
                            for wire in &o.wires {
                                g.update((wire.points.len() as u32).to_le_bytes());
                                for p in &wire.points {
                                    put3(&mut g, [p[0] as f64, p[1] as f64, p[2] as f64]);
                                }
                            }
                            for c in &o.cabinets {
                                put3(&mut g, c.pos);
                            }
                            for c in &o.signs {
                                put3(&mut g, c.pos);
                            }
                            for c in &o.corner_signs {
                                put3(&mut g, c.pos);
                            }
                            for c in &o.lanterns {
                                put3(&mut g, c.pos);
                            }
                            (h.finalize().into(), g.finalize().into(), n)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let mut placed = Sha256::new();
    let mut overhead = Sha256::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (a, b, n) in &per {
        placed.update(a);
        overhead.update(b);
        for (k, v) in n {
            *counts.entry(k.clone()).or_default() += v;
        }
    }
    println!("props: {} tiles planned", keys.len());
    for (k, v) in &counts {
        println!("  {k}: {v}");
    }
    println!("props placement sha256 {}", hex(&placed.finalize()));
    println!("props overhead sha256 {}", hex(&overhead.finalize()));
    let rules = eo_props::parking_rules::KerbRules::build(&w)?;
    let mut rh = Sha256::new();
    for (k, v) in &rules.stats {
        println!("  kerb rules {k}: {v}");
        rh.update(k.as_bytes());
        rh.update((*v as u64).to_le_bytes());
    }
    for v in &rules.running_half {
        rh.update(q(*v).to_le_bytes());
    }
    println!("props kerb rules sha256 {}", hex(&rh.finalize()));
    Ok(())
}
