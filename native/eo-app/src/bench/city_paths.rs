//! The bench paths a city gets from its own data alone, for a city with no
//! named places (`eo_data::city::Pack::NamedPlaces`; `super::city_segments`
//! adds them after `street_walk` and `elevated_sweep`). None stands at a
//! place named or typed in code:
//!
//! * `night_street_walk`: the walk at the spawn under the night
//!   (`sky_shots::look_of`), as `night_kit_street` is to `kit_street`;
//! * `extent_overview`: straight above the middle of the extent the city
//!   file names (`meta.detailBBox`; the vehicle ways' bounds where it names
//!   none), high enough to hold the extent in the frame, turning once;
//! * `shore_walk`: along the shore nearest the spawn, read from the shore
//!   field (eo-water), looking out over the water. A city with no water
//!   data, or no shore within the field, has no such path: `shore_segment`
//!   returns the line that says why and `super::run` says it once;
//! * `route_walk` and `night_route_walk`: a walk along the longest stretch
//!   of the city's tracked walk route (`native/shots/<city>-walk.json`,
//!   `eo_player::walk_route`) whose waypoints claim a drawn footway, the eye
//!   over the drawn surface, by day and under the night. A city with no
//!   tracked route has neither and nothing is said (as a city with no
//!   extent has no overview).
//!
//! San Francisco never reaches this file: its paths are its named places
//! (`super::segments`), under their own names, budgets and thresholds.

use super::{EYE_HEIGHT_M, Segment, WALK_M_PER_FRAME, yaw_of};
use crate::World;
use eo_render::camera::{Camera, GAME_FOV_Y_DEG};
use glam::{DVec2, Vec3};

/// The night walk at the spawn.
pub const NIGHT_STREET_WALK: &str = "night_street_walk";
/// The view from above the extent's middle.
pub const EXTENT_OVERVIEW: &str = "extent_overview";
/// The walk along the shore nearest the spawn.
pub const SHORE_WALK: &str = "shore_walk";
/// The walk along the footway stretch of the city's tracked walk route, and the same under the night.
pub const ROUTE_WALK: &str = "route_walk";
pub const NIGHT_ROUTE_WALK: &str = "night_route_walk";
/// The names above, in the order `city_segments` adds them; the last two are made by
/// `city_route_segments` and placed by `route_place`.
pub const NAMES: [&str; 5] = [NIGHT_STREET_WALK, EXTENT_OVERVIEW, SHORE_WALK, ROUTE_WALK, NIGHT_ROUTE_WALK];

/// Pitch of the overview: almost straight down (San Francisco's `city_overview` uses the same).
const OVERVIEW_PITCH_RAD: f32 = -1.45;
/// Metres walked along the shore over the measured path.
const SHORE_WALK_M: f64 = 160.0;
/// How far inland of the shoreline the walk keeps.
const SHORE_INLAND_M: f64 = 6.0;
/// Ring spacing of the search for the nearest shore, and the step the
/// field's slope is read over.
const SHORE_SEARCH_STEP_M: f64 = 8.0;
const SHORE_SLOPE_STEP_M: f64 = 2.0;
/// Camera positions along the shore walk (as the other walks keep 1025 ground samples).
const SHORE_SAMPLES: usize = 1024;

/// The extent an overview holds: its middle and half its diagonal, plan metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    pub centre: [f64; 2],
    pub half_diagonal_m: f64,
}

