//! Which city this process runs: one city per process, chosen at start.
//!
//! The id comes from `EO_CITY` (eo-app and eo-server copy `--city <id>` into
//! it before any thread starts); unset or empty, it is [`DEFAULT`]. An id is
//! lowercase letters, digits and hyphens. A city in [`KNOWN`] is accepted as
//! it is; any other id only when its data folder `public/data/<id>/` exists,
//! so a mistyped id stops at start, before any data is read, instead of
//! loading another city's files.
//!
//! A city's files are `public/data/<id>/<id>-<kind>`, the pattern San
//! Francisco's files already follow (`public/data/sf/sf-city.json.gz`).

use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The environment variable that names the city.
pub const ENV: &str = "EO_CITY";
/// The city of a process that names none.
pub const DEFAULT: &str = "sf";
/// Sydney's id: the second city this build defines (the CBD window from
/// Central station north to Milsons Point, `public/data/sydney/`, built by
/// `scripts/world-data/build-city.py` and `build-terrain.py`).
pub const SYDNEY: &str = "sydney";
/// The cities this build knows without looking for their folder.
pub const KNOWN: &[&str] = &[DEFAULT, SYDNEY];
/// The longest id accepted.
pub const MAX_ID_LEN: usize = 32;

/// A validated city id (`sf`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CityId(String);

impl CityId {
    /// San Francisco, the default city.
    pub fn sf() -> Self {
        Self(DEFAULT.to_string())
    }

    /// An id of lowercase letters, digits and hyphens (the syntax only; see
    /// [`CityId::pick`] for whether the city exists).
    pub fn parse(id: &str) -> Result<Self> {
        if id.is_empty() || id.len() > MAX_ID_LEN {
            bail!("city id \"{id}\" must be 1 to {MAX_ID_LEN} characters");
        }
        if !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
            bail!("city id \"{id}\" may hold only lowercase letters, digits and hyphens");
        }
        Ok(Self(id.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this build knows the city without looking for its folder.
    pub fn is_known(&self) -> bool {
        KNOWN.contains(&self.0.as_str())
    }

    /// The city's data folder from the repository root, `public/data/<id>`
    /// (forward slashes: also the text a cache key or a message names it by).
    pub fn rel_dir(&self) -> String {
        format!("public/data/{}", self.0)
    }

    /// The city's file of one kind from the repository root,
    /// `public/data/<id>/<id>-<kind>`.
    pub fn rel_file(&self, kind: &str) -> String {
        format!("{}/{}-{kind}", self.rel_dir(), self.0)
    }

    /// The city's building-metadata packs from the repository root, in the
    /// order they are read (the first pack that records an id wins):
    /// `public/data/<id>/building-metadata/v1`, then `v1-pack`. A city may
    /// have neither; its buildings then have no recorded use or tenancy.
    pub fn building_metadata_rel_dirs(&self) -> [String; 2] {
        let dir = self.rel_dir();
        [format!("{dir}/building-metadata/v1"), format!("{dir}/building-metadata/v1-pack")]
    }

    /// Whether the city's footprint pack (`<id>-footprints.json.gz`) must be
    /// there: San Francisco's, whose building set is the extract merged with
    /// it. Any other city may have none (`City::load` then reads the
    /// extract's buildings alone).
    pub fn requires_footprint_pack(&self) -> bool {
        self.0 == DEFAULT
    }

    /// The projection this build pins for the city, where it has one: San
    /// Francisco's `Frame::sf()` (see there for why it is not read from the
    /// city file). None for every other city: its city file's `meta` is its
    /// projection (`Frame::load`).
    pub fn pinned_frame(&self) -> Option<crate::Frame> {
        (self.0 == DEFAULT).then(crate::Frame::sf)
    }

    /// Where this build places the city for the sun, the moon and the stars,
    /// where it says: San Francisco's [`Site::SF`], Sydney's
    /// [`Site::SYDNEY`]. None for every other city: its site follows its
    /// projection's centre ([`Site::of_frame`]).
    pub fn pinned_site(&self) -> Option<Site> {
        match self.0.as_str() {
            DEFAULT => Some(Site::SF),
            SYDNEY => Some(Site::SYDNEY),
            _ => None,
        }
    }

    /// The jurisdiction whose street standards govern the city, where this
    /// build defines the city: San Francisco's is California, Sydney's is New
    /// South Wales ("nsw"), which has no table of its own yet and reads
    /// California's under its one blanket record. It names the
    /// cited table the city reads (`standards::table_for`): the
    /// jurisdiction's own, or the one an approved 'jurisdiction table not
    /// yet authored' record lets it borrow. None for a city this build does
    /// not define, which then reads no table at all (`table_for` refuses
    /// it; only the generated test fixture is let through). A later city
    /// gets its jurisdiction here.
    pub fn jurisdiction(&self) -> Option<&'static str> {
        match self.0.as_str() {
            DEFAULT => Some("california"),
            SYDNEY => Some("nsw"),
            _ => None,
        }
    }

    /// How far the sea runs past the terrain grid on each side
    /// ([`SeaReach`]): San Francisco's, Sydney's ([`SeaReach::SYDNEY`]:
    /// none), else none, so the edge of a grid clipped inland is not drawn
    /// as open sea. A later city gets its own here.
    pub fn sea_reach(&self) -> SeaReach {
        match self.0.as_str() {
            DEFAULT => SeaReach::SF,
            SYDNEY => SeaReach::SYDNEY,
            _ => SeaReach::NONE,
        }
    }

    /// Where the city's drawn-street contract comes from
    /// ([`StreetContract`]): San Francisco's is the frozen export beside
    /// eo-street (`Pack::StreetContract`, which keeps meaning that file and
    /// no other); a city this build gives a contract file of its own names
    /// it here: Sydney's is `public/data/sydney/sydney-street-city.json.gz`,
    /// built from its city file (`scripts/world-data/build-streets.py`);
    /// None for every other city (the generated fixture, a city in a
    /// temporary root), which draws no streets, the state `--no-streets`
    /// gives. A later city gets its contract here.
    pub fn street_contract(&self) -> Option<StreetContract> {
        if self.has(Pack::StreetContract) {
            return Some(StreetContract::Exported);
        }
        match self.0.as_str() {
            SYDNEY => Some(StreetContract::CityFile(STREET_CONTRACT_KIND)),
            _ => None,
        }
    }

    /// Whether the city has a drawn-street contract of either kind
    /// ([`CityId::street_contract`]): its streets are on by default and
    /// `--no-streets` turns them off.
    pub fn drawn_streets(&self) -> bool {
        self.street_contract().is_some()
    }

    /// Whether the city's grade-separated roads (eo-structures:
    /// `--structures`, `--tunnels`) can be built: only over the exported
    /// contract, whose separated segments they read. A city on a contract
    /// file of its own has none until they are authored for it, and a city
    /// without a contract has no street world to build them over.
    pub fn structures_built(&self) -> bool {
        self.street_contract() == Some(StreetContract::Exported)
    }

    /// The city's landmarks file, by kind (`public/data/<id>/<id>-<kind>`),
    /// where this build gives the city one: Sydney's
    /// (`sydney-landmarks.json.gz`: the harbour bridge, the Opera House and
    /// the quay edge as a tracked builder writes them from the city's cleared
    /// data, `scripts/world-data/build-landmarks.py`). None for San
    /// Francisco, whose landmark set is its content pack
    /// (`Pack::Landmarks`, compiled into eo-landmarks), and for every other
    /// city. It names the file only: whether it is read is the opt-in of
    /// `eo_landmarks::features` (`--city-landmarks`), off by default.
    pub fn landmarks_file(&self) -> Option<&'static str> {
        (self.0 == SYDNEY).then_some(LANDMARKS_KIND)
    }

