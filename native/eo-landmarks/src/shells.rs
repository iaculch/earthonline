//! The Opera House of a city's landmarks file (`city_set.rs` `OperaHouse`)
//! and nothing else: Sydney's, drawn in place of its building record's kit
//! block behind `--city-landmarks` (`--no-opera-house` gives the block back).
//!
//! What is drawn, and from which figure of the file:
//!
//! * the podium: a prism over the record's outline (`outline`), from the
//!   ground the caller hands in at each outline vertex up to `podium.top`,
//!   capped flat (earcut of the outline);
//! * one shell for each ring the builder wrote a rise for: the ring's plan
//!   (`ring`, unchanged) as walls from `base` up to a surface `rise` above
//!   `base`, the surface by the ring's roof:shape tag as the rules file of
//!   the builder states it (landmark-rules.json `operaHouse.ringRise`):
//!   `round` and `circular` a half barrel whose axis is the ring's long
//!   axis (its vertices' principal axis) through the middle of its span
//!   across that axis, `spherical` a cap on the circle about the ring's
//!   area centroid. The surface is cut by the ring's own walls, so the
//!   shell's plan is the ring and nothing else. `base` (the podium top or
//!   the top of the tier below, by the layer tags) is the file's.
//!
//! Left out and counted, never drawn: a ring the builder left out (its
//! `leftOut`: Sydney's four untagged parts), a ring whose `base` is below
//! the podium top, a ring with no rise above its base, and a ring that
//! earcut cannot fill to its own area (a ring that crosses itself). No
//! ring is glass: the file names no glass part, so none is drawn as one.
//! No light, no collider box: the collision world keeps the record's prism
//! (`eo_player::world::BuildingSet`), an invisible volume round what is
//! drawn here.
//!
//! The facets: every edge of the earcut triangles of a ring is cut into
//! the same number of pieces, at most one lane wide (the table's
//! 'travel-lane-width-state-highway-min', the bridge's section spacing
//! too), the far model's ten lanes. What IS typed here, each a rule of
//! this file's author and from no source, each a named constant that
//! `tests/city_bridge_source.rs` lists and holds the file to:
//!
//! * `FAR_STEPS`: the far model's facets are ten lanes wide at most;
//! * `CM`: a centimetre, the precision the file's plan figures are written
//!   to (a ring's earcut must fill its area to a square centimetre);
//! * `MS_A_SECOND`: a unit, for the build time.
//!
//! The colours are typed too, as hex: no cleared source gives a tile or a
//! stone tone, and they are neutral greys, not a record of the real ones.

use crate::city_set::{OperaHouse, ShellRing};
use crate::geometry::{MeshArrays, Rgb, V3, pairs, signed_area, srgb_hex};
use crate::set::{Draw, Landmark, Role, far_material, merge};
use anyhow::Result;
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
/// TYPED RULE. The far model's facets are at most ten lanes wide.
#[allow(clippy::unnecessary_cast)]
const FAR_STEPS: f64 = 10 as f64;
/// A unit: milliseconds in a second (the build time).
#[allow(clippy::unnecessary_cast)]
const MS_A_SECOND: f64 = 1000 as f64;

type P2 = [f64; 2];

/// The table value the shells read beside the file's own figures.
#[derive(Clone, Copy, Debug)]
pub struct ShellStandards {
    /// 'travel-lane-width-state-highway-min': the facets' greatest width.
    pub lane_w: f64,
}

impl ShellStandards {
    pub fn load(ca: &eo_data::CaStandards) -> Result<Self> {
        Ok(Self { lane_w: ca.metric("travel-lane-width-state-highway-min")? })
    }
}

/// The surface rule of a ring's roof:shape tag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    /// A half barrel: its axis through `at` along the unit `along`.
    Barrel { at: P2, along: P2 },
    /// A cap on the circle about `at`.
    Cap { at: P2 },
}

/// The unit direction of a ring's greatest spread: its vertices' principal
/// axis (the builder's `long_axis`).
pub fn long_axis(ring: &[P2]) -> P2 {
    let n = ring.len() as f64;
    let c = [ring.iter().map(|p| p[0]).sum::<f64>() / n, ring.iter().map(|p| p[1]).sum::<f64>() / n];
    let (mut sxx, mut szz, mut sxz) = (ZERO, ZERO, ZERO);
    for p in ring {
        let (dx, dz) = (p[0] - c[0], p[1] - c[1]);
        sxx += dx * dx;
        szz += dz * dz;
        sxz += dx * dz;
    }
    let angle = (TWO * sxz).atan2(sxx - szz) / TWO;
    [angle.cos(), angle.sin()]
}

