//! Rainmeter-inspired frameless desktop skins (`Mond Display`, `JaxCore Stacked`, `Ageo Script`,
//! `Simple Epoca`, `Cleartext Pure`, `Vinyl Sleeve`, `VisBubble Rings`, `Fountain Bars`,
//! `Ocean Wave`, `Sonder Weather`, `Origami Editorial`, `Circuitous Rings`).
//!
//! Every skin floats completely borderless over the wallpaper using handcrafted editorial
//! typography, layered vector illustrations, multi-pass atmospheric depth shadows, and live
//! audio/media/system elements. The exact same `draw_rainmeter_skin` entrypoint renders on
//! primary desktops, secondary monitor mirrors, and Studio `Custom` tab previews.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[path = "rainmeter_skins_flagship.rs"]
mod flagship;
#[path = "rainmeter_skins_artisan_pbr.rs"]
mod artisan_pbr;
#[path = "rainmeter_skins_artisan.rs"]
mod artisan;

pub fn evict_artisan_rt(rt: &ID2D1RenderTarget) {
    artisan_pbr::evict_rt(rt);
}

pub fn evict_artisan_all() {
    artisan_pbr::evict_all();
}

use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Brush, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_BRUSH_PROPERTIES, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BRUSH_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_EXTRA_BOLD, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{RainmeterSkinConfig, RainmeterSkinId};
use crate::desktop_widgets::{
    chrono_local, create_linear_grad, make_resolved_tf, rgba_u8, LocalTimeInfo,
};
use crate::system_media::MediaSnapshot;

pub struct RainmeterLiveData<'a> {
    pub use_24h: bool,
    pub media: &'a MediaSnapshot,
    pub bands: &'a [f32; 12],
    pub cover_bmp: Option<&'a ID2D1Bitmap>,
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub bat_pct: f32,
    pub weather_city: &'a str,
    pub weather_temp_c: f32,
    pub weather_cond: &'a str,
    pub anim_phase: f32,
    pub hover_btn: Option<u8>,
    pub is_hovered: bool,
    pub is_preview: bool,
}

#[inline]
fn rgb_parts(rgb: u32) -> (u8, u8, u8) {
    (((rgb >> 16) & 0xFF) as u8, ((rgb >> 8) & 0xFF) as u8, (rgb & 0xFF) as u8)
}

#[inline]
fn col_rgb(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let (r, g, b) = rgb_parts(rgb);
    rgba_u8(r, g, b, a)
}

#[inline]
fn lerp_rgb(c0: u32, c1: u32, t: f32, a: f32) -> D2D1_COLOR_F {
    let t = t.clamp(0.0, 1.0);
    let (r0, g0, b0) = rgb_parts(c0);
    let (r1, g1, b1) = rgb_parts(c1);
    let r = (r0 as f32 + (r1 as f32 - r0 as f32) * t).round().clamp(0.0, 255.0) as u8;
    let g = (g0 as f32 + (g1 as f32 - g0 as f32) * t).round().clamp(0.0, 255.0) as u8;
    let b = (b0 as f32 + (b1 as f32 - b0 as f32) * t).round().clamp(0.0, 255.0) as u8;
    rgba_u8(r, g, b, a)
}

#[inline]
unsafe fn solid(rt: &ID2D1RenderTarget, c: D2D1_COLOR_F) -> Option<ID2D1SolidColorBrush> {
    rt.CreateSolidColorBrush(&c, None).ok()
}

fn spaced_upper(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        for uc in ch.to_uppercase() {
            out.push(uc);
        }
    }
    out
}

fn wide_spaced_upper(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 {
            out.push_str("  ");
        }
        for uc in ch.to_uppercase() {
            out.push(uc);
        }
    }
    out
}

fn to_wide_no_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_shadowed_text(
    rt: &ID2D1RenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    ink: &ID2D1Brush,
    shadow_br: Option<&ID2D1SolidColorBrush>,
    s: f32,
    clip: bool,
) {
    let w = to_wide_no_nul(text);
    if w.is_empty() {
        return;
    }
    let opts = if clip {
        D2D1_DRAW_TEXT_OPTIONS_CLIP
    } else {
        D2D1_DRAW_TEXT_OPTIONS_NONE
    };
    if let Some(sh) = shadow_br {
        // Two-pass atmospheric drop shadow (soft offset + crisp tight contact)
        let r_far = D2D_RECT_F {
            left: rect.left + 0.6 * s,
            top: rect.top + 3.2 * s,
            right: rect.right + 0.6 * s,
            bottom: rect.bottom + 3.2 * s,
        };
        rt.DrawText(&w, tf, &r_far, sh, opts, DWRITE_MEASURING_MODE_NATURAL);
        let r_near = D2D_RECT_F {
            left: rect.left,
            top: rect.top + 1.4 * s,
            right: rect.right,
            bottom: rect.bottom + 1.4 * s,
        };
        rt.DrawText(&w, tf, &r_near, sh, opts, DWRITE_MEASURING_MODE_NATURAL);
    }
    rt.DrawText(&w, tf, &rect, ink, opts, DWRITE_MEASURING_MODE_NATURAL);
}

unsafe fn fill_polygon(rt: &ID2D1RenderTarget, pts: &[Vector2], br: &ID2D1Brush) {
    if pts.len() < 3 {
        return;
    }
    let Ok(factory) = rt.GetFactory() else {
        return;
    };
    let Ok(geo) = factory.CreatePathGeometry() else {
        return;
    };
    let Ok(sink) = geo.Open() else {
        return;
    };
    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
    sink.AddLines(&pts[1..]);
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    if sink.Close().is_ok() {
        rt.FillGeometry(&geo, br, None);
    }
}

unsafe fn draw_arc_segments(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    start_rad: f32,
    sweep_rad: f32,
    _steps: usize,
    br: &ID2D1Brush,
    stroke_w: f32,
) {
    let sweep = sweep_rad.clamp(0.0, TAU - 0.002);
    if sweep < 0.004 || radius < 1.0 {
        return;
    }
    let Ok(factory) = rt.GetFactory() else {
        return;
    };
    let Ok(geo) = factory.CreatePathGeometry() else {
        return;
    };
    let Ok(sink) = geo.Open() else {
        return;
    };
    let start_pt = Vector2 {
        X: cx + start_rad.cos() * radius,
        Y: cy + start_rad.sin() * radius,
    };
    let end_rad = start_rad + sweep;
    let end_pt = Vector2 {
        X: cx + end_rad.cos() * radius,
        Y: cy + end_rad.sin() * radius,
    };
    sink.BeginFigure(start_pt, D2D1_FIGURE_BEGIN_HOLLOW);
    sink.AddArc(&D2D1_ARC_SEGMENT {
        point: end_pt,
        size: D2D_SIZE_F { width: radius, height: radius },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: if sweep > PI {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        },
    });
    sink.EndFigure(D2D1_FIGURE_END_OPEN);
    if sink.Close().is_ok() {
        let stroke_style = factory
            .CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    ..Default::default()
                },
                None,
            )
            .ok();
        rt.DrawGeometry(&geo, br, stroke_w, stroke_style.as_ref());
    }
}

fn format_clock_hm(t: &LocalTimeInfo, use_24h: bool) -> (String, String, &'static str) {
    if use_24h {
        (format!("{:02}", t.hour), format!("{:02}", t.minute), "")
    } else {
        let h12 = match t.hour % 12 {
            0 => 12,
            h => h,
        };
        let suf = if t.hour >= 12 { "PM" } else { "AM" };
        (format!("{:02}", h12), format!("{:02}", t.minute), suf)
    }
}

fn sample_band(bands: &[f32; 12], norm_x: f32, phase: f32, is_preview: bool) -> f32 {
    let live_sum: f32 = bands.iter().copied().sum();
    if live_sum > 0.05 && !is_preview {
        let f = norm_x.clamp(0.0, 0.999) * 11.0;
        let i0 = (f.floor() as usize).min(11);
        let i1 = (i0 + 1).min(11);
        let frac = f - i0 as f32;
        (bands[i0] * (1.0 - frac) + bands[i1] * frac).clamp(0.05, 1.0)
    } else {
        let bell = (norm_x.clamp(0.0, 1.0) * PI).sin().max(0.0).powf(0.58);
        let w1 = (norm_x * 9.5 - phase * 2.2).sin() * 0.5 + 0.5;
        let w2 = (norm_x * 16.5 + phase * 1.5).cos() * 0.5 + 0.5;
        let w3 = (norm_x * 5.0 + phase * 0.9).sin() * 0.5 + 0.5;
        let base = if is_preview { 0.22 } else { 0.12 };
        let amp = if is_preview { 0.72 } else { 0.24 };
        (base + amp * bell * (0.48 * w1 + 0.34 * w2 + 0.18 * w3)).clamp(0.06, 0.98)
    }
}

