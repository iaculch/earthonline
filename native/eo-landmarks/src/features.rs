//! The waterfront corridor's kill switches (`eo-app --no-<feature>`): each
//! restores the previous output when off. Process-wide, set once at start-up
//! before the landmark set is built (as `eo_agents::motion::set_enabled`).

use std::sync::atomic::{AtomicBool, Ordering};

/// Whether this process's city has the landmark set
/// (`eo_data::city::Pack::Landmarks`: San Francisco). A city without it has
/// no landmark, no claimed record and none of the corridor's features below,
/// whatever their switches say.
pub fn landmarks_pack() -> bool {
    eo_data::city::has(eo_data::city::Pack::Landmarks)
}

/// The opt-in switch of a city's landmark set built from its own data file
/// (`eo_data::CityId::landmarks_file`: Sydney's harbour bridge, viaducts,
/// Opera House and quay edge). Off by default: the set becomes a default
/// only under the conditions of AGENTS.md "Kill switches".
pub const CITY_LANDMARKS_SWITCH: &str = "--city-landmarks";
/// The same opt-in from the environment (`EO_CITY_LANDMARKS=1`), for a test
/// or a process started without the switch; any other value is off.
pub const CITY_LANDMARKS_ENV: &str = "EO_CITY_LANDMARKS";

/// The parts of a city's landmark set, each with its own kill switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CityFeature {
    /// The harbour bridge: arch, pylons, deck and approach spans.
    HarbourBridge,
    /// The grade-separated road structures the at-grade street contract left out.
    Viaducts,
    /// The Opera House's podium and shells in place of its record's kit block.
    OperaHouse,
    /// The quay wall, promenade edge and wharf decks.
    QuayEdge,
}

impl CityFeature {
    pub const ALL: [CityFeature; 4] = [CityFeature::HarbourBridge, CityFeature::Viaducts, CityFeature::OperaHouse, CityFeature::QuayEdge];

    /// The switch that turns the part off (with the opt-in on).
    pub fn switch(self) -> &'static str {
        match self {
            CityFeature::HarbourBridge => "--no-harbour-bridge",
            CityFeature::Viaducts => "--no-viaducts",
            CityFeature::OperaHouse => "--no-opera-house",
            CityFeature::QuayEdge => "--no-quay-edge",
        }
    }

    /// The part's name in a message.
    pub fn words(self) -> &'static str {
        match self {
            CityFeature::HarbourBridge => "the harbour bridge",
            CityFeature::Viaducts => "the viaducts",
            CityFeature::OperaHouse => "the Opera House",
            CityFeature::QuayEdge => "the quay edge",
        }
    }
}

/// The five switches of a city's landmark set, as eo-app and eo-server accept them.
pub const CITY_SWITCHES: [&str; 5] = [CITY_LANDMARKS_SWITCH, "--no-harbour-bridge", "--no-viaducts", "--no-opera-house", "--no-quay-edge"];

static CITY_LANDMARKS: AtomicBool = AtomicBool::new(false);
static CITY_LANDMARKS_ALLOWED: AtomicBool = AtomicBool::new(true);
static CITY_FEATURES: [AtomicBool; 4] = [AtomicBool::new(true), AtomicBool::new(true), AtomicBool::new(true), AtomicBool::new(true)];

/// Where the opt-in came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptIn {
    /// `--city-landmarks`.
    Switch,
    /// `EO_CITY_LANDMARKS=1`.
    Environment,
}

impl OptIn {
    pub fn words(self) -> &'static str {
        match self {
            OptIn::Switch => CITY_LANDMARKS_SWITCH,
            OptIn::Environment => "EO_CITY_LANDMARKS=1",
        }
    }
}

/// Whether the environment's value is the opt-in: exactly `1`.
pub fn city_landmarks_env_in(value: Option<&str>) -> bool {
    value.map(str::trim) == Some("1")
}

/// Whether a run asked for the city's landmark set, and how: the switch
/// (`set_city_landmarks`), else the environment. None by default.
pub fn city_landmarks_asked() -> Option<OptIn> {
    if CITY_LANDMARKS.load(Ordering::Relaxed) {
        Some(OptIn::Switch)
    } else if city_landmarks_env_in(std::env::var(CITY_LANDMARKS_ENV).ok().as_deref()) {
        Some(OptIn::Environment)
    } else {
        None
    }
}

