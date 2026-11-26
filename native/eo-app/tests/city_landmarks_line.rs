//! The one line the eo-app binary says about the landmark opt-in of a
//! city's own data (`--city-landmarks`, `EO_CITY_LANDMARKS=1`): none without
//! it; with it exactly one, by the switch or by the environment, on Sydney
//! (what is on, or that the landmarks' own switches turned it off) and on
//! San Francisco (no effect). `--help` prints the start lines, parses the
//! switches before it and loads nothing; needs no GPU.
//!
//!   cargo test --release -p eo-app --test city_landmarks_line

use std::process::Command;

/// The start lines of `eo-app <args> --help` with `EO_CITY_LANDMARKS` as given.
fn start_lines(args: &[&str], env: Option<&str>) -> Vec<String> {
    let mut c = Command::new(env!("CARGO_BIN_EXE_eo-app"));
    c.args(args).arg("--help");
    for v in ["EO_CITY", "EO_CITY_LANDMARKS", "EO_GROUND_SCALE", "EO_HEIGHT_SCALE", "EO_REPO_ROOT"] {
        c.env_remove(v);
    }
    if let Some(v) = env {
        c.env("EO_CITY_LANDMARKS", v);
    }
    let out = c.output().expect("eo-app runs");
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("[--city-landmarks]"), "the help names the opt-in");
    String::from_utf8_lossy(&out.stderr).lines().map(str::to_string).collect()
}

fn landmark_lines(lines: &[String]) -> Vec<&String> {
    lines.iter().filter(|l| l.contains("landmark")).collect()
}

const ON: &str = "the harbour bridge on, the viaducts on, the Opera House on, the quay edge on; of them the harbour bridge and the viaducts are built, the Opera House and the quay edge build nothing yet";

#[test]
fn no_line_without_the_opt_in() {
    for args in [&[][..], &["--city", "sydney"], &["--city", "sydney", "--no-harbour-bridge", "--no-viaducts", "--no-opera-house", "--no-quay-edge"], &["--no-quay-edge"], &["--city", "sydney", "--no-landmarks2"]] {
        for env in [None, Some("0"), Some("")] {
            let lines = start_lines(args, env);
            assert!(landmark_lines(&lines).is_empty(), "{args:?} {env:?}: {lines:?}");
        }
    }
}

#[test]
fn one_line_on_sydney_by_the_switch() {
    let lines = start_lines(&["--city", "sydney", "--city-landmarks"], None);
    assert_eq!(landmark_lines(&lines), [&format!("city: sydney landmark set on (--city-landmarks): {ON}")], "{lines:?}");
    // the switch and the environment together: one line, the switch named.
    let lines = start_lines(&["--city", "sydney", "--city-landmarks"], Some("1"));
    assert_eq!(landmark_lines(&lines), [&format!("city: sydney landmark set on (--city-landmarks): {ON}")], "{lines:?}");
    // a part's switch is named on the same line.
    let lines = start_lines(&["--city", "sydney", "--city-landmarks", "--no-harbour-bridge", "--no-quay-edge"], None);
    assert_eq!(landmark_lines(&lines), ["city: sydney landmark set on (--city-landmarks): the harbour bridge off (--no-harbour-bridge), the viaducts on, the Opera House on, the quay edge off (--no-quay-edge); of them the harbour bridge and the viaducts are built, the Opera House and the quay edge build nothing yet"], "{lines:?}");
}

#[test]
fn one_line_on_sydney_by_the_environment() {
    let lines = start_lines(&["--city", "sydney"], Some("1"));
    assert_eq!(landmark_lines(&lines), [&format!("city: sydney landmark set on (EO_CITY_LANDMARKS=1): {ON}")], "{lines:?}");
    let lines = start_lines(&["--city", "sydney", "--no-viaducts"], Some("1"));
    assert_eq!(landmark_lines(&lines), ["city: sydney landmark set on (EO_CITY_LANDMARKS=1): the harbour bridge on, the viaducts off (--no-viaducts), the Opera House on, the quay edge on; of them the harbour bridge and the viaducts are built, the Opera House and the quay edge build nothing yet"], "{lines:?}");
}

#[test]
fn the_landmarks_own_switches_turn_it_off_and_the_line_says_so() {
    for off in ["--no-landmarks", "--no-landmarks2"] {
        let lines = start_lines(&["--city", "sydney", "--city-landmarks", off], None);
        assert_eq!(landmark_lines(&lines), ["city: sydney landmark set asked for (--city-landmarks) and off: --no-landmarks and --no-landmarks2 turn it off"], "{off}: {lines:?}");
        let lines = start_lines(&["--city", "sydney", off], Some("1"));
        assert_eq!(landmark_lines(&lines), ["city: sydney landmark set asked for (EO_CITY_LANDMARKS=1) and off: --no-landmarks and --no-landmarks2 turn it off"], "{off}: {lines:?}");
    }
}

#[test]
fn one_no_effect_line_on_san_francisco() {
    let lines = start_lines(&["--city-landmarks"], None);
    assert_eq!(landmark_lines(&lines), ["city: sf has no landmark set of its own data: --city-landmarks has no effect"], "{lines:?}");
    let lines = start_lines(&[], Some("1"));
    assert_eq!(landmark_lines(&lines), ["city: sf has no landmark set of its own data: EO_CITY_LANDMARKS=1 has no effect"], "{lines:?}");
    let lines = start_lines(&["--city-landmarks", "--no-opera-house"], Some("1"));
    assert_eq!(landmark_lines(&lines).len(), 1, "{lines:?}");
}
