//! A digest of this process's drawn street world, to prove that a change
//! leaves it as it was (or to say exactly what it changed): the loaded
//! contract (`contract::load`, the switch state of this process), the street
//! plan's counts, the street world's counts, and one SHA-256 over every
//! near, far and coarse tile mesh (positions, normals, colours, indices,
//! layers and kerb coordinates, little-endian, tiles in key order: the
//! digest is the SHA-256 of the per-tile SHA-256s in that order).
//!
//! It needs no cache: it builds the street world as eo-props' loader does
//! (the city's buildings for the building index, the elevation grid, no
//! shore rule), so it is a fixed reference between two builds, not the
//! frame eo-app draws. The props and agents digests are separate examples
//! (`eo-render --example props_digest`, `eo-agents --example agents_digest`):
//! this crate depends on neither.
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
//!   ./target/release/examples/street_digest
//!   EO_CITY=sydney ./target/release/examples/street_digest
//!   EO_CITY=sydney ./target/release/examples/street_digest --probe -135.9,218.7
//!
//! With `--probe x,z ...` it prints the drawn surface and the paved layer at
//! each point (game metres) after the plan's counts, and builds no mesh.

use eo_street::{BuildingIndex, StreetWorld, Terrain, TileMesh};
use std::collections::BTreeMap;
use std::sync::Arc;