pub fn set_city_landmarks(on: bool) {
    CITY_LANDMARKS.store(on, Ordering::Relaxed);
}

/// `--no-landmarks` and `--no-landmarks2` turn the city's set off whatever
/// the opt-in says (eo-app builds and claims its landmarks under both).
pub fn set_city_landmarks_allowed(on: bool) {
    CITY_LANDMARKS_ALLOWED.store(on, Ordering::Relaxed);
}

pub fn set_city_feature(f: CityFeature, on: bool) {
    CITY_FEATURES[f as usize].store(on, Ordering::Relaxed);
}

/// Whether `city` can have a landmark set of its own data: it names a
/// landmarks file and does not hold the landmark pack (a city with the pack,
/// San Francisco, keeps its compiled set and nothing here touches it).
pub fn city_landmarks_defined_for(city: &eo_data::CityId) -> bool {
    !city.has(eo_data::city::Pack::Landmarks) && city.landmarks_file().is_some()
}

/// Whether the landmark set of `city`'s own data is on: asked for
/// ([`city_landmarks_asked`]), not turned off with the landmarks
/// ([`set_city_landmarks_allowed`]) and defined for the city. Off by default.
pub fn city_landmarks_in(city: &eo_data::CityId) -> bool {
    CITY_LANDMARKS_ALLOWED.load(Ordering::Relaxed) && city_landmarks_asked().is_some() && city_landmarks_defined_for(city)
}

/// Whether the part `f` of `city`'s landmark set is on: the set is
/// ([`city_landmarks_in`]) and the part's own switch has not turned it off.
pub fn city_feature_in(city: &eo_data::CityId, f: CityFeature) -> bool {
    CITY_FEATURES[f as usize].load(Ordering::Relaxed) && city_landmarks_in(city)
}

/// [`city_landmarks_in`] for this process's city. A process whose packs are
/// pinned (a test running San Francisco's data without them) has none: the
/// city it names has no landmarks file.
pub fn city_landmarks() -> bool {
    !landmarks_pack() && eo_data::city::requested().is_ok_and(|c| city_landmarks_in(&c))
}

/// [`city_feature_in`] for this process's city.
pub fn city_feature(f: CityFeature) -> bool {
    CITY_FEATURES[f as usize].load(Ordering::Relaxed) && city_landmarks()
}

/// Read the five switches (and `--no-landmarks`, `--no-landmarks2`) from a
/// command line into the process's settings, before any thread starts. A
/// line without them changes nothing.
pub fn apply_city_switches(args: &[String]) {
    let has = |name: &str| args.iter().any(|a| a == name);
    if has(CITY_LANDMARKS_SWITCH) {
        set_city_landmarks(true);
    }
    if has("--no-landmarks") || has("--no-landmarks2") {
        set_city_landmarks_allowed(false);
    }
    for f in CityFeature::ALL {
        if has(f.switch()) {
            set_city_feature(f, false);
        }
    }
}

/// What a run says once about the opt-in, whether it came by the switch or
/// by the environment. None when it was not asked for. One line.
pub fn city_landmarks_line(city: &eo_data::CityId) -> Option<String> {
    city_landmarks_line_of(city, city_landmarks_asked()?, CITY_LANDMARKS_ALLOWED.load(Ordering::Relaxed), CityFeature::ALL.map(|f| CITY_FEATURES[f as usize].load(Ordering::Relaxed)))
}

