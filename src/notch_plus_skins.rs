//! Public Free-only stub for `notch_plus_skins`.
//!
//! All 8 Free Dynamic Notch themes render natively in `dynamic_notch.rs`. Optional AutumnDeck Plus
//! Dynamic Notch skins are excluded from the open-source repository.

use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1PathGeometry,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;

use crate::config::{NotchIdleMode, NotchShape, NotchTheme};
use crate::theme::ThemePalette;

#[inline]
fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

#[inline]
pub fn reset_last_shell_used_gpu() {}

#[derive(Clone, Debug)]
pub struct PlusSkinAnimState {
    pub time: f32,
    pub gear_angle: f32,
    pub balance_phase: f32,
    pub rpm_smooth: f32,
    pub audio_smooth: f32,
    pub hover_nx: f32,
    pub hover_ny: f32,
    pub hover_energy: f32,
    pub ripples: [(f32, f32, f32); 3],
    pub ripple_cursor: usize,
    pub ambient_ripple_cd: f32,
    pub bands: [f32; 12],
    pub is_media_tab: bool,
    pub is_preview: bool,
    pub hud_blend: f32,
    pub hud_kind: f32,
    pub hud_progress: f32,
    pub hud_split_x: f32,
}

impl Default for PlusSkinAnimState {
    fn default() -> Self {
        Self {
            time: 0.0,
            gear_angle: 0.0,
            balance_phase: 0.0,
            rpm_smooth: 0.0,
            audio_smooth: 0.0,
            hover_nx: 0.5,
            hover_ny: 0.5,
            hover_energy: 0.0,
            ripples: [(0.5, 0.5, 10.0); 3],
            ripple_cursor: 0,
            ambient_ripple_cd: 0.0,
            bands: [0.0; 12],
            is_media_tab: true,
            is_preview: false,
            hud_blend: 0.0,
            hud_kind: 0.0,
            hud_progress: 0.0,
            hud_split_x: 0.0,
        }
    }
}

#[allow(dead_code)]
impl PlusSkinAnimState {
    pub fn step(&mut self, _dt: f32, _cpu_pct: f32, _bass: f32, _mouse_inside: bool, _playing: bool) {}
    pub fn set_hover(&mut self, nx: f32, ny: f32) {
        self.hover_nx = nx;
        self.hover_ny = ny;
    }
    pub fn trigger_impulse(&mut self, _nx: f32, _ny: f32) {}
    pub fn for_preview(_phase: f32) -> Self {
        Self {
            is_preview: true,
            ..Self::default()
        }
    }
}

#[inline]
pub fn evict_plus_skin_rt(_rt: &ID2D1DCRenderTarget) {}

#[inline]
pub fn plus_uses_live_refraction(_theme: NotchTheme) -> bool {
    false
}

#[inline]
pub fn plus_has_thick_bezel(_theme: NotchTheme) -> bool {
    false
}

#[inline]
pub fn plus_expanded_media_layout(_theme: NotchTheme, s: f32) -> (f32, f32) {
    (0.0, 90.0 * s)
}

#[inline]
pub fn plus_expanded_content_insets_for_tab(
    _theme: NotchTheme,
    _is_media_tab: bool,
    _s: f32,
) -> (f32, f32) {
    (0.0, 0.0)
}

#[allow(dead_code)]
#[inline]
pub fn plus_expanded_content_insets(_theme: NotchTheme, _s: f32) -> (f32, f32) {
    (0.0, 0.0)
}

#[inline]
pub fn plus_notch_accent(
    _theme: NotchTheme,
    cover_rgb: (u8, u8, u8),
    media_playing: bool,
) -> (u8, u8, u8) {
    if media_playing {
        cover_rgb
    } else {
        (246, 186, 98)
    }
}

#[inline]
pub fn plus_notch_ink_palette(
    _theme: NotchTheme,
    alpha: f32,
) -> (D2D1_COLOR_F, D2D1_COLOR_F, D2D1_COLOR_F, D2D1_COLOR_F, D2D1_COLOR_F) {
    (
        rgba(250, 248, 244, alpha),
        rgba(174, 168, 160, alpha * 0.88),
        rgba(255, 255, 255, alpha * 0.06),
        rgba(255, 255, 255, alpha * 0.13),
        rgba(246, 206, 138, alpha * 0.18),
    )
}

