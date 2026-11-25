//! A generated fixture city, to prove the city seam: a few blocks of streets,
//! eight buildings, a coast and a small elevation grid, with their own
//! projection centre in the southern hemisphere (`eo_data::fixture`), written
//! into a temporary repository root when the test starts. No file of it is
//! tracked. The root holds no `public/data/sf`, so nothing here can read a
//! San Francisco file: a loader that still asked for one would fail.
//!
//! This is its own test binary because the city is one per process: the
//! first use of the fixture points `EO_REPO_ROOT` and `EO_CITY` at it, once,
//! before any test reads either (every test starts by taking the fixture, and
//! waits while the first one sets it up). The tests then go as far down the
//! load path as runs without a GPU, in every crate the load passes through.
//! The last test starts the eo-app binary on the fixture and reports how far
//! a run gets on this computer.
//!
//!   cargo test --release -p eo-app --test fixture_city -- --nocapture
//!
//! `EO_FIXTURE_KEEP=<dir>` writes the fixture's root there and keeps it, to
//! drive the binary by hand:
//!   EO_REPO_ROOT=<dir> EO_CITY=fixture ./target/release/eo-app --bench --frames 60 --warmup 10 --cache <scratch> --out <scratch>
#![cfg(unix)]

use eo_data::city::Pack;
use eo_data::{DataPaths, fixture};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The reserved id: the one undefined city the standards table lets through.
const ID: &str = fixture::CITY_ID;

struct Fx {
    root: PathBuf,
    summary: fixture::Summary,
}

/// The real repository, from this crate's folder (never from the environment).
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-app is two levels down").to_path_buf()
}

/// Write the fixture under `root` and link what is not a city's beside it:
/// the workspace's own folders (each crate's tables and `native/assets`; not
/// the cache, the build or the bench output), the street standards under
/// `scripts/`, the shipped models under `public/assets` and the optional
/// `external/` sets. `public/data` holds the fixture alone.
fn build_root(root: &Path) -> fixture::Summary {
    let real = workspace_root();
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root.join("native")).unwrap();
    // the extract's one street value, the lift of the plain road ribbons, is
    // the exporter's own (eo-street's options), as San Francisco's file has it.
    let road_lift = eo_street::StreetOptions::load().expect("street options").road_lift;
    let summary = fixture::write(root, ID, Some(road_lift)).expect("write the fixture city");
    let link = |from: PathBuf, to: PathBuf| {
        if from.exists() {
            std::os::unix::fs::symlink(&from, &to).unwrap_or_else(|e| panic!("link {} -> {}: {e}", to.display(), from.display()));
        }
    };
    for e in std::fs::read_dir(real.join("native")).unwrap().flatten() {
        let name = e.file_name();
        if !["cache", "target", "bench-out"].contains(&name.to_string_lossy().as_ref()) {
            link(e.path(), root.join("native").join(&name));
        }
    }
    link(real.join("scripts"), root.join("scripts"));
    link(real.join("public/assets"), root.join("public/assets"));
    link(real.join("external"), root.join("external"));
    assert!(!root.join("public/data/sf").exists(), "the fixture's root must hold no San Francisco data");
    summary
}

/// The fixture, written once, and this process pointed at it.
fn fx() -> &'static Fx {
    static FX: OnceLock<Fx> = OnceLock::new();
    FX.get_or_init(|| {
        let root = match std::env::var_os("EO_FIXTURE_KEEP") {
            Some(d) => PathBuf::from(d),
            // one folder, written again by each run (a static is never dropped, so nothing would remove a folder per process).
            None => std::env::temp_dir().join("eo-fixture-city"),
        };
        let summary = build_root(&root);
        // SAFETY: set once, inside the lock every test takes before it reads
        // anything, so no other test thread reads the environment meanwhile.
        unsafe {
            std::env::set_var("EO_REPO_ROOT", &root);
            std::env::set_var(eo_data::city::ENV, ID);
            for v in ["EO_GROUND_SCALE", "EO_HEIGHT_SCALE", "EO_ROOF_COLOURS"] {
                std::env::remove_var(v);
            }
        }
        Fx { root, summary }
    })
}

