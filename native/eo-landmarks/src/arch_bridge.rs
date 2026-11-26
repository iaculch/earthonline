//! An arch bridge between two pylons, built from a city's landmarks file
//! (`city_set.rs` `Bridge`) and nothing else: Sydney's harbour bridge.
//!
//! What is drawn, and from which figure of the file:
//!
//! * the deck: cross-sections along `deck.centreline`, one lane apart and
//!   at every mapped vertex, each as wide as the bridge's own outline there
//!   (the main span's or an approach's ring), as wide as the corridor of a
//!   pylon base between the outlines, and elsewhere as wide as the
//!   carriageways the section crosses plus a barrier each side; its top is
//!   `deck.stations` / `deck.top`, its depth `deck.depth`, its barrier
//!   `deck.barrier` (none across a step of the deck's edge, none where a
//!   carriageway leaves the deck through its edge);
//! * over the `deck.surfaceStrip` stretches the file has no soffit and no
//!   pier, and the deck top still stands above the ground there, so the
//!   sides go down to the ground as a closed fill; so they do on any other
//!   span whose soffit would be under the ground at an edge;
//! * the lines of every carriageway the bridge carries, where its way lies
//!   on the drawn deck (edge lines and broken lane lines, table values);
//! * one wall pier at each of `approachPiers`, as wide as the profile way
//!   whose mapped vertex it stands at and one barrier width thick;
//! * the four towers as prisms on their mapped rings and the bases on the
//!   file's corridor-cut rings (while the deck is held, on their whole
//!   mapped rings: below);
//! * two ribs, each a top and a lower chord (a parabola through the file's
//!   three points) and one member at each of the file's panel points, all
//!   strips `arch.memberWidth` wide. No bracing and no laced member: the
//!   file has none.
//!
//! WHAT IS HELD (the file's `bridge.held`, written by the builder by the
//! rules file's `held`; final review of stage 6): while the file holds the
//! deck ([`Bridge::deck_held`]) none of the deck is built: no deck top,
//! soffit, side, fill, barrier, line or approach pier is drawn, and none is
//! in the collision world ([`floor`] gives none); and each pylon base is
//! drawn and collided on its WHOLE mapped ring from its bottom to the
//! towers' floor (`Base::top`), not on the corridor-cut rings, so every
//! tower stands on its base (nothing passes through a base while no deck
//! does). While the file holds the arch ([`Bridge::arch_held`]) no chord and
//! no panel member is drawn. [`Parts::build`] still builds the whole form
//! the file describes, so the tests can measure what is held and why
//! (`eo-net/tests/city_bridge_not_met_sydney_process.rs`);
//! [`Parts::as_built`] takes it to what is built. Why each part is held is
//! the file's (its NOTICE: WHAT IS HELD): the deck departs from the
//! standards table (grade, clearance over the streets' width) and its
//! support and the arch's web are in no cleared source.
//!
//! Every figure of the bridge itself (a level, a width, a depth, a
//! position) is the file's or the table's. What IS typed here, each a
//! rule of this file's author and from no source, each a named constant
//! that `tests/city_bridge_source.rs` lists and holds the file to:
//!
//! * `CM`: a centimetre, the precision the file's plan figures are written
//!   to (a tolerance when matching a pier to a mapped vertex and when
//!   stepping either side of a ring crossing);
//! * `FAR_STEPS`: the far model's sections are ten lanes apart;
//! * `MIN_DECK_BARRIERS`: a section narrower than four barrier widths
//!   gets no barrier;
//! * `MS_A_SECOND`: a unit, for the build time.
//!
//! Further rules are written with one, two and a half and so are not
//! constants: a rib's line is inside the main span outline's narrower
//! side by a barrier width and one and a half member widths; a pier is
//! one barrier width thick; a span is closed where its soffit would be
//! under the ground. The test reads tokens: it cannot see a ratio made of
//! structural integers in an expression, so such a ratio is to be a named
//! constant listed there.
//!
//! The colours are typed too, as hex: no cleared source gives a paint or
//! a stone tone, and they are neutral greys, not a record of the real ones.

use crate::city_set::{Base, Bridge, BridgeStandards};
use crate::geometry::{MeshArrays, Rgb, V3, pairs, srgb_hex};
use crate::set::{Draw, Landmark, Role, far_material, merge};
use anyhow::{Result, bail};

#[allow(clippy::unnecessary_cast)]
const ZERO: f64 = 0 as f64;
#[allow(clippy::unnecessary_cast)]
const ONE: f64 = 1 as f64;
#[allow(clippy::unnecessary_cast)]
const TWO: f64 = 2 as f64;
const HALF: f64 = ONE / TWO;
/// TYPED RULE. A centimetre: the file's plan figures are written to it.
#[allow(clippy::unnecessary_cast)]
const CM: f64 = ONE / (100 as f64);
/// TYPED RULE. The far model's cross-sections and chord segments are ten lanes apart.
#[allow(clippy::unnecessary_cast)]
const FAR_STEPS: f64 = 10 as f64;
/// TYPED RULE. A section gets a barrier only if it is wider than this many barrier widths (four).
const MIN_DECK_BARRIERS: f64 = TWO * TWO;
/// A unit: milliseconds in a second (the build time).
#[allow(clippy::unnecessary_cast)]
const MS_A_SECOND: f64 = 1000 as f64;

type P2 = [f64; 2];

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn add2(a: P2, b: P2, k: f64) -> P2 {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}
fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len2(a: P2) -> f64 {
    a[0].hypot(a[1])
}
fn unit2(a: P2) -> P2 {
    let l = len2(a);
    if l > ZERO { [a[0] / l, a[1] / l] } else { a }
}
fn lerp(a: f64, b: f64, k: f64) -> f64 {
    a + (b - a) * k
}
fn lerp2(a: P2, b: P2, k: f64) -> P2 {
    [lerp(a[0], b[0], k), lerp(a[1], b[1], k)]
}
/// The plan normal of a plan direction (the side the file's offsets across the axis count as positive).
fn normal_of(t: P2) -> P2 {
    [-t[1], t[0]]
}
fn at_y(p: P2, y: f64) -> V3 {
    [p[0], y, p[1]]
}