    /// The city's file of grade-separated road segments, by kind, where
    /// this build gives the city one: Sydney's (`sydney-structures.json.gz`:
    /// the separated segments its at-grade street contract leaves out, in
    /// the contract's own layout). None for San Francisco, whose separated
    /// segments are in its exported contract ([`CityId::structures_built`],
    /// which this does not change), and for every other city. As
    /// [`CityId::landmarks_file`], it names the file only.
    pub fn structures_file(&self) -> Option<&'static str> {
        (self.0 == SYDNEY).then_some(STRUCTURES_KIND)
    }

    /// The content packs this build holds for the city ([`Pack`]): all of
    /// them for San Francisco, none for any other city, whose loaders and
    /// tables then come back empty, off or on their documented neutral
    /// value. Sydney's list is [`SYDNEY_PACKS`]: empty, because every pack
    /// there is today is San Francisco's content. A later city gets its own
    /// list here.
    pub fn packs(&self) -> &'static [Pack] {
        match self.0.as_str() {
            DEFAULT => Pack::ALL,
            SYDNEY => SYDNEY_PACKS,
            _ => &[],
        }
    }

    /// Whether this build holds the content pack `p` for the city.
    pub fn has(&self, p: Pack) -> bool {
        self.packs().contains(&p)
    }

    /// The city's name as the interface prints it: San Francisco's, else the
    /// id's words capitalised (`new-york`: "New York"). A later city gets its
    /// own name here.
    pub fn display_name(&self) -> String {
        if self.0 == DEFAULT {
            return "San Francisco".to_string();
        }
        self.0.split('-').filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ")
    }

    /// The map-data part of the interface's credit line: the attributions
    /// the city's data files require on screen, in the wording of their
    /// NOTICE files (`public/data/<id>/*.NOTICE.txt`). San Francisco's is the
    /// line its title has always shown. Sydney's names its four sources:
    /// OpenStreetMap (roads, buildings, shore), the Copernicus DEM (ground),
    /// the Sydney Harbour seabed compilation (CC BY 3.0, with the note that
    /// the data were changed) and ESA WorldCover (land cover). A city this
    /// build holds no credit for gets the OpenStreetMap part alone: its
    /// extract is the one file every city has. The avatars', walks' and
    /// sounds' part of the line is the interface's own (eo-ui
    /// `screens::SHARED_CREDIT`).
    pub fn map_credit(&self) -> &'static str {
        match self.0.as_str() {
            DEFAULT => SF_MAP_CREDIT,
            SYDNEY => SYDNEY_MAP_CREDIT,
            _ => OSM_MAP_CREDIT,
        }
    }

    /// Where the city's players start, where this build names the place
    /// (`Pack::NamedPlaces`): San Francisco's spawn near Folsom and 4th,
    /// surveyed metres (x east, z south) at 1:1. None for every other city:
    /// its spawn is found on its own roads ([`spawn_surveyed`]).
    pub fn pinned_spawn(&self) -> Option<[f64; 2]> {
        self.has(Pack::NamedPlaces).then_some(SF_SPAWN_SURVEYED)
    }

    /// The city's data folder, `<repo>/public/data/<id>`.
    pub fn data_dir(&self, repo_root: &Path) -> PathBuf {
        repo_root.join(self.rel_dir())
    }

    /// The city's file of one kind, `<repo>/public/data/<id>/<id>-<kind>`
    /// (`kind` is the rest of the file name, `city.json.gz`).
    pub fn file(&self, repo_root: &Path, kind: &str) -> PathBuf {
        self.data_dir(repo_root).join(format!("{}-{kind}", self.0))
    }

    /// The id a variable's value names (unset or blank: the default), syntax only.
    pub fn from_var(var: Option<&str>) -> Result<Self> {
        match var.map(str::trim).filter(|v| !v.is_empty()) {
            Some(v) => Self::parse(v),
            None => Ok(Self::sf()),
        }
    }

    /// The city a variable's value names in the repository at `repo_root`:
    /// a known city, or one whose data folder exists; otherwise an error
    /// that names the id and the folder.
    pub fn pick(var: Option<&str>, repo_root: &Path) -> Result<Self> {
        let id = Self::from_var(var)?;
        if id.is_known() {
            return Ok(id);
        }
        let dir = id.data_dir(repo_root);
        if !dir.is_dir() {
            bail!("unknown city \"{id}\": no data folder {} (known: {}; {ENV} / --city)", dir.display(), KNOWN.join(", "));
        }
        Ok(id)
    }
}

