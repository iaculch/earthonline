//! A small synthetic city, written into a folder at test time: the proof
//! that a city other than San Francisco loads from its own files and from
//! nothing else. No file of it is tracked; a test writes it into a temporary
//! repository root and points a `DataPaths` (or `EO_REPO_ROOT` and `EO_CITY`)
//! at that root, which holds no `public/data/sf`.
//!
//! What it writes is the least a city needs:
//!
//! - `public/data/<id>/<id>-city.json.gz`: the extract in San Francisco's
//!   schema. Its own projection centre in the southern hemisphere, a grid of
//!   named streets with OSM tags, a footpath, two signals, eight building
//!   footprints and one land ring with the sea to the east.
//! - `public/data/<id>/<id>-elevation.bin.gz`: the `EOEL` container at
//!   version `eo-elevation-grid-v2`, heights above a datum that is mean sea
//!   level (offset 0).
//!
//! It writes none of the optional files: no footprint pack, no footprint
//! supplement, no land cover, no lots and parks, no citywide map, no storm
//! drains, no building metadata.
//!
//! Every number here is made up for the test. None is a street standard:
//! the ways carry tags (a class, a lane count, a posted limit as a string),
//! as an OSM extract does, and no width. The one street value the schema
//! holds, `meta.streetDesign.roadSurfaceLift` (how far the plain road
//! ribbons stand over the terrain where no street is drawn), is the
//! caller's: a test passes the value the game already has, not a new one.

use anyhow::{Context, Result};
use flate2::{Compression, write::GzEncoder};
use std::io::Write;
use std::path::Path;

/// The id the generated fixture city is written and run under. It is
/// reserved: the one id with no jurisdiction that `standards::table_for`
/// still lets read the default street-standards table
/// (`TableUse::Unassigned`). Any other city this build does not define is
/// refused there.
pub const CITY_ID: &str = "fixture";

/// The fixture's projection centre (degrees north, degrees east).
pub const CENTRE: (f64, f64) = (-33.87, 151.21);
/// Metres per degree of latitude in the fixture's `meta`.
pub const M_PER_DEG_LAT: f64 = 110_574.0;
/// The streets' spacing, metres: the grid's lines are at every multiple of
/// it from `-2 * BLOCK_M` to `2 * BLOCK_M` on both axes.
pub const BLOCK_M: f64 = 100.0;
/// The elevation grid: `GRID_CELLS` cells of `GRID_CELL_M` a side from `GRID_ORIGIN_M`.
pub const GRID_ORIGIN_M: f64 = -512.0;
pub const GRID_CELL_M: f64 = 8.0;
pub const GRID_CELLS: usize = 128;
/// Land is west of this x (the sea lies east of it), metres.
pub const SHORE_X_M: f64 = 400.0;
/// The sea bed's height above the datum, metres.
pub const SEA_BED_M: f64 = -4.0;

/// Metres per degree of longitude in the fixture's `meta`.
pub fn m_per_deg_lon() -> f64 {
    111_320.0 * CENTRE.0.to_radians().cos()
}

/// The land's height above the datum at a plan point, metres: a low hill
/// about the centre on a plain 3 m above the sea.
pub fn land_height_m(x: f64, z: f64) -> f64 {
    3.0 + 6.0 * (-(x * x + z * z) / (250.0 * 250.0)).exp()
}

/// What `write` put in the city file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    /// Every way, the footpath included.
    pub roads: usize,
    /// The ways a vehicle drives.
    pub vehicle_ways: usize,
    pub buildings: usize,
    pub signals: usize,
}

/// Write the fixture city `id` under `repo_root` (`public/data/<id>/`).
/// `road_surface_lift_m` goes into `meta.streetDesign.roadSurfaceLift`; None
/// leaves the city file without a street design.
pub fn write(repo_root: &Path, id: &str, road_surface_lift_m: Option<f64>) -> Result<Summary> {
    let city = crate::CityId::parse(id)?;
    let dir = city.data_dir(repo_root);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let (json, summary) = city_json(road_surface_lift_m);
    write_gz(&city.file(repo_root, "city.json.gz"), json.to_string().as_bytes())?;
    write_gz(&city.file(repo_root, "elevation.bin.gz"), &elevation_bytes())?;
    Ok(summary)
}

