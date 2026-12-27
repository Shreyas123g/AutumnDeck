//! Public Free-only stub for `live_wallpaper_plus`.
//!
//! Proprietary AutumnDeck Plus HLSL shaders, 3D planet atlases, and paid content are excluded
//! from the open-source GitHub repository.

use crate::config::LiveWallpaperTheme;

#[inline]
pub fn plus_theme_shader_spec(_theme: LiveWallpaperTheme) -> Option<(&'static str, bool, u32, u32)> {
    None
}

#[allow(dead_code)]
pub struct MarsLandmarkInfo {
    pub name: &'static str,
    pub category: &'static str,
    pub lat: f32,
    pub lon: f32,
    pub elevation: &'static str,
    pub mission: &'static str,
    pub geology: &'static str,
    pub accent_hex: u32,
}

#[allow(dead_code)]
pub const MARS_LANDMARKS_16: [MarsLandmarkInfo; 0] = [];

#[allow(dead_code)]
#[inline]
pub fn mars_landmark_screen_uv(
    _landmark_idx: usize,
    _elapsed_sec: f32,
    _aspect: f32,
    _cursor: (f32, f32, f32, f32),
) -> Option<(f32, f32, f32)> {
    None
}

#[allow(dead_code)]
pub fn bake_mars_4k(_high_res: bool) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    Err("Not included in the open-source Free build".to_string())
}

#[allow(dead_code)]
pub fn composite_mars_landmark_preview(
    _rgba: &mut [u8],
    _ow: u32,
    _oh: u32,
    _selected_id: u32,
    _variant: u8,
) {
}
