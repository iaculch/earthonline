//! The hand-built (Blender) building list is San Francisco's content pack:
//! a city without it has an empty list, not an error and not San Francisco's.

use eo_assets::manifest::{load_blender_buildings, load_blender_buildings_for};

#[test]
fn a_city_without_hand_built_buildings_has_an_empty_list() {
    let root = eo_data::DataPaths::discover_root().unwrap();
    assert!(load_blender_buildings_for(&root, false).unwrap().is_empty());
    // (it does not even need the folder.)
    assert!(load_blender_buildings_for(std::path::Path::new("/nowhere"), false).unwrap().is_empty());
    // San Francisco (this process): the list as it always read, and still required.
    let (sf, here) = (load_blender_buildings_for(&root, true).unwrap(), load_blender_buildings(&root).unwrap());
    assert!(sf.len() > 300, "{} buildings", sf.len());
    assert_eq!(sf.iter().map(|b| b.id.clone()).collect::<Vec<_>>(), here.iter().map(|b| b.id.clone()).collect::<Vec<_>>());
    assert!(load_blender_buildings_for(std::path::Path::new("/nowhere"), true).is_err());
}
