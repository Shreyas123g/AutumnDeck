//! Photorealistic Per-Pixel 3D PBR Material Bakers for Artisan Collector Skins:
//!   - `TourbillonSkeleton` (512x512 multi-stepped brushed rose-gold bezel, Côtes de Genève cavity & AO)
//!   - `VacuumTubeVuPlayer` (512x378 ray-shaded 12AX7 glass tubes, chrome getter, orange deck bounce,
//!     brushed titanium chassis, transformer block, hex bolts, isolation feet & backlit VU housings)
//!   - `SapphireComplicationRings` (256x256 anisotropic brushed-titanium stepped bezel, sunburst
//!     obsidian dial, 60 precision ticks & domed sapphire crystal glare)
//!
//! Bitmaps are baked lazily once per `(render_target, accent_rgb, kind)` into a bounded thread-local
//! LRU cache and evicted automatically whenever `horology_pbr::evict_rt` / `evict_all` runs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use windows::core::Interface;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1RenderTarget, D2D1_BITMAP_PROPERTIES,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

#[cfg(not(test))]
const TOURB_TEX: u32 = 512;
#[cfg(test)]
const TOURB_TEX: u32 = 128;

#[cfg(not(test))]
const TUBE_W: u32 = 512;
#[cfg(not(test))]
const TUBE_H: u32 = 378;
#[cfg(test)]
const TUBE_W: u32 = 128;
#[cfg(test)]
const TUBE_H: u32 = 94;

#[cfg(not(test))]
const SAPPHIRE_TEX: u32 = 256;
#[cfg(test)]
const SAPPHIRE_TEX: u32 = 96;

const MAX_CACHE_ENTRIES: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ArtisanBakedKind {
    TourbillonBase,
    VacuumTubeChassis,
    SapphireDial,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CacheKey {
    rt_ptr: usize,
    accent_rgb: u32,
    kind: ArtisanBakedKind,
}

struct CachedBmp {
    bmp: ID2D1Bitmap,
    last_used: u64,
}

struct ArtisanPbrCache {
    entries: HashMap<CacheKey, CachedBmp>,
    stamp: u64,
}

impl ArtisanPbrCache {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            stamp: 0,
        }
    }

    fn next_stamp(&mut self) -> u64 {
        self.stamp = self.stamp.wrapping_add(1);
        self.stamp
    }

    fn get(&mut self, key: CacheKey) -> Option<ID2D1Bitmap> {
        if self.entries.contains_key(&key) {
            let st = self.next_stamp();
            if let Some(e) = self.entries.get_mut(&key) {
                e.last_used = st;
                return Some(e.bmp.clone());
            }
        }
        None
    }

    fn insert(&mut self, key: CacheKey, bmp: ID2D1Bitmap) {
        let st = self.next_stamp();
        if !self.entries.contains_key(&key) && self.entries.len() >= MAX_CACHE_ENTRIES {
            if let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.last_used)
                .map(|(&k, _)| k)
            {
                self.entries.remove(&oldest);
            }
        }
        self.entries.insert(key, CachedBmp { bmp, last_used: st });
    }
}

thread_local! {
    static ARTISAN_PBR_CACHE: RefCell<ArtisanPbrCache> = RefCell::new(ArtisanPbrCache::new());
}

pub fn evict_rt(rt: &ID2D1RenderTarget) {
    let rt_ptr = rt.as_raw() as usize;
    ARTISAN_PBR_CACHE.with(|c| {
        if let Ok(mut cache) = c.try_borrow_mut() {
            cache.entries.retain(|k, _| k.rt_ptr != rt_ptr);
        }
    });
}

pub fn evict_all() {
    ARTISAN_PBR_CACHE.with(|c| {
        if let Ok(mut cache) = c.try_borrow_mut() {
            cache.entries.clear();
        }
    });
}

#[inline]
fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp01((x - edge0) / (edge1 - edge0));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

#[inline]
fn rgb_f32(rgb: u32) -> [f32; 3] {
    [
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
    ]
}

#[inline]
fn pow4(x: f32) -> f32 {
    let x2 = x * x;
    x2 * x2
}

#[inline]
fn pow16(x: f32) -> f32 {
    let x4 = pow4(x);
    let x8 = x4 * x4;
    x8 * x8
}