/// Content this build holds for one city only: hand-authored places, survey
/// tables compiled into a crate, look values tuned on one city's geography.
/// Each is a gate: a city whose definition lists the pack ([`CityId::packs`])
/// gets the content, and every other city gets none of it (an empty table, a
/// feature off, or the neutral value the gate's site documents), never
/// another city's. A reader with a [`crate::DataPaths`] asks its city
/// ([`CityId::has`]); a table or a rule with none asks the process's ([`has`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Pack {
    /// The district and era prior of the kit classifier (eo-kit
    /// `data/district-era-prior.data.js`: assessor statistics on a grid of
    /// plan cells). Without it: the generic classifier (`classify_v2`).
    DistrictEraPrior,
    /// The landmark set (eo-landmarks: the bridges, the landmark buildings,
    /// the skyline towers, the groves, the waterfront, the piers, the
    /// promenades, the tram tracks, the corridor palms), the building
    /// records it claims or excludes, its bridge decks in eo-structures, its
    /// walkable decks and its corridor traffic. Without it: an empty set.
    Landmarks,
    /// The hand-built (Blender) buildings: `native/assets/blender-buildings`,
    /// their placements, the kit's exclusion list and the furnished house.
    /// Without it: no building is hand-built; every record is a kit building.
    HandBuiltBuildings,
    /// Record ids the footprint merge drops by hand (`SUPERSEDED_FOOTPRINTS`).
    RecordFixes,
    /// The approved ground-plan and terrain-height deviations of the street
    /// standards (1.25). Without it: the surveyed world, 1.0, unless
    /// `--ground-scale` / `--height-scale` say otherwise.
    GroundPlanDeviation,
    /// The street survey tables compiled into eo-props: street trees, the
    /// sign inventory, meters, racks, surveyed furniture points, street
    /// lights and distribution ways, overhead wires and tracks, hydrants,
    /// stops, lot frontages, closed ways, turn lanes and the observed block
    /// overlays. Without it: empty tables (the placement rules still run).
    StreetSurvey,
    /// The drawn-street contract (eo-street `data/street-city.json.gz`: every
    /// street's centreline, cross-section, junctions and crossings, exported
    /// once for San Francisco). Without it: no drawn streets, the state
    /// `--no-streets` gives (the ground is the terrain; the kit buildings
    /// stand on it); `eo_street::StreetCity::load` is an error that says so.
    StreetContract,
    /// The placed city sounds (eo-audio `data/sf-sound-places.json`).
    SoundPlaces,
    /// The simulated-window oracle (eo-sim `data/sf-window-oracle.json.gz`).
    WindowOracle,
    /// The fast-travel viewpoints (`native/assets/landmark-viewpoints.json`).
    Viewpoints,
    /// Places named in code: the spawn, the bench paths and capture poses,
    /// the dive sites, the offline audio scenes, the fishing harbour.
    /// Without it: the spawn is found from the city's roads and the named
    /// bench paths are skipped.
    NamedPlaces,
    /// The measured roof colours and ground-green table (`native/assets`).
    RoofSurvey,
    /// The far shore and outer terrain cooked from the DEM tiles of
    /// `native/assets/dem-manifest.json`, and the survey set's ground detail.
    FarShore,
    /// Rock type chosen by latitude, longitude and shore distance.
    Lithology,
    /// Vegetation and building rules keyed to named areas (a park's
    /// polygon, the far land outside the city's rings).
    NamedAreas,
    /// The strait: the tidal jet, the split of the sea into a bay and an
    /// ocean at a plan x, and the strait's wind and tide tables.
    StraitWaters,
    /// The offshore fog bank at a fixed plan x.
    OffshoreFogBank,
    /// The clear-day sky and cirrus climatology (airport observations).
    Climatology,
}

impl Pack {
    /// Every pack.
    pub const ALL: &'static [Pack] = &[
        Pack::DistrictEraPrior,
        Pack::Landmarks,
        Pack::HandBuiltBuildings,
        Pack::RecordFixes,
        Pack::GroundPlanDeviation,
        Pack::StreetSurvey,
        Pack::StreetContract,
        Pack::SoundPlaces,
        Pack::WindowOracle,
        Pack::Viewpoints,
        Pack::NamedPlaces,
        Pack::RoofSurvey,
        Pack::FarShore,
        Pack::Lithology,
        Pack::NamedAreas,
        Pack::StraitWaters,
        Pack::OffshoreFogBank,
        Pack::Climatology,
    ];
}

