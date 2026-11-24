//! First boot of the eo-server binary on Sydney's tracked files and on the
//! generated fixture city (`eo_data::fixture`): the server form with bots
//! of its own city (admitted, snapshots arrive) and of another city
//! (refused, non-zero), and the `bench`, `bandwidth` and `predict` forms.
//! Each run must end with the exit code its form means on that city, never
//! with a panic, and say what the city leaves out once.
//!
//! Each city has a temporary root of its own that links the workspace's
//! folders and holds that city's data alone (as `tests/sydney_spawn.rs`),
//! so a run here cannot read a San Francisco file. The one San Francisco
//! process is the bot client the Sydney server refuses: it runs from the
//! repository itself.
//!
//! This checks that the forms start, run and end. It asserts no tick time
//! and no bandwidth. Everything binds 127.0.0.1.
//!
//!   cargo test --release -p eo-server --test city_boot -- --nocapture
#![cfg(unix)]

use eo_data::fixture;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const SYDNEY: &str = eo_data::city::SYDNEY;
const FIXTURE: &str = fixture::CITY_ID;
const SF: &str = eo_data::city::DEFAULT;

/// The real repository, from this crate's folder (never from the environment).
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-server is two levels down").to_path_buf()
}

fn link_root(root: &Path) {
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
}

/// The root a process of `city` runs in: Sydney's links
/// `public/data/sydney`, the fixture's is generated, and neither holds
/// `public/data/sf`; San Francisco's is the repository.
fn root_of(city: &str) -> PathBuf {
    static ROOTS: OnceLock<[PathBuf; 2]> = OnceLock::new();
    let roots = ROOTS.get_or_init(|| {
        let syd = std::env::temp_dir().join("eo-server-boot-sydney");
        link_root(&syd);
        std::os::unix::fs::symlink(workspace_root().join("public/data").join(SYDNEY), syd.join("public/data").join(SYDNEY)).unwrap();
        assert!(syd.join("public/data/sydney/sydney-city.json.gz").is_file(), "public/data/sydney is not built");
        let fx = std::env::temp_dir().join("eo-server-boot-fixture");
        link_root(&fx);
        // a server draws no road ribbon: the fixture is written without a street design.
        fixture::write(&fx, FIXTURE, None).expect("write the fixture city");
        for r in [&syd, &fx] {
            assert!(!r.join("public/data/sf").exists(), "a root must hold no San Francisco data");
        }
        [syd, fx]
    });
    match city {
        SYDNEY => roots[0].clone(),
        FIXTURE => roots[1].clone(),
        _ => workspace_root(),
    }
}

/// The binary on `city`, in that city's root.
fn server(city: &str, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_eo-server"));
    c.args(args).args(["--city", city]).env("EO_REPO_ROOT", root_of(city)).env_remove("EO_CITY").env_remove("EO_GROUND_SCALE").env_remove("EO_HEIGHT_SCALE");
    c
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// The line the simulation says once on a city whose bridge and tunnel ways nothing builds.
fn structures_line(city: &str) -> String {
    format!("sim: city {city} has no built structures: ")
}

/// A scratch folder for one run.
fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eo-server-boot-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Files under `dir`, at any depth, relative to it.
fn files_under(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.path().is_dir() { walk(&e.path(), out) } else { out.push(e.path()) }
        }
    }
    let mut all = vec![];
    walk(dir, &mut all);
    let mut out: Vec<String> = all.iter().map(|p| p.strip_prefix(dir).unwrap().to_string_lossy().into_owned()).collect();
    out.sort();
    out
}

/// A running server: its address and the file its log goes to.
struct Serving {
    child: Child,
    addr: String,
    log: PathBuf,
}

impl Serving {
    /// Start `eo-server --city <city>` on a free local port and wait for it to listen.
    fn start(city: &str, dir: &Path) -> Serving {
        Serving::start_with(city, dir, &[])
    }

    /// As `start`, with more switches on the server's line.
    fn start_with(city: &str, dir: &Path, more: &[&str]) -> Serving {
        // a port nobody holds now: taken from the system, then given back for the server to bind.
        let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let addr = format!("127.0.0.1:{port}");
        let log = dir.join("server.log");
        let file = std::fs::File::create(&log).unwrap();
        let child = server(city, &["--bind", &addr]).args(more).stdout(Stdio::from(file.try_clone().unwrap())).stderr(Stdio::from(file)).spawn().expect("start eo-server");
        let mut s = Serving { child, addr, log };
        let t0 = Instant::now();
        while !s.log_text().contains(&format!("eo-server: listening on {}", s.addr)) {
            if let Some(status) = s.child.try_wait().unwrap() {
                panic!("the server on {city} ended at start ({status}):\n{}", s.log_text());
            }
            assert!(t0.elapsed().as_secs_f64() < 60.0, "the server on {city} never listened:\n{}", s.log_text());
            std::thread::sleep(Duration::from_millis(20));
        }
        s
    }

