//! Packet framing and the connection handshake.
//!
//! Every datagram starts `MAGIC` (u32, protocol id and version) and a kind
//! byte. Handshake (client C, server S):
//!
//!   C -> S  Request    { client salt, protocol version, ground plan, session token, spawn hint, resume, structures, city } padded to 1000 bytes
//!   S -> C  Challenge  { client salt, server salt, cookie }           (no state kept on S)
//!   C -> S  Response   { client salt, ground plan, server salt, cookie, token, spawn hint, resume, structures, city } padded
//!   S -> C  Accept     { connection id, player id, resume key, rates, server tick, the player's state }
//!        or Deny       { client salt, reason }
//!
//! the ground plan is the client's street size (`ground_scale_ppm`):
//! a server whose own differs refuses the client (`DenyReason::World`), since
//! every position and the collision world would disagree (online play would
//! desync).
//!
//! The request and response carry the client's city id too (`city_code`,
//! protocol 5), checked before the ground plan: a server running another
//! city refuses the client (`DenyReason::City`, with the server's own city
//! id after the reason), since the two hold other worlds altogether.
//!
//! The request and response also carry the client's grade-separated roads
//! (`structures_code`: `--structures`, `--tunnels`), compared beside the
//! ground plan: a server whose world has other ones refuses the client
//! (`DenyReason::Structures`, with the server's own code after the reason),
//! since decks, ramps and tunnels change the collision world and the
//! traffic. The byte is the last field before the padding, so a hello
//! written without it reads as 0, "none" (the setting every world had before).
//!
//! The request and response are padded so a spoofed source address cannot
//! make the server send more bytes than it received (no amplification); the
//! cookie is a keyed hash of (address, salts) so the server allocates a
//! session only for an address that can receive. The session token is
//! opaque bytes for an `Authenticator` (`auth.rs`): today a development
//! token, later a signed token from the account service.
//!
//! Connected packets: `MAGIC, kind, connection id (u64 = client salt ^ server
//! salt)`, then the `conn::Header` (seq, ack, ack bits) and the reliable
//! section, then the payload: `Input` (client), `Snapshot` fragments
//! (server), `KeepAlive`, `Disconnect`.

use crate::bits::{ByteReader, PutLe, Truncated};

/// "EON" + protocol generation 1.
pub const MAGIC: u32 = 0x454F_4E01;
/// 2: the handshake carries the ground plan (groundscale).
/// 3: snapshots carry the server's sky clock; player entities their emote
/// and more state flags; emote and fast-travel commands, the player roster.
/// 4: inputs carry 16 button bits (the lift's interact tap) and the player
/// state a landmark lift ride.
/// 5: the handshake carries the city (`city_code`).
pub const PROTOCOL_VERSION: u16 = 5;

/// The longest city id the handshake carries (`eo_data::city::MAX_ID_LEN`).
pub const CITY_MAX: usize = eo_data::city::MAX_ID_LEN;

/// This process's city as the handshake carries it: its id (`--city` /
/// `EO_CITY`, `sf` by default), resolved once. A server refuses a client
/// whose city is not its own (`DenyReason::City`): the two hold other worlds.
pub fn city_code() -> &'static str {
    static CITY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CITY.get_or_init(eo_data::city::name)
}

/// this process's ground-plan scale in parts per million (the
/// handshake's ground plan; 1,250,000 by default). hills: when the ground
/// heights do not follow the plan (`--height-scale` other than the plan
/// scale) the code also carries them: `0x8000_0000 | plan_e4 << 15 | heights_e4`
/// (units of 1e-4; never a plain ppm value), so a server refuses a client
/// whose ground heights differ.
pub fn ground_scale_ppm() -> u32 {
    let (s, h) = (eo_data::groundscale::scale(), eo_data::groundscale::height_scale());
    if h == s {
        (s * 1e6).round() as u32
    } else {
        0x8000_0000 | (((s * 1e4).round() as u32) << 15) | (h * 1e4).round() as u32
    }
}

/// A world's grade-separated roads as the handshake carries them: 0 none,
/// `STRUCTURES_ON` with `--structures`, plus `STRUCTURES_TUNNELS` with `--tunnels`.
pub fn structures_code(s: Option<eo_structures::StructureOptions>) -> u8 {
    match s {
        None => 0,
        Some(o) => STRUCTURES_ON | if o.tunnels { STRUCTURES_TUNNELS } else { 0 },
    }
}

