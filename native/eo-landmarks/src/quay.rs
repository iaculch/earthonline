//! The quay edge of a city's landmarks file (`city_set.rs` `Quay`) and
//! nothing else: Sydney's at Circular Quay and Sydney Cove, behind
//! `--city-landmarks` (`--no-quay-edge` leaves it out). It reads the file
//! alone, never the San Francisco shore design (`landmarks-js.json`
//! `shore`) nor any shore value of its own.
//!
//! What is drawn, and from which figure:
//!
//! * the wall: along each selected piece of the file's shore edges (two
//!   consecutive points `[x, z, crest, foot]`) a plain vertical face from
//!   the foot up to the crest, facing the water. The crest is the file's
//!   (the land cell's ground beside the edge), or the ground the caller
//!   hands in at the point itself where that is higher (the grid's
//!   interpolation between cells can stand over the nearest land cell
//!   there): the wall's top is never under the ground it meets. The foot is the file's (the
//!   water cell's seabed beside it) or `eo_water::shoreline::SEABED_Y`
//!   where that is lower (the ground carpet is pressed to it under open
//!   water), so no gap is left over the drawn seabed;
//! * the lip: on the wall's crest, a kerb of the table's kerb height
//!   ('curb-height-sf-standard', borrowed under the blanket deviation),
//!   drawn on both sides; no width (no table entry gives a lip one);
//! * the piers: each pier outline of the file with a deck height (the crest
//!   of the shore edge it touches, the builder's rule) as a solid prism
//!   from the seabed (`SEABED_Y`, or the ground under its vertices where
//!   that is lower) up to its deck, capped flat (earcut of the outline).
//!   A floating pier (`floating=yes` in the extract) is drawn the same way
//!   at the same level and counted as such: it is not a pontoon on the
//!   water here.
//!
//! The selection of a piece, by a stated rule: the ground the caller hands
//! in is read at the piece's middle one grid cell to either side across it
//! (the cell is the elevation grid's own, handed in). A piece is walled
//! when one side is above sea level (`eo_water::shoreline::SEA_LEVEL_Y`)
//! and the other below it; the wall faces the lower side. Left out and
//! counted: land on both sides, water on both sides, a side off the grid,
//! a crest not above sea level, a crest not above its foot, a piece of no
//! length. Left out and counted among the piers: a pier the builder left
//! out (its `leftOut`: no deck height), a pier line (no outline, no width
//! tag), a deck not above sea level, and an outline earcut cannot fill to
//! its own area (it crosses itself).
//!
//! The collision world (`city_set::quay_parts`): each pier's top as a
//! floor to walk on, its sides as walls; the wall face and the lip as
//! walls. No terrain press: the ground's seaward slope stays as it was.
//!
//! What IS typed here, each a named constant that
//! `tests/city_bridge_source.rs` lists and holds the file to: `CM`, a
//! centimetre (an outline's earcut must fill its area to a square
//! centimetre; the precision the file's plan figures are written to), and
//! `MS_A_SECOND`, a unit. The colours are typed too, as hex: no cleared
//! source gives a stone or a deck tone, and they are neutral greys, not a
//! record of the real ones.

use crate::city_set::{Quay, QuayPier};
use crate::geometry::{MeshArrays, Rgb, V3, pairs, signed_area, srgb_hex};
use crate::set::{Draw, Landmark, Role, far_material, merge};
use anyhow::Result;
use eo_water::shoreline::{SEA_LEVEL_Y, SEABED_Y};
use std::collections::BTreeMap;

#[allow(clippy::unnecessary_cast)]
const ZERO: f64 = 0 as f64;
#[allow(clippy::unnecessary_cast)]
const ONE: f64 = 1 as f64;
#[allow(clippy::unnecessary_cast)]
const TWO: f64 = 2 as f64;
/// TYPED RULE. A centimetre: the file's plan figures are written to it.
#[allow(clippy::unnecessary_cast)]
const CM: f64 = ONE / (100 as f64);
/// A unit: milliseconds in a second (the build time).
#[allow(clippy::unnecessary_cast)]
const MS_A_SECOND: f64 = 1000 as f64;

type P2 = [f64; 2];