/// [`city_landmarks_line`] over given settings: how it was asked, whether
/// the landmarks are allowed, and each part's switch in [`CityFeature::ALL`]'s order.
pub fn city_landmarks_line_of(city: &eo_data::CityId, asked: OptIn, allowed: bool, parts: [bool; 4]) -> Option<String> {
    let how = asked.words();
    if !city_landmarks_defined_for(city) {
        return Some(format!("city: {city} has no landmark set of its own data: {how} has no effect"));
    }
    if !allowed {
        return Some(format!("city: {city} landmark set asked for ({how}) and off: --no-landmarks and --no-landmarks2 turn it off"));
    }
    // the quay edge on builds its pier decks only: its wall is held out (`quay::WALL_HELD`).
    // The harbour bridge on builds its pylons only: Sydney's landmarks file holds its deck and
    // its arch (`bridge.held`, `city_set::Bridge::deck_held`); the only file with a bridge.
    let on_words = |f: CityFeature| match f {
        CityFeature::QuayEdge => format!("{} on (its pier decks; its wall held out)", f.words()),
        CityFeature::HarbourBridge => format!("{} on (its pylons; its deck and arch held out by the landmarks file)", f.words()),
        _ => format!("{} on", f.words()),
    };
    let list = CityFeature::ALL.iter().zip(parts).map(|(f, on)| if on { on_words(*f) } else { format!("{} off ({})", f.words(), f.switch()) }).collect::<Vec<_>>().join(", ");
    let built = match parts.iter().filter(|on| **on).count() {
        4 => "all four are built".to_string(),
        0 => "none of the four is built".to_string(),
        n => format!("{} of the four are built", ["", "one", "two", "three"][n]),
    };
    Some(format!("city: {city} landmark set on ({how}): {list}; {built}"))
}

static FERRY_BUILDING: AtomicBool = AtomicBool::new(true);

/// The Ferry Building (ferry_building.rs) in place of its record's plain box
/// (`--no-ferry-building`: the box, as before). Never in a city without the
/// landmark set.
pub fn ferry_building() -> bool {
    FERRY_BUILDING.load(Ordering::Relaxed) && landmarks_pack()
}

pub fn set_ferry_building(on: bool) {
    FERRY_BUILDING.store(on, Ordering::Relaxed);
}

static TRAM_TRACKS: AtomicBool = AtomicBool::new(true);
static QUAY_RAILING: AtomicBool = AtomicBool::new(true);

/// The streetcar rails of the corridor (tram.rs; `--no-tram-tracks`: none, as before).
pub fn tram_tracks() -> bool {
    TRAM_TRACKS.load(Ordering::Relaxed) && landmarks_pack()
}

pub fn set_tram_tracks(on: bool) {
    TRAM_TRACKS.store(on, Ordering::Relaxed);
}

/// The guard rail on the Embarcadero's quay wall (waterfront.rs `quay_railing`; `--no-quay-railing`: none, as before).
pub fn quay_railing() -> bool {
    QUAY_RAILING.load(Ordering::Relaxed)
}

pub fn set_quay_railing(on: bool) {
    QUAY_RAILING.store(on, Ordering::Relaxed);
}

static FERRY_BUILDING_DETAIL: AtomicBool = AtomicBool::new(true);
static RAIL_FINISH: AtomicBool = AtomicBool::new(true);
static CORRIDOR_PALMS: AtomicBool = AtomicBool::new(true);
static GUARD_DETAIL: AtomicBool = AtomicBool::new(true);
static PIER_SHEDS: AtomicBool = AtomicBool::new(true);

/// The Ferry Building's second pass (ferry_building.rs `Detail`): sandstone
/// ashlar at its course size, banded rustication, deep reveals, keystones,
/// modillion cornice, granite plinth, weathering, the tower's balustrades
/// (`--no-ferry-building-detail`: the first pass, as before).
pub fn ferry_building_detail() -> bool {
    FERRY_BUILDING_DETAIL.load(Ordering::Relaxed)
}

pub fn set_ferry_building_detail(on: bool) {
    FERRY_BUILDING_DETAIL.store(on, Ordering::Relaxed);
}

/// The rails' finish (tram.rs): a worn running band, oxidised gauge and field
/// sides and a grimed flangeway (`--no-rail-finish`: one bare-steel head, as before).
pub fn rail_finish() -> bool {
    RAIL_FINISH.load(Ordering::Relaxed)
}

pub fn set_rail_finish(on: bool) {
    RAIL_FINISH.store(on, Ordering::Relaxed);
}

/// The Canary Island date palms of the Embarcadero and the Ferry Building
/// plaza (palms.rs; `--no-corridor-palms`: none, as before).
pub fn corridor_palms() -> bool {
    CORRIDOR_PALMS.load(Ordering::Relaxed) && landmarks_pack()
}