/// Whether `p` is inside the plan ring.
pub fn inside(p: P2, ring: &[P2]) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) {
            odd = !odd;
        }
    }
    odd
}

/// Where the line through `p` along `n` meets the segment a-b: the distance along `n`.
fn crossing(p: P2, n: P2, a: P2, b: P2) -> Option<f64> {
    let e = sub2(b, a);
    let den = n[0] * e[1] - n[1] * e[0];
    if den == ZERO {
        return None;
    }
    let d = sub2(a, p);
    let t = (d[0] * e[1] - d[1] * e[0]) / den;
    let u = (d[0] * n[1] - d[1] * n[0]) / den;
    (ZERO..=ONE).contains(&u).then_some(t)
}

/// The distance from `p` to the segment a-b.
fn to_segment(p: P2, a: P2, b: P2) -> f64 {
    let e = sub2(b, a);
    let k = if dot2(e, e) > ZERO { (dot2(sub2(p, a), e) / dot2(e, e)).clamp(ZERO, ONE) } else { ZERO };
    len2(sub2(p, add2(a, e, k)))
}

/// A plan polyline with its stations (metres along it).
#[derive(Clone, Debug)]
pub struct Line {
    pub pts: Vec<P2>,
    pub cum: Vec<f64>,
}

impl Line {
    pub fn new(flat: &[f64]) -> Self {
        let mut pts: Vec<P2> = Vec::new();
        for c in flat.chunks_exact(2) {
            let p = [c[0], c[1]];
            if pts.last().is_none_or(|q| len2(sub2(p, *q)) > ZERO) {
                pts.push(p);
            }
        }
        let mut cum = vec![ZERO];
        for i in 1..pts.len() {
            cum.push(cum[i - 1] + len2(sub2(pts[i], pts[i - 1])));
        }
        Self { pts, cum }
    }
    pub fn length(&self) -> f64 {
        *self.cum.last().unwrap_or(&ZERO)
    }
    /// The segment holding station `s` (its first vertex).
    fn segment(&self, s: f64) -> usize {
        let last = self.pts.len().saturating_sub(2);
        self.cum.partition_point(|c| *c <= s).saturating_sub(1).min(last)
    }
    pub fn point(&self, s: f64) -> P2 {
        let i = self.segment(s);
        let k = (s - self.cum[i]) / (self.cum[i + 1] - self.cum[i]);
        lerp2(self.pts[i], self.pts[i + 1], k)
    }
    fn vertex_tangent(&self, k: usize) -> P2 {
        let n = self.pts.len();
        let before = if k > 0 { unit2(sub2(self.pts[k], self.pts[k - 1])) } else { [ZERO, ZERO] };
        let after = if k + 1 < n { unit2(sub2(self.pts[k + 1], self.pts[k])) } else { [ZERO, ZERO] };
        unit2(add2(before, after, ONE))
    }
    /// The direction at station `s`: the vertices' bisectors, blended along
    /// the segment, so the cross-sections of two neighbouring stations never cross.
    pub fn tangent(&self, s: f64) -> P2 {
        let i = self.segment(s);
        let k = (s - self.cum[i]) / (self.cum[i + 1] - self.cum[i]);
        unit2(lerp2(self.vertex_tangent(i), self.vertex_tangent(i + 1), k))
    }
    /// The station of the point of the line nearest `p`.
    pub fn station_of(&self, p: P2) -> f64 {
        let mut best = (f64::INFINITY, ZERO);
        for i in 0..self.pts.len() - 1 {
            let e = sub2(self.pts[i + 1], self.pts[i]);
            let k = (dot2(sub2(p, self.pts[i]), e) / dot2(e, e)).clamp(ZERO, ONE);
            let d = len2(sub2(p, add2(self.pts[i], e, k)));
            if d < best.0 {
                best = (d, lerp(self.cum[i], self.cum[i + 1], k));
            }
        }
        best.1
    }
}

/// What gives a cross-section its width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// One of the bridge's outlines (its index in the file).
    Outline(usize),
    /// The corridor of a pylon base (its index in the file).
    Pylon(usize),
    /// The carriageways the section crosses.
    Carried,
}

/// One cross-section of the deck: level from `left` to `right` at `top`.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    /// Station along the centreline.
    pub s: f64,
    pub p: P2,
    /// The direction along the deck here; the section lies across it.
    pub t: P2,
    pub left: P2,
    pub right: P2,
    pub top: f64,
    pub region: Region,
}

/// An approach pier: a wall across the deck.
#[derive(Clone, Debug)]
pub struct PierWall {
    pub s: f64,
    /// Its four corners.
    pub ring: Vec<P2>,
    pub bottom: f64,
    pub top: f64,
}

/// The bridge laid out in plan: where the deck is and how wide.
#[derive(Clone, Debug)]
pub struct Plan {
    pub line: Line,
    /// One entry a station; None where nothing gives the deck a width.
    pub sections: Vec<Option<Section>>,
    strip: Vec<[f64; 2]>,
    /// Half the spacing of the two ribs across the axis.
    pub rib_offset: f64,
    /// The index of the main span's outline in the file.
    pub main_span: usize,
    /// The spacing asked of the stations.
    pub step: f64,
}

/// The deck top at centreline station `s`: straight between the file's rows.
pub fn deck_top(b: &Bridge, s: f64) -> f64 {
    let (st, top) = (&b.deck.stations, &b.deck.top);
    let i = st.partition_point(|x| *x <= s).clamp(1, st.len() - 1);
    lerp(top[i - 1], top[i], ((s - st[i - 1]) / (st[i] - st[i - 1])).clamp(ZERO, ONE))
}

/// A point of the axis frame: `t` metres along the axis, `o` metres across it.
pub fn axis_point(b: &Bridge, t: f64, o: f64) -> P2 {
    add2(add2(b.axis.origin, b.axis.direction, t), normal_of(b.axis.direction), o)
}

/// The station along the axis and the offset across it of a plan point.
pub fn axis_frame(b: &Bridge, p: P2) -> (f64, f64) {
    let d = sub2(p, b.axis.origin);
    (dot2(d, b.axis.direction), dot2(d, normal_of(b.axis.direction)))
}

