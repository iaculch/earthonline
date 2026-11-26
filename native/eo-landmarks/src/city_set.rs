//! A city's landmark set built from its own data file
//! (`eo_data::CityId::landmarks_file`, `public/data/<id>/<id>-landmarks.json.gz`,
//! written by `scripts/world-data/build-landmarks.py` from the city's
//! cleared data) instead of the compiled set of a city with
//! `Pack::Landmarks`.
//!
//! It is opt-in (`eo_landmarks::features::city_landmarks_in`:
//! `--city-landmarks` or `EO_CITY_LANDMARKS=1`, off by default) and each
//! part has its own switch (`features::CityFeature`). `LandmarkSet::build_with`
//! and `set::claimed_records_with` come here only for a city without the
//! pack, with a landmarks file and with the opt-in on, so a city with the
//! pack never reaches this file.
//!
//! What is built here: the harbour bridge (`arch_bridge.rs`), from the
//! file's `bridge` alone, with its deck as a floor of the collision world
//! ([`deck_floor`]) unless the file holds the deck: Sydney's file holds
//! its deck and its arch (`bridge.held`, [`Bridge::deck_held`]), so only
//! its pylons are built, walls of the collision world ([`guards`]), and
//! eo-structures leaves its carried carriageways out ([`bridge_deck_built`]);
//! and the Opera House (`shells.rs`), from the file's
//! `operaHouse` alone, drawn in place of its building record's kit block
//! ([`claimed_records`]) and leaving the collision world as it was (the
//! record's prism stays, an invisible volume round the drawn podium and
//! shells). The viaducts are eo-structures' (the city's structures file;
//! `eo_structures::contract`), which reads the bridge's carried ways and
//! deck table from here. The quay edge (`quay.rs`), from the file's `quay`
//! alone: its piers as decks, in the collision world as floors and walls
//! ([`quay_parts`]); its wall along the shore edges is held out, none of it
//! built (`quay::WALL_HELD`).
//!
//! Every figure of a landmark itself is a figure of the file, a value of
//! the street-standards table read through `eo_data::CaStandards`, or the
//! ground the caller hands in. Typed here, as named constants a test
//! lists (`tests/city_bridge_source.rs`: no float literal, no integer but
//! none, one, a pair or three outside those constants): `CM_A_METRE`, the
//! centimetre within which the file's ground samples must agree with the
//! ground, and `MS_A_SECOND`, a unit. `arch_bridge.rs` lists its own.

use crate::LandmarkSet;
use crate::features::{self, CityFeature};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::io::Read;

/// The version of the landmarks file this reader takes.
pub const VERSION: &str = "eo-city-landmarks-v1";
/// TYPED RULE. The file's ground samples must agree with the ground to a
/// centimetre, the precision they are written to ([`CityLandmarks::datum_shift`]).
#[allow(clippy::unnecessary_cast)]
const CM_A_METRE: f64 = 100 as f64;
/// A unit: milliseconds in a second (the build time).
#[allow(clippy::unnecessary_cast)]
const MS_A_SECOND: f64 = 1000 as f64;

/// A city's landmarks file. Its heights are metres above the elevation
/// grid's datum, not the game's y ([`CityLandmarks::datum_shift`]).
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CityLandmarks {
    pub version: String,
    pub city: String,
    /// Every point whose ground height feeds a figure of the file.
    pub grid_samples: GridSamples,
    pub bridge: Option<Bridge>,
    /// The Opera House's podium and shell rings (`shells.rs`).
    #[serde(default)]
    pub opera_house: Option<OperaHouse>,
    /// The quay's shore edges and piers (`quay.rs`).
    #[serde(default)]
    pub quay: Option<Quay>,
    /// Not read yet (the viaducts' clearance floor).
    #[serde(default)]
    pub station_floor: serde_json::Value,
}

/// `[x, z, metres above the grid's datum]`, the elevation grid sampled at the written point.
#[derive(Deserialize, Debug, Clone)]
pub struct GridSamples {
    pub points: Vec<[f64; 3]>,
}

/// The file's `bridge`: an arch bridge between two pylons. Its heights are
/// metres above the elevation grid's datum as read, and the game's y after
/// [`Bridge::lifted`].
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Bridge {
    pub name: String,
    pub axis: Axis,
    pub outlines: Vec<Outline>,
    pub pylons: Pylons,
    pub carried: Vec<Carried>,
    pub deck: Deck,
    pub arch: Arch,
    pub approach_piers: ApproachPiers,
    /// What the builder holds (the file's `bridge.held`): a held part is
    /// built by no engine part ([`Bridge::deck_held`], [`Bridge::arch_held`]).
    #[serde(default)]
    pub held: Held,
}

