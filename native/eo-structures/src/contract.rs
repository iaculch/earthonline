//! Loading a city's drawn-street contract: the one place outside eo-street
//! that decides which file a street world is built from.
//!
//! eo-street's own `StreetCity::load` reads the export frozen beside it, San
//! Francisco's, and nothing else. Which contract a city has is the city's
//! definition (`eo_data::city::CityId::street_contract`): the frozen export,
//! a file of the city's own data folder, or none. [`load`] follows it for
//! this process's city, through `StreetCity::load_gz` and
//! `StreetCity::apply_ground_scale`, exactly the two steps
//! `StreetCity::load` takes; a city without a contract gets that function's
//! error, and never another city's streets. [`load_file`] reads a contract
//! by its path, for a test or a tool.
//!
//! Every host that builds a street world (eo-app, eo-player's ground,
//! eo-props' loader) starts here; a source scan in eo-app's tests
//! (`tests/street_contract_seam.rs`) keeps `StreetCity::load` and
//! `StreetCity::available` out of every other crate's `src`.
//!
//! The street options (`eo_street::StreetOptions`) are the ones compiled
//! into eo-street for every city. A city whose contract needs some of them
//! set differently gets [`OptionEdit`]s here, applied to the loaded options,
//! and [`option_tag`] names what they changed, so a cache that stands on the
//! street surface (the kit tiles: eo-render `kit::inputs_key_with`) is keyed
//! by it. No city has an edit today: the tag is empty and every key is as it
//! was.
//!
//! A city may also name a file of grade-separated road segments apart from
//! its contract (`eo_data::CityId::structures_file`; Sydney's, whose
//! contract holds the at-grade streets alone). [`load`] appends that file's
//! segments, every one `separated`, behind the contract's own when the
//! city's landmark set asks for them ([`CityStructures::of_process`]: the
//! harbour bridge's carried carriageways under its part switch, every other
//! segment under the viaducts'). The street plan paves no separated segment
//! (`paveGradeSeparated` is off), so the street built from the longer list
//! is the one built from the contract alone until the structures ask it for
//! joins; eo-structures gathers its chains from the appended segments
//! exactly as it gathers San Francisco's from the export. With neither part
//! on nothing is read and nothing is appended.

use anyhow::{Context, Result, bail};
use eo_data::city::StreetContract;
use eo_street::{StreetCity, StreetOptions};
use std::collections::BTreeSet;
use std::path::Path;

/// What a street world is built from.
pub struct Loaded {
    pub options: StreetOptions,
    pub city: StreetCity,
    /// What the edits changed in the options ([`option_tag`]); empty when
    /// nothing was changed.
    pub option_tag: String,
    /// The separated segments appended from the city's structures file
    /// ([`CityStructures`]): none for a city without one or with its parts off.
    pub appended: Appended,
}

/// How many segments of a city's structures file a load appended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Appended {
    /// On a way the city's landmark bridge carries.
    pub bridge: usize,
    /// Every other one.
    pub viaducts: usize,
    /// Read from the file and left out because their part is off.
    pub left_out: usize,
}

/// Which parts of a city's structures file a street world takes: the
/// segments of the ways its landmark bridge carries, and the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CityStructures {
    pub bridge: bool,
    pub viaducts: bool,
}

impl CityStructures {
    /// Neither part: the contract alone.
    pub const NONE: Self = Self { bridge: false, viaducts: false };

    /// This process's parts: the city's landmark set of its own data
    /// (`eo_landmarks::features::city_feature`: the opt-in, the part
    /// switches, `--no-landmarks`), for a city that names a structures file.
    /// Neither for San Francisco or with the opt-in off. The bridge's
    /// carried carriageways only while its deck is built
    /// (`eo_landmarks::city_set::bridge_deck_built`): while the landmarks
    /// file holds the deck they are left out, as with the bridge off.
    pub fn of_process() -> Self {
        use eo_landmarks::features::{CityFeature, city_feature};
        if eo_data::city::structures_file().is_none() {
            return Self::NONE;
        }
        Self { bridge: eo_landmarks::city_set::bridge_deck_built(), viaducts: city_feature(CityFeature::Viaducts) }
    }

    pub fn any(self) -> bool {
        self.bridge || self.viaducts
    }
}

/// One change to the compiled street options for a city's contract. Each
/// names a public field of `StreetOptions` and adds one highway class to it;
/// no street dimension can be set this way.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OptionEdit {
    /// Add a class to `exclude_highways`: its segments are not drawn.
    ExcludeHighway(String),
    /// Add a class to `unmarked_highways`: its segments get no paint.
    UnmarkHighway(String),
}

/// The option edits of a contract source: none for the exported contract
/// (San Francisco's options are the compiled ones, untouched) and none yet
/// for a city file. A city whose contract needs one gets it here.
pub fn option_edits(source: StreetContract) -> Vec<OptionEdit> {
    match source {
        StreetContract::Exported | StreetContract::CityFile(_) => vec![],
    }
}