/// The parabola through three `[station, height]` points, at `t`.
pub fn parabola(points: &[[f64; 2]], t: f64) -> f64 {
    let mut y = ZERO;
    for (i, p) in points.iter().enumerate() {
        let mut w = ONE;
        for (j, q) in points.iter().enumerate() {
            if i != j {
                w *= (t - q[0]) / (p[0] - q[0]);
            }
        }
        y += w * p[1];
    }
    y
}

fn in_strip(strip: &[[f64; 2]], s: f64) -> bool {
    strip.iter().any(|r| s >= r[0] && s <= r[1])
}

impl Plan {
    /// The bridge's deck in plan, its cross-sections `step` apart at most.
    pub fn new(b: &Bridge, step: f64) -> Result<Self> {
        let line = Line::new(&b.deck.centreline);
        if line.pts.len() < 2 || b.deck.stations.len() < 2 || b.deck.stations.len() != b.deck.top.len() {
            bail!("{}: the deck has no centreline or no table", b.name);
        }
        if b.arch.top_chord.len() != 3 || b.arch.lower_chord.len() != 3 {
            bail!("{}: a chord is not three points", b.name);
        }
        let Some(main_span) = b.outlines.iter().position(|o| o.role == "main span") else {
            bail!("{}: no main span outline", b.name);
        };
        let length = line.length();
        let outlines: Vec<Vec<P2>> = b.outlines.iter().map(|o| pairs(&o.ring)).collect();
        let bases: Vec<Vec<P2>> = b.pylons.bases.iter().map(|x| pairs(&x.mapped_ring)).collect();
        // the stations: every mapped vertex and table row, both ends of every
        // stretch, each ring vertex's own station, a centimetre either side of
        // where the centreline enters or leaves a ring, then one step apart.
        let mut st: Vec<f64> = vec![ZERO, length];
        st.extend(&line.cum);
        st.extend(&b.deck.stations);
        st.extend(b.deck.surface_strip.iter().flatten());
        st.extend(b.approach_piers.piers.iter().map(|p| p.s));
        for ring in outlines.iter().chain(&bases) {
            st.extend(ring.iter().map(|v| line.station_of(*v)));
            for i in 0..ring.len() {
                let (a, c) = (ring[i], ring[(i + 1) % ring.len()]);
                for k in 0..line.pts.len() - 1 {
                    let e = sub2(line.pts[k + 1], line.pts[k]);
                    let l = len2(e);
                    if let Some(t) = crossing(line.pts[k], unit2(e), a, c).filter(|t| *t >= ZERO && *t <= l) {
                        st.push(line.cum[k] + t - CM);
                        st.push(line.cum[k] + t + CM);
                    }
                }
            }
        }
        st.retain(|s| s.is_finite() && *s >= ZERO && *s <= length);
        st.sort_by(f64::total_cmp);
        st.dedup_by(|a, c| (*a - *c).abs() < CM * CM);
        let mut stations = vec![];
        for w in st.windows(2) {
            let pieces = ((w[1] - w[0]) / step).ceil().max(ONE);
            let mut k = ZERO;
            while k < pieces {
                stations.push(lerp(w[0], w[1], k / pieces));
                k += ONE;
            }
        }
        stations.push(length);
        // the outlines and the pylon corridors first; they give the reach of the last rule.
        let frame = |s: f64| {
            let (p, t) = (line.point(s), line.tangent(s));
            (p, t, normal_of(t))
        };
        let region_of = |p: P2| outlines.iter().position(|r| inside(p, r)).map(Region::Outline).or_else(|| bases.iter().position(|r| inside(p, r)).map(Region::Pylon)).unwrap_or(Region::Carried);
        let mut sections: Vec<Option<Section>> = Vec::with_capacity(stations.len());
        let mut reach = ZERO;
        for &s in &stations {
            let (p, t, n) = frame(s);
            let region = region_of(p);
            let ends = match region {
                Region::Outline(i) => {
                    let ring = &outlines[i];
                    let hits: Vec<f64> = (0..ring.len()).filter_map(|k| crossing(p, n, ring[k], ring[(k + 1) % ring.len()])).collect();
                    let l = hits.iter().copied().filter(|x| *x < ZERO).fold(f64::NEG_INFINITY, f64::max);
                    let r = hits.iter().copied().filter(|x| *x > ZERO).fold(f64::INFINITY, f64::min);
                    (l.is_finite() && r.is_finite()).then(|| {
                        reach = f64::max(reach, f64::max(-l, r));
                        (add2(p, n, l), add2(p, n, r))
                    })
                }
                Region::Pylon(i) => {
                    let c = b.pylons.bases[i].corridor;
                    let along = axis_frame(b, p).0;
                    let (x, y) = (axis_point(b, along, c.from), axis_point(b, along, c.to));
                    Some(if dot2(sub2(x, p), n) <= dot2(sub2(y, p), n) { (x, y) } else { (y, x) })
                }
                Region::Carried => None,
            };
            sections.push(ends.map(|(left, right)| Section { s, p, t, left, right, top: deck_top(b, s), region }));
        }
        // elsewhere: the carriageways the section crosses, within that reach, and a barrier each side.
        let ways: Vec<(f64, Vec<P2>)> = b.carried.iter().filter(|c| c.kind == "carriageway").flat_map(|c| c.polylines.iter().map(|p| (c.width, pairs(p)))).collect();
        for (i, &s) in stations.iter().enumerate() {
            let (p, t, n) = frame(s);
            if sections[i].is_some() || region_of(p) != Region::Carried {
                continue;
            }
            let (mut l, mut r) = (f64::INFINITY, f64::NEG_INFINITY);
            for (w, pl) in &ways {
                for k in 0..pl.len().saturating_sub(1) {
                    if let Some(x) = crossing(p, n, pl[k], pl[k + 1]).filter(|x| x.abs() <= reach) {
                        l = l.min(x - w * HALF);
                        r = r.max(x + w * HALF);
                    }
                }
            }
            if l < r {
                let bw = b.deck.barrier.width;
                sections[i] = Some(Section { s, p, t, left: add2(p, n, l - bw), right: add2(p, n, r + bw), top: deck_top(b, s), region: Region::Carried });
            }
        }
        // the ribs: inside the main span's narrower side, clear of its barrier by one barrier width.
        let (mut pos, mut neg) = (f64::INFINITY, f64::INFINITY);
        for v in &outlines[main_span] {
            let o = axis_frame(b, *v).1;
            if o > ZERO {
                pos = pos.min(o);
            } else {
                neg = neg.min(-o);
            }
        }
        let w = b.arch.member_width;
        let rib_offset = pos.min(neg) - b.deck.barrier.width - w - w * HALF;
        if !(rib_offset.is_finite() && rib_offset > ZERO) {
            bail!("{}: the main span's outline does not straddle the axis", b.name);
        }
        Ok(Self { line, sections, strip: b.deck.surface_strip.clone(), rib_offset, main_span, step })
    }