#[inline]
fn hash21(x: f32, y: f32) -> f32 {
    let n = (x * 127.1 + y * 311.7).sin() * 43758.547;
    n - n.floor()
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn put_px_premul(buf: &mut [u8], idx: usize, r: f32, g: f32, b: f32, a: f32) {
    let aa = clamp01(a);
    let b8 = (clamp01(b) * aa * 255.0 + 0.5) as u8;
    let g8 = (clamp01(g) * aa * 255.0 + 0.5) as u8;
    let r8 = (clamp01(r) * aa * 255.0 + 0.5) as u8;
    let a8 = (aa * 255.0 + 0.5) as u8;
    buf[idx] = b8;
    buf[idx + 1] = g8;
    buf[idx + 2] = r8;
    buf[idx + 3] = a8;
}

#[inline]
fn blend_over(dst: [f32; 4], src_rgb: [f32; 3], src_a: f32) -> [f32; 4] {
    let sa = clamp01(src_a);
    if sa <= 0.0001 {
        return dst;
    }
    let out_a = sa + dst[3] * (1.0 - sa);
    if out_a <= 0.0001 {
        return [0.0; 4];
    }
    let inv = 1.0 / out_a;
    [
        (src_rgb[0] * sa + dst[0] * dst[3] * (1.0 - sa)) * inv,
        (src_rgb[1] * sa + dst[1] * dst[3] * (1.0 - sa)) * inv,
        (src_rgb[2] * sa + dst[2] * dst[3] * (1.0 - sa)) * inv,
        out_a,
    ]
}

/// Evaluates our 3-point luxury studio metallic BRDF for a given surface normal `(nx, ny, nz)`,
/// radial/conical angle `ang`, metallic albedo `base`, roughness-ish sheen, and brushed micro-grain.
#[inline]
fn shade_luxury_metal(
    nx: f32,
    ny: f32,
    nz: f32,
    ang: f32,
    base: [f32; 3],
    aniso_strength: f32,
    spec_boost: f32,
    grain: f32,
) -> [f32; 3] {
    let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(0.0001);
    let nx = nx * inv_len;
    let ny = ny * inv_len;
    let nz = nz * inv_len;

    // 3-point watch photography studio lighting
    // Key softbox at 10:30, warm bounce rim at 4:30, soft overhead fill
    let ndl1 = (nx * -0.58 + ny * -0.66 + nz * 0.48).max(0.0);
    let ndl2 = (nx * 0.64 + ny * 0.56 + nz * 0.52).max(0.0);
    let ndl3 = (ny * -0.25 + nz * 0.96).max(0.0);

    // Half-vectors with view V = (0, 0, 1)
    let h1 = (nx * -0.34 + ny * -0.38 + nz * 0.86).max(0.0);
    let h2 = (nx * 0.36 + ny * 0.32 + nz * 0.87).max(0.0);

    // Anisotropic conical butterfly reflection (classic lathe-turned Swiss watch bezel sheen)
    let butterfly = (2.0 * (ang + 0.72)).cos();
    let aniso_lobe = 0.5 + 0.5 * butterfly;
    let aniso_hot = pow4(aniso_lobe);
    // Rich dark brushed valleys (0.28) vs gleaming specular peaks (1.28) — never flat overexposed white!
    let aniso_env = mix(0.28, 1.26, aniso_lobe) + aniso_hot * 0.34 * aniso_strength;

    let diff = 0.14 + ndl1 * 0.52 + ndl2 * 0.28 + ndl3 * 0.16;
    let env_k = mix(diff, diff * aniso_env, aniso_strength);

    let spec_broad = pow4(h1) * 0.24 + pow4(h2) * 0.15;
    let spec_sharp = (pow16(h1) * 0.78 + pow16(h2) * 0.44) * spec_boost;

    let spec_col = [
        mix(base[0], 1.0, 0.66),
        mix(base[1], 0.97, 0.66),
        mix(base[2], 0.92, 0.66),
    ];

    let g = 1.0 + grain;
    let raw_r = base[0] * env_k * g + spec_col[0] * (spec_broad + spec_sharp);
    let raw_g = base[1] * env_k * g + spec_col[1] * (spec_broad + spec_sharp);
    let raw_b = base[2] * env_k * g + spec_col[2] * (spec_broad + spec_sharp);
    // Gentle filmic shoulder compression keeps brushed-metal highlights dimensional instead of flat clipping
    let tm = |v: f32| -> f32 {
        let vp = v.max(0.0);
        vp / (1.0 + vp * 0.28)
    };
    [tm(raw_r), tm(raw_g), tm(raw_b)]
}

unsafe fn upload_bgra_bitmap(
    rt: &ID2D1RenderTarget,
    w: u32,
    h: u32,
    pixels: &[u8],
) -> Option<ID2D1Bitmap> {
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    rt.CreateBitmap(
        D2D_SIZE_U { width: w, height: h },
        Some(pixels.as_ptr() as *const std::ffi::c_void),
        w * 4,
        &props,
    )
    .ok()
}

// =============================================================================
// 1. TOURBILLON SKELETON WATCH — 512x512 Per-Pixel 3D PBR Rose-Gold Case,
//    Multi-Stepped Bezel, Brushed Champagne Chapter Ring & Côtes de Genève Floor
// =============================================================================
fn bake_tourbillon_pixels(size: u32, accent_rgb: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (size * size * 4) as usize];
    let inv_half = 2.0 / size as f32;
    let aa_w = 2.2 / size as f32;

    // Rich brushed 18K rose-gold & warm satin champagne alloys derived smoothly from `accent_rgb`
    let acc = rgb_f32(accent_rgb);
    let rose_gold = mix3([0.74, 0.50, 0.39], acc, 0.45);
    let rose_dark = mix3([0.22, 0.12, 0.08], acc, 0.16);
    let champagne = mix3([0.76, 0.60, 0.49], acc, 0.32);

    // Radii normalized to 160.0 logical half-size:
    //   r_outer = 0.945 (151.2), bezel crown 0.862..0.930, groove 0.844..0.862,
    //   inner mirror flange 0.806..0.844, chapter ring 0.710..0.806, cavity < 0.710
    let r_case = 0.942f32;
    let r_groove_hi = 0.862f32;
    let r_groove_lo = 0.844f32;
    let r_flange_lo = 0.804f32;
    let r_chapter_lo = 0.708f32;

    for py in 0..size {
        let y = (py as f32 + 0.5) * inv_half - 1.0;
        for px in 0..size {
            let x = (px as f32 + 0.5) * inv_half - 1.0;
            let r = (x * x + y * y).sqrt();
            let ang = y.atan2(x);
            let idx = ((py * size + px) * 4) as usize;

            let mut out = [0.0f32; 4];

            // Soft grounded watch case drop shadow
            let sx = x - 0.012;
            let sy = y - 0.030;
            let sr = (sx * sx + sy * sy).sqrt();
            if sr < 0.995 {
                let sh_a = (1.0 - smoothstep(r_case - 0.03, 0.995, sr)) * 0.58;
                out = [0.02, 0.018, 0.015, sh_a];
            }

            if r > r_case + aa_w {
                put_px_premul(&mut buf, idx, out[0], out[1], out[2], out[3]);
                continue;
            }

            let cov_case = 1.0 - smoothstep(r_case - aa_w, r_case + aa_w, r);
            let (ux, uy) = if r > 1e-5 { (x / r, y / r) } else { (0.0, 0.0) };

            let rgb: [f32; 3] = if r >= r_groove_hi {
                // Outer stepped 3D brushed rose-gold bezel crown
                let t = clamp01((r - r_groove_hi) / (r_case - r_groove_hi));
                // Smooth arched bezel cross-section with crisp outer lip dropoff
                let dz = if t > 0.82 {
                    -2.4 * ((t - 0.82) / 0.18)
                } else {
                    -(t - 0.44) * 1.95
                };
                let lathe = (r * 460.0).sin() * 0.042 + (r * 190.0).cos() * 0.018;
                let base = if t > 0.86 {
                    mix3(rose_gold, rose_dark, (t - 0.86) / 0.14 * 0.55)
                } else {
                    rose_gold
                };
                let mut c = shade_luxury_metal(ux * -dz, uy * -dz, 1.0, ang, base, 0.72, 1.15, lathe);
                // Crisp outer dark rim edge AO
                let rim_ao = 1.0 - smoothstep(0.86, 1.0, t) * 0.42;
                // Inner lip highlight right above the machined step groove
                let inner_lip = (1.0 - smoothstep(0.0, 0.14, t)) * 0.18;
                c[0] = c[0] * rim_ao + inner_lip;
                c[1] = c[1] * rim_ao + inner_lip * 0.90;
                c[2] = c[2] * rim_ao + inner_lip * 0.78;
                c
            } else if r >= r_groove_lo {
                // Deep dark machined step channel separating outer case & inner bezel
                let t = clamp01((r - r_groove_lo) / (r_groove_hi - r_groove_lo));
                let v_shape = (t - 0.5).abs() * 2.0; // 0 at bottom of groove, 1 at lips
                let ao = mix(0.24, 0.76, v_shape * v_shape);
                let dz = (t - 0.5) * 3.2;
                let mut c = shade_luxury_metal(ux * -dz, uy * -dz, 1.0, ang, rose_gold, 0.55, 0.75, 0.0);
                c[0] *= ao;
                c[1] *= ao;
                c[2] *= ao;
                c
            } else if r >= r_flange_lo {
                // Inner mirror-polished stepped rose-gold bezel flange (slopes inward)
                let t = clamp01((r - r_flange_lo) / (r_groove_lo - r_flange_lo));
                let dz = mix(1.35, -0.45, t);
                let lathe = (r * 520.0).sin() * 0.025;
                let mut c = shade_luxury_metal(ux * -dz, uy * -dz, 1.0, ang, rose_gold, 0.78, 1.45, lathe);
                // Crisp bright polished inner edge catchlight
                let catch_hi = (1.0 - smoothstep(0.0, 0.22, t)) * 0.14;
                c[0] += catch_hi;
                c[1] += catch_hi * 0.90;
                c[2] += catch_hi * 0.80;
                c
            } else if r >= r_chapter_lo {
                // Satin radial-brushed champagne/rose-gold chapter ring
                let t = clamp01((r - r_chapter_lo) / (r_flange_lo - r_chapter_lo));
                let sun_grain = (ang * 220.0).sin() * 0.022 + (hash21(px as f32, py as f32) - 0.5) * 0.016;
                let dz = mix(0.28, 0.12, t);
                let mut c = shade_luxury_metal(ux * -dz, uy * -dz, 1.0, ang, champagne, 0.36, 0.45, sun_grain);
                // Soft inner wall shadow from the tall stepped flange above
                let outer_sh = 1.0 - smoothstep(0.84, 1.0, t) * 0.42;
                // Crisp dark beveled gold inner rim leading into the skeleton cavity
                let inner_bevel = smoothstep(0.0, 0.07, t);
                let inner_glint = (1.0 - smoothstep(0.05, 0.14, t)) * inner_bevel * 0.22;
                c[0] = c[0] * outer_sh * mix(0.45, 1.0, inner_bevel) + inner_glint;
                c[1] = c[1] * outer_sh * mix(0.42, 1.0, inner_bevel) + inner_glint * 0.88;
                c[2] = c[2] * outer_sh * mix(0.38, 1.0, inner_bevel) + inner_glint * 0.74;
                c
            } else {
                // Deep recessed skeleton movement cavity (brushed anthracite + Côtes de Genève)
                let stripes = ((x * 38.0).sin() * 0.5 + 0.5) * 0.032;
                let perlage = (((x * 19.0).sin() * (y * 19.0).cos()).abs()) * 0.018;
                let base_cav = [0.068 + stripes + perlage, 0.070 + stripes + perlage, 0.082 + stripes + perlage];
                // Deep ambient occlusion shadow cast by the tall inner chapter wall
                let wall_dist = (r_chapter_lo - r).max(0.0);
                let wall_ao = 1.0 - (-wall_dist * 24.0).exp() * 0.72;
                // Directional recessed shadow biased from top-left key light
                let dir_sh = 1.0 - clamp01((-x * 0.55 - y * 0.65) * 0.85) * smoothstep(0.50, r_chapter_lo, r) * 0.42;
                // Subtle machined brass inner movement mounting ring (`r = 0.655..0.704`)
                let ring_t = smoothstep(0.650, 0.665, r) * (1.0 - smoothstep(0.695, 0.708, r));
                let ring_col = shade_luxury_metal(ux * 0.5, uy * 0.5, 0.9, ang, mix3(rose_gold, [0.46, 0.44, 0.42], 0.55), 0.45, 0.6, 0.0);
                let mut c = mix3(base_cav, ring_col, ring_t * 0.68);
                c[0] *= wall_ao * dir_sh;
                c[1] *= wall_ao * dir_sh;
                c[2] *= wall_ao * dir_sh;
                c
            };

            out = blend_over(out, rgb, cov_case);
            put_px_premul(&mut buf, idx, out[0], out[1], out[2], out[3]);
        }
    }
    buf
}