/// The way ids of the fixture's vehicle ways, in file order (the five
/// streets, then the five avenues).
pub fn vehicle_way_ids() -> Vec<String> {
    let (json, summary) = city_json(None);
    let ids: Vec<String> = json["roads"].as_array().into_iter().flatten().filter(|r| crate::standards::is_vehicle_way(r["highway"].as_str().unwrap_or_default())).map(|r| id_text(&r["id"])).collect();
    debug_assert_eq!(ids.len(), summary.vehicle_ways);
    ids
}

/// A record's `id` as text: a number's digits, a string's own text (never
/// its JSON quotes).
fn id_text(id: &serde_json::Value) -> String {
    id.as_str().map(str::to_string).unwrap_or_else(|| id.to_string())
}

/// Write `json` as the city file of the city `id` under `repo_root`, with
/// the fixture's elevation beside it: for a test that needs a city file
/// [`city_json`] does not write as it stands (it changes the value first).
pub fn write_city(repo_root: &Path, id: &str, json: &serde_json::Value) -> Result<()> {
    let city = crate::CityId::parse(id)?;
    let dir = city.data_dir(repo_root);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    write_gz(&city.file(repo_root, "city.json.gz"), json.to_string().as_bytes())?;
    write_gz(&city.file(repo_root, "elevation.bin.gz"), &elevation_bytes())
}

/// [`city_json`] with one vehicle way cut in two the way a city builder cuts
/// a way at its extent: the way `way` keeps its id and its first `keep`
/// edges, and a second record `<way>-p2` (same tags, `way` set to the way
/// id) holds the rest, starting on the vertex the first ends on. Returns the
/// value and the second record's id.
pub fn city_json_with_cut_way(way: &str, keep: usize) -> Result<(serde_json::Value, String)> {
    let (mut json, _) = city_json(None);
    let roads = json["roads"].as_array_mut().context("the fixture has roads")?;
    let at = roads.iter().position(|r| id_text(&r["id"]) == way).with_context(|| format!("the fixture has no road {way}"))?;
    let points: Vec<serde_json::Value> = roads[at]["points"].as_array().cloned().unwrap_or_default();
    let cut = 2 * keep;
    anyhow::ensure!(keep >= 1 && cut + 2 < points.len(), "road {way} has {} edges: it cannot keep {keep} and leave one", points.len() / 2 - 1);
    let piece = format!("{way}-p2");
    let mut second = roads[at].clone();
    second["way"] = roads[at]["id"].clone();
    second["id"] = serde_json::Value::String(piece.clone());
    second["points"] = serde_json::Value::Array(points[cut..].to_vec());
    roads[at]["points"] = serde_json::Value::Array(points[..cut + 2].to_vec());
    roads.insert(at + 1, second);
    json["meta"]["counts"]["roads"] = serde_json::json!(roads.len());
    Ok((json, piece))
}

/// Write a drawn-street contract for the fixture city `id` at
/// `public/data/<id>/<id>-<kind>` that draws the road records `ways` (ids of
/// the roads of the city file already written under `repo_root`) and no
/// other: one segment for every edge of each record, its end points the
/// record's own vertices, with its name and class and `sid`
/// `<id>-street-<way id>`, the way id being the record's own way
/// (`sim_source::way_of_road_id`: a piece `<way id>-p<n>` names the way it
/// was cut from, as a contract builder writes it). It carries no
/// cross-section at all (no width, lane, footway or parking value: a test
/// of who loads which file needs none, and none is invented here), so it is
/// a file to load and to key by, not one to build a street surface from.
/// Returns the file.
pub fn write_street_contract(repo_root: &Path, id: &str, kind: &str, ways: &[&str]) -> Result<std::path::PathBuf> {
    use serde_json::json;
    let city = crate::CityId::parse(id)?;
    let source: serde_json::Value = crate::parse_json(&city.file(repo_root, "city.json.gz"))?;
    let mut segments = vec![];
    for r in source["roads"].as_array().into_iter().flatten() {
        let record = id_text(&r["id"]);
        if !ways.contains(&record.as_str()) {
            continue;
        }
        let way = crate::sim_source::way_of_road_id(&record);
        let p: Vec<f64> = r["points"].as_array().into_iter().flatten().filter_map(|v| v.as_f64()).collect();
        for (k, e) in p.windows(4).step_by(2).enumerate() {
            segments.push(json!({ "k": format!("{id}-street-{record}:{k}"), "id": format!("{id}-seg-{}", segments.len()), "n": r["name"], "sid": format!("{id}-street-{way}"), "hw": r["highway"], "p": e }));
        }
    }
    let path = city.file(repo_root, kind);
    std::fs::create_dir_all(city.data_dir(repo_root)).with_context(|| format!("creating {}", city.data_dir(repo_root).display()))?;
    write_gz(&path, json!({ "version": 1, "note": "test fixture", "segments": segments, "intersections": [] }).to_string().as_bytes())?;
    Ok(path)
}