fn paths() -> DataPaths {
    let f = fx();
    let p = DataPaths::discover().expect("the fixture's root and city");
    assert_eq!(p.repo_root, f.root);
    assert_eq!(p.city.as_str(), ID);
    p
}

#[test]
fn the_process_runs_the_fixture_city_and_holds_no_san_francisco_content() {
    let p = paths();
    assert_eq!(p.city_file("city.json.gz"), fx().root.join("public/data/fixture/fixture-city.json.gz"));
    assert!(p.city_file("city.json.gz").is_file() && p.city_file("elevation.bin.gz").is_file());
    // nothing of San Francisco's is under this root, by any name.
    assert!(!p.sf("sf-city.json.gz").exists() && !fx().root.join("public/data/sf").exists());
    for kind in ["footprints.json.gz", "footprint-supplement.json", "land-cover.bin.gz", "lots-parks.json.gz", "map-citywide.json.gz", "storm-drains.json.gz"] {
        assert!(!p.city_file(kind).exists(), "{kind} is not part of the fixture");
    }
    assert!(p.building_metadata_rel_dirs().iter().all(|d| !fx().root.join(d).exists()));
    // no content pack: every San Francisco table is off for this process.
    assert_eq!(eo_data::city::check_at_start().unwrap().as_str(), ID);
    for pack in Pack::ALL {
        assert!(!p.city.has(*pack) && !eo_data::city::has(*pack), "{pack:?}");
    }
    assert_eq!(eo_data::city::display_name(), "Fixture");
    // the ground plan is the surveyed one: no deviation is this city's.
    assert_eq!(eo_data::groundscale::scale(), 1.0);
    assert_eq!(eo_data::groundscale::source(), eo_data::groundscale::SURVEYED_CITY);
    assert_eq!(eo_data::groundscale::height_scale(), 1.0);
    assert_eq!(eo_data::groundscale::cache_tag(), "");
}

