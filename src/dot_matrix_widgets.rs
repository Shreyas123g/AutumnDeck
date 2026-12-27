//! Bespoke Dot Matrix (Mono Industrial) Animated Direct2D Widget Collection.
//!
//! Swiss/Braun industrial-precision hardware aesthetic:
//! - 3 curated finishes: Matte Obsidian (`#151618`), Matte Chalk (`#F2F1EC`), Frosted Liquid Glass.
//! - 1 restrained signature crimson accent (`#D71921`), zero glossy gradients or neon clutter.
//! - Original procedural 5x7 circular-dot LED matrix font renderer (`FillEllipse`) with live
//!   minute-change LED cascade interpolation.
//! - True non-rectangular silhouettes: pure circles, stadium capsules (`r = h/2`), architectural
//!   squircles, and borderless floating circular tactile buttons.
//! - 100% original design & naming (no third-party trademarks or font files).

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

use windows::core::w;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Factory, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_LAYER_PARAMETERS1, D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{AppConfig, ClockElemId};
use crate::desktop_widgets::{
    begin_elem_xf_slot, chrono_local, end_elem_xf_slot, make_resolved_tf_single_line,
    record_elem_box_slot, AppTileDrawItem, ClockElemBox, WidgetHitZone, PT_TO_PX,
};
use crate::horology_pbr::{lunar_phase_0_to_1, rgb_u32};
use crate::system_media::{BtDeviceKind, CcSnapshot, MediaSnapshot};
use crate::taskbar_styler::VizSnapshot;
use crate::theme::resolve_palette_for;
use crate::widgets_extra::{
    audio_switcher_layout, days_in_month_pub, first_weekday_of_month_pub, month_name_to_num_pub,
    month_num_to_name_pub, pomodoro_button_layout, quote_for_category, resolve_world_clock_slots,
    search_engine_name, ExtRuntimeState, ExtWidgetId,
};
use crate::widgets_phase2::cc_tile_pos;

pub const DOT_CRIMSON_RGB: u32 = 0xD71921;
pub const DOT_OBSIDIAN_BG_RGB: u32 = 0x151618;
pub const DOT_OBSIDIAN_FG_RGB: u32 = 0xF4F4F0;
pub const DOT_CHALK_BG_RGB: u32 = 0xF2F1EC;
pub const DOT_CHALK_FG_RGB: u32 = 0x141416;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DotMatrixFinish {
    Obsidian,
    Chalk,
    FrostedGlass,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DotMatrixClockVariant {
    AnalogDial,
    StackedDigital,
    CircularDigital,
}

impl DotMatrixFinish {
    pub const ALL: [DotMatrixFinish; 3] = [
        DotMatrixFinish::Obsidian,
        DotMatrixFinish::Chalk,
        DotMatrixFinish::FrostedGlass,
    ];

    #[allow(dead_code)]
    pub fn idx(self) -> usize {
        match self {
            DotMatrixFinish::Obsidian => 0,
            DotMatrixFinish::Chalk => 1,
            DotMatrixFinish::FrostedGlass => 2,
        }
    }

    pub fn from_idx(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            DotMatrixFinish::Obsidian => "dot_matrix_obsidian",
            DotMatrixFinish::Chalk => "dot_matrix_chalk",
            DotMatrixFinish::FrostedGlass => "dot_matrix_glass",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DotMatrixFinish::Obsidian => "Dot Matrix · Obsidian",
            DotMatrixFinish::Chalk => "Dot Matrix · Chalk",
            DotMatrixFinish::FrostedGlass => "Dot Matrix · Frosted Glass",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            DotMatrixFinish::Obsidian => "Matte obsidian charcoal • Circular LED dots & crimson accent",
            DotMatrixFinish::Chalk => "Warm matte architectural chalk • Deep ink dots & crimson accent",
            DotMatrixFinish::FrostedGlass => "Frosted liquid glass rim • Crisp white LED dots & crimson accent",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            DotMatrixFinish::Obsidian => "Obsidian",
            DotMatrixFinish::Chalk => "Chalk",
            DotMatrixFinish::FrostedGlass => "Frosted",
        }
    }

    pub fn default_colors(self) -> (u32, u32, u32) {
        match self {
            DotMatrixFinish::Obsidian => (DOT_CRIMSON_RGB, DOT_OBSIDIAN_FG_RGB, DOT_OBSIDIAN_BG_RGB),
            DotMatrixFinish::Chalk => (DOT_CRIMSON_RGB, DOT_CHALK_FG_RGB, DOT_CHALK_BG_RGB),
            DotMatrixFinish::FrostedGlass => (DOT_CRIMSON_RGB, 0xFFFFFF, 0x202630),
        }
    }

    /// Returns true if this finish uses light matte surface with dark ink dots.
    pub fn is_light(self) -> bool {
        matches!(self, DotMatrixFinish::Chalk)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DotPalette {
    pub finish: DotMatrixFinish,
    pub surface: D2D1_COLOR_F,
    pub glass_veil: D2D1_COLOR_F,
    pub border: D2D1_COLOR_F,
    pub top_rim: D2D1_COLOR_F,
    pub shadow: D2D1_COLOR_F,
    pub fg: D2D1_COLOR_F,
    #[allow(dead_code)]
    pub fg_rgb: u32,
    pub muted: D2D1_COLOR_F,
    pub dim_dot: D2D1_COLOR_F,
    pub pill_bg: D2D1_COLOR_F,
    pub inv_bg: D2D1_COLOR_F,
    pub inv_fg: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    #[allow(dead_code)]
    pub accent_rgb: u32,
}

fn blend_u32_rgb(a: u32, b: u32, t: f32) -> u32 {
    let tf = t.clamp(0.0, 1.0);
    let (ar, ag, ab) = ((a >> 16) & 0xFF, (a >> 8) & 0xFF, a & 0xFF);
    let (br, bg, bb) = ((b >> 16) & 0xFF, (b >> 8) & 0xFF, b & 0xFF);
    let r = (ar as f32 + (br as f32 - ar as f32) * tf).round().clamp(0.0, 255.0) as u32;
    let g = (ag as f32 + (bg as f32 - ag as f32) * tf).round().clamp(0.0, 255.0) as u32;
    let b = (ab as f32 + (bb as f32 - ab as f32) * tf).round().clamp(0.0, 255.0) as u32;
    (r << 16) | (g << 8) | b
}

impl DotPalette {
    #[allow(dead_code)]
    pub fn resolve(
        finish: DotMatrixFinish,
        custom_accent: Option<u32>,
        custom_fg: Option<u32>,
        custom_bg: Option<u32>,
        custom_border: Option<u32>,
        glass_alpha_u8: Option<u8>,
    ) -> Self {
        Self::resolve_with_wp(
            finish,
            None,
            custom_accent,
            custom_fg,
            custom_bg,
            custom_border,
            glass_alpha_u8,
        )
    }

    pub fn resolve_with_wp(
        finish: DotMatrixFinish,
        wp_pal: Option<&crate::theme::ThemePalette>,
        custom_accent: Option<u32>,
        custom_fg: Option<u32>,
        custom_bg: Option<u32>,
        custom_border: Option<u32>,
        glass_alpha_u8: Option<u8>,
    ) -> Self {
        let wp_acc = wp_pal.map(|p| crate::theme::rgb_to_u32(p.accent));
        let wp_light = wp_pal.map(|p| crate::theme::rgb_to_u32(p.accent_light));
        let wp_deep = wp_pal.map(|p| crate::theme::rgb_to_u32(p.accent_deep));
        let wp_glass = wp_pal.map(|p| crate::theme::rgb_to_u32(p.glass_top));
        let accent_rgb = custom_accent.or(wp_acc).unwrap_or(DOT_CRIMSON_RGB);
        let (base_bg_rgb, base_fg_rgb) = match finish {
            DotMatrixFinish::Obsidian => (
                wp_glass
                    .map(|g| blend_u32_rgb(DOT_OBSIDIAN_BG_RGB, blend_u32_rgb(g, wp_deep.unwrap_or(g), 0.35), 0.42))
                    .unwrap_or(DOT_OBSIDIAN_BG_RGB),
                wp_light
                    .map(|l| blend_u32_rgb(DOT_OBSIDIAN_FG_RGB, l, 0.16))
                    .unwrap_or(DOT_OBSIDIAN_FG_RGB),
            ),
            DotMatrixFinish::Chalk => (
                wp_light
                    .map(|l| blend_u32_rgb(DOT_CHALK_BG_RGB, l, 0.24))
                    .unwrap_or(DOT_CHALK_BG_RGB),
                wp_deep
                    .map(|d| blend_u32_rgb(DOT_CHALK_FG_RGB, d, 0.28))
                    .unwrap_or(DOT_CHALK_FG_RGB),
            ),
            DotMatrixFinish::FrostedGlass => (
                wp_acc
                    .map(|a| blend_u32_rgb(0x202630, a, 0.46))
                    .unwrap_or(0x202630),
                wp_light
                    .map(|l| blend_u32_rgb(0xFFFFFF, l, 0.14))
                    .unwrap_or(0xFFFFFF),
            ),
        };
        let fg_rgb = custom_fg.unwrap_or(base_fg_rgb);
        let bg_rgb = custom_bg.unwrap_or(base_bg_rgb);
        let inv_fg_rgb = if finish.is_light() {
            bg_rgb
        } else {
            DOT_CHALK_FG_RGB
        };

        let (surface, glass_veil, border, top_rim, shadow, muted_a, dim_a, pill_bg) = match finish {
            DotMatrixFinish::Obsidian => {
                let op = glass_alpha_u8
                    .map(|g| if g < 20 { g as f32 / 255.0 } else { (0.86 + (g as f32 / 255.0) * 0.13).clamp(0.86, 0.99) })
                    .unwrap_or(0.98);
                let (b_rgb, b_a) = if let Some(cb) = custom_border {
                    (cb, 0.45)
                } else if let Some(wl) = wp_light {
                    (wl, 0.34)
                } else {
                    (0xFFFFFF, 0.08)
                };
                (
                    rgb_u32(bg_rgb, op),
                    rgb_u32(bg_rgb, 0.0),
                    rgb_u32(b_rgb, b_a),
                    rgb_u32(wp_light.unwrap_or(0xFFFFFF), if wp_pal.is_some() { 0.18 } else { 0.05 }),
                    rgb_u32(0x000000, 0.36),
                    0.50,
                    0.15,
                    rgb_u32(wp_acc.unwrap_or(0xFFFFFF), if wp_pal.is_some() { 0.22 } else { 0.09 }),
                )
            }
            DotMatrixFinish::Chalk => {
                let op = glass_alpha_u8
                    .map(|g| if g < 20 { g as f32 / 255.0 } else { (0.88 + (g as f32 / 255.0) * 0.11).clamp(0.88, 0.99) })
                    .unwrap_or(0.985);
                let (b_rgb, b_a) = if let Some(cb) = custom_border {
                    (cb, 0.45)
                } else if let Some(wa) = wp_acc {
                    (wa, 0.32)
                } else {
                    (0x141416, 0.10)
                };
                (
                    rgb_u32(bg_rgb, op),
                    rgb_u32(bg_rgb, 0.0),
                    rgb_u32(b_rgb, b_a),
                    rgb_u32(0xFFFFFF, 0.45),
                    rgb_u32(0x000000, 0.22),
                    0.52,
                    0.15,
                    rgb_u32(wp_acc.unwrap_or(0x141416), if wp_pal.is_some() { 0.16 } else { 0.08 }),
                )
            }
            DotMatrixFinish::FrostedGlass => {
                let tint_a = glass_alpha_u8
                    .map(|g| (0.12 + (g as f32 / 255.0) * 0.20).clamp(0.10, 0.36))
                    .unwrap_or(0.18);
                let surf_rgb = custom_bg.unwrap_or_else(|| {
                    wp_light
                        .map(|l| blend_u32_rgb(0xF0F4FA, l, 0.52))
                        .unwrap_or(0xF0F4FA)
                });
                let veil_rgb = wp_glass
                    .map(|g| blend_u32_rgb(0x12161E, g, 0.44))
                    .unwrap_or(0x12161E);
                let (b_rgb, b_a) = if let Some(cb) = custom_border {
                    (cb, 0.65)
                } else if let Some(wl) = wp_light {
                    (wl, 0.56)
                } else {
                    (0xFFFFFF, 0.34)
                };
                (
                    rgb_u32(surf_rgb, if wp_pal.is_some() { (tint_a + 0.08).min(0.46) } else { tint_a }),
                    rgb_u32(veil_rgb, if wp_pal.is_some() { 0.30 } else { 0.24 }),
                    rgb_u32(b_rgb, b_a),
                    rgb_u32(wp_light.unwrap_or(0xFFFFFF), if wp_pal.is_some() { 0.38 } else { 0.24 }),
                    rgb_u32(0x000000, 0.26),
                    0.66,
                    0.22,
                    rgb_u32(wp_acc.unwrap_or(0xFFFFFF), if wp_pal.is_some() { 0.26 } else { 0.16 }),
                )
            }
        };

        Self {
            finish,
            surface,
            glass_veil,
            border,
            top_rim,
            shadow,
            fg: rgb_u32(fg_rgb, 0.98),
            fg_rgb,
            muted: rgb_u32(fg_rgb, muted_a),
            dim_dot: rgb_u32(fg_rgb, dim_a),
            pill_bg,
            inv_bg: rgb_u32(fg_rgb, 0.98),
            inv_fg: rgb_u32(inv_fg_rgb, 0.98),
            accent: rgb_u32(accent_rgb, 1.0),
            accent_rgb,
        }
    }
}

// =============================================================================
// MONOTONIC HARDWARE ANIMATION CLOCK + MINUTE CASCADE STATE
// =============================================================================

static DOT_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_MIN_KEY: AtomicU64 = AtomicU64::new(u64::MAX);
static LAST_MIN_PREV: AtomicU64 = AtomicU64::new(0);
static LAST_MIN_FLIP_MS: AtomicU64 = AtomicU64::new(0);

#[inline]
pub fn dot_anim_time_secs(live: bool, fx_viz: Option<&VizSnapshot>) -> f32 {
    if !live {
        return 0.0;
    }
    if let Some(v) = fx_viz {
        if v.phase > 0.0001 {
            return v.phase;
        }
    }
    DOT_EPOCH.get_or_init(Instant::now).elapsed().as_secs_f32()
}

fn minute_cascade_state(cur_min: u32, live: bool) -> (f32, Option<u32>) {
    if !live {
        return (1.0, None);
    }
    let now_ms = DOT_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let cur = cur_min as u64;
    let prev_key = LAST_MIN_KEY.load(Ordering::Relaxed);
    if prev_key == u64::MAX {
        LAST_MIN_KEY.store(cur, Ordering::Relaxed);
        LAST_MIN_PREV.store(cur, Ordering::Relaxed);
        return (1.0, None);
    }
    if prev_key != cur {
        LAST_MIN_PREV.store(prev_key, Ordering::Relaxed);
        LAST_MIN_KEY.store(cur, Ordering::Relaxed);
        LAST_MIN_FLIP_MS.store(now_ms, Ordering::Relaxed);
    }
    let flip_ms = LAST_MIN_FLIP_MS.load(Ordering::Relaxed);
    if flip_ms == 0 || now_ms < flip_ms {
        return (1.0, None);
    }
    let elapsed = (now_ms - flip_ms) as f32;
    if elapsed >= 380.0 {
        (1.0, None)
    } else {
        let prev_m = LAST_MIN_PREV.load(Ordering::Relaxed) as u32;
        ((elapsed / 380.0).clamp(0.0, 1.0), Some(prev_m))
    }
}

// =============================================================================
// ORIGINAL 5x7 CIRCULAR-DOT LED MATRIX FONT ENGINE (100% PROCEDURAL)
// =============================================================================

fn dot_glyph(ch: char) -> (&'static [u8; 7], usize) {
    // Each row bitmask uses MSB at col 0: for width 5, bit 4 = col 0 .. bit 0 = col 4.
    const G0: [u8; 7] = [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110];
    const G1: [u8; 7] = [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110];
    const G2: [u8; 7] = [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111];
    const G3: [u8; 7] = [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110];
    const G4: [u8; 7] = [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010];
    const G5: [u8; 7] = [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110];
    const G6: [u8; 7] = [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110];
    const G7: [u8; 7] = [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000];
    const G8: [u8; 7] = [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110];
    const G9: [u8; 7] = [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110];
    const GCOL: [u8; 7] = [0b00, 0b00, 0b10, 0b00, 0b10, 0b00, 0b00];
    const GDOT: [u8; 7] = [0b00, 0b00, 0b00, 0b00, 0b00, 0b00, 0b10];
    const GPCT: [u8; 7] = [0b10001, 0b00010, 0b00100, 0b00100, 0b01000, 0b10001, 0b00000];
    const GDEG: [u8; 7] = [0b010, 0b101, 0b010, 0b000, 0b000, 0b000, 0b000];
    const GDASH: [u8; 7] = [0b0000, 0b0000, 0b0000, 0b1110, 0b0000, 0b0000, 0b0000];
    const GPLUS: [u8; 7] = [0b000, 0b010, 0b010, 0b111, 0b010, 0b010, 0b000];
    const GSPC: [u8; 7] = [0, 0, 0, 0, 0, 0, 0];
    const GA: [u8; 7] = [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001];
    const GC: [u8; 7] = [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110];
    const GD: [u8; 7] = [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110];
    const GF: [u8; 7] = [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000];
    const GK: [u8; 7] = [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001];
    const GM: [u8; 7] = [0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001];
    const GP: [u8; 7] = [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000];

    match ch {
        '0' => (&G0, 5),
        '1' => (&G1, 5),
        '2' => (&G2, 5),
        '3' => (&G3, 5),
        '4' => (&G4, 5),
        '5' => (&G5, 5),
        '6' => (&G6, 5),
        '7' => (&G7, 5),
        '8' => (&G8, 5),
        '9' => (&G9, 5),
        ':' => (&GCOL, 2),
        '.' => (&GDOT, 2),
        '%' => (&GPCT, 5),
        '°' => (&GDEG, 3),
        '-' => (&GDASH, 4),
        '+' => (&GPLUS, 3),
        'A' | 'a' => (&GA, 5),
        'C' | 'c' => (&GC, 5),
        'D' | 'd' => (&GD, 5),
        'F' | 'f' => (&GF, 5),
        'K' | 'k' => (&GK, 5),
        'M' | 'm' => (&GM, 5),
        'P' | 'p' => (&GP, 5),
        _ => (&GSPC, 2),
    }
}

pub fn measure_dot_text(s: &str, step: f32, gap_cols: f32) -> f32 {
    let chars: Vec<char> = s.chars().collect();
    if chars.is_empty() {
        return 0.0;
    }
    let mut cols = 0.0f32;
    for (i, &ch) in chars.iter().enumerate() {
        let (_, w) = dot_glyph(ch);
        cols += (w.saturating_sub(1)) as f32;
        if i + 1 < chars.len() {
            cols += 1.0 + gap_cols;
        }
    }
    cols * step
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dot_text(
    rt: &ID2D1RenderTarget,
    text: &str,
    x: f32,
    y: f32,
    step: f32,
    dot_r: f32,
    color: D2D1_COLOR_F,
    gap_cols: f32,
    colon_color: Option<D2D1_COLOR_F>,
    cascade: f32,
    prev_text: Option<&str>,
) {
    let Ok(br_main) = rt.CreateSolidColorBrush(&color, None) else {
        return;
    };
    let br_colon = colon_color.and_then(|c| rt.CreateSolidColorBrush(&c, None).ok());
    let chars: Vec<char> = text.chars().collect();
    let prev_chars: Option<Vec<char>> = prev_text.map(|p| p.chars().collect());

    let mut cx = x;
    for (ci, &ch) in chars.iter().enumerate() {
        let (rows, w) = dot_glyph(ch);
        let prev_glyph = prev_chars
            .as_ref()
            .and_then(|pc| pc.get(ci).copied())
            .map(dot_glyph);
        let br_use = if ch == ':' {
            br_colon.as_ref().unwrap_or(&br_main)
        } else {
            &br_main
        };
        for r in 0..7 {
            let row_bits = rows[r];
            for c in 0..w {
                let shift = (w - 1) - c;
                let on_new = ((row_bits >> shift) & 1) != 0;
                let on_old = prev_glyph
                    .map(|(pr, pw)| c < pw && ((pr[r] >> ((pw - 1) - c)) & 1) != 0)
                    .unwrap_or(false);
                let (alpha, rad_scale) = if cascade >= 0.999 || prev_glyph.is_none() {
                    if on_new {
                        (1.0, 1.0)
                    } else {
                        (0.0, 1.0)
                    }
                } else {
                    let row_delay = (r as f32 / 7.0) * 0.45 + (c as f32 / (w.max(1) as f32)) * 0.12;
                    let t = ((cascade - row_delay) / 0.43).clamp(0.0, 1.0);
                    if on_new && on_old {
                        (1.0, 1.0)
                    } else if on_new && !on_old {
                        (t, 0.45 + 0.55 * t)
                    } else if !on_new && on_old {
                        (1.0 - t, 1.0 - 0.55 * t)
                    } else {
                        (0.0, 1.0)
                    }
                };
                if alpha > 0.02 {
                    let r_eff = (dot_r * rad_scale).max(0.4);
                    if alpha < 0.98 {
                        let base_c = if ch == ':' {
                            colon_color.unwrap_or(color)
                        } else {
                            color
                        };
                        let c_a = D2D1_COLOR_F {
                            a: (base_c.a * alpha).clamp(0.0, 1.0),
                            ..base_c
                        };
                        if let Ok(br_tmp) = rt.CreateSolidColorBrush(&c_a, None) {
                            rt.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: Vector2 {
                                        X: cx + c as f32 * step,
                                        Y: y + r as f32 * step,
                                    },
                                    radiusX: r_eff,
                                    radiusY: r_eff,
                                },
                                &br_tmp,
                            );
                        }
                    } else {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 {
                                    X: cx + c as f32 * step,
                                    Y: y + r as f32 * step,
                                },
                                radiusX: r_eff,
                                radiusY: r_eff,
                            },
                            br_use,
                        );
                    }
                }
            }
        }
        cx += (w as f32 + gap_cols) * step;
    }
}

// =============================================================================
// CLEAN SILHOUETTE PLATES & PRIMITIVE HELPERS (ZERO GLOSS / ZERO AI SLOP)
// =============================================================================

unsafe fn make_round_stroke(d2d: Option<&ID2D1Factory>) -> Option<ID2D1StrokeStyle> {
    let f = d2d?;
    let props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        dashCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        miterLimit: 4.0,
        ..Default::default()
    };
    f.CreateStrokeStyle(&props, None).ok()
}

