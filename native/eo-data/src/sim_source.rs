//! What the world simulation (`eo-sim`) reads from `sf-city.json.gz` that the
//! renderer's `City` does not keep: every road way with its `oneway`, `lanes`
//! and `sidewalk` tags, and the surveyed traffic signal positions (`signals`,
//! `[x, z]` in the map frame). Added for the simulation core; nothing else in
//! this crate depends on it.

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::{DataPaths, RecordId, parse_json};

#[derive(Debug, Deserialize)]
struct RawSimRoad {
    id: RecordId,
    #[serde(default)]
    name: String,
    #[serde(default)]
    highway: String,
    #[serde(default)]
    oneway: serde_json::Value,
    #[serde(default)]
    lanes: Option<f64>,
    #[serde(default)]
    maxspeed: String,
    #[serde(default)]
    sidewalk: String,
    #[serde(default)]
    layer: serde_json::Value,
    #[serde(default)]
    bridge: bool,
    #[serde(default)]
    tunnel: bool,
    #[serde(default)]
    points: Vec<f64>,
}

#[derive(Debug, Deserialize)]
struct RawSimMeta {
    projection: crate::Projection,
}

#[derive(Debug, Deserialize)]
struct RawSimCity {
    meta: RawSimMeta,
    #[serde(default)]
    roads: Vec<RawSimRoad>,
    #[serde(default)]
    signals: Vec<[f64; 2]>,
}

/// Direction of travel a way permits, from its `oneway` tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Oneway {
    Both,
    /// One way along the way's point order (`oneway: true`).
    Forward,
    /// One way against it (`oneway: -1`).
    Reverse,
}

/// One road way as the simulation reads it.
#[derive(Clone, Debug)]
pub struct SimRoad {
    pub id: String,
    pub name: String,
    pub highway: String,
    pub oneway: Oneway,
    /// The `lanes` tag, if the way carries one.
    pub lanes: Option<u32>,
    pub maxspeed: String,
    /// The `sidewalk` tag (`both`, `left`, `right`, `no`, `separate`, ...; empty when untagged).
    pub sidewalk: String,
    pub bridge: bool,
    pub tunnel: bool,
    /// The OSM `layer` tag (`crate::layer_of`): 0 at grade or untagged.
    pub layer: i32,
    /// World metres (x east, z south), the file's precision.
    pub points: Vec<[f64; 2]>,
}

/// The OpenStreetMap way a road record of a city file was cut from, by the
/// record's `id`. A city builder that cuts a way at its extent keeps the way
/// id on the first piece and names each further piece `<way id>-p<n>`
/// (`scripts/world-data/eo_citydata/cityfile.py`, n from 2), so several
/// records can share one way: this is the id without that piece suffix, and
/// the id itself for a record that has none (every record of San
/// Francisco's file).
pub fn way_of_road_id(id: &str) -> &str {
    match id.rsplit_once("-p") {
        Some((way, n)) if !way.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => way,
        _ => id,
    }
}

impl SimRoad {
    /// The way this record is a piece of ([`way_of_road_id`]).
    pub fn way_id(&self) -> &str {
        way_of_road_id(&self.id)
    }
}

pub struct SimSource {
    pub roads: Vec<SimRoad>,
    /// Surveyed traffic signal positions, world metres.
    pub signals: Vec<[f64; 2]>,
}

impl SimSource {
    pub fn load(paths: &DataPaths) -> Result<Self> {
        let raw: RawSimCity = parse_json(&paths.city_file("city.json.gz"))?;
        if raw.meta.projection.axes != "x east, z south, metres" {
            bail!("{}-city.json: unexpected frame '{}'", paths.city, raw.meta.projection.axes);
        }
        let gs = crate::groundscale::scale();
        let roads = raw
            .roads
            .into_iter()
            .map(|r| SimRoad {
                id: r.id.key(),
                name: r.name,
                highway: r.highway,
                oneway: match &r.oneway {
                    serde_json::Value::Bool(true) => Oneway::Forward,
                    serde_json::Value::Number(n) if n.as_f64() == Some(-1.0) => Oneway::Reverse,
                    serde_json::Value::Number(n) if n.as_f64() == Some(1.0) => Oneway::Forward,
                    serde_json::Value::String(s) if s == "yes" || s == "true" || s == "1" => Oneway::Forward,
                    serde_json::Value::String(s) if s == "-1" => Oneway::Reverse,
                    _ => Oneway::Both,
                },
                lanes: r.lanes.filter(|l| l.is_finite() && *l >= 1.0).map(|l| l as u32),
                maxspeed: r.maxspeed,
                sidewalk: r.sidewalk,
                bridge: r.bridge,
                tunnel: r.tunnel,
                layer: crate::layer_of(&r.layer),
                points: r.points.chunks_exact(2).map(|c| [c[0] * gs, c[1] * gs]).collect(), // * gs
            })
            .collect();
        let mut signals = raw.signals;
        crate::groundscale::scale_points(&mut signals);
        Ok(Self { roads, signals })
    }
}
