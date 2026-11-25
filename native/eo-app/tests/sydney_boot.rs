//! First boot: every mode of the eo-app binary that ends by itself, started
//! on Sydney's tracked files and on the generated fixture city
//! (`eo_data::fixture`), one test per mode. Each run must end with the exit
//! code that mode means on a city without content packs, never with a
//! panic; say each thing it leaves out once, not per frame or per path;
//! and write no file under a San Francisco place name.
//!
//! Each city has a temporary root of its own that links the workspace's
//! folders and holds that city's data alone, so no run here can read a San
//! Francisco file (as `tests/sydney_city.rs` and `tests/fixture_city.rs`).
//! The runs take the city from `--city`, with `--no-external --no-cache`:
//! nothing is read from or written to `native/cache` or `external/`.
//!
//! The modes that draw need a GPU, as the crate's other bench tests do. The
//! windows (`eo-app` alone, `--play`, `--ui`, `--connect` without a bench
//! switch) have no frame limit and no scripted exit, so no test runs them.
//! This checks that the modes start, run and end. It makes no claim about
//! how a frame looks or what it costs.
//!
//!   cargo test --release -p eo-app --test sydney_boot -- --nocapture
#![cfg(unix)]

use eo_data::fixture;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const SYDNEY: &str = eo_data::city::SYDNEY;
const FIXTURE: &str = fixture::CITY_ID;

/// The real repository, from this crate's folder (never from the environment).
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-app is two levels down").to_path_buf()
}

/// A root for one city: the workspace's own folders (not the cache, the
/// build or the bench output), `scripts/`, `public/assets` and `external/`
/// linked from the repository; `public/data` is left to the caller.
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

/// The two roots, written once: Sydney's links `public/data/sydney`, the
/// fixture's is generated. Neither holds `public/data/sf`.
fn root_of(city: &str) -> &'static PathBuf {
    static ROOTS: OnceLock<[PathBuf; 2]> = OnceLock::new();
    let roots = ROOTS.get_or_init(|| {
        let syd = std::env::temp_dir().join("eo-boot-sydney");
        link_root(&syd);
        std::os::unix::fs::symlink(workspace_root().join("public/data").join(SYDNEY), syd.join("public/data").join(SYDNEY)).unwrap();
        assert!(syd.join("public/data/sydney/sydney-city.json.gz").is_file(), "public/data/sydney is not built");
        let fx = std::env::temp_dir().join("eo-boot-fixture");
        link_root(&fx);
        // the extract's one street value, the lift of the plain road ribbons, is the exporter's own (eo-street's options).
        let road_lift = eo_street::StreetOptions::load().expect("street options").road_lift;
        fixture::write(&fx, FIXTURE, Some(road_lift)).expect("write the fixture city");
        for r in [&syd, &fx] {
            assert!(!r.join("public/data/sf").exists(), "a root must hold no San Francisco data");
        }
        [syd, fx]
    });
    if city == SYDNEY { &roots[0] } else { &roots[1] }
}

/// The lines a run prints for what the city leaves out. Each is printed at
/// most once by any run; a mode lists the ones it must print (exactly once).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Said {
    /// At start, every mode: the packs the city lacks.
    Packs,
    /// At start, every mode: where the city's streets come from (Sydney: its
    /// own contract file), or that it has no drawn-street contract and its
    /// streets are off (the fixture).
    Streets,
    /// At start, every mode: where the street standards are read from.
    Standards,
    /// With the world: no far terrain.
    FarShore,
    /// With the world: no beach gave a foreshore slope.
    Beaches,
    /// With the world: no ground-green table or ground cover.
    GroundCover,
    /// With the simulation: the unbuilt bridge and tunnel ways carry no traffic.
    Structures,
    /// The bench: the named paths are skipped, the city's own run.
    BenchPaths,
}

const START: &[Said] = &[Said::Packs, Said::Streets, Said::Standards];
const WORLD: &[Said] = &[Said::Packs, Said::Streets, Said::Standards, Said::FarShore, Said::Beaches, Said::GroundCover];
const WORLD_AND_SIM: &[Said] = &[Said::Packs, Said::Streets, Said::Standards, Said::FarShore, Said::Beaches, Said::GroundCover, Said::Structures];
const ALL_SAID: &[Said] = &[Said::Packs, Said::Streets, Said::Standards, Said::FarShore, Said::Beaches, Said::GroundCover, Said::Structures, Said::BenchPaths];