unsafe fn draw_txt(
    rt: &ID2D1RenderTarget,
    txt: &str,
    tf: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    br: &ID2D1SolidColorBrush,
) {
    if txt.is_empty() || rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    let tr_txt = crate::i18n::tr(txt);
    let wide: Vec<u16> = tr_txt.encode_utf16().collect();
    rt.DrawText(
        &wide,
        tf,
        &rect,
        br,
        D2D1_DRAW_TEXT_OPTIONS_CLIP,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Clean flat matte OR frosted liquid glass rounded/stadium silhouette plate.
pub unsafe fn draw_dot_plate_rr(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    s: f32,
    pal: &DotPalette,
    show_shadow: bool,
) {
    let w = (rect.right - rect.left).max(1.0);
    let h = (rect.bottom - rect.top).max(1.0);
    let r = radius.min(w * 0.5).min(h * 0.5);
    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: r,
        radiusY: r,
    };

    if show_shadow {
        // Subtle grounded elevation shadow (2 crisp layered passes, never glowing halos)
        for &(dy, expand, a_mul) in &[(6.0, 2.0, 0.35), (2.5, 0.5, 0.50)] {
            let sh_c = D2D1_COLOR_F {
                a: (pal.shadow.a * a_mul).clamp(0.0, 0.5),
                ..pal.shadow
            };
            if let Ok(sh_br) = rt.CreateSolidColorBrush(&sh_c, None) {
                let sh_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: rect.left - expand * s,
                        top: rect.top + (dy - expand * 0.5) * s,
                        right: rect.right + expand * s,
                        bottom: rect.bottom + (dy + expand * 0.5) * s,
                    },
                    radiusX: (r + expand * s).min((w + 2.0 * expand * s) * 0.5),
                    radiusY: (r + expand * s).min((h + 2.0 * expand * s) * 0.5),
                };
                rt.FillRoundedRectangle(&sh_rr, &sh_br);
            }
        }
    }

    if pal.finish == DotMatrixFinish::FrostedGlass {
        if let Ok(veil_br) = rt.CreateSolidColorBrush(&pal.glass_veil, None) {
            rt.FillRoundedRectangle(&rr, &veil_br);
        }
    }
    if let Ok(bg_br) = rt.CreateSolidColorBrush(&pal.surface, None) {
        rt.FillRoundedRectangle(&rr, &bg_br);
    }

    // Subtle crisp top inner hairline on Frosted Glass only (pure architectural glass edge)
    if pal.finish == DotMatrixFinish::FrostedGlass {
        if let Ok(top_br) = rt.CreateSolidColorBrush(&pal.top_rim, None) {
            let inset_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.left + 1.0 * s,
                    top: rect.top + 1.0 * s,
                    right: rect.right - 1.0 * s,
                    bottom: rect.bottom - 1.0 * s,
                },
                radiusX: (r - 1.0 * s).max(0.0),
                radiusY: (r - 1.0 * s).max(0.0),
            };
            rt.DrawRoundedRectangle(&inset_rr, &top_br, 0.75 * s, None);
        }
    }

    if let Ok(rim_br) = rt.CreateSolidColorBrush(&pal.border, None) {
        rt.DrawRoundedRectangle(&rr, &rim_br, 1.05 * s, None);
    }
}

/// Clean flat matte OR frosted liquid glass pure circle silhouette plate.
pub unsafe fn draw_dot_plate_circle(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    s: f32,
    pal: &DotPalette,
    show_shadow: bool,
) {
    if show_shadow {
        for &(dy, expand, a_mul) in &[(6.0, 2.0, 0.35), (2.5, 0.5, 0.50)] {
            let sh_c = D2D1_COLOR_F {
                a: (pal.shadow.a * a_mul).clamp(0.0, 0.5),
                ..pal.shadow
            };
            if let Ok(sh_br) = rt.CreateSolidColorBrush(&sh_c, None) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 {
                            X: cx,
                            Y: cy + dy * s,
                        },
                        radiusX: r + expand * s,
                        radiusY: r + expand * s,
                    },
                    &sh_br,
                );
            }
        }
    }
    let ell = D2D1_ELLIPSE {
        point: Vector2 { X: cx, Y: cy },
        radiusX: r,
        radiusY: r,
    };
    if pal.finish == DotMatrixFinish::FrostedGlass {
        if let Ok(veil_br) = rt.CreateSolidColorBrush(&pal.glass_veil, None) {
            rt.FillEllipse(&ell, &veil_br);
        }
    }
    if let Ok(bg_br) = rt.CreateSolidColorBrush(&pal.surface, None) {
        rt.FillEllipse(&ell, &bg_br);
    }
    if pal.finish == DotMatrixFinish::FrostedGlass {
        if let Ok(top_br) = rt.CreateSolidColorBrush(&pal.top_rim, None) {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: (r - 1.0 * s).max(1.0),
                    radiusY: (r - 1.0 * s).max(1.0),
                },
                &top_br,
                0.75 * s,
                None,
            );
        }
    }
    if let Ok(rim_br) = rt.CreateSolidColorBrush(&pal.border, None) {
        rt.DrawEllipse(&ell, &rim_br, 1.05 * s, None);
    }
}

/// Draws a clean geometric dotted circular ring gauge (like Vitals CPU/RAM, Drives, Power).
#[allow(clippy::too_many_arguments)]
unsafe fn draw_dot_ring_gauge(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    count: usize,
    frac: f32,
    lit_r: f32,
    dim_r: f32,
    active_col: D2D1_COLOR_F,
    dim_col: D2D1_COLOR_F,
) {
    let lit = ((frac.clamp(0.0, 1.0) * count as f32).round() as usize).min(count);
    let Ok(br_act) = rt.CreateSolidColorBrush(&active_col, None) else {
        return;
    };
    let Ok(br_dim) = rt.CreateSolidColorBrush(&dim_col, None) else {
        return;
    };
    for i in 0..count {
        let a = (i as f32 / count as f32) * TAU - FRAC_PI_2;
        let is_lit = i < lit;
        let dr = if is_lit { lit_r } else { dim_r };
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 {
                    X: cx + a.cos() * radius,
                    Y: cy + a.sin() * radius,
                },
                radiusX: dr,
                radiusY: dr,
            },
            if is_lit { &br_act } else { &br_dim },
        );
    }
}

/// Draws a clean circular arc stroke via `ID2D1PathGeometry`.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_vec_arc(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    cx: f32,
    cy: f32,
    r: f32,
    start_rad: f32,
    sweep_rad: f32,
    stroke_w: f32,
    br: &ID2D1SolidColorBrush,
    cap: Option<&ID2D1StrokeStyle>,
) {
    let Some(f) = d2d else { return; };
    if sweep_rad.abs() < 0.02 || r < 0.5 {
        return;
    }
    let Ok(geo) = f.CreatePathGeometry() else { return; };
    let Ok(sink) = geo.Open() else { return; };
    let p0 = Vector2 {
        X: cx + start_rad.cos() * r,
        Y: cy + start_rad.sin() * r,
    };
    let end_rad = start_rad + sweep_rad;
    let p1 = Vector2 {
        X: cx + end_rad.cos() * r,
        Y: cy + end_rad.sin() * r,
    };
    sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
    sink.AddArc(&D2D1_ARC_SEGMENT {
        point: p1,
        size: D2D_SIZE_F {
            width: r,
            height: r,
        },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: if sweep_rad.abs() > PI {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        },
    });
    sink.EndFigure(D2D1_FIGURE_END_OPEN);
    let _ = sink.Close();
    rt.DrawGeometry(&geo, br, stroke_w, cap);
}

unsafe fn fill_triangle(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    p0: Vector2,
    p1: Vector2,
    p2: Vector2,
    br: &ID2D1SolidColorBrush,
) {
    let Some(f) = d2d else { return; };
    let Ok(geo) = f.CreatePathGeometry() else { return; };
    let Ok(sink) = geo.Open() else { return; };
    sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_FILLED);
    sink.AddLine(p1);
    sink.AddLine(p2);
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    let _ = sink.Close();
    rt.FillGeometry(&geo, br, None);
}

// Crisp geometric hardware icons for Control Center, Music, Power/Bluetooth, Search
#[allow(clippy::too_many_arguments)]
unsafe fn draw_vec_cc_icon(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    idx: usize,
    cx: f32,
    cy: f32,
    s: f32,
    col: D2D1_COLOR_F,
    cap: Option<&ID2D1StrokeStyle>,
) {
    let Ok(br) = rt.CreateSolidColorBrush(&col, None) else { return; };
    let sw = 1.9 * s;
    match idx {
        0 => {
            // Wi-Fi arcs + center dot
            draw_vec_arc(rt, d2d, cx, cy + 5.5 * s, 11.5 * s, -PI * 0.78, PI * 0.56, sw, &br, cap);
            draw_vec_arc(rt, d2d, cx, cy + 5.5 * s, 6.8 * s, -PI * 0.76, PI * 0.52, sw, &br, cap);
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy + 6.5 * s },
                    radiusX: 1.8 * s,
                    radiusY: 1.8 * s,
                },
                &br,
            );
        }
        1 => {
            // Bluetooth rune
            let x0 = cx - 4.5 * s;
            let xm = cx;
            let x1 = cx + 5.0 * s;
            let yt = cy - 9.0 * s;
            let yu = cy - 4.5 * s;
            let yd = cy + 4.5 * s;
            let yb = cy + 9.0 * s;
            rt.DrawLine(Vector2 { X: xm, Y: yt }, Vector2 { X: xm, Y: yb }, &br, sw, cap);
            rt.DrawLine(Vector2 { X: xm, Y: yt }, Vector2 { X: x1, Y: yu }, &br, sw, cap);
            rt.DrawLine(Vector2 { X: x1, Y: yu }, Vector2 { X: x0, Y: yd }, &br, sw, cap);
            rt.DrawLine(Vector2 { X: x0, Y: yu }, Vector2 { X: x1, Y: yd }, &br, sw, cap);
            rt.DrawLine(Vector2 { X: x1, Y: yd }, Vector2 { X: xm, Y: yb }, &br, sw, cap);
        }
        2 => {
            // Airplane
            rt.DrawLine(Vector2 { X: cx, Y: cy - 9.0 * s }, Vector2 { X: cx, Y: cy + 8.5 * s }, &br, sw, cap);
            rt.DrawLine(Vector2 { X: cx - 9.0 * s, Y: cy + 1.0 * s }, Vector2 { X: cx + 9.0 * s, Y: cy + 1.0 * s }, &br, sw, cap);
            rt.DrawLine(Vector2 { X: cx - 3.5 * s, Y: cy + 7.5 * s }, Vector2 { X: cx + 3.5 * s, Y: cy + 7.5 * s }, &br, sw * 0.9, cap);
        }
        4 => {
            // Battery / Energy bolt
            draw_vec_bolt(rt, d2d, cx, cy, 9.0 * s, &br);
        }
        6 => {
            // Night Light crescent moon
            draw_vec_arc(rt, d2d, cx, cy, 8.2 * s, -PI * 0.35, PI * 1.38, sw, &br, cap);
            draw_vec_arc(rt, d2d, cx + 3.6 * s, cy - 2.6 * s, 6.2 * s, PI * 0.25, PI * 0.85, sw * 0.9, &br, cap);
        }
        7 => {
            // Hotspot concentric broadcast arcs
            draw_vec_arc(rt, d2d, cx, cy, 9.5 * s, -PI * 0.85, PI * 0.70, sw * 0.85, &br, cap);
            draw_vec_arc(rt, d2d, cx, cy, 9.5 * s, PI * 0.15, PI * 0.70, sw * 0.85, &br, cap);
            draw_vec_arc(rt, d2d, cx, cy, 5.5 * s, -PI * 0.80, PI * 0.60, sw * 0.85, &br, cap);
            draw_vec_arc(rt, d2d, cx, cy, 5.5 * s, PI * 0.20, PI * 0.60, sw * 0.85, &br, cap);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 2.0 * s, radiusY: 2.0 * s }, &br);
        }
        _ => {
            // Clean geometric hardware symbol (concentric dot / screen)
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - 8.5 * s,
                    top: cy - 6.0 * s,
                    right: cx + 8.5 * s,
                    bottom: cy + 5.5 * s,
                },
                radiusX: 2.2 * s,
                radiusY: 2.2 * s,
            };
            rt.DrawRoundedRectangle(&rr, &br, sw * 0.9, None);
            rt.DrawLine(
                Vector2 { X: cx - 4.0 * s, Y: cy + 8.5 * s },
                Vector2 { X: cx + 4.0 * s, Y: cy + 8.5 * s },
                &br,
                sw * 0.9,
                cap,
            );
        }
    }
}

unsafe fn draw_vec_bolt(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    cx: f32,
    cy: f32,
    r: f32,
    br: &ID2D1SolidColorBrush,
) {
    let Some(f) = d2d else { return; };
    let Ok(geo) = f.CreatePathGeometry() else { return; };
    let Ok(sink) = geo.Open() else { return; };
    sink.BeginFigure(Vector2 { X: cx + r * 0.15, Y: cy - r }, D2D1_FIGURE_BEGIN_FILLED);
    sink.AddLine(Vector2 { X: cx - r * 0.62, Y: cy + r * 0.08 });
    sink.AddLine(Vector2 { X: cx - r * 0.02, Y: cy + r * 0.08 });
    sink.AddLine(Vector2 { X: cx - r * 0.18, Y: cy + r });
    sink.AddLine(Vector2 { X: cx + r * 0.62, Y: cy - r * 0.08 });
    sink.AddLine(Vector2 { X: cx + r * 0.04, Y: cy - r * 0.08 });
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    let _ = sink.Close();
    rt.FillGeometry(&geo, br, None);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_vec_bt_device_icon(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    kind: BtDeviceKind,
    cx: f32,
    cy: f32,
    s: f32,
    br: &ID2D1SolidColorBrush,
    cap: Option<&ID2D1StrokeStyle>,
) {
    let sw = 1.8 * s;
    match kind {
        BtDeviceKind::Audio => {
            // Minimal headphones arch + earcups
            draw_vec_arc(rt, d2d, cx, cy + 1.0 * s, 9.5 * s, PI, PI, sw, br, cap);
            let left_cup = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - 11.5 * s, top: cy + 0.5 * s, right: cx - 7.5 * s, bottom: cy + 8.5 * s },
                radiusX: 2.0 * s,
                radiusY: 2.0 * s,
            };
            let right_cup = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx + 7.5 * s, top: cy + 0.5 * s, right: cx + 11.5 * s, bottom: cy + 8.5 * s },
                radiusX: 2.0 * s,
                radiusY: 2.0 * s,
            };
            rt.FillRoundedRectangle(&left_cup, br);
            rt.FillRoundedRectangle(&right_cup, br);
        }
        BtDeviceKind::Mouse => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - 6.5 * s, top: cy - 9.5 * s, right: cx + 6.5 * s, bottom: cy + 9.5 * s },
                radiusX: 6.5 * s,
                radiusY: 6.5 * s,
            };
            rt.DrawRoundedRectangle(&rr, br, sw, None);
            rt.DrawLine(Vector2 { X: cx, Y: cy - 5.5 * s }, Vector2 { X: cx, Y: cy - 1.5 * s }, br, sw, cap);
        }
        BtDeviceKind::Keyboard => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - 10.5 * s, top: cy - 6.0 * s, right: cx + 10.5 * s, bottom: cy + 6.0 * s },
                radiusX: 2.4 * s,
                radiusY: 2.4 * s,
            };
            rt.DrawRoundedRectangle(&rr, br, sw, None);
            for c in -2..=2 {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx + c as f32 * 3.4 * s, Y: cy - 1.5 * s },
                        radiusX: 1.0 * s,
                        radiusY: 1.0 * s,
                    },
                    br,
                );
            }
            rt.DrawLine(Vector2 { X: cx - 5.0 * s, Y: cy + 2.5 * s }, Vector2 { X: cx + 5.0 * s, Y: cy + 2.5 * s }, br, 1.4 * s, cap);
        }
        BtDeviceKind::Phone => {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - 5.8 * s, top: cy - 9.5 * s, right: cx + 5.8 * s, bottom: cy + 9.5 * s },
                radiusX: 2.2 * s,
                radiusY: 2.2 * s,
            };
            rt.DrawRoundedRectangle(&rr, br, sw, None);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy + 6.5 * s }, radiusX: 1.1 * s, radiusY: 1.1 * s }, br);
        }
        _ => {
            // Crisp Bluetooth rune
            let x0 = cx - 4.0 * s;
            let xm = cx;
            let x1 = cx + 4.5 * s;
            let yt = cy - 8.5 * s;
            let yu = cy - 4.0 * s;
            let yd = cy + 4.0 * s;
            let yb = cy + 8.5 * s;
            rt.DrawLine(Vector2 { X: xm, Y: yt }, Vector2 { X: xm, Y: yb }, br, sw, cap);
            rt.DrawLine(Vector2 { X: xm, Y: yt }, Vector2 { X: x1, Y: yu }, br, sw, cap);
            rt.DrawLine(Vector2 { X: x1, Y: yu }, Vector2 { X: x0, Y: yd }, br, sw, cap);
            rt.DrawLine(Vector2 { X: x0, Y: yu }, Vector2 { X: x1, Y: yd }, br, sw, cap);
            rt.DrawLine(Vector2 { X: x1, Y: yd }, Vector2 { X: xm, Y: yb }, br, sw, cap);
        }
    }
}

/// Resolves Mono font family for Dot Matrix micro-headers (Cascadia Mono -> Consolas -> Segoe UI).
const DOT_MONO_FAMS: &[windows::core::PCWSTR] = &[w!("Cascadia Mono"), w!("Consolas"), w!("Segoe UI")];
const DOT_SANS_FAMS: &[windows::core::PCWSTR] = &[w!("SF Pro Display"), w!("Segoe UI")];

