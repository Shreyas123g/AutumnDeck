//! 4K UHD Procedural Scene & Diorama Bakers for AutumnDeck Live Wallpapers (`3840x2160`).
//!
//! Renders multi-plane artwork with ambient occlusion, cast cardstock/architectural shadows,
//! columnar basalt cliffs, Makoto Shinkai cumulus clouds & stone viaducts, Kyoto pagodas,
//! Ghibli oak treehouses, Art Deco noir spires, isometric rooms, pixel art & Swiss horology.

use std::f32::consts::{PI, TAU};
use std::ffi::c_void;

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_numerics::Vector2;

// ============================================================================
// Shared Direct2D & 4K Scaling Primitives
// ============================================================================

#[inline]
fn rgb_f(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

#[inline]
fn hash2(x: f32, y: f32) -> f32 {
    let s = (x * 127.1 + y * 311.7).sin() * 43758.5453;
    s - s.floor()
}

#[inline]
fn hd_dims(high_res: bool) -> (u32, u32) {
    if high_res {
        (3840, 2160)
    } else {
        (960, 540)
    }
}

unsafe fn make_tf(
    dw: &IDWriteFactory,
    fam: PCWSTR,
    sz: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    let tf = dw
        .CreateTextFormat(
            fam,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            sz,
            w!("en-US"),
        )
        .ok()?;
    let _ = tf.SetTextAlignment(align);
    let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
    Some(tf)
}

unsafe fn draw_txt(
    rt: &ID2D1RenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rc: D2D_RECT_F,
    color: D2D1_COLOR_F,
) {
    if let Ok(br) = rt.CreateSolidColorBrush(&color, None) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        rt.DrawText(
            &wide,
            tf,
            &rc,
            &br,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

unsafe fn fill_linear_rect(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    p0: (f32, f32),
    p1: (f32, f32),
    stops: &[D2D1_GRADIENT_STOP],
) {
    if let Ok(coll) = rt.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { X: p0.0, Y: p0.1 },
            endPoint: Vector2 { X: p1.0, Y: p1.1 },
        };
        if let Ok(br) = rt.CreateLinearGradientBrush(&props, None, &coll) {
            rt.FillRectangle(&rc, &br);
        }
    }
}

unsafe fn fill_radial_ellipse(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    stops: &[D2D1_GRADIENT_STOP],
) {
    if let Ok(coll) = rt.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
        let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: Vector2 { X: cx, Y: cy },
            gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
            radiusX: rx.max(1.0),
            radiusY: ry.max(1.0),
        };
        if let Ok(br) = rt.CreateRadialGradientBrush(&props, None, &coll) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: rx,
                    radiusY: ry,
                },
                &br,
            );
        }
    }
}

unsafe fn fill_poly(
    factory: &ID2D1Factory,
    rt: &ID2D1RenderTarget,
    pts: &[(f32, f32)],
    col: D2D1_COLOR_F,
) {
    if pts.len() < 3 {
        return;
    }
    if let (Ok(geo), Ok(br)) = (factory.CreatePathGeometry(), rt.CreateSolidColorBrush(&col, None)) {
        if let Ok(sink) = geo.Open() {
            sink.BeginFigure(Vector2 { X: pts[0].0, Y: pts[0].1 }, D2D1_FIGURE_BEGIN_FILLED);
            for &(x, y) in &pts[1..] {
                sink.AddLine(Vector2 { X: x, Y: y });
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_ok() {
                rt.FillGeometry(&geo, &br, None);
            }
        }
    }
}

unsafe fn stroke_poly(
    factory: &ID2D1Factory,
    rt: &ID2D1RenderTarget,
    pts: &[(f32, f32)],
    col: D2D1_COLOR_F,
    w: f32,
) {
    if pts.len() < 3 {
        return;
    }
    if let (Ok(geo), Ok(br)) = (factory.CreatePathGeometry(), rt.CreateSolidColorBrush(&col, None)) {
        if let Ok(sink) = geo.Open() {
            sink.BeginFigure(Vector2 { X: pts[0].0, Y: pts[0].1 }, D2D1_FIGURE_BEGIN_FILLED);
            for &(x, y) in &pts[1..] {
                sink.AddLine(Vector2 { X: x, Y: y });
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_ok() {
                rt.DrawGeometry(&geo, &br, w, None);
            }
        }
    }
}

unsafe fn fill_poly_shadowed(
    factory: &ID2D1Factory,
    rt: &ID2D1RenderTarget,
    pts: &[(f32, f32)],
    col: D2D1_COLOR_F,
    rim_col: D2D1_COLOR_F,
    shadow_dx: f32,
    shadow_dy: f32,
    s: f32,
) {
    for &(scale, alpha) in &[(1.7f32, 0.14f32), (1.1, 0.22), (0.55, 0.30)] {
        let shifted: Vec<(f32, f32)> = pts
            .iter()
            .map(|&(x, y)| (x + shadow_dx * scale * s, y + shadow_dy * scale * s))
            .collect();
        fill_poly(factory, rt, &shifted, D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: alpha });
    }
    fill_poly(factory, rt, pts, col);
    stroke_poly(factory, rt, pts, rim_col, (1.4 * s).max(1.0));
}

fn render_d2d_to_rgba<F>(w: u32, h: u32, draw: F) -> Result<Vec<u8>, String>
where
    F: FnOnce(&ID2D1Factory, &ID2D1RenderTarget, &IDWriteFactory, f32, f32),
{
    unsafe {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
            .map_err(|e| format!("D2D factory: {}", e))?;
        let dw: IDWriteFactory = DWriteCreateFactory(
            windows::Win32::Graphics::DirectWrite::DWRITE_FACTORY_TYPE_SHARED,
        )
        .map_err(|e| format!("DW factory: {}", e))?;
        let hdc = CreateCompatibleDC(None);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| format!("CreateDIBSection: {}", e))?;
        let old = SelectObject(hdc, hbmp.into());
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            ..Default::default()
        };
        let dc_rt: ID2D1DCRenderTarget = d2d
            .CreateDCRenderTarget(&props)
            .map_err(|e| format!("CreateDCRenderTarget: {}", e))?;
        let rc = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        dc_rt.BindDC(hdc, &rc).map_err(|e| format!("BindDC: {}", e))?;
        let rt: ID2D1RenderTarget = dc_rt.cast().map_err(|e| format!("cast rt: {}", e))?;
        rt.BeginDraw();
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        draw(&d2d, &rt, &dw, w as f32, h as f32);
        let _ = rt.EndDraw(None, None);

        let len = (w as usize) * (h as usize) * 4;
        let bgra = std::slice::from_raw_parts(bits as *const u8, len);
        let mut rgba = vec![0u8; len];
        for i in (0..len).step_by(4) {
            let b = bgra[i];
            let g = bgra[i + 1];
            let r = bgra[i + 2];
            let a = bgra[i + 3];
            if a == 255 || a == 0 {
                rgba[i] = r;
                rgba[i + 1] = g;
                rgba[i + 2] = b;
                rgba[i + 3] = a;
            } else {
                let inv = 255.0 / (a as f32);
                rgba[i] = ((r as f32) * inv).min(255.0) as u8;
                rgba[i + 1] = ((g as f32) * inv).min(255.0) as u8;
                rgba[i + 2] = ((b as f32) * inv).min(255.0) as u8;
                rgba[i + 3] = a;
            }
        }
        SelectObject(hdc, old);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc);
        Ok(rgba)
    }
}

/// Fast integer-hashed tactile grain (~3ms at 4K UHD `3840x2160`!).
fn add_tactile_paper_grain(rgba: &mut [u8], w: u32, h: u32, strength: f32) {
    let s_i = (strength * 2.0) as i32;
    if s_i <= 0 {
        return;
    }
    for y in 0..h {
        let yh = y.wrapping_mul(668265263);
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if rgba[i + 3] == 0 {
                continue;
            }
            let mut n = x.wrapping_mul(374761393) ^ yh;
            n = (n ^ (n >> 13)).wrapping_mul(1274126177);
            let delta = (((n >> 24) as i32) - 128) * s_i / 256;
            rgba[i] = (rgba[i] as i32 + delta).clamp(0, 255) as u8;
            rgba[i + 1] = (rgba[i + 1] as i32 + delta).clamp(0, 255) as u8;
            rgba[i + 2] = (rgba[i + 2] as i32 + delta).clamp(0, 255) as u8;
        }
    }
}