impl Extent {
    /// From the corners of a box in plan metres (any two opposite corners).
    pub fn of_corners(a: [f64; 2], b: [f64; 2]) -> Extent {
        Extent { centre: [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])], half_diagonal_m: 0.5 * (b[0] - a[0]).hypot(b[1] - a[1]) }
    }

    /// The bounds of a set of plan points; None for an empty set.
    pub fn of_points(points: impl Iterator<Item = [f64; 2]>) -> Option<Extent> {
        let mut bounds: Option<([f64; 2], [f64; 2])> = None;
        for p in points {
            let (lo, hi) = bounds.get_or_insert((p, p));
            *lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            *hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
        bounds.map(|(lo, hi)| Extent::of_corners(lo, hi))
    }

    /// The height above the extent's middle from which a camera with the
    /// vertical field of view `fov_y_deg`, looking `off_nadir_rad` away from
    /// straight down, holds the extent's diagonal in the frame's height at
    /// every heading: the near end of the diagonal is the one that binds,
    /// half the field of view less the lean away from it.
    pub fn overview_altitude_m(&self, fov_y_deg: f64, off_nadir_rad: f64) -> f64 {
        self.half_diagonal_m / ((0.5 * fov_y_deg).to_radians() - off_nadir_rad).tan()
    }
}

/// The extent of the loaded city: the detail extent its file names, on the
/// drawn plan, else the bounds of its vehicle ways.
pub fn extent_of(world: &World) -> Option<(Extent, &'static str)> {
    if let Some(b) = world.city.meta.detail_bbox {
        let gf = eo_data::geo::GeoFrame::of_city(&world.city.meta);
        return Some((Extent::of_corners(gf.plan_xz(b.min_lat, b.min_lon), gf.plan_xz(b.max_lat, b.max_lon)), "the city file's detail extent (meta.detailBBox)"));
    }
    let ways = world.city.roads.iter().filter(|r| eo_data::standards::is_vehicle_way(&r.highway));
    Extent::of_points(ways.flat_map(|r| r.points.iter().map(|p| [p[0] as f64, p[1] as f64]))).map(|e| (e, "the bounds of the city file's vehicle ways (its meta names no detail extent)"))
}

/// `extent_overview`: above the extent's middle, looking almost straight
/// down, the view turning one revolution.
pub fn overview_segment(world: &World, frames: usize, aspect: f32) -> Option<Segment> {
    let (extent, source) = extent_of(world)?;
    let off_nadir = std::f64::consts::FRAC_PI_2 + OVERVIEW_PITCH_RAD as f64;
    let altitude = extent.overview_altitude_m(GAME_FOV_Y_DEG as f64, off_nadir) as f32;
    let (x, z) = (extent.centre[0] as f32, extent.centre[1] as f32);
    Some(Segment {
        name: EXTENT_OVERVIEW,
        description: format!(
            "eye {altitude:.0} m above the middle ({x:.0}, {z:.0}) of {source}, looking almost straight down (pitch {OVERVIEW_PITCH_RAD} rad), far plane past the ground, the view turning one revolution; the height holds the extent's diagonal ({:.0} m) in the frame's height at every heading",
            2.0 * extent.half_diagonal_m
        ),
        camera: Box::new(move |i, n| {
            let yaw = std::f32::consts::TAU * i as f32 / n as f32;
            Camera { far: altitude * 1.5, ..Camera::new(Vec3::new(x, altitude, z), yaw, OVERVIEW_PITCH_RAD, aspect) }
        }),
        frames,
        paced: false,
        streams: false,
    })
}

/// The unit direction in which `signed` (the shore distance, + over water)
/// grows at `p`: toward the water. None where the field is flat.
fn to_water(signed: &dyn Fn(f64, f64) -> f64, p: DVec2) -> Option<DVec2> {
    let h = SHORE_SLOPE_STEP_M;
    let g = DVec2::new(signed(p.x + h, p.y) - signed(p.x - h, p.y), signed(p.x, p.y + h) - signed(p.x, p.y - h));
    (g.length() > 1e-6).then(|| g.normalize())
}

