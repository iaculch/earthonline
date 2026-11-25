//! Sydney (`eo_data::city::SYDNEY`, `public/data/sydney/`) as this process's
//! city, as far down the load path as runs without a GPU, in every crate the
//! load passes through, and then the binary itself.
//!
//! The temporary root links `public/data/sydney`, the workspace's own
//! folders, `scripts/`, `public/assets` and the optional `external/` sets
//! from the repository. It holds no `public/data/sf`, so nothing here can
//! read a San Francisco file: a loader that still asked for one would fail
//! (as `tests/fixture_city.rs` holds the generated fixture).
//!
//! What this checks is that the city loads and runs on its own data with
//! none of San Francisco's content. It makes no claim about how the city
//! looks: the pack has no drawn streets, no building parts, an estimated
//! ground and no far shore.
//!
//! This is its own test binary because the city is one per process.
//!
//!   cargo test --release -p eo-app --test sydney_city -- --nocapture
//!
//! `EO_SYDNEY_KEEP=<dir>` writes the root there and keeps it, to drive the
//! binary by hand:
//!   EO_REPO_ROOT=<dir> EO_CITY=sydney ./target/release/eo-app --bench --frames 60 --warmup 10 --cache <scratch> --out <scratch>
#![cfg(unix)]

use eo_data::DataPaths;
use eo_data::city::Pack;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const ID: &str = eo_data::city::SYDNEY;

/// The real repository, from this crate's folder (never from the environment).
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-app is two levels down").to_path_buf()
}

fn build_root(root: &Path) {
    let real = workspace_root();
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root.join("native")).unwrap();
    std::fs::create_dir_all(root.join("public/data")).unwrap();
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
    link(real.join("public/data").join(ID), root.join("public/data").join(ID));
    assert!(root.join("public/data/sydney/sydney-city.json.gz").is_file(), "public/data/sydney is not built");
    assert!(!root.join("public/data/sf").exists(), "the root must hold no San Francisco data");
}

/// The root, written once, and this process pointed at it.
fn root() -> &'static PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let root = match std::env::var_os("EO_SYDNEY_KEEP") {
            Some(d) => PathBuf::from(d),
            None => std::env::temp_dir().join("eo-sydney-city"),
        };
        build_root(&root);
        // SAFETY: set once, inside the lock every test takes before it reads
        // anything, so no other test thread reads the environment meanwhile.
        unsafe {
            std::env::set_var("EO_REPO_ROOT", &root);
            std::env::set_var(eo_data::city::ENV, ID);
            for v in ["EO_GROUND_SCALE", "EO_HEIGHT_SCALE", "EO_ROOF_COLOURS"] {
                std::env::remove_var(v);
            }
        }
        root
    })
}

fn paths() -> DataPaths {
    let r = root();
    let p = DataPaths::discover().expect("the root and the city");
    assert_eq!(&p.repo_root, r);
    assert_eq!(p.city.as_str(), ID);
    p
}

fn city() -> &'static eo_data::City {
    static C: OnceLock<eo_data::City> = OnceLock::new();
    C.get_or_init(|| eo_data::City::load(&paths()).expect("sydney loads"))
}

fn raw_city() -> serde_json::Value {
    serde_json::from_slice(&eo_data::read_maybe_gzip(&paths().city_file("city.json.gz")).unwrap()).unwrap()
}

#[test]
fn the_process_runs_sydney_and_holds_no_san_francisco_content() {
    let p = paths();
    assert!(!p.sf("sf-city.json.gz").exists() && !root().join("public/data/sf").exists());
    assert_eq!(eo_data::city::check_at_start().unwrap().as_str(), ID);
    for pack in Pack::ALL {
        assert!(!p.city.has(*pack) && !eo_data::city::has(*pack), "{pack:?}");
    }
    assert_eq!(eo_data::city::display_name(), "Sydney");
    assert_eq!(eo_data::groundscale::scale(), 1.0);
    assert_eq!(eo_data::groundscale::source(), eo_data::groundscale::SURVEYED_CITY);
    assert_eq!(eo_data::groundscale::height_scale(), 1.0);
    assert_eq!(eo_data::groundscale::cache_tag(), "");
    assert_eq!(eo_data::Frame::city(), eo_data::Frame::load(&p).unwrap());
    assert_eq!(eo_data::city::Site::load(&p).unwrap(), eo_data::city::Site::SYDNEY);
    // the standards are California's, under the one blanket record.
    assert!(matches!(eo_data::standards::table_of(&p.city).unwrap(), eo_data::standards::TableUse::Borrowed { record, .. } if record.jurisdiction == "nsw"));
    assert!(eo_data::CaStandards::load(&p).is_ok());
}

