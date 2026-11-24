//! Sydney's city file (`public/data/sydney/sydney-city.json.gz`, built by
//! `scripts/world-data/build-city.py`) through this crate's loaders, by
//! explicit paths: nothing here touches the process's own city, so it runs
//! beside the San Francisco tests.
//!
//! What it holds the builder to is the schema: the same loaders that read
//! San Francisco's file read this one, from the file name the city seam
//! resolves, and find the tags the simulation's reader keeps.
//!
//!   cargo test --release -p eo-data --test sydney_city

use eo_data::sim_source::{Oneway, SimSource};
use eo_data::*;
use serde_json::Value;

fn paths() -> DataPaths {
    let root = DataPaths::discover_root().expect("the repository root");
    DataPaths::for_city(root, "sydney").expect("public/data/sydney")
}

fn raw(p: &DataPaths) -> Value {
    serde_json::from_slice(&read_maybe_gzip(&p.city_file("city.json.gz")).unwrap()).unwrap()
}

#[test]
fn the_city_loader_reads_sydneys_extract() {
    let p = paths();
    assert_eq!(p.city_rel_file("city.json.gz"), "public/data/sydney/sydney-city.json.gz");
    let raw = raw(&p);
    let counts = &raw["meta"]["counts"];
    let city = City::load_at(&p, 1.0).expect("the extract alone: no footprint pack, no supplement");
    assert_eq!(city.roads.len() as u64, counts["roads"].as_u64().unwrap());
    assert_eq!(city.signals as u64, counts["signals"].as_u64().unwrap());
    assert_eq!((city.meta.counts.roads, city.meta.counts.signals), (city.roads.len(), city.signals));
    assert!(city.roads.len() > 10_000 && city.signals > 500, "{} roads, {} signals", city.roads.len(), city.signals);
    // the buildings are the extract's alone: every record of the file, less
    // the ones the loader drops (mapped underground), none of them degenerate.
    let records = raw["detailBuildings"].as_array().unwrap();
    assert_eq!((city.meta.counts.detail_buildings, city.meta.counts.coarse_buildings), (records.len(), 0));
    assert_eq!((city.merge.extract_records, city.merge.pack_records, city.merge.supplement_records), (records.len(), 0, 0));
    let underground = records.iter().filter(|r| r["location"] == "underground").count();
    assert_eq!((city.merge.dropped_not_at_grade, city.merge.dropped_degenerate, city.merge.dropped_landmark_excluded), (underground, 0, 0));
    assert_eq!(city.buildings.len(), records.len() - underground);
    assert!(records.len() > 10_000, "{} buildings", records.len());
    assert!(city.ground_plan.is_none());

    // its own projection: the owner's centre, the same rule as every city file.
    let f = Frame::load(&p).unwrap();
    assert_eq!((f.center_lat, f.center_lon, f.m_per_deg_lat), (-33.866, 151.2085, 110_574.0));
    assert!((f.m_per_deg_lon - 111_320.0 * (-33.866f64).to_radians().cos()).abs() < 1e-6, "{}", f.m_per_deg_lon);
    assert_eq!(Frame::from_meta(&city.meta), f);

    // every road point is inside the extent the file declares (ways are cut on its edge).
    let e = &raw["meta"]["extent"];
    let (min_x, max_x, min_z, max_z) = (e["minX"].as_f64().unwrap(), e["maxX"].as_f64().unwrap(), e["minZ"].as_f64().unwrap(), e["maxZ"].as_f64().unwrap());
    let (lat, lon) = f.unproject(min_x, max_z);
    assert!((lat - e["minLat"].as_f64().unwrap()).abs() < 1e-7 && (lon - e["minLon"].as_f64().unwrap()).abs() < 1e-7, "south-west corner at {lat}, {lon}");
    for r in &city.roads {
        assert!(r.points64.len() >= 2, "road {} has {} points", r.id, r.points64.len());
        for q in &r.points64 {
            assert!(q[0] >= min_x - 0.051 && q[0] <= max_x + 0.051 && q[1] >= min_z - 0.051 && q[1] <= max_z + 0.051, "road {} at {q:?} is outside the extent", r.id);
        }
    }
    // one record per id.
    let mut ids: Vec<&str> = city.roads.iter().map(|r| r.id.as_str()).collect();
    ids.sort_unstable();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "road ids repeat");

    // the street value the scene build requires is the game's own, read by the
    // builder from eo-street's options: equal to it, and typed nowhere.
    let options: Value = serde_json::from_slice(&std::fs::read(native_dir().join("eo-street/data/street-options.json")).unwrap()).unwrap();
    let lift = city.meta.street_design.as_ref().and_then(|d| d.road_surface_lift).expect("meta.streetDesign.roadSurfaceLift");
    assert_eq!(lift, options["options"]["roadLift"].as_f64().unwrap());

    // a harbour city's roads: classes San Francisco's file never had are kept
    // and are not carriageways; grade separation is the file's own tags.
    let class = |c: &str| city.roads.iter().filter(|r| r.highway == c).count();
    assert!(class("steps") > 1000 && class("corridor") > 100, "{} steps, {} corridors", class("steps"), class("corridor"));
    assert!(!standards::is_vehicle_way("steps") && !standards::is_vehicle_way("corridor") && !standards::is_vehicle_way("busway"));
    let vehicle: Vec<&Road> = city.roads.iter().filter(|r| standards::is_vehicle_way(&r.highway)).collect();
    assert!(vehicle.len() > 5000, "{} vehicle ways", vehicle.len());
    assert!(vehicle.iter().filter(|r| r.tunnel).count() > 100 && vehicle.iter().filter(|r| r.bridge).count() > 150);
    let (lo, hi) = city.roads.iter().fold((0, 0), |(lo, hi), r| (lo.min(r.layer), hi.max(r.layer)));
    assert!(lo <= -3 && hi >= 2, "layers {lo}..{hi}");
}