// ============================================================================
// 0A. AURORA CLIFFSIDE BEACON — 100% Original 4K Nordic Basalt & Brass Diorama!
//     (Left hexagonal basalt sea-cliff, keeper's stone cottage, octagonal dark-slate
//      & brass Art-Deco Fresnel tower at (0.245, 0.295), tall ship & Atlantic swells)
// ============================================================================
pub fn bake_aurora_cliffside_lighthouse_hd(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = hd_dims(high_res);

    // Pass 1: Deep Arctic Night Sky + Crisp Starfield (`y < 0.67` sky, smooth twilight sea base below)
    let mut art = render_d2d_to_rgba(w, h, |_d2d, rt, _dw, wf, hf| unsafe {
        let s = hf / 720.0;
        fill_linear_rect(
            rt,
            D2D_RECT_F { left: 0.0, top: 0.0, right: wf, bottom: hf },
            (0.0, 0.0),
            (0.0, hf),
            &[
                D2D1_GRADIENT_STOP { position: 0.00, color: rgb_f(0x030812, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.34, color: rgb_f(0x071426, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.66, color: rgb_f(0x0F2B40, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.67, color: rgb_f(0x061624, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgb_f(0x030A14, 1.0) },
            ],
        );

        // Pinpoint multi-magnitude Arctic stars across upper celestial dome
        for si in 0..260 {
            let fi = si as f32;
            let sx = hash2(fi * 1.31, 4.7) * wf;
            let sy = hash2(fi * 2.17, 8.3) * hf * 0.58;
            let mag = hash2(fi, 1.9);
            let sr = (0.42 + mag.powi(3) * 1.15) * s;
            let col = if (si % 5) == 0 { 0xFFD9B0 } else if (si % 3) == 0 { 0xCBE2FF } else { 0xF2F7FF };
            if let Ok(st_br) = rt.CreateSolidColorBrush(&rgb_f(col, 0.55 + mag * 0.42), None) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: sr, radiusY: sr }, &st_br);
            }
        }
    })?;

    // Pass 2: Crisp Transparent-Background Foreground Architectural & Coastal Silhouette (`fg_alpha` -> pixel-exact aurora occlusion!)
    let fg = render_d2d_to_rgba(w, h, |d2d, rt, _dw, wf, hf| unsafe {
        let s = hf / 720.0;
        let sea_line = hf * 0.668;

        // Distant layered Nordic fjord mountain range (128 smooth FBM-modulated ridge samples, ZERO harsh wireframe outlines!)
        let mut far_fjord = Vec::with_capacity(132);
        far_fjord.push((0.0, sea_line + 14.0 * s));
        for i in 0..=128 {
            let f = i as f32 / 128.0;
            let ridge = 0.082 * (f * PI * 2.3 + 0.5).sin().abs()
                + 0.042 * (f * PI * 5.7 + 1.4).sin().abs()
                + 0.014 * (f * PI * 13.0).cos().abs();
            let y = sea_line - hf * (0.018 + ridge);
            far_fjord.push((f * wf, y));
        }
        far_fjord.push((wf, sea_line + 14.0 * s));
        fill_poly(d2d, rt, &far_fjord, rgb_f(0x091726, 0.96));

        // Subtle mist-washed mid-fjord spur on far right (`x ∈ 0.64..1.0`)
        let mut mid_spur = Vec::with_capacity(68);
        mid_spur.push((wf * 0.62, sea_line + 10.0 * s));
        for i in 0..=64 {
            let f = i as f32 / 64.0;
            let u = 0.62 + f * 0.38;
            let env = (f * PI).sin().powf(0.75);
            let crag = 0.055 * env + 0.016 * (f * 19.0).sin().abs() * env;
            mid_spur.push((u * wf, sea_line - hf * crag));
        }
        mid_spur.push((wf, sea_line + 10.0 * s));
        fill_poly(d2d, rt, &mid_spur, rgb_f(0x06101B, 0.98));

        // Iconic Sculpted Basalt Sea-Stack Needles rising cleanly from the right fjord bay (`x ∈ 0.58..0.88`)
        for &(sx0, sw, sh, col) in &[
            (0.595f32, 0.032f32, 0.145f32, 0x07131Fu32),
            (0.625, 0.022, 0.195, 0x060F1A),
            (0.815, 0.036, 0.125, 0x07131E),
            (0.848, 0.021, 0.165, 0x050D17),
        ] {
            let bx = wf * sx0;
            let bw = wf * sw;
            let top_y = sea_line - hf * sh;
            let stack = [
                (bx - 2.0 * s, sea_line + 8.0 * s),
                (bx + bw * 0.14, top_y + hf * 0.045),
                (bx + bw * 0.34, top_y + hf * 0.015),
                (bx + bw * 0.50, top_y),
                (bx + bw * 0.68, top_y + hf * 0.022),
                (bx + bw * 0.88, top_y + hf * 0.055),
                (bx + bw + 2.0 * s, sea_line + 8.0 * s),
            ];
            fill_poly(d2d, rt, &stack, rgb_f(col, 1.0));
        }

        // Graceful Soaring Artic Tern / Gull Wing Silhouettes (swept organic gull profiles, NO thick V strokes!)
        for &(bx, by, bsz) in &[
            (0.41f32, 0.24f32, 0.85f32),
            (0.47, 0.18, 0.62),
            (0.54, 0.26, 0.70),
            (0.75, 0.21, 0.58),
            (0.66, 0.30, 0.50),
        ] {
            let gx = wf * bx;
            let gy = hf * by;
            let sp = 14.0 * bsz * s;
            let dp = 4.2 * bsz * s;
            let gull = [
                (gx - sp, gy - dp * 0.9),
                (gx - sp * 0.48, gy - dp * 1.45),
                (gx - sp * 0.12, gy - dp * 0.30),
                (gx, gy + dp * 0.25),
                (gx + sp * 0.14, gy - dp * 0.35),
                (gx + sp * 0.52, gy - dp * 1.60),
                (gx + sp, gy - dp * 1.05),
                (gx + sp * 0.45, gy - dp * 0.95),
                (gx, gy + dp * 0.72),
                (gx - sp * 0.42, gy - dp * 0.85),
            ];
            fill_poly(d2d, rt, &gull, rgb_f(0xB8D6EA, 0.82));
        }

        // Three-Masted Square-Rigged Tall Ship anchored in the eastern fjord (`x = 0.718, y = 0.660`)
        let shx = wf * 0.718;
        let shy = sea_line - 2.0 * s;
        let hull = [
            (shx - 40.0 * s, shy - 4.0 * s),
            (shx + 44.0 * s, shy - 6.0 * s),
            (shx + 32.0 * s, shy + 8.0 * s),
            (shx - 30.0 * s, shy + 8.0 * s),
        ];
        fill_poly(d2d, rt, &hull, rgb_f(0x050C15, 1.0));
        if let Ok(mast) = rt.CreateSolidColorBrush(&rgb_f(0x07111D, 1.0), None) {
            rt.DrawLine(Vector2 { X: shx + 40.0 * s, Y: shy - 5.0 * s }, Vector2 { X: shx + 56.0 * s, Y: shy - 11.0 * s }, &mast, 1.6 * s, None);
            for &(mx, mh) in &[(-17.0f32, 42.0f32), (2.0, 52.0), (20.0, 38.0)] {
                let px = shx + mx * s;
                rt.DrawLine(Vector2 { X: px, Y: shy }, Vector2 { X: px, Y: shy - mh * s }, &mast, 1.8 * s, None);
                fill_poly(d2d, rt, &[
                    (px - 10.0 * s, shy - mh * 0.82 * s),
                    (px + 9.0 * s, shy - mh * 0.80 * s),
                    (px + 12.0 * s, shy - mh * 0.48 * s),
                    (px - 8.0 * s, shy - mh * 0.46 * s),
                ], rgb_f(0x132739, 0.94));
                fill_poly(d2d, rt, &[
                    (px - 12.0 * s, shy - mh * 0.42 * s),
                    (px + 11.0 * s, shy - mh * 0.40 * s),
                    (px + 14.0 * s, shy - mh * 0.14 * s),
                    (px - 10.0 * s, shy - mh * 0.12 * s),
                ], rgb_f(0x102132, 0.96));
            }
        }
        fill_radial_ellipse(rt, shx - 12.0 * s, shy - 1.5 * s, 7.0 * s, 5.0 * s, &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFD07A, 0.92) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xFF9838, 0.0) },
        ]);

        // 2. Sculpted Multi-Faceted Basalt Headland Promontory (`x ∈ 0.0..0.41`, organic beveled cliff planes!)
        let cliff_base = [
            (0.0, hf * 0.78),
            (0.0, hf * 0.545),
            (wf * 0.055, hf * 0.532),
            (wf * 0.115, hf * 0.542),
            (wf * 0.165, hf * 0.538),
            (wf * 0.205, hf * 0.518),
            (wf * 0.285, hf * 0.518),
            (wf * 0.315, hf * 0.562),
            (wf * 0.348, hf * 0.618),
            (wf * 0.382, hf * 0.688),
            (wf * 0.412, hf * 0.745),
            (wf * 0.388, hf * 0.782),
        ];
        fill_poly(d2d, rt, &cliff_base, rgb_f(0x0B1521, 1.0));
        // Secondary lit western cliff shelf & rocky crag facets (depth without rigid bars!)
        for &(x0, x1, top_f, col_f) in &[
            (0.00f32, 0.14f32, 0.57f32, 0x101E2Eu32),
            (0.11, 0.25, 0.55, 0x0E1A28),
            (0.22, 0.33, 0.53, 0x142436),
            (0.28, 0.39, 0.62, 0x08101A),
        ] {
            let crag = [
                (wf * x0, hf * 0.76),
                (wf * (x0 + (x1 - x0) * 0.2), hf * (top_f + 0.02)),
                (wf * (x0 + (x1 - x0) * 0.62), hf * top_f),
                (wf * x1, hf * 0.76),
            ];
            fill_poly(d2d, rt, &crag, rgb_f(col_f, 0.92));
        }

        // Keeper's Nordic Stone Cottage (`x ∈ 0.082..0.190`)
        let cx0 = wf * 0.082;
        let cy0 = hf * 0.464;
        let cw_k = wf * 0.106;
        let ch_k = hf * 0.082;
        if let Ok(wall) = rt.CreateSolidColorBrush(&rgb_f(0x162232, 1.0), None) {
            rt.FillRectangle(&D2D_RECT_F { left: cx0, top: cy0, right: cx0 + cw_k, bottom: cy0 + ch_k }, &wall);
        }
        if let Ok(chim) = rt.CreateSolidColorBrush(&rgb_f(0x1B293B, 1.0), None) {
            rt.FillRectangle(&D2D_RECT_F { left: cx0 + cw_k * 0.16, top: cy0 - ch_k * 0.62, right: cx0 + cw_k * 0.30, bottom: cy0 }, &chim);
        }
        let k_roof = [
            (cx0 - 10.0 * s, cy0 + 4.0 * s),
            (cx0 + cw_k * 0.5, cy0 - ch_k * 0.56),
            (cx0 + cw_k + 10.0 * s, cy0 + 4.0 * s),
        ];
        fill_poly(d2d, rt, &k_roof, rgb_f(0x0E1826, 1.0));
        if let Ok(rim) = rt.CreateSolidColorBrush(&rgb_f(0x76B8AA, 0.28), None) {
            rt.DrawLine(Vector2 { X: cx0 + cw_k * 0.5, Y: cy0 - ch_k * 0.56 }, Vector2 { X: cx0 + cw_k + 10.0 * s, Y: cy0 + 4.0 * s }, &rim, 1.6 * s, None);
        }
        for &wx_off in &[0.24f32, 0.62] {
            let wx = cx0 + cw_k * wx_off;
            let wy = cy0 + ch_k * 0.45;
            fill_radial_ellipse(rt, wx, wy, 20.0 * s, 18.0 * s, &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFD278, 0.46) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xFF8828, 0.0) },
            ]);
            if let Ok(wbr) = rt.CreateSolidColorBrush(&rgb_f(0xFFEAA6, 0.98), None) {
                rt.FillRectangle(&D2D_RECT_F { left: wx - 8.5 * s, top: wy - 10.5 * s, right: wx + 8.5 * s, bottom: wy + 10.5 * s }, &wbr);
            }
        }

        // 3. Sleek Octagonal Obsidian & Brushed-Brass Art-Deco Fresnel Lighthouse (`x = 0.245`)
        let lx = wf * 0.245;
        let l_bot = hf * 0.532;
        let l_top = hf * 0.334;
        let w_bot = wf * 0.032;
        let w_top = wf * 0.020;
        fill_poly(d2d, rt, &[
            (lx - w_bot, l_bot), (lx - w_top, l_top), (lx + w_top, l_top), (lx + w_bot, l_bot),
        ], rgb_f(0x142030, 1.0));
        fill_poly(d2d, rt, &[
            (lx - w_bot, l_bot), (lx - w_top, l_top), (lx - w_top * 0.25, l_top), (lx - w_bot * 0.25, l_bot),
        ], rgb_f(0x22344A, 1.0));
        fill_poly(d2d, rt, &[
            (lx + w_bot * 0.28, l_bot), (lx + w_top * 0.28, l_top), (lx + w_top, l_top), (lx + w_bot, l_bot),
        ], rgb_f(0x09101B, 1.0));

        if let (Ok(brass), Ok(win_slit)) = (
            rt.CreateSolidColorBrush(&rgb_f(0xCFA058, 0.85), None),
            rt.CreateSolidColorBrush(&rgb_f(0xFFE49E, 0.94), None),
        ) {
            for bi in 0..4 {
                let f = bi as f32 / 3.0;
                let by = l_top + f * (l_bot - l_top);
                let bw = w_top + f * (w_bot - w_top) + 2.0 * s;
                rt.DrawLine(Vector2 { X: lx - bw, Y: by }, Vector2 { X: lx + bw, Y: by }, &brass, 2.2 * s, None);
                if bi < 3 {
                    let wy = by + (l_bot - l_top) * 0.14;
                    rt.FillRectangle(&D2D_RECT_F { left: lx - 2.4 * s, top: wy, right: lx + 2.4 * s, bottom: wy + 13.0 * s }, &win_slit);
                }
            }
            let gal_w = w_top * 1.46;
            rt.FillRectangle(&D2D_RECT_F { left: lx - gal_w, top: l_top - 5.5 * s, right: lx + gal_w, bottom: l_top + 2.5 * s }, &brass);
            rt.DrawLine(Vector2 { X: lx - gal_w, Y: l_top - 14.0 * s }, Vector2 { X: lx + gal_w, Y: l_top - 14.0 * s }, &brass, 1.6 * s, None);
            for ri in 0..=8 {
                let rx = lx - gal_w + (ri as f32 / 8.0) * gal_w * 2.0;
                rt.DrawLine(Vector2 { X: rx, Y: l_top - 14.0 * s }, Vector2 { X: rx, Y: l_top - 5.5 * s }, &brass, 1.1 * s, None);
            }
        }

        // Crisp Crystal Fresnel Lantern Window (`center = (0.245, 0.295)` — beam halo rendered purely in HLSL for ZERO box clip!)
        let lan_top = hf * 0.258;
        let lan_bot = l_top - 5.5 * s;
        let lan_w = w_top * 1.06;
        if let Ok(lan_glass) = rt.CreateSolidColorBrush(&rgb_f(0xFFF6D6, 0.98), None) {
            rt.FillRectangle(&D2D_RECT_F { left: lx - lan_w, top: lan_top, right: lx + lan_w, bottom: lan_bot }, &lan_glass);
        }
        if let Ok(cage) = rt.CreateSolidColorBrush(&rgb_f(0x7C5422, 0.92), None) {
            for k in -2..=2 {
                let kx = lx + (k as f32) * (lan_w * 0.45);
                rt.DrawLine(Vector2 { X: kx, Y: lan_top }, Vector2 { X: kx, Y: lan_bot }, &cage, 1.5 * s, None);
            }
            rt.DrawLine(Vector2 { X: lx - lan_w, Y: (lan_top + lan_bot) * 0.5 }, Vector2 { X: lx + lan_w, Y: (lan_top + lan_bot) * 0.5 }, &cage, 1.8 * s, None);
        }
        let cupola = [
            (lx - lan_w * 1.24, lan_top + 2.0 * s),
            (lx - lan_w * 0.84, lan_top - 15.0 * s),
            (lx, lan_top - 26.0 * s),
            (lx + lan_w * 0.84, lan_top - 15.0 * s),
            (lx + lan_w * 1.24, lan_top + 2.0 * s),
        ];
        fill_poly(d2d, rt, &cupola, rgb_f(0x162E34, 1.0));
        if let Ok(fin) = rt.CreateSolidColorBrush(&rgb_f(0xE8BC6E, 1.0), None) {
            rt.DrawLine(Vector2 { X: lx, Y: lan_top - 26.0 * s }, Vector2 { X: lx, Y: lan_top - 45.0 * s }, &fin, 2.1 * s, None);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: lx, Y: lan_top - 30.0 * s }, radiusX: 3.8 * s, radiusY: 3.8 * s }, &fin);
        }
    })?;

    // Soften lantern core slightly onto fg alpha for crisp blending, then composite fg cleanly onto sky `art`
    for i in (0..art.len()).step_by(4) {
        let fa = (fg[i + 3] as f32) / 255.0;
        if fa > 0.0 {
            let inv = 1.0 - fa;
            art[i] = ((art[i] as f32) * inv + (fg[i] as f32) * fa).clamp(0.0, 255.0) as u8;
            art[i + 1] = ((art[i + 1] as f32) * inv + (fg[i + 1] as f32) * fa).clamp(0.0, 255.0) as u8;
            art[i + 2] = ((art[i + 2] as f32) * inv + (fg[i + 2] as f32) * fa).clamp(0.0, 255.0) as u8;
        }
    }
    add_tactile_paper_grain(&mut art, w, h, 2.2);

    // Mask (`640x360`):
    // R = depth, G = cottage/lantern glow, B = EXACT pixel-accurate sky openness `(1 - fg_alpha)`, A = sea area below `0.668`
    let (mw, mh) = (640u32, 360u32);
    let mut mask = vec![0u8; (mw * mh * 4) as usize];
    for py in 0..mh {
        let v = (py as f32 + 0.5) / mh as f32;
        for px in 0..mw {
            let u = (px as f32 + 0.5) / mw as f32;
            let i = ((py * mw + px) * 4) as usize;
            let ax = ((px * w) / mw).min(w - 1);
            let ay = ((py * h) / mh).min(h - 1);
            let ai = ((ay * w + ax) * 4) as usize;
            let fg_a = (fg[ai + 3] as f32) / 255.0;

            let in_sea = if v > 0.668 && (fg_a < 0.5 || v > 0.76) {
                ((v - 0.668) / 0.332).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let is_cliff = u < 0.42 && v > 0.51 && fg_a > 0.4;
            let is_tower = u < 0.30 && fg_a > 0.4;
            let depth = if v > 0.78 {
                0.92
            } else if in_sea > 0.05 {
                0.55 + in_sea * 0.36
            } else if is_cliff || is_tower {
                0.68
            } else if fg_a > 0.4 {
                0.34
            } else {
                0.10
            };
            let d_lan = (((u - 0.245) * 1.77).powi(2) + (v - 0.295).powi(2)).sqrt();
            let d_cot = (((u - 0.135) * 1.77).powi(2) + (v - 0.50).powi(2)).sqrt();
            let glow = ((-d_lan * d_lan * 150.0).exp() + (-d_cot * d_cot * 210.0).exp() * 0.68).clamp(0.0, 1.0);

            // Pixel-exact aurora sky openness: smoothly occluded by every mountain peak, lighthouse wall, roof, sail & gull!
            let sky_open = if v < 0.665 {
                ((1.0 - fg_a) * (1.0 - v / 0.665).clamp(0.0, 1.0).powf(0.45)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            mask[i] = (depth * 255.0) as u8;
            mask[i + 1] = (glow * 255.0) as u8;
            mask[i + 2] = (sky_open * 255.0) as u8;
            mask[i + 3] = (in_sea * 255.0) as u8;
        }
    }
    Ok((art, w, h, mask, mw, mh))
}

// ============================================================================
// 0B. SUNSET SEA VIADUCT — 4K Fuji Peninsula & Arched Masonry Sea Viaduct
//     (Volumetric Shinkai cumulus clouds & 3D waves rendered in 4K/8K HLSL!)
// ============================================================================
pub fn bake_sunset_sea_train_hd(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = hd_dims(high_res);

    let art = render_d2d_to_rgba(w, h, |d2d, rt, _dw, wf, hf| unsafe {
        let s = hf / 720.0;
        let horizon = hf * 0.635;

        // 1. Theatrical Makoto Shinkai Golden-Hour Sky Gradient (`deep cobalt -> amethyst -> coral -> molten amber`)
        fill_linear_rect(
            rt,
            D2D_RECT_F { left: 0.0, top: 0.0, right: wf, bottom: hf },
            (0.0, 0.0),
            (0.0, horizon),
            &[
                D2D1_GRADIENT_STOP { position: 0.00, color: rgb_f(0x091334, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.30, color: rgb_f(0x212B5C, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.58, color: rgb_f(0x76375A, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.82, color: rgb_f(0xE0744C, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgb_f(0xFFCE78, 1.0) },
            ],
        );

        // Pinpoint evening stars & Venus in upper cobalt sky
        for si in 0..120 {
            let fi = si as f32;
            let sx = hash2(fi * 1.7, 3.1) * wf;
            let sy = hash2(fi * 2.3, 7.9) * hf * 0.28;
            let sr = (0.45 + hash2(fi, 5.3).powi(2) * 0.85) * s;
            if let Ok(st_br) = rt.CreateSolidColorBrush(&rgb_f(0xFFF6EA, 0.60 + hash2(fi, 2.9) * 0.35), None) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: sr, radiusY: sr }, &st_br);
            }
        }

        // Setting Solar Disc at `(x = 0.58, y = 0.555)` + Soft Atmospheric Halo
        let sun_x = wf * 0.58;
        let sun_y = hf * 0.555;
        fill_radial_ellipse(rt, sun_x, sun_y, wf * 0.30, hf * 0.28, &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFFAE4, 0.78) },
            D2D1_GRADIENT_STOP { position: 0.30, color: rgb_f(0xFFAE52, 0.36) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xE85A48, 0.0) },
        ]);
        if let Ok(sun_core) = rt.CreateSolidColorBrush(&rgb_f(0xFFFDF2, 0.96), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sun_x, Y: sun_y }, radiusX: 34.0 * s, radiusY: 34.0 * s }, &sun_core);
        }

        // 2. Distant Mount Fuji Cone with Sunlit Snow-Cap Summit + Enoshima / Kamakura Peninsula!
        let fuji = [
            (wf * 0.03, horizon),
            (wf * 0.115, hf * 0.515),
            (wf * 0.146, hf * 0.442),
            (wf * 0.168, hf * 0.442),
            (wf * 0.200, hf * 0.515),
            (wf * 0.29, horizon),
        ];
        fill_poly(d2d, rt, &fuji, rgb_f(0x463254, 0.85));
        let fuji_snow = [
            (wf * 0.130, hf * 0.478),
            (wf * 0.146, hf * 0.442),
            (wf * 0.168, hf * 0.442),
            (wf * 0.184, hf * 0.476),
            (wf * 0.171, hf * 0.468),
            (wf * 0.157, hf * 0.482),
            (wf * 0.143, hf * 0.468),
        ];
        fill_poly(d2d, rt, &fuji_snow, rgb_f(0xF8D6C2, 0.86));

        let peninsula = [
            (0.0, horizon),
            (0.0, hf * 0.545),
            (wf * 0.09, hf * 0.535),
            (wf * 0.18, hf * 0.568),
            (wf * 0.28, hf * 0.585),
            (wf * 0.34, hf * 0.565), // Enoshima island hill
            (wf * 0.38, hf * 0.592),
            (wf * 0.44, horizon),
        ];
        fill_poly(d2d, rt, &peninsula, rgb_f(0x281D38, 0.96));
        if let Ok(tw_br) = rt.CreateSolidColorBrush(&rgb_f(0x281D38, 0.95), None) {
            rt.DrawLine(Vector2 { X: wf * 0.34, Y: hf * 0.565 }, Vector2 { X: wf * 0.34, Y: hf * 0.532 }, &tw_br, 2.0 * s, None);
        }
        if let Ok(lt_br) = rt.CreateSolidColorBrush(&rgb_f(0xFFD27A, 0.88), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: wf * 0.34, Y: hf * 0.531 }, radiusX: 2.2 * s, radiusY: 2.2 * s }, &lt_br);
            for li in 0..24 {
                let lx = wf * (0.02 + li as f32 * 0.016);
                let ly = horizon - (2.5 + hash2(li as f32, 4.1) * 6.0) * s;
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: lx, Y: ly }, radiusX: 1.5 * s, radiusY: 1.5 * s }, &lt_br);
            }
        }

        // Base sunset sea gradient under horizon (overlaid with dynamic Shinkai volumetric reflections in HLSL!)
        fill_linear_rect(
            rt,
            D2D_RECT_F { left: 0.0, top: horizon, right: wf, bottom: hf },
            (0.0, horizon),
            (0.0, hf),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xCE7648, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.38, color: rgb_f(0x4E2C4C, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x0D1530, 1.0) },
            ],
        );

        // 3. Weathered Stone-Arch Coastal Sea Viaduct (`y ∈ 0.604..0.676`, 18 curved semicircular arches!)
        let deck_top = hf * 0.604;
        let pier_bot = hf * 0.676;
        if let (Ok(stone_dark), Ok(stone_rim), Ok(rail_br)) = (
            rt.CreateSolidColorBrush(&rgb_f(0x1B1528, 1.0), None),
            rt.CreateSolidColorBrush(&rgb_f(0xF5A462, 0.32), None),
            rt.CreateSolidColorBrush(&rgb_f(0x362946, 0.90), None),
        ) {
            rt.FillRectangle(&D2D_RECT_F { left: 0.0, top: deck_top, right: wf, bottom: deck_top + 11.5 * s }, &stone_dark);
            rt.DrawLine(Vector2 { X: 0.0, Y: deck_top }, Vector2 { X: wf, Y: deck_top }, &stone_rim, 1.2 * s, None);

            let n_arches = 18;
            let span_w = wf / (n_arches as f32);
            for ai in 0..=n_arches {
                let px = ai as f32 * span_w;
                let pw = span_w * 0.22;
                let pier = [
                    (px - pw * 0.5, deck_top + 9.0 * s),
                    (px + pw * 0.5, deck_top + 9.0 * s),
                    (px + pw * 0.66, pier_bot),
                    (px - pw * 0.66, pier_bot),
                ];
                fill_poly(d2d, rt, &pier, rgb_f(0x171222, 1.0));
                // Smooth 10-point curved arch spandrel haunches
                let mut sp_l = Vec::with_capacity(10);
                sp_l.push((px - span_w * 0.5, deck_top + 10.5 * s));
                sp_l.push((px, deck_top + 10.5 * s));
                sp_l.push((px - pw * 0.45, deck_top + 30.0 * s));
                let arch_r = span_w * 0.38;
                for k in 1..=6 {
                    let th = (k as f32 / 6.0) * (PI * 0.5);
                    let ax = px - span_w * 0.5 + (1.0 - th.cos()) * arch_r;
                    let ay = deck_top + 11.5 * s + (1.0 - th.sin()) * 17.5 * s;
                    sp_l.push((ax, ay));
                }
                fill_poly(d2d, rt, &sp_l, rgb_f(0x1B1528, 1.0));

                let mut sp_r = Vec::with_capacity(10);
                sp_r.push((px, deck_top + 10.5 * s));
                sp_r.push((px + span_w * 0.5, deck_top + 10.5 * s));
                for k in 1..=6 {
                    let th = (k as f32 / 6.0) * (PI * 0.5);
                    let ax = px + span_w * 0.5 - (1.0 - th.cos()) * arch_r;
                    let ay = deck_top + 11.5 * s + (1.0 - th.sin()) * 17.5 * s;
                    sp_r.push((ax, ay));
                }
                sp_r.push((px + pw * 0.45, deck_top + 30.0 * s));
                fill_poly(d2d, rt, &sp_r, rgb_f(0x1B1528, 1.0));
            }

            rt.DrawLine(Vector2 { X: 0.0, Y: deck_top - 5.5 * s }, Vector2 { X: wf, Y: deck_top - 5.5 * s }, &rail_br, 1.1 * s, None);
            for pi in 0..72 {
                let rx = (pi as f32 / 72.0) * wf;
                rt.DrawLine(Vector2 { X: rx, Y: deck_top - 5.5 * s }, Vector2 { X: rx, Y: deck_top }, &rail_br, 0.9 * s, None);
            }
        }
    })?;

    // Mask (`640x360`): R = viaduct solid occlusion, G = sea, B = open sky (occluded by Fuji/Enoshima/viaduct!)
    let (mw, mh) = (640u32, 360u32);
    let mut mask = vec![0u8; (mw * mh * 4) as usize];
    for py in 0..mh {
        let v = (py as f32 + 0.5) / mh as f32;
        for px in 0..mw {
            let u = (px as f32 + 0.5) / mw as f32;
            let i = ((py * mw + px) * 4) as usize;
            let ax = ((px * w) / mw).min(w - 1);
            let ay = ((py * h) / mh).min(h - 1);
            let ai = ((ay * w + ax) * 4) as usize;
            let is_viaduct = v >= 0.598 && v <= 0.680 && art[ai] < 54 && art[ai + 1] < 44;
            // Exact silhouette occlusion for Mt. Fuji & Enoshima coastal headland so clouds stay behind mountains!
            let fuji_top = if u > 0.03 && u < 0.146 {
                0.635 - (u - 0.03) / (0.146 - 0.03) * (0.635 - 0.442)
            } else if u >= 0.146 && u <= 0.168 {
                0.442
            } else if u > 0.168 && u < 0.29 {
                0.442 + (u - 0.168) / (0.29 - 0.168) * (0.635 - 0.442)
            } else {
                1.0
            };
            let pen_top = if u < 0.44 { 0.535 + (u / 0.44) * 0.09 } else { 1.0 };
            let mtn_top = fuji_top.min(pen_top).min(0.604);
            let sky_open = ((mtn_top - v) / 0.014).clamp(0.0, 1.0);
            mask[i] = if is_viaduct { 255 } else { 0 };
            mask[i + 1] = if v > 0.635 && !is_viaduct { 255 } else { 0 };
            mask[i + 2] = (sky_open * 255.0) as u8;
            mask[i + 3] = 255;
        }
    }
    Ok((art, w, h, mask, mw, mh))
}

