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
//!
//! Pedestrian streets (`--pedestrian-streets`, `EO_PEDESTRIAN_STREETS=1`;
//! off by default; `--no-pedestrian-streets` or `EO_NO_PEDESTRIAN_STREETS=1`
//! always wins) are the segments of the highway classes a contract declares
//! drawn flush, without a kerbed carriageway ([`pedestrian_streets`]). While
//! they are off, [`load_file`] (and so [`load`]) strips every segment of
//! those classes before it returns, so every consumer of the loaded list
//! (the street plan, the props' frontage, the joins, the agents, the
//! player's ground) sees the list it saw before the switch existed. While
//! they are on, each declared class gets [`OptionEdit::FlushHighway`] and
//! [`OptionEdit::UnmarkHighway`], so eo-street draws its segments as a
//! kerbless paved surface with no lane or junction paint, and
//! [`option_tag`] names both. A contract declares its flush classes in the
//! optional top-level `flushHighways` (`StreetCity::parse_with_flush`);
//! San Francisco's frozen export has none, so its list is empty, the strip
//! removes nothing and its options and tag are untouched in every state.

use anyhow::{Context, Result, bail};
use eo_data::city::StreetContract;
use eo_street::{StreetCity, StreetOptions};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The opt-in to pedestrian streets on a command line.
pub const PEDESTRIAN_STREETS_SWITCH: &str = "--pedestrian-streets";
/// The kill switch: pedestrian streets off whatever else asks for them.
pub const NO_PEDESTRIAN_STREETS_SWITCH: &str = "--no-pedestrian-streets";
/// The opt-in in the environment (tests, eo-server): exactly `1`.
pub const PEDESTRIAN_STREETS_ENV: &str = "EO_PEDESTRIAN_STREETS";
/// The kill switch in the environment: exactly `1`.
pub const NO_PEDESTRIAN_STREETS_ENV: &str = "EO_NO_PEDESTRIAN_STREETS";

static PEDESTRIAN_ON: AtomicBool = AtomicBool::new(false);
static PEDESTRIAN_OFF: AtomicBool = AtomicBool::new(false);

/// Where a pedestrian-streets setting came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The command line (or [`set_pedestrian_switches`]).
    Switch,
    /// The environment.
    Environment,
}

fn env_is_one(name: &str) -> bool {
    std::env::var(name).ok().as_deref().map(str::trim) == Some("1")
}

/// Set the two switches of this process: `on` is `--pedestrian-streets`,
/// `off` is `--no-pedestrian-streets`. Both false leaves the environment to
/// decide. Read before any contract is loaded.
pub fn set_pedestrian_switches(on: bool, off: bool) {
    PEDESTRIAN_ON.store(on, Ordering::Relaxed);
    PEDESTRIAN_OFF.store(off, Ordering::Relaxed);
}

/// Read both switches from a command line (a line without them changes nothing).
pub fn apply_pedestrian_switches(args: &[String]) {
    let has = |name: &str| args.iter().any(|a| a == name);
    if has(PEDESTRIAN_STREETS_SWITCH) {
        PEDESTRIAN_ON.store(true, Ordering::Relaxed);
    }
    if has(NO_PEDESTRIAN_STREETS_SWITCH) {
        PEDESTRIAN_OFF.store(true, Ordering::Relaxed);
    }
}

/// Whether pedestrian streets were asked for, and how. None by default.
pub fn pedestrian_streets_asked() -> Option<Asked> {
    if PEDESTRIAN_ON.load(Ordering::Relaxed) {
        Some(Asked::Switch)
    } else if env_is_one(PEDESTRIAN_STREETS_ENV) {
        Some(Asked::Environment)
    } else {
        None
    }
}

/// Whether the kill switch is set, and how. It wins over any opt-in.
pub fn pedestrian_streets_refused() -> Option<Asked> {
    if PEDESTRIAN_OFF.load(Ordering::Relaxed) {
        Some(Asked::Switch)
    } else if env_is_one(NO_PEDESTRIAN_STREETS_ENV) {
        Some(Asked::Environment)
    } else {
        None
    }
}

/// Whether this process keeps the contract's flush classes: asked for and
/// not refused. Off by default.
pub fn pedestrian_streets() -> bool {
    pedestrian_streets_refused().is_none() && pedestrian_streets_asked().is_some()
}

/// The one line a run says about pedestrian streets, whatever their state.
pub fn pedestrian_streets_line() -> String {
    let words = |a: Asked, switch: &str, env: &str| match a {
        Asked::Switch => switch.to_string(),
        Asked::Environment => format!("{env}=1"),
    };
    match (pedestrian_streets_asked(), pedestrian_streets_refused()) {
        (asked, Some(r)) => format!(
            "streets: pedestrian streets off ({} wins{}): every segment of a flush class is left out of the loaded contract",
            words(r, NO_PEDESTRIAN_STREETS_SWITCH, NO_PEDESTRIAN_STREETS_ENV),
            asked.map(|a| format!(" over {}", words(a, PEDESTRIAN_STREETS_SWITCH, PEDESTRIAN_STREETS_ENV))).unwrap_or_default()
        ),
        (Some(a), None) => format!("streets: pedestrian streets on ({}): the contract's flush classes are kept ({NO_PEDESTRIAN_STREETS_SWITCH} turns them off)", words(a, PEDESTRIAN_STREETS_SWITCH, PEDESTRIAN_STREETS_ENV)),
        (None, None) => format!("streets: pedestrian streets off (the default; {PEDESTRIAN_STREETS_SWITCH} or {PEDESTRIAN_STREETS_ENV}=1 turns them on)"),
    }
}

