//! Rainmeter-inspired frameless desktop skins (`Mond`, `JaxCore`, `Sonder`, `Simple Epoca`,
//! `Cleartext`, `Floating Vinyl`, `VisBubble`, `Lano Bars`, `Ocean Wave`, `Minimal Quote`,
//! `Simplic System`).
//!
//! Unlike boxed glass cards, every skin here floats directly over the wallpaper using pure
//! editorial typography, wide tracking, hairlines, subtle wallpaper drop-shadows, and clean
//! live vector audio/media elements. The exact same `draw_rainmeter_skin` entrypoint renders
//! on the live primary desktop, secondary monitor mirrors, and Studio `Custom` tab previews.

use std::f32::consts::{PI, TAU};

use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Brush, ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_BITMAP_BRUSH_PROPERTIES,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BRUSH_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_EXTRA_BOLD, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_WORD_WRAPPING_NO_WRAP,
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
        let r2 = D2D_RECT_F {
            left: rect.left,
            top: rect.top + 2.2 * s,
            right: rect.right,
            bottom: rect.bottom + 2.2 * s,
        };
        rt.DrawText(&w, tf, &r2, sh, opts, DWRITE_MEASURING_MODE_NATURAL);
    }
    rt.DrawText(&w, tf, &rect, ink, opts, DWRITE_MEASURING_MODE_NATURAL);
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
        (bands[i0] * (1.0 - frac) + bands[i1] * frac).clamp(0.04, 1.0)
    } else {
        // Gentle melodic idle breath so visualizers always look alive & inviting
        let bell = (norm_x * PI).sin().powf(0.65);
        let w1 = (norm_x * 9.5 - phase * 2.1).sin() * 0.5 + 0.5;
        let w2 = (norm_x * 16.0 + phase * 1.4).cos() * 0.5 + 0.5;
        let base = if is_preview { 0.24 } else { 0.12 };
        let amp = if is_preview { 0.68 } else { 0.22 };
        (base + amp * bell * (0.62 * w1 + 0.38 * w2)).clamp(0.06, 0.96)
    }
}

/// Returns logical hit rectangles `[Prev, PlayPause, Next]` inside `(0..lw, 0..lh)` for
/// interactive Rainmeter music skins (`CleartextMusic`, `VinylMinimal`).
pub fn rainmeter_media_button_rects(id: RainmeterSkinId) -> Option<[(f32, f32, f32, f32); 3]> {
    match id {
        RainmeterSkinId::CleartextMusic => Some([
            (4.0, 68.0, 32.0, 94.0),
            (38.0, 68.0, 66.0, 94.0),
            (72.0, 68.0, 100.0, 94.0),
        ]),
        RainmeterSkinId::VinylMinimal => Some([
            (116.0, 74.0, 144.0, 100.0),
            (150.0, 74.0, 178.0, 100.0),
            (184.0, 74.0, 212.0, 100.0),
        ]),
        _ => None,
    }
}

/// Hit-tests clickable transport controls (`0 = Prev, 1 = Play/Pause, 2 = Next`) in skin-local DIPs.
pub fn hit_rainmeter_skin_button(id: RainmeterSkinId, lx: f32, ly: f32) -> Option<u8> {
    let rects = rainmeter_media_button_rects(id)?;
    for (idx, &(x0, y0, x1, y1)) in rects.iter().enumerate() {
        if lx >= x0 && lx <= x1 && ly >= y0 && ly <= y1 {
            return Some(idx as u8);
        }
    }
    None
}