// =============================================================================
// 2. VACUUM TUBE HI-FI AMPLIFIER — 512x378 Per-Pixel 3D PBR Chassis,
//    Transformer, Ray-Shaded 12AX7 Glass Tubes, Orange Deck Bounce & VU Housings
// =============================================================================
fn bake_vacuum_tube_pixels(w: u32, h: u32, accent_rgb: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let sx_scale = 320.0 / w as f32;
    let sy_scale = 236.0 / h as f32;
    let aa = sx_scale.max(sy_scale) * 1.25;

    let acc = rgb_f32(accent_rgb);
    let tungsten_hot = mix3([1.0, 0.44, 0.05], acc, 0.28);
    let tungsten_core = [1.0, 0.94, 0.76];
    let vu_cream_hi = mix3([1.0, 0.93, 0.78], acc, 0.14);
    let vu_amber_lo = mix3([0.82, 0.59, 0.28], acc, 0.30);

    let tube_xs = [92.0f32, 228.0f32];
    let amp_l = 8.0f32;
    let amp_t = 76.0f32;
    let amp_r = 312.0f32;
    let amp_b = 226.0f32;
    let amp_cx = (amp_l + amp_r) * 0.5;
    let amp_cy = (amp_t + amp_b) * 0.5;
    let amp_hw = (amp_r - amp_l) * 0.5;
    let amp_hh = (amp_b - amp_t) * 0.5;

    let bolts = [
        (amp_l + 11.5, amp_t + 12.5),
        (amp_r - 11.5, amp_t + 12.5),
        (amp_l + 11.5, amp_b - 11.5),
        (amp_r - 11.5, amp_b - 11.5),
    ];

    for py in 0..h {
        let ly = (py as f32 + 0.5) * sy_scale;
        for px in 0..w {
            let lx = (px as f32 + 0.5) * sx_scale;
            let idx = ((py * w + px) * 4) as usize;
            let mut out = [0.0f32; 4];

            // 1. Soft chassis ambient occlusion shadow on desktop
            let d_sh = sd_rounded_box(lx - amp_cx, ly - (amp_cy + 5.5), amp_hw + 3.0, amp_hh + 2.5, 13.0);
            if d_sh < 10.0 {
                let sh_a = (1.0 - smoothstep(-2.0, 9.5, d_sh)) * 0.52;
                out = [0.015, 0.014, 0.012, sh_a];
            }

            // 2. Machined audiophile isolation feet under bottom corners
            for fcx in [36.0f32, 284.0f32] {
                let fd = sd_rounded_box(lx - fcx, ly - 228.5, 16.0, 5.0, 2.2);
                if fd < aa {
                    let cov = 1.0 - smoothstep(-aa, aa, fd);
                    let fx = (lx - fcx) / 16.0;
                    let sheen = 0.14 + (1.0 - fx.abs()).max(0.0) * 0.18 + pow4((1.0 - (fx + 0.35).abs()).max(0.0)) * 0.25;
                    let fy_shade = mix(0.65, 1.0, clamp01((232.0 - ly) / 8.0));
                    out = blend_over(out, [sheen * fy_shade, sheen * fy_shade, (sheen + 0.02) * fy_shade], cov);
                }
            }

            // 3. Rear matte-black steel transformer housing behind tubes
            let d_xf = sd_rounded_box(lx - 160.0, ly - 46.0, 102.0, 35.0, 6.5);
            if d_xf < aa {
                let cov = 1.0 - smoothstep(-aa, aa, d_xf);
                let top_bevel = 1.0 - smoothstep(11.0, 20.0, ly);
                let ridge = (-((ly - 19.5) * 0.72).powi(2)).exp() * 0.22;
                let side_curve = 1.0 - pow4(((lx - 160.0) / 102.0).abs()) * 0.45;
                let grain = (hash21(px as f32, py as f32) - 0.5) * 0.015;
                let base_v = mix(0.095, 0.195, top_bevel) * side_curve + ridge + grain;
                // Subtle warm orange bounce on transformer walls behind each tube
                let mut glow_r = 0.0f32;
                for &tx in &tube_xs {
                    let dx = (lx - tx) / 36.0;
                    let dy = (ly - 58.0) / 26.0;
                    let d2 = dx * dx + dy * dy;
                    glow_r += (-d2 * 1.4).exp() * 0.28;
                }
                let col = [
                    base_v + tungsten_hot[0] * glow_r,
                    base_v + tungsten_hot[1] * glow_r * 0.62,
                    base_v + 0.008 + tungsten_hot[2] * glow_r * 0.25,
                ];
                out = blend_over(out, col, cov);
            }

            // 4. Twin 3D ray-shaded 12AX7 glass vacuum tubes (drawn behind front deck lip)
            for &tx in &tube_xs {
                let tw = 22.5f32;

                // Soft atmospheric warm tungsten aura radiating around glass bulb
                let adx = (lx - tx) / 46.0;
                let ady = (ly - 58.0) / 38.0;
                let ad2 = adx * adx + ady * ady;
                if ad2 < 1.2 {
                    let aura = (-ad2 * 2.8).exp() * 0.28;
                    out = blend_over(
                        out,
                        [tungsten_hot[0] * 1.15, tungsten_hot[1] * 0.72, tungsten_hot[2] * 0.20],
                        aura,
                    );
                }

                // Machined metallic tube socket ring at base (y = 71..81)
                let d_sock = sd_rounded_box(lx - tx, ly - 76.0, tw + 2.5, 5.2, 2.0);
                if d_sock < aa {
                    let cov = 1.0 - smoothstep(-aa, aa, d_sock);
                    let nx = clamp01(((lx - tx) / (tw + 2.5)) * 0.5 + 0.5) * 2.0 - 1.0;
                    let nz = (1.0 - nx * nx).max(0.01).sqrt();
                    let sc = shade_luxury_metal(nx, -0.15, nz, nx * 1.1, [0.46, 0.44, 0.42], 0.25, 0.9, 0.0);
                    let warm_rim = (-((ly - 72.5) * 0.45).powi(2)).exp() * 0.45;
                    out = blend_over(
                        out,
                        [
                            sc[0] + tungsten_hot[0] * warm_rim,
                            sc[1] + tungsten_hot[1] * warm_rim * 0.65,
                            sc[2] + tungsten_hot[2] * warm_rim * 0.22,
                        ],
                        cov,
                    );
                }

                // Glass tube silhouette (cylindrical body + smooth domed top + pinched tip)
                let tip_d = ((lx - tx) * (lx - tx) / 14.0 + (ly - 17.5) * (ly - 17.5) / 12.0).sqrt() - 1.0;
                let body_d = sd_rounded_box(lx - tx, ly - 49.0, tw, 31.0, 17.5);
                let d_glass = body_d.min(tip_d * 4.5);
                if d_glass < aa && ly <= 78.5 {
                    let cov = 1.0 - smoothstep(-aa, aa, d_glass);
                    let nx = ((lx - tx) / tw).clamp(-0.99, 0.99);
                    let nz = (1.0 - nx * nx).max(0.02).sqrt();
                    let fresnel = (1.0 - nz).powi(3);

                    // Dark translucent smoked interior glass background
                    let mut col = [0.06, 0.055, 0.052];
                    let mut g_alpha = 0.72 + fresnel * 0.26;

                    // Internal dark-grey perforated anode plate box (|x - tx| < 11.5, y = 32..67)
                    if (lx - tx).abs() < 11.8 && ly > 31.5 && ly < 67.5 {
                        let px_in = (lx - tx) / 11.8;
                        let rib = ((lx - tx).abs() - 5.0).abs() < 1.2;
                        let slot = (((ly - 35.0) * 0.55).sin() > 0.65) && (lx - tx).abs() < 6.0;
                        let plate_v = if slot {
                            0.12
                        } else if rib {
                            0.36
                        } else {
                            0.22 - px_in * 0.08
                        };
                        col = [plate_v, plate_v * 0.96, plate_v * 0.92];
                        g_alpha = 0.94;
                    }

                    // Upper & lower horizontal translucent mica insulator spacers inside tube
                    if (lx - tx).abs() < 16.5 && ((ly - 32.5).abs() < 1.3 || (ly - 66.5).abs() < 1.4) {
                        col = mix3(col, [0.58, 0.55, 0.50], 0.68);
                        g_alpha = 0.92;
                    }

                    // Internal metallic chrome support rods
                    if (((lx - tx).abs() - 13.5).abs() < 0.85) && ly > 28.0 && ly < 73.0 {
                        col = mix3(col, [0.76, 0.74, 0.70], 0.75);
                    }

                    // Intense molten-orange coiled tungsten filament glow (lower cathode + upper heater peek!)
                    let mut heat = 0.0f32;
                    // Primary bright lower filament coil cluster (y = 54..72)
                    let f1x = (lx - tx) / 8.8;
                    let f1y = (ly - 64.0) / 7.5;
                    let coil_wave = 0.78 + 0.22 * ((lx - tx) * 1.45).cos();
                    heat += (-((f1x * f1x) * 1.15 + (f1y * f1y) * 1.25)).exp() * 1.55 * coil_wave;
                    // Twin vertical glowing core filaments inside anode slots
                    for fx_off in [-3.4f32, 3.4f32] {
                        let dx = (lx - (tx + fx_off)) / 2.2;
                        let dy = clamp01((ly - 33.0) / 36.0);
                        let vert_env = smoothstep(0.0, 0.14, dy) * (1.0 - smoothstep(0.88, 1.0, dy));
                        heat += (-(dx * dx) * 1.6).exp() * vert_env * 0.72;
                    }
                    // Upper heater glow tip peeking above top mica spacer (y = 29..36)
                    let f2x = (lx - tx) / 6.2;
                    let f2y = (ly - 33.0) / 3.8;
                    heat += (-(f2x * f2x + f2y * f2y) * 1.5).exp() * 0.88;

                    if heat > 0.01 {
                        let h_mid = clamp01(heat);
                        let h_core = clamp01((heat - 0.62) * 1.75);
                        let emit = [
                            tungsten_hot[0] * h_mid * 1.35 + tungsten_core[0] * h_core * 0.95,
                            tungsten_hot[1] * h_mid * 0.92 + tungsten_core[1] * h_core * 0.90,
                            tungsten_hot[2] * h_mid * 0.32 + tungsten_core[2] * h_core * 0.65,
                        ];
                        col[0] += emit[0];
                        col[1] += emit[1];
                        col[2] += emit[2];
                        g_alpha = (g_alpha + h_mid * 0.28).min(0.99);
                    }

                    // Silvered metallic chrome getter flash across the top dome (y = 17..28)
                    let getter_t = (1.0 - smoothstep(21.5, 29.5, ly)) * (0.40 + 0.60 * (1.0 - nx * nx * 0.4));
                    if getter_t > 0.01 {
                        let g_ny = ((ly - 23.0) / 14.0).clamp(-0.9, 0.9);
                        let g_nz = (1.0 - (nx * nx + g_ny * g_ny).min(0.96)).sqrt();
                        let g_col = shade_luxury_metal(nx, g_ny, g_nz, ang_from(nx, g_ny), [0.38, 0.40, 0.44], 0.42, 1.15, 0.0);
                        col = mix3(col, g_col, getter_t * 0.78);
                        g_alpha = mix(g_alpha, 0.95, getter_t * 0.74);
                    }

                    // Razor-sharp vertical cylindrical glass specular highlights (left & right walls!)
                    let spec_l = (-((nx + 0.72) * 9.5).powi(2)).exp() * 0.82;
                    let spec_r = (-((nx - 0.78) * 11.0).powi(2)).exp() * 0.62;
                    let spec_l2 = (-((nx + 0.48) * 14.0).powi(2)).exp() * 0.22;
                    let rim_hi = fresnel * 0.52;
                    let glass_hi = spec_l + spec_r + spec_l2 + rim_hi;
                    col[0] += glass_hi;
                    col[1] += glass_hi * 0.98;
                    col[2] += glass_hi * 0.95;

                    out = blend_over(out, col, cov * clamp01(g_alpha + glass_hi * 0.35));
                }
            }

            // 5. Heavy Brushed Anodized Dark-Titanium Front Amplifier Chassis
            let d_amp = sd_rounded_box(lx - amp_cx, ly - amp_cy, amp_hw, amp_hh, 11.0);
            if d_amp < aa {
                let cov = 1.0 - smoothstep(-aa, aa, d_amp);
                let top_deck = 1.0 - smoothstep(amp_t + 5.0, amp_t + 10.5, ly);
                let grain_h = (ly * 2.85).sin() * 0.012 + (hash21(px as f32 * 0.25, py as f32) - 0.5) * 0.014;

                // Brushed dark charcoal titanium body gradient
                let y_norm = clamp01((ly - amp_t) / (amp_b - amp_t));
                let body_base = mix(0.145, 0.068, y_norm) + grain_h;
                let deck_base = mix(body_base, 0.24 + grain_h * 0.8, top_deck);
                let mut col = [deck_base, deck_base * 1.01, deck_base * 1.04];

                // Crisp horizontal bevel ridge where top deck meets front faceplate
                let deck_ridge = (-((ly - (amp_t + 8.5)) * 0.95).powi(2)).exp() * 0.14;
                col[0] += deck_ridge;
                col[1] += deck_ridge;
                col[2] += deck_ridge * 1.05;

                // Warm fiery orange light reflection pooling on the top aluminum deck below each tube!
                for &tx in &tube_xs {
                    let dx = (lx - tx) / 34.0;
                    let dy = (ly - (amp_t + 3.0)) / 9.5;
                    let pool = (-(dx * dx * 1.1 + dy * dy * 1.4)).exp() * (0.55 + 0.45 * top_deck);
                    col[0] += tungsten_hot[0] * pool * 0.85;
                    col[1] += tungsten_hot[1] * pool * 0.52;
                    col[2] += tungsten_hot[2] * pool * 0.14;
                }

                // Machined 3D outer metallic chamfer rim
                let edge_t = 1.0 - smoothstep(-2.4, -0.3, d_amp);
                let top_rim_bias = clamp01(1.0 - y_norm * 1.45);
                let rim_bright = mix(0.10, 0.44, top_rim_bias);
                col = mix3(col, [rim_bright, rim_bright * 1.02, rim_bright * 1.06], edge_t * 0.78);
                // Crisp outer dark border
                let outer_dark = smoothstep(-0.9, 0.0, d_amp);
                col = mix3(col, [0.03, 0.03, 0.035], outer_dark * 0.65);

                // 4 Photorealistic Machined Chrome Socket-Head Corner Bolts
                for &(bx, by) in &bolts {
                    let bdx = lx - bx;
                    let bdy = ly - by;
                    let br = (bdx * bdx + bdy * bdy).sqrt();
                    if br < 5.6 {
                        if br > 4.2 {
                            // Dark circular recessed counterbore shadow
                            let ao = smoothstep(4.2, 5.6, br);
                            col = mix3([0.02, 0.02, 0.025], col, ao);
                        } else if br > 1.75 {
                            // Conical chrome bolt flange with metallic specular
                            let bang = bdy.atan2(bdx);
                            let t_b = (br - 1.75) / 2.45;
                            let b_col = shade_luxury_metal(
                                (bdx / br) * (t_b - 0.4) * 1.6,
                                (bdy / br) * (t_b - 0.4) * 1.6,
                                1.0,
                                bang,
                                [0.58, 0.60, 0.64],
                                0.65,
                                1.25,
                                0.0,
                            );
                            let edge_aa = 1.0 - smoothstep(3.8, 4.25, br);
                            col = mix3(col, b_col, edge_aa);
                        } else {
                            // Dark recessed hex socket center
                            col = [0.05, 0.052, 0.06];
                        }
                    }
                }

                // Dual Recessed Vintage Warm-Cream Analog VU Meter Windows
                let vu_w = 114.0f32;
                let vu_h = 46.0f32;
                let vu_y = amp_t + 18.0;
                for &vx in &[32.0f32, 320.0 - 32.0 - vu_w] {
                    let vcx = vx + vu_w * 0.5;
                    let vcy = vu_y + vu_h * 0.5;
                    let d_vu = sd_rounded_box(lx - vcx, ly - vcy, vu_w * 0.5, vu_h * 0.5, 4.0);
                    if d_vu < 3.0 {
                        if d_vu > 0.0 {
                            // Recessed dark-metal outer bevel frame (bright lower lip catchlight!)
                            let is_bot = ly > vcy;
                            let bezel_v = if is_bot { 0.28 } else { 0.05 };
                            let f_t = 1.0 - smoothstep(0.0, 2.8, d_vu);
                            col = mix3(col, [bezel_v, bezel_v, bezel_v + 0.01], f_t * 0.85);
                        } else {
                            // Backlit vintage cream-amber meter face with tungsten top lamp + inner shadow!
                            let u_x = clamp01((lx - vx) / vu_w);
                            let u_y = clamp01((ly - vu_y) / vu_h);
                            let lamp_d = ((u_x - 0.5) * 1.15).powi(2) + ((u_y - 0.20) * 1.3).powi(2);
                            let lamp = (-lamp_d * 1.45).exp();
                            let mut vc = mix3(vu_amber_lo, vu_cream_hi, clamp01(lamp * 1.05));
                            // Recessed inner frame ambient occlusion shadow (heavier at top edge)
                            let top_ao = 1.0 - (1.0 - smoothstep(0.0, 0.22, u_y)) * 0.42;
                            let side_ao = 1.0 - (1.0 - smoothstep(0.0, 0.08, u_x.min(1.0 - u_x))) * 0.28;
                            let bot_ao = 1.0 - (1.0 - smoothstep(0.0, 0.10, 1.0 - u_y)) * 0.22;
                            let ao = top_ao * side_ao * bot_ao;
                            vc[0] *= ao;
                            vc[1] *= ao;
                            vc[2] *= ao;
                            // Subtle curved meter glass reflection streak across top-left
                            let glare = smoothstep(0.55, 0.0, u_x * 0.65 + u_y * 1.35) * 0.14;
                            vc[0] += glare;
                            vc[1] += glare * 0.98;
                            vc[2] += glare * 0.94;
                            col = vc;
                        }
                    }
                }

                // Recessed Album Art Well Bezel (x = 26..90, y = amp_t + 74..amp_t + 138)
                let d_cov = sd_rounded_box(lx - 58.0, ly - (amp_t + 106.0), 33.5, 33.5, 6.5);
                if d_cov < 2.2 && d_cov > -1.5 {
                    let is_bot = ly > amp_t + 106.0;
                    let b_v = if is_bot { 0.26 } else { 0.04 };
                    col = mix3(col, [b_v, b_v, b_v + 0.01], 0.80);
                }

                out = blend_over(out, col, cov);
            }

            put_px_premul(&mut buf, idx, out[0], out[1], out[2], out[3]);
        }
    }
    buf
}

