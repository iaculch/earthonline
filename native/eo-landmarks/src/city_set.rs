//! A city's landmark set built from its own data file
//! (`eo_data::CityId::landmarks_file`, `public/data/<id>/<id>-landmarks.json.gz`,
//! written by `scripts/world-data/build-landmarks.py` from the city's
//! cleared data) instead of the compiled set of a city with
//! `Pack::Landmarks`.
//!
//! It is opt-in (`eo_landmarks::features::city_landmarks_in`:
//! `--city-landmarks` or `EO_CITY_LANDMARKS=1`, off by default) and each
//! part has its own switch (`features::CityFeature`). `LandmarkSet::build_with`
//! and `set::claimed_records_with` come here only for a city without the
//! pack, with a landmarks file and with the opt-in on, so a city with the
//! pack never reaches this file.
//!
//! This is the seam alone: no generator has landed, the file is not read,
//! the set is empty and no record is claimed, so a run with the opt-in on
//! draws and collides exactly as one without it.

use crate::LandmarkSet;
use anyhow::Result;

/// The city's set: empty until its generators land (the landmarks file is
/// not read yet, so a city whose file is not built loads as before).
pub fn build(_paths: &eo_data::DataPaths, _height_at: &(dyn Fn(f64, f64) -> Option<f64> + Sync), _ca: &eo_data::CaStandards) -> Result<LandmarkSet> {
    Ok(LandmarkSet::default())
}

/// The building records the city's set draws in place of their kit block,
/// by record id: none until a generator replaces one.
pub fn claimed_records() -> std::collections::HashSet<String> {
    Default::default()
}
