//! Artisan Collector custom desktop skins — 10 luxury Direct2D skins spanning
//! Tourbillon Noir (Horology & Tube Hi-Fi), Kyoto Hinoki Atelier (Washi, Brass & Walnut),
//! Orbital Telemetry MK-II (Aerospace HUD), and Prismatic Crystal Ribbons.
//!
//! Every skin honors `cfg.color_rgb`, `cfg.accent_rgb`, `cfg.opacity_pct`, and `cfg.use_shadow`
//! so the in-Studio HSV Color Picker and desktop live controls update them in real time.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Brush, ID2D1RadialGradientBrush, ID2D1RenderTarget, ID2D1SolidColorBrush,
    ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_BRUSH_PROPERTIES,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BRUSH_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINE_JOIN_ROUND,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFontCollection, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_LIGHT,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{RainmeterSkinConfig, RainmeterSkinId};
use crate::desktop_widgets::{create_linear_grad, make_resolved_tf, rgba_u8, LocalTimeInfo};

use super::{
    col_rgb, draw_arc_segments, draw_shadowed_text, draw_transport_icons, fill_polygon,
    format_clock_hm, lerp_rgb, rainmeter_media_button_rects, sample_band, solid,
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

unsafe fn draw_cover_rounded(
    rt: &ID2D1RenderTarget,
    bmp: &ID2D1Bitmap,
    rect: D2D_RECT_F,
    radius: f32,
    alpha: f32,
) {
    let sz = bmp.GetSize();
    if sz.width <= 1.0 || sz.height <= 1.0 {
        return;
    }
    let rw = (rect.right - rect.left).max(1.0);
    let rh = (rect.bottom - rect.top).max(1.0);
    let sc = (rw / sz.width).max(rh / sz.height);
    let dw = sz.width * sc;
    let dh = sz.height * sc;
    let dx = rect.left + (rw - dw) * 0.5;
    let dy = rect.top + (rh - dh) * 0.5;
    let bmp_props = D2D1_BITMAP_BRUSH_PROPERTIES {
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
            M31: dx,
            M32: dy,
        },
    };
    if let Ok(bbr) = rt.CreateBitmapBrush(Some(bmp), Some(&bmp_props), Some(&br_props)) {
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect,
                radiusX: radius,
                radiusY: radius,
            },
            &bbr,
        );
    }
}

unsafe fn draw_gear_wheel(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    teeth: usize,
    spokes: usize,
    angle: f32,
    br: &ID2D1Brush,
    rim_w: f32,
    s: f32,
) {
    if radius < 4.0 * s {
        return;
    }
    rt.DrawEllipse(
        &D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: radius,
            radiusY: radius,
        },
        br,
        rim_w,
        None,
    );
    rt.DrawEllipse(
        &D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: radius * 0.28,
            radiusY: radius * 0.28,
        },
        br,
        rim_w * 0.85,
        None,
    );
    for i in 0..teeth {
        let a = angle + (i as f32 / teeth as f32) * TAU;
        let r0 = radius + rim_w * 0.3;
        let r1 = radius + 3.2 * s;
        rt.DrawLine(
            Vector2 { X: cx + a.cos() * r0, Y: cy + a.sin() * r0 },
            Vector2 { X: cx + a.cos() * r1, Y: cy + a.sin() * r1 },
            br,
            (1.65 * s).max(1.0),
            None,
        );
    }
    for k in 0..spokes {
        let a = angle + (k as f32 / spokes as f32) * TAU;
        rt.DrawLine(
            Vector2 { X: cx + a.cos() * (radius * 0.28), Y: cy + a.sin() * (radius * 0.28) },
            Vector2 { X: cx + a.cos() * (radius * 0.94), Y: cy + a.sin() * (radius * 0.94) },
            br,
            (rim_w * 0.72).max(0.9),
            None,
        );
    }
}

