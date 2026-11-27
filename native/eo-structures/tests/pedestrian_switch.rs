//! The pedestrian-streets switch (`contract::pedestrian_streets`): off by
//! default, on from `--pedestrian-streets` or `EO_PEDESTRIAN_STREETS=1`, and
//! off whenever `--no-pedestrian-streets` or `EO_NO_PEDESTRIAN_STREETS=1` is
//! set, whatever asked for it. With no contract declaring a flush class the
//! switch changes nothing a load returns: for San Francisco's frozen export
//! and Sydney's tracked contract, the option tag is the same empty string
//! and the segment list the same in every state.
//!
//! One test in its own binary: the switch is process-wide state and the
//! environment is read by it, so nothing else may run beside it.
//!
//!   cargo test --release -p eo-structures --test pedestrian_switch -- --nocapture

use eo_data::city::StreetContract;
use eo_structures::contract::{self, Asked};
use std::path::Path;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-structures is two levels down")
}

fn set_env(name: &str, v: Option<&str>) {
    // SAFETY: the only test of this binary; no other thread reads the environment.
    unsafe {
        match v {
            Some(v) => std::env::set_var(name, v),
            None => std::env::remove_var(name),
        }
    }
}

/// (segments, a digest of their ids and highway classes, option tag, flush classes, stripped).
fn load(path: &Path, source: StreetContract) -> (usize, u64, String, Vec<String>, usize) {
    use std::hash::{Hash, Hasher};
    let l = contract::load_file(path, &contract::option_edits(source)).unwrap();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for s in &l.city.segments {
        s.id.hash(&mut h);
        s.highway.hash(&mut h);
    }
    (l.city.segments.len(), h.finish(), l.option_tag, l.flush_highways, l.flush_stripped)
}

#[test]
fn the_switch_reads_its_sources_and_changes_no_load_while_no_class_is_flush() {
    set_env(contract::PEDESTRIAN_STREETS_ENV, None);
    set_env(contract::NO_PEDESTRIAN_STREETS_ENV, None);

    // the states, in the order the switches decide them.
    contract::set_pedestrian_switches(false, false);
    assert!(!contract::pedestrian_streets(), "off by default");
    assert_eq!(contract::pedestrian_streets_asked(), None);
    assert!(contract::pedestrian_streets_line().contains("off (the default"), "{}", contract::pedestrian_streets_line());
    contract::set_pedestrian_switches(true, false);
    assert!(contract::pedestrian_streets());
    assert_eq!(contract::pedestrian_streets_asked(), Some(Asked::Switch));
    contract::set_pedestrian_switches(true, true);
    assert!(!contract::pedestrian_streets(), "the kill switch wins over the opt-in");
    assert!(contract::pedestrian_streets_line().contains("--no-pedestrian-streets wins over --pedestrian-streets"), "{}", contract::pedestrian_streets_line());
    contract::set_pedestrian_switches(false, false);
    set_env(contract::PEDESTRIAN_STREETS_ENV, Some("1"));
    assert_eq!(contract::pedestrian_streets_asked(), Some(Asked::Environment));
    assert!(contract::pedestrian_streets());
    set_env(contract::NO_PEDESTRIAN_STREETS_ENV, Some("1"));
    assert_eq!(contract::pedestrian_streets_refused(), Some(Asked::Environment));
    assert!(!contract::pedestrian_streets(), "the environment's kill switch wins too");
    set_env(contract::NO_PEDESTRIAN_STREETS_ENV, Some("0"));
    assert!(contract::pedestrian_streets(), "only exactly 1 is the kill switch");
    set_env(contract::PEDESTRIAN_STREETS_ENV, Some("yes"));
    assert!(!contract::pedestrian_streets(), "only exactly 1 is the opt-in");
    set_env(contract::PEDESTRIAN_STREETS_ENV, None);
    set_env(contract::NO_PEDESTRIAN_STREETS_ENV, None);
    let mut args: Vec<String> = ["--city", "sydney", "--pedestrian-streets"].iter().map(|s| s.to_string()).collect();
    contract::apply_pedestrian_switches(&args);
    assert!(contract::pedestrian_streets());
    args.push("--no-pedestrian-streets".into());
    contract::apply_pedestrian_switches(&args);
    assert!(!contract::pedestrian_streets());

    // both contracts, off and on: the same tag (empty), list and nothing stripped.
    let sf = repo().join("native").join(eo_data::city::EXPORTED_STREET_CONTRACT);
    let sydney = repo().join("public/data/sydney/sydney-street-city.json.gz");
    let sydney_source = StreetContract::CityFile(eo_data::city::STREET_CONTRACT_KIND);
    let mut seen = vec![];
    for (on, off) in [(false, false), (true, false), (true, true), (false, true)] {
        contract::set_pedestrian_switches(on, off);
        let a = load(&sf, StreetContract::Exported);
        let b = load(&sydney, sydney_source);
        println!("on {on} off {off}: drawn {}; San Francisco {} segments, tag {:?}; Sydney {} segments, tag {:?}", contract::pedestrian_streets(), a.0, a.2, b.0, b.2);
        for l in [&a, &b] {
            assert_eq!(l.2, "", "the option tag is empty in every state");
            assert!(l.3.is_empty(), "no contract declares a flush class yet: {:?}", l.3);
            assert_eq!(l.4, 0, "nothing is stripped");
        }
        seen.push((a, b));
    }
    assert!(seen.windows(2).all(|w| w[0] == w[1]), "every state loads the same lists");
    contract::set_pedestrian_switches(false, false);
}