/// Where a city's drawn-street contract (the file eo-street's
/// `StreetCity::load_gz` reads: every street's centreline, cross-section,
/// junctions and crossings) comes from ([`CityId::street_contract`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StreetContract {
    /// The export frozen beside eo-street ([`EXPORTED_STREET_CONTRACT`]):
    /// San Francisco's, compiled into eo-street's source hash, so the caches
    /// that stand on the street surface are keyed by it already.
    Exported,
    /// A file of the city's own data folder, by kind
    /// (`public/data/<id>/<id>-<kind>`), written by a tracked builder. It is
    /// in no build hash: a cache that stands on the street surface hashes
    /// its name and bytes ([`StreetContract::rel_file`]).
    CityFile(&'static str),
}

/// The kind of a city's own contract file, `<id>-street-city.json.gz`
/// (the name a city's definition passes to [`StreetContract::CityFile`]).
pub const STREET_CONTRACT_KIND: &str = "street-city.json.gz";
/// The kind of a city's landmarks file, `<id>-landmarks.json.gz`
/// ([`CityId::landmarks_file`]).
pub const LANDMARKS_KIND: &str = "landmarks.json.gz";
/// The kind of a city's file of grade-separated road segments,
/// `<id>-structures.json.gz` ([`CityId::structures_file`]).
pub const STRUCTURES_KIND: &str = "structures.json.gz";
/// The exported contract, from the workspace's `native/` folder.
pub const EXPORTED_STREET_CONTRACT: &str = "eo-street/data/street-city.json.gz";

impl StreetContract {
    /// The contract's file from the repository root, forward slashes: the
    /// name a cache key hashes beside the bytes.
    pub fn rel_file(&self, city: &CityId) -> String {
        match self {
            StreetContract::Exported => format!("native/{EXPORTED_STREET_CONTRACT}"),
            StreetContract::CityFile(kind) => city.rel_file(kind),
        }
    }

    /// The contract's file on disk: the exported one in the workspace's
    /// `native/` folder ([`crate::native_dir`], where eo-street reads it), a
    /// city's own under `repo_root`.
    pub fn file(&self, city: &CityId, repo_root: &Path) -> PathBuf {
        match self {
            StreetContract::Exported => crate::native_dir().join(EXPORTED_STREET_CONTRACT),
            StreetContract::CityFile(kind) => city.file(repo_root, kind),
        }
    }
}

/// Sydney's content packs: none. Every [`Pack`] names content authored for
/// San Francisco (its landmark set, its survey tables, its drawn-street
/// contract, its far shore, its climatology), and Sydney's data pack ships
/// none of those kinds yet: the city file, the lots and parks, the pier
/// outlines, the elevation grid and the land cover are read by the generic
/// loaders, which need no pack. So Sydney runs with no drawn streets, kit
/// buildings from the generic classifier, the surveyed 1:1 ground plan, a
/// spawn found on its own roads, and no far shore. A Sydney pack is added to
/// this list when its content ships.
pub const SYDNEY_PACKS: &[Pack] = &[];

/// The OpenStreetMap attribution every city's extract requires (ODbL 1.0).
pub const OSM_MAP_CREDIT: &str = "Map data \u{a9} OpenStreetMap contributors";
/// San Francisco's map-data credit ([`CityId::map_credit`]).
pub const SF_MAP_CREDIT: &str = "Map data \u{a9} OpenStreetMap contributors \u{b7} DataSF";
/// Sydney's map-data credit ([`CityId::map_credit`]): the attribution lines
/// of `public/data/sydney/sydney-city.NOTICE.txt`,
/// `sydney-elevation.NOTICE.txt` (the Copernicus DEM notice in full; the
/// seabed compilation by authors, year, title, publisher and DOI, with the
/// change note CC BY 3.0 asks for) and `sydney-land-cover.NOTICE.txt`. The
/// test `sydneys_credit_is_its_notices_wording` reads the files and holds
/// each part to them.
pub const SYDNEY_MAP_CREDIT: &str = "Map data \u{a9} OpenStreetMap contributors \u{b7} Ground: produced using Copernicus WorldDEM-30 \u{a9} DLR e.V. 2010-2014 and \u{a9} Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved \u{b7} Seabed: Wilson, K. M.; Power, H. E. (2018): Seamless bathymetry and topography dataset for Sydney Harbour (Port Jackson) at 10m gridsize. PANGAEA, https://doi.org/10.1594/PANGAEA.885014, CC BY 3.0, resampled and cut \u{b7} Land cover: \u{a9} ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium, CC BY 4.0";

static PACKS: OnceLock<&'static [Pack]> = OnceLock::new();

/// The content packs of this process's city, resolved once: the resolved
/// city's ([`resolve`]), else the one `EO_CITY` names (San Francisco's need
/// no repository). An id that does not parse has none.
pub fn packs() -> &'static [Pack] {
    PACKS.get_or_init(|| match CITY.get() {
        Some(c) => c.packs(),
        None => requested().map(|c| c.packs()).unwrap_or(&[]),
    })
}

/// Whether this process's city has the content pack `p` ([`packs`]).
pub fn has(p: Pack) -> bool {
    packs().contains(&p)
}

/// The drawn-street contract of this process's city
/// ([`CityId::street_contract`]): the exported one only while the process
/// holds `Pack::StreetContract` (a test that pins San Francisco's data to a
/// city without it gets none), else the city's own file, else None. Not
/// cached: it reads the same once-resolved city and packs each call.
pub fn street_contract() -> Option<StreetContract> {
    if has(Pack::StreetContract) {
        return Some(StreetContract::Exported);
    }
    let city = CITY.get().cloned().or_else(|| requested().ok())?;
    city.street_contract().filter(|c| *c != StreetContract::Exported)
}

/// Whether this process's city has a drawn-street contract
/// ([`street_contract`]): the default of every `streets` switch.
pub fn drawn_streets() -> bool {
    street_contract().is_some()
}

