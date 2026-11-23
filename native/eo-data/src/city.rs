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
/// The cities this build knows without looking for their folder.
pub const KNOWN: &[&str] = &["sf"];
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

    /// The projection this build pins for the city, where it has one: San
    /// Francisco's `Frame::sf()` (see there for why it is not read from the
    /// city file). None for every other city: its city file's `meta` is its
    /// projection (`Frame::load`).
    pub fn pinned_frame(&self) -> Option<crate::Frame> {
        (self.0 == DEFAULT).then(crate::Frame::sf)
    }

    /// Where this build places the city for the sun, the moon and the stars,
    /// where it says: San Francisco's [`Site::SF`]. None for every other
    /// city: its site follows its projection's centre ([`Site::of_frame`]).
    pub fn pinned_site(&self) -> Option<Site> {
        (self.0 == DEFAULT).then_some(Site::SF)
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