    /// The drawn stretches of deck between two neighbouring stations, and
    /// whether each is in a stretch the file gives no soffit.
    pub fn spans(&self) -> impl Iterator<Item = (Section, Section, bool)> + '_ {
        self.sections.windows(2).filter_map(|w| match (w[0], w[1]) {
            (Some(a), Some(c)) => Some((a, c, in_strip(&self.strip, (a.s + c.s) * HALF))),
            _ => None,
        })
    }

    /// The height of the drawn deck top over a plan point; None off the deck.
    pub fn surface_at(&self, q: P2) -> Option<f64> {
        let tri = |a: P2, c: P2, d: P2, ya: f64, yc: f64, yd: f64| {
            let (e0, e1, e2) = (sub2(c, a), sub2(d, a), sub2(q, a));
            let den = e0[0] * e1[1] - e0[1] * e1[0];
            if den == ZERO {
                return None;
            }
            let u = (e2[0] * e1[1] - e2[1] * e1[0]) / den;
            let v = (e0[0] * e2[1] - e0[1] * e2[0]) / den;
            (u >= ZERO && v >= ZERO && u + v <= ONE).then(|| ya + (yc - ya) * u + (yd - ya) * v)
        };
        self.spans().find_map(|(a, c, _)| tri(a.left, a.right, c.right, a.top, a.top, c.top).or_else(|| tri(a.left, c.right, c.left, a.top, c.top, c.top)))
    }

    /// (drawn, of it in the no-soffit stretches, left out): metres of centreline.
    pub fn lengths(&self) -> (f64, f64, f64) {
        let (mut drawn, mut strip) = (ZERO, ZERO);
        for (a, c, s) in self.spans() {
            drawn += c.s - a.s;
            if s {
                strip += c.s - a.s;
            }
        }
        (drawn, strip, self.line.length() - drawn)
    }
}

/// The meshes of the bridge, part by part (a test reads them apart).
pub struct Parts {
    pub deck_top: MeshArrays,
    pub soffit: MeshArrays,
    /// The deck's edge faces over its depth.
    pub sides: MeshArrays,
    /// The closed sides and ends down to the ground where the file has no soffit.
    pub fill: MeshArrays,
    pub barriers: MeshArrays,
    pub paint: MeshArrays,
    pub piers: MeshArrays,
    pub towers: MeshArrays,
    pub bases: MeshArrays,
    /// Chords and panel members.
    pub arch: MeshArrays,
    pub pier_walls: Vec<PierWall>,
    pub piers_dropped: usize,
    /// One entry a span of `Plan::spans`, in its order: closed down to the
    /// ground (no soffit) because the file gives the stretch none, or
    /// because the soffit would be under the ground there.
    pub closed: Vec<bool>,
    /// Metres of centreline so closed.
    pub closed_m: f64,
    pub painted_ways: usize,
    pub unpainted_ways: usize,
}

/// One quad (its four corners in order) wound so it faces `toward`.
fn quad_facing(m: &mut MeshArrays, q: &[V3], colour: Rgb, toward: V3) {
    let (u, v) = ([q[1][0] - q[0][0], q[1][1] - q[0][1], q[1][2] - q[0][2]], [q[3][0] - q[0][0], q[3][1] - q[0][1], q[3][2] - q[0][2]]);
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    if n[0] * toward[0] + n[1] * toward[1] + n[2] * toward[2] >= ZERO {
        m.quad(q[0], q[1], q[2], q[3], colour);
    } else {
        m.quad(q[3], q[2], q[1], q[0], colour);
    }
}

const UP: V3 = [ZERO, ONE, ZERO];
const DOWN: V3 = [ZERO, -ONE, ZERO];

fn flat(n: P2, k: f64) -> V3 {
    [n[0] * k, ZERO, n[1] * k]
}

struct Colours {
    steel: Rgb,
    asphalt: Rgb,
    concrete: Rgb,
    stone: Rgb,
    paint: Rgb,
}

/// Typed tones, sourced from nothing: neutral greys.
fn colours() -> Colours {
    Colours { steel: srgb_hex(0x7d8387), asphalt: srgb_hex(0x3a3b3d), concrete: srgb_hex(0xa9a7a0), stone: srgb_hex(0xb5aa9a), paint: srgb_hex(0xe8e8e4) }
}

/// The bottom of a base ring: the file's, or the ground under a vertex where that is lower.
fn base_bottom(ring: &[P2], file_bottom: f64, ground: &dyn Fn(f64, f64) -> Option<f64>) -> f64 {
    ring.iter().filter_map(|p| ground(p[0], p[1])).fold(file_bottom, f64::min)
}

/// A base's piece as drawn and collided: (name, plan ring, bottom, top).
type BasePiece = (String, Vec<P2>, f64, f64);

/// The bases on the file's corridor-cut rings: the whole form, for a deck that passes through them.
fn cut_bases(b: &Bridge, ground: &dyn Fn(f64, f64) -> Option<f64>) -> Vec<BasePiece> {
    let mut out = vec![];
    for base in &b.pylons.bases {
        for (k, ring) in base.rings.iter().enumerate() {
            let ring = pairs(ring);
            let bottom = base_bottom(&ring, base.bottom, ground);
            out.push((format!("bridge:base:{}:{k}", base.id), ring, bottom, base.top));
        }
    }
    out
}