pub fn set_corridor_palms(on: bool) {
    CORRIDOR_PALMS.store(on, Ordering::Relaxed);
}

/// The quay guard's second pass (waterfront.rs `quay_railing_with`): the
/// corridor's quay on its own top at the drawn carpet's level (`quay_lift`,
/// so the guard's 42 in stand over the walk, not over a raised shelf), a kick
/// plate on the coping, base plates, and pickets the wire pass draws
/// coverage-faded (`--no-guard-detail`: the first pass on the JS crest, as before).
pub fn guard_detail() -> bool {
    GUARD_DETAIL.load(Ordering::Relaxed)
}

pub fn set_guard_detail(on: bool) {
    GUARD_DETAIL.store(on, Ordering::Relaxed);
}

/// The Ferry Plaza's gate sheds as steel canopies over their gangway
/// pavilions (waterfront.rs `ferry_sheds`; `--no-pier-sheds`: the JS's boxes, as before).
pub fn pier_sheds() -> bool {
    PIER_SHEDS.load(Ordering::Relaxed)
}

pub fn set_pier_sheds(on: bool) {
    PIER_SHEDS.store(on, Ordering::Relaxed);
}

static RAIL_POLISH: AtomicBool = AtomicBool::new(true);

/// The rails' polish (tram.rs): the running band burnished bare steel
/// (metalness 1, roughness 0.2) and bituminous sealant joints either side of
/// each rail (`--no-rail-polish`: the second pass's worn band, as before).
pub fn rail_polish() -> bool {
    RAIL_POLISH.load(Ordering::Relaxed)
}

pub fn set_rail_polish(on: bool) {
    RAIL_POLISH.store(on, Ordering::Relaxed);
}

static FERRY_BUILDING_RELIEF: AtomicBool = AtomicBool::new(true);

/// The Ferry Building's third pass (ferry_building.rs `Relief`): the cornices'
/// occlusion on the wall under them, darker reveals, the glazing one pane per
/// light with its own room tone or a blind and at a near-mirror roughness,
/// frames standing proud of the glass round the fanlights too, and voussoirs
/// of their own tone in the archivolts (`--no-facade-relief`: the second pass, as before).
pub fn ferry_building_relief() -> bool {
    FERRY_BUILDING_RELIEF.load(Ordering::Relaxed)
}

pub fn set_ferry_building_relief(on: bool) {
    FERRY_BUILDING_RELIEF.store(on, Ordering::Relaxed);
}

static PALM_DETAIL: AtomicBool = AtomicBool::new(true);

/// The corridor palms' second pass (palms.rs): a tree well of decomposed
/// granite with its edge and the trunk's occlusion, root initials at the
/// foot, the leaf-base scars as a diamond lattice in the trunk, senescent
/// lower leaves and the spear, and unsurveyed palms varied in size and lean
/// (`--no-palm-detail`: the first pass, as before).
pub fn palm_detail() -> bool {
    PALM_DETAIL.load(Ordering::Relaxed)
}

pub fn set_palm_detail(on: bool) {
    PALM_DETAIL.store(on, Ordering::Relaxed);
}

/// The Golden Gate shore-ground pass (iteration 2) and its parts, read from
/// the command line (`eo-app --no-<name>`; main.rs passes the names through):
/// `--no-gg2-ground` turns every part off at once, restoring the ground,
/// beaches and waterfront as they were before the pass.
pub const SHORE_GROUND_SWITCHES: [&str; 7] = ["beach-sand-limit", "sand-albedo", "rocks", "riprap", "pier-lines", "ground-steps", "season-seam"];

/// The terrain-surface track's switch names (the roll-up first, full
/// `--no-` names); eo-app accepts them. `gg3_ground(<name without --no->)`
/// reads one; `--no-gg3-ground` and `--no-gg3` turn every part off.
pub const GG3_SWITCHES: &[&str] = &["--no-gg3-ground", "--no-facet-normal-fix", "--no-terrain-detail", "--no-terrain-materials", "--no-bluff-soil", "--no-bank-grade", "--no-sand-detail2"];