#[allow(dead_code)]
#[inline]
pub fn plus_merged_top_bar_colors(
    _theme: NotchTheme,
) -> (D2D1_COLOR_F, D2D1_COLOR_F, D2D1_COLOR_F) {
    (
        rgba(14, 16, 22, 0.90),
        rgba(14, 16, 22, 0.90),
        rgba(255, 255, 255, 0.12),
    )
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_notch_shell(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _r: D2D_RECT_F,
    _eff_rad: f32,
    _ear_r: f32,
    _is_flush: bool,
    _s: f32,
    _theme: NotchTheme,
    _accent: (u8, u8, u8),
    _accent_override: Option<(u8, u8, u8)>,
    _pal: &ThemePalette,
    _anim: &PlusSkinAnimState,
    _refract_bmp: Option<&ID2D1Bitmap>,
    _refract_canvas: (f32, f32),
    _refract_enabled: bool,
    _flush_geo: Option<&ID2D1PathGeometry>,
    _flush_stroke: Option<&ID2D1PathGeometry>,
) {
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_compact_resting(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _r: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _idle_mode: NotchIdleMode,
    _anim: &PlusSkinAnimState,
    _bands: &[f32; 12],
    _cpu_pct: f32,
    _clock_str: &str,
    _tf_sub: Option<&IDWriteTextFormat>,
    _tf_micro: Option<&IDWriteTextFormat>,
    _alpha: f32,
) -> bool {
    false
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_visualizer(
    _rt: &ID2D1DCRenderTarget,
    _x0: f32,
    _x1: f32,
    _cy: f32,
    _max_h: f32,
    _s: f32,
    _theme: NotchTheme,
    _bands: &[f32; 12],
    _anim: &PlusSkinAnimState,
    _alpha: f32,
) -> bool {
    false
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_expanded_backdrop(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _r: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _anim: &PlusSkinAnimState,
    _bands: &[f32; 12],
    _alpha: f32,
) {
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_media_left_instrument(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _b: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _anim: &PlusSkinAnimState,
    _cpu_pct: f32,
    _alpha: f32,
) {
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_art_frame(
    _rt: &ID2D1DCRenderTarget,
    _art_r: D2D_RECT_F,
    _rad: f32,
    _s: f32,
    _theme: NotchTheme,
    _alpha: f32,
) {
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_volume_bar(
    _rt: &ID2D1DCRenderTarget,
    _slider_r: D2D_RECT_F,
    _frac: f32,
    _s: f32,
    _theme: NotchTheme,
    _accent_override: Option<(u8, u8, u8)>,
    _alpha: f32,
) -> bool {
    false
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_scrubber(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _seek_r: D2D_RECT_F,
    _seek_frac: f32,
    _dur: f32,
    _hovered: bool,
    _s: f32,
    _theme: NotchTheme,
    _progress_style: u8,
    _accent_override: Option<(u8, u8, u8)>,
    _anim: &PlusSkinAnimState,
    _alpha: f32,
) -> bool {
    false
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_play_disc(
    _rt: &ID2D1DCRenderTarget,
    _cx: f32,
    _cy: f32,
    _rad: f32,
    _s: f32,
    _theme: NotchTheme,
    _hovered: bool,
    _pressed: bool,
    _alpha: f32,
) -> Option<D2D1_COLOR_F> {
    None
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_control_pill(
    _rt: &ID2D1DCRenderTarget,
    _rect: D2D_RECT_F,
    _rad: f32,
    _s: f32,
    _theme: NotchTheme,
    _active: bool,
    _hovered: bool,
    _alpha: f32,
) {
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_transport_key(
    _rt: &ID2D1DCRenderTarget,
    _rect: D2D_RECT_F,
    _s: f32,
    _theme: NotchTheme,
    _hovered: bool,
    _pressed: bool,
    _alpha: f32,
) {
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_under_glass_glare(
    _rt: &ID2D1DCRenderTarget,
    _r: D2D_RECT_F,
    _rad: f32,
    _s: f32,
    _theme: NotchTheme,
    _is_media_tab: bool,
    _alpha: f32,
) {
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn draw_plus_theme_preview(
    _d2d: &ID2D1Factory,
    _rt: &ID2D1DCRenderTarget,
    _tf_label: &IDWriteTextFormat,
    _card_r: D2D_RECT_F,
    _u: f32,
    _theme: NotchTheme,
    _shape: NotchShape,
    _pal: &ThemePalette,
    _match_wp: bool,
    _custom_accent: Option<u32>,
    _phase: f32,
) {
}
