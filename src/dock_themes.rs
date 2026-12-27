use std::cell::RefCell;
use std::f32::consts::{FRAC_PI_2, PI};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1BitmapBrush, ID2D1DCRenderTarget, ID2D1Factory, ID2D1Geometry, ID2D1Layer,
    ID2D1LinearGradientBrush, ID2D1PathGeometry, ID2D1RadialGradientBrush, ID2D1RenderTarget,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_BRUSH_PROPERTIES,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_CAP_STYLE_ROUND, D2D1_COMBINE_MODE_EXCLUDE,
    D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{
    AppConfig, DockClockEngine, DockDividerStyle, DockSlotCardStyle, HudWingMode, MacDockEdge,
    TaskbarTheme,
};
pub use crate::config::{
    DockArtLayer, DockIndicatorStyle, DockLayoutKind, DockShelfShape,
};
use crate::theme::ThemePalette;

pub unsafe fn draw_d2d_text(
    rt: &ID2D1DCRenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rect: &D2D_RECT_F,
    br: &ID2D1SolidColorBrush,
) {
    let mut stack = [0u16; 96];
    let mut n = 0usize;
    let mut overflow: Option<Vec<u16>> = None;
    for cu in text.encode_utf16() {
        if let Some(ref mut v) = overflow {
            v.push(cu);
        } else if n < stack.len() {
            stack[n] = cu;
            n += 1;
        } else {
            let mut v = Vec::with_capacity(128);
            v.extend_from_slice(&stack[..n]);
            v.push(cu);
            overflow = Some(v);
        }
    }
    let slice = match overflow {
        Some(ref v) => v.as_slice(),
        None => &stack[..n],
    };
    rt.DrawText(
        slice,
        tf,
        rect,
        br,
        windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TaskbarWidgetId {
    ShelfFrame,
    AppDock,
    HudWing,
    SystemTray,
    Clock,
    Utilities,
}

#[derive(Clone, Copy)]
pub struct DockVisualSpec {
    pub layout: DockLayoutKind,
    pub shape: DockShelfShape,
    pub indicator: DockIndicatorStyle,
    pub art: DockArtLayer,
    pub bg_top: (u8, u8, u8),
    pub bg_mid: (u8, u8, u8),
    pub bg_bot: (u8, u8, u8),
    pub bg_alpha_bias: f32,
    pub rim_outer: (u8, u8, u8, f32),
    pub rim_inner: (u8, u8, u8, f32),
    pub divider: (u8, u8, u8, f32),
    pub dot_active: (u8, u8, u8),
    pub dot_idle: (u8, u8, u8),
    pub dot_glow: (u8, u8, u8),
    pub tip_bg: (u8, u8, u8, f32),
    pub tip_border: (u8, u8, u8, f32),
    pub tip_fg: (u8, u8, u8, f32),
    pub ambient_animated: bool,
    pub light_mode_paper: bool,
    pub mechanical_lift: bool,
}

#[inline]
pub fn unpack_rgb(rgb: u32) -> (u8, u8, u8) {
    (
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
    )
}

pub fn resolve_shelf_spec(cfg: &AppConfig) -> DockVisualSpec {
    let base_theme = cfg.w_shelf.theme_override.unwrap_or(cfg.tb_theme);
    let mut s = dock_spec(base_theme);
    if let Some(lo) = cfg.w_shelf.layout_override {
        s.layout = lo;
    } else if cfg.w_shelf.theme_override.is_none() && cfg.tb_theme.supports_super_dock() {
        match cfg.pill_mode {
            crate::config::PillMode::UnifiedPill => s.layout = DockLayoutKind::FishEyeShelf,
            crate::config::PillMode::SplitPills => s.layout = DockLayoutKind::MultiIslandBar,
            crate::config::PillMode::FullBar => s.layout = DockLayoutKind::FullEdgeTaskbar,
            crate::config::PillMode::NativeDefault => {}
        }
    }
    if let Some(sh) = cfg.w_shelf.shape_override {
        s.shape = sh;
    }
    // 3-Part horizontal alignment uses 3 floating pills (MultiIslandBar) on floating dock themes,
    // while keeping Full-Edge Taskbar intact when a full-width bar layout is selected.
    if cfg.mac_dock_three_part
        && !matches!(
            cfg.mac_dock_edge,
            crate::config::MacDockEdge::Left | crate::config::MacDockEdge::Right
        )
        && s.layout != DockLayoutKind::FullEdgeTaskbar
    {
        s.layout = DockLayoutKind::MultiIslandBar;
        if s.shape == DockShelfShape::FloatingZero {
            s.shape = DockShelfShape::Pill;
        }
    }
    if let Some(art) = cfg.w_shelf.art_override {
        s.art = art;
    }
    // Note: `w_shelf.glass_alpha_pct` (Dock Shelf / Card Opacity) is applied cleanly in a single
    // non-compounding pass inside `draw_dock_shelf_and_art_with_ripple` & DWM backdrop selection.
    let rim_k = (cfg.w_shelf.rim_alpha_pct as f32 / 100.0).clamp(0.0, 1.0);
    s.rim_outer.3 = (s.rim_outer.3 * rim_k).clamp(0.0, 1.0);
    s.rim_inner.3 = (s.rim_inner.3 * rim_k).clamp(0.0, 1.0);
    s
}

pub fn resolve_widget_spec(cfg: &AppConfig, widget: TaskbarWidgetId) -> (TaskbarTheme, DockVisualSpec) {
    let shelf = resolve_shelf_spec(cfg);
    match widget {
        TaskbarWidgetId::ShelfFrame => {
            let t = cfg.w_shelf.theme_override.unwrap_or(cfg.tb_theme);
            (t, shelf)
        }
        TaskbarWidgetId::AppDock => {
            let t = cfg.w_apps.theme_override.unwrap_or(cfg.tb_theme);
            let mut s = dock_spec(t);
            s.layout = shelf.layout;
            if let Some(ind) = cfg.w_apps.indicator_override {
                s.indicator = ind;
            }
            if let Some(rgb) = cfg.w_apps.custom_glow_rgb {
                let c = unpack_rgb(rgb);
                s.dot_active = c;
                s.dot_glow = c;
            }
            (t, s)
        }
        TaskbarWidgetId::HudWing => {
            let t = cfg.w_hud.theme_override.unwrap_or(cfg.tb_theme);
            let s = dock_spec(t);
            (t, s)
        }
        TaskbarWidgetId::SystemTray => {
            let t = cfg.w_tray.theme_override.unwrap_or(cfg.tb_theme);
            let mut s = dock_spec(t);
            if let Some(rgb) = cfg.w_tray.custom_accent_rgb {
                let c = unpack_rgb(rgb);
                s.dot_active = c;
                s.dot_glow = c;
            }
            (t, s)
        }
        TaskbarWidgetId::Clock => {
            let t = cfg.w_clock.theme_override.unwrap_or(cfg.tb_theme);
            let mut s = dock_spec(t);
            if let Some(rgb) = cfg.w_clock.custom_accent_rgb {
                let c = unpack_rgb(rgb);
                s.dot_active = c;
                s.dot_glow = c;
            }
            (t, s)
        }
        TaskbarWidgetId::Utilities => {
            let t = cfg.w_util.theme_override.unwrap_or(cfg.tb_theme);
            let mut s = dock_spec(t);
            s.layout = shelf.layout;
            (t, s)
        }
    }
}

fn is_art_ambient_live(art: DockArtLayer) -> bool {
    matches!(
        art,
        DockArtLayer::CyberHud
            | DockArtLayer::AquaReflect
            | DockArtLayer::AuroraSilk
            | DockArtLayer::LiquidChrome
            | DockArtLayer::SakuraPetals
            | DockArtLayer::PhosphorCrt
            | DockArtLayer::ObsidianMagma
            | DockArtLayer::StarfieldWarp
            | DockArtLayer::CrystalWater
            | DockArtLayer::RainWindowGlass
            | DockArtLayer::OceanTideFoam
            | DockArtLayer::ZenCalmMist
            | DockArtLayer::TranquilKoiPond
            | DockArtLayer::ForestSunbeams
            | DockArtLayer::GlacierCrystalIce
            | DockArtLayer::AbyssalTrench
            | DockArtLayer::GoldenHourHorizon
            | DockArtLayer::TourbillonNoir
            | DockArtLayer::OrbitalTelemetryDeck
            | DockArtLayer::PrismSpectral
            | DockArtLayer::VacuumTubeHiFi
            | DockArtLayer::SwissGuilloche
            | DockArtLayer::CassetteDeck1984
            | DockArtLayer::WarmLinenDusk
    )
}

pub fn is_ambient_animated(theme: TaskbarTheme) -> bool {
    let s = dock_spec(theme);
    s.ambient_animated && is_art_ambient_live(s.art)
}

pub fn is_ambient_animated_cfg(cfg: &AppConfig) -> bool {
    if !cfg.tb_ambient_anim
        || cfg.is_dock_all_elements_off()
        || cfg.dock_idle_anim == crate::config::DockIdleAnim::Off
    {
        return false;
    }
    if matches!(
        cfg.dock_idle_anim,
        crate::config::DockIdleAnim::BreathingGlow
            | crate::config::DockIdleAnim::FloatingWave
            | crate::config::DockIdleAnim::AuroraSweep
    ) {
        return true;
    }
    let s = resolve_shelf_spec(cfg);
    let is_horizontal = !matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
    let hud_wing_visible = is_horizontal
        && cfg.w_hud.show_telemetry
        && (cfg.w_hud.mode == HudWingMode::AlwaysEnabled
            || (cfg.w_hud.mode == HudWingMode::InheritTheme
                && s.layout == DockLayoutKind::HudConsoleDeck));
    let shelf_art_live = cfg.w_shelf.show_art
        && (is_ambient_animated(cfg.tb_theme) || (s.ambient_animated && is_art_ambient_live(s.art)));
    let orb_live = !cfg.w_apps.is_all_elements_off()
        && cfg.tb_theme == TaskbarTheme::BiolumAbyssDock
        && matches!(s.layout, DockLayoutKind::IndependentOrbs);
    let fx_live = cfg.tb_show_fx
        && cfg.tb_viz_style != crate::config::TaskbarVizStyle::Off
        && cfg.tb_viz_style.is_ambient_live();
    shelf_art_live || orb_live || fx_live || (hud_wing_visible && cfg.w_hud.marquee_ticker)
}

pub fn dock_palette(theme: TaskbarTheme) -> Option<ThemePalette> {
    let p = match theme {
        TaskbarTheme::QuartzShellDock => ThemePalette {
            accent: (206, 228, 252),
            accent_light: (250, 252, 255),
            accent_deep: (92, 138, 204),
            rim: (232, 240, 252),
            text_primary: (246, 249, 255),
            text_muted: (196, 210, 232),
            glass_top: (34, 40, 52),
            glass_bot: (18, 22, 32),
            preview_a: (20, 38, 70),
            preview_b: (56, 102, 162),
            preview_c: (14, 24, 46),
            swatches: [0xCEE4FC, 0xFAFCFF, 0x5C8ACC, 0x3866A2, 0x0E182E],
        },
        TaskbarTheme::CyberpunkHudDock => ThemePalette {
            accent: (0, 240, 255),
            accent_light: (255, 58, 128),
            accent_deep: (255, 184, 0),
            rim: (0, 240, 255),
            text_primary: (238, 252, 255),
            text_muted: (154, 214, 226),
            glass_top: (14, 18, 28),
            glass_bot: (8, 10, 18),
            preview_a: (16, 12, 30),
            preview_b: (64, 18, 52),
            preview_c: (8, 16, 30),
            swatches: [0x00F0FF, 0xFF3A80, 0xFFB800, 0x401234, 0x08101E],
        },
        TaskbarTheme::DynamicCapsuleDock => ThemePalette {
            accent: (94, 234, 212),
            accent_light: (224, 246, 255),
            accent_deep: (56, 78, 106),
            rim: (188, 206, 230),
            text_primary: (246, 248, 252),
            text_muted: (166, 180, 202),
            glass_top: (12, 14, 20),
            glass_bot: (6, 8, 12),
            preview_a: (14, 18, 30),
            preview_b: (28, 42, 66),
            preview_c: (8, 10, 16),
            swatches: [0x5EEAD4, 0xE0F6FF, 0x384E6A, 0x1C2A42, 0x080A10],
        },
        TaskbarTheme::FrutigerAquaDock => ThemePalette {
            accent: (82, 224, 255),
            accent_light: (234, 253, 255),
            accent_deep: (18, 134, 206),
            rim: (186, 244, 255),
            text_primary: (244, 252, 255),
            text_muted: (184, 232, 250),
            glass_top: (18, 92, 142),
            glass_bot: (10, 48, 94),
            preview_a: (14, 96, 164),
            preview_b: (58, 190, 238),
            preview_c: (10, 56, 108),
            swatches: [0x52E0FF, 0xEAFDFF, 0x1286CE, 0x3ABEEE, 0x0A386C],
        },
        TaskbarTheme::InvisibleGhostDock => ThemePalette {
            accent: (212, 234, 255),
            accent_light: (255, 255, 255),
            accent_deep: (120, 158, 206),
            rim: (224, 240, 255),
            text_primary: (248, 251, 255),
            text_muted: (202, 218, 238),
            glass_top: (22, 28, 42),
            glass_bot: (12, 16, 26),
            preview_a: (20, 32, 54),
            preview_b: (48, 72, 114),
            preview_c: (12, 18, 34),
            swatches: [0xD4EAFF, 0xFFFFFF, 0x789ECE, 0x304872, 0x0C1222],
        },
        TaskbarTheme::AuroraRibbonDock => ThemePalette {
            accent: (64, 242, 186),
            accent_light: (168, 120, 255),
            accent_deep: (42, 186, 255),
            rim: (132, 245, 212),
            text_primary: (242, 252, 250),
            text_muted: (176, 224, 214),
            glass_top: (16, 28, 36),
            glass_bot: (10, 14, 26),
            preview_a: (12, 42, 52),
            preview_b: (48, 28, 86),
            preview_c: (8, 22, 34),
            swatches: [0x40F2BA, 0xA878FF, 0x2ABAFF, 0x301C56, 0x081622],
        },
        TaskbarTheme::NextSlatePlankDock => ThemePalette {
            accent: (162, 184, 214),
            accent_light: (236, 242, 250),
            accent_deep: (74, 86, 108),
            rim: (192, 204, 224),
            text_primary: (242, 245, 250),
            text_muted: (174, 184, 200),
            glass_top: (42, 47, 56),
            glass_bot: (24, 28, 34),
            preview_a: (30, 36, 46),
            preview_b: (56, 64, 80),
            preview_c: (18, 22, 28),
            swatches: [0xA2B8D6, 0xECF2FA, 0x4A566C, 0x384050, 0x12161C],
        },
        TaskbarTheme::KumikoWoodDock => ThemePalette {
            accent: (234, 186, 108),
            accent_light: (255, 232, 188),
            accent_deep: (224, 82, 56),
            rim: (226, 178, 98),
            text_primary: (252, 242, 224),
            text_muted: (212, 184, 146),
            glass_top: (52, 32, 21),
            glass_bot: (28, 17, 11),
            preview_a: (58, 34, 20),
            preview_b: (108, 64, 34),
            preview_c: (30, 18, 12),
            swatches: [0xEABA6C, 0xFFE8BC, 0xE05238, 0x6C4022, 0x1E120C],
        },
        TaskbarTheme::LiquidChromeDock => ThemePalette {
            accent: (216, 226, 242),
            accent_light: (255, 255, 255),
            accent_deep: (110, 124, 148),
            rim: (232, 240, 252),
            text_primary: (248, 250, 255),
            text_muted: (192, 202, 220),
            glass_top: (56, 62, 74),
            glass_bot: (20, 24, 30),
            preview_a: (38, 44, 56),
            preview_b: (104, 116, 136),
            preview_c: (18, 22, 28),
            swatches: [0xD8E2F2, 0xFFFFFF, 0x6E7C94, 0x687488, 0x12161C],
        },
        TaskbarTheme::SakuraBreezeDock => ThemePalette {
            accent: (255, 162, 202),
            accent_light: (255, 224, 238),
            accent_deep: (188, 76, 134),
            rim: (255, 186, 216),
            text_primary: (255, 242, 248),
            text_muted: (224, 184, 206),
            glass_top: (46, 22, 42),
            glass_bot: (24, 12, 24),
            preview_a: (48, 20, 44),
            preview_b: (106, 42, 78),
            preview_c: (26, 12, 26),
            swatches: [0xFFA2CA, 0xFFE0EE, 0xBC4C86, 0x6A2A4E, 0x1A0C1A],
        },
        TaskbarTheme::SolsticeAstrolabeDock => ThemePalette {
            accent: (226, 182, 92),
            accent_light: (255, 236, 178),
            accent_deep: (92, 134, 212),
            rim: (224, 178, 88),
            text_primary: (250, 244, 226),
            text_muted: (194, 184, 160),
            glass_top: (18, 28, 56),
            glass_bot: (10, 15, 32),
            preview_a: (16, 28, 58),
            preview_b: (42, 62, 108),
            preview_c: (10, 16, 34),
            swatches: [0xE2B65C, 0xFFECB2, 0x5C86D4, 0x2A3E6C, 0x0A1022],
        },
        TaskbarTheme::VaporwaveHorizonDock => ThemePalette {
            accent: (255, 92, 198),
            accent_light: (255, 184, 96),
            accent_deep: (74, 226, 255),
            rim: (255, 108, 196),
            text_primary: (255, 240, 252),
            text_muted: (218, 166, 232),
            glass_top: (44, 14, 68),
            glass_bot: (20, 8, 38),
            preview_a: (52, 14, 78),
            preview_b: (158, 42, 114),
            preview_c: (20, 8, 42),
            swatches: [0xFF5CC6, 0xFFB860, 0x4AE2FF, 0x9E2A72, 0x14082A],
        },
        TaskbarTheme::EditorialPaperDock => ThemePalette {
            accent: (34, 32, 28),
            accent_light: (242, 238, 228),
            accent_deep: (196, 62, 42),
            rim: (44, 42, 38),
            text_primary: (28, 26, 23),
            text_muted: (96, 90, 82),
            glass_top: (242, 238, 228),
            glass_bot: (224, 218, 205),
            preview_a: (216, 210, 196),
            preview_b: (238, 234, 224),
            preview_c: (184, 178, 166),
            swatches: [0x22201C, 0xF2EEE4, 0xC43E2A, 0xDDD6C8, 0xB8B2A6],
        },
        TaskbarTheme::BiolumAbyssDock => ThemePalette {
            accent: (52, 244, 232),
            accent_light: (164, 134, 255),
            accent_deep: (22, 128, 196),
            rim: (72, 240, 228),
            text_primary: (234, 252, 255),
            text_muted: (154, 206, 222),
            glass_top: (8, 20, 42),
            glass_bot: (4, 10, 24),
            preview_a: (6, 22, 48),
            preview_b: (26, 72, 116),
            preview_c: (4, 12, 28),
            swatches: [0x34F4E8, 0xA486FF, 0x1680C4, 0x1A4874, 0x040C1C],
        },
        TaskbarTheme::TerminalPhosphorDock => ThemePalette {
            accent: (76, 255, 132),
            accent_light: (178, 255, 202),
            accent_deep: (28, 148, 72),
            rim: (72, 242, 124),
            text_primary: (206, 255, 220),
            text_muted: (116, 204, 144),
            glass_top: (8, 24, 14),
            glass_bot: (4, 12, 7),
            preview_a: (8, 26, 14),
            preview_b: (18, 64, 34),
            preview_c: (4, 14, 8),
            swatches: [0x4CFF84, 0xB2FFCA, 0x1C9448, 0x124022, 0x040E08],
        },
        TaskbarTheme::PrismRefractionDock => ThemePalette {
            accent: (128, 238, 255),
            accent_light: (255, 168, 236),
            accent_deep: (255, 214, 118),
            rim: (236, 246, 255),
            text_primary: (250, 252, 255),
            text_muted: (196, 214, 232),
            glass_top: (32, 38, 52),
            glass_bot: (18, 22, 32),
            preview_a: (24, 42, 72),
            preview_b: (72, 54, 102),
            preview_c: (16, 24, 42),
            swatches: [0x80EEFF, 0xFFA8EC, 0xFFD676, 0x483666, 0x10182A],
        },
        TaskbarTheme::ObsidianEmberDock => ThemePalette {
            accent: (255, 126, 48),
            accent_light: (255, 206, 98),
            accent_deep: (216, 46, 24),
            rim: (255, 118, 44),
            text_primary: (255, 242, 232),
            text_muted: (218, 174, 152),
            glass_top: (28, 18, 16),
            glass_bot: (14, 9, 8),
            preview_a: (36, 16, 12),
            preview_b: (96, 36, 18),
            preview_c: (16, 8, 8),
            swatches: [0xFF7E30, 0xFFCE62, 0xD82E18, 0x602412, 0x100808],
        },
        TaskbarTheme::BauhausGeometricDock => ThemePalette {
            accent: (244, 196, 48),
            accent_light: (62, 134, 242),
            accent_deep: (224, 62, 48),
            rim: (214, 212, 204),
            text_primary: (248, 246, 240),
            text_muted: (188, 186, 180),
            glass_top: (34, 34, 40),
            glass_bot: (20, 20, 24),
            preview_a: (32, 36, 48),
            preview_b: (64, 66, 82),
            preview_c: (20, 20, 26),
            swatches: [0xF4C430, 0x3E86F2, 0xE03E30, 0x404252, 0x14141A],
        },
        TaskbarTheme::StarfieldWarpDock => ThemePalette {
            accent: (136, 216, 255),
            accent_light: (246, 250, 255),
            accent_deep: (106, 104, 242),
            rim: (158, 216, 255),
            text_primary: (244, 248, 255),
            text_muted: (174, 196, 226),
            glass_top: (10, 14, 30),
            glass_bot: (5, 7, 16),
            preview_a: (8, 14, 34),
            preview_b: (34, 42, 86),
            preview_c: (4, 6, 18),
            swatches: [0x88D8FF, 0xF6FAFF, 0x6A68F2, 0x222A56, 0x040612],
        },
        TaskbarTheme::KatanaGlassDock => ThemePalette {
            accent: (220, 228, 238),
            accent_light: (246, 249, 252),
            accent_deep: (138, 148, 162),
            rim: (226, 232, 240),
            text_primary: (246, 248, 252),
            text_muted: (186, 194, 206),
            glass_top: (30, 33, 38),
            glass_bot: (15, 17, 21),
            preview_a: (28, 30, 34),
            preview_b: (72, 76, 84),
            preview_c: (14, 16, 20),
            swatches: [0xDCE4EE, 0xF6F9FC, 0x8A94A2, 0x484C54, 0x0F1115],
        },
        TaskbarTheme::TourbillonNoirDock => ThemePalette {
            accent: (216, 167, 122),
            accent_light: (246, 224, 196),
            accent_deep: (66, 114, 198),
            rim: (218, 178, 138),
            text_primary: (248, 242, 234),
            text_muted: (188, 176, 162),
            glass_top: (52, 54, 60),
            glass_bot: (22, 23, 27),
            preview_a: (28, 28, 32),
            preview_b: (86, 74, 64),
            preview_c: (14, 15, 18),
            swatches: [0xD8A77A, 0xF6E0C4, 0x4272C6, 0x564A40, 0x0E0F12],
        },
        TaskbarTheme::KyotoHinokiDock => ThemePalette {
            accent: (206, 164, 108),
            accent_light: (246, 238, 224),
            accent_deep: (116, 172, 124),
            rim: (214, 178, 122),
            text_primary: (250, 244, 234),
            text_muted: (214, 196, 172),
            glass_top: (96, 66, 44),
            glass_bot: (52, 34, 22),
            preview_a: (74, 48, 32),
            preview_b: (132, 92, 60),
            preview_c: (38, 24, 16),
            swatches: [0xCEA46C, 0xF6EEE0, 0x74AC7C, 0x845C3C, 0x261810],
        },
        TaskbarTheme::OrbitalTelemetryDock => ThemePalette {
            accent: (86, 220, 255),
            accent_light: (212, 246, 255),
            accent_deep: (124, 107, 255),
            rim: (96, 214, 252),
            text_primary: (238, 248, 255),
            text_muted: (154, 188, 214),
            glass_top: (18, 28, 44),
            glass_bot: (9, 14, 24),
            preview_a: (10, 18, 32),
            preview_b: (34, 68, 104),
            preview_c: (6, 10, 18),
            swatches: [0x56DCFF, 0xD4F6FF, 0x7C6BFF, 0x224468, 0x060A12],
        },
        TaskbarTheme::PrismaticCrystalDock => ThemePalette {
            accent: (132, 232, 255),
            accent_light: (246, 234, 255),
            accent_deep: (232, 164, 255),
            rim: (214, 242, 255),
            text_primary: (246, 250, 255),
            text_muted: (188, 206, 228),
            glass_top: (42, 62, 88),
            glass_bot: (22, 32, 52),
            preview_a: (24, 40, 66),
            preview_b: (92, 134, 178),
            preview_c: (14, 20, 36),
            swatches: [0x84E8FF, 0xF6EAFF, 0xE8A4FF, 0x5C86B2, 0x0E1424],
        },
        TaskbarTheme::ObsidianGoldVaultDock => ThemePalette {
            accent: (242, 201, 107),
            accent_light: (255, 240, 198),
            accent_deep: (166, 122, 44),
            rim: (236, 194, 102),
            text_primary: (252, 246, 232),
            text_muted: (196, 182, 154),
            glass_top: (24, 24, 28),
            glass_bot: (11, 11, 14),
            preview_a: (18, 18, 22),
            preview_b: (56, 48, 34),
            preview_c: (8, 8, 10),
            swatches: [0xF2C96B, 0xFFF0C6, 0xA67A2C, 0x383022, 0x08080A],
        },
        TaskbarTheme::AlabasterBrassDock => ThemePalette {
            accent: (184, 141, 77),
            accent_light: (252, 248, 240),
            accent_deep: (132, 96, 46),
            rim: (196, 158, 96),
            text_primary: (32, 28, 24),
            text_muted: (104, 94, 82),
            glass_top: (246, 241, 232),
            glass_bot: (232, 224, 210),
            preview_a: (238, 232, 220),
            preview_b: (206, 184, 148),
            preview_c: (218, 208, 192),
            swatches: [0xB88D4D, 0xFCF8F0, 0x84602E, 0xCEB894, 0xDAD0C0],
        },
        TaskbarTheme::BrushedTitaniumDock => ThemePalette {
            accent: (255, 118, 36),
            accent_light: (236, 240, 246),
            accent_deep: (96, 106, 120),
            rim: (218, 224, 232),
            text_primary: (246, 249, 252),
            text_muted: (188, 196, 208),
            glass_top: (76, 82, 92),
            glass_bot: (42, 46, 54),
            preview_a: (48, 54, 64),
            preview_b: (116, 124, 138),
            preview_c: (28, 32, 40),
            swatches: [0xFF7624, 0xECF0F6, 0x606A78, 0x747C8A, 0x1C2028],
        },
        TaskbarTheme::VacuumTubeHiFiDock => ThemePalette {
            accent: (255, 166, 62),
            accent_light: (255, 224, 154),
            accent_deep: (168, 92, 34),
            rim: (234, 192, 126),
            text_primary: (255, 242, 220),
            text_muted: (214, 186, 146),
            glass_top: (48, 34, 24),
            glass_bot: (22, 15, 10),
            preview_a: (38, 24, 16),
            preview_b: (114, 72, 36),
            preview_c: (18, 12, 8),
            swatches: [0xFFA63E, 0xFFE09A, 0xA85C22, 0x724824, 0x120C08],
        },
        TaskbarTheme::SwissHorologyDock => ThemePalette {
            accent: (112, 174, 255),
            accent_light: (236, 242, 252),
            accent_deep: (196, 26, 66),
            rim: (210, 222, 240),
            text_primary: (244, 248, 255),
            text_muted: (172, 190, 218),
            glass_top: (18, 30, 52),
            glass_bot: (10, 17, 32),
            preview_a: (14, 26, 48),
            preview_b: (42, 68, 114),
            preview_c: (8, 14, 28),
            swatches: [0x70AEFF, 0xECF2FC, 0xC41A42, 0x2A4472, 0x080E1C],
        },
        TaskbarTheme::SaddleLeatherDock => ThemePalette {
            accent: (224, 174, 92),
            accent_light: (250, 238, 214),
            accent_deep: (128, 74, 38),
            rim: (218, 176, 118),
            text_primary: (252, 244, 230),
            text_muted: (216, 190, 158),
            glass_top: (94, 54, 30),
            glass_bot: (54, 30, 16),
            preview_a: (68, 38, 22),
            preview_b: (132, 82, 46),
            preview_c: (38, 20, 12),
            swatches: [0xE0AE5C, 0xFAEED6, 0x804A26, 0x84522E, 0x26140C],
        },
        TaskbarTheme::ObsidianCarbonDock => ThemePalette {
            accent: (228, 26, 56),
            accent_light: (244, 246, 250),
            accent_deep: (74, 78, 86),
            rim: (148, 154, 166),
            text_primary: (246, 247, 250),
            text_muted: (166, 172, 182),
            glass_top: (26, 28, 32),
            glass_bot: (14, 15, 18),
            preview_a: (20, 22, 26),
            preview_b: (52, 56, 64),
            preview_c: (10, 11, 14),
            swatches: [0xE41A38, 0xF4F6FA, 0x4A4E56, 0x343840, 0x0A0B0E],
        },
        TaskbarTheme::VintageCassetteDock => ThemePalette {
            accent: (255, 148, 36),
            accent_light: (242, 236, 224),
            accent_deep: (220, 62, 48),
            rim: (212, 204, 190),
            text_primary: (248, 244, 236),
            text_muted: (198, 190, 176),
            glass_top: (48, 46, 44),
            glass_bot: (28, 26, 26),
            preview_a: (42, 40, 38),
            preview_b: (110, 96, 82),
            preview_c: (22, 21, 20),
            swatches: [0xFF9424, 0xF2ECE0, 0xDC3E30, 0x6E6052, 0x161514],
        },
        TaskbarTheme::RealisticWaterDock => ThemePalette {
            accent: (64, 232, 248),
            accent_light: (226, 254, 255),
            accent_deep: (16, 128, 178),
            rim: (178, 248, 255),
            text_primary: (244, 254, 255),
            text_muted: (182, 234, 246),
            glass_top: (16, 108, 146),
            glass_bot: (8, 56, 92),
            preview_a: (10, 88, 134),
            preview_b: (48, 196, 224),
            preview_c: (6, 48, 84),
            swatches: [0x40E8F8, 0xE2FEFF, 0x1080B2, 0x30C4E0, 0x063054],
        },
        TaskbarTheme::RainWindowDock => ThemePalette {
            accent: (132, 196, 246),
            accent_light: (230, 242, 255),
            accent_deep: (66, 98, 138),
            rim: (184, 216, 244),
            text_primary: (240, 246, 254),
            text_muted: (176, 198, 222),
            glass_top: (28, 40, 56),
            glass_bot: (15, 22, 34),
            preview_a: (22, 34, 52),
            preview_b: (64, 92, 126),
            preview_c: (12, 18, 30),
            swatches: [0x84C4F6, 0xE6F2FF, 0x42628A, 0x405C7E, 0x0C121E],
        },
        TaskbarTheme::OceanTideDock => ThemePalette {
            accent: (96, 228, 216),
            accent_light: (236, 252, 250),
            accent_deep: (16, 88, 122),
            rim: (196, 244, 242),
            text_primary: (244, 252, 252),
            text_muted: (178, 222, 224),
            glass_top: (14, 62, 88),
            glass_bot: (8, 34, 56),
            preview_a: (10, 52, 82),
            preview_b: (34, 134, 158),
            preview_c: (6, 28, 48),
            swatches: [0x60E4D8, 0xECFCFA, 0x10587A, 0x22869E, 0x061C30],
        },
        TaskbarTheme::ZenCalmMistDock => ThemePalette {
            accent: (162, 206, 188),
            accent_light: (240, 246, 242),
            accent_deep: (96, 126, 116),
            rim: (206, 224, 214),
            text_primary: (242, 248, 244),
            text_muted: (188, 206, 198),
            glass_top: (42, 56, 54),
            glass_bot: (28, 38, 38),
            preview_a: (36, 52, 50),
            preview_b: (96, 128, 120),
            preview_c: (24, 34, 34),
            swatches: [0xA2CEBC, 0xF0F6F2, 0x607E74, 0x608078, 0x182222],
        },
        TaskbarTheme::CalmKoiPondDock => ThemePalette {
            accent: (248, 146, 86),
            accent_light: (252, 236, 220),
            accent_deep: (42, 128, 108),
            rim: (146, 204, 188),
            text_primary: (242, 250, 246),
            text_muted: (178, 212, 202),
            glass_top: (18, 56, 52),
            glass_bot: (10, 32, 32),
            preview_a: (14, 48, 46),
            preview_b: (44, 108, 96),
            preview_c: (8, 26, 26),
            swatches: [0xF89256, 0xFCECDC, 0x2A806C, 0x2C6C60, 0x081A1A],
        },
        TaskbarTheme::SunlitForestCanopyDock => ThemePalette {
            accent: (224, 206, 120),
            accent_light: (250, 246, 218),
            accent_deep: (74, 118, 66),
            rim: (188, 206, 148),
            text_primary: (246, 248, 236),
            text_muted: (192, 206, 174),
            glass_top: (32, 52, 34),
            glass_bot: (18, 30, 20),
            preview_a: (26, 46, 28),
            preview_b: (84, 118, 66),
            preview_c: (14, 24, 16),
            swatches: [0xE0CE78, 0xFAF6DA, 0x4A7642, 0x547642, 0x0E1810],
        },
        TaskbarTheme::CarraraMarbleDock => ThemePalette {
            accent: (186, 146, 72),
            accent_light: (252, 250, 246),
            accent_deep: (118, 116, 112),
            rim: (204, 176, 116),
            text_primary: (34, 34, 38),
            text_muted: (104, 104, 110),
            glass_top: (246, 244, 240),
            glass_bot: (228, 224, 218),
            preview_a: (224, 220, 214),
            preview_b: (248, 246, 242),
            preview_c: (196, 192, 186),
            swatches: [0xBA9248, 0xFCFAF6, 0x767470, 0xF8F6F2, 0xC4C0BA],
        },
        TaskbarTheme::WarmWalnutDeskDock => ThemePalette {
            accent: (218, 172, 92),
            accent_light: (248, 232, 198),
            accent_deep: (104, 62, 34),
            rim: (202, 158, 94),
            text_primary: (250, 240, 224),
            text_muted: (208, 184, 152),
            glass_top: (76, 46, 28),
            glass_bot: (42, 24, 14),
            preview_a: (58, 34, 20),
            preview_b: (116, 72, 42),
            preview_c: (30, 18, 10),
            swatches: [0xDAAC5C, 0xF8E8C6, 0x683E22, 0x74482A, 0x1E120A],
        },
        TaskbarTheme::FrostedGlacierIceDock => ThemePalette {
            accent: (132, 224, 255),
            accent_light: (244, 252, 255),
            accent_deep: (66, 148, 196),
            rim: (216, 246, 255),
            text_primary: (244, 252, 255),
            text_muted: (188, 224, 242),
            glass_top: (42, 86, 114),
            glass_bot: (20, 50, 76),
            preview_a: (34, 78, 110),
            preview_b: (136, 206, 236),
            preview_c: (18, 44, 68),
            swatches: [0x84E0FF, 0xF4FCFF, 0x4294C4, 0x88CEEC, 0x122C44],
        },
        TaskbarTheme::SilkLinenCalmDock => ThemePalette {
            accent: (168, 122, 86),
            accent_light: (252, 248, 240),
            accent_deep: (126, 104, 88),
            rim: (192, 168, 142),
            text_primary: (46, 38, 32),
            text_muted: (118, 104, 92),
            glass_top: (238, 230, 218),
            glass_bot: (220, 210, 194),
            preview_a: (214, 202, 188),
            preview_b: (242, 236, 224),
            preview_c: (188, 174, 158),
            swatches: [0xA87A56, 0xFCF8F0, 0x7E6858, 0xF2ECE0, 0xBCAE9E],
        },
        TaskbarTheme::AbyssalTrenchDock => ThemePalette::for_realistic_theme("deep_abyssal_trench")
            .unwrap_or_else(ThemePalette::autumn),
        TaskbarTheme::GoldenHourHorizonDock => {
            ThemePalette::for_realistic_theme("golden_hour_horizon")
                .unwrap_or_else(ThemePalette::autumn)
        }
        // macOS Glass Docks (6 authentic Apple Tahoe 26, Sequoia 15 & VisionOS optical glass docks)
        TaskbarTheme::MacTahoeLiquidClear => ThemePalette {
            accent: (56, 152, 255),
            accent_light: (255, 255, 255),
            accent_deep: (26, 98, 212),
            rim: (255, 255, 255),
            text_primary: (20, 26, 38),
            text_muted: (64, 78, 102),
            glass_top: (255, 255, 255),
            glass_bot: (234, 244, 255),
            preview_a: (24, 118, 218),
            preview_b: (72, 196, 232),
            preview_c: (18, 72, 168),
            swatches: [0xFFFFFF, 0x3898FF, 0xD8ECFF, 0x48C4E8, 0x1858B8],
        },
        TaskbarTheme::MacTahoeLiquidDark => ThemePalette {
            accent: (122, 196, 255),
            accent_light: (248, 252, 255),
            accent_deep: (22, 64, 124),
            rim: (238, 246, 255),
            text_primary: (248, 251, 255),
            text_muted: (184, 200, 224),
            glass_top: (28, 36, 48),
            glass_bot: (14, 18, 28),
            preview_a: (10, 24, 54),
            preview_b: (34, 82, 148),
            preview_c: (8, 18, 36),
            swatches: [0x1C2430, 0x7AC4FF, 0xEEF6FF, 0x225294, 0x0A1836],
        },
        TaskbarTheme::MacSequoiaFrostLight => ThemePalette {
            accent: (10, 132, 255),
            accent_light: (255, 255, 255),
            accent_deep: (24, 88, 186),
            rim: (255, 255, 255),
            text_primary: (22, 26, 34),
            text_muted: (72, 82, 98),
            glass_top: (255, 255, 255),
            glass_bot: (240, 244, 252),
            preview_a: (42, 118, 152),
            preview_b: (116, 178, 132),
            preview_c: (28, 84, 116),
            swatches: [0xFFFFFF, 0x0A84FF, 0x74B284, 0x2A7698, 0x161A22],
        },
        TaskbarTheme::MacSequoiaFrostDark => ThemePalette {
            accent: (100, 210, 255),
            accent_light: (244, 248, 255),
            accent_deep: (32, 72, 128),
            rim: (228, 236, 248),
            text_primary: (246, 248, 252),
            text_muted: (176, 186, 202),
            glass_top: (42, 44, 52),
            glass_bot: (26, 28, 34),
            preview_a: (18, 34, 48),
            preview_b: (48, 86, 76),
            preview_c: (12, 22, 32),
            swatches: [0x262830, 0x64D2FF, 0xE4ECF8, 0x30564C, 0x121620],
        },
        TaskbarTheme::MacTahoeTintedGlass => ThemePalette {
            accent: (132, 188, 255),
            accent_light: (252, 254, 255),
            accent_deep: (66, 94, 186),
            rim: (244, 248, 255),
            text_primary: (246, 250, 255),
            text_muted: (186, 202, 226),
            glass_top: (58, 86, 146),
            glass_bot: (36, 52, 102),
            preview_a: (82, 56, 172),
            preview_b: (218, 104, 168),
            preview_c: (44, 96, 198),
            swatches: [0x84BCFF, 0xDA68A8, 0x5238AC, 0x2C60C6, 0xF4F8FF],
        },
        TaskbarTheme::MacVisionOpticalGlass => ThemePalette {
            accent: (255, 255, 255),
            accent_light: (255, 255, 255),
            accent_deep: (96, 138, 198),
            rim: (255, 255, 255),
            text_primary: (248, 251, 255),
            text_muted: (198, 210, 228),
            glass_top: (236, 242, 252),
            glass_bot: (212, 224, 242),
            preview_a: (32, 62, 108),
            preview_b: (102, 146, 198),
            preview_c: (20, 40, 74),
            swatches: [0xECF2FC, 0xFFFFFF, 0x6692C6, 0x203E6C, 0x14284A],
        },
        // Clean & Minimal (20 authentic Windhawk-inspired animated Virtual Docks)
        TaskbarTheme::Os26LiquidGlassLight => ThemePalette {
            accent: (42, 124, 232),
            accent_light: (255, 255, 255),
            accent_deep: (28, 86, 178),
            rim: (255, 255, 255),
            text_primary: (20, 28, 44),
            text_muted: (58, 72, 98),
            glass_top: (252, 254, 255),
            glass_bot: (228, 238, 252),
            preview_a: (96, 162, 224),
            preview_b: (172, 212, 246),
            preview_c: (74, 134, 198),
            swatches: [0xFCFEFF, 0x2A7CE8, 0xD8E8FA, 0x60A2E0, 0x1C56B2],
        },
        TaskbarTheme::Os26LiquidGlassDark => ThemePalette {
            accent: (146, 206, 255),
            accent_light: (246, 251, 255),
            accent_deep: (26, 78, 128),
            rim: (232, 244, 255),
            text_primary: (245, 250, 255),
            text_muted: (182, 202, 226),
            glass_top: (28, 46, 68),
            glass_bot: (12, 22, 36),
            preview_a: (8, 36, 62),
            preview_b: (26, 88, 136),
            preview_c: (6, 24, 44),
            swatches: [0x92CEFF, 0xF6FBFF, 0x1C2E44, 0x1A5888, 0x06182C],
        },
        TaskbarTheme::MatterTilesLight => ThemePalette {
            accent: (224, 72, 132),
            accent_light: (255, 255, 255),
            accent_deep: (132, 64, 186),
            rim: (255, 255, 255),
            text_primary: (24, 20, 34),
            text_muted: (94, 86, 110),
            glass_top: (248, 246, 253),
            glass_bot: (236, 232, 246),
            preview_a: (244, 76, 186),
            preview_b: (192, 122, 242),
            preview_c: (166, 146, 248),
            swatches: [0xF8F6FD, 0xF44CBA, 0xC07AF2, 0xE04884, 0x181422],
        },
        TaskbarTheme::MatterTilesDark => ThemePalette {
            accent: (236, 108, 214),
            accent_light: (255, 232, 252),
            accent_deep: (122, 46, 148),
            rim: (248, 226, 248),
            text_primary: (246, 242, 250),
            text_muted: (182, 168, 194),
            glass_top: (46, 36, 52),
            glass_bot: (34, 26, 40),
            preview_a: (232, 74, 184),
            preview_b: (196, 108, 232),
            preview_c: (174, 118, 238),
            swatches: [0x2E2434, 0xE84AB8, 0xC46CE8, 0xFFFFFF, 0x221A28],
        },
        TaskbarTheme::OneUiLightChips => ThemePalette {
            accent: (168, 92, 255),
            accent_light: (255, 255, 255),
            accent_deep: (84, 52, 182),
            rim: (236, 242, 252),
            text_primary: (248, 250, 255),
            text_muted: (190, 198, 214),
            glass_top: (22, 26, 34),
            glass_bot: (14, 16, 22),
            preview_a: (24, 34, 44),
            preview_b: (54, 72, 86),
            preview_c: (16, 24, 32),
            swatches: [0xF4F6FA, 0xA85CFF, 0x161A22, 0x364856, 0x101820],
        },
        TaskbarTheme::OneUiDarkChips => ThemePalette {
            accent: (76, 142, 246),
            accent_light: (255, 255, 255),
            accent_deep: (36, 78, 168),
            rim: (255, 255, 255),
            text_primary: (24, 28, 38),
            text_muted: (88, 96, 114),
            glass_top: (246, 248, 254),
            glass_bot: (228, 234, 246),
            preview_a: (118, 158, 214),
            preview_b: (186, 208, 238),
            preview_c: (92, 132, 190),
            swatches: [0x1A1D26, 0xF6F8FE, 0x4C8EF6, 0xBACCEE, 0x5C84BE],
        },
        TaskbarTheme::SquircleFrosted => ThemePalette {
            accent: (218, 164, 132),
            accent_light: (252, 240, 230),
            accent_deep: (102, 68, 52),
            rim: (232, 206, 190),
            text_primary: (248, 244, 240),
            text_muted: (198, 182, 172),
            glass_top: (56, 44, 38),
            glass_bot: (38, 30, 26),
            preview_a: (148, 86, 62),
            preview_b: (196, 128, 96),
            preview_c: (112, 64, 48),
            swatches: [0x382C26, 0xDAA484, 0xC48060, 0x94563E, 0x261E1A],
        },
        TaskbarTheme::BubblesDark => ThemePalette {
            accent: (134, 168, 231),
            accent_light: (232, 242, 255),
            accent_deep: (52, 74, 128),
            rim: (134, 168, 231),
            text_primary: (242, 245, 252),
            text_muted: (166, 174, 190),
            glass_top: (42, 44, 50),
            glass_bot: (28, 30, 36),
            preview_a: (42, 14, 24),
            preview_b: (136, 48, 22),
            preview_c: (18, 12, 20),
            swatches: [0x2A2C32, 0x86A8E7, 0x883016, 0x1C1E24, 0x120C14],
        },
        TaskbarTheme::BubblesLight => ThemePalette {
            accent: (84, 152, 246),
            accent_light: (255, 255, 255),
            accent_deep: (42, 96, 188),
            rim: (255, 255, 255),
            text_primary: (24, 30, 44),
            text_muted: (88, 98, 116),
            glass_top: (250, 252, 255),
            glass_bot: (232, 238, 248),
            preview_a: (106, 156, 214),
            preview_b: (178, 208, 240),
            preview_c: (82, 130, 192),
            swatches: [0xFAFCFF, 0x5498F6, 0xE8EEF8, 0xB2D0F0, 0x5282C0],
        },
        TaskbarTheme::PillsDetached => ThemePalette {
            accent: (166, 202, 238),
            accent_light: (242, 248, 255),
            accent_deep: (58, 82, 112),
            rim: (210, 224, 240),
            text_primary: (242, 246, 252),
            text_muted: (172, 184, 200),
            glass_top: (42, 52, 64),
            glass_bot: (26, 34, 44),
            preview_a: (104, 126, 144),
            preview_b: (158, 174, 188),
            preview_c: (74, 96, 118),
            swatches: [0x2A3440, 0xA6CAEE, 0x9EAEBC, 0x687E90, 0x1A222C],
        },
        TaskbarTheme::RosePineTiles => ThemePalette {
            accent: (235, 188, 186),
            accent_light: (246, 193, 119),
            accent_deep: (196, 167, 231),
            rim: (235, 188, 186),
            text_primary: (224, 222, 244),
            text_muted: (144, 140, 170),
            glass_top: (40, 36, 60),
            glass_bot: (30, 27, 46),
            preview_a: (26, 24, 42),
            preview_b: (56, 48, 78),
            preview_c: (20, 18, 32),
            swatches: [0xEBBCBA, 0x28243C, 0xC4A7E7, 0x38304E, 0x141220],
        },
        TaskbarTheme::CatppuccinTiles => ThemePalette {
            accent: (180, 190, 254),
            accent_light: (203, 166, 247),
            accent_deep: (137, 180, 250),
            rim: (180, 190, 254),
            text_primary: (205, 214, 244),
            text_muted: (147, 153, 178),
            glass_top: (34, 34, 52),
            glass_bot: (24, 24, 38),
            preview_a: (24, 24, 38),
            preview_b: (54, 52, 82),
            preview_c: (17, 17, 27),
            swatches: [0xB4BEFE, 0x222234, 0xCBA6F7, 0x363452, 0x11111B],
        },
        TaskbarTheme::LiquidGlassClear => ThemePalette {
            accent: (196, 236, 164),
            accent_light: (255, 255, 255),
            accent_deep: (66, 118, 52),
            rim: (246, 250, 255),
            text_primary: (248, 252, 255),
            text_muted: (206, 218, 224),
            glass_top: (64, 72, 66),
            glass_bot: (34, 40, 36),
            preview_a: (92, 132, 42),
            preview_b: (146, 168, 96),
            preview_c: (68, 96, 38),
            swatches: [0xF6FAFF, 0x92A860, 0x5C842A, 0x404842, 0x222824],
        },
        TaskbarTheme::DockLikeLight => ThemePalette {
            accent: (96, 148, 232),
            accent_light: (255, 255, 255),
            accent_deep: (48, 88, 168),
            rim: (255, 255, 255),
            text_primary: (24, 30, 44),
            text_muted: (88, 98, 118),
            glass_top: (248, 250, 254),
            glass_bot: (234, 239, 248),
            preview_a: (116, 162, 224),
            preview_b: (188, 208, 242),
            preview_c: (84, 128, 202),
            swatches: [0xF8FAFE, 0x6094E8, 0xEAEFF8, 0xBCD0F2, 0x5480CA],
        },
        TaskbarTheme::DockLikeDark => ThemePalette {
            accent: (116, 168, 248),
            accent_light: (236, 244, 255),
            accent_deep: (32, 68, 148),
            rim: (148, 174, 214),
            text_primary: (242, 246, 254),
            text_muted: (164, 178, 202),
            glass_top: (29, 36, 52),
            glass_bot: (20, 26, 38),
            preview_a: (10, 48, 148),
            preview_b: (26, 98, 214),
            preview_c: (8, 32, 98),
            swatches: [0x1D2434, 0x1A62D6, 0x74A8F8, 0x141A26, 0x082062],
        },
        TaskbarTheme::BlobLight => ThemePalette {
            accent: (64, 134, 242),
            accent_light: (255, 255, 255),
            accent_deep: (36, 86, 178),
            rim: (255, 255, 255),
            text_primary: (22, 28, 38),
            text_muted: (84, 94, 110),
            glass_top: (226, 234, 246),
            glass_bot: (212, 222, 238),
            preview_a: (146, 178, 218),
            preview_b: (206, 222, 242),
            preview_c: (118, 152, 198),
            swatches: [0xFFFFFF, 0xE2EAF6, 0x4086F2, 0xCEDEF2, 0x7698C6],
        },
        TaskbarTheme::LuminosityFloat => ThemePalette {
            accent: (244, 112, 156),
            accent_light: (255, 218, 172),
            accent_deep: (132, 34, 96),
            rim: (238, 176, 210),
            text_primary: (248, 244, 252),
            text_muted: (196, 178, 208),
            glass_top: (42, 22, 46),
            glass_bot: (24, 14, 34),
            preview_a: (32, 10, 48),
            preview_b: (158, 36, 92),
            preview_c: (20, 8, 34),
            swatches: [0xF4709C, 0x2A162E, 0x9E245C, 0x180E22, 0x140822],
        },
        TaskbarTheme::BorderlessGhost => ThemePalette {
            accent: (214, 228, 246),
            accent_light: (250, 252, 255),
            accent_deep: (82, 102, 134),
            rim: (214, 228, 246),
            text_primary: (246, 249, 255),
            text_muted: (184, 196, 214),
            glass_top: (20, 24, 34),
            glass_bot: (12, 14, 22),
            preview_a: (24, 48, 78),
            preview_b: (64, 112, 152),
            preview_c: (18, 34, 58),
            swatches: [0xD6E4F6, 0x407098, 0x18304E, 0x12223A, 0x0C0E16],
        },
        TaskbarTheme::AerisGlassLight => ThemePalette {
            accent: (96, 176, 246),
            accent_light: (255, 255, 255),
            accent_deep: (42, 116, 194),
            rim: (246, 252, 255),
            text_primary: (20, 30, 44),
            text_muted: (78, 96, 118),
            glass_top: (224, 242, 254),
            glass_bot: (206, 232, 248),
            preview_a: (62, 178, 236),
            preview_b: (186, 228, 248),
            preview_c: (116, 196, 232),
            swatches: [0xE0F2FE, 0x60B0F6, 0x9AD2F8, 0x8CE0C4, 0x2A74C2],
        },
        TaskbarTheme::CleanSlateCards => ThemePalette {
            accent: (132, 226, 240),
            accent_light: (224, 250, 255),
            accent_deep: (26, 86, 106),
            rim: (132, 226, 240),
            text_primary: (238, 248, 252),
            text_muted: (164, 198, 212),
            glass_top: (20, 56, 72),
            glass_bot: (14, 40, 54),
            preview_a: (18, 66, 84),
            preview_b: (42, 116, 134),
            preview_c: (12, 46, 62),
            swatches: [0x84E2F0, 0x143848, 0x2A7486, 0x0E2836, 0x0C2E3E],
        },
        _ => return None,
    };
    Some(p)
}

#[allow(clippy::too_many_arguments)]
fn native_fx_dock_spec(
    indicator: DockIndicatorStyle,
    art: DockArtLayer,
    bg_top: (u8, u8, u8),
    bg_mid: (u8, u8, u8),
    bg_bot: (u8, u8, u8),
    accent: (u8, u8, u8),
    rim: (u8, u8, u8),
    tip_fg: (u8, u8, u8),
    ambient_animated: bool,
) -> DockVisualSpec {
    DockVisualSpec {
        layout: DockLayoutKind::FishEyeShelf,
        shape: DockShelfShape::Pill,
        indicator,
        art,
        bg_top,
        bg_mid,
        bg_bot,
        bg_alpha_bias: 0.86,
        rim_outer: (rim.0, rim.1, rim.2, 0.80),
        rim_inner: (255, 255, 255, 0.24),
        divider: (accent.0, accent.1, accent.2, 0.34),
        dot_active: accent,
        dot_idle: (rim.0, rim.1, rim.2),
        dot_glow: accent,
        tip_bg: (bg_bot.0, bg_bot.1, bg_bot.2, 0.95),
        tip_border: (rim.0, rim.1, rim.2, 0.62),
        tip_fg: (tip_fg.0, tip_fg.1, tip_fg.2, 0.98),
        ambient_animated,
        light_mode_paper: false,
        mechanical_lift: false,
    }
}

pub fn dock_spec(theme: TaskbarTheme) -> DockVisualSpec {
    match theme {
        // macOS Glass Docks (6 authentic Apple Tahoe 26, Sequoia 15 & VisionOS optical glass docks)
        TaskbarTheme::MacTahoeLiquidClear => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::MacTahoeGlass,
            bg_top: (255, 255, 255),
            bg_mid: (244, 249, 255),
            bg_bot: (234, 243, 255),
            bg_alpha_bias: 0.14,
            rim_outer: (255, 255, 255, 0.74),
            rim_inner: (255, 255, 255, 0.24),
            divider: (22, 28, 40, 0.22),
            dot_active: (24, 30, 42),
            dot_idle: (78, 88, 106),
            dot_glow: (126, 206, 255),
            tip_bg: (246, 250, 255, 0.88),
            tip_border: (255, 255, 255, 0.78),
            tip_fg: (20, 26, 38, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::MacTahoeLiquidDark => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::MacTahoeGlass,
            bg_top: (26, 30, 40),
            bg_mid: (16, 19, 27),
            bg_bot: (11, 14, 21),
            bg_alpha_bias: 0.42,
            rim_outer: (244, 249, 255, 0.48),
            rim_inner: (255, 255, 255, 0.16),
            divider: (244, 248, 255, 0.22),
            dot_active: (246, 250, 255),
            dot_idle: (178, 190, 208),
            dot_glow: (132, 202, 255),
            tip_bg: (22, 26, 36, 0.90),
            tip_border: (232, 244, 255, 0.42),
            tip_fg: (248, 251, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::MacSequoiaFrostLight => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::MacTahoeGlass,
            bg_top: (255, 255, 255),
            bg_mid: (246, 249, 253),
            bg_bot: (238, 242, 249),
            bg_alpha_bias: 0.34,
            rim_outer: (255, 255, 255, 0.48),
            rim_inner: (255, 255, 255, 0.22),
            divider: (26, 32, 44, 0.22),
            dot_active: (24, 30, 42),
            dot_idle: (84, 94, 110),
            dot_glow: (82, 158, 255),
            tip_bg: (248, 250, 254, 0.92),
            tip_border: (218, 228, 242, 0.74),
            tip_fg: (22, 26, 34, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::MacSequoiaFrostDark => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::MacTahoeGlass,
            bg_top: (38, 40, 46),
            bg_mid: (28, 30, 36),
            bg_bot: (20, 22, 27),
            bg_alpha_bias: 0.48,
            rim_outer: (255, 255, 255, 0.22),
            rim_inner: (255, 255, 255, 0.10),
            divider: (242, 246, 252, 0.22),
            dot_active: (244, 248, 252),
            dot_idle: (172, 180, 194),
            dot_glow: (116, 204, 255),
            tip_bg: (30, 32, 38, 0.92),
            tip_border: (255, 255, 255, 0.26),
            tip_fg: (246, 248, 252, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::MacTahoeTintedGlass => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::MacTahoeGlass,
            bg_top: (68, 92, 168),
            bg_mid: (48, 66, 134),
            bg_bot: (32, 46, 102),
            bg_alpha_bias: 0.28,
            rim_outer: (248, 252, 255, 0.62),
            rim_inner: (255, 255, 255, 0.20),
            divider: (248, 252, 255, 0.24),
            dot_active: (248, 251, 255),
            dot_idle: (196, 214, 242),
            dot_glow: (158, 216, 255),
            tip_bg: (26, 36, 58, 0.88),
            tip_border: (236, 246, 255, 0.52),
            tip_fg: (248, 251, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::MacVisionOpticalGlass => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::MacTahoeGlass,
            bg_top: (196, 204, 218),
            bg_mid: (158, 166, 182),
            bg_bot: (128, 136, 152),
            bg_alpha_bias: 0.28,
            rim_outer: (255, 255, 255, 0.72),
            rim_inner: (255, 255, 255, 0.26),
            divider: (255, 255, 255, 0.26),
            dot_active: (255, 255, 255),
            dot_idle: (218, 226, 240),
            dot_glow: (190, 224, 255),
            tip_bg: (42, 48, 60, 0.88),
            tip_border: (255, 255, 255, 0.58),
            tip_fg: (248, 251, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        // Clean & Minimal (20 authentic Windhawk-inspired animated Virtual Docks)
        TaskbarTheme::Os26LiquidGlassLight => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::LiquidGlassRefract,
            bg_top: (252, 254, 255),
            bg_mid: (240, 247, 255),
            bg_bot: (224, 236, 252),
            bg_alpha_bias: 0.24,
            rim_outer: (255, 255, 255, 0.88),
            rim_inner: (255, 255, 255, 0.54),
            divider: (82, 116, 164, 0.34),
            dot_active: (42, 126, 238),
            dot_idle: (84, 108, 146),
            dot_glow: (94, 168, 250),
            tip_bg: (248, 252, 255, 0.94),
            tip_border: (186, 208, 236, 0.72),
            tip_fg: (22, 30, 46, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::Os26LiquidGlassDark => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::LiquidGlassRefract,
            bg_top: (24, 44, 68),
            bg_mid: (14, 28, 46),
            bg_bot: (8, 18, 32),
            bg_alpha_bias: 0.20,
            rim_outer: (236, 246, 255, 0.68),
            rim_inner: (255, 255, 255, 0.26),
            divider: (218, 236, 255, 0.30),
            dot_active: (242, 248, 255),
            dot_idle: (168, 194, 224),
            dot_glow: (146, 206, 255),
            tip_bg: (12, 24, 40, 0.92),
            tip_border: (220, 238, 255, 0.44),
            tip_fg: (246, 251, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::MatterTilesLight => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::GhostAura,
            bg_top: (254, 252, 255),
            bg_mid: (248, 246, 253),
            bg_bot: (238, 234, 248),
            bg_alpha_bias: 0.0,
            rim_outer: (255, 255, 255, 0.94),
            rim_inner: (255, 255, 255, 0.60),
            divider: (124, 112, 146, 0.28),
            dot_active: (224, 72, 132),
            dot_idle: (112, 102, 134),
            dot_glow: (224, 72, 132),
            tip_bg: (250, 248, 255, 0.96),
            tip_border: (216, 204, 232, 0.72),
            tip_fg: (24, 20, 34, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::MatterTilesDark => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::GhostAura,
            bg_top: (46, 36, 52),
            bg_mid: (38, 29, 44),
            bg_bot: (30, 22, 36),
            bg_alpha_bias: 0.0,
            rim_outer: (248, 224, 248, 0.34),
            rim_inner: (255, 255, 255, 0.14),
            divider: (220, 198, 230, 0.28),
            dot_active: (255, 255, 255),
            dot_idle: (214, 196, 226),
            dot_glow: (236, 108, 214),
            tip_bg: (34, 26, 40, 0.95),
            tip_border: (236, 108, 214, 0.44),
            tip_fg: (248, 244, 252, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::OneUiLightChips => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::CleanFrost,
            bg_top: (24, 28, 38),
            bg_mid: (17, 20, 28),
            bg_bot: (12, 14, 20),
            bg_alpha_bias: 0.84,
            rim_outer: (228, 236, 250, 0.34),
            rim_inner: (255, 255, 255, 0.14),
            divider: (206, 216, 234, 0.26),
            dot_active: (168, 92, 255),
            dot_idle: (206, 214, 228),
            dot_glow: (168, 92, 255),
            tip_bg: (16, 19, 27, 0.95),
            tip_border: (168, 92, 255, 0.48),
            tip_fg: (248, 250, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::OneUiDarkChips => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::CleanFrost,
            bg_top: (248, 250, 255),
            bg_mid: (238, 242, 252),
            bg_bot: (226, 232, 246),
            bg_alpha_bias: 0.86,
            rim_outer: (255, 255, 255, 0.92),
            rim_inner: (192, 204, 226, 0.42),
            divider: (110, 124, 150, 0.30),
            dot_active: (62, 128, 242),
            dot_idle: (94, 108, 134),
            dot_glow: (76, 142, 246),
            tip_bg: (248, 250, 255, 0.96),
            tip_border: (184, 198, 226, 0.72),
            tip_fg: (24, 28, 38, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::SquircleFrosted => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::GhostAura,
            bg_top: (56, 45, 39),
            bg_mid: (44, 35, 30),
            bg_bot: (34, 26, 22),
            bg_alpha_bias: 0.0,
            rim_outer: (248, 226, 210, 0.42),
            rim_inner: (255, 242, 232, 0.16),
            divider: (224, 196, 178, 0.28),
            dot_active: (255, 236, 222),
            dot_idle: (214, 184, 166),
            dot_glow: (218, 164, 132),
            tip_bg: (40, 31, 26, 0.94),
            tip_border: (232, 204, 186, 0.46),
            tip_fg: (250, 245, 240, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::BubblesDark => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::GhostAura,
            bg_top: (46, 48, 56),
            bg_mid: (35, 37, 44),
            bg_bot: (26, 28, 34),
            bg_alpha_bias: 0.0,
            rim_outer: (134, 168, 231, 0.62),
            rim_inner: (255, 255, 255, 0.16),
            divider: (174, 188, 214, 0.28),
            dot_active: (134, 168, 231),
            dot_idle: (186, 194, 212),
            dot_glow: (134, 168, 231),
            tip_bg: (30, 32, 38, 0.95),
            tip_border: (134, 168, 231, 0.56),
            tip_fg: (244, 247, 254, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::BubblesLight => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::GhostAura,
            bg_top: (254, 255, 255),
            bg_mid: (246, 249, 255),
            bg_bot: (232, 238, 248),
            bg_alpha_bias: 0.0,
            rim_outer: (255, 255, 255, 0.94),
            rim_inner: (184, 206, 238, 0.50),
            divider: (106, 124, 152, 0.30),
            dot_active: (64, 134, 242),
            dot_idle: (106, 122, 148),
            dot_glow: (84, 152, 246),
            tip_bg: (250, 252, 255, 0.96),
            tip_border: (184, 204, 234, 0.72),
            tip_fg: (24, 30, 44, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::PillsDetached => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::GhostAura,
            bg_top: (44, 54, 66),
            bg_mid: (33, 41, 52),
            bg_bot: (24, 31, 40),
            bg_alpha_bias: 0.0,
            rim_outer: (218, 232, 248, 0.48),
            rim_inner: (255, 255, 255, 0.16),
            divider: (186, 204, 224, 0.28),
            dot_active: (178, 214, 248),
            dot_idle: (172, 186, 204),
            dot_glow: (166, 202, 238),
            tip_bg: (28, 36, 46, 0.95),
            tip_border: (204, 222, 240, 0.50),
            tip_fg: (244, 248, 254, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::RosePineTiles => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::GhostAura,
            bg_top: (44, 40, 66),
            bg_mid: (38, 35, 58),
            bg_bot: (31, 29, 46),
            bg_alpha_bias: 0.0,
            rim_outer: (235, 188, 186, 0.74),
            rim_inner: (196, 167, 231, 0.26),
            divider: (196, 167, 231, 0.30),
            dot_active: (235, 188, 186),
            dot_idle: (196, 167, 231),
            dot_glow: (235, 188, 186),
            tip_bg: (31, 29, 46, 0.96),
            tip_border: (235, 188, 186, 0.64),
            tip_fg: (224, 222, 244, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::CatppuccinTiles => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::GhostAura,
            bg_top: (38, 38, 56),
            bg_mid: (30, 30, 46),
            bg_bot: (24, 24, 37),
            bg_alpha_bias: 0.0,
            rim_outer: (180, 190, 254, 0.74),
            rim_inner: (203, 166, 247, 0.24),
            divider: (180, 190, 254, 0.30),
            dot_active: (180, 190, 254),
            dot_idle: (166, 173, 200),
            dot_glow: (180, 190, 254),
            tip_bg: (24, 24, 37, 0.96),
            tip_border: (180, 190, 254, 0.64),
            tip_fg: (205, 214, 244, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::LiquidGlassClear => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::LiquidGlassRefract,
            bg_top: (172, 186, 178),
            bg_mid: (84, 96, 90),
            bg_bot: (42, 50, 46),
            bg_alpha_bias: 0.14,
            rim_outer: (255, 255, 255, 0.84),
            rim_inner: (255, 255, 255, 0.36),
            divider: (244, 252, 248, 0.32),
            dot_active: (255, 255, 255),
            dot_idle: (224, 236, 230),
            dot_glow: (224, 248, 212),
            tip_bg: (22, 28, 24, 0.90),
            tip_border: (244, 252, 248, 0.56),
            tip_fg: (250, 254, 252, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::DockLikeLight => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::CleanFrost,
            bg_top: (250, 252, 255),
            bg_mid: (242, 246, 252),
            bg_bot: (232, 238, 248),
            bg_alpha_bias: 0.90,
            rim_outer: (255, 255, 255, 0.94),
            rim_inner: (186, 202, 228, 0.42),
            divider: (122, 138, 166, 0.34),
            dot_active: (64, 126, 234),
            dot_idle: (116, 130, 156),
            dot_glow: (96, 148, 232),
            tip_bg: (250, 252, 255, 0.96),
            tip_border: (188, 204, 230, 0.76),
            tip_fg: (24, 30, 44, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::DockLikeDark => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::CleanFrost,
            bg_top: (32, 40, 58),
            bg_mid: (24, 30, 46),
            bg_bot: (18, 23, 35),
            bg_alpha_bias: 0.88,
            rim_outer: (148, 178, 224, 0.50),
            rim_inner: (255, 255, 255, 0.16),
            divider: (148, 174, 214, 0.30),
            dot_active: (116, 168, 248),
            dot_idle: (168, 184, 210),
            dot_glow: (116, 168, 248),
            tip_bg: (18, 24, 36, 0.95),
            tip_border: (142, 174, 224, 0.52),
            tip_fg: (242, 246, 254, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::BlobLight => DockVisualSpec {
            layout: DockLayoutKind::FullEdgeTaskbar,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::CleanFrost,
            bg_top: (228, 236, 248),
            bg_mid: (220, 229, 244),
            bg_bot: (210, 221, 238),
            bg_alpha_bias: 0.90,
            rim_outer: (255, 255, 255, 0.90),
            rim_inner: (184, 198, 222, 0.36),
            divider: (132, 148, 174, 0.34),
            dot_active: (54, 126, 240),
            dot_idle: (112, 126, 148),
            dot_glow: (64, 134, 242),
            tip_bg: (252, 254, 255, 0.96),
            tip_border: (188, 202, 226, 0.76),
            tip_fg: (22, 28, 38, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::LuminosityFloat => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::LuminosityBloom,
            bg_top: (48, 24, 52),
            bg_mid: (32, 17, 40),
            bg_bot: (20, 12, 30),
            bg_alpha_bias: 0.56,
            rim_outer: (244, 186, 218, 0.52),
            rim_inner: (255, 232, 244, 0.22),
            divider: (238, 176, 210, 0.30),
            dot_active: (255, 196, 218),
            dot_idle: (214, 176, 206),
            dot_glow: (244, 112, 156),
            tip_bg: (28, 14, 34, 0.94),
            tip_border: (244, 142, 188, 0.52),
            tip_fg: (250, 244, 252, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::BorderlessGhost => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::GhostAura,
            bg_top: (20, 24, 34),
            bg_mid: (15, 19, 28),
            bg_bot: (11, 14, 22),
            bg_alpha_bias: 0.0,
            rim_outer: (218, 234, 252, 0.26),
            rim_inner: (255, 255, 255, 0.08),
            divider: (214, 228, 246, 0.24),
            dot_active: (255, 255, 255),
            dot_idle: (204, 220, 242),
            dot_glow: (196, 224, 255),
            tip_bg: (14, 18, 28, 0.90),
            tip_border: (214, 228, 246, 0.34),
            tip_fg: (248, 252, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::AerisGlassLight => DockVisualSpec {
            layout: DockLayoutKind::FullEdgeTaskbar,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::CleanFrost,
            bg_top: (232, 246, 255),
            bg_mid: (218, 238, 252),
            bg_bot: (204, 230, 248),
            bg_alpha_bias: 0.78,
            rim_outer: (255, 255, 255, 0.92),
            rim_inner: (146, 204, 244, 0.42),
            divider: (102, 142, 178, 0.34),
            dot_active: (46, 138, 228),
            dot_idle: (94, 128, 162),
            dot_glow: (96, 176, 246),
            tip_bg: (244, 251, 255, 0.96),
            tip_border: (152, 204, 242, 0.78),
            tip_fg: (20, 30, 44, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::CleanSlateCards => DockVisualSpec {
            layout: DockLayoutKind::FullEdgeTaskbar,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::CleanFrost,
            bg_top: (22, 58, 74),
            bg_mid: (16, 46, 60),
            bg_bot: (12, 36, 48),
            bg_alpha_bias: 0.84,
            rim_outer: (132, 226, 240, 0.52),
            rim_inner: (186, 242, 250, 0.18),
            divider: (132, 226, 240, 0.30),
            dot_active: (132, 226, 240),
            dot_idle: (154, 192, 206),
            dot_glow: (132, 226, 240),
            tip_bg: (14, 38, 50, 0.96),
            tip_border: (132, 226, 240, 0.60),
            tip_fg: (238, 248, 252, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::CyberpunkHudDock => DockVisualSpec {
            layout: DockLayoutKind::HudConsoleDeck,
            shape: DockShelfShape::Chamfer,
            indicator: DockIndicatorStyle::Diamond,
            art: DockArtLayer::CyberHud,
            bg_top: (18, 24, 38),
            bg_mid: (11, 15, 26),
            bg_bot: (8, 10, 18),
            bg_alpha_bias: 0.92,
            rim_outer: (0, 240, 255, 0.82),
            rim_inner: (255, 56, 128, 0.36),
            divider: (0, 240, 255, 0.44),
            dot_active: (0, 244, 255),
            dot_idle: (255, 86, 148),
            dot_glow: (0, 240, 255),
            tip_bg: (10, 14, 24, 0.94),
            tip_border: (0, 240, 255, 0.72),
            tip_fg: (230, 252, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::DynamicCapsuleDock => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::IslandTelemetry,
            bg_top: (16, 18, 24),
            bg_mid: (10, 12, 16),
            bg_bot: (6, 8, 11),
            bg_alpha_bias: 0.90,
            rim_outer: (196, 212, 232, 0.46),
            rim_inner: (255, 255, 255, 0.16),
            divider: (206, 222, 240, 0.24),
            dot_active: (94, 234, 212),
            dot_idle: (170, 184, 204),
            dot_glow: (94, 234, 212),
            tip_bg: (10, 12, 16, 0.96),
            tip_border: (94, 234, 212, 0.42),
            tip_fg: (246, 250, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::FrutigerAquaDock => DockVisualSpec {
            layout: DockLayoutKind::FullEdgeTaskbar,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::AquaReflect,
            bg_top: (32, 126, 186),
            bg_mid: (16, 82, 138),
            bg_bot: (10, 48, 92),
            bg_alpha_bias: 0.85,
            rim_outer: (146, 238, 255, 0.76),
            rim_inner: (240, 252, 255, 0.44),
            divider: (196, 244, 255, 0.44),
            dot_active: (168, 248, 255),
            dot_idle: (140, 210, 240),
            dot_glow: (74, 224, 255),
            tip_bg: (12, 46, 86, 0.94),
            tip_border: (158, 240, 255, 0.60),
            tip_fg: (244, 252, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::InvisibleGhostDock => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::Diamond,
            art: DockArtLayer::GhostAura,
            bg_top: (20, 24, 36),
            bg_mid: (16, 20, 30),
            bg_bot: (12, 16, 24),
            bg_alpha_bias: 0.0,
            rim_outer: (255, 255, 255, 0.0),
            rim_inner: (255, 255, 255, 0.0),
            divider: (224, 236, 255, 0.28),
            dot_active: (255, 255, 255),
            dot_idle: (210, 226, 248),
            dot_glow: (180, 220, 255),
            tip_bg: (14, 18, 28, 0.88),
            tip_border: (224, 238, 255, 0.28),
            tip_fg: (248, 252, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::AuroraRibbonDock => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::AuroraSilk,
            bg_top: (18, 30, 42),
            bg_mid: (14, 20, 34),
            bg_bot: (10, 14, 26),
            bg_alpha_bias: 0.86,
            rim_outer: (116, 244, 206, 0.62),
            rim_inner: (188, 240, 255, 0.24),
            divider: (158, 236, 224, 0.32),
            dot_active: (92, 252, 198),
            dot_idle: (168, 220, 236),
            dot_glow: (72, 236, 196),
            tip_bg: (12, 22, 34, 0.92),
            tip_border: (106, 242, 202, 0.45),
            tip_fg: (240, 255, 250, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::NextSlatePlankDock => DockVisualSpec {
            layout: DockLayoutKind::FullEdgeTaskbar,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::SlateTiles,
            bg_top: (48, 54, 66),
            bg_mid: (34, 38, 48),
            bg_bot: (22, 26, 34),
            bg_alpha_bias: 0.90,
            rim_outer: (178, 192, 214, 0.56),
            rim_inner: (238, 244, 255, 0.26),
            divider: (178, 192, 214, 0.36),
            dot_active: (132, 212, 255),
            dot_idle: (174, 184, 200),
            dot_glow: (120, 196, 255),
            tip_bg: (28, 32, 40, 0.96),
            tip_border: (186, 198, 218, 0.44),
            tip_fg: (244, 248, 252, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::KumikoWoodDock => DockVisualSpec {
            layout: DockLayoutKind::InlineMorphRail,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::SquareStamp,
            art: DockArtLayer::KumikoLattice,
            bg_top: (56, 35, 22),
            bg_mid: (38, 23, 15),
            bg_bot: (24, 15, 10),
            bg_alpha_bias: 0.90,
            rim_outer: (230, 182, 102, 0.72),
            rim_inner: (255, 224, 170, 0.28),
            divider: (230, 182, 102, 0.44),
            dot_active: (236, 86, 62),
            dot_idle: (222, 178, 114),
            dot_glow: (242, 128, 64),
            tip_bg: (36, 22, 14, 0.95),
            tip_border: (230, 182, 102, 0.56),
            tip_fg: (254, 244, 226, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::LiquidChromeDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::LiquidChrome,
            bg_top: (68, 76, 92),
            bg_mid: (32, 37, 46),
            bg_bot: (18, 21, 28),
            bg_alpha_bias: 0.88,
            rim_outer: (234, 242, 254, 0.72),
            rim_inner: (255, 255, 255, 0.36),
            divider: (224, 234, 248, 0.38),
            dot_active: (252, 254, 255),
            dot_idle: (186, 198, 216),
            dot_glow: (206, 226, 255),
            tip_bg: (22, 26, 34, 0.94),
            tip_border: (228, 238, 252, 0.56),
            tip_fg: (248, 250, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::SakuraBreezeDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::SakuraPetals,
            bg_top: (48, 24, 44),
            bg_mid: (32, 16, 32),
            bg_bot: (20, 10, 22),
            bg_alpha_bias: 0.84,
            rim_outer: (255, 174, 210, 0.58),
            rim_inner: (255, 224, 238, 0.24),
            divider: (255, 184, 216, 0.32),
            dot_active: (255, 168, 208),
            dot_idle: (236, 184, 210),
            dot_glow: (255, 134, 188),
            tip_bg: (34, 16, 32, 0.93),
            tip_border: (255, 172, 208, 0.48),
            tip_fg: (255, 244, 248, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::SolsticeAstrolabeDock => DockVisualSpec {
            layout: DockLayoutKind::HudConsoleDeck,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::Star4,
            art: DockArtLayer::AstrolabeTicks,
            bg_top: (20, 32, 62),
            bg_mid: (13, 21, 44),
            bg_bot: (8, 13, 28),
            bg_alpha_bias: 0.93,
            rim_outer: (226, 182, 92, 0.78),
            rim_inner: (255, 228, 158, 0.32),
            divider: (226, 182, 92, 0.44),
            dot_active: (250, 214, 126),
            dot_idle: (192, 168, 114),
            dot_glow: (234, 188, 92),
            tip_bg: (14, 22, 46, 0.96),
            tip_border: (226, 182, 92, 0.66),
            tip_fg: (252, 246, 226, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::VaporwaveHorizonDock => DockVisualSpec {
            layout: DockLayoutKind::HudConsoleDeck,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::VaporGrid,
            bg_top: (50, 16, 76),
            bg_mid: (32, 10, 54),
            bg_bot: (16, 6, 34),
            bg_alpha_bias: 0.92,
            rim_outer: (255, 104, 194, 0.78),
            rim_inner: (255, 194, 102, 0.34),
            divider: (255, 118, 196, 0.44),
            dot_active: (255, 106, 210),
            dot_idle: (116, 228, 255),
            dot_glow: (255, 92, 198),
            tip_bg: (28, 10, 48, 0.95),
            tip_border: (255, 116, 202, 0.64),
            tip_fg: (255, 242, 252, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::EditorialPaperDock => DockVisualSpec {
            layout: DockLayoutKind::InlineMorphRail,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::SquareStamp,
            art: DockArtLayer::PaperHalftone,
            bg_top: (244, 240, 232),
            bg_mid: (236, 231, 220),
            bg_bot: (226, 220, 206),
            bg_alpha_bias: 0.96,
            rim_outer: (34, 32, 28, 0.88),
            rim_inner: (120, 112, 100, 0.32),
            divider: (38, 36, 32, 0.42),
            dot_active: (208, 62, 42),
            dot_idle: (44, 42, 38),
            dot_glow: (208, 62, 42),
            tip_bg: (24, 23, 20, 0.96),
            tip_border: (220, 214, 200, 0.34),
            tip_fg: (248, 245, 238, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: true,
        },
        TaskbarTheme::BiolumAbyssDock => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::BiolumTendrils,
            bg_top: (10, 24, 48),
            bg_mid: (6, 16, 34),
            bg_bot: (3, 9, 22),
            bg_alpha_bias: 0.89,
            rim_outer: (58, 242, 232, 0.70),
            rim_inner: (166, 136, 255, 0.32),
            divider: (72, 236, 228, 0.36),
            dot_active: (72, 252, 240),
            dot_idle: (162, 146, 255),
            dot_glow: (46, 236, 232),
            tip_bg: (6, 16, 36, 0.94),
            tip_border: (58, 242, 232, 0.56),
            tip_fg: (234, 254, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::TerminalPhosphorDock => DockVisualSpec {
            layout: DockLayoutKind::HudConsoleDeck,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::PhosphorCaret,
            art: DockArtLayer::PhosphorCrt,
            bg_top: (8, 26, 14),
            bg_mid: (5, 18, 10),
            bg_bot: (3, 10, 6),
            bg_alpha_bias: 0.94,
            rim_outer: (76, 255, 132, 0.78),
            rim_inner: (128, 255, 168, 0.24),
            divider: (76, 255, 132, 0.44),
            dot_active: (108, 255, 152),
            dot_idle: (56, 196, 102),
            dot_glow: (76, 255, 132),
            tip_bg: (6, 22, 12, 0.96),
            tip_border: (76, 255, 132, 0.78),
            tip_fg: (178, 255, 200, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::PrismRefractionDock => DockVisualSpec {
            layout: DockLayoutKind::IndependentOrbs,
            shape: DockShelfShape::FloatingZero,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::PrismSpectral,
            bg_top: (36, 44, 62),
            bg_mid: (24, 28, 42),
            bg_bot: (16, 20, 32),
            bg_alpha_bias: 0.86,
            rim_outer: (232, 246, 255, 0.74),
            rim_inner: (255, 184, 240, 0.34),
            divider: (224, 240, 255, 0.36),
            dot_active: (255, 255, 255),
            dot_idle: (152, 232, 255),
            dot_glow: (132, 238, 255),
            tip_bg: (20, 24, 36, 0.93),
            tip_border: (168, 238, 255, 0.56),
            tip_fg: (248, 252, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::ObsidianEmberDock => DockVisualSpec {
            layout: DockLayoutKind::HudConsoleDeck,
            shape: DockShelfShape::Chamfer,
            indicator: DockIndicatorStyle::EmberSpark,
            art: DockArtLayer::ObsidianMagma,
            bg_top: (32, 20, 16),
            bg_mid: (20, 12, 10),
            bg_bot: (12, 7, 6),
            bg_alpha_bias: 0.93,
            rim_outer: (255, 118, 44, 0.72),
            rim_inner: (255, 204, 104, 0.26),
            divider: (255, 134, 62, 0.42),
            dot_active: (255, 186, 84),
            dot_idle: (236, 86, 38),
            dot_glow: (255, 118, 40),
            tip_bg: (22, 13, 11, 0.95),
            tip_border: (255, 128, 52, 0.62),
            tip_fg: (255, 244, 234, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::BauhausGeometricDock => DockVisualSpec {
            layout: DockLayoutKind::InlineMorphRail,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::GeometricMixed,
            art: DockArtLayer::BauhausPrimary,
            bg_top: (38, 38, 44),
            bg_mid: (28, 28, 34),
            bg_bot: (20, 20, 24),
            bg_alpha_bias: 0.92,
            rim_outer: (226, 222, 212, 0.68),
            rim_inner: (255, 255, 255, 0.16),
            divider: (228, 68, 48, 0.72),
            dot_active: (246, 198, 52),
            dot_idle: (92, 152, 246),
            dot_glow: (246, 198, 52),
            tip_bg: (24, 24, 28, 0.96),
            tip_border: (244, 196, 48, 0.68),
            tip_fg: (250, 248, 242, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::StarfieldWarpDock => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::StarfieldWarp,
            bg_top: (12, 16, 34),
            bg_mid: (7, 10, 24),
            bg_bot: (4, 6, 14),
            bg_alpha_bias: 0.90,
            rim_outer: (146, 212, 255, 0.66),
            rim_inner: (184, 198, 255, 0.24),
            divider: (146, 212, 255, 0.36),
            dot_active: (184, 236, 255),
            dot_idle: (126, 154, 232),
            dot_glow: (122, 206, 255),
            tip_bg: (8, 12, 26, 0.95),
            tip_border: (146, 212, 255, 0.56),
            tip_fg: (244, 250, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::KatanaGlassDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::Quartz,
            bg_top: (32, 34, 38),
            bg_mid: (22, 24, 28),
            bg_bot: (14, 16, 19),
            bg_alpha_bias: 0.72,
            rim_outer: (228, 234, 242, 0.40),
            rim_inner: (255, 255, 255, 0.18),
            divider: (228, 234, 242, 0.22),
            dot_active: (246, 249, 252),
            dot_idle: (176, 184, 196),
            dot_glow: (220, 230, 244),
            tip_bg: (14, 16, 20, 0.94),
            tip_border: (228, 234, 242, 0.30),
            tip_fg: (246, 249, 252, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::TourbillonNoirDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::TourbillonNoir,
            bg_top: (74, 72, 70),
            bg_mid: (46, 46, 48),
            bg_bot: (24, 25, 28),
            bg_alpha_bias: 0.94,
            rim_outer: (218, 178, 138, 0.84),
            rim_inner: (255, 238, 214, 0.32),
            divider: (216, 176, 136, 0.42),
            dot_active: (238, 184, 108),
            dot_idle: (176, 158, 136),
            dot_glow: (232, 172, 92),
            tip_bg: (20, 20, 24, 0.96),
            tip_border: (218, 178, 138, 0.72),
            tip_fg: (250, 244, 236, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::KyotoHinokiDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::KyotoHinokiRail,
            bg_top: (106, 72, 48),
            bg_mid: (78, 52, 34),
            bg_bot: (52, 34, 22),
            bg_alpha_bias: 0.97,
            rim_outer: (216, 180, 124, 0.86),
            rim_inner: (248, 234, 206, 0.30),
            divider: (214, 178, 122, 0.56),
            dot_active: (126, 204, 138),
            dot_idle: (214, 192, 162),
            dot_glow: (126, 204, 138),
            tip_bg: (44, 29, 20, 0.96),
            tip_border: (216, 180, 124, 0.72),
            tip_fg: (250, 244, 234, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::OrbitalTelemetryDock => DockVisualSpec {
            layout: DockLayoutKind::HudConsoleDeck,
            shape: DockShelfShape::Chamfer,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::OrbitalTelemetryDeck,
            bg_top: (22, 34, 52),
            bg_mid: (13, 21, 34),
            bg_bot: (8, 13, 22),
            bg_alpha_bias: 0.90,
            rim_outer: (92, 218, 255, 0.78),
            rim_inner: (168, 236, 255, 0.24),
            divider: (92, 218, 255, 0.36),
            dot_active: (86, 224, 255),
            dot_idle: (124, 158, 188),
            dot_glow: (86, 224, 255),
            tip_bg: (9, 15, 26, 0.96),
            tip_border: (86, 220, 255, 0.72),
            tip_fg: (238, 248, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::PrismaticCrystalDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::Diamond,
            art: DockArtLayer::PrismSpectral,
            bg_top: (56, 82, 118),
            bg_mid: (32, 48, 76),
            bg_bot: (18, 28, 48),
            bg_alpha_bias: 0.62,
            rim_outer: (222, 244, 255, 0.86),
            rim_inner: (238, 186, 255, 0.38),
            divider: (212, 236, 255, 0.34),
            dot_active: (136, 234, 255),
            dot_idle: (196, 216, 240),
            dot_glow: (224, 164, 255),
            tip_bg: (16, 26, 44, 0.95),
            tip_border: (186, 234, 255, 0.70),
            tip_fg: (246, 251, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::ObsidianGoldVaultDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Chamfer,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::TourbillonNoir,
            bg_top: (26, 25, 29),
            bg_mid: (16, 16, 19),
            bg_bot: (10, 10, 12),
            bg_alpha_bias: 0.96,
            rim_outer: (242, 201, 107, 0.86),
            rim_inner: (255, 240, 196, 0.24),
            divider: (234, 192, 98, 0.42),
            dot_active: (246, 208, 114),
            dot_idle: (158, 144, 118),
            dot_glow: (242, 198, 96),
            tip_bg: (14, 14, 17, 0.97),
            tip_border: (242, 201, 107, 0.74),
            tip_fg: (252, 246, 232, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::AlabasterBrassDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::KyotoHinokiRail,
            bg_top: (249, 244, 236),
            bg_mid: (240, 233, 220),
            bg_bot: (228, 219, 204),
            bg_alpha_bias: 0.94,
            rim_outer: (192, 152, 88, 0.84),
            rim_inner: (255, 252, 246, 0.72),
            divider: (184, 146, 86, 0.42),
            dot_active: (184, 134, 62),
            dot_idle: (148, 132, 112),
            dot_glow: (208, 164, 96),
            tip_bg: (248, 243, 235, 0.97),
            tip_border: (192, 152, 88, 0.72),
            tip_fg: (32, 28, 24, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::BrushedTitaniumDock => DockVisualSpec {
            layout: DockLayoutKind::InlineMorphRail,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::BrushedTitanium,
            bg_top: (94, 100, 110),
            bg_mid: (62, 68, 78),
            bg_bot: (42, 46, 54),
            bg_alpha_bias: 0.96,
            rim_outer: (224, 230, 240, 0.78),
            rim_inner: (255, 255, 255, 0.34),
            divider: (218, 224, 234, 0.36),
            dot_active: (255, 118, 36),
            dot_idle: (192, 200, 212),
            dot_glow: (255, 134, 54),
            tip_bg: (32, 36, 44, 0.96),
            tip_border: (214, 222, 232, 0.62),
            tip_fg: (246, 249, 252, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::VacuumTubeHiFiDock => DockVisualSpec {
            layout: DockLayoutKind::HudConsoleDeck,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::VacuumTubeHiFi,
            bg_top: (54, 38, 26),
            bg_mid: (34, 23, 15),
            bg_bot: (20, 14, 9),
            bg_alpha_bias: 0.96,
            rim_outer: (232, 192, 122, 0.78),
            rim_inner: (255, 180, 74, 0.32),
            divider: (228, 184, 110, 0.38),
            dot_active: (255, 166, 54),
            dot_idle: (218, 174, 110),
            dot_glow: (255, 148, 38),
            tip_bg: (26, 18, 12, 0.96),
            tip_border: (236, 190, 112, 0.68),
            tip_fg: (255, 242, 218, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::SwissHorologyDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::Diamond,
            art: DockArtLayer::SwissGuilloche,
            bg_top: (22, 36, 62),
            bg_mid: (14, 24, 44),
            bg_bot: (9, 15, 30),
            bg_alpha_bias: 0.95,
            rim_outer: (220, 230, 244, 0.82),
            rim_inner: (146, 186, 255, 0.34),
            divider: (214, 224, 240, 0.34),
            dot_active: (214, 32, 74),
            dot_idle: (196, 212, 236),
            dot_glow: (116, 174, 255),
            tip_bg: (12, 20, 38, 0.96),
            tip_border: (210, 222, 242, 0.68),
            tip_fg: (244, 248, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::SaddleLeatherDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::SquareStamp,
            art: DockArtLayer::SaddleLeather,
            bg_top: (106, 62, 34),
            bg_mid: (82, 46, 24),
            bg_bot: (56, 30, 15),
            bg_alpha_bias: 0.97,
            rim_outer: (218, 176, 114, 0.74),
            rim_inner: (248, 228, 192, 0.28),
            divider: (224, 186, 128, 0.38),
            dot_active: (236, 190, 102),
            dot_idle: (216, 186, 150),
            dot_glow: (230, 176, 86),
            tip_bg: (46, 26, 14, 0.96),
            tip_border: (224, 180, 112, 0.66),
            tip_fg: (252, 244, 228, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::ObsidianCarbonDock => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Chamfer,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::CarbonWeave,
            bg_top: (28, 30, 35),
            bg_mid: (19, 20, 24),
            bg_bot: (13, 14, 17),
            bg_alpha_bias: 0.96,
            rim_outer: (144, 150, 162, 0.62),
            rim_inner: (255, 255, 255, 0.16),
            divider: (126, 132, 144, 0.34),
            dot_active: (228, 22, 52),
            dot_idle: (176, 182, 192),
            dot_glow: (228, 26, 56),
            tip_bg: (16, 17, 20, 0.96),
            tip_border: (228, 26, 56, 0.62),
            tip_fg: (246, 248, 252, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::VintageCassetteDock => DockVisualSpec {
            layout: DockLayoutKind::HudConsoleDeck,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::SquareStamp,
            art: DockArtLayer::CassetteDeck1984,
            bg_top: (58, 55, 50),
            bg_mid: (40, 38, 35),
            bg_bot: (28, 26, 24),
            bg_alpha_bias: 0.97,
            rim_outer: (218, 210, 196, 0.72),
            rim_inner: (255, 164, 58, 0.24),
            divider: (208, 198, 182, 0.36),
            dot_active: (255, 148, 36),
            dot_idle: (218, 208, 194),
            dot_glow: (255, 132, 24),
            tip_bg: (30, 28, 26, 0.96),
            tip_border: (255, 148, 36, 0.64),
            tip_fg: (248, 244, 236, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::RealisticWaterDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::CrystalWater,
            bg_top: (22, 134, 176),
            bg_mid: (12, 92, 136),
            bg_bot: (8, 56, 94),
            bg_alpha_bias: 0.84,
            rim_outer: (192, 250, 255, 0.84),
            rim_inner: (238, 254, 255, 0.44),
            divider: (174, 242, 255, 0.38),
            dot_active: (182, 254, 255),
            dot_idle: (116, 224, 248),
            dot_glow: (64, 232, 255),
            tip_bg: (10, 56, 88, 0.94),
            tip_border: (166, 244, 255, 0.72),
            tip_fg: (242, 254, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::RainWindowDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::RainWindowGlass,
            bg_top: (34, 48, 66),
            bg_mid: (22, 34, 50),
            bg_bot: (14, 22, 34),
            bg_alpha_bias: 0.86,
            rim_outer: (186, 218, 246, 0.68),
            rim_inner: (226, 242, 255, 0.30),
            divider: (172, 206, 236, 0.32),
            dot_active: (164, 218, 255),
            dot_idle: (146, 176, 206),
            dot_glow: (126, 192, 246),
            tip_bg: (16, 24, 38, 0.94),
            tip_border: (172, 212, 244, 0.60),
            tip_fg: (238, 246, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::OceanTideDock => DockVisualSpec {
            layout: DockLayoutKind::FullEdgeTaskbar,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::OceanTideFoam,
            bg_top: (18, 78, 108),
            bg_mid: (11, 52, 80),
            bg_bot: (7, 30, 52),
            bg_alpha_bias: 0.90,
            rim_outer: (210, 248, 246, 0.74),
            rim_inner: (142, 236, 232, 0.34),
            divider: (174, 236, 236, 0.34),
            dot_active: (166, 250, 242),
            dot_idle: (112, 206, 212),
            dot_glow: (86, 226, 222),
            tip_bg: (8, 36, 56, 0.95),
            tip_border: (172, 240, 238, 0.66),
            tip_fg: (242, 252, 252, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::ZenCalmMistDock => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::ZenCalmMist,
            bg_top: (48, 64, 60),
            bg_mid: (36, 48, 46),
            bg_bot: (28, 38, 38),
            bg_alpha_bias: 0.88,
            rim_outer: (204, 224, 214, 0.58),
            rim_inner: (238, 246, 242, 0.24),
            divider: (192, 214, 204, 0.30),
            dot_active: (196, 232, 214),
            dot_idle: (152, 180, 170),
            dot_glow: (164, 210, 192),
            tip_bg: (30, 42, 40, 0.94),
            tip_border: (196, 218, 208, 0.52),
            tip_fg: (242, 248, 244, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::CalmKoiPondDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::TranquilKoiPond,
            bg_top: (20, 62, 56),
            bg_mid: (13, 44, 42),
            bg_bot: (9, 28, 30),
            bg_alpha_bias: 0.90,
            rim_outer: (162, 216, 198, 0.66),
            rim_inner: (248, 174, 118, 0.24),
            divider: (154, 206, 190, 0.32),
            dot_active: (250, 148, 86),
            dot_idle: (166, 212, 196),
            dot_glow: (248, 154, 92),
            tip_bg: (12, 34, 34, 0.95),
            tip_border: (168, 218, 200, 0.58),
            tip_fg: (244, 250, 246, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::SunlitForestCanopyDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::ForestSunbeams,
            bg_top: (38, 60, 38),
            bg_mid: (26, 44, 28),
            bg_bot: (18, 30, 20),
            bg_alpha_bias: 0.91,
            rim_outer: (208, 220, 152, 0.64),
            rim_inner: (248, 238, 174, 0.28),
            divider: (186, 204, 146, 0.34),
            dot_active: (244, 224, 128),
            dot_idle: (166, 194, 144),
            dot_glow: (232, 214, 122),
            tip_bg: (20, 34, 22, 0.95),
            tip_border: (204, 218, 148, 0.56),
            tip_fg: (246, 250, 236, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::CarraraMarbleDock => DockVisualSpec {
            layout: DockLayoutKind::InlineMorphRail,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::Diamond,
            art: DockArtLayer::CarraraMarble,
            bg_top: (248, 246, 242),
            bg_mid: (238, 235, 230),
            bg_bot: (224, 220, 214),
            bg_alpha_bias: 0.96,
            rim_outer: (196, 162, 92, 0.78),
            rim_inner: (255, 255, 255, 0.65),
            divider: (176, 154, 108, 0.42),
            dot_active: (186, 142, 62),
            dot_idle: (116, 114, 110),
            dot_glow: (206, 166, 86),
            tip_bg: (248, 246, 242, 0.96),
            tip_border: (192, 158, 92, 0.72),
            tip_fg: (32, 32, 36, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::WarmWalnutDeskDock => DockVisualSpec {
            layout: DockLayoutKind::FullEdgeTaskbar,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::OiledWalnutWood,
            bg_top: (84, 50, 30),
            bg_mid: (62, 36, 21),
            bg_bot: (42, 24, 13),
            bg_alpha_bias: 0.97,
            rim_outer: (212, 168, 98, 0.72),
            rim_inner: (246, 212, 152, 0.24),
            divider: (206, 164, 98, 0.40),
            dot_active: (232, 184, 98),
            dot_idle: (194, 166, 132),
            dot_glow: (224, 174, 88),
            tip_bg: (38, 22, 13, 0.96),
            tip_border: (212, 168, 98, 0.68),
            tip_fg: (250, 240, 224, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: true,
        },
        TaskbarTheme::FrostedGlacierIceDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Chamfer,
            indicator: DockIndicatorStyle::Star4,
            art: DockArtLayer::GlacierCrystalIce,
            bg_top: (64, 118, 152),
            bg_mid: (38, 82, 114),
            bg_bot: (22, 54, 82),
            bg_alpha_bias: 0.84,
            rim_outer: (224, 248, 255, 0.86),
            rim_inner: (255, 255, 255, 0.48),
            divider: (206, 242, 255, 0.42),
            dot_active: (226, 250, 255),
            dot_idle: (152, 216, 244),
            dot_glow: (144, 228, 255),
            tip_bg: (22, 52, 78, 0.94),
            tip_border: (214, 246, 255, 0.74),
            tip_fg: (244, 252, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::SilkLinenCalmDock => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::WarmLinenDusk,
            bg_top: (242, 234, 222),
            bg_mid: (230, 220, 206),
            bg_bot: (216, 205, 190),
            bg_alpha_bias: 0.95,
            rim_outer: (184, 158, 132, 0.74),
            rim_inner: (255, 252, 246, 0.62),
            divider: (174, 150, 126, 0.42),
            dot_active: (168, 116, 78),
            dot_idle: (134, 118, 102),
            dot_glow: (188, 138, 98),
            tip_bg: (244, 238, 228, 0.96),
            tip_border: (182, 154, 128, 0.68),
            tip_fg: (44, 36, 30, 0.98),
            ambient_animated: true,
            light_mode_paper: true,
            mechanical_lift: false,
        },
        TaskbarTheme::AbyssalTrenchDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::AbyssalTrench,
            bg_top: (8, 28, 48),
            bg_mid: (4, 18, 32),
            bg_bot: (2, 11, 20),
            bg_alpha_bias: 0.94,
            rim_outer: (0, 255, 204, 0.86),
            rim_inner: (0, 114, 187, 0.45),
            divider: (0, 255, 204, 0.34),
            dot_active: (0, 255, 204),
            dot_idle: (0, 114, 187),
            dot_glow: (0, 255, 204),
            tip_bg: (4, 16, 28, 0.96),
            tip_border: (0, 255, 204, 0.72),
            tip_fg: (224, 255, 248, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::GoldenHourHorizonDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::GoldenHourHorizon,
            bg_top: (78, 52, 46),
            bg_mid: (62, 34, 48),
            bg_bot: (43, 9, 56),
            bg_alpha_bias: 0.92,
            rim_outer: (255, 209, 102, 0.88),
            rim_inner: (255, 227, 216, 0.42),
            divider: (255, 209, 102, 0.38),
            dot_active: (255, 209, 102),
            dot_idle: (255, 158, 0),
            dot_glow: (255, 158, 0),
            tip_bg: (48, 24, 42, 0.95),
            tip_border: (255, 209, 102, 0.75),
            tip_fg: (255, 227, 216, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        // ── Live & Crystal Folder Super-Dock Specs (8 curated themes) ──
        TaskbarTheme::AutumnCrystal => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::CleanFrost,
            bg_top: (22, 18, 16),
            bg_mid: (14, 12, 11),
            bg_bot: (10, 8, 8),
            bg_alpha_bias: 0.08,
            rim_outer: (245, 166, 66, 0.92),
            rim_inner: (255, 240, 214, 0.34),
            divider: (245, 166, 66, 0.38),
            dot_active: (245, 166, 66),
            dot_idle: (214, 174, 128),
            dot_glow: (248, 168, 62),
            tip_bg: (20, 16, 14, 0.92),
            tip_border: (245, 166, 66, 0.72),
            tip_fg: (255, 244, 228, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::WallpaperGlass => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::Quartz,
            bg_top: (38, 44, 58),
            bg_mid: (26, 32, 44),
            bg_bot: (18, 22, 32),
            bg_alpha_bias: 0.72,
            rim_outer: (218, 236, 255, 0.72),
            rim_inner: (255, 255, 255, 0.28),
            divider: (220, 236, 255, 0.30),
            dot_active: (132, 214, 255),
            dot_idle: (190, 208, 232),
            dot_glow: (116, 202, 255),
            tip_bg: (20, 26, 36, 0.92),
            tip_border: (210, 232, 255, 0.42),
            tip_fg: (245, 250, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::FrostedSplit => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::Quartz,
            bg_top: (46, 54, 68),
            bg_mid: (32, 38, 50),
            bg_bot: (22, 27, 38),
            bg_alpha_bias: 0.80,
            rim_outer: (220, 234, 252, 0.74),
            rim_inner: (255, 255, 255, 0.30),
            divider: (210, 226, 246, 0.30),
            dot_active: (156, 224, 255),
            dot_idle: (192, 206, 226),
            dot_glow: (130, 210, 255),
            tip_bg: (22, 28, 38, 0.94),
            tip_border: (206, 226, 250, 0.50),
            tip_fg: (246, 250, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::AuroraBorealis => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::AuroraSilk,
            bg_top: (18, 42, 46),
            bg_mid: (14, 28, 44),
            bg_bot: (16, 18, 36),
            bg_alpha_bias: 0.86,
            rim_outer: (92, 244, 198, 0.82),
            rim_inner: (164, 128, 255, 0.40),
            divider: (92, 244, 198, 0.34),
            dot_active: (92, 244, 198),
            dot_idle: (154, 134, 240),
            dot_glow: (72, 236, 188),
            tip_bg: (12, 22, 34, 0.95),
            tip_border: (92, 244, 198, 0.62),
            tip_fg: (234, 255, 248, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::CyberNeonDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Chamfer,
            indicator: DockIndicatorStyle::Diamond,
            art: DockArtLayer::CyberHud,
            bg_top: (22, 16, 40),
            bg_mid: (14, 12, 28),
            bg_bot: (10, 8, 22),
            bg_alpha_bias: 0.90,
            rim_outer: (0, 238, 255, 0.88),
            rim_inner: (255, 48, 178, 0.44),
            divider: (0, 238, 255, 0.38),
            dot_active: (0, 238, 255),
            dot_idle: (255, 68, 186),
            dot_glow: (0, 238, 255),
            tip_bg: (12, 10, 24, 0.96),
            tip_border: (0, 238, 255, 0.72),
            tip_fg: (232, 252, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::SunsetEmber => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::EmberSpark,
            art: DockArtLayer::GoldenHourHorizon,
            bg_top: (64, 34, 32),
            bg_mid: (44, 22, 30),
            bg_bot: (28, 12, 24),
            bg_alpha_bias: 0.86,
            rim_outer: (255, 166, 76, 0.86),
            rim_inner: (255, 106, 124, 0.40),
            divider: (255, 166, 76, 0.36),
            dot_active: (255, 178, 84),
            dot_idle: (242, 118, 92),
            dot_glow: (255, 146, 62),
            tip_bg: (34, 16, 22, 0.95),
            tip_border: (255, 166, 76, 0.68),
            tip_fg: (255, 238, 224, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::LiquidChrome => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::LiquidChrome,
            bg_top: (64, 70, 82),
            bg_mid: (40, 46, 56),
            bg_bot: (24, 28, 36),
            bg_alpha_bias: 0.88,
            rim_outer: (234, 242, 252, 0.88),
            rim_inner: (180, 198, 222, 0.42),
            divider: (220, 232, 246, 0.38),
            dot_active: (240, 248, 255),
            dot_idle: (174, 188, 208),
            dot_glow: (210, 230, 255),
            tip_bg: (24, 28, 36, 0.95),
            tip_border: (224, 236, 250, 0.66),
            tip_fg: (248, 252, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::StarlightMinimal => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::Star4,
            art: DockArtLayer::StarfieldWarp,
            bg_top: (20, 24, 38),
            bg_mid: (13, 16, 28),
            bg_bot: (8, 10, 18),
            bg_alpha_bias: 0.84,
            rim_outer: (186, 212, 255, 0.66),
            rim_inner: (238, 244, 255, 0.24),
            divider: (186, 212, 255, 0.28),
            dot_active: (218, 236, 255),
            dot_idle: (146, 166, 206),
            dot_glow: (182, 212, 255),
            tip_bg: (12, 15, 24, 0.94),
            tip_border: (186, 212, 255, 0.54),
            tip_fg: (242, 248, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        // ── OS & Iconic Docks Folder Super-Dock Specs (6 curated themes) ──
        TaskbarTheme::CupertinoDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::Quartz,
            bg_top: (56, 62, 74),
            bg_mid: (38, 44, 54),
            bg_bot: (28, 32, 42),
            bg_alpha_bias: 0.78,
            rim_outer: (236, 242, 252, 0.70),
            rim_inner: (255, 255, 255, 0.30),
            divider: (255, 255, 255, 0.30),
            dot_active: (255, 255, 255),
            dot_idle: (202, 212, 226),
            dot_glow: (224, 236, 255),
            tip_bg: (26, 30, 38, 0.94),
            tip_border: (230, 238, 250, 0.44),
            tip_fg: (248, 250, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::DynamicIslandDock => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::PillBar,
            art: DockArtLayer::IslandTelemetry,
            bg_top: (16, 18, 22),
            bg_mid: (10, 12, 15),
            bg_bot: (6, 7, 10),
            bg_alpha_bias: 0.96,
            rim_outer: (146, 162, 188, 0.56),
            rim_inner: (255, 255, 255, 0.18),
            divider: (180, 194, 214, 0.26),
            dot_active: (255, 255, 255),
            dot_idle: (148, 160, 178),
            dot_glow: (126, 212, 255),
            tip_bg: (8, 10, 14, 0.97),
            tip_border: (156, 172, 196, 0.50),
            tip_fg: (248, 250, 255, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::FrutigerAero7 => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::AquaOrb,
            art: DockArtLayer::AquaReflect,
            bg_top: (42, 118, 174),
            bg_mid: (24, 84, 138),
            bg_bot: (14, 52, 98),
            bg_alpha_bias: 0.84,
            rim_outer: (186, 240, 255, 0.88),
            rim_inner: (255, 255, 255, 0.48),
            divider: (196, 242, 255, 0.42),
            dot_active: (168, 246, 255),
            dot_idle: (114, 206, 242),
            dot_glow: (132, 236, 255),
            tip_bg: (16, 54, 92, 0.94),
            tip_border: (176, 238, 255, 0.72),
            tip_fg: (242, 252, 255, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::UnixPolybar => DockVisualSpec {
            layout: DockLayoutKind::MultiIslandBar,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::SquareStamp,
            art: DockArtLayer::SlateTiles,
            bg_top: (32, 36, 44),
            bg_mid: (24, 28, 34),
            bg_bot: (18, 22, 28),
            bg_alpha_bias: 0.94,
            rim_outer: (102, 217, 239, 0.76),
            rim_inner: (255, 255, 255, 0.14),
            divider: (102, 217, 239, 0.34),
            dot_active: (102, 217, 239),
            dot_idle: (138, 152, 170),
            dot_glow: (102, 217, 239),
            tip_bg: (20, 24, 30, 0.96),
            tip_border: (102, 217, 239, 0.66),
            tip_fg: (236, 244, 250, 0.98),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::CyberArasakaDeck => DockVisualSpec {
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Chamfer,
            indicator: DockIndicatorStyle::Diamond,
            art: DockArtLayer::CyberHud,
            bg_top: (34, 14, 18),
            bg_mid: (22, 10, 14),
            bg_bot: (14, 6, 10),
            bg_alpha_bias: 0.94,
            rim_outer: (255, 58, 76, 0.90),
            rim_inner: (255, 198, 64, 0.42),
            divider: (255, 58, 76, 0.40),
            dot_active: (255, 64, 82),
            dot_idle: (255, 186, 68),
            dot_glow: (255, 58, 76),
            tip_bg: (20, 8, 12, 0.97),
            tip_border: (255, 58, 76, 0.78),
            tip_fg: (255, 238, 240, 0.98),
            ambient_animated: true,
            light_mode_paper: false,
            mechanical_lift: false,
        },
        TaskbarTheme::Retro95Classic => DockVisualSpec {
            layout: DockLayoutKind::FullEdgeTaskbar,
            shape: DockShelfShape::Tile,
            indicator: DockIndicatorStyle::SquareStamp,
            art: DockArtLayer::PaperHalftone,
            bg_top: (212, 208, 200),
            bg_mid: (196, 192, 184),
            bg_bot: (176, 172, 164),
            bg_alpha_bias: 0.98,
            rim_outer: (248, 248, 248, 0.92),
            rim_inner: (128, 128, 128, 0.85),
            divider: (128, 128, 128, 0.75),
            dot_active: (0, 0, 128),
            dot_idle: (64, 64, 72),
            dot_glow: (0, 84, 227),
            tip_bg: (255, 255, 225, 0.98),
            tip_border: (32, 32, 32, 0.90),
            tip_fg: (16, 16, 16, 0.98),
            ambient_animated: false,
            light_mode_paper: true,
            mechanical_lift: true,
        },
        // Interactive Hover FX, Kinetic FX & Music Visualizer Super-Dock palettes
        TaskbarTheme::HoverInferno => native_fx_dock_spec(
            DockIndicatorStyle::EmberSpark,
            DockArtLayer::ObsidianMagma,
            (26, 12, 10),
            (18, 9, 8),
            (12, 6, 5),
            (255, 118, 34),
            (255, 144, 52),
            (255, 242, 224),
            true,
        ),
        TaskbarTheme::HoverSnowfall => native_fx_dock_spec(
            DockIndicatorStyle::CircleDot,
            DockArtLayer::ZenCalmMist,
            (14, 24, 38),
            (11, 20, 32),
            (10, 16, 26),
            (120, 212, 255),
            (158, 224, 255),
            (242, 250, 255),
            true,
        ),
        TaskbarTheme::HoverWaterRipples => native_fx_dock_spec(
            DockIndicatorStyle::AquaOrb,
            DockArtLayer::CrystalWater,
            (10, 24, 34),
            (8, 20, 29),
            (6, 16, 24),
            (46, 222, 240),
            (86, 236, 248),
            (232, 252, 255),
            true,
        ),
        TaskbarTheme::HoverSakuraWind => native_fx_dock_spec(
            DockIndicatorStyle::Diamond,
            DockArtLayer::SakuraPetals,
            (26, 14, 22),
            (22, 12, 19),
            (18, 10, 16),
            (255, 138, 180),
            (255, 162, 200),
            (255, 242, 248),
            true,
        ),
        TaskbarTheme::HoverNebulaStardust => native_fx_dock_spec(
            DockIndicatorStyle::Star4,
            DockArtLayer::StarfieldWarp,
            (14, 12, 28),
            (11, 10, 24),
            (9, 8, 20),
            (152, 126, 255),
            (158, 144, 255),
            (242, 244, 255),
            true,
        ),
        TaskbarTheme::HoverNeonPlasma => native_fx_dock_spec(
            DockIndicatorStyle::PhosphorCaret,
            DockArtLayer::PrismSpectral,
            (16, 10, 30),
            (13, 9, 26),
            (10, 8, 22),
            (64, 240, 255),
            (96, 238, 255),
            (240, 250, 255),
            true,
        ),
        TaskbarTheme::KineticCupertinoWave => native_fx_dock_spec(
            DockIndicatorStyle::CircleDot,
            DockArtLayer::AquaReflect,
            (28, 34, 48),
            (22, 27, 39),
            (16, 20, 30),
            (184, 220, 255),
            (224, 238, 255),
            (245, 248, 255),
            true,
        ),
        TaskbarTheme::KineticLiquidMercury => native_fx_dock_spec(
            DockIndicatorStyle::PillBar,
            DockArtLayer::LiquidChrome,
            (24, 28, 34),
            (18, 21, 26),
            (12, 14, 18),
            (214, 228, 244),
            (236, 244, 252),
            (248, 252, 255),
            true,
        ),
        TaskbarTheme::KineticHydroChamber => native_fx_dock_spec(
            DockIndicatorStyle::AquaOrb,
            DockArtLayer::CrystalWater,
            (10, 34, 48),
            (9, 27, 40),
            (8, 20, 32),
            (48, 228, 244),
            (124, 244, 255),
            (238, 253, 255),
            true,
        ),
        TaskbarTheme::KineticQuantumCollider => native_fx_dock_spec(
            DockIndicatorStyle::GeometricMixed,
            DockArtLayer::PrismSpectral,
            (14, 12, 30),
            (11, 10, 25),
            (8, 8, 20),
            (56, 226, 255),
            (118, 236, 255),
            (244, 248, 255),
            true,
        ),
        TaskbarTheme::KineticBiolumAbyss => native_fx_dock_spec(
            DockIndicatorStyle::AquaOrb,
            DockArtLayer::BiolumTendrils,
            (6, 16, 30),
            (5, 13, 26),
            (4, 10, 22),
            (20, 241, 217),
            (64, 244, 228),
            (236, 254, 252),
            true,
        ),
        TaskbarTheme::KineticSynthTrampoline => native_fx_dock_spec(
            DockIndicatorStyle::PillBar,
            DockArtLayer::VaporGrid,
            (22, 8, 36),
            (17, 7, 30),
            (12, 6, 24),
            (255, 52, 168),
            (255, 86, 194),
            (255, 240, 252),
            true,
        ),
        TaskbarTheme::LiveMusicBars => native_fx_dock_spec(
            DockIndicatorStyle::PillBar,
            DockArtLayer::CyberHud,
            (14, 16, 36),
            (11, 12, 30),
            (8, 9, 24),
            (0, 232, 255),
            (0, 232, 255),
            (238, 252, 255),
            true,
        ),
        TaskbarTheme::NeonWave => native_fx_dock_spec(
            DockIndicatorStyle::PillBar,
            DockArtLayer::VaporGrid,
            (28, 12, 34),
            (22, 9, 28),
            (16, 7, 22),
            (255, 56, 168),
            (255, 92, 174),
            (255, 242, 250),
            true,
        ),
        TaskbarTheme::PureClearPulse => native_fx_dock_spec(
            DockIndicatorStyle::AquaOrb,
            DockArtLayer::CrystalWater,
            (12, 30, 38),
            (10, 24, 32),
            (8, 18, 26),
            (76, 240, 222),
            (192, 250, 255),
            (244, 254, 255),
            true,
        ),
        TaskbarTheme::MirrorBeatPill => native_fx_dock_spec(
            DockIndicatorStyle::CircleDot,
            DockArtLayer::LiquidChrome,
            (18, 20, 38),
            (14, 16, 31),
            (10, 12, 24),
            (122, 134, 255),
            (206, 220, 248),
            (246, 249, 255),
            true,
        ),
        TaskbarTheme::BassPulseSplit => native_fx_dock_spec(
            DockIndicatorStyle::PillBar,
            DockArtLayer::PhosphorCrt,
            (16, 20, 18),
            (13, 16, 14),
            (10, 12, 11),
            (140, 255, 58),
            (152, 255, 76),
            (244, 255, 238),
            true,
        ),
        TaskbarTheme::VuPeakStudio => native_fx_dock_spec(
            DockIndicatorStyle::SquareStamp,
            DockArtLayer::PhosphorCrt,
            (14, 18, 18),
            (11, 14, 14),
            (8, 10, 11),
            (52, 232, 108),
            (68, 232, 126),
            (244, 254, 248),
            true,
        ),
        _ => DockVisualSpec {
            // QuartzShellDock (authentic floating curved shelf + parabolic wave)
            layout: DockLayoutKind::FishEyeShelf,
            shape: DockShelfShape::Pill,
            indicator: DockIndicatorStyle::CircleDot,
            art: DockArtLayer::Quartz,
            bg_top: (34, 40, 52),
            bg_mid: (24, 30, 42),
            bg_bot: (18, 22, 32),
            bg_alpha_bias: 0.82,
            rim_outer: (206, 228, 252, 0.55),
            rim_inner: (255, 255, 255, 0.22),
            divider: (255, 255, 255, 0.24),
            dot_active: (255, 255, 255),
            dot_idle: (218, 228, 242),
            dot_glow: (206, 228, 252),
            tip_bg: (16, 20, 28, 0.92),
            tip_border: (255, 255, 255, 0.22),
            tip_fg: (246, 250, 255, 0.96),
            ambient_animated: false,
            light_mode_paper: false,
            mechanical_lift: false,
        },
    }
}

#[inline]
pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

unsafe fn create_grad_rt(
    rt: &ID2D1RenderTarget,
    start: Vector2,
    end: Vector2,
    stops: &[D2D1_GRADIENT_STOP],
) -> Option<ID2D1LinearGradientBrush> {
    let col = rt
        .CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: start,
        endPoint: end,
    };
    rt.CreateLinearGradientBrush(&props, None, &col).ok()
}

unsafe fn create_grad(
    rt: &ID2D1DCRenderTarget,
    start: Vector2,
    end: Vector2,
    stops: &[D2D1_GRADIENT_STOP],
) -> Option<ID2D1LinearGradientBrush> {
    create_grad_rt(rt, start, end, stops)
}

unsafe fn create_radial_grad_rt(
    rt: &ID2D1RenderTarget,
    center: Vector2,
    offset: Vector2,
    rx: f32,
    ry: f32,
    stops: &[D2D1_GRADIENT_STOP],
) -> Option<ID2D1RadialGradientBrush> {
    let col = rt
        .CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center,
        gradientOriginOffset: offset,
        radiusX: rx.max(1.0),
        radiusY: ry.max(1.0),
    };
    rt.CreateRadialGradientBrush(&props, None, &col).ok()
}

unsafe fn create_radial_grad(
    rt: &ID2D1DCRenderTarget,
    center: Vector2,
    offset: Vector2,
    rx: f32,
    ry: f32,
    stops: &[D2D1_GRADIENT_STOP],
) -> Option<ID2D1RadialGradientBrush> {
    create_radial_grad_rt(rt, center, offset, rx, ry, stops)
}

/// Active screen-aligned Gaussian-blurred desktop wallpaper backdrop bound during a dock paint pass.
#[derive(Clone)]
pub struct DockBackdropCtx {
    pub bmp: ID2D1Bitmap,
    pub bmp_w: f32,
    pub bmp_h: f32,
    pub mon_left: f32,
    pub mon_top: f32,
    pub mon_w: f32,
    pub mon_h: f32,
    pub canvas_left: f32,
    pub canvas_top: f32,
}

/// Active wallpaper harmony tint bound during a dock paint pass when `cfg.tb_match_wallpaper` is ON:
/// `(primary_accent, secondary_accent, edge_glass_rgb)`.
pub type DockWallpaperTint = ((u8, u8, u8), (u8, u8, u8), (u8, u8, u8));

thread_local! {
    static ACTIVE_DOCK_BACKDROP: RefCell<Option<DockBackdropCtx>> = const { RefCell::new(None) };
    static ACTIVE_LIVE_HW_BLUR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ACTIVE_DOCK_TINT_ALPHA: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) };
    static ACTIVE_DOCK_CARD_ALPHA: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
    static ACTIVE_DOCK_WP_TINT: std::cell::Cell<Option<DockWallpaperTint>> = const { std::cell::Cell::new(None) };
}

pub struct DockBackdropGuard;

impl Drop for DockBackdropGuard {
    fn drop(&mut self) {
        ACTIVE_DOCK_BACKDROP.with(|c| {
            if let Ok(mut b) = c.try_borrow_mut() {
                *b = None;
            }
        });
        ACTIVE_LIVE_HW_BLUR.with(|c| c.set(false));
        ACTIVE_DOCK_TINT_ALPHA.with(|c| c.set(None));
        ACTIVE_DOCK_CARD_ALPHA.with(|c| c.set(1.0));
        ACTIVE_DOCK_WP_TINT.with(|c| c.set(None));
    }
}

#[allow(dead_code)]
pub fn bind_active_dock_backdrop(ctx: Option<DockBackdropCtx>) -> DockBackdropGuard {
    bind_active_dock_backdrop_ex(ctx, false)
}

#[allow(dead_code)]
pub fn bind_active_dock_backdrop_ex(
    ctx: Option<DockBackdropCtx>,
    live_hw_blur: bool,
) -> DockBackdropGuard {
    ACTIVE_DOCK_BACKDROP.with(|c| {
        if let Ok(mut b) = c.try_borrow_mut() {
            *b = ctx;
        }
    });
    ACTIVE_LIVE_HW_BLUR.with(|c| c.set(live_hw_blur));
    ACTIVE_DOCK_TINT_ALPHA.with(|c| c.set(None));
    ACTIVE_DOCK_CARD_ALPHA.with(|c| c.set(1.0));
    ACTIVE_DOCK_WP_TINT.with(|c| c.set(None));
    DockBackdropGuard
}

#[allow(dead_code)]
pub fn bind_active_dock_backdrop_with_alpha(
    ctx: Option<DockBackdropCtx>,
    live_hw_blur: bool,
    tint_alpha: u8,
) -> DockBackdropGuard {
    bind_active_dock_backdrop_full(ctx, live_hw_blur, tint_alpha, 100)
}

pub fn bind_active_dock_backdrop_full(
    ctx: Option<DockBackdropCtx>,
    live_hw_blur: bool,
    tint_alpha: u8,
    card_opacity_pct: u8,
) -> DockBackdropGuard {
    bind_active_dock_backdrop_wp(ctx, live_hw_blur, tint_alpha, card_opacity_pct, None)
}

pub fn bind_active_dock_backdrop_wp(
    ctx: Option<DockBackdropCtx>,
    live_hw_blur: bool,
    tint_alpha: u8,
    card_opacity_pct: u8,
    wp_tint: Option<DockWallpaperTint>,
) -> DockBackdropGuard {
    ACTIVE_DOCK_BACKDROP.with(|c| {
        if let Ok(mut b) = c.try_borrow_mut() {
            *b = ctx;
        }
    });
    ACTIVE_LIVE_HW_BLUR.with(|c| c.set(live_hw_blur));
    ACTIVE_DOCK_TINT_ALPHA.with(|c| c.set(Some(tint_alpha)));
    ACTIVE_DOCK_CARD_ALPHA.with(|c| c.set((card_opacity_pct.min(100) as f32) / 100.0));
    ACTIVE_DOCK_WP_TINT.with(|c| c.set(wp_tint));
    DockBackdropGuard
}

#[inline]
pub fn active_dock_wp_tint() -> Option<DockWallpaperTint> {
    ACTIVE_DOCK_WP_TINT.with(|c| c.get())
}

#[inline]
pub fn is_live_hw_blur_active() -> bool {
    ACTIVE_LIVE_HW_BLUR.with(|c| c.get())
}

#[inline]
pub fn has_active_dock_backdrop() -> bool {
    ACTIVE_DOCK_BACKDROP.with(|c| c.try_borrow().map(|b| b.is_some()).unwrap_or(false))
}

#[inline]
pub fn active_dock_tint_alpha_for(theme: TaskbarTheme) -> u8 {
    ACTIVE_DOCK_TINT_ALPHA
        .with(|c| c.get())
        .unwrap_or_else(|| theme.preview_preset().2)
}

#[inline]
pub fn active_dock_card_alpha() -> f32 {
    ACTIVE_DOCK_CARD_ALPHA.with(|c| c.get()).clamp(0.0, 1.0)
}

/// Scales a dock glass/plate/keycap alpha smoothly across `0..=255` `tint_alpha` while
/// returning the exact curated `default_a` whenever `tint_alpha` matches the theme's preset.
#[inline]
pub fn scale_dock_theme_alpha(
    theme: TaskbarTheme,
    default_a: f32,
    tint_alpha: u8,
    min_a: f32,
    max_a: f32,
) -> f32 {
    let lo = min_a.min(max_a);
    let hi = max_a.max(min_a);
    let def = default_a.clamp(lo, hi);
    let ref_u8 = theme.preview_preset().2.clamp(16, 239);
    if tint_alpha == ref_u8 {
        def
    } else if tint_alpha < ref_u8 {
        let k = (tint_alpha as f32 / ref_u8 as f32).clamp(0.0, 1.0);
        (lo + (def - lo) * k).clamp(lo, hi)
    } else {
        let k = ((tint_alpha - ref_u8) as f32 / (255 - ref_u8) as f32).clamp(0.0, 1.0);
        (def + (hi - def) * k).clamp(lo, hi)
    }
}

/// Computes the screen-aligned source sub-rectangle inside the cached blurred monitor wallpaper,
/// optionally applying convex optical lens magnification (`lens_zoom < 1.0`, e.g. `0.86`) so
/// Apple OS26 Liquid Glass keycaps & stadium pills bend the background like real curved glass.
fn backdrop_src_rect(ctx: &DockBackdropCtx, local_r: D2D_RECT_F, lens_zoom: f32) -> D2D_RECT_F {
    let mw = ctx.mon_w.max(1.0);
    let mh = ctx.mon_h.max(1.0);
    let mut u0 = (ctx.canvas_left + local_r.left - ctx.mon_left) / mw;
    let mut v0 = (ctx.canvas_top + local_r.top - ctx.mon_top) / mh;
    let mut u1 = (ctx.canvas_left + local_r.right - ctx.mon_left) / mw;
    let mut v1 = (ctx.canvas_top + local_r.bottom - ctx.mon_top) / mh;
    if lens_zoom > 0.4 && lens_zoom < 0.999 {
        let cu = (u0 + u1) * 0.5;
        let cv = (v0 + v1) * 0.5;
        let hu = (u1 - u0) * 0.5 * lens_zoom;
        let hv = (v1 - v0) * 0.5 * lens_zoom;
        u0 = cu - hu;
        u1 = cu + hu;
        v0 = cv - hv;
        v1 = cv + hv;
    }
    let sl = (u0 * ctx.bmp_w).clamp(0.0, (ctx.bmp_w - 2.0).max(0.0));
    let st = (v0 * ctx.bmp_h).clamp(0.0, (ctx.bmp_h - 2.0).max(0.0));
    let sr = (u1 * ctx.bmp_w).clamp(sl + 1.0, ctx.bmp_w);
    let sb = (v1 * ctx.bmp_h).clamp(st + 1.0, ctx.bmp_h);
    D2D_RECT_F {
        left: sl,
        top: st,
        right: sr,
        bottom: sb,
    }
}

/// Blits the screen-aligned Gaussian-blurred desktop wallpaper clipped smoothly inside a rounded rect.
/// When live Windows 11 `Windows.UI.Composition` GPU Host Backdrop Blur is active underneath this
/// window, returns `true` directly without painting an opaque wallpaper stamp so live open windows
/// and live video wallpapers gleam cleanly through the optical glass at 120Hz.
pub unsafe fn draw_backdrop_blurred_rrect(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    r: D2D_RECT_F,
    rad: f32,
    lens_zoom: f32,
    opacity: f32,
) -> bool {
    if is_live_hw_blur_active() {
        return true;
    }
    let ctx_opt = ACTIVE_DOCK_BACKDROP.with(|c| c.try_borrow().ok().and_then(|g| g.clone()));
    let Some(ctx) = ctx_opt else {
        return false;
    };
    let src = backdrop_src_rect(&ctx, r, lens_zoom);
    if rad > 0.5 {
        if let Some(f) = d2d {
            let rr = D2D1_ROUNDED_RECT {
                rect: r,
                radiusX: rad,
                radiusY: rad,
            };
            if let Ok(geo) = f.CreateRoundedRectangleGeometry(&rr) {
                if let Ok(base_geo) = geo.cast::<ID2D1Geometry>() {
                    if let Ok(layer) = rt.CreateLayer(None) {
                        let params = D2D1_LAYER_PARAMETERS {
                            contentBounds: r,
                            geometricMask: std::mem::ManuallyDrop::new(Some(base_geo)),
                            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            maskTransform: Matrix3x2::identity(),
                            opacity: 1.0,
                            opacityBrush: std::mem::ManuallyDrop::new(None),
                            layerOptions: D2D1_LAYER_OPTIONS_NONE,
                        };
                        rt.PushLayer(&params, &layer);
                        rt.DrawBitmap(
                            &ctx.bmp,
                            Some(&r),
                            opacity.clamp(0.0, 1.0),
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            Some(&src),
                        );
                        rt.PopLayer();
                        std::mem::ManuallyDrop::into_inner(params.geometricMask);
                        return true;
                    }
                }
            }
        }
    }
    rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    rt.DrawBitmap(
        &ctx.bmp,
        Some(&r),
        opacity.clamp(0.0, 1.0),
        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        Some(&src),
    );
    rt.PopAxisAlignedClip();
    true
}

/// Blits the screen-aligned Gaussian-blurred desktop wallpaper clipped smoothly inside a circle/ellipse.
/// Yields cleanly to live Windows 11 GPU Host Backdrop Blur when active behind the window.
pub unsafe fn draw_backdrop_blurred_ellipse(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    lens_zoom: f32,
    opacity: f32,
) -> bool {
    if is_live_hw_blur_active() {
        return true;
    }
    let ctx_opt = ACTIVE_DOCK_BACKDROP.with(|c| c.try_borrow().ok().and_then(|g| g.clone()));
    let Some(ctx) = ctx_opt else {
        return false;
    };
    let r = D2D_RECT_F {
        left: cx - rx,
        top: cy - ry,
        right: cx + rx,
        bottom: cy + ry,
    };
    let src = backdrop_src_rect(&ctx, r, lens_zoom);
    let Some(f) = d2d else {
        return false;
    };
    let ell = D2D1_ELLIPSE {
        point: Vector2 { X: cx, Y: cy },
        radiusX: rx,
        radiusY: ry,
    };
    if let Ok(geo) = f.CreateEllipseGeometry(&ell) {
        if let Ok(base_geo) = geo.cast::<ID2D1Geometry>() {
            if let Ok(layer) = rt.CreateLayer(None) {
                let params = D2D1_LAYER_PARAMETERS {
                    contentBounds: r,
                    geometricMask: std::mem::ManuallyDrop::new(Some(base_geo)),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS_NONE,
                };
                rt.PushLayer(&params, &layer);
                rt.DrawBitmap(
                    &ctx.bmp,
                    Some(&r),
                    opacity.clamp(0.0, 1.0),
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    Some(&src),
                );
                rt.PopLayer();
                std::mem::ManuallyDrop::into_inner(params.geometricMask);
                return true;
            }
        }
    }
    false
}

/// Smooth 4-pass macOS Sequoia ambient + key + contact drop shadow beneath floating glass/tiles.
#[allow(dead_code)]
pub unsafe fn draw_macos_soft_shadow(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    rad: f32,
    is_circle: bool,
    is_light: bool,
    u: f32,
) {
    draw_macos_soft_shadow_alpha(rt, br, r, rad, is_circle, is_light, u, 1.0);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_macos_soft_shadow_rt(
    rt: &ID2D1RenderTarget,
    br: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    rad: f32,
    is_circle: bool,
    is_light: bool,
    u: f32,
    alpha_mul: f32,
) {
    let am = alpha_mul.clamp(0.0, 1.0);
    if am <= 0.01 {
        return;
    }
    let k = (if is_light { 0.62 } else { 1.0 }) * am;
    let passes = [
        (5.5 * u, 4.2 * u, 0.055 * k),
        (3.4 * u, 2.8 * u, 0.085 * k),
        (1.8 * u, 1.7 * u, 0.125 * k),
        (0.6 * u, 1.0 * u, 0.165 * k),
    ];
    let cx = (r.left + r.right) * 0.5;
    let cy = (r.top + r.bottom) * 0.5;
    let rx0 = (r.right - r.left) * 0.5;
    let ry0 = (r.bottom - r.top) * 0.5;
    for &(ex, dy, a) in &passes {
        br.SetColor(&rgba(0, 0, 0, a));
        if is_circle {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy + dy },
                    radiusX: rx0 + ex * 0.72,
                    radiusY: ry0 + ex * 0.72,
                },
                br,
            );
        } else {
            let sr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: r.left - ex * 0.68,
                    top: r.top - ex * 0.22 + dy,
                    right: r.right + ex * 0.68,
                    bottom: r.bottom + ex * 0.62 + dy,
                },
                radiusX: rad + ex * 0.40,
                radiusY: rad + ex * 0.40,
            };
            rt.FillRoundedRectangle(&sr, br);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_macos_soft_shadow_alpha(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    rad: f32,
    is_circle: bool,
    is_light: bool,
    u: f32,
    alpha_mul: f32,
) {
    draw_macos_soft_shadow_rt(rt, br, r, rad, is_circle, is_light, u, alpha_mul);
}

/// True Apple macOS Sequoia / Tahoe exterior floating drop shadow:
/// Uses `D2D1_COMBINE_MODE_EXCLUDE` so every diffused ambient & contact occlusion shadow ring is
/// painted STRICTLY OUTSIDE the glass pill — leaving the transparent glass interior 100% pure and
/// crystal-clear (zero muddy dark fog underneath transparent glass!).
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_macos_exterior_shadow(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    rad: f32,
    is_light: bool,
    u: f32,
    alpha_mul: f32,
) {
    let am = alpha_mul.clamp(0.0, 1.0);
    if am <= 0.01 {
        return;
    }
    let Some(f) = d2d else {
        draw_macos_soft_shadow_rt(rt, br, r, rad, false, is_light, u, am * 0.35);
        return;
    };
    let inner_rr = D2D1_ROUNDED_RECT {
        rect: r,
        radiusX: rad,
        radiusY: rad,
    };
    let Ok(inner_geo) = f.CreateRoundedRectangleGeometry(&inner_rr) else {
        return;
    };
    let k = (if is_light { 0.72 } else { 1.15 }) * am;
    // Multi-tiered Apple shadow stack: wide diffused ambient + medium lift + crisp contact shadow
    let passes = [
        (8.5 * u, 6.2 * u, 0.036 * k),
        (5.4 * u, 4.2 * u, 0.064 * k),
        (3.0 * u, 2.5 * u, 0.098 * k),
        (1.3 * u, 1.3 * u, 0.145 * k),
        (0.5 * u, 0.7 * u, 0.165 * k),
    ];
    for &(ex, dy, a) in &passes {
        let out_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: r.left - ex * 0.72,
                top: r.top - ex * 0.20 + dy,
                right: r.right + ex * 0.72,
                bottom: r.bottom + ex * 0.68 + dy,
            },
            radiusX: rad + ex * 0.42,
            radiusY: rad + ex * 0.42,
        };
        let Ok(out_geo) = f.CreateRoundedRectangleGeometry(&out_rr) else {
            continue;
        };
        let Ok(ring) = f.CreatePathGeometry() else {
            continue;
        };
        let Ok(sink) = ring.Open() else {
            continue;
        };
        let ok = out_geo
            .CombineWithGeometry(&inner_geo, D2D1_COMBINE_MODE_EXCLUDE, None, 0.25, &sink)
            .is_ok();
        let _ = sink.Close();
        if ok {
            br.SetColor(&rgba(0, 0, 0, a));
            rt.FillGeometry(&ring, br, None);
        }
    }
}

/// Photorealistic 5-stop vertical Fresnel optical glass rim (bright curved top catchlight,
/// translucent crystal sides, crisp secondary bottom bounce + subtle outer ambient edge).
#[allow(dead_code, clippy::too_many_arguments)]
pub unsafe fn draw_fresnel_glass_rim(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    rad: f32,
    is_circle: bool,
    is_light: bool,
    boost: f32,
    u: f32,
) {
    draw_fresnel_glass_rim_alpha(rt, br, r, rad, is_circle, is_light, boost, u, 1.0);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_fresnel_glass_rim_rt_tinted(
    rt: &ID2D1RenderTarget,
    br: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    rad: f32,
    is_circle: bool,
    is_light: bool,
    boost: f32,
    u: f32,
    alpha_mul: f32,
    prism_tint: Option<((u8, u8, u8), (u8, u8, u8))>,
) {
    let am = alpha_mul.clamp(0.0, 1.0);
    if am <= 0.01 {
        return;
    }
    // Delicate outer 0.8u ambient dark contour so glass stays crisp over bright daylight wallpapers
    let outer_a = (if is_light { 0.14 } else { 0.24 }) * am;
    br.SetColor(&rgba(0, 0, 0, outer_a));
    if is_circle {
        let cx = (r.left + r.right) * 0.5;
        let cy = (r.top + r.bottom) * 0.5;
        let rx = (r.right - r.left) * 0.5 + 0.6 * u;
        let ry = (r.bottom - r.top) * 0.5 + 0.6 * u;
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: rx,
                radiusY: ry,
            },
            br,
            0.85 * u,
            None,
        );
    } else {
        let out_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: r.left - 0.55 * u,
                top: r.top - 0.55 * u,
                right: r.right + 0.55 * u,
                bottom: r.bottom + 0.55 * u,
            },
            radiusX: rad + 0.55 * u,
            radiusY: rad + 0.55 * u,
        };
        rt.DrawRoundedRectangle(&out_rr, br, 0.85 * u, None);
    }

    let b = boost.clamp(0.7, 1.35);
    // Signature MacBook Tahoe / OS26 micro-prism chromatic Fresnel dispersion tucked inside curved glass bevel
    let inner_r = D2D_RECT_F {
        left: r.left + 1.05 * u,
        top: r.top + 1.05 * u,
        right: (r.right - 1.05 * u).max(r.left + 2.0 * u),
        bottom: (r.bottom - 1.05 * u).max(r.top + 2.0 * u),
    };
    let (p_hi, p_lo) = prism_tint.unwrap_or(if is_light {
        ((152, 224, 255), (255, 212, 238))
    } else {
        ((138, 218, 255), (245, 198, 232))
    });
    let prism_stops = if is_light {
        [
            D2D1_GRADIENT_STOP { position: 0.00, color: rgba(p_hi.0, p_hi.1, p_hi.2, (0.34 * b).min(0.65) * am) },
            D2D1_GRADIENT_STOP { position: 0.36, color: rgba(255, 255, 255, 0.0) },
            D2D1_GRADIENT_STOP { position: 0.68, color: rgba(255, 255, 255, 0.0) },
            D2D1_GRADIENT_STOP { position: 1.00, color: rgba(p_lo.0, p_lo.1, p_lo.2, (0.28 * b).min(0.55) * am) },
        ]
    } else {
        [
            D2D1_GRADIENT_STOP { position: 0.00, color: rgba(p_hi.0, p_hi.1, p_hi.2, (0.32 * b).min(0.58) * am) },
            D2D1_GRADIENT_STOP { position: 0.34, color: rgba(255, 255, 255, 0.0) },
            D2D1_GRADIENT_STOP { position: 0.66, color: rgba(255, 255, 255, 0.0) },
            D2D1_GRADIENT_STOP { position: 1.00, color: rgba(p_lo.0, p_lo.1, p_lo.2, (0.24 * b).min(0.48) * am) },
        ]
    };
    if let Some(pg) = create_grad_rt(
        rt,
        Vector2 { X: r.left, Y: r.top },
        Vector2 { X: r.right, Y: r.bottom },
        &prism_stops,
    ) {
        if is_circle {
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: ((r.right - r.left) * 0.5 - 1.05 * u).max(1.0),
                    radiusY: ((r.bottom - r.top) * 0.5 - 1.05 * u).max(1.0),
                },
                &pg,
                1.35 * u,
                None,
            );
        } else {
            let irr = D2D1_ROUNDED_RECT {
                rect: inner_r,
                radiusX: (rad - 1.05 * u).max(1.0),
                radiusY: (rad - 1.05 * u).max(1.0),
            };
            rt.DrawRoundedRectangle(&irr, &pg, 1.35 * u, None);
        }
    }

    let stops = if is_light {
        [
            D2D1_GRADIENT_STOP { position: 0.00, color: rgba(255, 255, 255, (0.98 * b).min(1.0) * am) },
            D2D1_GRADIENT_STOP { position: 0.20, color: rgba(255, 255, 255, (0.68 * b).min(1.0) * am) },
            D2D1_GRADIENT_STOP { position: 0.50, color: rgba(224, 240, 255, (0.34 * b).min(1.0) * am) },
            D2D1_GRADIENT_STOP { position: 0.80, color: rgba(242, 248, 255, (0.66 * b).min(1.0) * am) },
            D2D1_GRADIENT_STOP { position: 1.00, color: rgba(255, 255, 255, (0.92 * b).min(1.0) * am) },
        ]
    } else {
        [
            D2D1_GRADIENT_STOP { position: 0.00, color: rgba(255, 255, 255, (0.92 * b).min(1.0) * am) },
            D2D1_GRADIENT_STOP { position: 0.20, color: rgba(232, 246, 255, (0.38 * b).min(1.0) * am) },
            D2D1_GRADIENT_STOP { position: 0.50, color: rgba(196, 224, 248, (0.14 * b).min(1.0) * am) },
            D2D1_GRADIENT_STOP { position: 0.80, color: rgba(220, 238, 255, (0.34 * b).min(1.0) * am) },
            D2D1_GRADIENT_STOP { position: 1.00, color: rgba(248, 253, 255, (0.74 * b).min(1.0) * am) },
        ]
    };
    let cx = (r.left + r.right) * 0.5;
    let sw = (1.15 * b).clamp(1.0, 1.55) * u;
    if let Some(g) = create_grad_rt(rt, Vector2 { X: cx, Y: r.top }, Vector2 { X: cx, Y: r.bottom }, &stops) {
        if is_circle {
            let cy = (r.top + r.bottom) * 0.5;
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: (r.right - r.left) * 0.5,
                    radiusY: (r.bottom - r.top) * 0.5,
                },
                &g,
                sw,
                None,
            );
        } else {
            let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad };
            rt.DrawRoundedRectangle(&rr, &g, sw, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_fresnel_glass_rim_alpha(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    rad: f32,
    is_circle: bool,
    is_light: bool,
    boost: f32,
    u: f32,
    alpha_mul: f32,
) {
    draw_fresnel_glass_rim_rt_tinted(rt, br, r, rad, is_circle, is_light, boost, u, alpha_mul, None);
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_fresnel_glass_rim_tinted(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    rad: f32,
    is_circle: bool,
    is_light: bool,
    boost: f32,
    u: f32,
    alpha_mul: f32,
    prism_tint: Option<((u8, u8, u8), (u8, u8, u8))>,
) {
    draw_fresnel_glass_rim_rt_tinted(
        rt,
        br,
        r,
        rad,
        is_circle,
        is_light,
        boost,
        u,
        alpha_mul,
        prism_tint,
    );
}

/// Authentic Apple macOS 26 Tahoe (Liquid Glass) & macOS 15 Sequoia (Frosted Glass) optical rim.
/// Draws a single razor-crisp 1px specular glass edge with diagonal corner light catch (Tahoe/VisionOS)
/// or whisper-thin hairline edge (Sequoia) — ZERO chunky double-walled borders or thick plastic stripes!
#[allow(clippy::too_many_arguments)]
unsafe fn draw_authentic_macos_glass_rim(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    rad: f32,
    theme: TaskbarTheme,
    is_light: bool,
    u: f32,
    alpha_mul: f32,
) {
    let am = alpha_mul.clamp(0.0, 1.0);
    if am <= 0.01 {
        return;
    }
    let is_sequoia = matches!(
        theme,
        TaskbarTheme::MacSequoiaFrostLight | TaskbarTheme::MacSequoiaFrostDark
    );

    // 1) Whisper-thin exterior separation hairline so glass stays crisp over both white & dark windows
    let outer_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: r.left - 0.5 * u,
            top: r.top - 0.5 * u,
            right: r.right + 0.5 * u,
            bottom: r.bottom + 0.5 * u,
        },
        radiusX: rad + 0.5 * u,
        radiusY: rad + 0.5 * u,
    };
    let outer_dark_a = if is_sequoia {
        if is_light { 0.13 } else { 0.30 }
    } else if is_light {
        0.09
    } else {
        0.24
    };
    br.SetColor(&rgba(0, 0, 0, outer_dark_a * am));
    rt.DrawRoundedRectangle(&outer_rr, br, 0.65 * u, None);

    let rim_rr = D2D1_ROUNDED_RECT {
        rect: r,
        radiusX: rad,
        radiusY: rad,
    };

    if is_sequoia {
        // Authentic macOS 15 Sequoia: single crisp hairline border (no thick Liquid Glass glow)
        let top_a = if is_light { 0.48 } else { 0.21 };
        let mid_a = if is_light { 0.34 } else { 0.12 };
        let bot_a = if is_light { 0.28 } else { 0.15 };
        let stops = [
            D2D1_GRADIENT_STOP { position: 0.00, color: rgba(255, 255, 255, top_a * am) },
            D2D1_GRADIENT_STOP { position: 0.50, color: rgba(244, 248, 255, mid_a * am) },
            D2D1_GRADIENT_STOP { position: 1.00, color: rgba(255, 255, 255, bot_a * am) },
        ];
        let cx = (r.left + r.right) * 0.5;
        if let Some(g) = create_grad(
            rt,
            Vector2 { X: cx, Y: r.top },
            Vector2 { X: cx, Y: r.bottom },
            &stops,
        ) {
            rt.DrawRoundedRectangle(&rim_rr, &g, 0.85 * u, None);
        }
        return;
    }

    // 2) Authentic macOS 26 Tahoe / visionOS single razor-thin 1px optical specular rim:
    //    Diagonal + vertical grazing-angle sheen catching extra light on curved top-left & bottom-right corners.
    let (hi_a, mid_a, lo_a) = match theme {
        TaskbarTheme::MacTahoeLiquidClear => (0.68, 0.26, 0.48),
        TaskbarTheme::MacVisionOpticalGlass => (0.76, 0.30, 0.54),
        TaskbarTheme::MacTahoeTintedGlass => (0.58, 0.22, 0.40),
        _ => (0.46, 0.16, 0.32), // MacTahoeLiquidDark: refined smoked obsidian glass edge
    };
    let vert_stops = [
        D2D1_GRADIENT_STOP { position: 0.00, color: rgba(255, 255, 255, hi_a * am) },
        D2D1_GRADIENT_STOP { position: 0.22, color: rgba(244, 250, 255, (hi_a * 0.56) * am) },
        D2D1_GRADIENT_STOP { position: 0.52, color: rgba(232, 244, 255, mid_a * am) },
        D2D1_GRADIENT_STOP { position: 0.80, color: rgba(242, 248, 255, (lo_a * 0.64) * am) },
        D2D1_GRADIENT_STOP { position: 1.00, color: rgba(255, 255, 255, lo_a * am) },
    ];
    let cx = (r.left + r.right) * 0.5;
    if let Some(vg) = create_grad(
        rt,
        Vector2 { X: cx, Y: r.top },
        Vector2 { X: cx, Y: r.bottom },
        &vert_stops,
    ) {
        rt.DrawRoundedRectangle(&rim_rr, &vg, 1.0 * u, None);
    }

    // 3) Subtle diagonal corner-glint refraction (Apple Liquid Glass signature top-left & bottom-right catch)
    let diag_stops = [
        D2D1_GRADIENT_STOP { position: 0.00, color: rgba(255, 255, 255, (hi_a * 0.42) * am) },
        D2D1_GRADIENT_STOP { position: 0.14, color: rgba(255, 255, 255, 0.0) },
        D2D1_GRADIENT_STOP { position: 0.86, color: rgba(255, 255, 255, 0.0) },
        D2D1_GRADIENT_STOP { position: 1.00, color: rgba(248, 252, 255, (lo_a * 0.44) * am) },
    ];
    if let Some(dg) = create_grad(
        rt,
        Vector2 { X: r.left, Y: r.top },
        Vector2 { X: r.right, Y: r.bottom },
        &diag_stops,
    ) {
        rt.DrawRoundedRectangle(&rim_rr, &dg, 1.05 * u, None);
    }
}

/// Relative perceptual luminance in `0.0..=1.0` (ITU-R BT.709).
pub fn rgb_luma(c: (u8, u8, u8)) -> f32 {
    (0.2126 * c.0 as f32 + 0.7152 * c.1 as f32 + 0.0722 * c.2 as f32) / 255.0
}

pub fn shade_rgb(c: (u8, u8, u8), delta: i16) -> (u8, u8, u8) {
    (
        (c.0 as i16 + delta).clamp(0, 255) as u8,
        (c.1 as i16 + delta).clamp(0, 255) as u8,
        (c.2 as i16 + delta).clamp(0, 255) as u8,
    )
}

fn pack_rgb_u32(c: (u8, u8, u8)) -> u32 {
    ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | (c.2 as u32)
}

/// Computes the effective composited background luminance (`0.0..=1.0`) behind a dock
/// shelf, right-side tray capsule, or clock capsule by blending its rendered fill RGB/alpha
/// over the wallpaper edge color. Prevents dark-on-dark invisible glyphs (e.g. `OS26 Liquid Glass Light`
/// over a dark/black wallpaper or low glass opacity) and light-on-light invisible glyphs.
pub fn effective_dock_surface_luma(
    cfg: &AppConfig,
    spec: &DockVisualSpec,
    custom_bg: Option<u32>,
    wallpaper_rgb: (u8, u8, u8),
    dedicated_pill: bool,
) -> f32 {
    let shelf_card_k = (cfg.w_shelf.glass_alpha_pct.min(100) as f32) / 100.0;
    let plate_k = if cfg.w_shelf.show_plate { 1.0 } else { 0.0 };
    let glass_gate = (cfg.tint_alpha as f32 / 24.0).clamp(0.0, 1.0) * plate_k;
    let (bg_rgb, eff_a) = if let Some(rgb) = custom_bg {
        let c = unpack_rgb(rgb);
        let a = if dedicated_pill {
            0.86
        } else if shelf_card_k <= 0.01 || glass_gate <= 0.01 {
            0.0
        } else {
            (0.28 + 0.64 * shelf_card_k) * glass_gate
        };
        (c, a)
    } else if spec.shape == DockShelfShape::FloatingZero || shelf_card_k <= 0.01 || glass_gate <= 0.01 {
        (wallpaper_rgb, 0.0)
    } else {
        let is_mac_tahoe = spec.art == DockArtLayer::MacTahoeGlass || cfg.tb_theme.is_mac_glass();
        let is_clean_glass = is_mac_tahoe
            || matches!(
                spec.art,
                DockArtLayer::LiquidGlassRefract
                    | DockArtLayer::CleanFrost
                    | DockArtLayer::LuminosityBloom
            )
            || matches!(
                cfg.tb_theme,
                TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
            );
        let a = if is_mac_tahoe {
            // macOS Glass uses real GPU Windows.UI.Composition HostBackdropBrush -> GaussianBlur ->
            // Saturation (zero Win11 Acrylic milky washout!): match the exact Direct2D glaze curve
            // + subtle upper optical sheen so text/tray ink adapts cleanly over ANY wallpaper!
            let t_user = (cfg.tint_alpha as f32 / 255.0).clamp(0.0, 1.0);
            let preset_t = (cfg.tb_theme.preview_preset().2 as f32 / 255.0).max(0.18);
            let tint_scale = (t_user / preset_t).clamp(0.42, 1.75);
            let card_scale = (shelf_card_k / 0.85).clamp(0.0, 1.18);
            let sheen_lift = if cfg.tb_theme == TaskbarTheme::MacTahoeLiquidClear {
                0.02 * shelf_card_k
            } else {
                0.0
            };
            ((spec.bg_alpha_bias * tint_scale * card_scale + sheen_lift) * glass_gate)
                .clamp(0.0, 0.78)
        } else if is_clean_glass {
            let glass_curve = if shelf_card_k <= 0.20 {
                let u0 = (shelf_card_k / 0.20).clamp(0.0, 1.0);
                0.025 + 0.105 * u0
            } else {
                let u1 = ((shelf_card_k - 0.20) / 0.80).clamp(0.0, 1.0);
                0.075 + 0.22 * u1 + 0.36 * u1 * u1
            };
            let t_user = (cfg.tint_alpha as f32 / 255.0).clamp(0.0, 1.0);
            // Windows 11 DWM Acrylic + translucent D2D glass glaze blends ~0.72x nominal alpha
            // over dark wallpapers without washing them out to opaque white.
            // Light Acrylic frost in Win11 adds substantial white luminosity haze even over
            // dark wallpapers; keep an accurate optical floor while glass plate is active so
            // `ensure_readable_ink` doesn't invert dark glyphs into unreadable white-on-frost.
            let light_frost_vis = (shelf_card_k / 0.35).clamp(0.0, 1.0);
            let base_a =
                (glass_curve * (0.72 + 0.38 * t_user) * 0.72 * glass_gate).clamp(0.0, 0.88);
            if spec.light_mode_paper {
                base_a.max((0.72 * light_frost_vis * glass_gate).clamp(0.0, 0.88))
            } else {
                base_a
            }
        } else {
            let light_frost_vis = (shelf_card_k / 0.35).clamp(0.0, 1.0);
            let base_a =
                (spec.bg_alpha_bias.clamp(0.22, 0.96) * shelf_card_k * glass_gate).clamp(0.0, 0.96);
            if spec.light_mode_paper {
                base_a.max((0.68 * light_frost_vis * glass_gate).clamp(0.0, 0.96))
            } else {
                base_a
            }
        };
        let bg = if cfg.tb_match_wallpaper || cfg.tb_theme == TaskbarTheme::MacTahoeTintedGlass {
            let prof = crate::theme::resolve_wallpaper_profile(cfg);
            let (_, gm, _) = prof.glass_gradient_for_edge(cfg.mac_dock_edge, spec.light_mode_paper);
            gm
        } else if matches!(
            cfg.tb_theme,
            TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
        ) {
            if spec.light_mode_paper {
                (222, 230, 240)
            } else {
                (19, 25, 36)
            }
        } else {
            spec.bg_mid
        };
        (bg, a)
    };
    let a = eff_a.clamp(0.0, 1.0);
    let comp = (
        (wallpaper_rgb.0 as f32 * (1.0 - a) + bg_rgb.0 as f32 * a).round().clamp(0.0, 255.0) as u8,
        (wallpaper_rgb.1 as f32 * (1.0 - a) + bg_rgb.1 as f32 * a).round().clamp(0.0, 255.0) as u8,
        (wallpaper_rgb.2 as f32 * (1.0 - a) + bg_rgb.2 as f32 * a).round().clamp(0.0, 255.0) as u8,
    );
    rgb_luma(comp)
}

/// Ensures foreground text/icon ink stays razor-sharp against `bg_luma` unless the user
/// explicitly picked a custom foreground color.
pub fn ensure_readable_ink(
    fg: (u8, u8, u8),
    muted: (u8, u8, u8),
    bg_luma: f32,
    user_explicit_fg: bool,
) -> ((u8, u8, u8), (u8, u8, u8)) {
    if user_explicit_fg {
        return (fg, muted);
    }
    let fg_luma = rgb_luma(fg);
    if bg_luma < 0.49 && fg_luma < 0.50 {
        ((248, 251, 255), (206, 218, 236))
    } else if bg_luma >= 0.51 && fg_luma > 0.52 {
        ((18, 24, 34), (62, 74, 94))
    } else {
        (fg, muted)
    }
}

/// Draws a sleek custom-colored rounded pill / tile backdrop (vertical sheen gradient + hairline rim).
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_custom_pill_backdrop(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    rad: f32,
    rgb_u32: u32,
    alpha: f32,
    is_hovered: bool,
    is_active: bool,
    u: f32,
) {
    let a = alpha.clamp(0.0, 0.98);
    if a <= 0.01 {
        return;
    }
    let base = unpack_rgb(rgb_u32);
    let top_c = shade_rgb(base, if is_hovered { 24 } else { 14 });
    let bot_c = shade_rgb(base, -16);
    let rr = D2D1_ROUNDED_RECT { rect, radiusX: rad, radiusY: rad };
    let cx = (rect.left + rect.right) * 0.5;
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(top_c.0, top_c.1, top_c.2, (a + 0.04).min(0.98)) },
        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(bot_c.0, bot_c.1, bot_c.2, a) },
    ];
    if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: rect.top }, Vector2 { X: cx, Y: rect.bottom }, &stops) {
        rt.FillRoundedRectangle(&rr, &g);
    } else {
        br.SetColor(&rgba(base.0, base.1, base.2, a));
        rt.FillRoundedRectangle(&rr, br);
    }
    let is_light_fill = rgb_luma(base) > 0.52;
    let rim_c = if is_light_fill { (0, 0, 0) } else { (255, 255, 255) };
    let rim_a = if is_hovered || is_active {
        if is_light_fill { 0.24 } else { 0.42 }
    } else if is_light_fill {
        0.14
    } else {
        0.22
    };
    br.SetColor(&rgba(rim_c.0, rim_c.1, rim_c.2, rim_a * a));
    rt.DrawRoundedRectangle(&rr, br, 1.0 * u, None);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Os26KeycapCacheKey {
    rt_ptr: usize,
    w_q: i32,
    h_q: i32,
    rad_q: i32,
    is_light: bool,
    is_hovered: bool,
    is_active: bool,
    live_hw: bool,
    u_q: u16,
    u_tint: u8,
    card_pct: u8,
    wp_tint_key: u32,
    custom_bg_key: u32,
}

struct Os26KeycapCacheEntry {
    key: Os26KeycapCacheKey,
    pad: f32,
    bmp: ID2D1Bitmap,
    last_used: u64,
}

struct Os26KeycapCacheStore {
    stamp: u64,
    entries: Vec<Os26KeycapCacheEntry>,
}

const MAX_OS26_KEYCAP_CACHE: usize = 32;

thread_local! {
    static OS26_KEYCAP_CACHE: RefCell<Os26KeycapCacheStore> = const {
        RefCell::new(Os26KeycapCacheStore {
            stamp: 0,
            entries: Vec::new(),
        })
    };
}

fn evict_os26_keycap_cache_ptr(ptr: usize) {
    OS26_KEYCAP_CACHE.with(|c| {
        if let Ok(mut store) = c.try_borrow_mut() {
            store.entries.retain(|e| e.key.rt_ptr != ptr);
        }
    });
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_os26_keycap_procedural_rt(
    rt: &ID2D1RenderTarget,
    br: &ID2D1SolidColorBrush,
    k_r: D2D_RECT_F,
    rad: f32,
    is_light: bool,
    is_hovered: bool,
    is_active: bool,
    u: f32,
    card_k: f32,
    live_hw: bool,
    has_blur: bool,
    u_tint: u8,
    wp_tint: Option<DockWallpaperTint>,
    custom_bg_rgb: Option<u32>,
) {
    let w = (k_r.right - k_r.left).max(4.0);
    let h = (k_r.bottom - k_r.top).max(4.0);
    let cx = (k_r.left + k_r.right) * 0.5;
    let k_rr = D2D1_ROUNDED_RECT { rect: k_r, radiusX: rad, radiusY: rad };
    let k_theme = if is_light {
        TaskbarTheme::Os26LiquidGlassLight
    } else {
        TaskbarTheme::Os26LiquidGlassDark
    };

    // 3. Ultra-clear MacBook Liquid Glass optical body glaze (honors custom tile RGB or wallpaper tint!)
    let body_stops = if let Some(c_u32) = custom_bg_rgb {
        let base = unpack_rgb(c_u32);
        let c0 = shade_rgb(base, if is_hovered { 30 } else { 20 });
        let c1 = base;
        let c2 = shade_rgb(base, -20);
        let a_hi = (if is_hovered { 0.88 } else { 0.78 }) * card_k;
        let a_lo = (if is_hovered { 0.80 } else { 0.68 }) * card_k;
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(c0.0, c0.1, c0.2, a_hi) },
            D2D1_GRADIENT_STOP { position: 0.52, color: rgba(c1.0, c1.1, c1.2, a_lo) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(c2.0, c2.1, c2.2, (a_hi * 0.94).min(0.96)) },
        ]
    } else if is_light {
        let raw_hi = if live_hw {
            if is_hovered { 0.34 } else { 0.24 }
        } else if has_blur {
            if is_hovered { 0.44 } else { 0.32 }
        } else if is_hovered {
            0.84
        } else {
            0.70
        };
        let raw_lo = if live_hw {
            if is_hovered { 0.22 } else { 0.14 }
        } else if has_blur {
            if is_hovered { 0.34 } else { 0.22 }
        } else if is_hovered {
            0.74
        } else {
            0.58
        };
        let a_hi = scale_dock_theme_alpha(k_theme, raw_hi, u_tint, 0.04, 0.96) * card_k;
        let a_lo = scale_dock_theme_alpha(k_theme, raw_lo, u_tint, 0.02, 0.92) * card_k;
        let (c0, c1, c2) = if let Some((pri, sec, edge)) = wp_tint {
            (
                crate::theme::blend_oklab((255, 255, 255), sec, 0.14),
                crate::theme::blend_oklab((238, 246, 254), edge, 0.42),
                crate::theme::blend_oklab((222, 236, 252), pri, 0.26),
            )
        } else {
            ((255, 255, 255), (238, 248, 255), (218, 236, 255))
        };
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(c0.0, c0.1, c0.2, a_hi) },
            D2D1_GRADIENT_STOP { position: 0.52, color: rgba(c1.0, c1.1, c1.2, a_lo) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(c2.0, c2.1, c2.2, a_hi * 0.88) },
        ]
    } else {
        let raw_top = if live_hw {
            if is_hovered { 0.24 } else { 0.16 }
        } else if has_blur {
            if is_hovered { 0.28 } else { 0.19 }
        } else if is_hovered {
            0.44
        } else {
            0.32
        };
        let raw_mid = if live_hw {
            if is_hovered { 0.14 } else { 0.10 }
        } else if has_blur {
            if is_hovered { 0.19 } else { 0.13 }
        } else if is_hovered {
            0.42
        } else {
            0.34
        };
        let raw_bot = if live_hw {
            if is_hovered { 0.22 } else { 0.16 }
        } else if has_blur {
            if is_hovered { 0.26 } else { 0.20 }
        } else if is_hovered {
            0.50
        } else {
            0.42
        };
        let a_top = scale_dock_theme_alpha(k_theme, raw_top, u_tint, 0.03, 0.92) * card_k;
        let a_mid = scale_dock_theme_alpha(k_theme, raw_mid, u_tint, 0.02, 0.90) * card_k;
        let a_bot = scale_dock_theme_alpha(k_theme, raw_bot, u_tint, 0.03, 0.94) * card_k;
        let (c0, c1, c2) = if let Some((pri, sec, edge)) = wp_tint {
            (
                crate::theme::blend_oklab((196, 224, 248), sec, 0.45),
                crate::theme::blend_oklab((16, 28, 44), edge, 0.55),
                crate::theme::blend_oklab((10, 18, 30), pri, 0.26),
            )
        } else {
            ((196, 224, 248), (16, 30, 48), (8, 18, 32))
        };
        [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(c0.0, c0.1, c0.2, a_top) },
            D2D1_GRADIENT_STOP { position: 0.45, color: rgba(c1.0, c1.1, c1.2, a_mid) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(c2.0, c2.1, c2.2, a_bot) },
        ]
    };
    if let Some(g) = create_grad_rt(rt, Vector2 { X: cx, Y: k_r.top }, Vector2 { X: cx, Y: k_r.bottom }, &body_stops) {
        rt.FillRoundedRectangle(&k_rr, &g);
    }

    // 4. Signature Apple OS26 radial top-dome sheen (subtly tinted when Match Wallpaper is ON)
    let raw_dome = if is_light {
        if is_hovered { 0.58 } else { 0.44 }
    } else if is_hovered {
        0.40
    } else {
        0.30
    };
    let dome_a = scale_dock_theme_alpha(k_theme, raw_dome, u_tint, 0.05, 0.88) * card_k;
    let dome_mid = wp_tint
        .map(|(_, sec, _)| crate::theme::blend_oklab((236, 246, 255), sec, 0.32))
        .unwrap_or((232, 244, 255));
    let dome_stops = [
        D2D1_GRADIENT_STOP { position: 0.00, color: rgba(255, 255, 255, dome_a) },
        D2D1_GRADIENT_STOP { position: 0.45, color: rgba(dome_mid.0, dome_mid.1, dome_mid.2, dome_a * 0.36) },
        D2D1_GRADIENT_STOP { position: 1.00, color: rgba(255, 255, 255, 0.0) },
    ];
    if let Some(rg) = create_radial_grad_rt(
        rt,
        Vector2 { X: cx, Y: k_r.top + h * 0.06 },
        Vector2 { X: 0.0, Y: 0.0 },
        w * 0.64,
        h * 0.48,
        &dome_stops,
    ) {
        rt.FillRoundedRectangle(&k_rr, &rg);
    }

    // 5. Lower internal optical glass bounce glow (picks up wallpaper primary glow when Match Wallpaper is ON!)
    let bot_a = (if is_light { 0.32 } else if is_hovered { 0.24 } else { 0.16 }) * card_k;
    let (b0, b1) = if let Some((pri, sec, _)) = wp_tint {
        (
            crate::theme::blend_oklab((232, 246, 255), pri, 0.46),
            crate::theme::blend_oklab((210, 232, 255), sec, 0.40),
        )
    } else {
        ((232, 246, 255), (210, 232, 255))
    };
    let bot_stops = [
        D2D1_GRADIENT_STOP { position: 0.00, color: rgba(b0.0, b0.1, b0.2, bot_a) },
        D2D1_GRADIENT_STOP { position: 0.55, color: rgba(b1.0, b1.1, b1.2, bot_a * 0.28) },
        D2D1_GRADIENT_STOP { position: 1.00, color: rgba(255, 255, 255, 0.0) },
    ];
    if let Some(bg) = create_radial_grad_rt(
        rt,
        Vector2 { X: cx, Y: k_r.bottom - h * 0.02 },
        Vector2 { X: 0.0, Y: 0.0 },
        w * 0.54,
        h * 0.24,
        &bot_stops,
    ) {
        rt.FillRoundedRectangle(&k_rr, &bg);
    }

    // 6. Curved 5-stop Fresnel specular rim (reflects wallpaper primary/secondary prism when Match Wallpaper is ON)
    let boost = if is_hovered { 1.24 } else if is_active { 1.12 } else { 1.0 };
    let prism_tint = wp_tint.map(|(pri, sec, _)| (sec, pri));
    draw_fresnel_glass_rim_rt_tinted(rt, br, k_r, rad, false, is_light, boost, u, card_k, prism_tint);
}

/// Photorealistic Apple OS26 Liquid Glass 3D squircle keycap:
/// 4-pass soft shadow + Gaussian-blurred convex-refracted wallpaper + radial milky top dome mist
/// + lower internal light bounce + 5-stop curved pure-white Fresnel specular rim.
/// When live Windows 11 DWM Acrylic is active underneath, caches the baked procedural keycap
/// bitmap per `(size, state, tint, opacity)` so dock hover repaints blit via 1 cached DrawBitmap
/// instead of re-allocating 5 COM gradients + 2 software radial gradients per icon every frame.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_os26_liquid_glass_keycap(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    k_r: D2D_RECT_F,
    rad: f32,
    is_light: bool,
    is_hovered: bool,
    is_active: bool,
    u: f32,
    custom_bg_rgb: Option<u32>,
) {
    let card_k = active_dock_card_alpha();
    if card_k <= 0.01 {
        return;
    }
    let w = (k_r.right - k_r.left).max(4.0);
    let h = (k_r.bottom - k_r.top).max(4.0);
    let live_hw = is_live_hw_blur_active();
    let k_theme = if is_light {
        TaskbarTheme::Os26LiquidGlassLight
    } else {
        TaskbarTheme::Os26LiquidGlassDark
    };
    let u_tint = active_dock_tint_alpha_for(k_theme);
    let wp_tint = active_dock_wp_tint();
    let wp_tint_key: u32 = if let Some((pri, sec, edge)) = wp_tint {
        let p = ((pri.0 as u32 >> 3) << 10) | ((pri.1 as u32 >> 3) << 5) | (pri.2 as u32 >> 3);
        let s = ((sec.0 as u32 >> 4) << 8) | ((sec.1 as u32 >> 4) << 4) | (sec.2 as u32 >> 4);
        let e = ((edge.0 as u32 >> 5) << 6) | ((edge.1 as u32 >> 5) << 3) | (edge.2 as u32 >> 5);
        1u32 | (p << 1) | (s << 16) ^ (e << 22)
    } else {
        0
    };
    let custom_bg_key: u32 = custom_bg_rgb.map(|c| 0x8000_0000 | (c & 0x00FF_FFFF)).unwrap_or(0);

    if (live_hw || !has_active_dock_backdrop()) && w <= 220.0 && h <= 220.0 {
        let base_rt: &ID2D1RenderTarget = rt;
        let key = Os26KeycapCacheKey {
            rt_ptr: base_rt.as_raw() as usize,
            w_q: ((w.round() as i32 + 2) & !3).clamp(16, 224),
            h_q: ((h.round() as i32 + 2) & !3).clamp(16, 224),
            rad_q: ((rad.round() as i32 + 1) & !1).clamp(2, 64),
            is_light,
            is_hovered,
            is_active,
            live_hw,
            u_q: (u.clamp(0.5, 4.0) * 100.0).round() as u16,
            u_tint,
            card_pct: (card_k * 100.0).round().clamp(0.0, 100.0) as u8,
            wp_tint_key,
            custom_bg_key,
        };
        let hit = OS26_KEYCAP_CACHE.with(|c| {
            let mut store = c.try_borrow_mut().ok()?;
            store.stamp = store.stamp.wrapping_add(1);
            let stamp = store.stamp;
            if let Some(e) = store.entries.iter_mut().find(|e| e.key == key) {
                e.last_used = stamp;
                return Some((e.bmp.clone(), e.pad));
            }
            None
        });
        let cached_opt = if hit.is_some() {
            hit
        } else {
            let pad = (10.0 * u).ceil().clamp(8.0, 32.0);
            let bw = key.w_q as f32 + pad * 2.0;
            let bh = key.h_q as f32 + pad * 2.0;
            let sz = D2D_SIZE_F { width: bw, height: bh };
            if let Ok(crt) = rt.CreateCompatibleRenderTarget(
                Some(&sz),
                None,
                None,
                D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
            ) {
                let crt_rt: &ID2D1RenderTarget = &crt;
                if let Ok(cbr) = crt_rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None) {
                    let local_r = D2D_RECT_F {
                        left: pad,
                        top: pad,
                        right: pad + key.w_q as f32,
                        bottom: pad + key.h_q as f32,
                    };
                    crt_rt.BeginDraw();
                    crt_rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    crt_rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
                    draw_macos_soft_shadow_rt(
                        crt_rt,
                        &cbr,
                        local_r,
                        key.rad_q as f32,
                        false,
                        is_light,
                        u,
                        card_k,
                    );
                    paint_os26_keycap_procedural_rt(
                        crt_rt,
                        &cbr,
                        local_r,
                        key.rad_q as f32,
                        is_light,
                        is_hovered,
                        is_active,
                        u,
                        card_k,
                        live_hw,
                        live_hw,
                        u_tint,
                        wp_tint,
                        custom_bg_rgb,
                    );
                    if crt_rt.EndDraw(None, None).is_ok() {
                        if let Ok(bmp) = crt.GetBitmap() {
                            OS26_KEYCAP_CACHE.with(|c| {
                                if let Ok(mut store) = c.try_borrow_mut() {
                                    store.stamp = store.stamp.wrapping_add(1);
                                    let stamp = store.stamp;
                                    if store.entries.len() >= MAX_OS26_KEYCAP_CACHE {
                                        if let Some((evict_idx, _)) = store
                                            .entries
                                            .iter()
                                            .enumerate()
                                            .min_by_key(|(_, e)| e.last_used)
                                        {
                                            store.entries.swap_remove(evict_idx);
                                        }
                                    }
                                    store.entries.push(Os26KeycapCacheEntry {
                                        key,
                                        pad,
                                        bmp: bmp.clone(),
                                        last_used: stamp,
                                    });
                                }
                            });
                            Some((bmp, pad))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some((bmp, pad)) = cached_opt {
            let dst = D2D_RECT_F {
                left: k_r.left - pad,
                top: k_r.top - pad,
                right: k_r.right + pad,
                bottom: k_r.bottom + pad,
            };
            rt.DrawBitmap(&bmp, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            return;
        }
    }

    // Fallback / non-live-hw-blur path (e.g., Settings preview or software wallpaper refraction)
    draw_macos_soft_shadow_rt(rt, br, k_r, rad, false, is_light, u, card_k);
    let has_blur = draw_backdrop_blurred_rrect(rt, d2d, k_r, rad, 0.84, 0.96 * card_k);
    paint_os26_keycap_procedural_rt(
        rt,
        br,
        k_r,
        rad,
        is_light,
        is_hovered,
        is_active,
        u,
        card_k,
        live_hw,
        has_blur,
        u_tint,
        wp_tint,
        custom_bg_rgb,
    );
}

/// Renders ONE sleek unified photorealistic floating tray+clock capsule for barless
/// `IndependentOrbs` Clean & Minimal themes (matching Windhawk `Matter`, `Bubbles`, `Pills`, etc.).
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_unified_floating_tray_capsule(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    theme: TaskbarTheme,
    cfg: &AppConfig,
    pal: &ThemePalette,
    is_hovered: bool,
    u: f32,
    is_preview: bool,
) {
    let shelf_card_k = if is_preview {
        1.0
    } else {
        (cfg.w_shelf.glass_alpha_pct.min(100) as f32) / 100.0
    };
    let glass_gate = if is_preview {
        1.0
    } else {
        (cfg.tint_alpha as f32 / 24.0).clamp(0.0, 1.0)
    };
    let shelf_vis = shelf_card_k * glass_gate;
    if shelf_vis <= 0.005 {
        return;
    }
    let rim_vis = (shelf_card_k.powf(0.75) * glass_gate).clamp(0.0, 1.0);

    let eff_theme = cfg.w_tray.theme_override.unwrap_or(theme);
    let spec = dock_spec(eff_theme);
    let h = (rect.bottom - rect.top).max(16.0 * u);
    let rad = match eff_theme {
        TaskbarTheme::MatterTilesLight
        | TaskbarTheme::MatterTilesDark
        | TaskbarTheme::SquircleFrosted
        | TaskbarTheme::RosePineTiles
        | TaskbarTheme::CatppuccinTiles => (h * 0.28).clamp(8.0 * u, 15.0 * u),
        _ => (h * 0.48).min(24.0 * u),
    };
    let rr = D2D1_ROUNDED_RECT { rect, radiusX: rad, radiusY: rad };
    let cx = (rect.left + rect.right) * 0.5;

    let is_ghost = eff_theme == TaskbarTheme::BorderlessGhost && cfg.w_tray.custom_bg_rgb.is_none();
    if !is_ghost {
        draw_macos_soft_shadow_alpha(rt, br, rect, rad, false, spec.light_mode_paper, u, shelf_vis);
    }

    // Real Gaussian-blurred wallpaper inside frosted / glass / ghost unified capsules (only when opacity > 20%)!
    let blur_a = match eff_theme {
        TaskbarTheme::MatterTilesLight
        | TaskbarTheme::MatterTilesDark
        | TaskbarTheme::RosePineTiles
        | TaskbarTheme::CatppuccinTiles => 0.35,
        TaskbarTheme::BorderlessGhost => 0.86,
        _ => 0.90,
    };
    let has_blur = if !is_live_hw_blur_active() && shelf_card_k > 0.20 {
        let bk = ((shelf_card_k - 0.20) / 0.80).clamp(0.0, 1.0);
        draw_backdrop_blurred_rrect(rt, d2d, rect, rad, 0.96, blur_a * bk * glass_gate)
    } else {
        false
    };

    let raw_bg_a: f32 = match eff_theme {
        TaskbarTheme::BorderlessGhost => if has_blur { 0.26 } else { 0.40 },
        TaskbarTheme::SquircleFrosted => if has_blur { 0.44 } else { 0.70 },
        TaskbarTheme::PillsDetached => if has_blur { 0.50 } else { 0.80 },
        TaskbarTheme::BubblesDark => if has_blur { 0.52 } else { 0.82 },
        TaskbarTheme::BubblesLight => if has_blur { 0.58 } else { 0.88 },
        TaskbarTheme::MatterTilesLight => 0.94,
        TaskbarTheme::MatterTilesDark | TaskbarTheme::RosePineTiles | TaskbarTheme::CatppuccinTiles => 0.92,
        _ => 0.82,
    };
    let mut bg_a = (raw_bg_a * (0.06 + 0.94 * shelf_card_k * shelf_card_k.sqrt()) * glass_gate).clamp(0.015, 0.95);
    let (gt, gm, gb) = if let Some(c_rgb) = cfg.w_tray.custom_bg_rgb {
        let c = unpack_rgb(c_rgb);
        bg_a = bg_a.max(0.84 * shelf_vis).clamp(0.02, 0.96);
        (shade_rgb(c, 16), c, shade_rgb(c, -16))
    } else if cfg.tb_match_wallpaper {
        let prof = crate::theme::resolve_wallpaper_profile(cfg);
        prof.glass_gradient_for_edge(cfg.mac_dock_edge, spec.light_mode_paper)
    } else {
        (spec.bg_top, spec.bg_mid, spec.bg_bot)
    };
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(gt.0, gt.1, gt.2, (bg_a + 0.03 * shelf_vis).min(0.98)) },
        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(gb.0, gb.1, gb.2, bg_a) },
    ];
    if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: rect.top }, Vector2 { X: cx, Y: rect.bottom }, &stops) {
        rt.FillRoundedRectangle(&rr, &g);
    } else {
        br.SetColor(&rgba(gm.0, gm.1, gm.2, bg_a));
        rt.FillRoundedRectangle(&rr, br);
    }

    // Subtle upper sheen + themed/Fresnel border
    let top_h = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: rect.left + 1.0 * u,
            top: rect.top + 1.0 * u,
            right: rect.right - 1.0 * u,
            bottom: rect.top + h * 0.42,
        },
        radiusX: (rad - 1.0 * u).max(2.0),
        radiusY: (rad - 1.0 * u).max(2.0),
    };
    br.SetColor(&rgba(255, 255, 255, (if spec.light_mode_paper { 0.24 } else { 0.08 }) * shelf_vis));
    rt.FillRoundedRectangle(&top_h, br);

    match theme {
        TaskbarTheme::RosePineTiles | TaskbarTheme::CatppuccinTiles | TaskbarTheme::BubblesDark => {
            let (rr_c, rg_c, rb_c) = if cfg.tb_match_wallpaper {
                pal.rim
            } else {
                (spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2)
            };
            br.SetColor(&rgba(
                rr_c,
                rg_c,
                rb_c,
                (if is_hovered { 0.86 } else { 0.48 }) * rim_vis,
            ));
            rt.DrawRoundedRectangle(&rr, br, 1.15 * u, None);
        }
        _ => {
            let prism_tint = if cfg.tb_match_wallpaper {
                Some((pal.accent_light, pal.accent))
            } else {
                None
            };
            draw_fresnel_glass_rim_tinted(
                rt,
                br,
                rect,
                rad,
                false,
                spec.light_mode_paper,
                if is_hovered { 1.12 } else { 0.90 },
                u,
                rim_vis,
                prism_tint,
            );
        }
    }
}

pub unsafe fn chamfer_geo(
    d2d: &ID2D1Factory,
    r: D2D_RECT_F,
    cut: f32,
) -> Option<ID2D1PathGeometry> {
    let w = (r.right - r.left).max(6.0);
    let h = (r.bottom - r.top).max(6.0);
    let c = cut.clamp(2.0, (w * 0.30).min(h * 0.36));
    let pts = [
        Vector2 { X: r.left + c, Y: r.top },
        Vector2 { X: r.right - c, Y: r.top },
        Vector2 { X: r.right, Y: r.top + c },
        Vector2 { X: r.right, Y: r.bottom - c },
        Vector2 { X: r.right - c, Y: r.bottom },
        Vector2 { X: r.left + c, Y: r.bottom },
        Vector2 { X: r.left, Y: r.bottom - c },
        Vector2 { X: r.left, Y: r.top + c },
    ];
    let geo = d2d.CreatePathGeometry().ok()?;
    let sink = geo.Open().ok()?;
    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
    sink.AddLines(&pts[1..]);
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    sink.Close().ok()?;
    Some(geo)
}

unsafe fn push_shelf_clip(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    rect: D2D_RECT_F,
    rad: f32,
    shape: DockShelfShape,
    cut: f32,
) -> Option<(ID2D1Layer, ID2D1Geometry)> {
    if let Some(factory) = d2d {
        let mask_geo: Option<ID2D1Geometry> = match shape {
            DockShelfShape::Chamfer => chamfer_geo(factory, rect, cut).map(|g| g.into()),
            _ if rad > 0.5 => {
                let rr = D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: rad,
                    radiusY: rad,
                };
                factory.CreateRoundedRectangleGeometry(&rr).ok().map(|g| g.into())
            }
            _ => None,
        };
        if let Some(geo) = mask_geo {
            if let Ok(layer) = rt.CreateLayer(None) {
                let params = D2D1_LAYER_PARAMETERS {
                    contentBounds: rect,
                    geometricMask: std::mem::ManuallyDrop::new(Some(geo.clone())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS_NONE,
                };
                rt.PushLayer(&params, &layer);
                std::mem::ManuallyDrop::into_inner(params.geometricMask);
                return Some((layer, geo));
            }
        }
    }
    rt.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    None
}

unsafe fn pop_shelf_clip(rt: &ID2D1DCRenderTarget, layer_opt: Option<(ID2D1Layer, ID2D1Geometry)>) {
    if layer_opt.is_some() {
        rt.PopLayer();
    } else {
        rt.PopAxisAlignedClip();
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dock_shelf_and_art(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    shelf_r: D2D_RECT_F,
    cfg: &AppConfig,
    pal: &ThemePalette,
    anim_phase: f32,
    hover_mix: f32,
    cursor_axis_norm: f32,
    is_vertical: bool,
    u: f32,
    is_preview: bool,
) {
    draw_dock_shelf_and_art_with_ripple(
        rt,
        d2d,
        br,
        shelf_r,
        cfg,
        pal,
        anim_phase,
        hover_mix,
        cursor_axis_norm,
        is_vertical,
        u,
        is_preview,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dock_shelf_and_art_with_ripple(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    shelf_r: D2D_RECT_F,
    cfg: &AppConfig,
    pal: &ThemePalette,
    anim_phase: f32,
    hover_mix: f32,
    cursor_axis_norm: f32,
    is_vertical: bool,
    u: f32,
    is_preview: bool,
    click_ripple: Option<(f32, f32)>,
) {
    let show_plate = is_preview || cfg.w_shelf.show_plate;
    let show_art = is_preview || cfg.w_shelf.show_art;
    let show_rim = is_preview || cfg.w_shelf.show_rim;
    if !show_plate && !show_art && !show_rim {
        return;
    }
    let shelf_card_k = (cfg.w_shelf.glass_alpha_pct.min(100) as f32) / 100.0;
    if shelf_card_k <= 0.005 {
        return;
    }
    let has_custom_fill = cfg.w_shelf.custom_bg_rgb.is_some();
    let is_clear_surface = cfg.surface_mode == crate::config::SurfaceMode::ClearTint;
    let is_blur_surface = matches!(
        cfg.surface_mode,
        crate::config::SurfaceMode::Blur | crate::config::SurfaceMode::Acrylic
    );
    let glass_gate = if has_custom_fill || is_blur_surface {
        1.0
    } else {
        (cfg.tint_alpha as f32 / 24.0).clamp(0.0, 1.0)
    };
    let shelf_vis = glass_gate * shelf_card_k;
    // Allow Crystal Rim (e.g. AutumnCrystal at tint_alpha=0 with amber_border=true) to draw
    // its crisp luminous border even when the interior pane fill is 100% clear crystal glass!
    let rim_gate = if cfg.amber_border { 1.0 } else { glass_gate };
    let rim_vis = (shelf_card_k.powf(0.75) * rim_gate).clamp(0.0, 1.0);
    let art_vis = (shelf_card_k.powf(1.10) * glass_gate).clamp(0.0, 1.0);
    if shelf_vis <= 0.005 && (!show_rim || rim_vis <= 0.005) {
        return;
    }
    let wp_match_pal = if cfg.tb_match_wallpaper { Some(pal) } else { None };
    let spec = if is_preview {
        dock_spec(cfg.tb_theme)
    } else {
        resolve_shelf_spec(cfg)
    };
    if spec.shape == DockShelfShape::FloatingZero {
        return;
    }
    let sw = (shelf_r.right - shelf_r.left).max(8.0);
    let sh = (shelf_r.bottom - shelf_r.top).max(8.0);
    let min_dim = sw.min(sh);
    let live_hw = is_live_hw_blur_active();
    let rad = match spec.layout {
        DockLayoutKind::FullEdgeTaskbar => 0.0,
        DockLayoutKind::InlineMorphRail => (2.0 * u).min(min_dim * 0.2),
        _ => match spec.shape {
            DockShelfShape::FloatingZero => 0.0,
            DockShelfShape::Chamfer => 2.0 * u,
            DockShelfShape::Tile => (cfg.corner_radius as f32 * u)
                .clamp(2.0 * u, 12.0 * u)
                .min(min_dim * 0.34),
            DockShelfShape::Pill => {
                if cfg.tb_theme.is_mac_glass() {
                    // Authentic Apple macOS Tahoe 26 (deep 24px pill) / Sequoia 15 (sleek 16px rounded rect) /
                    // VisionOS (28px stadium) curve — GPU CompositionRoundedRectangleGeometry matches exactly!
                    let (min_r, max_r) = if is_preview {
                        (4.0 * u, 14.0 * u)
                    } else {
                        (12.0 * u, 30.0 * u)
                    };
                    (cfg.corner_radius as f32 * u)
                        .clamp(min_r, max_r)
                        .min(min_dim * 0.48)
                } else if cfg.tb_theme.uses_clean_dock_architecture() && live_hw && !is_preview {
                    // Authentic MacBook Pro squircle dock radius (cleanly encloses hardware DWMWCP_ROUND Acrylic!)
                    (cfg.corner_radius as f32 * u)
                        .clamp(0.0, 16.0 * u)
                        .min(min_dim * 0.44)
                } else {
                    (cfg.corner_radius as f32 * u)
                        .clamp(0.0, 32.0 * u)
                        .min(min_dim * 0.48)
                }
            }
        },
    };

    let cut = if is_preview { 6.0 * u } else { 11.0 * u };
    let cham_geo = if spec.shape == DockShelfShape::Chamfer {
        d2d.and_then(|f| chamfer_geo(f, shelf_r, cut))
    } else {
        None
    };

    // Photorealistic PBR Material Path for all 18 Realistic Material & Nature docks
    if let Some(pbr_mat) = spec.art.pbr_material() {
        let cham_base: Option<ID2D1Geometry> = cham_geo
            .as_ref()
            .and_then(|g| g.cast::<ID2D1Geometry>().ok());
        if show_plate {
            if spec.layout != DockLayoutKind::FullEdgeTaskbar {
                crate::realistic_pbr::draw_pbr_drop_shadows(
                    rt,
                    shelf_r,
                    rad,
                    u,
                    spec.light_mode_paper,
                );
            }
            let def_pbr_a = spec.bg_alpha_bias.clamp(0.55, 0.98);
            let base_a = scale_dock_theme_alpha(cfg.tb_theme, def_pbr_a, cfg.tint_alpha, 0.12, 0.99)
                * shelf_card_k;
            let tint_override = if let Some(c_rgb) = cfg.w_shelf.custom_bg_rgb {
                let c = unpack_rgb(c_rgb);
                Some((c_rgb, Some(pack_rgb_u32(shade_rgb(c, -22)))))
            } else if cfg.tb_match_wallpaper {
                Some((
                    crate::theme::rgb_to_u32(pal.glass_top),
                    Some(crate::theme::rgb_to_u32(pal.glass_bot)),
                ))
            } else {
                None
            };
            let inter = crate::realistic_pbr::pbr_input_for_dock(
                anim_phase,
                hover_mix,
                cursor_axis_norm,
                is_vertical,
                click_ripple,
            );
            crate::realistic_pbr::draw_pbr_surface_clipped(
                rt,
                d2d,
                pbr_mat,
                shelf_r,
                rad,
                u,
                base_a,
                tint_override,
                cham_base.as_ref(),
                &inter,
            );
        }

        // Layer signature mechanical/aquatic details for specialty variants on top of PBR texture
        if show_art
            && matches!(
                spec.art,
                DockArtLayer::VacuumTubeHiFi
                    | DockArtLayer::SwissGuilloche
                    | DockArtLayer::CassetteDeck1984
                    | DockArtLayer::OceanTideFoam
                    | DockArtLayer::TranquilKoiPond
            )
        {
            let clip_layer = push_shelf_clip(rt, d2d, shelf_r, rad, spec.shape, cut);
            draw_internal_art(
                rt,
                br,
                spec.art,
                shelf_r,
                anim_phase,
                hover_mix,
                cursor_axis_norm,
                is_vertical,
                u,
                art_vis,
                wp_match_pal,
            );
            pop_shelf_clip(rt, clip_layer);
        }

        if show_rim {
            if spec.layout == DockLayoutKind::FullEdgeTaskbar {
                draw_shelf_rims(
                    rt,
                    br,
                    shelf_r,
                    rad,
                    &spec,
                    cfg,
                    pal,
                    cham_geo.as_ref(),
                    u,
                    is_preview,
                    rim_vis,
                );
            } else {
                let custom_border = if cfg.amber_border && cfg.tb_match_wallpaper {
                    Some(crate::theme::rgb_to_u32(pal.rim))
                } else {
                    None
                };
                crate::realistic_pbr::draw_pbr_bevel_rim(
                    rt,
                    shelf_r,
                    rad,
                    u,
                    pbr_mat,
                    custom_border,
                    spec.rim_outer.3.max(0.75) * shelf_card_k,
                    hover_mix,
                    cham_base.as_ref(),
                );
            }
        }
        return;
    }

    let is_mac_tahoe_glass =
        spec.art == DockArtLayer::MacTahoeGlass || cfg.tb_theme.is_mac_glass();
    let is_clean_glass_art = is_mac_tahoe_glass
        || matches!(
            spec.art,
            DockArtLayer::LiquidGlassRefract
                | DockArtLayer::CleanFrost
                | DockArtLayer::LuminosityBloom
        );
    let is_os26_rail = matches!(
        cfg.tb_theme,
        TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
    );

    if show_plate {
        if spec.layout != DockLayoutKind::FullEdgeTaskbar {
            if is_os26_rail {
                // OS26 Liquid Glass outer outline rail is razor-thin & airy (keycaps cast the 3D shadows)
                br.SetColor(&rgba(0, 0, 0, (if spec.light_mode_paper { 0.05 } else { 0.12 }) * shelf_vis));
                let sh_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: shelf_r.left - 1.5 * u,
                        top: shelf_r.top + 1.5 * u,
                        right: shelf_r.right + 1.5 * u,
                        bottom: shelf_r.bottom + 3.0 * u,
                    },
                    radiusX: rad + 1.2 * u,
                    radiusY: rad + 1.2 * u,
                };
                rt.FillRoundedRectangle(&sh_rr, br);
            } else if is_clean_glass_art {
                // Strictly exterior macOS floating shadow (ZERO black fog underneath transparent glass!)
                draw_macos_exterior_shadow(
                    rt,
                    d2d,
                    br,
                    shelf_r,
                    rad,
                    spec.light_mode_paper,
                    u,
                    shelf_vis,
                );
            } else {
                let shadow_col = if spec.light_mode_paper { 0.22 } else { 0.14 };
                for (expand, a) in [(5.0 * u, shadow_col), (2.2 * u, shadow_col + 0.11)] {
                    let sh_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: shelf_r.left - expand,
                            top: shelf_r.top - expand * 0.45 + 1.6 * u,
                            right: shelf_r.right + expand,
                            bottom: shelf_r.bottom + expand,
                        },
                        radiusX: rad + expand * 0.45,
                        radiusY: rad + expand * 0.45,
                    };
                    br.SetColor(&rgba(0, 0, 0, a * shelf_vis));
                    rt.FillRoundedRectangle(&sh_rr, br);
                }
            }
        }

        // Photorealistic Gaussian-blurred wallpaper backdrop clipped inside Clean & Minimal / frosted glass shelves
        // when hardware DWM blur is not active (e.g. static preview or software fallback), only above 20%
        // and never when the user explicitly selects Clear Glass (`SurfaceMode::ClearTint`)!
        let mut has_live_blur = false;
        let blur_min_k = if is_mac_tahoe_glass { 0.08 } else { 0.20 };
        if is_clean_glass_art
            && !is_clear_surface
            && !is_preview
            && !live_hw
            && shelf_card_k > blur_min_k
            && shelf_vis > 0.01
        {
            let (lens_z, blur_base) = if is_mac_tahoe_glass {
                match cfg.tb_theme {
                    TaskbarTheme::MacTahoeLiquidClear | TaskbarTheme::MacTahoeTintedGlass => (0.94, 0.84),
                    TaskbarTheme::MacTahoeLiquidDark => (0.95, 0.84),
                    TaskbarTheme::MacSequoiaFrostLight | TaskbarTheme::MacSequoiaFrostDark => (0.985, 0.88),
                    _ => (0.97, 0.88),
                }
            } else if cfg.tb_theme == TaskbarTheme::LiquidGlassClear {
                (0.88, 0.88)
            } else if is_os26_rail {
                (0.95, 0.80)
            } else {
                (0.97, 0.84)
            };
            let span_k = (1.0 - blur_min_k).max(0.1);
            let blur_op = (((shelf_card_k - blur_min_k) / span_k).clamp(0.0, 1.0) * blur_base * glass_gate)
                .clamp(0.0, 0.92);
            has_live_blur = draw_backdrop_blurred_rrect(rt, d2d, shelf_r, rad, lens_z, blur_op);
        }

        let t_user = (cfg.tint_alpha as f32 / 255.0).clamp(0.0, 1.0);
        let mut base_a = if is_mac_tahoe_glass && !has_custom_fill {
            // Authentic Apple macOS Tahoe 26 / Sequoia 15 / VisionOS optical glass opacity curve:
            // stays crystal-clear & genuinely translucent over screen-aligned 3-pass Gaussian blur
            // (or live open windows / 3D shaders when `!has_live_blur`), zero chalky white wash!
            let preset_t = (cfg.tb_theme.preview_preset().2 as f32 / 255.0).max(0.18);
            let tint_scale = (t_user / preset_t).clamp(0.40, 1.75);
            let card_scale = shelf_card_k.clamp(0.0, 1.0);
            let clear_k = if is_clear_surface { 0.72 } else { 1.0 };
            let no_blur_lift = if !has_live_blur && !is_preview {
                0.08 * card_scale * glass_gate
            } else {
                0.0
            };
            (spec.bg_alpha_bias * tint_scale * card_scale * clear_k * glass_gate + no_blur_lift)
                .clamp(0.02, 0.72)
        } else if is_clean_glass_art || is_os26_rail {
            if is_clear_surface && !has_custom_fill && cfg.tb_theme == TaskbarTheme::AutumnCrystal {
                // Pure crystal transparency for AutumnCrystal: 0% tint = truly invisible pane (desktop shows sharp!)
                // scaling smoothly as the user raises tint_alpha or switches to Acrylic/Blur.
                (t_user * 0.78 * shelf_card_k).clamp(0.0, 0.82) * glass_gate
            } else if is_clear_surface && !has_custom_fill {
                // Clear Glass surface mode on any glass theme: crystal-clear tint directly proportional to tint_alpha
                let hw_scale = 0.88;
                ((0.03 + 0.74 * t_user) * shelf_card_k * hw_scale).clamp(0.0, 0.82) * glass_gate
            } else {
                // Authentic macOS Sonoma / Sequoia / OS26 outer card opacity curve:
                //   0%       -> completely invisible (pure floating icons)
                //   1..20%   -> crystal transparent glass pane (0.03..0.13 — sharp wallpaper shows right through!)
                //   21..65%  -> translucent macOS glass (0.10..0.34 over crystal-clear DWM Gaussian blur!)
                //   66..100% -> rich frosted-to-satin glass card (0.35..0.68 — never a chalky flat white slab!)
                let glass_curve = if shelf_card_k <= 0.20 {
                    let u0 = (shelf_card_k / 0.20).clamp(0.0, 1.0);
                    0.025 + 0.105 * u0
                } else {
                    let u1 = ((shelf_card_k - 0.20) / 0.80).clamp(0.0, 1.0);
                    0.075 + 0.22 * u1 + 0.36 * u1 * u1
                };
                let tint_bias = if is_blur_surface && cfg.tint_alpha == 0 {
                    0.34
                } else {
                    0.72 + 0.38 * t_user
                };
                let hw_scale = if live_hw && shelf_card_k > 0.20 { 0.84 } else { 1.0 };
                (glass_curve * tint_bias * hw_scale).clamp(0.015, 0.82) * glass_gate
            }
        } else {
            let (def_a, min_a, max_a) = if has_live_blur {
                let d = if spec.light_mode_paper {
                    (spec.bg_alpha_bias * 0.52).clamp(0.32, 0.56)
                } else {
                    (spec.bg_alpha_bias * 0.44).clamp(0.22, 0.48)
                };
                (d, 0.02, 0.94)
            } else if live_hw && is_blur_surface && !has_custom_fill && cfg.tb_theme.is_artisan_collector() {
                let d = (spec.bg_alpha_bias * 0.62).clamp(0.28, 0.68);
                (d, 0.04, 0.84)
            } else if spec.bg_alpha_bias < 0.38 {
                (spec.bg_alpha_bias.clamp(0.14, 0.42), 0.03, 0.92)
            } else {
                (spec.bg_alpha_bias.clamp(0.42, 0.94), 0.08, 0.98)
            };
            scale_dock_theme_alpha(cfg.tb_theme, def_a, cfg.tint_alpha, min_a, max_a) * shelf_vis
        };
        let (gt, gm, gb) = if let Some(c_rgb) = cfg.w_shelf.custom_bg_rgb {
            let c = unpack_rgb(c_rgb);
            base_a = base_a.max((0.28 + 0.62 * shelf_card_k) * glass_gate).clamp(0.02, 0.94);
            (shade_rgb(c, 16), c, shade_rgb(c, -18))
        } else if cfg.tb_match_wallpaper
            || (cfg.tb_theme == TaskbarTheme::MacTahoeTintedGlass && !is_preview)
        {
            let prof = crate::theme::resolve_wallpaper_profile(cfg);
            prof.glass_gradient_for_edge(cfg.mac_dock_edge, spec.light_mode_paper)
        } else if is_os26_rail {
            // Crisp modern macOS glass body (cool translucent silver-white for Light, smoked graphite for Dark)
            if spec.light_mode_paper {
                ((236, 242, 250), (222, 230, 240), (208, 218, 232))
            } else {
                ((32, 40, 54), (19, 25, 36), (12, 17, 26))
            }
        } else {
            (spec.bg_top, spec.bg_mid, spec.bg_bot)
        };
        if base_a > 0.002 {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: rgba(gt.0, gt.1, gt.2, (base_a + 0.05 * shelf_vis).min(0.96)),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.52,
                    color: rgba(gm.0, gm.1, gm.2, base_a),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: rgba(gb.0, gb.1, gb.2, (base_a + 0.03 * shelf_vis).min(0.96)),
                },
            ];

            let shelf_rr = D2D1_ROUNDED_RECT {
                rect: shelf_r,
                radiusX: rad,
                radiusY: rad,
            };
            if let Some(grad) = create_grad(
                rt,
                Vector2 { X: shelf_r.left, Y: shelf_r.top },
                Vector2 { X: shelf_r.left, Y: shelf_r.bottom },
                &stops,
            ) {
                if let Some(ref geo) = cham_geo {
                    rt.FillGeometry(geo, &grad, None);
                } else {
                    rt.FillRoundedRectangle(&shelf_rr, &grad);
                }
            } else {
                br.SetColor(&rgba(gm.0, gm.1, gm.2, base_a));
                if let Some(ref geo) = cham_geo {
                    rt.FillGeometry(geo, br, None);
                } else {
                    rt.FillRoundedRectangle(&shelf_rr, br);
                }
            }
        }
    }

    if show_art && art_vis > 0.01 {
        let clip_layer = push_shelf_clip(rt, d2d, shelf_r, rad, spec.shape, cut);
        let eff_art_vis = if matches!(
            cfg.tb_theme,
            TaskbarTheme::MacSequoiaFrostLight | TaskbarTheme::MacSequoiaFrostDark
        ) {
            // Authentic macOS 15 Sequoia is pure smooth frosted glass (no heavy Tahoe lens sheen)
            art_vis * (0.12 + 0.35 * hover_mix)
        } else {
            art_vis
        };
        draw_internal_art(
            rt,
            br,
            spec.art,
            shelf_r,
            anim_phase,
            hover_mix,
            cursor_axis_norm,
            is_vertical,
            u,
            eff_art_vis,
            wp_match_pal,
        );
        // Live optical click-ripple wave across refractive glass & clean frost shelves
        if let Some((rip_axis, rip_t)) = click_ripple {
            if rip_t < 1.0
                && matches!(
                    spec.art,
                    DockArtLayer::MacTahoeGlass
                        | DockArtLayer::LiquidGlassRefract
                        | DockArtLayer::CleanFrost
                        | DockArtLayer::LuminosityBloom
                )
            {
                let fade = (1.0 - rip_t).powi(2);
                let ax = rip_axis.clamp(0.04, 0.96);
                let rc = if is_vertical {
                    Vector2 {
                        X: (shelf_r.left + shelf_r.right) * 0.5,
                        Y: shelf_r.top + sh * ax,
                    }
                } else {
                    Vector2 {
                        X: shelf_r.left + sw * ax,
                        Y: (shelf_r.top + shelf_r.bottom) * 0.5,
                    }
                };
                let rad_main = (14.0 + rip_t * 116.0) * u;
                let rad_cross = (10.0 + rip_t * 36.0) * u;
                let (rx, ry) = if is_vertical {
                    (rad_cross, rad_main)
                } else {
                    (rad_main, rad_cross)
                };
                let (cr, cg, cb) = if spec.light_mode_paper {
                    spec.dot_glow
                } else {
                    (255, 255, 255)
                };
                br.SetColor(&rgba(cr, cg, cb, 0.14 * fade));
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: rc,
                        radiusX: rx * 0.62,
                        radiusY: ry * 0.62,
                    },
                    br,
                );
                br.SetColor(&rgba(cr, cg, cb, 0.52 * fade));
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: rc,
                        radiusX: rx,
                        radiusY: ry,
                    },
                    br,
                    1.5 * u,
                    None,
                );
            }
        }
        pop_shelf_clip(rt, clip_layer);
    }

    if show_rim && rim_vis > 0.01 {
        if is_mac_tahoe_glass && spec.layout != DockLayoutKind::FullEdgeTaskbar {
            // Authentic macOS 26 Tahoe / Sequoia 15 / visionOS razor-clean 1px glass edge
            draw_authentic_macos_glass_rim(
                rt,
                br,
                shelf_r,
                rad,
                cfg.tb_theme,
                spec.light_mode_paper,
                u,
                rim_vis,
            );
        } else if is_clean_glass_art
            && cfg.tb_theme.is_clean_minimal()
            && spec.layout != DockLayoutKind::FullEdgeTaskbar
        {
            if cfg.amber_border || shelf_vis > 0.01 {
                let outer_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: shelf_r.left - 0.55 * u,
                        top: shelf_r.top - 0.55 * u,
                        right: shelf_r.right + 0.55 * u,
                        bottom: shelf_r.bottom + 0.55 * u,
                    },
                    radiusX: rad + 0.55 * u,
                    radiusY: rad + 0.55 * u,
                };
                let outer_dark_a = if spec.light_mode_paper { 0.14 } else { 0.30 };
                br.SetColor(&rgba(0, 0, 0, outer_dark_a * rim_vis));
                rt.DrawRoundedRectangle(&outer_rr, br, 0.85 * u, None);

                let boost = if is_os26_rail {
                    0.76
                } else if cfg.tb_theme == TaskbarTheme::LiquidGlassClear {
                    1.08
                } else {
                    0.92
                };
                let prism_tint = if cfg.tb_match_wallpaper {
                    let prof = crate::theme::resolve_wallpaper_profile(cfg);
                    Some((prof.secondary_accent, prof.primary_accent))
                } else if cfg.amber_border
                    && cfg.tb_viz_color_mode == crate::config::VizColorMode::CustomAccent
                {
                    Some((pal.rim, pal.accent))
                } else {
                    None
                };
                let eff_rim_a = if cfg.amber_border {
                    rim_vis
                } else {
                    rim_vis * 0.45
                };
                draw_fresnel_glass_rim_tinted(
                    rt,
                    br,
                    shelf_r,
                    rad,
                    false,
                    spec.light_mode_paper,
                    boost,
                    u,
                    eff_rim_a,
                    prism_tint,
                );
            }
        } else {
            draw_shelf_rims(
                rt,
                br,
                shelf_r,
                rad,
                &spec,
                cfg,
                pal,
                cham_geo.as_ref(),
                u,
                is_preview,
                rim_vis,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_standalone_orb_node(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    sz: f32,
    theme: TaskbarTheme,
    is_hovered: bool,
    anim_phase: f32,
    idx: usize,
    u: f32,
) {
    let card_k = active_dock_card_alpha();
    if card_k <= 0.01 {
        return;
    }
    let spec = dock_spec(theme);
    let u_tint = active_dock_tint_alpha_for(theme);
    let node_r = sz * 0.58;
    let rect = D2D_RECT_F {
        left: cx - node_r,
        top: cy - node_r,
        right: cx + node_r,
        bottom: cy + node_r,
    };

    match theme {
        TaskbarTheme::MatterTilesLight => {
            // Zero bar — crisp velvety snow-white floating squircle tile (Matter Light)
            let tr = sz * 0.50;
            let rad = tr * 0.46;
            let tile_r = D2D_RECT_F {
                left: cx - tr,
                top: cy - tr,
                right: cx + tr,
                bottom: cy + tr,
            };
            draw_macos_soft_shadow_alpha(rt, br, tile_r, rad, false, true, u, card_k);
            if is_hovered {
                let glow_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: tile_r.left - 2.0 * u,
                        top: tile_r.top - 2.0 * u,
                        right: tile_r.right + 2.0 * u,
                        bottom: tile_r.bottom + 2.0 * u,
                    },
                    radiusX: rad + 1.8 * u,
                    radiusY: rad + 1.8 * u,
                };
                br.SetColor(&rgba(224, 72, 132, 0.22 * card_k));
                rt.FillRoundedRectangle(&glow_rr, br);
            }
            let rr = D2D1_ROUNDED_RECT { rect: tile_r, radiusX: rad, radiusY: rad };
            let a_m = scale_dock_theme_alpha(theme, 0.97, u_tint, 0.14, 0.99) * card_k;
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, (a_m + 0.02 * card_k).min(0.99)) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(242, 239, 249, a_m) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: tile_r.top }, Vector2 { X: cx, Y: tile_r.bottom }, &stops) {
                rt.FillRoundedRectangle(&rr, &g);
            } else {
                br.SetColor(&rgba(248, 246, 253, a_m));
                rt.FillRoundedRectangle(&rr, br);
            }
            br.SetColor(&if is_hovered {
                rgba(224, 72, 132, 0.65 * card_k)
            } else {
                rgba(196, 188, 218, 0.40 * card_k)
            });
            rt.DrawRoundedRectangle(&rr, br, if is_hovered { 1.3 * u } else { 0.9 * u }, None);
        }
        TaskbarTheme::MatterTilesDark => {
            // EXACT Issue #1 Image #2 (`Matter` Dark): bold velvety matte #2A2130 squircle tiles over wallpaper
            let tr = sz * 0.50;
            let rad = tr * 0.46;
            let tile_r = D2D_RECT_F {
                left: cx - tr,
                top: cy - tr,
                right: cx + tr,
                bottom: cy + tr,
            };
            draw_macos_soft_shadow_alpha(rt, br, tile_r, rad, false, false, u, card_k);
            if is_hovered {
                let glow_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: tile_r.left - 2.0 * u,
                        top: tile_r.top - 2.0 * u,
                        right: tile_r.right + 2.0 * u,
                        bottom: tile_r.bottom + 2.0 * u,
                    },
                    radiusX: rad + 1.8 * u,
                    radiusY: rad + 1.8 * u,
                };
                br.SetColor(&rgba(236, 108, 214, 0.22 * card_k));
                rt.FillRoundedRectangle(&glow_rr, br);
            }
            let rr = D2D1_ROUNDED_RECT { rect: tile_r, radiusX: rad, radiusY: rad };
            let a_m = scale_dock_theme_alpha(theme, 0.97, u_tint, 0.14, 0.99) * card_k;
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(46, 37, 52, a_m) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(34, 26, 40, (a_m + 0.01 * card_k).min(0.99)) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: tile_r.top }, Vector2 { X: cx, Y: tile_r.bottom }, &stops) {
                rt.FillRoundedRectangle(&rr, &g);
            } else {
                br.SetColor(&rgba(40, 32, 46, a_m));
                rt.FillRoundedRectangle(&rr, br);
            }
            // Subtle tactile matte top-edge sheen
            br.SetColor(&rgba(255, 244, 255, (if is_hovered { 0.26 } else { 0.09 }) * card_k));
            rt.DrawLine(
                Vector2 { X: tile_r.left + rad * 0.72, Y: tile_r.top + 0.9 * u },
                Vector2 { X: tile_r.right - rad * 0.72, Y: tile_r.top + 0.9 * u },
                br,
                0.9 * u,
                None,
            );
            br.SetColor(&if is_hovered {
                rgba(246, 184, 238, 0.72 * card_k)
            } else {
                rgba(255, 255, 255, 0.08 * card_k)
            });
            rt.DrawRoundedRectangle(&rr, br, if is_hovered { 1.25 * u } else { 0.8 * u }, None);
        }
        TaskbarTheme::SquircleFrosted => {
            // Windhawk Squircle: photorealistic Gaussian-blurred frosted glass squircles
            let tr = sz * 0.50;
            let rad = tr * 0.48;
            let tile_r = D2D_RECT_F {
                left: cx - tr,
                top: cy - tr,
                right: cx + tr,
                bottom: cy + tr,
            };
            draw_macos_soft_shadow_alpha(rt, br, tile_r, rad, false, false, u, card_k);
            let has_blur = draw_backdrop_blurred_rrect(rt, d2d, tile_r, rad, 0.92, 0.94 * card_k);
            let live_hw = is_live_hw_blur_active();
            let rr = D2D1_ROUNDED_RECT { rect: tile_r, radiusX: rad, radiusY: rad };
            let raw_t = if live_hw {
                if is_hovered { 0.34 } else { 0.24 }
            } else if has_blur {
                if is_hovered { 0.44 } else { 0.32 }
            } else if is_hovered {
                0.82
            } else {
                0.72
            };
            let a_t = scale_dock_theme_alpha(theme, raw_t, u_tint, 0.05, 0.95) * card_k;
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(68, 54, 46, a_t) },
                D2D1_GRADIENT_STOP { position: 0.55, color: rgba(42, 33, 28, a_t * 0.96) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(28, 22, 19, (a_t * 1.08).min(0.98)) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: tile_r.top }, Vector2 { X: cx, Y: tile_r.bottom }, &stops) {
                rt.FillRoundedRectangle(&rr, &g);
            }
            // Radial top glass mist
            let dome_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 242, 232, (if is_hovered { 0.28 } else { 0.18 }) * card_k) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 242, 232, 0.0) },
            ];
            if let Some(rg) = create_radial_grad(
                rt,
                Vector2 { X: cx, Y: tile_r.top + tr * 0.16 },
                Vector2 { X: 0.0, Y: 0.0 },
                tr * 1.25,
                tr * 0.92,
                &dome_stops,
            ) {
                rt.FillRoundedRectangle(&rr, &rg);
            }
            draw_fresnel_glass_rim_alpha(rt, br, tile_r, rad, false, false, if is_hovered { 1.18 } else { 0.86 }, u, card_k);
        }
        TaskbarTheme::BubblesDark => {
            // Windhawk Bubbles Dark: standalone photorealistic frosted circular glass bubbles + #86A8E7 ring
            let cr = sz * 0.50;
            let ell_r = D2D_RECT_F {
                left: cx - cr,
                top: cy - cr,
                right: cx + cr,
                bottom: cy + cr,
            };
            draw_macos_soft_shadow_alpha(rt, br, ell_r, cr, true, false, u, card_k);
            if is_hovered {
                br.SetColor(&rgba(134, 168, 231, 0.26 * card_k));
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy },
                        radiusX: cr + 3.0 * u,
                        radiusY: cr + 3.0 * u,
                    },
                    br,
                );
            }
            let has_blur = draw_backdrop_blurred_ellipse(rt, d2d, cx, cy, cr, cr, 0.92, 0.94 * card_k);
            let a_b = (if is_live_hw_blur_active() {
                0.34
            } else if has_blur {
                0.46
            } else {
                0.90
            }) * card_k;
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(54, 56, 66, a_b) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(24, 26, 32, (a_b + 0.10 * card_k).min(0.95)) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: cy - cr }, Vector2 { X: cx, Y: cy + cr }, &stops) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: cr, radiusY: cr }, &g);
            }
            // Radial glass top highlight
            let dome_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(232, 242, 255, (if is_hovered { 0.28 } else { 0.16 }) * card_k) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(rg) = create_radial_grad(
                rt,
                Vector2 { X: cx, Y: cy - cr * 0.62 },
                Vector2 { X: 0.0, Y: 0.0 },
                cr * 0.92,
                cr * 0.62,
                &dome_stops,
            ) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: cr, radiusY: cr }, &rg);
            }
            br.SetColor(&if is_hovered {
                rgba(134, 168, 231, 0.96 * card_k)
            } else {
                rgba(134, 168, 231, 0.44 * card_k)
            });
            rt.DrawEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: cr, radiusY: cr },
                br,
                if is_hovered { 1.75 * u } else { 1.1 * u },
                None,
            );
        }
        TaskbarTheme::BubblesLight => {
            // Airy milky-white frosted circular glass bubbles with real blurred wallpaper & sky-blue focus ring
            let cr = sz * 0.50;
            let ell_r = D2D_RECT_F {
                left: cx - cr,
                top: cy - cr,
                right: cx + cr,
                bottom: cy + cr,
            };
            draw_macos_soft_shadow_alpha(rt, br, ell_r, cr, true, true, u, card_k);
            if is_hovered {
                br.SetColor(&rgba(84, 152, 246, 0.24 * card_k));
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy },
                        radiusX: cr + 3.0 * u,
                        radiusY: cr + 3.0 * u,
                    },
                    br,
                );
            }
            let has_blur = draw_backdrop_blurred_ellipse(rt, d2d, cx, cy, cr, cr, 0.92, 0.92 * card_k);
            let a_b: f32 = (if is_live_hw_blur_active() {
                0.36
            } else if has_blur {
                0.48
            } else {
                0.95
            }) * card_k;
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, (a_b + 0.08 * card_k).min(0.98)) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(230, 239, 252, a_b) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: cy - cr }, Vector2 { X: cx, Y: cy + cr }, &stops) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: cr, radiusY: cr }, &g);
            }
            if is_hovered {
                br.SetColor(&rgba(64, 134, 242, 0.92 * card_k));
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: cr, radiusY: cr },
                    br,
                    1.65 * u,
                    None,
                );
            } else {
                draw_fresnel_glass_rim_alpha(rt, br, ell_r, cr, true, true, 0.95, u, card_k);
            }
        }
        TaskbarTheme::PillsDetached => {
            // Windhawk Pills: detached frosted dark-slate rounded capsules with Gaussian-blurred glass
            let rx = sz * 0.50;
            let ry = sz * 0.50;
            let rad = ry * 0.58;
            let pill_r = D2D_RECT_F {
                left: cx - rx,
                top: cy - ry,
                right: cx + rx,
                bottom: cy + ry,
            };
            draw_macos_soft_shadow_alpha(rt, br, pill_r, rad, false, false, u, card_k);
            let has_blur = draw_backdrop_blurred_rrect(rt, d2d, pill_r, rad, 0.94, 0.92 * card_k);
            let rr = D2D1_ROUNDED_RECT { rect: pill_r, radiusX: rad, radiusY: rad };
            let a_p = (if is_live_hw_blur_active() {
                0.32
            } else if has_blur {
                0.44
            } else {
                0.88
            }) * card_k;
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(46, 56, 70, a_p) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(24, 32, 42, (a_p + 0.08 * card_k).min(0.94)) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: pill_r.top }, Vector2 { X: cx, Y: pill_r.bottom }, &stops) {
                rt.FillRoundedRectangle(&rr, &g);
            }
            draw_fresnel_glass_rim_alpha(rt, br, pill_r, rad, false, false, if is_hovered { 1.24 } else { 0.94 }, u, card_k);
        }
        TaskbarTheme::RosePineTiles | TaskbarTheme::CatppuccinTiles => {
            // Windhawk RosePine (#26233A + #EBBCBA) & Catppuccin Mocha (#1E1E2E + #B4BEFE) crisp squircles
            let is_rose = theme == TaskbarTheme::RosePineTiles;
            let tr = sz * 0.50;
            let rad = tr * 0.44;
            let tile_r = D2D_RECT_F {
                left: cx - tr,
                top: cy - tr,
                right: cx + tr,
                bottom: cy + tr,
            };
            let (bg0, bg1, acc) = if is_rose {
                ((44u8, 40u8, 66u8), (31u8, 29u8, 46u8), (235u8, 188u8, 186u8))
            } else {
                ((38, 38, 56), (24, 24, 37), (180, 190, 254))
            };
            draw_macos_soft_shadow_alpha(rt, br, tile_r, rad, false, false, u, card_k);
            if is_hovered {
                let glow_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: tile_r.left - 2.2 * u,
                        top: tile_r.top - 2.2 * u,
                        right: tile_r.right + 2.2 * u,
                        bottom: tile_r.bottom + 2.2 * u,
                    },
                    radiusX: rad + 2.0 * u,
                    radiusY: rad + 2.0 * u,
                };
                br.SetColor(&rgba(acc.0, acc.1, acc.2, 0.24 * card_k));
                rt.FillRoundedRectangle(&glow_rr, br);
            }
            let _ = draw_backdrop_blurred_rrect(rt, d2d, tile_r, rad, 0.96, 0.35 * card_k);
            let rr = D2D1_ROUNDED_RECT { rect: tile_r, radiusX: rad, radiusY: rad };
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(bg0.0, bg0.1, bg0.2, 0.94 * card_k) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(bg1.0, bg1.1, bg1.2, 0.96 * card_k) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: tile_r.top }, Vector2 { X: cx, Y: tile_r.bottom }, &stops) {
                rt.FillRoundedRectangle(&rr, &g);
            }
            br.SetColor(&rgba(acc.0, acc.1, acc.2, (if is_hovered { 0.96 } else { 0.56 }) * card_k));
            rt.DrawRoundedRectangle(&rr, br, if is_hovered { 1.55 * u } else { 1.05 * u }, None);
        }
        TaskbarTheme::BiolumAbyssDock => {
            // Standalone floating deep-sea jellyfish bubble orb
            br.SetColor(&rgba(0, 0, 0, 0.36 * card_k));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy + node_r * 0.92 },
                    radiusX: node_r * 0.72,
                    radiusY: 3.0 * u,
                },
                br,
            );
            let pulse = 0.5 + 0.5 * (anim_phase * 1.8 + idx as f32 * 1.2).sin();
            if is_hovered {
                br.SetColor(&rgba(58, 244, 232, 0.24 * card_k));
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: node_r * 1.24, radiusY: node_r * 1.24 },
                    br,
                );
            }
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(24, 72, 118, 0.78 * card_k) },
                D2D1_GRADIENT_STOP { position: 0.65, color: rgba(8, 26, 54, 0.84 * card_k) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(48, 240, 230, (0.28 + 0.14 * pulse) * card_k) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: cx, Y: rect.top }, Vector2 { X: cx, Y: rect.bottom }, &stops) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: node_r, radiusY: node_r }, &g);
            }
            br.SetColor(&rgba(72, 244, 236, (if is_hovered { 0.92 } else { 0.48 + 0.20 * pulse }) * card_k));
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: node_r, radiusY: node_r }, br, 1.35 * u, None);
            // Tiny bioluminescent spec dot near upper-left bubble highlight
            br.SetColor(&rgba(218, 255, 255, 0.62 * card_k));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx - node_r * 0.42, Y: cy - node_r * 0.42 },
                    radiusX: (node_r * 0.14).max(1.8 * u),
                    radiusY: (node_r * 0.09).max(1.2 * u),
                },
                br,
            );
        }
        TaskbarTheme::PrismRefractionDock => {
            // Cut octagonal faceted prism crystal jewel floating standalone
            br.SetColor(&rgba(0, 0, 0, 0.34 * card_k));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy + node_r * 0.92 },
                    radiusX: node_r * 0.74,
                    radiusY: 3.0 * u,
                },
                br,
            );
            if let Some(f) = d2d {
                if let Some(geo) = chamfer_geo(f, rect, node_r * 0.56) {
                    let stops = [
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(68, 86, 128, 0.72 * card_k) },
                        D2D1_GRADIENT_STOP { position: 0.5, color: rgba(28, 34, 54, 0.78 * card_k) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(58, 42, 86, 0.74 * card_k) },
                    ];
                    if let Some(g) = create_grad(rt, Vector2 { X: rect.left, Y: rect.top }, Vector2 { X: rect.right, Y: rect.bottom }, &stops) {
                        rt.FillGeometry(&geo, &g, None);
                    }
                    // RGB chromatic facet borders
                    if let Some(c_geo) = chamfer_geo(f, D2D_RECT_F { left: rect.left - 1.2 * u, top: rect.top, right: rect.right - 1.2 * u, bottom: rect.bottom }, node_r * 0.56) {
                        br.SetColor(&rgba(86, 238, 255, (if is_hovered { 0.85 } else { 0.45 }) * card_k));
                        rt.DrawGeometry(&c_geo, br, 1.1 * u, None);
                    }
                    if let Some(m_geo) = chamfer_geo(f, D2D_RECT_F { left: rect.left + 1.2 * u, top: rect.top, right: rect.right + 1.2 * u, bottom: rect.bottom }, node_r * 0.56) {
                        br.SetColor(&rgba(255, 118, 224, (if is_hovered { 0.85 } else { 0.40 }) * card_k));
                        rt.DrawGeometry(&m_geo, br, 1.1 * u, None);
                    }
                    br.SetColor(&rgba(244, 250, 255, (if is_hovered { 0.92 } else { 0.56 }) * card_k));
                    rt.DrawGeometry(&geo, br, 1.2 * u, None);
                }
            }
        }
        _ => {
            // BorderlessGhost / InvisibleGhostDock: Pure naked floating icons with whisper soft shadow & silky radial spotlight
            if is_hovered {
                let rad_g = sz * 0.82;
                let stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(spec.dot_glow.0, spec.dot_glow.1, spec.dot_glow.2, 0.30) },
                    D2D1_GRADIENT_STOP { position: 0.45, color: rgba(spec.dot_glow.0, spec.dot_glow.1, spec.dot_glow.2, 0.12) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(spec.dot_glow.0, spec.dot_glow.1, spec.dot_glow.2, 0.0) },
                ];
                if let Some(rg) = create_radial_grad(
                    rt,
                    Vector2 { X: cx, Y: cy },
                    Vector2 { X: 0.0, Y: 0.0 },
                    rad_g,
                    rad_g,
                    &stops,
                ) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: rad_g, radiusY: rad_g },
                        &rg,
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_internal_art(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    art: DockArtLayer,
    sr: D2D_RECT_F,
    t: f32,
    hover_mix: f32,
    cx_norm: f32,
    is_vertical: bool,
    u: f32,
    art_vis: f32,
    wp_pal: Option<&ThemePalette>,
) {
    let w = sr.right - sr.left;
    let h = sr.bottom - sr.top;
    let focus_axis = cx_norm.clamp(0.05, 0.95);
    let av = art_vis.clamp(0.0, 1.0);
    if av <= 0.005 {
        return;
    }

    match art {
        DockArtLayer::Quartz => {
            let sheen = D2D_RECT_F {
                left: sr.left + 8.0 * u,
                top: sr.top + 1.0 * u,
                right: sr.right - 8.0 * u,
                bottom: sr.top + h * 0.42,
            };
            let hi = wp_pal.map(|p| p.accent_light).unwrap_or((255, 255, 255));
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(hi.0, hi.1, hi.2, 0.22 * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(hi.0, hi.1, hi.2, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sheen.left, Y: sheen.top }, Vector2 { X: sheen.left, Y: sheen.bottom }, &stops) {
                rt.FillRectangle(&sheen, &g);
            }
        }
        DockArtLayer::CyberHud => {
            br.SetColor(&rgba(0, 240, 255, 0.09));
            let step = 18.0 * u;
            let mut gx = sr.left - h;
            while gx < sr.right + h {
                rt.DrawLine(
                    Vector2 { X: gx, Y: sr.bottom },
                    Vector2 { X: gx + h * 0.75, Y: sr.top },
                    br,
                    0.8 * u,
                    None,
                );
                gx += step;
            }
            let scan_pos = (t * 0.36).sin() * 0.45 + 0.5;
            if is_vertical {
                let sy = sr.top + h * scan_pos;
                let s_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(0, 240, 255, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba(0, 240, 255, 0.34) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 62, 132, 0.0) },
                ];
                if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sy - 12.0 * u }, Vector2 { X: sr.left, Y: sy + 12.0 * u }, &s_stops) {
                    rt.FillRectangle(&D2D_RECT_F { left: sr.left, top: sy - 12.0 * u, right: sr.right, bottom: sy + 12.0 * u }, &g);
                }
            } else {
                let sx = sr.left + w * scan_pos;
                let s_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(0, 240, 255, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba(0, 240, 255, 0.34) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 62, 132, 0.0) },
                ];
                if let Some(g) = create_grad(rt, Vector2 { X: sx - 18.0 * u, Y: sr.top }, Vector2 { X: sx + 18.0 * u, Y: sr.top }, &s_stops) {
                    rt.FillRectangle(&D2D_RECT_F { left: sx - 18.0 * u, top: sr.top, right: sx + 18.0 * u, bottom: sr.bottom }, &g);
                }
            }
        }
        DockArtLayer::IslandTelemetry => {
            let crown_h = (h * 0.34).clamp(6.0 * u, 20.0 * u);
            let crown = D2D_RECT_F {
                left: sr.left,
                top: sr.top,
                right: sr.right,
                bottom: sr.top + crown_h,
            };
            let crown_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.14) },
                D2D1_GRADIENT_STOP { position: 0.55, color: rgba(255, 255, 255, 0.04) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: crown.left, Y: crown.top }, Vector2 { X: crown.left, Y: crown.bottom }, &crown_stops) {
                rt.FillRectangle(&crown, &g);
            }
            let glint_pad = (h * 0.22).min(w * 0.16);
            let hl_y = sr.top + 0.9 * u;
            let hl_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.22, color: rgba(242, 248, 255, 0.26 + 0.14 * hover_mix) },
                D2D1_GRADIENT_STOP { position: 0.5, color: rgba(255, 255, 255, 0.42 + 0.16 * hover_mix) },
                D2D1_GRADIENT_STOP { position: 0.78, color: rgba(242, 248, 255, 0.26 + 0.14 * hover_mix) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(hg) = create_grad(
                rt,
                Vector2 { X: sr.left + glint_pad, Y: hl_y },
                Vector2 { X: sr.right - glint_pad, Y: hl_y },
                &hl_stops,
            ) {
                rt.DrawLine(
                    Vector2 { X: sr.left + glint_pad, Y: hl_y },
                    Vector2 { X: sr.right - glint_pad, Y: hl_y },
                    &hg,
                    1.0 * u,
                    None,
                );
            }
        }
        DockArtLayer::AquaReflect => {
            let dome = D2D_RECT_F {
                left: sr.left,
                top: sr.top,
                right: sr.right,
                bottom: sr.top + h * 0.48,
            };
            let g_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(232, 252, 255, 0.52) },
                D2D1_GRADIENT_STOP { position: 0.85, color: rgba(164, 238, 255, 0.16) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(84, 214, 255, 0.04) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: dome.left, Y: dome.top }, Vector2 { X: dome.left, Y: dome.bottom }, &g_stops) {
                rt.FillRectangle(&dome, &g);
            }
            let r_axis = if is_vertical { sr.top + h * focus_axis } else { sr.left + w * focus_axis };
            let rc_pt = if is_vertical {
                Vector2 { X: (sr.left + sr.right) * 0.5, Y: r_axis }
            } else {
                Vector2 { X: r_axis, Y: sr.bottom - h * 0.25 }
            };
            for r_i in 0..2 {
                let phase = ((t * 0.85 + r_i as f32 * 0.5) % 1.0).clamp(0.0, 1.0);
                br.SetColor(&rgba(186, 248, 255, (1.0 - phase) * (0.14 + 0.22 * hover_mix)));
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: rc_pt, radiusX: (10.0 + phase * 32.0) * u, radiusY: (4.0 + phase * 10.0) * u },
                    br,
                    1.1 * u,
                    None,
                );
            }
        }
        DockArtLayer::GhostAura => {}
        DockArtLayer::AuroraSilk => {
            let segs = 24;
            let wave_cols = [(46u8, 244u8, 188u8, 0.28), (64, 198, 255, 0.24), (176, 118, 255, 0.22)];
            for (wi, &(r, g, b, al)) in wave_cols.iter().enumerate() {
                let phase_off = wi as f32 * 1.9;
                let amp = h * (0.20 + wi as f32 * 0.05) * (1.0 + 0.25 * hover_mix);
                for s in 0..segs {
                    let f0 = s as f32 / segs as f32;
                    let f1 = (s + 1) as f32 / segs as f32;
                    let boost = 1.0 + 0.5 * hover_mix * (1.0 - ((f0 - focus_axis) * 3.0).abs().min(1.0));
                    br.SetColor(&rgba(r, g, b, (al * boost).min(0.55)));
                    if is_vertical {
                        let y0 = sr.top + h * f0;
                        let y1 = sr.top + h * f1;
                        let x0 = (sr.left + sr.right) * 0.5 + (f0 * 5.5 + t * 1.2 + phase_off).sin() * amp;
                        let x1 = (sr.left + sr.right) * 0.5 + (f1 * 5.5 + t * 1.2 + phase_off).sin() * amp;
                        rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, br, 8.0 * u, None);
                    } else {
                        let x0 = sr.left + w * f0;
                        let x1 = sr.left + w * f1;
                        let y0 = (sr.top + sr.bottom) * 0.5 + (f0 * 6.0 + t * 1.2 + phase_off).sin() * amp;
                        let y1 = (sr.top + sr.bottom) * 0.5 + (f1 * 6.0 + t * 1.2 + phase_off).sin() * amp;
                        rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, br, 9.5 * u, None);
                    }
                }
            }
        }
        DockArtLayer::SlateTiles => {
            br.SetColor(&rgba(255, 255, 255, 0.05));
            let mut y = sr.top + 3.0 * u;
            while y < sr.bottom {
                rt.DrawLine(Vector2 { X: sr.left, Y: y }, Vector2 { X: sr.right, Y: y }, br, 0.7 * u, None);
                y += 3.5 * u;
            }
        }
        DockArtLayer::KumikoLattice => {
            br.SetColor(&rgba(232, 184, 106, 0.16));
            let step = 16.0 * u;
            let mut x = sr.left - h;
            while x < sr.right + h {
                rt.DrawLine(Vector2 { X: x, Y: sr.top }, Vector2 { X: x + h, Y: sr.bottom }, br, 0.9 * u, None);
                rt.DrawLine(Vector2 { X: x + h, Y: sr.top }, Vector2 { X: x, Y: sr.bottom }, br, 0.9 * u, None);
                x += step;
            }
        }
        DockArtLayer::LiquidChrome => {
            let sweep = ((t * 0.42).sin() * 0.38 + 0.5).clamp(0.1, 0.9);
            let center_n = sweep * (1.0 - 0.5 * hover_mix) + focus_axis * 0.5 * hover_mix;
            let p_x = sr.left + w * center_n;
            let m_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.42, color: rgba(226, 236, 252, 0.28) },
                D2D1_GRADIENT_STOP { position: 0.50, color: rgba(255, 255, 255, 0.44) },
                D2D1_GRADIENT_STOP { position: 0.58, color: rgba(196, 212, 236, 0.24) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            let span = 44.0 * u;
            if let Some(g) = create_grad(rt, Vector2 { X: p_x - span, Y: sr.top }, Vector2 { X: p_x + span, Y: sr.bottom }, &m_stops) {
                rt.FillRectangle(&sr, &g);
            }
        }
        DockArtLayer::SakuraPetals => {
            for i in 0..14 {
                let fi = i as f32;
                let seed = fi * 0.6180339;
                let u_pos = (seed + t * (0.045 + (i % 3) as f32 * 0.015) * (1.0 + hover_mix * 0.9)) % 1.0;
                let v_pos = (seed * 2.3 + (t * 0.9 + fi).sin() * 0.28).fract().abs();
                let px = if is_vertical { sr.left + w * (0.14 + 0.72 * v_pos) } else { sr.left + w * u_pos };
                let py = if is_vertical { sr.top + h * u_pos } else { sr.top + h * (0.14 + 0.72 * v_pos) };
                let (sa, ca) = (t * 1.4 + fi * 1.1).sin_cos();
                let sz = (2.8 + (i % 3) as f32 * 1.1) * u;
                br.SetColor(&rgba(255, 178 + (i as u8 % 4) * 14, 212, 0.65));
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: px, Y: py },
                        radiusX: (sz * (0.65 + 0.35 * ca.abs())).max(1.2),
                        radiusY: (sz * 0.55 * (0.6 + 0.4 * sa.abs())).max(1.0),
                    },
                    br,
                );
            }
        }
        DockArtLayer::AstrolabeTicks => {
            br.SetColor(&rgba(228, 184, 92, 0.38));
            if is_vertical {
                let mut ty = sr.top + 8.0 * u;
                let mut idx = 0usize;
                while ty < sr.bottom - 8.0 * u {
                    let len = if idx % 5 == 0 { 7.5 * u } else { 3.5 * u };
                    rt.DrawLine(Vector2 { X: sr.left + 2.0 * u, Y: ty }, Vector2 { X: sr.left + 2.0 * u + len, Y: ty }, br, 0.9 * u, None);
                    ty += 7.0 * u;
                    idx += 1;
                }
            } else {
                let mut tx = sr.left + 10.0 * u;
                let mut idx = 0usize;
                while tx < sr.right - 10.0 * u {
                    let len = if idx % 5 == 0 { 6.5 * u } else { 3.0 * u };
                    rt.DrawLine(Vector2 { X: tx, Y: sr.bottom - 2.0 * u }, Vector2 { X: tx, Y: sr.bottom - 2.0 * u - len }, br, 0.9 * u, None);
                    tx += 7.0 * u;
                    idx += 1;
                }
            }
        }
        DockArtLayer::VaporGrid => {
            let sun_band = D2D_RECT_F { left: sr.left, top: sr.top, right: sr.right, bottom: sr.top + h * 0.32 };
            let s_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 168, 86, 0.32) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 76, 174, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sun_band.top }, Vector2 { X: sr.left, Y: sun_band.bottom }, &s_stops) {
                rt.FillRectangle(&sun_band, &g);
            }
            br.SetColor(&rgba(255, 96, 196, 0.30));
            let vp_x = sr.left + w * (0.5 + (focus_axis - 0.5) * 0.25 * hover_mix);
            let vp_y = sr.top + h * 0.20;
            if !is_vertical {
                for r_i in 0..4 {
                    let yf = sr.top + h * (0.44 + r_i as f32 * 0.16);
                    rt.DrawLine(Vector2 { X: sr.left, Y: yf }, Vector2 { X: sr.right, Y: yf }, br, 0.9 * u, None);
                }
                for i in 0..=14 {
                    let frac = i as f32 / 14.0;
                    let bx = sr.left + (frac * 1.4 - 0.2) * w;
                    let top_x = vp_x + (bx - vp_x) * 0.42;
                    rt.DrawLine(Vector2 { X: top_x, Y: vp_y }, Vector2 { X: bx, Y: sr.bottom }, br, 0.9 * u, None);
                }
            } else {
                for r_i in 0..3 {
                    let xf = sr.left + w * (0.28 + r_i as f32 * 0.25);
                    rt.DrawLine(Vector2 { X: xf, Y: sr.top }, Vector2 { X: xf, Y: sr.bottom }, br, 0.9 * u, None);
                }
            }
        }
        DockArtLayer::PaperHalftone => {
            br.SetColor(&rgba(34, 32, 28, 0.09));
            let gap = 7.0 * u;
            let mut y = sr.top + 4.5 * u;
            let mut row = 0usize;
            while y < sr.bottom - 3.0 * u {
                let mut x = sr.left + if row % 2 == 0 { 5.0 * u } else { 8.5 * u };
                while x < sr.right - 3.0 * u {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: 0.75 * u, radiusY: 0.75 * u }, br);
                    x += gap;
                }
                y += gap;
                row += 1;
            }
        }
        DockArtLayer::BiolumTendrils => {}
        DockArtLayer::PrismSpectral => {
            // Faceted crystal refraction: sweeping spectral sheen + diamond facet planes + caustic edge glint
            let drift = 0.5 + 0.36 * (t * 0.42).sin();
            let focus = (drift * 0.55 + focus_axis * 0.45).clamp(0.10, 0.90);
            let prism_x = sr.left + w * focus;
            let p_span = (w * 0.36).max(58.0 * u);
            let p_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(110, 224, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.24, color: rgba(110, 228, 255, 0.16 * av) },
                D2D1_GRADIENT_STOP { position: 0.50, color: rgba(240, 214, 255, (0.24 + 0.10 * hover_mix) * av) },
                D2D1_GRADIENT_STOP { position: 0.76, color: rgba(255, 198, 232, 0.14 * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(130, 220, 255, 0.0) },
            ];
            if let Some(pg) = create_grad(
                rt,
                Vector2 { X: prism_x - p_span, Y: sr.top },
                Vector2 { X: prism_x + p_span, Y: sr.bottom },
                &p_stops,
            ) {
                rt.FillRectangle(&sr, &pg);
            }
            // Crisp diagonal diamond-cut facet hairlines
            let step = (36.0 * u).max(18.0);
            let mut fx = sr.left + 12.0 * u;
            let mut idx = 0usize;
            while fx < sr.right - 8.0 * u {
                let col = match idx % 3 {
                    0 => rgba(138, 236, 255, 0.22 * av),
                    1 => rgba(226, 178, 255, 0.19 * av),
                    _ => rgba(255, 250, 255, 0.18 * av),
                };
                br.SetColor(&col);
                rt.DrawLine(
                    Vector2 { X: fx, Y: sr.top + 1.0 * u },
                    Vector2 { X: fx + h * 0.55, Y: sr.bottom - 1.0 * u },
                    br,
                    0.9 * u,
                    None,
                );
                fx += step;
                idx += 1;
            }
            // Top crystal bevel reflection
            br.SetColor(&rgba(242, 250, 255, 0.34 * av));
            rt.DrawLine(
                Vector2 { X: sr.left + 10.0 * u, Y: sr.top + 1.6 * u },
                Vector2 { X: sr.right - 10.0 * u, Y: sr.top + 1.6 * u },
                br,
                1.05 * u,
                None,
            );
        }
        DockArtLayer::PhosphorCrt => {
            br.SetColor(&rgba(76, 255, 132, 0.11));
            let mut y = sr.top + 2.0 * u;
            while y < sr.bottom {
                rt.DrawLine(Vector2 { X: sr.left, Y: y }, Vector2 { X: sr.right, Y: y }, br, 0.8 * u, None);
                y += 3.0 * u;
            }
            if !is_vertical {
                br.SetColor(&rgba(76, 255, 132, 0.34));
                let base_y = sr.bottom - 5.5 * u;
                for s in 0..32 {
                    let f0 = s as f32 / 32.0;
                    let f1 = (s + 1) as f32 / 32.0;
                    let y0 = base_y + (f0 * 14.0 - t * 5.0).sin() * 2.2 * u;
                    let y1 = base_y + (f1 * 14.0 - t * 5.0).sin() * 2.2 * u;
                    rt.DrawLine(Vector2 { X: sr.left + w * f0, Y: y0 }, Vector2 { X: sr.left + w * f1, Y: y1 }, br, 1.0 * u, None);
                }
            }
        }
        DockArtLayer::ObsidianMagma => {
            let pulse = 0.65 + 0.35 * (t * 2.6).sin();
            let seam_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 76, 22, 0.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 114, 34, 0.32 * pulse) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sr.top + h * 0.5 }, Vector2 { X: sr.left, Y: sr.bottom }, &seam_stops) {
                rt.FillRectangle(&D2D_RECT_F { left: sr.left, top: sr.top + h * 0.5, right: sr.right, bottom: sr.bottom }, &g);
            }
            for i in 0..14 {
                let fi = i as f32;
                let rise = (fi * 0.41 + t * (0.28 + (i % 3) as f32 * 0.08)) % 1.0;
                let n = (fi * 0.273 + (rise * 5.0 + fi).sin() * 0.04).fract().abs();
                let (px, py) = if is_vertical {
                    (sr.left + w * (1.0 - rise), sr.top + h * (0.08 + 0.84 * n))
                } else {
                    (sr.left + w * (0.08 + 0.84 * n), sr.bottom - h * rise)
                };
                br.SetColor(&rgba(255, 146 + ((i * 29) as u8 % 80), 46, (1.0 - rise) * 0.85));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: 1.8 * u, radiusY: 1.8 * u }, br);
            }
        }
        DockArtLayer::BauhausPrimary => {
            br.SetColor(&rgba(62, 134, 242, 0.88));
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: sr.left + 2.0 * u, Y: sr.bottom }, radiusX: 15.0 * u, radiusY: 15.0 * u },
                br,
            );
            br.SetColor(&rgba(244, 196, 48, 0.92));
            rt.FillEllipse(
                &D2D1_ELLIPSE { point: Vector2 { X: sr.right - 12.0 * u, Y: sr.top + 10.0 * u }, radiusX: 5.0 * u, radiusY: 5.0 * u },
                br,
            );
            br.SetColor(&rgba(228, 68, 48, 0.88));
            rt.FillRectangle(
                &D2D_RECT_F { left: sr.left + 20.0 * u, top: sr.top, right: sr.left + 34.0 * u, bottom: sr.top + 4.5 * u },
                br,
            );
        }
        DockArtLayer::StarfieldWarp => {
            for i in 0..16 {
                let fi = i as f32;
                let sx_n = ((fi * 0.618 + (i % 4) as f32 * 0.13) % 0.92) + 0.04;
                let sy_n = ((fi * 0.382 + (i % 3) as f32 * 0.19) % 0.84) + 0.08;
                let px = sr.left + w * sx_n;
                let py = sr.top + h * sy_n;
                let tw = 0.4 + 0.6 * ((t * 2.4 + fi * 1.7).sin() * 0.5 + 0.5);
                let streak = hover_mix * (4.0 + (i % 3) as f32 * 4.0) * u;
                br.SetColor(&rgba(196, 232, 255, tw * 0.85));
                if streak > 1.2 * u {
                    let dx = (sx_n - focus_axis).clamp(-0.5, 0.5) * streak * 2.0;
                    rt.DrawLine(Vector2 { X: px - dx, Y: py }, Vector2 { X: px + dx, Y: py }, br, 1.3 * u, None);
                } else {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: 1.2 * u, radiusY: 1.2 * u }, br);
                }
            }
        }
        DockArtLayer::BrushedTitanium => {
            // Anisotropic brushed titanium sheen reacting gently to cursor focus
            let glint_x = sr.left + w * (0.28 + 0.44 * focus_axis);
            let m_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.36, color: rgba(224, 232, 242, 0.16) },
                D2D1_GRADIENT_STOP { position: 0.50, color: rgba(255, 255, 255, 0.28) },
                D2D1_GRADIENT_STOP { position: 0.64, color: rgba(206, 214, 226, 0.14) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            let span = (w * 0.32).max(46.0 * u);
            if let Some(g) = create_grad(rt, Vector2 { X: glint_x - span, Y: sr.top }, Vector2 { X: glint_x + span, Y: sr.bottom }, &m_stops) {
                rt.FillRectangle(&sr, &g);
            }
            // Ultra-fine brushed hairline metal scratches
            let mut y = sr.top + 1.8 * u;
            let mut row = 0usize;
            while y < sr.bottom - 1.5 * u {
                let a = if row % 3 == 0 { 0.085 } else if row % 2 == 0 { 0.04 } else { 0.025 };
                if row % 4 == 1 {
                    br.SetColor(&rgba(16, 20, 26, a * 1.4));
                } else {
                    br.SetColor(&rgba(242, 248, 255, a));
                }
                rt.DrawLine(Vector2 { X: sr.left, Y: y }, Vector2 { X: sr.right, Y: y }, br, 0.65 * u, None);
                y += 2.2 * u;
                row += 1;
            }
            // CNC chamfered top specular strip + milled bottom shadow lip
            br.SetColor(&rgba(255, 255, 255, 0.32));
            rt.DrawLine(Vector2 { X: sr.left + 4.0 * u, Y: sr.top + 1.4 * u }, Vector2 { X: sr.right - 4.0 * u, Y: sr.top + 1.4 * u }, br, 1.1 * u, None);
            br.SetColor(&rgba(10, 12, 16, 0.45));
            rt.DrawLine(Vector2 { X: sr.left + 4.0 * u, Y: sr.bottom - 1.6 * u }, Vector2 { X: sr.right - 4.0 * u, Y: sr.bottom - 1.6 * u }, br, 1.2 * u, None);
            // 4 CNC recessed corner Torx bolts
            let pad = 7.0 * u;
            let bolt_r = 2.4 * u;
            if w > 48.0 * u && h > 22.0 * u {
                for &(bx, by) in &[
                    (sr.left + pad, sr.top + pad),
                    (sr.right - pad, sr.top + pad),
                    (sr.left + pad, sr.bottom - pad),
                    (sr.right - pad, sr.bottom - pad),
                ] {
                    br.SetColor(&rgba(18, 20, 26, 0.72));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by }, radiusX: bolt_r, radiusY: bolt_r }, br);
                    br.SetColor(&rgba(220, 228, 238, 0.55));
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by }, radiusX: bolt_r, radiusY: bolt_r }, br, 0.7 * u, None);
                    br.SetColor(&rgba(180, 190, 204, 0.45));
                    rt.DrawLine(Vector2 { X: bx - 1.2 * u, Y: by }, Vector2 { X: bx + 1.2 * u, Y: by }, br, 0.65 * u, None);
                    rt.DrawLine(Vector2 { X: bx, Y: by - 1.2 * u }, Vector2 { X: bx, Y: by + 1.2 * u }, br, 0.65 * u, None);
                }
            }
        }
        DockArtLayer::VacuumTubeHiFi => {
            // Champagne brushed brass horizontal faceplate highlight
            let brass_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(232, 188, 114, 0.14) },
                D2D1_GRADIENT_STOP { position: 0.45, color: rgba(164, 112, 54, 0.05) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 148, 42, 0.18) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sr.top }, Vector2 { X: sr.left, Y: sr.bottom }, &brass_stops) {
                rt.FillRectangle(&sr, &g);
            }
            // Warm glowing 12AX7 glass triode filament blooms distributed cleanly
            let tube_n = if w > 240.0 * u { 4usize } else { 2usize };
            for i in 0..tube_n {
                let frac = (i as f32 + 0.5) / tube_n as f32;
                let tx = if is_vertical { (sr.left + sr.right) * 0.5 } else { sr.left + w * (0.14 + 0.72 * frac) };
                let ty = if is_vertical { sr.top + h * (0.14 + 0.72 * frac) } else { sr.top + h * 0.24 };
                let heat = 0.74 + 0.26 * (t * 2.1 + i as f32 * 1.4).sin() + 0.12 * hover_mix;
                // Outer warm tungsten bloom
                br.SetColor(&rgba(255, 134, 28, (0.14 * heat).min(0.32)));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: tx, Y: ty + 4.0 * u }, radiusX: 16.0 * u, radiusY: 10.0 * u }, br);
                // Glass dome envelope
                br.SetColor(&rgba(255, 186, 86, (0.28 * heat).min(0.55)));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: tx, Y: ty + 2.0 * u }, radiusX: 6.5 * u, radiusY: 5.5 * u }, br);
                // Glowing incandescent filament core
                br.SetColor(&rgba(255, 224, 148, (0.85 * heat).min(0.98)));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: tx, Y: ty + 2.5 * u }, radiusX: 2.2 * u, radiusY: 1.6 * u }, br);
                // Specular glass glint
                br.SetColor(&rgba(255, 248, 232, 0.45));
                rt.DrawLine(Vector2 { X: tx - 3.6 * u, Y: ty - 0.5 * u }, Vector2 { X: tx - 2.4 * u, Y: ty + 2.0 * u }, br, 0.8 * u, None);
            }
            // Incandescent engraved brass trim rail along bottom
            br.SetColor(&rgba(232, 186, 108, 0.42));
            rt.DrawLine(Vector2 { X: sr.left + 8.0 * u, Y: sr.bottom - 3.0 * u }, Vector2 { X: sr.right - 8.0 * u, Y: sr.bottom - 3.0 * u }, br, 0.9 * u, None);
        }
        DockArtLayer::SwissGuilloche => {
            // Engine-turned Clous de Paris / wave guilloché texture
            br.SetColor(&rgba(148, 184, 236, 0.11));
            let row_step = 5.5 * u;
            let segs = 28;
            let mut ry = sr.top + 4.0 * u;
            let mut row_i = 0usize;
            while ry < sr.bottom - 2.0 * u {
                let phase = if row_i % 2 == 0 { 0.0 } else { PI * 0.5 };
                for s in 0..segs {
                    let f0 = s as f32 / segs as f32;
                    let f1 = (s + 1) as f32 / segs as f32;
                    let x0 = sr.left + w * f0;
                    let x1 = sr.left + w * f1;
                    let y0 = ry + (f0 * 24.0 + phase).sin() * 1.4 * u;
                    let y1 = ry + (f1 * 24.0 + phase).sin() * 1.4 * u;
                    rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, br, 0.65 * u, None);
                }
                ry += row_step;
                row_i += 1;
            }
            // Sapphire crystal diagonal anti-reflective (AR) cobalt glare streak
            let ar_x = sr.left + w * (0.25 + 0.5 * ((t * 0.25).sin() * 0.5 + 0.5));
            let ar_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(96, 166, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.48, color: rgba(154, 206, 255, 0.20) },
                D2D1_GRADIENT_STOP { position: 0.52, color: rgba(236, 246, 255, 0.28) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(96, 166, 255, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: ar_x - 36.0 * u, Y: sr.top }, Vector2 { X: ar_x + 36.0 * u, Y: sr.bottom }, &ar_stops) {
                rt.FillRectangle(&sr, &g);
            }
            // Miniature watchmaker synthetic ruby pivot jewels at corners
            let jp = 8.0 * u;
            if w > 54.0 * u && h > 22.0 * u {
                for &(jx, jy) in &[(sr.left + jp, (sr.top + sr.bottom) * 0.5), (sr.right - jp, (sr.top + sr.bottom) * 0.5)] {
                    br.SetColor(&rgba(218, 226, 240, 0.72));
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: jx, Y: jy }, radiusX: 3.0 * u, radiusY: 3.0 * u }, br, 0.9 * u, None);
                    br.SetColor(&rgba(212, 24, 68, 0.92));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: jx, Y: jy }, radiusX: 1.9 * u, radiusY: 1.9 * u }, br);
                    br.SetColor(&rgba(255, 196, 212, 0.85));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: jx - 0.5 * u, Y: jy - 0.5 * u }, radiusX: 0.6 * u, radiusY: 0.6 * u }, br);
                }
            }
        }
        DockArtLayer::SaddleLeather => {
            // Subtle warm burnished calfskin sheen & organic stipple grain
            let l_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(168, 108, 62, 0.22) },
                D2D1_GRADIENT_STOP { position: 0.5, color: rgba(84, 46, 24, 0.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(24, 12, 6, 0.34) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sr.top }, Vector2 { X: sr.left, Y: sr.bottom }, &l_stops) {
                rt.FillRectangle(&sr, &g);
            }
            // Subtle leather pore grain dots
            br.SetColor(&rgba(34, 16, 8, 0.16));
            let mut gy = sr.top + 6.0 * u;
            let mut grow = 0usize;
            while gy < sr.bottom - 5.0 * u {
                let mut gx = sr.left + 8.0 * u + if grow % 2 == 0 { 0.0 } else { 5.5 * u };
                while gx < sr.right - 8.0 * u {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gx, Y: gy }, radiusX: 0.8 * u, radiusY: 0.65 * u }, br);
                    gx += 11.0 * u;
                }
                gy += 7.0 * u;
                grow += 1;
            }
            // Authentic saddle perimeter stitching (tilted cream waxed thread + shadow)
            let ins = 4.6 * u;
            let step = 8.0 * u;
            let st_len = 4.4 * u;
            let mut sx = sr.left + ins + 4.0 * u;
            while sx < sr.right - ins - 4.0 * u {
                for &sy in &[sr.top + ins, sr.bottom - ins] {
                    br.SetColor(&rgba(22, 10, 4, 0.55));
                    rt.DrawLine(Vector2 { X: sx, Y: sy + 0.9 * u }, Vector2 { X: sx + st_len, Y: sy + 0.4 * u }, br, 1.15 * u, None);
                    br.SetColor(&rgba(246, 230, 198, 0.86));
                    rt.DrawLine(Vector2 { X: sx, Y: sy + 0.2 * u }, Vector2 { X: sx + st_len, Y: sy - 0.3 * u }, br, 1.05 * u, None);
                }
                sx += step;
            }
            // Antique brass rivets on left & right strap ends
            if w > 54.0 * u && h > 22.0 * u {
                let rp = 10.0 * u;
                for &(rx, ry) in &[(sr.left + rp, (sr.top + sr.bottom) * 0.5), (sr.right - rp, (sr.top + sr.bottom) * 0.5)] {
                    br.SetColor(&rgba(24, 12, 6, 0.60));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rx, Y: ry + 0.9 * u }, radiusX: 3.1 * u, radiusY: 3.1 * u }, br);
                    br.SetColor(&rgba(198, 152, 74, 0.94));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rx, Y: ry }, radiusX: 2.7 * u, radiusY: 2.7 * u }, br);
                    br.SetColor(&rgba(255, 240, 196, 0.80));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rx - 0.8 * u, Y: ry - 0.8 * u }, radiusX: 0.8 * u, radiusY: 0.8 * u }, br);
                }
            }
        }
        DockArtLayer::CarbonWeave => {
            // Genuine 2x2 diagonal twill carbon fiber micro-weave
            let cell = 6.0 * u;
            let mut cy = sr.top;
            let mut row = 0usize;
            while cy < sr.bottom {
                let mut cx = sr.left;
                let mut col = 0usize;
                while cx < sr.right {
                    let phase = (col + row) % 4;
                    if phase < 2 {
                        br.SetColor(&rgba(64, 68, 76, 0.26));
                    } else {
                        br.SetColor(&rgba(8, 9, 12, 0.34));
                    }
                    rt.FillRectangle(
                        &D2D_RECT_F { left: cx, top: cy, right: cx + cell - 0.6 * u, bottom: cy + cell * 0.55 },
                        br,
                    );
                    cx += cell;
                    col += 1;
                }
                cy += cell * 0.65;
                row += 1;
            }
            // Soft vulcanite matte top edge sheen
            let v_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.11) },
                D2D1_GRADIENT_STOP { position: 0.35, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sr.top }, Vector2 { X: sr.left, Y: sr.bottom }, &v_stops) {
                rt.FillRectangle(&sr, &g);
            }
            // Iconic ruby-red Leica enamel studio dot on left shoulder
            if w > 48.0 * u {
                let dx = sr.left + 9.0 * u;
                let dy = sr.top + 8.5 * u;
                br.SetColor(&rgba(228, 22, 52, 0.96));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dx, Y: dy }, radiusX: 2.5 * u, radiusY: 2.5 * u }, br);
                br.SetColor(&rgba(255, 196, 206, 0.72));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dx - 0.7 * u, Y: dy - 0.7 * u }, radiusX: 0.7 * u, radiusY: 0.7 * u }, br);
            }
        }
        DockArtLayer::CassetteDeck1984 => {
            // Two-tone 1984 molded ABS casing stripe (oatmeal upper bevel + charcoal lower bay)
            br.SetColor(&rgba(224, 214, 196, 0.14));
            rt.FillRectangle(&D2D_RECT_F { left: sr.left, top: sr.top, right: sr.right, bottom: sr.top + h * 0.26 }, br);
            br.SetColor(&rgba(255, 148, 36, 0.55));
            rt.DrawLine(Vector2 { X: sr.left + 4.0 * u, Y: sr.top + h * 0.26 }, Vector2 { X: sr.right - 4.0 * u, Y: sr.top + h * 0.26 }, br, 1.1 * u, None);
            // Rotating dual cassette tape reels subtly visible in background window
            let cy = sr.top + h * 0.62;
            let r_hub = (h * 0.24).clamp(4.0 * u, 10.5 * u);
            let left_cx = sr.left + w * 0.24;
            let right_cx = sr.right - w * 0.24;
            if !is_vertical && w > 90.0 * u {
                // Dark magnetic tape ribbon linking the two spools
                br.SetColor(&rgba(22, 18, 16, 0.55));
                rt.FillRectangle(&D2D_RECT_F { left: left_cx, top: cy - r_hub * 0.65, right: right_cx, bottom: cy + r_hub * 0.65 }, br);
                for (ri, &rcx) in [left_cx, right_cx].iter().enumerate() {
                    br.SetColor(&rgba(16, 14, 12, 0.65));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rcx, Y: cy }, radiusX: r_hub * 1.15, radiusY: r_hub * 1.15 }, br);
                    br.SetColor(&rgba(232, 222, 206, 0.36));
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rcx, Y: cy }, radiusX: r_hub, radiusY: r_hub }, br, 1.0 * u, None);
                    for sp in 0..3 {
                        let ang = t * 1.6 + ri as f32 * 0.9 + (sp as f32) * (PI * 2.0 / 3.0);
                        let (sa, ca) = ang.sin_cos();
                        rt.DrawLine(
                            Vector2 { X: rcx + ca * r_hub * 0.28, Y: cy + sa * r_hub * 0.28 },
                            Vector2 { X: rcx + ca * r_hub * 0.88, Y: cy + sa * r_hub * 0.88 },
                            br,
                            1.1 * u,
                            None,
                        );
                    }
                }
            }
        }
        DockArtLayer::CrystalWater => {
            // Sunlit crystal-clear lagoon water: underwater caustic light webs + meniscus + bubbles + hover ripples
            let meniscus = D2D_RECT_F { left: sr.left, top: sr.top, right: sr.right, bottom: sr.top + h * 0.44 };
            let m_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(232, 254, 255, 0.46) },
                D2D1_GRADIENT_STOP { position: 0.55, color: rgba(112, 236, 252, 0.16) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(24, 178, 224, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: meniscus.left, Y: meniscus.top }, Vector2 { X: meniscus.left, Y: meniscus.bottom }, &m_stops) {
                rt.FillRectangle(&meniscus, &g);
            }
            // Layered animated underwater caustic light interference ribbons
            let segs = 26;
            for layer in 0..3 {
                let lf = layer as f32;
                let col_a = 0.22 - lf * 0.04;
                br.SetColor(&rgba(168 + layer as u8 * 24, 248, 255, col_a));
                for s in 0..segs {
                    let f0 = s as f32 / segs as f32;
                    let f1 = (s + 1) as f32 / segs as f32;
                    let y0 = sr.top + h * (0.34 + lf * 0.20) + (f0 * (7.0 + lf * 2.5) + t * (1.1 - lf * 0.22) + lf * 1.8).sin() * (h * 0.11);
                    let y1 = sr.top + h * (0.34 + lf * 0.20) + (f1 * (7.0 + lf * 2.5) + t * (1.1 - lf * 0.22) + lf * 1.8).sin() * (h * 0.11);
                    rt.DrawLine(Vector2 { X: sr.left + w * f0, Y: y0 }, Vector2 { X: sr.left + w * f1, Y: y1 }, br, (2.2 - lf * 0.4) * u, None);
                }
            }
            // Rising 3D refractive water bubbles
            for i in 0..10 {
                let fi = i as f32;
                let bx_n = ((fi * 0.618 + (t * 0.05 + fi).sin() * 0.03) % 0.90) + 0.05;
                let rise = (fi * 0.37 + t * (0.14 + (i % 3) as f32 * 0.05)) % 1.0;
                let px = sr.left + w * bx_n;
                let py = sr.bottom - h * (0.10 + 0.80 * rise);
                let rad = (1.6 + (i % 3) as f32 * 1.0) * u;
                br.SetColor(&rgba(186, 250, 255, 0.36));
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: rad, radiusY: rad }, br, 0.85 * u, None);
                br.SetColor(&rgba(246, 255, 255, 0.78));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px - rad * 0.32, Y: py - rad * 0.32 }, radiusX: (rad * 0.28).max(0.6), radiusY: (rad * 0.28).max(0.6) }, br);
            }
            // Concentric water ripple rings radiating smoothly from cursor position
            let rx = if is_vertical { (sr.left + sr.right) * 0.5 } else { sr.left + w * focus_axis };
            let ry = if is_vertical { sr.top + h * focus_axis } else { sr.top + h * 0.56 };
            for r_i in 0..3 {
                let p = ((t * 0.65 + r_i as f32 * 0.33) % 1.0).clamp(0.0, 1.0);
                br.SetColor(&rgba(218, 254, 255, (1.0 - p) * (0.24 + 0.28 * hover_mix)));
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: rx, Y: ry }, radiusX: (8.0 + p * 38.0) * u, radiusY: (3.2 + p * 12.0) * u },
                    br,
                    1.05 * u,
                    None,
                );
            }
        }
        DockArtLayer::RainWindowGlass => {
            // Soft bokeh glow orbs seen through wet twilight glass
            for &(bx_n, by_n, rad, col) in &[
                (0.18f32, 0.36f32, 16.0f32, (255u8, 198u8, 120u8)),
                (0.52, 0.58, 20.0, (112, 184, 248)),
                (0.82, 0.40, 15.0, (244, 178, 126)),
            ] {
                br.SetColor(&rgba(col.0, col.1, col.2, 0.10));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sr.left + w * bx_n, Y: sr.top + h * by_n }, radiusX: rad * u, radiusY: rad * 0.72 * u }, br);
            }
            // Sliding rainwater trails + 3D refractive glass droplets
            for i in 0..14 {
                let fi = i as f32;
                let dx_n = ((fi * 0.61803 + 0.08) % 0.88) + 0.06;
                let slide = if i % 4 == 0 { (t * 0.09 + fi * 0.29) % 1.0 } else { (fi * 0.431) % 0.82 + 0.10 };
                let px = sr.left + w * dx_n;
                let py = sr.top + h * (0.12 + 0.76 * slide);
                let rx = (1.8 + (i % 3) as f32 * 0.95) * u;
                let ry = rx * (1.12 + if i % 4 == 0 { 0.24 } else { 0.0 });
                if i % 4 == 0 {
                    br.SetColor(&rgba(196, 228, 255, 0.14));
                    rt.DrawLine(Vector2 { X: px, Y: sr.top }, Vector2 { X: px, Y: py - ry }, br, 0.9 * u, None);
                }
                // Drop shadow
                br.SetColor(&rgba(4, 10, 20, 0.42));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px + 0.6 * u, Y: py + 1.1 * u }, radiusX: rx, radiusY: ry }, br);
                // Translucent body + bright lower caustic crescent + white upper-left glint
                br.SetColor(&rgba(156, 206, 246, 0.24));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: rx, radiusY: ry }, br);
                br.SetColor(&rgba(214, 242, 255, 0.66));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py + ry * 0.44 }, radiusX: rx * 0.56, radiusY: ry * 0.24 }, br);
                br.SetColor(&rgba(255, 255, 255, 0.86));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px - rx * 0.34, Y: py - ry * 0.32 }, radiusX: (rx * 0.26).max(0.6), radiusY: (ry * 0.24).max(0.6) }, br);
            }
        }
        DockArtLayer::OceanTideFoam => {
            // Slanted underwater sunlit ocean shafts
            for i in 0..5 {
                let sx = sr.left + w * (0.10 + i as f32 * 0.21);
                br.SetColor(&rgba(136, 238, 242, 0.07));
                rt.DrawLine(Vector2 { X: sx, Y: sr.top }, Vector2 { X: sx + 18.0 * u, Y: sr.bottom }, br, 10.0 * u, None);
            }
            // Rolling multi-layered ocean tide swell + lacy sea-foam crest bubbles
            let segs = 30;
            for wave_i in 0..2 {
                let wf = wave_i as f32;
                let base_y = sr.top + h * (0.28 + wf * 0.28);
                for s in 0..segs {
                    let f0 = s as f32 / segs as f32;
                    let f1 = (s + 1) as f32 / segs as f32;
                    let y0 = base_y + (f0 * 8.5 + t * (1.25 - wf * 0.35) + wf * 2.1).sin() * (3.6 * u);
                    let y1 = base_y + (f1 * 8.5 + t * (1.25 - wf * 0.35) + wf * 2.1).sin() * (3.6 * u);
                    br.SetColor(&rgba(220, 252, 250, 0.34 - wf * 0.12));
                    rt.DrawLine(Vector2 { X: sr.left + w * f0, Y: y0 }, Vector2 { X: sr.left + w * f1, Y: y1 }, br, (2.4 - wf * 0.6) * u, None);
                    if s % 3 == 0 {
                        br.SetColor(&rgba(244, 255, 255, 0.42 - wf * 0.14));
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sr.left + w * f0, Y: y0 + 1.5 * u }, radiusX: 2.2 * u, radiusY: 1.2 * u }, br);
                    }
                }
            }
        }
        DockArtLayer::ZenCalmMist => {
            // Ultra-calm drifting sage morning mist veils
            let breathe = 0.5 + 0.5 * (t * 0.48).sin();
            for m in 0..3 {
                let mf = m as f32;
                let cx = sr.left + w * (((0.20 + mf * 0.32 + t * 0.015 * (1.0 + mf * 0.3)) % 1.2) - 0.1);
                let cy = sr.top + h * (0.35 + mf * 0.20);
                br.SetColor(&rgba(218, 236, 228, 0.08 + 0.05 * breathe));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: (w * 0.24).max(36.0 * u), radiusY: h * 0.44 }, br);
            }
            // Delicate concentric Zen raked-sand calming curves along bottom edge
            br.SetColor(&rgba(206, 226, 218, 0.16));
            for ring in 0..3 {
                let rf = ring as f32;
                rt.DrawLine(
                    Vector2 { X: sr.left + 12.0 * u, Y: sr.bottom - (3.5 + rf * 3.0) * u },
                    Vector2 { X: sr.right - 12.0 * u, Y: sr.bottom - (3.5 + rf * 3.0) * u },
                    br,
                    0.75 * u,
                    None,
                );
            }
        }
        DockArtLayer::TranquilKoiPond => {
            // Expanding calm pond surface ripples
            for r_i in 0..3 {
                let p = (t * 0.34 + r_i as f32 * 0.33) % 1.0;
                let rcx = sr.left + w * (0.24 + r_i as f32 * 0.27);
                let rcy = sr.top + h * (0.38 + (r_i % 2) as f32 * 0.26);
                br.SetColor(&rgba(182, 236, 222, (1.0 - p) * 0.24));
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rcx, Y: rcy }, radiusX: (6.0 + p * 22.0) * u, radiusY: (3.0 + p * 9.0) * u }, br, 0.9 * u, None);
            }
            // 2 graceful translucent koi silhouettes gliding serenely beneath surface
            if !is_vertical {
                for ki in 0..2 {
                    let kf = ki as f32;
                    let dir = if ki == 0 { 1.0 } else { -1.0 };
                    let prog = ((t * (0.045 + kf * 0.015) + kf * 0.52) % 1.24) - 0.12;
                    let kx = sr.left + w * if dir > 0.0 { prog } else { 1.0 - prog };
                    let ky = sr.top + h * (0.36 + kf * 0.30) + (t * 1.4 + kf * 2.0).sin() * 2.6 * u;
                    let wag = (t * 4.2 + kf * 1.7).sin() * 2.0 * u;
                    // Koi body + bright calico orange patch + swaying tail
                    br.SetColor(&rgba(248, 128, 62, 0.62));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: kx, Y: ky }, radiusX: 7.5 * u, radiusY: 3.1 * u }, br);
                    br.SetColor(&rgba(255, 242, 226, 0.56));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: kx + dir * 2.2 * u, Y: ky }, radiusX: 3.6 * u, radiusY: 2.2 * u }, br);
                    br.SetColor(&rgba(252, 166, 108, 0.48));
                    rt.DrawLine(
                        Vector2 { X: kx - dir * 6.5 * u, Y: ky },
                        Vector2 { X: kx - dir * 12.0 * u, Y: ky + wag },
                        br,
                        2.6 * u,
                        None,
                    );
                }
            }
            // Serene floating emerald lily pads at outer corners
            for &(lx_n, ly_n, lr) in &[(0.08f32, 0.72f32, 7.5f32), (0.91, 0.28, 6.8)] {
                let lx = sr.left + w * lx_n;
                let ly = sr.top + h * ly_n;
                br.SetColor(&rgba(6, 20, 18, 0.38));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: lx + 1.0 * u, Y: ly + 1.2 * u }, radiusX: lr * u, radiusY: lr * 0.72 * u }, br);
                br.SetColor(&rgba(52, 134, 88, 0.68));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: lx, Y: ly }, radiusX: lr * u, radiusY: lr * 0.72 * u }, br);
            }
        }
        DockArtLayer::ForestSunbeams => {
            // Diagonal volumetric golden sunlight god-rays through calm canopy
            for i in 0..4 {
                let fi = i as f32;
                let sway = (t * 0.35 + fi * 1.3).sin() * 5.0 * u;
                let rx = sr.left + w * (0.14 + fi * 0.24) + sway;
                let ray_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(252, 238, 162, 0.22) },
                    D2D1_GRADIENT_STOP { position: 0.65, color: rgba(220, 214, 122, 0.08) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(120, 162, 86, 0.0) },
                ];
                if let Some(g) = create_grad(rt, Vector2 { X: rx, Y: sr.top }, Vector2 { X: rx + 26.0 * u, Y: sr.bottom }, &ray_stops) {
                    rt.FillRectangle(&D2D_RECT_F { left: rx - 14.0 * u, top: sr.top, right: rx + 30.0 * u, bottom: sr.bottom }, &g);
                }
            }
            // Gently floating golden sunlit forest pollen motes
            for i in 0..12 {
                let fi = i as f32;
                let mx_n = ((fi * 0.618 + (t * 0.025 + fi).sin() * 0.04) % 0.90) + 0.05;
                let my_n = ((fi * 0.382 - t * 0.04 + 10.0) % 0.84) + 0.08;
                let tw = 0.35 + 0.65 * ((t * 1.4 + fi * 1.9).sin() * 0.5 + 0.5);
                br.SetColor(&rgba(252, 240, 174, tw * 0.62));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sr.left + w * mx_n, Y: sr.top + h * my_n }, radiusX: 1.35 * u, radiusY: 1.35 * u }, br);
            }
        }
        DockArtLayer::CarraraMarble => {
            // Organic smoky-gray Italian Carrara marble mineral veining
            let segs = 24;
            for v in 0..3 {
                let vf = v as f32;
                br.SetColor(&rgba(128, 126, 122, 0.22 - vf * 0.04));
                for s in 0..segs {
                    let f0 = s as f32 / segs as f32;
                    let f1 = (s + 1) as f32 / segs as f32;
                    let y0 = sr.top + h * (0.18 + vf * 0.28) + (f0 * 5.2 + vf * 2.4).sin() * (h * 0.22) + (f0 * 14.0).cos() * (2.2 * u);
                    let y1 = sr.top + h * (0.18 + vf * 0.28) + (f1 * 5.2 + vf * 2.4).sin() * (h * 0.22) + (f1 * 14.0).cos() * (2.2 * u);
                    rt.DrawLine(Vector2 { X: sr.left + w * f0, Y: y0 }, Vector2 { X: sr.left + w * f1, Y: y1 }, br, (2.0 - vf * 0.4) * u, None);
                }
            }
            // Delicate kintsugi champagne-gold hairline vein
            br.SetColor(&rgba(196, 156, 74, 0.58));
            for s in 0..segs {
                let f0 = s as f32 / segs as f32;
                let f1 = (s + 1) as f32 / segs as f32;
                let y0 = sr.top + h * 0.54 + (f0 * 4.8 + 1.1).sin() * (h * 0.20) + (f0 * 11.0).cos() * (1.8 * u);
                let y1 = sr.top + h * 0.54 + (f1 * 4.8 + 1.1).sin() * (h * 0.20) + (f1 * 11.0).cos() * (1.8 * u);
                rt.DrawLine(Vector2 { X: sr.left + w * f0, Y: y0 }, Vector2 { X: sr.left + w * f1, Y: y1 }, br, 0.95 * u, None);
            }
            // Polished stone specular reflection sheen
            let p_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.42) },
                D2D1_GRADIENT_STOP { position: 0.42, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sr.top }, Vector2 { X: sr.left, Y: sr.bottom }, &p_stops) {
                rt.FillRectangle(&sr, &g);
            }
        }
        DockArtLayer::OiledWalnutWood => {
            // Flowing hand-oiled American black walnut wood grain fibers
            let segs = 26;
            let mut ry = sr.top + 2.5 * u;
            let mut idx = 0usize;
            while ry < sr.bottom - 1.5 * u {
                let fi = idx as f32;
                if idx % 3 == 0 {
                    br.SetColor(&rgba(24, 12, 6, 0.34));
                } else {
                    br.SetColor(&rgba(148, 94, 52, 0.20));
                }
                for s in 0..segs {
                    let f0 = s as f32 / segs as f32;
                    let f1 = (s + 1) as f32 / segs as f32;
                    let y0 = ry + (f0 * 4.2 + fi * 0.45).sin() * 2.0 * u;
                    let y1 = ry + (f1 * 4.2 + fi * 0.45).sin() * 2.0 * u;
                    rt.DrawLine(Vector2 { X: sr.left + w * f0, Y: y0 }, Vector2 { X: sr.left + w * f1, Y: y1 }, br, 1.05 * u, None);
                }
                ry += 3.6 * u;
                idx += 1;
            }
            // Satin lacquer sheen + inlaid champagne-brass studio accent groove
            let oil_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 224, 178, 0.16) },
                D2D1_GRADIENT_STOP { position: 0.38, color: rgba(255, 224, 178, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sr.top }, Vector2 { X: sr.left, Y: sr.bottom }, &oil_stops) {
                rt.FillRectangle(&sr, &g);
            }
            br.SetColor(&rgba(218, 174, 96, 0.56));
            rt.DrawLine(Vector2 { X: sr.left + 8.0 * u, Y: sr.top + 3.0 * u }, Vector2 { X: sr.right - 8.0 * u, Y: sr.top + 3.0 * u }, br, 0.9 * u, None);
        }
        DockArtLayer::GlacierCrystalIce => {
            // Translucent alpine glacial subsurface glow + crystalline internal fractures
            let ice_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(232, 250, 255, 0.34) },
                D2D1_GRADIENT_STOP { position: 0.48, color: rgba(124, 210, 244, 0.12) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(34, 118, 168, 0.24) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sr.top }, Vector2 { X: sr.left, Y: sr.bottom }, &ice_stops) {
                rt.FillRectangle(&sr, &g);
            }
            // Angular crystal fracture hairlines
            br.SetColor(&rgba(224, 248, 255, 0.34));
            let cracks = [
                (0.14f32, 0.0f32, 0.22f32, 0.52f32, 0.19f32, 1.0f32),
                (0.48, 0.0, 0.43, 0.44, 0.52, 1.0),
                (0.78, 0.0, 0.84, 0.58, 0.76, 1.0),
            ];
            for &(x0, y0, x1, y1, x2, y2) in &cracks {
                rt.DrawLine(Vector2 { X: sr.left + w * x0, Y: sr.top + h * y0 }, Vector2 { X: sr.left + w * x1, Y: sr.top + h * y1 }, br, 0.85 * u, None);
                rt.DrawLine(Vector2 { X: sr.left + w * x1, Y: sr.top + h * y1 }, Vector2 { X: sr.left + w * x2, Y: sr.top + h * y2 }, br, 0.75 * u, None);
            }
            // Animated alpine frost sparkle glints
            for i in 0..8 {
                let fi = i as f32;
                let tw = (0.5 + 0.5 * (t * 2.2 + fi * 1.9).sin()).powi(2);
                let gx = sr.left + w * (0.09 + fi * 0.115);
                let gy = sr.top + h * (0.22 + ((i * 37) % 56) as f32 * 0.01);
                br.SetColor(&rgba(244, 254, 255, 0.22 + 0.62 * tw));
                rt.DrawLine(Vector2 { X: gx - 2.6 * u, Y: gy }, Vector2 { X: gx + 2.6 * u, Y: gy }, br, 0.8 * u, None);
                rt.DrawLine(Vector2 { X: gx, Y: gy - 2.6 * u }, Vector2 { X: gx, Y: gy + 2.6 * u }, br, 0.8 * u, None);
            }
        }
        DockArtLayer::WarmLinenDusk => {
            // Authentic woven natural oatmeal linen fabric warp & weft micro-weave
            br.SetColor(&rgba(148, 128, 108, 0.14));
            let mut y = sr.top + 2.5 * u;
            while y < sr.bottom - 1.5 * u {
                rt.DrawLine(Vector2 { X: sr.left, Y: y }, Vector2 { X: sr.right, Y: y }, br, 0.65 * u, None);
                y += 3.2 * u;
            }
            br.SetColor(&rgba(166, 146, 124, 0.11));
            let mut x = sr.left + 3.0 * u;
            while x < sr.right - 1.5 * u {
                rt.DrawLine(Vector2 { X: x, Y: sr.top }, Vector2 { X: x, Y: sr.bottom }, br, 0.65 * u, None);
                x += 4.2 * u;
            }
            // Warm dusk reading-lamp calming glow sweep
            let dusk_x = sr.left + w * (0.5 + 0.22 * (t * 0.35).sin());
            let d_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 226, 184, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.5, color: rgba(255, 224, 182, 0.22) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 226, 184, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: dusk_x - 60.0 * u, Y: sr.top }, Vector2 { X: dusk_x + 60.0 * u, Y: sr.bottom }, &d_stops) {
                rt.FillRectangle(&sr, &g);
            }
            // Tailored stitched linen edge hem
            br.SetColor(&rgba(154, 126, 100, 0.38));
            let mut hx = sr.left + 8.0 * u;
            while hx < sr.right - 8.0 * u {
                rt.DrawLine(Vector2 { X: hx, Y: sr.bottom - 3.6 * u }, Vector2 { X: hx + 3.5 * u, Y: sr.bottom - 3.6 * u }, br, 0.85 * u, None);
                hx += 6.5 * u;
            }
        }
        DockArtLayer::AbyssalTrench | DockArtLayer::GoldenHourHorizon => {
            // Rendered natively via realistic_pbr::draw_pbr_surface_clipped
        }
        DockArtLayer::MacTahoeGlass => {
            // Authentic Apple macOS 26 Tahoe / visionOS crystal-clear optical glass optics:
            // Pure low-haze lens curvature with ZERO opaque white top/bottom bars so the live GPU
            // blurred & saturated wallpaper gleams straight through the dock!
            let (tint_a, tint_b) = wp_pal
                .map(|p| (p.accent_light, p.accent))
                .unwrap_or(((228, 242, 255), (242, 246, 255)));

            // 1) Whisper-delicate upper curved-glass specular lip (confined to top 18% — zero center milk!)
            let top_lens = D2D_RECT_F {
                left: sr.left + 0.5 * u,
                top: sr.top + 0.5 * u,
                right: sr.right - 0.5 * u,
                bottom: sr.top + (h * 0.18).max(4.5 * u),
            };
            let top_stops = [
                D2D1_GRADIENT_STOP { position: 0.00, color: rgba(255, 255, 255, (0.095 + 0.04 * hover_mix) * av) },
                D2D1_GRADIENT_STOP { position: 0.35, color: rgba(255, 255, 255, (0.032 + 0.02 * hover_mix) * av) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(g) = create_grad(
                rt,
                Vector2 { X: top_lens.left, Y: top_lens.top },
                Vector2 { X: top_lens.left, Y: top_lens.bottom },
                &top_stops,
            ) {
                rt.FillRectangle(&top_lens, &g);
            }

            // 2) Feather-light bottom optical edge bounce
            let bot_lens = D2D_RECT_F {
                left: sr.left + 0.5 * u,
                top: sr.bottom - (h * 0.14).max(3.5 * u),
                right: sr.right - 0.5 * u,
                bottom: sr.bottom - 0.5 * u,
            };
            let bot_stops = [
                D2D1_GRADIENT_STOP { position: 0.00, color: rgba(255, 255, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgba(255, 255, 255, (0.055 + 0.03 * hover_mix) * av) },
            ];
            if let Some(bg) = create_grad(
                rt,
                Vector2 { X: bot_lens.left, Y: bot_lens.top },
                Vector2 { X: bot_lens.left, Y: bot_lens.bottom },
                &bot_stops,
            ) {
                rt.FillRectangle(&bot_lens, &bg);
            }

            // 3) Subtle curved-cap refraction glint on left & right capsule bends
            let cap_w = (h * 0.24).min(w * 0.10).max(4.0 * u);
            let l_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(tint_a.0, tint_a.1, tint_a.2, 0.055 * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(lg) = create_grad(
                rt,
                Vector2 { X: sr.left, Y: sr.top },
                Vector2 { X: sr.left + cap_w, Y: sr.top },
                &l_stops,
            ) {
                rt.FillRectangle(
                    &D2D_RECT_F { left: sr.left, top: sr.top, right: sr.left + cap_w, bottom: sr.bottom },
                    &lg,
                );
            }
            let r_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(tint_b.0, tint_b.1, tint_b.2, 0.050 * av) },
            ];
            if let Some(rg) = create_grad(
                rt,
                Vector2 { X: sr.right - cap_w, Y: sr.top },
                Vector2 { X: sr.right, Y: sr.top },
                &r_stops,
            ) {
                rt.FillRectangle(
                    &D2D_RECT_F { left: sr.right - cap_w, top: sr.top, right: sr.right, bottom: sr.bottom },
                    &rg,
                );
            }

            // 4) Interactive cursor-tracking wet-glass sheen (ONLY visible while hovering!)
            if hover_mix > 0.02 {
                let beam_a = 0.12 * hover_mix * av;
                if is_vertical {
                    let fy = sr.top + h * focus_axis;
                    let span = (h * 0.18).clamp(24.0 * u, 76.0 * u);
                    let s_stops = [
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                        D2D1_GRADIENT_STOP { position: 0.50, color: rgba(255, 255, 255, beam_a) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
                    ];
                    if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: fy - span }, Vector2 { X: sr.left, Y: fy + span }, &s_stops) {
                        rt.FillRectangle(&sr, &g);
                    }
                } else {
                    let fx = sr.left + w * focus_axis;
                    let span = (w * 0.16).clamp(32.0 * u, 92.0 * u);
                    let s_stops = [
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                        D2D1_GRADIENT_STOP { position: 0.50, color: rgba(255, 255, 255, beam_a) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
                    ];
                    if let Some(g) = create_grad(rt, Vector2 { X: fx - span, Y: sr.top }, Vector2 { X: fx + span, Y: sr.bottom }, &s_stops) {
                        rt.FillRectangle(&sr, &g);
                    }
                }
            }
        }
        DockArtLayer::LiquidGlassRefract => {
            // Optical liquid-glass refraction: refined upper meniscus + cursor-tracking specular prism + lower light bounce,
            // scaled smoothly by `av` (`Dock Shelf / Card Opacity`) and wallpaper-tinted when Match Wallpaper is active.
            let (tint_a, tint_b) = wp_pal
                .map(|p| (p.accent_light, p.accent))
                .unwrap_or(((186, 232, 255), (214, 238, 255)));
            let dome = D2D_RECT_F {
                left: sr.left + 3.0 * u,
                top: sr.top + 0.8 * u,
                right: sr.right - 3.0 * u,
                bottom: sr.top + h * 0.42,
            };
            let dome_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, (0.18 + 0.07 * hover_mix) * av) },
                D2D1_GRADIENT_STOP { position: 0.55, color: rgba(tint_a.0, tint_a.1, tint_a.2, 0.06 * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: dome.left, Y: dome.top }, Vector2 { X: dome.left, Y: dome.bottom }, &dome_stops) {
                rt.FillRectangle(&dome, &g);
            }
            // Cursor-tracking optical specular refraction band
            let beam_a = (0.11 + 0.19 * hover_mix) * av;
            if is_vertical {
                let fy = sr.top + h * focus_axis;
                let span = (h * 0.24).clamp(32.0 * u, 96.0 * u);
                let s_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.38, color: rgba(tint_a.0, tint_a.1, tint_a.2, beam_a * 0.65) },
                    D2D1_GRADIENT_STOP { position: 0.50, color: rgba(255, 255, 255, beam_a) },
                    D2D1_GRADIENT_STOP { position: 0.62, color: rgba(tint_b.0, tint_b.1, tint_b.2, beam_a * 0.60) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
                ];
                if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: fy - span }, Vector2 { X: sr.left, Y: fy + span }, &s_stops) {
                    rt.FillRectangle(&sr, &g);
                }
            } else {
                let fx = sr.left + w * focus_axis;
                let span = (w * 0.22).clamp(38.0 * u, 118.0 * u);
                let s_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.36, color: rgba(tint_a.0, tint_a.1, tint_a.2, beam_a * 0.65) },
                    D2D1_GRADIENT_STOP { position: 0.50, color: rgba(255, 255, 255, beam_a) },
                    D2D1_GRADIENT_STOP { position: 0.64, color: rgba(tint_b.0, tint_b.1, tint_b.2, beam_a * 0.60) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
                ];
                if let Some(g) = create_grad(rt, Vector2 { X: fx - span, Y: sr.top }, Vector2 { X: fx + span, Y: sr.bottom }, &s_stops) {
                    rt.FillRectangle(&sr, &g);
                }
            }
            // Crisp upper & lower optical edge refraction highlights
            let pad_e = (h * 0.35).min(w * 0.16);
            let hl_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.25, color: rgba(255, 255, 255, (0.36 + 0.14 * hover_mix) * av) },
                D2D1_GRADIENT_STOP { position: 0.50, color: rgba(255, 255, 255, (0.58 + 0.16 * hover_mix) * av) },
                D2D1_GRADIENT_STOP { position: 0.75, color: rgba(255, 255, 255, (0.36 + 0.14 * hover_mix) * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(hg) = create_grad(
                rt,
                Vector2 { X: sr.left + pad_e, Y: sr.top + 1.2 * u },
                Vector2 { X: sr.right - pad_e, Y: sr.top + 1.2 * u },
                &hl_stops,
            ) {
                rt.DrawLine(
                    Vector2 { X: sr.left + pad_e, Y: sr.top + 1.2 * u },
                    Vector2 { X: sr.right - pad_e, Y: sr.top + 1.2 * u },
                    &hg,
                    1.25 * u,
                    None,
                );
            }
            let bot_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.50, color: rgba(tint_a.0, tint_a.1, tint_a.2, (0.30 + 0.12 * hover_mix) * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Some(bg) = create_grad(
                rt,
                Vector2 { X: sr.left + pad_e, Y: sr.bottom - 1.2 * u },
                Vector2 { X: sr.right - pad_e, Y: sr.bottom - 1.2 * u },
                &bot_stops,
            ) {
                rt.DrawLine(
                    Vector2 { X: sr.left + pad_e, Y: sr.bottom - 1.2 * u },
                    Vector2 { X: sr.right - pad_e, Y: sr.bottom - 1.2 * u },
                    &bg,
                    1.0 * u,
                    None,
                );
            }
        }
        DockArtLayer::CleanFrost => {
            // Refined architectural frosted satin top reflection + silky cursor-tracking sheen
            let hi = wp_pal.map(|p| p.accent_light).unwrap_or((255, 255, 255));
            let top_band = D2D_RECT_F {
                left: sr.left,
                top: sr.top,
                right: sr.right,
                bottom: sr.top + h * 0.40,
            };
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(hi.0, hi.1, hi.2, (0.16 + 0.06 * hover_mix) * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(hi.0, hi.1, hi.2, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sr.top }, Vector2 { X: sr.left, Y: top_band.bottom }, &stops) {
                rt.FillRectangle(&top_band, &g);
            }
            if hover_mix > 0.02 {
                let fx = if is_vertical { sr.top + h * focus_axis } else { sr.left + w * focus_axis };
                let span = if is_vertical { (h * 0.22).clamp(28.0 * u, 88.0 * u) } else { (w * 0.20).clamp(36.0 * u, 110.0 * u) };
                let h_stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, 0.0) },
                    D2D1_GRADIENT_STOP { position: 0.50, color: rgba(hi.0, hi.1, hi.2, 0.16 * hover_mix * av) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
                ];
                let (p0, p1) = if is_vertical {
                    (Vector2 { X: sr.left, Y: fx - span }, Vector2 { X: sr.left, Y: fx + span })
                } else {
                    (Vector2 { X: fx - span, Y: sr.top }, Vector2 { X: fx + span, Y: sr.top })
                };
                if let Some(g) = create_grad(rt, p0, p1, &h_stops) {
                    rt.FillRectangle(&sr, &g);
                }
            }
        }
        DockArtLayer::LuminosityBloom => {
            // Silky translucent frost infused with a gliding luminous bloom following the cursor
            let (b_pri, b_sec) = wp_pal
                .map(|p| (p.accent, p.accent_light))
                .unwrap_or(((244, 112, 156), (255, 212, 178)));
            let top_band = D2D_RECT_F {
                left: sr.left,
                top: sr.top,
                right: sr.right,
                bottom: sr.top + h * 0.45,
            };
            let t_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(b_sec.0, b_sec.1, b_sec.2, 0.20 * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(b_sec.0, b_sec.1, b_sec.2, 0.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: sr.left, Y: sr.top }, Vector2 { X: sr.left, Y: top_band.bottom }, &t_stops) {
                rt.FillRectangle(&top_band, &g);
            }
            let cx_p = if is_vertical { (sr.left + sr.right) * 0.5 } else { sr.left + w * focus_axis };
            let cy_p = if is_vertical { sr.top + h * focus_axis } else { (sr.top + sr.bottom) * 0.5 };
            let glow_a = (0.16 + 0.16 * hover_mix) * av;
            br.SetColor(&rgba(b_pri.0, b_pri.1, b_pri.2, glow_a * 0.55));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx_p, Y: cy_p },
                    radiusX: (w * 0.24).clamp(44.0 * u, 130.0 * u),
                    radiusY: (h * 0.95).max(20.0 * u),
                },
                br,
            );
            br.SetColor(&rgba(b_sec.0, b_sec.1, b_sec.2, glow_a * 0.48));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx_p, Y: cy_p },
                    radiusX: (w * 0.12).clamp(24.0 * u, 68.0 * u),
                    radiusY: (h * 0.65).max(14.0 * u),
                },
                br,
            );
        }
        DockArtLayer::TourbillonNoir => {
            // Satin anisotropic titanium sheen + precision gold filigree arcs & top bezel chapter ticks
            let top_sheen = D2D_RECT_F {
                left: sr.left + 2.0 * u,
                top: sr.top + 1.0 * u,
                right: sr.right - 2.0 * u,
                bottom: sr.top + h * 0.44,
            };
            let sheen_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 236, 206, 0.16 * av) },
                D2D1_GRADIENT_STOP { position: 0.6, color: rgba(218, 178, 138, 0.05 * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(218, 178, 138, 0.0) },
            ];
            if let Some(g) = create_grad(
                rt,
                Vector2 { X: top_sheen.left, Y: top_sheen.top },
                Vector2 { X: top_sheen.left, Y: top_sheen.bottom },
                &sheen_stops,
            ) {
                rt.FillRectangle(&top_sheen, &g);
            }
            // Subtle horology chapter micro-ticks along top & bottom inner bevel
            let tick_step = (12.0 * u).max(6.0);
            let mut tx = sr.left + 14.0 * u;
            let mut idx = 0usize;
            while tx < sr.right - 14.0 * u {
                let major = idx % 5 == 0;
                br.SetColor(&rgba(232, 194, 136, (if major { 0.28 } else { 0.12 }) * av));
                let tl = if major { 4.2 * u } else { 2.2 * u };
                rt.DrawLine(
                    Vector2 { X: tx, Y: sr.top + 2.0 * u },
                    Vector2 { X: tx, Y: sr.top + 2.0 * u + tl },
                    br,
                    0.85 * u,
                    None,
                );
                tx += tick_step;
                idx += 1;
            }
            // Twin corner balance-wheel filigree circles rotating gently
            let cy = (sr.top + sr.bottom) * 0.5;
            let gear_r = (h * 0.34).clamp(8.0 * u, 20.0 * u);
            for cx in [sr.left + gear_r + 6.0 * u, sr.right - gear_r - 6.0 * u] {
                br.SetColor(&rgba(226, 184, 128, 0.18 * av));
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: gear_r, radiusY: gear_r },
                    br,
                    0.9 * u,
                    None,
                );
                for k in 0..6usize {
                    let a = t * 0.35 + (k as f32 / 6.0) * std::f32::consts::TAU;
                    rt.DrawLine(
                        Vector2 { X: cx + a.cos() * (gear_r * 0.32), Y: cy + a.sin() * (gear_r * 0.32) },
                        Vector2 { X: cx + a.cos() * (gear_r * 0.96), Y: cy + a.sin() * (gear_r * 0.96) },
                        br,
                        0.75 * u,
                        None,
                    );
                }
            }
            // Cursor-tracking rose-gold specular glint
            let gx = sr.left + w * cx_norm.clamp(0.08, 0.92);
            br.SetColor(&rgba(255, 224, 178, (0.07 + 0.09 * hover_mix) * av));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: gx, Y: cy },
                    radiusX: (w * 0.16).clamp(32.0 * u, 96.0 * u),
                    radiusY: h * 0.8,
                },
                br,
            );
        }
        DockArtLayer::KyotoHinokiRail => {
            // Warm architectural wood-grain fibers + twin hairline antique-brass inlay rails
            let mut y = sr.top + 3.5 * u;
            let mut row = 0usize;
            while y < sr.bottom - 2.5 * u {
                let a = if row % 3 == 0 { 0.085 } else { 0.04 } * av;
                br.SetColor(&rgba(255, 232, 198, a));
                rt.DrawLine(
                    Vector2 { X: sr.left + 4.0 * u, Y: y },
                    Vector2 { X: sr.right - 4.0 * u, Y: y },
                    br,
                    0.85 * u,
                    None,
                );
                y += 4.2 * u;
                row += 1;
            }
            // Signature center horizontal satin-brass inlay pinstripe (matching Kyoto Atelier rail!)
            let mid_y = (sr.top + sr.bottom) * 0.5;
            let brass_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(214, 178, 118, 0.25 * av) },
                D2D1_GRADIENT_STOP { position: 0.5, color: rgba(246, 220, 166, 0.65 * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(214, 178, 118, 0.25 * av) },
            ];
            if let Some(bg) = create_grad(
                rt,
                Vector2 { X: sr.left + 6.0 * u, Y: mid_y },
                Vector2 { X: sr.right - 6.0 * u, Y: mid_y },
                &brass_stops,
            ) {
                rt.DrawLine(
                    Vector2 { X: sr.left + 6.0 * u, Y: mid_y },
                    Vector2 { X: sr.right - 6.0 * u, Y: mid_y },
                    &bg,
                    1.25 * u,
                    None,
                );
            }
            // Subtle endcap satin brass collars
            br.SetColor(&rgba(222, 188, 130, 0.36 * av));
            rt.DrawLine(
                Vector2 { X: sr.left + 5.0 * u, Y: sr.top + 3.0 * u },
                Vector2 { X: sr.left + 5.0 * u, Y: sr.bottom - 3.0 * u },
                br,
                1.1 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: sr.right - 5.0 * u, Y: sr.top + 3.0 * u },
                Vector2 { X: sr.right - 5.0 * u, Y: sr.bottom - 3.0 * u },
                br,
                1.1 * u,
                None,
            );
        }
        DockArtLayer::OrbitalTelemetryDeck => {
            // Aerospace stealth deck: electric cyan horizon bar + corner telemetry brackets + ruler ticks
            let hor_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(86, 220, 255, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.28, color: rgba(86, 220, 255, 0.22 * av) },
                D2D1_GRADIENT_STOP { position: 0.72, color: rgba(124, 107, 255, 0.22 * av) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(124, 107, 255, 0.0) },
            ];
            if let Some(hg) = create_grad(
                rt,
                Vector2 { X: sr.left, Y: sr.top + 2.0 * u },
                Vector2 { X: sr.right, Y: sr.top + 2.0 * u },
                &hor_stops,
            ) {
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: sr.left + 6.0 * u,
                        top: sr.top + 1.0 * u,
                        right: sr.right - 6.0 * u,
                        bottom: sr.top + 3.2 * u,
                    },
                    &hg,
                );
            }
            // Razor cyan corner aerospace brackets
            br.SetColor(&rgba(96, 226, 255, 0.82 * av));
            let blen = 12.0 * u;
            let bdrop = 8.0 * u;
            // Top-left & top-right corner markers
            rt.DrawLine(
                Vector2 { X: sr.left + 8.0 * u, Y: sr.top + 4.0 * u },
                Vector2 { X: sr.left + 8.0 * u + blen, Y: sr.top + 4.0 * u },
                br,
                1.35 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: sr.left + 8.0 * u, Y: sr.top + 4.0 * u },
                Vector2 { X: sr.left + 4.0 * u, Y: sr.top + 4.0 * u + bdrop },
                br,
                1.35 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: sr.right - 8.0 * u - blen, Y: sr.top + 4.0 * u },
                Vector2 { X: sr.right - 8.0 * u, Y: sr.top + 4.0 * u },
                br,
                1.35 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: sr.right - 8.0 * u, Y: sr.top + 4.0 * u },
                Vector2 { X: sr.right - 4.0 * u, Y: sr.top + 4.0 * u + bdrop },
                br,
                1.35 * u,
                None,
            );
            // Subtle telemetry ruler ticks along bottom edge
            let mut tx = sr.left + 22.0 * u;
            let step = (10.0 * u).max(5.0);
            let mut k = 0usize;
            while tx < sr.right - 22.0 * u {
                let maj = k % 4 == 0;
                br.SetColor(&rgba(96, 226, 255, (if maj { 0.30 } else { 0.12 }) * av));
                let th = if maj { 4.0 * u } else { 2.0 * u };
                rt.DrawLine(
                    Vector2 { X: tx, Y: sr.bottom - 2.0 * u - th },
                    Vector2 { X: tx, Y: sr.bottom - 2.0 * u },
                    br,
                    0.85 * u,
                    None,
                );
                tx += step;
                k += 1;
            }
            // Sweeping orbital telemetry pulse
            let scan_t = (t * 0.22).fract();
            let sx = sr.left + (0.08 + scan_t * 0.84) * w;
            br.SetColor(&rgba(96, 226, 255, (0.09 + 0.08 * hover_mix) * av));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: sx, Y: (sr.top + sr.bottom) * 0.5 },
                    radiusX: (w * 0.14).clamp(28.0 * u, 82.0 * u),
                    radiusY: h * 0.72,
                },
                br,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_shelf_rims(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    sr: D2D_RECT_F,
    rad: f32,
    spec: &DockVisualSpec,
    cfg: &AppConfig,
    pal: &ThemePalette,
    cham_geo: Option<&ID2D1PathGeometry>,
    u: f32,
    is_preview: bool,
    rim_vis: f32,
) {
    let rv = rim_vis.clamp(0.0, 1.0);
    if rv <= 0.005 {
        return;
    }
    if cham_geo.is_none() && spec.layout != DockLayoutKind::FullEdgeTaskbar {
        let inner_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: sr.left + 1.0 * u,
                top: sr.top + 1.0 * u,
                right: sr.right - 1.0 * u,
                bottom: sr.bottom - 1.0 * u,
            },
            radiusX: (rad - 1.0 * u).max(1.0),
            radiusY: (rad - 1.0 * u).max(1.0),
        };
        br.SetColor(&rgba(spec.rim_inner.0, spec.rim_inner.1, spec.rim_inner.2, spec.rim_inner.3 * rv));
        rt.DrawRoundedRectangle(&inner_rr, br, 1.0 * u, None);
    }

    let (or, og, ob, oa) = if cfg.amber_border
        && (cfg.tb_match_wallpaper
            || cfg.tb_viz_color_mode == crate::config::VizColorMode::CustomAccent)
    {
        (pal.rim.0, pal.rim.1, pal.rim.2, spec.rim_outer.3.max(0.76))
    } else if !cfg.amber_border && !spec.light_mode_paper {
        (218, 230, 245, 0.25)
    } else {
        spec.rim_outer
    };
    br.SetColor(&rgba(or, og, ob, oa * rv));
    if let Some(geo) = cham_geo {
        rt.DrawGeometry(geo, br, 1.35 * u, None);
        if spec.art == DockArtLayer::CyberHud {
            let bl = if is_preview { 6.5 * u } else { 13.0 * u };
            let cut = if is_preview { 6.0 * u } else { 11.0 * u };
            br.SetColor(&rgba(255, 62, 134, 0.92));
            rt.DrawLine(Vector2 { X: sr.left, Y: sr.top + cut + bl }, Vector2 { X: sr.left, Y: sr.top + cut }, br, 2.0 * u, None);
            rt.DrawLine(Vector2 { X: sr.left + cut, Y: sr.top }, Vector2 { X: sr.left + cut + bl, Y: sr.top }, br, 2.0 * u, None);
            rt.DrawLine(Vector2 { X: sr.right, Y: sr.bottom - cut - bl }, Vector2 { X: sr.right, Y: sr.bottom - cut }, br, 2.0 * u, None);
            rt.DrawLine(Vector2 { X: sr.right - cut, Y: sr.bottom }, Vector2 { X: sr.right - cut - bl, Y: sr.bottom }, br, 2.0 * u, None);
        }
    } else if spec.layout == DockLayoutKind::FullEdgeTaskbar {
        // Crisp horizon line along open interior edge (top line when docked at bottom, bottom when top, etc.)
        match cfg.mac_dock_edge {
            MacDockEdge::Bottom => {
                rt.DrawLine(Vector2 { X: sr.left, Y: sr.top + 0.8 * u }, Vector2 { X: sr.right, Y: sr.top + 0.8 * u }, br, 1.4 * u, None);
            }
            MacDockEdge::Top => {
                rt.DrawLine(Vector2 { X: sr.left, Y: sr.bottom - 0.8 * u }, Vector2 { X: sr.right, Y: sr.bottom - 0.8 * u }, br, 1.4 * u, None);
            }
            MacDockEdge::Left => {
                rt.DrawLine(Vector2 { X: sr.right - 0.8 * u, Y: sr.top }, Vector2 { X: sr.right - 0.8 * u, Y: sr.bottom }, br, 1.4 * u, None);
            }
            MacDockEdge::Right => {
                rt.DrawLine(Vector2 { X: sr.left + 0.8 * u, Y: sr.top }, Vector2 { X: sr.left + 0.8 * u, Y: sr.bottom }, br, 1.4 * u, None);
            }
        }
    } else {
        let outer_rr = D2D1_ROUNDED_RECT { rect: sr, radiusX: rad, radiusY: rad };
        if cfg.tb_theme == TaskbarTheme::AutumnCrystal && cfg.amber_border {
            // Signature AutumnCrystal soft luminous outer amber halo + crisp crystal rim (zero dark line)
            br.SetColor(&rgba(or, og, ob, (oa * 0.24 * rv).min(0.45)));
            rt.DrawRoundedRectangle(&outer_rr, br, 2.8 * u, None);
            br.SetColor(&rgba(or, og, ob, (oa * rv).min(0.98)));
            rt.DrawRoundedRectangle(&outer_rr, br, 1.35 * u, None);
        } else {
            rt.DrawRoundedRectangle(&outer_rr, br, if spec.light_mode_paper { 1.4 * u } else { 1.2 * u }, None);
        }
    }
}

pub unsafe fn draw_dock_divider(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    shelf_r: D2D_RECT_F,
    theme: TaskbarTheme,
    is_vertical: bool,
    u: f32,
) {
    let spec = dock_spec(theme);
    if spec.layout == DockLayoutKind::IndependentOrbs {
        return;
    }
    br.SetColor(&rgba(spec.divider.0, spec.divider.1, spec.divider.2, spec.divider.3));
    if is_vertical {
        let span = (shelf_r.right - shelf_r.left) * 0.54;
        rt.DrawLine(
            Vector2 { X: cx - span * 0.5, Y: cy },
            Vector2 { X: cx + span * 0.5, Y: cy },
            br,
            if spec.art == DockArtLayer::BauhausPrimary { 2.0 * u } else { 1.2 * u },
            None,
        );
    } else {
        let span = (shelf_r.bottom - shelf_r.top) * 0.54;
        rt.DrawLine(
            Vector2 { X: cx, Y: cy - span * 0.5 },
            Vector2 { X: cx, Y: cy + span * 0.5 },
            br,
            if spec.art == DockArtLayer::BauhausPrimary { 2.0 * u } else { 1.2 * u },
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dock_slot_fx(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    slot_rect: D2D_RECT_F,
    icon_cx: f32,
    icon_cy: f32,
    sz: f32,
    shelf_r: D2D_RECT_F,
    theme: TaskbarTheme,
    is_hovered: bool,
    is_active: bool,
    has_windows: bool,
    is_flashing: bool,
    is_vertical: bool,
    anim_phase: f32,
    idx: usize,
    u: f32,
) {
    let _ = is_flashing;
    let is_flashing = false;
    let card_k = active_dock_card_alpha();
    let spec = dock_spec(theme);
    if spec.layout == DockLayoutKind::IndependentOrbs {
        let slot_w = (slot_rect.right - slot_rect.left).max(0.0);
        let slot_h = (slot_rect.bottom - slot_rect.top).max(0.0);
        let is_wide_non_app = (!is_vertical && slot_w > sz * 1.32) || (is_vertical && slot_h > sz * 1.32);
        if is_wide_non_app {
            if card_k <= 0.01 {
                return;
            }
            let pad_x = if slot_w <= 32.0 * u { 0.5 * u } else { 1.0 * u };
            let pad_y = if slot_h <= 32.0 * u { 1.5 * u } else { 3.0 * u };
            let pill_r = D2D_RECT_F {
                left: slot_rect.left + pad_x,
                top: slot_rect.top + pad_y,
                right: slot_rect.right - pad_x,
                bottom: slot_rect.bottom - pad_y,
            };
            let pill_h = (pill_r.bottom - pill_r.top).max(8.0 * u);
            let rad_p = (pill_h * 0.48).min(15.0 * u);
            let rr = D2D1_ROUNDED_RECT {
                rect: pill_r,
                radiusX: rad_p,
                radiusY: rad_p,
            };
            // Subtle elevation drop shadow under detached tray/clock capsules
            if theme.uses_clean_dock_architecture() && theme != TaskbarTheme::BorderlessGhost {
                let sh_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: pill_r.left - 1.0 * u,
                        top: pill_r.top + 1.5 * u,
                        right: pill_r.right + 1.0 * u,
                        bottom: pill_r.bottom + 2.8 * u,
                    },
                    radiusX: rad_p + 1.0 * u,
                    radiusY: rad_p + 1.0 * u,
                };
                br.SetColor(&rgba(0, 0, 0, (if spec.light_mode_paper { 0.16 } else { 0.30 }) * card_k));
                rt.FillRoundedRectangle(&sh_rr, br);
            }
            let is_ghost_pill = matches!(
                theme,
                TaskbarTheme::InvisibleGhostDock | TaskbarTheme::BorderlessGhost
            );
            let bg_a = (if is_ghost_pill {
                if is_hovered { 0.68 } else { 0.46 }
            } else if spec.light_mode_paper {
                if is_hovered { 0.98 } else { 0.94 }
            } else if theme.uses_clean_dock_architecture() {
                if is_hovered { 0.96 } else { 0.90 }
            } else if is_hovered {
                0.88
            } else {
                0.76
            }) * card_k;
            br.SetColor(&rgba(spec.bg_mid.0, spec.bg_mid.1, spec.bg_mid.2, bg_a));
            rt.FillRoundedRectangle(&rr, br);
            if is_ghost_pill {
                let (rr_c, rg_c, rb_c, ra_c) = if is_hovered {
                    (spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.54 * card_k)
                } else {
                    (210, 228, 250, 0.20 * card_k)
                };
                br.SetColor(&rgba(rr_c, rg_c, rb_c, ra_c));
                rt.DrawRoundedRectangle(&rr, br, 1.0 * u, None);
            } else if spec.light_mode_paper {
                br.SetColor(&if is_hovered {
                    rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.70 * card_k)
                } else {
                    rgba(186, 192, 212, 0.54 * card_k)
                });
                rt.DrawRoundedRectangle(&rr, br, 1.05 * u, None);
            } else {
                let rim_a = (if is_hovered { 0.88 } else { 0.46 }) * card_k;
                br.SetColor(&rgba(
                    spec.rim_outer.0,
                    spec.rim_outer.1,
                    spec.rim_outer.2,
                    rim_a,
                ));
                rt.DrawRoundedRectangle(&rr, br, 1.15 * u, None);
            }
            return;
        }
        draw_standalone_orb_node(rt, d2d, br, icon_cx, icon_cy, sz, theme, is_hovered, anim_phase, idx, u);
        if is_flashing {
            let pulse = 0.40 + 0.60 * (anim_phase * 5.2).sin().abs();
            let node_r = sz * 0.62;
            br.SetColor(&rgba(255, 168, 44, 0.28 * pulse));
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icon_cx, Y: icon_cy }, radiusX: node_r * 1.15, radiusY: node_r * 1.15 }, br);
            br.SetColor(&rgba(255, 196, 72, 0.92 * pulse));
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icon_cx, Y: icon_cy }, radiusX: node_r, radiusY: node_r }, br, 1.8 * u, None);
        }
        return;
    }

    let flash_pulse = if is_flashing {
        0.42 + 0.58 * (anim_phase * 5.2).sin().abs()
    } else {
        0.0
    };

    // Slot-level frames / buttons per structural architecture!
    match spec.layout {
        DockLayoutKind::FullEdgeTaskbar => {
            if card_k <= 0.01 && !is_flashing {
                return;
            }
            if matches!(
                theme,
                TaskbarTheme::BlobLight
                    | TaskbarTheme::AerisGlassLight
                    | TaskbarTheme::CleanSlateCards
            ) {
                let sw = (slot_rect.right - slot_rect.left).max(8.0);
                let sh = (slot_rect.bottom - slot_rect.top).max(8.0);
                let min_s = sw.min(sh);
                match theme {
                    TaskbarTheme::BlobLight => {
                        // Windhawk Blob Light: elevated pure-white rounded pill blobs over ice-gray ribbon
                        let pad = 1.5 * u;
                        let br_r = D2D_RECT_F {
                            left: slot_rect.left + pad,
                            top: slot_rect.top + pad,
                            right: slot_rect.right - pad,
                            bottom: slot_rect.bottom - pad,
                        };
                        let rad_p = (min_s * 0.44).clamp(6.0 * u, 18.0 * u);
                        let sh_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: br_r.left,
                                top: br_r.top + 1.2 * u,
                                right: br_r.right,
                                bottom: br_r.bottom + 2.2 * u,
                            },
                            radiusX: rad_p,
                            radiusY: rad_p,
                        };
                        br.SetColor(&rgba(48, 72, 114, (if is_hovered { 0.16 } else { 0.10 }) * card_k));
                        rt.FillRoundedRectangle(&sh_rr, br);
                        let rr = D2D1_ROUNDED_RECT { rect: br_r, radiusX: rad_p, radiusY: rad_p };
                        br.SetColor(&rgba(255, 255, 255, (if is_hovered || is_active { 0.99 } else { 0.92 }) * card_k));
                        rt.FillRoundedRectangle(&rr, br);
                        if is_flashing {
                            br.SetColor(&rgba(255, 162, 36, 0.32 * flash_pulse));
                            rt.FillRoundedRectangle(&rr, br);
                        }
                        br.SetColor(&if is_active || is_hovered {
                            rgba(64, 134, 242, 0.68 * card_k)
                        } else {
                            rgba(186, 200, 224, 0.42 * card_k)
                        });
                        rt.DrawRoundedRectangle(&rr, br, if is_hovered || is_active { 1.25 * u } else { 0.9 * u }, None);
                    }
                    TaskbarTheme::AerisGlassLight => {
                        // Windhawk Aeris: sharp-cornered flat icy-white translucent architectural blocks
                        let pad = 1.2 * u;
                        let br_r = D2D_RECT_F {
                            left: slot_rect.left + pad,
                            top: slot_rect.top + pad,
                            right: slot_rect.right - pad,
                            bottom: slot_rect.bottom - pad,
                        };
                        br.SetColor(&rgba(
                            255,
                            255,
                            255,
                            (if is_active { 0.72 } else if is_hovered { 0.64 } else { 0.36 }) * card_k,
                        ));
                        rt.FillRectangle(&br_r, br);
                        if is_flashing {
                            br.SetColor(&rgba(255, 162, 36, 0.34 * flash_pulse));
                            rt.FillRectangle(&br_r, br);
                        }
                        br.SetColor(&if is_active || is_hovered {
                            rgba(64, 152, 236, 0.74 * card_k)
                        } else {
                            rgba(255, 255, 255, 0.72 * card_k)
                        });
                        rt.DrawRectangle(&br_r, br, 1.0 * u, None);
                        if is_active || is_hovered {
                            br.SetColor(&rgba(46, 138, 228, 0.92 * card_k));
                            rt.FillRectangle(
                                &D2D_RECT_F {
                                    left: br_r.left,
                                    top: br_r.top,
                                    right: br_r.right,
                                    bottom: br_r.top + 2.2 * u,
                                },
                                br,
                            );
                        }
                    }
                    TaskbarTheme::CleanSlateCards => {
                        // Windhawk CleanSlate: dark-frosted bordered rounded cards with glowing cyan rim
                        let pad = 1.5 * u;
                        let br_r = D2D_RECT_F {
                            left: slot_rect.left + pad,
                            top: slot_rect.top + pad,
                            right: slot_rect.right - pad,
                            bottom: slot_rect.bottom - pad,
                        };
                        let rr = D2D1_ROUNDED_RECT {
                            rect: br_r,
                            radiusX: 5.5 * u,
                            radiusY: 5.5 * u,
                        };
                        br.SetColor(&rgba(
                            11,
                            31,
                            43,
                            (if is_active { 0.88 } else if is_hovered { 0.84 } else { 0.68 }) * card_k,
                        ));
                        rt.FillRoundedRectangle(&rr, br);
                        if is_flashing {
                            br.SetColor(&rgba(255, 162, 36, 0.34 * flash_pulse));
                            rt.FillRoundedRectangle(&rr, br);
                        }
                        br.SetColor(&if is_active || is_hovered {
                            rgba(132, 226, 240, 0.94 * card_k)
                        } else {
                            rgba(132, 226, 240, 0.30 * card_k)
                        });
                        rt.DrawRoundedRectangle(&rr, br, if is_active || is_hovered { 1.35 * u } else { 0.95 * u }, None);
                    }
                    _ => {}
                }
                return;
            }
            let rad_b = if spec.art == DockArtLayer::AquaReflect { 6.0 * u } else { 3.0 * u };
            let btn_rr = D2D1_ROUNDED_RECT {
                rect: slot_rect,
                radiusX: rad_b,
                radiusY: rad_b,
            };
            if is_flashing {
                br.SetColor(&rgba(255, 152, 36, 0.42 * flash_pulse));
                rt.FillRoundedRectangle(&btn_rr, br);
                br.SetColor(&rgba(255, 196, 74, 0.92 * flash_pulse));
                rt.DrawRoundedRectangle(&btn_rr, br, 1.4 * u, None);
            } else if is_active || has_windows || is_hovered {
                let bg_a = (if is_active { 0.34 } else if is_hovered { 0.24 } else { 0.14 }) * card_k;
                br.SetColor(&rgba(spec.dot_glow.0, spec.dot_glow.1, spec.dot_glow.2, bg_a));
                rt.FillRoundedRectangle(&btn_rr, br);
                if spec.art == DockArtLayer::AquaReflect {
                    // Upper Aero gloss sheen on taskbar tile
                    let top_r = D2D_RECT_F {
                        left: slot_rect.left + 1.0 * u,
                        top: slot_rect.top + 1.0 * u,
                        right: slot_rect.right - 1.0 * u,
                        bottom: (slot_rect.top + slot_rect.bottom) * 0.5,
                    };
                    br.SetColor(&rgba(240, 252, 255, (if is_hovered { 0.30 } else { 0.16 }) * card_k));
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: top_r, radiusX: 4.0 * u, radiusY: 4.0 * u }, br);
                }
                br.SetColor(&rgba(spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2, (if is_active { 0.72 } else { 0.36 }) * card_k));
                rt.DrawRoundedRectangle(&btn_rr, br, 1.0 * u, None);
            }
            return;
        }
        DockLayoutKind::InlineMorphRail => {
            if card_k <= 0.01 && !is_flashing {
                return;
            }
            let card_rr = D2D1_ROUNDED_RECT {
                rect: slot_rect,
                radiusX: 3.0 * u,
                radiusY: 3.0 * u,
            };
            if spec.art == DockArtLayer::PaperHalftone {
                // Hard architectural stamp shadow when hovered or active
                if is_hovered || is_active {
                    let sh_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: slot_rect.left + 3.0 * u,
                            top: slot_rect.top + 3.0 * u,
                            right: slot_rect.right + 3.0 * u,
                            bottom: slot_rect.bottom + 3.0 * u,
                        },
                        radiusX: 3.0 * u,
                        radiusY: 3.0 * u,
                    };
                    br.SetColor(&rgba(24, 22, 18, 0.28 * card_k));
                    rt.FillRoundedRectangle(&sh_rr, br);
                }
                br.SetColor(&rgba(255, 253, 248, (if is_hovered { 0.96 } else { 0.56 }) * card_k));
                rt.FillRoundedRectangle(&card_rr, br);
                if is_flashing {
                    br.SetColor(&rgba(255, 138, 28, 0.26 * flash_pulse));
                    rt.FillRoundedRectangle(&card_rr, br);
                }
                br.SetColor(&rgba(
                    if is_flashing { 216 } else { 34 },
                    if is_flashing { 82 } else { 32 },
                    28,
                    if is_flashing { 0.94 } else { (if is_hovered || is_active { 0.94 } else { 0.36 }) * card_k },
                ));
                rt.DrawRoundedRectangle(&card_rr, br, if is_hovered || is_flashing { 1.5 * u } else { 0.9 * u }, None);
            } else if spec.art == DockArtLayer::BauhausPrimary {
                br.SetColor(&rgba(50, 50, 58, (if is_hovered { 0.92 } else { 0.45 }) * card_k));
                rt.FillRoundedRectangle(&card_rr, br);
                if is_flashing {
                    br.SetColor(&rgba(255, 162, 36, 0.34 * flash_pulse));
                    rt.FillRoundedRectangle(&card_rr, br);
                }
                let col_bar = match idx % 3 {
                    0 => (62u8, 134u8, 242u8),
                    1 => (244, 196, 48),
                    _ => (228, 68, 48),
                };
                if is_hovered || has_windows {
                    br.SetColor(&rgba(col_bar.0, col_bar.1, col_bar.2, 0.92 * card_k));
                    rt.FillRectangle(
                        &D2D_RECT_F {
                            left: slot_rect.left + 3.0 * u,
                            top: slot_rect.bottom - 3.5 * u,
                            right: slot_rect.right - 3.0 * u,
                            bottom: slot_rect.bottom,
                        },
                        br,
                    );
                }
            } else {
                // Kumiko shoji sliding plaque
                br.SetColor(&rgba(76, 46, 26, (if is_hovered { 0.88 } else { 0.44 }) * card_k));
                rt.FillRoundedRectangle(&card_rr, br);
                if is_flashing {
                    br.SetColor(&rgba(255, 158, 38, 0.32 * flash_pulse));
                    rt.FillRoundedRectangle(&card_rr, br);
                }
                br.SetColor(&rgba(232, 184, 106, if is_flashing { 0.92 } else { (if is_hovered { 0.92 } else { 0.30 }) * card_k }));
                rt.DrawRoundedRectangle(&card_rr, br, if is_flashing { 1.4 * u } else { 1.0 * u }, None);
            }
            return;
        }
        DockLayoutKind::HudConsoleDeck => {
            if card_k <= 0.01 && !is_flashing {
                return;
            }
            // Custom hardware/cockpit keycap socket per slot!
            match spec.art {
                DockArtLayer::CyberHud => {
                    if let Some(f) = d2d {
                        if let Some(geo) = chamfer_geo(f, slot_rect, 6.0 * u) {
                            if is_flashing {
                                br.SetColor(&rgba(255, 156, 36, 0.30 * flash_pulse));
                                rt.FillGeometry(&geo, br, None);
                                br.SetColor(&rgba(255, 194, 68, 0.95 * flash_pulse));
                                rt.DrawGeometry(&geo, br, 1.5 * u, None);
                            } else {
                                br.SetColor(&rgba(0, 240, 255, (if is_hovered { 0.20 } else { 0.06 }) * card_k));
                                rt.FillGeometry(&geo, br, None);
                                br.SetColor(&rgba(0, 240, 255, (if is_hovered { 0.90 } else { 0.28 }) * card_k));
                                rt.DrawGeometry(&geo, br, 1.0 * u, None);
                            }
                        }
                    }
                }
                DockArtLayer::AstrolabeTicks | DockArtLayer::VacuumTubeHiFi => {
                    // Brass circular porthole / tube bezel around every icon
                    let r_port = (sz * 0.56).max(12.0 * u);
                    br.SetColor(&rgba(8, 14, 32, 0.58 * card_k));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icon_cx, Y: icon_cy }, radiusX: r_port, radiusY: r_port }, br);
                    if is_flashing {
                        br.SetColor(&rgba(255, 168, 42, 0.30 * flash_pulse));
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icon_cx, Y: icon_cy }, radiusX: r_port, radiusY: r_port }, br);
                    } else if spec.art == DockArtLayer::VacuumTubeHiFi && is_hovered {
                        br.SetColor(&rgba(255, 164, 52, 0.24 * card_k));
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icon_cx, Y: icon_cy }, radiusX: r_port * 1.06, radiusY: r_port * 1.06 }, br);
                    }
                    br.SetColor(&rgba(if is_flashing { 255 } else { 228 }, if is_flashing { 196 } else { 184 }, 92, if is_flashing { 0.94 } else { (if is_hovered { 0.94 } else { 0.48 }) * card_k }));
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icon_cx, Y: icon_cy }, radiusX: r_port, radiusY: r_port }, br, if is_flashing { 1.6 * u } else { 1.2 * u }, None);
                }
                DockArtLayer::CassetteDeck1984 => {
                    // Molded tactile ABS keycap bay with orange active rim
                    let k_rr = D2D1_ROUNDED_RECT { rect: slot_rect, radiusX: 4.0 * u, radiusY: 4.0 * u };
                    br.SetColor(&rgba(24, 22, 20, (if is_hovered { 0.72 } else { 0.48 }) * card_k));
                    rt.FillRoundedRectangle(&k_rr, br);
                    br.SetColor(&rgba(255, 148, 36, if is_flashing { 0.92 } else { (if is_hovered { 0.92 } else { 0.34 }) * card_k }));
                    rt.DrawRoundedRectangle(&k_rr, br, if is_hovered || is_flashing { 1.4 * u } else { 1.0 * u }, None);
                }
                DockArtLayer::PhosphorCrt => {
                    let l = slot_rect.left;
                    let t = slot_rect.top;
                    let r = slot_rect.right;
                    let b = slot_rect.bottom;
                    let k = 6.0 * u;
                    br.SetColor(&rgba(
                        if is_flashing { 255 } else { 76 },
                        if is_flashing { 196 } else { 255 },
                        if is_flashing { 64 } else { 132 },
                        if is_flashing { 0.96 } else { (if is_hovered { 0.96 } else { 0.34 }) * card_k },
                    ));
                    for &(x0, y0, dx, dy) in &[(l, t, k, k), (r, t, -k, k), (l, b, k, -k), (r, b, -k, -k)] {
                        rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x0 + dx, Y: y0 }, br, if is_hovered || is_flashing { 1.5 * u } else { 0.9 * u }, None);
                        rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x0, Y: y0 + dy }, br, if is_hovered || is_flashing { 1.5 * u } else { 0.9 * u }, None);
                    }
                }
                _ => {
                    let k_rr = D2D1_ROUNDED_RECT { rect: slot_rect, radiusX: 5.0 * u, radiusY: 5.0 * u };
                    if is_flashing {
                        br.SetColor(&rgba(255, 160, 42, 0.32 * flash_pulse));
                        rt.FillRoundedRectangle(&k_rr, br);
                        br.SetColor(&rgba(255, 198, 72, 0.94 * flash_pulse));
                        rt.DrawRoundedRectangle(&k_rr, br, 1.4 * u, None);
                    } else {
                        br.SetColor(&rgba(spec.dot_glow.0, spec.dot_glow.1, spec.dot_glow.2, (if is_hovered { 0.22 } else { 0.08 }) * card_k));
                        rt.FillRoundedRectangle(&k_rr, br);
                        br.SetColor(&rgba(spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2, (if is_hovered { 0.85 } else { 0.30 }) * card_k));
                        rt.DrawRoundedRectangle(&k_rr, br, 1.0 * u, None);
                    }
                }
            }
            return;
        }
        _ => {}
    }

    // Per-icon animated liquid-glass squircle keycaps & One UI icon chips scaling smoothly with live fish-eye `sz`
    let slot_w = (slot_rect.right - slot_rect.left).max(0.0);
    let slot_h = (slot_rect.bottom - slot_rect.top).max(0.0);
    let is_compact_icon_slot = slot_w <= sz * 1.28 && slot_h <= sz * 1.38;
    if is_compact_icon_slot
        && matches!(
            theme,
            TaskbarTheme::Os26LiquidGlassLight
                | TaskbarTheme::Os26LiquidGlassDark
                | TaskbarTheme::OneUiLightChips
                | TaskbarTheme::OneUiDarkChips
        )
    {
        match theme {
            TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark => {
                // EXACT Issue #1 Image #1: photorealistic Apple OS26 3D frosted squircle keycap!
                let is_light = theme == TaskbarTheme::Os26LiquidGlassLight;
                let kr = sz * 0.50;
                let rad = kr * 0.56;
                let k_r = D2D_RECT_F {
                    left: icon_cx - kr,
                    top: icon_cy - kr,
                    right: icon_cx + kr,
                    bottom: icon_cy + kr,
                };
                draw_os26_liquid_glass_keycap(
                    rt,
                    d2d,
                    br,
                    k_r,
                    rad,
                    is_light,
                    is_hovered,
                    is_active,
                    u,
                    None,
                );
                if is_flashing {
                    let k_rr = D2D1_ROUNDED_RECT { rect: k_r, radiusX: rad, radiusY: rad };
                    br.SetColor(&rgba(255, 196, 68, 0.92 * flash_pulse));
                    rt.DrawRoundedRectangle(&k_rr, br, 1.6 * u, None);
                }
                return;
            }
            TaskbarTheme::OneUiLightChips | TaskbarTheme::OneUiDarkChips => {
                if card_k <= 0.01 && !is_flashing {
                    return;
                }
                // Windhawk One UI 8.5: bold rounded snow-white / obsidian squircle chips scaling with fish-eye!
                let is_white_chip = theme == TaskbarTheme::OneUiLightChips;
                let cr = sz * 0.50;
                let rad = cr * 0.54;
                let c_r = D2D_RECT_F {
                    left: icon_cx - cr,
                    top: icon_cy - cr,
                    right: icon_cx + cr,
                    bottom: icon_cy + cr,
                };
                let c_rr = D2D1_ROUNDED_RECT { rect: c_r, radiusX: rad, radiusY: rad };
                if card_k > 0.01 {
                    draw_macos_soft_shadow_alpha(rt, br, c_r, rad, false, !is_white_chip, u, card_k);
                    if is_hovered {
                        let g_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: c_r.left - 2.0 * u,
                                top: c_r.top - 2.0 * u,
                                right: c_r.right + 2.0 * u,
                                bottom: c_r.bottom + 2.0 * u,
                            },
                            radiusX: rad + 1.8 * u,
                            radiusY: rad + 1.8 * u,
                        };
                        br.SetColor(&rgba(spec.dot_glow.0, spec.dot_glow.1, spec.dot_glow.2, 0.28 * card_k));
                        rt.FillRoundedRectangle(&g_rr, br);
                    }
                    let u_tint = active_dock_tint_alpha_for(theme);
                    let chip_a = scale_dock_theme_alpha(theme, 0.96, u_tint, 0.16, 0.99) * card_k;
                    if is_white_chip {
                        let stops = [
                            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, (chip_a + 0.02 * card_k).min(0.99)) },
                            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(238, 242, 248, chip_a) },
                        ];
                        if let Some(g) = create_grad(rt, Vector2 { X: icon_cx, Y: c_r.top }, Vector2 { X: icon_cx, Y: c_r.bottom }, &stops) {
                            rt.FillRoundedRectangle(&c_rr, &g);
                        } else {
                            br.SetColor(&rgba(250, 252, 255, chip_a));
                            rt.FillRoundedRectangle(&c_rr, br);
                        }
                        br.SetColor(&if is_hovered || is_active {
                            rgba(168, 92, 255, 0.84 * card_k)
                        } else {
                            rgba(255, 255, 255, 0.90 * card_k)
                        });
                        rt.DrawRoundedRectangle(&c_rr, br, if is_hovered { 1.3 * u } else { 0.85 * u }, None);
                    } else {
                        let stops = [
                            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(32, 36, 48, chip_a) },
                            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(18, 21, 30, (chip_a + 0.01 * card_k).min(0.99)) },
                        ];
                        if let Some(g) = create_grad(rt, Vector2 { X: icon_cx, Y: c_r.top }, Vector2 { X: icon_cx, Y: c_r.bottom }, &stops) {
                            rt.FillRoundedRectangle(&c_rr, &g);
                        } else {
                            br.SetColor(&rgba(24, 28, 38, chip_a));
                            rt.FillRoundedRectangle(&c_rr, br);
                        }
                        br.SetColor(&if is_hovered || is_active {
                            rgba(76, 142, 246, 0.88 * card_k)
                        } else {
                            rgba(255, 255, 255, 0.16 * card_k)
                        });
                        rt.DrawRoundedRectangle(&c_rr, br, if is_hovered { 1.3 * u } else { 0.85 * u }, None);
                    }
                }
                if is_flashing {
                    br.SetColor(&rgba(255, 196, 68, 0.92 * flash_pulse));
                    rt.DrawRoundedRectangle(&c_rr, br, 1.5 * u, None);
                }
                return;
            }
            _ => {}
        }
    }

    // Contact shadow + attention pulse for FishEyeShelf / MultiIslandBar
    if theme.uses_clean_dock_architecture() {
        // Ultra-clean macOS / ObjectDock glass docks: zero background ovals or concentric hover rings!
        if is_flashing {
            let f_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: slot_rect.left - 1.5 * u,
                    top: slot_rect.top - 1.5 * u,
                    right: slot_rect.right + 1.5 * u,
                    bottom: slot_rect.bottom + 1.5 * u,
                },
                radiusX: sz * 0.28,
                radiusY: sz * 0.28,
            };
            br.SetColor(&rgba(255, 156, 36, 0.28 * flash_pulse));
            rt.FillRoundedRectangle(&f_rr, br);
            br.SetColor(&rgba(255, 196, 68, 0.90 * flash_pulse));
            rt.DrawRoundedRectangle(&f_rr, br, 1.4 * u, None);
        }
        return;
    }

    br.SetColor(&rgba(0, 0, 0, 0.28));
    rt.FillEllipse(
        &D2D1_ELLIPSE {
            point: Vector2 { X: icon_cx, Y: icon_cy + sz * 0.45 },
            radiusX: sz * 0.38,
            radiusY: 2.8 * u,
        },
        br,
    );
    let _ = is_vertical;
    let _ = shelf_r;
    if is_flashing {
        let f_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: slot_rect.left - 2.0 * u,
                top: slot_rect.top - 2.0 * u,
                right: slot_rect.right + 2.0 * u,
                bottom: slot_rect.bottom + 2.0 * u,
            },
            radiusX: sz * 0.26,
            radiusY: sz * 0.26,
        };
        br.SetColor(&rgba(255, 156, 36, 0.32 * flash_pulse));
        rt.FillRoundedRectangle(&f_rr, br);
        br.SetColor(&rgba(255, 196, 68, 0.90 * flash_pulse));
        rt.DrawRoundedRectangle(&f_rr, br, 1.4 * u, None);
    }
}

/// Computes indicator anchor strictly inside `shelf_r` for barless `IndependentOrbs` docks
/// so running diamonds/dots never protrude outside the layered canvas bounds.
pub fn independent_orb_indicator_anchor(
    cx: f32,
    cy: f32,
    slot_rect: D2D_RECT_F,
    shelf_r: D2D_RECT_F,
    edge: MacDockEdge,
    u: f32,
) -> (f32, f32) {
    let pad = 3.5 * u;
    match edge {
        MacDockEdge::Bottom => {
            let raw = slot_rect.bottom + 0.5 * u;
            let bound = (shelf_r.bottom - pad).max(shelf_r.top + pad);
            (cx, raw.min(bound))
        }
        MacDockEdge::Top => {
            let raw = slot_rect.top - 0.5 * u;
            let bound = (shelf_r.top + pad).min(shelf_r.bottom - pad);
            (cx, raw.max(bound))
        }
        MacDockEdge::Left => {
            let raw = slot_rect.left - 0.5 * u;
            let bound = (shelf_r.left + pad).min(shelf_r.right - pad);
            (raw.max(bound), cy)
        }
        MacDockEdge::Right => {
            let raw = slot_rect.right + 0.5 * u;
            let bound = (shelf_r.right - pad).max(shelf_r.left + pad);
            (raw.min(bound), cy)
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_indicator_dots_or_diamonds(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    spec: &DockVisualSpec,
    slot_idx: usize,
    bx: f32,
    by: f32,
    sep: f32,
    count: usize,
    is_active: bool,
    is_vertical: bool,
    u: f32,
) {
    for d_i in 0..count {
        let off = (d_i as f32 - (count - 1) as f32 * 0.5) * sep;
        let pt = if is_vertical { Vector2 { X: bx, Y: by + off } } else { Vector2 { X: bx + off, Y: by } };
        let (r, g, b) = if is_active { spec.dot_active } else { spec.dot_idle };
        if is_active && !spec.light_mode_paper {
            br.SetColor(&rgba(spec.dot_glow.0, spec.dot_glow.1, spec.dot_glow.2, 0.44));
            rt.FillEllipse(&D2D1_ELLIPSE { point: pt, radiusX: 4.2 * u, radiusY: 4.2 * u }, br);
        }
        br.SetColor(&rgba(r, g, b, if is_active { 0.98 } else { 0.80 }));

        let effective = if spec.indicator == DockIndicatorStyle::GeometricMixed {
            match slot_idx % 3 {
                0 => DockIndicatorStyle::CircleDot,
                1 => DockIndicatorStyle::SquareStamp,
                _ => DockIndicatorStyle::Diamond,
            }
        } else {
            spec.indicator
        };

        match effective {
            DockIndicatorStyle::PillBar => {
                let (rx, ry) = if is_vertical { (1.4 * u, 3.2 * u) } else { (3.2 * u, 1.4 * u) };
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: pt.X - rx, top: pt.Y - ry, right: pt.X + rx, bottom: pt.Y + ry },
                        radiusX: 1.2 * u,
                        radiusY: 1.2 * u,
                    },
                    br,
                );
            }
            DockIndicatorStyle::SquareStamp | DockIndicatorStyle::PhosphorCaret => {
                let (rx, ry) = if effective == DockIndicatorStyle::PhosphorCaret {
                    if is_vertical { (1.4 * u, 2.8 * u) } else { (2.8 * u, 1.4 * u) }
                } else {
                    let s = if is_active { 2.3 * u } else { 1.8 * u };
                    (s, s)
                };
                rt.FillRectangle(&D2D_RECT_F { left: pt.X - rx, top: pt.Y - ry, right: pt.X + rx, bottom: pt.Y + ry }, br);
            }
            DockIndicatorStyle::Diamond => {
                let s = if is_active { 2.4 * u } else { 1.9 * u };
                let rot = Matrix3x2::rotation_around(45.0, pt);
                rt.SetTransform(&rot);
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: pt.X - s, top: pt.Y - s, right: pt.X + s, bottom: pt.Y + s },
                        radiusX: 0.45 * u,
                        radiusY: 0.45 * u,
                    },
                    br,
                );
                rt.SetTransform(&Matrix3x2::identity());
            }
            DockIndicatorStyle::Star4 => {
                let s = if is_active { 3.0 * u } else { 2.3 * u };
                let core = s * 0.48;
                let rot = Matrix3x2::rotation_around(45.0, pt);
                rt.SetTransform(&rot);
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: pt.X - core, top: pt.Y - core, right: pt.X + core, bottom: pt.Y + core },
                        radiusX: 0.35 * u,
                        radiusY: 0.35 * u,
                    },
                    br,
                );
                rt.SetTransform(&Matrix3x2::identity());
                rt.DrawLine(Vector2 { X: pt.X - s, Y: pt.Y }, Vector2 { X: pt.X + s, Y: pt.Y }, br, 1.15 * u, None);
                rt.DrawLine(Vector2 { X: pt.X, Y: pt.Y - s }, Vector2 { X: pt.X, Y: pt.Y + s }, br, 1.15 * u, None);
            }
            DockIndicatorStyle::CircleDot
            | DockIndicatorStyle::AquaOrb
            | DockIndicatorStyle::EmberSpark
            | DockIndicatorStyle::GeometricMixed => {
                let rad_d = if is_active { 2.3 * u } else { 1.8 * u };
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt, radiusX: rad_d, radiusY: rad_d }, br);
            }
        }
    }
}

/// True for Windhawk squircle-tile themes (`Matter`, `Squircle`, `Pills`, `RosePine`, `Catppuccin`)
/// whose crisp running indicator pill sits cleanly INSIDE the bottom cushion of each tile.
pub fn uses_inside_tile_pill_indicator(theme: TaskbarTheme) -> bool {
    matches!(
        theme,
        TaskbarTheme::MatterTilesLight
            | TaskbarTheme::MatterTilesDark
            | TaskbarTheme::SquircleFrosted
            | TaskbarTheme::PillsDetached
            | TaskbarTheme::RosePineTiles
            | TaskbarTheme::CatppuccinTiles
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_inside_tile_pill_indicator(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    spec: &DockVisualSpec,
    cx: f32,
    cy: f32,
    slot_rect: D2D_RECT_F,
    edge: MacDockEdge,
    is_active: bool,
    u: f32,
) {
    let half_w = ((slot_rect.right - slot_rect.left) * 0.5).max(8.0 * u);
    let half_h = ((slot_rect.bottom - slot_rect.top) * 0.5).max(8.0 * u);
    let tile_half = half_w.min(half_h) * 0.96;
    let is_vertical = matches!(edge, MacDockEdge::Left | MacDockEdge::Right);
    let (r, g, b) = if is_active { spec.dot_active } else { spec.dot_idle };
    br.SetColor(&rgba(r, g, b, if is_active { 0.98 } else { 0.86 }));
    if !is_vertical {
        let pw = (if is_active { tile_half * 0.56 } else { tile_half * 0.42 }).clamp(6.0 * u, 15.0 * u);
        let ph = (tile_half * 0.145).clamp(2.2 * u, 3.6 * u);
        let py = if edge == MacDockEdge::Top {
            cy - tile_half + ph * 1.45
        } else {
            cy + tile_half - ph * 1.45
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: cx - pw * 0.5,
                top: py - ph * 0.5,
                right: cx + pw * 0.5,
                bottom: py + ph * 0.5,
            },
            radiusX: ph * 0.5,
            radiusY: ph * 0.5,
        };
        rt.FillRoundedRectangle(&rr, br);
    } else {
        let ph = (if is_active { tile_half * 0.56 } else { tile_half * 0.42 }).clamp(6.0 * u, 15.0 * u);
        let pw = (tile_half * 0.145).clamp(2.2 * u, 3.6 * u);
        let px = if edge == MacDockEdge::Left {
            cx - tile_half + pw * 1.45
        } else {
            cx + tile_half - pw * 1.45
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: px - pw * 0.5,
                top: cy - ph * 0.5,
                right: px + pw * 0.5,
                bottom: cy + ph * 0.5,
            },
            radiusX: pw * 0.5,
            radiusY: pw * 0.5,
        };
        rt.FillRoundedRectangle(&rr, br);
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dock_indicator(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    theme: TaskbarTheme,
    slot_idx: usize,
    cx: f32,
    cy: f32,
    slot_rect: D2D_RECT_F,
    shelf_r: D2D_RECT_F,
    edge: MacDockEdge,
    dot_count: usize,
    is_active: bool,
    u: f32,
) {
    if dot_count == 0 {
        return;
    }
    let spec = dock_spec(theme);
    let is_vertical = matches!(edge, MacDockEdge::Left | MacDockEdge::Right);

    if uses_inside_tile_pill_indicator(theme) {
        draw_inside_tile_pill_indicator(rt, br, &spec, cx, cy, slot_rect, edge, is_active, u);
        return;
    }

    // Wide FullEdge & InlineMorph tiles render clean edge-bar underline instead of small dots
    if matches!(spec.layout, DockLayoutKind::FullEdgeTaskbar | DockLayoutKind::InlineMorphRail) {
        let bar_w = if is_active {
            ((slot_rect.right - slot_rect.left) * 0.56).max(16.0 * u)
        } else {
            (10.0 * u).min((slot_rect.right - slot_rect.left) * 0.42)
        };
        let (r, g, b) = if is_active { spec.dot_active } else { spec.dot_idle };
        br.SetColor(&rgba(r, g, b, if is_active { 0.96 } else { 0.72 }));
        if !is_vertical {
            let y_bar = if edge == MacDockEdge::Top { slot_rect.top + 1.0 * u } else { slot_rect.bottom - 3.2 * u };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: (slot_rect.left + slot_rect.right) * 0.5 - bar_w * 0.5,
                        top: y_bar,
                        right: (slot_rect.left + slot_rect.right) * 0.5 + bar_w * 0.5,
                        bottom: y_bar + 2.4 * u,
                    },
                    radiusX: 1.2 * u,
                    radiusY: 1.2 * u,
                },
                br,
            );
        } else {
            let x_bar = if edge == MacDockEdge::Left { slot_rect.left + 1.2 * u } else { slot_rect.right - 3.6 * u };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x_bar,
                        top: cy - 6.0 * u,
                        right: x_bar + 2.4 * u,
                        bottom: cy + 6.0 * u,
                    },
                    radiusX: 1.2 * u,
                    radiusY: 1.2 * u,
                },
                br,
            );
        }
        return;
    }

    let count = dot_count.min(3);
    let sep = if spec.indicator == DockIndicatorStyle::PillBar { 7.4 * u } else { 6.2 * u };

    // Authentic Apple macOS Dock running dots: tiny crisp solid 3.8px circles tucked cleanly
    // right under each running app with ZERO neon cyan glow halo!
    if theme.is_mac_glass() {
        let edge_off = 3.6 * u;
        let (bx, by) = match edge {
            MacDockEdge::Bottom => (cx, shelf_r.bottom - edge_off),
            MacDockEdge::Top => (cx, shelf_r.top + edge_off),
            MacDockEdge::Left => (shelf_r.left + edge_off, cy),
            MacDockEdge::Right => (shelf_r.right - edge_off, cy),
        };
        let dot_rgb = spec.dot_active;
        let rad_d = if is_active { 1.95 * u } else { 1.65 * u };
        let alpha_d = if is_active { 0.90 } else { 0.62 };
        br.SetColor(&rgba(dot_rgb.0, dot_rgb.1, dot_rgb.2, alpha_d));
        for d_i in 0..count {
            let off = (d_i as f32 - (count - 1) as f32 * 0.5) * (5.4 * u);
            let pt = if is_vertical {
                Vector2 { X: bx, Y: by + off }
            } else {
                Vector2 { X: bx + off, Y: by }
            };
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt,
                    radiusX: rad_d,
                    radiusY: rad_d,
                },
                br,
            );
        }
        return;
    }

    let (bx, by) = if spec.layout == DockLayoutKind::IndependentOrbs {
        independent_orb_indicator_anchor(cx, cy, slot_rect, shelf_r, edge, u)
    } else {
        let edge_off = if matches!(
            theme,
            TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
        ) {
            3.2 * u
        } else {
            5.2 * u
        };
        match edge {
            MacDockEdge::Bottom => (cx, shelf_r.bottom - edge_off),
            MacDockEdge::Top => (cx, shelf_r.top + edge_off),
            MacDockEdge::Left => (shelf_r.left + edge_off, cy),
            MacDockEdge::Right => (shelf_r.right - edge_off, cy),
        }
    };

    draw_indicator_dots_or_diamonds(rt, br, &spec, slot_idx, bx, by, sep, count, is_active, is_vertical, u);
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dock_divider_styled(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    shelf_r: D2D_RECT_F,
    cfg: &AppConfig,
    is_vertical: bool,
    u: f32,
) {
    if !cfg.w_apps.show_separators {
        return;
    }
    let (eff_theme, spec) = resolve_widget_spec(cfg, TaskbarWidgetId::AppDock);
    let div_style = cfg.w_apps.divider_style;
    if div_style == DockDividerStyle::BlankGap {
        return;
    }
    if div_style == DockDividerStyle::InheritTheme && spec.layout == DockLayoutKind::IndependentOrbs {
        return;
    }
    if eff_theme.is_mac_glass() && div_style == DockDividerStyle::InheritTheme {
        // Authentic Apple macOS Dock vertical hairline separator (crisp 1px, ~62% height, luma-adapted)
        let wp_edge = crate::theme::resolve_wallpaper_profile(cfg).edge_zone_rgb(cfg.mac_dock_edge);
        let surf_luma = effective_dock_surface_luma(cfg, &spec, cfg.w_shelf.custom_bg_rgb, wp_edge, false);
        let col = if surf_luma > 0.50 {
            rgba(18, 24, 34, 0.24)
        } else {
            rgba(246, 250, 255, 0.24)
        };
        br.SetColor(&col);
        let mac_span = if is_vertical {
            (shelf_r.right - shelf_r.left) * 0.62
        } else {
            (shelf_r.bottom - shelf_r.top) * 0.62
        };
        if is_vertical {
            rt.DrawLine(
                Vector2 { X: cx - mac_span * 0.5, Y: cy },
                Vector2 { X: cx + mac_span * 0.5, Y: cy },
                br,
                1.0 * u,
                None,
            );
        } else {
            rt.DrawLine(
                Vector2 { X: cx, Y: cy - mac_span * 0.5 },
                Vector2 { X: cx, Y: cy + mac_span * 0.5 },
                br,
                1.0 * u,
                None,
            );
        }
        return;
    }
    br.SetColor(&rgba(spec.divider.0, spec.divider.1, spec.divider.2, spec.divider.3.max(0.42)));
    let span = if is_vertical {
        (shelf_r.right - shelf_r.left) * 0.54
    } else {
        (shelf_r.bottom - shelf_r.top) * 0.54
    };
    match div_style {
        DockDividerStyle::GlowingDiamond => {
            br.SetColor(&rgba(spec.dot_glow.0, spec.dot_glow.1, spec.dot_glow.2, 0.28));
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 5.5 * u, radiusY: 5.5 * u }, br);
            br.SetColor(&rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.92));
            let s = 3.2 * u;
            rt.DrawLine(Vector2 { X: cx - s, Y: cy }, Vector2 { X: cx + s, Y: cy }, br, 1.5 * u, None);
            rt.DrawLine(Vector2 { X: cx, Y: cy - s }, Vector2 { X: cx, Y: cy + s }, br, 1.5 * u, None);
        }
        DockDividerStyle::CyberNotch => {
            let half = span * 0.46;
            let k = 2.6 * u;
            br.SetColor(&rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.78));
            if is_vertical {
                rt.DrawLine(Vector2 { X: cx - half, Y: cy }, Vector2 { X: cx + half, Y: cy }, br, 1.3 * u, None);
                rt.DrawLine(Vector2 { X: cx - half, Y: cy - k }, Vector2 { X: cx - half, Y: cy + k }, br, 1.3 * u, None);
                rt.DrawLine(Vector2 { X: cx + half, Y: cy - k }, Vector2 { X: cx + half, Y: cy + k }, br, 1.3 * u, None);
            } else {
                rt.DrawLine(Vector2 { X: cx, Y: cy - half }, Vector2 { X: cx, Y: cy + half }, br, 1.3 * u, None);
                rt.DrawLine(Vector2 { X: cx - k, Y: cy - half }, Vector2 { X: cx + k, Y: cy - half }, br, 1.3 * u, None);
                rt.DrawLine(Vector2 { X: cx - k, Y: cy + half }, Vector2 { X: cx + k, Y: cy + half }, br, 1.3 * u, None);
            }
        }
        _ => {
            let w_line = if spec.art == DockArtLayer::BauhausPrimary { 2.0 * u } else { 1.2 * u };
            if is_vertical {
                rt.DrawLine(Vector2 { X: cx - span * 0.5, Y: cy }, Vector2 { X: cx + span * 0.5, Y: cy }, br, w_line, None);
            } else {
                rt.DrawLine(Vector2 { X: cx, Y: cy - span * 0.5 }, Vector2 { X: cx, Y: cy + span * 0.5 }, br, w_line, None);
            }
        }
    }
}

/// Computes `(card_rect, corner_radius, is_circle)` so split tray/clock/app cards in
/// `DockSlotCardStyle::MatchDockIcons` share the exact proportions and corner geometry
/// of the active dock theme's app icons.
pub(crate) fn resolve_dock_match_card_geometry(
    theme: TaskbarTheme,
    base_rect: D2D_RECT_F,
    cx: f32,
    cy: f32,
    is_vertical: bool,
    u: f32,
) -> (D2D_RECT_F, f32, bool) {
    let raw_w = (base_rect.right - base_rect.left).max(4.0);
    let raw_h = (base_rect.bottom - base_rect.top).max(4.0);
    let is_compact = if is_vertical {
        raw_h <= raw_w * 1.15
    } else {
        raw_w <= raw_h * 1.15
    };
    let rect = if is_compact {
        let side = if is_vertical {
            raw_h.clamp(22.0 * u, raw_w)
        } else {
            raw_w.clamp(22.0 * u, raw_h)
        };
        let half = side * 0.5;
        D2D_RECT_F {
            left: cx - half,
            top: cy - half,
            right: cx + half,
            bottom: cy + half,
        }
    } else {
        base_rect
    };
    let w = (rect.right - rect.left).max(4.0);
    let h = (rect.bottom - rect.top).max(4.0);
    let min_side = w.min(h);
    let is_circle = is_compact
        && matches!(
            theme,
            TaskbarTheme::BubblesDark
                | TaskbarTheme::BubblesLight
                | TaskbarTheme::BiolumAbyssDock
        );
    let rad = match theme {
        TaskbarTheme::BubblesDark
        | TaskbarTheme::BubblesLight
        | TaskbarTheme::BiolumAbyssDock => (h * 0.50).max(6.0 * u),
        TaskbarTheme::PillsDetached => {
            if is_compact {
                (min_side * 0.29).max(6.0 * u)
            } else {
                (h * 0.50).max(6.0 * u)
            }
        }
        TaskbarTheme::SquircleFrosted
        | TaskbarTheme::MatterTilesDark
        | TaskbarTheme::MatterTilesLight
        | TaskbarTheme::RosePineTiles
        | TaskbarTheme::CatppuccinTiles
        | TaskbarTheme::Os26LiquidGlassLight
        | TaskbarTheme::Os26LiquidGlassDark => (min_side * 0.26).clamp(6.0 * u, 15.0 * u),
        _ => match dock_spec(theme).shape {
            DockShelfShape::Pill => (h * 0.50).max(6.0 * u),
            DockShelfShape::Tile | DockShelfShape::FloatingZero => {
                (min_side * 0.28).clamp(6.0 * u, 14.0 * u)
            }
            DockShelfShape::Chamfer => (min_side * 0.24).clamp(5.0 * u, 11.0 * u),
        },
    };
    (rect, rad, is_circle)
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_dock_icon_matched_card(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    aligned_card_rect: D2D_RECT_F,
    icon_cx: f32,
    icon_cy: f32,
    sz: f32,
    widget_id: TaskbarWidgetId,
    eff_theme: TaskbarTheme,
    spec: &DockVisualSpec,
    brand_rgb: Option<(u8, u8, u8)>,
    custom_slot_bg: Option<u32>,
    is_hovered: bool,
    is_active: bool,
    is_vertical: bool,
    anim_phase: f32,
    idx: usize,
    u: f32,
) {
    let card_k = active_dock_card_alpha();
    if card_k <= 0.01 {
        return;
    }
    let card_w_px = (aligned_card_rect.right - aligned_card_rect.left).max(1.0);
    let card_h_px = (aligned_card_rect.bottom - aligned_card_rect.top).max(1.0);
    if widget_id == TaskbarWidgetId::AppDock
        && spec.layout == DockLayoutKind::IndependentOrbs
        && custom_slot_bg.is_none()
        && card_w_px <= card_h_px * 1.25
    {
        draw_standalone_orb_node(
            rt, d2d, br, icon_cx, icon_cy, sz, eff_theme, is_hovered, anim_phase, idx, u,
        );
        return;
    }

    let (card_rect, rad, is_circle) =
        resolve_dock_match_card_geometry(eff_theme, aligned_card_rect, icon_cx, icon_cy, is_vertical, u);

    if matches!(
        eff_theme,
        TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
    ) {
        draw_os26_liquid_glass_keycap(
            rt,
            d2d,
            br,
            card_rect,
            rad,
            eff_theme == TaskbarTheme::Os26LiquidGlassLight,
            is_hovered,
            is_active,
            u,
            custom_slot_bg,
        );
        return;
    }

    if custom_slot_bg.is_none() && eff_theme == TaskbarTheme::PrismRefractionDock {
        if let Some(f) = d2d {
            let ch = ((card_rect.bottom - card_rect.top).min(card_rect.right - card_rect.left)
                * 0.28)
                .clamp(5.0 * u, 11.0 * u);
            if let Some(geo) = chamfer_geo(f, card_rect, ch) {
                draw_macos_soft_shadow_alpha(rt, br, card_rect, rad, false, false, u, card_k);
                let stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(68, 86, 128, 0.74 * card_k) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba(28, 34, 54, 0.80 * card_k) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(58, 42, 86, 0.76 * card_k) },
                ];
                if let Some(g) = create_grad(
                    rt,
                    Vector2 { X: card_rect.left, Y: card_rect.top },
                    Vector2 { X: card_rect.right, Y: card_rect.bottom },
                    &stops,
                ) {
                    rt.FillGeometry(&geo, &g, None);
                }
                if let Some(c_geo) = chamfer_geo(
                    f,
                    D2D_RECT_F {
                        left: card_rect.left - 1.1 * u,
                        top: card_rect.top,
                        right: card_rect.right - 1.1 * u,
                        bottom: card_rect.bottom,
                    },
                    ch,
                ) {
                    br.SetColor(&rgba(86, 238, 255, (if is_hovered { 0.85 } else { 0.45 }) * card_k));
                    rt.DrawGeometry(&c_geo, br, 1.05 * u, None);
                }
                if let Some(m_geo) = chamfer_geo(
                    f,
                    D2D_RECT_F {
                        left: card_rect.left + 1.1 * u,
                        top: card_rect.top,
                        right: card_rect.right + 1.1 * u,
                        bottom: card_rect.bottom,
                    },
                    ch,
                ) {
                    br.SetColor(&rgba(255, 118, 224, (if is_hovered { 0.85 } else { 0.40 }) * card_k));
                    rt.DrawGeometry(&m_geo, br, 1.05 * u, None);
                }
                br.SetColor(&rgba(244, 250, 255, (if is_hovered { 0.92 } else { 0.56 }) * card_k));
                rt.DrawGeometry(&geo, br, 1.15 * u, None);
                return;
            }
        }
    }

    let u_tint = active_dock_tint_alpha_for(eff_theme);
    let live_hw = is_live_hw_blur_active();
    let active_hi = is_hovered || is_active;

    let (
        top_rgb,
        bot_rgb,
        rim_rgb,
        glow_rgb,
        dome_rgb,
        rim_rest_a,
        rim_hov_a,
        rim_w_rest,
        rim_w_hov,
        use_blur,
        use_fresnel,
        use_dome,
        top_edge_line,
        light_paper,
        custom_alpha,
    ) = if let Some(c_rgb) = custom_slot_bg {
        let c = unpack_rgb(c_rgb);
        (
            shade_rgb(c, 16),
            shade_rgb(c, -16),
            brand_rgb.unwrap_or_else(|| shade_rgb(c, 58)),
            c,
            (255u8, 255u8, 255u8),
            0.48,
            0.94,
            1.05 * u,
            1.65 * u,
            true,
            true,
            true,
            false,
            spec.light_mode_paper,
            Some(if active_hi { 0.92 } else { 0.80 }),
        )
    } else {
        match eff_theme {
            TaskbarTheme::BubblesDark => (
                (54, 56, 66),
                (24, 26, 32),
                (134, 168, 231),
                (134, 168, 231),
                (232, 242, 255),
                0.44,
                0.96,
                1.1 * u,
                1.75 * u,
                true,
                false,
                true,
                false,
                false,
                None,
            ),
            TaskbarTheme::BubblesLight => (
                (255, 255, 255),
                (230, 239, 252),
                (64, 134, 242),
                (84, 152, 246),
                (255, 255, 255),
                0.42,
                0.92,
                1.0 * u,
                1.65 * u,
                true,
                !active_hi,
                true,
                false,
                true,
                None,
            ),
            TaskbarTheme::PillsDetached => (
                (46, 56, 70),
                (24, 32, 42),
                (spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2),
                spec.dot_glow,
                (232, 242, 255),
                0.46,
                0.92,
                1.0 * u,
                1.5 * u,
                true,
                true,
                true,
                false,
                false,
                None,
            ),
            TaskbarTheme::SquircleFrosted => (
                (68, 54, 46),
                (28, 22, 19),
                (spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2),
                spec.dot_glow,
                (255, 242, 232),
                0.46,
                0.92,
                1.0 * u,
                1.5 * u,
                true,
                true,
                true,
                false,
                false,
                None,
            ),
            TaskbarTheme::MatterTilesLight => (
                (255, 255, 255),
                (242, 239, 249),
                if active_hi { (224, 72, 132) } else { (196, 188, 218) },
                (224, 72, 132),
                (255, 255, 255),
                0.40,
                0.68,
                0.9 * u,
                1.3 * u,
                false,
                false,
                false,
                false,
                true,
                Some(scale_dock_theme_alpha(eff_theme, 0.97, u_tint, 0.14, 0.99)),
            ),
            TaskbarTheme::MatterTilesDark => (
                (46, 37, 52),
                (34, 26, 40),
                if active_hi { (246, 184, 238) } else { (255, 255, 255) },
                (236, 108, 214),
                (255, 244, 255),
                0.10,
                0.72,
                0.85 * u,
                1.25 * u,
                false,
                false,
                false,
                true,
                false,
                Some(scale_dock_theme_alpha(eff_theme, 0.97, u_tint, 0.14, 0.99)),
            ),
            TaskbarTheme::RosePineTiles => (
                (44, 40, 66),
                (31, 29, 46),
                (235, 188, 186),
                (235, 188, 186),
                (255, 240, 240),
                0.56,
                0.96,
                1.05 * u,
                1.55 * u,
                true,
                false,
                false,
                false,
                false,
                Some(0.95),
            ),
            TaskbarTheme::CatppuccinTiles => (
                (38, 38, 56),
                (24, 24, 37),
                (180, 190, 254),
                (180, 190, 254),
                (236, 242, 255),
                0.56,
                0.96,
                1.05 * u,
                1.55 * u,
                true,
                false,
                false,
                false,
                false,
                Some(0.95),
            ),
            TaskbarTheme::BiolumAbyssDock => (
                (24, 72, 118),
                (8, 26, 54),
                (72, 244, 236),
                (58, 244, 232),
                (218, 255, 255),
                0.50,
                0.92,
                1.2 * u,
                1.55 * u,
                true,
                false,
                true,
                false,
                false,
                Some(0.84),
            ),
            TaskbarTheme::BorderlessGhost | TaskbarTheme::InvisibleGhostDock => (
                spec.bg_top,
                spec.bg_bot,
                brand_rgb.unwrap_or(spec.dot_active),
                brand_rgb.unwrap_or(spec.dot_glow),
                (232, 242, 255),
                0.18,
                0.62,
                0.9 * u,
                1.25 * u,
                true,
                false,
                false,
                false,
                spec.light_mode_paper,
                Some(if active_hi { 0.42 } else { 0.22 }),
            ),
            _ => (
                spec.bg_top,
                spec.bg_bot,
                brand_rgb.unwrap_or((spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2)),
                brand_rgb.unwrap_or(spec.dot_glow),
                if spec.light_mode_paper { (255, 255, 255) } else { (236, 244, 255) },
                0.42,
                0.88,
                1.05 * u,
                1.45 * u,
                true,
                false,
                true,
                false,
                spec.light_mode_paper,
                Some(scale_dock_theme_alpha(
                    eff_theme,
                    if active_hi { 0.88 } else { 0.72 },
                    u_tint,
                    0.10,
                    0.96,
                )),
            ),
        }
    };

    draw_macos_soft_shadow_alpha(rt, br, card_rect, rad, is_circle, light_paper, u, card_k);

    if active_hi {
        if is_circle {
            let cr = (card_rect.right - card_rect.left) * 0.5;
            br.SetColor(&rgba(glow_rgb.0, glow_rgb.1, glow_rgb.2, 0.24 * card_k));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: icon_cx, Y: icon_cy },
                    radiusX: cr + 2.5 * u,
                    radiusY: cr + 2.5 * u,
                },
                br,
            );
        } else {
            let glow_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: card_rect.left - 2.0 * u,
                    top: card_rect.top - 2.0 * u,
                    right: card_rect.right + 2.0 * u,
                    bottom: card_rect.bottom + 2.0 * u,
                },
                radiusX: rad + 1.8 * u,
                radiusY: rad + 1.8 * u,
            };
            br.SetColor(&rgba(glow_rgb.0, glow_rgb.1, glow_rgb.2, 0.22 * card_k));
            rt.FillRoundedRectangle(&glow_rr, br);
        }
    }

    let has_blur = if use_blur {
        if is_circle {
            let cr = (card_rect.right - card_rect.left) * 0.5;
            draw_backdrop_blurred_ellipse(rt, d2d, icon_cx, icon_cy, cr, cr, 0.92, 0.94 * card_k)
        } else {
            draw_backdrop_blurred_rrect(rt, d2d, card_rect, rad, 0.92, 0.94 * card_k)
        }
    } else {
        false
    };

    let fill_a = custom_alpha.unwrap_or_else(|| {
        let base_a = if live_hw {
            if light_paper { 0.36 } else { 0.34 }
        } else if has_blur {
            if light_paper { 0.48 } else { 0.46 }
        } else if light_paper {
            0.95
        } else {
            0.90
        };
        scale_dock_theme_alpha(eff_theme, base_a, u_tint, 0.08, 0.96)
    }) * card_k;

    let bot_a = if light_paper {
        fill_a
    } else {
        (fill_a + 0.08 * card_k).min(0.98)
    };
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(top_rgb.0, top_rgb.1, top_rgb.2, fill_a) },
        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(bot_rgb.0, bot_rgb.1, bot_rgb.2, bot_a) },
    ];

    let cw = card_rect.right - card_rect.left;
    let ch = card_rect.bottom - card_rect.top;
    let rr = D2D1_ROUNDED_RECT { rect: card_rect, radiusX: rad, radiusY: rad };
    if is_circle {
        let cr = cw * 0.5;
        let ell = D2D1_ELLIPSE {
            point: Vector2 { X: icon_cx, Y: icon_cy },
            radiusX: cr,
            radiusY: cr,
        };
        if let Some(g) = create_grad(rt, Vector2 { X: icon_cx, Y: card_rect.top }, Vector2 { X: icon_cx, Y: card_rect.bottom }, &stops) {
            rt.FillEllipse(&ell, &g);
        } else {
            br.SetColor(&rgba(top_rgb.0, top_rgb.1, top_rgb.2, fill_a));
            rt.FillEllipse(&ell, br);
        }
        if use_dome {
            let dome_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(dome_rgb.0, dome_rgb.1, dome_rgb.2, (if active_hi { 0.28 } else { 0.16 }) * card_k) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(dome_rgb.0, dome_rgb.1, dome_rgb.2, 0.0) },
            ];
            if let Some(rg) = create_radial_grad(
                rt,
                Vector2 { X: icon_cx, Y: icon_cy - cr * 0.62 },
                Vector2 { X: 0.0, Y: 0.0 },
                cr * 0.92,
                cr * 0.62,
                &dome_stops,
            ) {
                rt.FillEllipse(&ell, &rg);
            }
        }
        if use_fresnel {
            draw_fresnel_glass_rim_alpha(rt, br, card_rect, cr, true, light_paper, if active_hi { 1.18 } else { 0.94 }, u, card_k);
        } else {
            br.SetColor(&rgba(rim_rgb.0, rim_rgb.1, rim_rgb.2, (if active_hi { rim_hov_a } else { rim_rest_a }) * card_k));
            rt.DrawEllipse(&ell, br, if active_hi { rim_w_hov } else { rim_w_rest }, None);
        }
    } else {
        if let Some(g) = create_grad(rt, Vector2 { X: icon_cx, Y: card_rect.top }, Vector2 { X: icon_cx, Y: card_rect.bottom }, &stops) {
            rt.FillRoundedRectangle(&rr, &g);
        } else {
            br.SetColor(&rgba(top_rgb.0, top_rgb.1, top_rgb.2, fill_a));
            rt.FillRoundedRectangle(&rr, br);
        }
        if use_dome {
            let dome_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(dome_rgb.0, dome_rgb.1, dome_rgb.2, (if active_hi { 0.26 } else { 0.15 }) * card_k) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(dome_rgb.0, dome_rgb.1, dome_rgb.2, 0.0) },
            ];
            if let Some(rg) = create_radial_grad(
                rt,
                Vector2 { X: icon_cx, Y: card_rect.top + ch * 0.18 },
                Vector2 { X: 0.0, Y: 0.0 },
                (cw * 0.56).max(ch * 0.68),
                ch * 0.54,
                &dome_stops,
            ) {
                rt.FillRoundedRectangle(&rr, &rg);
            }
        } else if top_edge_line && cw > rad * 1.6 {
            br.SetColor(&rgba(dome_rgb.0, dome_rgb.1, dome_rgb.2, (if active_hi { 0.26 } else { 0.09 }) * card_k));
            rt.DrawLine(
                Vector2 { X: card_rect.left + rad * 0.72, Y: card_rect.top + 0.9 * u },
                Vector2 { X: card_rect.right - rad * 0.72, Y: card_rect.top + 0.9 * u },
                br,
                0.9 * u,
                None,
            );
        }
        if use_fresnel {
            draw_fresnel_glass_rim_alpha(rt, br, card_rect, rad, false, light_paper, if active_hi { 1.18 } else { 0.90 }, u, card_k);
        } else {
            br.SetColor(&rgba(rim_rgb.0, rim_rgb.1, rim_rgb.2, (if active_hi { rim_hov_a } else { rim_rest_a }) * card_k));
            rt.DrawRoundedRectangle(&rr, br, if active_hi { rim_w_hov } else { rim_w_rest }, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dock_slot_fx_styled(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    slot_rect: D2D_RECT_F,
    icon_cx: f32,
    icon_cy: f32,
    sz: f32,
    shelf_r: D2D_RECT_F,
    cfg: &AppConfig,
    widget_id: TaskbarWidgetId,
    brand_rgb: Option<(u8, u8, u8)>,
    is_hovered: bool,
    is_active: bool,
    has_windows: bool,
    is_flashing: bool,
    is_vertical: bool,
    anim_phase: f32,
    idx: usize,
    u: f32,
) {
    let _ = is_flashing;
    let is_flashing = false;
    if widget_id == TaskbarWidgetId::AppDock && !cfg.w_apps.show_cards {
        return;
    }
    let (eff_theme, mut spec) = resolve_widget_spec(cfg, widget_id);
    if let Some(bc) = brand_rgb {
        spec.dot_glow = bc;
        spec.dot_active = bc;
    }

    let card_style = match widget_id {
        TaskbarWidgetId::AppDock => cfg.w_apps.card_style,
        TaskbarWidgetId::SystemTray => cfg.w_tray.card_style,
        TaskbarWidgetId::Clock => cfg.w_clock.card_style,
        TaskbarWidgetId::Utilities => {
            if cfg.w_apps.card_style != DockSlotCardStyle::InheritTheme {
                cfg.w_apps.card_style
            } else {
                DockSlotCardStyle::InheritTheme
            }
        }
        _ => DockSlotCardStyle::InheritTheme,
    };
    let custom_slot_bg: Option<u32> = match widget_id {
        TaskbarWidgetId::AppDock => cfg.w_apps.custom_card_bg_rgb,
        TaskbarWidgetId::Utilities => cfg.w_util.custom_bg_rgb,
        TaskbarWidgetId::SystemTray => cfg.w_tray.custom_bg_rgb,
        TaskbarWidgetId::Clock => cfg.w_clock.custom_bg_rgb,
        _ => None,
    };
    let slot_h_px = (slot_rect.bottom - slot_rect.top).max(0.0);
    let aligned_card_rect = if !is_vertical
        && matches!(
            widget_id,
            TaskbarWidgetId::SystemTray | TaskbarWidgetId::Clock | TaskbarWidgetId::Utilities
        ) {
        let pad_x = 1.5 * u;
        let half_h = (slot_h_px * 0.50).max(13.0 * u);
        let mid_x = (slot_rect.left + slot_rect.right) * 0.5;
        let left = (slot_rect.left + pad_x).min(mid_x - 2.0 * u);
        let right = (slot_rect.right - pad_x).max(left + 4.0 * u);
        D2D_RECT_F {
            left,
            top: icon_cy - half_h,
            right,
            bottom: icon_cy + half_h,
        }
    } else if widget_id == TaskbarWidgetId::AppDock {
        normalize_compact_app_card_rect(slot_rect, icon_cx, icon_cy, sz, is_vertical)
    } else {
        slot_rect
    };
    let card_w_px = (aligned_card_rect.right - aligned_card_rect.left).max(1.0);
    let card_h_px = (aligned_card_rect.bottom - aligned_card_rect.top).max(1.0);
    let card_min_side = card_w_px.min(card_h_px);

    // Keep clean hover magnification completely free of concentric circular halo/sonic rings
    // (users who explicitly want concentric hover rings select `DockHoverAnim::RippleGlow`).
    match card_style {
        DockSlotCardStyle::MatchDockIcons => {
            draw_dock_icon_matched_card(
                rt,
                d2d,
                br,
                aligned_card_rect,
                icon_cx,
                icon_cy,
                sz,
                widget_id,
                eff_theme,
                &spec,
                brand_rgb,
                custom_slot_bg,
                is_hovered,
                is_active,
                is_vertical,
                anim_phase,
                idx,
                u,
            );
            return;
        }
        DockSlotCardStyle::MinimalNone => {
            if is_flashing {
                let pulse = 0.40 + 0.60 * (anim_phase * 5.2).sin().abs();
                let node_r = sz * 0.56;
                br.SetColor(&rgba(255, 196, 72, 0.85 * pulse));
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icon_cx, Y: icon_cy }, radiusX: node_r, radiusY: node_r }, br, 1.5 * u, None);
            }
            return;
        }
        DockSlotCardStyle::GlassPill => {
            let card_k = active_dock_card_alpha();
            if card_k <= 0.01 {
                return;
            }
            let rad = (card_min_side * 0.34).clamp(6.0 * u, 13.0 * u);
            if let Some(c_rgb) = custom_slot_bg {
                draw_custom_pill_backdrop(
                    rt,
                    br,
                    aligned_card_rect,
                    rad,
                    c_rgb,
                    (if is_hovered { 0.90 } else { 0.80 }) * card_k,
                    is_hovered,
                    is_active,
                    u,
                );
                return;
            }
            if matches!(
                eff_theme,
                TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
            ) {
                let is_light = eff_theme == TaskbarTheme::Os26LiquidGlassLight;
                let k_rad = (card_min_side * 0.28).clamp(6.0 * u, 30.0 * u);
                draw_os26_liquid_glass_keycap(
                    rt,
                    d2d,
                    br,
                    aligned_card_rect,
                    k_rad,
                    is_light,
                    is_hovered,
                    is_active,
                    u,
                    None,
                );
                return;
            }
            let rr = D2D1_ROUNDED_RECT {
                rect: aligned_card_rect,
                radiusX: rad,
                radiusY: rad,
            };
            br.SetColor(&rgba(spec.bg_top.0, spec.bg_top.1, spec.bg_top.2, (if is_hovered { 0.72 } else { 0.44 }) * card_k));
            rt.FillRoundedRectangle(&rr, br);
            let rim = brand_rgb.unwrap_or((spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2));
            br.SetColor(&rgba(rim.0, rim.1, rim.2, (if is_hovered || is_active { 0.88 } else { 0.36 }) * card_k));
            rt.DrawRoundedRectangle(&rr, br, 1.15 * u, None);
            return;
        }
        DockSlotCardStyle::ChamferOctagon => {
            let card_k = active_dock_card_alpha();
            if card_k <= 0.01 {
                return;
            }
            if let Some(f) = d2d {
                if let Some(geo) = chamfer_geo(f, aligned_card_rect, 6.0 * u) {
                    let fill_c = custom_slot_bg.map(unpack_rgb).unwrap_or_else(|| brand_rgb.unwrap_or(spec.dot_glow));
                    let fill_a = if custom_slot_bg.is_some() {
                        if is_hovered { 0.90 } else { 0.78 }
                    } else if is_hovered {
                        0.26
                    } else {
                        0.12
                    };
                    br.SetColor(&rgba(fill_c.0, fill_c.1, fill_c.2, fill_a * card_k));
                    rt.FillGeometry(&geo, br, None);
                    let glow = brand_rgb.unwrap_or(spec.dot_glow);
                    br.SetColor(&rgba(glow.0, glow.1, glow.2, (if is_hovered || is_active { 0.92 } else { 0.36 }) * card_k));
                    rt.DrawGeometry(&geo, br, 1.15 * u, None);
                }
            }
            return;
        }
        DockSlotCardStyle::FloatingOrb => {
            if let Some(c_rgb) = custom_slot_bg {
                let card_k = active_dock_card_alpha();
                if card_k > 0.01 {
                    let orb_r = if card_w_px > card_h_px * 1.25 {
                        aligned_card_rect
                    } else {
                        let r_orb = sz * 0.50;
                        D2D_RECT_F {
                            left: icon_cx - r_orb,
                            top: icon_cy - r_orb,
                            right: icon_cx + r_orb,
                            bottom: icon_cy + r_orb,
                        }
                    };
                    let rad = ((orb_r.bottom - orb_r.top) * 0.50).max(8.0 * u);
                    draw_custom_pill_backdrop(
                        rt,
                        br,
                        orb_r,
                        rad,
                        c_rgb,
                        (if is_hovered { 0.94 } else { 0.84 }) * card_k,
                        is_hovered,
                        is_active,
                        u,
                    );
                }
                return;
            }
            if card_w_px > card_h_px * 1.25 {
                let card_k = active_dock_card_alpha();
                if card_k > 0.01 {
                    let rad = (card_h_px * 0.50).max(8.0 * u);
                    let rr = D2D1_ROUNDED_RECT { rect: aligned_card_rect, radiusX: rad, radiusY: rad };
                    let fill_c = if spec.light_mode_paper { spec.bg_top } else { spec.bg_mid };
                    br.SetColor(&rgba(fill_c.0, fill_c.1, fill_c.2, (if is_hovered { 0.88 } else { 0.72 }) * card_k));
                    rt.FillRoundedRectangle(&rr, br);
                    let rim = if is_hovered || is_active { spec.dot_active } else { (spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2) };
                    br.SetColor(&rgba(rim.0, rim.1, rim.2, (if is_hovered || is_active { 0.82 } else { 0.34 }) * card_k));
                    rt.DrawRoundedRectangle(&rr, br, 1.1 * u, None);
                }
                return;
            }
            draw_standalone_orb_node(rt, d2d, br, icon_cx, icon_cy, sz, eff_theme, is_hovered, anim_phase, idx, u);
            return;
        }
        DockSlotCardStyle::FlatTile => {
            let card_k = active_dock_card_alpha();
            if card_k <= 0.01 {
                return;
            }
            let rad = (card_min_side * 0.28).clamp(5.0 * u, 11.0 * u);
            if let Some(c_rgb) = custom_slot_bg {
                draw_custom_pill_backdrop(
                    rt,
                    br,
                    aligned_card_rect,
                    rad,
                    c_rgb,
                    (if is_hovered { 0.92 } else { 0.80 }) * card_k,
                    is_hovered,
                    is_active,
                    u,
                );
                return;
            }
            let rr = D2D1_ROUNDED_RECT { rect: aligned_card_rect, radiusX: rad, radiusY: rad };
            let fill_c = if spec.light_mode_paper { spec.bg_top } else { spec.bg_mid };
            br.SetColor(&rgba(fill_c.0, fill_c.1, fill_c.2, (if is_hovered || is_active { 0.90 } else { 0.78 }) * card_k));
            rt.FillRoundedRectangle(&rr, br);
            let glow = brand_rgb.unwrap_or(spec.dot_glow);
            if is_hovered || is_active {
                br.SetColor(&rgba(glow.0, glow.1, glow.2, 0.22 * card_k));
                rt.FillRoundedRectangle(&rr, br);
            }
            br.SetColor(&rgba(spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2, (if is_hovered || is_active { 0.78 } else { 0.28 }) * card_k));
            rt.DrawRoundedRectangle(&rr, br, 1.0 * u, None);
            return;
        }
        DockSlotCardStyle::InheritTheme => {
            if matches!(widget_id, TaskbarWidgetId::SystemTray | TaskbarWidgetId::Clock)
                && custom_slot_bg.is_none()
                && matches!(
                    eff_theme,
                    TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
                )
            {
                let card_k = active_dock_card_alpha();
                if card_k > 0.01 {
                    let is_light = eff_theme == TaskbarTheme::Os26LiquidGlassLight;
                    let k_rad = (card_min_side * 0.28).clamp(6.0 * u, 30.0 * u);
                    draw_os26_liquid_glass_keycap(
                        rt,
                        d2d,
                        br,
                        aligned_card_rect,
                        k_rad,
                        is_light,
                        is_hovered,
                        is_active,
                        u,
                        None,
                    );
                }
                return;
            }
            if let Some(c_rgb) = custom_slot_bg {
                // Dedicated tray & clock capsules are drawn cleanly by their own module painters
                if matches!(widget_id, TaskbarWidgetId::SystemTray | TaskbarWidgetId::Clock) {
                    return;
                }
                let card_k = active_dock_card_alpha();
                if card_k <= 0.01 {
                    return;
                }
                let slot_w = (slot_rect.right - slot_rect.left).max(0.0);
                let slot_h = (slot_rect.bottom - slot_rect.top).max(0.0);
                let is_compact = slot_w <= sz * 1.28 && slot_h <= sz * 1.38;
                if is_compact
                    && matches!(
                        eff_theme,
                        TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
                    )
                {
                    let is_light = eff_theme == TaskbarTheme::Os26LiquidGlassLight;
                    let kr = sz * 0.50;
                    let rad = kr * 0.56;
                    let k_r = D2D_RECT_F {
                        left: icon_cx - kr,
                        top: icon_cy - kr,
                        right: icon_cx + kr,
                        bottom: icon_cy + kr,
                    };
                    draw_os26_liquid_glass_keycap(
                        rt,
                        d2d,
                        br,
                        k_r,
                        rad,
                        is_light,
                        is_hovered,
                        is_active,
                        u,
                        Some(c_rgb),
                    );
                    return;
                }
                let (tile_r, rad) = if is_compact {
                    let kr = sz * 0.50;
                    let tr = D2D_RECT_F {
                        left: icon_cx - kr,
                        top: icon_cy - kr,
                        right: icon_cx + kr,
                        bottom: icon_cy + kr,
                    };
                    let r = match eff_theme {
                        TaskbarTheme::BubblesDark | TaskbarTheme::BubblesLight => kr,
                        TaskbarTheme::AerisGlassLight => 2.0 * u,
                        _ => (kr * 0.54).clamp(5.0 * u, 18.0 * u),
                    };
                    (tr, r)
                } else {
                    let min_s = slot_w.min(slot_h);
                    (slot_rect, (min_s * 0.34).clamp(5.0 * u, 16.0 * u))
                };
                draw_custom_pill_backdrop(
                    rt,
                    br,
                    tile_r,
                    rad,
                    c_rgb,
                    (if is_hovered || is_active { 0.94 } else { 0.84 }) * card_k,
                    is_hovered,
                    is_active,
                    u,
                );
                return;
            }
        }
    }

    let eff_slot_rect = resolve_compact_app_slot_rect(
        slot_rect,
        icon_cx,
        icon_cy,
        sz,
        is_vertical,
        widget_id == TaskbarWidgetId::AppDock,
        spec.layout,
        is_active,
        has_windows,
        is_flashing,
    );
    let Some(eff_slot_rect) = eff_slot_rect else {
        return;
    };

    draw_dock_slot_fx(
        rt,
        d2d,
        br,
        eff_slot_rect,
        icon_cx,
        icon_cy,
        sz,
        shelf_r,
        eff_theme,
        is_hovered,
        is_active,
        has_windows,
        is_flashing,
        is_vertical,
        anim_phase,
        idx,
        u,
    );
}

/// Normalizes custom slot card bounds (`GlassPill`, `FlatTile`, `ChamferOctagon`, `FloatingOrb`,
/// `MatchDockIcons`) for compact zoomed app icons so magnified square icons never render wide
/// horizontal pill artifacts behind them while wide labeled taskbar buttons keep full width.
pub(crate) fn normalize_compact_app_card_rect(
    slot_rect: D2D_RECT_F,
    icon_cx: f32,
    icon_cy: f32,
    sz: f32,
    is_vertical: bool,
) -> D2D_RECT_F {
    let sw = (slot_rect.right - slot_rect.left).max(0.0);
    let sh = (slot_rect.bottom - slot_rect.top).max(0.0);
    let is_compact = if !is_vertical { sw <= sz * 1.35 } else { sh <= sz * 1.35 };
    let is_zoomed = if !is_vertical {
        sz > sh * 1.04 || sw > sh * 1.12
    } else {
        sz > sw * 1.04 || sh > sw * 1.12
    };
    if !is_compact || !is_zoomed {
        return slot_rect;
    }
    let side = sw.min(sh);
    D2D_RECT_F {
        left: icon_cx - side * 0.5,
        top: icon_cy - side * 0.5,
        right: icon_cx + side * 0.5,
        bottom: icon_cy + side * 0.5,
    }
}

/// Prevents compact app icons (no text label) from rendering elongated horizontal
/// background boxes poking out left/right behind magnified icons across all FullBar /
/// InlineMorph / HudConsoleDeck layouts (including `PillMode::FullBar` and layout overrides).
pub(crate) fn resolve_compact_app_slot_rect(
    slot_rect: D2D_RECT_F,
    icon_cx: f32,
    icon_cy: f32,
    sz: f32,
    is_vertical: bool,
    is_app_slot: bool,
    layout: DockLayoutKind,
    is_active: bool,
    has_windows: bool,
    is_flashing: bool,
) -> Option<D2D_RECT_F> {
    if !is_app_slot {
        return Some(slot_rect);
    }
    if !matches!(
        layout,
        DockLayoutKind::FullEdgeTaskbar
            | DockLayoutKind::InlineMorphRail
            | DockLayoutKind::HudConsoleDeck
    ) {
        return Some(slot_rect);
    }
    let sw = (slot_rect.right - slot_rect.left).max(0.0);
    let sh = (slot_rect.bottom - slot_rect.top).max(0.0);
    let is_compact = if !is_vertical { sw <= sz * 1.35 } else { sh <= sz * 1.35 };
    let is_zoomed = if !is_vertical {
        sz > sh * 1.04 || sw > sh * 1.12
    } else {
        sz > sw * 1.04 || sh > sw * 1.12
    };
    if !is_compact || !is_zoomed {
        return Some(slot_rect);
    }
    if !is_active && !has_windows && !is_flashing {
        return None;
    }
    let side = sw.min(sh);
    Some(D2D_RECT_F {
        left: icon_cx - side * 0.5,
        top: icon_cy - side * 0.5,
        right: icon_cx + side * 0.5,
        bottom: icon_cy + side * 0.5,
    })
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dock_indicator_styled(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    cfg: &AppConfig,
    brand_rgb: Option<(u8, u8, u8)>,
    slot_idx: usize,
    cx: f32,
    cy: f32,
    slot_rect: D2D_RECT_F,
    shelf_r: D2D_RECT_F,
    edge: MacDockEdge,
    dot_count: usize,
    is_active: bool,
    u: f32,
) {
    if dot_count == 0 || !cfg.w_apps.show_indicators {
        return;
    }
    let (eff_theme, mut spec) = resolve_widget_spec(cfg, TaskbarWidgetId::AppDock);
    if let Some(bc) = brand_rgb {
        spec.dot_active = bc;
        spec.dot_glow = bc;
    } else if cfg.tb_match_wallpaper && cfg.w_apps.custom_glow_rgb.is_none() {
        let prof = crate::theme::resolve_wallpaper_profile(cfg);
        let active_c = if spec.light_mode_paper {
            prof.on_light_accent
        } else {
            prof.primary_accent
        };
        spec.dot_active = active_c;
        spec.dot_glow = prof.secondary_accent;
        spec.dot_idle = crate::theme::blend_oklab(spec.dot_idle, active_c, 0.55);
    }
    let is_vertical = matches!(edge, MacDockEdge::Left | MacDockEdge::Right);

    if cfg.w_apps.indicator_override.is_none() && uses_inside_tile_pill_indicator(eff_theme) {
        draw_inside_tile_pill_indicator(rt, br, &spec, cx, cy, slot_rect, edge, is_active, u);
        if cfg.w_apps.show_window_count_badge && dot_count > 1 {
            let bx_b = (slot_rect.right - 7.5 * u).max(cx + 8.0 * u);
            let by_b = (slot_rect.top + 6.5 * u).min(cy - 8.0 * u);
            br.SetColor(&rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.92));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: bx_b, Y: by_b },
                    radiusX: 4.5 * u,
                    radiusY: 4.5 * u,
                },
                br,
            );
        }
        return;
    }

    // Wide FullEdge & InlineMorph tiles render clean edge-bar underline unless user explicitly overrode indicator
    if cfg.w_apps.indicator_override.is_none()
        && matches!(spec.layout, DockLayoutKind::FullEdgeTaskbar | DockLayoutKind::InlineMorphRail)
    {
        let bar_w = if is_active {
            ((slot_rect.right - slot_rect.left) * 0.56).max(16.0 * u)
        } else {
            (10.0 * u).min((slot_rect.right - slot_rect.left) * 0.42)
        };
        let (r, g, b) = if is_active { spec.dot_active } else { spec.dot_idle };
        br.SetColor(&rgba(r, g, b, if is_active { 0.96 } else { 0.72 }));
        if !is_vertical {
            let y_bar = if edge == MacDockEdge::Top { slot_rect.top + 1.0 * u } else { slot_rect.bottom - 3.2 * u };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: (slot_rect.left + slot_rect.right) * 0.5 - bar_w * 0.5,
                        top: y_bar,
                        right: (slot_rect.left + slot_rect.right) * 0.5 + bar_w * 0.5,
                        bottom: y_bar + 2.4 * u,
                    },
                    radiusX: 1.2 * u,
                    radiusY: 1.2 * u,
                },
                br,
            );
        } else {
            let x_bar = if edge == MacDockEdge::Left { slot_rect.left + 1.2 * u } else { slot_rect.right - 3.6 * u };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x_bar,
                        top: cy - 6.0 * u,
                        right: x_bar + 2.4 * u,
                        bottom: cy + 6.0 * u,
                    },
                    radiusX: 1.2 * u,
                    radiusY: 1.2 * u,
                },
                br,
            );
        }
        return;
    }

    let count = dot_count.min(3);
    let sep = if spec.indicator == DockIndicatorStyle::PillBar { 7.4 * u } else { 6.2 * u };

    // Authentic Apple macOS Dock running dots: tiny crisp solid 3.8px circles tucked cleanly
    // right under each running app with ZERO neon cyan glow halo, adapting cleanly to glass luma!
    if eff_theme.is_mac_glass()
        && cfg.w_apps.indicator_override.is_none()
        && cfg.w_apps.custom_glow_rgb.is_none()
        && brand_rgb.is_none()
    {
        let edge_off = 3.6 * u;
        let (bx, by) = match edge {
            MacDockEdge::Bottom => (cx, shelf_r.bottom - edge_off),
            MacDockEdge::Top => (cx, shelf_r.top + edge_off),
            MacDockEdge::Left => (shelf_r.left + edge_off, cy),
            MacDockEdge::Right => (shelf_r.right - edge_off, cy),
        };
        let wp_edge = crate::theme::resolve_wallpaper_profile(cfg).edge_zone_rgb(cfg.mac_dock_edge);
        let surf_luma = effective_dock_surface_luma(cfg, &spec, cfg.w_shelf.custom_bg_rgb, wp_edge, false);
        let dot_rgb = if surf_luma > 0.48 {
            (22u8, 28u8, 38u8)
        } else {
            (244u8, 248u8, 255u8)
        };
        let rad_d = if is_active { 1.95 * u } else { 1.65 * u };
        let alpha_d = if is_active { 0.90 } else { 0.62 };
        br.SetColor(&rgba(dot_rgb.0, dot_rgb.1, dot_rgb.2, alpha_d));
        for d_i in 0..count {
            let off = (d_i as f32 - (count - 1) as f32 * 0.5) * (5.4 * u);
            let pt = if is_vertical {
                Vector2 { X: bx, Y: by + off }
            } else {
                Vector2 { X: bx + off, Y: by }
            };
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt,
                    radiusX: rad_d,
                    radiusY: rad_d,
                },
                br,
            );
        }
        return;
    }

    let (bx, by) = if spec.layout == DockLayoutKind::IndependentOrbs {
        independent_orb_indicator_anchor(cx, cy, slot_rect, shelf_r, edge, u)
    } else {
        let edge_off = if matches!(
            eff_theme,
            TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
        ) {
            3.2 * u
        } else {
            5.2 * u
        };
        match edge {
            MacDockEdge::Bottom => (cx, shelf_r.bottom - edge_off),
            MacDockEdge::Top => (cx, shelf_r.top + edge_off),
            MacDockEdge::Left => (shelf_r.left + edge_off, cy),
            MacDockEdge::Right => (shelf_r.right - edge_off, cy),
        }
    };

    draw_indicator_dots_or_diamonds(rt, br, &spec, slot_idx, bx, by, sep, count, is_active, is_vertical, u);

    // Optional Multi-Window Numeric Badge on upper-right of slot
    if cfg.w_apps.show_window_count_badge && dot_count > 1 {
        let bx_b = (slot_rect.right - 7.5 * u).max(cx + 8.0 * u);
        let by_b = (slot_rect.top + 7.5 * u).min(cy - 8.0 * u);
        br.SetColor(&rgba(spec.bg_bot.0, spec.bg_bot.1, spec.bg_bot.2, 0.94));
        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx_b, Y: by_b }, radiusX: 6.2 * u, radiusY: 6.2 * u }, br);
        br.SetColor(&rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.95));
        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx_b, Y: by_b }, radiusX: 6.2 * u, radiusY: 6.2 * u }, br, 1.2 * u, None);
        // Mini pip marks inside badge for 2..=3+ windows
        let pips = dot_count.min(3);
        for p_i in 0..pips {
            let px = bx_b + (p_i as f32 - (pips - 1) as f32 * 0.5) * 3.0 * u;
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: by_b }, radiusX: 1.1 * u, radiusY: 1.1 * u }, br);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dock_clock_module(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    tfm: Option<&IDWriteTextFormat>,
    slot_rect: D2D_RECT_F,
    cfg: &AppConfig,
    pal: &ThemePalette,
    time_str: &str,
    date_str: &str,
    hour24: u32,
    minute: u32,
    second: u32,
    anim_phase: f32,
    is_vertical: bool,
    u: f32,
) {
    let Some(tf) = tfm else {
        return;
    };
    if cfg.w_clock.is_all_elements_off() {
        return;
    }
    let (eff_theme, spec) = resolve_widget_spec(cfg, TaskbarWidgetId::Clock);
    let shelf_spec = resolve_shelf_spec(cfg);
    let wp_edge = crate::theme::resolve_wallpaper_profile(cfg).edge_zone_rgb(cfg.mac_dock_edge);
    let explicit_fg_u32 = cfg.w_clock.custom_text_rgb.or(cfg.w_apps.custom_font_rgb);
    let has_custom_bg = cfg.w_clock.custom_bg_rgb.is_some();

    let engine = match cfg.w_clock.engine {
        DockClockEngine::InheritTheme => match eff_theme {
            TaskbarTheme::TerminalPhosphorDock => DockClockEngine::TerminalMatrix,
            TaskbarTheme::SolsticeAstrolabeDock => DockClockEngine::AnalogChronograph,
            _ => DockClockEngine::StackedDigital,
        },
        other => other,
    };

    let is_one_ui_clock_pill = !has_custom_bg
        && matches!(
            eff_theme,
            TaskbarTheme::OneUiLightChips | TaskbarTheme::OneUiDarkChips
        )
        && matches!(
            engine,
            DockClockEngine::StackedDigital | DockClockEngine::InheritTheme | DockClockEngine::SingleLinePill
        );
    let is_self_dark_clock = matches!(
        engine,
        DockClockEngine::NixieTubeGlow | DockClockEngine::TerminalMatrix
    ) || is_one_ui_clock_pill;

    // Optional dedicated custom background pill for the Clock module
    // (explicit `card_style` variants already draw custom_bg_rgb via `draw_dock_slot_fx_styled`).
    if cfg.w_clock.card_style == DockSlotCardStyle::InheritTheme {
        if let Some(bg_rgb) = cfg.w_clock.custom_bg_rgb {
            let mid_y = (slot_rect.top + slot_rect.bottom) * 0.5;
            let slot_h = (slot_rect.bottom - slot_rect.top).max(12.0 * u);
            let ph = (slot_h * 0.80).clamp(24.0 * u, slot_h);
            let pill_r = D2D_RECT_F {
                left: slot_rect.left + 1.5 * u,
                top: mid_y - ph * 0.5,
                right: slot_rect.right - 1.5 * u,
                bottom: mid_y + ph * 0.5,
            };
            let rad = (ph * 0.36).clamp(6.0 * u, 16.0 * u);
            draw_custom_pill_backdrop(rt, br, pill_r, rad, bg_rgb, 0.88, false, false, u);
        }
    }

    let bg_luma = effective_dock_surface_luma(
        cfg,
        &shelf_spec,
        cfg.w_clock.custom_bg_rgb.or(cfg.w_shelf.custom_bg_rgb),
        wp_edge,
        has_custom_bg,
    );
    let (raw_pri, raw_mut) = if let Some(rgb) = explicit_fg_u32 {
        let c = unpack_rgb(rgb);
        let m = if rgb_luma(c) > 0.50 {
            shade_rgb(c, -28)
        } else {
            shade_rgb(c, 32)
        };
        (c, m)
    } else {
        (pal.text_primary, pal.text_muted)
    };
    let (mut txt_pri, mut txt_mut) = if is_self_dark_clock {
        (raw_pri, raw_mut)
    } else {
        ensure_readable_ink(raw_pri, raw_mut, bg_luma, explicit_fg_u32.is_some())
    };
    let mut txt_acc = cfg.w_clock.custom_accent_rgb.map(unpack_rgb).unwrap_or(spec.dot_active);
    if !is_self_dark_clock && cfg.w_clock.custom_accent_rgb.is_none() {
        let (safe_acc, _) = ensure_readable_ink(txt_acc, txt_acc, bg_luma, false);
        txt_acc = safe_acc;
    }
    if is_one_ui_clock_pill {
        // Signature One UI 8.5 vibrant gradient clock pill badge (compact vertical rhythm!)
        let mid_y = (slot_rect.top + slot_rect.bottom) * 0.5;
        let slot_h = (slot_rect.bottom - slot_rect.top).max(12.0 * u);
        let ph = (slot_h * 0.72).clamp(26.0 * u, 35.0 * u);
        let pill_r = D2D_RECT_F {
            left: slot_rect.left + 2.0 * u,
            top: mid_y - ph * 0.5,
            right: slot_rect.right - 2.0 * u,
            bottom: mid_y + ph * 0.5,
        };
        let prr = D2D1_ROUNDED_RECT {
            rect: pill_r,
            radiusX: (ph * 0.44).min(14.0 * u),
            radiusY: (ph * 0.44).min(14.0 * u),
        };
        let (c0, c1) = if eff_theme == TaskbarTheme::OneUiLightChips {
            ((242u8, 62u8, 92u8), (168u8, 68u8, 255u8))
        } else {
            ((48, 112, 232), (96, 158, 252))
        };
        let stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(c0.0, c0.1, c0.2, 0.96) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(c1.0, c1.1, c1.2, 0.96) },
        ];
        if let Some(g) = create_grad(rt, Vector2 { X: pill_r.left, Y: pill_r.top }, Vector2 { X: pill_r.right, Y: pill_r.bottom }, &stops) {
            rt.FillRoundedRectangle(&prr, &g);
        } else {
            br.SetColor(&rgba(c0.0, c0.1, c0.2, 0.96));
            rt.FillRoundedRectangle(&prr, br);
        }
        br.SetColor(&rgba(255, 255, 255, 0.34));
        rt.DrawRoundedRectangle(&prr, br, 0.9 * u, None);
        txt_pri = (252, 253, 255);
        txt_mut = (242, 236, 255);
    }

    let h = (slot_rect.bottom - slot_rect.top).max(12.0 * u);
    let w = (slot_rect.right - slot_rect.left).max(12.0 * u);

    if !cfg.w_clock.show_time {
        if cfg.w_clock.show_date && !date_str.is_empty() {
            br.SetColor(&rgba(txt_pri.0, txt_pri.1, txt_pri.2, 0.94));
            draw_d2d_text(rt, date_str, tf, &slot_rect, br);
        }
        return;
    }

    if is_vertical {
        br.SetColor(&rgba(txt_pri.0, txt_pri.1, txt_pri.2, 0.94));
        let short_t = time_str.split(' ').next().unwrap_or(time_str);
        draw_d2d_text(rt, short_t, tf, &slot_rect, br);
        return;
    }

    match engine {
        DockClockEngine::NixieTubeGlow => {
            // Warm cathode tube capsule with glowing amber/accent filament aura
            let tube_r = D2D_RECT_F {
                left: slot_rect.left + 2.0 * u,
                top: slot_rect.top + 3.0 * u,
                right: slot_rect.right - 2.0 * u,
                bottom: slot_rect.bottom - 3.0 * u,
            };
            let rr = D2D1_ROUNDED_RECT { rect: tube_r, radiusX: 6.0 * u, radiusY: 6.0 * u };
            br.SetColor(&rgba(18, 10, 6, 0.88));
            rt.FillRoundedRectangle(&rr, br);
            let nix_col = cfg.w_clock.custom_accent_rgb.map(unpack_rgb).unwrap_or((255, 142, 44));
            let flicker = 0.88 + 0.12 * (anim_phase * 4.5).sin().abs();
            // Cathode mesh lines
            br.SetColor(&rgba(nix_col.0, nix_col.1, nix_col.2, 0.14));
            let mut gx = tube_r.left + 5.0 * u;
            while gx < tube_r.right - 4.0 * u {
                rt.DrawLine(Vector2 { X: gx, Y: tube_r.top + 2.0 * u }, Vector2 { X: gx, Y: tube_r.bottom - 2.0 * u }, br, 0.7 * u, None);
                gx += 5.0 * u;
            }
            br.SetColor(&rgba(nix_col.0, nix_col.1, nix_col.2, 0.78 * flicker));
            rt.DrawRoundedRectangle(&rr, br, 1.15 * u, None);

            let top_r = D2D_RECT_F {
                left: tube_r.left + 2.0 * u,
                top: tube_r.top + 1.0 * u,
                right: tube_r.right - 2.0 * u,
                bottom: if cfg.w_clock.show_date { tube_r.top + (tube_r.bottom - tube_r.top) * 0.58 } else { tube_r.bottom },
            };
            br.SetColor(&rgba(255, 210, 145, 0.98 * flicker));
            draw_d2d_text(rt, time_str, tf, &top_r, br);
            if cfg.w_clock.show_date && !date_str.is_empty() {
                let bot_r = D2D_RECT_F {
                    left: tube_r.left + 2.0 * u,
                    top: tube_r.top + (tube_r.bottom - tube_r.top) * 0.48,
                    right: tube_r.right - 2.0 * u,
                    bottom: tube_r.bottom - 1.0 * u,
                };
                br.SetColor(&rgba(nix_col.0, nix_col.1, nix_col.2, 0.86));
                draw_d2d_text(rt, date_str, tf, &bot_r, br);
            }
        }
        DockClockEngine::AnalogChronograph => {
            // Precision analog chronograph dial on left + digital readout on right
            let dial_r = (h * 0.36).clamp(9.0 * u, 15.0 * u);
            let dcx = slot_rect.left + dial_r + 5.0 * u;
            let dcy = (slot_rect.top + slot_rect.bottom) * 0.5;
            br.SetColor(&rgba(spec.bg_bot.0, spec.bg_bot.1, spec.bg_bot.2, 0.82));
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: dial_r, radiusY: dial_r }, br);
            br.SetColor(&rgba(txt_acc.0, txt_acc.1, txt_acc.2, 0.90));
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: dial_r, radiusY: dial_r }, br, 1.2 * u, None);

            let h_ang = ((hour24 % 12) as f32 + minute as f32 / 60.0) * (PI / 6.0) - FRAC_PI_2;
            let m_ang = (minute as f32 + second as f32 / 60.0) * (PI / 30.0) - FRAC_PI_2;
            let s_ang = (second as f32) * (PI / 30.0) - FRAC_PI_2;
            br.SetColor(&rgba(txt_pri.0, txt_pri.1, txt_pri.2, 0.96));
            rt.DrawLine(
                Vector2 { X: dcx, Y: dcy },
                Vector2 { X: dcx + h_ang.cos() * dial_r * 0.52, Y: dcy + h_ang.sin() * dial_r * 0.52 },
                br,
                1.5 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: dcx, Y: dcy },
                Vector2 { X: dcx + m_ang.cos() * dial_r * 0.76, Y: dcy + m_ang.sin() * dial_r * 0.76 },
                br,
                1.2 * u,
                None,
            );
            br.SetColor(&rgba(txt_acc.0, txt_acc.1, txt_acc.2, 0.92));
            rt.DrawLine(
                Vector2 { X: dcx, Y: dcy },
                Vector2 { X: dcx + s_ang.cos() * dial_r * 0.84, Y: dcy + s_ang.sin() * dial_r * 0.84 },
                br,
                0.9 * u,
                None,
            );

            let text_left = dcx + dial_r + 3.0 * u;
            if text_left < slot_rect.right - 12.0 * u {
                let top_r = D2D_RECT_F {
                    left: text_left,
                    top: slot_rect.top + 3.0 * u,
                    right: slot_rect.right - 2.0 * u,
                    bottom: if cfg.w_clock.show_date { slot_rect.top + h * 0.56 } else { slot_rect.bottom - 3.0 * u },
                };
                br.SetColor(&rgba(txt_pri.0, txt_pri.1, txt_pri.2, 0.96));
                draw_d2d_text(rt, time_str, tf, &top_r, br);
                if cfg.w_clock.show_date && !date_str.is_empty() {
                    let bot_r = D2D_RECT_F {
                        left: text_left,
                        top: slot_rect.top + h * 0.46,
                        right: slot_rect.right - 2.0 * u,
                        bottom: slot_rect.bottom - 3.0 * u,
                    };
                    br.SetColor(&rgba(txt_mut.0, txt_mut.1, txt_mut.2, 0.86));
                    draw_d2d_text(rt, date_str, tf, &bot_r, br);
                }
            }
        }
        DockClockEngine::TerminalMatrix => {
            let term_t = format!("[{}]", time_str);
            let top_r = D2D_RECT_F {
                left: slot_rect.left + 1.0 * u,
                top: slot_rect.top + 3.0 * u,
                right: slot_rect.right - 1.0 * u,
                bottom: if cfg.w_clock.show_date { slot_rect.top + h * 0.56 } else { slot_rect.bottom - 3.0 * u },
            };
            br.SetColor(&rgba(txt_acc.0, txt_acc.1, txt_acc.2, 0.98));
            draw_d2d_text(rt, &term_t, tf, &top_r, br);
            if cfg.w_clock.show_date && !date_str.is_empty() {
                let bot_r = D2D_RECT_F {
                    left: slot_rect.left + 1.0 * u,
                    top: slot_rect.top + h * 0.46,
                    right: slot_rect.right - 1.0 * u,
                    bottom: slot_rect.bottom - 3.0 * u,
                };
                br.SetColor(&rgba(txt_acc.0, txt_acc.1, txt_acc.2, 0.72));
                draw_d2d_text(rt, date_str, tf, &bot_r, br);
            }
        }
        DockClockEngine::BinaryMatrix => {
            // 4-column BCD binary indicator dots on top + digital time below
            let digits = [hour24 / 10, hour24 % 10, minute / 10, minute % 10];
            let grid_w = 34.0 * u;
            let gx0 = slot_rect.left + (w - grid_w) * 0.5;
            let gy0 = slot_rect.top + 5.5 * u;
            for (ci, &d) in digits.iter().enumerate() {
                for bit in 0..4 {
                    let on = ((d >> (3 - bit)) & 1) == 1;
                    let px = gx0 + ci as f32 * 10.0 * u;
                    let py = gy0 + bit as f32 * 4.2 * u;
                    if on {
                        br.SetColor(&rgba(txt_acc.0, txt_acc.1, txt_acc.2, 0.96));
                    } else {
                        br.SetColor(&rgba(txt_mut.0, txt_mut.1, txt_mut.2, 0.28));
                    }
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: 1.5 * u, radiusY: 1.5 * u }, br);
                }
            }
            let bot_r = D2D_RECT_F {
                left: slot_rect.left + 2.0 * u,
                top: slot_rect.top + h * 0.48,
                right: slot_rect.right - 2.0 * u,
                bottom: slot_rect.bottom - 2.0 * u,
            };
            br.SetColor(&rgba(txt_pri.0, txt_pri.1, txt_pri.2, 0.92));
            draw_d2d_text(rt, time_str, tf, &bot_r, br);
        }
        DockClockEngine::SingleLinePill => {
            let line = if cfg.w_clock.show_date && !date_str.is_empty() {
                format!("{} • {}", time_str, date_str)
            } else {
                time_str.to_string()
            };
            if cfg.tb_theme.is_mac_glass() {
                let sh_c = if rgb_luma(txt_pri) > 0.50 {
                    rgba(0, 0, 0, 0.34)
                } else {
                    rgba(255, 255, 255, 0.30)
                };
                let sh_r = D2D_RECT_F {
                    left: slot_rect.left,
                    top: slot_rect.top + 0.85 * u,
                    right: slot_rect.right,
                    bottom: slot_rect.bottom + 0.85 * u,
                };
                br.SetColor(&sh_c);
                draw_d2d_text(rt, &line, tf, &sh_r, br);
            }
            br.SetColor(&rgba(txt_pri.0, txt_pri.1, txt_pri.2, 0.96));
            draw_d2d_text(rt, &line, tf, &slot_rect, br);
        }
        DockClockEngine::StackedDigital | DockClockEngine::InheritTheme => {
            let mac_shadow = cfg.tb_theme.is_mac_glass();
            let sh_c = if rgb_luma(txt_pri) > 0.50 {
                rgba(0, 0, 0, 0.36)
            } else {
                rgba(255, 255, 255, 0.32)
            };
            if cfg.w_clock.show_date && !date_str.is_empty() {
                let mid_y = (slot_rect.top + slot_rect.bottom) * 0.5;
                let line_h = (h * 0.36).clamp(8.5 * u, (h * 0.44).max(11.0 * u));
                let gap = (h * 0.02).min(1.5 * u);
                let top_r = D2D_RECT_F {
                    left: slot_rect.left + 2.0 * u,
                    top: mid_y - line_h - gap,
                    right: slot_rect.right - 2.0 * u,
                    bottom: mid_y + gap * 0.5,
                };
                let bot_r = D2D_RECT_F {
                    left: slot_rect.left + 2.0 * u,
                    top: mid_y - gap * 0.5,
                    right: slot_rect.right - 2.0 * u,
                    bottom: mid_y + line_h + gap,
                };
                if mac_shadow {
                    br.SetColor(&sh_c);
                    let top_sh = D2D_RECT_F {
                        left: top_r.left,
                        top: top_r.top + 0.85 * u,
                        right: top_r.right,
                        bottom: top_r.bottom + 0.85 * u,
                    };
                    let bot_sh = D2D_RECT_F {
                        left: bot_r.left,
                        top: bot_r.top + 0.75 * u,
                        right: bot_r.right,
                        bottom: bot_r.bottom + 0.75 * u,
                    };
                    draw_d2d_text(rt, time_str, tf, &top_sh, br);
                    draw_d2d_text(rt, date_str, tf, &bot_sh, br);
                }
                br.SetColor(&rgba(txt_pri.0, txt_pri.1, txt_pri.2, 0.96));
                draw_d2d_text(rt, time_str, tf, &top_r, br);
                br.SetColor(&rgba(txt_mut.0, txt_mut.1, txt_mut.2, 0.90));
                draw_d2d_text(rt, date_str, tf, &bot_r, br);
            } else {
                if mac_shadow {
                    br.SetColor(&sh_c);
                    let sh_r = D2D_RECT_F {
                        left: slot_rect.left,
                        top: slot_rect.top + 0.85 * u,
                        right: slot_rect.right,
                        bottom: slot_rect.bottom + 0.85 * u,
                    };
                    draw_d2d_text(rt, time_str, tf, &sh_r, br);
                }
                br.SetColor(&rgba(txt_pri.0, txt_pri.1, txt_pri.2, 0.96));
                draw_d2d_text(rt, time_str, tf, &slot_rect, br);
            }
        }
    }
}

/// Relative WCAG 2.1 luminance in `0.0..=1.0`.
pub fn wcag_relative_luminance(c: (u8, u8, u8)) -> f32 {
    let lin = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

/// WCAG 2.1 contrast ratio in `1.0..=21.0`.
pub fn wcag_contrast_ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f32 {
    let la = wcag_relative_luminance(a);
    let lb = wcag_relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Returns true when the active dock shelf has a genuinely transparent / barless background
/// (used by both tooltips and right-click glass menus to fall back to crisp black-on-white).
pub fn is_dock_surface_transparent(cfg: &AppConfig) -> bool {
    if cfg.w_shelf.custom_bg_rgb.is_some() {
        return false;
    }
    let spec = resolve_shelf_spec(cfg);
    if spec.shape == DockShelfShape::FloatingZero || cfg.w_shelf.glass_alpha_pct <= 15 {
        return true;
    }
    cfg.surface_mode == crate::config::SurfaceMode::ClearTint
        && cfg.tint_alpha <= 24
        && spec.bg_alpha_bias < 0.25
}

/// Resolves dock-matched `(bg, border, fg)` RGBA tuples for hover tooltips with guaranteed
/// WCAG >= 4.5:1 text legibility (preventing invisible dark-on-dark empty tooltip boxes!).
pub fn resolve_dock_tooltip_colors(
    cfg: &AppConfig,
) -> ((u8, u8, u8, f32), (u8, u8, u8, f32), (u8, u8, u8, f32)) {
    let spec = resolve_shelf_spec(cfg);
    let (bg_rgb, bg_a, border) = if let Some(rgb) = cfg.w_shelf.custom_bg_rgb {
        let c = unpack_rgb(rgb);
        let luma = rgb_luma(c);
        let rim = if cfg.amber_border && cfg.tb_theme == TaskbarTheme::AutumnCrystal {
            (spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2, 0.80)
        } else {
            let b = shade_rgb(c, if luma > 0.52 { -34 } else { 42 });
            (b.0, b.1, b.2, 0.78)
        };
        (c, 0.96, rim)
    } else if is_dock_surface_transparent(cfg) {
        let rim = if cfg.amber_border && cfg.tb_theme == TaskbarTheme::AutumnCrystal {
            (spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2, 0.82)
        } else {
            (196, 206, 222, 0.85)
        };
        ((248, 250, 254), 0.96, rim)
    } else if cfg.tb_match_wallpaper {
        let prof = crate::theme::resolve_wallpaper_profile(cfg);
        let (_, mid, _) = prof.glass_gradient_for_edge(cfg.mac_dock_edge, spec.light_mode_paper);
        let rim = prof.primary_accent;
        (mid, 0.95, (rim.0, rim.1, rim.2, 0.72))
    } else {
        (
            (spec.tip_bg.0, spec.tip_bg.1, spec.tip_bg.2),
            spec.tip_bg.3.max(0.92),
            spec.tip_border,
        )
    };

    let candidate_fg = cfg
        .w_apps
        .custom_font_rgb
        .map(unpack_rgb)
        .unwrap_or((spec.tip_fg.0, spec.tip_fg.1, spec.tip_fg.2));
    let fg_rgb = if wcag_contrast_ratio(candidate_fg, bg_rgb) >= 4.5 {
        candidate_fg
    } else {
        let dark_ink = (16, 20, 28);
        let light_ink = (248, 250, 255);
        if wcag_contrast_ratio(dark_ink, bg_rgb) >= wcag_contrast_ratio(light_ink, bg_rgb) {
            dark_ink
        } else {
            light_ink
        }
    };
    (
        (bg_rgb.0, bg_rgb.1, bg_rgb.2, bg_a),
        border,
        (fg_rgb.0, fg_rgb.1, fg_rgb.2, 0.98),
    )
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_dock_tooltip(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    tf: &IDWriteTextFormat,
    cfg: &AppConfig,
    label: &str,
    tip_rect: D2D_RECT_F,
    u: f32,
) {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return;
    }
    let spec = resolve_shelf_spec(cfg);
    let rad = match spec.shape {
        DockShelfShape::Chamfer | DockShelfShape::Tile => 4.0 * u,
        _ => 7.0 * u,
    };
    let (bg, border, fg) = resolve_dock_tooltip_colors(cfg);
    let rr = D2D1_ROUNDED_RECT { rect: tip_rect, radiusX: rad, radiusY: rad };
    br.SetColor(&rgba(bg.0, bg.1, bg.2, bg.3));
    rt.FillRoundedRectangle(&rr, br);
    br.SetColor(&rgba(border.0, border.1, border.2, border.3));
    rt.DrawRoundedRectangle(&rr, br, 1.0 * u, None);
    br.SetColor(&rgba(fg.0, fg.1, fg.2, fg.3));
    draw_d2d_text(rt, trimmed, tf, &tip_rect, br);
}

/// Draws recognizable miniature Windows 11 app icons inside Studio Clean & Minimal dock preview cards.
unsafe fn draw_clean_preview_glyph(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    half: f32,
    idx: usize,
    u: f32,
) {
    match idx % 6 {
        0 => {
            // Crisp Windows 11 4-pane azure Start logo
            let p = half * 0.40;
            let g = half * 0.14;
            let panes = [
                (-g - p, -g - p, (76u8, 194u8, 255u8)),
                (g, -g - p, (124, 214, 255)),
                (-g - p, g, (42, 152, 240)),
                (g, g, (88, 182, 250)),
            ];
            for &(ox, oy, (r, gr, b)) in &panes {
                br.SetColor(&rgba(r, gr, b, 0.98));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cx + ox,
                            top: cy + oy,
                            right: cx + ox + p,
                            bottom: cy + oy + p,
                        },
                        radiusX: 0.7 * u,
                        radiusY: 0.7 * u,
                    },
                    br,
                );
            }
        }
        1 => {
            // Golden File Explorer folder
            br.SetColor(&rgba(232, 174, 48, 0.98));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - half * 0.80,
                        top: cy - half * 0.66,
                        right: cx - half * 0.08,
                        bottom: cy - half * 0.24,
                    },
                    radiusX: 1.2 * u,
                    radiusY: 1.2 * u,
                },
                br,
            );
            br.SetColor(&rgba(250, 204, 72, 0.98));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - half * 0.84,
                        top: cy - half * 0.42,
                        right: cx + half * 0.84,
                        bottom: cy + half * 0.70,
                    },
                    radiusX: 1.8 * u,
                    radiusY: 1.8 * u,
                },
                br,
            );
            br.SetColor(&rgba(255, 232, 148, 0.80));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: cx - half * 0.76,
                    top: cy - half * 0.24,
                    right: cx + half * 0.76,
                    bottom: cy - half * 0.06,
                },
                br,
            );
        }
        2 => {
            // Vivid tri-color Browser orb
            br.SetColor(&rgba(236, 76, 62, 0.98));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: half * 0.84,
                    radiusY: half * 0.84,
                },
                br,
            );
            br.SetColor(&rgba(248, 198, 52, 0.98));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx + half * 0.28, Y: cy + half * 0.22 },
                    radiusX: half * 0.56,
                    radiusY: half * 0.56,
                },
                br,
            );
            br.SetColor(&rgba(62, 188, 102, 0.96));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx - half * 0.30, Y: cy + half * 0.28 },
                    radiusX: half * 0.52,
                    radiusY: half * 0.52,
                },
                br,
            );
            br.SetColor(&rgba(255, 255, 255, 0.98));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: half * 0.44,
                    radiusY: half * 0.44,
                },
                br,
            );
            br.SetColor(&rgba(56, 138, 246, 0.98));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: half * 0.32,
                    radiusY: half * 0.32,
                },
                br,
            );
        }
        3 => {
            // Emerald music / Spotify circle
            br.SetColor(&rgba(44, 212, 106, 0.98));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: half * 0.82,
                    radiusY: half * 0.82,
                },
                br,
            );
            br.SetColor(&rgba(16, 36, 22, 0.92));
            for (li, dy) in [-0.24f32, 0.04, 0.30].iter().enumerate() {
                let lw = half * (0.48 - li as f32 * 0.08);
                rt.DrawLine(
                    Vector2 { X: cx - lw, Y: cy + half * *dy },
                    Vector2 { X: cx + lw, Y: cy + half * (*dy + 0.08) },
                    br,
                    1.05 * u,
                    None,
                );
            }
        }
        4 => {
            // Sky-blue Code editor badge
            br.SetColor(&rgba(46, 158, 246, 0.98));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - half * 0.80,
                        top: cy - half * 0.80,
                        right: cx + half * 0.80,
                        bottom: cy + half * 0.80,
                    },
                    radiusX: half * 0.36,
                    radiusY: half * 0.36,
                },
                br,
            );
            br.SetColor(&rgba(242, 250, 255, 0.96));
            rt.DrawLine(
                Vector2 { X: cx - half * 0.34, Y: cy - half * 0.30 },
                Vector2 { X: cx + half * 0.30, Y: cy + half * 0.30 },
                br,
                1.4 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx - half * 0.34, Y: cy + half * 0.30 },
                Vector2 { X: cx + half * 0.30, Y: cy - half * 0.30 },
                br,
                1.4 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + half * 0.32, Y: cy - half * 0.36 },
                Vector2 { X: cx + half * 0.32, Y: cy + half * 0.36 },
                br,
                1.5 * u,
                None,
            );
        }
        _ => {
            // Soft lavender-slate Settings gear / Discord tile
            br.SetColor(&rgba(116, 130, 246, 0.98));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx - half * 0.80,
                        top: cy - half * 0.80,
                        right: cx + half * 0.80,
                        bottom: cy + half * 0.80,
                    },
                    radiusX: half * 0.44,
                    radiusY: half * 0.44,
                },
                br,
            );
            br.SetColor(&rgba(248, 250, 255, 0.95));
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: half * 0.36,
                    radiusY: half * 0.36,
                },
                br,
                1.3 * u,
                None,
            );
        }
    }
}

/// Structurally accurate Studio preview thumbnails reflecting each theme's real desktop architecture!
#[allow(clippy::too_many_arguments)]
/// Draws authentic Apple macOS 26 Tahoe / Sequoia 15 / VisionOS scenic wallpaper + refractive
/// glass dock preview cards with distinct scenic palettes and colorful macOS squircle app icons.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_mac_glass_preview_card(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    bg_x: f32,
    bg_y: f32,
    bg_w: f32,
    bg_h: f32,
    x: f32,
    w: f32,
    u: f32,
    theme: TaskbarTheme,
    cfg: &AppConfig,
    pal: &ThemePalette,
    anim_phase: f32,
    sweep_n: f32,
    size_k: f32,
    mag_k: f32,
) {
    let full_r = D2D_RECT_F {
        left: bg_x * u,
        top: bg_y * u,
        right: (bg_x + bg_w) * u,
        bottom: (bg_y + bg_h) * u,
    };
    let fw = (full_r.right - full_r.left).max(1.0);
    let fh = (full_r.bottom - full_r.top).max(1.0);
    let card_clip = push_shelf_clip(rt, d2d, full_r, 9.0 * u, DockShelfShape::Pill, 0.0);

    // 1. Authentic Apple WWDC25 (macOS 26 Tahoe) & WWDC24 (macOS 15 Sequoia) scenic wallpapers per
    //    card so each macOS glass material's true optics (clear refraction, smoked dark-over-gold
    //    bleed, vibrant Sequoia color sweep, adaptive tint, visionOS studio) are immediately unmistakable!
    let is_sequoia = matches!(
        theme,
        TaskbarTheme::MacSequoiaFrostLight | TaskbarTheme::MacSequoiaFrostDark
    );
    match theme {
        TaskbarTheme::MacTahoeLiquidClear => {
            // Official Apple WWDC25 Tahoe luminous cobalt-to-cerulean wave
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.00, color: rgba(98, 178, 224, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.42, color: rgba(36, 134, 218, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.78, color: rgba(14, 54, 176, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgba(24, 96, 198, 1.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: full_r.left, Y: full_r.top }, Vector2 { X: full_r.right, Y: full_r.bottom }, &stops) {
                rt.FillRectangle(&full_r, &g);
            }
            let wave_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(186, 228, 246, 0.56) },
                D2D1_GRADIENT_STOP { position: 0.52, color: rgba(42, 148, 228, 0.24) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(8, 36, 148, 0.0) },
            ];
            if let Some(rg) = create_radial_grad(
                rt,
                Vector2 { X: full_r.left + fw * 0.22, Y: full_r.top + fh * 0.62 },
                Vector2 { X: 0.0, Y: 0.0 },
                fw * 0.42,
                fh * 0.72,
                &wave_stops,
            ) {
                rt.FillRectangle(&full_r, &rg);
            }
            let deep_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(6, 28, 142, 0.76) },
                D2D1_GRADIENT_STOP { position: 0.62, color: rgba(14, 54, 168, 0.28) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(14, 54, 168, 0.0) },
            ];
            if let Some(dg) = create_radial_grad(
                rt,
                Vector2 { X: full_r.left + fw * 0.62, Y: full_r.bottom },
                Vector2 { X: 0.0, Y: 0.0 },
                fw * 0.34,
                fh * 0.64,
                &deep_stops,
            ) {
                rt.FillRectangle(&full_r, &dg);
            }
        }
        TaskbarTheme::MacTahoeLiquidDark => {
            // Official Apple WWDC25 Tahoe Dark architectural glass: deep slate-blue towers with a
            // sunlit warm amber beam slicing cleanly through the center of the smoked glass dock!
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.00, color: rgba(24, 30, 44, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.44, color: rgba(20, 26, 38, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.56, color: rgba(232, 164, 62, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.70, color: rgba(244, 184, 82, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.78, color: rgba(26, 32, 46, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgba(18, 22, 34, 1.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: full_r.left, Y: full_r.top }, Vector2 { X: full_r.right, Y: full_r.top }, &stops) {
                rt.FillRectangle(&full_r, &g);
            }
            // Subtle architectural facade ribs
            br.SetColor(&rgba(0, 0, 0, 0.16));
            for i in 1..12 {
                let lx = full_r.left + fw * (i as f32 / 12.0);
                rt.DrawLine(Vector2 { X: lx, Y: full_r.top }, Vector2 { X: lx, Y: full_r.bottom }, br, 1.2 * u, None);
            }
        }
        TaskbarTheme::MacSequoiaFrostLight => {
            // Official Apple WWDC24 macOS Sequoia iconic blue -> orchid -> peach -> warm gold sunrise rays!
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.00, color: rgba(28, 86, 226, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.36, color: rgba(46, 128, 232, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.58, color: rgba(226, 152, 178, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.80, color: rgba(248, 178, 108, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgba(244, 156, 86, 1.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: full_r.left, Y: full_r.bottom }, Vector2 { X: full_r.right, Y: full_r.top }, &stops) {
                rt.FillRectangle(&full_r, &g);
            }
            let glow = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 238, 186, 0.58) },
                D2D1_GRADIENT_STOP { position: 0.55, color: rgba(255, 198, 134, 0.18) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 198, 134, 0.0) },
            ];
            if let Some(rg) = create_radial_grad(
                rt,
                Vector2 { X: full_r.left + fw * 0.56, Y: full_r.top + fh * 0.14 },
                Vector2 { X: 0.0, Y: 0.0 },
                fw * 0.45,
                fh * 0.65,
                &glow,
            ) {
                rt.FillRectangle(&full_r, &rg);
            }
        }
        TaskbarTheme::MacSequoiaFrostDark => {
            // macOS Sequoia Dark twilight forest: deep midnight teal -> emerald glow -> indigo shadow
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.00, color: rgba(12, 24, 38, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.44, color: rgba(22, 62, 74, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.72, color: rgba(38, 92, 86, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgba(14, 28, 36, 1.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: full_r.left, Y: full_r.top }, Vector2 { X: full_r.right, Y: full_r.bottom }, &stops) {
                rt.FillRectangle(&full_r, &g);
            }
        }
        TaskbarTheme::MacTahoeTintedGlass => {
            // Official Apple WWDC25 Tahoe Adaptive Tinted orchid/rose-violet bloom
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.00, color: rgba(58, 36, 148, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.48, color: rgba(168, 66, 192, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.80, color: rgba(238, 112, 174, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgba(74, 72, 186, 1.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: full_r.left, Y: full_r.top }, Vector2 { X: full_r.right, Y: full_r.bottom }, &stops) {
                rt.FillRectangle(&full_r, &g);
            }
        }
        _ => {
            // Apple visionOS luminous spatial studio backdrop
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.00, color: rgba(102, 128, 158, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.48, color: rgba(164, 176, 194, 1.0) },
                D2D1_GRADIENT_STOP { position: 0.76, color: rgba(218, 206, 194, 1.0) },
                D2D1_GRADIENT_STOP { position: 1.00, color: rgba(76, 98, 128, 1.0) },
            ];
            if let Some(g) = create_grad(rt, Vector2 { X: full_r.left, Y: full_r.top }, Vector2 { X: full_r.right, Y: full_r.bottom }, &stops) {
                rt.FillRectangle(&full_r, &g);
            }
        }
    }

    if cfg.is_clean_top_bar_active() {
        draw_clean_top_bar_preview(rt, br, bg_x, bg_y, bg_w, bg_h, u, theme, cfg, pal);
    }

    // 2. Authentic macOS floating pill dock positioned cleanly above bottom edge
    //    Sequoia uses sleek ~26% rounded corners; Tahoe uses deep ~40% capsule; VisionOS ~46% stadium!
    let margin_x = if w < 260.0 { 16.0 } else { 24.0 };
    let shelf_h = 25.0 * size_k;
    let shelf_r = D2D_RECT_F {
        left: (x + margin_x) * u,
        top: (bg_y + bg_h - shelf_h - 6.0) * u,
        right: (x + w - margin_x) * u,
        bottom: (bg_y + bg_h - 6.0) * u,
    };
    let mut prev_cfg = cfg.clone();
    prev_cfg.corner_radius = match theme {
        TaskbarTheme::MacSequoiaFrostLight | TaskbarTheme::MacSequoiaFrostDark => 7,
        TaskbarTheme::MacVisionOpticalGlass => 13,
        _ => 11,
    };

    draw_dock_shelf_and_art(
        rt,
        d2d,
        br,
        shelf_r,
        &prev_cfg,
        pal,
        anim_phase,
        0.0,
        sweep_n,
        false,
        u,
        true,
    );

    // 3. Original copyright-safe AutumnDeck geometric app tiles (Launcher Grid, Folder, Globe,
    //    Terminal, Media Play, Notes) + whisper-thin 1px hairline divider + generic Bin!
    let cy = (shelf_r.top + shelf_r.bottom) * 0.5;
    let right_zone = 26.0 * u;
    let _ = is_sequoia;
    let apps_l = shelf_r.left + 11.0 * u;
    let apps_r = shelf_r.right - right_zone - 6.0 * u;
    let n_icons = 6usize;
    let step = ((apps_r - apps_l) / n_icons as f32).min(24.0 * size_k * u);
    let row_cx = (apps_l + apps_r) * 0.5;
    let sweep = (anim_phase * 0.85).sin() * 1.1;

    // 100% original AutumnDeck neutral app tile palette (no third-party OS icons!)
    let deck_icons: [((u8, u8, u8), (u8, u8, u8), (u8, u8, u8)); 6] = [
        ((74, 158, 248), (42, 98, 224), (245, 250, 255)),  // Launcher Grid
        ((246, 186, 72), (218, 134, 34), (255, 248, 228)), // Files Folder
        ((46, 204, 196), (22, 138, 152), (240, 255, 252)), // Web Globe
        ((78, 86, 118), (38, 42, 64), (146, 232, 255)),    // Code Terminal
        ((252, 108, 92), (216, 56, 74), (255, 250, 250)),  // Media Play
        ((152, 110, 248), (104, 64, 212), (248, 244, 255)),// Studio Notes
    ];

    for (idx, &(c_top, c_bot, c_sym)) in deck_icons.iter().enumerate() {
        let rel = idx as f32 - 2.5;
        let dist = (rel - sweep * 0.8).abs();
        let sw_k = if mag_k > 0.01 && dist < 1.85 {
            let c = (FRAC_PI_2 * (dist / 1.85)).cos();
            1.0 + 0.38 * mag_k * c * c
        } else {
            1.0
        };
        let ix = row_cx + rel * step + (rel - sweep * 0.8).clamp(-1.0, 1.0) * 1.2 * mag_k * u;
        let icy = cy - (sw_k - 1.0) * 6.5 * u;
        let sz = 14.2 * size_k * u * sw_k;
        let half = sz * 0.5;
        let ico_r = D2D_RECT_F {
            left: ix - half,
            top: icy - half,
            right: ix + half,
            bottom: icy + half,
        };
        let irad = sz * 0.24;

        // Soft icon drop shadow on glass
        br.SetColor(&rgba(0, 0, 0, 0.22));
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: ico_r.left,
                    top: ico_r.top + 1.0 * u,
                    right: ico_r.right,
                    bottom: ico_r.bottom + 1.4 * u,
                },
                radiusX: irad,
                radiusY: irad,
            },
            br,
        );

        // Rounded tile gradient body
        let i_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(c_top.0, c_top.1, c_top.2, 0.98) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(c_bot.0, c_bot.1, c_bot.2, 0.98) },
        ];
        if let Some(ig) = create_grad(
            rt,
            Vector2 { X: ix, Y: ico_r.top },
            Vector2 { X: ix, Y: ico_r.bottom },
            &i_stops,
        ) {
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: ico_r,
                    radiusX: irad,
                    radiusY: irad,
                },
                &ig,
            );
        }

        // Original neutral geometric glyph inside tile
        br.SetColor(&rgba(c_sym.0, c_sym.1, c_sym.2, 0.94));
        match idx {
            0 => {
                // 2x2 Launcher Grid
                let g = half * 0.14;
                let s = half * 0.34;
                for &(dx, dy) in &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let cx0 = ix + dx * (g + s * 0.5);
                    let cy0 = icy + dy * (g + s * 0.5);
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: cx0 - s * 0.5,
                                top: cy0 - s * 0.5,
                                right: cx0 + s * 0.5,
                                bottom: cy0 + s * 0.5,
                            },
                            radiusX: 0.8 * u,
                            radiusY: 0.8 * u,
                        },
                        br,
                    );
                }
            }
            1 => {
                // Generic tabbed folder
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: ix - half * 0.52,
                            top: icy - half * 0.34,
                            right: ix - half * 0.04,
                            bottom: icy - half * 0.12,
                        },
                        radiusX: 0.9 * u,
                        radiusY: 0.9 * u,
                    },
                    br,
                );
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: ix - half * 0.52,
                            top: icy - half * 0.18,
                            right: ix + half * 0.52,
                            bottom: icy + half * 0.40,
                        },
                        radiusX: 1.2 * u,
                        radiusY: 1.2 * u,
                    },
                    br,
                );
            }
            2 => {
                // Minimalist wireframe globe (circle + meridian + equator)
                let gr = half * 0.52;
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: ix, Y: icy }, radiusX: gr, radiusY: gr },
                    br,
                    0.95 * u,
                    None,
                );
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: ix, Y: icy }, radiusX: gr * 0.46, radiusY: gr },
                    br,
                    0.75 * u,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: ix - gr, Y: icy },
                    Vector2 { X: ix + gr, Y: icy },
                    br,
                    0.75 * u,
                    None,
                );
            }
            3 => {
                // Clean Code Terminal `>_`
                rt.DrawLine(
                    Vector2 { X: ix - half * 0.44, Y: icy - half * 0.24 },
                    Vector2 { X: ix - half * 0.12, Y: icy },
                    br,
                    1.2 * u,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: ix - half * 0.44, Y: icy + half * 0.24 },
                    Vector2 { X: ix - half * 0.12, Y: icy },
                    br,
                    1.2 * u,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: ix + half * 0.04, Y: icy + half * 0.24 },
                    Vector2 { X: ix + half * 0.44, Y: icy + half * 0.24 },
                    br,
                    1.2 * u,
                    None,
                );
            }
            4 => {
                // Media Play triangle
                if let Some(fac) = d2d {
                    if let Ok(geo) = fac.CreatePathGeometry() {
                        if let Ok(sink) = geo.Open() {
                            sink.BeginFigure(
                                Vector2 { X: ix - half * 0.26, Y: icy - half * 0.36 },
                                D2D1_FIGURE_BEGIN_FILLED,
                            );
                            sink.AddLine(Vector2 { X: ix + half * 0.42, Y: icy });
                            sink.AddLine(Vector2 { X: ix - half * 0.26, Y: icy + half * 0.36 });
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            if sink.Close().is_ok() {
                                rt.FillGeometry(&geo, br, None);
                            }
                        }
                    }
                }
            }
            _ => {
                // Clean 3-line Notes / Document glyph
                for &(dy, w_frac) in &[(-0.26, 0.88), (0.0, 0.88), (0.26, 0.56)] {
                    let y0 = icy + half * dy;
                    rt.DrawLine(
                        Vector2 { X: ix - half * 0.44, Y: y0 },
                        Vector2 { X: ix - half * 0.44 + half * w_frac, Y: y0 },
                        br,
                        1.15 * u,
                        None,
                    );
                }
            }
        }

        // Top gloss rim on squircle
        br.SetColor(&rgba(255, 255, 255, 0.34));
        rt.DrawRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: ico_r,
                radiusX: irad,
                radiusY: irad,
            },
            br,
            0.7 * u,
            None,
        );

        // Authentic 2.5px circular macOS running indicator dot cleanly under active apps
        if idx == 0 || idx == 1 || idx == 3 {
            let dot_c = if matches!(
                theme,
                TaskbarTheme::MacSequoiaFrostLight | TaskbarTheme::MacTahoeLiquidClear
            ) {
                (22u8, 28u8, 38u8)
            } else {
                (250, 252, 255)
            };
            br.SetColor(&rgba(dot_c.0, dot_c.1, dot_c.2, 0.90));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: ix, Y: shelf_r.bottom - 2.3 * u },
                    radiusX: 1.25 * u,
                    radiusY: 1.25 * u,
                },
                br,
            );
        }
    }

    // Hairline divider + miniature macOS Trash bin on the right
    let div_x = shelf_r.right - right_zone;
    draw_dock_divider(rt, br, div_x, cy, shelf_r, theme, false, u);
    let tx = div_x + right_zone * 0.50;
    let bin_col = if theme == TaskbarTheme::MacSequoiaFrostLight {
        (56u8, 66u8, 82u8)
    } else {
        (232, 240, 252)
    };
    br.SetColor(&rgba(bin_col.0, bin_col.1, bin_col.2, 0.34));
    rt.FillRoundedRectangle(
        &D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: tx - 4.4 * u,
                top: cy - 4.2 * u,
                right: tx + 4.4 * u,
                bottom: cy + 5.2 * u,
            },
            radiusX: 1.8 * u,
            radiusY: 1.8 * u,
        },
        br,
    );
    br.SetColor(&rgba(bin_col.0, bin_col.1, bin_col.2, 0.84));
    rt.DrawRoundedRectangle(
        &D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: tx - 4.4 * u,
                top: cy - 4.2 * u,
                right: tx + 4.4 * u,
                bottom: cy + 5.2 * u,
            },
            radiusX: 1.8 * u,
            radiusY: 1.8 * u,
        },
        br,
        0.95 * u,
        None,
    );
    rt.DrawLine(
        Vector2 { X: tx - 5.2 * u, Y: cy - 4.8 * u },
        Vector2 { X: tx + 5.2 * u, Y: cy - 4.8 * u },
        br,
        1.1 * u,
        None,
    );
    pop_shelf_clip(rt, card_clip);
}

pub unsafe fn draw_dock_preview_card(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    u: f32,
    theme: TaskbarTheme,
    cfg: &AppConfig,
    pal: &ThemePalette,
    anim_phase: f32,
) {
    let Ok(br) = rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None) else {
        return;
    };
    let spec = dock_spec(theme);
    let icon_cols = [
        (76u8, 175u8, 255u8),
        (245, 185, 72),
        (68, 210, 196),
        (196, 206, 224),
        (74, 216, 128),
    ];
    let sweep_n = ((anim_phase * 0.9).sin() * 0.22 + 0.5).clamp(0.15, 0.85);
    let bot_y = (y + h) * u;
    let bar_x = x;
    let bar_w = w;
    let size_k = if w > 360.0 {
        0.88 + ((cfg.mac_dock_icon_size.clamp(32, 64) as f32 - 32.0) / 32.0) * 0.28
    } else {
        1.0
    };
    let mag_k = if !cfg.tb_hover_react || cfg.mac_dock_mag_pct <= 102 {
        0.0
    } else {
        ((cfg.mac_dock_mag_pct as f32 - 100.0) / 55.0).clamp(0.05, 1.85)
    };
    let (x, w) = if w > 360.0 && spec.layout != DockLayoutKind::FullEdgeTaskbar {
        let dw = (318.0 * size_k).min(w - 24.0);
        (x + (w - dw) * 0.5, dw)
    } else {
        (x, w)
    };

    // Dedicated Apple-caliber scenic showcase previews for all 6 macOS Glass Docks
    if theme.is_mac_glass() {
        draw_mac_glass_preview_card(
            rt,
            d2d,
            &br,
            bar_x,
            y,
            bar_w,
            h,
            x,
            w,
            u,
            theme,
            cfg,
            pal,
            anim_phase,
            sweep_n,
            size_k,
            mag_k,
        );
        return;
    }

    // Dedicated high-craft animated previews for Clean & Minimal + Artisan Collector FishEye/Clean docks
    if theme.is_clean_minimal()
        || (theme.is_artisan_collector() && spec.layout != DockLayoutKind::HudConsoleDeck)
    {
        let ink = pal.text_primary;
        let ink_m = pal.text_muted;
        let sweep = (anim_phase * 0.9).sin() * 1.15;
        if cfg.is_clean_top_bar_active() {
            draw_clean_top_bar_preview(rt, &br, bar_x, y, bar_w, h, u, theme, cfg, pal);
        }
        match spec.layout {
            DockLayoutKind::IndependentOrbs => {
                // ZERO bar behind apps! Pure Mac Dock tiles when Top Bar is active, or tiles + tray/clock pill when OFF
                let pure_mode = cfg.is_clean_top_bar_active();
                let n_icons = if pure_mode { 6usize } else { 5usize };
                let inside_ind = uses_inside_tile_pill_indicator(theme);
                let tile_step = (if w < 260.0 { 24.5 } else { 27.5 }) * size_k;
                let pill_w = if pure_mode { 0.0 } else if w < 260.0 { 48.0 } else { 58.0 };
                let total_w = (n_icons as f32) * tile_step + if pure_mode { 0.0 } else { 10.0 + pill_w };
                let start_x = x + (w - total_w) * 0.5 + tile_step * 0.5;
                let base_y = (y + h - 22.0 * size_k) * u;

                for idx in 0..n_icons {
                    let dist = ((idx as f32 - 2.0) - sweep).abs();
                    let sw_k = if mag_k > 0.01 && dist < 1.65 {
                        let c = (FRAC_PI_2 * (dist / 1.65)).cos();
                        1.0 + 0.28 * mag_k * c * c
                    } else {
                        1.0
                    };
                    let ix = (start_x + idx as f32 * tile_step) * u;
                    let iy = base_y - (sw_k - 1.0) * 8.0 * u;
                    let hov = mag_k > 0.01 && dist < 0.65;
                    let sz = 18.0 * size_k * u * sw_k;
                    draw_standalone_orb_node(rt, d2d, &br, ix, iy, sz, theme, hov, anim_phase, idx, u);
                    let glyph_y = if inside_ind { iy - 1.4 * u } else { iy };
                    let glyph_h = if theme.uses_icon_pads() { sz * 0.30 } else { sz * 0.42 };
                    draw_clean_preview_glyph(rt, &br, ix, glyph_y, glyph_h, idx, u);
                    if idx == 1 || idx == 2 || idx == 4 {
                        let s_r = D2D_RECT_F {
                            left: ix - sz * 0.56,
                            top: iy - sz * 0.56,
                            right: ix + sz * 0.56,
                            bottom: iy + sz * 0.56,
                        };
                        let p_shelf = D2D_RECT_F {
                            left: s_r.left,
                            top: s_r.top,
                            right: s_r.right,
                            bottom: s_r.bottom + 6.5 * u,
                        };
                        draw_dock_indicator(rt, &br, theme, idx, ix, iy, s_r, p_shelf, MacDockEdge::Bottom, 1, hov, u);
                    }
                }
                if !pure_mode {
                    // ONE sleek unified floating tray & clock capsule matching Windhawk Matter / Bubbles / Pills
                    let px0 = (start_x + (n_icons as f32 - 0.5) * tile_step + 10.0) * u;
                    let pill_rect = D2D_RECT_F {
                        left: px0,
                        top: base_y - 11.5 * u,
                        right: px0 + pill_w * u,
                        bottom: base_y + 11.5 * u,
                    };
                    draw_unified_floating_tray_capsule(rt, d2d, &br, pill_rect, theme, cfg, pal, false, u, true);
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.80));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pill_rect.left + 10.0 * u, Y: base_y }, radiusX: 1.9 * u, radiusY: 1.9 * u }, &br);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pill_rect.left + 16.5 * u, Y: base_y }, radiusX: 1.9 * u, radiusY: 1.9 * u }, &br);
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: pill_rect.left + 23.0 * u, top: base_y - 3.6 * u, right: pill_rect.right - 8.0 * u, bottom: base_y - 1.0 * u },
                            radiusX: 1.0 * u,
                            radiusY: 1.0 * u,
                        },
                        &br,
                    );
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.72));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: pill_rect.left + 26.0 * u, top: base_y + 1.2 * u, right: pill_rect.right - 8.0 * u, bottom: base_y + 3.4 * u },
                            radiusX: 0.9 * u,
                            radiusY: 0.9 * u,
                        },
                        &br,
                    );
                }
            }
            DockLayoutKind::MultiIslandBar => {
                // Authentic 2-Island Windhawk layout (`LiquidGlassClear` & `DockLike`):
                // Pure Mac Dock (Bar ON): [Start + Apps] | [Trash + Studio]
                // Classic (Bar OFF):      [Start + Apps] | [Unified Tray + Clock]
                let pure_mode = cfg.is_clean_top_bar_active();
                let iy0 = (y + h - 31.0) * u;
                let iy1 = (y + h - 6.0) * u;
                let pad_x = if pure_mode {
                    if w < 260.0 { 22.0 } else { 32.0 }
                } else if w < 260.0 {
                    10.0
                } else {
                    16.0
                };
                let right_w = if pure_mode {
                    if w < 260.0 { 38.0 } else { 44.0 }
                } else if w < 260.0 {
                    56.0
                } else {
                    68.0
                };
                let gap_i = 10.0;
                let islands = [
                    D2D_RECT_F { left: (x + pad_x) * u, top: iy0, right: (x + w - pad_x - right_w - gap_i) * u, bottom: iy1 },
                    D2D_RECT_F { left: (x + w - pad_x - right_w) * u, top: iy0, right: (x + w - pad_x) * u, bottom: iy1 },
                ];
                for isl in islands {
                    draw_dock_shelf_and_art(rt, d2d, &br, isl, cfg, pal, anim_phase, 0.72, sweep_n, false, u, true);
                }
                let cy = (iy0 + iy1) * 0.5;
                // Island 1: Start + 5 app icons with silky wave magnification
                let mid_cx = (islands[0].left + islands[0].right) * 0.5;
                let n_apps = 6usize;
                let step = ((islands[0].right - islands[0].left - 18.0 * u) / n_apps as f32).min(27.0 * u);
                for idx in 0..n_apps {
                    let rel = idx as f32 - 2.5;
                    let dist = (rel - sweep * 0.85).abs();
                    let sw_k = if dist < 1.75 {
                        let c = (FRAC_PI_2 * (dist / 1.75)).cos();
                        1.0 + 0.28 * c * c
                    } else {
                        1.0
                    };
                    let ix = mid_cx + rel * step;
                    let icy = cy - (sw_k - 1.0) * 6.5 * u;
                    draw_clean_preview_glyph(rt, &br, ix, icy, 5.8 * u * sw_k, idx, u);
                    if idx == 1 || idx == 2 || idx == 4 {
                        draw_dock_indicator(rt, &br, theme, idx, ix, icy, D2D_RECT_F::default(), islands[0], MacDockEdge::Bottom, 1, dist < 0.65, u);
                    }
                }
                if pure_mode {
                    // Pure Mac Dock Island 2: Trash + Studio emblem
                    let r_cx = (islands[1].left + islands[1].right) * 0.5;
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.88));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: r_cx - 11.5 * u, top: cy - 4.5 * u, right: r_cx - 3.5 * u, bottom: cy + 4.5 * u },
                            radiusX: 1.8 * u,
                            radiusY: 1.8 * u,
                        },
                        &br,
                    );
                    br.SetColor(&rgba(245, 166, 66, 0.96));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: r_cx + 3.0 * u, top: cy - 4.5 * u, right: r_cx + 7.2 * u, bottom: cy + 4.5 * u },
                            radiusX: 1.8 * u,
                            radiusY: 1.8 * u,
                        },
                        &br,
                    );
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.88));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: r_cx + 8.6 * u, top: cy - 2.6 * u, right: r_cx + 11.6 * u, bottom: cy + 2.6 * u },
                            radiusX: 1.3 * u,
                            radiusY: 1.3 * u,
                        },
                        &br,
                    );
                } else {
                    // Classic Island 2: crisp dark/light ink unified tray + clock
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.82));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: islands[1].left + 11.0 * u, Y: cy }, radiusX: 2.0 * u, radiusY: 2.0 * u }, &br);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: islands[1].left + 18.0 * u, Y: cy }, radiusX: 2.0 * u, radiusY: 2.0 * u }, &br);
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: islands[1].left + 25.0 * u, top: cy - 3.6 * u, right: islands[1].right - 8.0 * u, bottom: cy - 1.0 * u },
                            radiusX: 1.0 * u,
                            radiusY: 1.0 * u,
                        },
                        &br,
                    );
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.72));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: islands[1].left + 29.0 * u, top: cy + 1.4 * u, right: islands[1].right - 8.0 * u, bottom: cy + 3.4 * u },
                            radiusX: 0.9 * u,
                            radiusY: 0.9 * u,
                        },
                        &br,
                    );
                }
            }
            DockLayoutKind::FullEdgeTaskbar => {
                // BlobLight, AerisGlassLight, CleanSlateCards: crisp full-edge architectural bar + animated icon cards
                let pure_mode = cfg.is_clean_top_bar_active();
                let shelf_r = D2D_RECT_F { left: x * u, top: (y + h - 27.0) * u, right: (x + w) * u, bottom: bot_y };
                draw_dock_shelf_and_art(rt, d2d, &br, shelf_r, cfg, pal, anim_phase, 0.70, sweep_n, false, u, true);
                let cy = (shelf_r.top + shelf_r.bottom) * 0.5;
                let card_w = if theme == TaskbarTheme::BlobLight { 24.0 * u } else { 22.0 * u };
                let card_gap = if theme == TaskbarTheme::AerisGlassLight { 2.0 * u } else { 5.0 * u };
                let n_cards = 6usize;
                let row_w = n_cards as f32 * card_w + (n_cards - 1) as f32 * card_gap;
                let center_frac = if pure_mode { 0.50 } else { 0.44 };
                let start_x = (x + w * center_frac) * u - row_w * 0.5;
                let start_x = start_x.max(shelf_r.left + 8.0 * u);

                for idx in 0..n_cards {
                    let hov = idx == 2;
                    let lift = if hov { 1.8 * u } else { 0.0 };
                    let cx_i = start_x + idx as f32 * (card_w + card_gap) + card_w * 0.5;
                    let cy_i = cy - lift;
                    let btn_r = D2D_RECT_F {
                        left: cx_i - card_w * 0.5,
                        top: cy_i - 9.5 * u,
                        right: cx_i + card_w * 0.5,
                        bottom: cy_i + 9.5 * u,
                    };
                    draw_dock_slot_fx(rt, d2d, &br, btn_r, cx_i, cy_i, 14.0 * u, shelf_r, theme, hov, hov, idx == 1 || idx == 2 || idx == 4, false, false, anim_phase, idx, u);
                    draw_clean_preview_glyph(rt, &br, cx_i, cy_i, 5.2 * u, idx, u);
                    if idx == 1 || idx == 2 || idx == 4 {
                        draw_dock_indicator(rt, &br, theme, idx, cx_i, cy_i, btn_r, shelf_r, MacDockEdge::Bottom, 1, hov, u);
                    }
                }
                if !pure_mode {
                    // Right clock + tray pill card matching theme style (hidden when Top Bar holds Clock/Tray)
                    let tr_r = D2D_RECT_F {
                        left: (x + w - 58.0) * u,
                        top: cy - 9.5 * u,
                        right: (x + w - 8.0) * u,
                        bottom: cy + 9.5 * u,
                    };
                    draw_dock_slot_fx(rt, d2d, &br, tr_r, (tr_r.left + tr_r.right) * 0.5, cy, 14.0 * u, shelf_r, theme, false, false, false, false, false, anim_phase, 9, u);
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.90));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: tr_r.left + 10.0 * u, top: cy - 3.6 * u, right: tr_r.right - 8.0 * u, bottom: cy - 1.0 * u },
                            radiusX: 1.0 * u,
                            radiusY: 1.0 * u,
                        },
                        &br,
                    );
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.72));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: tr_r.left + 14.0 * u, top: cy + 1.4 * u, right: tr_r.right - 8.0 * u, bottom: cy + 3.4 * u },
                            radiusX: 0.9 * u,
                            radiusY: 0.9 * u,
                        },
                        &br,
                    );
                }
            }
            _ => {
                // FishEyeShelf: OS26 Liquid Glass Light/Dark, One UI Light/Dark Chips, LuminosityFloat
                let pure_mode = cfg.is_clean_top_bar_active();
                let margin_x = if pure_mode {
                    if w < 260.0 { 22.0 } else { 32.0 }
                } else if w < 260.0 {
                    12.0
                } else {
                    18.0
                };
                let shelf_h = (if matches!(theme, TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark) {
                    25.5
                } else {
                    26.5
                }) * size_k;
                let shelf_r = D2D_RECT_F {
                    left: (x + margin_x) * u,
                    top: (y + h - shelf_h - 6.5) * u,
                    right: (x + w - margin_x) * u,
                    bottom: (y + h - 6.5) * u,
                };
                draw_dock_shelf_and_art(rt, d2d, &br, shelf_r, cfg, pal, anim_phase, 0.80, sweep_n, false, u, true);

                let cy = (shelf_r.top + shelf_r.bottom) * 0.5 - if theme.uses_icon_pads() { 1.4 * u } else { 0.0 };
                let has_one_ui_pill = !pure_mode
                    && matches!(theme, TaskbarTheme::OneUiLightChips | TaskbarTheme::OneUiDarkChips);
                let right_zone = if pure_mode {
                    34.0 * u
                } else if has_one_ui_pill {
                    56.0 * u
                } else {
                    42.0 * u
                };
                let apps_l = shelf_r.left + 12.0 * u;
                let apps_r = shelf_r.right - right_zone - 8.0 * u;
                let n_icons = 6usize;
                let step = ((apps_r - apps_l) / n_icons as f32).min(29.0 * size_k * u);
                let row_cx = (apps_l + apps_r) * 0.5;
                let is_padded = theme.uses_icon_pads();
                let ind_shelf = D2D_RECT_F {
                    left: shelf_r.left,
                    top: shelf_r.top,
                    right: shelf_r.right,
                    bottom: shelf_r.bottom + if is_padded { 2.4 * u } else { 0.0 },
                };

                for idx in 0..n_icons {
                    let rel = idx as f32 - 2.5;
                    let dist = (rel - sweep * 0.85).abs();
                    let sw_k = if mag_k > 0.01 && dist < 1.85 {
                        let c = (FRAC_PI_2 * (dist / 1.85)).cos();
                        1.0 + 0.42 * mag_k * c * c
                    } else {
                        1.0
                    };
                    let ix = row_cx + rel * step + (rel - sweep * 0.85).clamp(-1.0, 1.0) * 1.4 * mag_k * u;
                    let icy = cy - (sw_k - 1.0) * 7.8 * u;
                    let sz = (if is_padded { 14.5 } else { 13.0 }) * size_k * u * sw_k;
                    let hov = mag_k > 0.01 && dist < 0.65;
                    let s_rect = D2D_RECT_F {
                        left: ix - sz * 0.5,
                        top: icy - sz * 0.5,
                        right: ix + sz * 0.5,
                        bottom: icy + sz * 0.5,
                    };
                    draw_dock_slot_fx(rt, d2d, &br, s_rect, ix, icy, sz, shelf_r, theme, hov, idx == 2, true, false, false, anim_phase, idx, u);
                    draw_clean_preview_glyph(rt, &br, ix, icy, sz * (if is_padded { 0.34 } else { 0.44 }), idx, u);
                    if idx == 0 || idx == 2 || idx == 4 {
                        draw_dock_indicator(rt, &br, theme, idx, ix, icy, s_rect, ind_shelf, MacDockEdge::Bottom, 1, hov || idx == 2, u);
                    }
                }

                // Divider + right zone (Trash + Studio in Pure Mac Dock mode; Clock/Tray when Top Bar OFF)
                let cy_shelf = (shelf_r.top + shelf_r.bottom) * 0.5;
                let div_x = shelf_r.right - right_zone;
                draw_dock_divider(rt, &br, div_x, cy_shelf, shelf_r, theme, false, u);
                if pure_mode {
                    let tx = div_x + 12.0 * u;
                    let sx_u = div_x + 25.0 * u;
                    let u_sz = 12.5 * u;
                    for (ui, ux) in [(0usize, tx), (1usize, sx_u)] {
                        let ur = D2D_RECT_F {
                            left: ux - u_sz * 0.5,
                            top: cy_shelf - u_sz * 0.5,
                            right: ux + u_sz * 0.5,
                            bottom: cy_shelf + u_sz * 0.5,
                        };
                        draw_dock_slot_fx(rt, d2d, &br, ur, ux, cy_shelf, u_sz, shelf_r, theme, false, false, true, false, false, anim_phase, 8 + ui, u);
                        if ui == 0 {
                            let tc = if theme == TaskbarTheme::OneUiLightChips { (46, 52, 64) } else { ink_m };
                            br.SetColor(&rgba(tc.0, tc.1, tc.2, 0.90));
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F { left: ux - 3.0 * u, top: cy_shelf - 3.4 * u, right: ux + 3.0 * u, bottom: cy_shelf + 3.4 * u },
                                    radiusX: 1.2 * u,
                                    radiusY: 1.2 * u,
                                },
                                &br,
                            );
                        } else {
                            br.SetColor(&rgba(245, 166, 66, 0.96));
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F { left: ux - 3.2 * u, top: cy_shelf - 3.4 * u, right: ux + 0.4 * u, bottom: cy_shelf + 3.4 * u },
                                    radiusX: 1.4 * u,
                                    radiusY: 1.4 * u,
                                },
                                &br,
                            );
                        }
                    }
                } else if has_one_ui_pill {
                    // Vibrant One UI gradient clock pill on right!
                    let pill_r = D2D_RECT_F {
                        left: div_x + 6.0 * u,
                        top: cy_shelf - 7.5 * u,
                        right: shelf_r.right - 7.0 * u,
                        bottom: cy_shelf + 7.5 * u,
                    };
                    let prr = D2D1_ROUNDED_RECT { rect: pill_r, radiusX: 7.5 * u, radiusY: 7.5 * u };
                    let (c0, c1) = if theme == TaskbarTheme::OneUiLightChips {
                        ((242u8, 62u8, 92u8), (168u8, 68u8, 255u8))
                    } else {
                        ((48, 112, 232), (96, 158, 252))
                    };
                    let stops = [
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(c0.0, c0.1, c0.2, 0.96) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(c1.0, c1.1, c1.2, 0.96) },
                    ];
                    if let Some(g) = create_grad(rt, Vector2 { X: pill_r.left, Y: pill_r.top }, Vector2 { X: pill_r.right, Y: pill_r.bottom }, &stops) {
                        rt.FillRoundedRectangle(&prr, &g);
                    }
                    br.SetColor(&rgba(255, 255, 255, 0.94));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: pill_r.left + 8.0 * u, top: cy_shelf - 1.8 * u, right: pill_r.right - 8.0 * u, bottom: cy_shelf + 1.8 * u },
                            radiusX: 1.0 * u,
                            radiusY: 1.0 * u,
                        },
                        &br,
                    );
                } else {
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.86));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: div_x + 7.0 * u, top: cy_shelf - 3.2 * u, right: shelf_r.right - 9.0 * u, bottom: cy_shelf - 0.8 * u },
                            radiusX: 1.0 * u,
                            radiusY: 1.0 * u,
                        },
                        &br,
                    );
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.72));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: div_x + 11.0 * u, top: cy_shelf + 1.4 * u, right: shelf_r.right - 9.0 * u, bottom: cy_shelf + 3.4 * u },
                            radiusX: 0.9 * u,
                            radiusY: 0.9 * u,
                        },
                        &br,
                    );
                }
            }
        }
        return;
    }

    if cfg.is_clean_top_bar_active() {
        draw_clean_top_bar_preview(rt, &br, bar_x, y, bar_w, h, u, theme, cfg, pal);
    }

    match spec.layout {
        DockLayoutKind::MultiIslandBar => {
            // 3 distinctly separated floating islands!
            let iy0 = (y + h - 30.0) * u;
            let iy1 = (y + h - 6.0) * u;
            let islands = [
                D2D_RECT_F { left: (x + 10.0) * u, top: iy0, right: (x + 76.0) * u, bottom: iy1 },
                D2D_RECT_F { left: (x + 86.0) * u, top: iy0, right: (x + 216.0) * u, bottom: iy1 },
                D2D_RECT_F { left: (x + 226.0) * u, top: iy0, right: (x + w - 10.0) * u, bottom: iy1 },
            ];
            for isl in islands {
                draw_dock_shelf_and_art(rt, d2d, &br, isl, cfg, pal, anim_phase, 0.7, sweep_n, false, u, true);
            }
            let cy = (iy0 + iy1) * 0.5;
            // Left island: Start dot + active-app bar stub
            br.SetColor(&rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.92));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: (x + 17.0) * u, top: cy - 5.0 * u, right: (x + 27.0) * u, bottom: cy + 5.0 * u }, radiusX: 3.0 * u, radiusY: 3.0 * u },
                &br,
            );
            br.SetColor(&rgba(spec.tip_fg.0, spec.tip_fg.1, spec.tip_fg.2, 0.65));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: (x + 32.0) * u, top: cy - 2.2 * u, right: (x + 68.0) * u, bottom: cy + 2.2 * u }, radiusX: 1.1 * u, radiusY: 1.1 * u },
                &br,
            );
            // Center island icons (no mac fish-eye bulge upward!)
            for (idx, &(ir, ig, ib)) in icon_cols.iter().enumerate() {
                let ix = (x + 101.0 + idx as f32 * 25.0) * u;
                let h_s = if idx == 2 { 6.2 * u } else { 5.2 * u };
                br.SetColor(&rgba(ir, ig, ib, 0.96));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: ix - h_s, top: cy - h_s, right: ix + h_s, bottom: cy + h_s }, radiusX: 3.0 * u, radiusY: 3.0 * u },
                    &br,
                );
                if idx == 1 || idx == 2 {
                    draw_dock_indicator(rt, &br, theme, idx, ix, cy, D2D_RECT_F::default(), islands[1], MacDockEdge::Bottom, 1, idx == 2, u);
                }
            }
            // Right island: live clock pill + sys dot
            br.SetColor(&rgba(spec.tip_fg.0, spec.tip_fg.1, spec.tip_fg.2, 0.80));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: (x + 235.0) * u, top: cy - 2.6 * u, right: (x + 266.0) * u, bottom: cy + 2.6 * u }, radiusX: 1.2 * u, radiusY: 1.2 * u },
                &br,
            );
            br.SetColor(&rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.85));
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: (x + w - 22.0) * u, Y: cy }, radiusX: 4.0 * u, radiusY: 4.0 * u }, &br);
        }
        DockLayoutKind::FullEdgeTaskbar => {
            // Edge-to-edge flush taskbar anchored at bottom + wide labeled window buttons + right clock!
            let shelf_r = D2D_RECT_F { left: x * u, top: (y + h - 25.0) * u, right: (x + w) * u, bottom: bot_y };
            draw_dock_shelf_and_art(rt, d2d, &br, shelf_r, cfg, pal, anim_phase, 0.65, sweep_n, false, u, true);
            let cy = (shelf_r.top + shelf_r.bottom) * 0.5;
            // Start tile flush left
            br.SetColor(&rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.92));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: (x + 9.0) * u, top: cy - 6.0 * u, right: (x + 21.0) * u, bottom: cy + 6.0 * u }, radiusX: 3.0 * u, radiusY: 3.0 * u },
                &br,
            );
            // Wide labeled window buttons on left side
            let mut bx = (x + 30.0) * u;
            for (idx, &(ir, ig, ib)) in icon_cols.iter().take(4).enumerate() {
                let is_wide = idx < 2;
                let bw = if is_wide { 54.0 * u } else { 20.0 * u };
                let btn_r = D2D_RECT_F { left: bx, top: cy - 8.5 * u, right: bx + bw, bottom: cy + 8.5 * u };
                draw_dock_slot_fx(rt, d2d, &br, btn_r, bx + 9.0 * u, cy, 12.0 * u, shelf_r, theme, idx == 0, idx == 0, is_wide, false, false, anim_phase, idx, u);
                br.SetColor(&rgba(ir, ig, ib, 0.95));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx + 4.5 * u, top: cy - 4.8 * u, right: bx + 14.1 * u, bottom: cy + 4.8 * u }, radiusX: 2.2 * u, radiusY: 2.2 * u },
                    &br,
                );
                if is_wide {
                    br.SetColor(&rgba(244, 248, 255, 0.78));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx + 18.0 * u, top: cy - 1.8 * u, right: bx + bw - 6.0 * u, bottom: cy + 1.8 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u },
                        &br,
                    );
                }
                bx += bw + 4.0 * u;
            }
            // Right-end Clock + Show Desktop sliver
            br.SetColor(&rgba(240, 248, 255, 0.72));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: (x + w - 42.0) * u, top: cy - 2.2 * u, right: (x + w - 12.0) * u, bottom: cy + 2.2 * u }, radiusX: 1.1 * u, radiusY: 1.1 * u },
                &br,
            );
            br.SetColor(&rgba(spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2, 0.55));
            rt.DrawLine(Vector2 { X: (x + w - 6.0) * u, Y: shelf_r.top + 3.0 * u }, Vector2 { X: (x + w - 6.0) * u, Y: bot_y - 3.0 * u }, &br, 1.0 * u, None);
        }
        DockLayoutKind::IndependentOrbs => {
            // ZERO shelf bar! Pure standalone orbs / octagonal crystals floating individually
            let cx_mid = (x + w * 0.5) * u;
            let base_y = (y + h - 22.0) * u;
            // Subtle connective thread on Biolum/Prism
            if theme != TaskbarTheme::InvisibleGhostDock {
                br.SetColor(&rgba(spec.dot_glow.0, spec.dot_glow.1, spec.dot_glow.2, 0.24));
                rt.DrawLine(Vector2 { X: cx_mid - 74.0 * u, Y: base_y }, Vector2 { X: cx_mid + 74.0 * u, Y: base_y }, &br, 0.9 * u, None);
            }
            for (idx, &(ir, ig, ib)) in icon_cols.iter().enumerate() {
                let ix = cx_mid + (idx as f32 - 2.0) * 36.0 * u;
                let bob = if theme == TaskbarTheme::BiolumAbyssDock {
                    (anim_phase * 2.0 + idx as f32 * 1.1).sin() * 2.8 * u
                } else {
                    0.0
                };
                let iy = base_y + bob;
                let hov = idx == 2;
                let sz = if hov { 18.0 * u } else { 14.0 * u };
                draw_standalone_orb_node(rt, d2d, &br, ix, iy, sz, theme, hov, anim_phase, idx, u);
                let h_s = sz * 0.38;
                br.SetColor(&rgba(ir, ig, ib, 0.96));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: ix - h_s, top: iy - h_s, right: ix + h_s, bottom: iy + h_s }, radiusX: h_s * 0.45, radiusY: h_s * 0.45 },
                    &br,
                );
                if idx == 0 || idx == 2 || idx == 4 {
                    let s_r = D2D_RECT_F { left: ix - h_s, top: iy - h_s, right: ix + h_s, bottom: iy + sz * 0.54 };
                    let p_shelf = D2D_RECT_F { left: s_r.left, top: s_r.top, right: s_r.right, bottom: iy + sz * 0.54 + 5.5 * u };
                    draw_dock_indicator(rt, &br, theme, idx, ix, iy, s_r, p_shelf, MacDockEdge::Bottom, 1, hov, u);
                }
            }
        }
        DockLayoutKind::InlineMorphRail => {
            // Flat architectural strip + one slot morphed open horizontally [Icon | Label] inline!
            let shelf_r = D2D_RECT_F { left: (x + 18.0) * u, top: (y + h - 30.0) * u, right: (x + w - 18.0) * u, bottom: (y + h - 6.0) * u };
            draw_dock_shelf_and_art(rt, d2d, &br, shelf_r, cfg, pal, anim_phase, 0.65, sweep_n, false, u, true);
            let cy = (shelf_r.top + shelf_r.bottom) * 0.5;
            let mut tx = shelf_r.left + 10.0 * u;
            for (idx, &(ir, ig, ib)) in icon_cols.iter().enumerate() {
                let is_expanded = idx == 2;
                let tw = if is_expanded { 60.0 * u } else { 19.0 * u };
                let t_rect = D2D_RECT_F { left: tx, top: cy - 8.5 * u, right: tx + tw, bottom: cy + 8.5 * u };
                draw_dock_slot_fx(rt, d2d, &br, t_rect, tx + 9.0 * u, cy, 12.0 * u, shelf_r, theme, is_expanded, is_expanded, is_expanded, false, false, anim_phase, idx, u);
                br.SetColor(&rgba(ir, ig, ib, 0.96));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: tx + 4.5 * u, top: cy - 4.8 * u, right: tx + 14.1 * u, bottom: cy + 4.8 * u }, radiusX: 2.0 * u, radiusY: 2.0 * u },
                    &br,
                );
                if is_expanded {
                    br.SetColor(&rgba(spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2, 0.85));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: tx + 18.0 * u, top: cy - 2.0 * u, right: tx + tw - 6.0 * u, bottom: cy + 2.0 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u },
                        &br,
                    );
                }
                tx += tw + 5.0 * u;
            }
            // Integrated clock badge on right of strip
            br.SetColor(&rgba(spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2, 0.72));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: shelf_r.right - 34.0 * u, top: cy - 2.4 * u, right: shelf_r.right - 8.0 * u, bottom: cy + 2.4 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u },
                &br,
            );
        }
        DockLayoutKind::HudConsoleDeck => {
            // Stepped telemetry header deck + socketed icons (chamfered/portholes/reticles)
            let hdr_r = D2D_RECT_F { left: (x + 68.0) * u, top: (y + h - 39.0) * u, right: (x + w - 68.0) * u, bottom: (y + h - 27.0) * u };
            let shelf_r = D2D_RECT_F { left: (x + 24.0) * u, top: (y + h - 29.0) * u, right: (x + w - 24.0) * u, bottom: (y + h - 5.0) * u };
            // Header telemetry wing
            br.SetColor(&rgba(spec.bg_bot.0, spec.bg_bot.1, spec.bg_bot.2, 0.90));
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: hdr_r, radiusX: 3.0 * u, radiusY: 3.0 * u }, &br);
            br.SetColor(&rgba(spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2, 0.62));
            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: hdr_r, radiusX: 3.0 * u, radiusY: 3.0 * u }, &br, 1.0 * u, None);
            br.SetColor(&rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, 0.80));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: hdr_r.left + 8.0 * u, top: hdr_r.top + 3.0 * u, right: hdr_r.left + 58.0 * u, bottom: hdr_r.top + 6.5 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u },
                &br,
            );
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: hdr_r.right - 34.0 * u, top: hdr_r.top + 3.0 * u, right: hdr_r.right - 8.0 * u, bottom: hdr_r.top + 6.5 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u },
                &br,
            );

            draw_dock_shelf_and_art(rt, d2d, &br, shelf_r, cfg, pal, anim_phase, 0.72, sweep_n, false, u, true);
            let cy = (shelf_r.top + shelf_r.bottom) * 0.5;
            let dock_cx = (shelf_r.left + shelf_r.right) * 0.5;
            for (idx, &(ir, ig, ib)) in icon_cols.iter().enumerate() {
                let ix = dock_cx + (idx as f32 - 2.0) * 32.0 * u;
                let hov = idx == 2;
                let s_rect = D2D_RECT_F { left: ix - 8.5 * u, top: cy - 8.5 * u, right: ix + 8.5 * u, bottom: cy + 8.5 * u };
                draw_dock_slot_fx(rt, d2d, &br, s_rect, ix, cy, 13.0 * u, shelf_r, theme, hov, hov, true, false, false, anim_phase, idx, u);
                br.SetColor(&rgba(ir, ig, ib, 0.96));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: ix - 5.0 * u, top: cy - 5.0 * u, right: ix + 5.0 * u, bottom: cy + 5.0 * u }, radiusX: 2.2 * u, radiusY: 2.2 * u },
                    &br,
                );
                if idx == 0 || idx == 2 || idx == 3 {
                    draw_dock_indicator(rt, &br, theme, idx, ix, cy, s_rect, shelf_r, MacDockEdge::Bottom, 1, hov, u);
                }
            }
        }
        DockLayoutKind::FishEyeShelf => {
            // Classic floating curved shelf + parabolic wave magnification
            let shelf_r = D2D_RECT_F {
                left: (x + 26.0) * u,
                top: (y + h - 33.5) * u,
                right: (x + w - 26.0) * u,
                bottom: (y + h - 7.5) * u,
            };
            draw_dock_shelf_and_art(rt, d2d, &br, shelf_r, cfg, pal, anim_phase, 0.75, sweep_n, false, u, true);
            let dock_cx = (shelf_r.left + shelf_r.right) * 0.5;
            let cy = (shelf_r.top + shelf_r.bottom) * 0.5;
            let sweep = (anim_phase * 0.9).sin() * 1.15;
            for (idx, &(ir, ig, ib)) in icon_cols.iter().enumerate() {
                let dist = ((idx as f32 - 2.0) - sweep).abs();
                let sw_k = if dist < 1.8 {
                    let c = (FRAC_PI_2 * (dist / 1.8)).cos();
                    1.0 + 0.50 * c * c
                } else {
                    1.0
                };
                let half = 5.8 * u * sw_k;
                let ix = dock_cx + (idx as f32 - 2.0) * 23.0 * u + ((idx as f32 - 2.0) - sweep).clamp(-1.0, 1.0) * 1.6 * u;
                let icy = cy - (sw_k - 1.0) * 7.0 * u;
                let s_rect = D2D_RECT_F { left: ix - half, top: icy - half, right: ix + half, bottom: icy + half };
                draw_dock_slot_fx(rt, d2d, &br, s_rect, ix, icy, half * 2.0, shelf_r, theme, dist < 0.65, idx == 2, true, false, false, anim_phase, idx, u);
                br.SetColor(&rgba(ir, ig, ib, 0.96));
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: s_rect, radiusX: half * 0.48, radiusY: half * 0.48 }, &br);
                if idx == 0 || idx == 2 || idx == 3 {
                    draw_dock_indicator(rt, &br, theme, idx, ix, icy, s_rect, shelf_r, MacDockEdge::Bottom, 1, idx == 2, u);
                }
            }
            draw_dock_divider(rt, &br, dock_cx + 76.0 * u, cy, shelf_r, theme, false, u);
            br.SetColor(&rgba(spec.dot_idle.0, spec.dot_idle.1, spec.dot_idle.2, 0.72));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: dock_cx + 86.0 * u, top: cy - 5.0 * u, right: dock_cx + 96.0 * u, bottom: cy + 5.0 * u },
                    radiusX: 2.5 * u,
                    radiusY: 2.5 * u,
                },
                &br,
            );
        }
    }
    let _ = PI;
}

// =========================================================================
// ZERO-ALLOCATION LUXURY CAPSULE & TELEMETRY RING-PILL DIRECT2D ENGINE
// =========================================================================

#[inline]
fn lux_fnv1a_step(h: u64, v: u64) -> u64 {
    let mut x = h ^ v;
    x = x.wrapping_mul(0x100000001b3);
    x
}

#[inline]
fn lux_hash_bytes(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[inline]
fn lux_col_key(c: D2D1_COLOR_F) -> u64 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u64;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u64;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u64;
    let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u64;
    r | (g << 8) | (b << 16) | (a << 24)
}

#[inline]
pub fn lerp_d2d_color(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    let t = t.clamp(0.0, 1.0);
    D2D1_COLOR_F {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Formats `0..=999` + `'%'` directly into a stack UTF-16 buffer with zero heap allocation.
#[inline]
pub fn fmt_pct_u16(pct: f32, buf: &mut [u16; 16]) -> usize {
    let v = pct.clamp(0.0, 999.0).round() as u32;
    let mut n = fmt_u32_u16(v, buf);
    if n < buf.len() {
        buf[n] = '%' as u16;
        n += 1;
    }
    n
}

/// Formats temperature `0..=999` + `'°'` directly into a stack UTF-16 buffer with zero heap allocation.
#[inline]
pub fn fmt_temp_c_u16(temp_c: f32, with_unit: bool, buf: &mut [u16; 16]) -> usize {
    let v = temp_c.clamp(0.0, 999.0).round() as u32;
    let mut n = fmt_u32_u16(v, buf);
    if n < buf.len() {
        buf[n] = 0x00B0; // degree symbol '°'
        n += 1;
    }
    if with_unit && n < buf.len() {
        buf[n] = 'C' as u16;
        n += 1;
    }
    n
}

#[inline]
fn fmt_u32_u16(mut v: u32, buf: &mut [u16; 16]) -> usize {
    let mut rev = [0u16; 8];
    let mut r_len = 0usize;
    if v == 0 {
        rev[0] = '0' as u16;
        r_len = 1;
    } else {
        while v > 0 && r_len < rev.len() {
            rev[r_len] = ('0' as u16) + (v % 10) as u16;
            v /= 10;
            r_len += 1;
        }
    }
    let count = r_len.min(buf.len());
    for i in 0..count {
        buf[i] = rev[r_len - 1 - i];
    }
    count
}

#[derive(Default)]
struct CachedGradSlot {
    key: u64,
    brush: Option<ID2D1LinearGradientBrush>,
}

#[derive(Default)]
struct CachedArcSlot {
    key: u64,
    geo: Option<ID2D1PathGeometry>,
}

#[derive(Default)]
struct CachedFmtSlot {
    key: u64,
    tf: Option<IDWriteTextFormat>,
}

#[derive(Default)]
struct CachedLayoutSlot {
    key: u64,
    layout: Option<IDWriteTextLayout>,
}

struct LuxuryRtEntry {
    rt_ptr: usize,
    last_used: u64,
    factory_ptr: usize,
    solid_br: ID2D1SolidColorBrush,
    round_cap: Option<ID2D1StrokeStyle>,
    cached_bmp_ptr: usize,
    cached_bmp_brush: Option<ID2D1BitmapBrush>,
    grad_slots: [CachedGradSlot; 10],
    arc_slots: [CachedArcSlot; 18],
    fmt_slots: [CachedFmtSlot; 12],
    layout_slots: [CachedLayoutSlot; 8],
}

impl LuxuryRtEntry {
    unsafe fn new(rt: &ID2D1RenderTarget, stamp: u64) -> Option<Self> {
        let solid_br = rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None).ok()?;
        Some(Self {
            rt_ptr: rt.as_raw() as usize,
            last_used: stamp,
            factory_ptr: 0,
            solid_br,
            round_cap: None,
            cached_bmp_ptr: 0,
            cached_bmp_brush: None,
            grad_slots: Default::default(),
            arc_slots: Default::default(),
            fmt_slots: Default::default(),
            layout_slots: Default::default(),
        })
    }

    unsafe fn get_or_build_bmp_brush(
        &mut self,
        rt: &ID2D1RenderTarget,
        bmp: &ID2D1Bitmap,
    ) -> Option<ID2D1BitmapBrush> {
        let bp = bmp.as_raw() as usize;
        if self.cached_bmp_ptr != bp || self.cached_bmp_brush.is_none() {
            self.cached_bmp_ptr = bp;
            let props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            self.cached_bmp_brush = rt.CreateBitmapBrush(bmp, Some(&props), None).ok();
        }
        self.cached_bmp_brush.clone()
    }

    unsafe fn ensure_round_cap(&mut self, fac: &ID2D1Factory) -> Option<ID2D1StrokeStyle> {
        let fp = fac.as_raw() as usize;
        if self.factory_ptr != fp || self.round_cap.is_none() {
            self.factory_ptr = fp;
            self.round_cap = fac
                .CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        ..Default::default()
                    },
                    None,
                )
                .ok();
            // Clear factory-bound geometries when factory identity changes
            for s in &mut self.arc_slots {
                s.key = 0;
                s.geo = None;
            }
        }
        self.round_cap.clone()
    }

    unsafe fn get_or_build_grad(
        &mut self,
        rt: &ID2D1RenderTarget,
        slot: usize,
        p0: Vector2,
        p1: Vector2,
        stops: &[D2D1_GRADIENT_STOP],
    ) -> Option<ID2D1LinearGradientBrush> {
        let slot = slot % self.grad_slots.len();
        let mut h = 0xcbf29ce484222325u64;
        h = lux_fnv1a_step(h, stops.len() as u64);
        for st in stops {
            h = lux_fnv1a_step(h, lux_col_key(st.color));
            h = lux_fnv1a_step(h, (st.position * 1000.0).round() as u64);
        }
        if self.grad_slots[slot].key == h {
            if let Some(ref br) = self.grad_slots[slot].brush {
                br.SetStartPoint(p0);
                br.SetEndPoint(p1);
                return Some(br.clone());
            }
        }
        let col = rt
            .CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            .ok()?;
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: p0,
            endPoint: p1,
        };
        let br = rt.CreateLinearGradientBrush(&props, None, &col).ok()?;
        self.grad_slots[slot].key = h;
        self.grad_slots[slot].brush = Some(br.clone());
        Some(br)
    }

    unsafe fn get_or_build_arc(
        &mut self,
        fac: &ID2D1Factory,
        slot: usize,
        cx: f32,
        cy: f32,
        r: f32,
        start_deg: f32,
        sweep_deg: f32,
    ) -> Option<ID2D1PathGeometry> {
        let slot = slot % self.arc_slots.len();
        let (a_beg, sw) = if sweep_deg < 0.0 {
            (start_deg + sweep_deg, (-sweep_deg).min(359.4))
        } else {
            (start_deg, sweep_deg.min(359.4))
        };
        if sw < 0.25 || r < 0.5 {
            return None;
        }
        let fp = fac.as_raw() as usize;
        let mut key = 0xcbf29ce484222325u64;
        key = lux_fnv1a_step(key, fp as u64);
        key = lux_fnv1a_step(key, (cx * 8.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (cy * 8.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (r * 8.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (a_beg * 8.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (sw * 8.0).round() as i64 as u64);

        if self.arc_slots[slot].key == key {
            if let Some(ref geo) = self.arc_slots[slot].geo {
                return Some(geo.clone());
            }
        }
        let a0 = a_beg.to_radians();
        let a1 = (a_beg + sw).to_radians();
        let p0 = Vector2 { X: cx + r * a0.cos(), Y: cy + r * a0.sin() };
        let p1 = Vector2 { X: cx + r * a1.cos(), Y: cy + r * a1.sin() };
        let geo = fac.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: p1,
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: if sw > 180.0 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close().ok()?;
        self.arc_slots[slot].key = key;
        self.arc_slots[slot].geo = Some(geo.clone());
        Some(geo)
    }

    unsafe fn get_or_build_top_rim(
        &mut self,
        fac: &ID2D1Factory,
        slot: usize,
        rect: D2D_RECT_F,
        rad: f32,
    ) -> Option<ID2D1PathGeometry> {
        let slot = slot % self.arc_slots.len();
        let w = (rect.right - rect.left).max(4.0);
        let h = (rect.bottom - rect.top).max(4.0);
        let r = rad.clamp(2.0, (w * 0.5).min(h * 0.5));
        let inset = 0.75f32;
        let top_y = rect.top + inset;
        let ri = (r - inset).max(1.5);
        let fp = fac.as_raw() as usize;
        let mut key = 0x811c9dc5u64;
        key = lux_fnv1a_step(key, fp as u64);
        key = lux_fnv1a_step(key, (rect.left * 4.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (rect.top * 4.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (w * 4.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (h * 4.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (ri * 4.0).round() as i64 as u64);
        if self.arc_slots[slot].key == key {
            if let Some(ref geo) = self.arc_slots[slot].geo {
                return Some(geo.clone());
            }
        }
        // Trace open top-lip contour from left upper shoulder (~205 deg) -> crown -> right upper shoulder (~335 deg)
        let lcx = rect.left + inset + ri;
        let rcx = rect.right - inset - ri;
        let cy = rect.top + inset + ri;
        let a_start = 204.0f32.to_radians();
        let a_end = 336.0f32.to_radians();
        let p_start = Vector2 { X: lcx + ri * a_start.cos(), Y: cy + ri * a_start.sin() };
        let p_top_l = Vector2 { X: lcx, Y: top_y };
        let p_top_r = Vector2 { X: rcx, Y: top_y };
        let p_end = Vector2 { X: rcx + ri * a_end.cos(), Y: cy + ri * a_end.sin() };
        let geo = fac.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        sink.BeginFigure(p_start, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: p_top_l,
            size: D2D_SIZE_F { width: ri, height: ri },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        if p_top_r.X > p_top_l.X + 0.5 {
            sink.AddLine(p_top_r);
        }
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: p_end,
            size: D2D_SIZE_F { width: ri, height: ri },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close().ok()?;
        self.arc_slots[slot].key = key;
        self.arc_slots[slot].geo = Some(geo.clone());
        Some(geo)
    }

    unsafe fn get_or_build_tf(
        &mut self,
        dw: &IDWriteFactory,
        custom_fonts: Option<&IDWriteFontCollection>,
        slot: usize,
        preferred: &str,
        size_dip: f32,
        weight: DWRITE_FONT_WEIGHT,
        align_center: bool,
    ) -> Option<IDWriteTextFormat> {
        let slot = slot % self.fmt_slots.len();
        let dw_ptr = dw.as_raw() as usize;
        let cf_ptr = custom_fonts.map(|c| c.as_raw() as usize).unwrap_or(0);
        let q_sz = (size_dip.clamp(5.0, 96.0) * 10.0).round() as u64;
        let mut key = 0xcbf29ce484222325u64;
        key = lux_fnv1a_step(key, dw_ptr as u64);
        key = lux_fnv1a_step(key, cf_ptr as u64);
        key = lux_fnv1a_step(key, q_sz);
        key = lux_fnv1a_step(key, weight.0 as u64);
        key = lux_fnv1a_step(key, u64::from(align_center));
        key = lux_hash_bytes(key, preferred.trim().as_bytes());

        if self.fmt_slots[slot].key == key {
            if let Some(ref tf) = self.fmt_slots[slot].tf {
                return Some(tf.clone());
            }
        }

        let try_create = |name_w: PCWSTR, coll: Option<&IDWriteFontCollection>| -> Option<IDWriteTextFormat> {
            dw.CreateTextFormat(
                name_w,
                coll,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                (q_sz as f32) / 10.0,
                windows::core::w!("en-US"),
            )
            .ok()
        };

        let mut tf_opt: Option<IDWriteTextFormat> = None;
        let trimmed = preferred.trim();
        if !trimmed.is_empty() {
            let mut fbuf = [0u16; 64];
            let mut fn_len = 0usize;
            for cu in trimmed.encode_utf16() {
                if fn_len + 1 >= fbuf.len() {
                    break;
                }
                fbuf[fn_len] = cu;
                fn_len += 1;
            }
            fbuf[fn_len] = 0;
            let name_pw = PCWSTR(fbuf.as_ptr());
            if let Some(cf) = custom_fonts {
                let mut idx = 0u32;
                let mut exists = windows::core::BOOL(0);
                if cf.FindFamilyName(name_pw, &mut idx, &mut exists).is_ok() && exists.as_bool() {
                    tf_opt = try_create(name_pw, Some(cf));
                }
            }
            if tf_opt.is_none() {
                let mut sys_col = None;
                if dw.GetSystemFontCollection(&mut sys_col, false).is_ok() {
                    if let Some(ref sc) = sys_col {
                        let mut idx = 0u32;
                        let mut exists = windows::core::BOOL(0);
                        if sc.FindFamilyName(name_pw, &mut idx, &mut exists).is_ok() && exists.as_bool() {
                            tf_opt = try_create(name_pw, None);
                        }
                    }
                }
            }
        }
        if tf_opt.is_none() {
            if let Some(cf) = custom_fonts {
                let sf = windows::core::w!("SF Pro Display");
                let mut idx = 0u32;
                let mut exists = windows::core::BOOL(0);
                if cf.FindFamilyName(sf, &mut idx, &mut exists).is_ok() && exists.as_bool() {
                    tf_opt = try_create(sf, Some(cf));
                }
            }
        }
        if tf_opt.is_none() {
            tf_opt = try_create(windows::core::w!("Segoe UI"), None);
        }

        if let Some(ref tf) = tf_opt {
            let _ = tf.SetTextAlignment(if align_center {
                DWRITE_TEXT_ALIGNMENT_CENTER
            } else {
                DWRITE_TEXT_ALIGNMENT_LEADING
            });
            let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            if let Ok(sign) = dw.CreateEllipsisTrimmingSign(tf) {
                let _ = tf.SetTrimming(&trim, &sign);
            }
            self.fmt_slots[slot].key = key;
            self.fmt_slots[slot].tf = Some(tf.clone());
        }
        tf_opt
    }

    unsafe fn get_or_build_layout(
        &mut self,
        dw: &IDWriteFactory,
        custom_fonts: Option<&IDWriteFontCollection>,
        slot: usize,
        preferred_font: &str,
        size_dip: f32,
        weight: DWRITE_FONT_WEIGHT,
        align_center: bool,
        text: &str,
        max_w: f32,
        max_h: f32,
    ) -> Option<IDWriteTextLayout> {
        let lslot = slot % self.layout_slots.len();
        let fslot = 4 + (slot % 8);
        let qw = (max_w.max(4.0) * 4.0).round() as u64;
        let qh = (max_h.max(4.0) * 4.0).round() as u64;
        let mut key = 0xcbf29ce484222325u64;
        key = lux_fnv1a_step(key, dw.as_raw() as usize as u64);
        key = lux_fnv1a_step(key, (size_dip * 10.0).round() as u64);
        key = lux_fnv1a_step(key, weight.0 as u64);
        key = lux_fnv1a_step(key, u64::from(align_center));
        key = lux_fnv1a_step(key, qw);
        key = lux_fnv1a_step(key, qh);
        key = lux_hash_bytes(key, preferred_font.as_bytes());
        key = lux_hash_bytes(key, text.as_bytes());

        if self.layout_slots[lslot].key == key {
            if let Some(ref lay) = self.layout_slots[lslot].layout {
                return Some(lay.clone());
            }
        }
        let tf = self.get_or_build_tf(dw, custom_fonts, fslot, preferred_font, size_dip, weight, align_center)?;
        let mut tbuf = [0u16; 192];
        let mut tlen = 0usize;
        for cu in text.encode_utf16() {
            if tlen >= tbuf.len() {
                break;
            }
            tbuf[tlen] = cu;
            tlen += 1;
        }
        let layout = dw
            .CreateTextLayout(&tbuf[..tlen], &tf, max_w.max(4.0), max_h.max(4.0))
            .ok()?;
        let _ = layout.SetParagraphAlignment(if align_center {
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER
        } else {
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR
        });
        let trim = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            delimiter: 0,
            delimiterCount: 0,
        };
        if let Ok(sign) = dw.CreateEllipsisTrimmingSign(&tf) {
            let _ = layout.SetTrimming(&trim, &sign);
        }
        self.layout_slots[lslot].key = key;
        self.layout_slots[lslot].layout = Some(layout.clone());
        Some(layout)
    }
}

struct LuxHudCacheStore {
    stamp: u64,
    entries: Vec<LuxuryRtEntry>,
}

impl LuxHudCacheStore {
    const fn new() -> Self {
        Self {
            stamp: 0,
            entries: Vec::new(),
        }
    }
}

thread_local! {
    static LUX_HUD_CACHE: RefCell<LuxHudCacheStore> = const { RefCell::new(LuxHudCacheStore::new()) };
}

pub fn evict_luxury_hud_rt(rt: &ID2D1RenderTarget) {
    let ptr = rt.as_raw() as usize;
    LUX_HUD_CACHE.with(|c| {
        if let Ok(mut store) = c.try_borrow_mut() {
            store.entries.retain(|e| e.rt_ptr != ptr);
        }
    });
    evict_os26_keycap_cache_ptr(ptr);
}

/// Clears thread-local D2D caches (`LUX_HUD_CACHE` and `OS26_KEYCAP_CACHE`) prior to COM teardown.
pub fn clear_luxury_hud_caches() {
    LUX_HUD_CACHE.with(|c| {
        if let Ok(mut store) = c.try_borrow_mut() {
            store.entries.clear();
        }
    });
    OS26_KEYCAP_CACHE.with(|c| {
        if let Ok(mut store) = c.try_borrow_mut() {
            store.entries.clear();
        }
    });
}

unsafe fn with_lux_rt_entry<F, R>(rt: &ID2D1RenderTarget, f: F) -> Option<R>
where
    F: FnOnce(&mut LuxuryRtEntry) -> R,
{
    let ptr = rt.as_raw() as usize;
    LUX_HUD_CACHE.with(|c| {
        let mut store = c.try_borrow_mut().ok()?;
        store.stamp = store.stamp.wrapping_add(1);
        let stamp = store.stamp;
        if let Some(pos) = store.entries.iter().position(|e| e.rt_ptr == ptr) {
            store.entries[pos].last_used = stamp;
            return Some(f(&mut store.entries[pos]));
        }
        if store.entries.len() >= 8 {
            if let Some((oldest_i, _)) = store
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| e.last_used)
            {
                store.entries.swap_remove(oldest_i);
            }
        }
        let mut entry = LuxuryRtEntry::new(rt, stamp)?;
        let out = f(&mut entry);
        store.entries.push(entry);
        Some(out)
    })
}

/// Draws a bitmap clipped smoothly to a rounded rectangle using a cached `ID2D1BitmapBrush`
/// with zero `ID2D1Layer` or geometry allocations per frame.
pub unsafe fn draw_cached_rounded_bitmap(
    rt: &ID2D1RenderTarget,
    bmp: &ID2D1Bitmap,
    rr: &D2D1_ROUNDED_RECT,
) -> bool {
    let bsz = bmp.GetSize();
    if bsz.width <= 0.5 || bsz.height <= 0.5 {
        return false;
    }
    let dw = (rr.rect.right - rr.rect.left).max(1.0);
    let dh = (rr.rect.bottom - rr.rect.top).max(1.0);
    let mut drawn = false;
    let _ = with_lux_rt_entry(rt, |cache| {
        if let Some(br) = cache.get_or_build_bmp_brush(rt, bmp) {
            let xf = Matrix3x2 {
                M11: dw / bsz.width,
                M12: 0.0,
                M21: 0.0,
                M22: dh / bsz.height,
                M31: rr.rect.left,
                M32: rr.rect.top,
            };
            br.SetTransform(&xf);
            rt.FillRoundedRectangle(rr, &br);
            drawn = true;
        }
    });
    drawn
}

/// Renders an original smoked frosted-glass floating capsule (`rx = h / 2`) with Chameleon
/// ambient glass tinting, soft internal frosted sheen, and a curved 1px subtle top rim highlight.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_luxury_glass_capsule(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    rect: D2D_RECT_F,
    rx_opt: Option<f32>,
    pal: &ThemePalette,
    glass_alpha_pct: u8,
    rim_alpha_pct: u8,
    s: f32,
    hovered: bool,
    custom_bg: Option<(D2D1_COLOR_F, D2D1_COLOR_F)>,
    custom_rim: Option<D2D1_COLOR_F>,
) {
    let w = (rect.right - rect.left).max(16.0);
    let h = (rect.bottom - rect.top).max(16.0);
    let rad = rx_opt.unwrap_or(h * 0.5).clamp(2.0, (h * 0.5).min(w * 0.5));
    let pill_rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: rad,
        radiusY: rad,
    };
    let ga = (glass_alpha_pct as f32 / 255.0).clamp(0.18, 0.94);
    let ra = (rim_alpha_pct as f32 / 255.0).clamp(0.08, 1.0);

    let _ = with_lux_rt_entry(rt, |cache| {
        // 1. Soft luxury ambient elevation shadow
        for (expand, off_y, alpha) in [(5.5 * s, 2.2 * s, 0.22f32), (2.2 * s, 1.0 * s, 0.28f32)] {
            let sh = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.left - expand * 0.5,
                    top: rect.top + off_y,
                    right: rect.right + expand * 0.5,
                    bottom: rect.bottom + expand + off_y * 0.4,
                },
                radiusX: rad + expand * 0.5,
                radiusY: rad + expand * 0.5,
            };
            cache.solid_br.SetColor(&rgba(4, 6, 10, alpha));
            rt.FillRoundedRectangle(&sh, &cache.solid_br);
        }

        // 2. Frosted dark glass body with Live Chameleon ambient color inheritance
        let obsidian_top = rgba(18, 21, 28, 1.0);
        let obsidian_bot = rgba(9, 11, 16, 1.0);
        let (bg_top, bg_bot) = if let Some((c1, c2)) = custom_bg {
            (c1, c2)
        } else {
            let ct = lerp_d2d_color(obsidian_top, pal.glass_top_col(1.0), 0.34);
            let cb = lerp_d2d_color(obsidian_bot, pal.glass_bot_col(1.0), 0.28);
            (
                D2D1_COLOR_F { a: (ga + 0.32).clamp(0.68, 0.94), ..ct },
                D2D1_COLOR_F { a: (ga + 0.38).clamp(0.76, 0.96), ..cb },
            )
        };
        let bg_mid = lerp_d2d_color(bg_top, bg_bot, 0.52);
        let bg_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: bg_top },
            D2D1_GRADIENT_STOP { position: 0.46, color: bg_mid },
            D2D1_GRADIENT_STOP { position: 1.0, color: bg_bot },
        ];
        if let Some(bg_br) = cache.get_or_build_grad(
            rt,
            0,
            Vector2 { X: rect.left, Y: rect.top },
            Vector2 { X: rect.left, Y: rect.bottom },
            &bg_stops,
        ) {
            rt.FillRoundedRectangle(&pill_rr, &bg_br);
        }

        // 3. Subtle diagonal Chameleon ambient bloom (subtle studio warmth/tint)
        if custom_bg.is_none() {
            let acc_c = pal.accent_col(if hovered { 0.14 } else { 0.09 });
            let acc_fade = pal.accent_col(0.0);
            let acc_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: acc_c },
                D2D1_GRADIENT_STOP { position: 0.42, color: acc_fade },
                D2D1_GRADIENT_STOP { position: 1.0, color: pal.deep_col(0.04) },
            ];
            if let Some(ab) = cache.get_or_build_grad(
                rt,
                1,
                Vector2 { X: rect.left, Y: rect.top },
                Vector2 { X: rect.right, Y: rect.bottom },
                &acc_stops,
            ) {
                rt.FillRoundedRectangle(&pill_rr, &ab);
            }
        }

        // 4. Inner frosted crown sheen (zero-allocation, no ID2D1Layer)
        let inset = 1.0 * s;
        let sheen_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: pill_rr.rect.left + inset,
                top: pill_rr.rect.top + inset,
                right: pill_rr.rect.right - inset,
                bottom: pill_rr.rect.bottom - inset,
            },
            radiusX: (pill_rr.radiusX - inset).max(0.0),
            radiusY: (pill_rr.radiusY - inset).max(0.0),
        };
        let sheen_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, if hovered { 0.095 } else { 0.065 }) },
            D2D1_GRADIENT_STOP { position: 0.24, color: rgba(255, 255, 255, if hovered { 0.028 } else { 0.018 }) },
            D2D1_GRADIENT_STOP { position: 0.46, color: rgba(255, 255, 255, 0.0) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
        ];
        if let Some(sb) = cache.get_or_build_grad(
            rt,
            2,
            Vector2 { X: rect.left, Y: rect.top },
            Vector2 { X: rect.left, Y: rect.bottom },
            &sheen_stops,
        ) {
            rt.FillRoundedRectangle(&sheen_rr, &sb);
        }

        // 5. Outer fine glass rim outline tinted subtly by Chameleon rim/accent
        let rim_base = custom_rim.unwrap_or_else(|| lerp_d2d_color(rgba(218, 228, 244, 1.0), pal.rim_col(1.0), 0.45));
        let outer_col = D2D1_COLOR_F {
            a: (ra * if hovered { 0.42 } else { 0.26 }).clamp(0.08, 0.65),
            ..rim_base
        };
        cache.solid_br.SetColor(&outer_col);
        rt.DrawRoundedRectangle(&pill_rr, &cache.solid_br, 0.9 * s, None);

        // 6. Signature 1px subtle top edge highlight curved smoothly along capsule upper lip
        let top_mid = custom_rim.unwrap_or_else(|| lerp_d2d_color(rgba(255, 255, 255, 1.0), pal.light_col(1.0), 0.22));
        let hi_edge = D2D1_COLOR_F { a: 0.0, ..top_mid };
        let hi_mid = D2D1_COLOR_F {
            a: (0.28 + ra * 0.24 + if hovered { 0.12 } else { 0.0 }).clamp(0.18, 0.62),
            ..top_mid
        };
        let hi_crown = D2D1_COLOR_F {
            a: (0.44 + ra * 0.28 + if hovered { 0.14 } else { 0.0 }).clamp(0.28, 0.78),
            ..top_mid
        };
        let hi_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: hi_edge },
            D2D1_GRADIENT_STOP { position: 0.22, color: hi_mid },
            D2D1_GRADIENT_STOP { position: 0.5, color: hi_crown },
            D2D1_GRADIENT_STOP { position: 0.78, color: hi_mid },
            D2D1_GRADIENT_STOP { position: 1.0, color: hi_edge },
        ];
        let stroke_w = 1.0 * s.clamp(0.85, 1.45);
        if let Some(hg) = cache.get_or_build_grad(
            rt,
            3,
            Vector2 { X: rect.left, Y: rect.top },
            Vector2 { X: rect.right, Y: rect.top },
            &hi_stops,
        ) {
            if let Some(fac) = d2d {
                if let Some(rim_geo) = cache.get_or_build_top_rim(fac, 16, rect, rad) {
                    let cap = cache.ensure_round_cap(fac);
                    rt.DrawGeometry(&rim_geo, &hg, stroke_w, cap.as_ref());
                    return;
                }
            }
            let inset_x = (rad * 0.52).clamp(8.0 * s, w * 0.25);
            let hl_y = rect.top + 0.85 * s;
            rt.DrawLine(
                Vector2 { X: rect.left + inset_x, Y: hl_y },
                Vector2 { X: rect.right - inset_x, Y: hl_y },
                &hg,
                stroke_w,
                None,
            );
        }
    });
}

/// Renders a precision circular arc telemetry meter using cached Direct2D `ID2D1PathGeometry`
/// (`D2D1_ARC_SEGMENT`) + cached `D2D1_CAP_STYLE_ROUND` stroke with zero steady-state allocations.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_telemetry_arc_ring(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    slot_idx: usize,
    cx: f32,
    cy: f32,
    radius: f32,
    stroke_w: f32,
    start_deg: f32,
    max_sweep_deg: f32,
    ratio: f32,
    track_col: D2D1_COLOR_F,
    accent_col: D2D1_COLOR_F,
    glow_col: D2D1_COLOR_F,
    s: f32,
) {
    let r = radius.max(3.0);
    let max_sw = max_sweep_deg.clamp(30.0, 359.4);
    let act_sw = (ratio.clamp(0.02, 1.0) * max_sw).min(359.4);
    let _ = with_lux_rt_entry(rt, |cache| {
        if let Some(fac) = d2d {
            let cap = cache.ensure_round_cap(fac);
            let track_slot = (slot_idx % 6) * 2;
            let val_slot = track_slot + 1;

            if let Some(tr_geo) = cache.get_or_build_arc(fac, track_slot, cx, cy, r, start_deg, max_sw) {
                // Subtle recessed instrument bezel shadow inside the arc ring
                cache.solid_br.SetColor(&rgba(0, 0, 0, 0.20));
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy },
                        radiusX: (r - stroke_w * 0.72).max(2.0),
                        radiusY: (r - stroke_w * 0.72).max(2.0),
                    },
                    &cache.solid_br,
                    (stroke_w * 0.42).max(0.75 * s),
                    None,
                );
                cache.solid_br.SetColor(&track_col);
                rt.DrawGeometry(&tr_geo, &cache.solid_br, stroke_w, cap.as_ref());
            }

            if let Some(val_geo) = cache.get_or_build_arc(fac, val_slot, cx, cy, r, start_deg, act_sw) {
                if glow_col.a > 0.01 {
                    cache.solid_br.SetColor(&glow_col);
                    rt.DrawGeometry(&val_geo, &cache.solid_br, stroke_w * 2.05, cap.as_ref());
                }
                cache.solid_br.SetColor(&accent_col);
                rt.DrawGeometry(&val_geo, &cache.solid_br, stroke_w, cap.as_ref());

                // Crisp specular highlight pip at live arc endpoint
                let end_rad = (start_deg + act_sw).to_radians();
                let pip = Vector2 {
                    X: cx + r * end_rad.cos(),
                    Y: cy + r * end_rad.sin(),
                };
                cache.solid_br.SetColor(&rgba(255, 255, 255, (accent_col.a * 0.72).clamp(0.15, 0.85)));
                let pip_r = (stroke_w * 0.42).max(1.1 * s);
                rt.FillEllipse(&D2D1_ELLIPSE { point: pip, radiusX: pip_r, radiusY: pip_r }, &cache.solid_br);
            }
            return;
        }

        // GDI/fallback elliptical track when factory handle is absent
        cache.solid_br.SetColor(&track_col);
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: r,
                radiusY: r,
            },
            &cache.solid_br,
            stroke_w,
            None,
        );
    });
}

/// Renders pulsing rounded vertical equalizer waveform pills hooked to live audio bands
/// with zero heap/COM allocations per frame.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_pill_equalizer_waveform(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    bands: &[f32; 12],
    is_playing: bool,
    pal: &ThemePalette,
    c1_ov: Option<D2D1_COLOR_F>,
    c2_ov: Option<D2D1_COLOR_F>,
    s: f32,
) {
    const BAR_COUNT: usize = 10;
    const BAND_MAP: [usize; BAR_COUNT] = [1, 2, 3, 5, 6, 7, 8, 9, 10, 11];
    const SHAPE_ENV: [f32; BAR_COUNT] = [0.58, 0.76, 0.92, 1.0, 0.96, 1.0, 0.92, 0.80, 0.66, 0.54];

    let avail_w = (rect.right - rect.left).max(12.0);
    let avail_h = (rect.bottom - rect.top).max(8.0);
    let cy = (rect.top + rect.bottom) * 0.5;
    let step = avail_w / BAR_COUNT as f32;
    let bar_w = (step * 0.54).clamp(2.2 * s, 3.6 * s);
    let rad = bar_w * 0.5;
    let raw_sum: f32 = bands.iter().copied().sum();
    let active = is_playing || raw_sum > 0.025;

    let col_root = c2_ov.unwrap_or_else(|| pal.accent_col(0.90));
    let col_peak = c1_ov.unwrap_or_else(|| lerp_d2d_color(pal.light_col(1.0), rgba(255, 255, 255, 1.0), 0.22));
    let col_idle = lerp_d2d_color(pal.muted_col(0.42), pal.accent_col(0.36), 0.45);

    let _ = with_lux_rt_entry(rt, |cache| {
        for i in 0..BAR_COUNT {
            let bx = rect.left + (i as f32 + 0.5) * step - bar_w * 0.5;
            let amp = bands[BAND_MAP[i]].clamp(0.0, 1.0);
            let scaled = (amp * SHAPE_ENV[i] * 1.18).clamp(0.0, 1.0);
            let bh = if active {
                (bar_w + (avail_h - bar_w) * (0.14 + scaled * 0.86)).clamp(bar_w, avail_h)
            } else {
                (bar_w * (0.95 + 0.35 * SHAPE_ENV[i])).clamp(2.4 * s, avail_h * 0.25)
            };
            let bar_col = if active {
                lerp_d2d_color(col_root, col_peak, scaled)
            } else {
                col_idle
            };
            if active && scaled > 0.14 {
                let glow_expand = 1.15 * s;
                let glow_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bx - glow_expand,
                        top: cy - bh * 0.5 - glow_expand * 0.65,
                        right: bx + bar_w + glow_expand,
                        bottom: cy + bh * 0.5 + glow_expand * 0.65,
                    },
                    radiusX: rad + glow_expand,
                    radiusY: rad + glow_expand,
                };
                cache.solid_br.SetColor(&D2D1_COLOR_F {
                    a: (0.12 + scaled * 0.14).clamp(0.08, 0.26),
                    ..bar_col
                });
                rt.FillRoundedRectangle(&glow_rr, &cache.solid_br);
            }
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: bx,
                    top: cy - bh * 0.5,
                    right: bx + bar_w,
                    bottom: cy + bh * 0.5,
                },
                radiusX: rad,
                radiusY: rad,
            };
            cache.solid_br.SetColor(&bar_col);
            rt.FillRoundedRectangle(&rr, &cache.solid_br);
            if active && scaled > 0.42 {
                let cap_r = (bar_w * 0.34).max(0.85 * s);
                cache.solid_br.SetColor(&rgba(255, 255, 255, (0.35 + scaled * 0.35).clamp(0.3, 0.72)));
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: bx + bar_w * 0.5, Y: cy - bh * 0.5 + cap_r + 0.5 * s },
                        radiusX: cap_r,
                        radiusY: cap_r,
                    },
                    &cache.solid_br,
                );
            }
        }
    });
}

/// Zero-allocation stack UTF-16 DirectWrite draw helper using cached `IDWriteTextFormat`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_cached_u16_text(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    fmt_slot: usize,
    preferred_font: &str,
    size_dip: f32,
    bold: bool,
    align_center: bool,
    rect: D2D_RECT_F,
    col: D2D1_COLOR_F,
    shadow_col: Option<D2D1_COLOR_F>,
    shadow_off: f32,
    u16_slice: &[u16],
) {
    let weight = if bold {
        DWRITE_FONT_WEIGHT_BOLD
    } else {
        DWRITE_FONT_WEIGHT_SEMI_BOLD
    };
    let _ = with_lux_rt_entry(rt, |cache| {
        if let Some(tf) = cache.get_or_build_tf(dw, custom_fonts, fmt_slot, preferred_font, size_dip, weight, align_center) {
            if let Some(sc) = shadow_col {
                let s_rc = D2D_RECT_F {
                    left: rect.left + shadow_off,
                    top: rect.top + shadow_off,
                    right: rect.right + shadow_off,
                    bottom: rect.bottom + shadow_off,
                };
                cache.solid_br.SetColor(&sc);
                rt.DrawText(u16_slice, &tf, &s_rc, &cache.solid_br, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
            cache.solid_br.SetColor(&col);
            rt.DrawText(u16_slice, &tf, &rect, &cache.solid_br, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    });
}

/// Draws single-line text with cached `IDWriteTextLayout` + ellipsis truncation (`...`),
/// incurring zero UTF-16 or layout allocations across steady 60 FPS animation frames.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_cached_ellipsis_text(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    slot: usize,
    preferred_font: &str,
    size_dip: f32,
    semibold: bool,
    text: &str,
    rect: D2D_RECT_F,
    col: D2D1_COLOR_F,
    shadow_col: Option<D2D1_COLOR_F>,
    shadow_off: f32,
) {
    let max_w = (rect.right - rect.left).max(4.0);
    let max_h = (rect.bottom - rect.top).max(4.0);
    let weight = if semibold {
        DWRITE_FONT_WEIGHT_SEMI_BOLD
    } else {
        DWRITE_FONT_WEIGHT_REGULAR
    };
    let _ = with_lux_rt_entry(rt, |cache| {
        if let Some(layout) = cache.get_or_build_layout(
            dw,
            custom_fonts,
            slot,
            preferred_font,
            size_dip,
            weight,
            false,
            text,
            max_w,
            max_h,
        ) {
            if let Some(sc) = shadow_col {
                cache.solid_br.SetColor(&sc);
                rt.DrawTextLayout(
                    Vector2 { X: rect.left + shadow_off, Y: rect.top + shadow_off },
                    &layout,
                    &cache.solid_br,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            cache.solid_br.SetColor(&col);
            rt.DrawTextLayout(
                Vector2 { X: rect.left, Y: rect.top },
                &layout,
                &cache.solid_br,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
    });
}

/// Draws a reusable Direct2D vector transport glyph (`prev`, `play`, `pause`, `next`) or filled/stroked circle
/// using the cached solid brush in `dock_themes`.
pub unsafe fn with_cached_solid_brush<F>(rt: &ID2D1RenderTarget, col: D2D1_COLOR_F, f: F)
where
    F: FnOnce(&ID2D1SolidColorBrush),
{
    let _ = with_lux_rt_entry(rt, |cache| {
        cache.solid_br.SetColor(&col);
        f(&cache.solid_br);
    });
}

/// Zero-allocation cached filled triangle geometry (`ID2D1PathGeometry` cached by quantized vertices).
pub unsafe fn draw_cached_triangle(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    slot_idx: usize,
    p0: Vector2,
    p1: Vector2,
    p2: Vector2,
    col: D2D1_COLOR_F,
) {
    let Some(fac) = d2d else { return; };
    let slot = 12 + (slot_idx % 4);
    let _ = with_lux_rt_entry(rt, |cache| {
        let mut key = 0x811c9dc5u64;
        key = lux_fnv1a_step(key, fac.as_raw() as usize as u64);
        for p in [p0, p1, p2] {
            key = lux_fnv1a_step(key, (p.X * 4.0).round() as i64 as u64);
            key = lux_fnv1a_step(key, (p.Y * 4.0).round() as i64 as u64);
        }
        let geo_opt = if cache.arc_slots[slot].key == key {
            cache.arc_slots[slot].geo.clone()
        } else {
            let built = (|| -> Option<ID2D1PathGeometry> {
                let g = fac.CreatePathGeometry().ok()?;
                let sink = g.Open().ok()?;
                sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(p1);
                sink.AddLine(p2);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close().ok()?;
                Some(g)
            })();
            if let Some(ref g) = built {
                cache.arc_slots[slot].key = key;
                cache.arc_slots[slot].geo = Some(g.clone());
            }
            built
        };
        if let Some(ref g) = geo_opt {
            cache.solid_br.SetColor(&col);
            rt.FillGeometry(g, &cache.solid_br, None);
        }
    });
}

/// Zero-allocation cached crescent moon glyph (`ID2D1PathGeometry` cached by center/radius).
pub unsafe fn draw_cached_crescent(
    rt: &ID2D1RenderTarget,
    d2d: Option<&ID2D1Factory>,
    cx: f32,
    cy: f32,
    r: f32,
    col: D2D1_COLOR_F,
) {
    let Some(fac) = d2d else { return; };
    use windows::Win32::Graphics::Direct2D::Common::ID2D1SimplifiedGeometrySink;
    use windows::Win32::Graphics::Direct2D::D2D1_COMBINE_MODE_EXCLUDE;
    let _ = with_lux_rt_entry(rt, |cache| {
        const SLOT: usize = 15;
        let mut key = 0x811c9dc5u64;
        key = lux_fnv1a_step(key, fac.as_raw() as usize as u64);
        key = lux_fnv1a_step(key, (cx * 4.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (cy * 4.0).round() as i64 as u64);
        key = lux_fnv1a_step(key, (r * 4.0).round() as i64 as u64);
        let geo_opt = if cache.arc_slots[SLOT].key == key {
            cache.arc_slots[SLOT].geo.clone()
        } else {
            let built = (|| -> Option<ID2D1PathGeometry> {
                let outer = fac
                    .CreateEllipseGeometry(&D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy },
                        radiusX: r,
                        radiusY: r,
                    })
                    .ok()?;
                let inner = fac
                    .CreateEllipseGeometry(&D2D1_ELLIPSE {
                        point: Vector2 { X: cx + r * 0.43, Y: cy - r * 0.34 },
                        radiusX: r * 0.83,
                        radiusY: r * 0.83,
                    })
                    .ok()?;
                let path = fac.CreatePathGeometry().ok()?;
                let sink = path.Open().ok()?;
                let simp: ID2D1SimplifiedGeometrySink = sink.cast().ok()?;
                let og: ID2D1Geometry = outer.cast().ok()?;
                let ig: ID2D1Geometry = inner.cast().ok()?;
                og.CombineWithGeometry(&ig, D2D1_COMBINE_MODE_EXCLUDE, None, 0.1, &simp).ok()?;
                sink.Close().ok()?;
                Some(path)
            })();
            if let Some(ref g) = built {
                cache.arc_slots[SLOT].key = key;
                cache.arc_slots[SLOT].geo = Some(g.clone());
            }
            built
        };
        if let Some(ref g) = geo_opt {
            cache.solid_br.SetColor(&col);
            rt.FillGeometry(g, &cache.solid_br, None);
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum CleanTopBarItem {
    StartLogo,
    ActiveApp,
    GlobalMenu(u8),
    MenuFiles,
    MenuWindows,
    MenuStudio,
    MenuDock,
    HiddenTray,
    Volume,
    Wifi,
    Battery,
    Search,
    ControlCenter,
    Clock,
}

#[derive(Clone, Debug)]
pub struct CleanTopBarSlot {
    pub item: CleanTopBarItem,
    pub rect: D2D_RECT_F,
    pub label: String,
}

pub struct CleanTopBarRenderInfo<'a> {
    pub fg_app_name: &'a str,
    pub global_menu_labels: &'a [String],
    pub clock_label: &'a str,
    pub vol_pct: u8,
    pub vol_muted: bool,
    pub net_connected: bool,
    pub net_wifi: bool,
    pub net_strength: u8,
    pub bat_pct: Option<u8>,
    pub bat_charging: bool,
    pub bat_saver: bool,
    pub hovered: Option<CleanTopBarItem>,
    pub pressed: Option<CleanTopBarItem>,
    pub floating: bool,
    pub at_bottom: bool,
}

/// Returns the crystal-clear Windows 11 `SetWindowCompositionAttribute` `AABBGGRR` acrylic tint
/// tuned per theme and scaled smoothly by `tint_alpha` (`0..=255`).
#[allow(dead_code)]
pub fn clean_acrylic_tint_abgr(theme: TaskbarTheme, for_top_bar: bool) -> u32 {
    clean_acrylic_tint_abgr_with_alpha(theme, for_top_bar, theme.preview_preset().2)
}

pub fn clean_acrylic_tint_abgr_with_alpha(
    theme: TaskbarTheme,
    for_top_bar: bool,
    tint_alpha: u8,
) -> u32 {
    let spec = dock_spec(theme);
    let pack = crate::liquid_backdrop::pack_abgr;
    let (cr, cg, cb, def_a, max_a): (u8, u8, u8, u8, u8) = if theme.is_mac_glass() {
        match theme {
            TaskbarTheme::MacTahoeLiquidClear | TaskbarTheme::MacVisionOpticalGlass => {
                (244, 248, 255, 1, 14)
            }
            TaskbarTheme::MacSequoiaFrostLight => (246, 249, 255, 1, 22),
            TaskbarTheme::MacTahoeTintedGlass => (44, 68, 126, 1, 24),
            TaskbarTheme::MacTahoeLiquidDark => (18, 22, 32, 1, 28),
            _ => (32, 34, 40, 1, 32),
        }
    } else if spec.light_mode_paper {
        if theme == TaskbarTheme::AlabasterBrassDock {
            (246, 240, 230, if for_top_bar { 64 } else { 48 }, 228)
        } else {
            (244, 248, 255, if for_top_bar { 56 } else { 42 }, 224)
        }
    } else {
        match theme {
            TaskbarTheme::LiquidGlassClear | TaskbarTheme::BorderlessGhost => {
                (226, 236, 250, if for_top_bar { 22 } else { 18 }, 196)
            }
            TaskbarTheme::Os26LiquidGlassDark | TaskbarTheme::PrismaticCrystalDock => {
                (148, 178, 214, if for_top_bar { 28 } else { 22 }, 208)
            }
            TaskbarTheme::DockLikeDark => {
                (28, 44, 78, if for_top_bar { 48 } else { 42 }, 224)
            }
            TaskbarTheme::TourbillonNoirDock | TaskbarTheme::ObsidianGoldVaultDock => {
                (26, 26, 30, if for_top_bar { 54 } else { 42 }, 228)
            }
            TaskbarTheme::KyotoHinokiDock => {
                (64, 44, 30, if for_top_bar { 58 } else { 44 }, 230)
            }
            TaskbarTheme::OrbitalTelemetryDock => {
                (14, 24, 38, if for_top_bar { 50 } else { 38 }, 226)
            }
            TaskbarTheme::OneUiLightChips | TaskbarTheme::LuminosityFloat => {
                (32, 38, 48, if for_top_bar { 46 } else { 38 }, 220)
            }
            TaskbarTheme::MatterTilesDark
            | TaskbarTheme::RosePineTiles
            | TaskbarTheme::CatppuccinTiles => (spec.bg_mid.0, spec.bg_mid.1, spec.bg_mid.2, 118, 240),
            _ => (30, 36, 48, if for_top_bar { 44 } else { 36 }, 224),
        }
    };
    let scaled = scale_dock_theme_alpha(
        theme,
        def_a as f32 / 255.0,
        tint_alpha,
        2.0 / 255.0,
        max_a as f32 / 255.0,
    );
    pack(cr, cg, cb, (scaled * 255.0).round().clamp(2.0, 244.0) as u8)
}

/// Wallpaper-aware & shelf-opacity-aware hardware DWM Acrylic tint for Clean & Minimal docks and Top Bar.
pub fn clean_acrylic_tint_abgr_for_cfg(
    cfg: &AppConfig,
    for_top_bar: bool,
    tint_alpha: u8,
    shelf_pct: u8,
) -> u32 {
    let spec = dock_spec(cfg.tb_theme);
    let base = clean_acrylic_tint_abgr_with_alpha(cfg.tb_theme, for_top_bar, tint_alpha);
    let base_a = ((base >> 24) & 0xFF) as f32;
    let (cr, cg, cb) = if let (true, Some(rgb)) = (for_top_bar, cfg.top_bar_custom_bg_rgb) {
        unpack_rgb(rgb)
    } else if let (false, Some(rgb)) = (for_top_bar, cfg.w_shelf.custom_bg_rgb) {
        unpack_rgb(rgb)
    } else if cfg.tb_match_wallpaper {
        let prof = crate::theme::resolve_wallpaper_profile(cfg);
        let edge = if for_top_bar {
            crate::config::MacDockEdge::Top
        } else {
            cfg.mac_dock_edge
        };
        let (gt, gm, _) = prof.glass_gradient_for_edge(edge, spec.light_mode_paper);
        if spec.light_mode_paper {
            crate::theme::blend_oklab((212, 222, 236), gm, 0.72)
        } else {
            crate::theme::blend_oklab(gt, prof.edge_zone_rgb(edge), 0.30)
        }
    } else if spec.light_mode_paper && !for_top_bar {
        // Cool translucent silver-glass base — completely eliminates Win11 chalky-white Acrylic washout!
        (208, 218, 232)
    } else {
        (
            (base & 0xFF) as u8,
            ((base >> 8) & 0xFF) as u8,
            ((base >> 16) & 0xFF) as u8,
        )
    };
    let eff_a = if for_top_bar {
        let op_k = (cfg.top_bar_opacity_pct.min(100) as f32 / 55.0).clamp(0.05, 2.2);
        (base_a * op_k).round().clamp(1.0, 228.0) as u8
    } else {
        // Smooth continuous macOS glass ramp across shelf_pct = 21..=100:
        //   21% -> alpha 1  (crystal-clear real-time Gaussian blur, ZERO milky washout!)
        //   50% -> alpha ~20 (authentic translucent macOS Sequoia/Sonoma dock glass)
        //   75% -> alpha ~58 (lush frosted glass)
        //  100% -> alpha ~124 (rich satin frosted card)
        let u = ((shelf_pct.saturating_sub(20) as f32) / 80.0).clamp(0.0, 1.0);
        let max_frost = (base_a.max(68.0) * 1.12).clamp(96.0, 148.0);
        let curve = 1.0 + (max_frost - 1.0) * (0.18 * u + 0.82 * u * u);
        curve.round().clamp(1.0, 168.0) as u8
    };
    crate::liquid_backdrop::pack_abgr(cr, cg, cb, eff_a)
}

/// Computes deterministic hit-test & paint slot geometry for the Clean & Minimal macOS / Windhawk Status Menu Bar.
#[cfg(test)]
pub fn layout_clean_top_bar(
    bar_r: D2D_RECT_F,
    info: &CleanTopBarRenderInfo<'_>,
    u: f32,
) -> Vec<CleanTopBarSlot> {
    layout_clean_top_bar_cfg(bar_r, info, &AppConfig::default(), u)
}

/// Config-aware Top Bar slot layout honoring per-module visibility toggles.
pub fn layout_clean_top_bar_cfg(
    bar_r: D2D_RECT_F,
    info: &CleanTopBarRenderInfo<'_>,
    cfg: &AppConfig,
    u: f32,
) -> Vec<CleanTopBarSlot> {
    let mut slots = Vec::with_capacity(14);
    let pad_x = if info.floating { 12.0 * u } else { 10.0 * u };
    let y0 = bar_r.top + 3.0 * u;
    let y1 = (bar_r.bottom - 3.0 * u).max(y0 + 12.0 * u);

    // Measure right wing first so dynamic Global Menu items never collide with status icons.
    let mut right_slots = Vec::with_capacity(8);
    let mut rx = bar_r.right - pad_x;
    if cfg.top_bar_show_clock && (cfg.w_clock.show_time || cfg.w_clock.show_date) {
        let clock_txt = if info.clock_label.trim().is_empty() {
            "12:00".to_string()
        } else {
            info.clock_label.trim().to_string()
        };
        let clock_w = ((clock_txt.chars().count() as f32) * 7.0 + 18.0).clamp(76.0, 198.0) * u;
        right_slots.push(CleanTopBarSlot {
            item: CleanTopBarItem::Clock,
            rect: D2D_RECT_F {
                left: rx - clock_w,
                top: y0,
                right: rx,
                bottom: y1,
            },
            label: clock_txt,
        });
        rx -= clock_w + 3.0 * u;
    }

    if cfg.top_bar_show_cc {
        let cc_w = 28.0 * u;
        right_slots.push(CleanTopBarSlot {
            item: CleanTopBarItem::ControlCenter,
            rect: D2D_RECT_F {
                left: rx - cc_w,
                top: y0,
                right: rx,
                bottom: y1,
            },
            label: String::new(),
        });
        rx -= cc_w + 2.0 * u;
    }

    if cfg.top_bar_show_search {
        let search_w = 26.0 * u;
        right_slots.push(CleanTopBarSlot {
            item: CleanTopBarItem::Search,
            rect: D2D_RECT_F {
                left: rx - search_w,
                top: y0,
                right: rx,
                bottom: y1,
            },
            label: String::new(),
        });
        rx -= search_w + 2.0 * u;
    }

    if cfg.top_bar_show_battery && cfg.w_tray.show_battery {
        if let Some(pct) = info.bat_pct {
            let bat_w = 56.0 * u;
            right_slots.push(CleanTopBarSlot {
                item: CleanTopBarItem::Battery,
                rect: D2D_RECT_F {
                    left: rx - bat_w,
                    top: y0,
                    right: rx,
                    bottom: y1,
                },
                label: format!("{}%", pct),
            });
            rx -= bat_w + 3.0 * u;
        }
    }

    if cfg.top_bar_show_wifi && cfg.w_tray.show_net {
        let wifi_w = 26.0 * u;
        right_slots.push(CleanTopBarSlot {
            item: CleanTopBarItem::Wifi,
            rect: D2D_RECT_F {
                left: rx - wifi_w,
                top: y0,
                right: rx,
                bottom: y1,
            },
            label: String::new(),
        });
        rx -= wifi_w + 2.0 * u;
    }

    if cfg.top_bar_show_sound && cfg.w_tray.show_audio {
        let vol_w = 26.0 * u;
        right_slots.push(CleanTopBarSlot {
            item: CleanTopBarItem::Volume,
            rect: D2D_RECT_F {
                left: rx - vol_w,
                top: y0,
                right: rx,
                bottom: y1,
            },
            label: String::new(),
        });
        rx -= vol_w + 2.0 * u;
    }

    let hidden_chev_w = if cfg.top_bar_show_hidden && cfg.w_tray.show_hidden_chevron {
        26.0 * u
    } else {
        0.0
    };
    let left_limit_x = (rx - hidden_chev_w - 16.0 * u).max(bar_r.left + 120.0 * u);

    // Left wing: Start prism logo + Bold Active App Name + dynamic Global App Menus (or Desktop menus)
    let mut lx = bar_r.left + pad_x;
    let logo_w = 28.0 * u;
    slots.push(CleanTopBarSlot {
        item: CleanTopBarItem::StartLogo,
        rect: D2D_RECT_F {
            left: lx,
            top: y0,
            right: lx + logo_w,
            bottom: y1,
        },
        label: String::new(),
    });
    lx += logo_w + 4.0 * u;

    if cfg.top_bar_show_app_menu {
        let app_short: String = if info.fg_app_name.trim().is_empty() {
            "Desktop".to_string()
        } else {
            let mut s = info.fg_app_name.trim().to_string();
            if s.chars().count() > 20 {
                s = s.chars().take(19).collect::<String>() + "…";
            }
            s
        };
        let app_w = ((app_short.chars().count() as f32) * 7.2 + 16.0).clamp(56.0, 162.0) * u;
        slots.push(CleanTopBarSlot {
            item: CleanTopBarItem::ActiveApp,
            rect: D2D_RECT_F {
                left: lx,
                top: y0,
                right: lx + app_w,
                bottom: y1,
            },
            label: app_short,
        });
        lx += app_w + 2.0 * u;

        if cfg.top_bar_global_menus && !info.global_menu_labels.is_empty() {
            for (idx, lbl) in info
                .global_menu_labels
                .iter()
                .take(crate::global_menu::MAX_GLOBAL_MENU_ITEMS)
                .enumerate()
            {
                let trimmed = lbl.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let mw = ((trimmed.chars().count() as f32) * 6.9 + 16.0).clamp(34.0, 128.0) * u;
                if lx + mw > left_limit_x {
                    break;
                }
                slots.push(CleanTopBarSlot {
                    item: CleanTopBarItem::GlobalMenu(idx as u8),
                    rect: D2D_RECT_F {
                        left: lx,
                        top: y0,
                        right: lx + mw,
                        bottom: y1,
                    },
                    label: trimmed.to_string(),
                });
                lx += mw + 2.0 * u;
            }
        } else {
            let menu_items = [
                (CleanTopBarItem::MenuFiles, "Files", 42.0),
                (CleanTopBarItem::MenuWindows, "Windows", 64.0),
                (CleanTopBarItem::MenuStudio, "Studio", 50.0),
                (CleanTopBarItem::MenuDock, "Dock", 42.0),
            ];
            for (item, lbl, w_dip) in menu_items {
                let mw = w_dip * u;
                if lx + mw > left_limit_x {
                    break;
                }
                slots.push(CleanTopBarSlot {
                    item,
                    rect: D2D_RECT_F {
                        left: lx,
                        top: y0,
                        right: lx + mw,
                        bottom: y1,
                    },
                    label: lbl.to_string(),
                });
                lx += mw + 2.0 * u;
            }
        }
    }

    slots.extend(right_slots);
    if cfg.top_bar_show_hidden && cfg.w_tray.show_hidden_chevron {
        let chev_w = 24.0 * u;
        if rx - chev_w > lx + 12.0 * u {
            slots.push(CleanTopBarSlot {
                item: CleanTopBarItem::HiddenTray,
                rect: D2D_RECT_F {
                    left: rx - chev_w,
                    top: y0,
                    right: rx,
                    bottom: y1,
                },
                label: String::new(),
            });
        }
    }

    slots
}

/// Draws a miniature crystal-clear macOS Top Menu Bar inside Clean & Minimal Studio preview cards.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_clean_top_bar_preview(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    u: f32,
    theme: TaskbarTheme,
    cfg: &AppConfig,
    pal: &ThemePalette,
) {
    let spec = dock_spec(theme);
    let floating = cfg.resolved_clean_top_bar_floating();
    let at_bottom = cfg.clean_top_bar_edge.is_bottom();
    let bar_h = 8.5 * u;
    let top_y = if at_bottom {
        (y + h) * u - bar_h - if floating { 2.0 * u } else { 0.0 }
    } else {
        y * u + if floating { 2.5 * u } else { 0.0 }
    };
    let margin_x = if floating { 8.0 * u } else { 0.0 };
    let r = D2D_RECT_F {
        left: x * u + margin_x,
        top: top_y,
        right: (x + w) * u - margin_x,
        bottom: top_y + bar_h,
    };
    let rad = if floating { bar_h * 0.5 } else { 0.0 };
    let bg_a = if spec.light_mode_paper {
        0.58
    } else if matches!(theme, TaskbarTheme::LiquidGlassClear | TaskbarTheme::Os26LiquidGlassDark | TaskbarTheme::BorderlessGhost) {
        0.26
    } else {
        0.54
    };
    br.SetColor(&rgba(spec.bg_top.0, spec.bg_top.1, spec.bg_top.2, bg_a));
    if floating {
        let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad };
        rt.FillRoundedRectangle(&rr, br);
        br.SetColor(&rgba(255, 255, 255, if spec.light_mode_paper { 0.72 } else { 0.42 }));
        rt.DrawRoundedRectangle(&rr, br, 0.65 * u, None);
    } else {
        rt.FillRectangle(&r, br);
        let line_y = if at_bottom { r.top } else { r.bottom };
        br.SetColor(&rgba(255, 255, 255, if spec.light_mode_paper { 0.55 } else { 0.24 }));
        rt.DrawLine(
            Vector2 { X: r.left, Y: line_y },
            Vector2 { X: r.right, Y: line_y },
            br,
            0.65 * u,
            None,
        );
    }
    let ink = pal.text_primary;
    let cy = (r.top + r.bottom) * 0.5;
    // Left mini brand dot + app bar + menu ticks
    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.90));
    rt.FillRoundedRectangle(
        &D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: r.left + 6.0 * u, top: cy - 1.8 * u, right: r.left + 9.6 * u, bottom: cy + 1.8 * u },
            radiusX: 0.9 * u,
            radiusY: 0.9 * u,
        },
        br,
    );
    rt.FillRoundedRectangle(
        &D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: r.left + 13.0 * u, top: cy - 1.3 * u, right: r.left + 31.0 * u, bottom: cy + 1.3 * u },
            radiusX: 1.0 * u,
            radiusY: 1.0 * u,
        },
        br,
    );
    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.52));
    rt.FillRoundedRectangle(
        &D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: r.left + 35.0 * u, top: cy - 1.0 * u, right: r.left + 46.0 * u, bottom: cy + 1.0 * u },
            radiusX: 0.8 * u,
            radiusY: 0.8 * u,
        },
        br,
    );
    rt.FillRoundedRectangle(
        &D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: r.left + 50.0 * u, top: cy - 1.0 * u, right: r.left + 62.0 * u, bottom: cy + 1.0 * u },
            radiusX: 0.8 * u,
            radiusY: 0.8 * u,
        },
        br,
    );
    // Right mini status dots + clock bar (or vibrant One UI gradient clock pill!)
    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.78));
    for dx in [34.0f32, 28.0, 22.0] {
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: r.right - dx * u, Y: cy },
                radiusX: 1.15 * u,
                radiusY: 1.15 * u,
            },
            br,
        );
    }
    if matches!(theme, TaskbarTheme::OneUiLightChips | TaskbarTheme::OneUiDarkChips) {
        let (c0, c1) = if theme == TaskbarTheme::OneUiLightChips {
            ((242u8, 62u8, 92u8), (168u8, 68u8, 255u8))
        } else {
            ((48, 112, 232), (96, 158, 252))
        };
        let pr = D2D_RECT_F {
            left: r.right - 19.0 * u,
            top: cy - 2.4 * u,
            right: r.right - 4.5 * u,
            bottom: cy + 2.4 * u,
        };
        if let Some(g) = create_grad(
            rt,
            Vector2 { X: pr.left, Y: pr.top },
            Vector2 { X: pr.right, Y: pr.bottom },
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(c0.0, c0.1, c0.2, 0.96) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(c1.0, c1.1, c1.2, 0.96) },
            ],
        ) {
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: pr, radiusX: 2.4 * u, radiusY: 2.4 * u },
                &g,
            );
        }
    } else {
        br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: r.right - 18.0 * u, top: cy - 1.3 * u, right: r.right - 5.0 * u, bottom: cy + 1.3 * u },
                radiusX: 1.0 * u,
                radiusY: 1.0 * u,
            },
            br,
        );
    }
}

/// Renders the photorealistic MacBook / Windhawk Liquid Glass Top (or Bottom) Status Menu Bar
/// exclusively for the 20 Clean & Minimal themes.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_clean_top_bar(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    tf_bold: &IDWriteTextFormat,
    tf_reg: &IDWriteTextFormat,
    bar_r: D2D_RECT_F,
    slots: &[CleanTopBarSlot],
    info: &CleanTopBarRenderInfo<'_>,
    cfg: &AppConfig,
    pal: &ThemePalette,
    u: f32,
) {
    let theme = cfg.tb_theme;
    let spec = dock_spec(theme);
    let custom_bg = cfg.top_bar_custom_bg_rgb.map(unpack_rgb);
    let is_light = if let Some(c) = custom_bg {
        rgb_luma(c) > 0.56
    } else {
        spec.light_mode_paper
    };
    let bar_h = (bar_r.bottom - bar_r.top).max(18.0 * u);
    let split_islands = cfg.clean_top_bar_style == crate::config::CleanTopBarStyle::SplitIslands;
    let rad = if info.floating || split_islands {
        (bar_h * 0.36).clamp(8.0 * u, 14.0 * u)
    } else {
        0.0
    };
    let live_hw = is_live_hw_blur_active();

    // Build 1 bar rect (FullWidth/Floating) or 2 wing island rects (SplitIslands)
    let mut bar_rects: Vec<D2D_RECT_F> = Vec::with_capacity(2);
    if split_islands {
        let mut l_min = f32::MAX;
        let mut l_max = f32::MIN;
        let mut r_min = f32::MAX;
        let mut r_max = f32::MIN;
        for s in slots {
            let is_left = matches!(
                s.item,
                CleanTopBarItem::StartLogo
                    | CleanTopBarItem::ActiveApp
                    | CleanTopBarItem::GlobalMenu(_)
                    | CleanTopBarItem::MenuFiles
                    | CleanTopBarItem::MenuWindows
                    | CleanTopBarItem::MenuStudio
                    | CleanTopBarItem::MenuDock
            );
            if is_left {
                l_min = l_min.min(s.rect.left);
                l_max = l_max.max(s.rect.right);
            } else {
                r_min = r_min.min(s.rect.left);
                r_max = r_max.max(s.rect.right);
            }
        }
        let pad_i = 10.0 * u;
        if l_min < l_max {
            bar_rects.push(D2D_RECT_F {
                left: (l_min - pad_i).max(bar_r.left),
                top: bar_r.top,
                right: (l_max + pad_i).min(bar_r.right),
                bottom: bar_r.bottom,
            });
        }
        if r_min < r_max {
            bar_rects.push(D2D_RECT_F {
                left: (r_min - pad_i).max(bar_r.left),
                top: bar_r.top,
                right: (r_max + pad_i).min(bar_r.right),
                bottom: bar_r.bottom,
            });
        }
        if bar_rects.is_empty() {
            bar_rects.push(bar_r);
        }
    } else {
        bar_rects.push(bar_r);
    }

    let op_scale = (cfg.top_bar_opacity_pct.min(100) as f32 / 55.0).clamp(0.0, 2.2);
    let wp_prof = if custom_bg.is_none() && cfg.tb_match_wallpaper {
        Some(crate::theme::resolve_wallpaper_profile(cfg))
    } else {
        None
    };
    let (gt, gb) = if let Some(c) = custom_bg {
        (shade_rgb(c, 12), shade_rgb(c, -10))
    } else if let Some(prof) = wp_prof {
        let edge = if info.at_bottom {
            crate::config::MacDockEdge::Bottom
        } else {
            crate::config::MacDockEdge::Top
        };
        let (t, _, b) = prof.glass_gradient_for_edge(edge, is_light);
        (t, b)
    } else {
        (spec.bg_top, spec.bg_bot)
    };

    for &cur_r in &bar_rects {
        let cx = (cur_r.left + cur_r.right) * 0.5;
        if info.floating || split_islands {
            draw_macos_soft_shadow(rt, br, cur_r, rad, false, is_light, u);
        } else {
            let sh_y0 = if info.at_bottom { cur_r.top - 5.0 * u } else { cur_r.bottom };
            let sh_y1 = if info.at_bottom { cur_r.top } else { cur_r.bottom + 5.0 * u };
            let sh_stops = if info.at_bottom {
                [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(0, 0, 0, 0.0) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(0, 0, 0, if is_light { 0.11 } else { 0.24 }) },
                ]
            } else {
                [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(0, 0, 0, if is_light { 0.11 } else { 0.24 }) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(0, 0, 0, 0.0) },
                ]
            };
            if let Some(sg) = create_grad(rt, Vector2 { X: cx, Y: sh_y0 }, Vector2 { X: cx, Y: sh_y1 }, &sh_stops) {
                rt.FillRectangle(&D2D_RECT_F { left: cur_r.left, top: sh_y0, right: cur_r.right, bottom: sh_y1 }, &sg);
            }
        }

        let has_blur = draw_backdrop_blurred_rrect(rt, d2d, cur_r, rad, 0.98, 0.95);
        let is_matte_card = matches!(
            theme,
            TaskbarTheme::MatterTilesDark
                | TaskbarTheme::MatterTilesLight
                | TaskbarTheme::RosePineTiles
                | TaskbarTheme::CatppuccinTiles
        );
        let raw_bar_a: f32 = if custom_bg.is_some() {
            if live_hw { 0.56 } else { 0.84 }
        } else if is_matte_card {
            if live_hw { 0.72 } else { 0.88 }
        } else if theme.is_mac_glass() {
            match theme {
                TaskbarTheme::MacTahoeLiquidClear => {
                    if has_blur { 0.16 } else { 0.24 }
                }
                TaskbarTheme::MacTahoeTintedGlass | TaskbarTheme::MacVisionOpticalGlass => {
                    if has_blur { 0.28 } else { 0.38 }
                }
                TaskbarTheme::MacSequoiaFrostLight => {
                    if has_blur { 0.34 } else { 0.44 }
                }
                TaskbarTheme::MacTahoeLiquidDark => {
                    if has_blur { 0.42 } else { 0.52 }
                }
                _ => {
                    if has_blur { 0.48 } else { 0.58 }
                }
            }
        } else if matches!(theme, TaskbarTheme::LiquidGlassClear | TaskbarTheme::BorderlessGhost) {
            if live_hw { 0.09 } else if has_blur { 0.14 } else { 0.34 }
        } else if matches!(theme, TaskbarTheme::Os26LiquidGlassDark | TaskbarTheme::Os26LiquidGlassLight) {
            if is_light {
                if live_hw { 0.24 } else if has_blur { 0.34 } else { 0.76 }
            } else if live_hw {
                0.14
            } else if has_blur {
                0.22
            } else {
                0.46
            }
        } else if is_light {
            if live_hw { 0.32 } else if has_blur { 0.44 } else { 0.84 }
        } else if live_hw {
            0.22
        } else if has_blur {
            0.34
        } else {
            0.64
        };
        let base_a = (scale_dock_theme_alpha(theme, raw_bar_a, cfg.tint_alpha, 0.02, 0.96) * op_scale)
            .clamp(0.0, 0.98);
        let bar_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(gt.0, gt.1, gt.2, (base_a + 0.04).min(0.98)) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(gb.0, gb.1, gb.2, base_a) },
        ];
        let bar_rr = D2D1_ROUNDED_RECT { rect: cur_r, radiusX: rad, radiusY: rad };
        if base_a > 0.005 {
            if let Some(bg) = create_grad(rt, Vector2 { X: cx, Y: cur_r.top }, Vector2 { X: cx, Y: cur_r.bottom }, &bar_stops) {
                if info.floating || split_islands {
                    rt.FillRoundedRectangle(&bar_rr, &bg);
                } else {
                    rt.FillRectangle(&cur_r, &bg);
                }
            }
        }
        let sheen_a = (if is_light { 0.34 } else { 0.14 }) * op_scale.min(1.2);
        let sheen_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, sheen_a) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
        ];
        let sheen_r = D2D_RECT_F {
            left: cur_r.left,
            top: cur_r.top,
            right: cur_r.right,
            bottom: cur_r.top + bar_h * 0.48,
        };
        if let Some(shg) = create_grad(rt, Vector2 { X: cx, Y: sheen_r.top }, Vector2 { X: cx, Y: sheen_r.bottom }, &sheen_stops) {
            if info.floating || split_islands {
                let srr = D2D1_ROUNDED_RECT { rect: sheen_r, radiusX: rad, radiusY: rad * 0.6 };
                rt.FillRoundedRectangle(&srr, &shg);
            } else {
                rt.FillRectangle(&sheen_r, &shg);
            }
        }
        if info.floating || split_islands {
            let prism_tint = if cfg.tb_match_wallpaper {
                Some((pal.accent_light, pal.accent))
            } else {
                None
            };
            draw_fresnel_glass_rim_tinted(rt, br, cur_r, rad, false, is_light, 1.04, u, 1.0, prism_tint);
        } else {
            let edge_y = if info.at_bottom { cur_r.top + 0.5 * u } else { cur_r.bottom - 0.5 * u };
            let line_stops = if cfg.tb_match_wallpaper {
                let (ar, ag, ab) = pal.rim;
                let (sr, sg, sb) = pal.accent_light;
                if is_light {
                    [
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(ar, ag, ab, 0.14) },
                        D2D1_GRADIENT_STOP { position: 0.5, color: rgba(ar, ag, ab, 0.34) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(sr, sg, sb, 0.14) },
                    ]
                } else {
                    [
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(sr, sg, sb, 0.24) },
                        D2D1_GRADIENT_STOP { position: 0.5, color: rgba(ar, ag, ab, 0.48) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(sr, sg, sb, 0.24) },
                    ]
                }
            } else if is_light {
                [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(0, 0, 0, 0.06) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba(0, 0, 0, 0.14) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(0, 0, 0, 0.06) },
                ]
            } else {
                [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(165, 224, 255, 0.18) },
                    D2D1_GRADIENT_STOP { position: 0.5, color: rgba(255, 255, 255, 0.34) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(246, 206, 236, 0.18) },
                ]
            };
            if let Some(lg) = create_grad(rt, Vector2 { X: cur_r.left, Y: edge_y }, Vector2 { X: cur_r.right, Y: edge_y }, &line_stops) {
                rt.DrawLine(Vector2 { X: cur_r.left, Y: edge_y }, Vector2 { X: cur_r.right, Y: edge_y }, &lg, 1.0 * u, None);
            }
        }
    }

    // 6. Adaptive crisp MacBook ink (or user custom Top Bar text color!)
    let (ink, ink_m) = if let Some(tc) = cfg.top_bar_custom_text_rgb {
        let rgb = unpack_rgb(tc);
        let muted = if rgb_luma(rgb) > 0.5 { shade_rgb(rgb, -28) } else { shade_rgb(rgb, 36) };
        (rgb, muted)
    } else if is_light {
        ((18u8, 22u8, 30u8), (58u8, 66u8, 80u8))
    } else {
        ((248u8, 251u8, 255u8), (214u8, 224u8, 238u8))
    };
    let text_shadow = rgb_luma(ink) > 0.55;

    // 7. Paint each interactive menu / status slot
    for slot in slots {
        let is_hov = info.hovered == Some(slot.item);
        let is_prs = info.pressed == Some(slot.item);
        let r = slot.rect;
        let scx = (r.left + r.right) * 0.5;
        let scy = (r.top + r.bottom) * 0.5;

        // Smooth macOS translucent rounded pill highlight on hover / press (wallpaper-tinted when Match Wallpaper is ON)
        if is_hov || is_prs {
            let hrr = D2D1_ROUNDED_RECT { rect: r, radiusX: 6.0 * u, radiusY: 6.0 * u };
            let ha = if is_light {
                if is_prs { 0.18 } else { 0.11 }
            } else if is_prs {
                0.30
            } else {
                0.19
            };
            if let Some(prof) = wp_prof {
                let hc = if is_light { prof.on_light_accent } else { prof.secondary_accent };
                br.SetColor(&rgba(hc.0, hc.1, hc.2, ha));
                rt.FillRoundedRectangle(&hrr, br);
                br.SetColor(&rgba(hc.0, hc.1, hc.2, if is_light { 0.24 } else { 0.36 }));
                rt.DrawRoundedRectangle(&hrr, br, 0.75 * u, None);
            } else {
                br.SetColor(&if is_light { rgba(16, 24, 38, ha) } else { rgba(255, 255, 255, ha) });
                rt.FillRoundedRectangle(&hrr, br);
                br.SetColor(&if is_light { rgba(0, 0, 0, 0.08) } else { rgba(255, 255, 255, 0.26) });
                rt.DrawRoundedRectangle(&hrr, br, 0.75 * u, None);
            }
        }

        match slot.item {
            CleanTopBarItem::StartLogo => {
                // Crisp 4-pane MacBook-minimal monochrome Start Prism mark
                let s = 5.4 * u;
                let g = 1.3 * u;
                let (lr, lg, lb) = if is_hov {
                    if let Some(prof) = wp_prof {
                        if is_light { prof.on_light_accent } else { prof.primary_accent }
                    } else {
                        spec.dot_glow
                    }
                } else {
                    ink
                };
                if text_shadow {
                    br.SetColor(&rgba(0, 0, 0, 0.28));
                    for &(dx, dy) in &[(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        let px = scx + if dx < 0.0 { -s - g * 0.5 } else { g * 0.5 };
                        let py = scy + 0.8 * u + if dy < 0.0 { -s - g * 0.5 } else { g * 0.5 };
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: px, top: py, right: px + s, bottom: py + s },
                                radiusX: 1.2 * u,
                                radiusY: 1.2 * u,
                            },
                            br,
                        );
                    }
                }
                br.SetColor(&rgba(lr, lg, lb, 0.96));
                for &(dx, dy) in &[(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let px = scx + if dx < 0.0 { -s - g * 0.5 } else { g * 0.5 };
                    let py = scy + if dy < 0.0 { -s - g * 0.5 } else { g * 0.5 };
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: px, top: py, right: px + s, bottom: py + s },
                            radiusX: 1.2 * u,
                            radiusY: 1.2 * u,
                        },
                        br,
                    );
                }
            }
            CleanTopBarItem::ActiveApp => {
                if text_shadow {
                    br.SetColor(&rgba(0, 0, 0, 0.34));
                    let sr = D2D_RECT_F { left: r.left, top: r.top + 0.8 * u, right: r.right, bottom: r.bottom + 0.8 * u };
                    draw_d2d_text(rt, &slot.label, tf_bold, &sr, br);
                }
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                draw_d2d_text(rt, &slot.label, tf_bold, &r, br);
            }
            CleanTopBarItem::GlobalMenu(_)
            | CleanTopBarItem::MenuFiles
            | CleanTopBarItem::MenuWindows
            | CleanTopBarItem::MenuStudio
            | CleanTopBarItem::MenuDock => {
                if text_shadow {
                    br.SetColor(&rgba(0, 0, 0, 0.30));
                    let sr = D2D_RECT_F { left: r.left, top: r.top + 0.8 * u, right: r.right, bottom: r.bottom + 0.8 * u };
                    draw_d2d_text(rt, &slot.label, tf_reg, &sr, br);
                }
                let tc = if is_hov { ink } else { ink_m };
                br.SetColor(&rgba(tc.0, tc.1, tc.2, if is_hov { 0.98 } else { 0.88 }));
                draw_d2d_text(rt, &slot.label, tf_reg, &r, br);
            }
            CleanTopBarItem::HiddenTray => {
                let sw = 1.45 * u;
                let dir = if info.at_bottom { -1.0 } else { 1.0 };
                let p0 = Vector2 { X: scx - 4.0 * u, Y: scy - 1.8 * u * dir };
                let p1 = Vector2 { X: scx, Y: scy + 2.2 * u * dir };
                let p2 = Vector2 { X: scx + 4.0 * u, Y: scy - 1.8 * u * dir };
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.86));
                rt.DrawLine(p0, p1, br, sw, None);
                rt.DrawLine(p1, p2, br, sw, None);
            }
            CleanTopBarItem::Volume => {
                // Crisp macOS speaker glyph + dynamic sound arcs
                let bx = scx - 5.2 * u;
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: bx, top: scy - 2.3 * u, right: bx + 2.8 * u, bottom: scy + 2.3 * u },
                        radiusX: 0.6 * u,
                        radiusY: 0.6 * u,
                    },
                    br,
                );
                if let Some(f) = d2d {
                    if let Ok(geo) = f.CreatePathGeometry() {
                        if let Ok(sink) = geo.Open() {
                            sink.BeginFigure(Vector2 { X: bx + 2.4 * u, Y: scy - 2.3 * u }, D2D1_FIGURE_BEGIN_FILLED);
                            sink.AddLine(Vector2 { X: bx + 6.0 * u, Y: scy - 4.8 * u });
                            sink.AddLine(Vector2 { X: bx + 6.0 * u, Y: scy + 4.8 * u });
                            sink.AddLine(Vector2 { X: bx + 2.4 * u, Y: scy + 2.3 * u });
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            let _ = sink.Close();
                            rt.FillGeometry(&geo, br, None);
                        }
                    }
                    if info.vol_muted || info.vol_pct == 0 {
                        br.SetColor(&rgba(245, 92, 96, 0.96));
                        rt.DrawLine(
                            Vector2 { X: bx + 7.6 * u, Y: scy - 2.8 * u },
                            Vector2 { X: bx + 11.6 * u, Y: scy + 2.8 * u },
                            br,
                            1.35 * u,
                            None,
                        );
                        rt.DrawLine(
                            Vector2 { X: bx + 11.6 * u, Y: scy - 2.8 * u },
                            Vector2 { X: bx + 7.6 * u, Y: scy + 2.8 * u },
                            br,
                            1.35 * u,
                            None,
                        );
                    } else {
                        let waves = if info.vol_pct > 62 { 2 } else { 1 };
                        for wi in 0..waves {
                            let wr = (2.8 + wi as f32 * 2.4) * u;
                            if let Ok(arc_geo) = f.CreatePathGeometry() {
                                if let Ok(sink) = arc_geo.Open() {
                                    let ox = bx + 6.4 * u;
                                    sink.BeginFigure(
                                        Vector2 { X: ox + wr * 0.55, Y: scy - wr * 0.72 },
                                        D2D1_FIGURE_BEGIN_HOLLOW,
                                    );
                                    sink.AddArc(&D2D1_ARC_SEGMENT {
                                        point: Vector2 { X: ox + wr * 0.55, Y: scy + wr * 0.72 },
                                        size: D2D_SIZE_F { width: wr, height: wr },
                                        rotationAngle: 0.0,
                                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                                        arcSize: D2D1_ARC_SIZE_SMALL,
                                    });
                                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                    let _ = sink.Close();
                                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.88));
                                    rt.DrawGeometry(&arc_geo, br, 1.25 * u, None);
                                }
                            }
                        }
                    }
                }
            }
            CleanTopBarItem::Wifi => {
                // Authentic macOS 3-arc Wi-Fi fan icon (or crisp wired icon when Ethernet)
                if info.net_connected && !info.net_wifi {
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: scx - 5.5 * u, top: scy - 4.2 * u, right: scx + 5.5 * u, bottom: scy + 2.6 * u },
                            radiusX: 1.4 * u,
                            radiusY: 1.4 * u,
                        },
                        br,
                        1.25 * u,
                        None,
                    );
                    rt.DrawLine(Vector2 { X: scx - 2.6 * u, Y: scy + 4.4 * u }, Vector2 { X: scx + 2.6 * u, Y: scy + 4.4 * u }, br, 1.3 * u, None);
                } else {
                    let dot_y = scy + 4.0 * u;
                    let active_arcs = if !info.net_connected {
                        0usize
                    } else if info.net_strength >= 70 {
                        3
                    } else if info.net_strength >= 35 {
                        2
                    } else {
                        1
                    };
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, if info.net_connected { 0.96 } else { 0.40 }));
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: scx, Y: dot_y }, radiusX: 1.35 * u, radiusY: 1.35 * u },
                        br,
                    );
                    if let Some(f) = d2d {
                        for (ai, rad_w) in [3.8f32, 6.4, 9.0].into_iter().enumerate() {
                            let rw = rad_w * u;
                            let a = if ai < active_arcs { 0.94 } else { 0.28 };
                            if let Ok(ag) = f.CreatePathGeometry() {
                                if let Ok(sink) = ag.Open() {
                                    sink.BeginFigure(
                                        Vector2 { X: scx - rw * 0.72, Y: dot_y - rw * 0.68 },
                                        D2D1_FIGURE_BEGIN_HOLLOW,
                                    );
                                    sink.AddArc(&D2D1_ARC_SEGMENT {
                                        point: Vector2 { X: scx + rw * 0.72, Y: dot_y - rw * 0.68 },
                                        size: D2D_SIZE_F { width: rw, height: rw },
                                        rotationAngle: 0.0,
                                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                                        arcSize: D2D1_ARC_SIZE_SMALL,
                                    });
                                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                    let _ = sink.Close();
                                    br.SetColor(&rgba(ink.0, ink.1, ink.2, a));
                                    rt.DrawGeometry(&ag, br, 1.3 * u, None);
                                }
                            }
                        }
                    }
                    if !info.net_connected {
                        br.SetColor(&rgba(245, 92, 96, 0.94));
                        rt.DrawLine(
                            Vector2 { X: scx - 5.5 * u, Y: scy - 4.5 * u },
                            Vector2 { X: scx + 5.5 * u, Y: scy + 4.5 * u },
                            br,
                            1.35 * u,
                            None,
                        );
                    }
                }
            }
            CleanTopBarItem::Battery => {
                // Crisp MacBook percentage + rounded capsule battery with terminal nub & charge fill
                let pct = info.bat_pct.unwrap_or(100).min(100);
                let txt_r = D2D_RECT_F {
                    left: r.left + 2.0 * u,
                    top: r.top,
                    right: r.right - 25.0 * u,
                    bottom: r.bottom,
                };
                if text_shadow {
                    br.SetColor(&rgba(0, 0, 0, 0.30));
                    let sr = D2D_RECT_F { left: txt_r.left, top: txt_r.top + 0.8 * u, right: txt_r.right, bottom: txt_r.bottom + 0.8 * u };
                    draw_d2d_text(rt, &slot.label, tf_reg, &sr, br);
                }
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.90));
                draw_d2d_text(rt, &slot.label, tf_reg, &txt_r, br);

                let bx0 = r.right - 23.0 * u;
                let bw = 18.0 * u;
                let bh = 9.6 * u;
                let by0 = scy - bh * 0.5;
                let bat_r = D2D_RECT_F { left: bx0, top: by0, right: bx0 + bw, bottom: by0 + bh };
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.64));
                rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: bat_r, radiusX: 2.6 * u, radiusY: 2.6 * u },
                    br,
                    1.05 * u,
                    None,
                );
                // Terminal nub
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: bat_r.right + 1.0 * u,
                            top: scy - 2.0 * u,
                            right: bat_r.right + 2.6 * u,
                            bottom: scy + 2.0 * u,
                        },
                        radiusX: 0.8 * u,
                        radiusY: 0.8 * u,
                    },
                    br,
                );
                // Inner fill level
                let fill_col = if info.bat_charging {
                    rgba(52, 212, 108, 0.96)
                } else if pct <= 20 {
                    rgba(246, 82, 82, 0.96)
                } else if info.bat_saver {
                    rgba(248, 192, 58, 0.96)
                } else {
                    rgba(ink.0, ink.1, ink.2, 0.92)
                };
                let fw = ((bw - 3.6 * u) * (pct as f32 / 100.0)).max(2.0 * u);
                br.SetColor(&fill_col);
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: bx0 + 1.8 * u,
                            top: by0 + 1.8 * u,
                            right: bx0 + 1.8 * u + fw,
                            bottom: by0 + bh - 1.8 * u,
                        },
                        radiusX: 1.3 * u,
                        radiusY: 1.3 * u,
                    },
                    br,
                );
            }
            CleanTopBarItem::Search => {
                // Crisp MacBook Spotlight magnifying glass
                let lr = 4.2 * u;
                let lx = scx - 1.2 * u;
                let ly = scy - 1.2 * u;
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: lx, Y: ly }, radiusX: lr, radiusY: lr },
                    br,
                    1.35 * u,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: lx + lr * 0.72, Y: ly + lr * 0.72 },
                    Vector2 { X: scx + 5.2 * u, Y: scy + 5.2 * u },
                    br,
                    1.5 * u,
                    None,
                );
            }
            CleanTopBarItem::ControlCenter => {
                // Signature macOS Control Center twin horizontal toggle-switch glyphs
                let tw = 11.4 * u;
                let th = 4.6 * u;
                let x0 = scx - tw * 0.5;
                // Upper switch (knob on left)
                let uy0 = scy - 5.2 * u;
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.86));
                rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: x0, top: uy0, right: x0 + tw, bottom: uy0 + th },
                        radiusX: th * 0.5,
                        radiusY: th * 0.5,
                    },
                    br,
                    1.05 * u,
                    None,
                );
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: x0 + th * 0.52, Y: uy0 + th * 0.5 }, radiusX: 1.55 * u, radiusY: 1.55 * u },
                    br,
                );
                // Lower switch (filled capsule, knob on right)
                let ly0 = scy + 0.6 * u;
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: x0, top: ly0, right: x0 + tw, bottom: ly0 + th },
                        radiusX: th * 0.5,
                        radiusY: th * 0.5,
                    },
                    br,
                );
                let knob_c = if is_light { rgba(255, 255, 255, 0.96) } else { rgba(18, 22, 30, 0.92) };
                br.SetColor(&knob_c);
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: x0 + tw - th * 0.52, Y: ly0 + th * 0.5 }, radiusX: 1.55 * u, radiusY: 1.55 * u },
                    br,
                );
            }
            CleanTopBarItem::Clock => {
                // One UI themes get their iconic compact gradient clock capsule right in the Top Bar!
                if matches!(theme, TaskbarTheme::OneUiLightChips | TaskbarTheme::OneUiDarkChips) {
                    let pr = D2D_RECT_F {
                        left: r.left + 2.0 * u,
                        top: r.top + 1.5 * u,
                        right: r.right - 2.0 * u,
                        bottom: r.bottom - 1.5 * u,
                    };
                    let prr = D2D1_ROUNDED_RECT {
                        rect: pr,
                        radiusX: (pr.bottom - pr.top) * 0.5,
                        radiusY: (pr.bottom - pr.top) * 0.5,
                    };
                    let (c0, c1) = if theme == TaskbarTheme::OneUiLightChips {
                        ((242u8, 62u8, 92u8), (168u8, 68u8, 255u8))
                    } else {
                        ((48u8, 112u8, 232u8), (96u8, 158u8, 252u8))
                    };
                    let stops = [
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(c0.0, c0.1, c0.2, 0.94) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(c1.0, c1.1, c1.2, 0.94) },
                    ];
                    if let Some(g) = create_grad(rt, Vector2 { X: pr.left, Y: pr.top }, Vector2 { X: pr.right, Y: pr.bottom }, &stops) {
                        rt.FillRoundedRectangle(&prr, &g);
                    }
                    br.SetColor(&rgba(255, 255, 255, 0.98));
                    draw_d2d_text(rt, &slot.label, tf_bold, &pr, br);
                } else {
                    if text_shadow {
                        br.SetColor(&rgba(0, 0, 0, 0.34));
                        let sr = D2D_RECT_F { left: r.left, top: r.top + 0.8 * u, right: r.right, bottom: r.bottom + 0.8 * u };
                        draw_d2d_text(rt, &slot.label, tf_bold, &sr, br);
                    }
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                    draw_d2d_text(rt, &slot.label, tf_bold, &r, br);
                }
            }
        }
    }
}

/// macOS-style Frosted Glass Sub-UI Popover anchored directly beneath the Clean & Minimal Top Menu Bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TopBarPopoverKind {
    ControlCenter,
    ClockCalendar,
    Volume,
    Wifi,
    Battery,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ControlCenterPage {
    #[default]
    Main,
    Wifi,
    Bluetooth,
    Project,
    Audio,
    Cast,
    Accessibility,
    Vpn,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TopBarPopoverHit {
    SubPageBack,
    ToggleWifi,
    WifiRow,
    WifiRefresh,
    WifiRowAction(usize),
    WifiPassConnect,
    WifiPassCancel,
    WifiPassReveal,
    ToggleBluetooth,
    BluetoothRow,
    BtRefresh,
    BtRowAction(usize),
    OpenBtSettings,
    ToggleHotspot,
    ToggleNightLight,
    ToggleAirplane,
    ToggleEnergySaver,
    ToggleNearby,
    ToggleCaptions,
    ToggleDnd,
    ToggleMicMute,
    OpenAccessibility,
    AccessibilityRow(u8),
    OpenAccessibilitySettings,
    OpenVpn,
    VpnRefresh,
    VpnRowAction(usize),
    OpenVpnSettings,
    OpenCast,
    CastScanSystem,
    OpenProject,
    ProjectMode(u8),
    OpenDisplaySettings,
    OpenAudioPage,
    AudioTabDevices,
    AudioTabMixer,
    AudioOutputRow(usize),
    AppMuteRow(usize),
    AppVolTrack(usize),
    BrightnessTrack,
    ToggleMute,
    VolumeTrack,
    VolumePreset(u8),
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    BatteryRow,
    OpenWindowsSettings,
    OpenSoundSettings,
    OpenWifiSettings,
    CalPrevMonth,
    CalNextMonth,
    CalToday,
    OpenNotifications,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct QuickSettingsVis {
    pub connectivity: bool,
    pub toggles: bool,
    pub actions: bool,
    pub media: bool,
    pub brightness: bool,
    pub volume: bool,
    pub battery: bool,
    pub audio_out: bool,
    pub settings_btn: bool,
}

impl Default for QuickSettingsVis {
    fn default() -> Self {
        Self {
            connectivity: true,
            toggles: true,
            actions: true,
            media: true,
            brightness: true,
            volume: true,
            battery: true,
            audio_out: true,
            settings_btn: true,
        }
    }
}

impl QuickSettingsVis {
    pub fn from_cfg(cfg: &AppConfig) -> Self {
        Self {
            connectivity: cfg.qs_show_connectivity,
            toggles: cfg.qs_show_toggles,
            actions: cfg.qs_show_actions,
            media: cfg.qs_show_media,
            brightness: cfg.qs_show_brightness,
            volume: cfg.qs_show_volume,
            battery: cfg.qs_show_battery,
            audio_out: cfg.qs_show_audio_out,
            settings_btn: cfg.qs_show_settings_btn,
        }
    }
}

struct CcMainGeom {
    conn_card: Option<D2D_RECT_F>,
    toggle_rects: Option<[D2D_RECT_F; 4]>,
    actions_y: Option<f32>,
    media_y: Option<f32>,
    bright_y: Option<f32>,
    sound_y: Option<f32>,
    bat_card: Option<D2D_RECT_F>,
    aud_card: Option<D2D_RECT_F>,
    settings_card: Option<D2D_RECT_F>,
    settings_full_pill: bool,
    empty_fallback: Option<(D2D_RECT_F, D2D_RECT_F)>,
}

fn cc_main_canvas_height_dip(vis: QuickSettingsVis) -> f32 {
    let mut h = 12.0f32;
    let mut rows = 0usize;
    let mut add = |rh: f32| {
        if rows > 0 {
            h += 9.0;
        }
        h += rh;
        rows += 1;
    };
    if vis.connectivity {
        add(120.0);
    } else if vis.toggles {
        add(62.0);
    }
    if vis.actions {
        add(70.0);
    }
    if vis.media {
        add(64.0);
    }
    if vis.brightness {
        add(56.0);
    }
    if vis.volume {
        add(56.0);
    }
    if vis.battery || vis.audio_out || vis.settings_btn {
        add(44.0);
    }
    drop(add);
    if rows == 0 {
        h += 92.0;
    }
    h + 12.0 + 20.0
}

fn compute_cc_main_geom(panel_r: D2D_RECT_F, vis: QuickSettingsVis, u: f32) -> CcMainGeom {
    let ix = panel_r.left + 12.0 * u;
    let ir = panel_r.right - 12.0 * u;
    let iw = ir - ix;
    let gap = 9.0 * u;
    let mut cur_y = panel_r.top + 12.0 * u;
    let mut has_prev = false;
    let mut next_y = |rh: f32| -> f32 {
        if has_prev {
            cur_y += gap;
        }
        let y0 = cur_y;
        cur_y += rh;
        has_prev = true;
        y0
    };

    let mut conn_card = None;
    let mut toggle_rects = None;
    if vis.connectivity && vis.toggles {
        let y0 = next_y(120.0 * u);
        let half = (iw - gap) * 0.5;
        conn_card = Some(D2D_RECT_F { left: ix, top: y0, right: ix + half, bottom: y0 + 120.0 * u });
        let rx0 = ix + half + gap;
        let tile_gap = 7.0 * u;
        let tile_w = (ir - rx0 - tile_gap) * 0.5;
        let tile_h = (120.0 * u - tile_gap) * 0.5;
        toggle_rects = Some([
            D2D_RECT_F { left: rx0, top: y0, right: rx0 + tile_w, bottom: y0 + tile_h },
            D2D_RECT_F { left: rx0 + tile_w + tile_gap, top: y0, right: ir, bottom: y0 + tile_h },
            D2D_RECT_F { left: rx0, top: y0 + tile_h + tile_gap, right: rx0 + tile_w, bottom: y0 + 120.0 * u },
            D2D_RECT_F { left: rx0 + tile_w + tile_gap, top: y0 + tile_h + tile_gap, right: ir, bottom: y0 + 120.0 * u },
        ]);
    } else if vis.connectivity {
        let y0 = next_y(120.0 * u);
        conn_card = Some(D2D_RECT_F { left: ix, top: y0, right: ir, bottom: y0 + 120.0 * u });
    } else if vis.toggles {
        let y0 = next_y(62.0 * u);
        let tile_gap = 7.0 * u;
        let tile_w = (iw - tile_gap * 3.0) * 0.25;
        toggle_rects = Some([
            D2D_RECT_F { left: ix, top: y0, right: ix + tile_w, bottom: y0 + 62.0 * u },
            D2D_RECT_F { left: ix + tile_w + tile_gap, top: y0, right: ix + tile_w * 2.0 + tile_gap, bottom: y0 + 62.0 * u },
            D2D_RECT_F { left: ix + (tile_w + tile_gap) * 2.0, top: y0, right: ix + tile_w * 3.0 + tile_gap * 2.0, bottom: y0 + 62.0 * u },
            D2D_RECT_F { left: ix + (tile_w + tile_gap) * 3.0, top: y0, right: ir, bottom: y0 + 62.0 * u },
        ]);
    }

    let actions_y = if vis.actions { Some(next_y(70.0 * u)) } else { None };
    let media_y = if vis.media { Some(next_y(64.0 * u)) } else { None };
    let bright_y = if vis.brightness { Some(next_y(56.0 * u)) } else { None };
    let sound_y = if vis.volume { Some(next_y(56.0 * u)) } else { None };

    let mut bat_card = None;
    let mut aud_card = None;
    let mut settings_card = None;
    let mut settings_full_pill = false;
    if vis.battery || vis.audio_out || vis.settings_btn {
        let by0 = next_y(44.0 * u);
        let bh = (panel_r.bottom - 12.0 * u - by0).max(42.0 * u);
        let fgap = 7.0 * u;
        let gear_w = 44.0 * u;
        match (vis.battery, vis.audio_out, vis.settings_btn) {
            (true, true, true) => {
                let set_l = ir - gear_w;
                let rem_r = set_l - fgap;
                let rem_w = (rem_r - ix - fgap).max(40.0 * u);
                let bat_w = rem_w * 0.47;
                bat_card = Some(D2D_RECT_F { left: ix, top: by0, right: ix + bat_w, bottom: by0 + bh });
                aud_card = Some(D2D_RECT_F { left: ix + bat_w + fgap, top: by0, right: rem_r, bottom: by0 + bh });
                settings_card = Some(D2D_RECT_F { left: set_l, top: by0, right: ir, bottom: by0 + bh });
            }
            (true, false, true) => {
                let set_l = ir - gear_w;
                bat_card = Some(D2D_RECT_F { left: ix, top: by0, right: set_l - fgap, bottom: by0 + bh });
                settings_card = Some(D2D_RECT_F { left: set_l, top: by0, right: ir, bottom: by0 + bh });
            }
            (false, true, true) => {
                let set_l = ir - gear_w;
                aud_card = Some(D2D_RECT_F { left: ix, top: by0, right: set_l - fgap, bottom: by0 + bh });
                settings_card = Some(D2D_RECT_F { left: set_l, top: by0, right: ir, bottom: by0 + bh });
            }
            (true, true, false) => {
                let split_x = ix + iw * 0.52;
                bat_card = Some(D2D_RECT_F { left: ix, top: by0, right: split_x - 4.0 * u, bottom: by0 + bh });
                aud_card = Some(D2D_RECT_F { left: split_x + 4.0 * u, top: by0, right: ir, bottom: by0 + bh });
            }
            (true, false, false) => {
                bat_card = Some(D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by0 + bh });
            }
            (false, true, false) => {
                aud_card = Some(D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by0 + bh });
            }
            (false, false, true) => {
                settings_card = Some(D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by0 + bh });
                settings_full_pill = true;
            }
            (false, false, false) => {}
        }
    }

    drop(next_y);
    let empty_fallback = if !has_prev {
        let y0 = cur_y;
        let card = D2D_RECT_F { left: ix, top: y0, right: ir, bottom: y0 + 92.0 * u };
        let btn = D2D_RECT_F { left: ix + 10.0 * u, top: y0 + 46.0 * u, right: ir - 10.0 * u, bottom: y0 + 82.0 * u };
        Some((card, btn))
    } else {
        None
    };

    CcMainGeom {
        conn_card,
        toggle_rects,
        actions_y,
        media_y,
        bright_y,
        sound_y,
        bat_card,
        aud_card,
        settings_card,
        settings_full_pill,
        empty_fallback,
    }
}

pub struct TopBarPopoverInfo<'a> {
    pub kind: TopBarPopoverKind,
    pub cc_page: ControlCenterPage,
    pub qs_vis: QuickSettingsVis,
    pub cc_scroll: usize,
    pub wifi_on: bool,
    pub wifi_name: &'a str,
    pub wifi_signal: u8,
    pub wifi_networks: &'a [crate::system_media::WifiNetworkItem],
    pub wifi_status_msg: &'a str,
    pub wifi_pass_ssid: Option<&'a str>,
    pub wifi_pass_buf: &'a str,
    pub wifi_pass_reveal: bool,
    pub bt_on: bool,
    pub bt_sub: &'a str,
    pub bt_devices: &'a [crate::system_media::BtDeviceItem],
    pub bt_status_msg: &'a str,
    pub project_topology: crate::system_media::ProjectTopology,
    pub audio_outputs: &'a [crate::system_media::AudioOutputDevice],
    pub hot_on: bool,
    pub air_on: bool,
    pub night_on: bool,
    pub near_on: bool,
    pub cap_on: bool,
    pub dnd_on: bool,
    pub mic_muted: bool,
    pub mic_name: &'a str,
    pub acc_on: bool,
    pub acc_state: crate::system_media::AccessibilityState,
    pub vpn_profiles: &'a [crate::system_media::VpnProfileItem],
    pub app_sessions: &'a [crate::system_media::PerAppAudioSession],
    pub audio_mixer_tab: bool,
    pub bright_pct: u8,
    pub vol_pct: u8,
    pub vol_muted: bool,
    pub bat_pct: Option<u8>,
    pub bat_charging: bool,
    pub bat_saver: bool,
    pub media_title: &'a str,
    pub media_artist: &'a str,
    pub media_playing: bool,
    pub time_big: &'a str,
    pub date_full: &'a str,
    pub view_month_title: &'a str,
    pub year: i32,
    pub month: u32,
    pub today: u32,
    pub is_current_month: bool,
    pub hovered: Option<TopBarPopoverHit>,
}

#[derive(Clone, Debug)]
pub struct TopBarPopoverLayout {
    pub panel_r: D2D_RECT_F,
    pub hits: Vec<(TopBarPopoverHit, D2D_RECT_F)>,
    pub vol_track_r: D2D_RECT_F,
    pub bright_track_r: D2D_RECT_F,
    pub app_vol_tracks: Vec<(usize, D2D_RECT_F)>,
}

/// Returns `(canvas_w_dip, canvas_h_dip, pad_dip)` for a macOS Top Bar / Dock Sub-UI Popover.
#[cfg(test)]
pub fn top_bar_popover_dims(kind: TopBarPopoverKind) -> (f32, f32, f32) {
    top_bar_popover_dims_cfg(kind, ControlCenterPage::Main, QuickSettingsVis::default())
}

/// Returns `(canvas_w_dip, canvas_h_dip, pad_dip)` dynamically sized to active Quick Settings sections.
pub fn top_bar_popover_dims_cfg(
    kind: TopBarPopoverKind,
    cc_page: ControlCenterPage,
    qs_vis: QuickSettingsVis,
) -> (f32, f32, f32) {
    match kind {
        TopBarPopoverKind::ControlCenter => match cc_page {
            ControlCenterPage::Main => (400.0, cc_main_canvas_height_dip(qs_vis), 10.0),
            _ => (400.0, 464.0, 10.0),
        },
        TopBarPopoverKind::ClockCalendar => (308.0, 340.0, 10.0),
        TopBarPopoverKind::Volume => (300.0, 206.0, 10.0),
        TopBarPopoverKind::Wifi => (300.0, 212.0, 10.0),
        TopBarPopoverKind::Battery => (300.0, 198.0, 10.0),
    }
}

pub fn layout_top_bar_popover(kind: TopBarPopoverKind, u: f32) -> TopBarPopoverLayout {
    layout_top_bar_popover_page(kind, ControlCenterPage::Main, false, true, 0, u)
}

pub fn layout_top_bar_popover_page(
    kind: TopBarPopoverKind,
    cc_page: ControlCenterPage,
    has_wifi_pass: bool,
    radio_on: bool,
    visible_items: usize,
    u: f32,
) -> TopBarPopoverLayout {
    layout_top_bar_popover_page_cfg(
        kind,
        cc_page,
        QuickSettingsVis::default(),
        has_wifi_pass,
        radio_on,
        visible_items,
        u,
    )
}

pub fn layout_top_bar_popover_page_cfg(
    kind: TopBarPopoverKind,
    cc_page: ControlCenterPage,
    qs_vis: QuickSettingsVis,
    has_wifi_pass: bool,
    radio_on: bool,
    visible_items: usize,
    u: f32,
) -> TopBarPopoverLayout {
    layout_top_bar_popover_page_ex(
        kind,
        cc_page,
        qs_vis,
        has_wifi_pass,
        radio_on,
        false,
        visible_items,
        u,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn layout_top_bar_popover_page_ex(
    kind: TopBarPopoverKind,
    cc_page: ControlCenterPage,
    qs_vis: QuickSettingsVis,
    has_wifi_pass: bool,
    radio_on: bool,
    audio_mixer_tab: bool,
    visible_items: usize,
    u: f32,
) -> TopBarPopoverLayout {
    let (cw, ch, pad) = top_bar_popover_dims_cfg(kind, cc_page, qs_vis);
    let panel_r = D2D_RECT_F {
        left: pad * u,
        top: pad * u,
        right: (cw - pad) * u,
        bottom: (ch - pad) * u,
    };
    let mut hits = Vec::with_capacity(28);
    let mut vol_track_r = D2D_RECT_F::default();
    let mut bright_track_r = D2D_RECT_F::default();
    let mut app_vol_tracks = Vec::new();
    let ix = panel_r.left + 12.0 * u;
    let ir = panel_r.right - 12.0 * u;
    let iw = ir - ix;

    match kind {
        TopBarPopoverKind::ControlCenter => match cc_page {
            ControlCenterPage::Main => {
                let geom = compute_cc_main_geom(panel_r, qs_vis, u);
                if let Some(lc) = geom.conn_card {
                    let y0 = lc.top;
                    let row_h = 40.0 * u;
                    let icon_split_x = lc.left + 36.0 * u;
                    hits.push((
                        TopBarPopoverHit::ToggleWifi,
                        D2D_RECT_F { left: lc.left + 4.0 * u, top: y0 + 2.0 * u, right: icon_split_x, bottom: y0 + row_h - 2.0 * u },
                    ));
                    hits.push((
                        TopBarPopoverHit::WifiRow,
                        D2D_RECT_F { left: icon_split_x, top: y0 + 2.0 * u, right: lc.right - 4.0 * u, bottom: y0 + row_h - 2.0 * u },
                    ));
                    hits.push((
                        TopBarPopoverHit::ToggleBluetooth,
                        D2D_RECT_F { left: lc.left + 4.0 * u, top: y0 + row_h + 2.0 * u, right: icon_split_x, bottom: y0 + row_h * 2.0 - 2.0 * u },
                    ));
                    hits.push((
                        TopBarPopoverHit::BluetoothRow,
                        D2D_RECT_F { left: icon_split_x, top: y0 + row_h + 2.0 * u, right: lc.right - 4.0 * u, bottom: y0 + row_h * 2.0 - 2.0 * u },
                    ));
                    hits.push((
                        TopBarPopoverHit::ToggleHotspot,
                        D2D_RECT_F { left: lc.left + 4.0 * u, top: y0 + row_h * 2.0 + 2.0 * u, right: lc.right - 4.0 * u, bottom: y0 + row_h * 3.0 - 2.0 * u },
                    ));
                }
                if let Some(tr) = geom.toggle_rects {
                    hits.push((TopBarPopoverHit::ToggleNightLight, tr[0]));
                    hits.push((TopBarPopoverHit::ToggleAirplane, tr[1]));
                    hits.push((TopBarPopoverHit::ToggleEnergySaver, tr[2]));
                    hits.push((TopBarPopoverHit::ToggleNearby, tr[3]));
                }
                if let Some(qy0) = geom.actions_y {
                    let qh = 32.0 * u;
                    let rgap = 6.0 * u;
                    let qy1 = qy0 + qh + rgap;
                    let pgap = 7.0 * u;
                    let pw = (iw - pgap * 2.0) / 3.0;
                    hits.push((
                        TopBarPopoverHit::ToggleCaptions,
                        D2D_RECT_F { left: ix, top: qy0, right: ix + pw, bottom: qy0 + qh },
                    ));
                    hits.push((
                        TopBarPopoverHit::OpenCast,
                        D2D_RECT_F { left: ix + pw + pgap, top: qy0, right: ix + pw * 2.0 + pgap, bottom: qy0 + qh },
                    ));
                    hits.push((
                        TopBarPopoverHit::OpenProject,
                        D2D_RECT_F { left: ix + (pw + pgap) * 2.0, top: qy0, right: ir, bottom: qy0 + qh },
                    ));
                    hits.push((
                        TopBarPopoverHit::ToggleDnd,
                        D2D_RECT_F { left: ix, top: qy1, right: ix + pw, bottom: qy1 + qh },
                    ));
                    hits.push((
                        TopBarPopoverHit::OpenAccessibility,
                        D2D_RECT_F { left: ix + pw + pgap, top: qy1, right: ix + pw * 2.0 + pgap, bottom: qy1 + qh },
                    ));
                    hits.push((
                        TopBarPopoverHit::OpenVpn,
                        D2D_RECT_F { left: ix + (pw + pgap) * 2.0, top: qy1, right: ir, bottom: qy1 + qh },
                    ));
                }
                if let Some(my0) = geom.media_y {
                    let mh = 64.0 * u;
                    let btn_sz = 28.0 * u;
                    let btn_y = my0 + (mh - btn_sz) * 0.5;
                    let next_r = D2D_RECT_F { left: ir - 10.0 * u - btn_sz, top: btn_y, right: ir - 10.0 * u, bottom: btn_y + btn_sz };
                    let play_r = D2D_RECT_F { left: next_r.left - 6.0 * u - btn_sz, top: btn_y, right: next_r.left - 6.0 * u, bottom: btn_y + btn_sz };
                    let prev_r = D2D_RECT_F { left: play_r.left - 6.0 * u - btn_sz, top: btn_y, right: play_r.left - 6.0 * u, bottom: btn_y + btn_sz };
                    hits.push((TopBarPopoverHit::MediaPrev, prev_r));
                    hits.push((TopBarPopoverHit::MediaPlayPause, play_r));
                    hits.push((TopBarPopoverHit::MediaNext, next_r));
                }
                if let Some(dy0) = geom.bright_y {
                    bright_track_r = D2D_RECT_F {
                        left: ix + 40.0 * u,
                        top: dy0 + 26.0 * u,
                        right: ir - 12.0 * u,
                        bottom: dy0 + 46.0 * u,
                    };
                    hits.push((TopBarPopoverHit::BrightnessTrack, bright_track_r));
                }
                if let Some(sy0) = geom.sound_y {
                    let mute_r = D2D_RECT_F {
                        left: ix + 8.0 * u,
                        top: sy0 + 23.0 * u,
                        right: ix + 34.0 * u,
                        bottom: sy0 + 49.0 * u,
                    };
                    vol_track_r = D2D_RECT_F {
                        left: ix + 40.0 * u,
                        top: sy0 + 26.0 * u,
                        right: ir - 12.0 * u,
                        bottom: sy0 + 46.0 * u,
                    };
                    hits.push((TopBarPopoverHit::ToggleMute, mute_r));
                    hits.push((TopBarPopoverHit::VolumeTrack, vol_track_r));
                }
                if let Some(bat_r) = geom.bat_card {
                    hits.push((TopBarPopoverHit::BatteryRow, bat_r));
                }
                if let Some(aud_r) = geom.aud_card {
                    hits.push((TopBarPopoverHit::OpenAudioPage, aud_r));
                }
                if let Some(set_r) = geom.settings_card {
                    hits.push((TopBarPopoverHit::OpenWindowsSettings, set_r));
                }
                if let Some((_, btn_r)) = geom.empty_fallback {
                    hits.push((TopBarPopoverHit::OpenWindowsSettings, btn_r));
                }
            }
            ControlCenterPage::Wifi => {
                let y0 = panel_r.top + 12.0 * u;
                hits.push((
                    TopBarPopoverHit::SubPageBack,
                    D2D_RECT_F { left: ix, top: y0, right: ix + 32.0 * u, bottom: y0 + 32.0 * u },
                ));
                hits.push((
                    TopBarPopoverHit::WifiRefresh,
                    D2D_RECT_F { left: ir - 92.0 * u, top: y0 + 2.0 * u, right: ir - 64.0 * u, bottom: y0 + 30.0 * u },
                ));
                hits.push((
                    TopBarPopoverHit::ToggleWifi,
                    D2D_RECT_F { left: ir - 54.0 * u, top: y0 + 4.0 * u, right: ir, bottom: y0 + 28.0 * u },
                ));
                let foot_y0 = panel_r.bottom - 46.0 * u;
                let foot_y1 = panel_r.bottom - 12.0 * u;
                hits.push((
                    TopBarPopoverHit::OpenWifiSettings,
                    D2D_RECT_F { left: ix, top: foot_y0, right: ir, bottom: foot_y1 },
                ));
                if !radio_on {
                    hits.push((
                        TopBarPopoverHit::ToggleWifi,
                        D2D_RECT_F { left: ix + 84.0 * u, top: panel_r.top + 226.0 * u, right: ir - 84.0 * u, bottom: panel_r.top + 260.0 * u },
                    ));
                } else {
                    let mut list_y = y0 + 44.0 * u;
                    let max_rows = if has_wifi_pass {
                        let py0 = list_y;
                        let rev_r = D2D_RECT_F {
                            left: ir - 56.0 * u,
                            top: py0 + 34.0 * u,
                            right: ir - 10.0 * u,
                            bottom: py0 + 64.0 * u,
                        };
                        let bw = (iw - 28.0 * u) * 0.5;
                        hits.push((TopBarPopoverHit::WifiPassReveal, rev_r));
                        hits.push((
                            TopBarPopoverHit::WifiPassCancel,
                            D2D_RECT_F { left: ix + 10.0 * u, top: py0 + 74.0 * u, right: ix + 10.0 * u + bw, bottom: py0 + 104.0 * u },
                        ));
                        hits.push((
                            TopBarPopoverHit::WifiPassConnect,
                            D2D_RECT_F { left: ir - 10.0 * u - bw, top: py0 + 74.0 * u, right: ir - 10.0 * u, bottom: py0 + 104.0 * u },
                        ));
                        list_y = py0 + 122.0 * u;
                        4usize
                    } else {
                        6usize
                    };
                    let row_h = 49.0 * u;
                    let row_gap = 5.0 * u;
                    let cnt = visible_items.min(max_rows);
                    for i in 0..cnt {
                        let ry = list_y + (i as f32) * (row_h + row_gap);
                        if ry + row_h <= foot_y0 - 4.0 * u {
                            hits.push((
                                TopBarPopoverHit::WifiRowAction(i),
                                D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h },
                            ));
                        }
                    }
                }
            }
            ControlCenterPage::Bluetooth => {
                let y0 = panel_r.top + 12.0 * u;
                hits.push((
                    TopBarPopoverHit::SubPageBack,
                    D2D_RECT_F { left: ix, top: y0, right: ix + 32.0 * u, bottom: y0 + 32.0 * u },
                ));
                hits.push((
                    TopBarPopoverHit::BtRefresh,
                    D2D_RECT_F { left: ir - 92.0 * u, top: y0 + 2.0 * u, right: ir - 64.0 * u, bottom: y0 + 30.0 * u },
                ));
                hits.push((
                    TopBarPopoverHit::ToggleBluetooth,
                    D2D_RECT_F { left: ir - 54.0 * u, top: y0 + 4.0 * u, right: ir, bottom: y0 + 28.0 * u },
                ));
                let foot_y0 = panel_r.bottom - 46.0 * u;
                let foot_y1 = panel_r.bottom - 12.0 * u;
                hits.push((
                    TopBarPopoverHit::OpenBtSettings,
                    D2D_RECT_F { left: ix, top: foot_y0, right: ir, bottom: foot_y1 },
                ));
                if !radio_on {
                    hits.push((
                        TopBarPopoverHit::ToggleBluetooth,
                        D2D_RECT_F { left: ix + 74.0 * u, top: panel_r.top + 226.0 * u, right: ir - 74.0 * u, bottom: panel_r.top + 260.0 * u },
                    ));
                } else {
                    let list_y = y0 + 44.0 * u;
                    let row_h = 49.0 * u;
                    let row_gap = 5.0 * u;
                    let cnt = visible_items.min(6);
                    for i in 0..cnt {
                        let ry = list_y + (i as f32) * (row_h + row_gap);
                        if ry + row_h <= foot_y0 - 4.0 * u {
                            hits.push((
                                TopBarPopoverHit::BtRowAction(i),
                                D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h },
                            ));
                        }
                    }
                }
            }
            ControlCenterPage::Project => {
                let y0 = panel_r.top + 12.0 * u;
                hits.push((
                    TopBarPopoverHit::SubPageBack,
                    D2D_RECT_F { left: ix, top: y0, right: ix + 32.0 * u, bottom: y0 + 32.0 * u },
                ));
                let list_y = y0 + 46.0 * u;
                let card_h = 74.0 * u;
                let cgap = 8.0 * u;
                for i in 0..4u8 {
                    let cy = list_y + (i as f32) * (card_h + cgap);
                    hits.push((
                        TopBarPopoverHit::ProjectMode(i),
                        D2D_RECT_F { left: ix, top: cy, right: ir, bottom: cy + card_h },
                    ));
                }
                let foot_y0 = panel_r.bottom - 46.0 * u;
                let foot_y1 = panel_r.bottom - 12.0 * u;
                hits.push((
                    TopBarPopoverHit::OpenDisplaySettings,
                    D2D_RECT_F { left: ix, top: foot_y0, right: ir, bottom: foot_y1 },
                ));
            }
            ControlCenterPage::Audio => {
                let y0 = panel_r.top + 12.0 * u;
                hits.push((
                    TopBarPopoverHit::SubPageBack,
                    D2D_RECT_F { left: ix, top: y0, right: ix + 32.0 * u, bottom: y0 + 32.0 * u },
                ));
                let seg_w = 74.0 * u;
                let seg_r = D2D_RECT_F {
                    left: ir - seg_w * 2.0 - 4.0 * u,
                    top: y0 + 2.0 * u,
                    right: ir,
                    bottom: y0 + 30.0 * u,
                };
                hits.push((
                    TopBarPopoverHit::AudioTabDevices,
                    D2D_RECT_F { left: seg_r.left, top: seg_r.top, right: seg_r.left + seg_w + 2.0 * u, bottom: seg_r.bottom },
                ));
                hits.push((
                    TopBarPopoverHit::AudioTabMixer,
                    D2D_RECT_F { left: seg_r.left + seg_w + 2.0 * u, top: seg_r.top, right: seg_r.right, bottom: seg_r.bottom },
                ));
                let list_y = y0 + 44.0 * u;
                if audio_mixer_tab {
                    // Dedicated Microphone Input mute card at top of Mixer
                    let mic_card_h = 46.0 * u;
                    hits.push((
                        TopBarPopoverHit::ToggleMicMute,
                        D2D_RECT_F { left: ix, top: list_y, right: ir, bottom: list_y + mic_card_h },
                    ));
                    let apps_y = list_y + mic_card_h + 7.0 * u;
                    let row_h = 56.0 * u;
                    let row_gap = 6.0 * u;
                    let cnt = visible_items.min(3);
                    for i in 0..cnt {
                        let ry = apps_y + (i as f32) * (row_h + row_gap);
                        let mute_r = D2D_RECT_F {
                            left: ix + 8.0 * u,
                            top: ry + 26.0 * u,
                            right: ix + 32.0 * u,
                            bottom: ry + 50.0 * u,
                        };
                        let tr_r = D2D_RECT_F {
                            left: ix + 38.0 * u,
                            top: ry + 29.0 * u,
                            right: ir - 12.0 * u,
                            bottom: ry + 47.0 * u,
                        };
                        hits.push((TopBarPopoverHit::AppMuteRow(i), mute_r));
                        hits.push((TopBarPopoverHit::AppVolTrack(i), tr_r));
                        app_vol_tracks.push((i, tr_r));
                    }
                } else {
                    let row_h = 47.0 * u;
                    let row_gap = 5.0 * u;
                    let cnt = visible_items.min(5);
                    for i in 0..cnt {
                        let ry = list_y + (i as f32) * (row_h + row_gap);
                        hits.push((
                            TopBarPopoverHit::AudioOutputRow(i),
                            D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h },
                        ));
                    }
                }
                let foot_y0 = panel_r.bottom - 46.0 * u;
                let foot_y1 = panel_r.bottom - 12.0 * u;
                let sy0 = foot_y0 - 64.0 * u;
                let mute_r = D2D_RECT_F {
                    left: ix + 8.0 * u,
                    top: sy0 + 23.0 * u,
                    right: ix + 34.0 * u,
                    bottom: sy0 + 49.0 * u,
                };
                vol_track_r = D2D_RECT_F {
                    left: ix + 40.0 * u,
                    top: sy0 + 26.0 * u,
                    right: ir - 12.0 * u,
                    bottom: sy0 + 46.0 * u,
                };
                hits.push((TopBarPopoverHit::ToggleMute, mute_r));
                hits.push((TopBarPopoverHit::VolumeTrack, vol_track_r));
                hits.push((
                    TopBarPopoverHit::OpenSoundSettings,
                    D2D_RECT_F { left: ix, top: foot_y0, right: ir, bottom: foot_y1 },
                ));
            }
            ControlCenterPage::Cast => {
                let y0 = panel_r.top + 12.0 * u;
                hits.push((
                    TopBarPopoverHit::SubPageBack,
                    D2D_RECT_F { left: ix, top: y0, right: ix + 32.0 * u, bottom: y0 + 32.0 * u },
                ));
                hits.push((
                    TopBarPopoverHit::BtRefresh,
                    D2D_RECT_F { left: ir - 30.0 * u, top: y0 + 2.0 * u, right: ir, bottom: y0 + 30.0 * u },
                ));
                let list_y = y0 + 46.0 * u;
                let row_h = 49.0 * u;
                let row_gap = 6.0 * u;
                let cnt = visible_items.min(4);
                for i in 0..cnt {
                    let ry = list_y + (i as f32) * (row_h + row_gap);
                    hits.push((
                        TopBarPopoverHit::BtRowAction(i),
                        D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h },
                    ));
                }
                let foot_y0 = panel_r.bottom - 46.0 * u;
                let foot_y1 = panel_r.bottom - 12.0 * u;
                let proj_y0 = foot_y0 - 56.0 * u;
                hits.push((
                    TopBarPopoverHit::OpenProject,
                    D2D_RECT_F { left: ix, top: proj_y0, right: ir, bottom: proj_y0 + 48.0 * u },
                ));
                hits.push((
                    TopBarPopoverHit::CastScanSystem,
                    D2D_RECT_F { left: ix, top: foot_y0, right: ir, bottom: foot_y1 },
                ));
            }
            ControlCenterPage::Accessibility => {
                let y0 = panel_r.top + 12.0 * u;
                hits.push((
                    TopBarPopoverHit::SubPageBack,
                    D2D_RECT_F { left: ix, top: y0, right: ix + 32.0 * u, bottom: y0 + 32.0 * u },
                ));
                let list_y = y0 + 44.0 * u;
                let row_h = 47.0 * u;
                let row_gap = 6.0 * u;
                for i in 0..6u8 {
                    let ry = list_y + (i as f32) * (row_h + row_gap);
                    hits.push((
                        TopBarPopoverHit::AccessibilityRow(i),
                        D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h },
                    ));
                }
                let foot_y0 = panel_r.bottom - 46.0 * u;
                let foot_y1 = panel_r.bottom - 12.0 * u;
                hits.push((
                    TopBarPopoverHit::OpenAccessibilitySettings,
                    D2D_RECT_F { left: ix, top: foot_y0, right: ir, bottom: foot_y1 },
                ));
            }
            ControlCenterPage::Vpn => {
                let y0 = panel_r.top + 12.0 * u;
                hits.push((
                    TopBarPopoverHit::SubPageBack,
                    D2D_RECT_F { left: ix, top: y0, right: ix + 32.0 * u, bottom: y0 + 32.0 * u },
                ));
                hits.push((
                    TopBarPopoverHit::VpnRefresh,
                    D2D_RECT_F { left: ir - 30.0 * u, top: y0 + 2.0 * u, right: ir, bottom: y0 + 30.0 * u },
                ));
                let foot_y0 = panel_r.bottom - 46.0 * u;
                let foot_y1 = panel_r.bottom - 12.0 * u;
                let list_y = y0 + 44.0 * u;
                let row_h = 49.0 * u;
                let row_gap = 5.0 * u;
                let cnt = visible_items.min(6);
                for i in 0..cnt {
                    let ry = list_y + (i as f32) * (row_h + row_gap);
                    if ry + row_h <= foot_y0 - 4.0 * u {
                        hits.push((
                            TopBarPopoverHit::VpnRowAction(i),
                            D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h },
                        ));
                    }
                }
                hits.push((
                    TopBarPopoverHit::OpenVpnSettings,
                    D2D_RECT_F { left: ix, top: foot_y0, right: ir, bottom: foot_y1 },
                ));
            }
        },
        TopBarPopoverKind::ClockCalendar => {
            let nav_y0 = panel_r.top + 66.0 * u;
            let nav_y1 = nav_y0 + 24.0 * u;
            hits.push((
                TopBarPopoverHit::CalPrevMonth,
                D2D_RECT_F { left: ix, top: nav_y0, right: ix + 28.0 * u, bottom: nav_y1 },
            ));
            hits.push((
                TopBarPopoverHit::CalToday,
                D2D_RECT_F { left: ix + 34.0 * u, top: nav_y0, right: ir - 34.0 * u, bottom: nav_y1 },
            ));
            hits.push((
                TopBarPopoverHit::CalNextMonth,
                D2D_RECT_F { left: ir - 28.0 * u, top: nav_y0, right: ir, bottom: nav_y1 },
            ));
            let by1 = panel_r.bottom - 12.0 * u;
            let by0 = by1 - 32.0 * u;
            hits.push((
                TopBarPopoverHit::OpenNotifications,
                D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by1 },
            ));
        }
        TopBarPopoverKind::Volume => {
            let sy0 = panel_r.top + 42.0 * u;
            let mute_r = D2D_RECT_F {
                left: ix + 6.0 * u,
                top: sy0 + 6.0 * u,
                right: ix + 32.0 * u,
                bottom: sy0 + 32.0 * u,
            };
            vol_track_r = D2D_RECT_F {
                left: ix + 38.0 * u,
                top: sy0 + 8.0 * u,
                right: ir - 8.0 * u,
                bottom: sy0 + 30.0 * u,
            };
            hits.push((TopBarPopoverHit::ToggleMute, mute_r));
            hits.push((TopBarPopoverHit::VolumeTrack, vol_track_r));
            let py0 = sy0 + 46.0 * u;
            let py1 = py0 + 28.0 * u;
            let presets = [0u8, 25, 50, 75, 100];
            let gap = 5.0 * u;
            let pw = (iw - gap * 4.0) / 5.0;
            for (i, &p) in presets.iter().enumerate() {
                let x0 = ix + (i as f32) * (pw + gap);
                hits.push((
                    TopBarPopoverHit::VolumePreset(p),
                    D2D_RECT_F { left: x0, top: py0, right: x0 + pw, bottom: py1 },
                ));
            }
            let by1 = panel_r.bottom - 12.0 * u;
            let by0 = by1 - 34.0 * u;
            hits.push((
                TopBarPopoverHit::OpenSoundSettings,
                D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by1 },
            ));
        }
        TopBarPopoverKind::Wifi => {
            let hy0 = panel_r.top + 12.0 * u;
            let st_r = D2D_RECT_F {
                left: ir - 92.0 * u,
                top: hy0 + 1.0 * u,
                right: ir,
                bottom: hy0 + 23.0 * u,
            };
            hits.push((TopBarPopoverHit::ToggleWifi, st_r));
            let cy0 = panel_r.top + 44.0 * u;
            let cy1 = cy0 + 62.0 * u;
            hits.push((
                TopBarPopoverHit::WifiRow,
                D2D_RECT_F { left: ix, top: cy0, right: ir, bottom: cy1 },
            ));
            let by0 = cy1 + 10.0 * u;
            let by1 = by0 + 32.0 * u;
            hits.push((
                TopBarPopoverHit::WifiRow,
                D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by1 },
            ));
            let sy0 = by1 + 8.0 * u;
            let sy1 = (panel_r.bottom - 10.0 * u).max(sy0 + 28.0 * u);
            hits.push((
                TopBarPopoverHit::OpenWifiSettings,
                D2D_RECT_F { left: ix, top: sy0, right: ir, bottom: sy1 },
            ));
        }
        TopBarPopoverKind::Battery => {
            let by1 = panel_r.bottom - 12.0 * u;
            let by0 = by1 - 36.0 * u;
            hits.push((
                TopBarPopoverHit::BatteryRow,
                D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by1 },
            ));
        }
    }

    TopBarPopoverLayout {
        panel_r,
        hits,
        vol_track_r,
        bright_track_r,
        app_vol_tracks,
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

/// Sakamoto's algorithm: returns `0 = Sun .. 6 = Sat` for `(year, month 1..12, day 1..31)`.
fn weekday_sakamoto(year: i32, month: u32, day: u32) -> u32 {
    let t = [0i32, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = year;
    let m = month.clamp(1, 12) as usize;
    if m < 3 {
        y -= 1;
    }
    ((y + y / 4 - y / 100 + y / 400 + t[m - 1] + day as i32).rem_euclid(7)) as u32
}

/// Renders macOS-style Liquid Glass Top Bar Sub-UI Popovers (Control Center + Music Bar, Calendar,
/// Sound, Wi-Fi, and Battery).
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_top_bar_popover(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    tf_bold: &IDWriteTextFormat,
    tf_reg: &IDWriteTextFormat,
    tf_left: &IDWriteTextFormat,
    layout: &TopBarPopoverLayout,
    info: &TopBarPopoverInfo<'_>,
    cfg: &AppConfig,
    u: f32,
) {
    let spec = dock_spec(cfg.tb_theme);
    let custom_bg = cfg
        .top_bar_custom_bg_rgb
        .or(cfg.w_tray.custom_bg_rgb)
        .or(cfg.w_shelf.custom_bg_rgb)
        .map(unpack_rgb);
    let is_transparent = is_dock_surface_transparent(cfg);
    let is_light = if let Some(c) = custom_bg {
        rgb_luma(c) > 0.54
    } else if is_transparent {
        true
    } else {
        spec.light_mode_paper
    };
    let pr = layout.panel_r;
    let rad = 16.0 * u;
    let live_hw = is_live_hw_blur_active();

    // 1. Soft elevation shadow + backdrop blur
    draw_macos_soft_shadow(rt, br, pr, rad, false, is_light, u);
    let has_blur = draw_backdrop_blurred_rrect(rt, d2d, pr, rad, 0.98, 0.95);

    // 2. Luminous Liquid Glass surface with subtle diagonal sheen
    let base_a = if custom_bg.is_some() {
        if live_hw { 0.84 } else { 0.94 }
    } else if is_light {
        if live_hw { 0.66 } else if has_blur { 0.78 } else { 0.94 }
    } else if live_hw {
        0.54
    } else if has_blur {
        0.68
    } else {
        0.92
    };
    let (gt, gb) = if let Some(c) = custom_bg {
        (shade_rgb(c, 14), shade_rgb(c, -14))
    } else if is_light {
        ((250u8, 252u8, 255u8), (234u8, 241u8, 251u8))
    } else {
        ((30u8, 36u8, 48u8), (18u8, 22u8, 32u8))
    };
    let prr = D2D1_ROUNDED_RECT { rect: pr, radiusX: rad, radiusY: rad };
    let cx = (pr.left + pr.right) * 0.5;
    if let Some(g) = create_grad(
        rt,
        Vector2 { X: pr.left, Y: pr.top },
        Vector2 { X: pr.right, Y: pr.bottom },
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(gt.0, gt.1, gt.2, base_a) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(gb.0, gb.1, gb.2, (base_a + 0.06).min(0.96)) },
        ],
    ) {
        rt.FillRoundedRectangle(&prr, &g);
    }
    // Top specular glass highlight
    let sheen_r = D2D_RECT_F {
        left: pr.left + 1.0 * u,
        top: pr.top + 1.0 * u,
        right: pr.right - 1.0 * u,
        bottom: pr.top + 48.0 * u,
    };
    if let Some(shg) = create_grad(
        rt,
        Vector2 { X: cx, Y: sheen_r.top },
        Vector2 { X: cx, Y: sheen_r.bottom },
        &[
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(255, 255, 255, if is_light { 0.42 } else { 0.11 }) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
        ],
    ) {
        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sheen_r, radiusX: rad, radiusY: rad * 0.8 }, &shg);
    }
    draw_fresnel_glass_rim(rt, br, pr, rad, false, is_light, 1.08, u);

    let (ink, ink_m) = if is_light {
        ((18u8, 22u8, 32u8), (74u8, 86u8, 104u8))
    } else {
        ((246u8, 250u8, 255u8), (176u8, 192u8, 214u8))
    };
    let card_bg = if is_light {
        rgba(255, 255, 255, 0.62)
    } else {
        rgba(255, 255, 255, 0.085)
    };
    let card_hov = if is_light {
        rgba(255, 255, 255, 0.84)
    } else {
        rgba(255, 255, 255, 0.16)
    };
    let card_rim = if is_light {
        rgba(0, 0, 0, 0.09)
    } else {
        rgba(255, 255, 255, 0.14)
    };
    let accent = if spec.dot_active.0 == 0 && spec.dot_active.1 == 0 && spec.dot_active.2 == 0 {
        (58u8, 146u8, 255u8)
    } else {
        spec.dot_active
    };
    let max_c = accent.0.max(accent.1).max(accent.2);
    let min_c = accent.0.min(accent.1).min(accent.2);
    let accent_lum = 0.299 * (accent.0 as f32) + 0.587 * (accent.1 as f32) + 0.114 * (accent.2 as f32);
    let pop_accent = if max_c.saturating_sub(min_c) < 36 || accent_lum > 192.0 {
        (46u8, 142u8, 255u8)
    } else {
        accent
    };

    let ix = pr.left + 12.0 * u;
    let ir = pr.right - 12.0 * u;
    let iw = ir - ix;

    let draw_glass_module = |rect: D2D_RECT_F, hovered: bool, radius: f32, hi_border: Option<D2D1_COLOR_F>| {
        let rr = D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius };
        br.SetColor(&if hovered { card_hov } else { card_bg });
        rt.FillRoundedRectangle(&rr, br);
        br.SetColor(&hi_border.unwrap_or(card_rim));
        rt.DrawRoundedRectangle(&rr, br, if hi_border.is_some() { 1.15 * u } else { 0.85 * u }, None);
    };

    let draw_sound_slider_inner = |mute_r: D2D_RECT_F, tr: D2D_RECT_F| {
        let mcx = (mute_r.left + mute_r.right) * 0.5;
        let mcy = (mute_r.top + mute_r.bottom) * 0.5;
        if info.hovered == Some(TopBarPopoverHit::ToggleMute) {
            br.SetColor(&card_hov);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: 12.5 * u, radiusY: 12.5 * u }, br);
        }
        br.SetColor(&if info.vol_muted { rgba(246, 94, 96, 0.96) } else { rgba(ink.0, ink.1, ink.2, 0.94) });
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: mcx - 5.5 * u, top: mcy - 2.6 * u, right: mcx - 1.5 * u, bottom: mcy + 2.6 * u },
                radiusX: 0.8 * u,
                radiusY: 0.8 * u,
            },
            br,
        );
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: mcx - 2.0 * u, top: mcy - 5.0 * u, right: mcx + 2.4 * u, bottom: mcy + 5.0 * u },
                radiusX: 1.2 * u,
                radiusY: 1.2 * u,
            },
            br,
        );
        if info.vol_muted {
            rt.DrawLine(Vector2 { X: mcx + 3.5 * u, Y: mcy - 3.0 * u }, Vector2 { X: mcx + 7.5 * u, Y: mcy + 3.0 * u }, br, 1.4 * u, None);
            rt.DrawLine(Vector2 { X: mcx + 7.5 * u, Y: mcy - 3.0 * u }, Vector2 { X: mcx + 3.5 * u, Y: mcy + 3.0 * u }, br, 1.4 * u, None);
        }
        let tr_h = tr.bottom - tr.top;
        let tr_rad = tr_h * 0.5;
        br.SetColor(&if is_light { rgba(0, 0, 0, 0.11) } else { rgba(255, 255, 255, 0.14) });
        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: tr, radiusX: tr_rad, radiusY: tr_rad }, br);
        let frac = if info.vol_muted { 0.0 } else { (info.vol_pct as f32 / 100.0).clamp(0.0, 1.0) };
        let fill_w = (tr_h + (tr.right - tr.left - tr_h) * frac).clamp(tr_h, tr.right - tr.left);
        let fr = D2D_RECT_F { left: tr.left, top: tr.top, right: tr.left + fill_w, bottom: tr.bottom };
        if let Some(vg) = create_grad(
            rt,
            Vector2 { X: fr.left, Y: fr.top },
            Vector2 { X: fr.right, Y: fr.top },
            &[
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.85) },
                D2D1_GRADIENT_STOP { position: 1.0, color: if is_light { rgba(255, 255, 255, 0.98) } else { rgba(244, 249, 255, 0.96) } },
            ],
        ) {
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: fr, radiusX: tr_rad, radiusY: tr_rad }, &vg);
        } else {
            br.SetColor(&rgba(246, 250, 255, 0.94));
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: fr, radiusX: tr_rad, radiusY: tr_rad }, br);
        }
        let knob_cx = fr.right - tr_rad;
        let knob_cy = (tr.top + tr.bottom) * 0.5;
        br.SetColor(&rgba(255, 255, 255, 0.98));
        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: knob_cx, Y: knob_cy }, radiusX: tr_rad - 1.5 * u, radiusY: tr_rad - 1.5 * u }, br);
        br.SetColor(&rgba(0, 0, 0, 0.16));
        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: knob_cx, Y: knob_cy }, radiusX: tr_rad - 1.5 * u, radiusY: tr_rad - 1.5 * u }, br, 0.9 * u, None);
    };

    match info.kind {
        TopBarPopoverKind::ControlCenter => {
            let draw_subpage_header = |title: &str, refresh_hit: Option<TopBarPopoverHit>, toggle_spec: Option<(TopBarPopoverHit, bool)>| {
                let y0 = pr.top + 12.0 * u;
                let back_r = D2D_RECT_F { left: ix, top: y0, right: ix + 32.0 * u, bottom: y0 + 32.0 * u };
                let back_hov = info.hovered == Some(TopBarPopoverHit::SubPageBack);
                let bcx = (back_r.left + back_r.right) * 0.5;
                let bcy = (back_r.top + back_r.bottom) * 0.5;
                br.SetColor(&if back_hov { card_hov } else { card_bg });
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 15.0 * u, radiusY: 15.0 * u }, br);
                br.SetColor(&card_rim);
                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 15.0 * u, radiusY: 15.0 * u }, br, 0.85 * u, None);
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
                rt.DrawLine(Vector2 { X: bcx - 4.5 * u, Y: bcy }, Vector2 { X: bcx + 5.0 * u, Y: bcy }, br, 1.55 * u, None);
                rt.DrawLine(Vector2 { X: bcx - 4.5 * u, Y: bcy }, Vector2 { X: bcx - 0.5 * u, Y: bcy - 4.0 * u }, br, 1.55 * u, None);
                rt.DrawLine(Vector2 { X: bcx - 4.5 * u, Y: bcy }, Vector2 { X: bcx - 0.5 * u, Y: bcy + 4.0 * u }, br, 1.55 * u, None);

                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                draw_d2d_text(rt, title, tf_left, &D2D_RECT_F { left: ix + 40.0 * u, top: y0, right: ir - 96.0 * u, bottom: y0 + 32.0 * u }, br);

                if let Some(rhit) = refresh_hit {
                    let rx0 = if toggle_spec.is_some() { ir - 92.0 * u } else { ir - 30.0 * u };
                    let rr_c = D2D_RECT_F { left: rx0, top: y0 + 2.0 * u, right: rx0 + 28.0 * u, bottom: y0 + 30.0 * u };
                    let rcx = (rr_c.left + rr_c.right) * 0.5;
                    let rcy = (rr_c.top + rr_c.bottom) * 0.5;
                    br.SetColor(&if info.hovered == Some(rhit) { card_hov } else { card_bg });
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rcx, Y: rcy }, radiusX: 13.5 * u, radiusY: 13.5 * u }, br);
                    br.SetColor(&card_rim);
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rcx, Y: rcy }, radiusX: 13.5 * u, radiusY: 13.5 * u }, br, 0.85 * u, None);
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                    if let Some(f) = d2d {
                        if let Ok(ag) = f.CreatePathGeometry() {
                            if let Ok(sink) = ag.Open() {
                                let rad_r = 5.2 * u;
                                sink.BeginFigure(Vector2 { X: rcx + rad_r, Y: rcy }, D2D1_FIGURE_BEGIN_HOLLOW);
                                sink.AddArc(&D2D1_ARC_SEGMENT {
                                    point: Vector2 { X: rcx + 0.8 * u, Y: rcy - rad_r },
                                    size: D2D_SIZE_F { width: rad_r, height: rad_r },
                                    rotationAngle: 0.0,
                                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                                    arcSize: D2D1_ARC_SIZE_LARGE,
                                });
                                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                let _ = sink.Close();
                                rt.DrawGeometry(&ag, br, 1.35 * u, None);
                            }
                        }
                    }
                    rt.DrawLine(Vector2 { X: rcx + 0.8 * u, Y: rcy - 5.2 * u }, Vector2 { X: rcx - 2.6 * u, Y: rcy - 5.2 * u }, br, 1.35 * u, None);
                    rt.DrawLine(Vector2 { X: rcx + 0.8 * u, Y: rcy - 5.2 * u }, Vector2 { X: rcx + 0.8 * u, Y: rcy - 2.0 * u }, br, 1.35 * u, None);
                }

                if let Some((thit, is_on)) = toggle_spec {
                    let sw_r = D2D_RECT_F { left: ir - 54.0 * u, top: y0 + 4.0 * u, right: ir, bottom: y0 + 28.0 * u };
                    let srad = 12.0 * u;
                    let hov = info.hovered == Some(thit);
                    br.SetColor(&if is_on {
                        rgba(pop_accent.0, pop_accent.1, pop_accent.2, if hov { 1.0 } else { 0.92 })
                    } else if is_light {
                        rgba(0, 0, 0, if hov { 0.22 } else { 0.16 })
                    } else {
                        rgba(255, 255, 255, if hov { 0.24 } else { 0.18 })
                    });
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sw_r, radiusX: srad, radiusY: srad }, br);
                    let kcx = if is_on { sw_r.right - 12.0 * u } else { sw_r.left + 12.0 * u };
                    let kcy = (sw_r.top + sw_r.bottom) * 0.5;
                    br.SetColor(&rgba(255, 255, 255, 0.98));
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: kcx, Y: kcy }, radiusX: 8.8 * u, radiusY: 8.8 * u }, br);
                }

                br.SetColor(&card_rim);
                rt.DrawLine(Vector2 { X: ix, Y: y0 + 38.0 * u }, Vector2 { X: ir, Y: y0 + 38.0 * u }, br, 0.8 * u, None);
            };

            let draw_subpage_footer = |hit_id: TopBarPopoverHit, label: &str| {
                let foot_r = D2D_RECT_F { left: ix, top: pr.bottom - 46.0 * u, right: ir, bottom: pr.bottom - 12.0 * u };
                draw_glass_module(foot_r, info.hovered == Some(hit_id), 10.0 * u, None);
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                draw_d2d_text(rt, label, tf_bold, &foot_r, br);
            };

            let draw_bt_kind_glyph = |kind: crate::system_media::BtDeviceKind, cx_g: f32, cy_g: f32, fg: D2D1_COLOR_F| {
                br.SetColor(&fg);
                match kind {
                    crate::system_media::BtDeviceKind::Audio => {
                        if let Some(f) = d2d {
                            if let Ok(ag) = f.CreatePathGeometry() {
                                if let Ok(sink) = ag.Open() {
                                    let r_h = 5.2 * u;
                                    sink.BeginFigure(Vector2 { X: cx_g - r_h, Y: cy_g + 0.5 * u }, D2D1_FIGURE_BEGIN_HOLLOW);
                                    sink.AddArc(&D2D1_ARC_SEGMENT {
                                        point: Vector2 { X: cx_g + r_h, Y: cy_g + 0.5 * u },
                                        size: D2D_SIZE_F { width: r_h, height: r_h },
                                        rotationAngle: 0.0,
                                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                                        arcSize: D2D1_ARC_SIZE_SMALL,
                                    });
                                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                    let _ = sink.Close();
                                    rt.DrawGeometry(&ag, br, 1.45 * u, None);
                                }
                            }
                        }
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx_g - 6.4 * u, top: cy_g - 0.5 * u, right: cx_g - 3.4 * u, bottom: cy_g + 5.2 * u }, radiusX: 1.4 * u, radiusY: 1.4 * u }, br);
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx_g + 3.4 * u, top: cy_g - 0.5 * u, right: cx_g + 6.4 * u, bottom: cy_g + 5.2 * u }, radiusX: 1.4 * u, radiusY: 1.4 * u }, br);
                    }
                    crate::system_media::BtDeviceKind::Mouse => {
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx_g - 4.0 * u, top: cy_g - 5.6 * u, right: cx_g + 4.0 * u, bottom: cy_g + 5.6 * u }, radiusX: 3.6 * u, radiusY: 3.6 * u }, br, 1.3 * u, None);
                        rt.DrawLine(Vector2 { X: cx_g, Y: cy_g - 3.6 * u }, Vector2 { X: cx_g, Y: cy_g - 0.8 * u }, br, 1.4 * u, None);
                    }
                    crate::system_media::BtDeviceKind::Keyboard => {
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx_g - 6.2 * u, top: cy_g - 4.2 * u, right: cx_g + 6.2 * u, bottom: cy_g + 4.2 * u }, radiusX: 1.6 * u, radiusY: 1.6 * u }, br, 1.25 * u, None);
                        rt.DrawLine(Vector2 { X: cx_g - 3.6 * u, Y: cy_g - 1.2 * u }, Vector2 { X: cx_g + 3.6 * u, Y: cy_g - 1.2 * u }, br, 1.2 * u, None);
                        rt.DrawLine(Vector2 { X: cx_g - 2.6 * u, Y: cy_g + 1.6 * u }, Vector2 { X: cx_g + 2.6 * u, Y: cy_g + 1.6 * u }, br, 1.2 * u, None);
                    }
                    crate::system_media::BtDeviceKind::Phone => {
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx_g - 3.6 * u, top: cy_g - 5.8 * u, right: cx_g + 3.6 * u, bottom: cy_g + 5.8 * u }, radiusX: 1.4 * u, radiusY: 1.4 * u }, br, 1.25 * u, None);
                        rt.DrawLine(Vector2 { X: cx_g - 1.2 * u, Y: cy_g + 3.6 * u }, Vector2 { X: cx_g + 1.2 * u, Y: cy_g + 3.6 * u }, br, 1.2 * u, None);
                    }
                    crate::system_media::BtDeviceKind::Gamepad => {
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx_g - 6.2 * u, top: cy_g - 3.8 * u, right: cx_g + 6.2 * u, bottom: cy_g + 3.8 * u }, radiusX: 3.2 * u, radiusY: 3.2 * u }, br, 1.25 * u, None);
                        rt.DrawLine(Vector2 { X: cx_g - 4.0 * u, Y: cy_g }, Vector2 { X: cx_g - 1.4 * u, Y: cy_g }, br, 1.2 * u, None);
                        rt.DrawLine(Vector2 { X: cx_g - 2.7 * u, Y: cy_g - 1.3 * u }, Vector2 { X: cx_g - 2.7 * u, Y: cy_g + 1.3 * u }, br, 1.2 * u, None);
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_g + 2.8 * u, Y: cy_g - 0.8 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u }, br);
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx_g + 1.4 * u, Y: cy_g + 1.0 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u }, br);
                    }
                    crate::system_media::BtDeviceKind::Other => {
                        rt.DrawLine(Vector2 { X: cx_g, Y: cy_g - 4.8 * u }, Vector2 { X: cx_g, Y: cy_g + 4.8 * u }, br, 1.35 * u, None);
                        rt.DrawLine(Vector2 { X: cx_g, Y: cy_g - 4.8 * u }, Vector2 { X: cx_g + 3.4 * u, Y: cy_g - 2.0 * u }, br, 1.25 * u, None);
                        rt.DrawLine(Vector2 { X: cx_g + 3.4 * u, Y: cy_g - 2.0 * u }, Vector2 { X: cx_g - 2.6 * u, Y: cy_g + 2.4 * u }, br, 1.25 * u, None);
                        rt.DrawLine(Vector2 { X: cx_g, Y: cy_g + 4.8 * u }, Vector2 { X: cx_g + 3.4 * u, Y: cy_g + 2.0 * u }, br, 1.25 * u, None);
                    }
                }
            };

            match info.cc_page {
                ControlCenterPage::Main => {
            let geom = compute_cc_main_geom(pr, info.qs_vis, u);
            let draw_settings_gear = |gx: f32, gy: f32, fg: D2D1_COLOR_F| {
                br.SetColor(&fg);
                for ti in 0..8 {
                    let ang = (ti as f32) * std::f32::consts::FRAC_PI_4;
                    let (sa, ca) = ang.sin_cos();
                    rt.DrawLine(
                        Vector2 { X: gx + ca * 4.9 * u, Y: gy + sa * 4.9 * u },
                        Vector2 { X: gx + ca * 7.5 * u, Y: gy + sa * 7.5 * u },
                        br,
                        2.1 * u,
                        None,
                    );
                }
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: gx, Y: gy }, radiusX: 4.5 * u, radiusY: 4.5 * u },
                    br,
                    2.15 * u,
                    None,
                );
            };

            if let Some(left_card) = geom.conn_card {
            let y0 = left_card.top;
            let row_h = 40.0 * u;
            let full_conn = (left_card.right - left_card.left) > iw * 0.72;
            let max_sub_chars = if full_conn { 34 } else { 14 };
            draw_glass_module(left_card, false, 12.0 * u, None);

            let wifi_sub = if info.wifi_on {
                let nm = if info.wifi_name.trim().is_empty() { "Connected" } else { info.wifi_name.trim() };
                if nm.chars().count() > max_sub_chars {
                    nm.chars().take(max_sub_chars - 1).collect::<String>() + "…"
                } else {
                    nm.to_string()
                }
            } else {
                "Off".to_string()
            };
            let bt_sub = if info.bt_on {
                let raw = info.bt_sub.trim();
                let nm = if raw.is_empty() || raw.eq_ignore_ascii_case("off") { "On" } else { raw };
                if nm.chars().count() > max_sub_chars {
                    nm.chars().take(max_sub_chars - 1).collect::<String>() + "…"
                } else {
                    nm.to_string()
                }
            } else {
                "Off".to_string()
            };
            let hot_sub = if info.hot_on { "Active" } else { "Off" };

            let rows = [
                (
                    TopBarPopoverHit::ToggleWifi,
                    TopBarPopoverHit::WifiRow,
                    "Wi-Fi",
                    wifi_sub.as_str(),
                    info.wifi_on,
                    (52u8, 142u8, 255u8),
                    true,
                ),
                (
                    TopBarPopoverHit::ToggleBluetooth,
                    TopBarPopoverHit::BluetoothRow,
                    "Bluetooth",
                    bt_sub.as_str(),
                    info.bt_on,
                    (76u8, 134u8, 248u8),
                    true,
                ),
                (
                    TopBarPopoverHit::ToggleHotspot,
                    TopBarPopoverHit::ToggleHotspot,
                    "Hotspot",
                    hot_sub,
                    info.hot_on,
                    (38u8, 198u8, 132u8),
                    false,
                ),
            ];
            for (ri, (icon_hit, row_hit, title, sub, active, badge_c, has_chevron)) in rows.into_iter().enumerate() {
                let ry0 = y0 + (ri as f32) * row_h;
                let rr_row = D2D_RECT_F {
                    left: left_card.left + 4.0 * u,
                    top: ry0 + 3.0 * u,
                    right: left_card.right - 4.0 * u,
                    bottom: ry0 + row_h - 3.0 * u,
                };
                let row_hov = info.hovered == Some(row_hit) || info.hovered == Some(icon_hit);
                if row_hov {
                    br.SetColor(&card_hov);
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rr_row, radiusX: 8.5 * u, radiusY: 8.5 * u }, br);
                }
                let bcx = rr_row.left + 16.0 * u;
                let bcy = (rr_row.top + rr_row.bottom) * 0.5;
                br.SetColor(&if active {
                    rgba(badge_c.0, badge_c.1, badge_c.2, 0.96)
                } else {
                    rgba(128, 136, 148, if is_light { 0.24 } else { 0.34 })
                });
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 11.5 * u, radiusY: 11.5 * u }, br);
                if info.hovered == Some(icon_hit) && icon_hit != row_hit {
                    br.SetColor(&rgba(255, 255, 255, if is_light { 0.85 } else { 0.65 }));
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 12.2 * u, radiusY: 12.2 * u }, br, 1.15 * u, None);
                }
                let icon_fg = if active {
                    rgba(255, 255, 255, 0.97)
                } else if is_light {
                    rgba(34, 42, 56, 0.86)
                } else {
                    rgba(232, 240, 252, 0.86)
                };
                br.SetColor(&icon_fg);
                match ri {
                    0 => {
                        let dot_y = bcy + 3.8 * u;
                        let active_arcs = if !info.wifi_on { 0 } else if info.wifi_signal >= 70 { 3 } else if info.wifi_signal >= 35 { 2 } else { 1 };
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: dot_y }, radiusX: 1.25 * u, radiusY: 1.25 * u }, br);
                        if let Some(f) = d2d {
                            for (ai, rad_w) in [3.4f32, 5.6, 7.8].into_iter().enumerate() {
                                let rw = rad_w * u;
                                let a = if ai < active_arcs { 0.96 } else { 0.34 };
                                if let Ok(ag) = f.CreatePathGeometry() {
                                    if let Ok(sink) = ag.Open() {
                                        sink.BeginFigure(Vector2 { X: bcx - rw * 0.72, Y: dot_y - rw * 0.68 }, D2D1_FIGURE_BEGIN_HOLLOW);
                                        sink.AddArc(&D2D1_ARC_SEGMENT {
                                            point: Vector2 { X: bcx + rw * 0.72, Y: dot_y - rw * 0.68 },
                                            size: D2D_SIZE_F { width: rw, height: rw },
                                            rotationAngle: 0.0,
                                            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                                            arcSize: D2D1_ARC_SIZE_SMALL,
                                        });
                                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                        let _ = sink.Close();
                                        br.SetColor(&D2D1_COLOR_F { r: icon_fg.r, g: icon_fg.g, b: icon_fg.b, a });
                                        rt.DrawGeometry(&ag, br, 1.25 * u, None);
                                    }
                                }
                            }
                        }
                    }
                    1 => {
                        rt.DrawLine(Vector2 { X: bcx, Y: bcy - 4.8 * u }, Vector2 { X: bcx, Y: bcy + 4.8 * u }, br, 1.4 * u, None);
                        rt.DrawLine(Vector2 { X: bcx, Y: bcy - 4.8 * u }, Vector2 { X: bcx + 3.4 * u, Y: bcy - 2.0 * u }, br, 1.3 * u, None);
                        rt.DrawLine(Vector2 { X: bcx + 3.4 * u, Y: bcy - 2.0 * u }, Vector2 { X: bcx - 2.6 * u, Y: bcy + 2.4 * u }, br, 1.3 * u, None);
                        rt.DrawLine(Vector2 { X: bcx, Y: bcy + 4.8 * u }, Vector2 { X: bcx + 3.4 * u, Y: bcy + 2.0 * u }, br, 1.3 * u, None);
                    }
                    _ => {
                        // Mobile Hotspot beacon glyph: center dot + vertical stem + symmetric signal arcs
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy - 0.6 * u }, radiusX: 1.7 * u, radiusY: 1.7 * u }, br);
                        rt.DrawLine(Vector2 { X: bcx, Y: bcy + 1.0 * u }, Vector2 { X: bcx, Y: bcy + 5.2 * u }, br, 1.35 * u, None);
                        if let Some(f) = d2d {
                            for (side, sweep) in [(-1.0f32, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE), (1.0f32, D2D1_SWEEP_DIRECTION_CLOCKWISE)] {
                                for rw_dip in [3.8f32, 6.2] {
                                    let rw = rw_dip * u;
                                    if let Ok(ag) = f.CreatePathGeometry() {
                                        if let Ok(sink) = ag.Open() {
                                            sink.BeginFigure(Vector2 { X: bcx + side * rw * 0.56, Y: bcy - 0.6 * u - rw * 0.68 }, D2D1_FIGURE_BEGIN_HOLLOW);
                                            sink.AddArc(&D2D1_ARC_SEGMENT {
                                                point: Vector2 { X: bcx + side * rw * 0.56, Y: bcy - 0.6 * u + rw * 0.68 },
                                                size: D2D_SIZE_F { width: rw, height: rw },
                                                rotationAngle: 0.0,
                                                sweepDirection: sweep,
                                                arcSize: D2D1_ARC_SIZE_SMALL,
                                            });
                                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                            let _ = sink.Close();
                                            rt.DrawGeometry(&ag, br, 1.15 * u, None);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let tx0 = rr_row.left + 33.0 * u;
                let tx1 = if has_chevron { rr_row.right - 14.0 * u } else { rr_row.right - 4.0 * u };
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
                draw_d2d_text(rt, title, tf_left, &D2D_RECT_F { left: tx0, top: rr_row.top + 1.0 * u, right: tx1, bottom: bcy + 1.0 * u }, br);
                br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
                draw_d2d_text(rt, sub, tf_left, &D2D_RECT_F { left: tx0, top: bcy - 1.0 * u, right: tx1, bottom: rr_row.bottom - 1.0 * u }, br);
                if has_chevron {
                    let chx = rr_row.right - 8.5 * u;
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, if row_hov { 0.92 } else { 0.55 }));
                    rt.DrawLine(Vector2 { X: chx - 2.2 * u, Y: bcy - 3.6 * u }, Vector2 { X: chx + 1.4 * u, Y: bcy }, br, 1.3 * u, None);
                    rt.DrawLine(Vector2 { X: chx + 1.4 * u, Y: bcy }, Vector2 { X: chx - 2.2 * u, Y: bcy + 3.6 * u }, br, 1.3 * u, None);
                }
            }
            }

            // Quick Settings Tiles (2x2 next to Connectivity, or sleek 1x4 row when Connectivity is hidden)
            if let Some(tr_arr) = geom.toggle_rects {
            let qs_tiles = [
                (TopBarPopoverHit::ToggleNightLight, tr_arr[0], "Night Light", info.night_on, (245u8, 168u8, 54u8), 0u8),
                (TopBarPopoverHit::ToggleAirplane, tr_arr[1], "Airplane", info.air_on, (56u8, 152u8, 255u8), 1u8),
                (TopBarPopoverHit::ToggleEnergySaver, tr_arr[2], "Energy", info.bat_saver, (48u8, 206u8, 114u8), 2u8),
                (TopBarPopoverHit::ToggleNearby, tr_arr[3], "Nearby", info.near_on, (132u8, 110u8, 255u8), 3u8),
            ];
            for (hit_id, tr, label, active, tc, icon_kind) in qs_tiles {
                let hov = info.hovered == Some(hit_id);
                let rr = D2D1_ROUNDED_RECT { rect: tr, radiusX: 12.0 * u, radiusY: 12.0 * u };
                if active {
                    br.SetColor(&rgba(tc.0, tc.1, tc.2, if is_light { if hov { 0.24 } else { 0.17 } } else { if hov { 0.34 } else { 0.24 } }));
                    rt.FillRoundedRectangle(&rr, br);
                    br.SetColor(&rgba(tc.0, tc.1, tc.2, if is_light { 0.65 } else { 0.78 }));
                    rt.DrawRoundedRectangle(&rr, br, 1.15 * u, None);
                } else {
                    draw_glass_module(tr, hov, 12.0 * u, None);
                }
                let icx = (tr.left + tr.right) * 0.5;
                let icy = tr.top + 20.5 * u;
                br.SetColor(&if active {
                    rgba(tc.0, tc.1, tc.2, 0.96)
                } else {
                    rgba(128, 136, 148, if is_light { 0.18 } else { 0.26 })
                });
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icx, Y: icy }, radiusX: 11.5 * u, radiusY: 11.5 * u }, br);
                let gfg = if active {
                    rgba(255, 255, 255, 0.98)
                } else if is_light {
                    rgba(34, 42, 56, 0.88)
                } else {
                    rgba(234, 242, 254, 0.90)
                };
                br.SetColor(&gfg);
                match icon_kind {
                    0 => {
                        // Night Light crescent moon + tiny star
                        if let Some(f) = d2d {
                            if let Ok(geo) = f.CreatePathGeometry() {
                                if let Ok(sink) = geo.Open() {
                                    let r_out = 5.2 * u;
                                    sink.BeginFigure(Vector2 { X: icx + 1.2 * u, Y: icy - r_out }, D2D1_FIGURE_BEGIN_FILLED);
                                    sink.AddArc(&D2D1_ARC_SEGMENT {
                                        point: Vector2 { X: icx + 4.4 * u, Y: icy + 2.8 * u },
                                        size: D2D_SIZE_F { width: r_out, height: r_out },
                                        rotationAngle: 0.0,
                                        sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                                        arcSize: D2D1_ARC_SIZE_LARGE,
                                    });
                                    sink.AddArc(&D2D1_ARC_SEGMENT {
                                        point: Vector2 { X: icx + 1.2 * u, Y: icy - r_out },
                                        size: D2D_SIZE_F { width: 4.1 * u, height: 4.1 * u },
                                        rotationAngle: 0.0,
                                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                                        arcSize: D2D1_ARC_SIZE_SMALL,
                                    });
                                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                    let _ = sink.Close();
                                    rt.FillGeometry(&geo, br, None);
                                }
                            }
                        }
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icx + 3.6 * u, Y: icy - 2.6 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u }, br);
                    }
                    1 => {
                        // Airplane silhouette: fuselage + swept wings + tail fin
                        rt.DrawLine(Vector2 { X: icx - 5.2 * u, Y: icy }, Vector2 { X: icx + 5.6 * u, Y: icy }, br, 1.7 * u, None);
                        rt.DrawLine(Vector2 { X: icx + 1.2 * u, Y: icy }, Vector2 { X: icx - 1.6 * u, Y: icy - 5.2 * u }, br, 1.6 * u, None);
                        rt.DrawLine(Vector2 { X: icx + 1.2 * u, Y: icy }, Vector2 { X: icx - 1.6 * u, Y: icy + 5.2 * u }, br, 1.6 * u, None);
                        rt.DrawLine(Vector2 { X: icx - 3.6 * u, Y: icy }, Vector2 { X: icx - 5.2 * u, Y: icy - 2.6 * u }, br, 1.3 * u, None);
                        rt.DrawLine(Vector2 { X: icx - 3.6 * u, Y: icy }, Vector2 { X: icx - 5.2 * u, Y: icy + 2.6 * u }, br, 1.3 * u, None);
                    }
                    2 => {
                        // Energy Saver lightning bolt
                        if let Some(f) = d2d {
                            if let Ok(geo) = f.CreatePathGeometry() {
                                if let Ok(sink) = geo.Open() {
                                    sink.BeginFigure(Vector2 { X: icx + 1.2 * u, Y: icy - 5.4 * u }, D2D1_FIGURE_BEGIN_FILLED);
                                    sink.AddLine(Vector2 { X: icx - 3.8 * u, Y: icy + 0.6 * u });
                                    sink.AddLine(Vector2 { X: icx - 0.3 * u, Y: icy + 0.6 * u });
                                    sink.AddLine(Vector2 { X: icx - 1.4 * u, Y: icy + 5.4 * u });
                                    sink.AddLine(Vector2 { X: icx + 3.8 * u, Y: icy - 0.8 * u });
                                    sink.AddLine(Vector2 { X: icx + 0.3 * u, Y: icy - 0.8 * u });
                                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                    let _ = sink.Close();
                                    rt.FillGeometry(&geo, br, None);
                                }
                            }
                        }
                    }
                    _ => {
                        // Nearby Share: center node + dual signal arcs
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icx, Y: icy }, radiusX: 1.8 * u, radiusY: 1.8 * u }, br);
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icx, Y: icy }, radiusX: 4.8 * u, radiusY: 4.8 * u }, br, 1.2 * u, None);
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icx + 4.4 * u, Y: icy - 2.0 * u }, radiusX: 1.35 * u, radiusY: 1.35 * u }, br);
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icx - 4.4 * u, Y: icy + 2.0 * u }, radiusX: 1.35 * u, radiusY: 1.35 * u }, br);
                    }
                }
                br.SetColor(&rgba(ink.0, ink.1, ink.2, if active { 0.98 } else { 0.92 }));
                draw_d2d_text(
                    rt,
                    label,
                    if active { tf_bold } else { tf_reg },
                    &D2D_RECT_F { left: tr.left + 2.0 * u, top: tr.top + 33.5 * u, right: tr.right - 2.0 * u, bottom: tr.bottom - 2.5 * u },
                    br,
                );
            }
            }

            // Row 2: 2x3 Secondary Quick Actions Grid (Captions, Cast, Project / Focus DND, Accessibility, VPN)
            if let Some(qy0) = geom.actions_y {
            let qh = 32.0 * u;
            let rgap = 6.0 * u;
            let qy1 = qy0 + qh + rgap;
            let pgap = 7.0 * u;
            let pw = (iw - pgap * 2.0) / 3.0;
            let any_vpn_conn = info.vpn_profiles.iter().any(|v| v.connected);
            let vpn_lbl = if any_vpn_conn { "VPN · On" } else { "VPN" };
            let pills = [
                (TopBarPopoverHit::ToggleCaptions, D2D_RECT_F { left: ix, top: qy0, right: ix + pw, bottom: qy0 + qh }, "Captions", info.cap_on, pop_accent, 0u8, false),
                (TopBarPopoverHit::OpenCast, D2D_RECT_F { left: ix + pw + pgap, top: qy0, right: ix + pw * 2.0 + pgap, bottom: qy0 + qh }, "Cast", false, pop_accent, 1u8, true),
                (TopBarPopoverHit::OpenProject, D2D_RECT_F { left: ix + (pw + pgap) * 2.0, top: qy0, right: ir, bottom: qy0 + qh }, "Project", false, pop_accent, 2u8, true),
                (TopBarPopoverHit::ToggleDnd, D2D_RECT_F { left: ix, top: qy1, right: ix + pw, bottom: qy1 + qh }, "Focus DND", info.dnd_on, (148u8, 102u8, 255u8), 3u8, false),
                (TopBarPopoverHit::OpenAccessibility, D2D_RECT_F { left: ix + pw + pgap, top: qy1, right: ix + pw * 2.0 + pgap, bottom: qy1 + qh }, "Access", info.acc_on, pop_accent, 4u8, true),
                (TopBarPopoverHit::OpenVpn, D2D_RECT_F { left: ix + (pw + pgap) * 2.0, top: qy1, right: ir, bottom: qy1 + qh }, vpn_lbl, any_vpn_conn, (42u8, 198u8, 126u8), 5u8, true),
            ];
            for (hit_id, prc, label, active, tint_c, kind_id, has_chev) in pills {
                let hov = info.hovered == Some(hit_id);
                if active {
                    let rr = D2D1_ROUNDED_RECT { rect: prc, radiusX: 10.0 * u, radiusY: 10.0 * u };
                    br.SetColor(&rgba(tint_c.0, tint_c.1, tint_c.2, if is_light { if hov { 0.24 } else { 0.17 } } else { if hov { 0.34 } else { 0.25 } }));
                    rt.FillRoundedRectangle(&rr, br);
                    br.SetColor(&rgba(tint_c.0, tint_c.1, tint_c.2, 0.74));
                    rt.DrawRoundedRectangle(&rr, br, 1.1 * u, None);
                } else {
                    draw_glass_module(prc, hov, 10.0 * u, None);
                }
                let gcx = prc.left + 17.0 * u;
                let gcy = (prc.top + prc.bottom) * 0.5;
                br.SetColor(&if active {
                    rgba(tint_c.0, tint_c.1, tint_c.2, 0.98)
                } else {
                    rgba(ink.0, ink.1, ink.2, 0.88)
                });
                match kind_id {
                    0 => {
                        rt.DrawRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: gcx - 6.2 * u, top: gcy - 4.6 * u, right: gcx + 6.2 * u, bottom: gcy + 4.6 * u },
                                radiusX: 2.0 * u,
                                radiusY: 2.0 * u,
                            },
                            br,
                            1.2 * u,
                            None,
                        );
                        rt.DrawLine(Vector2 { X: gcx - 3.4 * u, Y: gcy - 1.2 * u }, Vector2 { X: gcx + 0.5 * u, Y: gcy - 1.2 * u }, br, 1.25 * u, None);
                        rt.DrawLine(Vector2 { X: gcx - 3.4 * u, Y: gcy + 1.5 * u }, Vector2 { X: gcx + 3.4 * u, Y: gcy + 1.5 * u }, br, 1.25 * u, None);
                    }
                    1 => {
                        rt.DrawRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: gcx - 6.0 * u, top: gcy - 4.6 * u, right: gcx + 6.0 * u, bottom: gcy + 4.0 * u },
                                radiusX: 1.6 * u,
                                radiusY: 1.6 * u,
                            },
                            br,
                            1.2 * u,
                            None,
                        );
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gcx - 3.8 * u, Y: gcy + 2.0 * u }, radiusX: 1.15 * u, radiusY: 1.15 * u }, br);
                        rt.DrawLine(Vector2 { X: gcx - 1.8 * u, Y: gcy + 3.8 * u }, Vector2 { X: gcx - 4.0 * u, Y: gcy - 0.2 * u }, br, 1.15 * u, None);
                    }
                    2 => {
                        rt.DrawRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: gcx - 6.2 * u, top: gcy - 4.6 * u, right: gcx + 1.6 * u, bottom: gcy + 2.0 * u },
                                radiusX: 1.4 * u,
                                radiusY: 1.4 * u,
                            },
                            br,
                            1.2 * u,
                            None,
                        );
                        rt.DrawRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: gcx - 1.5 * u, top: gcy - 1.2 * u, right: gcx + 6.2 * u, bottom: gcy + 4.6 * u },
                                radiusX: 1.4 * u,
                                radiusY: 1.4 * u,
                            },
                            br,
                            1.2 * u,
                            None,
                        );
                    }
                    3 => {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gcx, Y: gcy }, radiusX: 5.2 * u, radiusY: 5.2 * u }, br, 1.25 * u, None);
                        rt.DrawLine(Vector2 { X: gcx - 2.6 * u, Y: gcy }, Vector2 { X: gcx + 2.6 * u, Y: gcy }, br, 1.55 * u, None);
                    }
                    4 => {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gcx, Y: gcy }, radiusX: 5.5 * u, radiusY: 5.5 * u }, br, 1.15 * u, None);
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gcx, Y: gcy - 2.3 * u }, radiusX: 1.15 * u, radiusY: 1.15 * u }, br);
                        rt.DrawLine(Vector2 { X: gcx - 2.8 * u, Y: gcy - 0.4 * u }, Vector2 { X: gcx + 2.8 * u, Y: gcy - 0.4 * u }, br, 1.15 * u, None);
                        rt.DrawLine(Vector2 { X: gcx, Y: gcy - 0.4 * u }, Vector2 { X: gcx - 1.8 * u, Y: gcy + 3.2 * u }, br, 1.15 * u, None);
                        rt.DrawLine(Vector2 { X: gcx, Y: gcy - 0.4 * u }, Vector2 { X: gcx + 1.8 * u, Y: gcy + 3.2 * u }, br, 1.15 * u, None);
                    }
                    _ => {
                        if let Some(f) = d2d {
                            if let Ok(geo) = f.CreatePathGeometry() {
                                if let Ok(sink) = geo.Open() {
                                    sink.BeginFigure(Vector2 { X: gcx, Y: gcy - 5.4 * u }, D2D1_FIGURE_BEGIN_HOLLOW);
                                    sink.AddLine(Vector2 { X: gcx + 4.8 * u, Y: gcy - 3.4 * u });
                                    sink.AddLine(Vector2 { X: gcx + 4.2 * u, Y: gcy + 1.4 * u });
                                    sink.AddLine(Vector2 { X: gcx, Y: gcy + 5.2 * u });
                                    sink.AddLine(Vector2 { X: gcx - 4.2 * u, Y: gcy + 1.4 * u });
                                    sink.AddLine(Vector2 { X: gcx - 4.8 * u, Y: gcy - 3.4 * u });
                                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                    let _ = sink.Close();
                                    rt.DrawGeometry(&geo, br, 1.25 * u, None);
                                }
                            }
                        }
                        if active {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gcx, Y: gcy }, radiusX: 1.6 * u, radiusY: 1.6 * u }, br);
                        }
                    }
                }
                let text_r = if has_chev { prc.right - 13.0 * u } else { prc.right - 4.0 * u };
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.95));
                draw_d2d_text(
                    rt,
                    label,
                    if active { tf_bold } else { tf_left },
                    &D2D_RECT_F { left: prc.left + 29.0 * u, top: prc.top, right: text_r, bottom: prc.bottom },
                    br,
                );
                if has_chev {
                    let chx = prc.right - 8.5 * u;
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, if hov { 0.90 } else { 0.56 }));
                    rt.DrawLine(Vector2 { X: chx - 1.8 * u, Y: gcy - 3.0 * u }, Vector2 { X: chx + 1.2 * u, Y: gcy }, br, 1.2 * u, None);
                    rt.DrawLine(Vector2 { X: chx + 1.2 * u, Y: gcy }, Vector2 { X: chx - 1.8 * u, Y: gcy + 3.0 * u }, br, 1.2 * u, None);
                }
            }
            }

            // Row 3: Now Playing Music Bar Card (64 DIP tall)
            if let Some(my0) = geom.media_y {
            let mh = 64.0 * u;
            let mcard = D2D_RECT_F { left: ix, top: my0, right: ir, bottom: my0 + mh };
            draw_glass_module(
                mcard,
                false,
                12.0 * u,
                if info.media_playing { Some(rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.45)) } else { None },
            );
            let art_r = D2D_RECT_F { left: ix + 10.0 * u, top: my0 + 10.0 * u, right: ix + 54.0 * u, bottom: my0 + 54.0 * u };
            let art_rr = D2D1_ROUNDED_RECT { rect: art_r, radiusX: 10.0 * u, radiusY: 10.0 * u };
            if let Some(ag) = create_grad(
                rt,
                Vector2 { X: art_r.left, Y: art_r.top },
                Vector2 { X: art_r.right, Y: art_r.bottom },
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.95) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(146, 86, 245, 0.92) },
                ],
            ) {
                rt.FillRoundedRectangle(&art_rr, &ag);
            }
            let acx = (art_r.left + art_r.right) * 0.5;
            let acy = (art_r.top + art_r.bottom) * 0.5;
            br.SetColor(&rgba(255, 255, 255, 0.96));
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: acx - 4.5 * u, Y: acy + 5.5 * u }, radiusX: 3.3 * u, radiusY: 2.5 * u }, br);
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: acx + 4.5 * u, Y: acy + 3.5 * u }, radiusX: 3.3 * u, radiusY: 2.5 * u }, br);
            rt.DrawLine(Vector2 { X: acx - 1.5 * u, Y: acy + 5.0 * u }, Vector2 { X: acx - 1.5 * u, Y: acy - 7.0 * u }, br, 1.7 * u, None);
            rt.DrawLine(Vector2 { X: acx + 7.5 * u, Y: acy + 3.0 * u }, Vector2 { X: acx + 7.5 * u, Y: acy - 9.0 * u }, br, 1.7 * u, None);
            rt.DrawLine(Vector2 { X: acx - 1.5 * u, Y: acy - 7.0 * u }, Vector2 { X: acx + 7.5 * u, Y: acy - 9.0 * u }, br, 2.3 * u, None);

            let raw_t = info.media_title.trim();
            let raw_a = info.media_artist.trim();
            let disp_t = if raw_t.is_empty() {
                "Not Playing".to_string()
            } else if raw_t.chars().count() > 22 {
                raw_t.chars().take(21).collect::<String>() + "…"
            } else {
                raw_t.to_string()
            };
            let disp_a = if raw_a.is_empty() {
                if info.media_playing { "Playing Audio" } else { "Play music to control" }.to_string()
            } else if raw_a.chars().count() > 24 {
                raw_a.chars().take(23).collect::<String>() + "…"
            } else {
                raw_a.to_string()
            };
            let btn_zone_x = ir - 108.0 * u;
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
            draw_d2d_text(rt, &disp_t, tf_left, &D2D_RECT_F { left: ix + 64.0 * u, top: my0 + 11.0 * u, right: btn_zone_x, bottom: my0 + 33.0 * u }, br);
            br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
            draw_d2d_text(rt, &disp_a, tf_left, &D2D_RECT_F { left: ix + 64.0 * u, top: my0 + 33.0 * u, right: btn_zone_x, bottom: my0 + 53.0 * u }, br);

            let btn_sz = 28.0 * u;
            let btn_y = my0 + (mh - btn_sz) * 0.5;
            let next_r = D2D_RECT_F { left: ir - 10.0 * u - btn_sz, top: btn_y, right: ir - 10.0 * u, bottom: btn_y + btn_sz };
            let play_r = D2D_RECT_F { left: next_r.left - 6.0 * u - btn_sz, top: btn_y, right: next_r.left - 6.0 * u, bottom: btn_y + btn_sz };
            let prev_r = D2D_RECT_F { left: play_r.left - 6.0 * u - btn_sz, top: btn_y, right: play_r.left - 6.0 * u, bottom: btn_y + btn_sz };
            for (hit_id, brc, is_primary) in [
                (TopBarPopoverHit::MediaPrev, prev_r, false),
                (TopBarPopoverHit::MediaPlayPause, play_r, true),
                (TopBarPopoverHit::MediaNext, next_r, false),
            ] {
                let bcx = (brc.left + brc.right) * 0.5;
                let bcy = (brc.top + brc.bottom) * 0.5;
                let hov = info.hovered == Some(hit_id);
                if is_primary {
                    br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if hov { 1.0 } else { 0.90 }));
                } else {
                    br.SetColor(&if hov { card_hov } else { if is_light { rgba(0, 0, 0, 0.06) } else { rgba(255, 255, 255, 0.10) } });
                }
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: btn_sz * 0.5, radiusY: btn_sz * 0.5 }, br);
                let g_col = if is_primary { rgba(255, 255, 255, 0.98) } else { rgba(ink.0, ink.1, ink.2, 0.94) };
                br.SetColor(&g_col);
                match hit_id {
                    TopBarPopoverHit::MediaPrev => {
                        rt.FillRectangle(&D2D_RECT_F { left: bcx - 5.2 * u, top: bcy - 4.5 * u, right: bcx - 3.6 * u, bottom: bcy + 4.5 * u }, br);
                        if let Some(f) = d2d {
                            if let Ok(geo) = f.CreatePathGeometry() {
                                if let Ok(sink) = geo.Open() {
                                    sink.BeginFigure(Vector2 { X: bcx + 4.8 * u, Y: bcy - 4.8 * u }, D2D1_FIGURE_BEGIN_FILLED);
                                    sink.AddLine(Vector2 { X: bcx - 2.8 * u, Y: bcy });
                                    sink.AddLine(Vector2 { X: bcx + 4.8 * u, Y: bcy + 4.8 * u });
                                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                    let _ = sink.Close();
                                    rt.FillGeometry(&geo, br, None);
                                }
                            }
                        }
                    }
                    TopBarPopoverHit::MediaPlayPause => {
                        if info.media_playing {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bcx - 4.2 * u, top: bcy - 5.0 * u, right: bcx - 1.2 * u, bottom: bcy + 5.0 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u }, br);
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bcx + 1.2 * u, top: bcy - 5.0 * u, right: bcx + 4.2 * u, bottom: bcy + 5.0 * u }, radiusX: 1.0 * u, radiusY: 1.0 * u }, br);
                        } else if let Some(f) = d2d {
                            if let Ok(geo) = f.CreatePathGeometry() {
                                if let Ok(sink) = geo.Open() {
                                    sink.BeginFigure(Vector2 { X: bcx - 3.4 * u, Y: bcy - 5.4 * u }, D2D1_FIGURE_BEGIN_FILLED);
                                    sink.AddLine(Vector2 { X: bcx + 5.4 * u, Y: bcy });
                                    sink.AddLine(Vector2 { X: bcx - 3.4 * u, Y: bcy + 5.4 * u });
                                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                    let _ = sink.Close();
                                    rt.FillGeometry(&geo, br, None);
                                }
                            }
                        }
                    }
                    _ => {
                        rt.FillRectangle(&D2D_RECT_F { left: bcx + 3.6 * u, top: bcy - 4.5 * u, right: bcx + 5.2 * u, bottom: bcy + 4.5 * u }, br);
                        if let Some(f) = d2d {
                            if let Ok(geo) = f.CreatePathGeometry() {
                                if let Ok(sink) = geo.Open() {
                                    sink.BeginFigure(Vector2 { X: bcx - 4.8 * u, Y: bcy - 4.8 * u }, D2D1_FIGURE_BEGIN_FILLED);
                                    sink.AddLine(Vector2 { X: bcx + 2.8 * u, Y: bcy });
                                    sink.AddLine(Vector2 { X: bcx - 4.8 * u, Y: bcy + 4.8 * u });
                                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                    let _ = sink.Close();
                                    rt.FillGeometry(&geo, br, None);
                                }
                            }
                        }
                    }
                }
            }
            }

            // Row 4: Display Brightness Slider Card (56 DIP tall)
            if let Some(dy0) = geom.bright_y {
            let dh = 56.0 * u;
            draw_glass_module(D2D_RECT_F { left: ix, top: dy0, right: ir, bottom: dy0 + dh }, false, 12.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
            draw_d2d_text(rt, "Display", tf_left, &D2D_RECT_F { left: ix + 12.0 * u, top: dy0 + 5.0 * u, right: ix + 120.0 * u, bottom: dy0 + 23.0 * u }, br);
            let br_lbl = format!("{}%", info.bright_pct);
            br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.92));
            draw_d2d_text(rt, &br_lbl, tf_bold, &D2D_RECT_F { left: ir - 52.0 * u, top: dy0 + 5.0 * u, right: ir - 8.0 * u, bottom: dy0 + 23.0 * u }, br);
            // Sun icon
            let scx = ix + 21.0 * u;
            let scy = (layout.bright_track_r.top + layout.bright_track_r.bottom) * 0.5;
            br.SetColor(&rgba(246, 184, 62, 0.96));
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: scx, Y: scy }, radiusX: 3.6 * u, radiusY: 3.6 * u }, br);
            for ri in 0..8 {
                let ang = (ri as f32) * std::f32::consts::FRAC_PI_4;
                let (sa, ca) = ang.sin_cos();
                rt.DrawLine(
                    Vector2 { X: scx + ca * 5.2 * u, Y: scy + sa * 5.2 * u },
                    Vector2 { X: scx + ca * 7.2 * u, Y: scy + sa * 7.2 * u },
                    br,
                    1.25 * u,
                    None,
                );
            }
            let btr = layout.bright_track_r;
            let btr_h = btr.bottom - btr.top;
            let btr_rad = btr_h * 0.5;
            br.SetColor(&if is_light { rgba(0, 0, 0, 0.11) } else { rgba(255, 255, 255, 0.14) });
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: btr, radiusX: btr_rad, radiusY: btr_rad }, br);
            let b_frac = (info.bright_pct as f32 / 100.0).clamp(0.0, 1.0);
            let b_fill_w = (btr_h + (btr.right - btr.left - btr_h) * b_frac).clamp(btr_h, btr.right - btr.left);
            let bfr = D2D_RECT_F { left: btr.left, top: btr.top, right: btr.left + b_fill_w, bottom: btr.bottom };
            if let Some(bg) = create_grad(
                rt,
                Vector2 { X: bfr.left, Y: bfr.top },
                Vector2 { X: bfr.right, Y: bfr.top },
                &[
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgba(246, 178, 56, 0.90) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 250, 236, 0.98) },
                ],
            ) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bfr, radiusX: btr_rad, radiusY: btr_rad }, &bg);
            }
            let bk_cx = bfr.right - btr_rad;
            let bk_cy = (btr.top + btr.bottom) * 0.5;
            br.SetColor(&rgba(255, 255, 255, 0.98));
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bk_cx, Y: bk_cy }, radiusX: btr_rad - 1.4 * u, radiusY: btr_rad - 1.4 * u }, br);
            br.SetColor(&rgba(0, 0, 0, 0.16));
            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bk_cx, Y: bk_cy }, radiusX: btr_rad - 1.4 * u, radiusY: btr_rad - 1.4 * u }, br, 0.9 * u, None);
            }

            // Row 5: Glossy Sound Slider Card (56 DIP tall)
            if let Some(sy0) = geom.sound_y {
            let sh = 56.0 * u;
            draw_glass_module(D2D_RECT_F { left: ix, top: sy0, right: ir, bottom: sy0 + sh }, false, 12.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
            draw_d2d_text(rt, "Sound", tf_left, &D2D_RECT_F { left: ix + 12.0 * u, top: sy0 + 5.0 * u, right: ix + 120.0 * u, bottom: sy0 + 23.0 * u }, br);
            let vol_lbl = if info.vol_muted { "Muted".to_string() } else { format!("{}%", info.vol_pct) };
            br.SetColor(&if info.vol_muted { rgba(246, 94, 96, 0.96) } else { rgba(ink_m.0, ink_m.1, ink_m.2, 0.92) });
            draw_d2d_text(rt, &vol_lbl, tf_bold, &D2D_RECT_F { left: ir - 52.0 * u, top: sy0 + 5.0 * u, right: ir - 8.0 * u, bottom: sy0 + 23.0 * u }, br);
            draw_sound_slider_inner(
                D2D_RECT_F { left: ix + 8.0 * u, top: sy0 + 23.0 * u, right: ix + 34.0 * u, bottom: sy0 + 49.0 * u },
                layout.vol_track_r,
            );
            }

            // Row 6: Dynamic Footer (Battery + Audio Output Switcher + Windows Settings Gear)
            if let Some(bat_card) = geom.bat_card {
            draw_glass_module(bat_card, info.hovered == Some(TopBarPopoverHit::BatteryRow), 12.0 * u, None);

            let bat_title = match info.bat_pct {
                Some(p) if info.bat_charging => format!("{}% • Charging", p),
                Some(p) => format!("{}% • Battery", p),
                None => "AC Power".to_string(),
            };
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
            draw_d2d_text(rt, &bat_title, tf_left, &D2D_RECT_F { left: bat_card.left + 10.0 * u, top: bat_card.top + 5.0 * u, right: bat_card.right - 8.0 * u, bottom: bat_card.top + 25.0 * u }, br);
            let bar_r = D2D_RECT_F { left: bat_card.left + 10.0 * u, top: bat_card.bottom - 14.0 * u, right: bat_card.right - 10.0 * u, bottom: bat_card.bottom - 7.5 * u };
            br.SetColor(&if is_light { rgba(0, 0, 0, 0.12) } else { rgba(255, 255, 255, 0.14) });
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar_r, radiusX: 3.2 * u, radiusY: 3.2 * u }, br);
            let bp = (info.bat_pct.unwrap_or(100) as f32 / 100.0).clamp(0.05, 1.0);
            let bfill_col = if info.bat_charging {
                rgba(52, 212, 108, 0.96)
            } else if info.bat_pct.unwrap_or(100) <= 20 {
                rgba(246, 86, 86, 0.96)
            } else {
                rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.94)
            };
            br.SetColor(&bfill_col);
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: bar_r.left, top: bar_r.top, right: bar_r.left + (bar_r.right - bar_r.left) * bp, bottom: bar_r.bottom },
                    radiusX: 3.2 * u,
                    radiusY: 3.2 * u,
                },
                br,
            );
            }

            if let Some(aud_card) = geom.aud_card {
            draw_glass_module(aud_card, info.hovered == Some(TopBarPopoverHit::OpenAudioPage), 12.0 * u, None);
            let ac_cy = (aud_card.top + aud_card.bottom) * 0.5;
            draw_bt_kind_glyph(
                crate::system_media::BtDeviceKind::Audio,
                aud_card.left + 17.0 * u,
                ac_cy,
                rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96),
            );
            let cur_out = info
                .audio_outputs
                .iter()
                .find(|d| d.is_default)
                .map(|d| d.name.as_str())
                .unwrap_or("Sound Output");
            let max_out_chars = if (aud_card.right - aud_card.left) > iw * 0.65 { 26 } else { 12 };
            let short_out = if cur_out.chars().count() > max_out_chars {
                cur_out.chars().take(max_out_chars - 1).collect::<String>() + "…"
            } else {
                cur_out.to_string()
            };
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
            draw_d2d_text(rt, &short_out, tf_left, &D2D_RECT_F { left: aud_card.left + 31.0 * u, top: aud_card.top + 4.0 * u, right: aud_card.right - 15.0 * u, bottom: ac_cy + 1.0 * u }, br);
            br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
            draw_d2d_text(rt, "Output & Mixer", tf_left, &D2D_RECT_F { left: aud_card.left + 31.0 * u, top: ac_cy - 1.0 * u, right: aud_card.right - 15.0 * u, bottom: aud_card.bottom - 4.0 * u }, br);
            let achx = aud_card.right - 9.5 * u;
            br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.72));
            rt.DrawLine(Vector2 { X: achx - 2.2 * u, Y: ac_cy - 3.6 * u }, Vector2 { X: achx + 1.4 * u, Y: ac_cy }, br, 1.3 * u, None);
            rt.DrawLine(Vector2 { X: achx + 1.4 * u, Y: ac_cy }, Vector2 { X: achx - 2.2 * u, Y: ac_cy + 3.6 * u }, br, 1.3 * u, None);
            }

            if let Some(set_card) = geom.settings_card {
                let s_hov = info.hovered == Some(TopBarPopoverHit::OpenWindowsSettings);
                draw_glass_module(
                    set_card,
                    s_hov,
                    12.0 * u,
                    if s_hov { Some(rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.72)) } else { None },
                );
                let scy = (set_card.top + set_card.bottom) * 0.5;
                let gear_fg = if s_hov {
                    rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.98)
                } else {
                    rgba(ink.0, ink.1, ink.2, 0.92)
                };
                if geom.settings_full_pill {
                    draw_settings_gear(set_card.left + 22.0 * u, scy, gear_fg);
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
                    draw_d2d_text(
                        rt,
                        "Windows Settings",
                        tf_left,
                        &D2D_RECT_F { left: set_card.left + 40.0 * u, top: set_card.top, right: set_card.right - 22.0 * u, bottom: set_card.bottom },
                        br,
                    );
                    let chx = set_card.right - 12.0 * u;
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.78));
                    rt.DrawLine(Vector2 { X: chx - 2.2 * u, Y: scy - 3.6 * u }, Vector2 { X: chx + 1.4 * u, Y: scy }, br, 1.3 * u, None);
                    rt.DrawLine(Vector2 { X: chx + 1.4 * u, Y: scy }, Vector2 { X: chx - 2.2 * u, Y: scy + 3.6 * u }, br, 1.3 * u, None);
                } else {
                    draw_settings_gear((set_card.left + set_card.right) * 0.5, scy, gear_fg);
                }
            }

            if let Some((f_card, f_btn)) = geom.empty_fallback {
                draw_glass_module(f_card, false, 12.0 * u, None);
                br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.92));
                draw_d2d_text(
                    rt,
                    "All Quick Settings sections hidden",
                    tf_reg,
                    &D2D_RECT_F { left: f_card.left + 10.0 * u, top: f_card.top + 10.0 * u, right: f_card.right - 10.0 * u, bottom: f_card.top + 38.0 * u },
                    br,
                );
                let s_hov = info.hovered == Some(TopBarPopoverHit::OpenWindowsSettings);
                draw_glass_module(
                    f_btn,
                    s_hov,
                    10.0 * u,
                    if s_hov { Some(rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.72)) } else { None },
                );
                let bcy = (f_btn.top + f_btn.bottom) * 0.5;
                draw_settings_gear(f_btn.left + 20.0 * u, bcy, rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96));
                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
                draw_d2d_text(
                    rt,
                    "Open Windows Settings",
                    tf_bold,
                    &D2D_RECT_F { left: f_btn.left + 32.0 * u, top: f_btn.top, right: f_btn.right - 10.0 * u, bottom: f_btn.bottom },
                    br,
                );
            }
                }

                ControlCenterPage::Wifi => {
                    draw_subpage_header(
                        "Wi-Fi",
                        Some(TopBarPopoverHit::WifiRefresh),
                        Some((TopBarPopoverHit::ToggleWifi, info.wifi_on)),
                    );
                    draw_subpage_footer(TopBarPopoverHit::OpenWifiSettings, "More Wi-Fi settings ›");
                    let y0 = pr.top + 12.0 * u;
                    let foot_y0 = pr.bottom - 46.0 * u;
                    if !info.wifi_on {
                        let card = D2D_RECT_F { left: ix, top: pr.top + 132.0 * u, right: ir, bottom: pr.top + 286.0 * u };
                        draw_glass_module(card, false, 14.0 * u, None);
                        br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
                        draw_d2d_text(rt, "Wi-Fi is turned off", tf_bold, &D2D_RECT_F { left: ix + 16.0 * u, top: card.top + 24.0 * u, right: ir - 16.0 * u, bottom: card.top + 52.0 * u }, br);
                        br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
                        draw_d2d_text(rt, "Turn Wi-Fi on to see nearby networks", tf_reg, &D2D_RECT_F { left: ix + 16.0 * u, top: card.top + 52.0 * u, right: ir - 16.0 * u, bottom: card.top + 78.0 * u }, br);
                        let btn = D2D_RECT_F { left: ix + 84.0 * u, top: pr.top + 226.0 * u, right: ir - 84.0 * u, bottom: pr.top + 260.0 * u };
                        br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if info.hovered == Some(TopBarPopoverHit::ToggleWifi) { 1.0 } else { 0.90 }));
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: btn, radiusX: 10.0 * u, radiusY: 10.0 * u }, br);
                        br.SetColor(&rgba(255, 255, 255, 0.98));
                        draw_d2d_text(rt, "Turn on Wi-Fi", tf_bold, &btn, br);
                    } else {
                        let mut list_y = y0 + 44.0 * u;
                        let max_rows = if let Some(target_ssid) = info.wifi_pass_ssid {
                            let py0 = list_y;
                            let pcard = D2D_RECT_F { left: ix, top: py0, right: ir, bottom: py0 + 114.0 * u };
                            draw_glass_module(pcard, false, 12.0 * u, Some(rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.72)));
                            let hdr = format!("Connect to {}", target_ssid);
                            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                            draw_d2d_text(rt, &hdr, tf_left, &D2D_RECT_F { left: ix + 12.0 * u, top: py0 + 8.0 * u, right: ir - 12.0 * u, bottom: py0 + 28.0 * u }, br);
                            let inp = D2D_RECT_F { left: ix + 10.0 * u, top: py0 + 34.0 * u, right: ir - 60.0 * u, bottom: py0 + 64.0 * u };
                            br.SetColor(&if is_light { rgba(255, 255, 255, 0.90) } else { rgba(12, 16, 24, 0.58) });
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: inp, radiusX: 8.0 * u, radiusY: 8.0 * u }, br);
                            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.75));
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: inp, radiusX: 8.0 * u, radiusY: 8.0 * u }, br, 1.1 * u, None);
                            let shown = if info.wifi_pass_buf.is_empty() {
                                "Type Wi-Fi password…".to_string()
                            } else if info.wifi_pass_reveal {
                                format!("{}|", info.wifi_pass_buf)
                            } else {
                                format!("{}|", "•".repeat(info.wifi_pass_buf.chars().count()))
                            };
                            br.SetColor(&if info.wifi_pass_buf.is_empty() { rgba(ink_m.0, ink_m.1, ink_m.2, 0.75) } else { rgba(ink.0, ink.1, ink.2, 0.98) });
                            draw_d2d_text(rt, &shown, tf_left, &D2D_RECT_F { left: inp.left + 9.0 * u, top: inp.top, right: inp.right - 6.0 * u, bottom: inp.bottom }, br);
                            let rev_r = D2D_RECT_F { left: ir - 56.0 * u, top: py0 + 34.0 * u, right: ir - 10.0 * u, bottom: py0 + 64.0 * u };
                            draw_glass_module(rev_r, info.hovered == Some(TopBarPopoverHit::WifiPassReveal), 8.0 * u, None);
                            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                            draw_d2d_text(rt, if info.wifi_pass_reveal { "Hide" } else { "Show" }, tf_reg, &rev_r, br);

                            let bw = (iw - 28.0 * u) * 0.5;
                            let can_r = D2D_RECT_F { left: ix + 10.0 * u, top: py0 + 74.0 * u, right: ix + 10.0 * u + bw, bottom: py0 + 104.0 * u };
                            let con_r = D2D_RECT_F { left: ir - 10.0 * u - bw, top: py0 + 74.0 * u, right: ir - 10.0 * u, bottom: py0 + 104.0 * u };
                            draw_glass_module(can_r, info.hovered == Some(TopBarPopoverHit::WifiPassCancel), 8.5 * u, None);
                            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                            draw_d2d_text(rt, "Cancel", tf_bold, &can_r, br);
                            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if info.hovered == Some(TopBarPopoverHit::WifiPassConnect) { 1.0 } else { 0.92 }));
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: con_r, radiusX: 8.5 * u, radiusY: 8.5 * u }, br);
                            br.SetColor(&rgba(255, 255, 255, 0.98));
                            draw_d2d_text(rt, "Connect", tf_bold, &con_r, br);
                            list_y = py0 + 122.0 * u;
                            4usize
                        } else {
                            6usize
                        };

                        if info.wifi_networks.is_empty() {
                            let empty_r = D2D_RECT_F { left: ix, top: list_y + 18.0 * u, right: ir, bottom: list_y + 82.0 * u };
                            draw_glass_module(empty_r, false, 12.0 * u, None);
                            br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.90));
                            draw_d2d_text(rt, "Scanning nearby Wi-Fi networks…", tf_reg, &empty_r, br);
                        } else {
                            let row_h = 49.0 * u;
                            let row_gap = 5.0 * u;
                            let start = info.cc_scroll.min(info.wifi_networks.len().saturating_sub(1));
                            for (vi, net) in info.wifi_networks.iter().skip(start).take(max_rows).enumerate() {
                                let ry = list_y + (vi as f32) * (row_h + row_gap);
                                if ry + row_h > foot_y0 - 4.0 * u {
                                    break;
                                }
                                let rcard = D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h };
                                let hov = info.hovered == Some(TopBarPopoverHit::WifiRowAction(vi));
                                if net.connected {
                                    let rr = D2D1_ROUNDED_RECT { rect: rcard, radiusX: 11.0 * u, radiusY: 11.0 * u };
                                    br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if is_light { if hov { 0.20 } else { 0.14 } } else { if hov { 0.30 } else { 0.22 } }));
                                    rt.FillRoundedRectangle(&rr, br);
                                    br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.70));
                                    rt.DrawRoundedRectangle(&rr, br, 1.1 * u, None);
                                } else {
                                    draw_glass_module(rcard, hov, 11.0 * u, None);
                                }
                                // Signal circle + live Wi-Fi arcs
                                let bcx = ix + 24.0 * u;
                                let bcy = (rcard.top + rcard.bottom) * 0.5;
                                br.SetColor(&if net.connected {
                                    rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96)
                                } else {
                                    rgba(128, 136, 148, if is_light { 0.18 } else { 0.26 })
                                });
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 12.5 * u, radiusY: 12.5 * u }, br);
                                let fg = if net.connected { rgba(255, 255, 255, 0.98) } else { rgba(ink.0, ink.1, ink.2, 0.90) };
                                let dot_y = bcy + 4.0 * u;
                                let active_arcs = if net.signal >= 70 { 3 } else if net.signal >= 35 { 2 } else { 1 };
                                br.SetColor(&fg);
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: dot_y }, radiusX: 1.25 * u, radiusY: 1.25 * u }, br);
                                if let Some(f) = d2d {
                                    for (ai, rad_w) in [3.4f32, 5.6, 7.8].into_iter().enumerate() {
                                        let rw = rad_w * u;
                                        let a = if ai < active_arcs { 0.96 } else { 0.30 };
                                        if let Ok(ag) = f.CreatePathGeometry() {
                                            if let Ok(sink) = ag.Open() {
                                                sink.BeginFigure(Vector2 { X: bcx - rw * 0.72, Y: dot_y - rw * 0.68 }, D2D1_FIGURE_BEGIN_HOLLOW);
                                                sink.AddArc(&D2D1_ARC_SEGMENT {
                                                    point: Vector2 { X: bcx + rw * 0.72, Y: dot_y - rw * 0.68 },
                                                    size: D2D_SIZE_F { width: rw, height: rw },
                                                    rotationAngle: 0.0,
                                                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                                                    arcSize: D2D1_ARC_SIZE_SMALL,
                                                });
                                                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                                let _ = sink.Close();
                                                br.SetColor(&D2D1_COLOR_F { r: fg.r, g: fg.g, b: fg.b, a });
                                                rt.DrawGeometry(&ag, br, 1.25 * u, None);
                                            }
                                        }
                                    }
                                }
                                let disp_ssid = if net.ssid.chars().count() > 21 {
                                    net.ssid.chars().take(20).collect::<String>() + "…"
                                } else {
                                    net.ssid.clone()
                                };
                                let sub = if net.connected {
                                    if net.secured { "Connected, secured" } else { "Connected, open" }
                                } else if net.has_profile {
                                    if net.secured { "Saved • Secured" } else { "Saved • Open" }
                                } else if net.secured {
                                    "Secured • Password required"
                                } else {
                                    "Open network"
                                };
                                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                                draw_d2d_text(rt, &disp_ssid, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: rcard.top + 6.0 * u, right: ir - 96.0 * u, bottom: bcy + 1.0 * u }, br);
                                br.SetColor(&if net.connected { rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96) } else { rgba(ink_m.0, ink_m.1, ink_m.2, 0.86) });
                                draw_d2d_text(rt, sub, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: bcy - 1.0 * u, right: ir - 96.0 * u, bottom: rcard.bottom - 5.0 * u }, br);

                                let act_r = D2D_RECT_F { left: ir - 90.0 * u, top: rcard.top + 10.0 * u, right: ir - 8.0 * u, bottom: rcard.bottom - 10.0 * u };
                                let act_rr = D2D1_ROUNDED_RECT { rect: act_r, radiusX: 8.0 * u, radiusY: 8.0 * u };
                                if net.connected {
                                    br.SetColor(&if hov { card_hov } else { card_bg });
                                    rt.FillRoundedRectangle(&act_rr, br);
                                    br.SetColor(&card_rim);
                                    rt.DrawRoundedRectangle(&act_rr, br, 0.9 * u, None);
                                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.95));
                                    draw_d2d_text(rt, "Disconnect", tf_reg, &act_r, br);
                                } else {
                                    br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if hov { 1.0 } else { 0.88 }));
                                    rt.FillRoundedRectangle(&act_rr, br);
                                    br.SetColor(&rgba(255, 255, 255, 0.98));
                                    draw_d2d_text(rt, "Connect", tf_bold, &act_r, br);
                                }
                            }
                        }
                        if !info.wifi_status_msg.is_empty() {
                            let st_r = D2D_RECT_F { left: ix, top: foot_y0 - 24.0 * u, right: ir, bottom: foot_y0 - 4.0 * u };
                            br.SetColor(&rgba(246, 152, 62, 0.96));
                            draw_d2d_text(rt, info.wifi_status_msg, tf_bold, &st_r, br);
                        }
                    }
                }

                ControlCenterPage::Bluetooth => {
                    draw_subpage_header(
                        "Bluetooth",
                        Some(TopBarPopoverHit::BtRefresh),
                        Some((TopBarPopoverHit::ToggleBluetooth, info.bt_on)),
                    );
                    draw_subpage_footer(TopBarPopoverHit::OpenBtSettings, "More Bluetooth settings ›");
                    let y0 = pr.top + 12.0 * u;
                    let foot_y0 = pr.bottom - 46.0 * u;
                    if !info.bt_on {
                        let card = D2D_RECT_F { left: ix, top: pr.top + 132.0 * u, right: ir, bottom: pr.top + 286.0 * u };
                        draw_glass_module(card, false, 14.0 * u, None);
                        br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
                        draw_d2d_text(rt, "Bluetooth is turned off", tf_bold, &D2D_RECT_F { left: ix + 16.0 * u, top: card.top + 24.0 * u, right: ir - 16.0 * u, bottom: card.top + 52.0 * u }, br);
                        br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
                        draw_d2d_text(rt, "Turn Bluetooth on to connect paired devices", tf_reg, &D2D_RECT_F { left: ix + 16.0 * u, top: card.top + 52.0 * u, right: ir - 16.0 * u, bottom: card.top + 78.0 * u }, br);
                        let btn = D2D_RECT_F { left: ix + 74.0 * u, top: pr.top + 226.0 * u, right: ir - 74.0 * u, bottom: pr.top + 260.0 * u };
                        br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if info.hovered == Some(TopBarPopoverHit::ToggleBluetooth) { 1.0 } else { 0.90 }));
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: btn, radiusX: 10.0 * u, radiusY: 10.0 * u }, br);
                        br.SetColor(&rgba(255, 255, 255, 0.98));
                        draw_d2d_text(rt, "Turn on Bluetooth", tf_bold, &btn, br);
                    } else if info.bt_devices.is_empty() {
                        let empty_r = D2D_RECT_F { left: ix, top: y0 + 62.0 * u, right: ir, bottom: y0 + 136.0 * u };
                        draw_glass_module(empty_r, false, 12.0 * u, None);
                        br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                        draw_d2d_text(rt, "No paired Bluetooth devices found", tf_bold, &D2D_RECT_F { left: ix + 12.0 * u, top: empty_r.top + 14.0 * u, right: ir - 12.0 * u, bottom: empty_r.top + 40.0 * u }, br);
                        br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
                        draw_d2d_text(rt, "Pair a device in More Bluetooth settings below", tf_reg, &D2D_RECT_F { left: ix + 12.0 * u, top: empty_r.top + 40.0 * u, right: ir - 12.0 * u, bottom: empty_r.bottom - 10.0 * u }, br);
                    } else {
                        let list_y = y0 + 44.0 * u;
                        let row_h = 49.0 * u;
                        let row_gap = 5.0 * u;
                        let start = info.cc_scroll.min(info.bt_devices.len().saturating_sub(1));
                        for (vi, dev) in info.bt_devices.iter().skip(start).take(6).enumerate() {
                            let ry = list_y + (vi as f32) * (row_h + row_gap);
                            if ry + row_h > foot_y0 - 4.0 * u {
                                break;
                            }
                            let rcard = D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h };
                            let hov = info.hovered == Some(TopBarPopoverHit::BtRowAction(vi));
                            if dev.connected {
                                let rr = D2D1_ROUNDED_RECT { rect: rcard, radiusX: 11.0 * u, radiusY: 11.0 * u };
                                br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if is_light { if hov { 0.20 } else { 0.14 } } else { if hov { 0.30 } else { 0.22 } }));
                                rt.FillRoundedRectangle(&rr, br);
                                br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.70));
                                rt.DrawRoundedRectangle(&rr, br, 1.1 * u, None);
                            } else {
                                draw_glass_module(rcard, hov, 11.0 * u, None);
                            }
                            let bcx = ix + 24.0 * u;
                            let bcy = (rcard.top + rcard.bottom) * 0.5;
                            br.SetColor(&if dev.connected {
                                rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96)
                            } else {
                                rgba(128, 136, 148, if is_light { 0.18 } else { 0.26 })
                            });
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 12.5 * u, radiusY: 12.5 * u }, br);
                            let fg = if dev.connected { rgba(255, 255, 255, 0.98) } else { rgba(ink.0, ink.1, ink.2, 0.90) };
                            draw_bt_kind_glyph(dev.kind, bcx, bcy, fg);

                            let has_bat = dev.battery_pct.is_some();
                            let max_n = if has_bat { 16 } else { 21 };
                            let disp_n = if dev.name.chars().count() > max_n {
                                dev.name.chars().take(max_n - 1).collect::<String>() + "…"
                            } else {
                                dev.name.clone()
                            };
                            let sub = if dev.connected {
                                match dev.kind {
                                    crate::system_media::BtDeviceKind::Audio => "Connected • Audio",
                                    _ => "Connected",
                                }
                            } else {
                                match dev.kind {
                                    crate::system_media::BtDeviceKind::Audio => "Paired • Audio",
                                    _ => "Paired",
                                }
                            };
                            let text_r = if has_bat { ir - 142.0 * u } else { ir - 96.0 * u };
                            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                            draw_d2d_text(rt, &disp_n, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: rcard.top + 6.0 * u, right: text_r, bottom: bcy + 1.0 * u }, br);
                            br.SetColor(&if dev.connected { rgba(48, 206, 114, 0.96) } else { rgba(ink_m.0, ink_m.1, ink_m.2, 0.86) });
                            draw_d2d_text(rt, sub, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: bcy - 1.0 * u, right: text_r, bottom: rcard.bottom - 5.0 * u }, br);

                            if let Some(bpct) = dev.battery_pct {
                                let bat_r = D2D_RECT_F { left: ir - 138.0 * u, top: bcy - 10.0 * u, right: ir - 94.0 * u, bottom: bcy + 10.0 * u };
                                let bc = if bpct <= 15 {
                                    (246u8, 86u8, 86u8)
                                } else if bpct <= 30 {
                                    (245u8, 174u8, 52u8)
                                } else {
                                    (48u8, 206u8, 114u8)
                                };
                                br.SetColor(&rgba(bc.0, bc.1, bc.2, if is_light { 0.16 } else { 0.22 }));
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bat_r, radiusX: 9.0 * u, radiusY: 9.0 * u }, br);
                                br.SetColor(&rgba(bc.0, bc.1, bc.2, 0.72));
                                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bat_r, radiusX: 9.0 * u, radiusY: 9.0 * u }, br, 0.9 * u, None);
                                let b_txt = format!("{}%", bpct);
                                br.SetColor(&if is_light { rgba(bc.0.saturating_sub(36), bc.1.saturating_sub(36), bc.2.saturating_sub(36), 1.0) } else { rgba(bc.0, bc.1, bc.2, 0.98) });
                                draw_d2d_text(rt, &b_txt, tf_bold, &bat_r, br);
                            }

                            let act_r = D2D_RECT_F { left: ir - 90.0 * u, top: rcard.top + 10.0 * u, right: ir - 8.0 * u, bottom: rcard.bottom - 10.0 * u };
                            let act_rr = D2D1_ROUNDED_RECT { rect: act_r, radiusX: 8.0 * u, radiusY: 8.0 * u };
                            if dev.connected {
                                br.SetColor(&if hov { card_hov } else { card_bg });
                                rt.FillRoundedRectangle(&act_rr, br);
                                br.SetColor(&card_rim);
                                rt.DrawRoundedRectangle(&act_rr, br, 0.9 * u, None);
                                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.95));
                                draw_d2d_text(rt, "Disconnect", tf_reg, &act_r, br);
                            } else {
                                br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if hov { 1.0 } else { 0.88 }));
                                rt.FillRoundedRectangle(&act_rr, br);
                                br.SetColor(&rgba(255, 255, 255, 0.98));
                                draw_d2d_text(rt, "Connect", tf_bold, &act_r, br);
                            }
                        }
                        if !info.bt_status_msg.is_empty() {
                            let st_r = D2D_RECT_F { left: ix, top: foot_y0 - 24.0 * u, right: ir, bottom: foot_y0 - 4.0 * u };
                            br.SetColor(&rgba(246, 152, 62, 0.96));
                            draw_d2d_text(rt, info.bt_status_msg, tf_bold, &st_r, br);
                        }
                    }
                }

                ControlCenterPage::Project => {
                    draw_subpage_header("Project", None, None);
                    draw_subpage_footer(TopBarPopoverHit::OpenDisplaySettings, "Display settings ›");
                    let y0 = pr.top + 12.0 * u;
                    let list_y = y0 + 46.0 * u;
                    let card_h = 74.0 * u;
                    let cgap = 8.0 * u;
                    let modes = [
                        (0u8, crate::system_media::ProjectTopology::PcOnly, "PC screen only", "Show only on your primary display"),
                        (1u8, crate::system_media::ProjectTopology::Duplicate, "Duplicate", "Show the same screen on both displays"),
                        (2u8, crate::system_media::ProjectTopology::Extend, "Extend", "Stretch your desktop across displays"),
                        (3u8, crate::system_media::ProjectTopology::SecondOnly, "Second screen only", "Show only on the external display"),
                    ];
                    for (idx, topo, title, sub) in modes {
                        let cy = list_y + (idx as f32) * (card_h + cgap);
                        let rcard = D2D_RECT_F { left: ix, top: cy, right: ir, bottom: cy + card_h };
                        let active = info.project_topology == topo;
                        let hov = info.hovered == Some(TopBarPopoverHit::ProjectMode(idx));
                        if active {
                            let rr = D2D1_ROUNDED_RECT { rect: rcard, radiusX: 12.0 * u, radiusY: 12.0 * u };
                            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if is_light { if hov { 0.22 } else { 0.15 } } else { if hov { 0.32 } else { 0.24 } }));
                            rt.FillRoundedRectangle(&rr, br);
                            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.78));
                            rt.DrawRoundedRectangle(&rr, br, 1.2 * u, None);
                        } else {
                            draw_glass_module(rcard, hov, 12.0 * u, None);
                        }
                        // Dual-display vector illustration on left
                        let mid_y = (rcard.top + rcard.bottom) * 0.5;
                        let s1 = D2D_RECT_F { left: ix + 14.0 * u, top: mid_y - 13.0 * u, right: ix + 38.0 * u, bottom: mid_y + 9.0 * u };
                        let s2 = D2D_RECT_F { left: ix + 44.0 * u, top: mid_y - 13.0 * u, right: ix + 68.0 * u, bottom: mid_y + 9.0 * u };
                        let s1_on = matches!(topo, crate::system_media::ProjectTopology::PcOnly | crate::system_media::ProjectTopology::Duplicate | crate::system_media::ProjectTopology::Extend);
                        let s2_on = matches!(topo, crate::system_media::ProjectTopology::Duplicate | crate::system_media::ProjectTopology::Extend | crate::system_media::ProjectTopology::SecondOnly);
                        let on_fill = rgba(pop_accent.0, pop_accent.1, pop_accent.2, if active { 0.92 } else { 0.55 });
                        let off_fill = if is_light { rgba(0, 0, 0, 0.08) } else { rgba(255, 255, 255, 0.08) };
                        let stroke_c = rgba(ink.0, ink.1, ink.2, if active { 0.92 } else { 0.60 });
                        for (sr, is_lit) in [(s1, s1_on), (s2, s2_on)] {
                            br.SetColor(&if is_lit { on_fill } else { off_fill });
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sr, radiusX: 3.0 * u, radiusY: 3.0 * u }, br);
                            br.SetColor(&stroke_c);
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sr, radiusX: 3.0 * u, radiusY: 3.0 * u }, br, 1.2 * u, None);
                            let sx = (sr.left + sr.right) * 0.5;
                            rt.DrawLine(Vector2 { X: sx - 5.0 * u, Y: sr.bottom + 3.5 * u }, Vector2 { X: sx + 5.0 * u, Y: sr.bottom + 3.5 * u }, br, 1.4 * u, None);
                        }
                        if topo == crate::system_media::ProjectTopology::Extend {
                            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.95));
                            rt.DrawLine(Vector2 { X: s1.right + 1.0 * u, Y: mid_y - 2.0 * u }, Vector2 { X: s2.left - 1.0 * u, Y: mid_y - 2.0 * u }, br, 2.0 * u, None);
                        }
                        br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                        draw_d2d_text(rt, title, tf_left, &D2D_RECT_F { left: ix + 82.0 * u, top: rcard.top + 14.0 * u, right: ir - 34.0 * u, bottom: mid_y + 1.0 * u }, br);
                        br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.88));
                        draw_d2d_text(rt, sub, tf_left, &D2D_RECT_F { left: ix + 82.0 * u, top: mid_y + 1.0 * u, right: ir - 34.0 * u, bottom: rcard.bottom - 12.0 * u }, br);
                        if active {
                            let ck_x = ir - 20.0 * u;
                            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.98));
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ck_x, Y: mid_y }, radiusX: 8.5 * u, radiusY: 8.5 * u }, br);
                            br.SetColor(&rgba(255, 255, 255, 0.98));
                            rt.DrawLine(Vector2 { X: ck_x - 3.6 * u, Y: mid_y + 0.2 * u }, Vector2 { X: ck_x - 0.8 * u, Y: mid_y + 3.2 * u }, br, 1.6 * u, None);
                            rt.DrawLine(Vector2 { X: ck_x - 0.8 * u, Y: mid_y + 3.2 * u }, Vector2 { X: ck_x + 4.0 * u, Y: mid_y - 2.8 * u }, br, 1.6 * u, None);
                        }
                    }
                }

                ControlCenterPage::Audio => {
                    draw_subpage_header("Sound", None, None);
                    draw_subpage_footer(
                        TopBarPopoverHit::OpenSoundSettings,
                        if info.audio_mixer_tab { "Windows volume mixer ›" } else { "More sound settings ›" },
                    );
                    let y0 = pr.top + 12.0 * u;
                    let foot_y0 = pr.bottom - 46.0 * u;
                    let seg_w = 74.0 * u;
                    let seg_r = D2D_RECT_F {
                        left: ir - seg_w * 2.0 - 4.0 * u,
                        top: y0 + 2.0 * u,
                        right: ir,
                        bottom: y0 + 30.0 * u,
                    };
                    draw_glass_module(seg_r, false, 10.0 * u, None);
                    let dev_r = D2D_RECT_F { left: seg_r.left + 2.0 * u, top: seg_r.top + 2.0 * u, right: seg_r.left + seg_w, bottom: seg_r.bottom - 2.0 * u };
                    let mix_r = D2D_RECT_F { left: seg_r.left + seg_w + 2.0 * u, top: seg_r.top + 2.0 * u, right: seg_r.right - 2.0 * u, bottom: seg_r.bottom - 2.0 * u };
                    for (sr, lbl, active, hit_id) in [
                        (dev_r, "Devices", !info.audio_mixer_tab, TopBarPopoverHit::AudioTabDevices),
                        (mix_r, "Mixer", info.audio_mixer_tab, TopBarPopoverHit::AudioTabMixer),
                    ] {
                        let hov = info.hovered == Some(hit_id);
                        if active {
                            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.92));
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sr, radiusX: 8.0 * u, radiusY: 8.0 * u }, br);
                            br.SetColor(&rgba(255, 255, 255, 0.98));
                        } else {
                            if hov {
                                br.SetColor(&card_hov);
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sr, radiusX: 8.0 * u, radiusY: 8.0 * u }, br);
                            }
                            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.86));
                        }
                        draw_d2d_text(rt, lbl, if active { tf_bold } else { tf_reg }, &sr, br);
                    }
                    if !info.audio_mixer_tab && info.app_sessions.iter().any(|s| s.active_sound) {
                        br.SetColor(&rgba(48, 206, 114, 0.96));
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mix_r.right - 8.5 * u, Y: mix_r.top + 6.5 * u }, radiusX: 2.5 * u, radiusY: 2.5 * u }, br);
                    }
                    let list_y = y0 + 44.0 * u;
                    let row_h = 47.0 * u;
                    let row_gap = 5.0 * u;
                    if info.audio_mixer_tab {
                        // Dedicated Microphone Input Card (cleanly separated from Output volume!)
                        let mic_card_h = 46.0 * u;
                        let mcard = D2D_RECT_F { left: ix, top: list_y, right: ir, bottom: list_y + mic_card_h };
                        let m_hov = info.hovered == Some(TopBarPopoverHit::ToggleMicMute);
                        if info.mic_muted {
                            let rr = D2D1_ROUNDED_RECT { rect: mcard, radiusX: 11.0 * u, radiusY: 11.0 * u };
                            br.SetColor(&rgba(246, 86, 88, if is_light { if m_hov { 0.20 } else { 0.13 } } else { if m_hov { 0.28 } else { 0.19 } }));
                            rt.FillRoundedRectangle(&rr, br);
                            br.SetColor(&rgba(246, 86, 88, 0.68));
                            rt.DrawRoundedRectangle(&rr, br, 1.05 * u, None);
                        } else {
                            draw_glass_module(mcard, m_hov, 11.0 * u, None);
                        }
                        let mcx = ix + 24.0 * u;
                        let mcy = (mcard.top + mcard.bottom) * 0.5;
                        br.SetColor(&if info.mic_muted {
                            rgba(246, 86, 88, 0.94)
                        } else {
                            rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.94)
                        });
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: 12.0 * u, radiusY: 12.0 * u }, br);
                        br.SetColor(&rgba(255, 255, 255, 0.98));
                        rt.DrawRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: mcx - 2.4 * u, top: mcy - 5.2 * u, right: mcx + 2.4 * u, bottom: mcy + 1.2 * u },
                                radiusX: 2.3 * u,
                                radiusY: 2.3 * u,
                            },
                            br,
                            1.25 * u,
                            None,
                        );
                        rt.DrawLine(Vector2 { X: mcx, Y: mcy + 2.4 * u }, Vector2 { X: mcx, Y: mcy + 5.2 * u }, br, 1.25 * u, None);
                        rt.DrawLine(Vector2 { X: mcx - 2.8 * u, Y: mcy + 5.2 * u }, Vector2 { X: mcx + 2.8 * u, Y: mcy + 5.2 * u }, br, 1.25 * u, None);
                        if info.mic_muted {
                            rt.DrawLine(Vector2 { X: mcx - 5.2 * u, Y: mcy - 5.2 * u }, Vector2 { X: mcx + 5.2 * u, Y: mcy + 5.2 * u }, br, 1.45 * u, None);
                        }
                        let mic_title = if info.mic_name.trim().is_empty() { "Microphone" } else { info.mic_name.trim() };
                        let disp_mic = if mic_title.chars().count() > 24 {
                            mic_title.chars().take(23).collect::<String>() + "…"
                        } else {
                            mic_title.to_string()
                        };
                        br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                        draw_d2d_text(rt, &disp_mic, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: mcard.top + 5.0 * u, right: ir - 62.0 * u, bottom: mcy + 1.0 * u }, br);
                        br.SetColor(&if info.mic_muted { rgba(246, 94, 96, 0.96) } else { rgba(48, 206, 114, 0.96) });
                        draw_d2d_text(
                            rt,
                            if info.mic_muted { "Input • Muted" } else { "Input • Live" },
                            tf_left,
                            &D2D_RECT_F { left: ix + 45.0 * u, top: mcy - 1.0 * u, right: ir - 62.0 * u, bottom: mcard.bottom - 5.0 * u },
                            br,
                        );
                        let sw_r = D2D_RECT_F { left: ir - 52.0 * u, top: mcy - 10.5 * u, right: ir - 10.0 * u, bottom: mcy + 10.5 * u };
                        let srad = 10.5 * u;
                        let mic_live = !info.mic_muted;
                        br.SetColor(&if mic_live {
                            rgba(48, 206, 114, 0.94)
                        } else if is_light {
                            rgba(0, 0, 0, 0.16)
                        } else {
                            rgba(255, 255, 255, 0.18)
                        });
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sw_r, radiusX: srad, radiusY: srad }, br);
                        let kcx = if mic_live { sw_r.right - srad } else { sw_r.left + srad };
                        br.SetColor(&rgba(255, 255, 255, 0.98));
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: kcx, Y: mcy }, radiusX: srad - 2.5 * u, radiusY: srad - 2.5 * u }, br);

                        let apps_y = list_y + mic_card_h + 7.0 * u;
                        if info.app_sessions.is_empty() {
                            let empty_r = D2D_RECT_F { left: ix, top: apps_y + 10.0 * u, right: ir, bottom: apps_y + 84.0 * u };
                            draw_glass_module(empty_r, false, 12.0 * u, None);
                            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
                            draw_d2d_text(rt, "No apps playing audio right now", tf_bold, &D2D_RECT_F { left: ix + 12.0 * u, top: empty_r.top + 14.0 * u, right: ir - 12.0 * u, bottom: empty_r.top + 40.0 * u }, br);
                            br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
                            draw_d2d_text(rt, "Start audio in any app to control its volume here", tf_reg, &D2D_RECT_F { left: ix + 12.0 * u, top: empty_r.top + 40.0 * u, right: ir - 12.0 * u, bottom: empty_r.bottom - 10.0 * u }, br);
                        } else {
                            let mrow_h = 56.0 * u;
                            let mrow_gap = 6.0 * u;
                            let start = info.cc_scroll.min(info.app_sessions.len().saturating_sub(1));
                            for (vi, sess) in info.app_sessions.iter().skip(start).take(3).enumerate() {
                                let ry = apps_y + (vi as f32) * (mrow_h + mrow_gap);
                                let rcard = D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + mrow_h };
                                draw_glass_module(
                                    rcard,
                                    false,
                                    11.0 * u,
                                    if sess.active_sound && !sess.muted {
                                        Some(rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.45))
                                    } else {
                                        None
                                    },
                                );
                                let name_x = if sess.active_sound { ix + 24.0 * u } else { ix + 12.0 * u };
                                if sess.active_sound {
                                    br.SetColor(&rgba(48, 206, 114, 0.96));
                                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ix + 15.0 * u, Y: ry + 14.0 * u }, radiusX: 3.0 * u, radiusY: 3.0 * u }, br);
                                }
                                let disp_n = if sess.name.chars().count() > 26 {
                                    sess.name.chars().take(25).collect::<String>() + "…"
                                } else {
                                    sess.name.clone()
                                };
                                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
                                draw_d2d_text(rt, &disp_n, tf_left, &D2D_RECT_F { left: name_x, top: ry + 4.0 * u, right: ir - 56.0 * u, bottom: ry + 24.0 * u }, br);
                                let pct_lbl = if sess.muted { "Muted".to_string() } else { format!("{}%", sess.vol_pct) };
                                br.SetColor(&if sess.muted { rgba(246, 94, 96, 0.96) } else { rgba(ink_m.0, ink_m.1, ink_m.2, 0.92) });
                                draw_d2d_text(rt, &pct_lbl, tf_bold, &D2D_RECT_F { left: ir - 54.0 * u, top: ry + 4.0 * u, right: ir - 10.0 * u, bottom: ry + 24.0 * u }, br);

                                let mute_r = D2D_RECT_F { left: ix + 8.0 * u, top: ry + 26.0 * u, right: ix + 32.0 * u, bottom: ry + 50.0 * u };
                                let mcx = (mute_r.left + mute_r.right) * 0.5;
                                let mcy = (mute_r.top + mute_r.bottom) * 0.5;
                                if info.hovered == Some(TopBarPopoverHit::AppMuteRow(vi)) {
                                    br.SetColor(&card_hov);
                                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mcx, Y: mcy }, radiusX: 11.0 * u, radiusY: 11.0 * u }, br);
                                }
                                br.SetColor(&if sess.muted { rgba(246, 94, 96, 0.96) } else { rgba(ink.0, ink.1, ink.2, 0.90) });
                                rt.FillRoundedRectangle(
                                    &D2D1_ROUNDED_RECT {
                                        rect: D2D_RECT_F { left: mcx - 4.8 * u, top: mcy - 2.2 * u, right: mcx - 1.2 * u, bottom: mcy + 2.2 * u },
                                        radiusX: 0.7 * u,
                                        radiusY: 0.7 * u,
                                    },
                                    br,
                                );
                                rt.FillRoundedRectangle(
                                    &D2D1_ROUNDED_RECT {
                                        rect: D2D_RECT_F { left: mcx - 1.6 * u, top: mcy - 4.4 * u, right: mcx + 2.2 * u, bottom: mcy + 4.4 * u },
                                        radiusX: 1.0 * u,
                                        radiusY: 1.0 * u,
                                    },
                                    br,
                                );
                                if sess.muted {
                                    rt.DrawLine(Vector2 { X: mcx + 3.0 * u, Y: mcy - 2.6 * u }, Vector2 { X: mcx + 6.6 * u, Y: mcy + 2.6 * u }, br, 1.3 * u, None);
                                    rt.DrawLine(Vector2 { X: mcx + 6.6 * u, Y: mcy - 2.6 * u }, Vector2 { X: mcx + 3.0 * u, Y: mcy + 2.6 * u }, br, 1.3 * u, None);
                                }

                                let tr = D2D_RECT_F { left: ix + 38.0 * u, top: ry + 29.0 * u, right: ir - 12.0 * u, bottom: ry + 47.0 * u };
                                let tr_h = tr.bottom - tr.top;
                                let tr_rad = tr_h * 0.5;
                                br.SetColor(&if is_light { rgba(0, 0, 0, 0.11) } else { rgba(255, 255, 255, 0.14) });
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: tr, radiusX: tr_rad, radiusY: tr_rad }, br);
                                let frac = if sess.muted { 0.0 } else { (sess.vol_pct as f32 / 100.0).clamp(0.0, 1.0) };
                                let fill_w = (tr_h + (tr.right - tr.left - tr_h) * frac).clamp(tr_h, tr.right - tr.left);
                                let fr = D2D_RECT_F { left: tr.left, top: tr.top, right: tr.left + fill_w, bottom: tr.bottom };
                                if let Some(vg) = create_grad(
                                    rt,
                                    Vector2 { X: fr.left, Y: fr.top },
                                    Vector2 { X: fr.right, Y: fr.top },
                                    &[
                                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.85) },
                                        D2D1_GRADIENT_STOP { position: 1.0, color: if is_light { rgba(255, 255, 255, 0.98) } else { rgba(244, 249, 255, 0.96) } },
                                    ],
                                ) {
                                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: fr, radiusX: tr_rad, radiusY: tr_rad }, &vg);
                                }
                                let knob_cx = fr.right - tr_rad;
                                let knob_cy = (tr.top + tr.bottom) * 0.5;
                                br.SetColor(&rgba(255, 255, 255, 0.98));
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: knob_cx, Y: knob_cy }, radiusX: tr_rad - 1.4 * u, radiusY: tr_rad - 1.4 * u }, br);
                                br.SetColor(&rgba(0, 0, 0, 0.16));
                                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: knob_cx, Y: knob_cy }, radiusX: tr_rad - 1.4 * u, radiusY: tr_rad - 1.4 * u }, br, 0.85 * u, None);
                            }
                        }
                    } else if info.audio_outputs.is_empty() {
                        let empty_r = D2D_RECT_F { left: ix, top: list_y + 14.0 * u, right: ir, bottom: list_y + 78.0 * u };
                        draw_glass_module(empty_r, false, 12.0 * u, None);
                        br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.90));
                        draw_d2d_text(rt, "Loading Windows audio devices…", tf_reg, &empty_r, br);
                    } else {
                        let start = info.cc_scroll.min(info.audio_outputs.len().saturating_sub(1));
                        for (vi, dev) in info.audio_outputs.iter().skip(start).take(5).enumerate() {
                            let ry = list_y + (vi as f32) * (row_h + row_gap);
                            let rcard = D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h };
                            let hov = info.hovered == Some(TopBarPopoverHit::AudioOutputRow(vi));
                            if dev.is_default {
                                let rr = D2D1_ROUNDED_RECT { rect: rcard, radiusX: 11.0 * u, radiusY: 11.0 * u };
                                br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if is_light { if hov { 0.20 } else { 0.14 } } else { if hov { 0.30 } else { 0.22 } }));
                                rt.FillRoundedRectangle(&rr, br);
                                br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.72));
                                rt.DrawRoundedRectangle(&rr, br, 1.1 * u, None);
                            } else {
                                draw_glass_module(rcard, hov, 11.0 * u, None);
                            }
                            let bcx = ix + 24.0 * u;
                            let bcy = (rcard.top + rcard.bottom) * 0.5;
                            br.SetColor(&if dev.is_default {
                                rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96)
                            } else {
                                rgba(128, 136, 148, if is_light { 0.18 } else { 0.26 })
                            });
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 12.0 * u, radiusY: 12.0 * u }, br);
                            draw_bt_kind_glyph(
                                crate::system_media::BtDeviceKind::Audio,
                                bcx,
                                bcy,
                                if dev.is_default { rgba(255, 255, 255, 0.98) } else { rgba(ink.0, ink.1, ink.2, 0.90) },
                            );
                            let disp_n = if dev.name.chars().count() > 30 {
                                dev.name.chars().take(29).collect::<String>() + "…"
                            } else {
                                dev.name.clone()
                            };
                            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                            draw_d2d_text(rt, &disp_n, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: rcard.top + 5.0 * u, right: ir - 34.0 * u, bottom: bcy + 1.0 * u }, br);
                            br.SetColor(&if dev.is_default { rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96) } else { rgba(ink_m.0, ink_m.1, ink_m.2, 0.85) });
                            draw_d2d_text(rt, if dev.is_default { "Active Output" } else { "Click to switch" }, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: bcy - 1.0 * u, right: ir - 34.0 * u, bottom: rcard.bottom - 5.0 * u }, br);
                            let rx = ir - 18.0 * u;
                            if dev.is_default {
                                br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.98));
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rx, Y: bcy }, radiusX: 6.5 * u, radiusY: 6.5 * u }, br);
                            } else {
                                br.SetColor(&card_rim);
                                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rx, Y: bcy }, radiusX: 6.5 * u, radiusY: 6.5 * u }, br, 1.2 * u, None);
                            }
                        }
                    }
                    // Pinned Master Volume Slider
                    let sy0 = foot_y0 - 64.0 * u;
                    let sh = 56.0 * u;
                    draw_glass_module(D2D_RECT_F { left: ix, top: sy0, right: ir, bottom: sy0 + sh }, false, 12.0 * u, None);
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
                    draw_d2d_text(rt, "Master", tf_left, &D2D_RECT_F { left: ix + 12.0 * u, top: sy0 + 5.0 * u, right: ix + 120.0 * u, bottom: sy0 + 23.0 * u }, br);
                    let vol_lbl = if info.vol_muted { "Muted".to_string() } else { format!("{}%", info.vol_pct) };
                    br.SetColor(&if info.vol_muted { rgba(246, 94, 96, 0.96) } else { rgba(ink_m.0, ink_m.1, ink_m.2, 0.92) });
                    draw_d2d_text(rt, &vol_lbl, tf_bold, &D2D_RECT_F { left: ir - 52.0 * u, top: sy0 + 5.0 * u, right: ir - 8.0 * u, bottom: sy0 + 23.0 * u }, br);
                    draw_sound_slider_inner(
                        D2D_RECT_F { left: ix + 8.0 * u, top: sy0 + 23.0 * u, right: ix + 34.0 * u, bottom: sy0 + 49.0 * u },
                        layout.vol_track_r,
                    );
                }

                ControlCenterPage::Cast => {
                    draw_subpage_header("Cast & Wireless", Some(TopBarPopoverHit::BtRefresh), None);
                    draw_subpage_footer(TopBarPopoverHit::CastScanSystem, "Find Miracast wireless displays ›");
                    let y0 = pr.top + 12.0 * u;
                    let foot_y0 = pr.bottom - 46.0 * u;
                    let list_y = y0 + 46.0 * u;
                    let row_h = 49.0 * u;
                    let row_gap = 6.0 * u;
                    let wireless_audio: Vec<&crate::system_media::BtDeviceItem> = info
                        .bt_devices
                        .iter()
                        .filter(|d| d.kind == crate::system_media::BtDeviceKind::Audio)
                        .collect();
                    if wireless_audio.is_empty() {
                        let empty_r = D2D_RECT_F { left: ix, top: list_y + 10.0 * u, right: ir, bottom: list_y + 84.0 * u };
                        draw_glass_module(empty_r, false, 12.0 * u, None);
                        br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
                        draw_d2d_text(rt, "No paired wireless receivers", tf_bold, &D2D_RECT_F { left: ix + 12.0 * u, top: empty_r.top + 14.0 * u, right: ir - 12.0 * u, bottom: empty_r.top + 40.0 * u }, br);
                        br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
                        draw_d2d_text(rt, "Project to a monitor or scan Miracast below", tf_reg, &D2D_RECT_F { left: ix + 12.0 * u, top: empty_r.top + 40.0 * u, right: ir - 12.0 * u, bottom: empty_r.bottom - 10.0 * u }, br);
                    } else {
                        for (vi, dev) in wireless_audio.iter().take(4).enumerate() {
                            let ry = list_y + (vi as f32) * (row_h + row_gap);
                            let rcard = D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h };
                            let hov = info.hovered == Some(TopBarPopoverHit::BtRowAction(vi));
                            draw_glass_module(rcard, hov, 11.0 * u, if dev.connected { Some(rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.72)) } else { None });
                            let bcx = ix + 24.0 * u;
                            let bcy = (rcard.top + rcard.bottom) * 0.5;
                            br.SetColor(&if dev.connected { rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96) } else { rgba(128, 136, 148, 0.24) });
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 12.5 * u, radiusY: 12.5 * u }, br);
                            draw_bt_kind_glyph(dev.kind, bcx, bcy, if dev.connected { rgba(255, 255, 255, 0.98) } else { rgba(ink.0, ink.1, ink.2, 0.90) });
                            let disp_n = if dev.name.chars().count() > 21 { dev.name.chars().take(20).collect::<String>() + "…" } else { dev.name.clone() };
                            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                            draw_d2d_text(rt, &disp_n, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: rcard.top + 6.0 * u, right: ir - 96.0 * u, bottom: bcy + 1.0 * u }, br);
                            br.SetColor(&if dev.connected { rgba(48, 206, 114, 0.96) } else { rgba(ink_m.0, ink_m.1, ink_m.2, 0.86) });
                            draw_d2d_text(rt, if dev.connected { "Connected • Wireless Audio" } else { "Wireless Audio Receiver" }, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: bcy - 1.0 * u, right: ir - 96.0 * u, bottom: rcard.bottom - 5.0 * u }, br);
                            let act_r = D2D_RECT_F { left: ir - 90.0 * u, top: rcard.top + 10.0 * u, right: ir - 8.0 * u, bottom: rcard.bottom - 10.0 * u };
                            let act_rr = D2D1_ROUNDED_RECT { rect: act_r, radiusX: 8.0 * u, radiusY: 8.0 * u };
                            br.SetColor(&if dev.connected { if hov { card_hov } else { card_bg } } else { rgba(pop_accent.0, pop_accent.1, pop_accent.2, if hov { 1.0 } else { 0.88 }) });
                            rt.FillRoundedRectangle(&act_rr, br);
                            br.SetColor(&if dev.connected { rgba(ink.0, ink.1, ink.2, 0.94) } else { rgba(255, 255, 255, 0.98) });
                            draw_d2d_text(rt, if dev.connected { "Disconnect" } else { "Connect" }, tf_bold, &act_r, br);
                        }
                    }
                    let proj_r = D2D_RECT_F { left: ix, top: foot_y0 - 56.0 * u, right: ir, bottom: foot_y0 - 8.0 * u };
                    draw_glass_module(proj_r, info.hovered == Some(TopBarPopoverHit::OpenProject), 12.0 * u, None);
                    let pcy = (proj_r.top + proj_r.bottom) * 0.5;
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
                    draw_d2d_text(rt, "Project to External Display", tf_left, &D2D_RECT_F { left: ix + 14.0 * u, top: proj_r.top + 6.0 * u, right: ir - 26.0 * u, bottom: pcy + 1.0 * u }, br);
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
                    draw_d2d_text(rt, "Switch PC only, Duplicate, Extend or Second screen", tf_left, &D2D_RECT_F { left: ix + 14.0 * u, top: pcy - 1.0 * u, right: ir - 26.0 * u, bottom: proj_r.bottom - 5.0 * u }, br);
                    let pchx = ir - 14.0 * u;
                    br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.72));
                    rt.DrawLine(Vector2 { X: pchx - 2.2 * u, Y: pcy - 3.6 * u }, Vector2 { X: pchx + 1.4 * u, Y: pcy }, br, 1.3 * u, None);
                    rt.DrawLine(Vector2 { X: pchx + 1.4 * u, Y: pcy }, Vector2 { X: pchx - 2.2 * u, Y: pcy + 3.6 * u }, br, 1.3 * u, None);
                }

                ControlCenterPage::Accessibility => {
                    draw_subpage_header("Accessibility", None, None);
                    draw_subpage_footer(TopBarPopoverHit::OpenAccessibilitySettings, "More Accessibility settings ›");
                    let y0 = pr.top + 12.0 * u;
                    let list_y = y0 + 44.0 * u;
                    let row_h = 47.0 * u;
                    let row_gap = 6.0 * u;
                    let st = info.acc_state;
                    let items = [
                        (0u8, "Live Captions", "Transcribe spoken audio on screen", st.live_captions),
                        (1u8, "Magnifier", "Zoom in on parts of your screen", st.magnifier),
                        (2u8, "Color Filters", "Adjust colors for better visibility", st.color_filters),
                        (3u8, "Narrator", "Read text & controls aloud", st.narrator),
                        (4u8, "Mono Audio", "Combine left & right audio channels", st.mono_audio),
                        (5u8, "Sticky Keys", "Press modifier keys one at a time", st.sticky_keys),
                    ];
                    for (idx, title, sub, is_on) in items {
                        let ry = list_y + (idx as f32) * (row_h + row_gap);
                        let rcard = D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h };
                        let hov = info.hovered == Some(TopBarPopoverHit::AccessibilityRow(idx));
                        if is_on {
                            let rr = D2D1_ROUNDED_RECT { rect: rcard, radiusX: 11.0 * u, radiusY: 11.0 * u };
                            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if is_light { if hov { 0.20 } else { 0.14 } } else { if hov { 0.30 } else { 0.22 } }));
                            rt.FillRoundedRectangle(&rr, br);
                            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.72));
                            rt.DrawRoundedRectangle(&rr, br, 1.1 * u, None);
                        } else {
                            draw_glass_module(rcard, hov, 11.0 * u, None);
                        }
                        let bcy = (rcard.top + rcard.bottom) * 0.5;
                        br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                        draw_d2d_text(rt, title, tf_left, &D2D_RECT_F { left: ix + 14.0 * u, top: rcard.top + 5.0 * u, right: ir - 64.0 * u, bottom: bcy + 1.0 * u }, br);
                        br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
                        draw_d2d_text(rt, sub, tf_left, &D2D_RECT_F { left: ix + 14.0 * u, top: bcy - 1.0 * u, right: ir - 64.0 * u, bottom: rcard.bottom - 5.0 * u }, br);
                        let sw_r = D2D_RECT_F { left: ir - 52.0 * u, top: bcy - 11.0 * u, right: ir - 10.0 * u, bottom: bcy + 11.0 * u };
                        let srad = 11.0 * u;
                        br.SetColor(&if is_on {
                            rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.94)
                        } else if is_light {
                            rgba(0, 0, 0, 0.16)
                        } else {
                            rgba(255, 255, 255, 0.18)
                        });
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sw_r, radiusX: srad, radiusY: srad }, br);
                        let kcx = if is_on { sw_r.right - 11.0 * u } else { sw_r.left + 11.0 * u };
                        br.SetColor(&rgba(255, 255, 255, 0.98));
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: kcx, Y: bcy }, radiusX: 8.0 * u, radiusY: 8.0 * u }, br);
                    }
                }

                ControlCenterPage::Vpn => {
                    draw_subpage_header("VPN", Some(TopBarPopoverHit::VpnRefresh), None);
                    draw_subpage_footer(TopBarPopoverHit::OpenVpnSettings, "VPN settings ›");
                    let y0 = pr.top + 12.0 * u;
                    let foot_y0 = pr.bottom - 46.0 * u;
                    let list_y = y0 + 44.0 * u;
                    if info.vpn_profiles.is_empty() {
                        let empty_r = D2D_RECT_F { left: ix, top: list_y + 18.0 * u, right: ir, bottom: list_y + 98.0 * u };
                        draw_glass_module(empty_r, false, 12.0 * u, None);
                        br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
                        draw_d2d_text(rt, "No VPN profiles configured", tf_bold, &D2D_RECT_F { left: ix + 14.0 * u, top: empty_r.top + 16.0 * u, right: ir - 14.0 * u, bottom: empty_r.top + 42.0 * u }, br);
                        br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
                        draw_d2d_text(rt, "Add a Windows VPN connection in VPN settings below", tf_reg, &D2D_RECT_F { left: ix + 14.0 * u, top: empty_r.top + 42.0 * u, right: ir - 14.0 * u, bottom: empty_r.bottom - 12.0 * u }, br);
                    } else {
                        let row_h = 49.0 * u;
                        let row_gap = 5.0 * u;
                        let start = info.cc_scroll.min(info.vpn_profiles.len().saturating_sub(1));
                        for (vi, prof) in info.vpn_profiles.iter().skip(start).take(6).enumerate() {
                            let ry = list_y + (vi as f32) * (row_h + row_gap);
                            if ry + row_h > foot_y0 - 4.0 * u {
                                break;
                            }
                            let rcard = D2D_RECT_F { left: ix, top: ry, right: ir, bottom: ry + row_h };
                            let hov = info.hovered == Some(TopBarPopoverHit::VpnRowAction(vi));
                            let vc = (42u8, 198u8, 126u8);
                            if prof.connected {
                                let rr = D2D1_ROUNDED_RECT { rect: rcard, radiusX: 11.0 * u, radiusY: 11.0 * u };
                                br.SetColor(&rgba(vc.0, vc.1, vc.2, if is_light { if hov { 0.20 } else { 0.14 } } else { if hov { 0.30 } else { 0.22 } }));
                                rt.FillRoundedRectangle(&rr, br);
                                br.SetColor(&rgba(vc.0, vc.1, vc.2, 0.72));
                                rt.DrawRoundedRectangle(&rr, br, 1.1 * u, None);
                            } else {
                                draw_glass_module(rcard, hov, 11.0 * u, None);
                            }
                            let bcx = ix + 24.0 * u;
                            let bcy = (rcard.top + rcard.bottom) * 0.5;
                            br.SetColor(&if prof.connected {
                                rgba(vc.0, vc.1, vc.2, 0.96)
                            } else {
                                rgba(128, 136, 148, if is_light { 0.18 } else { 0.26 })
                            });
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 12.5 * u, radiusY: 12.5 * u }, br);
                            br.SetColor(&if prof.connected { rgba(255, 255, 255, 0.98) } else { rgba(ink.0, ink.1, ink.2, 0.90) });
                            if let Some(f) = d2d {
                                if let Ok(geo) = f.CreatePathGeometry() {
                                    if let Ok(sink) = geo.Open() {
                                        sink.BeginFigure(Vector2 { X: bcx, Y: bcy - 5.4 * u }, D2D1_FIGURE_BEGIN_HOLLOW);
                                        sink.AddLine(Vector2 { X: bcx + 4.8 * u, Y: bcy - 3.4 * u });
                                        sink.AddLine(Vector2 { X: bcx + 4.2 * u, Y: bcy + 1.4 * u });
                                        sink.AddLine(Vector2 { X: bcx, Y: bcy + 5.2 * u });
                                        sink.AddLine(Vector2 { X: bcx - 4.2 * u, Y: bcy + 1.4 * u });
                                        sink.AddLine(Vector2 { X: bcx - 4.8 * u, Y: bcy - 3.4 * u });
                                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                        let _ = sink.Close();
                                        rt.DrawGeometry(&geo, br, 1.3 * u, None);
                                    }
                                }
                            }
                            let disp_n = if prof.name.chars().count() > 21 {
                                prof.name.chars().take(20).collect::<String>() + "…"
                            } else {
                                prof.name.clone()
                            };
                            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
                            draw_d2d_text(rt, &disp_n, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: rcard.top + 6.0 * u, right: ir - 96.0 * u, bottom: bcy + 1.0 * u }, br);
                            br.SetColor(&if prof.connected { rgba(vc.0, vc.1, vc.2, 0.96) } else { rgba(ink_m.0, ink_m.1, ink_m.2, 0.86) });
                            draw_d2d_text(rt, if prof.connected { "Connected • Protected" } else { "Windows VPN" }, tf_left, &D2D_RECT_F { left: ix + 45.0 * u, top: bcy - 1.0 * u, right: ir - 96.0 * u, bottom: rcard.bottom - 5.0 * u }, br);

                            let act_r = D2D_RECT_F { left: ir - 90.0 * u, top: rcard.top + 10.0 * u, right: ir - 8.0 * u, bottom: rcard.bottom - 10.0 * u };
                            let act_rr = D2D1_ROUNDED_RECT { rect: act_r, radiusX: 8.0 * u, radiusY: 8.0 * u };
                            if prof.connected {
                                br.SetColor(&if hov { card_hov } else { card_bg });
                                rt.FillRoundedRectangle(&act_rr, br);
                                br.SetColor(&card_rim);
                                rt.DrawRoundedRectangle(&act_rr, br, 0.9 * u, None);
                                br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.95));
                                draw_d2d_text(rt, "Disconnect", tf_reg, &act_r, br);
                            } else {
                                br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, if hov { 1.0 } else { 0.88 }));
                                rt.FillRoundedRectangle(&act_rr, br);
                                br.SetColor(&rgba(255, 255, 255, 0.98));
                                draw_d2d_text(rt, "Connect", tf_bold, &act_r, br);
                            }
                        }
                    }
                }
            }
        }

        TopBarPopoverKind::Volume => {
            let hy0 = pr.top + 12.0 * u;
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
            draw_d2d_text(rt, "Sound Output", tf_left, &D2D_RECT_F { left: ix + 2.0 * u, top: hy0, right: ir - 64.0 * u, bottom: hy0 + 24.0 * u }, br);
            let vol_lbl = if info.vol_muted { "Muted".to_string() } else { format!("{}%", info.vol_pct) };
            br.SetColor(&if info.vol_muted { rgba(246, 94, 96, 0.96) } else { rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96) });
            draw_d2d_text(rt, &vol_lbl, tf_bold, &D2D_RECT_F { left: ir - 62.0 * u, top: hy0, right: ir, bottom: hy0 + 24.0 * u }, br);

            let sy0 = pr.top + 42.0 * u;
            draw_glass_module(D2D_RECT_F { left: ix, top: sy0, right: ir, bottom: sy0 + 38.0 * u }, false, 11.0 * u, None);
            draw_sound_slider_inner(
                D2D_RECT_F { left: ix + 6.0 * u, top: sy0 + 6.0 * u, right: ix + 32.0 * u, bottom: sy0 + 32.0 * u },
                layout.vol_track_r,
            );

            // Quick volume preset pills
            let py0 = sy0 + 46.0 * u;
            let py1 = py0 + 28.0 * u;
            let presets = [(0u8, "Mute"), (25, "25%"), (50, "50%"), (75, "75%"), (100, "100%")];
            let gap = 5.0 * u;
            let pw = (iw - gap * 4.0) / 5.0;
            for (i, (val, lbl)) in presets.into_iter().enumerate() {
                let x0 = ix + (i as f32) * (pw + gap);
                let pr_b = D2D_RECT_F { left: x0, top: py0, right: x0 + pw, bottom: py1 };
                let act = (val == 0 && info.vol_muted) || (!info.vol_muted && (info.vol_pct as i32 - val as i32).abs() <= 3);
                let hov = info.hovered == Some(TopBarPopoverHit::VolumePreset(val));
                if act {
                    br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.92));
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: pr_b, radiusX: 8.0 * u, radiusY: 8.0 * u }, br);
                    br.SetColor(&rgba(255, 255, 255, 0.98));
                } else {
                    draw_glass_module(pr_b, hov, 8.0 * u, None);
                    br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
                }
                draw_d2d_text(rt, lbl, tf_reg, &pr_b, br);
            }

            let by1 = pr.bottom - 12.0 * u;
            let by0 = by1 - 34.0 * u;
            let sbtn = D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by1 };
            draw_glass_module(sbtn, info.hovered == Some(TopBarPopoverHit::OpenSoundSettings), 10.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
            draw_d2d_text(rt, "Sound & Output Devices →", tf_bold, &sbtn, br);
        }

        TopBarPopoverKind::Wifi => {
            let hy0 = pr.top + 12.0 * u;
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
            draw_d2d_text(rt, "Wi-Fi", tf_left, &D2D_RECT_F { left: ix + 2.0 * u, top: hy0, right: ir - 98.0 * u, bottom: hy0 + 24.0 * u }, br);
            let st_txt = if info.wifi_on { "Connected" } else { "Off" };
            let st_r = D2D_RECT_F { left: ir - 92.0 * u, top: hy0 + 1.0 * u, right: ir, bottom: hy0 + 23.0 * u };
            let st_hov = info.hovered == Some(TopBarPopoverHit::ToggleWifi);
            let st_fill = if info.wifi_on {
                rgba(22, 163, 74, if st_hov { 0.92 } else { 0.78 })
            } else {
                rgba(100, 110, 126, if st_hov { 0.85 } else { 0.68 })
            };
            br.SetColor(&st_fill);
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: st_r, radiusX: 10.0 * u, radiusY: 10.0 * u }, br);
            br.SetColor(&rgba(255, 255, 255, if st_hov { 0.75 } else { 0.35 }));
            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: st_r, radiusX: 10.0 * u, radiusY: 10.0 * u }, br, 0.9 * u, None);
            br.SetColor(&rgba(255, 255, 255, 0.98));
            draw_d2d_text(rt, st_txt, tf_bold, &st_r, br);

            // Active Network Showcase Card
            let cy0 = pr.top + 44.0 * u;
            let cy1 = cy0 + 62.0 * u;
            let ncard = D2D_RECT_F { left: ix, top: cy0, right: ir, bottom: cy1 };
            draw_glass_module(ncard, info.hovered == Some(TopBarPopoverHit::WifiRow), 12.0 * u, Some(rgba(52, 142, 255, 0.48)));
            let bcx = ncard.left + 26.0 * u;
            let bcy = (ncard.top + ncard.bottom) * 0.5;
            br.SetColor(&if info.wifi_on { rgba(52, 142, 255, 0.96) } else { rgba(128, 136, 148, 0.40) });
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: 16.0 * u, radiusY: 16.0 * u }, br);
            br.SetColor(&rgba(255, 255, 255, 0.98));
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy + 4.8 * u }, radiusX: 1.7 * u, radiusY: 1.7 * u }, br);
            if let Some(f) = d2d {
                let active_arcs = if !info.wifi_on { 0 } else if info.wifi_signal >= 70 { 3 } else if info.wifi_signal >= 35 { 2 } else { 1 };
                for (ai, rad_w) in [4.5f32, 7.6, 10.6].into_iter().enumerate() {
                    let rw = rad_w * u;
                    if let Ok(ag) = f.CreatePathGeometry() {
                        if let Ok(sink) = ag.Open() {
                            sink.BeginFigure(Vector2 { X: bcx - rw * 0.72, Y: bcy + 4.8 * u - rw * 0.68 }, D2D1_FIGURE_BEGIN_HOLLOW);
                            sink.AddArc(&D2D1_ARC_SEGMENT {
                                point: Vector2 { X: bcx + rw * 0.72, Y: bcy + 4.8 * u - rw * 0.68 },
                                size: D2D_SIZE_F { width: rw, height: rw },
                                rotationAngle: 0.0,
                                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                                arcSize: D2D1_ARC_SIZE_SMALL,
                            });
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            let _ = sink.Close();
                            br.SetColor(&rgba(255, 255, 255, if ai < active_arcs { 0.96 } else { 0.30 }));
                            rt.DrawGeometry(&ag, br, 1.5 * u, None);
                        }
                    }
                }
            }
            let ssid = if info.wifi_name.trim().is_empty() { "No Network" } else { info.wifi_name.trim() };
            let sig_lbl = if info.wifi_on { format!("Signal strength {}%", info.wifi_signal) } else { "Not connected".to_string() };
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
            draw_d2d_text(rt, ssid, tf_left, &D2D_RECT_F { left: ncard.left + 52.0 * u, top: ncard.top + 10.0 * u, right: ncard.right - 10.0 * u, bottom: bcy + 2.0 * u }, br);
            br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.88));
            draw_d2d_text(rt, &sig_lbl, tf_left, &D2D_RECT_F { left: ncard.left + 52.0 * u, top: bcy, right: ncard.right - 10.0 * u, bottom: ncard.bottom - 10.0 * u }, br);

            let by0 = cy1 + 10.0 * u;
            let by1 = by0 + 32.0 * u;
            let b1 = D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by1 };
            draw_glass_module(b1, info.hovered == Some(TopBarPopoverHit::WifiRow), 10.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
            draw_d2d_text(rt, "Choose Network…", tf_bold, &b1, br);

            let sy0 = by1 + 8.0 * u;
            let sy1 = (pr.bottom - 10.0 * u).max(sy0 + 28.0 * u);
            let b2 = D2D_RECT_F { left: ix, top: sy0, right: ir, bottom: sy1 };
            draw_glass_module(b2, info.hovered == Some(TopBarPopoverHit::OpenWifiSettings), 10.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
            draw_d2d_text(rt, "Wi-Fi Settings →", tf_bold, &b2, br);
        }

        TopBarPopoverKind::Battery => {
            let hy0 = pr.top + 12.0 * u;
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
            draw_d2d_text(rt, "Battery", tf_left, &D2D_RECT_F { left: ix + 2.0 * u, top: hy0, right: ir - 70.0 * u, bottom: hy0 + 24.0 * u }, br);
            let pct_val = info.bat_pct.unwrap_or(100);
            let pct_lbl = format!("{}%", pct_val);
            br.SetColor(&if info.bat_charging { rgba(52, 212, 108, 0.98) } else if pct_val <= 20 { rgba(246, 86, 86, 0.98) } else { rgba(ink.0, ink.1, ink.2, 0.98) });
            draw_d2d_text(rt, &pct_lbl, tf_bold, &D2D_RECT_F { left: ir - 64.0 * u, top: hy0, right: ir, bottom: hy0 + 24.0 * u }, br);

            let cy0 = pr.top + 44.0 * u;
            let cy1 = cy0 + 80.0 * u;
            let bcard = D2D_RECT_F { left: ix, top: cy0, right: ir, bottom: cy1 };
            draw_glass_module(bcard, false, 12.0 * u, None);
            let mode_str = if info.bat_charging {
                "Power Source: Power Adapter • Charging"
            } else if info.bat_saver {
                "Power Source: Battery • Energy Saver On"
            } else {
                "Power Source: Battery"
            };
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.92));
            draw_d2d_text(rt, mode_str, tf_left, &D2D_RECT_F { left: bcard.left + 12.0 * u, top: bcard.top + 12.0 * u, right: bcard.right - 12.0 * u, bottom: bcard.top + 34.0 * u }, br);
            let sub_str = if pct_val >= 98 && info.bat_charging {
                "Fully Charged"
            } else if info.bat_charging {
                "Charging smoothly"
            } else {
                "Normal performance profile"
            };
            br.SetColor(&rgba(ink_m.0, ink_m.1, ink_m.2, 0.86));
            draw_d2d_text(rt, sub_str, tf_left, &D2D_RECT_F { left: bcard.left + 12.0 * u, top: bcard.top + 32.0 * u, right: bcard.right - 12.0 * u, bottom: bcard.top + 52.0 * u }, br);

            let bar_r = D2D_RECT_F { left: bcard.left + 12.0 * u, top: bcard.bottom - 20.0 * u, right: bcard.right - 12.0 * u, bottom: bcard.bottom - 10.0 * u };
            br.SetColor(&if is_light { rgba(0, 0, 0, 0.12) } else { rgba(255, 255, 255, 0.14) });
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar_r, radiusX: 5.0 * u, radiusY: 5.0 * u }, br);
            let bp = (pct_val as f32 / 100.0).clamp(0.05, 1.0);
            let bcol = if info.bat_charging { rgba(52, 212, 108, 0.96) } else if pct_val <= 20 { rgba(246, 86, 86, 0.96) } else { rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.96) };
            br.SetColor(&bcol);
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: bar_r.left, top: bar_r.top, right: bar_r.left + (bar_r.right - bar_r.left) * bp, bottom: bar_r.bottom },
                    radiusX: 5.0 * u,
                    radiusY: 5.0 * u,
                },
                br,
            );

            let by1 = pr.bottom - 12.0 * u;
            let by0 = by1 - 36.0 * u;
            let sbtn = D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by1 };
            draw_glass_module(sbtn, info.hovered == Some(TopBarPopoverHit::BatteryRow), 10.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
            draw_d2d_text(rt, "Battery & Power Settings →", tf_bold, &sbtn, br);
        }

        TopBarPopoverKind::ClockCalendar => {
            // Luminous Clock & Date Header Card
            let hdr_r = D2D_RECT_F { left: ix, top: pr.top + 12.0 * u, right: ir, bottom: pr.top + 58.0 * u };
            draw_glass_module(hdr_r, false, 11.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.98));
            draw_d2d_text(rt, info.time_big, tf_bold, &D2D_RECT_F { left: hdr_r.left + 8.0 * u, top: hdr_r.top + 4.0 * u, right: hdr_r.right - 8.0 * u, bottom: hdr_r.top + 27.0 * u }, br);
            br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.94));
            draw_d2d_text(rt, info.date_full, tf_reg, &D2D_RECT_F { left: hdr_r.left + 8.0 * u, top: hdr_r.top + 25.0 * u, right: hdr_r.right - 8.0 * u, bottom: hdr_r.bottom - 3.0 * u }, br);

            // Interactive Month Navigation Bar: [◀]  Month Year (click for Today)  [▶]
            let nav_y0 = pr.top + 66.0 * u;
            let nav_y1 = nav_y0 + 24.0 * u;
            let prev_r = D2D_RECT_F { left: ix, top: nav_y0, right: ix + 28.0 * u, bottom: nav_y1 };
            let mid_r = D2D_RECT_F { left: ix + 34.0 * u, top: nav_y0, right: ir - 34.0 * u, bottom: nav_y1 };
            let next_r = D2D_RECT_F { left: ir - 28.0 * u, top: nav_y0, right: ir, bottom: nav_y1 };
            draw_glass_module(prev_r, info.hovered == Some(TopBarPopoverHit::CalPrevMonth), 7.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
            draw_d2d_text(rt, "◀", tf_reg, &prev_r, br);
            draw_glass_module(mid_r, info.hovered == Some(TopBarPopoverHit::CalToday), 7.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
            draw_d2d_text(rt, info.view_month_title, tf_bold, &mid_r, br);
            draw_glass_module(next_r, info.hovered == Some(TopBarPopoverHit::CalNextMonth), 7.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.94));
            draw_d2d_text(rt, "▶", tf_reg, &next_r, br);

            // Calendar Grid Glass Surface
            let cal_top = nav_y1 + 8.0 * u;
            let by1 = pr.bottom - 12.0 * u;
            let by0 = by1 - 32.0 * u;
            let cal_card = D2D_RECT_F { left: ix, top: cal_top, right: ir, bottom: by0 - 8.0 * u };
            draw_glass_module(cal_card, false, 12.0 * u, None);

            let pad_c = 6.0 * u;
            let gx = cal_card.left + pad_c;
            let gw = (cal_card.right - cal_card.left - pad_c * 2.0).max(70.0 * u);
            let col_w = gw / 7.0;
            let dow_y = cal_card.top + 6.0 * u;
            let dows = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
            for (ci, &dl) in dows.iter().enumerate() {
                let x0 = gx + (ci as f32) * col_w;
                let weekend = ci == 0 || ci == 6;
                br.SetColor(&if weekend {
                    rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.84)
                } else {
                    rgba(ink_m.0, ink_m.1, ink_m.2, 0.82)
                });
                draw_d2d_text(rt, dl, tf_bold, &D2D_RECT_F { left: x0, top: dow_y, right: x0 + col_w, bottom: dow_y + 18.0 * u }, br);
            }
            let first_dow = weekday_sakamoto(info.year, info.month, 1);
            let total_days = days_in_month(info.year, info.month);
            let grid_y0 = dow_y + 20.0 * u;
            let cell_h = ((cal_card.bottom - 6.0 * u - grid_y0) / 6.0).clamp(18.0 * u, 24.0 * u);
            for day in 1..=total_days {
                let idx = (first_dow + day - 1) as usize;
                let row = idx / 7;
                let col = idx % 7;
                let x0 = gx + (col as f32) * col_w;
                let y0 = grid_y0 + (row as f32) * cell_h;
                let cell_r = D2D_RECT_F { left: x0, top: y0, right: x0 + col_w, bottom: y0 + cell_h };
                if info.is_current_month && day == info.today {
                    let pill_lum = 0.299 * (pop_accent.0 as f32) + 0.587 * (pop_accent.1 as f32) + 0.114 * (pop_accent.2 as f32);
                    // Subtle ambient halo behind today pill
                    br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.26));
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: (cell_r.left + cell_r.right) * 0.5, Y: (cell_r.top + cell_r.bottom) * 0.5 },
                            radiusX: 12.0 * u,
                            radiusY: 12.0 * u,
                        },
                        br,
                    );
                    br.SetColor(&rgba(pop_accent.0, pop_accent.1, pop_accent.2, 0.98));
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: (cell_r.left + cell_r.right) * 0.5, Y: (cell_r.top + cell_r.bottom) * 0.5 },
                            radiusX: 9.8 * u,
                            radiusY: 9.8 * u,
                        },
                        br,
                    );
                    br.SetColor(&if pill_lum > 168.0 { rgba(16, 20, 28, 0.98) } else { rgba(255, 255, 255, 0.98) });
                    draw_d2d_text(rt, &day.to_string(), tf_bold, &cell_r, br);
                } else {
                    let weekend = col == 0 || col == 6;
                    br.SetColor(&if weekend { rgba(ink_m.0, ink_m.1, ink_m.2, 0.92) } else { rgba(ink.0, ink.1, ink.2, 0.92) });
                    draw_d2d_text(rt, &day.to_string(), tf_reg, &cell_r, br);
                }
            }

            // Bottom Notifications glass pill
            let nbtn = D2D_RECT_F { left: ix, top: by0, right: ir, bottom: by1 };
            draw_glass_module(nbtn, info.hovered == Some(TopBarPopoverHit::OpenNotifications), 10.0 * u, None);
            br.SetColor(&rgba(ink.0, ink.1, ink.2, 0.96));
            draw_d2d_text(rt, "Notifications & Alerts →", tf_bold, &nbtn, br);
        }
    }
}

#[cfg(test)]
mod luxury_engine_tests {
    use super::*;

    #[test]
    fn stack_formatters_produce_expected_utf16_without_heap_alloc() {
        let mut buf = [0u16; 16];
        let n0 = fmt_pct_u16(0.0, &mut buf);
        assert_eq!(String::from_utf16_lossy(&buf[..n0]), "0%");
        let n1 = fmt_pct_u16(42.4, &mut buf);
        assert_eq!(String::from_utf16_lossy(&buf[..n1]), "42%");
        let n2 = fmt_pct_u16(100.0, &mut buf);
        assert_eq!(String::from_utf16_lossy(&buf[..n2]), "100%");

        let t0 = fmt_temp_c_u16(58.6, false, &mut buf);
        assert_eq!(String::from_utf16_lossy(&buf[..t0]), "59°");
        let t1 = fmt_temp_c_u16(64.2, true, &mut buf);
        assert_eq!(String::from_utf16_lossy(&buf[..t1]), "64°C");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_orb_indicator_stays_inside_shelf_on_all_edges() {
        let shelf = D2D_RECT_F {
            left: 100.0,
            top: 40.0,
            right: 500.0,
            bottom: 94.0,
        };
        let slot_bot = D2D_RECT_F {
            left: 200.0,
            top: 48.0,
            right: 234.0,
            bottom: 92.5,
        };
        let (_, by) = independent_orb_indicator_anchor(217.0, 70.0, slot_bot, shelf, MacDockEdge::Bottom, 1.0);
        assert!(by <= shelf.bottom - 3.5 && by >= shelf.top + 3.5);

        let slot_top = D2D_RECT_F {
            left: 200.0,
            top: 41.5,
            right: 234.0,
            bottom: 85.0,
        };
        let (_, ty) = independent_orb_indicator_anchor(217.0, 63.0, slot_top, shelf, MacDockEdge::Top, 1.0);
        assert!(ty >= shelf.top + 3.5 && ty <= shelf.bottom - 3.5);

        let slot_left = D2D_RECT_F {
            left: 101.0,
            top: 50.0,
            right: 145.0,
            bottom: 84.0,
        };
        let (lx, _) = independent_orb_indicator_anchor(123.0, 67.0, slot_left, shelf, MacDockEdge::Left, 1.0);
        assert!(lx >= shelf.left + 3.5 && lx <= shelf.right - 3.5);

        let slot_right = D2D_RECT_F {
            left: 455.0,
            top: 50.0,
            right: 499.0,
            bottom: 84.0,
        };
        let (rx, _) = independent_orb_indicator_anchor(477.0, 67.0, slot_right, shelf, MacDockEdge::Right, 1.0);
        assert!(rx <= shelf.right - 3.5 && rx >= shelf.left + 3.5);
    }

    #[test]
    fn match_dock_icons_split_card_geometry_and_d2d_render() {
        // Compact tray node in BubblesDark becomes a true circle (w == h) matching app bubbles
        let compact_slot = D2D_RECT_F {
            left: 400.0,
            top: 10.0,
            right: 430.0,
            bottom: 50.0,
        };
        let (c_rect, c_rad, c_is_circle) = resolve_dock_match_card_geometry(
            TaskbarTheme::BubblesDark,
            compact_slot,
            415.0,
            30.0,
            false,
            1.0,
        );
        assert!(c_is_circle);
        assert!((c_rect.right - c_rect.left - (c_rect.bottom - c_rect.top)).abs() < 0.1);
        assert!((c_rad - (c_rect.bottom - c_rect.top) * 0.5).abs() < 0.1);

        // Wide tray/clock card in BubblesDark preserves span with full stadium capsule radius
        let wide_slot = D2D_RECT_F {
            left: 500.0,
            top: 10.0,
            right: 600.0,
            bottom: 48.0,
        };
        let (w_rect, w_rad, w_is_circle) = resolve_dock_match_card_geometry(
            TaskbarTheme::BubblesDark,
            wide_slot,
            550.0,
            29.0,
            false,
            1.0,
        );
        assert!(!w_is_circle);
        assert!((w_rad - (w_rect.bottom - w_rect.top) * 0.5).abs() < 0.1);

        // SquircleFrosted uses rounded squircle corners instead of a full circle
        let (_, sq_rad, sq_is_circle) = resolve_dock_match_card_geometry(
            TaskbarTheme::SquircleFrosted,
            compact_slot,
            415.0,
            30.0,
            false,
            1.0,
        );
        assert!(!sq_is_circle);
        assert!(sq_rad >= 6.0 && sq_rad < 15.0);

        // Issue #3: Magnified compact FullEdgeTaskbar slot must never emit wide left/right ears
        // behind clean icons: unpinned zoomed returns None, running zoomed clamps square <= sh.
        let zoomed_slot = D2D_RECT_F {
            left: 100.0,
            top: 8.0,
            right: 174.0,
            bottom: 46.0,
        };
        assert!(
            resolve_compact_app_slot_rect(
                zoomed_slot,
                137.0,
                27.0,
                72.0,
                false,
                true,
                DockLayoutKind::FullEdgeTaskbar,
                false,
                false,
                false,
            )
            .is_none(),
            "Unpinned zoomed compact FullEdgeTaskbar icon must draw clean icon with zero card"
        );
        let running_zoom = resolve_compact_app_slot_rect(
            zoomed_slot,
            137.0,
            27.0,
            72.0,
            false,
            true,
            DockLayoutKind::FullEdgeTaskbar,
            true,
            true,
            false,
        )
        .expect("Running zoomed icon keeps compact square backdrop");
        assert!(
            (running_zoom.right - running_zoom.left) <= 38.5,
            "Running zoomed card must stay <= slot height so zero ears protrude left/right"
        );
        // Custom card styles (GlassPill / FlatTile / MatchDockIcons) also normalize compact zoomed icons
        let custom_zoom = normalize_compact_app_card_rect(zoomed_slot, 137.0, 27.0, 72.0, false);
        assert!(
            (custom_zoom.right - custom_zoom.left) <= 38.5
                && (custom_zoom.bottom - custom_zoom.top) <= 38.5,
            "Custom card styles on compact zoomed icons must stay square with zero horizontal ears"
        );
        // Wide labeled taskbar buttons preserve their full capsule
        let wide_btn = D2D_RECT_F {
            left: 100.0,
            top: 8.0,
            right: 260.0,
            bottom: 46.0,
        };
        assert_eq!(
            resolve_compact_app_slot_rect(
                wide_btn,
                180.0,
                27.0,
                24.0,
                false,
                true,
                DockLayoutKind::FullEdgeTaskbar,
                false,
                false,
                false,
            )
            .unwrap()
            .right,
            260.0
        );
        assert_eq!(
            normalize_compact_app_card_rect(wide_btn, 180.0, 27.0, 24.0, false).right,
            260.0
        );
    }
}