/// How far `p` is across the axis `along` (the builder's `span_across` measure).
fn across(p: P2, along: P2) -> f64 {
    -p[0] * along[1] + p[1] * along[0]
}

/// The ring's span across its long axis and the middle of that span (as an across offset).
pub fn span_across(ring: &[P2], along: P2) -> (f64, f64) {
    let (lo, hi) = ring.iter().map(|p| across(*p, along)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), a| (lo.min(a), hi.max(a)));
    (hi - lo, (hi + lo) / TWO)
}

/// The area centroid of a ring (the builder's `areas.centroid`); its vertex mean when the area is zero.
pub fn area_centroid(ring: &[P2]) -> P2 {
    let (mut a, mut cx, mut cz) = (ZERO, ZERO, ZERO);
    for i in 0..ring.len() {
        let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = p[0] * q[1] - q[0] * p[1];
        a += w;
        cx += (p[0] + q[0]) * w;
        cz += (p[1] + q[1]) * w;
    }
    if a == ZERO {
        let n = ring.len() as f64;
        return [ring.iter().map(|p| p[0]).sum::<f64>() / n, ring.iter().map(|p| p[1]).sum::<f64>() / n];
    }
    [cx / f64::from(3u8) / a, cz / f64::from(3u8) / a]
}

/// The surface rule of a roof:shape tag over `ring`, None for a tag with no rule.
pub fn surface_of(shape: &str, ring: &[P2]) -> Option<Surface> {
    match shape {
        "round" | "circular" => {
            let along = long_axis(ring);
            let (_, mid) = span_across(ring, along);
            // the point of the axis line nearest the origin: `mid` across, nothing along.
            Some(Surface::Barrel { at: [-along[1] * mid, along[0] * mid], along })
        }
        "spherical" => Some(Surface::Cap { at: area_centroid(ring) }),
        _ => None,
    }
}

impl Surface {
    /// The surface's height above its base at `p`, for a rise of `rise`: the
    /// circle of radius `rise` across the barrel's axis or about the cap's
    /// centre; none beyond it.
    pub fn height(&self, p: P2, rise: f64) -> f64 {
        let d = match *self {
            Surface::Barrel { at, along } => across([p[0] - at[0], p[1] - at[1]], along),
            Surface::Cap { at } => (p[0] - at[0]).hypot(p[1] - at[1]),
        };
        (rise * rise - d * d).max(ZERO).sqrt()
    }

    /// The radius of the rule's circle that just holds `ring`: half its span
    /// across the barrel's axis, the cap's circumradius.
    pub fn radius_over(&self, ring: &[P2]) -> f64 {
        match *self {
            Surface::Barrel { along, .. } => span_across(ring, along).0 / TWO,
            Surface::Cap { at } => ring.iter().map(|p| (p[0] - at[0]).hypot(p[1] - at[1])).fold(ZERO, f64::max),
        }
    }
}

/// Earcut of a plan ring as plan triangles, each counter-clockwise seen from above
/// (its face normal up).
pub fn triangulate(ring: &[P2]) -> Vec<[P2; 3]> {
    let mut ear = earcut::Earcut::<f64>::new();
    let mut idx: Vec<u32> = vec![];
    ear.earcut(ring.iter().copied(), &[] as &[u32], &mut idx);
    idx.chunks_exact(3)
        .map(|t| {
            let (a, b, c) = (ring[t[0] as usize], ring[t[1] as usize], ring[t[2] as usize]);
            // y up, x and z in plan: a face whose normal points up has (c - a) x (b - a) > 0 in plan.
            if (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0]) >= ZERO { [a, b, c] } else { [a, c, b] }
        })
        .collect()
}

fn tri_area(t: &[P2; 3]) -> f64 {
    ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])).abs() / TWO
}

/// The number of pieces every edge of the triangles is cut into: the
/// longest edge over `step`, at least one.
fn pieces(tris: &[[P2; 3]], step: f64) -> usize {
    let longest = tris.iter().flat_map(|t| (0..t.len()).map(move |k| (t[(k + 1) % t.len()][0] - t[k][0]).hypot(t[(k + 1) % t.len()][1] - t[k][1]))).fold(ZERO, f64::max);
    ((longest / step).ceil() as usize).max(1)
}

fn at_y(p: P2, y: f64) -> V3 {
    [p[0], y, p[1]]
}

fn lerp2(a: P2, b: P2, k: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}

/// One ring as drawn or the reason it is not.
#[derive(Clone, Debug)]
pub enum Shell {
    Drawn { surface: Surface, base: f64, rise: f64, ring: Vec<P2>, tris: Vec<[P2; 3]> },
    LeftOut(String),
}