/// The shoreline point nearest `from`, to the ring spacing: rings of growing
/// radius are searched for the first point on the other side of the shore
/// (water from land, land from water), and the crossing between is found by
/// halving. None when no ring within `reach_m` crosses the shore.
pub fn nearest_shore(signed: &dyn Fn(f64, f64) -> f64, from: [f64; 2], reach_m: f64) -> Option<[f64; 2]> {
    let from = DVec2::from(from);
    let wet = |p: DVec2| signed(p.x, p.y) > 0.0;
    let side = wet(from);
    let rings = (reach_m / SHORE_SEARCH_STEP_M).ceil() as usize;
    for k in 1..=rings {
        let r = k as f64 * SHORE_SEARCH_STEP_M;
        let n = ((std::f64::consts::TAU * r / SHORE_SEARCH_STEP_M).ceil() as usize).max(8);
        // the ring's point on the other side that lies deepest in it is skipped for the first found:
        // every point of a ring is as near as the ring spacing tells.
        let Some(other) = (0..n).map(|j| from + DVec2::from_angle(std::f64::consts::TAU * j as f64 / n as f64) * r).find(|p| wet(*p) != side) else { continue };
        let (mut a, mut b) = (from, other);
        for _ in 0..32 {
            let m = 0.5 * (a + b);
            if wet(m) == side { a = m } else { b = m }
        }
        return Some((0.5 * (a + b)).to_array());
    }
    None
}

/// Points `inland_m` inland of the shoreline, walked along it for
/// `length_m` from the point beside `shore`, each with the unit direction to
/// the water there: `samples + 1` of them. Each step goes along the shore
/// (across the field's slope) and is then put back on the line `inland_m`
/// from the water. None where the field has no slope at the start.
pub fn shore_track(signed: &dyn Fn(f64, f64) -> f64, shore: [f64; 2], inland_m: f64, length_m: f64, samples: usize) -> Option<Vec<([f64; 2], [f64; 2])>> {
    let settle = |mut p: DVec2, mut g: DVec2| {
        for _ in 0..4 {
            g = to_water(signed, p).unwrap_or(g);
            p -= g * (signed(p.x, p.y) + inland_m);
        }
        (p, to_water(signed, p).unwrap_or(g))
    };
    let (mut p, mut g) = settle(DVec2::from(shore), to_water(signed, DVec2::from(shore))?);
    let mut along = DVec2::new(-g.y, g.x);
    let step = length_m / samples as f64;
    let mut out = Vec::with_capacity(samples + 1);
    out.push((p.to_array(), g.to_array()));
    for _ in 0..samples {
        // keep walking the way the walk began, round a corner of the shore too.
        let t = DVec2::new(-g.y, g.x);
        along = if t.dot(along) < 0.0 { -t } else { t };
        (p, g) = settle(p + along * step, g);
        out.push((p.to_array(), g.to_array()));
    }
    Some(out)
}

/// Why a city has no `shore_walk`, in one line.
pub fn no_shore_line(city: &eo_data::CityId, why: &str) -> String {
    format!("bench: city {city} has no {SHORE_WALK} path: {why}")
}

