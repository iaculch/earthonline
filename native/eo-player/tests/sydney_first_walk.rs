//! The first walk of Sydney's tracked route (`native/shots/sydney-walk.json`:
//! George Street from just south of Martin Place north to Circular Quay), in
//! Rapier, with what is under the feet at every step by kind of surface.
//!
//! * the tracked file and its NOTICE are byte for byte what their generator
//!   writes from the city file and the contract, the digests the NOTICE
//!   records are the ones the data builders recorded, and the route's box is
//!   the walk corridor of `scripts/world-data/cities/sydney.json`;
//! * every waypoint lies where it claims: how far each is from its line is
//!   measured and held to what the claim allows, never snapped;
//! * the walk: never under the ground collider, never in a building's
//!   reach, grounded, never held, no change of height over the table's
//!   kerb; and on the stretches between footway waypoints no step on the
//!   terrain and none on a vehicle carriageway outside a crossing;
//! * the same walk in the world without streets (the terrain, as
//!   `--no-streets` gives) fails that surface bar: the control.
//!
//! The bars are held in the world with pedestrian streets ON (the
//! contract's declared flush classes drawn, as `--pedestrian-streets` or
//! `EO_PEDESTRIAN_STREETS=1` gives; the fixture sets the switch itself and
//! builds both states in this one process). Every bar is the one stated
//! before the first run; none is pinned. A bar that is not met is printed
//! as NOT MET with its causes and the test FAILS on purpose: George
//! Street's mall (class `pedestrian`) has no width tag, so the builder
//! holds it out of the contract and it is not drawn even with pedestrian
//! streets on (the width is the owner's decision), the stretches with no
//! record are not drawn, and the drawn footways have holes the walker
//! falls into and cannot leave. The same walk with pedestrian streets off
//! (the default) must reproduce the stage 5 run exactly, count for count.
//! A footway is counted apart from a pedestrian street's surface. It checks
//! where a body stands; it says nothing about how a street looks.
//!
//!   cargo test --release -p eo-player --test sydney_first_walk -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_player::routes::WalkPilot;
use eo_player::street_ground::StreetGround;
use eo_player::walk_route::{self, Claim, KindHistogram, SurfaceKind, SurfaceKinds, WalkRouteFile};
use eo_player::world::{self, BuildingSet, CollisionWorld, ElevationGround};
use eo_player::Player;
use eo_street::StreetWorld;
use eo_structures::contract;
use glam::DVec3;
use std::sync::{Arc, Once, OnceLock};

/// How near the drawn surface the feet must be to stand on it: the
/// tolerance `tests/collision.rs` holds a walker on a kerb to.
const STAND_M: f64 = 0.03;

struct Fx {
    paths: eo_data::DataPaths,
    city: eo_data::City,
    elevation: Arc<eo_data::ElevationGrid>,
    buildings: Arc<BuildingSet>,
    /// The street world with pedestrian streets off (the default; built with the kill switch set).
    off: Arc<StreetWorld>,
    /// ... and with them on (built with the opt-in set).
    on: Arc<StreetWorld>,
    kinds_off: SurfaceKinds,
    kinds_on: SurfaceKinds,
    route: WalkRouteFile,
    curb_standard_m: f64,
}

/// The street world as the game loads it with pedestrian streets on
/// (`keep`) or killed, the switch set for the one load and given back to
/// the environment after.
fn street_world(paths: &eo_data::DataPaths, c: &eo_data::City, elevation: &Arc<eo_data::ElevationGrid>, keep: bool) -> Arc<StreetWorld> {
    contract::set_pedestrian_switches(keep, !keep);
    let source = StreetContract::CityFile(city::STREET_CONTRACT_KIND);
    let contract::Loaded { options: o, city: sc, flush_highways, flush_stripped, .. } = contract::load_file(&source.file(&paths.city, &paths.repo_root), &contract::option_edits(source)).unwrap();
    contract::set_pedestrian_switches(false, false);
    assert!(!flush_highways.is_empty(), "Sydney's contract declares a flush class");
    assert_eq!(flush_stripped > 0, !keep, "the strip runs only with pedestrian streets off");
    let rings = c.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
    let open_lift = o.open_ground_lift;
    Arc::new(StreetWorld::build(o, sc, eo_street::Terrain { grid: elevation.clone(), carpet_lift: open_lift }, eo_street::BuildingIndex::new(rings)))
}