// =============================================================================
// 1. CORE CLOCK WIDGET — 3 SILHOUETTES x 3 FINISHES (ANALOG / STACKED / CIRCLE)
// =============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dot_matrix_clock(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    variant: DotMatrixClockVariant,
    finish: DotMatrixFinish,
    _is_hovered: bool,
    fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 8]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 8];
    }
    if cfg.is_datetime_all_elements_off() {
        return;
    }

    let (lw, lh) = crate::desktop_widgets::dt_logical_size(cfg);
    let w = lw * s;
    let h = lh * s;
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;

    let pal_theme = resolve_palette_for(cfg, cfg.dt_match_wallpaper);
    let tr_card = cfg.dt_elem_transforms[ClockElemId::Card.idx()];
    let card_tuple = (x, y, x + w, y + h);
    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, ClockElemId::Card.idx(), tr_card, card_tuple, s);
    }

    let custom_acc = if cfg.dt_match_wallpaper {
        Some(crate::theme::rgb_to_u32(pal_theme.accent))
    } else if cfg.dt_use_custom_color {
        Some(cfg.dt_script_rgb)
    } else {
        None
    };
    let custom_fg = if cfg.dt_use_custom_color && !cfg.dt_match_wallpaper {
        Some(cfg.dt_digits_rgb)
    } else {
        None
    };
    let custom_bg = tr_card.color_rgb.or_else(|| {
        if cfg.dt_use_custom_color && !cfg.dt_match_wallpaper {
            Some(cfg.dt_bg_rgb)
        } else {
            None
        }
    });
    let dpal = DotPalette::resolve_with_wp(
        finish,
        cfg.dt_match_wallpaper.then_some(&pal_theme),
        custom_acc,
        custom_fg,
        custom_bg,
        tr_card.border_rgb,
        Some(cfg.dt_glass_alpha),
    );

    let live = cfg.widgets_live_material;
    let t_secs = dot_anim_time_secs(live, fx_viz);
    let st = GetLocalTime();
    let now = chrono_local();
    let round_cap = make_round_stroke(d2d);

    // 1. Silhouette Plate
    if cfg.dt_show_plate && tr_card.visible {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g = begin_elem_xf_slot(rt, ClockElemId::Card.idx(), tr_card, card_tuple, s, &mut nb);
        match variant {
            DotMatrixClockVariant::AnalogDial | DotMatrixClockVariant::CircularDigital => {
                draw_dot_plate_circle(rt, cx, cy, (w.min(h) * 0.5) - 2.0 * s, s, &dpal, true);
            }
            DotMatrixClockVariant::StackedDigital => {
                draw_dot_plate_rr(
                    rt,
                    D2D_RECT_F {
                        left: x + 2.0 * s,
                        top: y + 2.0 * s,
                        right: x + w - 2.0 * s,
                        bottom: y + h - 2.0 * s,
                    },
                    30.0 * s,
                    s,
                    &dpal,
                    true,
                );
            }
        }
        end_elem_xf_slot(rt, g);
    }

    let tr_day = cfg.dt_elem_transforms[ClockElemId::Day.idx()];
    let tr_time = cfg.dt_elem_transforms[ClockElemId::Clock.idx()];
    let tr_orb = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
    let tr_date = cfg.dt_elem_transforms[ClockElemId::Date.idx()];
    let elem_col_opt = |tr: crate::config::ClockElemTransform, fallback: D2D1_COLOR_F| -> D2D1_COLOR_F {
        tr.color_rgb.map(|c| rgb_u32(c, fallback.a)).unwrap_or(fallback)
    };
    let day_font = if !cfg.dt_elem_fonts[ClockElemId::Day.idx()].trim().is_empty() {
        cfg.dt_elem_fonts[ClockElemId::Day.idx()].as_str()
    } else if !cfg.dt_elem_fonts[ClockElemId::Date.idx()].trim().is_empty() {
        cfg.dt_elem_fonts[ClockElemId::Date.idx()].as_str()
    } else {
        cfg.dt_font_day.as_str()
    };
    let day_fs = (tr_day.font_scale_pct as f32 / 100.0).clamp(0.60, 1.80);
    let date_fs = (tr_date.font_scale_pct as f32 / 100.0).clamp(0.60, 1.80);

    let tf_mono = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        day_font,
        DOT_MONO_FAMS,
        8.8 * PT_TO_PX * s * day_fs,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    );
    let tf_mono_c = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        if !cfg.dt_elem_fonts[ClockElemId::Date.idx()].trim().is_empty() {
            cfg.dt_elem_fonts[ClockElemId::Date.idx()].as_str()
        } else {
            day_font
        },
        DOT_MONO_FAMS,
        8.6 * PT_TO_PX * s * date_fs,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    );

    match variant {
        DotMatrixClockVariant::AnalogDial => {
            let r_ring = w.min(h) * 0.425;
            // 60-dot outer track (Orb slot)
            if cfg.dt_show_orb && tr_orb.visible {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(
                    rt,
                    ClockElemId::Orb.idx(),
                    tr_orb,
                    (cx - r_ring, cy - r_ring, cx + r_ring, cy + r_ring),
                    s,
                    &mut slice_opt,
                );
                let fg_c = elem_col_opt(tr_orb, dpal.fg);
                let mu_c = dpal.muted;
                if let (Ok(br_maj), Ok(br_min)) = (
                    rt.CreateSolidColorBrush(&fg_c, None),
                    rt.CreateSolidColorBrush(&mu_c, None),
                ) {
                    for i in 0..60 {
                        let a = (i as f32 / 60.0) * TAU - FRAC_PI_2;
                        let is_maj = i % 5 == 0;
                        let is_card = i % 15 == 0;
                        let dr = if is_card { 2.8 * s } else if is_maj { 2.0 * s } else { 1.0 * s };
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 {
                                    X: cx + a.cos() * r_ring,
                                    Y: cy + a.sin() * r_ring,
                                },
                                radiusX: dr,
                                radiusY: dr,
                            },
                            if is_maj { &br_maj } else { &br_min },
                        );
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Dot-matrix day-of-month ("17") at 4:30 (Date slot)
            if cfg.dt_show_date && tr_date.visible {
                let dx = cx + 18.0 * s;
                let dy = cy + 16.0 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(
                    rt,
                    ClockElemId::Date.idx(),
                    tr_date,
                    (dx - 4.0 * s, dy - 4.0 * s, dx + 38.0 * s, dy + 24.0 * s),
                    s,
                    &mut slice_opt,
                );
                let day_s = format!("{:02}", now.day);
                draw_dot_text(
                    rt,
                    &day_s,
                    dx,
                    dy,
                    2.7 * s,
                    1.0 * s,
                    elem_col_opt(tr_date, dpal.fg),
                    1.2,
                    None,
                    1.0,
                    None,
                );
                end_elem_xf_slot(rt, g);
            }

            // Baton hands + crimson sweeping second hand (Time slot)
            if cfg.dt_show_clock && tr_time.visible {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(
                    rt,
                    ClockElemId::Clock.idx(),
                    tr_time,
                    (cx - r_ring * 0.85, cy - r_ring * 0.85, cx + r_ring * 0.85, cy + r_ring * 0.85),
                    s,
                    &mut slice_opt,
                );
                let ms_frac = if live { st.wMilliseconds as f32 / 1000.0 } else { 0.0 };
                let sec = st.wSecond as f32 + ms_frac;
                let min = st.wMinute as f32 + sec / 60.0;
                let hr = (st.wHour % 12) as f32 + min / 60.0;

                let hand_col = elem_col_opt(tr_time, dpal.fg);
                if let Ok(br_h) = rt.CreateSolidColorBrush(&hand_col, None) {
                    let ha = (hr / 12.0) * TAU - FRAC_PI_2;
                    rt.DrawLine(
                        Vector2 { X: cx, Y: cy },
                        Vector2 {
                            X: cx + ha.cos() * (r_ring * 0.52),
                            Y: cy + ha.sin() * (r_ring * 0.52),
                        },
                        &br_h,
                        5.2 * s,
                        round_cap.as_ref(),
                    );
                    let ma = (min / 60.0) * TAU - FRAC_PI_2;
                    rt.DrawLine(
                        Vector2 { X: cx, Y: cy },
                        Vector2 {
                            X: cx + ma.cos() * (r_ring * 0.78),
                            Y: cy + ma.sin() * (r_ring * 0.78),
                        },
                        &br_h,
                        3.8 * s,
                        round_cap.as_ref(),
                    );
                }

                if cfg.dt_show_seconds {
                    let sa = (sec / 60.0) * TAU - FRAC_PI_2;
                    if let Ok(br_red) = rt.CreateSolidColorBrush(&dpal.accent, None) {
                        rt.DrawLine(
                            Vector2 {
                                X: cx - sa.cos() * 14.0 * s,
                                Y: cy - sa.sin() * 14.0 * s,
                            },
                            Vector2 {
                                X: cx + sa.cos() * (r_ring * 0.86),
                                Y: cy + sa.sin() * (r_ring * 0.86),
                            },
                            &br_red,
                            1.9 * s,
                            round_cap.as_ref(),
                        );
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 { X: cx, Y: cy },
                                radiusX: 5.2 * s,
                                radiusY: 5.2 * s,
                            },
                            &br_red,
                        );
                    }
                    let pin_c = if finish.is_light() {
                        rgb_u32(DOT_CHALK_BG_RGB, 1.0)
                    } else {
                        rgb_u32(DOT_OBSIDIAN_BG_RGB, 1.0)
                    };
                    if let Ok(br_pin) = rt.CreateSolidColorBrush(&pin_c, None) {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 { X: cx, Y: cy },
                                radiusX: 1.9 * s,
                                radiusY: 1.9 * s,
                            },
                            &br_pin,
                        );
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        DotMatrixClockVariant::StackedDigital => {
            // Crisp monospace date header ("THU • DEC 17")
            if cfg.dt_show_weekday && tr_day.visible {
                let hdr_rc = D2D_RECT_F {
                    left: x + 22.0 * s,
                    top: y + 18.0 * s,
                    right: x + w - 18.0 * s,
                    bottom: y + 38.0 * s,
                };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(
                    rt,
                    ClockElemId::Day.idx(),
                    tr_day,
                    (hdr_rc.left, hdr_rc.top, hdr_rc.right, hdr_rc.bottom),
                    s,
                    &mut slice_opt,
                );
                if let (Some(tf), Ok(br_m)) = (
                    tf_mono.as_ref(),
                    rt.CreateSolidColorBrush(&elem_col_opt(tr_day, dpal.muted), None),
                ) {
                    let wd = now.weekday_name.get(..3).unwrap_or("DAY").to_ascii_uppercase();
                    let mo = now.month_name.get(..3).unwrap_or("MON").to_ascii_uppercase();
                    let s_hdr = format!("{} • {} {}", wd, mo, now.day);
                    draw_txt(rt, &s_hdr, tf, hdr_rc, &br_m);
                }
                end_elem_xf_slot(rt, g);
            }

            // Giant stacked 5x7 dot-matrix HH / MM with live minute cascade
            if cfg.dt_show_clock && tr_time.visible {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(
                    rt,
                    ClockElemId::Clock.idx(),
                    tr_time,
                    (x + 20.0 * s, y + 48.0 * s, x + w - 20.0 * s, y + h - 18.0 * s),
                    s,
                    &mut slice_opt,
                );
                let disp_h = if cfg.widgets_24h {
                    now.hour
                } else {
                    let h12 = now.hour % 12;
                    if h12 == 0 { 12 } else { h12 }
                };
                let hh_s = format!("{:02}", disp_h);
                let mm_s = format!("{:02}", now.minute);
                let (cascade, prev_m) = minute_cascade_state(now.minute, live);
                let prev_mm_s = prev_m.map(|pm| format!("{:02}", pm));
                let t_col = elem_col_opt(tr_time, dpal.fg);
                draw_dot_text(rt, &hh_s, x + 25.0 * s, y + 52.0 * s, 8.6 * s, 3.3 * s, t_col, 1.5, None, 1.0, None);
                draw_dot_text(
                    rt,
                    &mm_s,
                    x + 25.0 * s,
                    y + 118.0 * s,
                    8.6 * s,
                    3.3 * s,
                    t_col,
                    1.5,
                    None,
                    cascade,
                    prev_mm_s.as_deref(),
                );
                end_elem_xf_slot(rt, g);
            }

            // Breathing crimson live seconds dot at bottom-right (Orb slot)
            if cfg.dt_show_seconds && tr_orb.visible {
                let ox = x + 156.0 * s;
                let oy = y + 166.0 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(
                    rt,
                    ClockElemId::Orb.idx(),
                    tr_orb,
                    (ox - 10.0 * s, oy - 10.0 * s, ox + 10.0 * s, oy + 10.0 * s),
                    s,
                    &mut slice_opt,
                );
                let pulse = if live { 0.55 + 0.45 * (t_secs * TAU).sin() } else { 1.0 };
                let ac = D2D1_COLOR_F {
                    a: (0.65 + 0.35 * pulse).clamp(0.0, 1.0),
                    ..elem_col_opt(tr_orb, dpal.accent)
                };
                if let Ok(br_dot) = rt.CreateSolidColorBrush(&ac, None) {
                    let dr = (5.2 + if live { pulse * 0.9 } else { 0.0 }) * s;
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: ox, Y: oy },
                            radiusX: dr,
                            radiusY: dr,
                        },
                        &br_dot,
                    );
                }
                end_elem_xf_slot(rt, g);
            }
        }

        DotMatrixClockVariant::CircularDigital => {
            let r_ring = w.min(h) * 0.425;
            // Subtle 60-dot outer ring with active crimson second marker
            if tr_orb.visible {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(
                    rt,
                    ClockElemId::Orb.idx(),
                    tr_orb,
                    (cx - r_ring, cy - r_ring, cx + r_ring, cy + r_ring),
                    s,
                    &mut slice_opt,
                );
                let cur_sec = st.wSecond as usize % 60;
                if let (Ok(br_dim), Ok(br_fg), Ok(br_acc)) = (
                    rt.CreateSolidColorBrush(&dpal.dim_dot, None),
                    rt.CreateSolidColorBrush(&dpal.muted, None),
                    rt.CreateSolidColorBrush(&dpal.accent, None),
                ) {
                    for i in 0..60 {
                        let a = (i as f32 / 60.0) * TAU - FRAC_PI_2;
                        let is_cur = cfg.dt_show_seconds && i == cur_sec;
                        let is_maj = i % 5 == 0;
                        let dr = if is_cur { 2.7 * s } else if is_maj { 1.5 * s } else { 0.95 * s };
                        let br = if is_cur {
                            &br_acc
                        } else if (cfg.dt_show_seconds && i < cur_sec) || is_maj {
                            &br_fg
                        } else {
                            &br_dim
                        };
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 {
                                    X: cx + a.cos() * r_ring,
                                    Y: cy + a.sin() * r_ring,
                                },
                                radiusX: dr,
                                radiusY: dr,
                            },
                            br,
                        );
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Date micro-header centered above
            if (cfg.dt_show_weekday || cfg.dt_show_date) && tr_day.visible {
                let rc = D2D_RECT_F {
                    left: cx - 54.0 * s,
                    top: cy - 48.0 * s,
                    right: cx + 54.0 * s,
                    bottom: cy - 30.0 * s,
                };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, ClockElemId::Day.idx(), tr_day, (rc.left, rc.top, rc.right, rc.bottom), s, &mut slice_opt);
                if let (Some(tf), Ok(br_m)) = (
                    tf_mono_c.as_ref(),
                    rt.CreateSolidColorBrush(&elem_col_opt(tr_day, dpal.muted), None),
                ) {
                    let wd = now.weekday_name.get(..3).unwrap_or("DAY").to_ascii_uppercase();
                    let hdr = match (cfg.dt_show_weekday, cfg.dt_show_date) {
                        (true, true) => format!("{} {}", wd, now.day),
                        (true, false) => wd,
                        (false, true) => format!("DAY {}", now.day),
                        (false, false) => String::new(),
                    };
                    draw_txt(rt, &hdr, tf, rc, &br_m);
                }
                end_elem_xf_slot(rt, g);
            }

            // Centered 5x7 dot-matrix HH:MM with pulsing crimson colon
            if cfg.dt_show_clock && tr_time.visible {
                let disp_h = if cfg.widgets_24h {
                    now.hour
                } else {
                    let h12 = now.hour % 12;
                    if h12 == 0 { 12 } else { h12 }
                };
                let time_s = format!("{:02}:{:02}", disp_h, now.minute);
                let step = 4.9 * s;
                let tw = measure_dot_text(&time_s, step, 1.25);
                let tx = cx - tw * 0.5 + 1.5 * s;
                let ty = cy - 16.0 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(
                    rt,
                    ClockElemId::Clock.idx(),
                    tr_time,
                    (tx - 4.0 * s, ty - 4.0 * s, tx + tw + 4.0 * s, ty + 34.0 * s),
                    s,
                    &mut slice_opt,
                );
                let colon_a = if live { 0.45 + 0.55 * (t_secs * PI).sin().abs() } else { 1.0 };
                let colon_c = D2D1_COLOR_F {
                    a: colon_a,
                    ..dpal.accent
                };
                draw_dot_text(
                    rt,
                    &time_s,
                    tx,
                    ty,
                    step,
                    1.9 * s,
                    elem_col_opt(tr_time, dpal.fg),
                    1.25,
                    Some(colon_c),
                    1.0,
                    None,
                );
                end_elem_xf_slot(rt, g);
            }

            // AM/PM or 24H + crimson indicator dot below
            let show_sub_ampm = if cfg.widgets_24h {
                cfg.dt_show_seconds
            } else {
                cfg.dt_show_ampm
            };
            if show_sub_ampm && tr_date.visible {
                let rc = D2D_RECT_F {
                    left: cx - 40.0 * s,
                    top: cy + 28.0 * s,
                    right: cx + 40.0 * s,
                    bottom: cy + 44.0 * s,
                };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, ClockElemId::Date.idx(), tr_date, (rc.left, rc.top, rc.right, rc.bottom), s, &mut slice_opt);
                if let (Some(tf), Ok(br_m)) = (
                    tf_mono_c.as_ref(),
                    rt.CreateSolidColorBrush(&elem_col_opt(tr_date, dpal.muted), None),
                ) {
                    let lbl = if cfg.widgets_24h {
                        format!("{:02}S", now.second)
                    } else if now.hour < 12 {
                        "AM".to_string()
                    } else {
                        "PM".to_string()
                    };
                    draw_txt(rt, &lbl, tf, rc, &br_m);
                }
                if let Ok(br_acc) = rt.CreateSolidColorBrush(&dpal.accent, None) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: cx, Y: cy + 52.0 * s },
                            radiusX: 2.5 * s,
                            radiusY: 2.5 * s,
                        },
                        &br_acc,
                    );
                }
                end_elem_xf_slot(rt, g);
            }
        }
    }
}

// =============================================================================
// 2. CORE MUSIC DECK — SPINNING VINYL/ART DISC + 4x16 LIVE DOT EQ + DOT TRACK
// =============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dot_matrix_music(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    finish: DotMatrixFinish,
    media: &MediaSnapshot,
    eff_bands: &[f32; 12],
    has_audio: bool,
    anim_t: f32,
    cover_bmp: Option<&ID2D1Bitmap>,
    hover: WidgetHitZone,
    fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 6];
    }
    if cfg.is_music_all_elements_off() {
        return;
    }

    let (lw, lh) = crate::widgets_phase2::music_logical_size(cfg);
    let w = lw * s;
    let h = lh * s;
    let tr_card = cfg.music_elem_transforms[5];
    let card_tuple = (x, y, x + w, y + h);
    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, 5, tr_card, card_tuple, s);
    }

    let pal_theme = resolve_palette_for(cfg, cfg.music_match_wallpaper);
    let custom_acc = if cfg.music_match_wallpaper {
        Some(crate::theme::rgb_to_u32(pal_theme.accent))
    } else if cfg.music_use_custom_color {
        Some(cfg.music_accent_rgb)
    } else {
        None
    };
    let custom_fg = if cfg.music_use_custom_color && !cfg.music_match_wallpaper {
        Some(cfg.music_text_rgb)
    } else {
        None
    };
    let custom_bg = tr_card.color_rgb.or_else(|| {
        if cfg.music_use_custom_color && !cfg.music_match_wallpaper {
            Some(cfg.music_bg_rgb)
        } else {
            None
        }
    });
    let dpal = DotPalette::resolve_with_wp(
        finish,
        cfg.music_match_wallpaper.then_some(&pal_theme),
        custom_acc,
        custom_fg,
        custom_bg,
        tr_card.border_rgb,
        Some(cfg.music_glass_alpha),
    );
    let live = cfg.widgets_live_material;
    let t_secs = if anim_t > 0.0 { anim_t } else { dot_anim_time_secs(live, fx_viz) };

    // 1. Plate
    if cfg.music_show_plate && tr_card.visible {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g = begin_elem_xf_slot(rt, 5, tr_card, card_tuple, s, &mut nb);
        draw_dot_plate_rr(
            rt,
            D2D_RECT_F {
                left: x + 1.0 * s,
                top: y + 1.0 * s,
                right: x + w - 1.0 * s,
                bottom: y + h - 1.0 * s,
            },
            28.0 * s,
            s,
            &dpal,
            true,
        );
        end_elem_xf_slot(rt, g);
    }

    // 2. Spinning Circular Vinyl / Album Art Disc (Slot 0)
    let ax = x + 48.0 * s;
    let ay = y + 48.0 * s;
    let ar = 25.0 * s;
    let tr_art = cfg.music_elem_transforms[0];
    if cfg.music_show_cover && tr_art.visible {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g = begin_elem_xf_slot(
            rt,
            0,
            tr_art,
            (ax - ar, ay - ar, ax + ar, ay + ar),
            s,
            &mut slice_opt,
        );
        let spin_deg = if live && media.is_playing {
            (t_secs * 48.0) % 360.0
        } else {
            0.0
        };
        let mut prev_xf = Matrix3x2::identity();
        rt.GetTransform(&mut prev_xf);
        let rot_rad = spin_deg.to_radians();
        let (sin_a, cos_a) = rot_rad.sin_cos();
        let rot = Matrix3x2 {
            M11: cos_a,
            M12: sin_a,
            M21: -sin_a,
            M22: cos_a,
            M31: ax - ax * cos_a + ay * sin_a,
            M32: ay - ax * sin_a - ay * cos_a,
        };
        rt.SetTransform(&(rot * prev_xf));

        if let (Some(bmp), Some(f)) = (cover_bmp, d2d) {
            // Circular clipped spinning cover art with crimson spindle center
            if let Ok(clip_geo) = f.CreateEllipseGeometry(&D2D1_ELLIPSE {
                point: Vector2 { X: ax, Y: ay },
                radiusX: ar,
                radiusY: ar,
            }) {
                let lp = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: D2D_RECT_F {
                        left: ax - ar,
                        top: ay - ar,
                        right: ax + ar,
                        bottom: ay + ar,
                    },
                    geometricMask: std::mem::ManuallyDrop::new(Some(clip_geo.into())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: Default::default(),
                };
                if let Ok(layer) = rt.CreateLayer(None) {
                    rt.PushLayer(
                        &windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS {
                            contentBounds: lp.contentBounds,
                            geometricMask: lp.geometricMask.clone(),
                            maskAntialiasMode: lp.maskAntialiasMode,
                            maskTransform: lp.maskTransform,
                            opacity: 1.0,
                            opacityBrush: std::mem::ManuallyDrop::new(None),
                            layerOptions: Default::default(),
                        },
                        &layer,
                    );
                    let dst = D2D_RECT_F {
                        left: ax - ar,
                        top: ay - ar,
                        right: ax + ar,
                        bottom: ay + ar,
                    };
                    rt.DrawBitmap(bmp, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                    rt.PopLayer();
                }
                let _ = std::mem::ManuallyDrop::into_inner(lp.geometricMask);
                let _ = std::mem::ManuallyDrop::into_inner(lp.opacityBrush);
            }
            if let Ok(rim) = rt.CreateSolidColorBrush(&dpal.border, None) {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ax, Y: ay }, radiusX: ar, radiusY: ar }, &rim, 1.0 * s, None);
            }
        } else {
            // Architectural matte vinyl disc
            let disc_c = if finish.is_light() { rgb_u32(0x1C1D20, 1.0) } else { rgb_u32(0x2A2C31, 1.0) };
            if let Ok(br_d) = rt.CreateSolidColorBrush(&disc_c, None) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ax, Y: ay }, radiusX: ar, radiusY: ar }, &br_d);
            }
            if let Ok(br_g) = rt.CreateSolidColorBrush(&rgb_u32(0xFFFFFF, 0.16), None) {
                for &gr in &[19.0, 14.0, 9.0] {
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: ax, Y: ay }, radiusX: gr * s, radiusY: gr * s },
                        &br_g,
                        0.9 * s,
                        None,
                    );
                }
            }
            if let Ok(br_n) = rt.CreateSolidColorBrush(&rgb_u32(0xFFFFFF, 0.44), None) {
                draw_vec_arc(rt, d2d, ax, ay, 17.0 * s, -0.4, 0.95, 1.8 * s, &br_n, None);
            }
        }
        // Crimson center spindle
        if let Ok(br_r) = rt.CreateSolidColorBrush(&dpal.accent, None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ax, Y: ay }, radiusX: 5.2 * s, radiusY: 5.2 * s }, &br_r);
        }
        if let Ok(br_h) = rt.CreateSolidColorBrush(&rgb_u32(DOT_OBSIDIAN_BG_RGB, 1.0), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ax, Y: ay }, radiusX: 1.8 * s, radiusY: 1.8 * s }, &br_h);
        }
        rt.SetTransform(&prev_xf);
        end_elem_xf_slot(rt, g);
    }

    // 3. Track Title & Artist (Slots 1 & 2)
    let tr_title = cfg.music_elem_transforms[1];
    if cfg.music_show_title && tr_title.visible {
        let rc = D2D_RECT_F {
            left: x + 84.0 * s,
            top: y + 26.0 * s,
            right: x + w - 18.0 * s,
            bottom: y + 48.0 * s,
        };
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g = begin_elem_xf_slot(rt, 1, tr_title, (rc.left, rc.top, rc.right, rc.bottom), s, &mut slice_opt);
        let m_fs = (cfg.music_font_scale_pct as f32 / 100.0).clamp(0.70, 1.50)
            * (tr_title.font_scale_pct as f32 / 100.0).clamp(0.60, 1.80);
        let t_font = if !cfg.music_elem_fonts[1].trim().is_empty() {
            cfg.music_elem_fonts[1].as_str()
        } else {
            cfg.music_font_title.as_str()
        };
        if let (Some(tf), Ok(br)) = (
            make_resolved_tf_single_line(
                dw,
                custom_fonts,
                t_font,
                DOT_SANS_FAMS,
                11.0 * PT_TO_PX * s * m_fs,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ),
            rt.CreateSolidColorBrush(&tr_title.color_rgb.map(|c| rgb_u32(c, 0.98)).unwrap_or(dpal.fg), None),
        ) {
            let t_str = if media.title.is_empty() { "No Track Playing" } else { media.title.as_str() };
            draw_txt(rt, t_str, &tf, rc, &br);
        }
        end_elem_xf_slot(rt, g);
    }

    let tr_artist = cfg.music_elem_transforms[2];
    if cfg.music_show_artist && tr_artist.visible {
        let rc = D2D_RECT_F {
            left: x + 84.0 * s,
            top: y + 47.0 * s,
            right: x + w - 18.0 * s,
            bottom: y + 66.0 * s,
        };
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g = begin_elem_xf_slot(rt, 2, tr_artist, (rc.left, rc.top, rc.right, rc.bottom), s, &mut slice_opt);
        let m_fs = (cfg.music_font_scale_pct as f32 / 100.0).clamp(0.70, 1.50)
            * (tr_artist.font_scale_pct as f32 / 100.0).clamp(0.60, 1.80);
        let a_font = if !cfg.music_elem_fonts[2].trim().is_empty() {
            cfg.music_elem_fonts[2].as_str()
        } else {
            cfg.music_font_artist.as_str()
        };
        if let (Some(tf), Ok(br)) = (
            make_resolved_tf_single_line(
                dw,
                custom_fonts,
                a_font,
                DOT_SANS_FAMS,
                8.8 * PT_TO_PX * s * m_fs,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ),
            rt.CreateSolidColorBrush(&tr_artist.color_rgb.map(|c| rgb_u32(c, 0.72)).unwrap_or(dpal.muted), None),
        ) {
            let a_str = if media.artist.is_empty() { "Ready" } else { media.artist.as_str() };
            draw_txt(rt, a_str, &tf, rc, &br);
        }
        end_elem_xf_slot(rt, g);
    }

    // 4. Live 4x16 Dot-Matrix Equalizer + 28-Dot Progress Track (Slot 4)
    let tr_eq = cfg.music_elem_transforms[4];
    if cfg.music_show_viz && tr_eq.visible {
        let eq_x = x + 24.0 * s;
        let eq_y = y + 104.0 * s;
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g = begin_elem_xf_slot(
            rt,
            4,
            tr_eq,
            (eq_x - 4.0 * s, eq_y - 26.0 * s, x + w - 20.0 * s, y + 126.0 * s),
            s,
            &mut slice_opt,
        );
        let eq_fg = tr_eq.color_rgb.map(|c| rgb_u32(c, 0.98)).unwrap_or(dpal.fg);
        if let (Ok(br_fg), Ok(br_dim), Ok(br_red)) = (
            rt.CreateSolidColorBrush(&eq_fg, None),
            rt.CreateSolidColorBrush(&dpal.dim_dot, None),
            rt.CreateSolidColorBrush(&dpal.accent, None),
        ) {
            let cols = 16usize;
            let rows = 4usize;
            for c in 0..cols {
                let band_idx = (c * 12 / cols).min(11);
                let lv = if has_audio {
                    eff_bands[band_idx].clamp(0.0, 1.0)
                } else if live && media.is_playing {
                    (0.22 + 0.72 * ((t_secs * 5.2 + c as f32 * 0.62).sin() * (t_secs * 2.7 + c as f32 * 1.1).cos()).abs()).clamp(0.15, 0.96)
                } else if media.is_playing {
                    // Crisp photogenic resting equalizer curve when live motion disabled
                    [0.35, 0.65, 0.85, 0.55, 0.92, 0.72, 0.48, 0.78, 0.95, 0.62, 0.42, 0.80, 0.68, 0.52, 0.38, 0.28][c]
                } else {
                    0.18
                };
                let lit_rows = ((lv * rows as f32).round() as usize).min(rows);
                let peak_row = lit_rows.saturating_sub(1);
                for r in 0..rows {
                    let is_lit = r < lit_rows;
                    let is_peak = is_lit && r == peak_row && media.is_playing && lv > 0.52;
                    let br = if is_peak { &br_red } else if is_lit { &br_fg } else { &br_dim };
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 {
                                X: eq_x + c as f32 * 15.8 * s,
                                Y: eq_y - r as f32 * 6.5 * s,
                            },
                            radiusX: 2.0 * s,
                            radiusY: 2.0 * s,
                        },
                        br,
                    );
                }
            }

            // 28-Dot Progress Track
            let dots = 28usize;
            let prog = if live && media.is_playing {
                (0.28 + t_secs * 0.012) % 1.0
            } else {
                0.38
            };
            let active_idx = ((prog * dots as f32) as usize).min(dots - 1);
            for i in 0..dots {
                let dr = if i == active_idx { 2.6 * s } else { 1.65 * s };
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 {
                            X: x + (24.0 + i as f32 * 8.8) * s,
                            Y: y + 120.0 * s,
                        },
                        radiusX: dr,
                        radiusY: dr,
                    },
                    if i <= active_idx { &br_red } else { &br_dim },
                );
            }
        }
        end_elem_xf_slot(rt, g);
    }

    // 5. Tactile Circular Transport Controls (Slot 3 — synced 1:1 with music_button_layout!)
    let tr_ctrl = cfg.music_elem_transforms[3];
    if cfg.music_show_controls && tr_ctrl.visible {
        let by = y + 148.0 * s;
        let prev_x = x + 96.0 * s;
        let play_x = x + 144.0 * s;
        let next_x = x + 192.0 * s;
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g = begin_elem_xf_slot(
            rt,
            3,
            tr_ctrl,
            (prev_x - 16.0 * s, by - 20.0 * s, next_x + 16.0 * s, by + 20.0 * s),
            s,
            &mut slice_opt,
        );

        let hov_prev = hover == WidgetHitZone::MusicPrev;
        let hov_play = hover == WidgetHitZone::MusicPlayPause;
        let hov_next = hover == WidgetHitZone::MusicNext;

        if let (Ok(br_pill), Ok(br_fg), Ok(br_inv_bg), Ok(br_inv_fg), Ok(br_red)) = (
            rt.CreateSolidColorBrush(&dpal.pill_bg, None),
            rt.CreateSolidColorBrush(&dpal.fg, None),
            rt.CreateSolidColorBrush(&dpal.inv_bg, None),
            rt.CreateSolidColorBrush(&dpal.inv_fg, None),
            rt.CreateSolidColorBrush(&dpal.accent, None),
        ) {
            // Prev circle
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: prev_x, Y: by }, radiusX: 15.0 * s, radiusY: 15.0 * s },
                if hov_prev { &br_red } else { &br_pill },
            );
            let prev_ic = if hov_prev {
                rt.CreateSolidColorBrush(&rgb_u32(0xFFFFFF, 1.0), None).ok()
            } else {
                None
            };
            let br_p = prev_ic.as_ref().unwrap_or(&br_fg);
            rt.FillRectangle(
                &D2D_RECT_F { left: prev_x - 6.0 * s, top: by - 4.5 * s, right: prev_x - 4.0 * s, bottom: by + 4.5 * s },
                br_p,
            );
            fill_triangle(
                rt,
                d2d,
                Vector2 { X: prev_x + 4.5 * s, Y: by - 5.0 * s },
                Vector2 { X: prev_x - 2.5 * s, Y: by },
                Vector2 { X: prev_x + 4.5 * s, Y: by + 5.0 * s },
                br_p,
            );

            // Play / Pause inverted hardware medallion
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: play_x, Y: by }, radiusX: 19.0 * s, radiusY: 19.0 * s },
                if hov_play { &br_red } else { &br_inv_bg },
            );
            let play_ic = if hov_play {
                rt.CreateSolidColorBrush(&rgb_u32(0xFFFFFF, 1.0), None).ok()
            } else {
                None
            };
            let br_m = play_ic.as_ref().unwrap_or(&br_inv_fg);
            if media.is_playing {
                rt.FillRectangle(
                    &D2D_RECT_F { left: play_x - 5.0 * s, top: by - 6.0 * s, right: play_x - 1.8 * s, bottom: by + 6.0 * s },
                    br_m,
                );
                rt.FillRectangle(
                    &D2D_RECT_F { left: play_x + 1.8 * s, top: by - 6.0 * s, right: play_x + 5.0 * s, bottom: by + 6.0 * s },
                    br_m,
                );
            } else {
                fill_triangle(
                    rt,
                    d2d,
                    Vector2 { X: play_x - 4.0 * s, Y: by - 6.5 * s },
                    Vector2 { X: play_x + 7.0 * s, Y: by },
                    Vector2 { X: play_x - 4.0 * s, Y: by + 6.5 * s },
                    br_m,
                );
            }

            // Next circle
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: next_x, Y: by }, radiusX: 15.0 * s, radiusY: 15.0 * s },
                if hov_next { &br_red } else { &br_pill },
            );
            let next_ic = if hov_next {
                rt.CreateSolidColorBrush(&rgb_u32(0xFFFFFF, 1.0), None).ok()
            } else {
                None
            };
            let br_n = next_ic.as_ref().unwrap_or(&br_fg);
            rt.FillRectangle(
                &D2D_RECT_F { left: next_x + 4.0 * s, top: by - 4.5 * s, right: next_x + 6.0 * s, bottom: by + 4.5 * s },
                br_n,
            );
            fill_triangle(
                rt,
                d2d,
                Vector2 { X: next_x - 4.5 * s, Y: by - 5.0 * s },
                Vector2 { X: next_x + 2.5 * s, Y: by },
                Vector2 { X: next_x - 4.5 * s, Y: by + 5.0 * s },
                br_n,
            );
        }
        end_elem_xf_slot(rt, g);
    }
}

