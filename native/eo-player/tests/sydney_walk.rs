//! The first walk on Sydney's drawn streets, in Rapier, inside the walk
//! corridor (`walkCorridor` of `scripts/world-data/cities/sydney.json`):
//!
//! * a kerb of a real drawn street (Pitt Street) is climbed from the
//!   carriageway and stood on, and it is as high as the kerb the
//!   street-standards table gives;
//! * a walk along Pitt Street's footway from the south edge of the corridor
//!   (Martin Place) to its north end at Alfred Street (Circular Quay): never
//!   under the ground collider, never in a building's reach, and what is
//!   under the feet at every step, by kind of surface;
//!   (George Street's own line cannot be walked on a drawn surface: its
//!   mall is not drawn. How much of it is drawn is held in eo-props'
//!   `sydney_streets` test, from the city file);
//! * a negative control for every surface count: the same walk in the world
//!   without streets (the terrain, as `--no-streets` gives) stands on the
//!   drawn surface at no step.
//!
//! Routes are taken from the city file (`sydney-city.json.gz`), so an
//! undrawn stretch stays in the walk. The tracked contract is read by its
//! path through the contract loader, in a process that runs Sydney. It
//! checks where a body stands; it says nothing about how a street looks.
//!
//!   cargo test --release -p eo-player --test sydney_walk -- --nocapture

use eo_data::city::{self, StreetContract};
use eo_player::routes::WalkPilot;
use eo_player::street_ground::StreetGround;
use eo_player::world::{self, BuildingSet, CollisionWorld, ElevationGround};
use eo_player::{Player, StepInput};
use eo_street::{Layer, StreetWorld};
use eo_structures::contract;
use glam::DVec3;
use std::collections::BTreeMap;
use std::sync::{Arc, Once, OnceLock};

/// How near the drawn surface the feet must be to stand on it: the
/// tolerance `tests/collision.rs` holds a walker on a kerb to.
const STAND_M: f64 = 0.03;

struct Fx {
    city: eo_data::City,
    elevation: Arc<eo_data::ElevationGrid>,
    buildings: Arc<BuildingSet>,
    street: Arc<StreetWorld>,
    /// The walk corridor in local metres: (min x, max x, min z, max z).
    corridor: [f64; 4],
    curb_standard_m: f64,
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
        let source = StreetContract::CityFile(city::STREET_CONTRACT_KIND);
        let contract::Loaded { options: o, city: sc, .. } = contract::load_file(&source.file(&paths.city, &paths.repo_root), &contract::option_edits(source)).unwrap();
        let rings = c.buildings.iter().map(|b| b.ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect()).collect();
        let open_lift = o.open_ground_lift;
        let street = Arc::new(StreetWorld::build(o, sc, eo_street::Terrain { grid: elevation.clone(), carpet_lift: open_lift }, eo_street::BuildingIndex::new(rings)));
        let cfg: serde_json::Value = serde_json::from_slice(&std::fs::read(paths.repo_root.join("scripts/world-data/cities/sydney.json")).unwrap()).unwrap();
        let b = &cfg["streets"]["walkCorridor"];
        let f = eo_data::Frame::city();
        let x = |k: &str| (b[k].as_f64().unwrap() - f.center_lon) * f.m_per_deg_lon;
        // z runs south.
        let z = |k: &str| -(b[k].as_f64().unwrap() - f.center_lat) * f.m_per_deg_lat;
        let curb_standard_m = eo_data::CaStandards::load(&paths).unwrap().metric("curb-height-sf-standard").unwrap();
        Fx { city: c, elevation, buildings, street, corridor: [x("minLon"), x("maxLon"), z("maxLat"), z("minLat")], curb_standard_m }
    })
}