#[test]
fn eo_data_loads_the_city_and_its_ground_and_reports_no_land_cover() {
    let p = paths();
    let s = &fx().summary;
    let city = eo_data::City::load(&p).expect("the fixture city loads without a footprint pack");
    assert_eq!((city.roads.len(), city.buildings.len(), city.signals), (s.roads, s.buildings, s.signals));
    assert_eq!((city.merge.extract_records, city.merge.pack_records, city.merge.supplement_records), (s.buildings, 0, 0));
    assert!(city.ground_plan.is_none(), "no ground plan at scale 1");
    assert!(city.buildings.iter().all(|b| b.source == eo_data::BuildingSource::Extract && b.closed && b.ring.len() == 4 && b.height >= 3.0));
    assert_eq!(city.roads.iter().filter(|r| eo_data::standards::is_vehicle_way(&r.highway)).count(), s.vehicle_ways);
    assert_eq!(city.roads[0].name, "First Street");
    assert_eq!(city.roads[0].points64, (-2..=2).map(|i| [i as f64 * fixture::BLOCK_M, -2.0 * fixture::BLOCK_M]).collect::<Vec<_>>(), "as surveyed, not scaled");

    // the frames are the fixture's own meta, in the southern hemisphere.
    let frame = eo_data::Frame::load(&p).unwrap();
    assert_eq!(frame, eo_data::Frame::from_meta(&city.meta));
    assert_eq!(frame, eo_data::Frame::city());
    assert_eq!((frame.center_lat, frame.center_lon, frame.m_per_deg_lat), (fixture::CENTRE.0, fixture::CENTRE.1, fixture::M_PER_DEG_LAT));
    assert!((frame.m_per_deg_lon - fixture::m_per_deg_lon()).abs() < 1e-6);
    assert_ne!(frame, eo_data::Frame::sf());
    assert!(p.city.pinned_frame().is_none() && p.city.pinned_site().is_none());
    let (lat, lon) = frame.unproject(0.0, 1000.0);
    assert!(lat < fixture::CENTRE.0 && lon == fixture::CENTRE.1, "south is further from the equator here");
    let site = eo_data::city::Site::load(&p).unwrap();
    assert_eq!((site.latitude_deg, site.longitude_deg, site.utc_offset_hours), (fixture::CENTRE.0, fixture::CENTRE.1, 10.0));

    // the spawn is found on the city's own streets: the node at the centre.
    assert!(p.city.pinned_spawn().is_none());
    assert_eq!(eo_data::city::spawn_surveyed(), [0.0, 0.0]);

    // the elevation grid: the city-neutral container, a datum that is mean sea level.
    let grid = eo_data::ElevationGrid::load(&p).unwrap();
    assert_eq!(grid.meta.version, eo_data::ELEVATION_GRID_VERSION);
    assert_eq!(grid.meta.msl_above_datum_m, Some(0.0));
    assert_eq!(grid.datum_to_game_y, eo_data::SEA_LEVEL_Y);
    assert_ne!(grid.datum_to_game_y, eo_data::NAVD88_TO_GAME_Y);
    assert_eq!((grid.meta.origin_x, grid.meta.cell_size, grid.meta.width, grid.height_scale), (fixture::GRID_ORIGIN_M, fixture::GRID_CELL_M, fixture::GRID_CELLS, 1.0));
    for (x, z) in [(0.0, 0.0), (-204.0, 100.0), (300.0, -300.0)] {
        let y = grid.sample(x, z).unwrap();
        let want = fixture::land_height_m(x, z) + eo_data::SEA_LEVEL_Y;
        assert!((y - want).abs() < 0.05, "ground at ({x}, {z}): {y}, the fixture's hill is {want}");
    }
    let bed = grid.sample(fixture::SHORE_X_M + 60.0, 0.0).unwrap();
    assert!((bed - (fixture::SEA_BED_M + eo_data::SEA_LEVEL_Y)).abs() < 1e-6, "sea bed {bed}");
    assert!(grid.sample(2000.0, 0.0).is_none());
    assert!(grid.is_lidar_ground_cell(0, 0) && !grid.is_lidar_ground_cell(fixture::GRID_CELLS - 1, 0));

    // land cover: absent, and the error names this city's file (eo-app goes on without it).
    let e = format!("{:#}", eo_data::LandCover::load(&p).err().expect("no land cover in the fixture"));
    assert!(e.contains("fixture-land-cover.bin.gz") && !e.contains("sf-"), "{e}");

    // the standards are read from the (linked) table, for any city.
    assert!(eo_data::CaStandards::load(&p).is_ok());
}

#[test]
fn the_simulation_network_builds_from_the_fixtures_roads() {
    let p = paths();
    let s = &fx().summary;
    let mut src = eo_sim::native::load(&p).expect("the simulation source");
    assert_eq!(src.road_count(), s.vehicle_ways, "every vehicle way, no footpath");
    // a city without the drawn-street contract leaves out its bridge and
    // tunnel ways; the fixture has none, so every way stays.
    assert!(!p.city.has(Pack::StreetContract));
    assert_eq!(src.without_unbuilt_structures(&p.city), Some(0));
    assert_eq!(src.road_count(), s.vehicle_ways);
    let tiles = eo_sim::native::tiles_around(0.0, 0.0, 400.0);
    let build = src.build(&tiles);
    // 40 block edges, each with a lane a direction at least (one avenue is one-way).
    assert!(build.lanes.len() >= 2 * 40 - 4, "{} lanes", build.lanes.len());
    assert!(!build.footways.is_empty() && !build.segments.is_empty());
    assert_eq!(build.junctions.len(), s.signals, "the two surveyed signals stand at junctions");
    let mut net = eo_sim::Network::new(src.timing.clone());
    net.add(build);
    let (lanes, footways, nodes, _, junctions, _) = net.resident();
    assert!(lanes > 0 && footways > 0 && nodes >= 25, "{lanes} lanes, {footways} footways, {nodes} nodes");
    assert_eq!(junctions, s.signals);
    assert!(net.on_carriageway(50.0, 0.0, 0.0) && !net.on_carriageway(50.0, 50.0, 0.0));
    // a world steps on it.
    let mut world = eo_sim::World::new(net);
    let r = eo_sim::region::Region::new(&world.net, 0, eo_sim::region::RegionConfig::game_default(1), eo_sim::region::Focus { x: 0.0, z: 0.0, yaw: 0.0 });
    world.regions.push(r);
    for _ in 0..120 {
        world.step();
    }
    // the simulated-window oracle is San Francisco's: an error here, not its table.
    assert!(eo_sim::window_network(&p).is_err());
}