// =============================================================================
// 3. CORE SYSTEM VITALS — STADIUM CAPSULE WITH 28-DOT CIRCULAR RINGS
// =============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dot_matrix_vitals(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    finish: DotMatrixFinish,
    cpu_pct: f32,
    ram_pct: f32,
    hover: WidgetHitZone,
    _fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 6];
    }
    if cfg.is_vitals_all_elements_off() {
        return;
    }

    let (lw, lh) = crate::desktop_widgets::vitals_logical_size(cfg);
    let w = lw * s;
    let h = lh * s;
    let tr_card = cfg.vitals_elem_transforms[5];
    let card_tuple = (x, y, x + w, y + h);
    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, 5, tr_card, card_tuple, s);
    }

    let pal_theme = resolve_palette_for(cfg, cfg.vitals_match_wallpaper);
    let custom_acc = if cfg.vitals_match_wallpaper {
        Some(crate::theme::rgb_to_u32(pal_theme.accent))
    } else if cfg.vitals_use_custom_color {
        Some(cfg.vitals_accent_rgb)
    } else {
        None
    };
    let custom_fg = if cfg.vitals_use_custom_color && !cfg.vitals_match_wallpaper {
        Some(cfg.vitals_text_rgb)
    } else {
        None
    };
    let custom_bg = tr_card.color_rgb.or_else(|| {
        if cfg.vitals_use_custom_color && !cfg.vitals_match_wallpaper {
            Some(cfg.vitals_bg_rgb)
        } else {
            None
        }
    });
    let dpal = DotPalette::resolve_with_wp(
        finish,
        cfg.vitals_match_wallpaper.then_some(&pal_theme),
        custom_acc,
        custom_fg,
        custom_bg,
        tr_card.border_rgb,
        Some(cfg.vitals_glass_alpha),
    );

    // 1. Stadium Capsule Plate (radius = h/2)
    if cfg.vitals_show_plate && tr_card.visible {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g = begin_elem_xf_slot(rt, 5, tr_card, card_tuple, s, &mut nb);
        draw_dot_plate_rr(
            rt,
            D2D_RECT_F {
                left: x + 1.0 * s,
                top: y + 1.0 * s,
                right: x + w - 1.0 * s,
                bottom: y + h - 1.0 * s,
            },
            h * 0.5,
            s,
            &dpal,
            true,
        );
        end_elem_xf_slot(rt, g);
    }

    let v_fs = (cfg.vitals_font_scale_pct as f32 / 100.0).clamp(0.70, 1.50);
    let br_mut = rt.CreateSolidColorBrush(&dpal.muted, None).ok();

    let cy = y + h * 0.5;
    let ring_r = 46.0 * s;
    let cpu_cx = x + 84.0 * s;
    let ram_cx = x + 202.0 * s;

    // 2. CPU 28-Dot Ring (Slot 0 — Signature Crimson)
    let tr_cpu = cfg.vitals_elem_transforms[0];
    if cfg.vitals_show_cpu && tr_cpu.visible {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g = begin_elem_xf_slot(
            rt,
            0,
            tr_cpu,
            (cpu_cx - ring_r - 4.0 * s, cy - ring_r - 4.0 * s, cpu_cx + ring_r + 4.0 * s, cy + ring_r + 4.0 * s),
            s,
            &mut slice_opt,
        );
        let c_act = tr_cpu.color_rgb.map(|c| rgb_u32(c, 1.0)).unwrap_or(dpal.accent);
        draw_dot_ring_gauge(rt, cpu_cx, cy, ring_r, 28, cpu_pct / 100.0, 3.1 * s, 2.5 * s, c_act, dpal.dim_dot);
        let txt = format!("{:.0}%", cpu_pct.clamp(0.0, 100.0));
        let (st_c, dr_c, gap_c) = if txt.len() >= 4 { (2.7 * s, 1.05 * s, 1.05) } else { (3.6 * s, 1.35 * s, 1.3) };
        let tw = measure_dot_text(&txt, st_c, gap_c);
        draw_dot_text(rt, &txt, cpu_cx - tw * 0.5 + 1.0 * s, cy - 14.0 * s, st_c, dr_c, dpal.fg, gap_c, None, 1.0, None);
        let c_fs = v_fs * (tr_cpu.font_scale_pct as f32 / 100.0).clamp(0.60, 1.80);
        let c_font = if !cfg.vitals_elem_fonts[0].trim().is_empty() { cfg.vitals_elem_fonts[0].as_str() } else { cfg.vitals_font_lbl.as_str() };
        let tf_cpu = make_resolved_tf_single_line(dw, custom_fonts, c_font, DOT_MONO_FAMS, 8.2 * PT_TO_PX * s * c_fs, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        if let (Some(tf), Some(br)) = (tf_cpu.as_ref(), br_mut.as_ref()) {
            draw_txt(
                rt,
                "CPU",
                tf,
                D2D_RECT_F { left: cpu_cx - 34.0 * s, top: cy + 14.0 * s, right: cpu_cx + 34.0 * s, bottom: cy + 32.0 * s },
                br,
            );
        }
        end_elem_xf_slot(rt, g);
    }

    // 3. RAM 28-Dot Ring (Slot 1 — Pure Foreground)
    let tr_ram = cfg.vitals_elem_transforms[1];
    if cfg.vitals_show_ram && tr_ram.visible {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g = begin_elem_xf_slot(
            rt,
            1,
            tr_ram,
            (ram_cx - ring_r - 4.0 * s, cy - ring_r - 4.0 * s, ram_cx + ring_r + 4.0 * s, cy + ring_r + 4.0 * s),
            s,
            &mut slice_opt,
        );
        let r_act = tr_ram.color_rgb.map(|c| rgb_u32(c, 0.98)).unwrap_or(dpal.fg);
        draw_dot_ring_gauge(rt, ram_cx, cy, ring_r, 28, ram_pct / 100.0, 3.1 * s, 2.5 * s, r_act, dpal.dim_dot);
        let txt = format!("{:.0}%", ram_pct.clamp(0.0, 100.0));
        let (st_r, dr_r, gap_r) = if txt.len() >= 4 { (2.7 * s, 1.05 * s, 1.05) } else { (3.6 * s, 1.35 * s, 1.3) };
        let tw = measure_dot_text(&txt, st_r, gap_r);
        draw_dot_text(rt, &txt, ram_cx - tw * 0.5 + 1.0 * s, cy - 14.0 * s, st_r, dr_r, dpal.fg, gap_r, None, 1.0, None);
        let r_fs = v_fs * (tr_ram.font_scale_pct as f32 / 100.0).clamp(0.60, 1.80);
        let r_font = if !cfg.vitals_elem_fonts[1].trim().is_empty() { cfg.vitals_elem_fonts[1].as_str() } else { cfg.vitals_font_lbl.as_str() };
        let tf_ram = make_resolved_tf_single_line(dw, custom_fonts, r_font, DOT_MONO_FAMS, 8.2 * PT_TO_PX * s * r_fs, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        if let (Some(tf), Some(br)) = (tf_ram.as_ref(), br_mut.as_ref()) {
            draw_txt(
                rt,
                "RAM",
                tf,
                D2D_RECT_F { left: ram_cx - 34.0 * s, top: cy + 14.0 * s, right: ram_cx + 34.0 * s, bottom: cy + 32.0 * s },
                br,
            );
        }
        end_elem_xf_slot(rt, g);
    }

    // 4. Optional Tactile Hardware Sleep / Power Buttons on Right (Slots 3 & 4)
    if cfg.vitals_show_buttons {
        let bx = x + (lw - 38.0) * s;
        let slp_y = cy - 22.0 * s;
        let sht_y = cy + 22.0 * s;
        let cap = make_round_stroke(d2d);
        if let (Ok(br_pill), Ok(br_fg), Ok(br_red), Ok(br_wht)) = (
            rt.CreateSolidColorBrush(&dpal.pill_bg, None),
            rt.CreateSolidColorBrush(&dpal.fg, None),
            rt.CreateSolidColorBrush(&dpal.accent, None),
            rt.CreateSolidColorBrush(&rgb_u32(0xFFFFFF, 1.0), None),
        ) {
            let tr_slp = cfg.vitals_elem_transforms[3];
            {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 3, tr_slp, (bx - 16.0 * s, slp_y - 16.0 * s, bx + 16.0 * s, slp_y + 16.0 * s), s, &mut slice_opt);
                if tr_slp.visible {
                    let hov_s = hover == WidgetHitZone::VitalsSleep;
                    let custom_br = tr_slp.color_rgb.and_then(|c| rt.CreateSolidColorBrush(&rgb_u32(c, 0.98), None).ok());
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: slp_y }, radiusX: 15.0 * s, radiusY: 15.0 * s }, if hov_s { &br_red } else { &br_pill });
                    draw_vec_arc(rt, d2d, bx, slp_y, 5.5 * s, -PI * 0.3, PI * 1.35, 1.6 * s, if hov_s { &br_wht } else if let Some(ref cb) = custom_br { cb } else { &br_fg }, cap.as_ref());
                }
                end_elem_xf_slot(rt, g);
            }
            let tr_sht = cfg.vitals_elem_transforms[4];
            {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 4, tr_sht, (bx - 16.0 * s, sht_y - 16.0 * s, bx + 16.0 * s, sht_y + 16.0 * s), s, &mut slice_opt);
                if tr_sht.visible {
                    let hov_p = hover == WidgetHitZone::VitalsShutdown;
                    let custom_br = tr_sht.color_rgb.and_then(|c| rt.CreateSolidColorBrush(&rgb_u32(c, 0.98), None).ok());
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: sht_y }, radiusX: 15.0 * s, radiusY: 15.0 * s }, if hov_p { &br_red } else { &br_pill });
                    let br_pw = if hov_p { &br_wht } else if let Some(ref cb) = custom_br { cb } else { &br_fg };
                    draw_vec_arc(rt, d2d, bx, sht_y, 5.8 * s, -PI * 0.22, PI * 1.44, 1.6 * s, br_pw, cap.as_ref());
                    rt.DrawLine(Vector2 { X: bx, Y: sht_y - 6.8 * s }, Vector2 { X: bx, Y: sht_y - 1.5 * s }, br_pw, 1.6 * s, cap.as_ref());
                }
                end_elem_xf_slot(rt, g);
            }
        }
    }
}