fn fx() -> &'static Fx {
    static ONCE: Once = Once::new();
    // before anything reads the city: one process, one city.
    ONCE.call_once(|| unsafe { std::env::set_var("EO_CITY", city::SYDNEY) });
    static FX: OnceLock<Fx> = OnceLock::new();
    FX.get_or_init(|| {
        let paths = eo_data::DataPaths::discover().unwrap();
        let c = eo_data::City::load(&paths).unwrap();
        let elevation = Arc::new(eo_data::ElevationGrid::load(&paths).unwrap());
        let lift: serde_json::Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../eo-assets/data/authored-placement.json")).unwrap()).unwrap();
        let buildings = Arc::new(BuildingSet::from_city(&c, lift["constructionLiftM"].as_f64().unwrap()));
        let off = street_world(&paths, &c, &elevation, false);
        let on = street_world(&paths, &c, &elevation, true);
        let (kinds_off, kinds_on) = (SurfaceKinds::new(&off), SurfaceKinds::new(&on));
        let route = walk_route::load(city::SYDNEY).unwrap().expect("native/shots/sydney-walk.json");
        let curb_standard_m = eo_data::CaStandards::load(&paths).unwrap().metric("curb-height-sf-standard").unwrap();
        Fx { paths, city: c, elevation, buildings, off, on, kinds_off, kinds_on, route, curb_standard_m }
    })
}

impl Fx {
    fn with_streets(&self, street: &Arc<StreetWorld>) -> CollisionWorld {
        CollisionWorld::new(Arc::new(StreetGround::new(street.clone(), None)), self.buildings.clone(), 4)
    }
    /// The world `--no-streets` gives: the terrain.
    fn without_streets(&self) -> CollisionWorld {
        CollisionWorld::new(Arc::new(ElevationGround(self.elevation.clone())), self.buildings.clone(), 4)
    }
}

/// The OpenStreetMap ways the plan of `w` draws.
fn drawn_ways(w: &StreetWorld) -> std::collections::BTreeSet<String> {
    w.plan.entries.iter().flat_map(|e| e.pieces.iter()).filter_map(|&p| w.city.segments[p].street_id.as_deref().and_then(eo_data::street_contract::way_of_street_id).map(str::to_string)).collect()
}