/// One base on its whole mapped ring, from its bottom (or the ground under a vertex, where lower) to the towers' floor.
fn whole_base(base: &Base, ground: &dyn Fn(f64, f64) -> Option<f64>) -> BasePiece {
    let ring = pairs(&base.mapped_ring);
    let bottom = base_bottom(&ring, base.bottom, ground);
    (format!("bridge:base:{}:whole", base.id), ring, bottom, base.top)
}

/// The bases as built: on their whole mapped rings while the deck is held
/// (nothing passes through them, and every tower stands on one), on the
/// corridor-cut rings otherwise.
pub fn base_pieces(b: &Bridge, ground: &dyn Fn(f64, f64) -> Option<f64>) -> Vec<BasePiece> {
    if b.deck_held() { b.pylons.bases.iter().map(|x| whole_base(x, ground)).collect() } else { cut_bases(b, ground) }
}

impl Parts {
    /// The bridge's meshes on `plan`, on the ground `ground`. `detail`:
    /// with the barriers and the lines (the near model); without, the far one.
    pub fn build(b: &Bridge, plan: &Plan, ground: &dyn Fn(f64, f64) -> Option<f64>, std: &BridgeStandards, detail: bool) -> Self {
        let c = colours();
        let mut out = Parts {
            deck_top: MeshArrays::new("deck-top"),
            soffit: MeshArrays::new("soffit"),
            sides: MeshArrays::new("sides"),
            fill: MeshArrays::new("fill"),
            barriers: MeshArrays::new("barriers"),
            paint: MeshArrays::new("paint"),
            piers: MeshArrays::new("piers"),
            towers: MeshArrays::new("towers"),
            bases: MeshArrays::new("bases"),
            arch: MeshArrays::new("arch"),
            pier_walls: vec![],
            piers_dropped: 0,
            closed: vec![],
            closed_m: ZERO,
            painted_ways: 0,
            unpainted_ways: 0,
        };
        let (depth, lift, bw, bh) = (b.deck.depth.value, b.deck.road_lift, b.deck.barrier.width, b.deck.barrier.height);
        // the bottom of a closed side: the ground under the edge less the road lift, never above the deck.
        let foot = |p: P2, top: f64| ground(p[0], p[1]).map_or(top, |g| (g - lift).min(top));
        // across the deck at one section, from `y` down to the feet (or to the soffit).
        let across = |m: &mut MeshArrays, a: &Section, y: f64, to_ground: bool, toward: P2| {
            let (l, r) = if to_ground { (foot(a.left, y), foot(a.right, y)) } else { (y - depth, y - depth) };
            quad_facing(m, &[at_y(a.left, y), at_y(a.right, y), at_y(a.right, r), at_y(a.left, l)], c.concrete, flat(toward, ONE));
        };
        // closed down to the ground: the file's no-soffit stretches, and any span whose soffit
        // would be under the ground at a corner or at its middle.
        let buried = |a: &Section, d: &Section| {
            let mid = (lerp2(a.p, d.p, HALF), lerp(a.top, d.top, HALF));
            [(a.left, a.top), (a.right, a.top), (d.left, d.top), (d.right, d.top), mid].iter().any(|(p, top)| ground(p[0], p[1]).is_some_and(|g| top - depth < g))
        };
        let lanes: Vec<(f64, Vec<P2>)> = b.carried.iter().filter(|w| w.kind == "carriageway").flat_map(|w| w.polylines.iter().map(|p| (w.width, pairs(p)))).collect();
        let spans: Vec<(Section, Section, bool)> = plan.spans().map(|(a, d, strip)| (a, d, strip || buried(&a, &d))).collect();
        out.closed = spans.iter().map(|s| s.2).collect();
        out.closed_m = spans.iter().filter(|s| s.2).map(|s| s.1.s - s.0.s).sum();
        for (i, (a, d, strip)) in spans.iter().enumerate() {
            let (na, nd) = (normal_of(a.t), normal_of(d.t));
            quad_facing(&mut out.deck_top, &[at_y(a.left, a.top), at_y(a.right, a.top), at_y(d.right, d.top), at_y(d.left, d.top)], c.asphalt, UP);
            for (pa, pd, side) in [(a.left, d.left, -ONE), (a.right, d.right, ONE)] {
                let (m, ya, yd) = if *strip { (&mut out.fill, foot(pa, a.top), foot(pd, d.top)) } else { (&mut out.sides, a.top - depth, d.top - depth) };
                quad_facing(m, &[at_y(pa, a.top), at_y(pd, d.top), at_y(pd, yd), at_y(pa, ya)], c.concrete, flat(na, side));
                // no barrier across a step of the edge (where one section is wider than the next, the
                // edge runs more across the deck than along it): it would stand across what the deck carries.
                let edge = sub2(pd, pa);
                let along_the_deck = dot2(edge, a.t).abs() >= dot2(edge, na).abs();
                let (ia, id) = (add2(pa, na, -side * bw), add2(pd, nd, -side * bw));
                // nor where a carriageway leaves the deck through its edge.
                let clear = ![pa, pd, ia, id].iter().any(|p| lanes.iter().any(|(w, pl)| pl.windows(2).any(|e| to_segment(*p, e[0], e[1]) < w * HALF)));
                if detail && along_the_deck && clear && len2(sub2(a.right, a.left)) > MIN_DECK_BARRIERS * bw && len2(sub2(d.right, d.left)) > MIN_DECK_BARRIERS * bw {
                    // the barrier, standing on the deck's edge: its outer face, its top, its inner face.
                    quad_facing(&mut out.barriers, &[at_y(pa, a.top), at_y(pd, d.top), at_y(pd, d.top + bh), at_y(pa, a.top + bh)], c.concrete, flat(na, side));
                    quad_facing(&mut out.barriers, &[at_y(pa, a.top + bh), at_y(pd, d.top + bh), at_y(id, d.top + bh), at_y(ia, a.top + bh)], c.concrete, UP);
                    quad_facing(&mut out.barriers, &[at_y(ia, a.top), at_y(id, d.top), at_y(id, d.top + bh), at_y(ia, a.top + bh)], c.concrete, flat(na, -side));
                }
            }
            if !*strip {
                quad_facing(&mut out.soffit, &[at_y(a.left, a.top - depth), at_y(a.right, a.top - depth), at_y(d.right, d.top - depth), at_y(d.left, d.top - depth)], c.concrete, DOWN);
            }
            // the ends: where the deck starts or stops, and where the closed fill gives way to the soffit.
            let before = i.checked_sub(1).map(|k| &spans[k]).filter(|p| p.1.s == a.s);
            let after = spans.get(i + 1).filter(|n| n.0.s == d.s);
            match before {
                None => across(if *strip { &mut out.fill } else { &mut out.sides }, a, a.top, *strip, [-a.t[0], -a.t[1]]),
                Some(p) if p.2 && !*strip => across(&mut out.fill, a, a.top - depth, true, a.t),
                _ => {}
            }
            match after {
                None => across(if *strip { &mut out.fill } else { &mut out.sides }, d, d.top, *strip, d.t),
                Some(n) if n.2 && !*strip => across(&mut out.fill, d, d.top - depth, true, [-d.t[0], -d.t[1]]),
                _ => {}
            }
        }
        // the piers: a wall under the profile way whose mapped vertex the pier stands at.
        let profile: Vec<(f64, Vec<P2>)> = b.carried.iter().filter(|w| b.deck.profile_ways.contains(&w.id)).flat_map(|w| w.polylines.iter().map(|p| (w.width, pairs(p)))).collect();
        for pier in &b.approach_piers.piers {
            let width = profile.iter().filter(|(_, pl)| pl.iter().any(|v| len2(sub2(*v, pier.at)) <= CM)).map(|(w, _)| *w).fold(ZERO, f64::max);
            let (t, top) = (plan.line.tangent(pier.s), pier.deck_top - depth);
            let n = normal_of(t);
            let ends = [add2(pier.at, n, -width * HALF), add2(pier.at, n, width * HALF)];
            let bottom = ends.iter().filter_map(|p| ground(p[0], p[1])).fold(pier.ground, f64::min);
            // not under a closed stretch: every span the pier's station touches is closed.
            let mut touching = spans.iter().filter(|s| pier.s >= s.0.s && pier.s <= s.1.s).peekable();
            let in_fill = touching.peek().is_some() && touching.all(|s| s.2);
            if !(width > ZERO) || in_fill || in_strip(&b.deck.surface_strip, pier.s) || !(top > bottom) || ends.iter().any(|p| plan.surface_at(*p).is_none()) {
                out.piers_dropped += 1;
                continue;
            }
            let ring = vec![add2(ends[0], t, -bw * HALF), add2(ends[1], t, -bw * HALF), add2(ends[1], t, bw * HALF), add2(ends[0], t, bw * HALF)];
            out.piers.prism(&ring, bottom, top, c.concrete, false, false);
            out.pier_walls.push(PierWall { s: pier.s, ring, bottom, top });
        }
        // the pylons.
        for t in &b.pylons.towers {
            out.towers.prism(&pairs(&t.ring), t.bottom, t.top, c.stone, true, true);
        }
        for (_, ring, bottom, top) in cut_bases(b, ground) {
            out.bases.prism(&ring, bottom, top, c.stone, true, false);
        }
        // the ribs: two chords each, and a member at each panel point.
        let w = b.arch.member_width;
        let step = plan.step;
        for side in [-ONE, ONE] {
            let o = side * plan.rib_offset;
            for chord in [&b.arch.top_chord, &b.arch.lower_chord] {
                let (t0, t1) = (chord[0][0], chord[2][0]);
                let pieces = ((t1 - t0) / step).ceil().max(ONE);
                let mut k = ZERO;
                while k < pieces {
                    let (ta, tb) = (lerp(t0, t1, k / pieces), lerp(t0, t1, (k + ONE) / pieces));
                    out.arch.beam_up(at_y(axis_point(b, ta, o), parabola(chord, ta)), at_y(axis_point(b, tb, o), parabola(chord, tb)), w, w, c.steel, None);
                    k += ONE;
                }
            }
            for pp in &b.arch.panel_points {
                let p = axis_point(b, pp.s, o);
                let (y0, y1) = if pp.member == "hanger" { (pp.deck_top, pp.chord) } else { (pp.chord, pp.deck_top - depth) };
                if y1 > y0 {
                    out.arch.beam_up(at_y(p, y0), at_y(p, y1), w, w, c.steel, Some(flat(b.axis.direction, ONE)));
                }
            }
        }
        if detail {
            out.lines(b, plan, std, c.paint);
        }
        out
    }