/// Whether this process's city can build its grade-separated roads
/// ([`CityId::structures_built`]).
pub fn structures_built() -> bool {
    street_contract() == Some(StreetContract::Exported)
}

/// The landmarks file of this process's city, by kind
/// ([`CityId::landmarks_file`]): the resolved city's, else the one `EO_CITY`
/// names. Not cached, as [`street_contract`].
pub fn landmarks_file() -> Option<&'static str> {
    CITY.get().cloned().or_else(|| requested().ok())?.landmarks_file()
}

/// The file of grade-separated road segments of this process's city, by
/// kind ([`CityId::structures_file`]), found as [`landmarks_file`].
pub fn structures_file() -> Option<&'static str> {
    CITY.get().cloned().or_else(|| requested().ok())?.structures_file()
}

/// The name of this process's city for a message (`EO_CITY`, else the default).
pub fn name() -> String {
    CITY.get().map(|c| c.to_string()).or_else(|| requested().ok().map(|c| c.to_string())).unwrap_or_else(|| std::env::var(ENV).unwrap_or_default())
}

/// The display name of this process's city ([`CityId::display_name`]), for
/// the interface: resolved once.
pub fn display_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| CITY.get().cloned().or_else(|| requested().ok()).unwrap_or_else(CityId::sf).display_name())
}

/// The map-data credit of this process's city ([`CityId::map_credit`]), for
/// the interface: resolved once, as [`display_name`].
pub fn map_credit() -> &'static str {
    static CREDIT: OnceLock<&'static str> = OnceLock::new();
    CREDIT.get_or_init(|| CITY.get().cloned().or_else(|| requested().ok()).unwrap_or_else(CityId::sf).map_credit())
}

/// How far the sea is drawn past the terrain grid on each compass side, in
/// game metres: where the grid's edge is open water, the sea runs on into
/// the haze instead of ending on a straight line; where it is land, 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeaReach {
    pub west_m: f32,
    pub north_m: f32,
    pub east_m: f32,
    pub south_m: f32,
    /// The extra run south under the cinematic look alone (the far layer
    /// hides the land there by depth).
    pub cinematic_south_m: f32,
}

impl SeaReach {
    /// San Francisco: the Pacific to the west, the Golden Gate and the bay
    /// toward Marin to the north, the bay toward the East Bay to the east;
    /// the peninsula's land to the south, except under the cinematic look.
    pub const SF: SeaReach = SeaReach { west_m: 60_000.0, north_m: 60_000.0, east_m: 60_000.0, south_m: 0.0, cinematic_south_m: 60_000.0 };
    /// No reach: the sea ends with the terrain grid on every side.
    pub const NONE: SeaReach = SeaReach { west_m: 0.0, north_m: 0.0, east_m: 0.0, south_m: 0.0, cinematic_south_m: 0.0 };
    /// Sydney's CBD window: no reach on any side. The only open sea, the
    /// Tasman, lies east of the Heads, about 6 km past the window's east
    /// edge; inside the window and its 1,500 m apron all water is enclosed
    /// harbour (Port Jackson and its coves and river arms). A reach widens
    /// the sea's rectangle along a whole side of the grid, so a reach to the
    /// east would also flood the land that edge crosses north and south of
    /// the harbour's channel, and the south and west edges are land for
    /// their whole length. The harbour therefore ends with the grid on every
    /// side until a wider extent or a far shore gives it somewhere to run.
    pub const SYDNEY: SeaReach = SeaReach::NONE;
}

/// The sea's reach of this process's city ([`CityId::sea_reach`]), resolved once.
pub fn sea_reach() -> SeaReach {
    static REACH: OnceLock<SeaReach> = OnceLock::new();
    *REACH.get_or_init(|| CITY.get().cloned().or_else(|| requested().ok()).map_or(SeaReach::NONE, |c| c.sea_reach()))
}

/// Tests: pin this process's packs before anything reads them (as
/// `groundscale::pin`), to run San Francisco's data as a city without some
/// of its content. Panics when the process already uses another list.
pub fn pin_packs(p: &'static [Pack]) {
    let v = *PACKS.get_or_init(|| p);
    assert!(v == p, "city: packs pinned to {p:?}, but this process already uses {v:?}");
}

/// San Francisco's spawn near Folsom and 4th (eo-app's bench spawn and the
/// server's default), surveyed metres at 1:1.
pub const SF_SPAWN_SURVEYED: [f64; 2] = [1539.0, -366.0];

static SPAWN: OnceLock<[f64; 2]> = OnceLock::new();

/// Where this process's city starts its players, surveyed metres at 1:1
/// (`groundscale::plan` puts it on the drawn plan): the city's named spawn
/// (San Francisco), else the point found on its roads when the city was
/// loaded (`City::load`; [`spawn_on_roads`]), else, before any load, the map
/// origin, the city's projection centre.
pub fn spawn_surveyed() -> [f64; 2] {
    if has(Pack::NamedPlaces) {
        return SF_SPAWN_SURVEYED;
    }
    SPAWN.get().copied().unwrap_or([0.0, 0.0])
}

/// The spawn of a city that names none: the vertex of a way nearest the map
/// origin (the first of equals, in file order), from the ways' points on a
/// plan of scale `plan_scale`; surveyed metres. None without a way. The
/// loader gives it the vehicle ways at grade (`crate::spawn_at_grade`).
pub fn spawn_on_roads<'a>(ways: impl Iterator<Item = &'a [[f64; 2]]>, plan_scale: f64) -> Option<[f64; 2]> {
    let mut best: Option<(f64, [f64; 2])> = None;
    for p in ways.flat_map(|w| w.iter()) {
        let d = p[0] * p[0] + p[1] * p[1];
        if d.is_finite() && best.is_none_or(|b| d < b.0) {
            best = Some((d, *p));
        }
    }
    best.map(|(_, p)| [p[0] / plan_scale, p[1] / plan_scale])
}