/// The buildings: the schema San Francisco's records have, a height only
/// where the file says what gave it, the tall-building table applied row for
/// row, and nothing on a construction site.
#[test]
fn sydneys_buildings_carry_a_height_only_where_something_states_it() {
    let p = paths();
    let raw = raw(&p);
    let city = City::load_at(&p, 1.0).unwrap();
    let records = raw["detailBuildings"].as_array().unwrap();
    let by_id: std::collections::HashMap<String, &Value> = records.iter().map(|r| (RecordId::deserialize_key(&r["id"]), r)).collect();
    assert_eq!(by_id.len(), records.len(), "building ids repeat");

    let (mut stated, mut levels_only, mut neither) = (0, 0, 0);
    for r in records {
        let id = RecordId::deserialize_key(&r["id"]);
        for key in ["name", "addr", "building", "amenity"] {
            assert!(r[key].is_string(), "building {id}: {key}");
        }
        assert!(r["area"].is_u64() && r["centroid"].as_array().is_some_and(|c| c.len() == 2), "building {id}");
        let n = r["points"].as_array().unwrap().len();
        assert!(n >= 6 && n % 2 == 0, "building {id} has {n} coordinates");
        // a height and what gave it come together, and nothing else gives one.
        match (r.get("height").and_then(Value::as_f64), r.get("heightSource").and_then(Value::as_str)) {
            (Some(h), Some(source)) => {
                assert!(h > 0.0 && ["override", "osm:height", "osm:part-height"].contains(&source), "building {id}: {h} m from {source}");
                stated += 1;
            }
            (None, None) => {
                if r.get("levels").is_some() {
                    levels_only += 1
                } else {
                    neither += 1
                }
            }
            other => panic!("building {id}: height and heightSource do not come together: {other:?}"),
        }
    }
    let counts = &raw["meta"]["buildings"]["counts"];
    let n = |k: &str| counts[k].as_u64().unwrap();
    assert_eq!((stated, levels_only, neither), (n("heightOnly") + n("both"), n("levelsOnly"), n("neither")));
    assert!(levels_only > 7000 && neither > 3000, "{levels_only} with levels alone, {neither} with neither");

    // the loader: a stated height is the building's; an unstated one is the
    // loader's own fallback, from the file's levels and the footprint's area.
    for b in &city.buildings {
        let r = by_id[&b.id];
        assert_eq!(b.source, BuildingSource::Extract);
        assert_eq!(b.tags.height, r.get("height").and_then(Value::as_f64), "building {}", b.id);
        assert_eq!(b.tags.levels, r.get("levels").and_then(Value::as_f64), "building {}", b.id);
        if let Some(h) = b.tags.height {
            assert_eq!(b.height, h.max(3.0) as f32, "building {}", b.id);
        }
        assert!(b.height >= 3.0 && b.ring.len() >= 3);
    }

    // the tall-building table: every row with an id is a record. A row with
    // a roof height sets it; any other row changes nothing, so its record's
    // height is an OpenStreetMap tag's or absent. No row carries a published
    // figure: no published source of heights is cleared.
    let table: Value = serde_json::from_slice(&std::fs::read(p.repo_root.join("scripts/world-data/cities/sydney.tall-buildings.json")).unwrap()).unwrap();
    assert_eq!(table["sources"].as_object().unwrap().keys().collect::<Vec<_>>(), ["osm-height-tag"]);
    let rows = table["buildings"].as_array().unwrap();
    let (mut matched, mut applied) = (0, 0);
    for row in rows {
        assert!(row.get("publishedHeightM").is_none(), "{} carries a published height", row["name"]);
        let Some(osm) = row["osm"].as_str() else { continue };
        let id = osm.strip_prefix("way/").map(str::to_string).unwrap_or_else(|| format!("r{}", osm.trim_start_matches("relation/")));
        let r = by_id.get(&id).unwrap_or_else(|| panic!("{} ({osm}) is not a building of the file", row["name"]));
        matched += 1;
        match row.get("roofHeightM").and_then(Value::as_f64) {
            Some(want) => {
                assert_eq!(row["roofSource"], "osm-height-tag", "{}", row["name"]);
                assert_eq!((r["height"].as_f64(), r["heightSource"].as_str()), (Some(want), Some("override")), "{}", row["name"]);
                applied += 1;
            }
            None => assert_ne!(r["heightSource"], "override", "{}", row["name"]),
        }
    }
    assert_eq!(applied, records.iter().filter(|r| r["heightSource"] == "override").count());
    assert_eq!((matched, applied), (39, 2));

    // a site is not a tower: an outline under construction has no height and
    // no levels, whatever is tagged on it, and the file lists what it withheld.
    let sites: Vec<&Value> = records.iter().filter(|r| r["building"] == "construction").collect();
    let listed = raw["meta"]["buildings"]["underConstruction"].as_array().unwrap();
    assert_eq!((sites.len(), listed.len()), (14, 14));
    for r in &sites {
        assert!(r.get("height").is_none() && r.get("levels").is_none() && r.get("heightSource").is_none(), "site {} carries a height or levels", r["id"]);
        assert!(listed.iter().any(|l| l["id"] == r["id"]), "site {} is not listed", r["id"]);
    }
    let withheld = listed.iter().find(|l| l["id"] == 477593567u64).expect("the Castlereagh Street site");
    assert_eq!(withheld["withheldLevels"], 82);
    let site = city.buildings.iter().find(|b| b.id == "477593567").expect("the site is a record");
    assert!(site.height < 40.0, "a construction site stands {} m", site.height);
    let tallest = city.buildings.iter().map(|b| b.height).fold(0.0f32, f32::max);
    assert!((250.0..320.0).contains(&tallest), "the tallest building stands {tallest} m");

    // parts are kept apart and point at a record (or at none): a building, or
    // an outline that is not one (a part under a canopy stays the canopy's).
    let others: std::collections::HashSet<String> = raw["nonBuildingOutlines"].as_array().unwrap().iter().map(|r| RecordId::deserialize_key(&r["id"])).collect();
    let parts = raw["buildingParts"].as_array().unwrap();
    assert_eq!(parts.len() as u64, raw["meta"]["counts"]["buildingParts"].as_u64().unwrap());
    assert!(parts.len() > 500);
    let mut of_others = 0;
    for part in parts {
        let of = (!part["of"].is_null()).then(|| RecordId::deserialize_key(&part["of"]));
        assert!(of.as_ref().is_none_or(|id| by_id.contains_key(id) != others.contains(id)), "part {} of {}", part["id"], part["of"]);
        of_others += of.is_some_and(|id| others.contains(&id)) as u64;
    }
    assert_eq!(of_others, raw["meta"]["buildings"]["partCounts"]["inANonBuildingOutline"].as_u64().unwrap());
}

