//! Decks of a city's own structures file that are solved and then read
//! wrong, and so are not built (`contract::CityStructures`; Sydney under
//! `--city-landmarks`).
//!
//! The solve sets a deck over what its centreline crosses. A city file's
//! ways were kept by a builder that never saw the solved deck, and the
//! solved deck is wider than its centreline: once the street is joined, a
//! deck can stand low over a drawn carriageway beside its line, hold one in
//! its body, lie under one, or pass through a building. Such a deck is
//! wrong wherever it is drawn, collided or driven, so it is held: not
//! built, not levelled for traffic, counted by its reason
//! (`Status::CityHeld`, `Census::held_by_reason`, the one line of
//! `StructureWorld::city_line`).
//!
//! The readings, of every built deck chain (`ChainKind::Deck`) against the
//! joined street and the city's buildings:
//!
//! * the deck is sampled every [`CLEAR_GRID_M`] along its line and across
//!   its roadway. A sample on a drawn carriageway is right when the deck top
//!   is flush with it (a join: within the table's kerb height +
//!   [`FLUSH_EXTRA_M`]) or the soffit is over it by the table's local
//!   vertical clearance. Otherwise the carriageway is under the soffit by
//!   less ([`CityHold::LowOverStreet`]), between soffit and top
//!   ([`CityHold::StreetInDeck`]) or over the top
//!   ([`CityHold::UnderStreet`]);
//! * the deck is sampled every [`BUILDING_GRID_M`] across its roadway and
//!   both edge barriers. A building of the city whose footprint holds a
//!   sample and whose top (the ground there plus its height) is over the
//!   soffit there stands in the deck ([`CityHold::Building`]). Every record
//!   is read, a record over another too, and none is excused: a station
//!   record the landmarks file names as a floor over the street has no floor
//!   level in a cleared source, so the deck through it is held like any
//!   other and its records are named.
//!
//! Holding a deck takes its joins out of the street, which can change what
//! another deck is read against. `settle` therefore runs to a fixed point:
//! solve (with the joins), read, hold what reads wrong by its street
//! segments, solve again, until a solve's built decks all read right. A
//! round holds at least one chain more or is the last, so it ends.
//!
//! San Francisco never comes here: `grow` answers false at once for a
//! process without a city structures file in use.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use eo_data::standards::CaStandards;
use eo_street::{Layer, StreetWorld};

use crate::{Chain, ChainKind, StructureWorld};

/// The decks are sampled this far apart, along and across, against the
/// street. INFERRED (a sampling step: a lane is several of them wide).
pub const CLEAR_GRID_M: f64 = 0.5;
/// And this far apart against the buildings. INFERRED (a sampling step).
pub const BUILDING_GRID_M: f64 = 1.0;
/// A deck top within the table's kerb height plus this of a carriageway is
/// flush with it (a join). INFERRED (a reading tolerance; the bar's own).
pub const FLUSH_EXTRA_M: f64 = 0.03;
/// The cell of the building lookup. INFERRED (an index cell, no dimension of anything drawn).
const BUILDING_CELL_M: f64 = 64.0;

/// Why a solved deck of a city's own structures file is not built.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CityHold {
    /// Buildings of the city stand in the deck (their record ids).
    Building { records: Vec<String> },
    /// A drawn carriageway lies in the deck's body, between soffit and top.
    StreetInDeck,
    /// A drawn carriageway lies over the deck's top.
    UnderStreet,
    /// The soffit is over a drawn carriageway by less than the table's
    /// clearance, somewhere across the deck's width (centimetres, the least).
    LowOverStreet { least_cm: i32 },
}

impl CityHold {
    /// The reason without its subject, for counting.
    pub fn code(&self) -> &'static str {
        match self {
            CityHold::Building { .. } => "a building in the deck",
            CityHold::StreetInDeck => "a drawn street in the deck",
            CityHold::UnderStreet => "under a drawn street",
            CityHold::LowOverStreet { .. } => "low over a drawn street",
        }
    }
}

impl std::fmt::Display for CityHold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CityHold::Building { records } => write!(f, "a building in the deck: {}", records.join(", ")),
            CityHold::StreetInDeck => write!(f, "a drawn street in the deck"),
            CityHold::UnderStreet => write!(f, "under a drawn street"),
            CityHold::LowOverStreet { least_cm } => write!(f, "low over a drawn street: {:.2} m, soffit to surface", f64::from(*least_cm) / 100.0),
        }
    }
}

/// What one built deck reads wrong.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub chain: u32,
    /// Samples on a drawn carriageway under the clearance, in the deck's body, over its top.
    pub street: [usize; 3],
    /// The least soffit - surface of those samples.
    pub least: f64,
    /// Building records in the deck, sorted.
    pub buildings: Vec<String>,
}

impl Reading {
    /// The reason the chain is held for: a building first, then a street in
    /// the deck, the deck under a street, the deck low over one.
    pub fn hold(&self) -> CityHold {
        if !self.buildings.is_empty() {
            CityHold::Building { records: self.buildings.clone() }
        } else if self.street[1] > 0 {
            CityHold::StreetInDeck
        } else if self.street[2] > 0 {
            CityHold::UnderStreet
        } else {
            CityHold::LowOverStreet { least_cm: (self.least * 100.0).round() as i32 }
        }
    }
}

fn carriageway_at(streets: &StreetWorld, x: f64, z: f64) -> Option<f64> {
    streets.paved_layer_at(x, z).filter(|l| *l == Layer::Carriageway).and_then(|_| streets.paved_at(x, z))
}

/// Every building whose footprint holds a point, by a grid of bounding boxes.
struct Buildings<'a> {
    city: &'a eo_data::City,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