// =============================================================================
// 4. CORE CONTROL CENTER — BORDERLESS FLOATING TACTILE CIRCLES + DOT SLIDERS
// =============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dot_matrix_cc(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    finish: DotMatrixFinish,
    cc: &CcSnapshot,
    scroll_y: f32,
    hover: WidgetHitZone,
    bright_t_override: Option<f32>,
    vol_t_override: Option<(f32, bool)>,
    fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 6];
    }
    if cfg.is_cc_all_elements_off() {
        return;
    }

    let w = 388.0 * s;
    let h = 298.0 * s;
    let tr_card = cfg.cc_elem_transforms[5];
    let card_tuple = (x, y, x + w, y + h);
    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, 5, tr_card, card_tuple, s);
    }

    let pal_theme = resolve_palette_for(cfg, cfg.cc_match_wallpaper);
    let custom_acc = if cfg.cc_match_wallpaper {
        Some(crate::theme::rgb_to_u32(pal_theme.accent))
    } else if cfg.cc_use_custom_color {
        Some(cfg.cc_accent_rgb)
    } else {
        None
    };
    let custom_fg = if cfg.cc_use_custom_color && !cfg.cc_match_wallpaper {
        Some(cfg.cc_text_rgb)
    } else {
        None
    };
    let custom_bg = tr_card.color_rgb.or_else(|| {
        if cfg.cc_use_custom_color && !cfg.cc_match_wallpaper {
            Some(cfg.cc_bg_rgb)
        } else {
            None
        }
    });
    let dpal = DotPalette::resolve_with_wp(
        finish,
        cfg.cc_match_wallpaper.then_some(&pal_theme),
        custom_acc,
        custom_fg,
        custom_bg,
        tr_card.border_rgb,
        Some(cfg.cc_glass_alpha),
    );
    let cap = make_round_stroke(d2d);

    // Optional outer plate (only drawn if user explicitly enables Show Card Plate AND glass_alpha > 15;
    // when off, circular toggles float completely borderless directly over the desktop wallpaper!)
    if cfg.cc_show_plate && tr_card.visible && cfg.cc_glass_alpha > 16 {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g = begin_elem_xf_slot(rt, 5, tr_card, card_tuple, s, &mut nb);
        draw_dot_plate_rr(
            rt,
            D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
            28.0 * s,
            s,
            &dpal,
            true,
        );
        end_elem_xf_slot(rt, g);
    }

    let cc_fs = (cfg.cc_font_scale_pct as f32 / 100.0).clamp(0.70, 1.50);
    let tr_tiles = cfg.cc_elem_transforms[0];
    let tr_bright = cfg.cc_elem_transforms[1];
    let tr_vol = cfg.cc_elem_transforms[2];
    let cc_t_font = if !cfg.cc_elem_fonts[0].trim().is_empty() { cfg.cc_elem_fonts[0].as_str() } else { cfg.cc_font_label.as_str() };
    let cc_t_fs = cc_fs * (tr_tiles.font_scale_pct as f32 / 100.0).clamp(0.60, 1.80);
    let tf_lbl = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        cc_t_font,
        DOT_MONO_FAMS,
        7.4 * PT_TO_PX * s * cc_t_fs,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    );
    let cc_v_font = if !cfg.cc_elem_fonts[1].trim().is_empty() {
        cfg.cc_elem_fonts[1].as_str()
    } else if !cfg.cc_elem_fonts[2].trim().is_empty() {
        cfg.cc_elem_fonts[2].as_str()
    } else {
        cfg.cc_font_val.as_str()
    };
    let cc_v_fs = cc_fs * (tr_bright.font_scale_pct.max(tr_vol.font_scale_pct) as f32 / 100.0).clamp(0.60, 1.80);
    let tf_val = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        cc_v_font,
        DOT_MONO_FAMS,
        8.0 * PT_TO_PX * s * cc_v_fs,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_TRAILING,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    );

    // 1. Floating Tactile Circular Quick Toggles (Slot 0 — synced 1:1 with cc_tile_pos!)
    if cfg.cc_show_tiles && tr_tiles.visible {
        let vp_rc = D2D_RECT_F {
            left: x + 16.0 * s,
            top: y + 18.0 * s,
            right: x + 358.0 * s,
            bottom: y + 204.0 * s,
        };
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        let g = begin_elem_xf_slot(rt, 0, tr_tiles, (vp_rc.left, vp_rc.top, vp_rc.right, vp_rc.bottom), s, &mut slice_opt);
        rt.PushAxisAlignedClip(&vp_rc, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

        let tile_states: [(bool, &str); 11] = [
            (cc.wifi_on, "WI-FI"),
            (cc.bt_on, "BT"),
            (cc.air_on, "AIRPLANE"),
            (cc.acc_on, "ACCESS"),
            (cc.saver_on, "SAVER"),
            (cc.cap_on, "CAPTIONS"),
            (cc.night_on, "NIGHT"),
            (cc.hot_on, "HOTSPOT"),
            (cc.near_on, "NEARBY"),
            (cc.disp_on, "DISPLAY"),
            (cc.disp_on, "PROJECT"),
        ];

        for (idx, (is_on, lbl)) in tile_states.iter().enumerate() {
            let (rx, ry_raw) = cc_tile_pos(idx);
            let ry = ry_raw - scroll_y;
            if ry + 80.0 < 0.0 || ry > 190.0 {
                continue;
            }
            let cx = vp_rc.left + (rx + 51.0) * s;
            let cy = vp_rc.top + (ry + 27.0) * s;
            let hov = matches!(hover, WidgetHitZone::CcTile(t, _) if t == idx);
            let r_btn = if hov { 27.0 * s } else { 25.5 * s };

            // Floating circular disc: Wi-Fi ON = Signature Crimson, other ON = inverted Chalk/Obsidian, OFF = finish plate
            if *is_on && idx == 0 {
                if let Ok(br_r) = rt.CreateSolidColorBrush(&dpal.accent, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_btn, radiusY: r_btn }, &br_r);
                }
                if let Ok(br_b) = rt.CreateSolidColorBrush(&rgb_u32(0xFFFFFF, 0.22), None) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_btn, radiusY: r_btn }, &br_b, 1.0 * s, None);
                }
                draw_vec_cc_icon(rt, d2d, idx, cx, cy, s, rgb_u32(0xFFFFFF, 1.0), cap.as_ref());
            } else if *is_on {
                if let Ok(br_inv) = rt.CreateSolidColorBrush(&dpal.inv_bg, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_btn, radiusY: r_btn }, &br_inv);
                }
                draw_vec_cc_icon(rt, d2d, idx, cx, cy, s, dpal.inv_fg, cap.as_ref());
            } else {
                draw_dot_plate_circle(rt, cx, cy, r_btn, s, &dpal, !cfg.cc_show_plate || cfg.cc_glass_alpha <= 16);
                draw_vec_cc_icon(rt, d2d, idx, cx, cy, s, dpal.fg, cap.as_ref());
            }

            // Dotted hover ring
            if hov {
                if let Ok(br_hr) = rt.CreateSolidColorBrush(&dpal.accent, None) {
                    for k in 0..18 {
                        let a = (k as f32 / 18.0) * TAU;
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 {
                                    X: cx + a.cos() * (r_btn + 3.8 * s),
                                    Y: cy + a.sin() * (r_btn + 3.8 * s),
                                },
                                radiusX: 1.0 * s,
                                radiusY: 1.0 * s,
                            },
                            &br_hr,
                        );
                    }
                }
            }

            if cfg.cc_show_labels {
                if let (Some(tf), Ok(br_l)) = (tf_lbl.as_ref(), rt.CreateSolidColorBrush(&dpal.muted, None)) {
                    draw_txt(
                        rt,
                        lbl,
                        tf,
                        D2D_RECT_F { left: cx - 44.0 * s, top: cy + 29.0 * s, right: cx + 44.0 * s, bottom: cy + 44.0 * s },
                        &br_l,
                    );
                }
            }
        }
        rt.PopAxisAlignedClip();
        end_elem_xf_slot(rt, g);
    }

    // 2. Industrial Dot-Matrix LED Sliders (Brightness Slot 1 + Volume Slot 2 — synced with hitboxes!)
    let draw_dot_slider_row = |rt_s: &ID2D1RenderTarget,
                               row_y: f32,
                               frac: f32,
                               is_hov: bool,
                               is_vol: bool,
                               muted: bool| {
        let track_x0 = x + 56.0 * s;
        let track_w = 266.0 * s;
        let n_dots = 24usize;
        let lit = ((frac.clamp(0.0, 1.0) * n_dots as f32).round() as usize).min(n_dots);
        let active_c = if is_vol && muted {
            dpal.muted
        } else if is_vol {
            dpal.fg
        } else {
            dpal.accent
        };
        if let (Ok(br_a), Ok(br_d), Ok(br_f), Ok(br_p)) = (
            rt_s.CreateSolidColorBrush(&active_c, None),
            rt_s.CreateSolidColorBrush(&dpal.dim_dot, None),
            rt_s.CreateSolidColorBrush(&dpal.fg, None),
            rt_s.CreateSolidColorBrush(&dpal.pill_bg, None),
        ) {
            // Left circular icon button (Sun for Brightness, Speaker/Mute for Volume)
            let ic_cx = x + 34.0 * s;
            rt_s.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: ic_cx, Y: row_y }, radiusX: 13.0 * s, radiusY: 13.0 * s },
                if is_vol && muted { &br_a } else { &br_p },
            );
            if is_vol {
                // Speaker cone + wave
                rt_s.FillRectangle(&D2D_RECT_F { left: ic_cx - 5.0 * s, top: row_y - 2.5 * s, right: ic_cx - 2.0 * s, bottom: row_y + 2.5 * s }, &br_f);
                fill_triangle(rt_s, d2d, Vector2 { X: ic_cx - 2.0 * s, Y: row_y - 2.5 * s }, Vector2 { X: ic_cx + 2.5 * s, Y: row_y - 5.5 * s }, Vector2 { X: ic_cx + 2.5 * s, Y: row_y + 5.5 * s }, &br_f);
                if muted {
                    if let Ok(br_r) = rt_s.CreateSolidColorBrush(&dpal.accent, None) {
                        rt_s.DrawLine(Vector2 { X: ic_cx - 6.0 * s, Y: row_y - 6.0 * s }, Vector2 { X: ic_cx + 6.0 * s, Y: row_y + 6.0 * s }, &br_r, 1.8 * s, cap.as_ref());
                    }
                } else {
                    draw_vec_arc(rt_s, d2d, ic_cx + 2.0 * s, row_y, 4.5 * s, -0.7, 1.4, 1.4 * s, &br_f, cap.as_ref());
                }
            } else {
                // Dotted sun glyph
                rt_s.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ic_cx, Y: row_y }, radiusX: 3.0 * s, radiusY: 3.0 * s }, &br_f);
                for k in 0..8 {
                    let a = (k as f32 / 8.0) * TAU;
                    rt_s.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ic_cx + a.cos() * 6.5 * s, Y: row_y + a.sin() * 6.5 * s }, radiusX: 1.0 * s, radiusY: 1.0 * s }, &br_f);
                }
            }

            // 24-dot LED track
            for i in 0..n_dots {
                let px = track_x0 + (i as f32 / (n_dots - 1) as f32) * track_w;
                let is_lit = i < lit;
                let is_head = is_lit && i + 1 == lit;
                let dr = if is_head && is_hov { 3.6 * s } else if is_head { 3.0 * s } else if is_lit { 2.3 * s } else { 1.7 * s };
                rt_s.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: px, Y: row_y }, radiusX: dr, radiusY: dr },
                    if is_lit { &br_a } else { &br_d },
                );
            }

            // Value readout on right
            if let (Some(tf), Ok(br_v)) = (tf_val.as_ref(), rt_s.CreateSolidColorBrush(&dpal.muted, None)) {
                let pct = (frac.clamp(0.0, 1.0) * 100.0).round() as u32;
                draw_txt(
                    rt_s,
                    &format!("{}%", pct),
                    tf,
                    D2D_RECT_F { left: x + 332.0 * s, top: row_y - 10.0 * s, right: x + 374.0 * s, bottom: row_y + 10.0 * s },
                    &br_v,
                );
            }
        }
    };

    if cfg.cc_show_bright || cfg.cc_show_vol {
        let bpct = bright_t_override.unwrap_or(cc.bright_pct as f32 / 100.0);
        let (vpct, vmut) = vol_t_override.unwrap_or((cc.vol_pct as f32 / 100.0, cc.vol_muted));
        // Compact frosted/matte capsule behind sliders if outer plate is hidden so sliders stay crisp on bright wallpapers
        if !cfg.cc_show_plate || cfg.cc_glass_alpha <= 16 {
            draw_dot_plate_rr(
                rt,
                D2D_RECT_F { left: x + 12.0 * s, top: y + 210.0 * s, right: x + w - 10.0 * s, bottom: y + h - 8.0 * s },
                24.0 * s,
                s,
                &dpal,
                true,
            );
        }
        if cfg.cc_show_bright {
            let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
            let g = begin_elem_xf_slot(rt, 1, tr_bright, (x + 16.0 * s, y + 216.0 * s, x + w - 14.0 * s, y + 244.0 * s), s, &mut slice_opt);
            if tr_bright.visible {
                draw_dot_slider_row(rt, y + 230.0 * s, bpct, hover == WidgetHitZone::CcBrightSlider, false, false);
            }
            end_elem_xf_slot(rt, g);
        }
        if cfg.cc_show_vol {
            let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
            let g = begin_elem_xf_slot(rt, 2, tr_vol, (x + 16.0 * s, y + 250.0 * s, x + w - 14.0 * s, y + 278.0 * s), s, &mut slice_opt);
            if tr_vol.visible {
                draw_dot_slider_row(rt, y + 264.0 * s, vpct, hover == WidgetHitZone::CcVolSlider, true, vmut);
            }
            end_elem_xf_slot(rt, g);
        }
    }

    // Tactile crimson dot-ripple on clicks (from fx_viz.ripples)
    if let Some(viz) = fx_viz {
        for rp in &viz.ripples {
            if rp.active {
                let prog = (rp.age / rp.max_age.max(0.01)).clamp(0.0, 1.0);
                let a = (1.0 - prog) * 0.78;
                if a > 0.03 {
                    let rc = D2D1_COLOR_F { a, ..dpal.accent };
                    if let Ok(br_rp) = rt.CreateSolidColorBrush(&rc, None) {
                        let rr = (14.0 + prog * 30.0) * s;
                        let rcx = x + rp.x * w;
                        let rcy = y + rp.y * h;
                        for k in 0..16 {
                            let ang = (k as f32 / 16.0) * TAU;
                            rt.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: Vector2 { X: rcx + ang.cos() * rr, Y: rcy + ang.sin() * rr },
                                    radiusX: 1.5 * s,
                                    radiusY: 1.5 * s,
                                },
                                &br_rp,
                            );
                        }
                    }
                }
            }
        }
    }
}

// =============================================================================
// 5. CORE QUICK APPS — MATTE/FROSTED CIRCULAR MEDALLIONS + CRIMSON INDICATOR DOT
// =============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dot_matrix_apps(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    base_x: f32,
    base_y: f32,
    s: f32,
    cfg: &AppConfig,
    finish: DotMatrixFinish,
    tiles: &[AppTileDrawItem<'_>],
    mut out_boxes: Option<&mut [ClockElemBox; 5]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 5];
    }
    if cfg.is_apps_all_elements_off() {
        return;
    }

    let pal_theme = resolve_palette_for(cfg, cfg.apps_match_wallpaper);
    let tr_card = cfg.apps_elem_transforms[4];
    let custom_acc = if cfg.apps_match_wallpaper {
        Some(crate::theme::rgb_to_u32(pal_theme.accent))
    } else if cfg.apps_use_custom_color {
        Some(cfg.apps_accent_rgb)
    } else {
        None
    };
    let custom_fg = if cfg.apps_use_custom_color && !cfg.apps_match_wallpaper {
        Some(cfg.apps_text_rgb)
    } else {
        None
    };
    let custom_bg = tr_card.color_rgb.or_else(|| {
        if cfg.apps_use_custom_color && !cfg.apps_match_wallpaper {
            Some(cfg.apps_bg_rgb)
        } else {
            None
        }
    });
    let dpal = DotPalette::resolve_with_wp(
        finish,
        cfg.apps_match_wallpaper.then_some(&pal_theme),
        custom_acc,
        custom_fg,
        custom_bg,
        tr_card.border_rgb,
        Some(cfg.apps_glass_alpha),
    );

    let tr_tiles = cfg.apps_elem_transforms[0];
    let tr_lbls = cfg.apps_elem_transforms[1];
    let tr_dots = cfg.apps_elem_transforms[2];
    let tr_add = cfg.apps_elem_transforms[3];
    let app_fs = (cfg.apps_font_scale_pct as f32 / 100.0).clamp(0.70, 1.50)
        * (tr_lbls.font_scale_pct as f32 / 100.0).clamp(0.60, 1.80);
    let app_lbl_font = if !cfg.apps_elem_fonts[1].trim().is_empty() { cfg.apps_elem_fonts[1].as_str() } else { cfg.apps_font_label.as_str() };
    let tf_lbl = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        app_lbl_font,
        DOT_MONO_FAMS,
        7.6 * PT_TO_PX * s * app_fs,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    );
    let tf_mono = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        app_lbl_font,
        DOT_MONO_FAMS,
        13.0 * PT_TO_PX * s,
        DWRITE_FONT_WEIGHT_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    );

    let Ok(br_fg) = rt.CreateSolidColorBrush(&dpal.fg, None) else { return; };
    let Ok(br_lbl) = rt.CreateSolidColorBrush(&tr_lbls.color_rgb.map(|c| rgb_u32(c, 0.98)).unwrap_or(dpal.fg), None) else { return; };
    let Ok(br_mut) = rt.CreateSolidColorBrush(&tr_dots.color_rgb.map(|c| rgb_u32(c, 0.92)).unwrap_or(dpal.muted), None) else { return; };
    let Ok(br_red) = rt.CreateSolidColorBrush(&tr_dots.color_rgb.map(|c| rgb_u32(c, 1.0)).unwrap_or(dpal.accent), None) else { return; };
    let Ok(br_add) = rt.CreateSolidColorBrush(&tr_add.color_rgb.map(|c| rgb_u32(c, 0.98)).unwrap_or(dpal.fg), None) else { return; };

    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for item in tiles {
        if (item.is_add_tile && !cfg.apps_show_add_tile) || (!item.is_add_tile && !cfg.apps_show_tiles) {
            continue;
        }
        min_x = min_x.min(item.rel_x);
        min_y = min_y.min(item.rel_y);
        max_x = max_x.max(item.rel_x + 64.0);
        max_y = max_y.max(item.rel_y + 92.0);
    }
    if min_x == f32::MAX {
        return;
    }
    let card_tuple = (base_x + min_x * s, base_y + min_y * s, base_x + max_x * s, base_y + max_y * s);
    let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let g_card = begin_elem_xf_slot(rt, 4, tr_card, card_tuple, s, &mut slice_opt);

    if cfg.apps_show_tiles {
        let g = begin_elem_xf_slot(rt, 0, tr_tiles, (base_x + min_x * s, base_y + min_y * s, base_x + max_x * s, base_y + min_y * s + 64.0 * s), s, &mut slice_opt);
        if tr_tiles.visible {
            let mut tile_pal = dpal;
            if let Some(tc) = tr_tiles.color_rgb {
                tile_pal.surface = rgb_u32(tc, tile_pal.surface.a.max(0.85));
            }
            if let Some(bc) = tr_tiles.border_rgb {
                tile_pal.border = rgb_u32(bc, 0.85);
            }
            for item in tiles.iter().filter(|i| !i.is_add_tile) {
                let ax = base_x + item.rel_x * s;
                let ay = base_y + item.rel_y * s;
                let cx = ax + 32.0 * s;
                let cy = ay + 32.0 * s;
                let r = if item.hovered { 32.5 * s } else { 31.0 * s };
                if cfg.apps_show_plate && tr_card.visible {
                    draw_dot_plate_circle(rt, cx, cy, r, s, &tile_pal, true);
                }
                if item.hovered {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r }, &br_red, 1.4 * s, None);
                }
                if let Some(bmp) = item.bmp {
                    let ic = 32.0 * s;
                    let dst = D2D_RECT_F { left: cx - ic * 0.5, top: cy - ic * 0.5, right: cx + ic * 0.5, bottom: cy + ic * 0.5 };
                    rt.DrawBitmap(bmp, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                } else if let Some(tf) = tf_mono.as_ref() {
                    let init = item.label.chars().next().unwrap_or('A').to_ascii_uppercase().to_string();
                    draw_txt(rt, &init, tf, D2D_RECT_F { left: ax, top: ay, right: ax + 64.0 * s, bottom: ay + 64.0 * s }, &br_fg);
                }
            }
        }
        end_elem_xf_slot(rt, g);
    }

    if cfg.apps_show_add_tile {
        if let Some(item) = tiles.iter().find(|i| i.is_add_tile) {
            let ax = base_x + item.rel_x * s;
            let ay = base_y + item.rel_y * s;
            let g = begin_elem_xf_slot(rt, 3, tr_add, (ax, ay, ax + 64.0 * s, ay + 64.0 * s), s, &mut slice_opt);
            if tr_add.visible {
                let cx = ax + 32.0 * s;
                let cy = ay + 32.0 * s;
                let r = if item.hovered { 32.5 * s } else { 31.0 * s };
                if cfg.apps_show_plate && tr_card.visible {
                    draw_dot_plate_circle(rt, cx, cy, r, s, &dpal, true);
                }
                if let Some(tf) = tf_mono.as_ref() {
                    draw_txt(rt, "+", tf, D2D_RECT_F { left: ax, top: ay, right: ax + 64.0 * s, bottom: ay + 64.0 * s }, &br_add);
                }
            }
            end_elem_xf_slot(rt, g);
        }
    }

    if cfg.apps_show_dots && cfg.apps_show_tiles {
        let g = begin_elem_xf_slot(rt, 2, tr_dots, (base_x + min_x * s, base_y + min_y * s + 66.0 * s, base_x + max_x * s, base_y + min_y * s + 74.0 * s), s, &mut slice_opt);
        if tr_dots.visible {
            for item in tiles.iter().filter(|i| !i.is_add_tile) {
                let cx = base_x + item.rel_x * s + 32.0 * s;
                let ay = base_y + item.rel_y * s;
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: ay + 70.0 * s },
                        radiusX: if item.hovered { 2.6 * s } else { 1.6 * s },
                        radiusY: if item.hovered { 2.6 * s } else { 1.6 * s },
                    },
                    if item.hovered { &br_red } else { &br_mut },
                );
            }
        }
        end_elem_xf_slot(rt, g);
    }

    if cfg.apps_show_labels && cfg.apps_show_tiles {
        let g = begin_elem_xf_slot(rt, 1, tr_lbls, (base_x + min_x * s, base_y + min_y * s + 76.0 * s, base_x + max_x * s, base_y + min_y * s + 94.0 * s), s, &mut slice_opt);
        if tr_lbls.visible {
            if let Some(tf) = tf_lbl.as_ref() {
                for item in tiles.iter().filter(|i| !i.is_add_tile) {
                    let ax = base_x + item.rel_x * s;
                    let ay = base_y + item.rel_y * s;
                    draw_txt(
                        rt,
                        &truncate_str(&item.label.to_ascii_uppercase(), 10),
                        tf,
                        D2D_RECT_F { left: ax - 8.0 * s, top: ay + 76.0 * s, right: ax + 72.0 * s, bottom: ay + 94.0 * s },
                        &br_lbl,
                    );
                }
            }
        }
        end_elem_xf_slot(rt, g);
    }

    end_elem_xf_slot(rt, g_card);
}

// =============================================================================
// 6. ALL 17 EXTENDED WIDGETS — BESPOKE DOT MATRIX INDUSTRIAL SILHOUETTES
// =============================================================================

/// Exact bespoke logical dimensions for each Extended Widget in Dot Matrix finishes
/// (true circles, stadium capsules, and golden-ratio architectural squircles).
pub fn ext_dot_matrix_logical_size(id: ExtWidgetId, compact: bool) -> (f32, f32) {
    let (w, h): (f32, f32) = match id {
        ExtWidgetId::Weather => (288.0, 178.0),
        ExtWidgetId::SearchBar => (384.0, 54.0),
        ExtWidgetId::Greeting => (360.0, 76.0),
        ExtWidgetId::Network => (288.0, 132.0),
        ExtWidgetId::Gpu => (288.0, 144.0),
        ExtWidgetId::AudioSwitcher => (316.0, 118.0),
        ExtWidgetId::Notes => (256.0, 188.0),
        ExtWidgetId::Calendar => (224.0, 214.0),
        ExtWidgetId::Pomodoro => (198.0, 198.0),
        ExtWidgetId::WorldClock => (288.0, 144.0),
        ExtWidgetId::Clipboard => (256.0, 132.0),
        ExtWidgetId::Drives => (288.0, 148.0),
        ExtWidgetId::Processes => (256.0, 144.0),
        ExtWidgetId::RecycleBin => (288.0, 104.0),
        ExtWidgetId::YearMatrix => (288.0, 168.0),
        ExtWidgetId::LunarDial => (198.0, 198.0),
        ExtWidgetId::PowerDevices => (288.0, 148.0),
    };
    if compact {
        (w * 0.92, (h * 0.90).max(46.0))
    } else {
        (w, h)
    }
}

/// Real day-of-year (1..=366) and total days in year (365 or 366).
pub fn day_of_year_info(year: i32, month: u32, day: u32) -> (u32, u32) {
    let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let total = if is_leap { 366 } else { 365 };
    let mut doy = 0u32;
    for m in 1..month.clamp(1, 12) {
        doy += days_in_month_pub(year, m);
    }
    doy += day.max(1);
    (doy.min(total), total)
}