/// Outlines tagged `building=*` that are not buildings (canopies, ships at
/// a berth, and the outlines the city definition lists by id: the Harbour
/// Bridge's pylons) are in `nonBuildingOutlines`, never in `detailBuildings`,
/// so the loader gives the kit none of them.
#[test]
fn outlines_that_are_not_buildings_are_kept_out_of_sydneys_buildings() {
    let p = paths();
    let raw = raw(&p);
    let city = City::load_at(&p, 1.0).unwrap();
    let records = raw["detailBuildings"].as_array().unwrap();
    let others = raw["nonBuildingOutlines"].as_array().unwrap();
    let note = &raw["meta"]["buildings"]["notBuildings"];
    let values: Vec<&str> = note["values"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(values, ["roof", "ship"]);

    // the listed outlines are the city definition's, row for row.
    let config: Value = serde_json::from_slice(&std::fs::read(p.repo_root.join("scripts/world-data/cities/sydney.json")).unwrap()).unwrap();
    let rows = config["structuresNotBuildings"]["records"].as_array().unwrap();
    assert_eq!(rows.iter().map(|r| r["osm"].as_str().unwrap()).collect::<Vec<_>>(), ["way/382401361", "way/156584774"]);
    assert_eq!(note["listed"].as_array().unwrap().len(), rows.len());
    let listed: Vec<String> = rows.iter().map(|r| r["osm"].as_str().unwrap().trim_start_matches("way/").to_string()).collect();

    // no building record is one of them, and the loader holds none.
    for r in records {
        let id = RecordId::deserialize_key(&r["id"]);
        assert!(!values.contains(&r["building"].as_str().unwrap()), "building {id} is a {}", r["building"]);
        assert!(!listed.contains(&id), "building {id} is a listed structure");
    }
    let other_ids: std::collections::HashSet<String> = others.iter().map(|r| RecordId::deserialize_key(&r["id"])).collect();
    assert_eq!(other_ids.len(), others.len(), "outline ids repeat");
    for b in &city.buildings {
        assert!(!other_ids.contains(&b.id) && !values.contains(&b.tags.building.as_str()), "the loader holds {} ({})", b.id, b.tags.building);
    }
    assert!(!city.buildings.iter().any(|b| b.tags.name.contains("Pylon")), "a pylon outline is a building");

    // every record of the list says why it is there and keeps a record's fields.
    let (mut by_tag, mut by_list) = (0, 0);
    let count = |v: &str| others.iter().filter(|r| r["building"] == v).count();
    for r in others {
        let id = RecordId::deserialize_key(&r["id"]);
        for key in ["name", "addr", "building", "amenity"] {
            assert!(r[key].is_string(), "outline {id}: {key}");
        }
        let n = r["points"].as_array().unwrap().len();
        assert!(r["area"].is_u64() && n >= 6 && n % 2 == 0, "outline {id}");
        assert_eq!(r.get("height").is_some(), r.get("heightSource").is_some(), "outline {id}");
        match r["why"].as_str() {
            Some("tag") => {
                assert!(values.contains(&r["building"].as_str().unwrap()) && !listed.contains(&id), "outline {id} is a {}", r["building"]);
                by_tag += 1;
            }
            Some("listed") => {
                assert!(listed.contains(&id) && r["reason"].as_str().is_some_and(|s| !s.is_empty()), "outline {id}");
                by_list += 1;
            }
            other => panic!("outline {id}: why is {other:?}"),
        }
    }
    assert_eq!((count("roof"), count("ship"), by_tag, by_list), (292, 4, 296, 2));
    assert_eq!(others.len() as u64, raw["meta"]["counts"]["nonBuildingOutlines"].as_u64().unwrap());
    assert_eq!((note["counts"]["byWhy"]["tag"].as_u64(), note["counts"]["byWhy"]["listed"].as_u64()), (Some(296), Some(2)));
    // the two pylon outlines keep what OpenStreetMap says of them: name and height tag.
    for (id, name) in [("382401361", "Sydney Harbour Bridge - South Pylons"), ("156584774", "Sydney Harbour Bridge - North Pylons")] {
        let r = others.iter().find(|r| RecordId::deserialize_key(&r["id"]) == id).unwrap_or_else(|| panic!("{name} is not in the list"));
        assert_eq!((r["name"].as_str(), r["building"].as_str(), r["heightSource"].as_str()), (Some(name), Some("yes"), Some("osm:height")));
    }
    // what stays a building: the Opera House, the stadium and grandstands, and the sites.
    assert!(records.iter().any(|r| r["id"] == "r9596872" && r["name"] == "Sydney Opera House"));
    assert_eq!(records.iter().filter(|r| r["building"] == "stadium" || r["building"] == "grandstand").count(), 9);
    assert_eq!(records.iter().filter(|r| r["building"] == "construction").count(), 14);
}

#[test]
fn the_simulations_reader_finds_sydneys_tags() {
    let p = paths();
    let raw = raw(&p);
    let sim = SimSource::load(&p).unwrap();
    let records = raw["roads"].as_array().unwrap();
    assert_eq!(sim.roads.len(), records.len());
    assert_eq!(sim.signals.len() as u64, raw["meta"]["counts"]["signals"].as_u64().unwrap());
    // one-way ways, and every roundabout among them (the record's `junction`).
    let forward = sim.roads.iter().filter(|r| r.oneway == Oneway::Forward).count();
    assert!(forward > 2000, "{forward} one-way ways");
    let mut roundabouts = 0;
    for (r, rec) in sim.roads.iter().zip(records) {
        assert_eq!(r.id, RecordId::deserialize_key(&rec["id"]));
        if rec.get("junction").and_then(Value::as_str) == Some("roundabout") {
            roundabouts += 1;
            assert_ne!(r.oneway, Oneway::Both, "roundabout {} is two-way", r.id);
        }
        // `lanes` is the way's own tag or nothing: no class default in the file.
        assert_eq!(r.lanes.map(|l| l as u64), rec.get("lanes").and_then(Value::as_u64), "road {}", r.id);
        // the sidewalk tag, with the per-side keys folded into it.
        assert_eq!(r.sidewalk, rec["sidewalk"].as_str().unwrap());
        if rec.get("sidewalkFolded").is_some() {
            assert!(!r.sidewalk.is_empty() && ["sidewalk:left", "sidewalk:right", "sidewalk:both"].iter().any(|k| rec.get(*k).is_some()), "road {}", r.id);
        }
    }
    assert!(roundabouts > 50, "{roundabouts} roundabout ways");
    assert!(sim.roads.iter().any(|r| r.lanes.is_none() && standards::is_vehicle_way(&r.highway)));
    assert!(sim.roads.iter().any(|r| r.sidewalk == "separate") && sim.roads.iter().any(|r| r.sidewalk == "both"));
    // posted limits are OpenStreetMap's: bare numbers, which the standards reader takes as km/h.
    let posted: Vec<&str> = sim.roads.iter().map(|r| r.maxspeed.as_str()).filter(|m| !m.is_empty()).collect();
    assert!(posted.len() > 2000 && posted.iter().all(|m| !m.contains("mph")), "{} posted limits", posted.len());
    assert_eq!(standards::parse_speed_limit_kmh("40"), standards::parse_speed_limit_kmh("40 km/h"));
}

/// A record id as the loaders key it (`RecordId::key`).
trait DeserializeKey {
    fn deserialize_key(v: &Value) -> String;
}

impl DeserializeKey for RecordId {
    fn deserialize_key(v: &Value) -> String {
        serde_json::from_value::<RecordId>(v.clone()).unwrap().key()
    }
}