    /// The lines of the carriageways: an edge line each side, a broken line
    /// between two lanes, wherever the line lies on the drawn deck.
    fn lines(&mut self, b: &Bridge, plan: &Plan, std: &BridgeStandards, colour: Rgb) {
        let (lw, period) = (std.deck.line_w, std.deck.broken_line + std.deck.broken_gap);
        for way in b.carried.iter().filter(|w| w.kind == "carriageway") {
            let Some(lanes) = way.lanes.filter(|n| *n > 0) else { continue };
            let before = self.paint.triangles();
            for pl in &way.polylines {
                let line = Line::new(pl);
                if line.pts.len() < 2 {
                    continue;
                }
                let pieces = (line.length() / plan.step).ceil().max(ONE);
                for k in 0..=lanes {
                    let o = way.width * (f64::from(k) / f64::from(lanes) - HALF);
                    let broken = k > 0 && k < lanes;
                    let mut i = ZERO;
                    while i < pieces {
                        let (sa, sb) = (line.length() * i / pieces, line.length() * (i + ONE) / pieces);
                        i += ONE;
                        if broken && ((sa + sb) * HALF).rem_euclid(period) > std.deck.broken_line {
                            continue;
                        }
                        let (na, nb) = (normal_of(line.tangent(sa)), normal_of(line.tangent(sb)));
                        let q = [add2(line.point(sa), na, o - lw * HALF), add2(line.point(sa), na, o + lw * HALF), add2(line.point(sb), nb, o + lw * HALF), add2(line.point(sb), nb, o - lw * HALF)];
                        let ys: Vec<f64> = q.iter().filter_map(|p| plan.surface_at(*p)).collect();
                        if ys.len() == q.len() {
                            let lift = b.deck.paint_lift;
                            quad_facing(&mut self.paint, &[at_y(q[0], ys[0] + lift), at_y(q[1], ys[1] + lift), at_y(q[2], ys[2] + lift), at_y(q[3], ys[3] + lift)], colour, UP);
                        }
                    }
                }
            }
            if self.paint.triangles() > before {
                self.painted_ways += 1;
            } else {
                self.unpainted_ways += 1;
            }
        }
    }