/// Install the spawn found on the city's roads (the first call wins).
pub fn install_spawn(surveyed: [f64; 2]) {
    let _ = SPAWN.set(surveyed);
}

/// Where a city stands for the sun, the moon and the stars, and its clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    /// Degrees north.
    pub latitude_deg: f64,
    /// Degrees east.
    pub longitude_deg: f64,
    /// The local clock's hours ahead of UTC, the same all year.
    pub utc_offset_hours: f64,
}

impl Site {
    /// San Francisco: the numbers eo-look's sun and eo-sky's moon have always
    /// used (`eo_look::sun::Site::DEFAULT`; Pacific daylight time all year).
    pub const SF: Site = Site { latitude_deg: 37.7749, longitude_deg: -122.4194, utc_offset_hours: -7.0 };

    /// Sydney: the projection centre of its city file (the owner's centre of
    /// the CBD window) on a fixed UTC+11, Australian Eastern Daylight Time,
    /// all year. Daylight-saving switching is out of scope.
    ///
    /// Why +11 and not the standard +10: the light rig is a table looked up
    /// by clock hour (eo-look `rig::table`, 97 rows a quarter hour apart),
    /// solved for San Francisco on UTC-7 on the engine's start day (day 265,
    /// `eo_look::sun::DAY_OF_YEAR`), where solar noon falls at 13:02 on the
    /// clock. On that day at this site the sun's altitude against the
    /// table's own `sunAltitudeDeg`, row for row, is:
    ///
    /// | clock  | RMS  | largest | solar noon | sunrise | sunset |
    /// |--------|------|---------|------------|---------|--------|
    /// | UTC+10 | 12.0 | 16.2    | 11:48      | 05:51   | 17:46  |
    /// | UTC+11 |  3.5 |  6.4    | 12:48      | 06:51   | 18:46  |
    ///
    /// (degrees; the table's own day is noon 13:02, sunrise 07:00, sunset
    /// 19:03, noon altitude 52.7 against Sydney's 55.3). UTC+11 keeps each
    /// clock hour's rig row within a few degrees of the sun that is drawn;
    /// UTC+10 would light the city an hour ahead of its sun. The test
    /// `sydneys_clock_is_the_one_nearest_the_rig_table` in eo-app (which
    /// sees both this crate and the table) holds the choice to the table.
    pub const SYDNEY: Site = Site { latitude_deg: -33.866, longitude_deg: 151.2085, utc_offset_hours: 11.0 };

    /// The site of a city this build pins none for: its projection's centre,
    /// on the mean solar time of its longitude to the whole hour (15 degrees
    /// an hour). No daylight saving and no political time zone: a city that
    /// needs either gets a pinned site.
    pub fn of_frame(f: &crate::Frame) -> Site {
        Site { latitude_deg: f.center_lat, longitude_deg: f.center_lon, utc_offset_hours: (f.center_lon / 15.0).round() }
    }

    /// The site of the city `paths` names: its pinned one (San Francisco: no
    /// file is read), else from its projection (`Frame::load`).
    pub fn load(paths: &crate::DataPaths) -> Result<Site> {
        match paths.city.pinned_site() {
            Some(s) => Ok(s),
            None => Ok(Site::of_frame(&crate::Frame::load(paths)?)),
        }
    }
}

impl std::fmt::Display for CityId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

static CITY: OnceLock<CityId> = OnceLock::new();

/// The id `EO_CITY` names now (syntax only, not cached).
pub fn requested() -> Result<CityId> {
    CityId::from_var(std::env::var(ENV).ok().as_deref())
}

/// Resolve the city once for the process: `EO_CITY`, else the default,
/// checked against the repository at `repo_root` ([`CityId::pick`]).
pub fn resolve(repo_root: &Path) -> Result<CityId> {
    if let Some(c) = CITY.get() {
        return Ok(c.clone());
    }
    let c = CityId::pick(std::env::var(ENV).ok().as_deref(), repo_root)?;
    Ok(CITY.get_or_init(|| c).clone())
}