/// The simulation's network from Sydney's roads: every vehicle way of the
/// file is taken, the whole extent builds, and a world steps on it.
#[test]
fn the_simulation_network_builds_from_sydneys_roads() {
    let p = paths();
    let c = city();
    let vehicle = c.roads.iter().filter(|r| eo_data::standards::is_vehicle_way(&r.highway)).count();
    let src = eo_sim::native::load(&p).expect("the simulation source");
    // no way is refused: the source keeps every vehicle way with two points or more.
    assert_eq!(vehicle, 5_937);
    assert_eq!(src.road_count(), vehicle, "a vehicle way of the file was refused");

    // every tile of the extent, in one delivery.
    let e = &raw_city()["meta"]["extent"];
    let (min_x, max_x, min_z, max_z) = (e["minX"].as_f64().unwrap(), e["maxX"].as_f64().unwrap(), e["minZ"].as_f64().unwrap(), e["maxZ"].as_f64().unwrap());
    let half = ((max_x - min_x) / 2.0).max((max_z - min_z) / 2.0);
    let tiles = eo_sim::native::tiles_around((min_x + max_x) / 2.0, (min_z + max_z) / 2.0, half);
    let t = std::time::Instant::now();
    let build = src.build(&tiles);
    let (built_lanes, built_segments, built_junctions) = (build.lanes.len(), build.segments.len(), build.junctions.len());
    let mut net = eo_sim::Network::new(src.timing.clone());
    net.add(build);
    let (lanes, footways, nodes, foot_nodes, junctions, resident_tiles) = net.resident();
    // the file's own tags, for the report: the simulation has no roundabout rule.
    let raw = raw_city();
    let roundabouts = raw["roads"].as_array().unwrap().iter().filter(|r| r["junction"] == "roundabout" || r["junction"] == "mini_roundabout").count();
    let with_lanes = c.roads.iter().filter(|r| eo_data::standards::is_vehicle_way(&r.highway)).count();
    eprintln!(
        "sydney sim network: {vehicle} vehicle ways taken of {with_lanes} (0 refused); {} tiles asked, {resident_tiles} resident; {lanes} lanes ({built_lanes} built), {built_segments} segments, {nodes} nodes, {footways} footways, {foot_nodes} foot nodes, {junctions} signalised junctions ({built_junctions} built) from {} signal nodes; {roundabouts} road records tagged as a roundabout (no roundabout rule: they are one-way lanes); built in {:.0} ms",
        tiles.len(),
        c.signals,
        t.elapsed().as_secs_f64() * 1000.0
    );
    assert!(lanes > 2 * 3_000, "{lanes} lanes");
    assert!(nodes > 2_000 && footways > 0, "{nodes} nodes, {footways} footways");
    // signal nodes are one per approach in the file; the builder clusters them into junctions.
    assert!(junctions > 100 && junctions <= c.signals, "{junctions} junctions from {} signal nodes", c.signals);

    // a world steps on it at the city's own spawn.
    let spawn = eo_data::city::spawn_surveyed();
    let mut world = eo_sim::World::new(net);
    let r = eo_sim::region::Region::new(&world.net, 0, eo_sim::region::RegionConfig::game_default(1), eo_sim::region::Focus { x: spawn[0], z: spawn[1], yaw: 0.0 });
    world.regions.push(r);
    for _ in 0..120 {
        world.step();
    }
    // the simulated-window oracle is San Francisco's: an error here, not its table.
    assert!(eo_sim::window_network(&p).is_err());
}

