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
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_FILL_MODE_ALTERNATE, D2D1_GRADIENT_STOP,
    D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Brush, ID2D1RadialGradientBrush, ID2D1RenderTarget, ID2D1SolidColorBrush,
    ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_BRUSH_PROPERTIES,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BRUSH_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_COMBINE_MODE_EXCLUDE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_LINE_JOIN_ROUND,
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

use super::artisan_pbr;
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

/// Draws a photorealistic openworked 3D involute-toothed Swiss watch gear wheel using
/// `D2D1_FILL_MODE_ALTERNATE` so the spaces between the sculpted spokes remain genuinely
/// transparent, revealing gears turning underneath, complete with cast shadow, brushed
/// metallic gradient, anglage bevel rim, inner pinion, and optional ruby jewel chaton.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_3d_horology_gear(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    teeth: usize,
    spokes: usize,
    angle: f32,
    is_gold: bool,
    accent_rgb: u32,
    alpha: f32,
    s: f32,
    with_ruby: bool,
) {
    if radius < 5.0 * s || teeth < 6 {
        return;
    }
    let Ok(factory) = rt.GetFactory() else { return };
    let Ok(geo) = factory.CreatePathGeometry() else { return };
    let Ok(sink) = geo.Open() else { return };
    sink.SetFillMode(D2D1_FILL_MODE_ALTERNATE);

    // 1. Outer closed involute-toothed profile
    let tooth_h = (radius * 0.145).clamp(2.2 * s, 5.2 * s);
    let r_root = radius;
    let r_tip = radius + tooth_h;
    let step = TAU / teeth as f32;
    for i in 0..teeth {
        let a0 = angle + i as f32 * step;
        let a1 = a0 + step * 0.18;
        let a2 = a0 + step * 0.34;
        let a3 = a0 + step * 0.56;
        let a4 = a0 + step * 0.72;
        let p0 = Vector2 { X: cx + a0.cos() * r_root, Y: cy + a0.sin() * r_root };
        let p1 = Vector2 { X: cx + a1.cos() * r_root, Y: cy + a1.sin() * r_root };
        let p2 = Vector2 { X: cx + a2.cos() * r_tip, Y: cy + a2.sin() * r_tip };
        let p3 = Vector2 { X: cx + a3.cos() * r_tip, Y: cy + a3.sin() * r_tip };
        let p4 = Vector2 { X: cx + a4.cos() * r_root, Y: cy + a4.sin() * r_root };
        if i == 0 {
            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_FILLED);
        } else {
            sink.AddLine(p0);
        }
        sink.AddLine(p1);
        sink.AddLine(p2);
        sink.AddLine(p3);
        sink.AddLine(p4);
    }
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);

    // 2. Openworked cutouts between sculpted tapered spokes
    let r_rim_in = radius * 0.77;
    let r_hub_out = radius * 0.33;
    if spokes >= 3 && r_rim_in > r_hub_out + 2.5 * s {
        let sp_step = TAU / spokes as f32;
        let half_spoke_out = (2.1 * s / r_rim_in).clamp(0.06, 0.22);
        let half_spoke_in = (2.8 * s / r_hub_out).clamp(0.14, 0.36);
        for k in 0..spokes {
            let base = angle + k as f32 * sp_step;
            let a_in0 = base + half_spoke_in;
            let a_in1 = base + sp_step - half_spoke_in;
            let a_out0 = base + half_spoke_out;
            let a_out1 = base + sp_step - half_spoke_out;
            if a_in1 <= a_in0 + 0.05 || a_out1 <= a_out0 + 0.05 {
                continue;
            }
            let segs = 5usize;
            let p_start = Vector2 { X: cx + a_out0.cos() * r_rim_in, Y: cy + a_out0.sin() * r_rim_in };
            sink.BeginFigure(p_start, D2D1_FIGURE_BEGIN_FILLED);
            for j in 1..=segs {
                let a = a_out0 + (a_out1 - a_out0) * (j as f32 / segs as f32);
                sink.AddLine(Vector2 { X: cx + a.cos() * r_rim_in, Y: cy + a.sin() * r_rim_in });
            }
            for j in 0..=segs {
                let a = a_in1 - (a_in1 - a_in0) * (j as f32 / segs as f32);
                sink.AddLine(Vector2 { X: cx + a.cos() * r_hub_out, Y: cy + a.sin() * r_hub_out });
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
    }
    if sink.Close().is_err() {
        return;
    }

    // Cast shadow onto movement cavity / gears beneath
    let mut prev_xf = Matrix3x2::default();
    rt.GetTransform(&mut prev_xf);
    if let Some(sh_br) = solid(rt, rgba_u8(4, 5, 8, alpha * 0.56)) {
        let mut sh_xf = prev_xf;
        sh_xf.M31 += 1.6 * s;
        sh_xf.M32 += 2.6 * s;
        rt.SetTransform(&sh_xf);
        rt.FillGeometry(&geo, &sh_br, None);
        rt.SetTransform(&prev_xf);
    }

    // Directional brushed 18K gold or rhodium-steel metallic fill
    let stops = if is_gold {
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(accent_rgb, 0xFFF2BC, 0.65, alpha) },
            D2D1_GRADIENT_STOP { position: 0.34, color: lerp_rgb(accent_rgb, 0xE2B656, 0.72, alpha) },
            D2D1_GRADIENT_STOP { position: 0.68, color: lerp_rgb(accent_rgb, 0x7A531C, 0.72, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(accent_rgb, 0xECC674, 0.58, alpha) },
        ]
    } else {
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(240, 244, 250, alpha) },
            D2D1_GRADIENT_STOP { position: 0.36, color: rgba_u8(178, 185, 196, alpha) },
            D2D1_GRADIENT_STOP { position: 0.72, color: rgba_u8(84, 90, 102, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(204, 210, 220, alpha) },
        ]
    };
    if let Some(g_br) = create_linear_grad(
        rt,
        (cx - r_tip, cy - r_tip),
        (cx + r_tip, cy + r_tip),
        &stops,
    ) {
        rt.FillGeometry(&geo, &g_br, None);
    }

    // Crisp outer contour bevel & inner recessed rim highlight
    let edge_col = if is_gold {
        rgba_u8(78, 52, 18, alpha * 0.72)
    } else {
        rgba_u8(34, 38, 46, alpha * 0.76)
    };
    if let Some(eb) = solid(rt, edge_col) {
        rt.DrawGeometry(&geo, &eb, (0.85 * s).max(0.6), None);
    }
    if let Some(hi) = solid(
        rt,
        if is_gold {
            rgba_u8(255, 246, 212, alpha * 0.42)
        } else {
            rgba_u8(248, 252, 255, alpha * 0.44)
        },
    ) {
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: radius * 0.88, radiusY: radius * 0.88 },
            &hi,
            (0.95 * s).max(0.6),
            None,
        );
    }

    // Machined center steel pinion hub
    if let Some(hub_g) = create_radial_grad(
        rt,
        (cx, cy),
        (-radius * 0.08, -radius * 0.08),
        r_hub_out * 0.78,
        r_hub_out * 0.78,
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(232, 236, 242, alpha) },
            D2D1_GRADIENT_STOP { position: 0.65, color: rgba_u8(118, 124, 134, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(46, 50, 58, alpha) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r_hub_out * 0.72, radiusY: r_hub_out * 0.72 },
            &hub_g,
        );
    }

    if with_ruby {
        draw_3d_ruby_jewel(rt, cx, cy, (radius * 0.17).clamp(3.6 * s, 6.2 * s), accent_rgb, alpha, s);
    } else if let Some(pin) = solid(rt, rgba_u8(36, 40, 48, alpha)) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: (radius * 0.09).max(1.6 * s), radiusY: (radius * 0.09).max(1.6 * s) },
            &pin,
        );
    }
}

/// Draws a faceted crimson synthetic ruby bearing mounted in a beveled 18K gold chaton ring.
unsafe fn draw_3d_ruby_jewel(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    accent_rgb: u32,
    alpha: f32,
    s: f32,
) {
    // 18K Gold chaton bezel ring
    if let Some(ch_g) = create_linear_grad(
        rt,
        (cx - r * 1.35, cy - r * 1.35),
        (cx + r * 1.35, cy + r * 1.35),
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(accent_rgb, 0xFFF2C4, 0.72, alpha) },
            D2D1_GRADIENT_STOP { position: 0.55, color: lerp_rgb(accent_rgb, 0xC9963E, 0.75, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(90, 56, 20, alpha) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r * 1.38, radiusY: r * 1.38 },
            &ch_g,
        );
    }
    // Deep faceted pigeon-blood ruby interior
    if let Some(rb_g) = create_radial_grad(
        rt,
        (cx, cy),
        (-r * 0.25, -r * 0.28),
        r,
        r,
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 96, 148, alpha) },
            D2D1_GRADIENT_STOP { position: 0.48, color: rgba_u8(204, 24, 78, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(94, 8, 34, alpha) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r },
            &rb_g,
        );
    }
    // Center brass pivot arbor + specular jewel glint
    if let Some(piv) = solid(rt, rgba_u8(236, 212, 168, alpha * 0.92)) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r * 0.30, radiusY: r * 0.30 },
            &piv,
        );
    }
    if let Some(gl) = solid(rt, rgba_u8(255, 240, 248, alpha * 0.92)) {
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: cx - r * 0.34, Y: cy - r * 0.36 },
                radiusX: (r * 0.24).max(0.8 * s),
                radiusY: (r * 0.20).max(0.7 * s),
            },
            &gl,
        );
    }
}