// ============================================================================
// 1. KYOTO LANTERN SHADOWBOX (4K UHD Backlit Paper-Cut Lightbox)
// ============================================================================
pub fn bake_kyoto_shadowbox_hd(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = hd_dims(high_res);

    let mut art = render_d2d_to_rgba(w, h, |d2d, rt, _dw, wf, hf| unsafe {
        let s = hf / 720.0;
        fill_linear_rect(
            rt,
            D2D_RECT_F { left: 0.0, top: 0.0, right: wf, bottom: hf },
            (0.0, 0.0),
            (0.0, hf),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x11152A, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.34, color: rgb_f(0x3B233C, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.62, color: rgb_f(0xA64844, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.84, color: rgb_f(0xE8955C, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x1C1220, 1.0) },
            ],
        );

        let mx = wf * 0.44;
        let my = hf * 0.32;
        fill_radial_ellipse(rt, mx, my, hf * 0.28, hf * 0.28, &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFF6DF, 0.45) },
            D2D1_GRADIENT_STOP { position: 0.55, color: rgb_f(0xF5A86E, 0.22) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xF5A86E, 0.0) },
        ]);
        fill_radial_ellipse(rt, mx, my, hf * 0.135, hf * 0.135, &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFFBF0, 1.0) },
            D2D1_GRADIENT_STOP { position: 0.85, color: rgb_f(0xF8D6A4, 0.96) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xE49B68, 0.0) },
        ]);

        let cloud_a = [
            (wf * 0.18, hf * 0.26), (wf * 0.28, hf * 0.22), (wf * 0.38, hf * 0.25),
            (wf * 0.49, hf * 0.21), (wf * 0.58, hf * 0.26), (wf * 0.54, hf * 0.30),
            (wf * 0.22, hf * 0.30),
        ];
        fill_poly_shadowed(d2d, rt, &cloud_a, rgb_f(0x2F1E34, 0.92), rgb_f(0xF6BE8A, 0.55), 0.0, 5.0, s);

        let mut hill1 = vec![(0.0, hf)];
        for i in 0..=24 {
            let f = i as f32 / 24.0;
            let y = hf * (0.60 - 0.09 * (f * PI * 2.1 + 0.4).sin() - 0.05 * (f * PI * 4.7).cos());
            hill1.push((f * wf, y));
        }
        hill1.push((wf, hf));
        fill_poly_shadowed(d2d, rt, &hill1, rgb_f(0x3D2234, 1.0), rgb_f(0xF0A070, 0.45), 0.0, -5.0, s);

        let mut hill2 = vec![(0.0, hf)];
        for i in 0..=28 {
            let f = i as f32 / 28.0;
            let y = hf * (0.69 - 0.055 * (f * PI * 3.0 + 1.1).sin() - 0.025 * (f * PI * 9.0).sin().abs());
            hill2.push((f * wf, y));
        }
        hill2.push((wf, hf));
        fill_poly_shadowed(d2d, rt, &hill2, rgb_f(0x261729, 1.0), rgb_f(0xDF845C, 0.40), 0.0, -6.0, s);

        let pcx = wf * 0.63;
        if let Ok(sp) = rt.CreateSolidColorBrush(&rgb_f(0x191122, 1.0), None) {
            rt.DrawLine(Vector2 { X: pcx, Y: hf * 0.145 }, Vector2 { X: pcx, Y: hf * 0.285 }, &sp, 3.2 * s, None);
            for ri in 0..7 {
                let ry = hf * (0.175 + ri as f32 * 0.012);
                rt.DrawLine(Vector2 { X: pcx - 7.0 * s, Y: ry }, Vector2 { X: pcx + 7.0 * s, Y: ry }, &sp, 1.8 * s, None);
            }
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: hf * 0.148 }, radiusX: 4.5 * s, radiusY: 6.5 * s }, &sp);
        }
        for tier in (0..5).rev() {
            let tf = tier as f32;
            let ty = hf * (0.66 - tf * 0.078);
            let tw = wf * (0.092 - tf * 0.0095);
            let story_h = hf * 0.054;
            let body = [
                (pcx - tw * 0.56, ty + 4.0 * s), (pcx + tw * 0.56, ty + 4.0 * s),
                (pcx + tw * 0.56, ty + story_h), (pcx - tw * 0.56, ty + story_h),
            ];
            fill_poly(d2d, rt, &body, rgb_f(0x1B1222, 1.0));
            if let Ok(win_br) = rt.CreateSolidColorBrush(&rgb_f(0xFFBE64, 0.92), None) {
                let ww = tw * 0.22;
                for &ox in &[-tw * 0.26, 0.0, tw * 0.26] {
                    rt.FillRectangle(
                        &D2D_RECT_F { left: pcx + ox - ww * 0.42, top: ty + 11.0 * s, right: pcx + ox + ww * 0.42, bottom: ty + story_h - 6.0 * s },
                        &win_br,
                    );
                }
            }
            let roof = [
                (pcx - tw * 1.24, ty + 3.0 * s),
                (pcx - tw * 1.05, ty + 12.0 * s),
                (pcx + tw * 1.05, ty + 12.0 * s),
                (pcx + tw * 1.24, ty + 3.0 * s),
                (pcx + tw * 0.88, ty - 2.0 * s),
                (pcx + tw * 0.58, ty - 18.0 * s),
                (pcx - tw * 0.58, ty - 18.0 * s),
                (pcx - tw * 0.88, ty - 2.0 * s),
            ];
            fill_poly_shadowed(d2d, rt, &roof, rgb_f(0x160F1D, 1.0), rgb_f(0xF09B64, 0.58), 0.0, 5.0, s);
        }

        let machiya_roof = [
            (wf * 0.14, hf * 0.67), (wf * 0.42, hf * 0.67),
            (wf * 0.46, hf * 0.74), (wf * 0.10, hf * 0.74),
        ];
        fill_poly_shadowed(d2d, rt, &machiya_roof, rgb_f(0x140E1A, 1.0), rgb_f(0xE88F5A, 0.45), 0.0, 5.0, s);
        if let Ok(wall) = rt.CreateSolidColorBrush(&rgb_f(0x120C18, 1.0), None) {
            rt.FillRectangle(&D2D_RECT_F { left: wf * 0.14, top: hf * 0.74, right: wf * 0.42, bottom: hf * 0.90 }, &wall);
        }
        if let Ok(shoji) = rt.CreateSolidColorBrush(&rgb_f(0xFFC468, 0.92), None) {
            let srect = D2D_RECT_F { left: wf * 0.18, top: hf * 0.76, right: wf * 0.37, bottom: hf * 0.85 };
            rt.FillRectangle(&srect, &shoji);
            if let Ok(slat) = rt.CreateSolidColorBrush(&rgb_f(0x1A101C, 0.92), None) {
                for si in 1..12 {
                    let sx = srect.left + (srect.right - srect.left) * (si as f32 / 12.0);
                    rt.DrawLine(Vector2 { X: sx, Y: srect.top }, Vector2 { X: sx, Y: srect.bottom }, &slat, 1.8 * s, None);
                }
                rt.DrawLine(Vector2 { X: srect.left, Y: (srect.top + srect.bottom) * 0.5 }, Vector2 { X: srect.right, Y: (srect.top + srect.bottom) * 0.5 }, &slat, 2.0 * s, None);
            }
        }

        let left_eave = [
            (0.0, 0.0), (wf * 0.25, 0.0), (wf * 0.17, hf * 0.24),
            (wf * 0.28, hf * 0.34), (wf * 0.14, hf * 0.39), (wf * 0.15, hf), (0.0, hf),
        ];
        let right_eave = [
            (wf, 0.0), (wf * 0.78, 0.0), (wf * 0.84, hf * 0.22),
            (wf * 0.74, hf * 0.33), (wf * 0.86, hf * 0.38), (wf * 0.85, hf), (wf, hf),
        ];
        fill_poly_shadowed(d2d, rt, &left_eave, rgb_f(0x0B0810, 1.0), rgb_f(0xD87E52, 0.35), 8.0, 4.0, s);
        fill_poly_shadowed(d2d, rt, &right_eave, rgb_f(0x0B0810, 1.0), rgb_f(0xD87E52, 0.35), -8.0, 4.0, s);

        if let Ok(bam) = rt.CreateSolidColorBrush(&rgb_f(0x0A070F, 0.96), None) {
            for &(bx, tilt) in &[(0.88f32, -0.04f32), (0.93, -0.02), (0.08, 0.03)] {
                rt.DrawLine(Vector2 { X: wf * bx, Y: hf }, Vector2 { X: wf * (bx + tilt), Y: hf * 0.15 }, &bam, 6.0 * s, None);
                for li in 0..8 {
                    let ly = hf * (0.28 + li as f32 * 0.08);
                    let lx = wf * (bx + tilt * (1.0 - ly / hf));
                    let dir = if bx > 0.5 { -1.0 } else { 1.0 };
                    fill_poly(d2d, rt, &[
                        (lx, ly), (lx + dir * 28.0 * s, ly - 8.0 * s), (lx + dir * 56.0 * s, ly + 4.0 * s), (lx + dir * 24.0 * s, ly + 6.0 * s)
                    ], rgb_f(0x0A070F, 0.96));
                }
            }
        }

        let mut bridge = vec![(wf * 0.10, hf)];
        for i in 0..=20 {
            let f = i as f32 / 20.0;
            let x = wf * (0.10 + f * 0.80);
            let y = hf * (0.94 - (f * PI).sin() * 0.15);
            bridge.push((x, y));
        }
        bridge.push((wf * 0.90, hf));
        fill_poly_shadowed(d2d, rt, &bridge, rgb_f(0x0E0A14, 1.0), rgb_f(0xE87A4A, 0.42), 0.0, -5.0, s);
        if let Ok(rail) = rt.CreateSolidColorBrush(&rgb_f(0x28131A, 1.0), None) {
            let mut prev = Vector2 { X: wf * 0.14, Y: hf * 0.87 };
            for i in 1..=16 {
                let f = i as f32 / 16.0;
                let x = wf * (0.14 + f * 0.72);
                let y = hf * (0.87 - (f * PI).sin() * 0.15);
                let cur = Vector2 { X: x, Y: y };
                rt.DrawLine(prev, cur, &rail, 4.5 * s, None);
                if i % 2 == 0 {
                    rt.DrawLine(cur, Vector2 { X: x, Y: y + hf * 0.075 }, &rail, 3.2 * s, None);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y - 3.0 * s }, radiusX: 4.0 * s, radiusY: 4.0 * s }, &rail);
                }
                prev = cur;
            }
        }

        if let Ok(cord) = rt.CreateSolidColorBrush(&rgb_f(0x0F0A14, 0.95), None) {
            let mut prev = Vector2 { X: wf * 0.14, Y: hf * 0.12 };
            for i in 1..=20 {
                let f = i as f32 / 20.0;
                let x = wf * (0.14 + f * 0.72);
                let y = hf * (0.12 + (f * PI).sin() * 0.065);
                rt.DrawLine(prev, Vector2 { X: x, Y: y }, &cord, 2.2 * s, None);
                prev = Vector2 { X: x, Y: y };
            }
        }
    })?;
    add_tactile_paper_grain(&mut art, w, h, 5.0);

    let (mw, mh) = (320u32, 180u32);
    let mut mask = vec![0u8; (mw * mh * 4) as usize];
    for py in 0..mh {
        let v = py as f32 / mh as f32;
        for px in 0..mw {
            let u = px as f32 / mw as f32;
            let i = ((py * mw + px) * 4) as usize;
            let fg = if u < 0.16 || u > 0.84 || v > 0.78 {
                0.96
            } else if u > 0.14 && u < 0.44 && v > 0.66 {
                0.72
            } else if u > 0.52 && u < 0.74 && v > 0.15 {
                0.52
            } else if v > 0.56 {
                0.32
            } else {
                0.10
            };
            let ax = ((px * w) / mw).min(w - 1);
            let ay = ((py * h) / mh).min(h - 1);
            let ai = ((ay * w + ax) * 4) as usize;
            let shoji = if v > 0.34 && art[ai] > 215 && art[ai + 1] > 160 && art[ai + 2] < 135 {
                0.85
            } else {
                0.0
            };
            mask[i] = (fg * 255.0) as u8;
            mask[i + 1] = (shoji * 255.0) as u8;
            mask[i + 2] = if v > 0.52 && v < 0.86 { 220 } else { 40 };
            mask[i + 3] = 255;
        }
    }
    Ok((art, w, h, mask, mw, mh))
}

