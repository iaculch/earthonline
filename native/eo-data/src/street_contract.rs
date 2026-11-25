//! Which ways a city's own drawn-street contract draws.
//!
//! The contract itself (eo-street's `StreetCity`) is read by eo-street; this
//! module reads only the one thing a crate below eo-street needs from it:
//! the survey way each segment was cut from, so the simulation (eo-sim, which
//! depends on this crate alone) runs traffic on the ways that have a drawn
//! street and on no other. Where a contract comes from is the city's
//! definition (`city::CityId::street_contract`).
//!
//! A segment names its way in `sid`, `<prefix>-<way id>` (San Francisco's
//! export writes `sf-street-<way id>`): the way id is the digits after the
//! last hyphen, and it is the `id` of a road of the city file
//! (`sim_source::SimRoad::id`).

use crate::DataPaths;
use crate::city::StreetContract;
use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Deserialize)]
struct Segments {
    segments: Vec<SegmentWay>,
}

#[derive(Deserialize)]
struct SegmentWay {
    sid: Option<String>,
}

/// The way id a segment's `sid` names: the digits after its last hyphen
/// (the whole text when it has none). None when that is not a run of digits.
pub fn way_of_street_id(sid: &str) -> Option<&str> {
    let id = sid.rsplit('-').next().unwrap_or(sid);
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

/// The ways the contract file at `path` draws: the way id of every segment
/// ([`way_of_street_id`]). A segment with no `sid`, or one that names no way,
/// is an error that names the file and the segment: such a street could be
/// tied to no road, so nothing could say whether traffic belongs on it.
pub fn drawn_way_ids_in(path: &Path) -> Result<BTreeSet<String>> {
    let bytes = crate::read_maybe_gzip(path)?;
    let raw: Segments = serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display()))?;
    let mut ids = BTreeSet::new();
    for (i, s) in raw.segments.iter().enumerate() {
        let sid = s.sid.as_deref().ok_or_else(|| anyhow!("{}: segment {i} has no \"sid\" (the way it was cut from)", path.display()))?;
        match way_of_street_id(sid) {
            Some(id) if ids.contains(id) => {}
            Some(id) => {
                ids.insert(id.to_string());
            }
            None => bail!("{}: segment {i} has \"sid\" \"{sid}\", which names no way id", path.display()),
        }
    }
    Ok(ids)
}

/// The ways the contract `contract` of the city `paths` names draws, for a
/// rule that leaves the others out. None for the exported contract (San
/// Francisco: every way keeps its traffic, as it always has, and the file is
/// not read) and for a city without a contract (it draws its ways as plain
/// ribbons, and they keep theirs). Some for a city's own contract file.
pub fn drawn_way_ids_of(paths: &DataPaths, contract: Option<StreetContract>) -> Result<Option<BTreeSet<String>>> {
    match contract {
        Some(c @ StreetContract::CityFile(_)) => Ok(Some(drawn_way_ids_in(&c.file(&paths.city, &paths.repo_root))?)),
        Some(StreetContract::Exported) | None => Ok(None),
    }
}

/// [`drawn_way_ids_of`] for the contract of the city's own definition.
pub fn drawn_way_ids(paths: &DataPaths) -> Result<Option<BTreeSet<String>>> {
    drawn_way_ids_of(paths, paths.city.street_contract())
}