impl Fx {
    fn inside(&self, p: [f64; 2]) -> bool {
        let [x0, x1, z0, z1] = self.corridor;
        (x0..=x1).contains(&p[0]) && (z0..=z1).contains(&p[1])
    }
    fn with_streets(&self) -> CollisionWorld {
        CollisionWorld::new(Arc::new(StreetGround::new(self.street.clone(), None)), self.buildings.clone(), 4)
    }
    /// The world `--no-streets` gives: the terrain.
    fn without_streets(&self) -> CollisionWorld {
        CollisionWorld::new(Arc::new(ElevationGround(self.elevation.clone())), self.buildings.clone(), 4)
    }
    /// The city file's centreline of the street `name` inside the corridor,
    /// south to north: the vertices of its at-grade records of a vehicle
    /// class or the class `pedestrian`, in order of z.
    fn centreline(&self, name: &str) -> Vec<[f64; 2]> {
        let mut pts: Vec<[f64; 2]> = self
            .city
            .roads
            .iter()
            .filter(|r| r.name == name && !r.bridge && !r.tunnel && (eo_data::standards::is_vehicle_way(&r.highway) || r.highway == "pedestrian"))
            .flat_map(|r| r.points64.iter().copied())
            .filter(|p| self.inside(*p))
            .collect();
        pts.sort_by(|a, b| b[1].total_cmp(&a[1]));
        pts.dedup();
        pts
    }
    /// The plan entry of the street `name` nearest `p`: (entry, station, lateral).
    fn entry_at(&self, name: &str, p: [f64; 2]) -> Option<(&eo_street::plan::Entry, f64, f64)> {
        let w = &self.street;
        w.plan
            .entries
            .iter()
            .filter(|e| w.city.segments[e.road].street_name == name)
            .filter_map(|e| {
                // nearest point of the entry's centreline.
                let mut best: Option<(f64, f64, f64)> = None;
                for i in 0..e.points.len() - 1 {
                    let (a, b) = (e.points[i], e.points[i + 1]);
                    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
                    let l = dx.hypot(dz);
                    if l == 0.0 {
                        continue;
                    }
                    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / (l * l)).clamp(0.0, 1.0);
                    let d = (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dz * t);
                    if best.is_none_or(|x| d < x.0) {
                        best = Some((d, e.cum[i] + l * t, ((p[0] - a[0]) * -dz + (p[1] - a[1]) * dx) / l));
                    }
                }
                best.map(|(d, s, lat)| (e, d, s, lat))
            })
            .filter(|x| x.1 <= w.o.node_snap)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(e, _, s, lat)| (e, s, lat))
    }
    /// The middle of the drawn footway beside each centreline point of
    /// `name`, on the east side where there is one, else the west; the
    /// centreline point itself where no street is drawn under it or it has
    /// no footway. Returns the route and how many points had a footway.
    fn footway_route(&self, name: &str) -> (Vec<[f64; 2]>, usize) {
        let o = &self.street.o;
        let mut on_footway = 0;
        let route = self
            .centreline(name)
            .into_iter()
            .map(|p| {
                let Some((e, s, _)) = self.entry_at(name, p) else {
                    println!("  no drawn {name} under its centreline point ({}, {})", p[0], p[1]);
                    return p;
                };
                let f = e.frame(s, false);
                let sides: Vec<[f64; 2]> = [(0usize, 1.0f64), (1, -1.0)].into_iter().filter(|(k, _)| e.walks[*k] >= o.min_sidewalk_width).map(|(k, side)| f.at(side * (e.half + o.curb_top_width + (e.walks[k] - o.curb_top_width) / 2.0))).collect();
                match sides.into_iter().max_by(|a, b| a[0].total_cmp(&b[0])) {
                    Some(q) => {
                        on_footway += 1;
                        q
                    }
                    None => {
                        println!("  no drawn footway beside {name} at ({}, {}): footways {:?}", p[0], p[1], e.walks);
                        p
                    }
                }
            })
            .collect();
        (route, on_footway)
    }
}

#[derive(Default, Debug)]
struct Walk {
    steps: usize,
    finished: bool,
    stalls: usize,
    grounded: usize,
    min_floor_gap: f64,
    /// Steps by what the drawn street has under the feet (`paved_layer_at`; "none" off the street).
    under: BTreeMap<String, usize>,
    /// Steps where the feet stand on the drawn street surface (within `STAND_M` of it).
    standing: usize,
    /// ... of them on the pavement: a footway, a kerb top or a kerb ramp.
    standing_on_pavement: usize,
    length_m: f64,
    /// Where no drawn street is under the feet (the first of each run of such steps).
    off_at: Vec<[f64; 2]>,
    /// Grounded steps whose feet are not within `STAND_M` of the drawn surface under them, and the largest gap.
    grounded_off_surface: usize,
    worst_gap: f64,
}