// ============================================================================
// 2. STORYBOOK TREEHOUSE (4K UHD Ghibli Painterly Canopy, Oak Bark & Rope Bridges)
// ============================================================================
pub fn bake_storybook_treehouse_hd(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = hd_dims(high_res);

    let mut art = render_d2d_to_rgba(w, h, |d2d, rt, _dw, wf, hf| unsafe {
        let s = hf / 720.0;
        fill_linear_rect(
            rt,
            D2D_RECT_F { left: 0.0, top: 0.0, right: wf, bottom: hf },
            (0.0, 0.0),
            (0.0, hf),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x131D3A, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.35, color: rgb_f(0x363A66, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.62, color: rgb_f(0xB8625E, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.82, color: rgb_f(0xF6AE6C, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x1A2E2E, 1.0) },
            ],
        );

        fill_radial_ellipse(rt, wf * 0.48, hf * 0.66, wf * 0.32, hf * 0.28, &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFE6A8, 0.65) },
            D2D1_GRADIENT_STOP { position: 0.55, color: rgb_f(0xF08B5A, 0.22) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xF08B5A, 0.0) },
        ]);

        for &(base_y, amp, freq, col, rim) in &[
            (0.58f32, 0.11f32, 2.2f32, 0x293C54u32, 0xD88270u32),
            (0.67, 0.08, 3.1, 0x1D3542, 0x9C6B5E),
            (0.76, 0.055, 4.3, 0x132B30, 0x3D6A62),
        ] {
            let mut ridge = vec![(0.0, hf)];
            for i in 0..=32 {
                let f = i as f32 / 32.0;
                let y = hf * (base_y - amp * (f * PI * freq + base_y * 7.0).sin().abs());
                ridge.push((f * wf, y));
            }
            ridge.push((wf, hf));
            fill_poly_shadowed(d2d, rt, &ridge, rgb_f(col, 1.0), rgb_f(rim, 0.35), 0.0, -3.0, s);
        }

        let draw_canopy = |cx: f32, cy: f32, rx: f32, ry: f32, seed: f32| {
            for k in 0..9 {
                let a = (k as f32 / 9.0) * TAU + seed;
                let ox = a.cos() * rx * 0.42;
                let oy = a.sin() * ry * 0.36;
                let prx = rx * (0.48 + hash2(k as f32, seed) * 0.22);
                let pry = ry * (0.46 + hash2(seed, k as f32) * 0.22);
                if let Ok(sh) = rt.CreateSolidColorBrush(&rgb_f(0x0F2B2A, 1.0), None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx + ox, Y: cy + oy + 8.0 * s }, radiusX: prx, radiusY: pry }, &sh);
                }
                if let Ok(md) = rt.CreateSolidColorBrush(&rgb_f(0x1C4B42, 1.0), None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx + ox, Y: cy + oy }, radiusX: prx * 0.92, radiusY: pry * 0.88 }, &md);
                }
                if oy < ry * 0.08 {
                    if let Ok(hi) = rt.CreateSolidColorBrush(&rgb_f(0x3D7A5E, 0.82), None) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx + ox - 3.0 * s, Y: cy + oy - pry * 0.24 }, radiusX: prx * 0.62, radiusY: pry * 0.45 }, &hi);
                    }
                }
            }
        };

        let draw_oak = |tx: f32, top_y: f32, w_bot: f32, w_top: f32| {
            let pts = [
                (tx - w_bot * 0.72, hf),
                (tx - w_bot * 0.42, hf * 0.84),
                (tx - w_top * 0.52, top_y),
                (tx + w_top * 0.52, top_y),
                (tx + w_bot * 0.42, hf * 0.84),
                (tx + w_bot * 0.72, hf),
            ];
            fill_poly_shadowed(d2d, rt, &pts, rgb_f(0x2F201E, 1.0), rgb_f(0x6E483A, 0.55), 0.0, 0.0, s);
            if let Ok(rim) = rt.CreateSolidColorBrush(&rgb_f(0x5E3E30, 0.58), None) {
                for b in 0..5 {
                    let off = (b as f32 - 2.0) * (w_top * 0.16);
                    rt.DrawLine(
                        Vector2 { X: tx + off, Y: top_y + 12.0 * s },
                        Vector2 { X: tx + off * 1.4, Y: hf * 0.94 },
                        &rim,
                        2.0 * s,
                        None,
                    );
                }
            }
            fill_poly(d2d, rt, &[(tx - w_top * 0.3, top_y + 45.0 * s), (tx - w_bot * 1.15, top_y - 12.0 * s), (tx - w_bot * 1.05, top_y + 8.0 * s), (tx - w_top * 0.2, top_y + 72.0 * s)], rgb_f(0x281B1A, 1.0));
            fill_poly(d2d, rt, &[(tx + w_top * 0.3, top_y + 45.0 * s), (tx + w_bot * 1.15, top_y - 14.0 * s), (tx + w_bot * 1.05, top_y + 6.0 * s), (tx + w_top * 0.2, top_y + 72.0 * s)], rgb_f(0x281B1A, 1.0));
        };
        draw_oak(wf * 0.21, hf * 0.44, wf * 0.13, wf * 0.075);
        draw_oak(wf * 0.78, hf * 0.38, wf * 0.145, wf * 0.085);

        if let (Ok(rope), Ok(plank), Ok(lan)) = (
            rt.CreateSolidColorBrush(&rgb_f(0x5A3D2C, 1.0), None),
            rt.CreateSolidColorBrush(&rgb_f(0x785038, 1.0), None),
            rt.CreateSolidColorBrush(&rgb_f(0xFFD678, 1.0), None),
        ) {
            let mut prev_top = Vector2 { X: wf * 0.27, Y: hf * 0.53 };
            let mut prev_bot = Vector2 { X: wf * 0.27, Y: hf * 0.565 };
            for i in 1..=20 {
                let f = i as f32 / 20.0;
                let x = wf * (0.27 + f * 0.45);
                let sag = (f * PI).sin() * 0.095;
                let cur_top = Vector2 { X: x, Y: hf * (0.53 + sag) };
                let cur_bot = Vector2 { X: x, Y: hf * (0.565 + sag) };
                rt.DrawLine(prev_top, cur_top, &rope, 2.2 * s, None);
                rt.DrawLine(prev_bot, cur_bot, &plank, 5.2 * s, None);
                rt.DrawLine(cur_top, cur_bot, &rope, 1.4 * s, None);
                if i % 4 == 2 {
                    fill_radial_ellipse(rt, x, cur_top.Y + 6.0 * s, 18.0 * s, 18.0 * s, &[
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFC458, 0.55) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xFF8832, 0.0) },
                    ]);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: cur_top.Y + 5.0 * s }, radiusX: 3.5 * s, radiusY: 4.8 * s }, &lan);
                }
                prev_top = cur_top;
                prev_bot = cur_bot;
            }
        }

        draw_canopy(wf * 0.17, hf * 0.34, wf * 0.17, hf * 0.16, 1.2);
        draw_canopy(wf * 0.28, hf * 0.39, wf * 0.12, hf * 0.12, 2.7);
        draw_canopy(wf * 0.78, hf * 0.28, wf * 0.19, hf * 0.17, 4.1);
        draw_canopy(wf * 0.89, hf * 0.39, wf * 0.13, hf * 0.13, 5.5);

        for &(hx, hy, hw, hh) in &[(0.155f32, 0.435f32, 0.112f32, 0.125f32), (0.715, 0.375, 0.130, 0.145)] {
            let x0 = wf * hx;
            let y0 = hf * hy;
            let bw = wf * hw;
            let bh = hf * hh;

            if let Ok(ch) = rt.CreateSolidColorBrush(&rgb_f(0x4E3F44, 1.0), None) {
                rt.FillRectangle(&D2D_RECT_F { left: x0 + bw * 0.72, top: y0 - bh * 0.62, right: x0 + bw * 0.88, bottom: y0 + 6.0 * s }, &ch);
            }
            if let Ok(deck) = rt.CreateSolidColorBrush(&rgb_f(0x523424, 1.0), None) {
                rt.FillRectangle(&D2D_RECT_F { left: x0 - bw * 0.22, top: y0 + bh - 4.0 * s, right: x0 + bw * 1.22, bottom: y0 + bh + 10.0 * s }, &deck);
                rt.DrawLine(Vector2 { X: x0 - bw * 0.20, Y: y0 + bh - 22.0 * s }, Vector2 { X: x0 + bw * 1.20, Y: y0 + bh - 22.0 * s }, &deck, 3.0 * s, None);
                for pi in 0..9 {
                    let px = x0 - bw * 0.18 + (pi as f32 / 8.0) * bw * 1.36;
                    rt.DrawLine(Vector2 { X: px, Y: y0 + bh - 22.0 * s }, Vector2 { X: px, Y: y0 + bh }, &deck, 2.2 * s, None);
                }
            }
            if let Ok(wall) = rt.CreateSolidColorBrush(&rgb_f(0x5C3A2B, 1.0), None) {
                rt.FillRectangle(&D2D_RECT_F { left: x0, top: y0, right: x0 + bw, bottom: y0 + bh }, &wall);
            }
            if let Ok(seam) = rt.CreateSolidColorBrush(&rgb_f(0x382018, 0.75), None) {
                for r in 1..6 {
                    let py = y0 + bh * (r as f32 / 6.0);
                    rt.DrawLine(Vector2 { X: x0, Y: py }, Vector2 { X: x0 + bw, Y: py }, &seam, 1.2 * s, None);
                }
            }
            let roof = [
                (x0 - bw * 0.22, y0 + 8.0 * s), (x0 + bw * 0.50, y0 - bh * 0.68), (x0 + bw * 1.22, y0 + 8.0 * s),
                (x0 + bw * 1.12, y0 + 14.0 * s), (x0 + bw * 0.50, y0 - bh * 0.54), (x0 - bw * 0.12, y0 + 14.0 * s),
            ];
            fill_poly_shadowed(d2d, rt, &roof, rgb_f(0x883C38, 1.0), rgb_f(0xF09B68, 0.55), 0.0, 5.0, s);
            fill_poly(d2d, rt, &[(x0 - bw * 0.16, y0 + 6.0 * s), (x0 + bw * 0.50, y0 - bh * 0.60), (x0 + bw * 1.16, y0 + 6.0 * s)], rgb_f(0x743030, 1.0));

            let wx = x0 + bw * 0.50;
            let wy = y0 + bh * 0.46;
            fill_radial_ellipse(rt, wx, wy, bw * 0.85, bh * 0.85, &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFC45C, 0.55) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xFF8832, 0.0) },
            ]);
            if let Ok(win) = rt.CreateSolidColorBrush(&rgb_f(0xFFE598, 1.0), None) {
                let wrc = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: wx - bw * 0.24, top: wy - bh * 0.22, right: wx + bw * 0.24, bottom: wy + bh * 0.22 },
                    radiusX: 10.0 * s,
                    radiusY: 10.0 * s,
                };
                rt.FillRoundedRectangle(&wrc, &win);
                if let Ok(fr) = rt.CreateSolidColorBrush(&rgb_f(0x3D2218, 1.0), None) {
                    rt.DrawRoundedRectangle(&wrc, &fr, 2.5 * s, None);
                    rt.DrawLine(Vector2 { X: wx, Y: wrc.rect.top }, Vector2 { X: wx, Y: wrc.rect.bottom }, &fr, 2.0 * s, None);
                    rt.DrawLine(Vector2 { X: wrc.rect.left, Y: wy }, Vector2 { X: wrc.rect.right, Y: wy }, &fr, 2.0 * s, None);
                }
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: wx, Y: y0 - bh * 0.20 }, radiusX: bw * 0.11, radiusY: bw * 0.11 }, &win);
            }
        }

        draw_canopy(wf * 0.08, hf * 0.94, wf * 0.20, hf * 0.16, 7.1);
        draw_canopy(wf * 0.92, hf * 0.94, wf * 0.22, hf * 0.16, 9.3);
    })?;
    add_tactile_paper_grain(&mut art, w, h, 4.0);

    let (mw, mh) = (320u32, 180u32);
    let mut mask = vec![0u8; (mw * mh * 4) as usize];
    for py in 0..mh {
        let v = py as f32 / mh as f32;
        for px in 0..mw {
            let u = px as f32 / mw as f32;
            let i = ((py * mw + px) * 4) as usize;
            let fg = if v > 0.78 || u < 0.24 || u > 0.76 { 0.88 } else if v > 0.48 { 0.50 } else { 0.14 };
            let win_glow = (-(((u - 0.21) * 8.5).powi(2) + ((v - 0.50) * 8.5).powi(2))).exp()
                + (-(((u - 0.78) * 8.5).powi(2) + ((v - 0.45) * 8.5).powi(2))).exp();
            mask[i] = (fg * 255.0) as u8;
            mask[i + 1] = (win_glow.min(1.0) * 255.0) as u8;
            mask[i + 2] = if v < 0.58 { 220 } else { 40 };
            mask[i + 3] = 255;
        }
    }
    Ok((art, w, h, mask, mw, mh))
}