#[inline]
fn ang_from(x: f32, y: f32) -> f32 {
    y.atan2(x)
}

// =============================================================================
// 3. SAPPHIRE COMPLICATIONS — 256x256 Per-Pixel 3D Anisotropic Brushed-Titanium
//    Stepped Watch Bezel, Sunburst Obsidian Dial, 60 Precision Ticks & Glass Glare
// =============================================================================
fn bake_sapphire_dial_pixels(size: u32, accent_rgb: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (size * size * 4) as usize];
    let inv_half = 2.0 / size as f32;
    let aa_w = 2.2 / size as f32;

    let acc = rgb_f32(accent_rgb);
    let ti_silver = [0.46, 0.48, 0.52];
    let maj_tick_col = mix3([0.84, 0.80, 0.72], acc, 0.38);
    let min_tick_col = [0.38, 0.40, 0.44];

    // Dial occupies r <= 0.895 inside [-1, 1] so drop shadow fits with zero clipping!
    let r_outer = 0.895f32;
    let r_bezel_in = 0.832f32;
    let r_lip_in = 0.812f32;

    for py in 0..size {
        let y = (py as f32 + 0.5) * inv_half - 1.0;
        for px in 0..size {
            let x = (px as f32 + 0.5) * inv_half - 1.0;
            let r = (x * x + y * y).sqrt();
            let ang = y.atan2(x);
            let idx = ((py * size + px) * 4) as usize;

            let mut out = [0.0f32; 4];

            // Soft grounded shadow underneath each sapphire dial
            let sx = x - 0.016;
            let sy = y - 0.044;
            let sr = (sx * sx + sy * sy).sqrt();
            if sr < 0.985 {
                let sh_a = (1.0 - smoothstep(r_outer - 0.04, 0.985, sr)) * 0.54;
                out = [0.015, 0.016, 0.02, sh_a];
            }

            if r > r_outer + aa_w {
                put_px_premul(&mut buf, idx, out[0], out[1], out[2], out[3]);
                continue;
            }

            let cov = 1.0 - smoothstep(r_outer - aa_w, r_outer + aa_w, r);
            let (ux, uy) = if r > 1e-5 { (x / r, y / r) } else { (0.0, 0.0) };

            let rgb = if r >= r_bezel_in {
                // Machined 3D brushed-titanium stepped bezel with crisp conical butterfly sheen
                let t = clamp01((r - r_bezel_in) / (r_outer - r_bezel_in));
                let dz = if t > 0.80 {
                    -2.5 * ((t - 0.80) / 0.20)
                } else {
                    -(t - 0.45) * 1.85
                };
                let lathe = (r * 340.0).sin() * 0.036;
                let mut c = shade_luxury_metal(ux * -dz, uy * -dz, 1.0, ang, ti_silver, 0.85, 1.35, lathe);
                // Crisp outer dark chamfer + gleaming inner bevel edge
                let rim_ao = 1.0 - smoothstep(0.82, 1.0, t) * 0.52;
                let inner_hi = (1.0 - smoothstep(0.0, 0.20, t)) * 0.24;
                c[0] = c[0] * rim_ao + inner_hi;
                c[1] = c[1] * rim_ao + inner_hi;
                c[2] = c[2] * rim_ao + inner_hi * 1.04;
                c
            } else if r >= r_lip_in {
                // Inner polished steel chamfer step down to sapphire crystal
                let t = clamp01((r - r_lip_in) / (r_bezel_in - r_lip_in));
                let mut c = shade_luxury_metal(ux * -1.4, uy * -1.4, 0.9, ang, ti_silver, 0.72, 1.1, 0.0);
                let ao = mix(0.26, 0.78, t);
                c[0] *= ao;
                c[1] *= ao;
                c[2] *= ao;
                c
            } else {
                // Dark charcoal radial-sunburst ceramic/sapphire dial face
                let sun = (2.0 * (ang + 0.65)).cos() * 0.5 + 0.5;
                let radial_vig = 1.0 - smoothstep(0.18, r_lip_in, r) * 0.56;
                let fine_sun = (ang * 180.0).sin() * 0.008;
                let v = (0.105 + sun * 0.055) * radial_vig + 0.038 + fine_sun;
                let mut c = [v, v * 1.02, v * 1.08];

                // Recessed bezel wall ambient occlusion ring
                let wall_ao = 1.0 - smoothstep(r_lip_in - 0.075, r_lip_in, r) * 0.58;
                c[0] *= wall_ao;
                c[1] *= wall_ao;
                c[2] *= wall_ao;

                // 60 precision outer graduation ticks baked smoothly at full resolution
                if r >= 0.725 && r <= 0.804 {
                    let a_pos = (ang + PI * 0.5).rem_euclid(TAU);
                    let tick_f = a_pos / TAU * 60.0;
                    let nearest = tick_f.round();
                    let tick_idx = (nearest as i32).rem_euclid(60);
                    let is_maj = tick_idx % 5 == 0;
                    let ang_dist = (tick_f - nearest).abs() * (TAU / 60.0) * r;
                    let half_w = if is_maj { 0.0085 } else { 0.0046 };
                    let r_start = if is_maj { 0.735 } else { 0.764 };
                    let r_end = 0.800;
                    if r >= r_start - aa_w && r <= r_end + aa_w {
                        let tw = 1.0 - smoothstep(half_w - aa_w * 0.6, half_w + aa_w * 0.6, ang_dist);
                        let tr = smoothstep(r_start - aa_w, r_start + aa_w, r)
                            * (1.0 - smoothstep(r_end - aa_w, r_end + aa_w, r));
                        let tk_a = tw * tr * if is_maj { 0.88 } else { 0.54 };
                        let tk_col = if is_maj { maj_tick_col } else { min_tick_col };
                        c = mix3(c, tk_col, tk_a);
                    }
                }

                // Domed sapphire crystal AR optical reflection (curved upper-left sweep)
                let diag = -(x * 0.66 + y * 0.75);
                let dome_hi = smoothstep(0.10, 0.72, diag) * smoothstep(0.32, 0.78, r) * 0.14;
                let rim_glare = smoothstep(0.68, 0.785, r) * smoothstep(-0.1, 0.85, diag) * 0.18;
                let g_add = dome_hi + rim_glare;
                c[0] += g_add * 0.95;
                c[1] += g_add * 0.98;
                c[2] += g_add * 1.04;
                c
            };

            out = blend_over(out, rgb, cov);
            put_px_premul(&mut buf, idx, out[0], out[1], out[2], out[3]);
        }
    }
    buf
}

