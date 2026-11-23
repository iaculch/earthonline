//! Solar position: `computeSunDirection` of src/render/environment-ibl.js
//! (NOAA approximation) on the site and date the game uses: the process's
//! city (`site`; San Francisco, UTC-7, where none is installed), September 22
//! (day 265 of a common year, `day_of_year`).

use crate::math::{DEG, TAU, clamp};
use std::sync::atomic::{AtomicU64, Ordering};

/// San Francisco's site (`Site::DEFAULT`).
pub const LATITUDE_DEG: f64 = 37.7749;
pub const LONGITUDE_DEG: f64 = -122.4194;
pub const UTC_OFFSET_HOURS: f64 = -7.0;

/// Where the sun, the moon and the stars are seen from, and the local clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    /// Degrees north.
    pub latitude_deg: f64,
    /// Degrees east.
    pub longitude_deg: f64,
    /// The local clock's hours ahead of UTC, the same all year.
    pub utc_offset_hours: f64,
}

impl Site {
    /// San Francisco, Pacific daylight time: the site of a process that
    /// installs none (a unit test, a tool), and what eo-data's San Francisco
    /// definition installs (`eo_data::city::Site::SF`, the same numbers).
    pub const DEFAULT: Site = Site { latitude_deg: LATITUDE_DEG, longitude_deg: LONGITUDE_DEG, utc_offset_hours: UTC_OFFSET_HOURS };
}

static SITE: std::sync::OnceLock<Site> = std::sync::OnceLock::new();

/// The process's site: the installed one (`set_site`), else `Site::DEFAULT`.
pub fn site() -> Site {
    SITE.get().copied().unwrap_or(Site::DEFAULT)
}

/// Install the process's site, once, at start (eo-app, from the city's
/// definition). False, and nothing changes, where the site is not one (a
/// latitude past the poles, a number that is not finite) or another was
/// installed first.
pub fn set_site(s: Site) -> bool {
    let ok = s.latitude_deg.abs() <= 90.0 && s.longitude_deg.abs() <= 180.0 && s.utc_offset_hours.abs() <= 14.0;
    ok && *SITE.get_or_init(|| s) == s
}
/// `dayOfYearFromMonthDay(9, 22)`.
pub const DAY_OF_YEAR: f64 = 265.0;

/// The day of the year the sun is held on (`set_day_of_year`), as f64 bits;
/// NaN (from the start, and after `release_day`): not held, the live calendar
/// (`calendar_day`) places the sun, `DAY_OF_YEAR` on game day 0.
static DAY: AtomicU64 = AtomicU64::new(0x7ff8_0000_0000_0000);
/// The world clock the live calendar was last told (`set_calendar_clock`), s.
static CLOCK: AtomicU64 = AtomicU64::new(0f64.to_bits());

/// The game day of a world clock (s): eo-sky `weather::game_day`.
fn game_day_of(world_s: f64) -> f64 {
    (world_s.max(0.0) / 86400.0).floor()
}

/// The live calendar's window on the world clock's day, hours: over it the
/// date (and eo-sky's clear-sky state) moves on to the next game day's, so
/// nothing changes at the game day's boundary itself. The last three hours
/// of the world clock's day, its night (INFERRED: the world clock is not the
/// hour drawn in live play, which is the player's setting; any window works,
/// a night one keeps each game day's daytime its own).
pub const DAY_CHANGE_FROM_H: f64 = 21.0;
pub const DAY_CHANGE_TO_H: f64 = 24.0;
/// The live calendar's date moves through the window in this many steps (the
/// look frame's sky is integrated again on each: 0.05 deg of sun a step at
/// most, under the 0.4 deg a whole day moves it).
pub const DAY_CHANGE_STEPS: f64 = 8.0;

