//! Dead ends of a city's structures built from a file of its own
//! (`contract::CityStructures`; Sydney under `--city-landmarks`).
//!
//! Such a file holds the grade-separated ways a builder kept; a way it
//! left out (a tunnel, a way cut by the extent, a way through a building)
//! and a chain the solve holds leave the deck beside them ending where
//! nothing continues it. Each such end of a built deck or open road is a
//! dead end: a barrier of the standards table's height and base width
//! (`section::Dims`: the deck's own edge barrier) stands across it, from
//! one edge barrier's outer face to the other's, its outer face flush with
//! the end. It is drawn and collided as the structures' own concrete
//! (`walls::Kind::End`), so a body or a car on the deck is stopped at the
//! end it would otherwise leave through the air.
//!
//! An end is dead when it meets nothing (`EndKind::Free`), or meets only
//! chains that are not built (`EndKind::Shared`, `EndKind::Landmark` with no
//! built chain at its node). A paved end meets the street and is open.
//!
//! San Francisco's export has free ends too (where a freeway leaves the
//! city's extent); they are as they were: this file is reached only for a
//! city with a structures file of its own.

use crate::section::Dims;
use crate::walls::{Kind, Sec, Wall};
use crate::{Chain, ChainKind, EndKind};

/// One dead end: the chain, which of its ends, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct DeadEnd {
    pub chain: u32,
    /// 0 the start, 1 the end.
    pub end: u8,
    /// The end's centre (plan) and the deck top there.
    pub at: [f64; 2],
    pub y: f64,
    /// The unit direction out past the end (plan).
    pub out: [f64; 2],
    /// Half the barrier's length across the deck.
    pub half: f64,
    /// What the end met.
    pub met: EndKind,
}

/// Every dead end of the built decks and open roads of `chains`, by chain then end.
pub(crate) fn dead_ends(chains: &[Chain], dims: &Dims) -> Vec<DeadEnd> {
    let built_at = |node: u32, but: u32| chains.iter().any(|d| d.id != but && d.is_built() && d.ends.iter().any(|e| e.node == node));
    let mut out = vec![];
    for c in chains.iter().filter(|c| c.is_built() && matches!(c.kind, ChainKind::Deck | ChainKind::Below) && c.heights.len() == c.stations.len()) {
        for e in [0u8, 1] {
            let end = &c.ends[usize::from(e)];
            let dead = match end.kind {
                EndKind::Paved => false,
                EndKind::Free => true,
                EndKind::Shared | EndKind::Landmark => !built_at(end.node, c.id),
            };
            if !dead {
                continue;
            }
            let s = if e == 0 { f64::default() } else { c.length() };
            let f = c.frame(s);
            let sign = if e == 0 { -f64::from(1u8) } else { f64::from(1u8) };
            out.push(DeadEnd { chain: c.id, end: e, at: [f.x, f.z], y: c.y_at(s), out: [f.tx * sign, f.tz * sign], half: c.half_at(s) + dims.barrier_base, met: end.kind });
        }
    }
    out
}

/// The barrier across each dead end, in its chain's tint and era
/// (`tint_of`: the chain's sweep, None for a chain that draws nothing).
pub(crate) fn walls(ends: &[DeadEnd], dims: &Dims, tint_of: &dyn Fn(u32) -> Option<(u8, [u8; 3])>) -> Vec<Wall> {
    ends.iter()
        .filter_map(|d| {
            let (era, rgb) = tint_of(d.chain)?;
            // across the deck, left of `out` to right of it; the face a barrier's base inside the end.
            let n = [-d.out[1], d.out[0]];
            let sec = |u: f64, s: f64| Sec { p: [d.at[0] + n[0] * u - d.out[0] * dims.barrier_base, d.at[1] + n[1] * u - d.out[1] * dims.barrier_base], o: d.out, s, edge: d.y, top: d.y + dims.barrier_h, foot: d.y, thick: dims.barrier_base };
            Some(Wall { kind: Kind::End, era, rgb, secs: vec![sec(-d.half, f64::default()), sec(d.half, d.half + d.half)] })
        })
        .collect()
}