fn write_gz(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut e = GzEncoder::new(Vec::new(), Compression::default());
    e.write_all(bytes)?;
    std::fs::write(path, e.finish()?).with_context(|| format!("writing {}", path.display()))
}

/// The city file's JSON and what it holds.
pub fn city_json(road_surface_lift_m: Option<f64>) -> (serde_json::Value, Summary) {
    use serde_json::json;
    let lines: Vec<f64> = (-2..=2).map(|i| i as f64 * BLOCK_M).collect();
    // (highway, lanes, maxspeed) by the line's distance from the centre, in blocks.
    let class = |i: usize| match (i as i64 - 2).abs() {
        0 => ("primary", 4, "60"),
        1 => ("secondary", 2, "50"),
        _ => ("residential", 2, ""),
    };
    let ordinal = ["First", "Second", "Third", "Fourth", "Fifth"];
    let mut roads = vec![];
    let mut next_id = 9_000_001u64;
    let mut way = |name: String, highway: &str, oneway: bool, lanes: Option<u32>, maxspeed: &str, sidewalk: &str, points: Vec<f64>| {
        let id = next_id;
        next_id += 1;
        let mut r = json!({ "id": id, "name": name, "highway": highway, "oneway": oneway, "maxspeed": maxspeed, "surface": "asphalt", "sidewalk": sidewalk, "layer": "0", "bridge": false, "tunnel": false, "points": points });
        if let Some(l) = lanes {
            r["lanes"] = json!(l);
        }
        roads.push(r);
    };
    // the streets run west to east, a node at every crossing...
    for (i, &z) in lines.iter().enumerate() {
        let (highway, lanes, maxspeed) = class(i);
        way(format!("{} Street", ordinal[i]), highway, false, Some(lanes), maxspeed, "both", lines.iter().flat_map(|&x| [x, z]).collect());
    }
    // ...and the avenues north to south; the second is one-way.
    for (i, &x) in lines.iter().enumerate() {
        let (highway, lanes, maxspeed) = class(i);
        way(format!("{} Avenue", ordinal[i]), highway, i == 1, Some(lanes), maxspeed, "both", lines.iter().flat_map(|&z| [x, z]).collect());
    }
    let vehicle_ways = 2 * lines.len();
    // a footpath across one block, between two street nodes.
    way("Fixture Walk".to_string(), "footway", false, None, "", "", vec![-2.0 * BLOCK_M, -2.0 * BLOCK_M, -1.5 * BLOCK_M, -1.5 * BLOCK_M, -BLOCK_M, -BLOCK_M]);

    let signals = vec![[0.0, 0.0], [BLOCK_M, 0.0]];

    // (block centre in blocks, half size, building tag, levels, name, amenity)
    let specs: [((f64, f64), (f64, f64), &str, u32, &str, &str); 8] = [
        ((-1.5, -0.5), (12.0, 9.0), "house", 2, "", ""),
        ((-0.5, -1.5), (14.0, 10.0), "house", 1, "", ""),
        ((-0.5, -0.5), (25.0, 18.0), "apartments", 6, "Fixture Court", ""),
        ((0.5, -0.5), (26.0, 20.0), "commercial", 12, "Fixture House", ""),
        ((0.5, 0.5), (24.0, 16.0), "retail", 2, "Fixture Arcade", "cafe"),
        ((-0.5, 0.5), (22.0, 22.0), "office", 20, "Fixture Tower", ""),
        ((1.5, 0.5), (20.0, 15.0), "yes", 3, "", ""),
        ((-1.5, 1.5), (28.0, 14.0), "school", 2, "Fixture Public School", "school"),
    ];
    let buildings: Vec<serde_json::Value> = specs
        .iter()
        .enumerate()
        .map(|(i, &((bx, bz), (hx, hz), building, levels, name, amenity))| {
            let (cx, cz) = (bx * BLOCK_M, bz * BLOCK_M);
            // a closed ring, as the extract writes a footprint.
            let points = vec![cx - hx, cz - hz, cx + hx, cz - hz, cx + hx, cz + hz, cx - hx, cz + hz, cx - hx, cz - hz];
            json!({ "id": 8_000_001u64 + i as u64, "name": name, "building": building, "amenity": amenity, "levels": levels, "height": levels as f64 * 3.5, "area": 4.0 * hx * hz, "centroid": [cx, cz], "points": points })
        })
        .collect();

    // the land, one ring: the plain to the west, north and south edges of the
    // grid and a shore to the east.
    let e = -GRID_ORIGIN_M - 32.0;
    let boundary = vec![vec![-e, -e, SHORE_X_M - 20.0, -e, SHORE_X_M, -e / 2.0, SHORE_X_M - 30.0, 0.0, SHORE_X_M, e / 2.0, SHORE_X_M - 20.0, e, -e, e, -e, -e]];

    let summary = Summary { roads: roads.len(), vehicle_ways, buildings: buildings.len(), signals: signals.len() };
    let mut json = json!({
        "meta": {
            "generatedAt": "fixture",
            "center": { "lat": CENTRE.0, "lon": CENTRE.1 },
            "projection": { "metersPerDegreeLat": M_PER_DEG_LAT, "metersPerDegreeLon": m_per_deg_lon(), "axes": "x east, z south, metres" },
            "boundaryRings": boundary.len(),
            "counts": { "roads": summary.roads, "detailBuildings": summary.buildings, "coarseBuildings": 0, "signals": summary.signals },
        },
        "boundary": boundary,
        "roads": roads,
        "detailBuildings": buildings,
        "coarseBuildings": [],
        "signals": signals,
    });
    if let Some(lift) = road_surface_lift_m {
        json["meta"]["streetDesign"] = json!({ "roadSurfaceLift": lift });
    }
    (json, summary)
}

