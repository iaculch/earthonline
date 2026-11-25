//! The handshake of a Sydney server started with the landmark opt-in
//! (`EO_CITY=sydney`, `EO_CITY_LANDMARKS=1`, set here before anything reads
//! them): its world's structures byte carries the landmark bits, a client
//! without them (or with other parts) is refused and told the server's own,
//! and a client with the same ones is challenged. The world behind the
//! opt-in is the one without it: no generator has landed.
//!
//! One test, alone in its process: it sets the environment. It reads
//! Sydney's tracked files from the repository.
//!
//!   cargo test --release -p eo-server --test city_landmarks_handshake -- --nocapture

use eo_net::landmark_features as features;
use eo_net::proto::{self, DenyReason, Hello, Kind};
use eo_server::ServerConfig;
use eo_server::predict::{Ctl, spawn_server};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn a_sydney_server_with_the_opt_in_refuses_a_client_without_it() {
    // SAFETY: the only test of this process, before any other thread reads the environment.
    unsafe {
        std::env::set_var(eo_data::city::ENV, eo_data::city::SYDNEY);
        std::env::set_var(features::CITY_LANDMARKS_ENV, "1");
        for v in ["EO_GROUND_SCALE", "EO_HEIGHT_SCALE", "EO_ROOF_COLOURS", "EO_REPO_ROOT"] {
            std::env::remove_var(v);
        }
    }
    assert_eq!(eo_data::city::check_at_start().unwrap().as_str(), eo_data::city::SYDNEY);
    let cfg = ServerConfig::default();
    assert_eq!(cfg.structures, None);
    let (game, source) = eo_server::load_with(cfg.streets, cfg.structures).expect("sydney loads for a server");
    // the world is stage 5's: its own streets, no grade-separated road built, no landmark deck.
    assert!(game.streets && game.structures.is_none() && game.decks.is_none());
    let own = proto::world_structures_code(game.structures);
    assert_eq!(own, 28, "the harbour bridge, the viaducts and the quay edge");
    assert_eq!(proto::structures_code(game.structures), 0);

    let ctl = Arc::new(Mutex::new(Ctl::default()));
    let th = spawn_server(ServerConfig { bind: "127.0.0.1:0".into(), player_threads: 2, sim_threads: 2, ..Default::default() }, game.clone(), source.clone(), ctl.clone());
    let addr = loop {
        if let Some(a) = ctl.lock().unwrap().addr {
            break a;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let ask = |structures: u8, salt: u64| -> (Kind, Vec<u8>) {
        let mut out = vec![];
        Hello { client_salt: salt, version: proto::PROTOCOL_VERSION, ground: proto::ground_scale_ppm(), structures, city: proto::city_code().to_string(), token: b"dev:lm".to_vec(), ..Default::default() }.write(Kind::Request, &mut out);
        sock.send_to(&out, addr).unwrap();
        let mut buf = [0u8; 1500];
        let (n, _) = sock.recv_from(&mut buf).expect("the server answers a request");
        let (k, mut r) = proto::peek(&buf[..n]).expect("a protocol datagram");
        let mut rest = vec![];
        while let Ok(b) = r.u8() {
            rest.push(b);
        }
        (k, rest)
    };
    // a client without the opt-in, with one part off, or with structures the server has not: refused, told 28.
    for (salt, theirs) in [(61u64, 0u8), (62, 4 | 16), (63, 4), (64, 28 | 1)] {
        let (k, rest) = ask(theirs, salt);
        assert_eq!(k, Kind::Deny, "a client with {theirs} is refused");
        assert_eq!((rest[8], rest[9]), (DenyReason::Structures as u8, own));
        let told = proto::structures_refusal(Some(rest[9]), theirs);
        assert!(told.contains("its city landmarks are --city-landmarks, this client's "), "{told}");
    }
    assert_eq!(
        proto::structures_refusal(Some(own), 0),
        "its world runs with no --structures, this client with no --structures (start both with the same --structures and --tunnels); its city landmarks are --city-landmarks, this client's no --city-landmarks (start both with the same --city-landmarks, --no-harbour-bridge, --no-viaducts and --no-quay-edge)"
    );
    // the same parts: challenged.
    let (k, _) = ask(own, 65);
    assert_eq!(k, Kind::Challenge, "a client with the server's own parts is challenged");
    ctl.lock().unwrap().stop = true;
    th.join().unwrap();
}