/// Whether the terrain-surface part `name` (a `GG3_SWITCHES` name without
/// `--no-`, not the roll-up) is on: off with `--no-<name>`, the roll-up
/// `--no-gg3-ground` or every track's `--no-gg3`.
pub fn gg3_ground(name: &str) -> bool {
    static ARGS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    gg3_ground_in(ARGS.get_or_init(|| std::env::args().collect()), name)
}

/// `gg3_ground` over a given argument list.
pub fn gg3_ground_in(args: &[String], name: &str) -> bool {
    debug_assert!(GG3_SWITCHES[1..].iter().any(|s| s.strip_prefix("--no-") == Some(name)), "unknown terrain-surface switch {name}");
    !args.iter().any(|a| a == "--no-gg3-ground" || a == "--no-gg3" || a.strip_prefix("--no-") == Some(name))
}

/// Whether the shore-ground part `name` (one of `SHORE_GROUND_SWITCHES`) is on.
pub fn shore_ground(name: &str) -> bool {
    static ARGS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    shore_ground_in(ARGS.get_or_init(|| std::env::args().collect()), name)
}

/// The native cache folder as eo-app's `cache_dir` finds it (`--no-cache`:
/// none; `--cache <dir>`; else `EO_NATIVE_CACHE`, else the workspace's
/// `cache`, as eo-assets `default_cache_dir`), read from the command line,
/// for the loads the landmark build repeats beside main.rs's (the shore field).
pub fn cache_dir() -> Option<std::path::PathBuf> {
    cache_dir_in(&std::env::args().collect::<Vec<_>>(), std::env::var_os("EO_NATIVE_CACHE"))
}

/// `cache_dir` over a given argument list and `EO_NATIVE_CACHE`.
pub fn cache_dir_in(args: &[String], env: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    if args.iter().any(|a| a == "--no-cache") {
        return None;
    }
    if let Some(i) = args.iter().position(|a| a == "--cache") {
        return args.get(i + 1).map(std::path::PathBuf::from);
    }
    Some(env.map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../cache")))
}

/// `shore_ground` over a given argument list.
pub fn shore_ground_in(args: &[String], name: &str) -> bool {
    debug_assert!(SHORE_GROUND_SWITCHES.contains(&name), "unknown shore-ground switch {name}");
    !args.iter().any(|a| a == "--no-gg2-ground" || a.strip_prefix("--no-") == Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shore_ground_switches_turn_off_alone_or_together() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for n in SHORE_GROUND_SWITCHES {
            assert!(shore_ground_in(&args(&["eo-app"]), n));
            assert!(!shore_ground_in(&args(&["eo-app", "--no-gg2-ground"]), n));
            assert!(!shore_ground_in(&args(&["eo-app", &format!("--no-{n}")]), n));
        }
        assert!(shore_ground_in(&args(&["eo-app", "--no-rocks"]), "riprap"));
    }

    #[test]
    fn the_terrain_surface_switches_turn_off_alone_or_together() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for full in &GG3_SWITCHES[1..] {
            let n = full.strip_prefix("--no-").unwrap();
            assert!(gg3_ground_in(&args(&["eo-app"]), n));
            assert!(!gg3_ground_in(&args(&["eo-app", "--no-gg3-ground"]), n));
            assert!(!gg3_ground_in(&args(&["eo-app", "--no-gg3"]), n));
            assert!(!gg3_ground_in(&args(&["eo-app", full]), n));
            // another part's switch, or round 2's roll-up, leaves it on
            assert!(gg3_ground_in(&args(&["eo-app", "--no-gg2-ground"]), n));
        }
        assert!(gg3_ground_in(&args(&["eo-app", "--no-terrain-detail"]), "facet-normal-fix"));
    }

    #[test]
    fn the_cache_folder_follows_the_app() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(cache_dir_in(&args(&["eo-app", "--no-cache"]), Some("e".into())), None);
        assert_eq!(cache_dir_in(&args(&["eo-app", "--cache", "c"]), Some("e".into())), Some("c".into()));
        assert_eq!(cache_dir_in(&args(&["eo-app"]), Some("e".into())), Some("e".into()));
        assert!(cache_dir_in(&args(&["eo-app"]), None).is_some_and(|p| p.ends_with("../cache")));
    }
}
