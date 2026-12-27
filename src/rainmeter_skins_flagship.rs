//! Flagship Rainmeter-inspired frameless desktop skins — high-craft Direct2D renderers.
//!
//! Covers 16 signature skins across all 4 categories:
//! - Date & Clock: `AstrolabeHorology`, `FlipBoardSplit`, `TokyoKanjiPoster`, `CyberVisorHud`
//! - Music: `CassetteDeckRetro`, `GlassPrismPlayer`, `HiFiTurntable`, `NeonTapeRibbon`
//! - Visualizer: `SolarEclipseCorona`, `AuroraSilkBorealis`, `PrismMirrorEQ`, `PolarRadarScope`
//! - Info & Sys: `AtmosphericWeather`, `TelemetryCockpit`, `CalendarRibbonWeek`, `SolarDaylightArc`

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Brush, ID2D1RadialGradientBrush, ID2D1RenderTarget, ID2D1SolidColorBrush,
    ID2D1StrokeStyle, D2D1_BITMAP_BRUSH_PROPERTIES, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BRUSH_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_LINE_JOIN_ROUND, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFontCollection, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_EXTRA_BOLD,
    DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{RainmeterSkinConfig, RainmeterSkinId};
use crate::desktop_widgets::{create_linear_grad, make_resolved_tf, rgba_u8, LocalTimeInfo};

use super::{
    col_rgb, draw_arc_segments, draw_shadowed_text, draw_transport_icons, fill_polygon,
    format_clock_hm, lerp_rgb, rainmeter_media_button_rects, sample_band, solid, spaced_upper,
    RainmeterLiveData,
};

unsafe fn create_radial_grad(
    rt: &ID2D1RenderTarget,
    center: (f32, f32),
    offset: (f32, f32),
    rx: f32,
    ry: f32,
    stops: &[D2D1_GRADIENT_STOP],
) -> Option<ID2D1RadialGradientBrush> {
    let coll = rt
        .CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center: Vector2 { X: center.0, Y: center.1 },
        gradientOriginOffset: Vector2 { X: offset.0, Y: offset.1 },
        radiusX: rx.max(1.0),
        radiusY: ry.max(1.0),
    };
    rt.CreateRadialGradientBrush(&props, None, &coll).ok()
}

unsafe fn make_round_stroke(rt: &ID2D1RenderTarget) -> Option<ID2D1StrokeStyle> {
    rt.GetFactory().ok().and_then(|f| {
        f.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            },
            None,
        )
        .ok()
    })
}

unsafe fn draw_polyline(
    rt: &ID2D1RenderTarget,
    pts: &[Vector2],
    closed: bool,
    br: &ID2D1Brush,
    stroke_w: f32,
    style: Option<&ID2D1StrokeStyle>,
) {
    if pts.len() < 2 {
        return;
    }
    let Ok(factory) = rt.GetFactory() else { return };
    let Ok(geo) = factory.CreatePathGeometry() else { return };
    let Ok(sink) = geo.Open() else { return };
    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
    sink.AddLines(&pts[1..]);
    sink.EndFigure(if closed {
        D2D1_FIGURE_END_CLOSED
    } else {
        D2D1_FIGURE_END_OPEN
    });
    if sink.Close().is_ok() {
        rt.DrawGeometry(&geo, br, stroke_w, style);
    }
}

/// Draws a silky Catmull-Rom cubic Bezier curve through `pts` (optional filled curtain to `base_y`).
unsafe fn draw_smooth_spline(
    rt: &ID2D1RenderTarget,
    pts: &[Vector2],
    fill_base_y: Option<f32>,
    fill_br: Option<&ID2D1Brush>,
    stroke_br: Option<&ID2D1Brush>,
    stroke_w: f32,
    style: Option<&ID2D1StrokeStyle>,
) {
    if pts.len() < 2 {
        return;
    }
    let Ok(factory) = rt.GetFactory() else { return };
    if let (Some(base_y), Some(fbr)) = (fill_base_y, fill_br) {
        if let Ok(geo) = factory.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                sink.BeginFigure(Vector2 { X: pts[0].X, Y: base_y }, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(pts[0]);
                add_catmull_beziers(&sink, pts);
                sink.AddLine(Vector2 { X: pts[pts.len() - 1].X, Y: base_y });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                if sink.Close().is_ok() {
                    rt.FillGeometry(&geo, fbr, None);
                }
            }
        }
    }
    if let Some(sbr) = stroke_br {
        if let Ok(geo) = factory.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
                add_catmull_beziers(&sink, pts);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    rt.DrawGeometry(&geo, sbr, stroke_w, style);
                }
            }
        }
    }
}

unsafe fn add_catmull_beziers(
    sink: &windows::Win32::Graphics::Direct2D::ID2D1GeometrySink,
    pts: &[Vector2],
) {
    let n = pts.len();
    for i in 0..(n - 1) {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < n { pts[i + 2] } else { pts[n - 1] };
        let c1 = Vector2 {
            X: p1.X + (p2.X - p0.X) / 6.0,
            Y: p1.Y + (p2.Y - p0.Y) / 6.0,
        };
        let c2 = Vector2 {
            X: p2.X - (p3.X - p1.X) / 6.0,
            Y: p2.Y - (p3.Y - p1.Y) / 6.0,
        };
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: c1,
            point2: c2,
            point3: p2,
        });
    }
}

unsafe fn draw_glow_line(
    rt: &ID2D1RenderTarget,
    p0: Vector2,
    p1: Vector2,
    rgb: u32,
    alpha: f32,
    width: f32,
    style: Option<&ID2D1StrokeStyle>,
) {
    if let Some(g0) = solid(rt, col_rgb(rgb, alpha * 0.22)) {
        rt.DrawLine(p0, p1, &g0, width * 3.2, style);
    }
    if let Some(g1) = solid(rt, col_rgb(rgb, alpha * 0.48)) {
        rt.DrawLine(p0, p1, &g1, width * 1.75, style);
    }
    if let Some(core) = solid(rt, col_rgb(rgb, alpha)) {
        rt.DrawLine(p0, p1, &core, width, style);
    }
}

unsafe fn draw_cover_in_rrect(
    rt: &ID2D1RenderTarget,
    bmp: Option<&ID2D1Bitmap>,
    rr: &D2D1_ROUNDED_RECT,
    accent_rgb: u32,
    alpha: f32,
    s: f32,
) {
    let w = (rr.rect.right - rr.rect.left).max(2.0);
    let h = (rr.rect.bottom - rr.rect.top).max(2.0);
    if let Some(b) = bmp {
        let bsz = b.GetSize();
        if bsz.width > 1.0 && bsz.height > 1.0 {
            let sc = (w / bsz.width).max(h / bsz.height);
            let props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            let bprops = D2D1_BRUSH_PROPERTIES {
                opacity: alpha,
                transform: Matrix3x2::scale(sc, sc)
                    * Matrix3x2::translation(
                        rr.rect.left + (w - bsz.width * sc) * 0.5,
                        rr.rect.top + (h - bsz.height * sc) * 0.5,
                    ),
            };
            if let Ok(bbr) = rt.CreateBitmapBrush(Some(b), Some(&props), Some(&bprops)) {
                rt.FillRoundedRectangle(rr, &bbr);
                return;
            }
        }
    }
    // Bespoke abstract vinyl-era artwork fallback when no album cover is loaded
    if let Some(g) = create_linear_grad(
        rt,
        (rr.rect.left, rr.rect.top),
        (rr.rect.right, rr.rect.bottom),
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(accent_rgb, alpha * 0.94) },
            D2D1_GRADIENT_STOP { position: 0.52, color: rgba_u8(34, 24, 58, alpha * 0.96) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(12, 16, 28, alpha * 0.98) },
        ],
    ) {
        rt.FillRoundedRectangle(rr, &g);
    }
    let cx = (rr.rect.left + rr.rect.right) * 0.5;
    let cy = (rr.rect.top + rr.rect.bottom) * 0.5;
    let r = w.min(h) * 0.28;
    if let Some(gl) = create_radial_grad(
        rt,
        (cx - r * 0.35, cy - r * 0.35),
        (0.0, 0.0),
        r * 1.4,
        r * 1.4,
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 255, 255, alpha * 0.36) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(255, 255, 255, 0.0) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r * 1.2, radiusY: r * 1.2 },
            &gl,
        );
    }
    if let Some(ring) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.34)) {
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r },
            &ring,
            1.35 * s,
            None,
        );
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r * 0.24, radiusY: r * 0.24 },
            &ring,
        );
    }
}

unsafe fn draw_cover_in_circle(
    rt: &ID2D1RenderTarget,
    bmp: Option<&ID2D1Bitmap>,
    cx: f32,
    cy: f32,
    radius: f32,
    spin_deg: f32,
    accent_rgb: u32,
    alpha: f32,
) {
    let ell = D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: radius, radiusY: radius };
    if let Some(b) = bmp {
        let bsz = b.GetSize();
        if bsz.width > 1.0 && bsz.height > 1.0 {
            let diam = radius * 2.0;
            let sc = (diam / bsz.width).max(diam / bsz.height);
            let props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            let xf = Matrix3x2::translation(-bsz.width * 0.5, -bsz.height * 0.5)
                * Matrix3x2::scale(sc, sc)
                * Matrix3x2::rotation_around(spin_deg, Vector2 { X: 0.0, Y: 0.0 })
                * Matrix3x2::translation(cx, cy);
            let bprops = D2D1_BRUSH_PROPERTIES { opacity: alpha, transform: xf };
            if let Ok(bbr) = rt.CreateBitmapBrush(Some(b), Some(&props), Some(&bprops)) {
                rt.FillEllipse(&ell, &bbr);
                return;
            }
        }
    }
    if let Some(rg) = create_radial_grad(
        rt,
        (cx, cy),
        (-radius * 0.22, -radius * 0.22),
        radius,
        radius,
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(accent_rgb, 0xFFFFFF, 0.28, alpha) },
            D2D1_GRADIENT_STOP { position: 0.72, color: col_rgb(accent_rgb, alpha * 0.94) },
            D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(accent_rgb, 0x16121A, 0.52, alpha) },
        ],
    ) {
        rt.FillEllipse(&ell, &rg);
    }
}