impl Said {
    /// The start of the line, as `city` prints it.
    fn line(self, city: &str) -> String {
        let sydney = city == SYDNEY;
        match self {
            Said::Packs => format!("city: {city} has no content pack for: "),
            // Sydney's streets come from the contract file of its own folder; the fixture has none.
            Said::Streets if sydney => "city: sydney draws its streets from its own contract public/data/sydney/sydney-street-city.json.gz (--no-streets turns them off)".into(),
            Said::Streets => format!("city: {city} has no drawn-street contract: streets are off, as with --no-streets"),
            Said::Standards if sydney => "city: sydney reads the street standards of \"california\" under the 'jurisdiction table not yet authored' record of \"nsw\"".into(),
            Said::Standards => format!("city: {city} is the generated test fixture and names no street-standards jurisdiction"),
            Said::FarShore => format!("farshore: no far terrain for city {city}"),
            // Sydney has parks and no mapped beach; the fixture has no lots-and-parks file at all.
            Said::Beaches if sydney => "water: no mapped beach gave a foreshore slope; the default foreshore stands".into(),
            Said::Beaches => "water: no beach slopes (reading ".into(),
            Said::GroundCover if sydney => "ground2: no ground-green table for this city".into(),
            Said::GroundCover => "warning: landmarks2 ground cover not loaded".into(),
            Said::Structures => format!("sim: city {city} has no built structures: "),
            Said::BenchPaths => format!("bench: city {city} has no named bench paths: running street_walk and elevated_sweep at its spawn"),
        }
    }
}

struct Run {
    city: &'static str,
    code: Option<i32>,
    stdout: String,
    stderr: String,
    out_dir: PathBuf,
}

/// Start the binary on `city` in its own root, writing under a new folder.
fn boot(city: &'static str, mode: &str, args: &[&str]) -> Run {
    let out_dir = std::env::temp_dir().join(format!("eo-boot-{city}-{mode}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_eo-app"))
        .args(["--city", city])
        .args(args)
        .arg("--out")
        .arg(&out_dir)
        .env("EO_REPO_ROOT", root_of(city))
        .env_remove("EO_CITY")
        .env_remove("EO_GROUND_SCALE")
        .env_remove("EO_HEIGHT_SCALE")
        .env_remove("EO_ROOF_COLOURS")
        .env_remove("EO_CAPTURE_POSES")
        .output()
        .expect("run eo-app");
    Run { city, code: out.status.code(), stdout: String::from_utf8_lossy(&out.stdout).into_owned(), stderr: String::from_utf8_lossy(&out.stderr).into_owned(), out_dir }
}

/// Files under `dir`, at any depth (none when it was never made).
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().is_dir() { out.extend(files_under(&e.path())) } else { out.push(e.path()) }
    }
    out.sort();
    out
}

/// Place names of San Francisco's bench paths, card sets, shots and dive
/// sites. No file a run on another city writes carries one as a word of its
/// name. (A word both cities use, as "market" or "bay", is not listed.)
const SF_WORDS: &[&str] = &["sf", "francisco", "golden", "gate", "presidio", "embarcadero", "ferry", "folsom", "castro", "lombard", "beaver", "baker", "alcatraz", "coit", "sutro", "transamerica", "salesforce", "blackpoint", "soma", "tenderloin", "chinatown"];

impl Run {
    fn text(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }

    /// What every run must hold: the exit code the mode means, no panic,
    /// each line of `said` once and no other such line twice, nothing read
    /// from San Francisco's folder, no San Francisco word in a file name.
    /// Returns the files written, relative to the output folder.
    fn check(&self, mode: &str, code: i32, said: &[Said]) -> Vec<String> {
        let (city, text) = (self.city, self.text());
        assert_eq!(self.code, Some(code), "{mode} on {city}:\n{text}");
        assert!(!text.contains("panicked"), "{mode} on {city} panicked:\n{text}");
        for s in ALL_SAID {
            let (line, n) = (s.line(city), self.stderr.lines().filter(|l| l.starts_with(&s.line(city))).count());
            if said.contains(s) {
                assert_eq!(n, 1, "{mode} on {city} says \"{line}\" {n} times, not once:\n{}", self.stderr);
            } else {
                assert!(n <= 1, "{mode} on {city} says \"{line}\" {n} times:\n{}", self.stderr);
            }
        }
        // and no line about the city at all is printed twice.
        let about: Vec<&str> = self.stderr.lines().filter(|l| l.contains(&format!("city {city}")) || l.starts_with(&format!("city: {city}"))).collect();
        for l in &about {
            assert_eq!(about.iter().filter(|m| m == &l).count(), 1, "{mode} on {city} repeats a line:\n{l}");
        }
        assert!(!text.contains("public/data/sf") && !text.contains("sf-city"), "{mode} on {city} names a San Francisco file:\n{text}");
        let files: Vec<String> = files_under(&self.out_dir).iter().map(|p| p.strip_prefix(&self.out_dir).unwrap().to_string_lossy().into_owned()).collect();
        for f in &files {
            let lower = f.to_lowercase();
            let hit: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| SF_WORDS.contains(w)).collect();
            assert!(hit.is_empty(), "{mode} on {city} wrote {f}, named for San Francisco ({hit:?})");
        }
        files
    }

    /// The one `Error: ` line of a refused run.
    fn error(&self) -> &str {
        let e: Vec<&str> = self.stderr.lines().filter(|l| l.starts_with("Error: ")).collect();
        assert_eq!(e.len(), 1, "one error line:\n{}", self.stderr);
        e[0]
    }

    fn done(self) {
        let _ = std::fs::remove_dir_all(&self.out_dir);
    }
}