    /// What is built of the whole form ([`Parts::build`]) while the file
    /// holds a part: with the deck held, nothing of the deck (its top,
    /// soffit, sides, fill, barriers, lines and piers) and the bases on
    /// their whole mapped rings ([`base_pieces`]); with the arch held, no
    /// chord and no member. Nothing changes for a part not held.
    pub fn as_built(mut self, b: &Bridge, ground: &dyn Fn(f64, f64) -> Option<f64>) -> Self {
        if b.deck_held() {
            for m in [&mut self.deck_top, &mut self.soffit, &mut self.sides, &mut self.fill, &mut self.barriers, &mut self.paint, &mut self.piers, &mut self.bases] {
                *m = MeshArrays::new(m.name.as_str());
            }
            self.piers_dropped += self.pier_walls.len();
            self.pier_walls.clear();
            self.closed.clear();
            self.closed_m = ZERO;
            self.unpainted_ways += self.painted_ways;
            self.painted_ways = 0;
            let stone = colours().stone;
            for (_, ring, bottom, top) in base_pieces(b, ground) {
                self.bases.prism(&ring, bottom, top, stone, true, false);
            }
        }
        if b.arch_held() {
            self.arch = MeshArrays::new(self.arch.name.as_str());
        }
        self
    }

    fn all(&self) -> Vec<&MeshArrays> {
        vec![&self.deck_top, &self.soffit, &self.sides, &self.fill, &self.barriers, &self.paint, &self.piers, &self.towers, &self.bases, &self.arch]
    }

    pub fn triangles(&self) -> usize {
        self.all().iter().map(|m| m.triangles()).sum()
    }
}

/// A wall of the collision world: a pylon tower or a piece of a pylon base.
#[derive(Clone, Debug)]
pub struct Guard {
    pub name: String,
    pub ring: Vec<P2>,
    pub bottom: f64,
    pub top: f64,
    /// The ring's faces from `bottom` to `top`.
    pub triangles: Vec<[V3; 3]>,
}

fn guard(name: String, ring: Vec<P2>, bottom: f64, top: f64) -> Guard {
    let mut triangles = vec![];
    for i in 0..ring.len() {
        let (a, c) = (ring[i], ring[(i + 1) % ring.len()]);
        triangles.push([at_y(a, bottom), at_y(c, bottom), at_y(c, top)]);
        triangles.push([at_y(a, bottom), at_y(c, top), at_y(a, top)]);
    }
    Guard { name, ring, bottom, top, triangles }
}

/// The deck as the collision world takes it: what is drawn, and nothing
/// that is not.
#[derive(Clone, Debug)]
pub struct Floor {
    pub name: String,
    /// The deck top, as drawn: stood, walked and driven on.
    pub walk: Vec<[V3; 3]>,
    /// The edge barriers, the deck's edge faces, its soffit, the closed
    /// sides and ends of the stretches without a soffit, and the piers.
    pub solid: Vec<[V3; 3]>,
}

fn triangles(meshes: &[&MeshArrays]) -> Vec<[V3; 3]> {
    let mut out = vec![];
    for m in meshes {
        let at = |i: u32| -> V3 {
            let p = &m.positions[i as usize * UP.len()..][..UP.len()];
            [p[0], p[1], p[2]]
        };
        out.extend(m.indices.chunks_exact(UP.len()).map(|t| [at(t[0]), at(t[1]), at(t[2])]));
    }
    out
}

/// The deck's floor and solids from the near model's own meshes
/// ([`Parts::build`] with detail, on the plan [`landmark`] draws): a body
/// stands where the deck top is drawn and is stopped where a barrier, a
/// side, the fill or a pier is drawn. Where the deck is left out there is
/// no floor; where a carriageway leaves the deck through its edge there is
/// no barrier, as drawn. None while the file holds the deck
/// ([`Bridge::deck_held`]): nothing of it is drawn, so nothing of it is stood on.
pub fn floor(b: &Bridge, ground: &dyn Fn(f64, f64) -> Option<f64>, table: &BridgeStandards) -> Result<Option<Floor>> {
    if b.deck_held() {
        return Ok(None);
    }
    let plan = Plan::new(b, table.lane_w)?;
    let near = Parts::build(b, &plan, ground, table, true).as_built(b, ground);
    Ok(Some(Floor { name: format!("bridge:deck:{}", id_of(b)), walk: triangles(&[&near.deck_top]), solid: triangles(&[&near.barriers, &near.sides, &near.soffit, &near.fill, &near.piers]) }))
}

/// The pylons as the collision world takes them: each tower and each piece
/// of a base, as drawn ([`base_pieces`]: the whole mapped ring while the
/// deck is held). The deck is [`floor`].
pub fn guards(b: &Bridge, ground: &dyn Fn(f64, f64) -> Option<f64>) -> Vec<Guard> {
    let mut out: Vec<Guard> = b.pylons.towers.iter().map(|t| guard(format!("bridge:tower:{}", t.id), pairs(&t.ring), t.bottom, t.top)).collect();
    out.extend(base_pieces(b, ground).into_iter().map(|(name, ring, bottom, top)| guard(name, ring, bottom, top)));
    out
}

