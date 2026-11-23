//! The city seam in the water's loaders: each reads the city's own files,
//! and a city without them is an error that names its own path (the shore
//! field is not baked from another city's shore).

use eo_data::DataPaths;

#[test]
fn a_city_without_a_shore_file_is_an_error_and_not_another_citys_shore() {
    let root = std::env::temp_dir().join(format!("eo-water-city-seam-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("public/data/sf")).unwrap();
    std::fs::create_dir_all(root.join("public/data/testville")).unwrap();
    std::fs::write(root.join("public/data/sf/sf-city.json.gz"), br#"{"boundary":[[0,0,10,0,10,10]]}"#).unwrap();
    std::fs::write(root.join("public/data/sf/sf-lots-parks.json.gz"), br#"{"greens":[{"kind":"beach","polygon":[0,0,10,0,10,10]}]}"#).unwrap();

    // San Francisco reads the files where they always were.
    let sf = DataPaths::for_city(&root, "sf").unwrap();
    assert_eq!(eo_water::load_boundary(&sf).unwrap().len(), 1);
    assert_eq!(eo_water::load_beaches(&sf).unwrap().len(), 1);

    // The other city has neither file.
    let other = DataPaths::for_city(&root, "testville").unwrap();
    let e = format!("{:#}", eo_water::load_boundary(&other).expect_err("no extract"));
    assert!(e.contains("testville-city.json.gz"), "{e}");
    assert!(eo_water::load_beaches(&other).is_err(), "no lots and parks file: the caller bakes with no beaches");
    let e = format!("{:#}", eo_water::load(&other, None).err().expect("no shore field without the extract"));
    assert!(e.contains("testville-city.json.gz"), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}