/// The file's `bridge.held`: each part the builder holds, with the rules
/// file's words. A part not named is built.
#[derive(Deserialize, Debug, Clone, Default)]
pub struct Held {
    #[serde(default)]
    pub deck: Option<HeldPart>,
    #[serde(default)]
    pub arch: Option<HeldPart>,
}

/// One held part: the rule's words (the figures beside them are the NOTICE's).
#[derive(Deserialize, Debug, Clone)]
pub struct HeldPart {
    pub rule: String,
}

impl Bridge {
    /// The deck is held: no deck top, soffit, side, fill, barrier, line or
    /// approach pier is drawn or collided, its carried carriageways are not
    /// among the structures, and the pylon bases stand on their whole
    /// mapped rings.
    pub fn deck_held(&self) -> bool {
        self.held.deck.is_some()
    }
    /// The arch is held: no chord and no panel member is drawn.
    pub fn arch_held(&self) -> bool {
        self.held.arch.is_some()
    }
}

/// Stations along the axis are metres from `origin` along `direction`.
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Axis {
    pub origin: [f64; 2],
    pub direction: [f64; 2],
    pub pylon_lines: [f64; 2],
}

#[derive(Deserialize, Debug, Clone)]
pub struct Outline {
    pub id: String,
    pub role: String,
    /// Flat `[x, z, ...]`.
    pub ring: Vec<f64>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Pylons {
    pub towers: Vec<Tower>,
    pub bases: Vec<Base>,
    pub parts_accounted: usize,
}

/// A tower part: a prism on `ring` from `bottom` to `top`.
#[derive(Deserialize, Debug, Clone)]
pub struct Tower {
    pub id: String,
    pub of: String,
    pub ring: Vec<f64>,
    pub bottom: f64,
    pub top: f64,
}

/// A base part: the mapped ring less the corridor of what the bridge carries.
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Base {
    pub id: String,
    pub of: String,
    pub rings: Vec<Vec<f64>>,
    pub mapped_ring: Vec<f64>,
    pub corridor: Corridor,
    pub bottom: f64,
    pub top: f64,
}

/// Offsets across the axis, metres.
#[derive(Deserialize, Debug, Clone, Copy)]
pub struct Corridor {
    pub from: f64,
    pub to: f64,
}

/// A way the bridge carries.
#[derive(Deserialize, Debug, Clone)]
pub struct Carried {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub lanes: Option<u32>,
    pub width: f64,
    pub polylines: Vec<Vec<f64>>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Deck {
    pub barrier: Barrier,
    /// Flat `[x, z, ...]`; `stations` are metres along it.
    pub centreline: Vec<f64>,
    pub depth: Depth,
    pub road_lift: f64,
    pub stations: Vec<f64>,
    pub top: Vec<f64>,
    /// Stretches (stations) with no soffit and no pier in the file.
    pub surface_strip: Vec<[f64; 2]>,
    pub touch_down: Vec<TouchDown>,
    pub length_m: f64,
    pub profile_ways: Vec<String>,
    pub over_the_grade_limit: bool,
    /// How far the deck's lines lie over its top: the engine's own
    /// `markingLift`, read by the builder from the street options.
    pub paint_lift: f64,
    /// The drawn streets the deck's centreline crosses. The file's profile
    /// gives each its `clearance` at the crossing point only, not over the
    /// street's width under the deck's width (`eo-net`'s
    /// `tests/city_bridge_not_met_sydney_process.rs` measures that).
    #[serde(default)]
    pub crossings: Vec<Crossing>,
}

/// One drawn street under the deck, where the deck's centreline crosses it.
#[derive(Deserialize, Debug, Clone)]
pub struct Crossing {
    pub at: [f64; 2],
    /// Station along the deck's centreline.
    pub s: f64,
    /// Metres the file's profile leaves between the street and the soffit at `at`.
    pub clearance: f64,
    pub street: String,
    pub segment: String,
}

#[derive(Deserialize, Debug, Clone, Copy)]
pub struct Barrier {
    pub height: f64,
    pub width: f64,
}

#[derive(Deserialize, Debug, Clone, Copy)]
pub struct Depth {
    pub value: f64,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TouchDown {
    pub at: [f64; 2],
    pub deck_top: f64,
    pub ground: f64,
    pub end: String,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Arch {
    /// Three `[axis station, height]` points each: a parabola through them.
    pub top_chord: Vec<[f64; 2]>,
    pub lower_chord: Vec<[f64; 2]>,
    pub member_width: f64,
    pub panel_points: Vec<PanelPoint>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PanelPoint {
    pub at: [f64; 2],
    /// Axis station.
    pub s: f64,
    pub chord: f64,
    pub deck_top: f64,
    /// `hanger` (the chord above the deck) or `post` (below it).
    pub member: String,
}

#[derive(Deserialize, Debug, Clone)]
pub struct ApproachPiers {
    pub piers: Vec<Pier>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Pier {
    pub at: [f64; 2],
    /// Station along the deck's centreline.
    pub s: f64,
    pub deck_top: f64,
    pub ground: f64,
}

/// The file's `operaHouse`: a podium over a building record's outline and
/// the record's part rings, each with the rise and base its roof:shape
/// rule gives or the reason the builder left it out. Its heights are
/// metres above the elevation grid's datum as read, and the game's y after
/// [`OperaHouse::lifted`].
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OperaHouse {
    pub name: String,
    /// The building record of the city file the podium and shells stand for (the kit block it replaces).
    pub record: String,
    /// The record's outline, flat `[x, z, ...]`.
    pub outline: Vec<f64>,
    pub podium: Podium,
    pub rings: Vec<ShellRing>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Podium {
    /// Ground at the outline's centroid (None: off the grid).
    #[serde(default)]
    pub ground: Option<f64>,
    /// The podium's top (None: no level tag, and no ring is drawn).
    #[serde(default)]
    pub top: Option<f64>,
}

/// One part ring of the record.
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ShellRing {
    pub id: String,
    pub element: String,
    /// The part's roof:shape tag (`round`, `spherical`, `circular`), None when untagged.
    #[serde(default)]
    pub roof_shape: Option<String>,
    /// The part's layer tag: its tier.
    #[serde(default)]
    pub layer: Option<i64>,
    /// Rings that share a vertex are one group.
    pub group: u32,
    /// Flat `[x, z, ...]`.
    pub ring: Vec<f64>,
    /// Where the ring's surface starts (the podium top or the top of the tier below).
    #[serde(default)]
    pub base: Option<f64>,
    /// How far the ring's surface rises above `base` (its roof:shape rule).
    #[serde(default)]
    pub rise: Option<f64>,
    #[serde(default)]
    pub top: Option<f64>,
    /// Why the builder wrote no rise (then `base`, `rise` and `top` are None).
    #[serde(default)]
    pub left_out: Option<String>,
}

impl OperaHouse {
    /// The Opera House with every height raised by `dy`.
    pub fn lifted(&self, dy: f64) -> OperaHouse {
        let mut o = self.clone();
        for y in [&mut o.podium.ground, &mut o.podium.top].into_iter().flatten() {
            *y += dy;
        }
        for r in &mut o.rings {
            for y in [&mut r.base, &mut r.top].into_iter().flatten() {
                *y += dy;
            }
        }
        o
    }
}

/// The file's `quay`: the shore edges of the city file's boundary rings
/// inside a typed box and the pier outlines there. Its heights are metres
/// above the elevation grid's datum as read, and the game's y after
/// [`Quay::lifted`].
#[derive(Deserialize, Debug, Clone)]
pub struct Quay {
    #[serde(rename = "box")]
    pub r#box: QuayBox,
    pub edges: Vec<QuayEdge>,
    pub piers: Vec<QuayPier>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct QuayBox {
    pub name: String,
    pub min_x: f64,
    pub min_z: f64,
    pub max_x: f64,
    pub max_z: f64,
    /// When the box was typed (it is a typed selection, not a survey).
    pub typed: String,
}

/// The figures of a quay edge point: x, z, crest, foot.
pub const QUAY_POINT: usize = 4;

/// One run of a boundary ring's shore edge inside the box.
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct QuayEdge {
    pub boundary_ring: usize,
    /// `[x, z, crest, foot]`: the land cell's ground and the water cell's seabed beside the point.
    pub points: Vec<[f64; QUAY_POINT]>,
    pub length_m: f64,
}

/// One pier of the city's pier file inside the box.
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct QuayPier {
    pub osm: String,
    /// An outline (true) or a pier line.
    pub area: bool,
    /// Flat `[x, z, ...]`.
    pub points: Vec<f64>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub tag: String,
    /// The extract's floating tag (None: untagged, or not matched to an element of the extract).
    #[serde(default)]
    pub floating: Option<bool>,
    /// The crest of the shore edge the pier touches (None: it touches none).
    #[serde(default)]
    pub deck: Option<f64>,
    #[serde(default)]
    pub left_out: Option<String>,
}

impl Quay {
    /// The quay with every height raised by `dy`.
    pub fn lifted(&self, dy: f64) -> Quay {
        let mut q = self.clone();
        for e in &mut q.edges {
            for p in &mut e.points {
                p[2] += dy;
                p[3] += dy;
            }
        }
        for p in &mut q.piers {
            if let Some(d) = &mut p.deck {
                *d += dy;
            }
        }
        q
    }
}

/// The city's landmarks file, read and checked for its version.
pub fn load(paths: &eo_data::DataPaths) -> Result<CityLandmarks> {
    let kind = paths.city.landmarks_file().with_context(|| format!("city {} names no landmarks file", paths.city))?;
    let path = paths.city_file(kind);
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    let mut text = String::new();
    flate2::read::GzDecoder::new(bytes.as_slice()).read_to_string(&mut text).with_context(|| format!("{}: not gzip", path.display()))?;
    let file: CityLandmarks = serde_json::from_str(&text).with_context(|| format!("{}: not a landmarks file", path.display()))?;
    if file.version != VERSION {
        bail!("{}: version {} (this build reads {VERSION})", path.display(), file.version);
    }
    if file.city != paths.city.as_str() {
        bail!("{}: written for city {}", path.display(), file.city);
    }
    Ok(file)
}

impl CityLandmarks {
    /// What turns a height of the file (metres above the grid's datum) into
    /// the game's y on the ground `height_at`: that ground at the file's own
    /// sample points less the heights listed for them. The file is built on
    /// one grid; on any other ground (another grid, other heights) the
    /// samples disagree by more than a centimetre and this is an error, not
    /// a bridge standing on the wrong ground.
    pub fn datum_shift(&self, height_at: &dyn Fn(f64, f64) -> Option<f64>) -> Result<f64> {
        let mut shift: Option<f64> = None;
        for p in &self.grid_samples.points {
            let Some(g) = height_at(p[0], p[1]) else { bail!("the landmarks file's sample point ({}, {}) is off the ground it is built on", p[0], p[1]) };
            let d = g - p[2];
            let first = *shift.get_or_insert(d);
            if (d - first).abs() * CM_A_METRE > f64::from(1u8) {
                bail!("the ground at ({}, {}) is {d:.3} m over the landmarks file's sample, {first:.3} m at its first: not the grid the file was built on", p[0], p[1]);
            }
        }
        shift.context("the landmarks file lists no ground sample")
    }

    /// The file's bridge in the game's y on the ground `height_at` ([`CityLandmarks::datum_shift`]).
    pub fn bridge_on(&self, height_at: &dyn Fn(f64, f64) -> Option<f64>) -> Result<Option<Bridge>> {
        let Some(b) = &self.bridge else { return Ok(None) };
        Ok(Some(b.lifted(self.datum_shift(height_at)?)))
    }
}

impl CityLandmarks {
    /// The file's Opera House in the game's y on the ground `height_at` ([`CityLandmarks::datum_shift`]).
    pub fn opera_house_on(&self, height_at: &dyn Fn(f64, f64) -> Option<f64>) -> Result<Option<OperaHouse>> {
        let Some(o) = &self.opera_house else { return Ok(None) };
        Ok(Some(o.lifted(self.datum_shift(height_at)?)))
    }
}

impl CityLandmarks {
    /// The file's quay in the game's y on the ground `height_at` ([`CityLandmarks::datum_shift`]).
    pub fn quay_on(&self, height_at: &dyn Fn(f64, f64) -> Option<f64>) -> Result<Option<Quay>> {
        let Some(q) = &self.quay else { return Ok(None) };
        Ok(Some(q.lifted(self.datum_shift(height_at)?)))
    }
}

/// The elevation grid's cell (metres): the quay's pieces are read one cell to either side.
pub fn grid_cell(paths: &eo_data::DataPaths) -> Result<f64> {
    Ok(eo_data::ElevationGrid::load(paths)?.meta.cell_size)
}

impl Bridge {
    /// The bridge with every height raised by `dy`.
    pub fn lifted(&self, dy: f64) -> Bridge {
        let mut b = self.clone();
        for t in &mut b.pylons.towers {
            t.bottom += dy;
            t.top += dy;
        }
        for x in &mut b.pylons.bases {
            x.bottom += dy;
            x.top += dy;
        }
        for y in &mut b.deck.top {
            *y += dy;
        }
        for t in &mut b.deck.touch_down {
            t.deck_top += dy;
            t.ground += dy;
        }
        for p in b.arch.top_chord.iter_mut().chain(&mut b.arch.lower_chord) {
            p[1] += dy;
        }
        for p in &mut b.arch.panel_points {
            p.chord += dy;
            p.deck_top += dy;
        }
        for p in &mut b.approach_piers.piers {
            p.deck_top += dy;
            p.ground += dy;
        }
        b
    }
}

/// The table values the bridge reads beside the file's own figures.
#[derive(Clone, Copy, Debug)]
pub struct BridgeStandards {
    /// The deck's lines ('line-width-state-highway', 'broken-line-pattern-ge45mph').
    pub deck: crate::suspension::DeckStandards,
    /// 'travel-lane-width-state-highway-min': the spacing of the deck's
    /// cross-sections and of the chords' segments (one lane).
    pub lane_w: f64,
}

impl BridgeStandards {
    pub fn load(ca: &eo_data::CaStandards) -> Result<Self> {
        Ok(Self { deck: crate::suspension::DeckStandards::load(ca)?, lane_w: ca.metric("travel-lane-width-state-highway-min")? })
    }
}

/// The city's set: its harbour bridge (`--no-harbour-bridge` leaves it
/// out), its Opera House (`--no-opera-house` leaves it out) and its quay
/// edge (`--no-quay-edge` leaves it out), on the ground `height_at`. One
/// line each says what was built.
pub fn build(paths: &eo_data::DataPaths, height_at: &(dyn Fn(f64, f64) -> Option<f64> + Sync), ca: &eo_data::CaStandards) -> Result<LandmarkSet> {
    let mut set = LandmarkSet::default();
    let bridge_on = features::city_feature_in(&paths.city, CityFeature::HarbourBridge);
    let opera_on = features::city_feature_in(&paths.city, CityFeature::OperaHouse);
    let quay_on = features::city_feature_in(&paths.city, CityFeature::QuayEdge);
    if !bridge_on && !opera_on && !quay_on {
        return Ok(set);
    }
    let t0 = std::time::Instant::now();
    let file = load(paths)?;
    if bridge_on {
        match file.bridge_on(height_at)? {
            None => eprintln!("landmarks: {} has no bridge in its landmarks file: none built", paths.city),
            Some(bridge) => {
                let std = BridgeStandards::load(ca)?;
                let (landmark, report) = crate::arch_bridge::landmark(&bridge, height_at, &std)?;
                eprintln!("landmarks: {}: {}", bridge.name, report.line());
                set.landmarks.push(landmark);
            }
        }
    }
    if opera_on {
        match file.opera_house_on(height_at)? {
            None => eprintln!("landmarks: {} has no Opera House in its landmarks file: none built", paths.city),
            Some(opera) => {
                let std = crate::shells::ShellStandards::load(ca)?;
                let (landmark, report) = crate::shells::landmark(&opera, height_at, &std)?;
                eprintln!("landmarks: {}: {}", opera.name, report.line());
                set.landmarks.push(landmark);
            }
        }
    }
    if quay_on {
        match file.quay_on(height_at)? {
            None => eprintln!("landmarks: {} has no quay in its landmarks file: none built", paths.city),
            Some(quay) => {
                let std = crate::quay::QuayStandards::load(ca)?;
                let (landmark, report) = crate::quay::landmark(&quay, height_at, grid_cell(paths)?, &std)?;
                eprintln!("landmarks: {}: {}", quay.r#box.name, report.line());
                set.landmarks.push(landmark);
            }
        }
    }
    set.build_ms = t0.elapsed().as_secs_f64() * MS_A_SECOND;
    Ok(set)
}

/// What the city's set adds to the collision world beside its decks: the
/// bridge's pylon towers and bases as walls, by part name. Empty with the
/// bridge off. The same on a server and every client: it is the file and
/// the elevation grid alone.
pub fn guards(paths: &eo_data::DataPaths, height_at: &dyn Fn(f64, f64) -> Option<f64>) -> Result<Vec<crate::arch_bridge::Guard>> {
    if !features::city_feature_in(&paths.city, CityFeature::HarbourBridge) {
        return Ok(vec![]);
    }
    Ok(load(paths)?.bridge_on(height_at)?.map(|b| crate::arch_bridge::guards(&b, height_at)).unwrap_or_default())
}

/// The bridge's deck as the collision world takes it
/// (`arch_bridge::floor`: the deck top as drawn to stand, walk and drive
/// on; its barriers, sides, soffit, fill and piers as solids). None with
/// the bridge off, for a file without a bridge, or while the file holds
/// the deck ([`Bridge::deck_held`]). The same on a server and
/// every client: it is the file, the table and the elevation grid alone.
pub fn deck_floor(paths: &eo_data::DataPaths, height_at: &dyn Fn(f64, f64) -> Option<f64>, ca: &eo_data::CaStandards) -> Result<Option<crate::arch_bridge::Floor>> {
    if !features::city_feature_in(&paths.city, CityFeature::HarbourBridge) {
        return Ok(None);
    }
    let Some(bridge) = load(paths)?.bridge_on(height_at)? else { return Ok(None) };
    crate::arch_bridge::floor(&bridge, height_at, &BridgeStandards::load(ca)?)
}

/// Whether this process builds the city's landmark bridge's deck: the
/// bridge on (`CityFeature::HarbourBridge` behind the opt-in) and its
/// landmarks file holding a bridge whose deck the builder does not hold
/// ([`Bridge::deck_held`]). eo-structures takes the bridge's carried
/// carriageways only then; with the deck held they are left out as with
/// the bridge off. Read once a process (the process's city is fixed); a
/// file that cannot be read builds no deck and says so.
pub fn bridge_deck_built() -> bool {
    if !features::city_feature(CityFeature::HarbourBridge) {
        return false;
    }
    static HELD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let held = *HELD.get_or_init(|| match eo_data::DataPaths::discover().and_then(|p| load(&p)) {
        Ok(file) => file.bridge.as_ref().is_none_or(Bridge::deck_held),
        Err(e) => {
            eprintln!("warning: the city's landmarks file not read for its bridge deck ({e:#}); no deck built");
            true
        }
    });
    !held
}

/// The quay edge as the collision world takes it (`quay::floor`: each
/// pier's top a floor, its sides walls; nothing of the held wall,
/// `quay::WALL_HELD`). The table must still hold the kerb entry the held
/// wall's lip names (`QuayStandards`). Empty
/// with the quay edge off or for a file without a quay. The same on a
/// server and every client: it is the file, the table and the elevation
/// grid (`height_at` and its `cell`) alone.
pub fn quay_parts(paths: &eo_data::DataPaths, height_at: &dyn Fn(f64, f64) -> Option<f64>, cell: f64, ca: &eo_data::CaStandards) -> Result<Vec<crate::quay::Part>> {
    if !features::city_feature_in(&paths.city, CityFeature::QuayEdge) {
        return Ok(vec![]);
    }
    let Some(quay) = load(paths)?.quay_on(height_at)? else { return Ok(vec![]) };
    crate::quay::QuayStandards::load(ca)?;
    Ok(crate::quay::floor(&quay, height_at, cell))
}

/// The building records the city's set draws in place of their kit block,
/// by record id, for this process's city: the Opera House's record
/// (the file's `operaHouse.record`) while the Opera House is on
/// (`features::city_feature`: the opt-in, `--no-opera-house` not given,
/// the landmarks not turned off) and the file gives its podium a top;
/// else none. The bridge's pylon outlines are not building records of the
/// city file (`nonBuildingOutlines`), so the bridge takes no record. A
/// file that cannot be read claims nothing and says so: the kit block
/// then stays.
pub fn claimed_records() -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    if !features::city_feature(CityFeature::OperaHouse) {
        return out;
    }
    match eo_data::DataPaths::discover().and_then(|p| load(&p)) {
        Ok(file) => {
            if let Some(o) = file.opera_house.filter(|o| o.podium.top.is_some()) {
                out.insert(o.record);
            }
        }
        Err(e) => eprintln!("warning: the city's landmarks file not read for its claims ({e:#}); no record claimed"),
    }
    out
}