/// The tracked file is what `examples/walk_route.rs` writes: generated again
/// from the city file and the contract's plan it is the same route and the
/// same bytes, and its box and name are the walk corridor's. Its NOTICE is
/// what the same command writes, and the digests it records for the city
/// file and the contract are the ones their own builders recorded. The file
/// is written with pedestrian streets on (`EO_PEDESTRIAN_STREETS=1`, which
/// the NOTICE records), so it is generated again in that state; the route
/// the default state (pedestrian streets off) generates is held to it too
/// and printed where it differs.
#[test]
fn the_tracked_route_is_what_its_generator_writes() {
    let fx = fx();
    let r = &fx.route;
    let text = walk_route::Text { city: r.city.clone(), name: r.name.clone(), what: r.what.clone(), source: r.source.clone(), frame: r.frame.clone() };
    let on = &fx.on;
    assert!(on.plan.entries.iter().any(|e| e.flush), "pedestrian streets on draw a flush run");
    let again = walk_route::generate(&text, &fx.city, &r.street, r.heading_deg, r.corridor.clone(), &on.plan, &on.city, &on.o).unwrap();
    assert_eq!(&again, r, "native/shots/sydney-walk.json is not what the generator writes from the tracked city file and contract with pedestrian streets on");
    {
        let w = &fx.off;
        let off = walk_route::generate(&text, &fx.city, &r.street, r.heading_deg, r.corridor.clone(), &w.plan, &w.city, &w.o).unwrap();
        let moved: Vec<String> = off.waypoints.iter().zip(&r.waypoints).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| format!("waypoint {i}: off {a:?}, on {b:?}")).collect();
        println!("the route with pedestrian streets off: {} legs, {} waypoints; {} waypoints differ from the tracked (on) route {moved:?}", off.legs.len(), off.waypoints.len(), moved.len());
        assert_eq!(&off, r, "with pedestrian streets off the generator writes another route: {moved:?}");
    }
    let bytes = std::fs::read(walk_route::tracked_file(city::SYDNEY)).unwrap();
    assert_eq!(again.to_bytes().unwrap(), bytes, "the file's bytes");
    // the NOTICE beside it: regenerated, the same bytes; it names the route's own digest and each input's, and the state.
    let contract = StreetContract::CityFile(city::STREET_CONTRACT_KIND).file(&fx.paths.city, &fx.paths.repo_root);
    let provenance = walk_route::Provenance::read(&fx.paths, &contract).unwrap();
    let notice = std::fs::read_to_string(walk_route::notice_file(city::SYDNEY)).expect("native/shots/sydney-walk.NOTICE.txt");
    assert_eq!(walk_route::notice(&again, &bytes, &provenance, true), notice, "native/shots/sydney-walk.NOTICE.txt is not what the generator writes: run the Rebuild line it gives");
    assert!(notice.contains("Plan state:    pedestrian streets on (EO_PEDESTRIAN_STREETS=1)"), "the NOTICE records the state");
    assert!(notice.contains(&format!("Output sha256: {} (sydney-walk.json, {} bytes)", eo_player::sha256::hex(&bytes), bytes.len())));
    for needed in ["OpenStreetMap contributors", "Open Database License (ODbL) 1.0", "Source sha256: ", "Derivative Database"] {
        assert!(notice.contains(needed), "the NOTICE does not say {needed:?}");
    }
    // the digests are the ones the Python builders wrote into the NOTICE of each data file (another implementation of the hash),
    // and the extract is the one the city file's NOTICE names.
    for (file, kind) in [("city.json.gz", "city.NOTICE.txt"), (city::STREET_CONTRACT_KIND, "street-city.NOTICE.txt")] {
        let data = fx.paths.city.file(&fx.paths.repo_root, file);
        let digest = eo_player::sha256::hex(&std::fs::read(&data).unwrap());
        let theirs = std::fs::read_to_string(fx.paths.city.file(&fx.paths.repo_root, kind)).unwrap();
        assert!(theirs.contains(&format!("Output sha256: {digest} ")), "{} is not the file its NOTICE records", data.display());
        assert!(notice.contains(&format!("sha256 {digest})")), "the route's NOTICE does not record {}", data.display());
        assert!(theirs.contains(&format!("Source sha256: {} ", provenance.extract.sha256)), "{kind} names another extract");
    }
    assert_eq!(provenance.inputs.len(), 4);
    let cfg: serde_json::Value = serde_json::from_slice(&std::fs::read(fx.paths.repo_root.join("scripts/world-data/cities/sydney.json")).unwrap()).unwrap();
    let b = &cfg["streets"]["walkCorridor"];
    assert_eq!((b["name"].as_str(), b["minLat"].as_f64(), b["maxLat"].as_f64(), b["minLon"].as_f64(), b["maxLon"].as_f64()), (Some(r.name.as_str()), Some(r.corridor.min_lat), Some(r.corridor.max_lat), Some(r.corridor.min_lon), Some(r.corridor.max_lon)));
    let raw: serde_json::Value = serde_json::from_slice(&eo_data::read_maybe_gzip(&fx.paths.city.file(&fx.paths.repo_root, "city.json.gz")).unwrap()).unwrap();
    assert_eq!(raw["meta"]["frame"].as_str(), Some(r.frame.as_str()), "the frame is the city file's");
    // every leg with a way names a record of the city file of that street, and a drawn leg a way the contract draws.
    let drawn = eo_data::street_contract::drawn_way_ids(&fx.paths).unwrap().expect("Sydney has a contract");
    for l in &r.legs {
        match &l.way {
            Some(w) => {
                assert!(fx.city.roads.iter().any(|x| x.name == r.street && eo_data::sim_source::way_of_road_id(&x.id) == w), "way {w} is no record of {}", r.street);
                assert_eq!(l.drawn, drawn.contains(w), "way {w}");
            }
            None => assert!(!l.drawn && l.highway == "connector"),
        }
    }
}