/// The table value the quay reads beside the file's own figures.
#[derive(Clone, Copy, Debug)]
pub struct QuayStandards {
    /// 'curb-height-sf-standard': the lip on the wall's crest.
    pub kerb: f64,
}

impl QuayStandards {
    pub fn load(ca: &eo_data::CaStandards) -> Result<Self> {
        Ok(Self { kerb: ca.metric("curb-height-sf-standard")? })
    }
}

/// One walled piece of a shore edge.
#[derive(Clone, Debug, PartialEq)]
pub struct WallPiece {
    /// The edge (index in the file's `edges`) and the piece's first point in it.
    pub edge: usize,
    pub at: usize,
    pub a: P2,
    pub b: P2,
    pub crest: [f64; 2],
    pub foot: [f64; 2],
    /// The unit normal across the piece toward the water.
    pub seaward: P2,
}

/// One pier as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct PierDeck {
    pub osm: String,
    pub name: String,
    pub floating: Option<bool>,
    pub ring: Vec<P2>,
    pub tris: Vec<[P2; 3]>,
    pub deck: f64,
    pub bottom: f64,
}

/// What a pier of the file becomes, or the reason it is not drawn.
#[derive(Clone, Debug)]
pub enum Pier {
    Drawn(PierDeck),
    LeftOut(String),
}

/// What the generator found, for the log line and the landmark's stats.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Report {
    pub edges: usize,
    pub pieces: usize,
    pub walled: usize,
    pub walled_m: f64,
    /// Pieces left out, by reason.
    pub pieces_left_out: BTreeMap<String, usize>,
    pub piers: usize,
    pub piers_drawn: usize,
    /// Drawn piers by their floating tag (`yes`, `no`, `untagged or unmatched`).
    pub piers_drawn_by_floating: BTreeMap<String, usize>,
    /// Every pier of the file by its floating tag.
    pub piers_by_floating: BTreeMap<String, usize>,
    /// Piers left out, by reason.
    pub piers_left_out: BTreeMap<String, usize>,
    /// Pier lines of the file (no outline): left out, all of them.
    pub pier_lines: usize,
    pub lowest_foot: f64,
    pub highest_crest: f64,
    /// Wall points whose crest is the ground at the point, over the file's crest, and the most it is over.
    pub crests_raised: usize,
    pub most_raised: f64,
    pub near_triangles: usize,
    pub far_triangles: usize,
}

impl Report {
    pub fn line(&self) -> String {
        let list = |m: &BTreeMap<String, usize>| if m.is_empty() { "none".to_string() } else { m.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ") };
        format!(
            "wall on {} of {} pieces of {} shore edges ({:.1} m; feet down to {:.2} m, crests up to {:.2} m; {} wall points raised to the ground at the point, by up to {:.2} m), {} left out ({}); {} of {} piers drawn as decks (floating {}), {} left out ({}); {} pier lines left out (no outline); a kerb lip on the crest; no terrain press; near {} / far {} triangles",
            self.walled,
            self.pieces,
            self.edges,
            self.walled_m,
            self.lowest_foot,
            self.highest_crest,
            self.crests_raised,
            self.most_raised,
            self.pieces - self.walled,
            list(&self.pieces_left_out),
            self.piers_drawn,
            self.piers,
            list(&self.piers_drawn_by_floating),
            self.piers - self.piers_drawn - self.pier_lines,
            list(&self.piers_left_out),
            self.pier_lines,
            self.near_triangles,
            self.far_triangles
        )
    }
}

fn floating_words(f: Option<bool>) -> String {
    match f {
        Some(true) => "yes".into(),
        Some(false) => "no".into(),
        None => "untagged or unmatched".into(),
    }
}

/// The pieces of the file's shore edges, each walled or left out with its reason, on the
/// ground `ground` read one grid cell (`cell`) to either side of its middle.
pub fn pieces(q: &Quay, ground: &dyn Fn(f64, f64) -> Option<f64>, cell: f64) -> Vec<Result<WallPiece, String>> {
    let mut out = vec![];
    for (ei, e) in q.edges.iter().enumerate() {
        for (i, w) in e.points.windows(2).enumerate() {
            let (a, b) = ([w[0][0], w[0][1]], [w[1][0], w[1][1]]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0].hypot(d[1]);
            if !(l > ZERO) {
                out.push(Err("a piece of no length".into()));
                continue;
            }
            let n = [d[1] / l, -d[0] / l];
            let mid = [(a[0] + b[0]) / TWO, (a[1] + b[1]) / TWO];
            let side = |k: f64| ground(mid[0] + n[0] * cell * k, mid[1] + n[1] * cell * k);
            let (Some(left), Some(right)) = (side(ONE), side(-ONE)) else {
                out.push(Err("a side off the ground grid".into()));
                continue;
            };
            let piece = match (left > SEA_LEVEL_Y, right > SEA_LEVEL_Y) {
                (true, true) => Err("land on both sides".into()),
                (false, false) => Err("water on both sides".into()),
                (land_left, _) => {
                    let seaward = if land_left { [-n[0], -n[1]] } else { n };
                    // the file's crest, or the ground at the point where that is higher (never under the ground it meets).
                    let crest = [w[0][2].max(ground(a[0], a[1]).unwrap_or(w[0][2])), w[1][2].max(ground(b[0], b[1]).unwrap_or(w[1][2]))];
                    let foot = [w[0][3].min(SEABED_Y), w[1][3].min(SEABED_Y)];
                    if crest.iter().any(|c| *c <= SEA_LEVEL_Y) {
                        Err("a crest not above sea level".into())
                    } else if crest[0] <= foot[0] || crest[1] <= foot[1] {
                        Err("a crest not above its foot".into())
                    } else {
                        Ok(WallPiece { edge: ei, at: i, a, b, crest, foot, seaward })
                    }
                }
            };
            out.push(piece);
        }
    }
    out
}

/// Earcut of a plan ring as plan triangles, each with its face normal up.
fn triangulate(ring: &[P2]) -> Vec<[P2; 3]> {
    crate::shells::triangulate(ring)
}

fn tri_area(t: &[P2; 3]) -> f64 {
    ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])).abs() / TWO
}