/// The elevation file's bytes before gzip: `EOEL`, the header's length, the
/// JSON header, then the ground plane and the topobathy plane, int16
/// centimetres above the datum, each row delta coded. Land cells hold ground
/// and no topobathy; sea cells hold the flat sea surface as ground and the
/// bed as topobathy (the convention `ElevationGrid::is_lidar_ground_cell` reads).
pub fn elevation_bytes() -> Vec<u8> {
    const NODATA: i16 = i16::MIN;
    let header = serde_json::json!({
        "version": crate::ELEVATION_GRID_VERSION,
        "center": { "lat": CENTRE.0, "lon": CENTRE.1 },
        "originX": GRID_ORIGIN_M,
        "originZ": GRID_ORIGIN_M,
        "cellSize": GRID_CELL_M,
        "width": GRID_CELLS,
        "height": GRID_CELLS,
        "nodata": NODATA,
        "verticalDatum": "mean sea level (fixture)",
        "mslAboveDatumM": 0.0,
    })
    .to_string();
    let mut out = Vec::with_capacity(8 + header.len() + GRID_CELLS * GRID_CELLS * 4);
    out.extend_from_slice(b"EOEL");
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    let centre = |c: usize| GRID_ORIGIN_M + (c as f64 + 0.5) * GRID_CELL_M;
    let cm = |m: f64| (m * 100.0).round() as i32;
    // (ground, topobathy) of a cell, centimetres; None is no data.
    let cell = |cx: usize, cz: usize| -> (Option<i32>, Option<i32>) {
        let (x, z) = (centre(cx), centre(cz));
        if x < SHORE_X_M { (Some(cm(land_height_m(x, z))), None) } else { (Some(0), Some(cm(SEA_BED_M))) }
    };
    for plane in 0..2 {
        for cz in 0..GRID_CELLS {
            let mut prev = 0i32;
            for cx in 0..GRID_CELLS {
                let c = cell(cx, cz);
                let d = match if plane == 0 { c.0 } else { c.1 } {
                    Some(v) => {
                        let d = (v - prev) as i16;
                        prev = v;
                        d
                    }
                    None => NODATA,
                };
                out.extend_from_slice(&d.to_le_bytes());
            }
        }
    }
    out
}