/// Every waypoint lies where it claims, in the world with pedestrian
/// streets on (the state the tracked file is written in). A footway
/// waypoint is no further from its way's plan centreline than the middle of
/// that way's footway; any other is its centreline point, to the file's
/// rounding. The furthest of each kind is printed. The bar that every
/// footway waypoint has a drawn footway under it (stage 5 pinned it at 6
/// misses; the bar is 0) is held here: a miss is printed as NOT MET with the
/// place and what is drawn there, and the test fails.
#[test]
fn every_waypoint_lies_where_it_claims() {
    let fx = fx();
    let (r, w) = (&fx.route, &fx.on);
    let mut worst = std::collections::BTreeMap::new();
    let mut footway_without = vec![];
    for (i, p) in r.waypoints.iter().enumerate() {
        let (d, allowed) = walk_route::claim_distance(r, p, &w.plan, &w.city, &w.o).unwrap_or_else(|| panic!("waypoint {i} claims a footway of way {:?}, which the plan does not have there", r.legs[p.leg].way));
        assert!(d <= allowed, "waypoint {i} ({}, {}) lies {d:.3} m from the line it claims ({:?}, way {:?}); the claim allows {allowed:.3} m", p.x, p.z, p.claims, r.legs[p.leg].way);
        let e = worst.entry(format!("{:?}", p.claims)).or_insert((0usize, 0.0f64));
        *e = (e.0 + 1, e.1.max(d));
        if p.claims == Claim::Footway && !matches!(w.paved_layer_at(p.x, p.z), Some(eo_street::Layer::Sidewalk | eo_street::Layer::CurbTop | eo_street::Layer::Ramp)) {
            footway_without.push((i, p.x, p.z, w.paved_layer_at(p.x, p.z)));
        }
        // a waypoint claims what its leg is.
        let leg = &r.legs[p.leg];
        assert_eq!(matches!(p.claims, Claim::Footway | Claim::Carriageway | Claim::PedestrianStreet), leg.drawn, "waypoint {i}");
        assert_eq!(p.claims == Claim::Connector, leg.way.is_none(), "waypoint {i}");
    }
    for (claim, (n, d)) in &worst {
        println!("{n} waypoints claim {claim}: the furthest lies {d:.3} m from its line");
    }
    let off_count = r.waypoints.iter().filter(|p| p.claims == Claim::Footway && !matches!(fx.off.paved_layer_at(p.x, p.z), Some(eo_street::Layer::Sidewalk | eo_street::Layer::CurbTop | eo_street::Layer::Ramp))).count();
    println!(
        "bar, every footway waypoint has a drawn footway under it: {} ({} of {} have none with pedestrian streets on; {off_count} with them off): {footway_without:?}",
        if footway_without.is_empty() { "met" } else { "NOT MET" },
        footway_without.len(),
        worst.get("Footway").map_or(0, |x| x.0)
    );
    let causes: Vec<String> = footway_without
        .iter()
        .map(|(i, x, z, l)| format!("waypoint {i} ({x:.1}, {z:.1}) of way {}: {}", r.legs[r.waypoints[*i].leg].way.as_deref().unwrap_or("-"), l.map_or("nothing drawn (a hole in the footway's surface)".to_string(), |l| format!("{l:?} drawn (the waypoint stands in a junction)"))))
        .collect();
    for c in &causes {
        println!("NOT MET: {c}");
    }
    assert!(footway_without.is_empty(), "NOT MET: {} footway waypoints have no drawn footway under them:\n{}", footway_without.len(), causes.join("\n"));
}

#[derive(Debug)]
struct Stall {
    at: [f64; 3],
    /// The waypoint walked toward.
    toward: usize,
    /// How far above the feet the drawn surface at that place is; None with no drawn surface there.
    surface_m: Option<f64>,
    /// How far above the feet the street world's surface at the waypoint walked toward is.
    around_m: f64,
}

#[derive(Default, Debug)]
struct Walk {
    steps: usize,
    finished: bool,
    /// Where the walker was held for 5 s and carried on.
    stalls: Vec<Stall>,
    grounded: usize,
    min_floor_gap: f64,
    length_m: f64,
    /// Steps between two waypoints that both claim a footway, by kind.
    footway_stretch: KindHistogram,
    /// Every other step, by kind.
    elsewhere: KindHistogram,
    /// Steps off a drawn street (terrain), by the leg walked toward.
    terrain_by_leg: std::collections::BTreeMap<usize, usize>,
    /// Every step by kind, by the leg walked toward.
    by_leg: std::collections::BTreeMap<usize, KindHistogram>,
    /// Places of the footway stretches with a step on the terrain or on a carriageway outside a crossing (the first of each run).
    off_at: Vec<(SurfaceKind, [f64; 2])>,
    /// The largest change of the feet's height from one grounded step to the next grounded step (a fall between them counts whole), and where.
    worst_height_step: f64,
    worst_height_at: [f64; 2],
}