/// The kit on Sydney's buildings, with the generic classifier (the district
/// and era prior is San Francisco's), no tenancy and no exclusion list.
#[test]
fn the_kit_classifies_sydneys_buildings_without_the_district_prior() {
    let p = paths();
    assert!(eo_kit::classify::prior_store().is_none(), "the district and era prior is San Francisco's");
    assert!(eo_kit::city::load_exclusions().is_empty());
    let tenancy = eo_kit::tenancy::Tenancy::load(&p).expect("no building metadata is not an error");
    assert!(tenancy.units.is_empty());
    let c = city();
    let kc = eo_kit::city::KitCity::build(c, &tenancy, &eo_kit::city::load_exclusions());
    assert_eq!(kc.records.len(), c.buildings.len());
    assert_eq!(kc.records.len(), 10_774);
    assert!(kc.excluded.is_empty());
    assert!(kc.records.iter().all(|r| !r.presidio), "no record stands in a San Francisco area");

    let mut mix: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut height_from: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut unclassified = 0;
    for r in &kc.records {
        match eo_kit::pipeline::classify_loaded(r) {
            Some(cl) => {
                assert!(!cl.archetype.is_empty(), "record {}", r.id);
                *mix.entry(cl.archetype).or_default() += 1;
                *height_from.entry(cl.height_source).or_default() += 1;
            }
            None => unclassified += 1,
        }
    }
    let n = kc.records.len();
    let mut by_count: Vec<(&str, usize)> = mix.iter().map(|(k, v)| (*k, *v)).collect();
    by_count.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    eprintln!("sydney kit: {n} records, {unclassified} not classified; archetypes: {}", by_count.iter().map(|(k, v)| format!("{k} {v} ({:.1} %)", *v as f64 * 100.0 / n as f64)).collect::<Vec<_>>().join(", "));
    eprintln!("sydney kit: height from: {height_from:?}");
    assert_eq!(unclassified, 0, "every record of three points or more is classified");
    assert!(mix.len() >= 3, "one class for a whole city centre: {mix:?}");

    // a sample is planned and meshed on the city's own ground (every 23rd record).
    let grid = eo_data::ElevationGrid::load(&p).unwrap();
    let (mut tried, mut planned) = (0, 0);
    for (i, r) in kc.records.iter().enumerate().step_by(23) {
        let k = r.polygon.len() as f64;
        let (x, z) = r.polygon.iter().fold((0.0, 0.0), |a, q| (a.0 + q.x / k, a.1 + q.z / k));
        tried += 1;
        if let Some(pl) = eo_kit::pipeline::plan_building(r, &kc.world, i as u32, grid.ground(x, z)) {
            assert!(eo_kit::pipeline::build_rung(&pl, 0).triangles() > 0, "record {}", r.id);
            planned += 1;
        }
    }
    eprintln!("sydney kit: {planned} of {tried} sampled records planned and meshed as kit buildings");
    assert!(planned * 10 >= tried * 9, "{planned} of {tried} sampled records planned");
}

#[test]
fn the_landmark_registry_and_the_survey_tables_are_empty() {
    let p = paths();
    let ca = eo_data::CaStandards::load(&p).unwrap();
    let grid = eo_data::ElevationGrid::load(&p).unwrap();
    let ground = |x: f64, z: f64| grid.sample(x, z);
    let set = eo_landmarks::LandmarkSet::build_with(&p, &ground, &ca, eo_landmarks::set::Options::default()).expect("an empty set, not an error");
    assert!(set.landmarks.is_empty() && set.lights.is_empty() && set.structures.is_empty() && set.docks.is_empty());
    assert!(!eo_landmarks::features::landmarks_pack());
    assert!(eo_landmarks::set::claimed_records().is_empty());
    assert!(eo_data::groundscale::hand_built_records_of(&p).unwrap().is_empty());
    assert!(eo_net::presence::viewpoints().unwrap().is_empty());
    assert!(!eo_props::street_survey());
    let js = eo_props::JsProps::load().unwrap();
    assert!(js.trees.data.is_empty() && js.signs.posts.is_empty() && js.signs.plates.is_empty());
}

/// Sydney holds no `StreetContract` pack (that is San Francisco's frozen
/// export, which Sydney must never be handed), and its streets come from the
/// contract file of its own folder: asked for streets, the world a player
/// and a server stand in is built on them; without streets it is built on
/// the terrain, as it was before Sydney had a contract.
#[test]
fn sydneys_streets_come_from_its_own_contract_and_without_them_the_world_is_on_the_terrain() {
    let p = paths();
    assert!(!p.city.has(Pack::StreetContract));
    assert!(!eo_street::StreetCity::available());
    let e = format!("{:#}", eo_street::StreetCity::load().err().expect("no contract for this city"));
    assert!(e.contains("city sydney") && e.contains("no drawn-street contract"), "{e}");
    // the street world is built from Sydney's own contract file.
    assert_eq!(p.city.street_contract(), Some(eo_data::city::StreetContract::CityFile(eo_data::city::STREET_CONTRACT_KIND)));
    let street = eo_props::load_street_world(&p).expect("Sydney's street world");
    assert!(eo_props::load_world(&p).is_ok());
    assert!(eo_street::StreetOptions::load().is_ok());

    // without streets (`--no-streets`), the game world stands on the elevation grid.
    let game = eo_net::game::GameWorld::load(&p, false).expect("the game world without streets");
    assert!(!game.streets && game.structures.is_none() && game.decks.is_none());
    assert_eq!(game.city.buildings.len(), 10_774);
    let grid = eo_data::ElevationGrid::load(&p).unwrap();
    let spawn = eo_data::city::spawn_surveyed();
    let (y, want) = (game.ground.ground_y(spawn[0], spawn[1]), grid.sample(spawn[0], spawn[1]).unwrap());
    assert!((y - want).abs() < 0.05, "the ground at the spawn is the terrain: {y} against {want}");
    assert!(want > eo_data::SEA_LEVEL_Y, "the spawn is on land");
    // asked for streets, it stands on the drawn street: the spawn (a vertex of Pitt Street) is on a
    // carriageway, and the surface a body stands on there is the street's, not the terrain's carpet.
    let on = eo_net::game::GameWorld::load(&p, true).expect("the game world on its streets");
    assert!(on.streets && on.structures.is_none() && on.decks.is_none());
    assert_eq!(on.city.buildings.len(), 10_774);
    assert_eq!(street.paved_layer_at(spawn[0], spawn[1]), Some(eo_street::Layer::Carriageway), "the spawn is on a drawn carriageway");
    let mut collision = eo_player::CollisionWorld::new(on.ground.clone(), on.buildings.clone(), 2);
    collision.load_blocking(glam::DVec3::new(spawn[0], want, spawn[1]), eo_player::world::LOAD_RADIUS_M);
    let (stood, paved) = (collision.surface_y(spawn[0], spawn[1]), street.paved_at(spawn[0], spawn[1]).unwrap());
    assert!((stood - paved).abs() < 0.05, "a body at the spawn stands on the street surface: {stood} against {paved}");
    // a server's world and simulation source together. Without streets its source leaves out the
    // bridge and tunnel ways nobody draws or builds
    // (`the_simulation_runs_no_traffic_on_sydneys_unbuilt_structures`) and nothing else.
    let (g, src) = eo_server::load(false).expect("a server's world without streets");
    assert!(!g.streets);
    assert_eq!(src.road_count(), 5_937 - structure_vehicle_ways());
    // with streets it also leaves out the vehicle ways the contract does not draw.
    let (g, src) = eo_server::load(true).expect("a server's world on its streets");
    assert!(g.streets);
    let drawn = eo_data::street_contract::drawn_way_ids(&p).unwrap().expect("a contract file");
    let drawn_records = city().roads.iter().filter(|r| eo_data::standards::is_vehicle_way(&r.highway) && drawn.contains(eo_data::sim_source::way_of_road_id(&r.id))).count();
    assert_eq!(src.road_count(), drawn_records);
    assert!(drawn_records > 4_000 && drawn_records < 5_937 - structure_vehicle_ways(), "{drawn_records}");
}

