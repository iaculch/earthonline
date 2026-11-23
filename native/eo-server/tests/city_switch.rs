//! `--city <id>` / `EO_CITY` on the server: an unknown city or a bad id
//! stops it at start, before the world is loaded or a socket is bound.

use std::process::{Command, Output};

fn run(args: &[&str], city_var: Option<&str>) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_eo-server"));
    c.args(args).env_remove("EO_CITY");
    if let Some(v) = city_var {
        c.env("EO_CITY", v);
    }
    c.output().expect("run eo-server")
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn an_unknown_city_stops_every_form_at_start() {
    for form in [&[][..], &["bots", "--connect", "127.0.0.1:9", "--count", "1"], &["bench"], &["bandwidth"], &["predict"]] {
        let mut args = form.to_vec();
        args.extend(["--city", "atlantis"]);
        let o = run(&args, None);
        let e = stderr(&o);
        assert!(!o.status.success(), "{args:?} ran");
        assert!(e.contains("unknown city \"atlantis\""), "{args:?}: {e}");
        assert!(!e.contains("ground plan"), "{args:?} went on: {e}");
    }
    let o = run(&["bench"], Some("atlantis"));
    assert!(!o.status.success());
    assert!(stderr(&o).contains("unknown city \"atlantis\""), "{}", stderr(&o));
}

#[test]
fn a_bad_id_or_a_missing_value_is_refused() {
    for id in ["Sydney", "../sf"] {
        let o = run(&["bench", "--city", id], None);
        assert!(!o.status.success(), "{id:?} ran");
        assert!(stderr(&o).contains("city id"), "{id:?}: {}", stderr(&o));
    }
    let o = run(&["bench", "--city"], None);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("--city needs a value"), "{}", stderr(&o));
}

/// San Francisco, named or not, starts as before: `--help` answers and no
/// city line is printed.
#[test]
fn san_francisco_named_starts_as_before() {
    for (args, var) in [(&["--help"][..], None), (&["--help", "--city", "sf"][..], None), (&["--help"][..], Some("sf"))] {
        let o = run(args, var);
        assert!(o.status.success(), "{args:?}: {}", stderr(&o));
        assert!(!stderr(&o).contains("city"), "{args:?}: {}", stderr(&o));
    }
}