/// Walk the route in `world` as `tests/collision.rs` does (never under the
/// ground collider, never in a building's reach; a waypoint not reached in
/// 5 s is counted with its place and the walker carried to it), and count
/// what the street world `street` has under the feet.
fn walk(fx: &Fx, street: &StreetWorld, kinds: &SurfaceKinds, world: &mut CollisionWorld) -> Walk {
    let route = fx.route.path();
    let wp = &fx.route.waypoints;
    let start = DVec3::new(route[0][0], world.ground.ground_y(route[0][0], route[0][1]), route[0][1]);
    world.load_blocking(start, world::LOAD_RADIUS_M);
    // on the walkable surface the collider has there: the street lies above the ground carpet under it.
    let start = DVec3::new(start.x, world.surface_y(start.x, start.z), start.z);
    let mut player = Player::new(start, 0.0);
    let mut pilot = WalkPilot::new(route.clone(), false);
    let mut r = Walk { min_floor_gap: f64::MAX, ..Default::default() };
    let mut last_progress = (0usize, start);
    let mut last = (start, false);
    for step in 0..60 * 60 * 30 {
        let input = pilot.input(&mut player, world);
        if pilot.done() {
            r.finished = true;
            break;
        }
        let before = player.character.feet();
        player.fixed_step(world, &input);
        let feet = player.character.feet();
        world.pump(feet);
        r.steps += 1;
        r.length_m += (feet - before).length();
        let grounded = player.character.grounded;
        if grounded {
            if last.1 && (feet.y - last.0.y).abs() > r.worst_height_step {
                (r.worst_height_step, r.worst_height_at) = ((feet.y - last.0.y).abs(), [feet.x, feet.z]);
            }
            last = (feet, true);
        }
        let floor_gap = feet.y - world.floor_y(feet.x, feet.z);
        r.min_floor_gap = r.min_floor_gap.min(floor_gap);
        assert!(floor_gap > -STAND_M, "step {step}: feet {feet:?} {floor_gap:.3} m under the ground collider");
        for set in world.prisms_near(feet.x, feet.z, 2.0) {
            for b in set.iter() {
                let c = player.character.position;
                if c.y + player.character.half_extent_y() <= b.base_y || c.y - player.character.half_extent_y() >= b.top_y {
                    continue;
                }
                assert!(!world::point_in_ring(feet.x, feet.z, &b.ring), "step {step}: {feet:?} inside a building");
            }
        }
        r.grounded += usize::from(grounded);
        let kind = kinds.at(street, feet.x, feet.y, feet.z, STAND_M);
        let to = pilot.next.min(wp.len() - 1);
        r.by_leg.entry(wp[to].leg).or_default().add(kind);
        if wp[to].claims == Claim::Footway && wp[to.saturating_sub(1)].claims == Claim::Footway {
            r.footway_stretch.add(kind);
            if matches!(kind, SurfaceKind::Terrain | SurfaceKind::Carriageway) && r.off_at.last().is_none_or(|q| q.0 != kind || (q.1[0] - feet.x).hypot(q.1[1] - feet.z) > 1.0) {
                r.off_at.push((kind, [feet.x, feet.z]));
            }
        } else {
            r.elsewhere.add(kind);
            if kind == SurfaceKind::Terrain {
                *r.terrain_by_leg.entry(wp[to].leg).or_default() += 1;
            }
        }
        if (feet - last_progress.1).length() > 1.0 {
            last_progress = (step, feet);
        } else if step - last_progress.0 > 300 {
            // held for 5 s: counted with its place, and the walker is carried to the waypoint it was walking toward.
            let to = route[pilot.next.min(route.len() - 1)];
            r.stalls.push(Stall { at: [feet.x, feet.y, feet.z], toward: pilot.next, surface_m: street.paved_at(feet.x, feet.z).map(|y| y - feet.y), around_m: street.surface_at(to[0], to[1], None) - feet.y });
            let on = DVec3::new(to[0], world.surface_y(to[0], to[1]), to[1]);
            world.load_blocking(on, world::LOAD_RADIUS_M);
            player.character.teleport_feet(DVec3::new(on.x, world.surface_y(on.x, on.z), on.z));
            last_progress = (step, on);
            last = (on, false);
        }
    }
    r
}

fn say(fx: &Fx, what: &str, r: &Walk) {
    println!(
        "{what}: {} steps, {:.0} m, finished {}, held and carried on {} times, grounded {:.1} %, min gap to the ground collider {:.3} m, largest height change between grounded steps {:.3} m at ({:.1}, {:.1})",
        r.steps,
        r.length_m,
        r.finished,
        r.stalls.len(),
        r.grounded as f64 * 100.0 / r.steps.max(1) as f64,
        r.min_floor_gap,
        r.worst_height_step,
        r.worst_height_at[0],
        r.worst_height_at[1]
    );
    for h in &r.stalls {
        let w = &fx.route.waypoints[h.toward.min(fx.route.waypoints.len() - 1)];
        let l = &fx.route.legs[w.leg];
        println!("  held at ({:.1}, {:.1}) walking toward waypoint {} ({:?}, {}): the drawn surface there is {}, the surface at the waypoint {:.2} m above the feet", h.at[0], h.at[2], h.toward, w.claims, l.way.as_deref().map_or("no record".to_string(), |x| format!("way {x}")), h.surface_m.map_or("none".to_string(), |d| format!("{d:.2} m above the feet")), h.around_m);
    }
    println!("  between footway waypoints ({} steps): {}", r.footway_stretch.total(), r.footway_stretch);
    println!("  elsewhere ({} steps): {}", r.elsewhere.total(), r.elsewhere);
    println!("  between footway waypoints, on the terrain or on a carriageway outside a crossing at {:?}", r.off_at.iter().map(|(k, p)| format!("{} ({:.1}, {:.1})", k.name(), p[0], p[1])).collect::<Vec<_>>());
}