/// Draws a clean atmospheric scenic wallpaper backdrop inside Studio `Custom` preview cards
/// so each frameless Rainmeter skin is previewed floating directly over a scenic horizon.
pub unsafe fn draw_scenic_preview_backdrop(
    rt: &ID2D1RenderTarget,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    variant: usize,
) {
    let rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x0,
            top: y0,
            right: x1,
            bottom: y1,
        },
        radiusX: radius,
        radiusY: radius,
    };
    let (top_c, mid_c, bot_c, glow_c) = match variant % 6 {
        0 => (
            rgba_u8(16, 24, 44, 1.0),
            rgba_u8(34, 48, 76, 1.0),
            rgba_u8(20, 28, 42, 1.0),
            rgba_u8(245, 186, 108, 0.22),
        ),
        1 => (
            rgba_u8(22, 18, 36, 1.0),
            rgba_u8(62, 36, 62, 1.0),
            rgba_u8(22, 18, 28, 1.0),
            rgba_u8(255, 138, 98, 0.24),
        ),
        2 => (
            rgba_u8(12, 30, 34, 1.0),
            rgba_u8(24, 60, 62, 1.0),
            rgba_u8(14, 24, 28, 1.0),
            rgba_u8(112, 228, 194, 0.20),
        ),
        3 => (
            rgba_u8(18, 22, 34, 1.0),
            rgba_u8(42, 54, 82, 1.0),
            rgba_u8(16, 20, 30, 1.0),
            rgba_u8(122, 184, 255, 0.22),
        ),
        4 => (
            rgba_u8(28, 22, 18, 1.0),
            rgba_u8(72, 46, 30, 1.0),
            rgba_u8(20, 16, 14, 1.0),
            rgba_u8(252, 198, 112, 0.24),
        ),
        _ => (
            rgba_u8(14, 18, 26, 1.0),
            rgba_u8(30, 40, 56, 1.0),
            rgba_u8(12, 16, 24, 1.0),
            rgba_u8(164, 144, 255, 0.20),
        ),
    };
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: top_c },
        D2D1_GRADIENT_STOP { position: 0.56, color: mid_c },
        D2D1_GRADIENT_STOP { position: 1.0, color: bot_c },
    ];
    if let Some(grad) = create_linear_grad(rt, (x0, y0), (x0, y1), &stops) {
        rt.FillRoundedRectangle(&rr, &grad);
    } else if let Some(fb) = solid(rt, top_c) {
        rt.FillRoundedRectangle(&rr, &fb);
    }
    // Subtle scenic horizon glow orb
    if let Some(gb) = solid(rt, glow_c) {
        let w = x1 - x0;
        let h = y1 - y0;
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 {
                    X: x0 + w * (0.28 + ((variant % 3) as f32) * 0.22),
                    Y: y0 + h * 0.58,
                },
                radiusX: w * 0.34,
                radiusY: h * 0.30,
            },
            &gb,
        );
    }
    // Subtle dark lower ridge band for crisp bottom contrast
    let ridge_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: rgba_u8(6, 8, 14, 0.0),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: rgba_u8(6, 8, 14, 0.54),
        },
    ];
    if let Some(rg) = create_linear_grad(rt, (x0, y0 + (y1 - y0) * 0.45), (x0, y1), &ridge_stops) {
        rt.FillRoundedRectangle(&rr, &rg);
    }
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
            if let Some(hb) = solid(rt, rgba_u8(255, 255, 255, 0.14)) {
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
                // Prev: |<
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
                    rt.DrawLine(
                        Vector2 { X: x - 3.5 * s, Y: y - 5.2 * s },
                        Vector2 { X: x + 5.2 * s, Y: y },
                        b,
                        stroke,
                        None,
                    );
                    rt.DrawLine(
                        Vector2 { X: x + 5.2 * s, Y: y },
                        Vector2 { X: x - 3.5 * s, Y: y + 5.2 * s },
                        b,
                        stroke,
                        None,
                    );
                    rt.DrawLine(
                        Vector2 { X: x - 3.5 * s, Y: y + 5.2 * s },
                        Vector2 { X: x - 3.5 * s, Y: y - 5.2 * s },
                        b,
                        stroke,
                        None,
                    );
                }
            }
            _ => {
                // Next: >|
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
    let Some(ink_soft) = solid(rt, col_rgb(cfg.color_rgb, alpha * 0.72)) else {
        return;
    };
    let Some(ink_dim) = solid(rt, col_rgb(cfg.color_rgb, alpha * 0.44)) else {
        return;
    };
    let Some(accent) = solid(rt, col_rgb(cfg.accent_rgb, alpha)) else {
        return;
    };
    let shadow = if cfg.use_shadow {
        solid(rt, rgba_u8(0, 0, 0, alpha * 0.58))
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
            // Iconic Mond: wide-tracked bold uppercase weekday + tracked date + thin `- 9:15 PM -`
            let day_wide = spaced_upper(t.weekday_name);
            if let Some(tf_day) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                40.0 * s,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_day.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &day_wide,
                    &tf_day,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 6.0 * s,
                        right: ox + w,
                        bottom: oy + 62.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            let date_str = spaced_upper(&format!("{:02} {}, {}", t.day, t.month_name, t.year));
            if let Some(tf_date) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                12.5 * s,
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
                        top: oy + 64.0 * s,
                        right: ox + w,
                        bottom: oy + 88.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
            let time_str = if ampm.is_empty() {
                format!("—  {}:{}  —", hh, mm)
            } else {
                format!("—  {}:{} {}  —", hh, mm, ampm)
            };
            if let Some(tf_tm) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                19.0 * s,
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
                        top: oy + 94.0 * s,
                        right: ox + w,
                        bottom: oy + 132.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        RainmeterSkinId::JaxEditorial => {
            // JaxCore ModularClocks style: glowing vertical accent spine + stacked bold HH / light MM + vertical metadata
            let spine_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: ox + 12.0 * s,
                    top: oy + 14.0 * s,
                    right: ox + 16.0 * s,
                    bottom: oy + h - 14.0 * s,
                },
                radiusX: 2.0 * s,
                radiusY: 2.0 * s,
            };
            if let Some(sh) = sh_ref {
                let mut sr = spine_rr;
                sr.rect.top += 2.0 * s;
                sr.rect.bottom += 2.0 * s;
                rt.FillRoundedRectangle(&sr, sh);
            }
            rt.FillRoundedRectangle(&spine_rr, &accent);

            if let Some(tf_h) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                68.0 * s,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_h.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &hh,
                    &tf_h,
                    D2D_RECT_F {
                        left: ox + 30.0 * s,
                        top: oy + 2.0 * s,
                        right: ox + 160.0 * s,
                        bottom: oy + 82.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            if let Some(tf_m) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                66.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_m.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &mm,
                    &tf_m,
                    D2D_RECT_F {
                        left: ox + 30.0 * s,
                        top: oy + 76.0 * s,
                        right: ox + 160.0 * s,
                        bottom: oy + 158.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
            // Right column: weekday, day/month, AM/PM tag
            if let Some(tf_wd) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                14.0 * s,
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
                        left: ox + 148.0 * s,
                        top: oy + 46.0 * s,
                        right: ox + w,
                        bottom: oy + 70.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    false,
                );
            }
            if let Some(tf_dt) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                13.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_dt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let dt_line = format!("{} {:02}", &t.month_name[..3.min(t.month_name.len())].to_uppercase(), t.day);
                draw_shadowed_text(
                    rt,
                    &dt_line,
                    &tf_dt,
                    D2D_RECT_F {
                        left: ox + 148.0 * s,
                        top: oy + 72.0 * s,
                        right: ox + w,
                        bottom: oy + 96.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
                let sec_line = if ampm.is_empty() {
                    format!(":{:02}", t.second)
                } else {
                    format!("{} • :{:02}", ampm, t.second)
                };
                draw_shadowed_text(
                    rt,
                    &sec_line,
                    &tf_dt,
                    D2D_RECT_F {
                        left: ox + 148.0 * s,
                        top: oy + 100.0 * s,
                        right: ox + w,
                        bottom: oy + 124.0 * s,
                    },
                    &ink_dim,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        RainmeterSkinId::AestheticScript => {
            // Sonder / Calligraphy aesthetic: flowing bundled Tuesday Night script layered cleanly over crisp light time
            if let Some(tf_sc) = make_resolved_tf(
                dw,
                custom_fonts,
                &script_fams,
                56.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_sc.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    t.weekday_name,
                    &tf_sc,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 4.0 * s,
                        right: ox + w,
                        bottom: oy + 82.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    false,
                );
            }
            let clk = if ampm.is_empty() {
                format!("{} : {}", hh, mm)
            } else {
                format!("{} : {}  {}", hh, mm, ampm)
            };
            if let Some(tf_tm) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                26.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_tm.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &clk,
                    &tf_tm,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 80.0 * s,
                        right: ox + w,
                        bottom: oy + 116.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            let sub = spaced_upper(&format!("{} {:02}", t.month_name, t.day));
            if let Some(tf_sub) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_sub.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &sub,
                    &tf_sub,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 118.0 * s,
                        right: ox + w,
                        bottom: oy + 142.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        RainmeterSkinId::SwissTypoBar => {
            // Simple Epoca: Swiss left-aligned tall/bold clock + thin hairline accent bar + tracked day/greeting
            let greet = if t.hour < 12 {
                "GOOD MORNING"
            } else if t.hour < 17 {
                "GOOD AFTERNOON"
            } else {
                "GOOD EVENING"
            };
            if let Some(tf_g) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                10.5 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_g.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &spaced_upper(greet),
                    &tf_g,
                    D2D_RECT_F {
                        left: ox + 8.0 * s,
                        top: oy + 4.0 * s,
                        right: ox + w,
                        bottom: oy + 24.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    false,
                );
            }
            let main_t = format!("{}:{}", hh, mm);
            if let Some(tf_big) = make_resolved_tf(
                dw,
                custom_fonts,
                &tall_fams,
                64.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_big.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &main_t,
                    &tf_big,
                    D2D_RECT_F {
                        left: ox + 6.0 * s,
                        top: oy + 20.0 * s,
                        right: ox + 220.0 * s,
                        bottom: oy + 92.0 * s,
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
                    &light_fams,
                    14.0 * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        ampm,
                        &tf_ap,
                        D2D_RECT_F {
                            left: ox + 170.0 * s,
                            top: oy + 52.0 * s,
                            right: ox + 240.0 * s,
                            bottom: oy + 76.0 * s,
                        },
                        &ink_soft,
                        sh_ref,
                        s,
                        false,
                    );
                }
            }
            // Hairline accent gradient rule
            let rule_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: col_rgb(cfg.accent_rgb, alpha * 0.95),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.65,
                    color: col_rgb(cfg.color_rgb, alpha * 0.45),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: col_rgb(cfg.color_rgb, 0.0),
                },
            ];
            if let Some(rg) = create_linear_grad(
                rt,
                (ox + 8.0 * s, oy + 92.0 * s),
                (ox + w - 18.0 * s, oy + 92.0 * s),
                &rule_stops,
            ) {
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: ox + 8.0 * s,
                        top: oy + 91.0 * s,
                        right: ox + w - 18.0 * s,
                        bottom: oy + 93.0 * s,
                    },
                    &rg,
                );
            }
            let dline = format!(
                "{}  •  {} {:02}, {}",
                t.weekday_name.to_uppercase(),
                t.month_name.to_uppercase(),
                t.day,
                t.year
            );
            if let Some(tf_d) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.5 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_d.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &dline,
                    &tf_d,
                    D2D_RECT_F {
                        left: ox + 8.0 * s,
                        top: oy + 98.0 * s,
                        right: ox + w,
                        bottom: oy + 122.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        RainmeterSkinId::CleartextMusic => {
            // Iconic Cleartext: pure borderless 2-line Now Playing + hairline progress + clickable `< || >`
            let title = if live.media.title.trim().is_empty() {
                "Midnight Horizon"
            } else {
                live.media.title.trim()
            };
            let artist = if live.media.artist.trim().is_empty() {
                "Ambient Sessions"
            } else {
                live.media.artist.trim()
            };
            let tag = if live.media.is_playing || live.is_preview {
                "NOW PLAYING"
            } else {
                "PAUSED"
            };
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 {
                        X: ox + 10.0 * s,
                        Y: oy + 11.0 * s,
                    },
                    radiusX: 3.2 * s,
                    radiusY: 3.2 * s,
                },
                &accent,
            );
            if let Some(tf_tag) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                9.5 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_tag.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &spaced_upper(tag),
                    &tf_tag,
                    D2D_RECT_F {
                        left: ox + 20.0 * s,
                        top: oy + 2.0 * s,
                        right: ox + w,
                        bottom: oy + 20.0 * s,
                    },
                    &accent,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                22.0 * s,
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
                        left: ox + 6.0 * s,
                        top: oy + 19.0 * s,
                        right: ox + w - 8.0 * s,
                        bottom: oy + 47.0 * s,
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
                13.5 * s,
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
                        left: ox + 6.0 * s,
                        top: oy + 45.0 * s,
                        right: ox + w - 8.0 * s,
                        bottom: oy + 65.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            // Hairline accent bar beside transport controls
            let bar_x0 = ox + 112.0 * s;
            let bar_x1 = ox + w - 12.0 * s;
            let bar_y = oy + 81.0 * s;
            rt.DrawLine(
                Vector2 { X: bar_x0, Y: bar_y },
                Vector2 { X: bar_x1, Y: bar_y },
                &ink_dim,
                1.4 * s,
                None,
            );
            let prog = 0.32 + 0.25 * ((live.anim_phase * 0.18).sin() * 0.5 + 0.5);
            rt.DrawLine(
                Vector2 { X: bar_x0, Y: bar_y },
                Vector2 {
                    X: bar_x0 + (bar_x1 - bar_x0) * prog,
                    Y: bar_y,
                },
                &accent,
                1.8 * s,
                None,
            );
            if let Some(rects) = rainmeter_media_button_rects(id) {
                draw_transport_icons(
                    rt,
                    rects,
                    ox,
                    oy,
                    s,
                    live.media.is_playing || live.is_preview,
                    live.hover_btn,
                    &ink,
                    &accent,
                    sh_ref,
                );
            }
        }

        RainmeterSkinId::VinylMinimal => {
            // Frameless floating spinning vinyl record + crisp borderless title/artist/controls
            let dcx = ox + 56.0 * s;
            let dcy = oy + 56.0 * s;
            let r_outer = 46.0 * s;
            if let Some(sh) = sh_ref {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 {
                            X: dcx,
                            Y: dcy + 3.0 * s,
                        },
                        radiusX: r_outer + 1.5 * s,
                        radiusY: r_outer + 1.5 * s,
                    },
                    sh,
                );
            }
            if let Some(v_dark) = solid(rt, rgba_u8(16, 18, 24, alpha * 0.96)) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: dcx, Y: dcy },
                        radiusX: r_outer,
                        radiusY: r_outer,
                    },
                    &v_dark,
                );
            }
            // Subtle concentric vinyl grooves
            if let Some(grv) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.12)) {
                for gr in [24.0f32, 30.0, 36.0, 41.5] {
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: dcx, Y: dcy },
                            radiusX: gr * s,
                            radiusY: gr * s,
                        },
                        &grv,
                        0.8 * s,
                        None,
                    );
                }
            }
            // Rotating specular sheen spoke
            let spin = if live.media.is_playing || live.is_preview {
                live.anim_phase * 0.85
            } else {
                0.45
            };
            let (sa, ca) = spin.sin_cos();
            if let Some(sheen) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.24)) {
                rt.DrawLine(
                    Vector2 {
                        X: dcx + ca * 20.0 * s,
                        Y: dcy + sa * 20.0 * s,
                    },
                    Vector2 {
                        X: dcx + ca * 44.0 * s,
                        Y: dcy + sa * 44.0 * s,
                    },
                    &sheen,
                    2.6 * s,
                    None,
                );
                rt.DrawLine(
                    Vector2 {
                        X: dcx - ca * 20.0 * s,
                        Y: dcy - sa * 20.0 * s,
                    },
                    Vector2 {
                        X: dcx - ca * 44.0 * s,
                        Y: dcy - sa * 44.0 * s,
                    },
                    &sheen,
                    2.6 * s,
                    None,
                );
            }
            // Center label (real album cover art if available, else rich accent disc)
            let r_lbl = 18.5 * s;
            let mut drew_art = false;
            if let Some(bmp) = live.cover_bmp {
                let bsz = bmp.GetSize();
                let bw = bsz.width.max(1.0);
                let bh = bsz.height.max(1.0);
                let sc = ((r_lbl * 2.0) / bw).max((r_lbl * 2.0) / bh);
                let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                    extendModeX: D2D1_EXTEND_MODE_CLAMP,
                    extendModeY: D2D1_EXTEND_MODE_CLAMP,
                    interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                };
                let br_props = D2D1_BRUSH_PROPERTIES {
                    opacity: alpha,
                    transform: Matrix3x2 {
                        M11: sc,
                        M12: 0.0,
                        M21: 0.0,
                        M22: sc,
                        M31: dcx - bw * sc * 0.5,
                        M32: dcy - bh * sc * 0.5,
                    },
                };
                if let Ok(bb) = rt.CreateBitmapBrush(bmp, Some(&bb_props), Some(&br_props)) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: dcx, Y: dcy },
                            radiusX: r_lbl,
                            radiusY: r_lbl,
                        },
                        &bb,
                    );
                    drew_art = true;
                }
            }
            if !drew_art {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: dcx, Y: dcy },
                        radiusX: r_lbl,
                        radiusY: r_lbl,
                    },
                    &accent,
                );
            }
            // Spindle center dot + crisp outer edge highlight
            if let Some(sp) = solid(rt, rgba_u8(12, 14, 18, alpha)) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: dcx, Y: dcy },
                        radiusX: 3.6 * s,
                        radiusY: 3.6 * s,
                    },
                    &sp,
                );
            }
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: dcx, Y: dcy },
                    radiusX: r_outer,
                    radiusY: r_outer,
                },
                &ink_dim,
                1.0 * s,
                None,
            );

            let title = if live.media.title.trim().is_empty() {
                "Golden Hour Vinyl"
            } else {
                live.media.title.trim()
            };
            let artist = if live.media.artist.trim().is_empty() {
                "Lofi Studio"
            } else {
                live.media.artist.trim()
            };
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                20.0 * s,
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
                        left: ox + 118.0 * s,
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
                        left: ox + 118.0 * s,
                        top: oy + 46.0 * s,
                        right: ox + w - 6.0 * s,
                        bottom: oy + 66.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(rects) = rainmeter_media_button_rects(id) {
                draw_transport_icons(
                    rt,
                    rects,
                    ox,
                    oy,
                    s,
                    live.media.is_playing || live.is_preview,
                    live.hover_btn,
                    &ink,
                    &accent,
                    sh_ref,
                );
            }
        }

        RainmeterSkinId::VisBubbleRing => {
            // Iconic VisBubble: 48 frameless radial audio bars expanding around a thin luminous halo
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;
            let r_inner = 64.0 * s;
            let max_bar = 44.0 * s;
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r_inner,
                    radiusY: r_inner,
                },
                &ink_dim,
                1.25 * s,
                None,
            );
            let count = 48usize;
            for i in 0..count {
                let ang = -PI * 0.5 + (i as f32 / count as f32) * TAU;
                // Mirror spectrum symmetrically across left/right halves
                let half = if i <= count / 2 {
                    i as f32 / (count as f32 * 0.5)
                } else {
                    (count - i) as f32 / (count as f32 * 0.5)
                };
                let amp = sample_band(live.bands, half, live.anim_phase, live.is_preview);
                let len = (4.0 * s) + amp * max_bar;
                let (sa, ca) = ang.sin_cos();
                let p0 = Vector2 {
                    X: cx + ca * (r_inner + 3.0 * s),
                    Y: cy + sa * (r_inner + 3.0 * s),
                };
                let p1 = Vector2 {
                    X: cx + ca * (r_inner + 3.0 * s + len),
                    Y: cy + sa * (r_inner + 3.0 * s + len),
                };
                let br = if amp > 0.56 { &accent } else { &ink };
                rt.DrawLine(p0, p1, br, 2.8 * s, None);
            }
            // Subtle center clock time inside ring
            let center_t = format!("{}:{}", hh, mm);
            if let Some(tf_c) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                22.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_c.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &center_t,
                    &tf_c,
                    D2D_RECT_F {
                        left: cx - 52.0 * s,
                        top: cy - 18.0 * s,
                        right: cx + 52.0 * s,
                        bottom: cy + 18.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        RainmeterSkinId::LanoSpectrum => {
            // Iconic Lano Visualizer: 36 frameless vertical rounded equalizer bars + mirror reflection
            let count = 36usize;
            let pad_x = 12.0 * s;
            let usable_w = w - pad_x * 2.0;
            let step = usable_w / count as f32;
            let bar_w = (step * 0.56).max(2.5 * s);
            let horizon_y = oy + h * 0.72;
            let max_up = h * 0.62;
            let refl_br = solid(rt, col_rgb(cfg.color_rgb, alpha * 0.22));
            let accent_refl = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.28));

            rt.DrawLine(
                Vector2 {
                    X: ox + pad_x,
                    Y: horizon_y,
                },
                Vector2 {
                    X: ox + w - pad_x,
                    Y: horizon_y,
                },
                &ink_dim,
                1.0 * s,
                None,
            );
            for i in 0..count {
                let nx = i as f32 / (count - 1) as f32;
                let amp = sample_band(live.bands, nx, live.anim_phase, live.is_preview);
                let bh = (4.0 * s) + amp * max_up;
                let bx = ox + pad_x + (i as f32) * step + (step - bar_w) * 0.5;
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bx,
                        top: horizon_y - bh,
                        right: bx + bar_w,
                        bottom: horizon_y - 1.2 * s,
                    },
                    radiusX: bar_w * 0.45,
                    radiusY: bar_w * 0.45,
                };
                if let Some(sh) = sh_ref {
                    let mut sr = rr;
                    sr.rect.top += 1.5 * s;
                    rt.FillRoundedRectangle(&sr, sh);
                }
                let use_acc = amp > 0.62;
                rt.FillRoundedRectangle(&rr, if use_acc { &accent } else { &ink });
                // Subtle downward mirror reflection
                let r_h = (bh * 0.30).min(h * 0.24);
                let r_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bx,
                        top: horizon_y + 1.8 * s,
                        right: bx + bar_w,
                        bottom: horizon_y + 1.8 * s + r_h,
                    },
                    radiusX: bar_w * 0.4,
                    radiusY: bar_w * 0.4,
                };
                if let Some(rb) = if use_acc {
                    accent_refl.as_ref()
                } else {
                    refl_br.as_ref()
                } {
                    rt.FillRoundedRectangle(&r_rr, rb);
                }
            }
        }

        RainmeterSkinId::WaveRibbon => {
            // Smooth multi-harmonic frameless Ocean Wave ribbons reacting to live audio
            let segs = 48usize;
            let pad_x = 12.0 * s;
            let usable_w = w - pad_x * 2.0;
            let mid_y = oy + h * 0.54;
            let wave_layers = [
                (1.0f32, 0.0f32, 2.4 * s, col_rgb(cfg.accent_rgb, alpha * 0.95)),
                (0.76, 1.35, 1.8 * s, col_rgb(cfg.color_rgb, alpha * 0.68)),
                (0.52, 2.75, 1.3 * s, col_rgb(cfg.color_rgb, alpha * 0.34)),
            ];
            for (amp_mul, phase_off, stroke_w, color) in wave_layers {
                let Some(br) = solid(rt, color) else {
                    continue;
                };
                let mut prev: Option<Vector2> = None;
                for i in 0..=segs {
                    let nx = i as f32 / segs as f32;
                    let env = (nx * PI).sin().powf(1.25);
                    let band = sample_band(live.bands, nx, live.anim_phase, live.is_preview);
                    let y_off = (nx * 11.5 - live.anim_phase * 2.2 + phase_off).sin()
                        * (8.0 + band * 32.0)
                        * env
                        * amp_mul
                        * s;
                    let pt = Vector2 {
                        X: ox + pad_x + nx * usable_w,
                        Y: mid_y + y_off,
                    };
                    if let Some(p0) = prev {
                        rt.DrawLine(p0, pt, &br, stroke_w, None);
                    }
                    prev = Some(pt);
                }
            }
        }

        RainmeterSkinId::SonderWeather => {
            // Sonder Weather: pure floating sun/cloud glyph + light large temp + tracked city/condition
            let icx = ox + 42.0 * s;
            let icy = oy + 46.0 * s;
            // Minimal geometric sun & soft cloud arc
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: icx, Y: icy },
                    radiusX: 13.0 * s,
                    radiusY: 13.0 * s,
                },
                &accent,
            );
            for k in 0..8 {
                let ang = (k as f32) * (PI / 4.0) + live.anim_phase * 0.08;
                let (sa, ca) = ang.sin_cos();
                rt.DrawLine(
                    Vector2 {
                        X: icx + ca * 17.5 * s,
                        Y: icy + sa * 17.5 * s,
                    },
                    Vector2 {
                        X: icx + ca * 22.5 * s,
                        Y: icy + sa * 22.5 * s,
                    },
                    &accent,
                    1.8 * s,
                    None,
                );
            }
            let temp_str = format!("{}°", live.weather_temp_c.round() as i32);
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                46.0 * s,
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
                        left: ox + 84.0 * s,
                        top: oy + 12.0 * s,
                        right: ox + w,
                        bottom: oy + 70.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            let city = if live.weather_city.trim().is_empty() {
                "LOCAL SKY"
            } else {
                live.weather_city.trim()
            };
            let cond_line = format!("{}  •  {}", live.weather_cond.to_uppercase(), city.to_uppercase());
            if let Some(tf_c) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.0 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_c.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &cond_line,
                    &tf_c,
                    D2D_RECT_F {
                        left: ox + 16.0 * s,
                        top: oy + 80.0 * s,
                        right: ox + w,
                        bottom: oy + 104.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            rt.DrawLine(
                Vector2 {
                    X: ox + 16.0 * s,
                    Y: oy + 107.0 * s,
                },
                Vector2 {
                    X: ox + 96.0 * s,
                    Y: oy + 107.0 * s,
                },
                &accent,
                1.5 * s,
                None,
            );
        }

        RainmeterSkinId::MinimalQuote => {
            // Timeless short Rainmeter desktop motto (rotates by weekday, zero fluff)
            let quotes = [
                "Still water runs deep.",
                "Clarity comes from simplicity.",
                "Quiet focus builds great craft.",
                "Less noise, more meaning.",
                "Move calmly, create boldly.",
                "Simplicity is the highest form.",
                "Stay present in every frame.",
            ];
            let q = quotes[(t.day as usize) % quotes.len()];
            if let Some(tf_q) = make_resolved_tf(
                dw,
                custom_fonts,
                &serif_fams,
                22.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_q.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    q,
                    &tf_q,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 10.0 * s,
                        right: ox + w,
                        bottom: oy + 48.0 * s,
                    },
                    &ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            let cx = ox + w * 0.5;
            rt.DrawLine(
                Vector2 {
                    X: cx - 34.0 * s,
                    Y: oy + 54.0 * s,
                },
                Vector2 {
                    X: cx + 34.0 * s,
                    Y: oy + 54.0 * s,
                },
                &accent,
                1.5 * s,
                None,
            );
            let sig = spaced_upper(&format!("{} • {}", t.weekday_name, t.month_name));
            if let Some(tf_s) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                10.5 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_s.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &sig,
                    &tf_s,
                    D2D_RECT_F {
                        left: ox,
                        top: oy + 60.0 * s,
                        right: ox + w,
                        bottom: oy + 82.0 * s,
                    },
                    &ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        RainmeterSkinId::CleanSysLine => {
            // Simplic System: frameless horizontal CPU • RAM • BAT line with whisper-thin progress bars
            let metrics = [
                ("CPU", live.cpu_pct.clamp(0.0, 100.0)),
                ("RAM", live.ram_pct.clamp(0.0, 100.0)),
                ("BAT", live.bat_pct.clamp(0.0, 100.0)),
            ];
            let col_w = w / 3.0;
            let tf_lbl = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                10.5 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            let tf_val = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                15.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            );
            for (i, (lbl, pct)) in metrics.into_iter().enumerate() {
                let bx0 = ox + (i as f32) * col_w + 14.0 * s;
                let bx1 = ox + ((i + 1) as f32) * col_w - 14.0 * s;
                if let Some(ref tf) = tf_lbl {
                    draw_shadowed_text(
                        rt,
                        lbl,
                        tf,
                        D2D_RECT_F {
                            left: bx0,
                            top: oy + 10.0 * s,
                            right: bx0 + 48.0 * s,
                            bottom: oy + 28.0 * s,
                        },
                        &ink_soft,
                        sh_ref,
                        s,
                        false,
                    );
                }
                if let Some(ref tf) = tf_val {
                    let vtxt = format!("{}%", pct.round() as u32);
                    draw_shadowed_text(
                        rt,
                        &vtxt,
                        tf,
                        D2D_RECT_F {
                            left: bx0 + 44.0 * s,
                            top: oy + 7.0 * s,
                            right: bx1,
                            bottom: oy + 29.0 * s,
                        },
                        &ink,
                        sh_ref,
                        s,
                        false,
                    );
                }
                let bar_y = oy + 36.0 * s;
                rt.DrawLine(
                    Vector2 { X: bx0, Y: bar_y },
                    Vector2 { X: bx1, Y: bar_y },
                    &ink_dim,
                    2.0 * s,
                    None,
                );
                let fill_x = bx0 + (bx1 - bx0) * (pct / 100.0);
                rt.DrawLine(
                    Vector2 { X: bx0, Y: bar_y },
                    Vector2 { X: fill_x, Y: bar_y },
                    &accent,
                    2.4 * s,
                    None,
                );
            }
        }
    }
}