    fn log_text(&self) -> String {
        text(&std::fs::read(&self.log).unwrap_or_default())
    }

    /// Bots of `city` against this server for a few seconds: the finished process.
    /// A bot process stops when its parent closes its input, so the input is
    /// held open until the process has ended by itself.
    fn bots(&self, city: &str) -> Output {
        self.bots_with(city, &[])
    }

    /// As `bots`, with more switches on the bots' line.
    fn bots_with(&self, city: &str, more: &[&str]) -> Output {
        let mut child = server(city, &["bots", "--connect", &self.addr, "--count", "4", "--threads", "1", "--seconds", "4"]).args(more).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("run eo-server bots");
        let held = child.stdin.take();
        let t0 = Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(t0.elapsed().as_secs_f64() < 120.0, "the bots of {city} never ended");
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(held);
        child.wait_with_output().unwrap()
    }

    /// Stop the server (it runs until stopped) and return its whole log.
    fn stop(mut self) -> String {
        assert!(self.child.try_wait().unwrap().is_none(), "the server ended by itself:\n{}", self.log_text());
        self.child.kill().unwrap();
        let _ = self.child.wait();
        self.log_text()
    }
}

/// The server form on each city: bots of the server's own city are all
/// admitted and receive snapshots; bots of another city are all refused,
/// say why once and exit non-zero; the server stays up through both, logs
/// the refusal once and says once that the unbuilt structure ways carry no
/// traffic.
#[test]
fn the_server_admits_its_own_citys_bots_and_refuses_another_citys() {
    for (city, other) in [(SYDNEY, SF), (FIXTURE, SYDNEY)] {
        let dir = scratch(&format!("serve-{city}"));
        let s = Serving::start(city, &dir);

        let own = s.bots(city);
        let (o, e) = (text(&own.stdout), text(&own.stderr));
        assert_eq!(own.status.code(), Some(0), "{city} bots on a {city} server:\n{o}\n{e}");
        assert!(!e.contains("panicked") && !e.contains("refused"), "{e}");
        let line: serde_json::Value = serde_json::from_str(o.lines().last().unwrap_or_default()).unwrap_or_else(|x| panic!("the bots' JSON line ({x}):\n{o}\n{e}"));
        assert_eq!((line["admitted"].as_u64(), line["refused"].as_u64()), (Some(4), Some(0)), "{o}");
        // four seconds at the server's snapshot rate: far more than one each.
        assert!(line["snapshots"].as_u64().is_some_and(|n| n > 40), "too few snapshots arrived on {city}: {o}");

        let wrong = s.bots(other);
        let (o, e) = (text(&wrong.stdout), text(&wrong.stderr));
        assert!(matches!(wrong.status.code(), Some(c) if c != 0), "{other} bots on a {city} server must end non-zero ({:?}):\n{o}\n{e}", wrong.status.code());
        assert!(!e.contains("panicked"), "{e}");
        let reason = format!("bots: the server at {} refused a bot: its world is city \"{city}\", this client's city \"{other}\" (start both with the same --city)", s.addr);
        assert_eq!(e.matches(&reason).count(), 1, "{e}");
        assert_eq!(e.lines().filter(|l| l.starts_with("Error: ")).collect::<Vec<_>>(), [format!("Error: no bot was admitted by the server at {}: 4 of 4 refused", s.addr)], "{e}");
        let line: serde_json::Value = serde_json::from_str(o.lines().last().unwrap_or_default()).unwrap_or_else(|x| panic!("the bots' JSON line ({x}):\n{o}\n{e}"));
        assert_eq!((line["admitted"].as_u64(), line["refused"].as_u64(), line["snapshots"].as_u64()), (Some(0), Some(4), Some(0)), "{o}");

        let log = s.stop();
        assert!(!log.contains("panicked"), "{log}");
        assert_eq!(log.matches(&format!("eo-server: city {city} (EO_CITY / --city)")).count(), 1, "{log}");
        assert_eq!(log.matches(&structures_line(city)).count(), 1, "{log}");
        assert_eq!(log.matches(&format!("eo-server: refused a client of city \"{other}\"")).count(), 1, "the refusal is logged once:\n{log}");
        assert!(!log.contains("public/data/sf"), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The grade-separated roads asked for on a city without drawn streets: the
/// server and the bots each say once that they are off, and bots started
/// with the server's own switches are all admitted (they used to claim
/// structures the server's world has not, and were refused). Bots without
/// the switches are admitted by the same server too.
#[test]
fn a_server_and_bots_with_structures_asked_agree_on_none() {
    const ASKED: &[&str] = &["--structures", "--tunnels"];
    for city in [SYDNEY, FIXTURE] {
        let off = format!("city: {city} has no street world: --structures and --tunnels are off");
        let dir = scratch(&format!("structures-{city}"));
        let s = Serving::start_with(city, &dir, ASKED);
        for (more, lines) in [(ASKED, 1), (&[][..], 0)] {
            let out = s.bots_with(city, more);
            let (o, e) = (text(&out.stdout), text(&out.stderr));
            assert_eq!(out.status.code(), Some(0), "{city} bots {more:?} on a {city} server {ASKED:?}:\n{o}\n{e}");
            assert!(!e.contains("panicked") && !e.contains("refused"), "{e}");
            assert_eq!(e.matches(&off).count(), lines, "{e}");
            let line: serde_json::Value = serde_json::from_str(o.lines().last().unwrap_or_default()).unwrap_or_else(|x| panic!("the bots' JSON line ({x}):\n{o}\n{e}"));
            assert_eq!((line["admitted"].as_u64(), line["refused"].as_u64()), (Some(4), Some(0)), "{o}");
            assert!(line["snapshots"].as_u64().is_some_and(|n| n > 40), "too few snapshots arrived on {city}: {o}");
        }
        let log = s.stop();
        assert!(!log.contains("panicked") && !log.contains("refused"), "{log}");
        assert_eq!(log.matches(&off).count(), 1, "{log}");
        assert_eq!(log.matches(&structures_line(city)).count(), 1, "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// One measuring form on `city`: (exit code, stdout, stderr, files written).
fn measure(city: &str, form: &str, args: &[&str]) -> (Option<i32>, String, String, Vec<String>) {
    let dir = scratch(&format!("{form}-{city}"));
    let out = server(city, &[form]).args(args).arg("--out").arg(&dir).output().unwrap_or_else(|e| panic!("run eo-server {form}: {e}"));
    let files = files_under(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    let (o, e) = (text(&out.stdout), text(&out.stderr));
    assert!(!o.contains("panicked") && !e.contains("panicked"), "eo-server {form} on {city} panicked:\n{o}\n{e}");
    assert!(!e.contains("public/data/sf"), "eo-server {form} on {city}:\n{e}");
    // the server's own process says it once (its bots are processes of their own, with no simulation).
    assert_eq!(e.matches(&structures_line(city)).count(), 1, "eo-server {form} on {city}:\n{e}");
    (out.status.code(), o, e, files)
}

/// `eo-server bench`, short: the server with 1 and then 4 of its own bots,
/// its report written. No tick time is asserted.
#[test]
fn the_server_bench_runs_and_writes_its_report() {
    for city in [SYDNEY, FIXTURE] {
        let (code, o, e, files) = measure(city, "bench", &["--bots", "1,4", "--seconds", "2", "--warmup", "2"]);
        assert_eq!(code, Some(0), "{city}:\n{o}\n{e}");
        assert_eq!(files, ["net-server-bench.json"], "{city}");
        assert!(!e.contains("refused"), "{city}: the bench's own bots are its city's:\n{e}");
    }
}

/// `eo-server bandwidth`, short: the two bot crowds, its report written.
/// No bandwidth is asserted.
#[test]
fn the_bandwidth_form_runs_and_writes_its_report() {
    for city in [SYDNEY, FIXTURE] {
        let (code, o, e, files) = measure(city, "bandwidth", &["--seconds", "2"]);
        assert_eq!(code, Some(0), "{city}:\n{o}\n{e}");
        assert_eq!(files, ["net-bandwidth.json"], "{city}");
        assert!(!e.contains("refused"), "{city}:\n{e}");
    }
}

/// `eo-server predict`: the scripted client walks and drives the city's
/// walk route. Sydney's streets carry one and the report is written. The
/// fixture's few blocks carry none: one error names the city, before a
/// server is started, where the run used to panic.
#[test]
fn the_predict_form_runs_or_says_the_city_has_no_route() {
    let (code, o, e, files) = measure(SYDNEY, "predict", &["--seconds", "4"]);
    assert_eq!(code, Some(0), "{o}\n{e}");
    assert_eq!(files, ["net-predict.json"]);

    let (code, o, e, files) = measure(FIXTURE, "predict", &["--seconds", "4"]);
    assert_eq!(code, Some(1), "{o}\n{e}");
    assert_eq!(e.lines().filter(|l| l.starts_with("Error: ")).collect::<Vec<_>>(), ["Error: city fixture has no walk route: no named street of its data chains to 2000 m through 21 intersections, and this run walks and drives one"], "{e}");
    assert_eq!(files, Vec::<String>::new());
}
