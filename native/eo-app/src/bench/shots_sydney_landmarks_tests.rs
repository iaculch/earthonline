//! The tracked Sydney landmark shot list (`native/shots/sydney-landmarks.json`):
//! the views stage 6 (the harbour bridge, the Opera House, the viaducts over
//! Circular Quay, the quay edge) is looked at from. It is a list of its own:
//! `native/shots/sydney.json` keeps its twenty poses.
//!
//! Every anchor is computed here from the tracked city file
//! (`public/data/sydney/sydney-city.json.gz`); no position is typed.

use super::*;

/// The two pylon outlines of the harbour bridge (`nonBuildingOutlines`).
const SOUTH_PYLONS: &str = "382401361";
const NORTH_PYLONS: &str = "156584774";
/// The Opera House record and the Circular Quay station record (`detailBuildings`).
const OPERA_HOUSE: &str = "r9596872";
const QUAY_STATION: &str = "51065527";
/// The Cahill Expressway link over George Street and the Bradfield Highway over the harbour (`roads`).
const CAHILL_LINK: &str = "387794074";
const BRADFIELD: &str = "171978153";

/// What each pose is for: the anchors that must stand in front of its camera.
const VIEWS: [(&str, &[&str]); 14] = [
    ("21-quay-bridge-and-opera", &[NORTH_PYLONS, OPERA_HOUSE]),
    ("22-quay-bridge-and-opera-night", &[NORTH_PYLONS, OPERA_HOUSE]),
    ("23-quay-west-to-opera", &[OPERA_HOUSE]),
    ("24-quay-west-to-bridge", &[SOUTH_PYLONS, NORTH_PYLONS]),
    ("25-opera-forecourt", &[OPERA_HOUSE]),
    ("26-opera-forecourt-to-bridge", &[SOUTH_PYLONS, NORTH_PYLONS]),
    ("27-mrs-macquaries-road", &[OPERA_HOUSE, SOUTH_PYLONS]),
    ("28-milsons-point-to-city", &[SOUTH_PYLONS, BRADFIELD]),
    ("29-bridge-deck-south", &[BRADFIELD, SOUTH_PYLONS]),
    ("30-george-street-under-viaduct", &[CAHILL_LINK]),
    ("31-alfred-street-viaduct", &[CAHILL_LINK, QUAY_STATION]),
    ("32-alfred-street-viaduct-night", &[CAHILL_LINK, QUAY_STATION]),
    ("33-harbour-water-bridge-and-opera", &[OPERA_HOUSE, SOUTH_PYLONS]),
    ("34-landmarks-overview", &[SOUTH_PYLONS, OPERA_HOUSE, QUAY_STATION, CAHILL_LINK, BRADFIELD]),
];

/// An anchor is in front of a camera when one of its points (its ring or
/// line sampled every [`SAMPLE_M`]) is within half the shot's vertical field
/// of view of the heading (a picture at least as wide as it is tall holds
/// it) and no farther than [`SEEN_WITHIN_M`].
const SEEN_WITHIN_M: f64 = 2500.0;
const SAMPLE_M: f64 = 1.0;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("native/eo-app is two levels down").to_path_buf()
}

fn id_of(v: &Value) -> String {
    v["id"].as_str().map(str::to_string).unwrap_or_else(|| v["id"].to_string())
}

fn points_of(v: &Value) -> Vec<[f64; 2]> {
    let flat: Vec<f64> = v["points"].as_array().expect("points").iter().map(|n| n.as_f64().unwrap()).collect();
    flat.chunks_exact(2).map(|p| [p[0], p[1]]).collect()
}

/// A polyline's points every [`SAMPLE_M`] (and its vertices); `closed` adds the closing edge.
fn sampled(points: &[[f64; 2]], closed: bool) -> Vec<[f64; 2]> {
    let mut out = points.to_vec();
    let n = points.len();
    for i in 0..if closed { n } else { n.saturating_sub(1) } {
        let (a, b) = (points[i], points[(i + 1) % n]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let steps = (len / SAMPLE_M).ceil().max(1.0) as usize;
        out.extend((1..steps).map(|k| k as f64 / steps as f64).map(|t| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]));
    }
    out
}

fn inside(ring: &[[f64; 2]], x: f64, z: f64) -> bool {
    let mut hit = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > z) != (b[1] > z) && x < (b[0] - a[0]) * (z - a[1]) / (b[1] - a[1]) + a[0] {
            hit = !hit;
        }
        j = i;
    }
    hit
}