// ============================================================================
// 3. NOIR ROOFTOP SEARCHLIGHT (4K UHD Art Deco Spires + Sculpted Gargoyle)
// ============================================================================
pub fn bake_noir_rooftop_hd(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = hd_dims(high_res);

    let art = render_d2d_to_rgba(w, h, |d2d, rt, _dw, wf, hf| unsafe {
        let s = hf / 720.0;
        fill_linear_rect(
            rt,
            D2D_RECT_F { left: 0.0, top: 0.0, right: wf, bottom: hf },
            (0.0, 0.0),
            (0.0, hf),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x070910, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.45, color: rgb_f(0x161E30, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.74, color: rgb_f(0x283248, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x080A10, 1.0) },
            ],
        );

        for &(tx, tw, th) in &[
            (0.08f32, 0.07f32, 0.60f32), (0.21, 0.08, 0.68), (0.34, 0.09, 0.74),
            (0.51, 0.10, 0.78), (0.64, 0.08, 0.70), (0.78, 0.09, 0.66),
        ] {
            let x0 = tx * wf;
            let bw = tw * wf;
            let y0 = (1.0 - th) * hf;
            if let Ok(br) = rt.CreateSolidColorBrush(&rgb_f(0x151D2E, 1.0), None) {
                rt.FillRectangle(&D2D_RECT_F { left: x0, top: y0, right: x0 + bw, bottom: hf }, &br);
                rt.FillRectangle(&D2D_RECT_F { left: x0 + bw * 0.18, top: y0 - 28.0 * s, right: x0 + bw * 0.82, bottom: y0 }, &br);
                rt.FillRectangle(&D2D_RECT_F { left: x0 + bw * 0.36, top: y0 - 52.0 * s, right: x0 + bw * 0.64, bottom: y0 - 28.0 * s }, &br);
                rt.DrawLine(Vector2 { X: x0 + bw * 0.5, Y: y0 - 52.0 * s }, Vector2 { X: x0 + bw * 0.5, Y: y0 - 98.0 * s }, &br, 2.2 * s, None);
            }
        }

        let towers: [(f32, f32, f32, bool); 11] = [
            (0.01, 0.10, 0.50, false), (0.11, 0.09, 0.64, true), (0.20, 0.08, 0.46, false),
            (0.29, 0.09, 0.58, true), (0.39, 0.11, 0.70, true), (0.50, 0.09, 0.54, false),
            (0.59, 0.10, 0.72, true), (0.69, 0.09, 0.58, false), (0.78, 0.10, 0.64, true),
            (0.88, 0.12, 0.52, false), (0.45, 0.06, 0.42, false),
        ];
        for (ti, &(tx, tw, th, crown)) in towers.iter().enumerate() {
            let x0 = tx * wf;
            let bw = tw * wf;
            let y0 = (1.0 - th) * hf;
            let col = if ti % 2 == 0 { 0x0C101A } else { 0x101522 };
            if let Ok(br) = rt.CreateSolidColorBrush(&rgb_f(col, 1.0), None) {
                rt.FillRectangle(&D2D_RECT_F { left: x0, top: y0, right: x0 + bw, bottom: hf }, &br);
            }
            if let Ok(rim) = rt.CreateSolidColorBrush(&rgb_f(0x526486, 0.45), None) {
                rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x0, Y: hf }, &rim, 1.8 * s, None);
                rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x0 + bw, Y: y0 }, &rim, 1.8 * s, None);
                for fl in 1..4 {
                    let fx = x0 + bw * (fl as f32 / 4.0);
                    rt.DrawLine(Vector2 { X: fx, Y: y0 + 8.0 * s }, Vector2 { X: fx, Y: hf * 0.84 }, &rim, 0.85 * s, None);
                }
            }
            if crown {
                fill_poly(d2d, rt, &[
                    (x0 + bw * 0.12, y0), (x0 + bw * 0.24, y0 - 24.0 * s), (x0 + bw * 0.36, y0 - 24.0 * s),
                    (x0 + bw * 0.50, y0 - 72.0 * s), (x0 + bw * 0.64, y0 - 24.0 * s), (x0 + bw * 0.76, y0 - 24.0 * s),
                    (x0 + bw * 0.88, y0),
                ], rgb_f(col, 1.0));
                if let Ok(red) = rt.CreateSolidColorBrush(&rgb_f(0xFF3846, 0.9), None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x0 + bw * 0.5, Y: y0 - 72.0 * s }, radiusX: 2.6 * s, radiusY: 2.6 * s }, &red);
                }
            } else if ti % 3 == 0 {
                let wx = x0 + bw * 0.32;
                let ww = bw * 0.36;
                if let Ok(wt) = rt.CreateSolidColorBrush(&rgb_f(0x0B0E16, 1.0), None) {
                    rt.DrawLine(Vector2 { X: wx + 3.0 * s, Y: y0 }, Vector2 { X: wx + 6.0 * s, Y: y0 - 16.0 * s }, &wt, 2.0 * s, None);
                    rt.DrawLine(Vector2 { X: wx + ww - 3.0 * s, Y: y0 }, Vector2 { X: wx + ww - 6.0 * s, Y: y0 - 16.0 * s }, &wt, 2.0 * s, None);
                    rt.FillRectangle(&D2D_RECT_F { left: wx, top: y0 - 38.0 * s, right: wx + ww, bottom: y0 - 14.0 * s }, &wt);
                    fill_poly(d2d, rt, &[(wx - 3.0 * s, y0 - 38.0 * s), (wx + ww * 0.5, y0 - 50.0 * s), (wx + ww + 3.0 * s, y0 - 38.0 * s)], rgb_f(0x0B0E16, 1.0));
                }
            }
            if let (Ok(wa), Ok(wc)) = (
                rt.CreateSolidColorBrush(&rgb_f(0xF6C670, 0.80), None),
                rt.CreateSolidColorBrush(&rgb_f(0x88B4E4, 0.55), None),
            ) {
                let mut row_i = 0usize;
                let mut wy = y0 + 16.0 * s;
                while wy < hf * 0.82 {
                    for k in 0..4 {
                        let hv = hash2((ti * 11 + k) as f32, row_i as f32 * 1.9);
                        if hv > 0.64 {
                            let wx = x0 + 8.0 * s + (k as f32) * ((bw - 16.0 * s) / 4.0);
                            rt.FillRectangle(
                                &D2D_RECT_F { left: wx, top: wy, right: wx + ((bw - 24.0 * s) / 5.0).max(4.0 * s), bottom: wy + 7.5 * s },
                                if hv > 0.86 { &wa } else { &wc },
                            );
                        }
                    }
                    wy += 14.0 * s;
                    row_i += 1;
                }
            }
        }

        let parapet = [
            (0.0, hf), (0.0, hf * 0.79), (wf * 0.28, hf * 0.85),
            (wf * 0.72, hf * 0.85), (wf, hf * 0.79), (wf, hf),
        ];
        fill_poly(d2d, rt, &parapet, rgb_f(0x06070C, 1.0));
        if let Ok(crest) = rt.CreateSolidColorBrush(&rgb_f(0x4E6286, 0.55), None) {
            rt.DrawLine(Vector2 { X: 0.0, Y: hf * 0.79 }, Vector2 { X: wf * 0.28, Y: hf * 0.85 }, &crest, 1.8 * s, None);
            rt.DrawLine(Vector2 { X: wf * 0.28, Y: hf * 0.85 }, Vector2 { X: wf * 0.72, Y: hf * 0.85 }, &crest, 1.8 * s, None);
            rt.DrawLine(Vector2 { X: wf * 0.72, Y: hf * 0.85 }, Vector2 { X: wf, Y: hf * 0.79 }, &crest, 1.8 * s, None);
        }
        if let Ok(stone) = rt.CreateSolidColorBrush(&rgb_f(0x1E2638, 0.48), None) {
            for si in 1..16 {
                let sx = wf * (si as f32 / 16.0);
                rt.DrawLine(Vector2 { X: sx, Y: hf * 0.86 }, Vector2 { X: sx, Y: hf }, &stone, 1.2 * s, None);
            }
        }

        let garg = [
            (wf * 0.02, hf * 0.85), (wf * 0.01, hf * 0.64), (wf * 0.04, hf * 0.50),
            (wf * 0.09, hf * 0.58), (wf * 0.12, hf * 0.54), (wf * 0.145, hf * 0.48),
            (wf * 0.175, hf * 0.60), (wf * 0.215, hf * 0.58), (wf * 0.20, hf * 0.625),
            (wf * 0.23, hf * 0.665), (wf * 0.19, hf * 0.69), (wf * 0.22, hf * 0.76),
            (wf * 0.20, hf * 0.86),
        ];
        fill_poly(d2d, rt, &garg, rgb_f(0x040509, 1.0));
        if let Ok(rib) = rt.CreateSolidColorBrush(&rgb_f(0x52688C, 0.58), None) {
            rt.DrawLine(Vector2 { X: wf * 0.04, Y: hf * 0.50 }, Vector2 { X: wf * 0.09, Y: hf * 0.58 }, &rib, 1.8 * s, None);
            rt.DrawLine(Vector2 { X: wf * 0.12, Y: hf * 0.54 }, Vector2 { X: wf * 0.145, Y: hf * 0.48 }, &rib, 1.8 * s, None);
            rt.DrawLine(Vector2 { X: wf * 0.145, Y: hf * 0.48 }, Vector2 { X: wf * 0.175, Y: hf * 0.60 }, &rib, 1.6 * s, None);
            rt.DrawLine(Vector2 { X: wf * 0.04, Y: hf * 0.50 }, Vector2 { X: wf * 0.12, Y: hf * 0.72 }, &rib, 1.2 * s, None);
        }

        let pinnacle = [
            (wf * 0.84, hf * 0.86), (wf * 0.87, hf * 0.64), (wf * 0.855, hf * 0.62),
            (wf * 0.89, hf * 0.54), (wf * 0.915, hf * 0.42), (wf * 0.94, hf * 0.54),
            (wf * 0.97, hf * 0.62), (wf * 0.96, hf * 0.65), (wf * 0.99, hf * 0.85),
        ];
        fill_poly(d2d, rt, &pinnacle, rgb_f(0x040509, 1.0));
        if let Ok(rib) = rt.CreateSolidColorBrush(&rgb_f(0x52688C, 0.55), None) {
            rt.DrawLine(Vector2 { X: wf * 0.89, Y: hf * 0.54 }, Vector2 { X: wf * 0.915, Y: hf * 0.42 }, &rib, 1.8 * s, None);
            rt.DrawLine(Vector2 { X: wf * 0.87, Y: hf * 0.64 }, Vector2 { X: wf * 0.89, Y: hf * 0.54 }, &rib, 1.6 * s, None);
        }
    })?;

    let (mw, mh) = (320u32, 180u32);
    let mut mask = vec![0u8; (mw * mh * 4) as usize];
    for py in 0..mh {
        let v = py as f32 / mh as f32;
        for px in 0..mw {
            let u = px as f32 / mw as f32;
            let i = ((py * mw + px) * 4) as usize;
            let fg = if v > 0.80 || (v > 0.48 && u < 0.23) || (v > 0.42 && u > 0.84) { 1.0 } else { 0.0 };
            let sky = if v < 0.56 { 1.0 - v * 1.3 } else { 0.0 };
            mask[i] = (fg * 255.0) as u8;
            mask[i + 1] = (sky.max(0.0) * 255.0) as u8;
            mask[i + 2] = ((1.0 - fg) * 190.0) as u8;
            mask[i + 3] = 255;
        }
    }
    Ok((art, w, h, mask, mw, mh))
}

