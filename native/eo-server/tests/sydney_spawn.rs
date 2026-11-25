//! The server with this process running Sydney: a city without a named
//! spawn finds its own on its roads when the world is loaded, so the
//! server's default spawn must be read after the load, not when its
//! configuration is made. A client that gives no spawn hint lands on that
//! street, not at the map origin; a client of another city is refused and
//! told the server's own; bots of the server's own city are admitted.
//!
//! Its own test binary because the city is one per process: the first use
//! points `EO_REPO_ROOT` and `EO_CITY` at a temporary root that links
//! `public/data/sydney` and holds no `public/data/sf` (as eo-app's
//! `tests/sydney_city.rs`).
//!
//!   cargo test --release -p eo-server --test sydney_spawn -- --nocapture
#![cfg(unix)]

use eo_net::client::{ClientConfig, Event, NetClient, Phase};
use eo_net::game::GameWorld;
use eo_net::proto::{self, DenyReason};
use eo_net::wire::read_player_state;
use eo_server::bots::{BotConfig, BotRun, RoadGraph, Spawn, bot_roads};
use eo_server::predict::{Ctl, spawn_server};
use eo_server::{ServerConfig, city_spawn};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const ID: &str = eo_data::city::SYDNEY;

/// The real repository, from this crate's folder (never from the environment).
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-server is two levels down").to_path_buf()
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

struct Loaded {
    /// The default configuration and the city's spawn as they read BEFORE the world was loaded.
    before: (Option<[f64; 3]>, [f64; 3]),
    game: Arc<GameWorld>,
    source: Arc<eo_sim::native::NativeSource>,
}

/// The process pointed at Sydney, then the world, loaded once.
fn loaded() -> &'static Loaded {
    static W: OnceLock<Loaded> = OnceLock::new();
    W.get_or_init(|| {
        let root = std::env::temp_dir().join("eo-server-sydney-spawn");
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
        assert_eq!(eo_data::city::check_at_start().unwrap().as_str(), ID);
        // as eo-server's entry points: the configuration first, then the world.
        let cfg = ServerConfig::default();
        let before = (cfg.default_spawn, city_spawn());
        let (game, source) = eo_server::load_with(cfg.streets, cfg.structures).expect("sydney loads for a server");
        Loaded { before, game, source }
    })
}

/// A server's simulation source on Sydney leaves out the bridge and tunnel
/// ways nobody draws or builds, as a client's own simulation does
/// (`NativeSource::without_unbuilt_structures`), and, with its streets drawn
/// (the default), the vehicle ways Sydney's contract does not draw
/// (`NativeSource::without_undrawn_ways_of`): the same count on both sides,
/// so a server never sends a car on a road its clients cannot see.
#[test]
fn the_servers_source_leaves_out_sydneys_unbuilt_structure_ways() {
    let w = loaded();
    let paths = eo_data::DataPaths::discover().unwrap();
    let extract = eo_data::sim_source::SimSource::load(&paths).unwrap();
    let vehicle = |r: &&eo_data::sim_source::SimRoad| eo_data::standards::is_vehicle_way(&r.highway) && r.points.len() >= 2;
    let all = extract.roads.iter().filter(vehicle).count();
    let structures = extract.roads.iter().filter(vehicle).filter(|r| r.bridge || r.tunnel).count();
    assert_eq!((all, structures), (5_937, 370));
    // without streets (`--no-streets`) every at-grade vehicle way keeps its traffic.
    let (plain, plain_source) = eo_server::load_with(false, None).expect("sydney loads for a server without streets");
    assert!(!plain.streets);
    assert_eq!(plain_source.road_count(), all - structures);
    // with its streets drawn, a server's default, only the ways the contract draws do.
    let drawn = eo_data::street_contract::drawn_way_ids(&paths).unwrap().expect("Sydney's contract is a file of its own");
    let drawn_records = extract.roads.iter().filter(vehicle).filter(|r| drawn.contains(r.way_id())).count();
    assert!(w.game.streets && drawn_records < all - structures);
    assert_eq!(w.source.road_count(), drawn_records);
    // a client's own source, loaded the same way, agrees.
    let mut client = eo_sim::native::load(&paths).unwrap();
    assert_eq!(client.without_unbuilt_structures(&paths.city), Some(structures));
    assert_eq!(client.without_undrawn_ways_of(&paths, true).unwrap(), Some(all - structures - drawn_records));
    assert_eq!(client.road_count(), w.source.road_count());
    let tiles = eo_sim::native::tiles_around(0.0, 0.0, 900.0);
    let keys = |s: &eo_sim::native::NativeSource| s.build(&tiles).lanes.into_iter().map(|l| l.key).collect::<Vec<_>>();
    assert_eq!(keys(&client), keys(&w.source));
}