/// How this build's contract parse reads a coordinate, for digests that
/// must say which parse they hashed. serde_json's `float_roundtrip` feature
/// is unified per cargo invocation: it is on when a selected crate's
/// dev-dependencies ask for it (eo-props, eo-sim, eo-landmarks, eo-water do)
/// and off in the game's build (`cargo build --release`), where serde_json
/// takes its faster parse that can miss the nearest f64 by an ulp. Both
/// parses are correct to their own spec; a plan built from them can differ
/// in the last bits. The probe sends 4,096 seventeen-digit coordinates
/// through `StreetCity::from_json` and counts those that differ from
/// `str::parse`, which is correctly rounded.
pub fn contract_float_parse_line() -> String {
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut texts = Vec::with_capacity(4096);
    for _ in 0..4096 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let int = (seed >> 40) % 20_000;
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let frac = (seed >> 11) % 10_000_000_000_000;
        let sign = if seed & 1 == 0 { "" } else { "-" };
        texts.push(format!("{sign}{int}.{frac:013}"));
    }
    let json = format!("{{\"segments\":[],\"intersections\":[],\"continental\":[{}]}}", texts.join(","));
    let parsed = match StreetCity::from_json(json.as_bytes()) {
        Ok(c) => c.continental.iter().flat_map(|q| [q[0], q[1]]).collect::<Vec<f64>>(),
        Err(e) => return format!("contract float parse: probe failed ({e})"),
    };
    let off = texts.iter().zip(&parsed).filter(|(t, v)| t.parse::<f64>().map(|x| x.to_bits() != v.to_bits()).unwrap_or(true)).count();
    if off == 0 {
        "contract float parse: exact (serde_json float_roundtrip on; NOT the game's parse)".to_string()
    } else {
        format!("contract float parse: fast ({off} of {} probes an ulp off; serde_json float_roundtrip off, as the game builds)", texts.len())
    }
}

/// Remove every segment whose highway class is in `flush` from `city`;
/// returns how many went. An empty list removes nothing and leaves the
/// list exactly as it was.
pub fn strip_flush(city: &mut StreetCity, flush: &[String]) -> usize {
    if flush.is_empty() {
        return 0;
    }
    let before = city.segments.len();
    city.segments.retain(|s| !flush.iter().any(|h| *h == s.highway));
    before - city.segments.len()
}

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
    /// The highway classes the contract declares drawn flush (pedestrian
    /// streets, its `flushHighways`): empty for a contract without the key.
    pub flush_highways: Vec<String>,
    /// Segments of those classes left out because pedestrian streets are
    /// off ([`pedestrian_streets`]); 0 while they are on.
    pub flush_stripped: usize,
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
    /// Add a class to `flush_highways`: its segments are drawn flush, a
    /// paved surface at kerb-top level with no kerbed carriageway and no
    /// junction paint, though the class is excluded. [`load_file`] gives it
    /// (with [`OptionEdit::UnmarkHighway`]) for each class a contract
    /// declares, while pedestrian streets are on; no source's
    /// [`option_edits`] carries it.
    FlushHighway(String),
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
            OptionEdit::FlushHighway(h) => o.flush_highways.insert(h.clone()),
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
    for (name, now, was) in [
        ("exclude_highways", &o.exclude_highways, &base.exclude_highways),
        ("unmarked_highways", &o.unmarked_highways, &base.unmarked_highways),
        // empty in the compiled options and in every load that declares no
        // flush class or keeps pedestrian streets off: no part.
        ("flush_highways", &o.flush_highways, &base.flush_highways),
    ] {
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
/// reads) as [`load_parsed`] takes it.
pub fn load_file(path: &Path, edits: &[OptionEdit]) -> Result<Loaded> {
    let (city, flush_highways) = StreetCity::load_gz_with_flush(path)?;
    load_parsed(city, flush_highways, edits)
}

/// A parsed contract and the flush classes it declares
/// (`StreetCity::parse_with_flush`), put on this process's ground plan,
/// with the compiled options under `edits`. While pedestrian streets are
/// off ([`pedestrian_streets`]) every segment of a declared class is
/// stripped ([`strip_flush`]) and the options are as `edits` leave them;
/// while they are on, each declared class is kept and gets
/// [`OptionEdit::FlushHighway`] and [`OptionEdit::UnmarkHighway`]. With no
/// class declared both states are the load before the switch existed.
pub fn load_parsed(mut city: StreetCity, flush_highways: Vec<String>, edits: &[OptionEdit]) -> Result<Loaded> {
    let mut options = StreetOptions::load()?;
    apply_edits(&mut options, edits);
    city.apply_ground_scale();
    let on = pedestrian_streets();
    let flush_stripped = if on { 0 } else { strip_flush(&mut city, &flush_highways) };
    if on {
        let flush: Vec<OptionEdit> = flush_highways.iter().flat_map(|h| [OptionEdit::FlushHighway(h.clone()), OptionEdit::UnmarkHighway(h.clone())]).collect();
        apply_edits(&mut options, &flush);
    }
    let option_tag = option_tag(&options)?;
    Ok(Loaded { options, city, option_tag, appended: Appended::default(), flush_highways, flush_stripped })
}