/// Draws a photorealistic heat-blued steel slotted watch movement screw in a counterbore recess.
unsafe fn draw_3d_blued_screw(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    slot_angle: f32,
    alpha: f32,
    s: f32,
) {
    if let Some(cb) = solid(rt, rgba_u8(8, 10, 16, alpha * 0.85)) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r * 1.24, radiusY: r * 1.24 },
            &cb,
        );
    }
    if let Some(bg) = create_radial_grad(
        rt,
        (cx, cy),
        (-r * 0.32, -r * 0.34),
        r,
        r,
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(126, 182, 255, alpha) },
            D2D1_GRADIENT_STOP { position: 0.45, color: rgba_u8(48, 102, 206, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(14, 34, 86, alpha) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r },
            &bg,
        );
    }
    // Crisp dark machined screw slot
    let (ca, sa) = (slot_angle.cos(), slot_angle.sin());
    if let Some(sl) = solid(rt, rgba_u8(8, 18, 44, alpha * 0.92)) {
        rt.DrawLine(
            Vector2 { X: cx - ca * r * 0.88, Y: cy - sa * r * 0.88 },
            Vector2 { X: cx + ca * r * 0.88, Y: cy + sa * r * 0.88 },
            &sl,
            (r * 0.30).max(0.85 * s),
            None,
        );
    }
    if let Some(hi) = solid(rt, rgba_u8(224, 240, 255, alpha * 0.72)) {
        rt.DrawLine(
            Vector2 { X: cx - ca * r * 0.80 - sa * 0.65 * s, Y: cy - sa * r * 0.80 + ca * 0.65 * s },
            Vector2 { X: cx + ca * r * 0.80 - sa * 0.65 * s, Y: cy + sa * r * 0.80 + ca * 0.65 * s },
            &hi,
            (0.65 * s).max(0.5),
            None,
        );
    }
}

/// Draws a faceted 3D heat-blued steel applied baton marker on the brushed champagne chapter ring.
unsafe fn draw_3d_blued_baton(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    ang: f32,
    r0: f32,
    r1: f32,
    half_w: f32,
    lateral_off: f32,
    alpha: f32,
    s: f32,
) {
    let (ca, sa) = (ang.cos(), ang.sin());
    let (px, py) = (-sa, ca);
    let ox_l = px * lateral_off;
    let oy_l = py * lateral_off;
    let p_in_l = Vector2 { X: cx + ox_l + ca * r0 + px * half_w, Y: cy + oy_l + sa * r0 + py * half_w };
    let p_in_c = Vector2 { X: cx + ox_l + ca * r0, Y: cy + oy_l + sa * r0 };
    let p_in_r = Vector2 { X: cx + ox_l + ca * r0 - px * half_w, Y: cy + oy_l + sa * r0 - py * half_w };
    let p_out_l = Vector2 { X: cx + ox_l + ca * r1 + px * half_w, Y: cy + oy_l + sa * r1 + py * half_w };
    let p_out_c = Vector2 { X: cx + ox_l + ca * r1, Y: cy + oy_l + sa * r1 };
    let p_out_r = Vector2 { X: cx + ox_l + ca * r1 - px * half_w, Y: cy + oy_l + sa * r1 - py * half_w };

    if let Some(sh) = solid(rt, rgba_u8(20, 14, 10, alpha * 0.44)) {
        let sh_pts = [p_in_l, p_out_l, p_out_r, p_in_r]
            .map(|p| Vector2 { X: p.X + 0.9 * s, Y: p.Y + 1.4 * s });
        fill_polygon(rt, &sh_pts, &sh);
    }
    if let Some(hi_b) = solid(rt, rgba_u8(98, 154, 242, alpha)) {
        fill_polygon(rt, &[p_in_l, p_out_l, p_out_c, p_in_c], &hi_b);
    }
    if let Some(lo_b) = solid(rt, rgba_u8(24, 54, 128, alpha)) {
        fill_polygon(rt, &[p_in_c, p_out_c, p_out_r, p_in_r], &lo_b);
    }
    if let Some(rim) = solid(rt, rgba_u8(186, 218, 255, alpha * 0.55)) {
        rt.DrawLine(p_in_c, p_out_c, &rim, (0.65 * s).max(0.5), None);
    }
}

/// Draws a two-faceted 3D heat-blued Swiss Dauphine / Sword watch hand with elevated cast shadow.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_3d_blued_hand(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    ang: f32,
    len: f32,
    tail: f32,
    hw: f32,
    alpha: f32,
    s: f32,
    use_shadow: bool,
) {
    let (ca, sa) = (ang.cos(), ang.sin());
    let (px, py) = (-sa * hw, ca * hw);
    let shoulder = len * 0.19;
    let p_tail = Vector2 { X: cx - ca * tail, Y: cy - sa * tail };
    let p_left = Vector2 { X: cx + ca * shoulder + px, Y: cy + sa * shoulder + py };
    let p_tip = Vector2 { X: cx + ca * len, Y: cy + sa * len };
    let p_right = Vector2 { X: cx + ca * shoulder - px, Y: cy + sa * shoulder - py };

    if use_shadow {
        if let Some(sh) = solid(rt, rgba_u8(4, 6, 12, alpha * 0.52)) {
            let sh_pts = [p_tail, p_left, p_tip, p_right]
                .map(|p| Vector2 { X: p.X + 2.2 * s, Y: p.Y + 3.8 * s });
            fill_polygon(rt, &sh_pts, &sh);
        }
    }
    // Left bright reflective cobalt-blue facet
    if let Some(lf) = create_linear_grad(
        rt,
        (p_tail.X, p_tail.Y),
        (p_tip.X, p_tip.Y),
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(74, 134, 232, alpha) },
            D2D1_GRADIENT_STOP { position: 0.45, color: rgba_u8(136, 186, 255, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(62, 118, 224, alpha) },
        ],
    ) {
        fill_polygon(rt, &[p_tail, p_left, p_tip], &lf);
    }
    // Right deep royal-blued-steel shadow facet
    if let Some(rf) = create_linear_grad(
        rt,
        (p_tail.X, p_tail.Y),
        (p_tip.X, p_tip.Y),
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(20, 44, 108, alpha) },
            D2D1_GRADIENT_STOP { position: 0.55, color: rgba_u8(36, 78, 174, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(16, 36, 92, alpha) },
        ],
    ) {
        fill_polygon(rt, &[p_tail, p_tip, p_right], &rf);
    }
    // Crisp specular ridge spine down the middle of the Dauphine hand
    if let Some(sp) = solid(rt, rgba_u8(212, 234, 255, alpha * 0.72)) {
        rt.DrawLine(p_tail, p_tip, &sp, (0.75 * s).max(0.55), None);
    }
}

/// Draws a slender, gracefully curved Swiss skeleton bridge rib with rounded eyelets, cast shadow,
/// brushed metallic gradient, and razor-crisp hand-beveled (`anglage`) specular edge.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_curved_skeleton_rib(
    rt: &ID2D1RenderTarget,
    p0: Vector2,
    c1: Vector2,
    c2: Vector2,
    p3: Vector2,
    width: f32,
    is_gold: bool,
    accent_rgb: u32,
    alpha: f32,
    s: f32,
    round_stroke: Option<&ID2D1StrokeStyle>,
) {
    let Ok(factory) = rt.GetFactory() else { return };
    let Ok(geo) = factory.CreatePathGeometry() else { return };
    let Ok(sink) = geo.Open() else { return };
    sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
        point1: c1,
        point2: c2,
        point3: p3,
    });
    sink.EndFigure(D2D1_FIGURE_END_OPEN);
    if sink.Close().is_err() {
        return;
    }

    let min_x = p0.X.min(p3.X).min(c1.X).min(c2.X);
    let min_y = p0.Y.min(p3.Y).min(c1.Y).min(c2.Y);
    let max_x = p0.X.max(p3.X).max(c1.X).max(c2.X);
    let max_y = p0.Y.max(p3.Y).max(c1.Y).max(c2.Y);

    // 1. Cast shadow falling onto gears below
    let mut prev_xf = Matrix3x2::default();
    rt.GetTransform(&mut prev_xf);
    if let Some(sh) = solid(rt, rgba_u8(4, 5, 10, alpha * 0.62)) {
        let mut sh_xf = prev_xf;
        sh_xf.M31 += 1.6 * s;
        sh_xf.M32 += 2.8 * s;
        rt.SetTransform(&sh_xf);
        rt.DrawGeometry(&geo, &sh, width + 1.4 * s, round_stroke);
        rt.SetTransform(&prev_xf);
    }

    // 2. Outer dark beveled chamfer contour (anglage outer wall)
    let dark_edge = if is_gold {
        rgba_u8(62, 40, 16, alpha * 0.92)
    } else {
        rgba_u8(36, 40, 48, alpha * 0.92)
    };
    if let Some(de) = solid(rt, dark_edge) {
        rt.DrawGeometry(&geo, &de, width + 1.6 * s, round_stroke);
    }

    // 3. Bright polished anglage specular highlight border
    let hi_edge = if is_gold {
        rgba_u8(255, 240, 200, alpha * 0.82)
    } else {
        rgba_u8(244, 248, 255, alpha * 0.85)
    };
    if let Some(he) = solid(rt, hi_edge) {
        rt.DrawGeometry(&geo, &he, width + 0.5 * s, round_stroke);
    }

    // 4. Inner brushed satin metallic bridge body
    let stops = if is_gold {
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(accent_rgb, 0xFCE3A8, 0.52, alpha) },
            D2D1_GRADIENT_STOP { position: 0.48, color: lerp_rgb(accent_rgb, 0xC6954C, 0.62, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(accent_rgb, 0x6E4820, 0.70, alpha) },
        ]
    } else {
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(226, 232, 240, alpha) },
            D2D1_GRADIENT_STOP { position: 0.52, color: rgba_u8(138, 145, 158, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(66, 72, 84, alpha) },
        ]
    };
    if let Some(br) = create_linear_grad(rt, (min_x, min_y), (max_x, max_y), &stops) {
        rt.DrawGeometry(&geo, &br, (width - 1.4 * s).max(1.2 * s), round_stroke);
    }
}

