//! The city seam in the kit tile cache key: San Francisco hashes the file
//! names it always hashed (so its key, and its cooked tiles, are the same),
//! and another city hashes its own (so it never shares them).

use eo_data::DataPaths;

#[test]
fn san_francisco_hashes_the_names_it_always_did() {
    let sf = DataPaths::for_city("/repo", "sf").unwrap();
    // the list as it was written in `inputs_key_with` before the seam.
    assert_eq!(
        eo_render::kit::inputs_key_files(&sf),
        [
            "public/data/sf/sf-city.json.gz",
            "public/data/sf/sf-footprints.json.gz",
            "public/data/sf/sf-footprint-supplement.json",
            "public/data/sf/sf-elevation.bin.gz",
            "native/eo-kit/data/district-era-prior.data.js",
            "public/data/sf/building-metadata/v1/index.json",
            "public/data/sf/building-metadata/v1-pack/index.json",
        ]
    );
}

#[test]
fn another_city_has_its_own_key() {
    let root = std::env::temp_dir().join(format!("eo-render-city-seam-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("public/data/testville")).unwrap();
    let sf = DataPaths::for_city(&root, "sf").unwrap();
    let other = DataPaths::for_city(&root, "testville").unwrap();
    let files = eo_render::kit::inputs_key_files(&other);
    assert_eq!(files[0], "public/data/testville/testville-city.json.gz");
    assert_eq!(files[6], "public/data/testville/building-metadata/v1-pack/index.json");
    assert!(files.iter().all(|f| !f.contains("/sf")), "{files:?}");
    // no file of either city is in this folder, so only the names differ.
    let palette = vec!["a".to_string()];
    assert_ne!(eo_render::kit::inputs_key(&sf, &palette, false), eo_render::kit::inputs_key(&other, &palette, false));
    assert_eq!(eo_render::kit::inputs_key(&sf, &palette, false), eo_render::kit::inputs_key(&DataPaths::for_city(&root, "sf").unwrap(), &palette, false));
    let _ = std::fs::remove_dir_all(&root);
}
