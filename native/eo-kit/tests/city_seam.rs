//! The city seam in the tenancy reader: a city reads its own
//! building-metadata packs, and a city with none has no recorded tenancy
//! (not another city's).

use eo_data::DataPaths;
use eo_kit::tenancy::Tenancy;

#[test]
fn a_city_without_packs_has_no_tenancy_and_not_another_citys() {
    let root = std::env::temp_dir().join(format!("eo-kit-city-seam-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let pack = root.join("public/data/sf/building-metadata/v1");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::create_dir_all(root.join("public/data/testville")).unwrap();
    std::fs::write(pack.join("index.json"), br#"{"tiles":{"0_0":{"file":"t.json"}}}"#).unwrap();
    std::fs::write(pack.join("t.json"), br#"{"buildings":{"7":{"groundFloor":{"units":[{"category":"retail","subtype":"cafe"}]}}}}"#).unwrap();

    // San Francisco reads the pack where it always was.
    let sf = Tenancy::load(&DataPaths::for_city(&root, "sf").unwrap()).unwrap();
    assert_eq!(sf.tiles_read, 1);
    assert_eq!(sf.units.get("7").map(Vec::len), Some(1));

    // The other city has no pack: nothing recorded, nothing borrowed.
    let other = Tenancy::load(&DataPaths::for_city(&root, "testville").unwrap()).unwrap();
    assert_eq!(other.tiles_read, 0);
    assert!(other.units.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