/// Returns logical hit rectangles `[Prev, PlayPause, Next]` inside `(0..lw, 0..lh)` for
/// interactive Rainmeter music skins.
pub fn rainmeter_media_button_rects(id: RainmeterSkinId) -> Option<[(f32, f32, f32, f32); 3]> {
    match id {
        RainmeterSkinId::CleartextMusic => Some([
            (4.0, 68.0, 32.0, 94.0),
            (38.0, 68.0, 66.0, 94.0),
            (72.0, 68.0, 100.0, 94.0),
        ]),
        RainmeterSkinId::VinylMinimal => Some([
            (154.0, 82.0, 182.0, 108.0),
            (188.0, 82.0, 216.0, 108.0),
            (222.0, 82.0, 250.0, 108.0),
        ]),
        RainmeterSkinId::CassetteDeckRetro => Some([
            (210.0, 118.0, 242.0, 146.0),
            (252.0, 118.0, 286.0, 146.0),
            (296.0, 118.0, 328.0, 146.0),
        ]),
        RainmeterSkinId::GlassPrismPlayer => Some([
            (132.0, 100.0, 162.0, 128.0),
            (170.0, 98.0, 204.0, 130.0),
            (212.0, 100.0, 242.0, 128.0),
        ]),
        RainmeterSkinId::HiFiTurntable => Some([
            (170.0, 104.0, 200.0, 134.0),
            (208.0, 104.0, 242.0, 134.0),
            (250.0, 104.0, 280.0, 134.0),
        ]),
        RainmeterSkinId::NeonTapeRibbon => Some([
            (316.0, 44.0, 344.0, 78.0),
            (348.0, 42.0, 380.0, 80.0),
            (384.0, 44.0, 412.0, 78.0),
        ]),
        RainmeterSkinId::VacuumTubeVuPlayer => Some([
            (114.0, 190.0, 144.0, 218.0),
            (154.0, 188.0, 188.0, 220.0),
            (198.0, 190.0, 228.0, 218.0),
        ]),
        RainmeterSkinId::ArashiyamaVinylDeck => Some([
            (184.0, 134.0, 214.0, 162.0),
            (224.0, 132.0, 256.0, 164.0),
            (266.0, 134.0, 296.0, 162.0),
        ]),
        RainmeterSkinId::OrbitalDriftSpectrum => Some([
            (334.0, 92.0, 364.0, 124.0),
            (372.0, 90.0, 406.0, 126.0),
            (414.0, 92.0, 444.0, 124.0),
        ]),
        _ => None,
    }
}

/// Hit-tests clickable buttons inside `(0..lw, 0..lh)` in skin-local DIPs (media controls on players).
pub fn hit_rainmeter_skin_button(id: RainmeterSkinId, lx: f32, ly: f32) -> Option<u8> {
    let rects = rainmeter_media_button_rects(id)?;
    for (idx, &(x0, y0, x1, y1)) in rects.iter().enumerate() {
        if lx >= x0 && lx <= x1 && ly >= y0 && ly <= y1 {
            return Some(idx as u8);
        }
    }
    None
}

/// Draws a richly layered scenic alpine/twilight/aurora wallpaper inside Studio `Custom`
/// preview cards so every frameless Rainmeter skin floats naturally over real scenery.
pub unsafe fn draw_scenic_preview_backdrop(
    rt: &ID2D1RenderTarget,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    variant: usize,
) {
    let w = (x1 - x0).max(4.0);
    let h = (y1 - y0).max(4.0);
    let rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F { left: x0, top: y0, right: x1, bottom: y1 },
        radiusX: radius,
        radiusY: radius,
    };
    let (sky_top, sky_mid, sky_hor, sun_c, mtn_far, mtn_near) = match variant % 10 {
        0 => (
            // Golden Alpine Twilight
            rgba_u8(12, 20, 38, 1.0),
            rgba_u8(32, 46, 74, 1.0),
            rgba_u8(116, 84, 72, 1.0),
            rgba_u8(255, 198, 122, 0.34),
            rgba_u8(24, 32, 52, 0.86),
            rgba_u8(12, 16, 28, 0.94),
        ),
        1 => (
            // Kyoto Crimson Dusk
            rgba_u8(18, 12, 26, 1.0),
            rgba_u8(64, 24, 42, 1.0),
            rgba_u8(156, 56, 66, 1.0),
            rgba_u8(255, 132, 118, 0.36),
            rgba_u8(34, 16, 30, 0.90),
            rgba_u8(14, 9, 18, 0.96),
        ),
        2 => (
            // Borealis Fjord
            rgba_u8(8, 22, 28, 1.0),
            rgba_u8(18, 58, 62, 1.0),
            rgba_u8(38, 102, 92, 1.0),
            rgba_u8(122, 242, 208, 0.30),
            rgba_u8(14, 36, 42, 0.88),
            rgba_u8(8, 18, 24, 0.95),
        ),
        3 => (
            // Deep Space Eclipse Nebula
            rgba_u8(8, 10, 22, 1.0),
            rgba_u8(24, 22, 52, 1.0),
            rgba_u8(86, 48, 86, 1.0),
            rgba_u8(255, 168, 96, 0.34),
            rgba_u8(18, 16, 36, 0.90),
            rgba_u8(8, 9, 18, 0.96),
        ),
        4 => (
            // Midnight Glacier
            rgba_u8(10, 16, 32, 1.0),
            rgba_u8(28, 48, 82, 1.0),
            rgba_u8(64, 96, 138, 1.0),
            rgba_u8(152, 208, 255, 0.32),
            rgba_u8(18, 30, 52, 0.88),
            rgba_u8(10, 16, 28, 0.95),
        ),
        5 => (
            // Cyber Neon Rain Skyline
            rgba_u8(8, 12, 26, 1.0),
            rgba_u8(18, 34, 62, 1.0),
            rgba_u8(48, 28, 84, 1.0),
            rgba_u8(62, 232, 255, 0.32),
            rgba_u8(14, 22, 42, 0.90),
            rgba_u8(7, 11, 22, 0.96),
        ),
        6 => (
            // Amber Desert Canyon
            rgba_u8(24, 16, 14, 1.0),
            rgba_u8(78, 46, 28, 1.0),
            rgba_u8(164, 102, 56, 1.0),
            rgba_u8(255, 210, 132, 0.34),
            rgba_u8(44, 26, 20, 0.88),
            rgba_u8(20, 14, 12, 0.95),
        ),
        7 => (
            // Rose Dusk Ridge
            rgba_u8(20, 14, 34, 1.0),
            rgba_u8(66, 36, 66, 1.0),
            rgba_u8(152, 82, 84, 1.0),
            rgba_u8(255, 152, 118, 0.34),
            rgba_u8(36, 22, 46, 0.88),
            rgba_u8(16, 12, 24, 0.95),
        ),
        8 => (
            // Emerald Solstice Valley
            rgba_u8(9, 20, 22, 1.0),
            rgba_u8(22, 54, 48, 1.0),
            rgba_u8(92, 98, 66, 1.0),
            rgba_u8(255, 214, 126, 0.30),
            rgba_u8(16, 34, 32, 0.88),
            rgba_u8(8, 18, 18, 0.96),
        ),
        _ => (
            // Indigo Starlight Peaks
            rgba_u8(12, 14, 28, 1.0),
            rgba_u8(34, 36, 68, 1.0),
            rgba_u8(76, 66, 114, 1.0),
            rgba_u8(188, 168, 255, 0.30),
            rgba_u8(22, 22, 44, 0.88),
            rgba_u8(10, 12, 24, 0.95),
        ),
    };

    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: sky_top },
        D2D1_GRADIENT_STOP { position: 0.52, color: sky_mid },
        D2D1_GRADIENT_STOP { position: 0.86, color: sky_hor },
        D2D1_GRADIENT_STOP { position: 1.0, color: mtn_near },
    ];
    if let Some(grad) = create_linear_grad(rt, (x0, y0), (x0, y1), &stops) {
        rt.FillRoundedRectangle(&rr, &grad);
    } else if let Some(fb) = solid(rt, sky_top) {
        rt.FillRoundedRectangle(&rr, &fb);
    }

    rt.PushAxisAlignedClip(&rr.rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

    // Subtle upper-sky starfield dots
    if let Some(star_br) = solid(rt, rgba_u8(255, 255, 255, 0.42)) {
        let star_pts: [(f32, f32, f32); 9] = [
            (0.11, 0.14, 0.9),
            (0.24, 0.22, 0.7),
            (0.38, 0.11, 1.0),
            (0.52, 0.19, 0.7),
            (0.67, 0.13, 0.9),
            (0.81, 0.24, 0.8),
            (0.91, 0.16, 0.7),
            (0.16, 0.33, 0.6),
            (0.74, 0.31, 0.6),
        ];
        for (i, &(fx, fy, rad)) in star_pts.iter().enumerate() {
            let sx = x0 + ((fx + (variant as f32) * 0.13).fract()) * w;
            let sy = y0 + fy * h;
            let rr_s = (rad * (h / 110.0).clamp(0.7, 1.4)).max(0.6);
            if (i + variant) % 3 != 0 {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: sx, Y: sy },
                        radiusX: rr_s,
                        radiusY: rr_s,
                    },
                    &star_br,
                );
            }
        }
    }

    // Concentric atmospheric sun/moon glow bloom
    let sun_x = x0 + w * (0.26 + ((variant % 3) as f32) * 0.24);
    let sun_y = y0 + h * 0.64;
    if let Some(gb_outer) = solid(rt, D2D1_COLOR_F { a: sun_c.a * 0.45, ..sun_c }) {
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: sun_x, Y: sun_y },
                radiusX: w * 0.36,
                radiusY: h * 0.34,
            },
            &gb_outer,
        );
    }
    if let Some(gb_inner) = solid(rt, sun_c) {
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: sun_x, Y: sun_y },
                radiusX: w * 0.15,
                radiusY: h * 0.18,
            },
            &gb_inner,
        );
    }

    // Distant vector mountain silhouette
    if let Some(mf_br) = solid(rt, mtn_far) {
        let shift = ((variant % 4) as f32) * 0.04;
        let far_pts = [
            Vector2 { X: x0, Y: y1 },
            Vector2 { X: x0, Y: y0 + h * 0.72 },
            Vector2 { X: x0 + w * (0.14 + shift), Y: y0 + h * 0.56 },
            Vector2 { X: x0 + w * (0.28 + shift), Y: y0 + h * 0.67 },
            Vector2 { X: x0 + w * (0.46 + shift), Y: y0 + h * 0.48 },
            Vector2 { X: x0 + w * (0.64 + shift), Y: y0 + h * 0.64 },
            Vector2 { X: x0 + w * (0.82 - shift), Y: y0 + h * 0.52 },
            Vector2 { X: x1, Y: y0 + h * 0.68 },
            Vector2 { X: x1, Y: y1 },
        ];
        fill_polygon(rt, &far_pts, &mf_br);
    }

    // Foreground mountain silhouette
    if let Some(mn_br) = solid(rt, mtn_near) {
        let near_pts = [
            Vector2 { X: x0, Y: y1 },
            Vector2 { X: x0, Y: y0 + h * 0.80 },
            Vector2 { X: x0 + w * 0.18, Y: y0 + h * 0.69 },
            Vector2 { X: x0 + w * 0.36, Y: y0 + h * 0.79 },
            Vector2 { X: x0 + w * 0.58, Y: y0 + h * 0.66 },
            Vector2 { X: x0 + w * 0.79, Y: y0 + h * 0.76 },
            Vector2 { X: x1, Y: y0 + h * 0.70 },
            Vector2 { X: x1, Y: y1 },
        ];
        fill_polygon(rt, &near_pts, &mn_br);
    }

    // Subtle calm water horizon shimmer lines
    if let Some(sh_br) = solid(rt, rgba_u8(255, 255, 255, 0.12)) {
        for k in 0..3usize {
            let ly = y0 + h * (0.86 + k as f32 * 0.042);
            let half = w * (0.14 - k as f32 * 0.032);
            rt.DrawLine(
                Vector2 { X: sun_x - half, Y: ly },
                Vector2 { X: sun_x + half, Y: ly },
                &sh_br,
                0.85,
                None,
            );
        }
    }

    rt.PopAxisAlignedClip();
}