/// The stage 5 run with pedestrian streets off (2026-11-25), which the
/// default state must reproduce exactly: steps, times held, the largest
/// height step, and the steps by kind between footway waypoints and
/// elsewhere (footway, verge, pedestrian street, carriageway in a crossing,
/// carriageway outside one, drawn surface not stood on, terrain).
const OFF_STEPS: usize = 34_020;
const OFF_HELD: usize = 4;
const OFF_WORST_HEIGHT_STEP: &str = "0.689";
const OFF_FOOTWAY_STRETCH: [usize; 7] = [7695, 0, 0, 917, 0, 122, 1024];
const OFF_ELSEWHERE: [usize; 7] = [598, 73, 0, 421, 337, 358, 22_475];

fn counts(h: &KindHistogram) -> [usize; 7] {
    SurfaceKind::ALL.map(|k| h.of(k))
}

/// The walk, start to end, with pedestrian streets on. The bars, stated
/// before the first run (2026-11-25) and held here as stated (stage 5
/// pinned the first run's counts; the pins are gone):
///
/// 1. it finishes without being held, grounded, never under the collider
///    or in a building, and the height of the feet never changes between
///    two grounded steps by more than the table's kerb plus the standing
///    tolerance (0.152 + 0.03 m);
/// 2. between two footway waypoints every step is on a drawn surface and
///    stood on: none on the terrain, none on a vehicle carriageway outside
///    a crossing, none on a drawn surface the feet are not on;
/// 3. the whole route is on a drawn surface: no step on the terrain;
/// 4. the control: in the world without streets bar 2 fails, no step
///    between footway waypoints stands on a drawn surface, and no step
///    stands on a pedestrian street's surface, so the counts are the
///    street's;
/// 5. pedestrian streets: every George Street record of the route is
///    drawn, and on every drawn leg of the class `pedestrian` the walker
///    stands on the pedestrian street's surface and never on the terrain.
///
/// And with pedestrian streets off the walk is the stage 5 run exactly.
/// Every bar not met is printed as NOT MET with its causes and the test
/// fails at the end, after every bar is measured.
#[test]
fn walks_george_street_from_martin_place_to_circular_quay() {
    let fx = fx();
    let route = &fx.route;
    println!("{}: {} legs, {} waypoints, {:.0} m", route.name, route.legs.len(), route.waypoints.len(), eo_player::routes::polyline_length(&route.path()));
    let drawn_on = drawn_ways(&fx.on);
    let leg_drawn = |l: &walk_route::Leg| l.way.as_ref().is_some_and(|w| drawn_on.contains(w));
    let (drawn_m, all_m) = (route.legs.iter().filter(|l| leg_drawn(l)).map(|l| l.length_m).sum::<f64>(), route.legs.iter().map(|l| l.length_m).sum::<f64>());
    let undrawn: Vec<String> = route.legs.iter().filter(|l| !leg_drawn(l)).map(|l| format!("{} ({}, {:.0} m)", l.way.as_deref().map_or("a connector with no record".to_string(), |w| format!("way {w}")), l.highway, l.length_m)).collect();
    println!("  with pedestrian streets on the contract draws {drawn_m:.0} of {all_m:.0} m of the route's legs; NOT DRAWN: {}", undrawn.join("; "));

    let r = walk(fx, &fx.on, &fx.kinds_on, &mut fx.with_streets(&fx.on));
    say(fx, "pedestrian streets on, with streets", &r);
    let off = walk(fx, &fx.off, &fx.kinds_off, &mut fx.with_streets(&fx.off));
    say(fx, "pedestrian streets off (the default), with streets", &off);
    let control = walk(fx, &fx.on, &fx.kinds_on, &mut fx.without_streets());
    say(fx, "control without streets (the terrain), counted against the street world with pedestrian streets on", &control);
    let mut not_met: Vec<String> = vec![];
    let met = |b: bool| if b { "met" } else { "NOT MET" };

    // the default state: the stage 5 run, exactly.
    println!(
        "  off: {} steps, held {}, largest height step {:.3} m, between footway waypoints {:?}, elsewhere {:?} (stage 5: {OFF_STEPS}, {OFF_HELD}, {OFF_WORST_HEIGHT_STEP}, {OFF_FOOTWAY_STRETCH:?}, {OFF_ELSEWHERE:?})",
        off.steps,
        off.stalls.len(),
        off.worst_height_step,
        counts(&off.footway_stretch),
        counts(&off.elsewhere)
    );
    assert_eq!(
        (off.steps, off.stalls.len(), format!("{:.3}", off.worst_height_step), counts(&off.footway_stretch), counts(&off.elsewhere)),
        (OFF_STEPS, OFF_HELD, OFF_WORST_HEIGHT_STEP.to_string(), OFF_FOOTWAY_STRETCH, OFF_ELSEWHERE),
        "with pedestrian streets off the walk is not the stage 5 run"
    );

    // 1.
    assert!(r.finished, "the walk did not finish");
    assert!(r.grounded * 10 > r.steps * 9, "grounded only {} of {} steps", r.grounded, r.steps);
    let step_bound = fx.curb_standard_m + STAND_M;
    println!("  bar 1, never held: {} ({} times)", met(r.stalls.is_empty()), r.stalls.len());
    for h in &r.stalls {
        let w = &route.waypoints[h.toward.min(route.waypoints.len() - 1)];
        let l = &route.legs[w.leg];
        not_met.push(format!(
            "bar 1, never held: held 5 s at ({:.1}, {:.1}) walking toward waypoint {} ({:?}, {}); the drawn surface there is {}, the surface at the waypoint {:.2} m above the feet{}",
            h.at[0],
            h.at[2],
            h.toward,
            w.claims,
            l.way.as_deref().map_or("no record".to_string(), |x| format!("way {x}")),
            h.surface_m.map_or("none".to_string(), |d| format!("{d:.2} m above the feet")),
            h.around_m,
            if l.way.is_none() { ": the connector has no record, so nothing is drawn there and the drawn street beside it stands above the terrain" } else if h.surface_m.is_none() { ": a hole in the drawn surface, which the walker falls into and cannot step out of" } else { "" }
        ));
    }
    println!("  bar 1, no change of height between grounded steps over the table's kerb {:.3} m plus {STAND_M} m: {} ({:.3} m at ({:.1}, {:.1}))", fx.curb_standard_m, met(r.worst_height_step <= step_bound), r.worst_height_step, r.worst_height_at[0], r.worst_height_at[1]);
    if r.worst_height_step > step_bound {
        not_met.push(format!("bar 1, height step: the feet change height by {:.3} m between two grounded steps at ({:.1}, {:.1}), over {step_bound:.3} m (a fall into a hole of the drawn surface, or off a drawn edge onto the terrain)", r.worst_height_step, r.worst_height_at[0], r.worst_height_at[1]));
    }
    // 2.
    let verdict = r.footway_stretch.on_the_street();
    let places = |k: SurfaceKind| r.off_at.iter().filter(|q| q.0 == k).count();
    println!(
        "  bar 2, between footway waypoints no step on the terrain or on a vehicle carriageway outside a crossing: {} ({} places on the terrain; {} on such a carriageway); every step stood on a drawn surface: {} ({} of {})",
        match &verdict {
            Ok(()) => "met".to_string(),
            Err(why) => format!("NOT MET: {why}"),
        },
        places(SurfaceKind::Terrain),
        places(SurfaceKind::Carriageway),
        met(r.footway_stretch.stood_on_street() == r.footway_stretch.total()),
        r.footway_stretch.stood_on_street(),
        r.footway_stretch.total()
    );
    assert_eq!(r.footway_stretch.of(SurfaceKind::Carriageway), 0, "between footway waypoints, steps on a vehicle carriageway outside a crossing: {:?}", r.off_at);
    if let Err(why) = &verdict {
        not_met.push(format!("bar 2, between footway waypoints: {why}; on the terrain at {:?}", r.off_at.iter().filter(|q| q.0 == SurfaceKind::Terrain).map(|q| format!("({:.1}, {:.1})", q.1[0], q.1[1])).collect::<Vec<_>>()));
    }
    if r.footway_stretch.stood_on_street() != r.footway_stretch.total() {
        not_met.push(format!(
            "bar 2, every step between footway waypoints stood on a drawn surface: {} of {} ({} on the terrain, {} on a drawn surface not stood on: steps onto and off kerbs and ramps, and falls into the holes)",
            r.footway_stretch.stood_on_street(),
            r.footway_stretch.total(),
            r.footway_stretch.of(SurfaceKind::Terrain),
            r.footway_stretch.of(SurfaceKind::NotStoodOn)
        ));
    }
    // 3.
    let terrain = r.footway_stretch.of(SurfaceKind::Terrain) + r.elsewhere.of(SurfaceKind::Terrain);
    println!("  bar 3, the whole route on a drawn surface: {} ({terrain} steps on the terrain; outside the footway stretches by the leg walked toward:)", met(terrain == 0));
    for (leg, n) in &r.terrain_by_leg {
        let l = &route.legs[*leg];
        let why = match &l.way {
            None => "a connector with no record: nothing is drawn".to_string(),
            Some(_) if !leg_drawn(l) && l.highway == "pedestrian" => "class pedestrian with no width tag: held out of the contract by the builder (no width in survey or table; the width is the owner's decision)".to_string(),
            Some(_) if !leg_drawn(l) => "not drawn".to_string(),
            Some(_) => "drawn; the steps are where the leg begins after an undrawn one".to_string(),
        };
        println!("    {n} steps toward leg {leg}: {} ({}, {:.0} m): {why}", l.way.as_deref().map_or("no record".to_string(), |w| format!("way {w}")), l.highway, l.length_m);
        not_met.push(format!("bar 3, the whole route on a drawn surface: {n} steps on the terrain toward leg {leg} ({}, {}, {:.0} m): {why}", l.way.as_deref().map_or("no record".to_string(), |w| format!("way {w}")), l.highway, l.length_m));
    }
    if r.footway_stretch.of(SurfaceKind::Terrain) > 0 {
        not_met.push(format!("bar 3, the whole route on a drawn surface: {} steps on the terrain between footway waypoints (bar 2's places)", r.footway_stretch.of(SurfaceKind::Terrain)));
    }
    // a step on the terrain outside the footway stretches is toward an undrawn leg, or toward the first waypoint of a drawn leg that follows one.
    for (leg, n) in &r.terrain_by_leg {
        let first_of_drawn = leg_drawn(&route.legs[*leg]) && *leg > 0 && !leg_drawn(&route.legs[*leg - 1]);
        assert!(!leg_drawn(&route.legs[*leg]) || first_of_drawn, "{n} steps on the terrain toward leg {leg}, which is drawn and follows a drawn leg");
    }
    // 4.
    assert!(control.finished, "the control walk did not finish");
    assert!(control.footway_stretch.on_the_street().is_err(), "the control passes the surface bar: the bar does not tell a street from the terrain");
    assert_eq!(control.footway_stretch.stood_on_street(), 0, "the control stands on a drawn surface between footway waypoints");
    assert_eq!(control.footway_stretch.of(SurfaceKind::PedestrianStreet) + control.elsewhere.of(SurfaceKind::PedestrianStreet), 0, "the control stands on a pedestrian street's surface");
    // 5.
    let on_pedestrian = r.footway_stretch.of(SurfaceKind::PedestrianStreet) + r.elsewhere.of(SurfaceKind::PedestrianStreet);
    assert!(on_pedestrian > 0, "pedestrian streets on: no step on a drawn pedestrian street's surface");
    let records: Vec<&walk_route::Leg> = route.legs.iter().filter(|l| l.way.is_some()).collect();
    let undrawn_records: Vec<String> = records.iter().filter(|l| !leg_drawn(l)).map(|l| format!("way {} ({}, {:.0} m)", l.way.as_deref().unwrap(), l.highway, l.length_m)).collect();
    println!("  bar 5, every George Street record of the route drawn: {} ({} of {}; {on_pedestrian} steps on a drawn pedestrian street's surface)", met(undrawn_records.is_empty()), records.len() - undrawn_records.len(), records.len());
    if !undrawn_records.is_empty() {
        not_met.push(format!("bar 5, every George Street record of the route drawn: {} of {}; not drawn {}: the mall, class pedestrian with no width tag, held out of the contract by the builder (no width in survey or table; the owner's decision). The two connectors have no record at all", records.len() - undrawn_records.len(), records.len(), undrawn_records.join(", ")));
    }
    let ped_legs: Vec<usize> = (0..route.legs.len()).filter(|&i| route.legs[i].highway == "pedestrian" && leg_drawn(&route.legs[i])).collect();
    for &i in &ped_legs {
        let h = r.by_leg.get(&i).cloned().unwrap_or_default();
        println!("    drawn pedestrian leg {i} (way {}): {h}", route.legs[i].way.as_deref().unwrap());
        if h.of(SurfaceKind::PedestrianStreet) == 0 || h.of(SurfaceKind::Terrain) > 0 {
            not_met.push(format!("bar 5, drawn pedestrian leg {i} (way {}): {} steps on its pedestrian street's surface, {} on the terrain", route.legs[i].way.as_deref().unwrap(), h.of(SurfaceKind::PedestrianStreet), h.of(SurfaceKind::Terrain)));
        }
    }
    if ped_legs.is_empty() {
        not_met.push("bar 5, the walker stands on a drawn pedestrian leg of the route: no leg of the class pedestrian is drawn (the mall's 5 records are held for width), so the bar cannot be shown on this route".to_string());
    }

    println!("\n{} bars not met", not_met.len());
    for n in &not_met {
        println!("NOT MET: {n}");
    }
    assert!(not_met.is_empty(), "{} bars not met:\n{}", not_met.len(), not_met.join("\n"));
}