/// Draws a circular machined watch bridge boss (eyelet) beneath a screw or ruby jewel.
unsafe fn draw_bridge_eyelet_boss(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    is_gold: bool,
    accent_rgb: u32,
    alpha: f32,
    s: f32,
) {
    if let Some(sh) = solid(rt, rgba_u8(4, 5, 10, alpha * 0.55)) {
        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx + 1.2 * s, Y: cy + 2.2 * s }, radiusX: r + 0.8 * s, radiusY: r + 0.8 * s }, &sh);
    }
    let stops = if is_gold {
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(accent_rgb, 0xFFF0C6, 0.60, alpha) },
            D2D1_GRADIENT_STOP { position: 0.55, color: lerp_rgb(accent_rgb, 0xBE8E48, 0.65, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(78, 52, 24, alpha) },
        ]
    } else {
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(236, 240, 248, alpha) },
            D2D1_GRADIENT_STOP { position: 0.55, color: rgba_u8(138, 146, 158, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(54, 60, 70, alpha) },
        ]
    };
    if let Some(g) = create_linear_grad(rt, (cx - r, cy - r), (cx + r, cy + r), &stops) {
        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r }, &g);
    }
    if let Some(hi) = solid(rt, rgba_u8(255, 250, 240, alpha * 0.62)) {
        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r }, &hi, (0.85 * s).max(0.6), None);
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