/// The list parses; it has fourteen poses, none named as a walk shot and
/// none named as a pose of `sydney.json`; every target and camera stands
/// inside Sydney's elevation grid, every camera inside the extent and
/// outside every building outline; each pose has its anchors in front of it.
#[test]
fn the_tracked_sydney_landmark_list_parses_and_looks_at_its_anchors() {
    let root = repo_root();
    let text = std::fs::read_to_string(root.join("native/shots/sydney-landmarks.json")).expect("native/shots/sydney-landmarks.json");
    let specs = parse_specs(&serde_json::from_str(&text).unwrap()).unwrap();
    assert_eq!(specs.len(), VIEWS.len());
    assert_eq!(specs.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), VIEWS.iter().map(|v| v.0).collect::<Vec<_>>());

    // a list of its own: no walk shot (those stand on the walk route and `sydney.json` counts them), no name twice across the two lists.
    let first = parse_specs(&serde_json::from_str(&std::fs::read_to_string(root.join("native/shots/sydney.json")).unwrap()).unwrap()).unwrap();
    for s in &specs {
        assert!(!s.name.contains("-walk-"), "{}: a walk shot belongs to sydney.json", s.name);
        assert!(first.iter().all(|f| f.name != s.name), "{}: also a pose of sydney.json", s.name);
        assert!(s.hour.is_some() && s.weather.is_some() && s.what.as_deref().is_some_and(|w| !w.is_empty()), "{}: a tracked shot names its hour, weather and view", s.name);
    }
    assert_eq!(specs.iter().filter(|s| s.hour == Some(21.0)).count(), 2, "two night views");

    let grid = eo_data::ElevationGrid::decode(&eo_data::read_maybe_gzip(&root.join("public/data/sydney/sydney-elevation.bin.gz")).unwrap()).unwrap();
    let raw: Value = serde_json::from_slice(&eo_data::read_maybe_gzip(&root.join("public/data/sydney/sydney-city.json.gz")).unwrap()).unwrap();
    let meta: eo_data::CityMeta = serde_json::from_value(raw["meta"].clone()).unwrap();
    let gf = GeoFrame::new(eo_data::roof_colours::PlanFrame::from_meta(&meta), 1.0, 1.0);
    let bbox = meta.detail_bbox.unwrap();
    let plan = |lat: f64, lon: f64| ((lon - meta.center.lon) * meta.projection.meters_per_degree_lon, -(lat - meta.center.lat) * meta.projection.meters_per_degree_lat);

    // the anchors, from the city file: rings closed, ways open.
    let list = |key: &str| raw[key].as_array().unwrap_or_else(|| panic!("{key}")).iter();
    let anchor = |id: &str| -> Vec<[f64; 2]> {
        let found: Vec<(bool, &Value)> = list("nonBuildingOutlines").chain(list("detailBuildings")).map(|v| (true, v)).chain(list("roads").map(|v| (false, v))).filter(|(_, v)| id_of(v) == id).collect();
        assert_eq!(found.len(), 1, "anchor {id}: {} records", found.len());
        sampled(&points_of(found[0].1), found[0].0)
    };
    let buildings: Vec<(String, Vec<[f64; 2]>)> = list("detailBuildings").map(|v| (id_of(v), points_of(v))).collect();
    assert!(buildings.len() > 10_000);

    for (s, (_, anchors)) in specs.iter().zip(VIEWS) {
        let Pose::Geo { lat, lon, alt, range, heading, tilt } = s.pose else { panic!("{}: not a latitude and longitude pose", s.name) };
        let (clat, clon, calt) = look_at_camera(lat, lon, alt, range, heading, tilt);
        for (what, lat, lon, alt) in [("target", lat, lon, alt), ("camera", clat, clon, calt)] {
            assert!(gf.to_game(lat, lon, alt, Some(&grid)).ground_msl.is_some(), "{}: the {what} ({lat}, {lon}) is outside Sydney's elevation grid", s.name);
        }
        assert!((bbox.min_lat..=bbox.max_lat).contains(&clat) && (bbox.min_lon..=bbox.max_lon).contains(&clon), "{}: the camera ({clat}, {clon}) is outside the extent", s.name);
        let (cx, cz) = plan(clat, clon);
        if let Some((id, _)) = buildings.iter().find(|(_, ring)| inside(ring, cx, cz)) {
            panic!("{}: the camera ({cx:.1}, {cz:.1}) is inside building outline {id}", s.name);
        }
        for id in anchors {
            let seen = anchor(id).iter().any(|p| {
                let (dx, dz) = (p[0] - cx, p[1] - cz);
                let bearing = dx.atan2(-dz).to_degrees();
                let off = ((bearing - heading + 180.0).rem_euclid(360.0) - 180.0).abs();
                off <= s.fov / 2.0 && dx.hypot(dz) <= SEEN_WITHIN_M
            });
            assert!(seen, "{}: anchor {id} is not within {} degrees of heading {heading} and {SEEN_WITHIN_M} m of the camera ({cx:.1}, {cz:.1})", s.name, s.fov / 2.0);
        }
    }

    // the deck pose stands over the carried way's line, at eye level over the deck: its altitude
    // (metres above the grid's datum, as the landmarks file's heights) is the file's deck top under
    // the camera + 1.7 m, within 0.3 m. Re-seated once when the deck was built; frozen here.
    let deck = specs.iter().find(|s| s.name == "29-bridge-deck-south").unwrap();
    let Pose::Geo { lat, lon, alt, range, heading, tilt } = deck.pose else { unreachable!() };
    let (clat, clon, calt) = look_at_camera(lat, lon, alt, range, heading, tilt);
    let (cx, cz) = plan(clat, clon);
    let off_line = anchor(BRADFIELD).iter().map(|p| (p[0] - cx).hypot(p[1] - cz)).fold(f64::INFINITY, f64::min);
    assert!(off_line <= SAMPLE_M, "29-bridge-deck-south: the camera is {off_line:.2} m from way {BRADFIELD}");
    let file: eo_landmarks::city_set::CityLandmarks = serde_json::from_slice(&eo_data::read_maybe_gzip(&root.join("public/data/sydney/sydney-landmarks.json.gz")).unwrap()).unwrap();
    let bridge = file.bridge.expect("the landmarks file's bridge");
    let line = eo_landmarks::arch_bridge::Line::new(&bridge.deck.centreline);
    let station = line.station_of([cx, cz]);
    let top = eo_landmarks::arch_bridge::deck_top(&bridge, station);
    println!("29-bridge-deck-south: the camera at {calt:.2} m, the deck top under it {top:.3} m (station {station:.1} m): {:.2} m over the deck", calt - top);
    assert!((calt - top - 1.7).abs() <= 0.3, "29-bridge-deck-south: the camera is {:.2} m over the deck top ({calt:.2} against {top:.3} m), not 1.7 m", calt - top);
}