/// Sydney's vehicle ways tagged as a bridge or a tunnel, from the file.
fn structure_vehicle_ways() -> usize {
    city().roads.iter().filter(|r| eo_data::standards::is_vehicle_way(&r.highway) && (r.bridge || r.tunnel)).count()
}

/// Game metres of a latitude and longitude on Sydney's own projection.
fn at(lat: f64, lon: f64) -> [f64; 2] {
    let f = eo_data::Frame::load(&paths()).unwrap();
    [(lon - f.center_lon) * f.m_per_deg_lon, -(lat - f.center_lat) * f.m_per_deg_lat]
}

/// What a fleet did over a run (`traffic_after`).
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)] // printed whole
struct Traffic {
    cars: usize,
    /// Cars faster than 0.5 m/s, the mean of a sample each second (San
    /// Francisco's own test asks for 8 of 42 at one instant).
    mean_moving: f64,
    /// Cars that have stood for the last two minutes of the run.
    stuck_2min: usize,
    /// The longest any car stood without moving, seconds.
    longest_stand_s: f64,
    dead_end_respawns: u64,
    gridlock_respawns: u64,
    respawns: u64,
    recycles: u64,
    lanes: usize,
    dead_end_lanes: usize,
}

/// A world of the game's default population around `focus` on `src`, run for
/// `seconds` at 60 steps a second.
fn traffic_after(src: &eo_sim::native::NativeSource, focus: [f64; 2], seconds: usize) -> Traffic {
    use eo_sim::region::{Focus, Region, RegionConfig};
    let mut net = eo_sim::Network::new(src.timing.clone());
    net.add(src.build(&eo_sim::native::tiles_around(focus[0], focus[1], 600.0)));
    let (lanes, dead_end_lanes) = (net.alive_lanes().count(), net.lanes.iter().filter(|l| l.alive && l.terminus).count());
    let mut world = eo_sim::World::new(net);
    let f = |t: f64| {
        let a = t * 1.4 / 40.0;
        Focus { x: focus[0] + 40.0 * a.cos(), z: focus[1] + 40.0 * a.sin(), yaw: a + std::f64::consts::FRAC_PI_2 }
    };
    world.regions.push(Region::new(&world.net, 0, RegionConfig::game_default(1), f(0.0)));
    let mut stood: std::collections::HashMap<u32, f64> = Default::default();
    let (mut moving_sum, mut longest) = (0usize, 0.0f64);
    for s in 0..seconds * 60 {
        world.set_focus(0, f(s as f64 / 60.0));
        world.step();
        if s % 60 == 59 {
            let fleet = &world.regions[0].fleet;
            moving_sum += fleet.cars.iter().filter(|c| c.speed > 0.5).count();
            for c in &fleet.cars {
                let t = stood.entry(c.id).or_default();
                *t = if c.speed < 0.05 { *t + 1.0 } else { 0.0 };
                longest = longest.max(*t);
            }
        }
    }
    let r = &world.regions[0];
    Traffic {
        cars: r.fleet.cars.len(),
        mean_moving: moving_sum as f64 / seconds as f64,
        stuck_2min: r.fleet.cars.iter().filter(|c| stood.get(&c.id).is_some_and(|t| *t >= 120.0)).count(),
        longest_stand_s: longest,
        dead_end_respawns: r.fleet.stats.terminus_respawns,
        gridlock_respawns: r.fleet.stats.gridlock_respawns,
        respawns: r.fleet.stats.respawns,
        recycles: r.stats.car_recycles,
        lanes,
        dead_end_lanes,
    }
}

