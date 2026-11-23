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