fn month_number(month_name: &str) -> u32 {
    match month_name {
        "January" => 1,
        "February" => 2,
        "March" => 3,
        "April" => 4,
        "May" => 5,
        "June" => 6,
        "July" => 7,
        "August" => 8,
        "September" => 9,
        "October" => 10,
        "November" => 11,
        _ => 12,
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn weekday_mon0(weekday_name: &str) -> usize {
    match weekday_name {
        "Monday" => 0,
        "Tuesday" => 1,
        "Wednesday" => 2,
        "Thursday" => 3,
        "Friday" => 4,
        "Saturday" => 5,
        _ => 6,
    }
}

/// Computes the exact Monday..Sunday week containing `(year, month_name, day, weekday_name)`.
fn compute_rolling_week(t: &LocalTimeInfo) -> [(&'static str, u32, bool); 7] {
    let labels = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];
    let today_i = weekday_mon0(t.weekday_name) as i32;
    let cur_m = month_number(t.month_name);
    let cur_dim = days_in_month(t.year, cur_m) as i32;
    let (prev_y, prev_m) = if cur_m == 1 { (t.year - 1, 12) } else { (t.year, cur_m - 1) };
    let prev_dim = days_in_month(prev_y, prev_m) as i32;

    std::array::from_fn(|i| {
        let diff = (i as i32) - today_i;
        let raw = (t.day as i32) + diff;
        let d = if raw < 1 {
            (prev_dim + raw).max(1) as u32
        } else if raw > cur_dim {
            (raw - cur_dim).max(1) as u32
        } else {
            raw as u32
        };
        (labels[i], d, diff == 0)
    })
}

fn kanji_weekday(weekday_name: &str) -> [&'static str; 3] {
    let lead = match weekday_name {
        "Monday" => "月",
        "Tuesday" => "火",
        "Wednesday" => "水",
        "Thursday" => "木",
        "Friday" => "金",
        "Saturday" => "土",
        _ => "日",
    };
    [lead, "曜", "日"]
}

fn media_strings<'a>(live: &'a RainmeterLiveData<'a>) -> (&'a str, &'a str, bool) {
    let playing = live.media.is_playing || live.is_preview;
    let title = if !live.media.title.is_empty() {
        live.media.title.as_str()
    } else if live.is_preview {
        "Midnight Horizon"
    } else {
        "Ready to Play"
    };
    let artist = if !live.media.artist.is_empty() {
        live.media.artist.as_str()
    } else if live.is_preview {
        "AETHER & THE DRIFT"
    } else {
        "Play audio on Windows"
    };
    (title, artist, playing)
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_flagship_skin(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    id: RainmeterSkinId,
    cfg: &RainmeterSkinConfig,
    ox: f32,
    oy: f32,
    s: f32,
    live: &RainmeterLiveData<'_>,
    t: &LocalTimeInfo,
    alpha: f32,
    ink: &ID2D1SolidColorBrush,
    ink_soft: &ID2D1SolidColorBrush,
    ink_dim: &ID2D1SolidColorBrush,
    accent: &ID2D1SolidColorBrush,
    sh_ref: Option<&ID2D1SolidColorBrush>,
) {
    let (hh, mm, ampm) = format_clock_hm(t, live.use_24h);
    let (lw, lh) = id.logical_size();
    let w = lw * s;
    let h = lh * s;

    let display_fams: [PCWSTR; 3] = [w!("Metropolis"), w!("SF Pro Display"), w!("Segoe UI")];
    let light_fams: [PCWSTR; 3] = [w!("Fivo Sans"), w!("SF Pro Display"), w!("Segoe UI Light")];
    let tall_fams: [PCWSTR; 3] = [w!("Morganite"), w!("Metropolis"), w!("Segoe UI")];
    let serif_fams: [PCWSTR; 2] = [w!("Georgia"), w!("Segoe UI")];
    let mono_fams: [PCWSTR; 3] = [w!("Consolas"), w!("SF Pro Display"), w!("Segoe UI")];
    let jp_fams: [PCWSTR; 3] = [w!("Yu Gothic UI"), w!("Meiryo UI"), w!("Segoe UI")];
    let round_stroke = make_round_stroke(rt);

    match id {
        // =====================================================================
        // 1. CELESTIAL ASTROLABE — Swiss astronomical skeleton horology dial
        // =====================================================================
        RainmeterSkinId::AstrolabeHorology => {
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;
            let r_outer = 136.0 * s;
            let r_dial = 114.0 * s;
            let r_inner = 78.0 * s;

            // Radial warm celestial atmospheric aura behind the dial
            if let Some(rg) = create_radial_grad(
                rt,
                (cx, cy),
                (0.0, 0.0),
                r_outer * 1.12,
                r_outer * 1.12,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.22) },
                    D2D1_GRADIENT_STOP { position: 0.52, color: col_rgb(cfg.accent_rgb, alpha * 0.08) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_outer * 1.12, radiusY: r_outer * 1.12 },
                    &rg,
                );
            }

            // Shadow rings for floating depth
            if let Some(sh) = sh_ref {
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy + 2.6 * s }, radiusX: r_outer, radiusY: r_outer },
                    sh,
                    2.6 * s,
                    None,
                );
            }

            // Outer celestial bezel gradient ring + delicate inner hairlines
            if let Some(ring_g) = create_linear_grad(
                rt,
                (cx - r_outer, cy - r_outer),
                (cx + r_outer, cy + r_outer),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(cfg.accent_rgb, 0xFFFFFF, 0.45, alpha * 0.96) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: col_rgb(cfg.accent_rgb, alpha * 0.72) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(cfg.accent_rgb, cfg.color_rgb, 0.35, alpha * 0.92) },
                ],
            ) {
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_outer, radiusY: r_outer },
                    &ring_g,
                    2.0 * s,
                    None,
                );
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_outer - 5.5 * s, radiusY: r_outer - 5.5 * s },
                    &ring_g,
                    0.85 * s,
                    None,
                );
            }
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_inner, radiusY: r_inner },
                ink_dim,
                0.9 * s,
                None,
            );

            // 60 precision chapter ticks + 12 gilded cardinal/hour markers
            for i in 0..60usize {
                let ang = (i as f32 / 60.0) * TAU - FRAC_PI_2;
                let is_card = i % 15 == 0;
                let is_hr = i % 5 == 0;
                let r0 = if is_card {
                    r_dial - 9.0 * s
                } else if is_hr {
                    r_dial - 6.5 * s
                } else {
                    r_dial - 2.5 * s
                };
                let r1 = r_dial + 3.5 * s;
                let p0 = Vector2 { X: cx + ang.cos() * r0, Y: cy + ang.sin() * r0 };
                let p1 = Vector2 { X: cx + ang.cos() * r1, Y: cy + ang.sin() * r1 };
                if is_card {
                    draw_glow_line(rt, p0, p1, cfg.accent_rgb, alpha, 2.2 * s, round_stroke.as_ref());
                } else if is_hr {
                    rt.DrawLine(p0, p1, accent, 1.55 * s, round_stroke.as_ref());
                } else {
                    rt.DrawLine(p0, p1, ink_dim, 0.8 * s, None);
                }
            }

            // Tilted ecliptic orbital ring + live solar/lunar bead showing 24h progression
            let tilt = -0.34f32;
            let (ct, st) = (tilt.cos(), tilt.sin());
            let orb_rx = 94.0 * s;
            let orb_ry = 48.0 * s;
            let mut orbit_pts = Vec::with_capacity(64);
            for k in 0..64usize {
                let a = (k as f32 / 64.0) * TAU;
                let lx = a.cos() * orb_rx;
                let ly = a.sin() * orb_ry;
                orbit_pts.push(Vector2 {
                    X: cx + lx * ct - ly * st,
                    Y: cy + lx * st + ly * ct,
                });
            }
            if let Some(orb_br) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.44)) {
                draw_polyline(rt, &orbit_pts, true, &orb_br, 1.15 * s, None);
            }
            // Live celestial orb along the tilted ecliptic based on hour + minute
            let day_frac = ((t.hour as f32) + (t.minute as f32) / 60.0) / 24.0;
            let orb_a = day_frac * TAU - FRAC_PI_2;
            let ox_l = orb_a.cos() * orb_rx;
            let oy_l = orb_a.sin() * orb_ry;
            let sun_x = cx + ox_l * ct - oy_l * st;
            let sun_y = cy + ox_l * st + oy_l * ct;
            if let Some(sg) = create_radial_grad(
                rt,
                (sun_x, sun_y),
                (0.0, 0.0),
                15.0 * s,
                15.0 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 252, 232, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.35, color: col_rgb(cfg.accent_rgb, alpha * 0.85) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: sun_x, Y: sun_y }, radiusX: 15.0 * s, radiusY: 15.0 * s },
                    &sg,
                );
            }
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: sun_x, Y: sun_y }, radiusX: 4.2 * s, radiusY: 4.2 * s },
                ink,
            );

            // Delicate Roman cardinal markers
            if let Some(tf_rom) = make_resolved_tf(
                dw,
                custom_fonts,
                &serif_fams,
                13.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let cardinals = [
                    ("XII", cx, cy - r_dial + 20.0 * s),
                    ("III", cx + r_dial - 22.0 * s, cy),
                    ("VI", cx, cy + r_dial - 20.0 * s),
                    ("IX", cx - r_dial + 22.0 * s, cy),
                ];
                for &(lbl, lx, ly) in &cardinals {
                    draw_shadowed_text(
                        rt,
                        lbl,
                        &tf_rom,
                        D2D_RECT_F {
                            left: lx - 22.0 * s,
                            top: ly - 10.0 * s,
                            right: lx + 22.0 * s,
                            bottom: ly + 10.0 * s,
                        },
                        ink_soft,
                        sh_ref,
                        s,
                        false,
                    );
                }
            }

            // Subtle twinkling zodiac star nodes along the ecliptic orbit
            for k in [6usize, 18, 30, 44, 56] {
                if let Some(&pt) = orbit_pts.get(k) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt, radiusX: 1.5 * s, radiusY: 1.5 * s }, ink_soft);
                }
            }
            // Crisp micro-date inside lower inner dial
            let short_m: String = t.month_name.chars().take(3).collect();
            let short_d: String = t.weekday_name.chars().take(3).collect();
            let date_tag = spaced_upper(&format!("{} {:02} • {}", short_m, t.day, short_d));
            if let Some(tf_dt) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                10.4 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &date_tag,
                    &tf_dt,
                    D2D_RECT_F {
                        left: cx - 74.0 * s,
                        top: cy + 34.0 * s,
                        right: cx + 74.0 * s,
                        bottom: cy + 56.0 * s,
                    },
                    ink,
                    sh_ref,
                    s,
                    false,
                );
            }

            // Sculpted dauphine watch hands (hour, minute, sweeping seconds with crescent tail)
            let subsec_live = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_millis() as f32 / 1000.0)
                .unwrap_or(0.0);
            let sec_f = if live.is_preview {
                t.second as f32 + (live.anim_phase * 2.2) % 60.0
            } else {
                t.second as f32 + subsec_live
            };
            let hr_ang = (((t.hour % 12) as f32 + t.minute as f32 / 60.0) / 12.0) * TAU - FRAC_PI_2;
            let min_ang = ((t.minute as f32 + sec_f / 60.0) / 60.0) * TAU - FRAC_PI_2;
            let sec_ang = ((sec_f % 60.0) / 60.0) * TAU - FRAC_PI_2;

            let draw_lance = |ang: f32, len: f32, tail: f32, half_w: f32, br: &ID2D1Brush| {
                let (ca, sa) = (ang.cos(), ang.sin());
                let (px, py) = (-sa * half_w, ca * half_w);
                let poly = [
                    Vector2 { X: cx - ca * tail, Y: cy - sa * tail },
                    Vector2 { X: cx + px + ca * (len * 0.22), Y: cy + py + sa * (len * 0.22) },
                    Vector2 { X: cx + ca * len, Y: cy + sa * len },
                    Vector2 { X: cx - px + ca * (len * 0.22), Y: cy - py + sa * (len * 0.22) },
                ];
                if let Some(sh) = sh_ref {
                    let sh_poly = [
                        Vector2 { X: poly[0].X, Y: poly[0].Y + 2.4 * s },
                        Vector2 { X: poly[1].X, Y: poly[1].Y + 2.4 * s },
                        Vector2 { X: poly[2].X, Y: poly[2].Y + 2.4 * s },
                        Vector2 { X: poly[3].X, Y: poly[3].Y + 2.4 * s },
                    ];
                    fill_polygon(rt, &sh_poly, sh);
                }
                fill_polygon(rt, &poly, br);
            };

            draw_lance(hr_ang, 62.0 * s, 14.0 * s, 4.4 * s, ink);
            draw_lance(min_ang, 92.0 * s, 18.0 * s, 3.3 * s, ink);

            // Sweeping glowing gold seconds hand with counterbalance ring
            let sec_tip = Vector2 { X: cx + sec_ang.cos() * 104.0 * s, Y: cy + sec_ang.sin() * 104.0 * s };
            let sec_tail = Vector2 { X: cx - sec_ang.cos() * 24.0 * s, Y: cy - sec_ang.sin() * 24.0 * s };
            draw_glow_line(rt, sec_tail, sec_tip, cfg.accent_rgb, alpha, 1.35 * s, round_stroke.as_ref());
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: sec_tail, radiusX: 3.6 * s, radiusY: 3.6 * s },
                accent,
                1.2 * s,
                None,
            );
            // Center jewel pinion
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 5.8 * s, radiusY: 5.8 * s }, accent);
            if let Some(pin) = solid(rt, rgba_u8(16, 18, 26, alpha)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 2.3 * s, radiusY: 2.3 * s }, &pin);
            }
        }

        // =====================================================================
        // 2. FLIQLO SPLIT-FLAP — Sculpted mechanical airport flip clock tiles
        // =====================================================================
        RainmeterSkinId::FlipBoardSplit => {
            let tile_w = 172.0 * s;
            let tile_h = 126.0 * s;
            let gap = 22.0 * s;
            let total_w = tile_w * 2.0 + gap;
            let tx0 = ox + (w - total_w) * 0.5;
            let ty0 = oy + 8.0 * s;

            let tiles = [(tx0, hh.as_str(), ampm), (tx0 + tile_w + gap, mm.as_str(), "")];
            let sec_txt = format!("{:02}", t.second);

            for (idx, &(bx, digits, corner_tag)) in tiles.iter().enumerate() {
                let rad = 14.0 * s;
                let full_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: bx, top: ty0, right: bx + tile_w, bottom: ty0 + tile_h },
                    radiusX: rad,
                    radiusY: rad,
                };
                // Deep multi-layer floating shadow beneath mechanical tile
                if let Some(sh) = sh_ref {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: bx + 2.0 * s,
                                top: ty0 + 7.5 * s,
                                right: bx + tile_w + 2.0 * s,
                                bottom: ty0 + tile_h + 7.5 * s,
                            },
                            radiusX: rad,
                            radiusY: rad,
                        },
                        sh,
                    );
                }
                // Top-half & bottom-half matte obsidian metallic gradient
                let mid_y = ty0 + tile_h * 0.5;
                if let Some(top_g) = create_linear_grad(
                    rt,
                    (bx, ty0),
                    (bx, mid_y),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(44, 48, 58, alpha * 0.94) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(20, 22, 28, alpha * 0.96) },
                    ],
                ) {
                    rt.FillRoundedRectangle(&full_rr, &top_g);
                }
                // Lower flap subtly darker with warm bottom bounce highlight
                let bot_clip = D2D_RECT_F { left: bx, top: mid_y, right: bx + tile_w, bottom: ty0 + tile_h };
                rt.PushAxisAlignedClip(&bot_clip, windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                if let Some(bot_g) = create_linear_grad(
                    rt,
                    (bx, mid_y),
                    (bx, ty0 + tile_h),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(12, 14, 19, alpha * 0.96) },
                        D2D1_GRADIENT_STOP { position: 0.85, color: rgba_u8(26, 29, 36, alpha * 0.94) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.22) },
                    ],
                ) {
                    rt.FillRoundedRectangle(&full_rr, &bot_g);
                }
                rt.PopAxisAlignedClip();

                // Fine metallic specular rim around tile
                if let Some(rim_g) = create_linear_grad(
                    rt,
                    (bx, ty0),
                    (bx, ty0 + tile_h),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 255, 255, alpha * 0.34) },
                        D2D1_GRADIENT_STOP { position: 0.5, color: rgba_u8(255, 255, 255, alpha * 0.08) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.38) },
                    ],
                ) {
                    rt.DrawRoundedRectangle(&full_rr, &rim_g, 1.2 * s, None);
                }

                // Giant crisp numerals centered across the split flap
                if let Some(tf_num) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &tall_fams,
                    112.0 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    let _ = tf_num.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    draw_shadowed_text(
                        rt,
                        digits,
                        &tf_num,
                        D2D_RECT_F {
                            left: bx,
                            top: ty0 - 6.0 * s,
                            right: bx + tile_w,
                            bottom: ty0 + tile_h + 6.0 * s,
                        },
                        ink,
                        sh_ref,
                        s,
                        true,
                    );
                }

                // Corner micro-badge: AM/PM on left tile, live seconds `:ss` on right tile
                let badge = if idx == 0 { corner_tag } else { sec_txt.as_str() };
                if !badge.is_empty() {
                    if let Some(tf_sm) = make_resolved_tf(
                        dw,
                        custom_fonts,
                        &mono_fams,
                        12.0 * s,
                        DWRITE_FONT_WEIGHT_BOLD,
                        if idx == 0 { DWRITE_TEXT_ALIGNMENT_LEADING } else { DWRITE_TEXT_ALIGNMENT_TRAILING },
                        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                    ) {
                        draw_shadowed_text(
                            rt,
                            badge,
                            &tf_sm,
                            D2D_RECT_F {
                                left: bx + 11.0 * s,
                                top: ty0 + tile_h - 24.0 * s,
                                right: bx + tile_w - 11.0 * s,
                                bottom: ty0 + tile_h - 6.0 * s,
                            },
                            accent,
                            None,
                            s,
                            false,
                        );
                    }
                }

                // Razor-sharp mechanical center split crease + brushed metal side hinges
                if let Some(seam) = solid(rt, rgba_u8(4, 5, 8, alpha * 0.92)) {
                    rt.DrawLine(
                        Vector2 { X: bx + 1.0 * s, Y: mid_y },
                        Vector2 { X: bx + tile_w - 1.0 * s, Y: mid_y },
                        &seam,
                        2.6 * s,
                        None,
                    );
                }
                if let Some(hilite) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.16)) {
                    rt.DrawLine(
                        Vector2 { X: bx + 6.0 * s, Y: mid_y + 1.6 * s },
                        Vector2 { X: bx + tile_w - 6.0 * s, Y: mid_y + 1.6 * s },
                        &hilite,
                        0.75 * s,
                        None,
                    );
                }
                // Left & right cylindrical steel hinge pins
                if let Some(pin_br) = solid(rt, rgba_u8(168, 176, 190, alpha * 0.78)) {
                    for hx in [bx + 3.0 * s, bx + tile_w - 7.0 * s] {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: hx,
                                    top: mid_y - 7.0 * s,
                                    right: hx + 4.0 * s,
                                    bottom: mid_y + 7.0 * s,
                                },
                                radiusX: 1.5 * s,
                                radiusY: 1.5 * s,
                            },
                            &pin_br,
                        );
                    }
                }
            }

            // Twin pulsing colon beads between tiles
            let pulse = if live.is_preview {
                0.65 + 0.35 * (live.anim_phase * 2.5).sin()
            } else if t.second % 2 == 0 {
                1.0
            } else {
                0.35
            };
            let col_x = tx0 + tile_w + gap * 0.5;
            if let Some(cb) = solid(rt, col_rgb(cfg.accent_rgb, alpha * pulse)) {
                for dy in [-18.0 * s, 18.0 * s] {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: col_x, Y: ty0 + tile_h * 0.5 + dy }, radiusX: 3.4 * s, radiusY: 3.4 * s },
                        &cb,
                    );
                }
            }

            // Clean floating weekday & full date below the mechanical tiles
            let date_line = spaced_upper(&format!("{}  •  {} {:02}, {}", t.weekday_name, t.month_name, t.day, t.year));
            if let Some(tf_d) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.8 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_d.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &date_line,
                    &tf_d,
                    D2D_RECT_F {
                        left: ox,
                        top: ty0 + tile_h + 8.0 * s,
                        right: ox + w,
                        bottom: oy + h - 2.0 * s,
                    },
                    ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        // =====================================================================
        // 3. TOKYO EDITORIAL — Vertical Kanji weekday + giant asymmetric time + Hanko seal
        // =====================================================================
        RainmeterSkinId::TokyoKanjiPoster => {
            // Left vertical Japanese weekday Kanji column
            let kanji = kanji_weekday(t.weekday_name);
            let col_x = ox + 10.0 * s;
            if let Some(tf_jp) = make_resolved_tf(
                dw,
                custom_fonts,
                &jp_fams,
                46.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                for (i, ch) in kanji.iter().enumerate() {
                    let cy0 = oy + (18.0 + (i as f32) * 58.0) * s;
                    let br: &ID2D1Brush = if i == 0 { ink } else { ink_soft };
                    draw_shadowed_text(
                        rt,
                        ch,
                        &tf_jp,
                        D2D_RECT_F {
                            left: col_x,
                            top: cy0,
                            right: col_x + 62.0 * s,
                            bottom: cy0 + 56.0 * s,
                        },
                        br,
                        sh_ref,
                        s,
                        false,
                    );
                }
            }

            // Authentic carved vermilion Hanko seal stamp (`秋`) beneath vertical Kanji
            let stamp_x = col_x + 14.0 * s;
            let stamp_y = oy + 198.0 * s;
            let stamp_sz = 34.0 * s;
            let stamp_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: stamp_x,
                    top: stamp_y,
                    right: stamp_x + stamp_sz,
                    bottom: stamp_y + stamp_sz,
                },
                radiusX: 4.0 * s,
                radiusY: 4.0 * s,
            };
            if let Some(st_bg) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.22)) {
                rt.FillRoundedRectangle(&stamp_rr, &st_bg);
            }
            rt.DrawRoundedRectangle(&stamp_rr, accent, 2.0 * s, None);
            if let Some(tf_seal) = make_resolved_tf(
                dw,
                custom_fonts,
                &jp_fams,
                19.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    "秋",
                    &tf_seal,
                    stamp_rr.rect,
                    accent,
                    None,
                    s,
                    false,
                );
            }

            // Vertical hairline architectural divider with glowing accent cap
            let div_x = ox + 84.0 * s;
            if let Some(div_g) = create_linear_grad(
                rt,
                (div_x, oy + 18.0 * s),
                (div_x, oy + h - 22.0 * s),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.95) },
                    D2D1_GRADIENT_STOP { position: 0.45, color: col_rgb(cfg.color_rgb, alpha * 0.45) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.color_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(
                    Vector2 { X: div_x, Y: oy + 18.0 * s },
                    Vector2 { X: div_x, Y: oy + h - 22.0 * s },
                    &div_g,
                    1.6 * s,
                    None,
                );
            }

            // Right side: towering Morganite hours + crisp Fivo light minutes + vermilion slash
            let rx = ox + 102.0 * s;
            if let Some(tf_hh) = make_resolved_tf(
                dw,
                custom_fonts,
                &tall_fams,
                138.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_hh.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &hh,
                    &tf_hh,
                    D2D_RECT_F {
                        left: rx,
                        top: oy + 10.0 * s,
                        right: ox + w,
                        bottom: oy + 132.0 * s,
                    },
                    ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            // Diagonal vermilion accent katana slash
            draw_glow_line(
                rt,
                Vector2 { X: rx + 6.0 * s, Y: oy + 132.0 * s },
                Vector2 { X: rx + 114.0 * s, Y: oy + 116.0 * s },
                cfg.accent_rgb,
                alpha,
                2.6 * s,
                round_stroke.as_ref(),
            );
            if let Some(tf_mm) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                72.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_mm.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &mm,
                    &tf_mm,
                    D2D_RECT_F {
                        left: rx + 34.0 * s,
                        top: oy + 122.0 * s,
                        right: ox + w,
                        bottom: oy + 204.0 * s,
                    },
                    ink_soft,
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
                            left: rx + 148.0 * s,
                            top: oy + 168.0 * s,
                            right: ox + w,
                            bottom: oy + 194.0 * s,
                        },
                        accent,
                        sh_ref,
                        s,
                        false,
                    );
                }
            }
            // Crisp bottom date + live seconds bar
            let m_abbr: String = t.month_name.chars().take(3).collect();
            let caption = spaced_upper(&format!("{:02} {} {}  //  {:02}S", t.day, m_abbr, t.year, t.second));
            if let Some(tf_cap) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                10.5 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &caption,
                    &tf_cap,
                    D2D_RECT_F {
                        left: rx,
                        top: oy + 210.0 * s,
                        right: ox + w,
                        bottom: oy + 234.0 * s,
                    },
                    ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            // Minimal live seconds meter track
            let bar_w = (w - 118.0 * s).max(40.0 * s);
            let frac = ((t.second as f32) / 59.0).clamp(0.03, 1.0);
            rt.DrawLine(
                Vector2 { X: rx, Y: oy + 240.0 * s },
                Vector2 { X: rx + bar_w, Y: oy + 240.0 * s },
                ink_dim,
                1.6 * s,
                round_stroke.as_ref(),
            );
            rt.DrawLine(
                Vector2 { X: rx, Y: oy + 240.0 * s },
                Vector2 { X: rx + bar_w * frac, Y: oy + 240.0 * s },
                accent,
                2.2 * s,
                round_stroke.as_ref(),
            );
        }

        // =====================================================================
        // 4. CYBER HUD MATRIX — Tactical visor reticles, split-chroma time, 60s segments
        // =====================================================================
        RainmeterSkinId::CyberVisorHud => {
            // Subtle atmospheric neon visor glow behind digits
            if let Some(rg) = create_radial_grad(
                rt,
                (ox + w * 0.5, oy + h * 0.44),
                (0.0, 0.0),
                w * 0.45,
                h * 0.48,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.16) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: ox + w * 0.5, Y: oy + h * 0.44 }, radiusX: w * 0.45, radiusY: h * 0.48 },
                    &rg,
                );
            }

            // Four precision corner HUD reticles with chamfered accent arms
            let pad = 8.0 * s;
            let arm = 22.0 * s;
            let corners = [
                (ox + pad, oy + pad, 1.0f32, 1.0f32),
                (ox + w - pad, oy + pad, -1.0, 1.0),
                (ox + pad, oy + h - pad, 1.0, -1.0),
                (ox + w - pad, oy + h - pad, -1.0, -1.0),
            ];
            for &(cx, cy, dx, dy) in &corners {
                let pts = [
                    Vector2 { X: cx + dx * arm, Y: cy },
                    Vector2 { X: cx, Y: cy },
                    Vector2 { X: cx, Y: cy + dy * (arm * 0.72) },
                ];
                draw_polyline(rt, &pts, false, accent, 1.8 * s, round_stroke.as_ref());
            }

            // Top micro telemetry bar
            let mode_str = if live.use_24h { "SYS.CLK // 24H-SYNC" } else { "SYS.CLK // 12H-SYNC" };
            let iso_str = format!("{:04}.{:02}.{:02}", t.year, month_number(t.month_name), t.day);
            if let Some(tf_hud) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                10.2 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    mode_str,
                    &tf_hud,
                    D2D_RECT_F { left: ox + 22.0 * s, top: oy + 12.0 * s, right: ox + w * 0.55, bottom: oy + 28.0 * s },
                    accent,
                    sh_ref,
                    s,
                    false,
                );
            }
            if let Some(tf_iso) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                10.2 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &iso_str,
                    &tf_iso,
                    D2D_RECT_F { left: ox + w * 0.5, top: oy + 12.0 * s, right: ox + w - 22.0 * s, bottom: oy + 28.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }

            // Main chromatic-echo holographic time (`HH:MM` + `:SS` sub-block)
            let hm_str = format!("{}:{}", hh, mm);
            if let Some(tf_big) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                64.0 * s,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_big.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let main_r = D2D_RECT_F {
                    left: ox + 18.0 * s,
                    top: oy + 24.0 * s,
                    right: ox + w - 82.0 * s,
                    bottom: oy + 102.0 * s,
                };
                // Subtle cyber chromatic offset ghost echo
                if let Some(echo_br) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.42)) {
                    draw_shadowed_text(
                        rt,
                        &hm_str,
                        &tf_big,
                        D2D_RECT_F {
                            left: main_r.left + 2.4 * s,
                            top: main_r.top + 1.0 * s,
                            right: main_r.right + 2.4 * s,
                            bottom: main_r.bottom + 1.0 * s,
                        },
                        &echo_br,
                        None,
                        s,
                        false,
                    );
                }
                draw_shadowed_text(rt, &hm_str, &tf_big, main_r, ink, sh_ref, s, false);
            }
            // Right sub-column: crisp seconds + AM/PM
            let sec_str = format!(":{:02}", t.second);
            if let Some(tf_sec) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                28.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &sec_str,
                    &tf_sec,
                    D2D_RECT_F { left: ox + w - 86.0 * s, top: oy + 36.0 * s, right: ox + w - 16.0 * s, bottom: oy + 72.0 * s },
                    accent,
                    sh_ref,
                    s,
                    false,
                );
            }
            let sub_tag = if ampm.is_empty() { "UTC+L" } else { ampm };
            if let Some(tf_sub) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                11.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    sub_tag,
                    &tf_sub,
                    D2D_RECT_F { left: ox + w - 82.0 * s, top: oy + 72.0 * s, right: ox + w - 18.0 * s, bottom: oy + 92.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }

            // 30-segment illuminated seconds bar across the bottom visor
            let segs = 30usize;
            let bar_x0 = ox + 24.0 * s;
            let bar_w = w - 48.0 * s;
            let seg_gap = 3.0 * s;
            let seg_w = ((bar_w - seg_gap * (segs - 1) as f32) / segs as f32).max(2.0 * s);
            let seg_y = oy + 105.0 * s;
            let active_segs = (((t.second as f32) / 59.0) * segs as f32).ceil() as usize;
            for i in 0..segs {
                let sx = bar_x0 + (i as f32) * (seg_w + seg_gap);
                let active = i < active_segs.max(1);
                let col = if active {
                    lerp_rgb(cfg.accent_rgb, cfg.color_rgb, (i as f32 / segs as f32) * 0.45, alpha * 0.96)
                } else {
                    col_rgb(cfg.color_rgb, alpha * 0.16)
                };
                if let Some(sb) = solid(rt, col) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: sx, top: seg_y, right: sx + seg_w, bottom: seg_y + 5.5 * s },
                            radiusX: 1.5 * s,
                            radiusY: 1.5 * s,
                        },
                        &sb,
                    );
                }
            }

            // Illuminated 7-day tactical weekday ticker
            let days = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];
            let today_i = weekday_mon0(t.weekday_name);
            let cell_w = bar_w / 7.0;
            if let Some(tf_wk) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                10.5 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                for (i, &lbl) in days.iter().enumerate() {
                    let dx0 = bar_x0 + (i as f32) * cell_w;
                    let r_day = D2D_RECT_F {
                        left: dx0 + 3.0 * s,
                        top: oy + 118.0 * s,
                        right: dx0 + cell_w - 3.0 * s,
                        bottom: oy + 139.0 * s,
                    };
                    if i == today_i {
                        if let Some(pill_bg) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.28)) {
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT { rect: r_day, radiusX: 4.0 * s, radiusY: 4.0 * s },
                                &pill_bg,
                            );
                        }
                        rt.DrawRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: r_day, radiusX: 4.0 * s, radiusY: 4.0 * s },
                            accent,
                            1.15 * s,
                            None,
                        );
                        draw_shadowed_text(rt, lbl, &tf_wk, r_day, ink, None, s, false);
                    } else {
                        draw_shadowed_text(rt, lbl, &tf_wk, r_day, ink_dim, None, s, false);
                    }
                }
            }
        }

        // =====================================================================
        // 5. RETRO CASSETTE — Smoked-acrylic cassette shell, spinning toothed reels, VU
        // =====================================================================
        RainmeterSkinId::CassetteDeckRetro => {
            let (title, artist, is_playing) = media_strings(live);
            let spin = if is_playing { live.anim_phase * 2.1 } else { 0.35 };

            // Left: Transparent smoked crystal retro cassette shell (186 x 134)
            let cx0 = ox + 10.0 * s;
            let cy0 = oy + 14.0 * s;
            let cw = 186.0 * s;
            let ch = 134.0 * s;
            let shell_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx0, top: cy0, right: cx0 + cw, bottom: cy0 + ch },
                radiusX: 11.0 * s,
                radiusY: 11.0 * s,
            };
            if let Some(sh) = sh_ref {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cx0 + 2.0 * s,
                            top: cy0 + 5.0 * s,
                            right: cx0 + cw + 2.0 * s,
                            bottom: cy0 + ch + 5.0 * s,
                        },
                        radiusX: 11.0 * s,
                        radiusY: 11.0 * s,
                    },
                    sh,
                );
            }
            // Smoked translucent acrylic body
            if let Some(body_g) = create_linear_grad(
                rt,
                (cx0, cy0),
                (cx0, cy0 + ch),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(34, 38, 50, alpha * 0.72) },
                    D2D1_GRADIENT_STOP { position: 0.55, color: rgba_u8(18, 20, 28, alpha * 0.80) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(26, 28, 38, alpha * 0.86) },
                ],
            ) {
                rt.FillRoundedRectangle(&shell_rr, &body_g);
            }
            if let Some(rim) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.34)) {
                rt.DrawRoundedRectangle(&shell_rr, &rim, 1.3 * s, None);
            }

            // Corner hex screws
            if let Some(scr) = solid(rt, rgba_u8(210, 218, 232, alpha * 0.55)) {
                for &(sx, sy) in &[
                    (cx0 + 10.0 * s, cy0 + 10.0 * s),
                    (cx0 + cw - 10.0 * s, cy0 + 10.0 * s),
                    (cx0 + 10.0 * s, cy0 + ch - 10.0 * s),
                    (cx0 + cw - 10.0 * s, cy0 + ch - 10.0 * s),
                ] {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 2.3 * s, radiusY: 2.3 * s }, &scr);
                }
            }

            // Upper album art / vintage label strip inside cassette
            let lbl_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx0 + 14.0 * s,
                    top: cy0 + 14.0 * s,
                    right: cx0 + cw - 14.0 * s,
                    bottom: cy0 + 42.0 * s,
                },
                radiusX: 5.0 * s,
                radiusY: 5.0 * s,
            };
            draw_cover_in_rrect(rt, live.cover_bmp, &lbl_rr, cfg.accent_rgb, alpha * 0.92, s);
            // Vintage horizontal stripe band across label bottom
            if let Some(band) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.92)) {
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: lbl_rr.rect.left,
                        top: lbl_rr.rect.bottom - 5.0 * s,
                        right: lbl_rr.rect.right,
                        bottom: lbl_rr.rect.bottom,
                    },
                    &band,
                );
            }

            // Clear central tape window + magnetic tape ribbon + dual toothed spinning spools
            let win_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx0 + 20.0 * s,
                    top: cy0 + 48.0 * s,
                    right: cx0 + cw - 20.0 * s,
                    bottom: cy0 + 102.0 * s,
                },
                radiusX: 8.0 * s,
                radiusY: 8.0 * s,
            };
            if let Some(wbg) = solid(rt, rgba_u8(8, 10, 14, alpha * 0.78)) {
                rt.FillRoundedRectangle(&win_rr, &wbg);
            }
            if let Some(wrim) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.24)) {
                rt.DrawRoundedRectangle(&win_rr, &wrim, 1.0 * s, None);
            }

            let sp_y = cy0 + 75.0 * s;
            let sp_l = cx0 + 55.0 * s;
            let sp_r = cx0 + cw - 55.0 * s;
            // Visible magnetic tape pack rings & connecting tape span
            if let Some(tape_br) = solid(rt, rgba_u8(64, 42, 30, alpha * 0.94)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sp_l, Y: sp_y }, radiusX: 22.0 * s, radiusY: 22.0 * s }, &tape_br);
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sp_r, Y: sp_y }, radiusX: 18.0 * s, radiusY: 18.0 * s }, &tape_br);
                rt.DrawLine(Vector2 { X: sp_l, Y: sp_y + 20.0 * s }, Vector2 { X: sp_r, Y: sp_y + 17.0 * s }, &tape_br, 2.5 * s, None);
            }
            // Dual white toothed spinning reel hubs (6 teeth rotating smoothly)
            for &(rx, rr_hub) in &[(sp_l, 13.0 * s), (sp_r, 13.0 * s)] {
                if let Some(hub_rim) = solid(rt, rgba_u8(236, 240, 248, alpha * 0.92)) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rx, Y: sp_y }, radiusX: rr_hub, radiusY: rr_hub }, &hub_rim, 2.0 * s, None);
                    for k in 0..6usize {
                        let a = spin + (k as f32 / 6.0) * TAU;
                        rt.DrawLine(
                            Vector2 { X: rx + a.cos() * (rr_hub * 0.44), Y: sp_y + a.sin() * (rr_hub * 0.44) },
                            Vector2 { X: rx + a.cos() * (rr_hub * 0.92), Y: sp_y + a.sin() * (rr_hub * 0.92) },
                            &hub_rim,
                            2.1 * s,
                            round_stroke.as_ref(),
                        );
                    }
                }
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rx, Y: sp_y }, radiusX: 4.5 * s, radiusY: 4.5 * s }, accent);
            }

            // Bottom trapezoid tape-head bridge
            let trap = [
                Vector2 { X: cx0 + 36.0 * s, Y: cy0 + ch },
                Vector2 { X: cx0 + 48.0 * s, Y: cy0 + ch - 22.0 * s },
                Vector2 { X: cx0 + cw - 48.0 * s, Y: cy0 + ch - 22.0 * s },
                Vector2 { X: cx0 + cw - 36.0 * s, Y: cy0 + ch },
            ];
            if let Some(tbr) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.09)) {
                fill_polygon(rt, &trap, &tbr);
            }
            if let Some(tl) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.24)) {
                draw_polyline(rt, &trap, false, &tl, 1.0 * s, None);
            }

            // Right side: Track typography + 12-bar glowing LED VU meter + tactile controls
            let tx = ox + 210.0 * s;
            let tr = ox + w - 8.0 * s;
            if let Some(tf_tag) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                9.5 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let status = if is_playing { "● SIDE A  •  PLAY" } else { "○ SIDE A  •  PAUSED" };
                draw_shadowed_text(
                    rt,
                    status,
                    &tf_tag,
                    D2D_RECT_F { left: tx, top: oy + 14.0 * s, right: tr, bottom: oy + 32.0 * s },
                    accent,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                16.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    title,
                    &tf_t,
                    D2D_RECT_F { left: tx, top: oy + 33.0 * s, right: tr, bottom: oy + 59.0 * s },
                    ink,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(tf_a) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                10.2 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_a.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &artist.to_uppercase(),
                    &tf_a,
                    D2D_RECT_F { left: tx, top: oy + 58.0 * s, right: tr, bottom: oy + 78.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            // Live 12-segment glowing LED VU level meter
            let vu_y = oy + 87.0 * s;
            let vu_level = sample_band(live.bands, 0.25, live.anim_phase, live.is_preview);
            let vu_lit = if is_playing { ((vu_level * 12.0).ceil() as usize).clamp(2, 12) } else { 1 };
            for i in 0..12usize {
                let bx = tx + (i as f32) * 11.2 * s;
                let col = if i < vu_lit {
                    if i >= 9 {
                        rgba_u8(255, 86, 86, alpha * 0.96)
                    } else if i >= 6 {
                        col_rgb(cfg.accent_rgb, alpha * 0.96)
                    } else {
                        rgba_u8(94, 240, 178, alpha * 0.92)
                    }
                } else {
                    col_rgb(cfg.color_rgb, alpha * 0.16)
                };
                if let Some(vb) = solid(rt, col) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: bx, top: vu_y, right: bx + 8.0 * s, bottom: vu_y + 13.0 * s },
                            radiusX: 2.0 * s,
                            radiusY: 2.0 * s,
                        },
                        &vb,
                    );
                }
            }
            // Tactile deck transport pills + clickable icons
            if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::CassetteDeckRetro) {
                for (i, &(rx0, ry0, rx1, ry1)) in rects.iter().enumerate() {
                    let hov = live.hover_btn == Some(i as u8);
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: ox + rx0 * s,
                            top: oy + ry0 * s,
                            right: ox + rx1 * s,
                            bottom: oy + ry1 * s,
                        },
                        radiusX: 6.0 * s,
                        radiusY: 6.0 * s,
                    };
                    if let Some(bg) = solid(
                        rt,
                        if hov { col_rgb(cfg.accent_rgb, alpha * 0.28) } else { rgba_u8(255, 255, 255, alpha * 0.10) },
                    ) {
                        rt.FillRoundedRectangle(&rr, &bg);
                    }
                    rt.DrawRoundedRectangle(&rr, if hov { accent } else { ink_dim }, 1.0 * s, None);
                }
                draw_transport_icons(rt, rects, ox, oy, s, is_playing, live.hover_btn, ink, accent, sh_ref);
            }
        }

        // =====================================================================
        // 6. LYRIC PRISM — Floating album art jewel with radial aura, live waveform, glass buttons
        // =====================================================================
        RainmeterSkinId::GlassPrismPlayer => {
            let (title, artist, is_playing) = media_strings(live);
            let cov_x = ox + 20.0 * s;
            let cov_y = oy + 20.0 * s;
            let cov_sz = 94.0 * s;
            let cov_cx = cov_x + cov_sz * 0.5;
            let cov_cy = cov_y + cov_sz * 0.5;
            let bass = sample_band(live.bands, 0.14, live.anim_phase, live.is_preview);

            // Lush pulsing radial ambient aura behind the album jewel
            if let Some(aura) = create_radial_grad(
                rt,
                (cov_cx, cov_cy),
                (0.0, 0.0),
                (68.0 + bass * 14.0) * s,
                (68.0 + bass * 14.0) * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * (0.42 + bass * 0.16)) },
                    D2D1_GRADIENT_STOP { position: 0.58, color: col_rgb(cfg.accent_rgb, alpha * 0.14) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cov_cx, Y: cov_cy },
                        radiusX: (68.0 + bass * 14.0) * s,
                        radiusY: (68.0 + bass * 14.0) * s,
                    },
                    &aura,
                );
            }

            let cov_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cov_x, top: cov_y, right: cov_x + cov_sz, bottom: cov_y + cov_sz },
                radiusX: 16.0 * s,
                radiusY: 16.0 * s,
            };
            if let Some(sh) = sh_ref {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cov_x + 1.5 * s,
                            top: cov_y + 5.0 * s,
                            right: cov_x + cov_sz + 1.5 * s,
                            bottom: cov_y + cov_sz + 5.0 * s,
                        },
                        radiusX: 16.0 * s,
                        radiusY: 16.0 * s,
                    },
                    sh,
                );
            }
            draw_cover_in_rrect(rt, live.cover_bmp, &cov_rr, cfg.accent_rgb, alpha, s);
            // Prismatic glass rim sheen
            if let Some(rim_g) = create_linear_grad(
                rt,
                (cov_x, cov_y),
                (cov_x + cov_sz, cov_y + cov_sz),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 255, 255, alpha * 0.62) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba_u8(255, 255, 255, alpha * 0.10) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.55) },
                ],
            ) {
                rt.DrawRoundedRectangle(&cov_rr, &rim_g, 1.5 * s, None);
            }

            let tx = ox + 132.0 * s;
            let tr = ox + w - 12.0 * s;
            // Pulsing live status beacon + label
            let dot_r = (3.0 + bass * 1.4) * s;
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: tx + 4.0 * s, Y: oy + 22.0 * s }, radiusX: dot_r, radiusY: dot_r }, accent);
            if let Some(tf_st) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                9.5 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let st_lbl = if is_playing { "N O W   P L A Y I N G" } else { "P A U S E D" };
                draw_shadowed_text(
                    rt,
                    st_lbl,
                    &tf_st,
                    D2D_RECT_F { left: tx + 13.0 * s, top: oy + 12.0 * s, right: tr, bottom: oy + 32.0 * s },
                    accent,
                    sh_ref,
                    s,
                    true,
                );
            }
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
                    D2D_RECT_F { left: tx, top: oy + 29.0 * s, right: tr, bottom: oy + 57.0 * s },
                    ink,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(tf_a) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                12.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_a.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    artist,
                    &tf_a,
                    D2D_RECT_F { left: tx, top: oy + 54.0 * s, right: tr, bottom: oy + 74.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }

            // Live 28-bar centered floating prism waveform
            let bars = 28usize;
            let wave_y = oy + 86.0 * s;
            let step = ((tr - tx) / bars as f32).max(4.0 * s);
            for i in 0..bars {
                let frac = i as f32 / (bars - 1) as f32;
                let amp = if is_playing {
                    sample_band(live.bands, frac, live.anim_phase, live.is_preview)
                } else {
                    0.14
                };
                let hh_b = (2.2 + amp * 9.5) * s;
                let bx = tx + (i as f32) * step;
                if let Some(br) = solid(rt, lerp_rgb(cfg.accent_rgb, cfg.color_rgb, frac, alpha * (0.48 + amp * 0.52))) {
                    rt.DrawLine(
                        Vector2 { X: bx, Y: wave_y - hh_b },
                        Vector2 { X: bx, Y: wave_y + hh_b },
                        &br,
                        2.5 * s,
                        round_stroke.as_ref(),
                    );
                }
            }

            // Floating frosted-glass circular Play/Pause halo + flanking prev/next
            if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::GlassPrismPlayer) {
                let (_, ry0, _, ry1) = rects[1];
                let pcx = ox + (rects[1].0 + rects[1].2) * 0.5 * s;
                let pcy = oy + (ry0 + ry1) * 0.5 * s;
                if let Some(pbg) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.28)) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: pcy }, radiusX: 15.0 * s, radiusY: 15.0 * s }, &pbg);
                }
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: pcy }, radiusX: 15.0 * s, radiusY: 15.0 * s }, accent, 1.3 * s, None);
                draw_transport_icons(rt, rects, ox, oy, s, is_playing, live.hover_btn, ink, accent, sh_ref);
            }
        }

        // =====================================================================
        // 7. HI-FI TURNTABLE — Machined strobe platter, circular spinning cover art, S-tonearm
        // =====================================================================
        RainmeterSkinId::HiFiTurntable => {
            let (title, artist, is_playing) = media_strings(live);
            let cx = ox + 80.0 * s;
            let cy = oy + 77.0 * s;
            let r_platter = 64.0 * s;
            let r_vinyl = 58.0 * s;
            let spin_rad = if is_playing { live.anim_phase * 1.1 } else { 0.4 };
            let spin_deg = spin_rad.to_degrees();

            // Platter drop shadow + machined aluminum strobe rim
            if let Some(sh) = sh_ref {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx + 2.0 * s, Y: cy + 5.0 * s }, radiusX: r_platter, radiusY: r_platter },
                    sh,
                );
            }
            if let Some(plat_g) = create_linear_grad(
                rt,
                (cx - r_platter, cy - r_platter),
                (cx + r_platter, cy + r_platter),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(186, 194, 208, alpha * 0.86) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba_u8(54, 58, 68, alpha * 0.94) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(152, 160, 174, alpha * 0.86) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_platter, radiusY: r_platter }, &plat_g);
            }
            // 24 rotating silver strobe pitch dots around the platter bevel
            if let Some(dot_br) = solid(rt, rgba_u8(245, 248, 255, alpha * 0.85)) {
                for i in 0..24usize {
                    let a = spin_rad * 0.5 + (i as f32 / 24.0) * TAU;
                    let r_d = r_platter - 3.0 * s;
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: cx + a.cos() * r_d, Y: cy + a.sin() * r_d },
                            radiusX: 1.25 * s,
                            radiusY: 1.25 * s,
                        },
                        &dot_br,
                    );
                }
            }
            // Glossy obsidian vinyl record + micro-grooves + rotating specular light fans
            if let Some(v_br) = solid(rt, rgba_u8(12, 13, 18, alpha * 0.98)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_vinyl, radiusY: r_vinyl }, &v_br);
            }
            if let Some(gr) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.11)) {
                for frac in [0.92f32, 0.83, 0.74, 0.65, 0.56] {
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_vinyl * frac, radiusY: r_vinyl * frac },
                        &gr,
                        0.75 * s,
                        None,
                    );
                }
            }
            if let Some(sheen) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.22)) {
                for base_a in [spin_rad, spin_rad + PI] {
                    draw_arc_segments(rt, cx, cy, r_vinyl * 0.78, base_a, 0.62, 8, &sheen, 3.0 * s);
                    draw_arc_segments(rt, cx, cy, r_vinyl * 0.62, base_a + 0.1, 0.48, 8, &sheen, 1.8 * s);
                }
            }
            // Spinning circular album art center label + brass spindle
            draw_cover_in_circle(rt, live.cover_bmp, cx, cy, 24.5 * s, spin_deg, cfg.accent_rgb, alpha);
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 24.5 * s, radiusY: 24.5 * s }, accent, 1.2 * s, None);
            if let Some(hole) = solid(rt, rgba_u8(22, 22, 28, alpha)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 4.0 * s, radiusY: 4.0 * s }, &hole);
            }
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 2.0 * s, radiusY: 2.0 * s }, accent);

            // Articulated brushed-aluminum S-tonearm pivoting onto grooves when playing!
            let piv = Vector2 { X: ox + 146.0 * s, Y: oy + 24.0 * s };
            let arm_bend = if is_playing {
                Vector2 { X: ox + 141.0 * s, Y: oy + 76.0 * s }
            } else {
                Vector2 { X: ox + 154.0 * s, Y: oy + 78.0 * s }
            };
            let stylus = if is_playing {
                Vector2 { X: cx + r_vinyl * 0.62, Y: cy + 22.0 * s }
            } else {
                Vector2 { X: ox + 150.0 * s, Y: oy + 114.0 * s }
            };
            // Gimbal pivot base
            if let Some(gim) = solid(rt, rgba_u8(46, 50, 62, alpha * 0.94)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: piv, radiusX: 11.0 * s, radiusY: 11.0 * s }, &gim);
            }
            if let Some(arm_br) = solid(rt, rgba_u8(228, 234, 244, alpha * 0.94)) {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: piv, radiusX: 11.0 * s, radiusY: 11.0 * s }, &arm_br, 1.4 * s, None);
                draw_smooth_spline(rt, &[piv, arm_bend, stylus], None, None, Some(&arm_br), 2.4 * s, round_stroke.as_ref());
            }
            // Glowing stylus cartridge tip
            if is_playing {
                if let Some(gl) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.45)) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: stylus, radiusX: 6.5 * s, radiusY: 6.5 * s }, &gl);
                }
            }
            rt.FillEllipse(&D2D1_ELLIPSE { point: stylus, radiusX: 3.0 * s, radiusY: 3.0 * s }, accent);

            // Right: Editorial Hi-Fi track info + clickable controls
            let tx = ox + 170.0 * s;
            let tr = ox + w - 8.0 * s;
            if let Some(tf_rpm) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                9.6 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let rpm = if is_playing { "33⅓ RPM  •  STEREO" } else { "STANDBY  •  DIRECT DRIVE" };
                draw_shadowed_text(
                    rt,
                    rpm,
                    &tf_rpm,
                    D2D_RECT_F { left: tx, top: oy + 18.0 * s, right: tr, bottom: oy + 35.0 * s },
                    accent,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &serif_fams,
                21.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    title,
                    &tf_t,
                    D2D_RECT_F { left: tx, top: oy + 36.0 * s, right: tr, bottom: oy + 66.0 * s },
                    ink,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(tf_a) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.8 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_a.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &artist.to_uppercase(),
                    &tf_a,
                    D2D_RECT_F { left: tx, top: oy + 65.0 * s, right: tr, bottom: oy + 85.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            // Hairline gold groove rule
            if let Some(rg) = create_linear_grad(
                rt,
                (tx, oy + 93.0 * s),
                (tr, oy + 93.0 * s),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.85) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(Vector2 { X: tx, Y: oy + 93.0 * s }, Vector2 { X: tr, Y: oy + 93.0 * s }, &rg, 1.3 * s, None);
            }
            if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::HiFiTurntable) {
                draw_transport_icons(rt, rects, ox, oy, s, is_playing, live.hover_btn, ink, accent, sh_ref);
            }
        }

        // =====================================================================
        // 8. SYNTHWAVE DECK — Neon bracket cover art + mirrored horizon EQ + neon controls
        // =====================================================================
        RainmeterSkinId::NeonTapeRibbon => {
            let (title, artist, is_playing) = media_strings(live);
            let cov_x = ox + 14.0 * s;
            let cov_y = oy + 20.0 * s;
            let cov_sz = 80.0 * s;
            let cov_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cov_x, top: cov_y, right: cov_x + cov_sz, bottom: cov_y + cov_sz },
                radiusX: 8.0 * s,
                radiusY: 8.0 * s,
            };
            // Neon cyan/accent underglow
            if let Some(gl) = create_radial_grad(
                rt,
                (cov_x + cov_sz * 0.5, cov_y + cov_sz * 0.5),
                (0.0, 0.0),
                62.0 * s,
                62.0 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.36) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cov_x + cov_sz * 0.5, Y: cov_y + cov_sz * 0.5 }, radiusX: 62.0 * s, radiusY: 62.0 * s },
                    &gl,
                );
            }
            draw_cover_in_rrect(rt, live.cover_bmp, &cov_rr, cfg.accent_rgb, alpha, s);
            // Glowing neon corner brackets around album cover
            let bpad = 4.0 * s;
            let blen = 14.0 * s;
            draw_polyline(
                rt,
                &[
                    Vector2 { X: cov_x - bpad, Y: cov_y + blen },
                    Vector2 { X: cov_x - bpad, Y: cov_y - bpad },
                    Vector2 { X: cov_x + blen, Y: cov_y - bpad },
                ],
                false,
                accent,
                1.8 * s,
                round_stroke.as_ref(),
            );
            draw_polyline(
                rt,
                &[
                    Vector2 { X: cov_x + cov_sz - blen, Y: cov_y + cov_sz + bpad },
                    Vector2 { X: cov_x + cov_sz + bpad, Y: cov_y + cov_sz + bpad },
                    Vector2 { X: cov_x + cov_sz + bpad, Y: cov_y + cov_sz - blen },
                ],
                false,
                accent,
                1.8 * s,
                round_stroke.as_ref(),
            );

            // Center metadata + mirrored horizon synthwave bars
            let tx = ox + 106.0 * s;
            let tr = ox + 308.0 * s;
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                17.0 * s,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    title,
                    &tf_t,
                    D2D_RECT_F { left: tx, top: oy + 16.0 * s, right: tr, bottom: oy + 44.0 * s },
                    ink,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(tf_a) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                9.8 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_a.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &artist.to_uppercase(),
                    &tf_a,
                    D2D_RECT_F { left: tx, top: oy + 43.0 * s, right: tr, bottom: oy + 62.0 * s },
                    accent,
                    sh_ref,
                    s,
                    true,
                );
            }
            // Glowing neon horizon baseline + 22 mirrored synthwave frequency columns
            let hor_y = oy + 88.0 * s;
            if let Some(hg) = create_linear_grad(
                rt,
                (tx, hor_y),
                (tr, hor_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.92) },
                    D2D1_GRADIENT_STOP { position: 0.55, color: rgba_u8(0, 240, 255, alpha * 0.85) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(Vector2 { X: tx, Y: hor_y }, Vector2 { X: tr, Y: hor_y }, &hg, 1.4 * s, None);
            }
            let nb = 22usize;
            let step = (tr - tx) / nb as f32;
            for i in 0..nb {
                let frac = i as f32 / (nb - 1) as f32;
                let amp = if is_playing {
                    sample_band(live.bands, frac, live.anim_phase, live.is_preview)
                } else {
                    0.12
                };
                let up = (2.5 + amp * 16.0) * s;
                let dn = up * 0.45;
                let bx = tx + (i as f32) * step + 2.0 * s;
                let c_up = lerp_rgb(cfg.accent_rgb, 0x00F0FF, frac, alpha * 0.94);
                let c_dn = lerp_rgb(cfg.accent_rgb, 0x00F0FF, frac, alpha * 0.34);
                if let Some(bu) = solid(rt, c_up) {
                    rt.DrawLine(Vector2 { X: bx, Y: hor_y - up }, Vector2 { X: bx, Y: hor_y }, &bu, 3.2 * s, round_stroke.as_ref());
                }
                if let Some(bd) = solid(rt, c_dn) {
                    rt.DrawLine(Vector2 { X: bx, Y: hor_y + 1.2 * s }, Vector2 { X: bx, Y: hor_y + dn }, &bd, 3.2 * s, round_stroke.as_ref());
                }
            }
            // Right neon transport cluster
            if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::NeonTapeRibbon) {
                let pcx = ox + (rects[1].0 + rects[1].2) * 0.5 * s;
                let pcy = oy + (rects[1].1 + rects[1].3) * 0.5 * s;
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: pcy }, radiusX: 15.0 * s, radiusY: 15.0 * s }, accent, 1.4 * s, None);
                draw_transport_icons(rt, rects, ox, oy, s, is_playing, live.hover_btn, ink, accent, sh_ref);
            }
        }

        // =====================================================================
        // 9. ECLIPSE CORONA — Blazing solar corona flares, velvet eclipse core, plasma sparks
        // =====================================================================
        RainmeterSkinId::SolarEclipseCorona => {
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;
            let bass = sample_band(live.bands, 0.12, live.anim_phase, live.is_preview);
            let core_r = (50.0 + bass * 4.5) * s;

            // Multi-layered pulsing radial plasma atmosphere
            if let Some(atm) = create_radial_grad(
                rt,
                (cx, cy),
                (0.0, 0.0),
                134.0 * s,
                134.0 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.32, color: col_rgb(cfg.accent_rgb, alpha * (0.48 + bass * 0.22)) },
                    D2D1_GRADIENT_STOP { position: 0.62, color: lerp_rgb(cfg.accent_rgb, 0xFF3D5A, 0.35, alpha * 0.18) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 134.0 * s, radiusY: 134.0 * s }, &atm);
            }

            // 72 audio-reactive blazing solar corona plasma rays
            let rays = 72usize;
            for i in 0..rays {
                let frac = i as f32 / rays as f32;
                let ang = frac * TAU + live.anim_phase * 0.08;
                let sym = (1.0 - (frac * 2.0 - 1.0).abs()).clamp(0.0, 1.0);
                let amp = sample_band(live.bands, sym, live.anim_phase, live.is_preview);
                let flare_wave = ((frac * 18.0 + live.anim_phase * 1.4).sin() * 0.5 + 0.5) * 0.35;
                let len = (10.0 + (amp * 0.85 + flare_wave) * 64.0) * s;
                let p0 = Vector2 { X: cx + ang.cos() * (core_r - 1.0 * s), Y: cy + ang.sin() * (core_r - 1.0 * s) };
                let p1 = Vector2 { X: cx + ang.cos() * (core_r + len), Y: cy + ang.sin() * (core_r + len) };
                if let Some(rg) = create_linear_grad(
                    rt,
                    (p0.X, p0.Y),
                    (p1.X, p1.Y),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 250, 232, alpha * 0.96) },
                        D2D1_GRADIENT_STOP { position: 0.45, color: col_rgb(cfg.accent_rgb, alpha * (0.72 + amp * 0.25)) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    ],
                ) {
                    rt.DrawLine(p0, p1, &rg, (2.2 + amp * 1.4) * s, round_stroke.as_ref());
                }
                // Floating glowing plasma embers beyond tall corona spikes
                if i % 3 == 0 && amp > 0.38 {
                    let er = core_r + len + (8.0 + (live.anim_phase * 3.0 + i as f32).sin().abs() * 6.0) * s;
                    if let Some(eb) = solid(rt, lerp_rgb(cfg.accent_rgb, 0xFFFFFF, 0.55, alpha * 0.85)) {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 { X: cx + ang.cos() * er, Y: cy + ang.sin() * er },
                                radiusX: 1.6 * s,
                                radiusY: 1.6 * s,
                            },
                            &eb,
                        );
                    }
                }
            }

            // Counter-rotating delicate outer harmonic orbital ring
            let ring_r = core_r + 14.0 * s;
            draw_arc_segments(rt, cx, cy, ring_r, -live.anim_phase * 0.5, 2.2, 16, ink_soft, 1.15 * s);
            draw_arc_segments(rt, cx, cy, ring_r, -live.anim_phase * 0.5 + PI, 1.8, 16, accent, 1.15 * s);

            // Deep obsidian eclipse moon disc with blazing diamond-ring rim highlight
            if let Some(core_g) = create_radial_grad(
                rt,
                (cx, cy),
                (core_r * 0.24, core_r * 0.24),
                core_r,
                core_r,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(16, 14, 24, alpha * 0.98) },
                    D2D1_GRADIENT_STOP { position: 0.82, color: rgba_u8(6, 6, 11, alpha * 0.99) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.95) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: core_r, radiusY: core_r }, &core_g);
            }
            // Crescent diamond-ring lens flare at 10-o'clock rim
            let dia_a = -2.25f32;
            let dx = cx + dia_a.cos() * core_r;
            let dy = cy + dia_a.sin() * core_r;
            if let Some(dg) = create_radial_grad(
                rt,
                (dx, dy),
                (0.0, 0.0),
                18.0 * s,
                18.0 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 255, 255, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.35, color: col_rgb(cfg.accent_rgb, alpha * 0.72) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dx, Y: dy }, radiusX: 18.0 * s, radiusY: 18.0 * s }, &dg);
            }
            draw_arc_segments(rt, cx, cy, core_r + 0.6 * s, dia_a - 0.65, 1.3, 12, ink, 1.9 * s);
        }

        // =====================================================================
        // 10. AURORA BOREALIS — 4-layer smooth Bezier northern-lights silk curtains + starlight
        // =====================================================================
        RainmeterSkinId::AuroraSilkBorealis => {
            let base_y = oy + h - 14.0 * s;
            let pts_n = 28usize;
            let palette = [
                (cfg.accent_rgb, 0x7C4DFFu32, 0.30f32, 1.00f32, 0.0f32),
                (0x36E8F5u32, cfg.accent_rgb, 0.34f32, 0.84f32, 1.1f32),
                (cfg.accent_rgb, cfg.color_rgb, 0.38f32, 0.66f32, 2.2f32),
                (cfg.color_rgb, cfg.accent_rgb, 0.26f32, 0.46f32, 3.3f32),
            ];

            for (layer, &(c_bot, c_top, op, h_scale, phase_off)) in palette.iter().enumerate() {
                let mut pts = Vec::with_capacity(pts_n);
                for i in 0..pts_n {
                    let fx = i as f32 / (pts_n - 1) as f32;
                    let env = (fx * PI).sin().max(0.0).powf(0.58);
                    let amp = sample_band(live.bands, fx, live.anim_phase + phase_off * 0.4, live.is_preview);
                    let ripple = ((fx * 7.5 + live.anim_phase * (1.2 + layer as f32 * 0.25) + phase_off).sin() * 0.5 + 0.5) * 0.30;
                    let height = (16.0 + (amp * 0.80 + ripple) * 98.0 * h_scale) * env * s;
                    pts.push(Vector2 {
                        X: ox + 10.0 * s + fx * (w - 20.0 * s),
                        Y: base_y - height,
                    });
                }
                let fill_g = create_linear_grad(
                    rt,
                    (ox, oy + 10.0 * s),
                    (ox, base_y),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(c_top, 0.0) },
                        D2D1_GRADIENT_STOP { position: 0.28, color: col_rgb(c_top, alpha * op * 1.15) },
                        D2D1_GRADIENT_STOP { position: 0.78, color: col_rgb(c_bot, alpha * op * 1.45) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(c_bot, 0.0) },
                    ],
                );
                let stroke_g = create_linear_grad(
                    rt,
                    (ox, base_y),
                    (ox + w, base_y),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(c_bot, 0.0) },
                        D2D1_GRADIENT_STOP { position: 0.22, color: col_rgb(c_bot, alpha * 0.96) },
                        D2D1_GRADIENT_STOP { position: 0.78, color: col_rgb(c_top, alpha * 0.96) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(c_top, 0.0) },
                    ],
                );
                // Soft optical glow halo + razor-crisp aurora crest
                draw_smooth_spline(
                    rt,
                    &pts,
                    Some(base_y),
                    fill_g.as_ref().map(|b| b as &ID2D1Brush),
                    stroke_g.as_ref().map(|b| b as &ID2D1Brush),
                    (2.8 - layer as f32 * 0.4).max(1.2) * s,
                    round_stroke.as_ref(),
                );
                if layer == 0 {
                    if let Some(gl) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.26)) {
                        draw_smooth_spline(rt, &pts, None, None, Some(&gl), 7.0 * s, round_stroke.as_ref());
                    }
                }
                // Vertical northern-lights shimmer curtains rising off layer 0 peaks
                if layer == 0 {
                    for (i, pt) in pts.iter().enumerate() {
                        if i % 2 == 1 && i > 2 && i < pts_n - 3 {
                            let ray_h = ((base_y - pt.Y) * 0.52).clamp(6.0 * s, 44.0 * s);
                            if let Some(ray_g) = create_linear_grad(
                                rt,
                                (pt.X, pt.Y),
                                (pt.X, pt.Y - ray_h),
                                &[
                                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.42) },
                                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                                ],
                            ) {
                                rt.DrawLine(
                                    *pt,
                                    Vector2 { X: pt.X, Y: pt.Y - ray_h },
                                    &ray_g,
                                    1.6 * s,
                                    round_stroke.as_ref(),
                                );
                            }
                        }
                    }
                }
            }
            // Delicate luminous horizon reflection line
            if let Some(hg) = create_linear_grad(
                rt,
                (ox, base_y),
                (ox + w, base_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: col_rgb(cfg.color_rgb, alpha * 0.55) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(Vector2 { X: ox + 16.0 * s, Y: base_y }, Vector2 { X: ox + w - 16.0 * s, Y: base_y }, &hg, 1.1 * s, None);
            }
        }

        // =====================================================================
        // 11. PRISM MIRROR EQ — 36 segmented LED prism columns + peak caps + glass reflection
        // =====================================================================
        RainmeterSkinId::PrismMirrorEQ => {
            let cols = 36usize;
            let gap = 4.2 * s;
            let pad_x = 12.0 * s;
            let col_w = ((w - pad_x * 2.0 - gap * (cols - 1) as f32) / cols as f32).max(4.0 * s);
            let hor_y = oy + h * 0.68;
            let max_blocks = 12usize;
            let blk_h = 4.4 * s;
            let blk_gap = 2.4 * s;
            let blk_pitch = blk_h + blk_gap;

            // Luminous prism horizon beam
            if let Some(hg) = create_linear_grad(
                rt,
                (ox, hor_y),
                (ox + w, hor_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.25, color: col_rgb(cfg.accent_rgb, alpha * 0.72) },
                    D2D1_GRADIENT_STOP { position: 0.75, color: col_rgb(cfg.color_rgb, alpha * 0.72) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(Vector2 { X: ox + pad_x, Y: hor_y }, Vector2 { X: ox + w - pad_x, Y: hor_y }, &hg, 1.5 * s, None);
            }

            for i in 0..cols {
                let frac = i as f32 / (cols - 1) as f32;
                let amp = sample_band(live.bands, frac, live.anim_phase, live.is_preview);
                let lit = ((amp * max_blocks as f32).round() as usize).clamp(1, max_blocks);
                let bx = ox + pad_x + (i as f32) * (col_w + gap);

                // Stacked upward prism LED blocks
                for b in 0..lit {
                    let bf = b as f32 / max_blocks as f32;
                    let by1 = hor_y - 3.0 * s - (b as f32) * blk_pitch;
                    let by0 = by1 - blk_h;
                    let col = if b == lit - 1 && lit >= 4 {
                        col_rgb(cfg.color_rgb, alpha)
                    } else {
                        lerp_rgb(cfg.accent_rgb, cfg.color_rgb, (frac * 0.45 + bf * 0.55).clamp(0.0, 1.0), alpha * (0.68 + bf * 0.32))
                    };
                    if let Some(br) = solid(rt, col) {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bx, top: by0, right: bx + col_w, bottom: by1 },
                                radiusX: 1.5 * s,
                                radiusY: 1.5 * s,
                            },
                            &br,
                        );
                    }
                }
                // Floating peak cap hovering 1 pitch slot above active stack
                let peak_y1 = hor_y - 3.0 * s - (lit as f32 + 0.5) * blk_pitch;
                if peak_y1 > oy + 4.0 * s {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: bx, top: peak_y1 - 2.2 * s, right: bx + col_w, bottom: peak_y1 },
                            radiusX: 1.0 * s,
                            radiusY: 1.0 * s,
                        },
                        ink,
                    );
                }
                // Soft mirrored downward glass reflection (up to 4 fading blocks)
                let ref_lit = (lit / 2).clamp(1, 4);
                for b in 0..ref_lit {
                    let ry0 = hor_y + 3.5 * s + (b as f32) * blk_pitch;
                    let ry1 = ry0 + blk_h * 0.85;
                    let fade = (1.0 - (b as f32 / 4.2)) * 0.32;
                    if let Some(rbr) = solid(rt, lerp_rgb(cfg.accent_rgb, cfg.color_rgb, frac * 0.5, alpha * fade)) {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bx, top: ry0, right: bx + col_w, bottom: ry1 },
                                radiusX: 1.3 * s,
                                radiusY: 1.3 * s,
                            },
                            &rbr,
                        );
                    }
                }
            }
        }

        // =====================================================================
        // 12. POLAR RADAR — Tactical phosphor sweep + concentric rings + live polar wave
        // =====================================================================
        RainmeterSkinId::PolarRadarScope => {
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;
            let r_max = 114.0 * s;

            // Translucent deep phosphor field glow
            if let Some(rg) = create_radial_grad(
                rt,
                (cx, cy),
                (0.0, 0.0),
                r_max * 1.05,
                r_max * 1.05,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.16) },
                    D2D1_GRADIENT_STOP { position: 0.72, color: col_rgb(cfg.accent_rgb, alpha * 0.06) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_max * 1.05, radiusY: r_max * 1.05 }, &rg);
            }

            // Concentric tactical range rings & crosshairs
            for frac in [0.30f32, 0.62, 0.94] {
                if let Some(rb) = solid(rt, col_rgb(cfg.accent_rgb, alpha * (0.20 + frac * 0.24))) {
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_max * frac, radiusY: r_max * frac },
                        &rb,
                        1.0 * s,
                        None,
                    );
                }
            }
            if let Some(ax) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.24)) {
                rt.DrawLine(Vector2 { X: cx - r_max, Y: cy }, Vector2 { X: cx + r_max, Y: cy }, &ax, 0.85 * s, None);
                rt.DrawLine(Vector2 { X: cx, Y: cy - r_max }, Vector2 { X: cx, Y: cy + r_max }, &ax, 0.85 * s, None);
            }
            // Perimeter compass ticks
            for i in 0..36usize {
                let a = (i as f32 / 36.0) * TAU;
                let r0 = if i % 3 == 0 { r_max * 0.90 } else { r_max * 0.94 };
                rt.DrawLine(
                    Vector2 { X: cx + a.cos() * r0, Y: cy + a.sin() * r0 },
                    Vector2 { X: cx + a.cos() * r_max, Y: cy + a.sin() * r_max },
                    if i % 9 == 0 { accent } else { ink_dim },
                    if i % 9 == 0 { 1.6 * s } else { 0.85 * s },
                    None,
                );
            }

            // Multi-step fading phosphor radar sweep fan
            let sweep_ang = (live.anim_phase * 1.35) % TAU - FRAC_PI_2;
            let trail_steps = 12usize;
            for k in 0..trail_steps {
                let t0 = k as f32 / trail_steps as f32;
                let t1 = (k + 1) as f32 / trail_steps as f32;
                let a0 = sweep_ang - t1 * 1.05;
                let a1 = sweep_ang - t0 * 1.05;
                let fade = (1.0 - t0).powf(2.0) * 0.26;
                let tri = [
                    Vector2 { X: cx, Y: cy },
                    Vector2 { X: cx + a0.cos() * (r_max * 0.94), Y: cy + a0.sin() * (r_max * 0.94) },
                    Vector2 { X: cx + a1.cos() * (r_max * 0.94), Y: cy + a1.sin() * (r_max * 0.94) },
                ];
                if let Some(fb) = solid(rt, col_rgb(cfg.accent_rgb, alpha * fade)) {
                    fill_polygon(rt, &tri, &fb);
                }
            }
            // Sharp leading phosphor sweep beam
            draw_glow_line(
                rt,
                Vector2 { X: cx, Y: cy },
                Vector2 { X: cx + sweep_ang.cos() * (r_max * 0.94), Y: cy + sweep_ang.sin() * (r_max * 0.94) },
                cfg.accent_rgb,
                alpha,
                1.6 * s,
                round_stroke.as_ref(),
            );

            // Live audio-reactive closed polar waveform polygon + glowing blips + degree labels
            let pts_n = 48usize;
            let mut poly = Vec::with_capacity(pts_n);
            for i in 0..pts_n {
                let frac = i as f32 / pts_n as f32;
                let a = frac * TAU - FRAC_PI_2;
                let sym = (1.0 - (frac * 2.0 - 1.0).abs()).clamp(0.0, 1.0);
                let amp = sample_band(live.bands, sym, live.anim_phase, live.is_preview);
                let rr = r_max * (0.30 + amp * 0.60);
                poly.push(Vector2 { X: cx + a.cos() * rr, Y: cy + a.sin() * rr });
            }
            if let Some(pfill) = create_radial_grad(
                rt,
                (cx, cy),
                (0.0, 0.0),
                r_max * 0.92,
                r_max * 0.92,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.14) },
                    D2D1_GRADIENT_STOP { position: 0.72, color: col_rgb(cfg.accent_rgb, alpha * 0.38) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.color_rgb, alpha * 0.52) },
                ],
            ) {
                fill_polygon(rt, &poly, &pfill);
            }
            if let Some(glow_l) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.38)) {
                draw_polyline(rt, &poly, true, &glow_l, 5.0 * s, round_stroke.as_ref());
            }
            draw_polyline(rt, &poly, true, accent, 2.0 * s, round_stroke.as_ref());
            for (i, pt) in poly.iter().enumerate() {
                if i % 6 == 0 {
                    if let Some(bg) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.42)) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: *pt, radiusX: 5.0 * s, radiusY: 5.0 * s }, &bg);
                    }
                    rt.FillEllipse(&D2D1_ELLIPSE { point: *pt, radiusX: 2.4 * s, radiusY: 2.4 * s }, ink);
                }
            }
            if let Some(tf_deg) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                8.8 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                for &(lbl, lx, ly) in &[
                    ("000", cx, cy - r_max - 9.0 * s),
                    ("090", cx + r_max + 12.0 * s, cy),
                    ("180", cx, cy + r_max + 9.0 * s),
                    ("270", cx - r_max - 12.0 * s, cy),
                ] {
                    draw_shadowed_text(
                        rt,
                        lbl,
                        &tf_deg,
                        D2D_RECT_F { left: lx - 16.0 * s, top: ly - 7.0 * s, right: lx + 16.0 * s, bottom: ly + 7.0 * s },
                        ink_soft,
                        None,
                        s,
                        false,
                    );
                }
            }
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 3.4 * s, radiusY: 3.4 * s }, ink);
        }

        // =====================================================================
        // 13. DIORAMA WEATHER — Condition-reactive sculpted sky art + giant editorial temp
        // =====================================================================
        RainmeterSkinId::AtmosphericWeather => {
            let cond_l = live.weather_cond.to_ascii_lowercase();
            let is_night = t.hour < 6 || t.hour >= 20;
            let is_rain = cond_l.contains("rain") || cond_l.contains("drizzle") || cond_l.contains("shower") || cond_l.contains("storm");
            let is_cloud = is_rain || cond_l.contains("cloud") || cond_l.contains("overcast") || cond_l.contains("mist") || cond_l.contains("fog");

            // Left sculpted atmospheric diorama (126 x 126 area)
            let dcx = ox + 66.0 * s;
            let dcy = oy + 62.0 * s;

            // Radial atmospheric sky halo
            if let Some(sky_g) = create_radial_grad(
                rt,
                (dcx, dcy),
                (0.0, 0.0),
                62.0 * s,
                62.0 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.34) },
                    D2D1_GRADIENT_STOP { position: 0.65, color: col_rgb(cfg.accent_rgb, alpha * 0.09) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: 62.0 * s, radiusY: 62.0 * s }, &sky_g);
            }

            if is_night && !is_rain {
                // Sculpted translucent vector crescent moon (zero opaque cutout!) + starlets
                let mx = dcx - 4.0 * s;
                let my = dcy - 8.0 * s;
                let r_out = 27.0 * s;
                let ix = mx + 11.5 * s;
                let iy = my - 8.5 * s;
                let r_in = 22.0 * s;
                // Compute true crescent boundary polygon (outer arc clockwise, inner arc counter-clockwise)
                let mut cres = Vec::with_capacity(56);
                let a0_out = -0.78f32;
                let a1_out = 3.22f32;
                for k in 0..=28usize {
                    let a = a0_out + (k as f32 / 28.0) * (a1_out - a0_out);
                    cres.push(Vector2 { X: mx + a.cos() * r_out, Y: my + a.sin() * r_out });
                }
                let p_end = cres[cres.len() - 1];
                let p_start = cres[0];
                let mut b0 = (p_end.Y - iy).atan2(p_end.X - ix);
                let b1 = (p_start.Y - iy).atan2(p_start.X - ix);
                if b0 < b1 {
                    b0 += TAU;
                }
                for k in 1..27usize {
                    let b = b0 - (k as f32 / 27.0) * (b0 - b1);
                    cres.push(Vector2 { X: ix + b.cos() * r_in, Y: iy + b.sin() * r_in });
                }
                if let Some(mg) = create_linear_grad(
                    rt,
                    (mx - r_out, my - r_out),
                    (mx + r_out, my + r_out),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 252, 232, alpha) },
                        D2D1_GRADIENT_STOP { position: 0.55, color: col_rgb(cfg.accent_rgb, alpha * 0.96) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(cfg.accent_rgb, 0xFF8C42, 0.35, alpha * 0.92) },
                    ],
                ) {
                    fill_polygon(rt, &cres, &mg);
                }
                // Soft silver-mist cloud wisp floating across lower moon horizon
                let wy = dcy + 16.0 * s;
                if let Some(mist_g) = create_linear_grad(
                    rt,
                    (dcx, wy - 12.0 * s),
                    (dcx, wy + 14.0 * s),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(232, 240, 255, alpha * 0.62) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(152, 174, 212, alpha * 0.24) },
                    ],
                ) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx + 8.0 * s, Y: wy - 2.0 * s }, radiusX: 20.0 * s, radiusY: 12.0 * s }, &mist_g);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx + 26.0 * s, Y: wy + 3.0 * s }, radiusX: 15.0 * s, radiusY: 9.0 * s }, &mist_g);
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: dcx - 12.0 * s, top: wy + 1.0 * s, right: dcx + 42.0 * s, bottom: wy + 12.0 * s },
                            radiusX: 5.5 * s,
                            radiusY: 5.5 * s,
                        },
                        &mist_g,
                    );
                }
                // Twinkling 4-point starlets
                for &(sx, sy, sr) in &[
                    (dcx + 26.0 * s, dcy - 28.0 * s, 5.0 * s),
                    (dcx - 34.0 * s, dcy - 22.0 * s, 3.4 * s),
                    (dcx + 34.0 * s, dcy - 8.0 * s, 3.0 * s),
                ] {
                    rt.DrawLine(Vector2 { X: sx - sr, Y: sy }, Vector2 { X: sx + sr, Y: sy }, ink, 1.4 * s, round_stroke.as_ref());
                    rt.DrawLine(Vector2 { X: sx, Y: sy - sr }, Vector2 { X: sx, Y: sy + sr }, ink, 1.4 * s, round_stroke.as_ref());
                }
            } else {
                // Blazing layered sun orb + animated rotating rays
                let sun_x = dcx - 8.0 * s;
                let sun_y = dcy - 10.0 * s;
                let sun_r = 22.0 * s;
                for i in 0..12usize {
                    let a = live.anim_phase * 0.25 + (i as f32 / 12.0) * TAU;
                    let r0 = sun_r + 5.0 * s;
                    let r1 = sun_r + if i % 2 == 0 { 13.0 * s } else { 9.0 * s };
                    rt.DrawLine(
                        Vector2 { X: sun_x + a.cos() * r0, Y: sun_y + a.sin() * r0 },
                        Vector2 { X: sun_x + a.cos() * r1, Y: sun_y + a.sin() * r1 },
                        accent,
                        if i % 2 == 0 { 2.0 * s } else { 1.3 * s },
                        round_stroke.as_ref(),
                    );
                }
                if let Some(sg) = create_radial_grad(
                    rt,
                    (sun_x, sun_y),
                    (-6.0 * s, -6.0 * s),
                    sun_r,
                    sun_r,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 255, 240, alpha) },
                        D2D1_GRADIENT_STOP { position: 0.6, color: col_rgb(cfg.accent_rgb, alpha) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(cfg.accent_rgb, 0xFF6B35, 0.45, alpha) },
                    ],
                ) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sun_x, Y: sun_y }, radiusX: sun_r, radiusY: sun_r }, &sg);
                }
            }

            // Sculpted foreground frosted volumetric cloud (always adds depth on cloudy/rain/partly)
            if is_cloud || !is_night {
                let cl_y = dcy + 14.0 * s;
                if let Some(cl_g) = create_linear_grad(
                    rt,
                    (dcx, cl_y - 24.0 * s),
                    (dcx, cl_y + 18.0 * s),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 255, 255, alpha * 0.96) },
                        D2D1_GRADIENT_STOP { position: 0.65, color: rgba_u8(216, 228, 246, alpha * 0.90) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(168, 186, 214, alpha * 0.84) },
                    ],
                ) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx - 12.0 * s, Y: cl_y + 2.0 * s }, radiusX: 20.0 * s, radiusY: 16.0 * s }, &cl_g);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx + 12.0 * s, Y: cl_y - 4.0 * s }, radiusX: 24.0 * s, radiusY: 20.0 * s }, &cl_g);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx + 30.0 * s, Y: cl_y + 4.0 * s }, radiusX: 16.0 * s, radiusY: 14.0 * s }, &cl_g);
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: dcx - 30.0 * s,
                                top: cl_y + 2.0 * s,
                                right: dcx + 44.0 * s,
                                bottom: cl_y + 18.0 * s,
                            },
                            radiusX: 8.0 * s,
                            radiusY: 8.0 * s,
                        },
                        &cl_g,
                    );
                }
            }
            // Animated diagonal raindrop streaks when raining
            if is_rain {
                if let Some(rbr) = solid(rt, rgba_u8(122, 214, 255, alpha * 0.88)) {
                    for k in 0..4usize {
                        let off = ((live.anim_phase * 2.4 + k as f32 * 0.35).fract()) * 16.0 * s;
                        let rx = dcx - 18.0 * s + (k as f32) * 16.0 * s;
                        let ry = dcy + 34.0 * s + off * 0.5;
                        rt.DrawLine(
                            Vector2 { X: rx, Y: ry },
                            Vector2 { X: rx - 4.0 * s, Y: ry + 11.0 * s },
                            &rbr,
                            1.8 * s,
                            round_stroke.as_ref(),
                        );
                    }
                }
            }

            // Right editorial temperature + geometric vector degree ring + city + condition
            let rx = ox + 134.0 * s;
            let rr_x = ox + w - 8.0 * s;
            let temp_num = format!("{}", live.weather_temp_c.round() as i32);
            let sf_light: [PCWSTR; 3] = [w!("SF Pro Display"), w!("Fivo Sans"), w!("Segoe UI Light")];
            if let Some(tf_tmp) = make_resolved_tf(
                dw,
                custom_fonts,
                &sf_light,
                64.0 * s,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_tmp.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &temp_num,
                    &tf_tmp,
                    D2D_RECT_F { left: rx, top: oy + 6.0 * s, right: rr_x, bottom: oy + 80.0 * s },
                    ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            // Crisp sculpted vector degree ring (`°`) positioned cleanly beside the digits
            let deg_x = rx + (temp_num.len() as f32 * 36.0 + 10.0) * s;
            let deg_y = oy + 24.0 * s;
            if let Some(sh) = sh_ref {
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: deg_x, Y: deg_y + 1.8 * s }, radiusX: 6.2 * s, radiusY: 6.2 * s },
                    sh,
                    2.6 * s,
                    None,
                );
            }
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: deg_x, Y: deg_y }, radiusX: 6.2 * s, radiusY: 6.2 * s },
                accent,
                2.5 * s,
                None,
            );
            let cond_txt = if live.weather_cond.is_empty() { "Clear Sky" } else { live.weather_cond };
            if let Some(tf_c) = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                14.5 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_c.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    cond_txt,
                    &tf_c,
                    D2D_RECT_F { left: rx + 2.0 * s, top: oy + 78.0 * s, right: rr_x, bottom: oy + 102.0 * s },
                    accent,
                    sh_ref,
                    s,
                    true,
                );
            }
            let city_txt = if live.weather_city.is_empty() { "LOCAL SKY" } else { live.weather_city };
            let phase_lbl = if is_night { "NIGHT" } else if t.hour < 12 { "MORNING" } else if t.hour < 17 { "DAYLIGHT" } else { "DUSK" };
            let meta = spaced_upper(&format!("{}  •  {}", city_txt, phase_lbl));
            if let Some(tf_m) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                10.2 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_m.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &meta,
                    &tf_m,
                    D2D_RECT_F { left: rx + 2.0 * s, top: oy + 102.0 * s, right: rr_x, bottom: oy + 124.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            // Delicate gradient underline beneath weather metrics
            if let Some(ug) = create_linear_grad(
                rt,
                (ox + 18.0 * s, oy + 136.0 * s),
                (rr_x, oy + 136.0 * s),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.45, color: col_rgb(cfg.accent_rgb, alpha * 0.72) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(Vector2 { X: ox + 18.0 * s, Y: oy + 136.0 * s }, Vector2 { X: rr_x, Y: oy + 136.0 * s }, &ug, 1.3 * s, None);
            }
        }

        // =====================================================================
        // 14. AVIONICS HUD — Precision segmented needle gauges + live load heartbeat ribbon
        // =====================================================================
        RainmeterSkinId::TelemetryCockpit => {
            let gauges: [(&str, f32); 3] = [
                ("CPU", live.cpu_pct.clamp(0.0, 100.0)),
                ("RAM", live.ram_pct.clamp(0.0, 100.0)),
                ("BAT", live.bat_pct.clamp(0.0, 100.0)),
            ];
            let r_g = 38.0 * s;
            let start_a = 140.0f32.to_radians();
            let sweep_a = 260.0f32.to_radians();

            for (idx, &(lbl, val)) in gauges.iter().enumerate() {
                let gcx = ox + (68.0 + idx as f32 * 142.0) * s;
                let gcy = oy + 52.0 * s;
                let frac = (val / 100.0).clamp(0.02, 1.0);

                // Subtle radial instrument glow
                if let Some(ig) = create_radial_grad(
                    rt,
                    (gcx, gcy),
                    (0.0, 0.0),
                    r_g * 1.15,
                    r_g * 1.15,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.14) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    ],
                ) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gcx, Y: gcy }, radiusX: r_g * 1.15, radiusY: r_g * 1.15 }, &ig);
                }

                // 20 precision radial scale ticks
                let ticks = 20usize;
                for k in 0..=ticks {
                    let tf = k as f32 / ticks as f32;
                    let a = start_a + tf * sweep_a;
                    let lit = tf <= frac;
                    let r0 = r_g - if k % 5 == 0 { 7.5 * s } else { 4.2 * s };
                    let r1 = r_g + 1.5 * s;
                    let col = if lit {
                        if tf > 0.82 && idx != 2 {
                            rgba_u8(255, 96, 96, alpha * 0.96)
                        } else {
                            lerp_rgb(cfg.accent_rgb, cfg.color_rgb, tf * 0.35, alpha * 0.96)
                        }
                    } else {
                        col_rgb(cfg.color_rgb, alpha * 0.18)
                    };
                    if let Some(tb) = solid(rt, col) {
                        rt.DrawLine(
                            Vector2 { X: gcx + a.cos() * r0, Y: gcy + a.sin() * r0 },
                            Vector2 { X: gcx + a.cos() * r1, Y: gcy + a.sin() * r1 },
                            &tb,
                            if k % 5 == 0 { 2.0 * s } else { 1.3 * s },
                            round_stroke.as_ref(),
                        );
                    }
                }
                // Glowing active inner arc + analog avionics needle
                draw_arc_segments(rt, gcx, gcy, r_g - 10.5 * s, start_a, sweep_a * frac, 24, accent, 2.2 * s);
                let n_ang = start_a + sweep_a * frac;
                draw_glow_line(
                    rt,
                    Vector2 { X: gcx + n_ang.cos() * 14.0 * s, Y: gcy + n_ang.sin() * 14.0 * s },
                    Vector2 { X: gcx + n_ang.cos() * (r_g - 2.0 * s), Y: gcy + n_ang.sin() * (r_g - 2.0 * s) },
                    cfg.accent_rgb,
                    alpha,
                    1.6 * s,
                    round_stroke.as_ref(),
                );

                // Crisp tabular value + avionics label
                if let Some(tf_v) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &mono_fams,
                    15.5 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        &format!("{:02}%", val.round() as i32),
                        &tf_v,
                        D2D_RECT_F { left: gcx - 32.0 * s, top: gcy - 10.0 * s, right: gcx + 32.0 * s, bottom: gcy + 12.0 * s },
                        ink,
                        sh_ref,
                        s,
                        false,
                    );
                }
                if let Some(tf_l) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &mono_fams,
                    9.8 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        lbl,
                        &tf_l,
                        D2D_RECT_F { left: gcx - 28.0 * s, top: gcy + 19.0 * s, right: gcx + 28.0 * s, bottom: gcy + 36.0 * s },
                        accent,
                        sh_ref,
                        s,
                        false,
                    );
                }
            }

            // Bottom integrated live load heartbeat ribbon + status readout
            let wy = oy + 116.0 * s;
            let wx0 = ox + 18.0 * s;
            let wx1 = ox + w - 108.0 * s;
            let load_amp = ((live.cpu_pct + live.ram_pct) * 0.005).clamp(0.18, 0.95);
            let mut wpts = Vec::with_capacity(24);
            for i in 0..24usize {
                let fx = i as f32 / 23.0;
                let wave = (fx * 14.0 - live.anim_phase * 2.2).sin() * (fx * PI).sin() * load_amp * 11.0 * s;
                wpts.push(Vector2 { X: wx0 + fx * (wx1 - wx0), Y: wy - wave });
            }
            if let Some(wg) = create_linear_grad(
                rt,
                (wx0, wy),
                (wx1, wy),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: col_rgb(cfg.accent_rgb, alpha * 0.92) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.color_rgb, alpha * 0.92) },
                ],
            ) {
                draw_smooth_spline(rt, &wpts, None, None, Some(&wg), 1.8 * s, round_stroke.as_ref());
            }
            let status_txt = if live.cpu_pct > 75.0 { "SYS.HIGH" } else { "SYS.NOMINAL" };
            if let Some(tf_st) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                9.8 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    status_txt,
                    &tf_st,
                    D2D_RECT_F { left: wx1, top: oy + 104.0 * s, right: ox + w - 16.0 * s, bottom: oy + 128.0 * s },
                    accent,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        // =====================================================================
        // 15. HORIZON WEEK — Editorial rolling 7-day calendar strip + illuminated today pill
        // =====================================================================
        RainmeterSkinId::CalendarRibbonWeek => {
            let week = compute_rolling_week(t);
            let hdr = spaced_upper(&format!("{}  •  {}", t.month_name, t.year));
            if let Some(tf_hdr) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.8 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &hdr,
                    &tf_hdr,
                    D2D_RECT_F { left: ox, top: oy + 4.0 * s, right: ox + w, bottom: oy + 26.0 * s },
                    accent,
                    sh_ref,
                    s,
                    false,
                );
            }

            // Month elapsed subtle gradient underline
            let bar_x0 = ox + 34.0 * s;
            let bar_w = w - 68.0 * s;
            let bar_y = oy + 31.0 * s;
            let dim = days_in_month(t.year, month_number(t.month_name)) as f32;
            let m_frac = (t.day as f32 / dim.max(28.0)).clamp(0.05, 1.0);
            rt.DrawLine(Vector2 { X: bar_x0, Y: bar_y }, Vector2 { X: bar_x0 + bar_w, Y: bar_y }, ink_dim, 1.0 * s, None);
            draw_glow_line(
                rt,
                Vector2 { X: bar_x0, Y: bar_y },
                Vector2 { X: bar_x0 + bar_w * m_frac, Y: bar_y },
                cfg.accent_rgb,
                alpha,
                1.6 * s,
                round_stroke.as_ref(),
            );

            // 7 rolling day columns with glowing elevated Today capsule
            let cell_w = (w - 24.0 * s) / 7.0;
            let tf_lbl = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                10.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            let tf_num = make_resolved_tf(
                dw,
                custom_fonts,
                &display_fams,
                22.0 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            for (i, &(dlbl, dnum, is_today)) in week.iter().enumerate() {
                let cx0 = ox + 12.0 * s + (i as f32) * cell_w;
                let cxm = cx0 + cell_w * 0.5;
                if is_today {
                    let pill_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cxm - 26.0 * s,
                            top: oy + 38.0 * s,
                            right: cxm + 26.0 * s,
                            bottom: oy + 106.0 * s,
                        },
                        radiusX: 14.0 * s,
                        radiusY: 14.0 * s,
                    };
                    if let Some(glow) = create_radial_grad(
                        rt,
                        (cxm, oy + 72.0 * s),
                        (0.0, 0.0),
                        40.0 * s,
                        40.0 * s,
                        &[
                            D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.36) },
                            D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                        ],
                    ) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cxm, Y: oy + 72.0 * s }, radiusX: 40.0 * s, radiusY: 40.0 * s }, &glow);
                    }
                    if let Some(pbg) = create_linear_grad(
                        rt,
                        (cxm, pill_rr.rect.top),
                        (cxm, pill_rr.rect.bottom),
                        &[
                            D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.32) },
                            D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.14) },
                        ],
                    ) {
                        rt.FillRoundedRectangle(&pill_rr, &pbg);
                    }
                    rt.DrawRoundedRectangle(&pill_rr, accent, 1.45 * s, None);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cxm, Y: oy + 99.0 * s }, radiusX: 2.4 * s, radiusY: 2.4 * s }, accent);
                }
                if let Some(ref tf) = tf_lbl {
                    draw_shadowed_text(
                        rt,
                        dlbl,
                        tf,
                        D2D_RECT_F { left: cx0, top: oy + 42.0 * s, right: cx0 + cell_w, bottom: oy + 62.0 * s },
                        if is_today { accent } else { ink_dim },
                        sh_ref,
                        s,
                        false,
                    );
                }
                if let Some(ref tf) = tf_num {
                    draw_shadowed_text(
                        rt,
                        &format!("{:02}", dnum),
                        tf,
                        D2D_RECT_F { left: cx0, top: oy + 60.0 * s, right: cx0 + cell_w, bottom: oy + 94.0 * s },
                        if is_today { ink } else { ink_soft },
                        sh_ref,
                        s,
                        false,
                    );
                }
            }
        }

        // =====================================================================
        // 16. SOLSTICE HORIZON — Live 24h daylight solar arc, glowing sun/moon orb & greeting
        // =====================================================================
        RainmeterSkinId::SolarDaylightArc => {
            let hor_y = oy + 82.0 * s;
            let arc_x0 = ox + 36.0 * s;
            let arc_x1 = ox + w - 36.0 * s;
            let arc_w = arc_x1 - arc_x0;
            let arc_h = 58.0 * s;

            // Compute smooth sun/moon progression along the parabolic solar horizon (06:00..18:00 daytime, else night)
            let hour_f = t.hour as f32 + (t.minute as f32) / 60.0;
            let is_day = (6.0..18.5).contains(&hour_f);
            let prog = if is_day {
                ((hour_f - 6.0) / 12.5).clamp(0.04, 0.96)
            } else {
                let nh = if hour_f >= 18.5 { hour_f - 18.5 } else { hour_f + 5.5 };
                (nh / 11.5).clamp(0.04, 0.96)
            };

            // Full celestial dotted arc curve + illuminated elapsed trail
            let steps = 36usize;
            let mut full_pts = Vec::with_capacity(steps + 1);
            let mut lit_pts = Vec::new();
            for i in 0..=steps {
                let f = i as f32 / steps as f32;
                let px = arc_x0 + f * arc_w;
                let py = hor_y - (f * PI).sin() * arc_h;
                let pt = Vector2 { X: px, Y: py };
                full_pts.push(pt);
                if f <= prog {
                    lit_pts.push(pt);
                }
            }
            let orb_x = arc_x0 + prog * arc_w;
            let orb_y = hor_y - (prog * PI).sin() * arc_h;
            lit_pts.push(Vector2 { X: orb_x, Y: orb_y });

            // Soft glowing gradient curtain beneath elapsed arc
            if let Some(fill_g) = create_linear_grad(
                rt,
                (arc_x0, oy + 20.0 * s),
                (arc_x0, hor_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.24) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                draw_smooth_spline(rt, &lit_pts, Some(hor_y), Some(&fill_g), None, 0.0, None);
            }
            // Remaining unelapsed arc as refined constellation dots
            for (i, pt) in full_pts.iter().enumerate() {
                if (i as f32 / steps as f32) > prog && i % 2 == 0 {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: *pt, radiusX: 1.2 * s, radiusY: 1.2 * s }, ink_dim);
                }
            }
            // Illuminated golden/lunar elapsed arc
            if let Some(arc_g) = create_linear_grad(
                rt,
                (arc_x0, hor_y),
                (orb_x, orb_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.25) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.98) },
                ],
            ) {
                draw_smooth_spline(rt, &lit_pts, None, None, Some(&arc_g), 2.2 * s, round_stroke.as_ref());
            }

            // Luminous Sun or Moon orb resting on the celestial curve
            if let Some(og) = create_radial_grad(
                rt,
                (orb_x, orb_y),
                (0.0, 0.0),
                20.0 * s,
                20.0 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 254, 240, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.36, color: col_rgb(cfg.accent_rgb, alpha * 0.85) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: orb_x, Y: orb_y }, radiusX: 20.0 * s, radiusY: 20.0 * s }, &og);
            }
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: orb_x, Y: orb_y }, radiusX: 6.2 * s, radiusY: 6.2 * s }, ink);

            // Horizon line + Sunrise / Sunset time anchors
            if let Some(hg) = create_linear_grad(
                rt,
                (ox + 16.0 * s, hor_y),
                (ox + w - 16.0 * s, hor_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.color_rgb, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.22, color: col_rgb(cfg.color_rgb, alpha * 0.48) },
                    D2D1_GRADIENT_STOP { position: 0.78, color: col_rgb(cfg.color_rgb, alpha * 0.48) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.color_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(Vector2 { X: ox + 16.0 * s, Y: hor_y }, Vector2 { X: ox + w - 16.0 * s, Y: hor_y }, &hg, 1.2 * s, None);
            }
            if let Some(tf_an) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                9.2 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let (l_lbl, r_lbl) = if is_day { ("06:00", "18:30") } else { ("18:30", "06:00") };
                draw_shadowed_text(rt, l_lbl, &tf_an, D2D_RECT_F { left: ox + 10.0 * s, top: hor_y + 3.0 * s, right: ox + 64.0 * s, bottom: hor_y + 18.0 * s }, ink_dim, None, s, false);
                draw_shadowed_text(rt, r_lbl, &tf_an, D2D_RECT_F { left: ox + w - 64.0 * s, top: hor_y + 3.0 * s, right: ox + w - 10.0 * s, bottom: hor_y + 18.0 * s }, ink_dim, None, s, false);
            }

            // Editorial serif greeting + subtle CPU • BAT micro-telemetry below horizon
            let greet = match t.hour {
                5..=11 => "Good Morning",
                12..=16 => "Good Afternoon",
                17..=20 => "Golden Evening",
                _ => "Quiet Midnight",
            };
            if let Some(tf_gr) = make_resolved_tf(
                dw,
                custom_fonts,
                &serif_fams,
                22.0 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    greet,
                    &tf_gr,
                    D2D_RECT_F { left: ox, top: hor_y + 8.0 * s, right: ox + w, bottom: hor_y + 38.0 * s },
                    ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            let sys_line = spaced_upper(&format!(
                "{}:{} {}  •  CPU {}%  •  BAT {}%",
                hh,
                mm,
                ampm,
                live.cpu_pct.round() as i32,
                live.bat_pct.round() as i32
            ));
            if let Some(tf_sys) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                9.8 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &sys_line,
                    &tf_sys,
                    D2D_RECT_F { left: ox, top: hor_y + 38.0 * s, right: ox + w, bottom: oy + h - 2.0 * s },
                    accent,
                    sh_ref,
                    s,
                    true,
                );
            }
        }

        _ => {}
    }
}