impl<'a> Buildings<'a> {
    fn new(city: &'a eo_data::City) -> Self {
        let cell = |v: f64| (v / BUILDING_CELL_M).floor() as i32;
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, b) in city.buildings.iter().enumerate() {
            if b.ring.len() < 3 {
                continue;
            }
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for p in &b.ring {
                for k in 0..2 {
                    lo[k] = lo[k].min(f64::from(p[k]));
                    hi[k] = hi[k].max(f64::from(p[k]));
                }
            }
            for gz in cell(lo[1])..=cell(hi[1]) {
                for gx in cell(lo[0])..=cell(hi[0]) {
                    cells.entry((gx, gz)).or_default().push(i as u32);
                }
            }
        }
        Self { city, cells }
    }

    fn at(&self, x: f64, z: f64) -> impl Iterator<Item = &'a eo_data::Building> + '_ {
        let key = ((x / BUILDING_CELL_M).floor() as i32, (z / BUILDING_CELL_M).floor() as i32);
        self.cells.get(&key).into_iter().flatten().map(|&i| &self.city.buildings[i as usize]).filter(move |b| {
            // even-odd, on the ring as the file lists it.
            let mut inside = false;
            let n = b.ring.len();
            for i in 0..n {
                let (a, c) = (b.ring[i], b.ring[(i + n - 1) % n]);
                let (ax, az, cx, cz) = (f64::from(a[0]), f64::from(a[1]), f64::from(c[0]), f64::from(c[1]));
                if (az > z) != (cz > z) && x < (cx - ax) * (z - az) / (cz - az) + ax {
                    inside = !inside;
                }
            }
            inside
        })
    }
}

fn read_chain(c: &Chain, streets: &StreetWorld, buildings: &Buildings, flush: f64, clearance: f64, barrier: f64) -> Reading {
    let mut r = Reading { chain: c.id, least: f64::INFINITY, ..Default::default() };
    let len = c.length();
    // against the drawn carriageways, across the roadway.
    let n = (len / CLEAR_GRID_M).ceil().max(1.0) as usize;
    for i in 0..=n {
        let s = len * i as f64 / n as f64;
        let (f, top, half) = (c.frame(s), c.y_at(s), c.half_at(s));
        let soffit = top - c.depth_at(s);
        let m = (2.0 * half / CLEAR_GRID_M).ceil().max(1.0) as usize;
        for k in 0..=m {
            let u = -half + 2.0 * half * k as f64 / m as f64;
            let Some(sy) = carriageway_at(streets, f.x + f.nx * u, f.z + f.nz * u) else { continue };
            if (top - sy).abs() <= flush || soffit - sy >= clearance - 1e-6 {
                continue;
            }
            r.street[if sy < soffit { 0 } else if sy < top { 1 } else { 2 }] += 1;
            r.least = r.least.min(soffit - sy);
        }
    }
    // against the buildings, across the roadway and both barriers.
    let mut found: BTreeSet<&str> = BTreeSet::new();
    let n = (len / BUILDING_GRID_M).ceil().max(1.0) as usize;
    for i in 0..=n {
        let s = len * i as f64 / n as f64;
        let (f, top) = (c.frame(s), c.y_at(s));
        let half = c.half_at(s) + barrier;
        let soffit = top - c.depth_at(s);
        let m = (2.0 * half / BUILDING_GRID_M).ceil().max(1.0) as usize;
        for k in 0..=m {
            let u = -half + 2.0 * half * k as f64 / m as f64;
            let (x, z) = (f.x + f.nx * u, f.z + f.nz * u);
            let ground = streets.terrain.grid.sample(x, z).unwrap_or(f64::NEG_INFINITY);
            for b in buildings.at(x, z) {
                if ground + f64::from(b.height) > soffit {
                    found.insert(b.id.as_str());
                }
            }
        }
    }
    r.buildings = found.into_iter().map(str::to_string).collect();
    r
}

/// The built decks of `w` that read wrong against `streets` (the street
/// `w` was solved on) and the city's buildings, by chain id.
pub fn readings(w: &StructureWorld, streets: &StreetWorld, city: &eo_data::City, standards: &CaStandards) -> anyhow::Result<Vec<Reading>> {
    let flush = standards.metric("curb-height-sf-standard")? + FLUSH_EXTRA_M;
    let clearance = standards.metric("structure-vertical-clearance-local")?;
    let barrier = crate::section::Dims::read(standards)?.barrier_base;
    let buildings = Buildings::new(city);
    let mut out = vec![];
    for c in w.chains.iter().filter(|c| c.is_built() && c.kind == ChainKind::Deck && c.heights.len() == c.stations.len()) {
        let r = read_chain(c, streets, &buildings, flush, clearance, barrier);
        if r.street != [0; 3] || !r.buildings.is_empty() {
            out.push(r);
        }
    }
    Ok(out)
}

/// The street segments held so far, with why (`settle`'s state).
pub(crate) type Forced = BTreeMap<usize, CityHold>;

/// One round: read `w`'s built decks and add what reads wrong to `forced`,
/// by the street segments of its chain. True when something was added (the
/// caller solves again); false for a process with no city structures file
/// in use, and when every built deck reads right.
pub(crate) fn grow(forced: &mut Forced, w: &StructureWorld, streets: &StreetWorld, city: &eo_data::City, standards: &CaStandards) -> anyhow::Result<bool> {
    if !crate::contract::CityStructures::of_process().any() {
        return Ok(false);
    }
    let found = readings(w, streets, city, standards)?;
    for r in &found {
        let hold = r.hold();
        for p in &w.chains[r.chain as usize].pieces {
            forced.entry(p.segment).or_insert_with(|| hold.clone());
        }
    }
    Ok(!found.is_empty())
}