#[test]
fn the_kit_classifies_and_plans_the_buildings_without_the_district_prior() {
    let p = paths();
    assert!(eo_kit::classify::prior_store().is_none(), "the district and era prior is San Francisco's");
    assert!(eo_kit::city::load_exclusions().is_empty());
    let tenancy = eo_kit::tenancy::Tenancy::load(&p).expect("no building metadata is not an error");
    assert!(tenancy.units.is_empty());
    let city = eo_data::City::load(&p).unwrap();
    let kc = eo_kit::city::KitCity::build(&city, &tenancy, &eo_kit::city::load_exclusions());
    assert_eq!(kc.records.len(), fx().summary.buildings);
    assert!(kc.excluded.is_empty());
    assert!(kc.records.iter().all(|r| !r.presidio), "no record stands in a San Francisco area");
    let grid = eo_data::ElevationGrid::load(&p).unwrap();
    let mut planned = 0;
    for (i, r) in kc.records.iter().enumerate() {
        let c = eo_kit::pipeline::classify_loaded(r).unwrap_or_else(|| panic!("record {} is not classified", r.id));
        assert!(!c.archetype.is_empty(), "record {}", r.id);
        let n = r.polygon.len() as f64;
        let (x, z) = r.polygon.iter().fold((0.0, 0.0), |a, q| (a.0 + q.x / n, a.1 + q.z / n));
        if let Some(pl) = eo_kit::pipeline::plan_building(r, &kc.world, i as u32, grid.ground(x, z)) {
            assert!(eo_kit::pipeline::build_rung(&pl, 0).triangles() > 0, "record {}", r.id);
            planned += 1;
        }
    }
    assert_eq!(planned, kc.records.len(), "every fixture building is planned as a kit building");
}

#[test]
fn the_landmark_registry_is_empty() {
    let p = paths();
    let ca = eo_data::CaStandards::load(&p).unwrap();
    let grid = eo_data::ElevationGrid::load(&p).unwrap();
    let ground = |x: f64, z: f64| grid.sample(x, z);
    for opts in [eo_landmarks::set::Options::default(), eo_landmarks::set::Options::off()] {
        let set = eo_landmarks::LandmarkSet::build_with(&p, &ground, &ca, opts).expect("an empty set, not an error");
        assert!(set.landmarks.is_empty() && set.lights.is_empty() && set.tower_lights.is_empty());
        assert!(set.walls.is_empty() && set.structures.is_empty() && set.docks.is_empty() && set.berths.is_empty());
        assert!(set.press.is_none() && set.census.is_none() && set.access.is_none());
    }
    assert!(!eo_landmarks::features::landmarks_pack());
    assert!(!eo_landmarks::features::ferry_building() && !eo_landmarks::features::tram_tracks() && !eo_landmarks::features::corridor_palms());
    assert!(eo_landmarks::set::claimed_records().is_empty());
    assert!(eo_landmarks::access::AccessSet::build(&ground).decks.is_empty());
    let mut set = eo_landmarks::LandmarkSet::default();
    let r = set.add_plazas(&p, &|_, _| false, &[], &|_, _| 0.0, &|_, _| None, 0.5).expect("no plazas, not an error");
    assert_eq!((r.plazas, r.pieces, r.triangles), (0, 0, 0));
    // no hand-built building, no fast-travel viewpoint, no placed sound.
    assert!(eo_data::groundscale::hand_built_records_of(&p).unwrap().is_empty());
    assert!(eo_net::presence::viewpoints().unwrap().is_empty());
}

