//! The one line the eo-server binary says about the landmark opt-in
//! (`--city-landmarks`, `EO_CITY_LANDMARKS=1`): none without it; with it,
//! exactly one, by the switch or by the environment, on Sydney (what is on)
//! and on San Francisco (no effect). The help form prints the start lines
//! and loads nothing.
//!
//!   cargo test --release -p eo-server --test city_landmarks_line

use std::process::Command;

/// The start lines of `eo-server --help <args>` with `EO_CITY_LANDMARKS` as given.
fn start_lines(args: &[&str], env: Option<&str>) -> Vec<String> {
    let mut c = Command::new(env!("CARGO_BIN_EXE_eo-server"));
    c.arg("--help").args(args);
    for v in ["EO_CITY", "EO_CITY_LANDMARKS", "EO_GROUND_SCALE", "EO_HEIGHT_SCALE", "EO_REPO_ROOT"] {
        c.env_remove(v);
    }
    if let Some(v) = env {
        c.env("EO_CITY_LANDMARKS", v);
    }
    let out = c.output().expect("eo-server runs");
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stderr).lines().map(str::to_string).collect()
}

fn landmark_lines(lines: &[String]) -> Vec<&String> {
    lines.iter().filter(|l| l.contains("landmark")).collect()
}

#[test]
fn no_line_without_the_opt_in() {
    for args in [&[][..], &["--city", "sydney"], &["--city", "sydney", "--no-harbour-bridge", "--no-quay-edge"], &["--no-viaducts"]] {
        for env in [None, Some("0"), Some("")] {
            let lines = start_lines(args, env);
            assert!(landmark_lines(&lines).is_empty(), "{args:?} {env:?}: {lines:?}");
        }
    }
}

#[test]
fn one_line_on_sydney_by_the_switch_or_by_the_environment() {
    let on = "the harbour bridge on (its pylons; its deck and arch held out by the landmarks file), the viaducts on, the Opera House on, the quay edge on (its pier decks; its wall held out); all four are built";
    let lines = start_lines(&["--city", "sydney", "--city-landmarks"], None);
    assert_eq!(landmark_lines(&lines), [&format!("city: sydney landmark set on (--city-landmarks): {on}")], "{lines:?}");
    let lines = start_lines(&["--city", "sydney"], Some("1"));
    assert_eq!(landmark_lines(&lines), [&format!("city: sydney landmark set on (EO_CITY_LANDMARKS=1): {on}")], "{lines:?}");
    // both: one line, the switch named.
    let lines = start_lines(&["--city", "sydney", "--city-landmarks"], Some("1"));
    assert_eq!(landmark_lines(&lines), [&format!("city: sydney landmark set on (--city-landmarks): {on}")], "{lines:?}");
    // a part's switch is named on the same line.
    let lines = start_lines(&["--city", "sydney", "--city-landmarks", "--no-viaducts", "--no-opera-house"], None);
    assert_eq!(landmark_lines(&lines), ["city: sydney landmark set on (--city-landmarks): the harbour bridge on (its pylons; its deck and arch held out by the landmarks file), the viaducts off (--no-viaducts), the Opera House off (--no-opera-house), the quay edge on (its pier decks; its wall held out); two of the four are built"], "{lines:?}");
}

#[test]
fn one_no_effect_line_on_san_francisco() {
    let lines = start_lines(&["--city-landmarks"], None);
    assert_eq!(landmark_lines(&lines), ["city: sf has no landmark set of its own data: --city-landmarks has no effect"], "{lines:?}");
    let lines = start_lines(&[], Some("1"));
    assert_eq!(landmark_lines(&lines), ["city: sf has no landmark set of its own data: EO_CITY_LANDMARKS=1 has no effect"], "{lines:?}");
}