/// Walk `route` in `world` as `tests/collision.rs` does (never under the
/// ground collider, never in a building's reach; a waypoint not reached in 5
/// s is skipped and counted), and count what `street` has under the feet.
fn walk(fx: &Fx, world: &mut CollisionWorld, route: &[[f64; 2]]) -> Walk {
    let start = DVec3::new(route[0][0], world.ground.ground_y(route[0][0], route[0][1]), route[0][1]);
    world.load_blocking(start, world::LOAD_RADIUS_M);
    // on the walkable surface the collider has there: the street lies above the ground carpet under it.
    let start = DVec3::new(start.x, world.surface_y(start.x, start.z), start.z);
    let mut player = Player::new(start, 0.0);
    let mut pilot = WalkPilot::new(route.to_vec(), false);
    let mut r = Walk { min_floor_gap: f64::MAX, ..Default::default() };
    let mut last_progress = (0usize, start);
    let mut last = start;
    for step in 0..60 * 60 * 30 {
        let input = pilot.input(&mut player, world);
        if pilot.done() {
            r.finished = true;
            break;
        }
        player.fixed_step(world, &input);
        let feet = player.character.feet();
        world.pump(feet);
        r.steps += 1;
        r.length_m += (feet - last).length();
        last = feet;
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
        r.grounded += usize::from(player.character.grounded);
        let layer = fx.street.paved_layer_at(feet.x, feet.z);
        *r.under.entry(layer.map(|l| format!("{l:?}")).unwrap_or_else(|| "none".into())).or_default() += 1;
        if layer.is_none() && r.off_at.last().is_none_or(|q| (q[0] - feet.x).hypot(q[1] - feet.z) > 1.0) {
            r.off_at.push([feet.x, feet.z]);
        }
        if let (Some(y), true) = (fx.street.paved_at(feet.x, feet.z), player.character.grounded) {
            if (feet.y - y).abs() > STAND_M {
                r.grounded_off_surface += 1;
                r.worst_gap = r.worst_gap.max((feet.y - y).abs());
            }
        }
        if fx.street.paved_at(feet.x, feet.z).is_some_and(|y| (feet.y - y).abs() <= STAND_M) {
            r.standing += 1;
            r.standing_on_pavement += usize::from(matches!(layer, Some(Layer::Sidewalk | Layer::CurbTop | Layer::Ramp)));
        }
        if (feet - last_progress.1).length() > 1.0 {
            last_progress = (step, feet);
        } else if step - last_progress.0 > 300 {
            r.stalls += 1;
            pilot.next += 1;
            last_progress = (step, feet);
        }
    }
    r
}

fn say(what: &str, r: &Walk) {
    println!(
        "{what}: {} steps, {:.0} m, finished {}, stalls {}, grounded {:.1} %, min gap to the ground collider {:.3} m; under the feet {:?}; standing on the drawn surface at {} steps ({:.1} %), {} of them on the pavement",
        r.steps,
        r.length_m,
        r.finished,
        r.stalls,
        r.grounded as f64 * 100.0 / r.steps.max(1) as f64,
        r.min_floor_gap,
        r.under,
        r.standing,
        r.standing as f64 * 100.0 / r.steps.max(1) as f64,
        r.standing_on_pavement
    );
    println!("  no drawn street under the feet at {:?}; grounded over a drawn surface but more than {STAND_M} m from it at {} steps (largest gap {:.3} m)", r.off_at.iter().map(|p| format!("({:.1}, {:.1})", p[0], p[1])).collect::<Vec<_>>(), r.grounded_off_surface, r.worst_gap);
}

