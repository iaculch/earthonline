//! The blanket 'jurisdiction table not yet authored' record over the real
//! cited table: San Francisco reads California's exactly as before; a city
//! whose jurisdiction has an approved record reads the borrowed table (all
//! of it, or the ids the record lists); a city whose jurisdiction has
//! neither a table nor a record reads nothing.
//!
//!   cargo test --release -p eo-data --test table_record

use eo_data::standards::{self, BorrowedIds, CaStandards, TableNotYetAuthored, TableUse};
use eo_data::*;

const ALL: TableNotYetAuthored = TableNotYetAuthored {
    jurisdiction: "testland",
    borrowed_table: "california",
    borrowed: BorrowedIds::AllConsumed,
    approved_by: "user (chat)",
    approved_on: "2026-11-24",
    retire_by: "when testland's own table is authored",
};

fn sf() -> DataPaths {
    DataPaths::discover().expect("repo data")
}

/// Another city, in a temporary root that holds its (empty) data folder and
/// a copy of the cited table where the repository keeps it.
fn other() -> DataPaths {
    static ROOT: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    let root = ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("eo-data-table-record-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let table = "scripts/world-data/sources/california-street-standards.json";
        std::fs::create_dir_all(root.join("public/data/testville")).unwrap();
        std::fs::create_dir_all(root.join("public/data").join(fixture::CITY_ID)).unwrap();
        std::fs::create_dir_all(root.join(table).parent().unwrap()).unwrap();
        std::fs::copy(sf().repo_root.join(table), root.join(table)).unwrap();
        root
    });
    DataPaths::for_city(root.clone(), "testville").expect("a city with a folder")
}

#[test]
fn san_francisco_reads_its_table_as_before() {
    let p = sf();
    if p.city.as_str() != city::DEFAULT {
        eprintln!("EO_CITY is set; San Francisco is not under test here");
        return;
    }
    assert_eq!(standards::table_file(&p).unwrap(), p.repo_root.join("scripts/world-data/sources/california-street-standards.json"));
    let ca = CaStandards::load(&p).unwrap();
    // the same table whatever the registry holds: no record is consulted.
    let with = CaStandards::load_in(&p, p.city.jurisdiction(), &[ALL]).unwrap();
    for id in [standards::CITY_LANE_ID, standards::STATE_LANE_ID, standards::STATE_URBAN_LANE_ID] {
        let v = ca.metric(id).unwrap();
        assert!(v > 0.0);
        assert_eq!(v.to_bits(), with.metric(id).unwrap().to_bits(), "{id}");
    }
    ca.check_deviations(standards::CALIFORNIA_STREET_DEVIATIONS).unwrap();
}

#[test]
fn a_recorded_jurisdiction_reads_the_borrowed_table() {
    let (p, ca) = (other(), CaStandards::load(&sf()).unwrap());
    let all = CaStandards::load_in(&p, Some("testland"), &[ALL]).expect("an approved record lends the table");
    for id in [standards::CITY_LANE_ID, standards::STATE_LANE_ID, standards::STATE_URBAN_LANE_ID] {
        assert_eq!(all.metric(id).unwrap().to_bits(), ca.metric(id).unwrap().to_bits(), "{id}");
    }
    all.check_table_record(&ALL).unwrap();

    // a record that lists its ids lends those and no other.
    let listed = TableNotYetAuthored { borrowed: BorrowedIds::Listed(&[standards::CITY_LANE_ID]), ..ALL };
    let some = CaStandards::load_in(&p, Some("testland"), &[listed]).unwrap();
    assert_eq!(some.metric(standards::CITY_LANE_ID).unwrap().to_bits(), ca.metric(standards::CITY_LANE_ID).unwrap().to_bits());
    let e = some.metric(standards::STATE_LANE_ID).unwrap_err().to_string();
    assert!(e.contains(standards::STATE_LANE_ID) && e.contains("testland") && e.contains(standards::TABLE_NOT_YET_AUTHORED), "{e}");
    assert!(some.metric_key(standards::STATE_LANE_ID, "minimum").is_err() && some.metric_range(standards::STATE_LANE_ID, "range").is_err());

    // a listed id the borrowed table does not have refuses the whole load.
    let unknown = TableNotYetAuthored { borrowed: BorrowedIds::Listed(&[standards::CITY_LANE_ID, "no-such-standard"]), ..ALL };
    let e = format!("{:#}", CaStandards::load_in(&p, Some("testland"), &[unknown]).err().expect("an unknown id"));
    assert!(e.contains("no-such-standard"), "{e}");
}

#[test]
fn a_jurisdiction_with_neither_a_table_nor_a_record_reads_nothing() {
    let p = other();
    let elsewhere = TableNotYetAuthored { jurisdiction: "otherland", ..ALL };
    let unapproved = TableNotYetAuthored { approved_by: "", ..ALL };
    let no_retire = TableNotYetAuthored { retire_by: "", ..ALL };
    for registry in [&[][..], &[elsewhere][..], &[unapproved][..], &[no_retire][..], standards::JURISDICTION_TABLE_DEVIATIONS] {
        let e = format!("{:#}", CaStandards::load_in(&p, Some("testland"), registry).err().expect("no table and no usable record"));
        assert!(e.contains("testland") && e.contains(standards::TABLE_NOT_YET_AUTHORED), "{e}");
    }
    let e = format!("{:#}", CaStandards::load_in(&p, Some("testland"), &[]).err().unwrap());
    assert!(e.contains("city \"testville\"") && e.contains("no street-standards table of its own"), "{e}");
}

/// A city this build does not define names no jurisdiction: it reads no
/// table, by any of the three ways in, though the table's file is there. The
/// error names the city and where it gets its jurisdiction.
#[test]
fn a_city_the_build_does_not_define_reads_no_table() {
    let p = other();
    assert_eq!(p.city.jurisdiction(), None);
    assert!(p.repo_root.join("scripts/world-data/sources/california-street-standards.json").is_file());
    let errors = [
        format!("{:#}", standards::table_of(&p.city).err().expect("no jurisdiction")),
        format!("{:#}", standards::table_file(&p).err().expect("no jurisdiction")),
        format!("{:#}", CaStandards::load(&p).err().expect("no jurisdiction")),
        format!("{:#}", CaStandards::load_in(&p, None, &[ALL]).err().expect("a record of another jurisdiction lends it nothing")),
    ];
    for e in errors {
        assert!(e.contains("city \"testville\"") && e.contains("CityId::jurisdiction") && e.contains("reads no table"), "{e}");
    }
}

/// The generated test fixture, under its reserved id, is the one city with no
/// jurisdiction that is told apart (`TableUse::Unassigned`) and reads the
/// default table as before.
#[test]
fn the_generated_fixture_alone_is_unassigned() {
    let p = DataPaths::for_city(other().repo_root, fixture::CITY_ID).expect("the fixture's folder");
    assert_eq!(p.city.jurisdiction(), None);
    assert!(matches!(standards::table_of(&p.city).unwrap(), TableUse::Unassigned { .. }));
    assert_eq!(standards::table_file(&p).unwrap(), p.repo_root.join("scripts/world-data/sources/california-street-standards.json"));
    assert!(CaStandards::load(&p).is_ok());
}