unsafe fn get_or_bake(
    rt: &ID2D1RenderTarget,
    accent_rgb: u32,
    kind: ArtisanBakedKind,
) -> Option<ID2D1Bitmap> {
    let key = CacheKey {
        rt_ptr: rt.as_raw() as usize,
        accent_rgb,
        kind,
    };
    if let Some(bmp) = ARTISAN_PBR_CACHE.with(|c| c.try_borrow_mut().ok().and_then(|mut m| m.get(key))) {
        return Some(bmp);
    }
    let (w, h, pixels) = match kind {
        ArtisanBakedKind::TourbillonBase => {
            #[cfg(test)]
            let sz = if std::env::var_os("AUTUMNDECK_DUMP_HOROLOGY_BMP").is_some() { 512 } else { TOURB_TEX };
            #[cfg(not(test))]
            let sz = TOURB_TEX;
            (sz, sz, bake_tourbillon_pixels(sz, accent_rgb))
        }
        ArtisanBakedKind::VacuumTubeChassis => {
            #[cfg(test)]
            let (tw, th) = if std::env::var_os("AUTUMNDECK_DUMP_HOROLOGY_BMP").is_some() { (512, 378) } else { (TUBE_W, TUBE_H) };
            #[cfg(not(test))]
            let (tw, th) = (TUBE_W, TUBE_H);
            (tw, th, bake_vacuum_tube_pixels(tw, th, accent_rgb))
        }
        ArtisanBakedKind::SapphireDial => {
            #[cfg(test)]
            let sz = if std::env::var_os("AUTUMNDECK_DUMP_HOROLOGY_BMP").is_some() { 256 } else { SAPPHIRE_TEX };
            #[cfg(not(test))]
            let sz = SAPPHIRE_TEX;
            (sz, sz, bake_sapphire_dial_pixels(sz, accent_rgb))
        }
    };
    let bmp = upload_bgra_bitmap(rt, w, h, &pixels)?;
    ARTISAN_PBR_CACHE.with(|c| {
        if let Ok(mut m) = c.try_borrow_mut() {
            m.insert(key, bmp.clone());
        }
    });
    Some(bmp)
}

