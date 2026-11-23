//! The city seam in the landmark loaders: each reads the city's own files,
//! and a city without them is an error (not another city's greens, piers,
//! rails or records).

use eo_data::DataPaths;
use std::io::Write;

fn gz(path: &std::path::Path, json: &str) {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(json.as_bytes()).unwrap();
    std::fs::write(path, e.finish().unwrap()).unwrap();
}

#[test]
fn a_city_without_the_files_is_an_error_and_not_another_citys() {
    let root = std::env::temp_dir().join(format!("eo-landmarks-city-seam-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("public/data/sf");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(root.join("public/data/testville")).unwrap();
    gz(&dir.join("sf-lots-parks.json.gz"), r#"{"greens":[{"id":1,"kind":"park","polygon":[0,0,10,0,10,10]}],"water":[],"lots":[]}"#);
    gz(&dir.join("sf-city.json.gz"), r#"{"detailBuildings":[],"detailRoads":[],"railWays":[]}"#);

    // San Francisco reads the files where they always were.
    let sf = DataPaths::for_city(&root, "sf").unwrap();
    let (greens, water) = eo_landmarks::plaza::load_areas(&sf).unwrap();
    assert_eq!((greens.len(), water.len()), (1, 0));
    assert!(eo_landmarks::grove::load_lots(&sf).is_ok());
    assert!(eo_landmarks::shore::load_beaches(&sf).is_ok());
    assert!(eo_landmarks::tram::load_corridor_ways(&sf, [0.0, 0.0]).is_ok());

    // The other city has none of them.
    let other = DataPaths::for_city(&root, "testville").unwrap();
    assert!(eo_landmarks::plaza::load_areas(&other).is_err());
    assert!(eo_landmarks::grove::load_lots(&other).is_err());
    assert!(eo_landmarks::shore::load_beaches(&other).is_err());
    assert!(eo_landmarks::ground_cover::GroundCover::load(&other).is_err());
    assert!(eo_landmarks::tram::load_corridor_ways(&other, [0.0, 0.0]).is_err());
    assert!(eo_landmarks::skyline::load_records(&other).is_err());
    assert!(eo_landmarks::waterfront::load_pier_rings(&other).is_err());
    assert!(eo_landmarks::floating_docks::load_pier_lines(&other).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

/// The landmark set is San Francisco's content pack: a city without it gets
/// an empty set (no landmark, light, wall, structure, pier, dock, press or
/// deck), no plaza, and none of its (missing) files is asked for.
#[test]
fn a_city_without_the_landmark_pack_gets_an_empty_set() {
    use eo_data::city::Pack;
    let root = std::env::temp_dir().join(format!("eo-landmarks-city-pack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("public/data/testville")).unwrap();
    let other = DataPaths::for_city(&root, "testville").unwrap();
    assert!(!other.city.has(Pack::Landmarks));
    let ca = eo_data::CaStandards::load(&DataPaths::discover().unwrap()).unwrap();
    let flat = |_: f64, _: f64| Some(0.0);
    for opts in [eo_landmarks::set::Options::default(), eo_landmarks::set::Options::off()] {
        let set = eo_landmarks::LandmarkSet::build_with(&other, &flat, &ca, opts).expect("an empty set, not an error");
        assert!(set.landmarks.is_empty() && set.lights.is_empty() && set.tower_lights.is_empty());
        assert!(set.walls.is_empty() && set.wall_material.is_none() && set.structures.is_empty());
        assert!(set.press.is_none() && set.census.is_none() && set.access.is_none());
        assert!(set.docks.is_empty() && set.berths.is_empty());
        assert_eq!((set.piers_built, set.docks_built), ((0, 0), (0, 0, 0.0)));
    }
    let mut set = eo_landmarks::LandmarkSet::default();
    let r = set.add_plazas(&other, &|_, _| false, &[], &|_, _| 0.0, &|_, _| None, 0.5).expect("no plazas, not an error");
    assert_eq!((r.plazas, r.pieces, r.triangles), (0, 0, 0));
    assert!(set.structures.is_empty());
    let _ = std::fs::remove_dir_all(&root);

    // this process is San Francisco: its claims and features are as they were.
    assert!(eo_landmarks::features::landmarks_pack());
    assert!(eo_landmarks::features::ferry_building() && eo_landmarks::features::tram_tracks() && eo_landmarks::features::corridor_palms());
    assert!(eo_landmarks::set::claimed_records().contains(eo_landmarks::ferry_building::RECORD));
    assert!(!eo_landmarks::access::AccessSet::build(&flat).decks.is_empty());
}
