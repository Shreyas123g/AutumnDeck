//! **AutumnDeck Spatial Photo Engine** — Pure Native Rust + Direct3D 11 Per-Image Living Wallpaper Engine.
//!
//! Turns any user 4K photo into a crisp, non-repetitive, depth-layered living desktop WITHOUT
//! mutating or hallucinating over the original 4K pixels:
//!   1. Fast (<80ms) native multi-cue image analyzer (`analyze_photo_bgra`):
//!      - Geodesic border-connected saliency + focus sharpness + aerial perspective + joint
//!        bilateral edge-snapping -> crisp 3D depth map (with pluggable `apply_external_depth_map`
//!        slot for future neural Depth Anything V2 ONNX depth).
//!      - Smoothed 2D Structure Tensor -> true directional flow field `(vx, vy)` & coherency
//!        for hair strands, clouds, water streaks, and foliage (with face/hard-edge lock).
//!      - Local-contrast emissive/prismatic highlight isolation, horizon/sky detection,
//!        strict reflective-water detection, and quiet-zone adaptive contrast solver.
//!   2. Non-repetitive 6-archetype classifier (`SpatialArchetype`):
//!      - `PrismaticCrystal`, `NocturnalNeon`, `HorizonWater`, `SunlitNature`,
//!        `SpatialEditorial`, `MinimalPure` — restrained defaults, distinct per-image physics.
//!   3. Direct3D 11 HLSL engine (`SpatialGpuRenderer`):
//!      - 6-step occlusion-safe heightfield parallax (zero rubber-edge stretching).
//!      - 2-phase cyclic flow-map advection (continuous motion, zero snap-back).
//!      - Interactive PDE water wave simulation (strictly masked to detected water).
//!      - Depth-occluded editorial clock rendered via Direct2D/DirectWrite in the quiet zone
//!        and composited in 3D depth space *behind* foreground silhouettes.

#![allow(dead_code)]

use std::ffi::c_void;
use std::mem::size_of;
use std::time::Instant;

use windows::core::w;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BUFFER_DESC, D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_WRITE, D3D11_FILTER_MIN_MAG_MIP_LINEAR,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_WRITE_DISCARD, D3D11_SAMPLER_DESC, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC,
    D3D11_USAGE_IMMUTABLE, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_CONDENSED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16_FLOAT,
    DXGI_FORMAT_R16G16_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};

const ANALYSIS_W: usize = 416;
const ANALYSIS_H: usize = 234;
const SIM_W: u32 = 384;
const SIM_H: u32 = 216;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpatialArchetype {
    PrismaticCrystal,
    NocturnalNeon,
    HorizonWater,
    SunlitNature,
    SpatialEditorial,
    MinimalPure,
}

impl SpatialArchetype {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::PrismaticCrystal => "Prismatic Crystal",
            Self::NocturnalNeon => "Nocturnal Neon",
            Self::HorizonWater => "Horizon Water",
            Self::SunlitNature => "Sunlit Nature",
            Self::SpatialEditorial => "Spatial Editorial",
            Self::MinimalPure => "Minimal Pure",
        }
    }

    pub fn summary_tag(self) -> &'static str {
        match self {
            Self::PrismaticCrystal => "3D Depth · Prismatic Shimmer · Strand Flow",
            Self::NocturnalNeon => "3D Depth · Selective Neon Bloom · Wet Reflections",
            Self::HorizonWater => "3D Depth · Live PDE Water · Horizon Clock",
            Self::SunlitNature => "3D Depth · Occluded Sunbeams · Foliage Breeze",
            Self::SpatialEditorial => "Apple-Style 3D Depth · Behind-Subject Clock",
            Self::MinimalPure => "Spotless Native 4K · Quiet-Zone Clock · Adaptive Ink",
        }
    }
}

/// Photo-adaptive sculptural Living Clock Art material rendered at 60 FPS inside the 3D Depth Clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockArtMaterial {
    /// Clean classic photo-harmonized flat typography (zero sculptural material).
    FlatInk = 0,
    /// Concept A — Swirled Pigment Liquid Crystal: scrambles & swirls 4 extracted photo pigments
    /// inside 3D sculpted beveled liquid-glass numerals with Fresnel rim & cursor specular sheen.
    LiquidMarble = 1,
    /// Concept B — Fluted Architectural Prism Glass: vertical cylindrical glass flutes slicing
    /// & chromatically refracting the live wallpaper sky/horizon behind each digit.
    FlutedPrism = 2,
    /// Smoked Liquid Chrome: pure monochrome brushed silver-to-obsidian liquid metal bevel
    /// honoring B&W and chiaroscuro photography with zero mismatched color clutter.
    SmokedChrome = 3,
    /// Faceted Crystal Shards: photo-seeded Voronoi crystal facets refracting bright photo
    /// highlights with cursor-tilted spectral dispersion.
    CrystalShards = 4,
    /// Wet-Glass Neon Refraction: frosted rain-streaked glass refracting street lights behind
    /// the digits with a subtle glowing rim in the photo's richest neon pigment.
    NeonGlass = 5,
    /// Watercolor Caustic Wash: translucent multi-pigment wash pulled from sky/foliage/water
    /// with animated liquid caustic light ribbons dancing across the numerals.
    WatercolorCaustic = 6,
}

impl ClockArtMaterial {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::FlatInk => "Flat Ink",
            Self::LiquidMarble => "Liquid Marble",
            Self::FlutedPrism => "Fluted Prism",
            Self::SmokedChrome => "Smoked Chrome",
            Self::CrystalShards => "Crystal Shards",
            Self::NeonGlass => "Neon Glass",
            Self::WatercolorCaustic => "Caustic Wash",
        }
    }

    pub fn shader_id(self) -> f32 {
        (self as u8) as f32
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SpatialStyleWeights {
    pub prism: f32,
    pub neon: f32,
    pub water: f32,
    pub sunlit: f32,
    pub editorial: f32,
    pub minimal: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialUserControls {
    pub depth_strength: f32,
    pub clock_enabled: bool,
    /// Show or hide the sculpted 3D Living Art Date alongside the clock.
    pub clock_date_enabled: bool,
    pub atmosphere_strength: f32,
    pub glow_strength: f32,
    pub motion_strength: f32,
    pub override_archetype: Option<SpatialArchetype>,
    /// True when the user explicitly picks `FX Off` (Clean 3D): disables all particles, rain,
    /// glare, water ripples, and flow distortion while keeping full 2-layer 3D depth + Clock.
    pub fx_off: bool,
    /// `0` = Modern, `1` = Editorial Serif, `2` = Condensed, `3` = Ultra-Light
    pub clock_style: u8,
    /// `0` = Auto Quiet-Zone, `1` = Left, `2` = Center, `3` = Right
    pub clock_pos: u8,
    /// `0` = Compact (S), `1` = Medium (M), `2` = Hero (L) (legacy fallback)
    pub clock_scale: u8,
    /// Living Clock Art mode:
    /// `0` = Auto Art (per-photo bespoke material), `1` = Liquid Marble, `2` = Fluted Prism,
    /// `3` = Smoked Chrome, `4` = Crystal Shards, `5` = Neon Glass, `6` = Caustic Wash, `7` = Flat Ink
    pub clock_art: u8,
    /// Editorial clock layout: `0` = Classic horizontal, `1` = Stacked monumental (`09` / `35`), `2` = Editorial Split
    pub clock_layout: u8,
    /// Continuous clock scale percentage (`55..=165`, default `100`)
    pub clock_scale_pct: u8,
    /// Custom horizontal clock position (`0` = Auto quiet-zone / preset, `1..=100` maps `12%..88%`)
    pub clock_x_pct: u8,
    /// Custom vertical clock position (`0` = Auto quiet-zone / preset, `1..=100` maps `10%..80%`)
    pub clock_y_pct: u8,
    /// Live 3D depth plane (`0` = Smart Auto, `1..=97` slides behind/between layers, `98..=100` = Front)
    pub clock_depth_z: u8,
    /// Optional 3D depth-occluded Now-Playing track subtitle beneath the clock
    pub show_now_playing: bool,
    /// Smart Auto Director: automatically picks ideal Layout, Font, Scale, Art & Placement per photo.
    pub auto_director: bool,
    /// Curated Auto Director remix slot (`0` = Best Match, `1` = Editorial Alt, `2` = Bold Statement).
    pub remix_slot: u8,
    /// Always enabled whenever Depth Anything V2 ONNX is installed so every photo gets neural 3D depth automatically.
    pub ai_depth_enabled: bool,
    /// Transition style when switching photos or cycling Living Playlist:
    /// `0` = Auto (Smart Match), `1` = Subject Sketch, `2` = Ink Wash, `3` = Prism Shatter,
    /// `4` = Katana Slice, `5` = Liquid Ripple, `6` = Depth Emerge, `7` = Soft Fade, `8` = Instant.
    pub transition_style: u8,
}

impl SpatialUserControls {
    pub fn from_app_config(cfg: &crate::config::AppConfig) -> Self {
        let glow_f = (cfg.spatial_photo_glow_pct.min(100) as f32) / 100.0;
        let fx_off = cfg.spatial_photo_mode == 5;
        let override_archetype = match cfg.spatial_photo_mode {
            1 => Some(SpatialArchetype::PrismaticCrystal),
            2 => Some(SpatialArchetype::NocturnalNeon),
            3 => Some(SpatialArchetype::HorizonWater),
            4 => Some(SpatialArchetype::SunlitNature),
            _ => None,
        };
        Self {
            depth_strength: (cfg.spatial_photo_depth_pct.min(100) as f32) / 100.0,
            clock_enabled: cfg.spatial_photo_clock,
            clock_date_enabled: cfg.spatial_photo_date,
            atmosphere_strength: glow_f,
            glow_strength: glow_f,
            motion_strength: (cfg.spatial_photo_motion_pct.min(100) as f32) / 100.0,
            override_archetype,
            fx_off,
            clock_style: cfg.spatial_photo_clock_style.min(3),
            clock_pos: cfg.spatial_photo_clock_pos.min(3),
            clock_scale: cfg.spatial_photo_clock_scale.min(2),
            clock_art: cfg.spatial_photo_clock_art.min(7),
            clock_layout: cfg.spatial_photo_clock_layout.min(2),
            clock_scale_pct: cfg.spatial_photo_clock_scale_pct.clamp(55, 165),
            clock_x_pct: cfg.spatial_photo_clock_x_pct.min(100),
            clock_y_pct: cfg.spatial_photo_clock_y_pct.min(100),
            clock_depth_z: cfg.spatial_photo_clock_depth_z.min(100),
            show_now_playing: false,
            auto_director: cfg.spatial_photo_auto_director,
            remix_slot: cfg.spatial_photo_remix_slot % 3,
            ai_depth_enabled: true,
            transition_style: cfg.spatial_playlist_transition.min(8),
        }
    }
}

impl Default for SpatialUserControls {
    fn default() -> Self {
        Self {
            depth_strength: 1.0,
            clock_enabled: true,
            clock_date_enabled: true,
            atmosphere_strength: 0.35,
            glow_strength: 0.35,
            motion_strength: 1.0,
            override_archetype: None,
            fx_off: false,
            clock_style: 0,
            clock_pos: 0,
            clock_scale: 1,
            clock_art: 0,
            clock_layout: 0,
            clock_scale_pct: 100,
            clock_x_pct: 0,
            clock_y_pct: 0,
            clock_depth_z: 0,
            show_now_playing: false,
            auto_director: true,
            remix_slot: 0,
            ai_depth_enabled: true,
            transition_style: 0,
        }
    }
}

/// Formats the current local time & editorial date string for the 3D Depth-Occluded Clock
/// alongside a compact `minute_key` so the renderer only re-draws Direct2D once per minute.
pub fn format_local_clock_strings(use_24h: bool) -> (String, String, u32) {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st = unsafe { GetLocalTime() };
    let time_str = if use_24h {
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    } else {
        let h12 = match st.wHour % 12 {
            0 => 12,
            h => h,
        };
        format!("{}:{:02}", h12, st.wMinute)
    };
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let dow = DAYS[(st.wDayOfWeek as usize).min(6)];
    let mon = MONTHS[(st.wMonth.saturating_sub(1) as usize).min(11)];
    let date_str = format!("{}, {} {}", dow, st.wDay, mon);
    let minute_key = ((st.wYear as u32) << 20)
        ^ ((st.wMonth as u32) << 16)
        ^ ((st.wDay as u32) << 11)
        ^ ((st.wHour as u32) << 6)
        ^ (st.wMinute as u32);
    (time_str, date_str, minute_key)
}

/// Detects the user's current Windows desktop wallpaper path (`SPI_GETDESKWALLPAPER` or
/// `%APPDATA%\Microsoft\Windows\Themes\TranscodedWallpaper`) so activating Spatial Photo 3D
/// immediately brings their existing desktop wallpaper to life in 1 click.
pub fn detect_windows_current_wallpaper_path() -> Option<String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut buf = [0u16; 520];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr() as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if ok {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let p = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if !p.is_empty() && std::path::Path::new(&p).is_file() {
            return Some(p);
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let tc = std::path::PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Themes")
            .join("TranscodedWallpaper");
        if tc.is_file() {
            return Some(tc.to_string_lossy().into_owned());
        }
    }
    None
}

/// Crisp alpine twilight reflection scene used only if the user has neither picked a custom
/// photo nor set a Windows desktop image file (e.g., solid-color desktop).
pub fn synthesize_fallback_twilight_photo_bgra(w: u32, h: u32) -> Vec<u8> {
    let w = w.max(64);
    let h = h.max(36);
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    let ridge_h = |fx: f32| -> f32 {
        let p1 = (-(fx - 0.30).powi(2) * 32.0).exp() * 0.22;
        let p2 = (-(fx - 0.62).powi(2) * 20.0).exp() * 0.29;
        let p3 = (-(fx - 0.86).powi(2) * 34.0).exp() * 0.18;
        let jag = (fx * 29.0).sin() * 0.012 + (fx * 67.0).cos() * 0.006;
        0.58 - p1 - p2 - p3 - jag
    };
    let shore_y = 0.59f32;
    for y in 0..h {
        let fy = y as f32 / (h - 1) as f32;
        for x in 0..w {
            let fx = x as f32 / (w - 1) as f32;
            let ry = ridge_h(fx);
            let sample_sky = |sx: f32, sy: f32| -> (f32, f32, f32) {
                let t = (sy / shore_y).clamp(0.0, 1.0);
                // Deep twilight indigo -> rose lavender -> warm golden sunset horizon
                let r = 0.09 + 0.78 * t.powf(1.85);
                let g = 0.14 + 0.50 * t.powf(1.55);
                let b = 0.28 + 0.36 * (1.0 - (t - 0.45).abs() * 1.4).max(0.0);
                let sun_d = ((sx - 0.48) * 1.6).hypot(sy - 0.46);
                let sun = (-sun_d * 5.2).exp() * 0.55;
                (
                    (r + sun * 1.0).clamp(0.0, 1.0),
                    (g + sun * 0.78).clamp(0.0, 1.0),
                    (b + sun * 0.46).clamp(0.0, 1.0),
                )
            };
            let (mut r, mut g, mut b) = if fy < shore_y {
                if fy < ry {
                    sample_sky(fx, fy)
                } else {
                    // Alpenglow mountain silhouette
                    let mt = ((fy - ry) / (shore_y - ry).max(0.04)).clamp(0.0, 1.0);
                    let snow = ((0.06 - (fy - ry)).max(0.0) / 0.06) * (0.4 + 0.6 * ((fx * 42.0).sin() * 0.5 + 0.5));
                    (
                        0.12 + 0.16 * (1.0 - mt) + snow * 0.42,
                        0.13 + 0.12 * (1.0 - mt) + snow * 0.36,
                        0.21 + 0.14 * (1.0 - mt) + snow * 0.40,
                    )
                }
            } else {
                // Mirror lake reflection below shoreline
                let dy = fy - shore_y;
                let mirror_y = (shore_y - dy * 0.92).clamp(0.0, shore_y - 0.002);
                let rip = ((fy * 120.0).sin() * 0.0035) * (0.3 + dy * 2.0);
                let r_m = ridge_h((fx + rip).clamp(0.0, 1.0));
                let (mr, mg, mb) = if mirror_y < r_m {
                    sample_sky(fx, mirror_y)
                } else {
                    (0.11, 0.13, 0.20)
                };
                let cool = (dy / (1.0 - shore_y)).clamp(0.0, 1.0);
                (
                    mr * (0.86 - 0.25 * cool) + 0.04 * cool,
                    mg * (0.88 - 0.18 * cool) + 0.10 * cool,
                    mb * (0.94 - 0.10 * cool) + 0.18 * cool,
                )
            };
            // Subtle vignette
            let vig = 1.0 - ((fx - 0.5).powi(2) + (fy - 0.5).powi(2)) * 0.35;
            r = (r * vig).clamp(0.0, 1.0);
            g = (g * vig).clamp(0.0, 1.0);
            b = (b * vig).clamp(0.0, 1.0);
            let idx = ((y * w + x) * 4) as usize;
            bgra[idx] = (b * 255.0) as u8;
            bgra[idx + 1] = (g * 255.0) as u8;
            bgra[idx + 2] = (r * 255.0) as u8;
            bgra[idx + 3] = 255;
        }
    }
    bgra
}

/// Fast synchronous `256x160` gallery thumbnail for the Wallpaper Studio `Spatial Photo 3D` card
/// (twilight alpine reflection + clean depth-occluded `10:08` editorial clock).
pub fn render_gallery_thumb_bgra() -> (u32, u32, Vec<u8>) {
    const TW: u32 = 256;
    const TH: u32 = 160;
    let mut bgra = synthesize_fallback_twilight_photo_bgra(TW, TH);
    let qz = QuietZoneHint {
        center_x: 0.50,
        center_y: 0.27,
        bg_luminance: 0.28,
        ink_rgb: (248, 250, 255),
        halo_rgb: (10, 14, 24),
        clock_depth_plane: 0.50,
        has_foreground_overlap: true,
    };
    if let Ok(clk) = render_spatial_depth_clock_bgra(TW, TH, "10:08", "", &qz) {
        let ridge_h = |fx: f32| -> f32 {
            let p1 = (-(fx - 0.30).powi(2) * 32.0).exp() * 0.20;
            let p2 = (-(fx - 0.62).powi(2) * 20.0).exp() * 0.26;
            let p3 = (-(fx - 0.86).powi(2) * 34.0).exp() * 0.16;
            0.60 - p1 - p2 - p3
        };
        for y in 0..TH {
            let fy = y as f32 / (TH - 1) as f32;
            for x in 0..TW {
                let fx = x as f32 / (TW - 1) as f32;
                if fy >= ridge_h(fx) {
                    continue; // Occlude bottom of digits cleanly behind the mountain peak!
                }
                let i = ((y * TW + x) * 4) as usize;
                let a = clk[i + 3] as f32 / 255.0;
                if a > 0.01 {
                    let inv = 1.0 - a;
                    bgra[i] = (clk[i] as f32 + bgra[i] as f32 * inv).clamp(0.0, 255.0) as u8;
                    bgra[i + 1] = (clk[i + 1] as f32 + bgra[i + 1] as f32 * inv).clamp(0.0, 255.0) as u8;
                    bgra[i + 2] = (clk[i + 2] as f32 + bgra[i + 2] as f32 * inv).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    (TW, TH, bgra)
}

#[derive(Clone, Copy, Debug)]
pub struct QuietZoneHint {
    pub center_x: f32,
    pub center_y: f32,
    pub bg_luminance: f32,
    pub ink_rgb: (u8, u8, u8),
    pub halo_rgb: (u8, u8, u8),
    pub clock_depth_plane: f32,
    pub has_foreground_overlap: bool,
}

#[derive(Clone, Debug)]
pub struct SpatialSceneMetrics {
    pub mean_lum: f32,
    pub dark_frac: f32,
    pub bright_frac: f32,
    pub contrast_span: f32,
    pub mean_grad: f32,
    pub low_detail_frac: f32,
    pub sky_frac: f32,
    pub water_frac: f32,
    pub neon_frac: f32,
    pub emissive_frac: f32,
    pub flow_frac: f32,
    pub depth_contrast: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpatialAutoLook {
    /// `0` = Classic, `1` = Stacked, `2` = Split
    pub layout: u8,
    /// `0` = Modern, `1` = Serif, `2` = Tech, `3` = Light
    pub font_style: u8,
    /// Scale percentage (`55..=165`)
    pub scale_pct: u8,
    /// Placement hint (`0` = Auto quiet-zone, `1` = Left, `2` = Center, `3` = Right)
    pub pos: u8,
    /// Tailored Living Clock Art material
    pub art: ClockArtMaterial,
    /// Short human-readable tag (`"Auto Match"`, `"Editorial Alt"`, `"Bold Gallery"`)
    pub tag: &'static str,
}

impl SpatialAutoLook {
    pub fn layout_name(self) -> &'static str {
        match self.layout {
            1 => "Stacked",
            2 => "Split",
            _ => "Classic",
        }
    }

    pub fn font_name(self) -> &'static str {
        match self.font_style {
            1 => "Serif",
            2 => "Tech",
            3 => "Light",
            _ => "Modern",
        }
    }
}

#[derive(Clone)]
pub struct SpatialSceneAnalysis {
    pub grid_w: u32,
    pub grid_h: u32,
    /// RGBA8: R=emissive/prismatic highlight, G=water, B=selective flow/sway, A=edge-snapped depth
    pub mask_rgba: Vec<u8>,
    /// RGBA8: R=flow_dx (0.5+0.5*vx), G=flow_dy (0.5+0.5*vy), B=sky_mask, A=subject_lock
    pub flow_rgba: Vec<u8>,
    /// RGBA8: Disocclusion background infill (kept for diagnostics/compatibility).
    pub bg_fill_rgba: Vec<u8>,
    /// R16G16_UNORM (`gw * gh * 4` bytes, two little-endian `u16` per texel):
    ///   - `R` = silky-smooth, foreground-protected parallax depth (`d_par`, fold-free & zero stair-steps)
    ///   - `G` = crisp un-shredded semantic depth (`d_clock`, GPU RGB-guided to native 1080p for the 3D clock)
    pub depth_dual_rg16: Vec<u8>,
    /// Compact analysis-grid RGB (`gw * gh * 3`) kept so neural depth upgrades can instantaneously
    /// rebuild depth & subject locks.
    pub grid_rgb: Vec<u8>,
    pub grid_lum: Vec<f32>,
    pub grid_grad: Vec<f32>,
    pub grid_lock: Vec<f32>,
    pub archetype: SpatialArchetype,
    pub weights: SpatialStyleWeights,
    pub sun_uv: (f32, f32),
    pub horizon_y: f32,
    pub accent_rgb: (f32, f32, f32),
    /// 4 distinct, perceptually separated pigment swatches extracted directly from this photo
    /// (`[hero_primary, contrast_secondary, luminous_highlight, deep_shadow]`, sRGB `0..1`).
    pub palette_rgb: [[f32; 3]; 4],
    /// Deterministic photo DNA seed (`0..1000`) so marbling, flutes & crystal facets are unique per photo.
    pub photo_seed: f32,
    /// Automatically selected bespoke Living Clock Art material tailored to this photo's mood & optics.
    pub auto_clock_art: ClockArtMaterial,
    /// 3 curated Smart Auto Director looks (Best Match, Editorial Alt, Bold Gallery) tailored to this photo's depth & palette.
    pub auto_looks: [SpatialAutoLook; 3],
    /// Dynamic bimodal silhouette split depth for clean 2-layer parallax (`1.0` = gradual terrain,
    /// `< 0.90` = prominent foreground subject layer above background).
    pub fg_split_plane: f32,
    pub quiet_zone: QuietZoneHint,
    pub metrics: SpatialSceneMetrics,
    pub analysis_ms: f32,
    pub using_neural_depth: bool,
}

impl SpatialSceneAnalysis {
    /// Pluggable neural depth hook (e.g. Depth Anything V2 ONNX grayscale depth map `0..255`,
    /// where 255 = closest foreground and 0 = farthest sky/background).
    /// Bilinearly resamples into the analysis grid, applies 2-pass RGB-guided joint bilateral
    /// edge-snapping (eliminating ViT 14x14 patch spill on planets/portraits without eating dark
    /// hair or planet night shadows), updates contour/monochrome subject locks, rebuilds
    /// directional single-hop background infill, and re-solves the 2-layer split & depth clock!
    pub fn apply_external_depth_map(&mut self, depth_luma: &[u8], dw: u32, dh: u32) {
        if dw == 0 || dh == 0 || depth_luma.len() < (dw as usize) * (dh as usize) {
            return;
        }
        let gw = self.grid_w as usize;
        let gh = self.grid_h as usize;
        let n = gw * gh;
        let dw_u = dw as usize;
        let dh_u = dh as usize;

        // 1. Smooth bilinear resample from neural output (e.g. 392x224) to analysis grid (416x234)
        let mut depth_f = vec![0.0f32; n];
        let mut d_min = 1.0f32;
        let mut d_max = 0.0f32;
        for y in 0..gh {
            let fy = ((y as f32 + 0.5) * (dh as f32 / gh as f32) - 0.5).clamp(0.0, (dh - 1) as f32);
            let y0 = fy.floor() as usize;
            let y1 = (y0 + 1).min(dh_u - 1);
            let wy = fy - y0 as f32;
            for x in 0..gw {
                let fx = ((x as f32 + 0.5) * (dw as f32 / gw as f32) - 0.5).clamp(0.0, (dw - 1) as f32);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(dw_u - 1);
                let wx = fx - x0 as f32;

                let d00 = depth_luma[y0 * dw_u + x0] as f32;
                let d10 = depth_luma[y0 * dw_u + x1] as f32;
                let d01 = depth_luma[y1 * dw_u + x0] as f32;
                let d11 = depth_luma[y1 * dw_u + x1] as f32;
                let top = d00 + (d10 - d00) * wx;
                let bot = d01 + (d11 - d01) * wx;
                let v = (top + (bot - top) * wy) / 255.0;
                let idx = y * gw + x;
                depth_f[idx] = v;
                if v < d_min { d_min = v; }
                if v > d_max { d_max = v; }
            }
        }

        // 2. Clean Semantic Depth Preservation + Depth-Guarded Pitch-Black Void Cleanup
        //    Preserves Depth Anything V2's smooth semantic silhouettes (NEVER shreds specular
        //    shoulder highlights or backlit portrait rims with aggressive low-res bilateral passes!),
        //    snaps pure outer space cleanly to 0.0 without touching black hair or shadowed planet limbs,
        //    and builds dual 16-bit depth channels (smooth fold-free parallax + crisp clock occlusion).
        let mut clock_depth_f = depth_f.clone();
        if self.grid_rgb.len() == n * 3 {
            let mut gr = vec![0.0f32; n];
            let mut gg = vec![0.0f32; n];
            let mut gb = vec![0.0f32; n];
            for i in 0..n {
                gr[i] = self.grid_rgb[i * 3] as f32 / 255.0;
                gg[i] = self.grid_rgb[i * 3 + 1] as f32 / 255.0;
                gb[i] = self.grid_rgb[i * 3 + 2] as f32 / 255.0;
            }
            if (d_max - d_min) > 0.12 {
                // Snap border-connected pitch-black outer space to 0.0 without carving black hair
                // or shadowed planet limbs, and flatten suspended stars/bokeh specks inside void!
                if self.grid_lum.len() == n && self.grid_grad.len() == n {
                    let void_mask = compute_depth_guarded_void_mask(
                        &self.grid_lum,
                        &self.grid_grad,
                        &depth_f,
                        gw,
                        gh,
                    );
                    for i in 0..n {
                        if void_mask[i] > 0.01 {
                            depth_f[i] *= 1.0 - void_mask[i];
                        }
                    }
                }
                // Gentle wide-sigma refinement ONLY for the 3D Clock occlusion channel (plus GPU 1080p
                // RGB-guided refinement in PSPrepDepth); parallax depth stays 100% un-shredded!
                clock_depth_f = joint_bilateral_pass(&depth_f, &gr, &gg, &gb, gw, gh, 2, 0.14);
            } else {
                clock_depth_f = depth_f.clone();
            }
            self.fg_split_plane = solve_fg_split_plane(&clock_depth_f);
            self.bg_fill_rgba = build_disocclusion_bg_fill(&gr, &gg, &gb, &clock_depth_f, gw, gh);
            self.depth_dual_rg16 = build_parallax_depth_and_pack_rg16(&depth_f, &clock_depth_f, gw, gh);
            if self.grid_lum.len() == n {
                let (pal, seed, art) = extract_photo_clock_palette(
                    &gr,
                    &gg,
                    &gb,
                    &self.grid_lum,
                    &clock_depth_f,
                    self.archetype,
                    self.metrics.dark_frac,
                    self.metrics.water_frac,
                    self.accent_rgb,
                );
                self.palette_rgb = pal;
                self.photo_seed = seed;
                self.auto_clock_art = art;
            }

            // 3. Upgrade subject_lock & flow_rgba with sharp neural silhouette & monochrome portrait lock
            if self.grid_lum.len() == n && self.grid_lock.len() == n && self.flow_rgba.len() >= n * 4 {
                let contour_lock = compute_depth_contour_and_mono_lock(
                    &clock_depth_f,
                    &gr,
                    &gg,
                    &gb,
                    &self.grid_lum,
                    gw,
                    gh,
                );
                for i in 0..n {
                    let merged = self.grid_lock[i].max(contour_lock[i]).clamp(0.0, 1.0);
                    self.grid_lock[i] = merged;
                    self.flow_rgba[i * 4 + 3] = (merged * 255.0).round().clamp(0.0, 255.0) as u8;
                    // Zero flow cleanly on sharp silhouettes & faces so chins/limbs never melt
                    if contour_lock[i] > 0.30 {
                        self.mask_rgba[i * 4 + 2] = 0;
                    } else {
                        let cur_f = self.mask_rgba[i * 4 + 2] as f32 / 255.0;
                        let damp_f = cur_f * (1.0 - contour_lock[i] * 2.5).clamp(0.0, 1.0);
                        self.mask_rgba[i * 4 + 2] = (damp_f * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        } else {
            self.fg_split_plane = solve_fg_split_plane(&depth_f);
            self.depth_dual_rg16 = build_parallax_depth_and_pack_rg16(&depth_f, &clock_depth_f, gw, gh);
        }

        for i in 0..n {
            self.mask_rgba[i * 4 + 3] = (clock_depth_f[i].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        self.using_neural_depth = true;
        if self.grid_lum.len() == n
            && self.grid_grad.len() == n
            && self.grid_lock.len() == n
        {
            self.quiet_zone = solve_quiet_zone_for_pos(
                0,
                &clock_depth_f,
                &self.grid_lum,
                &self.grid_grad,
                &self.grid_lock,
                self.accent_rgb,
                self.metrics.mean_lum,
                gw,
                gh,
            );
        } else {
            recompute_clock_depth_plane(&mut self.quiet_zone, &clock_depth_f, gw, gh);
        }
        self.auto_looks = solve_auto_director_looks(
            &clock_depth_f,
            &self.grid_rgb,
            &self.grid_grad,
            self.fg_split_plane,
            self.archetype,
            &self.metrics,
            self.auto_clock_art,
            gw,
            gh,
        );
    }

    /// Computes a crisp, WCAG-safe, depth-occluded `QuietZoneHint` for the user's chosen
    /// clock placement (`0` = Auto, `1` = Left, `2` = Center, `3` = Right).
    pub fn quiet_zone_for_pos(&self, clock_pos: u8) -> QuietZoneHint {
        if clock_pos == 0 {
            return self.quiet_zone;
        }
        let gw = self.grid_w as usize;
        let gh = self.grid_h as usize;
        if self.mask_rgba.len() < gw * gh * 4
            || self.grid_lum.len() != gw * gh
            || self.grid_grad.len() != gw * gh
            || self.grid_lock.len() != gw * gh
        {
            return self.quiet_zone;
        }
        let mut depth_f = vec![0.0f32; gw * gh];
        for i in 0..(gw * gh) {
            depth_f[i] = self.mask_rgba[i * 4 + 3] as f32 / 255.0;
        }
        solve_quiet_zone_for_pos(
            clock_pos,
            &depth_f,
            &self.grid_lum,
            &self.grid_grad,
            &self.grid_lock,
            self.accent_rgb,
            self.metrics.mean_lum,
            gw,
            gh,
        )
    }

    pub fn active_auto_look(&self, ctrl: &SpatialUserControls) -> SpatialAutoLook {
        self.auto_looks[(ctrl.remix_slot as usize) % 3]
    }

    pub fn effective_clock_layout(&self, ctrl: &SpatialUserControls) -> u8 {
        if ctrl.auto_director {
            self.active_auto_look(ctrl).layout.min(2)
        } else {
            ctrl.clock_layout.min(2)
        }
    }

    pub fn effective_clock_style(&self, ctrl: &SpatialUserControls) -> u8 {
        if ctrl.auto_director {
            self.active_auto_look(ctrl).font_style.min(3)
        } else {
            ctrl.clock_style.min(3)
        }
    }

    pub fn effective_clock_scale_pct(&self, ctrl: &SpatialUserControls) -> u8 {
        if ctrl.auto_director {
            self.active_auto_look(ctrl).scale_pct.clamp(55, 165)
        } else {
            ctrl.clock_scale_pct.clamp(55, 165)
        }
    }

    pub fn effective_clock_pos(&self, ctrl: &SpatialUserControls) -> u8 {
        if ctrl.clock_pos > 0 {
            ctrl.clock_pos.min(3)
        } else if ctrl.auto_director {
            self.active_auto_look(ctrl).pos.min(3)
        } else {
            0
        }
    }

    /// Resolves the final clock `QuietZoneHint` honoring Smart Auto Director placement,
    /// manual X/Y placement nudges, and the live 3D `clock_depth_z` slider (`0` = Smart Auto,
    /// `1..=97` = exact Z depth plane, `98..=100` = Front unoccluded), re-evaluating local WCAG contrast ink.
    pub fn resolved_quiet_zone(&self, ctrl: &SpatialUserControls) -> QuietZoneHint {
        let eff_pos = self.effective_clock_pos(ctrl);
        let eff_layout = self.effective_clock_layout(ctrl);
        let mut qz = self.quiet_zone_for_pos(eff_pos);
        let custom_xy = ctrl.clock_x_pct > 0 || ctrl.clock_y_pct > 0;
        if ctrl.clock_x_pct > 0 {
            let t = ((ctrl.clock_x_pct.min(100) - 1) as f32) / 99.0;
            qz.center_x = 0.12 + t * 0.76;
        }
        if ctrl.clock_y_pct > 0 {
            let t = ((ctrl.clock_y_pct.min(100) - 1) as f32) / 99.0;
            qz.center_y = 0.10 + t * 0.70;
        }
        // Keep Stacked monumental clock safely inside vertical canvas when auto-placed near top edge
        if eff_layout == 1 && ctrl.clock_y_pct == 0 {
            qz.center_y = qz.center_y.clamp(0.24, 0.66);
        }
        if custom_xy {
            let gw = self.grid_w as usize;
            let gh = self.grid_h as usize;
            if self.mask_rgba.len() >= gw * gh * 4 && self.grid_lum.len() == gw * gh {
                let mut depth_f = vec![0.0f32; gw * gh];
                for i in 0..(gw * gh) {
                    depth_f[i] = self.mask_rgba[i * 4 + 3] as f32 / 255.0;
                }
                let (plane, has_ov, _, _) =
                    evaluate_clock_depth_box(qz.center_x, qz.center_y, &depth_f, gw, gh);
                let cx = (qz.center_x * gw as f32) as isize;
                let cy = (qz.center_y * gh as f32) as isize;
                let hw = (gw as f32 * 0.13) as isize;
                let hh = (gh as f32 * 0.10) as isize;
                let mut l_sum = 0.0f32;
                let mut l_cnt = 0.0f32;
                for y in (cy - hh).max(0)..=(cy + hh).min(gh as isize - 1) {
                    for x in (cx - hw).max(0)..=(cx + hw).min(gw as isize - 1) {
                        let idx = y as usize * gw + x as usize;
                        if !has_ov || depth_f[idx] <= plane + 0.03 {
                            l_sum += self.grid_lum[idx];
                            l_cnt += 1.0;
                        }
                    }
                }
                let avg_l = if l_cnt > 0.5 { l_sum / l_cnt } else { self.metrics.mean_lum };
                let (ink_rgb, halo_rgb) = compute_harmonized_clock_ink(avg_l, self.accent_rgb);
                qz.bg_luminance = avg_l;
                qz.ink_rgb = ink_rgb;
                qz.halo_rgb = halo_rgb;
                qz.clock_depth_plane = plane;
                qz.has_foreground_overlap = has_ov;
            }
        }
        // Live 3D Depth Z override (`0` = Smart Auto, `1..=97` = continuous Z slice, `98..=100` = Front)
        if ctrl.clock_depth_z >= 98 {
            qz.clock_depth_plane = 0.96;
            qz.has_foreground_overlap = false;
        } else if ctrl.clock_depth_z > 0 {
            let t = ((ctrl.clock_depth_z - 1) as f32) / 96.0;
            qz.clock_depth_plane = (0.04 + t * 0.90).clamp(0.04, 0.94);
            qz.has_foreground_overlap = true;
        }
        qz
    }

    pub fn effective_weights(&self, ctrl: &SpatialUserControls) -> SpatialStyleWeights {
        if let Some(ov) = ctrl.override_archetype {
            return weights_for_single_archetype(ov);
        }
        self.weights
    }

    pub fn effective_clock_art(&self, ctrl: &SpatialUserControls) -> ClockArtMaterial {
        match ctrl.clock_art {
            1 => ClockArtMaterial::LiquidMarble,
            2 => ClockArtMaterial::FlutedPrism,
            3 => ClockArtMaterial::SmokedChrome,
            4 => ClockArtMaterial::CrystalShards,
            5 => ClockArtMaterial::NeonGlass,
            6 => ClockArtMaterial::WatercolorCaustic,
            7 => ClockArtMaterial::FlatInk,
            _ => {
                if ctrl.auto_director {
                    self.active_auto_look(ctrl).art
                } else {
                    self.auto_clock_art
                }
            }
        }
    }
}

/// Curates a distinct complementary Living Clock Art material for Auto Director Remix slots 1 & 2.
fn pick_remix_art(base: ClockArtMaterial, slot: usize) -> ClockArtMaterial {
    match (base, slot % 3) {
        (m, 0) => m,
        (ClockArtMaterial::LiquidMarble, 1) => ClockArtMaterial::FlutedPrism,
        (ClockArtMaterial::LiquidMarble, _) => ClockArtMaterial::SmokedChrome,
        (ClockArtMaterial::FlutedPrism, 1) => ClockArtMaterial::LiquidMarble,
        (ClockArtMaterial::FlutedPrism, _) => ClockArtMaterial::CrystalShards,
        (ClockArtMaterial::SmokedChrome, 1) => ClockArtMaterial::FlutedPrism,
        (ClockArtMaterial::SmokedChrome, _) => ClockArtMaterial::LiquidMarble,
        (ClockArtMaterial::CrystalShards, 1) => ClockArtMaterial::SmokedChrome,
        (ClockArtMaterial::CrystalShards, _) => ClockArtMaterial::FlutedPrism,
        (ClockArtMaterial::NeonGlass, 1) => ClockArtMaterial::CrystalShards,
        (ClockArtMaterial::NeonGlass, _) => ClockArtMaterial::SmokedChrome,
        (ClockArtMaterial::WatercolorCaustic, 1) => ClockArtMaterial::LiquidMarble,
        (ClockArtMaterial::WatercolorCaustic, _) => ClockArtMaterial::FlutedPrism,
        (ClockArtMaterial::FlatInk, 1) => ClockArtMaterial::SmokedChrome,
        (ClockArtMaterial::FlatInk, _) => ClockArtMaterial::FlutedPrism,
    }
}

/// Smart Auto Director: inspects AI depth silhouette occupancy across columns & sky band plus
/// saturation/warmth/contrast optics to curate 3 bespoke clock designs (`Best Match`, `Editorial Alt`,
/// `Bold Gallery`) in `<2 ms` with zero extra models or memory.
fn solve_auto_director_looks(
    depth: &[f32],
    grid_rgb: &[u8],
    grid_grad: &[f32],
    fg_split_plane: f32,
    archetype: SpatialArchetype,
    metrics: &SpatialSceneMetrics,
    auto_clock_art: ClockArtMaterial,
    gw: usize,
    gh: usize,
) -> [SpatialAutoLook; 3] {
    let n = gw * gh;
    let mut left_fg = 0.0f32;
    let mut left_n = 0.0f32;
    let mut mid_fg = 0.0f32;
    let mut mid_n = 0.0f32;
    let mut right_fg = 0.0f32;
    let mut right_n = 0.0f32;
    let mut top_fg = 0.0f32;
    let mut top_grad = 0.0f32;
    let mut top_n = 0.0f32;
    let mut sat_sum = 0.0f32;
    let mut warm_sum = 0.0f32;
    let mut col_n = 0.0f32;

    let fg_thresh = if fg_split_plane < 0.90 {
        fg_split_plane.clamp(0.32, 0.70)
    } else {
        0.54
    };

    if gw >= 8 && gh >= 8 && depth.len() >= n {
        let step_y = (gh / 48).max(1);
        let step_x = (gw / 64).max(1);
        let mut y = 0usize;
        while y < gh {
            let fy = y as f32 / (gh - 1) as f32;
            let mut x = 0usize;
            while x < gw {
                let fx = x as f32 / (gw - 1) as f32;
                let idx = y * gw + x;
                let is_fg = if depth[idx] >= fg_thresh { 1.0f32 } else { 0.0f32 };
                if (0.04..=0.36).contains(&fy) && (0.10..=0.90).contains(&fx) {
                    top_fg += is_fg;
                    if idx < grid_grad.len() {
                        top_grad += grid_grad[idx];
                    }
                    top_n += 1.0;
                }
                if (0.14..=0.80).contains(&fy) {
                    if (0.04..0.34).contains(&fx) {
                        left_fg += is_fg;
                        left_n += 1.0;
                    } else if (0.34..=0.66).contains(&fx) {
                        mid_fg += is_fg;
                        mid_n += 1.0;
                    } else if (0.66..=0.96).contains(&fx) {
                        right_fg += is_fg;
                        right_n += 1.0;
                    }
                }
                if idx * 3 + 2 < grid_rgb.len() {
                    let r = grid_rgb[idx * 3] as f32 / 255.0;
                    let g = grid_rgb[idx * 3 + 1] as f32 / 255.0;
                    let b = grid_rgb[idx * 3 + 2] as f32 / 255.0;
                    let cmax = r.max(g).max(b);
                    let cmin = r.min(g).min(b);
                    let sat = if cmax > 0.04 { (cmax - cmin) / cmax } else { 0.0 };
                    sat_sum += sat;
                    warm_sum += r - b;
                    col_n += 1.0;
                }
                x += step_x;
            }
            y += step_y;
        }
    }

    let l_occ = if left_n > 0.5 { left_fg / left_n } else { 0.25 };
    let m_occ = if mid_n > 0.5 { mid_fg / mid_n } else { 0.35 };
    let r_occ = if right_n > 0.5 { right_fg / right_n } else { 0.25 };
    let t_occ = if top_n > 0.5 { top_fg / top_n } else { 0.20 };
    let t_grd = if top_n > 0.5 { top_grad / top_n } else { 0.06 };
    let mean_sat = if col_n > 0.5 { sat_sum / col_n } else { 0.30 };
    let warmth = if col_n > 0.5 { warm_sum / col_n } else { 0.0 };
    let cleaner_side: u8 = if l_occ <= r_occ { 1 } else { 3 };
    let min_side = l_occ.min(r_occ);

    // 1. Composition Geometry -> Primary Layout, Placement & Scale
    let (lay0, pos0, scale0): (u8, u8, u8) =
        if m_occ > 0.36 && l_occ < 0.24 && r_occ < 0.24 && t_occ > 0.16 {
            // Tall centered peak / tower / standing subject with clean left & right flanks -> Split!
            (2, 2, 104)
        } else if (l_occ - r_occ).abs() > 0.20 && min_side < 0.24 {
            // Asymmetric subject with generous tall quiet margin on one side -> Monumental Stacked!
            let sc = if min_side < 0.10 { 116 } else { 108 };
            (1, cleaner_side, sc)
        } else if t_occ < 0.18 && t_grd < 0.075 {
            // Wide serene sky / horizon band -> Classic horizontal!
            let sc = if t_occ < 0.07 && metrics.low_detail_frac > 0.48 { 112 } else { 102 };
            (0, 0, sc)
        } else if t_occ > 0.30 && min_side > 0.26 {
            // Dense scene with tighter breathing room -> crisp compact Classic
            (0, 0, 88)
        } else {
            (0, 0, 100)
        };

    // 2. Color Mood & Optics -> Primary Typography (`0`=Modern, `1`=Serif, `2`=Tech, `3`=Light)
    let font0: u8 = if archetype == SpatialArchetype::NocturnalNeon
        || (metrics.dark_frac > 0.42 && metrics.neon_frac > 0.015)
    {
        2 // Tech (condensed neon/cyberpunk)
    } else if mean_sat < 0.14
        || (archetype == SpatialArchetype::SunlitNature && warmth > 0.04)
        || (archetype == SpatialArchetype::SpatialEditorial && metrics.contrast_span > 0.58)
    {
        1 // Editorial Serif (monochrome / golden hour / dramatic portrait)
    } else if archetype == SpatialArchetype::MinimalPure
        || (archetype == SpatialArchetype::HorizonWater && metrics.mean_lum > 0.32)
        || (metrics.low_detail_frac > 0.64 && metrics.mean_lum > 0.44)
    {
        3 // Ultra-Light (airy minimal / snow / calm sea)
    } else {
        0 // Modern (vibrant anime / balanced art)
    };

    // 3. Curated Remix Alternates (Guaranteed distinct layout + font + complementary Clock Art)
    let (lay1, pos1): (u8, u8) = match lay0 {
        0 => (1, cleaner_side),
        1 => (0, 0),
        _ => (0, 0),
    };
    let (lay2, pos2): (u8, u8) = match (lay0, lay1) {
        (0, 1) | (1, 0) => (2, 2),
        (2, 0) => (1, cleaner_side),
        _ => (1, cleaner_side),
    };
    let font1: u8 = match font0 {
        0 => 1,
        1 => 3,
        2 => 0,
        _ => 1,
    };
    let font2: u8 = match font0 {
        0 => 2,
        1 => 0,
        2 => 3,
        _ => 0,
    };
    let scale1 = (scale0 as i16 - 4).clamp(84, 118) as u8;
    let scale2 = (scale0 as i16 + 8).clamp(96, 126) as u8;

    [
        SpatialAutoLook {
            layout: lay0,
            font_style: font0,
            scale_pct: scale0,
            pos: pos0,
            art: pick_remix_art(auto_clock_art, 0),
            tag: "Auto Match",
        },
        SpatialAutoLook {
            layout: lay1,
            font_style: font1,
            scale_pct: scale1,
            pos: pos1,
            art: pick_remix_art(auto_clock_art, 1),
            tag: "Editorial Alt",
        },
        SpatialAutoLook {
            layout: lay2,
            font_style: font2,
            scale_pct: scale2,
            pos: pos2,
            art: pick_remix_art(auto_clock_art, 2),
            tag: "Bold Gallery",
        },
    ]
}

/// Extracts 4 perceptually diverse pigment swatches (`[hero_primary, contrast_secondary,
/// luminous_highlight, deep_shadow]`), a deterministic per-photo visual DNA seed (`0..1000`),
/// and automatically selects the bespoke `ClockArtMaterial` matching this photo's optics & mood.
fn extract_photo_clock_palette(
    gr: &[f32],
    gg: &[f32],
    gb: &[f32],
    lum: &[f32],
    depth: &[f32],
    archetype: SpatialArchetype,
    dark_frac: f32,
    water_frac: f32,
    accent_rgb: (f32, f32, f32),
) -> ([[f32; 3]; 4], f32, ClockArtMaterial) {
    let n = gr.len().min(gg.len()).min(gb.len()).min(lum.len()).min(depth.len());
    if n == 0 {
        return (
            [
                [accent_rgb.0, accent_rgb.1, accent_rgb.2],
                [0.82, 0.78, 0.72],
                [0.95, 0.94, 0.92],
                [0.18, 0.20, 0.24],
            ],
            42.0,
            ClockArtMaterial::LiquidMarble,
        );
    }

    // 12 hue bins + bright neutral bin + dark shadow bin
    let mut bin_w = [0.0f32; 12];
    let mut bin_r = [0.0f32; 12];
    let mut bin_g = [0.0f32; 12];
    let mut bin_b = [0.0f32; 12];
    let mut bin_sat = [0.0f32; 12];

    let mut hi_w = 0.0f32;
    let mut hi_rgb = [0.0f32; 3];
    let mut lo_w = 0.0f32;
    let mut lo_rgb = [0.0f32; 3];

    let mut sat_sum = 0.0f32;
    let mut sat_cnt = 0.0f32;
    let mut tint_r = 0.0f32;
    let mut tint_g = 0.0f32;
    let mut tint_b = 0.0f32;
    let mut seed_acc: u64 = 0xcbf29ce484222325;

    let step = (n / 12_000).max(1);
    let mut i = 0usize;
    while i < n {
        let r = gr[i].clamp(0.0, 1.0);
        let g = gg[i].clamp(0.0, 1.0);
        let b = gb[i].clamp(0.0, 1.0);
        let l = lum[i];
        let d = depth[i];
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let delta = max_c - min_c;
        let sat = if max_c > 1e-4 { delta / max_c } else { 0.0 };

        // Deterministic photo DNA mix
        if (i / step) % 19 == 0 {
            let q = (((r * 31.0) as u64) << 10)
                ^ (((g * 31.0) as u64) << 5)
                ^ ((b * 31.0) as u64);
            seed_acc ^= q;
            seed_acc = seed_acc.wrapping_mul(0x100000001b3);
        }

        if l > 0.045 {
            sat_sum += sat;
            sat_cnt += 1.0;
            tint_r += r;
            tint_g += g;
            tint_b += b;
        }

        // Foreground hero pixels weigh higher so planets/characters dominate over black space.
        // Weight hue bins by cubed saturation * luminance so vibrant pigments (Jupiter rust,
        // Naruto gold, amber lanterns, crimson leaves) aren't drowned out by dark grey shadows!
        let fg_w = 0.70 + 1.35 * d;
        if sat >= 0.22 && l >= 0.16 && l <= 0.94 {
            let hue = if delta < 1e-5 {
                0.0
            } else if max_c == r {
                ((g - b) / delta).rem_euclid(6.0)
            } else if max_c == g {
                (b - r) / delta + 2.0
            } else {
                (r - g) / delta + 4.0
            };
            let bidx = ((hue * 2.0).floor() as usize).min(11);
            let lum_boost = (0.30 + l).powi(2);
            let w = fg_w * (0.04 + sat * sat * sat * 6.5) * lum_boost;
            bin_w[bidx] += w;
            bin_r[bidx] += r * w;
            bin_g[bidx] += g * w;
            bin_b[bidx] += b * w;
            bin_sat[bidx] += sat * w;
        }
        if l >= 0.62 && l <= 0.96 {
            let w = fg_w * (0.45 + (1.0 - (l - 0.82).abs() * 2.4).max(0.1));
            hi_w += w;
            hi_rgb[0] += r * w;
            hi_rgb[1] += g * w;
            hi_rgb[2] += b * w;
        } else if l >= 0.08 && l <= 0.34 {
            let w = fg_w * (0.35 + sat * sat * 2.4);
            lo_w += w;
            lo_rgb[0] += r * w;
            lo_rgb[1] += g * w;
            lo_rgb[2] += b * w;
        }
        i += step;
    }

    let mean_sat = sat_sum / sat_cnt.max(1.0);
    let photo_seed = ((seed_acc % 100_000) as f32) / 100.0;

    // Auto-select bespoke Living Clock Art material for this exact photo
    let auto_art = if mean_sat < 0.135 {
        ClockArtMaterial::SmokedChrome
    } else {
        match archetype {
            SpatialArchetype::HorizonWater => ClockArtMaterial::WatercolorCaustic,
            SpatialArchetype::NocturnalNeon => ClockArtMaterial::NeonGlass,
            SpatialArchetype::PrismaticCrystal => ClockArtMaterial::CrystalShards,
            SpatialArchetype::SunlitNature => {
                if water_frac >= 0.16 {
                    ClockArtMaterial::WatercolorCaustic
                } else {
                    ClockArtMaterial::FlutedPrism
                }
            }
            SpatialArchetype::SpatialEditorial => {
                if dark_frac > 0.34 || mean_sat >= 0.24 {
                    ClockArtMaterial::LiquidMarble
                } else {
                    ClockArtMaterial::FlutedPrism
                }
            }
            SpatialArchetype::MinimalPure => {
                if mean_sat < 0.22 {
                    ClockArtMaterial::SmokedChrome
                } else {
                    ClockArtMaterial::FlutedPrism
                }
            }
        }
    };

    // Pure monochrome / chiaroscuro palette (never injects fake color into B&W photography!)
    if mean_sat < 0.135 {
        let tr = (tint_r / sat_cnt.max(1.0)).clamp(0.25, 0.85);
        let tg = (tint_g / sat_cnt.max(1.0)).clamp(0.25, 0.85);
        let tb = (tint_b / sat_cnt.max(1.0)).clamp(0.25, 0.85);
        let tm = ((tr + tg + tb) / 3.0).max(0.01);
        let nr = (tr / tm).clamp(0.92, 1.08);
        let ng = (tg / tm).clamp(0.92, 1.08);
        let nb = (tb / tm).clamp(0.92, 1.08);
        let pal = [
            [(0.93 * nr).clamp(0.0, 1.0), (0.94 * ng).clamp(0.0, 1.0), (0.96 * nb).clamp(0.0, 1.0)],
            [(0.65 * nr).clamp(0.0, 1.0), (0.67 * ng).clamp(0.0, 1.0), (0.71 * nb).clamp(0.0, 1.0)],
            [(0.34 * nr).clamp(0.0, 1.0), (0.36 * ng).clamp(0.0, 1.0), (0.40 * nb).clamp(0.0, 1.0)],
            [(0.09 * nr).clamp(0.0, 1.0), (0.10 * ng).clamp(0.0, 1.0), (0.12 * nb).clamp(0.0, 1.0)],
        ];
        return (pal, photo_seed, auto_art);
    }

    // Collect normalized chromatic candidates sorted by vibrant visual prominence
    let boost_pigment = |rgb: [f32; 3], sat_mul: f32, min_peak: f32| -> [f32; 3] {
        let mut r = rgb[0].clamp(0.0, 1.0);
        let mut g = rgb[1].clamp(0.0, 1.0);
        let mut b = rgb[2].clamp(0.0, 1.0);
        let peak = r.max(g).max(b);
        if peak > 0.04 && peak < min_peak {
            let sc = (min_peak / peak).min(2.2);
            r = (r * sc).clamp(0.0, 1.0);
            g = (g * sc).clamp(0.0, 1.0);
            b = (b * sc).clamp(0.0, 1.0);
        }
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        [
            (l + (r - l) * sat_mul).clamp(0.02, 0.98),
            (l + (g - l) * sat_mul).clamp(0.02, 0.98),
            (l + (b - l) * sat_mul).clamp(0.02, 0.98),
        ]
    };
    let mut cands: Vec<([f32; 3], f32)> = Vec::with_capacity(12);
    for b in 0..12 {
        if bin_w[b] > 1e-3 {
            let r = (bin_r[b] / bin_w[b]).clamp(0.0, 1.0);
            let g = (bin_g[b] / bin_w[b]).clamp(0.0, 1.0);
            let bl = (bin_b[b] / bin_w[b]).clamp(0.0, 1.0);
            let avg_s = (bin_sat[b] / bin_w[b]).clamp(0.0, 1.0);
            let avg_l = 0.2126 * r + 0.7152 * g + 0.0722 * bl;
            let vivid = boost_pigment([r, g, bl], 1.32, 0.68);
            cands.push((vivid, bin_w[b].powf(0.65) * (0.20 + avg_s * avg_s * 3.0) * (0.35 + avg_l)));
        }
    }
    cands.sort_by(|a, b| b.1.total_cmp(&a.1));

    let rgb_dist = |a: [f32; 3], b: [f32; 3]| -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };

    // Pal 0: Hero dominant photo pigment (vibrant rust orange, Naruto gold, lantern amber, etc.)
    let p0 = cands
        .first()
        .map(|c| c.0)
        .unwrap_or_else(|| boost_pigment([accent_rgb.0, accent_rgb.1, accent_rgb.2], 1.28, 0.68));

    // Pal 1: Distinct contrasting secondary pigment from the photo (e.g. slate blue, cyan smoke, crimson)
    let p1 = cands
        .iter()
        .skip(1)
        .find(|(c, _)| rgb_dist(*c, p0) >= 0.32)
        .or_else(|| cands.iter().skip(1).find(|(c, _)| rgb_dist(*c, p0) >= 0.18))
        .map(|c| c.0)
        .unwrap_or_else(|| {
            boost_pigment(
                [
                    (p0[0] * 0.45 + 0.30).clamp(0.0, 1.0),
                    (p0[1] * 0.65 + 0.26).clamp(0.0, 1.0),
                    (p0[2] * 0.85 + 0.28).clamp(0.0, 1.0),
                ],
                1.25,
                0.62,
            )
        });

    // Pal 2: Luminous cream / sky highlight swatch extracted from the photo
    let p2_raw = if hi_w > 1e-3 {
        boost_pigment(
            [
                (hi_rgb[0] / hi_w).clamp(0.55, 0.98),
                (hi_rgb[1] / hi_w).clamp(0.55, 0.98),
                (hi_rgb[2] / hi_w).clamp(0.55, 0.98),
            ],
            1.12,
            0.88,
        )
    } else {
        [
            (p0[0] * 0.30 + 0.68).clamp(0.0, 1.0),
            (p0[1] * 0.30 + 0.68).clamp(0.0, 1.0),
            (p0[2] * 0.30 + 0.68).clamp(0.0, 1.0),
        ]
    };
    let p2 = if rgb_dist(p2_raw, p0) < 0.18 {
        [
            (p2_raw[0] * 0.55 + 0.43).clamp(0.0, 1.0),
            (p2_raw[1] * 0.55 + 0.43).clamp(0.0, 1.0),
            (p2_raw[2] * 0.55 + 0.43).clamp(0.0, 1.0),
        ]
    } else {
        p2_raw
    };

    // Pal 3: Deep shadow / anchor pigment from the photo
    let p3 = if lo_w > 1e-3 {
        boost_pigment(
            [
                (lo_rgb[0] / lo_w).clamp(0.06, 0.36),
                (lo_rgb[1] / lo_w).clamp(0.06, 0.36),
                (lo_rgb[2] / lo_w).clamp(0.06, 0.36),
            ],
            1.35,
            0.28,
        )
    } else {
        [
            (p0[0] * 0.30).clamp(0.06, 0.32),
            (p0[1] * 0.30).clamp(0.06, 0.32),
            (p0[2] * 0.32).clamp(0.07, 0.34),
        ]
    };

    ([p0, p1, p2, p3], photo_seed, auto_art)
}

/// Finds the cleanest bimodal depth valley separating an isolated hero foreground layer
/// from background/midground scenery (`0.22..0.62`), or returns `1.0` when the depth field
/// is a gradual continuous landscape (no steep foreground cliff).
fn solve_fg_split_plane(depth: &[f32]) -> f32 {
    let n = depth.len();
    if n < 64 {
        return 1.0;
    }
    let mut sorted = depth.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p12 = sorted[(n * 12) / 100];
    let p92 = sorted[(n * 92) / 100];
    if (p92 - p12) < 0.34 {
        return 1.0;
    }
    const BINS: usize = 32;
    let mut hist = [0.0f32; BINS];
    for &d in depth {
        let b = ((d.clamp(0.0, 0.999) * BINS as f32) as usize).min(BINS - 1);
        hist[b] += 1.0;
    }
    let inv_n = 1.0 / n as f32;
    for h in &mut hist {
        *h *= inv_n;
    }
    // Search valley strictly inside bins spanning [0.22..0.60] that has meaningful mass BOTH below and above!
    let mut best_d = 0.44f32;
    let mut best_score = f32::NEG_INFINITY;
    for b in 7..=19 {
        let mut mass_below = 0.0f32;
        let mut mass_above = 0.0f32;
        for (i, &w) in hist.iter().enumerate() {
            if i < b {
                mass_below += w;
            } else if i > b {
                mass_above += w;
            }
        }
        if mass_below < 0.14 || mass_above < 0.08 {
            continue;
        }
        let local_density = (hist[b - 1] + hist[b] * 1.5 + hist[b + 1]) / 3.5;
        let balance = (mass_below * mass_above).sqrt();
        let score = balance * 1.4 - local_density * 3.8;
        if score > best_score {
            best_score = score;
            best_d = (b as f32 + 0.5) / BINS as f32;
        }
    }
    if best_score > 0.18 {
        best_d.clamp(0.22, 0.62)
    } else {
        1.0
    }
}

/// Packs dual 16-bit (`DXGI_FORMAT_R16G16_UNORM`, 4 bytes/texel) depth channels:
///   - `R`: Silky-smooth, gently foreground-protected parallax depth (`d_par`).
///          A tiny 3x3 soft-max (`0.50` = ~2px on 1080p) wraps backlit rims & specular jacket
///          edges solidly inside the foreground, followed by 2-pass Gaussian smoothing (`radius=3`,
///          `sigma ~= 2.4` grid cells) so `|d' * viewOff| < 0.90` everywhere — mathematically
///          preventing double outlines, ghost silhouettes, and pixelated stair-step tears!
///   - `G`: Crisp un-shredded semantic depth (`clock_depth`) for GPU 1080p RGB-guided 3D clock occlusion.
fn build_parallax_depth_and_pack_rg16(
    clean_depth: &[f32],
    clock_depth: &[f32],
    gw: usize,
    gh: usize,
) -> Vec<u8> {
    let n = gw * gh;
    let mut d_prot = vec![0.0f32; n];
    for y in 0..gh {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(gh - 1);
        for x in 0..gw {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(gw - 1);
            let mut m = clean_depth[y * gw + x];
            for ny in y0..=y1 {
                let row = ny * gw;
                for nx in x0..=x1 {
                    let v = clean_depth[row + nx];
                    if v > m {
                        m = v;
                    }
                }
            }
            let c = clean_depth[y * gw + x];
            d_prot[y * gw + x] = c + (m - c) * 0.50;
        }
    }
    let s1 = box_blur_separable(&d_prot, gw, gh, 3);
    let d_par = box_blur_separable(&s1, gw, gh, 3);

    let mut out = vec![0u8; n * 4];
    for i in 0..n {
        let r16 = (d_par[i].clamp(0.0, 1.0) * 65535.0).round() as u16;
        let g16 = (clock_depth[i].clamp(0.0, 1.0) * 65535.0).round() as u16;
        let rb = r16.to_le_bytes();
        let gb = g16.to_le_bytes();
        let o = i * 4;
        out[o] = rb[0];
        out[o + 1] = rb[1];
        out[o + 2] = gb[0];
        out[o + 3] = gb[1];
    }
    out
}

/// Flood-fills strictly border-connected pitch-black void regions (outer space around planets,
/// pitch-black studio backdrops) while REFUSING to cross into solid neural foreground (black hair
/// or shadowed planet limbs), and closes isolated star/bokeh islands suspended inside the void so
/// background dust specks never pop out as depth warts.
fn compute_depth_guarded_void_mask(
    lum: &[f32],
    grad: &[f32],
    depth: &[f32],
    gw: usize,
    gh: usize,
) -> Vec<f32> {
    let n = gw * gh;
    let mut visited = vec![0u8; n];
    let mut queue = Vec::with_capacity(n / 4);
    let is_void = |idx: usize| -> bool {
        (lum[idx] < 0.014 && grad[idx] < 0.018 && depth[idx] < 0.44)
            || (lum[idx] < 0.004 && grad[idx] < 0.004 && depth[idx] < 0.68)
    };

    for x in 0..gw {
        for y in [0usize, gh.saturating_sub(1)] {
            let idx = y * gw + x;
            if visited[idx] == 0 && is_void(idx) {
                visited[idx] = 1;
                queue.push(idx);
            }
        }
    }
    for y in 0..gh {
        for x in [0usize, gw.saturating_sub(1)] {
            let idx = y * gw + x;
            if visited[idx] == 0 && is_void(idx) {
                visited[idx] = 1;
                queue.push(idx);
            }
        }
    }

    let mut head = 0usize;
    while head < queue.len() {
        let cur = queue[head];
        head += 1;
        let cx = cur % gw;
        let cy = cur / gw;
        let nbrs = [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ];
        for (nx, ny) in nbrs {
            if nx < gw && ny < gh {
                let ni = ny * gw + nx;
                if visited[ni] == 0 && is_void(ni) {
                    visited[ni] = 1;
                    queue.push(ni);
                }
            }
        }
    }

    // Close tiny isolated star / bokeh speck islands (`depth < 0.44`) completely enclosed inside
    // the black void so floating bokeh dots don't stick up as bumpy depth spots.
    let mut closed = visited.clone();
    const MAX_R: usize = 8;
    for y in 0..gh {
        for x in 0..gw {
            let idx = y * gw + x;
            if visited[idx] != 0 || depth[idx] >= 0.44 {
                continue;
            }
            let hit_l = (1..=MAX_R).any(|r| x >= r && visited[y * gw + (x - r)] != 0);
            let hit_r = (1..=MAX_R).any(|r| x + r < gw && visited[y * gw + (x + r)] != 0);
            let hit_u = (1..=MAX_R).any(|r| y >= r && visited[(y - r) * gw + x] != 0);
            let hit_d = (1..=MAX_R).any(|r| y + r < gh && visited[(y + r) * gw + x] != 0);
            if (hit_l && hit_r) && (hit_u && hit_d) {
                closed[idx] = 1;
            }
        }
    }

    let raw: Vec<f32> = closed.into_iter().map(|v| v as f32).collect();
    box_blur_separable(&raw, gw, gh, 2)
}

/// Computes a foreground contour + monochrome portrait lock so 2-phase flow advection never melts
/// sharp planet limbs, backlit chins, lips, eyes, or B&W portrait silhouettes.
fn compute_depth_contour_and_mono_lock(
    depth: &[f32],
    gr: &[f32],
    gg: &[f32],
    gb: &[f32],
    lum: &[f32],
    gw: usize,
    gh: usize,
) -> Vec<f32> {
    let n = gw * gh;
    let mut raw = vec![0.0f32; n];
    for y in 1..(gh.saturating_sub(1)) {
        for x in 1..(gw.saturating_sub(1)) {
            let i = y * gw + x;
            let dx = (depth[i + 1] - depth[i - 1]).abs();
            let dy = (depth[i + gw] - depth[i - gw]).abs();
            let edge = ((dx + dy - 0.030) / 0.10).clamp(0.0, 1.0);
            let max_c = gr[i].max(gg[i]).max(gb[i]);
            let min_c = gr[i].min(gg[i]).min(gb[i]);
            let sat = if max_c > 1e-4 { (max_c - min_c) / max_c } else { 0.0 };
            // Lock foreground monochrome/grayscale faces & illuminated subjects solid!
            let mono_fg = if sat < 0.14 && depth[i] > 0.32 && lum[i] > 0.06 {
                ((depth[i] - 0.28) / 0.22).clamp(0.0, 1.0) * 0.98
            } else {
                0.0
            };
            raw[i] = edge.max(mono_fg);
        }
    }
    box_blur_separable(&raw, gw, gh, 2)
}

/// Builds a tight, directional single-hop background-infill texture (`RGBA8`) ONLY inside a thin
/// silhouette margin (`1..=12` grid cells = `~3..34px` on 1080p) behind genuine depth cliffs
/// (`depth_drop >= 0.10`). Interiors of faces, landscapes, docks, and galaxies keep `alpha = 0` so
/// 90-96% of pixels render purely from native 4K photo data without blurring, and inverse-4th-power
/// distance weighting locks strictly to the immediate adjacent background color with zero halo bleed!
fn build_disocclusion_bg_fill(
    gr: &[f32],
    gg: &[f32],
    gb: &[f32],
    depth: &[f32],
    gw: usize,
    gh: usize,
) -> Vec<u8> {
    let n = gw * gh;
    let mut d_grad = vec![0.0f32; n];
    for y in 1..(gh.saturating_sub(1)) {
        for x in 1..(gw.saturating_sub(1)) {
            let i = y * gw + x;
            d_grad[i] = (depth[i + 1] - depth[i - 1]).abs() + (depth[i + gw] - depth[i - gw]).abs();
        }
    }

    const RAYS: [(f32, f32); 12] = [
        (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0),
        (0.866, 0.5), (-0.866, 0.5), (0.866, -0.5), (-0.866, -0.5),
        (0.5, 0.866), (-0.5, 0.866), (0.5, -0.866), (-0.5, -0.866),
    ];
    const DISTS: [f32; 8] = [1.0, 2.0, 3.0, 4.5, 6.0, 8.0, 10.0, 12.0];

    let mut out_r = gr.to_vec();
    let mut out_g = gg.to_vec();
    let mut out_b = gb.to_vec();
    let mut filled = vec![0u8; n];
    let gw_i = gw as isize;
    let gh_i = gh as isize;

    for y in 0..gh {
        for x in 0..gw {
            let idx = y * gw + x;
            let cur_d = depth[idx];
            if cur_d < 0.14 && d_grad[idx] < 0.08 {
                continue;
            }
            // Genuine cliff threshold: neighbor background must drop substantially below `cur_d`
            // AND sit on a flat plateau (`d_grad < 0.045`) with a +1.0 inward step past any slope halo!
            let thresh = (cur_d - 0.17).min(cur_d * 0.74);
            let mut sum_w = 0.0f32;
            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;

            for &(dx, dy) in &RAYS {
                for &df in &DISTS {
                    let nx = ((x as f32 + dx * df).round() as isize).clamp(0, gw_i - 1) as usize;
                    let ny = ((y as f32 + dy * df).round() as isize).clamp(0, gh_i - 1) as usize;
                    let ni = ny * gw + nx;
                    if depth[ni] <= thresh && d_grad[ni] < 0.048 {
                        // Step 1 cell further along ray to clear any foreground color bleed on rim
                        let sx = ((x as f32 + dx * (df + 1.2)).round() as isize).clamp(0, gw_i - 1) as usize;
                        let sy = ((y as f32 + dy * (df + 1.2)).round() as isize).clamp(0, gh_i - 1) as usize;
                        let si = sy * gw + sx;
                        let use_i = if depth[si] <= depth[ni] + 0.04 { si } else { ni };
                        // 4th-power decay tightly anchors strictly to the closest adjacent edge
                        let w = 1.0 / (df + 0.5).powi(4);
                        sum_w += w;
                        acc_r += gr[use_i] * w;
                        acc_g += gg[use_i] * w;
                        acc_b += gb[use_i] * w;
                        break;
                    }
                }
            }
            if sum_w > 1e-7 {
                out_r[idx] = acc_r / sum_w;
                out_g[idx] = acc_g / sum_w;
                out_b[idx] = acc_b / sum_w;
                filled[idx] = 1;
            }
        }
    }

    let mut out = vec![0u8; n * 4];
    for y in 0..gh {
        for x in 0..gw {
            let idx = y * gw + x;
            let (r, g, b) = if filled[idx] != 0 {
                let mut sr = out_r[idx] * 2.5;
                let mut sg = out_g[idx] * 2.5;
                let mut sb = out_b[idx] * 2.5;
                let mut sw = 2.5f32;
                for (ox, oy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = (x as isize + ox).clamp(0, gw_i - 1) as usize;
                    let ny = (y as isize + oy).clamp(0, gh_i - 1) as usize;
                    let ni = ny * gw + nx;
                    if filled[ni] != 0 {
                        sr += out_r[ni];
                        sg += out_g[ni];
                        sb += out_b[ni];
                        sw += 1.0;
                    }
                }
                (sr / sw, sg / sw, sb / sw)
            } else {
                (gr[idx], gg[idx], gb[idx])
            };
            out[idx * 4] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[idx * 4 + 1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[idx * 4 + 2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[idx * 4 + 3] = if filled[idx] != 0 { 255 } else { 0 };
        }
    }
    out
}

/// Computes photo-harmonized WCAG-safe ink & soft halo colors from the photo's accent color
/// and unoccluded backdrop luminance (`bg_l`).
fn compute_harmonized_clock_ink(bg_l: f32, accent_rgb: (f32, f32, f32)) -> ((u8, u8, u8), (u8, u8, u8)) {
    // Only flip to dark editorial ink on genuinely bright white/cream backdrops (> 0.69);
    // twilight/sunset skies look far cleaner with luminous ivory ink + soft shadow.
    let dark_bg = bg_l < 0.69;
    let (ar, ag, ab) = (
        accent_rgb.0.clamp(0.0, 1.0),
        accent_rgb.1.clamp(0.0, 1.0),
        accent_rgb.2.clamp(0.0, 1.0),
    );
    if dark_bg {
        // Luminous tinted ivory/ice ink (subtle 18% photo harmony while staying bright & crisp)
        let r = (0.96 * 0.82 + ar.max(0.65) * 0.18).clamp(0.84, 1.0);
        let g = (0.97 * 0.82 + ag.max(0.65) * 0.18).clamp(0.84, 1.0);
        let b = (0.99 * 0.82 + ab.max(0.65) * 0.18).clamp(0.84, 1.0);
        (
            ((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8),
            (8, 12, 20),
        )
    } else {
        // Deep editorial charcoal subtly tinted with the photo's deep complement
        let r = (0.07 * 0.78 + (ar * 0.24) * 0.22).clamp(0.04, 0.16);
        let g = (0.09 * 0.78 + (ag * 0.24) * 0.22).clamp(0.04, 0.17);
        let b = (0.13 * 0.78 + (ab * 0.26) * 0.22).clamp(0.06, 0.20);
        (
            ((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8),
            (246, 249, 255),
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn solve_quiet_zone_for_pos(
    clock_pos: u8,
    depth: &[f32],
    lum: &[f32],
    grad: &[f32],
    subject_lock: &[f32],
    accent_rgb: (f32, f32, f32),
    mean_lum: f32,
    gw: usize,
    gh: usize,
) -> QuietZoneHint {
    let candidates: &[(f32, f32)] = match clock_pos {
        1 => &[(0.23, 0.16), (0.23, 0.22), (0.23, 0.28), (0.23, 0.34)],
        2 => &[(0.50, 0.16), (0.50, 0.22), (0.50, 0.28), (0.50, 0.34)],
        3 => &[(0.77, 0.16), (0.77, 0.22), (0.77, 0.28), (0.77, 0.34)],
        _ => &[
            (0.50, 0.16),
            (0.50, 0.22),
            (0.50, 0.28),
            (0.50, 0.34),
            (0.24, 0.16),
            (0.24, 0.22),
            (0.24, 0.28),
            (0.24, 0.34),
            (0.76, 0.16),
            (0.76, 0.22),
            (0.76, 0.28),
            (0.76, 0.34),
        ],
    };
    let (def_ink, def_halo) = compute_harmonized_clock_ink(mean_lum, accent_rgb);
    let mut best_qz = QuietZoneHint {
        center_x: candidates[0].0,
        center_y: 0.20,
        bg_luminance: mean_lum,
        ink_rgb: def_ink,
        halo_rgb: def_halo,
        clock_depth_plane: 0.85,
        has_foreground_overlap: false,
    };
    let mut best_score = f32::NEG_INFINITY;
    for &(cx_f, cy_f) in candidates {
        let (plane, has_ov, upper_occ, lower_occ) =
            evaluate_clock_depth_box(cx_f, cy_f, depth, gw, gh);
        let cx = (cx_f * gw as f32) as isize;
        let cy = (cy_f * gh as f32) as isize;
        let hw = (gw as f32 * 0.15) as isize;
        let top_h = (gh as f32 * 0.09) as isize;
        let bot_h = (gh as f32 * 0.09) as isize;
        let mut g_sum = 0.0f32;
        let mut l_vis_sum = 0.0f32;
        let mut l_vis_cnt = 0.0f32;
        let mut d_top_sum = 0.0f32;
        let mut d_top_cnt = 0.0f32;
        let mut lock_sum = 0.0f32;
        let mut cnt = 0.0f32;
        for y in (cy - top_h).max(0)..=(cy + bot_h).min(gh as isize - 1) {
            for x in (cx - hw).max(0)..=(cx + hw).min(gw as isize - 1) {
                let idx = y as usize * gw + x as usize;
                g_sum += grad[idx];
                lock_sum += subject_lock[idx];
                cnt += 1.0;
                if y <= cy + bot_h / 4 {
                    d_top_sum += depth[idx];
                    d_top_cnt += 1.0;
                }
                if !has_ov || depth[idx] <= plane + 0.02 {
                    l_vis_sum += lum[idx];
                    l_vis_cnt += 1.0;
                }
            }
        }
        let avg_g = g_sum / cnt.max(1.0);
        let avg_l = l_vis_sum / l_vis_cnt.max(1.0);
        let avg_d_top = d_top_sum / d_top_cnt.max(1.0);
        let avg_lock = lock_sum / cnt.max(1.0);
        let center_bonus = if clock_pos == 0 && (cx_f - 0.50).abs() < 0.05 { 0.12 } else { 0.0 };
        let tuck_bonus = if has_ov && upper_occ <= 0.16 && (0.06..=0.45).contains(&lower_occ) {
            0.46
        } else if has_ov {
            0.22
        } else {
            0.0
        };
        let high_clean_bias = if (cy_f - 0.34).abs() < 0.02 && !has_ov { -0.22 } else { 0.0 };
        let score = (1.0 - avg_g * 5.2)
            + (1.0 - avg_d_top) * 0.85
            - avg_lock * 0.95
            - upper_occ * 1.4
            + center_bonus
            + tuck_bonus
            + high_clean_bias;
        if score > best_score {
            best_score = score;
            let (ink_rgb, halo_rgb) = compute_harmonized_clock_ink(avg_l, accent_rgb);
            best_qz = QuietZoneHint {
                center_x: cx_f,
                center_y: cy_f,
                bg_luminance: avg_l,
                ink_rgb,
                halo_rgb,
                clock_depth_plane: plane,
                has_foreground_overlap: has_ov,
            };
        }
    }
    best_qz
}

fn weights_for_single_archetype(arch: SpatialArchetype) -> SpatialStyleWeights {
    let mut w = SpatialStyleWeights::default();
    match arch {
        SpatialArchetype::PrismaticCrystal => w.prism = 1.0,
        SpatialArchetype::NocturnalNeon => w.neon = 1.0,
        SpatialArchetype::HorizonWater => w.water = 1.0,
        SpatialArchetype::SunlitNature => w.sunlit = 1.0,
        SpatialArchetype::SpatialEditorial => w.editorial = 1.0,
        SpatialArchetype::MinimalPure => w.minimal = 1.0,
    }
    w
}

#[inline]
fn srgb_to_lin(c: f32) -> f32 {
    c.clamp(0.0, 1.0).powf(2.2)
}

#[inline]
fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let d = max_c - min_c;
    let s = if max_c > 1e-4 { d / max_c } else { 0.0 };
    let h = if d < 1e-4 {
        0.0
    } else if (max_c - r).abs() < 1e-5 {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if (max_c - g).abs() < 1e-5 {
        (((b - r) / d) + 2.0) / 6.0
    } else {
        (((r - g) / d) + 4.0) / 6.0
    };
    (h, s, max_c)
}

fn box_blur_separable(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0.0f32; w * h];
    let mut dst = vec![0.0f32; w * h];
    let r = radius as isize;
    let inv_k = 1.0 / (2 * radius + 1) as f32;

    // Horizontal pass with running prefix sum
    for y in 0..h {
        let row = y * w;
        let mut acc = 0.0f32;
        for dx in -r..=r {
            let sx = dx.clamp(0, w as isize - 1) as usize;
            acc += src[row + sx];
        }
        tmp[row] = acc * inv_k;
        for x in 1..w {
            let add_x = (x as isize + r).min(w as isize - 1) as usize;
            let rem_x = (x as isize - r - 1).max(0) as usize;
            acc += src[row + add_x] - src[row + rem_x];
            tmp[row + x] = acc * inv_k;
        }
    }

    // Vertical pass
    for x in 0..w {
        let mut acc = 0.0f32;
        for dy in -r..=r {
            let sy = dy.clamp(0, h as isize - 1) as usize;
            acc += tmp[sy * w + x];
        }
        dst[x] = acc * inv_k;
        for y in 1..h {
            let add_y = (y as isize + r).min(h as isize - 1) as usize;
            let rem_y = (y as isize - r - 1).max(0) as usize;
            acc += tmp[add_y * w + x] - tmp[rem_y * w + x];
            dst[y * w + x] = acc * inv_k;
        }
    }
    dst
}

fn joint_bilateral_pass(
    depth: &[f32],
    guide_r: &[f32],
    guide_g: &[f32],
    guide_b: &[f32],
    w: usize,
    h: usize,
    radius: isize,
    sigma_color: f32,
) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    let inv_2sc2 = 1.0 / (2.0 * sigma_color * sigma_color).max(1e-5);
    let inv_2ss2 = 1.0 / (2.0 * (radius as f32 * 0.65).powi(2)).max(1e-5);
    for y in 0..h {
        let y0 = (y as isize - radius).max(0) as usize;
        let y1 = (y as isize + radius).min(h as isize - 1) as usize;
        for x in 0..w {
            let idx = y * w + x;
            let cr = guide_r[idx];
            let cg = guide_g[idx];
            let cb = guide_b[idx];
            let x0 = (x as isize - radius).max(0) as usize;
            let x1 = (x as isize + radius).min(w as isize - 1) as usize;
            let mut sum_w = 0.0f32;
            let mut sum_v = 0.0f32;
            for ny in y0..=y1 {
                let dy = (ny as isize - y as isize) as f32;
                let row = ny * w;
                for nx in x0..=x1 {
                    let dx = (nx as isize - x as isize) as f32;
                    let nidx = row + nx;
                    let dr = guide_r[nidx] - cr;
                    let dg = guide_g[nidx] - cg;
                    let db = guide_b[nidx] - cb;
                    let c2 = dr * dr + dg * dg + db * db;
                    let s2 = dx * dx + dy * dy;
                    let wt = (-c2 * inv_2sc2 - s2 * inv_2ss2).exp();
                    sum_w += wt;
                    sum_v += depth[nidx] * wt;
                }
            }
            out[idx] = if sum_w > 1e-6 { sum_v / sum_w } else { depth[idx] };
        }
    }
    out
}

fn evaluate_clock_depth_box(
    cx_f: f32,
    cy_f: f32,
    depth: &[f32],
    gw: usize,
    gh: usize,
) -> (f32, bool, f32, f32) {
    // Apple iOS Lock Screen depth-clock rule:
    //  - The TOP 55% of the clock digits must remain >= 84% UNOCCLUDED so time is always legible!
    //  - ONLY the BOTTOM 45% may dip behind a foreground peak, spire, umbrella, or treeline!
    let cx = (cx_f * gw as f32) as isize;
    let cy = (cy_f * gh as f32) as isize;
    // Match the true visual width of the rendered clock digits (~18% of screen width) so a
    // character's head sitting right inside HH/:/MM can never slip past an overly wide box!
    let half_w = (gw as f32 * 0.092) as isize;
    let third_l = cx - half_w / 3;
    let third_r = cx + half_w / 3;
    let top_h = (gh as f32 * 0.085) as isize;
    let bot_h = (gh as f32 * 0.095) as isize;
    let split_y = cy + (bot_h / 5);

    let mut upper_depths = Vec::with_capacity(256);
    let mut upper_left_depths = Vec::with_capacity(96);
    let mut upper_mid_depths = Vec::with_capacity(96);
    let mut upper_right_depths = Vec::with_capacity(96);
    let mut lower_depths = Vec::with_capacity(256);
    for y in (cy - top_h).max(0)..=(cy + bot_h).min(gh as isize - 1) {
        for x in (cx - half_w).max(0)..=(cx + half_w).min(gw as isize - 1) {
            let d = depth[y as usize * gw + x as usize];
            if y <= split_y {
                upper_depths.push(d);
                if x < third_l {
                    upper_left_depths.push(d);
                } else if x <= third_r {
                    upper_mid_depths.push(d);
                } else {
                    upper_right_depths.push(d);
                }
            } else {
                lower_depths.push(d);
            }
        }
    }
    if upper_depths.is_empty() || lower_depths.is_empty() {
        return (0.86, false, 0.0, 0.0);
    }
    upper_depths.sort_by(|a, b| a.total_cmp(b));
    lower_depths.sort_by(|a, b| a.total_cmp(b));

    // Place candidate depth plane above the far-sky floor so ONLY the bottom 10-35% of digits
    // tucks cleanly behind peaks, roofs, umbrellas, or planet limbs — keeping left (`HH`), center
    // (`:`), and right (`MM`) upper digit strips legible (never erasing a digit behind a head!).
    let up_p80 = upper_depths[(upper_depths.len() * 80) / 100];
    let up_p25 = upper_depths[(upper_depths.len() * 25) / 100];
    let lo_p85 = lower_depths[(lower_depths.len() * 85) / 100];
    let lo_p95 = lower_depths[(lower_depths.len() * 95) / 100];

    let plane = (up_p80 + 0.025).min(up_p25 + 0.24).max(up_p25 + 0.10).clamp(0.14, 0.78);
    let occ_frac = |vals: &[f32]| -> f32 {
        if vals.is_empty() {
            0.0
        } else {
            vals.iter().filter(|&&d| d > plane + 0.025).count() as f32 / vals.len() as f32
        }
    };
    let upper_occ = occ_frac(&upper_depths);
    let upper_l_occ = occ_frac(&upper_left_depths);
    let upper_m_occ = occ_frac(&upper_mid_depths);
    let upper_r_occ = occ_frac(&upper_right_depths);
    let lower_occ = occ_frac(&lower_depths);
    let total_occ = (upper_occ * upper_depths.len() as f32 + lower_occ * lower_depths.len() as f32)
        / (upper_depths.len() + lower_depths.len()) as f32;

    let fg_gap = lo_p95 - up_p25;
    let valid_overlap = fg_gap >= 0.14
        && lo_p85 >= plane + 0.04
        && upper_occ <= 0.18
        && upper_l_occ <= 0.24
        && upper_m_occ <= 0.24
        && upper_r_occ <= 0.24
        && lower_occ >= 0.06
        && total_occ <= 0.32;

    if valid_overlap {
        (plane, true, upper_occ, lower_occ)
    } else {
        (0.88, false, upper_occ, lower_occ)
    }
}

fn recompute_clock_depth_plane(qz: &mut QuietZoneHint, depth: &[f32], gw: usize, gh: usize) {
    let (plane, overlap, _, _) = evaluate_clock_depth_box(qz.center_x, qz.center_y, depth, gw, gh);
    qz.clock_depth_plane = plane;
    qz.has_foreground_overlap = overlap;
}

/// Analyzes any BGRA8 photo (`w x h`) into a non-repetitive scene archetype, edge-snapped 3D depth,
/// directional flow tensor, emissive/prismatic highlight mask, strict water mask, and quiet-zone clock hint.
pub fn analyze_photo_bgra(bgra: &[u8], w: u32, h: u32) -> SpatialSceneAnalysis {
    let t0 = Instant::now();
    let gw = ANALYSIS_W;
    let gh = ANALYSIS_H;
    let n = gw * gh;

    let mut gr = vec![0.0f32; n];
    let mut gg = vec![0.0f32; n];
    let mut gb = vec![0.0f32; n];
    let mut lum = vec![0.0f32; n];
    let mut sat = vec![0.0f32; n];
    let mut val = vec![0.0f32; n];
    let mut hue = vec![0.0f32; n];

    if w > 0 && h > 0 && bgra.len() >= (w as usize) * (h as usize) * 4 {
        let sw = w as usize;
        let sh = h as usize;
        for y in 0..gh {
            let y0 = (y * sh) / gh;
            let y1 = (((y + 1) * sh) / gh).max(y0 + 1).min(sh);
            let step_y = ((y1 - y0) / 3).max(1);
            for x in 0..gw {
                let x0 = (x * sw) / gw;
                let x1 = (((x + 1) * sw) / gw).max(x0 + 1).min(sw);
                let step_x = ((x1 - x0) / 3).max(1);
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;
                let mut cnt = 0.0f32;
                let mut yy = y0;
                while yy < y1 {
                    let row = yy * sw;
                    let mut xx = x0;
                    while xx < x1 {
                        let p = (row + xx) * 4;
                        sb += bgra[p] as f32;
                        sg += bgra[p + 1] as f32;
                        sr += bgra[p + 2] as f32;
                        cnt += 1.0;
                        xx += step_x;
                    }
                    yy += step_y;
                }
                let inv = 1.0 / (cnt.max(1.0) * 255.0);
                let r = (sr * inv).clamp(0.0, 1.0);
                let g = (sg * inv).clamp(0.0, 1.0);
                let b = (sb * inv).clamp(0.0, 1.0);
                let idx = y * gw + x;
                gr[idx] = r;
                gg[idx] = g;
                gb[idx] = b;
                lum[idx] = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let (hh, ss, vv) = rgb_to_hsv(r, g, b);
                hue[idx] = hh;
                sat[idx] = ss;
                val[idx] = vv;
            }
        }
    }

    // 1. Luminance histogram & global tone statistics
    let mut lum_hist = [0u32; 64];
    let mut sum_lum = 0.0f32;
    let mut dark_cnt = 0usize;
    let mut bright_cnt = 0usize;
    for &l in &lum {
        sum_lum += l;
        if l < 0.22 {
            dark_cnt += 1;
        }
        if l > 0.72 {
            bright_cnt += 1;
        }
        let bin = ((l * 63.0).round() as usize).min(63);
        lum_hist[bin] += 1;
    }
    let percentile = |pct: f32| -> f32 {
        let target = ((n as f32) * pct) as u32;
        let mut acc = 0u32;
        for (i, &c) in lum_hist.iter().enumerate() {
            acc += c;
            if acc >= target {
                return i as f32 / 63.0;
            }
        }
        1.0
    };
    let p15 = percentile(0.15);
    let p95 = percentile(0.95);
    let mean_lum = sum_lum / n as f32;
    let dark_frac = dark_cnt as f32 / n as f32;
    let bright_frac = bright_cnt as f32 / n as f32;
    let contrast_span = (p95 - p15).clamp(0.0, 1.0);

    // 2. Sobel gradients + 2D Structure Tensor (for true strand/cloud/water flow direction!)
    let mut gx_arr = vec![0.0f32; n];
    let mut gy_arr = vec![0.0f32; n];
    let mut grad = vec![0.0f32; n];
    let mut jxx = vec![0.0f32; n];
    let mut jxy = vec![0.0f32; n];
    let mut jyy = vec![0.0f32; n];
    let mut sum_grad = 0.0f32;
    let mut low_detail_cnt = 0usize;

    for y in 1..(gh - 1) {
        for x in 1..(gw - 1) {
            let idx = y * gw + x;
            let tl = lum[(y - 1) * gw + (x - 1)];
            let tc = lum[(y - 1) * gw + x];
            let tr = lum[(y - 1) * gw + (x + 1)];
            let ml = lum[y * gw + (x - 1)];
            let mr = lum[y * gw + (x + 1)];
            let bl = lum[(y + 1) * gw + (x - 1)];
            let bc = lum[(y + 1) * gw + x];
            let br = lum[(y + 1) * gw + (x + 1)];

            let gx = (-tl - 2.0 * ml - bl + tr + 2.0 * mr + br) * 0.25;
            let gy = (-tl - 2.0 * tc - tr + bl + 2.0 * bc + br) * 0.25;
            let gm = gx.hypot(gy);
            gx_arr[idx] = gx;
            gy_arr[idx] = gy;
            grad[idx] = gm;
            jxx[idx] = gx * gx;
            jxy[idx] = gx * gy;
            jyy[idx] = gy * gy;
            sum_grad += gm;
            if gm < 0.032 {
                low_detail_cnt += 1;
            }
        }
    }
    let mean_grad = sum_grad / n as f32;
    let low_detail_frac = low_detail_cnt as f32 / n as f32;

    let jxx_s = box_blur_separable(&jxx, gw, gh, 4);
    let jxy_s = box_blur_separable(&jxy, gw, gh, 4);
    let jyy_s = box_blur_separable(&jyy, gw, gh, 4);
    let lum_blur = box_blur_separable(&lum, gw, gh, 7);
    let grad_blur = box_blur_separable(&grad, gw, gh, 5);

    let mut coherency = vec![0.0f32; n];
    let mut flow_dx = vec![0.0f32; n];
    let mut flow_dy = vec![0.0f32; n];
    for i in 0..n {
        let a = jxx_s[i];
        let b = jxy_s[i];
        let c = jyy_s[i];
        let trace = a + c;
        let diff = a - c;
        let disc = (diff * diff + 4.0 * b * b).sqrt();
        let l1 = 0.5 * (trace + disc);
        let l2 = (0.5 * (trace - disc)).max(0.0);
        let coh = if l1 + l2 > 1e-6 {
            ((l1 - l2) / (l1 + l2 + 1e-5)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        coherency[i] = coh;
        // Tangent along structure (perpendicular to gradient eigenvector)
        let grad_ang = 0.5 * (2.0 * b).atan2(diff);
        let tang_ang = grad_ang + std::f32::consts::FRAC_PI_2;
        let mut vx = tang_ang.cos();
        let mut vy = tang_ang.sin();
        // Canonicalize flow direction: prefer gentle rightward drift (or downward if nearly vertical)
        if vx.abs() >= 0.25 {
            if vx < 0.0 {
                vx = -vx;
                vy = -vy;
            }
        } else if vy < 0.0 {
            vx = -vx;
            vy = -vy;
        }
        flow_dx[i] = vx;
        flow_dy[i] = vy;
    }

    // 3. Sky & horizon detection (column flood from top band, sunset-cloud aware!)
    let mut sky_mask = vec![0.0f32; n];
    let mut col_horizon = vec![0.45f32; gw];
    let mut sky_cnt = 0usize;
    let mut day_sky_cnt = 0usize;
    for x in 0..gw {
        let mut top_r = 0.0f32;
        let mut top_g = 0.0f32;
        let mut top_b = 0.0f32;
        let top_rows = 5usize.min(gh);
        for y in 0..top_rows {
            let idx = y * gw + x;
            top_r += gr[idx];
            top_g += gg[idx];
            top_b += gb[idx];
        }
        top_r /= top_rows as f32;
        top_g /= top_rows as f32;
        top_b /= top_rows as f32;
        let top_l = 0.2126 * top_r + 0.7152 * top_g + 0.0722 * top_b;
        let top_smooth = grad[x] < 0.14 && grad[gw + x] < 0.14;
        let mut stop_y = 0usize;
        let max_sky_y = (gh * 66) / 100;
        let mut run_r = top_r;
        let mut run_g = top_g;
        let mut run_b = top_b;
        let mut run_l = top_l;
        let mut hard_edge_streak = 0u32;
        for y in 0..max_sky_y {
            let idx = y * gw + x;
            let dr = gr[idx] - run_r;
            let dg = gg[idx] - run_g;
            let db = gb[idx] - run_b;
            let cdist = (dr * dr + dg * dg + db * db).sqrt();
            let l = lum[idx];
            // Allow smooth sunset blue -> peach -> gold transitions AND colorful painted clouds
            // while rejecting achromatic high-detail white hair/crystals and dark foreground silhouettes!
            let is_bright_cloud = l > 0.46
                && grad[idx] < 0.19
                && (sat[idx] > 0.13 || (top_smooth && grad_blur[idx] < 0.055));
            let dark_silhouette_hit = y > 5 && l < run_l - 0.18 && grad[idx] > 0.075 && !is_bright_cloud;
            let sharp_boundary_hit = y > 4
                && ((cdist > 0.24 && !is_bright_cloud) || (grad[idx] > 0.24 && !is_bright_cloud));
            if grad[idx] > 0.15 && !is_bright_cloud {
                hard_edge_streak += 1;
            } else {
                hard_edge_streak = 0;
            }
            if dark_silhouette_hit || sharp_boundary_hit || (y > 6 && hard_edge_streak >= 2) {
                break;
            }
            // Reject high-detail portrait hair/crystals touching the top border
            if !top_smooth && y > 4 && grad_blur[idx] > 0.085 && !is_bright_cloud {
                break;
            }
            let sky_conf = if l > 0.12 && top_l > 0.10 {
                if is_bright_cloud {
                    (1.0 - (grad[idx] / 0.34).clamp(0.0, 0.55)).clamp(0.45, 1.0)
                } else {
                    (1.0 - (grad[idx] / 0.24).clamp(0.0, 0.85))
                        * (1.0 - (grad_blur[idx] / 0.14).clamp(0.0, 0.65))
                }
            } else {
                0.0
            };
            sky_mask[idx] = sky_conf.clamp(0.0, 1.0);
            if sky_conf > 0.35 && l > 0.13 && top_l > 0.11 {
                sky_cnt += 1;
                if l > 0.28 && (gb[idx] >= gr[idx] * 0.45 || l > 0.54) {
                    day_sky_cnt += 1;
                }
            }
            run_r = run_r * 0.82 + gr[idx] * 0.18;
            run_g = run_g * 0.82 + gg[idx] * 0.18;
            run_b = run_b * 0.82 + gb[idx] * 0.18;
            run_l = run_l * 0.82 + l * 0.18;
            stop_y = y;
        }
        col_horizon[x] = (stop_y as f32 / gh as f32).clamp(0.10, 0.72);
    }
    // 2-pass separable Gaussian-like blur eliminates any sharp vertical column-scan curtain in sunlit Mie shafts!
    let sky_mask = box_blur_separable(&box_blur_separable(&sky_mask, gw, gh, 6), gw, gh, 6);
    let mut sorted_h = col_horizon.clone();
    sorted_h.sort_by(|a, b| a.total_cmp(b));
    // 68th percentile avoids trees/windmills/buildings on the flanks dragging the horizon up
    let horizon_y = sorted_h[(gw * 68) / 100].clamp(0.24, 0.72);
    let sky_frac = sky_cnt as f32 / n as f32;
    let day_sky_frac = day_sky_cnt as f32 / n as f32;

    // Brightest upper-region light source position (for directional sunbeams / specular origin)
    let mut sun_w_sum = 0.0f32;
    let mut sun_x_sum = 0.0f32;
    let mut sun_y_sum = 0.0f32;
    let mut sun_max_lum = 0.0f32;
    for y in 0..((gh * 62) / 100) {
        for x in 0..gw {
            let idx = y * gw + x;
            let l = lum[idx];
            if l > sun_max_lum {
                sun_max_lum = l;
            }
            let w_sun = ((l - 0.65).max(0.0)).powi(2) * (0.25 + 0.75 * sky_mask[idx]);
            if w_sun > 1e-4 {
                sun_w_sum += w_sun;
                sun_x_sum += (x as f32 / gw as f32) * w_sun;
                sun_y_sum += (y as f32 / gh as f32) * w_sun;
            }
        }
    }
    let sun_uv = if sun_w_sum > 0.02 {
        (
            (sun_x_sum / sun_w_sum).clamp(0.08, 0.92),
            (sun_y_sum / sun_w_sum).clamp(0.06, 0.55),
        )
    } else {
        (0.68, 0.18)
    };

    // 4. Geodesic Border-Connected Background Saliency (Fast Sweeping 4 passes)
    //    Seed ONLY from the top edge and upper flanks (top 34%), NEVER the lower foreground walls/ground!
    let mut bg_dist = vec![1e6f32; n];
    for x in 0..gw {
        bg_dist[x] = 0.0; // top edge
    }
    for y in 0..((gh * 34) / 100) {
        bg_dist[y * gw] = 0.0; // upper-left edge
        bg_dist[y * gw + (gw - 1)] = 0.0; // upper-right edge
    }
    let step_cost = |a: usize, b: usize| -> f32 {
        let dr = gr[a] - gr[b];
        let dg = gg[a] - gg[b];
        let db = gb[a] - gb[b];
        (dr * dr + dg * dg + db * db).sqrt() + 0.0045
    };
    for _pass in 0..2 {
        // Sweep TL -> BR
        for y in 1..gh {
            for x in 1..gw {
                let i = y * gw + x;
                let mut d = bg_dist[i];
                let d_l = bg_dist[i - 1] + step_cost(i, i - 1);
                let d_u = bg_dist[i - gw] + step_cost(i, i - gw);
                if d_l < d { d = d_l; }
                if d_u < d { d = d_u; }
                bg_dist[i] = d;
            }
        }
        // Sweep BR -> TL
        for y in (0..(gh - 1)).rev() {
            for x in (0..(gw - 1)).rev() {
                let i = y * gw + x;
                let mut d = bg_dist[i];
                let d_r = bg_dist[i + 1] + step_cost(i, i + 1);
                let d_d = bg_dist[i + gw] + step_cost(i, i + gw);
                if d_r < d { d = d_r; }
                if d_d < d { d = d_d; }
                bg_dist[i] = d;
            }
        }
        // Sweep TR -> BL
        for y in 1..gh {
            for x in (0..(gw - 1)).rev() {
                let i = y * gw + x;
                let mut d = bg_dist[i];
                let d_r = bg_dist[i + 1] + step_cost(i, i + 1);
                let d_u = bg_dist[i - gw] + step_cost(i, i - gw);
                if d_r < d { d = d_r; }
                if d_u < d { d = d_u; }
                bg_dist[i] = d;
            }
        }
        // Sweep BL -> TR
        for y in (0..(gh - 1)).rev() {
            for x in 1..gw {
                let i = y * gw + x;
                let mut d = bg_dist[i];
                let d_l = bg_dist[i - 1] + step_cost(i, i - 1);
                let d_d = bg_dist[i + gw] + step_cost(i, i + gw);
                if d_l < d { d = d_l; }
                if d_d < d { d = d_d; }
                bg_dist[i] = d;
            }
        }
    }
    let mut bd_sorted = bg_dist.clone();
    bd_sorted.sort_by(|a, b| a.total_cmp(b));
    let bd_p96 = bd_sorted[(n * 96) / 100].max(0.18);
    let mut saliency = vec![0.0f32; n];
    for i in 0..n {
        saliency[i] = (bg_dist[i] / bd_p96).clamp(0.0, 1.0);
    }

    // 5. Multi-cue 3D Depth Map + Joint Bilateral Edge Snapping
    //    Scene-adaptive: landscapes & street alleys honor ground-plane perspective + horizon haze
    //    recession; close-up portraits/anime lean on geodesic foreground saliency + crystal focus!
    let landscape_prior = ((sky_frac - 0.08) / 0.18).clamp(0.0, 1.0);
    let mut raw_depth = vec![0.0f32; n];
    for y in 0..gh {
        let ny = y as f32 / (gh - 1) as f32;
        let persp = ny.powf(1.32);
        // Bright distant vanishing-point / horizon band recedes smoothly in landscapes & alleys
        let horizon_band = (-((ny - horizon_y) / 0.16).powi(2)).exp();
        for x in 0..gw {
            let idx = y * gw + x;
            let focus = (grad_blur[idx] * 5.0).clamp(0.0, 1.0);
            let sal = saliency[idx];
            // Aerial haze recession + bright horizon vanishing recession
            let haze = ((lum[idx] - 0.52).max(0.0) * (1.0 - sat[idx] * 0.75) * 0.95).clamp(0.0, 0.34);
            let horizon_recede = horizon_band * ((lum[idx] - 0.42).max(0.0) * 0.55);
            // Dark foreground silhouettes standing below sky/horizon (trees, temple spire, boy+umbrella)
            let dark_fg_boost = if ny > horizon_y * 0.42 && ny < 0.92 {
                ((0.40 - lum[idx]).max(0.0) * (0.35 + 0.65 * focus) * 0.65).clamp(0.0, 0.24)
            } else {
                0.0
            };
            let d_subject = sal * 0.60 + focus * 0.28 + persp * 0.12;
            let d_landscape =
                persp * 0.64 + sal * 0.22 + focus * 0.18 + dark_fg_boost - haze - horizon_recede;
            let mut d = d_subject * (1.0 - landscape_prior * 0.78)
                + d_landscape * (landscape_prior * 0.78);
            // Push confirmed sky pixels cleanly to the far plane
            d *= 1.0 - sky_mask[idx] * 0.92;
            raw_depth[idx] = d.clamp(0.0, 1.0);
        }
    }
    // Edge-preserving joint bilateral pass snaps depth boundaries cleanly to real silhouettes
    // (native 1080p RGB-guided clock refinement + Cubic B-Spline parallax smoothing run on GPU in PSPrepDepth)
    let mut depth = joint_bilateral_pass(&raw_depth, &gr, &gg, &gb, gw, gh, 3, 0.11);

    // Normalize depth to use full dynamic range cleanly
    let mut d_sort = depth.clone();
    d_sort.sort_by(|a, b| a.total_cmp(b));
    let d_lo = d_sort[(n * 4) / 100];
    let d_hi = d_sort[(n * 96) / 100];
    let depth_contrast = (d_hi - d_lo).clamp(0.0, 1.0);
    let d_span = (d_hi - d_lo).max(0.12);
    for v in &mut depth {
        *v = ((*v - d_lo) / d_span).clamp(0.0, 1.0);
    }

    // 6. Emissive / Prismatic Highlight Mask (R) — strictly local-contrast relative!
    //    Wide-radius ambient darkness (`lum_wide`) lets large glowing lanterns & neon signs in
    //    dark streets register cleanly as Nocturnal Neon without triggering on bright daylight scenes!
    let lum_wide = box_blur_separable(&lum, gw, gh, 16);
    let mut emissive = vec![0.0f32; n];
    let mut neon_cnt = 0usize;
    let mut emissive_cnt = 0usize;
    let mut acc_r = 0.0f32;
    let mut acc_g = 0.0f32;
    let mut acc_b = 0.0f32;
    let mut acc_w = 0.0f32;

    let global_night = ((dark_frac - 0.28) / 0.30).clamp(0.0, 1.0)
        .max(((0.42 - mean_lum) / 0.22).clamp(0.0, 1.0));

    for i in 0..n {
        let local_pop = (lum[i] - lum_blur[i]).max(0.0);
        let wide_pop = (lum[i] - lum_wide[i]).max(0.0);
        let spec_spike = ((local_pop - 0.065) / 0.23).clamp(0.0, 1.0)
            * ((val[i] - 0.56) / 0.34).clamp(0.0, 1.0);
        let neon_pop = ((sat[i] - 0.34) / 0.40).clamp(0.0, 1.0)
            * ((val[i] - 0.46) / 0.38).clamp(0.0, 1.0)
            * (0.30 + 0.70 * ((wide_pop - 0.03) / 0.20).clamp(0.0, 1.0));
        let is_dark_env = (1.0 - lum_wide[i]).clamp(0.0, 1.0).max(global_night * 0.75);
        let neon_w = neon_pop * (0.35 + 0.65 * is_dark_env);
        let e = spec_spike.max(neon_w).clamp(0.0, 1.0);
        emissive[i] = e;
        if neon_w > 0.26 && is_dark_env > 0.46 && global_night > 0.25 {
            neon_cnt += 1;
        }
        if e > 0.28 {
            emissive_cnt += 1;
            let aw = e * (0.3 + 0.7 * sat[i]);
            acc_r += gr[i] * aw;
            acc_g += gg[i] * aw;
            acc_b += gb[i] * aw;
            acc_w += aw;
        }
    }
    let emissive = box_blur_separable(&emissive, gw, gh, 1);
    let neon_frac = neon_cnt as f32 / n as f32;
    let emissive_frac = emissive_cnt as f32 / n as f32;
    let accent_rgb = if acc_w > 0.5 {
        let r = (acc_r / acc_w).clamp(0.25, 1.0);
        let g = (acc_g / acc_w).clamp(0.25, 1.0);
        let b = (acc_b / acc_w).clamp(0.25, 1.0);
        (r, g, b)
    } else {
        (0.72, 0.84, 1.0)
    };

    // 7. Strict Water / Mirror-Lake / Wet-Street Surface Mask (G)
    //    Combines TWO independent physical cues:
    //      (a) Vertical-mirror reflection symmetry across the shoreline (catches golden autumn
    //          mirror lakes & twilight ponds, while NATURALLY excluding foreground docks/trees!)
    //      (b) Outdoor-horizon cool rippled water or dark nocturnal wet street reflections
    //    Strictly gated off on flat gradients AND close-up portraits (`sky_frac < 0.07`)!
    let mut water_raw = vec![0.0f32; n];
    let mut has_mirror_lake = false;
    let scene_can_have_water = contrast_span > 0.22 && mean_grad > 0.024 && sky_frac > 0.07;
    if scene_can_have_water {
        let gr_s = box_blur_separable(&gr, gw, gh, 2);
        let gg_s = box_blur_separable(&gg, gw, gh, 2);
        let gb_s = box_blur_separable(&gb, gw, gh, 2);

        // Search best vertical-mirror shoreline row `best_shore` in [36%..66%].
        // Real mirror lakes have a bright sky/mountain gradient above `sy` reflected upside-down
        // below `sy` (NOT vertically-uniform dark alley walls!).
        let sy_min = (gh * 36) / 100;
        let sy_max = (gh * 66) / 100;
        let mut best_shore = ((horizon_y.max(0.42)) * gh as f32) as usize;
        let mut best_mirror_score = 0.0f32;
        let offsets = [6usize, 13, 22, 32];
        for sy in (sy_min..=sy_max).step_by(3) {
            let mut sim_acc = 0.0f32;
            let mut vert_struct_acc = 0.0f32;
            let mut cnt = 0.0f32;
            for x in (4..(gw - 4)).step_by(4) {
                // Skip columns dominated by strong vertical building/wall streaks
                let shore_idx = sy * gw + x;
                if flow_dy[shore_idx].abs() > 0.72 && grad_blur[shore_idx] > 0.045 {
                    continue;
                }
                // Check vertical luminance stratification above shoreline (bright sky higher up vs shore)
                let mut l_min_a = 1.0f32;
                let mut l_max_a = 0.0f32;
                for &dy_s in &[4usize, 14, 28, 44] {
                    if sy >= dy_s {
                        let la = lum[(sy - dy_s) * gw + x];
                        if la < l_min_a { l_min_a = la; }
                        if la > l_max_a { l_max_a = la; }
                    }
                }
                let v_grad_above = (l_max_a - l_min_a).max(0.0);
                for &dy in &offsets {
                    if sy < dy || sy + dy >= gh {
                        continue;
                    }
                    let ia = (sy - dy) * gw + x;
                    let ib = (sy + dy) * gw + x;
                    let dr = gr_s[ia] - gr_s[ib];
                    let dg = gg_s[ia] - gg_s[ib];
                    let db = gb_s[ia] - gb_s[ib];
                    let cdiff = (dr * dr + dg * dg + db * db).sqrt();
                    let sim = (1.0 - cdiff / 0.32).clamp(0.0, 1.0);
                    sim_acc += sim;
                    vert_struct_acc += v_grad_above;
                    cnt += 1.0;
                }
            }
            if cnt > 60.0 {
                let avg_v_grad = vert_struct_acc / cnt;
                // Require genuine vertical scene stratification above shoreline (sky -> trees/peaks),
                // which rejects vertically-uniform walls/buildings completely!
                let strat_gate = ((avg_v_grad - 0.07) / 0.14).clamp(0.0, 1.0);
                let sc = (sim_acc / cnt) * strat_gate;
                if sc > best_mirror_score {
                    best_mirror_score = sc;
                    best_shore = sy;
                }
            }
        }

        // Disable full-lake mirror detector on monochrome/B&W fog, dark caves/smoke, OR dark neon streets
        let mean_sat = sat.iter().sum::<f32>() / n.max(1) as f32;
        has_mirror_lake = best_mirror_score > 0.44
            && mean_sat > 0.11
            && dark_frac < 0.44
            && !(global_night > 0.50 && neon_frac > 0.02);
        let shore_y_start = if has_mirror_lake {
            best_shore
        } else {
            ((horizon_y.max(0.42)) * gh as f32) as usize
        };

        for y in shore_y_start..gh {
            let ny = y as f32 / (gh - 1) as f32;
            let band_env = ((y as f32 - shore_y_start as f32) / (gh as f32 * 0.06)).clamp(0.0, 1.0);
            for x in 0..gw {
                let idx = y * gw + x;
                let is_vert_wall = flow_dy[idx].abs() > 0.72 && grad_blur[idx] > 0.045;
                // (a) Mirror lake pixel check (exposes lake around wooden docks & foreground reeds!)
                let mut mirror_w = 0.0f32;
                if has_mirror_lake && !is_vert_wall {
                    let dy = y - best_shore;
                    if dy > 0 && best_shore >= dy {
                        let ia = (best_shore - dy) * gw + x;
                        let dr = gr_s[ia] - gr_s[idx];
                        let dg = gg_s[ia] - gg_s[idx];
                        let db = gb_s[ia] - gb_s[idx];
                        let cdiff = (dr * dr + dg * dg + db * db).sqrt();
                        let raw_m = (1.0 - cdiff / 0.34).clamp(0.0, 1.0);
                        let not_hard_fg = 1.0 - ((grad[idx] - 0.11) / 0.12).clamp(0.0, 1.0);
                        mirror_w = raw_m * not_hard_fg * ((best_mirror_score - 0.33) / 0.25).clamp(0.0, 1.0);
                    }
                }

                // (b) Rippled cool chromatic water (rejects neutral grey mist/rock!) OR nocturnal neon wet street
                let horiz_bias = flow_dx[idx].abs();
                let low_vert_chaos = 1.0 - (grad[idx] / 0.17).clamp(0.0, 1.0);
                let ripple_detail = ((grad_blur[idx] - 0.008) / 0.030).clamp(0.0, 1.0)
                    * ((coherency[idx] - 0.16) / 0.34).clamp(0.0, 1.0);
                let is_cool_water = (gb[idx] > gr[idx] * 1.10
                    && gb[idx] >= gg[idx] * 0.99
                    && lum[idx] > 0.18
                    && sat[idx] > 0.13
                    && horiz_bias > 0.78
                    && coherency[idx] > 0.30
                    && low_vert_chaos > 0.50
                    && !is_vert_wall) as u8 as f32;
                let is_wet_street = (global_night > 0.45
                    && neon_frac > 0.014
                    && ny > 0.74
                    && low_vert_chaos > 0.35
                    && horiz_bias > 0.74
                    && !is_vert_wall) as u8 as f32;
                let cool_w = band_env
                    * (is_cool_water * 0.88).max(is_wet_street * 0.65)
                    * ((horiz_bias - 0.64) / 0.30).clamp(0.0, 1.0)
                    * (0.35 + 0.65 * low_vert_chaos)
                    * (0.30 + 0.70 * ripple_detail.max((sat[idx] - 0.14).clamp(0.0, 1.0)));

                let w_score = mirror_w.max(cool_w) * (1.0 - sky_mask[idx]);
                water_raw[idx] = w_score.clamp(0.0, 1.0);
            }
        }
    }
    let mut water = box_blur_separable(&water_raw, gw, gh, 3);
    let mut water_cnt = 0usize;
    for v in &mut water {
        *v = ((*v - 0.22) / 0.46).clamp(0.0, 1.0);
        if *v > 0.25 {
            water_cnt += 1;
        }
    }
    let mut water_frac = water_cnt as f32 / n as f32;
    if water_frac < 0.055 {
        water.fill(0.0);
        water_frac = 0.0;
    }

    // 8. Selective Motion / Flow Mask (B) + Subject / Face Lock (flow_rgba.A)
    //    Locks high-cornerness / portrait skin / central face regions rock-solid while allowing
    //    subtle coherent drift along flowing hair strands, clouds, water streaks, and distant foliage!
    let mut flow_mask = vec![0.0f32; n];
    let mut subject_lock = vec![0.0f32; n];
    let mut flow_cnt = 0usize;
    for y in 0..gh {
        let ny = y as f32 / (gh - 1) as f32;
        for x in 0..gw {
            let idx = y * gw + x;
            let nx = x as f32 / (gw - 1) as f32;
            // Warm pale skin/face detector (protects portraits & anime faces from warping!)
            let warm_skin = gr[idx] > 0.42
                && gr[idx] > gg[idx] * 1.04
                && gg[idx] >= gb[idx] * 0.96
                && sat[idx] > 0.06
                && sat[idx] < 0.48
                && lum[idx] > 0.35;
            // Isotropic corner/detail energy (eyes, text, hard architectural corners)
            let corner_lock = (grad[idx] * (1.0 - coherency[idx]) * 6.5).clamp(0.0, 1.0);
            let center_face_guard = if warm_skin && nx > 0.20 && nx < 0.80 && ny > 0.14 && ny < 0.72 {
                0.92
            } else {
                0.0
            };
            let lock = corner_lock.max(center_face_guard).clamp(0.0, 1.0);
            subject_lock[idx] = lock;

            // Coherent strands/clouds/foliage/water flow (never flat solid areas, never locked faces)
            let strand_energy = ((coherency[idx] - 0.36) / 0.48).clamp(0.0, 1.0)
                * ((grad_blur[idx] - 0.015) / 0.09).clamp(0.0, 1.0);
            let sky_cloud_flow = sky_mask[idx] * ((grad_blur[idx] - 0.008) / 0.06).clamp(0.0, 0.75);
            let f = strand_energy.max(sky_cloud_flow).max(water[idx] * 0.65) * (1.0 - lock * 0.92);
            flow_mask[idx] = f.clamp(0.0, 1.0);
            if flow_mask[idx] > 0.25 {
                flow_cnt += 1;
            }
        }
    }
    let flow_mask = box_blur_separable(&flow_mask, gw, gh, 2);
    let contour_lock = compute_depth_contour_and_mono_lock(&depth, &gr, &gg, &gb, &lum, gw, gh);
    let mut subject_lock = box_blur_separable(&subject_lock, gw, gh, 2);
    let mut flow_mask = flow_mask;
    for i in 0..n {
        let merged = subject_lock[i].max(contour_lock[i]).clamp(0.0, 1.0);
        subject_lock[i] = merged;
        flow_mask[i] *= 1.0 - contour_lock[i] * 0.92;
    }
    let flow_frac = flow_cnt as f32 / n as f32;

    // 9. Quiet-Zone & Adaptive Photo-Harmonized Contrast Solver for the Depth-Occluded Clock
    let best_qz = solve_quiet_zone_for_pos(
        0,
        &depth,
        &lum,
        &grad,
        &subject_lock,
        accent_rgb,
        mean_lum,
        gw,
        gh,
    );

    let upper_n = (gw * ((gh * 45) / 100)).max(1);
    let upper_mean_lum = lum[..upper_n].iter().sum::<f32>() / upper_n as f32;
    let is_bright_sunset_sky = upper_mean_lum > 0.42 && day_sky_frac > 0.09;

    // 10. Non-Repetitive Scene Archetype Classification (distinct, restrained per-image treatment!)
    let s_minimal = ((0.048 - mean_grad) / 0.032).clamp(0.0, 1.0) * 0.65
        + ((low_detail_frac - 0.68) / 0.24).clamp(0.0, 1.0) * 0.55;
    let night_neon_strong = global_night > 0.45 && neon_frac >= 0.022 && !is_bright_sunset_sky;
    let s_water = if has_mirror_lake {
        (((water_frac - 0.055) / 0.11).clamp(0.0, 1.15) + 0.24)
            * if night_neon_strong { 0.45 } else { 1.0 }
    } else {
        ((water_frac - 0.13) / 0.14).clamp(0.0, 1.10)
            * if night_neon_strong { 0.45 } else { 1.0 }
    };
    let s_neon = (((dark_frac - 0.28) / 0.30).clamp(0.0, 1.0) * 0.56
        + ((neon_frac - 0.012) / 0.045).clamp(0.0, 1.0) * 0.86
        + ((emissive_frac - 0.030) / 0.06).clamp(0.0, 1.0) * 0.18 * global_night)
        * if is_bright_sunset_sky { 0.35 } else { 1.0 };
    let s_prism = ((contrast_span - 0.52) / 0.34).clamp(0.0, 1.0) * 0.36
        + ((dark_frac - 0.14) / 0.26).clamp(0.0, 1.0) * 0.24
        + ((bright_frac - 0.16) / 0.24).clamp(0.0, 1.0) * 0.34
        + ((emissive_frac - 0.030) / 0.070).clamp(0.0, 1.0) * 0.32
        + ((flow_frac - 0.14) / 0.25).clamp(0.0, 1.0) * 0.18
        - (day_sky_frac * 2.4).clamp(0.0, 0.55);
    let s_sunlit = ((day_sky_frac - 0.08) / 0.16).clamp(0.0, 1.0) * 0.62
        + ((mean_lum - 0.28) / 0.26).clamp(0.0, 1.0) * 0.34
        + ((sun_max_lum - 0.70) / 0.24).clamp(0.0, 1.0) * 0.38
        - (water_frac * 2.1).clamp(0.0, 0.55);
    let s_editorial = 0.36
        + ((depth_contrast - 0.35) / 0.42).clamp(0.0, 1.0) * 0.28
        + (if best_qz.has_foreground_overlap { 0.08 } else { 0.0 });

    let ranked = [
        (SpatialArchetype::MinimalPure, s_minimal),
        (SpatialArchetype::HorizonWater, s_water),
        (SpatialArchetype::NocturnalNeon, s_neon),
        (SpatialArchetype::PrismaticCrystal, s_prism),
        (SpatialArchetype::SunlitNature, s_sunlit.max(0.0)),
        (SpatialArchetype::SpatialEditorial, s_editorial),
    ];
    let mut primary_arch = SpatialArchetype::SpatialEditorial;
    let mut primary_score = -1.0f32;
    for &(arch, sc) in &ranked {
        if sc > primary_score {
            primary_score = sc;
            primary_arch = arch;
        }
    }

    // Build clean, restrained weights: dominant archetype = 1.0; only allow a tiny compatible
    // secondary accent (never mix MinimalPure with anything, never mix Neon with Sunlit!)
    let mut weights = weights_for_single_archetype(primary_arch);
    if primary_arch != SpatialArchetype::MinimalPure {
        match primary_arch {
            SpatialArchetype::HorizonWater => {
                if s_sunlit > 0.58 {
                    weights.sunlit = ((s_sunlit - 0.52) * 0.55).clamp(0.0, 0.32);
                } else if s_neon > 0.58 {
                    weights.neon = ((s_neon - 0.52) * 0.55).clamp(0.0, 0.32);
                }
            }
            SpatialArchetype::NocturnalNeon => {
                if water_frac > 0.06 {
                    weights.water = ((water_frac - 0.05) * 2.5).clamp(0.0, 0.35);
                }
            }
            SpatialArchetype::PrismaticCrystal => {
                if s_neon > 0.65 {
                    weights.neon = 0.22;
                }
            }
            SpatialArchetype::SunlitNature => {
                if water_frac > 0.06 {
                    weights.water = ((water_frac - 0.05) * 2.2).clamp(0.0, 0.35);
                }
            }
            SpatialArchetype::SpatialEditorial => {
                if s_prism > 0.55 {
                    weights.prism = 0.25;
                } else if s_sunlit > 0.55 {
                    weights.sunlit = 0.25;
                }
            }
            SpatialArchetype::MinimalPure => {}
        }
    }

    // Pack RGBA8 GPU textures + Background Disocclusion Fill
    let mut mask_rgba = vec![0u8; n * 4];
    let mut flow_rgba = vec![0u8; n * 4];
    let mut grid_rgb = vec![0u8; n * 3];
    for i in 0..n {
        mask_rgba[i * 4] = (emissive[i] * 255.0).round().clamp(0.0, 255.0) as u8;
        mask_rgba[i * 4 + 1] = (water[i] * 255.0).round().clamp(0.0, 255.0) as u8;
        mask_rgba[i * 4 + 2] = (flow_mask[i] * 255.0).round().clamp(0.0, 255.0) as u8;
        mask_rgba[i * 4 + 3] = (depth[i] * 255.0).round().clamp(0.0, 255.0) as u8;

        flow_rgba[i * 4] = ((0.5 + 0.5 * flow_dx[i]) * 255.0).round().clamp(0.0, 255.0) as u8;
        flow_rgba[i * 4 + 1] = ((0.5 + 0.5 * flow_dy[i]) * 255.0).round().clamp(0.0, 255.0) as u8;
        flow_rgba[i * 4 + 2] = (sky_mask[i] * 255.0).round().clamp(0.0, 255.0) as u8;
        flow_rgba[i * 4 + 3] = (subject_lock[i] * 255.0).round().clamp(0.0, 255.0) as u8;

        grid_rgb[i * 3] = (gr[i].clamp(0.0, 1.0) * 255.0).round() as u8;
        grid_rgb[i * 3 + 1] = (gg[i].clamp(0.0, 1.0) * 255.0).round() as u8;
        grid_rgb[i * 3 + 2] = (gb[i].clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    let fg_split_plane = solve_fg_split_plane(&depth);
    // GPU PSPrepDepth + 16-bit C2-smooth `depth_dual_rg16` replaces low-res CPU infill
    let bg_fill_rgba = Vec::new();
    let depth_dual_rg16 = build_parallax_depth_and_pack_rg16(&depth, &depth, gw, gh);
    let (palette_rgb, photo_seed, auto_clock_art) = extract_photo_clock_palette(
        &gr,
        &gg,
        &gb,
        &lum,
        &depth,
        primary_arch,
        dark_frac,
        water_frac,
        accent_rgb,
    );

    let metrics = SpatialSceneMetrics {
        mean_lum,
        dark_frac,
        bright_frac,
        contrast_span,
        mean_grad,
        low_detail_frac,
        sky_frac,
        water_frac,
        neon_frac,
        emissive_frac,
        flow_frac,
        depth_contrast,
    };
    let auto_looks = solve_auto_director_looks(
        &depth,
        &grid_rgb,
        &grad,
        fg_split_plane,
        primary_arch,
        &metrics,
        auto_clock_art,
        gw,
        gh,
    );

    SpatialSceneAnalysis {
        grid_w: gw as u32,
        grid_h: gh as u32,
        mask_rgba,
        flow_rgba,
        bg_fill_rgba,
        depth_dual_rg16,
        grid_rgb,
        grid_lum: lum,
        grid_grad: grad,
        grid_lock: subject_lock,
        archetype: primary_arch,
        weights,
        sun_uv,
        horizon_y,
        accent_rgb,
        palette_rgb,
        photo_seed,
        auto_clock_art,
        auto_looks,
        fg_split_plane,
        quiet_zone: best_qz,
        metrics,
        analysis_ms: t0.elapsed().as_secs_f32() * 1000.0,
        using_neural_depth: false,
    }
}

// ============================================================================
// Direct2D / DirectWrite Editorial Depth-Clock Layer (Premultiplied BGRA -> SRV)
// ============================================================================

struct ClockGdiGuard {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
}

impl Drop for ClockGdiGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.0.is_null() {
                if !self.old.0.is_null() {
                    let _ = SelectObject(self.dc, self.old);
                }
                if !self.bmp.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(self.bmp.0));
                }
                let _ = DeleteDC(self.dc);
            }
        }
    }
}

/// Exact 1D Squared-Euclidean Distance Transform (Felzenszwalb & Huttenlocher), O(n).
/// Input `f` holds `0.0` at seed sites and `1e12` elsewhere; outputs squared distance in `d`.
fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        let fq = f[q];
        let qf = q as f32;
        let mut s;
        loop {
            let vk = v[k];
            let vkf = vk as f32;
            s = ((fq + qf * qf) - (f[vk] + vkf * vkf)) / (2.0 * (qf - vkf));
            if s <= z[k] {
                if k == 0 {
                    break;
                }
                k -= 1;
            } else {
                break;
            }
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    let mut kk = 0usize;
    for q in 0..n {
        let qf = q as f32;
        while z[kk + 1] < qf {
            kk += 1;
        }
        let dq = qf - v[kk] as f32;
        d[q] = dq * dq + f[v[kk]];
    }
}

/// Computes exact 2D Euclidean distance over a tight `(bw x bh)` bounding box using two separable 1D passes.
fn edt_2d_box(seed_grid: &[f32], bw: usize, bh: usize) -> Vec<f32> {
    let n = bw * bh;
    let mut tmp = vec![0.0f32; n];
    let mut out = vec![0.0f32; n];
    let max_dim = bw.max(bh).max(1);
    let mut f = vec![0.0f32; max_dim];
    let mut d = vec![0.0f32; max_dim];
    let mut v = vec![0usize; max_dim];
    let mut z = vec![0.0f32; max_dim + 1];

    // Column pass
    for x in 0..bw {
        for y in 0..bh {
            f[y] = seed_grid[y * bw + x];
        }
        edt_1d(&f[..bh], &mut d[..bh], &mut v[..bh], &mut z[..=bh]);
        for y in 0..bh {
            tmp[y * bw + x] = d[y];
        }
    }
    // Row pass
    for y in 0..bh {
        let row = y * bw;
        edt_1d(&tmp[row..row + bw], &mut out[row..row + bw], &mut v[..bw], &mut z[..=bw]);
    }
    for val in &mut out {
        *val = val.max(0.0).sqrt();
    }
    out
}

/// Bakes exact Euclidean 3D glass bevel SDF (`G` channel) and smooth ambient contact halo
/// (`A` channel) into the Direct2D clock buffer where `R` = time coverage and `B` = date coverage.
/// Runs strictly inside the tight bounding box of rendered glyphs (`< 1.5 ms` once per minute!).
fn bake_clock_sdf_and_shadow(bgra: &mut [u8], w: usize, h: usize, u: f32) {
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let o = (row + x) * 4;
            if bgra[o] > 4 || bgra[o + 2] > 4 {
                if x < min_x { min_x = x; }
                if x > max_x { max_x = x; }
                if y < min_y { min_y = y; }
                if y > max_y { max_y = y; }
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return;
    }
    let pad = (22.0 * u).ceil().clamp(10.0, 36.0) as usize;
    let bx0 = min_x.saturating_sub(pad);
    let by0 = min_y.saturating_sub(pad);
    let bx1 = (max_x + pad).min(w - 1);
    let by1 = (max_y + pad).min(h - 1);
    let bw = bx1 - bx0 + 1;
    let bh = by1 - by0 + 1;
    let bn = bw * bh;

    const INF: f32 = 1e12;
    let mut in_seeds = vec![INF; bn];
    let mut in_date_seeds = vec![INF; bn];
    let mut out_seeds = vec![INF; bn];
    let mut has_date_px = false;
    for ly in 0..bh {
        let gy = by0 + ly;
        for lx in 0..bw {
            let gx = bx0 + lx;
            let o = (gy * w + gx) * 4;
            let b_date = bgra[o];
            let r_time = bgra[o + 2];
            let bi = ly * bw + lx;
            if r_time < 128 {
                in_seeds[bi] = 0.0;
            }
            if b_date < 110 {
                in_date_seeds[bi] = 0.0;
            } else {
                has_date_px = true;
            }
            if r_time >= 64 || b_date >= 64 {
                out_seeds[bi] = 0.0;
            }
        }
    }

    let in_dist = edt_2d_box(&in_seeds, bw, bh);
    let in_date_dist = if has_date_px {
        Some(edt_2d_box(&in_date_seeds, bw, bh))
    } else {
        None
    };
    let out_dist = edt_2d_box(&out_seeds, bw, bh);

    // Smooth sub-pixel bevel dome height (`0.0` at stroke rim -> `1.0` at stroke core)
    // Computes full dome bevel for hero Time numerals AND crisp micro-bevel for Date typography
    // so Date gleams with the exact same 3D Living Clock Art (Liquid Marble, Fluted, Chrome, Crystal, etc.)!
    let bevel_rad = (14.5 * u).clamp(6.0, 26.0);
    let date_bevel_rad = (4.2 * u).clamp(2.2, 7.5);
    let mut bevel = vec![0.0f32; bn];
    for ly in 0..bh {
        let gy = by0 + ly;
        for lx in 0..bw {
            let gx = bx0 + lx;
            let o = (gy * w + gx) * 4;
            let cov_time = bgra[o + 2] as f32 / 255.0;
            let cov_date = bgra[o] as f32 / 255.0;
            let bi = ly * bw + lx;
            if cov_time > 0.01 {
                let d_sub = (in_dist[bi] + (cov_time - 0.5)).max(0.0);
                let t = (d_sub / bevel_rad).clamp(0.0, 1.0);
                bevel[bi] = (t * (2.0 - t)).clamp(0.0, 1.0);
            } else if cov_date > 0.01 {
                if let Some(ref d_dist) = in_date_dist {
                    let d_sub = (d_dist[bi] + (cov_date - 0.5)).max(0.0);
                    let t = (d_sub / date_bevel_rad).clamp(0.0, 1.0);
                    bevel[bi] = (t * (2.0 - t)).clamp(0.0, 1.0);
                }
            }
        }
    }
    let bevel_smooth = box_blur_separable(&bevel, bw, bh, 1);

    // Write packed channels into `bgra`:
    //   [0]=B (dateMask), [1]=G (smooth 3D bevel SDF), [2]=R (timeMask), [3]=A (soft drop-shadow halo)
    let sh_rad = (15.5 * u).clamp(7.0, 28.0);
    let sh_off_y = (3.0 * u).round().clamp(1.0, 6.0) as isize;
    for ly in 0..bh {
        let gy = by0 + ly;
        let src_ly = (ly as isize - sh_off_y).clamp(0, (bh - 1) as isize) as usize;
        for lx in 0..bw {
            let gx = bx0 + lx;
            let o = (gy * w + gx) * 4;
            let bi = ly * bw + lx;
            let sbi = src_ly * bw + lx;
            let od = out_dist[sbi];
            let halo = (-((od / sh_rad) * (od / sh_rad)) * 2.4).exp();
            bgra[o + 1] = (bevel_smooth[bi].clamp(0.0, 1.0) * 255.0).round() as u8;
            bgra[o + 3] = (halo.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
}

/// Renders a clean premultiplied BGRA clock + date directly for CPU thumbnail compositing
/// (`render_gallery_thumb_bgra`).
pub fn render_spatial_depth_clock_bgra(
    w: u32,
    h: u32,
    time_str: &str,
    date_str: &str,
    qz: &QuietZoneHint,
) -> Result<Vec<u8>, String> {
    let mut buf = render_spatial_depth_clock_styled_bgra(w, h, time_str, date_str, qz, 0, 1)?;
    let (ir, ig, ib) = qz.ink_rgb;
    let (hr, hg, hb) = qz.halo_rgb;
    for px in buf.chunks_exact_mut(4) {
        let date_a = px[0] as f32 / 255.0;
        let time_a = px[2] as f32 / 255.0;
        let halo_a = (px[3] as f32 / 255.0) * 0.42;
        let fg_a = (time_a * 0.92).max(date_a * 0.76);
        let out_a = fg_a + halo_a * (1.0 - fg_a);
        if out_a > 0.004 {
            let r = (ir as f32 * fg_a + hr as f32 * halo_a * (1.0 - fg_a)).clamp(0.0, 255.0);
            let g = (ig as f32 * fg_a + hg as f32 * halo_a * (1.0 - fg_a)).clamp(0.0, 255.0);
            let b = (ib as f32 * fg_a + hb as f32 * halo_a * (1.0 - fg_a)).clamp(0.0, 255.0);
            px[0] = b as u8;
            px[1] = g as u8;
            px[2] = r as u8;
            px[3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
        } else {
            px.copy_from_slice(&[0, 0, 0, 0]);
        }
    }
    Ok(buf)
}

/// Formats editorial magazine-cover date strings with refined typographic tracking
/// (hair-spaced uppercase `T H U R S D A Y  ·  1 0  D E C` for Modern/Tech/Light,
/// or warm italic `Thursday · 10 December` for Editorial Serif).
fn format_editorial_date_line(date_str: &str, clock_style: u8) -> (String, String, String) {
    let trimmed = date_str.trim();
    if trimmed.is_empty() {
        return (String::new(), String::new(), String::new());
    }
    let (weekday_raw, day_month_raw) = match trimmed.split_once(',') {
        Some((w, dm)) => (w.trim(), dm.trim()),
        None => (trimmed, ""),
    };
    let short_dm = if !day_month_raw.is_empty() {
        let mut parts = day_month_raw.split_whitespace();
        let d = parts.next().unwrap_or("");
        let m = parts.next().unwrap_or("");
        let m_short: String = m.chars().take(3).collect();
        if !d.is_empty() && !m_short.is_empty() {
            format!("{} {}", d, m_short)
        } else {
            day_month_raw.to_string()
        }
    } else {
        String::new()
    };

    let track_upper = |s: &str| -> String {
        let mut out = String::with_capacity(s.len() * 4);
        let mut first = true;
        for ch in s.chars() {
            if !first {
                out.push('\u{200A}'); // Unicode hair space for crisp editorial tracking
            }
            first = false;
            for uc in ch.to_uppercase() {
                out.push(uc);
            }
        }
        out
    };

    if clock_style == 1 {
        // Editorial Serif (Georgia Italic) keeps refined mixed-case cadence with middle dot
        let full = if day_month_raw.is_empty() {
            weekday_raw.to_string()
        } else {
            format!("{}  ·  {}", weekday_raw, day_month_raw)
        };
        (full, weekday_raw.to_string(), day_month_raw.to_string())
    } else {
        let w_up = track_upper(weekday_raw);
        let dm_up = track_upper(&short_dm);
        let full = if dm_up.is_empty() {
            w_up.clone()
        } else {
            format!("{}   ·   {}", w_up, dm_up)
        };
        (full, w_up, dm_up)
    }
}

/// Truncates a Now-Playing track string cleanly for minimal 3D depth-occluded typography.
fn format_now_playing_subtitle(raw: &str) -> String {
    let cleaned = raw.trim();
    if cleaned.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = cleaned.chars().collect();
    if chars.len() <= 36 {
        format!("♪   {}", cleaned)
    } else {
        let trunc: String = chars[..35].iter().collect();
        format!("♪   {}…", trunc.trim_end())
    }
}

/// Backwards-compatible wrapper rendering Classic horizontal layout at discrete S/M/L scale.
pub fn render_spatial_depth_clock_styled_bgra(
    w: u32,
    h: u32,
    time_str: &str,
    date_str: &str,
    qz: &QuietZoneHint,
    clock_style: u8,
    clock_scale: u8,
) -> Result<Vec<u8>, String> {
    let scale_pct = match clock_scale {
        0 => 78,
        2 => 126,
        _ => 100,
    };
    render_spatial_depth_clock_v3_bgra(w, h, time_str, date_str, "", qz, clock_style, 0, scale_pct)
}

/// Phase 3 Editorial Depth-Clock + 3D Glass Bevel SDF Renderer for `SpatialGpuRenderer`.
/// Supports:
///   - 4 curated typography styles (`0`=Modern, `1`=Serif, `2`=Condensed Tech, `3`=Ultra-Light)
///   - 3 magazine-cover layouts (`0`=Classic, `1`=Stacked monumental `09/35`, `2`=Editorial Split)
///   - Continuous scale (`55..=165%`) with aspect-safe ultrawide/portrait scaling
///   - Optional 3D depth-occluded `♪ Now Playing` track subtitle rendered in the crisp `B` channel
/// Outputs 4-channel GPU SDF map (`B8G8R8A8_UNORM`):
///   - `R` = razor-sharp DirectWrite time coverage
///   - `G` = exact Euclidean 3D glass bevel dome height (`0` at rim -> `1` at stroke core)
///   - `B` = crisp editorial date, accent divider rule, and optional Now-Playing coverage
///   - `A` = smooth Gaussian outer contrast halo / drop shadow
#[allow(clippy::too_many_arguments)]
pub fn render_spatial_depth_clock_v3_bgra(
    w: u32,
    h: u32,
    time_str: &str,
    date_str: &str,
    now_playing: &str,
    qz: &QuietZoneHint,
    clock_style: u8,
    clock_layout: u8,
    clock_scale_pct: u8,
) -> Result<Vec<u8>, String> {
    if w == 0 || h == 0 {
        return Err("zero clock size".into());
    }
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.0.is_null() {
            return Err("CreateCompatibleDC failed".into());
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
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
        let bmp = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| format!("CreateDIBSection: {e:?}"))?;
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(dc);
            return Err("null DIB bits".into());
        }
        let old = SelectObject(dc, HGDIOBJ(bmp.0));
        let _guard = ClockGdiGuard { dc, bmp, old };

        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
            .map_err(|e| format!("D2D1CreateFactory: {e:?}"))?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
            ..Default::default()
        };
        let rt: ID2D1DCRenderTarget = d2d
            .CreateDCRenderTarget(&props)
            .map_err(|e| format!("CreateDCRenderTarget: {e:?}"))?;
        let rc = RECT {
            left: 0,
            top: 0,
            right: w as i32,
            bottom: h as i32,
        };
        rt.BindDC(dc, &rc).map_err(|e| format!("BindDC: {e:?}"))?;
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
            .map_err(|e| format!("DWriteCreateFactory: {e:?}"))?;

        let scale_mul = (clock_scale_pct.clamp(55, 165) as f32) / 100.0;
        // Aspect-safe scaling for 16:9, 21:9 ultrawide, and 9:16 portrait secondary displays
        let u = ((h as f32).min(w as f32 * 0.65) / 1080.0).max(0.42) * scale_mul;

        let (t_fam, t_wt, t_str, base_t_sz, d_fam, d_wt, d_sty, base_d_sz) = match clock_style {
            1 => (
                // Editorial Serif (sculptural curves ideal for Fluted Prism & Liquid Marble)
                w!("Georgia"),
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STRETCH_NORMAL,
                150.0 * u,
                w!("Georgia"),
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_ITALIC,
                25.0 * u,
            ),
            2 => (
                // Condensed Tech (nocturnal neon / clean architectural modern)
                w!("Bahnschrift"),
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STRETCH_CONDENSED,
                164.0 * u,
                w!("Bahnschrift"),
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                23.0 * u,
            ),
            3 => (
                // Ultra-Light (minimalist gallery typography)
                w!("Segoe UI Variable Display"),
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_FONT_STRETCH_NORMAL,
                154.0 * u,
                w!("Segoe UI Variable Display"),
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                22.0 * u,
            ),
            _ => (
                // Modern Bold Display (generous sculpted strokes for 3D Liquid Glass & Chrome on Time & Date!)
                w!("Segoe UI Variable Display"),
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STRETCH_NORMAL,
                156.0 * u,
                w!("Segoe UI Variable Display"),
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                23.5 * u,
            ),
        };

        let t_sz = match clock_layout {
            1 => base_t_sz * 1.24, // Monumental Stacked (`09` / `35`)
            2 => base_t_sz * 0.94, // Architectural Editorial Split
            _ => base_t_sz,
        };
        let d_sz = match clock_layout {
            1 => base_d_sz * 0.96,
            2 => base_d_sz * 1.02,
            _ => base_d_sz,
        };
        let np_sz = (17.5 * u).max(11.0);

        let make_tf = |fam, wt, sty, stretch, sz, align| -> Result<windows::Win32::Graphics::DirectWrite::IDWriteTextFormat, String> {
            let tf = dw
                .CreateTextFormat(fam, None, wt, sty, stretch, sz, w!("en-US"))
                .or_else(|_| {
                    dw.CreateTextFormat(
                        w!("Segoe UI"),
                        None,
                        wt,
                        sty,
                        DWRITE_FONT_STRETCH_NORMAL,
                        sz,
                        w!("en-US"),
                    )
                })
                .map_err(|e| format!("CreateTextFormat: {e:?}"))?;
            let _ = tf.SetTextAlignment(align);
            let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            Ok(tf)
        };

        let time_align = if clock_layout == 2 {
            DWRITE_TEXT_ALIGNMENT_TRAILING
        } else {
            DWRITE_TEXT_ALIGNMENT_CENTER
        };
        let date_align = if clock_layout == 2 {
            DWRITE_TEXT_ALIGNMENT_LEADING
        } else {
            DWRITE_TEXT_ALIGNMENT_CENTER
        };

        let tf_time = make_tf(t_fam, t_wt, DWRITE_FONT_STYLE_NORMAL, t_str, t_sz, time_align)?;
        let tf_date = make_tf(d_fam, d_wt, d_sty, DWRITE_FONT_STRETCH_NORMAL, d_sz, date_align)?;
        let tf_date_sub = make_tf(
            d_fam,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            d_sz * 1.38,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let tf_np = make_tf(
            w!("Segoe UI Variable Text"),
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            np_sz,
            date_align,
        )?;

        let (date_full, date_wd, date_dm) = format_editorial_date_line(date_str, clock_style);
        let np_disp = format_now_playing_subtitle(now_playing);
        let np_w: Vec<u16> = np_disp.encode_utf16().collect();

        // Clamp clock anchor inside safe canvas margins so Stacked/Large scales never clip off-screen
        let margin_y = match clock_layout {
            1 => (196.0 * u).min(h as f32 * 0.34),
            _ => (108.0 * u).min(h as f32 * 0.22),
        };
        let margin_x = match clock_layout {
            2 => (270.0 * u).min(w as f32 * 0.32),
            _ => (185.0 * u).min(w as f32 * 0.24),
        };
        let cx = (qz.center_x * w as f32).clamp(margin_x, (w as f32 - margin_x).max(margin_x));
        let cy = (qz.center_y * h as f32).clamp(margin_y, (h as f32 - margin_y).max(margin_y));

        // Render Time purely in RED channel (`R`) and Editorial Date / Rule / Now-Playing in BLUE (`B`)
        // so the SDF baker + HLSL shader sculpt Time into 3D glass while keeping typography razor-crisp!
        let time_col = D2D1_COLOR_F { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };
        let date_col = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 1.0, a: 1.0 };

        rt.BeginDraw();
        rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

        if let (Ok(br_time), Ok(br_date)) = (
            rt.CreateSolidColorBrush(&time_col, None),
            rt.CreateSolidColorBrush(&date_col, None),
        ) {
            match clock_layout {
                1 => {
                    // LAYOUT 1: STACKED MONUMENTAL (`09` over `35`) — Magazine Cover Poster
                    let (hh_raw, mm_raw) = time_str.split_once(':').unwrap_or((time_str, "00"));
                    let hh_str = if hh_raw.trim().len() == 1 {
                        format!("0{}", hh_raw.trim())
                    } else {
                        hh_raw.trim().to_string()
                    };
                    let mm_str = mm_raw.trim().to_string();
                    let hh_w: Vec<u16> = hh_str.encode_utf16().collect();
                    let mm_w: Vec<u16> = mm_str.encode_utf16().collect();
                    let date_w: Vec<u16> = date_full.encode_utf16().collect();

                    let box_hw = 340.0 * u;
                    let top_rc = D2D_RECT_F {
                        left: cx - box_hw,
                        top: cy - 166.0 * u,
                        right: cx + box_hw,
                        bottom: cy + 28.0 * u,
                    };
                    let bot_rc = D2D_RECT_F {
                        left: cx - box_hw,
                        top: cy - 22.0 * u,
                        right: cx + box_hw,
                        bottom: cy + 172.0 * u,
                    };
                    let date_rc = D2D_RECT_F {
                        left: cx - box_hw,
                        top: cy - 204.0 * u,
                        right: cx + box_hw,
                        bottom: cy - 160.0 * u,
                    };
                    if !date_w.is_empty() {
                        rt.DrawText(&date_w, &tf_date, &date_rc, &br_date, Default::default(), Default::default());
                    }
                    rt.DrawText(&hh_w, &tf_time, &top_rc, &br_time, Default::default(), Default::default());
                    rt.DrawText(&mm_w, &tf_time, &bot_rc, &br_time, Default::default(), Default::default());
                    if !np_w.is_empty() {
                        let np_rc = D2D_RECT_F {
                            left: cx - 360.0 * u,
                            top: cy + 162.0 * u,
                            right: cx + 360.0 * u,
                            bottom: cy + 198.0 * u,
                        };
                        rt.DrawText(&np_w, &tf_np, &np_rc, &br_date, Default::default(), Default::default());
                    }
                }
                2 => {
                    // LAYOUT 2: EDITORIAL SPLIT — Monumental Time | Vertical Rule | Sculpted 3D Date Stack
                    let time_w: Vec<u16> = time_str.encode_utf16().collect();
                    let wd_w: Vec<u16> = date_wd.encode_utf16().collect();
                    let dm_w: Vec<u16> = date_dm.encode_utf16().collect();
                    let has_right = !wd_w.is_empty() || !dm_w.is_empty() || !np_w.is_empty();

                    if !has_right {
                        // When Date is toggled OFF, center the sculpted numerals cleanly with zero orphan rule!
                        let _ = tf_time.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let box_hw = 410.0 * u;
                        let time_rc = D2D_RECT_F {
                            left: cx - box_hw,
                            top: cy - 78.0 * u,
                            right: cx + box_hw,
                            bottom: cy + 84.0 * u,
                        };
                        rt.DrawText(&time_w, &tf_time, &time_rc, &br_time, Default::default(), Default::default());
                    } else {
                        let rule_x = cx + 76.0 * u;
                        let time_rc = D2D_RECT_F {
                            left: cx - 380.0 * u,
                            top: cy - 78.0 * u,
                            right: rule_x - 22.0 * u,
                            bottom: cy + 84.0 * u,
                        };
                        rt.DrawText(&time_w, &tf_time, &time_rc, &br_time, Default::default(), Default::default());

                        // Sculpted architectural vertical accent divider (`B` channel -> matches Living Art!)
                        let rule_rc = D2D_RECT_F {
                            left: rule_x,
                            top: cy - 50.0 * u,
                            right: rule_x + (3.6 * u).max(2.2),
                            bottom: cy + 54.0 * u,
                        };
                        rt.FillRectangle(&rule_rc, &br_date);

                        let right_x = rule_x + 22.0 * u;
                        let right_end = (right_x + 390.0 * u).min(w as f32 - 12.0);
                        let (wd_top, dm_top) = if np_w.is_empty() {
                            (cy - 38.0 * u, cy - 2.0 * u)
                        } else {
                            (cy - 48.0 * u, cy - 14.0 * u)
                        };
                        if !wd_w.is_empty() {
                            let wd_rc = D2D_RECT_F {
                                left: right_x,
                                top: wd_top,
                                right: right_end,
                                bottom: wd_top + 36.0 * u,
                            };
                            rt.DrawText(&wd_w, &tf_date, &wd_rc, &br_date, Default::default(), Default::default());
                        }
                        if !dm_w.is_empty() {
                            let dm_rc = D2D_RECT_F {
                                left: right_x,
                                top: dm_top,
                                right: right_end,
                                bottom: dm_top + 48.0 * u,
                            };
                            rt.DrawText(&dm_w, &tf_date_sub, &dm_rc, &br_date, Default::default(), Default::default());
                        }
                        if !np_w.is_empty() {
                            let np_rc = D2D_RECT_F {
                                left: right_x,
                                top: cy + 32.0 * u,
                                right: right_end,
                                bottom: cy + 62.0 * u,
                            };
                            rt.DrawText(&np_w, &tf_np, &np_rc, &br_date, Default::default(), Default::default());
                        }
                    }
                }
                _ => {
                    // LAYOUT 0: CLASSIC HORIZONTAL — Tracked Editorial Date over Sculpted Time + Optional Now Playing
                    let time_w: Vec<u16> = time_str.encode_utf16().collect();
                    let date_w: Vec<u16> = date_full.encode_utf16().collect();
                    let box_hw = 410.0 * u;
                    let time_rc = D2D_RECT_F {
                        left: cx - box_hw,
                        top: cy - 68.0 * u,
                        right: cx + box_hw,
                        bottom: cy + 94.0 * u,
                    };
                    let date_rc = D2D_RECT_F {
                        left: cx - box_hw,
                        top: cy - 102.0 * u,
                        right: cx + box_hw,
                        bottom: cy - 58.0 * u,
                    };
                    if !date_w.is_empty() {
                        rt.DrawText(&date_w, &tf_date, &date_rc, &br_date, Default::default(), Default::default());
                    }
                    rt.DrawText(&time_w, &tf_time, &time_rc, &br_time, Default::default(), Default::default());
                    if !np_w.is_empty() {
                        let np_rc = D2D_RECT_F {
                            left: cx - box_hw,
                            top: cy + 84.0 * u,
                            right: cx + box_hw,
                            bottom: cy + 120.0 * u,
                        };
                        rt.DrawText(&np_w, &tf_np, &np_rc, &br_date, Default::default(), Default::default());
                    }
                }
            }
        }

        rt.EndDraw(None, None)
            .map_err(|e| format!("EndDraw clock: {e:?}"))?;

        let total = (w as usize) * (h as usize) * 4;
        let mut out = vec![0u8; total];
        std::ptr::copy_nonoverlapping(bits as *const u8, out.as_mut_ptr(), total);
        bake_clock_sdf_and_shadow(&mut out, w as usize, h as usize, u);
        Ok(out)
    }
}

// ============================================================================
// Direct3D 11 Spatial Photo GPU Renderer (6-Step Relief Parallax + Flow + PDE)
// ============================================================================

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SpatialUniforms {
    /// (width, height, time_sec, dt_sec)
    res_time: [f32; 4],
    /// (mouse_x, mouse_y, prev_mouse_x, prev_mouse_y)
    mouse: [f32; 4],
    /// (mouse_vx, mouse_vy, mouse_active, audio_bass)
    motion_audio: [f32; 4],
    /// (w_prism, w_neon, w_water, w_sunlit)
    weights_a: [f32; 4],
    /// (w_editorial, w_minimal, depth_strength, atmosphere_strength)
    weights_b: [f32; 4],
    /// (glow_strength, motion_strength, sun_u, sun_v)
    fx_sun: [f32; 4],
    /// (horizon_y, clock_depth_plane, clock_enabled, has_clock_overlap)
    clock_params: [f32; 4],
    /// (accent_r, accent_g, accent_b, sim_frame)
    accent_meta: [f32; 4],
    /// (photo_w, photo_h, sim_w, sim_h)
    tex_dims: [f32; 4],
    /// (click_u, click_v, click_pulse, has_depth_hi)
    click_info: [f32; 4],
    /// (fg_split_plane, fx_off_flag, grid_w, grid_h)
    scene_meta: [f32; 4],
    /// Living Clock Art pigment 0 (hero primary sRGB) + `w = photo_seed`
    clock_pal0: [f32; 4],
    /// Living Clock Art pigment 1 (contrast secondary sRGB) + `w = clock_art_id (0..6)`
    clock_pal1: [f32; 4],
    /// Living Clock Art pigment 2 (luminous highlight sRGB) + `w = clock_center_x`
    clock_pal2: [f32; 4],
    /// Living Clock Art pigment 3 (deep shadow sRGB) + `w = clock_center_y`
    clock_pal3: [f32; 4],
    /// Adaptive clock ink sRGB (`rgb`) + `w = quiet_zone_bg_luminance`
    clock_ink: [f32; 4],
    /// Adaptive clock halo sRGB (`rgb`) + `w = 0.0`
    clock_halo: [f32; 4],
    /// Multi-monitor Ultrawide Span UV sub-rect `(u0, v0, du, dv)`; defaults to `(0, 0, 1, 1)`.
    span_rect: [f32; 4],
    /// Transition A: `(progress 0..1 [1.0 = inactive], style_id 0..3, fg_thresh, has_distinct_subject)`
    trans_a: [f32; 4],
    /// Transition B: `(transition_seed, prev_photo_aspect, new_photo_aspect, 0.0)`
    trans_b: [f32; 4],
}

struct SpatialSimPingPong {
    _tex: [ID3D11Texture2D; 2],
    rtv: [ID3D11RenderTargetView; 2],
    srv: [ID3D11ShaderResourceView; 2],
    cur: usize,
}

impl SpatialSimPingPong {
    fn new(dev: &ID3D11Device, w: u32, h: u32) -> Result<Self, String> {
        let mk = || -> Result<(ID3D11Texture2D, ID3D11RenderTargetView, ID3D11ShaderResourceView), String> {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex = None;
            let mut rtv = None;
            let mut srv = None;
            unsafe {
                dev.CreateTexture2D(&desc, None, Some(&mut tex))
                    .map_err(|e| format!("SpatialSim CreateTexture2D: {e:?}"))?;
                let tex = tex.ok_or("SpatialSim null tex")?;
                dev.CreateRenderTargetView(&tex, None, Some(&mut rtv))
                    .map_err(|e| format!("SpatialSim CreateRTV: {e:?}"))?;
                dev.CreateShaderResourceView(&tex, None, Some(&mut srv))
                    .map_err(|e| format!("SpatialSim CreateSRV: {e:?}"))?;
                Ok((tex, rtv.ok_or("null rtv")?, srv.ok_or("null srv")?))
            }
        };
        let (t0, r0, s0) = mk()?;
        let (t1, r1, s1) = mk()?;
        Ok(Self {
            _tex: [t0, t1],
            rtv: [r0, r1],
            srv: [s0, s1],
            cur: 0,
        })
    }

    fn clear_zero(&mut self, ctx: &ID3D11DeviceContext) {
        let zero = [0.0f32; 4];
        unsafe {
            ctx.ClearRenderTargetView(&self.rtv[0], &zero);
            ctx.ClearRenderTargetView(&self.rtv[1], &zero);
        }
        self.cur = 0;
    }

    fn read_srv(&self) -> ID3D11ShaderResourceView {
        self.srv[self.cur].clone()
    }

    fn write_rtv(&self) -> ID3D11RenderTargetView {
        self.rtv[1 - self.cur].clone()
    }

    fn flip(&mut self) {
        self.cur = 1 - self.cur;
    }
}

pub struct SpatialGpuRenderer {
    vs: ID3D11VertexShader,
    ps_sim: ID3D11PixelShader,
    ps_prep_depth: ID3D11PixelShader,
    ps_display: ID3D11PixelShader,
    cbuf: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    sim: SpatialSimPingPong,
    photo_srv: Option<ID3D11ShaderResourceView>,
    prev_photo_srv: Option<ID3D11ShaderResourceView>,
    prev_photo_dims: (u32, u32),
    transition_elapsed: f32,
    transition_duration: f32,
    transition_style: u8,
    last_resolved_transition: u8,
    transition_seed: f32,
    transition_fg_thresh: f32,
    transition_has_subject: f32,
    mask_srv: Option<ID3D11ShaderResourceView>,
    flow_srv: Option<ID3D11ShaderResourceView>,
    clock_srv: Option<ID3D11ShaderResourceView>,
    depth_src_srv: Option<ID3D11ShaderResourceView>,
    depth_hi_tex: Option<ID3D11Texture2D>,
    depth_hi_rtv: Option<ID3D11RenderTargetView>,
    depth_hi_srv: Option<ID3D11ShaderResourceView>,
    depth_hi_dims: (u32, u32),
    depth_hi_dirty: bool,
    click_info: [f32; 4],
    photo_dims: (u32, u32),
    frame_idx: u32,
    display_span_rect: [f32; 4],
    display_virtual_dims: Option<(u32, u32)>,
}

/// Computes `(fg_depth_threshold, has_distinct_subject_0_or_1)` for Spatial Photo 3D transitions.
/// Automatically detects clean foreground subjects (characters, peaks, portraits) and returns
/// `has_distinct_subject = 0.0` on flat/abstract scenes so Subject Sketch falls back cleanly
/// to a full-canvas diagonal ink sweep + diamond reveal with zero patchy cutout artifacts.
pub fn compute_subject_transition_params(analysis: &SpatialSceneAnalysis) -> (f32, f32) {
    let n = (analysis.grid_w as usize).saturating_mul(analysis.grid_h as usize);
    if n == 0 || analysis.mask_rgba.len() < n * 4 {
        return (0.55, 0.0);
    }
    let mut hist = [0u32; 256];
    for px in analysis.mask_rgba.chunks_exact(4).take(n) {
        hist[px[3] as usize] += 1;
    }
    let pct = |q: f32| -> f32 {
        let target = ((n as f32) * q.clamp(0.0, 1.0)) as u32;
        let mut acc = 0u32;
        for (i, &c) in hist.iter().enumerate() {
            acc += c;
            if acc >= target {
                return (i as f32) / 255.0;
            }
        }
        1.0
    };
    let p10 = pct(0.10);
    let p90 = pct(0.90);
    let spread = p90 - p10;
    if spread < 0.22 {
        return (0.55, 0.0);
    }
    let candidate = if analysis.fg_split_plane.is_finite()
        && analysis.fg_split_plane > 0.22
        && analysis.fg_split_plane < 0.88
    {
        analysis.fg_split_plane
    } else {
        pct(0.68).clamp(0.32, 0.78)
    };
    let thresh_bin = ((candidate * 255.0).round() as usize).clamp(1, 254);
    let fg_count: u32 = hist[thresh_bin..].iter().sum();
    let fg_frac = (fg_count as f32) / (n as f32);
    if (0.06..=0.46).contains(&fg_frac) {
        (candidate, 1.0)
    } else if fg_frac > 0.46 && fg_frac <= 0.78 {
        // Hug the hero foreground tightly so nearby mid-sky/glow isn't swallowed into the subject cutout
        let tighter = pct(0.62).max(candidate + 0.05).min(0.84);
        let t_bin = ((tighter * 255.0).round() as usize).clamp(1, 254);
        let t_frac = (hist[t_bin..].iter().sum::<u32>() as f32) / (n as f32);
        if (0.08..=0.52).contains(&t_frac) {
            (tighter, 1.0)
        } else {
            (candidate, 1.0)
        }
    } else {
        // Retry with 68th-percentile slice when bimodal split was slightly skewed
        let alt = pct(0.68).clamp(0.30, 0.80);
        let alt_bin = ((alt * 255.0).round() as usize).clamp(1, 254);
        let alt_frac = (hist[alt_bin..].iter().sum::<u32>() as f32) / (n as f32);
        if spread >= 0.30 && (0.08..=0.65).contains(&alt_frac) {
            (alt, 1.0)
        } else {
            (candidate, 0.0)
        }
    }
}

/// Resolves user transition mode (`0..=8`) into concrete GPU shader style (`1..=7`, or `0` = Instant).
/// In `0 = Auto (Smart)`, chooses the best-matched signature effect for the incoming photo's
/// archetype & subject isolation while guaranteeing no two consecutive switches repeat the same effect.
pub fn resolve_effective_transition_style(
    requested_mode: u8,
    analysis: &SpatialSceneAnalysis,
    has_distinct_subject: bool,
    last_resolved: u8,
) -> u8 {
    match requested_mode {
        1..=7 => requested_mode,
        8..=u8::MAX => 0, // Instant (off)
        0 => {
            let candidates: [u8; 3] = if has_distinct_subject {
                match analysis.archetype {
                    SpatialArchetype::SunlitNature => [2, 1, 5],      // Ink Wash, Subject Sketch, Liquid Ripple
                    SpatialArchetype::HorizonWater => [5, 2, 1],      // Liquid Ripple, Ink Wash, Subject Sketch
                    SpatialArchetype::PrismaticCrystal => [3, 1, 4],  // Prism Shatter, Subject Sketch, Katana Slice
                    SpatialArchetype::NocturnalNeon => [4, 3, 1],     // Katana Slice, Prism Shatter, Subject Sketch
                    SpatialArchetype::SpatialEditorial => [1, 6, 4],  // Subject Sketch, Depth Emerge, Katana Slice
                    SpatialArchetype::MinimalPure => [1, 6, 2],       // Subject Sketch, Depth Emerge, Ink Wash
                }
            } else {
                match analysis.archetype {
                    SpatialArchetype::SunlitNature => [2, 5, 4],
                    SpatialArchetype::HorizonWater => [5, 2, 3],
                    SpatialArchetype::PrismaticCrystal => [3, 4, 5],
                    SpatialArchetype::NocturnalNeon => [4, 3, 5],
                    SpatialArchetype::SpatialEditorial => [4, 2, 3],
                    SpatialArchetype::MinimalPure => [2, 4, 5],
                }
            };
            let pick_idx = ((analysis.photo_seed.abs() as usize) % 2).min(1);
            let primary = candidates[pick_idx];
            if primary != last_resolved {
                primary
            } else {
                candidates
                    .iter()
                    .copied()
                    .find(|&c| c != last_resolved)
                    .unwrap_or(candidates[0])
            }
        }
    }
}

fn spatial_transition_duration_secs(shader_style: u8) -> f32 {
    match shader_style {
        1 => 2.05, // Subject Sketch (2-beat ink -> diagonal fill -> 4-shard diamond split + 3D pop)
        2 => 1.85, // Ink Wash (Sumi-e / watercolor bleed)
        3 => 1.75, // Prism Shatter (refractive Voronoi glass shards)
        4 => 1.42, // Katana Slice (luminous angled blade shear)
        5 => 1.65, // Liquid Ripple (glass pond shockwave & curl)
        6 => 1.55, // Depth Emerge (3D foreground glide + radial sweep)
        7 => 1.05, // Soft Fade (calm depth-ordered crossfade)
        _ => 0.0,  // Instant
    }
}

fn create_immutable_srv(
    dev: &ID3D11Device,
    w: u32,
    h: u32,
    format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
    bytes: &[u8],
) -> Result<ID3D11ShaderResourceView, String> {
    if w == 0 || h == 0 || bytes.len() < (w as usize) * (h as usize) * 4 {
        return Err("invalid texture bytes".into());
    }
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: bytes.as_ptr() as *const c_void,
        SysMemPitch: w * 4,
        SysMemSlicePitch: 0,
    };
    let mut tex = None;
    let mut srv = None;
    unsafe {
        dev.CreateTexture2D(&desc, Some(&init), Some(&mut tex))
            .map_err(|e| format!("CreateTexture2D: {e:?}"))?;
        let tex = tex.ok_or("null tex")?;
        dev.CreateShaderResourceView(&tex, None, Some(&mut srv))
            .map_err(|e| format!("CreateSRV: {e:?}"))?;
    }
    srv.ok_or_else(|| "null srv".into())
}

impl SpatialGpuRenderer {
    pub fn new(dev: &ID3D11Device) -> Result<Self, String> {
        let hlsl_src = spatial_hlsl_source();
        let vs_bytes =
            crate::live_wallpaper_shaders::compile_hlsl(&hlsl_src, "VSMain", "vs_5_0")?;
        let ps_sim_bytes =
            crate::live_wallpaper_shaders::compile_hlsl(&hlsl_src, "PSSim", "ps_5_0")?;
        let ps_prep_bytes = crate::live_wallpaper_shaders::compile_hlsl(
            &hlsl_src,
            "PSPrepDepth",
            "ps_5_0",
        )?;
        let ps_disp_bytes = crate::live_wallpaper_shaders::compile_hlsl(
            &hlsl_src,
            "PSDisplay",
            "ps_5_0",
        )?;

        let mut vs = None;
        let mut ps_sim = None;
        let mut ps_prep_depth = None;
        let mut ps_display = None;
        let mut cbuf = None;
        let mut sampler = None;
        unsafe {
            dev.CreateVertexShader(&vs_bytes, None, Some(&mut vs))
                .map_err(|e| format!("CreateVertexShader: {e:?}"))?;
            dev.CreatePixelShader(&ps_sim_bytes, None, Some(&mut ps_sim))
                .map_err(|e| format!("CreatePixelShader(sim): {e:?}"))?;
            dev.CreatePixelShader(&ps_prep_bytes, None, Some(&mut ps_prep_depth))
                .map_err(|e| format!("CreatePixelShader(prep_depth): {e:?}"))?;
            dev.CreatePixelShader(&ps_disp_bytes, None, Some(&mut ps_display))
                .map_err(|e| format!("CreatePixelShader(display): {e:?}"))?;

            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: ((size_of::<SpatialUniforms>() + 15) & !15) as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            dev.CreateBuffer(&cb_desc, None, Some(&mut cbuf))
                .map_err(|e| format!("CreateBuffer: {e:?}"))?;

            let samp_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            dev.CreateSamplerState(&samp_desc, Some(&mut sampler))
                .map_err(|e| format!("CreateSamplerState: {e:?}"))?;
        }

        let sim = SpatialSimPingPong::new(dev, SIM_W, SIM_H)?;
        Ok(Self {
            vs: vs.ok_or("null vs")?,
            ps_sim: ps_sim.ok_or("null ps_sim")?,
            ps_prep_depth: ps_prep_depth.ok_or("null ps_prep_depth")?,
            ps_display: ps_display.ok_or("null ps_display")?,
            cbuf: cbuf.ok_or("null cbuf")?,
            sampler: sampler.ok_or("null sampler")?,
            sim,
            photo_srv: None,
            prev_photo_srv: None,
            prev_photo_dims: (1, 1),
            transition_elapsed: 0.0,
            transition_duration: 0.0,
            transition_style: 0,
            last_resolved_transition: 0,
            transition_seed: 0.0,
            transition_fg_thresh: 0.55,
            transition_has_subject: 0.0,
            mask_srv: None,
            flow_srv: None,
            clock_srv: None,
            depth_src_srv: None,
            depth_hi_tex: None,
            depth_hi_rtv: None,
            depth_hi_srv: None,
            depth_hi_dims: (0, 0),
            depth_hi_dirty: false,
            click_info: [0.5, 0.5, 0.0, 0.0],
            photo_dims: (1, 1),
            frame_idx: 0,
            display_span_rect: [0.0, 0.0, 1.0, 1.0],
            display_virtual_dims: None,
        })
    }

    /// Configures a seamless multi-monitor Ultrawide Span UV sub-rectangle for the display pass.
    pub fn set_display_span(&mut self, uv_rect: [f32; 4], virtual_dims: Option<(u32, u32)>) {
        self.display_span_rect = uv_rect;
        self.display_virtual_dims = virtual_dims;
    }

    fn ensure_depth_hi_target(&mut self, dev: &ID3D11Device, photo_w: u32, photo_h: u32) -> Result<(), String> {
        let hi_w = photo_w.clamp(512, 1920);
        let hi_h = photo_h.clamp(288, 1080);
        if self.depth_hi_dims == (hi_w, hi_h) && self.depth_hi_rtv.is_some() && self.depth_hi_srv.is_some() {
            return Ok(());
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: hi_w,
            Height: hi_h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R16G16_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut tex = None;
        let mut rtv = None;
        let mut srv = None;
        unsafe {
            dev.CreateTexture2D(&desc, None, Some(&mut tex))
                .map_err(|e| format!("DepthHi CreateTexture2D: {e:?}"))?;
            let tex = tex.ok_or("DepthHi null tex")?;
            dev.CreateRenderTargetView(&tex, None, Some(&mut rtv))
                .map_err(|e| format!("DepthHi CreateRTV: {e:?}"))?;
            dev.CreateShaderResourceView(&tex, None, Some(&mut srv))
                .map_err(|e| format!("DepthHi CreateSRV: {e:?}"))?;
            self.depth_hi_tex = Some(tex);
            self.depth_hi_rtv = rtv;
            self.depth_hi_srv = srv;
            self.depth_hi_dims = (hi_w, hi_h);
        }
        Ok(())
    }

    pub fn set_click_impulse(&mut self, u: f32, v: f32, pulse: f32) {
        self.click_info[0] = u.clamp(0.0, 1.0);
        self.click_info[1] = v.clamp(0.0, 1.0);
        self.click_info[2] = pulse.clamp(0.0, 1.0);
    }

    pub fn update_depth_and_fill(
        &mut self,
        dev: &ID3D11Device,
        analysis: &SpatialSceneAnalysis,
    ) -> Result<(), String> {
        self.mask_srv = Some(create_immutable_srv(
            dev,
            analysis.grid_w,
            analysis.grid_h,
            DXGI_FORMAT_R8G8B8A8_UNORM,
            &analysis.mask_rgba,
        )?);
        self.flow_srv = Some(create_immutable_srv(
            dev,
            analysis.grid_w,
            analysis.grid_h,
            DXGI_FORMAT_R8G8B8A8_UNORM,
            &analysis.flow_rgba,
        )?);
        self.depth_src_srv = if analysis.depth_dual_rg16.len()
            >= (analysis.grid_w as usize) * (analysis.grid_h as usize) * 4
        {
            Some(create_immutable_srv(
                dev,
                analysis.grid_w,
                analysis.grid_h,
                DXGI_FORMAT_R16G16_UNORM,
                &analysis.depth_dual_rg16,
            )?)
        } else {
            None
        };
        let (pw, ph) = self.photo_dims;
        if pw > 1 && ph > 1 {
            let _ = self.ensure_depth_hi_target(dev, pw, ph);
        }
        let (fg_th, has_subj) = compute_subject_transition_params(analysis);
        self.transition_fg_thresh = fg_th;
        self.transition_has_subject = has_subj;
        self.depth_hi_dirty = self.depth_src_srv.is_some();
        Ok(())
    }

    pub fn upload_scene(
        &mut self,
        dev: &ID3D11Device,
        ctx: &ID3D11DeviceContext,
        photo_bgra: &[u8],
        photo_w: u32,
        photo_h: u32,
        analysis: &SpatialSceneAnalysis,
        clock_bgra: Option<(&[u8], u32, u32)>,
    ) -> Result<(), String> {
        self.upload_scene_with_transition(
            dev,
            ctx,
            photo_bgra,
            photo_w,
            photo_h,
            analysis,
            clock_bgra,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upload_scene_with_transition(
        &mut self,
        dev: &ID3D11Device,
        ctx: &ID3D11DeviceContext,
        photo_bgra: &[u8],
        photo_w: u32,
        photo_h: u32,
        analysis: &SpatialSceneAnalysis,
        clock_bgra: Option<(&[u8], u32, u32)>,
        transition_style: Option<u8>,
    ) -> Result<(), String> {
        let new_photo_srv = create_immutable_srv(
            dev,
            photo_w,
            photo_h,
            DXGI_FORMAT_B8G8R8A8_UNORM,
            photo_bgra,
        )?;
        let (fg_th, has_subj) = compute_subject_transition_params(analysis);
        if let Some(req_mode) = transition_style {
            let eff_style = resolve_effective_transition_style(
                req_mode,
                analysis,
                has_subj > 0.5,
                self.last_resolved_transition,
            );
            let dur = spatial_transition_duration_secs(eff_style);
            if dur > 0.0 && self.photo_srv.is_some() {
                self.prev_photo_srv = self.photo_srv.take();
                self.prev_photo_dims = self.photo_dims;
                self.transition_elapsed = 0.0;
                self.transition_duration = dur;
                self.transition_style = eff_style;
                self.last_resolved_transition = eff_style;
                self.transition_seed = analysis.photo_seed;
                self.transition_fg_thresh = fg_th;
                self.transition_has_subject = has_subj;
            } else {
                self.prev_photo_srv = None;
                self.transition_elapsed = 0.0;
                self.transition_duration = 0.0;
            }
        } else {
            self.prev_photo_srv = None;
            self.transition_elapsed = 0.0;
            self.transition_duration = 0.0;
        }
        self.photo_srv = Some(new_photo_srv);
        self.mask_srv = Some(create_immutable_srv(
            dev,
            analysis.grid_w,
            analysis.grid_h,
            DXGI_FORMAT_R8G8B8A8_UNORM,
            &analysis.mask_rgba,
        )?);
        self.flow_srv = Some(create_immutable_srv(
            dev,
            analysis.grid_w,
            analysis.grid_h,
            DXGI_FORMAT_R8G8B8A8_UNORM,
            &analysis.flow_rgba,
        )?);
        self.depth_src_srv = if analysis.depth_dual_rg16.len()
            >= (analysis.grid_w as usize) * (analysis.grid_h as usize) * 4
        {
            Some(create_immutable_srv(
                dev,
                analysis.grid_w,
                analysis.grid_h,
                DXGI_FORMAT_R16G16_UNORM,
                &analysis.depth_dual_rg16,
            )?)
        } else {
            None
        };
        self.clock_srv = match clock_bgra {
            Some((bytes, cw, ch)) => Some(create_immutable_srv(
                dev,
                cw,
                ch,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                bytes,
            )?),
            None => None,
        };
        self.photo_dims = (photo_w.max(1), photo_h.max(1));
        self.ensure_depth_hi_target(dev, self.photo_dims.0, self.photo_dims.1)?;
        self.depth_hi_dirty = self.depth_src_srv.is_some();
        self.sim.clear_zero(ctx);
        self.frame_idx = 0;
        Ok(())
    }

    pub fn is_transition_active(&self) -> bool {
        self.prev_photo_srv.is_some()
            && self.transition_duration > 0.0
            && self.transition_elapsed < self.transition_duration
    }

    pub fn active_transition_style(&self) -> u8 {
        self.transition_style
    }

    /// Replays the chosen transition live on the current 4K photo (used by Studio's `▶` button)
    /// using a lightweight temporary 640x360 twilight backdrop that drops immediately on completion.
    pub fn trigger_preview_transition(
        &mut self,
        dev: &ID3D11Device,
        analysis: &SpatialSceneAnalysis,
        requested_mode: u8,
    ) -> bool {
        if self.photo_srv.is_none() {
            return false;
        }
        let (fg_th, has_subj) = compute_subject_transition_params(analysis);
        let eff_style = resolve_effective_transition_style(
            requested_mode,
            analysis,
            has_subj > 0.5,
            self.last_resolved_transition,
        );
        let dur = spatial_transition_duration_secs(eff_style);
        if dur <= 0.0 {
            self.prev_photo_srv = None;
            self.transition_elapsed = 0.0;
            self.transition_duration = 0.0;
            return false;
        }
        if self.prev_photo_srv.is_none() {
            let (pw, ph) = (640u32, 360u32);
            let bg = synthesize_fallback_twilight_photo_bgra(pw, ph);
            let Ok(srv) = create_immutable_srv(dev, pw, ph, DXGI_FORMAT_B8G8R8A8_UNORM, &bg) else {
                return false;
            };
            self.prev_photo_srv = Some(srv);
            self.prev_photo_dims = (pw, ph);
        }
        self.transition_elapsed = 0.0;
        self.transition_duration = dur;
        self.transition_style = eff_style;
        self.last_resolved_transition = eff_style;
        self.transition_seed = (analysis.photo_seed + 17.3) % 997.0;
        self.transition_fg_thresh = fg_th;
        self.transition_has_subject = has_subj;
        true
    }

    pub fn transition_progress(&self) -> f32 {
        if self.prev_photo_srv.is_some() && self.transition_duration > 0.0 {
            (self.transition_elapsed / self.transition_duration).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    #[cfg(test)]
    pub fn set_transition_progress_for_test(&mut self, frac: f32) {
        if self.prev_photo_srv.is_some() && self.transition_duration > 0.0 {
            self.transition_elapsed = (frac.clamp(0.0, 1.0)) * self.transition_duration;
        }
    }

    pub fn has_scene(&self) -> bool {
        self.photo_srv.is_some() && self.mask_srv.is_some()
    }

    pub fn reset_sim(&mut self, ctx: &ID3D11DeviceContext) {
        self.sim.clear_zero(ctx);
        self.frame_idx = 0;
    }

    pub fn update_clock_layer(
        &mut self,
        dev: &ID3D11Device,
        clock_bgra: Option<(&[u8], u32, u32)>,
    ) -> Result<(), String> {
        self.clock_srv = match clock_bgra {
            Some((bytes, cw, ch)) => Some(create_immutable_srv(
                dev,
                cw,
                ch,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                bytes,
            )?),
            None => None,
        };
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_to_rtv(
        &mut self,
        ctx: &ID3D11DeviceContext,
        target_rtv: &ID3D11RenderTargetView,
        out_w: u32,
        out_h: u32,
        analysis: &SpatialSceneAnalysis,
        ctrl: &SpatialUserControls,
        time_sec: f32,
        dt_sec: f32,
        mouse_uv: (f32, f32),
        prev_mouse_uv: (f32, f32),
        mouse_active: f32,
        audio_bass: f32,
    ) {
        self.render_internal(
            ctx,
            target_rtv,
            out_w,
            out_h,
            analysis,
            ctrl,
            time_sec,
            dt_sec,
            mouse_uv,
            prev_mouse_uv,
            mouse_active,
            audio_bass,
            true,
        );
    }

    /// Re-uses already-stepped water simulation buffers to draw cleanly onto secondary monitors
    /// or Chameleon palette readback targets without double-stepping PDE waves.
    #[allow(clippy::too_many_arguments)]
    pub fn render_display_only_to_rtv(
        &mut self,
        ctx: &ID3D11DeviceContext,
        target_rtv: &ID3D11RenderTargetView,
        out_w: u32,
        out_h: u32,
        analysis: &SpatialSceneAnalysis,
        ctrl: &SpatialUserControls,
        time_sec: f32,
        dt_sec: f32,
        mouse_uv: (f32, f32),
        prev_mouse_uv: (f32, f32),
        mouse_active: f32,
        audio_bass: f32,
    ) {
        self.render_internal(
            ctx,
            target_rtv,
            out_w,
            out_h,
            analysis,
            ctrl,
            time_sec,
            dt_sec,
            mouse_uv,
            prev_mouse_uv,
            mouse_active,
            audio_bass,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_internal(
        &mut self,
        ctx: &ID3D11DeviceContext,
        target_rtv: &ID3D11RenderTargetView,
        out_w: u32,
        out_h: u32,
        analysis: &SpatialSceneAnalysis,
        ctrl: &SpatialUserControls,
        time_sec: f32,
        dt_sec: f32,
        mouse_uv: (f32, f32),
        prev_mouse_uv: (f32, f32),
        mouse_active: f32,
        audio_bass: f32,
        step_sim: bool,
    ) {
        if out_w == 0 || out_h == 0 || self.photo_srv.is_none() || self.mask_srv.is_none() {
            return;
        }
        let dt = if dt_sec.is_finite() { dt_sec.clamp(0.001, 0.05) } else { 0.016 };
        let w_eff = analysis.effective_weights(ctrl);
        let vx = (mouse_uv.0 - prev_mouse_uv.0) / dt;
        let vy = (mouse_uv.1 - prev_mouse_uv.1) / dt;
        if step_sim {
            self.frame_idx = self.frame_idx.wrapping_add(1);
            // Release previous 4K photo SRV cleanly 1 frame after transition finishes (so any
            // mirrored/spanned secondary monitors rendered the exact same final frame, and VRAM
            // drops straight back to 0 permanent overhead).
            if self.prev_photo_srv.is_some() && self.transition_duration > 0.0 {
                if self.transition_elapsed >= self.transition_duration {
                    self.prev_photo_srv = None;
                    self.transition_elapsed = 0.0;
                    self.transition_duration = 0.0;
                } else {
                    self.transition_elapsed =
                        (self.transition_elapsed + dt).min(self.transition_duration);
                }
            }
        }

        let trans_progress = if self.prev_photo_srv.is_some() && self.transition_duration > 0.0 {
            (self.transition_elapsed / self.transition_duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let prev_aspect =
            (self.prev_photo_dims.0.max(1) as f32) / (self.prev_photo_dims.1.max(1) as f32);
        let new_aspect =
            (self.photo_dims.0.max(1) as f32) / (self.photo_dims.1.max(1) as f32);

        let qz = analysis.resolved_quiet_zone(ctrl);
        let eff_art = analysis.effective_clock_art(ctrl);
        let pal = analysis.palette_rgb;
        let u = SpatialUniforms {
            res_time: [out_w as f32, out_h as f32, time_sec, dt],
            mouse: [mouse_uv.0, mouse_uv.1, prev_mouse_uv.0, prev_mouse_uv.1],
            motion_audio: [vx.clamp(-4.0, 4.0), vy.clamp(-4.0, 4.0), mouse_active, audio_bass.clamp(0.0, 1.5)],
            weights_a: [w_eff.prism, w_eff.neon, w_eff.water, w_eff.sunlit],
            weights_b: [
                w_eff.editorial,
                w_eff.minimal,
                ctrl.depth_strength.clamp(0.0, 1.0),
                ctrl.atmosphere_strength.clamp(0.0, 1.0),
            ],
            fx_sun: [
                ctrl.glow_strength.clamp(0.0, 1.0),
                ctrl.motion_strength.clamp(0.0, 1.0),
                analysis.sun_uv.0,
                analysis.sun_uv.1,
            ],
            clock_params: [
                analysis.horizon_y,
                qz.clock_depth_plane,
                if ctrl.clock_enabled && self.clock_srv.is_some() { 1.0 } else { 0.0 },
                if qz.has_foreground_overlap { 1.0 } else { 0.0 },
            ],
            accent_meta: [
                analysis.accent_rgb.0,
                analysis.accent_rgb.1,
                analysis.accent_rgb.2,
                self.frame_idx as f32,
            ],
            tex_dims: [
                self.photo_dims.0 as f32,
                self.photo_dims.1 as f32,
                SIM_W as f32,
                SIM_H as f32,
            ],
            click_info: [
                self.click_info[0],
                self.click_info[1],
                self.click_info[2],
                if self.depth_hi_srv.is_some() && self.depth_src_srv.is_some() { 1.0 } else { 0.0 },
            ],
            scene_meta: [
                analysis.fg_split_plane,
                if ctrl.fx_off { 1.0 } else { 0.0 },
                analysis.grid_w.max(1) as f32,
                analysis.grid_h.max(1) as f32,
            ],
            clock_pal0: [pal[0][0], pal[0][1], pal[0][2], analysis.photo_seed],
            clock_pal1: [pal[1][0], pal[1][1], pal[1][2], eff_art.shader_id()],
            clock_pal2: [pal[2][0], pal[2][1], pal[2][2], qz.center_x],
            clock_pal3: [pal[3][0], pal[3][1], pal[3][2], qz.center_y],
            clock_ink: [
                qz.ink_rgb.0 as f32 / 255.0,
                qz.ink_rgb.1 as f32 / 255.0,
                qz.ink_rgb.2 as f32 / 255.0,
                qz.bg_luminance,
            ],
            clock_halo: [
                qz.halo_rgb.0 as f32 / 255.0,
                qz.halo_rgb.1 as f32 / 255.0,
                qz.halo_rgb.2 as f32 / 255.0,
                0.0,
            ],
            span_rect: [0.0, 0.0, 1.0, 1.0],
            trans_a: [
                trans_progress,
                self.transition_style as f32,
                self.transition_fg_thresh,
                self.transition_has_subject,
            ],
            trans_b: [self.transition_seed, prev_aspect, new_aspect, 0.0],
        };

        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if ctx
                .Map(&self.cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                .is_ok()
                && !mapped.pData.is_null()
            {
                std::ptr::copy_nonoverlapping(&u, mapped.pData as *mut SpatialUniforms, 1);
                ctx.Unmap(&self.cbuf, 0);
            }

            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&self.vs, None);
            ctx.VSSetConstantBuffers(0, Some(&[Some(self.cbuf.clone())]));
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.cbuf.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));

            // One-time (<1 ms) GPU High-Res Dual-Depth Prep Pass (runs ONLY when photo or depth changes!)
            // Renders native-resolution 16-bit R16G16_FLOAT `tDepthHi`:
            //   R = 4-tap Cubic B-Spline smooth parallax depth (zero 4.6px stair-steps, zero fold)
            //   G = 1080p RGB-guided crisp clock occlusion depth (1-pixel anti-aliased silhouettes)
            if self.depth_hi_dirty {
                if let (Some(rtv_hi), Some(src_srv)) = (self.depth_hi_rtv.clone(), self.depth_src_srv.clone()) {
                    let (hi_w, hi_h) = self.depth_hi_dims;
                    let hi_vp = D3D11_VIEWPORT {
                        TopLeftX: 0.0,
                        TopLeftY: 0.0,
                        Width: hi_w as f32,
                        Height: hi_h as f32,
                        MinDepth: 0.0,
                        MaxDepth: 1.0,
                    };
                    ctx.RSSetViewports(Some(&[hi_vp]));
                    ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None, None]));
                    ctx.OMSetRenderTargets(Some(&[Some(rtv_hi)]), None);
                    ctx.PSSetShader(&self.ps_prep_depth, None);
                    ctx.PSSetShaderResources(
                        0,
                        Some(&[self.photo_srv.clone(), None, None, None, None, Some(src_srv)]),
                    );
                    ctx.Draw(3, 0);
                    ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None, None]));
                    ctx.OMSetRenderTargets(Some(&[None]), None);
                }
                self.depth_hi_dirty = false;
            }

            if step_sim {
                // Pass 1: PDE interactive water & cursor wake simulation (lightweight 384x216)
                let sim_vp = D3D11_VIEWPORT {
                    TopLeftX: 0.0,
                    TopLeftY: 0.0,
                    Width: SIM_W as f32,
                    Height: SIM_H as f32,
                    MinDepth: 0.0,
                    MaxDepth: 1.0,
                };
                ctx.RSSetViewports(Some(&[sim_vp]));
                ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None, None]));
                let sim_rtv = self.sim.write_rtv();
                ctx.OMSetRenderTargets(Some(&[Some(sim_rtv)]), None);
                ctx.PSSetShader(&self.ps_sim, None);
                ctx.PSSetShaderResources(
                    0,
                    Some(&[
                        self.photo_srv.clone(),
                        self.mask_srv.clone(),
                        self.flow_srv.clone(),
                        Some(self.sim.read_srv()),
                        None,
                        None,
                    ]),
                );
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None, None]));
                self.sim.flip();
            }

            // Pass 2: Full-resolution Spatial Display pass (applies Ultrawide Span UV slice when active)
            if self.display_span_rect != [0.0, 0.0, 1.0, 1.0] || self.display_virtual_dims.is_some()
            {
                let mut u_disp = u;
                u_disp.span_rect = self.display_span_rect;
                if let Some((vw, vh)) = self.display_virtual_dims {
                    u_disp.res_time[0] = vw.max(1) as f32;
                    u_disp.res_time[1] = vh.max(1) as f32;
                }
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                if ctx
                    .Map(&self.cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                    .is_ok()
                    && !mapped.pData.is_null()
                {
                    std::ptr::copy_nonoverlapping(
                        &u_disp,
                        mapped.pData as *mut SpatialUniforms,
                        1,
                    );
                    ctx.Unmap(&self.cbuf, 0);
                }
            }
            let disp_vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: out_w as f32,
                Height: out_h as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            ctx.RSSetViewports(Some(&[disp_vp]));
            ctx.OMSetRenderTargets(Some(&[Some(target_rtv.clone())]), None);
            ctx.PSSetShader(&self.ps_display, None);
            ctx.PSSetShaderResources(
                0,
                Some(&[
                    self.photo_srv.clone(),
                    self.mask_srv.clone(),
                    self.flow_srv.clone(),
                    Some(self.sim.read_srv()),
                    self.clock_srv.clone(),
                    self.depth_hi_srv.clone(),
                    self.prev_photo_srv.clone(),
                ]),
            );
            ctx.Draw(3, 0);
            ctx.PSSetShaderResources(0, Some(&[None, None, None, None, None, None, None]));
            ctx.OMSetRenderTargets(Some(&[None]), None);
        }
    }
}

// ============================================================================
// HLSL Spatial Photo Engine Shader
//   - 6-Step Relief Heightfield Parallax (crisp foreground separation, zero edge stretch)
//   - 2-Phase Cyclic Flow-Map Advection (continuous strand/cloud drift, face-locked)
//   - Real PDE Water Ripples + Fresnel Specular Glints (strictly in detected water)
//   - Distinct Per-Archetype Restrained Physics (Prism, Neon, Water, Sunlit, Editorial, Minimal)
//   - True 3D Depth-Occluded Editorial Clock composited behind foreground silhouettes
// ============================================================================

fn spatial_hlsl_source() -> String {
    let mut s = String::with_capacity(
        HLSL_SPATIAL_PHOTO_ENGINE_HEAD.len()
            + HLSL_SPATIAL_TRANSITIONS.len()
            + HLSL_SPATIAL_PHOTO_ENGINE_TAIL.len(),
    );
    s.push_str(HLSL_SPATIAL_PHOTO_ENGINE_HEAD);
    s.push_str(HLSL_SPATIAL_TRANSITIONS);
    s.push_str(HLSL_SPATIAL_PHOTO_ENGINE_TAIL);
    s
}

const HLSL_SPATIAL_PHOTO_ENGINE_HEAD: &str = r#"
cbuffer SpatialCB : register(b0) {
    float4 uResTime;      // w, h, time, dt
    float4 uMouse;        // mx, my, pmx, pmy
    float4 uMotionAudio;  // vx, vy, mouseActive, audioBass
    float4 uWeightsA;     // prism, neon, water, sunlit
    float4 uWeightsB;     // editorial, minimal, depthStr, atmoStr
    float4 uFxSun;        // glowStr, motionStr, sunU, sunV
    float4 uClockParams;  // horizonY, clockDepthPlane, clockEnabled, hasOverlap
    float4 uAccentMeta;   // accR, accG, accB, frameIdx
    float4 uTexDims;      // photoW, photoH, simW, simH
    float4 uClickInfo;    // clickU, clickV, clickPulse, hasDepthHi
    float4 uSceneMeta;    // fgSplitPlane, fxOffFlag, gridW, gridH
    float4 uClockPal0;    // pal0.rgb, photoSeed
    float4 uClockPal1;    // pal1.rgb, clockArtId (0=Flat,1=Marble,2=Fluted,3=Chrome,4=Crystal,5=Neon,6=Caustic)
    float4 uClockPal2;    // pal2.rgb, clockCenterX
    float4 uClockPal3;    // pal3.rgb, clockCenterY
    float4 uClockInk;     // ink.rgb, bgLuminance
    float4 uClockHalo;    // halo.rgb, 0
    float4 uSpanRect;     // multi-monitor Ultrawide Span UV sub-rect (u0, v0, du, dv)
    float4 uTransA;       // progress 0..1 (1=idle), styleId 0..3, fgThresh, hasDistinctSubject
    float4 uTransB;       // seed, prevAspect, newAspect, 0
};

Texture2D<float4> tPhoto     : register(t0);
Texture2D<float4> tMask      : register(t1); // R=emissive, G=water, B=flow, A=depth
Texture2D<float4> tFlow      : register(t2); // RG=flowVec(0..1), B=sky, A=subjectLock
Texture2D<float4> tSim       : register(t3); // R=waterH, G=prevH, B=wake, A=1
Texture2D<float4> tClock     : register(t4); // premultiplied BGRA editorial clock
Texture2D<float4> tDepthHi   : register(t5); // R=16-bit smooth parallax depth, G=1080p crisp clock depth
Texture2D<float4> tPrevPhoto : register(t6); // previous 4K photo (bound strictly during active transition)
SamplerState sLinear : register(s0);

struct PSIn {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
};

PSIn VSMain(uint id : SV_VertexID) {
    PSIn o;
    float2 p = float2((id == 1) ? 3.0 : -1.0, (id == 2) ? -3.0 : 1.0);
    o.pos = float4(p, 0.0, 1.0);
    float2 baseUv = float2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    o.uv = uSpanRect.xy + baseUv * uSpanRect.zw;
    return o;
}

float hash12(float2 p) {
    float3 p3 = frac(float3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.x + p3.y) * p3.z);
}

float2 hash22(float2 p) {
    float3 p3 = frac(float3(p.xyx) * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.xx + p3.yz) * p3.zy);
}

float vnoise(float2 p) {
    float2 i = floor(p);
    float2 f = frac(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash12(i);
    float b = hash12(i + float2(1.0, 0.0));
    float c = hash12(i + float2(0.0, 1.0));
    float d = hash12(i + float2(1.0, 1.0));
    return lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
}

float fbm(float2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 3; i++) {
        v += a * vnoise(p);
        p = p * 2.03 + float2(17.1, 31.7);
        a *= 0.5;
    }
    return v;
}

float2 coverUvForAspect(float2 uv, float zoom, float imgAsp) {
    float scrAsp = uResTime.x / max(uResTime.y, 1.0);
    float ia = max(imgAsp, 0.1);
    float2 q = uv - 0.5;
    if (scrAsp > ia) {
        q.y *= ia / scrAsp;
    } else {
        q.x *= scrAsp / ia;
    }
    return q * zoom + 0.5;
}

float2 coverUv(float2 uv, float zoom) {
    return coverUvForAspect(uv, zoom, uTexDims.x / max(uTexDims.y, 1.0));
}

float distToSeg(float2 p, float2 a, float2 b, float aspect) {
    float2 pa = (p - a) * float2(aspect, 1.0);
    float2 ba = (b - a) * float2(aspect, 1.0);
    float h = saturate(dot(pa, ba) / max(dot(ba, ba), 1e-6));
    return length(pa - ba * h);
}

// Pass 1: Tactile PDE Water Wave + Click Ripple Ring + Cursor Wake Simulation
float4 PSSim(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 px = 1.0 / max(uTexDims.zw, float2(16.0, 16.0));
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z;
    float dt = uResTime.w;

    if (uAccentMeta.w < 1.5) {
        return float4(0.0, 0.0, 0.0, 1.0);
    }

    float water = tMask.SampleLevel(sLinear, coverUv(uv, 0.955), 0.0).g;
    float4 cur = tSim.Sample(sLinear, uv);
    float h = cur.x;
    float hPrev = cur.y;
    float wake = cur.z * exp(-dt * 1.35);

    float hL = tSim.Sample(sLinear, uv - float2(px.x, 0.0)).x;
    float hR = tSim.Sample(sLinear, uv + float2(px.x, 0.0)).x;
    float hU = tSim.Sample(sLinear, uv - float2(0.0, px.y)).x;
    float hD = tSim.Sample(sLinear, uv + float2(0.0, px.y)).x;
    float lap = (hL + hR + hU + hD) - 4.0 * h;
    float hNext = (2.0 * h - hPrev + 0.23 * lap) * 0.985 * smoothstep(0.03, 0.18, water);

    // Responsive cursor wake across lakes/ponds/wet streets
    if (uMotionAudio.z > 0.05) {
        float d = distToSeg(uv, uMouse.zw, uMouse.xy, aspect);
        float spd = clamp(length(uMotionAudio.xy), 0.04, 2.0);
        hNext += exp(-d * d * 220.0) * spd * dt * 2.2 * water;
        wake = saturate(wake + exp(-d * d * 200.0) * spd * dt * 2.8);
    }

    // Tactile desktop click launches clean concentric PDE capillary ripples on water (never a flat crater!)
    if (uClickInfo.z > 0.78 && water > 0.06) {
        float dc = length((uv - uClickInfo.xy) * float2(aspect, 1.0));
        float drop = exp(-dc * dc * 880.0) - 0.35 * exp(-dc * dc * 240.0);
        float impulse = saturate((uClickInfo.z - 0.78) / 0.22);
        hNext += drop * impulse * 0.42 * water;
    }

    // Occasional soft natural water droplet when water archetype is active
    if (uWeightsA.z > 0.15) {
        float slot = floor(t * 0.85);
        if (frac(t * 0.85) < 0.06) {
            float2 dp = float2(
                0.15 + hash12(float2(slot, 3.1)) * 0.70,
                clamp(uClockParams.x + 0.08 + hash12(float2(slot, 9.7)) * 0.38, 0.45, 0.92)
            );
            float dd = length((uv - dp) * float2(aspect, 1.0));
            hNext += exp(-dd * dd * 640.0) * 0.20 * water;
        }
    }

    // Smooth soft-saturation prevents flat-topped wave clipping artifacts
    hNext = tanh(hNext * 1.15) * 0.78;
    return float4(hNext, h, wake, 1.0);
}

// Exact 4-tap GPU Cubic B-Spline upsample (C2-smooth, strictly positive weights, zero ringing/stair-steps)
float2 sampleDepthSrcCubic(float2 uv, float2 texSize) {
    float2 tc = uv * texSize - 0.5;
    float2 f = frac(tc);
    float2 tc0 = tc - f;
    float2 f2 = f * f;
    float2 f3 = f2 * f;

    float2 w0 = (1.0 / 6.0) * (-f3 + 3.0 * f2 - 3.0 * f + 1.0);
    float2 w1 = (1.0 / 6.0) * ( 3.0 * f3 - 6.0 * f2 + 4.0);
    float2 w2 = (1.0 / 6.0) * (-3.0 * f3 + 3.0 * f2 + 3.0 * f + 1.0);
    float2 w3 = (1.0 / 6.0) * f3;

    float2 s0 = w0 + w1;
    float2 s1 = w2 + w3;
    float2 t0 = (tc0 - 0.5 + w1 / max(s0, 1e-5)) / texSize;
    float2 t1 = (tc0 + 1.5 + w3 / max(s1, 1e-5)) / texSize;

    float2 d00 = tDepthHi.SampleLevel(sLinear, saturate(float2(t0.x, t0.y)), 0.0).rg;
    float2 d10 = tDepthHi.SampleLevel(sLinear, saturate(float2(t1.x, t0.y)), 0.0).rg;
    float2 d01 = tDepthHi.SampleLevel(sLinear, saturate(float2(t0.x, t1.y)), 0.0).rg;
    float2 d11 = tDepthHi.SampleLevel(sLinear, saturate(float2(t1.x, t1.y)), 0.0).rg;

    return lerp(lerp(d00, d10, s1.x), lerp(d01, d11, s1.x), s1.y);
}

// One-time GPU Dual-Depth Preparation Pass (R16G16_FLOAT, native resolution up to 1920x1080):
//   R = Cubic B-Spline smooth foreground-protected parallax depth (zero stair-steps, zero fold)
//   G = Native-resolution RGB-guided joint-bilateral depth for crisp 1-pixel 3D clock occlusion
float4 PSPrepDepth(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float2 gridSize = max(uSceneMeta.zw, float2(64.0, 36.0));
    float2 cubicRG = sampleDepthSrcCubic(uv, gridSize);
    float dPar = saturate(cubicRG.r);

    // Native-resolution RGB-guided bilateral upsample for razor-sharp 3D clock occlusion
    float3 c0 = tPhoto.SampleLevel(sLinear, uv, 0.0).rgb;
    float2 gStep = 1.0 / gridSize;
    float sumD = 0.0;
    float sumW = 0.0;
    [unroll]
    for (int dy = -2; dy <= 2; dy++) {
        [unroll]
        for (int dx = -2; dx <= 2; dx++) {
            float2 off = float2((float)dx, (float)dy);
            float2 su = saturate(uv + off * gStep);
            float3 cs = tPhoto.SampleLevel(sLinear, su, 0.0).rgb;
            float ds = tDepthHi.SampleLevel(sLinear, su, 0.0).g;
            float3 dc = cs - c0;
            float colDist2 = dot(dc, dc);
            float r2 = dot(off, off);
            // Safe wide sigma_c (~0.13) keeps specular rims solid while snapping silhouette boundaries cleanly
            float w = exp(-r2 * 0.24 - colDist2 * 28.0);
            sumD += ds * w;
            sumW += w;
        }
    }
    float dClock = (sumW > 1e-4) ? saturate(sumD / sumW) : saturate(cubicRG.g);
    return float4(dPar, dClock, 0.0, 1.0);
}

float sampleParallaxDepth(float2 uv) {
    if (uClickInfo.w > 0.5) {
        return tDepthHi.SampleLevel(sLinear, saturate(uv), 0.0).r;
    }
    return tMask.SampleLevel(sLinear, saturate(uv), 0.0).a;
}

// High-precision continuous 24-step relief trace + 5-step binary refinement directly against
// our native-resolution 16-bit C2-smooth `tDepthHi.r` heightfield (pivot = 0.45):
//   - Zero 4.6px stair-step blocks (1080p 16-bit Cubic B-Spline surface)
//   - Zero double outlines or ghost silhouettes (monotonic fold-free Jacobian)
//   - True foreground occlusion on the overlapping side
float2 traceContinuousReliefUv(float2 baseUv, float2 viewOff, out float outDepth) {
    if (dot(viewOff, viewOff) < 1e-8) {
        outDepth = sampleParallaxDepth(baseUv);
        return baseUv;
    }
    const int STEPS = 24;
    float layerStep = 1.0 / (float)STEPS;
    float2 uvStep = viewOff * layerStep;
    float curLayer = 1.0;
    float2 curUv = baseUv - viewOff * 0.55;
    float prevLayer = 1.0;
    float2 prevUv = curUv;
    float curD = sampleParallaxDepth(curUv);
    bool hit = (curD >= curLayer);

    [unroll]
    for (int i = 0; i < STEPS; i++) {
        if (hit) break;
        prevLayer = curLayer;
        prevUv = curUv;
        curUv += uvStep;
        curLayer -= layerStep;
        curD = sampleParallaxDepth(curUv);
        if (curD >= curLayer) {
            hit = true;
        }
    }

    // 5 binary refinement steps converge to exact sub-pixel intersection inside [prevUv..curUv]
    float2 loUv = prevUv;
    float loL = prevLayer;
    float2 hiUv = curUv;
    float hiL = curLayer;
    [unroll]
    for (int b = 0; b < 5; b++) {
        float2 mUv = 0.5 * (loUv + hiUv);
        float mL = 0.5 * (loL + hiL);
        float mD = sampleParallaxDepth(mUv);
        if (mD >= mL) {
            hiUv = mUv;
            hiL = mL;
        } else {
            loUv = mUv;
            loL = mL;
        }
    }
    float2 finalUv = clamp(hiUv, float2(0.002, 0.002), float2(0.998, 0.998));
    outDepth = sampleParallaxDepth(finalUv);
    return finalUv;
}

// 3D depth-sorted rain streak layer helper (used strictly by Nocturnal Neon)
float rainLayer(float2 uv, float aspect, float t, float cols, float speed, float slant, float seed) {
    float2 p = float2(uv.x * aspect + uv.y * slant, uv.y);
    p.y -= t * speed;
    float2 g = float2(p.x * cols, p.y * (cols * 0.22));
    float2 id = floor(g);
    float2 f = frac(g);
    float h = hash12(id + seed);
    if (h < 0.78) return 0.0;
    float xOff = (hash12(id + seed + 13.7) - 0.5) * 0.65;
    float dx = abs(f.x - 0.5 - xOff);
    float streakX = exp(-dx * dx * 240.0);
    float streakY = smoothstep(0.05, 0.45, f.y) * smoothstep(0.98, 0.65, f.y);
    return streakX * streakY * (0.45 + 0.55 * hash12(id + seed + 29.1));
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z;
    float2 pxSim = 1.0 / max(uTexDims.zw, float2(16.0, 16.0));

    bool isFxOff = (uSceneMeta.y > 0.5);
    float wPrism = isFxOff ? 0.0 : uWeightsA.x;
    float wNeon  = isFxOff ? 0.0 : uWeightsA.y;
    float wWater = isFxOff ? 0.0 : uWeightsA.z;
    float wSun   = isFxOff ? 0.0 : uWeightsA.w;
    float wEdit  = isFxOff ? 0.0 : uWeightsB.x;
    float wMin   = isFxOff ? 0.0 : uWeightsB.y;
    float depthStr = uWeightsB.z * (isFxOff ? 1.0 : (1.0 - wMin * 0.70));
    float atmoStr  = isFxOff ? 0.0 : uWeightsB.w;
    float glowStr  = isFxOff ? 0.0 : uFxSun.x;
    float motStr   = isFxOff ? 0.0 : uFxSun.y * (1.0 - wMin);
    float audio    = uMotionAudio.w;

    // Clean zoom margin scaled to parallax amplitude so outer monitor edges never clamp-streak
    float zoom = lerp(1.0, 0.968, depthStr);
    float2 baseUv = coverUv(uv, zoom);
    float2 uvDx = ddx(baseUv);
    float2 uvDy = ddy(baseUv);

    // Smooth view vector combining cursor parallax + gentle subtle ambient breath
    float2 amb = float2(sin(t * 0.24) * 0.22, cos(t * 0.19) * 0.12);
    float2 cur = lerp(amb, clamp(uMouse.xy - 0.5, -0.5, 0.5) * 2.0, saturate(uMotionAudio.z));

    // Unified Continuous 3D Relief Parallax on 16-bit C2-smooth full-res `tDepthHi.r`
    float2 viewOff = cur * (0.0145 * depthStr);
    float depth = 0.0;
    float2 activeUv = traceContinuousReliefUv(baseUv, viewOff, depth);

    float4 mask = tMask.SampleLevel(sLinear, activeUv, 0.0);
    float4 flw  = tFlow.SampleLevel(sLinear, activeUv, 0.0);
    float emMask    = mask.r;
    float waterMask = mask.g * saturate(wWater + wNeon * 0.45);
    float flowMask  = mask.b;
    float2 flowDir  = flw.rg * 2.0 - 1.0;
    float skyMask   = flw.b;
    float subjLock  = flw.a;

    // Interactive PDE water displacement + organic perspective-foreshortened capillary ripples
    float4 sim = tSim.Sample(sLinear, uv);
    float hL = tSim.Sample(sLinear, uv - float2(pxSim.x, 0.0)).x;
    float hR = tSim.Sample(sLinear, uv + float2(pxSim.x, 0.0)).x;
    float hU = tSim.Sample(sLinear, uv - float2(0.0, pxSim.y)).x;
    float hD = tSim.Sample(sLinear, uv + float2(0.0, pxSim.y)).x;
    float waterPersp = saturate((activeUv.y - uClockParams.x) / max(1.0 - uClockParams.x, 0.25));
    float2 ruv = float2(activeUv.x * 16.0, activeUv.y * lerp(65.0, 26.0, waterPersp));
    float nW1 = fbm(ruv + float2(t * 0.18, -t * 0.24)) - 0.5;
    float nW2 = fbm(ruv * 1.85 + float2(-t * 0.22, t * 0.15)) - 0.5;
    float2 capWave = float2(nW1 * 0.0024 + nW2 * 0.0012, nW2 * 0.0009) * (0.35 + 0.65 * waterPersp);
    float2 waterDisp = (float2((hL - hR) * 0.036, (hU - hD) * 0.044) + capWave) * waterMask * (0.4 + 0.6 * motStr);

    // 2-Phase Cyclic Flow-Map Advection (strictly locked to zero near depth silhouettes & portraits)
    float edgeLock = saturate(subjLock);
    float flowAmt = flowMask * (1.0 - edgeLock * 0.96) * motStr;
    float flowAmp = 0.0046 * (0.68 * wPrism + 0.58 * wSun + 0.36 * wWater + 0.26 * wEdit + 0.22 * wNeon);

    // Pure native-4K photo sample: zero low-res infill blur, zero cliff-seam double outlines!
    float2 sampUv = clamp(activeUv + waterDisp, float2(0.002, 0.002), float2(0.998, 0.998));
    float3 col = pow(max(tPhoto.SampleGrad(sLinear, sampUv, uvDx, uvDy).rgb, 0.0), 2.2);

    if (flowAmt > 0.04 && flowAmp > 1e-5) {
        float2 fUvBase = sampUv;
        float phase0 = frac(t * 0.22);
        float phase1 = frac(t * 0.22 + 0.5);
        float blendW = abs(2.0 * phase0 - 1.0);
        float2 uvA = clamp(fUvBase - flowDir * ((phase0 - 0.5) * flowAmp * flowAmt), float2(0.002, 0.002), float2(0.998, 0.998));
        float2 uvB = clamp(fUvBase - flowDir * ((phase1 - 0.5) * flowAmp * flowAmt), float2(0.002, 0.002), float2(0.998, 0.998));
        float3 cA = pow(max(tPhoto.SampleGrad(sLinear, uvA, uvDx, uvDy).rgb, 0.0), 2.2);
        float3 cB = pow(max(tPhoto.SampleGrad(sLinear, uvB, uvDx, uvDy).rgb, 0.0), 2.2);
        float3 flowed = lerp(cA, cB, blendW);
        col = lerp(col, flowed, flowAmt);
    }

    float2 fUvBase = clamp(activeUv + waterDisp, float2(0.002, 0.002), float2(0.998, 0.998));
    float2 parUv = activeUv;
    float3 acc = max(uAccentMeta.rgb, float3(0.3, 0.3, 0.3));
    float colLum = dot(col, float3(0.2126, 0.7152, 0.0722));

    // ------------------------------------------------------------------------
    // REAL 3D DEPTH-NORMAL DYNAMIC CURSOR RELIGHTING (Zero washout on OLED black!)
    // ------------------------------------------------------------------------
    float3 relightDir = float3(cur.x * 1.25 + sin(t * 0.32) * 0.20, -cur.y * 1.05 - 0.15, 0.85);
    if (depthStr > 0.04 && !isFxOff && (1.0 - wMin) > 0.05) {
        float2 nStep = float2(2.4 / 416.0, 2.4 / 234.0);
        float dL = sampleParallaxDepth(parUv - float2(nStep.x, 0.0));
        float dR = sampleParallaxDepth(parUv + float2(nStep.x, 0.0));
        float dU = sampleParallaxDepth(parUv - float2(0.0, nStep.y));
        float dD = sampleParallaxDepth(parUv + float2(0.0, nStep.y));
        float3 surfN = normalize(float3((dL - dR) * 2.2, (dU - dD) * 2.2, 1.0));
        float3 keyL = normalize(relightDir);
        float3 halfV = normalize(keyL + float3(0.0, 0.0, 1.0));
        float ndl = saturate(dot(surfN, keyL));
        float spec3D = pow(saturate(dot(surfN, halfV)), 16.0);
        float rim3D = pow(1.0 - saturate(surfN.z), 1.65) * saturate(dot(surfN.xy, keyL.xy) * 0.5 + 0.5);
        float fgLit = smoothstep(0.16, 0.65, depth) * smoothstep(0.015, 0.08, colLum) * depthStr;
        float relightAmt = (0.28 + 0.45 * glowStr) * fgLit;
        col *= lerp(1.0, 0.86 + 0.28 * ndl, relightAmt * 0.85);
        col += (col * 0.65 + acc * 0.35) * (spec3D * 0.14 + rim3D * 0.22) * relightAmt * (0.45 + 0.55 * saturate(uMotionAudio.z) + audio * 0.35);
        colLum = dot(col, float3(0.2126, 0.7152, 0.0722));
    }

    // ------------------------------------------------------------------------
    // ARCHETYPE 1: Prismatic Crystal (Cursor-tilted holographic facets + click prism wave)
    // ------------------------------------------------------------------------
    if (wPrism > 0.02) {
        // Estimate crisp local facet normal from photo luminance gradient for true holographic tilt!
        float2 gPx = float2(0.0025 / aspect, 0.0025);
        float lR = dot(tPhoto.SampleLevel(sLinear, saturate(fUvBase + float2(gPx.x, 0.0)), 0.0).rgb, float3(0.299, 0.587, 0.114));
        float lL = dot(tPhoto.SampleLevel(sLinear, saturate(fUvBase - float2(gPx.x, 0.0)), 0.0).rgb, float3(0.299, 0.587, 0.114));
        float lD = dot(tPhoto.SampleLevel(sLinear, saturate(fUvBase + float2(0.0, gPx.y)), 0.0).rgb, float3(0.299, 0.587, 0.114));
        float lU = dot(tPhoto.SampleLevel(sLinear, saturate(fUvBase - float2(0.0, gPx.y)), 0.0).rgb, float3(0.299, 0.587, 0.114));
        float3 facetN = normalize(float3((lL - lR) * 3.8, (lU - lD) * 3.8, 1.0));
        float3 lightDir = normalize(float3(cur.x * 1.15 + sin(t * 0.55) * 0.35, -cur.y * 0.95 + 0.25, 1.0));
        float specTilt = pow(saturate(dot(facetN, lightDir)), 5.0);

        float sweep = sin(parUv.x * 9.0 - parUv.y * 6.0 - t * 1.35 + cur.x * 3.4 - cur.y * 2.1) * 0.5 + 0.5;
        float clickWave = 0.0;
        if (uClickInfo.z > 0.02) {
            float dc = length((uv - uClickInfo.xy) * float2(aspect, 1.0));
            float rad = (1.0 - uClickInfo.z) * 0.72;
            clickWave = exp(-pow((dc - rad) * 14.0, 2.0)) * uClickInfo.z;
        }
        float glint = (pow(sweep, 3.5) * 0.55 + specTilt * 0.75 + clickWave * 0.95) * emMask * (0.45 + 0.55 * glowStr);
        float2 dispDir = float2(0.0020 + cur.x * 0.0010, -0.0009 + cur.y * 0.0006) * (0.4 + 0.6 * sweep) * emMask * wPrism;
        float rCh = pow(max(tPhoto.SampleLevel(sLinear, saturate(fUvBase + dispDir), 0.0).r, 0.0), 2.2);
        float bCh = pow(max(tPhoto.SampleLevel(sLinear, saturate(fUvBase - dispDir), 0.0).b, 0.0), 2.2);
        float3 prismRgb = float3(rCh, col.g, bCh);
        col = lerp(col, prismRgb, emMask * 0.60 * wPrism * glowStr);
        float ph = t * 1.2 + parUv.x * 11.0 + cur.x * 4.0 + clickWave * 3.0;
        float3 irid = float3(
            0.76 + 0.24 * sin(ph),
            0.84 + 0.16 * sin(ph + 2.1),
            1.00
        );
        col += irid * glint * (0.34 + audio * 0.35) * wPrism;

        // Depth-sorted subtle diamond dust motes in the far/mid space (occluded behind foreground!)
        float bgVis = 1.0 - smoothstep(0.55, 0.85, depth);
        float2 mg = (uv + float2(-t * 0.018, -t * 0.012)) * float2(aspect * 15.0, 15.0);
        float2 mid = floor(mg);
        float mh = hash12(mid + 19.3);
        if (mh > 0.87) {
            float2 mf = frac(mg) - 0.5 - (hash22(mid + 5.7) - 0.5) * 0.55;
            float tw = 0.35 + 0.65 * pow(0.5 + 0.5 * sin(t * (2.2 + mh * 2.5) + mh * 31.0), 2.0);
            col += irid * exp(-dot(mf, mf) * 340.0) * tw * bgVis * 0.45 * wPrism * atmoStr;
        }
    }

    // ------------------------------------------------------------------------
    // ARCHETYPE 2: Nocturnal Neon (Selective bloom + 3D depth-occluded rain streaks!)
    // ------------------------------------------------------------------------
    if (wNeon > 0.02) {
        float2 bo = float2(0.0048 / aspect, 0.0048);
        float3 bSum = float3(0.0, 0.0, 0.0);
        float e0 = tMask.SampleLevel(sLinear, saturate(fUvBase + float2( bo.x, 0.0)), 0.0).r;
        float e1 = tMask.SampleLevel(sLinear, saturate(fUvBase - float2( bo.x, 0.0)), 0.0).r;
        float e2 = tMask.SampleLevel(sLinear, saturate(fUvBase + float2(0.0,  bo.y)), 0.0).r;
        float e3 = tMask.SampleLevel(sLinear, saturate(fUvBase - float2(0.0,  bo.y)), 0.0).r;
        bSum += pow(max(tPhoto.SampleLevel(sLinear, saturate(fUvBase + float2( bo.x, 0.0)), 0.0).rgb, 0.0), 2.2) * e0;
        bSum += pow(max(tPhoto.SampleLevel(sLinear, saturate(fUvBase - float2( bo.x, 0.0)), 0.0).rgb, 0.0), 2.2) * e1;
        bSum += pow(max(tPhoto.SampleLevel(sLinear, saturate(fUvBase + float2(0.0,  bo.y)), 0.0).rgb, 0.0), 2.2) * e2;
        bSum += pow(max(tPhoto.SampleLevel(sLinear, saturate(fUvBase - float2(0.0,  bo.y)), 0.0).rgb, 0.0), 2.2) * e3;
        float pulse = 0.88 + 0.12 * sin(t * 2.4 + parUv.x * 14.0) + audio * 0.55;
        col += (bSum * 0.25) * (0.32 * pulse * glowStr * wNeon);

        // 2-layer 3D depth-sorted rain streaks: subtle & natural behind foreground, never bright glare over white clouds!
        float rainVisFar = 1.0 - smoothstep(0.28, 0.52, depth);
        float rainVisMid = 1.0 - smoothstep(0.56, 0.80, depth);
        float rFar = rainLayer(uv + cur * 0.006, aspect, t, 42.0, 0.72, 0.08 + cur.x * 0.03, 11.3) * rainVisFar;
        float rMid = rainLayer(uv + cur * 0.014, aspect, t, 26.0, 1.08, 0.10 + cur.x * 0.04, 47.9) * rainVisMid;
        float3 rainCol = lerp(float3(0.58, 0.74, 0.92), acc, 0.35);
        float darkRainGate = 0.25 + 0.75 * (1.0 - smoothstep(0.25, 0.85, colLum));
        col += rainCol * (rFar * 0.07 + rMid * 0.10) * darkRainGate * atmoStr * motStr * wNeon;

        // Subtle deep-background urban haze (never over foreground subject, never washes OLED black)
        float farHaze = (1.0 - smoothstep(0.25, 0.72, depth)) * (1.0 - skyMask * 0.5) * smoothstep(0.012, 0.08, colLum);
        float hm = fbm(float2(uv.x * 3.8 - t * 0.025, uv.y * 5.2));
        col += acc * smoothstep(0.45, 0.85, hm) * farHaze * 0.055 * atmoStr * wNeon;
    }

    // ------------------------------------------------------------------------
    // ARCHETYPE 3: Horizon Water (Directional Fresnel liquid glint + horizon mist)
    // ------------------------------------------------------------------------
    if (wWater > 0.02 && waterMask > 0.01) {
        float2 wGrad = float2(hL - hR, hU - hD);
        float slope = length(wGrad);
        float3 wN = normalize(float3(wGrad.x * 2.4, wGrad.y * 2.4, 1.0));
        float3 sunL = normalize(float3((uFxSun.z - uv.x) * 0.85, (uFxSun.w - uv.y) * 0.85 - 0.32, 0.62));
        float sunSpec = pow(saturate(dot(wN, sunL)), 10.0) * saturate(slope * 3.4);
        float capSpec = pow(saturate(length(capWave) * 140.0), 2.2) * 0.16;
        float subtleCrest = pow(saturate(slope * 1.9), 2.0) * 0.075;
        float wakeGlint = sim.z * 0.055;
        col += lerp(float3(0.92, 0.96, 1.0), acc, 0.42) * (sunSpec * 0.32 + capSpec + subtleCrest + wakeGlint) * waterMask * (0.48 + audio * 0.25) * wWater;
        float wMist = fbm(float2(uv.x * 4.0 - t * 0.028, uv.y * 7.0));
        float hBand = exp(-pow((uv.y - uClockParams.x) * 9.0, 2.0));
        col += float3(0.18, 0.22, 0.26) * smoothstep(0.42, 0.85, wMist) * hBand * (1.0 - depth * 0.7) * 0.15 * atmoStr * wWater;
    }

    // ------------------------------------------------------------------------
    // ARCHETYPE 4: Sunlit Nature (12-sample jittered Mie scatter + OLED black floor + 3D pollen!)
    // ------------------------------------------------------------------------
    if (wSun > 0.02) {
        float2 sunPos = uFxSun.zw;
        float2 toSun = sunPos - uv;
        float jit = hash12(inp.pos.xy);
        float shaft = 0.0;
        [unroll]
        for (int s = 1; s <= 12; s++) {
            float f = ((float)s - jit) / 12.0;
            float2 sp = saturate(uv + toSun * (f * 0.52));
            float sd = tMask.SampleLevel(sLinear, sp, 0.0).a;
            float sk = tFlow.SampleLevel(sLinear, sp, 0.0).b;
            shaft += sk * (1.0 - smoothstep(0.38, 0.72, sd));
        }
        shaft /= 12.0;
        float dist = length(toSun * float2(aspect, 1.0));
        float distFall = exp(-dist * 1.65);
        float cloudDrift = 0.65 + 0.35 * fbm(uv * float2(3.2, 2.4) + float2(-t * 0.022, t * 0.010));
        float occHere = 1.0 - smoothstep(0.42, 0.76, depth);
        // OLED Black Floor: never wash out pure pitch-black space or dark studio portraits!
        float oledGate = smoothstep(0.025, 0.14, max(colLum, skyMask));
        float3 sunCol = lerp(float3(1.0, 0.89, 0.70), acc, 0.22);
        col += sunCol * shaft * cloudDrift * distFall * occHere * oledGate * (0.14 * atmoStr * wSun);

        // 3D depth-sorted sunlit floating pollen/dust bokeh motes (gently deflected by cursor breeze!)
        float2 breezeOff = (uv - uMouse.xy);
        float bDist = length(breezeOff * float2(aspect, 1.0));
        float2 push = normalize(breezeOff + 1e-4) * exp(-bDist * 7.5) * 0.032 * uMotionAudio.z;
        float2 mUv = uv + push + float2(-t * 0.014, -t * 0.008 + sin(t * 0.5 + uv.x * 6.0) * 0.006);
        float2 mg = mUv * float2(aspect * 11.0, 11.0);
        float2 mid = floor(mg);
        float mh = hash12(mid + 73.1);
        if (mh > 0.86) {
            float moteDepth = 0.22 + hash12(mid + 91.7) * 0.55;
            float moteVis = 1.0 - smoothstep(moteDepth - 0.08, moteDepth + 0.08, depth);
            float2 mf = frac(mg) - 0.5 - (hash22(mid + 14.3) - 0.5) * 0.52;
            float softDot = exp(-dot(mf, mf) * 190.0);
            float pulseM = 0.45 + 0.55 * sin(t * (1.4 + mh * 1.8) + mh * 40.0);
            col += sunCol * softDot * pulseM * moteVis * (0.28 * atmoStr * motStr * wSun);
        }
    }

    // ------------------------------------------------------------------------
    // ARCHETYPE 5: Spatial Editorial (Dark Space / Studio Portraits — OLED blacks + 3D dust!)
    // ------------------------------------------------------------------------
    if (wEdit > 0.02) {
        float2 doff = float2(0.0032 / aspect, 0.0032);
        float dEdge = abs(depth - sampleParallaxDepth(parUv + doff))
                    + abs(depth - sampleParallaxDepth(parUv - doff));
        float rim = smoothstep(0.08, 0.24, dEdge) * smoothstep(0.45, 0.74, depth) * smoothstep(0.02, 0.10, colLum);
        float breath = 0.72 + 0.28 * sin(t * 0.85) + audio * 0.25;
        col += acc * rim * breath * 0.09 * glowStr * wEdit;

        // Ultra-crisp 3D depth-sorted celestial / studio micro-dust strictly BEHIND foreground subjects
        float2 eUv = uv + cur * 0.008 + float2(-t * 0.009, -t * 0.006);
        float2 eg = eUv * float2(aspect * 14.0, 14.0);
        float2 eid = floor(eg);
        float eh = hash12(eid + 137.4);
        if (eh > 0.89) {
            float eDepth = 0.14 + hash12(eid + 51.2) * 0.42;
            float eVis = 1.0 - smoothstep(eDepth - 0.05, eDepth + 0.05, depth);
            float2 ef = frac(eg) - 0.5 - (hash22(eid + 22.9) - 0.5) * 0.58;
            float speck = exp(-dot(ef, ef) * 340.0);
            float tw = 0.38 + 0.62 * pow(0.5 + 0.5 * sin(t * (1.3 + eh * 1.9) + eh * 47.0), 2.0);
            col += lerp(float3(0.88, 0.92, 1.0), acc, 0.35) * speck * tw * eVis * (0.24 * atmoStr * motStr * wEdit);
        }
    }

    // ------------------------------------------------------------------------
    // PHOTO-ADAPTIVE LIVING CLOCK ART + 3D DEPTH OCCLUSION + CAST SHADOW
    // tClock channels: R=timeMask, G=exact Euclidean 3D bevel SDF, B=dateMask, A=soft outer halo
    // Uses crisp 1080p RGB-guided `tDepthHi.g` for razor-sharp 1-pixel anti-aliased occlusion!
    // ------------------------------------------------------------------------
    if (uClockParams.z > 0.5) {
        float clockPlane = uClockParams.y;
        // During an active transition, choreograph the behind-subject clock gliding smoothly up
        // from behind the foreground subject as the background parts!
        float clkTransT = (uTransA.x < 0.999) ? smoothstep(0.60, 0.96, uTransA.x) : 1.0;
        float clkEase   = 1.0 - pow(1.0 - clkTransT, 3.0);
        float2 clkSlide = float2(0.0, (1.0 - clkEase) * 0.026);
        // Clock moves with the exact parallax of its 3D depth plane: uv + (0.45 - d) * viewOff
        float2 clockUv = uv + (0.45 - clockPlane) * viewOff + clkSlide;
        float4 clk = tClock.SampleLevel(sLinear, saturate(clockUv), 0.0);
        float timeMask = clk.r;
        float sdf      = clk.g;
        float dateMask = clk.b;
        float haloMask = clk.a;

        if (timeMask > 0.003 || dateMask > 0.003 || haloMask > 0.015) {
            float clockDepth = (uClickInfo.w > 0.5)
                ? tDepthHi.SampleLevel(sLinear, saturate(activeUv), 0.0).g
                : depth;
            float fgOcc = (uClockParams.w > 0.5)
                ? smoothstep(clockPlane - 0.015, clockPlane + 0.015, clockDepth)
                : 0.0;
            float vis = (1.0 - fgOcc) * clkEase;

            if (vis > 0.003) {
                float bgLum = uClockInk.w;
                float3 inkLin  = pow(max(uClockInk.rgb, 0.0), 2.2);
                float3 haloLin = pow(max(uClockHalo.rgb, 0.0), 2.2);

                // Project a subtle cast 3D shadow from foreground limbs/peaks onto the clock!
                float castSh = 0.0;
                if (uClockParams.w > 0.5 && fgOcc < 0.92) {
                    float2 shShift = float2(-relightDir.x * 0.006, -relightDir.y * 0.006 + 0.003);
                    float2 shFgUv = saturate(parUv + shShift);
                    float shD = (uClickInfo.w > 0.5)
                        ? tDepthHi.SampleLevel(sLinear, shFgUv, 0.0).g
                        : tMask.SampleLevel(sLinear, shFgUv, 0.0).a;
                    castSh = smoothstep(clockPlane + 0.04, clockPlane + 0.16, shD) * (1.0 - fgOcc);
                }

                // 1. Soft contrast-locked ambient halo behind digits & date (zero boxy cards!)
                float artId = uClockPal1.w;
                float haloStr = (artId > 0.5) ? lerp(0.32, 0.44, smoothstep(0.45, 0.85, bgLum)) : 0.34;
                float outerHalo = haloMask * (1.0 - max(timeMask, dateMask)) * haloStr;
                if (outerHalo > 0.002) {
                    float3 shTarget = (bgLum > 0.55) ? float3(0.015, 0.018, 0.025) : haloLin;
                    col = lerp(col, shTarget, outerHalo * vis);
                }

                // 2. Unified Sculpted 3D Living Art for BOTH Hero Numerals (`timeMask`) AND Date (`dateMask`)!
                // Both channels carry their own exact Euclidean 3D SDF glass bevel in `tClock.g` so the
                // Date & Split Divider gleam with the exact same Liquid Marble / Fluted / Chrome / Crystal art!
                float glyphMask = max(timeMask, dateMask);
                float isDatePx  = step(timeMask + 0.01, dateMask);
                if (glyphMask > 0.003) {
                    float3 digitCol = inkLin;

                    if (artId > 0.5) {
                        // Exact 3D glass bevel normal from smooth Euclidean SDF (`tClock.g`)
                        float stepPx = lerp(1.5, 0.95, isDatePx);
                        float2 cStep = stepPx / max(uResTime.xy, float2(640.0, 360.0));
                        float sL = tClock.SampleLevel(sLinear, saturate(clockUv - float2(cStep.x, 0.0)), 0.0).g;
                        float sR = tClock.SampleLevel(sLinear, saturate(clockUv + float2(cStep.x, 0.0)), 0.0).g;
                        float sU = tClock.SampleLevel(sLinear, saturate(clockUv - float2(0.0, cStep.y)), 0.0).g;
                        float sD = tClock.SampleLevel(sLinear, saturate(clockUv + float2(0.0, cStep.y)), 0.0).g;
                        float domeGain = lerp(3.4, 0.72, smoothstep(0.06, 0.72, sdf)) * lerp(1.0, 0.85, isDatePx);
                        float3 bevelN = normalize(float3((sL - sR) * domeGain, (sU - sD) * domeGain, 0.40));

                        // Synchronized cursor key & rim lighting matching the 3D scene relight angle
                        float3 keyL = normalize(float3(cur.x * 1.15 - 0.32, -cur.y * 0.95 - 0.52, 0.92));
                        float3 rimL = normalize(float3(-cur.x * 0.85 + 0.42, cur.y * 0.65 + 0.48, 0.58));
                        float3 halfKey = normalize(keyL + float3(0.0, 0.0, 1.0));
                        float3 halfRim = normalize(rimL + float3(0.0, 0.0, 1.0));
                        float specKey = pow(saturate(dot(bevelN, halfKey)), 30.0);
                        float specRim = pow(saturate(dot(bevelN, halfRim)), 14.0);
                        float ndlBevel = saturate(dot(bevelN, keyL));

                        // True rounded glass rim geometry: crisp outer bevel highlight + inner wall depth
                        float rimBand = (1.0 - smoothstep(0.08, 0.42, sdf));
                        float fresnel = pow(1.0 - saturate(bevelN.z), 2.15) * (0.28 + 0.72 * rimBand);
                        float innerGlassWall = smoothstep(0.05, 0.16, sdf) * (1.0 - smoothstep(0.18, 0.34, sdf));
                        float brightSky = smoothstep(0.54, 0.86, bgLum);
                        float darkSpace = 1.0 - smoothstep(0.04, 0.24, bgLum);

                        // Photo-seeded local coordinates centered on the clock box
                        float seed = uClockPal0.w;
                        float seedAng = frac(seed * 0.0173) * 6.2831853;
                        float ca = cos(seedAng);
                        float sa = sin(seedAng);
                        float2 clkCen = float2(uClockPal2.w, uClockPal3.w);
                        float2 rel = (clockUv - clkCen) * float2(aspect, 1.0);
                        float2 gUv = float2(rel.x * ca - rel.y * sa, rel.x * sa + rel.y * ca);
                        float2 seedOff = float2(frac(seed * 0.137) * 19.0, frac(seed * 0.293) * 19.0);

                        // Linearized 4 extracted photo pigments
                        float3 pal0 = pow(max(uClockPal0.rgb, 0.002), 2.2);
                        float3 pal1 = pow(max(uClockPal1.rgb, 0.002), 2.2);
                        float3 pal2 = pow(max(uClockPal2.rgb, 0.002), 2.2);
                        float3 pal3 = pow(max(uClockPal3.rgb, 0.002), 2.2);

                        // Subtle living organic motion inside the glass art
                        float liveMot = isFxOff ? 0.35 : (0.35 + 0.65 * motStr);
                        float tArt = t * 0.11 * liveMot;
                        float2 refractUv = clamp(baseUv + bevelN.xy * 0.022 + cur * 0.006, float2(0.003, 0.003), float2(0.997, 0.997));
                        float3 bgRefract = pow(max(tPhoto.SampleLevel(sLinear, refractUv, 0.0).rgb, 0.0), 2.2);

                        if (artId < 1.5) {
                            // ------------------------------------------------------------
                            // ART 1: LIQUID MARBLE (Concept A — Swirled Pigment Blown Glass)
                            // Tight multi-band fluid pigment marbling inside crystal-clear
                            // beveled glass walls (white specular strictly on outer curve!)
                            // ------------------------------------------------------------
                            float2 mp = gUv * 12.5 + seedOff + bevelN.xy * 0.42 + cur * 0.22;
                            float2 q = float2(
                                fbm(mp + float2(tArt * 0.65, -tArt * 0.42)),
                                fbm(mp + float2(5.2, 1.3) + float2(-tArt * 0.48, tArt * 0.55))
                            );
                            float2 r = float2(
                                fbm(mp + 4.0 * q + float2(1.7, 9.2) + cur * 0.28),
                                fbm(mp + 4.0 * q + float2(8.3, 2.8) - tArt * 0.30)
                            );
                            float sw = fbm(mp + 3.2 * r);
                            float phaseM = gUv.x * 24.0 + gUv.y * 16.0 + r.x * 11.5 + sw * 7.2;
                            float strata = sin(phaseM) * 0.5 + 0.5;
                            float fineVein = pow(saturate(sin(phaseM * 2.1 + r.y * 5.0) * 0.5 + 0.5), 2.2);
                            float coolBand = smoothstep(0.46, 0.86, r.y);

                            // Rich 4-pigment Murano glass swirl (rust -> cream -> slate blue -> deep umber)
                            float3 mCol = lerp(pal3, pal0, smoothstep(0.10, 0.58, strata));
                            mCol = lerp(mCol, pal2, smoothstep(0.60, 0.94, strata) * 0.82);
                            mCol = lerp(mCol, pal1, coolBand * (0.55 + 0.38 * fineVein));
                            mCol = lerp(mCol, pal0 * 1.15, fineVein * (1.0 - coolBand) * 0.48);
                            // Keep dark bands rich & legible on black space without washing to silver
                            mCol = max(mCol, pal3 * (0.45 + 0.35 * darkSpace));
                            mCol *= lerp(1.0, 0.84, brightSky * 0.50);

                            // Confine transparent blown-glass specular strictly to outer curved bevel!
                            float bevelCurve = 1.0 - smoothstep(0.04, 0.36, sdf);
                            float glassSpecTight = pow(saturate(dot(bevelN, halfKey)), 56.0) * bevelCurve;
                            float glassSpecRim   = pow(saturate(dot(bevelN, halfRim)), 28.0) * bevelCurve;
                            float glassFresnel   = pow(1.0 - saturate(bevelN.z), 2.6) * bevelCurve;

                            float3 glassShell = lerp(mCol, lerp(bgRefract, pal2, 0.38), glassFresnel * 0.42);
                            // Dark optical inner refraction line right inside the clear glass wall
                            glassShell *= (1.0 - innerGlassWall * (0.42 + 0.14 * brightSky));
                            glassShell *= (0.86 + 0.24 * ndlBevel);
                            float3 specTint = lerp(float3(1.0, 0.98, 0.95), pal2, 0.25);
                            glassShell += specTint * (glassSpecTight * 1.25 + glassSpecRim * 0.55 + glassFresnel * (0.72 - 0.25 * brightSky));
                            float borderEdge = (1.0 - smoothstep(0.0, 0.11, sdf));
                            glassShell = lerp(glassShell, lerp(specTint * 0.94, pal3 * 0.25, brightSky), borderEdge * 0.62);
                            digitCol = glassShell;
                        } else if (artId < 2.5) {
                            // ------------------------------------------------------------
                            // ART 2: FLUTED PRISM GLASS (Concept B — Architectural Ribbed Crystal)
                            // ------------------------------------------------------------
                            float fluteFreq = lerp(148.0, 182.0, frac(seed * 0.071));
                            float flutePh = frac(clockUv.x * fluteFreq + frac(seed * 0.31));
                            float fluteNx = (flutePh - 0.5) * 2.0;
                            float fluteNz = sqrt(max(0.06, 1.0 - fluteNx * fluteNx));
                            float3 fluteN = normalize(float3(fluteNx * 0.78 + bevelN.x * 0.45, bevelN.y * 0.55, fluteNz * 0.75 + 0.25));

                            // Optical cylindrical flute refraction + subtle prism RGB dispersion of live photo
                            float2 fOff = float2(fluteNx * 0.016 + bevelN.x * 0.024 + cur.x * 0.010, bevelN.y * 0.018 + sin(clockUv.x * 18.0 + tArt) * 0.004);
                            float2 disp = float2(0.0034 * fluteNx, 0.0008);
                            float rR = pow(max(tPhoto.SampleLevel(sLinear, clamp(baseUv + fOff + disp, 0.003, 0.997), 0.0).r, 0.0), 2.2);
                            float rG = pow(max(tPhoto.SampleLevel(sLinear, clamp(baseUv + fOff,        0.003, 0.997), 0.0).g, 0.0), 2.2);
                            float rB = pow(max(tPhoto.SampleLevel(sLinear, clamp(baseUv + fOff - disp, 0.003, 0.997), 0.0).b, 0.0), 2.2);
                            float3 fluteRef = float3(rR, rG, rB);

                            // Infuse warm/cool extracted photo pigments so fluted glass stays rich even over busy/empty sky
                            float ribShade = 0.74 + 0.40 * saturate(dot(fluteN, keyL));
                            float ribSpec  = pow(saturate(dot(fluteN, halfKey)), 24.0);
                            float ribGroove = smoothstep(0.74, 1.0, abs(fluteNx));
                            float3 tintPal = lerp(pal0, pal2, 0.52 + 0.32 * sin(gUv.y * 5.0 + seed));
                            float3 glassBody = lerp(fluteRef, tintPal, lerp(0.36, 0.58, darkSpace)) * ribShade;
                            glassBody *= (1.0 - ribGroove * lerp(0.34, 0.54, brightSky));
                            glassBody += lerp(float3(1.0, 0.97, 0.92), pal2, 0.42) * (ribSpec * 0.55 + specKey * 0.85 + fresnel * 0.58);

                            // Crisp double-beveled crystal rim with contrast lock over bright sunset skies
                            float outerRim = 1.0 - smoothstep(0.0, 0.14, sdf);
                            float3 rimCol = lerp(lerp(pal2, float3(1.0, 0.99, 0.96), 0.58), pal3 * 0.36 + pal0 * 0.25, brightSky * 0.75);
                            glassBody = lerp(glassBody, rimCol, outerRim * 0.76);
                            glassBody *= (1.0 - innerGlassWall * (0.24 + 0.22 * brightSky));
                            digitCol = glassBody;
                        } else if (artId < 3.5) {
                            // ------------------------------------------------------------
                            // ART 3: SMOKED LIQUID CHROME (Pure Monochrome Brushed Metal Bevel)
                            // ------------------------------------------------------------
                            float brush = sin(gUv.y * 135.0 + fbm(gUv * 7.5 + seedOff) * 3.2) * 0.5 + 0.5;
                            float envY = saturate(0.52 + bevelN.y * 0.48 + bevelN.x * 0.26 + cur.x * 0.22 - cur.y * 0.18 + (brush - 0.5) * 0.09);
                            // Classic liquid-mercury chrome horizon S-curve (obsidian -> smoked steel -> bright silver)
                            float chromeCurve = smoothstep(0.10, 0.44, envY) * 0.45 + smoothstep(0.50, 0.74, envY) * 0.55;
                            float darkBand = exp(-pow((envY - 0.47) * 9.0, 2.0));
                            float envLum = dot(bgRefract, float3(0.2126, 0.7152, 0.0722));
                            float3 chCol = lerp(pal3, pal1, chromeCurve);
                            chCol = lerp(chCol, pal0, smoothstep(0.68, 0.95, envY) * 0.82);
                            chCol *= (1.0 - darkBand * 0.48);
                            chCol = lerp(chCol, pal0 * (0.35 + envLum * 0.65), 0.18);
                            chCol *= (0.78 + 0.34 * ndlBevel);
                            chCol += pal0 * (specKey * 1.25 + specRim * 0.55 + fresnel * 0.65);
                            // Crisp bright metallic hairline rim on dark space, dark graphite rim on white skies
                            float hairRim = 1.0 - smoothstep(0.0, 0.13, sdf);
                            chCol = lerp(chCol, lerp(pal0 * 0.95, pal3 * 0.35, brightSky), hairRim * 0.65);
                            digitCol = chCol;
                        } else if (artId < 4.5) {
                            // ------------------------------------------------------------
                            // ART 4: FACETED CRYSTAL SHARDS (Cut-Diamond Voronoi Prism Fire)
                            // Fine jewel-cut crystal facets with true perpendicular Voronoi
                            // bevel ridges, tilted internal refraction & prismatic sparkle
                            // ------------------------------------------------------------
                            float2 vp = gUv * float2(32.0, 26.0) + seedOff * 0.5;
                            float2 vi = floor(vp);
                            float2 vf = frac(vp);
                            float f1 = 8.0;
                            float f2 = 8.0;
                            float2 bestCell = float2(0.0, 0.0);
                            float2 bestPt = float2(0.0, 0.0);
                            [unroll]
                            for (int cy_v = -1; cy_v <= 1; cy_v++) {
                                [unroll]
                                for (int cx_v = -1; cx_v <= 1; cx_v++) {
                                    float2 nb = float2((float)cx_v, (float)cy_v);
                                    float2 cid = vi + nb;
                                    float2 pt = nb + 0.14 + 0.72 * hash22(cid + seed * 0.07) - vf;
                                    float dist = dot(pt, pt);
                                    if (dist < f1) {
                                        f2 = f1;
                                        f1 = dist;
                                        bestCell = cid;
                                        bestPt = pt;
                                    } else if (dist < f2) {
                                        f2 = dist;
                                    }
                                }
                            }
                            float ch = hash12(bestCell + 13.7);
                            float2 tilt = (hash22(bestCell + 29.3) - 0.5) * 1.45;
                            float3 facetN = normalize(float3(tilt + bevelN.xy * 0.65, 0.68));
                            float2 cOff = tilt * 0.022 + bevelN.xy * 0.018 + cur * 0.008;
                            float2 cDisp = float2(0.0032 * tilt.x, 0.0018 * tilt.y);
                            float cR = pow(max(tPhoto.SampleLevel(sLinear, clamp(baseUv + cOff + cDisp, 0.003, 0.997), 0.0).r, 0.0), 2.2);
                            float cG = pow(max(tPhoto.SampleLevel(sLinear, clamp(baseUv + cOff,        0.003, 0.997), 0.0).g, 0.0), 2.2);
                            float cB = pow(max(tPhoto.SampleLevel(sLinear, clamp(baseUv + cOff - cDisp, 0.003, 0.997), 0.0).b, 0.0), 2.2);
                            float3 sampleC = float3(cR, cG, cB);

                            // Harmonious gemstone interior (gradient per facet, zero flat camo blocks)
                            float planeSlope = saturate(0.5 + dot(bestPt, tilt) * 0.65);
                            float3 gemBase = lerp(pal3 * 0.55 + pal0 * 0.55, pal0, 0.35 + 0.65 * planeSlope);
                            gemBase = lerp(gemBase, pal1, smoothstep(0.35, 0.95, ch) * 0.52);
                            gemBase = lerp(gemBase, pal2, smoothstep(0.68, 0.98, planeSlope * 0.6 + ch * 0.4) * 0.58);
                            float3 crCol = lerp(sampleC, gemBase, lerp(0.58, 0.84, darkSpace));

                            // True perpendicular Voronoi edge distance -> razor diamond facet ridges!
                            float edgeDist = sqrt(max(f2, 1e-5)) - sqrt(max(f1, 1e-5));
                            float facetRidge = exp(-edgeDist * 18.0);
                            float facetVal   = saturate(dot(facetN, keyL));
                            float facetSpec  = pow(saturate(dot(facetN, halfKey)), 32.0);
                            float facetRimS  = pow(saturate(dot(facetN, halfRim)), 18.0);
                            float phI = ch * 6.28 + edgeDist * 8.0 + cur.x * 4.5 - cur.y * 2.8 + tArt * 2.0;
                            float3 irid = float3(0.84 + 0.16 * sin(phI), 0.88 + 0.12 * sin(phI + 2.1), 1.0);

                            crCol *= (0.58 + 0.64 * facetVal);
                            crCol *= (1.0 - innerGlassWall * (0.34 + 0.14 * brightSky));
                            crCol += irid * (facetSpec * 1.15 + facetRimS * 0.42 + facetRidge * 0.46);
                            float bevelCurveC = 1.0 - smoothstep(0.04, 0.34, sdf);
                            crCol += lerp(float3(1.0, 0.98, 0.96), pal2, 0.35) * (specKey * 0.85 * bevelCurveC + fresnel * 0.58);
                            float outerRim = 1.0 - smoothstep(0.0, 0.11, sdf);
                            crCol = lerp(crCol, lerp(pal2 * 0.96, pal3 * 0.32, brightSky), outerRim * 0.68);
                            digitCol = crCol;
                        } else if (artId < 5.5) {
                            // ------------------------------------------------------------
                            // ART 5: WET-GLASS NEON REFRACTION (Frosted Rain Glass + Vivid Neon Rim)
                            // ------------------------------------------------------------
                            float2 blurStep = float2(0.008 / aspect, 0.008);
                            float3 frost = (
                                pow(max(tPhoto.SampleLevel(sLinear, clamp(refractUv + float2( blurStep.x,  blurStep.y), 0.003, 0.997), 0.0).rgb, 0.0), 2.2) +
                                pow(max(tPhoto.SampleLevel(sLinear, clamp(refractUv + float2(-blurStep.x,  blurStep.y), 0.003, 0.997), 0.0).rgb, 0.0), 2.2) +
                                pow(max(tPhoto.SampleLevel(sLinear, clamp(refractUv + float2( blurStep.x, -blurStep.y), 0.003, 0.997), 0.0).rgb, 0.0), 2.2) +
                                pow(max(tPhoto.SampleLevel(sLinear, clamp(refractUv + float2(-blurStep.x, -blurStep.y), 0.003, 0.997), 0.0).rgb, 0.0), 2.2)
                            ) * 0.25;
                            // Rain condensation droplets gliding down the glowing frosted glass
                            float2 dropGrid = float2(clockUv.x * aspect * 46.0, clockUv.y * 28.0 - tArt * 3.8);
                            float2 dId = floor(dropGrid);
                            float2 dF = frac(dropGrid) - 0.5;
                            float dh = hash12(dId + seed * 0.19);
                            float dropGlint = (dh > 0.72) ? exp(-dot(dF * float2(2.2, 0.9), dF * float2(2.2, 0.9)) * 22.0) : 0.0;
                            float gradT = saturate(0.5 + gUv.x * 2.8 + sin(t * 0.7 + gUv.y * 5.0) * 0.22);
                            float3 neonRimCol = lerp(pal0, pal1, gradT);
                            float pulseN = 0.90 + 0.10 * sin(t * 2.1 + gUv.x * 6.0) + audio * 0.35;
                            // Frosted glass body backed by rich dark tint + vivid neon internal glow so digits pop over rain!
                            float3 nCol = lerp(pal3 * 0.45 + frost * 0.42, neonRimCol * 0.85, 0.42 + fresnel * 0.42);
                            float tubeRim = (1.0 - smoothstep(0.0, 0.28, sdf));
                            float innerCore = smoothstep(0.0, 0.14, sdf) * (1.0 - smoothstep(0.14, 0.32, sdf));
                            nCol += neonRimCol * (tubeRim * 1.25 * pulseN + innerCore * 0.45 + dropGlint * 0.35);
                            nCol += lerp(float3(1.0, 0.98, 0.96), pal2, 0.4) * (specKey * 0.85 * rimBand + dropGlint * 0.48 + (1.0 - smoothstep(0.0, 0.09, sdf)) * 0.65);
                            digitCol = nCol;
                        } else {
                            // ------------------------------------------------------------
                            // ART 6: WATERCOLOR CAUSTIC WASH (Rich Pigment Wash + Liquid Caustics)
                            // ------------------------------------------------------------
                            float2 wp = gUv * 8.2 + seedOff;
                            float w1 = fbm(wp + float2(tArt * 0.5, -tArt * 0.3));
                            float w2 = fbm(wp * 2.1 + float2(-tArt * 0.4, tArt * 0.6) + w1 * 1.6);
                            float3 wash = lerp(pal1, pal0, smoothstep(0.18, 0.82, w1));
                            wash = lerp(wash, pal2, smoothstep(0.48, 0.90, w2) * 0.58);
                            // Authentic watercolor pigment edge pooling (rich saturated color ring along stroke edge)
                            float pool = pow(1.0 - sdf, 1.45);
                            wash = lerp(wash, lerp(pal0, pal3, 0.38), pool * 0.52);
                            // Crisp live underwater caustic light ribbons gliding across the sculpted glass
                            float2 cp = gUv * 15.0 + float2(tArt * 1.4, -tArt * 1.0) + cur * 0.25;
                            float cWave = abs(sin(cp.x + sin(cp.y * 1.35 + tArt * 1.6)) + cos(cp.y - cos(cp.x * 1.25 - tArt * 1.3)));
                            float caustic = pow(saturate(1.0 - cWave * 0.52), 5.0);
                            wash = lerp(wash, bgRefract * 0.35 + wash * 0.65, 0.24);
                            wash *= (0.84 + 0.26 * ndlBevel);
                            wash += lerp(pal2, float3(1.0, 0.98, 0.94), 0.52) * (caustic * 0.85 + specKey * 0.85 * rimBand + fresnel * 0.52);
                            float outerRim = 1.0 - smoothstep(0.0, 0.12, sdf);
                            wash = lerp(wash, lerp(pal2 * 0.95, pal3 * 0.32, brightSky), outerRim * 0.56);
                            digitCol = wash;
                        }
                    }

                    // Preserve razor readability on smaller Date letters while keeping full 3D Living Art
                    if (isDatePx > 0.5 && artId > 0.5) {
                        digitCol = lerp(digitCol, inkLin, 0.12);
                    }
                    // Apply real 3D cast foreground shadow onto the sculpted clock & date glyphs
                    digitCol *= (1.0 - castSh * 0.42);
                    col = lerp(col, digitCol, glyphMask * vis);
                }
            }
        }
    }
"#;

const HLSL_SPATIAL_TRANSITIONS: &str = r#"
    // ------------------------------------------------------------------------
    // DEPTH SPATIAL PHOTO TRANSITION ENGINE (Free for all Spatial Photo 3D users; 0 idle cost)
    //   Style 1: Subject Sketch (2-Beat Ink Draw -> Palette Diagonal Slash -> 4-Shard Diamond Split + 3D Pop)
    //   Style 2: Ink Wash (Organic Sumi-e Watercolor Bleed with Photo-Color DNA Pigments)
    //   Style 3: Prism Shatter (Refractive Voronoi Glass Shards with RGB Dispersion behind Subject)
    //   Style 4: Katana Slice (Luminous Angled Blade Cuts Shearing Open Alternating Panels)
    //   Style 5: Liquid Ripple (Expanding Glass Shockwave & Curl Refraction)
    //   Style 6: Depth Emerge (3D Foreground Forward Glide -> Radial Background Sweep)
    //   Style 7: Soft Fade (Calm Depth-Ordered Editorial Crossfade)
    // ------------------------------------------------------------------------
    if (uTransA.x < 0.999) {
        float tt = saturate(uTransA.x);
        float transStyle = uTransA.y;
        float fgThresh   = uTransA.z;
        float hasSubj    = uTransA.w;
        float prevAsp    = max(uTransB.y, 0.1);
        float tSeed      = uTransB.x;

        // Photo-Color DNA tinting pulled directly from the incoming photo's extracted palette
        float3 pHero  = pow(max(uClockPal0.rgb, 0.0), 2.2);
        float3 pAlt   = pow(max(uClockPal1.rgb, 0.0), 2.2);
        float3 pHi    = pow(max(uClockPal2.rgb, 0.0), 2.2);
        float3 inkWht = lerp(float3(0.96, 0.98, 1.00), saturate(pHi * 0.45 + 0.65), 0.18);
        float3 fxAcc  = lerp(float3(0.95, 0.97, 1.00), saturate(pHero * 1.18 + 0.16), 0.65);

        float2 cp = (uv - 0.5) * float2(aspect, 1.0);
        float2 prevBaseUv = coverUvForAspect(uv, zoom, prevAsp);
        float3 prevCol = pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(prevBaseUv, 0.002, 0.998), 0.0).rgb, 0.0), 2.2);

        // Edge-tightened anti-halo foreground depth mask (native 1080p RGB-guided `tDepthHi.g`)
        float fgD = (uClickInfo.w > 0.5)
            ? tDepthHi.SampleLevel(sLinear, clamp(sampUv, 0.002, 0.998), 0.0).g
            : mask.a;
        float fgMask = smoothstep(fgThresh - 0.015, fgThresh + 0.015, fgD);

        if (transStyle < 1.5) {
            // ----------------------------------------------------------------
            // STYLE 1: SUBJECT SKETCH (Upgraded 2-Beat Ink + Accent Slash + 4-Shard Split + 3D Pop)
            // ----------------------------------------------------------------
            float sOutline = smoothstep(0.00, 0.16, tt); // Beat 1: Outer contour silhouette snaps in
            float sInk     = smoothstep(0.08, 0.34, tt); // Beat 2: Interior ink strokes trace across subject
            float sFill    = smoothstep(0.28, 0.62, tt); // Beat 3: Palette-accented diagonal ribbons paint 4K color
            float sShard   = smoothstep(0.54, 0.95, tt); // Beat 4: True 4-shard diamond split behind subject

            // Subtle 3D spring pop on foreground subject right as color hits & 4 shards part behind it!
            float popCurve = sin(smoothstep(0.32, 0.92, tt) * 3.14159265) * 0.016;
            float fgScale  = (hasSubj > 0.5) ? (lerp(0.980, 1.0, smoothstep(0.06, 0.42, tt)) + popCurve) : 1.0;
            float2 fgSampUv = clamp((sampUv - 0.5) / fgScale + 0.5, 0.002, 0.998);
            float fgPopD = (uClickInfo.w > 0.5)
                ? tDepthHi.SampleLevel(sLinear, fgSampUv, 0.0).g
                : tMask.SampleLevel(sLinear, fgSampUv, 0.0).a;
            float fgPopMask = smoothstep(fgThresh - 0.015, fgThresh + 0.015, fgPopD);
            float3 fgLiveCol = (hasSubj > 0.5 && abs(fgScale - 1.0) > 1e-4)
                ? pow(max(tPhoto.SampleLevel(sLinear, fgSampUv, 0.0).rgb, 0.0), 2.2)
                : col;

            // Razor-crisp 3x3 Sobel luminance+chroma ink line-art on native 4K `tPhoto`
            float2 ePx = 1.20 / max(uTexDims.xy, float2(640.0, 360.0));
            float3 cNW = tPhoto.SampleLevel(sLinear, clamp(fgSampUv + float2(-ePx.x, -ePx.y), 0.002, 0.998), 0.0).rgb;
            float3 cN  = tPhoto.SampleLevel(sLinear, clamp(fgSampUv + float2(   0.0, -ePx.y), 0.002, 0.998), 0.0).rgb;
            float3 cNE = tPhoto.SampleLevel(sLinear, clamp(fgSampUv + float2( ePx.x, -ePx.y), 0.002, 0.998), 0.0).rgb;
            float3 cW  = tPhoto.SampleLevel(sLinear, clamp(fgSampUv + float2(-ePx.x,    0.0), 0.002, 0.998), 0.0).rgb;
            float3 cE  = tPhoto.SampleLevel(sLinear, clamp(fgSampUv + float2( ePx.x,    0.0), 0.002, 0.998), 0.0).rgb;
            float3 cSW = tPhoto.SampleLevel(sLinear, clamp(fgSampUv + float2(-ePx.x,  ePx.y), 0.002, 0.998), 0.0).rgb;
            float3 cS  = tPhoto.SampleLevel(sLinear, clamp(fgSampUv + float2(   0.0,  ePx.y), 0.002, 0.998), 0.0).rgb;
            float3 cSE = tPhoto.SampleLevel(sLinear, clamp(fgSampUv + float2( ePx.x,  ePx.y), 0.002, 0.998), 0.0).rgb;
            float3 gxC = (cNE + 2.0 * cE + cSE) - (cNW + 2.0 * cW + cSW);
            float3 gyC = (cSW + 2.0 * cS + cSE) - (cNW + 2.0 * cN + cNE);
            float edgeMag = sqrt(dot(gxC, gxC) + dot(gyC, gyC)) * 0.62;
            float inkLine = smoothstep(0.10, 0.31, edgeMag);

            // Progressive 2-beat stroke trace: outer ink fills cleanly from top-center outward
            float strokeOrder = saturate(length((uv - float2(0.5, 0.36)) * float2(0.85, 1.0)) * 0.95 + (1.0 - edgeMag) * 0.25);
            float inkTrace    = smoothstep(strokeOrder - 0.14, strokeOrder + 0.02, sInk * 1.32 - 0.12);
            float3 sketchLin  = lerp(float3(0.003, 0.004, 0.007), inkWht, saturate(inkLine * 1.18 * inkTrace));

            // Bold ~38 deg staggered sakuga diagonal color-fill ribbons + 1-frame palette accent flash
            float diagAxis  = uv.x * 0.78 + (1.0 - uv.y) * 0.62;
            float perpAxis  = uv.y * 0.78 + uv.x * 0.62;
            float bandId    = floor(perpAxis * 6.5);
            float bandJit   = (hash12(float2(bandId, tSeed * 0.13 + 7.1)) - 0.5) * 0.24;
            float fillPos   = sFill * 1.88 - 0.22 + bandJit;
            float diagFill  = smoothstep(diagAxis - 0.005, diagAxis + 0.005, fillPos);
            float slashBand = smoothstep(diagAxis - 0.042, diagAxis - 0.005, fillPos)
                            * (1.0 - smoothstep(diagAxis - 0.005, diagAxis + 0.012, fillPos))
                            * smoothstep(0.0, 0.10, sFill) * (1.0 - smoothstep(0.86, 1.0, sFill));
            float slashCore = exp(-pow((diagAxis - fillPos) * 280.0, 2.0))
                            * smoothstep(0.0, 0.10, sFill) * (1.0 - smoothstep(0.86, 1.0, sFill));

            // TRUE 4-SHARD DIAMOND SPLIT (Zero boxy outer rectangle — 4 triangular shards slide off all 4 edges!)
            float eShard = sShard * sShard * (3.0 - 2.0 * sShard);
            float dSlide = eShard * (aspect * 0.55 + 0.08);
            float sdfR = ( cp.x - dSlide) - abs(cp.y);
            float sdfL = (-cp.x - dSlide) - abs(cp.y);
            float sdfB = ( cp.y - dSlide) - abs(cp.x);
            float sdfT = (-cp.y - dSlide) - abs(cp.x);

            float bestSdf = sdfR;
            float2 shardShift = float2(-dSlide / aspect, 0.0);
            if (sdfL > bestSdf) { bestSdf = sdfL; shardShift = float2( dSlide / aspect, 0.0); }
            if (sdfB > bestSdf) { bestSdf = sdfB; shardShift = float2(0.0, -dSlide); }
            if (sdfT > bestSdf) { bestSdf = sdfT; shardShift = float2(0.0,  dSlide); }

            float shardMask = smoothstep(-0.0025, 0.0025, bestSdf);
            float2 shardPrevUv = coverUvForAspect(clamp(uv + shardShift, 0.001, 0.999), zoom, prevAsp);
            float3 shardPrevCol = pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(shardPrevUv, 0.002, 0.998), 0.0).rgb, 0.0), 2.2);
            float shardVis = smoothstep(0.01, 0.10, sShard) * (1.0 - smoothstep(0.88, 1.0, sShard));
            float shardRim = exp(-pow(bestSdf * 380.0, 2.0)) * shardVis;
            float dropSh   = exp(-max(-bestSdf, 0.0) * 32.0) * (1.0 - shardMask) * shardVis * 0.34;
            float3 bgLayer = lerp(col * (1.0 - dropSh), shardPrevCol * lerp(1.0, 0.92, eShard * 0.45), shardMask);
            bgLayer += lerp(inkWht, fxAcc, 0.35) * (shardRim * 0.54);

            if (hasSubj > 0.5) {
                // Razor-crisp 1.5px white silhouette contour around the foreground subject
                float2 rStep = 1.5 / max(uResTime.xy, float2(640.0, 360.0));
                float dR = (uClickInfo.w > 0.5) ? tDepthHi.SampleLevel(sLinear, clamp(fgSampUv + float2( rStep.x, 0.0), 0.002, 0.998), 0.0).g : tMask.SampleLevel(sLinear, clamp(fgSampUv + float2( rStep.x, 0.0), 0.002, 0.998), 0.0).a;
                float dL = (uClickInfo.w > 0.5) ? tDepthHi.SampleLevel(sLinear, clamp(fgSampUv - float2( rStep.x, 0.0), 0.002, 0.998), 0.0).g : tMask.SampleLevel(sLinear, clamp(fgSampUv - float2( rStep.x, 0.0), 0.002, 0.998), 0.0).a;
                float dD = (uClickInfo.w > 0.5) ? tDepthHi.SampleLevel(sLinear, clamp(fgSampUv + float2(0.0,  rStep.y), 0.002, 0.998), 0.0).g : tMask.SampleLevel(sLinear, clamp(fgSampUv + float2(0.0,  rStep.y), 0.002, 0.998), 0.0).a;
                float dU = (uClickInfo.w > 0.5) ? tDepthHi.SampleLevel(sLinear, clamp(fgSampUv - float2(0.0,  rStep.y), 0.002, 0.998), 0.0).g : tMask.SampleLevel(sLinear, clamp(fgSampUv - float2(0.0,  rStep.y), 0.002, 0.998), 0.0).a;
                float mR = smoothstep(fgThresh - 0.015, fgThresh + 0.015, dR);
                float mL = smoothstep(fgThresh - 0.015, fgThresh + 0.015, dL);
                float mD = smoothstep(fgThresh - 0.015, fgThresh + 0.015, dD);
                float mU = smoothstep(fgThresh - 0.015, fgThresh + 0.015, dU);
                float rimOutline = smoothstep(0.30, 0.88, (abs(mR - mL) + abs(mD - mU)) * 1.40);

                // Beat 1 snaps the crisp contour in; Beat 2 fills obsidian interior + white ink strokes
                float bodyAppear = smoothstep(0.05, 0.24, tt);
                float3 duotoneFlash = lerp(fgLiveCol, fxAcc * 0.92, slashBand * 0.65);
                float3 fgBody = lerp(sketchLin, duotoneFlash, diagFill) + inkWht * (slashCore * 0.52);
                float rimFade = (1.0 - smoothstep(0.84, 0.99, tt));
                float3 outCol = lerp(bgLayer, fgBody, fgPopMask * bodyAppear);
                outCol += lerp(inkWht, fxAcc, 0.20) * (rimOutline * 0.90 * sOutline * rimFade);
                col = outCol;
            } else {
                // Flat/abstract wallpaper fallback: 2-beat diagonal ink wave -> palette diagonal fill -> 4-shard split
                float wavePos = sInk * 1.88 - 0.22;
                float inkReveal = smoothstep(diagAxis - 0.020, diagAxis + 0.020, wavePos);
                float3 inkStage = lerp(prevCol, sketchLin, inkReveal);
                float3 fillStage = lerp(inkStage, lerp(col, fxAcc * 0.9, slashBand * 0.55), diagFill) + inkWht * (slashCore * 0.50);
                col = lerp(fillStage, bgLayer, smoothstep(0.50, 0.72, tt));
            }
        } else if (transStyle < 2.5) {
            // ----------------------------------------------------------------
            // STYLE 2: INK WASH (Authentic Sumi-e Ink Edge + Crisp Watercolor Bloom)
            // ----------------------------------------------------------------
            float2 seedOff = float2(tSeed * 0.071, tSeed * 0.053);
            float wCoarse = fbm(uv * float2(aspect * 3.6, 3.6) + seedOff);
            float wFine   = fbm(uv * float2(aspect * 9.8, 9.8) - seedOff * 1.3 + wCoarse * 1.5);
            float radNorm = saturate(length(cp) / max(length(float2(aspect * 0.5, 0.5)), 0.5));
            float origin  = (hasSubj > 0.5) ? (fgD * 0.28 + (1.0 - radNorm) * 0.18) : ((1.0 - radNorm) * 0.44);
            float field   = (1.0 - origin) * 0.50 + wCoarse * 0.34 + wFine * 0.22;

            float eW = smoothstep(0.0, 0.96, tt);
            float washPos  = lerp(-0.14, 1.22, eW);
            float reveal   = smoothstep(field - 0.036, field + 0.008, washPos);
            float edgeFade = smoothstep(0.02, 0.14, tt) * (1.0 - smoothstep(0.84, 1.0, tt));
            // Tight rich watercolor pigment pooling right at the soaking ink boundary (zero dusty grey fog!)
            float inkRing  = exp(-pow((field - washPos) * 38.0, 2.0)) * edgeFade;
            float pigRing  = exp(-pow((field - (washPos - 0.024)) * 34.0, 2.0)) * edgeFade;

            float3 deepInk = lerp(float3(0.006, 0.008, 0.014), pHero * 0.38, 0.35);
            float3 richPig = saturate(pHero * 1.15 + pAlt * 0.35) * 0.72;
            float3 blended = lerp(prevCol, col, reveal);
            blended = lerp(blended, richPig, pigRing * 0.46);
            blended = lerp(blended, deepInk, inkRing * 0.72);
            col = blended;
        } else if (transStyle < 3.5) {
            // ----------------------------------------------------------------
            // STYLE 3: PRISM SHATTER (Refractive Voronoi Glass Shards behind Subject)
            // ----------------------------------------------------------------
            float2 vUv = uv * float2(aspect * 4.2, 4.2) + float2(tSeed * 0.031, tSeed * 0.019);
            float2 vId = floor(vUv);
            float2 vFr = frac(vUv);
            float f1 = 8.0, f2 = 8.0;
            float2 bestCell = float2(0.0, 0.0);
            float2 bestCenter = float2(0.5, 0.5);
            [unroll]
            for (int oy = -1; oy <= 1; oy++) {
                [unroll]
                for (int ox = -1; ox <= 1; ox++) {
                    float2 nb = float2((float)ox, (float)oy);
                    float2 cid = vId + nb;
                    float2 pt = hash22(cid + 11.7) * 0.78 + 0.11;
                    float2 diff = nb + pt - vFr;
                    float d2 = dot(diff, diff);
                    if (d2 < f1) {
                        f2 = f1;
                        f1 = d2;
                        bestCell = cid;
                        bestCenter = (cid + pt) / float2(aspect * 4.2, 4.2);
                    } else if (d2 < f2) {
                        f2 = d2;
                    }
                }
            }
            float edgeDist = sqrt(max(f2, 1e-5)) - sqrt(max(f1, 1e-5));
            float ch = hash12(bestCell + 37.9);
            float2 outDir = normalize((bestCenter - float2(0.5, 0.5)) + (hash22(bestCell + 5.3) - 0.5) * 0.35 + 1e-4);
            float distC = saturate(length((bestCenter - float2(0.5, 0.5)) * float2(aspect, 1.0)) * 0.9);
            float delay = saturate(distC * 0.34 + ch * 0.34) * 0.52;
            float shardT = smoothstep(delay, delay + 0.48, tt);
            float eS = shardT * shardT * (3.0 - 2.0 * shardT);

            // Chromatic prism refraction & outward shard drift
            float2 sUv = coverUvForAspect(clamp(uv - outDir * (eS * 0.14), 0.001, 0.999), zoom, prevAsp);
            float2 disp = outDir * (0.008 * eS + 0.003 * smoothstep(0.0, 0.18, tt));
            float pR = pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(sUv + disp, 0.002, 0.998), 0.0).r, 0.0), 2.2);
            float pG = pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(sUv,        0.002, 0.998), 0.0).g, 0.0), 2.2);
            float pB = pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(sUv - disp, 0.002, 0.998), 0.0).b, 0.0), 2.2);
            float3 shardCol = float3(pR, pG, pB);

            float crackLine = exp(-edgeDist * 28.0) * smoothstep(0.02, 0.16, tt) * (1.0 - eS);
            float shardAlive = 1.0 - smoothstep(0.55, 0.96, eS);
            float phI = ch * 6.28 + edgeDist * 6.0 + tt * 5.0;
            float3 prismGlint = lerp(fxAcc, float3(0.82 + 0.18 * sin(phI), 0.88 + 0.12 * sin(phI + 2.1), 1.0), 0.55);
            float3 bgShatter = lerp(col, shardCol, shardAlive) + prismGlint * (crackLine * 0.78);

            if (hasSubj > 0.5) {
                float fgIn = smoothstep(0.10, 0.44, tt);
                col = lerp(bgShatter, col, fgMask * fgIn);
            } else {
                col = bgShatter;
            }
        } else if (transStyle < 4.5) {
            // ----------------------------------------------------------------
            // STYLE 4: KATANA SLICE (Luminous Angled Blade Cuts + Clean Diagonal Panel Shear)
            // ----------------------------------------------------------------
            // Rotate into crisp ~32 deg katana diagonal space
            float rx =  cp.x * 0.848 + cp.y * 0.530;
            float ry = -cp.x * 0.530 + cp.y * 0.848;
            float stripW = 0.27;
            float stripCoord = (ry + 2.0) / stripW;
            float stripIdx = floor(stripCoord);
            float stripFrac = frac(stripCoord);
            float stripDir = (frac(stripIdx * 0.5) < 0.25) ? 1.0 : -1.0;

            // Beat 1 (0.00..0.30): Razor-crisp katana flashes zip across every diagonal cut seam
            float seamDist = min(stripFrac, 1.0 - stripFrac) * stripW;
            float bladeSweep = smoothstep(0.0, 0.24, tt);
            float slashPos = lerp(-aspect * 0.78, aspect * 0.78, bladeSweep);
            float bladeTip = smoothstep(slashPos + 0.24, slashPos - 0.08, rx * stripDir);
            float bladeGlow = exp(-pow(seamDist * 260.0, 2.0)) * bladeTip * (1.0 - smoothstep(0.24, 0.56, tt));

            // Beat 2 (0.16..0.92): Alternating diagonal ribbons shear smoothly off opposite corners
            // (zero stray rectangular border lines — strictly clean diagonal katana edges!)
            float eShear = smoothstep(0.16, 0.92, tt);
            eShear = eShear * eShear * (3.0 - 2.0 * eShear);
            float2 shearVec = float2(0.848 / aspect, 0.530) * (stripDir * eShear * (aspect * 0.92 + 0.42));
            float2 shearedUv = uv - shearVec;
            float inRibbon = smoothstep(0.0, 0.0025, shearedUv.x) * smoothstep(1.0, 0.9975, shearedUv.x)
                           * smoothstep(0.0, 0.0025, shearedUv.y) * smoothstep(1.0, 0.9975, shearedUv.y);
            float2 prevShearUv = coverUvForAspect(saturate(shearedUv), zoom, prevAsp);
            float3 prevShearCol = pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(prevShearUv, 0.002, 0.998), 0.0).rgb, 0.0), 2.2);

            float diagSeamRim = exp(-pow(seamDist * 340.0, 2.0)) * inRibbon * smoothstep(0.04, 0.18, eShear) * (1.0 - smoothstep(0.82, 1.0, eShear));
            float3 shearedBg = lerp(col, prevShearCol * lerp(1.0, 0.90, eShear * 0.4), inRibbon);
            shearedBg += lerp(inkWht, fxAcc, 0.45) * (bladeGlow * 0.95 + diagSeamRim * 0.45);

            if (hasSubj > 0.5) {
                float fgStep = smoothstep(0.20, 0.52, tt);
                col = lerp(shearedBg, col, fgMask * fgStep);
            } else {
                col = shearedBg;
            }
        } else if (transStyle < 5.5) {
            // ----------------------------------------------------------------
            // STYLE 5: LIQUID RIPPLE (Crystal-Clear Glass Pond Shockwave & Refraction)
            // ----------------------------------------------------------------
            float eL = tt * tt * (3.0 - 2.0 * tt);
            float rDist = length(cp);
            float maxRad = length(float2(aspect * 0.5, 0.5)) + 0.22;
            float waveR  = eL * maxRad;
            float dWave  = rDist - waveR;
            float env    = exp(-abs(dWave) * 16.5) * smoothstep(0.0, 0.10, tt) * (1.0 - smoothstep(0.82, 1.0, tt));
            float2 rDir  = normalize(cp + 1e-4);
            float2 perp  = float2(-rDir.y, rDir.x);
            float waveVal = sin(dWave * 28.0 - tt * 6.0);
            float2 refrOff = (rDir * waveVal * 0.042 + perp * cos(dWave * 20.0) * 0.018) * env;

            // Subtle chromatic glass dispersion right along the liquid wave front
            float2 dispR = rDir * (0.0045 * env);
            float2 prevUvR = coverUvForAspect(clamp(uv + refrOff + dispR, 0.002, 0.998), zoom, prevAsp);
            float2 prevUvG = coverUvForAspect(clamp(uv + refrOff,         0.002, 0.998), zoom, prevAsp);
            float2 prevUvB = coverUvForAspect(clamp(uv + refrOff - dispR, 0.002, 0.998), zoom, prevAsp);
            float3 prevRefrCol = float3(
                pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(prevUvR, 0.002, 0.998), 0.0).r, 0.0), 2.2),
                pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(prevUvG, 0.002, 0.998), 0.0).g, 0.0), 2.2),
                pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(prevUvB, 0.002, 0.998), 0.0).b, 0.0), 2.2)
            );
            float2 newRefrUv = clamp(sampUv - refrOff * 0.65, 0.002, 0.998);
            float3 newRefrCol = (env > 0.01)
                ? lerp(col, pow(max(tPhoto.SampleLevel(sLinear, newRefrUv, 0.0).rgb, 0.0), 2.2), env * 0.85)
                : col;

            float insideRipple = smoothstep(waveR + 0.022, waveR - 0.022, rDist);
            // Razor-delicate specular water crest glint (zero thick white bullseye bands!)
            float mainCrest = exp(-pow(dWave * 68.0, 2.0)) * smoothstep(0.0, 0.12, tt) * (1.0 - smoothstep(0.84, 1.0, tt));
            float microSpec = pow(saturate(waveVal * 0.5 + 0.5), 10.0) * env;
            col = lerp(prevRefrCol, newRefrCol, insideRipple) + lerp(inkWht, fxAcc, 0.48) * (mainCrest * 0.24 + microSpec * 0.14);
        } else if (transStyle < 6.5) {
            // ----------------------------------------------------------------
            // STYLE 6: DEPTH EMERGE (3D Foreground Glide + Radial Background Sweep)
            // ----------------------------------------------------------------
            float eFg = smoothstep(0.00, 0.58, tt);
            eFg = 1.0 - pow(1.0 - eFg, 3.0);
            float eBg = smoothstep(0.28, 0.96, tt);
            eBg = eBg * eBg * (3.0 - 2.0 * eBg);

            float prevRecede = lerp(1.0, 1.05, smoothstep(0.0, 0.92, tt));
            float2 prevRecUv = coverUvForAspect((uv - 0.5) * prevRecede + 0.5, zoom, prevAsp);
            float3 prevRecCol = pow(max(tPrevPhoto.SampleLevel(sLinear, clamp(prevRecUv, 0.002, 0.998), 0.0).rgb, 0.0), 2.2);

            float radD = length(cp);
            float maxRad = length(float2(aspect * 0.5, 0.5)) + 0.14;
            float bgSweep = smoothstep(radD - 0.14, radD + 0.06, eBg * maxRad);
            float3 bgCol = lerp(prevRecCol * lerp(1.0, 0.72, eBg * 0.5), col, bgSweep);

            if (hasSubj > 0.5) {
                float fgZoom = lerp(0.93, 1.0, eFg);
                float2 fgUv = clamp((sampUv - 0.5) / fgZoom + 0.5, 0.002, 0.998);
                float fgMaskZ = smoothstep(
                    fgThresh - 0.018,
                    fgThresh + 0.018,
                    (uClickInfo.w > 0.5) ? tDepthHi.SampleLevel(sLinear, fgUv, 0.0).g : tMask.SampleLevel(sLinear, fgUv, 0.0).a
                );
                float3 fgColZ = pow(max(tPhoto.SampleLevel(sLinear, fgUv, 0.0).rgb, 0.0), 2.2);
                float fgVis = fgMaskZ * smoothstep(0.0, 0.36, tt);
                col = lerp(bgCol, lerp(fgColZ, col, smoothstep(0.45, 0.85, tt)), fgVis);
            } else {
                col = bgCol;
            }
        } else {
            // ----------------------------------------------------------------
            // STYLE 7: SOFT FADE (Calm Depth-Ordered Editorial Crossfade)
            // ----------------------------------------------------------------
            float lead = (hasSubj > 0.5) ? (fgMask * 0.16) : 0.0;
            float fade = smoothstep(0.0, 0.86, saturate(tt + lead));
            fade = fade * fade * (3.0 - 2.0 * fade);
            col = lerp(prevCol, col, fade);
        }
    }
"#;

const HLSL_SPATIAL_PHOTO_ENGINE_TAIL: &str = r#"
    // Clean linear -> sRGB with micro-dither (preserves 100% of original 4K image fidelity!)
    float3 srgb = pow(saturate(col), 1.0 / 2.2);
    float dither = (hash12(inp.pos.xy) - 0.5) / 255.0;
    return float4(saturate(srgb + dither), 1.0);
}
"#;

// ============================================================================
// Unit Tests & 4-Scene Visual Benchmark Harness
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_USAGE_STAGING,
    };

    fn create_test_d3d11() -> (ID3D11Device, ID3D11DeviceContext) {
        let mut dev = None;
        let mut ctx = None;
        let ok = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )
            .is_ok()
        };
        if !ok {
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    Default::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut dev),
                    None,
                    Some(&mut ctx),
                )
                .expect("WARP D3D11 device");
            }
        }
        (dev.unwrap(), ctx.unwrap())
    }

    fn render_offscreen_bgra(
        dev: &ID3D11Device,
        ctx: &ID3D11DeviceContext,
        renderer: &mut SpatialGpuRenderer,
        analysis: &SpatialSceneAnalysis,
        ctrl: &SpatialUserControls,
        w: u32,
        h: u32,
        time_sec: f32,
        mouse_uv: (f32, f32),
        prev_mouse_uv: (f32, f32),
        audio_bass: f32,
    ) -> Vec<u8> {
        let rt_desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let st_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..rt_desc
        };
        let mut rt_tex = None;
        let mut rtv = None;
        let mut st_tex = None;
        unsafe {
            dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_tex)).unwrap();
            let rt_tex = rt_tex.unwrap();
            dev.CreateRenderTargetView(&rt_tex, None, Some(&mut rtv)).unwrap();
            let rtv = rtv.unwrap();
            dev.CreateTexture2D(&st_desc, None, Some(&mut st_tex)).unwrap();
            let st_tex = st_tex.unwrap();

            // Run 6 warmup/sim steps for PDE ripples to propagate cleanly
            for step in 0..6 {
                let st_t = (time_sec - (5 - step) as f32 * 0.033).max(0.0);
                renderer.render_to_rtv(
                    ctx,
                    &rtv,
                    w,
                    h,
                    analysis,
                    ctrl,
                    st_t,
                    0.033,
                    mouse_uv,
                    prev_mouse_uv,
                    1.0,
                    audio_bass,
                );
            }
            ctx.CopyResource(&st_tex, &rt_tex);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&st_tex, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).unwrap();
            let pitch = mapped.RowPitch as usize;
            let row_bytes = (w as usize) * 4;
            let mut out = vec![0u8; row_bytes * (h as usize)];
            for y in 0..(h as usize) {
                let src = (mapped.pData as *const u8).add(y * pitch);
                std::ptr::copy_nonoverlapping(src, out.as_mut_ptr().add(y * row_bytes), row_bytes);
            }
            ctx.Unmap(&st_tex, 0);
            out
        }
    }

    fn write_ppm_bgra(path: &std::path::Path, bgra: &[u8], w: u32, h: u32) {
        use std::io::Write;
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut f = std::fs::File::create(path).expect("create ppm");
        let _ = write!(f, "P6\n{} {}\n255\n", w, h);
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for px in bgra.chunks_exact(4) {
            rgb.push(px[2]);
            rgb.push(px[1]);
            rgb.push(px[0]);
        }
        let _ = f.write_all(&rgb);
    }

    fn write_ppm_rgba(path: &std::path::Path, rgba: &[u8], w: u32, h: u32) {
        use std::io::Write;
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut f = std::fs::File::create(path).expect("create ppm");
        let _ = write!(f, "P6\n{} {}\n255\n", w, h);
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for px in rgba.chunks_exact(4) {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
        }
        let _ = f.write_all(&rgb);
    }

    #[test]
    fn spatial_photo_engine_analyzes_distinct_archetypes_and_renders_d3d11() {
        // 1. MinimalPure synthetic scene (flat dark AMOLED gradient + crisp circle)
        let (mw, mh) = (320u32, 180u32);
        let mut min_bgra = vec![0u8; (mw * mh * 4) as usize];
        for y in 0..mh {
            for x in 0..mw {
                let i = ((y * mw + x) * 4) as usize;
                let g = (14.0 + (y as f32 / mh as f32) * 18.0) as u8;
                min_bgra[i] = g + 6;
                min_bgra[i + 1] = g + 2;
                min_bgra[i + 2] = g;
                min_bgra[i + 3] = 255;
            }
        }
        let min_an = analyze_photo_bgra(&min_bgra, mw, mh);
        assert_eq!(min_an.archetype, SpatialArchetype::MinimalPure);
        let max_ms = if cfg!(debug_assertions) { 4000.0 } else { 250.0 };
        assert!(min_an.analysis_ms < max_ms, "analysis took {:.1}ms (limit {:.0}ms)", min_an.analysis_ms, max_ms);

        // 2. Pluggable external depth map overrides alpha cleanly
        let mut custom_an = min_an.clone();
        let ext_depth = vec![200u8; 64 * 36];
        custom_an.apply_external_depth_map(&ext_depth, 64, 36);
        assert_eq!(custom_an.mask_rgba[3], 200);

        // 3. Full D3D11 render smoke + optional 4-scene visual export when AUTUMN_SPATIAL_OUT is set
        let (dev, ctx) = create_test_d3d11();
        let mut renderer = SpatialGpuRenderer::new(&dev).expect("SpatialGpuRenderer::new");
        let clk = render_spatial_depth_clock_styled_bgra(640, 360, "23:03", "Wednesday, 9 December", &min_an.quiet_zone, 0, 1)
            .expect("depth clock D2D");
        renderer
            .upload_scene(&dev, &ctx, &min_bgra, mw, mh, &min_an, Some((&clk, 640, 360)))
            .expect("upload_scene");
        let rendered = render_offscreen_bgra(
            &dev,
            &ctx,
            &mut renderer,
            &min_an,
            &SpatialUserControls::default(),
            640,
            360,
            2.4,
            (0.25, 0.45),
            (0.22, 0.45),
            0.35,
        );
        assert_eq!(rendered.len(), 640 * 360 * 4);
        assert!(rendered.iter().any(|&b| b > 80), "rendered frame should contain crisp clock/pixels");

        // Optional visual benchmark export when AUTUMN_SPATIAL_OUT=<dir> is passed!
        if let Ok(out_dir_str) = std::env::var("AUTUMN_SPATIAL_OUT") {
            let out_dir = PathBuf::from(out_dir_str);
            let _ = std::fs::create_dir_all(&out_dir);
            let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let mut scenes: Vec<(&str, PathBuf)> = vec![
                ("1_anime_crystal", PathBuf::from(r"C:\Users\rshre\.gemini\antigravity\brain\26a6e2ca-55c4-415b-ad8b-60f5131e296b\scratch\reddit_crystal_crop.jpg")),
                ("2_neon_tokyo", repo_root.join(r"Plus\Scenes\anime_boy_tokyo_rain.jpg")),
                ("3_mountain_lake", repo_root.join(r"Plus\Scenes\nature_autumn_lake.jpg")),
                ("4_sunlit_coast", repo_root.join(r"Plus\Scenes\ghibli_windmill_coast.jpg")),
                ("5_4k_spotlight", PathBuf::from(r"C:\Users\rshre\AppData\Local\Packages\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\LocalCache\Microsoft\IrisService\12277564185895649675\134401884340316643.jpg")),
                ("6_bw_portrait", PathBuf::from(r"C:\Users\rshre\OneDrive\Desktop\imresizer-resize-Screenshot 2026-12-06 163907.png")),
            ];
            let mut report = String::new();
            for (tag, path) in scenes.drain(..) {
                if !path.exists() {
                    continue;
                }
                let Some((bgra, pw, ph)) = crate::video_wallpaper::load_static_image_bgra(
                    &path.to_string_lossy(),
                    1280,
                    720,
                ) else {
                    continue;
                };
                let mut an = analyze_photo_bgra(&bgra, pw, ph);
                if let Ok(m_path) = std::env::var("AUTUMN_TEST_DAV2_MODEL") {
                    let mp = PathBuf::from(m_path);
                    if mp.is_file() {
                        if let Ok((luma, dw, dh)) =
                            crate::ai_depth::infer_neural_depth_sync(&mp, &bgra, pw, ph)
                        {
                            an.apply_external_depth_map(&luma, dw, dh);
                        }
                    }
                }
                let line = format!(
                    "{}: archetype={} neural={} ({:.1}ms) weights=[prism={:.2} neon={:.2} water={:.2} sun={:.2} edit={:.2} min={:.2}] horizon={:.2} sun=({:.2},{:.2}) qz=({:.2},{:.2}) bgL={:.2} clkDepth={:.2} overlap={} metrics=[dark={:.2} bright={:.2} span={:.2} sky={:.2} water={:.2} neon={:.2} em={:.2} flow={:.2} dC={:.2}]\n",
                    tag,
                    an.archetype.display_name(),
                    an.using_neural_depth,
                    an.analysis_ms,
                    an.weights.prism,
                    an.weights.neon,
                    an.weights.water,
                    an.weights.sunlit,
                    an.weights.editorial,
                    an.weights.minimal,
                    an.horizon_y,
                    an.sun_uv.0,
                    an.sun_uv.1,
                    an.quiet_zone.center_x,
                    an.quiet_zone.center_y,
                    an.quiet_zone.bg_luminance,
                    an.quiet_zone.clock_depth_plane,
                    an.quiet_zone.has_foreground_overlap,
                    an.metrics.dark_frac,
                    an.metrics.bright_frac,
                    an.metrics.contrast_span,
                    an.metrics.sky_frac,
                    an.metrics.water_frac,
                    an.metrics.neon_frac,
                    an.metrics.emissive_frac,
                    an.metrics.flow_frac,
                    an.metrics.depth_contrast,
                );
                eprint!("{line}");
                report.push_str(&line);

                let style = match tag {
                    "1_anime_crystal" => 1u8, // Editorial Serif
                    "2_neon_tokyo" => 2u8,    // Condensed Tech
                    "3_mountain_lake" => 3u8, // Ultra-Light
                    _ => 0u8,                 // Modern Sans
                };
                let mut ctrl = SpatialUserControls::default();
                ctrl.clock_style = style;
                let clk = render_spatial_depth_clock_styled_bgra(
                    1280,
                    720,
                    "20:15",
                    "Wednesday, 9 December",
                    &an.quiet_zone,
                    ctrl.clock_style,
                    ctrl.clock_scale,
                )
                .unwrap();
                renderer
                    .upload_scene(&dev, &ctx, &bgra, pw, ph, &an, Some((&clk, 1280, 720)))
                    .unwrap();
                renderer.set_click_impulse(0.55, 0.72, 0.85);
                let frame_l = render_offscreen_bgra(
                    &dev, &ctx, &mut renderer, &an, &ctrl, 1280, 720, 2.2, (0.12, 0.45), (0.08, 0.45), 0.55,
                );
                renderer.set_click_impulse(0.55, 0.72, 0.55);
                let frame_r = render_offscreen_bgra(
                    &dev, &ctx, &mut renderer, &an, &ctrl, 1280, 720, 4.0, (0.88, 0.55), (0.82, 0.55), 0.55,
                );

                // Export depth grayscale, RGB region mask, disocclusion fill, original, left & right rendered frames
                let mut depth_rgb = vec![0u8; (an.grid_w * an.grid_h * 4) as usize];
                for i in 0..(an.grid_w * an.grid_h) as usize {
                    let d = an.mask_rgba[i * 4 + 3];
                    depth_rgb[i * 4] = d;
                    depth_rgb[i * 4 + 1] = d;
                    depth_rgb[i * 4 + 2] = d;
                    depth_rgb[i * 4 + 3] = 255;
                }
                write_ppm_bgra(&out_dir.join(format!("{tag}_orig.ppm")), &bgra, pw, ph);
                write_ppm_rgba(&out_dir.join(format!("{tag}_depth.ppm")), &depth_rgb, an.grid_w, an.grid_h);
                write_ppm_rgba(&out_dir.join(format!("{tag}_mask.ppm")), &an.mask_rgba, an.grid_w, an.grid_h);
                write_ppm_rgba(&out_dir.join(format!("{tag}_bgfill.ppm")), &an.bg_fill_rgba, an.grid_w, an.grid_h);
                write_ppm_bgra(&out_dir.join(format!("{tag}_left.ppm")), &frame_l, 1280, 720);
                write_ppm_bgra(&out_dir.join(format!("{tag}_right.ppm")), &frame_r, 1280, 720);
            }
            let _ = std::fs::write(out_dir.join("report.txt"), report);
        }
    }

    #[test]
    fn spatial_v3_oled_black_space_and_edge_snapping_regression() {
        // Synthesize a high-contrast banded planet floating in pure pitch-black #000000 space
        // (matching Jupiter-in-space), then apply a simulated blurry ViT depth map with a 6px spill halo!
        let (pw, ph) = (640u32, 360u32);
        let mut bgra = vec![0u8; (pw * ph * 4) as usize];
        let mut vit_depth = vec![0u8; (160 * 90) as usize];
        let cx = pw as f32 * 0.50;
        let cy = ph as f32 * 0.50;
        let rad = ph as f32 * 0.40;
        for y in 0..ph {
            for x in 0..pw {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let r = dx.hypot(dy) / rad;
                let i = ((y * pw + x) * 4) as usize;
                if r <= 1.0 {
                    let nz = (1.0 - r * r).max(0.0).sqrt();
                    let band = 0.55 + 0.35 * ((dy / rad) * 18.0).sin();
                    // Simulate crescent-like night shadow on right terminator (just like Jupiter!)
                    let term = (0.85 - (dx / rad) * 0.92).clamp(0.015, 1.0);
                    let shade = (0.25 + 0.75 * nz) * term;
                    bgra[i] = ((120.0 * band + 40.0) * shade).clamp(0.0, 255.0) as u8;
                    bgra[i + 1] = ((165.0 * band + 30.0) * shade).clamp(0.0, 255.0) as u8;
                    bgra[i + 2] = ((210.0 * band + 20.0) * shade).clamp(0.0, 255.0) as u8;
                    bgra[i + 3] = 255;
                } else {
                    bgra[i] = 0;
                    bgra[i + 1] = 0;
                    bgra[i + 2] = 0;
                    bgra[i + 3] = 255;
                }
            }
        }
        // Simulated ViT neural depth with soft spill halo extending 8% outside the planet limb
        for y in 0..90u32 {
            for x in 0..160u32 {
                let dx = (x as f32 / 160.0 - 0.5) * (pw as f32 / rad);
                let dy = (y as f32 / 90.0 - 0.5) * (ph as f32 / rad);
                let r = dx.hypot(dy);
                let d = if r <= 1.0 {
                    0.55 + 0.45 * (1.0 - r * r).sqrt()
                } else if r < 1.18 {
                    0.55 * (1.0 - (r - 1.0) / 0.18)
                } else {
                    0.0
                };
                vit_depth[(y * 160 + x) as usize] = (d * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }

        let mut an = analyze_photo_bgra(&bgra, pw, ph);
        assert!(
            an.metrics.sky_frac < 0.02,
            "Pure black space must never be misclassified as outdoor sky (sky_frac={:.3})",
            an.metrics.sky_frac
        );
        an.apply_external_depth_map(&vit_depth, 160, 90);
        // Edge-snapping + border void cleanup must snap black space outside the limb back to near-0!
        let space_idx = (an.grid_h as usize / 2) * an.grid_w as usize + 8;
        assert!(
            an.mask_rgba[space_idx * 4 + 3] <= 12,
            "Void space outside planet must snap cleanly to far depth (got {})",
            an.mask_rgba[space_idx * 4 + 3]
        );

        // Verify night-side shadowed planet limb stays solid foreground (never carved into depth 0!)
        let dark_limb_x = ((cx + rad * 0.84) / pw as f32 * an.grid_w as f32) as usize;
        let dark_limb_y = an.grid_h as usize / 2;
        let dark_limb_d = an.mask_rgba[(dark_limb_y * an.grid_w as usize + dark_limb_x) * 4 + 3];
        assert!(
            dark_limb_d >= 115,
            "Shadowed right limb of planet must remain solid foreground depth (got {})",
            dark_limb_d
        );
        assert!(
            an.fg_split_plane < 0.85,
            "Isolated planet-in-space must detect a crisp 2-layer fg_split_plane (got {:.2})",
            an.fg_split_plane
        );

        let (dev, ctx) = create_test_d3d11();
        let mut renderer = SpatialGpuRenderer::new(&dev).expect("SpatialGpuRenderer::new");
        let qz = an.quiet_zone_for_pos(3); // Right side near upper-right limb (like Jupiter 8:36!)
        let clk = render_spatial_depth_clock_styled_bgra(640, 360, "8:36", "Wednesday, 9 December", &qz, 0, 1)
            .expect("clock");
        renderer
            .upload_scene(&dev, &ctx, &bgra, pw, ph, &an, Some((&clk, 640, 360)))
            .expect("upload_scene");

        // Torture test: even with FORCED SunlitNature mode + extreme left cursor parallax,
        // deep black outer space MUST remain OLED black (no 6-step grey bands!).
        let mut ctrl = SpatialUserControls::default();
        ctrl.override_archetype = Some(SpatialArchetype::SunlitNature);
        ctrl.clock_pos = 3;
        let out_sun = render_offscreen_bgra(
            &dev, &ctx, &mut renderer, &an, &ctrl, 640, 360, 2.5, (0.06, 0.45), (0.04, 0.45), 0.0,
        );
        // Sample corner space pixel (24, 180) far from planet and clock
        let sp = ((180 * 640 + 24) * 4) as usize;
        assert!(
            out_sun[sp] <= 6 && out_sun[sp + 1] <= 6 && out_sun[sp + 2] <= 6,
            "OLED black space washed out in forced Sunlit mode: BGR=({},{},{})",
            out_sun[sp], out_sun[sp + 1], out_sun[sp + 2]
        );

        // Verify FX Off (Clean 3D): zero rain/particles/glow while retaining strong 2-layer parallax!
        let mut fx_off_ctrl = SpatialUserControls::default();
        fx_off_ctrl.fx_off = true;
        fx_off_ctrl.clock_pos = 3;
        let fx_l = render_offscreen_bgra(
            &dev, &ctx, &mut renderer, &an, &fx_off_ctrl, 640, 360, 2.5, (0.08, 0.45), (0.08, 0.45), 0.0,
        );
        let fx_r = render_offscreen_bgra(
            &dev, &ctx, &mut renderer, &an, &fx_off_ctrl, 640, 360, 2.5, (0.92, 0.45), (0.92, 0.45), 0.0,
        );
        assert_ne!(fx_l, fx_r, "FX Off (Clean 3D) must keep full 2-layer 3D parallax!");
        assert!(
            fx_l[sp] <= 2 && fx_l[sp + 1] <= 2 && fx_l[sp + 2] <= 2,
            "FX Off must keep zero atmospheric haze on pure black space"
        );

        // Test asymmetrical sunset-right / dark-rock-left foreground silhouette (Lara Croft scenario):
        // directional background infill behind her left edge MUST stay dark rock (NEVER bright yellow!)
        let mut lara_bgra = vec![0u8; (pw * ph * 4) as usize];
        let mut lara_depth = vec![30u8; (160 * 90) as usize];
        for y in 0..ph {
            for x in 0..pw {
                let i = ((y * pw + x) * 4) as usize;
                let in_sil = x >= 220 && x <= 320 && y >= 100;
                if in_sil {
                    lara_bgra[i] = 28;
                    lara_bgra[i + 1] = 24;
                    lara_bgra[i + 2] = 26;
                } else if x < 245 {
                    // Dark rocky canyon wall on LEFT side of character
                    lara_bgra[i] = 35;
                    lara_bgra[i + 1] = 42;
                    lara_bgra[i + 2] = 52;
                } else {
                    // Bright golden sunset on RIGHT side of character
                    lara_bgra[i] = 110;
                    lara_bgra[i + 1] = 215;
                    lara_bgra[i + 2] = 250;
                }
                lara_bgra[i + 3] = 255;
            }
        }
        for y in 0..90u32 {
            for x in 0..160u32 {
                let in_sil = x >= 55 && x <= 80 && y >= 25;
                lara_depth[(y * 160 + x) as usize] = if in_sil { 225 } else { 30 };
            }
        }
        let mut lara_an = analyze_photo_bgra(&lara_bgra, pw, ph);
        lara_an.apply_external_depth_map(&lara_depth, 160, 90);
        // Verify LEFT silhouette infill pixel (x=58 in grid) is dark canyon rock, NOT yellow sun bleed!
        let left_fill_idx = (50 * lara_an.grid_w as usize + ((58 * lara_an.grid_w as usize) / 160)) * 4;
        assert!(
            lara_an.bg_fill_rgba[left_fill_idx] < 130 && lara_an.bg_fill_rgba[left_fill_idx + 1] < 130,
            "Left-side infill behind silhouette leaked bright right-side sunset: RGB=({},{},{})",
            lara_an.bg_fill_rgba[left_fill_idx],
            lara_an.bg_fill_rgba[left_fill_idx + 1],
            lara_an.bg_fill_rgba[left_fill_idx + 2],
        );

        // Also render Auto (SpatialEditorial) with extreme parallax if AUTUMN_SPATIAL_OUT is set
        if let Ok(out_dir_str) = std::env::var("AUTUMN_SPATIAL_OUT") {
            let out_dir = PathBuf::from(out_dir_str);
            let _ = std::fs::create_dir_all(&out_dir);
            ctrl.override_archetype = None;
            let out_ed = render_offscreen_bgra(
                &dev, &ctx, &mut renderer, &an, &ctrl, 640, 360, 2.5, (0.08, 0.45), (0.06, 0.45), 0.0,
            );
            write_ppm_bgra(&out_dir.join("7_planet_sunlit_oled.ppm"), &out_sun, 640, 360);
            write_ppm_bgra(&out_dir.join("7_planet_editorial_3d.ppm"), &out_ed, 640, 360);
            write_ppm_bgra(&out_dir.join("7_planet_fx_off_left.ppm"), &fx_l, 640, 360);
        }
    }

    #[test]
    fn spatial_ton_stress_test() {
        let Ok(out_dir_str) = std::env::var("AUTUMN_SPATIAL_STRESS_DIR") else {
            return;
        };
        let out_dir = PathBuf::from(out_dir_str);
        let _ = std::fs::create_dir_all(&out_dir);
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let model_path = std::env::var("AUTUMN_TEST_DAV2_MODEL").ok().map(PathBuf::from);
        let (dev, ctx) = create_test_d3d11();
        let mut renderer = SpatialGpuRenderer::new(&dev).expect("SpatialGpuRenderer::new");

        let photos: Vec<(&str, PathBuf)> = vec![
            ("00a_real_jupiter", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\jupiter.jpg")),
            ("00b_real_tomb_sunset", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\Tomb rider\Screenshot 2026-10-15 120921.png")),
            ("00c_real_tomb_temple", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\Tomb rider\Screenshot 2026-10-15 121819.png")),
            ("00d_real_tomb_snow", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\Tomb rider\save.png")),
            ("00e_real_black_hole", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\black_hole.jpg")),
            ("00f_real_naruto", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\naruto-4k-21.jpg")),
            ("00g_real_varka", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\varka_hero_art.jpg")),
            ("00h_real_peak", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\expedition_mountain_peak.jpg")),
            ("00i_real_cathedral", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\mondstadt_cathedral_view.jpg")),
            ("00j_real_coral", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\coral_reef.jpg")),
            ("01_dragon_neon", PathBuf::from(r"C:\Users\rshre\Downloads\Generated Image December 02, 2026 - 1_21AM.jpg")),
            ("02_bw_mountain_road", PathBuf::from(r"C:\Users\rshre\OneDrive\Desktop\Generated Image December 01, 2026 - 1_45AM.jpg")),
            ("03_sakura_valley", PathBuf::from(r"C:\Users\rshre\OneDrive\Desktop\Generated Image December 01, 2026 - 2_02AM.jpg")),
            ("04_coastal_train_sunset", PathBuf::from(r"C:\Users\rshre\OneDrive\Desktop\Generated Image December 01, 2026 - 2_08AM.jpg")),
            ("05_bw_anime_portrait", PathBuf::from(r"C:\Users\rshre\OneDrive\Desktop\imresizer-resize-Screenshot 2026-12-06 163907.png")),
            ("06_captured_photo", PathBuf::from(r"C:\Users\rshre\OneDrive\Desktop\Captured20251104074037972.jpg")),
            ("07_pexels_galaxy", PathBuf::from(r"C:\Users\rshre\Downloads\pexels-felix-mittermeier-956999.jpg")),
            ("08_pexels_ian", PathBuf::from(r"C:\Users\rshre\Downloads\pexels-ian-panelo-20046230.jpg")),
            ("09_pexels_katja", PathBuf::from(r"C:\Users\rshre\Downloads\pexels-katja-79053-592077.jpg")),
            ("10_pexels_kienvirak", PathBuf::from(r"C:\Users\rshre\Downloads\pexels-kienvirak-36928654.jpg")),
            ("11_pexels_luis", PathBuf::from(r"C:\Users\rshre\Downloads\pexels-luis-ruiz-991422.jpg")),
            ("12_pexels_wyxina", PathBuf::from(r"C:\Users\rshre\Downloads\pexels-wyxina-tresse-311038210-14446455.jpg")),
            ("13_aesthetic_anime", PathBuf::from(r"C:\Users\rshre\Downloads\Aesthetic Anime Wallpaper.jpeg")),
            ("14_wp_172035", repo_root.join(r"target\release\Data\wallpapers\1720350943337.jpg")),
            ("15_kalam_portrait", repo_root.join(r"target\release\Data\wallpapers\kalam_smile.jpg")),
            ("16_tokyo_rain", repo_root.join(r"Plus\Scenes\anime_boy_tokyo_rain.jpg")),
            ("17_crimson_ronin", repo_root.join(r"Plus\Scenes\anime_boy_ronin.jpg")),
            ("18_alpine_boy", repo_root.join(r"Plus\Scenes\anime_boy_alpine.jpg")),
            ("19_lantern_shrine", repo_root.join(r"Plus\Scenes\anime_girl_shrine.jpg")),
            ("20_rooftop_girl", repo_root.join(r"Plus\Scenes\anime_girl_rooftop.jpg")),
            ("21_classroom_sunset", repo_root.join(r"Plus\Scenes\anime_girl_classroom.jpg")),
            ("22_autumn_lake", repo_root.join(r"Plus\Scenes\nature_autumn_lake.jpg")),
            ("23_windmill_coast", repo_root.join(r"Plus\Scenes\ghibli_windmill_coast.jpg")),
            ("24_waterfall", repo_root.join(r"Plus\Scenes\nature_waterfall.jpg")),
            ("25_aurora_fjord", repo_root.join(r"Plus\Scenes\nature_aurora_fjord.jpg")),
            ("26_paper_harbor", repo_root.join(r"Plus\Scenes\craft_paper_harbor.jpg")),
            ("27_starlight_library", repo_root.join(r"Plus\Scenes\fantasy_starlight_library.jpg")),
            ("28_genshin_scene", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\GenshinImpactCloudGame\GenshinlmpactPhoto 2025_12_31 00_06_12.png")),
            ("29_spotlight_temple", PathBuf::from(r"C:\Users\rshre\AppData\Local\Packages\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\LocalCache\Microsoft\IrisService\12277564185895649675\134401884340316643.jpg")),
            ("30_spotlight_other", PathBuf::from(r"C:\Users\rshre\AppData\Local\Packages\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\LocalCache\Microsoft\IrisService\6916887229890156555\134407025578162293.jpg")),
        ];

        let filter_raw = std::env::var("AUTUMN_SPATIAL_STRESS_FILTER").unwrap_or_default();
        let filters: Vec<&str> = filter_raw
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        let force_fx_off = std::env::var("AUTUMN_SPATIAL_STRESS_FX_OFF").unwrap_or_default() == "1";
        let out_w: u32 = std::env::var("AUTUMN_SPATIAL_STRESS_RES")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(960)
            .clamp(640, 1920);
        let out_h: u32 = ((out_w as f32) * 9.0 / 16.0).round() as u32;
        let load_w = out_w.max(1280);
        let load_h = out_h.max(720);
        let mut summary = String::new();
        for (tag, path) in photos {
            if !filters.is_empty() && !filters.iter().any(|f| tag.starts_with(f)) {
                continue;
            }
            if !path.is_file() {
                summary.push_str(&format!("{tag}: MISSING ({})\n", path.display()));
                continue;
            }
            let Some((bgra, pw, ph)) = crate::video_wallpaper::load_static_image_bgra(
                &path.to_string_lossy(),
                load_w,
                load_h,
            ) else {
                summary.push_str(&format!("{tag}: DECODE_FAIL\n"));
                continue;
            };
            for use_ai in [false, true] {
                let mut an = analyze_photo_bgra(&bgra, pw, ph);
                let mut mode_tag = "heur";
                if use_ai {
                    if let Some(ref mp) = model_path {
                        if mp.is_file() {
                            if let Ok((luma, dw, dh)) =
                                crate::ai_depth::infer_neural_depth_sync(mp, &bgra, pw, ph)
                            {
                                let mut raw_rgb = vec![0u8; (dw * dh * 4) as usize];
                                for i in 0..(dw * dh) as usize {
                                    let d = luma[i];
                                    raw_rgb[i * 4] = d;
                                    raw_rgb[i * 4 + 1] = d;
                                    raw_rgb[i * 4 + 2] = d;
                                    raw_rgb[i * 4 + 3] = 255;
                                }
                                write_ppm_rgba(&out_dir.join(format!("{tag}_raw_ai_depth.ppm")), &raw_rgb, dw, dh);
                                an.apply_external_depth_map(&luma, dw, dh);
                                mode_tag = "ai";
                            }
                        }
                    }
                    if mode_tag != "ai" {
                        continue;
                    }
                }

                let mut ctrl = SpatialUserControls::default();
                if force_fx_off {
                    ctrl.fx_off = true;
                    ctrl.clock_pos = 2;
                } else if tag == "01_dragon_neon" {
                    ctrl.override_archetype = Some(SpatialArchetype::NocturnalNeon);
                    ctrl.glow_strength = 1.0;
                    ctrl.atmosphere_strength = 1.0;
                    ctrl.clock_pos = 2;
                }
                let qz = an.quiet_zone_for_pos(ctrl.clock_pos);
                let clk = render_spatial_depth_clock_styled_bgra(
                    out_w,
                    out_h,
                    "1:14",
                    "Thursday, 10 December",
                    &qz,
                    ctrl.clock_style,
                    ctrl.clock_scale,
                )
                .unwrap();
                renderer
                    .upload_scene(&dev, &ctx, &bgra, pw, ph, &an, Some((&clk, out_w, out_h)))
                    .unwrap();
                let frame_l = render_offscreen_bgra(
                    &dev, &ctx, &mut renderer, &an, &ctrl, out_w, out_h, 2.2, (0.04, 0.45), (0.02, 0.45), 0.25,
                );
                let frame_r = render_offscreen_bgra(
                    &dev, &ctx, &mut renderer, &an, &ctrl, out_w, out_h, 3.6, (0.96, 0.55), (0.94, 0.55), 0.25,
                );

                let stem = format!("{tag}_{mode_tag}");
                let mut depth_rgb = vec![0u8; (an.grid_w * an.grid_h * 4) as usize];
                let mut par_rgb = vec![0u8; (an.grid_w * an.grid_h * 4) as usize];
                for i in 0..(an.grid_w * an.grid_h) as usize {
                    let d = an.mask_rgba[i * 4 + 3];
                    depth_rgb[i * 4] = d;
                    depth_rgb[i * 4 + 1] = d;
                    depth_rgb[i * 4 + 2] = d;
                    depth_rgb[i * 4 + 3] = 255;
                    let p16 = u16::from_le_bytes([an.depth_dual_rg16[i * 4], an.depth_dual_rg16[i * 4 + 1]]);
                    let pd = (p16 >> 8) as u8;
                    par_rgb[i * 4] = pd;
                    par_rgb[i * 4 + 1] = pd;
                    par_rgb[i * 4 + 2] = pd;
                    par_rgb[i * 4 + 3] = 255;
                }
                write_ppm_bgra(&out_dir.join(format!("{stem}_left.ppm")), &frame_l, out_w, out_h);
                if use_ai || model_path.is_none() {
                    write_ppm_bgra(&out_dir.join(format!("{tag}_orig.ppm")), &bgra, pw, ph);
                    write_ppm_bgra(&out_dir.join(format!("{stem}_right.ppm")), &frame_r, out_w, out_h);
                    write_ppm_rgba(&out_dir.join(format!("{stem}_depth.ppm")), &depth_rgb, an.grid_w, an.grid_h);
                    write_ppm_rgba(&out_dir.join(format!("{stem}_pardepth.ppm")), &par_rgb, an.grid_w, an.grid_h);
                }

                // Count splitP boundary gradient & filled coverage stats
                let fill_pct = an.bg_fill_rgba.chunks_exact(4).filter(|p| p[3] > 128).count() as f32
                    / (an.grid_w * an.grid_h) as f32 * 100.0;
                let line = format!(
                    "{stem}: arch={} splitP={:.2} fill={:.1}% qz=({:.2},{:.2}) bgL={:.2} clkD={:.2} ov={} dark={:.2} water={:.2}\n",
                    an.archetype.display_name(),
                    an.fg_split_plane,
                    fill_pct,
                    qz.center_x,
                    qz.center_y,
                    qz.bg_luminance,
                    qz.clock_depth_plane,
                    qz.has_foreground_overlap,
                    an.metrics.dark_frac,
                    an.metrics.water_frac,
                );
                eprint!("{line}");
                summary.push_str(&line);
            }
        }
        let _ = std::fs::write(out_dir.join("stress_summary.txt"), summary);
    }

    #[test]
    fn spatial_phase2_living_clock_art_materials_and_sdf_verify() {
        // 1. Verify exact Euclidean SDF bevel baking produces smooth interior gradient + outer halo
        let qz = QuietZoneHint {
            center_x: 0.50,
            center_y: 0.25,
            bg_luminance: 0.12,
            ink_rgb: (248, 250, 255),
            halo_rgb: (8, 12, 20),
            clock_depth_plane: 0.45,
            has_foreground_overlap: false,
        };
        let clk = render_spatial_depth_clock_styled_bgra(
            640,
            360,
            "9:35",
            "Thursday, 10 December",
            &qz,
            0,
            2,
        )
        .expect("SDF clock");
        let has_time_r = clk.chunks_exact(4).any(|p| p[2] > 220);
        let has_bevel_g = clk.chunks_exact(4).any(|p| p[1] > 180)
            && clk.chunks_exact(4).any(|p| p[1] > 20 && p[1] < 140);
        let has_date_b = clk.chunks_exact(4).any(|p| p[0] > 200);
        let has_halo_a = clk.chunks_exact(4).any(|p| p[3] > 180 && p[2] == 0 && p[0] == 0);
        assert!(has_time_r, "SDF clock must populate R time coverage");
        assert!(has_bevel_g, "SDF clock must bake smooth interior bevel dome in G");
        assert!(has_date_b, "SDF clock must populate B date coverage");
        assert!(has_halo_a, "SDF clock must bake smooth outer shadow halo in A");

        // 2. Verify monochrome photo auto-selects SmokedChrome and colorful photo selects non-chrome
        let (pw, ph) = (320u32, 180u32);
        let mut mono_bgra = vec![0u8; (pw * ph * 4) as usize];
        let mut color_bgra = vec![0u8; (pw * ph * 4) as usize];
        for y in 0..ph {
            for x in 0..pw {
                let i = ((y * pw + x) * 4) as usize;
                let g = ((x as f32 / pw as f32) * 200.0) as u8;
                mono_bgra[i] = g;
                mono_bgra[i + 1] = g;
                mono_bgra[i + 2] = g;
                mono_bgra[i + 3] = 255;

                // Planet-like warm rust/cream/blue circle on black space
                let dx = x as f32 - 160.0;
                let dy = y as f32 - 90.0;
                if dx * dx + dy * dy < 55.0 * 55.0 {
                    let band = (y as f32 * 0.25).sin() * 0.5 + 0.5;
                    color_bgra[i] = (40.0 + band * 140.0) as u8;
                    color_bgra[i + 1] = (95.0 + band * 115.0) as u8;
                    color_bgra[i + 2] = (210.0 - band * 40.0) as u8;
                }
                color_bgra[i + 3] = 255;
            }
        }
        let mono_an = analyze_photo_bgra(&mono_bgra, pw, ph);
        assert_eq!(
            mono_an.auto_clock_art,
            ClockArtMaterial::SmokedChrome,
            "Monochrome photo must auto-select SmokedChrome"
        );
        let col_an = analyze_photo_bgra(&color_bgra, pw, ph);
        assert_ne!(
            col_an.auto_clock_art,
            ClockArtMaterial::SmokedChrome,
            "Colorful planet photo must not select monochrome SmokedChrome"
        );

        // 3. Verify all 7 Living Clock Art modes render distinct pixels on D3D11
        let (dev, ctx) = create_test_d3d11();
        let mut renderer = SpatialGpuRenderer::new(&dev).expect("SpatialGpuRenderer::new");
        renderer
            .upload_scene(&dev, &ctx, &color_bgra, pw, ph, &col_an, Some((&clk, 640, 360)))
            .expect("upload_scene");
        let mut frames: Vec<Vec<u8>> = Vec::new();
        for art in 1..=7u8 {
            let mut ctrl = SpatialUserControls::default();
            ctrl.clock_art = art;
            ctrl.clock_pos = 2;
            let f = render_offscreen_bgra(
                &dev, &ctx, &mut renderer, &col_an, &ctrl, 640, 360, 2.0, (0.35, 0.42), (0.32, 0.42), 0.2,
            );
            frames.push(f);
        }
        for a in 0..frames.len() {
            for b in (a + 1)..frames.len() {
                assert_ne!(
                    frames[a], frames[b],
                    "Living Clock Art materials {} and {} must render visually distinct pixels",
                    a + 1,
                    b + 1
                );
            }
        }

        // 4. Optional 1080p real-photo Living Clock Art showcase export (`AUTUMN_LIVING_CLOCK_OUT`)
        if let Ok(out_dir_str) = std::env::var("AUTUMN_LIVING_CLOCK_OUT") {
            let out_dir = PathBuf::from(out_dir_str);
            let _ = std::fs::create_dir_all(&out_dir);
            let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let model_path = std::env::var("AUTUMN_TEST_DAV2_MODEL").ok().map(PathBuf::from);
            let showcase: Vec<(&str, PathBuf, u8, u8, u8, u8, bool)> = vec![
                // (tag, path, clock_art(0=auto), clock_style, clock_pos, clock_scale, fx_off)
                ("01_jupiter_auto_marble", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\jupiter.jpg"), 0, 0, 0, 2, false),
                ("02_tomb_sunset_auto_fluted", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\Tomb rider\Screenshot 2026-10-15 120921.png"), 0, 1, 2, 2, false),
                ("03_bw_girl_auto_chrome", PathBuf::from(r"C:\Users\rshre\OneDrive\Desktop\imresizer-resize-Screenshot 2026-12-06 163907.png"), 0, 0, 2, 2, true),
                ("04_naruto_auto_marble", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\naruto-4k-21.jpg"), 0, 0, 0, 2, true),
                ("05_tokyo_rain_auto_neon", repo_root.join(r"Plus\Scenes\anime_boy_tokyo_rain.jpg"), 0, 2, 0, 2, false),
                ("06_paper_harbor_auto_caustic", repo_root.join(r"Plus\Scenes\craft_paper_harbor.jpg"), 0, 0, 0, 2, false),
                ("07_varka_auto_crystal", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\varka_hero_art.jpg"), 0, 0, 0, 2, false),
                ("08_autumn_lake_auto_fluted", repo_root.join(r"Plus\Scenes\nature_autumn_lake.jpg"), 0, 1, 0, 2, false),
                ("09_ronin_auto_marble", repo_root.join(r"Plus\Scenes\anime_boy_ronin.jpg"), 0, 0, 0, 2, false),
            ];
            for (tag, path, art, style, pos, scale, fx_off) in showcase {
                if !path.is_file() {
                    continue;
                }
                let Some((bgra, w, h)) =
                    crate::video_wallpaper::load_static_image_bgra(&path.to_string_lossy(), 1920, 1080)
                else {
                    continue;
                };
                let mut an = analyze_photo_bgra(&bgra, w, h);
                if let Some(ref mp) = model_path {
                    if mp.is_file() {
                        if let Ok((luma, dw, dh)) = crate::ai_depth::infer_neural_depth_sync(mp, &bgra, w, h) {
                            an.apply_external_depth_map(&luma, dw, dh);
                        }
                    }
                }
                let mut ctrl = SpatialUserControls::default();
                ctrl.clock_art = art;
                ctrl.clock_style = style;
                ctrl.clock_pos = pos;
                ctrl.clock_scale = scale;
                ctrl.fx_off = fx_off;
                let eff_qz = an.quiet_zone_for_pos(ctrl.clock_pos);
                let eff_art = an.effective_clock_art(&ctrl);
                eprintln!(
                    "{tag}: arch={} art={} pal0=({:.2},{:.2},{:.2}) pal1=({:.2},{:.2},{:.2}) pal2=({:.2},{:.2},{:.2}) qz=({:.2},{:.2}) bgL={:.2} ov={}",
                    an.archetype.display_name(),
                    eff_art.display_name(),
                    an.palette_rgb[0][0], an.palette_rgb[0][1], an.palette_rgb[0][2],
                    an.palette_rgb[1][0], an.palette_rgb[1][1], an.palette_rgb[1][2],
                    an.palette_rgb[2][0], an.palette_rgb[2][1], an.palette_rgb[2][2],
                    eff_qz.center_x, eff_qz.center_y, eff_qz.bg_luminance, eff_qz.has_foreground_overlap,
                );
                let clk_hi = render_spatial_depth_clock_styled_bgra(
                    1920,
                    1080,
                    "9:35",
                    "Thursday, 10 December",
                    &eff_qz,
                    ctrl.clock_style,
                    ctrl.clock_scale,
                )
                .unwrap();
                renderer
                    .upload_scene(&dev, &ctx, &bgra, w, h, &an, Some((&clk_hi, 1920, 1080)))
                    .unwrap();
                let img = render_offscreen_bgra(
                    &dev, &ctx, &mut renderer, &an, &ctrl, 1920, 1080, 2.4, (0.28, 0.44), (0.25, 0.44), 0.25,
                );
                write_ppm_bgra(&out_dir.join(format!("{tag}.ppm")), &img, 1920, 1080);
            }
        }
    }

    #[test]
    fn spatial_phase3_depth_z_layouts_now_playing_and_fx_off_verify() {
        let (dev, ctx) = create_test_d3d11();
        let mut renderer = SpatialGpuRenderer::new(&dev).expect("SpatialGpuRenderer::new");
        let bgra = synthesize_fallback_twilight_photo_bgra(640, 360);
        let an = analyze_photo_bgra(&bgra, 640, 360);

        // 1. Verify Default FX Off (`AppConfig::default()` -> `fx_off == true`) still runs Living Clock Art!
        let def_ctrl = SpatialUserControls::from_app_config(&crate::config::AppConfig::default());
        assert!(def_ctrl.fx_off, "Fresh AppConfig must default to Clean 3D (FX Off)");
        assert_ne!(an.effective_clock_art(&def_ctrl), ClockArtMaterial::FlatInk);

        // 2. Verify Live Depth Z (`Front` >= 98 disables occlusion, `1..=97` slices Z continuously)
        let mut ctrl_behind = def_ctrl;
        ctrl_behind.clock_depth_z = 22;
        let qz_behind = an.resolved_quiet_zone(&ctrl_behind);
        assert!(qz_behind.has_foreground_overlap);
        assert!(qz_behind.clock_depth_plane < 0.30);

        let mut ctrl_front = def_ctrl;
        ctrl_front.clock_depth_z = 100;
        let qz_front = an.resolved_quiet_zone(&ctrl_front);
        assert!(!qz_front.has_foreground_overlap);
        assert!(qz_front.clock_depth_plane > 0.90);

        // 3. Verify all 3 Editorial Layouts (Classic, Stacked, Split) + continuous Scale + Now Playing
        let mut layout_frames: Vec<Vec<u8>> = Vec::new();
        for layout in 0..=2u8 {
            let mut ctrl = def_ctrl;
            ctrl.clock_layout = layout;
            ctrl.clock_scale_pct = 115;
            ctrl.clock_x_pct = 50;
            ctrl.clock_y_pct = 36;
            ctrl.show_now_playing = true;
            let qz = an.resolved_quiet_zone(&ctrl);
            let clk = render_spatial_depth_clock_v3_bgra(
                640,
                360,
                "9:35",
                "Thursday, 10 December",
                "Cornfield Chase — Hans Zimmer",
                &qz,
                0,
                layout,
                ctrl.clock_scale_pct,
            )
            .expect("render_spatial_depth_clock_v3_bgra");
            let time_px = clk.chunks_exact(4).filter(|p| p[2] > 20).count();
            let date_np_px = clk.chunks_exact(4).filter(|p| p[0] > 20).count();
            let date_sdf_px = clk.chunks_exact(4).filter(|p| p[0] > 20 && p[2] <= 20 && p[1] > 16).count();
            assert!(time_px > 200, "layout {layout} must draw sculpted numerals");
            assert!(date_np_px > 120, "layout {layout} must draw editorial date");
            assert!(date_sdf_px > 40, "layout {layout} Date pixels must carry a baked 3D SDF bevel in G");
            renderer
                .upload_scene(&dev, &ctx, &bgra, 640, 360, &an, Some((&clk, 640, 360)))
                .unwrap();
            let frame = render_offscreen_bgra(
                &dev, &ctx, &mut renderer, &an, &ctrl, 640, 360, 1.5, (0.35, 0.42), (0.32, 0.42), 0.2,
            );
            layout_frames.push(frame);
        }
        // Verify Date OFF hides all date & split-rule pixels cleanly
        let clk_no_date = render_spatial_depth_clock_v3_bgra(
            640, 360, "9:35", "", "", &an.resolved_quiet_zone(&def_ctrl), 0, 2, 100,
        ).unwrap();
        assert_eq!(
            clk_no_date.chunks_exact(4).filter(|p| p[0] > 20).count(),
            0,
            "Date OFF must render zero date or orphan split-divider pixels"
        );
        // Classic, Stacked, and Split must look visually distinct
        let frame_mad = |a: &[u8], b: &[u8]| -> f32 {
            let sum: u64 = a.iter().zip(b.iter()).map(|(&x, &y)| x.abs_diff(y) as u64).sum();
            sum as f32 / a.len().max(1) as f32
        };
        let diff_01 = frame_mad(&layout_frames[0], &layout_frames[1]);
        let diff_02 = frame_mad(&layout_frames[0], &layout_frames[2]);
        assert!(diff_01 > 0.4 && diff_02 > 0.4, "All 3 layouts must render distinct compositions");

        // 4. Optional full-res 1920x1080 Phase 3 visual showcase export
        if let Ok(out_dir) = std::env::var("AUTUMN_PHASE3_OUT") {
            let out_dir = PathBuf::from(out_dir);
            let _ = std::fs::create_dir_all(&out_dir);
            let model_path = std::env::var("AUTUMN_TEST_DAV2_MODEL").ok().map(PathBuf::from);

            // (tag, path, layout, style, scale_pct, x_pct, y_pct, depth_z, show_date, fx_off)
            let cases: Vec<(&str, PathBuf, u8, u8, u8, u8, u8, u8, bool, bool)> = vec![
                ("01_jupiter_split_3d_date_marble", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\jupiter.jpg"), 2, 0, 114, 72, 22, 0, true, true),
                ("02_jupiter_date_off_stacked", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\jupiter.jpg"), 1, 0, 120, 78, 34, 0, false, true),
                ("03_varka_split_3d_date_crystal", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\varka_hero_art.jpg"), 2, 0, 114, 74, 30, 0, true, true),
                ("04_tomb_split_3d_date_fluted", PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\Tomb rider\Screenshot 2026-10-15 120921.png"), 2, 1, 112, 56, 18, 0, true, true),
                ("05_bw_girl_stacked_3d_date_chrome", PathBuf::from(r"C:\Users\rshre\OneDrive\Desktop\imresizer-resize-Screenshot 2026-12-06 163907.png"), 1, 0, 122, 42, 34, 0, true, true),
            ];

            for (tag, path, layout, style, scale_pct, x_pct, y_pct, depth_z, show_date, fx_off) in cases {
                if !path.is_file() {
                    continue;
                }
                let Some((p_bgra, pw, ph)) =
                    crate::video_wallpaper::load_static_image_bgra(&path.to_string_lossy(), 1920, 1080)
                else {
                    continue;
                };
                let mut pan = analyze_photo_bgra(&p_bgra, pw, ph);
                if let Some(ref mp) = model_path {
                    if mp.is_file() {
                        if let Ok((luma, dw, dh)) = crate::ai_depth::infer_neural_depth_sync(mp, &p_bgra, pw, ph) {
                            pan.apply_external_depth_map(&luma, dw, dh);
                        }
                    }
                }
                let mut c = SpatialUserControls::default();
                c.clock_layout = layout;
                c.clock_style = style;
                c.clock_scale_pct = scale_pct;
                c.clock_x_pct = x_pct;
                c.clock_y_pct = y_pct;
                c.clock_depth_z = depth_z;
                c.clock_date_enabled = show_date;
                c.show_now_playing = false;
                c.fx_off = fx_off;
                let qz = pan.resolved_quiet_zone(&c);
                let clk_hi = render_spatial_depth_clock_v3_bgra(
                    1920,
                    1080,
                    "9:35",
                    if show_date { "Thursday, 10 December" } else { "" },
                    "",
                    &qz,
                    c.clock_style,
                    c.clock_layout,
                    c.clock_scale_pct,
                )
                .unwrap();
                renderer
                    .upload_scene(&dev, &ctx, &p_bgra, pw, ph, &pan, Some((&clk_hi, 1920, 1080)))
                    .unwrap();
                let img = render_offscreen_bgra(
                    &dev, &ctx, &mut renderer, &pan, &c, 1920, 1080, 2.2, (0.30, 0.44), (0.28, 0.44), 0.25,
                );
                write_ppm_bgra(&out_dir.join(format!("{tag}.ppm")), &img, 1920, 1080);
                eprintln!(
                    "Phase3 {tag}: art={} layout={} z={} qz=({:.2},{:.2}) plane={:.2} ov={}",
                    pan.effective_clock_art(&c).display_name(),
                    layout,
                    depth_z,
                    qz.center_x,
                    qz.center_y,
                    qz.clock_depth_plane,
                    qz.has_foreground_overlap,
                );
            }
        }
    }

    #[test]
    fn smart_auto_director_curates_distinct_layouts_fonts_and_remix_slots() {
        let gw = 64usize;
        let gh = 36usize;
        let n = gw * gh;

        // 1. Asymmetric right-side portrait -> Stacked on open left side (pos=1)
        let mut depth_asym = vec![0.10f32; n];
        for y in 0..gh {
            for x in (gw * 62 / 100)..gw {
                if y >= gh * 12 / 100 {
                    depth_asym[y * gw + x] = 0.88;
                }
            }
        }
        let rgb_warm = vec![200u8, 150, 110].repeat(n);
        let grad_low = vec![0.02f32; n];
        let metrics_sun = SpatialSceneMetrics {
            mean_lum: 0.45,
            dark_frac: 0.12,
            bright_frac: 0.20,
            contrast_span: 0.50,
            mean_grad: 0.03,
            low_detail_frac: 0.55,
            sky_frac: 0.30,
            water_frac: 0.02,
            neon_frac: 0.0,
            emissive_frac: 0.02,
            flow_frac: 0.05,
            depth_contrast: 0.65,
        };
        let looks_asym = solve_auto_director_looks(
            &depth_asym,
            &rgb_warm,
            &grad_low,
            0.52,
            SpatialArchetype::SunlitNature,
            &metrics_sun,
            ClockArtMaterial::LiquidMarble,
            gw,
            gh,
        );
        assert_eq!(looks_asym[0].layout, 1, "Asymmetric portrait must pick Stacked layout");
        assert_eq!(looks_asym[0].pos, 1, "Clock must sit on cleaner Left side");
        assert_eq!(looks_asym[0].font_style, 1, "Warm sunlit photo should pick Editorial Serif");
        assert_ne!(looks_asym[0].layout, looks_asym[1].layout);
        assert_ne!(looks_asym[1].layout, looks_asym[2].layout);
        assert_ne!(looks_asym[0].layout, looks_asym[2].layout);
        assert_ne!(looks_asym[0].art, looks_asym[1].art);

        // 2. Centered tall tower/peak splitting left & right flanks -> Split layout + Tech font on nocturnal neon
        let mut depth_center = vec![0.10f32; n];
        for y in 0..gh {
            for x in (gw * 36 / 100)..(gw * 64 / 100) {
                if y >= gh * 8 / 100 {
                    depth_center[y * gw + x] = 0.90;
                }
            }
        }
        let rgb_neon = vec![24u8, 42, 95].repeat(n);
        let metrics_neon = SpatialSceneMetrics {
            mean_lum: 0.18,
            dark_frac: 0.62,
            bright_frac: 0.08,
            contrast_span: 0.72,
            mean_grad: 0.06,
            low_detail_frac: 0.40,
            sky_frac: 0.10,
            water_frac: 0.02,
            neon_frac: 0.05,
            emissive_frac: 0.08,
            flow_frac: 0.05,
            depth_contrast: 0.70,
        };
        let looks_center = solve_auto_director_looks(
            &depth_center,
            &rgb_neon,
            &grad_low,
            0.52,
            SpatialArchetype::NocturnalNeon,
            &metrics_neon,
            ClockArtMaterial::NeonGlass,
            gw,
            gh,
        );
        assert_eq!(looks_center[0].layout, 2, "Tall centered subject must pick Split layout");
        assert_eq!(looks_center[0].font_style, 2, "Nocturnal neon must pick Tech font");
    }

    #[test]
    fn spatial_transition_subject_sketch_and_all_styles_gpu_visual_test() {
        let (dev, ctx) = create_test_d3d11();
        let mut renderer = SpatialGpuRenderer::new(&dev).expect("SpatialGpuRenderer::new");

        // Scene A: Warm golden sunset sky & lake
        let (w, h) = (640u32, 360u32);
        let bgra_a = synthesize_fallback_twilight_photo_bgra(w, h);
        let an_a = analyze_photo_bgra(&bgra_a, w, h);

        // Scene B: Distinct foreground subject silhouette (high-contrast armored figure with crisp edges)
        // over a bright teal-cyan sky backdrop so Subject Sketch stages are unmistakably clear.
        let mut bgra_b = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            let fy = y as f32 / h as f32;
            for x in 0..w {
                let fx = x as f32 / w as f32;
                let dx = (fx - 0.50) / 0.16;
                let dy = (fy - 0.56) / 0.36;
                let in_body = (dx * dx + dy * dy) < 1.0 && fy > 0.24;
                let hdx = (fx - 0.50) / 0.085;
                let hdy = (fy - 0.22) / 0.12;
                let in_head = (hdx * hdx + hdy * hdy) < 1.0;
                let (r, g, b) = if in_body || in_head {
                    // Crisp stylized crimson + ivory-gold diagonal armor stripes for strong ink line-art
                    let stripe = ((x + y) / 14) % 2 == 0;
                    if stripe {
                        (218u8, 48u8, 62u8)
                    } else {
                        (242u8, 224u8, 178u8)
                    }
                } else {
                    // Deep teal-to-aqua sky + distant horizon
                    let rr = (18.0 + fy * 32.0) as u8;
                    let gg = (95.0 + (1.0 - fy) * 95.0) as u8;
                    let bb = (138.0 + (1.0 - fy) * 98.0) as u8;
                    (rr, gg, bb)
                };
                let idx = ((y * w + x) * 4) as usize;
                bgra_b[idx] = b;
                bgra_b[idx + 1] = g;
                bgra_b[idx + 2] = r;
                bgra_b[idx + 3] = 255;
            }
        }
        let mut an_b = analyze_photo_bgra(&bgra_b, w, h);
        // Inject exact bimodal foreground depth matching the subject silhouette (simulating AI Depth)
        let mut ext_d = vec![28u8; (w * h) as usize];
        for y in 0..h {
            let fy = y as f32 / h as f32;
            for x in 0..w {
                let fx = x as f32 / w as f32;
                let dx = (fx - 0.50) / 0.16;
                let dy = (fy - 0.56) / 0.36;
                let hdx = (fx - 0.50) / 0.085;
                let hdy = (fy - 0.22) / 0.12;
                if ((dx * dx + dy * dy) < 1.0 && fy > 0.24) || (hdx * hdx + hdy * hdy) < 1.0 {
                    ext_d[(y * w + x) as usize] = 235;
                }
            }
        }
        an_b.apply_external_depth_map(&ext_d, w, h);
        let (fg_th, has_subj) = compute_subject_transition_params(&an_b);
        assert!(has_subj > 0.5, "Bimodal subject scene must detect distinct foreground subject");
        assert!(fg_th > 0.20 && fg_th < 0.88, "Foreground threshold must sit cleanly between fg & bg: {fg_th}");

        let ctrl = SpatialUserControls {
            fx_off: true,
            clock_enabled: false,
            ..SpatialUserControls::default()
        };

        // Helper: render single exact frame at given transition progress without advancing simulation
        let render_at_frac = |r: &mut SpatialGpuRenderer, an: &SpatialSceneAnalysis, frac: f32| -> Vec<u8> {
            r.set_transition_progress_for_test(frac);
            let rt_desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let st_desc = D3D11_TEXTURE2D_DESC {
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..rt_desc
            };
            let mut rt_tex = None;
            let mut rtv = None;
            let mut st_tex = None;
            unsafe {
                dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_tex)).unwrap();
                let rt_tex = rt_tex.unwrap();
                dev.CreateRenderTargetView(&rt_tex, None, Some(&mut rtv)).unwrap();
                let rtv = rtv.unwrap();
                dev.CreateTexture2D(&st_desc, None, Some(&mut st_tex)).unwrap();
                let st_tex = st_tex.unwrap();
                r.render_display_only_to_rtv(
                    &ctx, &rtv, w, h, an, &ctrl, 1.0, 0.016, (0.5, 0.5), (0.5, 0.5), 0.0, 0.0,
                );
                ctx.CopyResource(&st_tex, &rt_tex);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&st_tex, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).unwrap();
                let mut out = vec![0u8; (w * h * 4) as usize];
                let row_bytes = (w * 4) as usize;
                for y in 0..h as usize {
                    let src = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
                    std::ptr::copy_nonoverlapping(src, out.as_mut_ptr().add(y * row_bytes), row_bytes);
                }
                ctx.Unmap(&st_tex, 0);
                out
            }
        };

        let mad = |a: &[u8], b: &[u8]| -> f32 {
            let sum: u64 = a.iter().zip(b.iter()).map(|(&x, &y)| x.abs_diff(y) as u64).sum();
            sum as f32 / a.len().max(1) as f32
        };

        // 1. Test Style 1 (Subject Sketch — 2-beat ink + accent diagonal fill + 4-shard diamond split)
        renderer.upload_scene(&dev, &ctx, &bgra_a, w, h, &an_a, None).unwrap();
        assert!(!renderer.is_transition_active());
        renderer
            .upload_scene_with_transition(&dev, &ctx, &bgra_b, w, h, &an_b, None, Some(1))
            .unwrap();
        assert!(renderer.is_transition_active());
        assert_eq!(renderer.active_transition_style(), 1);

        let f_start = render_at_frac(&mut renderer, &an_b, 0.0);
        let f_s1 = render_at_frac(&mut renderer, &an_b, 0.24);
        let f_s2 = render_at_frac(&mut renderer, &an_b, 0.45);
        let f_s3 = render_at_frac(&mut renderer, &an_b, 0.72);
        let f_end = render_at_frac(&mut renderer, &an_b, 1.0);

        // Every stage must visibly evolve cleanly from start -> sketch -> diagonal fill -> 4-shard split -> end
        assert!(mad(&f_start, &f_s1) > 2.5, "Stage 1 must draw foreground ink sketch over old scene");
        assert!(mad(&f_s1, &f_s2) > 2.5, "Stage 2 must fill subject with diagonal color bands");
        assert!(mad(&f_s2, &f_s3) > 8.0, "Stage 3 must open behind-subject 4-shard diamond split");
        assert!(mad(&f_s3, &f_end) > 8.0, "Stage 4 must finish revealing full new background");

        // Stepping past duration must automatically drop prev_photo_srv (0 permanent VRAM overhead!)
        renderer.set_transition_progress_for_test(1.0);
        let _ = render_offscreen_bgra(
            &dev, &ctx, &mut renderer, &an_b, &ctrl, w, h, 2.5, (0.5, 0.5), (0.5, 0.5), 0.0,
        );
        assert!(
            !renderer.is_transition_active() && renderer.prev_photo_srv.is_none(),
            "prev_photo_srv must be dropped immediately after transition finishes"
        );

        // 2. Test Auto (Smart) zero-repeat resolution + trigger_preview_transition + ALL styles 2..=8
        let first_auto = resolve_effective_transition_style(0, &an_b, true, 0);
        let second_auto = resolve_effective_transition_style(0, &an_b, true, first_auto);
        assert!((1..=6).contains(&first_auto));
        assert_ne!(first_auto, second_auto, "Auto (Smart) must never repeat the same transition back-to-back");
        assert!(renderer.trigger_preview_transition(&dev, &an_b, 2), "Preview button must start Ink Wash transition");
        assert!(renderer.is_transition_active() && renderer.active_transition_style() == 2);

        for style in 2u8..=7 {
            renderer.upload_scene(&dev, &ctx, &bgra_a, w, h, &an_a, None).unwrap();
            renderer
                .upload_scene_with_transition(&dev, &ctx, &bgra_b, w, h, &an_b, None, Some(style))
                .unwrap();
            assert!(renderer.is_transition_active(), "style {style} must start active");
            let mid = render_at_frac(&mut renderer, &an_b, 0.48);
            let done = render_at_frac(&mut renderer, &an_b, 1.0);
            assert!(mad(&mid, &done) > 4.0, "style {style} midpoint must visibly differ from final frame");
        }
        renderer.upload_scene(&dev, &ctx, &bgra_a, w, h, &an_a, None).unwrap();
        renderer
            .upload_scene_with_transition(&dev, &ctx, &bgra_b, w, h, &an_b, None, Some(8))
            .unwrap();
        assert!(!renderer.is_transition_active(), "style 8 (Instant) must skip transition cleanly");

        // 3. Optional real-photo + synthetic keyframe visual export for ALL signature effects!
        if let Ok(out_dir) = std::env::var("AUTUMN_TRANSITION_OUT") {
            let out_dir = PathBuf::from(out_dir);
            let _ = std::fs::create_dir_all(&out_dir);
            write_ppm_bgra(&out_dir.join("synth_s1_24_sketch.ppm"), &f_s1, w, h);
            write_ppm_bgra(&out_dir.join("synth_s1_45_diagfill.ppm"), &f_s2, w, h);
            write_ppm_bgra(&out_dir.join("synth_s1_72_4shard.ppm"), &f_s3, w, h);

            let p_a = PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\jupiter.jpg");
            let p_b = PathBuf::from(r"C:\Users\rshre\OneDrive\Pictures\varka_hero_art.jpg");
            let model_path = PathBuf::from(r"C:\Users\rshre\OneDrive\Desktop\develper\Autumn8K\TaskbarHider\Models\depth_anything_v2_small_q8.onnx");
            if p_a.is_file() && p_b.is_file() {
                if let (Some((ra, raw, rah)), Some((rb, rbw, rbh))) = (
                    crate::video_wallpaper::load_static_image_bgra(&p_a.to_string_lossy(), 1280, 720),
                    crate::video_wallpaper::load_static_image_bgra(&p_b.to_string_lossy(), 1280, 720),
                ) {
                    let ana = analyze_photo_bgra(&ra, raw, rah);
                    let mut anb = analyze_photo_bgra(&rb, rbw, rbh);
                    if model_path.is_file() {
                        if let Ok((luma, dw, dh)) =
                            crate::ai_depth::infer_neural_depth_sync(&model_path, &rb, rbw, rbh)
                        {
                            anb.apply_external_depth_map(&luma, dw, dh);
                        }
                    }
                    let (rw, rh) = (1280u32, 720u32);
                    let mut real_r = SpatialGpuRenderer::new(&dev).unwrap();
                    let rt_desc = D3D11_TEXTURE2D_DESC {
                        Width: rw,
                        Height: rh,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                        CPUAccessFlags: 0,
                        MiscFlags: 0,
                    };
                    let st_desc = D3D11_TEXTURE2D_DESC {
                        Usage: D3D11_USAGE_STAGING,
                        BindFlags: 0,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                        ..rt_desc
                    };
                    let mut rt_tex = None;
                    let mut rtv = None;
                    let mut st_tex = None;
                    unsafe {
                        dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_tex)).unwrap();
                        let rt_tex = rt_tex.unwrap();
                        dev.CreateRenderTargetView(&rt_tex, None, Some(&mut rtv)).unwrap();
                        let rtv = rtv.unwrap();
                        dev.CreateTexture2D(&st_desc, None, Some(&mut st_tex)).unwrap();
                        let st_tex = st_tex.unwrap();

                        let dump_style_frames = |rr: &mut SpatialGpuRenderer, style: u8, shots: &[(&str, f32)]| {
                            rr.upload_scene(&dev, &ctx, &ra, raw, rah, &ana, None).unwrap();
                            rr.upload_scene_with_transition(&dev, &ctx, &rb, rbw, rbh, &anb, None, Some(style)).unwrap();
                            for &(tag, frac) in shots {
                                rr.set_transition_progress_for_test(frac);
                                rr.render_display_only_to_rtv(
                                    &ctx, &rtv, rw, rh, &anb, &ctrl, 1.0, 0.016, (0.5, 0.5), (0.5, 0.5), 0.0, 0.0,
                                );
                                ctx.CopyResource(&st_tex, &rt_tex);
                                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                                ctx.Map(&st_tex, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).unwrap();
                                let mut out = vec![0u8; (rw * rh * 4) as usize];
                                let row_bytes = (rw * 4) as usize;
                                for y in 0..rh as usize {
                                    let src = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
                                    std::ptr::copy_nonoverlapping(src, out.as_mut_ptr().add(y * row_bytes), row_bytes);
                                }
                                ctx.Unmap(&st_tex, 0);
                                write_ppm_bgra(&out_dir.join(format!("{tag}.ppm")), &out, rw, rh);
                            }
                        };

                        dump_style_frames(&mut real_r, 1, &[
                            ("real_s1_24_sketch", 0.24),
                            ("real_s1_45_diagslash", 0.45),
                            ("real_s1_72_4shard", 0.72),
                        ]);
                        dump_style_frames(&mut real_r, 2, &[("real_s2_50_inkwash", 0.50)]);
                        dump_style_frames(&mut real_r, 3, &[("real_s3_48_prismshatter", 0.48)]);
                        dump_style_frames(&mut real_r, 4, &[("real_s4_44_katanaslice", 0.44)]);
                        dump_style_frames(&mut real_r, 5, &[("real_s5_52_liquidripple", 0.52)]);
                    }
                }
            }
        }
    }
}