/// The start-up check of eo-app and eo-server, after `--city` is copied into
/// `EO_CITY`: a bad id, or an unknown city with no data folder, stops here.
/// A known city needs no repository to be found yet, so a run that never
/// reads the data starts as before.
pub fn check_at_start() -> Result<CityId> {
    let id = requested()?;
    if id.is_known() {
        return Ok(id);
    }
    resolve(&crate::DataPaths::discover_root()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("eo-data-city-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// San Francisco's sea reach is the water shader's old literals; another
    /// city has none on any side.
    #[test]
    fn the_seas_reach_is_san_franciscos_or_none() {
        let sf = CityId::sf().sea_reach();
        assert_eq!(sf, SeaReach::SF);
        assert_eq!([sf.west_m, sf.north_m, sf.east_m, sf.south_m, sf.cinematic_south_m], [60000.0, 60000.0, 60000.0, 0.0, 60000.0]);
        let other = CityId::parse("testville").unwrap().sea_reach();
        assert_eq!(other, SeaReach::NONE);
        assert_eq!([other.west_m, other.north_m, other.east_m, other.south_m, other.cinematic_south_m], [0.0; 5]);
        // Sydney's window holds enclosed harbour only: no side runs on as open sea.
        let sydney = CityId::parse(SYDNEY).unwrap().sea_reach();
        assert_eq!(sydney, SeaReach::SYDNEY);
        assert_eq!([sydney.west_m, sydney.north_m, sydney.east_m, sydney.south_m, sydney.cinematic_south_m], [0.0; 5]);
    }

    /// Sydney is a city this build defines: known without its folder, with
    /// its own jurisdiction, site and (empty) pack list, and nothing of San
    /// Francisco's.
    #[test]
    fn sydney_is_a_known_city_with_its_own_definition() {
        assert_eq!(KNOWN, &["sf", "sydney"]);
        let c = CityId::pick(Some("sydney"), Path::new("/nowhere")).expect("a known city needs no folder");
        assert!(c.is_known());
        assert_eq!(c.as_str(), SYDNEY);
        assert_eq!(c.display_name(), "Sydney");
        assert_eq!(c.jurisdiction(), Some("nsw"));
        assert_eq!(c.packs(), SYDNEY_PACKS);
        assert!(c.packs().is_empty(), "every pack there is today is San Francisco's content");
        for p in Pack::ALL {
            assert!(!c.has(*p), "sydney must not inherit {p:?}");
        }
        assert!(!c.requires_footprint_pack());
        assert!(c.pinned_frame().is_none(), "its projection is its city file's meta");
        assert_eq!(c.pinned_spawn(), None);
        assert_eq!(c.pinned_site(), Some(Site::SYDNEY));
        assert_eq!(Site::SYDNEY, Site { latitude_deg: -33.866, longitude_deg: 151.2085, utc_offset_hours: 11.0 });
        assert_eq!(c.rel_file("city.json.gz"), "public/data/sydney/sydney-city.json.gz");
        // San Francisco's definition is what it was.
        let sf = CityId::sf();
        assert_eq!((sf.jurisdiction(), sf.pinned_site(), sf.sea_reach(), sf.packs()), (Some("california"), Some(Site::SF), SeaReach::SF, Pack::ALL));
    }

    #[test]
    fn the_default_city_is_san_francisco() {
        let root = Path::new("/nowhere");
        for var in [None, Some(""), Some("  "), Some("sf"), Some(" sf ")] {
            let c = CityId::pick(var, root).unwrap_or_else(|e| panic!("{var:?}: {e:#}"));
            assert_eq!(c, CityId::sf(), "{var:?}");
            assert_eq!(c.as_str(), "sf");
        }
    }

    #[test]
    fn san_francisco_keeps_its_file_names() {
        let root = Path::new("/repo");
        let sf = CityId::sf();
        assert_eq!(sf.data_dir(root), root.join("public/data/sf"));
        assert_eq!(sf.rel_dir(), "public/data/sf");
        assert_eq!(sf.building_metadata_rel_dirs(), ["public/data/sf/building-metadata/v1", "public/data/sf/building-metadata/v1-pack"]);
        for (kind, name) in [
            ("city.json.gz", "sf-city.json.gz"),
            ("footprints.json.gz", "sf-footprints.json.gz"),
            ("footprint-supplement.json", "sf-footprint-supplement.json"),
            ("elevation.bin.gz", "sf-elevation.bin.gz"),
            ("land-cover.bin.gz", "sf-land-cover.bin.gz"),
            ("storm-drains.json.gz", "sf-storm-drains.json.gz"),
            ("lots-parks.json.gz", "sf-lots-parks.json.gz"),
            ("map-citywide.json.gz", "sf-map-citywide.json.gz"),
        ] {
            let before = root.join("public/data/sf").join(name);
            let now = sf.file(root, kind);
            assert_eq!(now, before);
            assert_eq!(now.as_os_str(), before.as_os_str(), "{kind}: not the same bytes");
            // the text from the root is the literal the loaders and the cache keys wrote.
            assert_eq!(sf.rel_file(kind), format!("public/data/sf/{name}"));
            assert_eq!(root.join(sf.rel_file(kind)).as_os_str(), before.as_os_str(), "{kind}");
        }
    }

    #[test]
    fn san_francisco_has_every_pack_and_another_city_none() {
        let sf = CityId::sf();
        assert_eq!(sf.packs(), Pack::ALL);
        let mut seen = std::collections::HashSet::new();
        for p in Pack::ALL {
            assert!(sf.has(*p), "{p:?}");
            assert!(seen.insert(*p), "{p:?} is listed twice");
        }
        for other in ["sydney", "testville", "sf2", "s"] {
            let c = CityId::parse(other).unwrap();
            assert!(c.packs().is_empty(), "{other}");
            for p in Pack::ALL {
                assert!(!c.has(*p), "{other} must not inherit {p:?}");
            }
        }
        // this process (EO_CITY unset, or sf) is San Francisco.
        if requested().is_ok_and(|c| c == sf) {
            assert_eq!(packs(), Pack::ALL);
            assert!(has(Pack::Landmarks));
        }
    }

    #[test]
    fn san_francisco_keeps_its_spawn_and_another_city_starts_on_its_own_roads() {
        assert_eq!(CityId::sf().pinned_spawn(), Some([1539.0, -366.0]));
        assert_eq!(CityId::parse("testville").unwrap().pinned_spawn(), None);
        if requested().is_ok_and(|c| c == CityId::sf()) {
            assert_eq!(spawn_surveyed(), [1539.0, -366.0]);
        }
        // the nearest vertex to the origin, back on the surveyed plan.
        let ways: Vec<Vec<[f64; 2]>> = vec![vec![[500.0, 500.0], [250.0, -125.0]], vec![[-1000.0, 0.0], [300.0, 0.0]]];
        assert_eq!(spawn_on_roads(ways.iter().map(|w| w.as_slice()), 1.25), Some([200.0, -100.0]));
        assert_eq!(spawn_on_roads(ways.iter().map(|w| w.as_slice()), 1.0), Some([250.0, -125.0]));
        assert_eq!(spawn_on_roads(std::iter::empty(), 1.0), None);
    }

    #[test]
    fn the_interface_names_the_city_it_runs() {
        assert_eq!(CityId::sf().display_name(), "San Francisco");
        assert_eq!(CityId::parse("sydney").unwrap().display_name(), "Sydney");
        assert_eq!(CityId::parse("new-york").unwrap().display_name(), "New York");
        assert_eq!(CityId::parse("city2").unwrap().display_name(), "City2");
        if requested().is_ok_and(|c| c == CityId::sf()) {
            assert_eq!(display_name(), "San Francisco");
        }
    }

    /// San Francisco's credit is the line its title has always shown; a city
    /// with no credit of its own gets the OpenStreetMap part alone, and never
    /// San Francisco's survey source.
    #[test]
    fn the_map_credit_is_the_citys_own() {
        assert_eq!(CityId::sf().map_credit(), "Map data \u{a9} OpenStreetMap contributors \u{b7} DataSF");
        for id in [crate::fixture::CITY_ID, "new-york"] {
            assert_eq!(CityId::parse(id).unwrap().map_credit(), "Map data \u{a9} OpenStreetMap contributors", "{id}");
        }
        let sydney = CityId::parse(SYDNEY).unwrap().map_credit();
        assert!(sydney.starts_with(OSM_MAP_CREDIT) && !sydney.contains("DataSF"), "{sydney}");
        if std::env::var_os(ENV).is_none() {
            assert_eq!(map_credit(), SF_MAP_CREDIT);
        }
    }

    /// Each part of Sydney's credit is the attribution its NOTICE files
    /// record, read from the files: OpenStreetMap, the Copernicus DEM notice
    /// whole, the seabed compilation's citation and licence with the change
    /// note, and ESA WorldCover's line.
    #[test]
    fn sydneys_credit_is_its_notices_wording() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../public/data/sydney");
        let notice = |name: &str| {
            let text = std::fs::read_to_string(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
            // one line of words: the notices wrap at a column
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let credit = SYDNEY_MAP_CREDIT;
        let (city, elevation, land_cover) = (notice("sydney-city.NOTICE.txt"), notice("sydney-elevation.NOTICE.txt"), notice("sydney-land-cover.NOTICE.txt"));
        let osm = "\u{a9} OpenStreetMap contributors";
        assert!(city.contains(&format!("Attribution: {osm}")) && credit.contains(osm));
        let copernicus = "produced using Copernicus WorldDEM-30 \u{a9} DLR e.V. 2010-2014 and \u{a9} Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved";
        assert!(elevation.contains(copernicus) && credit.contains(copernicus));
        let seabed = "Wilson, K. M.; Power, H. E. (2018): Seamless bathymetry and topography dataset for Sydney Harbour (Port Jackson) at 10m gridsize. PANGAEA, https://doi.org/10.1594/PANGAEA.885014";
        assert!(elevation.contains(seabed) && credit.contains(seabed));
        assert!(elevation.contains("CC BY 3.0 requires this credit and a note that the data were changed (resampled, cut)") && credit.contains("CC BY 3.0, resampled and cut"));
        let worldcover = "\u{a9} ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium";
        assert!(land_cover.contains(&format!("Attribution: {worldcover}")) && credit.contains(worldcover));
        assert!(land_cover.contains("(CC BY 4.0)") && credit.ends_with("CC BY 4.0"));
        // nothing of another city's sources
        assert!(!credit.contains("DataSF"));
    }

    #[test]
    fn an_id_is_lowercase_letters_digits_and_hyphens() {
        for ok in ["sf", "sydney", "new-york", "city2"] {
            assert_eq!(CityId::parse(ok).unwrap().as_str(), ok);
        }
        let long = "a".repeat(MAX_ID_LEN + 1);
        for bad in ["", "SF", "Sydney", "s f", "sf/", "../sf", "sf.", "sf_2", "s\u{e9}", long.as_str()] {
            let e = CityId::parse(bad).expect_err(bad).to_string();
            assert!(e.contains("city id"), "{bad}: {e}");
            assert!(CityId::pick(Some(bad), Path::new("/nowhere")).is_err() || bad.trim().is_empty(), "{bad}");
        }
    }

    #[test]
    fn an_unknown_city_without_a_folder_is_an_error_that_names_both() {
        let root = scratch("unknown");
        std::fs::create_dir_all(root.join("public/data/sf")).unwrap();
        let e = format!("{:#}", CityId::pick(Some("atlantis"), &root).expect_err("no folder"));
        assert!(e.contains("\"atlantis\""), "{e}");
        assert!(e.contains(&root.join("public/data/atlantis").display().to_string()), "{e}");
        // a file of that name is not a data folder.
        std::fs::write(root.join("public/data/atlantis"), b"").unwrap();
        assert!(CityId::pick(Some("atlantis"), &root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn another_city_with_a_folder_resolves_by_the_same_pattern() {
        let root = scratch("other");
        std::fs::create_dir_all(root.join("public/data/testville")).unwrap();
        let c = CityId::pick(Some("testville"), &root).expect("the folder exists");
        assert!(!c.is_known());
        assert_eq!(c.data_dir(&root), root.join("public/data/testville"));
        assert_eq!(c.file(&root, "city.json.gz"), root.join("public/data/testville/testville-city.json.gz"));
        assert_eq!(c.file(&root, "elevation.bin.gz"), root.join("public/data/testville/testville-elevation.bin.gz"));
        // nothing of San Francisco's is in its paths.
        assert!(!c.file(&root, "city.json.gz").to_string_lossy().contains("sf"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