#[test]
fn the_street_survey_tables_are_empty() {
    let _ = paths();
    assert!(!eo_props::street_survey());
    let js = eo_props::JsProps::load().unwrap();
    assert!(js.trees.data.is_empty() && js.signs.posts.is_empty() && js.signs.plates.is_empty());
    assert!(!js.street_props.is_empty() && !js.vehicle_specs.is_empty(), "the rules' vocabulary stands");
    let f = eo_props::furniture::data::FurnitureJs::load().unwrap();
    assert!(f.meters.data.is_empty() && f.bike_racks.data.is_empty() && f.street_lights.ways.is_empty() && f.distribution_ways.is_empty());
    assert!(f.tree_overrides.is_empty() && f.overlays.is_empty() && f.buildings.ids.is_empty() && f.buildings.attrs.is_empty());
    assert!(f.street_points.bbox.is_none() && f.street_points.features.values().all(|p| p.xz.is_empty()));
    let pk = eo_props::parking_rules::ParkingJs::load().unwrap();
    assert!(pk.hydrants.is_empty() && pk.bus_stops.is_empty() && pk.lot_frontages.is_empty() && pk.closed_ways.is_empty() && pk.turn_lanes.is_empty() && pk.overlays.is_empty());
    let o = eo_props::overhead::OverheadJs::load().unwrap();
    for k in ["trolleyWireYes", "distributionWays", "lanternWays", "observed"] {
        assert!(o.tables[k].as_array().unwrap().is_empty(), "{k}");
    }
    for k in ["xs", "zs", "txs", "tzs", "trackOf", "ranges"] {
        assert!(o.tables["streetcar"][k].as_array().unwrap().is_empty(), "{k}");
    }
}

/// The drawn-street contract beside eo-street is San Francisco's. A city
/// without one has no drawn streets, the state `--no-streets` gives: the
/// loader says so, and the world a player and a server stand in is built on
/// the terrain whatever the caller asked for.
#[test]
fn no_street_contract_means_no_drawn_streets_and_a_world_on_the_terrain() {
    let p = paths();
    assert!(!eo_street::StreetCity::available());
    let e = format!("{:#}", eo_street::StreetCity::load().err().expect("no contract for this city"));
    assert!(e.contains("city fixture") && e.contains("no drawn-street contract"), "{e}");
    assert!(eo_props::load_street_world(&p).is_err() && eo_props::load_world(&p).is_err());
    // the options are the standards' and the exporter's rules, not a city's streets.
    assert!(eo_street::StreetOptions::load().is_ok());

    // asked for streets, the game world stands on the elevation grid.
    let game = eo_net::game::GameWorld::load(&p, true).expect("the game world without streets");
    assert!(!game.streets && game.structures.is_none() && game.decks.is_none());
    assert_eq!(game.city.buildings.len(), fx().summary.buildings);
    let y = game.ground.ground_y(0.0, 0.0);
    assert!((y - (fixture::land_height_m(0.0, 0.0) + eo_data::SEA_LEVEL_Y)).abs() < 0.05, "the ground is the terrain: {y}");
    // and so does a server's: the world and the simulation source together.
    let (g, src) = eo_server::load(true).expect("a server's world");
    assert!(!g.streets);
    assert_eq!(src.road_count(), fx().summary.vehicle_ways);
}