/// `structures_code` bits.
pub const STRUCTURES_ON: u8 = 1;
pub const STRUCTURES_TUNNELS: u8 = 2;

/// A `structures_code` as the switches that give it, for messages.
pub fn structures_switches(code: u8) -> &'static str {
    match code {
        0 => "no --structures",
        STRUCTURES_ON => "--structures",
        c if c == STRUCTURES_ON | STRUCTURES_TUNNELS => "--structures --tunnels",
        _ => "an unknown structures setting",
    }
}

/// The bits a city's landmark set of its own data adds to the structures
/// byte (`eo_landmarks::features`, `--city-landmarks`): its parts that
/// change the collision world and the traffic. The Opera House has none
/// (it stands in its record's place). A world without the set carries
/// none of them, so every code there was before reads as it did.
pub const STRUCTURES_CITY_BRIDGE: u8 = 4;
pub const STRUCTURES_CITY_VIADUCTS: u8 = 8;
pub const STRUCTURES_CITY_QUAY: u8 = 16;
/// The three bits together.
pub const STRUCTURES_CITY_BITS: u8 = STRUCTURES_CITY_BRIDGE | STRUCTURES_CITY_VIADUCTS | STRUCTURES_CITY_QUAY;

/// The city-landmark bits of given parts.
pub fn city_landmark_bits_of(bridge: bool, viaducts: bool, quay: bool) -> u8 {
    (if bridge { STRUCTURES_CITY_BRIDGE } else { 0 }) | (if viaducts { STRUCTURES_CITY_VIADUCTS } else { 0 }) | (if quay { STRUCTURES_CITY_QUAY } else { 0 })
}

/// The city-landmark bits of this process's world: 0 unless its city has a
/// landmark set of its own data and the opt-in is on.
pub fn city_landmark_bits() -> u8 {
    use eo_landmarks::features::{CityFeature, city_feature};
    city_landmark_bits_of(city_feature(CityFeature::HarbourBridge), city_feature(CityFeature::Viaducts), city_feature(CityFeature::QuayEdge))
}

/// The structures byte the handshake carries for this process's world:
/// `structures_code` with the city-landmark bits. Equal to `structures_code`
/// wherever the city's landmark set is off.
pub fn world_structures_code(s: Option<eo_structures::StructureOptions>) -> u8 {
    structures_code(s) | city_landmark_bits()
}

/// The city-landmark bits of a code as the switches that give them, for
/// messages: None for a code without them.
pub fn city_landmark_switches(code: u8) -> Option<String> {
    if code & STRUCTURES_CITY_BITS == 0 {
        return None;
    }
    let mut words = String::from("--city-landmarks");
    for (bit, off) in [(STRUCTURES_CITY_BRIDGE, "--no-harbour-bridge"), (STRUCTURES_CITY_VIADUCTS, "--no-viaducts"), (STRUCTURES_CITY_QUAY, "--no-quay-edge")] {
        if code & bit == 0 {
            words.push(' ');
            words.push_str(off);
        }
    }
    Some(words)
}

/// What a client refused for its structures byte is told: the server's own
/// code (`theirs`; None when the denial carried none) against this side's
/// (`own`). Two codes without city-landmark bits give the sentence there
/// always was; a city-landmark bit on either side adds a second clause that
/// names both sides' landmark switches.
pub fn structures_refusal(theirs: Option<u8>, own: u8) -> String {
    let base = |code: u8| structures_switches(code & !STRUCTURES_CITY_BITS);
    let first = format!("its world runs with {}, this client with {} (start both with the same --structures and --tunnels)", theirs.map(base).unwrap_or("other structures"), base(own));
    if (theirs.unwrap_or(0) | own) & STRUCTURES_CITY_BITS == 0 {
        return first;
    }
    let city = |code: u8| city_landmark_switches(code).unwrap_or_else(|| "no --city-landmarks".to_string());
    format!(
        "{first}; its city landmarks are {}, this client's {} (start both with the same --city-landmarks, --no-harbour-bridge, --no-viaducts and --no-quay-edge)",
        theirs.map(city).unwrap_or_else(|| "other ones".to_string()),
        city(own)
    )
}
/// Datagram payload limit (stays under a 1280-byte IPv6 minimum MTU with headers).
pub const MTU: usize = 1200;
/// The handshake requests are padded to this many bytes.
pub const REQUEST_PAD: usize = 1000;
/// Server simulation rate.
pub const TICK_HZ: u32 = 60;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Request = 1,
    Challenge = 2,
    Response = 3,
    Accept = 4,
    Deny = 5,
    Input = 6,
    Snapshot = 7,
    KeepAlive = 8,
    Disconnect = 9,
}

