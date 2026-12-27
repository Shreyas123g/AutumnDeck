//! 6 Flagship Bespoke Direct2D Desktop Widget Families (18 Curated Finishes across all 22 widgets).
//!
//! 100% original, copyright-safe, zero-AI-slop implementations of iconic visual design languages:
//! 1. **Organic Tonal Expressive** — 12-lobe scalloped flower shapes, split two-tone pills, live
//!    undulating sine-wave music scrubber, wallpaper-synced OKLab tonal pairs.
//! 2. **True Liquid Glass** — optical frosted glass translucency, razor-thin 1px bright specular
//!    bevels, minimal white typography & hairline gauges matching AutumnDeck's Liquid Glass Docks.
//! 3. **Overdrop Minimal** — weightless borderless floating typography + AMOLED pitch-black &
//!    matte paper-white architectural cards with crisp thin geometric icons & live sparklines.
//! 4. **Clean Modular Bento** — native-OS squircle bento cards with generous padding, calm Soft
//!    Matte Dark, Crisp Ceramic Light, and Adaptive Slate surfaces, clean X-Panel & dual rings.
//! 5. **Field Console Hardware** — anodized aluminum, studio graphite & field olive hardware
//!    chassis, milled rotary dials, physical beveled keycaps, recessed OLEDs & live analog VU meter.
//! 6. **Chrono LCD 1984** — authentic vector 7-segment digits with faint unlit ghost `88:88`
//!    segments, micro boxed LCD badges, segmented LCD level bars, Reflective Olive / EL Ice / Amber.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Factory, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LAYER_PARAMETERS1,
    D2D1_LINE_JOIN_ROUND, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_EXTRA_BOLD, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{AppConfig, ClockAlign, ClockElemId, ClockElemTransform};
use crate::desktop_widgets::{
    begin_elem_xf_slot, end_elem_xf_slot, make_resolved_tf_named, make_resolved_tf_single_line,
    AppTileDrawItem, ClockElemBox, ElemXfGuard, WidgetHitZone, PT_TO_PX,
};
use crate::dot_matrix_widgets::{day_of_year_info, dot_anim_time_secs, query_system_power};
use crate::horology_pbr::{lunar_phase_0_to_1, rgb_u32};
use crate::system_media::{BtDeviceKind, CcSnapshot, MediaSnapshot};
use crate::taskbar_styler::VizSnapshot;
use crate::theme::{resolve_palette_for, u32_to_rgb};
use crate::widgets_extra::{
    audio_switcher_layout, days_in_month_pub, first_weekday_of_month_pub,
    pomodoro_button_layout, quote_for_category, resolve_world_clock_slots, search_engine_name,
    ExtFontStyle, ExtRuntimeState, ExtWidgetId,
};
use crate::widgets_phase2::cc_tile_pos;

// ============================================================================
// 1. PUBLIC ENUMS & METADATA
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FlagshipFamily {
    ExpressiveTonal,
    LiquidGlass,
    OverdropMinimal,
    ModularBento,
    FieldConsole,
    ChronoLcd,
}

#[allow(dead_code)]
impl FlagshipFamily {
    pub const ALL: [FlagshipFamily; 6] = [
        FlagshipFamily::ExpressiveTonal,
        FlagshipFamily::LiquidGlass,
        FlagshipFamily::OverdropMinimal,
        FlagshipFamily::ModularBento,
        FlagshipFamily::FieldConsole,
        FlagshipFamily::ChronoLcd,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FlagshipFamily::ExpressiveTonal => "Organic Tonal Expressive",
            FlagshipFamily::LiquidGlass => "True Liquid Glass",
            FlagshipFamily::OverdropMinimal => "Overdrop Minimal",
            FlagshipFamily::ModularBento => "Clean Modular Bento",
            FlagshipFamily::FieldConsole => "Field Console Hardware",
            FlagshipFamily::ChronoLcd => "Chrono LCD 1984",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            FlagshipFamily::ExpressiveTonal => "Organic Tonal",
            FlagshipFamily::LiquidGlass => "Liquid Glass",
            FlagshipFamily::OverdropMinimal => "Overdrop Minimal",
            FlagshipFamily::ModularBento => "Modular Bento",
            FlagshipFamily::FieldConsole => "Field Console",
            FlagshipFamily::ChronoLcd => "Chrono LCD",
        }
    }

    pub fn folder_subtitle(self) -> &'static str {
        match self {
            FlagshipFamily::ExpressiveTonal => "Scalloped flower dial, wavy scrubber & wallpaper tonal pills",
            FlagshipFamily::LiquidGlass => "Optical frosted blur, 1px specular rim & crisp glass dials",
            FlagshipFamily::OverdropMinimal => "Borderless floating type, AMOLED black & hairline sparklines",
            FlagshipFamily::ModularBento => "Calm matte dark, ceramic light & native squircle bento cards",
            FlagshipFamily::FieldConsole => "Anodized aluminum, rotary dials, keycaps & live analog VU",
            FlagshipFamily::ChronoLcd => "Vector 7-segment ghost LCD, EL ice glow & retro badges",
        }
    }

    pub fn themes(self) -> &'static [FlagshipTheme] {
        match self {
            FlagshipFamily::ExpressiveTonal => &[
                FlagshipTheme::ExpressiveWallpaper,
                FlagshipTheme::ExpressiveSageClay,
                FlagshipTheme::ExpressiveDeepDark,
            ],
            FlagshipFamily::LiquidGlass => &[
                FlagshipTheme::GlassClearFrosted,
                FlagshipTheme::GlassSmokedObsidian,
                FlagshipTheme::GlassWallpaperTint,
            ],
            FlagshipFamily::OverdropMinimal => &[
                FlagshipTheme::OverdropBorderless,
                FlagshipTheme::OverdropAmoled,
                FlagshipTheme::OverdropPaperWhite,
            ],
            FlagshipFamily::ModularBento => &[
                FlagshipTheme::BentoMatteDark,
                FlagshipTheme::BentoCeramicLight,
                FlagshipTheme::BentoAdaptiveSlate,
            ],
            FlagshipFamily::FieldConsole => &[
                FlagshipTheme::ConsoleAluminum,
                FlagshipTheme::ConsoleGraphite,
                FlagshipTheme::ConsoleOlive,
            ],
            FlagshipFamily::ChronoLcd => &[
                FlagshipTheme::LcdOliveReflective,
                FlagshipTheme::LcdIceBacklight,
                FlagshipTheme::LcdStealthAmber,
            ],
        }
    }

    pub fn search_keywords(self) -> &'static str {
        match self {
            FlagshipFamily::ExpressiveTonal => "organic tonal expressive material m3 flower scalloped sage clay wavy wallpaper pastel",
            FlagshipFamily::LiquidGlass => "true liquid glass frosted translucent blur clear smoked specular",
            FlagshipFamily::OverdropMinimal => "overdrop minimal borderless transparent amoled pitch black paper white sparkline clean",
            FlagshipFamily::ModularBento => "clean modular bento squircle matte dark ceramic light slate oneui iwidgets",
            FlagshipFamily::FieldConsole => "field console hardware braun synth aluminum graphite olive rotary keycap vu analog",
            FlagshipFamily::ChronoLcd => "chrono lcd 1984 retro casio digital 7 segment ghost olive ice backlight amber",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FlagshipTheme {
    // 01 — Organic Tonal Expressive
    ExpressiveWallpaper,
    ExpressiveSageClay,
    ExpressiveDeepDark,
    // 02 — True Liquid Glass
    GlassClearFrosted,
    GlassSmokedObsidian,
    GlassWallpaperTint,
    // 03 — Overdrop Minimal
    OverdropBorderless,
    OverdropAmoled,
    OverdropPaperWhite,
    // 04 — Clean Modular Bento
    BentoMatteDark,
    BentoCeramicLight,
    BentoAdaptiveSlate,
    // 05 — Field Console Hardware
    ConsoleAluminum,
    ConsoleGraphite,
    ConsoleOlive,
    // 06 — Chrono LCD 1984
    LcdOliveReflective,
    LcdIceBacklight,
    LcdStealthAmber,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FlagshipClockVariant {
    Primary,
    Secondary,
}

#[allow(dead_code)]
impl FlagshipTheme {
    pub const ALL: [FlagshipTheme; 18] = [
        FlagshipTheme::ExpressiveWallpaper,
        FlagshipTheme::ExpressiveSageClay,
        FlagshipTheme::ExpressiveDeepDark,
        FlagshipTheme::GlassClearFrosted,
        FlagshipTheme::GlassSmokedObsidian,
        FlagshipTheme::GlassWallpaperTint,
        FlagshipTheme::OverdropBorderless,
        FlagshipTheme::OverdropAmoled,
        FlagshipTheme::OverdropPaperWhite,
        FlagshipTheme::BentoMatteDark,
        FlagshipTheme::BentoCeramicLight,
        FlagshipTheme::BentoAdaptiveSlate,
        FlagshipTheme::ConsoleAluminum,
        FlagshipTheme::ConsoleGraphite,
        FlagshipTheme::ConsoleOlive,
        FlagshipTheme::LcdOliveReflective,
        FlagshipTheme::LcdIceBacklight,
        FlagshipTheme::LcdStealthAmber,
    ];

    pub fn idx(self) -> usize {
        match self {
            FlagshipTheme::ExpressiveWallpaper => 0,
            FlagshipTheme::ExpressiveSageClay => 1,
            FlagshipTheme::ExpressiveDeepDark => 2,
            FlagshipTheme::GlassClearFrosted => 3,
            FlagshipTheme::GlassSmokedObsidian => 4,
            FlagshipTheme::GlassWallpaperTint => 5,
            FlagshipTheme::OverdropBorderless => 6,
            FlagshipTheme::OverdropAmoled => 7,
            FlagshipTheme::OverdropPaperWhite => 8,
            FlagshipTheme::BentoMatteDark => 9,
            FlagshipTheme::BentoCeramicLight => 10,
            FlagshipTheme::BentoAdaptiveSlate => 11,
            FlagshipTheme::ConsoleAluminum => 12,
            FlagshipTheme::ConsoleGraphite => 13,
            FlagshipTheme::ConsoleOlive => 14,
            FlagshipTheme::LcdOliveReflective => 15,
            FlagshipTheme::LcdIceBacklight => 16,
            FlagshipTheme::LcdStealthAmber => 17,
        }
    }

    pub fn from_idx(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }

    pub fn family(self) -> FlagshipFamily {
        match self {
            FlagshipTheme::ExpressiveWallpaper
            | FlagshipTheme::ExpressiveSageClay
            | FlagshipTheme::ExpressiveDeepDark => FlagshipFamily::ExpressiveTonal,
            FlagshipTheme::GlassClearFrosted
            | FlagshipTheme::GlassSmokedObsidian
            | FlagshipTheme::GlassWallpaperTint => FlagshipFamily::LiquidGlass,
            FlagshipTheme::OverdropBorderless
            | FlagshipTheme::OverdropAmoled
            | FlagshipTheme::OverdropPaperWhite => FlagshipFamily::OverdropMinimal,
            FlagshipTheme::BentoMatteDark
            | FlagshipTheme::BentoCeramicLight
            | FlagshipTheme::BentoAdaptiveSlate => FlagshipFamily::ModularBento,
            FlagshipTheme::ConsoleAluminum
            | FlagshipTheme::ConsoleGraphite
            | FlagshipTheme::ConsoleOlive => FlagshipFamily::FieldConsole,
            FlagshipTheme::LcdOliveReflective
            | FlagshipTheme::LcdIceBacklight
            | FlagshipTheme::LcdStealthAmber => FlagshipFamily::ChronoLcd,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            FlagshipTheme::ExpressiveWallpaper => "expressive_wallpaper",
            FlagshipTheme::ExpressiveSageClay => "expressive_sage_clay",
            FlagshipTheme::ExpressiveDeepDark => "expressive_deep_dark",
            FlagshipTheme::GlassClearFrosted => "liquid_glass_clear",
            FlagshipTheme::GlassSmokedObsidian => "liquid_glass_smoked",
            FlagshipTheme::GlassWallpaperTint => "liquid_glass_wallpaper",
            FlagshipTheme::OverdropBorderless => "overdrop_borderless",
            FlagshipTheme::OverdropAmoled => "overdrop_amoled",
            FlagshipTheme::OverdropPaperWhite => "overdrop_paper_white",
            FlagshipTheme::BentoMatteDark => "bento_matte_dark",
            FlagshipTheme::BentoCeramicLight => "bento_ceramic_light",
            FlagshipTheme::BentoAdaptiveSlate => "bento_adaptive_slate",
            FlagshipTheme::ConsoleAluminum => "console_aluminum",
            FlagshipTheme::ConsoleGraphite => "console_graphite",
            FlagshipTheme::ConsoleOlive => "console_olive",
            FlagshipTheme::LcdOliveReflective => "chrono_lcd_olive",
            FlagshipTheme::LcdIceBacklight => "chrono_lcd_ice",
            FlagshipTheme::LcdStealthAmber => "chrono_lcd_amber",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FlagshipTheme::ExpressiveWallpaper => "Tonal · Wallpaper Sync",
            FlagshipTheme::ExpressiveSageClay => "Tonal · Sage & Clay",
            FlagshipTheme::ExpressiveDeepDark => "Tonal · Deep Forest",
            FlagshipTheme::GlassClearFrosted => "Liquid Glass · Clear",
            FlagshipTheme::GlassSmokedObsidian => "Liquid Glass · Smoked",
            FlagshipTheme::GlassWallpaperTint => "Liquid Glass · Tinted",
            FlagshipTheme::OverdropBorderless => "Overdrop · Borderless",
            FlagshipTheme::OverdropAmoled => "Overdrop · AMOLED Black",
            FlagshipTheme::OverdropPaperWhite => "Overdrop · Paper White",
            FlagshipTheme::BentoMatteDark => "Bento · Matte Dark",
            FlagshipTheme::BentoCeramicLight => "Bento · Ceramic Light",
            FlagshipTheme::BentoAdaptiveSlate => "Bento · Sky Slate",
            FlagshipTheme::ConsoleAluminum => "Console · Anodized Silver",
            FlagshipTheme::ConsoleGraphite => "Console · Studio Graphite",
            FlagshipTheme::ConsoleOlive => "Console · Field Olive",
            FlagshipTheme::LcdOliveReflective => "Chrono LCD · Classic Olive",
            FlagshipTheme::LcdIceBacklight => "Chrono LCD · Ice Backlight",
            FlagshipTheme::LcdStealthAmber => "Chrono LCD · Stealth Amber",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            FlagshipTheme::ExpressiveWallpaper => "Live wallpaper OKLab tonal surfaces • Scalloped & wavy forms",
            FlagshipTheme::ExpressiveSageClay => "Warm sage, cream & terracotta clay • Flat sculpted shapes",
            FlagshipTheme::ExpressiveDeepDark => "Deep charcoal-sage with soft mint & peach tonal accents",
            FlagshipTheme::GlassClearFrosted => "Crystal frosted optical glass • 1px specular rim & pure white",
            FlagshipTheme::GlassSmokedObsidian => "Smoked dark translucent glass • Razor silver rim & crisp type",
            FlagshipTheme::GlassWallpaperTint => "Wallpaper-tinted frosted glass • Seamless desktop harmony",
            FlagshipTheme::OverdropBorderless => "Weightless floating typography • Zero card box over wallpaper",
            FlagshipTheme::OverdropAmoled => "Pure #08090B AMOLED black • Hairline geometric line art",
            FlagshipTheme::OverdropPaperWhite => "Crisp matte cotton paper • Editorial carbon ink & vermilion dot",
            FlagshipTheme::BentoMatteDark => "Soft matte dark #1B1D22 • Native squircle cards & calm blue",
            FlagshipTheme::BentoCeramicLight => "Crisp ceramic off-white #F7F8FA • Crimson & slate accents",
            FlagshipTheme::BentoAdaptiveSlate => "Muted sky-slate architectural card • Clean crisp typography",
            FlagshipTheme::ConsoleAluminum => "Bead-blasted anodized aluminum • Signal-orange keycaps & VU",
            FlagshipTheme::ConsoleGraphite => "Matte studio graphite chassis • Rotary dials & recessed OLED",
            FlagshipTheme::ConsoleOlive => "Field olive hardware chassis • Warm cream & orange controls",
            FlagshipTheme::LcdOliveReflective => "Reflective sage-olive glass • Unlit ghost 88:88 7-segment LCD",
            FlagshipTheme::LcdIceBacklight => "Electroluminescent ice-cyan LCD • Crisp glowing segments",
            FlagshipTheme::LcdStealthAmber => "Inverted stealth amber LCD • High-contrast dark retro face",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            FlagshipTheme::ExpressiveWallpaper => "Auto-Tint",
            FlagshipTheme::ExpressiveSageClay => "Sage",
            FlagshipTheme::ExpressiveDeepDark => "Deep",
            FlagshipTheme::GlassClearFrosted => "Frosted",
            FlagshipTheme::GlassSmokedObsidian => "Smoked",
            FlagshipTheme::GlassWallpaperTint => "Tinted",
            FlagshipTheme::OverdropBorderless => "Floating",
            FlagshipTheme::OverdropAmoled => "AMOLED",
            FlagshipTheme::OverdropPaperWhite => "Paper",
            FlagshipTheme::BentoMatteDark => "Matte",
            FlagshipTheme::BentoCeramicLight => "Ceramic",
            FlagshipTheme::BentoAdaptiveSlate => "Slate",
            FlagshipTheme::ConsoleAluminum => "Silver",
            FlagshipTheme::ConsoleGraphite => "Graphite",
            FlagshipTheme::ConsoleOlive => "Olive",
            FlagshipTheme::LcdOliveReflective => "Olive LCD",
            FlagshipTheme::LcdIceBacklight => "EL Ice",
            FlagshipTheme::LcdStealthAmber => "Amber",
        }
    }

    pub fn default_colors(self) -> (u32, u32, u32) {
        // (accent_rgb, fg_rgb, bg_rgb)
        match self {
            FlagshipTheme::ExpressiveWallpaper => (0xC96E4B, 0x1E2A22, 0xDCE7DA),
            FlagshipTheme::ExpressiveSageClay => (0xD97D5C, 0x1F2E24, 0xD7E6D4),
            FlagshipTheme::ExpressiveDeepDark => (0xF2B39B, 0xF3F2EC, 0x1E2421),
            FlagshipTheme::GlassClearFrosted => (0xFFFFFF, 0xFFFFFF, 0x263240),
            FlagshipTheme::GlassSmokedObsidian => (0xE6EEF8, 0xFFFFFF, 0x141820),
            FlagshipTheme::GlassWallpaperTint => (0xF5D08A, 0xFFFFFF, 0x222C38),
            FlagshipTheme::OverdropBorderless => (0xE25238, 0xFFFFFF, 0x121418),
            FlagshipTheme::OverdropAmoled => (0xE25238, 0xF6F7F9, 0x08090B),
            FlagshipTheme::OverdropPaperWhite => (0xD84830, 0x141518, 0xF6F6F4),
            FlagshipTheme::BentoMatteDark => (0x3B82F6, 0xF4F6FA, 0x1B1D22),
            FlagshipTheme::BentoCeramicLight => (0xDC4C46, 0x171A21, 0xF7F8FA),
            FlagshipTheme::BentoAdaptiveSlate => (0x60A5FA, 0xF8FAFC, 0x223859),
            FlagshipTheme::ConsoleAluminum => (0xF25A1C, 0x232529, 0xE6E4DF),
            FlagshipTheme::ConsoleGraphite => (0xF25A1C, 0xECECE8, 0x25262A),
            FlagshipTheme::ConsoleOlive => (0xF25A1C, 0xEFECE2, 0x262E28),
            FlagshipTheme::LcdOliveReflective => (0xC83E2B, 0x191F18, 0xB7C0A7),
            FlagshipTheme::LcdIceBacklight => (0x67FCF4, 0x7DFEF7, 0x122938),
            FlagshipTheme::LcdStealthAmber => (0xFFA424, 0xFFB03A, 0x14110E),
        }
    }

    pub fn is_light(self) -> bool {
        matches!(
            self,
            FlagshipTheme::ExpressiveWallpaper
                | FlagshipTheme::ExpressiveSageClay
                | FlagshipTheme::OverdropPaperWhite
                | FlagshipTheme::BentoCeramicLight
                | FlagshipTheme::ConsoleAluminum
                | FlagshipTheme::LcdOliveReflective
        )
    }

    pub fn is_glass(self) -> bool {
        matches!(self.family(), FlagshipFamily::LiquidGlass)
    }

    pub fn is_borderless(self) -> bool {
        matches!(self, FlagshipTheme::OverdropBorderless)
    }
}

// ============================================================================
// 2. RESOLVED COLOR PALETTES (INCLUDING LIVE OKLAB WALLPAPER SYNC)
// ============================================================================

#[derive(Clone, Copy, Debug)]
pub struct FlagshipPalette {
    pub theme: FlagshipTheme,
    pub family: FlagshipFamily,
    pub bg: D2D1_COLOR_F,
    pub bg2: D2D1_COLOR_F,       // Secondary tonal half (Expressive split / Bento subtle / Console recess)
    pub bg3: D2D1_COLOR_F,       // Tertiary container / pill / bezel
    pub border: D2D1_COLOR_F,
    pub top_rim: D2D1_COLOR_F,
    pub shadow: D2D1_COLOR_F,
    pub fg: D2D1_COLOR_F,
    pub fg_on_bg2: D2D1_COLOR_F,
    pub muted: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub accent2: D2D1_COLOR_F,
    pub accent_fg: D2D1_COLOR_F,
    pub track: D2D1_COLOR_F,
    pub ghost: D2D1_COLOR_F,     // Faint unlit LCD segments or recessed hairline
}

#[inline]
fn blend_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let (ar, ag, ab) = u32_to_rgb(a);
    let (br, bg, bb) = u32_to_rgb(b);
    let r = (ar as f32 * (1.0 - t) + br as f32 * t).round().clamp(0.0, 255.0) as u32;
    let g = (ag as f32 * (1.0 - t) + bg as f32 * t).round().clamp(0.0, 255.0) as u32;
    let bl = (ab as f32 * (1.0 - t) + bb as f32 * t).round().clamp(0.0, 255.0) as u32;
    (r << 16) | (g << 8) | bl
}

#[inline]
fn rgba_u32(rgb: u32, alpha: f32) -> D2D1_COLOR_F {
    rgb_u32(rgb, alpha.clamp(0.0, 1.0))
}

#[derive(Clone, Copy, Debug)]
pub struct FlagshipStyleOpts {
    pub show_plate: bool,
    pub glass_alpha: u8,
    pub default_glass_alpha: u8,
    pub rim_alpha: u8,
    pub default_rim_alpha: u8,
    pub rim_width_tenths: u8,
    pub corner_radius: u8,
    pub default_corner_radius: u8,
    pub custom_accent: Option<u32>,
    pub custom_text: Option<u32>,
    pub custom_bg: Option<u32>,
}

impl FlagshipStyleOpts {
    #[inline]
    pub fn resolve_radius(self, default_px: f32, max_px: f32, s: f32) -> f32 {
        let r_px = if self.corner_radius != self.default_corner_radius {
            self.corner_radius as f32
        } else {
            default_px
        };
        (r_px * s).min(max_px).max(0.0)
    }

    #[inline]
    pub fn rim_mul(self) -> f32 {
        if self.rim_width_tenths == 12 {
            1.0
        } else {
            (self.rim_width_tenths as f32 / 12.0).clamp(0.4, 2.8)
        }
    }

    #[inline]
    pub fn has_custom_surface(self) -> bool {
        self.custom_bg.is_some() || self.glass_alpha != self.default_glass_alpha
    }
}

#[inline]
fn pick_font<'a>(custom: &'a str, fallback: &'a str) -> &'a str {
    let t = custom.trim();
    if t.is_empty() { fallback } else { t }
}

#[inline]
fn ext_font_style_name(style: ExtFontStyle, family_default: &'static str) -> &'static str {
    match style {
        ExtFontStyle::DefaultSans => family_default,
        ExtFontStyle::EditorialSerif => "Georgia",
        ExtFontStyle::CondensedBold => "Morganite",
        ExtFontStyle::CyberMono => "Consolas",
        ExtFontStyle::CalligraphyScript => "Tuesday Night",
        ExtFontStyle::GeometricBold => "Metropolis",
    }
}

impl FlagshipPalette {
    pub fn apply_opts(&mut self, opts: FlagshipStyleOpts) {
        if let Some(c_rgb) = opts.custom_accent {
            let (r, g, b) = u32_to_rgb(c_rgb);
            let luma = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
            self.accent = rgba_u32(c_rgb, 0.98);
            self.accent2 = rgba_u32(
                if luma > 0.56 {
                    blend_rgb(c_rgb, 0x181C22, 0.24)
                } else {
                    blend_rgb(c_rgb, 0xFFFFFF, 0.26)
                },
                0.94,
            );
            self.accent_fg = if luma > 0.56 {
                rgba_u32(0x14181D, 0.98)
            } else {
                rgba_u32(0xFFFDF8, 0.98)
            };
        }
        if let Some(t_rgb) = opts.custom_text {
            self.fg = rgba_u32(t_rgb, self.fg.a.max(0.95));
            self.muted = rgba_u32(t_rgb, self.muted.a.clamp(0.54, 0.80));
            self.fg_on_bg2 = rgba_u32(t_rgb, self.fg_on_bg2.a.max(0.95));
            self.ghost = rgba_u32(t_rgb, self.ghost.a.clamp(0.08, 0.14));
        }
        if let Some(b_rgb) = opts.custom_bg {
            let (r, g, b) = u32_to_rgb(b_rgb);
            let luma = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
            let base_a = if self.bg.a < 0.05 { 0.86 } else { self.bg.a };
            self.bg = rgba_u32(b_rgb, base_a);
            let alt = if luma > 0.52 {
                blend_rgb(b_rgb, 0x000000, 0.12)
            } else {
                blend_rgb(b_rgb, 0xFFFFFF, 0.12)
            };
            let alt3 = if luma > 0.52 {
                blend_rgb(b_rgb, 0x000000, 0.06)
            } else {
                blend_rgb(b_rgb, 0xFFFFFF, 0.18)
            };
            match self.family {
                FlagshipFamily::FieldConsole => {
                    self.bg3 = rgba_u32(alt3, self.bg3.a.max(0.92));
                }
                FlagshipFamily::ChronoLcd => {
                    self.bg2 = rgba_u32(b_rgb, self.bg2.a.max(0.95));
                    self.bg = rgba_u32(blend_rgb(b_rgb, 0x0E1012, 0.72), 0.99);
                }
                _ => {
                    self.bg2 = rgba_u32(alt, self.bg2.a.max(0.24));
                    self.bg3 = rgba_u32(alt3, self.bg3.a.max(0.24));
                }
            }
        }
        if opts.glass_alpha != opts.default_glass_alpha {
            let g = opts.glass_alpha as f32;
            let d = opts.default_glass_alpha.max(1) as f32;
            let scale_a = |orig_a: f32| -> f32 {
                if orig_a <= 0.01 && g <= 4.0 {
                    return 0.0;
                }
                let base = orig_a.max(0.18);
                if g <= d {
                    (base * (g / d)).clamp(0.03, 0.99)
                } else {
                    let t = ((g - d) / (180.0 - d).max(1.0)).clamp(0.0, 1.0);
                    (base + (0.99 - base) * t).clamp(0.03, 0.99)
                }
            };
            self.bg.a = scale_a(self.bg.a);
            if !matches!(self.family, FlagshipFamily::FieldConsole) {
                self.bg2.a = scale_a(self.bg2.a);
            }
            if matches!(self.family, FlagshipFamily::ExpressiveTonal | FlagshipFamily::LiquidGlass) {
                self.bg3.a = scale_a(self.bg3.a);
            }
        }
        if opts.rim_alpha != opts.default_rim_alpha {
            let r = opts.rim_alpha as f32;
            let d = opts.default_rim_alpha.max(1) as f32;
            let scale_r = |orig_a: f32| -> f32 {
                if r <= 1.0 {
                    return 0.0;
                }
                if r <= d {
                    (orig_a * (r / d)).clamp(0.0, 0.95)
                } else {
                    let t = ((r - d) / (255.0 - d).max(1.0)).clamp(0.0, 1.0);
                    (orig_a.max(0.18) + (0.92 - orig_a.max(0.18)) * t).clamp(0.0, 0.95)
                }
            };
            self.border.a = scale_r(self.border.a);
            self.top_rim.a = scale_r(self.top_rim.a);
        }
    }

    pub fn resolve_styled(
        theme: FlagshipTheme,
        cfg: &AppConfig,
        match_wp: bool,
        opts: FlagshipStyleOpts,
    ) -> Self {
        let mut pal = Self::resolve(theme, cfg, match_wp, None);
        pal.apply_opts(opts);
        pal
    }

    pub fn resolve(
        theme: FlagshipTheme,
        cfg: &AppConfig,
        match_wp: bool,
        custom_accent: Option<u32>,
    ) -> Self {
        let use_wp = match_wp
            || matches!(
                theme,
                FlagshipTheme::ExpressiveWallpaper
                    | FlagshipTheme::GlassWallpaperTint
                    | FlagshipTheme::BentoAdaptiveSlate
            );
        let wp_pal = if use_wp {
            Some(resolve_palette_for(cfg, true))
        } else {
            None
        };
        let wp_accent = wp_pal
            .map(|p| crate::theme::rgb_to_u32(p.accent))
            .unwrap_or_else(|| theme.default_colors().0);
        let wp_sec = wp_pal
            .map(|p| {
                let s1 = p.swatches[1];
                if s1 != 0 && s1 != wp_accent {
                    s1
                } else {
                    crate::theme::rgb_to_u32(p.accent_light)
                }
            })
            .unwrap_or(0x7EA48A);
        let wp_glass = wp_pal
            .map(|p| crate::theme::rgb_to_u32(p.glass_top))
            .unwrap_or(0x1B2532);
        let wp_light = wp_pal
            .map(|p| crate::theme::rgb_to_u32(p.accent_light))
            .unwrap_or(wp_accent);
        let wp_deep = wp_pal
            .map(|p| crate::theme::rgb_to_u32(p.accent_deep))
            .unwrap_or(wp_glass);

        let family = theme.family();
        let mut pal = match theme {
            FlagshipTheme::ExpressiveWallpaper => {
                let soft_a = blend_rgb(0xF2EFE8, wp_sec, 0.24);
                let soft_b = blend_rgb(0xEDE6DC, wp_accent, 0.34);
                let soft_c = blend_rgb(0xEFECE4, wp_accent, 0.14);
                let deep_ink = blend_rgb(0x161E19, wp_sec, 0.18);
                let bold_acc = blend_rgb(wp_accent, 0xB85636, 0.22);
                Self {
                    theme,
                    family,
                    bg: rgba_u32(soft_a, 0.98),
                    bg2: rgba_u32(soft_b, 0.98),
                    bg3: rgba_u32(soft_c, 0.98),
                    border: rgba_u32(deep_ink, 0.08),
                    top_rim: rgba_u32(0xFFFFFF, 0.40),
                    shadow: rgba_u32(0x121814, 0.16),
                    fg: rgba_u32(deep_ink, 0.96),
                    fg_on_bg2: rgba_u32(deep_ink, 0.95),
                    muted: rgba_u32(deep_ink, 0.56),
                    accent: rgba_u32(bold_acc, 0.98),
                    accent2: rgba_u32(blend_rgb(wp_sec, 0x4E6E58, 0.40), 0.95),
                    accent_fg: rgba_u32(0xFAF8F3, 0.98),
                    track: rgba_u32(deep_ink, 0.14),
                    ghost: rgba_u32(deep_ink, 0.09),
                }
            }
            FlagshipTheme::ExpressiveSageClay => Self {
                theme,
                family,
                bg: rgba_u32(0xF6EFE0, 0.99),        // Warm cream primary
                bg2: rgba_u32(0xDE9274, 0.99),       // Terracotta clay split half
                bg3: rgba_u32(0xD5E5D1, 0.99),       // Soft misty sage flower
                border: rgba_u32(0x213328, 0.08),
                top_rim: rgba_u32(0xFFFFFF, 0.45),
                shadow: rgba_u32(0x1B261E, 0.16),
                fg: rgba_u32(0x1E2E24, 0.96),
                fg_on_bg2: rgba_u32(0xFFF9F2, 0.97),
                muted: rgba_u32(0x4E5E53, 0.78),
                accent: rgba_u32(0xD46B49, 0.99),    // Bold terracotta
                accent2: rgba_u32(0x5E4568, 0.98),   // Deep plum secondary
                accent_fg: rgba_u32(0xFFFDF8, 0.98),
                track: rgba_u32(0x1E2E24, 0.14),
                ghost: rgba_u32(0x1E2E24, 0.08),
            },
            FlagshipTheme::ExpressiveDeepDark => Self {
                theme,
                family,
                bg: rgba_u32(0x1E2421, 0.98),
                bg2: rgba_u32(0x2B342F, 0.98),
                bg3: rgba_u32(0x242C28, 0.98),
                border: rgba_u32(0xA8D5BA, 0.14),
                top_rim: rgba_u32(0xD8F2E2, 0.14),
                shadow: rgba_u32(0x000000, 0.42),
                fg: rgba_u32(0xF3F2EC, 0.96),
                fg_on_bg2: rgba_u32(0xF3F2EC, 0.96),
                muted: rgba_u32(0xB4C4BA, 0.68),
                accent: rgba_u32(0xF2B39B, 0.98),    // Soft peach
                accent2: rgba_u32(0xA8D5BA, 0.98),   // Soft mint
                accent_fg: rgba_u32(0x19211D, 0.98),
                track: rgba_u32(0xF3F2EC, 0.14),
                ghost: rgba_u32(0xF3F2EC, 0.08),
            },
            FlagshipTheme::GlassClearFrosted => Self {
                theme,
                family,
                bg: rgba_u32(0x1E2632, 0.44),
                bg2: rgba_u32(0xFFFFFF, 0.16),
                bg3: rgba_u32(0xFFFFFF, 0.24),
                border: rgba_u32(0xFFFFFF, 0.42),
                top_rim: rgba_u32(0xFFFFFF, 0.72),
                shadow: rgba_u32(0x060A12, 0.30),
                fg: rgba_u32(0xFFFFFF, 0.98),
                fg_on_bg2: rgba_u32(0xFFFFFF, 0.98),
                muted: rgba_u32(0xEDF3FA, 0.84),
                accent: rgba_u32(0xFFFFFF, 0.98),
                accent2: rgba_u32(0xB8DCFF, 0.94),
                accent_fg: rgba_u32(0x121822, 0.98),
                track: rgba_u32(0xFFFFFF, 0.24),
                ghost: rgba_u32(0xFFFFFF, 0.12),
            },
            FlagshipTheme::GlassSmokedObsidian => Self {
                theme,
                family,
                bg: rgba_u32(0x12161E, 0.56),
                bg2: rgba_u32(0x1B222E, 0.52),
                bg3: rgba_u32(0xFFFFFF, 0.12),
                border: rgba_u32(0xFFFFFF, 0.24),
                top_rim: rgba_u32(0xFFFFFF, 0.44),
                shadow: rgba_u32(0x000000, 0.38),
                fg: rgba_u32(0xFFFFFF, 0.96),
                fg_on_bg2: rgba_u32(0xFFFFFF, 0.96),
                muted: rgba_u32(0xD4DCE8, 0.68),
                accent: rgba_u32(0xF0F4FA, 0.96),
                accent2: rgba_u32(0x9BC6FA, 0.92),
                accent_fg: rgba_u32(0x10141C, 0.96),
                track: rgba_u32(0xFFFFFF, 0.18),
                ghost: rgba_u32(0xFFFFFF, 0.08),
            },
            FlagshipTheme::GlassWallpaperTint => {
                let tint = blend_rgb(0x1B2532, wp_accent, 0.36);
                Self {
                    theme,
                    family,
                    bg: rgba_u32(tint, 0.34),
                    bg2: rgba_u32(blend_rgb(tint, 0xFFFFFF, 0.18), 0.26),
                    bg3: rgba_u32(0xFFFFFF, 0.18),
                    border: rgba_u32(blend_rgb(0xFFFFFF, wp_accent, 0.25), 0.40),
                    top_rim: rgba_u32(0xFFFFFF, 0.58),
                    shadow: rgba_u32(0x060A10, 0.28),
                    fg: rgba_u32(0xFFFFFF, 0.96),
                    fg_on_bg2: rgba_u32(0xFFFFFF, 0.96),
                    muted: rgba_u32(0xEEF4FA, 0.74),
                    accent: rgba_u32(blend_rgb(0xFFFFFF, wp_accent, 0.38), 0.96),
                    accent2: rgba_u32(0xFFFFFF, 0.88),
                    accent_fg: rgba_u32(0x121820, 0.96),
                    track: rgba_u32(0xFFFFFF, 0.22),
                    ghost: rgba_u32(0xFFFFFF, 0.10),
                }
            }
            FlagshipTheme::OverdropBorderless => Self {
                theme,
                family,
                bg: rgba_u32(0x000000, 0.0),
                bg2: rgba_u32(0xFFFFFF, 0.08),
                bg3: rgba_u32(0xFFFFFF, 0.10),
                border: rgba_u32(0xFFFFFF, 0.22),
                top_rim: rgba_u32(0xFFFFFF, 0.0),
                shadow: rgba_u32(0x000000, 0.52),
                fg: rgba_u32(0xFFFFFF, 0.98),
                fg_on_bg2: rgba_u32(0xFFFFFF, 0.96),
                muted: rgba_u32(0xE6E9F0, 0.68),
                accent: rgba_u32(0xE25238, 0.98),    // Vermilion signature dot
                accent2: rgba_u32(0xFFFFFF, 0.88),
                accent_fg: rgba_u32(0xFFFFFF, 0.98),
                track: rgba_u32(0xFFFFFF, 0.24),
                ghost: rgba_u32(0xFFFFFF, 0.12),
            },
            FlagshipTheme::OverdropAmoled => Self {
                theme,
                family,
                bg: rgba_u32(0x08090B, 0.99),
                bg2: rgba_u32(0x111317, 0.99),
                bg3: rgba_u32(0x16191F, 0.99),
                border: rgba_u32(0x282C34, 0.95),
                top_rim: rgba_u32(0xFFFFFF, 0.08),
                shadow: rgba_u32(0x000000, 0.50),
                fg: rgba_u32(0xF6F7FA, 0.96),
                fg_on_bg2: rgba_u32(0xF6F7FA, 0.96),
                muted: rgba_u32(0x8C929E, 0.82),
                accent: rgba_u32(0xE25238, 0.98),
                accent2: rgba_u32(0xD8DDE6, 0.92),
                accent_fg: rgba_u32(0xFFFFFF, 0.98),
                track: rgba_u32(0xFFFFFF, 0.16),
                ghost: rgba_u32(0xFFFFFF, 0.08),
            },
            FlagshipTheme::OverdropPaperWhite => Self {
                theme,
                family,
                bg: rgba_u32(0xF6F6F4, 0.99),
                bg2: rgba_u32(0xECECE8, 0.99),
                bg3: rgba_u32(0xE4E3DE, 0.99),
                border: rgba_u32(0xD8D7D0, 0.95),
                top_rim: rgba_u32(0xFFFFFF, 0.72),
                shadow: rgba_u32(0x000000, 0.16),
                fg: rgba_u32(0x141518, 0.96),
                fg_on_bg2: rgba_u32(0x141518, 0.96),
                muted: rgba_u32(0x666870, 0.84),
                accent: rgba_u32(0xD84830, 0.98),
                accent2: rgba_u32(0x282B30, 0.92),
                accent_fg: rgba_u32(0xFFFFFF, 0.98),
                track: rgba_u32(0x141518, 0.14),
                ghost: rgba_u32(0x141518, 0.08),
            },
            FlagshipTheme::BentoMatteDark => Self {
                theme,
                family,
                bg: rgba_u32(0x1B1D22, 0.98),
                bg2: rgba_u32(0x262932, 0.98),
                bg3: rgba_u32(0x2D313B, 0.98),
                border: rgba_u32(0xFFFFFF, 0.08),
                top_rim: rgba_u32(0xFFFFFF, 0.12),
                shadow: rgba_u32(0x000000, 0.36),
                fg: rgba_u32(0xF4F6FA, 0.96),
                fg_on_bg2: rgba_u32(0xF4F6FA, 0.96),
                muted: rgba_u32(0x9098A6, 0.82),
                accent: rgba_u32(0x3B82F6, 0.98),
                accent2: rgba_u32(0x64748B, 0.92),
                accent_fg: rgba_u32(0xFFFFFF, 0.98),
                track: rgba_u32(0xFFFFFF, 0.14),
                ghost: rgba_u32(0xFFFFFF, 0.08),
            },
            FlagshipTheme::BentoCeramicLight => Self {
                theme,
                family,
                bg: rgba_u32(0xF7F8FA, 0.99),
                bg2: rgba_u32(0xEBEEF3, 0.99),
                bg3: rgba_u32(0xE2E6EE, 0.99),
                border: rgba_u32(0x171A21, 0.08),
                top_rim: rgba_u32(0xFFFFFF, 0.84),
                shadow: rgba_u32(0x0E1624, 0.14),
                fg: rgba_u32(0x171A21, 0.96),
                fg_on_bg2: rgba_u32(0x171A21, 0.96),
                muted: rgba_u32(0x667082, 0.84),
                accent: rgba_u32(0xDC4C46, 0.98),    // Clean coral-crimson
                accent2: rgba_u32(0x5B7696, 0.96),   // Calm slate-blue rings
                accent_fg: rgba_u32(0xFFFFFF, 0.98),
                track: rgba_u32(0x171A21, 0.12),
                ghost: rgba_u32(0x171A21, 0.07),
            },
            FlagshipTheme::BentoAdaptiveSlate => {
                let slate = blend_rgb(0x213654, wp_accent, 0.18);
                let slate2 = blend_rgb(0x2B4468, wp_accent, 0.22);
                Self {
                    theme,
                    family,
                    bg: rgba_u32(slate, 0.98),
                    bg2: rgba_u32(slate2, 0.98),
                    bg3: rgba_u32(0xFFFFFF, 0.13),
                    border: rgba_u32(0xFFFFFF, 0.12),
                    top_rim: rgba_u32(0xFFFFFF, 0.20),
                    shadow: rgba_u32(0x08101C, 0.34),
                    fg: rgba_u32(0xF8FAFC, 0.97),
                    fg_on_bg2: rgba_u32(0xF8FAFC, 0.97),
                    muted: rgba_u32(0xB8CBE2, 0.82),
                    accent: rgba_u32(blend_rgb(0x60A5FA, wp_accent, 0.35), 0.98),
                    accent2: rgba_u32(0xE2ECF8, 0.92),
                    accent_fg: rgba_u32(0x0F172A, 0.98),
                    track: rgba_u32(0xFFFFFF, 0.18),
                    ghost: rgba_u32(0xFFFFFF, 0.10),
                }
            }
            FlagshipTheme::ConsoleAluminum => Self {
                theme,
                family,
                bg: rgba_u32(0xE6E4DF, 0.99),        // Bead-blasted aluminum
                bg2: rgba_u32(0x17191B, 0.99),       // Recessed OLED cavity
                bg3: rgba_u32(0xD7D4CC, 0.99),       // Milled keycap well
                border: rgba_u32(0x9E9B92, 0.65),
                top_rim: rgba_u32(0xFFFFFF, 0.82),
                shadow: rgba_u32(0x141517, 0.22),
                fg: rgba_u32(0x222428, 0.96),        // Engraved dark legend
                fg_on_bg2: rgba_u32(0xEBF2EA, 0.96), // Crisp OLED readout
                muted: rgba_u32(0x686A70, 0.88),
                accent: rgba_u32(0xF25A1C, 0.99),    // Braun / OP-1 Signal Orange
                accent2: rgba_u32(0x1C65D1, 0.98),   // Industrial Cobalt
                accent_fg: rgba_u32(0xFFFBF8, 0.98),
                track: rgba_u32(0x222428, 0.16),
                ghost: rgba_u32(0xEBF2EA, 0.14),
            },
            FlagshipTheme::ConsoleGraphite => Self {
                theme,
                family,
                bg: rgba_u32(0x25262A, 0.99),        // Matte studio graphite
                bg2: rgba_u32(0x101214, 0.99),       // Recessed OLED screen
                bg3: rgba_u32(0x313339, 0.99),       // Keycap surface
                border: rgba_u32(0x4A4D56, 0.72),
                top_rim: rgba_u32(0xFFFFFF, 0.16),
                shadow: rgba_u32(0x000000, 0.44),
                fg: rgba_u32(0xECECE8, 0.95),
                fg_on_bg2: rgba_u32(0xE8F6EE, 0.96),
                muted: rgba_u32(0x9598A0, 0.84),
                accent: rgba_u32(0xF25A1C, 0.99),    // Signal Orange
                accent2: rgba_u32(0xE2A81A, 0.98),   // Studio Ochre
                accent_fg: rgba_u32(0xFFFBF8, 0.98),
                track: rgba_u32(0xFFFFFF, 0.14),
                ghost: rgba_u32(0xE8F6EE, 0.12),
            },
            FlagshipTheme::ConsoleOlive => Self {
                theme,
                family,
                bg: rgba_u32(0x27302A, 0.99),        // Field olive chassis
                bg2: rgba_u32(0x111613, 0.99),       // Recessed OLED cavity
                bg3: rgba_u32(0x343F37, 0.99),       // Tactile keycap
                border: rgba_u32(0x4E5C52, 0.72),
                top_rim: rgba_u32(0xE6F2E8, 0.15),
                shadow: rgba_u32(0x000000, 0.42),
                fg: rgba_u32(0xEFECE2, 0.95),
                fg_on_bg2: rgba_u32(0xF5EBD0, 0.96),
                muted: rgba_u32(0x9BA89E, 0.84),
                accent: rgba_u32(0xF25A1C, 0.99),
                accent2: rgba_u32(0xD8C078, 0.96),
                accent_fg: rgba_u32(0xFFFBF8, 0.98),
                track: rgba_u32(0xEFECE2, 0.15),
                ghost: rgba_u32(0xF5EBD0, 0.12),
            },
            FlagshipTheme::LcdOliveReflective => Self {
                theme,
                family,
                bg: rgba_u32(0x1B1D1F, 0.99),        // Outer watch bezel
                bg2: rgba_u32(0xB8C1A8, 0.99),       // Reflective olive LCD glass
                bg3: rgba_u32(0xA6B096, 0.99),       // Inner LCD recessed band
                border: rgba_u32(0x3C4046, 0.90),
                top_rim: rgba_u32(0xFFFFFF, 0.14),
                shadow: rgba_u32(0x000000, 0.42),
                fg: rgba_u32(0x181E17, 0.94),        // Crisp LCD segment ink
                fg_on_bg2: rgba_u32(0x181E17, 0.94),
                muted: rgba_u32(0x2B3329, 0.68),
                accent: rgba_u32(0xC83C28, 0.96),    // Casio hairline crimson stripe
                accent2: rgba_u32(0x2068A8, 0.94),   // Casio hairline blue badge
                accent_fg: rgba_u32(0xF6F7F2, 0.98),
                track: rgba_u32(0x181E17, 0.15),
                ghost: rgba_u32(0x181E17, 0.095),    // Authentic unlit 88:88 ghost
            },
            FlagshipTheme::LcdIceBacklight => Self {
                theme,
                family,
                bg: rgba_u32(0x14181E, 0.99),        // Outer matte bezel
                bg2: rgba_u32(0x112A3A, 0.99),       // EL Ice-blue backlit glass
                bg3: rgba_u32(0x173649, 0.99),
                border: rgba_u32(0x38586E, 0.82),
                top_rim: rgba_u32(0x7CFDF5, 0.24),
                shadow: rgba_u32(0x000000, 0.46),
                fg: rgba_u32(0x78FEF6, 0.96),        // Glowing EL cyan segments
                fg_on_bg2: rgba_u32(0x78FEF6, 0.96),
                muted: rgba_u32(0x78FEF6, 0.56),
                accent: rgba_u32(0x4DF3E8, 0.98),
                accent2: rgba_u32(0xF8D462, 0.92),
                accent_fg: rgba_u32(0x0D1E28, 0.98),
                track: rgba_u32(0x78FEF6, 0.16),
                ghost: rgba_u32(0x78FEF6, 0.085),
            },
            FlagshipTheme::LcdStealthAmber => Self {
                theme,
                family,
                bg: rgba_u32(0x0E0D0C, 0.99),        // Matte obsidian bezel
                bg2: rgba_u32(0x17130E, 0.99),       // Inverted stealth LCD glass
                bg3: rgba_u32(0x211B13, 0.99),
                border: rgba_u32(0x463826, 0.85),
                top_rim: rgba_u32(0xFFA82E, 0.20),
                shadow: rgba_u32(0x000000, 0.48),
                fg: rgba_u32(0xFFA82E, 0.96),        // High-contrast amber segments
                fg_on_bg2: rgba_u32(0xFFA82E, 0.96),
                muted: rgba_u32(0xFFA82E, 0.58),
                accent: rgba_u32(0xFF6B2B, 0.98),
                accent2: rgba_u32(0xFFD074, 0.92),
                accent_fg: rgba_u32(0x16110C, 0.98),
                track: rgba_u32(0xFFA82E, 0.16),
                ghost: rgba_u32(0xFFA82E, 0.085),
            },
        };

        if match_wp
            && !matches!(
                theme,
                FlagshipTheme::ExpressiveWallpaper
                    | FlagshipTheme::GlassWallpaperTint
                    | FlagshipTheme::BentoAdaptiveSlate
            )
        {
            let (ar, ag, ab) = u32_to_rgb(wp_accent);
            let acc_luma = (0.299 * ar as f32 + 0.587 * ag as f32 + 0.114 * ab as f32) / 255.0;
            let acc_fg = if acc_luma > 0.56 {
                rgba_u32(0x14181D, 0.98)
            } else {
                rgba_u32(0xFFFDF8, 0.98)
            };
            let blend_d2d = |base: D2D1_COLOR_F, target_rgb: u32, t: f32| -> D2D1_COLOR_F {
                let (tr, tg, tb) = u32_to_rgb(target_rgb);
                let tf = t.clamp(0.0, 1.0);
                D2D1_COLOR_F {
                    r: base.r + ((tr as f32 / 255.0) - base.r) * tf,
                    g: base.g + ((tg as f32 / 255.0) - base.g) * tf,
                    b: base.b + ((tb as f32 / 255.0) - base.b) * tf,
                    a: base.a,
                }
            };
            let is_light_card = (0.299 * pal.bg.r + 0.587 * pal.bg.g + 0.114 * pal.bg.b) > 0.54;
            match theme {
                FlagshipTheme::ExpressiveSageClay => {
                    pal.bg = rgba_u32(blend_rgb(0xF6EFE0, wp_light, 0.28), pal.bg.a);
                    pal.bg2 = rgba_u32(blend_rgb(wp_accent, 0xE8D8C8, 0.18), pal.bg2.a);
                    pal.bg3 = rgba_u32(blend_rgb(0xEDF0EA, wp_sec, 0.34), pal.bg3.a);
                    pal.fg = rgba_u32(blend_rgb(0x1A221E, wp_deep, 0.32), pal.fg.a);
                    pal.fg_on_bg2 = acc_fg;
                    pal.muted = rgba_u32(blend_rgb(0x46524B, wp_deep, 0.28), pal.muted.a);
                    pal.border = rgba_u32(wp_deep, 0.16);
                    pal.accent = rgba_u32(wp_accent, 0.99);
                    pal.accent2 = rgba_u32(wp_sec, 0.98);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::ExpressiveDeepDark => {
                    pal.bg = rgba_u32(blend_rgb(0x181E1C, wp_glass, 0.42), pal.bg.a);
                    pal.bg2 = rgba_u32(blend_rgb(0x242C29, wp_deep, 0.48), pal.bg2.a);
                    pal.bg3 = rgba_u32(blend_rgb(0x1F2724, wp_accent, 0.26), pal.bg3.a);
                    pal.border = rgba_u32(wp_light, 0.28);
                    pal.top_rim = rgba_u32(wp_light, 0.24);
                    pal.fg = rgba_u32(blend_rgb(0xF3F2EC, wp_light, 0.14), pal.fg.a);
                    pal.fg_on_bg2 = pal.fg;
                    pal.accent = rgba_u32(blend_rgb(wp_accent, wp_light, 0.25), 0.98);
                    pal.accent2 = rgba_u32(wp_sec, 0.98);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::GlassClearFrosted | FlagshipTheme::GlassSmokedObsidian => {
                    let is_clear = theme == FlagshipTheme::GlassClearFrosted;
                    let tint_base = blend_rgb(if is_clear { 0x1E2632 } else { 0x12161E }, wp_accent, if is_clear { 0.46 } else { 0.38 });
                    pal.bg = rgba_u32(tint_base, if is_clear { 0.46 } else { 0.58 });
                    pal.bg2 = rgba_u32(blend_rgb(tint_base, wp_light, 0.26), if is_clear { 0.26 } else { 0.54 });
                    pal.bg3 = rgba_u32(blend_rgb(0xFFFFFF, wp_light, 0.34), if is_clear { 0.28 } else { 0.18 });
                    pal.border = rgba_u32(blend_rgb(0xFFFFFF, wp_light, 0.48), pal.border.a.max(0.38));
                    pal.top_rim = rgba_u32(blend_rgb(0xFFFFFF, wp_light, 0.34), pal.top_rim.a);
                    pal.accent = rgba_u32(blend_rgb(wp_accent, wp_light, 0.18), 0.98);
                    pal.accent2 = rgba_u32(wp_sec, 0.94);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::OverdropBorderless => {
                    pal.fg = rgba_u32(blend_rgb(0xFFFFFF, wp_light, 0.16), pal.fg.a);
                    pal.fg_on_bg2 = pal.fg;
                    pal.muted = rgba_u32(blend_rgb(0xE6E9F0, wp_light, 0.28), pal.muted.a);
                    pal.border = rgba_u32(wp_light, 0.36);
                    pal.bg2 = rgba_u32(wp_glass, 0.18);
                    pal.bg3 = rgba_u32(wp_accent, 0.20);
                    pal.accent = rgba_u32(wp_accent, 0.99);
                    pal.accent2 = rgba_u32(wp_sec, 0.94);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::OverdropAmoled => {
                    pal.bg = rgba_u32(blend_rgb(0x08090B, wp_glass, 0.26), pal.bg.a);
                    pal.bg2 = rgba_u32(blend_rgb(0x111317, wp_deep, 0.34), pal.bg2.a);
                    pal.bg3 = rgba_u32(blend_rgb(0x16191F, wp_accent, 0.24), pal.bg3.a);
                    pal.border = rgba_u32(blend_rgb(0x282C34, wp_accent, 0.42), 0.95);
                    pal.top_rim = rgba_u32(wp_light, 0.22);
                    pal.fg = rgba_u32(blend_rgb(0xF6F7FA, wp_light, 0.12), pal.fg.a);
                    pal.fg_on_bg2 = pal.fg;
                    pal.accent = rgba_u32(wp_accent, 0.99);
                    pal.accent2 = rgba_u32(wp_sec, 0.94);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::OverdropPaperWhite | FlagshipTheme::BentoCeramicLight => {
                    pal.bg = blend_d2d(pal.bg, wp_light, 0.22);
                    pal.bg2 = blend_d2d(pal.bg2, wp_light, 0.28);
                    pal.bg3 = blend_d2d(pal.bg3, wp_accent, 0.22);
                    pal.border = rgba_u32(blend_rgb(0x8A92A0, wp_accent, 0.45), 0.36);
                    pal.fg = rgba_u32(blend_rgb(0x14171D, wp_deep, 0.28), pal.fg.a);
                    pal.fg_on_bg2 = pal.fg;
                    pal.muted = rgba_u32(blend_rgb(0x5B6472, wp_deep, 0.26), pal.muted.a);
                    pal.accent = rgba_u32(wp_accent, 0.99);
                    pal.accent2 = rgba_u32(wp_sec, 0.96);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::BentoMatteDark => {
                    pal.bg = rgba_u32(blend_rgb(0x1B1D22, wp_glass, 0.42), pal.bg.a);
                    pal.bg2 = rgba_u32(blend_rgb(0x262932, wp_deep, 0.44), pal.bg2.a);
                    pal.bg3 = rgba_u32(blend_rgb(0x2D313B, wp_accent, 0.28), pal.bg3.a);
                    pal.border = rgba_u32(wp_light, 0.24);
                    pal.top_rim = rgba_u32(wp_light, 0.22);
                    pal.fg = rgba_u32(blend_rgb(0xF4F6FA, wp_light, 0.12), pal.fg.a);
                    pal.fg_on_bg2 = pal.fg;
                    pal.accent = rgba_u32(wp_accent, 0.99);
                    pal.accent2 = rgba_u32(wp_sec, 0.94);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::ConsoleAluminum
                | FlagshipTheme::ConsoleGraphite
                | FlagshipTheme::ConsoleOlive => {
                    if is_light_card {
                        pal.bg = blend_d2d(pal.bg, wp_light, 0.24);
                        pal.bg3 = blend_d2d(pal.bg3, wp_light, 0.28);
                        pal.fg = rgba_u32(blend_rgb(0x222428, wp_deep, 0.26), pal.fg.a);
                    } else {
                        pal.bg = blend_d2d(pal.bg, wp_glass, 0.40);
                        pal.bg3 = blend_d2d(pal.bg3, wp_deep, 0.42);
                        pal.fg = rgba_u32(blend_rgb(0xECECE8, wp_light, 0.12), pal.fg.a);
                    }
                    pal.bg2 = blend_d2d(pal.bg2, wp_deep, 0.34);
                    pal.fg_on_bg2 = rgba_u32(blend_rgb(0xECF5EE, wp_light, 0.38), 0.96);
                    pal.border = rgba_u32(blend_rgb(0x606870, wp_accent, 0.45), 0.78);
                    pal.top_rim = rgba_u32(blend_rgb(0xFFFFFF, wp_light, 0.35), pal.top_rim.a);
                    pal.accent = rgba_u32(wp_accent, 0.99);
                    pal.accent2 = rgba_u32(wp_sec, 0.96);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::LcdOliveReflective => {
                    pal.bg = rgba_u32(blend_rgb(0x1B1D1F, wp_glass, 0.34), pal.bg.a);
                    pal.bg2 = rgba_u32(blend_rgb(0xB8C1A8, wp_light, 0.34), pal.bg2.a);
                    pal.bg3 = rgba_u32(blend_rgb(0xA6B096, wp_light, 0.32), pal.bg3.a);
                    pal.border = rgba_u32(blend_rgb(0x3C4046, wp_accent, 0.42), 0.90);
                    pal.fg = rgba_u32(blend_rgb(0x181E17, wp_deep, 0.30), pal.fg.a);
                    pal.fg_on_bg2 = pal.fg;
                    pal.accent = rgba_u32(wp_accent, 0.98);
                    pal.accent2 = rgba_u32(wp_sec, 0.94);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::LcdIceBacklight | FlagshipTheme::LcdStealthAmber => {
                    pal.bg = rgba_u32(blend_rgb(0x111418, wp_glass, 0.36), pal.bg.a);
                    pal.bg2 = rgba_u32(blend_rgb(0x121C24, wp_deep, 0.56), pal.bg2.a);
                    pal.bg3 = rgba_u32(blend_rgb(0x182630, wp_deep, 0.50), pal.bg3.a);
                    pal.border = rgba_u32(blend_rgb(0x385060, wp_accent, 0.52), 0.86);
                    pal.top_rim = rgba_u32(wp_light, 0.30);
                    let glow_seg = blend_rgb(wp_light, 0xFFFFFF, 0.16);
                    pal.fg = rgba_u32(glow_seg, 0.96);
                    pal.fg_on_bg2 = pal.fg;
                    pal.muted = rgba_u32(glow_seg, 0.62);
                    pal.track = rgba_u32(glow_seg, 0.18);
                    pal.ghost = rgba_u32(glow_seg, 0.09);
                    pal.accent = rgba_u32(wp_accent, 0.99);
                    pal.accent2 = rgba_u32(wp_sec, 0.94);
                    pal.accent_fg = acc_fg;
                }
                FlagshipTheme::ExpressiveWallpaper
                | FlagshipTheme::GlassWallpaperTint
                | FlagshipTheme::BentoAdaptiveSlate => {}
            }
        }

        if let Some(c_rgb) = custom_accent {
            if c_rgb != 0 {
                pal.accent = rgba_u32(c_rgb, 0.98);
            }
        }
        pal
    }
}

// ============================================================================
// 3. SHARED DIRECT2D DRAWING & VECTOR GEOMETRY PRIMITIVES
// ============================================================================

#[inline]
unsafe fn solid(rt: &ID2D1RenderTarget, col: D2D1_COLOR_F) -> Option<ID2D1SolidColorBrush> {
    rt.CreateSolidColorBrush(&col, None).ok()
}

#[inline]
unsafe fn round_stroke(rt: &ID2D1RenderTarget) -> Option<ID2D1StrokeStyle> {
    let factory: ID2D1Factory = rt.GetFactory().ok()?;
    let props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        dashCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        miterLimit: 2.0,
        ..Default::default()
    };
    factory.CreateStrokeStyle(&props, None).ok()
}

#[inline]
unsafe fn draw_txt(
    rt: &ID2D1RenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
) {
    let tr_text = crate::i18n::tr(text);
    let wide: Vec<u16> = tr_text.encode_utf16().collect();
    rt.DrawText(
        &wide,
        tf,
        &rect,
        brush,
        D2D1_DRAW_TEXT_OPTIONS_CLIP,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

#[inline]
unsafe fn draw_txt_shadow(
    rt: &ID2D1RenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
    shadow_col: D2D1_COLOR_F,
    s: f32,
) {
    if shadow_col.a > 0.02 {
        if let Some(sh) = solid(rt, shadow_col) {
            let sr = D2D_RECT_F {
                left: rect.left,
                top: rect.top + 1.2 * s,
                right: rect.right,
                bottom: rect.bottom + 1.2 * s,
            };
            draw_txt(rt, text, tf, sr, &sh);
        }
    }
    draw_txt(rt, text, tf, rect, brush);
}

const FLAGSHIP_FALLBACK_SANS: &[PCWSTR] = &[
    w!("Segoe UI Variable Display"),
    w!("Segoe UI Variable Text"),
    w!("Segoe UI"),
];
const FLAGSHIP_FALLBACK_COND: &[PCWSTR] = &[w!("Bahnschrift"), w!("Segoe UI"), w!("Consolas")];
const FLAGSHIP_FALLBACK_MONO: &[PCWSTR] = &[w!("Cascadia Mono"), w!("Consolas"), w!("Segoe UI")];

fn fallbacks_for(family: &str) -> &'static [PCWSTR] {
    if family.eq_ignore_ascii_case("Consolas") || family.contains("Mono") {
        FLAGSHIP_FALLBACK_MONO
    } else if family.eq_ignore_ascii_case("Bahnschrift") {
        FLAGSHIP_FALLBACK_COND
    } else {
        FLAGSHIP_FALLBACK_SANS
    }
}

unsafe fn make_tf(
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    family: &str,
    pt: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    make_resolved_tf_single_line(
        dw,
        custom_fonts,
        family,
        fallbacks_for(family),
        (pt * PT_TO_PX).max(7.0),
        weight,
        align,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    )
}

unsafe fn make_tf_near(
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    family: &str,
    pt: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    make_resolved_tf_single_line(
        dw,
        custom_fonts,
        family,
        fallbacks_for(family),
        (pt * PT_TO_PX).max(7.0),
        weight,
        align,
        DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    )
}

/// Multi-line wrapping text format aligned from top (`NEAR`) for explicitly multi-line blocks
/// such as Daily Quote body copy.
unsafe fn make_tf_wrap(
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    family: &str,
    pt: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    make_resolved_tf_named(
        dw,
        custom_fonts,
        family,
        fallbacks_for(family),
        (pt * PT_TO_PX).max(7.0),
        weight,
        align,
        DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    )
}

#[inline]
fn rect_tuple(r: D2D_RECT_F) -> (f32, f32, f32, f32) {
    (r.left, r.top, r.right, r.bottom)
}

#[inline]
unsafe fn begin_xf(
    rt: &ID2D1RenderTarget,
    slot: usize,
    tr: ClockElemTransform,
    r: D2D_RECT_F,
    s: f32,
    out: &mut Option<&mut [ClockElemBox]>,
) -> ElemXfGuard {
    begin_elem_xf_slot(rt, slot, tr, rect_tuple(r), s, out)
}

#[inline]
fn elem_col(tr: ClockElemTransform, fallback: D2D1_COLOR_F) -> D2D1_COLOR_F {
    tr.color_rgb
        .map(|c| rgba_u32(c, fallback.a.max(0.92)))
        .unwrap_or(fallback)
}

#[inline]
fn elem_border(tr: ClockElemTransform, fallback: D2D1_COLOR_F) -> D2D1_COLOR_F {
    tr.border_rgb
        .map(|c| rgba_u32(c, fallback.a.max(0.85)))
        .unwrap_or(fallback)
}

#[inline]
fn elem_fs(tr: ClockElemTransform) -> f32 {
    (tr.font_scale_pct as f32 / 100.0).clamp(0.55, 1.85)
}

#[inline]
fn resolve_pal_with_card(
    theme: FlagshipTheme,
    cfg: &AppConfig,
    match_wp: bool,
    mut opts: FlagshipStyleOpts,
    tr_card: ClockElemTransform,
) -> (FlagshipPalette, FlagshipStyleOpts) {
    opts.show_plate = opts.show_plate && tr_card.visible;
    if let Some(bg_c) = tr_card.color_rgb {
        opts.custom_bg = Some(bg_c);
    }
    let mut pal = FlagshipPalette::resolve_styled(theme, cfg, match_wp, opts);
    if let Some(b_c) = tr_card.border_rgb {
        pal.border = rgba_u32(b_c, pal.border.a.max(0.85));
    }
    (pal, opts)
}

fn format_local_clock_strings(
    st: &windows::Win32::Foundation::SYSTEMTIME,
    use_24h: bool,
) -> (String, String, &'static str, String) {
    let (h_disp, ampm) = if use_24h {
        (st.wHour, String::new())
    } else {
        let h12 = match st.wHour % 12 {
            0 => 12,
            v => v,
        };
        (h12, if st.wHour >= 12 { "PM".to_string() } else { "AM".to_string() })
    };
    let time_str = format!("{:02}:{:02}", h_disp, st.wMinute);
    let day_name = crate::i18n::tr_weekday(st.wDayOfWeek);
    let m_short = crate::i18n::tr_month_short(st.wMonth as u32);
    let date_str = format!("{} {}", m_short, st.wDay);
    (time_str, ampm, day_name, date_str)
}

fn family_font(family: FlagshipFamily) -> &'static str {
    match family {
        FlagshipFamily::ExpressiveTonal => "Segoe UI Variable Display",
        FlagshipFamily::LiquidGlass => "Segoe UI Variable Display",
        FlagshipFamily::OverdropMinimal => "Segoe UI Variable Display",
        FlagshipFamily::ModularBento => "Segoe UI Variable Text",
        FlagshipFamily::FieldConsole => "Bahnschrift",
        FlagshipFamily::ChronoLcd => "Consolas",
    }
}

/// Draws a smooth 12-lobe scalloped flower silhouette (Organic Tonal Expressive).
unsafe fn draw_scalloped_flower(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    lobes: usize,
    amp: f32,
    fill: D2D1_COLOR_F,
    border: D2D1_COLOR_F,
    shadow: D2D1_COLOR_F,
    s: f32,
) {
    let Ok(factory) = rt.GetFactory() else { return };
    let steps = lobes * 12;
    let build_geo = |ox: f32, oy: f32| -> Option<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry> {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        for i in 0..=steps {
            let a = (i as f32 / steps as f32) * TAU - FRAC_PI_2;
            let r = radius * (1.0 - amp + amp * (lobes as f32 * a).cos());
            let pt = Vector2 {
                X: cx + ox + a.cos() * r,
                Y: cy + oy + a.sin() * r,
            };
            if i == 0 {
                sink.BeginFigure(pt, D2D1_FIGURE_BEGIN_FILLED);
            } else {
                sink.AddLine(pt);
            }
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        Some(geo)
    };

    if shadow.a > 0.01 {
        if let (Some(g_sh), Some(br_sh)) = (build_geo(0.0, 3.5 * s), solid(rt, shadow)) {
            rt.FillGeometry(&g_sh, &br_sh, None);
        }
    }
    if let (Some(geo), Some(br_fill)) = (build_geo(0.0, 0.0), solid(rt, fill)) {
        rt.FillGeometry(&geo, &br_fill, None);
        if border.a > 0.01 {
            if let Some(br_b) = solid(rt, border) {
                rt.DrawGeometry(&geo, &br_b, 1.0 * s, None);
            }
        }
    }
}

/// Draws a live undulating sine-wave progress scrubber (Organic Tonal Expressive).
unsafe fn draw_wavy_progress_line(
    rt: &ID2D1RenderTarget,
    x0: f32,
    x1: f32,
    cy: f32,
    progress: f32,
    phase: f32,
    amp: f32,
    wavelength: f32,
    thickness: f32,
    played_col: D2D1_COLOR_F,
    accent_col: D2D1_COLOR_F,
    track_col: D2D1_COLOR_F,
) {
    let Ok(factory) = rt.GetFactory() else { return };
    let stroke = round_stroke(rt);
    let w = (x1 - x0).max(8.0);
    let split_x = x0 + w * progress.clamp(0.0, 1.0);

    // Unplayed flat track on the right
    if split_x < x1 - 1.0 {
        if let Some(br_t) = solid(rt, track_col) {
            rt.DrawLine(
                Vector2 { X: split_x, Y: cy },
                Vector2 { X: x1, Y: cy },
                &br_t,
                thickness * 0.85,
                stroke.as_ref(),
            );
        }
    }

    // Played undulating wave on the left
    let wave_w = (split_x - x0).max(0.0);
    if wave_w > 2.0 {
        if let Ok(geo) = factory.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                let n = ((wave_w / 2.2).ceil() as usize).clamp(8, 120);
                for i in 0..=n {
                    let t = i as f32 / n as f32;
                    let px = x0 + wave_w * t;
                    let env = (t * 8.0).min(1.0) * ((1.0 - t) * 8.0).min(1.0);
                    let py = cy + ((px - x0) / wavelength.max(8.0) * TAU - phase).sin() * amp * env;
                    let pt = Vector2 { X: px, Y: py };
                    if i == 0 {
                        sink.BeginFigure(pt, D2D1_FIGURE_BEGIN_HOLLOW);
                    } else {
                        sink.AddLine(pt);
                    }
                }
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                let _ = sink.Close();
                if let Some(br_p) = solid(rt, played_col) {
                    rt.DrawGeometry(&geo, &br_p, thickness, stroke.as_ref());
                }
            }
        }
        // Signature terracotta/accent head pill at split_x
        if let Some(br_a) = solid(rt, accent_col) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: split_x, Y: cy },
                    radiusX: thickness * 1.15,
                    radiusY: thickness * 1.15,
                },
                &br_a,
            );
        }
    }
}

/// Draws a clean smooth sparkline curve with subtle vertical fade (Overdrop Minimal / Telemetry).
unsafe fn draw_smooth_sparkline(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    values: &[f32],
    stroke_col: D2D1_COLOR_F,
    thickness: f32,
) {
    if values.len() < 2 {
        return;
    }
    let Ok(factory) = rt.GetFactory() else { return };
    let stroke = round_stroke(rt);
    let w = (rect.right - rect.left).max(4.0);
    let h = (rect.bottom - rect.top).max(4.0);
    let mut vmax = 0.01f32;
    for &v in values {
        if v.is_finite() && v > vmax {
            vmax = v;
        }
    }
    if let Ok(geo) = factory.CreatePathGeometry() {
        if let Ok(sink) = geo.Open() {
            let n = values.len();
            for (i, &v) in values.iter().enumerate() {
                let fx = i as f32 / (n - 1).max(1) as f32;
                let fy = (v / vmax).clamp(0.0, 1.0);
                let pt = Vector2 {
                    X: rect.left + fx * w,
                    Y: rect.bottom - fy * h * 0.88 - h * 0.06,
                };
                if i == 0 {
                    sink.BeginFigure(pt, D2D1_FIGURE_BEGIN_HOLLOW);
                } else {
                    sink.AddLine(pt);
                }
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            if let Some(br) = solid(rt, stroke_col) {
                rt.DrawGeometry(&geo, &br, thickness, stroke.as_ref());
            }
        }
    }
}

/// Draws a circular arc gauge (smooth rounded ends) used by Liquid Glass, Bento, and Expressive.
unsafe fn draw_arc_gauge(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    frac: f32,
    track_col: D2D1_COLOR_F,
    fill_col: D2D1_COLOR_F,
) {
    let stroke = round_stroke(rt);
    if let Some(br_t) = solid(rt, track_col) {
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: radius,
                radiusY: radius,
            },
            &br_t,
            thickness,
            None,
        );
    }
    let f = frac.clamp(0.0, 0.999);
    if f <= 0.01 {
        return;
    }
    let Ok(factory) = rt.GetFactory() else { return };
    if let Ok(geo) = factory.CreatePathGeometry() {
        if let Ok(sink) = geo.Open() {
            let a0 = -FRAC_PI_2;
            let a1 = a0 + f * TAU;
            let p0 = Vector2 {
                X: cx + a0.cos() * radius,
                Y: cy + a0.sin() * radius,
            };
            let p1 = Vector2 {
                X: cx + a1.cos() * radius,
                Y: cy + a1.sin() * radius,
            };
            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: p1,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if f > 0.5 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            if let Some(br_f) = solid(rt, fill_col) {
                rt.DrawGeometry(&geo, &br_f, thickness, stroke.as_ref());
            }
        }
    }
}

/// Draws a flagship surface plate customized to each of the 6 physical design languages.
pub unsafe fn draw_flagship_plate(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    pal: &FlagshipPalette,
    s: f32,
) {
    draw_flagship_plate_raw(rt, rect, radius, pal, 1.0, false, s);
}

unsafe fn draw_flagship_plate_opts(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    default_rad_px: f32,
    pal: &FlagshipPalette,
    opts: FlagshipStyleOpts,
    s: f32,
) {
    if !opts.show_plate {
        return;
    }
    let max_rad = ((rect.right - rect.left).min(rect.bottom - rect.top) * 0.49).max(0.0);
    let rad = opts.resolve_radius(default_rad_px, max_rad, s);
    draw_flagship_plate_raw(rt, rect, rad, pal, opts.rim_mul(), opts.has_custom_surface(), s);
}

unsafe fn draw_flagship_plate_raw(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    pal: &FlagshipPalette,
    rim_mul: f32,
    allow_borderless_bg: bool,
    s: f32,
) {
    if pal.theme.is_borderless() && !allow_borderless_bg {
        return;
    }

    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };

    // Subtle ground drop shadow
    if pal.shadow.a > 0.01 {
        if let Some(sh) = solid(rt, pal.shadow) {
            let sh_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.left,
                    top: rect.top + 3.0 * s,
                    right: rect.right,
                    bottom: rect.bottom + 3.0 * s,
                },
                radiusX: radius,
                radiusY: radius,
            };
            rt.FillRoundedRectangle(&sh_rr, &sh);
        }
    }

    match pal.family {
        FlagshipFamily::LiquidGlass => {
            // Optical frosted gradient fill + top light refraction sheen + 1px specular rim
            // Subtle cool-frost inner veil ensures WCAG legibility over bright wallpapers (e.g. white/cyan anime)!
            if pal.theme == FlagshipTheme::GlassClearFrosted {
                let stops_frost = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba_u32(0xF0F6FC, 0.14) },
                    D2D1_GRADIENT_STOP { position: 0.45, color: rgba_u32(0x1A222D, 0.42) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba_u32(0x141B24, 0.48) },
                ];
                if let Ok(sc) = rt.CreateGradientStopCollection(&stops_frost, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 { X: rect.left, Y: rect.top },
                        endPoint: Vector2 { X: rect.left, Y: rect.bottom },
                    };
                    if let Ok(lg) = rt.CreateLinearGradientBrush(&props, None, &sc) {
                        rt.FillRoundedRectangle(&rr, &lg);
                    }
                }
            } else {
                let stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: D2D1_COLOR_F {
                            a: (pal.bg.a + 0.08).min(0.85),
                            ..pal.bg
                        },
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: D2D1_COLOR_F {
                            a: (pal.bg.a * 0.78).max(0.08),
                            ..pal.bg
                        },
                    },
                ];
                if let Ok(sc) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 { X: rect.left, Y: rect.top },
                        endPoint: Vector2 { X: rect.left, Y: rect.bottom },
                    };
                    if let Ok(lg) = rt.CreateLinearGradientBrush(&props, None, &sc) {
                        rt.FillRoundedRectangle(&rr, &lg);
                    }
                }
            }
            // Razor-thin specular rim
            if pal.border.a > 0.01 {
                if let Some(br_b) = solid(rt, pal.border) {
                    rt.DrawRoundedRectangle(&rr, &br_b, 1.05 * rim_mul * s, None);
                }
            }
            // Top-edge optical light catch
            let inset = (radius * 0.65).max(8.0 * s);
            if rect.right - rect.left > inset * 2.4 {
                if let Some(br_top) = solid(rt, pal.top_rim) {
                    rt.DrawLine(
                        Vector2 { X: rect.left + inset, Y: rect.top + 0.8 * s },
                        Vector2 { X: rect.right - inset, Y: rect.top + 0.8 * s },
                        &br_top,
                        1.0 * s,
                        None,
                    );
                }
            }
        }
        FlagshipFamily::FieldConsole => {
            // Machined anodized aluminum / graphite / olive hardware chassis
            if let Some(br) = solid(rt, pal.bg) {
                rt.FillRoundedRectangle(&rr, &br);
            }
            if pal.border.a > 0.01 {
                if let Some(br_b) = solid(rt, pal.border) {
                    rt.DrawRoundedRectangle(&rr, &br_b, 1.15 * rim_mul * s, None);
                }
            }
            // Subtle machined top chamfer line
            if let Some(br_top) = solid(rt, pal.top_rim) {
                let pad = radius.max(6.0 * s);
                if rect.right - rect.left > pad * 2.2 {
                    rt.DrawLine(
                        Vector2 { X: rect.left + pad, Y: rect.top + 1.0 * s },
                        Vector2 { X: rect.right - pad, Y: rect.top + 1.0 * s },
                        &br_top,
                        1.0 * s,
                        None,
                    );
                }
            }
            // 4 tiny machined corner pinholes
            let pin_o = 9.0 * s;
            if rect.right - rect.left > 48.0 * s && rect.bottom - rect.top > 40.0 * s {
                if let Some(br_pin) = solid(rt, pal.border) {
                    let corners = [
                        (rect.left + pin_o, rect.top + pin_o),
                        (rect.right - pin_o, rect.top + pin_o),
                        (rect.left + pin_o, rect.bottom - pin_o),
                        (rect.right - pin_o, rect.bottom - pin_o),
                    ];
                    for (px, py) in corners {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 { X: px, Y: py },
                                radiusX: 1.5 * s,
                                radiusY: 1.5 * s,
                            },
                            &br_pin,
                        );
                    }
                }
            }
        }
        FlagshipFamily::ChronoLcd => {
            // Outer retro matte watch bezel + recessed LCD glass screen inside
            if let Some(br) = solid(rt, pal.bg) {
                rt.FillRoundedRectangle(&rr, &br);
            }
            if pal.border.a > 0.01 {
                if let Some(br_b) = solid(rt, pal.border) {
                    rt.DrawRoundedRectangle(&rr, &br_b, 1.15 * rim_mul * s, None);
                }
            }
            // Recessed LCD glass viewport
            let pad = 7.0 * s;
            let lcd_rect = D2D_RECT_F {
                left: rect.left + pad,
                top: rect.top + pad,
                right: rect.right - pad,
                bottom: rect.bottom - pad,
            };
            if lcd_rect.right > lcd_rect.left + 12.0 * s && lcd_rect.bottom > lcd_rect.top + 12.0 * s {
                let lcd_rr = D2D1_ROUNDED_RECT {
                    rect: lcd_rect,
                    radiusX: (radius - 4.0 * s).max(5.0 * s),
                    radiusY: (radius - 4.0 * s).max(5.0 * s),
                };
                if let Some(br_lcd) = solid(rt, pal.bg2) {
                    rt.FillRoundedRectangle(&lcd_rr, &br_lcd);
                }
                if let Some(br_in) = solid(rt, pal.track) {
                    rt.DrawRoundedRectangle(&lcd_rr, &br_in, 1.0 * s, None);
                }
                // Classic thin crimson accent pinstripe along the top bezel edge
                if let Some(br_acc) = solid(rt, pal.accent) {
                    let bx0 = lcd_rect.left + 8.0 * s;
                    let bx1 = (lcd_rect.left + 44.0 * s).min(lcd_rect.right - 8.0 * s);
                    if bx1 > bx0 {
                        rt.DrawLine(
                            Vector2 { X: bx0, Y: rect.top + 3.4 * s },
                            Vector2 { X: bx1, Y: rect.top + 3.4 * s },
                            &br_acc,
                            1.5 * s,
                            None,
                        );
                    }
                }
            }
        }
        _ => {
            // Flat matte Expressive / AMOLED / Paper / Clean Modular Bento
            if let Some(br) = solid(rt, pal.bg) {
                rt.FillRoundedRectangle(&rr, &br);
            }
            if pal.border.a > 0.01 {
                if let Some(br_b) = solid(rt, pal.border) {
                    rt.DrawRoundedRectangle(&rr, &br_b, 1.0 * rim_mul * s, None);
                }
            }
        }
    }
}

/// Draws a pure circular plate (Liquid Glass Analog Dial, Pomodoro circles, etc.).
unsafe fn draw_flagship_circle_opts(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    pal: &FlagshipPalette,
    opts: FlagshipStyleOpts,
    s: f32,
) {
    if !opts.show_plate {
        return;
    }
    draw_flagship_circle(rt, cx, cy, radius, pal, s);
}
unsafe fn draw_flagship_circle(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    pal: &FlagshipPalette,
    s: f32,
) {
    if pal.theme.is_borderless() {
        return;
    }
    if pal.shadow.a > 0.01 {
        if let Some(sh) = solid(rt, pal.shadow) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy + 3.0 * s },
                    radiusX: radius,
                    radiusY: radius,
                },
                &sh,
            );
        }
    }
    let ell = D2D1_ELLIPSE {
        point: Vector2 { X: cx, Y: cy },
        radiusX: radius,
        radiusY: radius,
    };
    if pal.family == FlagshipFamily::LiquidGlass {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F { a: (pal.bg.a + 0.09).min(0.85), ..pal.bg },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { a: (pal.bg.a * 0.72).max(0.08), ..pal.bg },
            },
        ];
        if let Ok(sc) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 { X: cx, Y: cy - radius },
                endPoint: Vector2 { X: cx, Y: cy + radius },
            };
            if let Ok(lg) = rt.CreateLinearGradientBrush(&props, None, &sc) {
                rt.FillEllipse(&ell, &lg);
            }
        }
        if let Some(br_b) = solid(rt, pal.border) {
            rt.DrawEllipse(&ell, &br_b, 1.15 * s, None);
        }
    } else {
        if let Some(br) = solid(rt, pal.bg) {
            rt.FillEllipse(&ell, &br);
        }
        if pal.border.a > 0.01 {
            if let Some(br_b) = solid(rt, pal.border) {
                rt.DrawEllipse(&ell, &br_b, 1.0 * s, None);
            }
        }
    }
}

/// Draws a two-tone split stadium pill (left fill = `left_col`, right fill = `right_col`).
unsafe fn draw_split_pill(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    split_frac: f32,
    left_col: D2D1_COLOR_F,
    right_col: D2D1_COLOR_F,
    border_col: D2D1_COLOR_F,
    shadow_col: D2D1_COLOR_F,
    s: f32,
) {
    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    if shadow_col.a > 0.01 {
        if let Some(sh) = solid(rt, shadow_col) {
            let sh_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.left,
                    top: rect.top + 3.0 * s,
                    right: rect.right,
                    bottom: rect.bottom + 3.0 * s,
                },
                radiusX: radius,
                radiusY: radius,
            };
            rt.FillRoundedRectangle(&sh_rr, &sh);
        }
    }
    if let Some(br_l) = solid(rt, left_col) {
        rt.FillRoundedRectangle(&rr, &br_l);
    }
    let split_x = rect.left + (rect.right - rect.left) * split_frac.clamp(0.1, 0.9);
    if let Ok(factory) = rt.GetFactory() {
        if let Ok(clip_geo) = factory.CreateRoundedRectangleGeometry(&rr) {
            let mut lp = D2D1_LAYER_PARAMETERS1::default();
            lp.contentBounds = rect;
            lp.geometricMask = std::mem::ManuallyDrop::new(Some(clip_geo.into()));
            lp.maskAntialiasMode = D2D1_ANTIALIAS_MODE_PER_PRIMITIVE;
            lp.maskTransform = Matrix3x2::identity();
            lp.opacity = 1.0;
            if let Ok(layer) = rt.CreateLayer(None) {
                rt.PushLayer(
                    &windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS {
                        contentBounds: lp.contentBounds,
                        geometricMask: lp.geometricMask.clone(),
                        maskAntialiasMode: lp.maskAntialiasMode,
                        maskTransform: lp.maskTransform,
                        opacity: 1.0,
                        opacityBrush: std::mem::ManuallyDrop::new(None),
                        layerOptions: windows::Win32::Graphics::Direct2D::D2D1_LAYER_OPTIONS_NONE,
                    },
                    &layer,
                );
                if let Some(br_r) = solid(rt, right_col) {
                    rt.FillRectangle(
                        &D2D_RECT_F {
                            left: split_x,
                            top: rect.top,
                            right: rect.right,
                            bottom: rect.bottom,
                        },
                        &br_r,
                    );
                }
                rt.PopLayer();
            }
            let _ = std::mem::ManuallyDrop::into_inner(lp.geometricMask);
        }
    }
    if border_col.a > 0.01 {
        if let Some(br_b) = solid(rt, border_col) {
            rt.DrawRoundedRectangle(&rr, &br_b, 1.0 * s, None);
        }
    }
}

// ============================================================================
// 4. VECTOR 7-SEGMENT ENGINE (CHRONO LCD 1984 WITH AUTHENTIC GHOST 88:88)
// ============================================================================

/// Bitmask: bit0=top(a), bit1=top-right(b), bit2=bot-right(c), bit3=bot(d),
/// bit4=bot-left(e), bit5=top-left(f), bit6=mid(g).
fn seven_seg_mask(ch: char) -> Option<u8> {
    match ch {
        '0' | 'O' => Some(0b011_1111),
        '1' | 'I' => Some(0b000_0110),
        '2' => Some(0b101_1011),
        '3' => Some(0b100_1111),
        '4' => Some(0b110_0110),
        '5' | 'S' => Some(0b110_1101),
        '6' => Some(0b111_1101),
        '7' => Some(0b000_0111),
        '8' => Some(0b111_1111),
        '9' => Some(0b110_1111),
        'A' => Some(0b111_0111),
        'C' => Some(0b011_1001),
        'E' => Some(0b111_1001),
        'F' => Some(0b111_0001),
        'H' => Some(0b111_0110),
        'L' => Some(0b011_1000),
        'P' => Some(0b111_0011),
        'U' => Some(0b011_1110),
        '-' => Some(0b100_0000),
        ' ' => Some(0),
        _ => None,
    }
}

unsafe fn draw_seven_seg_digit(
    rt: &ID2D1RenderTarget,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    thick: f32,
    mask: u8,
    lit: &ID2D1SolidColorBrush,
    ghost: Option<&ID2D1SolidColorBrush>,
) {
    let g = thick * 0.55;
    let mid = y + h * 0.5;
    let x0 = x + thick * 0.5;
    let x1 = x + w - thick * 0.5;
    let y0 = y + thick * 0.5;
    let y1 = y + h - thick * 0.5;
    let segs: [(Vector2, Vector2); 7] = [
        // 0: top
        (Vector2 { X: x0 + g, Y: y0 }, Vector2 { X: x1 - g, Y: y0 }),
        // 1: top-right
        (Vector2 { X: x1, Y: y0 + g }, Vector2 { X: x1, Y: mid - g }),
        // 2: bot-right
        (Vector2 { X: x1, Y: mid + g }, Vector2 { X: x1, Y: y1 - g }),
        // 3: bot
        (Vector2 { X: x0 + g, Y: y1 }, Vector2 { X: x1 - g, Y: y1 }),
        // 4: bot-left
        (Vector2 { X: x0, Y: mid + g }, Vector2 { X: x0, Y: y1 - g }),
        // 5: top-left
        (Vector2 { X: x0, Y: y0 + g }, Vector2 { X: x0, Y: mid - g }),
        // 6: middle
        (Vector2 { X: x0 + g, Y: mid }, Vector2 { X: x1 - g, Y: mid }),
    ];
    let stroke = round_stroke(rt);
    for (idx, (p0, p1)) in segs.iter().enumerate() {
        let on = (mask & (1 << idx)) != 0;
        if on {
            rt.DrawLine(*p0, *p1, lit, thick, stroke.as_ref());
        } else if let Some(gh) = ghost {
            rt.DrawLine(*p0, *p1, gh, thick, stroke.as_ref());
        }
    }
}

pub fn measure_seven_seg_text(text: &str, digit_w: f32, gap: f32) -> f32 {
    let mut total = 0.0f32;
    let mut first = true;
    for ch in text.chars() {
        if !first {
            total += gap;
        }
        first = false;
        total += match ch {
            ':' | '.' => digit_w * 0.34,
            '°' | '%' => digit_w * 0.55,
            _ => digit_w,
        };
    }
    total
}

/// Draws crisp vector 7-segment numerals with authentic unlit ghost `8` segments underneath.
unsafe fn draw_seven_seg_text(
    rt: &ID2D1RenderTarget,
    text: &str,
    x: f32,
    y: f32,
    digit_w: f32,
    digit_h: f32,
    gap: f32,
    lit_col: D2D1_COLOR_F,
    ghost_col: D2D1_COLOR_F,
    colon_on: bool,
) {
    let Some(lit) = solid(rt, lit_col) else { return };
    let ghost = if ghost_col.a > 0.01 {
        solid(rt, ghost_col)
    } else {
        None
    };
    let thick = (digit_w * 0.17).clamp(1.6, 5.5);
    let mut cx = x;
    for ch in text.chars() {
        let up = ch.to_ascii_uppercase();
        if up == ':' {
            let cw = digit_w * 0.34;
            let mid_x = cx + cw * 0.5;
            let r = (thick * 0.62).max(1.2);
            let br = if colon_on { Some(&lit) } else { ghost.as_ref() };
            if let Some(b) = br {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: mid_x, Y: y + digit_h * 0.32 }, radiusX: r, radiusY: r },
                    b,
                );
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: mid_x, Y: y + digit_h * 0.68 }, radiusX: r, radiusY: r },
                    b,
                );
            }
            cx += cw + gap;
        } else if up == '.' {
            let cw = digit_w * 0.34;
            let r = (thick * 0.65).max(1.2);
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx + cw * 0.5, Y: y + digit_h - r }, radiusX: r, radiusY: r },
                &lit,
            );
            cx += cw + gap;
        } else if up == '°' {
            let cw = digit_w * 0.55;
            let r = (digit_w * 0.16).max(2.0);
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx + cw * 0.45, Y: y + r * 1.45 }, radiusX: r, radiusY: r },
                &lit,
                (thick * 0.72).max(1.3),
                None,
            );
            cx += cw + gap;
        } else if up == '%' {
            let cw = digit_w * 0.55;
            let r = (digit_w * 0.11).max(1.5);
            let sw = (thick * 0.62).max(1.1);
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx + cw * 0.28, Y: y + digit_h * 0.25 }, radiusX: r, radiusY: r },
                &lit,
                sw,
                None,
            );
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx + cw * 0.72, Y: y + digit_h * 0.75 }, radiusX: r, radiusY: r },
                &lit,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + cw * 0.80, Y: y + digit_h * 0.18 },
                Vector2 { X: cx + cw * 0.20, Y: y + digit_h * 0.82 },
                &lit,
                sw,
                None,
            );
            cx += cw + gap;
        } else if let Some(mask) = seven_seg_mask(up) {
            draw_seven_seg_digit(rt, cx, y, digit_w, digit_h, thick, mask, &lit, ghost.as_ref());
            cx += digit_w + gap;
        } else {
            cx += digit_w * 0.6 + gap;
        }
    }
}

/// Draws a micro boxed LCD badge like `[24H]` or `[PLAY]`.
unsafe fn draw_lcd_badge(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    label: &str,
    rect: D2D_RECT_F,
    inverted: bool,
    pal: &FlagshipPalette,
    s: f32,
) {
    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: 2.5 * s,
        radiusY: 2.5 * s,
    };
    if inverted {
        if let Some(br) = solid(rt, pal.fg) {
            rt.FillRoundedRectangle(&rr, &br);
        }
    } else if let Some(br) = solid(rt, pal.muted) {
        rt.DrawRoundedRectangle(&rr, &br, 0.9 * s, None);
    }
    let pt = ((rect.bottom - rect.top) * 0.62 / PT_TO_PX).max(6.2);
    if let (Some(tf), Some(br_t)) = (
        make_tf(dw, custom_fonts, "Consolas", pt, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
        solid(rt, if inverted { pal.bg2 } else { pal.fg }),
    ) {
        draw_txt(rt, label, &tf, rect, &br_t);
    }
}

/// Draws a horizontal segmented LCD block bar (classic 1980s Casio/Walkman meter).
unsafe fn draw_lcd_bar(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    blocks: usize,
    frac: f32,
    pal: &FlagshipPalette,
    s: f32,
) {
    let n = blocks.max(4);
    let gap = 2.0 * s;
    let bw = ((rect.right - rect.left) - gap * (n - 1) as f32) / n as f32;
    let lit_n = (frac.clamp(0.0, 1.0) * n as f32).round() as usize;
    let Some(br_on) = solid(rt, pal.fg) else { return };
    let Some(br_off) = solid(rt, pal.ghost) else { return };
    for i in 0..n {
        let bx = rect.left + i as f32 * (bw + gap);
        let r = D2D_RECT_F {
            left: bx,
            top: rect.top,
            right: bx + bw.max(1.5 * s),
            bottom: rect.bottom,
        };
        rt.FillRectangle(&r, if i < lit_n { &br_on } else { &br_off });
    }
}

// ============================================================================
// 5. FIELD CONSOLE HARDWARE PRIMITIVES (BRAUN / TEENAGE ENGINEERING OP-1)
// ============================================================================

/// Draws a physical beveled tactile keycap with optional LED status pinhole.
unsafe fn draw_beveled_keycap(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    fill: D2D1_COLOR_F,
    active: bool,
    led_col: Option<D2D1_COLOR_F>,
    s: f32,
) {
    let dy = if active { 1.2 * s } else { 0.0 };
    // Base recessed well
    if let Some(br_well) = solid(rt, rgba_u32(0x0B0C0E, 0.34)) {
        let well_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: rect.left - 0.5 * s,
                top: rect.top + 2.0 * s,
                right: rect.right + 0.5 * s,
                bottom: rect.bottom + 2.5 * s,
            },
            radiusX: radius,
            radiusY: radius,
        };
        rt.FillRoundedRectangle(&well_rr, &br_well);
    }
    let cap_rect = D2D_RECT_F {
        left: rect.left,
        top: rect.top + dy,
        right: rect.right,
        bottom: rect.bottom + dy,
    };
    let rr = D2D1_ROUNDED_RECT {
        rect: cap_rect,
        radiusX: radius,
        radiusY: radius,
    };
    if let Some(br) = solid(rt, fill) {
        rt.FillRoundedRectangle(&rr, &br);
    }
    if let Some(br_rim) = solid(rt, rgba_u32(0xFFFFFF, 0.24)) {
        rt.DrawLine(
            Vector2 { X: cap_rect.left + radius * 0.7, Y: cap_rect.top + 0.9 * s },
            Vector2 { X: cap_rect.right - radius * 0.7, Y: cap_rect.top + 0.9 * s },
            &br_rim,
            0.9 * s,
            None,
        );
    }
    if let Some(lc) = led_col {
        if let Some(br_l) = solid(rt, lc) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 {
                        X: cap_rect.right - 7.5 * s,
                        Y: cap_rect.top + 7.5 * s,
                    },
                    radiusX: 2.3 * s,
                    radiusY: 2.3 * s,
                },
                &br_l,
            );
        }
    }
}

/// Draws a milled rotary hardware dial knob with tick ring and orange/cobalt indicator notch.
unsafe fn draw_rotary_dial(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    frac: f32,
    accent: D2D1_COLOR_F,
    pal: &FlagshipPalette,
    s: f32,
) {
    let start_a = 0.75 * PI; // 7:30 o'clock
    let sweep = 1.50 * PI;   // 270 deg sweep to 4:30 o'clock
    let ticks = 15;
    let tick_r0 = radius + 2.5 * s;
    let tick_r1 = radius + 6.0 * s;
    let cur_a = start_a + frac.clamp(0.0, 1.0) * sweep;
    let Some(br_t) = solid(rt, pal.muted) else { return };
    let Some(br_a) = solid(rt, accent) else { return };
    for i in 0..=ticks {
        let tf = i as f32 / ticks as f32;
        let a = start_a + tf * sweep;
        let lit = tf <= frac.clamp(0.0, 1.0) + 0.02;
        rt.DrawLine(
            Vector2 { X: cx + a.cos() * tick_r0, Y: cy + a.sin() * tick_r0 },
            Vector2 { X: cx + a.cos() * tick_r1, Y: cy + a.sin() * tick_r1 },
            if lit { &br_a } else { &br_t },
            (if i % 5 == 0 { 1.6 } else { 1.0 }) * s,
            None,
        );
    }
    // Knob shadow + milled body
    if let Some(sh) = solid(rt, pal.shadow) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy + 2.2 * s }, radiusX: radius, radiusY: radius },
            &sh,
        );
    }
    if let Some(br_body) = solid(rt, pal.bg3) {
        rt.FillEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: radius, radiusY: radius },
            &br_body,
        );
    }
    if let Some(br_b) = solid(rt, pal.border) {
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: radius, radiusY: radius },
            &br_b,
            1.1 * s,
            None,
        );
    }
    // Indicator groove line
    let stroke = round_stroke(rt);
    rt.DrawLine(
        Vector2 { X: cx + cur_a.cos() * (radius * 0.25), Y: cy + cur_a.sin() * (radius * 0.25) },
        Vector2 { X: cx + cur_a.cos() * (radius * 0.82), Y: cy + cur_a.sin() * (radius * 0.82) },
        &br_a,
        2.5 * s,
        stroke.as_ref(),
    );
}

/// Draws a live bouncing analog VU meter inside a recessed window (Field Console Music).
unsafe fn draw_analog_vu_meter(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    level: f32,
    pal: &FlagshipPalette,
    s: f32,
) {
    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: 7.0 * s,
        radiusY: 7.0 * s,
    };
    let screen_col = if pal.theme == FlagshipTheme::ConsoleAluminum {
        rgba_u32(0xF5EEDB, 0.99)
    } else {
        rgba_u32(0x161918, 0.99)
    };
    let ink_col = if pal.theme == FlagshipTheme::ConsoleAluminum {
        rgba_u32(0x232528, 0.92)
    } else {
        rgba_u32(0xE8EAE2, 0.90)
    };
    if let Some(br_s) = solid(rt, screen_col) {
        rt.FillRoundedRectangle(&rr, &br_s);
    }
    if let Some(br_b) = solid(rt, pal.border) {
        rt.DrawRoundedRectangle(&rr, &br_b, 1.0 * s, None);
    }
    let cx = (rect.left + rect.right) * 0.5;
    let h = rect.bottom - rect.top;
    let pivot_y = rect.bottom + h * 0.28;
    let r_scale = h * 0.96;
    let a_min = -FRAC_PI_2 - 0.62;
    let a_max = -FRAC_PI_2 + 0.62;
    let Some(br_ink) = solid(rt, ink_col) else { return };
    let Some(br_red) = solid(rt, pal.accent) else { return };
    for i in 0..=10 {
        let tf = i as f32 / 10.0;
        let a = a_min + tf * (a_max - a_min);
        let red_zone = tf >= 0.72;
        rt.DrawLine(
            Vector2 { X: cx + a.cos() * (r_scale - 5.0 * s), Y: pivot_y + a.sin() * (r_scale - 5.0 * s) },
            Vector2 { X: cx + a.cos() * r_scale, Y: pivot_y + a.sin() * r_scale },
            if red_zone { &br_red } else { &br_ink },
            (if i % 2 == 0 { 1.4 } else { 0.9 }) * s,
            None,
        );
    }
    let needle_a = a_min + level.clamp(0.0, 1.0) * (a_max - a_min);
    let stroke = round_stroke(rt);
    rt.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    rt.DrawLine(
        Vector2 { X: cx, Y: pivot_y },
        Vector2 {
            X: cx + needle_a.cos() * (r_scale - 2.0 * s),
            Y: pivot_y + needle_a.sin() * (r_scale - 2.0 * s),
        },
        &br_red,
        1.8 * s,
        stroke.as_ref(),
    );
    rt.PopAxisAlignedClip();
}

// ============================================================================
// 6. CRISP VECTOR WEATHER & SYSTEM ICON LIBRARY
// ============================================================================

/// Draws a clean geometric vector weather icon adapted to the theme family.
unsafe fn draw_weather_glyph(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    code: i32,
    is_night: bool,
    filled_expressive: bool,
    fg: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    t: f32,
    s: f32,
) {
    let stroke = round_stroke(rt);
    let sw = (1.5 * s).max(1.1);
    let Some(br_fg) = solid(rt, fg) else { return };
    let Some(br_acc) = solid(rt, accent) else { return };

    let is_rain = matches!(code, 51..=67 | 80..=82 | 95..=99);
    let is_snow = matches!(code, 71..=77 | 85..=86);
    let is_cloudy = matches!(code, 2 | 3 | 45 | 48);

    if filled_expressive {
        // Two-tone flat sculpted sun + cloud (like Concept Sheet 01!)
        if !is_night && !is_rain {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx + r * 0.28, Y: cy - r * 0.22 },
                    radiusX: r * 0.42,
                    radiusY: r * 0.42,
                },
                &br_acc,
            );
        }
        if is_cloudy || is_rain || is_snow || code == 1 || code == 0 {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx - r * 0.14, Y: cy + r * 0.08 },
                    radiusX: r * 0.46,
                    radiusY: r * 0.42,
                },
                &br_fg,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx + r * 0.28, Y: cy + r * 0.20 },
                    radiusX: r * 0.34,
                    radiusY: r * 0.30,
                },
                &br_fg,
            );
            let base = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - r * 0.56,
                    top: cy + r * 0.10,
                    right: cx + r * 0.60,
                    bottom: cy + r * 0.50,
                },
                radiusX: r * 0.20,
                radiusY: r * 0.20,
            };
            rt.FillRoundedRectangle(&base, &br_fg);
        }
        if is_rain {
            for k in 0..3 {
                let fall = ((t * 1.6 + k as f32 * 0.33).fract()) * r * 0.28;
                let rx = cx - r * 0.26 + k as f32 * r * 0.26;
                rt.DrawLine(
                    Vector2 { X: rx, Y: cy + r * 0.56 + fall * 0.5 },
                    Vector2 { X: rx - r * 0.08, Y: cy + r * 0.78 + fall * 0.5 },
                    &br_acc,
                    sw * 1.15,
                    stroke.as_ref(),
                );
            }
        }
        return;
    }

    // Ultra-crisp geometric thin line-art icon (Liquid Glass / Overdrop / Bento / Console / LCD)
    if code == 0 && !is_night {
        // Rotating geometric sun rays
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r * 0.42, radiusY: r * 0.42 },
            &br_fg,
            sw,
            None,
        );
        let rot = t * 0.25;
        for i in 0..8 {
            let a = rot + i as f32 * (TAU / 8.0);
            rt.DrawLine(
                Vector2 { X: cx + a.cos() * r * 0.62, Y: cy + a.sin() * r * 0.62 },
                Vector2 { X: cx + a.cos() * r * 0.88, Y: cy + a.sin() * r * 0.88 },
                &br_fg,
                sw,
                stroke.as_ref(),
            );
        }
    } else if code == 0 && is_night {
        // Minimal crescent moon
        draw_arc_gauge(rt, cx, cy, r * 0.55, sw, 0.68, rgba_u32(0, 0.0), fg);
    } else {
        // Crisp cloud outline (+ optional sun peek or rain lines)
        if !is_night && !is_rain && !is_snow {
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx + r * 0.30, Y: cy - r * 0.28 }, radiusX: r * 0.28, radiusY: r * 0.28 },
                &br_acc,
                sw,
                None,
            );
        }
        let cloud_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: cx - r * 0.64,
                top: cy - r * 0.14,
                right: cx + r * 0.64,
                bottom: cy + r * 0.42,
            },
            radiusX: r * 0.28,
            radiusY: r * 0.28,
        };
        rt.DrawRoundedRectangle(&cloud_rr, &br_fg, sw, None);
        rt.DrawEllipse(
            &D2D1_ELLIPSE { point: Vector2 { X: cx - r * 0.12, Y: cy - r * 0.14 }, radiusX: r * 0.30, radiusY: r * 0.26 },
            &br_fg,
            sw,
            None,
        );
        if is_rain {
            for k in 0..3 {
                let fall = ((t * 1.8 + k as f32 * 0.31).fract()) * r * 0.24;
                let rx = cx - r * 0.30 + k as f32 * r * 0.30;
                rt.DrawLine(
                    Vector2 { X: rx, Y: cy + r * 0.54 + fall * 0.45 },
                    Vector2 { X: rx - r * 0.10, Y: cy + r * 0.82 + fall * 0.45 },
                    &br_fg,
                    sw,
                    stroke.as_ref(),
                );
            }
        } else if is_snow {
            for k in 0..3 {
                let rx = cx - r * 0.30 + k as f32 * r * 0.30;
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: rx, Y: cy + r * 0.66 }, radiusX: 1.8 * s, radiusY: 1.8 * s },
                    &br_fg,
                );
            }
        }
    }
}

/// Draws a crisp thin-line transport glyph (0=Prev, 1=Play, 2=Pause, 3=Next).
unsafe fn draw_transport_glyph(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    kind: u8,
    col: D2D1_COLOR_F,
    filled: bool,
    s: f32,
) {
    let Some(br) = solid(rt, col) else { return };
    let stroke = round_stroke(rt);
    let sw = (1.6 * s).max(1.2);
    let Ok(factory) = rt.GetFactory() else { return };

    let draw_tri = |x_tip: f32, x_base: f32, y_top: f32, y_bot: f32| {
        if let Ok(geo) = factory.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                sink.BeginFigure(
                    Vector2 { X: x_tip, Y: (y_top + y_bot) * 0.5 },
                    if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW },
                );
                sink.AddLine(Vector2 { X: x_base, Y: y_top });
                sink.AddLine(Vector2 { X: x_base, Y: y_bot });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                if filled {
                    rt.FillGeometry(&geo, &br, None);
                } else {
                    rt.DrawGeometry(&geo, &br, sw, stroke.as_ref());
                }
            }
        }
    };

    match kind {
        0 => {
            // Prev |<
            rt.DrawLine(
                Vector2 { X: cx - r * 0.52, Y: cy - r * 0.54 },
                Vector2 { X: cx - r * 0.52, Y: cy + r * 0.54 },
                &br,
                sw,
                stroke.as_ref(),
            );
            draw_tri(cx - r * 0.34, cx + r * 0.54, cy - r * 0.52, cy + r * 0.52);
        }
        1 => {
            // Play >
            draw_tri(cx + r * 0.58, cx - r * 0.42, cy - r * 0.58, cy + r * 0.58);
        }
        2 => {
            // Pause ||
            let bw = (r * 0.28).max(2.0 * s);
            let h = r * 1.08;
            let rr1 = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - r * 0.44, top: cy - h * 0.5, right: cx - r * 0.44 + bw, bottom: cy + h * 0.5 },
                radiusX: bw * 0.45,
                radiusY: bw * 0.45,
            };
            let rr2 = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx + r * 0.44 - bw, top: cy - h * 0.5, right: cx + r * 0.44, bottom: cy + h * 0.5 },
                radiusX: bw * 0.45,
                radiusY: bw * 0.45,
            };
            rt.FillRoundedRectangle(&rr1, &br);
            rt.FillRoundedRectangle(&rr2, &br);
        }
        _ => {
            // Next >|
            draw_tri(cx + r * 0.34, cx - r * 0.54, cy - r * 0.52, cy + r * 0.52);
            rt.DrawLine(
                Vector2 { X: cx + r * 0.52, Y: cy - r * 0.54 },
                Vector2 { X: cx + r * 0.52, Y: cy + r * 0.54 },
                &br,
                sw,
                stroke.as_ref(),
            );
        }
    }
}

/// Draws minimal vector Control Center glyph (0=WiFi, 1=BT, 2=Airplane, 3=Focus/Night, 4=Power, 5=Hotspot).
unsafe fn draw_cc_glyph(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    idx: usize,
    col: D2D1_COLOR_F,
    s: f32,
) {
    let Some(br) = solid(rt, col) else { return };
    let stroke = round_stroke(rt);
    let sw = (1.55 * s).max(1.1);
    match idx {
        0 => {
            // Wi-Fi arcs + dot
            for k in 0..2 {
                let rad = r * (0.46 + k as f32 * 0.34);
                let Ok(factory) = rt.GetFactory() else { break };
                if let Ok(geo) = factory.CreatePathGeometry() {
                    if let Ok(sink) = geo.Open() {
                        let a0 = -FRAC_PI_2 - 0.72;
                        let a1 = -FRAC_PI_2 + 0.72;
                        let by = cy + r * 0.40;
                        sink.BeginFigure(Vector2 { X: cx + a0.cos() * rad, Y: by + a0.sin() * rad }, D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: Vector2 { X: cx + a1.cos() * rad, Y: by + a1.sin() * rad },
                            size: D2D_SIZE_F { width: rad, height: rad },
                            rotationAngle: 0.0,
                            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                            arcSize: D2D1_ARC_SIZE_SMALL,
                        });
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        let _ = sink.Close();
                        rt.DrawGeometry(&geo, &br, sw, stroke.as_ref());
                    }
                }
            }
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy + r * 0.42 }, radiusX: 1.8 * s, radiusY: 1.8 * s },
                &br,
            );
        }
        1 => {
            // Bluetooth rune
            rt.DrawLine(Vector2 { X: cx, Y: cy - r * 0.72 }, Vector2 { X: cx, Y: cy + r * 0.72 }, &br, sw, stroke.as_ref());
            rt.DrawLine(Vector2 { X: cx, Y: cy - r * 0.72 }, Vector2 { X: cx + r * 0.46, Y: cy - r * 0.30 }, &br, sw, stroke.as_ref());
            rt.DrawLine(Vector2 { X: cx + r * 0.46, Y: cy - r * 0.30 }, Vector2 { X: cx - r * 0.42, Y: cy + r * 0.32 }, &br, sw, stroke.as_ref());
            rt.DrawLine(Vector2 { X: cx, Y: cy + r * 0.72 }, Vector2 { X: cx + r * 0.46, Y: cy + r * 0.30 }, &br, sw, stroke.as_ref());
            rt.DrawLine(Vector2 { X: cx + r * 0.46, Y: cy + r * 0.30 }, Vector2 { X: cx - r * 0.42, Y: cy - r * 0.32 }, &br, sw, stroke.as_ref());
        }
        2 => {
            // Airplane / Flight cross
            rt.DrawLine(Vector2 { X: cx, Y: cy - r * 0.68 }, Vector2 { X: cx, Y: cy + r * 0.68 }, &br, sw * 1.1, stroke.as_ref());
            rt.DrawLine(Vector2 { X: cx - r * 0.68, Y: cy + r * 0.04 }, Vector2 { X: cx + r * 0.68, Y: cy + r * 0.04 }, &br, sw * 1.1, stroke.as_ref());
            rt.DrawLine(Vector2 { X: cx - r * 0.28, Y: cy + r * 0.56 }, Vector2 { X: cx + r * 0.28, Y: cy + r * 0.56 }, &br, sw, stroke.as_ref());
        }
        3 => {
            // Moon / Night Light / Focus
            draw_arc_gauge(rt, cx, cy, r * 0.56, sw, 0.70, rgba_u32(0, 0.0), col);
        }
        4 => {
            // Energy bolt
            rt.DrawLine(Vector2 { X: cx + r * 0.16, Y: cy - r * 0.72 }, Vector2 { X: cx - r * 0.30, Y: cy + r * 0.04 }, &br, sw * 1.1, stroke.as_ref());
            rt.DrawLine(Vector2 { X: cx - r * 0.30, Y: cy + r * 0.04 }, Vector2 { X: cx + r * 0.26, Y: cy + r * 0.04 }, &br, sw * 1.1, stroke.as_ref());
            rt.DrawLine(Vector2 { X: cx + r * 0.26, Y: cy + r * 0.04 }, Vector2 { X: cx - r * 0.16, Y: cy + r * 0.72 }, &br, sw * 1.1, stroke.as_ref());
        }
        _ => {
            // Sound / Hotspot concentric rings
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r * 0.58, radiusY: r * 0.58 }, &br, sw, None);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r * 0.20, radiusY: r * 0.20 }, &br);
        }
    }
}

/// Draws clean vector hardware icon (0=CPU, 1=RAM, 2=Battery, 3=Headphones, 4=Laptop, 5=Search).
unsafe fn draw_hw_glyph(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    kind: u8,
    col: D2D1_COLOR_F,
    s: f32,
) {
    let Some(br) = solid(rt, col) else { return };
    let stroke = round_stroke(rt);
    let sw = (1.4 * s).max(1.0);
    match kind {
        0 => {
            // CPU chip
            let box_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - r * 0.48, top: cy - r * 0.48, right: cx + r * 0.48, bottom: cy + r * 0.48 },
                radiusX: 2.0 * s,
                radiusY: 2.0 * s,
            };
            rt.DrawRoundedRectangle(&box_rr, &br, sw, None);
            for k in [-0.24f32, 0.24] {
                rt.DrawLine(Vector2 { X: cx + r * k, Y: cy - r * 0.74 }, Vector2 { X: cx + r * k, Y: cy - r * 0.50 }, &br, sw, stroke.as_ref());
                rt.DrawLine(Vector2 { X: cx + r * k, Y: cy + r * 0.50 }, Vector2 { X: cx + r * k, Y: cy + r * 0.74 }, &br, sw, stroke.as_ref());
                rt.DrawLine(Vector2 { X: cx - r * 0.74, Y: cy + r * k }, Vector2 { X: cx - r * 0.50, Y: cy + r * k }, &br, sw, stroke.as_ref());
                rt.DrawLine(Vector2 { X: cx + r * 0.50, Y: cy + r * k }, Vector2 { X: cx + r * 0.74, Y: cy + r * k }, &br, sw, stroke.as_ref());
            }
        }
        1 => {
            // RAM module
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - r * 0.68, top: cy - r * 0.34, right: cx + r * 0.68, bottom: cy + r * 0.34 },
                radiusX: 2.0 * s,
                radiusY: 2.0 * s,
            };
            rt.DrawRoundedRectangle(&rr, &br, sw, None);
            for k in [-0.36f32, 0.0, 0.36] {
                rt.DrawLine(Vector2 { X: cx + r * k, Y: cy + r * 0.36 }, Vector2 { X: cx + r * k, Y: cy + r * 0.62 }, &br, sw, stroke.as_ref());
            }
        }
        2 => {
            // Battery
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - r * 0.68, top: cy - r * 0.36, right: cx + r * 0.54, bottom: cy + r * 0.36 },
                radiusX: 2.5 * s,
                radiusY: 2.5 * s,
            };
            rt.DrawRoundedRectangle(&rr, &br, sw, None);
            rt.FillRectangle(
                &D2D_RECT_F { left: cx - r * 0.48, top: cy - r * 0.16, right: cx + r * 0.24, bottom: cy + r * 0.16 },
                &br,
            );
            rt.FillRectangle(
                &D2D_RECT_F { left: cx + r * 0.58, top: cy - r * 0.15, right: cx + r * 0.76, bottom: cy + r * 0.15 },
                &br,
            );
        }
        3 => {
            // Symmetric over-ear headphones (top semicircle headband + twin rounded earcups)
            let rad_x = r * 0.54;
            let rad_y = r * 0.56;
            let base_y = cy + r * 0.06;
            let segs = 14usize;
            for i in 0..segs {
                let a0 = PI + PI * (i as f32 / segs as f32);
                let a1 = PI + PI * ((i + 1) as f32 / segs as f32);
                rt.DrawLine(
                    Vector2 { X: cx + a0.cos() * rad_x, Y: base_y + a0.sin() * rad_y },
                    Vector2 { X: cx + a1.cos() * rad_x, Y: base_y + a1.sin() * rad_y },
                    &br,
                    sw,
                    stroke.as_ref(),
                );
            }
            let e1 = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - r * 0.68, top: base_y - r * 0.04, right: cx - r * 0.36, bottom: cy + r * 0.56 },
                radiusX: 2.2 * s,
                radiusY: 2.2 * s,
            };
            let e2 = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx + r * 0.36, top: base_y - r * 0.04, right: cx + r * 0.68, bottom: cy + r * 0.56 },
                radiusX: 2.2 * s,
                radiusY: 2.2 * s,
            };
            rt.DrawRoundedRectangle(&e1, &br, sw, None);
            rt.DrawRoundedRectangle(&e2, &br, sw, None);
        }
        4 => {
            // Laptop
            let scr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: cx - r * 0.54, top: cy - r * 0.42, right: cx + r * 0.54, bottom: cy + r * 0.26 },
                radiusX: 2.0 * s,
                radiusY: 2.0 * s,
            };
            rt.DrawRoundedRectangle(&scr, &br, sw, None);
            rt.DrawLine(
                Vector2 { X: cx - r * 0.74, Y: cy + r * 0.42 },
                Vector2 { X: cx + r * 0.74, Y: cy + r * 0.42 },
                &br,
                sw * 1.1,
                stroke.as_ref(),
            );
        }
        _ => {
            // Search magnifier
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx - r * 0.12, Y: cy - r * 0.12 }, radiusX: r * 0.48, radiusY: r * 0.48 },
                &br,
                sw,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + r * 0.22, Y: cy + r * 0.22 },
                Vector2 { X: cx + r * 0.64, Y: cy + r * 0.64 },
                &br,
                sw * 1.15,
                stroke.as_ref(),
            );
        }
    }
}

// ============================================================================
// 7. LOGICAL SIZES & BUTTON LAYOUTS
// ============================================================================

pub fn flagship_clock_logical_size(theme: FlagshipTheme, variant: FlagshipClockVariant) -> (f32, f32) {
    match (theme.family(), variant) {
        (FlagshipFamily::ExpressiveTonal, FlagshipClockVariant::Primary) => (198.0, 198.0),   // 12-lobe flower
        (FlagshipFamily::ExpressiveTonal, FlagshipClockVariant::Secondary) => (276.0, 126.0), // Split two-tone pill
        (FlagshipFamily::LiquidGlass, FlagshipClockVariant::Primary) => (198.0, 198.0),       // Pure glass circle
        (FlagshipFamily::LiquidGlass, FlagshipClockVariant::Secondary) => (264.0, 136.0),     // Clean glass digital
        (FlagshipFamily::OverdropMinimal, _) => (284.0, 118.0),                               // Split time + date/meta
        (FlagshipFamily::ModularBento, _) => (256.0, 136.0),                                  // Squircle bento clock
        (FlagshipFamily::FieldConsole, _) => (286.0, 136.0),                                  // OLED + rotary dial
        (FlagshipFamily::ChronoLcd, _) => (276.0, 132.0),                                     // 1984 7-segment watch
    }
}

pub fn flagship_music_logical_size(theme: FlagshipTheme) -> (f32, f32) {
    match theme.family() {
        FlagshipFamily::OverdropMinimal => (304.0, 118.0),
        FlagshipFamily::FieldConsole => (300.0, 174.0),
        FlagshipFamily::ChronoLcd => (296.0, 166.0),
        _ => (294.0, 168.0),
    }
}

pub fn flagship_music_button_layout(theme: FlagshipTheme) -> [(f32, f32, f32); 3] {
    match theme.family() {
        FlagshipFamily::ExpressiveTonal => [(206.0, 132.0, 14.0), (242.0, 82.0, 26.0), (272.0, 132.0, 14.0)],
        FlagshipFamily::OverdropMinimal => [(214.0, 56.0, 15.0), (248.0, 56.0, 17.0), (282.0, 56.0, 15.0)],
        FlagshipFamily::FieldConsole => [(176.0, 136.0, 18.0), (222.0, 136.0, 20.0), (268.0, 136.0, 18.0)],
        FlagshipFamily::ChronoLcd => [(100.0, 138.0, 16.0), (148.0, 138.0, 19.0), (196.0, 138.0, 16.0)],
        _ => [(100.0, 138.0, 16.0), (147.0, 138.0, 19.0), (194.0, 138.0, 16.0)],
    }
}

pub fn flagship_vitals_logical_size(theme: FlagshipTheme, show_power: bool) -> (f32, f32) {
    let base_w = match theme.family() {
        FlagshipFamily::ExpressiveTonal => 278.0,
        FlagshipFamily::LiquidGlass => 292.0,
        FlagshipFamily::OverdropMinimal => 286.0,
        FlagshipFamily::ModularBento => 288.0,
        FlagshipFamily::FieldConsole => 296.0,
        FlagshipFamily::ChronoLcd => 288.0,
    };
    let h = match theme.family() {
        FlagshipFamily::ExpressiveTonal => 136.0,
        FlagshipFamily::OverdropMinimal => 134.0,
        _ => 144.0,
    };
    (if show_power { base_w + 64.0 } else { base_w }, h)
}

pub fn ext_flagship_logical_size(theme: FlagshipTheme, id: ExtWidgetId, compact: bool) -> (f32, f32) {
    let (w, h): (f32, f32) = match (theme.family(), id) {
        (FlagshipFamily::ExpressiveTonal, ExtWidgetId::Weather) => (296.0, 138.0),
        (FlagshipFamily::ExpressiveTonal, ExtWidgetId::Pomodoro) => (198.0, 198.0),
        (FlagshipFamily::ExpressiveTonal, ExtWidgetId::LunarDial) => (198.0, 198.0),
        (FlagshipFamily::ExpressiveTonal, ExtWidgetId::PowerDevices) => (278.0, 136.0),
        (FlagshipFamily::ExpressiveTonal, ExtWidgetId::Drives) => (278.0, 136.0),
        (FlagshipFamily::LiquidGlass, ExtWidgetId::Pomodoro) => (198.0, 198.0),
        (FlagshipFamily::LiquidGlass, ExtWidgetId::LunarDial) => (198.0, 198.0),
        (_, ExtWidgetId::Weather) => (296.0, 152.0),
        (_, ExtWidgetId::Calendar) => (264.0, 214.0),
        (_, ExtWidgetId::Pomodoro) => (240.0, 158.0),
        (_, ExtWidgetId::WorldClock) => (284.0, 136.0),
        (_, ExtWidgetId::Network) => (292.0, 142.0),
        (_, ExtWidgetId::Gpu) => (292.0, 142.0),
        (_, ExtWidgetId::Drives) => (284.0, 142.0),
        (_, ExtWidgetId::PowerDevices) => (286.0, 142.0),
        (_, ExtWidgetId::YearMatrix) => (288.0, 168.0),
        (_, ExtWidgetId::LunarDial) => (198.0, 198.0),
        (_, ExtWidgetId::Notes) => (264.0, 186.0),
        (_, ExtWidgetId::SearchBar) => (376.0, 56.0),
        (_, ExtWidgetId::Greeting) => (340.0, 86.0),
        (_, ExtWidgetId::AudioSwitcher) => (316.0, 118.0),
        (_, ExtWidgetId::Clipboard) => (264.0, 138.0),
        (_, ExtWidgetId::Processes) => (268.0, 154.0),
        (_, ExtWidgetId::RecycleBin) => (264.0, 108.0),
    };
    if compact {
        (w * 0.90, (h * 0.86).max(46.0))
    } else {
        (w, h)
    }
}

// ============================================================================
// 8. CORE WIDGET 1 — FLAGSHIP CLOCK (ALL 6 FAMILIES)
// ============================================================================

pub unsafe fn draw_flagship_clock(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    theme: FlagshipTheme,
    variant: FlagshipClockVariant,
    mut out_boxes: Option<&mut [ClockElemBox; 8]>,
    fx_viz: Option<&VizSnapshot>,
) {
    let base_opts = FlagshipStyleOpts {
        show_plate: cfg.dt_show_plate,
        glass_alpha: cfg.dt_glass_alpha,
        default_glass_alpha: 52,
        rim_alpha: cfg.dt_rim_alpha,
        default_rim_alpha: 115,
        rim_width_tenths: 12,
        corner_radius: cfg.dt_corner_radius,
        default_corner_radius: 20,
        custom_accent: if cfg.dt_use_custom_color && !cfg.dt_match_wallpaper { Some(cfg.dt_accent_rgb) } else { None },
        custom_text: if cfg.dt_use_custom_color && !cfg.dt_match_wallpaper { Some(cfg.dt_digits_rgb) } else { None },
        custom_bg: if cfg.dt_use_custom_color && !cfg.dt_match_wallpaper { Some(cfg.dt_bg_rgb) } else { None },
    };
    let tr_card = cfg.dt_elem_transforms[ClockElemId::Card.idx()];
    let (pal, opts) = resolve_pal_with_card(theme, cfg, cfg.dt_match_wallpaper, base_opts, tr_card);
    let (lw, lh) = flagship_clock_logical_size(theme, variant);
    let w = lw * s;
    let h = lh * s;
    let live = cfg.widgets_live_material;
    let _t = dot_anim_time_secs(live, fx_viz);

    let st = GetLocalTime();
    let (time_str, raw_ampm, day_name, date_str) = format_local_clock_strings(&st, cfg.widgets_24h);
    let ampm_str = if cfg.dt_show_ampm { raw_ampm } else { String::new() };
    let hour12 = (st.wHour % 12) as f32;
    let min_f = st.wMinute as f32;
    let sec_f = st.wSecond as f32 + if live { st.wMilliseconds as f32 / 1000.0 } else { 0.0 };
    let sec_a = (sec_f / 60.0) * TAU - FRAC_PI_2;
    let min_a = ((min_f + sec_f / 60.0) / 60.0) * TAU - FRAC_PI_2;
    let hr_a = ((hour12 + min_f / 60.0) / 12.0) * TAU - FRAC_PI_2;

    let card_rect = D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let card_prev = begin_xf(rt, ClockElemId::Card.idx(), tr_card, card_rect, s, &mut boxes_slice);

    let fam = theme.family();
    let base_font = family_font(fam);
    let tr_clk = cfg.dt_elem_transforms[ClockElemId::Clock.idx()];
    let tr_wk = cfg.dt_elem_transforms[ClockElemId::Weekday.idx()];
    let tr_dt = cfg.dt_elem_transforms[ClockElemId::Date.idx()];
    let font_clk = pick_font(&cfg.dt_elem_fonts[ClockElemId::Clock.idx()], pick_font(&cfg.dt_font_clock, base_font));
    let font_sub = pick_font(&cfg.dt_font_sub, pick_font(&cfg.dt_font_day, base_font));
    let font_wk = pick_font(&cfg.dt_elem_fonts[ClockElemId::Weekday.idx()], font_sub);
    let font_dt = pick_font(&cfg.dt_elem_fonts[ClockElemId::Date.idx()], font_sub);
    let clk_fs = elem_fs(tr_clk);
    let wk_fs = elem_fs(tr_wk);
    let dt_fs = elem_fs(tr_dt);
    let stroke = round_stroke(rt);
    let no_plate_sh = if !opts.show_plate || pal.theme.is_borderless() {
        rgba_u32(0x000000, 0.45)
    } else {
        rgba_u32(0, 0.0)
    };

    match (fam, variant) {
        // --------------------------------------------------------------------
        // 01A. ORGANIC TONAL EXPRESSIVE — 12-LOBE SCALLOPED FLOWER ANALOG
        // --------------------------------------------------------------------
        (FlagshipFamily::ExpressiveTonal, FlagshipClockVariant::Primary) => {
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let r = w.min(h) * 0.485;
            if opts.show_plate {
                let flower_fill = if theme == FlagshipTheme::ExpressiveSageClay && opts.custom_bg.is_none() {
                    pal.bg3
                } else {
                    pal.bg
                };
                draw_scalloped_flower(rt, cx, cy, r, 12, 0.068, flower_fill, pal.border, pal.shadow, s);
            }

            // Subtle 12 hour anchor dots inside the lobes
            if let Some(br_m) = solid(rt, elem_border(tr_clk, pal.muted)) {
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * TAU - FRAC_PI_2;
                    let dr = if i % 3 == 0 { 2.3 * s } else { 1.3 * s };
                    let pr = r * 0.76;
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: cx + a.cos() * pr, Y: cy + a.sin() * pr },
                            radiusX: dr,
                            radiusY: dr,
                        },
                        &br_m,
                    );
                }
            }

            // Sweeping subtle second pill dot along the perimeter
            if cfg.dt_show_seconds && tr_clk.visible {
                if let Some(br_acc) = solid(rt, pal.accent) {
                    let sr = r * 0.76;
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: cx + sec_a.cos() * sr, Y: cy + sec_a.sin() * sr },
                            radiusX: 4.0 * s,
                            radiusY: 4.0 * s,
                        },
                        &br_acc,
                    );
                }
            }

            // Chunky rounded Expressive hour & minute hands
            let clk_rc = D2D_RECT_F { left: cx - r * 0.72, top: cy - r * 0.72, right: cx + r * 0.72, bottom: cy + r * 0.72 };
            let clk_prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, clk_rc, s, &mut boxes_slice);
            if cfg.dt_show_clock && tr_clk.visible {
                if let Some(br_fg) = solid(rt, elem_col(tr_clk, pal.fg)) {
                    rt.DrawLine(
                        Vector2 { X: cx, Y: cy },
                        Vector2 { X: cx + hr_a.cos() * r * 0.44, Y: cy + hr_a.sin() * r * 0.44 },
                        &br_fg,
                        9.5 * s,
                        stroke.as_ref(),
                    );
                    rt.DrawLine(
                        Vector2 { X: cx, Y: cy },
                        Vector2 { X: cx + min_a.cos() * r * 0.64, Y: cy + min_a.sin() * r * 0.64 },
                        &br_fg,
                        6.8 * s,
                        stroke.as_ref(),
                    );
                }
                // Terracotta / accent center pivot cap
                if let Some(br_acc) = solid(rt, pal.accent) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 8.5 * s, radiusY: 8.5 * s },
                        &br_acc,
                    );
                }
            }
            end_elem_xf_slot(rt, clk_prev);
        }

        // --------------------------------------------------------------------
        // 01B. ORGANIC TONAL EXPRESSIVE — SPLIT TWO-TONE DIGITAL PILL
        // --------------------------------------------------------------------
        (FlagshipFamily::ExpressiveTonal, FlagshipClockVariant::Secondary) => {
            if opts.show_plate {
                let rad = opts.resolve_radius(lh * 0.49, h * 0.49, s);
                draw_split_pill(rt, card_rect, rad, 0.58, pal.bg, pal.bg2, pal.border, pal.shadow, s);
            }
            let split_x = x + w * 0.58;

            if cfg.dt_show_clock {
                let rc = D2D_RECT_F { left: x + 16.0 * s, top: y + 18.0 * s, right: split_x - 8.0 * s, bottom: y + h * 0.68 };
                let prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, rc, s, &mut boxes_slice);
                if tr_clk.visible {
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_clk, 34.0 * clk_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_clk, pal.fg)),
                    ) {
                        draw_txt_shadow(rt, &time_str, &tf, rc, &br, no_plate_sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.dt_show_weekday || !ampm_str.is_empty() {
                let rc = D2D_RECT_F { left: x + 16.0 * s, top: y + h * 0.65, right: split_x - 8.0 * s, bottom: y + h - 14.0 * s };
                let prev = begin_xf(rt, ClockElemId::Weekday.idx(), tr_wk, rc, s, &mut boxes_slice);
                if tr_wk.visible {
                    let lbl = match (cfg.dt_show_weekday, !ampm_str.is_empty()) {
                        (true, true) => format!("{} • {}", day_name.to_uppercase(), ampm_str),
                        (true, false) => day_name.to_uppercase(),
                        (false, true) => ampm_str.clone(),
                        (false, false) => String::new(),
                    };
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_wk, 10.5 * wk_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_wk, pal.muted)),
                    ) {
                        draw_txt_shadow(rt, &lbl, &tf, rc, &br, no_plate_sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            // Right split half: bold date number + month badge
            if cfg.dt_show_date {
                let dt_rc = D2D_RECT_F { left: split_x + 4.0 * s, top: y + 14.0 * s, right: x + w - 14.0 * s, bottom: y + h - 14.0 * s };
                let prev = begin_xf(rt, ClockElemId::Date.idx(), tr_dt, dt_rc, s, &mut boxes_slice);
                if tr_dt.visible {
                    let rc_d = D2D_RECT_F { left: split_x + 4.0 * s, top: y + 18.0 * s, right: x + w - 16.0 * s, bottom: y + h * 0.66 };
                    let day_num = format!("{:02}", st.wDay);
                    let col_r = elem_col(tr_dt, if opts.show_plate { pal.fg_on_bg2 } else { pal.fg });
                    let f_d = pick_font(&cfg.dt_elem_fonts[ClockElemId::Date.idx()], font_clk);
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, f_d, 34.0 * dt_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_EXTRA_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, col_r),
                    ) {
                        draw_txt_shadow(rt, &day_num, &tf, rc_d, &br, no_plate_sh, s);
                    }
                    let rc_m = D2D_RECT_F { left: split_x + 8.0 * s, top: y + h * 0.64, right: x + w - 18.0 * s, bottom: y + h - 14.0 * s };
                    let m_lbl = crate::i18n::tr_month(st.wMonth as u32).to_uppercase();
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_dt, 10.5 * dt_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, col_r),
                    ) {
                        draw_txt_shadow(rt, &m_lbl, &tf, rc_m, &br, no_plate_sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
        }

        // --------------------------------------------------------------------
        // 02A. TRUE LIQUID GLASS — PURE CIRCULAR OPTICAL GLASS ANALOG DIAL
        // --------------------------------------------------------------------
        (FlagshipFamily::LiquidGlass, FlagshipClockVariant::Primary) => {
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let r = w.min(h) * 0.475;
            draw_flagship_circle_opts(rt, cx, cy, r, &pal, opts, s);

            // 60 razor-thin frosted glass radial ticks
            if let (Some(br_maj), Some(br_min)) = (solid(rt, elem_border(tr_clk, pal.fg)), solid(rt, pal.muted)) {
                for i in 0..60 {
                    let a = (i as f32 / 60.0) * TAU - FRAC_PI_2;
                    let is_hr = i % 5 == 0;
                    let r_out = r * 0.91;
                    let r_in = if is_hr { r * 0.78 } else { r * 0.85 };
                    rt.DrawLine(
                        Vector2 { X: cx + a.cos() * r_in, Y: cy + a.sin() * r_in },
                        Vector2 { X: cx + a.cos() * r_out, Y: cy + a.sin() * r_out },
                        if is_hr { &br_maj } else { &br_min },
                        (if is_hr { 1.5 } else { 0.85 }) * s,
                        stroke.as_ref(),
                    );
                }
            }

            let clk_rc = D2D_RECT_F { left: cx - r * 0.75, top: cy - r * 0.75, right: cx + r * 0.75, bottom: cy + r * 0.75 };
            let prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, clk_rc, s, &mut boxes_slice);
            if cfg.dt_show_clock && tr_clk.visible {
                let hand_col = elem_col(tr_clk, pal.fg);
                if let Some(br_fg) = solid(rt, hand_col) {
                    rt.DrawLine(
                        Vector2 { X: cx, Y: cy },
                        Vector2 { X: cx + hr_a.cos() * r * 0.46, Y: cy + hr_a.sin() * r * 0.46 },
                        &br_fg,
                        4.0 * s,
                        stroke.as_ref(),
                    );
                    rt.DrawLine(
                        Vector2 { X: cx, Y: cy },
                        Vector2 { X: cx + min_a.cos() * r * 0.68, Y: cy + min_a.sin() * r * 0.68 },
                        &br_fg,
                        2.5 * s,
                        stroke.as_ref(),
                    );
                }
                if cfg.dt_show_seconds {
                    let sec_col = if opts.custom_accent.is_some() { pal.accent } else { pal.accent2 };
                    if let Some(br_acc) = solid(rt, sec_col) {
                        rt.DrawLine(
                            Vector2 { X: cx - sec_a.cos() * r * 0.14, Y: cy - sec_a.sin() * r * 0.14 },
                            Vector2 { X: cx + sec_a.cos() * r * 0.75, Y: cy + sec_a.sin() * r * 0.75 },
                            &br_acc,
                            1.1 * s,
                            stroke.as_ref(),
                        );
                    }
                }
                if let (Some(br_fg), Some(br_in)) = (solid(rt, hand_col), solid(rt, pal.accent_fg)) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 4.8 * s, radiusY: 4.8 * s }, &br_fg);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 2.0 * s, radiusY: 2.0 * s }, &br_in);
                }
            }
            end_elem_xf_slot(rt, prev);
        }

        // --------------------------------------------------------------------
        // 02B. TRUE LIQUID GLASS — CLEAN FROSTED DIGITAL CARD
        // --------------------------------------------------------------------
        (FlagshipFamily::LiquidGlass, FlagshipClockVariant::Secondary) => {
            draw_flagship_plate_opts(rt, card_rect, 20.0, &pal, opts, s);
            if cfg.dt_show_clock {
                let rc = D2D_RECT_F { left: x + 16.0 * s, top: y + 18.0 * s, right: x + w - 16.0 * s, bottom: y + h * 0.68 };
                let prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, rc, s, &mut boxes_slice);
                if tr_clk.visible {
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_clk, 46.0 * clk_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_clk, pal.fg)),
                    ) {
                        draw_txt_shadow(rt, &time_str, &tf, rc, &br, rgba_u32(0x000000, 0.24), s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.dt_show_date || cfg.dt_show_weekday || !ampm_str.is_empty() {
                let rc = D2D_RECT_F { left: x + 16.0 * s, top: y + h * 0.66, right: x + w - 16.0 * s, bottom: y + h - 14.0 * s };
                let prev = begin_xf(rt, ClockElemId::Date.idx(), tr_dt, rc, s, &mut boxes_slice);
                if tr_dt.visible {
                    let mut parts: Vec<String> = Vec::with_capacity(3);
                    if cfg.dt_show_weekday {
                        parts.push(day_name.chars().take(3).collect::<String>().to_uppercase());
                    }
                    if cfg.dt_show_date {
                        parts.push(date_str.to_uppercase());
                    }
                    if !ampm_str.is_empty() {
                        parts.push(ampm_str.clone());
                    }
                    let sub = parts.join("  •  ");
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_dt, 11.5 * dt_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_dt, pal.muted)),
                    ) {
                        draw_txt_shadow(rt, &sub, &tf, rc, &br, no_plate_sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
        }

        // --------------------------------------------------------------------
        // 03. OVERDROP MINIMAL — WEIGHTLESS / AMOLED / PAPER SPLIT CLOCK
        // --------------------------------------------------------------------
        (FlagshipFamily::OverdropMinimal, _) => {
            draw_flagship_plate_opts(rt, card_rect, 12.0, &pal, opts, s);
            let div_x = x + w * 0.60;
            let sh = no_plate_sh;

            if cfg.dt_show_clock {
                let rc = D2D_RECT_F { left: x + 10.0 * s, top: y + 14.0 * s, right: div_x - 10.0 * s, bottom: y + h - 14.0 * s };
                let prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, rc, s, &mut boxes_slice);
                if tr_clk.visible {
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_clk, 46.0 * clk_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_clk, pal.fg)),
                    ) {
                        draw_txt_shadow(rt, &time_str, &tf, rc, &br, sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            // Razor-thin 1px vertical hairline divider
            if let Some(br_d) = solid(rt, pal.border) {
                rt.DrawLine(
                    Vector2 { X: div_x, Y: y + 22.0 * s },
                    Vector2 { X: div_x, Y: y + h - 22.0 * s },
                    &br_d,
                    1.0 * s,
                    None,
                );
            }
            // Right column: crisp weekday + date + signature vermilion dot
            let rc_top = D2D_RECT_F { left: div_x + 14.0 * s, top: y + 24.0 * s, right: x + w - 12.0 * s, bottom: y + h * 0.54 };
            let rc_bot = D2D_RECT_F { left: div_x + 14.0 * s, top: y + h * 0.52, right: x + w - 12.0 * s, bottom: y + h - 20.0 * s };
            if cfg.dt_show_date {
                let prev = begin_xf(rt, ClockElemId::Date.idx(), tr_dt, rc_top, s, &mut boxes_slice);
                if tr_dt.visible {
                    let d_txt = format!("{} {:02}", crate::i18n::tr_month_short(st.wMonth as u32).to_uppercase(), st.wDay);
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_dt, 17.0 * dt_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_dt, pal.fg)),
                    ) {
                        draw_txt_shadow(rt, &d_txt, &tf, rc_top, &br, sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.dt_show_weekday || !ampm_str.is_empty() {
                let prev = begin_xf(rt, ClockElemId::Weekday.idx(), tr_wk, rc_bot, s, &mut boxes_slice);
                if tr_wk.visible {
                    let w_txt = match (cfg.dt_show_weekday, !ampm_str.is_empty()) {
                        (true, true) => format!("{} · {}", day_name.chars().take(3).collect::<String>().to_uppercase(), ampm_str),
                        (true, false) => day_name.to_uppercase(),
                        (false, true) => ampm_str.clone(),
                        (false, false) => String::new(),
                    };
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_wk, 10.0 * wk_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_wk, pal.muted)),
                    ) {
                        draw_txt_shadow(rt, &w_txt, &tf, rc_bot, &br, sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
                // Vermilion signature pulse dot
                if let Some(br_a) = solid(rt, pal.accent) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: x + w - 18.0 * s, Y: y + 32.0 * s }, radiusX: 3.0 * s, radiusY: 3.0 * s },
                        &br_a,
                    );
                }
            }
        }

        // --------------------------------------------------------------------
        // 04. CLEAN MODULAR BENTO — NATIVE SQUIRCLE CARD
        // --------------------------------------------------------------------
        (FlagshipFamily::ModularBento, _) => {
            draw_flagship_plate_opts(rt, card_rect, 24.0, &pal, opts, s);
            // Top subtle pill badge with weekday + accent dot
            if cfg.dt_show_weekday {
                let pill_r = D2D_RECT_F { left: x + 18.0 * s, top: y + 16.0 * s, right: x + 114.0 * s, bottom: y + 36.0 * s };
                let prev = begin_xf(rt, ClockElemId::Weekday.idx(), tr_wk, pill_r, s, &mut boxes_slice);
                if tr_wk.visible {
                    if opts.show_plate {
                        if let Some(br_p) = solid(rt, pal.bg2) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: pill_r, radiusX: 10.0 * s, radiusY: 10.0 * s }, &br_p);
                        }
                    }
                    if let Some(br_a) = solid(rt, pal.accent) {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE { point: Vector2 { X: pill_r.left + 10.0 * s, Y: (pill_r.top + pill_r.bottom) * 0.5 }, radiusX: 3.2 * s, radiusY: 3.2 * s },
                            &br_a,
                        );
                    }
                    let lbl = day_name.to_uppercase();
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_wk, 9.5 * wk_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_wk, pal.fg)),
                    ) {
                        draw_txt_shadow(rt, &lbl, &tf, D2D_RECT_F { left: pill_r.left + 19.0 * s, ..pill_r }, &br, no_plate_sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.dt_show_date {
                let rc = D2D_RECT_F { left: x + 122.0 * s, top: y + 16.0 * s, right: x + w - 18.0 * s, bottom: y + 36.0 * s };
                let prev = begin_xf(rt, ClockElemId::Date.idx(), tr_dt, rc, s, &mut boxes_slice);
                if tr_dt.visible {
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_dt, 10.0 * dt_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                        solid(rt, elem_col(tr_dt, pal.muted)),
                    ) {
                        draw_txt_shadow(rt, &date_str, &tf, rc, &br, no_plate_sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.dt_show_clock {
                let rc = D2D_RECT_F { left: x + 18.0 * s, top: y + 44.0 * s, right: x + w - 18.0 * s, bottom: y + h - 16.0 * s };
                let prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, rc, s, &mut boxes_slice);
                if tr_clk.visible {
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, font_clk, 48.0 * clk_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_clk, pal.fg)),
                    ) {
                        draw_txt_shadow(rt, &time_str, &tf, rc, &br, no_plate_sh, s);
                    }
                    if !ampm_str.is_empty() {
                        if let (Some(tf_a), Some(br_m)) = (
                            make_tf(dw, custom_fonts, font_sub, 12.0 * clk_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                            solid(rt, pal.accent),
                        ) {
                            draw_txt_shadow(rt, &ampm_str, &tf_a, D2D_RECT_F { top: rc.top + 24.0 * s, ..rc }, &br_m, no_plate_sh, s);
                        }
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
        }

        // --------------------------------------------------------------------
        // 05. FIELD CONSOLE HARDWARE — RECESSED OLED + MILLED ROTARY DIAL
        // --------------------------------------------------------------------
        (FlagshipFamily::FieldConsole, _) => {
            draw_flagship_plate_opts(rt, card_rect, 16.0, &pal, opts, s);
            // Recessed OLED viewport on the left
            let oled = D2D_RECT_F { left: x + 16.0 * s, top: y + 26.0 * s, right: x + w * 0.62, bottom: y + h - 16.0 * s };
            if opts.show_plate {
                if let Some(br_o) = solid(rt, pal.bg2) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: oled, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_o);
                }
                if let Some(br_b) = solid(rt, pal.border) {
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: oled, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_b, 1.0 * s, None);
                }
            }
            // Engraved top chassis legend + glowing green/orange status pinhole
            if let (Some(tf), Some(br)) = (
                make_tf(dw, custom_fonts, pick_font(&cfg.dt_font_sub, "Bahnschrift"), 8.5 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                solid(rt, pal.muted),
            ) {
                draw_txt_shadow(rt, "CLK-01 // SYNC", &tf, D2D_RECT_F { left: x + 18.0 * s, top: y + 8.0 * s, right: x + w * 0.62, bottom: y + 23.0 * s }, &br, no_plate_sh, s);
            }
            if let Some(br_led) = solid(rt, pal.accent) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + w - 22.0 * s, Y: y + 16.0 * s }, radiusX: 3.0 * s, radiusY: 3.0 * s }, &br_led);
            }
            if cfg.dt_show_clock {
                let rc = D2D_RECT_F { left: oled.left + 8.0 * s, top: oled.top + 8.0 * s, right: oled.right - 8.0 * s, bottom: oled.bottom - 24.0 * s };
                let prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, rc, s, &mut boxes_slice);
                if tr_clk.visible {
                    let f_fc = pick_font(&cfg.dt_elem_fonts[ClockElemId::Clock.idx()], pick_font(&cfg.dt_font_clock, "Consolas"));
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, f_fc, 33.0 * clk_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_clk, if opts.show_plate { pal.fg_on_bg2 } else { pal.fg })),
                    ) {
                        draw_txt_shadow(rt, &time_str, &tf, rc, &br, no_plate_sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.dt_show_date || cfg.dt_show_weekday || !ampm_str.is_empty() {
                let rc = D2D_RECT_F { left: oled.left + 8.0 * s, top: oled.bottom - 24.0 * s, right: oled.right - 8.0 * s, bottom: oled.bottom - 4.0 * s };
                let prev = begin_xf(rt, ClockElemId::Date.idx(), tr_dt, rc, s, &mut boxes_slice);
                if tr_dt.visible {
                    let mut parts: Vec<String> = Vec::with_capacity(3);
                    if cfg.dt_show_weekday {
                        parts.push(day_name.chars().take(3).collect::<String>().to_uppercase());
                    }
                    if cfg.dt_show_date {
                        parts.push(date_str.to_uppercase());
                    }
                    if !ampm_str.is_empty() {
                        parts.push(ampm_str.clone());
                    }
                    let sub = parts.join(" ");
                    let f_dt_fc = pick_font(&cfg.dt_elem_fonts[ClockElemId::Date.idx()], pick_font(&cfg.dt_font_sub, "Consolas"));
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, f_dt_fc, 9.0 * dt_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_dt, pal.accent)),
                    ) {
                        draw_txt_shadow(rt, &sub, &tf, rc, &br, no_plate_sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            // Right half: Physical Milled Rotary Seconds Dial
            let dial_cx = x + w * 0.81;
            let dial_cy = y + h * 0.55;
            if cfg.dt_show_seconds {
                let tr_orb = cfg.dt_elem_transforms[ClockElemId::Orb.idx()];
                let dial_rc = D2D_RECT_F { left: dial_cx - 34.0 * s, top: dial_cy - 34.0 * s, right: dial_cx + 34.0 * s, bottom: y + h - 8.0 * s };
                let prev = begin_xf(rt, ClockElemId::Orb.idx(), tr_orb, dial_rc, s, &mut boxes_slice);
                if tr_orb.visible {
                    draw_rotary_dial(rt, dial_cx, dial_cy, 31.0 * s, sec_f / 60.0, elem_col(tr_orb, pal.accent), &pal, s);
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, pick_font(&cfg.dt_font_sub, "Bahnschrift"), 8.5 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, pal.muted),
                    ) {
                        draw_txt_shadow(rt, &format!("{:02}S", st.wSecond), &tf, D2D_RECT_F { left: dial_cx - 24.0 * s, top: y + h - 22.0 * s, right: dial_cx + 24.0 * s, bottom: y + h - 8.0 * s }, &br, no_plate_sh, s);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
        }

        // --------------------------------------------------------------------
        // 06. CHRONO LCD 1984 — 7-SEGMENT GHOST LCD WATCH FACE
        // --------------------------------------------------------------------
        (FlagshipFamily::ChronoLcd, _) => {
            draw_flagship_plate_opts(rt, card_rect, 14.0, &pal, opts, s);
            let pad = 12.0 * s;
            let in_l = x + pad;
            let in_r = x + w - pad;
            let in_t = y + pad;
            let in_b = y + h - pad;

            // Top LCD status row: [24H/12H] [CHR] + weekday + day number
            if cfg.widgets_24h || cfg.dt_show_ampm {
                draw_lcd_badge(
                    rt,
                    dw,
                    custom_fonts,
                    if cfg.widgets_24h { "24H" } else if ampm_str == "PM" { "PM" } else { "AM" },
                    D2D_RECT_F { left: in_l + 4.0 * s, top: in_t + 4.0 * s, right: in_l + 36.0 * s, bottom: in_t + 20.0 * s },
                    true,
                    &pal,
                    s,
                );
            }
            draw_lcd_badge(
                rt,
                dw,
                custom_fonts,
                "CHR",
                D2D_RECT_F { left: in_l + 42.0 * s, top: in_t + 4.0 * s, right: in_l + 74.0 * s, bottom: in_t + 20.0 * s },
                false,
                &pal,
                s,
            );
            if cfg.dt_show_date || cfg.dt_show_weekday {
                let d_rc = D2D_RECT_F { left: in_l + 80.0 * s, top: in_t + 2.0 * s, right: in_r - 4.0 * s, bottom: in_t + 22.0 * s };
                let prev = begin_xf(rt, ClockElemId::Date.idx(), tr_dt, d_rc, s, &mut boxes_slice);
                if tr_dt.visible {
                    let d_lbl = match (cfg.dt_show_weekday, cfg.dt_show_date) {
                        (true, true) => format!("{} {:02}-{:02}", day_name.chars().take(2).collect::<String>().to_uppercase(), st.wMonth, st.wDay),
                        (true, false) => day_name.to_uppercase(),
                        (false, true) => format!("{:02}-{:02}", st.wMonth, st.wDay),
                        (false, false) => String::new(),
                    };
                    let f_dt_lcd = pick_font(&cfg.dt_elem_fonts[ClockElemId::Date.idx()], pick_font(&cfg.dt_font_sub, "Consolas"));
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, f_dt_lcd, 11.0 * dt_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                        solid(rt, elem_col(tr_dt, pal.fg)),
                    ) {
                        draw_txt(rt, &d_lbl, &tf, d_rc, &br);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            // Hairline horizontal LCD divider
            if let Some(br_d) = solid(rt, pal.track) {
                rt.DrawLine(Vector2 { X: in_l + 4.0 * s, Y: in_t + 25.0 * s }, Vector2 { X: in_r - 4.0 * s, Y: in_t + 25.0 * s }, &br_d, 1.0 * s, None);
            }

            // Main 7-segment HH:MM + optional small 7-segment SS with unlit ghost 88:88
            if cfg.dt_show_clock {
                let colon_on = !live || (st.wMilliseconds < 520);
                let dw_main = 31.0 * s;
                let dh_main = 56.0 * s;
                let gap_main = 7.0 * s;
                let dw_sec = 16.0 * s;
                let dh_sec = 28.0 * s;
                let main_w = measure_seven_seg_text(&time_str, dw_main, gap_main);
                let sec_str = format!("{:02}", st.wSecond);
                let sec_w = measure_seven_seg_text(&sec_str, dw_sec, 4.0 * s);
                let total_w = if cfg.dt_show_seconds { main_w + 10.0 * s + sec_w } else { main_w };
                let tx = (in_l + in_r) * 0.5 - total_w * 0.5;
                let ty = in_t + 34.0 * s;
                let rc_clk = D2D_RECT_F { left: tx, top: ty, right: tx + total_w, bottom: ty + dh_main };
                let prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, rc_clk, s, &mut boxes_slice);
                if tr_clk.visible {
                    let seg_col = elem_col(tr_clk, pal.fg);
                    draw_seven_seg_text(rt, &time_str, tx, ty, dw_main, dh_main, gap_main, seg_col, pal.ghost, colon_on);
                    if cfg.dt_show_seconds {
                        draw_seven_seg_text(rt, &sec_str, tx + main_w + 10.0 * s, ty + dh_main - dh_sec, dw_sec, dh_sec, 4.0 * s, seg_col, pal.ghost, true);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }

            // Bottom micro LCD seconds sweep bar
            if cfg.dt_show_seconds {
                draw_lcd_bar(
                    rt,
                    D2D_RECT_F { left: in_l + 6.0 * s, top: in_b - 9.0 * s, right: in_r - 6.0 * s, bottom: in_b - 4.0 * s },
                    20,
                    sec_f / 60.0,
                    &pal,
                    s,
                );
            }
        }
    }

    end_elem_xf_slot(rt, card_prev);
}

// ============================================================================
// 9. CORE WIDGET 2 — FLAGSHIP MUSIC PLAYER (ALL 6 FAMILIES)
// ============================================================================

pub unsafe fn draw_flagship_music(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    theme: FlagshipTheme,
    snap: &MediaSnapshot,
    cover_bmp: Option<&ID2D1Bitmap>,
    bands: &[f32; 12],
    hovered: WidgetHitZone,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
    fx_viz: Option<&VizSnapshot>,
) {
    let base_opts = FlagshipStyleOpts {
        show_plate: cfg.music_show_plate,
        glass_alpha: cfg.music_glass_alpha,
        default_glass_alpha: 55,
        rim_alpha: cfg.music_rim_alpha,
        default_rim_alpha: 125,
        rim_width_tenths: 12,
        corner_radius: cfg.music_corner_radius,
        default_corner_radius: 22,
        custom_accent: if cfg.music_use_custom_color && !cfg.music_match_wallpaper { Some(cfg.music_accent_rgb) } else { None },
        custom_text: if cfg.music_use_custom_color && !cfg.music_match_wallpaper { Some(cfg.music_text_rgb) } else { None },
        custom_bg: if cfg.music_use_custom_color && !cfg.music_match_wallpaper { Some(cfg.music_bg_rgb) } else { None },
    };
    let tr_cov = cfg.music_elem_transforms[0];
    let tr_title = cfg.music_elem_transforms[1];
    let tr_artist = cfg.music_elem_transforms[2];
    let tr_ctrl = cfg.music_elem_transforms[3];
    let tr_viz = cfg.music_elem_transforms[4];
    let tr_card = cfg.music_elem_transforms[5];
    let (pal, opts) = resolve_pal_with_card(theme, cfg, cfg.music_match_wallpaper, base_opts, tr_card);
    let (lw, lh) = flagship_music_logical_size(theme);
    let w = lw * s;
    let h = lh * s;
    let live = cfg.widgets_live_material;
    let t = dot_anim_time_secs(live, fx_viz);

    let title = if snap.title.trim().is_empty() {
        "Midnight Horizon"
    } else {
        snap.title.trim()
    };
    let artist = if snap.artist.trim().is_empty() {
        "Aura Soundscape"
    } else {
        snap.artist.trim()
    };
    let progress = if snap.is_playing && live {
        (0.32 + (t * 0.015).fract() * 0.45).clamp(0.08, 0.94)
    } else {
        0.58
    };
    let audio_energy = (bands.iter().copied().sum::<f32>() / 12.0).clamp(0.0, 1.0);
    let btns = flagship_music_button_layout(theme);

    let card_rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let card_prev = begin_xf(rt, 5, tr_card, card_rect, s, &mut boxes_slice);

    let fam = theme.family();
    let base_font = family_font(fam);
    let font_title = pick_font(&cfg.music_elem_fonts[1], pick_font(&cfg.music_font_title, base_font));
    let font_artist = pick_font(&cfg.music_elem_fonts[2], pick_font(&cfg.music_font_artist, base_font));
    let m_fs = (cfg.music_font_scale_pct as f32 / 100.0).clamp(0.70, 1.45);
    let title_fs = m_fs * elem_fs(tr_title);
    let artist_fs = m_fs * elem_fs(tr_artist);
    let sh_np = if !opts.show_plate || pal.theme.is_borderless() || pal.theme == FlagshipTheme::GlassClearFrosted {
        rgba_u32(0x000000, 0.56)
    } else {
        rgba_u32(0, 0.0)
    };

    let draw_album_cover = |rt: &ID2D1RenderTarget, rect: D2D_RECT_F, rad: f32| {
        let rr = D2D1_ROUNDED_RECT { rect, radiusX: rad, radiusY: rad };
        if let Some(bmp) = cover_bmp {
            if let Ok(factory) = rt.GetFactory() {
                if let Ok(geo) = factory.CreateRoundedRectangleGeometry(&rr) {
                    let mut lp = D2D1_LAYER_PARAMETERS1::default();
                    lp.contentBounds = rect;
                    lp.geometricMask = std::mem::ManuallyDrop::new(Some(geo.into()));
                    lp.maskAntialiasMode = D2D1_ANTIALIAS_MODE_PER_PRIMITIVE;
                    lp.maskTransform = Matrix3x2::identity();
                    lp.opacity = 1.0;
                    if let Ok(layer) = rt.CreateLayer(None) {
                        rt.PushLayer(
                            &windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS {
                                contentBounds: lp.contentBounds,
                                geometricMask: lp.geometricMask.clone(),
                                maskAntialiasMode: lp.maskAntialiasMode,
                                maskTransform: lp.maskTransform,
                                opacity: 1.0,
                                opacityBrush: std::mem::ManuallyDrop::new(None),
                                layerOptions: windows::Win32::Graphics::Direct2D::D2D1_LAYER_OPTIONS_NONE,
                            },
                            &layer,
                        );
                        rt.DrawBitmap(bmp, Some(&rect), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                        rt.PopLayer();
                    }
                    let _ = std::mem::ManuallyDrop::into_inner(lp.geometricMask);
                }
            }
        } else {
            if let Some(br_c) = solid(rt, elem_col(tr_cov, pal.bg3)) {
                rt.FillRoundedRectangle(&rr, &br_c);
            }
            let cx = (rect.left + rect.right) * 0.5;
            let cy = (rect.top + rect.bottom) * 0.5;
            let cr = (rect.right - rect.left) * 0.28;
            if let Some(br_a) = solid(rt, pal.accent) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: cr, radiusY: cr }, &br_a);
            }
            if let Some(br_bg) = solid(rt, pal.bg) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: cr * 0.34, radiusY: cr * 0.34 }, &br_bg);
            }
        }
        let cov_border = elem_border(tr_cov, pal.border);
        if cov_border.a > 0.01 {
            if let Some(br_b) = solid(rt, cov_border) {
                rt.DrawRoundedRectangle(&rr, &br_b, (if tr_cov.border_rgb.is_some() { 1.6 } else { 0.9 }) * s, None);
            }
        }
    };

    match fam {
        // --------------------------------------------------------------------
        // 01. ORGANIC TONAL EXPRESSIVE — SPLIT SQUIRCLE + LIVE WAVY SCRUBBER
        // --------------------------------------------------------------------
        FlagshipFamily::ExpressiveTonal => {
            if opts.show_plate {
                let right_tone = if theme == FlagshipTheme::ExpressiveSageClay && opts.custom_bg.is_none() { pal.bg3 } else { pal.bg2 };
                let rad = opts.resolve_radius(24.0, h * 0.49, s);
                draw_split_pill(rt, card_rect, rad, 0.66, pal.bg, right_tone, pal.border, pal.shadow, s);
            }
            let split_x = x + w * 0.66;

            // Cover art (slot 0)
            let cov_r = D2D_RECT_F { left: x + 16.0 * s, top: y + 18.0 * s, right: x + 64.0 * s, bottom: y + 66.0 * s };
            if cfg.music_show_cover {
                let g = begin_xf(rt, 0, tr_cov, cov_r, s, &mut boxes_slice);
                if tr_cov.visible {
                    draw_album_cover(rt, cov_r, 12.0 * s);
                }
                end_elem_xf_slot(rt, g);
            }

            // Title (slot 1) & Artist (slot 2)
            let txt_l = if cfg.music_show_cover && tr_cov.visible { x + 74.0 * s } else { x + 18.0 * s };
            let t_rc = D2D_RECT_F { left: txt_l, top: y + 18.0 * s, right: split_x - 10.0 * s, bottom: y + 46.0 * s };
            let a_rc = D2D_RECT_F { left: txt_l, top: y + 44.0 * s, right: split_x - 10.0 * s, bottom: y + 66.0 * s };
            if cfg.music_show_title {
                let g = begin_xf(rt, 1, tr_title, t_rc, s, &mut boxes_slice);
                if tr_title.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, font_title, 14.0 * title_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_title, pal.fg))) {
                        draw_txt_shadow(rt, title, &tf, t_rc, &br, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if cfg.music_show_artist {
                let g = begin_xf(rt, 2, tr_artist, a_rc, s, &mut boxes_slice);
                if tr_artist.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, font_artist, 10.5 * artist_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_artist, pal.muted))) {
                        draw_txt_shadow(rt, artist, &tf, a_rc, &br, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Signature Live Undulating Sine-Wave Progress Scrubber (slot 4)
            let wave_r = D2D_RECT_F { left: x + 18.0 * s, top: y + 96.0 * s, right: split_x - 14.0 * s, bottom: y + 134.0 * s };
            if cfg.music_show_viz {
                let g = begin_xf(rt, 4, tr_viz, wave_r, s, &mut boxes_slice);
                if tr_viz.visible {
                    let wave_amp = if snap.is_playing && live { (4.8 + audio_energy * 2.5) * s } else { 3.4 * s };
                    let wave_phase = if snap.is_playing && live { t * 3.8 } else { 0.4 };
                    draw_wavy_progress_line(
                        rt,
                        wave_r.left,
                        wave_r.right,
                        (wave_r.top + wave_r.bottom) * 0.5,
                        progress,
                        wave_phase,
                        wave_amp,
                        26.0 * s,
                        3.2 * s,
                        elem_col(tr_viz, pal.accent2),
                        elem_border(tr_viz, pal.accent),
                        pal.track,
                    );
                }
                end_elem_xf_slot(rt, g);
            }

            // Right half: Large Play/Pause Pill + Compact Prev/Next Buttons (slot 3)
            let ctrl_r = D2D_RECT_F { left: split_x + 8.0 * s, top: y + 48.0 * s, right: x + w - 10.0 * s, bottom: y + h - 18.0 * s };
            if cfg.music_show_controls {
                let g = begin_xf(rt, 3, tr_ctrl, ctrl_r, s, &mut boxes_slice);
                if tr_ctrl.visible {
                    let (px, py, _) = btns[1];
                    let play_hov = hovered == WidgetHitZone::MusicPlayPause;
                    let pill_rect = D2D_RECT_F {
                        left: x + (px - 32.0) * s,
                        top: y + (py - 20.0) * s,
                        right: x + (px + 32.0) * s,
                        bottom: y + (py + 20.0) * s,
                    };
                    let ctrl_col = elem_col(tr_ctrl, pal.fg);
                    if let Some(br_p) = solid(rt, if play_hov { pal.accent } else { ctrl_col }) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: pill_rect, radiusX: 20.0 * s, radiusY: 20.0 * s }, &br_p);
                    }
                    draw_transport_glyph(rt, x + px * s, y + py * s, 11.0 * s, if snap.is_playing { 2 } else { 1 }, pal.bg, true, s);

                    for (bi, kind, hz) in [(0usize, 0u8, WidgetHitZone::MusicPrev), (2usize, 3u8, WidgetHitZone::MusicNext)] {
                        let (bx, by, br_rad) = btns[bi];
                        let is_h = hovered == hz;
                        if is_h {
                            if let Some(br_h) = solid(rt, pal.track) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + bx * s, Y: y + by * s }, radiusX: br_rad * s, radiusY: br_rad * s }, &br_h);
                            }
                        }
                        draw_transport_glyph(rt, x + bx * s, y + by * s, 8.5 * s, kind, ctrl_col, true, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // --------------------------------------------------------------------
        // 03. OVERDROP MINIMAL — ULTRA-CLEAN HORIZONTAL STRIP / AMOLED CARD
        // --------------------------------------------------------------------
        FlagshipFamily::OverdropMinimal => {
            draw_flagship_plate_opts(rt, card_rect, 12.0, &pal, opts, s);
            let sh = sh_np;

            let cov_r = D2D_RECT_F { left: x + 14.0 * s, top: y + 20.0 * s, right: x + 64.0 * s, bottom: y + 70.0 * s };
            if cfg.music_show_cover {
                let g = begin_xf(rt, 0, tr_cov, cov_r, s, &mut boxes_slice);
                if tr_cov.visible {
                    draw_album_cover(rt, cov_r, 6.0 * s);
                }
                end_elem_xf_slot(rt, g);
            }

            let txt_l = if cfg.music_show_cover && tr_cov.visible { x + 76.0 * s } else { x + 16.0 * s };
            let t_rc = D2D_RECT_F { left: txt_l, top: y + 22.0 * s, right: x + 194.0 * s, bottom: y + 46.0 * s };
            let a_rc = D2D_RECT_F { left: txt_l, top: y + 45.0 * s, right: x + 194.0 * s, bottom: y + 66.0 * s };
            if cfg.music_show_title {
                let g = begin_xf(rt, 1, tr_title, t_rc, s, &mut boxes_slice);
                if tr_title.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, font_title, 13.5 * title_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_title, pal.fg))) {
                        draw_txt_shadow(rt, title, &tf, t_rc, &br, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if cfg.music_show_artist {
                let g = begin_xf(rt, 2, tr_artist, a_rc, s, &mut boxes_slice);
                if tr_artist.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, font_artist, 10.5 * artist_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_artist, pal.muted))) {
                        draw_txt_shadow(rt, artist, &tf, a_rc, &br, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Thin line-art transport buttons right
            let ctrl_r = D2D_RECT_F { left: x + 198.0 * s, top: y + 36.0 * s, right: x + w - 10.0 * s, bottom: y + 76.0 * s };
            if cfg.music_show_controls {
                let g = begin_xf(rt, 3, tr_ctrl, ctrl_r, s, &mut boxes_slice);
                if tr_ctrl.visible {
                    let ctrl_col = elem_col(tr_ctrl, pal.fg);
                    for (bi, kind, hz) in [
                        (0usize, 0u8, WidgetHitZone::MusicPrev),
                        (1usize, if snap.is_playing { 2u8 } else { 1u8 }, WidgetHitZone::MusicPlayPause),
                        (2usize, 3u8, WidgetHitZone::MusicNext),
                    ] {
                        let (bx, by, _) = btns[bi];
                        let col = if hovered == hz { pal.accent } else { ctrl_col };
                        draw_transport_glyph(rt, x + bx * s, y + by * s, 9.0 * s, kind, col, false, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Ultra-thin 1px hairline scrubber rule + tiny crisp dot
            let prog_r = D2D_RECT_F { left: x + 14.0 * s, top: y + h - 26.0 * s, right: x + w - 14.0 * s, bottom: y + h - 12.0 * s };
            if cfg.music_show_viz {
                let g = begin_xf(rt, 4, tr_viz, prog_r, s, &mut boxes_slice);
                if tr_viz.visible {
                    let py = (prog_r.top + prog_r.bottom) * 0.5;
                    let px = prog_r.left + (prog_r.right - prog_r.left) * progress;
                    if let (Some(br_t), Some(br_f)) = (solid(rt, pal.track), solid(rt, elem_col(tr_viz, pal.fg))) {
                        rt.DrawLine(Vector2 { X: prog_r.left, Y: py }, Vector2 { X: prog_r.right, Y: py }, &br_t, 1.0 * s, None);
                        rt.DrawLine(Vector2 { X: prog_r.left, Y: py }, Vector2 { X: px, Y: py }, &br_f, 1.6 * s, None);
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: 3.4 * s, radiusY: 3.4 * s }, &br_f);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // --------------------------------------------------------------------
        // 05. FIELD CONSOLE HARDWARE — LIVE ANALOG VU METER + BEVELED KEYCAPS
        // --------------------------------------------------------------------
        FlagshipFamily::FieldConsole => {
            draw_flagship_plate_opts(rt, card_rect, 16.0, &pal, opts, s);

            // Top-left recessed OLED track display + Album art mini thumb
            let cov_r = D2D_RECT_F { left: x + 16.0 * s, top: y + 18.0 * s, right: x + 62.0 * s, bottom: y + 64.0 * s };
            if cfg.music_show_cover {
                let g = begin_xf(rt, 0, tr_cov, cov_r, s, &mut boxes_slice);
                if tr_cov.visible {
                    draw_album_cover(rt, cov_r, 6.0 * s);
                }
                end_elem_xf_slot(rt, g);
            }

            let oled = D2D_RECT_F { left: if cfg.music_show_cover && tr_cov.visible { x + 70.0 * s } else { x + 16.0 * s }, top: y + 18.0 * s, right: x + w - 16.0 * s, bottom: y + 64.0 * s };
            if opts.show_plate {
                if let Some(br_o) = solid(rt, pal.bg2) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: oled, radiusX: 7.0 * s, radiusY: 7.0 * s }, &br_o);
                }
            }
            let t_rc = D2D_RECT_F { left: oled.left + 10.0 * s, top: oled.top + 4.0 * s, right: oled.right - 8.0 * s, bottom: oled.top + 25.0 * s };
            let a_rc = D2D_RECT_F { left: oled.left + 10.0 * s, top: oled.top + 24.0 * s, right: oled.right - 8.0 * s, bottom: oled.bottom - 4.0 * s };
            let f_fc_t = pick_font(&cfg.music_elem_fonts[1], pick_font(&cfg.music_font_title, "Consolas"));
            let f_fc_a = pick_font(&cfg.music_elem_fonts[2], pick_font(&cfg.music_font_artist, "Consolas"));
            if cfg.music_show_title {
                let g = begin_xf(rt, 1, tr_title, t_rc, s, &mut boxes_slice);
                if tr_title.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, f_fc_t, 11.5 * title_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_title, if opts.show_plate { pal.fg_on_bg2 } else { pal.fg }))) {
                        draw_txt_shadow(rt, title, &tf, t_rc, &br, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if cfg.music_show_artist {
                let g = begin_xf(rt, 2, tr_artist, a_rc, s, &mut boxes_slice);
                if tr_artist.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, f_fc_a, 9.0 * artist_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_artist, pal.accent))) {
                        draw_txt_shadow(rt, artist, &tf, a_rc, &br, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Bottom-left: Live Bouncing Analog VU Meter (slot 4)
            let vu_r = D2D_RECT_F { left: x + 16.0 * s, top: y + 76.0 * s, right: x + 144.0 * s, bottom: y + h - 16.0 * s };
            if cfg.music_show_viz {
                let g = begin_xf(rt, 4, tr_viz, vu_r, s, &mut boxes_slice);
                if tr_viz.visible {
                    let vu_lvl = if snap.is_playing && live {
                        (0.24 + audio_energy * 0.66 + (t * 6.5).sin() * 0.08).clamp(0.08, 0.96)
                    } else {
                        0.52
                    };
                    let mut vu_pal = pal;
                    vu_pal.accent = elem_col(tr_viz, pal.accent);
                    draw_analog_vu_meter(rt, vu_r, vu_lvl, &vu_pal, s);
                }
                end_elem_xf_slot(rt, g);
            }

            // Bottom-right: Physical Beveled Transport Keycaps (Prev, Signal-Orange Play/Pause, Next)
            let ctrl_r = D2D_RECT_F { left: x + 154.0 * s, top: y + 112.0 * s, right: x + w - 14.0 * s, bottom: y + h - 14.0 * s };
            if cfg.music_show_controls {
                let g = begin_xf(rt, 3, tr_ctrl, ctrl_r, s, &mut boxes_slice);
                if tr_ctrl.visible {
                    let play_fill = elem_col(tr_ctrl, pal.accent);
                    for (bi, kind, hz, is_acc) in [
                        (0usize, 0u8, WidgetHitZone::MusicPrev, false),
                        (1usize, if snap.is_playing { 2u8 } else { 1u8 }, WidgetHitZone::MusicPlayPause, true),
                        (2usize, 3u8, WidgetHitZone::MusicNext, false),
                    ] {
                        let (bx, by, _) = btns[bi];
                        let cap_r = D2D_RECT_F {
                            left: x + (bx - 19.0) * s,
                            top: y + (by - 19.0) * s,
                            right: x + (bx + 19.0) * s,
                            bottom: y + (by + 19.0) * s,
                        };
                        let fill = if is_acc { play_fill } else { pal.bg3 };
                        let glyph_col = if is_acc { pal.accent_fg } else { pal.fg };
                        draw_beveled_keycap(rt, cap_r, 8.0 * s, fill, hovered == hz, if is_acc && snap.is_playing { Some(rgba_u32(0x4ADE80, 0.96)) } else { None }, s);
                        draw_transport_glyph(rt, x + bx * s, y + by * s, 8.0 * s, kind, glyph_col, true, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            // Engraved hardware label above keys
            if cfg.music_show_badge {
                if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, pick_font(&cfg.music_font_artist, "Bahnschrift"), 8.5 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, pal.muted)) {
                    draw_txt_shadow(rt, "TAPE DECK // VU-01", &tf, D2D_RECT_F { left: x + 156.0 * s, top: y + 80.0 * s, right: x + w - 16.0 * s, bottom: y + 98.0 * s }, &br, sh_np, s);
                }
            }
        }

        // --------------------------------------------------------------------
        // 06. CHRONO LCD 1984 — RETRO WALKMAN LCD DECK + 12-BLOCK EQ
        // --------------------------------------------------------------------
        FlagshipFamily::ChronoLcd => {
            draw_flagship_plate_opts(rt, card_rect, 14.0, &pal, opts, s);
            let pad = 13.0 * s;

            let cov_r = D2D_RECT_F { left: x + pad, top: y + pad + 2.0 * s, right: x + pad + 44.0 * s, bottom: y + pad + 46.0 * s };
            if cfg.music_show_cover {
                let g = begin_xf(rt, 0, tr_cov, cov_r, s, &mut boxes_slice);
                if tr_cov.visible {
                    draw_album_cover(rt, cov_r, 4.0 * s);
                }
                end_elem_xf_slot(rt, g);
            }

            if cfg.music_show_badge {
                draw_lcd_badge(
                    rt,
                    dw,
                    custom_fonts,
                    if snap.is_playing { "PLAY" } else { "STOP" },
                    D2D_RECT_F { left: x + w - pad - 42.0 * s, top: y + pad + 2.0 * s, right: x + w - pad, bottom: y + pad + 18.0 * s },
                    snap.is_playing,
                    &pal,
                    s,
                );
            }
            let txt_l = if cfg.music_show_cover && tr_cov.visible { cov_r.right + 10.0 * s } else { x + pad };
            let txt_r = if cfg.music_show_badge { x + w - pad - 48.0 * s } else { x + w - pad - 6.0 * s };
            let t_rc = D2D_RECT_F { left: txt_l, top: y + pad, right: txt_r, bottom: y + pad + 24.0 * s };
            let a_rc = D2D_RECT_F { left: txt_l, top: y + pad + 23.0 * s, right: x + w - pad - 6.0 * s, bottom: y + pad + 44.0 * s };
            let f_lcd_t = pick_font(&cfg.music_elem_fonts[1], pick_font(&cfg.music_font_title, "Consolas"));
            let f_lcd_a = pick_font(&cfg.music_elem_fonts[2], pick_font(&cfg.music_font_artist, "Consolas"));
            if cfg.music_show_title {
                let g = begin_xf(rt, 1, tr_title, t_rc, s, &mut boxes_slice);
                if tr_title.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, f_lcd_t, 12.0 * title_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_title, pal.fg))) {
                        draw_txt_shadow(rt, &title.to_uppercase(), &tf, t_rc, &br, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if cfg.music_show_artist {
                let g = begin_xf(rt, 2, tr_artist, a_rc, s, &mut boxes_slice);
                if tr_artist.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, f_lcd_a, 9.5 * artist_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_artist, pal.muted))) {
                        draw_txt_shadow(rt, &artist.to_uppercase(), &tf, a_rc, &br, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Segmented LCD 12-bar audio visualizer + progress track (slot 4)
            let eq_r = D2D_RECT_F { left: x + pad, top: y + 72.0 * s, right: x + w - pad, bottom: y + 108.0 * s };
            if cfg.music_show_viz {
                let g = begin_xf(rt, 4, tr_viz, eq_r, s, &mut boxes_slice);
                if tr_viz.visible {
                    let cols = 12;
                    let rows = 5;
                    let cw = (eq_r.right - eq_r.left - (cols - 1) as f32 * 3.0 * s) / cols as f32;
                    let ch = (eq_r.bottom - eq_r.top - 10.0 * s - (rows - 1) as f32 * 2.0 * s) / rows as f32;
                    let eq_col = elem_col(tr_viz, pal.fg);
                    if let (Some(br_on), Some(br_off)) = (solid(rt, eq_col), solid(rt, pal.ghost)) {
                        for c in 0..cols {
                            let lvl = if snap.is_playing {
                                (bands[c] * 1.15).clamp(0.16, 1.0)
                            } else {
                                0.22 + ((c * 37) % 5) as f32 * 0.12
                            };
                            let lit_rows = (lvl * rows as f32).round() as usize;
                            for r_i in 0..rows {
                                let bx = eq_r.left + c as f32 * (cw + 3.0 * s);
                                let by = eq_r.bottom - 10.0 * s - (r_i + 1) as f32 * ch - r_i as f32 * 2.0 * s;
                                rt.FillRectangle(
                                    &D2D_RECT_F { left: bx, top: by, right: bx + cw, bottom: by + ch },
                                    if r_i < lit_rows { &br_on } else { &br_off },
                                );
                            }
                        }
                    }
                    let mut bar_pal = pal;
                    bar_pal.fg = eq_col;
                    draw_lcd_bar(
                        rt,
                        D2D_RECT_F { left: eq_r.left, top: eq_r.bottom - 6.0 * s, right: eq_r.right, bottom: eq_r.bottom - 2.0 * s },
                        22,
                        progress,
                        &bar_pal,
                        s,
                    );
                }
                end_elem_xf_slot(rt, g);
            }

            // Retro boxed transport keys (slot 3)
            let ctrl_r = D2D_RECT_F { left: x + 76.0 * s, top: y + 118.0 * s, right: x + w - 76.0 * s, bottom: y + h - 12.0 * s };
            if cfg.music_show_controls {
                let g = begin_xf(rt, 3, tr_ctrl, ctrl_r, s, &mut boxes_slice);
                if tr_ctrl.visible {
                    let ctrl_col = elem_col(tr_ctrl, pal.fg);
                    for (bi, kind, hz) in [
                        (0usize, 0u8, WidgetHitZone::MusicPrev),
                        (1usize, if snap.is_playing { 2u8 } else { 1u8 }, WidgetHitZone::MusicPlayPause),
                        (2usize, 3u8, WidgetHitZone::MusicNext),
                    ] {
                        let (bx, by, rad) = btns[bi];
                        let br = D2D_RECT_F { left: x + (bx - rad) * s, top: y + (by - 12.0) * s, right: x + (bx + rad) * s, bottom: y + (by + 12.0) * s };
                        let inv = bi == 1 || hovered == hz;
                        if let Some(b) = solid(rt, if inv { ctrl_col } else { pal.ghost }) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: 3.0 * s, radiusY: 3.0 * s }, &b);
                        }
                        draw_transport_glyph(rt, x + bx * s, y + by * s, 7.0 * s, kind, if inv { pal.bg2 } else { ctrl_col }, true, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // --------------------------------------------------------------------
        // 02 & 04. TRUE LIQUID GLASS & CLEAN MODULAR BENTO MUSIC CARDS
        // --------------------------------------------------------------------
        FlagshipFamily::LiquidGlass | FlagshipFamily::ModularBento => {
            let def_rad = if fam == FlagshipFamily::LiquidGlass { 20.0 } else { 24.0 };
            draw_flagship_plate_opts(rt, card_rect, def_rad, &pal, opts, s);

            let cov_r = D2D_RECT_F { left: x + 18.0 * s, top: y + 18.0 * s, right: x + 72.0 * s, bottom: y + 72.0 * s };
            if cfg.music_show_cover {
                let g = begin_xf(rt, 0, tr_cov, cov_r, s, &mut boxes_slice);
                if tr_cov.visible {
                    draw_album_cover(rt, cov_r, 12.0 * s);
                }
                end_elem_xf_slot(rt, g);
            }

            let txt_l = if cfg.music_show_cover && tr_cov.visible { x + 84.0 * s } else { x + 18.0 * s };
            let t_rc = D2D_RECT_F { left: txt_l, top: y + 22.0 * s, right: x + w - 18.0 * s, bottom: y + 48.0 * s };
            let a_rc = D2D_RECT_F { left: txt_l, top: y + 46.0 * s, right: x + w - 18.0 * s, bottom: y + 68.0 * s };
            if cfg.music_show_title {
                let g = begin_xf(rt, 1, tr_title, t_rc, s, &mut boxes_slice);
                if tr_title.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, font_title, 14.5 * title_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_title, pal.fg))) {
                        draw_txt_shadow(rt, title, &tf, t_rc, &br, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if cfg.music_show_artist {
                let g = begin_xf(rt, 2, tr_artist, a_rc, s, &mut boxes_slice);
                if tr_artist.visible {
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, font_artist, 11.0 * artist_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr_artist, pal.muted))) {
                        draw_txt_shadow(rt, artist, &tf, a_rc, &br, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Clean Hairline / Rounded Scrubber Bar (slot 4)
            let prog_r = D2D_RECT_F { left: x + 18.0 * s, top: y + 88.0 * s, right: x + w - 18.0 * s, bottom: y + 104.0 * s };
            if cfg.music_show_viz {
                let g = begin_xf(rt, 4, tr_viz, prog_r, s, &mut boxes_slice);
                if tr_viz.visible {
                    let py = (prog_r.top + prog_r.bottom) * 0.5;
                    let px = prog_r.left + (prog_r.right - prog_r.left) * progress;
                    let th = if fam == FlagshipFamily::LiquidGlass { 2.4 * s } else { 4.2 * s };
                    let stroke = round_stroke(rt);
                    if let (Some(br_t), Some(br_f)) = (solid(rt, pal.track), solid(rt, elem_col(tr_viz, pal.fg))) {
                        rt.DrawLine(Vector2 { X: prog_r.left, Y: py }, Vector2 { X: prog_r.right, Y: py }, &br_t, th, stroke.as_ref());
                        rt.DrawLine(Vector2 { X: prog_r.left, Y: py }, Vector2 { X: px, Y: py }, &br_f, th, stroke.as_ref());
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: 4.5 * s, radiusY: 4.5 * s }, &br_f);
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            // Clean Transport Buttons (slot 3)
            let ctrl_r = D2D_RECT_F { left: x + 76.0 * s, top: y + 116.0 * s, right: x + w - 76.0 * s, bottom: y + h - 12.0 * s };
            if cfg.music_show_controls {
                let g = begin_xf(rt, 3, tr_ctrl, ctrl_r, s, &mut boxes_slice);
                if tr_ctrl.visible {
                    let ctrl_col = elem_col(tr_ctrl, pal.fg);
                    for (bi, kind, hz) in [
                        (0usize, 0u8, WidgetHitZone::MusicPrev),
                        (1usize, if snap.is_playing { 2u8 } else { 1u8 }, WidgetHitZone::MusicPlayPause),
                        (2usize, 3u8, WidgetHitZone::MusicNext),
                    ] {
                        let (bx, by, rad) = btns[bi];
                        let is_play = bi == 1;
                        let is_h = hovered == hz;
                        if fam == FlagshipFamily::LiquidGlass {
                            let bg_col = if is_play || is_h { pal.bg3 } else { pal.bg2 };
                            if let Some(br_b) = solid(rt, bg_col) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + bx * s, Y: y + by * s }, radiusX: rad * s, radiusY: rad * s }, &br_b);
                            }
                            if let Some(br_r) = solid(rt, elem_border(tr_ctrl, pal.border)) {
                                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + bx * s, Y: y + by * s }, radiusX: rad * s, radiusY: rad * s }, &br_r, 1.0 * s, None);
                            }
                            draw_transport_glyph(rt, x + bx * s, y + by * s, (if is_play { 8.5 } else { 7.0 }) * s, kind, ctrl_col, true, s);
                        } else {
                            if is_h {
                                if let Some(br_h) = solid(rt, pal.bg2) {
                                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + bx * s, Y: y + by * s }, radiusX: rad * s, radiusY: rad * s }, &br_h);
                                }
                            }
                            draw_transport_glyph(rt, x + bx * s, y + by * s, (if is_play { 11.5 } else { 9.0 }) * s, kind, ctrl_col, true, s);
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }
    }

    end_elem_xf_slot(rt, card_prev);
}

// ============================================================================
// 10. CORE WIDGET 3 — FLAGSHIP SYSTEM VITALS (ALL 6 FAMILIES)
// ============================================================================

pub unsafe fn draw_flagship_vitals(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    theme: FlagshipTheme,
    cpu_pct: f32,
    ram_pct: f32,
    hovered: WidgetHitZone,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
    fx_viz: Option<&VizSnapshot>,
) {
    let base_opts = FlagshipStyleOpts {
        show_plate: cfg.vitals_show_plate,
        glass_alpha: cfg.vitals_glass_alpha,
        default_glass_alpha: 55,
        rim_alpha: cfg.vitals_rim_alpha,
        default_rim_alpha: 120,
        rim_width_tenths: 12,
        corner_radius: cfg.vitals_corner_radius,
        default_corner_radius: 18,
        custom_accent: if cfg.vitals_use_custom_color && !cfg.vitals_match_wallpaper { Some(cfg.vitals_accent_rgb) } else { None },
        custom_text: if cfg.vitals_use_custom_color && !cfg.vitals_match_wallpaper { Some(cfg.vitals_text_rgb) } else { None },
        custom_bg: if cfg.vitals_use_custom_color && !cfg.vitals_match_wallpaper { Some(cfg.vitals_bg_rgb) } else { None },
    };
    let tr_card = cfg.vitals_elem_transforms[5];
    let (pal, opts) = resolve_pal_with_card(theme, cfg, cfg.vitals_match_wallpaper, base_opts, tr_card);
    let show_power = cfg.vitals_show_buttons;
    let (lw, lh) = flagship_vitals_logical_size(theme, show_power);
    let w = lw * s;
    let h = lh * s;
    let body_w = (if show_power { lw - 64.0 } else { lw }) * s;
    let cpu_f = (cpu_pct / 100.0).clamp(0.0, 1.0);
    let ram_f = (ram_pct / 100.0).clamp(0.0, 1.0);
    let (bat_pct, _, _) = query_system_power();
    let bat_f = (bat_pct as f32 / 100.0).clamp(0.0, 1.0);
    let _t = dot_anim_time_secs(cfg.widgets_live_material, fx_viz);

    let full_rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let body_rect = D2D_RECT_F { left: x, top: y, right: x + body_w, bottom: y + h };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let prev = begin_xf(rt, 5, tr_card, full_rect, s, &mut boxes_slice);

    let fam = theme.family();
    let base_font = family_font(fam);
    let font_val = pick_font(&cfg.vitals_font_val, base_font);
    let font_lbl = pick_font(&cfg.vitals_font_lbl, base_font);
    let v_fs = (cfg.vitals_font_scale_pct as f32 / 100.0).clamp(0.70, 1.45);
    let sh_np = if !opts.show_plate || pal.theme.is_borderless() || pal.theme == FlagshipTheme::GlassClearFrosted {
        rgba_u32(0x000000, 0.56)
    } else {
        rgba_u32(0, 0.0)
    };

    match fam {
        // 01. ORGANIC TONAL EXPRESSIVE — SPLIT TWO-TONE CAPSULE (LAVENDER/PLUM OR SAGE/CLAY)
        FlagshipFamily::ExpressiveTonal => {
            let (left_bg, right_bg, left_fg, right_fg, left_bar, right_bar) = match theme {
                FlagshipTheme::ExpressiveSageClay if !cfg.vitals_use_custom_color && opts.custom_bg.is_none() && opts.glass_alpha == opts.default_glass_alpha => (
                    rgba_u32(0xDFD5EA, 0.99),
                    rgba_u32(0x5E4568, 0.99),
                    rgba_u32(0x3B2844, 0.96),
                    rgba_u32(0xFBF8FD, 0.97),
                    rgba_u32(0x5E4568, 0.95),
                    rgba_u32(0xEDE6F5, 0.95),
                ),
                FlagshipTheme::ExpressiveDeepDark => (
                    pal.bg,
                    pal.bg2,
                    pal.fg,
                    pal.fg,
                    pal.accent2,
                    pal.accent,
                ),
                _ => (pal.bg, pal.bg2, pal.fg, if opts.show_plate { pal.fg_on_bg2 } else { pal.fg }, pal.accent, pal.accent2),
            };
            if opts.show_plate {
                let rad = opts.resolve_radius(lh * 0.48, h * 0.48, s);
                draw_split_pill(rt, body_rect, rad, 0.50, left_bg, right_bg, pal.border, pal.shadow, s);
            }
            let mid = x + body_w * 0.5;
            let halves = [
                (cfg.vitals_show_cpu, "CPU", format!("{}%", cpu_pct.round() as u32), cpu_f, x + 20.0 * s, mid - 12.0 * s, left_fg, left_bar),
                (cfg.vitals_show_ram, "RAM", format!("{}%", ram_pct.round() as u32), ram_f, mid + 14.0 * s, x + body_w - 20.0 * s, right_fg, right_bar),
            ];
            for (idx, (vis, lbl, val, frac, x0, x1, fg_c, bar_c)) in halves.into_iter().enumerate() {
                if !vis { continue; }
                let tr_e = cfg.vitals_elem_transforms[idx];
                let box_r = D2D_RECT_F { left: x0, top: y + 16.0 * s, right: x1, bottom: y + h - 16.0 * s };
                let g = begin_xf(rt, idx, tr_e, box_r, s, &mut boxes_slice);
                if tr_e.visible {
                    let efs = v_fs * elem_fs(tr_e);
                    let fv = pick_font(&cfg.vitals_elem_fonts[idx], font_val);
                    let fl = pick_font(&cfg.vitals_elem_fonts[idx], font_lbl);
                    let fg_eff = elem_col(tr_e, fg_c);
                    let bar_eff = elem_col(tr_e, bar_c);
                    if let (Some(tf_l), Some(br_m)) = (make_tf(dw, custom_fonts, fl, 10.5 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, D2D1_COLOR_F { a: 0.72, ..fg_eff })) {
                        draw_txt_shadow(rt, lbl, &tf_l, D2D_RECT_F { left: x0, top: y + 24.0 * s, right: x1, bottom: y + 42.0 * s }, &br_m, sh_np, s);
                    }
                    if let (Some(tf_v), Some(br_v)) = (make_tf(dw, custom_fonts, fv, 27.0 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_EXTRA_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, fg_eff)) {
                        draw_txt_shadow(rt, &val, &tf_v, D2D_RECT_F { left: x0, top: y + 40.0 * s, right: x1, bottom: y + 82.0 * s }, &br_v, sh_np, s);
                    }
                    if cfg.vitals_show_bars {
                        let bar_r = D2D_RECT_F { left: x0, top: y + h - 34.0 * s, right: x1, bottom: y + h - 22.0 * s };
                        if let Some(br_tr) = solid(rt, D2D1_COLOR_F { a: 0.22, ..fg_eff }) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar_r, radiusX: 6.0 * s, radiusY: 6.0 * s }, &br_tr);
                        }
                        let fw = ((bar_r.right - bar_r.left) * frac).max(12.0 * s);
                        if let Some(br_f) = solid(rt, bar_eff) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { right: bar_r.left + fw, ..bar_r }, radiusX: 6.0 * s, radiusY: 6.0 * s }, &br_f);
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // 02. TRUE LIQUID GLASS — TRIPLE FROSTED CIRCULAR GAUGES (CPU / RAM / BAT)
        FlagshipFamily::LiquidGlass => {
            draw_flagship_plate_opts(rt, body_rect, 20.0, &pal, opts, s);
            let mut items: Vec<(usize, u8, &str, f32, String)> = Vec::with_capacity(3);
            if cfg.vitals_show_cpu {
                items.push((0, 0u8, "CPU", cpu_f, format!("{}%", cpu_pct.round() as u32)));
            }
            if cfg.vitals_show_ram {
                items.push((1, 1u8, "RAM", ram_f, format!("{}%", ram_pct.round() as u32)));
            }
            if cfg.vitals_show_power {
                items.push((2, 2u8, "BAT", bat_f, format!("{}%", bat_pct)));
            }
            let cnt = items.len().max(1);
            let slot_w = body_w / cnt as f32;
            for (pos, (slot_i, gk, lbl, frac, pct_s)) in items.into_iter().enumerate() {
                let cx = x + slot_w * (pos as f32 + 0.5);
                let cy = y + h * 0.43;
                let r = 27.0 * s;
                let tr_e = cfg.vitals_elem_transforms[slot_i];
                let box_r = D2D_RECT_F { left: cx - r, top: cy - r, right: cx + r, bottom: y + h - 10.0 * s };
                let g = begin_xf(rt, slot_i, tr_e, box_r, s, &mut boxes_slice);
                if tr_e.visible {
                    let efs = v_fs * elem_fs(tr_e);
                    let fl = pick_font(&cfg.vitals_elem_fonts[slot_i], font_lbl);
                    let arc_col = elem_col(tr_e, if opts.custom_accent.is_some() { pal.accent } else { pal.fg });
                    if cfg.vitals_show_bars {
                        draw_arc_gauge(rt, cx, cy, r, 4.2 * s, frac, pal.track, arc_col);
                    }
                    draw_hw_glyph(rt, cx, cy, 13.0 * s, gk, elem_col(tr_e, pal.fg), s);
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, fl, 9.5 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr_e, pal.muted))) {
                        draw_txt_shadow(rt, &format!("{} · {}", lbl, pct_s), &tf, D2D_RECT_F { left: cx - slot_w * 0.48, top: y + h - 34.0 * s, right: cx + slot_w * 0.48, bottom: y + h - 12.0 * s }, &br, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // 03. OVERDROP MINIMAL — ARCHITECTURAL SPARKLINE TELEMETRY
        FlagshipFamily::OverdropMinimal => {
            draw_flagship_plate_opts(rt, body_rect, 12.0, &pal, opts, s);
            let sh = sh_np;
            if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, font_lbl, 8.5 * v_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, pal.muted)) {
                draw_txt_shadow(rt, "TELEMETRY", &tf, D2D_RECT_F { left: x + 16.0 * s, top: y + 10.0 * s, right: x + body_w - 16.0 * s, bottom: y + 26.0 * s }, &br, sh, s);
            }
            let tr_cpu = cfg.vitals_elem_transforms[0];
            let tr_ram = cfg.vitals_elem_transforms[1];
            if cfg.vitals_show_bars {
                let mut cpu_pts = [0.0f32; 16];
                let mut ram_pts = [0.0f32; 16];
                for i in 0..16 {
                    let p = i as f32 / 15.0;
                    cpu_pts[i] = (cpu_f * (0.65 + 0.35 * (p * 5.2 + 0.4).sin().abs())).clamp(0.08, 1.0);
                    ram_pts[i] = (ram_f * (0.85 + 0.15 * (p * 3.1 + 1.2).cos().abs())).clamp(0.12, 1.0);
                }
                cpu_pts[15] = cpu_f.max(0.06);
                ram_pts[15] = ram_f.max(0.10);
                if cfg.vitals_show_cpu && tr_cpu.visible {
                    draw_smooth_sparkline(rt, D2D_RECT_F { left: x + 16.0 * s, top: y + 30.0 * s, right: x + body_w - 16.0 * s, bottom: y + 72.0 * s }, &cpu_pts, elem_col(tr_cpu, pal.fg), 1.4 * s);
                }
                if cfg.vitals_show_ram && tr_ram.visible {
                    draw_smooth_sparkline(rt, D2D_RECT_F { left: x + 16.0 * s, top: y + 36.0 * s, right: x + body_w - 16.0 * s, bottom: y + 76.0 * s }, &ram_pts, elem_col(tr_ram, pal.accent), 1.15 * s);
                }
            }

            let rc_l = D2D_RECT_F { left: x + 16.0 * s, top: y + 82.0 * s, right: x + body_w * 0.5, bottom: y + h - 10.0 * s };
            let rc_r = D2D_RECT_F { left: x + body_w * 0.52, top: y + 82.0 * s, right: x + body_w - 16.0 * s, bottom: y + h - 10.0 * s };
            if cfg.vitals_show_cpu {
                let g = begin_xf(rt, 0, tr_cpu, rc_l, s, &mut boxes_slice);
                if tr_cpu.visible {
                    let efs = v_fs * elem_fs(tr_cpu);
                    let fv = pick_font(&cfg.vitals_elem_fonts[0], font_val);
                    let fl = pick_font(&cfg.vitals_elem_fonts[0], font_lbl);
                    if let (Some(tf_v), Some(tf_s), Some(br_f), Some(br_m)) = (
                        make_tf(dw, custom_fonts, fv, 19.0 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        make_tf(dw, custom_fonts, fl, 8.5 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_cpu, pal.fg)),
                        solid(rt, pal.muted),
                    ) {
                        draw_txt_shadow(rt, &format!("{}%", cpu_pct.round() as u32), &tf_v, D2D_RECT_F { bottom: rc_l.top + 24.0 * s, ..rc_l }, &br_f, sh, s);
                        draw_txt_shadow(rt, "CPU LOAD", &tf_s, D2D_RECT_F { top: rc_l.top + 24.0 * s, ..rc_l }, &br_m, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if cfg.vitals_show_ram {
                let g = begin_xf(rt, 1, tr_ram, rc_r, s, &mut boxes_slice);
                if tr_ram.visible {
                    let efs = v_fs * elem_fs(tr_ram);
                    let fv = pick_font(&cfg.vitals_elem_fonts[1], font_val);
                    let fl = pick_font(&cfg.vitals_elem_fonts[1], font_lbl);
                    if let (Some(tf_v), Some(tf_s), Some(br_f), Some(br_m)) = (
                        make_tf(dw, custom_fonts, fv, 19.0 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        make_tf(dw, custom_fonts, fl, 8.5 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_ram, pal.fg)),
                        solid(rt, pal.muted),
                    ) {
                        draw_txt_shadow(rt, &format!("{}%", ram_pct.round() as u32), &tf_v, D2D_RECT_F { bottom: rc_r.top + 24.0 * s, ..rc_r }, &br_f, sh, s);
                        draw_txt_shadow(rt, "MEMORY", &tf_s, D2D_RECT_F { top: rc_r.top + 24.0 * s, ..rc_r }, &br_m, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // 04. CLEAN MODULAR BENTO — DUAL CLEAN RINGS WITH CENTERED HARDWARE ICONS
        FlagshipFamily::ModularBento => {
            draw_flagship_plate_opts(rt, body_rect, 24.0, &pal, opts, s);
            let mut items: Vec<(usize, u8, &str, f32, String, D2D1_COLOR_F)> = Vec::with_capacity(2);
            if cfg.vitals_show_cpu {
                items.push((0, 0u8, "CPU", cpu_f, format!("{}%", cpu_pct.round() as u32), pal.accent2));
            }
            if cfg.vitals_show_ram {
                items.push((1, 1u8, "Memory", ram_f, format!("{}%", ram_pct.round() as u32), pal.accent));
            }
            let cnt = items.len().max(1);
            let slot_w = body_w / cnt as f32;
            for (pos, (slot_i, gk, lbl, frac, pct_s, col)) in items.into_iter().enumerate() {
                let cx = x + slot_w * (pos as f32 + 0.5);
                let cy = y + h * 0.41;
                let r = 32.0 * s;
                let tr_e = cfg.vitals_elem_transforms[slot_i];
                let box_r = D2D_RECT_F { left: cx - r, top: cy - r, right: cx + r, bottom: y + h - 10.0 * s };
                let g = begin_xf(rt, slot_i, tr_e, box_r, s, &mut boxes_slice);
                if tr_e.visible {
                    let efs = v_fs * elem_fs(tr_e);
                    let fv = pick_font(&cfg.vitals_elem_fonts[slot_i], font_val);
                    let fl = pick_font(&cfg.vitals_elem_fonts[slot_i], font_lbl);
                    if cfg.vitals_show_bars {
                        draw_arc_gauge(rt, cx, cy, r, 6.0 * s, frac, pal.track, elem_col(tr_e, col));
                    }
                    draw_hw_glyph(rt, cx, cy, 14.0 * s, gk, elem_col(tr_e, pal.fg), s);
                    if let (Some(tf_l), Some(tf_p), Some(br_f), Some(br_m)) = (
                        make_tf(dw, custom_fonts, fl, 10.5 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        make_tf(dw, custom_fonts, fv, 10.0 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_e, pal.fg)),
                        solid(rt, pal.muted),
                    ) {
                        draw_txt_shadow(rt, lbl, &tf_l, D2D_RECT_F { left: cx - slot_w * 0.45, top: y + h - 42.0 * s, right: cx + slot_w * 0.45, bottom: y + h - 25.0 * s }, &br_f, sh_np, s);
                        draw_txt_shadow(rt, &pct_s, &tf_p, D2D_RECT_F { left: cx - slot_w * 0.45, top: y + h - 25.0 * s, right: cx + slot_w * 0.45, bottom: y + h - 10.0 * s }, &br_m, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // 05. FIELD CONSOLE HARDWARE — TWIN MILLED ROTARY HARDWARE DIALS
        FlagshipFamily::FieldConsole => {
            draw_flagship_plate_opts(rt, body_rect, 16.0, &pal, opts, s);
            let mut items: Vec<(usize, &str, f32, String, D2D1_COLOR_F)> = Vec::with_capacity(2);
            if cfg.vitals_show_cpu {
                items.push((0, "CPU-GAIN", cpu_f, format!("{}%", cpu_pct.round() as u32), pal.accent));
            }
            if cfg.vitals_show_ram {
                items.push((1, "RAM-BUS", ram_f, format!("{}%", ram_pct.round() as u32), pal.accent2));
            }
            let cnt = items.len().max(1);
            let slot_w = body_w / cnt as f32;
            for (pos, (slot_i, lbl, frac, pct_s, acc)) in items.into_iter().enumerate() {
                let cx = x + slot_w * (pos as f32 + 0.5);
                let cy = y + h * 0.46;
                let tr_e = cfg.vitals_elem_transforms[slot_i];
                let box_r = D2D_RECT_F { left: cx - 36.0 * s, top: y + 12.0 * s, right: cx + 36.0 * s, bottom: y + h - 10.0 * s };
                let g = begin_xf(rt, slot_i, tr_e, box_r, s, &mut boxes_slice);
                if tr_e.visible {
                    let efs = v_fs * elem_fs(tr_e);
                    let fv = pick_font(&cfg.vitals_elem_fonts[slot_i], pick_font(&cfg.vitals_font_val, "Consolas"));
                    let fl = pick_font(&cfg.vitals_elem_fonts[slot_i], pick_font(&cfg.vitals_font_lbl, "Bahnschrift"));
                    draw_rotary_dial(rt, cx, cy, 31.0 * s, frac, elem_col(tr_e, acc), &pal, s);
                    if let (Some(tf_l), Some(tf_v), Some(br_m), Some(br_f)) = (
                        make_tf(dw, custom_fonts, fl, 8.5 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        make_tf(dw, custom_fonts, fv, 10.5 * efs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, pal.muted),
                        solid(rt, elem_col(tr_e, pal.fg)),
                    ) {
                        draw_txt_shadow(rt, lbl, &tf_l, D2D_RECT_F { left: cx - slot_w * 0.46, top: y + 7.0 * s, right: cx + slot_w * 0.46, bottom: y + 21.0 * s }, &br_m, sh_np, s);
                        draw_txt_shadow(rt, &pct_s, &tf_v, D2D_RECT_F { left: cx - slot_w * 0.46, top: y + h - 25.0 * s, right: cx + slot_w * 0.46, bottom: y + h - 9.0 * s }, &br_f, sh_np, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // 06. CHRONO LCD 1984 — DUAL 7-SEGMENT GHOST LCD MONITORS
        FlagshipFamily::ChronoLcd => {
            draw_flagship_plate_opts(rt, body_rect, 14.0, &pal, opts, s);
            let pad = 13.0 * s;
            let mid = x + body_w * 0.5;
            if cfg.vitals_show_dividers && cfg.vitals_show_cpu && cfg.vitals_show_ram {
                if let Some(br_d) = solid(rt, pal.track) {
                    rt.DrawLine(Vector2 { X: mid, Y: y + pad }, Vector2 { X: mid, Y: y + h - pad }, &br_d, 1.0 * s, None);
                }
            }
            let items = [
                (cfg.vitals_show_cpu, "CPU", format!("{:02}%", (cpu_pct.round() as u32).min(99)), cpu_f, x + pad, mid - 6.0 * s),
                (cfg.vitals_show_ram, "RAM", format!("{:02}%", (ram_pct.round() as u32).min(99)), ram_f, mid + 6.0 * s, x + body_w - pad),
            ];
            for (i, (vis, lbl, val, frac, x0, x1)) in items.into_iter().enumerate() {
                if !vis { continue; }
                let tr_e = cfg.vitals_elem_transforms[i];
                let box_r = D2D_RECT_F { left: x0, top: y + pad, right: x1, bottom: y + h - pad };
                let g = begin_xf(rt, i, tr_e, box_r, s, &mut boxes_slice);
                if tr_e.visible {
                    let mut p_i = pal;
                    p_i.fg = elem_col(tr_e, pal.fg);
                    draw_lcd_badge(rt, dw, custom_fonts, lbl, D2D_RECT_F { left: x0 + 4.0 * s, top: y + pad + 4.0 * s, right: x0 + 42.0 * s, bottom: y + pad + 20.0 * s }, i == 0, &p_i, s);
                    let dw_d = 21.0 * s;
                    let dh_d = 38.0 * s;
                    let tw = measure_seven_seg_text(&val, dw_d, 5.0 * s);
                    draw_seven_seg_text(rt, &val, (x0 + x1) * 0.5 - tw * 0.5, y + 48.0 * s, dw_d, dh_d, 5.0 * s, p_i.fg, p_i.ghost, true);
                    if cfg.vitals_show_bars {
                        draw_lcd_bar(rt, D2D_RECT_F { left: x0 + 4.0 * s, top: y + h - pad - 14.0 * s, right: x1 - 4.0 * s, bottom: y + h - pad - 5.0 * s }, 10, frac, &p_i, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }
    }

    // Optional stacked Sleep (slot 3) / Shutdown (slot 4) buttons when show_power is enabled
    if show_power {
        let px = x + body_w + 32.0 * s;
        let py1 = y + h * 0.31;
        let py2 = y + h * 0.69;
        let r_btn = 22.0 * s;
        for (slot_i, cy, hz, is_pwr) in [(3usize, py1, WidgetHitZone::VitalsSleep, false), (4usize, py2, WidgetHitZone::VitalsShutdown, true)] {
            let tr_b = cfg.vitals_elem_transforms[slot_i];
            let br_rc = D2D_RECT_F { left: px - r_btn, top: cy - r_btn, right: px + r_btn, bottom: cy + r_btn };
            let g = begin_xf(rt, slot_i, tr_b, br_rc, s, &mut boxes_slice);
            if tr_b.visible {
                let hov = hovered == hz;
                let bg_c = if hov { pal.accent } else { pal.bg };
                let fg_c = elem_col(tr_b, if hov { pal.accent_fg } else { pal.fg });
                if !pal.theme.is_borderless() {
                    if let Some(br) = solid(rt, bg_c) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: cy }, radiusX: r_btn, radiusY: r_btn }, &br);
                    }
                    if let Some(br_b) = solid(rt, elem_border(tr_b, pal.border)) {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: cy }, radiusX: r_btn, radiusY: r_btn }, &br_b, 1.0 * s, None);
                    }
                }
                if is_pwr {
                    draw_arc_gauge(rt, px, cy, 8.5 * s, 1.8 * s, 0.78, rgba_u32(0, 0.0), fg_c);
                    if let Some(br_l) = solid(rt, fg_c) {
                        rt.DrawLine(Vector2 { X: px, Y: cy - 10.0 * s }, Vector2 { X: px, Y: cy - 2.0 * s }, &br_l, 1.8 * s, round_stroke(rt).as_ref());
                    }
                } else {
                    draw_arc_gauge(rt, px, cy, 8.0 * s, 1.8 * s, 0.66, rgba_u32(0, 0.0), fg_c);
                }
            }
            end_elem_xf_slot(rt, g);
        }
    }

    end_elem_xf_slot(rt, prev);
}

// ============================================================================
// 11. CORE WIDGET 4 — FLAGSHIP CONTROL CENTER (ALL 6 FAMILIES)
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_flagship_cc(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    theme: FlagshipTheme,
    cc: &CcSnapshot,
    scroll_y: f32,
    hovered: WidgetHitZone,
    bright_t_override: Option<f32>,
    vol_t_override: Option<(f32, bool)>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
    fx_viz: Option<&VizSnapshot>,
) {
    let base_opts = FlagshipStyleOpts {
        show_plate: cfg.cc_show_plate,
        glass_alpha: cfg.cc_glass_alpha,
        default_glass_alpha: 78,
        rim_alpha: cfg.cc_rim_alpha,
        default_rim_alpha: 135,
        rim_width_tenths: 12,
        corner_radius: cfg.cc_corner_radius,
        default_corner_radius: 22,
        custom_accent: if cfg.cc_use_custom_color && !cfg.cc_match_wallpaper { Some(cfg.cc_accent_rgb) } else { None },
        custom_text: if cfg.cc_use_custom_color && !cfg.cc_match_wallpaper { Some(cfg.cc_text_rgb) } else { None },
        custom_bg: if cfg.cc_use_custom_color && !cfg.cc_match_wallpaper { Some(cfg.cc_bg_rgb) } else { None },
    };
    let tr_tiles = cfg.cc_elem_transforms[0];
    let tr_card = cfg.cc_elem_transforms[5];
    let (pal, opts) = resolve_pal_with_card(theme, cfg, cfg.cc_match_wallpaper, base_opts, tr_card);
    let _t = dot_anim_time_secs(cfg.widgets_live_material, fx_viz);
    let w = 374.0 * s;
    let h = 300.0 * s;
    let fam = theme.family();
    let base_font = family_font(fam);
    let font_lbl = pick_font(&cfg.cc_font_label, base_font);
    let font_val = pick_font(&cfg.cc_font_val, base_font);
    let cc_fs = (cfg.cc_font_scale_pct as f32 / 100.0).clamp(0.70, 1.45);
    let sh_np = if !opts.show_plate || pal.theme.is_borderless() || pal.theme == FlagshipTheme::GlassClearFrosted {
        rgba_u32(0x000000, 0.56)
    } else {
        rgba_u32(0, 0.0)
    };

    let full_rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let prev = begin_xf(rt, 5, tr_card, full_rect, s, &mut boxes_slice);

    let def_rad = match fam {
        FlagshipFamily::ModularBento | FlagshipFamily::ExpressiveTonal => 24.0,
        FlagshipFamily::FieldConsole | FlagshipFamily::ChronoLcd => 16.0,
        _ => 18.0,
    };
    draw_flagship_plate_opts(rt, full_rect, def_rad, &pal, opts, s);

    let vp_rc = D2D_RECT_F {
        left: x + 16.0 * s,
        top: y + 18.0 * s,
        right: x + 358.0 * s,
        bottom: y + 204.0 * s,
    };
    if cfg.cc_show_tiles {
    let g_tiles = begin_xf(rt, 0, tr_tiles, vp_rc, s, &mut boxes_slice);
    if tr_tiles.visible {
    let tile_fs = cc_fs * elem_fs(tr_tiles);
    let tile_font = pick_font(&cfg.cc_elem_fonts[0], font_lbl);
    let tile_acc = elem_col(tr_tiles, pal.accent);
    let tile_border = elem_border(tr_tiles, pal.border);
    rt.PushAxisAlignedClip(&vp_rc, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

    let tile_states: [(bool, &str); 11] = [
        (cc.wifi_on, "Wi-Fi"),
        (cc.bt_on, "Bluetooth"),
        (cc.air_on, "Airplane"),
        (cc.acc_on, "Access"),
        (cc.saver_on, "Energy"),
        (cc.cap_on, "Captions"),
        (cc.night_on, "Focus"),
        (cc.hot_on, "Hotspot"),
        (cc.near_on, "Nearby"),
        (cc.disp_on, "Display"),
        (cc.disp_on, "Project"),
    ];

    for (idx, (is_on, lbl)) in tile_states.into_iter().enumerate() {
        let (rx, ry_raw) = cc_tile_pos(idx);
        let ry = ry_raw - scroll_y;
        if ry + 80.0 < 0.0 || ry > 190.0 {
            continue;
        }
        let tr = D2D_RECT_F {
            left: vp_rc.left + rx * s,
            top: vp_rc.top + ry * s,
            right: vp_rc.left + (rx + 102.0) * s,
            bottom: vp_rc.top + (ry + 66.0) * s,
        };
        let cx = (tr.left + tr.right) * 0.5;
        let cy = (tr.top + tr.bottom) * 0.5;
        let hov = matches!(hovered, WidgetHitZone::CcTile(t_i, _) if t_i == idx);

        match fam {
            FlagshipFamily::LiquidGlass => {
                let r = 25.5 * s;
                let bg_c = if is_on { if cfg.cc_match_wallpaper || opts.custom_accent.is_some() || tr_tiles.color_rgb.is_some() { tile_acc } else { pal.fg } } else if hov { pal.bg3 } else { pal.bg };
                let ic_c = if is_on { pal.accent_fg } else { pal.fg };
                if let Some(br) = solid(rt, bg_c) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy - 6.0 * s }, radiusX: r, radiusY: r }, &br);
                }
                if let Some(br_b) = solid(rt, tile_border) {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy - 6.0 * s }, radiusX: r, radiusY: r }, &br_b, 1.1 * s, None);
                }
                draw_cc_glyph(rt, cx, cy - 6.0 * s, 11.0 * s, idx % 6, ic_c, s);
                if cfg.cc_show_labels {
                    if let (Some(tf), Some(br_t)) = (make_tf(dw, custom_fonts, tile_font, 8.2 * tile_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, pal.muted)) {
                        draw_txt_shadow(rt, lbl, &tf, D2D_RECT_F { left: tr.left, top: cy + 20.0 * s, right: tr.right, bottom: tr.bottom + 4.0 * s }, &br_t, sh_np, s);
                    }
                }
            }
            FlagshipFamily::FieldConsole => {
                let cap_fill = if is_on && idx == 0 {
                    tile_acc
                } else if is_on {
                    if tr_tiles.color_rgb.is_some() { tile_acc } else { pal.accent2 }
                } else {
                    pal.bg3
                };
                let ic_c = if is_on { pal.accent_fg } else { pal.fg };
                draw_beveled_keycap(
                    rt,
                    D2D_RECT_F { left: tr.left + 3.0 * s, top: tr.top + 3.0 * s, right: tr.right - 3.0 * s, bottom: tr.bottom - 3.0 * s },
                    10.0 * s,
                    cap_fill,
                    is_on || hov,
                    Some(if is_on { rgba_u32(0x4ADE80, 0.98) } else { pal.track }),
                    s,
                );
                draw_cc_glyph(rt, cx, cy - if cfg.cc_show_labels { 8.0 * s } else { 0.0 }, 10.5 * s, idx % 6, ic_c, s);
                if cfg.cc_show_labels {
                    if let (Some(tf), Some(br_t)) = (make_tf(dw, custom_fonts, pick_font(&cfg.cc_elem_fonts[0], pick_font(&cfg.cc_font_label, "Bahnschrift")), 8.2 * tile_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ic_c)) {
                        draw_txt(rt, &lbl.to_uppercase(), &tf, D2D_RECT_F { left: tr.left + 4.0 * s, top: cy + 8.0 * s, right: tr.right - 4.0 * s, bottom: tr.bottom - 4.0 * s }, &br_t);
                    }
                }
            }
            FlagshipFamily::ChronoLcd => {
                let box_r = D2D_RECT_F { left: tr.left + 4.0 * s, top: tr.top + 4.0 * s, right: tr.right - 4.0 * s, bottom: tr.bottom - 4.0 * s };
                let lcd_fg = elem_col(tr_tiles, pal.fg);
                if is_on {
                    if let Some(br) = solid(rt, lcd_fg) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: box_r, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br);
                    }
                } else if let Some(br) = solid(rt, elem_border(tr_tiles, pal.track)) {
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: box_r, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br, 1.1 * s, None);
                }
                let ic_c = if is_on { pal.bg2 } else { lcd_fg };
                draw_cc_glyph(rt, cx, cy - if cfg.cc_show_labels { 8.0 * s } else { 0.0 }, 10.0 * s, idx % 6, ic_c, s);
                if cfg.cc_show_labels {
                    if let (Some(tf), Some(br_t)) = (make_tf(dw, custom_fonts, pick_font(&cfg.cc_elem_fonts[0], pick_font(&cfg.cc_font_label, "Consolas")), 8.2 * tile_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ic_c)) {
                        draw_txt(rt, &lbl.to_uppercase(), &tf, D2D_RECT_F { left: box_r.left, top: cy + 6.0 * s, right: box_r.right, bottom: box_r.bottom - 2.0 * s }, &br_t);
                    }
                }
            }
            _ => {
                let pad_t = 3.5 * s;
                let pill_r = D2D_RECT_F { left: tr.left + pad_t, top: tr.top + pad_t, right: tr.right - pad_t, bottom: tr.bottom - pad_t };
                let rad = if fam == FlagshipFamily::ExpressiveTonal {
                    if is_on { (pill_r.bottom - pill_r.top) * 0.48 } else { 14.0 * s }
                } else if fam == FlagshipFamily::ModularBento {
                    (pill_r.bottom - pill_r.top) * 0.44
                } else {
                    10.0 * s
                };
                let fill_c = if is_on { tile_acc } else if hov { pal.bg3 } else { pal.bg2 };
                let fg_c = if is_on { pal.accent_fg } else { pal.fg };
                if let Some(br) = solid(rt, fill_c) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: pill_r, radiusX: rad, radiusY: rad }, &br);
                }
                if fam == FlagshipFamily::OverdropMinimal || tr_tiles.border_rgb.is_some() {
                    if let Some(br_b) = solid(rt, tile_border) {
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: pill_r, radiusX: rad, radiusY: rad }, &br_b, 1.0 * s, None);
                    }
                }
                draw_cc_glyph(rt, cx, cy - if cfg.cc_show_labels { 8.0 * s } else { 0.0 }, 10.5 * s, idx % 6, fg_c, s);
                if cfg.cc_show_labels {
                    if let (Some(tf), Some(br_t)) = (make_tf(dw, custom_fonts, tile_font, 8.8 * tile_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, fg_c)) {
                        draw_txt(rt, lbl, &tf, D2D_RECT_F { left: pill_r.left + 4.0 * s, top: cy + 7.0 * s, right: pill_r.right - 4.0 * s, bottom: pill_r.bottom - 3.0 * s }, &br_t);
                    }
                }
            }
        }
    }
    rt.PopAxisAlignedClip();
    if cfg.cc_show_scrollbar {
        let track_rc = D2D_RECT_F {
            left: x + 362.0 * s,
            top: y + 54.0 * s,
            right: x + 367.0 * s,
            bottom: y + 186.0 * s,
        };
        if let Some(br_trk) = solid(rt, pal.track) {
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: track_rc, radiusX: 2.5 * s, radiusY: 2.5 * s },
                &br_trk,
            );
        }
        let frac = (scroll_y / crate::widgets_phase2::CC_MAX_SCROLL.max(1.0)).clamp(0.0, 1.0);
        let thumb_h = 46.0 * s;
        let thumb_y0 = track_rc.top + frac * ((track_rc.bottom - track_rc.top) - thumb_h).max(0.0);
        let thumb_rc = D2D_RECT_F {
            left: track_rc.left,
            top: thumb_y0,
            right: track_rc.right,
            bottom: thumb_y0 + thumb_h,
        };
        let hov_sb = matches!(
            hovered,
            WidgetHitZone::CcScrollTrack | WidgetHitZone::CcScrollUp | WidgetHitZone::CcScrollDown
        );
        if let Some(br_th) = solid(rt, if hov_sb { pal.accent } else { pal.fg }) {
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: thumb_rc, radiusX: 2.5 * s, radiusY: 2.5 * s },
                &br_th,
            );
        }
    }
    }
    end_elem_xf_slot(rt, g_tiles);
    }

    // Brightness (slot 1) & Volume (slot 2) Sliders synced to Control Center hit rects
    let bright_f = bright_t_override.unwrap_or(cc.bright_pct as f32 / 100.0).clamp(0.0, 1.0);
    let vol_f = vol_t_override.map(|(v, _)| v).unwrap_or(cc.vol_pct as f32 / 100.0).clamp(0.0, 1.0);
    let sliders = [
        (cfg.cc_show_bright, "DISPLAY", bright_f, 214.0, 1usize),
        (cfg.cc_show_vol, "VOLUME", vol_f, 254.0, 2usize),
    ];
    for (vis, lbl, frac, ly, slot_idx) in sliders {
        if !vis { continue; }
        let tr_s = cfg.cc_elem_transforms[slot_idx];
        let sr = D2D_RECT_F { left: x + 20.0 * s, top: y + ly * s, right: x + w - 20.0 * s, bottom: y + (ly + 32.0) * s };
        let g = begin_xf(rt, slot_idx, tr_s, sr, s, &mut boxes_slice);
        if tr_s.visible {
            let s_fs = cc_fs * elem_fs(tr_s);
            let fl = pick_font(&cfg.cc_elem_fonts[slot_idx], font_lbl);
            let fv = pick_font(&cfg.cc_elem_fonts[slot_idx], font_val);
            if cfg.cc_show_labels {
                if let (Some(tf), Some(br_m)) = (make_tf(dw, custom_fonts, fl, 8.5 * s_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, pal.muted)) {
                    draw_txt_shadow(rt, lbl, &tf, D2D_RECT_F { left: sr.left, top: sr.top, right: sr.right - 42.0 * s, bottom: sr.top + 13.0 * s }, &br_m, sh_np, s);
                }
                if let (Some(tf), Some(br_f)) = (make_tf(dw, custom_fonts, fv, 8.5 * s_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, elem_col(tr_s, pal.fg))) {
                    draw_txt_shadow(rt, &format!("{}%", (frac * 100.0).round() as u32), &tf, D2D_RECT_F { left: sr.right - 46.0 * s, top: sr.top, right: sr.right, bottom: sr.top + 13.0 * s }, &br_f, sh_np, s);
                }
            }
            let bar_r = D2D_RECT_F { left: sr.left, top: sr.top + 16.0 * s, right: sr.right, bottom: sr.bottom - 3.0 * s };
            match fam {
                FlagshipFamily::ChronoLcd => {
                    let mut p_s = pal;
                    p_s.fg = elem_col(tr_s, pal.fg);
                    draw_lcd_bar(rt, bar_r, 20, frac, &p_s, s);
                }
                FlagshipFamily::FieldConsole => {
                    let cy = (bar_r.top + bar_r.bottom) * 0.5;
                    if let (Some(br_tr), Some(br_ac)) = (solid(rt, pal.bg2), solid(rt, elem_col(tr_s, pal.accent))) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { top: cy - 3.0 * s, bottom: cy + 3.0 * s, ..bar_r }, radiusX: 3.0 * s, radiusY: 3.0 * s }, &br_tr);
                        let fx = bar_r.left + (bar_r.right - bar_r.left) * frac.clamp(0.04, 0.96);
                        let thumb = D2D_RECT_F { left: fx - 7.0 * s, top: cy - 6.0 * s, right: fx + 7.0 * s, bottom: cy + 6.0 * s };
                        draw_beveled_keycap(rt, thumb, 3.0 * s, pal.bg3, false, None, s);
                        rt.DrawLine(Vector2 { X: fx, Y: thumb.top + 2.5 * s }, Vector2 { X: fx, Y: thumb.bottom - 2.5 * s }, &br_ac, 1.8 * s, None);
                    }
                }
                _ => {
                    let rad = (bar_r.bottom - bar_r.top) * 0.5;
                    if let Some(br_tr) = solid(rt, pal.track) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar_r, radiusX: rad, radiusY: rad }, &br_tr);
                    }
                    let fw = ((bar_r.right - bar_r.left) * frac).max(rad * 2.0);
                    let fill_col = elem_col(tr_s, if fam == FlagshipFamily::LiquidGlass && !cfg.cc_match_wallpaper && opts.custom_accent.is_none() { pal.fg } else { pal.accent });
                    if let Some(br_f) = solid(rt, fill_col) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { right: bar_r.left + fw, ..bar_r }, radiusX: rad, radiusY: rad }, &br_f);
                    }
                }
            }
        }
        end_elem_xf_slot(rt, g);
    }

    end_elem_xf_slot(rt, prev);
}

// ============================================================================
// 12. CORE WIDGET 5 — FLAGSHIP APP LAUNCHER (ALL 6 FAMILIES)
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_flagship_apps(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    base_x: f32,
    base_y: f32,
    s: f32,
    cfg: &AppConfig,
    theme: FlagshipTheme,
    tiles: &[AppTileDrawItem<'_>],
    mut out_boxes: Option<&mut [ClockElemBox; 5]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 5];
    }
    if cfg.is_apps_all_elements_off() {
        return;
    }
    let base_opts = FlagshipStyleOpts {
        show_plate: cfg.apps_show_plate,
        glass_alpha: cfg.apps_glass_alpha,
        default_glass_alpha: 52,
        rim_alpha: cfg.apps_rim_alpha,
        default_rim_alpha: 130,
        rim_width_tenths: 12,
        corner_radius: cfg.apps_corner_radius,
        default_corner_radius: 18,
        custom_accent: if cfg.apps_use_custom_color && !cfg.apps_match_wallpaper { Some(cfg.apps_accent_rgb) } else { None },
        custom_text: if cfg.apps_use_custom_color && !cfg.apps_match_wallpaper { Some(cfg.apps_text_rgb) } else { None },
        custom_bg: if cfg.apps_use_custom_color && !cfg.apps_match_wallpaper { Some(cfg.apps_bg_rgb) } else { None },
    };
    let tr_tiles = cfg.apps_elem_transforms[0];
    let tr_lbls = cfg.apps_elem_transforms[1];
    let tr_dots = cfg.apps_elem_transforms[2];
    let tr_add = cfg.apps_elem_transforms[3];
    let tr_card = cfg.apps_elem_transforms[4];
    let (pal, opts) = resolve_pal_with_card(theme, cfg, cfg.apps_match_wallpaper, base_opts, tr_card);
    let fam = theme.family();
    let app_font = pick_font(&cfg.apps_elem_fonts[1], pick_font(&cfg.apps_font_label, family_font(fam)));
    let app_fs = (cfg.apps_font_scale_pct as f32 / 100.0).clamp(0.70, 1.45) * elem_fs(tr_lbls);
    let tile_sz = 64.0 * s;

    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    let mut any_vis = false;
    for item in tiles {
        if (item.is_add_tile && !cfg.apps_show_add_tile)
            || (!item.is_add_tile && !cfg.apps_show_tiles)
        {
            continue;
        }
        any_vis = true;
        min_x = min_x.min(item.rel_x);
        min_y = min_y.min(item.rel_y);
        max_x = max_x.max(item.rel_x + 64.0);
        max_y = max_y.max(item.rel_y + if cfg.apps_show_labels { 92.0 } else { 72.0 });
    }
    if !any_vis {
        return;
    }
    let pad_x = 12.0 * s;
    let pad_y = 10.0 * s;
    let tray = D2D_RECT_F {
        left: base_x + min_x * s - pad_x,
        top: base_y + min_y * s - pad_y,
        right: base_x + max_x * s + pad_x,
        bottom: base_y + max_y * s + pad_y * 0.7,
    };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let card_prev = begin_xf(rt, 4, tr_card, tray, s, &mut boxes_slice);

    // Grounded flagship dock tray behind all tiles when plate is enabled (keeps labels legible on any wallpaper)
    if opts.show_plate && (theme != FlagshipTheme::OverdropBorderless || opts.has_custom_surface()) {
        let def_rad = match fam {
            FlagshipFamily::ExpressiveTonal => 24.0,
            FlagshipFamily::LiquidGlass | FlagshipFamily::ModularBento => 20.0,
            FlagshipFamily::FieldConsole | FlagshipFamily::ChronoLcd => 14.0,
            FlagshipFamily::OverdropMinimal => 16.0,
        };
        draw_flagship_plate_opts(rt, tray, def_rad, &pal, opts, s);
    }

    let tiles_rc = D2D_RECT_F { left: base_x + min_x * s, top: base_y + min_y * s, right: base_x + max_x * s, bottom: base_y + min_y * s + tile_sz };
    let dots_rc = D2D_RECT_F { left: base_x + min_x * s, top: base_y + min_y * s + tile_sz + 2.0 * s, right: base_x + max_x * s, bottom: base_y + min_y * s + tile_sz + 10.0 * s };
    let lbls_rc = D2D_RECT_F { left: base_x + min_x * s, top: base_y + min_y * s + 74.0 * s, right: base_x + max_x * s, bottom: base_y + min_y * s + 92.0 * s };

    // Pass 1: App Tiles (slot 0)
    if cfg.apps_show_tiles {
        let g = begin_xf(rt, 0, tr_tiles, tiles_rc, s, &mut boxes_slice);
        if tr_tiles.visible {
            let tile_fill_base = elem_col(tr_tiles, pal.bg3);
            let tile_border_base = elem_border(tr_tiles, pal.border);
            for item in tiles.iter().filter(|i| !i.is_add_tile) {
                let tx = base_x + item.rel_x * s;
                let ty = base_y + item.rel_y * s;
                let hov = item.hovered;
                let tr = D2D_RECT_F { left: tx, top: ty, right: tx + tile_sz, bottom: ty + tile_sz };
                let cx = tx + tile_sz * 0.5;
                let cy = ty + tile_sz * 0.5;

                if cfg.apps_show_plate {
                    match fam {
                        FlagshipFamily::ExpressiveTonal => {
                            if hov {
                                draw_scalloped_flower(rt, cx, cy, tile_sz * 0.50, 8, 0.06, pal.accent, tile_border_base, pal.shadow, s);
                            } else if let Some(br_t) = solid(rt, tile_fill_base) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: tr, radiusX: 18.0 * s, radiusY: 18.0 * s }, &br_t);
                            }
                        }
                        FlagshipFamily::LiquidGlass => {
                            let mut lp = pal;
                            lp.border = tile_border_base;
                            draw_flagship_circle(rt, cx, cy, tile_sz * 0.46, &lp, s);
                        }
                        FlagshipFamily::FieldConsole => {
                            draw_beveled_keycap(rt, tr, 12.0 * s, tile_fill_base, hov, if hov { Some(pal.accent) } else { None }, s);
                        }
                        FlagshipFamily::ChronoLcd => {
                            if let (Some(br_f), Some(br_b)) = (solid(rt, if hov { pal.fg } else { tile_fill_base }), solid(rt, elem_border(tr_tiles, pal.fg))) {
                                let rr = D2D1_ROUNDED_RECT { rect: tr, radiusX: 6.0 * s, radiusY: 6.0 * s };
                                rt.FillRoundedRectangle(&rr, &br_f);
                                rt.DrawRoundedRectangle(&rr, &br_b, (1.1 * s).max(1.0), None);
                            }
                        }
                        FlagshipFamily::OverdropMinimal if theme == FlagshipTheme::OverdropBorderless => {
                            draw_flagship_plate(rt, tr, 12.0 * s, &pal, s);
                        }
                        _ => {
                            let rad = if fam == FlagshipFamily::ModularBento { 16.0 * s } else { 10.0 * s };
                            if let (Some(br_f), Some(br_b)) = (solid(rt, tile_fill_base), solid(rt, tile_border_base)) {
                                let rr = D2D1_ROUNDED_RECT { rect: tr, radiusX: rad, radiusY: rad };
                                rt.FillRoundedRectangle(&rr, &br_f);
                                rt.DrawRoundedRectangle(&rr, &br_b, (0.9 * s).max(0.8), None);
                            }
                        }
                    }
                }
                if let Some(bmp) = item.bmp {
                    let ic_pad = 15.0 * s;
                    let dst = D2D_RECT_F { left: tx + ic_pad, top: ty + ic_pad, right: tx + tile_sz - ic_pad, bottom: ty + tile_sz - ic_pad };
                    rt.DrawBitmap(bmp, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                } else {
                    let letter = item.label.chars().next().unwrap_or('A').to_ascii_uppercase().to_string();
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, family_font(fam), 18.0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, pal.fg)) {
                        draw_txt(rt, &letter, &tf, tr, &br);
                    }
                }
            }
        }
        end_elem_xf_slot(rt, g);
    }

    // Pass 2: Add '+' Tile (slot 3)
    if cfg.apps_show_add_tile {
        if let Some(item) = tiles.iter().find(|i| i.is_add_tile) {
            let tx = base_x + item.rel_x * s;
            let ty = base_y + item.rel_y * s;
            let tr = D2D_RECT_F { left: tx, top: ty, right: tx + tile_sz, bottom: ty + tile_sz };
            let g = begin_xf(rt, 3, tr_add, tr, s, &mut boxes_slice);
            if tr_add.visible {
                let hov = item.hovered;
                if cfg.apps_show_plate {
                    let rad = if fam == FlagshipFamily::ModularBento || fam == FlagshipFamily::ExpressiveTonal { 16.0 * s } else { 10.0 * s };
                    if let (Some(br_f), Some(br_b)) = (solid(rt, pal.bg3), solid(rt, elem_border(tr_add, pal.border))) {
                        let rr = D2D1_ROUNDED_RECT { rect: tr, radiusX: rad, radiusY: rad };
                        rt.FillRoundedRectangle(&rr, &br_f);
                        rt.DrawRoundedRectangle(&rr, &br_b, (0.9 * s).max(0.8), None);
                    }
                }
                if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, family_font(fam), 20.0 * elem_fs(tr_add) * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr_add, if hov { pal.accent } else { pal.muted }))) {
                    draw_txt(rt, "+", &tf, tr, &br);
                }
            }
            end_elem_xf_slot(rt, g);
        }
    }

    // Pass 3: Indicator Dots (slot 2)
    if cfg.apps_show_dots && cfg.apps_show_tiles {
        let g = begin_xf(rt, 2, tr_dots, dots_rc, s, &mut boxes_slice);
        if tr_dots.visible {
            for item in tiles.iter().filter(|i| !i.is_add_tile) {
                let cx = base_x + item.rel_x * s + tile_sz * 0.5;
                let ty = base_y + item.rel_y * s;
                let hov = item.hovered;
                if let Some(br_a) = solid(rt, elem_col(tr_dots, if hov { pal.accent } else { pal.muted })) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: cx, Y: ty + tile_sz + 6.0 * s },
                            radiusX: if hov { 2.6 * s } else { 1.5 * s },
                            radiusY: if hov { 2.6 * s } else { 1.5 * s },
                        },
                        &br_a,
                    );
                }
            }
        }
        end_elem_xf_slot(rt, g);
    }

    // Pass 4: App Labels (slot 1)
    if cfg.apps_show_labels && cfg.apps_show_tiles {
        let g = begin_xf(rt, 1, tr_lbls, lbls_rc, s, &mut boxes_slice);
        if tr_lbls.visible {
            let lbl_col = elem_col(tr_lbls, pal.fg);
            if let (Some(tf), Some(br)) = (make_tf_near(dw, custom_fonts, app_font, 7.8 * app_fs * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, lbl_col)) {
                let sh_a = if !opts.show_plate || pal.theme.is_borderless() { rgba_u32(0x000000, 0.50) } else { rgba_u32(0, 0.0) };
                for item in tiles.iter().filter(|i| !i.is_add_tile) {
                    let tx = base_x + item.rel_x * s;
                    let ty = base_y + item.rel_y * s;
                    draw_txt_shadow(rt, item.label, &tf, D2D_RECT_F { left: tx - 8.0 * s, top: ty + 74.0 * s, right: tx + 72.0 * s, bottom: ty + 92.0 * s }, &br, sh_a, s);
                }
            }
        }
        end_elem_xf_slot(rt, g);
    }

    end_elem_xf_slot(rt, card_prev);
}

// ============================================================================
// 13. ALL 17 EXTENDED WIDGETS — FLAGSHIP RENDERER (ALL 6 FAMILIES)
// ============================================================================

pub unsafe fn draw_ext_flagship_widget(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    id: ExtWidgetId,
    cfg: &AppConfig,
    theme: FlagshipTheme,
    rt_state: &ExtRuntimeState,
    cc_snap: &CcSnapshot,
    hovered: WidgetHitZone,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
    fx_viz: Option<&VizSnapshot>,
) {
    let wcfg = &cfg.ext_widgets[id.idx()];
    let base_opts = FlagshipStyleOpts {
        show_plate: wcfg.show_plate,
        glass_alpha: wcfg.glass_alpha,
        default_glass_alpha: 62,
        rim_alpha: wcfg.rim_alpha,
        default_rim_alpha: 135,
        rim_width_tenths: wcfg.rim_width_tenths,
        corner_radius: wcfg.corner_radius,
        default_corner_radius: 18,
        custom_accent: if wcfg.use_custom_color && !wcfg.match_wallpaper { Some(wcfg.accent_rgb) } else { None },
        custom_text: if wcfg.use_custom_color && !wcfg.match_wallpaper { Some(wcfg.text_rgb) } else { None },
        custom_bg: if wcfg.use_custom_color && !wcfg.match_wallpaper { Some(wcfg.bg_rgb) } else { None },
    };
    let tr0 = wcfg.elem_transforms[0];
    let tr1 = wcfg.elem_transforms[1];
    let tr2 = wcfg.elem_transforms[2];
    let tr3 = wcfg.elem_transforms[3];
    let tr_card = wcfg.elem_transforms[5];
    let (pal, opts) = resolve_pal_with_card(theme, cfg, wcfg.match_wallpaper, base_opts, tr_card);
    let (lw, lh) = ext_flagship_logical_size(theme, id, wcfg.compact_mode);
    let w = lw * s;
    let h = lh * s;
    let fam = theme.family();
    let font = pick_font(&wcfg.custom_font, ext_font_style_name(wcfg.font_style, family_font(fam)));
    let f0 = pick_font(&wcfg.elem_fonts[0], font);
    let f1 = pick_font(&wcfg.elem_fonts[1], font);
    let f2 = pick_font(&wcfg.elem_fonts[2], font);
    let f3 = pick_font(&wcfg.elem_fonts[3], font);
    let fs0 = elem_fs(tr0);
    let fs1 = elem_fs(tr1);
    let fs2 = elem_fs(tr2);
    let fs3 = elem_fs(tr3);
    let e_fs = (wcfg.font_scale_pct as f32 / 100.0).clamp(0.70, 1.45);
    let live = cfg.widgets_live_material;
    let t = dot_anim_time_secs(live, fx_viz);
    let sh = if !opts.show_plate || pal.theme.is_borderless() {
        rgba_u32(0x000000, 0.45)
    } else {
        rgba_u32(0, 0.0)
    };

    let card_rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let prev = begin_xf(rt, 5, tr_card, card_rect, s, &mut boxes_slice);

    let default_rad_px: f32 = match fam {
        FlagshipFamily::ExpressiveTonal | FlagshipFamily::ModularBento => 24.0,
        FlagshipFamily::LiquidGlass => 20.0,
        FlagshipFamily::FieldConsole => 16.0,
        FlagshipFamily::ChronoLcd => 14.0,
        FlagshipFamily::OverdropMinimal => 12.0,
    };
    let pad = if wcfg.padding != 16 {
        (wcfg.padding as f32).clamp(8.0, 28.0) * s
    } else if fam == FlagshipFamily::ChronoLcd {
        14.0 * s
    } else {
        16.0 * s
    };
    let draw_card = |rad_px: f32| draw_flagship_plate_opts(rt, card_rect, rad_px, &pal, opts, s);
    let make_tf = |dw_f: &IDWriteFactory,
                   cf: Option<&IDWriteFontCollection>,
                   fam_n: &str,
                   pt: f32,
                   wgt: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
                   aln: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT| {
        make_tf(dw_f, cf, fam_n, pt * e_fs, wgt, aln)
    };
    let make_tf_near = |dw_f: &IDWriteFactory,
                        cf: Option<&IDWriteFontCollection>,
                        fam_n: &str,
                        pt: f32,
                        wgt: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
                        aln: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT| {
        make_tf_near(dw_f, cf, fam_n, pt * e_fs, wgt, aln)
    };
    let make_tf_wrap = |dw_f: &IDWriteFactory,
                        cf: Option<&IDWriteFontCollection>,
                        fam_n: &str,
                        pt: f32,
                        wgt: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
                        aln: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT| {
        make_tf_wrap(dw_f, cf, fam_n, pt * e_fs, wgt, aln)
    };

    match id {
        // --------------------------------------------------------------------
        // WEATHER — BESPOKE PER FAMILY (Matches Concept Sheets 01–04 + Console + LCD)
        // --------------------------------------------------------------------
        ExtWidgetId::Weather => {
            let wsnap = &rt_state.weather[(wcfg.mode_idx as usize).min(3)];
            let temp_c = wsnap.temp_c;
            let use_f = wcfg.feats[0];
            let disp_t = if use_f { (temp_c * 1.8 + 32.0).round() as i32 } else { temp_c.round() as i32 };
            let temp_s = format!("{}°", disp_t);
            let city = if wsnap.city.trim().is_empty() { "TOKYO" } else { wsnap.city.trim() };
            let cond = if wsnap.condition.trim().is_empty() { "Mostly Clear" } else { wsnap.condition.trim() };
            let cond_l = cond.to_ascii_lowercase();
            let code = if cond_l.contains("rain") || cond_l.contains("storm") || cond_l.contains("drizzle") {
                61
            } else if cond_l.contains("snow") {
                71
            } else if cond_l.contains("cloud") || cond_l.contains("overcast") || cond_l.contains("mist") {
                2
            } else {
                0
            };
            let st_now = GetLocalTime();
            let now_min = (st_now.wHour as u16) * 60 + st_now.wMinute;
            let is_night = now_min < wsnap.sunrise_min || now_min > wsnap.sunset_min;

            match fam {
                FlagshipFamily::ExpressiveTonal => {
                    if opts.show_plate {
                        let rad = opts.resolve_radius(lh * 0.49, h * 0.49, s);
                        draw_split_pill(rt, card_rect, rad, 0.54, pal.bg, pal.bg2, pal.border, pal.shadow, s);
                    }
                    let split_x = x + w * 0.54;
                    if wcfg.show_primary {
                        let rc = D2D_RECT_F { left: x + 12.0 * s, top: y + 18.0 * s, right: split_x - 6.0 * s, bottom: y + h * 0.65 };
                        let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                        if tr1.visible {
                            if let (Some(tf_t), Some(br_f)) = (make_tf(dw, custom_fonts, f1, 38.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_EXTRA_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr1, pal.fg))) {
                                draw_txt_shadow(rt, &temp_s, &tf_t, rc, &br_f, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_header {
                        let rc = D2D_RECT_F { left: x + 12.0 * s, top: y + h * 0.63, right: split_x - 6.0 * s, bottom: y + h - 16.0 * s };
                        let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                        if tr0.visible {
                            if let (Some(tf_s), Some(br_m)) = (make_tf(dw, custom_fonts, f0, 9.5 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr0, pal.muted))) {
                                draw_txt_shadow(rt, &format!("{} • {}", cond.split_whitespace().next().unwrap_or("CLEAR").to_uppercase(), city.to_uppercase()), &tf_s, rc, &br_m, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_icon {
                        let gx = split_x + (x + w - split_x) * 0.5 - 4.0 * s;
                        let gy = y + h * 0.5;
                        let rc = D2D_RECT_F { left: gx - 34.0 * s, top: gy - 34.0 * s, right: gx + 34.0 * s, bottom: gy + 34.0 * s };
                        let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                        if tr3.visible {
                            draw_weather_glyph(rt, gx, gy, 30.0 * s, code, is_night, true, elem_col(tr3, if opts.show_plate { pal.bg } else { pal.fg }), elem_border(tr3, pal.accent), t, s);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                }
                FlagshipFamily::OverdropMinimal => {
                    draw_card(12.0);
                    if wcfg.show_icon {
                        let rc = D2D_RECT_F { left: x + 16.0 * s, top: y + 12.0 * s, right: x + 56.0 * s, bottom: y + 52.0 * s };
                        let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                        if tr3.visible {
                            draw_weather_glyph(rt, x + 36.0 * s, y + 32.0 * s, 16.0 * s, code, is_night, false, elem_col(tr3, pal.fg), pal.accent, t, s);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_primary {
                        let tx = if wcfg.show_icon && tr3.visible { x + 66.0 * s } else { x + 18.0 * s };
                        let rc = D2D_RECT_F { left: tx, top: y + 10.0 * s, right: x + 168.0 * s, bottom: y + 54.0 * s };
                        let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                        if tr1.visible {
                            if let (Some(tf_t), Some(br_f)) = (make_tf(dw, custom_fonts, f1, 34.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr1, pal.fg))) {
                                draw_txt_shadow(rt, &temp_s, &tf_t, rc, &br_f, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_header {
                        let rc = D2D_RECT_F { left: x + 18.0 * s, top: y + 58.0 * s, right: x + w - 16.0 * s, bottom: y + 76.0 * s };
                        let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                        if tr0.visible {
                            let meta = if wcfg.feats[2] {
                                format!("{}  •  HUM {}%", city.to_uppercase(), wsnap.humidity)
                            } else {
                                format!("{}  •  {}", city.to_uppercase(), cond.to_uppercase())
                            };
                            if let (Some(tf_m), Some(br_m)) = (make_tf(dw, custom_fonts, f0, 8.8 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr0, pal.muted))) {
                                draw_txt_shadow(rt, &meta, &tf_m, rc, &br_m, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_footer {
                        let rc = D2D_RECT_F { left: x + 18.0 * s, top: y + 84.0 * s, right: x + w - 18.0 * s, bottom: y + h - 6.0 * s };
                        let g = begin_xf(rt, 2, tr2, rc, s, &mut boxes_slice);
                        if tr2.visible {
                            let curve = [temp_c - 2.0, temp_c - 1.0, temp_c + 2.5, temp_c + 1.0, temp_c - 0.5];
                            draw_smooth_sparkline(rt, D2D_RECT_F { left: x + 18.0 * s, top: y + 84.0 * s, right: x + w - 18.0 * s, bottom: y + h - 24.0 * s }, &curve, elem_col(tr2, pal.fg), 1.4 * s);
                            let days = ["M", "T", "W", "T", "F"];
                            let sw = (w - 36.0 * s) / 5.0;
                            if let (Some(tf_d), Some(br_m)) = (make_tf(dw, custom_fonts, f2, 8.0 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr2, pal.muted))) {
                                for (i, d) in days.iter().enumerate() {
                                    let dx = x + 18.0 * s + i as f32 * sw;
                                    draw_txt_shadow(rt, d, &tf_d, D2D_RECT_F { left: dx, top: y + h - 22.0 * s, right: dx + sw, bottom: y + h - 6.0 * s }, &br_m, sh, s);
                                }
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                }
                FlagshipFamily::ChronoLcd => {
                    draw_card(14.0);
                    if wcfg.show_header {
                        let rc = D2D_RECT_F { left: x + pad, top: y + pad - 2.0 * s, right: x + w - pad, bottom: y + pad + 18.0 * s };
                        let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                        if tr0.visible {
                            let mut ph = pal;
                            ph.fg = elem_col(tr0, pal.fg);
                            draw_lcd_badge(rt, dw, custom_fonts, "WTH", D2D_RECT_F { left: x + pad, top: y + pad, right: x + pad + 38.0 * s, bottom: y + pad + 16.0 * s }, true, &ph, s);
                            if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[0], pick_font(&wcfg.custom_font, "Consolas")), 10.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, ph.fg)) {
                                draw_txt(rt, &city.to_uppercase(), &tf, D2D_RECT_F { left: x + pad + 44.0 * s, top: y + pad - 2.0 * s, right: x + w - pad, bottom: y + pad + 18.0 * s }, &br);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_primary {
                        let rc = D2D_RECT_F { left: x + pad + 10.0 * s, top: y + 40.0 * s, right: x + pad + 110.0 * s, bottom: y + 94.0 * s };
                        let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                        if tr1.visible {
                            let t_clean = format!("{:02}°", disp_t.abs().min(99));
                            draw_seven_seg_text(rt, &t_clean, x + pad + 14.0 * s, y + 44.0 * s, 26.0 * s, 48.0 * s, 6.0 * s, elem_col(tr1, pal.fg), pal.ghost, true);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_icon {
                        let rc = D2D_RECT_F { left: x + w - pad - 62.0 * s, top: y + 42.0 * s, right: x + w - pad - 12.0 * s, bottom: y + 90.0 * s };
                        let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                        if tr3.visible {
                            let ic = elem_col(tr3, pal.fg);
                            draw_weather_glyph(rt, x + w - pad - 38.0 * s, y + 66.0 * s, 22.0 * s, code, is_night, false, ic, ic, t, s);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_footer {
                        let rc = D2D_RECT_F { left: x + pad, top: y + h - pad - 14.0 * s, right: x + w - pad, bottom: y + h - pad - 4.0 * s };
                        let g = begin_xf(rt, 2, tr2, rc, s, &mut boxes_slice);
                        if tr2.visible {
                            let mut pf = pal;
                            pf.fg = elem_col(tr2, pal.fg);
                            draw_lcd_bar(rt, rc, 18, (wsnap.humidity as f32 / 100.0).clamp(0.1, 1.0), &pf, s);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                }
                FlagshipFamily::FieldConsole => {
                    draw_card(16.0);
                    let oled = D2D_RECT_F { left: x + 16.0 * s, top: y + 26.0 * s, right: x + w * 0.62, bottom: y + h - 16.0 * s };
                    if opts.show_plate {
                        if let Some(br_o) = solid(rt, pal.bg2) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: oled, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_o);
                        }
                    }
                    if wcfg.show_header {
                        let rc = D2D_RECT_F { left: x + 18.0 * s, top: y + 8.0 * s, right: x + w - 18.0 * s, bottom: y + 22.0 * s };
                        let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                        if tr0.visible {
                            if let (Some(tf_h), Some(br_m)) = (make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[0], pick_font(&wcfg.custom_font, "Bahnschrift")), 8.5 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr0, pal.muted))) {
                                draw_txt_shadow(rt, &format!("METEO // {}", city.to_uppercase()), &tf_h, rc, &br_m, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_primary {
                        let rc = D2D_RECT_F { left: oled.left, top: oled.top + 8.0 * s, right: oled.right, bottom: oled.bottom - 26.0 * s };
                        let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                        if tr1.visible {
                            if let (Some(tf_t), Some(br_o)) = (make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[1], pick_font(&wcfg.custom_font, "Consolas")), 32.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr1, if opts.show_plate { pal.fg_on_bg2 } else { pal.fg }))) {
                                draw_txt_shadow(rt, &temp_s, &tf_t, rc, &br_o, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_footer {
                        let rc = D2D_RECT_F { left: oled.left, top: oled.bottom - 28.0 * s, right: oled.right, bottom: oled.bottom - 6.0 * s };
                        let g = begin_xf(rt, 2, tr2, rc, s, &mut boxes_slice);
                        if tr2.visible {
                            if let (Some(tf_s), Some(br_a)) = (make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[2], pick_font(&wcfg.custom_font, "Consolas")), 9.0 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr2, pal.accent))) {
                                draw_txt_shadow(rt, &cond.to_uppercase(), &tf_s, rc, &br_a, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_icon {
                        let dcx = x + w * 0.80;
                        let dcy = y + h * 0.56;
                        let rc = D2D_RECT_F { left: dcx - 32.0 * s, top: dcy - 32.0 * s, right: dcx + 32.0 * s, bottom: dcy + 32.0 * s };
                        let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                        if tr3.visible {
                            draw_rotary_dial(rt, dcx, dcy, 30.0 * s, (wsnap.humidity as f32 / 100.0).clamp(0.1, 1.0), elem_col(tr3, pal.accent2), &pal, s);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                }
                _ => {
                    draw_card(default_rad_px);
                    if wcfg.show_icon {
                        let rc = D2D_RECT_F { left: x + 22.0 * s, top: y + 18.0 * s, right: x + 70.0 * s, bottom: y + 66.0 * s };
                        let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                        if tr3.visible {
                            draw_weather_glyph(rt, x + 46.0 * s, y + 42.0 * s, 22.0 * s, code, is_night, fam == FlagshipFamily::ModularBento, elem_col(tr3, pal.fg), pal.accent, t, s);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_primary {
                        let rc = D2D_RECT_F { left: x + 96.0 * s, top: y + 12.0 * s, right: x + w - 18.0 * s, bottom: y + 54.0 * s };
                        let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                        if tr1.visible {
                            if let (Some(tf_t), Some(br_f)) = (make_tf(dw, custom_fonts, f1, 34.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, elem_col(tr1, pal.fg))) {
                                draw_txt_shadow(rt, &temp_s, &tf_t, rc, &br_f, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_header {
                        let rc = D2D_RECT_F { left: x + 84.0 * s, top: y + 52.0 * s, right: x + w - 18.0 * s, bottom: y + 70.0 * s };
                        let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                        if tr0.visible {
                            if let (Some(tf_c), Some(br_m)) = (make_tf(dw, custom_fonts, f0, 10.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, elem_col(tr0, pal.muted))) {
                                draw_txt_shadow(rt, &format!("{} · {}", cond, city), &tf_c, rc, &br_m, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_footer {
                        let rc = D2D_RECT_F { left: x + 16.0 * s, top: y + 84.0 * s, right: x + w - 16.0 * s, bottom: y + h - 8.0 * s };
                        let g = begin_xf(rt, 2, tr2, rc, s, &mut boxes_slice);
                        if tr2.visible {
                            let col_w = (w - 32.0 * s) / 4.0;
                            let hrs = [("12:00", disp_t), ("14:00", disp_t + 1), ("16:00", disp_t - 1), ("18:00", disp_t - 3)];
                            if let (Some(tf_h), Some(tf_v), Some(br_m), Some(br_f)) = (
                                make_tf(dw, custom_fonts, f2, 8.5 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER),
                                make_tf(dw, custom_fonts, f2, 10.5 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                                solid(rt, elem_col(tr2, pal.muted)),
                                solid(rt, elem_col(tr2, pal.fg)),
                            ) {
                                for (i, (hr, tv)) in hrs.into_iter().enumerate() {
                                    let cx = x + 16.0 * s + col_w * (i as f32 + 0.5);
                                    draw_txt_shadow(rt, hr, &tf_h, D2D_RECT_F { left: cx - col_w * 0.5, top: y + 84.0 * s, right: cx + col_w * 0.5, bottom: y + 100.0 * s }, &br_m, sh, s);
                                    draw_weather_glyph(rt, cx, y + 112.0 * s, 8.0 * s, if i >= 2 { 2 } else { code }, false, false, elem_col(tr2, pal.fg), pal.accent, t, s);
                                    draw_txt_shadow(rt, &format!("{}°", tv), &tf_v, D2D_RECT_F { left: cx - col_w * 0.5, top: y + 124.0 * s, right: cx + col_w * 0.5, bottom: y + h - 8.0 * s }, &br_f, sh, s);
                                }
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // CALENDAR — CLEAN MONTH GRID (Matches Concept Sheets 01, 03, 04 + Glass/Console/LCD)
        // --------------------------------------------------------------------
        ExtWidgetId::Calendar => {
            draw_card(default_rad_px);
            let st = GetLocalTime();
            let year = st.wYear as i32;
            let month = st.wMonth as u32;
            let today = st.wDay as u32;
            let month_name = crate::i18n::tr_month(month).to_uppercase();
            let first_wd = first_weekday_of_month_pub(year, month);
            let dim = days_in_month_pub(year, month);

            if wcfg.show_header {
                let hdr_rc = D2D_RECT_F { left: x + pad, top: y + 12.0 * s, right: x + w - pad, bottom: y + 38.0 * s };
                let g = begin_xf(rt, 0, tr0, hdr_rc, s, &mut boxes_slice);
                if tr0.visible {
                    match fam {
                        FlagshipFamily::ExpressiveTonal => {
                            let pr = D2D_RECT_F { left: x + w * 0.5 - 38.0 * s, top: y + 14.0 * s, right: x + w * 0.5 + 38.0 * s, bottom: y + 38.0 * s };
                            if let Some(br_a) = solid(rt, elem_col(tr0, pal.accent)) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: pr, radiusX: 12.0 * s, radiusY: 12.0 * s }, &br_a);
                            }
                            if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, f0, 11.5 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_EXTRA_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, pal.accent_fg)) {
                                draw_txt(rt, &month_name.chars().take(3).collect::<String>(), &tf, pr, &br);
                            }
                        }
                        FlagshipFamily::ChronoLcd => {
                            let mut ph = pal;
                            ph.fg = elem_col(tr0, pal.fg);
                            draw_lcd_badge(rt, dw, custom_fonts, &month_name.chars().take(3).collect::<String>(), D2D_RECT_F { left: x + pad, top: y + pad, right: x + pad + 44.0 * s, bottom: y + pad + 18.0 * s }, true, &ph, s);
                            if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[0], pick_font(&wcfg.custom_font, "Consolas")), 11.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, ph.fg)) {
                                draw_txt(rt, &format!("{}", year), &tf, D2D_RECT_F { left: x + w * 0.5, top: y + pad, right: x + w - pad, bottom: y + pad + 18.0 * s }, &br);
                            }
                        }
                        _ => {
                            if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, f0, 13.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr0, if fam == FlagshipFamily::ModularBento { pal.accent } else { pal.fg }))) {
                                draw_txt_shadow(rt, &month_name, &tf, D2D_RECT_F { left: x + pad, top: y + 14.0 * s, right: x + w - pad, bottom: y + 36.0 * s }, &br, sh, s);
                            }
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }

            let grid_l = x + pad;
            let grid_r = x + w - pad;
            let cell_w = (grid_r - grid_l) / 7.0;
            let wd_y = y + 44.0 * s;
            let wd_rc = D2D_RECT_F { left: grid_l, top: wd_y, right: grid_r, bottom: wd_y + 16.0 * s };
            {
                let g = begin_xf(rt, 1, tr1, wd_rc, s, &mut boxes_slice);
                if tr1.visible {
                    if let (Some(tf_w), Some(br_m)) = (make_tf(dw, custom_fonts, f1, 8.5 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr1, pal.muted))) {
                        for i in 0..7usize {
                            let wd = crate::i18n::tr_weekday_1char(i);
                            draw_txt_shadow(rt, wd, &tf_w, D2D_RECT_F { left: grid_l + i as f32 * cell_w, top: wd_y, right: grid_l + (i + 1) as f32 * cell_w, bottom: wd_y + 16.0 * s }, &br_m, sh, s);
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_dividers && fam == FlagshipFamily::OverdropMinimal {
                if let Some(br_l) = solid(rt, pal.border) {
                    rt.DrawLine(Vector2 { X: grid_l, Y: wd_y + 18.0 * s }, Vector2 { X: grid_r, Y: wd_y + 18.0 * s }, &br_l, 0.9 * s, None);
                }
            }
            let start_y = wd_y + 22.0 * s;
            let days_rc = D2D_RECT_F { left: grid_l, top: start_y, right: grid_r, bottom: y + h - pad };
            {
                let g = begin_xf(rt, 2, tr2, days_rc, s, &mut boxes_slice);
                if tr2.visible {
                    let cell_h = (y + h - pad - start_y) / 6.0;
                    if let (Some(tf_d), Some(br_f), Some(br_a), Some(br_af)) = (
                        make_tf(dw, custom_fonts, f2, 10.0 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr2, pal.fg)),
                        solid(rt, elem_col(tr3, pal.accent)),
                        solid(rt, pal.accent_fg),
                    ) {
                        for d in 1..=dim {
                            let slot = (first_wd as u32) + (d - 1);
                            let col = (slot % 7) as f32;
                            let row = (slot / 7) as f32;
                            let cx = grid_l + (col + 0.5) * cell_w;
                            let cy = start_y + (row + 0.5) * cell_h;
                            let rc = D2D_RECT_F { left: grid_l + col * cell_w, top: start_y + row * cell_h, right: grid_l + (col + 1.0) * cell_w, bottom: start_y + (row + 1.0) * cell_h };
                            let is_today = d == today;
                            if is_today {
                                if fam == FlagshipFamily::OverdropMinimal {
                                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx - 10.5 * s, Y: cy }, radiusX: 2.6 * s, radiusY: 2.6 * s }, &br_a);
                                    draw_txt(rt, &format!("{}", d), &tf_d, rc, &br_f);
                                } else {
                                    let rad = (cell_w.min(cell_h) * 0.44).max(8.0 * s);
                                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: rad, radiusY: rad }, &br_a);
                                    draw_txt(rt, &format!("{}", d), &tf_d, rc, &br_af);
                                }
                            } else {
                                draw_txt_shadow(rt, &format!("{}", d), &tf_d, rc, &br_f, sh, s);
                            }
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // --------------------------------------------------------------------
        // POMODORO FOCUS TIMER
        // --------------------------------------------------------------------
        ExtWidgetId::Pomodoro => {
            let total = (if rt_state.pomo_break {
                ExtRuntimeState::pomo_break_secs(wcfg.mode_idx)
            } else {
                ExtRuntimeState::pomo_work_secs(wcfg.mode_idx)
            })
            .max(1) as f32;
            let rem = rt_state.pomo_rem_secs.min(total as u32);
            let frac = (rem as f32 / total).clamp(0.0, 1.0);
            let mmss = format!("{:02}:{:02}", rem / 60, rem % 60);
            let is_circle = matches!(fam, FlagshipFamily::ExpressiveTonal | FlagshipFamily::LiquidGlass);
            let cx = x + w * 0.5;

            if is_circle {
                let cy = y + h * 0.5;
                let r = w.min(h) * 0.48;
                if fam == FlagshipFamily::ExpressiveTonal {
                    if opts.show_plate {
                        draw_scalloped_flower(rt, cx, cy, r, 12, 0.06, pal.bg, pal.border, pal.shadow, s);
                    }
                    if wcfg.show_footer {
                        let ring_rc = D2D_RECT_F { left: cx - r * 0.78, top: cy - r * 0.78, right: cx + r * 0.78, bottom: cy + r * 0.78 };
                        let g = begin_xf(rt, 3, tr3, ring_rc, s, &mut boxes_slice);
                        if tr3.visible {
                            draw_arc_gauge(rt, cx, cy, r * 0.74, 6.0 * s, frac, pal.track, elem_col(tr3, pal.accent));
                        }
                        end_elem_xf_slot(rt, g);
                    }
                } else {
                    draw_flagship_circle_opts(rt, cx, cy, r, &pal, opts, s);
                    if wcfg.show_footer {
                        let ring_rc = D2D_RECT_F { left: cx - r * 0.88, top: cy - r * 0.88, right: cx + r * 0.88, bottom: cy + r * 0.88 };
                        let g = begin_xf(rt, 3, tr3, ring_rc, s, &mut boxes_slice);
                        if tr3.visible {
                            draw_arc_gauge(rt, cx, cy, r * 0.84, 3.8 * s, frac, pal.track, elem_col(tr3, if opts.custom_accent.is_some() { pal.accent } else { pal.fg }));
                        }
                        end_elem_xf_slot(rt, g);
                    }
                }
                if wcfg.show_header {
                    let rc = D2D_RECT_F { left: cx - 50.0 * s, top: cy - 42.0 * s, right: cx + 50.0 * s, bottom: cy - 24.0 * s };
                    let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                    if tr0.visible {
                        if let (Some(tf_s), Some(br_m)) = (make_tf(dw, custom_fonts, f0, 9.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr0, pal.muted))) {
                            draw_txt_shadow(rt, if rt_state.pomo_break { "BREAK" } else { "FOCUS" }, &tf_s, rc, &br_m, sh, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_primary {
                    let rc = D2D_RECT_F { left: cx - 64.0 * s, top: cy - 22.0 * s, right: cx + 64.0 * s, bottom: cy + 16.0 * s };
                    let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                    if tr1.visible {
                        if let (Some(tf), Some(br_f)) = (make_tf(dw, custom_fonts, f1, 30.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr1, pal.fg))) {
                            draw_txt_shadow(rt, &mmss, &tf, rc, &br_f, sh, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
            } else {
                draw_card(default_rad_px);
                if fam == FlagshipFamily::ChronoLcd {
                    if wcfg.show_header {
                        let rc = D2D_RECT_F { left: x + pad, top: y + pad, right: x + pad + 42.0 * s, bottom: y + pad + 16.0 * s };
                        let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                        if tr0.visible {
                            let mut ph = pal;
                            ph.fg = elem_col(tr0, pal.fg);
                            draw_lcd_badge(rt, dw, custom_fonts, if rt_state.pomo_running { "RUN" } else { "HOLD" }, rc, rt_state.pomo_running, &ph, s);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_primary {
                        let dw_d = 24.0 * s;
                        let tw = measure_seven_seg_text(&mmss, dw_d, 6.0 * s);
                        let rc = D2D_RECT_F { left: cx - tw * 0.5, top: y + 42.0 * s, right: cx + tw * 0.5, bottom: y + 86.0 * s };
                        let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                        if tr1.visible {
                            draw_seven_seg_text(rt, &mmss, cx - tw * 0.5, y + 42.0 * s, dw_d, 44.0 * s, 6.0 * s, elem_col(tr1, pal.fg), pal.ghost, true);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_footer {
                        let rc = D2D_RECT_F { left: x + pad, top: y + 96.0 * s, right: x + w - pad, bottom: y + 104.0 * s };
                        let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                        if tr3.visible {
                            let mut pf = pal;
                            pf.fg = elem_col(tr3, pal.fg);
                            draw_lcd_bar(rt, rc, 16, frac, &pf, s);
                        }
                        end_elem_xf_slot(rt, g);
                    }
                } else {
                    if wcfg.show_header {
                        let rc = D2D_RECT_F { left: x + pad, top: y + 14.0 * s, right: x + w - pad, bottom: y + 30.0 * s };
                        let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                        if tr0.visible {
                            if let (Some(tf_l), Some(br_m)) = (make_tf(dw, custom_fonts, f0, 9.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr0, pal.muted))) {
                                draw_txt_shadow(rt, if rt_state.pomo_break { "BREAK TIMER" } else { "FOCUS SESSION" }, &tf_l, rc, &br_m, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_primary {
                        let rc = D2D_RECT_F { left: x + pad, top: y + 32.0 * s, right: x + w - pad, bottom: y + 84.0 * s };
                        let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                        if tr1.visible {
                            if let (Some(tf_t), Some(br_f)) = (make_tf(dw, custom_fonts, f1, 36.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr1, pal.fg))) {
                                draw_txt_shadow(rt, &mmss, &tf_t, rc, &br_f, sh, s);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                    if wcfg.show_footer {
                        let bar = D2D_RECT_F { left: x + pad, top: y + 92.0 * s, right: x + w - pad, bottom: y + 98.0 * s };
                        let g = begin_xf(rt, 3, tr3, bar, s, &mut boxes_slice);
                        if tr3.visible {
                            if let (Some(br_tr), Some(br_a)) = (solid(rt, pal.track), solid(rt, elem_col(tr3, pal.accent))) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar, radiusX: 3.0 * s, radiusY: 3.0 * s }, &br_tr);
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { right: bar.left + (bar.right - bar.left) * frac, ..bar }, radiusX: 3.0 * s, radiusY: 3.0 * s }, &br_a);
                            }
                        }
                        end_elem_xf_slot(rt, g);
                    }
                }
            }

            // Synced Pomodoro interactive buttons via pomodoro_button_layout!
            let playout = pomodoro_button_layout(wcfg);
            let p_items: [(Option<(f32, f32, f32, f32)>, &str, u8, bool); 3] = [
                (playout.start_btn, if rt_state.pomo_running { "||" } else { "▶" }, 0, true),
                (playout.reset_btn, "↺", 1, false),
                (playout.skip_btn, "»", 2, false),
            ];
            for (opt_r, lbl, btn_id, prim) in p_items {
                if let Some((bx0, by0, bx1, by1)) = opt_r {
                    let br = D2D_RECT_F { left: x + bx0 * s, top: y + by0 * s, right: x + bx1 * s, bottom: y + by1 * s };
                    let hov = matches!(hovered, WidgetHitZone::ExtBtn(ExtWidgetId::Pomodoro, b) if b == btn_id);
                    let fill = if prim || hov { elem_col(tr3, pal.accent) } else { pal.bg3 };
                    let fg_c = if prim || hov { pal.accent_fg } else { pal.fg };
                    if fam == FlagshipFamily::FieldConsole {
                        draw_beveled_keycap(rt, br, 7.0 * s, fill, hov, None, s);
                    } else if let Some(b) = solid(rt, fill) {
                        let rad = (br.bottom - br.top) * 0.48;
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: rad, radiusY: rad }, &b);
                    }
                    if let (Some(tf), Some(b_fg)) = (make_tf(dw, custom_fonts, f3, 10.5 * fs3 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, fg_c)) {
                        draw_txt(rt, lbl, &tf, br, &b_fg);
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // WORLD CLOCK — DUAL LIVE TIMEZONE CARD / SPLIT PILL
        // --------------------------------------------------------------------
        ExtWidgetId::WorldClock => {
            let slots = resolve_world_clock_slots(cfg);
            let utc = GetSystemTime();
            let utc_mins = (utc.wHour as i32) * 60 + (utc.wMinute as i32);
            if fam == FlagshipFamily::ExpressiveTonal {
                if opts.show_plate {
                    let rad = opts.resolve_radius(lh * 0.48, h * 0.48, s);
                    draw_split_pill(rt, card_rect, rad, 0.50, pal.bg, pal.bg2, pal.border, pal.shadow, s);
                }
            } else {
                draw_card(default_rad_px);
            }
            let mid = x + w * 0.5;
            if wcfg.show_dividers && fam != FlagshipFamily::ExpressiveTonal {
                if let Some(br_d) = solid(rt, pal.border) {
                    rt.DrawLine(Vector2 { X: mid, Y: y + pad }, Vector2 { X: mid, Y: y + h - pad }, &br_d, 1.0 * s, None);
                }
            }
            let cities_rc = D2D_RECT_F { left: x + pad, top: y + 14.0 * s, right: x + w - pad, bottom: y + 36.0 * s };
            let times_rc = D2D_RECT_F { left: x + pad, top: y + 42.0 * s, right: x + w - pad, bottom: y + h - 14.0 * s };
            {
                let g1 = begin_xf(rt, 1, tr1, cities_rc, s, &mut boxes_slice);
                if tr1.visible {
                    for (i, city) in slots.iter().take(2).enumerate() {
                        let x0 = if i == 0 { x + pad } else { mid + 10.0 * s };
                        let x1 = if i == 0 { mid - 10.0 * s } else { x + w - pad };
                        let mut_c = elem_col(tr1, if fam == FlagshipFamily::ExpressiveTonal && i == 1 { D2D1_COLOR_F { a: 0.78, ..pal.fg_on_bg2 } } else { pal.muted });
                        let code_s: String = city.name.chars().filter(|ch| ch.is_ascii_alphabetic()).take(3).collect::<String>().to_ascii_uppercase();
                        if fam == FlagshipFamily::ChronoLcd {
                            let mut pc = pal;
                            pc.fg = elem_col(tr1, pal.fg);
                            draw_lcd_badge(rt, dw, custom_fonts, &code_s, D2D_RECT_F { left: x0, top: y + pad, right: x0 + 38.0 * s, bottom: y + pad + 16.0 * s }, i == 0, &pc, s);
                        } else if let (Some(tf_c), Some(br_m)) = (make_tf(dw, custom_fonts, f1, 10.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, mut_c)) {
                            draw_txt_shadow(rt, &city.name.to_uppercase(), &tf_c, D2D_RECT_F { left: x0, top: y + 18.0 * s, right: x1, bottom: y + 36.0 * s }, &br_m, sh, s);
                        }
                    }
                }
                end_elem_xf_slot(rt, g1);
            }
            {
                let g2 = begin_xf(rt, 2, tr2, times_rc, s, &mut boxes_slice);
                if tr2.visible {
                    for (i, city) in slots.iter().take(2).enumerate() {
                        let mut m = (utc_mins + city.offset_mins) % 1440;
                        if m < 0 { m += 1440; }
                        let hh = (m / 60) as u32;
                        let mm = (m % 60) as u32;
                        let use_24 = wcfg.feats[0] || cfg.widgets_24h;
                        let t_str = if use_24 {
                            format!("{:02}:{:02}", hh, mm)
                        } else {
                            let h12 = if hh % 12 == 0 { 12 } else { hh % 12 };
                            format!("{:02}:{:02}", h12, mm)
                        };
                        let ampm = if use_24 { "" } else if hh >= 12 { " PM" } else { " AM" };
                        let x0 = if i == 0 { x + pad } else { mid + 10.0 * s };
                        let x1 = if i == 0 { mid - 10.0 * s } else { x + w - pad };
                        let fg_c = elem_col(tr2, if fam == FlagshipFamily::ExpressiveTonal && i == 1 { pal.fg_on_bg2 } else { pal.fg });
                        let mut_c = elem_col(tr2, if fam == FlagshipFamily::ExpressiveTonal && i == 1 { D2D1_COLOR_F { a: 0.78, ..pal.fg_on_bg2 } } else { pal.muted });
                        if fam == FlagshipFamily::ChronoLcd {
                            let dw_d = 17.5 * s;
                            let tw = measure_seven_seg_text(&t_str, dw_d, 4.0 * s);
                            draw_seven_seg_text(rt, &t_str, (x0 + x1) * 0.5 - tw * 0.5, y + 48.0 * s, dw_d, 34.0 * s, 4.0 * s, fg_c, pal.ghost, true);
                        } else if let (Some(tf_t), Some(tf_o), Some(br_m), Some(br_f)) = (
                            make_tf(dw, custom_fonts, f2, 28.0 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            make_tf(dw, custom_fonts, f2, 9.0 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, mut_c),
                            solid(rt, fg_c),
                        ) {
                            draw_txt_shadow(rt, &t_str, &tf_t, D2D_RECT_F { left: x0, top: y + 42.0 * s, right: x1, bottom: y + 88.0 * s }, &br_f, sh, s);
                            let off_s = format!(
                                "{}{}",
                                crate::widgets_extra::format_utc_offset(city.offset_mins),
                                ampm
                            );
                            draw_txt_shadow(rt, &off_s, &tf_o, D2D_RECT_F { left: x0, top: y + h - 32.0 * s, right: x1, bottom: y + h - 14.0 * s }, &br_m, sh, s);
                        }
                    }
                }
                end_elem_xf_slot(rt, g2);
            }
        }

        // --------------------------------------------------------------------
        // NETWORK SPEED MONITOR (LIVE SPARKLINE / OSCILLOSCOPE)
        // --------------------------------------------------------------------
        ExtWidgetId::Network => {
            draw_card(default_rad_px);
            let down_mbps = (rt_state.down_bps * 8.0 / 1_000_000.0).max(0.0);
            let up_mbps = (rt_state.up_bps * 8.0 / 1_000_000.0).max(0.0);
            let any_nz = rt_state.net_history.iter().any(|&v| v > 0.01);
            let hist: Vec<f32> = if any_nz {
                rt_state.net_history.iter().copied().collect()
            } else {
                vec![28.0, 44.0, 38.0, 62.0, 51.0, 88.0, 74.0, 95.0, 64.0, 82.0]
            };
            if fam == FlagshipFamily::ChronoLcd {
                if wcfg.show_header {
                    let rc = D2D_RECT_F { left: x + pad, top: y + pad, right: x + pad + 38.0 * s, bottom: y + pad + 16.0 * s };
                    let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                    if tr0.visible {
                        let mut ph = pal;
                        ph.fg = elem_col(tr0, pal.fg);
                        draw_lcd_badge(rt, dw, custom_fonts, "NET", rc, true, &ph, s);
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_primary {
                    let rc = D2D_RECT_F { left: x + pad, top: y + 40.0 * s, right: x + w - pad, bottom: y + 86.0 * s };
                    let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                    if tr1.visible {
                        let c1 = elem_col(tr1, pal.fg);
                        let spd = format!("{:03.0}", down_mbps.min(999.0));
                        draw_seven_seg_text(rt, &spd, x + pad, y + 42.0 * s, 22.0 * s, 40.0 * s, 5.0 * s, c1, pal.ghost, true);
                        if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[1], pick_font(&wcfg.custom_font, "Consolas")), 10.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, c1)) {
                            draw_txt(rt, &format!("MBPS  ↑{:.1}", up_mbps), &tf, D2D_RECT_F { left: x + 104.0 * s, top: y + 58.0 * s, right: x + w - pad, bottom: y + 84.0 * s }, &br);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_footer {
                    let rc = D2D_RECT_F { left: x + pad, top: y + h - pad - 14.0 * s, right: x + w - pad, bottom: y + h - pad - 4.0 * s };
                    let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                    if tr3.visible {
                        let mut pf = pal;
                        pf.fg = elem_col(tr3, pal.fg);
                        draw_lcd_bar(rt, rc, 20, (down_mbps / 150.0).clamp(0.12, 1.0), &pf, s);
                    }
                    end_elem_xf_slot(rt, g);
                }
            } else {
                if wcfg.show_header {
                    let rc = D2D_RECT_F { left: x + pad, top: y + 12.0 * s, right: x + w - pad, bottom: y + 28.0 * s };
                    let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                    if tr0.visible {
                        if let (Some(tf_h), Some(tf_s), Some(br_m)) = (
                            make_tf(dw, custom_fonts, f0, 9.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            make_tf(dw, custom_fonts, f0, 9.5 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_TRAILING),
                            solid(rt, elem_col(tr0, pal.muted)),
                        ) {
                            draw_txt_shadow(rt, "NETWORK", &tf_h, D2D_RECT_F { left: x + pad, top: y + 12.0 * s, right: x + w * 0.5, bottom: y + 28.0 * s }, &br_m, sh, s);
                            draw_txt_shadow(rt, &format!("↑ {:.1} Mbps", up_mbps), &tf_s, D2D_RECT_F { left: x + w * 0.5, top: y + 12.0 * s, right: x + w - pad, bottom: y + 28.0 * s }, &br_m, sh, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_primary {
                    let rc = D2D_RECT_F { left: x + pad, top: y + h - 38.0 * s, right: x + w - pad, bottom: y + h - 12.0 * s };
                    let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                    if tr1.visible {
                        if let (Some(tf_v), Some(br_f)) = (make_tf(dw, custom_fonts, f1, 20.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr1, pal.fg))) {
                            draw_txt_shadow(rt, &format!("{:.1} Mbps", down_mbps), &tf_v, rc, &br_f, sh, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_footer {
                    let plot_r = D2D_RECT_F { left: x + pad, top: y + 34.0 * s, right: x + w - pad, bottom: y + h - 44.0 * s };
                    let g = begin_xf(rt, 3, tr3, plot_r, s, &mut boxes_slice);
                    if tr3.visible {
                        if fam == FlagshipFamily::FieldConsole {
                            if opts.show_plate {
                                if let Some(br_o) = solid(rt, pal.bg2) {
                                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: plot_r, radiusX: 7.0 * s, radiusY: 7.0 * s }, &br_o);
                                }
                            }
                            draw_smooth_sparkline(rt, D2D_RECT_F { left: plot_r.left + 8.0 * s, top: plot_r.top + 6.0 * s, right: plot_r.right - 8.0 * s, bottom: plot_r.bottom - 6.0 * s }, &hist, elem_col(tr3, pal.accent), 1.9 * s);
                        } else {
                            draw_smooth_sparkline(rt, plot_r, &hist, elem_col(tr3, if fam == FlagshipFamily::OverdropMinimal && opts.custom_accent.is_none() { pal.fg } else { pal.accent }), 1.8 * s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
            }
        }

        // --------------------------------------------------------------------
        // GPU THERMAL METER
        // --------------------------------------------------------------------
        ExtWidgetId::Gpu => {
            let temp = rt_state.gpu_temp_c.round() as u32;
            let load = rt_state.gpu_load_pct.clamp(0.0, 100.0);
            let vram = if rt_state.vram_total_mb > 1.0 {
                (rt_state.vram_used_mb / rt_state.vram_total_mb * 100.0).clamp(0.0, 100.0)
            } else {
                44.0
            };
            draw_card(default_rad_px);
            if fam == FlagshipFamily::FieldConsole {
                if wcfg.show_icon {
                    let rc = D2D_RECT_F { left: x + 30.0 * s, top: y + h * 0.54 - 34.0 * s, right: x + 98.0 * s, bottom: y + h * 0.54 + 34.0 * s };
                    let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                    if tr3.visible {
                        draw_rotary_dial(rt, x + 64.0 * s, y + h * 0.54, 32.0 * s, (temp as f32 / 95.0).clamp(0.1, 1.0), elem_col(tr3, pal.accent), &pal, s);
                    }
                    end_elem_xf_slot(rt, g);
                }
                let oled = D2D_RECT_F { left: x + 120.0 * s, top: y + 24.0 * s, right: x + w - 16.0 * s, bottom: y + h - 18.0 * s };
                if opts.show_plate {
                    if let Some(br_o) = solid(rt, pal.bg2) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: oled, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_o);
                    }
                }
                if wcfg.show_primary {
                    let rc = D2D_RECT_F { left: oled.left, top: oled.top + 8.0 * s, right: oled.right, bottom: oled.top + 48.0 * s };
                    let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                    if tr1.visible {
                        if let (Some(tf_t), Some(br_f)) = (make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[1], pick_font(&wcfg.custom_font, "Consolas")), 26.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr1, if opts.show_plate { pal.fg_on_bg2 } else { pal.fg }))) {
                            draw_txt_shadow(rt, &format!("{}°C", temp), &tf_t, rc, &br_f, sh, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_footer {
                    let rc = D2D_RECT_F { left: oled.left, top: oled.bottom - 30.0 * s, right: oled.right, bottom: oled.bottom - 8.0 * s };
                    let g = begin_xf(rt, 2, tr2, rc, s, &mut boxes_slice);
                    if tr2.visible {
                        if let (Some(tf_s), Some(br_a)) = (make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[2], pick_font(&wcfg.custom_font, "Consolas")), 9.0 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr2, pal.accent))) {
                            draw_txt_shadow(rt, &format!("LOAD {}%  VRAM {}%", load.round() as u32, vram.round() as u32), &tf_s, rc, &br_a, sh, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
            } else if fam == FlagshipFamily::ChronoLcd {
                if wcfg.show_header {
                    let rc = D2D_RECT_F { left: x + pad, top: y + pad, right: x + pad + 38.0 * s, bottom: y + pad + 16.0 * s };
                    let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                    if tr0.visible {
                        let mut ph = pal;
                        ph.fg = elem_col(tr0, pal.fg);
                        draw_lcd_badge(rt, dw, custom_fonts, "GPU", rc, true, &ph, s);
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_primary {
                    let rc = D2D_RECT_F { left: x + pad, top: y + 40.0 * s, right: x + w * 0.55, bottom: y + 84.0 * s };
                    let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                    if tr1.visible {
                        draw_seven_seg_text(rt, &format!("{:02}°C", temp.min(99)), x + pad, y + 40.0 * s, 21.0 * s, 40.0 * s, 5.0 * s, elem_col(tr1, pal.fg), pal.ghost, true);
                    }
                    end_elem_xf_slot(rt, g);
                }
                {
                    let rc = D2D_RECT_F { left: x + w * 0.56, top: y + 42.0 * s, right: x + w - pad, bottom: y + 84.0 * s };
                    let g = begin_xf(rt, 2, tr2, rc, s, &mut boxes_slice);
                    if tr2.visible {
                        if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[2], pick_font(&wcfg.custom_font, "Consolas")), 9.5 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, elem_col(tr2, pal.fg))) {
                            draw_txt(rt, &format!("LD {:02}%", load.round() as u32), &tf, D2D_RECT_F { left: x + w * 0.56, top: y + 42.0 * s, right: x + w - pad, bottom: y + 62.0 * s }, &br);
                            draw_txt(rt, &format!("VR {:02}%", vram.round() as u32), &tf, D2D_RECT_F { left: x + w * 0.56, top: y + 62.0 * s, right: x + w - pad, bottom: y + 84.0 * s }, &br);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_footer {
                    let rc = D2D_RECT_F { left: x + pad, top: y + h - pad - 14.0 * s, right: x + w - pad, bottom: y + h - pad - 4.0 * s };
                    let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                    if tr3.visible {
                        let mut pf = pal;
                        pf.fg = elem_col(tr3, pal.fg);
                        draw_lcd_bar(rt, rc, 20, load / 100.0, &pf, s);
                    }
                    end_elem_xf_slot(rt, g);
                }
            } else {
                if wcfg.show_header {
                    let rc = D2D_RECT_F { left: x + pad, top: y + 12.0 * s, right: x + w * 0.55, bottom: y + 28.0 * s };
                    let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                    if tr0.visible {
                        if let (Some(tf_h), Some(br_m)) = (make_tf(dw, custom_fonts, f0, 9.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr0, pal.muted))) {
                            draw_txt_shadow(rt, "GPU THERMAL", &tf_h, rc, &br_m, sh, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_primary {
                    let rc = D2D_RECT_F { left: x + pad, top: y + 34.0 * s, right: x + 134.0 * s, bottom: y + 84.0 * s };
                    let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                    if tr1.visible {
                        if let (Some(tf_t), Some(br_f)) = (make_tf(dw, custom_fonts, f1, 34.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr1, pal.fg))) {
                            draw_txt_shadow(rt, &format!("{}°C", temp), &tf_t, rc, &br_f, sh, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
                {
                    let rc = D2D_RECT_F { left: x + 140.0 * s, top: y + 36.0 * s, right: x + w - pad, bottom: y + 78.0 * s };
                    let g = begin_xf(rt, 2, tr2, rc, s, &mut boxes_slice);
                    if tr2.visible {
                        if let (Some(tf_s), Some(br_m)) = (make_tf(dw, custom_fonts, f2, 9.5 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, elem_col(tr2, pal.muted))) {
                            draw_txt_shadow(rt, &format!("CORE {}%", load.round() as u32), &tf_s, D2D_RECT_F { left: x + 140.0 * s, top: y + 36.0 * s, right: x + w - pad, bottom: y + 54.0 * s }, &br_m, sh, s);
                            draw_txt_shadow(rt, &format!("VRAM {}%", vram.round() as u32), &tf_s, D2D_RECT_F { left: x + 140.0 * s, top: y + 60.0 * s, right: x + w - pad, bottom: y + 78.0 * s }, &br_m, sh, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
                if wcfg.show_footer {
                    let rc = D2D_RECT_F { left: x + pad, top: y + h - 34.0 * s, right: x + w - pad, bottom: y + h - 14.0 * s };
                    let g = begin_xf(rt, 3, tr3, rc, s, &mut boxes_slice);
                    if tr3.visible {
                        for (bi, (frac, col)) in [(load / 100.0, elem_col(tr3, pal.accent)), (vram / 100.0, pal.accent2)].into_iter().enumerate() {
                            let by = y + h - 34.0 * s + bi as f32 * 13.0 * s;
                            let br = D2D_RECT_F { left: x + pad, top: by, right: x + w - pad, bottom: by + 6.5 * s };
                            if let (Some(bt), Some(bf)) = (solid(rt, pal.track), solid(rt, col)) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: 3.2 * s, radiusY: 3.2 * s }, &bt);
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { right: br.left + (br.right - br.left) * frac.clamp(0.04, 1.0), ..br }, radiusX: 3.2 * s, radiusY: 3.2 * s }, &bf);
                            }
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
            }
        }

        // --------------------------------------------------------------------
        // DISK DRIVES & BATTERY/BLUETOOTH DEVICES — DUAL GAUGE / SPLIT PILL
        // --------------------------------------------------------------------
        ExtWidgetId::Drives | ExtWidgetId::PowerDevices => {
            let (l_lbl, l_pct, r_lbl, r_pct, l_gk, r_gk) = if id == ExtWidgetId::Drives {
                let d0 = rt_state.drives.first().map(|d| (format!("{}:", d.letter), d.pct)).unwrap_or_else(|| ("C:".to_string(), 62.0));
                let d1 = rt_state.drives.get(1).map(|d| (format!("{}:", d.letter), d.pct)).unwrap_or_else(|| ("D:".to_string(), 38.0));
                (d0.0, d0.1.round() as u32, d1.0, d1.1.round() as u32, 4u8, 1u8)
            } else {
                let (bat, ac, _) = query_system_power();
                let l_name = if ac { "AC Power".to_string() } else { "Laptop".to_string() };
                let bt = cc_snap
                    .bt_devices
                    .iter()
                    .find(|d| d.connected)
                    .map(|d| {
                        let k = match d.kind {
                            BtDeviceKind::Audio => 3u8,
                            _ => 2u8,
                        };
                        (d.name.chars().take(10).collect::<String>(), 84u32, k)
                    })
                    .unwrap_or_else(|| ("Headphones".to_string(), 78, 3u8));
                (l_name, bat as u32, bt.0, bt.1, 4u8, bt.2)
            };

            if fam == FlagshipFamily::ExpressiveTonal {
                if opts.show_plate {
                    let rad = opts.resolve_radius(lh * 0.48, h * 0.48, s);
                    draw_split_pill(rt, card_rect, rad, 0.50, pal.bg, pal.bg2, pal.border, pal.shadow, s);
                }
                let mid = x + w * 0.5;
                for (i, (lbl, pct, x0, x1, fg_c, bar_c)) in [
                    (l_lbl.as_str(), l_pct, x + 20.0 * s, mid - 12.0 * s, pal.fg, pal.accent),
                    (r_lbl.as_str(), r_pct, mid + 14.0 * s, x + w - 20.0 * s, if opts.show_plate { pal.fg_on_bg2 } else { pal.fg }, if opts.show_plate { pal.fg_on_bg2 } else { pal.accent2 }),
                ].into_iter().enumerate() {
                    let slot_i = if i == 0 { 1usize } else { 2usize };
                    let tr_s = wcfg.elem_transforms[slot_i];
                    let fs_s = elem_fs(tr_s);
                    let f_s = pick_font(&wcfg.elem_fonts[slot_i], font);
                    let box_r = D2D_RECT_F { left: x0, top: y + 18.0 * s, right: x1, bottom: y + h - 18.0 * s };
                    let g = begin_xf(rt, slot_i, tr_s, box_r, s, &mut boxes_slice);
                    if tr_s.visible {
                        let fg_eff = elem_col(tr_s, fg_c);
                        let bar_eff = elem_col(tr_s, bar_c);
                        if let (Some(tf_l), Some(tf_v), Some(bm), Some(bf)) = (
                            make_tf(dw, custom_fonts, f_s, 9.5 * fs_s * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            make_tf(dw, custom_fonts, f_s, 26.0 * fs_s * s / PT_TO_PX, DWRITE_FONT_WEIGHT_EXTRA_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            solid(rt, D2D1_COLOR_F { a: 0.72, ..fg_eff }),
                            solid(rt, fg_eff),
                        ) {
                            if wcfg.show_header {
                                draw_txt_shadow(rt, &lbl.to_uppercase(), &tf_l, D2D_RECT_F { left: x0, top: y + 22.0 * s, right: x1, bottom: y + 40.0 * s }, &bm, sh, s);
                            }
                            if wcfg.show_primary {
                                draw_txt_shadow(rt, &format!("{}%", pct), &tf_v, D2D_RECT_F { left: x0, top: y + 40.0 * s, right: x1, bottom: y + 80.0 * s }, &bf, sh, s);
                            }
                        }
                        if wcfg.show_footer {
                            let br = D2D_RECT_F { left: x0, top: y + h - 32.0 * s, right: x1, bottom: y + h - 22.0 * s };
                            if let (Some(bt), Some(bfl)) = (solid(rt, D2D1_COLOR_F { a: 0.22, ..fg_eff }), solid(rt, bar_eff)) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: 5.0 * s, radiusY: 5.0 * s }, &bt);
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { right: br.left + ((br.right - br.left) * (pct as f32 / 100.0)).max(10.0 * s), ..br }, radiusX: 5.0 * s, radiusY: 5.0 * s }, &bfl);
                            }
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
            } else if fam == FlagshipFamily::ChronoLcd {
                draw_card(14.0);
                let mid = x + w * 0.5;
                if wcfg.show_dividers {
                    if let Some(br_d) = solid(rt, pal.track) {
                        rt.DrawLine(Vector2 { X: mid, Y: y + pad }, Vector2 { X: mid, Y: y + h - pad }, &br_d, 1.0 * s, None);
                    }
                }
                for (i, (lbl, pct, x0, x1)) in [
                    (l_lbl.as_str(), l_pct, x + pad, mid - 6.0 * s),
                    (r_lbl.as_str(), r_pct, mid + 6.0 * s, x + w - pad),
                ].into_iter().enumerate() {
                    let slot_i = if i == 0 { 1usize } else { 2usize };
                    let tr_s = wcfg.elem_transforms[slot_i];
                    let box_r = D2D_RECT_F { left: x0, top: y + pad, right: x1, bottom: y + h - pad };
                    let g = begin_xf(rt, slot_i, tr_s, box_r, s, &mut boxes_slice);
                    if tr_s.visible {
                        let mut ps_pal = pal;
                        ps_pal.fg = elem_col(tr_s, pal.fg);
                        let short = if id == ExtWidgetId::PowerDevices {
                            if i == 0 {
                                if lbl.starts_with("AC") { "PWR".to_string() } else { "BAT".to_string() }
                            } else {
                                "BT".to_string()
                            }
                        } else {
                            lbl.chars().take(4).collect::<String>().to_uppercase()
                        };
                        if wcfg.show_header {
                            draw_lcd_badge(rt, dw, custom_fonts, &short, D2D_RECT_F { left: x0 + 2.0 * s, top: y + pad + 2.0 * s, right: x0 + 44.0 * s, bottom: y + pad + 18.0 * s }, i == 0, &ps_pal, s);
                        }
                        if wcfg.show_primary {
                            let (ps, dw_seg, gap_seg) = if pct >= 100 {
                                ("100%".to_string(), 16.0 * s, 3.5 * s)
                            } else {
                                (format!("{:02}%", pct), 20.0 * s, 4.5 * s)
                            };
                            let tw = measure_seven_seg_text(&ps, dw_seg, gap_seg);
                            draw_seven_seg_text(rt, &ps, (x0 + x1) * 0.5 - tw * 0.5, y + 48.0 * s, dw_seg, 36.0 * s, gap_seg, ps_pal.fg, ps_pal.ghost, true);
                        }
                        if wcfg.show_footer {
                            draw_lcd_bar(rt, D2D_RECT_F { left: x0 + 2.0 * s, top: y + h - pad - 14.0 * s, right: x1 - 2.0 * s, bottom: y + h - pad - 5.0 * s }, 10, pct as f32 / 100.0, &ps_pal, s);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
            } else if fam == FlagshipFamily::FieldConsole {
                draw_card(16.0);
                for (i, (lbl, pct, acc)) in [(l_lbl.as_str(), l_pct, pal.accent), (r_lbl.as_str(), r_pct, pal.accent2)].into_iter().enumerate() {
                    let slot_i = if i == 0 { 1usize } else { 2usize };
                    let tr_s = wcfg.elem_transforms[slot_i];
                    let fs_s = elem_fs(tr_s);
                    let cx = x + w * (if i == 0 { 0.27 } else { 0.73 });
                    let cy = y + h * 0.46;
                    let box_r = D2D_RECT_F { left: cx - 50.0 * s, top: y + 8.0 * s, right: cx + 50.0 * s, bottom: y + h - 8.0 * s };
                    let g = begin_xf(rt, slot_i, tr_s, box_r, s, &mut boxes_slice);
                    if tr_s.visible {
                        if wcfg.show_icon {
                            draw_rotary_dial(rt, cx, cy, 30.0 * s, pct as f32 / 100.0, elem_col(tr_s, acc), &pal, s);
                        }
                        if let (Some(tf_l), Some(tf_v), Some(bm), Some(bf)) = (
                            make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[slot_i], pick_font(&wcfg.custom_font, "Bahnschrift")), 8.5 * fs_s * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[slot_i], pick_font(&wcfg.custom_font, "Consolas")), 10.0 * fs_s * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, pal.muted),
                            solid(rt, elem_col(tr_s, pal.fg)),
                        ) {
                            if wcfg.show_header {
                                draw_txt_shadow(rt, &lbl.to_uppercase(), &tf_l, D2D_RECT_F { left: cx - 56.0 * s, top: y + 7.0 * s, right: cx + 56.0 * s, bottom: y + 21.0 * s }, &bm, sh, s);
                            }
                            if wcfg.show_primary {
                                draw_txt_shadow(rt, &format!("{}%", pct), &tf_v, D2D_RECT_F { left: cx - 56.0 * s, top: y + h - 25.0 * s, right: cx + 56.0 * s, bottom: y + h - 9.0 * s }, &bf, sh, s);
                            }
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
            } else {
                draw_card(default_rad_px);
                let items = [(l_lbl.as_str(), l_pct, l_gk, pal.accent2), (r_lbl.as_str(), r_pct, r_gk, pal.accent)];
                for (i, (lbl, pct, gk, col)) in items.into_iter().enumerate() {
                    let slot_i = if i == 0 { 1usize } else { 2usize };
                    let tr_s = wcfg.elem_transforms[slot_i];
                    let fs_s = elem_fs(tr_s);
                    let f_s = pick_font(&wcfg.elem_fonts[slot_i], font);
                    let cx = x + w * (if i == 0 { 0.27 } else { 0.73 });
                    let cy = y + h * 0.41;
                    let r = 31.0 * s;
                    let box_r = D2D_RECT_F { left: cx - 44.0 * s, top: cy - r, right: cx + 44.0 * s, bottom: y + h - 10.0 * s };
                    let g = begin_xf(rt, slot_i, tr_s, box_r, s, &mut boxes_slice);
                    if tr_s.visible {
                        let th = if fam == FlagshipFamily::ModularBento { 6.0 * s } else { 3.5 * s };
                        if wcfg.show_footer {
                            draw_arc_gauge(rt, cx, cy, r, th, pct as f32 / 100.0, pal.track, elem_col(tr_s, if fam == FlagshipFamily::LiquidGlass && opts.custom_accent.is_none() { pal.fg } else { col }));
                        }
                        if wcfg.show_icon {
                            draw_hw_glyph(rt, cx, cy, 13.5 * s, gk, elem_col(tr_s, pal.fg), s);
                        }
                        if let (Some(tf_l), Some(tf_p), Some(bf), Some(bm)) = (
                            make_tf(dw, custom_fonts, f_s, 10.0 * fs_s * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            make_tf(dw, custom_fonts, f_s, 9.5 * fs_s * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, elem_col(tr_s, pal.fg)),
                            solid(rt, pal.muted),
                        ) {
                            if wcfg.show_header {
                                draw_txt_shadow(rt, lbl, &tf_l, D2D_RECT_F { left: cx - 64.0 * s, top: y + h - 41.0 * s, right: cx + 64.0 * s, bottom: y + h - 25.0 * s }, &bf, sh, s);
                            }
                            if wcfg.show_primary {
                                draw_txt_shadow(rt, &format!("{}%", pct), &tf_p, D2D_RECT_F { left: cx - 64.0 * s, top: y + h - 25.0 * s, right: cx + 64.0 * s, bottom: y + h - 10.0 * s }, &bm, sh, s);
                            }
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
            }
        }

        // --------------------------------------------------------------------
        // 365-DOT YEAR MATRIX
        // --------------------------------------------------------------------
        ExtWidgetId::YearMatrix => {
            draw_card(default_rad_px);
            let st = GetLocalTime();
            let (doy, total_days) = day_of_year_info(st.wYear as i32, st.wMonth as u32, st.wDay as u32);
            let pct = ((doy as f32 / total_days as f32) * 100.0).round() as u32;
            if wcfg.show_header {
                let rc = D2D_RECT_F { left: x + pad, top: y + 12.0 * s, right: x + w - pad, bottom: y + 30.0 * s };
                let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                if tr0.visible {
                    if let (Some(tf_l), Some(tf_r), Some(bf), Some(bm)) = (
                        make_tf(dw, custom_fonts, f0, 11.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        make_tf(dw, custom_fonts, f0, 10.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                        solid(rt, elem_col(tr0, pal.fg)),
                        solid(rt, elem_col(tr0, pal.muted)),
                    ) {
                        draw_txt_shadow(rt, &format!("{} YEAR", st.wYear), &tf_l, D2D_RECT_F { left: x + pad, top: y + 12.0 * s, right: x + w * 0.55, bottom: y + 30.0 * s }, &bf, sh, s);
                        draw_txt_shadow(rt, &format!("{}% · {}d left", pct, total_days.saturating_sub(doy)), &tf_r, D2D_RECT_F { left: x + w * 0.45, top: y + 12.0 * s, right: x + w - pad, bottom: y + 30.0 * s }, &bm, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            let cols = 25usize;
            let rows = 15usize;
            let gx0 = x + pad;
            let gy0 = y + 36.0 * s;
            let gw = w - pad * 2.0;
            let gh = h - 36.0 * s - pad;
            let grid_rc = D2D_RECT_F { left: gx0, top: gy0, right: gx0 + gw, bottom: gy0 + gh };
            let g1 = begin_xf(rt, 1, tr1, grid_rc, s, &mut boxes_slice);
            if tr1.visible {
                let sx = gw / cols as f32;
                let sy = gh / rows as f32;
                let dot_r = (sx.min(sy) * 0.30).max(1.4 * s);
                let pulse = if live { 1.0 + 0.22 * (t * 3.0).sin() } else { 1.0 };
                if let (Some(br_done), Some(br_rem), Some(br_now)) = (solid(rt, elem_col(tr1, pal.fg)), solid(rt, pal.track), solid(rt, elem_border(tr1, pal.accent))) {
                    for idx in 0..(total_days as usize).min(cols * rows) {
                        let c = idx % cols;
                        let r = idx / cols;
                        let cx = gx0 + (c as f32 + 0.5) * sx;
                        let cy = gy0 + (r as f32 + 0.5) * sy;
                        let d1 = (idx + 1) as u32;
                        if d1 == doy {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: dot_r * 1.45 * pulse, radiusY: dot_r * 1.45 * pulse }, &br_now);
                        } else if d1 < doy {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: dot_r, radiusY: dot_r }, &br_done);
                        } else {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: dot_r * 0.8, radiusY: dot_r * 0.8 }, &br_rem);
                        }
                    }
                }
            }
            end_elem_xf_slot(rt, g1);
        }

        // --------------------------------------------------------------------
        // ASTRONOMICAL LUNAR DIAL
        // --------------------------------------------------------------------
        ExtWidgetId::LunarDial => {
            let cx = x + w * 0.5;
            let cy = y + h * 0.46;
            let r = w.min(h) * 0.48;
            if fam == FlagshipFamily::ExpressiveTonal {
                if opts.show_plate {
                    draw_scalloped_flower(rt, cx, y + h * 0.5, r, 12, 0.06, pal.bg, pal.border, pal.shadow, s);
                }
            } else if fam == FlagshipFamily::LiquidGlass {
                draw_flagship_circle_opts(rt, cx, y + h * 0.5, r, &pal, opts, s);
            } else {
                draw_card(default_rad_px);
            }
            let st = GetLocalTime();
            let phase = lunar_phase_0_to_1(st.wYear as i32, st.wMonth as u32, st.wDay as u32);
            let illum = ((1.0 - (phase * TAU).cos()) * 0.5 * 100.0).round() as u32;
            let mr = 40.0 * s;
            if wcfg.show_primary {
                let rc = D2D_RECT_F { left: cx - mr, top: cy - mr, right: cx + mr, bottom: cy + mr };
                let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                if tr1.visible {
                    if let (Some(br_dark), Some(br_lit), Some(br_b)) = (solid(rt, pal.track), solid(rt, elem_col(tr1, pal.fg)), solid(rt, elem_border(tr1, pal.border))) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: mr, radiusY: mr }, &br_dark);
                        let lit_r = mr * (0.28 + 0.70 * (illum as f32 / 100.0));
                        let off_x = (phase - 0.5) * mr * 0.55;
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx + off_x, Y: cy }, radiusX: lit_r, radiusY: mr * 0.94 }, &br_lit);
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: mr, radiusY: mr }, &br_b, 1.1 * s, None);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_footer {
                let rc = D2D_RECT_F { left: x + 12.0 * s, top: y + h - 36.0 * s, right: x + w - 12.0 * s, bottom: y + h - 14.0 * s };
                let g = begin_xf(rt, 2, tr2, rc, s, &mut boxes_slice);
                if tr2.visible {
                    let p_name = crate::kinetic_widgets::lunar_phase_name(phase).to_uppercase();
                    if let (Some(tf), Some(br)) = (make_tf(dw, custom_fonts, f2, 9.2 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, elem_col(tr2, pal.muted))) {
                        draw_txt_shadow(rt, &p_name, &tf, rc, &br, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // --------------------------------------------------------------------
        // SEARCH CAPSULE
        // --------------------------------------------------------------------
        ExtWidgetId::SearchBar => {
            let def_rad_sb = if matches!(fam, FlagshipFamily::ExpressiveTonal | FlagshipFamily::LiquidGlass | FlagshipFamily::ModularBento) {
                lh * 0.49
            } else {
                12.0
            };
            draw_card(def_rad_sb);
            let cy = y + h * 0.5;
            if rt_state.search_focused {
                let rad_f = (if opts.corner_radius != opts.default_corner_radius { opts.corner_radius as f32 } else { def_rad_sb }) * s;
                if let Some(br_f) = solid(rt, pal.accent) {
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + 1.0 * s, top: y + 1.0 * s, right: x + w - 1.0 * s, bottom: y + h - 1.0 * s }, radiusX: rad_f, radiusY: rad_f },
                        &br_f,
                        1.6 * s,
                        None,
                    );
                }
            }
            let eng = search_engine_name(wcfg.mode_idx);
            let mut px_l = x + 18.0 * s;
            if wcfg.feats[0] && wcfg.show_icon {
                let rc = D2D_RECT_F { left: x + 10.0 * s, top: cy - 14.0 * s, right: x + 102.0 * s, bottom: cy + 14.0 * s };
                let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                if tr0.visible {
                    let pill_bg = if matches!(hovered, WidgetHitZone::ExtBtn(ExtWidgetId::SearchBar, 1)) {
                        pal.accent
                    } else {
                        pal.bg3
                    };
                    if let Some(br_p) = solid(rt, pill_bg) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc, radiusX: 12.0 * s, radiusY: 12.0 * s }, &br_p);
                    }
                    if let (Some(tf_e), Some(br_e)) = (
                        make_tf(dw, custom_fonts, f1, 9.8 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, if matches!(hovered, WidgetHitZone::ExtBtn(ExtWidgetId::SearchBar, 1)) { pal.accent_fg } else { elem_col(tr0, pal.fg) }),
                    ) {
                        draw_txt(rt, &format!("{} ▾", eng), &tf_e, rc, &br_e);
                    }
                    px_l = x + 112.0 * s;
                }
                end_elem_xf_slot(rt, g);
            } else if wcfg.show_icon {
                let rc = D2D_RECT_F { left: x + 12.0 * s, top: cy - 14.0 * s, right: x + 40.0 * s, bottom: cy + 14.0 * s };
                let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                if tr0.visible {
                    draw_hw_glyph(rt, x + 26.0 * s, cy, 10.0 * s, 5, elem_col(tr0, pal.fg), s);
                    px_l = x + 46.0 * s;
                }
                end_elem_xf_slot(rt, g);
            }
            let caret = if rt_state.search_focused && (!cfg.widgets_live_material || ((t * 2.0) as i32 % 2 == 0)) { "|" } else { "" };
            let is_empty = rt_state.search_query.is_empty();
            let prompt = if !is_empty {
                format!("{}{}", rt_state.search_query, caret)
            } else if rt_state.search_focused {
                format!("{}Type to search {}...", caret, eng)
            } else {
                format!("Search {}...", eng)
            };
            if wcfg.show_primary || !is_empty || rt_state.search_focused {
                let rc = D2D_RECT_F { left: px_l, top: y, right: x + w - 76.0 * s, bottom: y + h };
                let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                if tr1.visible || !is_empty || rt_state.search_focused {
                    let t_col = if is_empty && !rt_state.search_focused {
                        elem_col(tr1, pal.muted)
                    } else {
                        elem_col(tr1, pal.fg)
                    };
                    if let (Some(tf), Some(br)) = (
                        make_tf(dw, custom_fonts, f1, 12.0 * fs1 * s / PT_TO_PX, if is_empty { DWRITE_FONT_WEIGHT_MEDIUM } else { DWRITE_FONT_WEIGHT_SEMI_BOLD }, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, t_col),
                    ) {
                        draw_txt_shadow(rt, &prompt, &tf, rc, &br, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_footer && wcfg.feats[3] {
                let kb = D2D_RECT_F { left: x + w - 68.0 * s, top: cy - 11.0 * s, right: x + w - 14.0 * s, bottom: cy + 11.0 * s };
                let g = begin_xf(rt, 3, tr3, kb, s, &mut boxes_slice);
                if tr3.visible {
                    let go_act = !is_empty || matches!(hovered, WidgetHitZone::ExtBtn(ExtWidgetId::SearchBar, 2));
                    if let Some(br_b) = solid(rt, if go_act { pal.accent } else { elem_col(tr3, pal.bg3) }) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: kb, radiusX: 6.0 * s, radiusY: 6.0 * s }, &br_b);
                    }
                    if let (Some(tf), Some(br_f)) = (
                        make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[3], pick_font(&wcfg.custom_font, "Consolas")), 8.5 * fs3 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, if go_act { pal.accent_fg } else { pal.fg }),
                    ) {
                        draw_txt(rt, "GO", &tf, kb, &br_f);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        // --------------------------------------------------------------------
        // STICKY NOTES, GREETING, AUDIO SWITCHER, CLIPBOARD, PROCESSES, RECYCLE BIN
        // --------------------------------------------------------------------
        ExtWidgetId::Notes => {
            draw_card(default_rad_px);
            let done_cnt = cfg.notes_items.iter().filter(|(d, _)| *d).count();
            let total_cnt = cfg.notes_items.len();
            let is_btn_hov = |bi: u8| hovered == WidgetHitZone::ExtBtn(ExtWidgetId::Notes, bi);
            if wcfg.show_header {
                let rc = D2D_RECT_F { left: x + pad, top: y + 11.0 * s, right: x + w - pad, bottom: y + 29.0 * s };
                let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                if tr0.visible {
                    let hdr_r = if wcfg.feats[3] { x + w - 108.0 * s } else { x + w - pad };
                    if let (Some(tf_h), Some(bm)) = (make_tf(dw, custom_fonts, f0, 9.6 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr0, pal.muted))) {
                        let title_base = if cfg.notes_title.trim().is_empty() { "NOTES" } else { cfg.notes_title.trim() };
                        let title_s = if wcfg.feats[2] && wcfg.show_footer {
                            format!("{} ({}/{})", title_base.to_uppercase(), done_cnt, total_cnt)
                        } else {
                            title_base.to_uppercase()
                        };
                        draw_txt_shadow(rt, &title_s, &tf_h, D2D_RECT_F { right: hdr_r, ..rc }, &bm, sh, s);
                    }
                    if wcfg.feats[3] {
                        for (bi, r_b, lbl, act) in [
                            (4u8, D2D_RECT_F { left: x + (lw - 104.0) * s, top: y + 11.0 * s, right: x + (lw - 56.0) * s, bottom: y + 28.0 * s }, if rt_state.note_focused { "Save" } else { "+ Add" }, rt_state.note_focused),
                            (5u8, D2D_RECT_F { left: x + (lw - 52.0) * s, top: y + 11.0 * s, right: x + (lw - 12.0) * s, bottom: y + 28.0 * s }, "Clear", false),
                        ] {
                            let hov = is_btn_hov(bi);
                            let bg = if act || hov { pal.accent } else { pal.bg2 };
                            let fg = if act || hov { pal.accent_fg } else { pal.fg };
                            if let Some(bb) = solid(rt, bg) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r_b, radiusX: 6.0 * s, radiusY: 6.0 * s }, &bb);
                            }
                            if let (Some(tf_b), Some(bf)) = (make_tf(dw, custom_fonts, f0, 8.2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, fg)) {
                                draw_txt(rt, lbl, &tf_b, r_b, &bf);
                            }
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_primary {
                let top_off = if wcfg.show_header && tr0.visible { 36.0 * s } else { 14.0 * s };
                let rc = D2D_RECT_F { left: x + pad, top: y + top_off, right: x + w - pad, bottom: y + h - 10.0 * s };
                let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                if tr1.visible {
                    if let (Some(tf_b), Some(tf_c), Some(bf), Some(bm), Some(ba), Some(baf)) = (
                        make_tf_near(dw, custom_fonts, f1, 10.6 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING),
                        make_tf(dw, custom_fonts, f1, 8.5 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr1, pal.fg)),
                        solid(rt, pal.muted),
                        solid(rt, pal.accent),
                        solid(rt, pal.accent_fg),
                    ) {
                        let mut y_row = y + top_off;
                        let mut max_rows = 4usize;
                        if rt_state.note_focused && rt_state.editing_note_row.is_none() {
                            let irc = D2D_RECT_F { left: x + pad, top: y_row, right: x + w - pad, bottom: y_row + 24.0 * s };
                            if let Some(bg_i) = solid(rt, pal.bg2) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: irc, radiusX: 6.0 * s, radiusY: 6.0 * s }, &bg_i);
                            }
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: irc, radiusX: 6.0 * s, radiusY: 6.0 * s }, &ba, 1.2 * s, None);
                            let draft_disp = if rt_state.note_draft.is_empty() {
                                "Type note & press Enter...|".to_string()
                            } else {
                                format!("{}|", rt_state.note_draft)
                            };
                            draw_txt(rt, &draft_disp, &tf_b, D2D_RECT_F { left: irc.left + 7.0 * s, top: irc.top + 3.0 * s, right: irc.right - 6.0 * s, bottom: irc.bottom }, &bf);
                            y_row += 28.0 * s;
                            max_rows = 3;
                        }
                        let defaults = [(false, "Review design layouts"), (true, "Ship v2.2.7 release"), (false, "Sync desk setup")];
                        let count = if cfg.notes_items.is_empty() { defaults.len().min(max_rows) } else { cfg.notes_items.len().min(max_rows) };
                        for li in 0..count {
                            let is_edit = rt_state.note_focused && rt_state.editing_note_row == Some(li);
                            let (done, line_s): (bool, String) = if is_edit {
                                (false, format!("{}|", rt_state.note_draft))
                            } else if cfg.notes_items.is_empty() {
                                (defaults[li].0, defaults[li].1.to_string())
                            } else {
                                (cfg.notes_items[li].0, cfg.notes_items[li].1.clone())
                            };
                            let ly = y_row + li as f32 * 28.0 * s;
                            if ly + 22.0 * s > y + h - 6.0 * s {
                                break;
                            }
                            let hov_cb = is_btn_hov(li as u8);
                            let hov_ed = is_btn_hov(10 + li as u8);
                            let show_cb = wcfg.feats[0] && wcfg.mode_idx != 1;
                            let mut lx = x + pad;
                            if show_cb {
                                let cb = D2D_RECT_F { left: x + pad, top: ly + 3.0 * s, right: x + pad + 15.0 * s, bottom: ly + 18.0 * s };
                                let rad = if wcfg.mode_idx == 2 || wcfg.feats[4] { 7.5 * s } else { 4.0 * s };
                                if done {
                                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cb, radiusX: rad, radiusY: rad }, &ba);
                                    draw_txt(rt, "✓", &tf_c, cb, &baf);
                                } else {
                                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cb, radiusX: rad, radiusY: rad }, if hov_cb { &ba } else { &bm }, 1.2 * s, None);
                                    if wcfg.mode_idx == 3 {
                                        draw_txt(rt, &format!("{}", li + 1), &tf_c, cb, &ba);
                                    } else if wcfg.mode_idx == 2 || wcfg.feats[4] {
                                        draw_txt(rt, "!", &tf_c, cb, &ba);
                                    }
                                }
                                lx = x + pad + 22.0 * s;
                            }
                            let txt_r = x + w - pad - 18.0 * s;
                            draw_txt_shadow(rt, line_s.trim(), &tf_b, D2D_RECT_F { left: lx, top: ly + 2.0 * s, right: txt_r, bottom: ly + 24.0 * s }, if is_edit { &ba } else if done { &bm } else { &bf }, sh, s);
                            if done && wcfg.feats[1] {
                                let mid_y = ly + 10.5 * s;
                                let sr = (lx + line_s.trim().len() as f32 * 4.8 * s).min(txt_r);
                                rt.FillRectangle(&D2D_RECT_F { left: lx, top: mid_y, right: sr, bottom: mid_y + 1.0 * s }, &bm);
                            }
                            if let Some(tf_e) = make_tf(dw, custom_fonts, "Segoe UI Symbol", 9.6 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER) {
                                draw_txt(rt, "✎", &tf_e, D2D_RECT_F { left: txt_r, top: ly + 1.0 * s, right: x + w - pad + 2.0 * s, bottom: ly + 21.0 * s }, if hov_ed { &ba } else { &bm });
                            }
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        ExtWidgetId::Greeting => {
            draw_card(default_rad_px);
            let st = GetLocalTime();
            let (q, _author) = quote_for_category(wcfg.mode_idx, st.wDay as usize + st.wMonth as usize * 31);
            let greet = crate::i18n::tr_greeting(st.wHour);
            let g_aln = match wcfg.align {
                ClockAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                ClockAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                ClockAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            if wcfg.show_header {
                let rc = D2D_RECT_F { left: x + pad, top: y + 12.0 * s, right: x + w - pad, bottom: y + 40.0 * s };
                let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                if tr0.visible {
                    if let (Some(tf_g), Some(bf)) = (make_tf(dw, custom_fonts, f0, 16.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, g_aln), solid(rt, elem_col(tr0, pal.fg))) {
                        draw_txt_shadow(rt, greet, &tf_g, rc, &bf, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_primary {
                let q_top = if wcfg.show_header && tr0.visible { y + 40.0 * s } else { y + 14.0 * s };
                let rc = D2D_RECT_F { left: x + pad, top: q_top, right: x + w - pad, bottom: y + h - 10.0 * s };
                let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                if tr1.visible {
                    if let (Some(tf_q), Some(bm)) = (make_tf_wrap(dw, custom_fonts, f1, 10.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_NORMAL, g_aln), solid(rt, elem_col(tr1, pal.muted))) {
                        draw_txt_shadow(rt, q, &tf_q, rc, &bm, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        ExtWidgetId::AudioSwitcher => {
            draw_card(default_rad_px);
            let outs_cnt = cc_snap.audio_outputs.len().max(2);
            let layout = audio_switcher_layout(wcfg, outs_cnt);
            let dev_name = cc_snap
                .audio_outputs
                .iter()
                .find(|d| d.is_default)
                .map(|d| d.name.as_str())
                .unwrap_or("Studio Speakers");
            let vol = if cc_snap.vol_pct > 0 || rt_state.audio_vol_preview == 0 {
                cc_snap.vol_pct
            } else {
                rt_state.audio_vol_preview
            };
            if wcfg.show_header {
                let rc = D2D_RECT_F { left: x + pad, top: y + 10.0 * s, right: x + w - pad, bottom: y + 32.0 * s };
                let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                if tr0.visible {
                    if let (Some(tf_t), Some(tf_v), Some(bf), Some(ba)) = (
                        make_tf(dw, custom_fonts, f0, 12.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        make_tf(dw, custom_fonts, f0, 12.0 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                        solid(rt, elem_col(tr0, pal.fg)),
                        solid(rt, pal.accent),
                    ) {
                        draw_txt_shadow(rt, dev_name, &tf_t, D2D_RECT_F { left: x + pad, top: y + 10.0 * s, right: x + w - 72.0 * s, bottom: y + 32.0 * s }, &bf, sh, s);
                        draw_txt_shadow(rt, &format!("{}%", vol), &tf_v, D2D_RECT_F { left: x + w - 70.0 * s, top: y + 10.0 * s, right: x + w - pad, bottom: y + 32.0 * s }, &ba, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_primary {
                if let Some((sx0, sy0, sx1, sy1)) = layout.slider_track {
                    let bar = D2D_RECT_F { left: x + sx0 * s, top: y + (sy0 - 2.0) * s, right: x + sx1 * s, bottom: y + (sy1 + 2.0) * s };
                    let g = begin_xf(rt, 1, tr1, bar, s, &mut boxes_slice);
                    if tr1.visible {
                        if fam == FlagshipFamily::ChronoLcd {
                            let mut pb = pal;
                            pb.fg = elem_col(tr1, pal.fg);
                            draw_lcd_bar(rt, bar, 18, vol as f32 / 100.0, &pb, s);
                        } else if let (Some(bt), Some(bf)) = (solid(rt, pal.track), solid(rt, elem_col(tr1, pal.accent))) {
                            let rad = (bar.bottom - bar.top) * 0.5;
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar, radiusX: rad, radiusY: rad }, &bt);
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { right: bar.left + ((bar.right - bar.left) * vol as f32 / 100.0).max(rad * 2.0), ..bar }, radiusX: rad, radiusY: rad }, &bf);
                        }
                    }
                    end_elem_xf_slot(rt, g);
                }
            }
            if wcfg.show_footer {
                let dev_rc = D2D_RECT_F { left: x + pad, top: y + h - 42.0 * s, right: x + w - pad, bottom: y + h - 12.0 * s };
                let g = begin_xf(rt, 2, tr2, dev_rc, s, &mut boxes_slice);
                if tr2.visible {
                    for (opt_r, lbl, active) in [
                        (layout.dev_btn_0, "Speakers", rt_state.active_audio_out == 0),
                        (layout.dev_btn_1, "Headphones", rt_state.active_audio_out == 1),
                    ] {
                        if let Some((bx0, by0, bx1, by1)) = opt_r {
                            let br = D2D_RECT_F { left: x + bx0 * s, top: y + by0 * s, right: x + bx1 * s, bottom: y + by1 * s };
                            if let Some(bg_b) = solid(rt, if active { elem_col(tr2, pal.accent) } else { pal.bg3 }) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: 7.0 * s, radiusY: 7.0 * s }, &bg_b);
                            }
                            if let (Some(tf), Some(bf)) = (make_tf(dw, custom_fonts, f2, 9.0 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if active { pal.accent_fg } else { pal.fg })) {
                                draw_txt(rt, lbl, &tf, br, &bf);
                            }
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        ExtWidgetId::Clipboard => {
            draw_card(default_rad_px);
            let is_btn_hov = |bi: u8| hovered == WidgetHitZone::ExtBtn(ExtWidgetId::Clipboard, bi);
            let copied_idx = rt_state.clip_copied_flash.map(|(i, _)| i);
            if wcfg.show_header {
                let rc = D2D_RECT_F { left: x + pad, top: y + 11.0 * s, right: x + w - pad, bottom: y + 29.0 * s };
                let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                if tr0.visible {
                    let hdr_r = if wcfg.feats[3] { x + w - 62.0 * s } else { x + w - pad };
                    if let (Some(tf_h), Some(bm)) = (make_tf(dw, custom_fonts, f0, 9.5 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr0, pal.muted))) {
                        draw_txt_shadow(rt, "CLIPBOARD", &tf_h, D2D_RECT_F { right: hdr_r, ..rc }, &bm, sh, s);
                    }
                    if wcfg.feats[3] {
                        let cb = D2D_RECT_F { left: x + (lw - 56.0) * s, top: y + 11.0 * s, right: x + (lw - 12.0) * s, bottom: y + 27.0 * s };
                        let hov = is_btn_hov(4);
                        if let Some(bb) = solid(rt, if hov { pal.accent } else { pal.bg2 }) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cb, radiusX: 6.0 * s, radiusY: 6.0 * s }, &bb);
                        }
                        if let (Some(tf_b), Some(bf)) = (make_tf(dw, custom_fonts, f0, 8.2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if hov { pal.accent_fg } else { pal.fg })) {
                            draw_txt(rt, "Clear", &tf_b, cb, &bf);
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_primary {
                let rc = D2D_RECT_F { left: x + pad, top: y + 34.0 * s, right: x + w - pad, bottom: y + h - 10.0 * s };
                let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                if tr1.visible {
                    if let (Some(tf_i), Some(bf), Some(bm), Some(bg_ok), Some(bf_ok)) = (
                        make_tf(dw, custom_fonts, f1, 10.2 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr1, pal.fg)),
                        solid(rt, pal.muted),
                        solid(rt, D2D1_COLOR_F { r: 0.13, g: 0.77, b: 0.37, a: 0.92 }),
                        solid(rt, D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.99 }),
                    ) {
                        if rt_state.clip_items.is_empty() {
                            draw_txt_shadow(rt, "Copy any text (Ctrl+C)", &tf_i, D2D_RECT_F { left: x + pad, top: y + 40.0 * s, right: x + w - pad, bottom: y + 66.0 * s }, &bm, sh, s);
                        } else {
                            for (i, (snippet, char_cnt)) in rt_state.clip_items.iter().take(3).enumerate() {
                                let row_r = D2D_RECT_F { left: x + pad, top: y + 34.0 * s + i as f32 * 30.0 * s, right: x + w - pad, bottom: y + 58.0 * s + i as f32 * 30.0 * s };
                                let flashed = copied_idx == Some(i);
                                let hov = is_btn_hov(i as u8);
                                if flashed {
                                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: row_r, radiusX: 8.0 * s, radiusY: 8.0 * s }, &bg_ok);
                                } else if opts.show_plate && !pal.theme.is_borderless() {
                                    if let Some(bg_r) = solid(rt, pal.bg2) {
                                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: row_r, radiusX: 8.0 * s, radiusY: 8.0 * s }, &bg_r);
                                    }
                                    if hov {
                                        if let Some(ba) = solid(rt, pal.accent) {
                                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: row_r, radiusX: 8.0 * s, radiusY: 8.0 * s }, &ba, 1.1 * s, None);
                                        }
                                    }
                                }
                                let disp_snip = if wcfg.feats[4] && snippet.len() >= 20 && !snippet.contains(' ') {
                                    "••••••••••••••••".to_string()
                                } else {
                                    snippet.clone()
                                };
                                let shown = if flashed {
                                    "✓ Copied to clipboard!".to_string()
                                } else if wcfg.feats[2] && wcfg.show_footer {
                                    format!("{} ({}c)", disp_snip, char_cnt)
                                } else {
                                    disp_snip
                                };
                                draw_txt_shadow(rt, &shown, &tf_i, D2D_RECT_F { left: row_r.left + 8.0 * s, right: row_r.right - 8.0 * s, ..row_r }, if flashed { &bf_ok } else { &bf }, sh, s);
                            }
                        }
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }

        ExtWidgetId::Processes => {
            draw_card(default_rad_px);
            if wcfg.show_header {
                let rc = D2D_RECT_F { left: x + pad, top: y + 12.0 * s, right: x + w - pad, bottom: y + 28.0 * s };
                let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                if tr0.visible {
                    if let (Some(tf_h), Some(bm)) = (make_tf(dw, custom_fonts, f0, 9.5 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr0, pal.muted))) {
                        draw_txt_shadow(rt, "TOP PROCESSES", &tf_h, rc, &bm, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_primary {
                let fallback = [("Code.exe", 420.0f32), ("msedge.exe", 318.0), ("AutumnDeck.exe", 28.0), ("Discord.exe", 192.0)];
                let rc_n = D2D_RECT_F { left: x + pad, top: y + 34.0 * s, right: x + w - 76.0 * s, bottom: y + h - 12.0 * s };
                let g1 = begin_xf(rt, 1, tr1, rc_n, s, &mut boxes_slice);
                if tr1.visible {
                    if let (Some(tf_i), Some(bf)) = (make_tf(dw, custom_fonts, f1, 10.5 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr1, pal.fg))) {
                        for i in 0..4 {
                            let (name, _) = rt_state.top_procs.get(i).map(|p| (p.name.as_str(), p.mem_mb)).unwrap_or(fallback[i]);
                            let ry = y + 34.0 * s + i as f32 * 27.0 * s;
                            draw_txt_shadow(rt, name, &tf_i, D2D_RECT_F { left: x + pad, top: ry, right: x + w - 76.0 * s, bottom: ry + 22.0 * s }, &bf, sh, s);
                        }
                    }
                }
                end_elem_xf_slot(rt, g1);
                let rc_m = D2D_RECT_F { left: x + w - 74.0 * s, top: y + 34.0 * s, right: x + w - pad, bottom: y + h - 12.0 * s };
                let g2 = begin_xf(rt, 2, tr2, rc_m, s, &mut boxes_slice);
                if tr2.visible {
                    if let (Some(tf_v), Some(bm), Some(ba)) = (
                        make_tf(dw, custom_fonts, pick_font(&wcfg.elem_fonts[2], pick_font(&wcfg.custom_font, "Consolas")), 10.0 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                        solid(rt, elem_col(tr2, pal.muted)),
                        solid(rt, elem_col(tr2, pal.accent)),
                    ) {
                        for i in 0..4 {
                            let (_, mb) = rt_state.top_procs.get(i).map(|p| (p.name.as_str(), p.mem_mb)).unwrap_or(fallback[i]);
                            let ry = y + 34.0 * s + i as f32 * 27.0 * s;
                            draw_txt_shadow(rt, &format!("{:.0} MB", mb), &tf_v, D2D_RECT_F { left: x + w - 74.0 * s, top: ry, right: x + w - pad, bottom: ry + 22.0 * s }, if i == 0 { &ba } else { &bm }, sh, s);
                        }
                    }
                }
                end_elem_xf_slot(rt, g2);
            }
        }

        ExtWidgetId::RecycleBin => {
            draw_card(default_rad_px);
            let items = rt_state.bin_items;
            let mb = rt_state.bin_bytes as f64 / (1024.0 * 1024.0);
            if wcfg.show_header {
                let rc = D2D_RECT_F { left: x + pad, top: y + 12.0 * s, right: x + w - pad, bottom: y + 28.0 * s };
                let g = begin_xf(rt, 0, tr0, rc, s, &mut boxes_slice);
                if tr0.visible {
                    if let (Some(tf_h), Some(bm)) = (make_tf(dw, custom_fonts, f0, 9.5 * fs0 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr0, pal.muted))) {
                        draw_txt_shadow(rt, "RECYCLE BIN", &tf_h, rc, &bm, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_primary {
                let rc = D2D_RECT_F { left: x + pad, top: y + 32.0 * s, right: x + w - pad, bottom: y + 66.0 * s };
                let g = begin_xf(rt, 1, tr1, rc, s, &mut boxes_slice);
                if tr1.visible {
                    if let (Some(tf_v), Some(bf)) = (make_tf(dw, custom_fonts, f1, 24.0 * fs1 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr1, pal.fg))) {
                        draw_txt_shadow(rt, &format!("{} items", items), &tf_v, rc, &bf, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
            if wcfg.show_footer {
                let rc = D2D_RECT_F { left: x + pad, top: y + 68.0 * s, right: x + w - pad, bottom: y + h - 12.0 * s };
                let g = begin_xf(rt, 2, tr2, rc, s, &mut boxes_slice);
                if tr2.visible {
                    if let (Some(tf_s), Some(bm)) = (make_tf(dw, custom_fonts, f2, 10.0 * fs2 * s / PT_TO_PX, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, elem_col(tr2, pal.muted))) {
                        draw_txt_shadow(rt, &format!("{:.1} MB • Click to open", mb), &tf_s, rc, &bm, sh, s);
                    }
                }
                end_elem_xf_slot(rt, g);
            }
        }
    }

    end_elem_xf_slot(rt, prev);
}

#[cfg(test)]
mod match_wallpaper_tests {
    use super::*;
    use crate::dot_matrix_widgets::{DotMatrixFinish, DotPalette};
    use crate::horology_pbr::HorologyTheme;
    use crate::horology_widgets::resolve_ext_horology_palette;
    use crate::kinetic_widgets::{
        draw_ext_kinetic_widget, draw_kinetic_cc, draw_kinetic_clock, KineticCcVariant,
        KineticClockVariant, KineticExtVariant,
    };
    use crate::system_media::CcSnapshot;
    use crate::widgets_extra::{ExtRuntimeState, ExtWidgetConfig, ExtWidgetId};

    fn write_test_emerald_bmp() -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "autumndeck_wp_match_test_{}.bmp",
            std::process::id()
        ));
        let w: u32 = 32;
        let h: u32 = 32;
        let row_bytes = w * 3;
        let pix_bytes = row_bytes * h;
        let file_size = 54 + pix_bytes;
        let mut buf = Vec::with_capacity(file_size as usize);
        buf.extend_from_slice(b"BM");
        buf.extend_from_slice(&file_size.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&54u32.to_le_bytes());
        buf.extend_from_slice(&40u32.to_le_bytes());
        buf.extend_from_slice(&(w as i32).to_le_bytes());
        buf.extend_from_slice(&(h as i32).to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&24u16.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&pix_bytes.to_le_bytes());
        buf.extend_from_slice(&2835u32.to_le_bytes());
        buf.extend_from_slice(&2835u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        for y in 0..h {
            for x in 0..w {
                // Vivid emerald / cyan gradient wallpaper (completely distinct from every static preset!)
                let b: u8 = if x < w / 2 { 145 } else { 235 };
                let g: u8 = if y < h / 2 { 228 } else { 196 };
                let r: u8 = 16;
                buf.extend_from_slice(&[b, g, r]);
            }
        }
        std::fs::write(&path, &buf).expect("write test bmp");
        path
    }

    fn d2d_col_diff(a: D2D1_COLOR_F, b: D2D1_COLOR_F) -> f32 {
        (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs() + (a.a - b.a).abs()
    }

    #[test]
    fn match_wallpaper_harmonizes_all_flagship_dot_matrix_kinetic_and_horology_widgets() {
        let bmp_path = write_test_emerald_bmp();
        let mut cfg = AppConfig::default();
        cfg.wallpaper_enabled = true;
        cfg.wallpaper_path = bmp_path.to_string_lossy().into_owned();
        let wp_pal = resolve_palette_for(&cfg, true);

        // 1. ALL 18 Flagship themes (excluding the 3 inherently wallpaper-driven themes which already use wp_pal)
        //    must measurably harmonize their palette when match_wp == true vs false!
        for ft in FlagshipTheme::ALL {
            let p_off = FlagshipPalette::resolve(ft, &cfg, false, None);
            let p_on = FlagshipPalette::resolve(ft, &cfg, true, None);
            if matches!(
                ft,
                FlagshipTheme::ExpressiveWallpaper
                    | FlagshipTheme::GlassWallpaperTint
                    | FlagshipTheme::BentoAdaptiveSlate
            ) {
                // Wallpaper-native themes always reflect the emerald wallpaper (high green/cyan channel)
                assert!(
                    p_on.accent.g > 0.35 || p_on.bg.g > 0.35,
                    "{:?} must reflect emerald wallpaper accent/surface",
                    ft
                );
            } else {
                let delta = d2d_col_diff(p_off.bg, p_on.bg)
                    + d2d_col_diff(p_off.bg2, p_on.bg2)
                    + d2d_col_diff(p_off.accent, p_on.accent)
                    + d2d_col_diff(p_off.border, p_on.border);
                assert!(
                    delta > 0.30,
                    "{:?} failed to respond to match_wallpaper (total delta {:.4})",
                    ft,
                    delta
                );
            }
        }

        // 2. ALL 3 Dot Matrix finishes must visibly tint surface, border, pill_bg, and accent
        for fin in [
            DotMatrixFinish::Obsidian,
            DotMatrixFinish::Chalk,
            DotMatrixFinish::FrostedGlass,
        ] {
            let d_off = DotPalette::resolve_with_wp(fin, None, None, None, None, None, Some(120));
            let d_on = DotPalette::resolve_with_wp(
                fin,
                Some(&wp_pal),
                Some(crate::theme::rgb_to_u32(wp_pal.accent)),
                None,
                None,
                None,
                Some(120),
            );
            assert!(
                d2d_col_diff(d_off.surface, d_on.surface) > 0.05,
                "{:?}: surface did not shift for match_wallpaper",
                fin
            );
            assert!(
                d2d_col_diff(d_off.border, d_on.border) > 0.15,
                "{:?}: border did not shift for match_wallpaper",
                fin
            );
            assert!(
                d2d_col_diff(d_off.accent, d_on.accent) > 0.30,
                "{:?}: accent did not shift for match_wallpaper",
                fin
            );
        }

        // 3. Horology widgets harmonize dial, lume, AND bezel when match_wallpaper == true
        let mut h_off_cfg = ExtWidgetConfig::default_for(ExtWidgetId::Weather);
        h_off_cfg.match_wallpaper = false;
        let mut h_on_cfg = h_off_cfg.clone();
        h_on_cfg.match_wallpaper = true;
        let hp_off = resolve_ext_horology_palette(&cfg, &h_off_cfg, HorologyTheme::RoyalOakSteel);
        let hp_on = resolve_ext_horology_palette(&cfg, &h_on_cfg, HorologyTheme::RoyalOakSteel);
        assert_ne!(hp_off.lume_rgb, hp_on.lume_rgb);
        assert_ne!(hp_off.dial_rgb, hp_on.dial_rgb);
        assert_ne!(hp_off.bezel_rgb, hp_on.bezel_rgb);

        // 4. Kinetic Hardware widgets visibly change rendered pixels on real D2D DIB surfaces
        unsafe {
            use windows::Win32::Graphics::Direct2D::{
                D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            };
            use windows::Win32::Graphics::Direct2D::Common::{
                D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
            };
            use windows::Win32::Graphics::DirectWrite::{
                DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
            };
            use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
            use windows::Win32::Graphics::Gdi::{
                CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
                BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
            };
            use windows::Win32::Foundation::RECT;

            let d2d: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("d2d");
            let dw: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("dw");
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt: ID2D1DCRenderTarget = d2d.CreateDCRenderTarget(&props).expect("dc_rt");

            let render_dib = |draw: &dyn Fn(&ID2D1RenderTarget)| -> Vec<u8> {
                let (rw, rh) = (420i32, 320i32);
                let mem_dc = CreateCompatibleDC(None);
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: rw,
                        biHeight: -rh,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
                let hbm = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                    .expect("dib");
                let old = SelectObject(mem_dc, hbm.into());
                let rc = RECT { left: 0, top: 0, right: rw, bottom: rh };
                rt.BindDC(mem_dc, &rc).expect("bind");
                rt.BeginDraw();
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
                let base_rt: ID2D1RenderTarget = windows::core::Interface::cast(&rt).unwrap();
                draw(&base_rt);
                rt.EndDraw(None, None).expect("end");
                let slice = std::slice::from_raw_parts(bits as *const u8, (rw * rh * 4) as usize);
                let out = slice.to_vec();
                SelectObject(mem_dc, old);
                let _ = DeleteObject(hbm.into());
                let _ = DeleteDC(mem_dc);
                out
            };

            let diff_pct = |a: &[u8], b: &[u8]| -> f32 {
                let mut changed = 0usize;
                let mut opaque = 0usize;
                for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
                    if pa[3] > 20 || pb[3] > 20 {
                        opaque += 1;
                        let d = (pa[0] as i32 - pb[0] as i32).abs()
                            + (pa[1] as i32 - pb[1] as i32).abs()
                            + (pa[2] as i32 - pb[2] as i32).abs();
                        if d >= 18 {
                            changed += 1;
                        }
                    }
                }
                if opaque == 0 { 0.0 } else { changed as f32 / opaque as f32 }
            };

            let mut c_off = cfg.clone();
            c_off.dt_match_wallpaper = false;
            c_off.cc_match_wallpaper = false;
            c_off.ext_widgets[ExtWidgetId::Weather.idx()].match_wallpaper = false;
            let mut c_on = cfg.clone();
            c_on.dt_match_wallpaper = true;
            c_on.cc_match_wallpaper = true;
            c_on.ext_widgets[ExtWidgetId::Weather.idx()].match_wallpaper = true;

            let clk_a = render_dib(&|r| {
                draw_kinetic_clock(r, &dw, None, 10.0, 10.0, 1.0, &c_off, KineticClockVariant::SplitFlap, None, None);
            });
            let clk_b = render_dib(&|r| {
                draw_kinetic_clock(r, &dw, None, 10.0, 10.0, 1.0, &c_on, KineticClockVariant::SplitFlap, None, None);
            });
            let clk_pct = diff_pct(&clk_a, &clk_b);
            assert!(
                clk_pct > 0.20,
                "Kinetic SplitFlap clock must visibly shift pixels with match_wallpaper (got {:.1}%)",
                clk_pct * 100.0
            );

            let cc_snap = CcSnapshot::default();
            let cc_a = render_dib(&|r| {
                draw_kinetic_cc(r, &dw, None, 10.0, 10.0, 1.0, &c_off, KineticCcVariant::BentoCockpit, &cc_snap, 0.0, WidgetHitZone::None, None, None, None, None);
            });
            let cc_b = render_dib(&|r| {
                draw_kinetic_cc(r, &dw, None, 10.0, 10.0, 1.0, &c_on, KineticCcVariant::BentoCockpit, &cc_snap, 0.0, WidgetHitZone::None, None, None, None, None);
            });
            let cc_pct = diff_pct(&cc_a, &cc_b);
            assert!(
                cc_pct > 0.35,
                "Kinetic BentoCockpit CC must visibly shift pixels with match_wallpaper (got {:.1}%)",
                cc_pct * 100.0
            );

            let rt_state = ExtRuntimeState::new_studio_preview();
            let wx_a = render_dib(&|r| {
                draw_ext_kinetic_widget(r, &dw, None, 10.0, 10.0, 1.0, ExtWidgetId::Weather, &c_off, KineticExtVariant::LivingWorld, &rt_state, &cc_snap, WidgetHitZone::None, None, None);
            });
            let wx_b = render_dib(&|r| {
                draw_ext_kinetic_widget(r, &dw, None, 10.0, 10.0, 1.0, ExtWidgetId::Weather, &c_on, KineticExtVariant::LivingWorld, &rt_state, &cc_snap, WidgetHitZone::None, None, None);
            });
            let wx_pct = diff_pct(&wx_a, &wx_b);
            assert!(
                wx_pct > 0.25,
                "Kinetic Weather must visibly shift pixels with match_wallpaper (got {:.1}%)",
                wx_pct * 100.0
            );
        }

        let _ = std::fs::remove_file(&bmp_path);
    }
}