// ============================================================================
// 4. ISOMETRIC COZY DESK (4K UHD 3D Architectural Loft Room)
// ============================================================================
pub fn bake_isometric_cozy_desk_hd(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = hd_dims(high_res);

    let mut art = render_d2d_to_rgba(w, h, |d2d, rt, _dw, wf, hf| unsafe {
        let s = hf / 720.0;
        fill_linear_rect(
            rt,
            D2D_RECT_F { left: 0.0, top: 0.0, right: wf, bottom: hf },
            (0.0, 0.0),
            (0.0, hf),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x0D1018, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x07090F, 1.0) },
            ],
        );

        let cx = wf * 0.50;
        let cy = hf * 0.59;
        let sx = wf * 0.235;
        let sy = hf * 0.168;
        let wh = hf * 0.38;
        let iso = |ix: f32, iy: f32, iz: f32| -> (f32, f32) {
            (cx + (iy - ix) * sx, cy + (ix + iy) * sy - iz * wh)
        };

        let draw_box = |x0: f32, y0: f32, z0: f32, x1: f32, y1: f32, z1: f32, c_top: u32, c_l: u32, c_r: u32| {
            fill_poly(d2d, rt, &[iso(x0, y0, z1), iso(x1, y0, z1), iso(x1, y1, z1), iso(x0, y1, z1)], rgb_f(c_top, 1.0));
            fill_poly(d2d, rt, &[iso(x1, y0, z1), iso(x1, y1, z1), iso(x1, y1, z0), iso(x1, y0, z0)], rgb_f(c_l, 1.0));
            fill_poly(d2d, rt, &[iso(x0, y1, z1), iso(x1, y1, z1), iso(x1, y1, z0), iso(x0, y1, z0)], rgb_f(c_r, 1.0));
        };

        fill_radial_ellipse(rt, cx, cy + sy * 2.18, sx * 1.25, sy * 0.72, &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x020306, 0.85) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x020306, 0.0) },
        ]);

        draw_box(0.0, 0.0, -0.10, 1.0, 1.0, 0.0, 0x583E2C, 0x2F2220, 0x221818);
        draw_box(-0.05, 0.0, 0.0, 0.0, 1.0, 1.02, 0x3D4356, 0x222736, 0x1D212F);
        draw_box(0.0, -0.05, 0.0, 1.0, 0.0, 1.02, 0x3D4356, 0x2B3040, 0x202533);

        if let Ok(trim) = rt.CreateSolidColorBrush(&rgb_f(0x464C60, 0.65), None) {
            let a = iso(0.0, 0.0, 0.36);
            let b = iso(1.0, 0.0, 0.36);
            let c = iso(0.0, 1.0, 0.36);
            rt.DrawLine(Vector2 { X: a.0, Y: a.1 }, Vector2 { X: b.0, Y: b.1 }, &trim, 2.2 * s, None);
            rt.DrawLine(Vector2 { X: a.0, Y: a.1 }, Vector2 { X: c.0, Y: c.1 }, &trim, 2.2 * s, None);
        }
        if let Ok(ao) = rt.CreateSolidColorBrush(&rgb_f(0x090B12, 0.48), None) {
            let c0 = iso(0.0, 0.0, 0.0);
            let c1 = iso(0.0, 0.0, 1.0);
            let fl = iso(1.0, 0.0, 0.0);
            let fr = iso(0.0, 1.0, 0.0);
            rt.DrawLine(Vector2 { X: c0.0, Y: c0.1 }, Vector2 { X: c1.0, Y: c1.1 }, &ao, 8.0 * s, None);
            rt.DrawLine(Vector2 { X: c0.0, Y: c0.1 }, Vector2 { X: fl.0, Y: fl.1 }, &ao, 7.0 * s, None);
            rt.DrawLine(Vector2 { X: c0.0, Y: c0.1 }, Vector2 { X: fr.0, Y: fr.1 }, &ao, 7.0 * s, None);
        }

        for pk in 0..10 {
            let y0 = pk as f32 / 10.0;
            let y1 = (pk + 1) as f32 / 10.0;
            let col = if pk % 3 == 0 { 0x5E422F } else if pk % 3 == 1 { 0x523928 } else { 0x664935 };
            fill_poly(d2d, rt, &[iso(0.0, y0, 0.0), iso(1.0, y0, 0.0), iso(1.0, y1, 0.0), iso(0.0, y1, 0.0)], rgb_f(col, 1.0));
        }

        fill_poly(d2d, rt, &[iso(0.42, 0.24, 0.008), iso(0.92, 0.24, 0.008), iso(0.92, 0.84, 0.008), iso(0.42, 0.84, 0.008)], rgb_f(0x36475C, 0.96));
        stroke_poly(d2d, rt, &[iso(0.45, 0.27, 0.010), iso(0.89, 0.27, 0.010), iso(0.89, 0.81, 0.010), iso(0.45, 0.81, 0.010)], rgb_f(0xE8BC6C, 0.65), 2.2 * s);
        stroke_poly(d2d, rt, &[iso(0.55, 0.37, 0.011), iso(0.79, 0.37, 0.011), iso(0.79, 0.71, 0.011), iso(0.55, 0.71, 0.011)], rgb_f(0xC66E56, 0.55), 1.8 * s);

        fill_poly(d2d, rt, &[iso(0.0, 0.22, 0.36), iso(0.0, 0.76, 0.36), iso(0.0, 0.76, 0.88), iso(0.0, 0.22, 0.88)], rgb_f(0x162946, 1.0));
        for &(sy0, sw, sh) in &[(0.26f32, 0.08f32, 0.22f32), (0.36, 0.10, 0.32), (0.49, 0.09, 0.26), (0.61, 0.11, 0.30)] {
            fill_poly(d2d, rt, &[iso(0.005, sy0, 0.37), iso(0.005, sy0 + sw, 0.37), iso(0.005, sy0 + sw, 0.37 + sh), iso(0.005, sy0, 0.37 + sh)], rgb_f(0x0D182C, 1.0));
        }
        let mp = iso(0.01, 0.66, 0.76);
        if let Ok(mn) = rt.CreateSolidColorBrush(&rgb_f(0xFFF2CC, 0.95), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mp.0, Y: mp.1 }, radiusX: 9.0 * s, radiusY: 9.0 * s }, &mn);
        }
        stroke_poly(d2d, rt, &[iso(0.01, 0.22, 0.36), iso(0.01, 0.76, 0.36), iso(0.01, 0.76, 0.88), iso(0.01, 0.22, 0.88)], rgb_f(0x6E503B, 1.0), 5.0 * s);
        if let Ok(mul) = rt.CreateSolidColorBrush(&rgb_f(0x5E4230, 1.0), None) {
            let ma = iso(0.01, 0.49, 0.36);
            let mb = iso(0.01, 0.49, 0.88);
            let mc = iso(0.01, 0.22, 0.62);
            let md = iso(0.01, 0.76, 0.62);
            rt.DrawLine(Vector2 { X: ma.0, Y: ma.1 }, Vector2 { X: mb.0, Y: mb.1 }, &mul, 3.0 * s, None);
            rt.DrawLine(Vector2 { X: mc.0, Y: mc.1 }, Vector2 { X: md.0, Y: md.1 }, &mul, 3.0 * s, None);
        }

        if let (Ok(wire), Ok(bulb)) = (
            rt.CreateSolidColorBrush(&rgb_f(0x302C34, 0.9), None),
            rt.CreateSolidColorBrush(&rgb_f(0xFFE08C, 1.0), None),
        ) {
            let mut prev = iso(0.08, 0.01, 0.92);
            for i in 1..=10 {
                let f = i as f32 / 10.0;
                let cur = iso(0.08 + f * 0.84, 0.01, 0.92 - (f * PI).sin() * 0.09);
                rt.DrawLine(Vector2 { X: prev.0, Y: prev.1 }, Vector2 { X: cur.0, Y: cur.1 }, &wire, 1.4 * s, None);
                fill_radial_ellipse(rt, cur.0, cur.1, 14.0 * s, 14.0 * s, &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFCA66, 0.60) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xFF8C32, 0.0) },
                ]);
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cur.0, Y: cur.1 }, radiusX: 2.8 * s, radiusY: 2.8 * s }, &bulb);
                prev = cur;
            }
        }

        draw_box(0.16, 0.0, 0.66, 0.78, 0.14, 0.69, 0xA67852, 0x7A5438, 0x5E3E28);
        let book_cols = [0xD95B5B, 0xE6AE52, 0x4EA694, 0x5E82CE, 0xB86EA2, 0xE28452, 0x72A860];
        for (bi, &bc) in book_cols.iter().enumerate() {
            let bx0 = 0.22 + (bi as f32) * 0.068;
            let bh = 0.11 + (bi % 3) as f32 * 0.028;
            draw_box(bx0, 0.02, 0.69, bx0 + 0.052, 0.11, 0.69 + bh, bc, bc, 0x282430);
        }

        fill_poly(d2d, rt, &[iso(0.14, 0.05, 0.005), iso(0.84, 0.05, 0.005), iso(0.84, 0.42, 0.005), iso(0.14, 0.42, 0.005)], rgb_f(0x090A10, 0.42));
        let dz = 0.34f32;
        draw_box(0.64, 0.06, 0.0, 0.81, 0.37, dz - 0.03, 0x4E382C, 0x3C2B22, 0x2E201A);
        draw_box(0.16, 0.07, 0.0, 0.20, 0.11, dz - 0.03, 0x2D282C, 0x221E22, 0x1A171B);
        draw_box(0.16, 0.34, 0.0, 0.20, 0.38, dz - 0.03, 0x2D282C, 0x221E22, 0x1A171B);
        draw_box(0.13, 0.04, dz - 0.035, 0.84, 0.41, dz, 0xC48C5E, 0x8A5D3C, 0x6E472C);

        draw_box(0.45, 0.10, dz, 0.53, 0.16, dz + 0.06, 0x262B36, 0x1E222C, 0x161922);
        draw_box(0.28, 0.09, dz + 0.05, 0.68, 0.13, dz + 0.29, 0x242A36, 0x1B202A, 0x141820);
        fill_poly(d2d, rt, &[iso(0.30, 0.132, dz + 0.07), iso(0.66, 0.132, dz + 0.07), iso(0.66, 0.132, dz + 0.27), iso(0.30, 0.132, dz + 0.27)], rgb_f(0x162438, 1.0));
        for (li, &(l0, l1, col)) in [
            (0.33f32, 0.52f32, 0x62C8FFu32), (0.35, 0.58, 0xFFAE52), (0.35, 0.48, 0x6CE4A2),
            (0.33, 0.61, 0xD288FF), (0.35, 0.54, 0x62C8FF), (0.33, 0.46, 0xFF7A8A),
        ].iter().enumerate() {
            let lz = dz + 0.24 - li as f32 * 0.028;
            if let Ok(cb) = rt.CreateSolidColorBrush(&rgb_f(col, 0.92), None) {
                let a = iso(l0, 0.134, lz);
                let b = iso(l1, 0.134, lz);
                rt.DrawLine(Vector2 { X: a.0, Y: a.1 }, Vector2 { X: b.0, Y: b.1 }, &cb, 2.4 * s, None);
            }
        }
        fill_poly(d2d, rt, &[iso(0.30, 0.20, dz + 0.004), iso(0.66, 0.20, dz + 0.004), iso(0.66, 0.37, dz + 0.004), iso(0.30, 0.37, dz + 0.004)], rgb_f(0x222734, 1.0));
        draw_box(0.36, 0.23, dz + 0.004, 0.58, 0.32, dz + 0.018, 0x363D4E, 0x262B38, 0x1E222C);
        let mug = iso(0.71, 0.28, dz + 0.02);
        if let Ok(mb) = rt.CreateSolidColorBrush(&rgb_f(0xEDE6DC, 1.0), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mug.0, Y: mug.1 }, radiusX: 7.0 * s, radiusY: 5.0 * s }, &mb);
        }

        let lbase = iso(0.21, 0.18, dz);
        let lmid = iso(0.18, 0.15, dz + 0.16);
        let ltop = iso(0.24, 0.20, dz + 0.24);
        if let Ok(br) = rt.CreateSolidColorBrush(&rgb_f(0xE2AE58, 1.0), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: lbase.0, Y: lbase.1 }, radiusX: 13.0 * s, radiusY: 7.5 * s }, &br);
            rt.DrawLine(Vector2 { X: lbase.0, Y: lbase.1 }, Vector2 { X: lmid.0, Y: lmid.1 }, &br, 3.6 * s, None);
            rt.DrawLine(Vector2 { X: lmid.0, Y: lmid.1 }, Vector2 { X: ltop.0, Y: ltop.1 }, &br, 3.6 * s, None);
        }
        fill_radial_ellipse(rt, ltop.0 + 4.0 * s, ltop.1 + 14.0 * s, 74.0 * s, 56.0 * s, &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFCF6E, 0.72) },
            D2D1_GRADIENT_STOP { position: 0.55, color: rgb_f(0xFF9E38, 0.20) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0xFF8822, 0.0) },
        ]);
        if let Ok(sh) = rt.CreateSolidColorBrush(&rgb_f(0xF0BA58, 1.0), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ltop.0, Y: ltop.1 }, radiusX: 20.0 * s, radiusY: 11.5 * s }, &sh);
        }

        let cz = 0.26f32;
        draw_box(0.14, 0.56, 0.03, 0.45, 0.90, cz, 0xA67048, 0x764C30, 0x5A3822);
        for (ri, &rc) in [0xD6524A, 0xE6B04E, 0x4A98A8, 0x7A66B8, 0xE47E44].iter().enumerate() {
            let rx = 0.17 + ri as f32 * 0.052;
            fill_poly(d2d, rt, &[iso(rx, 0.902, 0.06), iso(rx + 0.038, 0.902, 0.06), iso(rx + 0.038, 0.902, 0.22), iso(rx, 0.902, 0.22)], rgb_f(rc, 0.92));
        }
        draw_box(0.17, 0.59, cz, 0.42, 0.87, cz + 0.035, 0x262832, 0x1A1C24, 0x14161D);
        let vc = iso(0.295, 0.73, cz + 0.042);
        if let (Ok(lp), Ok(grv), Ok(lbl), Ok(arm)) = (
            rt.CreateSolidColorBrush(&rgb_f(0x111319, 1.0), None),
            rt.CreateSolidColorBrush(&rgb_f(0x363C4A, 0.75), None),
            rt.CreateSolidColorBrush(&rgb_f(0xF2A644, 1.0), None),
            rt.CreateSolidColorBrush(&rgb_f(0xD2D8E4, 0.95), None),
        ) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vc.0, Y: vc.1 }, radiusX: 30.0 * s, radiusY: 17.5 * s }, &lp);
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vc.0, Y: vc.1 }, radiusX: 24.0 * s, radiusY: 14.0 * s }, &grv, 1.0 * s, None);
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vc.0, Y: vc.1 }, radiusX: 18.0 * s, radiusY: 10.5 * s }, &grv, 1.0 * s, None);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vc.0, Y: vc.1 }, radiusX: 9.0 * s, radiusY: 5.5 * s }, &lbl);
            rt.DrawLine(Vector2 { X: vc.0 + 28.0 * s, Y: vc.1 - 12.0 * s }, Vector2 { X: vc.0 + 10.0 * s, Y: vc.1 + 7.0 * s }, &arm, 2.2 * s, None);
        }

        let pp = iso(0.84, 0.16, 0.06);
        if let Ok(pot) = rt.CreateSolidColorBrush(&rgb_f(0xC86B48, 1.0), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pp.0, Y: pp.1 }, radiusX: 18.0 * s, radiusY: 14.0 * s }, &pot);
        }
        for &(dx, dy, rx, ry, col) in &[
            (-16.0f32, -26.0f32, 16.0f32, 10.0f32, 0x266B4C),
            (16.0, -28.0, 17.0, 11.0, 0x30825A),
            (0.0, -40.0, 14.0, 18.0, 0x3D9E6C),
            (-8.0, -18.0, 12.0, 8.0, 0x48B078),
        ] {
            if let Ok(lf) = rt.CreateSolidColorBrush(&rgb_f(col, 1.0), None) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pp.0 + dx * s, Y: pp.1 + dy * s }, radiusX: rx * s, radiusY: ry * s }, &lf);
            }
        }
        let cat = iso(0.68, 0.56, 0.02);
        if let Ok(cb) = rt.CreateSolidColorBrush(&rgb_f(0xDC8444, 1.0), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cat.0, Y: cat.1 }, radiusX: 16.0 * s, radiusY: 10.0 * s }, &cb);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cat.0 - 10.0 * s, Y: cat.1 - 3.0 * s }, radiusX: 8.0 * s, radiusY: 7.0 * s }, &cb);
        }
    })?;
    add_tactile_paper_grain(&mut art, w, h, 3.0);

    let (mw, mh) = (320u32, 180u32);
    let mut mask = vec![0u8; (mw * mh * 4) as usize];
    for py in 0..mh {
        let v = (py as f32 + 0.5) / mh as f32;
        for px in 0..mw {
            let u = (px as f32 + 0.5) / mw as f32;
            let idx = ((py * mw + px) * 4) as usize;
            let d_center = (((u - 0.50) * 1.42).powi(2) + ((v - 0.52) * 1.12).powi(2)).sqrt();
            let in_room = ((0.52 - d_center) / 0.24).clamp(0.0, 1.0);
            let dlamp = (((u - 0.42) * 1.77).powi(2) + (v - 0.44).powi(2)).sqrt();
            let lamp_g = (-dlamp * dlamp * 14.0).exp() * in_room;
            let dwin = (((u - 0.59) * 1.77).powi(2) + (v - 0.38).powi(2)).sqrt();
            let win_g = (-dwin * dwin * 18.0).exp() * in_room;
            mask[idx] = (in_room * 255.0) as u8;
            mask[idx + 1] = (lamp_g * 255.0) as u8;
            mask[idx + 2] = (win_g * 255.0) as u8;
            mask[idx + 3] = 255;
        }
    }
    Ok((art, w, h, mask, mw, mh))
}

