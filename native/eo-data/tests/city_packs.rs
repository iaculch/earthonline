//! Default-deny for San Francisco's content in the city loader: a city
//! without a content pack (`eo_data::city::Pack`) loads with none of the
//! hand-authored San Francisco lists applied to its records, and San
//! Francisco loads exactly as before.
//!
//!   cargo test --release -p eo-data --test city_packs -- --nocapture

use eo_data::city::Pack;
use eo_data::*;
use std::io::Write;
use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-data-city-packs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn gz(path: &Path, json: &str) {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(json.as_bytes()).unwrap();
    std::fs::write(path, e.finish().unwrap()).unwrap();
}

/// A square footprint of side `s` at (x, z), as the files write a ring.
fn square(id: &str, x: f64, z: f64, s: f64) -> String {
    let (a, b, c, d) = (x, z, x + s, z + s);
    format!(r#"{{"id":{id},"building":"yes","height":9,"points":[{a},{b},{c},{b},{c},{d},{a},{d},{a},{b}]}}"#)
}

/// A city file and a footprint pack whose records carry the ids San
/// Francisco's hand lists name: `ds182` (superseded there), `ds9087` and OSM
/// way 432712476 (landmark-excluded there), beside two plain records.
fn write_city(dir: &Path, id: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let meta = r#""meta":{"center":{"lat":-33.87,"lon":151.21},"projection":{"metersPerDegreeLat":110574,"metersPerDegreeLon":92430,"axes":"x east, z south, metres"},"counts":{"roads":2,"detailBuildings":2,"coarseBuildings":0,"signals":0}}"#;
    let roads = r#""roads":[{"id":1,"name":"Far Street","highway":"residential","points":[900,900,1100,900]},{"id":2,"name":"Near Street","highway":"residential","points":[-40,30,60,30]},{"id":3,"name":"A path at the origin","highway":"footway","points":[0,0,5,0]}]"#;
    let extract = format!(r#""detailBuildings":[{},{}]"#, square("432712476", 100.0, 100.0, 20.0), square("7001", 200.0, 100.0, 20.0));
    gz(&dir.join(format!("{id}-city.json.gz")), &format!("{{{meta},{roads},{extract}}}"));
    let pack = format!(r#"{{"detailBuildings":[{},{},{}]}}"#, square(r#""ds182""#, 300.0, 100.0, 20.0), square(r#""ds9087""#, 400.0, 100.0, 20.0), square(r#""ds5""#, 500.0, 100.0, 20.0));
    gz(&dir.join(format!("{id}-footprints.json.gz")), &pack);
}

#[test]
fn another_city_keeps_the_records_san_franciscos_lists_drop_and_needs_no_hand_built_index() {
    let root = scratch("merge");
    write_city(&root.join("public/data/testville"), "testville");
    write_city(&root.join("public/data/sf"), "sf");
    let ids = |c: &City| {
        let mut v: Vec<String> = c.buildings.iter().map(|b| b.id.clone()).collect();
        v.sort();
        v
    };

    // another city: every record is its own; none is dropped by San Francisco's lists.
    let other = DataPaths::for_city(&root, "testville").unwrap();
    assert!(other.city.packs().is_empty());
    let c = City::load_at(&other, 1.0).expect("the city loads");
    assert_eq!(ids(&c), ["432712476", "7001", "ds182", "ds5", "ds9087"]);
    assert_eq!((c.merge.dropped_not_at_grade, c.merge.dropped_landmark_excluded), (0, 0));

    // on a scaled plan it needs no Blender index (this root has none) and moves no
    // record whole: no hand-built building and no landmark claim is another city's.
    assert!(groundscale::hand_built_records_of(&other).expect("an empty list is allowed").is_empty());
    // (1.5, not this process's own scale: the load then installs nothing process-wide.)
    let scaled = City::load_at(&other, 1.5).expect("the city loads on a scaled plan with no hand-built list");
    assert_eq!(ids(&scaled), ids(&c));
    assert_eq!(scaled.ground_plan.as_ref().map(|r| r.moved), Some(0));
    let b = scaled.buildings.iter().find(|b| b.id == "7001").unwrap();
    assert_eq!(b.points[0], 300.0, "every record is scaled about the origin");

    // the same files as San Francisco's: its lists apply, as they always did.
    let sf = DataPaths::for_city(&root, "sf").unwrap();
    assert_eq!(sf.city.packs(), Pack::ALL);
    let c = City::load_at(&sf, 1.0).expect("the city loads");
    assert_eq!(ids(&c), ["7001", "ds5"]);
    assert_eq!((c.merge.dropped_not_at_grade, c.merge.dropped_landmark_excluded), (1, 2));
    // ...and at San Francisco's scale it still requires the hand-built list (none in this root).
    let e = format!("{:#}", groundscale::hand_built_records_of(&sf).expect_err("San Francisco needs its Blender index"));
    assert!(e.contains("blender-buildings"), "{e}");
    assert!(City::load_at(&sf, 1.5).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn san_franciscos_hand_built_records_are_the_list_it_always_read() {
    let p = DataPaths::discover().expect("repo data");
    assert_eq!(p.city, CityId::sf(), "this test is San Francisco's fixture");
    let (now, before) = (groundscale::hand_built_records_of(&p).unwrap(), groundscale::hand_built_records(&p.repo_root).unwrap());
    assert!(before.len() > 300, "{} records", before.len());
    assert_eq!(now.len(), before.len());
    for (k, a) in &before {
        assert_eq!(format!("{a:?}"), format!("{:?}", now.get(k).expect(k)), "{k}");
    }
}

#[test]
fn another_citys_spawn_is_the_vehicle_way_vertex_nearest_its_origin() {
    // (the rule `City::load` installs for the process's own city; San Francisco's is pinned.)
    let ways: Vec<Vec<[f64; 2]>> = vec![vec![[900.0, 900.0], [1100.0, 900.0]], vec![[-40.0, 30.0], [60.0, 30.0]]];
    assert_eq!(eo_data::city::spawn_on_roads(ways.iter().map(|w| w.as_slice()), 1.0), Some([-40.0, 30.0]));
    assert_eq!(CityId::sf().pinned_spawn(), Some(eo_data::city::SF_SPAWN_SURVEYED));
    assert_eq!(eo_data::city::spawn_surveyed(), eo_data::city::SF_SPAWN_SURVEYED, "this process is San Francisco");
}
