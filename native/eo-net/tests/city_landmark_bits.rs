//! The structures byte of the handshake with the bits a city's landmark set
//! adds (`proto::STRUCTURES_CITY_*`, `--city-landmarks`), in a process whose
//! city is San Francisco: the codes and words there were before are what
//! they were, this process's byte carries none of the new bits, and a code
//! with one reads as its own switches.
//!
//!   cargo test --release -p eo-net --test city_landmark_bits

use eo_net::proto::{self, DenyReason, Hello, Kind};
use eo_structures::StructureOptions;

const OLD: [(Option<StructureOptions>, u8, &str); 3] = [(None, 0, "no --structures"), (Some(StructureOptions { tunnels: false }), 1, "--structures"), (Some(StructureOptions { tunnels: true }), 3, "--structures --tunnels")];

#[test]
fn the_codes_and_words_there_were_are_unchanged() {
    for (opts, code, words) in OLD {
        assert_eq!(proto::structures_code(opts), code);
        assert_eq!(proto::structures_switches(code), words);
        assert_eq!(proto::city_landmark_switches(code), None, "{code}: no city-landmark bit, no new word");
    }
    assert_eq!((proto::STRUCTURES_ON, proto::STRUCTURES_TUNNELS), (1, 2));
    assert_eq!(proto::structures_switches(2), "an unknown structures setting");
    // the refusal between two worlds without the new bits is the sentence there always was.
    assert_eq!(proto::structures_refusal(Some(1), 0), "its world runs with --structures, this client with no --structures (start both with the same --structures and --tunnels)");
    assert_eq!(proto::structures_refusal(Some(0), 3), "its world runs with no --structures, this client with --structures --tunnels (start both with the same --structures and --tunnels)");
    assert_eq!(proto::structures_refusal(None, 1), "its world runs with other structures, this client with --structures (start both with the same --structures and --tunnels)");
}

#[test]
fn the_new_bits_are_four_eight_and_sixteen_and_overlap_no_old_code() {
    assert_eq!((proto::STRUCTURES_CITY_BRIDGE, proto::STRUCTURES_CITY_VIADUCTS, proto::STRUCTURES_CITY_QUAY, proto::STRUCTURES_CITY_BITS), (4, 8, 16, 28));
    assert_eq!((proto::STRUCTURES_ON | proto::STRUCTURES_TUNNELS) & proto::STRUCTURES_CITY_BITS, 0);
    assert_eq!(proto::city_landmark_bits_of(false, false, false), 0);
    assert_eq!(proto::city_landmark_bits_of(true, false, false), 4);
    assert_eq!(proto::city_landmark_bits_of(false, true, false), 8);
    assert_eq!(proto::city_landmark_bits_of(false, false, true), 16);
    assert_eq!(proto::city_landmark_bits_of(true, true, true), 28);
}

/// This process is San Francisco (`EO_CITY` unset): its byte is
/// `structures_code` whatever the opt-in says.
#[test]
fn a_city_with_the_landmark_pack_carries_none_of_the_new_bits() {
    if std::env::var_os(eo_data::city::ENV).is_some() {
        eprintln!("skipped: EO_CITY is set; this test is San Francisco's process");
        return;
    }
    assert_eq!(proto::city_landmark_bits(), 0);
    eo_net::landmark_features::apply_city_switches(&["--city-landmarks".to_string()]);
    assert_eq!(proto::city_landmark_bits(), 0, "the opt-in is no setting of a city with the landmark pack");
    for (opts, code, _) in OLD {
        assert_eq!(proto::world_structures_code(opts), code);
    }
    eo_net::landmark_features::set_city_landmarks(false);
}

#[test]
fn a_code_with_a_new_bit_reads_as_its_switches_and_a_mismatch_names_both_sides() {
    assert_eq!(proto::city_landmark_switches(28).as_deref(), Some("--city-landmarks"));
    assert_eq!(proto::city_landmark_switches(28 | 3).as_deref(), Some("--city-landmarks"));
    assert_eq!(proto::city_landmark_switches(4 | 16).as_deref(), Some("--city-landmarks --no-viaducts"));
    assert_eq!(proto::city_landmark_switches(8).as_deref(), Some("--city-landmarks --no-harbour-bridge --no-quay-edge"));
    // a server with the set against a client without, and the other way round.
    let old = "its world runs with no --structures, this client with no --structures (start both with the same --structures and --tunnels)";
    let told = proto::structures_refusal(Some(28), 0);
    assert_eq!(told, format!("{old}; its city landmarks are --city-landmarks, this client's no --city-landmarks (start both with the same --city-landmarks, --no-harbour-bridge, --no-viaducts and --no-quay-edge)"));
    let told = proto::structures_refusal(Some(0), 4 | 16);
    assert_eq!(told, format!("{old}; its city landmarks are no --city-landmarks, this client's --city-landmarks --no-viaducts (start both with the same --city-landmarks, --no-harbour-bridge, --no-viaducts and --no-quay-edge)"));
    // the old part still names the old switches of each side.
    let told = proto::structures_refusal(Some(28 | 1), 28 | 3);
    assert!(told.starts_with("its world runs with --structures, this client with --structures --tunnels (start both with the same --structures and --tunnels); "), "{told}");
    assert_eq!(proto::structures_refusal(None, 28).lines().count(), 1);
    assert!(proto::structures_refusal(None, 28).contains("its city landmarks are other ones, this client's --city-landmarks "));
}

/// The byte rides the hello and the denial as any other value of it.
#[test]
fn the_hello_and_the_denial_carry_the_new_bits() {
    for code in [4u8, 8, 16, 28, 28 | 3] {
        let mut out = vec![];
        Hello { client_salt: 7, version: proto::PROTOCOL_VERSION, ground: 1_000_000, structures: code, city: "sydney".into(), token: b"dev:t".to_vec(), ..Default::default() }.write(Kind::Request, &mut out);
        let (k, mut r) = proto::peek(&out).unwrap();
        assert_eq!(k, Kind::Request);
        assert_eq!(Hello::read(k, &mut r).unwrap().structures, code);
        let mut out = vec![];
        proto::write_deny_structures(9, code, &mut out);
        let (k, mut r) = proto::peek(&out).unwrap();
        assert_eq!(k, Kind::Deny);
        assert_eq!((r.u64().unwrap(), r.u8().unwrap(), r.u8().unwrap()), (9, DenyReason::Structures as u8, code));
    }
}