unsafe fn draw_smooth_curtain(
    rt: &ID2D1RenderTarget,
    pts: &[Vector2],
    base_y: f32,
    fill_br: Option<&ID2D1Brush>,
    stroke_br: Option<&ID2D1Brush>,
    stroke_w: f32,
    style: Option<&ID2D1StrokeStyle>,
) {
    if pts.len() < 2 {
        return;
    }
    let Ok(factory) = rt.GetFactory() else { return };
    if let Some(fbr) = fill_br {
        if let Ok(geo) = factory.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                sink.BeginFigure(Vector2 { X: pts[0].X, Y: base_y }, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(pts[0]);
                for i in 0..pts.len() - 1 {
                    let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
                    let p1 = pts[i];
                    let p2 = pts[i + 1];
                    let p3 = if i + 2 < pts.len() { pts[i + 2] } else { pts[pts.len() - 1] };
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: Vector2 {
                            X: p1.X + (p2.X - p0.X) / 6.0,
                            Y: p1.Y + (p2.Y - p0.Y) / 6.0,
                        },
                        point2: Vector2 {
                            X: p2.X - (p3.X - p1.X) / 6.0,
                            Y: p2.Y - (p3.Y - p1.Y) / 6.0,
                        },
                        point3: p2,
                    });
                }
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
                for i in 0..pts.len() - 1 {
                    let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
                    let p1 = pts[i];
                    let p2 = pts[i + 1];
                    let p3 = if i + 2 < pts.len() { pts[i + 2] } else { pts[pts.len() - 1] };
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: Vector2 {
                            X: p1.X + (p2.X - p0.X) / 6.0,
                            Y: p1.Y + (p2.Y - p0.Y) / 6.0,
                        },
                        point2: Vector2 {
                            X: p2.X - (p3.X - p1.X) / 6.0,
                            Y: p2.Y - (p3.Y - p1.Y) / 6.0,
                        },
                        point3: p2,
                    });
                }
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    rt.DrawGeometry(&geo, sbr, stroke_w, style);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_artisan_skin(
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
    let (lw, lh) = id.logical_size();
    let w = lw * s;
    let h = lh * s;
    let round_stroke = make_round_stroke(rt);

    let sans_fams: [PCWSTR; 3] = [w!("Segoe UI Variable Display"), w!("Segoe UI"), w!("Arial")];
    let light_fams: [PCWSTR; 3] = [w!("Segoe UI Variable Text"), w!("Segoe UI Light"), w!("Segoe UI")];
    let serif_fams: [PCWSTR; 3] = [w!("Cormorant Garamond"), w!("Georgia"), w!("Times New Roman")];
    let mono_fams: [PCWSTR; 3] = [w!("Cascadia Mono"), w!("Consolas"), w!("Courier New")];

    match id {
        // =====================================================================
        // 1. TOURBILLON SKELETON — Rose-gold bezel, exposed gears & moonphase
        // =====================================================================
        RainmeterSkinId::TourbillonSkeleton => {
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;
            let r_case = 148.0 * s;
            let r_chapter = 122.0 * s;
            let r_cavity = 100.0 * s;

            // Grounded drop shadow
            if let Some(sh) = sh_ref {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy + 5.5 * s },
                        radiusX: r_case * 1.01,
                        radiusY: r_case * 1.01,
                    },
                    sh,
                );
            }

            // Brushed rose-gold / champagne outer watch case gradient
            if let Some(case_g) = create_linear_grad(
                rt,
                (cx - r_case, cy - r_case),
                (cx + r_case, cy + r_case),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(cfg.accent_rgb, 0xFFF3E2, 0.48, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.42, color: col_rgb(cfg.accent_rgb, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.78, color: lerp_rgb(cfg.accent_rgb, 0x3D2618, 0.52, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(cfg.accent_rgb, 0xF5DCC0, 0.28, alpha) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_case, radiusY: r_case },
                    &case_g,
                );
            }

            // Stepped inner satin rose-gold chapter ring
            if let Some(ch_g) = create_radial_grad(
                rt,
                (cx, cy),
                (-24.0 * s, -24.0 * s),
                r_case - 8.0 * s,
                r_case - 8.0 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.72, color: lerp_rgb(cfg.accent_rgb, 0x2B1E17, 0.45, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.86, color: lerp_rgb(cfg.accent_rgb, 0xF8E6D2, 0.38, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(cfg.accent_rgb, 0x4E3424, 0.40, alpha) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_case - 8.0 * s, radiusY: r_case - 8.0 * s },
                    &ch_g,
                );
            }

            // Deep obsidian skeleton movement cavity
            if let Some(cav_g) = create_radial_grad(
                rt,
                (cx, cy),
                (0.0, -14.0 * s),
                r_cavity,
                r_cavity,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(28, 28, 34, alpha * 0.98) },
                    D2D1_GRADIENT_STOP { position: 0.78, color: rgba_u8(14, 15, 20, alpha * 0.98) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(8, 8, 12, alpha) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_cavity, radiusY: r_cavity },
                    &cav_g,
                );
            }

            // Exposed interlocking brass & rhodium gear train (animated!)
            let g_phase = live.anim_phase * 0.45;
            if let Some(rhodium) = solid(rt, rgba_u8(178, 186, 198, alpha * 0.78)) {
                draw_gear_wheel(rt, cx + 44.0 * s, cy - 12.0 * s, 32.0 * s, 16, 5, -g_phase * 0.9, &rhodium, 2.2 * s, s);
                draw_gear_wheel(rt, cx - 44.0 * s, cy + 8.0 * s, 28.0 * s, 14, 4, g_phase * 1.15, &rhodium, 2.0 * s, s);
            }
            if let Some(gold_g) = solid(rt, lerp_rgb(cfg.accent_rgb, 0xF5D27A, 0.55, alpha * 0.92)) {
                draw_gear_wheel(rt, cx, cy - 34.0 * s, 34.0 * s, 18, 5, g_phase * 0.65, &gold_g, 2.4 * s, s);
                draw_gear_wheel(rt, cx + 24.0 * s, cy + 28.0 * s, 22.0 * s, 12, 4, -g_phase * 1.4, &gold_g, 1.8 * s, s);
                draw_gear_wheel(rt, cx - 26.0 * s, cy - 18.0 * s, 24.0 * s, 14, 5, g_phase * 1.1, &gold_g, 1.9 * s, s);
            }
            // Skeleton bridges & blued movement screws + ruby jewels
            if let Some(bridge_br) = solid(rt, rgba_u8(192, 196, 206, alpha * 0.65)) {
                rt.DrawLine(
                    Vector2 { X: cx - 76.0 * s, Y: cy - 28.0 * s },
                    Vector2 { X: cx + 76.0 * s, Y: cy - 28.0 * s },
                    &bridge_br,
                    3.0 * s,
                    round_stroke.as_ref(),
                );
                rt.DrawLine(
                    Vector2 { X: cx - 64.0 * s, Y: cy + 16.0 * s },
                    Vector2 { X: cx + 64.0 * s, Y: cy + 16.0 * s },
                    &bridge_br,
                    2.6 * s,
                    round_stroke.as_ref(),
                );
            }
            if let Some(ruby) = solid(rt, rgba_u8(204, 34, 88, alpha)) {
                for (rx, ry, rad) in [
                    (cx, cy - 34.0 * s, 4.2 * s),
                    (cx - 44.0 * s, cy + 8.0 * s, 3.4 * s),
                    (cx + 44.0 * s, cy - 12.0 * s, 3.2 * s),
                ] {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rx, Y: ry }, radiusX: rad, radiusY: rad }, &ruby);
                }
            }
            if let Some(b_screw) = solid(rt, rgba_u8(54, 108, 212, alpha)) {
                for (bx, by) in [
                    (cx - 46.0 * s, cy - 62.0 * s),
                    (cx + 46.0 * s, cy - 62.0 * s),
                    (cx - 64.0 * s, cy + 44.0 * s),
                    (cx + 64.0 * s, cy + 44.0 * s),
                ] {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by }, radiusX: 3.4 * s, radiusY: 3.4 * s }, &b_screw);
                }
            }

            // 6-o'clock Midnight Blue Starry Moonphase Sub-dial
            let mcx = cx;
            let mcy = cy + 52.0 * s;
            let mr = 34.0 * s;
            if let Some(mp_bg) = create_radial_grad(
                rt,
                (mcx, mcy),
                (0.0, -6.0 * s),
                mr,
                mr,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(30, 56, 108, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(12, 22, 48, alpha) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: mr, radiusY: mr }, &mp_bg);
            }
            // Gilded crescent moon & starry dots inside moonphase
            if let Some(moon_br) = solid(rt, lerp_rgb(cfg.accent_rgb, 0xFFE39B, 0.65, alpha)) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: mcx - 9.0 * s, Y: mcy - 10.0 * s }, radiusX: 7.5 * s, radiusY: 7.5 * s },
                    &moon_br,
                );
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: mcx + 6.0 * s, Y: mcy + 10.0 * s }, radiusX: 9.0 * s, radiusY: 9.0 * s },
                    &moon_br,
                );
                if let Some(cut) = solid(rt, rgba_u8(16, 30, 62, alpha)) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: mcx + 10.5 * s, Y: mcy + 8.0 * s }, radiusX: 7.8 * s, radiusY: 7.8 * s },
                        &cut,
                    );
                }
                for (sx, sy) in [
                    (mcx + 12.0 * s, mcy - 12.0 * s),
                    (mcx - 16.0 * s, mcy + 6.0 * s),
                    (mcx + 2.0 * s, mcy - 4.0 * s),
                    (mcx - 6.0 * s, mcy + 16.0 * s),
                ] {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 1.2 * s, radiusY: 1.2 * s }, &moon_br);
                }
            }
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: mr, radiusY: mr }, accent, 2.4 * s, None);

            // 60 chapter ticks + blued-steel baton 5-minute indices (double baton at 12)
            let blue_steel = solid(rt, rgba_u8(48, 96, 194, alpha));
            let tick_dark = solid(rt, rgba_u8(46, 34, 28, alpha * 0.72));
            for i in 0..60usize {
                let ang = (i as f32 / 60.0) * TAU - FRAC_PI_2;
                let is_hr = i % 5 == 0;
                let r0 = if is_hr { r_chapter - 10.0 * s } else { r_chapter - 3.5 * s };
                let r1 = r_chapter + 5.5 * s;
                if i == 0 {
                    // Double blued-steel baton at 12 o'clock
                    if let Some(ref bs) = blue_steel {
                        for dx in [-2.6 * s, 2.6 * s] {
                            rt.DrawLine(
                                Vector2 { X: cx + dx, Y: cy - r1 },
                                Vector2 { X: cx + dx, Y: cy - r0 },
                                bs,
                                2.4 * s,
                                round_stroke.as_ref(),
                            );
                        }
                    }
                } else if is_hr {
                    if let Some(ref bs) = blue_steel {
                        rt.DrawLine(
                            Vector2 { X: cx + ang.cos() * r0, Y: cy + ang.sin() * r0 },
                            Vector2 { X: cx + ang.cos() * r1, Y: cy + ang.sin() * r1 },
                            bs,
                            2.8 * s,
                            round_stroke.as_ref(),
                        );
                    }
                } else if let Some(ref td) = tick_dark {
                    rt.DrawLine(
                        Vector2 { X: cx + ang.cos() * r0, Y: cy + ang.sin() * r0 },
                        Vector2 { X: cx + ang.cos() * r1, Y: cy + ang.sin() * r1 },
                        td,
                        0.95 * s,
                        None,
                    );
                }
            }

            // Sculpted blued-steel dauphine watch hands
            let sec_f = t.second as f32 + if live.is_preview { (live.anim_phase * 2.0) % 60.0 } else { 0.0 };
            let hr_ang = (((t.hour % 12) as f32 + t.minute as f32 / 60.0) / 12.0) * TAU - FRAC_PI_2;
            let min_ang = ((t.minute as f32 + (t.second as f32) / 60.0) / 60.0) * TAU - FRAC_PI_2;
            let sec_ang = ((sec_f % 60.0) / 60.0) * TAU - FRAC_PI_2;
            let hand_br = solid(rt, rgba_u8(54, 108, 214, alpha));
            if let Some(ref hb) = hand_br {
                let draw_hand = |ang: f32, len: f32, tail: f32, hw: f32| {
                    let (ca, sa) = (ang.cos(), ang.sin());
                    let (px, py) = (-sa * hw, ca * hw);
                    let pts = [
                        Vector2 { X: cx - ca * tail, Y: cy - sa * tail },
                        Vector2 { X: cx + px + ca * (len * 0.18), Y: cy + py + sa * (len * 0.18) },
                        Vector2 { X: cx + ca * len, Y: cy + sa * len },
                        Vector2 { X: cx - px + ca * (len * 0.18), Y: cy - py + sa * (len * 0.18) },
                    ];
                    if let Some(sh) = sh_ref {
                        let sh_pts = pts.map(|p| Vector2 { X: p.X, Y: p.Y + 2.5 * s });
                        fill_polygon(rt, &sh_pts, sh);
                    }
                    fill_polygon(rt, &pts, hb);
                };
                draw_hand(hr_ang, 66.0 * s, 16.0 * s, 5.4 * s);
                draw_hand(min_ang, 102.0 * s, 20.0 * s, 4.0 * s);
            }
            // Sweeping rose-gold seconds needle + center pinion
            rt.DrawLine(
                Vector2 { X: cx - sec_ang.cos() * 22.0 * s, Y: cy - sec_ang.sin() * 22.0 * s },
                Vector2 { X: cx + sec_ang.cos() * 112.0 * s, Y: cy + sec_ang.sin() * 112.0 * s },
                accent,
                1.4 * s,
                round_stroke.as_ref(),
            );
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 7.2 * s, radiusY: 7.2 * s }, accent);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 3.0 * s, radiusY: 3.0 * s }, ink);

            // Subtle curved sapphire crystal upper reflection
            if let Some(gl) = create_linear_grad(
                rt,
                (cx - r_cavity * 0.7, cy - r_cavity * 0.9),
                (cx + r_cavity * 0.4, cy + r_cavity * 0.2),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 255, 255, alpha * 0.18) },
                    D2D1_GRADIENT_STOP { position: 0.45, color: rgba_u8(255, 255, 255, 0.0) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_case - 7.0 * s, radiusY: r_case - 7.0 * s },
                    &gl,
                );
            }
        }

        // =====================================================================
        // 2. VACUUM TUBE HI-FI — Twin glowing tubes, dual VU meters & amp deck
        // =====================================================================
        RainmeterSkinId::VacuumTubeVuPlayer => {
            let amp_top = oy + 76.0 * s;
            let amp_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: ox + 8.0 * s,
                    top: amp_top,
                    right: ox + w - 8.0 * s,
                    bottom: oy + h - 8.0 * s,
                },
                radiusX: 11.0 * s,
                radiusY: 11.0 * s,
            };

            // Rear matte transformer housing behind the twin vacuum tubes
            let xf_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: ox + 58.0 * s,
                    top: oy + 12.0 * s,
                    right: ox + w - 58.0 * s,
                    bottom: amp_top + 10.0 * s,
                },
                radiusX: 6.0 * s,
                radiusY: 6.0 * s,
            };
            if let Some(xf_g) = create_linear_grad(
                rt,
                (xf_rr.rect.left, xf_rr.rect.top),
                (xf_rr.rect.left, xf_rr.rect.bottom),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(50, 52, 56, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(22, 23, 26, alpha) },
                ],
            ) {
                rt.FillRoundedRectangle(&xf_rr, &xf_g);
            }

            // Twin glowing 12AX7 glass vacuum tubes (audio-reactive tungsten glow!)
            let bass = sample_band(live.bands, 0.16, live.anim_phase, live.is_preview);
            let treble = sample_band(live.bands, 0.68, live.anim_phase, live.is_preview);
            let glow_boost = 0.85 + bass * 0.25;
            for (ti, tx) in [ox + 92.0 * s, ox + w - 92.0 * s].into_iter().enumerate() {
                let ty0 = oy + 18.0 * s;
                let ty1 = amp_top + 6.0 * s;
                let tw = 24.0 * s;
                let pulse = if ti == 0 { glow_boost } else { 0.85 + treble * 0.25 };

                // Warm radial amber tube bloom halo
                if let Some(halo) = create_radial_grad(
                    rt,
                    (tx, ty1 - 14.0 * s),
                    (0.0, 0.0),
                    42.0 * s,
                    38.0 * s,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, (alpha * 0.52 * pulse).min(1.0)) },
                        D2D1_GRADIENT_STOP { position: 0.55, color: col_rgb(cfg.accent_rgb, alpha * 0.16) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    ],
                ) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: tx, Y: ty1 - 14.0 * s }, radiusX: 42.0 * s, radiusY: 38.0 * s },
                        &halo,
                    );
                }
                // Glass envelope
                let tube_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: tx - tw, top: ty0, right: tx + tw, bottom: ty1 },
                    radiusX: tw,
                    radiusY: 16.0 * s,
                };
                if let Some(tg) = create_linear_grad(
                    rt,
                    (tx - tw, ty0),
                    (tx + tw, ty0),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(215, 224, 238, alpha * 0.28) },
                        D2D1_GRADIENT_STOP { position: 0.32, color: rgba_u8(46, 36, 28, alpha * 0.72) },
                        D2D1_GRADIENT_STOP { position: 0.82, color: rgba_u8(255, 232, 200, alpha * 0.22) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(245, 248, 255, alpha * 0.36) },
                    ],
                ) {
                    rt.FillRoundedRectangle(&tube_rr, &tg);
                }
                // Internal metal anode plates + bright incandescent orange filament
                if let Some(plate) = solid(rt, rgba_u8(96, 98, 106, alpha * 0.72)) {
                    rt.FillRectangle(
                        &D2D_RECT_F { left: tx - 11.0 * s, top: ty0 + 16.0 * s, right: tx + 11.0 * s, bottom: ty1 - 12.0 * s },
                        &plate,
                    );
                }
                if let Some(fil) = solid(rt, lerp_rgb(cfg.accent_rgb, 0xFFF3C4, 0.55, alpha)) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: tx, Y: ty1 - 14.0 * s }, radiusX: 11.0 * s, radiusY: 7.0 * s },
                        &fil,
                    );
                    rt.DrawLine(
                        Vector2 { X: tx - 4.0 * s, Y: ty0 + 18.0 * s },
                        Vector2 { X: tx - 4.0 * s, Y: ty1 - 12.0 * s },
                        &fil,
                        1.5 * s,
                        None,
                    );
                    rt.DrawLine(
                        Vector2 { X: tx + 4.0 * s, Y: ty0 + 18.0 * s },
                        Vector2 { X: tx + 4.0 * s, Y: ty1 - 12.0 * s },
                        &fil,
                        1.5 * s,
                        None,
                    );
                }
                if let Some(rim) = solid(rt, rgba_u8(230, 236, 248, alpha * 0.44)) {
                    rt.DrawRoundedRectangle(&tube_rr, &rim, 1.1 * s, None);
                }
            }

            // Brushed gunmetal amplifier chassis
            if let Some(sh) = sh_ref {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: amp_rr.rect.left,
                            top: amp_rr.rect.top + 4.5 * s,
                            right: amp_rr.rect.right,
                            bottom: amp_rr.rect.bottom + 4.5 * s,
                        },
                        radiusX: 11.0 * s,
                        radiusY: 11.0 * s,
                    },
                    sh,
                );
            }
            if let Some(ch_g) = create_linear_grad(
                rt,
                (amp_rr.rect.left, amp_rr.rect.top),
                (amp_rr.rect.left, amp_rr.rect.bottom),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(54, 56, 62, alpha * 0.98) },
                    D2D1_GRADIENT_STOP { position: 0.14, color: rgba_u8(30, 31, 35, alpha * 0.98) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(16, 17, 20, alpha * 0.99) },
                ],
            ) {
                rt.FillRoundedRectangle(&amp_rr, &ch_g);
            }
            if let Some(rim) = solid(rt, rgba_u8(178, 184, 196, alpha * 0.42)) {
                rt.DrawRoundedRectangle(&amp_rr, &rim, 1.2 * s, None);
            }
            // 4 machined corner hex screws
            if let Some(sc_br) = solid(rt, rgba_u8(162, 168, 178, alpha * 0.78)) {
                for (sx, sy) in [
                    (amp_rr.rect.left + 11.0 * s, amp_rr.rect.top + 11.0 * s),
                    (amp_rr.rect.right - 11.0 * s, amp_rr.rect.top + 11.0 * s),
                    (amp_rr.rect.left + 11.0 * s, amp_rr.rect.bottom - 11.0 * s),
                    (amp_rr.rect.right - 11.0 * s, amp_rr.rect.bottom - 11.0 * s),
                ] {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 3.4 * s, radiusY: 3.4 * s }, &sc_br);
                }
            }

            // Dual backlit warm-cream analog VU meters
            let vu_w = 116.0 * s;
            let vu_h = 46.0 * s;
            let vu_y = amp_top + 16.0 * s;
            for (vi, vx) in [ox + 34.0 * s, ox + w - 34.0 * s - vu_w].into_iter().enumerate() {
                let vr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: vx, top: vu_y, right: vx + vu_w, bottom: vu_y + vu_h },
                    radiusX: 4.5 * s,
                    radiusY: 4.5 * s,
                };
                if let Some(vg) = create_linear_grad(
                    rt,
                    (vx, vu_y),
                    (vx, vu_y + vu_h),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(cfg.accent_rgb, 0xFFF3D4, 0.72, alpha) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(cfg.accent_rgb, 0xE2BA78, 0.45, alpha) },
                    ],
                ) {
                    rt.FillRoundedRectangle(&vr, &vg);
                }
                let piv_x = vx + vu_w * 0.5;
                let piv_y = vu_y + vu_h + 10.0 * s;
                let arc_r = 46.0 * s;
                if let Some(scale_br) = solid(rt, rgba_u8(42, 34, 24, alpha * 0.8)) {
                    draw_arc_segments(rt, piv_x, piv_y, arc_r, -PI * 0.76, PI * 0.36, 20, &scale_br, 1.2 * s);
                }
                if let Some(red_br) = solid(rt, rgba_u8(198, 42, 38, alpha * 0.9)) {
                    draw_arc_segments(rt, piv_x, piv_y, arc_r, -PI * 0.40, PI * 0.16, 12, &red_br, 1.7 * s);
                }
                // Live sweeping VU needle
                let lvl = if vi == 0 { bass } else { treble };
                let n_ang = -PI * 0.74 + lvl.clamp(0.05, 0.96) * (PI * 0.48);
                rt.PushAxisAlignedClip(&vr.rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                if let Some(nd_br) = solid(rt, rgba_u8(28, 22, 18, alpha)) {
                    rt.DrawLine(
                        Vector2 { X: piv_x, Y: piv_y },
                        Vector2 { X: piv_x + n_ang.cos() * (arc_r + 3.0 * s), Y: piv_y + n_ang.sin() * (arc_r + 3.0 * s) },
                        &nd_br,
                        1.45 * s,
                        round_stroke.as_ref(),
                    );
                }
                rt.PopAxisAlignedClip();
                if let Some(tf_vu) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &sans_fams,
                    9.5 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    if let Some(dk) = solid(rt, rgba_u8(38, 30, 22, alpha * 0.88)) {
                        draw_shadowed_text(
                            rt,
                            "VU",
                            &tf_vu,
                            D2D_RECT_F { left: vx, top: vu_y + 27.0 * s, right: vx + vu_w, bottom: vu_y + 44.0 * s },
                            &dk,
                            None,
                            s,
                            false,
                        );
                    }
                }
            }

            // Bottom Media Strip: Album Art + Track Title + Artist + Interactive Controls
            let cov_rc = D2D_RECT_F {
                left: ox + 26.0 * s,
                top: amp_top + 74.0 * s,
                right: ox + 90.0 * s,
                bottom: amp_top + 138.0 * s,
            };
            if let Some(bmp) = live.cover_bmp {
                draw_cover_rounded(rt, bmp, cov_rc, 6.0 * s, alpha);
            } else if let Some(cg) = create_linear_grad(
                rt,
                (cov_rc.left, cov_rc.top),
                (cov_rc.right, cov_rc.bottom),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(48, 42, 34, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.55) },
                ],
            ) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cov_rc, radiusX: 6.0 * s, radiusY: 6.0 * s }, &cg);
            }

            let title = if live.media.title.is_empty() {
                "Nocturne in Gold"
            } else {
                live.media.title.as_str()
            };
            let artist = if live.media.artist.is_empty() {
                "Midnight Ensemble"
            } else {
                live.media.artist.as_str()
            };
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &sans_fams,
                14.0 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    title,
                    &tf_t,
                    D2D_RECT_F { left: ox + 102.0 * s, top: amp_top + 74.0 * s, right: ox + w - 22.0 * s, bottom: amp_top + 96.0 * s },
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
                11.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_a.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    artist,
                    &tf_a,
                    D2D_RECT_F { left: ox + 102.0 * s, top: amp_top + 94.0 * s, right: ox + w - 22.0 * s, bottom: amp_top + 112.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::VacuumTubeVuPlayer) {
                draw_transport_icons(rt, rects, ox, oy, s, live.media.is_playing, live.hover_btn, ink, accent, sh_ref);
            }
        }

        // =====================================================================
        // 3. SAPPHIRE COMPLICATIONS — Triple dark-sapphire Weather / CPU / RAM dials
        // =====================================================================
        RainmeterSkinId::SapphireComplicationRings => {
            let r_dial = 56.0 * s;
            let cy = oy + 64.0 * s;
            let temp_str = format!("{:.0}°C", live.weather_temp_c);
            let cpu_str = format!("{:.0}%", live.cpu_pct.clamp(0.0, 100.0));
            let ram_str = format!("{:.0}%", live.ram_pct.clamp(0.0, 100.0));
            let dials: [(&str, &str, &str, f32, bool); 3] = [
                ("Weather", "", &temp_str, ((live.weather_temp_c + 10.0) / 50.0).clamp(0.15, 0.95), true),
                ("System", "CPU", &cpu_str, (live.cpu_pct / 100.0).clamp(0.05, 1.0), false),
                ("Memory", "RAM", &ram_str, (live.ram_pct / 100.0).clamp(0.05, 1.0), false),
            ];
            for (i, &(caption, top_lbl, val_str, frac, is_sun)) in dials.iter().enumerate() {
                let cx = ox + 66.0 * s + (i as f32) * 138.0 * s;
                if let Some(sh) = sh_ref {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy + 4.0 * s }, radiusX: r_dial + 2.0 * s, radiusY: r_dial + 2.0 * s },
                        sh,
                    );
                }
                // Sapphire dark ceramic dial body
                if let Some(bg) = create_radial_grad(
                    rt,
                    (cx, cy),
                    (-14.0 * s, -16.0 * s),
                    r_dial,
                    r_dial,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(54, 58, 66, alpha * 0.96) },
                        D2D1_GRADIENT_STOP { position: 0.76, color: rgba_u8(20, 22, 26, alpha * 0.98) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(10, 11, 14, alpha) },
                    ],
                ) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_dial, radiusY: r_dial }, &bg);
                }
                // Polished titanium outer bezel rim
                if let Some(bz) = create_linear_grad(
                    rt,
                    (cx - r_dial, cy - r_dial),
                    (cx + r_dial, cy + r_dial),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(226, 232, 240, alpha * 0.85) },
                        D2D1_GRADIENT_STOP { position: 0.5, color: rgba_u8(94, 98, 108, alpha * 0.72) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.85) },
                    ],
                ) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_dial, radiusY: r_dial }, &bz, 2.2 * s, None);
                }
                // 36 crisp bezel micro-ticks
                for tk in 0..36usize {
                    let a = (tk as f32 / 36.0) * TAU - FRAC_PI_2;
                    let maj = tk % 3 == 0;
                    let r0 = r_dial - if maj { 8.5 * s } else { 5.0 * s };
                    let r1 = r_dial - 2.2 * s;
                    rt.DrawLine(
                        Vector2 { X: cx + a.cos() * r0, Y: cy + a.sin() * r0 },
                        Vector2 { X: cx + a.cos() * r1, Y: cy + a.sin() * r1 },
                        if maj { accent } else { ink_dim },
                        if maj { 1.3 * s } else { 0.75 * s },
                        None,
                    );
                }
                // Champagne gold progress arc inside CPU / RAM dials
                if !is_sun {
                    draw_arc_segments(
                        rt,
                        cx,
                        cy,
                        r_dial - 13.5 * s,
                        -FRAC_PI_2,
                        frac * TAU,
                        32,
                        accent,
                        3.4 * s,
                    );
                } else {
                    // Minimalist solar line-art emblem in Weather dial
                    let sy = cy - 16.0 * s;
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: sy }, radiusX: 6.5 * s, radiusY: 6.5 * s }, accent, 1.5 * s, None);
                    for ray in 0..8usize {
                        let ra = (ray as f32 / 8.0) * TAU;
                        rt.DrawLine(
                            Vector2 { X: cx + ra.cos() * 9.5 * s, Y: sy + ra.sin() * 9.5 * s },
                            Vector2 { X: cx + ra.cos() * 13.5 * s, Y: sy + ra.sin() * 13.5 * s },
                            accent,
                            1.25 * s,
                            round_stroke.as_ref(),
                        );
                    }
                }
                if !top_lbl.is_empty() {
                    if let Some(tf_tl) = make_resolved_tf(
                        dw,
                        custom_fonts,
                        &light_fams,
                        11.5 * s,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                    ) {
                        draw_shadowed_text(
                            rt,
                            top_lbl,
                            &tf_tl,
                            D2D_RECT_F { left: cx - 34.0 * s, top: cy - 26.0 * s, right: cx + 34.0 * s, bottom: cy - 6.0 * s },
                            ink_soft,
                            sh_ref,
                            s,
                            false,
                        );
                    }
                }
                if let Some(tf_val) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &sans_fams,
                    20.0 * s,
                    DWRITE_FONT_WEIGHT_LIGHT,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        val_str,
                        &tf_val,
                        D2D_RECT_F { left: cx - 40.0 * s, top: cy - 4.0 * s, right: cx + 40.0 * s, bottom: cy + 24.0 * s },
                        ink,
                        sh_ref,
                        s,
                        false,
                    );
                }
                if let Some(tf_cap) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &light_fams,
                    11.5 * s,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        caption,
                        &tf_cap,
                        D2D_RECT_F { left: cx - 52.0 * s, top: cy + r_dial + 6.0 * s, right: cx + 52.0 * s, bottom: cy + r_dial + 24.0 * s },
                        ink_soft,
                        sh_ref,
                        s,
                        false,
                    );
                }
            }
        }

        // =====================================================================
        // 4. KYOTO ZEN SERIF — Overlapping ink calligraphy circles, serif clock & Hanko seal
        // =====================================================================
        RainmeterSkinId::KyotoCalligraphyClock => {
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.50;
            // Three graceful hand-drawn offset zenith circles (top + bottom crescent sweeps)
            for &(dx, dy, rx, ry, sw) in &[
                (0.0, 0.0, 96.0, 96.0, 1.35),
                (-7.0, 4.0, 94.0, 92.0, 1.05),
                (6.0, -3.0, 92.0, 95.0, 0.85),
            ] {
                draw_arc_segments(
                    rt,
                    cx + dx * s,
                    cy + dy * s,
                    rx * s,
                    -PI * 0.82,
                    PI * 0.64,
                    36,
                    ink_soft,
                    sw * s,
                );
                draw_arc_segments(
                    rt,
                    cx + dx * s,
                    cy + dy * s,
                    ry * s,
                    PI * 0.18,
                    PI * 0.64,
                    36,
                    ink_soft,
                    sw * s,
                );
            }

            let (hh, mm, suf) = format_clock_hm(t, live.use_24h);
            let time_str = format!("{}:{}", hh, mm);
            if let Some(tf_clk) = make_resolved_tf(
                dw,
                custom_fonts,
                &serif_fams,
                74.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &time_str,
                    &tf_clk,
                    D2D_RECT_F { left: ox + 12.0 * s, top: cy - 52.0 * s, right: ox + w - 12.0 * s, bottom: cy + 28.0 * s },
                    ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            let date_line = if suf.is_empty() {
                format!("{} • {} {:02}", t.weekday_name.to_uppercase(), t.month_name.to_uppercase(), t.day)
            } else {
                format!("{} • {} {:02} {}", t.weekday_name.to_uppercase(), t.month_name.to_uppercase(), t.day, suf)
            };
            if let Some(tf_d) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                11.0 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &date_line,
                    &tf_d,
                    D2D_RECT_F { left: ox + 10.0 * s, top: cy + 24.0 * s, right: ox + w - 10.0 * s, bottom: cy + 46.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }

            // Authentic Vermilion Hanko Artist Stamp Seal (bottom right of date line)
            let hx0 = cx + 82.0 * s;
            let hy0 = cy + 44.0 * s;
            let hs = 24.0 * s;
            let hanko_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: hx0, top: hy0, right: hx0 + hs, bottom: hy0 + hs },
                radiusX: 3.5 * s,
                radiusY: 3.5 * s,
            };
            rt.FillRoundedRectangle(&hanko_rr, accent);
            if let Some(stamp_ink) = solid(rt, rgba_u8(252, 245, 236, alpha * 0.92)) {
                rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: hx0 + 2.2 * s, top: hy0 + 2.2 * s, right: hx0 + hs - 2.2 * s, bottom: hy0 + hs - 2.2 * s },
                        radiusX: 2.0 * s,
                        radiusY: 2.0 * s,
                    },
                    &stamp_ink,
                    1.0 * s,
                    None,
                );
                if let Some(tf_k) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &[w!("Yu Mincho"), w!("MS Mincho"), w!("Segoe UI")],
                    12.5 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(rt, "京", &tf_k, hanko_rr.rect, &stamp_ink, None, s, false);
                }
            }
        }

        // =====================================================================
        // 5. HINOKI BRASS DIAL — Washi-paper plaque, brass rails, sun weather & analog dial
        // =====================================================================
        RainmeterSkinId::HinokiBrassWeatherFocus => {
            let pr = D2D_RECT_F {
                left: ox + 10.0 * s,
                top: oy + 10.0 * s,
                right: ox + w - 10.0 * s,
                bottom: oy + h - 12.0 * s,
            };
            let rr = D2D1_ROUNDED_RECT { rect: pr, radiusX: 6.0 * s, radiusY: 6.0 * s };
            if let Some(sh) = sh_ref {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: pr.left + 2.0 * s, top: pr.top + 6.0 * s, right: pr.right + 2.0 * s, bottom: pr.bottom + 6.0 * s },
                        radiusX: 6.0 * s,
                        radiusY: 6.0 * s,
                    },
                    sh,
                );
            }
            // Warm woven washi-paper surface
            if let Some(washi) = create_linear_grad(
                rt,
                (pr.left, pr.top),
                (pr.right, pr.bottom),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(246, 240, 228, alpha * 0.98) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(232, 223, 206, alpha * 0.98) },
                ],
            ) {
                rt.FillRoundedRectangle(&rr, &washi);
            }
            // Brushed satin champagne-brass top & bottom architectural trim bars
            if let Some(brass_g) = create_linear_grad(
                rt,
                (pr.left, pr.top),
                (pr.right, pr.top),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(cfg.accent_rgb, 0x8F7248, 0.35, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.35, color: lerp_rgb(cfg.accent_rgb, 0xF7E8C8, 0.58, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.72, color: lerp_rgb(cfg.accent_rgb, 0xA88450, 0.30, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(cfg.accent_rgb, 0xE6CF9E, 0.45, alpha) },
                ],
            ) {
                rt.FillRectangle(&D2D_RECT_F { left: pr.left, top: pr.top, right: pr.right, bottom: pr.top + 4.5 * s }, &brass_g);
                rt.FillRectangle(&D2D_RECT_F { left: pr.left, top: pr.bottom - 5.0 * s, right: pr.right, bottom: pr.bottom }, &brass_g);
            }

            // Left half: Minimalist rising-sun architectural line drawing + live temperature
            let sun_cx = pr.left + 92.0 * s;
            let hor_y = pr.top + 74.0 * s;
            rt.DrawLine(
                Vector2 { X: sun_cx - 56.0 * s, Y: hor_y },
                Vector2 { X: sun_cx + 56.0 * s, Y: hor_y },
                ink,
                1.35 * s,
                round_stroke.as_ref(),
            );
            draw_arc_segments(rt, sun_cx, hor_y, 26.0 * s, PI, PI, 24, ink, 1.45 * s);
            for k in 0..7usize {
                let a = PI + ((k as f32 + 0.5) / 7.0) * PI;
                rt.DrawLine(
                    Vector2 { X: sun_cx + a.cos() * 34.0 * s, Y: hor_y + a.sin() * 34.0 * s },
                    Vector2 { X: sun_cx + a.cos() * 48.0 * s, Y: hor_y + a.sin() * 48.0 * s },
                    ink,
                    1.25 * s,
                    round_stroke.as_ref(),
                );
            }
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &sans_fams,
                34.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &format!("{:.0}°", live.weather_temp_c),
                    &tf_t,
                    D2D_RECT_F { left: pr.left + 16.0 * s, top: hor_y + 10.0 * s, right: pr.left + 168.0 * s, bottom: hor_y + 54.0 * s },
                    ink,
                    None,
                    s,
                    false,
                );
            }
            if let Some(tf_c) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                12.5 * s,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let cond = if live.weather_cond.is_empty() { "Mostly Sunny" } else { live.weather_cond };
                draw_shadowed_text(
                    rt,
                    cond,
                    &tf_c,
                    D2D_RECT_F { left: pr.left + 16.0 * s, top: hor_y + 52.0 * s, right: pr.left + 168.0 * s, bottom: hor_y + 72.0 * s },
                    ink_soft,
                    None,
                    s,
                    true,
                );
            }

            // Right half: Tactile analog focus dial with warm terracotta arc sweep
            let dcx = pr.right - 88.0 * s;
            let dcy = (pr.top + pr.bottom) * 0.5;
            let dr = 56.0 * s;
            if let Some(face) = solid(rt, rgba_u8(236, 229, 214, alpha)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: dr, radiusY: dr }, &face);
            }
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: dr, radiusY: dr }, ink_dim, 1.0 * s, None);
            let min_frac = ((t.minute as f32) + (t.second as f32) / 60.0) / 60.0;
            draw_arc_segments(rt, dcx, dcy, dr - 2.0 * s, -FRAC_PI_2, (min_frac.max(0.18)) * TAU, 36, accent, 3.8 * s);
            for i in 0..60usize {
                let a = (i as f32 / 60.0) * TAU - FRAC_PI_2;
                let maj = i % 5 == 0;
                let r0 = dr - if maj { 10.0 * s } else { 6.5 * s };
                let r1 = dr - 4.0 * s;
                rt.DrawLine(
                    Vector2 { X: dcx + a.cos() * r0, Y: dcy + a.sin() * r0 },
                    Vector2 { X: dcx + a.cos() * r1, Y: dcy + a.sin() * r1 },
                    if maj { ink } else { ink_dim },
                    if maj { 1.3 * s } else { 0.8 * s },
                    None,
                );
            }
            let hr_a = (((t.hour % 12) as f32 + t.minute as f32 / 60.0) / 12.0) * TAU - FRAC_PI_2;
            let min_a = min_frac * TAU - FRAC_PI_2;
            rt.DrawLine(
                Vector2 { X: dcx, Y: dcy },
                Vector2 { X: dcx + hr_a.cos() * 28.0 * s, Y: dcy + hr_a.sin() * 28.0 * s },
                accent,
                3.0 * s,
                round_stroke.as_ref(),
            );
            rt.DrawLine(
                Vector2 { X: dcx, Y: dcy },
                Vector2 { X: dcx + min_a.cos() * 41.0 * s, Y: dcy + min_a.sin() * 41.0 * s },
                ink,
                2.2 * s,
                round_stroke.as_ref(),
            );
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: 3.6 * s, radiusY: 3.6 * s }, accent);
        }

        // =====================================================================
        // 6. ARASHIYAMA VINYL DECK — Walnut frame, spinning grooved LP & terracotta EQ
        // =====================================================================
        RainmeterSkinId::ArashiyamaVinylDeck => {
            let outer = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: ox + 8.0 * s, top: oy + 8.0 * s, right: ox + w - 8.0 * s, bottom: oy + h - 10.0 * s },
                radiusX: 16.0 * s,
                radiusY: 16.0 * s,
            };
            if let Some(sh) = sh_ref {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: outer.rect.left + 2.0 * s, top: outer.rect.top + 6.0 * s, right: outer.rect.right + 2.0 * s, bottom: outer.rect.bottom + 6.0 * s },
                        radiusX: 16.0 * s,
                        radiusY: 16.0 * s,
                    },
                    sh,
                );
            }
            // Oiled dark walnut cabinet frame
            if let Some(wood) = create_linear_grad(
                rt,
                (outer.rect.left, outer.rect.top),
                (outer.rect.right, outer.rect.bottom),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(108, 72, 48, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba_u8(78, 52, 34, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(54, 36, 24, alpha) },
                ],
            ) {
                rt.FillRoundedRectangle(&outer, &wood);
            }
            // Recessed warm alabaster stone platter deck
            let inner = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: outer.rect.left + 8.0 * s,
                    top: outer.rect.top + 8.0 * s,
                    right: outer.rect.right - 8.0 * s,
                    bottom: outer.rect.bottom - 8.0 * s,
                },
                radiusX: 11.0 * s,
                radiusY: 11.0 * s,
            };
            if let Some(deck) = create_linear_grad(
                rt,
                (inner.rect.left, inner.rect.top),
                (inner.rect.right, inner.rect.bottom),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(236, 231, 222, alpha * 0.99) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(212, 206, 196, alpha * 0.99) },
                ],
            ) {
                rt.FillRoundedRectangle(&inner, &deck);
            }

            // Spinning LP vinyl record on left
            let vcx = inner.rect.left + 76.0 * s;
            let vcy = (inner.rect.top + inner.rect.bottom) * 0.5;
            let vr = 60.0 * s;
            let spin = if live.media.is_playing || live.is_preview { live.anim_phase * 1.4 } else { 0.4 };
            if let Some(vbg) = solid(rt, rgba_u8(16, 16, 18, alpha)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: vr, radiusY: vr }, &vbg);
            }
            if let Some(grv) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.12)) {
                for ring in [54.0, 46.0, 38.0, 30.0] {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: ring * s, radiusY: ring * s }, &grv, 0.8 * s, None);
                }
                // Rotating vinyl light sheen arcs
                draw_arc_segments(rt, vcx, vcy, 44.0 * s, spin, 0.85, 12, &grv, 8.0 * s);
                draw_arc_segments(rt, vcx, vcy, 44.0 * s, spin + PI, 0.85, 12, &grv, 8.0 * s);
            }
            // Copper / album label center
            if let Some(lbl_br) = solid(rt, col_rgb(cfg.accent_rgb, alpha)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: 19.0 * s, radiusY: 19.0 * s }, &lbl_br);
            }
            if let Some(spindle) = solid(rt, rgba_u8(28, 26, 24, alpha)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: 3.2 * s, radiusY: 3.2 * s }, &spindle);
            }
            // Articulated brushed chrome tonearm
            let arm_piv = Vector2 { X: vcx + 68.0 * s, Y: vcy - 44.0 * s };
            let arm_mid = Vector2 { X: vcx + 58.0 * s, Y: vcy + 6.0 * s };
            let arm_tip = Vector2 { X: vcx + 42.0 * s, Y: vcy + 28.0 * s };
            if let Some(chr) = solid(rt, rgba_u8(146, 148, 152, alpha)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: arm_piv, radiusX: 10.5 * s, radiusY: 10.5 * s }, &chr);
                rt.DrawLine(arm_piv, arm_mid, &chr, 3.2 * s, round_stroke.as_ref());
                rt.DrawLine(arm_mid, arm_tip, &chr, 2.8 * s, round_stroke.as_ref());
            }
            if let Some(head) = solid(rt, rgba_u8(36, 36, 40, alpha)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: arm_piv, radiusX: 4.5 * s, radiusY: 4.5 * s }, &head);
                rt.DrawLine(
                    arm_tip,
                    Vector2 { X: arm_tip.X - 6.0 * s, Y: arm_tip.Y + 6.0 * s },
                    &head,
                    4.5 * s,
                    round_stroke.as_ref(),
                );
            }

            // Right half: Segmented warm terracotta audio equalizer + track title + transport
            let eq_x0 = inner.rect.left + 168.0 * s;
            let eq_bot = inner.rect.top + 64.0 * s;
            for b in 0..10usize {
                let amp = sample_band(live.bands, b as f32 / 9.0, live.anim_phase, live.is_preview);
                let segs = ((amp * 7.0).round() as usize).clamp(1, 7);
                let bx = eq_x0 + (b as f32) * 14.5 * s;
                for sg in 0..segs {
                    let sy = eq_bot - (sg as f32 + 1.0) * 5.8 * s;
                    let fade = 0.48 + (sg as f32 / 7.0) * 0.52;
                    if let Some(sbr) = solid(rt, col_rgb(cfg.accent_rgb, alpha * fade)) {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bx, top: sy, right: bx + 11.0 * s, bottom: sy + 3.8 * s },
                                radiusX: 1.5 * s,
                                radiusY: 1.5 * s,
                            },
                            &sbr,
                        );
                    }
                }
            }

            let title = if live.media.title.is_empty() {
                "Morning Rain in"
            } else {
                live.media.title.as_str()
            };
            let artist = if live.media.artist.is_empty() {
                "Arashiyama"
            } else {
                live.media.artist.as_str()
            };
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &sans_fams,
                14.0 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    title,
                    &tf_t,
                    D2D_RECT_F { left: eq_x0, top: eq_bot + 10.0 * s, right: inner.rect.right - 12.0 * s, bottom: eq_bot + 30.0 * s },
                    ink,
                    None,
                    s,
                    true,
                );
            }
            if let Some(tf_a) = make_resolved_tf(
                dw,
                custom_fonts,
                &light_fams,
                12.5 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_a.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    artist,
                    &tf_a,
                    D2D_RECT_F { left: eq_x0, top: eq_bot + 28.0 * s, right: inner.rect.right - 12.0 * s, bottom: eq_bot + 48.0 * s },
                    ink_soft,
                    None,
                    s,
                    true,
                );
            }
            if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::ArashiyamaVinylDeck) {
                draw_transport_icons(rt, rects, ox, oy, s, live.media.is_playing, live.hover_btn, ink, accent, None);
            }
        }

        // =====================================================================
        // 7. ORBITAL AZIMUTH CLOCK — 360° aerospace compass dial & luminous mission clock
        // =====================================================================
        RainmeterSkinId::OrbitalHorizonClock => {
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;
            let r_outer = 132.0 * s;
            let r_ring = 114.0 * s;
            let r_inner = 104.0 * s;

            // Translucent deep orbital sphere
            if let Some(bg) = create_radial_grad(
                rt,
                (cx, cy),
                (0.0, 0.0),
                r_ring,
                r_ring,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(12, 22, 38, alpha * 0.72) },
                    D2D1_GRADIENT_STOP { position: 0.85, color: rgba_u8(8, 15, 28, alpha * 0.86) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, alpha * 0.14) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_ring, radiusY: r_ring }, &bg);
            }
            // 72 perimeter azimuth ticks + cardinal labels
            for i in 0..72usize {
                let a = (i as f32 / 72.0) * TAU - FRAC_PI_2;
                let maj = i % 6 == 0;
                let r0 = r_ring + 3.0 * s;
                let r1 = r_ring + if maj { 12.0 * s } else { 7.0 * s };
                rt.DrawLine(
                    Vector2 { X: cx + a.cos() * r0, Y: cy + a.sin() * r0 },
                    Vector2 { X: cx + a.cos() * r1, Y: cy + a.sin() * r1 },
                    if maj { ink_soft } else { ink_dim },
                    if maj { 1.35 * s } else { 0.8 * s },
                    None,
                );
            }
            if let Some(tf_deg) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                8.5 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                for deg in [0u16, 90, 180, 270] {
                    let a = (deg as f32).to_radians() - FRAC_PI_2;
                    let lx = cx + a.cos() * (r_outer + 7.0 * s);
                    let ly = cy + a.sin() * (r_outer + 7.0 * s);
                    draw_shadowed_text(
                        rt,
                        &format!("{}", deg),
                        &tf_deg,
                        D2D_RECT_F { left: lx - 16.0 * s, top: ly - 7.0 * s, right: lx + 16.0 * s, bottom: ly + 7.0 * s },
                        ink_soft,
                        sh_ref,
                        s,
                        false,
                    );
                }
            }
            // Outer cyan ring + animated sweeping seconds arc + amber telemetry accent
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_ring, radiusY: r_ring }, accent, 1.55 * s, None);
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_inner, radiusY: r_inner }, ink_dim, 0.9 * s, None);
            let sec_f = (t.second as f32 + if live.is_preview { (live.anim_phase * 2.5) % 60.0 } else { 0.0 }) / 60.0;
            if let Some(amb) = solid(rt, rgba_u8(255, 178, 76, alpha * 0.88)) {
                draw_arc_segments(rt, cx, cy, r_inner + 4.0 * s, -FRAC_PI_2, (sec_f.max(0.06)) * TAU, 36, &amb, 2.2 * s);
            }
            // Digital HH:MM:SS + Mission Date
            let (hh, mm, _) = format_clock_hm(t, live.use_24h);
            let clk = format!("{}:{}:{:02}", hh, mm, t.second);
            if let Some(tf_clk) = make_resolved_tf(
                dw,
                custom_fonts,
                &sans_fams,
                38.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &clk,
                    &tf_clk,
                    D2D_RECT_F { left: cx - 96.0 * s, top: cy - 34.0 * s, right: cx + 96.0 * s, bottom: cy + 16.0 * s },
                    ink,
                    sh_ref,
                    s,
                    false,
                );
            }
            let short_d = &t.weekday_name[..t.weekday_name.len().min(3)].to_uppercase();
            let short_m = &t.month_name[..t.month_name.len().min(3)].to_uppercase();
            if let Some(tf_dt) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                12.5 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    &format!("{} {:02} {}", short_d, t.day, short_m),
                    &tf_dt,
                    D2D_RECT_F { left: cx - 78.0 * s, top: cy + 16.0 * s, right: cx + 78.0 * s, bottom: cy + 38.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    false,
                );
            }
        }

        // =====================================================================
        // 8. MISSION TELEMETRY STACK — Aerospace vertical CPU / RAM / POWER / SOLAR cards
        // =====================================================================
        RainmeterSkinId::MissionVitalsStack => {
            let cards: [(&str, String, &str, f32); 3] = [
                ("CPU", format!("{:.0}%", live.cpu_pct.clamp(0.0, 100.0)), "LOAD", (live.cpu_pct / 100.0).clamp(0.04, 1.0)),
                ("RAM", format!("{:.0}%", live.ram_pct.clamp(0.0, 100.0)), "MEM", (live.ram_pct / 100.0).clamp(0.04, 1.0)),
                ("POWER", format!("{:.0}%", live.bat_pct.clamp(0.0, 100.0)), "CELL", (live.bat_pct / 100.0).clamp(0.04, 1.0)),
            ];
            let card_h = 84.0 * s;
            let gap = 8.0 * s;
            for (i, (hdr, val, sub, frac)) in cards.iter().enumerate() {
                let y0 = oy + 6.0 * s + (i as f32) * (card_h + gap);
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: ox + 8.0 * s, top: y0, right: ox + w - 8.0 * s, bottom: y0 + card_h },
                    radiusX: 9.0 * s,
                    radiusY: 9.0 * s,
                };
                if let Some(bg) = solid(rt, rgba_u8(14, 22, 34, alpha * 0.86)) {
                    rt.FillRoundedRectangle(&rr, &bg);
                }
                if let Some(rim) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.34)) {
                    rt.DrawRoundedRectangle(&rr, &rim, 1.1 * s, None);
                }
                if let Some(tf_h) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &mono_fams,
                    9.5 * s,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        hdr,
                        &tf_h,
                        D2D_RECT_F { left: rr.rect.left + 12.0 * s, top: y0 + 6.0 * s, right: rr.rect.right - 12.0 * s, bottom: y0 + 20.0 * s },
                        ink_soft,
                        None,
                        s,
                        false,
                    );
                }
                // Glowing semicircular telemetry gauge
                let gcx = (rr.rect.left + rr.rect.right) * 0.5;
                let gcy = y0 + 60.0 * s;
                let gr = 36.0 * s;
                if let Some(track) = solid(rt, rgba_u8(94, 126, 158, alpha * 0.28)) {
                    draw_arc_segments(rt, gcx, gcy, gr, PI * 0.85, PI * 1.30, 28, &track, 6.0 * s);
                }
                draw_arc_segments(rt, gcx, gcy, gr, PI * 0.85, (PI * 1.30) * frac, 28, accent, 6.0 * s);
                if let Some(tf_v) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &sans_fams,
                    19.0 * s,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        val,
                        &tf_v,
                        D2D_RECT_F { left: gcx - 34.0 * s, top: gcy - 18.0 * s, right: gcx + 34.0 * s, bottom: gcy + 6.0 * s },
                        ink,
                        sh_ref,
                        s,
                        false,
                    );
                }
                if let Some(tf_s) = make_resolved_tf(
                    dw,
                    custom_fonts,
                    &mono_fams,
                    8.5 * s,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        sub,
                        &tf_s,
                        D2D_RECT_F { left: gcx - 28.0 * s, top: gcy + 4.0 * s, right: gcx + 28.0 * s, bottom: gcy + 18.0 * s },
                        ink_dim,
                        None,
                        s,
                        false,
                    );
                }
            }

            // 4th Module: Solar Elevation Arc with glowing sun orb
            let sy0 = oy + 6.0 * s + 3.0 * (card_h + gap);
            let srr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: ox + 8.0 * s, top: sy0, right: ox + w - 8.0 * s, bottom: oy + h - 8.0 * s },
                radiusX: 9.0 * s,
                radiusY: 9.0 * s,
            };
            if let Some(bg) = solid(rt, rgba_u8(14, 22, 34, alpha * 0.86)) {
                rt.FillRoundedRectangle(&srr, &bg);
            }
            if let Some(rim) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.34)) {
                rt.DrawRoundedRectangle(&srr, &rim, 1.1 * s, None);
            }
            let scx = (srr.rect.left + srr.rect.right) * 0.5;
            let scy = srr.rect.bottom - 20.0 * s;
            let sr_arc = 46.0 * s;
            let day_frac = (((t.hour as f32) + t.minute as f32 / 60.0 - 6.0) / 12.0).clamp(0.08, 0.92);
            if let Some(tr) = solid(rt, rgba_u8(120, 148, 178, alpha * 0.28)) {
                draw_arc_segments(rt, scx, scy, sr_arc, PI, PI, 24, &tr, 2.0 * s);
            }
            draw_arc_segments(rt, scx, scy, sr_arc, PI, PI * day_frac, 24, accent, 2.4 * s);
            let sun_a = PI + PI * day_frac;
            let sun_pt = Vector2 { X: scx + sun_a.cos() * sr_arc, Y: scy + sun_a.sin() * sr_arc };
            if let Some(sg) = create_radial_grad(
                rt,
                (sun_pt.X, sun_pt.Y),
                (0.0, 0.0),
                12.0 * s,
                12.0 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 244, 198, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.45, color: rgba_u8(255, 194, 72, alpha * 0.85) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(255, 194, 72, 0.0) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: sun_pt, radiusX: 12.0 * s, radiusY: 12.0 * s }, &sg);
            }
            if let Some(tf_sol) = make_resolved_tf(
                dw,
                custom_fonts,
                &mono_fams,
                8.8 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                draw_shadowed_text(
                    rt,
                    "SOLAR ELEVATION",
                    &tf_sol,
                    D2D_RECT_F { left: srr.rect.left, top: scy - 6.0 * s, right: srr.rect.right, bottom: scy + 14.0 * s },
                    ink_soft,
                    None,
                    s,
                    false,
                );
            }
        }

        // =====================================================================
        // 9. ORBITAL DRIFT DECK — Aerospace media bar + 40-bar cyan-violet spectrum
        // =====================================================================
        RainmeterSkinId::OrbitalDriftSpectrum => {
            let bar_top = oy + 76.0 * s;
            let bar_bot = oy + h - 8.0 * s;

            // 40-band glowing cyan -> orbital violet spectrum rising off top edge of media bar
            let eq_x0 = ox + 78.0 * s;
            let eq_w = w - 92.0 * s;
            let n_bars = 40usize;
            let pitch = eq_w / (n_bars as f32);
            let bw = (pitch * 0.62).max(2.2 * s);
            let violet_rgb = 0x7E6BFFu32;
            for i in 0..n_bars {
                let norm = i as f32 / (n_bars - 1) as f32;
                let amp = sample_band(live.bands, norm, live.anim_phase, live.is_preview);
                let bh = (amp * 66.0 * s).max(3.0 * s);
                let bx = eq_x0 + (i as f32) * pitch;
                let col = lerp_rgb(cfg.accent_rgb, violet_rgb, norm, alpha * 0.92);
                if let Some(bbr) = solid(rt, col) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: bx, top: bar_top - bh, right: bx + bw, bottom: bar_top + 1.0 * s },
                            radiusX: bw * 0.45,
                            radiusY: bw * 0.45,
                        },
                        &bbr,
                    );
                }
            }

            // Sleek dark aerospace media console strip
            let bar_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: ox + 8.0 * s, top: bar_top, right: ox + w - 8.0 * s, bottom: bar_bot },
                radiusX: 10.0 * s,
                radiusY: 10.0 * s,
            };
            if let Some(bg) = create_linear_grad(
                rt,
                (bar_rr.rect.left, bar_rr.rect.top),
                (bar_rr.rect.right, bar_rr.rect.bottom),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(20, 30, 46, alpha * 0.94) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(12, 18, 30, alpha * 0.96) },
                ],
            ) {
                rt.FillRoundedRectangle(&bar_rr, &bg);
            }
            if let Some(rim) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.48)) {
                rt.DrawRoundedRectangle(&bar_rr, &rim, 1.15 * s, None);
            }

            // Left album art / glowing ringed-planet orbital badge
            let art_rc = D2D_RECT_F {
                left: bar_rr.rect.left + 8.0 * s,
                top: bar_rr.rect.top + 8.0 * s,
                right: bar_rr.rect.left + 54.0 * s,
                bottom: bar_rr.rect.bottom - 8.0 * s,
            };
            if let Some(bmp) = live.cover_bmp {
                draw_cover_rounded(rt, bmp, art_rc, 7.0 * s, alpha);
            } else {
                if let Some(abg) = solid(rt, rgba_u8(10, 16, 28, alpha)) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: art_rc, radiusX: 7.0 * s, radiusY: 7.0 * s }, &abg);
                }
                let pcx = (art_rc.left + art_rc.right) * 0.5;
                let pcy = (art_rc.top + art_rc.bottom) * 0.5;
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: pcy }, radiusX: 10.0 * s, radiusY: 10.0 * s }, accent, 1.4 * s, None);
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: pcy }, radiusX: 18.0 * s, radiusY: 6.0 * s }, ink_soft, 1.1 * s, None);
            }

            let title = if live.media.title.is_empty() {
                "ORBITAL DRIFT"
            } else {
                live.media.title.as_str()
            };
            let artist = if live.media.artist.is_empty() {
                "Deep Horizon"
            } else {
                live.media.artist.as_str()
            };
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &sans_fams,
                15.0 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    &title.to_uppercase(),
                    &tf_t,
                    D2D_RECT_F { left: ox + 74.0 * s, top: bar_top + 10.0 * s, right: ox + 322.0 * s, bottom: bar_top + 34.0 * s },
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
                10.0 * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            ) {
                let _ = tf_a.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                draw_shadowed_text(
                    rt,
                    artist,
                    &tf_a,
                    D2D_RECT_F { left: ox + 74.0 * s, top: bar_top + 32.0 * s, right: ox + 322.0 * s, bottom: bar_top + 50.0 * s },
                    ink_soft,
                    None,
                    s,
                    true,
                );
            }
            // Cyan orbital progress underline
            rt.DrawLine(
                Vector2 { X: ox + 74.0 * s, Y: bar_bot - 3.5 * s },
                Vector2 { X: ox + 216.0 * s, Y: bar_bot - 3.5 * s },
                accent,
                2.2 * s,
                round_stroke.as_ref(),
            );
            if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::OrbitalDriftSpectrum) {
                draw_transport_icons(rt, rects, ox, oy, s, live.media.is_playing, live.hover_btn, ink, accent, sh_ref);
            }
        }

        // =====================================================================
        // 10. PRISMATIC RIBBONS — Faceted crystal dispersion waves & diamond sparks
        // =====================================================================
        RainmeterSkinId::PrismaticAuroraRibbons => {
            let base_y = oy + h - 18.0 * s;
            let n_pts = 32usize;
            let layers: [(f32, u32, f32, f32); 3] = [
                (0.0, 0xA88BFF, 0.42, 92.0),
                (1.1, cfg.accent_rgb, 0.56, 80.0),
                (2.2, cfg.color_rgb, 0.36, 58.0),
            ];
            for &(phase_off, col_u32, fill_a, max_h) in &layers {
                let mut pts = Vec::with_capacity(n_pts);
                for i in 0..n_pts {
                    let norm = i as f32 / (n_pts - 1) as f32;
                    let amp = sample_band(live.bands, norm, live.anim_phase + phase_off, live.is_preview);
                    // Clamp sin() >= 0.0: in IEEE-754 f32, PI.sin() is -8.74e-8 whose powf() is NaN!
                    let env = (norm * PI).sin().max(0.0).powf(0.65);
                    let px = ox + 12.0 * s + norm * (w - 24.0 * s);
                    let py = base_y - (10.0 + amp * max_h * env) * s;
                    pts.push(Vector2 { X: px, Y: py });
                }
                let fill_g = create_linear_grad(
                    rt,
                    (ox, oy + 12.0 * s),
                    (ox, base_y),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(col_u32, alpha * fill_a) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(col_u32, 0.0) },
                    ],
                );
                let stroke_br = solid(rt, lerp_rgb(col_u32, 0xFFFFFF, 0.42, alpha * 0.9));
                draw_smooth_curtain(
                    rt,
                    &pts,
                    base_y,
                    fill_g.as_ref().map(|g| g as &ID2D1Brush),
                    stroke_br.as_ref().map(|b| b as &ID2D1Brush),
                    2.0 * s,
                    round_stroke.as_ref(),
                );
            }
            // Crystalline diamond beat sparks above wave peaks
            if let Some(sp_br) = solid(rt, lerp_rgb(cfg.accent_rgb, 0xFFFFFF, 0.65, alpha * 0.92)) {
                for k in 0..7usize {
                    let norm = 0.14 + (k as f32) * 0.12;
                    let amp = sample_band(live.bands, norm, live.anim_phase, live.is_preview);
                    let dx = ox + 12.0 * s + norm * (w - 24.0 * s);
                    let dy = base_y - (26.0 + amp * 86.0) * s;
                    let d = (2.8 + amp * 3.2) * s;
                    let diamond = [
                        Vector2 { X: dx, Y: dy - d },
                        Vector2 { X: dx + d * 0.72, Y: dy },
                        Vector2 { X: dx, Y: dy + d },
                        Vector2 { X: dx - d * 0.72, Y: dy },
                    ];
                    fill_polygon(rt, &diamond, &sp_br);
                }
            }
            // Crisp specular horizon baseline
            if let Some(hl) = create_linear_grad(
                rt,
                (ox + 18.0 * s, base_y),
                (ox + w - 18.0 * s, base_y),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: col_rgb(cfg.color_rgb, alpha * 0.75) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                ],
            ) {
                rt.DrawLine(
                    Vector2 { X: ox + 18.0 * s, Y: base_y },
                    Vector2 { X: ox + w - 18.0 * s, Y: base_y },
                    &hl,
                    1.3 * s,
                    None,
                );
            }
        }

        _ => {}
    }
}