impl Kind {
    pub fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            1 => Kind::Request,
            2 => Kind::Challenge,
            3 => Kind::Response,
            4 => Kind::Accept,
            5 => Kind::Deny,
            6 => Kind::Input,
            7 => Kind::Snapshot,
            8 => Kind::KeepAlive,
            9 => Kind::Disconnect,
            _ => return None,
        })
    }
}

pub fn begin(kind: Kind, out: &mut Vec<u8>) {
    out.put_u32(MAGIC);
    out.put_u8(kind as u8);
}

/// Magic and kind of a datagram.
pub fn peek(data: &[u8]) -> Option<(Kind, ByteReader<'_>)> {
    let mut r = ByteReader::new(data);
    if r.u32().ok()? != MAGIC {
        return None;
    }
    let k = Kind::from_u8(r.u8().ok()?)?;
    Some((k, r))
}

/// Where a new player asks to stand (development; a real server decides
/// from the account's saved place).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpawnHint {
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    /// Spawn sitting in the car (bots that drive).
    pub driving: bool,
}

/// A reconnecting client's claim on its old player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Resume {
    pub player_id: u32,
    pub key: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hello {
    pub client_salt: u64,
    pub version: u16,
    /// the sender's ground-plan scale, parts per million (`ground_scale_ppm`).
    pub ground: u32,
    /// the sender's grade-separated roads (`structures_code`); on the wire
    /// after `resume`, in what was padding (0 from a sender without it).
    pub structures: u8,
    /// the sender's city id (`city_code`); on the wire after `structures`, a
    /// length byte and the id's bytes.
    pub city: String,
    pub token: Vec<u8>,
    pub spawn: Option<SpawnHint>,
    pub resume: Option<Resume>,
    /// Response only.
    pub server_salt: u64,
    pub cookie: u64,
}

impl Hello {
    pub fn write(&self, kind: Kind, out: &mut Vec<u8>) {
        begin(kind, out);
        out.put_u64(self.client_salt);
        out.put_u16(self.version);
        out.put_u32(self.ground);
        if kind == Kind::Response {
            out.put_u64(self.server_salt);
            out.put_u64(self.cookie);
        }
        out.put_u16(self.token.len() as u16);
        out.extend_from_slice(&self.token);
        match self.spawn {
            Some(s) => {
                out.put_u8(1 | (s.driving as u8) << 1);
                out.put_f32(s.x);
                out.put_f32(s.z);
                out.put_f32(s.yaw);
            }
            None => out.put_u8(0),
        }
        match self.resume {
            Some(r) => {
                out.put_u8(1);
                out.put_u32(r.player_id);
                out.put_u64(r.key);
            }
            None => out.put_u8(0),
        }
        out.put_u8(self.structures);
        let city = &self.city.as_bytes()[..self.city.len().min(CITY_MAX)];
        out.put_u8(city.len() as u8);
        out.extend_from_slice(city);
        if out.len() < REQUEST_PAD {
            out.resize(REQUEST_PAD, 0);
        }
    }