/// How far a world clock (s) is through its game day's change window, 0..1
/// (smoothstep over `DAY_CHANGE_FROM_H`..`DAY_CHANGE_TO_H`).
pub fn day_change(world_s: f64) -> f64 {
    let h = (world_s.max(0.0) - game_day_of(world_s) * 86400.0) / 3600.0;
    let t = ((h - DAY_CHANGE_FROM_H) / (DAY_CHANGE_TO_H - DAY_CHANGE_FROM_H)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A day of the year wrapped to a common year, 1 <= d < 366.
pub fn wrap_day(d: f64) -> f64 {
    (d - 1.0).rem_euclid(365.0) + 1.0
}

/// The live calendar's date of a game day: the game's start date
/// (`DAY_OF_YEAR`) plus the game day, wrapping (no live calendar: the start
/// date).
pub fn date_of_game_day(game_day: u32) -> f64 {
    if crate::season::features().live_calendar { wrap_day(DAY_OF_YEAR + game_day as f64) } else { DAY_OF_YEAR }
}

/// The live calendar's date at a world clock (s): the game day's date, moved
/// on toward the next one's through the night window in `DAY_CHANGE_STEPS`
/// steps (`--no-live-calendar`: always `DAY_OF_YEAR`).
pub fn calendar_day(world_s: f64) -> f64 {
    if !crate::season::features().live_calendar {
        return DAY_OF_YEAR;
    }
    let f = (day_change(world_s) * DAY_CHANGE_STEPS).round() / DAY_CHANGE_STEPS;
    wrap_day(DAY_OF_YEAR + game_day_of(world_s) + f)
}

/// Whether the live calendar listens to `set_calendar_clock` (`arm_calendar`).
static ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Let `set_calendar_clock` move the date: the renderer arms it when it makes
/// its sky (eo-render clouds.rs), so a process without a world clock drawn on
/// screen (a unit test asking for the weather of day 4) never moves the sun.
pub fn arm_calendar() {
    ARMED.store(true, Ordering::Relaxed);
}

/// Tell the live calendar the world clock (s); ignored until `arm_calendar`.
/// The one caller in live play is the renderer's weather at the frame's world
/// clock (eo-render sky.rs `weather_of`, a hand-off: until it lands the live
/// calendar stays on game day 0's date everywhere); the shot tool tells it a
/// shot's `world_time_s`. Nothing that asks for the weather of another time (a
/// forecast, a lookahead, eo-sky `weather::state_at`) moves it.
pub fn set_calendar_clock(world_s: f64) {
    if ARMED.load(Ordering::Relaxed) {
        CLOCK.store(world_s.to_bits(), Ordering::Relaxed);
    }
}

/// The world clock the live calendar was last told.
pub fn calendar_clock() -> f64 {
    f64::from_bits(CLOCK.load(Ordering::Relaxed))
}

/// The day of the year (1 = 1 January, a common year) the sun is placed on:
/// the held day (`set_day_of_year`, a shot's date), else the live calendar's
/// (`calendar_day`: `DAY_OF_YEAR` on game day 0, and always with
/// `--no-live-calendar`).
pub fn day_of_year() -> f64 {
    let d = f64::from_bits(DAY.load(Ordering::Relaxed));
    if d.is_nan() { calendar_day(calendar_clock()) } else { d }
}

/// Hold the sun on a day of the year (process-wide): a shot's date.
pub fn set_day_of_year(day: f64) {
    DAY.store(day.to_bits(), Ordering::Relaxed);
}

/// Let the live calendar place the sun (`calendar_day` at the world clock
/// `set_calendar_clock` was told); with `--no-live-calendar` that is
/// `DAY_OF_YEAR`, as held.
pub fn release_day() {
    DAY.store(f64::NAN.to_bits(), Ordering::Relaxed);
}

/// Whether the sun's day is held (a shot's date) rather than the live calendar's.
pub fn day_held() -> bool {
    !f64::from_bits(DAY.load(Ordering::Relaxed)).is_nan()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// Unit direction toward the sun (+x east, +y up, -z north).
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub altitude_deg: f64,
    /// Clockwise from north.
    pub azimuth_deg: f64,
    pub hour_angle_deg: f64,
}

impl Sun {
    pub fn dir(&self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
}

/// Wrap an hour into [0, 24) (`wrapHour`).
pub fn wrap_hour(hour: f64) -> f64 {
    let w = hour % 24.0;
    if w < 0.0 { w + 24.0 } else { w }
}

pub fn sun_direction(hour: f64) -> Sun {
    sun_at(day_of_year(), hour)
}

/// The sun on a day of the year at a local hour, at the process's site.
pub fn sun_at(day_of_year: f64, hour: f64) -> Sun {
    sun_at_site(&site(), day_of_year, hour)
}

/// The sun on a day of the year at a site's local hour.
pub fn sun_at_site(site: &Site, day_of_year: f64, hour: f64) -> Sun {
    let (latitude_deg, longitude_deg, utc_offset_hours) = (site.latitude_deg, site.longitude_deg, site.utc_offset_hours);
    let h = wrap_hour(hour);
    let gamma = (TAU / 365.0) * (day_of_year - 1.0 + (h - utc_offset_hours - 12.0) / 24.0);
    let eq_time = 229.18
        * (0.000075 + 0.001868 * gamma.cos() - 0.032077 * gamma.sin() - 0.014615 * (2.0 * gamma).cos() - 0.040849 * (2.0 * gamma).sin());
    let decl = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin() - 0.006758 * (2.0 * gamma).cos() + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.00148 * (3.0 * gamma).sin();
    let time_offset = eq_time + 4.0 * longitude_deg - 60.0 * utc_offset_hours;
    let true_solar = h * 60.0 + time_offset;
    let hour_angle = (true_solar / 4.0 - 180.0) * DEG;
    let lat = latitude_deg * DEG;
    let cos_zenith = clamp(lat.sin() * decl.sin() + lat.cos() * decl.cos() * hour_angle.cos(), -1.0, 1.0);
    let altitude = cos_zenith.asin();
    let az_south = hour_angle.sin().atan2(hour_angle.cos() * lat.sin() - decl.tan() * lat.cos());
    let mut az = az_south + std::f64::consts::PI;
    if az < 0.0 {
        az += TAU;
    }
    if az >= TAU {
        az -= TAU;
    }
    let ca = altitude.cos();
    Sun {
        x: az.sin() * ca,
        y: altitude.sin(),
        z: -az.cos() * ca,
        altitude_deg: altitude / DEG,
        azimuth_deg: az / DEG,
        hour_angle_deg: hour_angle / DEG,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `sun_at` as it was before the site was a value: San Francisco's constants in place.
    fn sun_at_san_francisco(day_of_year: f64, hour: f64) -> Sun {
        let h = wrap_hour(hour);
        let gamma = (TAU / 365.0) * (day_of_year - 1.0 + (h - UTC_OFFSET_HOURS - 12.0) / 24.0);
        let eq_time = 229.18
            * (0.000075 + 0.001868 * gamma.cos() - 0.032077 * gamma.sin() - 0.014615 * (2.0 * gamma).cos() - 0.040849 * (2.0 * gamma).sin());
        let decl = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin() - 0.006758 * (2.0 * gamma).cos() + 0.000907 * (2.0 * gamma).sin()
            - 0.002697 * (3.0 * gamma).cos()
            + 0.00148 * (3.0 * gamma).sin();
        let time_offset = eq_time + 4.0 * LONGITUDE_DEG - 60.0 * UTC_OFFSET_HOURS;
        let true_solar = h * 60.0 + time_offset;
        let hour_angle = (true_solar / 4.0 - 180.0) * DEG;
        let lat = LATITUDE_DEG * DEG;
        let cos_zenith = clamp(lat.sin() * decl.sin() + lat.cos() * decl.cos() * hour_angle.cos(), -1.0, 1.0);
        let altitude = cos_zenith.asin();
        let az_south = hour_angle.sin().atan2(hour_angle.cos() * lat.sin() - decl.tan() * lat.cos());
        let mut az = az_south + std::f64::consts::PI;
        if az < 0.0 {
            az += TAU;
        }
        if az >= TAU {
            az -= TAU;
        }
        let ca = altitude.cos();
        Sun { x: az.sin() * ca, y: altitude.sin(), z: -az.cos() * ca, altitude_deg: altitude / DEG, azimuth_deg: az / DEG, hour_angle_deg: hour_angle / DEG }
    }

    #[test]
    fn san_franciscos_sun_is_the_same_to_the_bit() {
        // no test installs a site: the process's is San Francisco's.
        assert_eq!(site(), Site::DEFAULT);
        assert_eq!(Site::DEFAULT, Site { latitude_deg: 37.7749, longitude_deg: -122.4194, utc_offset_hours: -7.0 });
        let bits = |s: &Sun| [s.x, s.y, s.z, s.altitude_deg, s.azimuth_deg, s.hour_angle_deg].map(f64::to_bits);
        let mut n = 0;
        for day in [1.0, 80.0, 172.0, DAY_OF_YEAR, DAY_OF_YEAR + 0.125, 355.0, 365.0] {
            for k in 0..=2400 {
                let hour = k as f64 * 0.01;
                let was = sun_at_san_francisco(day, hour);
                assert_eq!(bits(&sun_at(day, hour)), bits(&was), "day {day} hour {hour}");
                assert_eq!(bits(&sun_at_site(&Site::DEFAULT, day, hour)), bits(&was), "day {day} hour {hour}");
                n += 1;
            }
        }
        assert_eq!(n, 7 * 2401);
    }

    #[test]
    fn a_southern_site_has_its_noon_sun_in_the_north_and_its_seasons_turned() {
        let south = Site { latitude_deg: -33.87, longitude_deg: 151.21, utc_offset_hours: 10.0 };
        // local solar noon is near 12 on the clock (the offset is the longitude's hour).
        let noon = |site: &Site, day: f64| (0..=240).map(|k| sun_at_site(site, day, 9.0 + k as f64 * 0.025)).max_by(|a, b| a.altitude_deg.total_cmp(&b.altitude_deg)).unwrap();
        let (june, december) = (noon(&south, 172.0), noon(&south, 355.0));
        // toward the north (-z), high in December (summer), low in June.
        assert!(june.z < -0.5 && (june.azimuth_deg < 20.0 || june.azimuth_deg > 340.0), "{june:?}");
        assert!((june.altitude_deg - (90.0 - 33.87 - 23.44)).abs() < 0.5, "{june:?}");
        assert!((december.altitude_deg - (90.0 - 33.87 + 23.44)).abs() < 0.5, "{december:?}");
        // San Francisco's is in the south (+z), high in June.
        let (sf_june, sf_december) = (noon(&Site::DEFAULT, 172.0), noon(&Site::DEFAULT, 355.0));
        assert!(sf_june.z > 0.0 && sf_december.z > 0.5 && sf_june.altitude_deg > sf_december.altitude_deg + 40.0, "{sf_june:?} {sf_december:?}");
        // a site that is not one is refused before anything is installed, and nothing is installed here.
        assert!(!set_site(Site { latitude_deg: 91.0, ..south }));
        assert!(!set_site(Site { longitude_deg: f64::NAN, ..south }));
        assert_eq!(site(), Site::DEFAULT);
    }

    #[test]
    fn the_day_defaults_to_the_game_date() {
        assert_eq!(day_of_year(), DAY_OF_YEAR);
    }

    #[test]
    fn the_calendar_moves_with_the_game_day_through_the_night() {
        // (the process's features are the defaults: the live calendar on)
        let h = |d: f64, hour: f64| d * 86400.0 + hour * 3600.0;
        assert_eq!(calendar_day(0.0), DAY_OF_YEAR);
        assert_eq!(calendar_day(h(0.0, 20.9)), DAY_OF_YEAR);
        assert_eq!(calendar_day(h(1.0, 0.0)), DAY_OF_YEAR + 1.0);
        assert_eq!(calendar_day(h(3.0, 12.0)), DAY_OF_YEAR + 3.0);
        // the year wraps: 100 game days from 22 September is 31 December + 0 .. 1 January
        assert_eq!(calendar_day(h(100.0, 12.0)), 365.0);
        assert_eq!(calendar_day(h(101.0, 12.0)), 1.0);
        assert_eq!(date_of_game_day(101), 1.0);
        // through the window the date moves in small steps and never jumps
        let mut prev = calendar_day(h(5.0, 20.0));
        let mut steps = 0;
        for k in 0..=600 {
            let d = calendar_day(h(5.0, 20.0 + k as f64 * 0.01));
            let step = d - prev;
            assert!((0.0..=1.0 / DAY_CHANGE_STEPS + 1e-9).contains(&step), "step {step} at {k}");
            steps += (step > 0.0) as usize;
            prev = d;
        }
        assert_eq!(steps, DAY_CHANGE_STEPS as usize);
        assert!((prev - (DAY_OF_YEAR + 6.0)).abs() < 1e-9);
        // and the sun at a fixed hour moves at most 0.05 deg a step
        let a = sun_at(DAY_OF_YEAR + 5.0, 13.0);
        let b = sun_at(DAY_OF_YEAR + 5.0 + 1.0 / DAY_CHANGE_STEPS, 13.0);
        assert!((a.altitude_deg - b.altitude_deg).abs() < 0.06 && (a.azimuth_deg - b.azimuth_deg).abs() < 0.06, "{a:?} {b:?}");
    }
}
