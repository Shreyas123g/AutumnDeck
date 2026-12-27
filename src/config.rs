use std::ffi::c_void;
use std::fs;
use std::io::Write;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use windows::core::{s, w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, PROPERTYKEY, RECT, WPARAM};
use windows::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleW, GetProcAddress,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_BINARY,
    REG_DWORD, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Controls::Dialogs::{
    ChooseColorW, GetOpenFileNameW, GetSaveFileNameW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW,
    OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::PropertiesSystem::{
    IPropertyStore, SHGetPropertyStoreFromIDList, GPS_DEFAULT,
};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, SHGetNameFromIDList, ShellExecuteW, APPBARDATA, SIGDN_DESKTOPABSOLUTEPARSING,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SendNotifyMessageW, HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_SHOWNORMAL,
    WM_SETTINGCHANGE,
};

use crate::soundscapes::SoundscapeTrack;
use crate::widgets_extra::{
    default_ext_widgets, default_notes_items, default_world_clock_cities, ExtWidgetConfig,
    ExtWidgetId, EXT_WIDGET_COUNT,
};

const ABM_GETSTATE_CMD: u32 = 4;
const ABS_AUTOHIDE_FLAG: isize = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskbarMode {
    SmartMaximize,
    HoverReveal,
    StealthHide,
    AlwaysVisible,
}

impl TaskbarMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskbarMode::SmartMaximize => "smart",
            TaskbarMode::HoverReveal => "hover",
            TaskbarMode::StealthHide => "stealth",
            TaskbarMode::AlwaysVisible => "always",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TaskbarMode::SmartMaximize => "Smart Auto-Hide (Desktop Visible • Fullscreen on Maximize)",
            TaskbarMode::HoverReveal => "Edge Hover Peek (100% Screen • Left-Edge Reveal)",
            TaskbarMode::StealthHide => "Full Stealth Hide (Toggle via Ctrl+Alt+T)",
            TaskbarMode::AlwaysVisible => "Always Visible (Docked Crystal Taskbar)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            TaskbarMode::SmartMaximize => "Smart Auto-Hide",
            TaskbarMode::HoverReveal => "Edge Hover Peek",
            TaskbarMode::StealthHide => "Full Stealth",
            TaskbarMode::AlwaysVisible => "Always Visible",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "hover" | "edge" => TaskbarMode::HoverReveal,
            "stealth" | "hidden" | "hide" => TaskbarMode::StealthHide,
            "always" | "dock" | "visible" => TaskbarMode::AlwaysVisible,
            _ => TaskbarMode::SmartMaximize,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MacDockEdge {
    Bottom,
    Top,
    Left,
    Right,
}

impl MacDockEdge {
    pub fn as_str(self) -> &'static str {
        match self {
            MacDockEdge::Bottom => "bottom",
            MacDockEdge::Top => "top",
            MacDockEdge::Left => "left",
            MacDockEdge::Right => "right",
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            MacDockEdge::Bottom => "Bottom Edge",
            MacDockEdge::Top => "Top Edge",
            MacDockEdge::Left => "Left Edge",
            MacDockEdge::Right => "Right Edge",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "top" => MacDockEdge::Top,
            "left" => MacDockEdge::Left,
            "right" => MacDockEdge::Right,
            _ => MacDockEdge::Bottom,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MacDockHideMode {
    SmartAutoHide,
    HoverReveal,
    AlwaysVisible,
    StealthHide,
}

impl MacDockHideMode {
    pub fn as_str(self) -> &'static str {
        match self {
            MacDockHideMode::SmartAutoHide => "smart",
            MacDockHideMode::HoverReveal => "hover",
            MacDockHideMode::AlwaysVisible => "always",
            MacDockHideMode::StealthHide => "stealth",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "hover" | "edge" => MacDockHideMode::HoverReveal,
            "always" | "visible" => MacDockHideMode::AlwaysVisible,
            "stealth" | "hidden" | "hide" => MacDockHideMode::StealthHide,
            _ => MacDockHideMode::SmartAutoHide,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PillMode {
    SplitPills,
    UnifiedPill,
    FullBar,
    NativeDefault,
}

impl PillMode {
    pub fn as_str(self) -> &'static str {
        match self {
            PillMode::SplitPills => "split",
            PillMode::UnifiedPill => "unified",
            PillMode::FullBar => "full",
            PillMode::NativeDefault => "native",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PillMode::SplitPills => "Split Pills",
            PillMode::UnifiedPill => "Unified Pill",
            PillMode::FullBar => "Full Bar",
            PillMode::NativeDefault => "Default",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "unified" => PillMode::UnifiedPill,
            "full" => PillMode::FullBar,
            "native" | "default" | "off" => PillMode::NativeDefault,
            _ => PillMode::SplitPills,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SurfaceMode {
    ClearTint,
    Acrylic,
    Blur,
    SystemDefault,
}

impl SurfaceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SurfaceMode::ClearTint => "clear",
            SurfaceMode::Acrylic => "acrylic",
            SurfaceMode::Blur => "blur",
            SurfaceMode::SystemDefault => "default",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SurfaceMode::ClearTint => "Clear Glass",
            SurfaceMode::Acrylic => "Acrylic Blur",
            SurfaceMode::Blur => "Frost Blur",
            SurfaceMode::SystemDefault => "System",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "acrylic" => SurfaceMode::Acrylic,
            "blur" => SurfaceMode::Blur,
            "default" | "off" | "native" | "system" => SurfaceMode::SystemDefault,
            _ => SurfaceMode::ClearTint,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskbarVizStyle {
    Off,
    EqualizerBars,
    AuroraWave,
    EdgePulse,
    AmbientGlow,
    AuroraFlow,
    CyberScan,
    EmberDrift,
    ChromeSweep,
    StarlightPulse,
    HoverSnow,
    HoverFire,
    HoverWater,
    HoverSakura,
    HoverCosmic,
    HoverPlasma,
    HoverMacWave,
    HoverMercury,
    HoverHydroBubbles,
    HoverQuantum,
    HoverBiolum,
    HoverSynthGrid,
}

impl TaskbarVizStyle {
    pub const ALL: [TaskbarVizStyle; 12] = [
        TaskbarVizStyle::Off,
        TaskbarVizStyle::EqualizerBars,
        TaskbarVizStyle::AuroraWave,
        TaskbarVizStyle::EdgePulse,
        TaskbarVizStyle::AmbientGlow,
        TaskbarVizStyle::AuroraFlow,
        TaskbarVizStyle::HoverSnow,
        TaskbarVizStyle::HoverFire,
        TaskbarVizStyle::HoverWater,
        TaskbarVizStyle::HoverSakura,
        TaskbarVizStyle::HoverCosmic,
        TaskbarVizStyle::HoverPlasma,
    ];

    pub const KINETIC_PAGE: [TaskbarVizStyle; 12] = [
        TaskbarVizStyle::Off,
        TaskbarVizStyle::HoverMacWave,
        TaskbarVizStyle::HoverMercury,
        TaskbarVizStyle::HoverHydroBubbles,
        TaskbarVizStyle::HoverQuantum,
        TaskbarVizStyle::HoverBiolum,
        TaskbarVizStyle::HoverSynthGrid,
        TaskbarVizStyle::CyberScan,
        TaskbarVizStyle::EmberDrift,
        TaskbarVizStyle::ChromeSweep,
        TaskbarVizStyle::StarlightPulse,
        TaskbarVizStyle::AuroraFlow,
    ];

    pub fn fx_page(page: usize) -> &'static [TaskbarVizStyle; 12] {
        if page % 2 == 1 {
            &Self::KINETIC_PAGE
        } else {
            &Self::ALL
        }
    }

    pub const WIDGET_HOVER_FX: [TaskbarVizStyle; 7] = [
        TaskbarVizStyle::Off,
        TaskbarVizStyle::HoverSnow,
        TaskbarVizStyle::HoverFire,
        TaskbarVizStyle::HoverWater,
        TaskbarVizStyle::HoverSakura,
        TaskbarVizStyle::HoverCosmic,
        TaskbarVizStyle::HoverPlasma,
    ];

    pub fn fx_short_label(self) -> &'static str {
        match self {
            TaskbarVizStyle::Off => "Off",
            TaskbarVizStyle::HoverSnow => "Snow",
            TaskbarVizStyle::HoverFire => "Fire",
            TaskbarVizStyle::HoverWater => "Water",
            TaskbarVizStyle::HoverSakura => "Sakura",
            TaskbarVizStyle::HoverCosmic => "Cosmic",
            TaskbarVizStyle::HoverPlasma => "Plasma",
            _ => self.label(),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TaskbarVizStyle::Off => "off",
            TaskbarVizStyle::EqualizerBars => "bars",
            TaskbarVizStyle::AuroraWave => "wave",
            TaskbarVizStyle::EdgePulse => "pulse",
            TaskbarVizStyle::AmbientGlow => "ambient",
            TaskbarVizStyle::AuroraFlow => "aurora_flow",
            TaskbarVizStyle::CyberScan => "cyber_scan",
            TaskbarVizStyle::EmberDrift => "ember_drift",
            TaskbarVizStyle::ChromeSweep => "chrome_sweep",
            TaskbarVizStyle::StarlightPulse => "starlight",
            TaskbarVizStyle::HoverSnow => "hover_snow",
            TaskbarVizStyle::HoverFire => "hover_fire",
            TaskbarVizStyle::HoverWater => "hover_water",
            TaskbarVizStyle::HoverSakura => "hover_sakura",
            TaskbarVizStyle::HoverCosmic => "hover_cosmic",
            TaskbarVizStyle::HoverPlasma => "hover_plasma",
            TaskbarVizStyle::HoverMacWave => "hover_mac_wave",
            TaskbarVizStyle::HoverMercury => "hover_mercury",
            TaskbarVizStyle::HoverHydroBubbles => "hover_bubbles",
            TaskbarVizStyle::HoverQuantum => "hover_quantum",
            TaskbarVizStyle::HoverBiolum => "hover_biolum",
            TaskbarVizStyle::HoverSynthGrid => "hover_synth",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TaskbarVizStyle::Off => "Off",
            TaskbarVizStyle::EqualizerBars => "EQ Bars",
            TaskbarVizStyle::AuroraWave => "Fluid Wave",
            TaskbarVizStyle::EdgePulse => "Edge Glow",
            TaskbarVizStyle::AmbientGlow => "Ambient",
            TaskbarVizStyle::AuroraFlow => "Aurora",
            TaskbarVizStyle::CyberScan => "Cyber HUD",
            TaskbarVizStyle::EmberDrift => "Embers",
            TaskbarVizStyle::ChromeSweep => "Chrome",
            TaskbarVizStyle::StarlightPulse => "Starlight",
            TaskbarVizStyle::HoverSnow => "Snowfall",
            TaskbarVizStyle::HoverFire => "Inferno",
            TaskbarVizStyle::HoverWater => "Water",
            TaskbarVizStyle::HoverSakura => "Sakura",
            TaskbarVizStyle::HoverCosmic => "Cosmic",
            TaskbarVizStyle::HoverPlasma => "Plasma",
            TaskbarVizStyle::HoverMacWave => "Mac Wave",
            TaskbarVizStyle::HoverMercury => "Mercury",
            TaskbarVizStyle::HoverHydroBubbles => "Bubbles",
            TaskbarVizStyle::HoverQuantum => "Quantum",
            TaskbarVizStyle::HoverBiolum => "Biolum",
            TaskbarVizStyle::HoverSynthGrid => "Grid Warp",
        }
    }

    pub fn is_interactive(self) -> bool {
        matches!(
            self,
            TaskbarVizStyle::HoverSnow
                | TaskbarVizStyle::HoverFire
                | TaskbarVizStyle::HoverWater
                | TaskbarVizStyle::HoverSakura
                | TaskbarVizStyle::HoverCosmic
                | TaskbarVizStyle::HoverPlasma
                | TaskbarVizStyle::HoverMacWave
                | TaskbarVizStyle::HoverMercury
                | TaskbarVizStyle::HoverHydroBubbles
                | TaskbarVizStyle::HoverQuantum
                | TaskbarVizStyle::HoverBiolum
                | TaskbarVizStyle::HoverSynthGrid
        )
    }

    pub fn is_kinetic_page(self) -> bool {
        matches!(
            self,
            TaskbarVizStyle::HoverMacWave
                | TaskbarVizStyle::HoverMercury
                | TaskbarVizStyle::HoverHydroBubbles
                | TaskbarVizStyle::HoverQuantum
                | TaskbarVizStyle::HoverBiolum
                | TaskbarVizStyle::HoverSynthGrid
        )
    }

    pub fn is_ambient_live(self) -> bool {
        self.is_interactive()
            || matches!(
                self,
                TaskbarVizStyle::AuroraFlow
                    | TaskbarVizStyle::CyberScan
                    | TaskbarVizStyle::EmberDrift
                    | TaskbarVizStyle::ChromeSweep
                    | TaskbarVizStyle::StarlightPulse
                    | TaskbarVizStyle::AmbientGlow
            )
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "bars" | "eq" | "equalizer" => TaskbarVizStyle::EqualizerBars,
            "wave" | "aurora" => TaskbarVizStyle::AuroraWave,
            "pulse" | "edge" => TaskbarVizStyle::EdgePulse,
            "ambient" | "glow" => TaskbarVizStyle::AmbientGlow,
            "aurora_flow" | "silk" => TaskbarVizStyle::AuroraFlow,
            "cyber_scan" | "cyber" | "hud" => TaskbarVizStyle::CyberScan,
            "ember_drift" | "ember" | "embers" => TaskbarVizStyle::EmberDrift,
            "chrome_sweep" | "chrome" => TaskbarVizStyle::ChromeSweep,
            "starlight" | "stars" => TaskbarVizStyle::StarlightPulse,
            "hover_snow" | "snow" | "snowfall" => TaskbarVizStyle::HoverSnow,
            "hover_fire" | "fire" | "inferno" => TaskbarVizStyle::HoverFire,
            "hover_water" | "water" | "ripple" => TaskbarVizStyle::HoverWater,
            "hover_sakura" | "sakura" | "petals" => TaskbarVizStyle::HoverSakura,
            "hover_cosmic" | "cosmic" | "stardust" => TaskbarVizStyle::HoverCosmic,
            "hover_plasma" | "plasma" => TaskbarVizStyle::HoverPlasma,
            "hover_mac_wave" | "mac_wave" => TaskbarVizStyle::HoverMacWave,
            "hover_mercury" | "mercury" => TaskbarVizStyle::HoverMercury,
            "hover_bubbles" | "bubbles" => TaskbarVizStyle::HoverHydroBubbles,
            "hover_quantum" | "quantum" => TaskbarVizStyle::HoverQuantum,
            "hover_biolum" | "biolum" => TaskbarVizStyle::HoverBiolum,
            "hover_synth" | "synth" | "grid_warp" => TaskbarVizStyle::HoverSynthGrid,
            _ => TaskbarVizStyle::Off,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VizColorMode {
    ThemeNative,
    CustomAccent,
    MatchWallpaper,
}

impl VizColorMode {
    pub const SWATCHES: [(u32, &'static str); 8] = [
        (0x00E8FF, "Cyber Cyan"),
        (0xFF38A8, "Synth Magenta"),
        (0x8CFF3A, "Electric Lime"),
        (0x7A86FF, "Vivid Indigo"),
        (0xFF7A28, "Solar Orange"),
        (0x34E86C, "Studio Emerald"),
        (0xFF3B5C, "Crimson Laser"),
        (0xE8F6FF, "Frost Ice"),
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            VizColorMode::ThemeNative => "native",
            VizColorMode::CustomAccent => "custom",
            VizColorMode::MatchWallpaper => "wallpaper",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VizColorMode::ThemeNative => "Native",
            VizColorMode::CustomAccent => "Custom",
            VizColorMode::MatchWallpaper => "Wallpaper",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "custom" | "accent" | "custom_accent" => VizColorMode::CustomAccent,
            "wallpaper" | "match_wallpaper" | "chameleon" => VizColorMode::MatchWallpaper,
            _ => VizColorMode::ThemeNative,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskbarThemeFolder {
    MacGlass,
    ArtisanCollector,
    CleanMinimal,
    RealisticMaterials,
    InteractiveDocks,
    OsDocks,
    KineticThemes,
    InteractiveElements,
    LiveThemes,
    MusicThemes,
    All,
}

impl TaskbarThemeFolder {
    #[allow(dead_code)]
    pub const ALL: [TaskbarThemeFolder; 11] = [
        TaskbarThemeFolder::MacGlass,
        TaskbarThemeFolder::ArtisanCollector,
        TaskbarThemeFolder::CleanMinimal,
        TaskbarThemeFolder::RealisticMaterials,
        TaskbarThemeFolder::InteractiveDocks,
        TaskbarThemeFolder::OsDocks,
        TaskbarThemeFolder::KineticThemes,
        TaskbarThemeFolder::InteractiveElements,
        TaskbarThemeFolder::LiveThemes,
        TaskbarThemeFolder::MusicThemes,
        TaskbarThemeFolder::All,
    ];

    pub const CURATED: [TaskbarThemeFolder; 10] = [
        TaskbarThemeFolder::MacGlass,
        TaskbarThemeFolder::ArtisanCollector,
        TaskbarThemeFolder::CleanMinimal,
        TaskbarThemeFolder::RealisticMaterials,
        TaskbarThemeFolder::InteractiveDocks,
        TaskbarThemeFolder::OsDocks,
        TaskbarThemeFolder::KineticThemes,
        TaskbarThemeFolder::InteractiveElements,
        TaskbarThemeFolder::LiveThemes,
        TaskbarThemeFolder::MusicThemes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TaskbarThemeFolder::MacGlass => "Liquid Glass Docks (6)",
            TaskbarThemeFolder::ArtisanCollector => "Artisan Collector (6)",
            TaskbarThemeFolder::CleanMinimal => "Clean & Minimal (20)",
            TaskbarThemeFolder::RealisticMaterials => "Realistic Themes (18)",
            TaskbarThemeFolder::InteractiveDocks => "Interactive Docks (20)",
            TaskbarThemeFolder::OsDocks => "OS & Iconic Docks (6)",
            TaskbarThemeFolder::KineticThemes => "Kinetic Interactive (6)",
            TaskbarThemeFolder::InteractiveElements => "Interactive Elements (6)",
            TaskbarThemeFolder::LiveThemes => "Live & Crystal (8)",
            TaskbarThemeFolder::MusicThemes => "Music Themes (6)",
            TaskbarThemeFolder::All => "All Themes (102)",
        }
    }

    pub fn card_meta(self) -> (&'static str, &'static str, TaskbarTheme) {
        match self {
            TaskbarThemeFolder::MacGlass => (
                "Liquid Glass Docks",
                "Crystal Clear, Obsidian, Frost & Spatial",
                TaskbarTheme::MacTahoeLiquidClear,
            ),
            TaskbarThemeFolder::ArtisanCollector => (
                "Artisan Collector",
                "Tourbillon, Kyoto, Orbital & 24K",
                TaskbarTheme::TourbillonNoirDock,
            ),
            TaskbarThemeFolder::CleanMinimal => (
                "Clean & Minimal",
                "OS26 Glass, Matter & DockLike",
                TaskbarTheme::Os26LiquidGlassLight,
            ),
            TaskbarThemeFolder::RealisticMaterials => (
                "Realistic & Calm",
                "Water, Metal, Hi-Fi & Wood",
                TaskbarTheme::RealisticWaterDock,
            ),
            TaskbarThemeFolder::InteractiveDocks => (
                "Interactive Docks",
                "Split Islands, Orbs & HUDs",
                TaskbarTheme::AuroraRibbonDock,
            ),
            TaskbarThemeFolder::OsDocks => (
                "OS & Iconic Docks",
                "Cupertino, Aero 7 & Retro 95",
                TaskbarTheme::CupertinoDock,
            ),
            TaskbarThemeFolder::KineticThemes => (
                "Kinetic Interactive",
                "Spring Wave, Mercury & 3D Grid",
                TaskbarTheme::KineticCupertinoWave,
            ),
            TaskbarThemeFolder::InteractiveElements => (
                "Interactive Physics",
                "Snow, Fire, Water & Sakura",
                TaskbarTheme::HoverInferno,
            ),
            TaskbarThemeFolder::LiveThemes => (
                "Live & Crystal",
                "Aurora, Cyber HUD, Sunset & Glass",
                TaskbarTheme::CyberNeonDock,
            ),
            TaskbarThemeFolder::MusicThemes => (
                "Music Themes",
                "Live EQ & audio waves",
                TaskbarTheme::LiveMusicBars,
            ),
            TaskbarThemeFolder::All => (
                "All Taskbar Themes",
                "Browse all Liquid Glass, Clean, Realistic, Docks, Kinetic & Music",
                TaskbarTheme::MacTahoeLiquidClear,
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskbarTheme {
    // Clean & Minimal (20 authentic Windhawk-inspired native Windows 11 taskbar themes)
    Os26LiquidGlassLight,
    Os26LiquidGlassDark,
    MatterTilesLight,
    MatterTilesDark,
    OneUiLightChips,
    OneUiDarkChips,
    SquircleFrosted,
    BubblesDark,
    BubblesLight,
    PillsDetached,
    RosePineTiles,
    CatppuccinTiles,
    LiquidGlassClear,
    DockLikeLight,
    DockLikeDark,
    BlobLight,
    LuminosityFloat,
    BorderlessGhost,
    AerisGlassLight,
    CleanSlateCards,
    // Realistic Materials, Water & Calm Themes (18 photorealistic Direct2D PBR docks)
    BrushedTitaniumDock,
    VacuumTubeHiFiDock,
    SwissHorologyDock,
    SaddleLeatherDock,
    ObsidianCarbonDock,
    VintageCassetteDock,
    RealisticWaterDock,
    RainWindowDock,
    OceanTideDock,
    ZenCalmMistDock,
    CalmKoiPondDock,
    SunlitForestCanopyDock,
    CarraraMarbleDock,
    WarmWalnutDeskDock,
    FrostedGlacierIceDock,
    SilkLinenCalmDock,
    AbyssalTrenchDock,
    GoldenHourHorizonDock,
    // Folder 0: Interactive Virtual Shell Docks (19 artistic standalone docks)
    QuartzShellDock,
    CyberpunkHudDock,
    DynamicCapsuleDock,
    FrutigerAquaDock,
    InvisibleGhostDock,
    AuroraRibbonDock,
    NextSlatePlankDock,
    KumikoWoodDock,
    LiquidChromeDock,
    SakuraBreezeDock,
    SolsticeAstrolabeDock,
    VaporwaveHorizonDock,
    EditorialPaperDock,
    BiolumAbyssDock,
    TerminalPhosphorDock,
    PrismRefractionDock,
    ObsidianEmberDock,
    BauhausGeometricDock,
    StarfieldWarpDock,
    KatanaGlassDock,
    // Folder 1: OS & Iconic Docks (6 Windhawk-style OS transformations)
    CupertinoDock,
    DynamicIslandDock,
    FrutigerAero7,
    UnixPolybar,
    CyberArasakaDeck,
    Retro95Classic,
    // Folder 2: Kinetic Interactive (6 high-animation hover physics themes)
    KineticCupertinoWave,
    KineticLiquidMercury,
    KineticHydroChamber,
    KineticQuantumCollider,
    KineticBiolumAbyss,
    KineticSynthTrampoline,
    // Folder 3: Interactive Hover Physics Elements (6 elemental themes)
    HoverSnowfall,
    HoverInferno,
    HoverWaterRipples,
    HoverSakuraWind,
    HoverNebulaStardust,
    HoverNeonPlasma,
    // Folder 4: Live Taskbar & Crystal Themes (8)
    AutumnCrystal,
    WallpaperGlass,
    FrostedSplit,
    AuroraBorealis,
    CyberNeonDock,
    SunsetEmber,
    LiquidChrome,
    StarlightMinimal,
    // Folder 5: Music Visualizer Themes (6 music themes)
    LiveMusicBars,
    NeonWave,
    PureClearPulse,
    MirrorBeatPill,
    BassPulseSplit,
    VuPeakStudio,
    // Folder 9: Artisan Collector (6 luxury flagship docks — 100% free)
    TourbillonNoirDock,
    KyotoHinokiDock,
    OrbitalTelemetryDock,
    PrismaticCrystalDock,
    ObsidianGoldVaultDock,
    AlabasterBrassDock,
    // macOS Glass Docks (6 authentic Apple Tahoe Liquid Glass, Sequoia & VisionOS docks)
    MacTahoeLiquidClear,
    MacTahoeLiquidDark,
    MacSequoiaFrostLight,
    MacSequoiaFrostDark,
    MacTahoeTintedGlass,
    MacVisionOpticalGlass,
}

impl TaskbarTheme {
    pub const ALL: [TaskbarTheme; 102] = [
        TaskbarTheme::MacTahoeLiquidClear,
        TaskbarTheme::MacTahoeLiquidDark,
        TaskbarTheme::MacSequoiaFrostLight,
        TaskbarTheme::MacSequoiaFrostDark,
        TaskbarTheme::MacTahoeTintedGlass,
        TaskbarTheme::MacVisionOpticalGlass,
        TaskbarTheme::TourbillonNoirDock,
        TaskbarTheme::KyotoHinokiDock,
        TaskbarTheme::OrbitalTelemetryDock,
        TaskbarTheme::PrismaticCrystalDock,
        TaskbarTheme::ObsidianGoldVaultDock,
        TaskbarTheme::AlabasterBrassDock,
        TaskbarTheme::Os26LiquidGlassLight,
        TaskbarTheme::Os26LiquidGlassDark,
        TaskbarTheme::MatterTilesLight,
        TaskbarTheme::MatterTilesDark,
        TaskbarTheme::OneUiLightChips,
        TaskbarTheme::OneUiDarkChips,
        TaskbarTheme::SquircleFrosted,
        TaskbarTheme::BubblesDark,
        TaskbarTheme::BubblesLight,
        TaskbarTheme::PillsDetached,
        TaskbarTheme::RosePineTiles,
        TaskbarTheme::CatppuccinTiles,
        TaskbarTheme::LiquidGlassClear,
        TaskbarTheme::DockLikeLight,
        TaskbarTheme::DockLikeDark,
        TaskbarTheme::BlobLight,
        TaskbarTheme::LuminosityFloat,
        TaskbarTheme::BorderlessGhost,
        TaskbarTheme::AerisGlassLight,
        TaskbarTheme::CleanSlateCards,
        TaskbarTheme::RealisticWaterDock,
        TaskbarTheme::RainWindowDock,
        TaskbarTheme::BrushedTitaniumDock,
        TaskbarTheme::WarmWalnutDeskDock,
        TaskbarTheme::AbyssalTrenchDock,
        TaskbarTheme::FrostedGlacierIceDock,
        TaskbarTheme::SaddleLeatherDock,
        TaskbarTheme::SunlitForestCanopyDock,
        TaskbarTheme::ObsidianCarbonDock,
        TaskbarTheme::GoldenHourHorizonDock,
        TaskbarTheme::ZenCalmMistDock,
        TaskbarTheme::VacuumTubeHiFiDock,
        TaskbarTheme::SwissHorologyDock,
        TaskbarTheme::VintageCassetteDock,
        TaskbarTheme::OceanTideDock,
        TaskbarTheme::CalmKoiPondDock,
        TaskbarTheme::CarraraMarbleDock,
        TaskbarTheme::SilkLinenCalmDock,
        TaskbarTheme::QuartzShellDock,
        TaskbarTheme::CyberpunkHudDock,
        TaskbarTheme::DynamicCapsuleDock,
        TaskbarTheme::FrutigerAquaDock,
        TaskbarTheme::InvisibleGhostDock,
        TaskbarTheme::AuroraRibbonDock,
        TaskbarTheme::NextSlatePlankDock,
        TaskbarTheme::KumikoWoodDock,
        TaskbarTheme::LiquidChromeDock,
        TaskbarTheme::SakuraBreezeDock,
        TaskbarTheme::SolsticeAstrolabeDock,
        TaskbarTheme::VaporwaveHorizonDock,
        TaskbarTheme::EditorialPaperDock,
        TaskbarTheme::BiolumAbyssDock,
        TaskbarTheme::TerminalPhosphorDock,
        TaskbarTheme::PrismRefractionDock,
        TaskbarTheme::ObsidianEmberDock,
        TaskbarTheme::BauhausGeometricDock,
        TaskbarTheme::StarfieldWarpDock,
        TaskbarTheme::KatanaGlassDock,
        TaskbarTheme::CupertinoDock,
        TaskbarTheme::DynamicIslandDock,
        TaskbarTheme::FrutigerAero7,
        TaskbarTheme::UnixPolybar,
        TaskbarTheme::CyberArasakaDeck,
        TaskbarTheme::Retro95Classic,
        TaskbarTheme::KineticCupertinoWave,
        TaskbarTheme::KineticLiquidMercury,
        TaskbarTheme::KineticHydroChamber,
        TaskbarTheme::KineticQuantumCollider,
        TaskbarTheme::KineticBiolumAbyss,
        TaskbarTheme::KineticSynthTrampoline,
        TaskbarTheme::HoverSnowfall,
        TaskbarTheme::HoverInferno,
        TaskbarTheme::HoverWaterRipples,
        TaskbarTheme::HoverSakuraWind,
        TaskbarTheme::HoverNebulaStardust,
        TaskbarTheme::HoverNeonPlasma,
        TaskbarTheme::AutumnCrystal,
        TaskbarTheme::WallpaperGlass,
        TaskbarTheme::FrostedSplit,
        TaskbarTheme::AuroraBorealis,
        TaskbarTheme::CyberNeonDock,
        TaskbarTheme::SunsetEmber,
        TaskbarTheme::LiquidChrome,
        TaskbarTheme::StarlightMinimal,
        TaskbarTheme::LiveMusicBars,
        TaskbarTheme::NeonWave,
        TaskbarTheme::PureClearPulse,
        TaskbarTheme::MirrorBeatPill,
        TaskbarTheme::BassPulseSplit,
        TaskbarTheme::VuPeakStudio,
    ];

    pub const CLEAN_MINIMAL_FOLDER: [TaskbarTheme; 20] = [
        TaskbarTheme::Os26LiquidGlassLight,
        TaskbarTheme::Os26LiquidGlassDark,
        TaskbarTheme::MatterTilesLight,
        TaskbarTheme::MatterTilesDark,
        TaskbarTheme::OneUiLightChips,
        TaskbarTheme::OneUiDarkChips,
        TaskbarTheme::SquircleFrosted,
        TaskbarTheme::BubblesDark,
        TaskbarTheme::BubblesLight,
        TaskbarTheme::PillsDetached,
        TaskbarTheme::RosePineTiles,
        TaskbarTheme::CatppuccinTiles,
        TaskbarTheme::LiquidGlassClear,
        TaskbarTheme::DockLikeLight,
        TaskbarTheme::DockLikeDark,
        TaskbarTheme::BlobLight,
        TaskbarTheme::LuminosityFloat,
        TaskbarTheme::BorderlessGhost,
        TaskbarTheme::AerisGlassLight,
        TaskbarTheme::CleanSlateCards,
    ];

    pub const REALISTIC_FOLDER: [TaskbarTheme; 18] = [
        TaskbarTheme::RealisticWaterDock,
        TaskbarTheme::RainWindowDock,
        TaskbarTheme::BrushedTitaniumDock,
        TaskbarTheme::WarmWalnutDeskDock,
        TaskbarTheme::AbyssalTrenchDock,
        TaskbarTheme::FrostedGlacierIceDock,
        TaskbarTheme::SaddleLeatherDock,
        TaskbarTheme::SunlitForestCanopyDock,
        TaskbarTheme::ObsidianCarbonDock,
        TaskbarTheme::GoldenHourHorizonDock,
        TaskbarTheme::ZenCalmMistDock,
        TaskbarTheme::VacuumTubeHiFiDock,
        TaskbarTheme::SwissHorologyDock,
        TaskbarTheme::VintageCassetteDock,
        TaskbarTheme::OceanTideDock,
        TaskbarTheme::CalmKoiPondDock,
        TaskbarTheme::CarraraMarbleDock,
        TaskbarTheme::SilkLinenCalmDock,
    ];

    pub const MAC_GLASS_FOLDER: [TaskbarTheme; 6] = [
        TaskbarTheme::MacTahoeLiquidClear,
        TaskbarTheme::MacTahoeLiquidDark,
        TaskbarTheme::MacSequoiaFrostLight,
        TaskbarTheme::MacSequoiaFrostDark,
        TaskbarTheme::MacTahoeTintedGlass,
        TaskbarTheme::MacVisionOpticalGlass,
    ];

    pub const ARTISAN_COLLECTOR_FOLDER: [TaskbarTheme; 6] = [
        TaskbarTheme::TourbillonNoirDock,
        TaskbarTheme::KyotoHinokiDock,
        TaskbarTheme::OrbitalTelemetryDock,
        TaskbarTheme::PrismaticCrystalDock,
        TaskbarTheme::ObsidianGoldVaultDock,
        TaskbarTheme::AlabasterBrassDock,
    ];

    pub const VIRTUAL_DOCK_THEMES: [TaskbarTheme; 70] = [
        TaskbarTheme::MacTahoeLiquidClear,
        TaskbarTheme::MacTahoeLiquidDark,
        TaskbarTheme::MacSequoiaFrostLight,
        TaskbarTheme::MacSequoiaFrostDark,
        TaskbarTheme::MacTahoeTintedGlass,
        TaskbarTheme::MacVisionOpticalGlass,
        TaskbarTheme::TourbillonNoirDock,
        TaskbarTheme::KyotoHinokiDock,
        TaskbarTheme::OrbitalTelemetryDock,
        TaskbarTheme::PrismaticCrystalDock,
        TaskbarTheme::ObsidianGoldVaultDock,
        TaskbarTheme::AlabasterBrassDock,
        TaskbarTheme::Os26LiquidGlassLight,
        TaskbarTheme::Os26LiquidGlassDark,
        TaskbarTheme::MatterTilesLight,
        TaskbarTheme::MatterTilesDark,
        TaskbarTheme::OneUiLightChips,
        TaskbarTheme::OneUiDarkChips,
        TaskbarTheme::SquircleFrosted,
        TaskbarTheme::BubblesDark,
        TaskbarTheme::BubblesLight,
        TaskbarTheme::PillsDetached,
        TaskbarTheme::RosePineTiles,
        TaskbarTheme::CatppuccinTiles,
        TaskbarTheme::LiquidGlassClear,
        TaskbarTheme::DockLikeLight,
        TaskbarTheme::DockLikeDark,
        TaskbarTheme::BlobLight,
        TaskbarTheme::LuminosityFloat,
        TaskbarTheme::BorderlessGhost,
        TaskbarTheme::AerisGlassLight,
        TaskbarTheme::CleanSlateCards,
        TaskbarTheme::RealisticWaterDock,
        TaskbarTheme::RainWindowDock,
        TaskbarTheme::BrushedTitaniumDock,
        TaskbarTheme::WarmWalnutDeskDock,
        TaskbarTheme::AbyssalTrenchDock,
        TaskbarTheme::FrostedGlacierIceDock,
        TaskbarTheme::SaddleLeatherDock,
        TaskbarTheme::SunlitForestCanopyDock,
        TaskbarTheme::ObsidianCarbonDock,
        TaskbarTheme::GoldenHourHorizonDock,
        TaskbarTheme::ZenCalmMistDock,
        TaskbarTheme::VacuumTubeHiFiDock,
        TaskbarTheme::SwissHorologyDock,
        TaskbarTheme::VintageCassetteDock,
        TaskbarTheme::OceanTideDock,
        TaskbarTheme::CalmKoiPondDock,
        TaskbarTheme::CarraraMarbleDock,
        TaskbarTheme::SilkLinenCalmDock,
        TaskbarTheme::QuartzShellDock,
        TaskbarTheme::CyberpunkHudDock,
        TaskbarTheme::DynamicCapsuleDock,
        TaskbarTheme::FrutigerAquaDock,
        TaskbarTheme::InvisibleGhostDock,
        TaskbarTheme::AuroraRibbonDock,
        TaskbarTheme::NextSlatePlankDock,
        TaskbarTheme::KumikoWoodDock,
        TaskbarTheme::LiquidChromeDock,
        TaskbarTheme::SakuraBreezeDock,
        TaskbarTheme::SolsticeAstrolabeDock,
        TaskbarTheme::VaporwaveHorizonDock,
        TaskbarTheme::EditorialPaperDock,
        TaskbarTheme::BiolumAbyssDock,
        TaskbarTheme::TerminalPhosphorDock,
        TaskbarTheme::PrismRefractionDock,
        TaskbarTheme::ObsidianEmberDock,
        TaskbarTheme::BauhausGeometricDock,
        TaskbarTheme::StarfieldWarpDock,
        TaskbarTheme::KatanaGlassDock,
    ];

    pub const INTERACTIVE_DOCKS_FOLDER: [TaskbarTheme; 20] = [
        TaskbarTheme::QuartzShellDock,
        TaskbarTheme::CyberpunkHudDock,
        TaskbarTheme::DynamicCapsuleDock,
        TaskbarTheme::FrutigerAquaDock,
        TaskbarTheme::InvisibleGhostDock,
        TaskbarTheme::AuroraRibbonDock,
        TaskbarTheme::NextSlatePlankDock,
        TaskbarTheme::KumikoWoodDock,
        TaskbarTheme::LiquidChromeDock,
        TaskbarTheme::SakuraBreezeDock,
        TaskbarTheme::SolsticeAstrolabeDock,
        TaskbarTheme::VaporwaveHorizonDock,
        TaskbarTheme::EditorialPaperDock,
        TaskbarTheme::BiolumAbyssDock,
        TaskbarTheme::TerminalPhosphorDock,
        TaskbarTheme::PrismRefractionDock,
        TaskbarTheme::ObsidianEmberDock,
        TaskbarTheme::BauhausGeometricDock,
        TaskbarTheme::StarfieldWarpDock,
        TaskbarTheme::KatanaGlassDock,
    ];

    pub const OS_DOCKS_FOLDER: [TaskbarTheme; 6] = [
        TaskbarTheme::CupertinoDock,
        TaskbarTheme::DynamicIslandDock,
        TaskbarTheme::FrutigerAero7,
        TaskbarTheme::UnixPolybar,
        TaskbarTheme::CyberArasakaDeck,
        TaskbarTheme::Retro95Classic,
    ];

    pub const KINETIC_FOLDER: [TaskbarTheme; 6] = [
        TaskbarTheme::KineticCupertinoWave,
        TaskbarTheme::KineticLiquidMercury,
        TaskbarTheme::KineticHydroChamber,
        TaskbarTheme::KineticQuantumCollider,
        TaskbarTheme::KineticBiolumAbyss,
        TaskbarTheme::KineticSynthTrampoline,
    ];

    pub const INTERACTIVE_FOLDER: [TaskbarTheme; 6] = [
        TaskbarTheme::HoverSnowfall,
        TaskbarTheme::HoverInferno,
        TaskbarTheme::HoverWaterRipples,
        TaskbarTheme::HoverSakuraWind,
        TaskbarTheme::HoverNebulaStardust,
        TaskbarTheme::HoverNeonPlasma,
    ];

    pub const LIVE_FOLDER: [TaskbarTheme; 8] = [
        TaskbarTheme::AutumnCrystal,
        TaskbarTheme::WallpaperGlass,
        TaskbarTheme::FrostedSplit,
        TaskbarTheme::AuroraBorealis,
        TaskbarTheme::CyberNeonDock,
        TaskbarTheme::SunsetEmber,
        TaskbarTheme::LiquidChrome,
        TaskbarTheme::StarlightMinimal,
    ];

    pub const MUSIC_FOLDER: [TaskbarTheme; 6] = [
        TaskbarTheme::LiveMusicBars,
        TaskbarTheme::NeonWave,
        TaskbarTheme::PureClearPulse,
        TaskbarTheme::MirrorBeatPill,
        TaskbarTheme::BassPulseSplit,
        TaskbarTheme::VuPeakStudio,
    ];

    pub fn in_folder(folder: TaskbarThemeFolder) -> &'static [TaskbarTheme] {
        match folder {
            TaskbarThemeFolder::MacGlass => &Self::MAC_GLASS_FOLDER,
            TaskbarThemeFolder::ArtisanCollector => &Self::ARTISAN_COLLECTOR_FOLDER,
            TaskbarThemeFolder::CleanMinimal => &Self::CLEAN_MINIMAL_FOLDER,
            TaskbarThemeFolder::RealisticMaterials => &Self::REALISTIC_FOLDER,
            TaskbarThemeFolder::InteractiveDocks => &Self::INTERACTIVE_DOCKS_FOLDER,
            TaskbarThemeFolder::OsDocks => &Self::OS_DOCKS_FOLDER,
            TaskbarThemeFolder::KineticThemes => &Self::KINETIC_FOLDER,
            TaskbarThemeFolder::InteractiveElements => &Self::INTERACTIVE_FOLDER,
            TaskbarThemeFolder::LiveThemes => &Self::LIVE_FOLDER,
            TaskbarThemeFolder::MusicThemes => &Self::MUSIC_FOLDER,
            TaskbarThemeFolder::All => &Self::ALL,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TaskbarTheme::MacTahoeLiquidClear => "mac_tahoe_liquid_clear",
            TaskbarTheme::MacTahoeLiquidDark => "mac_tahoe_liquid_dark",
            TaskbarTheme::MacSequoiaFrostLight => "mac_sequoia_frost_light",
            TaskbarTheme::MacSequoiaFrostDark => "mac_sequoia_frost_dark",
            TaskbarTheme::MacTahoeTintedGlass => "mac_tahoe_tinted_glass",
            TaskbarTheme::MacVisionOpticalGlass => "mac_vision_optical_glass",
            TaskbarTheme::Os26LiquidGlassLight => "wh_os26_liquid_glass_light",
            TaskbarTheme::TourbillonNoirDock => "artisan_tourbillon_noir",
            TaskbarTheme::KyotoHinokiDock => "artisan_kyoto_hinoki",
            TaskbarTheme::OrbitalTelemetryDock => "artisan_orbital_telemetry",
            TaskbarTheme::PrismaticCrystalDock => "artisan_prismatic_crystal",
            TaskbarTheme::ObsidianGoldVaultDock => "artisan_obsidian_gold",
            TaskbarTheme::AlabasterBrassDock => "artisan_alabaster_brass",
            TaskbarTheme::Os26LiquidGlassDark => "wh_os26_liquid_glass_dark",
            TaskbarTheme::MatterTilesLight => "wh_matter_tiles_light",
            TaskbarTheme::MatterTilesDark => "wh_matter_tiles_dark",
            TaskbarTheme::OneUiLightChips => "wh_one_ui_light_chips",
            TaskbarTheme::OneUiDarkChips => "wh_one_ui_dark_chips",
            TaskbarTheme::SquircleFrosted => "wh_squircle_frosted",
            TaskbarTheme::BubblesDark => "wh_bubbles_dark",
            TaskbarTheme::BubblesLight => "wh_bubbles_light",
            TaskbarTheme::PillsDetached => "wh_pills_detached",
            TaskbarTheme::RosePineTiles => "wh_rose_pine_tiles",
            TaskbarTheme::CatppuccinTiles => "wh_catppuccin_tiles",
            TaskbarTheme::LiquidGlassClear => "wh_liquid_glass_clear",
            TaskbarTheme::DockLikeLight => "wh_docklike_light",
            TaskbarTheme::DockLikeDark => "wh_docklike_dark",
            TaskbarTheme::BlobLight => "wh_blob_light",
            TaskbarTheme::LuminosityFloat => "wh_luminosity_float",
            TaskbarTheme::BorderlessGhost => "wh_borderless_ghost",
            TaskbarTheme::AerisGlassLight => "wh_aeris_glass_light",
            TaskbarTheme::CleanSlateCards => "wh_clean_slate_cards",
            TaskbarTheme::BrushedTitaniumDock => "real_brushed_titanium",
            TaskbarTheme::VacuumTubeHiFiDock => "real_vacuum_tube_hifi",
            TaskbarTheme::SwissHorologyDock => "real_swiss_horology",
            TaskbarTheme::SaddleLeatherDock => "real_saddle_leather",
            TaskbarTheme::ObsidianCarbonDock => "real_obsidian_carbon",
            TaskbarTheme::VintageCassetteDock => "real_vintage_cassette",
            TaskbarTheme::RealisticWaterDock => "real_crystal_water",
            TaskbarTheme::RainWindowDock => "real_rain_window",
            TaskbarTheme::OceanTideDock => "real_ocean_tide",
            TaskbarTheme::ZenCalmMistDock => "real_zen_calm_mist",
            TaskbarTheme::CalmKoiPondDock => "real_calm_koi_pond",
            TaskbarTheme::SunlitForestCanopyDock => "real_forest_sunbeams",
            TaskbarTheme::CarraraMarbleDock => "real_carrara_marble",
            TaskbarTheme::WarmWalnutDeskDock => "real_warm_walnut",
            TaskbarTheme::FrostedGlacierIceDock => "real_glacier_ice",
            TaskbarTheme::SilkLinenCalmDock => "real_silk_linen_calm",
            TaskbarTheme::AbyssalTrenchDock => "real_abyssal_trench",
            TaskbarTheme::GoldenHourHorizonDock => "real_golden_hour_coast",
            TaskbarTheme::QuartzShellDock => "quartz_shell_dock",
            TaskbarTheme::CyberpunkHudDock => "dock_cyberpunk_hud",
            TaskbarTheme::DynamicCapsuleDock => "dock_dynamic_capsule",
            TaskbarTheme::FrutigerAquaDock => "dock_frutiger_aqua",
            TaskbarTheme::InvisibleGhostDock => "dock_invisible_ghost",
            TaskbarTheme::AuroraRibbonDock => "dock_aurora_ribbon",
            TaskbarTheme::NextSlatePlankDock => "dock_next_slate",
            TaskbarTheme::KumikoWoodDock => "dock_kumiko_wood",
            TaskbarTheme::LiquidChromeDock => "dock_liquid_chrome",
            TaskbarTheme::SakuraBreezeDock => "dock_sakura_breeze",
            TaskbarTheme::SolsticeAstrolabeDock => "dock_solstice_astrolabe",
            TaskbarTheme::VaporwaveHorizonDock => "dock_vaporwave_horizon",
            TaskbarTheme::EditorialPaperDock => "dock_editorial_paper",
            TaskbarTheme::BiolumAbyssDock => "dock_biolum_abyss",
            TaskbarTheme::TerminalPhosphorDock => "dock_terminal_phosphor",
            TaskbarTheme::PrismRefractionDock => "dock_prism_refraction",
            TaskbarTheme::ObsidianEmberDock => "dock_obsidian_ember",
            TaskbarTheme::BauhausGeometricDock => "dock_bauhaus_geometric",
            TaskbarTheme::StarfieldWarpDock => "dock_starfield_warp",
            TaskbarTheme::KatanaGlassDock => "dock_katana_glass",
            TaskbarTheme::CupertinoDock => "cupertino_dock",
            TaskbarTheme::DynamicIslandDock => "dynamic_island",
            TaskbarTheme::FrutigerAero7 => "frutiger_aero_7",
            TaskbarTheme::UnixPolybar => "unix_polybar",
            TaskbarTheme::CyberArasakaDeck => "cyber_arasaka_deck",
            TaskbarTheme::Retro95Classic => "retro_95_classic",
            TaskbarTheme::KineticCupertinoWave => "kinetic_cupertino_wave",
            TaskbarTheme::KineticLiquidMercury => "kinetic_liquid_mercury",
            TaskbarTheme::KineticHydroChamber => "kinetic_hydro_chamber",
            TaskbarTheme::KineticQuantumCollider => "kinetic_quantum_collider",
            TaskbarTheme::KineticBiolumAbyss => "kinetic_biolum_abyss",
            TaskbarTheme::KineticSynthTrampoline => "kinetic_synth_trampoline",
            TaskbarTheme::HoverSnowfall => "hover_snowfall",
            TaskbarTheme::HoverInferno => "hover_inferno",
            TaskbarTheme::HoverWaterRipples => "hover_water",
            TaskbarTheme::HoverSakuraWind => "hover_sakura",
            TaskbarTheme::HoverNebulaStardust => "hover_cosmic",
            TaskbarTheme::HoverNeonPlasma => "hover_plasma",
            TaskbarTheme::AutumnCrystal => "autumn_crystal",
            TaskbarTheme::WallpaperGlass => "wallpaper_glass",
            TaskbarTheme::FrostedSplit => "frosted_split",
            TaskbarTheme::AuroraBorealis => "aurora_borealis",
            TaskbarTheme::CyberNeonDock => "cyber_neon_dock",
            TaskbarTheme::SunsetEmber => "sunset_ember",
            TaskbarTheme::LiquidChrome => "liquid_chrome",
            TaskbarTheme::StarlightMinimal => "starlight_minimal",
            TaskbarTheme::LiveMusicBars => "live_music_bars",
            TaskbarTheme::NeonWave => "neon_wave",
            TaskbarTheme::PureClearPulse => "pure_clear_pulse",
            TaskbarTheme::MirrorBeatPill => "mirror_beat_pill",
            TaskbarTheme::BassPulseSplit => "bass_pulse_split",
            TaskbarTheme::VuPeakStudio => "vu_peak_studio",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "wh_os26_liquid_glass_light" | "os26_liquid_glass_light" | "liquid_glass_light" => {
                TaskbarTheme::Os26LiquidGlassLight
            }
            "wh_os26_liquid_glass_dark" | "os26_liquid_glass_dark" | "liquid_glass_dark" => {
                TaskbarTheme::Os26LiquidGlassDark
            }
            "wh_matter_tiles_light" | "matter_light" | "matter_tiles_light" => {
                TaskbarTheme::MatterTilesLight
            }
            "wh_matter_tiles_dark" | "matter_dark" | "matter" => TaskbarTheme::MatterTilesDark,
            "wh_one_ui_light_chips" | "one_ui_light_chips" | "one_ui" => {
                TaskbarTheme::OneUiLightChips
            }
            "wh_one_ui_dark_chips" | "one_ui_dark_chips" => TaskbarTheme::OneUiDarkChips,
            "wh_squircle_frosted" | "squircle_frosted" | "squircle" => {
                TaskbarTheme::SquircleFrosted
            }
            "wh_bubbles_dark" | "bubbles_dark" | "bubbles" => TaskbarTheme::BubblesDark,
            "wh_bubbles_light" | "bubbles_light" => TaskbarTheme::BubblesLight,
            "wh_pills_detached" | "pills_detached" | "pills" => TaskbarTheme::PillsDetached,
            "wh_rose_pine_tiles" | "rose_pine_tiles" | "rose_pine" => TaskbarTheme::RosePineTiles,
            "wh_catppuccin_tiles" | "catppuccin_tiles" | "catppuccin" => {
                TaskbarTheme::CatppuccinTiles
            }
            "wh_liquid_glass_clear" | "liquid_glass_clear" | "liquid_glass_2" => {
                TaskbarTheme::LiquidGlassClear
            }
            "wh_docklike_light" | "docklike_light" => TaskbarTheme::DockLikeLight,
            "wh_docklike_dark" | "docklike_dark" | "docklike" => TaskbarTheme::DockLikeDark,
            "wh_blob_light" | "blob_light" | "blob" => TaskbarTheme::BlobLight,
            "wh_luminosity_float" | "luminosity_float" | "luminosity" => {
                TaskbarTheme::LuminosityFloat
            }
            "wh_borderless_ghost" | "borderless_ghost" | "borderless" => {
                TaskbarTheme::BorderlessGhost
            }
            "wh_aeris_glass_light" | "aeris_glass_light" | "aeris" => TaskbarTheme::AerisGlassLight,
            "wh_clean_slate_cards" | "clean_slate_cards" | "clean_slate" => {
                TaskbarTheme::CleanSlateCards
            }
            "real_brushed_titanium" | "brushed_titanium" => TaskbarTheme::BrushedTitaniumDock,
            "real_vacuum_tube_hifi" | "vacuum_tube_hifi" => TaskbarTheme::VacuumTubeHiFiDock,
            "real_swiss_horology" | "swiss_horology" => TaskbarTheme::SwissHorologyDock,
            "real_saddle_leather" | "saddle_leather" => TaskbarTheme::SaddleLeatherDock,
            "real_obsidian_carbon" | "obsidian_carbon" => TaskbarTheme::ObsidianCarbonDock,
            "real_vintage_cassette" | "vintage_cassette" => TaskbarTheme::VintageCassetteDock,
            "real_crystal_water" | "realistic_water" | "crystal_water" => TaskbarTheme::RealisticWaterDock,
            "real_rain_window" | "rain_window" => TaskbarTheme::RainWindowDock,
            "real_ocean_tide" | "ocean_tide" => TaskbarTheme::OceanTideDock,
            "real_zen_calm_mist" | "zen_calm" | "realistic_calm" => TaskbarTheme::ZenCalmMistDock,
            "real_calm_koi_pond" | "koi_pond" => TaskbarTheme::CalmKoiPondDock,
            "real_forest_sunbeams" | "forest_sunbeams" => TaskbarTheme::SunlitForestCanopyDock,
            "real_carrara_marble" | "carrara_marble" => TaskbarTheme::CarraraMarbleDock,
            "real_warm_walnut" | "warm_walnut" => TaskbarTheme::WarmWalnutDeskDock,
            "real_glacier_ice" | "glacier_ice" => TaskbarTheme::FrostedGlacierIceDock,
            "real_silk_linen_calm" | "silk_linen" => TaskbarTheme::SilkLinenCalmDock,
            "real_abyssal_trench" | "abyssal_trench" | "deep_abyssal_trench" => {
                TaskbarTheme::AbyssalTrenchDock
            }
            "real_golden_hour_coast" | "golden_hour_horizon" | "golden_hour" => {
                TaskbarTheme::GoldenHourHorizonDock
            }
            "quartz_shell_dock" | "quartz_fisheye_dock" | "shell_dock" => {
                TaskbarTheme::QuartzShellDock
            }
            "dock_cyberpunk_hud" => TaskbarTheme::CyberpunkHudDock,
            "dock_dynamic_capsule" => TaskbarTheme::DynamicCapsuleDock,
            "dock_frutiger_aqua" => TaskbarTheme::FrutigerAquaDock,
            "dock_invisible_ghost" => TaskbarTheme::InvisibleGhostDock,
            "dock_aurora_ribbon" => TaskbarTheme::AuroraRibbonDock,
            "dock_next_slate" => TaskbarTheme::NextSlatePlankDock,
            "dock_kumiko_wood" => TaskbarTheme::KumikoWoodDock,
            "dock_liquid_chrome" => TaskbarTheme::LiquidChromeDock,
            "dock_sakura_breeze" => TaskbarTheme::SakuraBreezeDock,
            "dock_solstice_astrolabe" => TaskbarTheme::SolsticeAstrolabeDock,
            "dock_vaporwave_horizon" => TaskbarTheme::VaporwaveHorizonDock,
            "dock_editorial_paper" => TaskbarTheme::EditorialPaperDock,
            "dock_biolum_abyss" => TaskbarTheme::BiolumAbyssDock,
            "dock_terminal_phosphor" => TaskbarTheme::TerminalPhosphorDock,
            "dock_prism_refraction" => TaskbarTheme::PrismRefractionDock,
            "dock_obsidian_ember" => TaskbarTheme::ObsidianEmberDock,
            "dock_bauhaus_geometric" => TaskbarTheme::BauhausGeometricDock,
            "dock_starfield_warp" => TaskbarTheme::StarfieldWarpDock,
            "dock_katana_glass" | "katana_glass" | "katana_dock" => TaskbarTheme::KatanaGlassDock,
            "cupertino_dock" | "macos_dock" | "cupertino" => TaskbarTheme::CupertinoDock,
            "dynamic_island" | "chromeos" => TaskbarTheme::DynamicIslandDock,
            "frutiger_aero_7" | "aero7" | "win7" => TaskbarTheme::FrutigerAero7,
            "unix_polybar" | "polybar" | "hyprland" => TaskbarTheme::UnixPolybar,
            "cyber_arasaka_deck" | "arasaka" => TaskbarTheme::CyberArasakaDeck,
            "retro_95_classic" | "retro95" | "win95" => TaskbarTheme::Retro95Classic,
            "kinetic_cupertino_wave" | "mac_wave" => TaskbarTheme::KineticCupertinoWave,
            "kinetic_liquid_mercury" | "mercury" => TaskbarTheme::KineticLiquidMercury,
            "kinetic_hydro_chamber" | "hydro_bubbles" => TaskbarTheme::KineticHydroChamber,
            "kinetic_quantum_collider" | "quantum" => TaskbarTheme::KineticQuantumCollider,
            "kinetic_biolum_abyss" | "biolum" => TaskbarTheme::KineticBiolumAbyss,
            "kinetic_synth_trampoline" | "synth_grid" => TaskbarTheme::KineticSynthTrampoline,
            "hover_snowfall" | "snowfall" => TaskbarTheme::HoverSnowfall,
            "hover_inferno" | "inferno" => TaskbarTheme::HoverInferno,
            "hover_water" | "water" => TaskbarTheme::HoverWaterRipples,
            "hover_sakura" | "sakura" => TaskbarTheme::HoverSakuraWind,
            "hover_cosmic" | "cosmic" => TaskbarTheme::HoverNebulaStardust,
            "hover_plasma" | "plasma" => TaskbarTheme::HoverNeonPlasma,
            "wallpaper_glass" => TaskbarTheme::WallpaperGlass,
            "frosted_split" => TaskbarTheme::FrostedSplit,
            "aurora_borealis" => TaskbarTheme::AuroraBorealis,
            "cyber_neon_dock" => TaskbarTheme::CyberNeonDock,
            "sunset_ember" => TaskbarTheme::SunsetEmber,
            "liquid_chrome" => TaskbarTheme::LiquidChrome,
            "starlight_minimal" => TaskbarTheme::StarlightMinimal,
            "live_music_bars" => TaskbarTheme::LiveMusicBars,
            "neon_wave" => TaskbarTheme::NeonWave,
            "pure_clear_pulse" => TaskbarTheme::PureClearPulse,
            "mirror_beat_pill" => TaskbarTheme::MirrorBeatPill,
            "bass_pulse_split" => TaskbarTheme::BassPulseSplit,
            "artisan_tourbillon_noir" | "tourbillon_noir" => TaskbarTheme::TourbillonNoirDock,
            "artisan_kyoto_hinoki" | "kyoto_hinoki" => TaskbarTheme::KyotoHinokiDock,
            "artisan_orbital_telemetry" | "orbital_telemetry" => TaskbarTheme::OrbitalTelemetryDock,
            "artisan_prismatic_crystal" | "prismatic_crystal" => TaskbarTheme::PrismaticCrystalDock,
            "artisan_obsidian_gold" | "obsidian_gold" => TaskbarTheme::ObsidianGoldVaultDock,
            "artisan_alabaster_brass" | "alabaster_brass" => TaskbarTheme::AlabasterBrassDock,
            "mac_tahoe_liquid_clear" | "tahoe_liquid_clear" | "tahoe_clear" => {
                TaskbarTheme::MacTahoeLiquidClear
            }
            "mac_tahoe_liquid_dark" | "tahoe_liquid_dark" | "tahoe_dark" => {
                TaskbarTheme::MacTahoeLiquidDark
            }
            "mac_sequoia_frost_light" | "sequoia_light" | "sequoia_glass_light" => {
                TaskbarTheme::MacSequoiaFrostLight
            }
            "mac_sequoia_frost_dark" | "sequoia_dark" | "sequoia_glass_dark" => {
                TaskbarTheme::MacSequoiaFrostDark
            }
            "mac_tahoe_tinted_glass" | "tahoe_tinted" | "tahoe_adaptive" => {
                TaskbarTheme::MacTahoeTintedGlass
            }
            "mac_vision_optical_glass" | "visionos_glass" | "vision_glass" => {
                TaskbarTheme::MacVisionOpticalGlass
            }
            "vu_peak_studio" => TaskbarTheme::VuPeakStudio,
            _ => TaskbarTheme::AutumnCrystal,
        }
    }

    pub fn from_opt_str(s: &str) -> Option<Self> {
        let low = s.trim().to_ascii_lowercase();
        if low.is_empty() || low == "inherit" || low == "none" || low == "default" {
            None
        } else {
            Some(Self::from_str(&low))
        }
    }

    pub fn opt_to_str(opt: Option<Self>) -> &'static str {
        match opt {
            Some(t) => t.as_str(),
            None => "inherit",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TaskbarTheme::Os26LiquidGlassLight => "OS26 Liquid Glass Light",
            TaskbarTheme::Os26LiquidGlassDark => "OS26 Liquid Glass Dark",
            TaskbarTheme::MatterTilesLight => "Matter Tiles Light",
            TaskbarTheme::MatterTilesDark => "Matter Tiles Dark",
            TaskbarTheme::OneUiLightChips => "One UI Light Chips",
            TaskbarTheme::OneUiDarkChips => "One UI Dark Chips",
            TaskbarTheme::SquircleFrosted => "Squircle Frosted",
            TaskbarTheme::BubblesDark => "Bubbles Dark",
            TaskbarTheme::BubblesLight => "Bubbles Light",
            TaskbarTheme::PillsDetached => "Pills Detached",
            TaskbarTheme::RosePineTiles => "Rose Pine Tiles",
            TaskbarTheme::CatppuccinTiles => "Catppuccin Tiles",
            TaskbarTheme::LiquidGlassClear => "Liquid Glass Clear",
            TaskbarTheme::DockLikeLight => "DockLike Light",
            TaskbarTheme::DockLikeDark => "DockLike Dark",
            TaskbarTheme::BlobLight => "Blob Light",
            TaskbarTheme::LuminosityFloat => "Luminosity Float",
            TaskbarTheme::BorderlessGhost => "Borderless Ghost",
            TaskbarTheme::AerisGlassLight => "Aeris Glass Light",
            TaskbarTheme::CleanSlateCards => "Clean Slate Cards",
            TaskbarTheme::BrushedTitaniumDock => "Titanium CNC Machined",
            TaskbarTheme::VacuumTubeHiFiDock => "Audiophile Vacuum Tube",
            TaskbarTheme::SwissHorologyDock => "Swiss Haute Horlogerie",
            TaskbarTheme::SaddleLeatherDock => "Saddle-Stitched Leather",
            TaskbarTheme::ObsidianCarbonDock => "Leica Matte Carbon",
            TaskbarTheme::VintageCassetteDock => "Cassette Futurism 1984",
            TaskbarTheme::RealisticWaterDock => "Crystal Lagoon Water",
            TaskbarTheme::RainWindowDock => "Rainy Glass Window",
            TaskbarTheme::OceanTideDock => "Deep Ocean Tide",
            TaskbarTheme::ZenCalmMistDock => "Zen Morning Mist",
            TaskbarTheme::CalmKoiPondDock => "Tranquil Koi Pond",
            TaskbarTheme::SunlitForestCanopyDock => "Forest Sunbeams",
            TaskbarTheme::CarraraMarbleDock => "Carrara Marble & Gold",
            TaskbarTheme::WarmWalnutDeskDock => "Oiled Walnut Wood",
            TaskbarTheme::FrostedGlacierIceDock => "Nordic Glacial Ice",
            TaskbarTheme::SilkLinenCalmDock => "Warm Linen & Dusk",
            TaskbarTheme::AbyssalTrenchDock => "Deep Abyssal Trench",
            TaskbarTheme::GoldenHourHorizonDock => "Golden Hour Horizon",
            TaskbarTheme::QuartzShellDock => "Quartz Fish-Eye Dock",
            TaskbarTheme::CyberpunkHudDock => "Cyberpunk HUD Deck",
            TaskbarTheme::DynamicCapsuleDock => "Dynamic Island Pill",
            TaskbarTheme::FrutigerAquaDock => "Frutiger Aqua Gloss",
            TaskbarTheme::InvisibleGhostDock => "Invisible Ghost Float",
            TaskbarTheme::AuroraRibbonDock => "Aurora Silk Ribbon",
            TaskbarTheme::NextSlatePlankDock => "NeXT Slate Plank",
            TaskbarTheme::KumikoWoodDock => "Kumiko Hinoki Craft",
            TaskbarTheme::LiquidChromeDock => "Liquid Quicksilver",
            TaskbarTheme::SakuraBreezeDock => "Sakura Twilight Breeze",
            TaskbarTheme::SolsticeAstrolabeDock => "Solstice Astrolabe",
            TaskbarTheme::VaporwaveHorizonDock => "Outrun Vapor Grid",
            TaskbarTheme::EditorialPaperDock => "Swiss Editorial E-Ink",
            TaskbarTheme::BiolumAbyssDock => "Abyssal Biolume",
            TaskbarTheme::TerminalPhosphorDock => "Phosphor CRT Scope",
            TaskbarTheme::PrismRefractionDock => "Crystal Prism Facet",
            TaskbarTheme::ObsidianEmberDock => "Volcanic Obsidian",
            TaskbarTheme::BauhausGeometricDock => "Bauhaus Construct",
            TaskbarTheme::StarfieldWarpDock => "Deep-Space Telemetry",
            TaskbarTheme::KatanaGlassDock => "Katana Smoked Glass",
            TaskbarTheme::CupertinoDock => "Cupertino Quartz Dock",
            TaskbarTheme::DynamicIslandDock => "Dynamic Island Shelf",
            TaskbarTheme::FrutigerAero7 => "Frutiger Aero 7 Glass",
            TaskbarTheme::UnixPolybar => "UnixPorn Polybar",
            TaskbarTheme::CyberArasakaDeck => "Cyberpunk HUD Deck",
            TaskbarTheme::Retro95Classic => "Retro 95 Classic",
            TaskbarTheme::KineticCupertinoWave => "Cupertino Kinetic Wave",
            TaskbarTheme::KineticLiquidMercury => "Liquid Quicksilver",
            TaskbarTheme::KineticHydroChamber => "Hydro Fluid Chamber",
            TaskbarTheme::KineticQuantumCollider => "Quantum Collider",
            TaskbarTheme::KineticBiolumAbyss => "Abyssal Bioluminescence",
            TaskbarTheme::KineticSynthTrampoline => "Synthwave Grid Warp",
            TaskbarTheme::HoverSnowfall => "Winter Snowfall",
            TaskbarTheme::HoverInferno => "Hearth Inferno",
            TaskbarTheme::HoverWaterRipples => "Liquid Caustics",
            TaskbarTheme::HoverSakuraWind => "Sakura Breeze",
            TaskbarTheme::HoverNebulaStardust => "Cosmic Gravity",
            TaskbarTheme::HoverNeonPlasma => "Tesla Plasma",
            TaskbarTheme::AutumnCrystal => "Autumn Crystal",
            TaskbarTheme::WallpaperGlass => "Wallpaper Live Glass",
            TaskbarTheme::FrostedSplit => "Frosted Split Pills",
            TaskbarTheme::AuroraBorealis => "Aurora Borealis",
            TaskbarTheme::CyberNeonDock => "Cyberpunk HUD Dock",
            TaskbarTheme::SunsetEmber => "Sunset Ember Drift",
            TaskbarTheme::LiquidChrome => "Liquid Chrome Island",
            TaskbarTheme::StarlightMinimal => "Starlight Minimal",
            TaskbarTheme::LiveMusicBars => "Live Music Bars",
            TaskbarTheme::NeonWave => "Neon Sound Wave",
            TaskbarTheme::PureClearPulse => "Invisible Floating",
            TaskbarTheme::MirrorBeatPill => "Mirror Beat Capsule",
            TaskbarTheme::BassPulseSplit => "Bass Pulse Split",
            TaskbarTheme::TourbillonNoirDock => "Tourbillon Noir",
            TaskbarTheme::KyotoHinokiDock => "Kyoto Hinoki Atelier",
            TaskbarTheme::OrbitalTelemetryDock => "Orbital Telemetry MK-II",
            TaskbarTheme::PrismaticCrystalDock => "Prismatic Crystal",
            TaskbarTheme::ObsidianGoldVaultDock => "Obsidian & 24K Gold",
            TaskbarTheme::AlabasterBrassDock => "Alabaster & Brass",
            TaskbarTheme::MacTahoeLiquidClear => "Liquid Lens Clear",
            TaskbarTheme::MacTahoeLiquidDark => "Liquid Obsidian Dark",
            TaskbarTheme::MacSequoiaFrostLight => "Frosted Glass Light",
            TaskbarTheme::MacSequoiaFrostDark => "Frosted Glass Dark",
            TaskbarTheme::MacTahoeTintedGlass => "Adaptive Liquid Tint",
            TaskbarTheme::MacVisionOpticalGlass => "Spatial Optical Glass",
            TaskbarTheme::VuPeakStudio => "Studio VU Peaks",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            TaskbarTheme::Os26LiquidGlassLight => "Light Glass",
            TaskbarTheme::Os26LiquidGlassDark => "Liquid Glass",
            TaskbarTheme::MatterTilesLight => "Light Tiles",
            TaskbarTheme::MatterTilesDark => "Float Tiles",
            TaskbarTheme::OneUiLightChips => "One UI 8.5",
            TaskbarTheme::OneUiDarkChips => "Light Rail",
            TaskbarTheme::SquircleFrosted => "Squircle",
            TaskbarTheme::BubblesDark => "Circles",
            TaskbarTheme::BubblesLight => "Light Circles",
            TaskbarTheme::PillsDetached => "Pills",
            TaskbarTheme::RosePineTiles => "Rose Pine",
            TaskbarTheme::CatppuccinTiles => "Mocha Tiles",
            TaskbarTheme::LiquidGlassClear => "Clear Glass",
            TaskbarTheme::DockLikeLight => "Light Dock",
            TaskbarTheme::DockLikeDark => "DockLike",
            TaskbarTheme::BlobLight => "Blob Light",
            TaskbarTheme::LuminosityFloat => "Luminosity",
            TaskbarTheme::BorderlessGhost => "Zero Bar",
            TaskbarTheme::AerisGlassLight => "Aeris Light",
            TaskbarTheme::CleanSlateCards => "CleanSlate",
            TaskbarTheme::TourbillonNoirDock => "Horology",
            TaskbarTheme::KyotoHinokiDock => "Hinoki",
            TaskbarTheme::OrbitalTelemetryDock => "Orbital",
            TaskbarTheme::PrismaticCrystalDock => "Crystal",
            TaskbarTheme::ObsidianGoldVaultDock => "24K Gold",
            TaskbarTheme::AlabasterBrassDock => "Light Luxury",
            TaskbarTheme::MacTahoeLiquidClear => "Liquid Clear",
            TaskbarTheme::MacTahoeLiquidDark => "Liquid Dark",
            TaskbarTheme::MacSequoiaFrostLight => "Frost Light",
            TaskbarTheme::MacSequoiaFrostDark => "Frost Dark",
            TaskbarTheme::MacTahoeTintedGlass => "Adaptive",
            TaskbarTheme::MacVisionOpticalGlass => "Spatial",
            TaskbarTheme::BrushedTitaniumDock => "Brushed Ti",
            TaskbarTheme::VacuumTubeHiFiDock => "Hi-Fi Tube",
            TaskbarTheme::SwissHorologyDock => "Horology",
            TaskbarTheme::SaddleLeatherDock => "Leather",
            TaskbarTheme::ObsidianCarbonDock => "Carbon 2x2",
            TaskbarTheme::VintageCassetteDock => "Tape 1984",
            TaskbarTheme::RealisticWaterDock => "Live Water",
            TaskbarTheme::RainWindowDock => "Rain Glass",
            TaskbarTheme::OceanTideDock => "Tide Foam",
            TaskbarTheme::ZenCalmMistDock => "Calm Zen",
            TaskbarTheme::CalmKoiPondDock => "Koi Pond",
            TaskbarTheme::SunlitForestCanopyDock => "Calm Woods",
            TaskbarTheme::CarraraMarbleDock => "Marble",
            TaskbarTheme::WarmWalnutDeskDock => "Walnut",
            TaskbarTheme::FrostedGlacierIceDock => "Glacial Ice",
            TaskbarTheme::SilkLinenCalmDock => "Calm Linen",
            TaskbarTheme::AbyssalTrenchDock => "Abyssal",
            TaskbarTheme::GoldenHourHorizonDock => "Golden Hr",
            TaskbarTheme::QuartzShellDock => "Shell Dock",
            TaskbarTheme::CyberpunkHudDock => "Sci-Fi Deck",
            TaskbarTheme::DynamicCapsuleDock => "OLED Pill",
            TaskbarTheme::FrutigerAquaDock => "2000s Gloss",
            TaskbarTheme::InvisibleGhostDock => "Borderless",
            TaskbarTheme::AuroraRibbonDock => "Live Aurora",
            TaskbarTheme::NextSlatePlankDock => "Workstation",
            TaskbarTheme::KumikoWoodDock => "Woodcraft",
            TaskbarTheme::LiquidChromeDock => "Molten Metal",
            TaskbarTheme::SakuraBreezeDock => "Blossom",
            TaskbarTheme::SolsticeAstrolabeDock => "Brass Clock",
            TaskbarTheme::VaporwaveHorizonDock => "80s Horizon",
            TaskbarTheme::EditorialPaperDock => "Paper Ink",
            TaskbarTheme::BiolumAbyssDock => "Deep Sea",
            TaskbarTheme::TerminalPhosphorDock => "P31 CRT",
            TaskbarTheme::PrismRefractionDock => "Dispersion",
            TaskbarTheme::ObsidianEmberDock => "Magma Forge",
            TaskbarTheme::BauhausGeometricDock => "Modernist",
            TaskbarTheme::StarfieldWarpDock => "Warp Flight",
            TaskbarTheme::KatanaGlassDock => "Minimal Glass",
            TaskbarTheme::CupertinoDock => "Glass Dock",
            TaskbarTheme::DynamicIslandDock => "Island OS",
            TaskbarTheme::FrutigerAero7 => "Win7 Aero",
            TaskbarTheme::UnixPolybar => "Hyprland",
            TaskbarTheme::CyberArasakaDeck => "Chamfer HUD",
            TaskbarTheme::Retro95Classic => "90s Bevel",
            TaskbarTheme::KineticCupertinoWave => "Spring Wave",
            TaskbarTheme::KineticLiquidMercury => "Fluid Metal",
            TaskbarTheme::KineticHydroChamber => "Live Bubbles",
            TaskbarTheme::KineticQuantumCollider => "Beam Clash",
            TaskbarTheme::KineticBiolumAbyss => "Living Glow",
            TaskbarTheme::KineticSynthTrampoline => "3D Grid Warp",
            TaskbarTheme::HoverSnowfall => "Hover Snow",
            TaskbarTheme::HoverInferno => "Hover Fire",
            TaskbarTheme::HoverWaterRipples => "Hover Water",
            TaskbarTheme::HoverSakuraWind => "Hover Wind",
            TaskbarTheme::HoverNebulaStardust => "Hover Gravity",
            TaskbarTheme::HoverNeonPlasma => "Hover Plasma",
            TaskbarTheme::AutumnCrystal => "Classic #1",
            TaskbarTheme::WallpaperGlass => "Live BG",
            TaskbarTheme::FrostedSplit => "Frost Blur",
            TaskbarTheme::AuroraBorealis => "Live Silk",
            TaskbarTheme::CyberNeonDock => "Live HUD",
            TaskbarTheme::SunsetEmber => "Live Embers",
            TaskbarTheme::LiquidChrome => "Live Sheen",
            TaskbarTheme::StarlightMinimal => "Live Stars",
            TaskbarTheme::LiveMusicBars => "Music EQ",
            TaskbarTheme::NeonWave => "Music Wave",
            TaskbarTheme::PureClearPulse => "Music Float",
            TaskbarTheme::MirrorBeatPill => "Music Mirror",
            TaskbarTheme::BassPulseSplit => "Music Rim",
            TaskbarTheme::VuPeakStudio => "Music VU",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            TaskbarTheme::Os26LiquidGlassLight => {
                "Clear frost outline rail with luminous white liquid-glass icon keycaps"
            }
            TaskbarTheme::Os26LiquidGlassDark => {
                "Razor-thin glass rail with frosted liquid-glass squircle keycaps & bevels"
            }
            TaskbarTheme::MatterTilesLight => {
                "Zero bar — snow-white floating squircle tiles over wallpaper"
            }
            TaskbarTheme::MatterTilesDark => {
                "Zero bar — dark matte squircle tiles floating over wallpaper"
            }
            TaskbarTheme::OneUiLightChips => {
                "Sleek dark glass rail cradling bright white rounded icon chips"
            }
            TaskbarTheme::OneUiDarkChips => {
                "Airy pearl-frost glass rail cradling crisp dark obsidian icon chips"
            }
            TaskbarTheme::SquircleFrosted => {
                "Zero bar — independent smoky frosted squircle islands per app icon"
            }
            TaskbarTheme::BubblesDark => {
                "Standalone round graphite bubbles with focus ring & tray pill"
            }
            TaskbarTheme::BubblesLight => {
                "Standalone milky-white circular glass bubbles over wallpaper"
            }
            TaskbarTheme::PillsDetached => {
                "Zero bar — detached dark-frosted bordered icon pills floating freely"
            }
            TaskbarTheme::RosePineTiles => {
                "Zero bar — floating Rosé Pine tiles with rose-gold focus border"
            }
            TaskbarTheme::CatppuccinTiles => {
                "Zero bar — Catppuccin Mocha tiles with pastel lavender border"
            }
            TaskbarTheme::LiquidGlassClear => {
                "Ultra-clear stadium glass pill with bright refractive white edge sheen"
            }
            TaskbarTheme::DockLikeLight => {
                "Clean alabaster-white floating DockLike shelf with separate tray island"
            }
            TaskbarTheme::DockLikeDark => {
                "Classic dark navy-slate DockLike shelf with subtle tray separation"
            }
            TaskbarTheme::BlobLight => {
                "Soft ice-gray ribbon with pure-white elevated pill tabs for each app"
            }
            TaskbarTheme::LuminosityFloat => {
                "Wide centered floating frosted pill softly tinted by your wallpaper"
            }
            TaskbarTheme::BorderlessGhost => {
                "Clear floating icons over desktop with whisper-soft readability halo"
            }
            TaskbarTheme::AerisGlassLight => {
                "Full-width crisp icy-white glass bar with flat square translucent blocks"
            }
            TaskbarTheme::CleanSlateCards => {
                "Full-width deep glass bar with dark-frosted bordered app cards"
            }
            TaskbarTheme::TourbillonNoirDock => {
                "Satin titanium & rose-gold skeleton bezel with amber jewel pins"
            }
            TaskbarTheme::KyotoHinokiDock => {
                "Oiled dark walnut & hinoki rail with hairline brass inlay & washi tiles"
            }
            TaskbarTheme::OrbitalTelemetryDock => {
                "Chamfered aerospace stealth deck with cyan brackets & HUD glow"
            }
            TaskbarTheme::PrismaticCrystalDock => {
                "Faceted sapphire crystal glass with dispersion sheen & opal jewels"
            }
            TaskbarTheme::ObsidianGoldVaultDock => {
                "Forged obsidian monolith framed in 24K champagne gold hairlines"
            }
            TaskbarTheme::AlabasterBrassDock => {
                "Sculpted travertine alabaster pill with satin antique brass rails"
            }
            TaskbarTheme::MacTahoeLiquidClear => {
                "Clear refractive liquid-glass lens dock with top meniscus & prism rim"
            }
            TaskbarTheme::MacTahoeLiquidDark => {
                "Smoked obsidian liquid-glass dock with crisp specular rim & depth shadow"
            }
            TaskbarTheme::MacSequoiaFrostLight => {
                "Vibrant luminous light frosted glass dock with crisp 0.5pt hairline edge"
            }
            TaskbarTheme::MacSequoiaFrostDark => {
                "Deep smoky dark frosted glass dock with rich wallpaper color vibrancy"
            }
            TaskbarTheme::MacTahoeTintedGlass => {
                "Adaptive liquid-glass dock softly tinted by your live wallpaper"
            }
            TaskbarTheme::MacVisionOpticalGlass => {
                "Spatial optical glass pill with luminous specular bevel sheen"
            }
            TaskbarTheme::BrushedTitaniumDock => {
                "Anisotropic CNC-milled titanium plank with Torx bolts & bevels"
            }
            TaskbarTheme::VacuumTubeHiFiDock => {
                "Champagne brass hi-fi deck with warm glowing 12AX7 glass tubes"
            }
            TaskbarTheme::SwissHorologyDock => {
                "Guilloche engine-turned midnight bezel with ruby jewel pivots"
            }
            TaskbarTheme::SaddleLeatherDock => {
                "Hand-stitched cognac calfskin strap with antique brass rivets"
            }
            TaskbarTheme::ObsidianCarbonDock => {
                "Stealth matte vulcanite islands with 2x2 twill carbon & ruby dot"
            }
            TaskbarTheme::VintageCassetteDock => {
                "1984 industrial ABS cyberdeck with spinning dual cassette reels"
            }
            TaskbarTheme::RealisticWaterDock => {
                "Sunlit crystal lagoon water with animated caustics & hover ripples"
            }
            TaskbarTheme::RainWindowDock => {
                "Twilight rain-frosted windowpane with refractive 3D droplets"
            }
            TaskbarTheme::OceanTideDock => {
                "Full-edge deep ocean tide swell with lacy translucent sea-foam"
            }
            TaskbarTheme::ZenCalmMistDock => {
                "Ultra-calm misty sage-stone islands with serene raked sand arcs"
            }
            TaskbarTheme::CalmKoiPondDock => {
                "Peaceful jade reflection pond with lily pads & gliding koi fish"
            }
            TaskbarTheme::SunlitForestCanopyDock => {
                "Calm mossy cedar bar with warm sunlit canopy god-rays & pollen"
            }
            TaskbarTheme::CarraraMarbleDock => {
                "Polished white Italian Carrara marble slab with kintsugi gold"
            }
            TaskbarTheme::WarmWalnutDeskDock => {
                "Full-edge hand-oiled American black walnut wood grain desk rail"
            }
            TaskbarTheme::FrostedGlacierIceDock => {
                "Faceted crystalline glacier ice with 45° chromatic prism sheen"
            }
            TaskbarTheme::SilkLinenCalmDock => {
                "Soft woven oatmeal linen islands with stitched dusk calm glow"
            }
            TaskbarTheme::AbyssalTrenchDock => {
                "Deep abyssal liquid density filter with interactive bioluminescent plankton"
            }
            TaskbarTheme::GoldenHourHorizonDock => {
                "Coastal dusk horizon with shimmering solar water parallax reflections"
            }
            TaskbarTheme::QuartzShellDock => {
                "Interactive floating quartz dock with fish-eye zoom & bounce"
            }
            TaskbarTheme::CyberpunkHudDock => {
                "Stepped tactical HUD cockpit with angled slots & clock telemetry"
            }
            TaskbarTheme::DynamicCapsuleDock => {
                "Split 3-island dynamic capsules with telemetry & live clock"
            }
            TaskbarTheme::FrutigerAquaDock => {
                "Full-edge 2009 aqua taskbar with window chips & live clock"
            }
            TaskbarTheme::InvisibleGhostDock => {
                "Zero-bar spotlight icons hovering freely with moonbeam aura"
            }
            TaskbarTheme::AuroraRibbonDock => {
                "Split 3-island aurora bars with silk ribbons & live clock"
            }
            TaskbarTheme::NextSlatePlankDock => {
                "Full-edge brushed workstation taskbar with beveled title tiles"
            }
            TaskbarTheme::KumikoWoodDock => {
                "Walnut joinery bar unfolding shoji lattice labels inline"
            }
            TaskbarTheme::LiquidChromeDock => {
                "Curved liquid quicksilver wave dock with metallic sheen"
            }
            TaskbarTheme::SakuraBreezeDock => {
                "Twilight cherry-blossom wave dock with fluttering petals"
            }
            TaskbarTheme::SolsticeAstrolabeDock => {
                "Brass clockwork console with circular portholes & sundial"
            }
            TaskbarTheme::VaporwaveHorizonDock => {
                "Stepped 80s Outrun synth deck with neon horizon & clock strip"
            }
            TaskbarTheme::EditorialPaperDock => {
                "Flat ivory gallery bar unfolding inline Swiss typography on hover"
            }
            TaskbarTheme::BiolumAbyssDock => {
                "Independent floating abyssal bubbles bobbing without a bar"
            }
            TaskbarTheme::TerminalPhosphorDock => {
                "CRT phosphor console with ASCII status header & [ ] keycaps"
            }
            TaskbarTheme::PrismRefractionDock => {
                "Standalone octagonal crystal prism jewels floating freely"
            }
            TaskbarTheme::ObsidianEmberDock => {
                "Volcanic basalt forge deck with hearth sockets & live sparks"
            }
            TaskbarTheme::BauhausGeometricDock => {
                "Modernist primary block tiles sliding open inline names on hover"
            }
            TaskbarTheme::StarfieldWarpDock => {
                "Split 3-island space cockpit bar with live clock & warp stars"
            }
            TaskbarTheme::KatanaGlassDock => {
                "Ultra-minimal unified smoked-silver floating glass dock (0% idle CPU)"
            }
            TaskbarTheme::CupertinoDock => "Floating Mac-style quartz glass shelf with dock divider",
            TaskbarTheme::DynamicIslandDock => "Compact matte obsidian capsule with LED indicator",
            TaskbarTheme::FrutigerAero7 => "2009 aqua gloss bar with specular horizon sheen",
            TaskbarTheme::UnixPolybar => "Minimal Linux chips with pastel accents & workspaces",
            TaskbarTheme::CyberArasakaDeck => "45-degree chamfered octagonal HUD with corner brackets",
            TaskbarTheme::Retro95Classic => "Classic 3D beveled slate chrome & sunken tray frame",
            TaskbarTheme::KineticCupertinoWave => "Mac dock lip swells & ripples toward cursor on spring",
            TaskbarTheme::KineticLiquidMercury => "Molten liquid chrome splits & flings mirror droplets",
            TaskbarTheme::KineticHydroChamber => "Buoyant 3D water bubbles swirl in cursor eddies & pop",
            TaskbarTheme::KineticQuantumCollider => "Opposing neon beams bend into cursor to spark clashes",
            TaskbarTheme::KineticBiolumAbyss => "Abyssal tendrils & plankton ignite in cursor wakes",
            TaskbarTheme::KineticSynthTrampoline => "80s neon wireframe grid bends & springs under hover",
            TaskbarTheme::HoverSnowfall => "Crystalline snowflakes swirl & gust off mouse wake",
            TaskbarTheme::HoverInferno => "Roaring flames bend & ignite bright sparks on hover",
            TaskbarTheme::HoverWaterRipples => "Caustic water pool with mouse-carved ring ripples",
            TaskbarTheme::HoverSakuraWind => "Tumbling cherry petals scatter & spin in cursor breeze",
            TaskbarTheme::HoverNebulaStardust => "Gravity lens orbits stars & comets toward pointer",
            TaskbarTheme::HoverNeonPlasma => "Ionized plasma filaments arc & snap to mouse touch",
            TaskbarTheme::AutumnCrystal => "Unified clear crystal capsule with amber glow rim",
            TaskbarTheme::WallpaperGlass => "Live video passthrough + wallpaper-matched accent",
            TaskbarTheme::FrostedSplit => "Separate dock & tray capsules with reactive lip",
            TaskbarTheme::AuroraBorealis => "Flowing northern-lights silk ribbons across capsule",
            TaskbarTheme::CyberNeonDock => "Tech HUD brackets + sweeping neon laser scanner",
            TaskbarTheme::SunsetEmber => "Warm golden firefly embers drifting behind icons",
            TaskbarTheme::LiquidChrome => "Metallic mirror capsule with sweeping light sheen",
            TaskbarTheme::StarlightMinimal => "Twinkling starlight constellation nodes & threads",
            TaskbarTheme::LiveMusicBars => "Real-time equalizer music bars dancing behind icons",
            TaskbarTheme::NeonWave => "Smooth dual-ribbon GPU audio waveform across bar",
            TaskbarTheme::PureClearPulse => "Zero card backdrop — icons & beat bars over video",
            TaskbarTheme::MirrorBeatPill => "Center-out symmetrical studio spectrum inside pill",
            TaskbarTheme::BassPulseSplit => "Split frosted pills with beat-reactive neon rim",
            TaskbarTheme::VuPeakStudio => "Full-bar studio LED equalizer with peak-hold caps",
        }
    }

    pub fn uses_virtual_dock(self) -> bool {
        Self::MAC_GLASS_FOLDER.contains(&self)
            || Self::ARTISAN_COLLECTOR_FOLDER.contains(&self)
            || Self::CLEAN_MINIMAL_FOLDER.contains(&self)
            || Self::INTERACTIVE_DOCKS_FOLDER.contains(&self)
            || Self::REALISTIC_FOLDER.contains(&self)
    }

    /// True for all native-taskbar themes (`Hover FX`, `Kinetic FX`, `Live & Crystal`, `Music Visualizer`,
    /// and `OS & Iconic Docks`) that unlock optional Super-Dock mode (24-96 px icon scaling, centered
    /// Unified Pill with Apps + Tray + Clock together, and Top Bar) without altering native taskbar defaults.
    pub fn supports_super_dock(self) -> bool {
        !self.uses_virtual_dock()
    }

    pub fn is_mac_glass(self) -> bool {
        Self::MAC_GLASS_FOLDER.contains(&self)
    }

    pub fn is_clean_minimal(self) -> bool {
        Self::CLEAN_MINIMAL_FOLDER.contains(&self)
    }

    pub fn is_artisan_collector(self) -> bool {
        Self::ARTISAN_COLLECTOR_FOLDER.contains(&self)
    }

    /// True for Virtual Dock collections that share the paired macOS Top Bar + Clean Dock
    /// architecture (`macOS Glass`, `Clean & Minimal`, and `Artisan Collector`).
    pub fn uses_clean_dock_architecture(self) -> bool {
        self.is_mac_glass() || self.is_clean_minimal() || self.is_artisan_collector()
    }

    #[allow(dead_code)]
    pub fn is_light_surface(self) -> bool {
        matches!(
            self,
            TaskbarTheme::MacTahoeLiquidClear
                | TaskbarTheme::MacSequoiaFrostLight
                | TaskbarTheme::Os26LiquidGlassLight
                | TaskbarTheme::MatterTilesLight
                | TaskbarTheme::OneUiDarkChips
                | TaskbarTheme::BubblesLight
                | TaskbarTheme::DockLikeLight
                | TaskbarTheme::BlobLight
                | TaskbarTheme::AerisGlassLight
                | TaskbarTheme::AlabasterBrassDock
        )
    }

    pub fn uses_icon_pads(self) -> bool {
        matches!(
            self,
            TaskbarTheme::Os26LiquidGlassLight
                | TaskbarTheme::Os26LiquidGlassDark
                | TaskbarTheme::MatterTilesLight
                | TaskbarTheme::MatterTilesDark
                | TaskbarTheme::OneUiLightChips
                | TaskbarTheme::OneUiDarkChips
                | TaskbarTheme::SquircleFrosted
                | TaskbarTheme::BubblesDark
                | TaskbarTheme::BubblesLight
                | TaskbarTheme::PillsDetached
                | TaskbarTheme::RosePineTiles
                | TaskbarTheme::CatppuccinTiles
                | TaskbarTheme::BlobLight
                | TaskbarTheme::AerisGlassLight
                | TaskbarTheme::CleanSlateCards
        )
    }

    /// True for zero-bar Windhawk tile/circle themes where app icons float as independent
    /// individual tiles directly over the desktop wallpaper (no enclosing bar behind `cap_idx == 0`).
    pub fn is_independent_tile_dock(self) -> bool {
        matches!(
            self,
            TaskbarTheme::MatterTilesLight
                | TaskbarTheme::MatterTilesDark
                | TaskbarTheme::SquircleFrosted
                | TaskbarTheme::BubblesDark
                | TaskbarTheme::BubblesLight
                | TaskbarTheme::PillsDetached
                | TaskbarTheme::RosePineTiles
                | TaskbarTheme::CatppuccinTiles
        )
    }

    pub fn preview_preset(self) -> (PillMode, SurfaceMode, u8, bool, TaskbarVizStyle, bool) {
        match self {
            TaskbarTheme::MacTahoeLiquidClear => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                62,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::MacTahoeLiquidDark => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                112,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::MacSequoiaFrostLight => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                96,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::MacSequoiaFrostDark => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                128,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::MacTahoeTintedGlass => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                92,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::MacVisionOpticalGlass => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                84,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::Os26LiquidGlassLight => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                148,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::Os26LiquidGlassDark => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                104,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::MatterTilesLight => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                226,
                false,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::MatterTilesDark => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                228,
                false,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::OneUiLightChips => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                118,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::OneUiDarkChips => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                162,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::SquircleFrosted => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                194,
                false,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::BubblesDark => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                226,
                false,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::BubblesLight => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                220,
                false,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::PillsDetached => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                204,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::RosePineTiles => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                232,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::CatppuccinTiles => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                234,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::LiquidGlassClear => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                62,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::DockLikeLight => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                182,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::DockLikeDark => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                224,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::BlobLight => (
                PillMode::FullBar,
                SurfaceMode::Blur,
                188,
                false,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::LuminosityFloat => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                124,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::BorderlessGhost => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                0,
                false,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::AerisGlassLight => (
                PillMode::FullBar,
                SurfaceMode::Blur,
                172,
                false,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::CleanSlateCards => (
                PillMode::FullBar,
                SurfaceMode::Blur,
                138,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::RealisticWaterDock
            | TaskbarTheme::RainWindowDock
            | TaskbarTheme::OceanTideDock
            | TaskbarTheme::CalmKoiPondDock
            | TaskbarTheme::FrostedGlacierIceDock
            | TaskbarTheme::AbyssalTrenchDock
            | TaskbarTheme::GoldenHourHorizonDock => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                112,
                true,
                TaskbarVizStyle::AmbientGlow,
                false,
            ),
            TaskbarTheme::ZenCalmMistDock
            | TaskbarTheme::SunlitForestCanopyDock
            | TaskbarTheme::SilkLinenCalmDock => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                156,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::TourbillonNoirDock
            | TaskbarTheme::KyotoHinokiDock
            | TaskbarTheme::ObsidianGoldVaultDock
            | TaskbarTheme::AlabasterBrassDock => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                228,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::OrbitalTelemetryDock | TaskbarTheme::PrismaticCrystalDock => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                142,
                true,
                TaskbarVizStyle::AmbientGlow,
                false,
            ),
            TaskbarTheme::BrushedTitaniumDock
            | TaskbarTheme::VacuumTubeHiFiDock
            | TaskbarTheme::SwissHorologyDock
            | TaskbarTheme::SaddleLeatherDock
            | TaskbarTheme::ObsidianCarbonDock
            | TaskbarTheme::VintageCassetteDock
            | TaskbarTheme::CarraraMarbleDock
            | TaskbarTheme::WarmWalnutDeskDock => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                228,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::QuartzShellDock
            | TaskbarTheme::KatanaGlassDock
            | TaskbarTheme::AuroraRibbonDock
            | TaskbarTheme::SakuraBreezeDock
            | TaskbarTheme::BiolumAbyssDock
            | TaskbarTheme::PrismRefractionDock
            | TaskbarTheme::StarfieldWarpDock
            | TaskbarTheme::CupertinoDock => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                66,
                true,
                TaskbarVizStyle::AmbientGlow,
                false,
            ),
            TaskbarTheme::DynamicCapsuleDock => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                228,
                true,
                TaskbarVizStyle::AmbientGlow,
                false,
            ),
            TaskbarTheme::CyberpunkHudDock
            | TaskbarTheme::VaporwaveHorizonDock
            | TaskbarTheme::TerminalPhosphorDock
            | TaskbarTheme::ObsidianEmberDock => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                205,
                true,
                TaskbarVizStyle::AmbientGlow,
                false,
            ),
            TaskbarTheme::FrutigerAquaDock | TaskbarTheme::LiquidChromeDock => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                118,
                true,
                TaskbarVizStyle::AmbientGlow,
                false,
            ),
            TaskbarTheme::InvisibleGhostDock => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                0,
                false,
                TaskbarVizStyle::AmbientGlow,
                false,
            ),
            TaskbarTheme::NextSlatePlankDock
            | TaskbarTheme::KumikoWoodDock
            | TaskbarTheme::SolsticeAstrolabeDock
            | TaskbarTheme::EditorialPaperDock
            | TaskbarTheme::BauhausGeometricDock => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                220,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::DynamicIslandDock => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                222,
                true,
                TaskbarVizStyle::AmbientGlow,
                false,
            ),
            TaskbarTheme::FrutigerAero7 => (
                PillMode::FullBar,
                SurfaceMode::Blur,
                118,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::UnixPolybar => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                212,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::CyberArasakaDeck => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                196,
                true,
                TaskbarVizStyle::CyberScan,
                false,
            ),
            TaskbarTheme::Retro95Classic => (
                PillMode::FullBar,
                SurfaceMode::ClearTint,
                235,
                false,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::KineticCupertinoWave => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                62,
                true,
                TaskbarVizStyle::HoverMacWave,
                false,
            ),
            TaskbarTheme::KineticLiquidMercury => (
                PillMode::UnifiedPill,
                SurfaceMode::Acrylic,
                112,
                true,
                TaskbarVizStyle::HoverMercury,
                false,
            ),
            TaskbarTheme::KineticHydroChamber => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                74,
                true,
                TaskbarVizStyle::HoverHydroBubbles,
                false,
            ),
            TaskbarTheme::KineticQuantumCollider => (
                PillMode::UnifiedPill,
                SurfaceMode::Acrylic,
                122,
                true,
                TaskbarVizStyle::HoverQuantum,
                false,
            ),
            TaskbarTheme::KineticBiolumAbyss => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                88,
                true,
                TaskbarVizStyle::HoverBiolum,
                false,
            ),
            TaskbarTheme::KineticSynthTrampoline => (
                PillMode::UnifiedPill,
                SurfaceMode::Acrylic,
                138,
                true,
                TaskbarVizStyle::HoverSynthGrid,
                false,
            ),
            TaskbarTheme::HoverSnowfall => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                38,
                true,
                TaskbarVizStyle::HoverSnow,
                false,
            ),
            TaskbarTheme::HoverInferno => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                48,
                true,
                TaskbarVizStyle::HoverFire,
                false,
            ),
            TaskbarTheme::HoverWaterRipples => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                42,
                true,
                TaskbarVizStyle::HoverWater,
                false,
            ),
            TaskbarTheme::HoverSakuraWind => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                34,
                true,
                TaskbarVizStyle::HoverSakura,
                false,
            ),
            TaskbarTheme::HoverNebulaStardust => (
                PillMode::UnifiedPill,
                SurfaceMode::Acrylic,
                56,
                true,
                TaskbarVizStyle::HoverCosmic,
                false,
            ),
            TaskbarTheme::HoverNeonPlasma => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                52,
                true,
                TaskbarVizStyle::HoverPlasma,
                false,
            ),
            TaskbarTheme::AutumnCrystal => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                0,
                true,
                TaskbarVizStyle::Off,
                false,
            ),
            TaskbarTheme::WallpaperGlass => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                22,
                true,
                TaskbarVizStyle::AmbientGlow,
                false,
            ),
            TaskbarTheme::FrostedSplit => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                96,
                false,
                TaskbarVizStyle::EdgePulse,
                false,
            ),
            TaskbarTheme::AuroraBorealis => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                36,
                true,
                TaskbarVizStyle::AuroraFlow,
                false,
            ),
            TaskbarTheme::CyberNeonDock => (
                PillMode::UnifiedPill,
                SurfaceMode::Acrylic,
                72,
                true,
                TaskbarVizStyle::CyberScan,
                false,
            ),
            TaskbarTheme::SunsetEmber => (
                PillMode::SplitPills,
                SurfaceMode::ClearTint,
                40,
                true,
                TaskbarVizStyle::EmberDrift,
                false,
            ),
            TaskbarTheme::LiquidChrome => (
                PillMode::UnifiedPill,
                SurfaceMode::Blur,
                64,
                true,
                TaskbarVizStyle::ChromeSweep,
                false,
            ),
            TaskbarTheme::StarlightMinimal => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                16,
                false,
                TaskbarVizStyle::StarlightPulse,
                false,
            ),
            TaskbarTheme::LiveMusicBars => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                48,
                true,
                TaskbarVizStyle::EqualizerBars,
                false,
            ),
            TaskbarTheme::NeonWave => (
                PillMode::UnifiedPill,
                SurfaceMode::ClearTint,
                52,
                true,
                TaskbarVizStyle::AuroraWave,
                true,
            ),
            TaskbarTheme::PureClearPulse => (
                PillMode::FullBar,
                SurfaceMode::ClearTint,
                0,
                false,
                TaskbarVizStyle::EqualizerBars,
                false,
            ),
            TaskbarTheme::MirrorBeatPill => (
                PillMode::UnifiedPill,
                SurfaceMode::Acrylic,
                58,
                true,
                TaskbarVizStyle::EqualizerBars,
                true,
            ),
            TaskbarTheme::BassPulseSplit => (
                PillMode::SplitPills,
                SurfaceMode::Blur,
                76,
                true,
                TaskbarVizStyle::EdgePulse,
                true,
            ),
            TaskbarTheme::VuPeakStudio => (
                PillMode::FullBar,
                SurfaceMode::ClearTint,
                68,
                true,
                TaskbarVizStyle::EqualizerBars,
                false,
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClockThemeFolder {
    All,
    KineticPlus,
    DotMatrix,
    ExpressiveTonal,
    LiquidGlass,
    OverdropMinimal,
    ModularBento,
    FieldConsole,
    ChronoLcd,
    Horology,
    CleanBasic,
    Realistic,
    SignatureSerif,
    MinimalIsland,
    CyberPoster,
}

impl ClockThemeFolder {
    #[allow(dead_code)]
    pub const ALL: [ClockThemeFolder; 15] = [
        ClockThemeFolder::All,
        ClockThemeFolder::KineticPlus,
        ClockThemeFolder::DotMatrix,
        ClockThemeFolder::ExpressiveTonal,
        ClockThemeFolder::LiquidGlass,
        ClockThemeFolder::OverdropMinimal,
        ClockThemeFolder::ModularBento,
        ClockThemeFolder::FieldConsole,
        ClockThemeFolder::ChronoLcd,
        ClockThemeFolder::Horology,
        ClockThemeFolder::CleanBasic,
        ClockThemeFolder::Realistic,
        ClockThemeFolder::SignatureSerif,
        ClockThemeFolder::MinimalIsland,
        ClockThemeFolder::CyberPoster,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ClockThemeFolder::All => "All Clocks (81)",
            ClockThemeFolder::KineticPlus => "Living Kinetic Pro (3)",
            ClockThemeFolder::DotMatrix => "Dot Matrix Industrial (9)",
            ClockThemeFolder::ExpressiveTonal => "Organic Tonal Expressive (6)",
            ClockThemeFolder::LiquidGlass => "True Liquid Glass (6)",
            ClockThemeFolder::OverdropMinimal => "Overdrop Minimal (3)",
            ClockThemeFolder::ModularBento => "Clean Modular Bento (3)",
            ClockThemeFolder::FieldConsole => "Field Console Hardware (3)",
            ClockThemeFolder::ChronoLcd => "Chrono LCD 1984 (3)",
            ClockThemeFolder::Horology => "Photorealistic Horology (10)",
            ClockThemeFolder::CleanBasic => "Clean & Basic (5)",
            ClockThemeFolder::Realistic => "Realistic & Calm (12)",
            ClockThemeFolder::SignatureSerif => "Signature & Art (6)",
            ClockThemeFolder::MinimalIsland => "Analog & Orbital (6)",
            ClockThemeFolder::CyberPoster => "Flip, Nixie & Tech (6)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClockStyle {
    Signature,
    Minimal,
    Editorial,
    Cyber,
    SplitStack,
    Island,
    TypoWatermark,
    BauhausGeo,
    JapaneseZen,
    ArtDecoGilded,
    GlassRibbon,
    ChronoDial,
    OrbitalEclipse,
    SunDialHorizon,
    FlipMech,
    NixieTube,
    RetroCasio,
    MatrixBinary,
    // Realistic & Calm Materials (12 True Realism PBR clocks)
    SwissChronometer,
    BraunIndustrial,
    WaterCausticsClock,
    ZenMistClock,
    LeatherFieldClock,
    WalnutDeskClock,
    RainWindowClock,
    AbyssalTrenchClock,
    GlacierIceClock,
    CarbonSteelClock,
    GoldenHourClock,
    AlpineMistClock,
    // Photorealistic Haute Horlogerie Collection (10 bespoke mechanical timepieces)
    HoroRoyalOak,
    HoroPatekMoon,
    HoroTourbillonGold,
    HoroDaytonaCeramic,
    HoroSubmarinerEmerald,
    HoroIwcTitanium,
    HoroBreguetPorcelain,
    HoroForgedCarbon,
    HoroWalnutRegulator,
    HoroSapphireObsidian,
    // Clean & Basic Typography Collection (5 pure zero-clutter clocks)
    MostBasic,
    BasicCompact,
    BasicBold,
    BasicMono,
    BasicCard,
    // Dot Matrix Mono Industrial Collection (3 bespoke silhouettes x 3 finishes)
    DotAnalogObsidian,
    DotAnalogChalk,
    DotAnalogGlass,
    DotStackedObsidian,
    DotStackedChalk,
    DotStackedGlass,
    DotCircleObsidian,
    DotCircleChalk,
    DotCircleGlass,
    // 6 Flagship Bespoke Collections (24 curated clock styles)
    ExpressiveFlowerWallpaper,
    ExpressiveFlowerSageClay,
    ExpressiveFlowerDeepDark,
    ExpressivePillWallpaper,
    ExpressivePillSageClay,
    ExpressivePillDeepDark,
    GlassAnalogClear,
    GlassAnalogSmoked,
    GlassAnalogWallpaper,
    GlassDigitalClear,
    GlassDigitalSmoked,
    GlassDigitalWallpaper,
    OverdropBorderlessClock,
    OverdropAmoledClock,
    OverdropPaperClock,
    BentoDarkClock,
    BentoLightClock,
    BentoSlateClock,
    ConsoleAluminumClock,
    ConsoleGraphiteClock,
    ConsoleOliveClock,
    LcdOliveClock,
    LcdIceClock,
    LcdAmberClock,
    // Living Kinetic Pro Collection (AutumnDeck Plus — 3 signature animated clocks)
    KineticSplitFlap,
    KineticLiquidOrb,
    KineticNixieGlow,
}

impl ClockStyle {
    pub const ALL: [ClockStyle; 81] = [
        ClockStyle::KineticSplitFlap,
        ClockStyle::KineticLiquidOrb,
        ClockStyle::KineticNixieGlow,
        ClockStyle::DotAnalogObsidian,
        ClockStyle::DotAnalogChalk,
        ClockStyle::DotAnalogGlass,
        ClockStyle::DotStackedObsidian,
        ClockStyle::DotStackedChalk,
        ClockStyle::DotStackedGlass,
        ClockStyle::DotCircleObsidian,
        ClockStyle::DotCircleChalk,
        ClockStyle::DotCircleGlass,
        ClockStyle::ExpressiveFlowerWallpaper,
        ClockStyle::ExpressiveFlowerSageClay,
        ClockStyle::ExpressiveFlowerDeepDark,
        ClockStyle::ExpressivePillWallpaper,
        ClockStyle::ExpressivePillSageClay,
        ClockStyle::ExpressivePillDeepDark,
        ClockStyle::GlassAnalogClear,
        ClockStyle::GlassAnalogSmoked,
        ClockStyle::GlassAnalogWallpaper,
        ClockStyle::GlassDigitalClear,
        ClockStyle::GlassDigitalSmoked,
        ClockStyle::GlassDigitalWallpaper,
        ClockStyle::OverdropBorderlessClock,
        ClockStyle::OverdropAmoledClock,
        ClockStyle::OverdropPaperClock,
        ClockStyle::BentoDarkClock,
        ClockStyle::BentoLightClock,
        ClockStyle::BentoSlateClock,
        ClockStyle::ConsoleAluminumClock,
        ClockStyle::ConsoleGraphiteClock,
        ClockStyle::ConsoleOliveClock,
        ClockStyle::LcdOliveClock,
        ClockStyle::LcdIceClock,
        ClockStyle::LcdAmberClock,
        ClockStyle::MostBasic,
        ClockStyle::BasicCompact,
        ClockStyle::BasicBold,
        ClockStyle::BasicMono,
        ClockStyle::BasicCard,
        ClockStyle::HoroRoyalOak,
        ClockStyle::HoroPatekMoon,
        ClockStyle::HoroTourbillonGold,
        ClockStyle::HoroDaytonaCeramic,
        ClockStyle::HoroSubmarinerEmerald,
        ClockStyle::HoroIwcTitanium,
        ClockStyle::HoroBreguetPorcelain,
        ClockStyle::HoroForgedCarbon,
        ClockStyle::HoroWalnutRegulator,
        ClockStyle::HoroSapphireObsidian,
        ClockStyle::WaterCausticsClock,
        ClockStyle::RainWindowClock,
        ClockStyle::BraunIndustrial,
        ClockStyle::WalnutDeskClock,
        ClockStyle::AbyssalTrenchClock,
        ClockStyle::GlacierIceClock,
        ClockStyle::LeatherFieldClock,
        ClockStyle::AlpineMistClock,
        ClockStyle::CarbonSteelClock,
        ClockStyle::GoldenHourClock,
        ClockStyle::SwissChronometer,
        ClockStyle::ZenMistClock,
        ClockStyle::Signature,
        ClockStyle::ChronoDial,
        ClockStyle::FlipMech,
        ClockStyle::GlassRibbon,
        ClockStyle::ArtDecoGilded,
        ClockStyle::NixieTube,
        ClockStyle::OrbitalEclipse,
        ClockStyle::JapaneseZen,
        ClockStyle::RetroCasio,
        ClockStyle::BauhausGeo,
        ClockStyle::SunDialHorizon,
        ClockStyle::MatrixBinary,
        ClockStyle::TypoWatermark,
        ClockStyle::Editorial,
        ClockStyle::Minimal,
        ClockStyle::Island,
        ClockStyle::SplitStack,
        ClockStyle::Cyber,
    ];

    pub const CLEAN_BASIC_FOLDER: [ClockStyle; 5] = [
        ClockStyle::MostBasic,
        ClockStyle::BasicCompact,
        ClockStyle::BasicBold,
        ClockStyle::BasicMono,
        ClockStyle::BasicCard,
    ];

    pub const DOT_MATRIX_FOLDER: [ClockStyle; 9] = [
        ClockStyle::DotAnalogObsidian,
        ClockStyle::DotAnalogChalk,
        ClockStyle::DotAnalogGlass,
        ClockStyle::DotStackedObsidian,
        ClockStyle::DotStackedChalk,
        ClockStyle::DotStackedGlass,
        ClockStyle::DotCircleObsidian,
        ClockStyle::DotCircleChalk,
        ClockStyle::DotCircleGlass,
    ];

    pub const EXPRESSIVE_TONAL_FOLDER: [ClockStyle; 6] = [
        ClockStyle::ExpressiveFlowerWallpaper,
        ClockStyle::ExpressiveFlowerSageClay,
        ClockStyle::ExpressiveFlowerDeepDark,
        ClockStyle::ExpressivePillWallpaper,
        ClockStyle::ExpressivePillSageClay,
        ClockStyle::ExpressivePillDeepDark,
    ];

    pub const LIQUID_GLASS_FOLDER: [ClockStyle; 6] = [
        ClockStyle::GlassAnalogClear,
        ClockStyle::GlassAnalogSmoked,
        ClockStyle::GlassAnalogWallpaper,
        ClockStyle::GlassDigitalClear,
        ClockStyle::GlassDigitalSmoked,
        ClockStyle::GlassDigitalWallpaper,
    ];

    pub const OVERDROP_MINIMAL_FOLDER: [ClockStyle; 3] = [
        ClockStyle::OverdropBorderlessClock,
        ClockStyle::OverdropAmoledClock,
        ClockStyle::OverdropPaperClock,
    ];

    pub const MODULAR_BENTO_FOLDER: [ClockStyle; 3] = [
        ClockStyle::BentoDarkClock,
        ClockStyle::BentoLightClock,
        ClockStyle::BentoSlateClock,
    ];

    pub const FIELD_CONSOLE_FOLDER: [ClockStyle; 3] = [
        ClockStyle::ConsoleAluminumClock,
        ClockStyle::ConsoleGraphiteClock,
        ClockStyle::ConsoleOliveClock,
    ];

    pub const KINETIC_PLUS_FOLDER: [ClockStyle; 3] = [
        ClockStyle::KineticSplitFlap,
        ClockStyle::KineticLiquidOrb,
        ClockStyle::KineticNixieGlow,
    ];

    #[inline]
    pub const fn kinetic_variant(self) -> Option<crate::kinetic_widgets::KineticClockVariant> {
        match self {
            ClockStyle::KineticSplitFlap => Some(crate::kinetic_widgets::KineticClockVariant::SplitFlap),
            ClockStyle::KineticLiquidOrb => Some(crate::kinetic_widgets::KineticClockVariant::LiquidOrb),
            ClockStyle::KineticNixieGlow => Some(crate::kinetic_widgets::KineticClockVariant::NixieGlow),
            _ => None,
        }
    }

    #[inline]
    pub const fn is_plus_only(self) -> bool {
        self.kinetic_variant().is_some()
    }

    pub const CHRONO_LCD_FOLDER: [ClockStyle; 3] = [
        ClockStyle::LcdOliveClock,
        ClockStyle::LcdIceClock,
        ClockStyle::LcdAmberClock,
    ];

    pub fn flagship_spec(
        self,
    ) -> Option<(
        crate::flagship_widgets::FlagshipClockVariant,
        crate::flagship_widgets::FlagshipTheme,
    )> {
        use crate::flagship_widgets::{FlagshipClockVariant as V, FlagshipTheme as T};
        match self {
            ClockStyle::ExpressiveFlowerWallpaper => Some((V::Primary, T::ExpressiveWallpaper)),
            ClockStyle::ExpressiveFlowerSageClay => Some((V::Primary, T::ExpressiveSageClay)),
            ClockStyle::ExpressiveFlowerDeepDark => Some((V::Primary, T::ExpressiveDeepDark)),
            ClockStyle::ExpressivePillWallpaper => Some((V::Secondary, T::ExpressiveWallpaper)),
            ClockStyle::ExpressivePillSageClay => Some((V::Secondary, T::ExpressiveSageClay)),
            ClockStyle::ExpressivePillDeepDark => Some((V::Secondary, T::ExpressiveDeepDark)),
            ClockStyle::GlassAnalogClear => Some((V::Primary, T::GlassClearFrosted)),
            ClockStyle::GlassAnalogSmoked => Some((V::Primary, T::GlassSmokedObsidian)),
            ClockStyle::GlassAnalogWallpaper => Some((V::Primary, T::GlassWallpaperTint)),
            ClockStyle::GlassDigitalClear => Some((V::Secondary, T::GlassClearFrosted)),
            ClockStyle::GlassDigitalSmoked => Some((V::Secondary, T::GlassSmokedObsidian)),
            ClockStyle::GlassDigitalWallpaper => Some((V::Secondary, T::GlassWallpaperTint)),
            ClockStyle::OverdropBorderlessClock => Some((V::Primary, T::OverdropBorderless)),
            ClockStyle::OverdropAmoledClock => Some((V::Primary, T::OverdropAmoled)),
            ClockStyle::OverdropPaperClock => Some((V::Primary, T::OverdropPaperWhite)),
            ClockStyle::BentoDarkClock => Some((V::Primary, T::BentoMatteDark)),
            ClockStyle::BentoLightClock => Some((V::Primary, T::BentoCeramicLight)),
            ClockStyle::BentoSlateClock => Some((V::Primary, T::BentoAdaptiveSlate)),
            ClockStyle::ConsoleAluminumClock => Some((V::Primary, T::ConsoleAluminum)),
            ClockStyle::ConsoleGraphiteClock => Some((V::Primary, T::ConsoleGraphite)),
            ClockStyle::ConsoleOliveClock => Some((V::Primary, T::ConsoleOlive)),
            ClockStyle::LcdOliveClock => Some((V::Primary, T::LcdOliveReflective)),
            ClockStyle::LcdIceClock => Some((V::Primary, T::LcdIceBacklight)),
            ClockStyle::LcdAmberClock => Some((V::Primary, T::LcdStealthAmber)),
            _ => None,
        }
    }

    pub fn dot_matrix_spec(
        self,
    ) -> Option<(
        crate::dot_matrix_widgets::DotMatrixClockVariant,
        crate::dot_matrix_widgets::DotMatrixFinish,
    )> {
        use crate::dot_matrix_widgets::{DotMatrixClockVariant as V, DotMatrixFinish as F};
        match self {
            ClockStyle::DotAnalogObsidian => Some((V::AnalogDial, F::Obsidian)),
            ClockStyle::DotAnalogChalk => Some((V::AnalogDial, F::Chalk)),
            ClockStyle::DotAnalogGlass => Some((V::AnalogDial, F::FrostedGlass)),
            ClockStyle::DotStackedObsidian => Some((V::StackedDigital, F::Obsidian)),
            ClockStyle::DotStackedChalk => Some((V::StackedDigital, F::Chalk)),
            ClockStyle::DotStackedGlass => Some((V::StackedDigital, F::FrostedGlass)),
            ClockStyle::DotCircleObsidian => Some((V::CircularDigital, F::Obsidian)),
            ClockStyle::DotCircleChalk => Some((V::CircularDigital, F::Chalk)),
            ClockStyle::DotCircleGlass => Some((V::CircularDigital, F::FrostedGlass)),
            _ => None,
        }
    }

    pub const HOROLOGY_FOLDER: [ClockStyle; 10] = [
        ClockStyle::HoroRoyalOak,
        ClockStyle::HoroPatekMoon,
        ClockStyle::HoroTourbillonGold,
        ClockStyle::HoroDaytonaCeramic,
        ClockStyle::HoroSubmarinerEmerald,
        ClockStyle::HoroIwcTitanium,
        ClockStyle::HoroBreguetPorcelain,
        ClockStyle::HoroForgedCarbon,
        ClockStyle::HoroWalnutRegulator,
        ClockStyle::HoroSapphireObsidian,
    ];

    pub const REALISTIC_FOLDER: [ClockStyle; 12] = [
        ClockStyle::WaterCausticsClock,
        ClockStyle::RainWindowClock,
        ClockStyle::BraunIndustrial,
        ClockStyle::WalnutDeskClock,
        ClockStyle::AbyssalTrenchClock,
        ClockStyle::GlacierIceClock,
        ClockStyle::LeatherFieldClock,
        ClockStyle::AlpineMistClock,
        ClockStyle::CarbonSteelClock,
        ClockStyle::GoldenHourClock,
        ClockStyle::SwissChronometer,
        ClockStyle::ZenMistClock,
    ];

    pub fn horology_theme(self) -> Option<crate::horology_pbr::HorologyTheme> {
        use crate::horology_pbr::HorologyTheme;
        match self {
            ClockStyle::HoroRoyalOak => Some(HorologyTheme::RoyalOakSteel),
            ClockStyle::HoroPatekMoon => Some(HorologyTheme::PatekMoonphase),
            ClockStyle::HoroTourbillonGold => Some(HorologyTheme::TourbillonGold),
            ClockStyle::HoroDaytonaCeramic => Some(HorologyTheme::DaytonaCeramic),
            ClockStyle::HoroSubmarinerEmerald => Some(HorologyTheme::SubmarinerEmerald),
            ClockStyle::HoroIwcTitanium => Some(HorologyTheme::IwcPilotTitanium),
            ClockStyle::HoroBreguetPorcelain => Some(HorologyTheme::BreguetPorcelain),
            ClockStyle::HoroForgedCarbon => Some(HorologyTheme::ForgedCarbonMoto),
            ClockStyle::HoroWalnutRegulator => Some(HorologyTheme::WalnutRegulator),
            ClockStyle::HoroSapphireObsidian => Some(HorologyTheme::SapphireObsidian),
            _ => None,
        }
    }

    pub fn pbr_material(self) -> Option<crate::realistic_pbr::PbrMaterial> {
        use crate::realistic_pbr::PbrMaterial;
        match self {
            ClockStyle::WaterCausticsClock => Some(PbrMaterial::CalmOceanLagoon),
            ClockStyle::RainWindowClock => Some(PbrMaterial::RainyWindowpane),
            ClockStyle::BraunIndustrial => Some(PbrMaterial::BrushedTitanium),
            ClockStyle::WalnutDeskClock | ClockStyle::SwissChronometer => {
                Some(PbrMaterial::VintageWalnutBrass)
            }
            ClockStyle::AbyssalTrenchClock => Some(PbrMaterial::DeepAbyssalTrench),
            ClockStyle::GlacierIceClock => Some(PbrMaterial::NordicGlacialIce),
            ClockStyle::LeatherFieldClock => Some(PbrMaterial::ExecutiveLeatherLinen),
            ClockStyle::AlpineMistClock | ClockStyle::ZenMistClock => {
                Some(PbrMaterial::AlpineForestMist)
            }
            ClockStyle::CarbonSteelClock => Some(PbrMaterial::IndustrialCarbonSteel),
            ClockStyle::GoldenHourClock => Some(PbrMaterial::GoldenHourHorizon),
            _ => None,
        }
    }

    pub fn is_realistic_interactive(self) -> bool {
        self.kinetic_variant().is_some() || self.horology_theme().is_some() || self.pbr_material().is_some()
    }

    pub fn has_idle_motion(self) -> bool {
        self.kinetic_variant().is_some()
            || self.dot_matrix_spec().is_some()
            || self.flagship_spec().is_some()
            || self
                .horology_theme()
                .map(|h| h.has_idle_motion())
                .unwrap_or(false)
            || self
                .pbr_material()
                .map(|m| m.has_ambient_idle_motion())
                .unwrap_or(false)
    }

    pub const SIG_SERIF_FOLDER: [ClockStyle; 6] = [
        ClockStyle::Signature,
        ClockStyle::Editorial,
        ClockStyle::TypoWatermark,
        ClockStyle::BauhausGeo,
        ClockStyle::JapaneseZen,
        ClockStyle::ArtDecoGilded,
    ];
    pub const MIN_ISLAND_FOLDER: [ClockStyle; 6] = [
        ClockStyle::Minimal,
        ClockStyle::Island,
        ClockStyle::GlassRibbon,
        ClockStyle::ChronoDial,
        ClockStyle::OrbitalEclipse,
        ClockStyle::SunDialHorizon,
    ];
    pub const CYBER_POSTER_FOLDER: [ClockStyle; 6] = [
        ClockStyle::FlipMech,
        ClockStyle::NixieTube,
        ClockStyle::RetroCasio,
        ClockStyle::MatrixBinary,
        ClockStyle::SplitStack,
        ClockStyle::Cyber,
    ];

    pub fn in_folder(folder: ClockThemeFolder) -> &'static [ClockStyle] {
        match folder {
            ClockThemeFolder::All => &Self::ALL,
            ClockThemeFolder::KineticPlus => &Self::KINETIC_PLUS_FOLDER,
            ClockThemeFolder::DotMatrix => &Self::DOT_MATRIX_FOLDER,
            ClockThemeFolder::ExpressiveTonal => &Self::EXPRESSIVE_TONAL_FOLDER,
            ClockThemeFolder::LiquidGlass => &Self::LIQUID_GLASS_FOLDER,
            ClockThemeFolder::OverdropMinimal => &Self::OVERDROP_MINIMAL_FOLDER,
            ClockThemeFolder::ModularBento => &Self::MODULAR_BENTO_FOLDER,
            ClockThemeFolder::FieldConsole => &Self::FIELD_CONSOLE_FOLDER,
            ClockThemeFolder::ChronoLcd => &Self::CHRONO_LCD_FOLDER,
            ClockThemeFolder::Horology => &Self::HOROLOGY_FOLDER,
            ClockThemeFolder::CleanBasic => &Self::CLEAN_BASIC_FOLDER,
            ClockThemeFolder::Realistic => &Self::REALISTIC_FOLDER,
            ClockThemeFolder::SignatureSerif => &Self::SIG_SERIF_FOLDER,
            ClockThemeFolder::MinimalIsland => &Self::MIN_ISLAND_FOLDER,
            ClockThemeFolder::CyberPoster => &Self::CYBER_POSTER_FOLDER,
        }
    }

    pub fn is_clean_basic(self) -> bool {
        matches!(
            self,
            ClockStyle::MostBasic
                | ClockStyle::BasicCompact
                | ClockStyle::BasicBold
                | ClockStyle::BasicMono
                | ClockStyle::BasicCard
        )
    }

    pub fn folder_badge(self) -> &'static str {
        if let Some(kv) = self.kinetic_variant() {
            return kv.badge();
        }
        if let Some((_, ft)) = self.flagship_spec() {
            return ft.badge();
        }
        if let Some((_, fin)) = self.dot_matrix_spec() {
            return fin.badge();
        }
        if let Some(ht) = self.horology_theme() {
            return ht.badge();
        }
        match self {
            ClockStyle::MostBasic
            | ClockStyle::BasicCompact
            | ClockStyle::BasicBold
            | ClockStyle::BasicMono
            | ClockStyle::BasicCard => "Basic",
            ClockStyle::SwissChronometer
            | ClockStyle::BraunIndustrial
            | ClockStyle::WaterCausticsClock
            | ClockStyle::ZenMistClock
            | ClockStyle::LeatherFieldClock
            | ClockStyle::WalnutDeskClock
            | ClockStyle::RainWindowClock
            | ClockStyle::AbyssalTrenchClock
            | ClockStyle::GlacierIceClock
            | ClockStyle::CarbonSteelClock
            | ClockStyle::GoldenHourClock
            | ClockStyle::AlpineMistClock => "Realistic",
            ClockStyle::Signature
            | ClockStyle::Editorial
            | ClockStyle::TypoWatermark
            | ClockStyle::BauhausGeo
            | ClockStyle::JapaneseZen
            | ClockStyle::ArtDecoGilded => "Fine Art",
            ClockStyle::Minimal
            | ClockStyle::Island
            | ClockStyle::GlassRibbon
            | ClockStyle::ChronoDial
            | ClockStyle::OrbitalEclipse
            | ClockStyle::SunDialHorizon => "Analog & Glass",
            ClockStyle::FlipMech
            | ClockStyle::NixieTube
            | ClockStyle::RetroCasio
            | ClockStyle::MatrixBinary
            | ClockStyle::Cyber
            | ClockStyle::SplitStack => "Mech & Tech",
            _ => "Horology",
        }
    }

    pub fn uses_standard_plate(self) -> bool {
        matches!(
            self,
            ClockStyle::MostBasic
                | ClockStyle::BasicCompact
                | ClockStyle::BasicBold
                | ClockStyle::BasicMono
                | ClockStyle::BasicCard
                | ClockStyle::Signature
                | ClockStyle::Minimal
                | ClockStyle::Editorial
                | ClockStyle::Cyber
                | ClockStyle::SplitStack
                | ClockStyle::Island
                | ClockStyle::TypoWatermark
                | ClockStyle::JapaneseZen
        )
    }

    pub fn as_str(self) -> &'static str {
        if let Some(ht) = self.horology_theme() {
            return ht.as_str();
        }
        match self {
            ClockStyle::KineticSplitFlap => "kinetic_split_flap",
            ClockStyle::KineticLiquidOrb => "kinetic_liquid_orb",
            ClockStyle::KineticNixieGlow => "kinetic_nixie_glow",
            ClockStyle::ExpressiveFlowerWallpaper => "expressive_flower_wallpaper",
            ClockStyle::ExpressiveFlowerSageClay => "expressive_flower_sage_clay",
            ClockStyle::ExpressiveFlowerDeepDark => "expressive_flower_deep_dark",
            ClockStyle::ExpressivePillWallpaper => "expressive_pill_wallpaper",
            ClockStyle::ExpressivePillSageClay => "expressive_pill_sage_clay",
            ClockStyle::ExpressivePillDeepDark => "expressive_pill_deep_dark",
            ClockStyle::GlassAnalogClear => "glass_analog_clear",
            ClockStyle::GlassAnalogSmoked => "glass_analog_smoked",
            ClockStyle::GlassAnalogWallpaper => "glass_analog_wallpaper",
            ClockStyle::GlassDigitalClear => "glass_digital_clear",
            ClockStyle::GlassDigitalSmoked => "glass_digital_smoked",
            ClockStyle::GlassDigitalWallpaper => "glass_digital_wallpaper",
            ClockStyle::OverdropBorderlessClock => "overdrop_borderless_clock",
            ClockStyle::OverdropAmoledClock => "overdrop_amoled_clock",
            ClockStyle::OverdropPaperClock => "overdrop_paper_clock",
            ClockStyle::BentoDarkClock => "bento_dark_clock",
            ClockStyle::BentoLightClock => "bento_light_clock",
            ClockStyle::BentoSlateClock => "bento_slate_clock",
            ClockStyle::ConsoleAluminumClock => "console_aluminum_clock",
            ClockStyle::ConsoleGraphiteClock => "console_graphite_clock",
            ClockStyle::ConsoleOliveClock => "console_olive_clock",
            ClockStyle::LcdOliveClock => "lcd_olive_clock",
            ClockStyle::LcdIceClock => "lcd_ice_clock",
            ClockStyle::LcdAmberClock => "lcd_amber_clock",
            ClockStyle::DotAnalogObsidian => "dot_analog_obsidian",
            ClockStyle::DotAnalogChalk => "dot_analog_chalk",
            ClockStyle::DotAnalogGlass => "dot_analog_glass",
            ClockStyle::DotStackedObsidian => "dot_stacked_obsidian",
            ClockStyle::DotStackedChalk => "dot_stacked_chalk",
            ClockStyle::DotStackedGlass => "dot_stacked_glass",
            ClockStyle::DotCircleObsidian => "dot_circle_obsidian",
            ClockStyle::DotCircleChalk => "dot_circle_chalk",
            ClockStyle::DotCircleGlass => "dot_circle_glass",
            ClockStyle::MostBasic => "most_basic",
            ClockStyle::BasicCompact => "basic_compact",
            ClockStyle::BasicBold => "basic_bold",
            ClockStyle::BasicMono => "basic_mono",
            ClockStyle::BasicCard => "basic_card",
            ClockStyle::Signature => "signature",
            ClockStyle::Minimal => "minimal",
            ClockStyle::Editorial => "editorial",
            ClockStyle::Cyber => "cyber",
            ClockStyle::SplitStack => "split_stack",
            ClockStyle::Island => "island",
            ClockStyle::TypoWatermark => "typo_watermark",
            ClockStyle::BauhausGeo => "bauhaus_geo",
            ClockStyle::JapaneseZen => "japanese_zen",
            ClockStyle::ArtDecoGilded => "art_deco_gilded",
            ClockStyle::GlassRibbon => "glass_ribbon",
            ClockStyle::ChronoDial => "chrono_dial",
            ClockStyle::OrbitalEclipse => "orbital_eclipse",
            ClockStyle::SunDialHorizon => "sundial_horizon",
            ClockStyle::FlipMech => "flip_mech",
            ClockStyle::NixieTube => "nixie_tube",
            ClockStyle::RetroCasio => "retro_casio",
            ClockStyle::MatrixBinary => "matrix_binary",
            ClockStyle::SwissChronometer => "swiss_chronometer",
            ClockStyle::BraunIndustrial => "braun_industrial",
            ClockStyle::WaterCausticsClock => "water_caustics",
            ClockStyle::ZenMistClock => "zen_mist_clock",
            ClockStyle::LeatherFieldClock => "leather_field",
            ClockStyle::WalnutDeskClock => "walnut_desk",
            ClockStyle::RainWindowClock => "rain_window_clock",
            ClockStyle::AbyssalTrenchClock => "abyssal_trench_clock",
            ClockStyle::GlacierIceClock => "glacier_ice_clock",
            ClockStyle::CarbonSteelClock => "carbon_steel_clock",
            ClockStyle::GoldenHourClock => "golden_hour_clock",
            ClockStyle::AlpineMistClock => "alpine_mist_clock",
            _ => "horo_royal_oak",
        }
    }

    pub fn label(self) -> &'static str {
        if let Some(kv) = self.kinetic_variant() {
            return kv.label();
        }
        if let Some(ht) = self.horology_theme() {
            return ht.label();
        }
        match self {
            ClockStyle::ExpressiveFlowerWallpaper => "Flower Dial · Wallpaper",
            ClockStyle::ExpressiveFlowerSageClay => "Flower Dial · Sage & Clay",
            ClockStyle::ExpressiveFlowerDeepDark => "Flower Dial · Deep Forest",
            ClockStyle::ExpressivePillWallpaper => "Split Pill · Wallpaper",
            ClockStyle::ExpressivePillSageClay => "Split Pill · Sage & Clay",
            ClockStyle::ExpressivePillDeepDark => "Split Pill · Deep Forest",
            ClockStyle::GlassAnalogClear => "Glass Dial · Clear",
            ClockStyle::GlassAnalogSmoked => "Glass Dial · Smoked",
            ClockStyle::GlassAnalogWallpaper => "Glass Dial · Tinted",
            ClockStyle::GlassDigitalClear => "Glass Card · Clear",
            ClockStyle::GlassDigitalSmoked => "Glass Card · Smoked",
            ClockStyle::GlassDigitalWallpaper => "Glass Card · Tinted",
            ClockStyle::OverdropBorderlessClock => "Overdrop · Borderless",
            ClockStyle::OverdropAmoledClock => "Overdrop · AMOLED Black",
            ClockStyle::OverdropPaperClock => "Overdrop · Paper White",
            ClockStyle::BentoDarkClock => "Bento · Matte Dark",
            ClockStyle::BentoLightClock => "Bento · Ceramic Light",
            ClockStyle::BentoSlateClock => "Bento · Sky Slate",
            ClockStyle::ConsoleAluminumClock => "Console · Anodized Silver",
            ClockStyle::ConsoleGraphiteClock => "Console · Studio Graphite",
            ClockStyle::ConsoleOliveClock => "Console · Field Olive",
            ClockStyle::LcdOliveClock => "Chrono LCD · Classic Olive",
            ClockStyle::LcdIceClock => "Chrono LCD · Ice Backlight",
            ClockStyle::LcdAmberClock => "Chrono LCD · Stealth Amber",
            ClockStyle::DotAnalogObsidian => "Analog Dial · Obsidian",
            ClockStyle::DotAnalogChalk => "Analog Dial · Chalk",
            ClockStyle::DotAnalogGlass => "Analog Dial · Frosted",
            ClockStyle::DotStackedObsidian => "Stacked Matrix · Obsidian",
            ClockStyle::DotStackedChalk => "Stacked Matrix · Chalk",
            ClockStyle::DotStackedGlass => "Stacked Matrix · Frosted",
            ClockStyle::DotCircleObsidian => "Digital Circle · Obsidian",
            ClockStyle::DotCircleChalk => "Digital Circle · Chalk",
            ClockStyle::DotCircleGlass => "Digital Circle · Frosted",
            ClockStyle::MostBasic => "Most Basic",
            ClockStyle::BasicCompact => "Basic Compact",
            ClockStyle::BasicBold => "Basic Bold",
            ClockStyle::BasicMono => "Basic Mono",
            ClockStyle::BasicCard => "Basic Soft Card",
            ClockStyle::Signature => "Autumn Signature",
            ClockStyle::Minimal => "Nordic Minimal",
            ClockStyle::Editorial => "Editorial Serif",
            ClockStyle::Cyber => "Cyber HUD Deck",
            ClockStyle::SplitStack => "Big Typo Stack",
            ClockStyle::Island => "Floating Island",
            ClockStyle::TypoWatermark => "Ghost Watermark",
            ClockStyle::BauhausGeo => "Bauhaus Geometry",
            ClockStyle::JapaneseZen => "Hanko Zen Seal",
            ClockStyle::ArtDecoGilded => "Gatsby Deco Arch",
            ClockStyle::GlassRibbon => "Dual Medallion",
            ClockStyle::ChronoDial => "Chronograph Watch",
            ClockStyle::OrbitalEclipse => "Eclipse Orrery",
            ClockStyle::SunDialHorizon => "Solar Meridian Arc",
            ClockStyle::FlipMech => "Split-Flap Board",
            ClockStyle::NixieTube => "Nixie Tube Bank",
            ClockStyle::RetroCasio => "1984 Quartz LCD",
            ClockStyle::MatrixBinary => "Binary BCD Matrix",
            ClockStyle::SwissChronometer => "Swiss Horology Dial",
            ClockStyle::BraunIndustrial => "Brushed Titanium Hi-Fi",
            ClockStyle::WaterCausticsClock => "Calm Ocean Lagoon",
            ClockStyle::ZenMistClock => "Zen Morning Mist",
            ClockStyle::LeatherFieldClock => "Executive Leather & Linen",
            ClockStyle::WalnutDeskClock => "Vintage Walnut & Brass",
            ClockStyle::RainWindowClock => "Rainy Windowpane",
            ClockStyle::AbyssalTrenchClock => "Deep Abyssal Trench",
            ClockStyle::GlacierIceClock => "Nordic Glacial Ice",
            ClockStyle::CarbonSteelClock => "Matte Carbon & Steel",
            ClockStyle::GoldenHourClock => "Golden Hour Horizon",
            ClockStyle::AlpineMistClock => "Alpine Forest Mist",
            _ => "Royal Oak Guilloché Steel",
        }
    }

    pub fn subtitle(self) -> &'static str {
        if let Some(kv) = self.kinetic_variant() {
            return kv.subtitle();
        }
        if let Some((_, ft)) = self.flagship_spec() {
            return ft.subtitle();
        }
        if let Some(ht) = self.horology_theme() {
            return ht.subtitle();
        }
        match self {
            ClockStyle::DotAnalogObsidian => "Pure circle matte obsidian • 60-dot ring & crimson sweep hand",
            ClockStyle::DotAnalogChalk => "Pure circle warm matte chalk • 60-dot ring & crimson sweep hand",
            ClockStyle::DotAnalogGlass => "Pure circle frosted glass • 60-dot ring & crimson sweep hand",
            ClockStyle::DotStackedObsidian => "Matte obsidian squircle • Stacked LED dot-flip & live crimson dot",
            ClockStyle::DotStackedChalk => "Matte chalk squircle • Stacked LED dot-flip & live crimson dot",
            ClockStyle::DotStackedGlass => "Frosted glass squircle • Stacked LED dot-flip & live crimson dot",
            ClockStyle::DotCircleObsidian => "Matte obsidian disc • Circular dot-matrix HH:MM & seconds ring",
            ClockStyle::DotCircleChalk => "Matte chalk disc • Circular dot-matrix HH:MM & seconds ring",
            ClockStyle::DotCircleGlass => "Frosted glass disc • Circular dot-matrix HH:MM & seconds ring",
            ClockStyle::MostBasic => "Pure time with seconds • Full weekday & date",
            ClockStyle::BasicCompact => "Clean compact time • Short date, zero clutter",
            ClockStyle::BasicBold => "Bold modern numerals • Crisp full date",
            ClockStyle::BasicMono => "Tabular monospace seconds • Clean ISO date",
            ClockStyle::BasicCard => "Plain typography on a subtle matte plate",
            ClockStyle::Signature => "Bold day • Script • Spine",
            ClockStyle::Minimal => "Swiss clean horizontal",
            ClockStyle::Editorial => "Classic serif & calligraphy",
            ClockStyle::Cyber => "Tech segmented • HUD ticks",
            ClockStyle::SplitStack => "Stacked poster numerals",
            ClockStyle::Island => "Ultra-slim glass capsule",
            ClockStyle::TypoWatermark => "Colossal ghost day • Sharp time",
            ClockStyle::BauhausGeo => "Sun orb • Crosshair studio grid",
            ClockStyle::JapaneseZen => "Vermilion stamp • Ink underline",
            ClockStyle::ArtDecoGilded => "Stepped brass arch • Sunburst",
            ClockStyle::GlassRibbon => "Detached 60s ring + pill deck",
            ClockStyle::ChronoDial => "Live swept dial + sapphire readout",
            ClockStyle::OrbitalEclipse => "Planetary rings • Live moon orbit",
            ClockStyle::SunDialHorizon => "180° golden solar horizon gauge",
            ClockStyle::FlipMech => "3D hinged split-flap tiles",
            ClockStyle::NixieTube => "Warm cathode tubes on mahogany",
            ClockStyle::RetroCasio => "Octagonal watch bezel • LCD ghost",
            ClockStyle::MatrixBinary => "Live 6x4 BCD binary LED deck",
            ClockStyle::SwissChronometer => "Sunburst guilloché • Sapphire AR & blued hands",
            ClockStyle::BraunIndustrial => "Anisotropic titanium • Torx bolts & cursor glare",
            ClockStyle::WaterCausticsClock => "Voronoi water caustics • Live click/hover ripples",
            ClockStyle::ZenMistClock => "Serene sage mist • Breathing calm horizon",
            ClockStyle::LeatherFieldClock => "Pebble leather • Stitched ivory linen & rivets",
            ClockStyle::WalnutDeskClock => "Cathedral walnut grain • Slotted brass screws",
            ClockStyle::RainWindowClock => "Wet twilight glass • Interactive wiper & droplets",
            ClockStyle::AbyssalTrenchClock => "Bioluminescent plankton • Sonar click ripples",
            ClockStyle::GlacierIceClock => "Faceted glacial crystal • 45° chromatic prism",
            ClockStyle::CarbonSteelClock => "2x2 twill carbon weave • Hex steel & orange HUD",
            ClockStyle::GoldenHourClock => "Coastal dusk glare • Solar water shimmer track",
            ClockStyle::AlpineMistClock => "Volumetric pine mist • Sunbeams & drifting pollen",
            _ => "Octagonal 316L steel • 8 hex screws & tapisserie waffle dial",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if let Some(ht) = crate::horology_pbr::HorologyTheme::from_str(s) {
            return Self::HOROLOGY_FOLDER[ht.idx()];
        }
        match s.trim().to_ascii_lowercase().as_str() {
            "kinetic_split_flap" => ClockStyle::KineticSplitFlap,
            "kinetic_liquid_orb" => ClockStyle::KineticLiquidOrb,
            "kinetic_nixie_glow" => ClockStyle::KineticNixieGlow,
            "expressive_flower_wallpaper" => ClockStyle::ExpressiveFlowerWallpaper,
            "expressive_flower_sage_clay" => ClockStyle::ExpressiveFlowerSageClay,
            "expressive_flower_deep_dark" => ClockStyle::ExpressiveFlowerDeepDark,
            "expressive_pill_wallpaper" => ClockStyle::ExpressivePillWallpaper,
            "expressive_pill_sage_clay" => ClockStyle::ExpressivePillSageClay,
            "expressive_pill_deep_dark" => ClockStyle::ExpressivePillDeepDark,
            "glass_analog_clear" => ClockStyle::GlassAnalogClear,
            "glass_analog_smoked" => ClockStyle::GlassAnalogSmoked,
            "glass_analog_wallpaper" => ClockStyle::GlassAnalogWallpaper,
            "glass_digital_clear" => ClockStyle::GlassDigitalClear,
            "glass_digital_smoked" => ClockStyle::GlassDigitalSmoked,
            "glass_digital_wallpaper" => ClockStyle::GlassDigitalWallpaper,
            "overdrop_borderless_clock" => ClockStyle::OverdropBorderlessClock,
            "overdrop_amoled_clock" => ClockStyle::OverdropAmoledClock,
            "overdrop_paper_clock" => ClockStyle::OverdropPaperClock,
            "bento_dark_clock" => ClockStyle::BentoDarkClock,
            "bento_light_clock" => ClockStyle::BentoLightClock,
            "bento_slate_clock" => ClockStyle::BentoSlateClock,
            "console_aluminum_clock" => ClockStyle::ConsoleAluminumClock,
            "console_graphite_clock" => ClockStyle::ConsoleGraphiteClock,
            "console_olive_clock" => ClockStyle::ConsoleOliveClock,
            "lcd_olive_clock" => ClockStyle::LcdOliveClock,
            "lcd_ice_clock" => ClockStyle::LcdIceClock,
            "lcd_amber_clock" => ClockStyle::LcdAmberClock,
            "dot_analog_obsidian" => ClockStyle::DotAnalogObsidian,
            "dot_analog_chalk" => ClockStyle::DotAnalogChalk,
            "dot_analog_glass" => ClockStyle::DotAnalogGlass,
            "dot_stacked_obsidian" => ClockStyle::DotStackedObsidian,
            "dot_stacked_chalk" => ClockStyle::DotStackedChalk,
            "dot_stacked_glass" => ClockStyle::DotStackedGlass,
            "dot_circle_obsidian" => ClockStyle::DotCircleObsidian,
            "dot_circle_chalk" => ClockStyle::DotCircleChalk,
            "dot_circle_glass" => ClockStyle::DotCircleGlass,
            "most_basic" | "basic" | "plain" => ClockStyle::MostBasic,
            "basic_compact" | "compact_basic" => ClockStyle::BasicCompact,
            "basic_bold" | "bold_basic" => ClockStyle::BasicBold,
            "basic_mono" | "mono_basic" => ClockStyle::BasicMono,
            "basic_card" | "card_basic" => ClockStyle::BasicCard,
            "minimal" | "nordic" => ClockStyle::Minimal,
            "editorial" | "serif" => ClockStyle::Editorial,
            "cyber" | "hud" => ClockStyle::Cyber,
            "split_stack" | "stack" | "poster" => ClockStyle::SplitStack,
            "island" | "pill" => ClockStyle::Island,
            "typo_watermark" | "watermark" => ClockStyle::TypoWatermark,
            "bauhaus_geo" | "bauhaus" => ClockStyle::BauhausGeo,
            "japanese_zen" | "zen" | "hanko" => ClockStyle::JapaneseZen,
            "art_deco_gilded" | "deco" | "gatsby" => ClockStyle::ArtDecoGilded,
            "glass_ribbon" | "medallion" | "ribbon" => ClockStyle::GlassRibbon,
            "chrono_dial" | "chrono" | "watch" => ClockStyle::ChronoDial,
            "orbital_eclipse" | "orbital" | "eclipse" => ClockStyle::OrbitalEclipse,
            "sundial_horizon" | "sundial" | "horizon" => ClockStyle::SunDialHorizon,
            "flip_mech" | "flip" => ClockStyle::FlipMech,
            "nixie_tube" | "nixie" => ClockStyle::NixieTube,
            "retro_casio" | "casio" | "lcd" => ClockStyle::RetroCasio,
            "matrix_binary" | "binary" | "bcd" => ClockStyle::MatrixBinary,
            "swiss_chronometer" | "swiss_chrono" => ClockStyle::SwissChronometer,
            "braun_industrial" | "braun" | "titanium_clock" => ClockStyle::BraunIndustrial,
            "water_caustics" | "water_clock" => ClockStyle::WaterCausticsClock,
            "zen_mist_clock" | "zen_mist" | "calm_clock" => ClockStyle::ZenMistClock,
            "leather_field" | "leather_clock" => ClockStyle::LeatherFieldClock,
            "walnut_desk" | "walnut_clock" => ClockStyle::WalnutDeskClock,
            "rain_window_clock" | "rain_clock" => ClockStyle::RainWindowClock,
            "abyssal_trench_clock" | "abyssal_clock" => ClockStyle::AbyssalTrenchClock,
            "glacier_ice_clock" | "glacier_clock" => ClockStyle::GlacierIceClock,
            "carbon_steel_clock" | "carbon_clock" => ClockStyle::CarbonSteelClock,
            "golden_hour_clock" | "golden_clock" => ClockStyle::GoldenHourClock,
            "alpine_mist_clock" | "alpine_clock" => ClockStyle::AlpineMistClock,
            _ => ClockStyle::Signature,
        }
    }

    pub fn default_fonts(self) -> (&'static str, &'static str, &'static str, &'static str) {
        if self.kinetic_variant().is_some() {
            return ("Bahnschrift", "Segoe UI", "Segoe UI Variable Display", "Consolas");
        }
        if let Some((_, ft)) = self.flagship_spec() {
            return match ft.family() {
                crate::flagship_widgets::FlagshipFamily::FieldConsole => ("Bahnschrift", "Consolas", "Bahnschrift", "Consolas"),
                crate::flagship_widgets::FlagshipFamily::ChronoLcd => ("Consolas", "Consolas", "Consolas", "Consolas"),
                _ => ("Segoe UI Variable Display", "Segoe UI Variable Text", "Segoe UI Variable Display", "Segoe UI"),
            };
        }
        if self.dot_matrix_spec().is_some() {
            return ("Cascadia Mono", "Cascadia Mono", "Cascadia Mono", "Segoe UI");
        }
        if let Some(ht) = self.horology_theme() {
            return ht.default_fonts();
        }
        match self {
            ClockStyle::MostBasic => ("Segoe UI", "Segoe UI", "Segoe UI", "Segoe UI"),
            ClockStyle::BasicCompact => ("SF Pro Display", "SF Pro Display", "Segoe UI Semibold", "Segoe UI"),
            ClockStyle::BasicBold => ("SF Pro Display", "SF Pro Display", "Segoe UI Bold", "Segoe UI Semibold"),
            ClockStyle::BasicMono => ("Cascadia Mono", "Cascadia Mono", "Cascadia Mono", "Segoe UI"),
            ClockStyle::BasicCard => ("Segoe UI", "Segoe UI", "Segoe UI", "Segoe UI"),
            ClockStyle::Signature => ("Morganite Bold", "Tuesday Night", "SF Pro Display", "SF Pro Display"),
            ClockStyle::Minimal => ("SF Pro Display", "SF Pro Display", "Segoe UI Light", "SF Pro Display"),
            ClockStyle::Editorial => ("Bodoni MT", "Edwardian Script ITC", "Georgia", "Palatino Linotype"),
            ClockStyle::Cyber => ("Cascadia Mono", "Cascadia Code", "Digital-7 Mono", "Consolas"),
            ClockStyle::SplitStack => ("Morganite Bold", "Tuesday Night", "Metropolis Extra Bold", "SF Pro Display"),
            ClockStyle::Island => ("SF Pro Display", "Tuesday Night", "SF Pro Display", "SF Pro Display"),
            ClockStyle::TypoWatermark => ("Bahnschrift SemiBold", "Tuesday Night", "Segoe UI Light", "SF Pro Display"),
            ClockStyle::BauhausGeo => ("Bahnschrift Bold", "Bahnschrift SemiBold", "Bahnschrift Bold", "Cascadia Mono"),
            ClockStyle::JapaneseZen => ("Georgia", "Tuesday Night", "Segoe UI Light", "SF Pro Display"),
            ClockStyle::ArtDecoGilded => ("Bodoni MT", "Edwardian Script ITC", "Georgia", "Palatino Linotype"),
            ClockStyle::GlassRibbon => ("Bahnschrift Bold", "Tuesday Night", "SF Pro Display", "SF Pro Display"),
            ClockStyle::ChronoDial => ("Bahnschrift Bold", "SF Pro Display", "Bahnschrift SemiBold", "Cascadia Mono"),
            ClockStyle::OrbitalEclipse => ("Bahnschrift Light", "Tuesday Night", "Segoe UI Light", "SF Pro Display"),
            ClockStyle::SunDialHorizon => ("Georgia", "Tuesday Night", "Segoe UI Light", "SF Pro Display"),
            ClockStyle::FlipMech => ("Bahnschrift Bold", "SF Pro Display", "Bahnschrift Bold", "Cascadia Mono"),
            ClockStyle::NixieTube => ("Bahnschrift Light", "Tuesday Night", "Segoe UI Light", "Cascadia Mono"),
            ClockStyle::RetroCasio => ("Cascadia Mono", "Cascadia Mono", "Cascadia Mono", "Consolas"),
            ClockStyle::MatrixBinary => ("Cascadia Mono", "Cascadia Code", "Cascadia Mono", "Consolas"),
            ClockStyle::SwissChronometer => ("Bodoni MT", "Georgia", "Bahnschrift SemiBold", "Palatino Linotype"),
            ClockStyle::BraunIndustrial => ("Bahnschrift SemiBold", "Bahnschrift Light", "Bahnschrift Bold", "Cascadia Mono"),
            ClockStyle::WaterCausticsClock => ("Segoe UI Light", "Tuesday Night", "SF Pro Display", "Segoe UI"),
            ClockStyle::ZenMistClock => ("Georgia", "Tuesday Night", "Segoe UI Light", "Segoe UI"),
            ClockStyle::LeatherFieldClock => ("Georgia", "Edwardian Script ITC", "Palatino Linotype", "Bahnschrift SemiBold"),
            ClockStyle::WalnutDeskClock => ("Bodoni MT", "Georgia", "Segoe UI Semibold", "Palatino Linotype"),
            ClockStyle::RainWindowClock => ("Segoe UI Light", "Tuesday Night", "SF Pro Display", "Segoe UI"),
            ClockStyle::AbyssalTrenchClock => ("Bahnschrift Light", "Segoe UI Light", "SF Pro Display", "Cascadia Mono"),
            ClockStyle::GlacierIceClock => ("Segoe UI Light", "Georgia", "SF Pro Display", "Segoe UI"),
            ClockStyle::CarbonSteelClock => ("Bahnschrift SemiBold", "Cascadia Mono", "Bahnschrift Bold", "Cascadia Mono"),
            ClockStyle::GoldenHourClock => ("Georgia", "Tuesday Night", "SF Pro Display", "Palatino Linotype"),
            ClockStyle::AlpineMistClock => ("Georgia", "Tuesday Night", "Segoe UI Light", "Segoe UI"),
            _ => ("Bahnschrift SemiBold", "Georgia", "Bahnschrift Bold", "SF Pro Display"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MusicThemeFolder {
    All,
    KineticPlus,
    DotMatrix,
    ExpressiveTonal,
    LiquidGlass,
    OverdropMinimal,
    ModularBento,
    FieldConsole,
    ChronoLcd,
    Horology,
    Realistic,
    GlassVinyl,
    SpectrumEq,
    AnalogHardware,
}

impl MusicThemeFolder {
    #[allow(dead_code)]
    pub const ALL: [MusicThemeFolder; 14] = [
        MusicThemeFolder::All,
        MusicThemeFolder::KineticPlus,
        MusicThemeFolder::DotMatrix,
        MusicThemeFolder::ExpressiveTonal,
        MusicThemeFolder::LiquidGlass,
        MusicThemeFolder::OverdropMinimal,
        MusicThemeFolder::ModularBento,
        MusicThemeFolder::FieldConsole,
        MusicThemeFolder::ChronoLcd,
        MusicThemeFolder::Horology,
        MusicThemeFolder::Realistic,
        MusicThemeFolder::GlassVinyl,
        MusicThemeFolder::SpectrumEq,
        MusicThemeFolder::AnalogHardware,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MusicThemeFolder::All => "All Music (63)",
            MusicThemeFolder::KineticPlus => "Living Kinetic Pro (3)",
            MusicThemeFolder::DotMatrix => "Dot Matrix Industrial (3)",
            MusicThemeFolder::ExpressiveTonal => "Organic Tonal Expressive (3)",
            MusicThemeFolder::LiquidGlass => "True Liquid Glass (3)",
            MusicThemeFolder::OverdropMinimal => "Overdrop Minimal (3)",
            MusicThemeFolder::ModularBento => "Clean Modular Bento (3)",
            MusicThemeFolder::FieldConsole => "Field Console Hardware (3)",
            MusicThemeFolder::ChronoLcd => "Chrono LCD 1984 (3)",
            MusicThemeFolder::Horology => "Photorealistic Horology (10)",
            MusicThemeFolder::Realistic => "Realistic & Calm (10)",
            MusicThemeFolder::GlassVinyl => "Vinyl & Art (7)",
            MusicThemeFolder::SpectrumEq => "Waves & Rings (6)",
            MusicThemeFolder::AnalogHardware => "Retro & Hi-Fi (6)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MusicStyle {
    Sanctuary,
    VinylDeck,
    MinimalPill,
    SpectrumDeck,
    NeonWave,
    CyberHud,
    TurntablePro,
    DualFloatOrb,
    EditorialSleeve,
    RadialHalo,
    OscilloscopeCrt,
    RibbonFlow,
    EclipsePlayer,
    CassetteDeck,
    AnalogVuMeter,
    HifiAmplifier,
    WinampRack,
    FlipJukebox,
    // Realistic & Calm Materials (10 True Realism PBR audio decks)
    VacuumTubeAmp,
    BrushedTitaniumDeck,
    RainWindowPlayer,
    CalmWaterRipple,
    LeatherFieldAudio,
    WalnutHiFiConsole,
    AbyssalTrenchAudio,
    GlacierIceAudio,
    CarbonSteelDeck,
    GoldenHourAudio,
    DynamicIslandCapsule,
    // Photorealistic Haute Horlogerie Collection (10 bespoke horology turntable/VU decks)
    HoroRoyalOakDeck,
    HoroPatekMoonDeck,
    HoroTourbillonDeck,
    HoroDaytonaDeck,
    HoroSubmarinerDeck,
    HoroIwcTitaniumDeck,
    HoroBreguetDeck,
    HoroForgedCarbonDeck,
    HoroWalnutRegulatorDeck,
    HoroSapphireObsidianDeck,
    // Dot Matrix Mono Industrial Collection (3 finishes)
    DotMatrixObsidian,
    DotMatrixChalk,
    DotMatrixGlass,
    // 6 Flagship Bespoke Collections (18 music players)
    ExpressiveWallpaperMusic,
    ExpressiveSageClayMusic,
    ExpressiveDeepDarkMusic,
    GlassClearMusic,
    GlassSmokedMusic,
    GlassWallpaperMusic,
    OverdropBorderlessMusic,
    OverdropAmoledMusic,
    OverdropPaperMusic,
    BentoDarkMusic,
    BentoLightMusic,
    BentoSlateMusic,
    ConsoleAluminumMusic,
    ConsoleGraphiteMusic,
    ConsoleOliveMusic,
    LcdOliveMusic,
    LcdIceMusic,
    LcdAmberMusic,
    // Living Kinetic Pro Collection (AutumnDeck Plus — 3 signature animated decks)
    KineticVinylTurntable,
    KineticCassetteDeck,
    KineticAuroraWave,
}

impl MusicStyle {
    pub const ALL: [MusicStyle; 63] = [
        MusicStyle::KineticVinylTurntable,
        MusicStyle::KineticCassetteDeck,
        MusicStyle::KineticAuroraWave,
        MusicStyle::DotMatrixObsidian,
        MusicStyle::DotMatrixChalk,
        MusicStyle::DotMatrixGlass,
        MusicStyle::ExpressiveWallpaperMusic,
        MusicStyle::ExpressiveSageClayMusic,
        MusicStyle::ExpressiveDeepDarkMusic,
        MusicStyle::GlassClearMusic,
        MusicStyle::GlassSmokedMusic,
        MusicStyle::GlassWallpaperMusic,
        MusicStyle::OverdropBorderlessMusic,
        MusicStyle::OverdropAmoledMusic,
        MusicStyle::OverdropPaperMusic,
        MusicStyle::BentoDarkMusic,
        MusicStyle::BentoLightMusic,
        MusicStyle::BentoSlateMusic,
        MusicStyle::ConsoleAluminumMusic,
        MusicStyle::ConsoleGraphiteMusic,
        MusicStyle::ConsoleOliveMusic,
        MusicStyle::LcdOliveMusic,
        MusicStyle::LcdIceMusic,
        MusicStyle::LcdAmberMusic,
        MusicStyle::HoroRoyalOakDeck,
        MusicStyle::HoroPatekMoonDeck,
        MusicStyle::HoroTourbillonDeck,
        MusicStyle::HoroDaytonaDeck,
        MusicStyle::HoroSubmarinerDeck,
        MusicStyle::HoroIwcTitaniumDeck,
        MusicStyle::HoroBreguetDeck,
        MusicStyle::HoroForgedCarbonDeck,
        MusicStyle::HoroWalnutRegulatorDeck,
        MusicStyle::HoroSapphireObsidianDeck,
        MusicStyle::CalmWaterRipple,
        MusicStyle::RainWindowPlayer,
        MusicStyle::BrushedTitaniumDeck,
        MusicStyle::WalnutHiFiConsole,
        MusicStyle::AbyssalTrenchAudio,
        MusicStyle::GlacierIceAudio,
        MusicStyle::LeatherFieldAudio,
        MusicStyle::CarbonSteelDeck,
        MusicStyle::GoldenHourAudio,
        MusicStyle::VacuumTubeAmp,
        MusicStyle::DynamicIslandCapsule,
        MusicStyle::Sanctuary,
        MusicStyle::TurntablePro,
        MusicStyle::CassetteDeck,
        MusicStyle::DualFloatOrb,
        MusicStyle::EclipsePlayer,
        MusicStyle::AnalogVuMeter,
        MusicStyle::EditorialSleeve,
        MusicStyle::RadialHalo,
        MusicStyle::FlipJukebox,
        MusicStyle::OscilloscopeCrt,
        MusicStyle::RibbonFlow,
        MusicStyle::HifiAmplifier,
        MusicStyle::WinampRack,
        MusicStyle::VinylDeck,
        MusicStyle::MinimalPill,
        MusicStyle::SpectrumDeck,
        MusicStyle::NeonWave,
        MusicStyle::CyberHud,
    ];

    pub const KINETIC_PLUS_FOLDER: [MusicStyle; 3] = [
        MusicStyle::KineticVinylTurntable,
        MusicStyle::KineticCassetteDeck,
        MusicStyle::KineticAuroraWave,
    ];

    #[inline]
    pub const fn kinetic_variant(self) -> Option<crate::kinetic_widgets::KineticMusicVariant> {
        match self {
            MusicStyle::KineticVinylTurntable => Some(crate::kinetic_widgets::KineticMusicVariant::VinylTurntable),
            MusicStyle::KineticCassetteDeck => Some(crate::kinetic_widgets::KineticMusicVariant::CassetteDeck),
            MusicStyle::KineticAuroraWave => Some(crate::kinetic_widgets::KineticMusicVariant::AuroraWave),
            _ => None,
        }
    }

    #[inline]
    pub const fn is_plus_only(self) -> bool {
        self.kinetic_variant().is_some()
    }

    pub const DOT_MATRIX_FOLDER: [MusicStyle; 3] = [
        MusicStyle::DotMatrixObsidian,
        MusicStyle::DotMatrixChalk,
        MusicStyle::DotMatrixGlass,
    ];

    pub const EXPRESSIVE_TONAL_FOLDER: [MusicStyle; 3] = [
        MusicStyle::ExpressiveWallpaperMusic,
        MusicStyle::ExpressiveSageClayMusic,
        MusicStyle::ExpressiveDeepDarkMusic,
    ];

    pub const LIQUID_GLASS_FOLDER: [MusicStyle; 3] = [
        MusicStyle::GlassClearMusic,
        MusicStyle::GlassSmokedMusic,
        MusicStyle::GlassWallpaperMusic,
    ];

    pub const OVERDROP_MINIMAL_FOLDER: [MusicStyle; 3] = [
        MusicStyle::OverdropBorderlessMusic,
        MusicStyle::OverdropAmoledMusic,
        MusicStyle::OverdropPaperMusic,
    ];

    pub const MODULAR_BENTO_FOLDER: [MusicStyle; 3] = [
        MusicStyle::BentoDarkMusic,
        MusicStyle::BentoLightMusic,
        MusicStyle::BentoSlateMusic,
    ];

    pub const FIELD_CONSOLE_FOLDER: [MusicStyle; 3] = [
        MusicStyle::ConsoleAluminumMusic,
        MusicStyle::ConsoleGraphiteMusic,
        MusicStyle::ConsoleOliveMusic,
    ];

    pub const CHRONO_LCD_FOLDER: [MusicStyle; 3] = [
        MusicStyle::LcdOliveMusic,
        MusicStyle::LcdIceMusic,
        MusicStyle::LcdAmberMusic,
    ];

    pub fn flagship_theme(self) -> Option<crate::flagship_widgets::FlagshipTheme> {
        use crate::flagship_widgets::FlagshipTheme as T;
        match self {
            MusicStyle::ExpressiveWallpaperMusic => Some(T::ExpressiveWallpaper),
            MusicStyle::ExpressiveSageClayMusic => Some(T::ExpressiveSageClay),
            MusicStyle::ExpressiveDeepDarkMusic => Some(T::ExpressiveDeepDark),
            MusicStyle::GlassClearMusic => Some(T::GlassClearFrosted),
            MusicStyle::GlassSmokedMusic => Some(T::GlassSmokedObsidian),
            MusicStyle::GlassWallpaperMusic => Some(T::GlassWallpaperTint),
            MusicStyle::OverdropBorderlessMusic => Some(T::OverdropBorderless),
            MusicStyle::OverdropAmoledMusic => Some(T::OverdropAmoled),
            MusicStyle::OverdropPaperMusic => Some(T::OverdropPaperWhite),
            MusicStyle::BentoDarkMusic => Some(T::BentoMatteDark),
            MusicStyle::BentoLightMusic => Some(T::BentoCeramicLight),
            MusicStyle::BentoSlateMusic => Some(T::BentoAdaptiveSlate),
            MusicStyle::ConsoleAluminumMusic => Some(T::ConsoleAluminum),
            MusicStyle::ConsoleGraphiteMusic => Some(T::ConsoleGraphite),
            MusicStyle::ConsoleOliveMusic => Some(T::ConsoleOlive),
            MusicStyle::LcdOliveMusic => Some(T::LcdOliveReflective),
            MusicStyle::LcdIceMusic => Some(T::LcdIceBacklight),
            MusicStyle::LcdAmberMusic => Some(T::LcdStealthAmber),
            _ => None,
        }
    }

    pub fn dot_matrix_finish(self) -> Option<crate::dot_matrix_widgets::DotMatrixFinish> {
        use crate::dot_matrix_widgets::DotMatrixFinish as F;
        match self {
            MusicStyle::DotMatrixObsidian => Some(F::Obsidian),
            MusicStyle::DotMatrixChalk => Some(F::Chalk),
            MusicStyle::DotMatrixGlass => Some(F::FrostedGlass),
            _ => None,
        }
    }

    pub const HOROLOGY_FOLDER: [MusicStyle; 10] = [
        MusicStyle::HoroRoyalOakDeck,
        MusicStyle::HoroPatekMoonDeck,
        MusicStyle::HoroTourbillonDeck,
        MusicStyle::HoroDaytonaDeck,
        MusicStyle::HoroSubmarinerDeck,
        MusicStyle::HoroIwcTitaniumDeck,
        MusicStyle::HoroBreguetDeck,
        MusicStyle::HoroForgedCarbonDeck,
        MusicStyle::HoroWalnutRegulatorDeck,
        MusicStyle::HoroSapphireObsidianDeck,
    ];

    pub const REALISTIC_FOLDER: [MusicStyle; 10] = [
        MusicStyle::CalmWaterRipple,
        MusicStyle::RainWindowPlayer,
        MusicStyle::BrushedTitaniumDeck,
        MusicStyle::WalnutHiFiConsole,
        MusicStyle::AbyssalTrenchAudio,
        MusicStyle::GlacierIceAudio,
        MusicStyle::LeatherFieldAudio,
        MusicStyle::CarbonSteelDeck,
        MusicStyle::GoldenHourAudio,
        MusicStyle::VacuumTubeAmp,
    ];

    pub fn horology_theme(self) -> Option<crate::horology_pbr::HorologyTheme> {
        use crate::horology_pbr::HorologyTheme;
        match self {
            MusicStyle::HoroRoyalOakDeck => Some(HorologyTheme::RoyalOakSteel),
            MusicStyle::HoroPatekMoonDeck => Some(HorologyTheme::PatekMoonphase),
            MusicStyle::HoroTourbillonDeck => Some(HorologyTheme::TourbillonGold),
            MusicStyle::HoroDaytonaDeck => Some(HorologyTheme::DaytonaCeramic),
            MusicStyle::HoroSubmarinerDeck => Some(HorologyTheme::SubmarinerEmerald),
            MusicStyle::HoroIwcTitaniumDeck => Some(HorologyTheme::IwcPilotTitanium),
            MusicStyle::HoroBreguetDeck => Some(HorologyTheme::BreguetPorcelain),
            MusicStyle::HoroForgedCarbonDeck => Some(HorologyTheme::ForgedCarbonMoto),
            MusicStyle::HoroWalnutRegulatorDeck => Some(HorologyTheme::WalnutRegulator),
            MusicStyle::HoroSapphireObsidianDeck => Some(HorologyTheme::SapphireObsidian),
            _ => None,
        }
    }

    pub fn pbr_material(self) -> Option<crate::realistic_pbr::PbrMaterial> {
        use crate::realistic_pbr::PbrMaterial;
        match self {
            MusicStyle::CalmWaterRipple => Some(PbrMaterial::CalmOceanLagoon),
            MusicStyle::RainWindowPlayer => Some(PbrMaterial::RainyWindowpane),
            MusicStyle::BrushedTitaniumDeck | MusicStyle::VacuumTubeAmp => {
                Some(PbrMaterial::BrushedTitanium)
            }
            MusicStyle::WalnutHiFiConsole => Some(PbrMaterial::VintageWalnutBrass),
            MusicStyle::AbyssalTrenchAudio => Some(PbrMaterial::DeepAbyssalTrench),
            MusicStyle::GlacierIceAudio => Some(PbrMaterial::NordicGlacialIce),
            MusicStyle::LeatherFieldAudio => Some(PbrMaterial::ExecutiveLeatherLinen),
            MusicStyle::CarbonSteelDeck => Some(PbrMaterial::IndustrialCarbonSteel),
            MusicStyle::GoldenHourAudio => Some(PbrMaterial::GoldenHourHorizon),
            _ => None,
        }
    }

    pub fn is_realistic_interactive(self) -> bool {
        self.kinetic_variant().is_some() || self.horology_theme().is_some() || self.pbr_material().is_some()
    }

    pub fn has_idle_motion(self) -> bool {
        self.kinetic_variant().is_some()
            || self.dot_matrix_finish().is_some()
            || self.flagship_theme().is_some()
            || self
                .horology_theme()
                .map(|h| h.has_idle_motion())
                .unwrap_or(false)
            || self
                .pbr_material()
                .map(|m| m.has_ambient_idle_motion())
                .unwrap_or(false)
    }

    pub const GLASS_VINYL_FOLDER: [MusicStyle; 7] = [
        MusicStyle::DynamicIslandCapsule,
        MusicStyle::Sanctuary,
        MusicStyle::VinylDeck,
        MusicStyle::MinimalPill,
        MusicStyle::TurntablePro,
        MusicStyle::DualFloatOrb,
        MusicStyle::EditorialSleeve,
    ];

    pub const SPECTRUM_EQ_FOLDER: [MusicStyle; 6] = [
        MusicStyle::SpectrumDeck,
        MusicStyle::NeonWave,
        MusicStyle::RadialHalo,
        MusicStyle::OscilloscopeCrt,
        MusicStyle::RibbonFlow,
        MusicStyle::EclipsePlayer,
    ];

    pub const ANALOG_HARDWARE_FOLDER: [MusicStyle; 6] = [
        MusicStyle::CassetteDeck,
        MusicStyle::AnalogVuMeter,
        MusicStyle::HifiAmplifier,
        MusicStyle::WinampRack,
        MusicStyle::FlipJukebox,
        MusicStyle::CyberHud,
    ];

    pub fn in_folder(folder: MusicThemeFolder) -> &'static [MusicStyle] {
        match folder {
            MusicThemeFolder::All => &Self::ALL,
            MusicThemeFolder::KineticPlus => &Self::KINETIC_PLUS_FOLDER,
            MusicThemeFolder::DotMatrix => &Self::DOT_MATRIX_FOLDER,
            MusicThemeFolder::ExpressiveTonal => &Self::EXPRESSIVE_TONAL_FOLDER,
            MusicThemeFolder::LiquidGlass => &Self::LIQUID_GLASS_FOLDER,
            MusicThemeFolder::OverdropMinimal => &Self::OVERDROP_MINIMAL_FOLDER,
            MusicThemeFolder::ModularBento => &Self::MODULAR_BENTO_FOLDER,
            MusicThemeFolder::FieldConsole => &Self::FIELD_CONSOLE_FOLDER,
            MusicThemeFolder::ChronoLcd => &Self::CHRONO_LCD_FOLDER,
            MusicThemeFolder::Horology => &Self::HOROLOGY_FOLDER,
            MusicThemeFolder::Realistic => &Self::REALISTIC_FOLDER,
            MusicThemeFolder::GlassVinyl => &Self::GLASS_VINYL_FOLDER,
            MusicThemeFolder::SpectrumEq => &Self::SPECTRUM_EQ_FOLDER,
            MusicThemeFolder::AnalogHardware => &Self::ANALOG_HARDWARE_FOLDER,
        }
    }

    pub fn as_str(self) -> &'static str {
        if let Some(ft) = self.flagship_theme() {
            return ft.as_str();
        }
        if let Some(fin) = self.dot_matrix_finish() {
            return fin.as_str();
        }
        if let Some(ht) = self.horology_theme() {
            return ht.as_str();
        }
        match self {
            MusicStyle::KineticVinylTurntable => "kinetic_vinyl_turntable",
            MusicStyle::KineticCassetteDeck => "kinetic_cassette_deck",
            MusicStyle::KineticAuroraWave => "kinetic_aurora_wave",
            MusicStyle::Sanctuary => "sanctuary",
            MusicStyle::VinylDeck => "vinyl_deck",
            MusicStyle::MinimalPill => "minimal_pill",
            MusicStyle::SpectrumDeck => "spectrum_deck",
            MusicStyle::NeonWave => "neon_wave",
            MusicStyle::CyberHud => "cyber_hud",
            MusicStyle::TurntablePro => "turntable_pro",
            MusicStyle::DualFloatOrb => "dual_float_orb",
            MusicStyle::EditorialSleeve => "editorial_sleeve",
            MusicStyle::RadialHalo => "radial_halo",
            MusicStyle::OscilloscopeCrt => "oscilloscope_crt",
            MusicStyle::RibbonFlow => "ribbon_flow",
            MusicStyle::EclipsePlayer => "eclipse_player",
            MusicStyle::CassetteDeck => "cassette_deck",
            MusicStyle::AnalogVuMeter => "analog_vu_meter",
            MusicStyle::HifiAmplifier => "hifi_amplifier",
            MusicStyle::WinampRack => "winamp_rack",
            MusicStyle::FlipJukebox => "flip_jukebox",
            MusicStyle::VacuumTubeAmp => "vacuum_tube_amp",
            MusicStyle::BrushedTitaniumDeck => "brushed_titanium_deck",
            MusicStyle::RainWindowPlayer => "rain_window_player",
            MusicStyle::CalmWaterRipple => "calm_water_ripple",
            MusicStyle::LeatherFieldAudio => "leather_field_audio",
            MusicStyle::WalnutHiFiConsole => "walnut_hifi_console",
            MusicStyle::AbyssalTrenchAudio => "abyssal_trench_audio",
            MusicStyle::GlacierIceAudio => "glacier_ice_audio",
            MusicStyle::CarbonSteelDeck => "carbon_steel_deck",
            MusicStyle::GoldenHourAudio => "golden_hour_audio",
            MusicStyle::DynamicIslandCapsule => "dynamic_island_capsule",
            _ => "horo_royal_oak",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if let Some(ht) = crate::horology_pbr::HorologyTheme::from_str(s) {
            return Self::HOROLOGY_FOLDER[ht.idx()];
        }
        match s.trim().to_ascii_lowercase().as_str() {
            "kinetic_vinyl_turntable" => MusicStyle::KineticVinylTurntable,
            "kinetic_cassette_deck" => MusicStyle::KineticCassetteDeck,
            "kinetic_aurora_wave" => MusicStyle::KineticAuroraWave,
            "expressive_wallpaper" => MusicStyle::ExpressiveWallpaperMusic,
            "expressive_sage_clay" => MusicStyle::ExpressiveSageClayMusic,
            "expressive_deep_dark" => MusicStyle::ExpressiveDeepDarkMusic,
            "liquid_glass_clear" => MusicStyle::GlassClearMusic,
            "liquid_glass_smoked" => MusicStyle::GlassSmokedMusic,
            "liquid_glass_wallpaper" => MusicStyle::GlassWallpaperMusic,
            "overdrop_borderless" => MusicStyle::OverdropBorderlessMusic,
            "overdrop_amoled" => MusicStyle::OverdropAmoledMusic,
            "overdrop_paper_white" => MusicStyle::OverdropPaperMusic,
            "bento_matte_dark" => MusicStyle::BentoDarkMusic,
            "bento_ceramic_light" => MusicStyle::BentoLightMusic,
            "bento_adaptive_slate" => MusicStyle::BentoSlateMusic,
            "console_aluminum" => MusicStyle::ConsoleAluminumMusic,
            "console_graphite" => MusicStyle::ConsoleGraphiteMusic,
            "console_olive" => MusicStyle::ConsoleOliveMusic,
            "chrono_lcd_olive" => MusicStyle::LcdOliveMusic,
            "chrono_lcd_ice" => MusicStyle::LcdIceMusic,
            "chrono_lcd_amber" => MusicStyle::LcdAmberMusic,
            "dot_matrix_obsidian" => MusicStyle::DotMatrixObsidian,
            "dot_matrix_chalk" => MusicStyle::DotMatrixChalk,
            "dot_matrix_glass" => MusicStyle::DotMatrixGlass,
            "vinyl_deck" | "vinyl" => MusicStyle::VinylDeck,
            "minimal_pill" | "pill" => MusicStyle::MinimalPill,
            "spectrum_deck" | "spectrum" => MusicStyle::SpectrumDeck,
            "neon_wave" | "wave" => MusicStyle::NeonWave,
            "cyber_hud" | "cyber" => MusicStyle::CyberHud,
            "turntable_pro" | "turntable" => MusicStyle::TurntablePro,
            "dual_float_orb" | "dual_orb" => MusicStyle::DualFloatOrb,
            "editorial_sleeve" | "sleeve" => MusicStyle::EditorialSleeve,
            "radial_halo" | "radial" => MusicStyle::RadialHalo,
            "oscilloscope_crt" | "oscilloscope" | "crt" => MusicStyle::OscilloscopeCrt,
            "ribbon_flow" | "ribbon" => MusicStyle::RibbonFlow,
            "eclipse_player" | "eclipse" => MusicStyle::EclipsePlayer,
            "cassette_deck" | "cassette" | "tape" => MusicStyle::CassetteDeck,
            "analog_vu_meter" | "vu" | "vu_meter" => MusicStyle::AnalogVuMeter,
            "hifi_amplifier" | "hifi" | "amp" => MusicStyle::HifiAmplifier,
            "winamp_rack" | "winamp" | "rack" => MusicStyle::WinampRack,
            "flip_jukebox" | "jukebox" | "flip" => MusicStyle::FlipJukebox,
            "vacuum_tube_amp" | "vacuum_tube" | "tube_amp" => MusicStyle::VacuumTubeAmp,
            "brushed_titanium_deck" | "titanium_deck" => MusicStyle::BrushedTitaniumDeck,
            "rain_window_player" | "rain_player" => MusicStyle::RainWindowPlayer,
            "calm_water_ripple" | "water_ripple" => MusicStyle::CalmWaterRipple,
            "leather_field_audio" | "leather_audio" => MusicStyle::LeatherFieldAudio,
            "walnut_hifi_console" | "walnut_hifi" => MusicStyle::WalnutHiFiConsole,
            "abyssal_trench_audio" | "abyssal_audio" => MusicStyle::AbyssalTrenchAudio,
            "glacier_ice_audio" | "glacier_audio" => MusicStyle::GlacierIceAudio,
            "carbon_steel_deck" | "carbon_deck" => MusicStyle::CarbonSteelDeck,
            "golden_hour_audio" | "golden_audio" => MusicStyle::GoldenHourAudio,
            "dynamic_island_capsule" | "island_capsule" | "dynamic_island" => MusicStyle::DynamicIslandCapsule,
            _ => MusicStyle::Sanctuary,
        }
    }

    pub fn label(self) -> &'static str {
        if let Some(kv) = self.kinetic_variant() {
            return kv.label();
        }
        if let Some(ft) = self.flagship_theme() {
            return ft.label();
        }
        if let Some(fin) = self.dot_matrix_finish() {
            return fin.label();
        }
        if let Some(ht) = self.horology_theme() {
            return ht.label();
        }
        match self {
            MusicStyle::Sanctuary => "Autumn Sanctuary",
            MusicStyle::VinylDeck => "Spinning Vinyl Deck",
            MusicStyle::MinimalPill => "Floating Glass Pill",
            MusicStyle::SpectrumDeck => "Live Spectrum Bar",
            MusicStyle::NeonWave => "Neon Wave Studio",
            MusicStyle::CyberHud => "Cyber HUD Player",
            MusicStyle::TurntablePro => "Pro Plinth Turntable",
            MusicStyle::DualFloatOrb => "Dual Orbit & Pill",
            MusicStyle::EditorialSleeve => "Vinyl Jacket Peek",
            MusicStyle::RadialHalo => "Radial Halo 360°",
            MusicStyle::OscilloscopeCrt => "Oscilloscope CRT",
            MusicStyle::RibbonFlow => "Symmetry Wave Flow",
            MusicStyle::EclipsePlayer => "Solar Eclipse Wing",
            MusicStyle::CassetteDeck => "1984 Chrome Cassette",
            MusicStyle::AnalogVuMeter => "Twin Amber VU Meter",
            MusicStyle::HifiAmplifier => "Anodized Hi-Fi Amp",
            MusicStyle::WinampRack => "Studio Micro Rack",
            MusicStyle::FlipJukebox => "Split-Flap Jukebox",
            MusicStyle::VacuumTubeAmp => "12AX7 Vacuum Tube Amp",
            MusicStyle::BrushedTitaniumDeck => "Brushed Titanium Hi-Fi",
            MusicStyle::RainWindowPlayer => "Rainy Windowpane",
            MusicStyle::CalmWaterRipple => "Calm Ocean Lagoon",
            MusicStyle::LeatherFieldAudio => "Executive Leather Deck",
            MusicStyle::WalnutHiFiConsole => "Vintage Walnut Hi-Fi",
            MusicStyle::AbyssalTrenchAudio => "Deep Abyssal Sonar",
            MusicStyle::GlacierIceAudio => "Nordic Glacial Prism",
            MusicStyle::CarbonSteelDeck => "Matte Carbon Audio",
            MusicStyle::GoldenHourAudio => "Golden Hour Horizon",
            MusicStyle::DynamicIslandCapsule => "Dynamic Island Pill",
            _ => "Royal Oak Guilloché Steel",
        }
    }

    pub fn subtitle(self) -> &'static str {
        if let Some(kv) = self.kinetic_variant() {
            return kv.subtitle();
        }
        if let Some(ft) = self.flagship_theme() {
            return ft.subtitle();
        }
        if let Some(fin) = self.dot_matrix_finish() {
            return match fin {
                crate::dot_matrix_widgets::DotMatrixFinish::Obsidian => "Matte obsidian deck • Spinning vinyl & live 4x16 dot EQ",
                crate::dot_matrix_widgets::DotMatrixFinish::Chalk => "Matte chalk deck • Spinning vinyl & live 4x16 dot EQ",
                crate::dot_matrix_widgets::DotMatrixFinish::FrostedGlass => "Frosted glass deck • Spinning vinyl & live 4x16 dot EQ",
            };
        }
        if let Some(ht) = self.horology_theme() {
            return ht.subtitle();
        }
        match self {
            MusicStyle::Sanctuary => "Warm crystal card • Squircle art & 12-band EQ",
            MusicStyle::VinylDeck => "Turntable vinyl disc • Golden tonearm accent",
            MusicStyle::MinimalPill => "Ultra-clean capsule • glowing transport ring",
            MusicStyle::SpectrumDeck => "Full-card 24-band equalizer behind track info",
            MusicStyle::NeonWave => "Dual-ribbon audio waveform streaming behind text",
            MusicStyle::CyberHud => "Tech HUD brackets • LED peak meter & neon frame",
            MusicStyle::TurntablePro => "Protruding LP platter • S-tonearm & brushed plinth",
            MusicStyle::DualFloatOrb => "Detached radial EQ cover orb + capsule console",
            MusicStyle::EditorialSleeve => "Collector square sleeve + half-pulled vinyl disc",
            MusicStyle::RadialHalo => "Open 360° reactive sound rings + frosted console",
            MusicStyle::OscilloscopeCrt => "Circular Lissajous scope • Live harmonic loop",
            MusicStyle::RibbonFlow => "Mirrored upper/lower stereo audio horizon",
            MusicStyle::EclipsePlayer => "Twin glass wings bisected by central cover disc",
            MusicStyle::CassetteDeck => "Spinning spoked reels • Paper label & tape bridge",
            MusicStyle::AnalogVuMeter => "Twin backlit L/R amber needle VU meters",
            MusicStyle::HifiAmplifier => "Machined console • LED gain ladder & tactile keys",
            MusicStyle::WinampRack => "2-tier studio rack • Peak-hold analyzer & readout",
            MusicStyle::FlipJukebox => "Hinged split-flap song tiles & framed art card",
            MusicStyle::VacuumTubeAmp => "Glowing glass triodes • Champagne brass & VU",
            MusicStyle::BrushedTitaniumDeck => "Anisotropic CNC titanium • Ballistic VU & bolts",
            MusicStyle::RainWindowPlayer => "Optical raindrops • Interactive wiper & twilight bokeh",
            MusicStyle::CalmWaterRipple => "Voronoi water caustics • Audio & cursor ripples",
            MusicStyle::LeatherFieldAudio => "Pebble leather • Waxed stitches & brass meters",
            MusicStyle::WalnutHiFiConsole => "Cathedral black walnut • Slotted brass & analog VU",
            MusicStyle::AbyssalTrenchAudio => "Bioluminescent sonar • Deep trench audio wave",
            MusicStyle::GlacierIceAudio => "Crystalline ice • 45° chromatic prism spectrum",
            MusicStyle::CarbonSteelDeck => "2x2 twill carbon • Stainless hex bolts & orange EQ",
            MusicStyle::GoldenHourAudio => "Coastal dusk glare • Shimmering solar audio wave",
            MusicStyle::DynamicIslandCapsule => "Frosted smoked capsule • squircle art, controls & live EQ",
            _ => "Sapphire turntable bezel • Twin analog VU dials & crown keys",
        }
    }

    pub fn badge(self) -> &'static str {
        if let Some(kv) = self.kinetic_variant() {
            return kv.badge();
        }
        if let Some(ft) = self.flagship_theme() {
            return ft.badge();
        }
        if let Some(fin) = self.dot_matrix_finish() {
            return fin.badge();
        }
        if let Some(ht) = self.horology_theme() {
            return ht.badge();
        }
        match self {
            MusicStyle::Sanctuary => "Classic",
            MusicStyle::VinylDeck => "Vinyl",
            MusicStyle::MinimalPill => "Capsule",
            MusicStyle::SpectrumDeck => "Full EQ",
            MusicStyle::NeonWave => "Wave",
            MusicStyle::CyberHud => "Cyber",
            MusicStyle::TurntablePro => "Plinth",
            MusicStyle::DualFloatOrb => "Dual",
            MusicStyle::EditorialSleeve => "Sleeve",
            MusicStyle::RadialHalo => "360°",
            MusicStyle::OscilloscopeCrt => "Scope",
            MusicStyle::RibbonFlow => "Mirror",
            MusicStyle::EclipsePlayer => "Eclipse",
            MusicStyle::CassetteDeck => "Retro",
            MusicStyle::AnalogVuMeter => "VU L/R",
            MusicStyle::HifiAmplifier => "Hi-Fi",
            MusicStyle::WinampRack => "Rack",
            MusicStyle::FlipJukebox => "Flip",
            MusicStyle::VacuumTubeAmp => "Tube",
            MusicStyle::BrushedTitaniumDeck => "CNC Ti",
            MusicStyle::RainWindowPlayer => "Rain",
            MusicStyle::CalmWaterRipple => "Lagoon",
            MusicStyle::LeatherFieldAudio => "Leather",
            MusicStyle::WalnutHiFiConsole => "Walnut",
            MusicStyle::AbyssalTrenchAudio => "Abyssal",
            MusicStyle::GlacierIceAudio => "Glacial",
            MusicStyle::CarbonSteelDeck => "Carbon",
            MusicStyle::GoldenHourAudio => "Sunset",
            MusicStyle::DynamicIslandCapsule => "Island",
            _ => "Horology",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VitalsThemeFolder {
    All,
    KineticPlus,
    DotMatrix,
    ExpressiveTonal,
    LiquidGlass,
    OverdropMinimal,
    ModularBento,
    FieldConsole,
    ChronoLcd,
    Horology,
    Classic,
}

impl VitalsThemeFolder {
    pub fn label(self) -> &'static str {
        match self {
            VitalsThemeFolder::All => "All Vitals (39)",
            VitalsThemeFolder::KineticPlus => "Living Kinetic Pro (3)",
            VitalsThemeFolder::DotMatrix => "Dot Matrix Industrial (3)",
            VitalsThemeFolder::ExpressiveTonal => "Organic Tonal Expressive (3)",
            VitalsThemeFolder::LiquidGlass => "True Liquid Glass (3)",
            VitalsThemeFolder::OverdropMinimal => "Overdrop Minimal (3)",
            VitalsThemeFolder::ModularBento => "Clean Modular Bento (3)",
            VitalsThemeFolder::FieldConsole => "Field Console Hardware (3)",
            VitalsThemeFolder::ChronoLcd => "Chrono LCD 1984 (3)",
            VitalsThemeFolder::Horology => "Photorealistic Horology (10)",
            VitalsThemeFolder::Classic => "Classic & HUD (5)",
        }
    }
}

pub const VITALS_KINETIC_STYLES: [u8; 3] = [36, 37, 38];
pub const VITALS_HOROLOGY_STYLES: [u8; 10] = [5, 6, 7, 8, 9, 10, 11, 12, 13, 14];
pub const VITALS_DOT_MATRIX_STYLES: [u8; 3] = [15, 16, 17];
pub const VITALS_EXPRESSIVE_STYLES: [u8; 3] = [18, 19, 20];
pub const VITALS_LIQUID_GLASS_STYLES: [u8; 3] = [21, 22, 23];
pub const VITALS_OVERDROP_STYLES: [u8; 3] = [24, 25, 26];
pub const VITALS_BENTO_STYLES: [u8; 3] = [27, 28, 29];
pub const VITALS_CONSOLE_STYLES: [u8; 3] = [30, 31, 32];
pub const VITALS_LCD_STYLES: [u8; 3] = [33, 34, 35];
pub const VITALS_CLASSIC_STYLES: [u8; 5] = [4, 0, 1, 2, 3];
pub const VITALS_ALL_STYLES: [u8; 39] = [
    36, 37, 38, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35,
    5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 4, 0, 1, 2, 3,
];

pub fn vitals_styles_in_folder(folder: VitalsThemeFolder) -> &'static [u8] {
    match folder {
        VitalsThemeFolder::All => &VITALS_ALL_STYLES,
        VitalsThemeFolder::KineticPlus => &VITALS_KINETIC_STYLES,
        VitalsThemeFolder::DotMatrix => &VITALS_DOT_MATRIX_STYLES,
        VitalsThemeFolder::ExpressiveTonal => &VITALS_EXPRESSIVE_STYLES,
        VitalsThemeFolder::LiquidGlass => &VITALS_LIQUID_GLASS_STYLES,
        VitalsThemeFolder::OverdropMinimal => &VITALS_OVERDROP_STYLES,
        VitalsThemeFolder::ModularBento => &VITALS_BENTO_STYLES,
        VitalsThemeFolder::FieldConsole => &VITALS_CONSOLE_STYLES,
        VitalsThemeFolder::ChronoLcd => &VITALS_LCD_STYLES,
        VitalsThemeFolder::Horology => &VITALS_HOROLOGY_STYLES,
        VitalsThemeFolder::Classic => &VITALS_CLASSIC_STYLES,
    }
}

#[inline]
pub const fn vitals_style_kinetic(st: u8) -> Option<crate::kinetic_widgets::KineticVitalsVariant> {
    crate::kinetic_widgets::KineticVitalsVariant::from_style(st)
}

#[inline]
pub const fn vitals_style_is_plus_only(st: u8) -> bool {
    vitals_style_kinetic(st).is_some()
}

#[inline]
pub fn vitals_style_flagship(st: u8) -> Option<crate::flagship_widgets::FlagshipTheme> {
    if (18..=35).contains(&st) {
        crate::flagship_widgets::FlagshipTheme::from_idx((st - 18) as usize)
    } else {
        None
    }
}

#[inline]
pub fn vitals_style_dot_matrix(st: u8) -> Option<crate::dot_matrix_widgets::DotMatrixFinish> {
    if (15..=17).contains(&st) {
        crate::dot_matrix_widgets::DotMatrixFinish::from_idx((st - 15) as usize)
    } else {
        None
    }
}

#[inline]
pub fn vitals_style_horology(st: u8) -> Option<crate::horology_pbr::HorologyTheme> {
    if (5..15).contains(&st) {
        crate::horology_pbr::HorologyTheme::from_idx((st - 5) as usize)
    } else {
        None
    }
}

#[inline]
pub fn vitals_style_has_idle_motion(st: u8) -> bool {
    vitals_style_kinetic(st).is_some()
        || vitals_style_dot_matrix(st).is_some()
        || vitals_style_flagship(st).is_some()
        || vitals_style_horology(st)
            .map(|h| h.has_idle_motion())
            .unwrap_or(false)
}

#[inline]
pub fn vitals_uses_quad_telemetry(st: u8) -> bool {
    st == 4 || vitals_style_horology(st).is_some()
}

pub fn vitals_style_label(st: u8) -> &'static str {
    if let Some(kv) = vitals_style_kinetic(st) {
        return kv.label();
    }
    if let Some(ft) = vitals_style_flagship(st) {
        return ft.label();
    }
    if let Some(fin) = vitals_style_dot_matrix(st) {
        return fin.label();
    }
    if let Some(ht) = vitals_style_horology(st) {
        return ht.label();
    }
    match st {
        0 => "Capsule Bars",
        1 => "Radial Rings",
        2 => "Cyber HUD",
        3 => "Minimal Text",
        _ => "Ring-Pill HUD",
    }
}

pub fn vitals_style_subtitle(st: u8) -> &'static str {
    if let Some(kv) = vitals_style_kinetic(st) {
        return kv.subtitle();
    }
    if let Some(ft) = vitals_style_flagship(st) {
        return ft.subtitle();
    }
    if let Some(fin) = vitals_style_dot_matrix(st) {
        return match fin {
            crate::dot_matrix_widgets::DotMatrixFinish::Obsidian => "Matte obsidian stadium pill • Dual 28-dot CPU & RAM rings",
            crate::dot_matrix_widgets::DotMatrixFinish::Chalk => "Matte chalk stadium pill • Dual 28-dot CPU & RAM rings",
            crate::dot_matrix_widgets::DotMatrixFinish::FrostedGlass => "Frosted glass stadium pill • Dual 28-dot CPU & RAM rings",
        };
    }
    if let Some(ht) = vitals_style_horology(st) {
        return ht.subtitle();
    }
    match st {
        0 => "Classic capsule telemetry with horizontal load bars",
        1 => "Circular radial rings for CPU, RAM & Power",
        2 => "Bracketed monospace telemetry HUD",
        3 => "Ultra-minimal pure typographic metrics",
        _ => "Quad CPU / GPU / RAM / TEMP ring-pill cockpit",
    }
}

pub fn vitals_style_badge(st: u8) -> &'static str {
    if let Some(kv) = vitals_style_kinetic(st) {
        return kv.badge();
    }
    if let Some(ft) = vitals_style_flagship(st) {
        return ft.badge();
    }
    if let Some(fin) = vitals_style_dot_matrix(st) {
        return fin.badge();
    }
    if let Some(ht) = vitals_style_horology(st) {
        return ht.badge();
    }
    match st {
        0 => "Bars",
        1 => "Rings",
        2 => "Cyber",
        3 => "Minimal",
        _ => "Quad HUD",
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CcThemeFolder {
    All,
    KineticPlus,
    DotMatrix,
    ExpressiveTonal,
    LiquidGlass,
    OverdropMinimal,
    ModularBento,
    FieldConsole,
    ChronoLcd,
    Horology,
    Classic,
}

impl CcThemeFolder {
    pub fn label(self) -> &'static str {
        match self {
            CcThemeFolder::All => "All Control Centers (37)",
            CcThemeFolder::KineticPlus => "Living Kinetic Pro (2)",
            CcThemeFolder::DotMatrix => "Dot Matrix Industrial (3)",
            CcThemeFolder::ExpressiveTonal => "Organic Tonal Expressive (3)",
            CcThemeFolder::LiquidGlass => "True Liquid Glass (3)",
            CcThemeFolder::OverdropMinimal => "Overdrop Minimal (3)",
            CcThemeFolder::ModularBento => "Clean Modular Bento (3)",
            CcThemeFolder::FieldConsole => "Field Console Hardware (3)",
            CcThemeFolder::ChronoLcd => "Chrono LCD 1984 (3)",
            CcThemeFolder::Horology => "Photorealistic Horology (10)",
            CcThemeFolder::Classic => "Classic Tiles (4)",
        }
    }
}

pub const CC_KINETIC_STYLES: [u8; 2] = [35, 36];
pub const CC_HOROLOGY_STYLES: [u8; 10] = [4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
pub const CC_DOT_MATRIX_STYLES: [u8; 3] = [14, 15, 16];
pub const CC_EXPRESSIVE_STYLES: [u8; 3] = [17, 18, 19];
pub const CC_LIQUID_GLASS_STYLES: [u8; 3] = [20, 21, 22];
pub const CC_OVERDROP_STYLES: [u8; 3] = [23, 24, 25];
pub const CC_BENTO_STYLES: [u8; 3] = [26, 27, 28];
pub const CC_CONSOLE_STYLES: [u8; 3] = [29, 30, 31];
pub const CC_LCD_STYLES: [u8; 3] = [32, 33, 34];
pub const CC_CLASSIC_STYLES: [u8; 4] = [0, 1, 2, 3];
pub const CC_ALL_STYLES: [u8; 37] = [
    35, 36, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34,
    4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 0, 1, 2, 3,
];

pub fn cc_styles_in_folder(folder: CcThemeFolder) -> &'static [u8] {
    match folder {
        CcThemeFolder::All => &CC_ALL_STYLES,
        CcThemeFolder::KineticPlus => &CC_KINETIC_STYLES,
        CcThemeFolder::DotMatrix => &CC_DOT_MATRIX_STYLES,
        CcThemeFolder::ExpressiveTonal => &CC_EXPRESSIVE_STYLES,
        CcThemeFolder::LiquidGlass => &CC_LIQUID_GLASS_STYLES,
        CcThemeFolder::OverdropMinimal => &CC_OVERDROP_STYLES,
        CcThemeFolder::ModularBento => &CC_BENTO_STYLES,
        CcThemeFolder::FieldConsole => &CC_CONSOLE_STYLES,
        CcThemeFolder::ChronoLcd => &CC_LCD_STYLES,
        CcThemeFolder::Horology => &CC_HOROLOGY_STYLES,
        CcThemeFolder::Classic => &CC_CLASSIC_STYLES,
    }
}

#[inline]
pub const fn cc_style_kinetic(st: u8) -> Option<crate::kinetic_widgets::KineticCcVariant> {
    crate::kinetic_widgets::KineticCcVariant::from_style(st)
}

#[inline]
pub const fn cc_style_is_plus_only(st: u8) -> bool {
    cc_style_kinetic(st).is_some()
}

#[inline]
pub fn cc_style_flagship(st: u8) -> Option<crate::flagship_widgets::FlagshipTheme> {
    if (17..=34).contains(&st) {
        crate::flagship_widgets::FlagshipTheme::from_idx((st - 17) as usize)
    } else {
        None
    }
}

#[inline]
pub fn cc_style_dot_matrix(st: u8) -> Option<crate::dot_matrix_widgets::DotMatrixFinish> {
    if (14..=16).contains(&st) {
        crate::dot_matrix_widgets::DotMatrixFinish::from_idx((st - 14) as usize)
    } else {
        None
    }
}

#[inline]
pub fn cc_style_horology(st: u8) -> Option<crate::horology_pbr::HorologyTheme> {
    if (4..14).contains(&st) {
        crate::horology_pbr::HorologyTheme::from_idx((st - 4) as usize)
    } else {
        None
    }
}

#[inline]
pub fn cc_style_has_idle_motion(st: u8) -> bool {
    cc_style_kinetic(st).is_some()
        || cc_style_dot_matrix(st).is_some()
        || cc_style_flagship(st).is_some()
        || cc_style_horology(st)
            .map(|h| h.has_idle_motion())
            .unwrap_or(false)
}

pub fn cc_style_label(st: u8) -> &'static str {
    if let Some(kv) = cc_style_kinetic(st) {
        return kv.label();
    }
    if let Some(ft) = cc_style_flagship(st) {
        return ft.label();
    }
    if let Some(fin) = cc_style_dot_matrix(st) {
        return fin.label();
    }
    if let Some(ht) = cc_style_horology(st) {
        return ht.label();
    }
    match st {
        0 => "Rounded Glass",
        1 => "Capsule Pill",
        2 => "Cyber Chamfer",
        _ => "Minimal Flat",
    }
}

pub fn cc_style_subtitle(st: u8) -> &'static str {
    if let Some(kv) = cc_style_kinetic(st) {
        return kv.subtitle();
    }
    if let Some(ft) = cc_style_flagship(st) {
        return ft.subtitle();
    }
    if let Some(fin) = cc_style_dot_matrix(st) {
        return match fin {
            crate::dot_matrix_widgets::DotMatrixFinish::Obsidian => "Floating obsidian tactile circles • Crimson Wi-Fi & dot sliders",
            crate::dot_matrix_widgets::DotMatrixFinish::Chalk => "Floating chalk tactile circles • Crimson Wi-Fi & dot sliders",
            crate::dot_matrix_widgets::DotMatrixFinish::FrostedGlass => "Floating frosted glass circles • Crimson Wi-Fi & dot sliders",
        };
    }
    if let Some(ht) = cc_style_horology(st) {
        return ht.subtitle();
    }
    match st {
        0 => "Soft rounded quick-action tiles & frosted sliders",
        1 => "Full-capsule tactile pill controls",
        2 => "Precision sharp-beveled chamfer tiles",
        _ => "Ultra-clean translucent minimal controls",
    }
}

pub fn cc_style_badge(st: u8) -> &'static str {
    if let Some(kv) = cc_style_kinetic(st) {
        return kv.badge();
    }
    if let Some(ft) = cc_style_flagship(st) {
        return ft.badge();
    }
    if let Some(fin) = cc_style_dot_matrix(st) {
        return fin.badge();
    }
    if let Some(ht) = cc_style_horology(st) {
        return ht.badge();
    }
    match st {
        0 => "Glass",
        1 => "Pill",
        2 => "Chamfer",
        _ => "Flat",
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AppsThemeFolder {
    All,
    KineticPlus,
    DotMatrix,
    ExpressiveTonal,
    LiquidGlass,
    OverdropMinimal,
    ModularBento,
    FieldConsole,
    ChronoLcd,
    Horology,
    Classic,
}

impl AppsThemeFolder {
    pub fn label(self) -> &'static str {
        match self {
            AppsThemeFolder::All => "All Quick Apps (37)",
            AppsThemeFolder::KineticPlus => "Living Kinetic Pro (2)",
            AppsThemeFolder::DotMatrix => "Dot Matrix Industrial (3)",
            AppsThemeFolder::ExpressiveTonal => "Organic Tonal Expressive (3)",
            AppsThemeFolder::LiquidGlass => "True Liquid Glass (3)",
            AppsThemeFolder::OverdropMinimal => "Overdrop Minimal (3)",
            AppsThemeFolder::ModularBento => "Clean Modular Bento (3)",
            AppsThemeFolder::FieldConsole => "Field Console Hardware (3)",
            AppsThemeFolder::ChronoLcd => "Chrono LCD 1984 (3)",
            AppsThemeFolder::Horology => "Photorealistic Horology (10)",
            AppsThemeFolder::Classic => "Classic Shapes (4)",
        }
    }
}

pub const APPS_KINETIC_STYLES: [u8; 2] = [35, 36];
pub const APPS_HOROLOGY_STYLES: [u8; 10] = [4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
pub const APPS_DOT_MATRIX_STYLES: [u8; 3] = [14, 15, 16];
pub const APPS_EXPRESSIVE_STYLES: [u8; 3] = [17, 18, 19];
pub const APPS_LIQUID_GLASS_STYLES: [u8; 3] = [20, 21, 22];
pub const APPS_OVERDROP_STYLES: [u8; 3] = [23, 24, 25];
pub const APPS_BENTO_STYLES: [u8; 3] = [26, 27, 28];
pub const APPS_CONSOLE_STYLES: [u8; 3] = [29, 30, 31];
pub const APPS_LCD_STYLES: [u8; 3] = [32, 33, 34];
pub const APPS_CLASSIC_STYLES: [u8; 4] = [0, 1, 2, 3];
pub const APPS_ALL_STYLES: [u8; 37] = [
    35, 36, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34,
    4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 0, 1, 2, 3,
];

pub fn apps_styles_in_folder(folder: AppsThemeFolder) -> &'static [u8] {
    match folder {
        AppsThemeFolder::All => &APPS_ALL_STYLES,
        AppsThemeFolder::KineticPlus => &APPS_KINETIC_STYLES,
        AppsThemeFolder::DotMatrix => &APPS_DOT_MATRIX_STYLES,
        AppsThemeFolder::ExpressiveTonal => &APPS_EXPRESSIVE_STYLES,
        AppsThemeFolder::LiquidGlass => &APPS_LIQUID_GLASS_STYLES,
        AppsThemeFolder::OverdropMinimal => &APPS_OVERDROP_STYLES,
        AppsThemeFolder::ModularBento => &APPS_BENTO_STYLES,
        AppsThemeFolder::FieldConsole => &APPS_CONSOLE_STYLES,
        AppsThemeFolder::ChronoLcd => &APPS_LCD_STYLES,
        AppsThemeFolder::Horology => &APPS_HOROLOGY_STYLES,
        AppsThemeFolder::Classic => &APPS_CLASSIC_STYLES,
    }
}

#[inline]
pub const fn apps_style_kinetic(st: u8) -> Option<crate::kinetic_widgets::KineticAppsVariant> {
    crate::kinetic_widgets::KineticAppsVariant::from_style(st)
}

#[inline]
pub const fn apps_style_is_plus_only(st: u8) -> bool {
    apps_style_kinetic(st).is_some()
}

#[inline]
pub fn apps_style_flagship(st: u8) -> Option<crate::flagship_widgets::FlagshipTheme> {
    if (17..=34).contains(&st) {
        crate::flagship_widgets::FlagshipTheme::from_idx((st - 17) as usize)
    } else {
        None
    }
}

#[inline]
pub fn apps_style_dot_matrix(st: u8) -> Option<crate::dot_matrix_widgets::DotMatrixFinish> {
    if (14..=16).contains(&st) {
        crate::dot_matrix_widgets::DotMatrixFinish::from_idx((st - 14) as usize)
    } else {
        None
    }
}

#[inline]
pub fn apps_style_horology(st: u8) -> Option<crate::horology_pbr::HorologyTheme> {
    if (4..14).contains(&st) {
        crate::horology_pbr::HorologyTheme::from_idx((st - 4) as usize)
    } else {
        None
    }
}

#[inline]
pub fn apps_style_has_idle_motion(st: u8) -> bool {
    apps_style_kinetic(st).is_some()
        || apps_style_dot_matrix(st).is_some()
        || apps_style_flagship(st).is_some()
        || apps_style_horology(st)
            .map(|h| h.has_idle_motion())
            .unwrap_or(false)
}

pub fn apps_style_label(st: u8) -> &'static str {
    if let Some(kv) = apps_style_kinetic(st) {
        return kv.label();
    }
    if let Some(ft) = apps_style_flagship(st) {
        return ft.label();
    }
    if let Some(fin) = apps_style_dot_matrix(st) {
        return fin.label();
    }
    if let Some(ht) = apps_style_horology(st) {
        return ht.label();
    }
    match st {
        0 => "Squircle Glass",
        1 => "Circle Orb",
        2 => "Hexagon Tile",
        _ => "Cyber Chamfer",
    }
}

pub fn apps_style_subtitle(st: u8) -> &'static str {
    if let Some(kv) = apps_style_kinetic(st) {
        return kv.subtitle();
    }
    if let Some(ft) = apps_style_flagship(st) {
        return ft.subtitle();
    }
    if let Some(fin) = apps_style_dot_matrix(st) {
        return match fin {
            crate::dot_matrix_widgets::DotMatrixFinish::Obsidian => "Matte obsidian circular icon medallions & crimson hover dot",
            crate::dot_matrix_widgets::DotMatrixFinish::Chalk => "Matte chalk circular icon medallions & crimson hover dot",
            crate::dot_matrix_widgets::DotMatrixFinish::FrostedGlass => "Frosted glass circular icon medallions & crimson hover dot",
        };
    }
    if let Some(ht) = apps_style_horology(st) {
        return ht.subtitle();
    }
    match st {
        0 => "Classic rounded squircle app tiles",
        1 => "Circular floating glass icon medallions",
        2 => "Geometric hexagonal shortcut grid",
        _ => "Octagonal chamfered tech app wells",
    }
}

pub fn apps_style_badge(st: u8) -> &'static str {
    if let Some(kv) = apps_style_kinetic(st) {
        return kv.badge();
    }
    if let Some(ft) = apps_style_flagship(st) {
        return ft.badge();
    }
    if let Some(fin) = apps_style_dot_matrix(st) {
        return fin.badge();
    }
    if let Some(ht) = apps_style_horology(st) {
        return ht.badge();
    }
    match st {
        0 => "Squircle",
        1 => "Orb",
        2 => "Hex",
        _ => "Chamfer",
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClockAlign {
    Left,
    Center,
    Right,
}

impl ClockAlign {
    pub fn as_str(self) -> &'static str {
        match self {
            ClockAlign::Left => "left",
            ClockAlign::Center => "center",
            ClockAlign::Right => "right",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "center" | "mid" => ClockAlign::Center,
            "right" | "end" => ClockAlign::Right,
            _ => ClockAlign::Left,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClockElemId {
    Day = 0,
    Weekday = 1,
    Clock = 2,
    AmPm = 3,
    Orb = 4,
    Date = 5,
    Spine = 6,
    Card = 7,
}

impl ClockElemId {
    pub const ALL: [ClockElemId; 8] = [
        ClockElemId::Day,
        ClockElemId::Weekday,
        ClockElemId::Clock,
        ClockElemId::AmPm,
        ClockElemId::Orb,
        ClockElemId::Date,
        ClockElemId::Spine,
        ClockElemId::Card,
    ];

    pub fn idx(self) -> usize {
        self as usize
    }

    pub fn short_label(self) -> &'static str {
        match self {
            ClockElemId::Day => "Day",
            ClockElemId::Weekday => "Script",
            ClockElemId::Clock => "Time",
            ClockElemId::AmPm => "AM/PM",
            ClockElemId::Orb => "Orb",
            ClockElemId::Date => "Date",
            ClockElemId::Spine => "Spine",
            ClockElemId::Card => "Card",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CanvasStylePreset {
    CyberNeon,
    FrostedLuxury,
    RetroPhosphor,
    MinimalSlate,
    GoldAccent,
}

impl CanvasStylePreset {
    pub const ALL: [CanvasStylePreset; 5] = [
        CanvasStylePreset::CyberNeon,
        CanvasStylePreset::FrostedLuxury,
        CanvasStylePreset::RetroPhosphor,
        CanvasStylePreset::MinimalSlate,
        CanvasStylePreset::GoldAccent,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CanvasStylePreset::CyberNeon => "Cyber Neon",
            CanvasStylePreset::FrostedLuxury => "Frost Luxury",
            CanvasStylePreset::RetroPhosphor => "Retro CRT",
            CanvasStylePreset::MinimalSlate => "Min Slate",
            CanvasStylePreset::GoldAccent => "Gold Accent",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClockElemTransform {
    pub dx: i16,
    pub dy: i16,
    pub scale_pct: u16,
    pub rot_deg: i16,
    pub color_rgb: Option<u32>,
    pub font_scale_pct: u16,
    pub visible: bool,
    pub color2_rgb: Option<u32>,
    pub gradient_angle: u16,
    pub shadow_blur: u8,
    pub glow_rgb: Option<u32>,
    pub border_width: u8,
    pub border_rgb: Option<u32>,
}

impl Default for ClockElemTransform {
    fn default() -> Self {
        Self {
            dx: 0,
            dy: 0,
            scale_pct: 100,
            rot_deg: 0,
            color_rgb: None,
            font_scale_pct: 100,
            visible: true,
            color2_rgb: None,
            gradient_angle: 135,
            shadow_blur: 0,
            glow_rgb: None,
            border_width: 0,
            border_rgb: None,
        }
    }
}

impl ClockElemTransform {
    pub fn is_default(self) -> bool {
        self.dx == 0
            && self.dy == 0
            && self.scale_pct == 100
            && self.rot_deg == 0
            && self.color_rgb.is_none()
            && self.font_scale_pct == 100
            && self.visible
            && self.color2_rgb.is_none()
            && self.shadow_blur == 0
            && self.glow_rgb.is_none()
            && self.border_width == 0
            && self.border_rgb.is_none()
    }

    #[inline]
    pub fn gradient_rgb(self) -> Option<(u32, u32)> {
        Some((self.color_rgb?, self.color2_rgb?))
    }

    pub fn to_csv(self) -> String {
        let fmt_opt_rgb = |opt: Option<u32>| -> String {
            match opt {
                Some(rgb) => format!("0x{:06X}", rgb & 0x00FF_FFFF),
                None => "-".to_string(),
            }
        };
        let col = fmt_opt_rgb(self.color_rgb);
        if self.color2_rgb.is_none()
            && self.gradient_angle == 135
            && self.shadow_blur == 0
            && self.glow_rgb.is_none()
            && self.border_width == 0
            && self.border_rgb.is_none()
        {
            format!(
                "{},{},{},{},{},{},{}",
                self.dx,
                self.dy,
                self.scale_pct,
                self.rot_deg,
                col,
                self.font_scale_pct,
                if self.visible { 1 } else { 0 }
            )
        } else {
            format!(
                "{},{},{},{},{},{},{},{},{},{},{},{},{}",
                self.dx,
                self.dy,
                self.scale_pct,
                self.rot_deg,
                col,
                self.font_scale_pct,
                if self.visible { 1 } else { 0 },
                fmt_opt_rgb(self.color2_rgb),
                self.gradient_angle.min(360),
                self.shadow_blur.min(24),
                fmt_opt_rgb(self.glow_rgb),
                self.border_width.min(6),
                fmt_opt_rgb(self.border_rgb),
            )
        }
    }

    pub fn from_csv(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.split(',').collect();
        if parts.len() != 4 && parts.len() < 7 {
            return None;
        }
        let parse_opt_rgb = |opt_s: Option<&&str>| -> Option<u32> {
            opt_s.and_then(|v| {
                let t = v.trim();
                if t == "-" || t.is_empty() || t.eq_ignore_ascii_case("none") {
                    None
                } else {
                    let hex = t.trim_start_matches("0x").trim_start_matches("0X");
                    u32::from_str_radix(hex, 16).ok().map(|c| c & 0x00FF_FFFF)
                }
            })
        };
        let dx = parts[0].trim().parse::<i16>().ok()?.clamp(-280, 280);
        let dy = parts[1].trim().parse::<i16>().ok()?.clamp(-180, 180);
        let sc = parts[2].trim().parse::<u16>().ok()?.clamp(35, 260);
        let rot = parts[3].trim().parse::<i16>().ok()?.clamp(-180, 180);
        let color_rgb = parse_opt_rgb(parts.get(4));
        let font_scale_pct = parts
            .get(5)
            .and_then(|v| v.trim().parse::<u16>().ok())
            .unwrap_or(100)
            .clamp(50, 220);
        let visible = parts
            .get(6)
            .map(|v| v.trim() != "0")
            .unwrap_or(true);
        let color2_rgb = parse_opt_rgb(parts.get(7));
        let gradient_angle = parts
            .get(8)
            .and_then(|v| v.trim().parse::<u16>().ok())
            .unwrap_or(135)
            .clamp(0, 360);
        let shadow_blur = parts
            .get(9)
            .and_then(|v| v.trim().parse::<u8>().ok())
            .unwrap_or(0)
            .clamp(0, 24);
        let glow_rgb = parse_opt_rgb(parts.get(10));
        let border_width = parts
            .get(11)
            .and_then(|v| v.trim().parse::<u8>().ok())
            .unwrap_or(0)
            .clamp(0, 6);
        let border_rgb = parse_opt_rgb(parts.get(12));
        Some(Self {
            dx,
            dy,
            scale_pct: sc,
            rot_deg: rot,
            color_rgb,
            font_scale_pct: font_scale_pct,
            visible,
            color2_rgb,
            gradient_angle,
            shadow_blur,
            glow_rgb,
            border_width,
            border_rgb,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WidgetCanvasTarget {
    DateTime,
    Vitals,
    Music,
    ControlCenter,
    Apps,
    Ext(ExtWidgetId),
}

impl WidgetCanvasTarget {
    pub fn elem_count(self) -> usize {
        match self {
            WidgetCanvasTarget::DateTime => 8,
            WidgetCanvasTarget::Vitals
            | WidgetCanvasTarget::Music
            | WidgetCanvasTarget::ControlCenter
            | WidgetCanvasTarget::Ext(_) => 6,
            WidgetCanvasTarget::Apps => 5,
        }
    }

    pub fn is_card_slot(self, idx: usize) -> bool {
        match self {
            WidgetCanvasTarget::DateTime => idx == ClockElemId::Card.idx(),
            WidgetCanvasTarget::Vitals
            | WidgetCanvasTarget::Music
            | WidgetCanvasTarget::ControlCenter
            | WidgetCanvasTarget::Ext(_) => idx == 5,
            WidgetCanvasTarget::Apps => idx == 4,
        }
    }

    pub fn is_box_elem(self, idx: usize) -> bool {
        if self.is_card_slot(idx) {
            return true;
        }
        match self {
            WidgetCanvasTarget::DateTime => matches!(idx, 4 | 6),
            WidgetCanvasTarget::Apps => matches!(idx, 0 | 2),
            WidgetCanvasTarget::Vitals => matches!(idx, 3 | 4),
            WidgetCanvasTarget::Music => matches!(idx, 0 | 3 | 4),
            WidgetCanvasTarget::ControlCenter => matches!(idx, 0 | 3 | 4),
            WidgetCanvasTarget::Ext(_) => matches!(idx, 3 | 4),
        }
    }

    pub fn elem_label(self, idx: usize) -> &'static str {
        match self {
            WidgetCanvasTarget::DateTime => ClockElemId::ALL
                .get(idx)
                .map(|c| c.short_label())
                .unwrap_or("Elem"),
            WidgetCanvasTarget::Vitals => ["CPU", "RAM", "Power", "Sleep", "Shutdown", "Card"]
                .get(idx)
                .copied()
                .unwrap_or("Elem"),
            WidgetCanvasTarget::Music => ["Cover", "Title", "Artist", "Controls", "Prog/EQ", "Card"]
                .get(idx)
                .copied()
                .unwrap_or("Elem"),
            WidgetCanvasTarget::ControlCenter => ["Tiles", "Bright", "Volume", "Scroll", "Divider", "Card"]
                .get(idx)
                .copied()
                .unwrap_or("Elem"),
            WidgetCanvasTarget::Apps => ["Tiles", "Labels", "Glow Dots", "Add '+'", "Card"]
                .get(idx)
                .copied()
                .unwrap_or("Elem"),
            WidgetCanvasTarget::Ext(id) => {
                let labels: [&str; 6] = match id {
                    ExtWidgetId::Weather => ["City/Hdr", "Temp", "Details", "Icon/Pills", "Divider", "Card"],
                    ExtWidgetId::SearchBar => ["Engine", "Query", "Hint", "Action", "Focus", "Card"],
                    ExtWidgetId::Greeting => ["Greeting", "Quote", "Author", "Icon/Btns", "Divider", "Card"],
                    ExtWidgetId::Network => ["Header", "Speed", "Stats", "Sparkline", "Divider", "Card"],
                    ExtWidgetId::Gpu => ["Header", "Load", "Stats", "Bars", "Divider", "Card"],
                    ExtWidgetId::AudioSwitcher => ["Header", "Volume", "Devices", "Controls", "Meter", "Card"],
                    ExtWidgetId::Notes => ["Header", "Tasks", "Checks", "Buttons", "Divider", "Card"],
                    ExtWidgetId::Calendar => ["Month", "Weekdays", "Days", "Today/Btn", "Agenda", "Card"],
                    ExtWidgetId::Pomodoro => ["Header", "Timer", "Streak", "Ring/Btns", "Badge", "Card"],
                    ExtWidgetId::WorldClock => ["Header", "Cities", "Times", "Buttons", "Dials", "Card"],
                    ExtWidgetId::Clipboard => ["Header", "Snippets", "Length", "Rows/Btn", "Divider", "Card"],
                    ExtWidgetId::Drives => ["Header", "Percent", "Space", "Rings/Bar", "Divider", "Card"],
                    ExtWidgetId::Processes => ["Header", "App Name", "Memory", "Kill/Bars", "Divider", "Card"],
                    ExtWidgetId::RecycleBin => ["Header", "Items", "Size", "Ring/Icon", "Buttons", "Card"],
                    ExtWidgetId::YearMatrix => ["Header", "365 Grid", "Percent", "Today Dot", "Divider", "Card"],
                    ExtWidgetId::LunarDial => ["Header", "Moon Grid", "Phase", "Dot", "Divider", "Card"],
                    ExtWidgetId::PowerDevices => ["Header", "Battery", "Device", "Rings", "Divider", "Card"],
                };
                labels.get(idx).copied().unwrap_or("Elem")
            }
        }
    }

    pub fn canvas_title(self) -> String {
        match self {
            WidgetCanvasTarget::DateTime => "Clock Canvas Editor".to_string(),
            WidgetCanvasTarget::Vitals => "Vitals Canvas Editor".to_string(),
            WidgetCanvasTarget::Music => "Music Canvas Editor".to_string(),
            WidgetCanvasTarget::ControlCenter => "Control Center Canvas Editor".to_string(),
            WidgetCanvasTarget::Apps => "Apps Dock Canvas Editor".to_string(),
            WidgetCanvasTarget::Ext(id) => format!("{} Canvas Editor", id.short_title()),
        }
    }
}

pub const DOCK_SPACER_PATH: &str = "__autumn_spacer__";

#[derive(Clone, PartialEq, Eq)]
pub struct AppShortcut {
    pub name: String,
    pub path: String,
    pub offset_x: i32,
    pub offset_y: i32,
}

pub fn is_dock_spacer_pin(pin: &AppShortcut) -> bool {
    pin.path.eq_ignore_ascii_case(DOCK_SPACER_PATH)
}

pub fn make_dock_spacer_pin() -> AppShortcut {
    AppShortcut {
        name: "Spacer".to_string(),
        path: DOCK_SPACER_PATH.to_string(),
        offset_x: 0,
        offset_y: 0,
    }
}

pub fn default_apps() -> Vec<AppShortcut> {
    Vec::new()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PerformanceMode {
    Smooth,
    Balanced,
    Eco,
}

impl Default for PerformanceMode {
    fn default() -> Self {
        Self::Balanced
    }
}

impl PerformanceMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Smooth => "smooth",
            Self::Balanced => "balanced",
            Self::Eco => "eco",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "smooth" | "high" | "performance" => Self::Smooth,
            "eco" | "low" | "battery" => Self::Eco,
            _ => Self::Balanced,
        }
    }

    #[allow(dead_code)]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Smooth => "Smooth",
            Self::Balanced => "Balanced (Auto-Eco)",
            Self::Eco => "Eco (Low CPU)",
        }
    }

    #[allow(dead_code)]
    pub fn description(&self) -> &'static str {
        match self {
            Self::Smooth => "Always full FPS across widgets & docks",
            Self::Balanced => "Auto-Eco (≤20 FPS) on Battery or background apps",
            Self::Eco => "Low-CPU cap (≤18 FPS) for max battery life",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WallpaperFpsCap {
    Fps60,
    Fps30,
}

impl Default for WallpaperFpsCap {
    fn default() -> Self {
        Self::Fps60
    }
}

impl WallpaperFpsCap {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Fps60 => "60",
            Self::Fps30 => "30",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "30" | "fps30" | "30fps" => Self::Fps30,
            _ => Self::Fps60,
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Fps60 => "60 FPS",
            Self::Fps30 => "30 FPS",
        }
    }
}

/// Interactive multi-pass Direct3D 11 GPU physics & optics Live Wallpaper themes.
/// `None` uses the standard video/static-image file selected in `wallpaper_path`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LiveWallpaperTheme {
    None,
    // Curated Living Art & Anime 2.5D Interactive Scenes (Original 6)
    AutumnShrinePond,
    AnimeMoonlitSilhouette,
    MidnightRainyAlley,
    EclipseQuietSea,
    AnimeSakuraMoon,
    MidnightOceanSwell,
    // Procedural Tactile GPU Physics Lab (Original 6)
    KintsugiSumi,
    BasaltSandCymatics,
    FerrofluidMonolith,
    FlutedCrystalLight,
    LivingTidepool,
    ObservatoryRainGlass,
    // Batch 2 — Screenshot Trio + Depth-Interactive Cross-Style Worlds (27 New)
    PaperTheaterLighthouse,
    InteractivePeriodicTable,
    VelvetFluidInk,
    OrigamiFacetMesh,
    TopographicElevation,
    ChiseledBasRelief,
    KyotoLanternShadowbox,
    AbyssalJellyfishRays,
    CosmicNebulaStarfield,
    BokehCityOverlook,
    ConstellationStarAtlas,
    SkeletonHorologyCalibre,
    SunsetSeaTrain,
    StorybookTreehouse,
    PixelNeonAlley,
    ForgedCarbonTitanium,
    NoirRooftopSearchlight,
    CathedralRoseWindow,
    FloatingSkyIslands,
    MatteClayLavaLamp,
    CampfireWoodsMist,
    MidnightKonbiniWindow,
    SubmarinePortholeTrench,
    CyberHelmetVisor,
    InteractiveSolarOrrery,
    IsometricCozyDesk,
    LiveNightEarthGlobe,
    // AutumnDeck Plus (9P7BFXT1J093) — 14 Illustrated 2.5D Living Art Worlds (Ghibli, Anime Girls & Boys, Nature, Fantasy)
    GhibliWindmillCoast,
    GhibliSkyCastleGarden,
    AnimeGirlSakuraWindow,
    AnimeGirlLofiRainRoom,
    AnimeGirlStarlitRooftop,
    AnimeGirlShrineLanterns,
    AnimeBoyCrimsonRonin,
    AnimeBoyAlpineTraveler,
    AnimeBoyShibuyaRain,
    NatureEmeraldWaterfall,
    NatureAuroraFjord,
    NatureAutumnAlpineLake,
    FantasyStarlightLibrary,
    CraftPaperHarbor,
    // AutumnDeck Plus (9P7BFXT1J093) — Flagship Interactive 3D Worlds & Living Photo FX Studio
    ObservableUniverse3D,
    MarsExplorer3D,
    LunarAtlas3D,
    GargantuaBlackHole3D,
    DeepSkyMilkyWay3D,
    LivingPhotoFxStudio,
    CyberpunkRainPenthouse3D,
    DeepOceanCoralReef3D,
    ChronoAstrolabeVault3D,
    // Free Spatial Photo Engine — turns any user 4K photo into a 3D depth-layered living desktop
    SpatialPhotoStudio,
}

/// Filter pills inside the Studio Wallpaper Library so users can browse 58 live worlds effortlessly.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WallpaperGalleryFilter {
    #[default]
    All,
    Plus,
    Anime,
    Ghibli,
    Nature,
    ThreeD,
}

impl WallpaperGalleryFilter {
    #[cfg_attr(not(feature = "store-plus"), allow(dead_code))]
    pub const ALL: [WallpaperGalleryFilter; 6] = [
        Self::All,
        Self::Plus,
        Self::Anime,
        Self::Ghibli,
        Self::Nature,
        Self::ThreeD,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Plus => "✦ Plus",
            Self::Anime => "Anime",
            Self::Ghibli => "Cozy",
            Self::Nature => "Nature",
            Self::ThreeD => "3D & FX",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WallpaperWeightTier {
    Light,
    Balanced,
    Heavy3D,
}

impl WallpaperWeightTier {
    pub fn card_badge(self) -> &'static str {
        match self {
            Self::Light => "LIGHT",
            Self::Balanced => "BALANCED",
            Self::Heavy3D => "3D HEAVY",
        }
    }

    pub fn banner_label(self) -> &'static str {
        match self {
            Self::Light => "LIGHT GPU",
            Self::Balanced => "BALANCED GPU",
            Self::Heavy3D => "3D HEAVY GPU",
        }
    }

    pub fn hardware_tip(self) -> &'static str {
        match self {
            Self::Light => "Light GPU • Smooth on all laptops & integrated graphics",
            Self::Balanced => "Balanced GPU • Smooth on modern laptops (Iris Xe / Radeon / dGPU)",
            Self::Heavy3D => "3D Heavy • Best on dedicated GPU, or 30 FPS + Pause on Maximized",
        }
    }

    pub fn search_keywords(self) -> &'static str {
        match self {
            Self::Light => "light laptop integrated igpu eco fast",
            Self::Balanced => "balanced medium laptop",
            Self::Heavy3D => "heavy 3d gpu demanding dgpu",
        }
    }
}

impl Default for LiveWallpaperTheme {
    fn default() -> Self {
        Self::None
    }
}

impl LiveWallpaperTheme {
    pub const ALL_THEMES: [LiveWallpaperTheme; 63] = [
        // Featured Free interactive depth worlds (29) — Spatial Photo 3D #1 & Observable Universe 3D #2!
        Self::SpatialPhotoStudio,
        Self::ObservableUniverse3D,
        Self::PaperTheaterLighthouse,
        Self::InteractivePeriodicTable,
        Self::VelvetFluidInk,
        Self::MidnightKonbiniWindow,
        Self::InteractiveSolarOrrery,
        Self::LiveNightEarthGlobe,
        Self::SkeletonHorologyCalibre,
        Self::CathedralRoseWindow,
        Self::OrigamiFacetMesh,
        Self::TopographicElevation,
        Self::ChiseledBasRelief,
        Self::KyotoLanternShadowbox,
        Self::AbyssalJellyfishRays,
        Self::CosmicNebulaStarfield,
        Self::BokehCityOverlook,
        Self::ConstellationStarAtlas,
        Self::SunsetSeaTrain,
        Self::StorybookTreehouse,
        Self::PixelNeonAlley,
        Self::ForgedCarbonTitanium,
        Self::NoirRooftopSearchlight,
        Self::FloatingSkyIslands,
        Self::MatteClayLavaLamp,
        Self::CampfireWoodsMist,
        Self::SubmarinePortholeTrench,
        Self::CyberHelmetVisor,
        Self::IsometricCozyDesk,
        // Classic Living Art & Optical Physics collection (12)
        Self::AutumnShrinePond,
        Self::AnimeMoonlitSilhouette,
        Self::MidnightRainyAlley,
        Self::EclipseQuietSea,
        Self::AnimeSakuraMoon,
        Self::MidnightOceanSwell,
        Self::KintsugiSumi,
        Self::BasaltSandCymatics,
        Self::FerrofluidMonolith,
        Self::FlutedCrystalLight,
        Self::LivingTidepool,
        Self::ObservatoryRainGlass,
        // AutumnDeck Plus (9P7BFXT1J093) — 14 Illustrated 2.5D Living Art Worlds (Ghibli, Anime Girls/Boys, Nature, Fantasy)
        Self::AnimeGirlLofiRainRoom,
        Self::GhibliSkyCastleGarden,
        Self::AnimeBoyCrimsonRonin,
        Self::AnimeGirlSakuraWindow,
        Self::NatureAuroraFjord,
        Self::AnimeBoyShibuyaRain,
        Self::GhibliWindmillCoast,
        Self::AnimeGirlStarlitRooftop,
        Self::NatureEmeraldWaterfall,
        Self::AnimeGirlShrineLanterns,
        Self::AnimeBoyAlpineTraveler,
        Self::NatureAutumnAlpineLake,
        Self::FantasyStarlightLibrary,
        Self::CraftPaperHarbor,
        // AutumnDeck Plus (9P7BFXT1J093) — Flagship Interactive 3D Worlds + Living Photo FX Studio
        Self::CyberpunkRainPenthouse3D,
        Self::DeepOceanCoralReef3D,
        Self::ChronoAstrolabeVault3D,
        Self::LivingPhotoFxStudio,
        Self::GargantuaBlackHole3D,
        Self::DeepSkyMilkyWay3D,
        Self::MarsExplorer3D,
        Self::LunarAtlas3D,
    ];

    pub fn is_shader(self) -> bool {
        self != Self::None
    }

    /// Returns `(is_plus_atlas, slot_index)` for pre-baked instant gallery thumbnail sheets:
    /// - Free atlas (`assets/wp_thumbs_free.jpg`): `8 × 5` grid of `256 × 160` tiles (`40` Free themes).
    /// - Plus atlas (`Plus/wp_thumbs_plus.jpg`): `5 × 4` grid of `256 × 160` tiles (`19` Plus themes).
    pub fn thumb_atlas_slot(self) -> Option<(bool, usize)> {
        if !self.is_shader()
            || matches!(
                self,
                Self::SpatialPhotoStudio
                    | Self::CyberpunkRainPenthouse3D
                    | Self::DeepOceanCoralReef3D
                    | Self::ChronoAstrolabeVault3D
            )
        {
            return None;
        }
        // Preserve exact sprite-sheet slot mapping in `assets/wp_thumbs_free.jpg` regardless of
        // featured gallery display order (`SpatialPhotoStudio` #1, `ObservableUniverse3D` #2).
        if self == Self::PaperTheaterLighthouse {
            return Some((false, 0));
        }
        if self == Self::ObservableUniverse3D {
            return Some((false, 1));
        }
        let want_plus = self.is_plus_only();
        let mut idx = 0usize;
        for &th in Self::ALL_THEMES.iter() {
            if matches!(
                th,
                Self::SpatialPhotoStudio
                    | Self::CyberpunkRainPenthouse3D
                    | Self::DeepOceanCoralReef3D
                    | Self::ChronoAstrolabeVault3D
            ) {
                continue;
            }
            if th.is_plus_only() == want_plus {
                if th == self {
                    return Some((want_plus, idx));
                }
                idx += 1;
            }
        }
        None
    }

    pub fn is_plus_only(self) -> bool {
        matches!(
            self,
            Self::GhibliWindmillCoast
                | Self::GhibliSkyCastleGarden
                | Self::AnimeGirlSakuraWindow
                | Self::AnimeGirlLofiRainRoom
                | Self::AnimeGirlStarlitRooftop
                | Self::AnimeGirlShrineLanterns
                | Self::AnimeBoyCrimsonRonin
                | Self::AnimeBoyAlpineTraveler
                | Self::AnimeBoyShibuyaRain
                | Self::NatureEmeraldWaterfall
                | Self::NatureAuroraFjord
                | Self::NatureAutumnAlpineLake
                | Self::FantasyStarlightLibrary
                | Self::CraftPaperHarbor
                | Self::MarsExplorer3D
                | Self::LunarAtlas3D
                | Self::GargantuaBlackHole3D
                | Self::DeepSkyMilkyWay3D
                | Self::LivingPhotoFxStudio
                | Self::CyberpunkRainPenthouse3D
                | Self::DeepOceanCoralReef3D
                | Self::ChronoAstrolabeVault3D
        )
    }

    /// Returns the `<exe_dir>\Plus\Scenes\<stem>.jpg` & `_mask.png` stem for illustrated Plus Living Art worlds.
    pub fn plus_scene_id(self) -> Option<&'static str> {
        match self {
            Self::GhibliWindmillCoast => Some("ghibli_windmill_coast"),
            Self::GhibliSkyCastleGarden => Some("ghibli_sky_garden"),
            Self::AnimeGirlSakuraWindow => Some("anime_girl_classroom"),
            Self::AnimeGirlLofiRainRoom => Some("anime_girl_lofi_room"),
            Self::AnimeGirlStarlitRooftop => Some("anime_girl_rooftop"),
            Self::AnimeGirlShrineLanterns => Some("anime_girl_shrine"),
            Self::AnimeBoyCrimsonRonin => Some("anime_boy_ronin"),
            Self::AnimeBoyAlpineTraveler => Some("anime_boy_alpine"),
            Self::AnimeBoyShibuyaRain => Some("anime_boy_tokyo_rain"),
            Self::NatureEmeraldWaterfall => Some("nature_waterfall"),
            Self::NatureAuroraFjord => Some("nature_aurora_fjord"),
            Self::NatureAutumnAlpineLake => Some("nature_autumn_lake"),
            Self::FantasyStarlightLibrary => Some("fantasy_starlight_library"),
            Self::CraftPaperHarbor => Some("craft_paper_harbor"),
            _ => None,
        }
    }

    pub fn matches_filter(self, filter: WallpaperGalleryFilter) -> bool {
        match filter {
            WallpaperGalleryFilter::All => true,
            WallpaperGalleryFilter::Plus => self.is_plus_only(),
            WallpaperGalleryFilter::Anime => matches!(
                self,
                Self::AnimeGirlSakuraWindow
                    | Self::AnimeGirlLofiRainRoom
                    | Self::AnimeGirlStarlitRooftop
                    | Self::AnimeGirlShrineLanterns
                    | Self::AnimeBoyCrimsonRonin
                    | Self::AnimeBoyAlpineTraveler
                    | Self::AnimeBoyShibuyaRain
                    | Self::AnimeMoonlitSilhouette
                    | Self::AnimeSakuraMoon
                    | Self::MidnightKonbiniWindow
                    | Self::SunsetSeaTrain
                    | Self::MidnightRainyAlley
                    | Self::PixelNeonAlley
            ),
            WallpaperGalleryFilter::Ghibli => matches!(
                self,
                Self::GhibliWindmillCoast
                    | Self::GhibliSkyCastleGarden
                    | Self::FantasyStarlightLibrary
                    | Self::CraftPaperHarbor
                    | Self::FloatingSkyIslands
                    | Self::StorybookTreehouse
                    | Self::AutumnShrinePond
                    | Self::KyotoLanternShadowbox
                    | Self::SunsetSeaTrain
                    | Self::IsometricCozyDesk
            ),
            WallpaperGalleryFilter::Nature => matches!(
                self,
                Self::DeepOceanCoralReef3D
                    | Self::NatureEmeraldWaterfall
                    | Self::NatureAuroraFjord
                    | Self::NatureAutumnAlpineLake
                    | Self::AutumnShrinePond
                    | Self::CampfireWoodsMist
                    | Self::MidnightOceanSwell
                    | Self::EclipseQuietSea
                    | Self::PaperTheaterLighthouse
                    | Self::LivingTidepool
                    | Self::AbyssalJellyfishRays
                    | Self::SubmarinePortholeTrench
                    | Self::ObservatoryRainGlass
            ),
            WallpaperGalleryFilter::ThreeD => matches!(
                self,
                Self::SpatialPhotoStudio
                    | Self::ObservableUniverse3D
                    | Self::CyberpunkRainPenthouse3D
                    | Self::DeepOceanCoralReef3D
                    | Self::ChronoAstrolabeVault3D
                    | Self::LivingPhotoFxStudio
                    | Self::GargantuaBlackHole3D
                    | Self::DeepSkyMilkyWay3D
                    | Self::MarsExplorer3D
                    | Self::LunarAtlas3D
                    | Self::LiveNightEarthGlobe
                    | Self::InteractiveSolarOrrery
                    | Self::ConstellationStarAtlas
                    | Self::CosmicNebulaStarfield
                    | Self::InteractivePeriodicTable
                    | Self::VelvetFluidInk
                    | Self::OrigamiFacetMesh
                    | Self::TopographicElevation
                    | Self::ChiseledBasRelief
                    | Self::SkeletonHorologyCalibre
                    | Self::ForgedCarbonTitanium
                    | Self::NoirRooftopSearchlight
                    | Self::CathedralRoseWindow
                    | Self::MatteClayLavaLamp
                    | Self::CyberHelmetVisor
                    | Self::BokehCityOverlook
                    | Self::KintsugiSumi
                    | Self::BasaltSandCymatics
                    | Self::FerrofluidMonolith
                    | Self::FlutedCrystalLight
            ),
        }
    }

    pub fn uses_custom_photo_backdrop(self) -> bool {
        matches!(
            self,
            Self::ObservatoryRainGlass | Self::LivingPhotoFxStudio | Self::SpatialPhotoStudio
        )
    }

    /// Classifies each live wallpaper's real GPU shader weight so laptop & iGPU users can spot
    /// lightweight themes vs. raymarched / multi-pass 3D themes at a glance in Wallpaper Studio.
    pub fn weight_tier(self) -> WallpaperWeightTier {
        match self {
            Self::None
            | Self::SpatialPhotoStudio
            | Self::LivingPhotoFxStudio
            | Self::GhibliWindmillCoast
            | Self::GhibliSkyCastleGarden
            | Self::AnimeGirlSakuraWindow
            | Self::AnimeGirlLofiRainRoom
            | Self::AnimeGirlStarlitRooftop
            | Self::AnimeGirlShrineLanterns
            | Self::AnimeBoyCrimsonRonin
            | Self::AnimeBoyAlpineTraveler
            | Self::AnimeBoyShibuyaRain
            | Self::NatureEmeraldWaterfall
            | Self::NatureAuroraFjord
            | Self::NatureAutumnAlpineLake
            | Self::FantasyStarlightLibrary
            | Self::CraftPaperHarbor
            | Self::PaperTheaterLighthouse
            | Self::AnimeMoonlitSilhouette
            | Self::AutumnShrinePond
            | Self::MidnightRainyAlley
            | Self::MidnightKonbiniWindow
            | Self::AnimeSakuraMoon
            | Self::SunsetSeaTrain
            | Self::PixelNeonAlley
            | Self::ObservatoryRainGlass
            | Self::KyotoLanternShadowbox
            | Self::FloatingSkyIslands
            | Self::StorybookTreehouse
            | Self::IsometricCozyDesk
            | Self::FlutedCrystalLight
            | Self::ChiseledBasRelief
            | Self::CathedralRoseWindow
            | Self::OrigamiFacetMesh => WallpaperWeightTier::Light,

            Self::ObservableUniverse3D
            | Self::GargantuaBlackHole3D
            | Self::ChronoAstrolabeVault3D
            | Self::LiveNightEarthGlobe
            | Self::MarsExplorer3D
            | Self::LunarAtlas3D
            | Self::InteractiveSolarOrrery
            | Self::CosmicNebulaStarfield
            | Self::MatteClayLavaLamp
            | Self::VelvetFluidInk
            | Self::LivingTidepool
            | Self::FerrofluidMonolith => WallpaperWeightTier::Heavy3D,

            Self::InteractivePeriodicTable
            | Self::ConstellationStarAtlas
            | Self::SkeletonHorologyCalibre
            | Self::TopographicElevation
            | Self::AbyssalJellyfishRays
            | Self::BokehCityOverlook
            | Self::ForgedCarbonTitanium
            | Self::NoirRooftopSearchlight
            | Self::CampfireWoodsMist
            | Self::SubmarinePortholeTrench
            | Self::CyberHelmetVisor
            | Self::EclipseQuietSea
            | Self::MidnightOceanSwell
            | Self::BasaltSandCymatics
            | Self::KintsugiSumi
            | Self::DeepSkyMilkyWay3D
            | Self::CyberpunkRainPenthouse3D
            | Self::DeepOceanCoralReef3D => WallpaperWeightTier::Balanced,
        }
    }

    pub fn is_living_art(self) -> bool {
        self.plus_scene_id().is_some()
            || matches!(
                self,
                Self::AutumnShrinePond
                    | Self::AnimeMoonlitSilhouette
                    | Self::MidnightRainyAlley
                    | Self::EclipseQuietSea
                    | Self::AnimeSakuraMoon
                    | Self::MidnightOceanSwell
                    | Self::PaperTheaterLighthouse
                    | Self::KyotoLanternShadowbox
                    | Self::SunsetSeaTrain
                    | Self::StorybookTreehouse
                    | Self::PixelNeonAlley
                    | Self::NoirRooftopSearchlight
                    | Self::FloatingSkyIslands
                    | Self::CampfireWoodsMist
                    | Self::MidnightKonbiniWindow
                    | Self::SubmarinePortholeTrench
                    | Self::IsometricCozyDesk
            )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::AutumnShrinePond => "autumn_shrine_pond",
            Self::AnimeMoonlitSilhouette => "anime_moonlit_silhouette",
            Self::MidnightRainyAlley => "midnight_rainy_alley",
            Self::EclipseQuietSea => "eclipse_quiet_sea",
            Self::AnimeSakuraMoon => "anime_sakura_moon",
            Self::MidnightOceanSwell => "midnight_ocean_swell",
            Self::KintsugiSumi => "kintsugi_sumi",
            Self::BasaltSandCymatics => "basalt_sand_cymatics",
            Self::FerrofluidMonolith => "ferrofluid_monolith",
            Self::FlutedCrystalLight => "fluted_crystal_light",
            Self::LivingTidepool => "living_tidepool",
            Self::ObservatoryRainGlass => "observatory_rain_glass",
            Self::PaperTheaterLighthouse => "paper_theater_lighthouse",
            Self::InteractivePeriodicTable => "interactive_periodic_table",
            Self::VelvetFluidInk => "velvet_fluid_ink",
            Self::OrigamiFacetMesh => "origami_facet_mesh",
            Self::TopographicElevation => "topographic_elevation",
            Self::ChiseledBasRelief => "chiseled_bas_relief",
            Self::KyotoLanternShadowbox => "kyoto_lantern_shadowbox",
            Self::AbyssalJellyfishRays => "abyssal_jellyfish_rays",
            Self::CosmicNebulaStarfield => "cosmic_nebula_starfield",
            Self::BokehCityOverlook => "bokeh_city_overlook",
            Self::ConstellationStarAtlas => "constellation_star_atlas",
            Self::SkeletonHorologyCalibre => "skeleton_horology_calibre",
            Self::SunsetSeaTrain => "sunset_sea_train",
            Self::StorybookTreehouse => "storybook_treehouse",
            Self::PixelNeonAlley => "pixel_neon_alley",
            Self::ForgedCarbonTitanium => "forged_carbon_titanium",
            Self::NoirRooftopSearchlight => "noir_rooftop_searchlight",
            Self::CathedralRoseWindow => "cathedral_rose_window",
            Self::FloatingSkyIslands => "floating_sky_islands",
            Self::MatteClayLavaLamp => "matte_clay_lava_lamp",
            Self::CampfireWoodsMist => "campfire_woods_mist",
            Self::MidnightKonbiniWindow => "midnight_konbini_window",
            Self::SubmarinePortholeTrench => "submarine_porthole_trench",
            Self::CyberHelmetVisor => "cyber_helmet_visor",
            Self::InteractiveSolarOrrery => "interactive_solar_orrery",
            Self::IsometricCozyDesk => "isometric_cozy_desk",
            Self::LiveNightEarthGlobe => "live_night_earth_globe",
            Self::GhibliWindmillCoast => "ghibli_windmill_coast",
            Self::GhibliSkyCastleGarden => "ghibli_sky_garden",
            Self::AnimeGirlSakuraWindow => "anime_girl_classroom",
            Self::AnimeGirlLofiRainRoom => "anime_girl_lofi_room",
            Self::AnimeGirlStarlitRooftop => "anime_girl_rooftop",
            Self::AnimeGirlShrineLanterns => "anime_girl_shrine",
            Self::AnimeBoyCrimsonRonin => "anime_boy_ronin",
            Self::AnimeBoyAlpineTraveler => "anime_boy_alpine",
            Self::AnimeBoyShibuyaRain => "anime_boy_tokyo_rain",
            Self::NatureEmeraldWaterfall => "nature_waterfall",
            Self::NatureAuroraFjord => "nature_aurora_fjord",
            Self::NatureAutumnAlpineLake => "nature_autumn_lake",
            Self::FantasyStarlightLibrary => "fantasy_starlight_library",
            Self::CraftPaperHarbor => "craft_paper_harbor",
            Self::ObservableUniverse3D => "observable_universe_3d",
            Self::MarsExplorer3D => "mars_explorer_3d",
            Self::LunarAtlas3D => "lunar_atlas_3d",
            Self::GargantuaBlackHole3D => "gargantua_black_hole_3d",
            Self::DeepSkyMilkyWay3D => "deep_sky_milky_way_3d",
            Self::LivingPhotoFxStudio => "living_photo_fx_studio",
            Self::CyberpunkRainPenthouse3D => "cyberpunk_rain_penthouse_3d",
            Self::DeepOceanCoralReef3D => "deep_ocean_coral_reef_3d",
            Self::ChronoAstrolabeVault3D => "chrono_astrolabe_vault_3d",
            Self::SpatialPhotoStudio => "spatial_photo_studio",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "autumn_shrine_pond" | "autumn_shrine" | "shrine" => Self::AutumnShrinePond,
            "anime_moonlit_silhouette" | "anime_silhouette" | "luminous_anime" => {
                Self::AnimeMoonlitSilhouette
            }
            "midnight_rainy_alley" | "midnight_alley" | "rainy_alley" => Self::MidnightRainyAlley,
            "eclipse_quiet_sea" | "eclipse_sea" | "eclipse" => Self::EclipseQuietSea,
            "anime_sakura_moon" | "sakura_moon" | "crimson_moon" => Self::AnimeSakuraMoon,
            "midnight_ocean_swell" | "midnight_ocean" | "ocean_swell" => Self::MidnightOceanSwell,
            "kintsugi_sumi" | "kintsugi" | "sumi" => Self::KintsugiSumi,
            "basalt_sand_cymatics" | "basalt_sand" | "sand" | "cymatics" => Self::BasaltSandCymatics,
            "ferrofluid_monolith" | "ferrofluid" | "mercury" => Self::FerrofluidMonolith,
            "fluted_crystal_light" | "fluted_crystal" | "crystal" => Self::FlutedCrystalLight,
            "living_tidepool" | "tidepool" | "coral" => Self::LivingTidepool,
            "observatory_rain_glass" | "rain_glass" | "observatory" => Self::ObservatoryRainGlass,
            "paper_theater_lighthouse"
            | "paper_lighthouse"
            | "lighthouse"
            | "aurora_cliffside_beacon"
            | "cliffside_beacon" => Self::PaperTheaterLighthouse,
            "interactive_periodic_table" | "periodic_table" | "periodic" => Self::InteractivePeriodicTable,
            "velvet_fluid_ink" | "fluid_ink" | "fluids" => Self::VelvetFluidInk,
            "origami_facet_mesh" | "origami" | "origami_facets" => Self::OrigamiFacetMesh,
            "topographic_elevation" | "topographic" | "topo" => Self::TopographicElevation,
            "chiseled_bas_relief" | "bas_relief" | "carved_metal" => Self::ChiseledBasRelief,
            "kyoto_lantern_shadowbox" | "kyoto_shadowbox" | "shadowbox" => Self::KyotoLanternShadowbox,
            "abyssal_jellyfish_rays" | "jellyfish" | "abyssal_jellyfish" => Self::AbyssalJellyfishRays,
            "cosmic_nebula_starfield" | "cosmic_nebula" | "nebula" => Self::CosmicNebulaStarfield,
            "bokeh_city_overlook" | "bokeh_city" | "bokeh" => Self::BokehCityOverlook,
            "constellation_star_atlas" | "constellation" | "star_atlas" => Self::ConstellationStarAtlas,
            "skeleton_horology_calibre" | "skeleton_movement" | "horology_calibre" => Self::SkeletonHorologyCalibre,
            "sunset_sea_train" | "sea_train" => Self::SunsetSeaTrain,
            "storybook_treehouse" | "treehouse" => Self::StorybookTreehouse,
            "pixel_neon_alley" | "pixel_alley" | "noodle_alley" => Self::PixelNeonAlley,
            "forged_carbon_titanium" | "forged_carbon" | "carbon_titanium" => Self::ForgedCarbonTitanium,
            "noir_rooftop_searchlight" | "noir_rooftop" | "gotham_noir" => Self::NoirRooftopSearchlight,
            "cathedral_rose_window" | "rose_window" | "stained_glass" => Self::CathedralRoseWindow,
            "floating_sky_islands" | "sky_islands" => Self::FloatingSkyIslands,
            "matte_clay_lava_lamp" | "clay_lava" | "lava_lamp" => Self::MatteClayLavaLamp,
            "campfire_woods_mist" | "campfire_woods" => Self::CampfireWoodsMist,
            "midnight_konbini_window" | "midnight_konbini" | "konbini" => Self::MidnightKonbiniWindow,
            "submarine_porthole_trench" | "submarine_porthole" | "porthole" => Self::SubmarinePortholeTrench,
            "cyber_helmet_visor" | "cyber_visor" | "rain_visor" => Self::CyberHelmetVisor,
            "interactive_solar_orrery" | "solar_orrery" | "orrery" => Self::InteractiveSolarOrrery,
            "isometric_cozy_desk" | "isometric_desk" | "cozy_desk" => Self::IsometricCozyDesk,
            "live_night_earth_globe" | "night_earth" | "earth_globe" => Self::LiveNightEarthGlobe,
            "ghibli_windmill_coast" | "seaside_windmill" => Self::GhibliWindmillCoast,
            "ghibli_sky_garden" | "sky_garden" => Self::GhibliSkyCastleGarden,
            "anime_girl_classroom" | "sakura_classroom" => Self::AnimeGirlSakuraWindow,
            "anime_girl_lofi_room" | "lofi_room" => Self::AnimeGirlLofiRainRoom,
            "anime_girl_rooftop" | "starlit_rooftop" => Self::AnimeGirlStarlitRooftop,
            "anime_girl_shrine" | "shrine_lanterns" => Self::AnimeGirlShrineLanterns,
            "anime_boy_ronin" | "crimson_ronin" => Self::AnimeBoyCrimsonRonin,
            "anime_boy_alpine" | "alpine_traveler" => Self::AnimeBoyAlpineTraveler,
            "anime_boy_tokyo_rain" | "shibuya_rain" => Self::AnimeBoyShibuyaRain,
            "nature_waterfall" | "emerald_waterfall" => Self::NatureEmeraldWaterfall,
            "nature_aurora_fjord" | "aurora_fjord" => Self::NatureAuroraFjord,
            "nature_autumn_lake" | "autumn_lake" => Self::NatureAutumnAlpineLake,
            "fantasy_starlight_library" | "starlight_library" => Self::FantasyStarlightLibrary,
            "craft_paper_harbor"
            | "paper_harbor"
            | "craft_ukiyo_lighthouse"
            | "ukiyo_lighthouse" => Self::CraftPaperHarbor,
            "observable_universe_3d"
            | "observable_universe"
            | "cosmic_scale"
            | "universe_3d" => Self::ObservableUniverse3D,
            "mars_explorer_3d" | "mars_3d" | "mars" => Self::MarsExplorer3D,
            "lunar_atlas_3d" | "lunar_3d" | "moon_3d" => Self::LunarAtlas3D,
            "gargantua_black_hole_3d" | "black_hole_3d" | "black_hole" => Self::GargantuaBlackHole3D,
            "deep_sky_milky_way_3d" | "milky_way_3d" | "milky_way" => Self::DeepSkyMilkyWay3D,
            "living_photo_fx_studio" | "living_photo_fx" | "photo_fx" => Self::LivingPhotoFxStudio,
            "cyberpunk_rain_penthouse_3d" | "neon_penthouse_3d" | "penthouse_3d" => {
                Self::CyberpunkRainPenthouse3D
            }
            "deep_ocean_coral_reef_3d" | "coral_reef_3d" | "abyssal_coral_reef" => {
                Self::DeepOceanCoralReef3D
            }
            "chrono_astrolabe_vault_3d" | "celestial_astrolabe_3d" | "astrolabe_3d" => {
                Self::ChronoAstrolabeVault3D
            }
            "spatial_photo_studio" | "spatial_photo" | "spatial_3d" => Self::SpatialPhotoStudio,
            _ => Self::None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::None => "Local Media File",
            Self::AutumnShrinePond => "Autumn Shrine & Pond",
            Self::AnimeMoonlitSilhouette => "Luminous Anime",
            Self::MidnightRainyAlley => "Midnight Rainy Alley",
            Self::EclipseQuietSea => "Silence Beneath Eclipse",
            Self::AnimeSakuraMoon => "Crimson Moon & Sakura",
            Self::MidnightOceanSwell => "Midnight Ocean Swell",
            Self::KintsugiSumi => "Kintsugi & Sumi-e Washi",
            Self::BasaltSandCymatics => "Basalt Sand & Cymatics",
            Self::FerrofluidMonolith => "Ferrofluid Monolith",
            Self::FlutedCrystalLight => "Fluted Crystal Light",
            Self::LivingTidepool => "Living Tidepool",
            Self::ObservatoryRainGlass => "Observatory Rain Glass",
            Self::PaperTheaterLighthouse => "Aurora Cliffside Beacon",
            Self::InteractivePeriodicTable => "Quantum Periodic Lab",
            Self::VelvetFluidInk => "Velvet Fluid Ink",
            Self::OrigamiFacetMesh => "Origami 3D Facets",
            Self::TopographicElevation => "Topographic Relief Map",
            Self::ChiseledBasRelief => "Chiseled Bas-Relief",
            Self::KyotoLanternShadowbox => "Kyoto Lantern Shadowbox",
            Self::AbyssalJellyfishRays => "Abyssal Jellyfish & Rays",
            Self::CosmicNebulaStarfield => "Cosmic Nebula Starfield",
            Self::BokehCityOverlook => "Bokeh City Overlook",
            Self::ConstellationStarAtlas => "3D Stellarium Sky Dome",
            Self::SkeletonHorologyCalibre => "Skeleton Watch Calibre",
            Self::SunsetSeaTrain => "Sunset Sea Viaduct",
            Self::StorybookTreehouse => "Storybook Treehouse",
            Self::PixelNeonAlley => "16-Bit Noodle Alley",
            Self::ForgedCarbonTitanium => "Forged Carbon & Titanium",
            Self::NoirRooftopSearchlight => "Noir Rooftop Searchlight",
            Self::CathedralRoseWindow => "Cathedral Rose Window",
            Self::FloatingSkyIslands => "Floating Sky Islands",
            Self::MatteClayLavaLamp => "Matte Clay Lava Lamp",
            Self::CampfireWoodsMist => "Campfire Woods & Mist",
            Self::MidnightKonbiniWindow => "Midnight Konbini Window",
            Self::SubmarinePortholeTrench => "Submarine Porthole Trench",
            Self::CyberHelmetVisor => "Cyber Helmet Rain Visor",
            Self::InteractiveSolarOrrery => "3D Solar System",
            Self::IsometricCozyDesk => "Isometric Cozy Desk",
            Self::LiveNightEarthGlobe => "3D Geo-Earth Globe",
            Self::GhibliWindmillCoast => "Seaside Bakery Windmill",
            Self::GhibliSkyCastleGarden => "Floating Cloud Garden",
            Self::AnimeGirlSakuraWindow => "Golden Hour Classroom",
            Self::AnimeGirlLofiRainRoom => "Rainy Lo-Fi Study & Cat",
            Self::AnimeGirlStarlitRooftop => "Starlit Rooftop Comet",
            Self::AnimeGirlShrineLanterns => "Lantern Festival Maiden",
            Self::AnimeBoyCrimsonRonin => "Crimson Moon Samurai",
            Self::AnimeBoyAlpineTraveler => "Cloud-Sea Summit Boy",
            Self::AnimeBoyShibuyaRain => "Midnight Tokyo Rain Boy",
            Self::NatureEmeraldWaterfall => "Emerald Misty Waterfall",
            Self::NatureAuroraFjord => "Northern Lights Fjord",
            Self::NatureAutumnAlpineLake => "Golden Autumn Mirror Lake",
            Self::FantasyStarlightLibrary => "Enchanted Starlight Library",
            Self::CraftPaperHarbor => "Paper-Cut Harbor & Beacon",
            Self::ObservableUniverse3D => "Observable Universe 3D",
            Self::MarsExplorer3D => "3D Mars Explorer",
            Self::LunarAtlas3D => "3D Lunar Atlas",
            Self::GargantuaBlackHole3D => "3D Black Hole Singularity",
            Self::DeepSkyMilkyWay3D => "Deep-Sky Milky Way",
            Self::LivingPhotoFxStudio => "Living Photo FX Studio",
            Self::CyberpunkRainPenthouse3D => "Neon Penthouse 3D",
            Self::DeepOceanCoralReef3D => "Abyssal Coral Reef 3D",
            Self::ChronoAstrolabeVault3D => "Celestial Astrolabe 3D",
            Self::SpatialPhotoStudio => "Spatial Photo 3D",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::None => "Video (MP4/MKV/WEBM) or static image",
            Self::AutumnShrinePond => "Kyoto shrine, pond ripples & leaves",
            Self::AnimeMoonlitSilhouette => "Silver anime chiaroscuro & petals",
            Self::MidnightRainyAlley => "Rainy Kyoto alley & lantern puddles",
            Self::EclipseQuietSea => "Eclipsed moon, corona & mirror sea",
            Self::AnimeSakuraMoon => "Anime moonlit torii & falling sakura",
            Self::MidnightOceanSwell => "Moonlit ocean & bioluminescent wake",
            Self::KintsugiSumi => "Sumi ink & 24K gold on handmade washi",
            Self::BasaltSandCymatics => "Raked zen basalt sand & brass waves",
            Self::FerrofluidMonolith => "Magnetic liquid metal in studio light",
            Self::FlutedCrystalLight => "Prismatic fluted glass on carved stone",
            Self::LivingTidepool => "Coral tidepool with water ripples",
            Self::ObservatoryRainGlass => "Refracting raindrops & mist on glass",
            Self::PaperTheaterLighthouse => "Nordic sea cliff, lighthouse & aurora",
            Self::InteractivePeriodicTable => "Interactive table of all 118 elements",
            Self::VelvetFluidInk => "Swirling velvet ink & interactive smoke",
            Self::OrigamiFacetMesh => "3D tilting low-poly facets & fold waves",
            Self::TopographicElevation => "Contour terrain, spotlight & sonar clicks",
            Self::ChiseledBasRelief => "Sculpted bronze relief & grazing light",
            Self::KyotoLanternShadowbox => "Layered Kyoto shadowbox & swaying lanterns",
            Self::AbyssalJellyfishRays => "Glowing deep-sea jellyfish & sun shafts",
            Self::CosmicNebulaStarfield => "Layered 3D starfield & swirling nebula",
            Self::BokehCityOverlook => "Wipeable mist over layered city bokeh",
            Self::ConstellationStarAtlas => "24 real 3D constellations, pan & click",
            Self::SkeletonHorologyCalibre => "Live brass gears & sweeping balance wheel",
            Self::SunsetSeaTrain => "Stone sea viaduct, coastal train & waves",
            Self::StorybookTreehouse => "Forest canopies, balloons & fireflies",
            Self::PixelNeonAlley => "16-bit cyberpunk ramen alley & pixel rain",
            Self::ForgedCarbonTitanium => "Woven carbon fiber & brushed titanium",
            Self::NoirRooftopSearchlight => "Ink comic rooftops & cursor searchlight",
            Self::CathedralRoseWindow => "Leaded stained glass & shifting sunbeams",
            Self::FloatingSkyIslands => "Painterly anime sky islands & wind trails",
            Self::MatteClayLavaLamp => "3D matte clay blobs reacting to cursor",
            Self::CampfireWoodsMist => "Misty twilight pine woods & rising embers",
            Self::MidnightKonbiniWindow => "Wipeable fogged glass over rainy konbini",
            Self::SubmarinePortholeTrench => "Brass porthole, caustics & hull spotlight",
            Self::CyberHelmetVisor => "Curved sci-fi visor, HUD depth & rain",
            Self::InteractiveSolarOrrery => "3D planets & rings, click to inspect",
            Self::IsometricCozyDesk => "3D desk room, click lamp or turntable",
            Self::LiveNightEarthGlobe => "Live 3D Earth with day, night & cities",
            Self::GhibliWindmillCoast => "Painterly harbor bakery, sunset & clouds",
            Self::GhibliSkyCastleGarden => "Floating sky ruins, sakura & mist",
            Self::AnimeGirlSakuraWindow => "Anime girl at sunset window & sakura",
            Self::AnimeGirlLofiRainRoom => "Cozy lo-fi girl, sleeping cat & rain",
            Self::AnimeGirlStarlitRooftop => "Rooftop anime girl, Milky Way & comets",
            Self::AnimeGirlShrineLanterns => "Kimono lantern bridge, river & petals",
            Self::AnimeBoyCrimsonRonin => "Anime ronin under crimson moon & wind",
            Self::AnimeBoyAlpineTraveler => "Alpine cliff boy above sunrise clouds",
            Self::AnimeBoyShibuyaRain => "Umbrella anime boy, lanterns & rain",
            Self::NatureEmeraldWaterfall => "Turquoise forest waterfall & sunbeams",
            Self::NatureAuroraFjord => "Dancing aurora borealis, fjord & cabin",
            Self::NatureAutumnAlpineLake => "Fiery autumn alpine mirror lake & dock",
            Self::FantasyStarlightLibrary => "Floating candles, hearth & starry sky",
            Self::CraftPaperHarbor => "Cut-paper sailboat & glowing beacon",
            Self::ObservableUniverse3D => "Zoom from Earth to the edge of space",
            Self::MarsExplorer3D => "Explore Mars & 16 landmarks in 3D",
            Self::LunarAtlas3D => "Cratered lunar surface & earthshine",
            Self::GargantuaBlackHole3D => "Lensed black hole & glowing accretion disk",
            Self::DeepSkyMilkyWay3D => "Galactic dust lanes, nebulae & meteors",
            Self::LivingPhotoFxStudio => "Depth parallax & weather FX on photos",
            Self::CyberpunkRainPenthouse3D => "Rain-streaked skyline window & neon traffic",
            Self::DeepOceanCoralReef3D => "Volumetric god-rays, caustics & jellyfish",
            Self::ChronoAstrolabeVault3D => "3D raymarched brass armillary & star core",
            Self::SpatialPhotoStudio => "Any 4K photo → 3D depth, clock & motion",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::None => "MEDIA",
            Self::AutumnShrinePond => "KYOTO ART",
            Self::AnimeMoonlitSilhouette => "ANIME",
            Self::MidnightRainyAlley => "NOIR RAIN",
            Self::EclipseQuietSea => "ECLIPSE",
            Self::AnimeSakuraMoon => "ANIME 2D",
            Self::MidnightOceanSwell => "OCEAN 3D",
            Self::KintsugiSumi => "FLUID",
            Self::BasaltSandCymatics => "ZEN SAND",
            Self::FerrofluidMonolith => "MAGNETIC",
            Self::FlutedCrystalLight => "OPTICS",
            Self::LivingTidepool => "TIDEPOOL",
            Self::ObservatoryRainGlass => "GLASS",
            Self::PaperTheaterLighthouse => "DIORAMA",
            Self::InteractivePeriodicTable => "ELEMENTS",
            Self::VelvetFluidInk => "FLUID SIM",
            Self::OrigamiFacetMesh => "ORIGAMI",
            Self::TopographicElevation => "TOPO 3D",
            Self::ChiseledBasRelief => "RELIEF",
            Self::KyotoLanternShadowbox => "SHADOWBOX",
            Self::AbyssalJellyfishRays => "DEEP SEA",
            Self::CosmicNebulaStarfield => "SPACE 3D",
            Self::BokehCityOverlook => "BOKEH",
            Self::ConstellationStarAtlas => "SKY DOME",
            Self::SkeletonHorologyCalibre => "HOROLOGY",
            Self::SunsetSeaTrain => "ANIME",
            Self::StorybookTreehouse => "CARTOON",
            Self::PixelNeonAlley => "PIXEL ART",
            Self::ForgedCarbonTitanium => "CARBON",
            Self::NoirRooftopSearchlight => "NOIR",
            Self::CathedralRoseWindow => "STAINED",
            Self::FloatingSkyIslands => "SKY",
            Self::MatteClayLavaLamp => "CLAY 3D",
            Self::CampfireWoodsMist => "CINEMA",
            Self::MidnightKonbiniWindow => "LO-FI",
            Self::SubmarinePortholeTrench => "DEEP SEA",
            Self::CyberHelmetVisor => "SCI-FI",
            Self::InteractiveSolarOrrery => "SOLAR 3D",
            Self::IsometricCozyDesk => "ISO 3D",
            Self::LiveNightEarthGlobe => "EARTH 3D",
            Self::GhibliWindmillCoast => "✦ PAINTERLY",
            Self::GhibliSkyCastleGarden => "✦ PAINTERLY",
            Self::AnimeGirlSakuraWindow => "✦ ANIME",
            Self::AnimeGirlLofiRainRoom => "✦ LO-FI",
            Self::AnimeGirlStarlitRooftop => "✦ ANIME",
            Self::AnimeGirlShrineLanterns => "✦ ANIME",
            Self::AnimeBoyCrimsonRonin => "✦ ANIME",
            Self::AnimeBoyAlpineTraveler => "✦ ANIME",
            Self::AnimeBoyShibuyaRain => "✦ ANIME",
            Self::NatureEmeraldWaterfall => "✦ NATURE",
            Self::NatureAuroraFjord => "✦ NATURE",
            Self::NatureAutumnAlpineLake => "✦ NATURE",
            Self::FantasyStarlightLibrary => "✦ FANTASY",
            Self::CraftPaperHarbor => "✦ DIORAMA",
            Self::ObservableUniverse3D => "COSMOS",
            Self::MarsExplorer3D => "✦ PLUS 3D",
            Self::LunarAtlas3D => "✦ PLUS 3D",
            Self::GargantuaBlackHole3D => "✦ PLUS 3D",
            Self::DeepSkyMilkyWay3D => "✦ PLUS 3D",
            Self::LivingPhotoFxStudio => "✦ PHOTO FX",
            Self::CyberpunkRainPenthouse3D => "✦ PLUS 3D",
            Self::DeepOceanCoralReef3D => "✦ PLUS 3D",
            Self::ChronoAstrolabeVault3D => "✦ PLUS 3D",
            Self::SpatialPhotoStudio => "4K SPATIAL",
        }
    }

    pub fn variant_labels(self) -> (&'static str, &'static str) {
        match self {
            Self::None => ("Default", "Alt"),
            Self::AutumnShrinePond => ("Twilight Crimson", "Moonlit Indigo"),
            Self::AnimeMoonlitSilhouette => ("Silver Light", "Crimson Moon"),
            Self::MidnightRainyAlley => ("Amber Jazz Rain", "Cyan Noir"),
            Self::EclipseQuietSea => ("Golden Corona", "Crimson Eclipse"),
            Self::AnimeSakuraMoon => ("Crimson Moon", "Silver Moon"),
            Self::MidnightOceanSwell => ("Moonlit Indigo", "Abyssal Biolume"),
            Self::KintsugiSumi => ("Obsidian Washi", "Ivory Washi"),
            Self::BasaltSandCymatics => ("Obsidian Gold", "Kyoto Dune"),
            Self::FerrofluidMonolith => ("Studio Mercury", "Molten Bronze"),
            Self::FlutedCrystalLight => ("Dark Slate", "Travertine"),
            Self::LivingTidepool => ("Abyssal Cyan", "Terracotta"),
            Self::ObservatoryRainGlass => ("Twilight Mist", "Golden Dawn"),
            Self::PaperTheaterLighthouse => ("Emerald Aurora", "Amber Storm"),
            Self::InteractivePeriodicTable => ("Quantum Bento", "Cryo Sapphire"),
            Self::VelvetFluidInk => ("Velvet Plum & Gold", "Neon Cyan & Violet"),
            Self::OrigamiFacetMesh => ("Obsidian Gold", "Arctic Pearl"),
            Self::TopographicElevation => ("Amber Contours", "Emerald Radar"),
            Self::ChiseledBasRelief => ("Antique Bronze", "Brushed Silver"),
            Self::KyotoLanternShadowbox => ("Vermilion Dusk", "Indigo Mist"),
            Self::AbyssalJellyfishRays => ("Biolume Cyan", "Violet Trench"),
            Self::CosmicNebulaStarfield => ("Orion Gold & Violet", "Emerald Carina"),
            Self::BokehCityOverlook => ("Tokyo Amber", "Cyber Cyan"),
            Self::ConstellationStarAtlas => ("Stellarium Sky", "Astrolabe Gold"),
            Self::SkeletonHorologyCalibre => ("18K Rose Gold", "Rhodium Titanium"),
            Self::SunsetSeaTrain => ("Golden Hour", "Twilight Violet"),
            Self::StorybookTreehouse => ("Warm Twilight", "Moonlit Fireflies"),
            Self::PixelNeonAlley => ("Cyber Magenta", "Warm Ramen Gold"),
            Self::ForgedCarbonTitanium => ("Carbon & Gold", "Stealth Titanium"),
            Self::NoirRooftopSearchlight => ("Silver Noir", "Crimson Storm"),
            Self::CathedralRoseWindow => ("Ruby & Gold", "Sapphire & Teal"),
            Self::FloatingSkyIslands => ("Golden Clouds", "Twilight Lavender"),
            Self::MatteClayLavaLamp => ("Sunset Coral", "Mint & Violet"),
            Self::CampfireWoodsMist => ("Ember Blue Hour", "Emerald Fog"),
            Self::MidnightKonbiniWindow => ("Warm Lo-Fi", "Rainy Cyan"),
            Self::SubmarinePortholeTrench => ("Abyssal Teal", "Warm Sonar"),
            Self::CyberHelmetVisor => ("Amber Tactical", "Ice Cyan HUD"),
            Self::InteractiveSolarOrrery => ("NASA Deep Space", "Helios Gold"),
            Self::IsometricCozyDesk => ("Warm Lamp Night", "Soft Daylight"),
            Self::LiveNightEarthGlobe => ("Blue & Black Marble", "Polar Aurora"),
            Self::GhibliWindmillCoast => ("Golden Sunset", "Starlit Harbor"),
            Self::GhibliSkyCastleGarden => ("Morning Clouds", "Rose Twilight"),
            Self::AnimeGirlSakuraWindow => ("Golden Hour", "Twilight Blue"),
            Self::AnimeGirlLofiRainRoom => ("Amber Lo-Fi", "Midnight Violet"),
            Self::AnimeGirlStarlitRooftop => ("Comet Twilight", "Sakura Dusk"),
            Self::AnimeGirlShrineLanterns => ("Festival Gold", "Moonlit Indigo"),
            Self::AnimeBoyCrimsonRonin => ("Harvest Crimson", "Silver Frost"),
            Self::AnimeBoyAlpineTraveler => ("Alpine Sunrise", "Azure Dusk"),
            Self::AnimeBoyShibuyaRain => ("Lantern Neon", "Emerald Noir"),
            Self::NatureEmeraldWaterfall => ("Morning Rays", "Moonlit Lagoon"),
            Self::NatureAuroraFjord => ("Emerald Aurora", "Violet Storm"),
            Self::NatureAutumnAlpineLake => ("Alpenglow Gold", "Misty Blue Dawn"),
            Self::FantasyStarlightLibrary => ("Warm Candles", "Astral Sapphire"),
            Self::CraftPaperHarbor => ("Magenta Beacon", "Golden Storm"),
            Self::ObservableUniverse3D => ("⏸ Manual Zoom", "▶ Play Odyssey"),
            Self::MarsExplorer3D => ("Clear Red Orbit", "Global Dust Storm"),
            Self::LunarAtlas3D => ("Crescent Terminator", "Blood Lunar Eclipse"),
            Self::GargantuaBlackHole3D => ("Gargantua Gold", "Quasar Sapphire"),
            Self::DeepSkyMilkyWay3D => ("Galactic Core Gold", "Orion Nebula Violet"),
            Self::LivingPhotoFxStudio => ("Rain & Lens Bokeh", "Embers & Snow"),
            Self::CyberpunkRainPenthouse3D => ("Tokyo Midnight", "Blade Amber"),
            Self::DeepOceanCoralReef3D => ("Sunlit Lagoon", "Biolum Abyss"),
            Self::ChronoAstrolabeVault3D => ("Royal Brass", "Obsidian Gold"),
            Self::SpatialPhotoStudio => ("Auto Depth", "Pure Minimal"),
        }
    }

    pub fn preview_palette(self, variant: u8) -> (u32, u32, u32) {
        match (self, variant & 1) {
            (Self::AutumnShrinePond, 0) => (0x101828, 0x26344B, 0xF29F4B),
            (Self::AutumnShrinePond, _) => (0x0A1322, 0x1A2E4C, 0x99C8FF),
            (Self::AnimeMoonlitSilhouette, 0) => (0x050507, 0x1A1C22, 0xF0F4FA),
            (Self::AnimeMoonlitSilhouette, _) => (0x090406, 0x2A1018, 0xF05A6E),
            (Self::MidnightRainyAlley, 0) => (0x0E131B, 0x28211B, 0xF5B35C),
            (Self::MidnightRainyAlley, _) => (0x08131E, 0x142A3A, 0x62D8F2),
            (Self::EclipseQuietSea, 0) => (0x090D16, 0x1E2534, 0xF2C274),
            (Self::EclipseQuietSea, _) => (0x0F070A, 0x2F1218, 0xF05B4F),
            (Self::AnimeSakuraMoon, 0) => (0x0D0A16, 0x2E1626, 0xF56B7A),
            (Self::AnimeSakuraMoon, _) => (0x09101D, 0x1A2942, 0xE6EEFF),
            (Self::MidnightOceanSwell, 0) => (0x060E1A, 0x102236, 0x92B8D8),
            (Self::MidnightOceanSwell, _) => (0x040E18, 0x0A2A3B, 0x4CE6E0),
            (Self::KintsugiSumi, 0) => (0x161413, 0x2B2520, 0xE8B95B),
            (Self::KintsugiSumi, _) => (0xEAE1D1, 0xCFC2AE, 0xC9953B),
            (Self::BasaltSandCymatics, 0) => (0x17181B, 0x2F2A26, 0xDFA856),
            (Self::BasaltSandCymatics, _) => (0xD8CCB8, 0xA8957B, 0x6E5B45),
            (Self::FerrofluidMonolith, 0) => (0x0C0E13, 0x2A3240, 0xD8E4F2),
            (Self::FerrofluidMonolith, _) => (0x17120E, 0x4A3422, 0xE6B178),
            (Self::FlutedCrystalLight, 0) => (0x15181E, 0x2B3340, 0xF3CA88),
            (Self::FlutedCrystalLight, _) => (0xDFD4C3, 0xB8A68E, 0xF6C979),
            (Self::LivingTidepool, 0) => (0x0A1622, 0x153B4E, 0x66E0CF),
            (Self::LivingTidepool, _) => (0x1C1E22, 0x6E4234, 0xE6A984),
            (Self::ObservatoryRainGlass, 0) => (0x111A2B, 0x243852, 0xF2B16D),
            (Self::ObservatoryRainGlass, _) => (0x2A1E24, 0x7A4A3E, 0xF7C986),
            (Self::PaperTheaterLighthouse, 0) => (0x081622, 0x103240, 0x4CE8B8),
            (Self::PaperTheaterLighthouse, _) => (0x101420, 0x2A2218, 0xFFB854),
            (Self::InteractivePeriodicTable, 0) => (0x0E1117, 0x1A212D, 0xFF8A65),
            (Self::InteractivePeriodicTable, _) => (0x09131F, 0x12263C, 0x5CE1FF),
            (Self::VelvetFluidInk, 0) => (0x09080C, 0x2E1128, 0xC6B84C),
            (Self::VelvetFluidInk, _) => (0x070B14, 0x15223C, 0x42F0D8),
            (Self::OrigamiFacetMesh, 0) => (0x121318, 0x252832, 0xE8B964),
            (Self::OrigamiFacetMesh, _) => (0x1A222E, 0x39485C, 0xDCE8FA),
            (Self::TopographicElevation, 0) => (0x111316, 0x212428, 0xF0A94E),
            (Self::TopographicElevation, _) => (0x0B1514, 0x152E2A, 0x4CE6A8),
            (Self::ChiseledBasRelief, 0) => (0x161210, 0x3A2C22, 0xE0AE72),
            (Self::ChiseledBasRelief, _) => (0x12151A, 0x2D333E, 0xCFD8E6),
            (Self::KyotoLanternShadowbox, 0) => (0x12101C, 0x2C1B28, 0xFF944C),
            (Self::KyotoLanternShadowbox, _) => (0x0C1322, 0x1C2A42, 0x86C2FF),
            (Self::AbyssalJellyfishRays, 0) => (0x05101D, 0x0C2A44, 0x52F0FF),
            (Self::AbyssalJellyfishRays, _) => (0x0C091D, 0x251442, 0xD26BFF),
            (Self::CosmicNebulaStarfield, 0) => (0x080712, 0x24163A, 0xF2B26B),
            (Self::CosmicNebulaStarfield, _) => (0x061114, 0x103038, 0x62F0C8),
            (Self::BokehCityOverlook, 0) => (0x10131C, 0x2B2226, 0xFFAF5A),
            (Self::BokehCityOverlook, _) => (0x0A1420, 0x182E42, 0x62DCFF),
            (Self::ConstellationStarAtlas, 0) => (0x080D1A, 0x15223B, 0xF2CA7A),
            (Self::ConstellationStarAtlas, _) => (0x071324, 0x102848, 0x7ED0FF),
            (Self::SkeletonHorologyCalibre, 0) => (0x141110, 0x35251C, 0xE2AE7C),
            (Self::SkeletonHorologyCalibre, _) => (0x121419, 0x2A303C, 0xCFD8E8),
            (Self::SunsetSeaTrain, 0) => (0x1E182B, 0x6E3B46, 0xFFBA6A),
            (Self::SunsetSeaTrain, _) => (0x0D1326, 0x243052, 0xA8C8FF),
            (Self::StorybookTreehouse, 0) => (0x111E24, 0x264446, 0xFFAC5E),
            (Self::StorybookTreehouse, _) => (0x0E1626, 0x1C3246, 0x84F2A8),
            (Self::PixelNeonAlley, 0) => (0x100C1C, 0x2A1838, 0xFF4CA8),
            (Self::PixelNeonAlley, _) => (0x12141E, 0x2E241C, 0xFFB854),
            (Self::ForgedCarbonTitanium, 0) => (0x101216, 0x232730, 0xE6B464),
            (Self::ForgedCarbonTitanium, _) => (0x111418, 0x2A303A, 0xD2DCE8),
            (Self::NoirRooftopSearchlight, 0) => (0x0C0E14, 0x222836, 0xDCE8FF),
            (Self::NoirRooftopSearchlight, _) => (0x140A0E, 0x32141C, 0xFF5A68),
            (Self::CathedralRoseWindow, 0) => (0x120B12, 0x3E1624, 0xF5B84C),
            (Self::CathedralRoseWindow, _) => (0x0A1220, 0x163856, 0x5EE0F0),
            (Self::FloatingSkyIslands, 0) => (0x16243A, 0x466282, 0xFFD086),
            (Self::FloatingSkyIslands, _) => (0x1A162E, 0x48325C, 0xFFAE9C),
            (Self::MatteClayLavaLamp, 0) => (0x18131A, 0x38202C, 0xFF7B5A),
            (Self::MatteClayLavaLamp, _) => (0x10181D, 0x1E343D, 0x62E6B8),
            (Self::CampfireWoodsMist, 0) => (0x0B131A, 0x1C2E32, 0xFF9644),
            (Self::CampfireWoodsMist, _) => (0x0A1512, 0x18342A, 0x7AE6B0),
            (Self::MidnightKonbiniWindow, 0) => (0x0E131D, 0x24303B, 0xFFBE72),
            (Self::MidnightKonbiniWindow, _) => (0x0B1522, 0x163044, 0x68D8FF),
            (Self::SubmarinePortholeTrench, 0) => (0x06141C, 0x0E3240, 0x5CE0E8),
            (Self::SubmarinePortholeTrench, _) => (0x0A1418, 0x24342E, 0xF2B862),
            (Self::CyberHelmetVisor, 0) => (0x0C1018, 0x202634, 0xFFAE42),
            (Self::CyberHelmetVisor, _) => (0x08131E, 0x142A3E, 0x52E6FF),
            (Self::InteractiveSolarOrrery, 0) => (0x0B101B, 0x1A2438, 0xE8B962),
            (Self::InteractiveSolarOrrery, _) => (0x080A16, 0x1A1838, 0x6CD4FF),
            (Self::IsometricCozyDesk, 0) => (0x12151C, 0x28242C, 0xFFB058),
            (Self::IsometricCozyDesk, _) => (0x18202B, 0x344658, 0x9AD8FF),
            (Self::LiveNightEarthGlobe, 0) => (0x060A14, 0x12203A, 0xFFC25C),
            (Self::LiveNightEarthGlobe, _) => (0x061018, 0x102A3C, 0x5CE8D4),
            (Self::GhibliWindmillCoast, 0) => (0x24304C, 0x7A4E44, 0xFFBE68),
            (Self::GhibliWindmillCoast, _) => (0x121A30, 0x263A5E, 0xFFD282),
            (Self::GhibliSkyCastleGarden, 0) => (0x284A70, 0x70A0C8, 0xFFE098),
            (Self::GhibliSkyCastleGarden, _) => (0x281E38, 0x78486A, 0xFFAE9C),
            (Self::AnimeGirlSakuraWindow, 0) => (0x2E1C28, 0x9C5446, 0xFFC272),
            (Self::AnimeGirlSakuraWindow, _) => (0x12182C, 0x34466C, 0xF8A8C8),
            (Self::AnimeGirlLofiRainRoom, 0) => (0x1A1416, 0x3A2A24, 0xFFB054),
            (Self::AnimeGirlLofiRainRoom, _) => (0x121428, 0x28264A, 0x9E88FF),
            (Self::AnimeGirlStarlitRooftop, 0) => (0x0E1228, 0x2A3264, 0x84C8FF),
            (Self::AnimeGirlStarlitRooftop, _) => (0x1C1226, 0x522B4C, 0xFFA4B8),
            (Self::AnimeGirlShrineLanterns, 0) => (0x101830, 0x2A2444, 0xFFAA44),
            (Self::AnimeGirlShrineLanterns, _) => (0x0A1224, 0x1A2E52, 0x88D0FF),
            (Self::AnimeBoyCrimsonRonin, 0) => (0x14101C, 0x422024, 0xFFA64C),
            (Self::AnimeBoyCrimsonRonin, _) => (0x0C121E, 0x22344E, 0xC8E2FF),
            (Self::AnimeBoyAlpineTraveler, 0) => (0x242038, 0x885852, 0xFFD47E),
            (Self::AnimeBoyAlpineTraveler, _) => (0x10182E, 0x2A3E68, 0x90C8FF),
            (Self::AnimeBoyShibuyaRain, 0) => (0x101624, 0x2A2426, 0xFFA448),
            (Self::AnimeBoyShibuyaRain, _) => (0x0A181E, 0x14383C, 0x52F0D8),
            (Self::NatureEmeraldWaterfall, 0) => (0x0C1E1C, 0x1E4A3E, 0xF2D488),
            (Self::NatureEmeraldWaterfall, _) => (0x08141E, 0x123244, 0x76E4E8),
            (Self::NatureAuroraFjord, 0) => (0x08121E, 0x123836, 0x62F0A8),
            (Self::NatureAuroraFjord, _) => (0x100E24, 0x301E56, 0xC878FF),
            (Self::NatureAutumnAlpineLake, 0) => (0x281812, 0x8E4A24, 0xFFC264),
            (Self::NatureAutumnAlpineLake, _) => (0x121A28, 0x2E4460, 0xD8A878),
            (Self::FantasyStarlightLibrary, 0) => (0x181218, 0x3C261E, 0xFFB858),
            (Self::FantasyStarlightLibrary, _) => (0x0C1226, 0x1E2E5C, 0x76C4FF),
            (Self::CraftPaperHarbor, 0) => (0x121624, 0x282238, 0xFF66B8),
            (Self::CraftPaperHarbor, _) => (0x101420, 0x2E241C, 0xFFB854),
            (Self::ObservableUniverse3D, 0) => (0x060A18, 0x182C54, 0x4CE4FF),
            (Self::ObservableUniverse3D, _) => (0x0B081C, 0x361E5A, 0xFFB85C),
            (Self::MarsExplorer3D, 0) => (0x140A08, 0x5A2314, 0xF27C44),
            (Self::MarsExplorer3D, _) => (0x1C110A, 0x7A421E, 0xFFB464),
            (Self::LunarAtlas3D, 0) => (0x080A12, 0x262C38, 0xD8E2F4),
            (Self::LunarAtlas3D, _) => (0x140808, 0x4A1812, 0xF25C38),
            (Self::GargantuaBlackHole3D, 0) => (0x06060A, 0x2E1A0C, 0xFFAE4C),
            (Self::GargantuaBlackHole3D, _) => (0x060914, 0x12284E, 0x5CC8FF),
            (Self::DeepSkyMilkyWay3D, 0) => (0x070A16, 0x1C2846, 0xFFD082),
            (Self::DeepSkyMilkyWay3D, _) => (0x0C081A, 0x301A4A, 0xE678FF),
            (Self::LivingPhotoFxStudio, 0) => (0x0E1624, 0x2A3C58, 0x8AC4FF),
            (Self::LivingPhotoFxStudio, _) => (0x181014, 0x48281E, 0xFFB058),
            (Self::CyberpunkRainPenthouse3D, 0) => (0x080D1C, 0x1E1838, 0x3EE8FF),
            (Self::CyberpunkRainPenthouse3D, _) => (0x140D0A, 0x3C2214, 0xFFAA48),
            (Self::DeepOceanCoralReef3D, 0) => (0x06202C, 0x0E4E5A, 0x5EEFD8),
            (Self::DeepOceanCoralReef3D, _) => (0x050C1C, 0x142048, 0x70E0FF),
            (Self::ChronoAstrolabeVault3D, 0) => (0x090D18, 0x241E18, 0xF2C166),
            (Self::ChronoAstrolabeVault3D, _) => (0x0A0A0E, 0x241A1C, 0xE89D72),
            (Self::SpatialPhotoStudio, 0) => (0x121E32, 0x2A4462, 0xF5B971),
            (Self::SpatialPhotoStudio, _) => (0x141820, 0x2C3648, 0xDCE8FA),
            (Self::None, _) => (0x181A20, 0x282C34, 0xF2A65A),
        }
    }
}

pub fn is_video_wallpaper_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "mp4" | "mkv" | "webm" | "mov" | "avi"))
        .unwrap_or(false)
}

pub fn is_static_image_wallpaper_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp"))
        .unwrap_or(false)
}

#[cfg(test)]
pub fn is_supported_wallpaper_path(path: &str) -> bool {
    is_video_wallpaper_path(path) || is_static_image_wallpaper_path(path)
}

pub fn cache_wallpaper_locally(src_path: &str) -> String {
    let src = src_path.trim();
    if src.is_empty() {
        return String::new();
    }
    let src_p = Path::new(src);
    if !src_p.is_file() {
        return src.to_string();
    }
    let cache_dir = wallpapers_cache_dir();
    let Some(fname) = src_p.file_name() else {
        return src.to_string();
    };
    let dest = cache_dir.join(fname);
    if src_p.eq(&dest) {
        return dest.to_string_lossy().to_string();
    }
    let _ = fs::create_dir_all(&cache_dir);
    let src_len = fs::metadata(src_p).map(|m| m.len()).unwrap_or(0);
    let need_copy = match fs::metadata(&dest) {
        Ok(dm) => dm.len() != src_len || src_len == 0,
        Err(_) => true,
    };
    if !need_copy || fs::copy(src_p, &dest).is_ok() {
        return dest.to_string_lossy().to_string();
    }
    src.to_string()
}

pub fn resolve_or_repair_wallpaper_path(cfg: &mut AppConfig) -> bool {
    let cur = cfg.wallpaper_path.trim().to_string();
    if !cur.is_empty() && Path::new(&cur).is_file() {
        let low = cur.to_ascii_lowercase();
        let cache_dir = wallpapers_cache_dir().to_string_lossy().to_ascii_lowercase();
        if !low.starts_with(&cache_dir) && (low.contains("livelywallpaper") || low.contains("\\wptmp\\")) {
            let cached = cache_wallpaper_locally(&cur);
            if !cached.eq_ignore_ascii_case(&cur) && Path::new(&cached).is_file() {
                cfg.wallpaper_path = cached;
                return true;
            }
        }
        return false;
    }

    if !cfg.wallpaper_enabled && cur.is_empty() {
        return false;
    }

    // Missing source file: check strictly inside AutumnDeck's own wallpaper cache folder
    // (never scan personal Downloads/Videos/Pictures/OneDrive directories unsolicited).
    let missing_name = Path::new(&cur)
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    if !missing_name.is_empty() {
        let cached = wallpapers_cache_dir().join(&missing_name);
        if cached.is_file() {
            cfg.wallpaper_path = cached.to_string_lossy().to_string();
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StudioTheme {
    WarmDark,
    SlateDark,
    CleanLight,
    Forest,
}

impl StudioTheme {
    pub const ALL: [StudioTheme; 4] = [
        StudioTheme::WarmDark,
        StudioTheme::SlateDark,
        StudioTheme::CleanLight,
        StudioTheme::Forest,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::WarmDark => "Warm Dark",
            Self::SlateDark => "Slate",
            Self::CleanLight => "Light",
            Self::Forest => "Forest",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::WarmDark => "warm_dark",
            Self::SlateDark => "slate_dark",
            Self::CleanLight => "clean_light",
            Self::Forest => "forest",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "slate" | "slate_dark" | "midnight" => Self::SlateDark,
            "light" | "clean_light" | "paper" => Self::CleanLight,
            "forest" | "emerald" | "pine" => Self::Forest,
            _ => Self::WarmDark,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub active_suite: String,
    pub taskbar_enabled: bool,
    pub mode: TaskbarMode,
    pub tb_theme: TaskbarTheme,
    pub pill_mode: PillMode,
    pub surface_mode: SurfaceMode,
    pub tint_alpha: u8,
    pub amber_border: bool,
    pub corner_radius: i32,
    pub tb_viz_style: TaskbarVizStyle,
    pub tb_viz_opacity: u8,
    pub tb_viz_mirror: bool,
    pub tb_viz_color_mode: VizColorMode,
    pub tb_viz_accent_rgb: u32,
    pub tb_hover_react: bool,
    pub tb_ambient_anim: bool,
    pub tb_show_backdrop: bool,
    pub tb_show_rim: bool,
    pub tb_show_fx: bool,
    pub viz_eco_fps: bool,
    pub anim_fps: u32,
    pub performance_mode: PerformanceMode,
    pub dt_hover_fx: TaskbarVizStyle,
    pub apps_hover_fx: TaskbarVizStyle,
    pub vitals_hover_fx: TaskbarVizStyle,
    pub music_hover_fx: TaskbarVizStyle,
    pub cc_hover_fx: TaskbarVizStyle,
    pub widgets_enabled: bool,
    pub widgets_locked: bool,
    pub widgets_monitor_idx: u8,
    pub secondary_display_enabled: bool,
    pub studio_theme: StudioTheme,
    pub studio_scale_pct: u16,
    pub studio_font_scale_pct: u16,
    pub app_language: crate::i18n::AppLanguage,
    pub widgets_24h: bool,
    pub widgets_hover_react: bool,
    pub widgets_live_material: bool,
    pub show_datetime: bool,
    pub show_apps: bool,
    pub show_vitals: bool,
    pub show_music: bool,
    pub show_cc: bool,

    // Widget positions in 1280x800 design units
    pub dt_x: i32,
    pub dt_y: i32,
    pub apps_x: i32,
    pub apps_y: i32,
    pub vitals_x: i32,
    pub vitals_y: i32,
    pub music_x: i32,
    pub music_y: i32,
    pub cc_x: i32,
    pub cc_y: i32,

    // Per-widget customization fields
    pub dt_scale_pct: u8,
    pub dt_show_plate: bool,
    pub dt_show_clock: bool,
    pub dt_glass_alpha: u8,
    pub dt_rim_alpha: u8,
    pub dt_show_spine: bool,
    pub dt_show_orb: bool,
    pub dt_style: ClockStyle,
    pub dt_align: ClockAlign,
    pub dt_show_seconds: bool,
    pub dt_show_ampm: bool,
    pub dt_show_weekday: bool,
    pub dt_show_date: bool,
    pub dt_corner_radius: u8,
    pub dt_letter_spacing: i8,
    pub dt_font_day: String,
    pub dt_font_script: String,
    pub dt_font_clock: String,
    pub dt_font_sub: String,
    pub dt_use_custom_color: bool,
    pub dt_accent_rgb: u32,
    pub dt_digits_rgb: u32,
    pub dt_script_rgb: u32,
    pub dt_bg_rgb: u32,
    pub dt_elem_transforms: [ClockElemTransform; 8],

    // Per-component Match Wallpaper accent flags (independent per widget & taskbar)
    pub tb_match_wallpaper: bool,
    pub dt_match_wallpaper: bool,
    pub apps_match_wallpaper: bool,
    pub vitals_match_wallpaper: bool,
    pub music_match_wallpaper: bool,
    pub cc_match_wallpaper: bool,

    pub apps_scale_pct: u8,
    pub apps_glass_alpha: u8,
    pub apps_rim_alpha: u8,
    pub apps_show_tiles: bool,
    pub apps_show_add_tile: bool,
    pub apps_match_theme: bool,
    pub apps_individual_move: bool,
    pub apps_cols: u8,
    pub apps_tile_shape: u8,
    pub apps_corner_radius: u8,
    pub apps_show_plate: bool,
    pub apps_show_labels: bool,
    pub apps_show_dots: bool,
    pub apps_font_label: String,
    pub apps_font_scale_pct: u8,
    pub apps_use_custom_color: bool,
    pub apps_accent_rgb: u32,
    pub apps_text_rgb: u32,
    pub apps_bg_rgb: u32,
    pub apps: Vec<AppShortcut>,

    pub vitals_scale_pct: u8,
    pub vitals_glass_alpha: u8,
    pub vitals_rim_alpha: u8,
    pub vitals_show_cpu: bool,
    pub vitals_show_ram: bool,
    pub vitals_show_power: bool,
    pub vitals_show_buttons: bool,
    pub vitals_style: u8,
    pub vitals_corner_radius: u8,
    pub vitals_show_plate: bool,
    pub vitals_show_dividers: bool,
    pub vitals_show_bars: bool,
    pub vitals_font_val: String,
    pub vitals_font_lbl: String,
    pub vitals_font_scale_pct: u8,
    pub vitals_use_custom_color: bool,
    pub vitals_accent_rgb: u32,
    pub vitals_text_rgb: u32,
    pub vitals_bg_rgb: u32,

    // Phase 2: NowPlaying Music Bar
    pub music_style: MusicStyle,
    pub music_scale_pct: u8,
    pub music_glass_alpha: u8,
    pub music_rim_alpha: u8,
    pub music_show_viz: bool,
    pub music_corner_radius: u8,
    pub music_show_plate: bool,
    pub music_show_cover: bool,
    pub music_show_title: bool,
    pub music_show_artist: bool,
    pub music_show_controls: bool,
    pub music_show_badge: bool,
    pub music_font_title: String,
    pub music_font_artist: String,
    pub music_font_scale_pct: u8,
    pub music_use_custom_color: bool,
    pub music_accent_rgb: u32,
    pub music_text_rgb: u32,
    pub music_bg_rgb: u32,

    // Phase 2: Quick Control Center
    pub cc_scale_pct: u8,
    pub cc_glass_alpha: u8,
    pub cc_rim_alpha: u8,
    pub cc_tile_style: u8,
    pub cc_corner_radius: u8,
    pub cc_show_plate: bool,
    pub cc_show_tiles: bool,
    pub cc_show_bright: bool,
    pub cc_show_vol: bool,
    pub cc_show_labels: bool,
    pub cc_show_scrollbar: bool,
    pub cc_show_dividers: bool,
    pub cc_font_label: String,
    pub cc_font_val: String,
    pub cc_font_scale_pct: u8,
    pub cc_use_custom_color: bool,
    pub cc_accent_rgb: u32,
    pub cc_text_rgb: u32,
    pub cc_bg_rgb: u32,

    // Pen Canvas Per-Element Transforms, Colors & Typography across all Desktop Widgets
    pub dt_elem_fonts: [String; 8],
    pub apps_elem_transforms: [ClockElemTransform; 5],
    pub apps_elem_fonts: [String; 5],
    pub vitals_elem_transforms: [ClockElemTransform; 6],
    pub vitals_elem_fonts: [String; 6],
    pub music_elem_transforms: [ClockElemTransform; 6],
    pub music_elem_fonts: [String; 6],
    pub cc_elem_transforms: [ClockElemTransform; 6],
    pub cc_elem_fonts: [String; 6],

    // Per-Widget Horology Material & Hardware Part Customization
    pub dt_horology: crate::horology_pbr::HorologyPartConfig,
    pub apps_horology: crate::horology_pbr::HorologyPartConfig,
    pub vitals_horology: crate::horology_pbr::HorologyPartConfig,
    pub music_horology: crate::horology_pbr::HorologyPartConfig,
    pub cc_horology: crate::horology_pbr::HorologyPartConfig,

    // Phase 3: Hardware-Accelerated Video & Static Image Wallpaper Engine
    pub wallpaper_enabled: bool,
    pub wallpaper_path: String,
    pub wallpaper_pause_maximized: bool,
    pub wallpaper_trim_memory: bool,
    pub wallpaper_mute: bool,
    pub wallpaper_volume_pct: u8,
    pub wallpaper_fps_cap: WallpaperFpsCap,
    pub wallpaper_theme: LiveWallpaperTheme,
    pub wallpaper_theme_variant: u8,
    pub wallpaper_theme_speed_pct: u8,
    pub wallpaper_mouse_react: bool,
    pub wallpaper_audio_react: bool,
    pub cosmos_show_info_hud: bool,
    pub cosmos_show_scale_ruler: bool,
    pub cosmos_jump_epoch: u8,
    pub cosmos_jump_seq: u32,
    // Spatial Photo 3D Engine controls (100% Free — any 4K photo -> 3D depth, adaptive clock & motion)
    pub spatial_photo_clock: bool,
    /// Show or hide the sculpted 3D Living Art Date line (`THURSDAY · 10 DEC`) alongside the clock.
    pub spatial_photo_date: bool,
    pub spatial_photo_depth_pct: u8,
    pub spatial_photo_glow_pct: u8,
    pub spatial_photo_motion_pct: u8,
    /// `0` = Auto-detect FX, `1` = Crystal, `2` = Neon, `3` = Water, `4` = Sunlit, `5` = FX Off (Clean 3D default)
    pub spatial_photo_mode: u8,
    /// `0` = Modern Sans, `1` = Editorial Serif, `2` = Condensed Tech, `3` = Ultra-Light
    pub spatial_photo_clock_style: u8,
    /// `0` = Auto Quiet-Zone, `1` = Left, `2` = Center, `3` = Right
    pub spatial_photo_clock_pos: u8,
    /// Legacy discrete scale (`0` = Compact, `1` = Medium, `2` = Hero); superseded by `spatial_photo_clock_scale_pct`.
    pub spatial_photo_clock_scale: u8,
    /// Living Clock Art material: `0` = Auto Art (per-photo bespoke), `1` = Liquid Marble,
    /// `2` = Fluted Prism, `3` = Smoked Chrome, `4` = Crystal Shards, `5` = Neon Glass,
    /// `6` = Caustic Wash, `7` = Flat Ink
    pub spatial_photo_clock_art: u8,
    /// Editorial clock layout: `0` = Classic horizontal, `1` = Stacked monumental (`09` / `35`), `2` = Editorial Split
    pub spatial_photo_clock_layout: u8,
    /// Continuous clock scale percentage (`55..=165`, default `100`)
    pub spatial_photo_clock_scale_pct: u8,
    /// Custom horizontal clock position (`0` = Auto quiet-zone / preset, `1..=100` maps `12%..88%`)
    pub spatial_photo_clock_x_pct: u8,
    /// Custom vertical clock position (`0` = Auto quiet-zone / preset, `1..=100` maps `10%..80%`)
    pub spatial_photo_clock_y_pct: u8,
    /// Live 3D depth plane override (`0` = Smart Auto, `1..=97` slides behind/between layers, `98..=100` = Front)
    pub spatial_photo_clock_depth_z: u8,
    /// Optional 3D depth-occluded Now-Playing track subtitle beneath the Spatial Photo clock
    pub spatial_photo_now_playing: bool,
    /// Smart Auto Director: automatically picks ideal Layout, Font, Scale, Art & Placement per photo.
    pub spatial_photo_auto_director: bool,
    /// Active curated Auto Director look slot (`0` = Best Match, `1` = Editorial Alt, `2` = Bold Statement).
    pub spatial_photo_remix_slot: u8,
    /// When true and the optional 26 MB Depth Anything V2 ONNX model is installed, runs neural 3D depth.
    pub spatial_photo_ai_depth: bool,
    pub game_mode_pause: bool,
    pub start_minimized: bool,
    pub onboarding_done: bool,
    pub app_launch_count: u32,
    pub store_review_dismissed: bool,
    pub auto_check_updates: bool,
    pub last_update_check_epoch: u64,

    // Phase 4: Extended Desktop Widgets Suite (14 widgets)
    pub ext_widgets: [ExtWidgetConfig; EXT_WIDGET_COUNT],
    pub notes_title: String,
    pub notes_items: Vec<(bool, String)>,
    pub world_clock_cities: [String; 4],

    // Phase 5: Virtual Mac Dock Engine (Pure Win32 Shell Hook + Direct2D)
    pub mac_dock_enabled: bool,
    pub mac_dock_edge: MacDockEdge,
    pub mac_dock_hide: MacDockHideMode,
    pub mac_dock_icon_size: u8,
    pub mac_dock_mag_pct: u16,
    pub mac_dock_bounce: bool,
    pub mac_dock_dots: bool,
    /// When `true`, clicking the Dock's System Tray status cluster or Top Bar Quick Settings opens
    /// Windows native Quick Settings (`Win+A`) directly instead of AutumnDeck's custom glass menu.
    pub dock_tray_native_quick_settings: bool,
    /// Per-section visibility flags for AutumnDeck's custom Quick Settings menu.
    pub qs_show_connectivity: bool,
    pub qs_show_toggles: bool,
    pub qs_show_actions: bool,
    pub qs_show_media: bool,
    pub qs_show_brightness: bool,
    pub qs_show_volume: bool,
    pub qs_show_battery: bool,
    pub qs_show_audio_out: bool,
    pub qs_show_settings_btn: bool,
    /// Master ON/OFF toggle for live window thumbnail previews when hovering over running dock apps.
    /// When `false`, hovering shows only the clean app name tooltip (preserving `dock_thumb_delay_ms`).
    pub dock_hover_preview: bool,
    /// Hover dwell delay (milliseconds, `0..=5000`) before an active dock app reveals its live window thumbnail preview
    /// over the tooltip. `0` = Thumbnails Off (Tooltip Only); default `350` (0.35s).
    pub dock_thumb_delay_ms: u16,
    /// Windows 11 taskbar alignment for Full Bar & Split Pills: `false` = Center, `true` = Left.
    pub mac_dock_align_left: bool,
    /// 3-Part horizontal dock alignment: Left = pinned/default icons, Center = running apps,
    /// Right = hidden icons chevron + system tray.
    pub mac_dock_three_part: bool,
    /// When `true` in Split Pills (`MultiIslandBar`), pins the System Tray + Clock pill flush to the
    /// right monitor corner (exact Windows 11 Split Pills behavior) while Apps align Center or Left.
    pub mac_dock_split_tray_right: bool,
    pub dock_sync_win_pins: bool,
    pub mac_dock_pinned: Vec<AppShortcut>,
    /// Per-app custom dock icon overrides: `(canonical_key_or_path, icon_file_path)`.
    pub dock_custom_icons: Vec<(String, String)>,

    // Native Taskbar custom pill/tray background colors (e.g., Autumn Crystal / Split Pills)
    pub tb_custom_bg_rgb: Option<u32>,
    pub tb_custom_tray_bg_rgb: Option<u32>,

    // Phase 5b: Clean & Minimal macOS / Windhawk Bar & Status Menu Bar
    /// When true (`Bar: ON`), bottom dock uses pure macOS-style layout (no clock/tray clutter)
    /// and unlocks the dedicated Top Menu Bar toggle (`clean_top_bar_enabled`).
    /// When false (`Bar: OFF`), bottom dock uses full all-in-one taskbar mode (clock, tray, `^` on dock)
    /// and locks the Top Menu Bar OFF.
    pub dock_bar_enabled: bool,
    pub clean_top_bar_enabled: bool,
    pub clean_top_bar_edge: CleanTopBarEdge,
    pub clean_top_bar_style: CleanTopBarStyle,
    pub clean_top_bar_desktop_only: bool,
    pub top_bar_height_px: u8,
    pub top_bar_opacity_pct: u8,
    pub top_bar_custom_bg_rgb: Option<u32>,
    pub top_bar_custom_text_rgb: Option<u32>,
    pub top_bar_show_app_menu: bool,
    /// Dynamically mirror the active foreground app's menu bar into the Top Menu Bar (3-tier engine).
    pub top_bar_global_menus: bool,
    pub top_bar_show_hidden: bool,
    pub top_bar_show_sound: bool,
    pub top_bar_show_wifi: bool,
    pub top_bar_show_battery: bool,
    pub top_bar_show_search: bool,
    pub spotlight_hotkey_enabled: bool,
    pub spotlight_theme: u8,
    pub top_bar_show_cc: bool,
    pub top_bar_show_clock: bool,

    // Phase 5c: Selectable Dock Motion & Animation Presets
    pub dock_hover_anim: DockHoverAnim,
    pub dock_click_anim: DockClickAnim,
    pub dock_idle_anim: DockIdleAnim,
    // Phase 5d: GPU Window Minimize & Restore Effects (pure D3D11 + DirectComposition, zero XAML tap)
    pub dock_win_fx: WindowMinimizeFx,
    pub dock_win_fx_speed_ms: u16,
    pub dock_win_fx_intensity_pct: u8,
    pub dock_win_fx_on_minimize: bool,
    pub dock_win_fx_on_restore: bool,
    pub dock_win_fx_hook_native: bool,

    // Phase 6: Modular Per-Widget Hyper-Customization Engine
    pub w_shelf: DockShelfFrameConfig,
    pub w_apps: DockAppWidgetConfig,
    pub w_clock: DockClockWidgetConfig,
    pub w_tray: DockTrayWidgetConfig,
    pub w_hud: DockHudWidgetConfig,
    pub w_util: DockUtilityWidgetConfig,

    // Phase 7: Rainmeter-Style Frameless Custom Desktop Skins
    pub custom_skins: [RainmeterSkinConfig; RainmeterSkinId::COUNT],
    /// Online-downloaded and imported `.rmskin` / `.ini` declarative user skins.
    pub user_skins: Vec<UserSkinConfig>,

    // Phase 8 (v2.2.1): Ambient Soundscapes, Multi-Monitor Independent Scenes/Docks & Smart Rules
    pub soundscape_track: SoundscapeTrack,
    pub soundscape_volume_pct: u8,
    pub soundscape_pause_on_media: bool,
    /// Optional comma-separated list of `.exe` process names to ignore for Auto-Mute Music
    /// (e.g. loopback-capture / EQ / virtual-audio apps like `hasteclip.exe,fxsound.exe`).
    pub soundscape_ignore_apps: String,
    /// Optional custom local MP3/WAV/M4A/FLAC music file looped by the Soundscape player.
    pub soundscape_custom_path: String,
    /// Independent live 3D shader scene for Display 2+ (`None` = mirror Display 1).
    pub secondary_wallpaper_theme: LiveWallpaperTheme,
    /// Variant index (`0` or `1`) for independent secondary display live shaders.
    pub secondary_wallpaper_variant: u8,
    /// Explicitly disables live/static wallpaper on Secondary Monitors while keeping Dock/Widgets active.
    pub secondary_wallpaper_off: bool,
    /// Stretch a single Spatial Photo 3D or Live 3D Shader seamlessly across all connected monitors (100% Free).
    pub wallpaper_span_monitors: bool,
    /// Optional independent 4K photo path for Display 2+ Spatial Photo 3D / backdrop.
    pub secondary_wallpaper_path: String,
    /// Pause secondary monitor wallpaper ONLY when that specific secondary monitor is covered.
    pub secondary_pause_covered: bool,
    /// Optional independent dock edge for Secondary Monitors (`None` = match Display 1).
    pub secondary_dock_edge: Option<MacDockEdge>,
    /// Optional independent Floating Dock theme for Secondary Monitors (`None` = match Display 1).
    pub secondary_dock_theme: Option<TaskbarTheme>,
    /// Explicitly hides the Floating Dock on Secondary Monitors while keeping Dock on Primary.
    pub secondary_dock_hidden: bool,
    /// Secondary Monitor Desktop Widgets mode: `0` = Mirror Monitor 1, `1` = Independent, `2` = Off.
    pub secondary_widgets_mode: u8,
    /// Independent widget visibility flags for Secondary Monitors when `secondary_widgets_mode == 1`.
    pub secondary_show_datetime: bool,
    pub secondary_show_apps: bool,
    pub secondary_show_vitals: bool,
    pub secondary_show_music: bool,
    pub secondary_show_cc: bool,
    /// Independent visibility flags for all 14 Extended Widgets on Secondary Monitors (`secondary_widgets_mode == 1`).
    pub secondary_ext_enabled: [bool; EXT_WIDGET_COUNT],
    /// Independent visibility flags for all 38 Custom Frameless Skins on Secondary Monitors (`secondary_widgets_mode == 1`).
    pub secondary_custom_skins_enabled: [bool; RainmeterSkinId::COUNT],
    /// Explicitly hides Desktop Widgets on Monitor 1 alone while keeping Secondary Monitor widgets active.
    pub primary_widgets_off: bool,
    /// Smart Pause for Primary Monitor widgets when that monitor is covered by a maximized/fullscreen app (Issue #21).
    pub widgets_pause_covered: bool,
    /// When true (`Sync All: ON`), editing Wallpaper/Dock/Widgets updates all monitors together.
    /// When false (`Individual`), Studio edits whichever monitor is selected on the Visual Map.
    pub multi_monitor_sync_all: bool,
    /// Plus: Spatial Photo 3D "Living Playlist" folder auto-cycling with per-photo AI Depth profiles.
    pub spatial_playlist_folder: String,
    pub spatial_playlist_enabled: bool,
    /// Interval in seconds (`0` = On Unlock only, `5`, `15`, `30`, `60`, `300`, `900`, `1800`, `3600`).
    pub spatial_playlist_interval_secs: u32,
    pub spatial_playlist_shuffle: bool,
    /// Spatial Photo 3D transition effect when switching photos or cycling Living Playlist:
    /// `0` = Auto (Smart Match), `1` = Subject Sketch, `2` = Ink Wash, `3` = Prism Shatter,
    /// `4` = Katana Slice, `5` = Liquid Ripple, `6` = Depth Emerge, `7` = Soft Fade, `8` = Instant.
    pub spatial_playlist_transition: u8,
    /// Automatic Day/Night wallpaper switching & Focus-App Eco throttle rules.
    pub smart_rules_enabled: bool,
    pub smart_day_theme: LiveWallpaperTheme,
    pub smart_night_theme: LiveWallpaperTheme,
    pub smart_day_start_hour: u8,
    pub smart_night_start_hour: u8,
    pub smart_focus_eco_apps: bool,

    // Phase 9: Native Rust Dynamic Notch / Dynamic Island (100% Free)
    pub notch_enabled: bool,
    pub notch_shape: NotchShape,
    pub notch_theme: NotchTheme,
    pub notch_idle_mode: NotchIdleMode,
    /// `0` = Primary Monitor, `1` = Follow Cursor Monitor, `2..` = Specific Display index (`v - 2`).
    pub notch_monitor: u8,
    pub notch_scale_pct: u8,
    pub notch_match_wallpaper: bool,
    pub notch_show_hud_alerts: bool,
    pub notch_show_visualizer: bool,
    pub notch_hide_fullscreen: bool,
    pub notch_dodge_maximized: bool,
    pub notch_hover_expand: bool,
    pub notch_hover_delay_ms: u16,
    pub notch_sneak_peek: bool,
    /// `0` = Hide completely in fullscreen games/videos, `1` = Ultra-slim click-through telemetry strip.
    pub notch_game_mode_style: u8,
    pub notch_show_weather: bool,
    pub notch_custom_accent_rgb: Option<u32>,
    // Phase 10: Notch v4 Pro-Grade Native Capabilities (100% Free)
    /// `0` = Wave (ripples while playing, flat when paused), `1` = Comet (glowing head + sparks),
    /// `2` = Waveform (song-shape bars), `3` = Simple.
    pub notch_progress_style: u8,
    /// Fetch & display live synced lyrics (LRCLIB) right beneath the music progress bar.
    pub notch_live_lyrics: bool,
    /// Suppress Windows' native volume/brightness popup while Notch HUD alerts are enabled.
    pub notch_hide_win_osd: bool,
    /// Optional resting pixel companion on idle pill: `0` = Off, `1` = Cat, `2` = Dog, `3` = Bunny.
    pub notch_pet_mode: u8,
    /// Live behind-notch backdrop blur & edge optical refraction on Crystal Glass skin.
    pub notch_liquid_refraction: bool,
    /// Render synchronized Notch overlays on every connected monitor.
    pub notch_all_monitors: bool,
    /// Warn with 1-click turn-off when a creative color-critical app is focused while Night Light is on.
    pub notch_night_light_guard: bool,
    /// Mirror Windows app notifications into the Notch toast & Notices feed.
    pub notch_mirror_notifications: bool,
    /// Enable local loopback (`127.0.0.1:47831`) AI Coding Agent & build-hook status feed.
    pub notch_agent_feed: bool,
    /// Legacy compatibility flag (kept for older configs).
    pub notch_agent_gate_shell: bool,
    /// AI Agent permission policy (`0` = Follow App [default], `1` = Risky Commands Only, `2` = Ask All).
    pub notch_agent_gate_mode: u8,
    /// Custom Focus / Pomodoro duration in minutes (`0` = follow Pomodoro widget preset, `1..=180` = custom minutes).
    pub pomo_focus_mins: u16,
    /// Per-app visibility rules encoded as semicolon-separated `exe:mode` (`hide` | `slim` | `show`).
    pub notch_per_app_rules: String,
    /// Optional video/3D render export folder path to watch for live render progress.
    pub notch_render_watch_dir: String,
    /// Edge Light (webcam screen-border ring light) band width (`2..=14`% of screen short edge).
    pub notch_edge_light_width: u8,
    /// Edge Light warmth (`-100` cool daylight blue .. `0` pure white .. `+100` warm studio amber).
    pub notch_edge_light_warmth: i8,
    /// Camera-aligned Teleprompter reading speed (`60..=300` words per minute).
    pub notch_teleprompter_wpm: u16,
    /// Hide Notch from screen shares/recordings when Teleprompter is active (`WDA_EXCLUDEFROMCAPTURE`).
    pub notch_teleprompter_hide_share: bool,
    /// Saved Teleprompter script (newline encoded as `\n` in INI).
    pub notch_teleprompter_script: String,
}

/// Physical silhouette of the Dynamic Notch overlay.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum NotchShape {
    /// MacBook-style hardware cutout anchored flush at `y = 0` with inverse concave ear fillets.
    FlushNotch = 0,
    /// iPhone-style floating Dynamic Island capsule detached slightly below the top edge.
    FloatingIsland = 1,
    /// Ultra-slim top-edge trigger lip that never collides with browser tabs until hovered or alerted.
    SlimEdge = 2,
}

impl Default for NotchShape {
    fn default() -> Self {
        Self::FlushNotch
    }
}

impl NotchShape {
    pub const ALL: [NotchShape; 3] = [
        NotchShape::FlushNotch,
        NotchShape::FloatingIsland,
        NotchShape::SlimEdge,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FlushNotch => "flush_notch",
            Self::FloatingIsland => "floating_island",
            Self::SlimEdge => "slim_edge",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "floating_island" | "island" | "pill" => Self::FloatingIsland,
            "slim_edge" | "slim" | "edge" => Self::SlimEdge,
            _ => Self::FlushNotch,
        }
    }

    #[allow(dead_code)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FlushNotch => "MacBook Notch",
            Self::FloatingIsland => "Dynamic Island",
            Self::SlimEdge => "Slim Edge Lip",
        }
    }
}

/// Hand-crafted native Direct2D visual themes for the Dynamic Notch (8 Free + 8 AutumnDeck Plus animated luxury skins).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum NotchTheme {
    /// Matte velvet obsidian hardware chassis + crisp 1px rim + live album-art edge glow.
    ObsidianStudio = 0,
    /// Translucent crystalline frosted glass + refractive specular edge + wallpaper blend.
    LiquidGlass = 1,
    /// Perforated OLED dot-matrix field + dot typography + signature coral-red LED pip.
    DotMatrix = 2,
    /// Brushed chamfered titanium bezel + recessed sapphire glass + warm horology accents.
    HorologyTitanium = 3,
    /// Retro backlit olive/amber segmented LCD instrument capsule.
    ChronoLcd = 4,
    /// Dark obsidian shell wrapped in a live animated aurora plasma ring reactive to music.
    KineticAurora = 5,
    /// Polished liquid-mercury chrome chamfered bezel + obsidian sapphire face.
    ChromaLiquidMetal = 6,
    /// Soft frosted rose-quartz pearl glass + high-contrast plum typography.
    SakuraRoseFrost = 7,
    // --- AutumnDeck Plus Animated Flagship Skins (Edition I & Edition II) ---
    /// Exposed Swiss horology tourbillon escapement + champagne-gold bezel + sapphire glass.
    SolarisTourbillon = 8,
    /// Thick optical crystal lens with flowing rainbow chromatic dispersion caustics & starlight glints.
    AetherLiquidPrism = 9,
    /// CNC-machined gunmetal hardware console + recessed OLED amber-to-cyan phosphor oscilloscope & VU.
    CyberneticOledFlux = 10,
    /// Midnight obsidian starlight glass + breathing cosmic nebula + connected constellation filaments.
    CelestialBiolume = 11,
    /// Volcanic black urushi lacquer + 24K satin-gold bezel + glowing branching Kintsugi ember veins.
    MoltenGoldKintsugi = 12,
    /// Sculpted faceted Arctic ice-crystal geometry + drifting polar aurora + ice-filament waveform.
    GlacierCryoCrystal = 13,
    /// Light-luxury pearl porcelain Zen pond + liquid rose-gold rim + drifting sakura & concentric ripples.
    SakuraKoiPond = 14,
}

impl Default for NotchTheme {
    fn default() -> Self {
        Self::ObsidianStudio
    }
}

impl NotchTheme {
    pub const FREE_ALL: [NotchTheme; 8] = [
        NotchTheme::ObsidianStudio,
        NotchTheme::LiquidGlass,
        NotchTheme::DotMatrix,
        NotchTheme::HorologyTitanium,
        NotchTheme::ChronoLcd,
        NotchTheme::KineticAurora,
        NotchTheme::ChromaLiquidMetal,
        NotchTheme::SakuraRoseFrost,
    ];

    pub const PLUS_ALL: [NotchTheme; 7] = [
        NotchTheme::SolarisTourbillon,
        NotchTheme::AetherLiquidPrism,
        NotchTheme::CyberneticOledFlux,
        NotchTheme::CelestialBiolume,
        NotchTheme::MoltenGoldKintsugi,
        NotchTheme::GlacierCryoCrystal,
        NotchTheme::SakuraKoiPond,
    ];

    pub const ALL: [NotchTheme; 15] = [
        NotchTheme::ObsidianStudio,
        NotchTheme::LiquidGlass,
        NotchTheme::DotMatrix,
        NotchTheme::HorologyTitanium,
        NotchTheme::ChronoLcd,
        NotchTheme::KineticAurora,
        NotchTheme::ChromaLiquidMetal,
        NotchTheme::SakuraRoseFrost,
        NotchTheme::SolarisTourbillon,
        NotchTheme::AetherLiquidPrism,
        NotchTheme::CyberneticOledFlux,
        NotchTheme::CelestialBiolume,
        NotchTheme::MoltenGoldKintsugi,
        NotchTheme::GlacierCryoCrystal,
        NotchTheme::SakuraKoiPond,
    ];

    pub const fn is_plus_only(self) -> bool {
        (self as u8) >= 8
    }

    pub const fn is_light_surface(self) -> bool {
        matches!(
            self,
            Self::SakuraRoseFrost
                | Self::HorologyTitanium
                | Self::ChronoLcd
                | Self::SakuraKoiPond
        )
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ObsidianStudio => "obsidian_studio",
            Self::LiquidGlass => "liquid_glass",
            Self::DotMatrix => "dot_matrix",
            Self::HorologyTitanium => "horology_titanium",
            Self::ChronoLcd => "chrono_lcd",
            Self::KineticAurora => "kinetic_aurora",
            Self::ChromaLiquidMetal => "chroma_liquid_metal",
            Self::SakuraRoseFrost => "sakura_rose_frost",
            Self::SolarisTourbillon => "solaris_tourbillon",
            Self::AetherLiquidPrism => "aether_liquid_prism",
            Self::CyberneticOledFlux => "cybernetic_oled_flux",
            Self::CelestialBiolume => "celestial_biolume",
            Self::MoltenGoldKintsugi => "molten_gold_kintsugi",
            Self::GlacierCryoCrystal => "glacier_cryo_crystal",
            Self::SakuraKoiPond => "sakura_koi_pond",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "liquid_glass" | "glass" => Self::LiquidGlass,
            "dot_matrix" | "nothing" => Self::DotMatrix,
            "horology_titanium" | "horology" | "titanium" => Self::HorologyTitanium,
            "chrono_lcd" | "lcd" | "retro" => Self::ChronoLcd,
            "kinetic_aurora" | "aurora" | "kinetic" => Self::KineticAurora,
            "chroma_liquid_metal" | "chroma" | "liquid_metal" | "metal" => Self::ChromaLiquidMetal,
            "sakura_rose_frost" | "sakura" | "rose" | "pastel" => Self::SakuraRoseFrost,
            "solaris_tourbillon" | "solaris" | "tourbillon" => Self::SolarisTourbillon,
            "aether_liquid_prism" | "aether" | "prism" => Self::AetherLiquidPrism,
            "cybernetic_oled_flux" | "cybernetic" | "oled_flux" | "carbon_machina_gt" | "carbon_gt" | "machina" => Self::CyberneticOledFlux,
            "celestial_biolume" | "celestial" | "biolume" => Self::CelestialBiolume,
            "molten_gold_kintsugi" | "kintsugi" | "molten_gold" => Self::MoltenGoldKintsugi,
            "glacier_cryo_crystal" | "glacier" | "cryo" => Self::GlacierCryoCrystal,
            "sakura_koi_pond" | "koi_pond" | "koi" => Self::SakuraKoiPond,
            _ => Self::ObsidianStudio,
        }
    }

    #[allow(dead_code)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ObsidianStudio => "Obsidian Silk",
            Self::LiquidGlass => "Liquid Glass",
            Self::DotMatrix => "Ceramic Matrix",
            Self::HorologyTitanium => "Brushed Titanium",
            Self::ChronoLcd => "Field Aluminum",
            Self::KineticAurora => "Walnut & Brass",
            Self::ChromaLiquidMetal => "Chroma Metal",
            Self::SakuraRoseFrost => "Sakura Frost",
            Self::SolarisTourbillon => "Solaris Tourbillon",
            Self::AetherLiquidPrism => "Aether Liquid Prism",
            Self::CyberneticOledFlux => "Cybernetic OLED Flux",
            Self::CelestialBiolume => "Celestial Biolume",
            Self::MoltenGoldKintsugi => "Molten Gold Kintsugi",
            Self::GlacierCryoCrystal => "Glacier Cryo Crystal",
            Self::SakuraKoiPond => "Sakura Koi Pond",
        }
    }

    #[allow(dead_code)]
    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::ObsidianStudio => "Piano-black OLED • Liquid champagne-gold silk sheen",
            Self::LiquidGlass => "Optical liquid crystal • Real-time wallpaper refraction",
            Self::DotMatrix => "Perforated slate ceramic • Micro-dot grid & crimson LED",
            Self::HorologyTitanium => "Grade-5 brushed satin titanium • Champagne metal grain",
            Self::ChronoLcd => "Bead-blasted silver aluminum • Industrial orange stud",
            Self::KineticAurora => "Smoked walnut woodgrain • Inlaid brushed brass & rivets",
            Self::ChromaLiquidMetal => "Iridescent aurora chrome • Violet-cyan liquid mercury",
            Self::SakuraRoseFrost => "Frosted rose-quartz glass • Pearl rim & plum ink",
            Self::SolarisTourbillon => "Live Swiss tourbillon gears • Brushed champagne gold",
            Self::AetherLiquidPrism => "Refractive crystal prism • Rainbow caustics & glints",
            Self::CyberneticOledFlux => "CNC hardware deck • Phosphor scope & segmented LEDs",
            Self::CelestialBiolume => "Breathing cosmic nebula • Connected starlight web",
            Self::MoltenGoldKintsugi => "Volcanic urushi lacquer • Flowing 24K gold ember veins",
            Self::GlacierCryoCrystal => "Faceted Arctic crystal • Drifting polar aurora glow",
            Self::SakuraKoiPond => "Pearl-porcelain Zen pond • Rose-gold ripples & petals",
        }
    }
}

/// Resting compact readout shown when no music, timer, or HUD alert is active.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum NotchIdleMode {
    /// Quiet minimal capsule with subtle status dot (automatically wakes for music/timer/alerts).
    SmartActivity = 0,
    /// Compact time + CPU/GPU or weather glance at rest.
    ClockAndVitals = 1,
    /// Pure ultra-clean minimalist bar at rest (expands on hover, drag, music, or alerts).
    MinimalBar = 2,
}

impl Default for NotchIdleMode {
    fn default() -> Self {
        Self::SmartActivity
    }
}

impl NotchIdleMode {
    pub const ALL: [NotchIdleMode; 3] = [
        NotchIdleMode::SmartActivity,
        NotchIdleMode::ClockAndVitals,
        NotchIdleMode::MinimalBar,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SmartActivity => "smart_activity",
            Self::ClockAndVitals => "clock_vitals",
            Self::MinimalBar => "minimal_bar",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "clock_vitals" | "vitals" => Self::ClockAndVitals,
            "minimal_bar" | "minimal" => Self::MinimalBar,
            _ => Self::SmartActivity,
        }
    }

    #[allow(dead_code)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SmartActivity => "Smart Activity",
            Self::ClockAndVitals => "Clock & Vitals",
            Self::MinimalBar => "Minimal Quiet",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayMonitorInfo {
    /// Deterministic display index: `0` = Primary, `1..` = Secondary sorted left-to-right, top-to-bottom.
    pub index: u8,
    pub is_primary: bool,
    pub rect: RECT,
    pub work_rect: RECT,
    /// Stable Windows GDI device name (e.g. `\\.\DISPLAY1`).
    pub device_name: String,
}

impl DisplayMonitorInfo {
    pub fn width(&self) -> i32 {
        (self.rect.right - self.rect.left).max(1)
    }

    pub fn height(&self) -> i32 {
        (self.rect.bottom - self.rect.top).max(1)
    }

    pub fn is_portrait(&self) -> bool {
        self.height() > self.width()
    }
}

/// Enumerates all connected physical displays with exact desktop coordinates and device IDs,
/// sorted deterministically (`Primary` first, then secondary displays left-to-right, top-to-bottom).
pub fn enumerate_connected_monitors() -> Vec<DisplayMonitorInfo> {
    use windows::core::BOOL;
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };

    unsafe extern "system" fn cb(
        hmon: HMONITOR,
        _hdc: HDC,
        _rc: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        crate::diagnostics::guard_ffi("enumerate_connected_monitors", || BOOL(1), || {
            let out = &mut *(lparam.0 as *mut Vec<DisplayMonitorInfo>);
            let mut mi = MONITORINFOEXW::default();
            mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(hmon, (&mut mi as *mut MONITORINFOEXW).cast()).as_bool() {
                let r = mi.monitorInfo.rcMonitor;
                if r.right > r.left && r.bottom > r.top {
                    let is_primary = (mi.monitorInfo.dwFlags & 1) != 0;
                    let end = mi
                        .szDevice
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(mi.szDevice.len());
                    let device_name = String::from_utf16_lossy(&mi.szDevice[..end]);
                    out.push(DisplayMonitorInfo {
                        index: 0,
                        is_primary,
                        rect: r,
                        work_rect: mi.monitorInfo.rcWork,
                        device_name,
                    });
                }
            }
            BOOL(1)
        })
    }

    let mut list: Vec<DisplayMonitorInfo> = Vec::new();
    unsafe {
        let ptr = (&mut list as *mut Vec<DisplayMonitorInfo>) as isize;
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(ptr));
    }
    list.sort_by_key(|m| (!m.is_primary, m.rect.left, m.rect.top));
    for (i, m) in list.iter_mut().enumerate() {
        m.index = i.min(u8::MAX as usize) as u8;
    }
    if list.is_empty() {
        list.push(DisplayMonitorInfo {
            index: 0,
            is_primary: true,
            rect: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            work_rect: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1032,
            },
            device_name: "\\\\.\\DISPLAY1".to_string(),
        });
    }
    list
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CleanTopBarEdge {
    Top,
    Bottom,
    /// Stacked directly underneath the bottom dock and locked to its auto-hide / edge-hover cycle.
    BottomStacked,
}

impl CleanTopBarEdge {
    pub fn as_str(self) -> &'static str {
        match self {
            CleanTopBarEdge::Top => "top",
            CleanTopBarEdge::Bottom => "bottom",
            CleanTopBarEdge::BottomStacked => "bottom_stacked",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "bottom" | "bot" | "down" => CleanTopBarEdge::Bottom,
            "bottom_stacked" | "stacked" | "below_dock" | "locked_bottom" => {
                CleanTopBarEdge::BottomStacked
            }
            _ => CleanTopBarEdge::Top,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            CleanTopBarEdge::Top => "Top",
            CleanTopBarEdge::Bottom => "Bottom",
            CleanTopBarEdge::BottomStacked => "Below Dock",
        }
    }

    pub fn is_bottom(self) -> bool {
        matches!(self, CleanTopBarEdge::Bottom | CleanTopBarEdge::BottomStacked)
    }

    pub fn toggle(self) -> Self {
        match self {
            CleanTopBarEdge::Top => CleanTopBarEdge::Bottom,
            CleanTopBarEdge::Bottom => CleanTopBarEdge::BottomStacked,
            CleanTopBarEdge::BottomStacked => CleanTopBarEdge::Top,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CleanTopBarStyle {
    Auto,
    FullWidth,
    Floating,
    SplitIslands,
}

impl CleanTopBarStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            CleanTopBarStyle::Auto => "auto",
            CleanTopBarStyle::FullWidth => "full",
            CleanTopBarStyle::Floating => "floating",
            CleanTopBarStyle::SplitIslands => "split_islands",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "full" | "fullwidth" | "macos" => CleanTopBarStyle::FullWidth,
            "floating" | "pill" | "capsule" | "windhawk" => CleanTopBarStyle::Floating,
            "split_islands" | "split" | "islands" | "waybar" => CleanTopBarStyle::SplitIslands,
            _ => CleanTopBarStyle::Auto,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            CleanTopBarStyle::Auto => "Auto",
            CleanTopBarStyle::FullWidth => "Full Bar",
            CleanTopBarStyle::Floating => "Glass Pill",
            CleanTopBarStyle::SplitIslands => "Split Pills",
        }
    }

    #[allow(dead_code)]
    pub fn next(self) -> Self {
        match self {
            CleanTopBarStyle::Auto => CleanTopBarStyle::FullWidth,
            CleanTopBarStyle::FullWidth => CleanTopBarStyle::Floating,
            CleanTopBarStyle::Floating => CleanTopBarStyle::SplitIslands,
            CleanTopBarStyle::SplitIslands => CleanTopBarStyle::Auto,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DockHoverAnim {
    ClassicWave,
    SpringLift,
    TiltPop,
    RippleGlow,
    SubtleScale,
    Off,
}

impl DockHoverAnim {
    pub const ALL: [DockHoverAnim; 6] = [
        DockHoverAnim::ClassicWave,
        DockHoverAnim::SpringLift,
        DockHoverAnim::TiltPop,
        DockHoverAnim::RippleGlow,
        DockHoverAnim::SubtleScale,
        DockHoverAnim::Off,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClassicWave => "classic_wave",
            Self::SpringLift => "spring_lift",
            Self::TiltPop => "tilt_pop",
            Self::RippleGlow => "ripple_glow",
            Self::SubtleScale => "subtle_scale",
            Self::Off => "off",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "spring_lift" | "spring" | "lift" => Self::SpringLift,
            "tilt_pop" | "tilt" | "pop" => Self::TiltPop,
            "ripple_glow" | "ripple" | "halo" => Self::RippleGlow,
            "subtle_scale" | "subtle" | "minimal" => Self::SubtleScale,
            "off" | "none" => Self::Off,
            _ => Self::ClassicWave,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ClassicWave => "Wave Zoom",
            Self::SpringLift => "Pop Up",
            Self::TiltPop => "Tilt",
            Self::RippleGlow => "Glow Ring",
            Self::SubtleScale => "Spotlight",
            Self::Off => "Off",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DockClickAnim {
    SpringBounce,
    PulseRipple,
    SquashPop,
    DoubleHop,
    Off,
}

impl DockClickAnim {
    pub const ALL: [DockClickAnim; 5] = [
        DockClickAnim::SpringBounce,
        DockClickAnim::PulseRipple,
        DockClickAnim::SquashPop,
        DockClickAnim::DoubleHop,
        DockClickAnim::Off,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::SpringBounce => "spring_bounce",
            Self::PulseRipple => "pulse_ripple",
            Self::SquashPop => "squash_pop",
            Self::DoubleHop => "double_hop",
            Self::Off => "off",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "pulse_ripple" | "pulse" | "ripple" => Self::PulseRipple,
            "squash_pop" | "squash" | "snap" => Self::SquashPop,
            "double_hop" | "hop" => Self::DoubleHop,
            "off" | "none" => Self::Off,
            _ => Self::SpringBounce,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SpringBounce => "Bounce",
            Self::PulseRipple => "Pulse",
            Self::SquashPop => "Squash",
            Self::DoubleHop => "Double Hop",
            Self::Off => "Off",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DockIdleAnim {
    ThemeDefault,
    BreathingGlow,
    FloatingWave,
    AuroraSweep,
    Off,
}

impl DockIdleAnim {
    pub const ALL: [DockIdleAnim; 5] = [
        DockIdleAnim::ThemeDefault,
        DockIdleAnim::BreathingGlow,
        DockIdleAnim::FloatingWave,
        DockIdleAnim::AuroraSweep,
        DockIdleAnim::Off,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ThemeDefault => "theme_default",
            Self::BreathingGlow => "breathing_glow",
            Self::FloatingWave => "floating_wave",
            Self::AuroraSweep => "aurora_sweep",
            Self::Off => "off",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "breathing_glow" | "breath" | "glow" => Self::BreathingGlow,
            "floating_wave" | "float" | "wave" => Self::FloatingWave,
            "aurora_sweep" | "shimmer" | "aurora" => Self::AuroraSweep,
            "off" | "still" | "none" => Self::Off,
            _ => Self::ThemeDefault,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ThemeDefault => "Auto",
            Self::BreathingGlow => "Breath",
            Self::FloatingWave => "Float",
            Self::AuroraSweep => "Light Sweep",
            Self::Off => "Off",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum WindowMinimizeFx {
    Genie,
    Scale,
    Vortex,
    PaperFold,
    CrtSnap,
    GlassDissolve,
    Off,
}

impl WindowMinimizeFx {
    pub const ALL: [WindowMinimizeFx; 7] = [
        WindowMinimizeFx::Genie,
        WindowMinimizeFx::Scale,
        WindowMinimizeFx::Vortex,
        WindowMinimizeFx::PaperFold,
        WindowMinimizeFx::CrtSnap,
        WindowMinimizeFx::GlassDissolve,
        WindowMinimizeFx::Off,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Genie => "genie",
            Self::Scale => "scale",
            Self::Vortex => "vortex",
            Self::PaperFold => "paper_fold",
            Self::CrtSnap => "crt_snap",
            Self::GlassDissolve => "glass_dissolve",
            Self::Off => "off",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "genie" | "funnel" | "lamp" => Self::Genie,
            "scale" | "zoom" => Self::Scale,
            "vortex" | "swirl" | "portal" => Self::Vortex,
            "paper_fold" | "fold" | "origami" => Self::PaperFold,
            "crt_snap" | "crt" | "tv_off" | "tv" => Self::CrtSnap,
            "glass_dissolve" | "vapor" | "dissolve" => Self::GlassDissolve,
            "off" | "none" => Self::Off,
            _ => Self::Genie,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Genie => "Genie",
            Self::Scale => "Scale",
            Self::Vortex => "Vortex",
            Self::PaperFold => "Paper Fold",
            Self::CrtSnap => "CRT Snap",
            Self::GlassDissolve => "Vapor",
            Self::Off => "Off",
        }
    }

    pub fn fx_id(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Genie => 1,
            Self::Scale => 2,
            Self::Vortex => 3,
            Self::PaperFold => 4,
            Self::CrtSnap => 5,
            Self::GlassDissolve => 6,
        }
    }

    pub fn intensity_label(self) -> &'static str {
        match self {
            Self::Genie => "Funnel Curve",
            Self::Scale => "Elastic Pop",
            Self::Vortex => "Swirl Twist",
            Self::PaperFold => "Fold Depth",
            Self::CrtSnap => "Beam Glow",
            Self::GlassDissolve => "Drift Spread",
            Self::Off => "Intensity",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum RainmeterCategory {
    All,
    DateClock,
    Music,
    Visualizer,
    WeatherInfo,
    Packs,
}

impl RainmeterCategory {
    pub const TABS: [RainmeterCategory; 6] = [
        RainmeterCategory::All,
        RainmeterCategory::DateClock,
        RainmeterCategory::Music,
        RainmeterCategory::Visualizer,
        RainmeterCategory::WeatherInfo,
        RainmeterCategory::Packs,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All Skins",
            Self::DateClock => "Date & Clock",
            Self::Music => "Music",
            Self::Visualizer => "Visualizer",
            Self::WeatherInfo => "Info & Sys",
            Self::Packs => "Packs",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum RainmeterSkinId {
    MondClock,
    JaxEditorial,
    AestheticScript,
    SwissTypoBar,
    CleartextMusic,
    VinylMinimal,
    VisBubbleRing,
    LanoSpectrum,
    WaveRibbon,
    SonderWeather,
    MinimalQuote,
    CleanSysLine,
    // Flagship Collection (appended strictly after 0..11 to preserve existing config.ini indices)
    AstrolabeHorology,
    FlipBoardSplit,
    TokyoKanjiPoster,
    CyberVisorHud,
    CassetteDeckRetro,
    GlassPrismPlayer,
    HiFiTurntable,
    NeonTapeRibbon,
    SolarEclipseCorona,
    AuroraSilkBorealis,
    PrismMirrorEQ,
    PolarRadarScope,
    AtmosphericWeather,
    TelemetryCockpit,
    CalendarRibbonWeek,
    SolarDaylightArc,
    // Artisan Collector Collection (appended strictly after 0..27 to preserve config.ini indices)
    TourbillonSkeleton,
    VacuumTubeVuPlayer,
    SapphireComplicationRings,
    KyotoCalligraphyClock,
    HinokiBrassWeatherFocus,
    ArashiyamaVinylDeck,
    OrbitalHorizonClock,
    MissionVitalsStack,
    OrbitalDriftSpectrum,
    PrismaticAuroraRibbons,
}

impl RainmeterSkinId {
    pub const COUNT: usize = 38;
    pub const ALL: [RainmeterSkinId; Self::COUNT] = [
        Self::MondClock,
        Self::JaxEditorial,
        Self::AestheticScript,
        Self::SwissTypoBar,
        Self::CleartextMusic,
        Self::VinylMinimal,
        Self::VisBubbleRing,
        Self::LanoSpectrum,
        Self::WaveRibbon,
        Self::SonderWeather,
        Self::MinimalQuote,
        Self::CleanSysLine,
        Self::AstrolabeHorology,
        Self::FlipBoardSplit,
        Self::TokyoKanjiPoster,
        Self::CyberVisorHud,
        Self::CassetteDeckRetro,
        Self::GlassPrismPlayer,
        Self::HiFiTurntable,
        Self::NeonTapeRibbon,
        Self::SolarEclipseCorona,
        Self::AuroraSilkBorealis,
        Self::PrismMirrorEQ,
        Self::PolarRadarScope,
        Self::AtmosphericWeather,
        Self::TelemetryCockpit,
        Self::CalendarRibbonWeek,
        Self::SolarDaylightArc,
        Self::TourbillonSkeleton,
        Self::VacuumTubeVuPlayer,
        Self::SapphireComplicationRings,
        Self::KyotoCalligraphyClock,
        Self::HinokiBrassWeatherFocus,
        Self::ArashiyamaVinylDeck,
        Self::OrbitalHorizonClock,
        Self::MissionVitalsStack,
        Self::OrbitalDriftSpectrum,
        Self::PrismaticAuroraRibbons,
    ];

    /// Curated gallery presentation order: puts the Artisan Collector showcase skins
    /// up front across balanced 4-card pages.
    pub const GALLERY_ORDER: [RainmeterSkinId; Self::COUNT] = [
        // Page 1: Artisan Collector — Tourbillon Noir & Kyoto Zen
        Self::TourbillonSkeleton,
        Self::VacuumTubeVuPlayer,
        Self::SapphireComplicationRings,
        Self::KyotoCalligraphyClock,
        // Page 2: Artisan Collector — Kyoto Hinoki & Orbital Telemetry MK-II
        Self::HinokiBrassWeatherFocus,
        Self::ArashiyamaVinylDeck,
        Self::OrbitalHorizonClock,
        Self::MissionVitalsStack,
        // Page 3: Artisan Collector Finale + Flagship Horology
        Self::OrbitalDriftSpectrum,
        Self::PrismaticAuroraRibbons,
        Self::AstrolabeHorology,
        Self::CassetteDeckRetro,
        // Page 4: Flagship Eclipse & Atmospheric
        Self::SolarEclipseCorona,
        // Page 5: Flagship Studio & Atmospheric
        Self::AtmosphericWeather,
        Self::TokyoKanjiPoster,
        Self::HiFiTurntable,
        Self::AuroraSilkBorealis,
        // Page 6: Flagship Flight & Split-Flap
        Self::TelemetryCockpit,
        Self::FlipBoardSplit,
        Self::GlassPrismPlayer,
        Self::PrismMirrorEQ,
        // Page 7: Flagship Solstice, Cyber & Synthwave
        Self::SolarDaylightArc,
        Self::CyberVisorHud,
        Self::NeonTapeRibbon,
        Self::PolarRadarScope,
        // Page 8: Calendar & Classic Rainmeter Collection
        Self::CalendarRibbonWeek,
        Self::MondClock,
        Self::JaxEditorial,
        Self::AestheticScript,
        // Pages 9-11: Classic Rainmeter Collection
        Self::SwissTypoBar,
        Self::CleartextMusic,
        Self::VinylMinimal,
        Self::VisBubbleRing,
        Self::LanoSpectrum,
        Self::WaveRibbon,
        Self::SonderWeather,
        Self::MinimalQuote,
        Self::CleanSysLine,
    ];

    pub const fn idx(self) -> usize {
        self as usize
    }

    pub fn from_idx(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::MondClock => "Mond Display",
            Self::JaxEditorial => "JaxCore Stacked",
            Self::AestheticScript => "Ageo Script",
            Self::SwissTypoBar => "Simple Epoca",
            Self::CleartextMusic => "Cleartext Pure",
            Self::VinylMinimal => "Vinyl Sleeve",
            Self::VisBubbleRing => "VisBubble Rings",
            Self::LanoSpectrum => "Fountain Bars",
            Self::WaveRibbon => "Ocean Wave",
            Self::SonderWeather => "Sonder Weather",
            Self::MinimalQuote => "Origami Editorial",
            Self::CleanSysLine => "Circuitous Rings",
            Self::AstrolabeHorology => "Celestial Astrolabe",
            Self::FlipBoardSplit => "Fliqlo Split-Flap",
            Self::TokyoKanjiPoster => "Tokyo Editorial",
            Self::CyberVisorHud => "Cyber HUD Matrix",
            Self::CassetteDeckRetro => "Retro Cassette",
            Self::GlassPrismPlayer => "Lyric Prism",
            Self::HiFiTurntable => "Hi-Fi Turntable",
            Self::NeonTapeRibbon => "Synthwave Deck",
            Self::SolarEclipseCorona => "Eclipse Corona",
            Self::AuroraSilkBorealis => "Aurora Borealis",
            Self::PrismMirrorEQ => "Prism Mirror EQ",
            Self::PolarRadarScope => "Polar Radar",
            Self::AtmosphericWeather => "Diorama Weather",
            Self::TelemetryCockpit => "Avionics HUD",
            Self::CalendarRibbonWeek => "Horizon Week",
            Self::SolarDaylightArc => "Solstice Horizon",
            Self::TourbillonSkeleton => "Tourbillon Skeleton",
            Self::VacuumTubeVuPlayer => "Vacuum Tube Hi-Fi",
            Self::SapphireComplicationRings => "Sapphire Complications",
            Self::KyotoCalligraphyClock => "Kyoto Zen Serif",
            Self::HinokiBrassWeatherFocus => "Hinoki Brass Dial",
            Self::ArashiyamaVinylDeck => "Arashiyama Vinyl",
            Self::OrbitalHorizonClock => "Orbital Azimuth",
            Self::MissionVitalsStack => "Mission Telemetry",
            Self::OrbitalDriftSpectrum => "Orbital Drift Deck",
            Self::PrismaticAuroraRibbons => "Prismatic Ribbons",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::MondClock => "Wide stencil weekday & hairline date",
            Self::JaxEditorial => "Bold + light stacked editorial clock",
            Self::AestheticScript => "Watermark day & calligraphy script",
            Self::SwissTypoBar => "Floating analog dial + digital clock",
            Self::CleartextMusic => "Pure typography, hover controls",
            Self::VinylMinimal => "Album sleeve + spinning vinyl disc",
            Self::VisBubbleRing => "Dual-ring circular audio spectrum",
            Self::LanoSpectrum => "Gradient bars + peak-hold reflection",
            Self::WaveRibbon => "Layered silk harmonic wave",
            Self::SonderWeather => "Layered sun-cloud & thin temp",
            Self::MinimalQuote => "Diagonal accent slash & serif motto",
            Self::CleanSysLine => "Frameless CPU • RAM • BAT arcs",
            Self::AstrolabeHorology => "Brass orbital dial, ecliptic sun & ticks",
            Self::FlipBoardSplit => "Mechanical split-flap tiles & metal hinge",
            Self::TokyoKanjiPoster => "Vertical Kanji weekday & hanko seal",
            Self::CyberVisorHud => "Tactical reticles, 60s bar & split digits",
            Self::CassetteDeckRetro => "Crystal tape shell, spinning reels & VU",
            Self::GlassPrismPlayer => "Ambient cover halo, waveform & glass",
            Self::HiFiTurntable => "Strobe vinyl platter & pivoting tonearm",
            Self::NeonTapeRibbon => "Neon horizon deck & mirrored EQ bars",
            Self::SolarEclipseCorona => "Blazing solar flares & bass halo ring",
            Self::AuroraSilkBorealis => "4-layer northern lights silk curtains",
            Self::PrismMirrorEQ => "36-band LED prism blocks & reflection",
            Self::PolarRadarScope => "Sweeping phosphor beam & polar wave",
            Self::AtmosphericWeather => "Sculpted live sky art & giant temp",
            Self::TelemetryCockpit => "Needle gauges & live system waveform",
            Self::CalendarRibbonWeek => "Rolling 7-day strip & illuminated today",
            Self::SolarDaylightArc => "Live sun/moon daylight arc & greeting",
            Self::TourbillonSkeleton => "Rose-gold bezel, exposed gears & day/night",
            Self::VacuumTubeVuPlayer => "Twin glowing tubes, dual VU needles & amp",
            Self::SapphireComplicationRings => "Triple sapphire Weather, CPU & RAM dials",
            Self::KyotoCalligraphyClock => "Hand-drawn ink circles, serif & hanko seal",
            Self::HinokiBrassWeatherFocus => "Washi-brass sun weather + analog focus dial",
            Self::ArashiyamaVinylDeck => "Walnut frame, spinning LP & terracotta EQ",
            Self::OrbitalHorizonClock => "360° aerospace azimuth dial & mission clock",
            Self::MissionVitalsStack => "Vertical aerospace CPU, RAM, Power & Solar",
            Self::OrbitalDriftSpectrum => "Aerospace player bar + 40-band horizon EQ",
            Self::PrismaticAuroraRibbons => "Faceted crystal wave ribbons & beat sparks",
        }
    }

    pub fn category(self) -> RainmeterCategory {
        match self {
            Self::MondClock
            | Self::JaxEditorial
            | Self::AestheticScript
            | Self::SwissTypoBar
            | Self::AstrolabeHorology
            | Self::FlipBoardSplit
            | Self::TokyoKanjiPoster
            | Self::CyberVisorHud
            | Self::TourbillonSkeleton
            | Self::KyotoCalligraphyClock
            | Self::OrbitalHorizonClock => RainmeterCategory::DateClock,
            Self::CleartextMusic
            | Self::VinylMinimal
            | Self::CassetteDeckRetro
            | Self::GlassPrismPlayer
            | Self::HiFiTurntable
            | Self::NeonTapeRibbon
            | Self::VacuumTubeVuPlayer
            | Self::ArashiyamaVinylDeck
            | Self::OrbitalDriftSpectrum => RainmeterCategory::Music,
            Self::VisBubbleRing
            | Self::LanoSpectrum
            | Self::WaveRibbon
            | Self::SolarEclipseCorona
            | Self::AuroraSilkBorealis
            | Self::PrismMirrorEQ
            | Self::PolarRadarScope
            | Self::PrismaticAuroraRibbons => RainmeterCategory::Visualizer,
            Self::SonderWeather
            | Self::MinimalQuote
            | Self::CleanSysLine
            | Self::AtmosphericWeather
            | Self::TelemetryCockpit
            | Self::CalendarRibbonWeek
            | Self::SolarDaylightArc
            | Self::SapphireComplicationRings
            | Self::HinokiBrassWeatherFocus
            | Self::MissionVitalsStack => RainmeterCategory::WeatherInfo,
        }
    }

    pub fn default_pos(self) -> (i32, i32) {
        match self {
            Self::MondClock => (390, 76),
            Self::JaxEditorial => (72, 76),
            Self::AestheticScript => (400, 82),
            Self::SwissTypoBar => (72, 86),
            Self::CleartextMusic => (68, 560),
            Self::VinylMinimal => (68, 536),
            Self::VisBubbleRing => (512, 240),
            Self::LanoSpectrum => (560, 564),
            Self::WaveRibbon => (350, 566),
            Self::SonderWeather => (948, 82),
            Self::MinimalQuote => (380, 348),
            Self::CleanSysLine => (868, 558),
            Self::AstrolabeHorology => (485, 195),
            Self::FlipBoardSplit => (425, 110),
            Self::TokyoKanjiPoster => (92, 92),
            Self::CyberVisorHud => (400, 86),
            Self::CassetteDeckRetro => (64, 510),
            Self::GlassPrismPlayer => (64, 536),
            Self::HiFiTurntable => (64, 514),
            Self::NeonTapeRibbon => (64, 548),
            Self::SolarEclipseCorona => (500, 214),
            Self::AuroraSilkBorealis => (520, 528),
            Self::PrismMirrorEQ => (360, 534),
            Self::PolarRadarScope => (508, 224),
            Self::AtmosphericWeather => (892, 76),
            Self::TelemetryCockpit => (800, 536),
            Self::CalendarRibbonWeek => (395, 72),
            Self::SolarDaylightArc => (836, 520),
            Self::TourbillonSkeleton => (430, 86),
            Self::VacuumTubeVuPlayer => (52, 408),
            Self::SapphireComplicationRings => (816, 78),
            Self::KyotoCalligraphyClock => (180, 74),
            Self::HinokiBrassWeatherFocus => (154, 338),
            Self::ArashiyamaVinylDeck => (746, 412),
            Self::OrbitalHorizonClock => (56, 74),
            Self::MissionVitalsStack => (1002, 68),
            Self::OrbitalDriftSpectrum => (420, 480),
            Self::PrismaticAuroraRibbons => (370, 504),
        }
    }

    pub fn logical_size(self) -> (f32, f32) {
        match self {
            Self::MondClock => (500.0, 146.0),
            Self::JaxEditorial => (280.0, 176.0),
            Self::AestheticScript => (480.0, 164.0),
            Self::SwissTypoBar => (400.0, 134.0),
            Self::CleartextMusic => (340.0, 96.0),
            Self::VinylMinimal => (360.0, 120.0),
            Self::VisBubbleRing => (256.0, 256.0),
            Self::LanoSpectrum => (560.0, 114.0),
            Self::WaveRibbon => (580.0, 110.0),
            Self::SonderWeather => (268.0, 126.0),
            Self::MinimalQuote => (520.0, 100.0),
            Self::CleanSysLine => (348.0, 108.0),
            Self::AstrolabeHorology => (310.0, 310.0),
            Self::FlipBoardSplit => (430.0, 170.0),
            Self::TokyoKanjiPoster => (330.0, 260.0),
            Self::CyberVisorHud => (480.0, 154.0),
            Self::CassetteDeckRetro => (404.0, 162.0),
            Self::GlassPrismPlayer => (410.0, 134.0),
            Self::HiFiTurntable => (390.0, 154.0),
            Self::NeonTapeRibbon => (420.0, 122.0),
            Self::SolarEclipseCorona => (280.0, 280.0),
            Self::AuroraSilkBorealis => (560.0, 142.0),
            Self::PrismMirrorEQ => (560.0, 140.0),
            Self::PolarRadarScope => (264.0, 264.0),
            Self::AtmosphericWeather => (330.0, 152.0),
            Self::TelemetryCockpit => (420.0, 136.0),
            Self::CalendarRibbonWeek => (490.0, 116.0),
            Self::SolarDaylightArc => (390.0, 146.0),
            Self::TourbillonSkeleton => (320.0, 320.0),
            Self::VacuumTubeVuPlayer => (320.0, 236.0),
            Self::SapphireComplicationRings => (410.0, 152.0),
            Self::KyotoCalligraphyClock => (380.0, 220.0),
            Self::HinokiBrassWeatherFocus => (380.0, 188.0),
            Self::ArashiyamaVinylDeck => (390.0, 184.0),
            Self::OrbitalHorizonClock => (300.0, 300.0),
            Self::MissionVitalsStack => (228.0, 364.0),
            Self::OrbitalDriftSpectrum => (460.0, 146.0),
            Self::PrismaticAuroraRibbons => (540.0, 148.0),
        }
    }

    pub fn is_audio_reactive(self) -> bool {
        matches!(
            self,
            Self::VisBubbleRing
                | Self::LanoSpectrum
                | Self::WaveRibbon
                | Self::VinylMinimal
                | Self::CassetteDeckRetro
                | Self::GlassPrismPlayer
                | Self::HiFiTurntable
                | Self::NeonTapeRibbon
                | Self::SolarEclipseCorona
                | Self::AuroraSilkBorealis
                | Self::PrismMirrorEQ
                | Self::PolarRadarScope
                | Self::VacuumTubeVuPlayer
                | Self::ArashiyamaVinylDeck
                | Self::OrbitalDriftSpectrum
                | Self::PrismaticAuroraRibbons
        )
    }

    pub fn uses_media(self) -> bool {
        self.category() == RainmeterCategory::Music
    }

    pub fn uses_cover_art(self) -> bool {
        matches!(
            self,
            Self::VinylMinimal
                | Self::CassetteDeckRetro
                | Self::GlassPrismPlayer
                | Self::HiFiTurntable
                | Self::NeonTapeRibbon
                | Self::VacuumTubeVuPlayer
                | Self::ArashiyamaVinylDeck
                | Self::OrbitalDriftSpectrum
        )
    }

    pub fn uses_system_telemetry(self) -> bool {
        matches!(
            self,
            Self::CleanSysLine
                | Self::TelemetryCockpit
                | Self::SolarDaylightArc
                | Self::SapphireComplicationRings
                | Self::MissionVitalsStack
        )
    }

    /// True for mechanical horology, radar, weather diorama, and ambient skins whose gears,
    /// balance wheels, sweeping seconds, or silk waves animate continuously on the desktop
    /// even when no audio is playing.
    pub fn has_continuous_motion(self) -> bool {
        matches!(
            self,
            Self::TourbillonSkeleton
                | Self::AstrolabeHorology
                | Self::OrbitalHorizonClock
                | Self::FlipBoardSplit
                | Self::WaveRibbon
                | Self::SonderWeather
                | Self::SolarEclipseCorona
                | Self::AuroraSilkBorealis
                | Self::PolarRadarScope
                | Self::AtmosphericWeather
                | Self::TelemetryCockpit
        )
    }

    /// True for precision mechanical horology skins whose balance wheel & escapement benefit
    /// from smooth 60 FPS motion when Eco 24 FPS mode is off.
    pub fn is_mechanical_horology(self) -> bool {
        matches!(
            self,
            Self::TourbillonSkeleton | Self::AstrolabeHorology | Self::OrbitalHorizonClock
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RainmeterPackId {
    TourbillonNoirPack,
    KyotoHinokiPack,
    OrbitalTelemetryPack,
    TokyoEditorialPack,
    AnalogHiFiPack,
    CyberFlightPack,
    SolarEclipsePack,
    MondMinimal,
    EditorialStudio,
    ZenCalligraphy,
    VisBubbleSetup,
}

impl RainmeterPackId {
    pub const ALL: [RainmeterPackId; 11] = [
        Self::TourbillonNoirPack,
        Self::KyotoHinokiPack,
        Self::OrbitalTelemetryPack,
        Self::TokyoEditorialPack,
        Self::AnalogHiFiPack,
        Self::CyberFlightPack,
        Self::SolarEclipsePack,
        Self::MondMinimal,
        Self::EditorialStudio,
        Self::ZenCalligraphy,
        Self::VisBubbleSetup,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::TourbillonNoirPack => "Tourbillon Noir",
            Self::KyotoHinokiPack => "Kyoto Hinoki Atelier",
            Self::OrbitalTelemetryPack => "Orbital Telemetry MK-II",
            Self::TokyoEditorialPack => "Tokyo Studio",
            Self::AnalogHiFiPack => "Analog Hi-Fi",
            Self::CyberFlightPack => "Cyber Cockpit",
            Self::SolarEclipsePack => "Solar Eclipse",
            Self::MondMinimal => "Mond Minimal",
            Self::EditorialStudio => "Jax Editorial",
            Self::ZenCalligraphy => "Sonder Zen",
            Self::VisBubbleSetup => "VisBubble Audio",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::TourbillonNoirPack => "Tourbillon Skeleton + Tube Hi-Fi + Sapphire Rings",
            Self::KyotoHinokiPack => "Kyoto Zen Serif + Hinoki Brass + Arashiyama Vinyl",
            Self::OrbitalTelemetryPack => "Orbital Azimuth + Mission Telemetry + Drift EQ",
            Self::TokyoEditorialPack => "Tokyo Kanji + Lyric Prism + Diorama Weather",
            Self::AnalogHiFiPack => "Fliqlo Split-Flap + Turntable + Aurora",
            Self::CyberFlightPack => "Cyber HUD + Retro Cassette + Avionics HUD",
            Self::SolarEclipsePack => "Horizon Week + Eclipse Corona + Solstice Arc",
            Self::MondMinimal => "Mond Clock + Cleartext + Lano Bars",
            Self::EditorialStudio => "Jax Clock + Floating Vinyl + System Line",
            Self::ZenCalligraphy => "Script Clock + Sonder Weather + Ocean Wave",
            Self::VisBubbleSetup => "Simple Epoca + VisBubble Ring + Cleartext",
        }
    }

    pub fn skins(self) -> &'static [RainmeterSkinId] {
        match self {
            Self::TourbillonNoirPack => &[
                RainmeterSkinId::TourbillonSkeleton,
                RainmeterSkinId::VacuumTubeVuPlayer,
                RainmeterSkinId::SapphireComplicationRings,
            ],
            Self::KyotoHinokiPack => &[
                RainmeterSkinId::KyotoCalligraphyClock,
                RainmeterSkinId::HinokiBrassWeatherFocus,
                RainmeterSkinId::ArashiyamaVinylDeck,
            ],
            Self::OrbitalTelemetryPack => &[
                RainmeterSkinId::OrbitalHorizonClock,
                RainmeterSkinId::MissionVitalsStack,
                RainmeterSkinId::OrbitalDriftSpectrum,
            ],
            Self::TokyoEditorialPack => &[
                RainmeterSkinId::TokyoKanjiPoster,
                RainmeterSkinId::GlassPrismPlayer,
                RainmeterSkinId::AtmosphericWeather,
            ],
            Self::AnalogHiFiPack => &[
                RainmeterSkinId::FlipBoardSplit,
                RainmeterSkinId::HiFiTurntable,
                RainmeterSkinId::AuroraSilkBorealis,
            ],
            Self::CyberFlightPack => &[
                RainmeterSkinId::CyberVisorHud,
                RainmeterSkinId::CassetteDeckRetro,
                RainmeterSkinId::TelemetryCockpit,
            ],
            Self::SolarEclipsePack => &[
                RainmeterSkinId::CalendarRibbonWeek,
                RainmeterSkinId::SolarEclipseCorona,
                RainmeterSkinId::SolarDaylightArc,
            ],
            Self::MondMinimal => &[
                RainmeterSkinId::MondClock,
                RainmeterSkinId::CleartextMusic,
                RainmeterSkinId::LanoSpectrum,
            ],
            Self::EditorialStudio => &[
                RainmeterSkinId::JaxEditorial,
                RainmeterSkinId::VinylMinimal,
                RainmeterSkinId::CleanSysLine,
            ],
            Self::ZenCalligraphy => &[
                RainmeterSkinId::AestheticScript,
                RainmeterSkinId::SonderWeather,
                RainmeterSkinId::WaveRibbon,
            ],
            Self::VisBubbleSetup => &[
                RainmeterSkinId::SwissTypoBar,
                RainmeterSkinId::VisBubbleRing,
                RainmeterSkinId::CleartextMusic,
            ],
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RainmeterSkinConfig {
    pub enabled: bool,
    pub pos: (i32, i32),
    pub scale_pct: u16,
    pub opacity_pct: u8,
    pub color_rgb: u32,
    pub accent_rgb: u32,
    pub use_shadow: bool,
}

impl RainmeterSkinConfig {
    pub fn default_for(id: RainmeterSkinId) -> Self {
        let accent_rgb = match id {
            RainmeterSkinId::MondClock => 0xF4D084,
            RainmeterSkinId::JaxEditorial => 0xFF8A5B,
            RainmeterSkinId::AestheticScript => 0xF7C88B,
            RainmeterSkinId::SwissTypoBar => 0x6BE5B4,
            RainmeterSkinId::CleartextMusic => 0x8CD8FF,
            RainmeterSkinId::VinylMinimal => 0xF5A642,
            RainmeterSkinId::VisBubbleRing => 0x70E1F5,
            RainmeterSkinId::LanoSpectrum => 0xF5B041,
            RainmeterSkinId::WaveRibbon => 0x9B8CFF,
            RainmeterSkinId::SonderWeather => 0xFFD166,
            RainmeterSkinId::MinimalQuote => 0xE6C79C,
            RainmeterSkinId::CleanSysLine => 0x62E6A6,
            RainmeterSkinId::AstrolabeHorology => 0xF2C97D,
            RainmeterSkinId::FlipBoardSplit => 0xFF9F5A,
            RainmeterSkinId::TokyoKanjiPoster => 0xE84855,
            RainmeterSkinId::CyberVisorHud => 0x00F0FF,
            RainmeterSkinId::CassetteDeckRetro => 0xFF7A45,
            RainmeterSkinId::GlassPrismPlayer => 0x7CE8FF,
            RainmeterSkinId::HiFiTurntable => 0xF5B959,
            RainmeterSkinId::NeonTapeRibbon => 0xFF4FD8,
            RainmeterSkinId::SolarEclipseCorona => 0xFF9E44,
            RainmeterSkinId::AuroraSilkBorealis => 0x4CF2C8,
            RainmeterSkinId::PrismMirrorEQ => 0x72C6FF,
            RainmeterSkinId::PolarRadarScope => 0x3EF29B,
            RainmeterSkinId::AtmosphericWeather => 0xFFD269,
            RainmeterSkinId::TelemetryCockpit => 0x5AE8C8,
            RainmeterSkinId::CalendarRibbonWeek => 0xF4B860,
            RainmeterSkinId::SolarDaylightArc => 0xFFAE52,
            RainmeterSkinId::TourbillonSkeleton => 0xD8A77A,
            RainmeterSkinId::VacuumTubeVuPlayer => 0xFFAE42,
            RainmeterSkinId::SapphireComplicationRings => 0xD9B57C,
            RainmeterSkinId::KyotoCalligraphyClock => 0xC84B31,
            RainmeterSkinId::HinokiBrassWeatherFocus => 0xC68B59,
            RainmeterSkinId::ArashiyamaVinylDeck => 0xC4775A,
            RainmeterSkinId::OrbitalHorizonClock => 0x56DCFF,
            RainmeterSkinId::MissionVitalsStack => 0x52D8FF,
            RainmeterSkinId::OrbitalDriftSpectrum => 0x5EE0FF,
            RainmeterSkinId::PrismaticAuroraRibbons => 0x8CE8FF,
        };
        let color_rgb = match id {
            RainmeterSkinId::HinokiBrassWeatherFocus | RainmeterSkinId::ArashiyamaVinylDeck => {
                0x24201C
            }
            RainmeterSkinId::KyotoCalligraphyClock => 0xF7F1E3,
            _ => 0xFFFFFF,
        };
        Self {
            enabled: false,
            pos: id.default_pos(),
            scale_pct: 100,
            opacity_pct: 96,
            color_rgb,
            accent_rgb,
            use_shadow: true,
        }
    }

    pub fn to_csv(&self) -> String {
        format!(
            "{},{},{},{},{},0x{:06X},0x{:06X},{}",
            if self.enabled { 1 } else { 0 },
            self.pos.0,
            self.pos.1,
            self.scale_pct.clamp(60, 180),
            self.opacity_pct.clamp(25, 100),
            self.color_rgb & 0x00FF_FFFF,
            self.accent_rgb & 0x00FF_FFFF,
            if self.use_shadow { 1 } else { 0 },
        )
    }

    pub fn from_csv(id: RainmeterSkinId, s: &str) -> Self {
        let mut out = Self::default_for(id);
        let parts: Vec<&str> = s.split(',').collect();
        if let Some(v) = parts.first() {
            out.enabled = parse_bool(v);
        }
        if let (Some(xs), Some(ys)) = (parts.get(1), parts.get(2)) {
            if let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>()) {
                out.pos = (x.clamp(-300, 1500), y.clamp(-200, 950));
            }
        }
        if let Some(v) = parts.get(3) {
            if let Ok(sc) = v.trim().parse::<u16>() {
                out.scale_pct = sc.clamp(60, 180);
            }
        }
        if let Some(v) = parts.get(4) {
            if let Ok(op) = v.trim().parse::<u8>() {
                out.opacity_pct = op.clamp(25, 100);
            }
        }
        if let Some(v) = parts.get(5) {
            if let Some(rgb) = parse_hex_rgb(v) {
                out.color_rgb = rgb;
            }
        }
        if let Some(v) = parts.get(6) {
            if let Some(rgb) = parse_hex_rgb(v) {
                out.accent_rgb = rgb;
            }
        }
        if let Some(v) = parts.get(7) {
            out.use_shadow = parse_bool(v);
        }
        out
    }
}

pub fn default_custom_skins() -> [RainmeterSkinConfig; RainmeterSkinId::COUNT] {
    std::array::from_fn(|i| RainmeterSkinConfig::default_for(RainmeterSkinId::ALL[i]))
}

/// Persistent per-skin customization state for Online Catalog and imported `.rmskin` / `.ini` skins.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UserSkinConfig {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub pos: (i32, i32),
    pub scale_pct: u16,
    pub opacity_pct: u8,
    /// `None` uses the skin's own `#TextColor#` variable; `Some(rgb)` overrides it live.
    pub color_rgb: Option<u32>,
    /// `None` uses the skin's own `#AccentColor#` variable; `Some(rgb)` overrides it live.
    pub accent_rgb: Option<u32>,
    pub use_shadow: bool,
    /// Per-skin creator-defined `[AutumnDeckOptions]` overrides (`(key_lower, value)`).
    pub custom_options: Vec<(String, String)>,
}

impl UserSkinConfig {
    pub fn default_for(id: &str, name: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            enabled: false,
            pos: (420, 210),
            scale_pct: 100,
            opacity_pct: 100,
            color_rgb: None,
            accent_rgb: None,
            use_shadow: true,
            custom_options: Vec::new(),
        }
    }

    pub fn get_option(&self, key: &str) -> Option<&str> {
        self.custom_options
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn set_option(&mut self, key: &str, val: &str) {
        let k = key.trim().to_ascii_lowercase();
        if k.is_empty() {
            return;
        }
        let clean_v = val.replace(['|', ';', '=', '\r', '\n'], " ").trim().to_string();
        if let Some(slot) = self.custom_options.iter_mut().find(|(ek, _)| ek == &k) {
            slot.1 = clean_v;
        } else if self.custom_options.len() < 16 {
            self.custom_options.push((k, clean_v));
        }
    }

    pub fn to_pipe_line(&self) -> String {
        let safe_name = self.name.replace(['|', '\r', '\n'], " ");
        let c_hex = self
            .color_rgb
            .map(|v| format!("0x{:06X}", v & 0x00FF_FFFF))
            .unwrap_or_else(|| "none".to_string());
        let a_hex = self
            .accent_rgb
            .map(|v| format!("0x{:06X}", v & 0x00FF_FFFF))
            .unwrap_or_else(|| "none".to_string());
        let base = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.id.replace(['|', '\r', '\n'], ""),
            safe_name.trim(),
            if self.enabled { 1 } else { 0 },
            self.pos.0,
            self.pos.1,
            self.scale_pct.clamp(60, 180),
            self.opacity_pct.clamp(25, 100),
            c_hex,
            a_hex,
            if self.use_shadow { 1 } else { 0 },
        );
        if self.custom_options.is_empty() {
            base
        } else {
            let opts: Vec<String> = self
                .custom_options
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{}={}",
                        k.replace(['|', ';', '=', '\r', '\n'], ""),
                        v.replace(['|', ';', '=', '\r', '\n'], " ")
                    )
                })
                .collect();
            format!("{}|{}", base, opts.join(";"))
        }
    }

    pub fn from_pipe_line(raw: &str) -> Option<Self> {
        let parts: Vec<&str> = raw.split('|').collect();
        let id = parts.first()?.trim();
        if !crate::declarative_skin::is_safe_skin_id(id) {
            return None;
        }
        let name = parts
            .get(1)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(id);
        let mut out = Self::default_for(id, name);
        if let Some(v) = parts.get(2) {
            out.enabled = parse_bool(v);
        }
        if let (Some(xs), Some(ys)) = (parts.get(3), parts.get(4)) {
            if let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>()) {
                out.pos = (x.clamp(-300, 1500), y.clamp(-200, 950));
            }
        }
        if let Some(v) = parts.get(5) {
            if let Ok(sc) = v.trim().parse::<u16>() {
                out.scale_pct = sc.clamp(60, 180);
            }
        }
        if let Some(v) = parts.get(6) {
            if let Ok(op) = v.trim().parse::<u8>() {
                out.opacity_pct = op.clamp(25, 100);
            }
        }
        if let Some(v) = parts.get(7) {
            if !v.trim().eq_ignore_ascii_case("none") {
                out.color_rgb = parse_hex_rgb(v);
            }
        }
        if let Some(v) = parts.get(8) {
            if !v.trim().eq_ignore_ascii_case("none") {
                out.accent_rgb = parse_hex_rgb(v);
            }
        }
        if let Some(v) = parts.get(9) {
            out.use_shadow = parse_bool(v);
        }
        if let Some(v) = parts.get(10) {
            for pair in v.split(';') {
                if let Some((k, val)) = pair.split_once('=') {
                    let k = k.trim().to_ascii_lowercase();
                    if !k.is_empty() && out.custom_options.len() < 16 {
                        out.custom_options.push((k, val.trim().to_string()));
                    }
                }
            }
        }
        Some(out)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockLayoutKind {
    FishEyeShelf,
    MultiIslandBar,
    FullEdgeTaskbar,
    IndependentOrbs,
    InlineMorphRail,
    HudConsoleDeck,
}

impl DockLayoutKind {
    pub const ALL: [DockLayoutKind; 6] = [
        DockLayoutKind::FishEyeShelf,
        DockLayoutKind::MultiIslandBar,
        DockLayoutKind::FullEdgeTaskbar,
        DockLayoutKind::IndependentOrbs,
        DockLayoutKind::InlineMorphRail,
        DockLayoutKind::HudConsoleDeck,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DockLayoutKind::FishEyeShelf => "fisheye",
            DockLayoutKind::MultiIslandBar => "islands",
            DockLayoutKind::FullEdgeTaskbar => "fulledge",
            DockLayoutKind::IndependentOrbs => "orbs",
            DockLayoutKind::InlineMorphRail => "morph",
            DockLayoutKind::HudConsoleDeck => "hud",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DockLayoutKind::FishEyeShelf => "Fish-Eye Shelf",
            DockLayoutKind::MultiIslandBar => "Multi-Island",
            DockLayoutKind::FullEdgeTaskbar => "Full-Edge Bar",
            DockLayoutKind::IndependentOrbs => "Floating Orbs",
            DockLayoutKind::InlineMorphRail => "Inline Morph",
            DockLayoutKind::HudConsoleDeck => "HUD Console",
        }
    }

    pub fn from_opt_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fisheye" | "shelf" => Some(DockLayoutKind::FishEyeShelf),
            "islands" | "multi_island" => Some(DockLayoutKind::MultiIslandBar),
            "fulledge" | "full_edge" => Some(DockLayoutKind::FullEdgeTaskbar),
            "orbs" | "independent_orbs" => Some(DockLayoutKind::IndependentOrbs),
            "morph" | "inline_morph" => Some(DockLayoutKind::InlineMorphRail),
            "hud" | "hud_deck" => Some(DockLayoutKind::HudConsoleDeck),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockShelfShape {
    Pill,
    Chamfer,
    Tile,
    FloatingZero,
}

impl DockShelfShape {
    pub const ALL: [DockShelfShape; 4] = [
        DockShelfShape::Pill,
        DockShelfShape::Chamfer,
        DockShelfShape::Tile,
        DockShelfShape::FloatingZero,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DockShelfShape::Pill => "pill",
            DockShelfShape::Chamfer => "chamfer",
            DockShelfShape::Tile => "tile",
            DockShelfShape::FloatingZero => "zero",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DockShelfShape::Pill => "Rounded Pill",
            DockShelfShape::Chamfer => "Chamfer Tech",
            DockShelfShape::Tile => "Sharp Tile",
            DockShelfShape::FloatingZero => "Zero Shelf",
        }
    }

    pub fn from_opt_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pill" => Some(DockShelfShape::Pill),
            "chamfer" => Some(DockShelfShape::Chamfer),
            "tile" => Some(DockShelfShape::Tile),
            "zero" | "floating_zero" => Some(DockShelfShape::FloatingZero),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockIndicatorStyle {
    CircleDot,
    Diamond,
    PillBar,
    SquareStamp,
    PhosphorCaret,
    Star4,
    EmberSpark,
    GeometricMixed,
    AquaOrb,
}

impl DockIndicatorStyle {
    pub const ALL: [DockIndicatorStyle; 9] = [
        DockIndicatorStyle::CircleDot,
        DockIndicatorStyle::PillBar,
        DockIndicatorStyle::AquaOrb,
        DockIndicatorStyle::Diamond,
        DockIndicatorStyle::SquareStamp,
        DockIndicatorStyle::PhosphorCaret,
        DockIndicatorStyle::Star4,
        DockIndicatorStyle::EmberSpark,
        DockIndicatorStyle::GeometricMixed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DockIndicatorStyle::CircleDot => "circle",
            DockIndicatorStyle::Diamond => "diamond",
            DockIndicatorStyle::PillBar => "pill",
            DockIndicatorStyle::SquareStamp => "square",
            DockIndicatorStyle::PhosphorCaret => "caret",
            DockIndicatorStyle::Star4 => "star4",
            DockIndicatorStyle::EmberSpark => "ember",
            DockIndicatorStyle::GeometricMixed => "geo_mix",
            DockIndicatorStyle::AquaOrb => "aqua_orb",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DockIndicatorStyle::CircleDot => "Circle Dot",
            DockIndicatorStyle::Diamond => "Diamond",
            DockIndicatorStyle::PillBar => "Pill Bar",
            DockIndicatorStyle::SquareStamp => "Square Stamp",
            DockIndicatorStyle::PhosphorCaret => "CRT Caret",
            DockIndicatorStyle::Star4 => "4-Pt Star",
            DockIndicatorStyle::EmberSpark => "Ember Spark",
            DockIndicatorStyle::GeometricMixed => "Bauhaus Mix",
            DockIndicatorStyle::AquaOrb => "Aqua Orb",
        }
    }

    pub fn from_opt_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "circle" | "dot" => Some(DockIndicatorStyle::CircleDot),
            "diamond" => Some(DockIndicatorStyle::Diamond),
            "pill" => Some(DockIndicatorStyle::PillBar),
            "square" => Some(DockIndicatorStyle::SquareStamp),
            "caret" => Some(DockIndicatorStyle::PhosphorCaret),
            "star4" | "star" => Some(DockIndicatorStyle::Star4),
            "ember" => Some(DockIndicatorStyle::EmberSpark),
            "geo_mix" | "mixed" => Some(DockIndicatorStyle::GeometricMixed),
            "aqua_orb" | "orb" => Some(DockIndicatorStyle::AquaOrb),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockArtLayer {
    Quartz,
    CyberHud,
    IslandTelemetry,
    AquaReflect,
    GhostAura,
    AuroraSilk,
    SlateTiles,
    KumikoLattice,
    LiquidChrome,
    SakuraPetals,
    AstrolabeTicks,
    VaporGrid,
    PaperHalftone,
    BiolumTendrils,
    PhosphorCrt,
    PrismSpectral,
    ObsidianMagma,
    BauhausPrimary,
    StarfieldWarp,
    // 18 Realistic Materials, Water & Calm Art Layers
    BrushedTitanium,
    VacuumTubeHiFi,
    SwissGuilloche,
    SaddleLeather,
    CarbonWeave,
    CassetteDeck1984,
    CrystalWater,
    RainWindowGlass,
    OceanTideFoam,
    ZenCalmMist,
    TranquilKoiPond,
    ForestSunbeams,
    CarraraMarble,
    OiledWalnutWood,
    GlacierCrystalIce,
    WarmLinenDusk,
    AbyssalTrench,
    GoldenHourHorizon,
    // 3 Clean & Minimal Windhawk-inspired Glass & Frost Art Layers
    MacTahoeGlass,
    LiquidGlassRefract,
    CleanFrost,
    LuminosityBloom,
    // 3 Artisan Collector Luxury Art Layers
    TourbillonNoir,
    KyotoHinokiRail,
    OrbitalTelemetryDeck,
}

impl DockArtLayer {
    pub const ALL: [DockArtLayer; 44] = [
        DockArtLayer::MacTahoeGlass,
        DockArtLayer::TourbillonNoir,
        DockArtLayer::KyotoHinokiRail,
        DockArtLayer::OrbitalTelemetryDeck,
        DockArtLayer::LiquidGlassRefract,
        DockArtLayer::CleanFrost,
        DockArtLayer::LuminosityBloom,
        DockArtLayer::CrystalWater,
        DockArtLayer::RainWindowGlass,
        DockArtLayer::BrushedTitanium,
        DockArtLayer::OiledWalnutWood,
        DockArtLayer::AbyssalTrench,
        DockArtLayer::GlacierCrystalIce,
        DockArtLayer::SaddleLeather,
        DockArtLayer::ForestSunbeams,
        DockArtLayer::CarbonWeave,
        DockArtLayer::GoldenHourHorizon,
        DockArtLayer::ZenCalmMist,
        DockArtLayer::VacuumTubeHiFi,
        DockArtLayer::SwissGuilloche,
        DockArtLayer::CassetteDeck1984,
        DockArtLayer::OceanTideFoam,
        DockArtLayer::TranquilKoiPond,
        DockArtLayer::CarraraMarble,
        DockArtLayer::WarmLinenDusk,
        DockArtLayer::Quartz,
        DockArtLayer::CyberHud,
        DockArtLayer::IslandTelemetry,
        DockArtLayer::AquaReflect,
        DockArtLayer::GhostAura,
        DockArtLayer::AuroraSilk,
        DockArtLayer::SlateTiles,
        DockArtLayer::KumikoLattice,
        DockArtLayer::LiquidChrome,
        DockArtLayer::SakuraPetals,
        DockArtLayer::AstrolabeTicks,
        DockArtLayer::VaporGrid,
        DockArtLayer::PaperHalftone,
        DockArtLayer::BiolumTendrils,
        DockArtLayer::PhosphorCrt,
        DockArtLayer::PrismSpectral,
        DockArtLayer::ObsidianMagma,
        DockArtLayer::BauhausPrimary,
        DockArtLayer::StarfieldWarp,
    ];

    pub fn pbr_material(self) -> Option<crate::realistic_pbr::PbrMaterial> {
        use crate::realistic_pbr::PbrMaterial;
        match self {
            DockArtLayer::CrystalWater | DockArtLayer::OceanTideFoam | DockArtLayer::TranquilKoiPond => {
                Some(PbrMaterial::CalmOceanLagoon)
            }
            DockArtLayer::RainWindowGlass => Some(PbrMaterial::RainyWindowpane),
            DockArtLayer::BrushedTitanium | DockArtLayer::VacuumTubeHiFi | DockArtLayer::CassetteDeck1984 => {
                Some(PbrMaterial::BrushedTitanium)
            }
            DockArtLayer::OiledWalnutWood | DockArtLayer::SwissGuilloche => {
                Some(PbrMaterial::VintageWalnutBrass)
            }
            DockArtLayer::AbyssalTrench => Some(PbrMaterial::DeepAbyssalTrench),
            DockArtLayer::GlacierCrystalIce => Some(PbrMaterial::NordicGlacialIce),
            DockArtLayer::SaddleLeather => Some(PbrMaterial::ExecutiveLeatherLinen),
            DockArtLayer::ForestSunbeams | DockArtLayer::ZenCalmMist => {
                Some(PbrMaterial::AlpineForestMist)
            }
            DockArtLayer::CarbonWeave => Some(PbrMaterial::IndustrialCarbonSteel),
            DockArtLayer::GoldenHourHorizon => Some(PbrMaterial::GoldenHourHorizon),
            DockArtLayer::CarraraMarble => Some(PbrMaterial::CarraraMarbleGold),
            DockArtLayer::WarmLinenDusk => Some(PbrMaterial::WovenLinenCalm),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            DockArtLayer::Quartz => "quartz",
            DockArtLayer::CyberHud => "cyber_hud",
            DockArtLayer::IslandTelemetry => "island_tel",
            DockArtLayer::AquaReflect => "aqua",
            DockArtLayer::GhostAura => "ghost",
            DockArtLayer::AuroraSilk => "aurora",
            DockArtLayer::SlateTiles => "slate",
            DockArtLayer::KumikoLattice => "kumiko",
            DockArtLayer::LiquidChrome => "chrome",
            DockArtLayer::SakuraPetals => "sakura",
            DockArtLayer::AstrolabeTicks => "astrolabe",
            DockArtLayer::VaporGrid => "vapor",
            DockArtLayer::PaperHalftone => "paper",
            DockArtLayer::BiolumTendrils => "biolum",
            DockArtLayer::PhosphorCrt => "phosphor",
            DockArtLayer::PrismSpectral => "prism",
            DockArtLayer::ObsidianMagma => "magma",
            DockArtLayer::BauhausPrimary => "bauhaus",
            DockArtLayer::StarfieldWarp => "starfield",
            DockArtLayer::BrushedTitanium => "brushed_titanium",
            DockArtLayer::VacuumTubeHiFi => "vacuum_tube",
            DockArtLayer::SwissGuilloche => "swiss_guilloche",
            DockArtLayer::SaddleLeather => "saddle_leather",
            DockArtLayer::CarbonWeave => "carbon_weave",
            DockArtLayer::CassetteDeck1984 => "cassette_1984",
            DockArtLayer::CrystalWater => "crystal_water",
            DockArtLayer::RainWindowGlass => "rain_window",
            DockArtLayer::OceanTideFoam => "ocean_tide",
            DockArtLayer::ZenCalmMist => "zen_calm_mist",
            DockArtLayer::TranquilKoiPond => "koi_pond",
            DockArtLayer::ForestSunbeams => "forest_sunbeams",
            DockArtLayer::CarraraMarble => "carrara_marble",
            DockArtLayer::OiledWalnutWood => "oiled_walnut",
            DockArtLayer::GlacierCrystalIce => "glacier_ice",
            DockArtLayer::WarmLinenDusk => "warm_linen",
            DockArtLayer::AbyssalTrench => "abyssal_trench",
            DockArtLayer::GoldenHourHorizon => "golden_hour_horizon",
            DockArtLayer::MacTahoeGlass => "mac_tahoe_glass",
            DockArtLayer::LiquidGlassRefract => "liquid_glass_refract",
            DockArtLayer::CleanFrost => "clean_frost",
            DockArtLayer::LuminosityBloom => "luminosity_bloom",
            DockArtLayer::TourbillonNoir => "tourbillon_noir",
            DockArtLayer::KyotoHinokiRail => "kyoto_hinoki_rail",
            DockArtLayer::OrbitalTelemetryDeck => "orbital_telemetry_deck",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DockArtLayer::Quartz => "Quartz Sheen",
            DockArtLayer::CyberHud => "Cyber HUD Scan",
            DockArtLayer::IslandTelemetry => "Island Glint",
            DockArtLayer::AquaReflect => "Aqua Ripples",
            DockArtLayer::GhostAura => "Ghost Clear",
            DockArtLayer::AuroraSilk => "Aurora Silk",
            DockArtLayer::SlateTiles => "Brushed Slate",
            DockArtLayer::KumikoLattice => "Kumiko Wood",
            DockArtLayer::LiquidChrome => "Liquid Chrome",
            DockArtLayer::SakuraPetals => "Sakura Petals",
            DockArtLayer::AstrolabeTicks => "Brass Ticks",
            DockArtLayer::VaporGrid => "Outrun Grid",
            DockArtLayer::PaperHalftone => "Halftone Ink",
            DockArtLayer::BiolumTendrils => "Abyssal Glow",
            DockArtLayer::PhosphorCrt => "CRT Scanlines",
            DockArtLayer::PrismSpectral => "Prism Facet",
            DockArtLayer::ObsidianMagma => "Magma Embers",
            DockArtLayer::BauhausPrimary => "Bauhaus Blocks",
            DockArtLayer::StarfieldWarp => "Warp Stars",
            DockArtLayer::BrushedTitanium => "Brushed Titanium",
            DockArtLayer::VacuumTubeHiFi => "Vacuum Tube Glow",
            DockArtLayer::SwissGuilloche => "Swiss Guilloche",
            DockArtLayer::SaddleLeather => "Saddle Leather",
            DockArtLayer::CarbonWeave => "Carbon 2x2 Weave",
            DockArtLayer::CassetteDeck1984 => "1984 Tape Reels",
            DockArtLayer::CrystalWater => "Crystal Water",
            DockArtLayer::RainWindowGlass => "Rainy Glass",
            DockArtLayer::OceanTideFoam => "Ocean Tide Foam",
            DockArtLayer::ZenCalmMist => "Zen Calm Mist",
            DockArtLayer::TranquilKoiPond => "Tranquil Koi",
            DockArtLayer::ForestSunbeams => "Forest Sunbeams",
            DockArtLayer::CarraraMarble => "Carrara Marble",
            DockArtLayer::OiledWalnutWood => "Oiled Walnut",
            DockArtLayer::GlacierCrystalIce => "Glacier Ice",
            DockArtLayer::WarmLinenDusk => "Warm Linen",
            DockArtLayer::AbyssalTrench => "Abyssal Trench",
            DockArtLayer::GoldenHourHorizon => "Golden Horizon",
            DockArtLayer::MacTahoeGlass => "Refractive Liquid Glass",
            DockArtLayer::LiquidGlassRefract => "Liquid Glass",
            DockArtLayer::CleanFrost => "Clean Frost",
            DockArtLayer::LuminosityBloom => "Luminosity Glow",
            DockArtLayer::TourbillonNoir => "Tourbillon Filigree",
            DockArtLayer::KyotoHinokiRail => "Kyoto Hinoki Inlay",
            DockArtLayer::OrbitalTelemetryDeck => "Orbital Stealth HUD",
        }
    }

    pub fn from_opt_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "quartz" => Some(DockArtLayer::Quartz),
            "cyber_hud" | "cyber" => Some(DockArtLayer::CyberHud),
            "island_tel" | "island" => Some(DockArtLayer::IslandTelemetry),
            "aqua" => Some(DockArtLayer::AquaReflect),
            "ghost" => Some(DockArtLayer::GhostAura),
            "aurora" => Some(DockArtLayer::AuroraSilk),
            "slate" => Some(DockArtLayer::SlateTiles),
            "kumiko" => Some(DockArtLayer::KumikoLattice),
            "chrome" => Some(DockArtLayer::LiquidChrome),
            "sakura" => Some(DockArtLayer::SakuraPetals),
            "astrolabe" => Some(DockArtLayer::AstrolabeTicks),
            "vapor" => Some(DockArtLayer::VaporGrid),
            "paper" => Some(DockArtLayer::PaperHalftone),
            "biolum" => Some(DockArtLayer::BiolumTendrils),
            "phosphor" | "crt" => Some(DockArtLayer::PhosphorCrt),
            "prism" => Some(DockArtLayer::PrismSpectral),
            "magma" | "obsidian" => Some(DockArtLayer::ObsidianMagma),
            "bauhaus" => Some(DockArtLayer::BauhausPrimary),
            "starfield" | "stars" => Some(DockArtLayer::StarfieldWarp),
            "brushed_titanium" | "titanium" => Some(DockArtLayer::BrushedTitanium),
            "vacuum_tube" | "tube" => Some(DockArtLayer::VacuumTubeHiFi),
            "swiss_guilloche" | "guilloche" => Some(DockArtLayer::SwissGuilloche),
            "saddle_leather" | "leather" => Some(DockArtLayer::SaddleLeather),
            "carbon_weave" | "carbon" => Some(DockArtLayer::CarbonWeave),
            "cassette_1984" | "cassette" => Some(DockArtLayer::CassetteDeck1984),
            "crystal_water" | "water" => Some(DockArtLayer::CrystalWater),
            "rain_window" | "rain" => Some(DockArtLayer::RainWindowGlass),
            "ocean_tide" | "ocean" => Some(DockArtLayer::OceanTideFoam),
            "zen_calm_mist" | "zen_mist" => Some(DockArtLayer::ZenCalmMist),
            "koi_pond" | "koi" => Some(DockArtLayer::TranquilKoiPond),
            "forest_sunbeams" | "forest" => Some(DockArtLayer::ForestSunbeams),
            "carrara_marble" | "marble" => Some(DockArtLayer::CarraraMarble),
            "oiled_walnut" | "walnut" => Some(DockArtLayer::OiledWalnutWood),
            "glacier_ice" | "glacier" => Some(DockArtLayer::GlacierCrystalIce),
            "warm_linen" | "linen" => Some(DockArtLayer::WarmLinenDusk),
            "abyssal_trench" => Some(DockArtLayer::AbyssalTrench),
            "golden_hour_horizon" | "golden_hour" => Some(DockArtLayer::GoldenHourHorizon),
            "mac_tahoe_glass" | "tahoe_glass" | "macos_glass" => Some(DockArtLayer::MacTahoeGlass),
            "liquid_glass_refract" | "liquid_glass" => Some(DockArtLayer::LiquidGlassRefract),
            "clean_frost" => Some(DockArtLayer::CleanFrost),
            "luminosity_bloom" | "luminosity" => Some(DockArtLayer::LuminosityBloom),
            "tourbillon_noir" | "tourbillon" => Some(DockArtLayer::TourbillonNoir),
            "kyoto_hinoki_rail" | "kyoto_hinoki" => Some(DockArtLayer::KyotoHinokiRail),
            "orbital_telemetry_deck" | "orbital_hud" => Some(DockArtLayer::OrbitalTelemetryDeck),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockSlotCardStyle {
    InheritTheme,
    MatchDockIcons,
    GlassPill,
    ChamferOctagon,
    FloatingOrb,
    FlatTile,
    MinimalNone,
}

impl DockSlotCardStyle {
    pub const ALL: [DockSlotCardStyle; 7] = [
        DockSlotCardStyle::InheritTheme,
        DockSlotCardStyle::MatchDockIcons,
        DockSlotCardStyle::GlassPill,
        DockSlotCardStyle::ChamferOctagon,
        DockSlotCardStyle::FloatingOrb,
        DockSlotCardStyle::FlatTile,
        DockSlotCardStyle::MinimalNone,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DockSlotCardStyle::InheritTheme => "inherit",
            DockSlotCardStyle::MatchDockIcons => "dock_match",
            DockSlotCardStyle::GlassPill => "glass_pill",
            DockSlotCardStyle::ChamferOctagon => "chamfer_oct",
            DockSlotCardStyle::FloatingOrb => "floating_orb",
            DockSlotCardStyle::FlatTile => "flat_tile",
            DockSlotCardStyle::MinimalNone => "minimal_none",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DockSlotCardStyle::InheritTheme => "Theme Default",
            DockSlotCardStyle::MatchDockIcons => "Match Dock Icons",
            DockSlotCardStyle::GlassPill => "Glass Pill",
            DockSlotCardStyle::ChamferOctagon => "Chamfer Octagon",
            DockSlotCardStyle::FloatingOrb => "Floating Orb",
            DockSlotCardStyle::FlatTile => "Flat Tile",
            DockSlotCardStyle::MinimalNone => "Minimal (No Card)",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "dock_match" | "match_dock" | "dock_icons" | "split_match" => {
                DockSlotCardStyle::MatchDockIcons
            }
            "glass_pill" | "pill" => DockSlotCardStyle::GlassPill,
            "chamfer_oct" | "chamfer" => DockSlotCardStyle::ChamferOctagon,
            "floating_orb" | "orb" => DockSlotCardStyle::FloatingOrb,
            "flat_tile" | "tile" => DockSlotCardStyle::FlatTile,
            "minimal_none" | "none" | "minimal" => DockSlotCardStyle::MinimalNone,
            _ => DockSlotCardStyle::InheritTheme,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockRunningLabelMode {
    InheritTheme,
    IconOnly,
    ActiveAppOnly,
    AllRunningApps,
    HoverExpandMorph,
}

impl DockRunningLabelMode {
    pub const ALL: [DockRunningLabelMode; 5] = [
        DockRunningLabelMode::InheritTheme,
        DockRunningLabelMode::IconOnly,
        DockRunningLabelMode::ActiveAppOnly,
        DockRunningLabelMode::AllRunningApps,
        DockRunningLabelMode::HoverExpandMorph,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DockRunningLabelMode::InheritTheme => "inherit",
            DockRunningLabelMode::IconOnly => "icon_only",
            DockRunningLabelMode::ActiveAppOnly => "active_only",
            DockRunningLabelMode::AllRunningApps => "all_running",
            DockRunningLabelMode::HoverExpandMorph => "hover_morph",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DockRunningLabelMode::InheritTheme => "Theme Default",
            DockRunningLabelMode::IconOnly => "Icons Only",
            DockRunningLabelMode::ActiveAppOnly => "Active Window Title",
            DockRunningLabelMode::AllRunningApps => "All Window Titles",
            DockRunningLabelMode::HoverExpandMorph => "Expand Title on Hover",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "icon_only" | "icons" => DockRunningLabelMode::IconOnly,
            "active_only" | "active" => DockRunningLabelMode::ActiveAppOnly,
            "all_running" | "all" => DockRunningLabelMode::AllRunningApps,
            "hover_morph" | "morph" => DockRunningLabelMode::HoverExpandMorph,
            _ => DockRunningLabelMode::InheritTheme,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockDividerStyle {
    InheritTheme,
    ThinLine,
    CyberNotch,
    GlowingDiamond,
    BlankGap,
}

impl DockDividerStyle {
    pub const ALL: [DockDividerStyle; 5] = [
        DockDividerStyle::InheritTheme,
        DockDividerStyle::ThinLine,
        DockDividerStyle::CyberNotch,
        DockDividerStyle::GlowingDiamond,
        DockDividerStyle::BlankGap,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DockDividerStyle::InheritTheme => "inherit",
            DockDividerStyle::ThinLine => "thin_line",
            DockDividerStyle::CyberNotch => "cyber_notch",
            DockDividerStyle::GlowingDiamond => "glow_diamond",
            DockDividerStyle::BlankGap => "blank_gap",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DockDividerStyle::InheritTheme => "Theme Default",
            DockDividerStyle::ThinLine => "Vertical Line",
            DockDividerStyle::CyberNotch => "Cyber Brackets",
            DockDividerStyle::GlowingDiamond => "Glowing Diamond",
            DockDividerStyle::BlankGap => "Clean Space Gap",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "thin_line" | "line" => DockDividerStyle::ThinLine,
            "cyber_notch" | "cyber" => DockDividerStyle::CyberNotch,
            "glow_diamond" | "diamond" => DockDividerStyle::GlowingDiamond,
            "blank_gap" | "gap" => DockDividerStyle::BlankGap,
            _ => DockDividerStyle::InheritTheme,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockClockEngine {
    InheritTheme,
    StackedDigital,
    SingleLinePill,
    NixieTubeGlow,
    AnalogChronograph,
    TerminalMatrix,
    BinaryMatrix,
}

impl DockClockEngine {
    pub const ALL: [DockClockEngine; 7] = [
        DockClockEngine::InheritTheme,
        DockClockEngine::StackedDigital,
        DockClockEngine::SingleLinePill,
        DockClockEngine::NixieTubeGlow,
        DockClockEngine::AnalogChronograph,
        DockClockEngine::TerminalMatrix,
        DockClockEngine::BinaryMatrix,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DockClockEngine::InheritTheme => "inherit",
            DockClockEngine::StackedDigital => "stacked",
            DockClockEngine::SingleLinePill => "single_line",
            DockClockEngine::NixieTubeGlow => "nixie",
            DockClockEngine::AnalogChronograph => "analog_chrono",
            DockClockEngine::TerminalMatrix => "terminal",
            DockClockEngine::BinaryMatrix => "binary",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DockClockEngine::InheritTheme => "Theme Default",
            DockClockEngine::StackedDigital => "Stacked Digital",
            DockClockEngine::SingleLinePill => "Single-Line Pill",
            DockClockEngine::NixieTubeGlow => "Nixie Cathode Tube",
            DockClockEngine::AnalogChronograph => "Analog Chronograph",
            DockClockEngine::TerminalMatrix => "Terminal CRT",
            DockClockEngine::BinaryMatrix => "Binary BCD Matrix",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "stacked" | "digital" => DockClockEngine::StackedDigital,
            "single_line" | "inline" => DockClockEngine::SingleLinePill,
            "nixie" | "nixie_tube" => DockClockEngine::NixieTubeGlow,
            "analog_chrono" | "analog" | "chrono" => DockClockEngine::AnalogChronograph,
            "terminal" | "crt" => DockClockEngine::TerminalMatrix,
            "binary" | "bcd" => DockClockEngine::BinaryMatrix,
            _ => DockClockEngine::InheritTheme,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockClockWheelAction {
    AdjustVolume,
    CycleTimezoneOffset,
    None,
}

impl DockClockWheelAction {
    pub const ALL: [DockClockWheelAction; 3] = [
        DockClockWheelAction::AdjustVolume,
        DockClockWheelAction::CycleTimezoneOffset,
        DockClockWheelAction::None,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DockClockWheelAction::AdjustVolume => "volume",
            DockClockWheelAction::CycleTimezoneOffset => "timezone",
            DockClockWheelAction::None => "none",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DockClockWheelAction::AdjustVolume => "Scroll: System Volume",
            DockClockWheelAction::CycleTimezoneOffset => "Scroll: World Timezone",
            DockClockWheelAction::None => "Scroll: Off",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "timezone" | "tz" => DockClockWheelAction::CycleTimezoneOffset,
            "none" | "off" => DockClockWheelAction::None,
            _ => DockClockWheelAction::AdjustVolume,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrayAudioMeterStyle {
    SpeakerGlyph,
    LiveVuEqualizer,
    VolumePercentText,
    RadialArc,
}

impl TrayAudioMeterStyle {
    pub const ALL: [TrayAudioMeterStyle; 4] = [
        TrayAudioMeterStyle::SpeakerGlyph,
        TrayAudioMeterStyle::LiveVuEqualizer,
        TrayAudioMeterStyle::VolumePercentText,
        TrayAudioMeterStyle::RadialArc,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TrayAudioMeterStyle::SpeakerGlyph => "speaker",
            TrayAudioMeterStyle::LiveVuEqualizer => "live_vu",
            TrayAudioMeterStyle::VolumePercentText => "pct_text",
            TrayAudioMeterStyle::RadialArc => "radial_arc",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TrayAudioMeterStyle::SpeakerGlyph => "Speaker Wave",
            TrayAudioMeterStyle::LiveVuEqualizer => "Live 4-Bar VU EQ",
            TrayAudioMeterStyle::VolumePercentText => "Volume % Readout",
            TrayAudioMeterStyle::RadialArc => "Radial Dial Arc",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "live_vu" | "vu" | "eq" => TrayAudioMeterStyle::LiveVuEqualizer,
            "pct_text" | "pct" => TrayAudioMeterStyle::VolumePercentText,
            "radial_arc" | "arc" => TrayAudioMeterStyle::RadialArc,
            _ => TrayAudioMeterStyle::SpeakerGlyph,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrayBatteryMeterStyle {
    HorizontalCell,
    RadialRingGauge,
    PercentOnly,
    Hidden,
}

impl TrayBatteryMeterStyle {
    pub const ALL: [TrayBatteryMeterStyle; 4] = [
        TrayBatteryMeterStyle::HorizontalCell,
        TrayBatteryMeterStyle::RadialRingGauge,
        TrayBatteryMeterStyle::PercentOnly,
        TrayBatteryMeterStyle::Hidden,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TrayBatteryMeterStyle::HorizontalCell => "cell",
            TrayBatteryMeterStyle::RadialRingGauge => "ring",
            TrayBatteryMeterStyle::PercentOnly => "pct",
            TrayBatteryMeterStyle::Hidden => "hidden",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TrayBatteryMeterStyle::HorizontalCell => "Battery Cell",
            TrayBatteryMeterStyle::RadialRingGauge => "Radial Ring Gauge",
            TrayBatteryMeterStyle::PercentOnly => "Percentage Text",
            TrayBatteryMeterStyle::Hidden => "Hidden",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "ring" | "radial" => TrayBatteryMeterStyle::RadialRingGauge,
            "pct" | "percent" => TrayBatteryMeterStyle::PercentOnly,
            "hidden" | "off" => TrayBatteryMeterStyle::Hidden,
            _ => TrayBatteryMeterStyle::HorizontalCell,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrayNetMeterStyle {
    SignalBars,
    LiveThroughputText,
    MinimalDot,
    Hidden,
}

impl TrayNetMeterStyle {
    pub const ALL: [TrayNetMeterStyle; 4] = [
        TrayNetMeterStyle::SignalBars,
        TrayNetMeterStyle::LiveThroughputText,
        TrayNetMeterStyle::MinimalDot,
        TrayNetMeterStyle::Hidden,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TrayNetMeterStyle::SignalBars => "bars",
            TrayNetMeterStyle::LiveThroughputText => "speed",
            TrayNetMeterStyle::MinimalDot => "dot",
            TrayNetMeterStyle::Hidden => "hidden",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TrayNetMeterStyle::SignalBars => "Signal Bars",
            TrayNetMeterStyle::LiveThroughputText => "Live Telemetry Tag",
            TrayNetMeterStyle::MinimalDot => "Status Beacon",
            TrayNetMeterStyle::Hidden => "Hidden",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "speed" | "throughput" => TrayNetMeterStyle::LiveThroughputText,
            "dot" | "beacon" => TrayNetMeterStyle::MinimalDot,
            "hidden" | "off" => TrayNetMeterStyle::Hidden,
            _ => TrayNetMeterStyle::SignalBars,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HudWingMode {
    InheritTheme,
    AlwaysEnabled,
    Hidden,
}

impl HudWingMode {
    pub const ALL: [HudWingMode; 3] = [
        HudWingMode::InheritTheme,
        HudWingMode::AlwaysEnabled,
        HudWingMode::Hidden,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            HudWingMode::InheritTheme => "inherit",
            HudWingMode::AlwaysEnabled => "always",
            HudWingMode::Hidden => "hidden",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HudWingMode::InheritTheme => "Theme Default",
            HudWingMode::AlwaysEnabled => "Always Show Wing",
            HudWingMode::Hidden => "Hide HUD Wing",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "always" | "enabled" | "show" => HudWingMode::AlwaysEnabled,
            "hidden" | "hide" | "off" => HudWingMode::Hidden,
            _ => HudWingMode::InheritTheme,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HudWingShape {
    InheritTheme,
    ChamferTech,
    RoundedCapsule,
    MinimalUnderline,
}

impl HudWingShape {
    pub const ALL: [HudWingShape; 4] = [
        HudWingShape::InheritTheme,
        HudWingShape::ChamferTech,
        HudWingShape::RoundedCapsule,
        HudWingShape::MinimalUnderline,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            HudWingShape::InheritTheme => "inherit",
            HudWingShape::ChamferTech => "chamfer",
            HudWingShape::RoundedCapsule => "capsule",
            HudWingShape::MinimalUnderline => "underline",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HudWingShape::InheritTheme => "Theme Default",
            HudWingShape::ChamferTech => "Chamfered Cockpit",
            HudWingShape::RoundedCapsule => "Rounded Glass Pill",
            HudWingShape::MinimalUnderline => "Minimal Neon Bar",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "chamfer" | "tech" => HudWingShape::ChamferTech,
            "capsule" | "pill" => HudWingShape::RoundedCapsule,
            "underline" | "minimal" => HudWingShape::MinimalUnderline,
            _ => HudWingShape::InheritTheme,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HudTelemetryContent {
    ActiveWindowTitle,
    TitleAndCpuRam,
    TitleAndMediaTrack,
}

impl HudTelemetryContent {
    pub const ALL: [HudTelemetryContent; 3] = [
        HudTelemetryContent::ActiveWindowTitle,
        HudTelemetryContent::TitleAndCpuRam,
        HudTelemetryContent::TitleAndMediaTrack,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            HudTelemetryContent::ActiveWindowTitle => "title",
            HudTelemetryContent::TitleAndCpuRam => "cpu_ram",
            HudTelemetryContent::TitleAndMediaTrack => "media",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HudTelemetryContent::ActiveWindowTitle => "Active Window Title",
            HudTelemetryContent::TitleAndCpuRam => "Title + Live CPU & RAM",
            HudTelemetryContent::TitleAndMediaTrack => "Title + Now Playing Track",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "cpu_ram" | "vitals" => HudTelemetryContent::TitleAndCpuRam,
            "media" | "music" => HudTelemetryContent::TitleAndMediaTrack,
            _ => HudTelemetryContent::ActiveWindowTitle,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StartBadgeStyle {
    InheritTheme,
    Windows11Grid,
    CyberHexCore,
    TerminalPrompt,
    AquaOrb,
}

impl StartBadgeStyle {
    pub const ALL: [StartBadgeStyle; 5] = [
        StartBadgeStyle::InheritTheme,
        StartBadgeStyle::Windows11Grid,
        StartBadgeStyle::CyberHexCore,
        StartBadgeStyle::TerminalPrompt,
        StartBadgeStyle::AquaOrb,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            StartBadgeStyle::InheritTheme => "inherit",
            StartBadgeStyle::Windows11Grid => "win11",
            StartBadgeStyle::CyberHexCore => "cyber_hex",
            StartBadgeStyle::TerminalPrompt => "terminal",
            StartBadgeStyle::AquaOrb => "aqua_orb",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StartBadgeStyle::InheritTheme => "Theme Default",
            StartBadgeStyle::Windows11Grid => "Windows 11 Grid",
            StartBadgeStyle::CyberHexCore => "Cyber Hex Core",
            StartBadgeStyle::TerminalPrompt => "Terminal [>_]",
            StartBadgeStyle::AquaOrb => "Crystal Orb",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "win11" | "grid" => StartBadgeStyle::Windows11Grid,
            "cyber_hex" | "hex" => StartBadgeStyle::CyberHexCore,
            "terminal" | "prompt" => StartBadgeStyle::TerminalPrompt,
            "aqua_orb" | "orb" => StartBadgeStyle::AquaOrb,
            _ => StartBadgeStyle::InheritTheme,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskbarWidgetTab {
    ShelfFrame,
    AppDock,
    Clock,
    SystemTray,
    HudWing,
    Utilities,
}

impl TaskbarWidgetTab {
    pub fn label(self) -> &'static str {
        match self {
            TaskbarWidgetTab::ShelfFrame => "Shelf & Frame",
            TaskbarWidgetTab::AppDock => "App Dock",
            TaskbarWidgetTab::Clock => "Clock",
            TaskbarWidgetTab::SystemTray => "System Tray",
            TaskbarWidgetTab::HudWing => "HUD Wing",
            TaskbarWidgetTab::Utilities => "Utilities",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DockShelfFrameConfig {
    pub theme_override: Option<TaskbarTheme>,
    pub layout_override: Option<DockLayoutKind>,
    pub shape_override: Option<DockShelfShape>,
    pub art_override: Option<DockArtLayer>,
    pub glass_alpha_pct: u8,
    pub rim_alpha_pct: u8,
    /// Padding between icons and the outer dock pill/shelf frame (`0..=20 px`, default `4`).
    pub frame_pad_px: u8,
    /// Spacing gap between adjacent dock icons (`0..=24 px`, default `5`).
    pub icon_gap_px: u8,
    /// Screen edge elevation offset (`0..=32 px`, default `6`).
    pub edge_margin_px: u8,
    /// Optional custom RGB background tint for the main dock shelf / frame.
    pub custom_bg_rgb: Option<u32>,
    pub show_plate: bool,
    pub show_rim: bool,
    pub show_art: bool,
}

impl Default for DockShelfFrameConfig {
    fn default() -> Self {
        Self {
            theme_override: None,
            layout_override: None,
            shape_override: None,
            art_override: None,
            glass_alpha_pct: 100,
            rim_alpha_pct: 100,
            frame_pad_px: 4,
            icon_gap_px: 5,
            edge_margin_px: 6,
            custom_bg_rgb: None,
            show_plate: true,
            show_rim: true,
            show_art: true,
        }
    }
}

impl DockShelfFrameConfig {
    #[inline]
    pub fn is_all_elements_off(&self) -> bool {
        !self.show_plate && !self.show_rim && !self.show_art
    }
}

pub const MAX_PINNED_APPS: usize = 32;
pub const MAX_DOCK_CUSTOM_ICONS: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DockAppWidgetConfig {
    pub theme_override: Option<TaskbarTheme>,
    pub card_style: DockSlotCardStyle,
    pub indicator_override: Option<DockIndicatorStyle>,
    pub divider_style: DockDividerStyle,
    pub label_mode: DockRunningLabelMode,
    /// Inline app name font size on themed taskbars/docks (`10..=20 px`, default `12`).
    pub label_font_size_px: u8,
    pub per_app_brand_glow: bool,
    pub custom_glow_rgb: Option<u32>,
    /// Inner icon inset inside slot tile/keycap (`0..=22%`, default `7`).
    pub icon_inset_pct: u8,
    /// Optional custom RGB background tint for individual app slot cards/tiles.
    pub custom_card_bg_rgb: Option<u32>,
    /// Optional custom RGB font color for dock app names & tooltips.
    pub custom_font_rgb: Option<u32>,
    pub show_window_count_badge: bool,
    pub middle_click_action: u8,
    pub wheel_action: u8,
    /// Opacity of the per-icon box / keycap / tile card (`0..=100`, `0` = completely transparent, default `100`).
    pub card_opacity_pct: u8,
    pub show_icons: bool,
    pub show_cards: bool,
    pub show_indicators: bool,
    pub show_separators: bool,
}

impl Default for DockAppWidgetConfig {
    fn default() -> Self {
        Self {
            theme_override: None,
            card_style: DockSlotCardStyle::InheritTheme,
            indicator_override: None,
            divider_style: DockDividerStyle::InheritTheme,
            label_mode: DockRunningLabelMode::InheritTheme,
            label_font_size_px: 12,
            per_app_brand_glow: false,
            custom_glow_rgb: None,
            icon_inset_pct: 7,
            custom_card_bg_rgb: None,
            custom_font_rgb: None,
            show_window_count_badge: false,
            middle_click_action: 0,
            wheel_action: 0,
            card_opacity_pct: 100,
            show_icons: true,
            show_cards: true,
            show_indicators: true,
            show_separators: true,
        }
    }
}

impl DockAppWidgetConfig {
    #[inline]
    pub fn is_all_elements_off(&self) -> bool {
        !self.show_icons && !self.show_cards && !self.show_indicators && !self.show_separators
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DockClockWidgetConfig {
    pub theme_override: Option<TaskbarTheme>,
    pub engine: DockClockEngine,
    pub card_style: DockSlotCardStyle,
    pub use_24h: Option<bool>,
    pub show_time: bool,
    pub show_seconds: bool,
    pub show_date: bool,
    pub show_weekday: bool,
    pub custom_accent_rgb: Option<u32>,
    pub custom_text_rgb: Option<u32>,
    /// Optional custom RGB background pill behind the dock clock module.
    pub custom_bg_rgb: Option<u32>,
    pub font_scale_pct: u8,
    pub tz_offset_half_hours: i8,
    pub wheel_action: DockClockWheelAction,
}

impl Default for DockClockWidgetConfig {
    fn default() -> Self {
        Self {
            theme_override: None,
            engine: DockClockEngine::InheritTheme,
            card_style: DockSlotCardStyle::InheritTheme,
            use_24h: None,
            show_time: true,
            show_seconds: false,
            show_date: true,
            show_weekday: true,
            custom_accent_rgb: None,
            custom_text_rgb: None,
            custom_bg_rgb: None,
            font_scale_pct: 100,
            tz_offset_half_hours: 0,
            wheel_action: DockClockWheelAction::AdjustVolume,
        }
    }
}

impl DockClockWidgetConfig {
    #[inline]
    pub fn is_all_elements_off(&self) -> bool {
        !self.show_time && !self.show_date
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DockTrayWidgetConfig {
    pub theme_override: Option<TaskbarTheme>,
    pub card_style: DockSlotCardStyle,
    pub audio_style: TrayAudioMeterStyle,
    pub battery_style: TrayBatteryMeterStyle,
    pub net_style: TrayNetMeterStyle,
    pub show_osd_on_scroll: bool,
    pub wheel_step_pct: u8,
    pub custom_accent_rgb: Option<u32>,
    /// Optional custom RGB background pill behind right-side system tray icons (Wi-Fi, Volume, Battery, `^`).
    pub custom_bg_rgb: Option<u32>,
    /// Optional custom RGB foreground color for right-side system tray icons.
    pub custom_icon_rgb: Option<u32>,
    pub show_hidden_chevron: bool,
    pub show_net: bool,
    pub show_audio: bool,
    pub show_battery: bool,
    pub show_emoji: bool,
    pub show_input: bool,
}

impl Default for DockTrayWidgetConfig {
    fn default() -> Self {
        Self {
            theme_override: None,
            card_style: DockSlotCardStyle::InheritTheme,
            audio_style: TrayAudioMeterStyle::SpeakerGlyph,
            battery_style: TrayBatteryMeterStyle::HorizontalCell,
            net_style: TrayNetMeterStyle::SignalBars,
            show_osd_on_scroll: true,
            wheel_step_pct: 2,
            custom_accent_rgb: None,
            custom_bg_rgb: None,
            custom_icon_rgb: None,
            show_hidden_chevron: true,
            show_net: true,
            show_audio: true,
            show_battery: true,
            show_emoji: true,
            show_input: true,
        }
    }
}

impl DockTrayWidgetConfig {
    #[inline]
    pub fn eff_show_net(&self) -> bool {
        self.show_net && self.net_style != TrayNetMeterStyle::Hidden
    }

    #[inline]
    pub fn eff_show_audio(&self) -> bool {
        self.show_audio
    }

    #[inline]
    pub fn eff_show_battery(&self) -> bool {
        self.show_battery && self.battery_style != TrayBatteryMeterStyle::Hidden
    }

    #[inline]
    pub fn is_status_icons_any_on(&self) -> bool {
        self.eff_show_net() || self.eff_show_audio() || self.eff_show_battery()
    }

    pub fn set_status_icons_on(&mut self, on: bool) {
        self.show_net = on;
        self.show_audio = on;
        self.show_battery = on;
        if on {
            if self.net_style == TrayNetMeterStyle::Hidden {
                self.net_style = TrayNetMeterStyle::SignalBars;
            }
            if self.battery_style == TrayBatteryMeterStyle::Hidden {
                self.battery_style = TrayBatteryMeterStyle::HorizontalCell;
            }
        }
    }

    #[inline]
    pub fn is_all_elements_off(&self) -> bool {
        !self.eff_show_net()
            && !self.eff_show_audio()
            && !self.eff_show_battery()
            && !self.show_emoji
            && !self.show_input
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DockHudWidgetConfig {
    pub mode: HudWingMode,
    pub theme_override: Option<TaskbarTheme>,
    pub shape: HudWingShape,
    pub content: HudTelemetryContent,
    pub custom_prefix: String,
    pub width_pct: u8,
    pub plate_alpha_pct: u8,
    pub marquee_ticker: bool,
    pub show_telemetry: bool,
    pub show_active_app: bool,
}

impl Default for DockHudWidgetConfig {
    fn default() -> Self {
        Self {
            mode: HudWingMode::InheritTheme,
            theme_override: None,
            shape: HudWingShape::InheritTheme,
            content: HudTelemetryContent::ActiveWindowTitle,
            custom_prefix: String::new(),
            width_pct: 66,
            plate_alpha_pct: 97,
            marquee_ticker: false,
            show_telemetry: true,
            show_active_app: true,
        }
    }
}

impl DockHudWidgetConfig {
    #[inline]
    pub fn is_all_elements_off(&self) -> bool {
        !self.show_telemetry && !self.show_active_app
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DockUtilityWidgetConfig {
    pub theme_override: Option<TaskbarTheme>,
    pub start_style: StartBadgeStyle,
    pub custom_bg_rgb: Option<u32>,
    pub custom_icon_rgb: Option<u32>,
    pub show_start: bool,
    pub show_search: bool,
    pub show_taskview: bool,
    pub show_trash: bool,
    pub show_studio: bool,
    pub show_desktop_sliver: bool,
}

impl Default for DockUtilityWidgetConfig {
    fn default() -> Self {
        Self {
            theme_override: None,
            start_style: StartBadgeStyle::InheritTheme,
            custom_bg_rgb: None,
            custom_icon_rgb: None,
            show_start: true,
            show_search: true,
            show_taskview: true,
            show_trash: true,
            show_studio: true,
            show_desktop_sliver: true,
        }
    }
}

impl DockUtilityWidgetConfig {
    #[inline]
    pub fn is_all_elements_off(&self) -> bool {
        !self.show_start
            && !self.show_search
            && !self.show_taskview
            && !self.show_trash
            && !self.show_studio
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            active_suite: String::new(),
            taskbar_enabled: true,
            mode: TaskbarMode::AlwaysVisible,
            tb_theme: TaskbarTheme::AutumnCrystal,
            pill_mode: PillMode::SplitPills,
            surface_mode: SurfaceMode::ClearTint,
            tint_alpha: 105,
            amber_border: true,
            corner_radius: 20,
            tb_viz_style: TaskbarVizStyle::Off,
            tb_viz_opacity: 80,
            tb_viz_mirror: false,
            tb_viz_color_mode: VizColorMode::ThemeNative,
            tb_viz_accent_rgb: 0x00E8FF,
            tb_hover_react: true,
            tb_ambient_anim: true,
            tb_show_backdrop: true,
            tb_show_rim: true,
            tb_show_fx: true,
            viz_eco_fps: false,
            anim_fps: AppConfig::DEFAULT_ANIM_FPS,
            performance_mode: PerformanceMode::Balanced,
            dt_hover_fx: TaskbarVizStyle::Off,
            apps_hover_fx: TaskbarVizStyle::Off,
            vitals_hover_fx: TaskbarVizStyle::Off,
            music_hover_fx: TaskbarVizStyle::Off,
            cc_hover_fx: TaskbarVizStyle::Off,
            widgets_enabled: true,
            widgets_locked: false,
            widgets_monitor_idx: 0,
            secondary_display_enabled: true,
            studio_theme: StudioTheme::WarmDark,
            studio_scale_pct: 100,
            studio_font_scale_pct: 100,
            app_language: crate::i18n::AppLanguage::Auto,
            widgets_24h: false,
            widgets_hover_react: true,
            widgets_live_material: true,
            show_datetime: true,
            show_apps: false,
            show_vitals: false,
            show_music: false,
            show_cc: false,

            dt_x: 68,
            dt_y: 42,
            apps_x: 68,
            apps_y: 198,
            vitals_x: 810,
            vitals_y: 502,
            music_x: 804,
            music_y: 42,
            cc_x: 828,
            cc_y: 178,

            dt_scale_pct: 100,
            dt_show_plate: true,
            dt_show_clock: true,
            dt_glass_alpha: 52,
            dt_rim_alpha: 115,
            dt_show_spine: true,
            dt_show_orb: true,
            dt_style: ClockStyle::Signature,
            dt_align: ClockAlign::Left,
            dt_show_seconds: true,
            dt_show_ampm: true,
            dt_show_weekday: true,
            dt_show_date: true,
            dt_corner_radius: 20,
            dt_letter_spacing: 0,
            dt_font_day: String::new(),
            dt_font_script: String::new(),
            dt_font_clock: String::new(),
            dt_font_sub: String::new(),
            dt_use_custom_color: false,
            dt_accent_rgb: 0xF5A642,
            dt_digits_rgb: 0xFFF3DC,
            dt_script_rgb: 0xF5A642,
            dt_bg_rgb: 0x16100C,
            dt_elem_transforms: [ClockElemTransform::default(); 8],
            tb_match_wallpaper: false,
            dt_match_wallpaper: false,
            apps_match_wallpaper: false,
            vitals_match_wallpaper: false,
            music_match_wallpaper: false,
            cc_match_wallpaper: false,

            apps_scale_pct: 100,
            apps_glass_alpha: 52,
            apps_rim_alpha: 130,
            apps_show_tiles: true,
            apps_show_add_tile: false,
            apps_match_theme: true,
            apps_individual_move: false,
            apps_cols: 6,
            apps_tile_shape: 0,
            apps_corner_radius: 18,
            apps_show_plate: true,
            apps_show_labels: true,
            apps_show_dots: true,
            apps_font_label: String::new(),
            apps_font_scale_pct: 100,
            apps_use_custom_color: false,
            apps_accent_rgb: 0xF5A642,
            apps_text_rgb: 0xFFF3DC,
            apps_bg_rgb: 0x16100C,
            apps: default_apps(),

            vitals_scale_pct: 100,
            vitals_glass_alpha: 55,
            vitals_rim_alpha: 120,
            vitals_show_cpu: true,
            vitals_show_ram: true,
            vitals_show_power: true,
            vitals_show_buttons: true,
            vitals_style: 0,
            vitals_corner_radius: 18,
            vitals_show_plate: true,
            vitals_show_dividers: true,
            vitals_show_bars: true,
            vitals_font_val: String::new(),
            vitals_font_lbl: String::new(),
            vitals_font_scale_pct: 100,
            vitals_use_custom_color: false,
            vitals_accent_rgb: 0xF5A642,
            vitals_text_rgb: 0xFFF3DC,
            vitals_bg_rgb: 0x16100C,

            music_style: MusicStyle::Sanctuary,
            music_scale_pct: 100,
            music_glass_alpha: 55,
            music_rim_alpha: 125,
            music_show_viz: true,
            music_corner_radius: 22,
            music_show_plate: true,
            music_show_cover: true,
            music_show_title: true,
            music_show_artist: true,
            music_show_controls: true,
            music_show_badge: true,
            music_font_title: String::new(),
            music_font_artist: String::new(),
            music_font_scale_pct: 100,
            music_use_custom_color: false,
            music_accent_rgb: 0xF5A642,
            music_text_rgb: 0xFFF3DC,
            music_bg_rgb: 0x16100C,

            cc_scale_pct: 100,
            cc_glass_alpha: 78,
            cc_rim_alpha: 135,
            cc_tile_style: 0,
            cc_corner_radius: 22,
            cc_show_plate: true,
            cc_show_tiles: true,
            cc_show_bright: true,
            cc_show_vol: true,
            cc_show_labels: true,
            cc_show_scrollbar: true,
            cc_show_dividers: true,
            cc_font_label: String::new(),
            cc_font_val: String::new(),
            cc_font_scale_pct: 100,
            cc_use_custom_color: false,
            cc_accent_rgb: 0xF5A642,
            cc_text_rgb: 0xFFF3DC,
            cc_bg_rgb: 0x16100C,

            dt_elem_fonts: std::array::from_fn(|_| String::new()),
            apps_elem_transforms: [ClockElemTransform::default(); 5],
            apps_elem_fonts: std::array::from_fn(|_| String::new()),
            vitals_elem_transforms: [ClockElemTransform::default(); 6],
            vitals_elem_fonts: std::array::from_fn(|_| String::new()),
            music_elem_transforms: [ClockElemTransform::default(); 6],
            music_elem_fonts: std::array::from_fn(|_| String::new()),
            cc_elem_transforms: [ClockElemTransform::default(); 6],
            cc_elem_fonts: std::array::from_fn(|_| String::new()),

            dt_horology: crate::horology_pbr::HorologyPartConfig::default(),
            apps_horology: crate::horology_pbr::HorologyPartConfig::default(),
            vitals_horology: crate::horology_pbr::HorologyPartConfig::default(),
            music_horology: crate::horology_pbr::HorologyPartConfig::default(),
            cc_horology: crate::horology_pbr::HorologyPartConfig::default(),

            wallpaper_enabled: false,
            wallpaper_path: String::new(),
            wallpaper_pause_maximized: true,
            wallpaper_trim_memory: false,
            wallpaper_mute: true,
            wallpaper_volume_pct: 0,
            wallpaper_fps_cap: WallpaperFpsCap::Fps60,
            wallpaper_theme: LiveWallpaperTheme::None,
            wallpaper_theme_variant: 0,
            wallpaper_theme_speed_pct: 100,
            wallpaper_mouse_react: true,
            wallpaper_audio_react: true,
            cosmos_show_info_hud: true,
            cosmos_show_scale_ruler: true,
            cosmos_jump_epoch: u8::MAX,
            cosmos_jump_seq: 0,
            spatial_photo_clock: true,
            spatial_photo_date: true,
            spatial_photo_depth_pct: 100,
            spatial_photo_glow_pct: 35,
            spatial_photo_motion_pct: 100,
            spatial_photo_mode: 5,
            spatial_photo_clock_style: 0,
            spatial_photo_clock_pos: 0,
            spatial_photo_clock_scale: 1,
            spatial_photo_clock_art: 0,
            spatial_photo_clock_layout: 0,
            spatial_photo_clock_scale_pct: 100,
            spatial_photo_clock_x_pct: 0,
            spatial_photo_clock_y_pct: 0,
            spatial_photo_clock_depth_z: 0,
            spatial_photo_now_playing: false,
            spatial_photo_auto_director: true,
            spatial_photo_remix_slot: 0,
            spatial_photo_ai_depth: true,
            game_mode_pause: true,
            start_minimized: true,
            onboarding_done: false,
            app_launch_count: 0,
            store_review_dismissed: false,
            auto_check_updates: true,
            last_update_check_epoch: 0,

            ext_widgets: default_ext_widgets(),
            notes_title: "NOTES & TO-DO".to_string(),
            notes_items: default_notes_items(),
            world_clock_cities: default_world_clock_cities(),

            mac_dock_enabled: false,
            mac_dock_edge: MacDockEdge::Bottom,
            mac_dock_hide: MacDockHideMode::AlwaysVisible,
            mac_dock_icon_size: 36,
            mac_dock_mag_pct: 155,
            mac_dock_bounce: true,
            mac_dock_dots: true,
            dock_tray_native_quick_settings: false,
            qs_show_connectivity: true,
            qs_show_toggles: true,
            qs_show_actions: true,
            qs_show_media: true,
            qs_show_brightness: true,
            qs_show_volume: true,
            qs_show_battery: true,
            qs_show_audio_out: true,
            qs_show_settings_btn: true,
            dock_hover_preview: true,
            dock_thumb_delay_ms: 350,
            mac_dock_align_left: false,
            mac_dock_three_part: false,
            mac_dock_split_tray_right: false,
            dock_sync_win_pins: true,
            mac_dock_pinned: default_dock_pinned(),
            dock_custom_icons: Vec::new(),
            tb_custom_bg_rgb: None,
            tb_custom_tray_bg_rgb: None,

            dock_bar_enabled: false,
            clean_top_bar_enabled: false,
            clean_top_bar_edge: CleanTopBarEdge::Top,
            clean_top_bar_style: CleanTopBarStyle::Auto,
            clean_top_bar_desktop_only: false,
            top_bar_height_px: 30,
            top_bar_opacity_pct: 55,
            top_bar_custom_bg_rgb: None,
            top_bar_custom_text_rgb: None,
            top_bar_show_app_menu: true,
            top_bar_global_menus: true,
            top_bar_show_hidden: true,
            top_bar_show_sound: true,
            top_bar_show_wifi: true,
            top_bar_show_battery: true,
            top_bar_show_search: true,
            spotlight_hotkey_enabled: true,
            spotlight_theme: 0,
            top_bar_show_cc: true,
            top_bar_show_clock: true,

            dock_hover_anim: DockHoverAnim::ClassicWave,
            dock_click_anim: DockClickAnim::SpringBounce,
            dock_idle_anim: DockIdleAnim::ThemeDefault,
            dock_win_fx: WindowMinimizeFx::Genie,
            dock_win_fx_speed_ms: 340,
            dock_win_fx_intensity_pct: 68,
            dock_win_fx_on_minimize: true,
            dock_win_fx_on_restore: true,
            dock_win_fx_hook_native: true,

            w_shelf: DockShelfFrameConfig::default(),
            w_apps: DockAppWidgetConfig::default(),
            w_clock: DockClockWidgetConfig::default(),
            w_tray: DockTrayWidgetConfig::default(),
            w_hud: DockHudWidgetConfig::default(),
            w_util: DockUtilityWidgetConfig::default(),

            custom_skins: default_custom_skins(),
            user_skins: Vec::new(),

            soundscape_track: SoundscapeTrack::Off,
            soundscape_volume_pct: 35,
            soundscape_pause_on_media: true,
            soundscape_ignore_apps: String::new(),
            soundscape_custom_path: String::new(),
            secondary_wallpaper_theme: LiveWallpaperTheme::None,
            secondary_wallpaper_variant: 0,
            secondary_wallpaper_off: false,
            wallpaper_span_monitors: false,
            secondary_wallpaper_path: String::new(),
            secondary_pause_covered: true,
            secondary_dock_edge: None,
            secondary_dock_theme: None,
            secondary_dock_hidden: false,
            secondary_widgets_mode: 0,
            secondary_show_datetime: true,
            secondary_show_apps: false,
            secondary_show_vitals: true,
            secondary_show_music: true,
            secondary_show_cc: false,
            secondary_ext_enabled: [false; EXT_WIDGET_COUNT],
            secondary_custom_skins_enabled: [false; RainmeterSkinId::COUNT],
            primary_widgets_off: false,
            widgets_pause_covered: true,
            multi_monitor_sync_all: true,
            spatial_playlist_folder: String::new(),
            spatial_playlist_enabled: false,
            spatial_playlist_interval_secs: 900,
            spatial_playlist_shuffle: true,
            spatial_playlist_transition: 0,
            smart_rules_enabled: false,
            smart_day_theme: LiveWallpaperTheme::FloatingSkyIslands,
            smart_night_theme: LiveWallpaperTheme::MidnightKonbiniWindow,
            smart_day_start_hour: 7,
            smart_night_start_hour: 19,
            smart_focus_eco_apps: true,

            notch_enabled: false,
            notch_shape: NotchShape::FlushNotch,
            notch_theme: NotchTheme::ObsidianStudio,
            notch_idle_mode: NotchIdleMode::SmartActivity,
            notch_monitor: 0,
            notch_scale_pct: 100,
            notch_match_wallpaper: false,
            notch_show_hud_alerts: true,
            notch_show_visualizer: true,
            notch_hide_fullscreen: true,
            notch_dodge_maximized: false,
            notch_hover_expand: true,
            notch_hover_delay_ms: 0,
            notch_sneak_peek: true,
            notch_game_mode_style: 0,
            notch_show_weather: true,
            notch_custom_accent_rgb: None,
            notch_progress_style: 0,
            notch_live_lyrics: true,
            notch_hide_win_osd: true,
            notch_pet_mode: 0,
            notch_liquid_refraction: true,
            notch_all_monitors: false,
            notch_night_light_guard: true,
            notch_mirror_notifications: true,
            notch_agent_feed: true,
            notch_agent_gate_shell: false,
            notch_agent_gate_mode: 0,
            pomo_focus_mins: 0,
            notch_per_app_rules: String::new(),
            notch_render_watch_dir: String::new(),
            notch_edge_light_width: 6,
            notch_edge_light_warmth: 15,
            notch_teleprompter_wpm: 140,
            notch_teleprompter_hide_share: true,
            notch_teleprompter_script: "Welcome! Look right into the camera as your script scrolls smoothly beneath the lens. Click Play to scroll, or paste any text from your clipboard.".to_string(),
        }
    }
}

impl AppConfig {
    pub const DEFAULT_ANIM_FPS: u32 = 60;
    pub const MIN_DOCK_FPS: u32 = 60;

    pub fn clamp_anim_fps(fps: u32) -> u32 {
        fps.clamp(15, 120)
    }

    /// Dynamically calculates the render timer interval in milliseconds: `max(8, 1000 / anim_fps)`.
    pub fn anim_frame_ms_for(fps: u32) -> u32 {
        let clamped = Self::clamp_anim_fps(fps);
        (1000 / clamped).max(8)
    }

    /// Active animation frame interval (ms) derived from `self.anim_fps`.
    pub fn anim_frame_ms(&self) -> u32 {
        Self::anim_frame_ms_for(self.anim_fps)
    }

    /// Unconditional dock animation FPS: always at least 60 FPS (default 60, up to 90/120 if
    /// selected), never throttled by `PerformanceMode`, battery/power saver, or external app focus.
    pub fn dock_anim_fps(&self) -> u32 {
        Self::clamp_anim_fps(self.anim_fps).max(Self::MIN_DOCK_FPS)
    }

    /// True when the Virtual Dock Bar mode is ON (pure macOS-style bottom dock + Top Bar option unlocked).
    /// When OFF, the bottom dock renders the full all-in-one taskbar (tray + clock + hidden icons) with no Top Bar.
    pub fn is_dock_bar_on(&self) -> bool {
        self.mac_dock_enabled && self.dock_bar_enabled
    }

    /// True when hovering over a running dock app should reveal the small live window preview popup.
    pub fn dock_hover_preview_enabled(&self) -> bool {
        self.dock_hover_preview && self.dock_thumb_delay_ms > 0
    }

    pub fn reset_quick_settings_sections(&mut self) {
        self.qs_show_connectivity = true;
        self.qs_show_toggles = true;
        self.qs_show_actions = true;
        self.qs_show_media = true;
        self.qs_show_brightness = true;
        self.qs_show_volume = true;
        self.qs_show_battery = true;
        self.qs_show_audio_out = true;
        self.qs_show_settings_btn = true;
    }

    pub fn qs_visible_section_count(&self) -> usize {
        usize::from(self.qs_show_connectivity)
            + usize::from(self.qs_show_toggles)
            + usize::from(self.qs_show_actions)
            + usize::from(self.qs_show_media)
            + usize::from(self.qs_show_brightness)
            + usize::from(self.qs_show_volume)
            + usize::from(self.qs_show_battery)
            + usize::from(self.qs_show_audio_out)
            + usize::from(self.qs_show_settings_btn)
    }

    /// True when the macOS / Windhawk Status Menu Bar should render for the active Virtual Dock.
    /// Locked OFF whenever Bar mode is OFF or the dock is in Full Stealth Hide.
    pub fn is_clean_top_bar_active(&self) -> bool {
        self.is_dock_bar_on()
            && self.clean_top_bar_enabled
            && self.mac_dock_hide != MacDockHideMode::StealthHide
    }

    /// Resolves whether the Clean & Minimal Top Bar uses Floating Glass Pill silhouette vs Full-Width macOS band.
    pub fn resolved_clean_top_bar_floating(&self) -> bool {
        match self.clean_top_bar_style {
            CleanTopBarStyle::FullWidth => false,
            CleanTopBarStyle::Floating | CleanTopBarStyle::SplitIslands => true,
            CleanTopBarStyle::Auto => matches!(
                self.tb_theme,
                TaskbarTheme::LiquidGlassClear
                    | TaskbarTheme::MatterTilesLight
                    | TaskbarTheme::MatterTilesDark
                    | TaskbarTheme::SquircleFrosted
                    | TaskbarTheme::BubblesDark
                    | TaskbarTheme::BubblesLight
                    | TaskbarTheme::PillsDetached
                    | TaskbarTheme::RosePineTiles
                    | TaskbarTheme::CatppuccinTiles
                    | TaskbarTheme::OneUiLightChips
                    | TaskbarTheme::OneUiDarkChips
            ),
        }
    }

    pub fn any_custom_skin_enabled(&self) -> bool {
        self.custom_skins.iter().any(|s| s.enabled)
            || self.user_skins.iter().any(|s| s.enabled)
    }

    pub fn find_user_skin(&self, id: &str) -> Option<&UserSkinConfig> {
        self.user_skins
            .iter()
            .find(|s| s.id.eq_ignore_ascii_case(id))
    }

    pub fn find_user_skin_mut(&mut self, id: &str) -> Option<&mut UserSkinConfig> {
        self.user_skins
            .iter_mut()
            .find(|s| s.id.eq_ignore_ascii_case(id))
    }

    pub fn upsert_user_skin(&mut self, id: &str, name: &str, enable: bool) -> usize {
        if let Some(idx) = self
            .user_skins
            .iter()
            .position(|s| s.id.eq_ignore_ascii_case(id))
        {
            if !name.trim().is_empty() {
                self.user_skins[idx].name = name.to_string();
            }
            if enable {
                self.user_skins[idx].enabled = true;
            }
            idx
        } else {
            let mut sc = UserSkinConfig::default_for(id, name);
            sc.enabled = enable;
            // Stagger new user skins gently so stacked imports never land directly on top of each other
            let n = self.user_skins.len() as i32;
            sc.pos = ((380 + (n % 4) * 34).clamp(60, 920), (160 + (n % 3) * 36).clamp(60, 520));
            if self.user_skins.len() >= 32 {
                self.user_skins.remove(0);
            }
            self.user_skins.push(sc);
            self.user_skins.len() - 1
        }
    }

    pub fn remove_user_skin(&mut self, id: &str) {
        self.user_skins.retain(|s| !s.id.eq_ignore_ascii_case(id));
    }

    pub fn any_continuous_custom_skin_enabled(&self) -> bool {
        RainmeterSkinId::ALL
            .iter()
            .any(|&id| id.has_continuous_motion() && self.custom_skins[id.idx()].enabled)
    }

    pub fn any_mechanical_horology_skin_enabled(&self) -> bool {
        RainmeterSkinId::ALL
            .iter()
            .any(|&id| id.is_mechanical_horology() && self.custom_skins[id.idx()].enabled)
    }

    pub fn apply_custom_skin_pack(&mut self, pack: RainmeterPackId) {
        // Custom Skin Packs are full desktop layouts rendered independently of standard widgets;
        // turning standard widgets off ensures zero overlap between a Pack and prior suite widgets.
        self.widgets_enabled = false;
        for (i, skin) in self.custom_skins.iter_mut().enumerate() {
            let id = RainmeterSkinId::ALL[i];
            skin.enabled = pack.skins().contains(&id);
            if skin.enabled {
                skin.pos = id.default_pos();
            }
        }
    }

    /// True when the Status Menu Bar is stacked directly underneath the bottom dock and locked
    /// to its auto-hide / edge-hover reveal cycle.
    pub fn is_bottom_stacked_top_bar(&self) -> bool {
        self.is_clean_top_bar_active()
            && self.clean_top_bar_edge == CleanTopBarEdge::BottomStacked
            && self.mac_dock_edge == MacDockEdge::Bottom
    }

    /// Sets the Status Menu Bar edge (`Top`, `Bottom`, or `BottomStacked`) and keeps dock edge
    /// aligned cleanly (`Top`/`Bottom` auto-swap opposite; `BottomStacked` locks dock to `Bottom`
    /// directly above the status bar).
    pub fn set_clean_top_bar_edge(&mut self, edge: CleanTopBarEdge) {
        self.clean_top_bar_edge = edge;
        if self.is_dock_bar_on() && self.clean_top_bar_enabled {
            match (edge, self.mac_dock_edge) {
                (CleanTopBarEdge::Top, MacDockEdge::Top) => {
                    self.mac_dock_edge = MacDockEdge::Bottom;
                }
                (CleanTopBarEdge::Bottom, MacDockEdge::Bottom) => {
                    self.mac_dock_edge = MacDockEdge::Top;
                }
                (CleanTopBarEdge::BottomStacked, _) => {
                    self.mac_dock_edge = MacDockEdge::Bottom;
                }
                _ => {}
            }
        }
    }

    /// Switches a `Live & Crystal` or `OS & Iconic Docks` theme between Native Windows Taskbar
    /// mode (`enable = false`) and Virtual Super-Dock mode (`enable = true`, unlocking 24-96 px
    /// icon scaling, App Name font size, custom icons, centered Unified Pill, and Top Bar).
    pub fn set_super_dock_mode(&mut self, enable: bool) {
        if !self.tb_theme.supports_super_dock() {
            return;
        }
        self.mac_dock_enabled = enable;
        if enable {
            // Carry over any custom Main Pill / Right Tray Pill colors set in native mode
            // so switching `AutumnCrystal` (or any Live & Crystal theme) to Super-Dock
            // preserves the user's exact palette immediately.
            if self.w_shelf.custom_bg_rgb.is_none() && self.tb_custom_bg_rgb.is_some() {
                self.w_shelf.custom_bg_rgb = self.tb_custom_bg_rgb;
            }
            if self.w_tray.custom_bg_rgb.is_none() && self.tb_custom_tray_bg_rgb.is_some() {
                self.w_tray.custom_bg_rgb = self.tb_custom_tray_bg_rgb;
            }
            // Default to all-in-one dock (apps + ^ + tray + clock) matching the real Windows taskbar.
            // When the theme uses Split Pills, pin the System Tray + Clock pill to the right edge
            // so it mirrors native Windows 11 Split Pills 1:1.
            self.dock_bar_enabled = false;
            self.clean_top_bar_enabled = false;
            self.mac_dock_split_tray_right = self.pill_mode == PillMode::SplitPills;
            self.sync_dock_hide_from_mode();
        } else {
            if self.tb_custom_bg_rgb.is_none() && self.w_shelf.custom_bg_rgb.is_some() {
                self.tb_custom_bg_rgb = self.w_shelf.custom_bg_rgb;
            }
            if self.tb_custom_tray_bg_rgb.is_none() && self.w_tray.custom_bg_rgb.is_some() {
                self.tb_custom_tray_bg_rgb = self.w_tray.custom_bg_rgb;
            }
            self.sync_hide_mode_from_dock();
        }
    }

    /// Resets dock size, magnification, label font, glass opacity, Top Bar defaults, and module
    /// overrides back to the active theme's curated defaults while keeping `self.tb_theme` & pins!
    pub fn reset_dock_style_keep_theme(&mut self) {
        let cur_theme = self.tb_theme;
        let cur_pins = self.mac_dock_pinned.clone();
        let cur_edge = self.mac_dock_edge;
        let cur_hide = self.mac_dock_hide;
        let keep_super_dock = cur_theme.supports_super_dock() && self.mac_dock_enabled;
        self.reset_dock_widget_overrides();
        self.mac_dock_icon_size = 36;
        self.mac_dock_mag_pct = 155;
        self.mac_dock_bounce = true;
        self.mac_dock_dots = true;
        self.dock_tray_native_quick_settings = false;
        self.reset_quick_settings_sections();
        self.dock_hover_preview = true;
        self.dock_thumb_delay_ms = 350;
        self.mac_dock_align_left = false;
        self.mac_dock_three_part = false;
        self.mac_dock_split_tray_right = false;
        self.tb_hover_react = true;
        self.tb_ambient_anim = true;
        self.clean_top_bar_edge = CleanTopBarEdge::Top;
        self.clean_top_bar_style = CleanTopBarStyle::Auto;
        self.clean_top_bar_desktop_only = false;
        self.top_bar_height_px = 30;
        self.top_bar_opacity_pct = 55;
        self.top_bar_custom_bg_rgb = None;
        self.top_bar_custom_text_rgb = None;
        self.top_bar_show_app_menu = true;
        self.top_bar_global_menus = true;
        self.top_bar_show_hidden = true;
        self.top_bar_show_sound = true;
        self.top_bar_show_wifi = true;
        self.top_bar_show_battery = true;
        self.top_bar_show_search = true;
        self.spotlight_hotkey_enabled = true;
        self.spotlight_theme = 0;
        self.top_bar_show_cc = true;
        self.top_bar_show_clock = true;
        self.dock_hover_anim = DockHoverAnim::ClassicWave;
        self.dock_click_anim = DockClickAnim::SpringBounce;
        self.dock_idle_anim = DockIdleAnim::ThemeDefault;
        self.dock_win_fx = WindowMinimizeFx::Genie;
        self.dock_win_fx_speed_ms = 340;
        self.dock_win_fx_intensity_pct = 68;
        self.dock_win_fx_on_minimize = true;
        self.dock_win_fx_on_restore = true;
        self.dock_win_fx_hook_native = true;
        self.apply_taskbar_theme_preset(cur_theme);
        if keep_super_dock {
            self.set_super_dock_mode(true);
        }
        // Reset Top Bar back to its clean OFF default so bottom dock shows all-in-one tray + clock.
        self.dock_bar_enabled = false;
        self.clean_top_bar_enabled = false;
        self.mac_dock_pinned = cur_pins;
        self.mac_dock_hide = cur_hide;
        self.sync_hide_mode_from_dock();
        self.set_mac_dock_edge_smart(cur_edge);
    }

    /// Sets `mac_dock_edge` while keeping the Clean & Minimal Top Bar on the opposite horizontal
    /// edge whenever both would otherwise share `Top` or `Bottom`.
    pub fn set_mac_dock_edge_smart(&mut self, edge: MacDockEdge) {
        self.mac_dock_edge = edge;
        if self.is_clean_top_bar_active() {
            match (edge, self.clean_top_bar_edge) {
                (MacDockEdge::Top, CleanTopBarEdge::Top) => {
                    self.clean_top_bar_edge = CleanTopBarEdge::Bottom;
                }
                (MacDockEdge::Bottom, CleanTopBarEdge::Bottom) => {
                    self.clean_top_bar_edge = CleanTopBarEdge::Top;
                }
                (
                    MacDockEdge::Top | MacDockEdge::Left | MacDockEdge::Right,
                    CleanTopBarEdge::BottomStacked,
                ) => {
                    self.clean_top_bar_edge = CleanTopBarEdge::Bottom;
                }
                _ => {}
            }
        }
    }

    /// Updates `anim_fps` (clamped 15..=120) and keeps legacy `viz_eco_fps` synced (`<= 24`).
    pub fn set_anim_fps(&mut self, fps: u32) {
        self.anim_fps = Self::clamp_anim_fps(fps);
        self.viz_eco_fps = self.anim_fps <= 24;
    }

    /// Computes effective animation FPS after applying `PerformanceMode` auto-throttling:
    /// - `Smooth`: always runs at `anim_fps`.
    /// - `Balanced`: drops to `<= 20 FPS` automatically on Battery/Power Saver or while focused
    ///   in another application.
    /// - `Eco`: always caps animations to `<= 18 FPS`.
    pub fn effective_anim_fps(&self, on_battery_or_saver: bool, external_app_focused: bool) -> u32 {
        let base = Self::clamp_anim_fps(self.anim_fps);
        match self.performance_mode {
            PerformanceMode::Smooth => base,
            PerformanceMode::Balanced => {
                if on_battery_or_saver || external_app_focused {
                    base.min(20)
                } else {
                    base
                }
            }
            PerformanceMode::Eco => base.min(18),
        }
    }

    /// Unifies 12h/24h clock format across desktop widgets and the taskbar/dock clock.
    pub fn set_clock_24h(&mut self, use_24h: bool) {
        self.widgets_24h = use_24h;
        self.w_clock.use_24h = Some(use_24h);
    }

    /// Target frame interval (ms) for active audio spectrum visualizers (taskbar & music widget).
    pub fn viz_audio_frame_ms(&self) -> u32 {
        self.anim_frame_ms()
    }

    /// Target frame interval (ms) for the Dynamic Island music visualizer.
    pub fn viz_island_frame_ms(&self) -> u32 {
        self.anim_frame_ms()
    }
    pub fn reset_dock_widget_overrides(&mut self) {
        self.w_shelf = DockShelfFrameConfig::default();
        self.w_apps = DockAppWidgetConfig::default();
        self.w_clock = DockClockWidgetConfig::default();
        self.w_tray = DockTrayWidgetConfig::default();
        self.w_hud = DockHudWidgetConfig::default();
        self.w_util = DockUtilityWidgetConfig::default();
        self.tb_custom_bg_rgb = None;
        self.tb_custom_tray_bg_rgb = None;
    }

    pub fn set_dock_custom_icon(&mut self, key: &str, icon_path: &str) {
        let k = key.trim().to_ascii_lowercase();
        let p = icon_path.trim().to_string();
        if k.is_empty() || p.is_empty() {
            return;
        }
        if let Some(entry) = self
            .dock_custom_icons
            .iter_mut()
            .find(|(ek, _)| ek.eq_ignore_ascii_case(&k))
        {
            entry.1 = p;
        } else if self.dock_custom_icons.len() < MAX_DOCK_CUSTOM_ICONS {
            self.dock_custom_icons.push((k, p));
        }
    }

    pub fn clear_dock_custom_icon(&mut self, key: &str) -> bool {
        let k = key.trim();
        let before = self.dock_custom_icons.len();
        self.dock_custom_icons
            .retain(|(ek, _)| !ek.eq_ignore_ascii_case(k));
        self.dock_custom_icons.len() != before
    }

    pub fn get_dock_custom_icon(&self, key: &str) -> Option<&str> {
        let k = key.trim();
        if k.is_empty() {
            return None;
        }
        self.dock_custom_icons
            .iter()
            .find(|(ek, _)| ek.eq_ignore_ascii_case(k))
            .map(|(_, p)| p.as_str())
    }

    #[inline]
    pub fn is_native_tb_all_elements_off(&self) -> bool {
        !self.tb_show_backdrop && !self.tb_show_rim && !self.tb_show_fx
    }

    #[inline]
    pub fn is_dock_all_elements_off(&self) -> bool {
        self.w_shelf.is_all_elements_off()
            && self.w_apps.is_all_elements_off()
            && self.w_clock.is_all_elements_off()
            && self.w_tray.is_all_elements_off()
            && self.w_hud.is_all_elements_off()
            && self.w_util.is_all_elements_off()
    }

    pub fn canvas_elem(&self, target: WidgetCanvasTarget, idx: usize) -> ClockElemTransform {
        match target {
            WidgetCanvasTarget::DateTime => *self.dt_elem_transforms.get(idx).unwrap_or(&ClockElemTransform::default()),
            WidgetCanvasTarget::Vitals => *self.vitals_elem_transforms.get(idx).unwrap_or(&ClockElemTransform::default()),
            WidgetCanvasTarget::Music => *self.music_elem_transforms.get(idx).unwrap_or(&ClockElemTransform::default()),
            WidgetCanvasTarget::ControlCenter => *self.cc_elem_transforms.get(idx).unwrap_or(&ClockElemTransform::default()),
            WidgetCanvasTarget::Apps => *self.apps_elem_transforms.get(idx).unwrap_or(&ClockElemTransform::default()),
            WidgetCanvasTarget::Ext(id) => *self.ext_widgets[id.idx()]
                .elem_transforms
                .get(idx)
                .unwrap_or(&ClockElemTransform::default()),
        }
    }

    pub fn canvas_elem_mut(&mut self, target: WidgetCanvasTarget, idx: usize) -> &mut ClockElemTransform {
        let cap = target.elem_count().saturating_sub(1);
        let i = idx.min(cap);
        match target {
            WidgetCanvasTarget::DateTime => &mut self.dt_elem_transforms[i],
            WidgetCanvasTarget::Vitals => &mut self.vitals_elem_transforms[i],
            WidgetCanvasTarget::Music => &mut self.music_elem_transforms[i],
            WidgetCanvasTarget::ControlCenter => &mut self.cc_elem_transforms[i],
            WidgetCanvasTarget::Apps => &mut self.apps_elem_transforms[i],
            WidgetCanvasTarget::Ext(id) => &mut self.ext_widgets[id.idx()].elem_transforms[i],
        }
    }

    pub fn canvas_elem_font(&self, target: WidgetCanvasTarget, idx: usize) -> &str {
        let cap = target.elem_count().saturating_sub(1);
        let i = idx.min(cap);
        match target {
            WidgetCanvasTarget::DateTime => &self.dt_elem_fonts[i],
            WidgetCanvasTarget::Vitals => &self.vitals_elem_fonts[i],
            WidgetCanvasTarget::Music => &self.music_elem_fonts[i],
            WidgetCanvasTarget::ControlCenter => &self.cc_elem_fonts[i],
            WidgetCanvasTarget::Apps => &self.apps_elem_fonts[i],
            WidgetCanvasTarget::Ext(id) => &self.ext_widgets[id.idx()].elem_fonts[i],
        }
    }

    pub fn canvas_elem_font_mut(&mut self, target: WidgetCanvasTarget, idx: usize) -> &mut String {
        let cap = target.elem_count().saturating_sub(1);
        let i = idx.min(cap);
        match target {
            WidgetCanvasTarget::DateTime => &mut self.dt_elem_fonts[i],
            WidgetCanvasTarget::Vitals => &mut self.vitals_elem_fonts[i],
            WidgetCanvasTarget::Music => &mut self.music_elem_fonts[i],
            WidgetCanvasTarget::ControlCenter => &mut self.cc_elem_fonts[i],
            WidgetCanvasTarget::Apps => &mut self.apps_elem_fonts[i],
            WidgetCanvasTarget::Ext(id) => &mut self.ext_widgets[id.idx()].elem_fonts[i],
        }
    }

    pub fn reset_canvas_elem(&mut self, target: WidgetCanvasTarget, idx: usize) {
        *self.canvas_elem_mut(target, idx) = ClockElemTransform::default();
        self.canvas_elem_font_mut(target, idx).clear();
    }

    pub fn reset_canvas_all(&mut self, target: WidgetCanvasTarget) {
        for i in 0..target.elem_count() {
            self.reset_canvas_elem(target, i);
        }
    }

    pub fn horology_parts(&self, target: WidgetCanvasTarget) -> crate::horology_pbr::HorologyPartConfig {
        match target {
            WidgetCanvasTarget::DateTime => self.dt_horology,
            WidgetCanvasTarget::Apps => self.apps_horology,
            WidgetCanvasTarget::Vitals => self.vitals_horology,
            WidgetCanvasTarget::Music => self.music_horology,
            WidgetCanvasTarget::ControlCenter => self.cc_horology,
            WidgetCanvasTarget::Ext(id) => self.ext_widgets[id.idx()].horology,
        }
    }

    pub fn horology_parts_mut(
        &mut self,
        target: WidgetCanvasTarget,
    ) -> &mut crate::horology_pbr::HorologyPartConfig {
        match target {
            WidgetCanvasTarget::DateTime => &mut self.dt_horology,
            WidgetCanvasTarget::Apps => &mut self.apps_horology,
            WidgetCanvasTarget::Vitals => &mut self.vitals_horology,
            WidgetCanvasTarget::Music => &mut self.music_horology,
            WidgetCanvasTarget::ControlCenter => &mut self.cc_horology,
            WidgetCanvasTarget::Ext(id) => &mut self.ext_widgets[id.idx()].horology,
        }
    }

    pub fn active_horology_theme(
        &self,
        target: WidgetCanvasTarget,
    ) -> Option<crate::horology_pbr::HorologyTheme> {
        match target {
            WidgetCanvasTarget::DateTime => self.dt_style.horology_theme(),
            WidgetCanvasTarget::Music => self.music_style.horology_theme(),
            WidgetCanvasTarget::Vitals => vitals_style_horology(self.vitals_style),
            WidgetCanvasTarget::ControlCenter => cc_style_horology(self.cc_tile_style),
            WidgetCanvasTarget::Apps => apps_style_horology(self.apps_tile_shape),
            WidgetCanvasTarget::Ext(id) => self.ext_widgets[id.idx()].theme.horology_theme(),
        }
    }

    pub fn apply_canvas_style_preset(
        &mut self,
        target: WidgetCanvasTarget,
        idx: usize,
        preset: CanvasStylePreset,
    ) {
        let is_card = target.is_card_slot(idx);
        let is_box = target.is_box_elem(idx);
        let (col1, col2, angle, blur, glow, bw, bcol, font_name, card_glass, card_rad) = match preset {
            CanvasStylePreset::CyberNeon => (
                if is_card { 0x0A1224 } else { 0x00F0FF },
                Some(if is_card { 0x1A0933 } else { 0xFF007F }),
                135u16,
                14u8,
                Some(0x00F0FF),
                if is_box { 2u8 } else { 0u8 },
                Some(0x00F0FF),
                "Consolas",
                145u8,
                12u8,
            ),
            CanvasStylePreset::FrostedLuxury => (
                if is_card { 0x222938 } else { 0xFFFDF9 },
                Some(if is_card { 0x121620 } else { 0xD8E6F5 }),
                160u16,
                8u8,
                Some(0xFFFFFF),
                if is_box { 1u8 } else { 0u8 },
                Some(0xE2E8F0),
                "Georgia",
                115u8,
                22u8,
            ),
            CanvasStylePreset::RetroPhosphor => (
                if is_card { 0x140E04 } else { 0xFFB000 },
                Some(if is_card { 0x0A0702 } else { 0xFF6A00 }),
                90u16,
                12u8,
                Some(0xFF8C00),
                if is_box { 2u8 } else { 0u8 },
                Some(0xFFB000),
                "Courier New",
                168u8,
                6u8,
            ),
            CanvasStylePreset::MinimalSlate => (
                if is_card { 0x0F172A } else { 0xF1F5F9 },
                None,
                135u16,
                4u8,
                None,
                if is_box { 1u8 } else { 0u8 },
                Some(0x64748B),
                "Segoe UI Semibold",
                150u8,
                16u8,
            ),
            CanvasStylePreset::GoldAccent => (
                if is_card { 0x1C140A } else { 0xFFD700 },
                Some(if is_card { 0x0E0904 } else { 0xCC8400 }),
                135u16,
                10u8,
                Some(0xFFB800),
                if is_box { 2u8 } else { 0u8 },
                Some(0xFFD700),
                "Palatino Linotype",
                155u8,
                18u8,
            ),
        };
        {
            let slot = self.canvas_elem_mut(target, idx);
            slot.visible = true;
            slot.color_rgb = Some(col1);
            slot.color2_rgb = col2;
            slot.gradient_angle = angle;
            slot.shadow_blur = blur;
            slot.glow_rgb = glow;
            slot.border_width = bw;
            slot.border_rgb = bcol;
        }
        if is_card {
            match target {
                WidgetCanvasTarget::DateTime => {
                    self.dt_glass_alpha = card_glass;
                    self.dt_corner_radius = card_rad;
                }
                WidgetCanvasTarget::Apps => {
                    self.apps_glass_alpha = card_glass;
                    self.apps_corner_radius = card_rad;
                }
                WidgetCanvasTarget::Vitals => {
                    self.vitals_glass_alpha = card_glass;
                    self.vitals_corner_radius = card_rad;
                }
                WidgetCanvasTarget::Music => {
                    self.music_glass_alpha = card_glass;
                    self.music_corner_radius = card_rad;
                }
                WidgetCanvasTarget::ControlCenter => {
                    self.cc_glass_alpha = card_glass;
                    self.cc_corner_radius = card_rad;
                }
                WidgetCanvasTarget::Ext(id) => {
                    self.ext_widgets[id.idx()].glass_alpha = card_glass;
                    self.ext_widgets[id.idx()].corner_radius = card_rad;
                }
            }
        } else if !is_box {
            *self.canvas_elem_font_mut(target, idx) = font_name.to_string();
        }
    }

    pub fn set_all_widgets_hover_fx(&mut self, fx: TaskbarVizStyle) {
        self.dt_hover_fx = fx;
        self.apps_hover_fx = fx;
        self.vitals_hover_fx = fx;
        self.music_hover_fx = fx;
        self.cc_hover_fx = fx;
        for w in &mut self.ext_widgets {
            w.hover_fx = fx;
        }
    }

    #[inline]
    pub fn is_datetime_all_elements_off(&self) -> bool {
        let tr = &self.dt_elem_transforms;
        let plate_on = self.dt_show_plate && tr[ClockElemId::Card.idx()].visible;
        let clock_on = self.dt_show_clock && tr[ClockElemId::Clock.idx()].visible;
        let date_on = self.dt_show_date
            && (tr[ClockElemId::Day.idx()].visible || tr[ClockElemId::Date.idx()].visible);
        let wk_on = self.dt_show_weekday && tr[ClockElemId::Weekday.idx()].visible;
        let ampm_on = !self.widgets_24h && self.dt_show_ampm && tr[ClockElemId::AmPm.idx()].visible;
        let orb_on = self.dt_show_orb && tr[ClockElemId::Orb.idx()].visible;
        let spine_on = self.dt_show_spine && tr[ClockElemId::Spine.idx()].visible;
        let sec_on = self.dt_show_seconds
            && (tr[ClockElemId::Clock.idx()].visible || tr[ClockElemId::Orb.idx()].visible);
        !(plate_on || clock_on || date_on || wk_on || ampm_on || orb_on || spine_on || sec_on)
    }

    #[inline]
    pub fn is_apps_all_elements_off(&self) -> bool {
        let tr = &self.apps_elem_transforms;
        let plate_on = self.apps_show_plate && tr[4].visible;
        let tiles_on = self.apps_show_tiles && tr[0].visible && !self.apps.is_empty();
        let labels_on = self.apps_show_labels && tr[1].visible;
        let dots_on = self.apps_show_dots && tr[2].visible;
        let add_on = self.apps_show_add_tile && tr[3].visible && self.apps.len() < 12;
        !(plate_on || tiles_on || labels_on || dots_on || add_on)
    }

    #[inline]
    pub fn is_vitals_all_elements_off(&self) -> bool {
        let tr = &self.vitals_elem_transforms;
        let plate_on = self.vitals_show_plate && tr[5].visible;
        let cpu_on = self.vitals_show_cpu && tr[0].visible;
        let ram_on = self.vitals_show_ram && tr[1].visible;
        let pwr_on = self.vitals_show_power && tr[2].visible;
        let btns_on = self.vitals_show_buttons && (tr[3].visible || tr[4].visible);
        let bars_on = self.vitals_show_bars && (cpu_on || ram_on || pwr_on);
        let div_on = self.vitals_show_dividers && (cpu_on || ram_on || pwr_on || btns_on);
        !(plate_on || cpu_on || ram_on || pwr_on || btns_on || bars_on || div_on)
    }

    #[inline]
    pub fn is_music_all_elements_off(&self) -> bool {
        let tr = &self.music_elem_transforms;
        let plate_on = self.music_show_plate && tr[5].visible;
        let cov_on = self.music_show_cover && tr[0].visible;
        let tit_on = self.music_show_title && tr[1].visible;
        let art_on = self.music_show_artist && tr[2].visible;
        let ctl_on = self.music_show_controls && tr[3].visible;
        let viz_on = self.music_show_viz && tr[4].visible;
        let bdg_on = self.music_show_badge;
        !(plate_on || cov_on || tit_on || art_on || ctl_on || viz_on || bdg_on)
    }

    #[inline]
    pub fn is_cc_all_elements_off(&self) -> bool {
        let tr = &self.cc_elem_transforms;
        let plate_on = self.cc_show_plate && tr[5].visible;
        let tiles_on = self.cc_show_tiles && tr[0].visible;
        let br_on = self.cc_show_bright && tr[1].visible;
        let vol_on = self.cc_show_vol && tr[2].visible;
        let scr_on = self.cc_show_scrollbar && tr[3].visible;
        let div_on = self.cc_show_dividers && tr[4].visible;
        let lbl_on = self.cc_show_labels && (tiles_on || br_on || vol_on || scr_on);
        !(plate_on || tiles_on || br_on || vol_on || scr_on || div_on || lbl_on)
    }

    /// True when AutumnDeck's Virtual Dock should actively render & reserve screen edges.
    #[inline]
    pub fn dock_active_enabled(&self) -> bool {
        self.taskbar_enabled && self.mac_dock_enabled
    }

    /// True when AutumnDeck's Native Windows Taskbar Styler / Hider should actively run.
    #[inline]
    pub fn native_taskbar_active_enabled(&self) -> bool {
        self.taskbar_enabled && !self.mac_dock_enabled
    }

    pub fn any_match_wallpaper(&self) -> bool {
        self.tb_match_wallpaper
            || self.dt_match_wallpaper
            || self.apps_match_wallpaper
            || self.vitals_match_wallpaper
            || self.music_match_wallpaper
            || self.cc_match_wallpaper
            || self.ext_widgets.iter().any(|w| w.match_wallpaper)
            || (self.notch_enabled && self.notch_match_wallpaper)
    }

    pub fn apply_taskbar_theme_preset(&mut self, theme: TaskbarTheme) {
        self.tb_theme = theme;
        let (pill, surf, tint, amber, viz, mirror) = theme.preview_preset();
        self.pill_mode = pill;
        self.surface_mode = surf;
        self.tint_alpha = tint;
        self.amber_border = amber;
        self.tb_viz_style = viz;
        self.tb_viz_mirror = mirror;
        self.tb_viz_opacity = 85;
        self.tb_show_backdrop = true;
        self.tb_show_rim = true;
        self.tb_show_fx = true;
        self.corner_radius = match theme {
            TaskbarTheme::Retro95Classic
            | TaskbarTheme::FrutigerAero7
            | TaskbarTheme::AerisGlassLight
            | TaskbarTheme::BlobLight
            | TaskbarTheme::CleanSlateCards => 0,
            TaskbarTheme::EditorialPaperDock | TaskbarTheme::TerminalPhosphorDock => 4,
            TaskbarTheme::UnixPolybar
            | TaskbarTheme::CyberpunkHudDock
            | TaskbarTheme::NextSlatePlankDock
            | TaskbarTheme::KumikoWoodDock
            | TaskbarTheme::BauhausGeometricDock => 8,
            TaskbarTheme::CyberArasakaDeck
            | TaskbarTheme::SolsticeAstrolabeDock
            | TaskbarTheme::DockLikeLight
            | TaskbarTheme::DockLikeDark => 10,
            TaskbarTheme::CyberNeonDock
            | TaskbarTheme::HoverNeonPlasma
            | TaskbarTheme::VaporwaveHorizonDock
            | TaskbarTheme::ObsidianEmberDock
            | TaskbarTheme::MatterTilesLight
            | TaskbarTheme::MatterTilesDark
            | TaskbarTheme::SquircleFrosted
            | TaskbarTheme::RosePineTiles
            | TaskbarTheme::CatppuccinTiles => 12,
            TaskbarTheme::KineticSynthTrampoline | TaskbarTheme::PillsDetached => 14,
            TaskbarTheme::PureClearPulse => 16,
            TaskbarTheme::FrostedSplit
            | TaskbarTheme::BassPulseSplit
            | TaskbarTheme::FrutigerAquaDock
            | TaskbarTheme::PrismRefractionDock
            | TaskbarTheme::StarfieldWarpDock
            | TaskbarTheme::LuminosityFloat => 18,
            TaskbarTheme::BorderlessGhost => 20,
            TaskbarTheme::QuartzShellDock
            | TaskbarTheme::KatanaGlassDock
            | TaskbarTheme::AuroraRibbonDock
            | TaskbarTheme::LiquidChromeDock
            | TaskbarTheme::SakuraBreezeDock
            | TaskbarTheme::BiolumAbyssDock
            | TaskbarTheme::CupertinoDock
            | TaskbarTheme::KineticCupertinoWave
            | TaskbarTheme::KineticHydroChamber
            | TaskbarTheme::LiquidChrome
            | TaskbarTheme::HoverWaterRipples
            | TaskbarTheme::Os26LiquidGlassLight
            | TaskbarTheme::Os26LiquidGlassDark
            | TaskbarTheme::MacTahoeLiquidClear
            | TaskbarTheme::MacTahoeLiquidDark
            | TaskbarTheme::MacTahoeTintedGlass
            | TaskbarTheme::OneUiLightChips
            | TaskbarTheme::OneUiDarkChips
            | TaskbarTheme::BubblesDark
            | TaskbarTheme::BubblesLight
            | TaskbarTheme::LiquidGlassClear => 24,
            TaskbarTheme::MacSequoiaFrostLight | TaskbarTheme::MacSequoiaFrostDark => 16,
            TaskbarTheme::MacVisionOpticalGlass => 28,
            TaskbarTheme::TourbillonNoirDock
            | TaskbarTheme::KyotoHinokiDock
            | TaskbarTheme::OrbitalTelemetryDock
            | TaskbarTheme::ObsidianGoldVaultDock => 10,
            TaskbarTheme::PrismaticCrystalDock | TaskbarTheme::AlabasterBrassDock => 18,
            TaskbarTheme::BrushedTitaniumDock
            | TaskbarTheme::VacuumTubeHiFiDock
            | TaskbarTheme::VintageCassetteDock
            | TaskbarTheme::WarmWalnutDeskDock
            | TaskbarTheme::OceanTideDock => 8,
            TaskbarTheme::SwissHorologyDock
            | TaskbarTheme::SaddleLeatherDock
            | TaskbarTheme::ObsidianCarbonDock
            | TaskbarTheme::CarraraMarbleDock
            | TaskbarTheme::FrostedGlacierIceDock => 14,
            TaskbarTheme::RealisticWaterDock
            | TaskbarTheme::RainWindowDock
            | TaskbarTheme::ZenCalmMistDock
            | TaskbarTheme::CalmKoiPondDock
            | TaskbarTheme::SunlitForestCanopyDock
            | TaskbarTheme::SilkLinenCalmDock
            | TaskbarTheme::AbyssalTrenchDock
            | TaskbarTheme::GoldenHourHorizonDock => 22,
            TaskbarTheme::DynamicIslandDock
            | TaskbarTheme::DynamicCapsuleDock
            | TaskbarTheme::InvisibleGhostDock => 26,
            _ => 20,
        };
        self.tb_match_wallpaper = matches!(
            theme,
            TaskbarTheme::WallpaperGlass
                | TaskbarTheme::AuroraBorealis
                | TaskbarTheme::LuminosityFloat
                | TaskbarTheme::MacTahoeTintedGlass
        );
        self.tb_viz_color_mode = if self.tb_match_wallpaper {
            VizColorMode::MatchWallpaper
        } else {
            VizColorMode::ThemeNative
        };
        let was_dock = self.mac_dock_enabled;
        let now_dock = theme.uses_virtual_dock();
        self.mac_dock_enabled = now_dock;
        // Top Bar is OFF by default when selecting a Dock theme so users get the complete
        // all-in-one bottom Dock (apps + ^ + tray + clock) and opt into Top Bar themselves.
        // When already in Dock mode and browsing other Dock themes, preserve the user's choice.
        if !now_dock || !was_dock {
            self.dock_bar_enabled = false;
            self.clean_top_bar_enabled = false;
        }
        if self.is_clean_top_bar_active() {
            self.set_clean_top_bar_edge(self.clean_top_bar_edge);
        }
        if was_dock && !now_dock {
            self.sync_hide_mode_from_dock();
        } else if !was_dock && now_dock {
            self.sync_dock_hide_from_mode();
        } else if now_dock && self.mac_dock_hide == MacDockHideMode::SmartAutoHide {
            self.mac_dock_hide = MacDockHideMode::AlwaysVisible;
        }
    }

    pub fn set_tb_viz_color_mode(&mut self, mode: VizColorMode) {
        self.tb_viz_color_mode = mode;
        self.tb_match_wallpaper = mode == VizColorMode::MatchWallpaper;
    }

    pub fn set_tb_match_wallpaper(&mut self, on: bool) {
        self.tb_match_wallpaper = on;
        if on {
            self.tb_viz_color_mode = VizColorMode::MatchWallpaper;
        } else if self.tb_viz_color_mode == VizColorMode::MatchWallpaper {
            self.tb_viz_color_mode = VizColorMode::ThemeNative;
        }
    }

    pub fn sync_hide_mode_from_dock(&mut self) {
        self.mode = match self.mac_dock_hide {
            MacDockHideMode::AlwaysVisible => TaskbarMode::AlwaysVisible,
            MacDockHideMode::HoverReveal => TaskbarMode::HoverReveal,
            MacDockHideMode::SmartAutoHide => TaskbarMode::SmartMaximize,
            MacDockHideMode::StealthHide => TaskbarMode::StealthHide,
        };
    }

    pub fn sync_dock_hide_from_mode(&mut self) {
        self.mac_dock_hide = match self.mode {
            TaskbarMode::AlwaysVisible | TaskbarMode::SmartMaximize => {
                MacDockHideMode::AlwaysVisible
            }
            TaskbarMode::HoverReveal => MacDockHideMode::HoverReveal,
            TaskbarMode::StealthHide => MacDockHideMode::StealthHide,
        };
    }

    pub fn apply_music_style_preset(&mut self, style: MusicStyle) {
        self.music_style = style;
        self.music_show_title = true;
        self.music_show_viz = true;
        self.music_font_title.clear();
        self.music_font_artist.clear();
        self.music_font_scale_pct = 100;
        if style.pbr_material().is_some() || style.kinetic_variant().is_some() {
            self.music_use_custom_color = false;
            self.music_match_wallpaper = false;
            self.music_show_plate = true;
        }
        self.music_elem_transforms = [ClockElemTransform::default(); 6];
        self.music_elem_fonts = std::array::from_fn(|_| String::new());
        match style {
            MusicStyle::Sanctuary => {
                self.music_glass_alpha = 55;
                self.music_rim_alpha = 125;
            }
            MusicStyle::VinylDeck => {
                self.music_glass_alpha = 72;
                self.music_rim_alpha = 165;
            }
            MusicStyle::MinimalPill => {
                self.music_glass_alpha = 36;
                self.music_rim_alpha = 110;
            }
            MusicStyle::SpectrumDeck => {
                self.music_glass_alpha = 48;
                self.music_rim_alpha = 150;
            }
            MusicStyle::NeonWave => {
                self.music_glass_alpha = 42;
                self.music_rim_alpha = 175;
            }
            MusicStyle::CyberHud => {
                self.music_glass_alpha = 88;
                self.music_rim_alpha = 210;
            }
            MusicStyle::TurntablePro => {
                self.music_glass_alpha = 82;
                self.music_rim_alpha = 185;
            }
            MusicStyle::DualFloatOrb => {
                self.music_glass_alpha = 52;
                self.music_rim_alpha = 155;
            }
            MusicStyle::EditorialSleeve => {
                self.music_glass_alpha = 74;
                self.music_rim_alpha = 165;
            }
            MusicStyle::RadialHalo => {
                self.music_glass_alpha = 58;
                self.music_rim_alpha = 160;
            }
            MusicStyle::OscilloscopeCrt => {
                self.music_glass_alpha = 92;
                self.music_rim_alpha = 190;
            }
            MusicStyle::RibbonFlow => {
                self.music_glass_alpha = 46;
                self.music_rim_alpha = 145;
            }
            MusicStyle::EclipsePlayer => {
                self.music_glass_alpha = 68;
                self.music_rim_alpha = 175;
            }
            MusicStyle::CassetteDeck => {
                self.music_glass_alpha = 96;
                self.music_rim_alpha = 195;
            }
            MusicStyle::AnalogVuMeter => {
                self.music_glass_alpha = 92;
                self.music_rim_alpha = 190;
            }
            MusicStyle::HifiAmplifier => {
                self.music_glass_alpha = 90;
                self.music_rim_alpha = 180;
            }
            MusicStyle::WinampRack => {
                self.music_glass_alpha = 94;
                self.music_rim_alpha = 185;
            }
            MusicStyle::FlipJukebox => {
                self.music_glass_alpha = 86;
                self.music_rim_alpha = 175;
            }
            MusicStyle::VacuumTubeAmp => {
                self.music_glass_alpha = 94;
                self.music_rim_alpha = 195;
            }
            MusicStyle::BrushedTitaniumDeck => {
                self.music_glass_alpha = 92;
                self.music_rim_alpha = 188;
            }
            MusicStyle::RainWindowPlayer => {
                self.music_glass_alpha = 76;
                self.music_rim_alpha = 165;
            }
            MusicStyle::CalmWaterRipple => {
                self.music_glass_alpha = 68;
                self.music_rim_alpha = 170;
            }
            MusicStyle::LeatherFieldAudio => {
                self.music_glass_alpha = 95;
                self.music_rim_alpha = 185;
            }
            MusicStyle::WalnutHiFiConsole => {
                self.music_glass_alpha = 94;
                self.music_rim_alpha = 180;
            }
            MusicStyle::AbyssalTrenchAudio => {
                self.music_glass_alpha = 88;
                self.music_rim_alpha = 195;
            }
            MusicStyle::GlacierIceAudio => {
                self.music_glass_alpha = 78;
                self.music_rim_alpha = 205;
            }
            MusicStyle::CarbonSteelDeck => {
                self.music_glass_alpha = 96;
                self.music_rim_alpha = 185;
            }
            MusicStyle::GoldenHourAudio => {
                self.music_glass_alpha = 84;
                self.music_rim_alpha = 192;
            }
            MusicStyle::DynamicIslandCapsule => {
                self.music_glass_alpha = 64;
                self.music_rim_alpha = 140;
                self.music_corner_radius = 37;
            }
            s if s.horology_theme().is_some() => {
                self.music_glass_alpha = 104;
                self.music_rim_alpha = 215;
                self.music_corner_radius = 18;
                self.music_use_custom_color = false;
                self.music_horology = crate::horology_pbr::HorologyPartConfig::default();
            }
            _ => {}
        }
    }

    pub fn apply_clock_style_preset(&mut self, style: ClockStyle) {
        self.dt_style = style;
        self.dt_show_clock = true;
        if style.pbr_material().is_some()
            || style.horology_theme().is_some()
            || style.kinetic_variant().is_some()
        {
            self.dt_use_custom_color = false;
            self.dt_match_wallpaper = false;
        }
        if style.horology_theme().is_some() {
            self.dt_horology = crate::horology_pbr::HorologyPartConfig::default();
        }
        self.dt_font_day.clear();
        self.dt_font_script.clear();
        self.dt_font_clock.clear();
        self.dt_font_sub.clear();
        self.dt_letter_spacing = 0;
        self.dt_elem_transforms = [ClockElemTransform::default(); 8];
        self.dt_elem_fonts = std::array::from_fn(|_| String::new());
        self.dt_show_plate = true;
        match style {
            ClockStyle::MostBasic => {
                self.dt_show_plate = false;
                self.dt_show_spine = false;
                self.dt_show_orb = false;
                self.dt_show_seconds = true;
                self.dt_show_weekday = true;
                self.dt_show_date = true;
                self.dt_show_ampm = true;
                self.dt_corner_radius = 12;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::BasicCompact => {
                self.dt_show_plate = false;
                self.dt_show_spine = false;
                self.dt_show_orb = false;
                self.dt_show_seconds = false;
                self.dt_show_weekday = true;
                self.dt_show_date = true;
                self.dt_show_ampm = true;
                self.dt_corner_radius = 12;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::BasicBold => {
                self.dt_show_plate = false;
                self.dt_show_spine = false;
                self.dt_show_orb = false;
                self.dt_show_seconds = true;
                self.dt_show_weekday = true;
                self.dt_show_date = true;
                self.dt_show_ampm = true;
                self.dt_corner_radius = 14;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::BasicMono => {
                self.dt_show_plate = false;
                self.dt_show_spine = false;
                self.dt_show_orb = false;
                self.dt_show_seconds = true;
                self.dt_show_weekday = true;
                self.dt_show_date = true;
                self.dt_show_ampm = true;
                self.dt_corner_radius = 10;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::BasicCard => {
                self.dt_show_plate = true;
                self.dt_glass_alpha = 72;
                self.dt_rim_alpha = 54;
                self.dt_show_spine = false;
                self.dt_show_orb = false;
                self.dt_show_seconds = true;
                self.dt_show_weekday = true;
                self.dt_show_date = true;
                self.dt_show_ampm = true;
                self.dt_corner_radius = 16;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::Signature => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 20;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::Minimal => {
                self.dt_show_spine = false;
                self.dt_show_orb = true;
                self.dt_corner_radius = 18;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::Editorial => {
                self.dt_show_spine = true;
                self.dt_show_orb = false;
                self.dt_corner_radius = 14;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::Cyber => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 8;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::SplitStack => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 22;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::Island => {
                self.dt_show_spine = false;
                self.dt_show_orb = true;
                self.dt_corner_radius = 36;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::TypoWatermark => {
                self.dt_show_spine = true;
                self.dt_show_orb = false;
                self.dt_corner_radius = 22;
                self.dt_align = ClockAlign::Right;
            }
            ClockStyle::BauhausGeo => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 6;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::JapaneseZen => {
                self.dt_show_spine = true;
                self.dt_show_orb = false;
                self.dt_corner_radius = 12;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::ArtDecoGilded => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 10;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::GlassRibbon => {
                self.dt_show_spine = false;
                self.dt_show_orb = true;
                self.dt_corner_radius = 44;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::ChronoDial => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 24;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::OrbitalEclipse => {
                self.dt_show_spine = false;
                self.dt_show_orb = true;
                self.dt_corner_radius = 24;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::SunDialHorizon => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 24;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::FlipMech => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 14;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::NixieTube => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 14;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::RetroCasio => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 12;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::MatrixBinary => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 10;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::SwissChronometer => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 22;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::BraunIndustrial => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 12;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::WaterCausticsClock => {
                self.dt_show_spine = false;
                self.dt_show_orb = true;
                self.dt_corner_radius = 24;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::ZenMistClock => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 22;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::LeatherFieldClock => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 16;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::WalnutDeskClock => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 14;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::RainWindowClock => {
                self.dt_show_spine = false;
                self.dt_show_orb = true;
                self.dt_corner_radius = 22;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::AbyssalTrenchClock => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 20;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::GlacierIceClock => {
                self.dt_show_spine = false;
                self.dt_show_orb = true;
                self.dt_corner_radius = 18;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::CarbonSteelClock => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 10;
                self.dt_align = ClockAlign::Left;
            }
            ClockStyle::GoldenHourClock => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 22;
                self.dt_align = ClockAlign::Center;
            }
            ClockStyle::AlpineMistClock => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_corner_radius = 22;
                self.dt_align = ClockAlign::Center;
            }
            s if s.horology_theme().is_some() => {
                self.dt_show_spine = true;
                self.dt_show_orb = true;
                self.dt_glass_alpha = 110;
                self.dt_rim_alpha = 215;
                self.dt_corner_radius = 20;
                self.dt_align = ClockAlign::Left;
            }
            _ => {}
        }
    }

    pub fn resolved_dt_fonts(&self) -> (String, String, String, String) {
        let (d0, s0, c0, b0) = self.dt_style.default_fonts();
        let pick = |ov: &str, def: &str| {
            if ov.trim().is_empty() { def.to_string() } else { ov.trim().to_string() }
        };
        (
            pick(&self.dt_font_day, d0),
            pick(&self.dt_font_script, s0),
            pick(&self.dt_font_clock, c0),
            pick(&self.dt_font_sub, b0),
        )
    }
}

fn parse_bool(val: &str) -> bool {
    val != "0" && !val.eq_ignore_ascii_case("false")
}

fn parse_hex_rgb(val: &str) -> Option<u32> {
    let s = val.trim().trim_start_matches("0x").trim_start_matches("0X").trim_start_matches('#');
    u32::from_str_radix(s, 16).ok().map(|v| v & 0x00FF_FFFF)
}

#[derive(Clone, Copy, Default)]
pub struct WinTaskbarPrefs {
    pub align_center: bool,
    pub show_task_view: bool,
    pub show_widgets: bool,
}

static PORTABLE_CLI_FLAG: AtomicBool = AtomicBool::new(false);

pub fn set_portable_cli_flag(enabled: bool) {
    PORTABLE_CLI_FLAG.store(enabled, Ordering::Release);
}

pub fn portable_cli_flag() -> bool {
    PORTABLE_CLI_FLAG.load(Ordering::Acquire)
}

/// Pure testable resolver for AutumnDeck's active data root.
/// Returns `(data_dir, is_portable)`. Portable mode activates automatically when
/// `--portable` is passed, `<exe_dir>\portable.txt` exists beside the executable,
/// or `<exe_dir>\Data\config.ini` is already present (matching AutumnWatchdog).
pub fn resolve_app_data_dir(
    exe_dir: Option<&Path>,
    cli_portable: bool,
    appdata_env: Option<&Path>,
) -> (PathBuf, bool) {
    if let Some(dir) = exe_dir {
        if cli_portable
            || dir.join("portable.txt").is_file()
            || dir.join("Data").join("config.ini").is_file()
        {
            return (dir.join("Data"), true);
        }
    }
    let base = appdata_env
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    (base.join("AutumnDeck"), false)
}

fn rewrite_data_path_prefix(raw: &str, from_dir: &Path, to_dir: &Path) -> String {
    let src_str = from_dir.to_string_lossy();
    let dst_str = to_dir.to_string_lossy();
    if src_str.is_empty()
        || dst_str.is_empty()
        || src_str.eq_ignore_ascii_case(&dst_str)
    {
        return raw.to_string();
    }
    let low_raw = raw.to_ascii_lowercase();
    let low_src = src_str.to_ascii_lowercase();
    if low_raw.starts_with(&low_src) {
        let tail = &raw[src_str.len()..];
        if tail.is_empty() || tail.starts_with('\\') || tail.starts_with('/') {
            return format!("{}{}", dst_str, tail);
        }
    }
    raw.to_string()
}

/// Resolves relative `Data\...` shortcut paths against the active app data directory
/// (`<exe_dir>\Data` in Portable Mode, `%APPDATA%\AutumnDeck` otherwise).
pub fn resolve_portable_app_path_in(raw_path: &str, data_dir: Option<&Path>) -> String {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    let prefix_len = if lower.starts_with(".\\data\\") || lower.starts_with("./data/") {
        Some(7)
    } else if lower.starts_with("data\\") || lower.starts_with("data/") {
        Some(5)
    } else {
        None
    };
    if let Some(plen) = prefix_len {
        let rel = trimmed[plen..].replace('/', "\\");
        if let Some(dir) = data_dir {
            return dir.join(&rel).to_string_lossy().to_string();
        }
        return app_data_dir().join(&rel).to_string_lossy().to_string();
    }
    trimmed.to_string()
}

pub fn resolve_portable_app_path(raw_path: &str) -> String {
    resolve_portable_app_path_in(raw_path, None)
}

/// In Portable Mode, copies external `.lnk` shortcuts into `<data_dir>\Shortcuts\`
/// and returns a relative `Data\Shortcuts\<file>.lnk` path with zero user-profile paths.
pub fn localize_shortcut_for_portable_in(raw_path: &str, data_dir: &Path) -> String {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed == DOCK_SPACER_PATH {
        return trimmed.to_string();
    }
    let low_raw = trimmed.to_ascii_lowercase();
    if low_raw.starts_with("shell:") || low_raw.starts_with("ms-") {
        return trimmed.to_string();
    }
    let resolved = resolve_portable_app_path_in(trimmed, Some(data_dir));
    if !resolved.to_ascii_lowercase().ends_with(".lnk") {
        return trimmed.to_string();
    }
    let src_p = Path::new(&resolved);
    if !src_p.is_file() {
        return trimmed.to_string();
    }
    let sc_dir = data_dir.join("Shortcuts");
    let Some(fname_os) = src_p.file_name() else {
        return trimmed.to_string();
    };
    let fname = fname_os.to_string_lossy().to_string();
    if src_p.parent().is_some_and(|par| {
        par.to_string_lossy()
            .eq_ignore_ascii_case(&sc_dir.to_string_lossy())
    }) {
        return format!("Data\\Shortcuts\\{}", fname);
    }
    let _ = fs::create_dir_all(&sc_dir);
    let mut dst = sc_dir.join(&fname);
    let src_bytes = fs::read(src_p).ok();
    if dst.is_file() {
        let same = src_bytes
            .as_ref()
            .is_some_and(|sb| fs::read(&dst).ok().as_ref() == Some(sb));
        if !same {
            let stem = src_p.file_stem().and_then(|s| s.to_str()).unwrap_or("app");
            for n in 2..=64 {
                let cand = sc_dir.join(format!("{} ({}).lnk", stem, n));
                if !cand.is_file()
                    || src_bytes
                        .as_ref()
                        .is_some_and(|sb| fs::read(&cand).ok().as_ref() == Some(sb))
                {
                    dst = cand;
                    break;
                }
            }
        }
    }
    if !dst.is_file() {
        let _ = fs::copy(src_p, &dst);
    }
    if dst.is_file() {
        let out_name = dst
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&fname);
        format!("Data\\Shortcuts\\{}", out_name)
    } else {
        trimmed.to_string()
    }
}

pub fn localize_pins_for_portable_in(pins: &mut [AppShortcut], data_dir: &Path) -> bool {
    let mut changed = false;
    for app in pins.iter_mut() {
        let next = localize_shortcut_for_portable_in(&app.path, data_dir);
        if next != app.path {
            app.path = next;
            changed = true;
        }
    }
    changed
}

fn is_portable_data_dir(dir: &Path) -> bool {
    let is_data_folder = dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("Data"));
    if is_data_folder {
        return true;
    }
    is_portable_mode()
        && dir
            .to_string_lossy()
            .eq_ignore_ascii_case(&app_data_dir().to_string_lossy())
}

fn migrate_data_tree(src_dir: &Path, dst_dir: &Path, cfg: &AppConfig) -> Result<(), String> {
    fs::create_dir_all(dst_dir)
        .map_err(|e| format!("Cannot create data folder {}: {}", dst_dir.display(), e))?;
    if !src_dir
        .to_string_lossy()
        .eq_ignore_ascii_case(&dst_dir.to_string_lossy())
        && src_dir.exists()
    {
        for sub in ["Themes", "wallpapers", "Diagnostics", "Shortcuts"] {
            let s = src_dir.join(sub);
            if s.is_dir() {
                copy_dir_recursive_if_missing(&s, &dst_dir.join(sub));
            }
        }
        for fname in ["pill_cache.ini", "config.ini.bak"] {
            let s = src_dir.join(fname);
            let d = dst_dir.join(fname);
            if s.is_file() && !d.exists() {
                let _ = fs::copy(&s, &d);
            }
        }
    }
    let mut updated_cfg = cfg.clone();
    updated_cfg.wallpaper_path =
        rewrite_data_path_prefix(&updated_cfg.wallpaper_path, src_dir, dst_dir);
    if is_portable_data_dir(dst_dir) {
        let _ = localize_pins_for_portable_in(&mut updated_cfg.mac_dock_pinned, dst_dir);
        let _ = localize_pins_for_portable_in(&mut updated_cfg.apps, dst_dir);
    }
    let ini = serialize_config_ini(&updated_cfg);
    let dst_ini = dst_dir.join("config.ini");
    write_atomic_synced(&dst_ini, &ini)
        .map_err(|e| format!("Failed writing config.ini in {}: {}", dst_dir.display(), e))?;
    let _ = write_atomic_synced(&dst_dir.join("config.ini.bak"), &ini);
    Ok(())
}

/// Switches `exe_dir` into strict Portable Mode: creates `portable.txt`, copies active
/// settings/themes/wallpapers/diagnostics from `src_data_dir` into `<exe_dir>\Data\`,
/// and keeps everything self-contained beside the executable.
pub fn enable_portable_mode_in(
    exe_dir: &Path,
    src_data_dir: &Path,
    cfg: &AppConfig,
) -> Result<PathBuf, String> {
    let dst_data_dir = exe_dir.join("Data");
    fs::create_dir_all(&dst_data_dir)
        .map_err(|e| format!("Cannot create portable Data folder: {}", e))?;
    let marker = exe_dir.join("portable.txt");
    let marker_body = "AutumnDeck Portable Mode\r\nKeep this file beside AutumnDeck.exe to store all settings, themes, wallpapers, backups, and diagnostics inside .\\Data\\ with zero Windows Registry entries.\r\n";
    fs::write(&marker, marker_body)
        .map_err(|e| format!("Cannot write portable.txt (folder may be read-only): {}", e))?;
    migrate_data_tree(src_data_dir, &dst_data_dir, cfg)?;
    Ok(dst_data_dir)
}

/// Switches `exe_dir` back from Portable Mode to `dst_data_dir` (`%APPDATA%\AutumnDeck`),
/// migrating Data files over and removing `portable.txt` (archiving `.\Data\config.ini`
/// so auto-detection stays off without losing any backup).
pub fn disable_portable_mode_in(
    exe_dir: &Path,
    dst_data_dir: &Path,
    cfg: &AppConfig,
) -> Result<PathBuf, String> {
    let portable_data = exe_dir.join("Data");
    migrate_data_tree(&portable_data, dst_data_dir, cfg)?;
    let marker = exe_dir.join("portable.txt");
    if marker.exists() {
        fs::remove_file(&marker)
            .map_err(|e| format!("Cannot remove portable.txt (folder may be read-only): {}", e))?;
    }
    let portable_ini = portable_data.join("config.ini");
    if portable_ini.exists() {
        let bak_ini = portable_data.join("config.portable.bak");
        let _ = fs::remove_file(&bak_ini);
        let _ = fs::rename(&portable_ini, &bak_ini);
    }
    let _ = fs::remove_file(portable_data.join("autumn_deck_status.txt"));
    Ok(dst_data_dir.to_path_buf())
}

pub fn set_portable_mode_enabled(enable: bool, cfg: &AppConfig) -> Result<PathBuf, String> {
    if is_msix_packaged() {
        return Err(
            "Microsoft Store builds manage data inside the store package sandbox.".to_string(),
        );
    }
    if !enable && portable_cli_flag() {
        return Err(
            "Started with --portable CLI flag; remove --portable to switch to AppData.".to_string(),
        );
    }
    let exe = self_exe_path();
    let Some(exe_dir) = exe.parent() else {
        return Err("Unable to determine AutumnDeck executable directory.".to_string());
    };
    let appdata_base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let roaming_dir = appdata_base.join("AutumnDeck");
    if enable {
        let dst = enable_portable_mode_in(exe_dir, &roaming_dir, cfg)?;
        disable_startup_sync();
        Ok(dst)
    } else {
        disable_portable_mode_in(exe_dir, &roaming_dir, cfg)
    }
}

pub fn is_portable_mode() -> bool {
    let exe = self_exe_path();
    let appdata = std::env::var("APPDATA").ok().map(PathBuf::from);
    resolve_app_data_dir(exe.parent(), portable_cli_flag(), appdata.as_deref()).1
}

pub fn app_data_dir() -> PathBuf {
    let exe = self_exe_path();
    let appdata = std::env::var("APPDATA").ok().map(PathBuf::from);
    resolve_app_data_dir(exe.parent(), portable_cli_flag(), appdata.as_deref()).0
}

pub fn status_snapshot_path() -> PathBuf {
    if is_portable_mode() {
        let dir = app_data_dir();
        let _ = fs::create_dir_all(&dir);
        dir.join("autumn_deck_status.txt")
    } else {
        std::env::temp_dir().join("autumn_deck_status.txt")
    }
}

pub fn portable_data_dir_display() -> String {
    if is_portable_mode() {
        let p = app_data_dir();
        let s = p.to_string_lossy().into_owned();
        if s.len() > 42 {
            "<exe_dir>\\Data".to_string()
        } else {
            s
        }
    } else {
        "%APPDATA%\\AutumnDeck".to_string()
    }
}

fn copy_dir_recursive_if_missing(src: &Path, dst: &Path) {
    if fs::create_dir_all(dst).is_err() {
        return;
    }
    let Ok(entries) = fs::read_dir(src) else {
        return;
    };
    for entry in entries.flatten() {
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if sp.is_dir() {
            copy_dir_recursive_if_missing(&sp, &dp);
        } else if !dp.exists() {
            let _ = fs::copy(&sp, &dp);
        }
    }
}

/// One-time seamless migration from legacy `%APPDATA%\AutumnTaskbar` to `%APPDATA%\AutumnDeck`.
/// Preserves the legacy directory untouched as a backup while updating copied cached paths.
pub fn migrate_legacy_appdata_if_needed() {
    if is_portable_mode() {
        return;
    }
    let new_dir = app_data_dir();
    if new_dir.join("config.ini").exists() {
        return;
    }
    let legacy_dir = new_dir.with_file_name("AutumnTaskbar");
    if !legacy_dir.join("config.ini").exists() {
        return;
    }
    copy_dir_recursive_if_missing(&legacy_dir, &new_dir);
    let legacy_str = legacy_dir.to_string_lossy().to_string();
    let new_str = new_dir.to_string_lossy().to_string();
    for fname in ["config.ini", "config.ini.bak"] {
        let p = new_dir.join(fname);
        if let Ok(raw) = fs::read_to_string(&p) {
            let updated = raw.replace(&legacy_str, &new_str);
            if updated != raw {
                let _ = write_atomic_synced(&p, &updated);
            }
        }
    }
}

pub fn wallpapers_cache_dir() -> PathBuf {
    app_data_dir().join("wallpapers")
}

pub fn pill_cache_path() -> PathBuf {
    app_data_dir().join("pill_cache.ini")
}

pub fn pill_cache_entry_key(bar_rect: RECT, pill_mode: PillMode, u: f32) -> String {
    let dpi_key = (u * 100.0).round() as i32;
    format!(
        "{},{},{},{}|{}|{}",
        bar_rect.left, bar_rect.top, bar_rect.right, bar_rect.bottom, pill_mode.as_str(), dpi_key
    )
}

fn parse_pill_cache_rects(raw: &str) -> Option<Vec<RECT>> {
    let mut out = Vec::new();
    for part in raw.split(';') {
        let nums: Vec<i32> = part
            .split(',')
            .filter_map(|n| n.trim().parse::<i32>().ok())
            .collect();
        if nums.len() == 4 && nums[2] > nums[0] && nums[3] > nums[1] {
            out.push(RECT {
                left: nums[0],
                top: nums[1],
                right: nums[2],
                bottom: nums[3],
            });
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

pub fn load_pill_cache_from(text: &str, bar_rect: RECT, pill_mode: PillMode, u: f32) -> Option<Vec<RECT>> {
    let expected = pill_cache_entry_key(bar_rect, pill_mode, u);
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == expected {
                return parse_pill_cache_rects(v);
            }
        }
    }
    // Backward compatibility with legacy single-bar 2-line format
    let mut lines = text.lines();
    if lines.next()?.trim() == expected {
        return parse_pill_cache_rects(lines.next()?);
    }
    None
}

pub fn merge_pill_cache_text(
    existing: &str,
    bar_rect: RECT,
    pill_mode: PillMode,
    u: f32,
    pills: &[RECT],
) -> String {
    let key = pill_cache_entry_key(bar_rect, pill_mode, u);
    let rects: Vec<String> = pills
        .iter()
        .map(|r| format!("{},{},{},{}", r.left, r.top, r.right, r.bottom))
        .collect();
    let new_line = format!("{}={}", key, rects.join(";"));

    let mut entries: Vec<(String, String)> = Vec::new();
    let raw_lines: Vec<&str> = existing.lines().collect();
    if raw_lines.len() == 2 && !raw_lines[0].contains('=') && !raw_lines[1].contains('=') {
        let k0 = raw_lines[0].trim();
        let v0 = raw_lines[1].trim();
        if !k0.is_empty() && !v0.is_empty() {
            entries.push((k0.to_string(), format!("{}={}", k0, v0)));
        }
    } else {
        for line in raw_lines {
            let t = line.trim();
            if let Some((k, _)) = t.split_once('=') {
                let kt = k.trim();
                if !kt.is_empty() && kt != key {
                    entries.push((kt.to_string(), t.to_string()));
                }
            }
        }
    }
    entries.retain(|(k, _)| k != &key);
    entries.insert(0, (key, new_line));
    entries.truncate(8);
    let mut out: String = entries
        .into_iter()
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n");
    out.push('\n');
    out
}

pub fn load_pill_cache(bar_rect: RECT, pill_mode: PillMode, u: f32) -> Option<Vec<RECT>> {
    let text = fs::read_to_string(pill_cache_path()).ok()?;
    load_pill_cache_from(&text, bar_rect, pill_mode, u)
}

pub fn save_pill_cache(bar_rect: RECT, pill_mode: PillMode, u: f32, pills: &[RECT]) {
    if pills.is_empty() {
        return;
    }
    let dir = app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let path = pill_cache_path();
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let updated = merge_pill_cache_text(&existing, bar_rect, pill_mode, u, pills);
    let _ = fs::write(path, updated);
}

fn read_taskband_favorites_pins() -> Vec<AppShortcut> {
    const PKEY_AUMID: PROPERTYKEY = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
        pid: 5,
    };
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband"),
            None,
            KEY_READ,
            &mut hk,
        )
        .is_err()
        {
            return out;
        }
        let mut val_type = REG_VALUE_TYPE::default();
        let mut cb = 0u32;
        if RegQueryValueExW(hk, w!("Favorites"), None, Some(&mut val_type), None, Some(&mut cb))
            .is_err()
            || val_type != REG_BINARY
            || cb < 8
            || cb > 512 * 1024
        {
            let _ = RegCloseKey(hk);
            return out;
        }
        let mut raw = vec![0u8; cb as usize];
        let ok = RegQueryValueExW(
            hk,
            w!("Favorites"),
            None,
            Some(&mut val_type),
            Some(raw.as_mut_ptr()),
            Some(&mut cb),
        )
        .is_ok();
        let _ = RegCloseKey(hk);
        if !ok || cb < 8 {
            return out;
        }
        raw.truncate(cb as usize);

        let mut off = 0usize;
        while off + 5 <= raw.len() && out.len() < 16 {
            let tag = raw[off];
            let len = i32::from_le_bytes([raw[off + 1], raw[off + 2], raw[off + 3], raw[off + 4]]);
            if tag == 0xFF || len <= 4 || off + 5 + (len as usize) > raw.len() {
                break;
            }
            let len_u = len as usize;
            let mut aligned = vec![0u32; (len_u + 3) / 4];
            std::ptr::copy_nonoverlapping(
                raw[off + 5..off + 5 + len_u].as_ptr(),
                aligned.as_mut_ptr() as *mut u8,
                len_u,
            );
            let pidl = aligned.as_ptr() as *const ITEMIDLIST;

            let disp = SHGetNameFromIDList(pidl, SIGDN_NORMALDISPLAY)
                .ok()
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const c_void));
                    s
                })
                .unwrap_or_default();
            let pars = SHGetNameFromIDList(pidl, SIGDN_DESKTOPABSOLUTEPARSING)
                .ok()
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const c_void));
                    s
                })
                .unwrap_or_default();
            let rel = SHGetNameFromIDList(pidl, SIGDN_PARENTRELATIVEPARSING)
                .ok()
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const c_void));
                    s
                })
                .unwrap_or_default();

            let mut aumid = String::new();
            let mut ps_raw: *mut c_void = std::ptr::null_mut();
            if SHGetPropertyStoreFromIDList(pidl, GPS_DEFAULT, &IPropertyStore::IID, &mut ps_raw)
                .is_ok()
                && !ps_raw.is_null()
            {
                let ps = IPropertyStore::from_raw(ps_raw);
                if let Ok(mut pv) = ps.GetValue(&PKEY_AUMID) {
                    if let Ok(pw) = PropVariantToStringAlloc(&pv) {
                        aumid = pw.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(pw.0 as *const c_void));
                    }
                    let _ = PropVariantClear(&mut pv);
                }
            }

            let target_path = if pars.to_ascii_lowercase().ends_with(".lnk") && Path::new(&pars).exists()
            {
                pars
            } else if !aumid.trim().is_empty() {
                format!("shell:AppsFolder\\{}", aumid.trim())
            } else if rel.contains('!') {
                format!("shell:AppsFolder\\{}", rel.trim())
            } else if !pars.trim().is_empty() {
                pars
            } else {
                String::new()
            };

            let clean_name = disp.trim().to_string();
            let key = target_path.to_ascii_lowercase();
            if !target_path.is_empty() && !clean_name.is_empty() && !seen.contains(&key) {
                seen.push(key);
                out.push(AppShortcut {
                    name: clean_name,
                    path: target_path,
                    offset_x: 0,
                    offset_y: 0,
                });
            }
            off += 5 + len_u;
        }
    }
    out
}

pub fn read_windows_taskbar_pins() -> Vec<AppShortcut> {
    let fav_pins = read_taskband_favorites_pins();
    if !fav_pins.is_empty() {
        return fav_pins;
    }
    let mut out: Vec<AppShortcut> = Vec::new();
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    if !appdata.is_empty() {
        let pinned_dir = PathBuf::from(&appdata)
            .join("Microsoft")
            .join("Internet Explorer")
            .join("Quick Launch")
            .join("User Pinned")
            .join("TaskBar");
        if let Ok(entries) = fs::read_dir(&pinned_dir) {
            let mut lnks: Vec<(String, String)> = entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.eq_ignore_ascii_case("lnk"))
                        .unwrap_or(false)
                })
                .filter_map(|p| {
                    let name = p.file_stem()?.to_string_lossy().trim().to_string();
                    let full = p.to_string_lossy().to_string();
                    if name.is_empty() { None } else { Some((name, full)) }
                })
                .collect();
            lnks.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
            for (name, path) in lnks.into_iter().take(MAX_PINNED_APPS) {
                out.push(AppShortcut {
                    name,
                    path,
                    offset_x: 0,
                    offset_y: 0,
                });
            }
        }
    }
    out
}

pub fn default_dock_pinned() -> Vec<AppShortcut> {
    let mut out = read_windows_taskbar_pins();
    if out.is_empty() {
        out.push(AppShortcut {
            name: "File Explorer".to_string(),
            path: "explorer.exe".to_string(),
            offset_x: 0,
            offset_y: 0,
        });
        out.push(AppShortcut {
            name: "Microsoft Edge".to_string(),
            path: "msedge.exe".to_string(),
            offset_x: 0,
            offset_y: 0,
        });
    }
    out
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.ini")
}

/// Per-photo Spatial Photo 3D clock memory (art material, typography, layout, custom X/Y,
/// continuous scale, live 3D Depth Z plane, and Now-Playing toggle) stored cleanly beside
/// `config.ini` in `spatial_photo_profiles.ini` so each wallpaper recalls its exact sweet spot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpatialPhotoProfile {
    pub clock_art: u8,
    pub clock_style: u8,
    pub clock_layout: u8,
    pub clock_pos: u8,
    pub clock_scale_pct: u8,
    pub clock_x_pct: u8,
    pub clock_y_pct: u8,
    pub clock_depth_z: u8,
    pub now_playing: bool,
    pub show_date: bool,
    pub auto_director: bool,
    pub remix_slot: u8,
}

impl SpatialPhotoProfile {
    pub fn from_config(cfg: &AppConfig) -> Self {
        Self {
            clock_art: cfg.spatial_photo_clock_art.min(7),
            clock_style: cfg.spatial_photo_clock_style.min(3),
            clock_layout: cfg.spatial_photo_clock_layout.min(2),
            clock_pos: cfg.spatial_photo_clock_pos.min(3),
            clock_scale_pct: cfg.spatial_photo_clock_scale_pct.clamp(55, 165),
            clock_x_pct: cfg.spatial_photo_clock_x_pct.min(100),
            clock_y_pct: cfg.spatial_photo_clock_y_pct.min(100),
            clock_depth_z: cfg.spatial_photo_clock_depth_z.min(100),
            now_playing: cfg.spatial_photo_now_playing,
            show_date: cfg.spatial_photo_date,
            auto_director: cfg.spatial_photo_auto_director,
            remix_slot: cfg.spatial_photo_remix_slot % 3,
        }
    }

    pub fn apply_to(self, cfg: &mut AppConfig) {
        cfg.spatial_photo_clock_art = self.clock_art.min(7);
        cfg.spatial_photo_clock_style = self.clock_style.min(3);
        cfg.spatial_photo_clock_layout = self.clock_layout.min(2);
        cfg.spatial_photo_clock_pos = self.clock_pos.min(3);
        cfg.spatial_photo_clock_scale_pct = self.clock_scale_pct.clamp(55, 165);
        cfg.spatial_photo_clock_x_pct = self.clock_x_pct.min(100);
        cfg.spatial_photo_clock_y_pct = self.clock_y_pct.min(100);
        cfg.spatial_photo_clock_depth_z = self.clock_depth_z.min(100);
        cfg.spatial_photo_now_playing = self.now_playing;
        cfg.spatial_photo_date = self.show_date;
        cfg.spatial_photo_auto_director = self.auto_director;
        cfg.spatial_photo_remix_slot = self.remix_slot % 3;
    }

    fn to_csv(self) -> String {
        format!(
            "{},{},{},{},{},{},{},{},{},{},{},{}",
            self.clock_art.min(7),
            self.clock_style.min(3),
            self.clock_layout.min(2),
            self.clock_pos.min(3),
            self.clock_scale_pct.clamp(55, 165),
            self.clock_x_pct.min(100),
            self.clock_y_pct.min(100),
            self.clock_depth_z.min(100),
            if self.now_playing { 1 } else { 0 },
            if self.show_date { 1 } else { 0 },
            if self.auto_director { 1 } else { 0 },
            self.remix_slot % 3
        )
    }

    fn from_csv(s: &str) -> Option<Self> {
        let mut it = s.trim().split(',');
        let clock_art = it.next()?.trim().parse::<u8>().ok()?.min(7);
        let clock_style = it.next()?.trim().parse::<u8>().ok()?.min(3);
        let clock_layout = it.next()?.trim().parse::<u8>().ok()?.min(2);
        let clock_pos = it.next()?.trim().parse::<u8>().ok()?.min(3);
        let clock_scale_pct = it.next()?.trim().parse::<u8>().ok()?.clamp(55, 165);
        let clock_x_pct = it.next()?.trim().parse::<u8>().ok()?.min(100);
        let clock_y_pct = it.next()?.trim().parse::<u8>().ok()?.min(100);
        let clock_depth_z = it.next()?.trim().parse::<u8>().ok()?.min(100);
        let now_playing = it.next().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0) != 0;
        let show_date = it.next().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(1) != 0;
        // Legacy 10-column saved profiles preserve the user's manual picks (`auto_director = false`).
        let auto_director = it.next().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0) != 0;
        let remix_slot = it.next().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0) % 3;
        Some(Self {
            clock_art,
            clock_style,
            clock_layout,
            clock_pos,
            clock_scale_pct,
            clock_x_pct,
            clock_y_pct,
            clock_depth_z,
            now_playing,
            show_date,
            auto_director,
            remix_slot,
        })
    }
}

pub fn spatial_photo_profiles_path() -> PathBuf {
    app_data_dir().join("spatial_photo_profiles.ini")
}

pub fn spatial_photo_profile_key(photo_path: &str) -> String {
    let norm = photo_path.trim().replace('/', "\\").to_ascii_lowercase();
    if norm.is_empty() {
        return "desktop_default".to_string();
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for b in norm.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("p_{:016x}", h)
}

pub fn load_spatial_photo_profile_at(store_path: &Path, photo_path: &str) -> Option<SpatialPhotoProfile> {
    let key = spatial_photo_profile_key(photo_path);
    let body = std::fs::read_to_string(store_path).ok()?;
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == key {
                return SpatialPhotoProfile::from_csv(v);
            }
        }
    }
    None
}

pub fn save_spatial_photo_profile_at(store_path: &Path, photo_path: &str, prof: SpatialPhotoProfile) {
    let key = spatial_photo_profile_key(photo_path);
    let mut entries: Vec<(String, String)> = Vec::new();
    if let Ok(body) = std::fs::read_to_string(store_path) {
        for line in body.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('[') || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let kt = k.trim();
                if kt != key && !kt.is_empty() {
                    entries.push((kt.to_string(), v.trim().to_string()));
                }
            }
        }
    }
    entries.push((key, prof.to_csv()));
    // Keep the 256 most recently tuned wallpapers to keep the file tiny
    if entries.len() > 256 {
        let drop_n = entries.len() - 256;
        entries.drain(0..drop_n);
    }
    let mut out = String::with_capacity(entries.len() * 44 + 32);
    out.push_str("[SpatialPhotoProfilesV1]\n");
    for (k, v) in entries {
        out.push_str(&k);
        out.push('=');
        out.push_str(&v);
        out.push('\n');
    }
    let _ = write_atomic_synced(store_path, &out);
}

impl AppConfig {
    pub fn save_spatial_photo_profile(&self) {
        if cfg!(test) {
            return;
        }
        let store = spatial_photo_profiles_path();
        save_spatial_photo_profile_at(&store, &self.wallpaper_path, SpatialPhotoProfile::from_config(self));
    }

    pub fn load_spatial_photo_profile_for(&mut self, photo_path: &str) -> bool {
        if cfg!(test) {
            return false;
        }
        let store = spatial_photo_profiles_path();
        if let Some(prof) = load_spatial_photo_profile_at(&store, photo_path) {
            prof.apply_to(self);
            true
        } else {
            // Fresh unseen photo starts cleanly in Smart Auto Director (auto Layout, Font, Scale, Art, Pos & Depth Z)
            self.spatial_photo_auto_director = true;
            self.spatial_photo_remix_slot = 0;
            self.spatial_photo_clock_art = 0;
            self.spatial_photo_clock_pos = 0;
            self.spatial_photo_clock_x_pct = 0;
            self.spatial_photo_clock_y_pct = 0;
            self.spatial_photo_clock_depth_z = 0;
            self.spatial_photo_clock_scale_pct = 100;
            false
        }
    }

    pub fn reset_spatial_photo_placement(&mut self) {
        self.spatial_photo_auto_director = true;
        self.spatial_photo_remix_slot = 0;
        self.spatial_photo_clock_art = 0;
        self.spatial_photo_clock_pos = 0;
        self.spatial_photo_clock_x_pct = 0;
        self.spatial_photo_clock_y_pct = 0;
        self.spatial_photo_clock_depth_z = 0;
        self.spatial_photo_clock_scale_pct = 100;
        self.save_spatial_photo_profile();
    }

    /// Copies Monitor 1's active widget & custom skin visibility onto Secondary Monitor flags.
    pub fn snapshot_primary_widgets_to_secondary(&mut self) {
        self.secondary_show_datetime = self.show_datetime;
        self.secondary_show_apps = self.show_apps;
        self.secondary_show_vitals = self.show_vitals;
        self.secondary_show_music = self.show_music;
        self.secondary_show_cc = self.show_cc;
        for i in 0..EXT_WIDGET_COUNT {
            self.secondary_ext_enabled[i] = self.ext_widgets[i].enabled;
        }
        for i in 0..RainmeterSkinId::COUNT {
            self.secondary_custom_skins_enabled[i] = self.custom_skins[i].enabled;
        }
    }

    pub fn any_secondary_custom_skin_enabled(&self) -> bool {
        if !self.secondary_display_enabled || self.secondary_widgets_mode == 2 {
            return false;
        }
        if self.secondary_widgets_mode == 1 {
            self.secondary_custom_skins_enabled.iter().any(|&v| v)
        } else {
            self.any_custom_skin_enabled()
        }
    }

    /// Builds the effective `AppConfig` rendered on Secondary Monitors when Desktop Widgets are
    /// mirrored (`secondary_widgets_mode == 0`) or independently configured (`secondary_widgets_mode == 1`).
    /// Returns `None` when secondary widgets are disabled (`Off`), `secondary_display_enabled == false`,
    /// or `widgets_monitor_idx > 1` while still in mirror mode (explicit single-screen host move).
    pub fn effective_secondary_widgets_cfg(&self) -> Option<AppConfig> {
        if !self.secondary_display_enabled || self.secondary_widgets_mode == 2 {
            return None;
        }
        let any_pri_custom = self.any_custom_skin_enabled();
        let any_sec_custom = self.any_secondary_custom_skin_enabled();
        if !self.widgets_enabled && !any_pri_custom && !any_sec_custom {
            return None;
        }
        if self.secondary_widgets_mode == 0 && self.widgets_monitor_idx > 1 {
            return None;
        }
        let mut sec = self.clone();
        if self.secondary_widgets_mode == 1 {
            sec.show_datetime = self.secondary_show_datetime;
            sec.show_apps = self.secondary_show_apps;
            sec.show_vitals = self.secondary_show_vitals;
            sec.show_music = self.secondary_show_music;
            sec.show_cc = self.secondary_show_cc;
            for i in 0..EXT_WIDGET_COUNT {
                sec.ext_widgets[i].enabled = self.secondary_ext_enabled[i];
            }
            for i in 0..RainmeterSkinId::COUNT {
                sec.custom_skins[i].enabled = self.secondary_custom_skins_enabled[i];
            }
        } else {
            // In Mirror mode only, avoid stacking a duplicate floating clock over Monitor 2's Spatial Photo Clock
            let sec_spatial_clock = self.wallpaper_enabled
                && !self.secondary_wallpaper_off
                && self.spatial_photo_clock
                && ((self.secondary_wallpaper_theme == LiveWallpaperTheme::SpatialPhotoStudio)
                    || (!self.secondary_wallpaper_theme.is_shader()
                        && self.wallpaper_theme == LiveWallpaperTheme::SpatialPhotoStudio));
            if sec_spatial_clock {
                sec.show_datetime = false;
            }
        }
        let has_any = (sec.widgets_enabled
            && (sec.show_datetime
                || sec.show_apps
                || sec.show_vitals
                || sec.show_music
                || sec.show_cc
                || sec.ext_widgets.iter().any(|w| w.enabled)))
            || sec.any_custom_skin_enabled();
        if has_any {
            Some(sec)
        } else {
            None
        }
    }

    /// True when Monitor 1 (or the single hosted target monitor) has at least one active widget.
    pub fn has_any_primary_widgets(&self) -> bool {
        if self.primary_widgets_off && self.widgets_monitor_idx <= 1 {
            return false;
        }
        (self.widgets_enabled
            && (self.show_datetime
                || self.show_apps
                || self.show_vitals
                || self.show_music
                || self.show_cc
                || self.ext_widgets.iter().any(|w| w.enabled)))
            || self.any_custom_skin_enabled()
    }

    /// Snapshots Monitor 1's current wallpaper, dock & widgets into Secondary overrides before
    /// modifying Monitor 1 in Individual (`multi_monitor_sync_all = false`) mode so Display 2 stays untouched.
    pub fn ensure_secondary_decoupled_snapshot(&mut self) {
        if self.multi_monitor_sync_all {
            return;
        }
        if !self.secondary_wallpaper_off
            && !self.wallpaper_span_monitors
            && !self.secondary_wallpaper_theme.is_shader()
            && self.wallpaper_theme.is_shader()
        {
            self.secondary_wallpaper_theme = self.wallpaper_theme;
            self.secondary_wallpaper_variant = self.wallpaper_theme_variant.min(1);
            if self.secondary_wallpaper_path.is_empty() && !self.wallpaper_path.is_empty() {
                self.secondary_wallpaper_path = self.wallpaper_path.clone();
            }
        }
        if !self.secondary_dock_hidden {
            if self.secondary_dock_edge.is_none() {
                self.secondary_dock_edge = Some(self.mac_dock_edge);
            }
            if self.secondary_dock_theme.is_none() {
                self.secondary_dock_theme = Some(self.tb_theme);
            }
        }
        if self.secondary_widgets_mode == 0 && self.secondary_display_enabled {
            self.snapshot_primary_widgets_to_secondary();
            self.secondary_widgets_mode = 1;
        }
    }

    /// Re-syncs all connected displays to mirror/match Monitor 1 in one click (`Sync All: ON`).
    pub fn sync_all_monitors_now(&mut self) {
        self.multi_monitor_sync_all = true;
        self.secondary_display_enabled = true;
        self.secondary_wallpaper_off = false;
        self.wallpaper_span_monitors = false;
        self.secondary_wallpaper_theme = LiveWallpaperTheme::None;
        self.secondary_wallpaper_variant = 0;
        self.secondary_wallpaper_path.clear();
        self.secondary_dock_edge = None;
        self.secondary_dock_theme = None;
        self.secondary_dock_hidden = false;
        self.primary_widgets_off = false;
        self.widgets_monitor_idx = 0;
        self.secondary_widgets_mode = 0;
        self.snapshot_primary_widgets_to_secondary();
    }
}

pub fn parse_config_ini(text: &str) -> Option<AppConfig> {
    let is_v5 = text.contains("[AutumnStudioV5]");
    let is_v4 = text.contains("[AutumnStudioV4]");
    if !is_v5 && !is_v4 {
        return None;
    }
    let (cfg, _, _, _) = parse_config_body(text, is_v5);
    Some(cfg)
}

fn path_to_wide(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

fn config_sibling_path(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

fn has_valid_config_header(text: &str) -> bool {
    text.contains("[AutumnStudioV5]") || text.contains("[AutumnStudioV4]")
}

fn write_atomic_synced(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = config_sibling_path(path, ".tmp");
    {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(contents.as_bytes())?;
        f.sync_all()?;
    }
    let src_w = path_to_wide(&tmp);
    let dst_w = path_to_wide(path);
    let mut last_err = None;
    for delay_ms in [0u64, 5, 15] {
        if delay_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        }
        let moved = unsafe {
            MoveFileExW(
                PCWSTR(src_w.as_ptr()),
                PCWSTR(dst_w.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if moved.is_ok() {
            return Ok(());
        }
        last_err = moved.err();
    }
    let res = fs::rename(&tmp, path);
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
        if let Some(e) = last_err {
            return Err(std::io::Error::new(std::io::ErrorKind::Other, format!("{e:?}")));
        }
    }
    res
}

fn read_config_text_with_retry(path: &Path) -> (Option<String>, bool) {
    let existed = path.exists();
    for delay_ms in [0u64, 20, 50, 100] {
        if delay_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        }
        match fs::read_to_string(path) {
            Ok(text) => {
                if has_valid_config_header(&text) {
                    return (Some(text), false);
                }
                return (None, false);
            }
            Err(_) if existed => continue,
            Err(_) => return (None, false),
        }
    }
    (None, existed)
}

pub fn load_config_from_path(path: &Path) -> AppConfig {
    let bak = config_sibling_path(path, ".bak");
    let bak_exists = bak.exists();
    let (primary, primary_locked) = read_config_text_with_retry(path);
    let (text, recovered_from_bak) = if let Some(t) = primary {
        (t, false)
    } else if let (Some(b), _) = read_config_text_with_retry(&bak) {
        (b, true)
    } else {
        let mut cfg = AppConfig::default();
        if let Some(dir) = path.parent() {
            if is_portable_data_dir(dir) {
                let _ = localize_pins_for_portable_in(&mut cfg.mac_dock_pinned, dir);
                let _ = localize_pins_for_portable_in(&mut cfg.apps, dir);
            }
        }
        let _ = resolve_or_repair_wallpaper_path(&mut cfg);
        // Never overwrite an existing user config.ini if Windows logon AV/indexer merely held a lock.
        if !primary_locked {
            save_config_to_path(&cfg, path);
        }
        return cfg;
    };

    let is_v5 = text.contains("[AutumnStudioV5]");
    let (mut cfg, app_count, saw_per_widget_match, saw_dock_sync_flag) =
        parse_config_body(&text, is_v5);
    let mut pins_changed = false;
    if !saw_dock_sync_flag || cfg.dock_sync_win_pins {
        let win_pins = read_windows_taskbar_pins();
        if !win_pins.is_empty() {
            pins_changed = win_pins.len() != cfg.mac_dock_pinned.len()
                || win_pins.iter().zip(&cfg.mac_dock_pinned).any(|(a, b)| {
                    a.name != b.name || !a.path.eq_ignore_ascii_case(&b.path)
                });
            cfg.mac_dock_pinned = win_pins;
            cfg.dock_sync_win_pins = true;
        }
    }
    if let Some(dir) = path.parent() {
        if is_portable_data_dir(dir) {
            pins_changed |= localize_pins_for_portable_in(&mut cfg.mac_dock_pinned, dir);
            pins_changed |= localize_pins_for_portable_in(&mut cfg.apps, dir);
        }
    }

    if cfg.tb_theme.uses_virtual_dock() {
        cfg.mac_dock_enabled = true;
    } else if !cfg.tb_theme.supports_super_dock() {
        cfg.mac_dock_enabled = false;
    }
    let repaired_wp = resolve_or_repair_wallpaper_path(&mut cfg);
    if recovered_from_bak
        || !bak_exists
        || !is_v5
        || app_count.is_none()
        || repaired_wp
        || !saw_per_widget_match
        || !saw_dock_sync_flag
        || pins_changed
    {
        save_config_to_path(&cfg, path);
    }
    cfg
}

/// Validates a folder path candidate for `notch_render_watch_dir` (used both when loading
/// `config.ini` and when pasting a custom path from the clipboard in Studio).
/// Rejects multi-line text, markdown/prose snippets, invalid Windows path characters, and
/// implausible non-path strings so bad clipboard contents never corrupt settings or the UI.
pub fn sanitize_render_watch_dir(raw: &str) -> Option<String> {
    let clean = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if clean.is_empty() || clean.len() > 260 {
        return None;
    }
    if clean.contains('\n') || clean.contains('\r') || clean.contains('\t') {
        return None;
    }
    if clean.chars().any(|c| matches!(c, '<' | '>' | '|' | '*' | '?' | '"' | '\0')) {
        return None;
    }
    let bytes = clean.as_bytes();
    let is_drive_path = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let is_unc_path = clean.starts_with(r"\\") && clean.len() >= 5 && clean[2..].contains('\\');
    if !is_drive_path && !is_unc_path {
        return None;
    }
    Some(clean.to_string())
}

pub fn load_config() -> AppConfig {
    load_config_from_path(&config_path())
}

/// Exports the active `AppConfig` to a portable `.autumn` / `.ini` file atomically.
#[allow(dead_code)]
pub fn export_setup_to_path(cfg: &AppConfig, dest: &Path) -> Result<(), String> {
    let mut portable = cfg.clone();
    portable.onboarding_done = true;
    let body = serialize_config_ini(&portable);
    write_atomic_synced(dest, &body).map_err(|e| format!("Failed to write setup: {e}"))
}

/// Saves a safety backup (`config.pre_import.bak`) of the live config before importing a setup.
#[allow(dead_code)]
pub fn backup_config_before_import(current: &AppConfig) {
    let bak = config_sibling_path(&config_path(), ".pre_import.bak");
    let _ = write_atomic_synced(&bak, &serialize_config_ini(current));
}

/// Imports and validates a `.autumn` / `.ini` setup file. Gracefully preserves the local
/// machine's `wallpaper_path` if the imported setup references a file not present on this PC.
#[allow(dead_code)]
pub fn import_setup_from_path(src: &Path, current: &AppConfig) -> Result<AppConfig, String> {
    let text = fs::read_to_string(src).map_err(|e| format!("Could not read setup file: {e}"))?;
    if !has_valid_config_header(&text) {
        return Err("Not a valid AutumnDeck setup file (missing [AutumnStudioV5] header).".to_string());
    }
    let is_v5 = text.contains("[AutumnStudioV5]");
    let (mut imported, _, _, saw_dock_sync_flag) = parse_config_body(&text, is_v5);
    imported.onboarding_done = true;
    imported.app_launch_count = current.app_launch_count;
    imported.store_review_dismissed = current.store_review_dismissed;
    imported.auto_check_updates = current.auto_check_updates;
    imported.last_update_check_epoch = current.last_update_check_epoch;
    if imported.tb_theme.uses_virtual_dock() {
        imported.mac_dock_enabled = true;
    } else if !imported.tb_theme.supports_super_dock() {
        imported.mac_dock_enabled = false;
    }

    if !saw_dock_sync_flag || imported.dock_sync_win_pins {
        let win_pins = read_windows_taskbar_pins();
        if !win_pins.is_empty() {
            imported.mac_dock_pinned = win_pins;
            imported.dock_sync_win_pins = true;
        }
    }

    // Preserve local wallpaper file if imported file path is empty or missing on this PC
    let imp_wp = imported.wallpaper_path.trim();
    if imp_wp.is_empty() || !Path::new(imp_wp).is_file() {
        if !current.wallpaper_path.is_empty() && Path::new(&current.wallpaper_path).is_file() {
            imported.wallpaper_path = current.wallpaper_path.clone();
        } else {
            let _ = resolve_or_repair_wallpaper_path(&mut imported);
        }
    }
    Ok(imported)
}

/// Opens a native Windows Save dialog for exporting a `.autumn` setup file.
#[allow(dead_code)]
pub fn pick_export_setup_file(owner: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 520];
    let def_name = to_wide("AutumnDeck-Setup.autumn");
    let copy_len = def_name.len().min(buf.len());
    buf[..copy_len].copy_from_slice(&def_name[..copy_len]);
    let filter = to_wide(
        "AutumnDeck Setup (*.autumn;*.ini)\0*.autumn;*.ini\0All Files (*.*)\0*.*\0",
    );
    let title = to_wide("Export AutumnDeck Setup");
    let def_ext = to_wide("autumn");
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(def_ext.as_ptr()),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let ok = unsafe { GetSaveFileNameW(&mut ofn).as_bool() };
    if ok {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

/// Opens a native Windows Open dialog for importing a `.autumn` / `.ini` setup file.
#[allow(dead_code)]
pub fn pick_import_setup_file(owner: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 520];
    let filter = to_wide(
        "AutumnDeck Setup (*.autumn;*.ini)\0*.autumn;*.ini\0All Files (*.*)\0*.*\0",
    );
    let title = to_wide("Import AutumnDeck Setup");
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if ok {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

/// Opens a native Windows Open dialog for selecting a custom preview image (`.png` / `.jpg`).
pub fn pick_preview_image_file(owner: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 520];
    let filter = to_wide(
        "Images (*.png;*.jpg;*.jpeg)\0*.png;*.jpg;*.jpeg\0All Files (*.*)\0*.*\0",
    );
    let title = to_wide("Choose Custom Skin Preview Image");
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if ok {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

/// Opens a native Windows Save dialog for exporting a ready-to-submit `.zip` skin bundle.
pub fn pick_export_submission_zip(owner: HWND, suggested_id: &str) -> Option<PathBuf> {
    let mut buf = vec![0u16; 520];
    let def = format!("{}-submission.zip", suggested_id.trim());
    let def_w = to_wide(&def);
    for (i, &c) in def_w.iter().take(buf.len().saturating_sub(1)).enumerate() {
        buf[i] = c;
    }
    let filter = to_wide("ZIP Archive (*.zip)\0*.zip\0All Files (*.*)\0*.*\0");
    let title = to_wide("Save Ready Skin Submission (.zip)");
    let ext = to_wide("zip");
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(ext.as_ptr()),
        Flags: OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let ok = unsafe { GetSaveFileNameW(&mut ofn).as_bool() };
    if ok {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

/// Copies UTF-16 text to the Windows clipboard (used for GitHub Device Flow login codes).
pub fn copy_text_to_clipboard(text: &str) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: *mut std::ffi::c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(uformat: u32, hmem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(uflags: u32, dwbytes: usize) -> *mut std::ffi::c_void;
        fn GlobalLock(hmem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn GlobalUnlock(hmem: *mut std::ffi::c_void) -> i32;
        fn GlobalFree(hmem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
    const GMEM_MOVEABLE: u32 = 0x0002;
    const CF_UNICODETEXT: u32 = 13;
    let wide = to_wide(text);
    let bytes = wide.len() * 2;
    unsafe {
        let mut opened = false;
        for attempt in 0..5 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                opened = true;
                break;
            }
            if attempt < 4 {
                std::thread::sleep(std::time::Duration::from_millis(18));
            }
        }
        if !opened {
            return false;
        }
        let _ = EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);
        let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
        if !ok {
            let _ = GlobalFree(hmem);
        }
        let _ = CloseClipboard();
        ok
    }
}

/// Opens a native Windows Open dialog for importing a Rainmeter `.rmskin`, `.zip`, or `.ini` skin.
#[allow(dead_code)]
pub fn pick_import_rmskin_file(owner: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 520];
    let filter = to_wide(
        "Rainmeter Skins (*.rmskin;*.ini;*.zip)\0*.rmskin;*.ini;*.zip\0All Files (*.*)\0*.*\0",
    );
    let title = to_wide("Import Rainmeter Skin (.rmskin / .ini)");
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if ok {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

/// Opens a native Windows Open dialog for picking a custom dock icon (`.ico`, `.png`, `.jpg`, `.bmp`, `.webp`, `.exe`).
pub fn pick_dock_icon_file(owner: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 520];
    let filter = to_wide(
        "Icon & Image Files (*.ico;*.png;*.jpg;*.jpeg;*.bmp;*.webp;*.exe)\0*.ico;*.png;*.jpg;*.jpeg;*.bmp;*.webp;*.exe\0All Files (*.*)\0*.*\0",
    );
    let title = to_wide("Choose Custom Dock Icon");
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if ok {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

/// Opens the modern Windows 11 native Folder Picker (`IFileOpenDialog` + `FOS_PICKFOLDERS`)
/// for selecting a Spatial Photo 3D Living Playlist folder.
#[cfg_attr(not(feature = "store-plus"), allow(dead_code))]
pub fn pick_folder_dialog(owner: HWND, title: &str) -> Option<PathBuf> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PICKFOLDERS,
        SIGDN_FILESYSPATH,
    };
    unsafe {
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dialog.GetOptions().unwrap_or_default();
        let _ = dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR);
        let wide_title = to_wide(title);
        let _ = dialog.SetTitle(PCWSTR(wide_title.as_ptr()));
        dialog.Show(Some(owner)).ok()?;
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0 as *const std::ffi::c_void));
        let path_str = s?.trim().to_string();
        if path_str.is_empty() {
            None
        } else {
            Some(PathBuf::from(path_str))
        }
    }
}

/// Scans a folder for supported Spatial Photo 3D wallpaper images (sorted deterministically, capped at 500).
#[cfg_attr(not(feature = "store-plus"), allow(dead_code))]
pub fn scan_spatial_playlist_photos(folder: &str) -> Vec<String> {
    let trimmed = folder.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let dir = Path::new(trimmed);
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp") {
            if let Some(s) = path.to_str() {
                out.push(s.to_string());
                if out.len() >= 500 {
                    break;
                }
            }
        }
    }
    out.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
    out
}

/// Selects the next photo from a Living Playlist without immediately repeating `current`.
pub fn pick_next_playlist_photo(
    photos: &[String],
    current: &str,
    shuffle: bool,
    seed: u64,
) -> Option<String> {
    if photos.is_empty() {
        return None;
    }
    if photos.len() == 1 {
        return Some(photos[0].clone());
    }
    let cur_norm = current.trim().replace('/', "\\").to_ascii_lowercase();
    let cur_idx = photos
        .iter()
        .position(|p| p.trim().replace('/', "\\").to_ascii_lowercase() == cur_norm);
    if !shuffle {
        let next = match cur_idx {
            Some(i) => (i + 1) % photos.len(),
            None => 0,
        };
        return Some(photos[next].clone());
    }
    // Shuffle: pick uniformly among all indices != cur_idx
    let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    if let Some(ci) = cur_idx {
        let span = photos.len() - 1;
        let pick = (x as usize) % span;
        let idx = if pick >= ci { pick + 1 } else { pick };
        Some(photos[idx].clone())
    } else {
        let idx = (x as usize) % photos.len();
        Some(photos[idx].clone())
    }
}

pub fn normalize_spatial_playlist_interval_secs(secs: u32) -> u32 {
    match secs {
        0 => 0,
        1..=10 => 5,
        11..=22 => 15,
        23..=45 => 30,
        46..=180 => 60,
        181..=600 => 300,
        601..=1350 => 900,
        1351..=2700 => 1800,
        _ => 3600,
    }
}

pub fn spatial_playlist_interval_label(secs: u32) -> &'static str {
    match normalize_spatial_playlist_interval_secs(secs) {
        0 => "On Unlock",
        5 => "5s",
        15 => "15s",
        30 => "30s",
        60 => "1m",
        300 => "5m",
        900 => "15m",
        1800 => "30m",
        _ => "1h",
    }
}

pub fn next_spatial_playlist_interval(secs: u32) -> u32 {
    match normalize_spatial_playlist_interval_secs(secs) {
        5 => 15,
        15 => 30,
        30 => 60,
        60 => 300,
        300 => 900,
        900 => 1800,
        1800 => 3600,
        3600 => 0,
        _ => 5,
    }
}

pub fn spatial_transition_label(style: u8) -> &'static str {
    match style {
        0 => "Auto (Smart)",
        1 => "Subject Sketch",
        2 => "Ink Wash",
        3 => "Prism Shatter",
        4 => "Katana Slice",
        5 => "Liquid Ripple",
        6 => "Depth Emerge",
        7 => "Soft Fade",
        _ => "Instant",
    }
}

#[cfg_attr(not(feature = "store-plus"), allow(dead_code))]
pub fn spatial_transition_subtitle(style: u8) -> &'static str {
    match style {
        0 => "Smart-matches effect to photo, zero repetition",
        1 => "2-beat ink sketch + 4-shard diamond split",
        2 => "Organic watercolor & ink bleed into crisp 4K",
        3 => "Refractive Voronoi glass shards behind subject",
        4 => "Luminous angled blades shearing open the scene",
        5 => "Expanding glass shockwave & curl refraction",
        6 => "3D foreground glide + radial background sweep",
        7 => "Smooth depth-ordered cinematic crossfade",
        _ => "Immediate photo swap (no transition effect)",
    }
}

pub fn next_spatial_transition(style: u8) -> u8 {
    if style >= 8 { 0 } else { style + 1 }
}

/// Opens the native Windows RGB Color Picker dialog and returns `0xRRGGBB` if confirmed.
#[allow(dead_code)]
pub fn pick_custom_rgb_color(owner: HWND, initial_rgb: u32) -> Option<u32> {
    unsafe {
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
    }
    let init_r = (initial_rgb >> 16) & 0xFF;
    let init_g = (initial_rgb >> 8) & 0xFF;
    let init_b = initial_rgb & 0xFF;
    let mut cust: [COLORREF; 16] = [
        COLORREF(0x00FFFFFF),
        COLORREF(0x00F5F0EC),
        COLORREF(0x00302824),
        COLORREF(0x00100D0B),
        COLORREF(0x0048ACF5),
        COLORREF(0x00F6A85E),
        COLORREF(0x0084C08C),
        COLORREF(0x00526DF2),
        COLORREF(0x00F5A292),
        COLORREF(0x00D4EA5E),
        COLORREF(0x00F8D8C8),
        COLORREF(0x0024201C),
        COLORREF(0x00203048),
        COLORREF(0x00402038),
        COLORREF(0x00204038),
        COLORREF(0x00181818),
    ];
    let mut cc = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: COLORREF((init_b << 16) | (init_g << 8) | init_r),
        lpCustColors: cust.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    let ok = unsafe { ChooseColorW(&mut cc).as_bool() };
    if ok {
        let cr = cc.rgbResult.0;
        let r = cr & 0xFF;
        let g = (cr >> 8) & 0xFF;
        let b = (cr >> 16) & 0xFF;
        Some((r << 16) | (g << 8) | b)
    } else {
        None
    }
}

/// Canonical URL for optional one-time developer tips on Ko-fi.
pub const KOFI_SUPPORT_URL: &str = "https://ko-fi.com/autumndeck";
/// Canonical URL for optional one-time INR / UPI developer tips on Razorpay.
pub const RAZORPAY_SUPPORT_URL: &str = "https://razorpay.me/@AutumnDeck";
/// Canonical Microsoft Store Product ID and direct review links for AutumnDeck.
#[allow(dead_code)]
pub const MS_STORE_PRODUCT_ID: &str = "9P6NTH74WSMD";
pub const MS_STORE_REVIEW_URI: &str = "ms-windows-store://review/?ProductId=9P6NTH74WSMD";
pub const MS_STORE_PDP_URI: &str = "ms-windows-store://pdp/?productid=9P6NTH74WSMD";
pub const MS_STORE_UPDATES_URI: &str = "ms-windows-store://downloadsAndUpdates";
pub const MS_STORE_WEB_URL: &str = "https://apps.microsoft.com/detail/9P6NTH74WSMD";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/Shreyas123g/AutumnDeck/releases";
/// Minimum app launches before displaying the one-time Microsoft Store rating card.
pub const STORE_RATING_MIN_LAUNCHES: u32 = 3;

fn open_shell_target(target_wide: &[u16]) {
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target_wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Returns the current MSIX `PackageFamilyName` when running as a Store/MSIX package.
pub fn current_package_family_name() -> Option<String> {
    static CACHED: OnceLock<Option<String>> = OnceLock::new();
    CACHED
        .get_or_init(|| unsafe {
            type GetCurrentPackageFamilyNameFn =
                unsafe extern "system" fn(*mut u32, *mut u16) -> i32;
            let Ok(k32) = GetModuleHandleW(w!("kernel32.dll")) else {
                return None;
            };
            let Some(proc_addr) = GetProcAddress(k32, s!("GetCurrentPackageFamilyName")) else {
                return None;
            };
            let get_pfn: GetCurrentPackageFamilyNameFn = std::mem::transmute(proc_addr);
            let mut len: u32 = 0;
            let rc = get_pfn(&mut len, std::ptr::null_mut());
            if rc != 122 || len == 0 || len > 512 {
                return None;
            }
            let mut buf = vec![0u16; len as usize];
            if get_pfn(&mut len, buf.as_mut_ptr()) != 0 {
                return None;
            }
            let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..n]).trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        })
        .clone()
}

/// Returns `(run_key_value, task_cmd, task_args, task_workdir)` for startup registration.
/// MSIX packages MUST launch via `explorer.exe shell:AppsFolder\<PackageFamilyName>!AutumnDeck`
/// rather than a raw `C:\Program Files\WindowsApps\...` path (which Windows blocks with a
/// permission dialog at login and breaks across Store updates).
fn build_startup_launch_spec_with_minimized(
    exe_path: &Path,
    pfn: Option<&str>,
    start_minimized: bool,
) -> (String, String, Option<String>, Option<String>) {
    let exe_str = exe_path.to_string_lossy().into_owned();
    let is_winapps = exe_str.to_ascii_lowercase().contains(r"\windowsapps\");
    if let Some(family) = pfn {
        let trimmed = family.trim();
        if !trimmed.is_empty() {
            let aumid_arg = format!("shell:AppsFolder\\{}!AutumnDeck", trimmed);
            let run_val = format!("explorer.exe {}", aumid_arg);
            return (run_val, "explorer.exe".to_string(), Some(aumid_arg), None);
        }
    }
    if is_winapps {
        // Fallback Store PackageFamilyName if GetCurrentPackageFamilyName is unavailable
        let aumid_arg = "shell:AppsFolder\\AutumnDeck.AutumnDeck_gd1qqzaw1wjw0!AutumnDeck".to_string();
        let run_val = format!("explorer.exe {}", aumid_arg);
        return (run_val, "explorer.exe".to_string(), Some(aumid_arg), None);
    }
    let work_dir = exe_path.parent().map(|p| p.to_string_lossy().into_owned());
    if start_minimized {
        (
            format!("\"{}\" --minimized", exe_str),
            exe_str,
            Some("--minimized".to_string()),
            work_dir,
        )
    } else {
        (format!("\"{}\"", exe_str), exe_str, None, work_dir)
    }
}

#[allow(dead_code)]
fn build_startup_launch_spec(
    exe_path: &Path,
    pfn: Option<&str>,
) -> (String, String, Option<String>, Option<String>) {
    build_startup_launch_spec_with_minimized(exe_path, pfn, false)
}

/// Returns `true` when AutumnDeck is running with a Microsoft Store / MSIX package identity.
/// Returns `false` for Portable ZIP, Inno Setup, and unpackaged desktop builds.
pub fn is_msix_packaged() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| unsafe {
        type GetCurrentPackageFullNameFn = unsafe extern "system" fn(*mut u32, *mut u16) -> i32;
        let Ok(k32) = GetModuleHandleW(w!("kernel32.dll")) else {
            return false;
        };
        let Some(proc_addr) = GetProcAddress(k32, s!("GetCurrentPackageFullName")) else {
            return false;
        };
        let get_pkg: GetCurrentPackageFullNameFn = std::mem::transmute(proc_addr);
        let mut len: u32 = 0;
        let rc = get_pkg(&mut len, std::ptr::null_mut());
        // ERROR_SUCCESS (0) or ERROR_INSUFFICIENT_BUFFER (122) with non-zero length means packaged MSIX.
        // APPMODEL_ERROR_NO_PACKAGE (15700) means classic Win32 / Portable / Inno Setup install.
        rc == 0 || (rc == 122 && len > 0)
    })
}

/// Pure eligibility predicate for showing the one-time Microsoft Store rating card in Studio.
/// Shown only on Store/MSIX installs, after 3+ launches, never during onboarding, and never after dismissal.
pub fn should_show_store_rating_card(
    is_msix: bool,
    launch_count: u32,
    dismissed: bool,
    onboarding_active: bool,
) -> bool {
    is_msix && !dismissed && !onboarding_active && launch_count >= STORE_RATING_MIN_LAUNCHES
}

/// Opens the Microsoft Store review dialog for AutumnDeck, falling back to the Store web page
/// if the `ms-windows-store:` protocol handler is unavailable.
pub fn open_microsoft_store_review() {
    #[cfg(not(test))]
    {
        let wuri = to_wide(MS_STORE_REVIEW_URI);
        let res = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wuri.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            let wweb = to_wide(MS_STORE_WEB_URL);
            open_shell_target(&wweb);
        }
    }
}

/// Opens AutumnDeck's Microsoft Store product page (for Store updates), falling back to web.
pub fn open_microsoft_store_page() {
    #[cfg(not(test))]
    {
        let wuri = to_wide(MS_STORE_PDP_URI);
        let res = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wuri.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            let wweb = to_wide(MS_STORE_WEB_URL);
            open_shell_target(&wweb);
        }
    }
}

/// Opens Microsoft Store directly to the Downloads & Updates queue so paused/metered Store
/// updates can be resumed in one click, falling back to AutumnDeck's Store product page.
#[allow(dead_code)]
pub fn open_microsoft_store_updates_page() {
    #[cfg(not(test))]
    {
        let wuri = to_wide(MS_STORE_UPDATES_URI);
        let res = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wuri.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            open_microsoft_store_page();
        }
    }
}

/// Opens an HTTPS URL in the user's default web browser.
pub fn open_url_in_browser(url: &str) {
    #[cfg(not(test))]
    {
        let trimmed = url.trim();
        if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
            let wurl = to_wide(trimmed);
            open_shell_target(&wurl);
        }
    }
    #[cfg(test)]
    {
        let _ = url;
    }
}

/// Returns current Unix timestamp in seconds (0 if system clock predates Unix epoch).
pub fn unix_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Opens `%APPDATA%\AutumnDeck` in Windows File Explorer.
pub fn open_app_data_folder() {
    let dir = app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let wdir = path_to_wide(&dir);
    open_shell_target(&wdir);
}

/// Opens the developer's one-time Ko-fi tip page in the default browser.
pub fn open_kofi_support_page() {
    #[cfg(not(test))]
    {
        let wurl = to_wide(KOFI_SUPPORT_URL);
        open_shell_target(&wurl);
    }
}

/// Opens the developer's one-time Razorpay (INR / UPI) tip page in the default browser.
pub fn open_razorpay_support_page() {
    #[cfg(not(test))]
    {
        let wurl = to_wide(RAZORPAY_SUPPORT_URL);
        open_shell_target(&wurl);
    }
}

fn parse_config_body(text: &str, is_v5: bool) -> (AppConfig, Option<usize>, bool, bool) {
    let mut cfg = AppConfig::default();
    let mut app_count: Option<usize> = None;
    let mut dynamic_slots: Vec<(String, String, i32, i32)> =
        vec![(String::new(), String::new(), 0, 0); 12];
    let mut dock_pin_count: Option<usize> = None;
    let mut dock_pin_slots: Vec<(String, String)> =
        vec![(String::new(), String::new()); MAX_PINNED_APPS];
    let mut dock_custom_icon_count: Option<usize> = None;
    let mut dock_custom_icon_slots: Vec<(String, String)> =
        vec![(String::new(), String::new()); MAX_DOCK_CUSTOM_ICONS];
    let mut legacy_slots: [(String, String); 3] = Default::default();
    let mut saw_legacy = false;
    let mut saw_per_widget_match = false;
    let mut saw_dock_sync_flag = false;
    let mut saw_onboarding = false;
    let mut saw_anim_fps = false;
    let mut saw_viz_color_mode = false;
    let mut saw_dock_bar_enabled = false;
    let mut saw_dock_hover_preview = false;
    let mut canvas_schema: u8 = 5;
    let mut legacy_dynamic_accent: Option<bool> = None;
    let mut pending_ext_elems: Vec<(usize, usize, ClockElemTransform)> = Vec::new();
    let mut pending_ext_fonts: Vec<(usize, usize, String)> = Vec::new();
    let mut pending_ext_horology: Vec<(usize, crate::horology_pbr::HorologyPartConfig)> = Vec::new();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            match key {
                "active_suite" => cfg.active_suite = val.to_string(),
                "mode" => cfg.mode = TaskbarMode::from_str(val),
                "pill_mode" => cfg.pill_mode = PillMode::from_str(val),
                "surface_mode" => cfg.surface_mode = SurfaceMode::from_str(val),
                "tint_alpha" => {
                    if let Ok(a) = val.parse::<u8>() {
                        // Migrate legacy v4 near-opaque default down; allow full 0..=255 range in v5
                        cfg.tint_alpha = if !is_v5 && a > 235 { 105 } else { a };
                    }
                }
                "amber_border" => cfg.amber_border = parse_bool(val),
                "corner_radius" => {
                    if let Ok(r) = val.parse::<i32>() {
                        cfg.corner_radius = r.clamp(0, 32);
                    }
                }
                "tb_theme" => cfg.tb_theme = TaskbarTheme::from_str(val),
                "tb_viz_style" => cfg.tb_viz_style = TaskbarVizStyle::from_str(val),
                "tb_viz_opacity" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.tb_viz_opacity = v.clamp(20, 100);
                    }
                }
                "tb_viz_mirror" => cfg.tb_viz_mirror = parse_bool(val),
                "tb_viz_color_mode" => {
                    cfg.tb_viz_color_mode = VizColorMode::from_str(val);
                    saw_viz_color_mode = true;
                }
                "tb_viz_accent_rgb" => {
                    if let Some(c) = parse_hex_rgb(val) {
                        cfg.tb_viz_accent_rgb = c;
                    }
                }
                "tb_hover_react" => cfg.tb_hover_react = parse_bool(val),
                "tb_ambient_anim" => cfg.tb_ambient_anim = parse_bool(val),
                "tb_show_backdrop" => cfg.tb_show_backdrop = parse_bool(val),
                "tb_show_rim" => cfg.tb_show_rim = parse_bool(val),
                "tb_show_fx" => cfg.tb_show_fx = parse_bool(val),
                "anim_fps" => {
                    if let Ok(v) = val.parse::<u32>() {
                        cfg.set_anim_fps(v);
                        saw_anim_fps = true;
                    }
                }
                "performance_mode" => cfg.performance_mode = PerformanceMode::from_str(val),
                "viz_eco_fps" => {
                    if !saw_anim_fps {
                        cfg.viz_eco_fps = parse_bool(val);
                    }
                }
                "dt_hover_fx" => cfg.dt_hover_fx = TaskbarVizStyle::from_str(val),
                "apps_hover_fx" => cfg.apps_hover_fx = TaskbarVizStyle::from_str(val),
                "vitals_hover_fx" => cfg.vitals_hover_fx = TaskbarVizStyle::from_str(val),
                "music_hover_fx" => cfg.music_hover_fx = TaskbarVizStyle::from_str(val),
                "cc_hover_fx" => cfg.cc_hover_fx = TaskbarVizStyle::from_str(val),
                "widgets_enabled" => cfg.widgets_enabled = parse_bool(val),
                "taskbar_enabled" => cfg.taskbar_enabled = parse_bool(val),
                "widgets_locked" => cfg.widgets_locked = parse_bool(val),
                "widgets_monitor_idx" | "dt_monitor_idx" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.widgets_monitor_idx = v.min(8);
                    }
                }
                "secondary_display_enabled" => cfg.secondary_display_enabled = parse_bool(val),
                "studio_theme" => cfg.studio_theme = StudioTheme::from_str(val),
                "studio_scale_pct" => {
                    if let Ok(v) = val.parse::<u16>() {
                        cfg.studio_scale_pct = v.clamp(85, 140);
                    }
                }
                "studio_font_scale_pct" => {
                    if let Ok(v) = val.parse::<u16>() {
                        cfg.studio_font_scale_pct = v.clamp(85, 130);
                    }
                }
                "app_language" => {
                    cfg.app_language = crate::i18n::AppLanguage::from_code(val);
                }
                "widgets_24h" => cfg.widgets_24h = parse_bool(val),
                "widgets_hover_react" => cfg.widgets_hover_react = parse_bool(val),
                "widgets_live_material" => cfg.widgets_live_material = parse_bool(val),
                "show_datetime" => cfg.show_datetime = parse_bool(val),
                "show_apps" => cfg.show_apps = parse_bool(val),
                "show_vitals" => cfg.show_vitals = parse_bool(val),
                "show_music" => cfg.show_music = parse_bool(val),
                "show_cc" => cfg.show_cc = parse_bool(val),

                "dt_x" => if let Ok(v) = val.parse::<i32>() { cfg.dt_x = v.clamp(-200, 1220); },
                "dt_y" => if let Ok(v) = val.parse::<i32>() { cfg.dt_y = v.clamp(-60, 740); },
                "apps_x" => if let Ok(v) = val.parse::<i32>() { cfg.apps_x = v.clamp(-200, 1220); },
                "apps_y" => if let Ok(v) = val.parse::<i32>() { cfg.apps_y = v.clamp(-60, 740); },
                "vitals_x" => if let Ok(v) = val.parse::<i32>() { cfg.vitals_x = v.clamp(-200, 1220); },
                "vitals_y" => if let Ok(v) = val.parse::<i32>() { cfg.vitals_y = v.clamp(-60, 760); },
                "music_x" => if let Ok(v) = val.parse::<i32>() { cfg.music_x = v.clamp(-200, 1220); },
                "music_y" => if let Ok(v) = val.parse::<i32>() { cfg.music_y = v.clamp(-60, 760); },
                "cc_x" => if let Ok(v) = val.parse::<i32>() { cfg.cc_x = v.clamp(-200, 1220); },
                "cc_y" => if let Ok(v) = val.parse::<i32>() { cfg.cc_y = v.clamp(-60, 740); },

                "dt_scale_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.dt_scale_pct = v.clamp(60, 160);
                    }
                }
                "dt_show_plate" => cfg.dt_show_plate = parse_bool(val),
                "dt_show_clock" => cfg.dt_show_clock = parse_bool(val),
                "dt_glass_alpha" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.dt_glass_alpha = v;
                    }
                }
                "dt_rim_alpha" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.dt_rim_alpha = v;
                    }
                }
                "dt_show_spine" => cfg.dt_show_spine = parse_bool(val),
                "dt_show_orb" => cfg.dt_show_orb = parse_bool(val),
                "dt_style" => cfg.dt_style = ClockStyle::from_str(val),
                "dt_align" => cfg.dt_align = ClockAlign::from_str(val),
                "dt_show_seconds" => cfg.dt_show_seconds = parse_bool(val),
                "dt_show_ampm" => cfg.dt_show_ampm = parse_bool(val),
                "dt_show_weekday" => cfg.dt_show_weekday = parse_bool(val),
                "dt_show_date" => cfg.dt_show_date = parse_bool(val),
                "dt_corner_radius" => if let Ok(v) = val.parse::<u8>() { cfg.dt_corner_radius = v.min(36); },
                "dt_letter_spacing" => if let Ok(v) = val.parse::<i8>() { cfg.dt_letter_spacing = v.clamp(-2, 8); },
                "dt_font_day" => cfg.dt_font_day = val.to_string(),
                "dt_font_script" => cfg.dt_font_script = val.to_string(),
                "dt_font_clock" => cfg.dt_font_clock = val.to_string(),
                "dt_font_sub" => cfg.dt_font_sub = val.to_string(),
                "dt_use_custom_color" => cfg.dt_use_custom_color = parse_bool(val),
                "dt_accent_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.dt_accent_rgb = c; },
                "dt_digits_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.dt_digits_rgb = c; },
                "dt_script_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.dt_script_rgb = c; },
                "dt_bg_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.dt_bg_rgb = c; },
                "dynamic_accent_enabled" => legacy_dynamic_accent = Some(parse_bool(val)),
                "tb_match_wallpaper" => {
                    cfg.tb_match_wallpaper = parse_bool(val);
                    saw_per_widget_match = true;
                }
                "dt_match_wallpaper" => {
                    cfg.dt_match_wallpaper = parse_bool(val);
                    saw_per_widget_match = true;
                }
                "apps_match_wallpaper" => {
                    cfg.apps_match_wallpaper = parse_bool(val);
                    saw_per_widget_match = true;
                }
                "vitals_match_wallpaper" => {
                    cfg.vitals_match_wallpaper = parse_bool(val);
                    saw_per_widget_match = true;
                }
                "music_match_wallpaper" => {
                    cfg.music_match_wallpaper = parse_bool(val);
                    saw_per_widget_match = true;
                }
                "cc_match_wallpaper" => {
                    cfg.cc_match_wallpaper = parse_bool(val);
                    saw_per_widget_match = true;
                }
                "apps_scale_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.apps_scale_pct = v.clamp(70, 150);
                    }
                }
                "apps_glass_alpha" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.apps_glass_alpha = v;
                    }
                }
                "apps_rim_alpha" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.apps_rim_alpha = v;
                    }
                }
                "apps_show_add_tile" => cfg.apps_show_add_tile = parse_bool(val),
                "apps_match_theme" => cfg.apps_match_theme = parse_bool(val),
                "apps_individual_move" => cfg.apps_individual_move = parse_bool(val),
                "apps_cols" => if let Ok(v) = val.parse::<u8>() { cfg.apps_cols = v.clamp(1, 12); },
                "apps_tile_shape" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.apps_tile_shape = v.min(36);
                    } else if let Some(ht) = crate::horology_pbr::HorologyTheme::from_str(val) {
                        cfg.apps_tile_shape = 4 + ht.idx() as u8;
                    }
                }
                "apps_corner_radius" => if let Ok(v) = val.parse::<u8>() { cfg.apps_corner_radius = v.min(32); },
                "apps_show_plate" => cfg.apps_show_plate = parse_bool(val),
                "apps_show_tiles" => cfg.apps_show_tiles = parse_bool(val),
                "apps_show_labels" => cfg.apps_show_labels = parse_bool(val),
                "apps_show_dots" => cfg.apps_show_dots = parse_bool(val),
                "apps_font_label" => cfg.apps_font_label = val.to_string(),
                "apps_font_scale_pct" => if let Ok(v) = val.parse::<u8>() { cfg.apps_font_scale_pct = v.clamp(75, 135); },
                "apps_use_custom_color" => cfg.apps_use_custom_color = parse_bool(val),
                "apps_accent_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.apps_accent_rgb = c; },
                "apps_text_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.apps_text_rgb = c; },
                "apps_bg_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.apps_bg_rgb = c; },
                "app_count" => {
                    if let Ok(n) = val.parse::<usize>() {
                        app_count = Some(n.min(12));
                    }
                }
                "app1_name" if !val.is_empty() => { legacy_slots[0].0 = val.to_string(); saw_legacy = true; }
                "app1_path" if !val.is_empty() => { legacy_slots[0].1 = val.to_string(); saw_legacy = true; }
                "app2_name" if !val.is_empty() => { legacy_slots[1].0 = val.to_string(); saw_legacy = true; }
                "app2_path" if !val.is_empty() => { legacy_slots[1].1 = val.to_string(); saw_legacy = true; }
                "app3_name" if !val.is_empty() => { legacy_slots[2].0 = val.to_string(); saw_legacy = true; }
                "app3_path" if !val.is_empty() => { legacy_slots[2].1 = val.to_string(); saw_legacy = true; }
                "vitals_scale_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.vitals_scale_pct = v.clamp(70, 150);
                    }
                }
                "vitals_glass_alpha" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.vitals_glass_alpha = v;
                    }
                }
                "vitals_rim_alpha" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.vitals_rim_alpha = v;
                    }
                }
                "vitals_show_cpu" => cfg.vitals_show_cpu = parse_bool(val),
                "vitals_show_ram" => cfg.vitals_show_ram = parse_bool(val),
                "vitals_show_power" => cfg.vitals_show_power = parse_bool(val),
                "vitals_show_buttons" => cfg.vitals_show_buttons = parse_bool(val),
                "vitals_style" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.vitals_style = v.min(38);
                    } else if let Some(ht) = crate::horology_pbr::HorologyTheme::from_str(val) {
                        cfg.vitals_style = 5 + ht.idx() as u8;
                    }
                }
                "vitals_corner_radius" => if let Ok(v) = val.parse::<u8>() { cfg.vitals_corner_radius = v.min(36); },
                "vitals_show_plate" => cfg.vitals_show_plate = parse_bool(val),
                "vitals_show_dividers" => cfg.vitals_show_dividers = parse_bool(val),
                "vitals_show_bars" => cfg.vitals_show_bars = parse_bool(val),
                "vitals_font_val" => cfg.vitals_font_val = val.to_string(),
                "vitals_font_lbl" => cfg.vitals_font_lbl = val.to_string(),
                "vitals_font_scale_pct" => if let Ok(v) = val.parse::<u8>() { cfg.vitals_font_scale_pct = v.clamp(75, 135); },
                "vitals_use_custom_color" => cfg.vitals_use_custom_color = parse_bool(val),
                "vitals_accent_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.vitals_accent_rgb = c; },
                "vitals_text_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.vitals_text_rgb = c; },
                "vitals_bg_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.vitals_bg_rgb = c; },
                "music_style" => cfg.music_style = MusicStyle::from_str(val),
                "music_scale_pct" => if let Ok(v) = val.parse::<u8>() { cfg.music_scale_pct = v.clamp(70, 150); },
                "music_glass_alpha" => if let Ok(v) = val.parse::<u8>() { cfg.music_glass_alpha = v; },
                "music_rim_alpha" => if let Ok(v) = val.parse::<u8>() { cfg.music_rim_alpha = v; },
                "music_show_viz" => cfg.music_show_viz = parse_bool(val),
                "music_corner_radius" => if let Ok(v) = val.parse::<u8>() { cfg.music_corner_radius = v.min(48); },
                "music_show_plate" => cfg.music_show_plate = parse_bool(val),
                "music_show_cover" => cfg.music_show_cover = parse_bool(val),
                "music_show_title" => cfg.music_show_title = parse_bool(val),
                "music_show_artist" => cfg.music_show_artist = parse_bool(val),
                "music_show_controls" => cfg.music_show_controls = parse_bool(val),
                "music_show_badge" => cfg.music_show_badge = parse_bool(val),
                "music_font_title" => cfg.music_font_title = val.to_string(),
                "music_font_artist" => cfg.music_font_artist = val.to_string(),
                "music_font_scale_pct" => if let Ok(v) = val.parse::<u8>() { cfg.music_font_scale_pct = v.clamp(75, 135); },
                "music_use_custom_color" => cfg.music_use_custom_color = parse_bool(val),
                "music_accent_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.music_accent_rgb = c; },
                "music_text_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.music_text_rgb = c; },
                "music_bg_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.music_bg_rgb = c; },
                "cc_scale_pct" => if let Ok(v) = val.parse::<u8>() { cfg.cc_scale_pct = v.clamp(70, 150); },
                "cc_glass_alpha" => if let Ok(v) = val.parse::<u8>() { cfg.cc_glass_alpha = v; },
                "cc_rim_alpha" => if let Ok(v) = val.parse::<u8>() { cfg.cc_rim_alpha = v; },
                "cc_tile_style" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.cc_tile_style = v.min(36);
                    } else if let Some(ht) = crate::horology_pbr::HorologyTheme::from_str(val) {
                        cfg.cc_tile_style = 4 + ht.idx() as u8;
                    }
                }
                "cc_corner_radius" => if let Ok(v) = val.parse::<u8>() { cfg.cc_corner_radius = v.min(36); },
                "cc_show_plate" => cfg.cc_show_plate = parse_bool(val),
                "cc_show_tiles" => cfg.cc_show_tiles = parse_bool(val),
                "cc_show_bright" => cfg.cc_show_bright = parse_bool(val),
                "cc_show_vol" => cfg.cc_show_vol = parse_bool(val),
                "cc_show_labels" => cfg.cc_show_labels = parse_bool(val),
                "cc_show_scrollbar" => cfg.cc_show_scrollbar = parse_bool(val),
                "cc_show_dividers" => cfg.cc_show_dividers = parse_bool(val),
                "cc_font_label" => cfg.cc_font_label = val.to_string(),
                "cc_font_val" => cfg.cc_font_val = val.to_string(),
                "cc_font_scale_pct" => if let Ok(v) = val.parse::<u8>() { cfg.cc_font_scale_pct = v.clamp(75, 135); },
                "cc_use_custom_color" => cfg.cc_use_custom_color = parse_bool(val),
                "cc_accent_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.cc_accent_rgb = c; },
                "cc_text_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.cc_text_rgb = c; },
                "cc_bg_rgb" => if let Some(c) = parse_hex_rgb(val) { cfg.cc_bg_rgb = c; },
                "dt_horology" => cfg.dt_horology = crate::horology_pbr::HorologyPartConfig::from_csv(val),
                "apps_horology" => cfg.apps_horology = crate::horology_pbr::HorologyPartConfig::from_csv(val),
                "vitals_horology" => cfg.vitals_horology = crate::horology_pbr::HorologyPartConfig::from_csv(val),
                "music_horology" => cfg.music_horology = crate::horology_pbr::HorologyPartConfig::from_csv(val),
                "cc_horology" => cfg.cc_horology = crate::horology_pbr::HorologyPartConfig::from_csv(val),
                "wallpaper_enabled" => cfg.wallpaper_enabled = parse_bool(val),
                "wallpaper_path" if !val.is_empty() => cfg.wallpaper_path = val.to_string(),
                "wallpaper_pause_maximized" => cfg.wallpaper_pause_maximized = parse_bool(val),
                "wallpaper_trim_memory" => cfg.wallpaper_trim_memory = parse_bool(val),
                "wallpaper_mute" => cfg.wallpaper_mute = parse_bool(val),
                "wallpaper_volume_pct" => if let Ok(v) = val.parse::<u8>() { cfg.wallpaper_volume_pct = v.min(100); },
                "wallpaper_fps_cap" => cfg.wallpaper_fps_cap = WallpaperFpsCap::from_str(val),
                "wallpaper_theme" => cfg.wallpaper_theme = LiveWallpaperTheme::from_str(val),
                "wallpaper_theme_variant" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.wallpaper_theme_variant = v.min(1);
                    }
                }
                "wallpaper_theme_speed_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.wallpaper_theme_speed_pct = v.clamp(25, 200);
                    }
                }
                "wallpaper_mouse_react" => cfg.wallpaper_mouse_react = parse_bool(val),
                "wallpaper_audio_react" => cfg.wallpaper_audio_react = parse_bool(val),
                "cosmos_show_info_hud" => cfg.cosmos_show_info_hud = parse_bool(val),
                "cosmos_show_scale_ruler" => cfg.cosmos_show_scale_ruler = parse_bool(val),
                "spatial_photo_clock" => cfg.spatial_photo_clock = parse_bool(val),
                "spatial_photo_date" => cfg.spatial_photo_date = parse_bool(val),
                "spatial_photo_depth_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_depth_pct = v.min(100);
                    }
                }
                "spatial_photo_glow_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_glow_pct = v.min(100);
                    }
                }
                "spatial_photo_motion_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_motion_pct = v.min(100);
                    }
                }
                "spatial_photo_mode" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_mode = v.min(5);
                    }
                }
                "spatial_photo_clock_style" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_clock_style = v.min(3);
                    }
                }
                "spatial_photo_clock_pos" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_clock_pos = v.min(3);
                    }
                }
                "spatial_photo_clock_scale" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_clock_scale = v.min(2);
                        // Upgrade legacy S/M/L scale when newer continuous `spatial_photo_clock_scale_pct` is not set
                        if cfg.spatial_photo_clock_scale_pct == 100 {
                            cfg.spatial_photo_clock_scale_pct = match cfg.spatial_photo_clock_scale {
                                0 => 78,
                                2 => 126,
                                _ => 100,
                            };
                        }
                    }
                }
                "spatial_photo_clock_art" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_clock_art = v.min(7);
                    }
                }
                "spatial_photo_clock_layout" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_clock_layout = v.min(2);
                    }
                }
                "spatial_photo_clock_scale_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_clock_scale_pct = v.clamp(55, 165);
                    }
                }
                "spatial_photo_clock_x_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_clock_x_pct = v.min(100);
                    }
                }
                "spatial_photo_clock_y_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_clock_y_pct = v.min(100);
                    }
                }
                "spatial_photo_clock_depth_z" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_clock_depth_z = v.min(100);
                    }
                }
                "spatial_photo_now_playing" => cfg.spatial_photo_now_playing = parse_bool(val),
                "spatial_photo_auto_director" => cfg.spatial_photo_auto_director = parse_bool(val),
                "spatial_photo_remix_slot" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_photo_remix_slot = v % 3;
                    }
                }
                "spatial_photo_ai_depth" => cfg.spatial_photo_ai_depth = parse_bool(val),
                "soundscape_track" => cfg.soundscape_track = SoundscapeTrack::from_str(val),
                "soundscape_volume_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.soundscape_volume_pct = v.min(100);
                    }
                }
                "soundscape_pause_on_media" => cfg.soundscape_pause_on_media = parse_bool(val),
                "soundscape_ignore_apps" => {
                    cfg.soundscape_ignore_apps = val.trim().to_string();
                }
                "soundscape_custom_path" => {
                    let p = val.trim();
                    cfg.soundscape_custom_path = p.to_string();
                }
                "secondary_wallpaper_theme" => {
                    cfg.secondary_wallpaper_theme = LiveWallpaperTheme::from_str(val);
                }
                "secondary_wallpaper_variant" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.secondary_wallpaper_variant = v.min(1);
                    }
                }
                "secondary_wallpaper_off" => cfg.secondary_wallpaper_off = parse_bool(val),
                "wallpaper_span_monitors" => cfg.wallpaper_span_monitors = parse_bool(val),
                "secondary_wallpaper_path" => {
                    cfg.secondary_wallpaper_path = val.trim().to_string();
                }
                "secondary_pause_covered" => cfg.secondary_pause_covered = parse_bool(val),
                "secondary_dock_edge" => {
                    let t = val.trim().to_ascii_lowercase();
                    cfg.secondary_dock_edge = if t.is_empty() || t == "inherit" || t == "none" || t == "match" {
                        None
                    } else {
                        Some(MacDockEdge::from_str(&t))
                    };
                }
                "secondary_dock_theme" => {
                    let t = val.trim().to_ascii_lowercase();
                    cfg.secondary_dock_theme = if t.is_empty() || t == "inherit" || t == "none" || t == "match" {
                        None
                    } else {
                        Some(TaskbarTheme::from_str(&t))
                    };
                }
                "secondary_dock_hidden" => cfg.secondary_dock_hidden = parse_bool(val),
                "secondary_widgets_mode" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.secondary_widgets_mode = v.min(2);
                    }
                }
                "secondary_show_datetime" => cfg.secondary_show_datetime = parse_bool(val),
                "secondary_show_apps" => cfg.secondary_show_apps = parse_bool(val),
                "secondary_show_vitals" => cfg.secondary_show_vitals = parse_bool(val),
                "secondary_show_music" => cfg.secondary_show_music = parse_bool(val),
                "secondary_show_cc" => cfg.secondary_show_cc = parse_bool(val),
                "secondary_ext_mask" => {
                    let s = val.trim();
                    let parsed = s
                        .strip_prefix("0x")
                        .or_else(|| s.strip_prefix("0X"))
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .or_else(|| s.parse::<u32>().ok());
                    if let Some(mask) = parsed {
                        for i in 0..EXT_WIDGET_COUNT {
                            cfg.secondary_ext_enabled[i] = ((mask >> i) & 1) != 0;
                        }
                    }
                }
                "secondary_custom_skins_mask" => {
                    let s = val.trim();
                    let parsed = s
                        .strip_prefix("0x")
                        .or_else(|| s.strip_prefix("0X"))
                        .and_then(|h| u64::from_str_radix(h, 16).ok())
                        .or_else(|| s.parse::<u64>().ok());
                    if let Some(mask) = parsed {
                        for i in 0..RainmeterSkinId::COUNT {
                            cfg.secondary_custom_skins_enabled[i] = ((mask >> i) & 1) != 0;
                        }
                    }
                }
                "primary_widgets_off" => cfg.primary_widgets_off = parse_bool(val),
                "widgets_pause_covered" => cfg.widgets_pause_covered = parse_bool(val),
                "multi_monitor_sync_all" => cfg.multi_monitor_sync_all = parse_bool(val),
                "spatial_playlist_folder" => {
                    cfg.spatial_playlist_folder = val.trim().to_string();
                }
                "spatial_playlist_enabled" => cfg.spatial_playlist_enabled = parse_bool(val),
                "spatial_playlist_interval_secs" => {
                    if let Ok(v) = val.parse::<u32>() {
                        cfg.spatial_playlist_interval_secs =
                            normalize_spatial_playlist_interval_secs(v);
                    }
                }
                "spatial_playlist_interval_mins" => {
                    if let Ok(v) = val.parse::<u32>() {
                        cfg.spatial_playlist_interval_secs =
                            normalize_spatial_playlist_interval_secs(v.saturating_mul(60));
                    }
                }
                "spatial_playlist_shuffle" => cfg.spatial_playlist_shuffle = parse_bool(val),
                "spatial_playlist_transition" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spatial_playlist_transition = v.min(8);
                    }
                }
                "smart_rules_enabled" => cfg.smart_rules_enabled = parse_bool(val),
                "smart_day_theme" => cfg.smart_day_theme = LiveWallpaperTheme::from_str(val),
                "smart_night_theme" => cfg.smart_night_theme = LiveWallpaperTheme::from_str(val),
                "smart_day_start_hour" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.smart_day_start_hour = v.min(23);
                    }
                }
                "smart_night_start_hour" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.smart_night_start_hour = v.min(23);
                    }
                }
                "smart_focus_eco_apps" => cfg.smart_focus_eco_apps = parse_bool(val),
                "notch_enabled" => cfg.notch_enabled = parse_bool(val),
                "notch_shape" => cfg.notch_shape = NotchShape::from_str(val),
                "notch_theme" => cfg.notch_theme = NotchTheme::from_str(val),
                "notch_idle_mode" => cfg.notch_idle_mode = NotchIdleMode::from_str(val),
                "notch_monitor" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.notch_monitor = v.min(8);
                    }
                }
                "notch_scale_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.notch_scale_pct = v.clamp(80, 130);
                    }
                }
                "notch_match_wallpaper" => cfg.notch_match_wallpaper = parse_bool(val),
                "notch_show_hud_alerts" => cfg.notch_show_hud_alerts = parse_bool(val),
                "notch_show_visualizer" => cfg.notch_show_visualizer = parse_bool(val),
                "notch_hide_fullscreen" => cfg.notch_hide_fullscreen = parse_bool(val),
                "notch_dodge_maximized" => cfg.notch_dodge_maximized = parse_bool(val),
                "notch_hover_expand" => cfg.notch_hover_expand = parse_bool(val),
                "notch_hover_delay_ms" => {
                    if let Ok(v) = val.parse::<u16>() {
                        cfg.notch_hover_delay_ms = v.min(400);
                    }
                }
                "notch_sneak_peek" => cfg.notch_sneak_peek = parse_bool(val),
                "notch_game_mode_style" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.notch_game_mode_style = v.min(1);
                    }
                }
                "notch_show_weather" => cfg.notch_show_weather = parse_bool(val),
                "notch_custom_accent_rgb" => cfg.notch_custom_accent_rgb = parse_hex_rgb(val),
                "notch_progress_style" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.notch_progress_style = v.min(3);
                    }
                }
                "notch_live_lyrics" => cfg.notch_live_lyrics = parse_bool(val),
                "notch_hide_win_osd" => cfg.notch_hide_win_osd = parse_bool(val),
                "notch_pet_mode" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.notch_pet_mode = v.min(3);
                    }
                }
                "notch_liquid_refraction" => cfg.notch_liquid_refraction = parse_bool(val),
                "notch_all_monitors" => cfg.notch_all_monitors = parse_bool(val),
                "notch_night_light_guard" => cfg.notch_night_light_guard = parse_bool(val),
                "notch_mirror_notifications" => cfg.notch_mirror_notifications = parse_bool(val),
                "notch_agent_feed" => cfg.notch_agent_feed = parse_bool(val),
                "notch_agent_gate_shell" => cfg.notch_agent_gate_shell = parse_bool(val),
                "notch_agent_gate_mode" => {
                    if let Ok(v) = val.trim().parse::<u8>() {
                        cfg.notch_agent_gate_mode = v.min(2);
                    }
                }
                "pomo_focus_mins" => {
                    if let Ok(v) = val.trim().parse::<u16>() {
                        cfg.pomo_focus_mins = if v == 0 { 0 } else { v.clamp(1, 180) };
                    }
                }
                "notch_per_app_rules" => cfg.notch_per_app_rules = val.trim().to_string(),
                "notch_render_watch_dir" => {
            cfg.notch_render_watch_dir = sanitize_render_watch_dir(val).unwrap_or_default();
        }
                "notch_edge_light_width" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.notch_edge_light_width = v.clamp(2, 14);
                    }
                }
                "notch_edge_light_warmth" => {
                    if let Ok(v) = val.parse::<i8>() {
                        cfg.notch_edge_light_warmth = v.clamp(-100, 100);
                    }
                }
                "notch_teleprompter_wpm" => {
                    if let Ok(v) = val.parse::<u16>() {
                        cfg.notch_teleprompter_wpm = v.clamp(60, 300);
                    }
                }
                "notch_teleprompter_hide_share" => cfg.notch_teleprompter_hide_share = parse_bool(val),
                "notch_teleprompter_script" => {
                    cfg.notch_teleprompter_script = val.replace("\\n", "\n");
                }
                "game_mode_pause" => cfg.game_mode_pause = parse_bool(val),
                "start_minimized" => cfg.start_minimized = parse_bool(val),
                "onboarding_done" => {
                    cfg.onboarding_done = parse_bool(val);
                    saw_onboarding = true;
                }
                "app_launch_count" => if let Ok(v) = val.parse::<u32>() { cfg.app_launch_count = v; },
                "store_review_dismissed" => cfg.store_review_dismissed = parse_bool(val),
                "auto_check_updates" => cfg.auto_check_updates = parse_bool(val),
                "last_update_check_epoch" => {
                    if let Ok(v) = val.parse::<u64>() {
                        cfg.last_update_check_epoch = v;
                    }
                }
                "mac_dock_enabled" => cfg.mac_dock_enabled = parse_bool(val),
                "mac_dock_edge" => cfg.mac_dock_edge = MacDockEdge::from_str(val),
                "mac_dock_hide" => cfg.mac_dock_hide = MacDockHideMode::from_str(val),
                "mac_dock_icon_size" => if let Ok(v) = val.parse::<u8>() { cfg.mac_dock_icon_size = v.clamp(24, 96); },
                "mac_dock_mag_pct" => if let Ok(v) = val.parse::<u16>() { cfg.mac_dock_mag_pct = v.clamp(100, 400); },
                "mac_dock_bounce" => cfg.mac_dock_bounce = parse_bool(val),
                "mac_dock_dots" => cfg.mac_dock_dots = parse_bool(val),
                "dock_tray_native_quick_settings" => cfg.dock_tray_native_quick_settings = parse_bool(val),
                "qs_show_connectivity" => cfg.qs_show_connectivity = parse_bool(val),
                "qs_show_toggles" => cfg.qs_show_toggles = parse_bool(val),
                "qs_show_actions" => cfg.qs_show_actions = parse_bool(val),
                "qs_show_media" => cfg.qs_show_media = parse_bool(val),
                "qs_show_brightness" => cfg.qs_show_brightness = parse_bool(val),
                "qs_show_volume" => cfg.qs_show_volume = parse_bool(val),
                "qs_show_battery" => cfg.qs_show_battery = parse_bool(val),
                "qs_show_audio_out" => cfg.qs_show_audio_out = parse_bool(val),
                "qs_show_settings_btn" => cfg.qs_show_settings_btn = parse_bool(val),
                "dock_hover_preview" => {
                    cfg.dock_hover_preview = parse_bool(val);
                    saw_dock_hover_preview = true;
                }
                "dock_thumb_delay_ms" => if let Ok(v) = val.parse::<u16>() { cfg.dock_thumb_delay_ms = v.min(5000); },
                "mac_dock_align_left" => cfg.mac_dock_align_left = parse_bool(val),
                "mac_dock_three_part" => cfg.mac_dock_three_part = parse_bool(val),
                "mac_dock_split_tray_right" => cfg.mac_dock_split_tray_right = parse_bool(val),
                "tb_custom_bg" => cfg.tb_custom_bg_rgb = parse_hex_rgb(val),
                "tb_custom_tray_bg" => cfg.tb_custom_tray_bg_rgb = parse_hex_rgb(val),
                "dock_bar_enabled" => {
                    cfg.dock_bar_enabled = parse_bool(val);
                    saw_dock_bar_enabled = true;
                }
                "clean_top_bar_enabled" => cfg.clean_top_bar_enabled = parse_bool(val),
                "clean_top_bar_edge" => cfg.clean_top_bar_edge = CleanTopBarEdge::from_str(val),
                "clean_top_bar_style" => cfg.clean_top_bar_style = CleanTopBarStyle::from_str(val),
                "clean_top_bar_desktop_only" => cfg.clean_top_bar_desktop_only = parse_bool(val),
                "top_bar_height_px" => if let Ok(v) = val.parse::<u8>() { cfg.top_bar_height_px = v.clamp(24, 42); },
                "top_bar_opacity_pct" => if let Ok(v) = val.parse::<u8>() { cfg.top_bar_opacity_pct = v.min(100); },
                "top_bar_custom_bg" => cfg.top_bar_custom_bg_rgb = parse_hex_rgb(val),
                "top_bar_custom_text" => cfg.top_bar_custom_text_rgb = parse_hex_rgb(val),
                "top_bar_show_app_menu" => cfg.top_bar_show_app_menu = parse_bool(val),
                "top_bar_global_menus" => cfg.top_bar_global_menus = parse_bool(val),
                "top_bar_show_hidden" => cfg.top_bar_show_hidden = parse_bool(val),
                "top_bar_show_sound" => cfg.top_bar_show_sound = parse_bool(val),
                "top_bar_show_wifi" => cfg.top_bar_show_wifi = parse_bool(val),
                "top_bar_show_battery" => cfg.top_bar_show_battery = parse_bool(val),
                "top_bar_show_search" => cfg.top_bar_show_search = parse_bool(val),
                "spotlight_hotkey_enabled" => cfg.spotlight_hotkey_enabled = parse_bool(val),
                "spotlight_theme" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.spotlight_theme = v.min(6);
                    }
                }
                "top_bar_show_cc" => cfg.top_bar_show_cc = parse_bool(val),
                "top_bar_show_clock" => cfg.top_bar_show_clock = parse_bool(val),
                "dock_hover_anim" => cfg.dock_hover_anim = DockHoverAnim::from_str(val),
                "dock_click_anim" => cfg.dock_click_anim = DockClickAnim::from_str(val),
                "dock_idle_anim" => cfg.dock_idle_anim = DockIdleAnim::from_str(val),
                "dock_win_fx" => cfg.dock_win_fx = WindowMinimizeFx::from_str(val),
                "dock_win_fx_speed_ms" => {
                    if let Ok(v) = val.parse::<u16>() {
                        cfg.dock_win_fx_speed_ms = v.clamp(160, 650);
                    }
                }
                "dock_win_fx_intensity_pct" => {
                    if let Ok(v) = val.parse::<u8>() {
                        cfg.dock_win_fx_intensity_pct = v.min(100);
                    }
                }
                "dock_win_fx_on_minimize" => cfg.dock_win_fx_on_minimize = parse_bool(val),
                "dock_win_fx_on_restore" => cfg.dock_win_fx_on_restore = parse_bool(val),
                "dock_win_fx_hook_native" => cfg.dock_win_fx_hook_native = parse_bool(val),
                "dock_sync_win_pins" => {
                    cfg.dock_sync_win_pins = parse_bool(val);
                    saw_dock_sync_flag = true;
                }
                "dock_pin_count" => {
                    if let Ok(n) = val.parse::<usize>() {
                        dock_pin_count = Some(n.min(MAX_PINNED_APPS));
                    }
                }
                "dock_custom_icon_count" => {
                    if let Ok(n) = val.parse::<usize>() {
                        dock_custom_icon_count = Some(n.min(MAX_DOCK_CUSTOM_ICONS));
                    }
                }
                // Phase 6: Modular Per-Widget Hyper-Customization keys
                "w_shelf_theme" => cfg.w_shelf.theme_override = TaskbarTheme::from_opt_str(val),
                "w_shelf_layout" => cfg.w_shelf.layout_override = DockLayoutKind::from_opt_str(val),
                "w_shelf_shape" => cfg.w_shelf.shape_override = DockShelfShape::from_opt_str(val),
                "w_shelf_art" => cfg.w_shelf.art_override = DockArtLayer::from_opt_str(val),
                "w_shelf_glass_pct" => if let Ok(v) = val.parse::<u8>() { cfg.w_shelf.glass_alpha_pct = v.clamp(0, 100); },
                "w_shelf_rim_pct" => if let Ok(v) = val.parse::<u8>() { cfg.w_shelf.rim_alpha_pct = v.clamp(0, 100); },
                "w_shelf_frame_pad" => if let Ok(v) = val.parse::<u8>() { cfg.w_shelf.frame_pad_px = v.clamp(0, 20); },
                "w_shelf_icon_gap" => if let Ok(v) = val.parse::<u8>() { cfg.w_shelf.icon_gap_px = v.clamp(0, 24); },
                "w_shelf_edge_margin" => if let Ok(v) = val.parse::<u8>() { cfg.w_shelf.edge_margin_px = v.clamp(0, 32); },
                "w_shelf_custom_bg" => cfg.w_shelf.custom_bg_rgb = parse_hex_rgb(val),
                "w_shelf_show_plate" => cfg.w_shelf.show_plate = parse_bool(val),
                "w_shelf_show_rim" => cfg.w_shelf.show_rim = parse_bool(val),
                "w_shelf_show_art" => cfg.w_shelf.show_art = parse_bool(val),

                "w_apps_theme" => cfg.w_apps.theme_override = TaskbarTheme::from_opt_str(val),
                "w_apps_card" => cfg.w_apps.card_style = DockSlotCardStyle::from_str(val),
                "w_apps_indicator" => cfg.w_apps.indicator_override = DockIndicatorStyle::from_opt_str(val),
                "w_apps_divider" => cfg.w_apps.divider_style = DockDividerStyle::from_str(val),
                "w_apps_labels" => cfg.w_apps.label_mode = DockRunningLabelMode::from_str(val),
                "w_apps_label_font_size" => if let Ok(v) = val.parse::<u8>() { cfg.w_apps.label_font_size_px = v.clamp(10, 20); },
                "w_apps_brand_glow" => cfg.w_apps.per_app_brand_glow = parse_bool(val),
                "w_apps_custom_glow" => cfg.w_apps.custom_glow_rgb = parse_hex_rgb(val),
                "w_apps_icon_inset" => if let Ok(v) = val.parse::<u8>() { cfg.w_apps.icon_inset_pct = v.clamp(0, 22); },
                "w_apps_custom_card_bg" => cfg.w_apps.custom_card_bg_rgb = parse_hex_rgb(val),
                "w_apps_custom_font" => cfg.w_apps.custom_font_rgb = parse_hex_rgb(val),
                "w_apps_count_badge" => cfg.w_apps.show_window_count_badge = parse_bool(val),
                "w_apps_mclick" => if let Ok(v) = val.parse::<u8>() { cfg.w_apps.middle_click_action = v.min(2); },
                "w_apps_wheel" => if let Ok(v) = val.parse::<u8>() { cfg.w_apps.wheel_action = v.min(1); },
                "w_apps_card_opacity" => if let Ok(v) = val.parse::<u8>() { cfg.w_apps.card_opacity_pct = v.min(100); },
                "w_apps_show_icons" => cfg.w_apps.show_icons = parse_bool(val),
                "w_apps_show_cards" => cfg.w_apps.show_cards = parse_bool(val),
                "w_apps_show_indicators" => cfg.w_apps.show_indicators = parse_bool(val),
                "w_apps_show_separators" => cfg.w_apps.show_separators = parse_bool(val),

                "w_clock_theme" => cfg.w_clock.theme_override = TaskbarTheme::from_opt_str(val),
                "w_clock_engine" => cfg.w_clock.engine = DockClockEngine::from_str(val),
                "w_clock_card_style" => cfg.w_clock.card_style = DockSlotCardStyle::from_str(val),
                "w_clock_24h" => {
                    let low = val.trim().to_ascii_lowercase();
                    cfg.w_clock.use_24h = if low == "inherit" || low == "none" || low.is_empty() {
                        None
                    } else {
                        Some(parse_bool(val))
                    };
                }
                "w_clock_show_time" => cfg.w_clock.show_time = parse_bool(val),
                "w_clock_seconds" => cfg.w_clock.show_seconds = parse_bool(val),
                "w_clock_date" => cfg.w_clock.show_date = parse_bool(val),
                "w_clock_weekday" => cfg.w_clock.show_weekday = parse_bool(val),
                "w_clock_accent" => cfg.w_clock.custom_accent_rgb = parse_hex_rgb(val),
                "w_clock_text" => cfg.w_clock.custom_text_rgb = parse_hex_rgb(val),
                "w_clock_custom_bg" => cfg.w_clock.custom_bg_rgb = parse_hex_rgb(val),
                "w_clock_scale_pct" => if let Ok(v) = val.parse::<u8>() { cfg.w_clock.font_scale_pct = v.clamp(75, 135); },
                "w_clock_tz_half_hr" => if let Ok(v) = val.parse::<i8>() { cfg.w_clock.tz_offset_half_hours = v.clamp(-24, 28); },
                "w_clock_wheel" => cfg.w_clock.wheel_action = DockClockWheelAction::from_str(val),

                "w_tray_theme" => cfg.w_tray.theme_override = TaskbarTheme::from_opt_str(val),
                "w_tray_card_style" => cfg.w_tray.card_style = DockSlotCardStyle::from_str(val),
                "w_tray_audio" => cfg.w_tray.audio_style = TrayAudioMeterStyle::from_str(val),
                "w_tray_battery" => cfg.w_tray.battery_style = TrayBatteryMeterStyle::from_str(val),
                "w_tray_net" => cfg.w_tray.net_style = TrayNetMeterStyle::from_str(val),
                "w_tray_osd" => cfg.w_tray.show_osd_on_scroll = parse_bool(val),
                "w_tray_wheel_step" => if let Ok(v) = val.parse::<u8>() { cfg.w_tray.wheel_step_pct = v.clamp(1, 10); },
                "w_tray_accent" => cfg.w_tray.custom_accent_rgb = parse_hex_rgb(val),
                "w_tray_custom_bg" => cfg.w_tray.custom_bg_rgb = parse_hex_rgb(val),
                "w_tray_custom_icon" => cfg.w_tray.custom_icon_rgb = parse_hex_rgb(val),
                "w_tray_show_hidden" => cfg.w_tray.show_hidden_chevron = parse_bool(val),
                "w_tray_show_net" => cfg.w_tray.show_net = parse_bool(val),
                "w_tray_show_audio" => cfg.w_tray.show_audio = parse_bool(val),
                "w_tray_show_battery" => cfg.w_tray.show_battery = parse_bool(val),
                "w_tray_show_emoji" => cfg.w_tray.show_emoji = parse_bool(val),
                "w_tray_show_input" => cfg.w_tray.show_input = parse_bool(val),

                "w_hud_mode" => cfg.w_hud.mode = HudWingMode::from_str(val),
                "w_hud_theme" => cfg.w_hud.theme_override = TaskbarTheme::from_opt_str(val),
                "w_hud_shape" => cfg.w_hud.shape = HudWingShape::from_str(val),
                "w_hud_content" => cfg.w_hud.content = HudTelemetryContent::from_str(val),
                "w_hud_prefix" => cfg.w_hud.custom_prefix = val.to_string(),
                "w_hud_width_pct" => if let Ok(v) = val.parse::<u8>() { cfg.w_hud.width_pct = v.clamp(40, 95); },
                "w_hud_alpha_pct" => if let Ok(v) = val.parse::<u8>() { cfg.w_hud.plate_alpha_pct = v.clamp(50, 100); },
                "w_hud_marquee" => cfg.w_hud.marquee_ticker = parse_bool(val),
                "w_hud_show_telemetry" => cfg.w_hud.show_telemetry = parse_bool(val),
                "w_hud_show_active_app" => cfg.w_hud.show_active_app = parse_bool(val),

                "w_util_theme" => cfg.w_util.theme_override = TaskbarTheme::from_opt_str(val),
                "w_util_start_style" => cfg.w_util.start_style = StartBadgeStyle::from_str(val),
                "w_util_custom_bg" => cfg.w_util.custom_bg_rgb = parse_hex_rgb(val),
                "w_util_custom_icon" => cfg.w_util.custom_icon_rgb = parse_hex_rgb(val),
                "w_util_show_start" => cfg.w_util.show_start = parse_bool(val),
                "w_util_show_search" => cfg.w_util.show_search = parse_bool(val),
                "w_util_show_taskview" => cfg.w_util.show_taskview = parse_bool(val),
                "w_util_show_trash" => cfg.w_util.show_trash = parse_bool(val),
                "w_util_show_studio" => cfg.w_util.show_studio = parse_bool(val),
                "w_util_show_sliver" => cfg.w_util.show_desktop_sliver = parse_bool(val),

                "canvas_schema" => {
                    if let Ok(v) = val.parse::<u8>() {
                        canvas_schema = v;
                    }
                }
                _ => {
                    if let Some(rest) = key.strip_prefix("dock_pin_") {
                        if let Some((idx_str, field)) = rest.split_once('_') {
                            if let Ok(idx) = idx_str.parse::<usize>() {
                                if idx < dock_pin_slots.len() {
                                    match field {
                                        "name" => dock_pin_slots[idx].0 = val.to_string(),
                                        "path" => dock_pin_slots[idx].1 = val.to_string(),
                                        _ => {}
                                    }
                                }
                            }
                        }
                    } else if let Some(rest) = key.strip_prefix("dock_custom_icon_") {
                        if let Some((idx_str, field)) = rest.split_once('_') {
                            if let Ok(idx) = idx_str.parse::<usize>() {
                                if idx < dock_custom_icon_slots.len() {
                                    match field {
                                        "key" => dock_custom_icon_slots[idx].0 = val.to_string(),
                                        "path" => dock_custom_icon_slots[idx].1 = val.to_string(),
                                        _ => {}
                                    }
                                }
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("dt_tr_") {
                        if let (Ok(idx), Some(tr)) = (idx_s.parse::<usize>(), ClockElemTransform::from_csv(val)) {
                            if idx < cfg.dt_elem_transforms.len() {
                                cfg.dt_elem_transforms[idx] = tr;
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("dt_elem_font_") {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            if idx < cfg.dt_elem_fonts.len() {
                                cfg.dt_elem_fonts[idx] = val.to_string();
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("apps_elem_font_") {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            if idx < cfg.apps_elem_fonts.len() {
                                cfg.apps_elem_fonts[idx] = val.to_string();
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("apps_elem_") {
                        if let (Ok(idx), Some(tr)) = (idx_s.parse::<usize>(), ClockElemTransform::from_csv(val)) {
                            if idx < cfg.apps_elem_transforms.len() {
                                cfg.apps_elem_transforms[idx] = tr;
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("vitals_elem_font_") {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            if idx < cfg.vitals_elem_fonts.len() {
                                cfg.vitals_elem_fonts[idx] = val.to_string();
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("vitals_elem_") {
                        if let (Ok(idx), Some(tr)) = (idx_s.parse::<usize>(), ClockElemTransform::from_csv(val)) {
                            if idx < cfg.vitals_elem_transforms.len() {
                                cfg.vitals_elem_transforms[idx] = tr;
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("music_elem_font_") {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            if idx < cfg.music_elem_fonts.len() {
                                cfg.music_elem_fonts[idx] = val.to_string();
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("music_elem_") {
                        if let (Ok(idx), Some(tr)) = (idx_s.parse::<usize>(), ClockElemTransform::from_csv(val)) {
                            if idx < cfg.music_elem_transforms.len() {
                                cfg.music_elem_transforms[idx] = tr;
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("cc_elem_font_") {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            if idx < cfg.cc_elem_fonts.len() {
                                cfg.cc_elem_fonts[idx] = val.to_string();
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("cc_elem_") {
                        if let (Ok(idx), Some(tr)) = (idx_s.parse::<usize>(), ClockElemTransform::from_csv(val)) {
                            if idx < cfg.cc_elem_transforms.len() {
                                cfg.cc_elem_transforms[idx] = tr;
                            }
                        }
                    } else if let Some(rest) = key.strip_prefix("ext_elem_font_") {
                        if let Some((w_s, i_s)) = rest.split_once('_') {
                            if let (Ok(wi), Ok(ei)) = (w_s.parse::<usize>(), i_s.parse::<usize>()) {
                                pending_ext_fonts.push((wi, ei, val.to_string()));
                            }
                        }
                    } else if let Some(rest) = key.strip_prefix("ext_elem_") {
                        if let Some((w_s, i_s)) = rest.split_once('_') {
                            if let (Ok(wi), Ok(ei), Some(tr)) = (
                                w_s.parse::<usize>(),
                                i_s.parse::<usize>(),
                                ClockElemTransform::from_csv(val),
                            ) {
                                pending_ext_elems.push((wi, ei, tr));
                            }
                        }
                    } else if let Some(rest) = key.strip_prefix("app_") {
                        if let Some((idx_str, field)) = rest.split_once('_') {
                            if let Ok(idx) = idx_str.parse::<usize>() {
                                if idx < dynamic_slots.len() {
                                    match field {
                                        "name" => dynamic_slots[idx].0 = val.to_string(),
                                        "path" => dynamic_slots[idx].1 = val.to_string(),
                                        "dx" => {
                                            if let Ok(d) = val.parse::<i32>() {
                                                dynamic_slots[idx].2 = d.clamp(-1280, 1280);
                                            }
                                        }
                                        "dy" => {
                                            if let Ok(d) = val.parse::<i32>() {
                                                dynamic_slots[idx].3 = d.clamp(-800, 800);
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("ext_horology_") {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            pending_ext_horology.push((
                                idx,
                                crate::horology_pbr::HorologyPartConfig::from_csv(val),
                            ));
                        }
                    } else if let Some(idx_s) = key.strip_prefix("ext_widget_") {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            if let Some(id) = ExtWidgetId::from_idx(idx) {
                                cfg.ext_widgets[idx] = ExtWidgetConfig::from_csv(id, val);
                            }
                        }
                    } else if let Some(idx_s) = key.strip_prefix("custom_skin_") {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            if let Some(id) = RainmeterSkinId::from_idx(idx) {
                                cfg.custom_skins[idx] = RainmeterSkinConfig::from_csv(id, val);
                            }
                        }
                    } else if let Some(_idx_s) = key.strip_prefix("user_skin_") {
                        if let Some(us) = UserSkinConfig::from_pipe_line(val) {
                            if let Some(existing) = cfg.find_user_skin_mut(&us.id) {
                                *existing = us;
                            } else if cfg.user_skins.len() < 32 {
                                cfg.user_skins.push(us);
                            }
                        }
                    } else if key == "notes_title" {
                        let t = val.replace("â€”", "-").replace("â€“", "-");
                        let t = t.trim();
                        if !t.is_empty() {
                            cfg.notes_title = t.to_string();
                        }
                    } else if key == "world_clock_cities" {
                        for (i, part) in val.split('|').take(4).enumerate() {
                            let c = part.trim();
                            if !c.is_empty() {
                                cfg.world_clock_cities[i] = c.to_string();
                            }
                        }
                    } else if key == "note_item_count" {
                        if let Ok(cnt) = val.parse::<usize>() {
                            cfg.notes_items.truncate(cnt.min(12));
                        }
                    } else if let Some(idx_s) = key.strip_prefix("note_item_") {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            if idx < 12 {
                                if let Some((d_s, txt)) = val.split_once('|') {
                                    let done = d_s.trim() == "1";
                                    let fixed = txt.replace("â€”", "-").replace("â€“", "-");
                                    let clean_t = fixed.trim().to_string();
                                    if !clean_t.is_empty() {
                                        if idx < cfg.notes_items.len() {
                                            cfg.notes_items[idx] = (done, clean_t);
                                        } else {
                                            cfg.notes_items.push((done, clean_t));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if !saw_anim_fps {
        cfg.set_anim_fps(AppConfig::DEFAULT_ANIM_FPS);
    }
    if !saw_dock_bar_enabled {
        cfg.dock_bar_enabled = cfg.clean_top_bar_enabled;
    }
    if cfg.mac_dock_enabled && cfg.mac_dock_hide == MacDockHideMode::SmartAutoHide {
        cfg.mac_dock_hide = MacDockHideMode::AlwaysVisible;
    }

    if canvas_schema < 6 {
        if !cfg.music_elem_transforms[4].is_default() && cfg.music_elem_transforms[5].is_default() {
            cfg.music_elem_transforms[5] = cfg.music_elem_transforms[4];
            cfg.music_elem_transforms[4] = ClockElemTransform::default();
        }
        if !cfg.music_elem_fonts[4].is_empty() && cfg.music_elem_fonts[5].is_empty() {
            cfg.music_elem_fonts[5] = std::mem::take(&mut cfg.music_elem_fonts[4]);
        }
        if !cfg.cc_elem_transforms[4].is_default() && cfg.cc_elem_transforms[5].is_default() {
            cfg.cc_elem_transforms[5] = cfg.cc_elem_transforms[4];
            cfg.cc_elem_transforms[4] = ClockElemTransform::default();
        }
        if !cfg.cc_elem_fonts[4].is_empty() && cfg.cc_elem_fonts[5].is_empty() {
            cfg.cc_elem_fonts[5] = std::mem::take(&mut cfg.cc_elem_fonts[4]);
        }
    }

    for (wi, ei, tr) in pending_ext_elems {
        let target_ei = if canvas_schema < 6 && ei == 4 { 5 } else { ei };
        if wi < cfg.ext_widgets.len() && target_ei < cfg.ext_widgets[wi].elem_transforms.len() {
            cfg.ext_widgets[wi].elem_transforms[target_ei] = tr;
        }
    }
    for (wi, ei, f) in pending_ext_fonts {
        let target_ei = if canvas_schema < 6 && ei == 4 { 5 } else { ei };
        if wi < cfg.ext_widgets.len() && target_ei < cfg.ext_widgets[wi].elem_fonts.len() {
            cfg.ext_widgets[wi].elem_fonts[target_ei] = f;
        }
    }
    for (wi, hp) in pending_ext_horology {
        if wi < cfg.ext_widgets.len() {
            cfg.ext_widgets[wi].horology = hp;
        }
    }

    if let Some(cnt) = app_count {
        cfg.apps.clear();
        for (name, p, dx, dy) in dynamic_slots.into_iter().take(cnt) {
            if !name.is_empty() || !p.is_empty() {
                cfg.apps.push(AppShortcut {
                    name,
                    path: p,
                    offset_x: dx,
                    offset_y: dy,
                });
            }
        }
    } else if saw_legacy {
        cfg.apps.clear();
        for (name, p) in legacy_slots {
            if !name.is_empty() || !p.is_empty() {
                cfg.apps.push(AppShortcut {
                    name,
                    path: p,
                    offset_x: 0,
                    offset_y: 0,
                });
            }
        }
    }

    if !saw_per_widget_match {
        if let Some(true) = legacy_dynamic_accent {
            cfg.tb_match_wallpaper = true;
            cfg.dt_match_wallpaper = true;
            cfg.apps_match_wallpaper = true;
            cfg.vitals_match_wallpaper = true;
            cfg.music_match_wallpaper = true;
            cfg.cc_match_wallpaper = true;
        }
    }
    if saw_viz_color_mode {
        cfg.tb_match_wallpaper = cfg.tb_viz_color_mode == VizColorMode::MatchWallpaper;
    } else if cfg.tb_match_wallpaper {
        cfg.tb_viz_color_mode = VizColorMode::MatchWallpaper;
    }
    if !saw_onboarding {
        cfg.onboarding_done = true;
    }
    if !saw_dock_hover_preview && cfg.dock_thumb_delay_ms == 0 {
        cfg.dock_hover_preview = false;
    }

    if let Some(dcnt) = dock_pin_count {
        cfg.mac_dock_pinned.clear();
        for (name, p) in dock_pin_slots.into_iter().take(dcnt) {
            if !name.is_empty() || !p.is_empty() {
                cfg.mac_dock_pinned.push(AppShortcut {
                    name,
                    path: p,
                    offset_x: 0,
                    offset_y: 0,
                });
            }
        }
    }
    if let Some(icnt) = dock_custom_icon_count {
        cfg.dock_custom_icons.clear();
        for (k, p) in dock_custom_icon_slots.into_iter().take(icnt) {
            if !k.is_empty() && !p.is_empty() {
                cfg.set_dock_custom_icon(&k, &p);
            }
        }
    }
    (cfg, app_count, saw_per_widget_match, saw_dock_sync_flag)
}

static SAVE_IO_LOCK: Mutex<()> = Mutex::new(());
static ASYNC_SAVE_QUEUE: OnceLock<Arc<(Mutex<Option<(PathBuf, String)>>, Condvar)>> =
    OnceLock::new();

fn write_config_data_atomic(path: &Path, data: &str) {
    let _guard = SAVE_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if write_atomic_synced(path, data).is_ok() {
        let bak = config_sibling_path(path, ".bak");
        let _ = write_atomic_synced(&bak, data);
    }
}

fn async_save_queue() -> &'static Arc<(Mutex<Option<(PathBuf, String)>>, Condvar)> {
    ASYNC_SAVE_QUEUE.get_or_init(|| {
        let q = Arc::new((Mutex::new(None::<(PathBuf, String)>), Condvar::new()));
        let q_worker = Arc::clone(&q);
        let _ = std::thread::Builder::new()
            .name("autumn-cfg-save".into())
            .spawn(move || loop {
                let pending = {
                    let (lock, cv) = &*q_worker;
                    let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                    while g.is_none() {
                        g = cv.wait(g).unwrap_or_else(|e| e.into_inner());
                    }
                    g.take()
                };
                if let Some((path, data)) = pending {
                    write_config_data_atomic(&path, &data);
                }
            });
        q
    })
}

fn serialize_config_for_target_path(cfg: &AppConfig, path: &Path) -> String {
    if let Some(dir) = path.parent() {
        if is_portable_data_dir(dir) {
            let mut localized = cfg.clone();
            let _ = localize_pins_for_portable_in(&mut localized.mac_dock_pinned, dir);
            let _ = localize_pins_for_portable_in(&mut localized.apps, dir);
            return serialize_config_ini(&localized);
        }
    }
    serialize_config_ini(cfg)
}

pub fn save_config_to_path(cfg: &AppConfig, path: &Path) {
    let data = serialize_config_for_target_path(cfg, path);
    write_config_data_atomic(path, &data);
}

pub fn save_config(cfg: &AppConfig) {
    if cfg!(test) {
        return;
    }
    save_config_to_path(cfg, &config_path());
}

/// Non-blocking single-slot coalescing save for interactive Studio/widget editing.
/// Serializes on the caller thread (~0.05 ms) and offloads NTFS `sync_all` + atomic
/// `.tmp`/`.bak` renames to a single persistent background worker so the UI thread never stalls.
pub fn save_config_async(cfg: &AppConfig) {
    if cfg!(test) {
        return;
    }
    save_config_to_path_async(cfg, &config_path());
}

pub fn save_config_to_path_async(cfg: &AppConfig, path: &Path) {
    let data = serialize_config_for_target_path(cfg, path);
    let (lock, cv) = &**async_save_queue();
    {
        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some((path.to_path_buf(), data));
    }
    cv.notify_one();
}

/// Cancels any stale queued async snapshot and flushes `cfg` synchronously (used on exit/shutdown).
pub fn flush_pending_config_save(cfg: &AppConfig) {
    if let Some(q) = ASYNC_SAVE_QUEUE.get() {
        let mut g = q.0.lock().unwrap_or_else(|e| e.into_inner());
        *g = None;
    }
    save_config(cfg);
}

pub fn serialize_config_ini(cfg: &AppConfig) -> String {
    let b = |x: bool| if x { 1 } else { 0 };
    let clean = |s: &str| s.replace(['\r', '\n'], " ");
    let mut out = String::new();
    out.push_str("[AutumnStudioV5]\n");
    out.push_str(&format!("active_suite={}\n", clean(&cfg.active_suite)));
    out.push_str(&format!("mode={}\n", cfg.mode.as_str()));
    out.push_str(&format!("tb_theme={}\n", cfg.tb_theme.as_str()));
    out.push_str(&format!("pill_mode={}\n", cfg.pill_mode.as_str()));
    out.push_str(&format!("surface_mode={}\n", cfg.surface_mode.as_str()));
    out.push_str(&format!("tint_alpha={}\n", cfg.tint_alpha));
    out.push_str(&format!("amber_border={}\n", b(cfg.amber_border)));
    out.push_str(&format!("corner_radius={}\n", cfg.corner_radius));
    out.push_str(&format!("tb_viz_style={}\n", cfg.tb_viz_style.as_str()));
    out.push_str(&format!("tb_viz_opacity={}\n", cfg.tb_viz_opacity));
    out.push_str(&format!("tb_viz_mirror={}\n", b(cfg.tb_viz_mirror)));
    out.push_str(&format!("tb_viz_color_mode={}\n", cfg.tb_viz_color_mode.as_str()));
    out.push_str(&format!(
        "tb_viz_accent_rgb=0x{:06X}\n",
        cfg.tb_viz_accent_rgb & 0x00FF_FFFF
    ));
    out.push_str(&format!("tb_hover_react={}\n", b(cfg.tb_hover_react)));
    out.push_str(&format!("tb_ambient_anim={}\n", b(cfg.tb_ambient_anim)));
    out.push_str(&format!("tb_show_backdrop={}\n", b(cfg.tb_show_backdrop)));
    out.push_str(&format!("tb_show_rim={}\n", b(cfg.tb_show_rim)));
    out.push_str(&format!("tb_show_fx={}\n", b(cfg.tb_show_fx)));
    out.push_str(&format!("viz_eco_fps={}\n", b(cfg.viz_eco_fps)));
    out.push_str(&format!("performance_mode={}\n", cfg.performance_mode.as_str()));
    out.push_str(&format!("dt_hover_fx={}\n", cfg.dt_hover_fx.as_str()));
    out.push_str(&format!("apps_hover_fx={}\n", cfg.apps_hover_fx.as_str()));
    out.push_str(&format!("vitals_hover_fx={}\n", cfg.vitals_hover_fx.as_str()));
    out.push_str(&format!("music_hover_fx={}\n", cfg.music_hover_fx.as_str()));
    out.push_str(&format!("cc_hover_fx={}\n", cfg.cc_hover_fx.as_str()));
    out.push_str(&format!("widgets_enabled={}\n", b(cfg.widgets_enabled)));
    out.push_str(&format!("taskbar_enabled={}\n", b(cfg.taskbar_enabled)));
    out.push_str(&format!("widgets_locked={}\n", b(cfg.widgets_locked)));
    out.push_str(&format!("widgets_monitor_idx={}\n", cfg.widgets_monitor_idx));
    out.push_str(&format!(
        "secondary_display_enabled={}\n",
        b(cfg.secondary_display_enabled)
    ));
    out.push_str(&format!("studio_theme={}\n", cfg.studio_theme.as_str()));
    out.push_str(&format!("studio_scale_pct={}\n", cfg.studio_scale_pct));
    out.push_str(&format!(
        "studio_font_scale_pct={}\n",
        cfg.studio_font_scale_pct
    ));
    out.push_str(&format!("app_language={}\n", cfg.app_language.code()));
    out.push_str(&format!("widgets_24h={}\n", b(cfg.widgets_24h)));
    out.push_str(&format!("widgets_hover_react={}\n", b(cfg.widgets_hover_react)));
    out.push_str(&format!("widgets_live_material={}\n", b(cfg.widgets_live_material)));
    out.push_str(&format!("show_datetime={}\n", b(cfg.show_datetime)));
    out.push_str(&format!("show_apps={}\n", b(cfg.show_apps)));
    out.push_str(&format!("show_vitals={}\n", b(cfg.show_vitals)));
    out.push_str(&format!("show_music={}\n", b(cfg.show_music)));
    out.push_str(&format!("show_cc={}\n", b(cfg.show_cc)));

    out.push_str(&format!("dt_x={}\n", cfg.dt_x));
    out.push_str(&format!("dt_y={}\n", cfg.dt_y));
    out.push_str(&format!("apps_x={}\n", cfg.apps_x));
    out.push_str(&format!("apps_y={}\n", cfg.apps_y));
    out.push_str(&format!("vitals_x={}\n", cfg.vitals_x));
    out.push_str(&format!("vitals_y={}\n", cfg.vitals_y));
    out.push_str(&format!("music_x={}\n", cfg.music_x));
    out.push_str(&format!("music_y={}\n", cfg.music_y));
    out.push_str(&format!("cc_x={}\n", cfg.cc_x));
    out.push_str(&format!("cc_y={}\n", cfg.cc_y));

    out.push_str(&format!("dt_scale_pct={}\n", cfg.dt_scale_pct));
    out.push_str(&format!("dt_show_plate={}\n", b(cfg.dt_show_plate)));
    out.push_str(&format!("dt_show_clock={}\n", b(cfg.dt_show_clock)));
    out.push_str(&format!("dt_glass_alpha={}\n", cfg.dt_glass_alpha));
    out.push_str(&format!("dt_rim_alpha={}\n", cfg.dt_rim_alpha));
    out.push_str(&format!("dt_show_spine={}\n", b(cfg.dt_show_spine)));
    out.push_str(&format!("dt_show_orb={}\n", b(cfg.dt_show_orb)));
    out.push_str(&format!("dt_style={}\n", cfg.dt_style.as_str()));
    out.push_str(&format!("dt_align={}\n", cfg.dt_align.as_str()));
    out.push_str(&format!("dt_show_seconds={}\n", b(cfg.dt_show_seconds)));
    out.push_str(&format!("dt_show_ampm={}\n", b(cfg.dt_show_ampm)));
    out.push_str(&format!("dt_show_weekday={}\n", b(cfg.dt_show_weekday)));
    out.push_str(&format!("dt_show_date={}\n", b(cfg.dt_show_date)));
    out.push_str(&format!("dt_corner_radius={}\n", cfg.dt_corner_radius));
    out.push_str(&format!("dt_letter_spacing={}\n", cfg.dt_letter_spacing));
    out.push_str(&format!("dt_font_day={}\n", clean(&cfg.dt_font_day)));
    out.push_str(&format!("dt_font_script={}\n", clean(&cfg.dt_font_script)));
    out.push_str(&format!("dt_font_clock={}\n", clean(&cfg.dt_font_clock)));
    out.push_str(&format!("dt_font_sub={}\n", clean(&cfg.dt_font_sub)));
    out.push_str(&format!("dt_use_custom_color={}\n", b(cfg.dt_use_custom_color)));
    out.push_str(&format!("dt_accent_rgb=0x{:06X}\n", cfg.dt_accent_rgb & 0x00FF_FFFF));
    out.push_str(&format!("dt_digits_rgb=0x{:06X}\n", cfg.dt_digits_rgb & 0x00FF_FFFF));
    out.push_str(&format!("dt_script_rgb=0x{:06X}\n", cfg.dt_script_rgb & 0x00FF_FFFF));
    out.push_str(&format!("dt_bg_rgb=0x{:06X}\n", cfg.dt_bg_rgb & 0x00FF_FFFF));
    let write_elems = |out: &mut String, prefix: &str, f_prefix: &str, trs: &[ClockElemTransform], fonts: &[String]| {
        for (i, tr) in trs.iter().enumerate() {
            if !tr.is_default() {
                out.push_str(&format!("{}{}={}\n", prefix, i, tr.to_csv()));
            }
        }
        for (i, f) in fonts.iter().enumerate() {
            if !f.trim().is_empty() {
                out.push_str(&format!("{}{}={}\n", f_prefix, i, clean(f)));
            }
        }
    };
    write_elems(&mut out, "dt_tr_", "dt_elem_font_", &cfg.dt_elem_transforms, &cfg.dt_elem_fonts);
    write_elems(&mut out, "apps_elem_", "apps_elem_font_", &cfg.apps_elem_transforms, &cfg.apps_elem_fonts);
    write_elems(&mut out, "vitals_elem_", "vitals_elem_font_", &cfg.vitals_elem_transforms, &cfg.vitals_elem_fonts);
    write_elems(&mut out, "music_elem_", "music_elem_font_", &cfg.music_elem_transforms, &cfg.music_elem_fonts);
    write_elems(&mut out, "cc_elem_", "cc_elem_font_", &cfg.cc_elem_transforms, &cfg.cc_elem_fonts);
    out.push_str(&format!("tb_match_wallpaper={}\n", b(cfg.tb_match_wallpaper)));
    out.push_str(&format!("dt_match_wallpaper={}\n", b(cfg.dt_match_wallpaper)));
    out.push_str(&format!("apps_match_wallpaper={}\n", b(cfg.apps_match_wallpaper)));
    out.push_str(&format!("vitals_match_wallpaper={}\n", b(cfg.vitals_match_wallpaper)));
    out.push_str(&format!("music_match_wallpaper={}\n", b(cfg.music_match_wallpaper)));
    out.push_str(&format!("cc_match_wallpaper={}\n", b(cfg.cc_match_wallpaper)));

    out.push_str(&format!("apps_scale_pct={}\n", cfg.apps_scale_pct));
    out.push_str(&format!("apps_glass_alpha={}\n", cfg.apps_glass_alpha));
    out.push_str(&format!("apps_rim_alpha={}\n", cfg.apps_rim_alpha));
    out.push_str(&format!("apps_show_add_tile={}\n", b(cfg.apps_show_add_tile)));
    out.push_str(&format!("apps_match_theme={}\n", b(cfg.apps_match_theme)));
    out.push_str(&format!("apps_individual_move={}\n", b(cfg.apps_individual_move)));
    let cnt = cfg.apps.len().min(12);
    out.push_str(&format!("app_count={}\n", cnt));
    for (i, app) in cfg.apps.iter().take(cnt).enumerate() {
        out.push_str(&format!("app_{}_name={}\n", i, clean(&app.name)));
        out.push_str(&format!("app_{}_path={}\n", i, clean(&app.path)));
        out.push_str(&format!("app_{}_dx={}\n", i, app.offset_x));
        out.push_str(&format!("app_{}_dy={}\n", i, app.offset_y));
    }

    out.push_str(&format!("vitals_scale_pct={}\n", cfg.vitals_scale_pct));
    out.push_str(&format!("vitals_glass_alpha={}\n", cfg.vitals_glass_alpha));
    out.push_str(&format!("vitals_rim_alpha={}\n", cfg.vitals_rim_alpha));
    out.push_str(&format!("vitals_show_cpu={}\n", b(cfg.vitals_show_cpu)));
    out.push_str(&format!("vitals_show_ram={}\n", b(cfg.vitals_show_ram)));
    out.push_str(&format!("vitals_show_power={}\n", b(cfg.vitals_show_power)));
    out.push_str(&format!("vitals_show_buttons={}\n", b(cfg.vitals_show_buttons)));
    out.push_str(&format!("vitals_style={}\n", cfg.vitals_style));
    out.push_str(&format!("vitals_corner_radius={}\n", cfg.vitals_corner_radius));
    out.push_str(&format!("vitals_show_plate={}\n", b(cfg.vitals_show_plate)));
    out.push_str(&format!("vitals_show_dividers={}\n", b(cfg.vitals_show_dividers)));
    out.push_str(&format!("vitals_show_bars={}\n", b(cfg.vitals_show_bars)));
    out.push_str(&format!("vitals_font_val={}\n", clean(&cfg.vitals_font_val)));
    out.push_str(&format!("vitals_font_lbl={}\n", clean(&cfg.vitals_font_lbl)));
    out.push_str(&format!("vitals_font_scale_pct={}\n", cfg.vitals_font_scale_pct));
    out.push_str(&format!("vitals_use_custom_color={}\n", b(cfg.vitals_use_custom_color)));
    out.push_str(&format!("vitals_accent_rgb=0x{:06X}\n", cfg.vitals_accent_rgb & 0x00FF_FFFF));
    out.push_str(&format!("vitals_text_rgb=0x{:06X}\n", cfg.vitals_text_rgb & 0x00FF_FFFF));
    out.push_str(&format!("vitals_bg_rgb=0x{:06X}\n", cfg.vitals_bg_rgb & 0x00FF_FFFF));

    out.push_str(&format!("apps_cols={}\n", cfg.apps_cols));
    out.push_str(&format!("apps_tile_shape={}\n", cfg.apps_tile_shape));
    out.push_str(&format!("apps_corner_radius={}\n", cfg.apps_corner_radius));
    out.push_str(&format!("apps_show_plate={}\n", b(cfg.apps_show_plate)));
    out.push_str(&format!("apps_show_tiles={}\n", b(cfg.apps_show_tiles)));
    out.push_str(&format!("apps_show_labels={}\n", b(cfg.apps_show_labels)));
    out.push_str(&format!("apps_show_dots={}\n", b(cfg.apps_show_dots)));
    out.push_str(&format!("apps_font_label={}\n", clean(&cfg.apps_font_label)));
    out.push_str(&format!("apps_font_scale_pct={}\n", cfg.apps_font_scale_pct));
    out.push_str(&format!("apps_use_custom_color={}\n", b(cfg.apps_use_custom_color)));
    out.push_str(&format!("apps_accent_rgb=0x{:06X}\n", cfg.apps_accent_rgb & 0x00FF_FFFF));
    out.push_str(&format!("apps_text_rgb=0x{:06X}\n", cfg.apps_text_rgb & 0x00FF_FFFF));
    out.push_str(&format!("apps_bg_rgb=0x{:06X}\n", cfg.apps_bg_rgb & 0x00FF_FFFF));

    out.push_str(&format!("music_style={}\n", cfg.music_style.as_str()));
    out.push_str(&format!("music_scale_pct={}\n", cfg.music_scale_pct));
    out.push_str(&format!("music_glass_alpha={}\n", cfg.music_glass_alpha));
    out.push_str(&format!("music_rim_alpha={}\n", cfg.music_rim_alpha));
    out.push_str(&format!("music_show_viz={}\n", b(cfg.music_show_viz)));
    out.push_str(&format!("music_corner_radius={}\n", cfg.music_corner_radius));
    out.push_str(&format!("music_show_plate={}\n", b(cfg.music_show_plate)));
    out.push_str(&format!("music_show_cover={}\n", b(cfg.music_show_cover)));
    out.push_str(&format!("music_show_title={}\n", b(cfg.music_show_title)));
    out.push_str(&format!("music_show_artist={}\n", b(cfg.music_show_artist)));
    out.push_str(&format!("music_show_controls={}\n", b(cfg.music_show_controls)));
    out.push_str(&format!("music_show_badge={}\n", b(cfg.music_show_badge)));
    out.push_str(&format!("music_font_title={}\n", clean(&cfg.music_font_title)));
    out.push_str(&format!("music_font_artist={}\n", clean(&cfg.music_font_artist)));
    out.push_str(&format!("music_font_scale_pct={}\n", cfg.music_font_scale_pct));
    out.push_str(&format!("music_use_custom_color={}\n", b(cfg.music_use_custom_color)));
    out.push_str(&format!("music_accent_rgb=0x{:06X}\n", cfg.music_accent_rgb & 0x00FF_FFFF));
    out.push_str(&format!("music_text_rgb=0x{:06X}\n", cfg.music_text_rgb & 0x00FF_FFFF));
    out.push_str(&format!("music_bg_rgb=0x{:06X}\n", cfg.music_bg_rgb & 0x00FF_FFFF));

    out.push_str(&format!("cc_scale_pct={}\n", cfg.cc_scale_pct));
    out.push_str(&format!("cc_glass_alpha={}\n", cfg.cc_glass_alpha));
    out.push_str(&format!("cc_rim_alpha={}\n", cfg.cc_rim_alpha));
    out.push_str(&format!("cc_tile_style={}\n", cfg.cc_tile_style));
    out.push_str(&format!("cc_corner_radius={}\n", cfg.cc_corner_radius));
    out.push_str(&format!("cc_show_plate={}\n", b(cfg.cc_show_plate)));
    out.push_str(&format!("cc_show_tiles={}\n", b(cfg.cc_show_tiles)));
    out.push_str(&format!("cc_show_bright={}\n", b(cfg.cc_show_bright)));
    out.push_str(&format!("cc_show_vol={}\n", b(cfg.cc_show_vol)));
    out.push_str(&format!("cc_show_labels={}\n", b(cfg.cc_show_labels)));
    out.push_str(&format!("cc_show_scrollbar={}\n", b(cfg.cc_show_scrollbar)));
    out.push_str(&format!("cc_show_dividers={}\n", b(cfg.cc_show_dividers)));
    out.push_str(&format!("cc_font_label={}\n", clean(&cfg.cc_font_label)));
    out.push_str(&format!("cc_font_val={}\n", clean(&cfg.cc_font_val)));
    out.push_str(&format!("cc_font_scale_pct={}\n", cfg.cc_font_scale_pct));
    out.push_str(&format!("cc_use_custom_color={}\n", b(cfg.cc_use_custom_color)));
    out.push_str(&format!("cc_accent_rgb=0x{:06X}\n", cfg.cc_accent_rgb & 0x00FF_FFFF));
    out.push_str(&format!("cc_text_rgb=0x{:06X}\n", cfg.cc_text_rgb & 0x00FF_FFFF));
    out.push_str(&format!("cc_bg_rgb=0x{:06X}\n", cfg.cc_bg_rgb & 0x00FF_FFFF));
    if !cfg.dt_horology.is_default() {
        out.push_str(&format!("dt_horology={}\n", cfg.dt_horology.to_csv()));
    }
    if !cfg.apps_horology.is_default() {
        out.push_str(&format!("apps_horology={}\n", cfg.apps_horology.to_csv()));
    }
    if !cfg.vitals_horology.is_default() {
        out.push_str(&format!("vitals_horology={}\n", cfg.vitals_horology.to_csv()));
    }
    if !cfg.music_horology.is_default() {
        out.push_str(&format!("music_horology={}\n", cfg.music_horology.to_csv()));
    }
    if !cfg.cc_horology.is_default() {
        out.push_str(&format!("cc_horology={}\n", cfg.cc_horology.to_csv()));
    }

    out.push_str(&format!("wallpaper_enabled={}\n", b(cfg.wallpaper_enabled)));
    out.push_str(&format!("wallpaper_path={}\n", clean(&cfg.wallpaper_path)));
    out.push_str(&format!("wallpaper_pause_maximized={}\n", b(cfg.wallpaper_pause_maximized)));
    out.push_str(&format!("wallpaper_trim_memory={}\n", b(cfg.wallpaper_trim_memory)));
    out.push_str(&format!("wallpaper_mute={}\n", b(cfg.wallpaper_mute)));
    out.push_str(&format!("wallpaper_volume_pct={}\n", cfg.wallpaper_volume_pct));
    out.push_str(&format!("wallpaper_fps_cap={}\n", cfg.wallpaper_fps_cap.as_str()));
    out.push_str(&format!("wallpaper_theme={}\n", cfg.wallpaper_theme.as_str()));
    out.push_str(&format!("wallpaper_theme_variant={}\n", cfg.wallpaper_theme_variant.min(1)));
    out.push_str(&format!(
        "wallpaper_theme_speed_pct={}\n",
        cfg.wallpaper_theme_speed_pct.clamp(25, 200)
    ));
    out.push_str(&format!(
        "wallpaper_mouse_react={}\n",
        b(cfg.wallpaper_mouse_react)
    ));
    out.push_str(&format!(
        "wallpaper_audio_react={}\n",
        b(cfg.wallpaper_audio_react)
    ));
    out.push_str(&format!(
        "cosmos_show_info_hud={}\n",
        b(cfg.cosmos_show_info_hud)
    ));
    out.push_str(&format!(
        "cosmos_show_scale_ruler={}\n",
        b(cfg.cosmos_show_scale_ruler)
    ));
    out.push_str(&format!(
        "spatial_photo_clock={}\n",
        b(cfg.spatial_photo_clock)
    ));
    out.push_str(&format!(
        "spatial_photo_date={}\n",
        b(cfg.spatial_photo_date)
    ));
    out.push_str(&format!(
        "spatial_photo_depth_pct={}\n",
        cfg.spatial_photo_depth_pct.min(100)
    ));
    out.push_str(&format!(
        "spatial_photo_glow_pct={}\n",
        cfg.spatial_photo_glow_pct.min(100)
    ));
    out.push_str(&format!(
        "spatial_photo_motion_pct={}\n",
        cfg.spatial_photo_motion_pct.min(100)
    ));
    out.push_str(&format!(
        "spatial_photo_mode={}\n",
        cfg.spatial_photo_mode.min(5)
    ));
    out.push_str(&format!(
        "spatial_photo_clock_style={}\n",
        cfg.spatial_photo_clock_style.min(3)
    ));
    out.push_str(&format!(
        "spatial_photo_clock_pos={}\n",
        cfg.spatial_photo_clock_pos.min(3)
    ));
    out.push_str(&format!(
        "spatial_photo_clock_scale={}\n",
        cfg.spatial_photo_clock_scale.min(2)
    ));
    out.push_str(&format!(
        "spatial_photo_clock_art={}\n",
        cfg.spatial_photo_clock_art.min(7)
    ));
    out.push_str(&format!(
        "spatial_photo_clock_layout={}\n",
        cfg.spatial_photo_clock_layout.min(2)
    ));
    out.push_str(&format!(
        "spatial_photo_clock_scale_pct={}\n",
        cfg.spatial_photo_clock_scale_pct.clamp(55, 165)
    ));
    out.push_str(&format!(
        "spatial_photo_clock_x_pct={}\n",
        cfg.spatial_photo_clock_x_pct.min(100)
    ));
    out.push_str(&format!(
        "spatial_photo_clock_y_pct={}\n",
        cfg.spatial_photo_clock_y_pct.min(100)
    ));
    out.push_str(&format!(
        "spatial_photo_clock_depth_z={}\n",
        cfg.spatial_photo_clock_depth_z.min(100)
    ));
    out.push_str(&format!(
        "spatial_photo_now_playing={}\n",
        b(cfg.spatial_photo_now_playing)
    ));
    out.push_str(&format!(
        "spatial_photo_auto_director={}\n",
        b(cfg.spatial_photo_auto_director)
    ));
    out.push_str(&format!(
        "spatial_photo_remix_slot={}\n",
        cfg.spatial_photo_remix_slot % 3
    ));
    out.push_str(&format!(
        "spatial_photo_ai_depth={}\n",
        b(cfg.spatial_photo_ai_depth)
    ));
    out.push_str(&format!("soundscape_track={}\n", cfg.soundscape_track.as_str()));
    out.push_str(&format!(
        "soundscape_volume_pct={}\n",
        cfg.soundscape_volume_pct.min(100)
    ));
    out.push_str(&format!(
        "soundscape_pause_on_media={}\n",
        b(cfg.soundscape_pause_on_media)
    ));
    if !cfg.soundscape_ignore_apps.trim().is_empty() {
        out.push_str(&format!(
            "soundscape_ignore_apps={}\n",
            cfg.soundscape_ignore_apps.replace(['\r', '\n'], "")
        ));
    }
    out.push_str(&format!(
        "soundscape_custom_path={}\n",
        clean(&cfg.soundscape_custom_path)
    ));
    out.push_str(&format!(
        "secondary_wallpaper_theme={}\n",
        cfg.secondary_wallpaper_theme.as_str()
    ));
    out.push_str(&format!(
        "secondary_wallpaper_variant={}\n",
        cfg.secondary_wallpaper_variant.min(1)
    ));
    out.push_str(&format!(
        "secondary_wallpaper_off={}\n",
        b(cfg.secondary_wallpaper_off)
    ));
    out.push_str(&format!(
        "wallpaper_span_monitors={}\n",
        b(cfg.wallpaper_span_monitors)
    ));
    out.push_str(&format!(
        "secondary_wallpaper_path={}\n",
        clean(&cfg.secondary_wallpaper_path)
    ));
    out.push_str(&format!(
        "secondary_pause_covered={}\n",
        b(cfg.secondary_pause_covered)
    ));
    out.push_str(&format!(
        "secondary_dock_edge={}\n",
        cfg.secondary_dock_edge
            .map(|e| e.as_str())
            .unwrap_or("inherit")
    ));
    out.push_str(&format!(
        "secondary_dock_theme={}\n",
        cfg.secondary_dock_theme
            .map(|t| t.as_str())
            .unwrap_or("inherit")
    ));
    out.push_str(&format!(
        "secondary_dock_hidden={}\n",
        b(cfg.secondary_dock_hidden)
    ));
    out.push_str(&format!(
        "secondary_widgets_mode={}\n",
        cfg.secondary_widgets_mode.min(2)
    ));
    out.push_str(&format!(
        "secondary_show_datetime={}\n",
        b(cfg.secondary_show_datetime)
    ));
    out.push_str(&format!(
        "secondary_show_apps={}\n",
        b(cfg.secondary_show_apps)
    ));
    out.push_str(&format!(
        "secondary_show_vitals={}\n",
        b(cfg.secondary_show_vitals)
    ));
    out.push_str(&format!(
        "secondary_show_music={}\n",
        b(cfg.secondary_show_music)
    ));
    out.push_str(&format!(
        "secondary_show_cc={}\n",
        b(cfg.secondary_show_cc)
    ));
    let mut sec_ext_mask = 0u32;
    for i in 0..EXT_WIDGET_COUNT {
        if cfg.secondary_ext_enabled[i] {
            sec_ext_mask |= 1u32 << i;
        }
    }
    out.push_str(&format!("secondary_ext_mask=0x{:X}\n", sec_ext_mask));
    let mut sec_skins_mask = 0u64;
    for i in 0..RainmeterSkinId::COUNT {
        if cfg.secondary_custom_skins_enabled[i] {
            sec_skins_mask |= 1u64 << i;
        }
    }
    out.push_str(&format!("secondary_custom_skins_mask=0x{:X}\n", sec_skins_mask));
    out.push_str(&format!(
        "primary_widgets_off={}\n",
        b(cfg.primary_widgets_off)
    ));
    out.push_str(&format!(
        "widgets_pause_covered={}\n",
        b(cfg.widgets_pause_covered)
    ));
    out.push_str(&format!(
        "multi_monitor_sync_all={}\n",
        b(cfg.multi_monitor_sync_all)
    ));
    out.push_str(&format!(
        "spatial_playlist_folder={}\n",
        clean(&cfg.spatial_playlist_folder)
    ));
    out.push_str(&format!(
        "spatial_playlist_enabled={}\n",
        b(cfg.spatial_playlist_enabled)
    ));
    out.push_str(&format!(
        "spatial_playlist_interval_secs={}\n",
        normalize_spatial_playlist_interval_secs(cfg.spatial_playlist_interval_secs)
    ));
    out.push_str(&format!(
        "spatial_playlist_shuffle={}\n",
        b(cfg.spatial_playlist_shuffle)
    ));
    out.push_str(&format!(
        "spatial_playlist_transition={}\n",
        cfg.spatial_playlist_transition.min(8)
    ));
    out.push_str(&format!(
        "smart_rules_enabled={}\n",
        b(cfg.smart_rules_enabled)
    ));
    out.push_str(&format!(
        "smart_day_theme={}\n",
        cfg.smart_day_theme.as_str()
    ));
    out.push_str(&format!(
        "smart_night_theme={}\n",
        cfg.smart_night_theme.as_str()
    ));
    out.push_str(&format!(
        "smart_day_start_hour={}\n",
        cfg.smart_day_start_hour.min(23)
    ));
    out.push_str(&format!(
        "smart_night_start_hour={}\n",
        cfg.smart_night_start_hour.min(23)
    ));
    out.push_str(&format!(
        "smart_focus_eco_apps={}\n",
        b(cfg.smart_focus_eco_apps)
    ));
    out.push_str(&format!("notch_enabled={}\n", b(cfg.notch_enabled)));
    out.push_str(&format!("notch_shape={}\n", cfg.notch_shape.as_str()));
    out.push_str(&format!("notch_theme={}\n", cfg.notch_theme.as_str()));
    out.push_str(&format!("notch_idle_mode={}\n", cfg.notch_idle_mode.as_str()));
    out.push_str(&format!("notch_monitor={}\n", cfg.notch_monitor.min(8)));
    out.push_str(&format!("notch_scale_pct={}\n", cfg.notch_scale_pct.clamp(80, 130)));
    out.push_str(&format!("notch_match_wallpaper={}\n", b(cfg.notch_match_wallpaper)));
    out.push_str(&format!("notch_show_hud_alerts={}\n", b(cfg.notch_show_hud_alerts)));
    out.push_str(&format!("notch_show_visualizer={}\n", b(cfg.notch_show_visualizer)));
    out.push_str(&format!("notch_hide_fullscreen={}\n", b(cfg.notch_hide_fullscreen)));
    out.push_str(&format!("notch_dodge_maximized={}\n", b(cfg.notch_dodge_maximized)));
    out.push_str(&format!("notch_hover_expand={}\n", b(cfg.notch_hover_expand)));
    out.push_str(&format!("notch_hover_delay_ms={}\n", cfg.notch_hover_delay_ms.min(400)));
    out.push_str(&format!("notch_sneak_peek={}\n", b(cfg.notch_sneak_peek)));
    out.push_str(&format!("notch_game_mode_style={}\n", cfg.notch_game_mode_style.min(1)));
    out.push_str(&format!("notch_show_weather={}\n", b(cfg.notch_show_weather)));
    if let Some(rgb) = cfg.notch_custom_accent_rgb {
        out.push_str(&format!("notch_custom_accent_rgb=0x{:06X}\n", rgb & 0x00FF_FFFF));
    } else {
        out.push_str("notch_custom_accent_rgb=none\n");
    }
    out.push_str(&format!("notch_progress_style={}\n", cfg.notch_progress_style.min(3)));
    out.push_str(&format!("notch_live_lyrics={}\n", b(cfg.notch_live_lyrics)));
    out.push_str(&format!("notch_hide_win_osd={}\n", b(cfg.notch_hide_win_osd)));
    out.push_str(&format!("notch_pet_mode={}\n", cfg.notch_pet_mode.min(3)));
    out.push_str(&format!("notch_liquid_refraction={}\n", b(cfg.notch_liquid_refraction)));
    out.push_str(&format!("notch_all_monitors={}\n", b(cfg.notch_all_monitors)));
    out.push_str(&format!("notch_night_light_guard={}\n", b(cfg.notch_night_light_guard)));
    out.push_str(&format!("notch_mirror_notifications={}\n", b(cfg.notch_mirror_notifications)));
    out.push_str(&format!("notch_agent_feed={}\n", b(cfg.notch_agent_feed)));
    out.push_str(&format!("notch_agent_gate_shell={}\n", b(cfg.notch_agent_gate_shell)));
    out.push_str(&format!("notch_agent_gate_mode={}\n", cfg.notch_agent_gate_mode.min(2)));
    out.push_str(&format!(
        "pomo_focus_mins={}\n",
        if cfg.pomo_focus_mins == 0 { 0 } else { cfg.pomo_focus_mins.clamp(1, 180) }
    ));
    out.push_str(&format!("notch_per_app_rules={}\n", cfg.notch_per_app_rules.replace(['\r', '\n'], "")));
    out.push_str(&format!("notch_render_watch_dir={}\n", cfg.notch_render_watch_dir.replace(['\r', '\n'], "")));
    out.push_str(&format!("notch_edge_light_width={}\n", cfg.notch_edge_light_width.clamp(2, 14)));
    out.push_str(&format!("notch_edge_light_warmth={}\n", cfg.notch_edge_light_warmth.clamp(-100, 100)));
    out.push_str(&format!("notch_teleprompter_wpm={}\n", cfg.notch_teleprompter_wpm.clamp(60, 300)));
    out.push_str(&format!("notch_teleprompter_hide_share={}\n", b(cfg.notch_teleprompter_hide_share)));
    out.push_str(&format!(
        "notch_teleprompter_script={}\n",
        cfg.notch_teleprompter_script.replace('\r', "").replace('\n', "\\n")
    ));
    out.push_str(&format!("game_mode_pause={}\n", b(cfg.game_mode_pause)));
    out.push_str(&format!("start_minimized={}\n", b(cfg.start_minimized)));
    out.push_str(&format!("onboarding_done={}\n", b(cfg.onboarding_done)));
    out.push_str(&format!("app_launch_count={}\n", cfg.app_launch_count));
    out.push_str(&format!(
        "store_review_dismissed={}\n",
        b(cfg.store_review_dismissed)
    ));
    out.push_str(&format!(
        "auto_check_updates={}\n",
        b(cfg.auto_check_updates)
    ));
    out.push_str(&format!(
        "last_update_check_epoch={}\n",
        cfg.last_update_check_epoch
    ));
    for (i, ew) in cfg.ext_widgets.iter().enumerate() {
        out.push_str(&format!("ext_widget_{}={}\n", i, ew.to_csv()));
        if !ew.horology.is_default() {
            out.push_str(&format!("ext_horology_{}={}\n", i, ew.horology.to_csv()));
        }
        write_elems(
            &mut out,
            &format!("ext_elem_{}_", i),
            &format!("ext_elem_font_{}_", i),
            &ew.elem_transforms,
            &ew.elem_fonts,
        );
    }
    out.push_str(&format!(
        "world_clock_cities={}|{}|{}|{}\n",
        clean(&cfg.world_clock_cities[0]),
        clean(&cfg.world_clock_cities[1]),
        clean(&cfg.world_clock_cities[2]),
        clean(&cfg.world_clock_cities[3]),
    ));
    out.push_str(&format!("notes_title={}\n", clean(&cfg.notes_title)));
    let ncnt = cfg.notes_items.len().min(8);
    out.push_str(&format!("note_item_count={}\n", ncnt));
    for (i, (done, txt)) in cfg.notes_items.iter().take(8).enumerate() {
        out.push_str(&format!("note_item_{}={}|{}\n", i, b(*done), clean(txt)));
    }
    out.push_str(&format!("mac_dock_enabled={}\n", b(cfg.mac_dock_enabled)));
    out.push_str(&format!("mac_dock_edge={}\n", cfg.mac_dock_edge.as_str()));
    out.push_str(&format!("mac_dock_hide={}\n", cfg.mac_dock_hide.as_str()));
    out.push_str(&format!("mac_dock_icon_size={}\n", cfg.mac_dock_icon_size));
    out.push_str(&format!("mac_dock_mag_pct={}\n", cfg.mac_dock_mag_pct));
    out.push_str(&format!("mac_dock_bounce={}\n", b(cfg.mac_dock_bounce)));
    out.push_str(&format!("mac_dock_dots={}\n", b(cfg.mac_dock_dots)));
    out.push_str(&format!("dock_tray_native_quick_settings={}\n", b(cfg.dock_tray_native_quick_settings)));
    out.push_str(&format!("qs_show_connectivity={}\n", b(cfg.qs_show_connectivity)));
    out.push_str(&format!("qs_show_toggles={}\n", b(cfg.qs_show_toggles)));
    out.push_str(&format!("qs_show_actions={}\n", b(cfg.qs_show_actions)));
    out.push_str(&format!("qs_show_media={}\n", b(cfg.qs_show_media)));
    out.push_str(&format!("qs_show_brightness={}\n", b(cfg.qs_show_brightness)));
    out.push_str(&format!("qs_show_volume={}\n", b(cfg.qs_show_volume)));
    out.push_str(&format!("qs_show_battery={}\n", b(cfg.qs_show_battery)));
    out.push_str(&format!("qs_show_audio_out={}\n", b(cfg.qs_show_audio_out)));
    out.push_str(&format!("qs_show_settings_btn={}\n", b(cfg.qs_show_settings_btn)));
    out.push_str(&format!("dock_hover_preview={}\n", b(cfg.dock_hover_preview)));
    out.push_str(&format!("dock_thumb_delay_ms={}\n", cfg.dock_thumb_delay_ms.min(5000)));
    out.push_str(&format!("mac_dock_align_left={}\n", b(cfg.mac_dock_align_left)));
    out.push_str(&format!("mac_dock_three_part={}\n", b(cfg.mac_dock_three_part)));
    out.push_str(&format!("mac_dock_split_tray_right={}\n", b(cfg.mac_dock_split_tray_right)));
    out.push_str(&format!("dock_bar_enabled={}\n", b(cfg.dock_bar_enabled)));
    out.push_str(&format!("clean_top_bar_enabled={}\n", b(cfg.clean_top_bar_enabled)));
    out.push_str(&format!("clean_top_bar_edge={}\n", cfg.clean_top_bar_edge.as_str()));
    out.push_str(&format!("clean_top_bar_style={}\n", cfg.clean_top_bar_style.as_str()));
    out.push_str(&format!("clean_top_bar_desktop_only={}\n", b(cfg.clean_top_bar_desktop_only)));
    out.push_str(&format!("top_bar_height_px={}\n", cfg.top_bar_height_px.clamp(24, 42)));
    out.push_str(&format!("top_bar_opacity_pct={}\n", cfg.top_bar_opacity_pct.min(100)));
    out.push_str(&format!("top_bar_show_app_menu={}\n", b(cfg.top_bar_show_app_menu)));
    out.push_str(&format!("top_bar_global_menus={}\n", b(cfg.top_bar_global_menus)));
    out.push_str(&format!("top_bar_show_hidden={}\n", b(cfg.top_bar_show_hidden)));
    out.push_str(&format!("top_bar_show_sound={}\n", b(cfg.top_bar_show_sound)));
    out.push_str(&format!("top_bar_show_wifi={}\n", b(cfg.top_bar_show_wifi)));
    out.push_str(&format!("top_bar_show_battery={}\n", b(cfg.top_bar_show_battery)));
    out.push_str(&format!("top_bar_show_search={}\n", b(cfg.top_bar_show_search)));
    out.push_str(&format!("spotlight_hotkey_enabled={}\n", b(cfg.spotlight_hotkey_enabled)));
    out.push_str(&format!("spotlight_theme={}\n", cfg.spotlight_theme.min(6)));
    out.push_str(&format!("top_bar_show_cc={}\n", b(cfg.top_bar_show_cc)));
    out.push_str(&format!("top_bar_show_clock={}\n", b(cfg.top_bar_show_clock)));
    out.push_str(&format!("dock_hover_anim={}\n", cfg.dock_hover_anim.as_str()));
    out.push_str(&format!("dock_click_anim={}\n", cfg.dock_click_anim.as_str()));
    out.push_str(&format!("dock_idle_anim={}\n", cfg.dock_idle_anim.as_str()));
    out.push_str(&format!("dock_win_fx={}\n", cfg.dock_win_fx.as_str()));
    out.push_str(&format!("dock_win_fx_speed_ms={}\n", cfg.dock_win_fx_speed_ms.clamp(160, 650)));
    out.push_str(&format!("dock_win_fx_intensity_pct={}\n", cfg.dock_win_fx_intensity_pct.min(100)));
    out.push_str(&format!("dock_win_fx_on_minimize={}\n", b(cfg.dock_win_fx_on_minimize)));
    out.push_str(&format!("dock_win_fx_on_restore={}\n", b(cfg.dock_win_fx_on_restore)));
    out.push_str(&format!("dock_win_fx_hook_native={}\n", b(cfg.dock_win_fx_hook_native)));
    for (i, skin) in cfg.custom_skins.iter().enumerate() {
        out.push_str(&format!("custom_skin_{}={}\n", i, skin.to_csv()));
    }
    for (i, us) in cfg.user_skins.iter().take(32).enumerate() {
        out.push_str(&format!("user_skin_{}={}\n", i, us.to_pipe_line()));
    }
    out.push_str(&format!("dock_sync_win_pins={}\n", b(cfg.dock_sync_win_pins)));
    let dcnt = cfg.mac_dock_pinned.len().min(MAX_PINNED_APPS);
    out.push_str(&format!("dock_pin_count={}\n", dcnt));
    for (i, app) in cfg.mac_dock_pinned.iter().take(dcnt).enumerate() {
        out.push_str(&format!("dock_pin_{}_name={}\n", i, clean(&app.name)));
        out.push_str(&format!("dock_pin_{}_path={}\n", i, clean(&app.path)));
    }

    let opt_hex = |opt: Option<u32>| match opt {
        Some(rgb) => format!("0x{:06X}", rgb & 0x00FF_FFFF),
        None => "none".to_string(),
    };
    out.push_str(&format!("tb_custom_bg={}\n", opt_hex(cfg.tb_custom_bg_rgb)));
    out.push_str(&format!("tb_custom_tray_bg={}\n", opt_hex(cfg.tb_custom_tray_bg_rgb)));
    out.push_str(&format!("top_bar_custom_bg={}\n", opt_hex(cfg.top_bar_custom_bg_rgb)));
    out.push_str(&format!("top_bar_custom_text={}\n", opt_hex(cfg.top_bar_custom_text_rgb)));
    let icnt = cfg.dock_custom_icons.len().min(MAX_DOCK_CUSTOM_ICONS);
    out.push_str(&format!("dock_custom_icon_count={}\n", icnt));
    for (i, (k, p)) in cfg.dock_custom_icons.iter().take(icnt).enumerate() {
        out.push_str(&format!("dock_custom_icon_{}_key={}\n", i, clean(k)));
        out.push_str(&format!("dock_custom_icon_{}_path={}\n", i, clean(p)));
    }

    out.push_str("\n[widget.shelf]\n");
    out.push_str(&format!("w_shelf_theme={}\n", TaskbarTheme::opt_to_str(cfg.w_shelf.theme_override)));
    out.push_str(&format!("w_shelf_layout={}\n", cfg.w_shelf.layout_override.map(|x| x.as_str()).unwrap_or("inherit")));
    out.push_str(&format!("w_shelf_shape={}\n", cfg.w_shelf.shape_override.map(|x| x.as_str()).unwrap_or("inherit")));
    out.push_str(&format!("w_shelf_art={}\n", cfg.w_shelf.art_override.map(|x| x.as_str()).unwrap_or("inherit")));
    out.push_str(&format!("w_shelf_glass_pct={}\n", cfg.w_shelf.glass_alpha_pct));
    out.push_str(&format!("w_shelf_rim_pct={}\n", cfg.w_shelf.rim_alpha_pct));
    out.push_str(&format!("w_shelf_frame_pad={}\n", cfg.w_shelf.frame_pad_px.min(20)));
    out.push_str(&format!("w_shelf_icon_gap={}\n", cfg.w_shelf.icon_gap_px.min(24)));
    out.push_str(&format!("w_shelf_edge_margin={}\n", cfg.w_shelf.edge_margin_px.min(32)));
    out.push_str(&format!("w_shelf_custom_bg={}\n", opt_hex(cfg.w_shelf.custom_bg_rgb)));
    out.push_str(&format!("w_shelf_show_plate={}\n", b(cfg.w_shelf.show_plate)));
    out.push_str(&format!("w_shelf_show_rim={}\n", b(cfg.w_shelf.show_rim)));
    out.push_str(&format!("w_shelf_show_art={}\n", b(cfg.w_shelf.show_art)));

    out.push_str("\n[widget.dock_apps]\n");
    out.push_str(&format!("w_apps_theme={}\n", TaskbarTheme::opt_to_str(cfg.w_apps.theme_override)));
    out.push_str(&format!("w_apps_card={}\n", cfg.w_apps.card_style.as_str()));
    out.push_str(&format!("w_apps_indicator={}\n", cfg.w_apps.indicator_override.map(|x| x.as_str()).unwrap_or("inherit")));
    out.push_str(&format!("w_apps_divider={}\n", cfg.w_apps.divider_style.as_str()));
    out.push_str(&format!("w_apps_labels={}\n", cfg.w_apps.label_mode.as_str()));
    out.push_str(&format!("w_apps_label_font_size={}\n", cfg.w_apps.label_font_size_px.clamp(10, 20)));
    out.push_str(&format!("w_apps_brand_glow={}\n", b(cfg.w_apps.per_app_brand_glow)));
    out.push_str(&format!("w_apps_custom_glow={}\n", opt_hex(cfg.w_apps.custom_glow_rgb)));
    out.push_str(&format!("w_apps_icon_inset={}\n", cfg.w_apps.icon_inset_pct.min(22)));
    out.push_str(&format!("w_apps_custom_card_bg={}\n", opt_hex(cfg.w_apps.custom_card_bg_rgb)));
    out.push_str(&format!("w_apps_custom_font={}\n", opt_hex(cfg.w_apps.custom_font_rgb)));
    out.push_str(&format!("w_apps_count_badge={}\n", b(cfg.w_apps.show_window_count_badge)));
    out.push_str(&format!("w_apps_mclick={}\n", cfg.w_apps.middle_click_action));
    out.push_str(&format!("w_apps_wheel={}\n", cfg.w_apps.wheel_action));
    out.push_str(&format!("w_apps_card_opacity={}\n", cfg.w_apps.card_opacity_pct.min(100)));
    out.push_str(&format!("w_apps_show_icons={}\n", b(cfg.w_apps.show_icons)));
    out.push_str(&format!("w_apps_show_cards={}\n", b(cfg.w_apps.show_cards)));
    out.push_str(&format!("w_apps_show_indicators={}\n", b(cfg.w_apps.show_indicators)));
    out.push_str(&format!("w_apps_show_separators={}\n", b(cfg.w_apps.show_separators)));

    out.push_str("\n[widget.clock]\n");
    out.push_str(&format!("w_clock_theme={}\n", TaskbarTheme::opt_to_str(cfg.w_clock.theme_override)));
    out.push_str(&format!("w_clock_engine={}\n", cfg.w_clock.engine.as_str()));
    out.push_str(&format!("w_clock_card_style={}\n", cfg.w_clock.card_style.as_str()));
    out.push_str(&format!(
        "w_clock_24h={}\n",
        match cfg.w_clock.use_24h {
            Some(true) => "1",
            Some(false) => "0",
            None => "inherit",
        }
    ));
    out.push_str(&format!("w_clock_show_time={}\n", b(cfg.w_clock.show_time)));
    out.push_str(&format!("w_clock_seconds={}\n", b(cfg.w_clock.show_seconds)));
    out.push_str(&format!("w_clock_date={}\n", b(cfg.w_clock.show_date)));
    out.push_str(&format!("w_clock_weekday={}\n", b(cfg.w_clock.show_weekday)));
    out.push_str(&format!("w_clock_accent={}\n", opt_hex(cfg.w_clock.custom_accent_rgb)));
    out.push_str(&format!("w_clock_text={}\n", opt_hex(cfg.w_clock.custom_text_rgb)));
    out.push_str(&format!("w_clock_custom_bg={}\n", opt_hex(cfg.w_clock.custom_bg_rgb)));
    out.push_str(&format!("w_clock_scale_pct={}\n", cfg.w_clock.font_scale_pct));
    out.push_str(&format!("w_clock_tz_half_hr={}\n", cfg.w_clock.tz_offset_half_hours));
    out.push_str(&format!("w_clock_wheel={}\n", cfg.w_clock.wheel_action.as_str()));

    out.push_str("\n[widget.tray]\n");
    out.push_str(&format!("w_tray_theme={}\n", TaskbarTheme::opt_to_str(cfg.w_tray.theme_override)));
    out.push_str(&format!("w_tray_card_style={}\n", cfg.w_tray.card_style.as_str()));
    out.push_str(&format!("w_tray_audio={}\n", cfg.w_tray.audio_style.as_str()));
    out.push_str(&format!("w_tray_battery={}\n", cfg.w_tray.battery_style.as_str()));
    out.push_str(&format!("w_tray_net={}\n", cfg.w_tray.net_style.as_str()));
    out.push_str(&format!("w_tray_osd={}\n", b(cfg.w_tray.show_osd_on_scroll)));
    out.push_str(&format!("w_tray_wheel_step={}\n", cfg.w_tray.wheel_step_pct));
    out.push_str(&format!("w_tray_accent={}\n", opt_hex(cfg.w_tray.custom_accent_rgb)));
    out.push_str(&format!("w_tray_custom_bg={}\n", opt_hex(cfg.w_tray.custom_bg_rgb)));
    out.push_str(&format!("w_tray_custom_icon={}\n", opt_hex(cfg.w_tray.custom_icon_rgb)));
    out.push_str(&format!("w_tray_show_hidden={}\n", b(cfg.w_tray.show_hidden_chevron)));
    out.push_str(&format!("w_tray_show_net={}\n", b(cfg.w_tray.show_net)));
    out.push_str(&format!("w_tray_show_audio={}\n", b(cfg.w_tray.show_audio)));
    out.push_str(&format!("w_tray_show_battery={}\n", b(cfg.w_tray.show_battery)));
    out.push_str(&format!("w_tray_show_emoji={}\n", b(cfg.w_tray.show_emoji)));
    out.push_str(&format!("w_tray_show_input={}\n", b(cfg.w_tray.show_input)));

    out.push_str("\n[widget.hud]\n");
    out.push_str(&format!("w_hud_mode={}\n", cfg.w_hud.mode.as_str()));
    out.push_str(&format!("w_hud_theme={}\n", TaskbarTheme::opt_to_str(cfg.w_hud.theme_override)));
    out.push_str(&format!("w_hud_shape={}\n", cfg.w_hud.shape.as_str()));
    out.push_str(&format!("w_hud_content={}\n", cfg.w_hud.content.as_str()));
    out.push_str(&format!("w_hud_prefix={}\n", clean(&cfg.w_hud.custom_prefix)));
    out.push_str(&format!("w_hud_width_pct={}\n", cfg.w_hud.width_pct));
    out.push_str(&format!("w_hud_alpha_pct={}\n", cfg.w_hud.plate_alpha_pct));
    out.push_str(&format!("w_hud_marquee={}\n", b(cfg.w_hud.marquee_ticker)));
    out.push_str(&format!("w_hud_show_telemetry={}\n", b(cfg.w_hud.show_telemetry)));
    out.push_str(&format!("w_hud_show_active_app={}\n", b(cfg.w_hud.show_active_app)));

    out.push_str("\n[widget.utilities]\n");
    out.push_str(&format!("w_util_theme={}\n", TaskbarTheme::opt_to_str(cfg.w_util.theme_override)));
    out.push_str(&format!("w_util_start_style={}\n", cfg.w_util.start_style.as_str()));
    out.push_str(&format!("w_util_custom_bg={}\n", opt_hex(cfg.w_util.custom_bg_rgb)));
    out.push_str(&format!("w_util_custom_icon={}\n", opt_hex(cfg.w_util.custom_icon_rgb)));
    out.push_str(&format!("w_util_show_start={}\n", b(cfg.w_util.show_start)));
    out.push_str(&format!("w_util_show_search={}\n", b(cfg.w_util.show_search)));
    out.push_str(&format!("w_util_show_taskview={}\n", b(cfg.w_util.show_taskview)));
    out.push_str(&format!("w_util_show_trash={}\n", b(cfg.w_util.show_trash)));
    out.push_str(&format!("w_util_show_studio={}\n", b(cfg.w_util.show_studio)));
    out.push_str(&format!("w_util_show_sliver={}\n", b(cfg.w_util.show_desktop_sliver)));
    out.push_str("canvas_schema=6\n");

    out.push_str("\n[General]\n");
    out.push_str(&format!("anim_fps={}\n", AppConfig::clamp_anim_fps(cfg.anim_fps)));
    out
}

pub fn ensure_theme_folders_on_disk() {
    let mut roots = vec![app_data_dir().join("Themes")];
    if !is_portable_mode() {
        if let Some(exe_dir) = self_exe_path().parent() {
            roots.push(exe_dir.join("Themes"));
        }
    }
    for root in roots {
        let tb_live_dir = root.join("Taskbar_Live_Themes");
        let tb_music_dir = root.join("Taskbar_Music_Themes");
        let music_wid_dir = root.join("Music_Themes");
        let clock_dir = root.join("Clock_Themes");
        let _ = fs::create_dir_all(&tb_live_dir);
        let _ = fs::create_dir_all(&tb_music_dir);
        let _ = fs::create_dir_all(&music_wid_dir);
        let _ = fs::create_dir_all(&clock_dir);

        for &t in &TaskbarTheme::LIVE_FOLDER {
            let (pill, surf, tint, amber, viz, mirror) = t.preview_preset();
            let content = format!(
                "[TaskbarLiveTheme]\nid={}\nname={}\nfolder=Live_Taskbar\npill_mode={}\nsurface_mode={}\ntint_alpha={}\namber_border={}\nviz_style={}\nviz_mirror={}\ndescription={}\n",
                t.as_str(),
                t.label(),
                pill.as_str(),
                surf.as_str(),
                tint,
                usize::from(amber),
                viz.as_str(),
                usize::from(mirror),
                t.subtitle()
            );
            let _ = fs::write(tb_live_dir.join(format!("{}.ini", t.as_str())), content);
        }

        for &t in &TaskbarTheme::MUSIC_FOLDER {
            let (pill, surf, tint, amber, viz, mirror) = t.preview_preset();
            let content = format!(
                "[TaskbarMusicTheme]\nid={}\nname={}\nfolder=Music_Taskbar\npill_mode={}\nsurface_mode={}\ntint_alpha={}\namber_border={}\nviz_style={}\nviz_mirror={}\ndescription={}\n",
                t.as_str(),
                t.label(),
                pill.as_str(),
                surf.as_str(),
                tint,
                usize::from(amber),
                viz.as_str(),
                usize::from(mirror),
                t.subtitle()
            );
            let _ = fs::write(tb_music_dir.join(format!("{}.ini", t.as_str())), content);
        }

        for &m in &MusicStyle::ALL {
            let content = format!(
                "[MusicWidgetTheme]\nid={}\nname={}\nbadge={}\ndescription={}\n",
                m.as_str(),
                m.label(),
                m.badge(),
                m.subtitle()
            );
            let _ = fs::write(music_wid_dir.join(format!("{}.ini", m.as_str())), content);
        }

        for &c in &ClockStyle::ALL {
            let (f_day, f_scr, f_clk, f_sub) = c.default_fonts();
            let content = format!(
                "[ClockTheme]\nid={}\nname={}\nfolder={}\nfont_day={}\nfont_script={}\nfont_clock={}\nfont_sub={}\ndescription={}\n",
                c.as_str(),
                c.label(),
                c.folder_badge(),
                f_day,
                f_scr,
                f_clk,
                f_sub,
                c.subtitle()
            );
            let _ = fs::write(clock_dir.join(format!("{}.ini", c.as_str())), content);
        }
    }
    crate::suites::ensure_suite_themes_on_disk();
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn self_exe_path() -> PathBuf {
    unsafe {
        let mut buf = [0u16; 1024];
        let n = GetModuleFileNameW(None, &mut buf) as usize;
        PathBuf::from(String::from_utf16_lossy(&buf[..n]))
    }
}

pub fn resolve_resources_dir() -> Option<PathBuf> {
    let exe = self_exe_path();
    let dir = exe.parent()?;
    for cand in [
        dir.join("@Resources"),
        dir.parent().map(|p| p.join("@Resources")).unwrap_or_default(),
    ] {
        if !cand.as_os_str().is_empty() && cand.is_dir() {
            return Some(cand);
        }
    }
    None
}

const REG_RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const REG_TASK_KEY: PCWSTR =
    w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache\Tree\AutumnDeck");
const CREATE_NO_WINDOW_FLAG: u32 = 0x0800_0000;

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn has_logon_task() -> bool {
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, REG_TASK_KEY, None, KEY_READ, &mut hk).is_ok() {
            let _ = RegCloseKey(hk);
            return true;
        }
        false
    }
}

fn has_run_key() -> bool {
    read_run_key_string().is_some()
}

fn read_run_key_string() -> Option<String> {
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, REG_RUN_KEY, None, KEY_READ, &mut hk).is_err() {
            return None;
        }
        let mut val_type = REG_VALUE_TYPE::default();
        let mut buf = [0u16; 520];
        let mut bytes_len = (buf.len() * 2) as u32;
        let ok = RegQueryValueExW(
            hk,
            w!("AutumnDeck"),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut bytes_len),
        )
        .is_ok();
        let _ = RegCloseKey(hk);
        if !ok || (val_type != REG_SZ && val_type != REG_EXPAND_SZ) {
            return None;
        }
        let u16_len = (bytes_len as usize / 2).min(buf.len());
        let n = buf[..u16_len]
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(u16_len);
        Some(String::from_utf16_lossy(&buf[..n]).trim().to_string())
    }
}

/// Returns `true` when running inside a Cargo unit-test harness (`cfg!(test)`) or from a
/// `target\...\deps\AutumnDeck-<hash>.exe` test binary, so unit tests can NEVER overwrite the
/// user's real Windows Startup Run key or Logon Scheduled Task.
pub fn is_cargo_test_exe_path(exe_path: &Path) -> bool {
    let low = exe_path.to_string_lossy().to_ascii_lowercase();
    low.contains(r"\target\debug\deps\") || low.contains(r"\target\release\deps\")
}

fn is_test_binary_startup_blocked(exe_path: &Path) -> bool {
    cfg!(test) || is_cargo_test_exe_path(exe_path)
}

fn delete_run_key() {
    if cfg!(test) {
        return;
    }
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, REG_RUN_KEY, None, KEY_WRITE, &mut hk).is_ok() {
            let _ = RegDeleteValueW(hk, w!("AutumnDeck"));
            let _ = RegDeleteValueW(hk, w!("AutumnTaskbar"));
            let _ = RegCloseKey(hk);
        }
    }
}

fn write_run_key(run_val: &str) {
    let low = run_val.to_ascii_lowercase();
    if cfg!(test)
        || low.contains(r"\target\debug\deps\")
        || low.contains(r"\target\release\deps\")
    {
        return;
    }
    unsafe {
        let mut hk = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            REG_RUN_KEY,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hk,
            None,
        )
        .is_ok()
        {
            let _ = RegDeleteValueW(hk, w!("AutumnTaskbar"));
            let val_w = to_wide(run_val);
            let bytes = std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2);
            let _ = RegSetValueExW(hk, w!("AutumnDeck"), None, REG_SZ, Some(bytes));
            let _ = RegCloseKey(hk);
        }
    }
}

fn register_logon_task(exe_path: &Path, start_minimized: bool) -> bool {
    if is_test_binary_startup_blocked(exe_path) {
        return false;
    }
    let pfn = if is_msix_packaged() {
        current_package_family_name()
    } else {
        None
    };
    let (_run_val, cmd_str, args_opt, work_dir_opt) =
        build_startup_launch_spec_with_minimized(exe_path, pfn.as_deref(), start_minimized);
    let user = std::env::var("USERNAME").unwrap_or_default();
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    let user_id = if !domain.is_empty() && !user.is_empty() {
        format!("{}\\{}", domain, user)
    } else {
        user
    };
    let user_tag = if user_id.is_empty() {
        String::new()
    } else {
        format!("<UserId>{}</UserId>", xml_escape(&user_id))
    };
    let args_tag = match args_opt {
        Some(ref a) if !a.is_empty() => format!("<Arguments>{}</Arguments>", xml_escape(a)),
        _ => String::new(),
    };
    let work_tag = match work_dir_opt {
        Some(ref wd) if !wd.is_empty() => {
            format!("<WorkingDirectory>{}</WorkingDirectory>", xml_escape(wd))
        }
        _ => String::new(),
    };
    let cmd_xml = if cmd_str.eq_ignore_ascii_case("explorer.exe") {
        "explorer.exe".to_string()
    } else {
        format!("\"{}\"", xml_escape(&cmd_str))
    };
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
  <Triggers>\r\n\
    <LogonTrigger>\r\n\
      <Enabled>true</Enabled>\r\n\
      {user_tag}\r\n\
    </LogonTrigger>\r\n\
  </Triggers>\r\n\
  <Principals>\r\n\
    <Principal id=\"Author\">\r\n\
      {user_tag}\r\n\
      <LogonType>InteractiveToken</LogonType>\r\n\
      <RunLevel>LeastPrivilege</RunLevel>\r\n\
    </Principal>\r\n\
  </Principals>\r\n\
  <Settings>\r\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
    <AllowHardTerminate>false</AllowHardTerminate>\r\n\
    <StartWhenAvailable>true</StartWhenAvailable>\r\n\
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\r\n\
    <AllowStartOnDemand>true</AllowStartOnDemand>\r\n\
    <Enabled>true</Enabled>\r\n\
    <Hidden>false</Hidden>\r\n\
    <RunOnlyIfIdle>false</RunOnlyIfIdle>\r\n\
    <WakeToRun>false</WakeToRun>\r\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
    <Priority>6</Priority>\r\n\
  </Settings>\r\n\
  <Actions Context=\"Author\">\r\n\
    <Exec>\r\n\
      <Command>{cmd_xml}</Command>\r\n\
      {args_tag}\r\n\
      {work_tag}\r\n\
    </Exec>\r\n\
  </Actions>\r\n\
</Task>\r\n"
    );

    let tmp_xml = std::env::temp_dir().join("autumn_deck_logon.xml");
    let mut bytes = Vec::with_capacity(2 + xml.len() * 2);
    bytes.push(0xFF);
    bytes.push(0xFE);
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    if fs::write(&tmp_xml, &bytes).is_err() {
        return false;
    }
    let _ = std::process::Command::new("schtasks.exe")
        .args(["/Delete", "/TN", "AutumnTaskbar", "/F"])
        .creation_flags(CREATE_NO_WINDOW_FLAG)
        .status();
    let ok = std::process::Command::new("schtasks.exe")
        .args(["/Create", "/TN", "AutumnDeck", "/XML"])
        .arg(&tmp_xml)
        .arg("/F")
        .creation_flags(CREATE_NO_WINDOW_FLAG)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = fs::remove_file(&tmp_xml);
    ok
}

fn delete_logon_task() {
    if cfg!(test) {
        return;
    }
    let _ = std::process::Command::new("schtasks.exe")
        .args(["/Delete", "/TN", "AutumnDeck", "/F"])
        .creation_flags(CREATE_NO_WINDOW_FLAG)
        .status();
    let _ = std::process::Command::new("schtasks.exe")
        .args(["/Delete", "/TN", "AutumnTaskbar", "/F"])
        .creation_flags(CREATE_NO_WINDOW_FLAG)
        .status();
}

/// Pure guard deciding whether startup registration/cleanup may modify Windows Registry.
/// In Portable Mode, enabling Windows startup is disallowed so zero Registry Run keys or
/// Task Scheduler entries are created; disabling/cleanup remains allowed.
pub fn can_modify_registry_startup(portable: bool, enable: bool) -> bool {
    !portable || !enable
}

pub fn is_startup_enabled() -> bool {
    if is_portable_mode() {
        return false;
    }
    has_run_key()
}

pub fn is_logon_task_enabled() -> bool {
    if is_portable_mode() {
        return false;
    }
    has_logon_task()
}

pub fn set_startup_enabled_for_cfg(enable: bool, start_minimized: bool) -> Result<(), String> {
    if !can_modify_registry_startup(is_portable_mode(), enable) {
        return Err(
            "Start with Windows is disabled in Portable Mode (zero Registry entries).".to_string(),
        );
    }
    let exe = self_exe_path();
    if is_test_binary_startup_blocked(&exe) {
        return Ok(());
    }
    if enable {
        let pfn = if is_msix_packaged() {
            current_package_family_name()
        } else {
            None
        };
        let (run_val, _, _, _) =
            build_startup_launch_spec_with_minimized(&exe, pfn.as_deref(), start_minimized);
        write_run_key(&run_val);
        std::thread::spawn(move || {
            let _ = register_logon_task(&exe, start_minimized);
        });
    } else {
        delete_run_key();
        std::thread::spawn(|| {
            delete_logon_task();
        });
    }
    Ok(())
}

#[allow(dead_code)]
pub fn set_startup_enabled_checked(enable: bool) -> Result<(), String> {
    set_startup_enabled_for_cfg(enable, true)
}

#[allow(dead_code)]
pub fn set_startup_enabled(enable: bool) {
    let _ = set_startup_enabled_checked(enable);
}

/// Refreshes active Windows startup Run key & Scheduled Task arguments when `start_minimized` flips.
pub fn sync_startup_minimized_arg(start_minimized: bool) {
    if is_portable_mode() || is_msix_packaged() || !has_run_key() {
        return;
    }
    let exe = self_exe_path();
    if is_test_binary_startup_blocked(&exe) {
        return;
    }
    let (run_val, _, _, _) = build_startup_launch_spec_with_minimized(&exe, None, start_minimized);
    write_run_key(&run_val);
    std::thread::spawn(move || {
        if has_logon_task() {
            let _ = register_logon_task(&exe, start_minimized);
        }
    });
}

/// Synchronously removes both HKCU Run key and the Windows Logon Scheduled Task.
/// Used by `--uninstall-cleanup` so Inno Setup never leaves orphan startup entries.
pub fn disable_startup_sync() {
    delete_run_key();
    delete_logon_task();
}

/// Automatically upgrades legacy HKCU\...\Run autostart to a zero-delay Windows Logon Scheduled Task,
/// repairs any raw `\WindowsApps\` or stale Cargo test-binary Run entry, and keeps desktop
/// `--minimized` arguments synced with `start_minimized`.
pub fn upgrade_startup_to_fast_logon(start_minimized: bool) {
    if is_portable_mode() {
        return;
    }
    let exe = self_exe_path();
    if is_test_binary_startup_blocked(&exe) {
        return;
    }
    if let Some(cur_run) = read_run_key_string() {
        let cur_low = cur_run.to_ascii_lowercase();
        let stale_winapps = cur_low.contains(r"\windowsapps\");
        let stale_test_bin = cur_low.contains(r"\target\debug\deps\")
            || cur_low.contains(r"\target\release\deps\");
        let msix = is_msix_packaged();
        let pfn = if msix {
            current_package_family_name()
        } else {
            None
        };
        let run_has_min = cur_low.contains("--minimized");
        let needs_min_sync = !msix && pfn.is_none() && (run_has_min != start_minimized);
        if stale_winapps || stale_test_bin || needs_min_sync {
            let (run_val, _, _, _) =
                build_startup_launch_spec_with_minimized(&exe, pfn.as_deref(), start_minimized);
            write_run_key(&run_val);
            let _ = register_logon_task(&exe, start_minimized);
        } else if !has_logon_task() {
            let _ = register_logon_task(&exe, start_minimized);
        }
    }
}

const REG_EXPLORER_ADV: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");

fn read_hkcu_dword(subkey: PCWSTR, value_name: &str, default_val: u32) -> u32 {
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, None, KEY_READ, &mut hk).is_err() {
            return default_val;
        }
        let wname = to_wide(value_name);
        let mut val_type = REG_VALUE_TYPE::default();
        let mut buf = [0u8; 4];
        let mut size = 4u32;
        let ok = RegQueryValueExW(
            hk,
            PCWSTR(wname.as_ptr()),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hk);
        if ok && val_type == REG_DWORD && size == 4 {
            u32::from_le_bytes(buf)
        } else {
            default_val
        }
    }
}

fn write_hkcu_dword(subkey: PCWSTR, value_name: &str, value: u32) -> bool {
    unsafe {
        let mut hk = HKEY::default();
        let res = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hk,
            None,
        );
        if res.is_err() {
            return false;
        }
        let wname = to_wide(value_name);
        let bytes = value.to_le_bytes();
        let ok = RegSetValueExW(hk, PCWSTR(wname.as_ptr()), None, REG_DWORD, Some(&bytes)).is_ok();
        let _ = RegCloseKey(hk);
        ok
    }
}

pub fn read_win_taskbar_prefs() -> WinTaskbarPrefs {
    let align_center = read_hkcu_dword(REG_EXPLORER_ADV, "TaskbarAl", 1) != 0;
    let show_task_view = read_hkcu_dword(REG_EXPLORER_ADV, "ShowTaskViewButton", 1) != 0;
    let show_widgets = read_hkcu_dword(REG_EXPLORER_ADV, "TaskbarDa", 1) != 0;
    WinTaskbarPrefs {
        align_center,
        show_task_view,
        show_widgets,
    }
}

pub fn get_native_autohide() -> bool {
    unsafe {
        let main = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: main,
            ..Default::default()
        };
        let state = SHAppBarMessage(ABM_GETSTATE_CMD, &mut abd);
        (state & (ABS_AUTOHIDE_FLAG as usize)) != 0
    }
}

pub fn apply_win_explorer_pref_checked(value_name: &str, value: u32) -> bool {
    if write_hkcu_dword(REG_EXPLORER_ADV, value_name, value) {
        notify_tray_settings_changed();
        true
    } else {
        false
    }
}

pub fn apply_win_explorer_pref(value_name: &str, value: u32) {
    let _ = apply_win_explorer_pref_checked(value_name, value);
}

pub fn notify_tray_settings_changed() {
    unsafe {
        let tray_param = w!("TraySettings");
        let _ = SendNotifyMessageW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(tray_param.as_ptr() as isize),
        );
        let main = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
        if !main.0.is_null() {
            let mut res = 0usize;
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageTimeoutW(
                main,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(tray_param.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                150,
                Some(&mut res),
            );
        }
    }
}

fn write_hkcu_sz(subkey: PCWSTR, value_name: &str, value: &str) -> bool {
    unsafe {
        let mut hk = HKEY::default();
        let res = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hk,
            None,
        );
        if res.is_err() {
            return false;
        }
        let wname = to_wide(value_name);
        let wval = to_wide(value);
        let bytes = std::slice::from_raw_parts(wval.as_ptr() as *const u8, wval.len() * 2);
        let ok = RegSetValueExW(hk, PCWSTR(wname.as_ptr()), None, REG_SZ, Some(bytes)).is_ok();
        let _ = RegCloseKey(hk);
        ok
    }
}

/// Syncs Windows' native taskbar system tray clock (`Control Panel\International`)
/// between 24-hour (`HH:mm` / `HH:mm:ss`) and 12-hour (`h:mm tt` / `h:mm:ss tt`)
/// and notifies Explorer via `WM_SETTINGCHANGE("intl")` so the live taskbar clock updates immediately.
pub fn apply_win_clock_24h(use_24h: bool) {
    let intl_key = w!(r"Control Panel\International");
    let (short_t, long_t, itime) = if use_24h {
        ("HH:mm", "HH:mm:ss", "1")
    } else {
        ("h:mm tt", "h:mm:ss tt", "0")
    };
    let ok1 = write_hkcu_sz(intl_key, "sShortTime", short_t);
    let ok2 = write_hkcu_sz(intl_key, "sTimeFormat", long_t);
    let _ = write_hkcu_sz(intl_key, "iTime", itime);
    if ok1 || ok2 {
        unsafe {
            let intl_param = w!("intl");
            let _ = SendNotifyMessageW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(intl_param.as_ptr() as isize),
            );
            let main = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
            if !main.0.is_null() {
                let mut res = 0usize;
                let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageTimeoutW(
                    main,
                    WM_SETTINGCHANGE,
                    WPARAM(0),
                    LPARAM(intl_param.as_ptr() as isize),
                    SMTO_ABORTIFHUNG,
                    150,
                    Some(&mut res),
                );
            }
        }
    }
}

pub fn ensure_windows_transparency_enabled() {
    let sub = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    if read_hkcu_dword(sub, "EnableTransparency", 1) == 0 {
        let _ = write_hkcu_dword(sub, "EnableTransparency", 1);
    }
}

/// Returns true when Windows 11 system UI (taskbar / system tray) is set to Light Mode
/// (`SystemUsesLightTheme != 0`), where native tray text & glyphs are dark instead of white.
pub fn windows_system_uses_light_theme() -> bool {
    let sub = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    read_hkcu_dword(sub, "SystemUsesLightTheme", 0) != 0
}

/// Watches Explorer's taskbar registry keys at 0% CPU and notifies `notify_hwnd` whenever
/// taskbar size, screen position, icon alignment, or auto-hide preferences change.
pub fn start_explorer_pref_watcher(notify_hwnd: windows::Win32::Foundation::HWND, notify_msg: u32) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Registry::{RegNotifyChangeKeyValue, REG_NOTIFY_CHANGE_LAST_SET};
    use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects, INFINITE};
    use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

    let hw_raw = notify_hwnd.0 as isize;
    std::thread::spawn(move || unsafe {
        let mut hk_adv = HKEY::default();
        let ok_adv = RegOpenKeyExW(HKEY_CURRENT_USER, REG_EXPLORER_ADV, None, KEY_READ, &mut hk_adv).is_ok();
        let mut hk_stuck = HKEY::default();
        let sub_stuck = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3");
        let ok_stuck = RegOpenKeyExW(HKEY_CURRENT_USER, sub_stuck, None, KEY_READ, &mut hk_stuck).is_ok();
        let mut hk_taskband = HKEY::default();
        let sub_taskband = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband");
        let ok_taskband = RegOpenKeyExW(HKEY_CURRENT_USER, sub_taskband, None, KEY_READ, &mut hk_taskband).is_ok();

        let ev_adv = if ok_adv { CreateEventW(None, false, false, PCWSTR::null()).ok() } else { None };
        let ev_stuck = if ok_stuck { CreateEventW(None, false, false, PCWSTR::null()).ok() } else { None };
        let ev_taskband = if ok_taskband { CreateEventW(None, false, false, PCWSTR::null()).ok() } else { None };

        let mut pairs: Vec<(HKEY, HANDLE)> = Vec::new();
        if let Some(e) = ev_adv {
            if RegNotifyChangeKeyValue(hk_adv, false, REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_ok() {
                pairs.push((hk_adv, e));
            } else {
                let _ = CloseHandle(e);
            }
        }
        if let Some(e) = ev_stuck {
            if RegNotifyChangeKeyValue(hk_stuck, false, REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_ok() {
                pairs.push((hk_stuck, e));
            } else {
                let _ = CloseHandle(e);
            }
        }
        if let Some(e) = ev_taskband {
            if RegNotifyChangeKeyValue(hk_taskband, false, REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_ok() {
                pairs.push((hk_taskband, e));
            } else {
                let _ = CloseHandle(e);
            }
        }
        if pairs.is_empty() {
            if ok_adv { let _ = RegCloseKey(hk_adv); }
            if ok_stuck { let _ = RegCloseKey(hk_stuck); }
            if ok_taskband { let _ = RegCloseKey(hk_taskband); }
            return;
        }
        let handles: Vec<HANDLE> = pairs.iter().map(|p| p.1).collect();

        loop {
            let wait = WaitForMultipleObjects(&handles, false, INFINITE);
            let idx = wait.0 as usize;
            if idx >= pairs.len() {
                break;
            }
            // Coalesce burst registry writes (e.g. TaskbarSize + SmallIcons together)
            std::thread::sleep(std::time::Duration::from_millis(35));
            let _ = PostMessageW(
                Some(windows::Win32::Foundation::HWND(hw_raw as *mut std::ffi::c_void)),
                notify_msg,
                WPARAM(0),
                LPARAM(0),
            );
            for (i, &(hk, ev)) in pairs.iter().enumerate() {
                if i == idx
                    || windows::Win32::System::Threading::WaitForSingleObject(ev, 0)
                        == windows::Win32::Foundation::WAIT_OBJECT_0
                {
                    let _ = RegNotifyChangeKeyValue(hk, false, REG_NOTIFY_CHANGE_LAST_SET, Some(ev), true);
                }
            }
        }

        for &(_, ev) in &pairs {
            let _ = CloseHandle(ev);
        }
        if ok_adv { let _ = RegCloseKey(hk_adv); }
        if ok_stuck { let _ = RegCloseKey(hk_stuck); }
        if ok_taskband { let _ = RegCloseKey(hk_taskband); }
    });
}

/// Hints Windows to release cold one-time setup pages (shader JIT, shell COM, Studio UI)
/// back to the OS standby list when heavy UI or video pipelines idle or close.
pub fn trim_process_working_set() {
    unsafe {
        let proc_h = windows::Win32::System::Threading::GetCurrentProcess();
        let _ = windows::Win32::System::Memory::SetProcessWorkingSetSizeEx(
            proc_h,
            usize::MAX,
            usize::MAX,
            windows::Win32::System::Memory::SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_five_slot_card_migrates_to_six_slot_schema() {
        // Legacy pre-schema-6 INI (Card was stored at slot 4) auto-migrates Card to slot 5
        let legacy_ini = "\
[AutumnStudioV5]
music_elem_4=0,0,100,0,0x112233,100,1
cc_elem_4=0,0,100,0,0x445566,100,1
ext_elem_0_4=0,0,100,0,0x778899,100,1
";
        let migrated = parse_config_ini(legacy_ini).expect("legacy 5-slot migration");
        assert_eq!(migrated.music_elem_transforms[5].color_rgb, Some(0x112233));
        assert_eq!(migrated.music_elem_transforms[4].color_rgb, None);
        assert_eq!(migrated.cc_elem_transforms[5].color_rgb, Some(0x445566));
        assert_eq!(migrated.cc_elem_transforms[4].color_rgb, None);
        assert_eq!(migrated.ext_widgets[0].elem_transforms[5].color_rgb, Some(0x778899));
        assert_eq!(migrated.ext_widgets[0].elem_transforms[4].color_rgb, None);
    }

    #[test]
    fn realistic_suites_survive_atomic_save_and_reload() {
        let dir = std::env::temp_dir().join(format!(
            "autumn_cfg_roundtrip_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let ini_path = dir.join("config.ini");
        let bak_path = config_sibling_path(&ini_path, ".bak");

        let real_suites: Vec<_> = crate::suites::SUITES
            .iter()
            .filter(|s| s.category == crate::suites::SuiteCategory::Realistic)
            .collect();
        assert_eq!(real_suites.len(), 18, "expected all 18 Realistic suites");

        for suite in real_suites {
            let mut cfg = AppConfig::default();
            crate::suites::apply_suite_to_config(suite, &mut cfg);
            save_config_to_path(&cfg, &ini_path);
            assert!(ini_path.exists(), "primary config missing for {}", suite.id);
            assert!(bak_path.exists(), "backup config missing for {}", suite.id);

            let loaded = load_config_from_path(&ini_path);
            assert_eq!(loaded.active_suite, suite.id, "active_suite lost on {}", suite.id);
            assert_eq!(loaded.tb_theme, suite.tb_theme, "tb_theme lost on {}", suite.id);
            assert!(loaded.mac_dock_enabled, "mac_dock_enabled lost on {}", suite.id);
            assert_eq!(loaded.mode, cfg.mode, "mode lost on {}", suite.id);
            assert_eq!(loaded.mac_dock_edge, cfg.mac_dock_edge, "dock_edge lost on {}", suite.id);
            assert_eq!(loaded.dt_style, cfg.dt_style, "dt_style lost on {}", suite.id);
            assert_eq!(loaded.music_style, cfg.music_style, "music_style lost on {}", suite.id);
            assert_eq!(loaded.ext_widgets[0].enabled, cfg.ext_widgets[0].enabled);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_or_truncated_config_recovers_realistic_suite_from_backup() {
        let dir = std::env::temp_dir().join(format!(
            "autumn_cfg_bak_recover_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let ini_path = dir.join("config.ini");

        let suite = crate::suites::find_suite_by_id("real_crystal_water")
            .expect("real_crystal_water suite");
        let mut cfg = AppConfig::default();
        crate::suites::apply_suite_to_config(suite, &mut cfg);
        save_config_to_path(&cfg, &ini_path);

        // Simulate 0-byte truncation during mid-shutdown crash
        fs::write(&ini_path, "").unwrap();
        let recovered_empty = load_config_from_path(&ini_path);
        assert_eq!(recovered_empty.active_suite, "real_crystal_water");
        assert_eq!(recovered_empty.tb_theme, suite.tb_theme);
        assert!(recovered_empty.mac_dock_enabled);
        assert!(has_valid_config_header(&fs::read_to_string(&ini_path).unwrap()));

        // Simulate partial garbage truncation without [AutumnStudioV5] header
        fs::write(&ini_path, "mode=always\ntb_theme=broken_partial\n").unwrap();
        let recovered_corrupt = load_config_from_path(&ini_path);
        assert_eq!(recovered_corrupt.active_suite, "real_crystal_water");
        assert_eq!(recovered_corrupt.tb_theme, suite.tb_theme);
        assert!(recovered_corrupt.mac_dock_enabled);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn always_visible_defaults_and_cross_folder_edge_hover_sync() {
        // 1. Fresh default config uses AlwaysVisible for both native taskbar and virtual docks,
        // and keeps Reclaim RAM When Covered OFF by default for instant resume & Win11 26H2 continuity
        let def = AppConfig::default();
        assert_eq!(def.mode, TaskbarMode::AlwaysVisible);
        assert_eq!(def.mac_dock_hide, MacDockHideMode::AlwaysVisible);
        assert!(!def.wallpaper_trim_memory, "Reclaim RAM When Covered must default OFF");

        // 2. All 54 Suite Gallery presets default to AlwaysVisible
        for s in &crate::suites::SUITES {
            assert_eq!(s.tb_mode, TaskbarMode::AlwaysVisible, "Suite '{}' tb_mode must be AlwaysVisible", s.id);
            assert_eq!(s.dock_hide, MacDockHideMode::AlwaysVisible, "Suite '{}' dock_hide must be AlwaysVisible", s.id);
        }

        // 3. Edge Hover Reveal carries seamlessly from Realistic/Interactive dock to ALL 5 native folders and back
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::RealisticWaterDock);
        assert!(cfg.mac_dock_enabled);
        cfg.mac_dock_hide = MacDockHideMode::HoverReveal;
        cfg.mode = TaskbarMode::StealthHide; // simulate prior desynced config

        for native_theme in [
            TaskbarTheme::CupertinoDock,
            TaskbarTheme::KineticCupertinoWave,
            TaskbarTheme::HoverInferno,
            TaskbarTheme::AutumnCrystal,
            TaskbarTheme::BassPulseSplit,
        ] {
            let mut c = cfg.clone();
            c.apply_taskbar_theme_preset(native_theme);
            assert!(!c.mac_dock_enabled);
            assert_eq!(
                c.mode,
                TaskbarMode::HoverReveal,
                "Switching from virtual dock HoverReveal to {:?} must enable native Edge Hover Reveal",
                native_theme
            );
            // Switching back to an Interactive Dock preserves HoverReveal too
            c.apply_taskbar_theme_preset(TaskbarTheme::AuroraRibbonDock);
            assert!(c.mac_dock_enabled);
            assert_eq!(c.mac_dock_hide, MacDockHideMode::HoverReveal);
        }

        // 4. Full Stealth Hide syncs cleanly between virtual docks and native taskbar + INI round-trip
        let mut stealth_cfg = AppConfig::default();
        stealth_cfg.apply_taskbar_theme_preset(TaskbarTheme::RealisticWaterDock);
        stealth_cfg.mac_dock_hide = MacDockHideMode::StealthHide;
        stealth_cfg.sync_hide_mode_from_dock();
        assert_eq!(stealth_cfg.mode, TaskbarMode::StealthHide);
        let ini = serialize_config_ini(&stealth_cfg);
        assert!(ini.contains("mac_dock_hide=stealth\n"));
        let parsed = parse_config_body(&ini, true).0;
        assert_eq!(parsed.mac_dock_hide, MacDockHideMode::StealthHide);
        assert_eq!(parsed.mode, TaskbarMode::StealthHide);

        // 5. Unified 24-hour clock format helper syncs widgets_24h and w_clock.use_24h
        stealth_cfg.set_clock_24h(true);
        assert!(stealth_cfg.widgets_24h);
        assert_eq!(stealth_cfg.w_clock.use_24h, Some(true));
        stealth_cfg.set_clock_24h(false);
        assert!(!stealth_cfg.widgets_24h);
        assert_eq!(stealth_cfg.w_clock.use_24h, Some(false));
    }

    #[test]
    fn anim_fps_defaults_60_cadence_and_ini_roundtrip() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.anim_fps, 60, "Animation FPS must default to 60 FPS");
        assert_eq!(cfg.dock_anim_fps(), 60, "Dock FPS must default to 60 FPS");
        assert!(!cfg.viz_eco_fps, "60 FPS default is above Eco 24 FPS threshold");
        assert_eq!(cfg.anim_frame_ms(), 16);
        assert_eq!(cfg.viz_audio_frame_ms(), 16);
        assert_eq!(cfg.viz_island_frame_ms(), 16);

        // Verify max(8, 1000 / anim_fps) formula across all presets
        assert_eq!(AppConfig::anim_frame_ms_for(24), 41);
        assert_eq!(AppConfig::anim_frame_ms_for(30), 33);
        assert_eq!(AppConfig::anim_frame_ms_for(45), 22);
        assert_eq!(AppConfig::anim_frame_ms_for(60), 16);
        assert_eq!(AppConfig::anim_frame_ms_for(90), 11);
        assert_eq!(AppConfig::anim_frame_ms_for(120), 8);

        cfg.set_anim_fps(24);
        assert!(cfg.viz_eco_fps);
        assert_eq!(cfg.anim_frame_ms(), 41);
        assert_eq!(cfg.dock_anim_fps(), 60, "Dock must stay at >= 60 FPS even at 24 FPS global cap");
        let ini_24 = serialize_config_ini(&cfg);
        assert!(ini_24.contains("[General]\nanim_fps=24\n"));
        let parsed_24 = parse_config_body(&ini_24, true).0;
        assert_eq!(parsed_24.anim_fps, 24);
        assert_eq!(parsed_24.dock_anim_fps(), 60);
        assert!(parsed_24.viz_eco_fps);

        cfg.set_anim_fps(120);
        assert!(!cfg.viz_eco_fps);
        assert_eq!(cfg.anim_frame_ms(), 8);
        assert_eq!(cfg.dock_anim_fps(), 120);
        let ini_120 = serialize_config_ini(&cfg);
        assert!(ini_120.contains("[General]\nanim_fps=120\n"));
        let parsed_120 = parse_config_body(&ini_120, true).0;
        assert_eq!(parsed_120.anim_fps, 120);
        assert_eq!(parsed_120.dock_anim_fps(), 120);
        assert!(!parsed_120.viz_eco_fps);

        // Legacy config without anim_fps migrates cleanly to 60 FPS default
        let legacy = "[AutumnStudioV5]\nviz_eco_fps=1\n";
        let parsed_legacy = parse_config_body(legacy, true).0;
        assert_eq!(parsed_legacy.anim_fps, 60);
        assert_eq!(parsed_legacy.dock_anim_fps(), 60);
        assert!(!parsed_legacy.viz_eco_fps);
    }

    #[test]
    fn export_and_import_setup_roundtrip_validation_and_wallpaper_fallback() {
        let dir = std::env::temp_dir().join(format!(
            "autumn_setup_export_import_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let setup_file = dir.join("my_setup.autumn");
        let fake_local_wp = dir.join("local_wp.png");
        fs::write(&fake_local_wp, b"PNG").unwrap();

        let mut exported = AppConfig::default();
        exported.active_suite = "slate_monochrome".to_string();
        exported.tb_theme = TaskbarTheme::KatanaGlassDock;
        exported.mac_dock_enabled = true;
        exported.widgets_24h = true;
        exported.set_anim_fps(60);
        exported.game_mode_pause = false;
        exported.wallpaper_enabled = true;
        exported.wallpaper_path = r"Z:\nonexistent_other_pc\missing.mp4".to_string();
        exported.wallpaper_pause_maximized = false;
        exported.wallpaper_trim_memory = true;

        export_setup_to_path(&exported, &setup_file).expect("export_setup_to_path must succeed");
        assert!(setup_file.is_file());

        let mut current = AppConfig::default();
        current.wallpaper_path = fake_local_wp.to_string_lossy().to_string();

        let imported = import_setup_from_path(&setup_file, &current)
            .expect("import_setup_from_path must succeed");
        assert_eq!(imported.active_suite, "slate_monochrome");
        assert_eq!(imported.tb_theme, TaskbarTheme::KatanaGlassDock);
        assert!(imported.mac_dock_enabled);
        assert!(imported.widgets_24h);
        assert_eq!(imported.anim_fps, 60);
        assert!(!imported.viz_eco_fps);
        assert!(!imported.game_mode_pause);
        assert!(!imported.wallpaper_pause_maximized);
        assert!(imported.wallpaper_trim_memory);
        assert!(imported.onboarding_done);
        assert_eq!(
            imported.wallpaper_path, current.wallpaper_path,
            "Missing cross-PC wallpaper path must preserve local machine wallpaper"
        );

        // Invalid setup file must be rejected cleanly
        let bad_file = dir.join("not_a_setup.txt");
        fs::write(&bad_file, "hello world\nnot an autumn setup\n").unwrap();
        assert!(import_setup_from_path(&bad_file, &current).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn viz_color_mode_and_accent_ini_roundtrip() {
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::LiveMusicBars);
        assert_eq!(cfg.tb_viz_color_mode, VizColorMode::ThemeNative);
        assert!(!cfg.tb_match_wallpaper);

        cfg.set_tb_viz_color_mode(VizColorMode::CustomAccent);
        cfg.tb_viz_accent_rgb = 0xFF38A8;
        let ini = serialize_config_ini(&cfg);
        let (parsed, _, _, _) = parse_config_body(&ini, true);
        assert_eq!(parsed.tb_viz_color_mode, VizColorMode::CustomAccent);
        assert_eq!(parsed.tb_viz_accent_rgb, 0xFF38A8);
        assert!(!parsed.tb_match_wallpaper);

        cfg.set_tb_viz_color_mode(VizColorMode::MatchWallpaper);
        assert!(cfg.tb_match_wallpaper);
        let ini_wp = serialize_config_ini(&cfg);
        let (parsed_wp, _, _, _) = parse_config_body(&ini_wp, true);
        assert_eq!(parsed_wp.tb_viz_color_mode, VizColorMode::MatchWallpaper);
        assert!(parsed_wp.tb_match_wallpaper);
    }

    #[test]
    fn store_rating_eligibility_and_ini_roundtrip() {
        // Never shown on non-MSIX installs regardless of launch count
        assert!(!should_show_store_rating_card(false, 0, false, false));
        assert!(!should_show_store_rating_card(false, 10, false, false));

        // MSIX install must wait until 3+ launches and never interrupt onboarding
        assert!(!should_show_store_rating_card(true, 0, false, false));
        assert!(!should_show_store_rating_card(true, 1, false, false));
        assert!(!should_show_store_rating_card(true, 2, false, false));
        assert!(!should_show_store_rating_card(true, 3, false, true));
        assert!(should_show_store_rating_card(true, 3, false, false));
        assert!(should_show_store_rating_card(true, 9, false, false));

        // Once dismissed or rated, must never show again
        assert!(!should_show_store_rating_card(true, 3, true, false));
        assert!(!should_show_store_rating_card(true, 50, true, false));

        // Round-trip persistence in config.ini
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.app_launch_count, 0);
        assert!(!cfg.store_review_dismissed);
        cfg.app_launch_count = 4;
        cfg.store_review_dismissed = true;
        let ini = serialize_config_ini(&cfg);
        let (parsed, _, _, _) = parse_config_body(&ini, true);
        assert_eq!(parsed.app_launch_count, 4);
        assert!(parsed.store_review_dismissed);

        // Verify canonical Store links reference AutumnDeck's real ProductId
        assert!(MS_STORE_REVIEW_URI.contains(MS_STORE_PRODUCT_ID));
        assert!(MS_STORE_WEB_URL.contains(MS_STORE_PRODUCT_ID));
    }

    #[test]
    fn fresh_install_starts_clean_without_crowded_widgets() {
        let def = AppConfig::default();
        assert!(def.show_datetime, "Fresh install should show the signature clock");
        assert!(!def.show_apps, "Fresh install must not crowd desktop with Quick Apps");
        assert!(!def.show_vitals, "Fresh install must not crowd desktop with Vitals");
        assert!(!def.show_music, "Fresh install must not crowd desktop with Now Playing");
        assert!(!def.show_cc, "Fresh install must not crowd desktop with Control Center");
        assert!(
            def.ext_widgets.iter().all(|w| !w.enabled),
            "Fresh install must not enable extended widgets by default"
        );
    }

    #[test]
    fn async_config_save_coalesces_bursts_and_writes_latest_valid_ini() {
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "autumndeck_async_save_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("config.ini");

        let mut cfg = AppConfig::default();
        for i in 0..20u8 {
            cfg.tint_alpha = 50 + i * 5;
            cfg.mac_dock_icon_size = 28 + (i % 16);
            save_config_to_path_async(&cfg, &path);
        }

        let bak_path = config_sibling_path(&path, ".bak");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut last_parsed = None;
        while std::time::Instant::now() < deadline {
            if let Ok(body) = fs::read_to_string(&path) {
                let (parsed, _, _, _) = parse_config_body(&body, true);
                if parsed.tint_alpha == cfg.tint_alpha
                    && parsed.mac_dock_icon_size == cfg.mac_dock_icon_size
                    && bak_path.is_file()
                {
                    last_parsed = Some(parsed);
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }

        // Wait for any in-flight worker write holding SAVE_IO_LOCK before deleting temp dir.
        let _io_guard = SAVE_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let parsed = last_parsed.expect("async background worker must flush latest coalesced config");
        assert_eq!(parsed.tint_alpha, cfg.tint_alpha);
        assert_eq!(parsed.mac_dock_icon_size, cfg.mac_dock_icon_size);
        assert!(bak_path.is_file(), "backup config.ini.bak must also be written");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clean_minimal_20_themes_roundtrip_virtual_dock_and_presets() {
        assert_eq!(TaskbarTheme::MAC_GLASS_FOLDER.len(), 6);
        assert_eq!(TaskbarTheme::CLEAN_MINIMAL_FOLDER.len(), 20);
        assert_eq!(TaskbarTheme::ARTISAN_COLLECTOR_FOLDER.len(), 6);
        assert_eq!(TaskbarTheme::VIRTUAL_DOCK_THEMES.len(), 70);
        assert_eq!(TaskbarTheme::ALL.len(), 102);
        assert_eq!(TaskbarThemeFolder::CURATED.len(), 10);
        assert_eq!(TaskbarThemeFolder::MacGlass.label(), "Liquid Glass Docks (6)");
        assert_eq!(TaskbarThemeFolder::ArtisanCollector.label(), "Artisan Collector (6)");
        assert_eq!(TaskbarThemeFolder::CleanMinimal.label(), "Clean & Minimal (20)");
        assert_eq!(TaskbarThemeFolder::All.label(), "All Themes (102)");

        let mut seen_keys = std::collections::HashSet::new();
        for &th in &TaskbarTheme::CLEAN_MINIMAL_FOLDER {
            assert!(th.is_clean_minimal());
            assert!(
                th.uses_virtual_dock(),
                "Clean & Minimal theme {:?} must use the animated Virtual Dock engine",
                th
            );
            assert!(
                TaskbarTheme::VIRTUAL_DOCK_THEMES.contains(&th),
                "Clean & Minimal theme {:?} must be registered in VIRTUAL_DOCK_THEMES",
                th
            );
            assert!(
                crate::dock_themes::dock_palette(th).is_some(),
                "Clean & Minimal theme {:?} must have a curated dock_palette",
                th
            );
            let spec = crate::dock_themes::dock_spec(th);
            assert_eq!(
                spec.light_mode_paper,
                th.is_light_surface(),
                "Clean & Minimal theme {:?} light_mode_paper must match is_light_surface",
                th
            );
            if th.is_independent_tile_dock() || th == TaskbarTheme::BorderlessGhost {
                assert_eq!(
                    spec.layout,
                    DockLayoutKind::IndependentOrbs,
                    "Zero-bar Clean & Minimal theme {:?} must use IndependentOrbs layout",
                    th
                );
                assert_eq!(spec.shape, DockShelfShape::FloatingZero);
            }
            let key = th.as_str();
            assert!(seen_keys.insert(key), "Duplicate theme key {}", key);
            assert_eq!(TaskbarTheme::from_str(key), th);
            assert!(!th.label().is_empty());
            assert!(!th.badge().is_empty());
            assert!(!th.subtitle().is_empty());

            let mut cfg = AppConfig::default();
            cfg.apply_taskbar_theme_preset(th);
            assert_eq!(cfg.tb_theme, th);
            assert!(cfg.mac_dock_enabled, "Clean & Minimal theme {:?} must activate mac_dock_enabled", th);
            assert_eq!(
                cfg.tb_viz_style,
                TaskbarVizStyle::Off,
                "Clean & Minimal theme {:?} must keep viz Off for 0% idle CPU",
                th
            );
            if th == TaskbarTheme::LuminosityFloat {
                assert!(cfg.tb_match_wallpaper);
            }
            let ini = serialize_config_ini(&cfg);
            let (parsed, _, _, _) = parse_config_body(&ini, true);
            assert_eq!(parsed.tb_theme, th);
        }

        // Verify Light themes, Icon-Pad themes, and Zero-Bar Independent Tile themes
        assert!(TaskbarTheme::Os26LiquidGlassLight.is_light_surface());
        assert!(TaskbarTheme::MatterTilesLight.is_light_surface());
        assert!(TaskbarTheme::DockLikeLight.is_light_surface());
        assert!(TaskbarTheme::BlobLight.is_light_surface());
        assert!(TaskbarTheme::AerisGlassLight.is_light_surface());
        assert!(!TaskbarTheme::Os26LiquidGlassDark.is_light_surface());
        assert!(!TaskbarTheme::MatterTilesDark.is_light_surface());

        assert!(TaskbarTheme::Os26LiquidGlassDark.uses_icon_pads());
        assert!(TaskbarTheme::MatterTilesDark.uses_icon_pads());
        assert!(TaskbarTheme::MatterTilesLight.uses_icon_pads());
        assert!(TaskbarTheme::BubblesDark.uses_icon_pads());
        assert!(TaskbarTheme::OneUiLightChips.uses_icon_pads());
        assert!(TaskbarTheme::RosePineTiles.uses_icon_pads());
        assert!(!TaskbarTheme::BorderlessGhost.uses_icon_pads());

        assert!(TaskbarTheme::MatterTilesDark.is_independent_tile_dock());
        assert!(TaskbarTheme::MatterTilesLight.is_independent_tile_dock());
        assert!(TaskbarTheme::SquircleFrosted.is_independent_tile_dock());
        assert!(TaskbarTheme::BubblesDark.is_independent_tile_dock());
        assert!(TaskbarTheme::PillsDetached.is_independent_tile_dock());
        assert!(TaskbarTheme::RosePineTiles.is_independent_tile_dock());
        assert!(!TaskbarTheme::Os26LiquidGlassDark.is_independent_tile_dock());
    }

    #[test]
    fn portable_mode_paths_and_32_pin_roundtrip() {
        let base = std::env::temp_dir().join(format!(
            "autumn_portable_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let exe_dir = base.join("AppBin");
        let fake_appdata = base.join("FakeAppData");
        let src_data = fake_appdata.join("AutumnDeck");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(&src_data).unwrap();

        // Standard mode (no portable.txt, no --portable) uses APPDATA\AutumnDeck
        let (std_dir, std_port) =
            resolve_app_data_dir(Some(&exe_dir), false, Some(&fake_appdata));
        assert!(!std_port);
        assert_eq!(std_dir, src_data);

        // --portable CLI flag activates <exe_dir>\Data without touching APPDATA
        let (cli_dir, cli_port) =
            resolve_app_data_dir(Some(&exe_dir), true, Some(&fake_appdata));
        assert!(cli_port);
        assert_eq!(cli_dir, exe_dir.join("Data"));

        // Presence of portable.txt beside AutumnDeck.exe automatically activates Portable Mode
        let dst_dir = exe_dir.join("Data");
        fs::create_dir_all(&dst_dir).unwrap();
        fs::write(exe_dir.join("portable.txt"), "AutumnDeck Portable Mode\r\n").unwrap();
        let (auto_dir, auto_port) =
            resolve_app_data_dir(Some(&exe_dir), false, Some(&fake_appdata));
        assert!(auto_port);
        assert_eq!(auto_dir, dst_dir);

        // Persist and roundtrip 32 pins + 48px macOS max icons + 18px label font + 0% card opacity
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.mac_dock_icon_size, 36);
        assert_eq!(cfg.w_apps.card_opacity_pct, 100);
        cfg.mac_dock_icon_size = 48;
        cfg.w_apps.label_font_size_px = 18;
        cfg.w_apps.card_opacity_pct = 0;
        cfg.wallpaper_path = dst_dir
            .join("wallpapers")
            .join("sample.mp4")
            .to_string_lossy()
            .into_owned();
        cfg.mac_dock_pinned = (0..MAX_PINNED_APPS)
            .map(|i| AppShortcut {
                name: format!("App {:02}", i),
                path: format!(r"C:\Tools\app_{:02}.exe", i),
                offset_x: 0,
                offset_y: 0,
            })
            .collect();
        assert_eq!(MAX_PINNED_APPS, 32);

        let ini = serialize_config_ini(&cfg);
        write_atomic_synced(&dst_dir.join("config.ini"), &ini).unwrap();

        let raw_ini = fs::read_to_string(dst_dir.join("config.ini")).unwrap();
        let parsed = parse_config_ini(&raw_ini).expect("portable config.ini must parse");
        assert_eq!(parsed.mac_dock_icon_size, 48);
        assert_eq!(parsed.w_apps.label_font_size_px, 18);
        assert_eq!(parsed.w_apps.card_opacity_pct, 0);
        assert_eq!(parsed.mac_dock_pinned.len(), 32);
        assert_eq!(parsed.mac_dock_pinned[31].name, "App 31");
        assert_eq!(parsed.wallpaper_path, cfg.wallpaper_path);

        // Clamp guard verification for dock icon size (24..=96), shelf/card opacity (0..=100), padding/spacing, and label font size (10..=20)
        let clamp_ini = "[Taskbar]\nmac_dock_icon_size=140\nw_apps_label_font_size=28\nw_apps_card_opacity=220\nw_shelf_glass_pct=150\nw_shelf_frame_pad=50\nw_shelf_icon_gap=50\nw_shelf_edge_margin=99\nw_apps_icon_inset=99\n";
        let (clamped_hi, _, _, _) = parse_config_body(clamp_ini, true);
        assert_eq!(clamped_hi.mac_dock_icon_size, 96);
        assert_eq!(clamped_hi.w_apps.label_font_size_px, 20);
        assert_eq!(clamped_hi.w_apps.card_opacity_pct, 100);
        assert_eq!(clamped_hi.w_shelf.glass_alpha_pct, 100);
        assert_eq!(clamped_hi.w_shelf.frame_pad_px, 20);
        assert_eq!(clamped_hi.w_shelf.icon_gap_px, 24);
        assert_eq!(clamped_hi.w_shelf.edge_margin_px, 32);
        assert_eq!(clamped_hi.w_apps.icon_inset_pct, 22);
        let clamp_lo_ini = "[Taskbar]\nmac_dock_icon_size=12\nw_apps_label_font_size=4\nw_apps_card_opacity=45\nw_shelf_glass_pct=0\nmac_dock_enabled=1\nmac_dock_hide=smart\n";
        let (clamped_lo, _, _, _) = parse_config_body(clamp_lo_ini, true);
        assert_eq!(clamped_lo.mac_dock_icon_size, 24);
        assert_eq!(clamped_lo.w_apps.label_font_size_px, 10);
        assert_eq!(clamped_lo.w_apps.card_opacity_pct, 45);
        assert_eq!(clamped_lo.w_shelf.glass_alpha_pct, 0);
        assert_eq!(
            clamped_lo.mac_dock_hide,
            MacDockHideMode::AlwaysVisible,
            "Legacy SmartAutoHide must coerce cleanly to AlwaysVisible on Dock themes"
        );

        // 3-State Bar / Top Bar gating: Bar OFF locks Top Bar OFF; Bar ON unlocks Top Bar ON/OFF independently
        let mut u_cfg = AppConfig::default();
        u_cfg.apply_taskbar_theme_preset(TaskbarTheme::QuartzShellDock);
        assert!(!u_cfg.is_dock_bar_on(), "Non-Clean docks default to Bar OFF (all-in-one dock)");
        assert!(!u_cfg.is_clean_top_bar_active());
        u_cfg.dock_bar_enabled = true;
        assert!(u_cfg.is_dock_bar_on());
        assert!(!u_cfg.is_clean_top_bar_active());
        u_cfg.clean_top_bar_enabled = true;
        assert!(u_cfg.is_clean_top_bar_active());
        u_cfg.dock_bar_enabled = false;
        assert!(!u_cfg.is_dock_bar_on());
        assert!(!u_cfg.is_clean_top_bar_active());
        u_cfg.dock_bar_enabled = true;
        assert!(u_cfg.is_dock_bar_on());
        assert!(u_cfg.is_clean_top_bar_active());
        u_cfg.mac_dock_hide = MacDockHideMode::StealthHide;
        assert!(!u_cfg.is_clean_top_bar_active(), "StealthHide hides Top Bar too");
        u_cfg.mac_dock_hide = MacDockHideMode::AlwaysVisible;
        u_cfg.mac_dock_edge = MacDockEdge::Bottom;
        u_cfg.set_clean_top_bar_edge(CleanTopBarEdge::Bottom);
        assert_eq!(u_cfg.mac_dock_edge, MacDockEdge::Top);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn tray_clock_card_style_hidden_emoji_input_ini_roundtrip() {
        let mut cfg = AppConfig::default();
        assert_eq!(RAZORPAY_SUPPORT_URL, "https://razorpay.me/@AutumnDeck");
        assert!(cfg.w_tray.show_hidden_chevron);
        assert!(cfg.w_tray.show_emoji, "Emoji key must default ON");
        assert!(cfg.w_tray.show_input, "Input indicator must default ON");
        assert!(!cfg.widgets_locked, "Lock Widget Positions must default OFF");
        assert!(cfg.secondary_display_enabled, "Secondary Display must default ON");
        cfg.w_tray.show_hidden_chevron = false;
        cfg.w_tray.show_emoji = true;
        cfg.w_tray.show_input = true;
        cfg.secondary_display_enabled = false;
        cfg.studio_theme = StudioTheme::CleanLight;
        cfg.studio_scale_pct = 115;
        cfg.studio_font_scale_pct = 110;
        cfg.w_tray.card_style = DockSlotCardStyle::FlatTile;
        cfg.w_clock.card_style = DockSlotCardStyle::MatchDockIcons;
        cfg.w_tray.set_status_icons_on(false);
        assert!(!cfg.w_tray.is_status_icons_any_on());
        assert!(!cfg.w_tray.is_all_elements_off(), "Emoji/Input enabled must keep tray active");

        let ini = serialize_config_ini(&cfg);
        let parsed = parse_config_ini(&ini).expect("parse ini");
        assert!(!parsed.w_tray.show_hidden_chevron);
        assert!(parsed.w_tray.show_emoji);
        assert!(parsed.w_tray.show_input);
        assert!(!parsed.secondary_display_enabled);
        assert_eq!(parsed.studio_theme, StudioTheme::CleanLight);
        assert_eq!(parsed.studio_scale_pct, 115);
        assert_eq!(parsed.studio_font_scale_pct, 110);
        assert_eq!(parsed.w_tray.card_style, DockSlotCardStyle::FlatTile);
        assert_eq!(parsed.w_clock.card_style, DockSlotCardStyle::MatchDockIcons);
        assert_eq!(DockSlotCardStyle::from_str("dock_match"), DockSlotCardStyle::MatchDockIcons);
        assert!(!parsed.w_tray.is_status_icons_any_on());

        // MSIX / WindowsApps startup registration MUST use explorer.exe shell:AppsFolder\<PFN>!AutumnDeck
        // instead of raw C:\Program Files\WindowsApps\... paths (which throw permission popups!).
        let winapps_exe = Path::new(
            r"C:\Program Files\WindowsApps\AutumnDeck.AutumnDeck_1.7.0.0_x64__gd1qqzaw1wjw0\AutumnDeck.exe",
        );
        let (run_v, cmd_v, args_v, wd_v) =
            build_startup_launch_spec(winapps_exe, Some("AutumnDeck.AutumnDeck_gd1qqzaw1wjw0"));
        assert_eq!(
            run_v,
            "explorer.exe shell:AppsFolder\\AutumnDeck.AutumnDeck_gd1qqzaw1wjw0!AutumnDeck"
        );
        assert_eq!(cmd_v, "explorer.exe");
        assert_eq!(
            args_v.as_deref(),
            Some("shell:AppsFolder\\AutumnDeck.AutumnDeck_gd1qqzaw1wjw0!AutumnDeck")
        );
        assert!(wd_v.is_none());

        let normal_exe = Path::new(r"C:\Program Files\AutumnDeck\AutumnDeck.exe");
        let (n_run, n_cmd, n_args, n_wd) = build_startup_launch_spec(normal_exe, None);
        assert_eq!(n_run, r#""C:\Program Files\AutumnDeck\AutumnDeck.exe""#);
        assert_eq!(n_cmd, r"C:\Program Files\AutumnDeck\AutumnDeck.exe");
        assert!(n_args.is_none());
        assert_eq!(n_wd.as_deref(), Some(r"C:\Program Files\AutumnDeck"));

        // With start_minimized=true, desktop startup spec includes --minimized in Run & Task Scheduler
        let (m_run, m_cmd, m_args, _) =
            build_startup_launch_spec_with_minimized(normal_exe, None, true);
        assert_eq!(m_run, r#""C:\Program Files\AutumnDeck\AutumnDeck.exe" --minimized"#);
        assert_eq!(m_cmd, r"C:\Program Files\AutumnDeck\AutumnDeck.exe");
        assert_eq!(m_args.as_deref(), Some("--minimized"));

        let mut sm_cfg = AppConfig::default();
        assert!(sm_cfg.start_minimized, "start_minimized must default ON for silent boot");
        sm_cfg.start_minimized = false;
        let sm_ini = serialize_config_ini(&sm_cfg);
        assert!(!parse_config_ini(&sm_ini).unwrap().start_minimized);
    }

    #[test]
    fn widgets_monitor_idx_mag_250_and_spacer_pin_ini_roundtrip() {
        let mut cfg = AppConfig::default();
        assert!(!cfg.dock_tray_native_quick_settings);
        assert_eq!(cfg.dock_thumb_delay_ms, 350);
        cfg.widgets_monitor_idx = 2;
        cfg.mac_dock_mag_pct = 400;
        cfg.dock_tray_native_quick_settings = true;
        cfg.dock_thumb_delay_ms = 3000;
        cfg.mac_dock_pinned.push(make_dock_spacer_pin());

        let ini = serialize_config_ini(&cfg);
        assert!(ini.contains("widgets_monitor_idx=2"));
        assert!(ini.contains("dock_tray_native_quick_settings=1"));
        assert!(ini.contains("dock_thumb_delay_ms=3000"));
        let parsed = parse_config_ini(&ini).expect("parsed ini");
        assert_eq!(parsed.widgets_monitor_idx, 2);
        assert_eq!(parsed.mac_dock_mag_pct, 400);
        assert!(parsed.dock_tray_native_quick_settings);
        assert_eq!(parsed.dock_thumb_delay_ms, 3000);
        assert!(parsed.mac_dock_pinned.iter().any(is_dock_spacer_pin));

        // Alias + clamp check
        let alias_ini = ini
            .replace("widgets_monitor_idx=2", "dt_monitor_idx=12")
            .replace("mac_dock_mag_pct=400", "mac_dock_mag_pct=999")
            .replace("dock_thumb_delay_ms=3000", "dock_thumb_delay_ms=9999");
        let parsed_clamped = parse_config_ini(&alias_ini).expect("parsed alias ini");
        assert_eq!(parsed_clamped.widgets_monitor_idx, 8);
        assert_eq!(parsed_clamped.mac_dock_mag_pct, 400);
        assert_eq!(parsed_clamped.dock_thumb_delay_ms, 5000);

        // Hover preview master ON/OFF switch INI roundtrip & legacy `dock_thumb_delay_ms=0` compat
        assert!(cfg.dock_hover_preview && cfg.dock_hover_preview_enabled());
        cfg.dock_hover_preview = false;
        cfg.dock_thumb_delay_ms = 2000;
        assert!(!cfg.dock_hover_preview_enabled());
        let hp_ini = serialize_config_ini(&cfg);
        assert!(hp_ini.contains("dock_hover_preview=0"));
        let hp_parsed = parse_config_ini(&hp_ini).expect("parsed hover preview ini");
        assert!(!hp_parsed.dock_hover_preview);
        assert_eq!(hp_parsed.dock_thumb_delay_ms, 2000);
        assert!(!hp_parsed.dock_hover_preview_enabled());

        let legacy_off_ini = hp_ini
            .replace("dock_hover_preview=0\n", "")
            .replace("dock_thumb_delay_ms=2000", "dock_thumb_delay_ms=0");
        let legacy_parsed = parse_config_ini(&legacy_off_ini).expect("parsed legacy off ini");
        assert!(!legacy_parsed.dock_hover_preview);
        assert!(!legacy_parsed.dock_hover_preview_enabled());
    }

    #[test]
    fn strict_portable_data_ini_detection_toggle_and_registry_guard() {
        assert!(!can_modify_registry_startup(true, true));
        assert!(can_modify_registry_startup(true, false));
        assert!(can_modify_registry_startup(false, true));
        assert!(can_modify_registry_startup(false, false));

        let base = std::env::temp_dir().join(format!(
            "autumn_strict_portable_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let exe_dir = base.join("AppBin");
        let roaming = base.join("Roaming").join("AutumnDeck");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(roaming.join("Themes").join("Custom")).unwrap();
        fs::create_dir_all(roaming.join("wallpapers")).unwrap();
        fs::write(roaming.join("Themes").join("Custom").join("t.ini"), "ok=1\n").unwrap();
        fs::write(roaming.join("wallpapers").join("w.mp4"), b"wp").unwrap();
        fs::write(roaming.join("pill_cache.ini"), "cached\n").unwrap();

        let mut cfg = AppConfig::default();
        cfg.wallpaper_path = roaming
            .join("wallpapers")
            .join("w.mp4")
            .to_string_lossy()
            .into_owned();

        // Enable portable mode -> creates portable.txt & migrates data + rewrites wallpaper path
        let p_data = enable_portable_mode_in(&exe_dir, &roaming, &cfg)
            .expect("enable_portable_mode_in must succeed");
        assert_eq!(p_data, exe_dir.join("Data"));
        assert!(exe_dir.join("portable.txt").is_file());
        assert!(p_data.join("Themes").join("Custom").join("t.ini").is_file());
        assert!(p_data.join("wallpapers").join("w.mp4").is_file());
        assert!(p_data.join("pill_cache.ini").is_file());
        let p_raw = fs::read_to_string(p_data.join("config.ini")).unwrap();
        let p_parsed = parse_config_ini(&p_raw).unwrap();
        assert_eq!(
            PathBuf::from(&p_parsed.wallpaper_path),
            p_data.join("wallpapers").join("w.mp4")
        );

        // Even if portable.txt is deleted, existing .\Data\config.ini keeps Portable Mode active
        fs::remove_file(exe_dir.join("portable.txt")).unwrap();
        let (det_dir, det_port) =
            resolve_app_data_dir(Some(&exe_dir), false, Some(base.join("Roaming").as_path()));
        assert!(det_port);
        assert_eq!(det_dir, p_data);

        // Disabling portable mode migrates back to Roaming and archives .\Data\config.ini
        let std_dir = disable_portable_mode_in(&exe_dir, &roaming, &p_parsed)
            .expect("disable_portable_mode_in must succeed");
        assert_eq!(std_dir, roaming);
        assert!(!exe_dir.join("portable.txt").exists());
        assert!(!p_data.join("config.ini").exists());
        assert!(p_data.join("config.portable.bak").is_file());
        let (after_dir, after_port) =
            resolve_app_data_dir(Some(&exe_dir), false, Some(base.join("Roaming").as_path()));
        assert!(!after_port);
        assert_eq!(after_dir, roaming);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn quick_settings_visibility_toggles_ini_roundtrip_and_artisan_dock_constraints() {
        let mut cfg = AppConfig::default();
        assert!(!cfg.dock_tray_native_quick_settings);
        assert_eq!(cfg.qs_visible_section_count(), 9);
        cfg.dock_tray_native_quick_settings = true;
        cfg.qs_show_toggles = false;
        cfg.qs_show_actions = false;
        cfg.qs_show_media = false;
        cfg.qs_show_battery = false;
        assert_eq!(cfg.qs_visible_section_count(), 5);

        let ini = serialize_config_ini(&cfg);
        assert!(ini.contains("qs_show_connectivity=1"));
        assert!(ini.contains("qs_show_toggles=0"));
        assert!(ini.contains("qs_show_actions=0"));
        assert!(ini.contains("qs_show_media=0"));
        assert!(ini.contains("qs_show_battery=0"));
        assert!(ini.contains("qs_show_settings_btn=1"));

        let parsed = parse_config_ini(&ini).expect("parse quick settings ini");
        assert!(parsed.dock_tray_native_quick_settings);
        assert!(parsed.qs_show_connectivity);
        assert!(!parsed.qs_show_toggles);
        assert!(!parsed.qs_show_actions);
        assert!(!parsed.qs_show_media);
        assert!(parsed.qs_show_brightness);
        assert!(parsed.qs_show_volume);
        assert!(!parsed.qs_show_battery);
        assert!(parsed.qs_show_audio_out);
        assert!(parsed.qs_show_settings_btn);
        assert_eq!(parsed.qs_visible_section_count(), 5);

        let mut reset_cfg = parsed;
        reset_cfg.reset_dock_style_keep_theme();
        assert!(!reset_cfg.dock_tray_native_quick_settings);
        assert_eq!(reset_cfg.qs_visible_section_count(), 9);

        // Artisan Collector dock theme constraints must match Clean & Minimal parity
        for &th in &TaskbarTheme::ARTISAN_COLLECTOR_FOLDER {
            assert!(th.uses_virtual_dock(), "{:?} must use virtual dock", th);
            assert!(
                th.uses_clean_dock_architecture(),
                "{:?} must opt into clean dock architecture",
                th
            );
            assert!(
                !th.uses_icon_pads(),
                "{:?} must not shrink icons with unused icon pads",
                th
            );
            assert_eq!(
                th.preview_preset().0,
                PillMode::UnifiedPill,
                "{:?} preview preset must match single-dock UnifiedPill layout",
                th
            );
            let mut tc = AppConfig::default();
            tc.apply_taskbar_theme_preset(th);
            assert!(
                !tc.is_dock_bar_on() && !tc.is_clean_top_bar_active(),
                "{:?} must default Top Bar OFF until the user opts in",
                th
            );
            tc.dock_bar_enabled = true;
            tc.clean_top_bar_enabled = true;
            assert!(
                tc.is_dock_bar_on() && tc.is_clean_top_bar_active(),
                "{:?} must support enabling paired Top Bar when toggled ON",
                th
            );
        }
    }

    #[test]
    fn auto_update_settings_ini_roundtrip_and_version_check() {
        assert_eq!(env!("CARGO_PKG_VERSION"), "2.2.9");
        let mut cfg = AppConfig::default();
        // Auto-check updates defaults ON (user can toggle Off anytime in App Settings)
        assert!(cfg.auto_check_updates);
        assert_eq!(cfg.last_update_check_epoch, 0);

        cfg.auto_check_updates = false;
        cfg.last_update_check_epoch = 1_796_500_000;
        let ini = serialize_config_ini(&cfg);
        assert!(ini.contains("auto_check_updates=0"));
        assert!(ini.contains("last_update_check_epoch=1796500000"));

        let parsed = parse_config_ini(&ini).expect("parse auto_update ini");
        assert!(!parsed.auto_check_updates);
        assert_eq!(parsed.last_update_check_epoch, 1_796_500_000);

        cfg.auto_check_updates = true;
        let ini_on = serialize_config_ini(&cfg);
        assert!(ini_on.contains("auto_check_updates=1"));
        assert!(parse_config_ini(&ini_on).expect("parse on").auto_check_updates);
        assert!(MS_STORE_PDP_URI.contains(MS_STORE_PRODUCT_ID));
    }

    #[test]
    fn live_wallpaper_themes_ini_roundtrip_and_metadata() {
        assert_eq!(LiveWallpaperTheme::ALL_THEMES.len(), 63);
        assert!(!LiveWallpaperTheme::ObservableUniverse3D.is_plus_only());
        assert!(!LiveWallpaperTheme::SpatialPhotoStudio.is_plus_only());
        assert!(LiveWallpaperTheme::SpatialPhotoStudio.uses_custom_photo_backdrop());
        assert_eq!(
            LiveWallpaperTheme::SpatialPhotoStudio.weight_tier(),
            WallpaperWeightTier::Light
        );
        assert_eq!(LiveWallpaperTheme::SpatialPhotoStudio.thumb_atlas_slot(), None);
        assert!(LiveWallpaperTheme::MarsExplorer3D.is_plus_only());
        assert!(LiveWallpaperTheme::GhibliSkyCastleGarden.is_plus_only());
        assert!(LiveWallpaperTheme::AnimeGirlLofiRainRoom.is_plus_only());
        assert!(LiveWallpaperTheme::AnimeBoyCrimsonRonin.is_plus_only());
        assert!(LiveWallpaperTheme::NatureAuroraFjord.is_plus_only());
        assert!(LiveWallpaperTheme::LivingPhotoFxStudio.is_plus_only());
        assert!(LiveWallpaperTheme::LivingPhotoFxStudio.uses_custom_photo_backdrop());
        assert!(!LiveWallpaperTheme::LiveNightEarthGlobe.is_plus_only());
        assert_eq!(
            LiveWallpaperTheme::ALL_THEMES
                .iter()
                .filter(|t| t.is_living_art())
                .count(),
            31
        );
        for &th in &LiveWallpaperTheme::ALL_THEMES {
            assert!(th.is_shader());
            assert_eq!(LiveWallpaperTheme::from_str(th.as_str()), th);
            assert!(!th.title().is_empty());
            assert!(!th.subtitle().is_empty());
            let (v0, v1) = th.variant_labels();
            assert!(!v0.is_empty() && !v1.is_empty());
        }
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.wallpaper_theme, LiveWallpaperTheme::None);
        cfg.wallpaper_theme = LiveWallpaperTheme::KintsugiSumi;
        cfg.wallpaper_theme_variant = 1;
        cfg.wallpaper_theme_speed_pct = 135;
        cfg.wallpaper_mouse_react = false;
        cfg.wallpaper_audio_react = true;
        let ini = serialize_config_ini(&cfg);
        assert!(ini.contains("wallpaper_theme=kintsugi_sumi"));
        assert!(ini.contains("wallpaper_theme_variant=1"));
        assert!(ini.contains("wallpaper_theme_speed_pct=135"));
        assert!(ini.contains("wallpaper_mouse_react=0"));
        assert!(ini.contains("wallpaper_audio_react=1"));

        let parsed = parse_config_ini(&ini).expect("parse live wallpaper theme ini");
        assert_eq!(parsed.wallpaper_theme, LiveWallpaperTheme::KintsugiSumi);
        assert_eq!(parsed.wallpaper_theme_variant, 1);
        assert_eq!(parsed.wallpaper_theme_speed_pct, 135);
        assert!(!parsed.wallpaper_mouse_react);
        assert!(parsed.wallpaper_audio_react);
    }

    #[test]
    fn portable_mode_localizes_lnk_shortcuts_to_data_shortcuts() {
        let base = std::env::temp_dir().join(format!(
            "autumn_portable_lnk_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let user_pins = base.join("UserProfile").join("TaskBar");
        let exe_dir = base.join("PortableUsbA").join("AutumnDeck");
        let roaming = base.join("Roaming");
        fs::create_dir_all(&user_pins).unwrap();
        fs::create_dir_all(&exe_dir).unwrap();
        let fake_lnk = user_pins.join("Calculator.lnk");
        fs::write(&fake_lnk, b"fake-lnk-payload").unwrap();

        let mut cfg = AppConfig::default();
        cfg.mac_dock_pinned = vec![
            AppShortcut {
                name: "Calculator".to_string(),
                path: fake_lnk.to_string_lossy().to_string(),
                offset_x: 0,
                offset_y: 0,
            },
            AppShortcut {
                name: "Settings".to_string(),
                path: "ms-settings:".to_string(),
                offset_x: 0,
                offset_y: 0,
            },
            make_dock_spacer_pin(),
        ];

        let p_data = enable_portable_mode_in(&exe_dir, &roaming, &cfg)
            .expect("enable_portable_mode_in must localize shortcuts");
        let copied_lnk = p_data.join("Shortcuts").join("Calculator.lnk");
        assert!(copied_lnk.is_file(), "Calculator.lnk must be copied into Data\\Shortcuts\\");

        let raw_ini = fs::read_to_string(p_data.join("config.ini")).unwrap();
        assert!(
            raw_ini.contains("dock_pin_0_path=Data\\Shortcuts\\Calculator.lnk"),
            "Portable config.ini must store relative Data\\Shortcuts path, got:\n{}",
            raw_ini
        );
        assert!(
            !raw_ini.contains("UserProfile"),
            "Portable config.ini must not retain user-profile shortcut path"
        );
        assert!(raw_ini.contains("dock_pin_1_path=ms-settings:"));
        assert!(raw_ini.contains("dock_pin_2_path=__autumn_spacer__"));

        // Simulate moving the portable folder to another drive/PC and resolving relative path
        let moved_data = base.join("PortableUsbB").join("AutumnDeck").join("Data");
        let resolved = resolve_portable_app_path_in("Data\\Shortcuts\\Calculator.lnk", Some(&moved_data));
        assert_eq!(
            PathBuf::from(&resolved),
            moved_data.join("Shortcuts").join("Calculator.lnk")
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn v221_soundscape_multimonitor_and_smart_rules_ini_roundtrip() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.soundscape_track, SoundscapeTrack::Off);
        assert_eq!(cfg.soundscape_volume_pct, 35);
        assert!(cfg.soundscape_pause_on_media);
        assert_eq!(cfg.secondary_wallpaper_theme, LiveWallpaperTheme::None);
        assert_eq!(cfg.secondary_dock_edge, None);
        assert!(!cfg.smart_rules_enabled);
        assert_eq!(cfg.smart_day_start_hour, 7);
        assert_eq!(cfg.smart_night_start_hour, 19);
        assert!(cfg.smart_focus_eco_apps);

        cfg.soundscape_track = SoundscapeTrack::RainOnGlass;
        cfg.soundscape_volume_pct = 62;
        cfg.soundscape_pause_on_media = false;
        cfg.soundscape_ignore_apps = "myclipper.exe, customdsp.exe".to_string();
        cfg.secondary_wallpaper_theme = LiveWallpaperTheme::LiveNightEarthGlobe;
        cfg.secondary_dock_edge = Some(MacDockEdge::Left);
        cfg.smart_rules_enabled = true;
        cfg.smart_day_theme = LiveWallpaperTheme::PaperTheaterLighthouse;
        cfg.smart_night_theme = LiveWallpaperTheme::ObservatoryRainGlass;
        cfg.smart_day_start_hour = 6;
        cfg.smart_night_start_hour = 20;
        cfg.smart_focus_eco_apps = false;

        let ini = serialize_config_ini(&cfg);
        assert!(ini.contains("soundscape_track=rain_on_glass"));
        assert!(ini.contains("soundscape_volume_pct=62"));
        assert!(ini.contains("soundscape_pause_on_media=0"));
        assert!(ini.contains("soundscape_ignore_apps=myclipper.exe, customdsp.exe"));
        assert!(ini.contains("secondary_wallpaper_theme=live_night_earth_globe"));
        assert!(ini.contains("secondary_dock_edge=left"));
        assert!(ini.contains("smart_rules_enabled=1"));
        assert!(ini.contains("smart_day_start_hour=6"));
        assert!(ini.contains("smart_night_start_hour=20"));
        assert!(ini.contains("smart_focus_eco_apps=0"));

        let parsed = parse_config_ini(&ini).expect("parse v2.2.1 config");
        assert_eq!(parsed.soundscape_track, SoundscapeTrack::RainOnGlass);
        assert_eq!(parsed.soundscape_volume_pct, 62);
        assert!(!parsed.soundscape_pause_on_media);
        assert_eq!(parsed.soundscape_ignore_apps, "myclipper.exe, customdsp.exe");
        assert_eq!(
            parsed.secondary_wallpaper_theme,
            LiveWallpaperTheme::LiveNightEarthGlobe
        );
        assert_eq!(parsed.secondary_dock_edge, Some(MacDockEdge::Left));
        assert!(parsed.smart_rules_enabled);
        assert_eq!(
            parsed.smart_day_theme,
            LiveWallpaperTheme::PaperTheaterLighthouse
        );
        assert_eq!(
            parsed.smart_night_theme,
            LiveWallpaperTheme::ObservatoryRainGlass
        );
        assert_eq!(parsed.smart_day_start_hour, 6);
        assert_eq!(parsed.smart_night_start_hour, 20);
        assert!(!parsed.smart_focus_eco_apps);
    }

    #[test]
    fn spatial_phase3_fx_off_default_and_per_photo_profile_roundtrip() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.spatial_photo_mode, 5, "Spatial FX must default to FX Off (mode 5)");
        assert_eq!(cfg.spatial_photo_clock_layout, 0);
        assert_eq!(cfg.spatial_photo_clock_scale_pct, 100);
        assert_eq!(cfg.spatial_photo_clock_x_pct, 0);
        assert_eq!(cfg.spatial_photo_clock_y_pct, 0);
        assert_eq!(cfg.spatial_photo_clock_depth_z, 0);
        assert!(!cfg.spatial_photo_now_playing);

        cfg.spatial_photo_clock_layout = 1;
        cfg.spatial_photo_clock_scale_pct = 132;
        cfg.spatial_photo_clock_x_pct = 74;
        cfg.spatial_photo_clock_y_pct = 38;
        cfg.spatial_photo_clock_depth_z = 99;
        cfg.spatial_photo_now_playing = true;
        let ini = serialize_config_ini(&cfg);
        let parsed = parse_config_ini(&ini).expect("parse phase3 spatial config");
        assert_eq!(parsed.spatial_photo_mode, 5);
        assert_eq!(parsed.spatial_photo_clock_layout, 1);
        assert_eq!(parsed.spatial_photo_clock_scale_pct, 132);
        assert_eq!(parsed.spatial_photo_clock_x_pct, 74);
        assert_eq!(parsed.spatial_photo_clock_y_pct, 38);
        assert_eq!(parsed.spatial_photo_clock_depth_z, 99);
        assert!(parsed.spatial_photo_now_playing);

        // Per-photo profile save / load roundtrip in an isolated temp file
        let tmp = std::env::temp_dir().join(format!(
            "autumn_spatial_prof_test_{}.ini",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);
        let prof_jup = SpatialPhotoProfile::from_config(&parsed);
        save_spatial_photo_profile_at(&tmp, r"C:\Photos\Jupiter_4K.jpg", prof_jup);
        let mut other = AppConfig::default();
        other.spatial_photo_clock_layout = 2;
        other.spatial_photo_clock_depth_z = 42;
        save_spatial_photo_profile_at(
            &tmp,
            r"C:\Photos\Tokyo_Rain.jpg",
            SpatialPhotoProfile::from_config(&other),
        );
        let loaded_jup = load_spatial_photo_profile_at(&tmp, r"c:/photos/jupiter_4k.jpg")
            .expect("case & slash-normalized key must match");
        assert_eq!(loaded_jup, prof_jup);
        let loaded_tokyo = load_spatial_photo_profile_at(&tmp, r"C:\Photos\Tokyo_Rain.jpg")
            .expect("second photo profile must coexist");
        assert_eq!(loaded_tokyo.clock_layout, 2);
        assert_eq!(loaded_tokyo.clock_depth_z, 42);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn multi_monitor_extended_ini_roundtrip_and_trademark_cleanup() {
        assert_eq!(WallpaperGalleryFilter::Ghibli.label(), "Cozy");
        assert!(
            !LiveWallpaperTheme::GhibliWindmillCoast
                .badge()
                .to_ascii_lowercase()
                .contains("ghibli")
        );
        assert!(
            !LiveWallpaperTheme::GhibliWindmillCoast
                .subtitle()
                .to_ascii_lowercase()
                .contains("ghibli")
        );

        let mut cfg = AppConfig::default();
        cfg.secondary_wallpaper_off = true;
        cfg.secondary_wallpaper_path = r"C:\Walls\Portrait_M2.jpg".to_string();
        cfg.secondary_pause_covered = false;
        cfg.secondary_dock_hidden = true;
        let ini = serialize_config_ini(&cfg);
        let parsed = parse_config_ini(&ini).expect("parse extended multi-monitor config");
        assert!(parsed.secondary_wallpaper_off);
        assert_eq!(parsed.secondary_wallpaper_path, r"C:\Walls\Portrait_M2.jpg");
        assert!(!parsed.secondary_pause_covered);
        assert!(parsed.secondary_dock_hidden);
    }

    #[test]
    fn v230_living_playlist_and_span_roundtrip() {
        let mut cfg = AppConfig::default();
        cfg.wallpaper_span_monitors = true;
        cfg.spatial_playlist_folder = r"C:\Users\Test\4K_Walls".to_string();
        cfg.spatial_playlist_enabled = true;
        cfg.spatial_playlist_interval_secs = 15;
        cfg.spatial_playlist_shuffle = false;
        cfg.spatial_playlist_transition = 4;
        let ini = serialize_config_ini(&cfg);
        let parsed = parse_config_ini(&ini).expect("parse v2.3.0 config");
        assert!(parsed.wallpaper_span_monitors);
        assert_eq!(parsed.spatial_playlist_folder, r"C:\Users\Test\4K_Walls");
        assert!(parsed.spatial_playlist_enabled);
        assert_eq!(parsed.spatial_playlist_interval_secs, 15);
        assert!(!parsed.spatial_playlist_shuffle);
        assert_eq!(parsed.spatial_playlist_transition, 4);
        // Legacy `spatial_playlist_interval_mins` migrates cleanly into seconds
        let legacy_ini = ini.replace(
            "spatial_playlist_interval_secs=15",
            "spatial_playlist_interval_mins=30",
        );
        let legacy = parse_config_ini(&legacy_ini).expect("parse legacy interval_mins");
        assert_eq!(legacy.spatial_playlist_interval_secs, 1800);
        assert_eq!(spatial_transition_label(0), "Auto (Smart)");
        assert_eq!(spatial_transition_label(1), "Subject Sketch");
        assert_eq!(spatial_transition_label(2), "Ink Wash");
        assert_eq!(spatial_transition_label(3), "Prism Shatter");
        assert_eq!(spatial_transition_label(4), "Katana Slice");
        assert_eq!(spatial_transition_label(5), "Liquid Ripple");
        assert_eq!(spatial_transition_label(6), "Depth Emerge");
        assert_eq!(spatial_transition_label(7), "Soft Fade");
        assert_eq!(spatial_transition_label(8), "Instant");
        assert_eq!(next_spatial_transition(0), 1);
        assert_eq!(next_spatial_transition(8), 0);

        // Verify v2.2.4 Smart Auto Director + Multi-Monitor Sync All & Secondary Dock Theme roundtrip
        let mut cfg2 = AppConfig::default();
        assert!(cfg2.spatial_photo_auto_director);
        assert_eq!(cfg2.spatial_photo_remix_slot, 0);
        assert!(cfg2.multi_monitor_sync_all);
        assert_eq!(cfg2.secondary_dock_theme, None);
        cfg2.spatial_photo_auto_director = false;
        cfg2.spatial_photo_remix_slot = 2;
        cfg2.multi_monitor_sync_all = false;
        cfg2.secondary_dock_theme = Some(TaskbarTheme::PrismaticCrystalDock);
        cfg2.secondary_wallpaper_variant = 1;
        let ini2 = serialize_config_ini(&cfg2);
        let parsed2 = parse_config_ini(&ini2).expect("parse v2.2.4 auto director & multi-mon config");
        assert!(!parsed2.spatial_photo_auto_director);
        assert_eq!(parsed2.spatial_photo_remix_slot, 2);
        assert!(!parsed2.multi_monitor_sync_all);
        assert_eq!(parsed2.secondary_dock_theme, Some(TaskbarTheme::PrismaticCrystalDock));
        assert_eq!(parsed2.secondary_wallpaper_variant, 1);

        // Verify decouple snapshot & sync_all_monitors_now helpers
        let mut dec = AppConfig::default();
        dec.wallpaper_theme = LiveWallpaperTheme::AnimeMoonlitSilhouette;
        dec.tb_theme = TaskbarTheme::Os26LiquidGlassDark;
        dec.mac_dock_edge = MacDockEdge::Bottom;
        dec.multi_monitor_sync_all = false;
        dec.ensure_secondary_decoupled_snapshot();
        assert_eq!(dec.secondary_wallpaper_theme, LiveWallpaperTheme::AnimeMoonlitSilhouette);
        assert_eq!(dec.secondary_dock_theme, Some(TaskbarTheme::Os26LiquidGlassDark));
        assert_eq!(dec.secondary_dock_edge, Some(MacDockEdge::Bottom));
        dec.sync_all_monitors_now();
        assert!(dec.multi_monitor_sync_all);
        assert_eq!(dec.secondary_wallpaper_theme, LiveWallpaperTheme::None);
        assert_eq!(dec.secondary_dock_theme, None);
        assert_eq!(dec.secondary_dock_edge, None);

        let photos = vec![
            r"C:\Walls\a.jpg".to_string(),
            r"C:\Walls\b.png".to_string(),
            r"C:\Walls\c.webp".to_string(),
        ];
        // Sequential advances deterministically with wrap-around
        assert_eq!(
            pick_next_playlist_photo(&photos, r"c:/walls/a.jpg", false, 1).as_deref(),
            Some(r"C:\Walls\b.png")
        );
        assert_eq!(
            pick_next_playlist_photo(&photos, r"C:\Walls\c.webp", false, 1).as_deref(),
            Some(r"C:\Walls\a.jpg")
        );
        // Shuffle NEVER repeats current photo back-to-back across 32 seeds
        for s in 0..32u64 {
            let next = pick_next_playlist_photo(&photos, r"C:\Walls\b.png", true, s).unwrap();
            assert_ne!(next, r"C:\Walls\b.png");
        }
        // Full 5s -> 15s -> 30s -> 1m -> 5m -> 15m -> 30m -> 1h -> On Unlock -> 5s cadence
        assert_eq!(next_spatial_playlist_interval(5), 15);
        assert_eq!(next_spatial_playlist_interval(15), 30);
        assert_eq!(next_spatial_playlist_interval(30), 60);
        assert_eq!(next_spatial_playlist_interval(60), 300);
        assert_eq!(next_spatial_playlist_interval(300), 900);
        assert_eq!(next_spatial_playlist_interval(900), 1800);
        assert_eq!(next_spatial_playlist_interval(1800), 3600);
        assert_eq!(next_spatial_playlist_interval(3600), 0);
        assert_eq!(next_spatial_playlist_interval(0), 5);
        assert_eq!(spatial_playlist_interval_label(5), "5s");
        assert_eq!(spatial_playlist_interval_label(15), "15s");
        assert_eq!(spatial_playlist_interval_label(30), "30s");
        assert_eq!(spatial_playlist_interval_label(60), "1m");
        assert_eq!(spatial_playlist_interval_label(300), "5m");
        assert_eq!(spatial_playlist_interval_label(900), "15m");
        assert_eq!(spatial_playlist_interval_label(3600), "1h");
        assert_eq!(spatial_playlist_interval_label(0), "On Unlock");
    }

    #[test]
    fn window_minimize_fx_config_roundtrip() {
        for &fx in &WindowMinimizeFx::ALL {
            assert_eq!(WindowMinimizeFx::from_str(fx.as_str()), fx);
            assert!(!fx.label().is_empty());
        }
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.dock_win_fx, WindowMinimizeFx::Genie);
        assert_eq!(cfg.dock_win_fx_speed_ms, 340);
        assert_eq!(cfg.dock_win_fx_intensity_pct, 68);
        assert!(cfg.dock_win_fx_on_minimize);
        assert!(cfg.dock_win_fx_on_restore);
        assert!(cfg.dock_win_fx_hook_native);

        cfg.dock_win_fx = WindowMinimizeFx::PaperFold;
        cfg.dock_win_fx_speed_ms = 480;
        cfg.dock_win_fx_intensity_pct = 85;
        cfg.dock_win_fx_on_minimize = true;
        cfg.dock_win_fx_on_restore = false;
        cfg.dock_win_fx_hook_native = false;

        let ini = serialize_config_ini(&cfg);
        let parsed = parse_config_ini(&ini).expect("parse window minimize fx config");
        assert_eq!(parsed.dock_win_fx, WindowMinimizeFx::PaperFold);
        assert_eq!(parsed.dock_win_fx_speed_ms, 480);
        assert_eq!(parsed.dock_win_fx_intensity_pct, 85);
        assert!(parsed.dock_win_fx_on_minimize);
        assert!(!parsed.dock_win_fx_on_restore);
        assert!(!parsed.dock_win_fx_hook_native);
    }

    #[test]
    fn secondary_hdmi_per_monitor_ext_and_custom_skins_ini_and_effective_cfg() {
        let mut cfg = AppConfig::default();
        cfg.widgets_enabled = true;
        cfg.primary_widgets_off = true;
        cfg.secondary_display_enabled = true;
        cfg.secondary_widgets_mode = 1; // Independent Monitor 2
        cfg.secondary_wallpaper_theme = LiveWallpaperTheme::SpatialPhotoStudio;
        cfg.spatial_photo_clock = true;
        cfg.show_datetime = false;
        cfg.show_apps = false;
        cfg.show_vitals = false;
        cfg.show_music = false;
        cfg.show_cc = false;
        for w in &mut cfg.ext_widgets {
            w.enabled = false;
        }
        for s in &mut cfg.custom_skins {
            s.enabled = false;
        }

        // Enable Clock + ALL 14 Extended Widgets + 3 Custom Skins ONLY on Monitor 2
        cfg.secondary_show_datetime = true;
        cfg.secondary_show_apps = true;
        cfg.secondary_show_vitals = false;
        cfg.secondary_show_music = true;
        cfg.secondary_show_cc = true;
        cfg.secondary_ext_enabled = [true; EXT_WIDGET_COUNT];
        cfg.secondary_custom_skins_enabled[RainmeterSkinId::MondClock.idx()] = true;
        cfg.secondary_custom_skins_enabled[RainmeterSkinId::CleartextMusic.idx()] = true;
        cfg.secondary_custom_skins_enabled[RainmeterSkinId::LanoSpectrum.idx()] = true;

        // 1. INI round-trip preserves every single secondary ext & custom skin bit
        let ini = serialize_config_ini(&cfg);
        assert!(ini.contains("secondary_ext_mask=0x"));
        assert!(ini.contains("secondary_custom_skins_mask=0x"));
        let parsed = parse_config_ini(&ini).expect("parse secondary masks ini");
        assert_eq!(parsed.secondary_ext_enabled, [true; EXT_WIDGET_COUNT]);
        assert!(parsed.secondary_custom_skins_enabled[RainmeterSkinId::MondClock.idx()]);
        assert!(parsed.secondary_custom_skins_enabled[RainmeterSkinId::CleartextMusic.idx()]);
        assert!(parsed.secondary_custom_skins_enabled[RainmeterSkinId::LanoSpectrum.idx()]);
        assert!(!parsed.secondary_custom_skins_enabled[RainmeterSkinId::MinimalQuote.idx()]);

        // 2. Independent mode MUST honor explicit secondary_show_datetime even with Spatial Photo Clock active!
        let sec = parsed
            .effective_secondary_widgets_cfg()
            .expect("secondary cfg must be active");
        assert!(
            sec.show_datetime,
            "Explicit Monitor 2 Clock MUST NOT be silently suppressed by Spatial Photo Studio"
        );
        assert!(sec.show_apps && sec.show_music && sec.show_cc && !sec.show_vitals);
        for id in ExtWidgetId::ALL {
            assert!(
                sec.ext_widgets[id.idx()].enabled,
                "Secondary extended widget {:?} must be enabled",
                id
            );
        }
        assert!(sec.custom_skins[RainmeterSkinId::MondClock.idx()].enabled);
        assert!(sec.custom_skins[RainmeterSkinId::CleartextMusic.idx()].enabled);
        assert!(sec.custom_skins[RainmeterSkinId::LanoSpectrum.idx()].enabled);

        // 3. Secondary-only Custom Skin MUST still render even when widgets_enabled == false!
        let mut skin_only = AppConfig::default();
        skin_only.widgets_enabled = false;
        skin_only.secondary_display_enabled = true;
        skin_only.secondary_widgets_mode = 1;
        skin_only.secondary_custom_skins_enabled[RainmeterSkinId::MondClock.idx()] = true;
        let sec_skin = skin_only
            .effective_secondary_widgets_cfg()
            .expect("secondary custom skin alone must activate secondary mirror");
        assert!(sec_skin.custom_skins[RainmeterSkinId::MondClock.idx()].enabled);

        // 4. Snapshot primary -> secondary copies all core + ext + custom skins
        let mut snap = AppConfig::default();
        snap.show_datetime = true;
        snap.ext_widgets[ExtWidgetId::Weather.idx()].enabled = true;
        snap.ext_widgets[ExtWidgetId::Calendar.idx()].enabled = true;
        snap.custom_skins[RainmeterSkinId::MondClock.idx()].enabled = true;
        snap.snapshot_primary_widgets_to_secondary();
        assert!(snap.secondary_show_datetime);
        assert!(snap.secondary_ext_enabled[ExtWidgetId::Weather.idx()]);
        assert!(snap.secondary_ext_enabled[ExtWidgetId::Calendar.idx()]);
        assert!(snap.secondary_custom_skins_enabled[RainmeterSkinId::MondClock.idx()]);
    }

    #[test]
    fn cargo_test_exe_path_guard_blocks_debug_and_release_test_binaries() {
        assert!(is_cargo_test_exe_path(Path::new(
            r"C:\Users\rshre\OneDrive\Desktop\develper\Autumn8K\TaskbarHider\target\debug\deps\AutumnDeck-b628082fdb3d39da.exe"
        )));
        assert!(is_cargo_test_exe_path(Path::new(
            r"C:\repo\target\release\deps\AutumnDeck-1234abcd.exe"
        )));
        assert!(!is_cargo_test_exe_path(Path::new(
            r"C:\Users\rshre\AppData\Local\Programs\AutumnDeck\AutumnDeck.exe"
        )));
        assert!(!is_cargo_test_exe_path(Path::new(
            r"C:\Users\rshre\OneDrive\Desktop\develper\Autumn8K\TaskbarHider\target\release\AutumnDeck.exe"
        )));
    }

    #[test]
    fn notch_config_roundtrip_and_defaults() {
        let def = AppConfig::default();
        assert!(!def.notch_enabled);
        assert_eq!(def.notch_shape, NotchShape::FlushNotch);
        assert_eq!(def.notch_theme, NotchTheme::ObsidianStudio);
        assert_eq!(def.notch_idle_mode, NotchIdleMode::SmartActivity);
        assert_eq!(def.notch_scale_pct, 100);
        assert!(def.notch_show_hud_alerts);
        assert!(def.notch_show_visualizer);
        assert!(def.notch_hide_fullscreen);
        assert!(!def.notch_dodge_maximized);
        assert!(def.notch_hover_expand);
        assert_eq!(def.notch_hover_delay_ms, 0);
        assert!(def.notch_sneak_peek);
        assert_eq!(def.notch_game_mode_style, 0);
        assert!(def.notch_show_weather);
        assert!(!def.any_match_wallpaper());

        let mut cfg = def.clone();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FloatingIsland;
        cfg.notch_theme = NotchTheme::KineticAurora;
        cfg.notch_idle_mode = NotchIdleMode::ClockAndVitals;
        cfg.notch_monitor = 1;
        cfg.notch_scale_pct = 115;
        cfg.notch_match_wallpaper = true;
        cfg.notch_show_hud_alerts = false;
        cfg.notch_show_visualizer = false;
        cfg.notch_hide_fullscreen = false;
        cfg.notch_dodge_maximized = true;
        cfg.notch_hover_expand = false;
        cfg.notch_hover_delay_ms = 280;
        cfg.notch_sneak_peek = false;
        cfg.notch_game_mode_style = 1;
        cfg.notch_show_weather = false;
        cfg.notch_custom_accent_rgb = Some(0xE89B4C);
        cfg.notch_progress_style = 2;
        cfg.notch_live_lyrics = false;
        cfg.notch_hide_win_osd = false;
        cfg.notch_pet_mode = 1;
        cfg.notch_liquid_refraction = false;
        cfg.notch_all_monitors = true;
        cfg.notch_night_light_guard = false;
        cfg.notch_mirror_notifications = false;
        cfg.notch_agent_feed = false;
        cfg.notch_agent_gate_shell = false;
        cfg.notch_agent_gate_mode = 1;
        cfg.pomo_focus_mins = 45;
        cfg.notch_per_app_rules = "vlc.exe:hide;code.exe:slim".to_string();
        cfg.notch_render_watch_dir = "C:\\Renders".to_string();
        cfg.notch_edge_light_width = 10;
        cfg.notch_edge_light_warmth = -45;
        cfg.notch_teleprompter_wpm = 180;
        cfg.notch_teleprompter_hide_share = false;
        cfg.notch_teleprompter_script = "Line 1\nLine 2".to_string();
        assert!(cfg.any_match_wallpaper());

        let ini = serialize_config_ini(&cfg);
        let parsed = parse_config_ini(&ini).expect("parse notch config");
        assert!(parsed.notch_enabled);
        assert_eq!(parsed.notch_shape, NotchShape::FloatingIsland);
        assert_eq!(parsed.notch_theme, NotchTheme::KineticAurora);
        assert_eq!(parsed.notch_idle_mode, NotchIdleMode::ClockAndVitals);
        assert_eq!(parsed.notch_monitor, 1);
        assert_eq!(parsed.notch_scale_pct, 115);
        assert!(parsed.notch_match_wallpaper);
        assert!(!parsed.notch_show_hud_alerts);
        assert!(!parsed.notch_show_visualizer);
        assert!(!parsed.notch_hide_fullscreen);
        assert!(parsed.notch_dodge_maximized);
        assert!(!parsed.notch_hover_expand);
        assert_eq!(parsed.notch_hover_delay_ms, 280);
        assert!(!parsed.notch_sneak_peek);
        assert_eq!(parsed.notch_game_mode_style, 1);
        assert!(!parsed.notch_show_weather);
        assert_eq!(parsed.notch_custom_accent_rgb, Some(0xE89B4C));
        assert_eq!(parsed.notch_progress_style, 2);
        assert!(!parsed.notch_live_lyrics);
        assert!(!parsed.notch_hide_win_osd);
        assert_eq!(parsed.notch_pet_mode, 1);
        assert!(!parsed.notch_liquid_refraction);
        assert!(parsed.notch_all_monitors);
        assert!(!parsed.notch_night_light_guard);
        assert!(!parsed.notch_mirror_notifications);
        assert!(!parsed.notch_agent_feed);
        assert!(!parsed.notch_agent_gate_shell);
        assert_eq!(parsed.notch_agent_gate_mode, 1);
        assert_eq!(parsed.pomo_focus_mins, 45);
        assert_eq!(parsed.notch_per_app_rules, "vlc.exe:hide;code.exe:slim");
        assert_eq!(parsed.notch_render_watch_dir, "C:\\Renders");
        assert_eq!(parsed.notch_edge_light_width, 10);
        assert_eq!(parsed.notch_edge_light_warmth, -45);
        assert_eq!(parsed.notch_teleprompter_wpm, 180);

        // Verify all 8 Free + 7 Plus Notch themes roundtrip & report exact Plus/light surface flags
        assert_eq!(NotchTheme::FREE_ALL.len(), 8);
        assert_eq!(NotchTheme::PLUS_ALL.len(), 7);
        assert_eq!(NotchTheme::ALL.len(), 15);
        assert_eq!(NotchTheme::from_str("carbon_machina_gt"), NotchTheme::CyberneticOledFlux);
        for &th in &NotchTheme::FREE_ALL {
            assert!(!th.is_plus_only());
            assert_eq!(NotchTheme::from_str(th.as_str()), th);
        }
        for &th in &NotchTheme::PLUS_ALL {
            assert!(th.is_plus_only());
            assert_eq!(NotchTheme::from_str(th.as_str()), th);
        }
        assert!(NotchTheme::SakuraKoiPond.is_light_surface());
        assert!(!NotchTheme::SolarisTourbillon.is_light_surface());
        assert!(!NotchTheme::MoltenGoldKintsugi.is_light_surface());
        assert!(!parsed.notch_teleprompter_hide_share);
        assert_eq!(parsed.notch_teleprompter_script, "Line 1\nLine 2");
    }

    #[test]
    fn render_watch_dir_sanitizer_rejects_markdown_and_heals_ini() {
        // Must reject multi-line markdown release notes, prose, URLs, and invalid path chars
        assert_eq!(
            sanitize_render_watch_dir("GPU / RAM), Resting Pixel Pets (Cat, Dog, Bunny), and a one-click Reset Style button.\n### Quick Settings & Fixes"),
            None
        );
        assert_eq!(sanitize_render_watch_dir("https://example.com/renders"), None);
        assert_eq!(sanitize_render_watch_dir("C:\\Renders\\bad*path?"), None);
        assert_eq!(sanitize_render_watch_dir("just some copied words"), None);
        assert_eq!(sanitize_render_watch_dir(""), None);

        // Must accept valid Windows drive and UNC paths (with optional quotes/whitespace)
        assert_eq!(
            sanitize_render_watch_dir("  \"C:\\Users\\Demo\\Videos\\Renders\"  "),
            Some("C:\\Users\\Demo\\Videos\\Renders".to_string())
        );
        assert_eq!(
            sanitize_render_watch_dir("D:/Exports/4K"),
            Some("D:/Exports/4K".to_string())
        );
        assert_eq!(
            sanitize_render_watch_dir(r"\\NAS01\Studio\Renders"),
            Some(r"\\NAS01\Studio\Renders".to_string())
        );

        // Corrupted INI entry heals cleanly to empty (Auto)
        let mut base_ini = serialize_config_ini(&AppConfig::default());
        base_ini.push_str("\nnotch_render_watch_dir=GPU / RAM), Resting Pixel Pets ### Quick Settings\n");
        let healed = parse_config_ini(&base_ini).expect("parse_config_ini");
        assert!(healed.notch_render_watch_dir.is_empty());
    }
}