/// What a pier of the file becomes on the ground `ground`.
pub fn pier_of(p: &QuayPier, ground: &dyn Fn(f64, f64) -> Option<f64>) -> Pier {
    if !p.area {
        return Pier::LeftOut("a pier line (no outline)".into());
    }
    if let Some(why) = &p.left_out {
        return Pier::LeftOut(format!("the builder's: {why}"));
    }
    let Some(deck) = p.deck else {
        return Pier::LeftOut("no deck height in the file".into());
    };
    if deck <= SEA_LEVEL_Y {
        return Pier::LeftOut("a deck not above sea level".into());
    }
    let ring = pairs(&p.points);
    let tris = triangulate(&ring);
    let filled: f64 = tris.iter().map(tri_area).sum();
    if ring.len() < usize::from(3u8) || (filled - signed_area(&ring).abs()).abs() > CM * CM {
        return Pier::LeftOut("an outline earcut cannot fill to its own area (it crosses itself)".into());
    }
    let bottom = ring.iter().filter_map(|v| ground(v[0], v[1])).fold(SEABED_Y, f64::min);
    Pier::Drawn(PierDeck { osm: p.osm.clone(), name: p.name.clone(), floating: p.floating, ring, tris, deck, bottom })
}

fn at_y(p: P2, y: f64) -> V3 {
    [p[0], y, p[1]]
}

/// The wall face of a piece into `m`, facing the water.
fn wall(m: &mut MeshArrays, w: &WallPiece, colour: Rgb) {
    // quad a-b-c-d counter-clockwise seen from outside: from the water, b is left of a when
    // the seaward normal is to the right of a->b; pick the order whose normal points seaward.
    let d = [w.b[0] - w.a[0], w.b[1] - w.a[1]];
    let right = [-d[1], d[0]];
    let (p, q, cp, cq, fp, fq) = if right[0] * w.seaward[0] + right[1] * w.seaward[1] > ZERO { (w.a, w.b, w.crest[0], w.crest[1], w.foot[0], w.foot[1]) } else { (w.b, w.a, w.crest[1], w.crest[0], w.foot[1], w.foot[0]) };
    m.quad(at_y(p, fp), at_y(q, fq), at_y(q, cq), at_y(p, cp), colour);
}