/// A city without the drawn-street contract runs no lane on a bridge or
/// tunnel way: nothing draws or builds one, so a car there would cross open
/// water or a hillside on a road nobody can see. The streets those ways met
/// end there; the fleet's dead-end rule takes the cars that reach an end, and
/// the traffic keeps moving (measured at the spawn and at the Harbour
/// Bridge's southern approach, where the most ways end).
#[test]
fn the_simulation_runs_no_traffic_on_sydneys_unbuilt_structures() {
    use std::collections::HashSet;
    let p = paths();
    let c = city();
    let structure: HashSet<String> = eo_data::sim_source::SimSource::load(&p).unwrap().roads.into_iter().filter(|r| r.bridge || r.tunnel).map(|r| r.id).collect();
    let n = structure_vehicle_ways();
    assert_eq!(n, 370, "Sydney's bridge and tunnel vehicle ways");
    let kept = eo_sim::native::load(&p).unwrap();
    let mut src = eo_sim::native::load(&p).unwrap();
    assert_eq!(src.without_unbuilt_structures(&p.city), Some(n));
    assert_eq!(src.road_count(), 5_937 - n);

    // the whole extent: no lane's way is a bridge or a tunnel.
    let e = &raw_city()["meta"]["extent"];
    let (min_x, max_x, min_z, max_z) = (e["minX"].as_f64().unwrap(), e["maxX"].as_f64().unwrap(), e["minZ"].as_f64().unwrap(), e["maxZ"].as_f64().unwrap());
    let half = ((max_x - min_x) / 2.0).max((max_z - min_z) / 2.0);
    let tiles = eo_sim::native::tiles_around((min_x + max_x) / 2.0, (min_z + max_z) / 2.0, half);
    let way_of = |key: &str| key.strip_prefix('n').and_then(|k| k.split(':').next()).expect("a native lane key").to_string();
    let (all, built) = (kept.build(&tiles), src.build(&tiles));
    let on_structures = all.lanes.iter().filter(|l| structure.contains(&way_of(&l.key))).count();
    assert!(on_structures > 300, "{on_structures}");
    // (fewer than that many more: a street no longer split where a structure way met it is one piece.)
    assert!(built.lanes.len() <= all.lanes.len() - on_structures, "{} lanes of {} with {on_structures} on structures", built.lanes.len(), all.lanes.len());
    assert!(built.lanes.iter().all(|l| !structure.contains(&way_of(&l.key))), "a lane is left on a bridge or tunnel way");
    // the named ones are among them.
    for name in ["Bradfield Highway", "Cahill Expressway", "Sydney Harbour Tunnel", "Western Distributor"] {
        assert!(c.roads.iter().any(|r| r.name == name && (r.bridge || r.tunnel)), "{name}");
        assert!(all.lanes.iter().any(|l| l.street == name && structure.contains(&way_of(&l.key))), "{name} had lanes");
        assert!(built.lanes.iter().all(|l| l.street != name || !structure.contains(&way_of(&l.key))));
    }

    // the fleet with the new dead ends, ten minutes at each place, beside the
    // same run with the structure ways kept.
    let spawn = eo_data::groundscale::plan(eo_data::city::spawn_surveyed());
    for (place, focus) in [("spawn", spawn), ("Bradfield Highway approach", at(-33.8550, 151.2093)), ("Cahill Expressway at the Quay", at(-33.86125, 151.2110))] {
        let was = traffic_after(&kept, focus, 600);
        let now = traffic_after(&src, focus, 600);
        eprintln!("sydney traffic at the {place} over 600 s: structure ways kept {was:?}; left out {now:?}");
        assert_eq!(now.cars, 42, "the default fleet is whole at the {place}");
        // Not a jam. San Francisco's own bar for "traffic flows" is 8 of the 42
        // cars moving; here it is the mean over the ten minutes, and it is not
        // far under the same run with the structure ways kept. The relief
        // rule for a gridlock is not what keeps it so.
        assert!(now.mean_moving >= 8.0, "{:.1} of 42 cars move on average at the {place}", now.mean_moving);
        assert!(now.mean_moving >= 0.75 * was.mean_moving, "at the {place} {:.1} cars move on average, {:.1} with the structure ways kept", now.mean_moving, was.mean_moving);
        assert!(now.gridlock_respawns <= was.gridlock_respawns + 6, "gridlock respawns at the {place}: {} against {} with the ways kept", now.gridlock_respawns, was.gridlock_respawns);
    }
}