    pub fn read(kind: Kind, r: &mut ByteReader) -> Result<Self, Truncated> {
        let client_salt = r.u64()?;
        let version = r.u16()?;
        let ground = r.u32()?;
        let (server_salt, cookie) = if kind == Kind::Response { (r.u64()?, r.u64()?) } else { (0, 0) };
        let n = r.u16()? as usize;
        let token = r.take(n.min(512))?.to_vec();
        let f = r.u8()?;
        let spawn = if f & 1 != 0 { Some(SpawnHint { x: r.f32()?, z: r.f32()?, yaw: r.f32()?, driving: f & 2 != 0 }) } else { None };
        let resume = if r.u8()? != 0 { Some(Resume { player_id: r.u32()?, key: r.u64()? }) } else { None };
        let structures = r.u8()?;
        let n = r.u8()? as usize;
        let city = String::from_utf8_lossy(r.take(n.min(CITY_MAX))?).into_owned();
        Ok(Hello { client_salt, version, ground, structures, city, token, spawn, resume, server_salt, cookie })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Challenge {
    pub client_salt: u64,
    pub server_salt: u64,
    pub cookie: u64,
}

impl Challenge {
    pub fn write(&self, out: &mut Vec<u8>) {
        begin(Kind::Challenge, out);
        out.put_u64(self.client_salt);
        out.put_u64(self.server_salt);
        out.put_u64(self.cookie);
    }
    pub fn read(r: &mut ByteReader) -> Result<Self, Truncated> {
        Ok(Challenge { client_salt: r.u64()?, server_salt: r.u64()?, cookie: r.u64()? })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Accept {
    pub connection: u64,
    pub player_id: u32,
    pub resume_key: u64,
    pub tick_hz: u8,
    pub snapshot_hz: u8,
    pub server_tick: u32,
    /// The input sequence the player's state was taken after (the next input is this + 1).
    pub input_seq: u32,
    /// The player's whole state (`wire::write_player_state`) and where its cars were spawned.
    pub state: Vec<u8>,
    pub car_spawns: Vec<[f32; 3]>,
    pub resumed: bool,
}

impl Accept {
    pub fn write(&self, out: &mut Vec<u8>) {
        begin(Kind::Accept, out);
        out.put_u64(self.connection);
        out.put_u32(self.player_id);
        out.put_u64(self.resume_key);
        out.put_u8(self.tick_hz);
        out.put_u8(self.snapshot_hz);
        out.put_u32(self.server_tick);
        out.put_u32(self.input_seq);
        out.put_u8(self.resumed as u8);
        out.put_u8(self.car_spawns.len() as u8);
        for c in &self.car_spawns {
            out.put_f32(c[0]);
            out.put_f32(c[1]);
            out.put_f32(c[2]);
        }
        out.put_u16(self.state.len() as u16);
        out.extend_from_slice(&self.state);
    }
    pub fn read(r: &mut ByteReader) -> Result<Self, Truncated> {
        let connection = r.u64()?;
        let player_id = r.u32()?;
        let resume_key = r.u64()?;
        let tick_hz = r.u8()?;
        let snapshot_hz = r.u8()?;
        let server_tick = r.u32()?;
        let input_seq = r.u32()?;
        let resumed = r.u8()? != 0;
        let n = r.u8()? as usize;
        let mut car_spawns = vec![];
        for _ in 0..n {
            car_spawns.push([r.f32()?, r.f32()?, r.f32()?]);
        }
        let len = r.u16()? as usize;
        let state = r.take(len)?.to_vec();
        Ok(Accept { connection, player_id, resume_key, tick_hz, snapshot_hz, server_tick, input_seq, state, car_spawns, resumed })
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DenyReason {
    Version = 1,
    Token = 2,
    Full = 3,
    Banned = 4,
    /// the client's ground plan is not the server's.
    World = 5,
    /// the client's grade-separated roads are not the server's; the server's
    /// own `structures_code` follows the reason byte.
    Structures = 6,
    /// the client's city is not the server's; the server's own city id (a
    /// length byte and its bytes) follows the reason byte.
    City = 7,
}

pub fn write_deny(client_salt: u64, reason: DenyReason, out: &mut Vec<u8>) {
    begin(Kind::Deny, out);
    out.put_u64(client_salt);
    out.put_u8(reason as u8);
}

/// `Deny` for `DenyReason::Structures`, with the server's own `structures_code` after the reason.
pub fn write_deny_structures(client_salt: u64, own: u8, out: &mut Vec<u8>) {
    write_deny(client_salt, DenyReason::Structures, out);
    out.put_u8(own);
}

/// `Deny` for `DenyReason::City`, with the server's own city id after the reason.
pub fn write_deny_city(client_salt: u64, own: &str, out: &mut Vec<u8>) {
    write_deny(client_salt, DenyReason::City, out);
    let own = &own.as_bytes()[..own.len().min(CITY_MAX)];
    out.put_u8(own.len() as u8);
    out.extend_from_slice(own);
}

/// The city id after a `DenyReason::City` reason byte (`write_deny_city`).
pub fn read_deny_city(r: &mut ByteReader) -> Option<String> {
    let n = r.u8().ok()? as usize;
    Some(String::from_utf8_lossy(r.take(n.min(CITY_MAX)).ok()?).into_owned())
}

/// Connected packet prefix: magic, kind, connection id.
pub fn begin_connected(kind: Kind, connection: u64, out: &mut Vec<u8>) {
    begin(kind, out);
    out.put_u64(connection);
}

/// Reliable-channel messages (application level).
pub mod msg {
    /// Server to client: u32 player id, then the display name (UTF-8). Sent
    /// for every player already in when a client joins, and to everyone
    /// when one joins.
    pub const PLAYER_JOINED: u8 = 1;
    /// Server to client: u32 player id.
    pub const PLAYER_LEFT: u8 = 2;
    pub const NOTICE: u8 = 3;
    /// Client to server: u8 `presence::Emote` (0 ends one).
    pub const EMOTE: u8 = 4;
    /// Client to server: u16 index into `presence::viewpoints()`.
    pub const TRAVEL: u8 = 5;
    /// Server to client: u16 viewpoint, u8 `TravelResult`, then f32 x, z,
    /// yaw of the arrival and u32 the server tick it lands on.
    pub const TRAVEL_REPLY: u8 = 6;
}

/// The server's answer to a fast-travel request.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TravelResult {
    Accepted = 0,
    /// No such viewpoint.
    Unknown = 1,
    /// Not on foot (get out of the car first).
    Driving = 2,
    /// Too soon after the last one.
    Cooldown = 3,
    /// One already under way (or a landmark lift ride).
    Busy = 4,
}

impl TravelResult {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => TravelResult::Accepted,
            2 => TravelResult::Driving,
            3 => TravelResult::Cooldown,
            4 => TravelResult::Busy,
            _ => TravelResult::Unknown,
        }
    }
}

/// A decoded fast-travel reply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TravelReply {
    pub viewpoint: u16,
    pub result: TravelResult,
    pub arrival: [f32; 3],
    pub tick: u32,
}

impl TravelReply {
    pub fn write(&self) -> Vec<u8> {
        let mut m = vec![msg::TRAVEL_REPLY];
        m.put_u16(self.viewpoint);
        m.put_u8(self.result as u8);
        for v in self.arrival {
            m.put_f32(v);
        }
        m.put_u32(self.tick);
        m
    }

    /// From a reliable message (its first byte `msg::TRAVEL_REPLY`).
    pub fn read(m: &[u8]) -> Option<Self> {
        if m.first() != Some(&msg::TRAVEL_REPLY) {
            return None;
        }
        let mut r = ByteReader::new(&m[1..]);
        Some(TravelReply { viewpoint: r.u16().ok()?, result: TravelResult::from_u8(r.u8().ok()?), arrival: [r.f32().ok()?, r.f32().ok()?, r.f32().ok()?], tick: r.u32().ok()? })
    }
}

/// A roster message: (player id, name) for `PLAYER_JOINED`, (id, "") for `PLAYER_LEFT`.
pub fn read_roster(m: &[u8]) -> Option<(bool, u32, String)> {
    let (&k, rest) = m.split_first()?;
    if (k != msg::PLAYER_JOINED && k != msg::PLAYER_LEFT) || rest.len() < 4 {
        return None;
    }
    let id = u32::from_le_bytes(rest[..4].try_into().ok()?);
    Some((k == msg::PLAYER_JOINED, id, String::from_utf8_lossy(&rest[4..]).chars().take(32).collect()))
}

pub fn roster_joined(id: u32, name: &str) -> Vec<u8> {
    let mut m = vec![msg::PLAYER_JOINED];
    m.put_u32(id);
    m.extend_from_slice(name.as_bytes());
    m
}

pub fn roster_left(id: u32) -> Vec<u8> {
    let mut m = vec![msg::PLAYER_LEFT];
    m.put_u32(id);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use eo_structures::StructureOptions;

    fn hello(structures: u8) -> Hello {
        Hello {
            client_salt: 0x1234_5678_9abc_def0,
            version: PROTOCOL_VERSION,
            ground: 1_250_000,
            structures,
            city: String::new(),
            token: b"dev:test".to_vec(),
            spawn: Some(SpawnHint { x: 1.5, z: -2.5, yaw: 0.25, driving: true }),
            resume: Some(Resume { player_id: 7, key: 99 }),
            server_salt: 11,
            cookie: 22,
        }
    }

    #[test]
    fn structures_codes() {
        assert_eq!(structures_code(None), 0);
        assert_eq!(structures_code(Some(StructureOptions { tunnels: false })), STRUCTURES_ON);
        assert_eq!(structures_code(Some(StructureOptions { tunnels: true })), STRUCTURES_ON | STRUCTURES_TUNNELS);
        assert_eq!(structures_switches(0), "no --structures");
        assert_eq!(structures_switches(3), "--structures --tunnels");
    }

    #[test]
    fn hello_carries_structures_in_what_was_padding() {
        for kind in [Kind::Request, Kind::Response] {
            for code in [0, STRUCTURES_ON, STRUCTURES_ON | STRUCTURES_TUNNELS] {
                let h = hello(code);
                let mut out = vec![];
                h.write(kind, &mut out);
                assert_eq!(out.len(), REQUEST_PAD);
                let (k, mut r) = peek(&out).unwrap();
                assert_eq!(k, kind);
                let back = Hello::read(kind, &mut r).unwrap();
                let want = if kind == Kind::Response { h.clone() } else { Hello { server_salt: 0, cookie: 0, ..h.clone() } };
                assert_eq!(back, want);
            }
            // The setting is one byte where the padding began: the datagram with
            // it cleared is exactly the one without structures, which is the
            // datagram written before the field existed (resume, then zeros),
            // and reads as "none".
            let (mut on, mut off) = (vec![], vec![]);
            hello(STRUCTURES_ON | STRUCTURES_TUNNELS).write(kind, &mut on);
            hello(0).write(kind, &mut off);
            let at = on.iter().rposition(|&b| b != 0).unwrap();
            assert_eq!(on[at], STRUCTURES_ON | STRUCTURES_TUNNELS);
            assert!(off[at..].iter().all(|&b| b == 0));
            on[at] = 0;
            assert_eq!(on, off);
            let (_, mut r) = peek(&off).unwrap();
            assert_eq!(Hello::read(kind, &mut r).unwrap().structures, 0);
        }
    }

    /// Protocol 5: the city id rides after the structures byte, in what was
    /// padding; a datagram without it reads as no city, which no server runs.
    #[test]
    fn hello_carries_the_city_after_structures() {
        assert_eq!(PROTOCOL_VERSION, 5);
        assert_eq!(city_code(), "sf", "this test process runs the default city");
        for kind in [Kind::Request, Kind::Response] {
            for city in ["sf", "testville", "a-city-id-of-thirty-two-letters-"] {
                assert!(city.len() <= CITY_MAX);
                let h = Hello { city: city.to_string(), ..hello(STRUCTURES_ON) };
                let mut out = vec![];
                h.write(kind, &mut out);
                assert_eq!(out.len(), REQUEST_PAD);
                let (k, mut r) = peek(&out).unwrap();
                assert_eq!(k, kind);
                let back = Hello::read(kind, &mut r).unwrap();
                assert_eq!(back.city, city);
                let want = if kind == Kind::Response { h.clone() } else { Hello { server_salt: 0, cookie: 0, ..h.clone() } };
                assert_eq!(back, want);
                // the id's bytes are the datagram's last: nothing else moved.
                let at = out.iter().rposition(|&b| b != 0).unwrap();
                assert_eq!(&out[at + 1 - city.len()..=at], city.as_bytes());
                assert_eq!(out[at - city.len()] as usize, city.len());
                assert_eq!(out[at - city.len() - 1], STRUCTURES_ON);
            }
            let mut out = vec![];
            hello(0).write(kind, &mut out);
            let (_, mut r) = peek(&out).unwrap();
            assert_eq!(Hello::read(kind, &mut r).unwrap().city, "");
        }
    }

    #[test]
    fn a_city_denial_names_the_servers_own() {
        let mut out = vec![];
        write_deny_city(42, "sf", &mut out);
        let (k, mut r) = peek(&out).unwrap();
        assert_eq!(k, Kind::Deny);
        assert_eq!((r.u64().unwrap(), r.u8().unwrap()), (42, DenyReason::City as u8));
        assert_eq!(read_deny_city(&mut r).as_deref(), Some("sf"));
        // a denial cut short names none.
        let mut out = vec![];
        write_deny(42, DenyReason::City, &mut out);
        let (_, mut r) = peek(&out).unwrap();
        let _ = (r.u64(), r.u8());
        assert_eq!(read_deny_city(&mut r), None);
    }

    #[test]
    fn a_structures_denial_names_the_servers_own() {
        let mut out = vec![];
        write_deny_structures(42, STRUCTURES_ON, &mut out);
        let (k, mut r) = peek(&out).unwrap();
        assert_eq!(k, Kind::Deny);
        assert_eq!((r.u64().unwrap(), r.u8().unwrap(), r.u8().unwrap()), (42, DenyReason::Structures as u8, STRUCTURES_ON));
    }
}