struct Harness {
    ctl: Arc<Mutex<Ctl>>,
    th: Option<std::thread::JoinHandle<()>>,
    addr: std::net::SocketAddr,
}

impl Harness {
    fn start() -> Self {
        let w = loaded();
        let ctl = Arc::new(Mutex::new(Ctl::default()));
        let th = spawn_server(ServerConfig { bind: "127.0.0.1:0".into(), player_threads: 2, sim_threads: 2, ..Default::default() }, w.game.clone(), w.source.clone(), ctl.clone());
        let addr = loop {
            if let Some(a) = ctl.lock().unwrap().addr {
                break a;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        Self { ctl, th: Some(th), addr }
    }
    fn stop(mut self) {
        self.ctl.lock().unwrap().stop = true;
        self.th.take().unwrap().join().unwrap();
    }
}

#[test]
fn the_default_spawn_is_the_street_found_at_load_not_the_map_origin() {
    let w = loaded();
    // made before the load, the configuration holds no point of its own, and the
    // city's spawn then still read as the map origin: the value a server must not keep.
    assert_eq!(w.before, (None, [0.0, 0.0, 0.0]));
    // after the load it is the spawn the loader installed: on a vehicle way at grade.
    let installed = eo_data::city::spawn_surveyed();
    assert_eq!(Some(installed), eo_data::spawn_at_grade(&w.game.city.roads, 1.0));
    assert_eq!([(installed[0] * 10.0).round() / 10.0, (installed[1] * 10.0).round() / 10.0], [15.0, -2.9]);
    assert_eq!(eo_data::groundscale::scale(), 1.0);
    assert_eq!(city_spawn(), [installed[0], installed[1], 0.0]);
    assert_eq!(ServerConfig::default().default_spawn, None, "read at the join, never frozen at the origin");

    // a client that names no spawn is put there.
    let h = Harness::start();
    let mut c = ClientConfig::new(h.addr, "dev:nohint");
    assert_eq!(c.city, ID);
    assert!(c.spawn.is_none());
    c.timeout_s = 2.0;
    let net = NetClient::connect(c).unwrap();
    let t0 = Instant::now();
    let at = loop {
        assert!(t0.elapsed().as_secs_f64() < 60.0, "the client did not join: {:?}", net.status().phase);
        if let Some(a) = net.take_events().into_iter().find_map(|e| if let Event::Accepted(a) = e { Some(a) } else { None }) {
            break read_player_state(&a.state).unwrap().character.position;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let off = (at[0] - installed[0]).hypot(at[2] - installed[1]);
    assert!(off < 1.0, "a client without a hint stands at {at:?}, {off:.1} m from the city's spawn {installed:?}");
    assert!(at[0].hypot(at[2]) > 5.0, "at the map origin: {at:?}");
    eprintln!("sydney server: default spawn {installed:?}, a hint-less client stands at {at:?}");
    drop(net);
    h.stop();
}

#[test]
fn a_san_francisco_client_is_refused_and_sydneys_own_bots_are_admitted() {
    let w = loaded();
    let h = Harness::start();
    assert_eq!(proto::city_code(), ID);
    // the real client, claiming San Francisco: denied, for the city.
    let mut c = ClientConfig::new(h.addr, "dev:sf");
    c.city = eo_data::city::DEFAULT.into();
    let net = NetClient::connect(c).unwrap();
    let t0 = Instant::now();
    while net.status().phase != Phase::Denied(DenyReason::City as u8) {
        assert!(t0.elapsed().as_secs_f64() < 10.0, "the client was not refused: {:?}", net.status().phase);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(t0.elapsed().as_secs_f64() < 5.0, "the refusal is the answer to the first request, not a timeout");
    drop(net);

    // bots of this process's city: every one admitted, none refused, snapshots arrive.
    let graph = Arc::new(RoadGraph::new(bot_roads(&w.game.city)));
    let run = BotRun::start(BotConfig { server: h.addr, count: 4, threads: 1, spawn: Spawn::Spread, drive_share: 0.5, drive_mps: 9.0, seed: 3, conditions: eo_net::link::Conditions::NONE, send_hz: 30.0, structures: None, visits: vec![] }, graph).unwrap();
    let t0 = Instant::now();
    loop {
        let st = run.stats.lock().unwrap().clone();
        if st.admitted == 4 && st.snapshots > 40 {
            break;
        }
        assert!(t0.elapsed().as_secs_f64() < 60.0, "bots: {} admitted, {} snapshots", st.admitted, st.snapshots);
        std::thread::sleep(Duration::from_millis(20));
    }
    let st = run.stop();
    assert_eq!((st.admitted, st.refused, st.refusal), (4, 0, None));
    h.stop();
}
