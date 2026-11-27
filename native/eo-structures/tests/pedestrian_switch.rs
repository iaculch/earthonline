//! The pedestrian-streets switch (`contract::pedestrian_streets`): off by
//! default, on from `--pedestrian-streets` or `EO_PEDESTRIAN_STREETS=1`, and
//! off whenever `--no-pedestrian-streets` or `EO_NO_PEDESTRIAN_STREETS=1` is
//! set, whatever asked for it. San Francisco's frozen export declares no
//! flush class, so the switch changes nothing its load returns: the option
//! tag is the same empty string and the segment list the same in every
//! state. Sydney's tracked contract declares `pedestrian` flush: off and
//! killed, every segment of the class is stripped and the load is the
//! vehicle segments alone, the same in both states with an empty tag; on,
//! nothing is stripped, the tag names the class and the list is the file's.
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
fn the_switch_reads_its_sources_and_strips_flush_classes_unless_on() {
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

    // San Francisco in every state: the same tag (empty), list, no flush class and nothing stripped.
    // Sydney: off and killed the same vehicle-only list with an empty tag; on, the file's list.
    let sf = repo().join("native").join(eo_data::city::EXPORTED_STREET_CONTRACT);
    let sydney = repo().join("public/data/sydney/sydney-street-city.json.gz");
    let sydney_source = StreetContract::CityFile(eo_data::city::STREET_CONTRACT_KIND);
    let (raw, flush) = eo_street::city::StreetCity::load_gz_with_flush(&sydney).unwrap();
    assert_eq!(flush, vec!["pedestrian".to_string()]);
    let raw_flush = raw.segments.iter().filter(|s| flush.contains(&s.highway)).count();
    assert!(raw_flush > 0);
    let (mut sf_seen, mut sydney_off, mut sydney_on) = (vec![], vec![], vec![]);
    for (on, off) in [(false, false), (true, false), (true, true), (false, true)] {
        contract::set_pedestrian_switches(on, off);
        let drawn = contract::pedestrian_streets();
        let a = load(&sf, StreetContract::Exported);
        let b = load(&sydney, sydney_source);
        println!("on {on} off {off}: drawn {drawn}; San Francisco {} segments, tag {:?}; Sydney {} segments, tag {:?}, stripped {}", a.0, a.2, b.0, b.2, b.4);
        assert_eq!(a.2, "", "San Francisco: the option tag is empty in every state");
        assert!(a.3.is_empty(), "San Francisco declares no flush class: {:?}", a.3);
        assert_eq!(a.4, 0, "San Francisco: nothing is stripped");
        sf_seen.push(a);
        assert_eq!(b.3, flush, "Sydney: the declared flush classes in every state");
        if drawn {
            assert_eq!((b.0, b.4), (raw.segments.len(), 0), "Sydney on: every segment kept");
            assert_eq!(b.2, "street-options-v1:unmarked_highways=+pedestrian;flush_highways=+pedestrian", "Sydney on: the tag names the class");
            sydney_on.push(b);
        } else {
            assert_eq!((b.0, b.4), (raw.segments.len() - raw_flush, raw_flush), "Sydney off: every flush segment stripped");
            assert_eq!(b.2, "", "Sydney off: the option tag is empty");
            sydney_off.push(b);
        }
    }
    assert!(sf_seen.windows(2).all(|w| w[0] == w[1]), "San Francisco: every state loads the same list");
    assert_eq!((sydney_on.len(), sydney_off.len()), (1, 3));
    assert!(sydney_off.windows(2).all(|w| w[0] == w[1]), "Sydney: off and killed load the same list");
    assert_ne!(sydney_on[0].1, sydney_off[0].1, "Sydney: on loads another list");
    contract::set_pedestrian_switches(false, false);
}