#[test]
fn the_water_is_baked_from_the_fixtures_coast_alone() {
    let p = paths();
    let rings = eo_water::load_boundary(&p).unwrap();
    assert_eq!(rings.len(), 1);
    assert!(eo_water::load_beaches(&p).is_err(), "no lots and parks file: no mapped beach");
    let w = eo_water::load(&p, None).expect("the shore field without beaches");
    assert!(!w.field_from_cache);
    // the strait's split of the sea is San Francisco's.
    assert!(!eo_data::city::has(Pack::StraitWaters));
}

/// The binary on the fixture. An unknown mode switch stops it after the city
/// is resolved: the run names the city, its missing content and the streets
/// being off, and the surveyed ground plan, and reads nothing of San Francisco's.
#[test]
fn the_binary_starts_on_the_fixture_city() {
    let f = fx();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_eo-app"))
        .args(["--bench", "--no-such-switch"])
        .env("EO_REPO_ROOT", &f.root)
        .env("EO_CITY", ID)
        .env_remove("EO_GROUND_SCALE")
        .env_remove("EO_HEIGHT_SCALE")
        .output()
        .expect("run eo-app");
    let e = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success());
    assert!(e.contains("unknown argument --no-such-switch"), "{e}");
    assert!(e.contains("city: fixture (EO_CITY / --city): -33.87 N 151.21 E, clock UTC+10"), "{e}");
    assert!(e.contains("has no content pack for:") && e.contains("StreetContract") && e.contains("Landmarks"), "{e}");
    assert!(e.contains("city: fixture has no drawn-street contract: streets are off, as with --no-streets"), "{e}");
    assert!(!e.contains("public/data/sf"), "{e}");
}

/// The whole program on the fixture, offscreen: `--bench` on one short path
/// at the city's own spawn, without the optional external sets or a cache.
/// It loads the world, cooks the kit buildings, draws frames and exits 0,
/// with no drawn street and nothing of San Francisco's. Needs a GPU, as the
/// crate's other bench tests do.
#[test]
fn the_bench_reaches_its_frames_on_the_fixture_city() {
    let f = fx();
    let out_dir = std::env::temp_dir().join(format!("eo-fixture-city-bench-{}", std::process::id()));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_eo-app"))
        .args(["--bench", "--frames", "8", "--warmup", "2", "--segments", "street_walk", "--width", "640", "--height", "360", "--no-external", "--no-cache", "--out"])
        .arg(&out_dir)
        .env("EO_REPO_ROOT", &f.root)
        .env("EO_CITY", ID)
        .env_remove("EO_GROUND_SCALE")
        .env_remove("EO_HEIGHT_SCALE")
        .output()
        .expect("run eo-app --bench");
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "eo-app --bench did not finish on the fixture city:\n{text}");
    assert!(text.contains("ground plan x1 (surveyed"), "{text}");
    assert!(text.contains("city fixture has no named bench paths: running street_walk and elevated_sweep at its spawn (0, 0)"), "{text}");
    assert!(text.contains("first frame at") && text.contains("[street_walk] 8 frames after 2 warm-up"), "{text}");
    assert!(text.contains("street objects/frame   median 0"), "no street is drawn:\n{text}");
    assert!(text.contains("models: 0 resident"), "no hand-built building:\n{text}");
    let cooked = text.lines().find(|l| l.contains("kit at the first path")).unwrap_or_else(|| panic!("no kit line:\n{text}"));
    assert!(!cooked.contains(" 0 cooked"), "the fixture's buildings are kit buildings: {cooked}");
    assert!(!text.contains("public/data/sf") && !text.contains("sf-city"), "{text}");
    let _ = std::fs::remove_dir_all(&out_dir);
}

/// The binary on the fixture city with `args`: (exit code, stdout, stderr).
fn run_app(args: &[&str]) -> (Option<i32>, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_eo-app"))
        .args(args)
        .env("EO_REPO_ROOT", &fx().root)
        .env("EO_CITY", ID)
        .env_remove("EO_GROUND_SCALE")
        .env_remove("EO_HEIGHT_SCALE")
        .env_remove("EO_CAPTURE_POSES")
        .output()
        .expect("run eo-app");
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Files under `dir`, at any depth (none when it was never made).
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().is_dir() { out.extend(files_under(&e.path())) } else { out.push(e.path()) }
    }
    out
}

