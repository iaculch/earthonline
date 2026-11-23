//! A process whose city has no content pack (its own test binary: the packs
//! are pinned for the whole process, as `groundscale::pin` is): the ground
//! plan is the surveyed one without the deviation registry being asked, no
//! roof-colour table is read, and the spawn is the map origin until a city
//! is loaded.
//!
//!   cargo test --release -p eo-data --test city_no_packs -- --nocapture

use eo_data::city::Pack;
use eo_data::*;

#[test]
fn a_city_without_packs_is_surveyed_and_reads_no_san_francisco_table() {
    eo_data::city::pin_packs(&[]);
    for p in Pack::ALL {
        assert!(!eo_data::city::has(*p), "{p:?}");
    }
    // the ground plan: 1.0 unless the run says otherwise (`--ground-scale` still wins).
    if std::env::var("EO_GROUND_SCALE").map_or(true, |v| v.trim().is_empty()) {
        assert_eq!(groundscale::scale(), 1.0);
        assert_eq!(groundscale::source(), groundscale::SURVEYED_CITY);
        assert!(!groundscale::active());
        assert_eq!(groundscale::cache_tag(), "");
    }
    if std::env::var("EO_HEIGHT_SCALE").map_or(true, |v| v.trim().is_empty()) {
        assert_eq!(groundscale::height_scale(), 1.0);
        assert_eq!(groundscale::height_source(), groundscale::SURVEYED_CITY);
    }
    // San Francisco's approved deviation is untouched: it is simply not this city's.
    assert_eq!(standards::ground_plan_scale().unwrap(), 1.25);
    // the roof-colour table: none, unless the run names one.
    if std::env::var("EO_ROOF_COLOURS").map_or(true, |v| v.is_empty()) {
        assert_eq!(roof_colours::table_path(std::path::Path::new("/repo")), None);
        assert!(roof_colours::install(std::path::Path::new("/repo")).is_none());
        assert_eq!(roof_colours::cache_tag(), "");
    }
    // the spawn: no named place, so the map origin until the city's roads are read.
    assert_eq!(eo_data::city::spawn_surveyed(), [0.0, 0.0]);
    eo_data::city::install_spawn([12.0, -7.0]);
    assert_eq!(eo_data::city::spawn_surveyed(), [12.0, -7.0]);
}