/// What the simulated agents stand on: with no drawn streets and no contract,
/// the terrain with its road ribbons, the lift the city file's own (the
/// ribbons' in eo-render `scene`), so a car is on the ribbon and not under it.
#[test]
fn sydneys_cars_stand_on_the_road_ribbon() {
    use eo_agents::feed::{Ground, car_ground};
    let p = paths();
    let lift = city().meta.street_design.as_ref().and_then(|d| d.road_surface_lift).expect("meta.streetDesign.roadSurfaceLift");
    assert!(lift > 0.0);
    let grid = std::sync::Arc::new(eo_data::ElevationGrid::load(&p).unwrap());
    let ground = Ground::of_city(&p.city, None, grid.clone(), Some(lift), true);
    assert!(matches!(&ground, Ground::Ribbon { lift: l, .. } if *l == lift));
    // `--no-agent-ribbon`: the terrain, as before.
    let off = Ground::of_city(&p.city, None, grid.clone(), Some(lift), false);
    assert!(matches!(off, Ground::Elevation(_)));
    let spawn = eo_data::groundscale::plan(eo_data::city::spawn_surveyed());
    for (x, z) in [(spawn[0], spawn[1]), (spawn[0] + 140.0, spawn[1] - 260.0), (spawn[0] - 300.0, spawn[1] + 450.0)] {
        let t = grid.ground(x, z);
        assert_eq!((ground.road_y(x, z), ground.y(x, z)), (t + lift, t));
        assert_eq!((off.road_y(x, z), off.y(x, z)), (t, t));
        let (on_ribbon, _) = car_ground(&ground, None, 0, x, z, [0.0, 1.0], 1.4);
        let (on_terrain, _) = car_ground(&off, None, 0, x, z, [0.0, 1.0], 1.4);
        assert!((on_ribbon - on_terrain - lift).abs() < 1e-9, "{on_ribbon} against {on_terrain}");
    }
}

/// The shoreline through the engine's own loader and oracle, with this
/// process running Sydney: the probes of the builder's config (typed before
/// any ring was built) are land or water as the config records, and the
/// shore field bakes from Sydney's two files.
#[test]
fn the_shoreline_probes_hold_through_the_engines_loader_and_the_water_bakes() {
    let p = paths();
    let rings = eo_water::load_boundary(&p).unwrap();
    assert_eq!(rings.len(), 14);
    let oracle = eo_water::shoreline::Oracle::citywide(&rings).expect("land rings");
    let f = eo_data::Frame::city();
    let config: serde_json::Value = serde_json::from_slice(&std::fs::read(p.repo_root.join("scripts/world-data/cities/sydney.json")).unwrap()).unwrap();
    let probes = config["shorelineProbes"]["points"].as_array().unwrap();
    assert_eq!(probes.len(), 23);
    let (mut first, mut first_ok) = (0, 0);
    for q in probes {
        let name = q["name"].as_str().unwrap();
        let (lat, lon, want_land) = (q["lat"].as_f64().unwrap(), q["lon"].as_f64().unwrap(), q["land"].as_bool().unwrap());
        let (x, z) = ((lon - f.center_lon) * f.m_per_deg_lon, -(lat - f.center_lat) * f.m_per_deg_lat);
        let agrees = oracle.is_land(x, z) == want_land;
        if q.get("addedAfter").is_none() {
            first += 1;
            first_ok += agrees as usize;
        }
        assert_eq!(agrees, q.get("miss").is_none(), "{name} ({lat}, {lon}): the config says {}, the oracle {}", if want_land { "land" } else { "water" }, if oracle.is_land(x, z) { "land" } else { "water" });
    }
    assert_eq!((first, first_ok), (22, 21), "the probes typed before the build");
    // the elevation grid agrees with the rings at the probes: ground above
    // the sea on land, a bed below it on water. A probe within two cells of
    // the shore is left out: the sampler blends the cells either side of it.
    let grid = eo_data::ElevationGrid::load(&p).unwrap();
    let mut off_shore_line = 0;
    for q in probes {
        let (lat, lon) = (q["lat"].as_f64().unwrap(), q["lon"].as_f64().unwrap());
        let (x, z) = ((lon - f.center_lon) * f.m_per_deg_lon, -(lat - f.center_lat) * f.m_per_deg_lat);
        if oracle.edge_distance(x, z, 64.0) < 2.0 * grid.meta.cell_size {
            continue;
        }
        off_shore_line += 1;
        let y = grid.sample(x, z).unwrap();
        assert_eq!(y > eo_data::SEA_LEVEL_Y, oracle.is_land(x, z), "{}: grid y {y}", q["name"]);
    }
    assert!(off_shore_line >= 15, "only {off_shore_line} probes stand two cells or more from the shore");
    let beaches = eo_water::load_beaches(&p).expect("the lots and parks file");
    let w = eo_water::load(&p, None).expect("the shore field");
    assert!(!w.field_from_cache);
    eprintln!("sydney water: {} land rings, {} mapped beaches, shore field baked in {:.0} ms; {first_ok} of {first} probes typed before the build agree; the grid agrees at the {off_shore_line} that stand off the shore line", rings.len(), beaches.len(), w.ms);
    assert!(!eo_data::city::has(Pack::StraitWaters));
}