/// The lip on a piece's crest into `m`: the same face from the crest up a kerb, both sides.
fn lip(m: &mut MeshArrays, w: &WallPiece, kerb: f64, colour: Rgb) {
    let (a, b) = (at_y(w.a, w.crest[0]), at_y(w.b, w.crest[1]));
    let (au, bu) = (at_y(w.a, w.crest[0] + kerb), at_y(w.b, w.crest[1] + kerb));
    m.quad(a, b, bu, au, colour);
    m.quad(b, a, au, bu, colour);
}

/// A pier's prism into `m`: its sides from the bottom to the deck, its flat top; `top` and
/// `sides` choose which.
fn pier_mesh(m: &mut MeshArrays, p: &PierDeck, colour: Rgb, top: bool, sides: bool) {
    if sides {
        let pts = crate::geometry::orient_ring(&p.ring);
        for e in 0..pts.len() {
            let (a, b) = (pts[e], pts[(e + 1) % pts.len()]);
            m.quad(at_y(a, p.bottom), at_y(b, p.bottom), at_y(b, p.deck), at_y(a, p.deck), colour);
        }
    }
    if top {
        for t in &p.tris {
            m.tri(at_y(t[0], p.deck), at_y(t[1], p.deck), at_y(t[2], p.deck), colour);
        }
    }
}

/// Everything the generator builds from the file: the walled pieces, the piers as drawn and
/// the report.
pub fn plan(q: &Quay, ground: &dyn Fn(f64, f64) -> Option<f64>, cell: f64) -> (Vec<WallPiece>, Vec<PierDeck>, Report) {
    let mut report = Report { edges: q.edges.len(), lowest_foot: f64::INFINITY, highest_crest: f64::NEG_INFINITY, ..Default::default() };
    let mut walls = vec![];
    for p in pieces(q, ground, cell) {
        report.pieces += 1;
        match p {
            Ok(w) => {
                report.walled += 1;
                for k in 0..2 {
                    let file = q.edges[w.edge].points[w.at + k][2];
                    if w.crest[k] > file {
                        report.crests_raised += 1;
                        report.most_raised = report.most_raised.max(w.crest[k] - file);
                    }
                }
                report.walled_m += (w.b[0] - w.a[0]).hypot(w.b[1] - w.a[1]);
                report.lowest_foot = report.lowest_foot.min(w.foot[0].min(w.foot[1]));
                report.highest_crest = report.highest_crest.max(w.crest[0].max(w.crest[1]));
                walls.push(w);
            }
            Err(why) => *report.pieces_left_out.entry(why).or_default() += 1,
        }
    }
    let mut piers = vec![];
    for p in &q.piers {
        report.piers += 1;
        *report.piers_by_floating.entry(floating_words(p.floating)).or_default() += 1;
        if !p.area {
            report.pier_lines += 1;
            continue;
        }
        match pier_of(p, ground) {
            Pier::Drawn(d) => {
                report.piers_drawn += 1;
                *report.piers_drawn_by_floating.entry(floating_words(d.floating)).or_default() += 1;
                piers.push(d);
            }
            Pier::LeftOut(why) => *report.piers_left_out.entry(why).or_default() += 1,
        }
    }
    if walls.is_empty() {
        report.lowest_foot = ZERO;
        report.highest_crest = ZERO;
    }
    (walls, piers, report)
}

/// The near meshes (wall, lip, piers), the far mesh and the report.
pub fn meshes(q: &Quay, ground: &dyn Fn(f64, f64) -> Option<f64>, cell: f64, table: &QuayStandards) -> ([MeshArrays; 3], MeshArrays, Report) {
    let stone = srgb_hex(0x85837d);
    let deck = srgb_hex(0x6f6a62);
    let (walls, piers, mut report) = plan(q, ground, cell);
    let (mut near_wall, mut near_lip, mut near_piers, mut far) = (MeshArrays::new("quay-wall"), MeshArrays::new("quay-lip"), MeshArrays::new("quay-piers"), MeshArrays::new("far"));
    for w in &walls {
        wall(&mut near_wall, w, stone);
        lip(&mut near_lip, w, table.kerb, stone);
        wall(&mut far, w, stone);
    }
    for p in &piers {
        pier_mesh(&mut near_piers, p, deck, true, true);
        pier_mesh(&mut far, p, deck, true, true);
    }
    report.near_triangles = near_wall.triangles() + near_lip.triangles() + near_piers.triangles();
    report.far_triangles = far.triangles();
    ([near_wall, near_lip, near_piers], far, report)
}