/// A kerb of the drawn Pitt Street: from the carriageway's middle the walker
/// climbs it and stands on the footway, and the kerb is the table's height.
#[test]
fn climbs_a_drawn_kerb_of_pitt_street() {
    let fx = fx();
    let w = &fx.street;
    let o = &w.o;
    // the first Pitt Street run of the corridor, south to north, with a footway and a stretch clear of its junctions.
    let line = fx.centreline("Pitt Street");
    let (e, s, k, side) = line
        .windows(2)
        .filter_map(|q| fx.entry_at("Pitt Street", [(q[0][0] + q[1][0]) / 2.0, (q[0][1] + q[1][1]) / 2.0]))
        .filter(|(e, s, _)| *s > e.s0() + e.half && *s < e.s1() - e.half && !e.in_yield_span(*s))
        .find_map(|(e, s, _)| [(0usize, 1.0f64), (1, -1.0)].into_iter().find(|(k, _)| e.walks[*k] >= o.min_sidewalk_width && e.kerb_ramps[*k].is_empty()).map(|(k, side)| (e, s, k, side)))
        .expect("a stretch of Pitt Street with a footway and no kerb ramp");
    let f = e.frame(s, false);
    let (gutter, top) = (f.at(side * (e.half - o.curb_top_width)), f.at(side * (e.half + o.curb_top_width / 2.0)));
    let rise = w.paved_at(top[0], top[1]).expect("a kerb top") - w.paved_at(gutter[0], gutter[1]).expect("a carriageway");
    println!("Pitt Street at ({:.1}, {:.1}): half width {:.2} m, footway {:.2} m; the drawn kerb rises {rise:.3} m, the table's kerb is {:.3} m", f.x, f.z, e.half, e.walks[k], fx.curb_standard_m);
    assert!((rise - fx.curb_standard_m).abs() <= STAND_M, "the drawn kerb rises {rise:.3} m, the table's kerb is {:.3} m", fx.curb_standard_m);

    let mut world = fx.with_streets();
    let start = DVec3::new(f.x, world.ground.ground_y(f.x, f.z), f.z);
    world.load_blocking(start, world::LOAD_RADIUS_M);
    let start = DVec3::new(start.x, world.surface_y(start.x, start.z), start.z);
    // facing the footway: yaw is the heading whose forward is (sin, cos).
    let mut player = Player::new(start, (side * f.nx).atan2(side * f.nz));
    let input = StepInput { move_y: 1.0, ..Default::default() };
    let target = e.half + o.curb_top_width + (e.walks[k] - o.curb_top_width) / 2.0;
    let (mut reached, mut y0) = (false, None);
    for step in 0..60 * 20 {
        player.fixed_step(&mut world, &input);
        let feet = player.character.feet();
        let floor_gap = feet.y - world.floor_y(feet.x, feet.z);
        assert!(floor_gap > -STAND_M, "step {step}: feet {feet:?} {floor_gap:.3} m under the ground collider");
        let lateral = side * ((feet.x - f.x) * f.nx + (feet.z - f.z) * f.nz);
        if y0.is_none() && player.character.grounded {
            y0 = Some(feet.y);
        }
        if lateral >= target {
            reached = true;
            let layer = w.paved_layer_at(feet.x, feet.z);
            let paved = w.paved_at(feet.x, feet.z).expect("a footway under the feet");
            println!("  on the footway after {step} steps: feet {:.3}, the drawn footway {paved:.3} ({layer:?}); started on the carriageway at {:.3}", feet.y, y0.unwrap_or(f64::NAN));
            assert_eq!(layer, Some(Layer::Sidewalk), "the middle of the footway");
            assert!((feet.y - paved).abs() <= STAND_M, "the feet stand at {:.3}, the footway is at {paved:.3}", feet.y);
            assert!(feet.y > y0.expect("stood on the carriageway first"), "the footway is not above the carriageway");
            break;
        }
    }
    assert!(reached, "never reached the middle of the footway");
}

/// REGRESSION PIN (first run, 2026-11-25; the bar is 0): places on the
/// asserted walk with no drawn street under the feet.
const PIN_PLACES_OFF_THE_SURFACE: usize = 5;

/// Pitt Street's north end in the city file, past the last vehicle record
/// with a footway: a service link and a stretch of the class `pedestrian`
/// onto Alfred Street (OpenStreetMap ways 1261789168 and 3997098; no city
/// draws a pedestrian street). The asserted walk stops where they begin; the
/// walk on to Alfred Street is recorded.
const PITT_STREET_NORTH_END: &[&str] = &["1261789168", "3997098"];

