//! Shader sources that hold one city's places as literals: for a city
//! whose definition has the place (`eo_data::city::Pack`; San Francisco has
//! all of them) the source is the file itself, byte for byte; for any other
//! city the place is taken out of the text here, once, when the pipelines
//! are built. Nothing is added to a uniform and nothing runs per frame.
//!
//! * `water.wgsl`, `w_tidal`: the tidal jet drawn at the Golden Gate's
//!   mid-span (`Pack::StraitWaters`). Without the strait it returns no jet.
//! * `sky_volume.wgsl` and `lit_fog.wgsl`: the offshore fog bank west of a
//!   fixed plan x (`Pack::OffshoreFogBank`). Without it the offshore share
//!   is 0: the marine layer is the weather's alone.

use eo_data::city::Pack;
use std::borrow::Cow;

const TIDAL_HEAD: &str = "fn w_tidal(p: vec2<f32>, t: f32) -> vec2<f32> {\n";
const TIDAL_NONE: &str = "fn w_tidal(p: vec2<f32>, t: f32) -> vec2<f32> {\n    if (true) { return vec2<f32>(0.0); } // a city with no strait: no tidal jet\n";
const BANK: &str = "let off = smoothstep(-13000.0, -16000.0, p.x);";
const BANK_NONE: &str = "let off = 0.0; // a city with no offshore fog bank";

fn without(src: &'static str, file: &str, what: &str, with: &str) -> String {
    assert_eq!(src.matches(what).count(), 1, "{file}: the line `{}` moved", what.trim());
    src.replacen(what, with, 1)
}

/// water.wgsl with (`strait`) or without the tidal jet.
pub fn water_for(strait: bool) -> Cow<'static, str> {
    let src = include_str!("water.wgsl");
    if strait { Cow::Borrowed(src) } else { Cow::Owned(without(src, "water.wgsl", TIDAL_HEAD, TIDAL_NONE)) }
}

/// sky_volume.wgsl with (`bank`) or without the offshore fog bank.
pub fn sky_volume_for(bank: bool) -> Cow<'static, str> {
    let src = include_str!("sky_volume.wgsl");
    if bank { Cow::Borrowed(src) } else { Cow::Owned(without(src, "sky_volume.wgsl", BANK, BANK_NONE)) }
}

/// lit_fog.wgsl with (`bank`) or without the offshore fog bank.
pub fn lit_fog_for(bank: bool) -> Cow<'static, str> {
    let src = include_str!("lit_fog.wgsl");
    if bank { Cow::Borrowed(src) } else { Cow::Owned(without(src, "lit_fog.wgsl", BANK, BANK_NONE)) }
}

/// water.wgsl for this process's city.
pub fn water() -> Cow<'static, str> {
    water_for(eo_data::city::has(Pack::StraitWaters))
}

/// sky_volume.wgsl for this process's city.
pub fn sky_volume() -> Cow<'static, str> {
    sky_volume_for(eo_data::city::has(Pack::OffshoreFogBank))
}

/// lit_fog.wgsl for this process's city.
pub fn lit_fog() -> Cow<'static, str> {
    lit_fog_for(eo_data::city::has(Pack::OffshoreFogBank))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn san_franciscos_sources_are_the_files_and_another_citys_lose_only_the_place() {
        // San Francisco (this process): the files, byte for byte, not even copied.
        for (got, file) in [(water(), include_str!("water.wgsl")), (sky_volume(), include_str!("sky_volume.wgsl")), (lit_fog(), include_str!("lit_fog.wgsl"))] {
            assert!(matches!(got, Cow::Borrowed(_)));
            assert_eq!(got.as_ref(), file);
        }
        assert_eq!(water_for(true).as_ref(), include_str!("water.wgsl"));
        // another city: one line of each file differs.
        let w = water_for(false);
        assert_eq!(w.len(), include_str!("water.wgsl").len() + TIDAL_NONE.len() - TIDAL_HEAD.len());
        assert!(w.contains("if (true) { return vec2<f32>(0.0); }"));
        for (got, file) in [(sky_volume_for(false), include_str!("sky_volume.wgsl")), (lit_fog_for(false), include_str!("lit_fog.wgsl"))] {
            assert!(!got.contains("-13000.0, -16000.0") && got.contains("let off = 0.0;"));
            assert_eq!(got.len(), file.len() + BANK_NONE.len() - BANK.len());
            assert_eq!(got.lines().count(), file.lines().count());
            assert_eq!(got.lines().zip(file.lines()).filter(|(a, b)| a != b).count(), 1);
        }
    }

    /// The edited sources still compile and validate where their passes assemble them.
    #[test]
    fn another_citys_sources_parse_and_validate() {
        use wgpu::naga;
        let check = |name: &str, src: &str, validate: bool| {
            let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
            if validate {
                naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
            }
        };
        check("lit_fog.wgsl", &crate::lit_fog::shader_source_with(&lit_fog_for(false)), true);
        // water.wgsl as the surf pass assembles it (the water pass's own source is the same files and more).
        let bits = crate::water::ShaderBits { features: crate::water::FEAT_ALL, parts: eo_water::switches::city_parts(false), debug: 0.0, optics: false };
        check("water.wgsl", &crate::surf::shader_source_of(false, bits, &water_for(false)), true);
        // sky_volume.wgsl's volume module, as sky.rs builds it; San Francisco's first, to show the assembly is the pass's.
        for bank in [true, false] {
            let vol = sky_volume_for(bank);
            let (vol_src, _) = vol.split_once("// ---- noise module").expect("noise marker");
            check("sky_volume.wgsl", &format!("{}\n{vol_src}\n{}", crate::look::look_common_source(), include_str!("sky_clouds.wgsl")), false);
        }
    }
}