/// Returns `(battery_pct, is_charging, has_battery)` via Windows `GetSystemPowerStatus`.
pub fn query_system_power() -> (u8, bool, bool) {
    let mut pwr = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut pwr).is_ok() } {
        let has_bat = pwr.BatteryLifePercent <= 100 && (pwr.BatteryFlag & 128) == 0;
        let pct = if has_bat { pwr.BatteryLifePercent } else { 100 };
        let charging = pwr.ACLineStatus == 1 || (pwr.BatteryFlag & 8) != 0;
        (pct, charging, has_bat)
    } else {
        (100, true, false)
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_ext_dot_matrix_widget(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    d2d: Option<&ID2D1Factory>,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    id: ExtWidgetId,
    finish: DotMatrixFinish,
    cfg: &AppConfig,
    state: &ExtRuntimeState,
    cc_snap: &CcSnapshot,
    hover_zone: WidgetHitZone,
    fx_viz: Option<&VizSnapshot>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 6];
    }
    let wcfg = &cfg.ext_widgets[id.idx()];
    if wcfg.is_all_elements_off() {
        return;
    }

    let (lw, lh) = wcfg.logical_size(id);
    let w = lw * s;
    let h = lh * s;
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let tr_card = wcfg.elem_transforms[5];
    let card_tuple = (x, y, x + w, y + h);
    {
        let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
        record_elem_box_slot(&mut slice_opt, 5, tr_card, card_tuple, s);
    }

    let pal_theme = resolve_palette_for(cfg, wcfg.match_wallpaper);
    let custom_acc = if wcfg.match_wallpaper {
        Some(crate::theme::rgb_to_u32(pal_theme.accent))
    } else if wcfg.use_custom_color {
        Some(wcfg.accent_rgb)
    } else {
        None
    };
    let custom_fg = if wcfg.use_custom_color && !wcfg.match_wallpaper {
        Some(wcfg.text_rgb)
    } else {
        None
    };
    let custom_bg = tr_card.color_rgb.or_else(|| {
        if wcfg.use_custom_color && !wcfg.match_wallpaper {
            Some(wcfg.bg_rgb)
        } else {
            None
        }
    });
    let dpal = DotPalette::resolve_with_wp(
        finish,
        wcfg.match_wallpaper.then_some(&pal_theme),
        custom_acc,
        custom_fg,
        custom_bg,
        tr_card.border_rgb,
        Some(wcfg.glass_alpha),
    );
    let live = cfg.widgets_live_material;
    let t_secs = dot_anim_time_secs(live, fx_viz);
    let cap = make_round_stroke(d2d);

    let is_btn_hov = |btn_id: u8| matches!(hover_zone, WidgetHitZone::ExtBtn(hid, b) if hid == id && b == btn_id);

    // 1. Bespoke Silhouette Plate (Pure Circle / Stadium Capsule / Architectural Squircle)
    if wcfg.show_plate && tr_card.visible {
        let mut nb: Option<&mut [ClockElemBox]> = None;
        let g = begin_elem_xf_slot(rt, 5, tr_card, card_tuple, s, &mut nb);
        match id {
            ExtWidgetId::Pomodoro | ExtWidgetId::LunarDial => {
                draw_dot_plate_circle(rt, cx, cy, (w.min(h) * 0.5) - 1.5 * s, s, &dpal, wcfg.show_shadow);
            }
            ExtWidgetId::WorldClock
            | ExtWidgetId::Drives
            | ExtWidgetId::PowerDevices
            | ExtWidgetId::SearchBar => {
                draw_dot_plate_rr(
                    rt,
                    D2D_RECT_F { left: x + 1.0 * s, top: y + 1.0 * s, right: x + w - 1.0 * s, bottom: y + h - 1.0 * s },
                    h * 0.5,
                    s,
                    &dpal,
                    wcfg.show_shadow,
                );
            }
            _ => {
                draw_dot_plate_rr(
                    rt,
                    D2D_RECT_F { left: x + 1.0 * s, top: y + 1.0 * s, right: x + w - 1.0 * s, bottom: y + h - 1.0 * s },
                    26.0 * s,
                    s,
                    &dpal,
                    wcfg.show_shadow,
                );
            }
        }
        end_elem_xf_slot(rt, g);
    }

    // Shared DirectWrite Formats & Brushes (single-line with ellipsis trimming so text never clips)
    let e_fs = (wcfg.font_scale_pct as f32 / 100.0).clamp(0.70, 1.50);
    let h_fs = e_fs * (wcfg.elem_transforms[0].font_scale_pct as f32 / 100.0).clamp(0.60, 1.80);
    let b_fs = e_fs * (wcfg.elem_transforms[1].font_scale_pct.max(wcfg.elem_transforms[2].font_scale_pct) as f32 / 100.0).clamp(0.60, 1.80);
    let h_font = if !wcfg.elem_fonts[0].trim().is_empty() { wcfg.elem_fonts[0].as_str() } else { wcfg.custom_font.as_str() };
    let b_font = if !wcfg.elem_fonts[1].trim().is_empty() {
        wcfg.elem_fonts[1].as_str()
    } else if !wcfg.elem_fonts[2].trim().is_empty() {
        wcfg.elem_fonts[2].as_str()
    } else {
        wcfg.custom_font.as_str()
    };
    let Some(tf_mono) = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        h_font,
        DOT_MONO_FAMS,
        8.2 * PT_TO_PX * s * h_fs,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    ) else {
        return;
    };
    let Some(tf_mono_c) = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        b_font,
        DOT_MONO_FAMS,
        8.0 * PT_TO_PX * s * b_fs,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    ) else {
        return;
    };
    let Some(tf_mono_r) = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        b_font,
        DOT_MONO_FAMS,
        8.0 * PT_TO_PX * s * b_fs,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        DWRITE_TEXT_ALIGNMENT_TRAILING,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    ) else {
        return;
    };
    let Some(tf_micro_c) = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        h_font,
        DOT_MONO_FAMS,
        7.0 * PT_TO_PX * s * h_fs,
        DWRITE_FONT_WEIGHT_BOLD,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    ) else {
        return;
    };
    let Some(tf_body) = make_resolved_tf_single_line(
        dw,
        custom_fonts,
        b_font,
        DOT_SANS_FAMS,
        8.8 * PT_TO_PX * s * b_fs,
        DWRITE_FONT_WEIGHT_MEDIUM,
        DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    ) else {
        return;
    };

    let Ok(br_fg) = rt.CreateSolidColorBrush(&dpal.fg, None) else { return; };
    let Ok(br_mut) = rt.CreateSolidColorBrush(&dpal.muted, None) else { return; };
    let Ok(br_dim) = rt.CreateSolidColorBrush(&dpal.dim_dot, None) else { return; };
    let Ok(br_red) = rt.CreateSolidColorBrush(&dpal.accent, None) else { return; };
    let Ok(br_pill) = rt.CreateSolidColorBrush(&dpal.pill_bg, None) else { return; };
    let Ok(br_inv_bg) = rt.CreateSolidColorBrush(&dpal.inv_bg, None) else { return; };
    let Ok(br_inv_fg) = rt.CreateSolidColorBrush(&dpal.inv_fg, None) else { return; };
    let Ok(br_wht) = rt.CreateSolidColorBrush(&rgb_u32(0xFFFFFF, 1.0), None) else { return; };

    let draw_mini_pill = |x0: f32, y0: f32, x1: f32, y1: f32, txt: &str, active: bool, hov: bool| {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: x0, top: y0, right: x1, bottom: y1 },
            radiusX: (y1 - y0) * 0.5,
            radiusY: (y1 - y0) * 0.5,
        };
        rt.FillRoundedRectangle(&rr, if active || hov { &br_red } else { &br_pill });
        draw_txt(rt, txt, &tf_micro_c, rr.rect, if active || hov { &br_wht } else { &br_fg });
    };

    match id {
        // =====================================================================
        // 1. ANIMATED DOT-MATRIX WEATHER
        // =====================================================================
        ExtWidgetId::Weather => {
            let idx = (wcfg.mode_idx as usize).min(3);
            let snap = &state.weather[idx];
            let use_f = wcfg.feats[0];
            let to_u = |c: f32| if use_f { c * 9.0 / 5.0 + 32.0 } else { c };
            let cond_l = snap.condition.to_ascii_lowercase();
            let now = chrono_local();
            let is_night = now.hour < 6 || now.hour >= 20;

            // Animated circular-dot weather glyph (top-left)
            if wcfg.is_slot_visible(3) {
                let gx = x + 26.0 * s;
                let gy = y + 22.0 * s;
                let step = 5.1 * s;
                let dr = 1.95 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 3, wcfg.elem_transforms[3], (gx, gy, gx + 54.0 * s, gy + 54.0 * s), s, &mut slice_opt);

                if cond_l.contains("rain") || cond_l.contains("storm") || cond_l.contains("shower") || cond_l.contains("drizzle") {
                    let drift = if live { (t_secs * 1.1).sin() * 2.5 * s } else { 0.0 };
                    const CLOUD: &[(i32, i32)] = &[
                        (2,3),(3,3),(4,3),(5,3),
                        (1,4),(2,4),(3,4),(4,4),(5,4),(6,4),
                        (0,5),(1,5),(2,5),(3,5),(4,5),(5,5),(6,5),(7,5),
                        (0,6),(1,6),(2,6),(3,6),(4,6),(5,6),(6,6),(7,6),
                    ];
                    for &(cc, rr) in CLOUD {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gx + 6.0 * s + drift + cc as f32 * step, Y: gy + 2.0 * s + rr as f32 * step }, radiusX: dr, radiusY: dr }, &br_fg);
                    }
                    // Falling diagonal crimson/white raindrops
                    for i in 0..4 {
                        let prog = if live { (t_secs * 1.45 + i as f32 * 0.27) % 1.0 } else { 0.35 + i as f32 * 0.14 };
                        let rx = gx + (12.0 + i as f32 * 9.0) * s - prog * 5.0 * s;
                        let ry = gy + (36.0 + prog * 18.0) * s;
                        let a = (prog * PI).sin().clamp(0.15, 1.0);
                        let col = if i == 1 { D2D1_COLOR_F { a, ..dpal.accent } } else { D2D1_COLOR_F { a, ..dpal.fg } };
                        if let Ok(br_d) = rt.CreateSolidColorBrush(&col, None) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rx, Y: ry }, radiusX: 1.7 * s, radiusY: 1.7 * s }, &br_d);
                        }
                    }
                } else if cond_l.contains("clear") || cond_l.contains("sun") {
                    if is_night {
                        // Dotted crescent moon + twinkling stars
                        let mcx = gx + 18.0 * s;
                        let mcy = gy + 26.0 * s;
                        for dy in -4i32..=4 {
                            for dx in -4i32..=4 {
                                let dxf = dx as f32;
                                let dyf = dy as f32;
                                let in_outer = dxf * dxf + dyf * dyf <= 14.0;
                                let in_cut = (dxf - 1.8) * (dxf - 1.8) + (dyf + 1.1) * (dyf + 1.1) <= 10.0;
                                if in_outer && !in_cut {
                                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mcx + dxf * 4.2 * s, Y: mcy + dyf * 4.2 * s }, radiusX: 1.65 * s, radiusY: 1.65 * s }, &br_fg);
                                }
                            }
                        }
                        for &(sx, sy, ph) in &[(38.0f32, 10.0f32, 0.0f32), (46.0, 22.0, 1.8), (34.0, 34.0, 3.1)] {
                            let a = if live { 0.35 + 0.65 * (t_secs * 1.8 + ph).sin().abs() } else { 0.9 };
                            if let Ok(bs) = rt.CreateSolidColorBrush(&D2D1_COLOR_F { a, ..dpal.fg }, None) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gx + sx * s, Y: gy + sy * s }, radiusX: 1.7 * s, radiusY: 1.7 * s }, &bs);
                            }
                        }
                    } else {
                        // Dotted sun core + rotating dotted rays
                        let scx = gx + 22.0 * s;
                        let scy = gy + 24.0 * s;
                        for dy in -2i32..=2 {
                            for dx in -2i32..=2 {
                                if dx * dx + dy * dy <= 5 {
                                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: scx + dx as f32 * step, Y: scy + dy as f32 * step }, radiusX: dr, radiusY: dr }, &br_fg);
                                }
                            }
                        }
                        for i in 0..8 {
                            let a = (i as f32 / 8.0) * TAU + t_secs * 0.35;
                            rt.FillEllipse(
                                &D2D1_ELLIPSE { point: Vector2 { X: scx + a.cos() * 19.0 * s, Y: scy + a.sin() * 19.0 * s }, radiusX: 1.8 * s, radiusY: 1.8 * s },
                                if i % 2 == 0 { &br_fg } else { &br_red },
                            );
                        }
                    }
                } else {
                    // Drifting cloud + crimson sun peek
                    let sx = gx + 10.0 * s;
                    let sy = gy + 12.0 * s;
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 3.2 * s, radiusY: 3.2 * s }, &br_red);
                    for i in 0..6 {
                        let a = (i as f32 / 6.0) * TAU + t_secs * 0.4;
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx + a.cos() * 9.0 * s, Y: sy + a.sin() * 9.0 * s }, radiusX: 1.3 * s, radiusY: 1.3 * s }, &br_fg);
                    }
                    let drift = if live { (t_secs * 1.1).sin() * 2.5 * s } else { 0.0 };
                    const CLOUD: &[(i32, i32)] = &[
                        (2,3),(3,3),(4,3),(5,3),
                        (1,4),(2,4),(3,4),(4,4),(5,4),(6,4),
                        (0,5),(1,5),(2,5),(3,5),(4,5),(5,5),(6,5),(7,5),
                        (0,6),(1,6),(2,6),(3,6),(4,6),(5,6),(6,6),(7,6),
                    ];
                    for &(cc, rr) in CLOUD {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gx + 6.0 * s + drift + cc as f32 * step, Y: gy + 2.0 * s + rr as f32 * step }, radiusX: dr, radiusY: dr }, &br_fg);
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Giant 5x7 dot-matrix temperature
            if wcfg.is_slot_visible(1) {
                let tx = x + 132.0 * s;
                let ty = y + 32.0 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (tx, ty, x + w - 18.0 * s, ty + 52.0 * s), s, &mut slice_opt);
                let temp_s = format!("{:.0}°", to_u(snap.temp_c));
                draw_dot_text(rt, &temp_s, tx, ty, 7.0 * s, 2.7 * s, dpal.fg, 1.35, None, 1.0, None);
                end_elem_xf_slot(rt, g);
            }

            // Subtle top-right hoverable unit/city pills (synced with Weather hitboxes: y <= 34)
            if is_btn_hov(0) || is_btn_hov(1) {
                draw_mini_pill(x + (lw - 134.0) * s, y + 10.0 * s, x + (lw - 64.0) * s, y + 26.0 * s, "CITY ›", false, is_btn_hov(1));
                draw_mini_pill(x + (lw - 58.0) * s, y + 10.0 * s, x + (lw - 18.0) * s, y + 26.0 * s, if use_f { "°F" } else { "°C" }, false, is_btn_hov(0));
            }

            // City + High/Low + crimson dot
            if wcfg.is_slot_visible(0) {
                let rc = D2D_RECT_F { left: x + 24.0 * s, top: y + 100.0 * s, right: x + w - 20.0 * s, bottom: y + 120.0 * s };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 0, wcfg.elem_transforms[0], (rc.left, rc.top, rc.right, rc.bottom), s, &mut slice_opt);
                draw_txt(rt, &truncate_str(&snap.city.to_ascii_uppercase(), 14), &tf_mono, rc, &br_mut);
                let hl = format!("H:{:.0}°  L:{:.0}°", to_u(snap.high_c), to_u(snap.low_c));
                draw_txt(rt, &hl, &tf_mono_r, D2D_RECT_F { left: x + 130.0 * s, top: y + 100.0 * s, right: x + w - 34.0 * s, bottom: y + 120.0 * s }, &br_mut);
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + w - 24.0 * s, Y: y + 110.0 * s }, radiusX: 3.0 * s, radiusY: 3.0 * s }, &br_red);
                end_elem_xf_slot(rt, g);
            }

            // 4-day dotted intensity strip
            if wcfg.is_slot_visible(4) {
                let fy = y + 132.0 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 4, wcfg.elem_transforms[4], (x + 22.0 * s, fy, x + w - 22.0 * s, y + h - 12.0 * s), s, &mut slice_opt);
                for (i, &(day_s, hi, _lo, _code)) in snap.forecast_days.iter().take(4).enumerate() {
                    let bx = x + (24.0 + i as f32 * 64.0) * s;
                    draw_txt(rt, &day_s.to_ascii_uppercase(), &tf_mono, D2D_RECT_F { left: bx, top: fy, right: bx + 54.0 * s, bottom: fy + 16.0 * s }, &br_mut);
                    let lvl = (((hi - 8.0) / 5.0).round() as usize).clamp(2, 5);
                    for k in 0..5 {
                        let br = if k < lvl {
                            if i == 0 && k + 1 == lvl { &br_red } else { &br_fg }
                        } else {
                            &br_dim
                        };
                        rt.FillEllipse(
                            &D2D1_ELLIPSE { point: Vector2 { X: bx + (3.0 + k as f32 * 7.2) * s, Y: fy + 24.0 * s }, radiusX: 2.1 * s, radiusY: 2.1 * s },
                            br,
                        );
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // =====================================================================
        // 2. MINIMALIST CALENDAR (CRIMSON HEADER + SOLID CRIMSON TODAY CIRCLE)
        // =====================================================================
        ExtWidgetId::Calendar => {
            let now = chrono_local();
            let now_m = month_name_to_num_pub(now.month_name);
            let m_name = month_num_to_name_pub(state.cal_month).to_ascii_uppercase();

            if wcfg.is_slot_visible(0) {
                let rc = D2D_RECT_F { left: x + 22.0 * s, top: y + 18.0 * s, right: x + w - 20.0 * s, bottom: y + 38.0 * s };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 0, wcfg.elem_transforms[0], (rc.left, rc.top, rc.right, rc.bottom), s, &mut slice_opt);
                draw_txt(rt, &m_name, &tf_mono, rc, &br_red);
                if wcfg.feats[2] {
                    draw_mini_pill(x + (lw - 90.0) * s, y + 19.0 * s, x + (lw - 66.0) * s, y + 35.0 * s, "‹", false, is_btn_hov(0));
                    draw_mini_pill(x + (lw - 62.0) * s, y + 19.0 * s, x + (lw - 38.0) * s, y + 35.0 * s, "●", false, is_btn_hov(1));
                    draw_mini_pill(x + (lw - 34.0) * s, y + 19.0 * s, x + (lw - 10.0) * s, y + 35.0 * s, "›", false, is_btn_hov(2));
                }
                end_elem_xf_slot(rt, g);
            }

            if wcfg.is_slot_visible(2) {
                let days = days_in_month_pub(state.cal_year, state.cal_month);
                let first_wd = first_weekday_of_month_pub(state.cal_year, state.cal_month);
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 2, wcfg.elem_transforms[2], (x + 16.0 * s, y + 48.0 * s, x + w - 16.0 * s, y + h - 14.0 * s), s, &mut slice_opt);
                for day in 1..=days {
                    let slot = first_wd + day - 1;
                    let col = slot % 7;
                    let row = slot / 7;
                    if row >= 6 {
                        break;
                    }
                    let dx = x + (31.0 + col as f32 * 27.0) * s;
                    let dy = y + (62.0 + row as f32 * 25.5) * s;
                    let is_today = state.cal_year == now.year && state.cal_month == now_m && day == now.day;
                    if is_today {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dx, Y: dy }, radiusX: 11.2 * s, radiusY: 11.2 * s }, &br_red);
                    }
                    draw_txt(
                        rt,
                        &day.to_string(),
                        &tf_mono_c,
                        D2D_RECT_F { left: dx - 12.0 * s, top: dy - 10.0 * s, right: dx + 12.0 * s, bottom: dy + 10.0 * s },
                        if is_today { &br_wht } else { &br_fg },
                    );
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // =====================================================================
        // 3. PURE CIRCULAR POMODORO FOCUS RING (36-DOT COUNTDOWN RING)
        // =====================================================================
        ExtWidgetId::Pomodoro => {
            let total_secs = if state.pomo_break {
                ExtRuntimeState::pomo_break_secs(wcfg.mode_idx).max(60)
            } else {
                ExtRuntimeState::pomo_work_secs(wcfg.mode_idx).max(60)
            };
            let frac = (state.pomo_rem_secs as f32 / total_secs as f32).clamp(0.0, 1.0);
            let mins = state.pomo_rem_secs / 60;
            let secs = state.pomo_rem_secs % 60;

            // 36-dot crimson countdown ring
            if wcfg.is_slot_visible(3) {
                let r_ring = w.min(h) * 0.405;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 3, wcfg.elem_transforms[3], (cx - r_ring, cy - r_ring, cx + r_ring, cy + r_ring), s, &mut slice_opt);
                draw_dot_ring_gauge(rt, cx, cy, r_ring, 36, frac, 2.8 * s, 2.1 * s, dpal.accent, dpal.dim_dot);
                end_elem_xf_slot(rt, g);
            }

            // FOCUS / BREAK / PAUSED label
            if wcfg.is_slot_visible(0) {
                let rc = D2D_RECT_F { left: cx - 50.0 * s, top: cy - 42.0 * s, right: cx + 50.0 * s, bottom: cy - 26.0 * s };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 0, wcfg.elem_transforms[0], (rc.left, rc.top, rc.right, rc.bottom), s, &mut slice_opt);
                let lbl = if !state.pomo_running {
                    "PAUSED"
                } else if state.pomo_break {
                    "BREAK"
                } else {
                    "FOCUS"
                };
                draw_txt(rt, lbl, &tf_micro_c, rc, &br_mut);
                end_elem_xf_slot(rt, g);
            }

            // Centered 5x7 dot-matrix MM:SS with crimson colon
            if wcfg.is_slot_visible(1) {
                let t_str = format!("{:02}:{:02}", mins, secs);
                let step = 4.4 * s;
                let tw = measure_dot_text(&t_str, step, 1.3);
                let tx = cx - tw * 0.5 + 2.0 * s;
                let ty = cy - 15.0 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (tx, ty, tx + tw, ty + 30.0 * s), s, &mut slice_opt);
                draw_dot_text(rt, &t_str, tx, ty, step, 1.7 * s, dpal.fg, 1.3, Some(dpal.accent), 1.0, None);
                end_elem_xf_slot(rt, g);
            }

            // Tactile Start/Pause + Reset/Skip circles (synced 1:1 with pomodoro_button_layout!)
            let play = pomodoro_button_layout(wcfg);
            if let Some(r0) = play.start_btn {
                let bcx = x + (r0.0 + r0.2) * 0.5 * s;
                let bcy = y + (r0.1 + r0.3) * 0.5 * s;
                let br_r = 13.0 * s;
                let hov = is_btn_hov(0);
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br_r, radiusY: br_r }, if hov { &br_red } else { &br_inv_bg });
                let br_ic = if hov { &br_wht } else { &br_inv_fg };
                if state.pomo_running {
                    rt.FillRectangle(&D2D_RECT_F { left: bcx - 3.5 * s, top: bcy - 4.5 * s, right: bcx - 1.1 * s, bottom: bcy + 4.5 * s }, br_ic);
                    rt.FillRectangle(&D2D_RECT_F { left: bcx + 1.1 * s, top: bcy - 4.5 * s, right: bcx + 3.5 * s, bottom: bcy + 4.5 * s }, br_ic);
                } else {
                    fill_triangle(
                        rt,
                        d2d,
                        Vector2 { X: bcx - 2.5 * s, Y: bcy - 5.0 * s },
                        Vector2 { X: bcx + 5.0 * s, Y: bcy },
                        Vector2 { X: bcx - 2.5 * s, Y: bcy + 5.0 * s },
                        br_ic,
                    );
                }
            }
            if let Some(r1) = play.reset_btn {
                let bcx = x + (r1.0 + r1.2) * 0.5 * s;
                let bcy = y + (r1.1 + r1.3) * 0.5 * s;
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 9.5 * s, radiusY: 9.5 * s }, if is_btn_hov(1) { &br_red } else { &br_pill });
                draw_txt(rt, "↺", &tf_micro_c, D2D_RECT_F { left: bcx - 9.0 * s, top: bcy - 9.0 * s, right: bcx + 9.0 * s, bottom: bcy + 9.0 * s }, if is_btn_hov(1) { &br_wht } else { &br_fg });
            }
            if let Some(r2) = play.skip_btn {
                let bcx = x + (r2.0 + r2.2) * 0.5 * s;
                let bcy = y + (r2.1 + r2.3) * 0.5 * s;
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 9.5 * s, radiusY: 9.5 * s }, if is_btn_hov(2) { &br_red } else { &br_pill });
                draw_txt(rt, "»", &tf_micro_c, D2D_RECT_F { left: bcx - 9.0 * s, top: bcy - 9.0 * s, right: bcx + 9.0 * s, bottom: bcy + 9.0 * s }, if is_btn_hov(2) { &br_wht } else { &br_fg });
            }
        }

        // =====================================================================
        // 4. DUAL WORLD CLOCK STADIUM PILL (DARK + LIGHT LIVE MINI ANALOG DIALS)
        // =====================================================================
        ExtWidgetId::WorldClock => {
            let slots = resolve_world_clock_slots(cfg);
            let st_utc = GetSystemTime();
            let ms_f = if live { st_utc.wMilliseconds as f32 / 1000.0 } else { 0.0 };
            let utc_secs = (st_utc.wHour as f32) * 3600.0 + (st_utc.wMinute as f32) * 60.0 + (st_utc.wSecond as f32) + ms_f;

            let draw_mini_dial = |dcx: f32, dcy: f32, code: &str, offset_min: i32, dark_face: bool| {
                let r = 52.0 * s;
                let bg_c = if dark_face { rgb_u32(DOT_OBSIDIAN_BG_RGB, 1.0) } else { rgb_u32(DOT_CHALK_BG_RGB, 1.0) };
                let bd_c = if dark_face { rgb_u32(0xFFFFFF, 0.14) } else { rgb_u32(0x141416, 0.14) };
                let fg_c = if dark_face { rgb_u32(DOT_OBSIDIAN_FG_RGB, 1.0) } else { rgb_u32(DOT_CHALK_FG_RGB, 1.0) };
                let mu_c = if dark_face { rgb_u32(DOT_OBSIDIAN_FG_RGB, 0.64) } else { rgb_u32(DOT_CHALK_FG_RGB, 0.62) };

                if let (Ok(bb), Ok(bbd), Ok(bf), Ok(bm)) = (
                    rt.CreateSolidColorBrush(&bg_c, None),
                    rt.CreateSolidColorBrush(&bd_c, None),
                    rt.CreateSolidColorBrush(&fg_c, None),
                    rt.CreateSolidColorBrush(&mu_c, None),
                ) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: r, radiusY: r }, &bb);
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: r, radiusY: r }, &bbd, 1.0 * s, None);

                    for i in 0..12 {
                        let a = (i as f32 / 12.0) * TAU - FRAC_PI_2;
                        let is_c = i % 3 == 0;
                        let dr = if is_c { 2.0 * s } else { 1.1 * s };
                        rt.FillEllipse(
                            &D2D1_ELLIPSE { point: Vector2 { X: dcx + a.cos() * 43.0 * s, Y: dcy + a.sin() * 43.0 * s }, radiusX: dr, radiusY: dr },
                            if is_c { &bf } else { &bm },
                        );
                    }
                    draw_txt(rt, code, &tf_micro_c, D2D_RECT_F { left: dcx - 28.0 * s, top: dcy + 15.0 * s, right: dcx + 28.0 * s, bottom: dcy + 31.0 * s }, &bm);

                    let loc_s = (utc_secs + offset_min as f32 * 60.0).rem_euclid(86400.0);
                    let sec = loc_s % 60.0;
                    let min = (loc_s / 60.0) % 60.0;
                    let hr = (loc_s / 3600.0) % 12.0;

                    let ha = (hr / 12.0) * TAU - FRAC_PI_2;
                    rt.DrawLine(Vector2 { X: dcx, Y: dcy }, Vector2 { X: dcx + ha.cos() * 22.0 * s, Y: dcy + ha.sin() * 22.0 * s }, &bf, 3.2 * s, cap.as_ref());
                    let ma = (min / 60.0) * TAU - FRAC_PI_2;
                    rt.DrawLine(Vector2 { X: dcx, Y: dcy }, Vector2 { X: dcx + ma.cos() * 34.0 * s, Y: dcy + ma.sin() * 34.0 * s }, &bf, 2.2 * s, cap.as_ref());
                    let sa = (sec / 60.0) * TAU - FRAC_PI_2;
                    rt.DrawLine(
                        Vector2 { X: dcx - sa.cos() * 8.0 * s, Y: dcy - sa.sin() * 8.0 * s },
                        Vector2 { X: dcx + sa.cos() * 38.0 * s, Y: dcy + sa.sin() * 38.0 * s },
                        &br_red,
                        1.3 * s,
                        cap.as_ref(),
                    );
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: 3.1 * s, radiusY: 3.1 * s }, &br_red);
                }
            };

            let code_of = |name: &str, fallback: &str| -> String {
                let c: String = name.chars().filter(|ch| ch.is_ascii_alphabetic()).take(3).collect();
                if c.is_empty() { fallback.to_string() } else { c.to_ascii_uppercase() }
            };
            let c0 = slots.first().map(|c| (code_of(c.name, "NYC"), c.offset_mins)).unwrap_or(("NYC".to_string(), -300));
            let c1 = slots.get(1).map(|c| (code_of(c.name, "TYO"), c.offset_mins)).unwrap_or(("TYO".to_string(), 540));

            if wcfg.is_slot_visible(1) {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (x + 16.0 * s, y + 12.0 * s, x + w - 16.0 * s, y + h - 12.0 * s), s, &mut slice_opt);
                draw_mini_dial(x + 78.0 * s, cy, &c0.0, c0.1, true);
                draw_mini_dial(x + (lw - 78.0) * s, cy, &c1.0, c1.1, false);
                end_elem_xf_slot(rt, g);
            }
        }

        // =====================================================================
        // 5. NETWORK LIVE LED OSCILLOSCOPE (18x9 CIRCULAR DOT MATRIX)
        // =====================================================================
        ExtWidgetId::Network => {
            let mbps = state.down_bps / 1_048_576.0;
            let disp_val = if wcfg.feats[2] { mbps * 8.0 } else { mbps };
            let unit_lbl = if wcfg.feats[2] { "MBPS ↓ LIVE" } else { "MB/S ↓ LIVE" };

            if wcfg.is_slot_visible(1) {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (x + 18.0 * s, y + 26.0 * s, x + 122.0 * s, y + 98.0 * s), s, &mut slice_opt);
                let num_s = if disp_val >= 100.0 {
                    format!("{:.0}", disp_val.min(999.0))
                } else {
                    format!("{:.1}", disp_val)
                };
                draw_dot_text(rt, &num_s, x + 22.0 * s, y + 34.0 * s, 4.4 * s, 1.7 * s, dpal.fg, 1.2, None, 1.0, None);
                draw_txt(rt, unit_lbl, &tf_mono, D2D_RECT_F { left: x + 22.0 * s, top: y + 80.0 * s, right: x + 126.0 * s, bottom: y + 98.0 * s }, &br_mut);
                let pulse = if live { 0.55 + 0.45 * (t_secs * 3.2).sin() } else { 1.0 };
                if let Ok(bp) = rt.CreateSolidColorBrush(&D2D1_COLOR_F { a: pulse, ..dpal.accent }, None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 114.0 * s, Y: y + 89.0 * s }, radiusX: 2.7 * s, radiusY: 2.7 * s }, &bp);
                }
                end_elem_xf_slot(rt, g);
            }

            // 18 cols x 9 rows dot oscilloscope
            if wcfg.is_slot_visible(3) {
                let ox = x + 132.0 * s;
                let oy = y + 104.0 * s;
                let rows = 9usize;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 3, wcfg.elem_transforms[3], (ox - 4.0 * s, y + 20.0 * s, x + w - 16.0 * s, oy + 6.0 * s), s, &mut slice_opt);
                let max_hist = state.net_history.iter().copied().fold(100_000.0f32, f32::max);
                for c in 0..18 {
                    let h_idx = 32 - 18 + c;
                    let raw = (state.net_history[h_idx] / max_hist).clamp(0.0, 1.0);
                    let v = if raw > 0.02 {
                        raw.max(0.14)
                    } else if live {
                        // Gentle standby noise floor at bottom 1-2 rows
                        0.12 + 0.08 * (t_secs * 1.6 + c as f32 * 0.45).sin().abs()
                    } else {
                        0.14
                    };
                    let lit = ((v * rows as f32).round() as usize).clamp(1, rows);
                    let pk = lit.saturating_sub(1);
                    for r in 0..rows {
                        let br = if r == pk && v > 0.25 { &br_red } else if r < lit { &br_fg } else { &br_dim };
                        rt.FillEllipse(
                            &D2D1_ELLIPSE { point: Vector2 { X: ox + c as f32 * 7.8 * s, Y: oy - r as f32 * 9.2 * s }, radiusX: 2.15 * s, radiusY: 2.15 * s },
                            br,
                        );
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // =====================================================================
        // 6. GPU THERMAL METER (USER-REQUESTED BESPOKE HARDWARE WIDGET!)
        // =====================================================================
        ExtWidgetId::Gpu => {
            let temp = state.gpu_temp_c.clamp(20.0, 110.0);
            let load = state.gpu_load_pct.clamp(0.0, 100.0);
            let vram_pct = if state.vram_total_mb > 1.0 {
                (state.vram_used_mb / state.vram_total_mb * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };

            // Header: GPU model + crimson thermal status dot
            if wcfg.is_slot_visible(0) {
                let rc = D2D_RECT_F { left: x + 22.0 * s, top: y + 14.0 * s, right: x + w - 32.0 * s, bottom: y + 32.0 * s };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 0, wcfg.elem_transforms[0], (rc.left, rc.top, rc.right, rc.bottom), s, &mut slice_opt);
                let gname = if state.gpu_name.is_empty() { "GPU THERMAL" } else { state.gpu_name.as_str() };
                draw_txt(rt, &truncate_str(&gname.to_ascii_uppercase(), 24), &tf_mono, rc, &br_mut);
                let hot = temp >= 70.0;
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: x + w - 22.0 * s, Y: y + 23.0 * s }, radiusX: 3.0 * s, radiusY: 3.0 * s },
                    if hot { &br_red } else { &br_fg },
                );
                end_elem_xf_slot(rt, g);
            }

            // Left: Giant 5x7 dot-matrix GPU Core Temp ("64°")
            if wcfg.is_slot_visible(1) {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (x + 20.0 * s, y + 38.0 * s, x + 132.0 * s, y + 92.0 * s), s, &mut slice_opt);
                let temp_s = format!("{:.0}°", temp);
                let tcol = if temp >= 78.0 { dpal.accent } else { dpal.fg };
                draw_dot_text(rt, &temp_s, x + 22.0 * s, y + 40.0 * s, 6.2 * s, 2.4 * s, tcol, 1.3, None, 1.0, None);
                draw_txt(rt, "CORE TEMP", &tf_mono, D2D_RECT_F { left: x + 22.0 * s, top: y + 86.0 * s, right: x + 124.0 * s, bottom: y + 102.0 * s }, &br_mut);
                end_elem_xf_slot(rt, g);
            }

            // Right: Segmented Dot-Matrix LOAD + VRAM Gauges
            if wcfg.is_slot_visible(2) {
                let rx = x + 136.0 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 2, wcfg.elem_transforms[2], (rx, y + 38.0 * s, x + w - 20.0 * s, y + 100.0 * s), s, &mut slice_opt);
                draw_txt(rt, &format!("LOAD  {:.0}%", load), &tf_mono, D2D_RECT_F { left: rx, top: y + 38.0 * s, right: x + w - 18.0 * s, bottom: y + 54.0 * s }, &br_mut);
                let load_lit = ((load / 100.0) * 14.0).round() as usize;
                for i in 0..14 {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: rx + (3.0 + i as f32 * 9.5) * s, Y: y + 60.0 * s }, radiusX: 2.3 * s, radiusY: 2.3 * s },
                        if i < load_lit { if i >= 10 { &br_red } else { &br_fg } } else { &br_dim },
                    );
                }
                let vram_gb = state.vram_used_mb / 1024.0;
                draw_txt(rt, &format!("VRAM  {:.1}G", vram_gb), &tf_mono, D2D_RECT_F { left: rx, top: y + 72.0 * s, right: x + w - 18.0 * s, bottom: y + 88.0 * s }, &br_mut);
                let vram_lit = ((vram_pct / 100.0) * 14.0).round() as usize;
                for i in 0..14 {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: rx + (3.0 + i as f32 * 9.5) * s, Y: y + 94.0 * s }, radiusX: 2.3 * s, radiusY: 2.3 * s },
                        if i < vram_lit { &br_fg } else { &br_dim },
                    );
                }
                end_elem_xf_slot(rt, g);
            }

            // Bottom: 24-Dot Full-Width Thermal LED Strip (crimson zone above 65°C)
            if wcfg.is_slot_visible(4) {
                let th_frac = ((temp - 25.0) / 70.0).clamp(0.05, 1.0);
                let th_lit = (th_frac * 26.0).round() as usize;
                for i in 0..26 {
                    let is_hot_zone = i >= 16;
                    let br = if i < th_lit {
                        if is_hot_zone { &br_red } else { &br_fg }
                    } else {
                        &br_dim
                    };
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: x + (24.0 + i as f32 * 9.6) * s, Y: y + 122.0 * s }, radiusX: if i < th_lit { 2.3 * s } else { 1.7 * s }, radiusY: if i < th_lit { 2.3 * s } else { 1.7 * s } },
                        br,
                    );
                }
            }
        }

        // =====================================================================
        // 7. DISK DRIVES RINGS (USER-REQUESTED — DUAL 24-DOT CIRCULAR RINGS!)
        // =====================================================================
        ExtWidgetId::Drives => {
            let draw_drive_ring = |dcx: f32, letter: char, pct: f32, free_gb: f32, crimson: bool| {
                let ring_r = 45.0 * s;
                draw_dot_ring_gauge(
                    rt,
                    dcx,
                    cy,
                    ring_r,
                    24,
                    pct / 100.0,
                    3.0 * s,
                    2.3 * s,
                    if crimson { dpal.accent } else { dpal.fg },
                    dpal.dim_dot,
                );
                let txt = format!("{:.0}%", pct.clamp(0.0, 100.0));
                let (st_d, dr_d, gap_d) = if txt.len() >= 4 { (2.6 * s, 1.02 * s, 1.05) } else { (3.4 * s, 1.3 * s, 1.25) };
                let tw = measure_dot_text(&txt, st_d, gap_d);
                draw_dot_text(rt, &txt, dcx - tw * 0.5 + 1.0 * s, cy - 14.0 * s, st_d, dr_d, dpal.fg, gap_d, None, 1.0, None);
                draw_txt(
                    rt,
                    &format!("{}: {:.0}G", letter, free_gb.max(0.0)),
                    &tf_micro_c,
                    D2D_RECT_F { left: dcx - 34.0 * s, top: cy + 14.0 * s, right: dcx + 34.0 * s, bottom: cy + 32.0 * s },
                    &br_mut,
                );
            };

            if wcfg.is_slot_visible(1) {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (x + 18.0 * s, y + 12.0 * s, x + w - 18.0 * s, y + h - 12.0 * s), s, &mut slice_opt);
                let d0 = state.drives.first();
                let d1 = state.drives.get(1);
                if let Some(a) = d0 {
                    let free0 = (a.total_gb - a.used_gb).max(0.0);
                    if let Some(b) = d1 {
                        let free1 = (b.total_gb - b.used_gb).max(0.0);
                        draw_drive_ring(x + 84.0 * s, a.letter, a.pct, free0, true);
                        draw_drive_ring(x + (lw - 84.0) * s, b.letter, b.pct, free1, false);
                    } else {
                        draw_drive_ring(x + 84.0 * s, a.letter, a.pct, free0, true);
                        draw_drive_ring(x + (lw - 84.0) * s, 'D', 0.0, 0.0, false);
                    }
                } else {
                    draw_drive_ring(x + 84.0 * s, 'C', 62.0, 184.0, true);
                    draw_drive_ring(x + (lw - 84.0) * s, 'D', 41.0, 512.0, false);
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // =====================================================================
        // 8. STICKY NOTES (USER-REQUESTED — MONOSPACE CHECKLIST + CRIMSON DOTS)
        // =====================================================================
        ExtWidgetId::Notes => {
            let done_cnt = cfg.notes_items.iter().filter(|(d, _)| *d).count();
            let total_cnt = cfg.notes_items.len();
            if wcfg.is_slot_visible(0) {
                let rc = D2D_RECT_F { left: x + 20.0 * s, top: y + 14.0 * s, right: x + w - 108.0 * s, bottom: y + 32.0 * s };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 0, wcfg.elem_transforms[0], (rc.left, rc.top, x + w - 16.0 * s, rc.bottom), s, &mut slice_opt);
                let title_base = if cfg.notes_title.trim().is_empty() { "NOTES" } else { cfg.notes_title.trim() };
                let hdr_s = if wcfg.feats[2] && wcfg.show_footer {
                    format!("{} {}/{}", truncate_str(&title_base.to_ascii_uppercase(), 9), done_cnt, total_cnt)
                } else {
                    truncate_str(&title_base.to_ascii_uppercase(), 14)
                };
                draw_txt(rt, &hdr_s, &tf_mono, rc, &br_red);
                if wcfg.feats[3] {
                    draw_mini_pill(x + (lw - 104.0) * s, y + 14.0 * s, x + (lw - 58.0) * s, y + 31.0 * s, if state.note_focused { "SAVE" } else { "+ ADD" }, state.note_focused, is_btn_hov(4));
                    draw_mini_pill(x + (lw - 54.0) * s, y + 14.0 * s, x + (lw - 14.0) * s, y + 31.0 * s, "CLR", false, is_btn_hov(5));
                }
                end_elem_xf_slot(rt, g);
            }

            // Dotted subtle divider under header
            for i in 0..24 {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + (22.0 + i as f32 * 9.2) * s, Y: y + 36.0 * s }, radiusX: 0.9 * s, radiusY: 0.9 * s }, &br_dim);
            }

            if wcfg.is_slot_visible(1) {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (x + 16.0 * s, y + 40.0 * s, x + w - 16.0 * s, y + h - 12.0 * s), s, &mut slice_opt);
                let mut row_off = 0usize;
                if state.note_focused && state.editing_note_row.is_none() {
                    let irc = D2D_RECT_F { left: x + 18.0 * s, top: y + 42.0 * s, right: x + w - 18.0 * s, bottom: y + 66.0 * s };
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: irc, radiusX: 6.0 * s, radiusY: 6.0 * s }, &br_red, 1.3 * s, None);
                    let draft_s = if state.note_draft.is_empty() {
                        "Type note & press Enter...|".to_string()
                    } else {
                        format!("{}|", state.note_draft)
                    };
                    draw_txt(rt, &draft_s, &tf_body, D2D_RECT_F { left: irc.left + 8.0 * s, top: irc.top, right: irc.right - 6.0 * s, bottom: irc.bottom }, &br_fg);
                    row_off = 1;
                }
                let show_cb = wcfg.feats[0] && wcfg.mode_idx != 1;
                for (i, (done, txt)) in cfg.notes_items.iter().take(4 - row_off).enumerate() {
                    let ry = y + (42.0 + (i + row_off) as f32 * 30.0) * s;
                    let rh = 26.0 * s;
                    if ry + rh > y + h - 8.0 * s {
                        break;
                    }
                    let txt_left = if show_cb {
                        let bx = x + 26.0 * s;
                        let by = ry + rh * 0.5;
                        if wcfg.mode_idx == 3 {
                            draw_txt(rt, &format!("{}", i + 1), &tf_mono, D2D_RECT_F { left: x + 18.0 * s, top: ry, right: x + 36.0 * s, bottom: ry + rh }, if *done { &br_mut } else { &br_red });
                        } else if *done {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by }, radiusX: 4.5 * s, radiusY: 4.5 * s }, &br_red);
                        } else {
                            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by }, radiusX: 4.5 * s, radiusY: 4.5 * s }, if is_btn_hov(i as u8) { &br_red } else { &br_mut }, 1.3 * s, None);
                        }
                        x + 39.0 * s
                    } else {
                        x + 20.0 * s
                    };
                    let is_edit = state.note_focused && state.editing_note_row == Some(i);
                    let line_txt = if is_edit {
                        format!("{}|", state.note_draft)
                    } else {
                        truncate_str(txt, 22)
                    };
                    let txt_r = x + w - 34.0 * s;
                    draw_txt(
                        rt,
                        &line_txt,
                        &tf_body,
                        D2D_RECT_F { left: txt_left, top: ry, right: txt_r, bottom: ry + rh },
                        if is_edit { &br_red } else if *done { &br_mut } else { &br_fg },
                    );
                    if *done && wcfg.feats[1] {
                        let mid_y = ry + rh * 0.52;
                        let sr = (txt_left + line_txt.len() as f32 * 4.9 * s).min(txt_r);
                        rt.FillRectangle(&D2D_RECT_F { left: txt_left, top: mid_y, right: sr, bottom: mid_y + 1.0 * s }, &br_mut);
                    }
                    draw_txt(rt, "✎", &tf_micro_c, D2D_RECT_F { left: txt_r, top: ry, right: x + w - 14.0 * s, bottom: ry + rh }, if is_btn_hov(10 + i as u8) { &br_red } else { &br_mut });
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // =====================================================================
        // 9. SEARCH CAPSULE (USER-REQUESTED — STADIUM PILL + BLINKING CRIMSON BAR)
        // =====================================================================
        ExtWidgetId::SearchBar => {
            // Left circular-dot magnifying glass + engine pill (synced with SearchBar hitboxes: lx <= 112)
            if wcfg.feats[0] && wcfg.is_slot_visible(0) {
                let mx = x + 26.0 * s;
                let my = cy - 1.5 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 0, wcfg.elem_transforms[0], (x + 12.0 * s, y + 10.0 * s, x + 110.0 * s, y + h - 10.0 * s), s, &mut slice_opt);
                for k in 0..8 {
                    let a = (k as f32 / 8.0) * TAU;
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mx + a.cos() * 5.8 * s, Y: my + a.sin() * 5.8 * s }, radiusX: 1.2 * s, radiusY: 1.2 * s }, if is_btn_hov(1) { &br_red } else { &br_fg });
                }
                rt.DrawLine(Vector2 { X: mx + 4.4 * s, Y: my + 4.4 * s }, Vector2 { X: mx + 9.0 * s, Y: my + 9.0 * s }, if is_btn_hov(1) { &br_red } else { &br_fg }, 1.8 * s, cap.as_ref());
                let eng = search_engine_name(wcfg.mode_idx).to_ascii_uppercase();
                draw_txt(rt, &truncate_str(&eng, 9), &tf_mono, D2D_RECT_F { left: x + 42.0 * s, top: y + 12.0 * s, right: x + 112.0 * s, bottom: y + h - 12.0 * s }, if is_btn_hov(1) { &br_red } else { &br_mut });
                end_elem_xf_slot(rt, g);
            }

            // Center search query + blinking crimson cursor bar (always show when focused or typing!)
            if wcfg.is_slot_visible(1) || !state.search_query.is_empty() || state.search_focused {
                let qx0 = if wcfg.feats[0] { x + 116.0 * s } else { x + 22.0 * s };
                let qx1 = x + w - 50.0 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (qx0, y + 10.0 * s, qx1, y + h - 10.0 * s), s, &mut slice_opt);
                let show_cur = !live || ((t_secs * 2.0) as u32 % 2 == 0);
                if state.search_query.is_empty() {
                    draw_txt(rt, "TYPE TO SEARCH...", &tf_mono, D2D_RECT_F { left: qx0 + 6.0 * s, top: y + 12.0 * s, right: qx1, bottom: y + h - 12.0 * s }, &br_mut);
                    if show_cur {
                        rt.FillRectangle(&D2D_RECT_F { left: qx0, top: cy - 8.0 * s, right: qx0 + 2.2 * s, bottom: cy + 8.0 * s }, &br_red);
                    }
                } else {
                    let q_disp = if state.search_focused && show_cur {
                        format!("{}|", state.search_query)
                    } else {
                        state.search_query.clone()
                    };
                    draw_txt(rt, &truncate_str(&q_disp, 32), &tf_mono, D2D_RECT_F { left: qx0, top: y + 12.0 * s, right: qx1, bottom: y + h - 12.0 * s }, &br_fg);
                }
                end_elem_xf_slot(rt, g);
            }

            // Right circular submit medallion (synced with SearchBar Go hitbox: lx >= lw - 42)
            if wcfg.feats[3] {
                let bx = x + (lw - 25.0) * s;
                let hov = is_btn_hov(2);
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: cy }, radiusX: 16.0 * s, radiusY: 16.0 * s }, if hov || state.search_focused { &br_red } else { &br_inv_bg });
                draw_txt(
                    rt,
                    "→",
                    &tf_mono_c,
                    D2D_RECT_F { left: bx - 12.0 * s, top: cy - 12.0 * s, right: bx + 12.0 * s, bottom: cy + 12.0 * s },
                    if hov || state.search_focused { &br_wht } else { &br_inv_fg },
                );
            }
        }

        // =====================================================================
        // 10. 365-DOT YEAR MATRIX (NEW — BREATHING CRIMSON TODAY DOT!)
        // =====================================================================
        ExtWidgetId::YearMatrix => {
            let now = chrono_local();
            let now_m = month_name_to_num_pub(now.month_name);
            let (doy, total_days) = day_of_year_info(now.year, now_m, now.day);
            let pct = ((doy as f32 / total_days as f32) * 100.0).round() as u32;
            let show_rem = wcfg.mode_idx % 2 == 1;

            if wcfg.is_slot_visible(0) {
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 0, wcfg.elem_transforms[0], (x + 20.0 * s, y + 14.0 * s, x + w - 20.0 * s, y + 36.0 * s), s, &mut slice_opt);
                let left_txt = if show_rem {
                    format!("{} • {}D LEFT", now.year, total_days.saturating_sub(doy))
                } else {
                    format!("{}", now.year)
                };
                draw_txt(rt, &left_txt, &tf_mono, D2D_RECT_F { left: x + 22.0 * s, top: y + 14.0 * s, right: x + 170.0 * s, bottom: y + 34.0 * s }, &br_mut);
                let pct_s = format!("{}%", pct);
                let tw = measure_dot_text(&pct_s, 2.8 * s, 1.2);
                draw_dot_text(rt, &pct_s, x + w - 22.0 * s - tw, y + 15.0 * s, 2.8 * s, 1.05 * s, dpal.fg, 1.2, None, 1.0, None);
                end_elem_xf_slot(rt, g);
            }

            // 25 cols x 15 rows = 365/366 circular dots
            if wcfg.is_slot_visible(1) {
                let cols = 25usize;
                let ox = x + 24.0 * s;
                let oy = y + 46.0 * s;
                let sx = 9.9 * s;
                let sy = 7.4 * s;
                let breath = if live { 0.5 + 0.5 * (t_secs * 5.0).sin() } else { 1.0 };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (ox - 4.0 * s, oy - 4.0 * s, x + w - 20.0 * s, y + h - 14.0 * s), s, &mut slice_opt);
                let today_idx = doy.saturating_sub(1) as usize;
                for i in 0..(total_days as usize) {
                    let c = i % cols;
                    let r = i / cols;
                    let dx = ox + c as f32 * sx;
                    let dy = oy + r as f32 * sy;
                    if i == today_idx {
                        let dr = (2.6 + breath * 0.85) * s;
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dx, Y: dy }, radiusX: dr, radiusY: dr }, &br_red);
                    } else {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE { point: Vector2 { X: dx, Y: dy }, radiusX: 2.0 * s, radiusY: 2.0 * s },
                            if i < today_idx { &br_fg } else { &br_dim },
                        );
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // =====================================================================
        // 11. DOT-MATRIX LUNAR DIAL (NEW — ASTRONOMICAL CIRCULAR-DOT LATTICE)
        // =====================================================================
        ExtWidgetId::LunarDial => {
            let now = chrono_local();
            let now_m = month_name_to_num_pub(now.month_name);
            // Allow clicking to preview lunar phases when mode_idx > 0, or real astronomical phase when 0
            let phase = match wcfg.mode_idx % 5 {
                0 => lunar_phase_0_to_1(now.year, now_m, now.day),
                1 => 0.14, // Waxing Crescent
                2 => 0.36, // Waxing Gibbous
                3 => 0.50, // Full Moon
                _ => 0.82, // Waning Crescent
            };
            let illum = ((1.0 - (phase * TAU).cos()) * 0.5).clamp(0.0, 1.0);
            let illum_pct = (illum * 100.0).round() as u32;
            let waning = phase > 0.5;
            let k = -(phase * TAU).cos(); // -1 = New, 0 = Quarter, +1 = Full
            let phase_name = if illum_pct <= 4 {
                "NEW MOON"
            } else if illum_pct >= 96 {
                "FULL MOON"
            } else if !waning {
                if illum_pct < 45 { "WAX CRESC" } else if illum_pct <= 55 { "FIRST QTR" } else { "WAX GIBB" }
            } else if illum_pct > 55 {
                "WAN GIBB"
            } else if illum_pct >= 45 {
                "LAST QTR"
            } else {
                "WAN CRESC"
            };

            if wcfg.is_slot_visible(1) {
                let mcy = cy - 12.0 * s;
                let mr = 48.0 * s;
                let shimmer = if live { (t_secs * 2.5).sin() * 0.06 } else { 0.0 };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (cx - mr, mcy - mr, cx + mr, mcy + mr), s, &mut slice_opt);

                let br_lit = rt
                    .CreateSolidColorBrush(&D2D1_COLOR_F { a: (0.92 + shimmer).clamp(0.75, 1.0), ..dpal.fg }, None)
                    .unwrap_or_else(|_| br_fg.clone());
                let mut ly = -48.0f32;
                while ly <= 48.01 {
                    let mut lx = -48.0f32;
                    while lx <= 48.01 {
                        if lx * lx + ly * ly <= 48.0 * 48.0 {
                            let half_w = (48.0 * 48.0 - ly * ly).max(0.0).sqrt();
                            let term_x = -k * half_w;
                            let lit = if waning { lx <= -term_x } else { lx >= term_x };
                            let dr = if lit { 2.4 * s } else { 1.65 * s };
                            rt.FillEllipse(
                                &D2D1_ELLIPSE { point: Vector2 { X: cx + lx * s, Y: mcy + ly * s }, radiusX: dr, radiusY: dr },
                                if lit { &br_lit } else { &br_dim },
                            );
                        }
                        lx += 6.8;
                    }
                    ly += 6.8;
                }
                end_elem_xf_slot(rt, g);
            }

            if wcfg.is_slot_visible(2) {
                let rc = D2D_RECT_F { left: cx - 72.0 * s, top: y + h - 38.0 * s, right: cx + 72.0 * s, bottom: y + h - 20.0 * s };
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 2, wcfg.elem_transforms[2], (rc.left, rc.top, rc.right, rc.bottom), s, &mut slice_opt);
                draw_txt(rt, &format!("{} • {}%", phase_name, illum_pct), &tf_micro_c, rc, &br_mut);
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: y + h - 13.0 * s }, radiusX: 2.6 * s, radiusY: 2.6 * s }, &br_red);
                end_elem_xf_slot(rt, g);
            }
        }

        // =====================================================================
        // 12. BATTERY & BLUETOOTH DEVICES (NEW — USER-REQUESTED DUAL RINGS!)
        // =====================================================================
        ExtWidgetId::PowerDevices => {
            let (bat_pct, charging, has_bat) = query_system_power();
            let ring_r = 45.0 * s;

            // Left Ring: Laptop / UPS Battery % + AC Charging Bolt
            if wcfg.is_slot_visible(1) {
                let lcx = x + 84.0 * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 1, wcfg.elem_transforms[1], (lcx - ring_r, cy - ring_r, lcx + ring_r, cy + ring_r), s, &mut slice_opt);
                let use_red = charging || bat_pct <= 25;
                draw_dot_ring_gauge(
                    rt,
                    lcx,
                    cy,
                    ring_r,
                    24,
                    bat_pct as f32 / 100.0,
                    3.0 * s,
                    2.3 * s,
                    if use_red { dpal.accent } else { dpal.fg },
                    dpal.dim_dot,
                );
                let pct_s = format!("{}%", bat_pct);
                let (st_b, dr_b, gap_b) = if pct_s.len() >= 4 {
                    (2.55 * s, 1.0 * s, 1.0)
                } else {
                    (3.3 * s, 1.25 * s, 1.25)
                };
                let tw = measure_dot_text(&pct_s, st_b, gap_b);
                draw_dot_text(rt, &pct_s, lcx - tw * 0.5 + 1.0 * s, cy - 13.5 * s, st_b, dr_b, dpal.fg, gap_b, None, 1.0, None);
                if charging {
                    draw_vec_bolt(rt, d2d, lcx - 22.0 * s, cy + 20.0 * s, 5.5 * s, &br_red);
                }
                let lbl = if !has_bat {
                    "AC PWR"
                } else if charging {
                    "CHRG"
                } else {
                    "BATT"
                };
                draw_txt(
                    rt,
                    lbl,
                    &tf_micro_c,
                    D2D_RECT_F {
                        left: lcx - (if charging { 14.0 } else { 30.0 }) * s,
                        top: cy + 12.0 * s,
                        right: lcx + 32.0 * s,
                        bottom: cy + 29.0 * s,
                    },
                    &br_mut,
                );
                end_elem_xf_slot(rt, g);
            }

            // Right Ring: Connected Bluetooth Device / Active Audio Device
            if wcfg.is_slot_visible(2) {
                let rcx = x + (lw - 84.0) * s;
                let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
                let g = begin_elem_xf_slot(rt, 2, wcfg.elem_transforms[2], (rcx - ring_r, cy - ring_r, rcx + ring_r, cy + ring_r), s, &mut slice_opt);
                let active_bt = cc_snap.bt_devices.iter().find(|d| d.connected);
                let active_audio = cc_snap.audio_outputs.iter().find(|a| a.is_default);
                let (dev_name, dev_kind, connected) = if let Some(bt) = active_bt {
                    (bt.name.as_str(), bt.kind, true)
                } else if let Some(au) = active_audio {
                    (au.name.as_str(), BtDeviceKind::Audio, true)
                } else if cc_snap.bt_on {
                    ("BT READY", BtDeviceKind::Other, true)
                } else {
                    ("BT OFF", BtDeviceKind::Other, false)
                };

                draw_dot_ring_gauge(
                    rt,
                    rcx,
                    cy,
                    ring_r,
                    24,
                    if connected { 1.0 } else { 0.15 },
                    3.0 * s,
                    2.3 * s,
                    if connected { dpal.fg } else { dpal.muted },
                    dpal.dim_dot,
                );
                draw_vec_bt_device_icon(rt, d2d, dev_kind, rcx, cy - 8.0 * s, s, &br_fg, cap.as_ref());
                if connected {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rcx + 15.0 * s, Y: cy - 16.0 * s }, radiusX: 2.7 * s, radiusY: 2.7 * s }, &br_red);
                }
                draw_txt(
                    rt,
                    &truncate_str(&dev_name.to_ascii_uppercase(), 9),
                    &tf_micro_c,
                    D2D_RECT_F { left: rcx - 34.0 * s, top: cy + 12.0 * s, right: rcx + 34.0 * s, bottom: cy + 30.0 * s },
                    &br_mut,
                );
                end_elem_xf_slot(rt, g);
            }
        }

        // =====================================================================
        // 13..17. COHESIVE DOT MATRIX LAYOUTS FOR REMAINING EXTENDED WIDGETS
        // =====================================================================
        ExtWidgetId::AudioSwitcher => {
            let lay = audio_switcher_layout(wcfg, cc_snap.audio_outputs.len());
            let map_rc = |r: (f32, f32, f32, f32)| D2D_RECT_F {
                left: x + r.0 * s,
                top: y + r.1 * s,
                right: x + r.2 * s,
                bottom: y + r.3 * s,
            };
            let muted = cc_snap.vol_muted;
            let vol_pct = cc_snap.vol_pct;

            if wcfg.is_slot_visible(0) {
                draw_txt(rt, "AUDIO OUTPUT", &tf_mono, D2D_RECT_F { left: x + 20.0 * s, top: y + 10.0 * s, right: x + 180.0 * s, bottom: y + 26.0 * s }, &br_mut);
                let pct_s = if muted { "0%".to_string() } else { format!("{}%", vol_pct) };
                let tw = measure_dot_text(&pct_s, 2.2 * s, 1.1);
                draw_dot_text(rt, &pct_s, x + w - 22.0 * s - tw, y + 11.0 * s, 2.2 * s, 0.9 * s, if muted { dpal.accent } else { dpal.fg }, 1.1, None, 1.0, None);
            }
            if let Some(d0) = lay.dev_btn_0 {
                let rc = map_rc(d0);
                let dev = ExtRuntimeState::audio_slot_device(cc_snap, state.audio_output_page, 0);
                let lbl = dev.map(|d| truncate_str(&d.name.to_ascii_uppercase(), 14)).unwrap_or_else(|| "SPEAKERS".to_string());
                let active = dev.map(|d| d.is_default).unwrap_or(false);
                draw_mini_pill(rc.left, rc.top, rc.right, rc.bottom, &lbl, active, is_btn_hov(3));
            }
            if let Some(d1) = lay.dev_btn_1 {
                let rc = map_rc(d1);
                let dev = ExtRuntimeState::audio_slot_device(cc_snap, state.audio_output_page, 1);
                let lbl = dev.map(|d| truncate_str(&d.name.to_ascii_uppercase(), 14)).unwrap_or_else(|| "HEADPHONES".to_string());
                let active = dev.map(|d| d.is_default).unwrap_or(false);
                draw_mini_pill(rc.left, rc.top, rc.right, rc.bottom, &lbl, active, is_btn_hov(4));
            }
            if let Some(r_m) = lay.vol_minus_btn {
                let rc = map_rc(r_m);
                draw_mini_pill(rc.left, rc.top, rc.right, rc.bottom, "−", false, is_btn_hov(0));
            }
            if let Some(r_mu) = lay.vol_mute_btn {
                let rc = map_rc(r_mu);
                draw_mini_pill(rc.left, rc.top, rc.right, rc.bottom, if muted { "UNM" } else { "MUTE" }, muted, is_btn_hov(1));
            }
            if let Some(r_p) = lay.vol_plus_btn {
                let rc = map_rc(r_p);
                draw_mini_pill(rc.left, rc.top, rc.right, rc.bottom, "+", false, is_btn_hov(2));
            }
            if let Some(tr) = lay.slider_track {
                let rc = map_rc(tr);
                let frac = if muted { 0.0 } else { (vol_pct as f32 / 100.0).clamp(0.0, 1.0) };
                let n = 22usize;
                let lit = ((frac * n as f32).round() as usize).min(n);
                let ry = (rc.top + rc.bottom) * 0.5;
                for i in 0..n {
                    let px = rc.left + (i as f32 / (n - 1) as f32) * (rc.right - rc.left);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: ry }, radiusX: if i < lit { 2.3 * s } else { 1.6 * s }, radiusY: if i < lit { 2.3 * s } else { 1.6 * s } }, if i < lit { &br_red } else { &br_dim });
                }
            }
        }

        ExtWidgetId::Greeting => {
            let now = chrono_local();
            let g_lbl = crate::i18n::tr_greeting(now.hour as u16).to_uppercase();
            let (q_txt, _q_auth) = quote_for_category(wcfg.mode_idx, state.quote_idx);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 22.0 * s, Y: y + 23.0 * s }, radiusX: 3.0 * s, radiusY: 3.0 * s }, &br_red);
            draw_txt(rt, &format!("{} • {}", g_lbl, state.user_name.to_ascii_uppercase()), &tf_mono, D2D_RECT_F { left: x + 32.0 * s, top: y + 14.0 * s, right: x + w - 48.0 * s, bottom: y + 32.0 * s }, &br_mut);
            draw_txt(rt, &truncate_str(q_txt, 46), &tf_body, D2D_RECT_F { left: x + 20.0 * s, top: y + 36.0 * s, right: x + w - 20.0 * s, bottom: y + h - 12.0 * s }, &br_fg);
            if wcfg.feats[4] {
                draw_mini_pill(x + w - 38.0 * s, y + 14.0 * s, x + w - 16.0 * s, y + 32.0 * s, "↻", false, is_btn_hov(0));
            }
        }

        ExtWidgetId::Clipboard => {
            draw_txt(rt, "CLIPBOARD", &tf_mono, D2D_RECT_F { left: x + 20.0 * s, top: y + 14.0 * s, right: x + w - 64.0 * s, bottom: y + 30.0 * s }, &br_red);
            if wcfg.feats[3] {
                draw_mini_pill(x + (lw - 54.0) * s, y + 14.0 * s, x + (lw - 14.0) * s, y + 30.0 * s, "CLR", false, is_btn_hov(4));
            }
            for i in 0..3 {
                let ry = y + (38.0 + i as f32 * 28.0) * s;
                let flashed = matches!(state.clip_copied_flash, Some((fi, _)) if fi == i);
                let row_rc = D2D_RECT_F { left: x + 16.0 * s, top: ry, right: x + w - 16.0 * s, bottom: ry + 23.0 * s };
                if flashed {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: row_rc, radiusX: 6.0 * s, radiusY: 6.0 * s }, &br_red);
                    if let Ok(br_w) = rt.CreateSolidColorBrush(&rgb_u32(0xFFFFFF, 0.99), None) {
                        draw_txt(rt, "✓ COPIED TO CLIPBOARD", &tf_mono, D2D_RECT_F { left: row_rc.left + 8.0 * s, top: ry, right: row_rc.right - 8.0 * s, bottom: ry + 23.0 * s }, &br_w);
                    }
                } else {
                    if is_btn_hov(i as u8) {
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: row_rc, radiusX: 6.0 * s, radiusY: 6.0 * s }, &br_red, 1.0 * s, None);
                    }
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 24.0 * s, Y: ry + 11.5 * s }, radiusX: 2.5 * s, radiusY: 2.5 * s }, if is_btn_hov(i as u8) { &br_red } else { &br_mut });
                    let s_txt = state.clip_items.get(i).map(|(t, len)| {
                        let d = if wcfg.feats[4] && t.len() >= 20 && !t.contains(' ') {
                            "••••••••••••••••".to_string()
                        } else {
                            truncate_str(t, 20)
                        };
                        if wcfg.feats[2] && wcfg.show_footer {
                            format!("{} ({}c)", d, len)
                        } else {
                            d
                        }
                    }).unwrap_or_else(|| "—".to_string());
                    draw_txt(rt, &s_txt, &tf_body, D2D_RECT_F { left: x + 34.0 * s, top: ry, right: x + w - 18.0 * s, bottom: ry + 23.0 * s }, &br_fg);
                }
            }
        }

        ExtWidgetId::Processes => {
            draw_txt(rt, "PROCESSES", &tf_mono, D2D_RECT_F { left: x + 20.0 * s, top: y + 14.0 * s, right: x + w - 20.0 * s, bottom: y + 30.0 * s }, &br_red);
            for i in 0..3 {
                let ry = y + (38.0 + i as f32 * 31.0) * s;
                if let Some(pr) = state.top_procs.get(i) {
                    draw_txt(rt, &truncate_str(&pr.name.to_ascii_uppercase(), 14), &tf_mono, D2D_RECT_F { left: x + 20.0 * s, top: ry, right: x + w - 82.0 * s, bottom: ry + 22.0 * s }, &br_fg);
                    draw_txt(rt, &format!("{:.0}M", pr.mem_mb), &tf_mono_r, D2D_RECT_F { left: x + w - 92.0 * s, top: ry, right: x + w - 44.0 * s, bottom: ry + 22.0 * s }, &br_mut);
                    if wcfg.feats[2] {
                        draw_mini_pill(x + w - 38.0 * s, ry + 2.0 * s, x + w - 16.0 * s, ry + 20.0 * s, "×", false, is_btn_hov(i as u8));
                    }
                }
            }
        }

        ExtWidgetId::RecycleBin => {
            let fill_frac = ((state.bin_bytes as f32) / (500.0 * 1_048_576.0)).clamp(0.0, 1.0);
            let rcx = x + 52.0 * s;
            draw_dot_ring_gauge(rt, rcx, cy, 30.0 * s, 20, fill_frac.max(if state.bin_items > 0 { 0.12 } else { 0.0 }), 2.4 * s, 1.8 * s, dpal.accent, dpal.dim_dot);
            let cnt_s = format!("{}", state.bin_items.min(999));
            let tw = measure_dot_text(&cnt_s, 2.7 * s, 1.15);
            draw_dot_text(rt, &cnt_s, rcx - tw * 0.5 + 1.0 * s, cy - 10.0 * s, 2.7 * s, 1.05 * s, dpal.fg, 1.15, None, 1.0, None);
            draw_txt(rt, "RECYCLE BIN", &tf_mono, D2D_RECT_F { left: x + 98.0 * s, top: y + 24.0 * s, right: x + w - 18.0 * s, bottom: y + 42.0 * s }, &br_mut);
            let sz_mb = state.bin_bytes as f32 / 1_048_576.0;
            let sz_s = if sz_mb >= 1024.0 { format!("{:.1} GB", sz_mb / 1024.0) } else { format!("{:.0} MB", sz_mb) };
            draw_txt(rt, &format!("{} ITEMS • {}", state.bin_items, sz_s), &tf_body, D2D_RECT_F { left: x + 98.0 * s, top: y + 44.0 * s, right: x + w - 82.0 * s, bottom: y + 66.0 * s }, &br_fg);
            if wcfg.feats[2] {
                draw_mini_pill(x + w - 76.0 * s, cy - 12.0 * s, x + w - 18.0 * s, cy + 12.0 * s, "EMPTY", state.bin_items > 0, is_btn_hov(0));
            }
        }
    }
}