// ============================================================================
// 5. 16-BIT NOODLE ALLEY (Hand-Dithered Pixel Art Masterpiece 320x180)
// ============================================================================
pub fn bake_pixel_neon_alley_hd() -> (Vec<u8>, u32, u32, Vec<u8>, u32, u32) {
    let (w, h) = (320u32, 180u32);
    let mut art = vec![0u8; (w * h * 4) as usize];
    let mut mask = vec![0u8; (w * h * 4) as usize];

    let set_px = |buf: &mut [u8], x: i32, y: i32, hex: u32| {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            return;
        }
        let i = ((y as u32 * w + x as u32) * 4) as usize;
        buf[i] = ((hex >> 16) & 0xFF) as u8;
        buf[i + 1] = ((hex >> 8) & 0xFF) as u8;
        buf[i + 2] = (hex & 0xFF) as u8;
        buf[i + 3] = 255;
    };
    let fill_r = |buf: &mut [u8], x0: i32, y0: i32, x1: i32, y1: i32, hex: u32| {
        for y in y0..y1 {
            for x in x0..x1 {
                set_px(buf, x, y, hex);
            }
        }
    };
    let fill_brick = |buf: &mut [u8], x0: i32, y0: i32, x1: i32, y1: i32, c_a: u32, c_b: u32, c_m: u32| {
        for y in y0..y1 {
            for x in x0..x1 {
                let row = y / 4;
                let off = (row & 1) * 4;
                let is_m = (y % 4 == 0) || ((x + off) % 8 == 0);
                let col = if is_m { c_m } else if ((x / 8 + row) & 1) == 0 { c_a } else { c_b };
                set_px(buf, x, y, col);
            }
        }
    };

    for y in 0..128i32 {
        let t = y as f32 / 128.0;
        for x in 0..w as i32 {
            let bayer = (((x & 1) + ((y & 1) << 1)) as f32) * 0.045;
            let r = (10.0 + (t + bayer) * 28.0).min(52.0) as u8;
            let g = (10.0 + (t + bayer) * 20.0).min(38.0) as u8;
            let b = (28.0 + (t + bayer) * 46.0).min(88.0) as u8;
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            art[i] = r;
            art[i + 1] = g;
            art[i + 2] = b;
            art[i + 3] = 255;
        }
    }
    for &(bx, bw, bh, hi) in &[
        (88, 28, 84, 0x3898C8), (118, 24, 68, 0xD84898), (144, 34, 96, 0x42D4E8),
        (180, 26, 76, 0xF09C42), (204, 24, 62, 0x7462E0),
    ] {
        fill_r(&mut art, bx, 128 - bh, bx + bw, 128, 0x16162A);
        fill_r(&mut art, bx, 128 - bh, bx + 2, 128, 0x242642);
        fill_r(&mut art, bx + bw / 2, 114 - bh, bx + bw / 2 + 1, 128 - bh, 0x2C2E4A);
        set_px(&mut art, bx + bw / 2, 113 - bh, 0xFF3850);
        for wy in (132 - bh..118).step_by(5) {
            for wx in (bx + 4..bx + bw - 3).step_by(4) {
                if ((wx * 13 + wy * 7) % 5) == 0 {
                    set_px(&mut art, wx, wy, hi);
                    set_px(&mut art, wx + 1, wy, hi);
                }
            }
        }
    }

    fill_brick(&mut art, 0, 0, 86, 128, 0x1D1B30, 0x222038, 0x141222);
    fill_r(&mut art, 86, 0, 92, 128, 0x2C2846);
    fill_r(&mut art, 85, 0, 86, 128, 0x4A3264);
    fill_r(&mut art, 6, 0, 9, 126, 0x363A54);
    for fy in [34, 62, 88] {
        fill_r(&mut art, 10, fy, 74, fy + 2, 0x0E0F1A);
        for rx in (12..72).step_by(6) {
            fill_r(&mut art, rx, fy - 7, rx + 1, fy, 0x121422);
        }
        fill_r(&mut art, 10, fy - 7, 74, fy - 6, 0x282C44);
    }
    for &(wy, c1, c2) in &[(14, 0x3C6890, 0xFF60A8), (42, 0xFFBC5A, 0x24304C), (68, 0x364A6C, 0x60D8FF)] {
        fill_r(&mut art, 14, wy, 36, wy + 15, 0x10101C);
        fill_r(&mut art, 16, wy + 2, 34, wy + 13, c1);
        fill_r(&mut art, 24, wy + 2, 26, wy + 13, 0x181828);
        fill_r(&mut art, 44, wy, 66, wy + 15, 0x10101C);
        fill_r(&mut art, 46, wy + 2, 64, wy + 13, c2);
        fill_r(&mut art, 68, wy + 6, 82, wy + 16, 0x383E54);
        fill_r(&mut art, 70, wy + 8, 76, wy + 14, 0x181C28);
    }
    for &(vx, glow) in &[(14, 0x6CF2FF), (46, 0xFFE27A)] {
        fill_r(&mut art, vx, 90, vx + 28, 128, 0x202C42);
        fill_r(&mut art, vx + 2, 92, vx + 26, 113, glow);
        for row in 0..3 {
            let cy = 94 + row * 6;
            fill_r(&mut art, vx + 3, cy + 4, vx + 25, cy + 5, 0x223048);
            for cx in (vx + 4..vx + 24).step_by(4) {
                set_px(&mut art, cx, cy + 1, if ((cx + row) & 1) == 0 { 0xFF5278 } else { 0x44A8FF });
                set_px(&mut art, cx + 1, cy + 2, 0xFFFFFF);
            }
        }
        fill_r(&mut art, vx + 4, 117, vx + 24, 123, 0x101624);
    }

    fill_r(&mut art, 70, 28, 76, 30, 0x424662);
    fill_r(&mut art, 70, 72, 76, 74, 0x424662);
    fill_r(&mut art, 75, 20, 102, 82, 0x380E34);
    fill_r(&mut art, 77, 22, 100, 80, 0xFF3CA8);
    fill_r(&mut art, 79, 24, 98, 78, 0x260A24);
    fill_r(&mut art, 82, 28, 95, 30, 0x70F8FF);
    fill_r(&mut art, 84, 30, 93, 34, 0x48D8FF);
    for sy in (39..74).step_by(9) {
        fill_r(&mut art, 83, sy, 94, sy + 2, 0xFFE0F6);
        fill_r(&mut art, 87, sy, 90, sy + 6, 0xFF70CA);
        fill_r(&mut art, 84, sy + 4, 93, sy + 5, 0xFF50B8);
    }

    fill_brick(&mut art, 218, 0, 320, 82, 0x201B2E, 0x262036, 0x14101E);
    fill_r(&mut art, 214, 0, 219, 128, 0x302A44);
    fill_r(&mut art, 198, 18, 220, 76, 0x3C220E);
    fill_r(&mut art, 200, 20, 218, 74, 0xFFB844);
    fill_r(&mut art, 202, 22, 216, 72, 0x2A1608);
    for sy in (27..66).step_by(9) {
        fill_r(&mut art, 205, sy, 213, sy + 2, 0xFFF4C8);
        fill_r(&mut art, 208, sy, 210, sy + 6, 0xFFC258);
    }
    for ty in 74..83 {
        let x0 = 212 + (82 - ty);
        for tx in x0..320 {
            let rib = if ((tx + ty) % 5) == 0 { 0x3E344E } else { 0x262034 };
            set_px(&mut art, tx, ty, rib);
        }
    }
    fill_r(&mut art, 220, 83, 316, 128, 0xFFE296);
    fill_r(&mut art, 220, 83, 316, 98, 0xFFD076);
    fill_r(&mut art, 224, 96, 312, 98, 0x7A482A);
    for bx in (228..308).step_by(7) {
        fill_r(&mut art, bx, 91, bx + 3, 96, if (bx & 2) == 0 { 0x52A872 } else { 0xC85244 });
    }
    fill_r(&mut art, 220, 83, 316, 95, 0xA82838);
    for nx in (222..312).step_by(18) {
        fill_r(&mut art, nx + 15, 84, nx + 18, 95, 0xFFD076);
        fill_r(&mut art, nx + 5, 87, nx + 10, 91, 0xFFF2D6);
        fill_r(&mut art, nx + 6, 88, nx + 9, 90, 0xA82838);
    }
    fill_r(&mut art, 220, 111, 316, 115, 0x7E4E30);
    fill_r(&mut art, 220, 115, 316, 128, 0x482B1E);
    for &sx in &[236, 264, 292] {
        fill_r(&mut art, sx - 5, 108, sx + 5, 111, 0xFFF6E6);
        fill_r(&mut art, sx - 4, 107, sx + 4, 108, 0xE86240);
        fill_r(&mut art, sx - 5, 119, sx + 5, 121, 0x986442);
        fill_r(&mut art, sx - 3, 121, sx - 2, 128, 0x362018);
        fill_r(&mut art, sx + 2, 121, sx + 3, 128, 0x362018);
    }

    for x in 90..216i32 {
        let f = (x - 90) as f32 / 126.0;
        let sag1 = 16 + ((f * PI).sin() * 14.0) as i32;
        let sag2 = 34 + ((f * PI).sin() * 16.0) as i32;
        set_px(&mut art, x, sag1, 0x10101C);
        set_px(&mut art, x, sag2, 0x10101C);
    }
    for &(lx, ly) in &[(108, 43), (132, 48), (158, 50), (184, 46)] {
        fill_r(&mut art, lx - 4, ly, lx + 5, ly + 11, 0xFF4C34);
        fill_r(&mut art, lx - 2, ly + 2, lx + 3, ly + 9, 0xFFDA78);
        fill_r(&mut art, lx - 3, ly - 1, lx + 4, ly, 0x18121E);
        fill_r(&mut art, lx - 3, ly + 11, lx + 4, ly + 12, 0x18121E);
        fill_r(&mut art, lx - 4, ly + 4, lx + 5, ly + 5, 0xD23026);
        fill_r(&mut art, lx - 4, ly + 8, lx + 5, ly + 9, 0xD23026);
    }

    for y in 128..h as i32 {
        let src_y = (127 - ((y - 128) * 3 / 4)).max(16);
        for x in 0..w as i32 {
            let si = ((src_y as u32 * w + x as u32) * 4) as usize;
            let di = ((y as u32 * w + x as u32) * 4) as usize;
            let cobble = if ((x / 7 + (y / 3)) & 1) == 0 { 0.84 } else { 1.0 };
            let puddle = (((x - 155) as f32 / 58.0).powi(2) + ((y - 154) as f32 / 14.0).powi(2)) < 1.0;
            let refl = if puddle { 0.72 } else { 0.44 };
            art[di] = ((art[si] as f32 * refl + 10.0) * cobble).min(255.0) as u8;
            art[di + 1] = ((art[si + 1] as f32 * refl + 9.0) * cobble).min(255.0) as u8;
            art[di + 2] = ((art[si + 2] as f32 * (refl + 0.10) + 18.0) * cobble).min(255.0) as u8;
            art[di + 3] = 255;
        }
    }

    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let r = art[i] as f32 / 255.0;
            let g = art[i + 1] as f32 / 255.0;
            let b = art[i + 2] as f32 / 255.0;
            let lum = r * 0.3 + g * 0.59 + b * 0.11;
            let road = if y >= 128 { 255 } else { 0 };
            let neon = ((lum - 0.44).max(0.0) * 2.4).clamp(0.0, 1.0);
            let depth = if x < 92 || x > 214 { 0.92 } else if y >= 128 { 0.82 } else { 0.22 };
            mask[i] = road;
            mask[i + 1] = (neon * 255.0) as u8;
            mask[i + 2] = (depth * 255.0) as u8;
            mask[i + 3] = 255;
        }
    }
    (art, w, h, mask, w, h)
}