/// `shore_walk`: `SHORE_WALK_M` along the shore nearest the spawn,
/// `SHORE_INLAND_M` inland of the shoreline, eye height over the ground,
/// looking out over the water with a +-55 degree sweep. For a city with no
/// water data or no shore within the field: the line that says why
/// (`no_shore_line`), returned and not printed, so that building the path
/// list says nothing and the run says it once (`super::path_run_lines`).
pub fn shore_segment(world: &World, spawn: [f32; 2], frames: usize, aspect: f32, far: f32) -> Result<Segment, String> {
    let city = &world.paths.city;
    let Some(water) = world.water.as_ref() else {
        return Err(no_shore_line(city, "no water data is loaded (the city's water files did not load)"));
    };
    let field = &water.field;
    let signed = |x: f64, z: f64| field.signed_at(x, z);
    let reach = field.size[0].hypot(field.size[1]);
    let from = [spawn[0] as f64, spawn[1] as f64];
    let Some(shore) = nearest_shore(&signed, from, reach) else {
        return Err(no_shore_line(city, &format!("the shore field has no shoreline within {reach:.0} m of the spawn ({:.0}, {:.0})", from[0], from[1])));
    };
    let Some(track) = shore_track(&signed, shore, SHORE_INLAND_M, SHORE_WALK_M, SHORE_SAMPLES) else {
        return Err(no_shore_line(city, &format!("the shore field is flat at the shoreline nearest the spawn ({:.0}, {:.0})", shore[0], shore[1])));
    };
    let eyes: Vec<Vec3> = track.iter().map(|(p, _)| Vec3::new(p[0] as f32, world.elevation.ground(p[0], p[1]) as f32 + EYE_HEIGHT_M, p[1] as f32)).collect();
    let looks: Vec<Vec3> = track.iter().map(|(_, g)| Vec3::new(g[0] as f32, 0.0, g[1] as f32)).collect();
    // Smooth the look direction (a shoreline is jagged at its wharves), as the promenade walk does.
    let smooth: Vec<Vec3> = (0..looks.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(64), (i + 64).min(looks.len() - 1));
            looks[a..=b].iter().fold(Vec3::ZERO, |s, v| s + *v).normalize_or(Vec3::X)
        })
        .collect();
    let (start, end) = (eyes[0], eyes[SHORE_SAMPLES]);
    let away = DVec2::from(shore).distance(DVec2::from(from));
    Ok(Segment {
        name: SHORE_WALK,
        description: format!(
            "eye {EYE_HEIGHT_M} m above the ground, {SHORE_INLAND_M} m inland of the shoreline (shore field) nearest the city's spawn ({:.0}, {:.0}), which is {away:.0} m away at ({:.0}, {:.0}); {SHORE_WALK_M} m along the shore ({:.0}, {:.0}) -> ({:.0}, {:.0}), looking out over the water with a +-55 degree sweep, one and a half times over the segment",
            from[0], from[1], shore[0], shore[1], start.x, start.z, end.x, end.z
        ),
        camera: Box::new(move |i, n| {
            let t = i as f32 / n.max(1) as f32;
            let k = ((t * SHORE_SAMPLES as f32) as usize).min(SHORE_SAMPLES);
            let yaw = yaw_of(smooth[k]) + 55f32.to_radians() * (std::f32::consts::TAU * 1.5 * t).sin();
            Camera { far, ..Camera::new(eyes[k], yaw, -0.04, aspect) }
        }),
        frames,
        paced: false,
        streams: true,
    })
}

/// Why a city with a tracked walk route has no `route_walk`, in one line.
pub fn no_route_line(city: &eo_data::CityId, why: &str) -> String {
    format!("bench: city {city} has no {ROUTE_WALK} path: {why}")
}

/// The point `s` metres along `path` (held at its end) and the unit direction there.
pub fn along_path(path: &[[f64; 2]], s: f64) -> ([f64; 2], [f64; 2]) {
    let mut left = s.max(0.0);
    let mut dir = [0.0, -1.0];
    for w in path.windows(2) {
        let (dx, dz) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let l = dx.hypot(dz);
        if l == 0.0 {
            continue;
        }
        dir = [dx / l, dz / l];
        if left <= l {
            return ([w[0][0] + dir[0] * left, w[0][1] + dir[1] * left], dir);
        }
        left -= l;
    }
    (*path.last().unwrap_or(&[0.0, 0.0]), dir)
}

