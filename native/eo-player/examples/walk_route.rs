//! Writes a city's tracked walk route (`native/shots/<city>-walk.json`):
//! one named street of the city file chained through the walk corridor of
//! `scripts/world-data/cities/<city>.json`, a waypoint at every vertex, on
//! the footway the drawn-street plan has beside it where it has one
//! (`eo_player::walk_route`), and its NOTICE beside it
//! (`native/shots/<city>-walk.NOTICE.txt`: source, licence, attribution and
//! the digests of the inputs and of the route). The city is the process's
//! (`EO_CITY`).
//!
//!   EO_CITY=sydney cargo run --release -p eo-player --example walk_route -- --street "George Street" --heading 0            # print the route
//!   EO_CITY=sydney cargo run --release -p eo-player --example walk_route -- --street "George Street" --heading 0 --write    # and write the tracked file and its NOTICE
//!   EO_CITY=sydney cargo run --release -p eo-player --example walk_route -- --street "George Street" --heading 0 --out DIR  # write both into a scratch folder
//!
//! The plan is built in this process's pedestrian-streets state (eo-structures
//! `contract::pedestrian_streets`; Sydney's tracked route is written with
//! `EO_PEDESTRIAN_STREETS=1`), and the NOTICE records it.

use anyhow::{Context, Result, anyhow};
use eo_player::walk_route::{self, Claim, Corridor, Text};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // --pedestrian-streets / --no-pedestrian-streets, as the game reads them (the environment otherwise).
    eo_structures::contract::apply_pedestrian_switches(&args);
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let street = value("--street").ok_or_else(|| anyhow!("--street NAME (a street of the city file)"))?;
    let heading_deg: f64 = value("--heading").ok_or_else(|| anyhow!("--heading DEGREES (0 north, 90 east)"))?.parse()?;
    let paths = eo_data::DataPaths::discover()?;
    let id = paths.city.to_string();
    let source = eo_data::city::street_contract().ok_or_else(|| anyhow!("city {id} has no drawn-street contract"))?;
    let city = eo_data::City::load(&paths)?;
    let config_path = format!("scripts/world-data/cities/{id}.json");
    let config: serde_json::Value = serde_json::from_slice(&std::fs::read(paths.repo_root.join(&config_path)).with_context(|| config_path.clone())?)?;
    let b = &config["streets"]["walkCorridor"];
    let num = |k: &str| b[k].as_f64().ok_or_else(|| anyhow!("{config_path}: streets.walkCorridor.{k}"));
    let corridor = Corridor { min_lat: num("minLat")?, max_lat: num("maxLat")?, min_lon: num("minLon")?, max_lon: num("maxLon")? };
    let name = b["name"].as_str().ok_or_else(|| anyhow!("{config_path}: streets.walkCorridor.name"))?.to_string();
    let contract_path = source.file(&paths.city, &paths.repo_root);
    let eo_structures::contract::Loaded { options, city: sc, .. } = eo_structures::contract::load_file(&contract_path, &eo_structures::contract::option_edits(source))?;
    let plan = eo_street::plan::build_plan(&sc, &options);
    let raw: serde_json::Value = serde_json::from_slice(&eo_data::read_maybe_gzip(&paths.city.file(&paths.repo_root, "city.json.gz"))?)?;
    let rel = |p: &std::path::Path| p.strip_prefix(&paths.repo_root).unwrap_or(p).to_string_lossy().replace('\\', "/");
    let text = Text {
        city: id.clone(),
        name,
        what: format!("{street} through the walk corridor of {config_path} (streets.walkCorridor), walked along the heading: every vertex of its at-grade records in the city file, in order. A waypoint that claims a footway is the middle of the footway the drawn-street plan has beside that vertex; one that claims an undrawn centreline is the vertex itself, of a way the contract does not draw; a connector joins two records that share no vertex and is inferred, not surveyed."),
        source: format!(
            "Written by `cargo run --release -p eo-player --example walk_route -- --street \"{street}\" --heading {heading_deg} --write` from {} and the plan of {}; `cargo test --release -p eo-player --test sydney_first_walk` holds the file to that command's output. Contains information from OpenStreetMap, (c) OpenStreetMap contributors, Open Database License 1.0 (see the NOTICE files beside the two source files).",
            rel(&paths.city.file(&paths.repo_root, "city.json.gz")),
            rel(&contract_path)
        ),
        frame: raw["meta"]["frame"].as_str().unwrap_or_default().to_string(),
    };
    let route = walk_route::generate(&text, &city, &street, heading_deg, corridor, &plan, &sc, &options)?;
    println!("{}: {} legs, {} waypoints", route.name, route.legs.len(), route.waypoints.len());
    for (i, l) in route.legs.iter().enumerate() {
        let n = |c: Claim| route.waypoints.iter().filter(|w| w.leg == i && w.claims == c).count();
        println!(
            "  leg {i}: {} {} {:.1} m, {}; waypoints: {} on a footway, {} on a drawn way's centreline, {} on a pedestrian street, {} on an undrawn centreline, {} on a connector",
            l.way.as_deref().unwrap_or("(no record)"),
            l.highway,
            l.length_m,
            if l.drawn { "drawn" } else { "NOT DRAWN" },
            n(Claim::Footway),
            n(Claim::Carriageway),
            n(Claim::PedestrianStreet),
            n(Claim::UndrawnCentreline),
            n(Claim::Connector)
        );
    }
    let worst = route.waypoints.iter().filter_map(|w| walk_route::claim_distance(&route, w, &plan, &sc, &options)).map(|d| d.0).fold(0.0, f64::max);
    println!("  path {:.1} m; the furthest a waypoint lies from the line it claims: {worst:.2} m", eo_player::routes::polyline_length(&route.path()));
    let bytes = route.to_bytes()?;
    println!("{}", eo_structures::contract::pedestrian_streets_line());
    let notice = walk_route::notice(&route, &bytes, &walk_route::Provenance::read(&paths, &contract_path)?, eo_structures::contract::pedestrian_streets());
    let out = if args.iter().any(|a| a == "--write") {
        Some((walk_route::tracked_file(&id), walk_route::notice_file(&id)))
    } else {
        value("--out").map(|d| (std::path::Path::new(&d).join(format!("{id}-walk.json")), std::path::Path::new(&d).join(format!("{id}-walk.NOTICE.txt"))))
    };
    if let Some((out, notice_out)) = out {
        std::fs::write(&out, &bytes).with_context(|| out.display().to_string())?;
        std::fs::write(&notice_out, notice.as_bytes()).with_context(|| notice_out.display().to_string())?;
        println!("wrote {} ({} bytes, sha256 {}) and {}", out.display(), bytes.len(), eo_player::sha256::hex(&bytes), notice_out.display());
    }
    Ok(())
}