/// The binary on Sydney. An unknown mode switch stops it after the city is
/// resolved: the run names the city, its clock, its missing content, the
/// contract its streets come from and the blanket record, and reads nothing of San Francisco's.
#[test]
fn the_binary_starts_on_sydney() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_eo-app"))
        .args(["--bench", "--no-such-switch"])
        .env("EO_REPO_ROOT", root())
        .env("EO_CITY", ID)
        .env_remove("EO_GROUND_SCALE")
        .env_remove("EO_HEIGHT_SCALE")
        .output()
        .expect("run eo-app");
    let e = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success());
    assert!(e.contains("unknown argument --no-such-switch"), "{e}");
    assert!(e.contains("city: sydney (EO_CITY / --city): -33.866 N 151.2085 E, clock UTC+11"), "{e}");
    assert!(e.contains("has no content pack for:") && e.contains("StreetContract") && e.contains("Landmarks"), "{e}");
    assert!(e.contains("city: sydney draws its streets from its own contract public/data/sydney/sydney-street-city.json.gz (--no-streets turns them off)"), "{e}");
    assert!(!e.contains("has no drawn-street contract"), "{e}");
    assert!(e.contains("city: sydney reads the street standards of \"california\" under the 'jurisdiction table not yet authored' record of \"nsw\" (approved 2026-11-23;"), "{e}");
    assert!(!e.contains("public/data/sf"), "{e}");
}

/// The whole program on Sydney, offscreen: `--bench` on one short path at
/// the city's own spawn, without the optional external sets or a cache. It
/// loads the world, cooks the kit buildings, draws frames and exits 0, with
/// nothing of San Francisco's: once with `--no-streets` (no drawn street, as
/// before Sydney had a contract) and once as it starts (its streets drawn,
/// traffic only on the ways they draw). Needs a GPU, as the crate's other
/// bench tests do. It checks that the run finishes, not how the frames look
/// or what they cost.
#[test]
fn the_bench_reaches_its_frames_on_sydney() {
    for streets in [false, true] {
        let out_dir = std::env::temp_dir().join(format!("eo-sydney-city-bench-{}-{streets}", std::process::id()));
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_eo-app"))
            .args(["--bench", "--frames", "8", "--warmup", "2", "--segments", "street_walk", "--width", "640", "--height", "360", "--no-external", "--no-cache"])
            .args(if streets { &[][..] } else { &["--no-streets"][..] })
            .arg("--out")
            .arg(&out_dir)
            .env("EO_REPO_ROOT", root())
            .env("EO_CITY", ID)
            .env_remove("EO_GROUND_SCALE")
            .env_remove("EO_HEIGHT_SCALE")
            .output()
            .expect("run eo-app --bench");
        let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "eo-app --bench did not finish on sydney (streets {streets}):\n{text}");
        assert!(text.contains("ground plan x1 (surveyed"), "{text}");
        assert!(text.contains("city sydney has no named bench paths: running street_walk and elevated_sweep at its spawn"), "{text}");
        assert!(text.contains("farshore: no far terrain for city sydney"), "{text}");
        assert!(text.contains("first frame at") && text.contains("[street_walk] 8 frames after 2 warm-up"), "{text}");
        // the simulation says once that the unbuilt structure ways carry no traffic.
        assert_eq!(text.matches("sim: city sydney has no built structures: 370 bridge and tunnel ways carry no traffic").count(), 1, "{text}");
        assert_eq!(text.matches("has no built structures").count(), 1, "{text}");
        let objects = text.lines().find(|l| l.contains("street objects/frame")).unwrap_or_else(|| panic!("no street objects line:\n{text}"));
        if streets {
            // its streets are drawn, and the ways they do not draw carry no traffic (said once).
            assert!(!objects.contains("street objects/frame   median 0 "), "sydney's streets are drawn: {objects}");
            assert_eq!(text.matches("sim: city sydney draws ").count(), 1, "{text}");
            assert!(text.contains(" of its 5567 vehicle ways as streets: ") && text.contains(" undrawn ways carry no traffic"), "{text}");
        } else {
            assert!(text.contains("street objects/frame   median 0"), "no street is drawn:\n{text}");
            assert!(!text.contains("sim: city sydney draws "), "every way keeps its traffic without streets:\n{text}");
        }
        assert!(text.contains("models: 0 resident"), "no hand-built building:\n{text}");
        let cooked = text.lines().find(|l| l.contains("kit at the first path")).unwrap_or_else(|| panic!("no kit line:\n{text}"));
        assert!(!cooked.contains(" 0 cooked"), "sydney's buildings are kit buildings: {cooked}");
        assert!(!text.contains("public/data/sf") && !text.contains("sf-city"), "{text}");
        let _ = std::fs::remove_dir_all(&out_dir);
    }
}