/// `route_walk` (`name` is `ROUTE_WALK`) or `night_route_walk`: the walk of
/// `street_walk` (1.4 m/s at a nominal 60 fps, the view turning once) along
/// the longest stretch of the tracked route whose waypoints claim a
/// footway. The eye is `EYE_HEIGHT_M` over the drawn surface under it where
/// the run has a street world and one is drawn there (over the last drawn
/// height across a gap of the surface), else over the terrain, so a run
/// with `--no-streets` stands at the same places on the terrain. None
/// where no two waypoints in a row claim a footway.
pub fn route_segment(world: &World, route: &eo_player::walk_route::WalkRouteFile, name: &'static str, frames: usize, aspect: f32, far: f32) -> Option<Segment> {
    let run = route.longest_footway_run()?;
    let length = eo_player::routes::polyline_length(&run);
    let street = world.street.as_ref().map(|s| s.world.clone());
    let mut held: Option<f64> = None;
    let mut gaps = 0usize;
    let samples: Vec<(Vec3, f32)> = (0..=1024)
        .map(|i| {
            let (p, d) = along_path(&run, WALK_M_PER_FRAME as f64 * i as f64);
            let y = match &street {
                Some(s) => match s.paved_at(p[0], p[1]) {
                    Some(y) => {
                        held = Some(y);
                        y
                    }
                    None => {
                        gaps += 1;
                        held.unwrap_or_else(|| world.elevation.ground(p[0], p[1]))
                    }
                },
                None => world.elevation.ground(p[0], p[1]),
            };
            (Vec3::new(p[0] as f32, y as f32 + EYE_HEIGHT_M, p[1] as f32), yaw_of(Vec3::new(d[0] as f32, 0.0, d[1] as f32)))
        })
        .collect();
    let night = if name == NIGHT_ROUTE_WALK { "(sky) 21 h, clear -- " } else { "" };
    Some(Segment {
        name,
        description: format!(
            "{night}eye {EYE_HEIGHT_M} m above {} along the tracked walk route {} ({}): its longest stretch of footway waypoints, {length:.0} m from ({:.0}, {:.0}), walking 1.4 m/s (per frame at a nominal 60 fps) while the view turns one full 360 degrees over the segment",
            match &street {
                Some(_) => format!("the drawn street surface ({gaps} of {} camera places have none under them and keep the last drawn height)", samples.len()),
                None => "the terrain (no street world)".to_string(),
            },
            route.name,
            route.street,
            run[0][0],
            run[0][1]
        ),
        camera: Box::new(move |i, n| {
            let (eye, yaw) = samples[i.min(1024)];
            Camera { far, ..Camera::new(eye, yaw + std::f32::consts::TAU * i as f32 / n as f32, 0.0, aspect) }
        }),
        frames,
        paced: false,
        streams: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The overview stands over the middle of the extent, at the height
    /// that holds its diagonal in the frame's height.
    #[test]
    fn the_overview_holds_the_extents_diagonal() {
        let e = Extent::of_corners([-2172.194, 2653.776], [2172.194, -2653.776]);
        assert!(e.centre[0].abs() < 1e-9 && e.centre[1].abs() < 1e-9);
        assert!((e.half_diagonal_m - 2172.194f64.hypot(2653.776)).abs() < 1e-9);
        let alt = e.overview_altitude_m(52.0, 0.0);
        // straight down, the half diagonal subtends half the field of view from there.
        assert!(((e.half_diagonal_m / alt).atan().to_degrees() - 26.0).abs() < 1e-9, "{alt}");
        // leaning 7 degrees off straight down, the end of the diagonal behind the lean is
        // still inside the frame: it stands 19 degrees from straight down, 26 from the view's axis.
        let leaning = e.overview_altitude_m(52.0, 7f64.to_radians());
        assert!(leaning > alt && ((e.half_diagonal_m / leaning).atan().to_degrees() - 19.0).abs() < 1e-9, "{leaning}");
        assert_eq!(Extent::of_points([[3.0, 4.0], [-1.0, 10.0], [5.0, 6.0]].into_iter()), Some(Extent::of_corners([-1.0, 4.0], [5.0, 10.0])));
        assert_eq!(Extent::of_points(std::iter::empty()), None);
    }

    /// A straight shore (water east of x = 100): the nearest shore of a
    /// point on land is due east of it, the walk keeps 6 m inland and runs
    /// its length along the shore, looking east.
    #[test]
    fn a_straight_shore_is_found_and_walked_six_metres_inland() {
        let signed = |x: f64, _z: f64| x - 100.0;
        let shore = nearest_shore(&signed, [40.0, 7.0], 500.0).unwrap();
        assert!((shore[0] - 100.0).abs() < 1e-3 && (DVec2::from(shore) - DVec2::new(40.0, 7.0)).length() < 60.0 + SHORE_SEARCH_STEP_M, "{shore:?}");
        let track = shore_track(&signed, shore, 6.0, 160.0, 64).unwrap();
        assert_eq!(track.len(), 65);
        for (p, g) in &track {
            assert!((p[0] - 94.0).abs() < 1e-6 && (g[0] - 1.0).abs() < 1e-9 && g[1].abs() < 1e-9, "{p:?} {g:?}");
        }
        assert!(((track[64].0[1] - track[0].0[1]).abs() - 160.0).abs() < 1e-6);
        // from the water, the same shore.
        let shore = nearest_shore(&signed, [130.0, 0.0], 500.0).unwrap();
        assert!((shore[0] - 100.0).abs() < 1e-3, "{shore:?}");
    }

    /// Round an island (land inside radius 200): the walk stays 6 m inside
    /// the shore all the way and keeps its direction.
    #[test]
    fn a_curved_shore_is_followed() {
        let signed = |x: f64, z: f64| x.hypot(z) - 200.0;
        let shore = nearest_shore(&signed, [10.0, 0.0], 1000.0).unwrap();
        assert!((DVec2::from(shore).length() - 200.0).abs() < 1e-3);
        let track = shore_track(&signed, shore, 6.0, 160.0, 256).unwrap();
        let mut turned = 0.0;
        for w in track.windows(2) {
            let (a, b) = (DVec2::from(w[0].0), DVec2::from(w[1].0));
            assert!((b.length() - 194.0).abs() < 0.05, "{}", b.length());
            turned += a.perp_dot(b).atan2(a.dot(b));
        }
        // 160 m of a circle of radius 194 m, all one way.
        assert!((turned.abs() - 160.0 / 194.0).abs() < 0.01, "{turned}");
    }

    /// A path is followed by arc length, corner and all, and held at its end.
    #[test]
    fn a_path_is_followed_by_arc_length_and_held_at_its_end() {
        let path = [[0.0, 0.0], [0.0, -10.0], [5.0, -10.0]];
        assert_eq!(along_path(&path, 0.0), ([0.0, 0.0], [0.0, -1.0]));
        assert_eq!(along_path(&path, 4.0), ([0.0, -4.0], [0.0, -1.0]));
        assert_eq!(along_path(&path, 12.0), ([2.0, -10.0], [1.0, 0.0]));
        assert_eq!(along_path(&path, 99.0), ([5.0, -10.0], [1.0, 0.0]));
        let city = eo_data::CityId::parse(eo_data::city::SYDNEY).unwrap();
        assert_eq!(no_route_line(&city, "no two waypoints in a row claim a footway"), "bench: city sydney has no route_walk path: no two waypoints in a row claim a footway");
    }

    /// No shore within reach (all land, or a flat field): no path, and the
    /// line names the city and the path.
    #[test]
    fn a_city_without_a_shore_has_no_shore_walk_and_says_so() {
        assert_eq!(nearest_shore(&|_, _| -50.0, [0.0, 0.0], 400.0), None);
        assert_eq!(nearest_shore(&|x, _| x - 1000.0, [0.0, 0.0], 400.0), None);
        assert!(shore_track(&|_, _| 0.0, [0.0, 0.0], 6.0, 160.0, 8).is_none());
        let city = eo_data::CityId::parse(eo_data::fixture::CITY_ID).unwrap();
        let line = no_shore_line(&city, "no water data is loaded");
        assert_eq!(line, "bench: city fixture has no shore_walk path: no water data is loaded");
        assert_eq!(line.lines().count(), 1);
    }
}
