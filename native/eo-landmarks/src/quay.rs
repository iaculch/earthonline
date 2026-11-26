//! The quay edge of a city's landmarks file (`city_set.rs` `Quay`) and
//! nothing else: Sydney's at Circular Quay and Sydney Cove, behind
//! `--city-landmarks` (`--no-quay-edge` leaves it out). It reads the file
//! alone, never the San Francisco shore design (`landmarks-js.json`
//! `shore`) nor any shore value of its own.
//!
//! What is drawn, and from which figure:
//!
//! * the wall: NOT BUILT. Its pieces are still selected (below) and
//!   reported, but no face, no lip and no collision part is made of them:
//!   the rule `WALL_HELD` (fix round of step s6, after review). Why: the
//!   pieces are selected on the elevation grid (`ElevationGrid::sample`),
//!   while the engine draws and collides another ground, the ground carpet
//!   (`eo_street::StreetWorld::carpet_y`, which `eo_player::StreetGround`
//!   collides with). Measured against that carpet (the review's check and
//!   `eo-app/tests/city_quay_walk_sydney_process.rs`), the crest stood
//!   more than the body's 0.3 m step over the walk 1 m landward on 309 of
//!   356 selected pieces (by up to 8.25 m) and the carpet 1 m landward was
//!   under sea level on 139 of them: a barrier over the walkway with water
//!   behind it. eo-landmarks cannot read that carpet (no eo-street
//!   dependency, and no Cargo change in this stage), so no piece can be
//!   checked against it here; the whole wall is held out rather than built
//!   wrong. What would let it be built is the owner's choice: (a) a terrain
//!   press for Sydney's shore under the opt-in, or (b) a crest read from
//!   the drawn carpet handed in by the caller. The selection and the
//!   crest and foot rules below stand for that later build:
//!   the crest is the file's
//!   (the land cell's ground beside the edge), or the ground the caller
//!   hands in at the point itself where that is higher; the foot is the
//!   file's (the water cell's seabed beside it) or
//!   `eo_water::shoreline::SEABED_Y` where that is lower; the lip would be
//!   a kerb of the table's kerb height ('curb-height-sf-standard', borrowed
//!   under the blanket deviation), reported, not drawn;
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
//! (the cell is the elevation grid's own, handed in). A piece is selected
//! when one side is above sea level (`eo_water::shoreline::SEA_LEVEL_Y`)
//! and the other below it; it would face the lower side. Left out and
//! counted: land on both sides, water on both sides, a side off the grid,
//! a crest not above sea level, a crest not above its foot, a piece of no
//! length. Every selected piece is then held (`WALL_HELD`). Left out and
//! counted among the piers: a pier the builder left
//! out (its `leftOut`: no deck height), a pier line (no outline, no width
//! tag), a deck not above sea level, and an outline earcut cannot fill to
//! its own area (it crosses itself).
//!
//! The collision world (`city_set::quay_parts`): each pier's top as a
//! floor to walk on, its sides as walls; nothing of the held wall. No
//! terrain press: the ground's seaward slope stays as it was.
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

/// STATED RULE (fix round of step s6, after review): the wall is held out,
/// none of it built, drawn or collided; why, in the module's doc. The words
/// go into the report and the log line.
pub const WALL_HELD: &str = "the wall held out, none built: its pieces are selected on the elevation grid, and the engine draws and collides the ground carpet, which this crate cannot read to check them against (owner choice: (a) a terrain press, or (b) a crest from the drawn carpet)";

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
    /// Pieces the selection rule selects (all held: [`WALL_HELD`]) and their length.
    pub walled: usize,
    pub walled_m: f64,
    /// Pieces built as a wall: none while [`WALL_HELD`] stands.
    pub wall_built: usize,
    /// Why the selected pieces are not built ([`WALL_HELD`]).
    pub wall_held: String,
    /// The table's kerb the lip would be ('curb-height-sf-standard'); not drawn, held with the wall.
    pub lip_kerb: f64,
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
            "{} of {} pieces of {} shore edges selected for a wall ({:.1} m; feet down to {:.2} m, crests up to {:.2} m; {} wall points raised to the ground at the point, by up to {:.2} m), {} left out ({}); {} built as a wall: {}, its kerb lip of {:.3} m with it; {} of {} piers drawn as decks (floating {}), {} left out ({}); {} pier lines left out (no outline); no terrain press; near {} / far {} triangles",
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
            self.wall_built,
            self.wall_held,
            self.lip_kerb,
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
    let mut report = Report { edges: q.edges.len(), wall_held: WALL_HELD.into(), lowest_foot: f64::INFINITY, highest_crest: f64::NEG_INFINITY, ..Default::default() };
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

/// The near mesh (the piers), the far mesh and the report; the selected wall pieces are
/// held ([`WALL_HELD`]): no face and no lip of them.
pub fn meshes(q: &Quay, ground: &dyn Fn(f64, f64) -> Option<f64>, cell: f64, table: &QuayStandards) -> (MeshArrays, MeshArrays, Report) {
    let deck = srgb_hex(0x6f6a62);
    let (_held, piers, mut report) = plan(q, ground, cell);
    report.lip_kerb = table.kerb;
    let (mut near_piers, mut far) = (MeshArrays::new("quay-piers"), MeshArrays::new("far"));
    for p in &piers {
        pier_mesh(&mut near_piers, p, deck, true, true);
        pier_mesh(&mut far, p, deck, true, true);
    }
    report.near_triangles = near_piers.triangles();
    report.far_triangles = far.triangles();
    (near_piers, far, report)
}

/// The landmark's id: the box's name in lower case, its spaces as hyphens.
pub fn id_of(q: &Quay) -> String {
    q.r#box.name.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

/// The quay edge as a landmark: its piers near (the wall held, [`WALL_HELD`]), one far draw,
/// no light and no collider box (its collision is [`floor`]).
pub fn landmark(q: &Quay, ground: &dyn Fn(f64, f64) -> Option<f64>, cell: f64, table: &QuayStandards) -> Result<(Landmark, Report)> {
    let t0 = std::time::Instant::now();
    let (near_piers, far, report) = meshes(q, ground, cell, table);
    if near_piers.triangles() == 0 {
        anyhow::bail!("{}: no pier of the landmarks file is built (and the wall is held: {WALL_HELD})", q.r#box.name);
    }
    let frozen = |m: &MeshArrays, name: &str| merge(name, &[&m.freeze()]);
    let plain = far_material();
    let stone = crate::data::Material { surface: Some("concrete".into()), ..far_material() };
    let draws = vec![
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

/// The quay as the collision world takes it, from the same piers it is drawn with: each
/// pier's top as a floor and its sides as walls. Nothing of the held wall ([`WALL_HELD`]).
pub fn floor(q: &Quay, ground: &dyn Fn(f64, f64) -> Option<f64>, cell: f64) -> Vec<Part> {
    let (_held, piers, _) = plan(q, ground, cell);
    let colour = srgb_hex(0x6f6a62);
    let mut out = vec![];
    for p in &piers {
        let (mut top, mut sides) = (MeshArrays::new("pier-top"), MeshArrays::new("pier-sides"));
        pier_mesh(&mut top, p, colour, true, false);
        pier_mesh(&mut sides, p, colour, false, true);
        out.push(Part { name: format!("quay:pier:{}", p.osm), walk: triangles(&top), barrier: triangles(&sides) });
    }
    out
}