/// What a ring of the file becomes over a podium whose top is `podium_top`.
pub fn shell_of(r: &ShellRing, podium_top: f64) -> Shell {
    if let Some(why) = &r.left_out {
        return Shell::LeftOut(format!("the builder's: {why}"));
    }
    let (Some(base), Some(rise), Some(shape)) = (r.base, r.rise, r.roof_shape.as_deref()) else {
        return Shell::LeftOut("no base, rise or roof:shape in the file".into());
    };
    if !(rise > ZERO) {
        return Shell::LeftOut("no rise above its base".into());
    }
    if base < podium_top {
        return Shell::LeftOut("a base below the podium top".into());
    }
    let ring = pairs(&r.ring);
    let Some(surface) = surface_of(shape, &ring) else {
        return Shell::LeftOut(format!("a roof:shape with no rule ({shape})"));
    };
    let tris = triangulate(&ring);
    let filled: f64 = tris.iter().map(tri_area).sum();
    if (filled - signed_area(&ring).abs()).abs() > CM * CM {
        return Shell::LeftOut("a ring earcut cannot fill to its own area (it crosses itself)".into());
    }
    Shell::Drawn { surface, base, rise, ring, tris }
}

/// One drawn shell into `m`: its surface over every earcut triangle, every
/// edge cut into the same pieces of at most `step`, and its walls from the
/// base up to the surface along the ring, cut at the same points.
pub fn loft(m: &mut MeshArrays, surface: &Surface, base: f64, rise: f64, ring: &[P2], tris: &[[P2; 3]], step: f64, colour: Rgb) {
    let n = pieces(tris, step);
    let k = |i: usize| i as f64 / n as f64;
    let top = |p: P2| at_y(p, base + surface.height(p, rise));
    for t in tris {
        // the triangle's lattice: a + (b - a) i / n + (c - a) j / n, i + j <= n.
        let at = |i: usize, j: usize| {
            let p = [t[0][0] + (t[1][0] - t[0][0]) * k(i) + (t[2][0] - t[0][0]) * k(j), t[0][1] + (t[1][1] - t[0][1]) * k(i) + (t[2][1] - t[0][1]) * k(j)];
            top(p)
        };
        for i in 0..n {
            for j in 0..n - i {
                m.tri(at(i, j), at(i + 1, j), at(i, j + 1), colour);
                if i + j + 1 < n {
                    m.tri(at(i + 1, j), at(i + 1, j + 1), at(i, j + 1), colour);
                }
            }
        }
    }
    // the walls, outward: the ring in the winding whose side quads face out (`geometry::orient_ring`).
    let pts = crate::geometry::orient_ring(ring);
    for e in 0..pts.len() {
        let (a, b) = (pts[e], pts[(e + 1) % pts.len()]);
        for i in 0..n {
            let (p, q) = (lerp2(a, b, k(i)), lerp2(a, b, k(i + 1)));
            m.quad(at_y(p, base), at_y(q, base), top(q), top(p), colour);
        }
    }
}

/// The podium into `m`: walls from the ground at each outline vertex up to
/// `top`, and its flat top. Returns the outline vertices off the ground's
/// grid or whose ground is above the top (their walls start at the top).
pub fn podium(m: &mut MeshArrays, outline: &[P2], top: f64, ground: &dyn Fn(f64, f64) -> Option<f64>, colour: Rgb) -> usize {
    let pts = crate::geometry::orient_ring(outline);
    let mut odd = 0;
    let foot = |p: P2| ground(p[0], p[1]).filter(|g| *g <= top);
    for e in 0..pts.len() {
        let (a, b) = (pts[e], pts[(e + 1) % pts.len()]);
        let (ga, gb) = (foot(a), foot(b));
        if ga.is_none() {
            odd += 1;
        }
        m.quad(at_y(a, ga.unwrap_or(top)), at_y(b, gb.unwrap_or(top)), at_y(b, top), at_y(a, top), colour);
    }
    for t in triangulate(outline) {
        m.tri(at_y(t[0], top), at_y(t[1], top), at_y(t[2], top), colour);
    }
    odd
}

/// What was built, for the log line and the landmark's stats.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Report {
    pub rings: usize,
    pub drawn: usize,
    /// Drawn rings by roof:shape tag.
    pub drawn_by_shape: BTreeMap<String, usize>,
    /// Every ring by roof:shape tag (`none` for an untagged one).
    pub by_shape: BTreeMap<String, usize>,
    /// Rings left out, by reason.
    pub left_out: BTreeMap<String, usize>,
    pub podium_top: f64,
    pub highest_top: f64,
    /// Outline vertices whose ground is off the grid or above the podium top.
    pub podium_odd_vertices: usize,
    /// How far (square metres) the podium top's earcut is from the outline's area.
    pub podium_fill_error_m2: f64,
    pub near_triangles: usize,
    pub far_triangles: usize,
    pub near_pieces: usize,
    pub far_pieces: usize,
}