// ============================================================================
// 6. SKELETON HOROLOGY CALIBRE (4K UHD Haute Horlogerie Perlage, Bridges & Blued Screws)
// ============================================================================
pub fn bake_skeleton_horology_plate_hd(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = hd_dims(high_res);

    let mut art = render_d2d_to_rgba(w, h, |d2d, rt, dw, wf, hf| unsafe {
        let s = hf / 720.0;
        fill_linear_rect(
            rt,
            D2D_RECT_F { left: 0.0, top: 0.0, right: wf, bottom: hf },
            (0.0, 0.0),
            (wf, hf),
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x1E212A, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.5, color: rgb_f(0x12151C, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x0A0C11, 1.0) },
            ],
        );
        let stripe_w = wf / 26.0;
        for s_idx in 0..26 {
            let x0 = s_idx as f32 * stripe_w;
            fill_linear_rect(
                rt,
                D2D_RECT_F { left: x0, top: 0.0, right: x0 + stripe_w, bottom: hf },
                (x0, 0.0),
                (x0 + stripe_w, 0.0),
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFFFFFF, 0.065) },
                    D2D1_GRADIENT_STOP { position: 0.45, color: rgb_f(0x000000, 0.12) },
                    D2D1_GRADIENT_STOP { position: 0.94, color: rgb_f(0xFFFFFF, 0.03) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x000000, 0.25) },
                ],
            );
        }

        if let Ok(prl) = rt.CreateSolidColorBrush(&rgb_f(0xB8C4D8, 0.055), None) {
            for ry in 0..14 {
                for rx in 0..24 {
                    let px = (rx as f32 + (ry % 2) as f32 * 0.5) * (wf / 22.0);
                    let py = ry as f32 * (hf / 13.0);
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: hf * 0.032, radiusY: hf * 0.032 }, &prl, 1.0 * s, None);
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: hf * 0.018, radiusY: hf * 0.018 }, &prl, 0.8 * s, None);
                }
            }
        }

        for &(cx, cy, r) in &[
            (0.50f32, 0.50f32, 0.34f32), (0.28, 0.44, 0.21), (0.72, 0.46, 0.225),
            (0.36, 0.72, 0.165), (0.64, 0.72, 0.160),
        ] {
            fill_radial_ellipse(rt, wf * cx, hf * cy, hf * r, hf * r, &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x05060A, 0.90) },
                D2D1_GRADIENT_STOP { position: 0.86, color: rgb_f(0x0A0C12, 0.84) },
                D2D1_GRADIENT_STOP { position: 0.97, color: rgb_f(0xE0B078, 0.38) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x0A0C12, 0.0) },
            ]);
        }

        let left_bridge = [
            (wf * 0.08, hf * 0.16), (wf * 0.34, hf * 0.14), (wf * 0.38, hf * 0.24),
            (wf * 0.24, hf * 0.30), (wf * 0.18, hf * 0.62), (wf * 0.30, hf * 0.82),
            (wf * 0.14, hf * 0.86), (wf * 0.06, hf * 0.52),
        ];
        let right_bridge = [
            (wf * 0.92, hf * 0.16), (wf * 0.66, hf * 0.14), (wf * 0.62, hf * 0.24),
            (wf * 0.76, hf * 0.32), (wf * 0.82, hf * 0.62), (wf * 0.70, hf * 0.82),
            (wf * 0.86, hf * 0.86), (wf * 0.94, hf * 0.52),
        ];
        fill_poly_shadowed(d2d, rt, &left_bridge, rgb_f(0x242834, 0.94), rgb_f(0xE6C28E, 0.78), 4.0, 5.0, s);
        fill_poly_shadowed(d2d, rt, &right_bridge, rgb_f(0x242834, 0.94), rgb_f(0xE6C28E, 0.78), -4.0, 5.0, s);

        for &(sx, sy, is_ruby) in &[
            (0.13f32, 0.22f32, false), (0.31, 0.19, false), (0.12, 0.52, true), (0.18, 0.79, false),
            (0.87, 0.22, false), (0.69, 0.19, false), (0.88, 0.52, true), (0.82, 0.79, false),
        ] {
            let px = wf * sx;
            let py = hf * sy;
            let r = hf * 0.017;
            if is_ruby {
                if let Ok(gold) = rt.CreateSolidColorBrush(&rgb_f(0xE2B264, 1.0), None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: r * 1.25, radiusY: r * 1.25 }, &gold);
                }
                fill_radial_ellipse(rt, px - 2.0 * s, py - 2.0 * s, r * 0.88, r * 0.88, &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0xFF70A8, 1.0) },
                    D2D1_GRADIENT_STOP { position: 0.45, color: rgb_f(0xC81048, 1.0) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x3E0416, 1.0) },
                ]);
            } else {
                fill_radial_ellipse(rt, px - 2.0 * s, py - 2.0 * s, r, r, &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(0x66A8FF, 1.0) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgb_f(0x1B4C9C, 1.0) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(0x0B1E42, 1.0) },
                ]);
                if let Ok(slot) = rt.CreateSolidColorBrush(&rgb_f(0x060C18, 0.92), None) {
                    let ang = sx * 9.0;
                    rt.DrawLine(
                        Vector2 { X: px - ang.cos() * r * 0.82, Y: py - ang.sin() * r * 0.82 },
                        Vector2 { X: px + ang.cos() * r * 0.82, Y: py + ang.sin() * r * 0.82 },
                        &slot,
                        2.0 * s,
                        None,
                    );
                }
            }
        }

        let cx = wf * 0.50;
        let cy = hf * 0.50;
        let ch_r = hf * 0.455;
        if let Ok(ch_br) = rt.CreateSolidColorBrush(&rgb_f(0xD8B47C, 0.42), None) {
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: ch_r, radiusY: ch_r }, &ch_br, 1.4 * s, None);
            for i in 0..60 {
                let a = (i as f32 / 60.0) * TAU;
                let len = (if i % 5 == 0 { 12.0 } else { 5.0 }) * s;
                rt.DrawLine(
                    Vector2 { X: cx + a.cos() * (ch_r - len), Y: cy + a.sin() * (ch_r - len) },
                    Vector2 { X: cx + a.cos() * ch_r, Y: cy + a.sin() * ch_r },
                    &ch_br,
                    (if i % 5 == 0 { 1.8 } else { 0.9 }) * s,
                    None,
                );
            }
        }
        if let Some(tf) = make_tf(dw, w!("Cascadia Mono"), hf * 0.014, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
            draw_txt(rt, "CALIBRE 8K  •  42 RUBIS  •  CHRONOMETRE", &tf, D2D_RECT_F { left: wf * 0.30, top: hf * 0.06, right: wf * 0.70, bottom: hf * 0.10 }, rgb_f(0xE2C088, 0.62));
        }
    })?;
    add_tactile_paper_grain(&mut art, w, h, 3.0);
    let mask = vec![128u8; 16 * 16 * 4];
    Ok((art, w, h, mask, 16, 16))
}

// ============================================================================
// 7. 3D SOLAR SYSTEM TELEMETRY HUD FRAME (4K Crisp Corner Reticles — Zero Label Overlap!)
// ============================================================================
pub fn bake_solar_orrery_atlas_hd(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = hd_dims(high_res);

    let art = render_d2d_to_rgba(w, h, |_d2d, rt, dw, wf, hf| unsafe {
        let s = hf / 720.0;
        rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

        // Subtle aerospace corner brackets + crisp top-left mission telemetry legend
        if let Ok(br) = rt.CreateSolidColorBrush(&rgb_f(0x7EC8FF, 0.42), None) {
            let sw = 1.6 * s;
            rt.DrawLine(Vector2 { X: wf * 0.025, Y: hf * 0.045 }, Vector2 { X: wf * 0.025, Y: hf * 0.125 }, &br, sw, None);
            rt.DrawLine(Vector2 { X: wf * 0.025, Y: hf * 0.045 }, Vector2 { X: wf * 0.115, Y: hf * 0.045 }, &br, sw, None);
            rt.DrawLine(Vector2 { X: wf * 0.975, Y: hf * 0.045 }, Vector2 { X: wf * 0.975, Y: hf * 0.125 }, &br, sw, None);
            rt.DrawLine(Vector2 { X: wf * 0.975, Y: hf * 0.045 }, Vector2 { X: wf * 0.885, Y: hf * 0.045 }, &br, sw, None);
        }
        if let Some(tf_hdr) = make_tf(dw, w!("Cascadia Mono"), hf * 0.0132, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
            draw_txt(
                rt,
                "3D HELIOCENTRIC SOLAR SYSTEM  •  MOVE CURSOR TO TILT 3D CAMERA  •  CLICK ANY PLANET",
                &tf_hdr,
                D2D_RECT_F { left: wf * 0.036, top: hf * 0.056, right: wf * 0.80, bottom: hf * 0.090 },
                rgb_f(0x98CCFF, 0.68),
            );
        }
    })?;
    let mask = vec![128u8; 16 * 16 * 4];
    Ok((art, w, h, mask, 16, 16))
}