/// Computes the continuous 24-hour celestial wheel fraction (`0.0..1.0`) and clockwise Sun angle
/// (in screen radians where `-PI/2` = 12-o'clock top zenith, `PI` = 9-o'clock dawn rising,
/// `0` = 3-o'clock sunset setting, `+PI/2` = 6-o'clock midnight nadir while Moon sits at zenith).
pub(crate) fn tourbillon_day_night_angles(hour: u32, minute: u32, second: u32) -> (f32, f32) {
    let total_secs = ((hour % 24) * 3600 + (minute % 60) * 60 + (second % 60)) as f32;
    let day_frac = (total_secs / 86_400.0).rem_euclid(1.0);
    let sun_ang = (day_frac - 0.75) * TAU;
    (day_frac, sun_ang)
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn draw_tourbillon_day_night_subdial(
    rt: &ID2D1RenderTarget,
    mcx: f32,
    mcy: f32,
    mr: f32,
    s: f32,
    accent_rgb: u32,
    alpha: f32,
    day_frac: f32,
    round_stroke: Option<&ID2D1StrokeStyle>,
) {
    let sun_ang = (day_frac.rem_euclid(1.0) - 0.75) * TAU;
    let sun_dx = sun_ang.cos();
    let sun_dy = sun_ang.sin();
    // Tangent along the dawn/dusk horizon seam (perpendicular to the Sun->Moon axis)
    let hor_dx = -sun_dy;
    let hor_dy = sun_dx;

    // 1. Cast shadow + 3D stepped rose-gold sub-bezel housing
    if let Some(msh) = solid(rt, rgba_u8(4, 6, 12, alpha * 0.62)) {
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: mcx + 1.2 * s, Y: mcy + 2.8 * s },
                radiusX: mr + 5.0 * s,
                radiusY: mr + 5.0 * s,
            },
            &msh,
        );
    }
    if let Some(mb_g) = create_linear_grad(
        rt,
        (mcx - mr - 4.0 * s, mcy - mr - 4.0 * s),
        (mcx + mr + 4.0 * s, mcy + mr + 4.0 * s),
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(accent_rgb, 0xFFF3DE, 0.62, alpha) },
            D2D1_GRADIENT_STOP { position: 0.42, color: col_rgb(accent_rgb, alpha) },
            D2D1_GRADIENT_STOP { position: 0.78, color: lerp_rgb(accent_rgb, 0x4A2E1E, 0.62, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(accent_rgb, 0xF5DCC0, 0.42, alpha) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: mr + 4.2 * s, radiusY: mr + 4.2 * s },
            &mb_g,
        );
    }
    if let Some(m_in_sh) = solid(rt, rgba_u8(26, 16, 12, alpha * 0.85)) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: mr + 0.8 * s, radiusY: mr + 0.8 * s },
            &m_in_sh,
        );
    }

    // 2. Push one razor-sharp circular clip mask for the entire rotating 24-hour celestial disc
    let disc_r = mr - 0.5 * s;
    let mut pushed_disc = false;
    if let Ok(factory) = rt.GetFactory() {
        if let Ok(m_clip) = factory.CreateEllipseGeometry(&D2D1_ELLIPSE {
            point: Vector2 { X: mcx, Y: mcy },
            radiusX: disc_r,
            radiusY: disc_r,
        }) {
            if let Ok(mlay) = rt.CreateLayer(None) {
                let mp = D2D1_LAYER_PARAMETERS {
                    contentBounds: D2D_RECT_F {
                        left: mcx - mr - 2.0 * s,
                        top: mcy - mr - 2.0 * s,
                        right: mcx + mr + 2.0 * s,
                        bottom: mcy + mr + 2.0 * s,
                    },
                    geometricMask: std::mem::ManuallyDrop::new(Some(m_clip.into())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS_NONE,
                };
                rt.PushLayer(&mp, &mlay);
                pushed_disc = true;
                let mut mp_drop = mp;
                std::mem::ManuallyDrop::drop(&mut mp_drop.geometricMask);
                std::mem::ManuallyDrop::drop(&mut mp_drop.opacityBrush);
            }
        }
    }

    // 2a. Smooth Solar-Altitude Grand Feu Enamel Sky Dome (Zero jarring hard stripe seams!)
    //     `sun_alt` runs smoothly from -1.0 (00:00 Midnight) -> 0.0 (06:00 Dawn / 18:00 Sunset) -> +1.0 (12:00 Noon):
    //     - Night (20:00..04:30): 100% pure deep starry midnight lapis navy (ZERO daytime blue or orange leaks!)
    //     - Dawn / Sunset (~05:30-07:00 & 17:00-18:30): luminous indigo-to-apricot twilight + directional horizon glow
    //     - Daytime (~08:00-16:30): 100% pure crisp azure sky as the golden Sun glides smoothly across the dome!
    let sun_alt = (-sun_dy).clamp(-1.0, 1.0);
    let smoothstep_f = |e0: f32, e1: f32, x: f32| -> f32 {
        let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let day_t = smoothstep_f(-0.18, 0.34, sun_alt);
    let twi_t = (1.0 - (sun_alt / 0.36).abs()).clamp(0.0, 1.0);
    let twi_t = twi_t * twi_t * (3.0 - 2.0 * twi_t);
    let mix_u8 = |a: (f32, f32, f32), b: (f32, f32, f32), t: f32| -> (f32, f32, f32) {
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
    };
    let to_col = |c: (f32, f32, f32)| {
        rgba_u8(
            c.0.round().clamp(0.0, 255.0) as u8,
            c.1.round().clamp(0.0, 255.0) as u8,
            c.2.round().clamp(0.0, 255.0) as u8,
            alpha,
        )
    };
    let sky_top = mix_u8(
        mix_u8((7.0, 15.0, 44.0), (46.0, 134.0, 226.0), day_t),
        (28.0, 44.0, 110.0),
        twi_t * 0.72,
    );
    let sky_mid = mix_u8(
        mix_u8((18.0, 40.0, 96.0), (104.0, 188.0, 248.0), day_t),
        (98.0, 110.0, 168.0),
        twi_t * 0.76,
    );
    let sky_hor = mix_u8(
        mix_u8((28.0, 54.0, 118.0), (178.0, 226.0, 255.0), day_t),
        (248.0, 174.0, 102.0),
        twi_t * 0.92,
    );
    if let Some(sky_grad) = create_linear_grad(
        rt,
        (mcx, mcy - disc_r),
        (mcx, mcy + 6.0 * s),
        &[
            D2D1_GRADIENT_STOP { position: 0.00, color: to_col(sky_top) },
            D2D1_GRADIENT_STOP { position: 0.56, color: to_col(sky_mid) },
            D2D1_GRADIENT_STOP { position: 1.00, color: to_col(sky_hor) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: disc_r + 0.5 * s, radiusY: disc_r + 0.5 * s },
            &sky_grad,
        );
    }

    // Directional golden sunrise/sunset horizon glow concentrated on the side where the sun rises or sets!
    if twi_t > 0.02 {
        let glow_cx = mcx + sun_dx * disc_r * 0.72;
        let glow_cy = mcy + 2.0 * s;
        if let Some(twi_glow) = create_radial_grad(
            rt,
            (glow_cx, glow_cy),
            (0.0, 0.0),
            disc_r * 0.95,
            disc_r * 0.72,
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 212, 132, alpha * twi_t * 0.62) },
                D2D1_GRADIENT_STOP { position: 0.52, color: rgba_u8(244, 148, 92, alpha * twi_t * 0.28) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(120, 74, 140, 0.0) },
            ],
        ) {
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: disc_r + 0.5 * s, radiusY: disc_r + 0.5 * s },
                &twi_glow,
            );
        }
    }

    // Helper mapping wheel-local `(along_sun, along_horizon)` into screen coordinates
    let wheel_pt = |u_sun: f32, v_hor: f32| -> (f32, f32) {
        (
            mcx + sun_dx * u_sun + hor_dx * v_hor,
            mcy + sun_dy * u_sun + hor_dy * v_hor,
        )
    };

    // 2b. DAY HEMISPHERE — Wispy sunlit cirrus clouds + Radiant 18K Golden Sun with 12 rays
    // Orbit sits cleanly at 0.54*mr so the sleeping body stays 100% hidden below the sculpted horizon plate!
    let orbit_r = mr * 0.54;
    let cloud_vis = smoothstep_f(-0.14, 0.22, sun_alt);
    if cloud_vis > 0.02 {
        if let Some(day_cloud) = solid(rt, rgba_u8(255, 252, 245, alpha * 0.28 * cloud_vis)) {
            for &(du, dv, cr) in &[
                (mr * 0.30, -mr * 0.44, 6.8 * s),
                (mr * 0.38, -mr * 0.34, 5.0 * s),
                (mr * 0.28, mr * 0.45, 6.4 * s),
                (mr * 0.36, mr * 0.35, 4.8 * s),
            ] {
                let (cx_w, cy_w) = wheel_pt(du, dv);
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx_w, Y: cy_w }, radiusX: cr, radiusY: cr * 0.72 },
                    &day_cloud,
                );
            }
        }
    }

    let (sun_x, sun_y) = wheel_pt(orbit_r, 0.0);
    if let Some(corona) = create_radial_grad(
        rt,
        (sun_x, sun_y),
        (0.0, 0.0),
        16.0 * s,
        16.0 * s,
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 246, 188, alpha * 0.82) },
            D2D1_GRADIENT_STOP { position: 0.52, color: rgba_u8(255, 206, 104, alpha * 0.34) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(255, 186, 80, 0.0) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: sun_x, Y: sun_y }, radiusX: 16.0 * s, radiusY: 16.0 * s },
            &corona,
        );
    }
    if let Some(ray_br) = solid(rt, lerp_rgb(accent_rgb, 0xFFE690, 0.78, alpha * 0.94)) {
        for i in 0..12u32 {
            let ra = sun_ang + (i as f32) * (TAU / 12.0);
            let r_in = 7.2 * s;
            let r_out = if i % 2 == 0 { 12.6 * s } else { 10.6 * s };
            let rw = if i % 2 == 0 { 1.45 * s } else { 1.0 * s };
            rt.DrawLine(
                Vector2 { X: sun_x + ra.cos() * r_in, Y: sun_y + ra.sin() * r_in },
                Vector2 { X: sun_x + ra.cos() * r_out, Y: sun_y + ra.sin() * r_out },
                &ray_br,
                rw,
                round_stroke,
            );
        }
    }
    if let Some(sun_g) = create_radial_grad(
        rt,
        (sun_x, sun_y),
        (-2.0 * s, -2.2 * s),
        8.0 * s,
        8.0 * s,
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 253, 224, alpha) },
            D2D1_GRADIENT_STOP { position: 0.48, color: lerp_rgb(accent_rgb, 0xFFD452, 0.80, alpha) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(192, 118, 28, alpha) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: sun_x, Y: sun_y }, radiusX: 7.8 * s, radiusY: 7.8 * s },
            &sun_g,
        );
    }
    if let Some(sun_rim) = solid(rt, rgba_u8(255, 248, 210, alpha * 0.72)) {
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: sun_x, Y: sun_y }, radiusX: 5.8 * s, radiusY: 5.8 * s },
            &sun_rim,
            0.7 * s,
            None,
        );
    }

    // 2c. NIGHT HEMISPHERE — Rotating golden constellation + true geometry-excluded 18K Crescent Moon
    let star_vis = smoothstep_f(0.24, -0.14, sun_alt);
    if star_vis > 0.02 {
        if let Some(star_br) = solid(rt, rgba_u8(255, 238, 178, alpha * 0.94 * star_vis)) {
            for &(nu, nv, sr) in &[
                (-mr * 0.28, -mr * 0.56, 1.30 * s),
                (-mr * 0.46, -mr * 0.40, 1.50 * s),
                (-mr * 0.68, -mr * 0.24, 1.15 * s),
                (-mr * 0.22, -mr * 0.14, 1.20 * s),
                (-mr * 0.30, mr * 0.24, 1.40 * s),
                (-mr * 0.50, mr * 0.44, 1.30 * s),
                (-mr * 0.72, mr * 0.22, 1.10 * s),
                (-mr * 0.20, mr * 0.56, 1.15 * s),
                (-mr * 0.80, -mr * 0.04, 1.05 * s),
            ] {
                let (sx, sy) = wheel_pt(nu, nv);
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: sr, radiusY: sr },
                    &star_br,
                );
            }
        }
    }

    let (moon_x, moon_y) = wheel_pt(-orbit_r, 0.0);
    if let Some(m_glow) = create_radial_grad(
        rt,
        (moon_x, moon_y),
        (0.0, 0.0),
        14.0 * s,
        14.0 * s,
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 238, 172, alpha * 0.36) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(160, 195, 255, 0.0) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: moon_x, Y: moon_y }, radiusX: 14.0 * s, radiusY: 14.0 * s },
            &m_glow,
        );
    }
    let moon_r = 8.8 * s;
    let cut_dx = hor_dx * 4.2 * s + sun_dx * 2.1 * s;
    let cut_dy = hor_dy * 4.2 * s + sun_dy * 2.1 * s;
    let mut drew_true_crescent = false;
    if let Ok(factory) = rt.GetFactory() {
        if let (Ok(outer_geo), Ok(inner_geo), Ok(cresc_path)) = (
            factory.CreateEllipseGeometry(&D2D1_ELLIPSE {
                point: Vector2 { X: moon_x, Y: moon_y },
                radiusX: moon_r,
                radiusY: moon_r,
            }),
            factory.CreateEllipseGeometry(&D2D1_ELLIPSE {
                point: Vector2 { X: moon_x + cut_dx, Y: moon_y + cut_dy },
                radiusX: moon_r * 0.84,
                radiusY: moon_r * 0.84,
            }),
            factory.CreatePathGeometry(),
        ) {
            if let Ok(sink) = cresc_path.Open() {
                if outer_geo
                    .CombineWithGeometry(&inner_geo, D2D1_COMBINE_MODE_EXCLUDE, None, 0.25, &sink)
                    .is_ok()
                    && sink.Close().is_ok()
                {
                    if let Some(cm_g) = create_linear_grad(
                        rt,
                        (moon_x - moon_r, moon_y - moon_r),
                        (moon_x + moon_r, moon_y + moon_r),
                        &[
                            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 248, 200, alpha) },
                            D2D1_GRADIENT_STOP { position: 0.6, color: lerp_rgb(accent_rgb, 0xF0C45A, 0.78, alpha) },
                            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(152, 102, 34, alpha) },
                        ],
                    ) {
                        rt.FillGeometry(&cresc_path, &cm_g, None);
                        drew_true_crescent = true;
                    }
                }
            }
        }
    }
    if !drew_true_crescent {
        if let Some(cm_g) = create_linear_grad(
            rt,
            (moon_x - moon_r, moon_y - moon_r),
            (moon_x + moon_r, moon_y + moon_r),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 246, 194, alpha) },
                D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(accent_rgb, 0xCC9436, 0.72, alpha) },
            ],
        ) {
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: moon_x, Y: moon_y }, radiusX: moon_r, radiusY: moon_r },
                &cm_g,
            );
        }
    }

    // 2d. True Haute-Horlogerie Semicircular Lower Horizon Mask (Patek / Jaeger-LeCoultre Rendez-Vous style):
    //     Opaque scalloped horizon bridge across the lower ~48% so the upper ~150° sky dome shows
    //     100% pure starry night from ~20:00-04:30 (ZERO blue daytime sky / sun peeking out at 10:47 PM!),
    //     100% pure azure daylight from ~08:00-16:30, and smooth rising/setting handoff at Dawn & Sunset!
    if let (Some(hor_fill), Some(hor_rim)) = (
        create_linear_grad(
            rt,
            (mcx, mcy - 4.0 * s),
            (mcx, mcy + mr),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(26, 28, 42, alpha) },
                D2D1_GRADIENT_STOP { position: 0.45, color: rgba_u8(15, 17, 26, alpha) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(9, 10, 16, alpha) },
            ],
        ),
        solid(rt, lerp_rgb(accent_rgb, 0xF5D998, 0.68, alpha * 0.86)),
    ) {
        let lobes: [(f32, f32, f32); 3] = [
            (mcx - 22.0 * s, mcy + 16.5 * s, 21.5 * s),
            (mcx + 22.0 * s, mcy + 16.5 * s, 21.5 * s),
            (mcx, mcy + 22.0 * s, 20.5 * s),
        ];
        // Draw outer rose-gold filigree rim FIRST, then fill all 3 lobes cleanly so ONLY the
        // outer scalloped triple-cloud silhouette gleams in rose gold (zero interior crossings!).
        for &(clx, cly, clr) in &lobes {
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: clx, Y: cly }, radiusX: clr, radiusY: clr },
                &hor_rim,
                1.85 * s,
                None,
            );
        }
        rt.FillRectangle(
            &D2D_RECT_F {
                left: mcx - disc_r,
                top: mcy + 11.0 * s,
                right: mcx + disc_r,
                bottom: mcy + disc_r + 2.0 * s,
            },
            &hor_fill,
        );
        for &(clx, cly, clr) in &lobes {
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: clx, Y: cly }, radiusX: clr, radiusY: clr },
                &hor_fill,
            );
        }
        // Subtle Breguet concentric guilloché filigree arcs & golden center medallion pip on lower horizon plate
        if let Some(guil) = solid(rt, lerp_rgb(accent_rgb, 0xE8C88A, 0.55, alpha * 0.22)) {
            for r_arc in [10.0 * s, 15.5 * s, 21.0 * s] {
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: mcx, Y: mcy + mr + 2.0 * s },
                        radiusX: r_arc,
                        radiusY: r_arc,
                    },
                    &guil,
                    0.75 * s,
                    None,
                );
            }
        }
        if let Some(pip_br) = solid(rt, lerp_rgb(accent_rgb, 0xFFE6A8, 0.72, alpha * 0.65)) {
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy + 18.5 * s }, radiusX: 1.8 * s, radiusY: 1.8 * s },
                &pip_br,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: mcx - 9.0 * s, Y: mcy + 21.5 * s }, radiusX: 1.1 * s, radiusY: 1.1 * s },
                &pip_br,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: mcx + 9.0 * s, Y: mcy + 21.5 * s }, radiusX: 1.1 * s, radiusY: 1.1 * s },
                &pip_br,
            );
        }
    }

    // 2e. Recessed sapphire dome specular highlight & subtle inner vignette
    if let Some(glaze) = create_radial_grad(
        rt,
        (mcx - 8.0 * s, mcy - 13.0 * s),
        (0.0, 0.0),
        disc_r * 0.92,
        disc_r * 0.72,
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 255, 255, alpha * 0.22) },
            D2D1_GRADIENT_STOP { position: 0.55, color: rgba_u8(255, 255, 255, alpha * 0.04) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(255, 255, 255, 0.0) },
        ],
    ) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: disc_r, radiusY: disc_r },
            &glaze,
        );
    }

    if pushed_disc {
        rt.PopLayer();
    }

    // 3. Crisp outer golden specular ring + tiny 12-o'clock zenith pointer pip
    if let Some(mrim) = solid(rt, lerp_rgb(accent_rgb, 0xFFF2D4, 0.55, alpha * 0.80)) {
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: mr + 3.6 * s, radiusY: mr + 3.6 * s },
            &mrim,
            1.1 * s,
            None,
        );
        // Zenith marker pip at 12-o'clock of the Day/Night sub-bezel
        fill_polygon(
            rt,
            &[
                Vector2 { X: mcx, Y: mcy - mr + 2.8 * s },
                Vector2 { X: mcx - 3.0 * s, Y: mcy - mr - 2.6 * s },
                Vector2 { X: mcx + 3.0 * s, Y: mcy - mr - 2.6 * s },
            ],
            &mrim,
        );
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
        // 1. TOURBILLON SKELETON — Photorealistic 3D Rose-Gold Bezel, Openworked
        //    Interlocking 18K Gold/Rhodium Gear Train, Tourbillon Balance & Moonphase
        // =====================================================================
        RainmeterSkinId::TourbillonSkeleton => {
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;
            let r_cavity = 113.2 * s;
            let r_chapter_in = 114.8 * s;
            let r_chapter_out = 127.6 * s;

            // 1. Per-pixel 3D PBR baked multi-stepped rose-gold case, satin champagne chapter ring
            //    & recessed Côtes de Genève obsidian movement floor (cached per accent_rgb)
            if let Some(base_bmp) = artisan_pbr::get_tourbillon_base_bitmap(rt, cfg.accent_rgb) {
                let dst = D2D_RECT_F { left: ox, top: oy, right: ox + w, bottom: oy + h };
                rt.DrawBitmap(
                    &base_bmp,
                    Some(&dst),
                    alpha,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }

            // 2. Clipped recessed movement cavity: dense interlocking 3D openworked gear train,
            //    oscillating 9-o'clock balance wheel, chamfered skeleton bridges, rubies & moonphase
            let mut pushed_cavity_layer = false;
            if let Ok(factory) = rt.GetFactory() {
                if let Ok(cav_geo) = factory.CreateEllipseGeometry(&D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r_cavity,
                    radiusY: r_cavity,
                }) {
                    if let Ok(layer) = rt.CreateLayer(None) {
                        let params = D2D1_LAYER_PARAMETERS {
                            contentBounds: D2D_RECT_F {
                                left: cx - r_cavity - 2.0 * s,
                                top: cy - r_cavity - 2.0 * s,
                                right: cx + r_cavity + 2.0 * s,
                                bottom: cy + r_cavity + 2.0 * s,
                            },
                            geometricMask: std::mem::ManuallyDrop::new(Some(cav_geo.into())),
                            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            maskTransform: Matrix3x2::identity(),
                            opacity: 1.0,
                            opacityBrush: std::mem::ManuallyDrop::new(None),
                            layerOptions: D2D1_LAYER_OPTIONS_NONE,
                        };
                        rt.PushLayer(&params, &layer);
                        pushed_cavity_layer = true;
                        let mut p_drop = params;
                        std::mem::ManuallyDrop::drop(&mut p_drop.geometricMask);
                        std::mem::ManuallyDrop::drop(&mut p_drop.opacityBrush);
                    }
                }
            }

            let g_phase = live.anim_phase * 0.42;

            // Layer A — Deep background interlocking sub-train gears
            draw_3d_horology_gear(rt, cx - 50.0 * s, cy - 34.0 * s, 32.0 * s, 20, 5, g_phase * 0.85, false, cfg.accent_rgb, alpha * 0.88, s, false);
            draw_3d_horology_gear(rt, cx + 48.0 * s, cy + 28.0 * s, 30.0 * s, 18, 5, -g_phase * 1.05, false, cfg.accent_rgb, alpha * 0.90, s, false);
            draw_3d_horology_gear(rt, cx - 44.0 * s, cy + 44.0 * s, 26.0 * s, 16, 5, g_phase * 1.18, true, cfg.accent_rgb, alpha * 0.84, s, false);

            // Layer B — Primary 18K brushed gold & rhodium main gear train
            draw_3d_horology_gear(rt, cx + 2.0 * s, cy - 36.0 * s, 42.0 * s, 26, 5, g_phase * 0.52, true, cfg.accent_rgb, alpha, s, true);
            draw_3d_horology_gear(rt, cx + 52.0 * s, cy - 10.0 * s, 35.0 * s, 22, 5, -g_phase * 0.78, true, cfg.accent_rgb, alpha, s, true);
            draw_3d_horology_gear(rt, cx - 46.0 * s, cy - 18.0 * s, 28.0 * s, 18, 5, -g_phase * 0.96, true, cfg.accent_rgb, alpha * 0.96, s, false);
            draw_3d_horology_gear(rt, cx + 24.0 * s, cy + 12.0 * s, 24.0 * s, 16, 5, g_phase * 1.25, false, cfg.accent_rgb, alpha, s, false);
            draw_3d_horology_gear(rt, cx - 10.0 * s, cy + 2.0 * s, 26.0 * s, 18, 5, -g_phase * 1.08, true, cfg.accent_rgb, alpha * 0.98, s, false);

            // Layer C — 9-o'clock Live Oscillating Silver-Steel Tourbillon Balance Wheel & Hairspring
            let bcx = cx - 50.0 * s;
            let bcy = cy + 12.0 * s;
            let br_bal = 31.0 * s;
            let bal_osc = (live.anim_phase * 4.6).sin() * 0.62;
            // Recessed dark escapement well
            if let Some(well) = solid(rt, rgba_u8(8, 10, 14, alpha * 0.66)) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br_bal + 3.0 * s, radiusY: br_bal + 3.0 * s }, &well);
            }
            // Oscillating balance rim with golden timing poise screws
            if let Some(bal_g) = create_linear_grad(
                rt,
                (bcx - br_bal, bcy - br_bal),
                (bcx + br_bal, bcy + br_bal),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(244, 248, 255, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba_u8(152, 160, 174, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(216, 224, 236, alpha) },
                ],
            ) {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br_bal, radiusY: br_bal }, &bal_g, 3.6 * s, None);
                for k in 0..3usize {
                    let a = bal_osc + (k as f32 / 3.0) * TAU;
                    rt.DrawLine(
                        Vector2 { X: bcx + a.cos() * 5.0 * s, Y: bcy + a.sin() * 5.0 * s },
                        Vector2 { X: bcx + a.cos() * (br_bal - 1.5 * s), Y: bcy + a.sin() * (br_bal - 1.5 * s) },
                        &bal_g,
                        2.3 * s,
                        round_stroke.as_ref(),
                    );
                }
            }
            if let Some(poise) = solid(rt, lerp_rgb(cfg.accent_rgb, 0xFFE69A, 0.72, alpha)) {
                for p in 0..12usize {
                    let a = bal_osc + (p as f32 / 12.0) * TAU;
                    let px_p = bcx + a.cos() * (br_bal + 2.4 * s);
                    let py_p = bcy + a.sin() * (br_bal + 2.4 * s);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px_p, Y: py_p }, radiusX: 1.65 * s, radiusY: 1.65 * s }, &poise);
                }
            }
            // Coiled heat-blued spiral hairspring inside balance wheel
            if let Some(hs_br) = solid(rt, rgba_u8(94, 152, 245, alpha * 0.85)) {
                let mut prev_pt: Option<Vector2> = None;
                let turns = 3.2f32;
                let steps = 48usize;
                for st in 0..=steps {
                    let frac = st as f32 / steps as f32;
                    let a = bal_osc * 0.5 + frac * turns * TAU;
                    let rr = (4.5 + frac * 15.5) * s;
                    let cur = Vector2 { X: bcx + a.cos() * rr, Y: bcy + a.sin() * rr };
                    if let Some(p0) = prev_pt {
                        rt.DrawLine(p0, cur, &hs_br, (0.85 * s).max(0.6), None);
                    }
                    prev_pt = Some(cur);
                }
            }
            draw_3d_ruby_jewel(rt, bcx, bcy, 4.6 * s, cfg.accent_rgb, alpha, s);

            // Layer D — Graceful Organic Curved Haute Horlogerie Skeleton Bridges & Eyelets
            let rs_ref = round_stroke.as_ref();
            // Upper sweeping twin-arch rose-gold barrel bridge (10:00 -> 12:00 -> 2:00)
            draw_curved_skeleton_rib(
                rt,
                Vector2 { X: cx - 76.0 * s, Y: cy - 58.0 * s },
                Vector2 { X: cx - 36.0 * s, Y: cy - 94.0 * s },
                Vector2 { X: cx + 36.0 * s, Y: cy - 94.0 * s },
                Vector2 { X: cx + 76.0 * s, Y: cy - 58.0 * s },
                7.6 * s,
                true,
                cfg.accent_rgb,
                alpha,
                s,
                rs_ref,
            );
            // Graceful Y-arabesque gold rib from 12:00 arch down into central jewel & cannon pinion
            draw_curved_skeleton_rib(
                rt,
                Vector2 { X: cx - 22.0 * s, Y: cy - 78.0 * s },
                Vector2 { X: cx - 10.0 * s, Y: cy - 52.0 * s },
                Vector2 { X: cx - 4.0 * s, Y: cy - 34.0 * s },
                Vector2 { X: cx, Y: cy - 4.0 * s },
                5.4 * s,
                true,
                cfg.accent_rgb,
                alpha,
                s,
                rs_ref,
            );
            draw_curved_skeleton_rib(
                rt,
                Vector2 { X: cx + 22.0 * s, Y: cy - 78.0 * s },
                Vector2 { X: cx + 10.0 * s, Y: cy - 52.0 * s },
                Vector2 { X: cx + 4.0 * s, Y: cy - 34.0 * s },
                Vector2 { X: cx, Y: cy - 4.0 * s },
                5.4 * s,
                true,
                cfg.accent_rgb,
                alpha,
                s,
                rs_ref,
            );
            // Left slender curved rhodium tourbillon balance-cock bridge (8:30 -> 9:00 balance jewel)
            draw_curved_skeleton_rib(
                rt,
                Vector2 { X: cx - 96.0 * s, Y: cy - 12.0 * s },
                Vector2 { X: cx - 80.0 * s, Y: cy - 28.0 * s },
                Vector2 { X: cx - 64.0 * s, Y: cy - 8.0 * s },
                Vector2 { X: bcx, Y: bcy },
                6.2 * s,
                false,
                cfg.accent_rgb,
                alpha,
                s,
                rs_ref,
            );
            // Right curved rhodium escapement & gear-train C-bridge (2:00 -> 4:30)
            draw_curved_skeleton_rib(
                rt,
                Vector2 { X: cx + 76.0 * s, Y: cy - 44.0 * s },
                Vector2 { X: cx + 100.0 * s, Y: cy - 4.0 * s },
                Vector2 { X: cx + 92.0 * s, Y: cy + 42.0 * s },
                Vector2 { X: cx + 56.0 * s, Y: cy + 68.0 * s },
                7.2 * s,
                false,
                cfg.accent_rgb,
                alpha,
                s,
                rs_ref,
            );
            draw_curved_skeleton_rib(
                rt,
                Vector2 { X: cx + 84.0 * s, Y: cy - 10.0 * s },
                Vector2 { X: cx + 68.0 * s, Y: cy - 12.0 * s },
                Vector2 { X: cx + 60.0 * s, Y: cy - 10.0 * s },
                Vector2 { X: cx + 52.0 * s, Y: cy - 10.0 * s },
                5.6 * s,
                false,
                cfg.accent_rgb,
                alpha,
                s,
                rs_ref,
            );
            // Lower left curved gold bridge arm cradling 7:30 -> moonphase
            draw_curved_skeleton_rib(
                rt,
                Vector2 { X: cx - 84.0 * s, Y: cy + 36.0 * s },
                Vector2 { X: cx - 68.0 * s, Y: cy + 64.0 * s },
                Vector2 { X: cx - 44.0 * s, Y: cy + 72.0 * s },
                Vector2 { X: cx - 28.0 * s, Y: cy + 66.0 * s },
                6.2 * s,
                true,
                cfg.accent_rgb,
                alpha,
                s,
                rs_ref,
            );

            // Machined circular eyelet bosses + jewel chatons + 8 heat-blued slotted screws
            draw_bridge_eyelet_boss(rt, cx, cy - 36.0 * s, 9.2 * s, true, cfg.accent_rgb, alpha, s);
            draw_bridge_eyelet_boss(rt, bcx, bcy, 7.6 * s, false, cfg.accent_rgb, alpha, s);
            draw_bridge_eyelet_boss(rt, cx + 52.0 * s, cy - 10.0 * s, 7.4 * s, false, cfg.accent_rgb, alpha, s);
            draw_3d_ruby_jewel(rt, cx, cy - 36.0 * s, 5.2 * s, cfg.accent_rgb, alpha, s);
            draw_3d_ruby_jewel(rt, bcx, bcy, 4.4 * s, cfg.accent_rgb, alpha, s);
            draw_3d_ruby_jewel(rt, cx + 52.0 * s, cy - 10.0 * s, 4.2 * s, cfg.accent_rgb, alpha, s);

            for &(bx, by, sang, gold_boss) in &[
                (cx - 64.0 * s, cy - 64.0 * s, 0.55f32, true),
                (cx + 64.0 * s, cy - 64.0 * s, -0.45, true),
                (cx - 90.0 * s, cy - 14.0 * s, 1.15, false),
                (cx + 88.0 * s, cy - 12.0 * s, -0.82, false),
                (cx - 72.0 * s, cy + 54.0 * s, 0.35, true),
                (cx + 62.0 * s, cy + 62.0 * s, -0.62, false),
                (cx - 24.0 * s, cy - 80.0 * s, 0.85, true),
                (cx + 24.0 * s, cy - 80.0 * s, -0.25, true),
            ] {
                draw_bridge_eyelet_boss(rt, bx, by, 7.2 * s, gold_boss, cfg.accent_rgb, alpha, s);
                draw_3d_blued_screw(rt, bx, by, 4.6 * s, sang, alpha, s);
            }

            // Layer E — 6-o'clock Haute Horlogerie 24-Hour Rotating Day & Night Celestial Sub-Dial
            // Rotates smoothly 360° per 24 hours (Sun arcs across azure day sky 06:00->18:00;
            // Crescent Moon & golden constellation glide across starry lapis night 18:00->06:00).
            let mcx = cx;
            let mcy = cy + 53.0 * s;
            let mr = 36.5 * s;
            let day_frac = if live.is_preview {
                // Iconic sunrise split (~06:36) showcasing golden Sun rising into azure morning sky
                // on the left while starry night sky & Crescent Moon set gently on the right!
                0.275
            } else {
                tourbillon_day_night_angles(t.hour, t.minute, t.second).0
            };
            draw_tourbillon_day_night_subdial(
                rt,
                mcx,
                mcy,
                mr,
                s,
                cfg.accent_rgb,
                alpha,
                day_frac,
                round_stroke.as_ref(),
            );

            if pushed_cavity_layer {
                rt.PopLayer();
            }

            // 3. Precision 60-minute railroad track + sculpted 3D faceted blued-steel applied batons
            let tick_dark = solid(rt, rgba_u8(54, 38, 28, alpha * 0.74));
            for i in 0..60usize {
                let ang = (i as f32 / 60.0) * TAU - FRAC_PI_2;
                let is_hr = i % 5 == 0;
                if i == 0 {
                    // Iconic double blued-steel baton at 12 o'clock
                    draw_3d_blued_baton(rt, cx, cy, ang, r_chapter_in + 0.5 * s, r_chapter_out, 1.65 * s, -2.8 * s, alpha, s);
                    draw_3d_blued_baton(rt, cx, cy, ang, r_chapter_in + 0.5 * s, r_chapter_out, 1.65 * s, 2.8 * s, alpha, s);
                } else if is_hr {
                    let r_in = if i == 30 { r_chapter_in + 5.0 * s } else { r_chapter_in + 0.5 * s };
                    draw_3d_blued_baton(rt, cx, cy, ang, r_in, r_chapter_out, 1.85 * s, 0.0, alpha, s);
                } else if let Some(ref td) = tick_dark {
                    let r0 = r_chapter_out - 6.0 * s;
                    let r1 = r_chapter_out - 0.5 * s;
                    rt.DrawLine(
                        Vector2 { X: cx + ang.cos() * r0, Y: cy + ang.sin() * r0 },
                        Vector2 { X: cx + ang.cos() * r1, Y: cy + ang.sin() * r1 },
                        td,
                        (0.95 * s).max(0.65),
                        None,
                    );
                }
            }

            // 4. Sculpted 3D two-faceted heat-blued Dauphine watch hands + sweeping mechanical seconds hand
            let subsec_live = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_millis() as f32 / 1000.0)
                .unwrap_or(0.0);
            let sec_f = if live.is_preview {
                t.second as f32 + (live.anim_phase * 2.0) % 60.0
            } else {
                t.second as f32 + subsec_live
            };
            let hr_ang = if live.is_preview {
                // Iconic horology 10:10 gallery framing during Studio preview
                ((10.0 + 10.0 / 60.0) / 12.0) * TAU - FRAC_PI_2
            } else {
                (((t.hour % 12) as f32 + t.minute as f32 / 60.0) / 12.0) * TAU - FRAC_PI_2
            };
            let min_ang = if live.is_preview {
                (10.0 / 60.0) * TAU - FRAC_PI_2
            } else {
                ((t.minute as f32 + sec_f / 60.0) / 60.0) * TAU - FRAC_PI_2
            };
            let sec_ang = ((sec_f % 60.0) / 60.0) * TAU - FRAC_PI_2;

            draw_3d_blued_hand(rt, cx, cy, hr_ang, 74.0 * s, 18.0 * s, 7.2 * s, alpha, s, cfg.use_shadow);
            draw_3d_blued_hand(rt, cx, cy, min_ang, 112.0 * s, 22.0 * s, 5.4 * s, alpha, s, cfg.use_shadow);

            // Refined rose-gold sweeping seconds needle staying cleanly inside the chapter track
            if let Some(sec_sh) = solid(rt, rgba_u8(4, 6, 12, alpha * 0.35)) {
                rt.DrawLine(
                    Vector2 { X: cx - sec_ang.cos() * 20.0 * s + 1.5 * s, Y: cy - sec_ang.sin() * 20.0 * s + 2.6 * s },
                    Vector2 { X: cx + sec_ang.cos() * 98.0 * s + 1.5 * s, Y: cy + sec_ang.sin() * 98.0 * s + 2.6 * s },
                    &sec_sh,
                    1.2 * s,
                    round_stroke.as_ref(),
                );
            }
            rt.DrawLine(
                Vector2 { X: cx - sec_ang.cos() * 20.0 * s, Y: cy - sec_ang.sin() * 20.0 * s },
                Vector2 { X: cx + sec_ang.cos() * 98.0 * s, Y: cy + sec_ang.sin() * 98.0 * s },
                accent,
                1.15 * s,
                round_stroke.as_ref(),
            );
            // 3D blued-steel & rose-gold center hand boss with specular catchlight
            if let Some(cap_b) = create_radial_grad(
                rt,
                (cx, cy),
                (-3.0 * s, -3.0 * s),
                9.2 * s,
                9.2 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(136, 186, 255, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.55, color: rgba_u8(42, 88, 188, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(16, 36, 92, alpha) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 8.8 * s, radiusY: 8.8 * s }, &cap_b);
            }
            if let Some(cap_g) = create_radial_grad(
                rt,
                (cx, cy),
                (-1.5 * s, -1.5 * s),
                4.6 * s,
                4.6 * s,
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 248, 224, alpha) },
                    D2D1_GRADIENT_STOP { position: 0.6, color: col_rgb(cfg.accent_rgb, alpha) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(88, 56, 32, alpha) },
                ],
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 4.5 * s, radiusY: 4.5 * s }, &cap_g);
            }

            // 5. Domed sapphire crystal crescent glare along upper-left bevel + gentle diagonal sheen
            if let Some(gl) = create_linear_grad(
                rt,
                (cx - 110.0 * s, cy - 125.0 * s),
                (cx + 52.0 * s, cy + 36.0 * s),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 252, 248, alpha * 0.22) },
                    D2D1_GRADIENT_STOP { position: 0.36, color: rgba_u8(240, 248, 255, alpha * 0.06) },
                    D2D1_GRADIENT_STOP { position: 0.58, color: rgba_u8(255, 255, 255, 0.0) },
                ],
            ) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 132.0 * s, radiusY: 132.0 * s },
                    &gl,
                );
            }
            if let Some(arc_gl) = solid(rt, rgba_u8(255, 250, 244, alpha * 0.34)) {
                draw_arc_segments(rt, cx, cy, 129.5 * s, -PI * 0.86, PI * 0.34, 24, &arc_gl, 2.2 * s);
            }
        }

        // =====================================================================
        // 2. VACUUM TUBE HI-FI — Photorealistic 3D Ray-Shaded 12AX7 Tubes,
        //    Brushed Titanium Amp Deck, Dual Backlit VU Meters & Media Controls
        // =====================================================================
        RainmeterSkinId::VacuumTubeVuPlayer => {
            let amp_top = oy + 76.0 * s;

            // 1. Per-pixel 3D PBR baked amp chassis, transformer, glass tubes, chrome bolts,
            //    isolation feet, orange deck bounce & backlit VU housings (cached per accent_rgb)
            if let Some(amp_bmp) = artisan_pbr::get_vacuum_tube_chassis_bitmap(rt, cfg.accent_rgb) {
                let dst = D2D_RECT_F { left: ox, top: oy, right: ox + w, bottom: oy + h };
                rt.DrawBitmap(
                    &amp_bmp,
                    Some(&dst),
                    alpha,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }

            // 2. Live audio-reactive incandescent tungsten filament pulse + top-deck orange bounce
            let bass = sample_band(live.bands, 0.16, live.anim_phase, live.is_preview);
            let treble = sample_band(live.bands, 0.68, live.anim_phase, live.is_preview);
            for (ti, tx) in [ox + 92.0 * s, ox + w - 92.0 * s].into_iter().enumerate() {
                let lvl = if ti == 0 { bass } else { treble };
                let pulse = (0.35 + lvl * 0.65).clamp(0.25, 1.0);
                // Pulsing filament core glow inside lower glass bulb
                if let Some(fil_g) = create_radial_grad(
                    rt,
                    (tx, oy + 63.0 * s),
                    (0.0, 0.0),
                    24.0 * s,
                    20.0 * s,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 244, 198, alpha * 0.44 * pulse) },
                        D2D1_GRADIENT_STOP { position: 0.45, color: col_rgb(cfg.accent_rgb, alpha * 0.32 * pulse) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    ],
                ) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: tx, Y: oy + 63.0 * s }, radiusX: 24.0 * s, radiusY: 20.0 * s },
                        &fil_g,
                    );
                }
                // Warm orange audio-reactive reflection pooling on the brushed aluminum top deck
                if let Some(deck_g) = create_radial_grad(
                    rt,
                    (tx, amp_top + 4.0 * s),
                    (0.0, 0.0),
                    34.0 * s,
                    8.5 * s,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: col_rgb(cfg.accent_rgb, alpha * 0.34 * pulse) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: col_rgb(cfg.accent_rgb, 0.0) },
                    ],
                ) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: tx, Y: amp_top + 4.0 * s }, radiusX: 34.0 * s, radiusY: 8.5 * s },
                        &deck_g,
                    );
                }
            }

            // 3. Dual precision vintage analog VU meters with graduated dB arcs & shadowed needles
            let vu_w = 114.0 * s;
            let vu_h = 46.0 * s;
            let vu_y = amp_top + 18.0 * s;
            let tf_vu = make_resolved_tf(
                dw,
                custom_fonts,
                &serif_fams,
                9.5 * s,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            let tf_db = make_resolved_tf(
                dw,
                custom_fonts,
                &sans_fams,
                5.8 * s,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            );
            for (vi, vx) in [ox + 32.0 * s, ox + w - 32.0 * s - vu_w].into_iter().enumerate() {
                let vr = D2D_RECT_F { left: vx, top: vu_y, right: vx + vu_w, bottom: vu_y + vu_h };
                let piv_x = vx + vu_w * 0.5;
                let piv_y = vu_y + vu_h + 11.0 * s;
                let arc_r = 44.5 * s;

                rt.PushAxisAlignedClip(&vr, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                // Main espresso dB scale arc (-20 .. 0) & crimson overload arc (0 .. +3)
                if let Some(scale_br) = solid(rt, rgba_u8(40, 28, 18, alpha * 0.86)) {
                    draw_arc_segments(rt, piv_x, piv_y, arc_r, -PI * 0.77, PI * 0.37, 22, &scale_br, 1.15 * s);
                    draw_arc_segments(rt, piv_x, piv_y, arc_r - 3.0 * s, -PI * 0.77, PI * 0.37, 22, &scale_br, 0.55 * s);
                    // 13 fine radial dB graduation ticks
                    for tk in 0..=12usize {
                        let frac = tk as f32 / 12.0;
                        let a = -PI * 0.77 + frac * (PI * 0.54);
                        let maj = tk % 3 == 0;
                        let r0 = arc_r - 0.5 * s;
                        let r1 = arc_r + if maj { 4.2 * s } else { 2.4 * s };
                        if frac < 0.69 {
                            rt.DrawLine(
                                Vector2 { X: piv_x + a.cos() * r0, Y: piv_y + a.sin() * r0 },
                                Vector2 { X: piv_x + a.cos() * r1, Y: piv_y + a.sin() * r1 },
                                &scale_br,
                                if maj { 1.1 * s } else { 0.7 * s },
                                None,
                            );
                        }
                    }
                }
                if let Some(red_br) = solid(rt, rgba_u8(194, 38, 34, alpha * 0.94)) {
                    draw_arc_segments(rt, piv_x, piv_y, arc_r, -PI * 0.40, PI * 0.17, 12, &red_br, 2.0 * s);
                    for tk in 9..=12usize {
                        let frac = tk as f32 / 12.0;
                        let a = -PI * 0.77 + frac * (PI * 0.54);
                        rt.DrawLine(
                            Vector2 { X: piv_x + a.cos() * (arc_r - 0.5 * s), Y: piv_y + a.sin() * (arc_r - 0.5 * s) },
                            Vector2 { X: piv_x + a.cos() * (arc_r + 3.8 * s), Y: piv_y + a.sin() * (arc_r + 3.8 * s) },
                            &red_br,
                            1.05 * s,
                            None,
                        );
                    }
                }
                if let Some(ref tfd) = tf_db {
                    if let Some(dk) = solid(rt, rgba_u8(46, 34, 22, alpha * 0.82)) {
                        for &(lbl, frac) in &[("-20", 0.04f32), ("-7", 0.34), ("0", 0.67), ("+3", 0.95)] {
                            let a = -PI * 0.77 + frac * (PI * 0.54);
                            let lx_d = piv_x + a.cos() * (arc_r - 7.8 * s);
                            let ly_d = piv_y + a.sin() * (arc_r - 7.8 * s);
                            draw_shadowed_text(
                                rt,
                                lbl,
                                tfd,
                                D2D_RECT_F { left: lx_d - 12.0 * s, top: ly_d - 5.0 * s, right: lx_d + 12.0 * s, bottom: ly_d + 5.0 * s },
                                &dk,
                                None,
                                s,
                                false,
                            );
                        }
                    }
                }
                if let Some(ref tfv) = tf_vu {
                    if let Some(dk) = solid(rt, rgba_u8(36, 26, 18, alpha * 0.88)) {
                        draw_shadowed_text(
                            rt,
                            "VU",
                            tfv,
                            D2D_RECT_F { left: vx, top: vu_y + 21.5 * s, right: vx + vu_w, bottom: vu_y + 34.5 * s },
                            &dk,
                            None,
                            s,
                            false,
                        );
                    }
                }

                // Live ballistic VU needle with soft cast shadow onto cream dial face
                let lvl = if vi == 0 { bass } else { treble };
                let n_ang = -PI * 0.74 + lvl.clamp(0.08, 0.95) * (PI * 0.48);
                let tip_x = piv_x + n_ang.cos() * (arc_r + 4.5 * s);
                let tip_y = piv_y + n_ang.sin() * (arc_r + 4.5 * s);
                if let Some(nsh) = solid(rt, rgba_u8(44, 26, 10, alpha * 0.34)) {
                    rt.DrawLine(
                        Vector2 { X: piv_x + 2.0 * s, Y: piv_y + 1.5 * s },
                        Vector2 { X: tip_x + 2.0 * s, Y: tip_y + 1.5 * s },
                        &nsh,
                        1.7 * s,
                        round_stroke.as_ref(),
                    );
                }
                if let Some(nd_br) = solid(rt, rgba_u8(24, 18, 14, alpha)) {
                    rt.DrawLine(
                        Vector2 { X: piv_x, Y: piv_y },
                        Vector2 { X: tip_x, Y: tip_y },
                        &nd_br,
                        1.45 * s,
                        round_stroke.as_ref(),
                    );
                }
                // Dark pivot cap at bottom-center of meter
                if let Some(cap) = solid(rt, rgba_u8(26, 24, 24, alpha)) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: piv_x, Y: vu_y + vu_h + 2.0 * s }, radiusX: 9.0 * s, radiusY: 6.5 * s }, &cap);
                }
                rt.PopAxisAlignedClip();
            }

            // 4. Bottom Media Deck: Recessed Album Art + Crisp Title/Artist + Audiophile Controls
            let cov_rc = D2D_RECT_F {
                left: ox + 26.0 * s,
                top: amp_top + 74.0 * s,
                right: ox + 90.0 * s,
                bottom: amp_top + 138.0 * s,
            };
            if let Some(bmp) = live.cover_bmp {
                draw_cover_rounded(rt, bmp, cov_rc, 5.5 * s, alpha);
            } else {
                // Moody golden-horizon twilight cover placeholder ("Nocturne in Gold")
                if let Some(cg) = create_linear_grad(
                    rt,
                    (cov_rc.left, cov_rc.top),
                    (cov_rc.left, cov_rc.bottom),
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(28, 30, 34, alpha) },
                        D2D1_GRADIENT_STOP { position: 0.56, color: rgba_u8(74, 62, 42, alpha) },
                        D2D1_GRADIENT_STOP { position: 0.72, color: lerp_rgb(cfg.accent_rgb, 0xFFE8B0, 0.52, alpha) },
                        D2D1_GRADIENT_STOP { position: 0.78, color: rgba_u8(28, 22, 16, alpha) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(12, 11, 12, alpha) },
                    ],
                ) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cov_rc, radiusX: 5.5 * s, radiusY: 5.5 * s }, &cg);
                }
                // Warm reflected sun streak on water inside album art
                if let Some(sun) = create_radial_grad(
                    rt,
                    (cov_rc.left + 32.0 * s, cov_rc.top + 45.0 * s),
                    (0.0, 0.0),
                    24.0 * s,
                    12.0 * s,
                    &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u8(255, 246, 206, alpha * 0.85) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u8(255, 188, 92, 0.0) },
                    ],
                ) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cov_rc, radiusX: 5.5 * s, radiusY: 5.5 * s }, &sun);
                }
            }
            if let Some(cov_rim) = solid(rt, rgba_u8(255, 255, 255, alpha * 0.14)) {
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cov_rc, radiusX: 5.5 * s, radiusY: 5.5 * s }, &cov_rim, 0.9 * s, None);
            }

            let is_placeholder_title = live.media.title.is_empty()
                || (live.is_preview && live.media.title.eq_ignore_ascii_case("Autumn Sanctuary"));
            let title = if is_placeholder_title {
                "Nocturne in Gold"
            } else {
                live.media.title.as_str()
            };
            let artist = if is_placeholder_title || live.media.artist.is_empty() {
                "Midnight Ensemble"
            } else {
                live.media.artist.as_str()
            };
            if let Some(tf_t) = make_resolved_tf(
                dw,
                custom_fonts,
                &sans_fams,
                14.5 * s,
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
                    D2D_RECT_F { left: ox + 102.0 * s, top: amp_top + 95.0 * s, right: ox + w - 22.0 * s, bottom: amp_top + 113.0 * s },
                    ink_soft,
                    sh_ref,
                    s,
                    true,
                );
            }
            if let Some(rects) = rainmeter_media_button_rects(RainmeterSkinId::VacuumTubeVuPlayer) {
                draw_transport_icons(rt, rects, ox, oy, s, live.media.is_playing || live.is_preview, live.hover_btn, ink, accent, sh_ref);
                // Subtle audiophile Shuffle & Repeat decorative flanking glyphs
                let cy_btn = oy + 204.0 * s;
                if let Some(sub_ic) = solid(rt, rgba_u8(186, 192, 202, alpha * 0.56)) {
                    let shx = ox + 105.0 * s;
                    rt.DrawLine(Vector2 { X: shx - 4.0 * s, Y: cy_btn - 2.6 * s }, Vector2 { X: shx + 4.0 * s, Y: cy_btn + 2.6 * s }, &sub_ic, 1.15 * s, round_stroke.as_ref());
                    rt.DrawLine(Vector2 { X: shx - 4.0 * s, Y: cy_btn + 2.6 * s }, Vector2 { X: shx + 4.0 * s, Y: cy_btn - 2.6 * s }, &sub_ic, 1.15 * s, round_stroke.as_ref());
                    let rpx = ox + 244.0 * s;
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: rpx - 4.5 * s, top: cy_btn - 3.0 * s, right: rpx + 4.5 * s, bottom: cy_btn + 3.0 * s },
                            radiusX: 2.2 * s,
                            radiusY: 2.2 * s,
                        },
                        &sub_ic,
                        1.1 * s,
                        None,
                    );
                }
            }
        }

        // =====================================================================
        // 3. SAPPHIRE COMPLICATIONS — Triple Anisotropic Brushed-Titanium Watch
        //    Dials with Sunburst Obsidian Face, 60 Ticks & Champagne Gold Arcs
        // =====================================================================
        RainmeterSkinId::SapphireComplicationRings => {
            let r_dial = 56.0 * s;
            let r_bmp = r_dial / 0.895; // aligns baked r_outer=0.895 exactly to r_dial with soft shadow margin
            let cy = oy + 64.0 * s;
            let temp_str = format!("{:.0}°C", live.weather_temp_c);
            let cpu_pct = if live.is_preview && live.cpu_pct < 1.0 { 14.0 } else { live.cpu_pct.clamp(0.0, 100.0) };
            let ram_pct = if live.is_preview && live.ram_pct < 1.0 { 38.0 } else { live.ram_pct.clamp(0.0, 100.0) };
            let cpu_str = format!("{:.0}%", cpu_pct);
            let ram_str = format!("{:.0}%", ram_pct);
            let dials: [(&str, &str, &str, f32, bool); 3] = [
                ("Weather", "", &temp_str, ((live.weather_temp_c + 10.0) / 50.0).clamp(0.15, 0.95), true),
                ("System", "CPU", &cpu_str, (cpu_pct / 100.0).clamp(0.06, 1.0), false),
                ("Memory", "RAM", &ram_str, (ram_pct / 100.0).clamp(0.06, 1.0), false),
            ];
            let dial_bmp = artisan_pbr::get_sapphire_dial_bitmap(rt, cfg.accent_rgb);

            for (i, &(caption, top_lbl, val_str, frac, is_sun)) in dials.iter().enumerate() {
                let cx = ox + 66.0 * s + (i as f32) * 138.0 * s;

                // 1. Per-pixel 3D PBR baked brushed-titanium stepped bezel, sunburst obsidian face,
                //    60 crisp graduation ticks & domed sapphire crystal glare
                if let Some(ref bmp) = dial_bmp {
                    let dst = D2D_RECT_F {
                        left: cx - r_bmp,
                        top: cy - r_bmp,
                        right: cx + r_bmp,
                        bottom: cy + r_bmp,
                    };
                    rt.DrawBitmap(
                        bmp,
                        Some(&dst),
                        alpha,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }

                // 2. Dynamic dial complication content (Champagne gold arc on CPU/RAM, crisp sun on Weather)
                if !is_sun {
                    let arc_r = r_dial - 9.2 * s;
                    // Subtle recessed dark circular progress track
                    if let Some(trk) = solid(rt, rgba_u8(12, 14, 18, alpha * 0.48)) {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: arc_r, radiusY: arc_r }, &trk, 3.8 * s, None);
                    }
                    // Soft warm champagne glow behind active progress sweep
                    if let Some(glow) = solid(rt, col_rgb(cfg.accent_rgb, alpha * 0.22)) {
                        draw_arc_segments(rt, cx, cy, arc_r, -FRAC_PI_2, frac * TAU, 36, &glow, 6.2 * s);
                    }
                    // Machined brushed champagne-gold progress arc
                    if let Some(arc_g) = create_linear_grad(
                        rt,
                        (cx - arc_r, cy - arc_r),
                        (cx + arc_r, cy + arc_r),
                        &[
                            D2D1_GRADIENT_STOP { position: 0.0, color: lerp_rgb(cfg.accent_rgb, 0xFFF2D6, 0.56, alpha) },
                            D2D1_GRADIENT_STOP { position: 0.55, color: col_rgb(cfg.accent_rgb, alpha) },
                            D2D1_GRADIENT_STOP { position: 1.0, color: lerp_rgb(cfg.accent_rgb, 0x7A5C36, 0.48, alpha) },
                        ],
                    ) {
                        draw_arc_segments(rt, cx, cy, arc_r, -FRAC_PI_2, frac * TAU, 36, &arc_g, 3.6 * s);
                    }
                    // Crisp inner highlight ridge along progress arc
                    if let Some(hi) = solid(rt, rgba_u8(255, 246, 224, alpha * 0.48)) {
                        draw_arc_segments(rt, cx, cy, arc_r - 1.0 * s, -FRAC_PI_2, frac * TAU, 36, &hi, 0.8 * s);
                    }
                } else {
                    // Ultra-clean Swiss minimalist solar line-art emblem in Weather dial
                    let sy = cy - 17.5 * s;
                    if let Some(sun_br) = solid(rt, lerp_rgb(cfg.color_rgb, 0xF5EBD8, 0.35, alpha * 0.94)) {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: sy }, radiusX: 6.2 * s, radiusY: 6.2 * s }, &sun_br, 1.35 * s, None);
                        for ray in 0..8usize {
                            let ra = (ray as f32 / 8.0) * TAU;
                            rt.DrawLine(
                                Vector2 { X: cx + ra.cos() * 9.0 * s, Y: sy + ra.sin() * 9.0 * s },
                                Vector2 { X: cx + ra.cos() * 13.0 * s, Y: sy + ra.sin() * 13.0 * s },
                                &sun_br,
                                1.15 * s,
                                round_stroke.as_ref(),
                            );
                        }
                    }
                }

                if !top_lbl.is_empty() {
                    if let Some(tf_tl) = make_resolved_tf(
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
                    21.5 * s,
                    DWRITE_FONT_WEIGHT_LIGHT,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ) {
                    draw_shadowed_text(
                        rt,
                        val_str,
                        &tf_val,
                        D2D_RECT_F {
                            left: cx - 42.0 * s,
                            top: if is_sun { cy - 1.0 * s } else { cy - 4.0 * s },
                            right: cx + 42.0 * s,
                            bottom: if is_sun { cy + 27.0 * s } else { cy + 24.0 * s },
                        },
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
                        D2D_RECT_F { left: cx - 52.0 * s, top: cy + r_dial + 6.5 * s, right: cx + 52.0 * s, bottom: cy + r_dial + 24.5 * s },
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
            let subsec_live = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_millis() as f32 / 1000.0)
                .unwrap_or(0.0);
            let sec_f = (if live.is_preview {
                (t.second as f32 + (live.anim_phase * 2.5) % 60.0) % 60.0
            } else {
                t.second as f32 + subsec_live
            }) / 60.0;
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
            let short_d: String = t.weekday_name.chars().take(3).collect::<String>().to_uppercase();
            let short_m: String = t.month_name.chars().take(3).collect::<String>().to_uppercase();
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
