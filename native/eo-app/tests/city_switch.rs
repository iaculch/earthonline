//! `--city <id>` / `EO_CITY`: an unknown city or a bad id stops the program
//! at start, before any data is read, and every mode's parser lets the
//! switch through. No run here loads a world or opens a window.

use std::process::{Command, Output};

fn run(args: &[&str], city_var: Option<&str>) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_eo-app"));
    c.args(args).env_remove("EO_CITY");
    if let Some(v) = city_var {
        c.env("EO_CITY", v);
    }
    c.output().expect("run eo-app")
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn an_unknown_city_stops_every_mode_at_start() {
    for mode in [&["--bench"][..], &["--play"], &["--bench", "--play"], &["--connect", "local"], &["--ui"], &[]] {
        let mut args = mode.to_vec();
        args.extend(["--city", "atlantis"]);
        let o = run(&args, None);
        let e = stderr(&o);
        assert!(!o.status.success(), "{args:?} ran");
        assert!(e.contains("unknown city \"atlantis\""), "{args:?}: {e}");
        assert!(e.contains("atlantis") && e.contains("public") && e.contains("data"), "{args:?} does not name the folder: {e}");
        // it stopped before the scale line, the first thing a run prints, and before any load.
        assert!(!e.contains("street size"), "{args:?} went on: {e}");
    }
    let o = run(&["--bench"], Some("atlantis"));
    assert!(!o.status.success());
    assert!(stderr(&o).contains("unknown city \"atlantis\""), "{}", stderr(&o));
}

#[test]
fn a_bad_id_or_a_missing_value_is_refused() {
    for id in ["SF", "../sf", "s f", ""] {
        let o = run(&["--bench", "--city", id], None);
        assert!(!o.status.success(), "{id:?} ran");
        assert!(stderr(&o).contains("city id"), "{id:?}: {}", stderr(&o));
    }
    let o = run(&["--bench", "--city"], None);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("--city needs a value"), "{}", stderr(&o));
}

/// Each parser skips `--city sf` and its value: the argument it refuses is
/// the unknown one after it. San Francisco, named or not, prints no city line.
#[test]
fn every_mode_parser_lets_the_switch_through() {
    for (mode, var) in [(&[][..], None), (&["--play"][..], None), (&["--bench", "--play"], None), (&["--connect", "local"], None), (&["--ui"], None), (&[], Some("sf"))] {
        let mut args = mode.to_vec();
        args.extend(["--city", "sf", "--no-such-switch"]);
        let o = run(&args, var);
        let e = stderr(&o);
        assert!(!o.status.success(), "{args:?} ran");
        assert!(e.contains("unknown argument --no-such-switch"), "{args:?}: {e}");
        assert!(!e.contains("city"), "{args:?}: {e}");
    }
}