/// The landmark's id: the box's name in lower case, its spaces as hyphens.
pub fn id_of(q: &Quay) -> String {
    q.r#box.name.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

/// The quay edge as a landmark: its wall, lip and piers near, one far draw, no light and no
/// collider box (its collision is [`floor`]).
pub fn landmark(q: &Quay, ground: &dyn Fn(f64, f64) -> Option<f64>, cell: f64, table: &QuayStandards) -> Result<(Landmark, Report)> {
    let t0 = std::time::Instant::now();
    let ([near_wall, near_lip, near_piers], far, report) = meshes(q, ground, cell, table);
    if near_wall.triangles() + near_piers.triangles() == 0 {
        anyhow::bail!("{}: no wall piece and no pier of the landmarks file is built", q.r#box.name);
    }
    let frozen = |m: &MeshArrays, name: &str| merge(name, &[&m.freeze()]);
    let plain = far_material();
    let stone = crate::data::Material { surface: Some("concrete".into()), ..far_material() };
    let draws = vec![
        Draw { key: "quay-wall".into(), role: Role::Near, material: stone.clone(), mesh: frozen(&near_wall, "quay-wall") },
        Draw { key: "quay-lip".into(), role: Role::Near, material: stone.clone(), mesh: frozen(&near_lip, "quay-lip") },
        Draw { key: "quay-piers".into(), role: Role::Near, material: stone, mesh: frozen(&near_piers, "quay-piers") },
        Draw { key: "far".into(), role: Role::Far, material: plain, mesh: frozen(&far, "far") },
    ];
    let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
    for d in draws.iter().filter(|d| d.role == Role::Near) {
        for p in d.mesh.positions.chunks_exact(3) {
            for k in 0..3 {
                mn[k] = mn[k].min(p[k]);
                mx[k] = mx[k].max(p[k]);
            }
        }
    }
    let b = &q.r#box;
    let landmark = Landmark {
        id: id_of(q),
        name: b.name.clone(),
        version: crate::city_set::VERSION.into(),
        anchor: [(b.min_x + b.max_x) / TWO, (b.min_z + b.max_z) / TWO],
        box_min: mn,
        box_max: mx,
        draws,
        colliders: vec![],
        stats: serde_json::to_value(&report)?,
        build_ms: t0.elapsed().as_secs_f64() * MS_A_SECOND,
    };
    Ok((landmark, report))
}

/// One part of the collision world: a floor to walk on and walls.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub name: String,
    pub walk: Vec<[V3; 3]>,
    pub barrier: Vec<[V3; 3]>,
}

fn triangles(m: &MeshArrays) -> Vec<[V3; 3]> {
    let at = |i: u32| -> V3 {
        let p = &m.positions[i as usize * usize::from(3u8)..][..usize::from(3u8)];
        [p[0], p[1], p[2]]
    };
    m.indices.chunks_exact(usize::from(3u8)).map(|t| [at(t[0]), at(t[1]), at(t[2])]).collect()
}

/// The quay as the collision world takes it, from the same pieces and piers it is drawn
/// with: the wall face and its lip as one wall part, and each pier's top as a floor and its
/// sides as walls.
pub fn floor(q: &Quay, ground: &dyn Fn(f64, f64) -> Option<f64>, cell: f64, table: &QuayStandards) -> Vec<Part> {
    let (walls, piers, _) = plan(q, ground, cell);
    let colour = srgb_hex(0x85837d);
    let mut out = vec![];
    let mut face = MeshArrays::new("quay-wall");
    for w in &walls {
        wall(&mut face, w, colour);
        lip(&mut face, w, table.kerb, colour);
    }
    if face.triangles() > 0 {
        out.push(Part { name: format!("quay:wall:{}", id_of(q)), walk: vec![], barrier: triangles(&face) });
    }
    for p in &piers {
        let (mut top, mut sides) = (MeshArrays::new("pier-top"), MeshArrays::new("pier-sides"));
        pier_mesh(&mut top, p, colour, true, false);
        pier_mesh(&mut sides, p, colour, false, true);
        out.push(Part { name: format!("quay:pier:{}", p.osm), walk: triangles(&top), barrier: triangles(&sides) });
    }
    out
}