fn main() -> anyhow::Result<()> {
    let paths = eo_data::DataPaths::discover()?;
    let city = eo_data::City::load(&paths)?;
    let grid = Arc::new(eo_data::ElevationGrid::load(&paths)?);
    let loaded = eo_structures::contract::load()?;
    println!("city {}", eo_data::city::name());
    println!("{}", eo_structures::contract::pedestrian_streets_line());
    println!("{}", eo_structures::contract::contract_float_parse_line());
    println!("option_tag {:?}", loaded.option_tag);
    println!("flush_highways {:?} stripped {}", loaded.flush_highways, loaded.flush_stripped);
    println!("appended {:?}", loaded.appended);
    let sc = &loaded.city;
    let mut classes: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for s in &sc.segments {
        let c = classes.entry(s.highway.as_str()).or_default();
        c.0 += 1;
        c.1 += usize::from(!s.separated);
    }
    println!("contract: {} segments, {} intersections", sc.segments.len(), sc.intersections.len());
    for (h, (n, at_grade)) in &classes {
        println!("  class {h}: {n} segments ({at_grade} at grade)");
    }
    let mut ids = Sha256::new();
    for s in &sc.segments {
        ids.update(s.id.as_bytes());
        ids.update(&[0]);
    }
    println!("contract segment ids sha256 {}", hex(&ids.finish()));

    let o = loaded.options;
    let plan = eo_street::plan::build_plan(&loaded.city, &o);
    let rings = city.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let lift = o.open_ground_lift;
    let w = StreetWorld::from_plan(o, loaded.city, plan, Terrain { grid, carpet_lift: lift }, BuildingIndex::new(rings));
    let lines: usize = w.lines.iter().map(Vec::len).sum();
    println!(
        "plan: {} runs, {} nodes ({} inferred, {} signalised, {} earn paint), {} corner paths, {} paint lines, {} tiles",
        w.plan.entries.len(),
        w.plan.nodes.len(),
        w.plan.nodes.iter().filter(|n| n.inferred).count(),
        w.plan.nodes.iter().filter(|n| n.signal.is_some()).count(),
        w.plan.nodes.iter().filter(|n| n.earns_paint).count(),
        w.plan.nodes.iter().map(|n| n.paths.len()).sum::<usize>(),
        lines,
        w.tiles.len()
    );
    let mut plan_h = Sha256::new();
    for e in &w.plan.entries {
        plan_h.update(&e.half.to_le_bytes());
        for v in e.walks {
            plan_h.update(&v.to_le_bytes());
        }
        for p in &e.points {
            plan_h.update(&p[0].to_le_bytes());
            plan_h.update(&p[1].to_le_bytes());
        }
    }
    for n in &w.plan.nodes {
        plan_h.update(&n.position[0].to_le_bytes());
        plan_h.update(&n.position[1].to_le_bytes());
        plan_h.update(&(n.approaches.len() as u32).to_le_bytes());
        plan_h.update(&[u8::from(n.earns_paint), u8::from(n.signal.is_some())]);
    }
    println!("plan sha256 {}", hex(&plan_h.finish()));

    // `-- --probe x,z [x,z ...]`: the drawn surface and paved layer at each point, and no meshes.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args.iter().position(|a| a == "--probe") {
        for a in &args[i + 1..] {
            let v: Vec<f64> = a.split(',').map(|t| t.trim().parse()).collect::<Result<_, _>>()?;
            anyhow::ensure!(v.len() == 2, "--probe takes x,z pairs: {a}");
            println!("probe ({}, {}): surface {:.3} m, paved layer {:?}", v[0], v[1], w.surface_at(v[0], v[1], None), w.paved_layer_at(v[0], v[1]));
        }
        return Ok(());
    }

    let keys = w.tile_keys();
    let levels: [(&str, fn(&StreetWorld, (i32, i32)) -> TileMesh); 3] = [("near", |w, k| w.tile_mesh(k)), ("far", |w, k| w.far_tile_mesh(k)), ("coarse", |w, k| w.coarse_tile_mesh(k))];
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let mut all = Sha256::new();
    for (name, f) in levels {
        // (digest, triangles, triangles by layer) per tile, in key order.
        let per: Vec<([u8; 32], usize, [usize; 7])> = std::thread::scope(|s| {
            let chunk = keys.len().div_ceil(threads).max(1);
            let hs: Vec<_> = keys.chunks(chunk).map(|ks| s.spawn(|| ks.iter().map(|k| tile_digest(&f(&w, *k))).collect::<Vec<_>>())).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let mut lh = Sha256::new();
        let mut tris = 0;
        let mut by_layer = [0usize; 7];
        for (d, t, l) in &per {
            lh.update(d);
            tris += t;
            for i in 0..7 {
                by_layer[i] += l[i];
            }
        }
        let d = lh.finish();
        all.update(&d);
        println!("mesh {name}: {} tiles, {tris} triangles, by layer [carriageway, curb face, curb top, sidewalk, ramp, verge, marking] {by_layer:?}, sha256 {}", keys.len(), hex(&d));
    }
    println!("mesh all levels sha256 {}", hex(&all.finish()));
    Ok(())
}

fn tile_digest(m: &TileMesh) -> ([u8; 32], usize, [usize; 7]) {
    let mut h = Sha256::new();
    for p in &m.positions {
        for v in p {
            h.update(&v.to_le_bytes());
        }
    }
    for p in &m.normals {
        for v in p {
            h.update(&v.to_le_bytes());
        }
    }
    for c in &m.colors {
        h.update(&c.to_le_bytes());
    }
    for i in &m.indices {
        h.update(&i.to_le_bytes());
    }
    let mut by_layer = [0usize; 7];
    for l in &m.layers {
        h.update(&[*l as u8]);
        by_layer[(*l as usize).min(6)] += 1;
    }
    for k in &m.kerb {
        h.update(&k.to_le_bytes());
    }
    (h.finish(), m.triangles(), by_layer)
}

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 (FIPS 180-4), here because this crate depends on no hash crate.
struct Sha256 {
    h: [u32; 8],
    buf: Vec<u8>,
    len: u64,
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
    0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    fn new() -> Self {
        Self { h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19], buf: Vec::with_capacity(64), len: 0 }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.len += data.len() as u64;
        if !self.buf.is_empty() {
            let take = (64 - self.buf.len()).min(data.len());
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buf.len() == 64 {
                let b: [u8; 64] = self.buf[..].try_into().unwrap();
                self.block(&b);
                self.buf.clear();
            }
        }
        while data.len() >= 64 {
            self.block(data[..64].try_into().unwrap());
            data = &data[64..];
        }
        self.buf.extend_from_slice(data);
    }

    fn block(&mut self, b: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = self.h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            self.h[i] = self.h[i].wrapping_add(v[i]);
        }
    }

    fn finish(mut self) -> [u8; 32] {
        let bits = self.len.wrapping_mul(8);
        let mut pad = vec![0x80u8];
        while (self.buf.len() + pad.len()) % 64 != 56 {
            pad.push(0);
        }
        pad.extend_from_slice(&bits.to_be_bytes());
        let len = self.len;
        self.update(&pad);
        self.len = len;
        let mut out = [0u8; 32];
        for (i, v) in self.h.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sha256_of_known_strings() {
        let h = |s: &[u8]| {
            let mut d = super::Sha256::new();
            d.update(s);
            super::hex(&d.finish())
        };
        assert_eq!(h(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(h(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(h(&[b'a'; 1000]), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }
}