impl Report {
    pub fn line(&self) -> String {
        let list = |m: &BTreeMap<String, usize>| m.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ");
        format!(
            "podium over the record's outline to {:.2} m ({} outline vertices off the ground or above the top); {} of {} rings drawn ({}), {} left out ({}); highest top {:.2} m; near {} / far {} triangles; no glass part (the file names none); no light; the collision world keeps the record's prism, an invisible volume",
            self.podium_top,
            self.podium_odd_vertices,
            self.drawn,
            self.rings,
            list(&self.drawn_by_shape),
            self.rings - self.drawn,
            list(&self.left_out),
            self.highest_top,
            self.near_triangles,
            self.far_triangles
        )
    }
}

/// The landmark's id: the file's name in lower case, its spaces as hyphens.
pub fn id_of(o: &OperaHouse) -> String {
    o.name.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

/// The near and far meshes and the report. None when the file gives the podium no top.
pub fn meshes(o: &OperaHouse, ground: &dyn Fn(f64, f64) -> Option<f64>, table: &ShellStandards) -> Option<([MeshArrays; 2], MeshArrays, Report)> {
    let top = o.podium.top?;
    let stone = srgb_hex(0x8c8a84);
    let tile = srgb_hex(0xd8d6cf);
    let outline = pairs(&o.outline);
    let mut report = Report { rings: o.rings.len(), podium_top: top, highest_top: top, ..Default::default() };
    let (mut near_podium, mut near_shells, mut far) = (MeshArrays::new("podium"), MeshArrays::new("shells"), MeshArrays::new("far"));
    report.podium_odd_vertices = podium(&mut near_podium, &outline, top, ground, stone);
    report.podium_fill_error_m2 = (triangulate(&outline).iter().map(tri_area).sum::<f64>() - signed_area(&outline).abs()).abs();
    podium(&mut far, &outline, top, ground, stone);
    for r in &o.rings {
        *report.by_shape.entry(r.roof_shape.clone().unwrap_or_else(|| "none".into())).or_default() += 1;
        match shell_of(r, top) {
            Shell::LeftOut(why) => *report.left_out.entry(why).or_default() += 1,
            Shell::Drawn { surface, base, rise, ring, tris } => {
                report.drawn += 1;
                *report.drawn_by_shape.entry(r.roof_shape.clone().unwrap_or_default()).or_default() += 1;
                report.highest_top = report.highest_top.max(base + rise);
                report.near_pieces = report.near_pieces.max(pieces(&tris, table.lane_w));
                report.far_pieces = report.far_pieces.max(pieces(&tris, table.lane_w * FAR_STEPS));
                loft(&mut near_shells, &surface, base, rise, &ring, &tris, table.lane_w, tile);
                loft(&mut far, &surface, base, rise, &ring, &tris, table.lane_w * FAR_STEPS, tile);
            }
        }
    }
    report.near_triangles = near_podium.triangles() + near_shells.triangles();
    report.far_triangles = far.triangles();
    Some(([near_podium, near_shells], far, report))
}

/// The Opera House as a landmark: its podium and shells near, a far draw of
/// coarser facets, no light and no collider box.
pub fn landmark(o: &OperaHouse, ground: &dyn Fn(f64, f64) -> Option<f64>, table: &ShellStandards) -> Result<(Landmark, Report)> {
    let t0 = std::time::Instant::now();
    let Some(([near_podium, near_shells], far, report)) = meshes(o, ground, table) else {
        anyhow::bail!("{}: the landmarks file gives the podium no top", o.name);
    };
    let frozen = |m: &MeshArrays, name: &str| merge(name, &[&m.freeze()]);
    let plain = far_material();
    let stone = crate::data::Material { surface: Some("concrete".into()), ..far_material() };
    let draws = vec![
        Draw { key: "podium".into(), role: Role::Near, material: stone, mesh: frozen(&near_podium, "podium") },
        Draw { key: "shells".into(), role: Role::Near, material: plain.clone(), mesh: frozen(&near_shells, "shells") },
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
    let landmark = Landmark {
        id: id_of(o),
        name: o.name.clone(),
        version: crate::city_set::VERSION.into(),
        anchor: area_centroid(&pairs(&o.outline)),
        box_min: mn,
        box_max: mx,
        draws,
        colliders: vec![],
        stats: serde_json::to_value(&report)?,
        build_ms: t0.elapsed().as_secs_f64() * MS_A_SECOND,
    };
    Ok((landmark, report))
}