/// The binary on Sydney with `args`: (exit code, stdout, stderr).
fn run_app(args: &[&str]) -> (Option<i32>, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_eo-app"))
        .args(args)
        .env("EO_REPO_ROOT", root())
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

/// The modes whose content is San Francisco's are refused by name on Sydney,
/// before a frame is drawn: a card set and the offline audio scenes say one
/// line and end with exit 0, writing nothing; the dive sites and the
/// furnished house stop with one line that names the city and the pack
/// (exit 1, never a panic). Needs no GPU.
#[test]
fn san_franciscos_card_sets_scenes_dives_and_house_are_refused_by_name() {
    let out_dir = std::env::temp_dir().join(format!("eo-sydney-city-gates-{}", std::process::id()));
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

/// `--segments` naming only San Francisco's paths on Sydney: an error that
/// names the city, the paths asked for and the paths it has (exit 1), where
/// the run used to index an empty list and panic; and `--structures
/// --tunnels`, which need a street world, are said once to be off. Needs a
/// GPU, as the crate's other bench tests do.
#[test]
fn another_citys_bench_paths_are_an_error_and_the_structures_are_said_to_be_off() {
    let out_dir = std::env::temp_dir().join(format!("eo-sydney-city-segments-{}", std::process::id()));
    let (code, o, e) = run_app(&["--bench", "--frames", "8", "--warmup", "2", "--segments", "city_overview,drive,golden_gate", "--structures", "--tunnels", "--width", "640", "--height", "360", "--no-external", "--no-cache", "--out", out_dir.to_str().unwrap()]);
    assert_eq!(code, Some(1), "{o}\n{e}");
    assert!(!e.contains("panicked"), "{e}");
    assert!(e.contains(&format!("Error: bench: city {ID} has no bench path named city_overview, drive, golden_gate (--segments); its paths are street_walk, route_walk, elevated_sweep")), "{e}");
    assert!(!e.contains("has no named bench paths"), "no path ran:\n{e}");
    assert_eq!(e.matches(&format!("city: {ID} has no street world: --structures and --tunnels are off")).count(), 1, "{e}");
    assert_eq!(files_under(&out_dir), Vec::<PathBuf>::new());
    let _ = std::fs::remove_dir_all(&out_dir);
}

/// Sydney's bench paths, from the binary: the two standard paths, the
/// paths found from its data under names of their own (the night walk, the
/// view over its extent, the walk along the shore nearest its spawn), then
/// the rain and fog variants; a run of the data-found paths draws its
/// frames, names the city first on its output and in its report, and its
/// budget line lists the city's own standard paths and none of San
/// Francisco's. Needs a GPU, as the crate's other bench tests do. It checks
/// that the paths exist and run, not what they cost or how they look.
#[test]
fn the_citys_own_bench_paths_run_and_the_report_names_the_city() {
    let out_dir = std::env::temp_dir().join(format!("eo-sydney-city-paths-{}", std::process::id()));
    let out = out_dir.to_str().unwrap();
    let (code, o, e) = run_app(&["--bench", "--frames", "8", "--warmup", "2", "--segments", "no_such_path", "--width", "640", "--height", "360", "--no-external", "--no-cache", "--out", out]);
    assert_eq!(code, Some(1), "{o}\n{e}");
    assert!(
        e.lines().any(|l| l == format!("Error: bench: city {ID} has no bench path named no_such_path (--segments); its paths are street_walk, route_walk, elevated_sweep, night_street_walk, night_route_walk, extent_overview, shore_walk, rain_street_walk, fog_elevated_sweep")),
        "{e}"
    );
    assert_eq!(files_under(&out_dir), Vec::<PathBuf>::new());

    let (code, o, e) = run_app(&["--bench", "--frames", "8", "--warmup", "2", "--segments", "night_street_walk,extent_overview,shore_walk", "--width", "640", "--height", "360", "--no-external", "--no-cache", "--out", out]);
    assert_eq!(code, Some(0), "{o}\n{e}");
    assert_eq!(o.lines().next(), Some(format!("city: {ID} (Sydney)").as_str()), "{o}");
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