unsafe fn draw_transport_icons(
    rt: &ID2D1RenderTarget,
    rects: [(f32, f32, f32, f32); 3],
    ox: f32,
    oy: f32,
    s: f32,
    is_playing: bool,
    hover_btn: Option<u8>,
    ink: &ID2D1SolidColorBrush,
    accent: &ID2D1SolidColorBrush,
    shadow: Option<&ID2D1SolidColorBrush>,
) {
    for (idx, &(rx0, ry0, rx1, ry1)) in rects.iter().enumerate() {
        let cx = ox + (rx0 + rx1) * 0.5 * s;
        let cy = oy + (ry0 + ry1) * 0.5 * s;
        let hovered = hover_btn == Some(idx as u8);
        let br = if hovered { accent } else { ink };
        if hovered {
            if let Some(hb) = solid(rt, rgba_u8(255, 255, 255, 0.16)) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy },
                        radiusX: 11.5 * s,
                        radiusY: 11.5 * s,
                    },
                    &hb,
                );
            }
        }
        let stroke = 1.75 * s;
        let draw_pass = |dx: f32, dy: f32, b: &ID2D1SolidColorBrush| match idx {
            0 => {
                let x = cx + dx;
                let y = cy + dy;
                rt.DrawLine(
                    Vector2 { X: x - 4.5 * s, Y: y - 4.5 * s },
                    Vector2 { X: x - 4.5 * s, Y: y + 4.5 * s },
                    b,
                    stroke,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: x + 4.5 * s, Y: y - 4.5 * s },
                    Vector2 { X: x - 2.2 * s, Y: y },
                    b,
                    stroke,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: x - 2.2 * s, Y: y },
                    Vector2 { X: x + 4.5 * s, Y: y + 4.5 * s },
                    b,
                    stroke,
                    None,
                );
            }
            1 => {
                let x = cx + dx;
                let y = cy + dy;
                if is_playing {
                    rt.DrawLine(
                        Vector2 { X: x - 2.8 * s, Y: y - 5.0 * s },
                        Vector2 { X: x - 2.8 * s, Y: y + 5.0 * s },
                        b,
                        2.1 * s,
                        None,
                    );
                    rt.DrawLine(
                        Vector2 { X: x + 2.8 * s, Y: y - 5.0 * s },
                        Vector2 { X: x + 2.8 * s, Y: y + 5.0 * s },
                        b,
                        2.1 * s,
                        None,
                    );
                } else {
                    let tri = [
                        Vector2 { X: x - 3.6 * s, Y: y - 5.2 * s },
                        Vector2 { X: x + 5.4 * s, Y: y },
                        Vector2 { X: x - 3.6 * s, Y: y + 5.2 * s },
                    ];
                    fill_polygon(rt, &tri, b);
                }
            }
            _ => {
                let x = cx + dx;
                let y = cy + dy;
                rt.DrawLine(
                    Vector2 { X: x - 4.5 * s, Y: y - 4.5 * s },
                    Vector2 { X: x + 2.2 * s, Y: y },
                    b,
                    stroke,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: x + 2.2 * s, Y: y },
                    Vector2 { X: x - 4.5 * s, Y: y + 4.5 * s },
                    b,
                    stroke,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: x + 4.5 * s, Y: y - 4.5 * s },
                    Vector2 { X: x + 4.5 * s, Y: y + 4.5 * s },
                    b,
                    stroke,
                    None,
                );
            }
        };
        if let Some(sh) = shadow {
            draw_pass(0.0, 1.5 * s, sh);
        }
        draw_pass(0.0, 0.0, br);
    }
}