/// What one build of the bridge drew.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Report {
    pub near_triangles: usize,
    pub far_triangles: usize,
    pub sections: usize,
    pub deck_m: f64,
    /// Closed down to the ground: the file's no-soffit stretches ...
    pub closed_fill_m: f64,
    /// ... and beyond them, where the soffit would be under the ground.
    pub closed_beyond_the_file_m: f64,
    pub left_out_m: f64,
    pub piers: usize,
    pub piers_dropped: usize,
    pub towers: usize,
    pub base_pieces: usize,
    pub panel_members_a_rib: usize,
    pub painted_ways: usize,
    pub unpainted_ways: usize,
    pub rib_offset_m: f64,
    /// The file holds the deck: none of it is built ([`Bridge::deck_held`]).
    pub deck_held: bool,
    /// The file holds the arch: no chord and no member is built ([`Bridge::arch_held`]).
    pub arch_held: bool,
    /// Metres of deck centreline the file holds (all of it while the deck is held).
    pub held_deck_m: f64,
    /// The file's approach piers held with the deck.
    pub held_piers: usize,
    /// The file's panel points held with the arch.
    pub held_panel_points: usize,
}

impl Report {
    pub fn line(&self) -> String {
        if self.deck_held {
            return format!(
                "near {} / far {} triangles; HELD by the file (its NOTICE, WHAT IS HELD): the deck ({:.0} m of centreline, {} approach piers: none drawn, none in the collision world){}; built: {} towers on {} bases on their whole mapped rings",
                self.near_triangles,
                self.far_triangles,
                self.held_deck_m,
                self.held_piers,
                if self.arch_held { format!(" and the arch (two ribs, {} panel points: none drawn)", self.held_panel_points) } else { String::new() },
                self.towers,
                self.base_pieces
            );
        }
        format!(
            "near {} / far {} triangles; deck {:.0} m in {} sections ({:.0} m of it closed fill to the ground, {:.0} m of that beyond the file's no-soffit stretches, {:.0} m of the centreline left out); {} piers ({} dropped), {} towers, {} base pieces; two ribs {:.1} m either side of the axis, {} panel members a rib, no bracing; lines on {} carriageways ({} off the deck)",
            self.near_triangles,
            self.far_triangles,
            self.deck_m,
            self.sections,
            self.closed_fill_m,
            self.closed_beyond_the_file_m,
            self.left_out_m,
            self.piers,
            self.piers_dropped,
            self.towers,
            self.base_pieces,
            self.rib_offset_m,
            self.panel_members_a_rib,
            self.painted_ways,
            self.unpainted_ways
        )
    }
}

/// The landmark's id: the file's name in lower case, its spaces as hyphens.
pub fn id_of(b: &Bridge) -> String {
    b.name.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

/// The bridge as a landmark: its near draws, a far draw of fewer sections
/// with no barrier and no line, no light and no collider box.
pub fn landmark(b: &Bridge, ground: &dyn Fn(f64, f64) -> Option<f64>, table: &BridgeStandards) -> Result<(Landmark, Report)> {
    let t0 = std::time::Instant::now();
    let plan = Plan::new(b, table.lane_w)?;
    let near = Parts::build(b, &plan, ground, table, true).as_built(b, ground);
    let far_plan = Plan::new(b, table.lane_w * FAR_STEPS)?;
    let far = Parts::build(b, &far_plan, ground, table, false).as_built(b, ground);
    let frozen = |list: &[&MeshArrays], name: &str| {
        let f: Vec<crate::Frozen> = list.iter().map(|m| m.freeze()).collect();
        merge(name, &f.iter().collect::<Vec<_>>())
    };
    let plain = far_material();
    let steel = crate::data::Material { surface: Some("painted-steel".into()), ..far_material() };
    let stone = crate::data::Material { surface: Some("concrete".into()), ..far_material() };
    let mut draws = vec![
        Draw { key: "deck".into(), role: Role::Near, material: plain.clone(), mesh: frozen(&[&near.deck_top, &near.soffit, &near.sides, &near.fill, &near.barriers, &near.paint, &near.piers], "deck") },
        Draw { key: "stone".into(), role: Role::Near, material: stone, mesh: frozen(&[&near.towers, &near.bases], "stone") },
        Draw { key: "steel".into(), role: Role::Near, material: steel, mesh: frozen(&[&near.arch], "steel") },
        Draw { key: "far".into(), role: Role::Far, material: plain, mesh: frozen(&far.all(), "far") },
    ];
    // a held part draws nothing: no empty draw is handed on.
    draws.retain(|d| d.mesh.triangles() > 0);
    let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
    for d in draws.iter().filter(|d| d.role == Role::Near) {
        for p in d.mesh.positions.chunks_exact(3) {
            for k in 0..3 {
                mn[k] = mn[k].min(p[k]);
                mx[k] = mx[k].max(p[k]);
            }
        }
    }
    let (deck_m, strip_m, left_out_m) = if b.deck_held() { (ZERO, ZERO, plan.line.length()) } else { plan.lengths() };
    let closed_fill_m = near.closed_m;
    let report = Report {
        near_triangles: near.triangles(),
        far_triangles: far.triangles(),
        sections: if b.deck_held() { 0 } else { plan.sections.iter().flatten().count() },
        deck_m,
        closed_fill_m,
        closed_beyond_the_file_m: closed_fill_m - strip_m,
        left_out_m,
        piers: near.pier_walls.len(),
        piers_dropped: near.piers_dropped,
        towers: b.pylons.towers.len(),
        base_pieces: base_pieces(b, ground).len(),
        panel_members_a_rib: if b.arch_held() { 0 } else { b.arch.panel_points.len() },
        painted_ways: near.painted_ways,
        unpainted_ways: near.unpainted_ways,
        rib_offset_m: plan.rib_offset,
        deck_held: b.deck_held(),
        arch_held: b.arch_held(),
        held_deck_m: if b.deck_held() { plan.line.length() } else { ZERO },
        held_piers: if b.deck_held() { b.approach_piers.piers.len() } else { 0 },
        held_panel_points: if b.arch_held() { b.arch.panel_points.len() } else { 0 },
    };
    let landmark = Landmark {
        id: id_of(b),
        name: b.name.clone(),
        version: crate::city_set::VERSION.into(),
        anchor: b.axis.origin,
        box_min: mn,
        box_max: mx,
        draws,
        colliders: vec![],
        stats: serde_json::to_value(&report)?,
        build_ms: t0.elapsed().as_secs_f64() * MS_A_SECOND,
    };
    Ok((landmark, report))
}