/// Apply `edits` to `o`. An edit that names a class the field already holds
/// changes nothing.
pub fn apply_edits(o: &mut StreetOptions, edits: &[OptionEdit]) {
    for e in edits {
        match e {
            OptionEdit::ExcludeHighway(h) => o.exclude_highways.insert(h.clone()),
            OptionEdit::UnmarkHighway(h) => o.unmarked_highways.insert(h.clone()),
        };
    }
}

/// The tag of options that differ from the compiled ones in a field an
/// [`OptionEdit`] can change: `street-options-v1` and, for each such field
/// in a fixed order, its name and the sorted classes it gained or lost.
/// Empty when none differs, so a key that takes it is unchanged. It reads
/// the options as they are, whoever changed them, so it is the same for the
/// options [`load`] returns and for those of the street world built from
/// them (`StreetWorld::o`).
pub fn option_tag(o: &StreetOptions) -> Result<String> {
    let base = StreetOptions::load().context("the compiled street options")?;
    let mut parts = vec![];
    for (name, now, was) in [("exclude_highways", &o.exclude_highways, &base.exclude_highways), ("unmarked_highways", &o.unmarked_highways, &base.unmarked_highways)] {
        let added: BTreeSet<&str> = now.difference(was).map(String::as_str).collect();
        let removed: BTreeSet<&str> = was.difference(now).map(String::as_str).collect();
        if added.is_empty() && removed.is_empty() {
            continue;
        }
        let list = |sign: &str, set: &BTreeSet<&str>| set.iter().map(|h| format!("{sign}{h}")).collect::<Vec<_>>();
        parts.push(format!("{name}={}", [list("+", &added), list("-", &removed)].concat().join(",")));
    }
    Ok(if parts.is_empty() { String::new() } else { format!("street-options-v1:{}", parts.join(";")) })
}

/// The contract and options of this process's city
/// (`eo_data::city::street_contract`): San Francisco's frozen export with
/// the compiled options, as `StreetOptions::load` and `StreetCity::load`
/// gave them; a city's own contract file with its edits; an error that names
/// the city for a city without a contract (a caller that can run without
/// streets asks `eo_data::city::drawn_streets` first).
pub fn load() -> Result<Loaded> {
    load_with(CityStructures::of_process())
}

/// [`load`] with the parts of the city's structures file named by the
/// caller (a test, or a tool that compares them).
pub fn load_with(parts: CityStructures) -> Result<Loaded> {
    let Some(source) = eo_data::city::street_contract() else {
        // the words of `StreetCity::load`, which a city without a contract has always been told.
        anyhow::bail!("city {}: no drawn-street contract for this city (run without streets; the contract beside eo-street is San Francisco's)", eo_data::city::name());
    };
    let path = match source {
        // where eo-street reads it: no repository needs finding.
        StreetContract::Exported => eo_data::native_dir().join(eo_data::city::EXPORTED_STREET_CONTRACT),
        StreetContract::CityFile(_) => {
            let paths = eo_data::DataPaths::discover()?;
            source.file(&paths.city, &paths.repo_root)
        }
    };
    let mut loaded = load_file(&path, &option_edits(source))?;
    if parts.any() {
        loaded.appended = append_structures(&mut loaded.city, parts)?;
    }
    Ok(loaded)
}

/// Append the separated segments of this process's city's structures file
/// to `city` (already on the ground plan), by `parts`. The bridge's
/// segments are those on a way the city's landmarks file lists as a
/// carriageway its bridge carries (`eo_landmarks::city_set`); a city whose
/// landmarks file has no bridge has none. A segment that is not `separated`
/// is an error: the file is the structures' alone, and a paved segment in
/// it would change the street.
fn append_structures(city: &mut StreetCity, parts: CityStructures) -> Result<Appended> {
    let paths = eo_data::DataPaths::discover()?;
    let Some(kind) = paths.city.structures_file() else { return Ok(Appended::default()) };
    let file = paths.city_file(kind);
    let mut more = StreetCity::load_gz(&file)?;
    more.apply_ground_scale();
    let carried = crate::city_decks::carried_ways(&paths)?;
    let mut n = Appended::default();
    for seg in more.segments {
        if !seg.separated {
            bail!("{}: segment {} is not grade-separated", file.display(), seg.id);
        }
        let on_bridge = seg.street_id.as_deref().is_some_and(|s| carried.contains(crate::way_key(s)));
        let (take, count) = if on_bridge { (parts.bridge, &mut n.bridge) } else { (parts.viaducts, &mut n.viaducts) };
        if take {
            *count += 1;
            city.segments.push(seg);
        } else {
            n.left_out += 1;
        }
    }
    Ok(n)
}

/// The contract file at `path` (gzip JSON, the schema `StreetCity::load_gz`
/// reads) on this process's ground plan, with the compiled options under
/// `edits`.
pub fn load_file(path: &Path, edits: &[OptionEdit]) -> Result<Loaded> {
    let mut options = StreetOptions::load()?;
    apply_edits(&mut options, edits);
    let mut city = StreetCity::load_gz(path)?;
    city.apply_ground_scale();
    let option_tag = option_tag(&options)?;
    Ok(Loaded { options, city, option_tag, appended: Appended::default() })
}