/// Renders any of the 12 Rainmeter-inspired frameless desktop skins directly onto `rt`
/// at `(ox, oy)` scaled by `s` (physical px per logical DIP). Zero boxed card background.
pub unsafe fn draw_rainmeter_skin(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    id: RainmeterSkinId,
    cfg: &RainmeterSkinConfig,
    ox: f32,
    oy: f32,
    s: f32,
    live: &RainmeterLiveData<'_>,
) {
    let alpha = (cfg.opacity_pct.clamp(25, 100) as f32 / 100.0).clamp(0.25, 1.0);
    let Some(ink) = solid(rt, col_rgb(cfg.color_rgb, alpha)) else {
        return;
    };
    let Some(ink_soft) = solid(rt, col_rgb(cfg.color_rgb, alpha * 0.76)) else {
        return;
    };
    let Some(ink_dim) = solid(rt, col_rgb(cfg.color_rgb, alpha * 0.42)) else {
        return;
    };
    let Some(accent) = solid(rt, col_rgb(cfg.accent_rgb, alpha)) else {
        return;
    };
    let shadow = if cfg.use_shadow {
        solid(rt, rgba_u8(0, 0, 0, alpha * 0.56))
    } else {
        None
    };
    let sh_ref = shadow.as_ref();

    let t = chrono_local();
    let (hh, mm, ampm) = format_clock_hm(&t, live.use_24h);
    let (lw, lh) = id.logical_size();
    let w = lw * s;
    let h = lh * s;

    let display_fams: [PCWSTR; 3] = [w!("Metropolis"), w!("SF Pro Display"), w!("Segoe UI")];
    let light_fams: [PCWSTR; 3] = [w!("Fivo Sans"), w!("SF Pro Display"), w!("Segoe UI Light")];
    let tall_fams: [PCWSTR; 3] = [w!("Morganite"), w!("Metropolis"), w!("Segoe UI")];
    let script_fams: [PCWSTR; 3] = [w!("Tuesday Night"), w!("Segoe Script"), w!("Georgia")];
    let serif_fams: [PCWSTR; 2] = [w!("Georgia"), w!("Segoe UI")];

    match id {
        RainmeterSkinId::MondClock => {
            // Iconic Mond: wide geometric tracked uppercase weekday + hairline ornamental rule
            // with center diamond + spaced date + delicate `- 09 : 15 PM -`
            let day_wide = wide_spaced_upper(t.weekday_name);
            let day_size = if t.weekday_name.len() >= 8 { 32.0 } else { 37.0 };
            if let Some(tf_day) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                day_size * s,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_day.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                // Luminous subtle backing glow behind the headline weekday
                if let Some(gl) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.16)) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: ox + w * 0.5, Y: oy + 32.0 * s },
                            radiusX: w * 0.36,
                            radiusY: 22.0 * s,
                        },
                        &gl,
                    );
                }
                draw_shadowed_text(
                    rt,
                    &day_wide,
                    &tf_day,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 2.0 * s,
                        right: ox + w,
                        bottom: oy + 58.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }

            // Ornamental hairline wings flanking a crisp center diamond
            let rule_y = oy + 65.0 * s;
            let cx = ox + w * 0.5;
            if let Some(lg) = create_linear_grad(
                rt,
                (ox + w * 0.14, rule_y),
                (cx - 10.0 * s, rule_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.85) },
                ],
            ) {
                rt.DrawLine(
                    Vector2 { X: ox + w * 0.14, Y: rule_y },
                    Vector2 { X: cx - 10.0 * s, Y: rule_y },
                    &lg,
                    1.2 * s,
                    None,
                );
            }
            if let Some(rg) = create_linear_grad(
                rt,
                (cx + 10.0 * s, rule_y),
                (ox + w * 0.86, rule_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.85) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(
                    Vector2 { X: cx + 10.0 * s, Y: rule_y },
                    Vector2 { X: ox + w * 0.86, Y: rule_y },
                    &rg,
                    1.2 * s,
                    None,
                );
            }
            let d_r = 3.2 * s;
            let diamond = [
                Vector2 { X: cx, Y: rule_y - d_r },
                Vector2 { X: cx + d_r, Y: rule_y },
                Vector2 { X: cx, Y: rule_y + d_r },
                Vector2 { X: cx - d_r, Y: rule_y },
            ];
            fill_polygon(rt, &diamond, &accent);

            let date_str = spaced_upper(&format!("{:02}  {}  {}", t.day, t.month_name, t.year));
            if let Some(tf_date) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                13.5 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_date.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &date_str,
                    &tf_date,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 72.0 * s,
                        right: ox + w,
                        bottom: oy + 102.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }

            let time_str = if ampm.is_empty() {
                format!("—   {} : {}   —", hh, mm)
            } else {
                format!("—   {} : {}  {}   —", hh, mm, ampm)
            };
            if let Some(tf_tm) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                16.5 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_tm.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &time_str,
                    &tf_tm,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 104.0 * s,
                        right: ox + w,
                        bottom: oy + 138.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        RainmeterSkinId::JaxEditorial => {
            // Iconic JaxCore Stacked Editorial: glowing vertical gradient pillar with live
            // seconds orb + solid giant Morganite hours + outlined hollow thin minutes + date tag
            let bar_x = ox + 18.0 * s;
            let bar_y0 = oy + 14.0 * s;
            let bar_y1 = oy + h - 14.0 * s;
            if let Some(bar_grad) = create_linear_grad(
                rt,
                (bar_x, bar_y0),
                (bar_x, bar_y1),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.65, color: col_rgb(cfg.color_rgb, alpha * 0.72) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.12) },
                ],
            ) {
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bar_x - 2.2 * s,
                        top: bar_y0,
                        right: bar_x + 2.2 * s,
                        bottom: bar_y1,
                    },
                    radiusX: 2.2 * s,
                    radiusY: 2.2 * s,
                };
                rt.FillRoundedRectangle(&rr, &bar_grad);
            }
            // Live seconds luminous bead sliding down the vertical pillar
            let sec_frac = (t.second as f32 / 60.0).clamp(0.0, 1.0);
            let bead_y = bar_y0 + sec_frac * (bar_y1 - bar_y0);
            if let Some(gl) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.35)) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: bar_x, Y: bead_y },
                        radiusX: 7.0 * s,
                        radiusY: 7.0 * s,
                    },
                    &gl,
                );
            }
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: bar_x, Y: bead_y },
                    radiusX: 3.4 * s,
                    radiusY: 3.4 * s,
                },
                &accent,
            );

            // Solid towering bold hours
            if let Some(tf_hr) = make_resolved_tf(
                dw,
                custom_fonts,
                &tall_fams,
                84.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_hr.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &hh,
                    &tf_hr,
                    D2D_RECT_F {
                        left: ox + 34.0 * s,
                        top: oy + 2.0 * s,
                        right: ox + 178.0 * s,
                        bottom: oy + 88.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            // Crisp ultra-light accent minutes directly below bold white hours
            if let Some(tf_min) = make_resolved_tf(
                dw,
                custom_fonts,
                &tall_fams,
                84.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_min.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &mm,
                    &tf_min,
                    D2D_RECT_F {
                        left: ox + 34.0 * s,
                        top: oy + 78.0 * s,
                        right: ox + 178.0 * s,
                        bottom: oy + 166.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    false,
                );
            }

            // Editorial right column: AM/PM badge, weekday, month/day, live seconds
            let col_x = ox + 136.0 * s;
            if !ampm.is_empty() {
                let pill_r = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: col_x,
                        top: oy + 24.0 * s,
                        right: col_x + 42.0 * s,
                        bottom: oy + 44.0 * s,
                    },
                    radiusX: 10.0 * s,
                    radiusY: 10.0 * s,
                };
                rt.DrawRoundedRectangle(&pill_r, &accent, 1.15 * s, None);
                if let Some(tf_ap) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &display_fams,
                    10.5 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(rt, ampm, &tf_ap, pill_r.rect, &accent, None, s, false);
                }
            }
            if let Some(tf_wd) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                16.0 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_wd.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &t.weekday_name.to_uppercase(),
                    &tf_wd,
                    D2D_RECT_F {
                        left: col_x,
                        top: oy + 52.0 * s,
                        right: ox + w - 4.0 * s,
                        bottom: oy + 76.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            rt.DrawLine(
                Vector2 { X: col_x, Y: oy + 80.0 * s },
                Vector2 { X: col_x + 56.0 * s, Y: oy + 80.0 * s },
                &ink_dim,
                1.0 * s,
                None,
            );
            let mon_short = t.month_name.get(..3).unwrap_or(t.month_name);
            let md = format!("{} {:02}", mon_short.to_uppercase(), t.day);
            if let Some(tf_md) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                14.5 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &md,
                    &tf_md,
                    D2D_RECT_F {
                        left: col_x,
                        top: oy + 86.0 * s,
                        right: ox + w - 4.0 * s,
                        bottom: oy + 112.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
            let sec_txt = format!(":{:02}", t.second);
            if let Some(tf_sec) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                22.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &sec_txt,
                    &tf_sec,
                    D2D_RECT_F {
                        left: col_x,
                        top: oy + 116.0 * s,
                        right: ox + w - 4.0 * s,
                        bottom: oy + 148.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        RainmeterSkinId::AestheticScript => {
            // Iconic Ageo / Sonder Calligraphy: Giant translucent Morganite watermark day number
            // (`01`) behind sweeping hand-lettered `Tuesday Night` calligraphy weekday, flanked by
            // delicate wing rules, thin tracked date, and crisp digital clock!
            let day_num = format!("{:02}", t.day);
            if let Some(tf_ghost) = make_resolved_tf(
                dw,
                custom_fonts,
                &tall_fams,
                132.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_ghost.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Some(ghost_br) = solid(rt, col_rgb(cfg.color_rgb, alpha * 0.22)) {
                    let wg = to_wide_no_nul(&day_num);
                    rt.DrawText(
                        &wg,
                        &tf_ghost,
                        &D2D_RECT_F {
                            left: ox,
                            top: oy - 10.0 * s,
                            right: ox + w,
                            bottom: oy + 126.0 * s,
                        },
                        &ghost_br,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }

            // Sweeping Tuesday Night calligraphy weekday layered right across the watermark
            if let Some(tf_scr) = make_resolved_tf(
                dw,
                custom_fonts,
                &script_fams,
                64.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_scr.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    t.weekday_name,
                    &tf_scr,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 10.0 * s,
                        right: ox + w,
                        bottom: oy + 108.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    false,
                );
            }

            // Whisper-thin centered time + spaced month/year below
            let time_s = if ampm.is_empty() {
                format!("{}:{}", hh, mm)
            } else {
                format!("{}:{} {}", hh, mm, ampm)
            };
            let mon_short = t.month_name.get(..3).unwrap_or(t.month_name);
            let sub_line = spaced_upper(&format!(
                "{}  •  {} {}",
                time_s, mon_short, t.year
            ));
            if let Some(tf_sub) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                13.0 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_sub.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &sub_line,
                    &tf_sub,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 118.0 * s,
                        right: ox + w,
                        bottom: oy + 150.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }

            // Delicate horizontal wing ticks framing the bottom meta line
            let ly = oy + 134.0 * s;
            rt.DrawLine(
                Vector2 { X: ox + 30.0 * s, Y: ly },
                Vector2 { X: ox + 78.0 * s, Y: ly },
                &ink_dim,
                1.0 * s,
                None,
            );
            rt.DrawLine(
                Vector2 { X: ox + w - 78.0 * s, Y: ly },
                Vector2 { X: ox + w - 30.0 * s, Y: ly },
                &ink_dim,
                1.0 * s,
                None,
            );
        }

        RainmeterSkinId::SwissTypoBar => {
            // Simple Epoca Analog-Digital Hybrid: minimal floating vector analog clock
            // on the left + gradient vertical hairline + bold tall time & tracked date on right
            let dial_r = 46.0 * s;
            let dcx = ox + 58.0 * s;
            let dcy = oy + h * 0.5;

            // Whisper-soft translucent face sheen + outer precision ring
            if let Some(sh) = sh_ref {
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: dcx, Y: dcy + 2.0 * s },
                        radiusX: dial_r,
                        radiusY: dial_r,
                    },
                    sh,
                    2.0 * s,
                    None,
                );
            }
            if let Some(face_tint) = solid(rt, rgba_u8(0, 0, 0, alpha * 0.14)) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: dcx, Y: dcy },
                        radiusX: dial_r,
                        radiusY: dial_r,
                    },
                    &face_tint,
                );
            }
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: dcx, Y: dcy },
                    radiusX: dial_r,
                    radiusY: dial_r,
                },
                &ink_soft,
                1.4 * s,
                None,
            );

            // 12 precision ticks (cardinals highlighted in accent)
            for idx in 0..12usize {
                let ang = (idx as f32 / 12.0) * TAU - FRAC_PI_2;
                let is_card = idx % 3 == 0;
                let r_in = dial_r - if is_card { 8.5 * s } else { 4.8 * s };
                let r_out = dial_r - 2.0 * s;
                rt.DrawLine(
                    Vector2 { X: dcx + ang.cos() * r_in, Y: dcy + ang.sin() * r_in },
                    Vector2 { X: dcx + ang.cos() * r_out, Y: dcy + ang.sin() * r_out },
                    if is_card { &accent } else { &ink_dim },
                    if is_card { 1.9 * s } else { 1.0 * s },
                    None,
                );
            }

            // Sweeping hour, minute, and glowing accent second hands
            let sec_f = t.second as f32 + (live.anim_phase.fract() * 0.0);
            let min_f = t.minute as f32 + sec_f / 60.0;
            let hr_f = (t.hour % 12) as f32 + min_f / 60.0;
            let hr_ang = (hr_f / 12.0) * TAU - FRAC_PI_2;
            let min_ang = (min_f / 60.0) * TAU - FRAC_PI_2;
            let sec_ang = (sec_f / 60.0) * TAU - FRAC_PI_2;

            rt.DrawLine(
                Vector2 { X: dcx, Y: dcy },
                Vector2 {
                    X: dcx + hr_ang.cos() * (dial_r * 0.50),
                    Y: dcy + hr_ang.sin() * (dial_r * 0.50),
                },
                &ink,
                2.8 * s,
                None,
            );
            rt.DrawLine(
                Vector2 { X: dcx, Y: dcy },
                Vector2 {
                    X: dcx + min_ang.cos() * (dial_r * 0.72),
                    Y: dcy + min_ang.sin() * (dial_r * 0.72),
                },
                &ink,
                1.9 * s,
                None,
            );
            rt.DrawLine(
                Vector2 {
                    X: dcx - sec_ang.cos() * (dial_r * 0.16),
                    Y: dcy - sec_ang.sin() * (dial_r * 0.16),
                },
                Vector2 {
                    X: dcx + sec_ang.cos() * (dial_r * 0.80),
                    Y: dcy + sec_ang.sin() * (dial_r * 0.80),
                },
                &accent,
                1.15 * s,
                None,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: dcx, Y: dcy },
                    radiusX: 3.2 * s,
                    radiusY: 3.2 * s,
                },
                &accent,
            );

            // Gradient vertical divider rule
            let div_x = ox + 124.0 * s;
            if let Some(dg) = create_linear_grad(
                rt,
                (div_x, oy + 16.0 * s),
                (div_x, oy + h - 16.0 * s),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.color_rgb, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: col_rgb(cfg.accent_rgb, alpha * 0.75) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.color_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(
                    Vector2 { X: div_x, Y: oy + 16.0 * s },
                    Vector2 { X: div_x, Y: oy + h - 16.0 * s },
                    &dg,
                    1.3 * s,
                    None,
                );
            }

            // Crisp right-side digital readout + weekday + date
            let tx = ox + 142.0 * s;
            let tm_str = format!("{}:{}", hh, mm);
            if let Some(tf_tm) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                46.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_tm.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &tm_str,
                    &tf_tm,
                    D2D_RECT_F {
                        left: tx,
                        top: oy + 16.0 * s,
                        right: ox + w - 4.0 * s,
                        bottom: oy + 76.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            if !ampm.is_empty() {
                if let Some(tf_ap) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &display_fams,
                    12.5 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        ampm,
                        &tf_ap,
                        D2D_RECT_F {
                            left: tx + 132.0 * s,
                            top: oy + 32.0 * s,
                            right: ox + w - 4.0 * s,
                            bottom: oy + 58.0 * s,
                        },
                        &accent,
                        sh_ref,
                        s,
                        false,
                    );
                }
            }
            let mon_short = t.month_name.get(..3).unwrap_or(t.month_name);
            let wd_line = spaced_upper(&format!("{}, {} {:02}", t.weekday_name, mon_short, t.day));
            if let Some(tf_dt) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.8 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_dt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &wd_line,
                    &tf_dt,
                    D2D_RECT_F {
                        left: tx + 2.0 * s,
                        top: oy + 78.0 * s,
                        right: ox + w - 4.0 * s,
                        bottom: oy + 106.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        RainmeterSkinId::CleartextMusic => {
            // Authentic Rainmeter Cleartext: audio-reactive left accent bar, live 3-bar EQ pulse,
            // pure bold title + ultra-light artist, hairline live progress shimmer, and hover-only
            // minimal transport controls!
            let energy = sample_band(live.bands, 0.32, live.anim_phase, live.is_preview);
            let bar_h = (52.0 + energy * 18.0) * s;
            let bar_top = oy + 10.0 * s + (70.0 * s - bar_h) * 0.5;
            if let Some(bg) = create_linear_grad(
                rt,
                (ox + 6.0 * s, bar_top),
                (ox + 6.0 * s, bar_top + bar_h),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.color_rgb, alpha * 0.55) },
                ],
            ) {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: ox + 4.0 * s,
                            top: bar_top,
                            right: ox + 7.2 * s,
                            bottom: bar_top + bar_h,
                        },
                        radiusX: 1.6 * s,
                        radiusY: 1.6 * s,
                    },
                    &bg,
                );
            }

            // Tiny 3-bar live playing indicator next to "NOW PLAYING"
            let eq_x = ox + 16.0 * s;
            let eq_base_y = oy + 18.0 * s;
            for b in 0..3usize {
                let lv = if live.media.is_playing || live.is_preview {
                    sample_band(live.bands, 0.2 + b as f32 * 0.3, live.anim_phase + b as f32 * 0.8, live.is_preview)
                } else {
                    0.22
                };
                let bh = (3.0 + lv * 8.0) * s;
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: eq_x + (b as f32) * 3.8 * s,
                            top: eq_base_y - bh,
                            right: eq_x + (b as f32) * 3.8 * s + 2.2 * s,
                            bottom: eq_base_y,
                        },
                        radiusX: 1.1 * s,
                        radiusY: 1.1 * s,
                    },
                    &accent,
                );
            }

            let status = if live.media.is_playing || live.is_preview {
                "N O W   P L A Y I N G"
            } else {
                "P A U S E D"
            };
            if let Some(tf_st) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                8.8 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    status,
                    &tf_st,
                    D2D_RECT_F {
                        left: ox + 32.0 * s,
                        top: oy + 6.0 * s,
                        right: ox + w - 6.0 * s,
                        bottom: oy + 22.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    true,
                );
            }

            let title = if live.media.title.trim().is_empty() {
                "Midnight Skyline"
            } else {
                live.media.title.trim()
            };
            let artist = if live.media.artist.trim().is_empty() {
                "Autumn Lo-Fi Radio"
            } else {
                live.media.artist.trim()
            };
            if let Some(tf_ti) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                21.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_ti.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    title,
                    &tf_ti,
                    D2D_RECT_F {
                        left: ox + 16.0 * s,
                        top: oy + 20.0 * s,
                        right: ox + w - 6.0 * s,
                        bottom: oy + 46.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(tf_ar) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                13.5 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_ar.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    artist,
                    &tf_ar,
                    D2D_RECT_F {
                        left: ox + 16.0 * s,
                        top: oy + 45.0 * s,
                        right: ox + w - 6.0 * s,
                        bottom: oy + 65.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }

            // Hairline progress shimmer or hover-only transport controls
            let show_controls = live.is_hovered || live.hover_btn.is_some() || live.is_preview;
            if show_controls {
                if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::CleartextMusic) {
                    draw_transport_icons(
                        rt,
                        rects,
                        ox,
                        oy,
                        s,
                        live.media.is_playing || live.is_preview,
                        live.hover_btn,
                        &ink_soft,
                        &accent,
                        sh_ref,
                    );
                }
            } else {
                // Pure borderless shimmer track bar at rest
                let py = oy + 76.0 * s;
                let track_w = (w - 34.0 * s).max(40.0 * s);
                rt.DrawLine(
                    Vector2 { X: ox + 16.0 * s, Y: py },
                    Vector2 { X: ox + 16.0 * s + track_w, Y: py },
                    &ink_dim,
                    1.2 * s,
                    None,
                );
                let prog = (live.anim_phase * 0.045).fract();
                rt.DrawLine(
                    Vector2 { X: ox + 16.0 * s, Y: py },
                    Vector2 { X: ox + 16.0 * s + track_w * prog, Y: py },
                    &accent,
                    1.8 * s,
                    None,
                );
            }
        }

        RainmeterSkinId::VinylMinimal => {
            // Iconic Rainmeter Vinyl Sleeve: Square album cover sleeve on the left with a
            // rotating grooved vinyl disc half-peeking out the right edge of the sleeve +
            // delicate metallic tonearm + crisp borderless track typography!
            let sleeve_sz = 92.0 * s;
            let sleeve_x = ox + 8.0 * s;
            let sleeve_y = oy + 14.0 * s;
            let disc_r = 43.0 * s;
            let disc_cx = sleeve_x + sleeve_sz + 6.0 * s;
            let disc_cy = sleeve_y + sleeve_sz * 0.5;
            let spin_rad = if live.media.is_playing || live.is_preview {
                live.anim_phase * 1.15
            } else {
                0.35
            };

            // 1. Rotating vinyl disc peeking out from behind right edge of album sleeve
            if let Some(sh) = sh_ref {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: disc_cx + 1.5 * s, Y: disc_cy + 3.5 * s },
                        radiusX: disc_r,
                        radiusY: disc_r,
                    },
                    sh,
                );
            }
            if let Some(vinyl_br) = solid(rt, rgba_u8(14, 15, 19, alpha * 0.98)) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: disc_cx, Y: disc_cy },
                        radiusX: disc_r,
                        radiusY: disc_r,
                    },
                    &vinyl_br,
                );
            }
            // Concentric vinyl micro-grooves
            if let Some(gr_br) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.11)) {
                for g in [0.88f32, 0.76, 0.64, 0.52] {
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: disc_cx, Y: disc_cy },
                            radiusX: disc_r * g,
                            radiusY: disc_r * g,
                        },
                        &gr_br,
                        0.85 * s,
                        None,
                    );
                }
            }
            // Rotating specular sheen highlights on vinyl grooves
            if let Some(sp_br) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.24)) {
                for base_a in [spin_rad, spin_rad + PI] {
                    draw_arc_segments(rt, disc_cx, disc_cy, disc_r * 0.72, base_a, 0.58, 6, &sp_br, 2.2 * s);
                }
            }
            // Colored center record label + spindle hole
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: disc_cx, Y: disc_cy },
                    radiusX: disc_r * 0.33,
                    radiusY: disc_r * 0.33,
                },
                &accent,
            );
            if let Some(hole) = solid(rt, rgba_u8(12, 12, 16, alpha)) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: disc_cx, Y: disc_cy },
                        radiusX: 3.2 * s,
                        radiusY: 3.2 * s,
                    },
                    &hole,
                );
            }

            // 2. Square Album Sleeve on top-left overlapping the left half of the vinyl disc
            let sleeve_r = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: sleeve_x,
                    top: sleeve_y,
                    right: sleeve_x + sleeve_sz,
                    bottom: sleeve_y + sleeve_sz,
                },
                radiusX: 6.0 * s,
                radiusY: 6.0 * s,
            };
            if let Some(sh) = sh_ref {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: sleeve_x + 2.0 * s,
                            top: sleeve_y + 4.0 * s,
                            right: sleeve_x + sleeve_sz + 2.0 * s,
                            bottom: sleeve_y + sleeve_sz + 4.0 * s,
                        },
                        radiusX: 6.0 * s,
                        radiusY: 6.0 * s,
                    },
                    sh,
                );
            }
            if let Some(bmp) = live.cover_bmp {
                let bmp_sz = bmp.GetSize();
                if bmp_sz.width > 1.0 && bmp_sz.height > 1.0 {
                    let sc = (sleeve_sz / bmp_sz.width).max(sleeve_sz / bmp_sz.height);
                    let props = D2D1_BITMAP_BRUSH_PROPERTIES {
                        extendModeX: D2D1_EXTEND_MODE_CLAMP,
                        extendModeY: D2D1_EXTEND_MODE_CLAMP,
                        interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    };
                    let bprops = D2D1_BRUSH_PROPERTIES {
                        opacity: alpha,
                        transform: Matrix3x2::scale(sc, sc)
                            * Matrix3x2::translation(
                                sleeve_x + (sleeve_sz - bmp_sz.width * sc) * 0.5,
                                sleeve_y + (sleeve_sz - bmp_sz.height * sc) * 0.5,
                            ),
                    };
                    if let Ok(bbr) = rt.CreateBitmapBrush(Some(bmp), Some(&props), Some(&bprops)) {
                        rt.FillRoundedRectangle(&sleeve_r, &bbr);
                    }
                }
            } else if let Some(cov_grad) = create_linear_grad(
                rt,
                (sleeve_x, sleeve_y),
                (sleeve_x + sleeve_sz, sleeve_y + sleeve_sz),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.92) },
                    D2D1_GRADIENT_STOP { position: 0.55, color: rgba_u8(38, 30, 56, alpha * 0.96) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(16, 18, 28, alpha * 0.98) },
                ],
            ) {
                rt.FillRoundedRectangle(&sleeve_r, &cov_grad);
                // Minimalist geometric cover motif inside fallback sleeve
                if let Some(m_br) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.24)) {
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 {
                                X: sleeve_x + sleeve_sz * 0.5,
                                Y: sleeve_y + sleeve_sz * 0.5,
                            },
                            radiusX: 22.0 * s,
                            radiusY: 22.0 * s,
                        },
                        &m_br,
                        1.4 * s,
                        None,
                    );
                }
            }
            if let Some(rim) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.24)) {
                rt.DrawRoundedRectangle(&sleeve_r, &rim, 1.0 * s, None);
            }

            // 3. Delicate metallic tonearm resting onto the vinyl grooves
            let pivot_x = disc_cx + disc_r - 4.0 * s;
            let pivot_y = sleeve_y + 4.0 * s;
            let tip_x = disc_cx + disc_r * 0.56;
            let tip_y = disc_cy + 14.0 * s;
            if let Some(arm_br) = solid(rt, rgba_u8(226, 230, 238, alpha * 0.86)) {
                rt.DrawLine(
                    Vector2 { X: pivot_x, Y: pivot_y },
                    Vector2 { X: tip_x, Y: tip_y },
                    &arm_br,
                    1.5 * s,
                    None,
                );
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: pivot_x, Y: pivot_y },
                        radiusX: 3.4 * s,
                        radiusY: 3.4 * s,
                    },
                    &arm_br,
                );
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: tip_x - 2.5 * s,
                            top: tip_y - 2.0 * s,
                            right: tip_x + 2.5 * s,
                            bottom: tip_y + 3.0 * s,
                        },
                        radiusX: 1.0 * s,
                        radiusY: 1.0 * s,
                    },
                    &accent,
                );
            }

            // 4. Right side: clean borderless title, artist & hover-reveal controls
            let tx = ox + 156.0 * s;
            let title = if live.media.title.trim().is_empty() {
                "Sunset Tape"
            } else {
                live.media.title.trim()
            };
            let artist = if live.media.artist.trim().is_empty() {
                "Vinyl Sessions"
            } else {
                live.media.artist.trim()
            };
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                19.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    title,
                    &tf_t,
                    D2D_RECT_F {
                        left: tx,
                        top: oy + 20.0 * s,
                        right: ox + w - 4.0 * s,
                        bottom: oy + 46.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(tf_a) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                13.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_a.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    artist,
                    &tf_a,
                    D2D_RECT_F {
                        left: tx,
                        top: oy + 46.0 * s,
                        right: ox + w - 4.0 * s,
                        bottom: oy + 66.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            if live.is_hovered || live.hover_btn.is_some() || live.is_preview {
                if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::VinylMinimal) {
                    draw_transport_icons(
                        rt,
                        rects,
                        ox,
                        oy,
                        s,
                        live.media.is_playing || live.is_preview,
                        live.hover_btn,
                        &ink_soft,
                        &accent,
                        sh_ref,
                    );
                }
            } else {
                // Subtle equalizer accent bar at rest
                rt.DrawLine(
                    Vector2 { X: tx, Y: oy + 82.0 * s },
                    Vector2 { X: tx + 86.0 * s, Y: oy + 82.0 * s },
                    &accent,
                    1.5 * s,
                    None,
                );
            }
        }

        RainmeterSkinId::VisBubbleRing => {
            // Iconic VisBubble: 64 gradient radial bars, pulsing inner halo aura,
            // thin precision base ring, and floating outer gravity peak orbs!
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;
            let base_r = 62.0 * s;
            let max_bar = 48.0 * s;
            let count = 64usize;

            let bass = sample_band(live.bands, 0.12, live.anim_phase, live.is_preview);
            // Soft radial inner atmosphere glow reacting to bass
            if let Some(aura) = solid(rt, col_rgb(cfg.accent_rgb, alpha * (0.08 + bass * 0.14))) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy },
                        radiusX: base_r * (0.86 + bass * 0.14),
                        radiusY: base_r * (0.86 + bass * 0.14),
                    },
                    &aura,
                );
            }
            // Inner crisp harmonic ring
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: base_r - 2.0 * s,
                    radiusY: base_r - 2.0 * s,
                },
                &ink_dim,
                1.25 * s,
                None,
            );
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: base_r * (0.72 + bass * 0.08),
                    radiusY: base_r * (0.72 + bass * 0.08),
                },
                &accent,
                0.9 * s,
                None,
            );

            let stroke_style = rt.GetFactory().ok().and_then(|f| {
                f.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        ..Default::default()
                    },
                    None,
                )
                .ok()
            });

            for i in 0..count {
                let frac = i as f32 / count as f32;
                let ang = frac * TAU - FRAC_PI_2;
                let sym = (1.0 - (frac * 2.0 - 1.0).abs()).clamp(0.0, 1.0);
                let amp = sample_band(live.bands, sym, live.anim_phase, live.is_preview);
                let len = (5.0 * s) + amp * max_bar;
                let p0 = Vector2 {
                    X: cx + ang.cos() * base_r,
                    Y: cy + ang.sin() * base_r,
                };
                let p1 = Vector2 {
                    X: cx + ang.cos() * (base_r + len),
                    Y: cy + ang.sin() * (base_r + len),
                };
                if let Some(sh) = sh_ref {
                    rt.DrawLine(
                        Vector2 { X: p0.X, Y: p0.Y + 1.5 * s },
                        Vector2 { X: p1.X, Y: p1.Y + 1.5 * s },
                        sh,
                        2.6 * s,
                        stroke_style.as_ref(),
                    );
                }
                if let Some(bar_br) = solid(rt, lerp_rgb(cfg.accent_rgb, cfg.color_rgb, sym, alpha * (0.68 + amp * 0.32))) {
                    rt.DrawLine(p0, p1, &bar_br, 2.5 * s, stroke_style.as_ref());
                }
                // Floating peak orb hovering cleanly beyond every 2nd bar
                if i % 2 == 0 {
                    let peak_r = base_r + len + 6.5 * s;
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 {
                                X: cx + ang.cos() * peak_r,
                                Y: cy + ang.sin() * peak_r,
                            },
                            radiusX: 1.55 * s,
                            radiusY: 1.55 * s,
                        },
                        &ink,
                    );
                }
            }
        }

        RainmeterSkinId::LanoSpectrum => {
            // Iconic Fountain of Colors / Lano Bars: 48 smooth gradient rounded bars,
            // bright floating peak-hold caps, hairline horizon, and soft downward reflection!
            let count = 48usize;
            let gap = 3.2 * s;
            let bar_w = ((w - 16.0 * s - gap * (count - 1) as f32) / count as f32).max(2.6 * s);
            let base_y = oy + h * 0.72;
            let max_up = h * 0.60;
            let max_ref = h * 0.22;

            // Hairline luminous horizon rule
            if let Some(hg) = create_linear_grad(
                rt,
                (ox, base_y),
                (ox + w, base_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.color_rgb, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: col_rgb(cfg.accent_rgb, alpha * 0.55) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.color_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(
                    Vector2 { X: ox + 4.0 * s, Y: base_y },
                    Vector2 { X: ox + w - 4.0 * s, Y: base_y },
                    &hg,
                    1.0 * s,
                    None,
                );
            }

            for i in 0..count {
                let frac = i as f32 / (count - 1) as f32;
                let amp = sample_band(live.bands, frac, live.anim_phase, live.is_preview);
                let bh = (5.0 * s) + amp * max_up;
                let bx = ox + 8.0 * s + (i as f32) * (bar_w + gap);
                let c_top = lerp_rgb(cfg.accent_rgb, cfg.color_rgb, frac, alpha * 0.96);
                let c_bot = lerp_rgb(cfg.color_rgb, cfg.accent_rgb, frac, alpha * 0.65);

                if let Some(bg) = create_linear_grad(
                    rt,
                    (bx, base_y - bh),
                    (bx, base_y),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: c_top },
                        D2D1_GRADIENT_STOP { position: 1.0, color: c_bot },
                    ],
                ) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: bx,
                                top: base_y - bh,
                                right: bx + bar_w,
                                bottom: base_y - 1.0 * s,
                            },
                            radiusX: bar_w * 0.45,
                            radiusY: bar_w * 0.45,
                        },
                        &bg,
                    );
                }

                // Bright floating peak-hold cap
                let cap_y = base_y - bh - (4.5 + (1.0 - amp) * 3.0) * s;
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: bx,
                            top: cap_y - 2.2 * s,
                            right: bx + bar_w,
                            bottom: cap_y,
                        },
                        radiusX: 1.1 * s,
                        radiusY: 1.1 * s,
                    },
                    &ink,
                );

                // Soft mirrored downward horizon reflection
                let ref_h = (amp * max_ref).max(2.0 * s);
                if let Some(rb) = solid(rt, lerp_rgb(cfg.accent_rgb, cfg.color_rgb, frac, alpha * 0.22)) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: bx,
                                top: base_y + 2.0 * s,
                                right: bx + bar_w,
                                bottom: base_y + 2.0 * s + ref_h,
                            },
                            radiusX: bar_w * 0.4,
                            radiusY: bar_w * 0.4,
                        },
                        &rb,
                    );
                }
            }
        }

        RainmeterSkinId::WaveRibbon => {
            // Iconic Ocean Wave: Three layered filled silk-gradient wave curtains with luminous
            // crests reacting smoothly to live audio!
            let segs = 60usize;
            let base_y = oy + h * 0.86;
            let layers: [(f32, f32, f32, u32, f32); 3] = [
                (0.55, 0.72, 1.8, cfg.color_rgb, 0.16),
                (0.82, 0.88, 0.85, cfg.accent_rgb, 0.24),
                (1.00, 1.00, 0.0, cfg.accent_rgb, 0.36),
            ];
            for (li, &(amp_mul, freq_mul, ph_off, tint_rgb, fill_a)) in layers.iter().enumerate() {
                let mut poly: Vec<Vector2> = Vec::with_capacity(segs + 3);
                let mut crest: Vec<Vector2> = Vec::with_capacity(segs + 1);
                poly.push(Vector2 { X: ox + 6.0 * s, Y: base_y });
                for i in 0..=segs {
                    let frac = i as f32 / segs as f32;
                    let env = (frac * PI).sin().powf(0.55);
                    let amp = sample_band(live.bands, frac, live.anim_phase + ph_off, live.is_preview);
                    let ripple = (frac * 10.5 * freq_mul - live.anim_phase * 2.1 + ph_off).sin() * 0.28 + 0.72;
                    let y = base_y - (amp * amp_mul * ripple * env * (h * 0.74));
                    let pt = Vector2 { X: ox + 6.0 * s + frac * (w - 12.0 * s), Y: y };
                    poly.push(pt);
                    crest.push(pt);
                }
                poly.push(Vector2 { X: ox + w - 6.0 * s, Y: base_y });

                if let Some(grad) = create_linear_grad(
                    rt,
                    (ox, oy + h * 0.12),
                    (ox, base_y),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(tint_rgb, alpha * fill_a) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(tint_rgb, 0.0) },
                    ],
                ) {
                    fill_polygon(rt, &poly, &grad);
                }

                // Luminous crest ribbon line
                let line_a = if li == 2 { 0.96 } else if li == 1 { 0.56 } else { 0.34 };
                if let Some(lbr) = solid(rt, col_rgb(if li == 2 { cfg.color_rgb } else { tint_rgb }, alpha * line_a)) {
                    for pair in crest.windows(2) {
                        rt.DrawLine(
                            pair[0],
                            pair[1],
                            &lbr,
                            if li == 2 { 2.2 * s } else { 1.3 * s },
                            None,
                        );
                    }
                }
            }
            // Delicate baseline shimmer
            rt.DrawLine(
                Vector2 { X: ox + 8.0 * s, Y: base_y },
                Vector2 { X: ox + w - 8.0 * s, Y: base_y },
                &ink_dim,
                0.9 * s,
                None,
            );
        }

        RainmeterSkinId::SonderWeather => {
            // Iconic Sonder Weather: Layered radiant sun + frosted multi-lobe vector cloud
            // silhouette + ultra-light giant temperature + crisp city & condition caption!
            let cond_low = live.weather_cond.to_ascii_lowercase();
            let is_rain = cond_low.contains("rain") || cond_low.contains("shower") || cond_low.contains("drizzle");
            let is_cloud = cond_low.contains("cloud") || cond_low.contains("overcast") || cond_low.contains("mist");

            let sun_cx = ox + 52.0 * s;
            let sun_cy = oy + 46.0 * s;

            // Radiant sun glow + delicate geometric rays
            if let Some(halo) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.24)) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: sun_cx, Y: sun_cy },
                        radiusX: 28.0 * s,
                        radiusY: 28.0 * s,
                    },
                    &halo,
                );
            }
            for k in 0..8usize {
                let ang = (k as f32 / 8.0) * TAU + live.anim_phase * 0.14;
                rt.DrawLine(
                    Vector2 {
                        X: sun_cx + ang.cos() * 17.5 * s,
                        Y: sun_cy + ang.sin() * 17.5 * s,
                    },
                    Vector2 {
                        X: sun_cx + ang.cos() * 23.0 * s,
                        Y: sun_cy + ang.sin() * 23.0 * s,
                    },
                    &accent,
                    1.6 * s,
                    None,
                );
            }
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: sun_cx, Y: sun_cy },
                    radiusX: 13.5 * s,
                    radiusY: 13.5 * s,
                },
                &accent,
            );

            // Layered frosted vector cloud overlapping lower-left of sun (shown on cloudy/rain/preview)
            if is_cloud || is_rain || live.is_preview || !cond_low.contains("clear") {
                if let Some(cld_sh) = solid(rt, rgba_u8(0, 0, 0, alpha * 0.25)) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: ox + 22.0 * s,
                                top: oy + 54.0 * s,
                                right: ox + 76.0 * s,
                                bottom: oy + 76.0 * s,
                            },
                            radiusX: 11.0 * s,
                            radiusY: 11.0 * s,
                        },
                        &cld_sh,
                    );
                }
                if let Some(cld_br) = solid(rt, col_rgb(cfg.color_rgb, alpha * 0.90)) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: ox + 40.0 * s, Y: oy + 56.0 * s },
                            radiusX: 14.0 * s,
                            radiusY: 14.0 * s,
                        },
                        &cld_br,
                    );
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: ox + 56.0 * s, Y: oy + 59.0 * s },
                            radiusX: 11.5 * s,
                            radiusY: 11.5 * s,
                        },
                        &cld_br,
                    );
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: ox + 22.0 * s,
                                top: oy + 52.0 * s,
                                right: ox + 74.0 * s,
                                bottom: oy + 72.0 * s,
                            },
                            radiusX: 10.0 * s,
                            radiusY: 10.0 * s,
                        },
                        &cld_br,
                    );
                }
            }
            if is_rain {
                for r_i in 0..3usize {
                    let rx = ox + (34.0 + r_i as f32 * 13.0) * s;
                    let drop_t = (live.anim_phase * 1.4 + r_i as f32 * 0.35).fract();
                    let ry = oy + (75.0 + drop_t * 10.0) * s;
                    rt.DrawLine(
                        Vector2 { X: rx, Y: ry },
                        Vector2 { X: rx - 2.0 * s, Y: ry + 5.5 * s },
                        &accent,
                        1.5 * s,
                        None,
                    );
                }
            }

            // Ultra-light oversized temperature + crisp city & condition line
            let temp_str = format!("{}°", live.weather_temp_c.round() as i32);
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                52.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &temp_str,
                    &tf_t,
                    D2D_RECT_F {
                        left: ox + 90.0 * s,
                        top: oy + 12.0 * s,
                        right: ox + w - 4.0 * s,
                        bottom: oy + 76.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            let city = if live.weather_city.trim().is_empty() {
                "LOCAL"
            } else {
                live.weather_city.trim()
            };
            let cond = if live.weather_cond.trim().is_empty() {
                "Clear Sky"
            } else {
                live.weather_cond.trim()
            };
            rt.DrawLine(
                Vector2 { X: ox + 22.0 * s, Y: oy + 86.0 * s },
                Vector2 { X: ox + w - 18.0 * s, Y: oy + 86.0 * s },
                &ink_dim,
                0.9 * s,
                None,
            );
            let sub = format!("{}  •  {}", cond, city.to_uppercase());
            if let Some(tf_c) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.8 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_c.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &sub,
                    &tf_c,
                    D2D_RECT_F {
                        left: ox + 22.0 * s,
                        top: oy + 92.0 * s,
                        right: ox + w - 8.0 * s,
                        bottom: oy + 116.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
        }

        RainmeterSkinId::MinimalQuote => {
            // Iconic Origami Editorial: Oversized Morganite condensed day number (`01`) +
            // crisp glowing diagonal slash divider (`/`) + Georgia serif motto + tracked month/weekday
            let day_txt = format!("{:02}", t.day);
            if let Some(tf_dn) = make_resolved_tf(
                dw,
                custom_fonts,
                &tall_fams,
                84.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_dn.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &day_txt,
                    &tf_dn,
                    D2D_RECT_F {
                        left: ox + 10.0 * s,
                        top: oy + 4.0 * s,
                        right: ox + 106.0 * s,
                        bottom: oy + h - 4.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }

            // Bold diagonal architectural accent slash
            let slash_p0 = Vector2 { X: ox + 112.0 * s, Y: oy + h - 16.0 * s };
            let slash_p1 = Vector2 { X: ox + 138.0 * s, Y: oy + 16.0 * s };
            if let Some(sh) = sh_ref {
                rt.DrawLine(
                    Vector2 { X: slash_p0.X, Y: slash_p0.Y + 2.0 * s },
                    Vector2 { X: slash_p1.X, Y: slash_p1.Y + 2.0 * s },
                    sh,
                    2.6 * s,
                    None,
                );
            }
            rt.DrawLine(slash_p0, slash_p1, &accent, 2.5 * s, None);

            let quote = match t.hour {
                5..=11 => "Begin gently, create with clarity.",
                12..=17 => "Focus on what matters right now.",
                18..=21 => "Slow down and watch the horizon.",
                _ => "Quiet nights belong to dreamers.",
            };
            if let Some(tf_q) = make_resolved_tf(
                dw,
                custom_fonts,
                &serif_fams,
                21.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_q.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    quote,
                    &tf_q,
                    D2D_RECT_F {
                        left: ox + 150.0 * s,
                        top: oy + 16.0 * s,
                        right: ox + w - 8.0 * s,
                        bottom: oy + 56.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    true,
                );
            }
            let tag = spaced_upper(&format!("{}  •  {} {}", t.weekday_name, t.month_name, t.year));
            if let Some(tf_tag) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.0 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_tag.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &tag,
                    &tf_tag,
                    D2D_RECT_F {
                        left: ox + 152.0 * s,
                        top: oy + 56.0 * s,
                        right: ox + w - 8.0 * s,
                        bottom: oy + 84.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    true,
                );
            }
        }

        RainmeterSkinId::CleanSysLine => {
            // Iconic CircuitousTwo Frameless Circular Telemetry Rings:
            // Three sleek 270° circular progress arc gauges side-by-side (`CPU`, `RAM`, `BAT`)
            // with luminous progress tip orbs — zero card box!
            let gauges: [(&str, f32); 3] = [
                ("CPU", live.cpu_pct.clamp(0.0, 100.0)),
                ("RAM", live.ram_pct.clamp(0.0, 100.0)),
                ("BAT", live.bat_pct.clamp(0.0, 100.0)),
            ];
            let radius = 34.0 * s;
            let start_rad = 135.0f32.to_radians();
            let full_sweep = 270.0f32.to_radians();

            for (idx, &(lbl, val)) in gauges.iter().enumerate() {
                let gcx = ox + (58.0 + (idx as f32) * 116.0) * s;
                let gcy = oy + 50.0 * s;
                let frac = (val / 100.0).clamp(0.02, 1.0);

                // Subtle shadow track + translucent background ring track
                if let Some(sh) = sh_ref {
                    draw_arc_segments(rt, gcx, gcy + 1.8 * s, radius, start_rad, full_sweep, 28, sh, 4.4 * s);
                }
                if let Some(trk) = solid(rt, col_rgb(cfg.color_rgb, alpha * 0.22)) {
                    draw_arc_segments(rt, gcx, gcy, radius, start_rad, full_sweep, 28, &trk, 3.6 * s);
                }

                // Active progress arc
                let prog_sweep = full_sweep * frac;
                let prog_col = lerp_rgb(cfg.accent_rgb, cfg.color_rgb, idx as f32 * 0.22, alpha * 0.98);
                if let Some(pbr) = solid(rt, prog_col) {
                    draw_arc_segments(
                        rt,
                        gcx,
                        gcy,
                        radius,
                        start_rad,
                        prog_sweep,
                        ((28.0 * frac).ceil() as usize).max(3),
                        &pbr,
                        4.2 * s,
                    );
                }

                // Luminous head orb at arc tip
                let tip_ang = start_rad + prog_sweep;
                let tx = gcx + tip_ang.cos() * radius;
                let ty = gcy + tip_ang.sin() * radius;
                if let Some(gl) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.36)) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: tx, Y: ty },
                            radiusX: 6.0 * s,
                            radiusY: 6.0 * s,
                        },
                        &gl,
                    );
                }
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: tx, Y: ty },
                        radiusX: 2.8 * s,
                        radiusY: 2.8 * s,
                    },
                    &ink,
                );

                // Crisp centered numeric percentage
                let pct_txt = format!("{}%", val.round() as i32);
                if let Some(tf_val) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &display_fams,
                    18.0 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        &pct_txt,
                        &tf_val,
                        D2D_RECT_F {
                            left: gcx - radius,
                            top: gcy - 14.0 * s,
                            right: gcx + radius,
                            bottom: gcy + 12.0 * s,
                        },
                        &ink,
                        sh_ref,
                        s,
                        false,
                    );
                }
                // Tracked bottom label resting inside the 90° bottom arc gap
                if let Some(tf_lbl) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &light_fams,
                    10.2 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        &spaced_upper(lbl),
                        &tf_lbl,
                        D2D_RECT_F {
                            left: gcx - radius,
                            top: gcy + 20.0 * s,
                            right: gcx + radius,
                            bottom: gcy + 40.0 * s,
                        },
                        &accent,
                        sh_ref,
                        s,
                        false,
                    );
                }
            }
        }

        // Flagship Collection (16 high-craft Rainmeter-inspired skins)
        RainmeterSkinId::AstrolabeHorology
        | RainmeterSkinId::FlipBoardSplit
        | RainmeterSkinId::TokyoKanjiPoster
        | RainmeterSkinId::CyberVisorHud
        | RainmeterSkinId::CassetteDeckRetro
        | RainmeterSkinId::GlassPrismPlayer
        | RainmeterSkinId::HiFiTurntable
        | RainmeterSkinId::NeonTapeRibbon
        | RainmeterSkinId::SolarEclipseCorona
        | RainmeterSkinId::AuroraSilkBorealis
        | RainmeterSkinId::PrismMirrorEQ
        | RainmeterSkinId::PolarRadarScope
        | RainmeterSkinId::AtmosphericWeather
        | RainmeterSkinId::TelemetryCockpit
        | RainmeterSkinId::CalendarRibbonWeek
        | RainmeterSkinId::SolarDaylightArc => {
            flagship::draw_flagship_skin(
                rt,
                dw,
                custom_fonts,
                id,
                cfg,
                ox,
                oy,
                s,
                live,
                &t,
                alpha,
                &ink,
                &ink_soft,
                &ink_dim,
                &accent,
                sh_ref,
            );
        }

        // Artisan Collector Collection (10 luxury handcrafted skins + 3 Pro Live Data Skins)
        RainmeterSkinId::TourbillonSkeleton
        | RainmeterSkinId::VacuumTubeVuPlayer
        | RainmeterSkinId::SapphireComplicationRings
        | RainmeterSkinId::KyotoCalligraphyClock
        | RainmeterSkinId::HinokiBrassWeatherFocus
        | RainmeterSkinId::ArashiyamaVinylDeck
        | RainmeterSkinId::OrbitalHorizonClock
        | RainmeterSkinId::MissionVitalsStack
        | RainmeterSkinId::OrbitalDriftSpectrum
        | RainmeterSkinId::PrismaticAuroraRibbons => {
            artisan::draw_artisan_skin(
                rt,
                dw,
                custom_fonts,
                id,
                cfg,
                ox,
                oy,
                s,
                live,
                &t,
                alpha,
                &ink,
                &ink_soft,
                &ink_dim,
                &accent,
                sh_ref,
            );
        }
    }
}