/// The switches every drawing run here takes: small frames, no optional
/// external set, no cache.
const SMALL: &[&str] = &["--width", "640", "--height", "360", "--no-external", "--no-cache"];

fn with<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<&'a str> {
    a.iter().chain(b).copied().collect()
}

/// The bench paths of a city without named places, in the order they run:
/// the two standard paths, the paths found from its data and the rain and
/// fog variants; and, where it has a tracked walk route (Sydney:
/// `native/shots/sydney-walk.json`; the fixture has none), the walk along
/// it right after `street_walk` and the same at night right after
/// `night_street_walk`.
fn paths_of(city: &str) -> Vec<&'static str> {
    if city == SYDNEY {
        vec!["street_walk", "route_walk", "elevated_sweep", "night_street_walk", "night_route_walk", "extent_overview", "shore_walk", "rain_street_walk", "fog_elevated_sweep"]
    } else {
        vec!["street_walk", "elevated_sweep", "night_street_walk", "extent_overview", "shore_walk", "rain_street_walk", "fog_elevated_sweep"]
    }
}

/// `--bench`, short, with no budget switch: every path the city has runs
/// its frames and the report names the city and those paths. It asserts no
/// frame time.
#[test]
fn the_bench_runs_every_path_the_city_has() {
    for city in [SYDNEY, FIXTURE] {
        let r = boot(city, "bench", &with(&["--bench", "--frames", "8", "--warmup", "2"], SMALL));
        let mut said = WORLD_AND_SIM.to_vec();
        said.push(Said::BenchPaths);
        let files = r.check("--bench", 0, &said);
        let paths = paths_of(city);
        for p in &paths {
            assert!(r.stdout.contains(&format!("[{p}] 8 frames after 2 warm-up")), "{city}: {p} did not run:\n{}", r.text());
        }
        assert_eq!(files.len(), 1, "{city}: {files:?}");
        let report: serde_json::Value = serde_json::from_slice(&std::fs::read(r.out_dir.join(&files[0])).unwrap()).unwrap();
        assert_eq!(report["city"], city);
        let ran: Vec<&str> = report["segments"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
        assert_eq!(ran, paths, "{city}");
        r.done();
    }
}

/// `--segments` with a name only San Francisco has: one error naming the
/// city and its own paths, exit 1, no report.
#[test]
fn a_san_francisco_bench_path_is_a_clean_error() {
    for city in [SYDNEY, FIXTURE] {
        let r = boot(city, "segments", &with(&["--bench", "--frames", "8", "--warmup", "2", "--segments", "golden_gate"], SMALL));
        let files = r.check("--bench --segments golden_gate", 1, WORLD);
        assert_eq!(r.error(), format!("Error: bench: city {city} has no bench path named golden_gate (--segments); its paths are {}", paths_of(city).join(", ")));
        assert!(!r.stderr.contains(&Said::BenchPaths.line(city)), "no path ran:\n{}", r.stderr);
        assert_eq!(files, Vec::<String>::new());
        r.done();
    }
}

/// `--bench --play --no-render`: the scripted walk and drive. Sydney's
/// streets carry the route and the run writes `play.json`. The fixture's
/// few blocks carry no route of the length the run needs: one error says
/// so and names the city, where the run used to panic. Needs no GPU.
#[test]
fn the_play_bench_walks_and_drives_or_says_the_city_has_no_route() {
    let r = boot(SYDNEY, "play", &["--bench", "--play", "--no-render", "--frames", "300"]);
    let files = r.check("--bench --play --no-render", 0, WORLD);
    assert_eq!(files, ["play.json"]);
    assert!(r.stdout.contains("[walk_player] 300 frames") && r.stdout.contains("[drive_player] 300 frames"), "{}", r.text());
    // the walk is Sydney's tracked route, and the report says what was under the feet by kind of surface;
    // the drive is the route found from the data and carries no such key.
    let play: serde_json::Value = serde_json::from_slice(&std::fs::read(r.out_dir.join("play.json")).unwrap()).unwrap();
    let (walk, drive) = (&play["segments"][0], &play["segments"][1]);
    assert_eq!((walk["name"].as_str(), drive["name"].as_str()), (Some("walk_player"), Some("drive_player")));
    assert_eq!(walk["route"]["name"], "george-street-martin-place-to-circular-quay", "{walk}");
    assert_eq!(walk["route"]["file"], "shots/sydney-walk.json");
    assert_eq!(walk["route"]["street_world"], true);
    let kinds = walk["route"]["surface_kinds_frames"].as_object().expect("the kinds of surface");
    assert_eq!(kinds.values().map(|v| v.as_u64().unwrap()).sum::<u64>(), 300, "every frame has a kind: {kinds:?}");
    for kind in ["footway", "verge", "pedestrian_street_surface", "vehicle_carriageway_in_crossing", "vehicle_carriageway_outside_crossing", "drawn_surface_not_stood_on", "terrain"] {
        assert!(kinds.contains_key(kind), "{kind}: {kinds:?}");
    }
    // the first 300 frames are on the drawn stretch south of Martin Place: most stand on its footway.
    assert!(kinds["footway"].as_u64().unwrap() > 150, "{kinds:?}");
    assert!(walk["route"]["worst_height_step_m"].is_number() && walk["route"]["held_and_carried"].is_array() && !walk["route"]["undrawn_legs"].as_array().unwrap().is_empty(), "{walk}");
    assert_eq!(walk["frames_feet_under_ground"], 0);
    assert!(drive.get("route").is_none(), "{drive}");
    r.done();

    let r = boot(FIXTURE, "play", &["--bench", "--play", "--no-render", "--frames", "300"]);
    let files = r.check("--bench --play --no-render", 1, WORLD);
    assert_eq!(r.error(), "Error: play bench: city fixture has no walk route: no named street of its data chains to 2000 m through 21 intersections, and this run walks and drives one");
    assert_eq!(files, Vec::<String>::new());
    r.done();
}

/// `--capture-ui all` and `--ui-bench`: the seven screens are written under
/// names of their own, and the interface bench runs its paths, over the
/// road nearest the city's own spawn.
#[test]
fn the_interface_captures_and_its_bench_run() {
    for city in [SYDNEY, FIXTURE] {
        let r = boot(city, "capture-ui", &["--capture-ui", "all", "--no-external", "--no-cache"]);
        let files = r.check("--capture-ui all", 0, WORLD);
        let want: Vec<String> = ["hud-drive", "hud", "loading", "map", "pause", "settings", "title"].iter().map(|s| format!("capture-ui-{s}.png")).collect();
        assert_eq!(files, want, "{city}");
        r.done();

        let r = boot(city, "ui-bench", &["--ui-bench", "--frames", "30", "--no-external", "--no-cache"]);
        let files = r.check("--ui-bench", 0, WORLD);
        assert!(r.stdout.contains("[ui hud_street_walk]"), "{city}:\n{}", r.text());
        assert_eq!(files.len(), 1, "{city}: {files:?}");
        assert!(files[0].starts_with("bench-ui-") && files[0].ends_with(".json"), "{city}: {files:?}");
        r.done();
    }
}

/// `--shots`: Sydney's tracked list (`native/shots/sydney.json`) gives a
/// picture and a manifest for each of its twenty poses, each manifest
/// naming the city's own projection; the fixture takes a list of two poses
/// over its centre, written here.
#[test]
fn the_shot_lists_render_and_their_manifests_name_the_city() {
    let fixture_list = std::env::temp_dir().join(format!("eo-boot-fixture-shots-{}.json", std::process::id()));
    let (lat, lon) = fixture::CENTRE;
    let pose = |name: &str, alt: f64, range: f64, tilt: f64| serde_json::json!({ "name": name, "geo": { "lat": lat, "lon": lon, "alt": alt, "range": range, "heading": 45.0, "tilt": tilt, "fov": 50.0 } });
    std::fs::write(&fixture_list, serde_json::json!([pose("01-above", 0.0, 600.0, 0.0), pose("02-along", 20.0, 80.0, 80.0)]).to_string()).unwrap();
    let sydney_list = workspace_root().join("native/shots/sydney.json");
    for (city, list, shots) in [(SYDNEY, &sydney_list, 20), (FIXTURE, &fixture_list, 2)] {
        let r = boot(city, "shots", &with(&["--shots", list.to_str().unwrap()], SMALL));
        let files = r.check("--shots", 0, WORLD_AND_SIM);
        let (png, json): (Vec<&String>, Vec<&String>) = files.iter().partition(|f| f.ends_with(".png"));
        assert_eq!((png.len(), json.len()), (shots, shots), "{city}: {files:?}");
        for j in json {
            let m: serde_json::Value = serde_json::from_slice(&std::fs::read(r.out_dir.join(j)).unwrap()).unwrap();
            assert!(m["geo"]["frame"]["projection"].as_str().is_some_and(|p| p.starts_with(&format!("{city}-city.json meta: "))), "{j}: {}", m["geo"]["frame"]["projection"]);
        }
        r.done();
    }
    let _ = std::fs::remove_file(&fixture_list);
}

/// The card sets are San Francisco's named places: `--scene-cards` and one
/// family of the bench's (`--sky-shots`) say one line, write nothing and
/// exit 0, before the world is loaded. Needs no GPU. Every other family is
/// held by `tests/sydney_city.rs` and `tests/fixture_city.rs`.
#[test]
fn the_card_sets_say_one_line_and_write_nothing() {
    for city in [SYDNEY, FIXTURE] {
        for (mode, set, args) in [("scene-cards", "--scene-cards", &["--scene-cards"][..]), ("sky-shots", "--sky-shots", &["--bench", "--sky-shots"])] {
            let r = boot(city, mode, &with(args, SMALL));
            let files = r.check(set, 0, START);
            assert_eq!(r.stderr.matches(&format!("{set}: city {city} has none of these cards (their poses are San Francisco's named places); none written")).count(), 1, "{}", r.stderr);
            assert!(!r.stderr.contains(&Said::FarShore.line(city)), "{set} loads no world:\n{}", r.stderr);
            assert_eq!(files, Vec::<String>::new());
            r.done();
        }
    }
}

/// `--audio-render all`: the offline scenes are San Francisco's streets and
/// anchors. One line, no file, exit 0. Needs no GPU.
#[test]
fn the_offline_audio_scenes_say_one_line_and_write_nothing() {
    for city in [SYDNEY, FIXTURE] {
        let r = boot(city, "audio-render", &["--audio-render", "all"]);
        let files = r.check("--audio-render all", 0, START);
        assert_eq!(r.stderr.matches(&format!("audio-render: city {city} has none of these scenes (their streets and anchors are San Francisco's named places); none written")).count(), 1, "{}", r.stderr);
        assert_eq!(files, Vec::<String>::new());
        r.done();
    }
}

/// `--connect local --net-bench`: a server inside the client process and
/// the scripted client. On Sydney the client joins, snapshots arrive and
/// the report is written. The fixture's few blocks carry no route for the
/// script: one error, before a server is started, where the run used to
/// panic.
#[test]
fn the_local_client_bench_joins_its_own_server_or_says_the_city_has_no_route() {
    let args = with(&["--connect", "local", "--net-bench", "--frames", "60", "--seconds", "5"], SMALL);
    let r = boot(SYDNEY, "net-bench", &args);
    let files = r.check("--connect local --net-bench", 0, WORLD_AND_SIM);
    assert_eq!(files, ["net-client-bench.json"]);
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(r.out_dir.join(&files[0])).unwrap()).unwrap();
    let snapshots = r.stdout.split("snapshots ").nth(1).and_then(|s| s.split_whitespace().next()).and_then(|n| n.parse::<u64>().ok());
    assert!(snapshots.is_some_and(|n| n > 0), "no snapshot arrived:\n{}", r.text());
    assert!(report.is_object());
    assert!(!r.stderr.contains("refused"), "{}", r.stderr);
    r.done();

    let r = boot(FIXTURE, "net-bench", &args);
    let files = r.check("--connect local --net-bench", 1, WORLD);
    assert_eq!(r.error(), "Error: net bench: city fixture has no walk route: no named street of its data chains to 2000 m through 21 intersections, and this run walks and drives one");
    assert!(!r.stderr.contains("net: local server on"), "no server was started:\n{}", r.stderr);
    assert_eq!(files, Vec::<String>::new());
    r.done();
}