pub(super) unsafe fn get_tourbillon_base_bitmap(
    rt: &ID2D1RenderTarget,
    accent_rgb: u32,
) -> Option<ID2D1Bitmap> {
    get_or_bake(rt, accent_rgb, ArtisanBakedKind::TourbillonBase)
}

pub(super) unsafe fn get_vacuum_tube_chassis_bitmap(
    rt: &ID2D1RenderTarget,
    accent_rgb: u32,
) -> Option<ID2D1Bitmap> {
    get_or_bake(rt, accent_rgb, ArtisanBakedKind::VacuumTubeChassis)
}

pub(super) unsafe fn get_sapphire_dial_bitmap(
    rt: &ID2D1RenderTarget,
    accent_rgb: u32,
) -> Option<ID2D1Bitmap> {
    get_or_bake(rt, accent_rgb, ArtisanBakedKind::SapphireDial)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artisan_pbr_bakers_produce_rich_non_empty_shaded_pixels() {
        let t_px = bake_tourbillon_pixels(128, 0xD8A77A);
        let non_zero_t = t_px.chunks_exact(4).filter(|p| p[3] > 200).count();
        assert!(non_zero_t > 8_000, "Tourbillon PBR must cover full watch case");

        let v_px = bake_vacuum_tube_pixels(128, 94, 0xFFAE42);
        let warm_glow = v_px
            .chunks_exact(4)
            .filter(|p| p[3] > 180 && p[2] > p[0].saturating_add(45))
            .count();
        assert!(warm_glow > 300, "Vacuum Tube PBR must contain warm incandescent glow & VU amber");

        let s_px = bake_sapphire_dial_pixels(96, 0xD9B57C);
        let bright_rim = s_px
            .chunks_exact(4)
            .filter(|p| p[3] > 220 && p[2] > 140 && p[1] > 140)
            .count();
        assert!(bright_rim > 60, "Sapphire dial PBR must render specular titanium bezel highlights");

        // Optional full-resolution Direct2D visual verification capture when env var is set
        if let Ok(dump_path) = std::env::var("AUTUMNDECK_DUMP_HOROLOGY_BMP") {
            use windows::Win32::Foundation::RECT;
            use windows::Win32::Graphics::Direct2D::{
                D2D1CreateFactory, ID2D1Factory, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            };
            use windows::Win32::Graphics::DirectWrite::{
                DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
            };
            use windows::Win32::Graphics::Gdi::{
                CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
                BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
            };
            use crate::config::{AppConfig, RainmeterSkinId};
            use crate::system_media::MediaSnapshot;
            use super::super::{draw_rainmeter_skin, RainmeterLiveData};

            let cw = 1040i32;
            let ch = 600i32;
            unsafe {
                let d2d: ID2D1Factory =
                    D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
                let dw: IDWriteFactory =
                    DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
                let hdc = CreateCompatibleDC(None);
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: cw,
                        biHeight: -ch,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
                let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
                let old = SelectObject(hdc, hbmp.into());
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    ..Default::default()
                };
                let dc_rt = d2d.CreateDCRenderTarget(&props).unwrap();
                let rc = RECT { left: 0, top: 0, right: cw, bottom: ch };
                dc_rt.BindDC(hdc, &rc).unwrap();
                let rt: ID2D1RenderTarget = dc_rt.cast().unwrap();
                let cfg = AppConfig::default();
                let media = MediaSnapshot::default();
                let bands = [0.62, 0.58, 0.52, 0.45, 0.48, 0.55, 0.64, 0.72, 0.68, 0.54, 0.48, 0.42];
                let live = RainmeterLiveData {
                    use_24h: true,
                    media: &media,
                    bands: &bands,
                    cover_bmp: None,
                    cpu_pct: 14.0,
                    ram_pct: 38.0,
                    bat_pct: 84.0,
                    weather_city: "Studio",
                    weather_temp_c: 22.0,
                    weather_cond: "Clear",
                    anim_phase: 1.25,
                    hover_btn: None,
                    is_hovered: false,
                    is_preview: true,
                };
                rt.BeginDraw();
                rt.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    r: 0.08,
                    g: 0.085,
                    b: 0.095,
                    a: 1.0,
                }));
                draw_rainmeter_skin(
                    &rt,
                    &dw,
                    None,
                    RainmeterSkinId::TourbillonSkeleton,
                    &cfg.custom_skins[RainmeterSkinId::TourbillonSkeleton.idx()],
                    180.0,
                    36.0,
                    1.22,
                    &live,
                );
                draw_rainmeter_skin(
                    &rt,
                    &dw,
                    None,
                    RainmeterSkinId::VacuumTubeVuPlayer,
                    &cfg.custom_skins[RainmeterSkinId::VacuumTubeVuPlayer.idx()],
                    24.0,
                    330.0,
                    1.05,
                    &live,
                );
                draw_rainmeter_skin(
                    &rt,
                    &dw,
                    None,
                    RainmeterSkinId::SapphireComplicationRings,
                    &cfg.custom_skins[RainmeterSkinId::SapphireComplicationRings.idx()],
                    606.0,
                    66.0,
                    1.0,
                    &live,
                );
                let _ = rt.EndDraw(None, None);
                evict_rt(&rt);

                let pixel_bytes = std::slice::from_raw_parts(bits as *const u8, (cw * ch * 4) as usize);
                let row_stride = (cw * 4) as usize;
                let img_size = (cw * ch * 4) as u32;
                let file_size = 54 + img_size;
                let mut bmp = Vec::with_capacity(file_size as usize);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&file_size.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&cw.to_le_bytes());
                bmp.extend_from_slice(&ch.to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&32u16.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&img_size.to_le_bytes());
                bmp.extend_from_slice(&2835i32.to_le_bytes());
                bmp.extend_from_slice(&2835i32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                for y in (0..ch as usize).rev() {
                    bmp.extend_from_slice(&pixel_bytes[y * row_stride..(y + 1) * row_stride]);
                }
                let _ = std::fs::write(&dump_path, bmp);
                SelectObject(hdc, old);
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(hdc);
            }
        }
    }

    #[test]
    fn tourbillon_desktop_live_motion_animates_across_frames() {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Direct2D::{
            D2D1CreateFactory, ID2D1Factory, D2D1_FACTORY_TYPE_SINGLE_THREADED,
            D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        };
        use windows::Win32::Graphics::DirectWrite::{
            DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
        };
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };
        use crate::config::{AppConfig, RainmeterSkinId};
        use crate::system_media::MediaSnapshot;
        use super::super::{draw_rainmeter_skin, RainmeterLiveData};

        assert!(
            RainmeterSkinId::TourbillonSkeleton.has_continuous_motion(),
            "TourbillonSkeleton must request continuous desktop motion"
        );
        let mut cfg = AppConfig::default();
        cfg.custom_skins[RainmeterSkinId::TourbillonSkeleton.idx()].enabled = true;
        assert!(cfg.any_continuous_custom_skin_enabled());
        assert!(cfg.any_mechanical_horology_skin_enabled());

        let fw = 420i32;
        let fh = 420i32;
        let render_at_phase = |phase: f32| -> Vec<u8> {
            unsafe {
                let d2d: ID2D1Factory =
                    D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
                let dw: IDWriteFactory =
                    DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
                let hdc = CreateCompatibleDC(None);
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: fw,
                        biHeight: -fh,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
                let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
                let old = SelectObject(hdc, hbmp.into());
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    ..Default::default()
                };
                let dc_rt = d2d.CreateDCRenderTarget(&props).unwrap();
                let rc = RECT { left: 0, top: 0, right: fw, bottom: fh };
                dc_rt.BindDC(hdc, &rc).unwrap();
                let rt: ID2D1RenderTarget = dc_rt.cast().unwrap();
                let media = MediaSnapshot::default();
                let bands = [0.0f32; 12];
                let live = RainmeterLiveData {
                    use_24h: true,
                    media: &media,
                    bands: &bands,
                    cover_bmp: None,
                    cpu_pct: 12.0,
                    ram_pct: 36.0,
                    bat_pct: 90.0,
                    weather_city: "Studio",
                    weather_temp_c: 20.0,
                    weather_cond: "Clear",
                    anim_phase: phase,
                    hover_btn: None,
                    is_hovered: false,
                    is_preview: false,
                };
                rt.BeginDraw();
                rt.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    r: 0.04,
                    g: 0.055,
                    b: 0.09,
                    a: 1.0,
                }));
                draw_rainmeter_skin(
                    &rt,
                    &dw,
                    None,
                    RainmeterSkinId::TourbillonSkeleton,
                    &cfg.custom_skins[RainmeterSkinId::TourbillonSkeleton.idx()],
                    24.0,
                    24.0,
                    1.22,
                    &live,
                );
                let _ = rt.EndDraw(None, None);
                evict_rt(&rt);
                let px = std::slice::from_raw_parts(bits as *const u8, (fw * fh * 4) as usize).to_vec();
                SelectObject(hdc, old);
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(hdc);
                px
            }
        };

        let frame_a = render_at_phase(0.0);
        let frame_b = render_at_phase(1.65);
        let changed_pixels = frame_a
            .chunks_exact(4)
            .zip(frame_b.chunks_exact(4))
            .filter(|(a, b)| {
                (a[0] as i32 - b[0] as i32).abs()
                    + (a[1] as i32 - b[1] as i32).abs()
                    + (a[2] as i32 - b[2] as i32).abs()
                    > 24
            })
            .count();
        assert!(
            changed_pixels > 4000,
            "Desktop TourbillonSkeleton must visibly animate gear train, balance wheel & sweep hand across frames (changed={})",
            changed_pixels
        );

        if let Ok(dir) = std::env::var("AUTUMN_VERIFY_4K_DIR") {
            let cw = (fw * 2) as u32;
            let ch = fh as u32;
            let row_stride = (cw * 4) as usize;
            let half_stride = (fw * 4) as usize;
            let mut combined = vec![0u8; row_stride * (ch as usize)];
            for y in 0..fh as usize {
                let dst = y * row_stride;
                let src = y * half_stride;
                combined[dst..dst + half_stride].copy_from_slice(&frame_a[src..src + half_stride]);
                combined[dst + half_stride..dst + row_stride].copy_from_slice(&frame_b[src..src + half_stride]);
            }
            let img_size = combined.len() as u32;
            let file_size = 54 + img_size;
            let mut bmp = Vec::with_capacity(file_size as usize);
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&file_size.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&54u32.to_le_bytes());
            bmp.extend_from_slice(&40u32.to_le_bytes());
            bmp.extend_from_slice(&cw.to_le_bytes());
            bmp.extend_from_slice(&ch.to_le_bytes());
            bmp.extend_from_slice(&1u16.to_le_bytes());
            bmp.extend_from_slice(&32u16.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&img_size.to_le_bytes());
            bmp.extend_from_slice(&2835i32.to_le_bytes());
            bmp.extend_from_slice(&2835i32.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            for y in (0..ch as usize).rev() {
                bmp.extend_from_slice(&combined[y * row_stride..(y + 1) * row_stride]);
            }
            let _ = std::fs::write(format!("{}\\11_tourbillon_motion.bmp", dir), bmp);
        }
    }

    #[test]
    fn tourbillon_day_night_subdial_rotates_24h_smoothly() {
        use std::f32::consts::{FRAC_PI_2, PI};
        use windows::core::Interface;
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Direct2D::Common::{
            D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
        };
        use windows::Win32::Graphics::Direct2D::{
            D2D1CreateFactory, ID2D1Factory, ID2D1RenderTarget, D2D1_FACTORY_TYPE_SINGLE_THREADED,
            D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };
        use super::super::artisan::{draw_tourbillon_day_night_subdial, tourbillon_day_night_angles};

        // Verify 24h orbital math:
        // 06:00 -> Sun at 9-o'clock left (cos=-1, sin=0)
        let (f6, a6) = tourbillon_day_night_angles(6, 0, 0);
        assert!((f6 - 0.25).abs() < 1e-4);
        assert!((a6.cos() - (-1.0)).abs() < 1e-4 && a6.sin().abs() < 1e-4);
        // 12:00 -> Sun at 12-o'clock zenith (cos=0, sin=-1)
        let (f12, a12) = tourbillon_day_night_angles(12, 0, 0);
        assert!((f12 - 0.50).abs() < 1e-4);
        assert!(a12.cos().abs() < 1e-4 && (a12.sin() - (-1.0)).abs() < 1e-4);
        // 18:00 -> Sun at 3-o'clock right (cos=+1, sin=0)
        let (f18, a18) = tourbillon_day_night_angles(18, 0, 0);
        assert!((f18 - 0.75).abs() < 1e-4);
        assert!((a18.cos() - 1.0).abs() < 1e-4 && a18.sin().abs() < 1e-4);
        // 00:00 -> Sun at 6-o'clock nadir (cos=0, sin=+1) so Moon sits at 12-o'clock zenith (-PI/2)
        let (f0, a0) = tourbillon_day_night_angles(0, 0, 0);
        assert!(f0.abs() < 1e-4);
        assert!(a0.cos().abs() < 1e-4 && (a0.sin() - 1.0).abs() < 1e-4);
        assert!(((a0 + PI).sin() - (-FRAC_PI_2.sin())).abs() < 1e-4);

        // Render 4 times of day (06:00 Dawn, 12:00 Noon, 18:00 Sunset, 22:00 Night)
        let fw = 220i32;
        let fh = 220i32;
        let render_subdial = |hour: u32, min: u32| -> Vec<u8> {
            unsafe {
                let d2d: ID2D1Factory =
                    D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
                let hdc = CreateCompatibleDC(None);
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: fw,
                        biHeight: -fh,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
                let hbmp =
                    CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
                let old = SelectObject(hdc, hbmp.into());
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    ..Default::default()
                };
                let dc_rt = d2d.CreateDCRenderTarget(&props).unwrap();
                let rc = RECT { left: 0, top: 0, right: fw, bottom: fh };
                dc_rt.BindDC(hdc, &rc).unwrap();
                let rt: ID2D1RenderTarget = dc_rt.cast().unwrap();
                rt.BeginDraw();
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.05, g: 0.06, b: 0.09, a: 1.0 }));
                let (df, _) = tourbillon_day_night_angles(hour, min, 0);
                draw_tourbillon_day_night_subdial(
                    &rt,
                    fw as f32 * 0.5,
                    fh as f32 * 0.5,
                    76.0,
                    2.05,
                    0xD4A359,
                    1.0,
                    df,
                    None,
                );
                let _ = rt.EndDraw(None, None);
                let px = std::slice::from_raw_parts(bits as *const u8, (fw * fh * 4) as usize)
                    .to_vec();
                SelectObject(hdc, old);
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(hdc);
                px
            }
        };

        let midnight = render_subdial(0, 0);
        let dawn = render_subdial(6, 0);
        let morning = render_subdial(9, 30);
        let noon = render_subdial(12, 0);
        let sunset = render_subdial(18, 0);
        let night_2247 = render_subdial(22, 47);

        // Noon top half must be dramatically brighter/bluer than Night top half
        let avg_top_luma = |buf: &[u8]| -> f32 {
            let mut sum = 0.0f64;
            let mut cnt = 0usize;
            for y in 42..98usize {
                for x in 72..148usize {
                    let off = (y * (fw as usize) + x) * 4;
                    sum += 0.114 * buf[off] as f64
                        + 0.587 * buf[off + 1] as f64
                        + 0.299 * buf[off + 2] as f64;
                    cnt += 1;
                }
            }
            (sum / cnt.max(1) as f64) as f32
        };
        let noon_luma = avg_top_luma(&noon);
        let night_luma = avg_top_luma(&night_2247);
        assert!(
            noon_luma > night_luma + 45.0,
            "Noon top sky ({:.1}) must be visibly brighter than 22:47 Night top sky ({:.1})",
            noon_luma,
            night_luma
        );

        // Regression test for Screenshot 1 (22:47): right upper quadrant above horizon must have ZERO bright daytime sky blue!
        let mut bright_day_blue_at_night = 0usize;
        for y in 42..114usize {
            for x in 110..176usize {
                let dx = x as f32 - 110.0;
                let dy = y as f32 - 110.0;
                if dx * dx + dy * dy <= 68.0 * 68.0 {
                    let off = (y * (fw as usize) + x) * 4;
                    let (b, g, r) = (night_2247[off], night_2247[off + 1], night_2247[off + 2]);
                    // Bright cyan/azure daytime sky has high G (> 130) & high B (> 165) while R < G
                    if b > 165 && g > 130 && r < g {
                        bright_day_blue_at_night += 1;
                    }
                }
            }
        }
        assert_eq!(
            bright_day_blue_at_night, 0,
            "At 22:47 night, lower-right sky must NEVER leak daytime azure blue above the horizon bridge (leaked {} px)",
            bright_day_blue_at_night
        );

        if let Ok(dir) = std::env::var("AUTUMN_VERIFY_4K_DIR") {
            let panels = [&midnight, &dawn, &morning, &noon, &sunset, &night_2247];
            let cw = (fw * panels.len() as i32) as u32;
            let ch = fh as u32;
            let row_stride = (cw * 4) as usize;
            let panel_stride = (fw * 4) as usize;
            let mut combined = vec![0u8; row_stride * (ch as usize)];
            for (idx, panel) in panels.iter().enumerate() {
                for y in 0..fh as usize {
                    let dst = y * row_stride + idx * panel_stride;
                    let src = y * panel_stride;
                    combined[dst..dst + panel_stride]
                        .copy_from_slice(&panel[src..src + panel_stride]);
                }
            }
            let img_size = combined.len() as u32;
            let file_size = 54 + img_size;
            let mut bmp = Vec::with_capacity(file_size as usize);
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&file_size.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&54u32.to_le_bytes());
            bmp.extend_from_slice(&40u32.to_le_bytes());
            bmp.extend_from_slice(&cw.to_le_bytes());
            bmp.extend_from_slice(&ch.to_le_bytes());
            bmp.extend_from_slice(&1u16.to_le_bytes());
            bmp.extend_from_slice(&32u16.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&img_size.to_le_bytes());
            bmp.extend_from_slice(&2835i32.to_le_bytes());
            bmp.extend_from_slice(&2835i32.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            for y in (0..ch as usize).rev() {
                bmp.extend_from_slice(&combined[y * row_stride..(y + 1) * row_stride]);
            }
            let _ = std::fs::write(format!("{}\\12_tourbillon_day_night_6x.bmp", dir), bmp);
        }
    }
}
