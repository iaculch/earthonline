//! Sydney's landmarks file (`public/data/sydney/sydney-landmarks.json.gz`,
//! built by `scripts/world-data/build-landmarks.py`) against the elevation
//! grid it was built on, through this crate's own sampler.
//!
//! The builder samples the grid in Python
//! (`scripts/world-data/eo_citydata/landmarks.py`, `Ground.sample`) and
//! writes every height that stands on the ground from those samples: the
//! bridge deck's touch-downs and floors, the pylons' ground, the Opera
//! House podium. Each sampled point is rounded to the decimals it is
//! written with BEFORE it is sampled, and listed in the file
//! (`gridSamples.points`, as x, z, metres above the grid's datum). This
//! test asks `ElevationGrid::sample` at every written point and holds the
//! answer to the written height: the builder's sampling rule is the
//! engine's, so a deck that touches down on the builder's ground touches
//! down on the ground the engine draws. It says nothing about the ground
//! being right (it is an estimate) or about any drawn street surface.
//!
//!   cargo test --release -p eo-data --test sydney_landmark_samples

use eo_data::*;
use serde_json::Value;

/// The file writes metres to the millimetre: a written height is within
/// half a millimetre of the sample, and the grid's `f32` plane within a
/// few micrometres more.
const WRITTEN_M: f64 = 0.001;

fn paths() -> DataPaths {
    let root = DataPaths::discover_root().expect("the repository root");
    DataPaths::for_city(root, "sydney").expect("public/data/sydney")
}

fn grid(p: &DataPaths) -> ElevationGrid {
    // `decode`, not `load`: the surveyed grid, whatever this process's ground plan is.
    let g = ElevationGrid::decode(&read_maybe_gzip(&p.city_file("elevation.bin.gz")).unwrap()).expect("the EOEL container");
    g.meta.check_version_of(&p.city).expect("the city-neutral version");
    assert_eq!(g.height_scale, 1.0);
    g
}

fn landmarks(p: &DataPaths) -> Value {
    let kind = p.city.landmarks_file().expect("Sydney names a landmarks file");
    let file = p.city_file(kind);
    assert!(file.ends_with("public/data/sydney/sydney-landmarks.json.gz"), "{}", file.display());
    serde_json::from_slice(&read_maybe_gzip(&file).expect("the tracked landmarks file")).expect("JSON")
}

/// Metres above the grid's datum at a point, as the engine samples it.
fn above_datum(g: &ElevationGrid, x: f64, z: f64) -> f64 {
    g.sample(x, z).unwrap_or_else(|| panic!("({x}, {z}) is off the grid")) - g.datum_to_game_y
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

#[test]
fn every_listed_sample_is_the_engines_sample_at_the_written_point() {
    let p = paths();
    let (g, doc) = (grid(&p), landmarks(&p));
    assert_eq!(doc["city"], "sydney");
    // the heights are above the grid's own datum, which the file names.
    assert_eq!(doc["verticalDatum"].as_str(), g.meta.vertical_datum.as_deref());
    let points = doc["gridSamples"]["points"].as_array().expect("gridSamples.points");
    assert!(points.len() > 100, "{} samples", points.len());
    let mut worst = 0.0f64;
    for row in points {
        let (x, z, want) = (num(&row[0]), num(&row[1]), num(&row[2]));
        let got = above_datum(&g, x, z);
        worst = worst.max((got - want).abs());
        assert!((got - want).abs() <= WRITTEN_M, "({x}, {z}): the grid gives {got}, the file says {want}");
    }
    eprintln!("{} samples, the largest difference {:.6} m", points.len(), worst);
}

#[test]
fn the_bridge_touches_down_on_the_sampled_ground_plus_the_street_datums_lift() {
    let p = paths();
    let (g, doc) = (grid(&p), landmarks(&p));
    let deck = &doc["bridge"]["deck"];
    // the lift is the engine's own street option, read from its file (eo-data does not depend on eo-street).
    let options: Value = serde_json::from_slice(&std::fs::read(p.repo_root.join("native/eo-street/data/street-options.json")).unwrap()).unwrap();
    let lift = num(&options["options"]["roadLift"]);
    assert_eq!(num(&deck["roadLift"]), lift);
    let touch = deck["touchDown"].as_array().expect("deck.touchDown");
    assert_eq!(touch.len(), 2);
    let (stations, tops) = (deck["stations"].as_array().unwrap(), deck["top"].as_array().unwrap());
    assert_eq!(stations.len(), tops.len());
    for (t, row) in touch.iter().zip([0, tops.len() - 1]) {
        let (x, z) = (num(&t["at"][0]), num(&t["at"][1]));
        let ground = above_datum(&g, x, z);
        assert!((ground - num(&t["ground"])).abs() <= WRITTEN_M, "touch-down {}: ground {ground}, written {}", t["end"], t["ground"]);
        // the deck's end row is that ground plus the lift (written no lower than it is).
        let top = num(&tops[row]);
        assert_eq!(top, num(&t["deckTop"]));
        assert!(top >= ground + lift - WRITTEN_M && top <= ground + lift + 2.0 * WRITTEN_M, "touch-down {}: top {top}, ground + lift {}", t["end"], ground + lift);
    }
    // the ends of the table are the ends of the centreline.
    let line = deck["centreline"].as_array().unwrap();
    assert_eq!((num(&touch[0]["at"][0]), num(&touch[0]["at"][1])), (num(&line[0]), num(&line[1])));
    assert_eq!((num(&touch[1]["at"][0]), num(&touch[1]["at"][1])), (num(&line[line.len() - 2]), num(&line[line.len() - 1])));
    assert_eq!(num(&stations[0]), 0.0);
    assert_eq!(num(&stations[stations.len() - 1]), num(&deck["lengthM"]));
}

#[test]
fn the_pylons_and_the_podium_stand_on_the_sampled_ground() {
    let p = paths();
    let (g, doc) = (grid(&p), landmarks(&p));
    let pylons = &doc["bridge"]["pylons"];
    let grounds = pylons["ground"].as_array().unwrap();
    assert_eq!(grounds.len(), 2);
    for pg in grounds {
        let ground = above_datum(&g, num(&pg["at"][0]), num(&pg["at"][1]));
        assert!((ground - num(&pg["ground"])).abs() <= WRITTEN_M, "pylon outline {}", pg["outline"]);
        for t in pylons["towers"].as_array().unwrap().iter().filter(|t| t["of"] == pg["outline"]) {
            // a tower is its tags over that ground: OpenStreetMap figures, nothing else.
            assert!((num(&t["bottom"]) - (ground + num(&t["minHeightTag"]))).abs() <= 2.0 * WRITTEN_M, "tower {}", t["id"]);
            assert!((num(&t["top"]) - (ground + num(&t["heightTag"]))).abs() <= 2.0 * WRITTEN_M, "tower {}", t["id"]);
        }
    }
    assert_eq!(pylons["towers"].as_array().unwrap().len(), 4);
    let podium = &doc["operaHouse"]["podium"];
    let ground = above_datum(&g, num(&podium["at"][0]), num(&podium["at"][1]));
    assert!((ground - num(&podium["ground"])).abs() <= WRITTEN_M);
    let level: f64 = podium["levelTag"].as_str().expect("the level tag as OpenStreetMap writes it").parse().unwrap();
    assert!((num(&podium["top"]) - (ground + level * num(&podium["storey"]))).abs() <= 2.0 * WRITTEN_M);
}