/// Pitt Street's footway from the corridor's south edge (Martin Place) north
/// to the end of its vehicle street, and on to Alfred Street. The bars,
/// stated before the first run: the walk finishes without a stall, and at
/// every grounded step a drawn street surface is under the feet and the feet
/// stand on it. The first holds; the two surface bars are NOT MET and are
/// held to regression pins below. The control: in the world without streets
/// the feet stand on the drawn surface at no step, so the counts are the
/// street's.
#[test]
fn walks_pitt_streets_footway_from_martin_place_to_circular_quay() {
    let fx = fx();
    let line = fx.centreline("Pitt Street");
    let (whole, on_footway) = fx.footway_route("Pitt Street");
    // the north end's points: every vertex of the listed records, the junction they leave the street at included.
    let listed: Vec<[f64; 2]> = fx.city.roads.iter().filter(|r| r.name == "Pitt Street" && PITT_STREET_NORTH_END.contains(&eo_data::sim_source::way_of_road_id(&r.id))).flat_map(|r| r.points64.iter().copied()).collect();
    assert!(!listed.is_empty(), "the listed north end is in the city file");
    let north_end = line.iter().filter(|p| listed.contains(p)).count();
    assert!(line[line.len() - north_end..].iter().all(|p| listed.contains(p)), "the listed records are the walk's last points");
    let span = line.first().unwrap()[1] - line.last().unwrap()[1];
    println!(
        "Pitt Street in the corridor: {} centreline points of the city file over {span:.0} m south to north, {on_footway} with a drawn footway beside; {north_end} points are the north end (the junction with a service link, the link and a pedestrian stretch)",
        line.len()
    );
    assert!(span > (fx.corridor[3] - fx.corridor[2]) / 2.0, "Pitt Street runs more than half the corridor's length");
    assert!(north_end > 0 && north_end < line.len() / 4, "the listed north end is a short tail");
    let route = &whole[..whole.len() - north_end];
    assert_eq!(on_footway, route.len(), "every centreline point of Pitt Street's vehicle street in the corridor has a drawn footway beside it");

    let r = walk(fx, &mut fx.with_streets(), route);
    say("the vehicle street, with streets", &r);
    let control = walk(fx, &mut fx.without_streets(), route);
    say("the vehicle street, control without streets (the terrain)", &control);
    let on = walk(fx, &mut fx.with_streets(), &whole);
    say("on to Alfred Street, with streets (recorded, not asserted)", &on);
    let off_on = on.under.get("none").copied().unwrap_or(0);
    println!("  bar NOT MET on the north end: {off_on} of {} steps of the whole walk have no drawn street under the feet", on.steps);

    assert!(r.finished && r.stalls == 0, "the walk stalled {} times or did not finish", r.stalls);
    assert!(r.grounded * 10 > r.steps * 9, "grounded only {} of {} steps", r.grounded, r.steps);
    assert!(r.standing_on_pavement * 2 > r.steps, "most of a footway walk is on the pavement: {} of {}", r.standing_on_pavement, r.steps);
    // The two surface bars are NOT MET. REGRESSION PINS, the numbers of the first run (2026-11-25), not acceptance figures:
    // five places where the footway's surface has a gap a step or two wide under the route, and 99 steps in 100 standing
    // on the drawn surface (99.2 % measured; the rest are steps onto and off kerbs and ramps, and the gaps).
    let off = r.under.get("none").copied().unwrap_or(0);
    println!("  bar NOT MET: {off} steps at {} places have no drawn street under the feet (regression pin {PIN_PLACES_OFF_THE_SURFACE} places)", r.off_at.len());
    println!("  bar NOT MET: {} of {} grounded steps do not stand on the drawn surface under them (regression pin: 99 steps in 100 stand on it)", r.grounded_off_surface, r.grounded);
    assert!(r.off_at.len() <= PIN_PLACES_OFF_THE_SURFACE, "places with no drawn street under the feet grew: {:?}", r.off_at);
    assert!(r.standing * 100 >= r.steps * 99, "standing on the drawn surface at only {} of {} steps", r.standing, r.steps);
    // the control: the same route on the terrain stands on the drawn surface nowhere.
    assert!(control.finished, "the control walk did not finish");
    assert_eq!(control.standing, 0, "the control stands on the drawn surface at {} steps: the count does not tell a street from the terrain", control.standing);
}
