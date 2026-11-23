//! The city seam on this checkout: a process that names no city is San
//! Francisco, on the same root and the same files as before the seam.

use eo_data::{CityId, DataPaths};
use std::path::PathBuf;

/// The root as it was found before the seam: `EO_REPO_ROOT`, else the first
/// ancestor of the working directory or of this crate holding the city extract.
fn root_as_before() -> PathBuf {
    if let Ok(r) = std::env::var("EO_REPO_ROOT") {
        return PathBuf::from(r);
    }
    let starts = [std::env::current_dir().expect("cwd"), std::env::current_exe().expect("exe"), PathBuf::from(env!("CARGO_MANIFEST_DIR"))];
    for start in starts {
        for dir in start.ancestors() {
            if dir.join("public/data/sf/sf-city.json.gz").is_file() {
                return dir.to_path_buf();
            }
        }
    }
    panic!("no public/data/sf/sf-city.json.gz above the working directory");
}

/// This process's city is the default, or `EO_CITY=sf` (the run of this
/// suite with the variable set to `sf` checks the second).
fn names_san_francisco() -> bool {
    std::env::var("EO_CITY").map_or(true, |v| v.trim().is_empty() || v.trim() == "sf")
}

#[test]
fn the_root_is_found_where_it_was() {
    assert_eq!(DataPaths::discover_root().expect("root"), root_as_before());
    assert_eq!(DataPaths::discover().expect("paths").repo_root, root_as_before());
}

#[test]
fn the_default_city_reads_the_files_it_read_before() {
    if !names_san_francisco() {
        return;
    }
    let p = DataPaths::discover().expect("paths");
    assert_eq!(p.city, CityId::sf());
    let dir = root_as_before().join("public/data/sf");
    assert_eq!(p.city_dir().as_os_str(), dir.as_os_str());
    for (kind, name) in [
        ("city.json.gz", "sf-city.json.gz"),
        ("footprints.json.gz", "sf-footprints.json.gz"),
        ("footprint-supplement.json", "sf-footprint-supplement.json"),
        ("elevation.bin.gz", "sf-elevation.bin.gz"),
        ("land-cover.bin.gz", "sf-land-cover.bin.gz"),
        ("storm-drains.json.gz", "sf-storm-drains.json.gz"),
    ] {
        let before = dir.join(name);
        // byte for byte the path `DataPaths::sf(name)` gave, and gives.
        assert_eq!(p.city_file(kind).as_os_str(), before.as_os_str(), "{kind}");
        assert_eq!(p.sf(name).as_os_str(), before.as_os_str(), "{name}");
        assert!(before.is_file(), "{} is not in this checkout", before.display());
    }
}

#[test]
fn naming_san_francisco_is_the_default() {
    let root = root_as_before();
    let named = DataPaths::for_city(&root, "sf").expect("sf");
    assert_eq!(named.city, CityId::sf());
    if names_san_francisco() {
        let default = DataPaths::at(&root).expect("default");
        assert_eq!(named.city, default.city);
        assert_eq!(named.city_file("city.json.gz").as_os_str(), default.city_file("city.json.gz").as_os_str());
    }
}

#[test]
fn an_unknown_city_stops_before_any_data_is_read() {
    let root = root_as_before();
    // no `DataPaths` comes back, so no loader can be handed one.
    let e = format!("{:#}", DataPaths::for_city(&root, "atlantis").expect_err("this checkout has no such city"));
    assert!(e.contains("unknown city \"atlantis\""), "{e}");
    assert!(e.contains(&root.join("public/data/atlantis").display().to_string()), "{e}");
    let e = format!("{:#}", DataPaths::for_city(&root, "../sf").expect_err("not an id"));
    assert!(e.contains("city id"), "{e}");
}