/// The modes whose content is San Francisco's are refused by name on the fixture city,
/// before a frame is drawn: a card set and the offline audio scenes say one
/// line and end with exit 0, writing nothing; the dive sites and the
/// furnished house stop with one line that names the city and the pack
/// (exit 1, never a panic). Needs no GPU.
#[test]
fn san_franciscos_card_sets_scenes_dives_and_house_are_refused_by_name() {
    let out_dir = std::env::temp_dir().join(format!("eo-fixture-city-gates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    let out = out_dir.to_str().unwrap();
    for set in ["--cc0-shots", "--clutter-shots", "--sky-shots", "--structures-shots", "--light-shots", "--dusk-strip", "--so-shots", "--gs-shots", "--far-shots", "--hlod-shots", "--capture-props2", "--scene-cards"] {
        let (code, o, e) = run_app(&["--bench", set, "--no-external", "--no-cache", "--out", out]);
        let line = format!("{set}: city {ID} has none of these cards (their poses are San Francisco's named places); none written");
        assert_eq!(code, Some(0), "{set}:\n{o}\n{e}");
        assert_eq!(e.matches(&line).count(), 1, "{set}:\n{e}");
        assert!(!e.contains("has no named bench paths"), "{set} runs no path:\n{e}");
        assert!(!o.contains("wrote ") && !e.contains("panicked"), "{set}:\n{o}\n{e}");
    }
    let (code, o, e) = run_app(&["--audio-render", "all", "--out", out]);
    assert_eq!(code, Some(0), "{o}\n{e}");
    assert_eq!(e.matches(&format!("audio-render: city {ID} has none of these scenes (their streets and anchors are San Francisco's named places); none written")).count(), 1, "{e}");
    for (args, what, pack) in [
        (&["--bench", "--dive-site", "bay"][..], "has no dive site", "Pack::NamedPlaces"),
        (&["--bench", "--start-underwater"], "has no dive site", "Pack::NamedPlaces"),
        (&["--dive-site", "pacific"], "has no dive site", "Pack::NamedPlaces"),
        (&["--bench", "--beaver-house"], "has no furnished house", "Pack::HandBuiltBuildings"),
        (&["--house-furniture"], "has no furnished house", "Pack::HandBuiltBuildings"),
    ] {
        let (code, o, e) = run_app(args);
        assert_eq!(code, Some(1), "{args:?}:\n{o}\n{e}");
        let error: Vec<&str> = e.lines().filter(|l| l.starts_with("Error: ")).collect();
        assert_eq!(error.len(), 1, "{args:?}:\n{e}");
        assert!(error[0].starts_with(&format!("Error: city {ID} {what}")) && error[0].contains(pack), "{args:?}: {}", error[0]);
        assert!(!e.contains("panicked"), "{args:?}:\n{e}");
    }
    assert_eq!(files_under(&out_dir), Vec::<PathBuf>::new(), "a refused mode wrote a file");
    let _ = std::fs::remove_dir_all(&out_dir);
}

/// `--segments` naming only San Francisco's paths on the fixture city: an error that
/// names the city, the paths asked for and the paths it has (exit 1), where
/// the run used to index an empty list and panic; and `--structures
/// --tunnels`, which need a street world, are said once to be off. Needs a
/// GPU, as the crate's other bench tests do.
#[test]
fn another_citys_bench_paths_are_an_error_and_the_structures_are_said_to_be_off() {
    let out_dir = std::env::temp_dir().join(format!("eo-fixture-city-segments-{}", std::process::id()));
    let (code, o, e) = run_app(&["--bench", "--frames", "8", "--warmup", "2", "--segments", "city_overview,drive,golden_gate", "--structures", "--tunnels", "--width", "640", "--height", "360", "--no-external", "--no-cache", "--out", out_dir.to_str().unwrap()]);
    assert_eq!(code, Some(1), "{o}\n{e}");
    assert!(!e.contains("panicked"), "{e}");
    assert!(e.contains(&format!("Error: bench: city {ID} has no bench path named city_overview, drive, golden_gate (--segments); its paths are street_walk, elevated_sweep")), "{e}");
    assert!(!e.contains("has no named bench paths"), "no path ran:\n{e}");
    assert_eq!(e.matches(&format!("city: {ID} has no street world: --structures and --tunnels are off")).count(), 1, "{e}");
    assert_eq!(files_under(&out_dir), Vec::<PathBuf>::new());
    let _ = std::fs::remove_dir_all(&out_dir);
}

/// The fixture city's bench paths, from the binary: the two standard paths, the
/// paths found from its data under names of their own (the night walk, the
/// view over its extent, the walk along the shore nearest its spawn), then
/// the rain and fog variants; a run of the data-found paths draws its
/// frames, names the city first on its output and in its report, and its
/// budget line lists the city's own standard paths and none of San
/// Francisco's. Needs a GPU, as the crate's other bench tests do. It checks
/// that the paths exist and run, not what they cost or how they look.
#[test]
fn the_citys_own_bench_paths_run_and_the_report_names_the_city() {
    let out_dir = std::env::temp_dir().join(format!("eo-fixture-city-paths-{}", std::process::id()));
    let out = out_dir.to_str().unwrap();
    let (code, o, e) = run_app(&["--bench", "--frames", "8", "--warmup", "2", "--segments", "no_such_path", "--width", "640", "--height", "360", "--no-external", "--no-cache", "--out", out]);
    assert_eq!(code, Some(1), "{o}\n{e}");
    assert!(
        e.lines().any(|l| l == format!("Error: bench: city {ID} has no bench path named no_such_path (--segments); its paths are street_walk, elevated_sweep, night_street_walk, extent_overview, shore_walk, rain_street_walk, fog_elevated_sweep")),
        "{e}"
    );
    assert_eq!(files_under(&out_dir), Vec::<PathBuf>::new());

    let (code, o, e) = run_app(&["--bench", "--frames", "8", "--warmup", "2", "--segments", "night_street_walk,extent_overview,shore_walk", "--width", "640", "--height", "360", "--no-external", "--no-cache", "--out", out]);
    assert_eq!(code, Some(0), "{o}\n{e}");
    assert_eq!(o.lines().next(), Some(format!("city: {ID} (Fixture)").as_str()), "{o}");
    for path in ["night_street_walk", "extent_overview", "shore_walk"] {
        assert!(o.contains(&format!("[{path}] 8 frames after 2 warm-up")), "{path}:\n{o}\n{e}");
    }
    assert!(!e.contains("has no shore_walk path"), "{e}");
    assert!(e.contains("; then the city's own night_street_walk, extent_overview, shore_walk, route_walk, night_route_walk where its data gives them"), "{e}");
    assert!(o.contains("budget check: not run (none of [\"street_walk\", \"elevated_sweep\"] ran)"), "{o}");
    assert!(!o.contains("authored_street") && !o.contains("kit_street") && !o.contains("sidewalk_walk"), "a San Francisco path is named:\n{o}");
    let reports: Vec<PathBuf> = files_under(&out_dir).into_iter().filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    assert_eq!(reports.len(), 1, "{reports:?}");
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(&reports[0]).unwrap()).unwrap();
    assert_eq!(report["city"], ID);
    assert_eq!(report["budget_check"]["enforced_on"], serde_json::json!(["street_walk", "elevated_sweep"]));
    assert_eq!(report["budget_check"]["verdict"], "not run");
    let ran: Vec<&str> = report["segments"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(ran, ["night_street_walk", "extent_overview", "shore_walk"]);
    let _ = std::fs::remove_dir_all(&out_dir);
}
