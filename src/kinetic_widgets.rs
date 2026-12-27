//! **Living Kinetic Pro** (`AutumnDeck Plus` — `9P7BFXT1J093`)
//!
//! 3-Layer Photorealistic Hybrid Kinetic Widget Engine:
//! - **Layer 1 (Baked Photorealistic Hardware Plates):** Curated high-craft transparent PNG
//!   chassis plates loaded once from `Plus\Widgets\` and cached on the GPU per Direct2D render target
//!   (warm brushed titanium, oiled walnut, knurled brass, cream stoneware, clear polycarbonate with
//!   copper coils, chamfered crystal prism glass, borosilicate O-ring clamps, gunmetal cockpit pods).
//!   Zero bloat in Free builds (`#[cfg(feature = "store-plus")]` only).
//! - **Layer 2 (Live 30–60 FPS Direct2D Physics & Real-Time Telemetry):** Foreshortened 3D split-flap
//!   cards, flickering Nixie cathode filaments, 33⅓ RPM spinning vinyl + articulated tonearm pivoting
//!   from the chrome turret, spinning cassette spools + WASAPI audio-reactive VU needles, pouring
//!   golden hourglass sand, flickering soy candle flame + dynamic alcove glow, sloshing borosilicate
//!   fluid waves + bubbles, spring-damped cockpit needles, clickable 3D ceramic rocker switches +
//!   sliding knurled metallic fader knobs, swirling plasma energy core, and orbiting celestial beads.
//! - **Layer 3 (Specular Glass Glaze):** Translucent cylindrical glass highlights and etched scale
//!   markings composited *over* live fluid/filaments so everything lives physically inside the glass.

use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::OnceLock;
use std::time::Instant;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Geometry, ID2D1LinearGradientBrush, ID2D1RadialGradientBrush,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LAYER_PARAMETERS,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
};
#[cfg(feature = "store-plus")]
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_OPACITY_MASK_CONTENT_GRAPHICS,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{AppConfig, ClockElemId, ClockElemTransform};
use crate::desktop_widgets::{
    begin_elem_xf_slot, end_elem_xf_slot, make_resolved_tf_single_line, AppTileDrawItem,
    ClockElemBox, ElemXfGuard, WidgetHitZone,
};
use crate::dot_matrix_widgets::{day_of_year_info, query_system_power};
use crate::horology_pbr::{lunar_phase_0_to_1, rgb_u32};
use crate::system_media::{CcSnapshot, MediaSnapshot};
use crate::taskbar_styler::VizSnapshot;
use crate::theme::u32_to_rgb;
use crate::widgets_extra::{
    audio_switcher_layout, days_in_month_pub, first_weekday_of_month_pub, pomodoro_button_layout,
    quote_for_category, resolve_world_clock_slots, search_engine_name, ExtRuntimeState,
    ExtWidgetId,
};

// ============================================================================
// 1. PUBLIC ENUMS & METADATA
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum KineticClockVariant {
    SplitFlap,
    LiquidOrb,
    NixieGlow,
}

impl KineticClockVariant {
    pub const fn label(self) -> &'static str {
        match self {
            Self::SplitFlap => "Titanium Flip Clock",
            Self::LiquidOrb => "Planetarium Orrery Dial",
            Self::NixieGlow => "Amber Nixie Chrono",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::SplitFlap => "Brushed titanium 3D split-flap & cream date tape",
            Self::LiquidOrb => "Obsidian & brass planetarium orrery with 60fps hands",
            Self::NixieGlow => "6-tube blown-glass Nixie chronograph with live seconds",
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::SplitFlap => "PLUS • 3D FLIP",
            Self::LiquidOrb => "PLUS • ORRERY",
            Self::NixieGlow => "PLUS • NIXIE",
        }
    }

    #[allow(dead_code)]
    pub const fn logical_size(self) -> (f32, f32) {
        self.logical_size_for_seconds(true)
    }

    pub const fn logical_size_for_seconds(self, show_seconds: bool) -> (f32, f32) {
        match self {
            Self::SplitFlap => (324.0, 192.0),
            Self::LiquidOrb => (214.0, 214.0),
            // Exact native aspect ratios: 6-tube `1434x548` (2.617) & 4-tube `988x548` (1.803)
            Self::NixieGlow => {
                if show_seconds {
                    (424.0, 162.0)
                } else {
                    (292.0, 162.0)
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum KineticMusicVariant {
    VinylTurntable,
    CassetteDeck,
    AuroraWave,
}

impl KineticMusicVariant {
    pub const fn label(self) -> &'static str {
        match self {
            Self::VinylTurntable => "Walnut Vinyl Turntable",
            Self::CassetteDeck => "Clear-Shell Cassette Deck",
            Self::AuroraWave => "Prism Aurora Music Pill",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::VinylTurntable => "Oiled walnut deck, 33 RPM vinyl & chrome tonearm",
            Self::CassetteDeck => "Clear polycarbonate shell, spinning spools & VU meters",
            Self::AuroraWave => "Sculpted crystal prism capsule with flowing aurora silk",
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::VinylTurntable => "PLUS • VINYL",
            Self::CassetteDeck => "PLUS • TAPE",
            Self::AuroraWave => "PLUS • PRISM",
        }
    }

    pub const fn logical_size(self) -> (f32, f32) {
        match self {
            Self::VinylTurntable => (312.0, 232.0),
            Self::CassetteDeck => (334.0, 232.0),
            Self::AuroraWave => (378.0, 166.0),
        }
    }

    /// Exact per-button `(cx, cy, r)` layout for `[Prev, Play/Pause, Next]` aligned to sculpted hardware controls.
    pub const fn button_layout_3(self) -> [(f32, f32, f32); 3] {
        match self {
            // Twin brushed-aluminum Prev/Next micro-rocker inset cleanly on the cream strip ABOVE Play,
            // and Play dead-centered on the real brushed-aluminum push-button (0.861, 0.638).
            Self::VinylTurntable => [(259.0, 127.0, 8.8), (269.0, 148.5, 13.0), (279.0, 127.0, 8.8)],
            // Compact transport bridge centered cleanly between tape spools & warm VU meters
            Self::CassetteDeck => [(130.0, 156.0, 11.5), (167.0, 156.0, 14.5), (204.0, 156.0, 11.5)],
            // Floating frosted glass transport buttons inside the sculpted prism capsule
            Self::AuroraWave => [(188.0, 110.0, 14.5), (232.0, 110.0, 19.5), (276.0, 110.0, 14.5)],
        }
    }

    /// Legacy horizontal layout `(prev_cx, play_cx, next_cx, cy, r_side, r_play)`.
    #[allow(dead_code)]
    pub const fn button_layout(self) -> (f32, f32, f32, f32, f32, f32) {
        let [p, c, n] = self.button_layout_3();
        (p.0, c.0, n.0, c.1, p.2, c.2)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum KineticVitalsVariant {
    LiquidTank,
    Tachometer,
    Oscilloscope,
}

impl KineticVitalsVariant {
    pub const fn from_style(st: u8) -> Option<Self> {
        match st {
            36 => Some(Self::LiquidTank),
            37 => Some(Self::Tachometer),
            38 => Some(Self::Oscilloscope),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::LiquidTank => "Borosilicate Lab Tanks",
            Self::Tachometer => "Chronometer Cockpit Pod",
            Self::Oscilloscope => "Cutaway Plasma Core",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::LiquidTank => "Aluminum O-ring vials with sloshing CPU & RAM fluid",
            Self::Tachometer => "Recessed gunmetal cockpit dials & live GPU trace",
            Self::Oscilloscope => "Cutaway dark titanium quartz scope & fluid columns",
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::LiquidTank => "PLUS • VIALS",
            Self::Tachometer => "PLUS • POD",
            Self::Oscilloscope => "PLUS • CORE",
        }
    }

    pub const fn logical_size(self, _show_buttons: bool) -> (f32, f32) {
        (332.0, 196.0)
    }

    pub const fn accent_rgb(self) -> u32 {
        match self {
            Self::LiquidTank => 0x38BDF8,
            Self::Tachometer => 0xF97316,
            Self::Oscilloscope => 0x22C55E,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum KineticCcVariant {
    BentoCockpit,
    FluidGlass,
}

impl KineticCcVariant {
    pub const fn from_style(st: u8) -> Option<Self> {
        match st {
            35 => Some(Self::BentoCockpit),
            36 => Some(Self::FluidGlass),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::BentoCockpit => "Tactile Ceramic Console",
            Self::FluidGlass => "Prism Glass Console",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::BentoCockpit => "Cream stoneware LED rocker switches & metal faders",
            Self::FluidGlass => "Sculpted crystal prism deck with fluid aurora bars",
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::BentoCockpit => "PLUS • CERAMIC",
            Self::FluidGlass => "PLUS • PRISM",
        }
    }

    pub const fn accent_rgb(self) -> u32 {
        match self {
            Self::BentoCockpit => 0xE06238,
            Self::FluidGlass => 0x38BDF8,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum KineticAppsVariant {
    HoloDock,
    AuroraShelf,
}

impl KineticAppsVariant {
    pub const fn from_style(st: u8) -> Option<Self> {
        match st {
            35 => Some(Self::HoloDock),
            36 => Some(Self::AuroraShelf),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::HoloDock => "Stoneware Kinetic Tiles",
            Self::AuroraShelf => "Prism Aurora Glass Shelf",
        }
    }

    pub const fn accent_rgb(self) -> u32 {
        match self {
            Self::HoloDock => 0xE06238,
            Self::AuroraShelf => 0xA855F7,
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::HoloDock => "Warm stoneware levitation tiles with active glow",
            Self::AuroraShelf => "Crystal prism glass shelf with flowing aurora silk",
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::HoloDock => "PLUS • STONE",
            Self::AuroraShelf => "PLUS • PRISM",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum KineticExtVariant {
    LivingWorld,
    LiquidTank,
    Oscilloscope,
}

impl KineticExtVariant {
    pub const fn label(self) -> &'static str {
        match self {
            Self::LivingWorld => "Studio Hardware",
            Self::LiquidTank => "Warm Stoneware",
            Self::Oscilloscope => "Dark Cockpit",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::LivingWorld => "Rain window, brass hourglass, plasma core & aquarium",
            Self::LiquidTank => "Golden alpine glass, flickering candle, stoneware & flip tiles",
            Self::Oscilloscope => "Machined gunmetal dials, phosphor scopes & blown-glass Nixie",
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::LivingWorld => "PLUS • STUDIO",
            Self::LiquidTank => "PLUS • CERAMIC",
            Self::Oscilloscope => "PLUS • COCKPIT",
        }
    }

    pub fn logical_size(self, id: ExtWidgetId, compact: bool) -> (f32, f32) {
        let (w, h): (f32, f32) = match id {
            ExtWidgetId::Weather => (324.0, 178.0),
            ExtWidgetId::WorldClock => (340.0, 150.0),
            ExtWidgetId::Calendar => (284.0, 214.0),
            ExtWidgetId::Pomodoro => (326.0, 180.0),
            ExtWidgetId::Network => (324.0, 192.0),
            ExtWidgetId::Gpu => (324.0, 192.0),
            ExtWidgetId::Drives => (324.0, 192.0),
            ExtWidgetId::PowerDevices => (328.0, 188.0),
            ExtWidgetId::YearMatrix => (324.0, 200.0),
            ExtWidgetId::LunarDial => (216.0, 216.0),
            ExtWidgetId::Notes => (286.0, 196.0),
            ExtWidgetId::SearchBar => (366.0, 92.0),
            ExtWidgetId::Greeting => (324.0, 200.0),
            ExtWidgetId::AudioSwitcher => (348.0, 152.0),
            ExtWidgetId::Clipboard => (286.0, 196.0),
            ExtWidgetId::Processes => (324.0, 192.0),
            ExtWidgetId::RecycleBin => (286.0, 176.0),
        };
        if compact {
            (w * 0.90, (h * 0.86).max(52.0))
        } else {
            (w, h)
        }
    }
}

// ============================================================================
// 2. LIVE ANIMATION CLOCK & DETERMINISTIC TEST OVERRIDE
// ============================================================================

#[cfg(test)]
static TEST_TIME_OVERRIDE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);

#[cfg(test)]
#[allow(dead_code)]
pub fn set_kinetic_test_time_override(secs: Option<f32>) {
    let bits = secs.map(|v| v.to_bits()).unwrap_or(u32::MAX);
    TEST_TIME_OVERRIDE.store(bits, std::sync::atomic::Ordering::Relaxed);
}

#[inline]
pub fn kinetic_time_secs(live: bool, _fx_viz: Option<&VizSnapshot>) -> f32 {
    #[cfg(test)]
    {
        let bits = TEST_TIME_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed);
        if bits != u32::MAX {
            return f32::from_bits(bits);
        }
    }
    if !live {
        return 1.35;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

// ============================================================================
// 2B. TACTILE MECHANICAL BUTTON-PRESS STATE & ASTRONOMICAL PHASE NAMING
// ============================================================================

thread_local! {
    static KINETIC_PRESSED_ZONE: std::cell::Cell<WidgetHitZone> = const { std::cell::Cell::new(WidgetHitZone::None) };
    static KINETIC_CC_SWITCH_ANIM: std::cell::RefCell<[Option<(bool, Instant)>; 11]> = const { std::cell::RefCell::new([None; 11]) };
}

/// Sets the currently depressed desktop widget hit-zone for tactile mechanical push-button rendering.
pub fn set_kinetic_pressed_zone(zone: WidgetHitZone) {
    KINETIC_PRESSED_ZONE.with(|c| c.set(zone));
}

/// Returns the currently depressed desktop widget hit-zone.
pub fn kinetic_pressed_zone() -> WidgetHitZone {
    KINETIC_PRESSED_ZONE.with(|c| c.get())
}

#[inline]
fn is_zone_pressed(zone: WidgetHitZone) -> bool {
    KINETIC_PRESSED_ZONE.with(|c| c.get() == zone)
}

/// Triggers an instant optimistic mechanical switch snap animation on a Control Center tile.
pub fn trigger_kinetic_cc_switch_anim(idx: usize, new_on: bool) {
    if idx < 11 {
        KINETIC_CC_SWITCH_ANIM.with(|c| {
            if let Ok(mut arr) = c.try_borrow_mut() {
                arr[idx] = Some((new_on, Instant::now()));
            }
        });
    }
}

/// Returns `(optimistic_on, anim_progress_0_to_1)` if tile `idx` was toggled recently.
/// Spring motion completes over 240ms; optimistic state holds up to 1800ms while Windows confirms.
pub fn kinetic_cc_switch_anim_state(idx: usize) -> Option<(bool, f32)> {
    if idx >= 11 {
        return None;
    }
    KINETIC_CC_SWITCH_ANIM.with(|c| {
        let mut arr = c.try_borrow_mut().ok()?;
        let (target_on, at) = arr[idx]?;
        let ms = at.elapsed().as_secs_f32() * 1000.0;
        if ms > 1800.0 {
            arr[idx] = None;
            return None;
        }
        Some((target_on, (ms / 240.0).clamp(0.0, 1.0)))
    })
}

/// True while any Control Center mechanical switch throw animation (< 260ms) is still settling.
pub fn has_active_kinetic_cc_anim() -> bool {
    KINETIC_CC_SWITCH_ANIM.with(|c| {
        let Ok(arr) = c.try_borrow() else { return false };
        arr.iter().any(|slot| {
            slot.map(|(_, at)| at.elapsed().as_millis() < 260).unwrap_or(false)
        })
    })
}

/// Compact bitmask of currently active optimistic CC switch overrides for offscreen bitmap cache keys.
pub fn kinetic_cc_optimistic_mask() -> u32 {
    KINETIC_CC_SWITCH_ANIM.with(|c| {
        let Ok(arr) = c.try_borrow() else { return 0 };
        let mut mask = 0u32;
        for (i, slot) in arr.iter().enumerate() {
            if let Some((on, at)) = *slot {
                if at.elapsed().as_millis() <= 1800 {
                    mask |= (1u32 << (i * 2)) | (u32::from(on) << (i * 2 + 1));
                }
            }
        }
        mask
    })
}

/// Maps normalized synodic lunar phase `[0.0 .. 1.0)` to its canonical astronomical phase name.
pub fn lunar_phase_name(phase: f32) -> &'static str {
    let p = phase.rem_euclid(1.0);
    if p < 0.045 || p >= 0.955 {
        "New Moon"
    } else if p < 0.215 {
        "Waxing Crescent"
    } else if p < 0.285 {
        "First Quarter"
    } else if p < 0.455 {
        "Waxing Gibbous"
    } else if p < 0.545 {
        "Full Moon"
    } else if p < 0.715 {
        "Waning Gibbous"
    } else if p < 0.785 {
        "Last Quarter"
    } else {
        "Waning Crescent"
    }
}

// ============================================================================
// 3. PHOTOREALISTIC NANO BANANA HARDWARE PLATE LOADER & GPU BITMAP CACHE
//    Loads once from `Plus\Widgets\*.png` (Store Plus only; zero bytes in Free!)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[allow(dead_code)]
enum KineticPlate {
    ClockFlipChassis,
    ClockNixieChassis,
    ClockAmberNixieBase6,
    ClockAmberNixieBase4,
    ClockAmberNixieDigits10,
    MusicVinylChassis,
    MusicCassetteChassis,
    MusicAuroraShell,
    WeatherRainPortal,
    WeatherSunnyPill,
    WeatherBrassBarometer,
    WorldClockGmtConsole,
    FocusHourglassStoneware,
    FocusCandleStoneware,
    VitalsLabTanks,
    VitalsCockpitCluster,
    CcCeramicConsole,
    CcSwitchOn,
    CcSwitchOff,
    CcSliderKnob,
    PowerPlasmaCore,
    AmbientAquariumWorld,
    LunarPlanetariumOrrery,
    LunarIvoryAstrolabe,
    LunarObsidianEclipse,
    YearPerpetualBoard,
    YearCeramicPegboard,
    YearTitaniumLedMatrix,
    NotesCeramicDesk,
}

#[cfg(feature = "store-plus")]
impl KineticPlate {
    const fn filename(self) -> &'static str {
        match self {
            Self::ClockFlipChassis => "clock_flip_chassis.png",
            Self::ClockNixieChassis => "clock_nixie_chassis.png",
            Self::ClockAmberNixieBase6 => "clock_amber_nixie_base6.png",
            Self::ClockAmberNixieBase4 => "clock_amber_nixie_base4.png",
            Self::ClockAmberNixieDigits10 => "clock_amber_nixie_digits10.png",
            Self::MusicVinylChassis => "music_vinyl_chassis.png",
            Self::MusicCassetteChassis => "music_cassette_chassis.png",
            Self::MusicAuroraShell => "music_aurora_shell.png",
            Self::WeatherRainPortal => "weather_rain_portal.png",
            Self::WeatherSunnyPill => "weather_sunny_pill.png",
            Self::WeatherBrassBarometer => "weather_brass_barometer.png",
            Self::WorldClockGmtConsole => "world_clock_gmt_console.png",
            Self::FocusHourglassStoneware => "focus_hourglass_stoneware.png",
            Self::FocusCandleStoneware => "focus_candle_stoneware.png",
            Self::VitalsLabTanks => "vitals_lab_tanks.png",
            Self::VitalsCockpitCluster => "vitals_cockpit_cluster.png",
            Self::CcCeramicConsole => "cc_ceramic_console.png",
            Self::CcSwitchOn => "cc_switch_on.png",
            Self::CcSwitchOff => "cc_switch_off.png",
            Self::CcSliderKnob => "cc_slider_knob.png",
            Self::PowerPlasmaCore => "power_plasma_core.png",
            Self::AmbientAquariumWorld => "ambient_aquarium_world.png",
            Self::LunarPlanetariumOrrery => "lunar_planetarium_orrery.png",
            Self::LunarIvoryAstrolabe => "lunar_ivory_astrolabe.png",
            Self::LunarObsidianEclipse => "lunar_obsidian_eclipse.png",
            Self::YearPerpetualBoard => "year_perpetual_board.png",
            Self::YearCeramicPegboard => "year_ceramic_pegboard.png",
            Self::YearTitaniumLedMatrix => "year_titanium_led_matrix.png",
            Self::NotesCeramicDesk => "notes_ceramic_desk.png",
        }
    }
}

#[cfg(feature = "store-plus")]
struct DecodedPlate {
    width: u32,
    height: u32,
    pbgra: Vec<u8>,
}

#[cfg(feature = "store-plus")]
unsafe fn decode_plate_pbgra(plate: KineticPlate) -> Option<std::sync::Arc<DecodedPlate>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

    static CACHE: OnceLock<Mutex<HashMap<KineticPlate, Option<Arc<DecodedPlate>>>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&plate) {
            return hit.clone();
        }
    }

    let decoded = (|| -> Option<Arc<DecodedPlate>> {
        let dir = crate::store_addon::resolve_plus_pack_dir("Widgets")?;
        let path = dir.join(plate.filename());
        if !path.is_file() {
            return None;
        }
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wide: Vec<u16> = path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let decoder = wic
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let converter = wic.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let mut width = 0u32;
        let mut height = 0u32;
        converter.GetSize(&mut width, &mut height).ok()?;
        if width == 0 || height == 0 {
            return None;
        }
        let stride = width.checked_mul(4)?;
        let len = (stride as usize).checked_mul(height as usize)?;
        let mut pbgra = vec![0u8; len];
        converter.CopyPixels(std::ptr::null(), stride, &mut pbgra).ok()?;
        Some(Arc::new(DecodedPlate {
            width,
            height,
            pbgra,
        }))
    })();

    if let Ok(mut guard) = cache.lock() {
        guard.insert(plate, decoded.clone());
    }
    decoded
}

#[cfg(feature = "store-plus")]
thread_local! {
    static KINETIC_RT_CACHE: std::cell::RefCell<std::collections::HashMap<(usize, KineticPlate), ID2D1Bitmap>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Evicts all GPU hardware plate bitmaps cached for `rt` before releasing that render target
/// (prevents stale `ID2D1Bitmap` domain errors or lingering D3D11 device references).
#[cfg(feature = "store-plus")]
pub fn evict_kinetic_rt(rt: &ID2D1RenderTarget) {
    use windows::core::Interface;
    let rt_key = rt.as_raw() as usize;
    KINETIC_RT_CACHE.with(|c| {
        if let Ok(mut map) = c.try_borrow_mut() {
            map.retain(|(k, _), _| *k != rt_key);
        }
    });
}

#[cfg(not(feature = "store-plus"))]
pub fn evict_kinetic_rt(_rt: &ID2D1RenderTarget) {}

thread_local! {
    static KINETIC_WP_TINT: Cell<Option<crate::theme::ThemePalette>> = const { Cell::new(None) };
}

struct KineticWpTintGuard {
    prev: Option<crate::theme::ThemePalette>,
}

impl Drop for KineticWpTintGuard {
    fn drop(&mut self) {
        KINETIC_WP_TINT.with(|c| c.set(self.prev));
    }
}

fn bind_kinetic_wp_tint(match_wp: bool, cfg: &AppConfig) -> KineticWpTintGuard {
    let next = if match_wp {
        Some(crate::theme::resolve_palette_for(cfg, true))
    } else {
        None
    };
    let prev = KINETIC_WP_TINT.with(|c| c.replace(next));
    KineticWpTintGuard { prev }
}

#[inline]
fn active_kinetic_wp_tint() -> Option<crate::theme::ThemePalette> {
    KINETIC_WP_TINT.with(|c| c.get())
}

#[inline]
fn blend_d2d_with_rgb(base: D2D1_COLOR_F, target: (u8, u8, u8), t: f32) -> D2D1_COLOR_F {
    let tf = t.clamp(0.0, 1.0);
    D2D1_COLOR_F {
        r: base.r + ((target.0 as f32 / 255.0) - base.r) * tf,
        g: base.g + ((target.1 as f32 / 255.0) - base.g) * tf,
        b: base.b + ((target.2 as f32 / 255.0) - base.b) * tf,
        a: base.a,
    }
}

#[cfg(feature = "store-plus")]
unsafe fn composite_plate_wp_tint(
    rt: &ID2D1RenderTarget,
    bmp: &ID2D1Bitmap,
    plate: KineticPlate,
    dst: D2D_RECT_F,
    opacity: f32,
) {
    if plate == KineticPlate::CcSliderKnob {
        return;
    }
    let Some(wp) = active_kinetic_wp_tint() else {
        return;
    };
    let op = opacity.clamp(0.0, 1.0);
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: crate::theme::rgb_to_d2d(wp.accent, 0.28 * op),
        },
        D2D1_GRADIENT_STOP {
            position: 0.52,
            color: crate::theme::rgb_to_d2d(wp.glass_top, 0.20 * op),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: crate::theme::rgb_to_d2d(wp.accent_light, 0.24 * op),
        },
    ];
    let Ok(sc) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else {
        return;
    };
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: Vector2 { X: dst.left, Y: dst.top },
        endPoint: Vector2 { X: dst.right, Y: dst.bottom },
    };
    let Ok(grad) = rt.CreateLinearGradientBrush(&props, None, &sc) else {
        return;
    };
    let prev_aa = rt.GetAntialiasMode();
    rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
    rt.FillOpacityMask(bmp, &grad, D2D1_OPACITY_MASK_CONTENT_GRAPHICS, Some(&dst), None);
    rt.SetAntialiasMode(prev_aa);
}

#[cfg(feature = "store-plus")]
unsafe fn get_or_create_plate_bitmap(
    rt: &ID2D1RenderTarget,
    plate: KineticPlate,
) -> Option<ID2D1Bitmap> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_SIZE_U,
    };
    use windows::Win32::Graphics::Direct2D::D2D1_BITMAP_PROPERTIES;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

    let rt_key = rt.as_raw() as usize;
    if let Some(b) = KINETIC_RT_CACHE
        .with(|c| c.try_borrow().ok().and_then(|m| m.get(&(rt_key, plate)).cloned()))
    {
        return Some(b);
    }
    let dec = decode_plate_pbgra(plate)?;
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    let b = rt
        .CreateBitmap(
            D2D_SIZE_U {
                width: dec.width,
                height: dec.height,
            },
            Some(dec.pbgra.as_ptr().cast()),
            dec.width * 4,
            &props,
        )
        .ok()?;
    KINETIC_RT_CACHE.with(|c| {
        if let Ok(mut map) = c.try_borrow_mut() {
            if map.len() >= 128 {
                map.retain(|(k, _), _| *k == rt_key);
                if map.len() >= 128 {
                    map.clear();
                }
            }
            map.insert((rt_key, plate), b.clone());
        }
    });
    Some(b)
}

/// Blits a photorealistic cached Nano Banana hardware PNG plate onto `rt` in ~0.05ms.
/// Returns `true` if the plate was drawn, or `false` (Free build / missing asset) for graceful fallback.
#[cfg(feature = "store-plus")]
unsafe fn draw_plate(
    rt: &ID2D1RenderTarget,
    plate: KineticPlate,
    dst: D2D_RECT_F,
    opacity: f32,
) -> bool {
    let Some(bmp) = get_or_create_plate_bitmap(rt, plate) else {
        return false;
    };
    rt.DrawBitmap(
        &bmp,
        Some(&dst),
        opacity.clamp(0.0, 1.0),
        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        None,
    );
    composite_plate_wp_tint(rt, &bmp, plate, dst, opacity);
    true
}

/// Blits a sprite sub-rectangle (in native image pixels) from a cached hardware PNG sheet.
#[cfg(feature = "store-plus")]
unsafe fn draw_plate_subrect(
    rt: &ID2D1RenderTarget,
    plate: KineticPlate,
    dst: D2D_RECT_F,
    src: D2D_RECT_F,
    opacity: f32,
) -> bool {
    let Some(bmp) = get_or_create_plate_bitmap(rt, plate) else {
        return false;
    };
    rt.DrawBitmap(
        &bmp,
        Some(&dst),
        opacity.clamp(0.0, 1.0),
        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        Some(&src),
    );
    true
}

#[cfg(not(feature = "store-plus"))]
unsafe fn draw_plate(
    _rt: &ID2D1RenderTarget,
    _plate: KineticPlate,
    _dst: D2D_RECT_F,
    _opacity: f32,
) -> bool {
    false
}

#[cfg(not(feature = "store-plus"))]
unsafe fn draw_plate_subrect(
    _rt: &ID2D1RenderTarget,
    _plate: KineticPlate,
    _dst: D2D_RECT_F,
    _src: D2D_RECT_F,
    _opacity: f32,
) -> bool {
    false
}

/// Computes an exact normalized sub-rect inside `(x, y, w, h)` using `[0..1]` plate coordinates.
#[inline]
fn sub_rect(x: f32, y: f32, w: f32, h: f32, u0: f32, v0: f32, u1: f32, v1: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x + w * u0,
        top: y + h * v0,
        right: x + w * u1,
        bottom: y + h * v1,
    }
}

// ============================================================================
// 4. DIRECT2D GRAPHICS HELPERS (ZERO COM LEAKS)
// ============================================================================

#[inline]
fn rgba_u32(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let (r, g, b) = u32_to_rgb(rgb);
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

#[inline]
unsafe fn solid(rt: &ID2D1RenderTarget, col: D2D1_COLOR_F) -> Option<ID2D1SolidColorBrush> {
    rt.CreateSolidColorBrush(&col, None).ok()
}

#[inline]
unsafe fn grad_v(
    rt: &ID2D1RenderTarget,
    y0: f32,
    y1: f32,
    c0: D2D1_COLOR_F,
    c1: D2D1_COLOR_F,
) -> Option<ID2D1LinearGradientBrush> {
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: c0 },
        D2D1_GRADIENT_STOP { position: 1.0, color: c1 },
    ];
    let col = rt
        .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    rt.CreateLinearGradientBrush(
        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { X: 0.0, Y: y0 },
            endPoint: Vector2 { X: 0.0, Y: y1 },
        },
        None,
        &col,
    )
    .ok()
}

#[inline]
unsafe fn grad_lin(
    rt: &ID2D1RenderTarget,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    c0: D2D1_COLOR_F,
    c1: D2D1_COLOR_F,
) -> Option<ID2D1LinearGradientBrush> {
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: c0 },
        D2D1_GRADIENT_STOP { position: 1.0, color: c1 },
    ];
    let col = rt
        .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    rt.CreateLinearGradientBrush(
        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { X: x0, Y: y0 },
            endPoint: Vector2 { X: x1, Y: y1 },
        },
        None,
        &col,
    )
    .ok()
}

#[inline]
unsafe fn grad_rad(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    c0: D2D1_COLOR_F,
    c1: D2D1_COLOR_F,
) -> Option<ID2D1RadialGradientBrush> {
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: c0 },
        D2D1_GRADIENT_STOP { position: 1.0, color: c1 },
    ];
    let col = rt
        .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        .ok()?;
    rt.CreateRadialGradientBrush(
        &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: Vector2 { X: cx, Y: cy },
            gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
            radiusX: rx.max(1.0),
            radiusY: ry.max(1.0),
        },
        None,
        &col,
    )
    .ok()
}

#[inline]
unsafe fn round_stroke(rt: &ID2D1RenderTarget) -> Option<ID2D1StrokeStyle> {
    let f = rt.GetFactory().ok()?;
    let props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        dashCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        ..Default::default()
    };
    f.CreateStrokeStyle(&props, None).ok()
}

#[inline]
unsafe fn make_tf_1line(
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    family: &str,
    size_px: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    make_resolved_tf_single_line(
        dw,
        custom_fonts,
        family,
        &[],
        size_px.max(6.0),
        weight,
        align,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    )
}

#[inline]
unsafe fn draw_txt(
    rt: &ID2D1RenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    br: &ID2D1SolidColorBrush,
) {
    let tr_text = crate::i18n::tr(text);
    let w: Vec<u16> = tr_text.encode_utf16().collect();
    rt.DrawText(
        &w,
        tf,
        &rect,
        br,
        D2D1_DRAW_TEXT_OPTIONS_CLIP,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

#[inline]
fn elem_col(tr: ClockElemTransform, fallback: D2D1_COLOR_F) -> D2D1_COLOR_F {
    tr.color_rgb
        .map(|rgb| rgb_u32(rgb, fallback.a))
        .unwrap_or(fallback)
}

#[inline]
fn elem_fs(tr: ClockElemTransform) -> f32 {
    (tr.scale_pct as f32 / 100.0).clamp(0.55, 2.2)
}

#[inline]
fn pick_font<'a>(custom: &'a str, fallback: &'a str) -> &'a str {
    let t = custom.trim();
    if t.is_empty() { fallback } else { t }
}

#[inline]
fn ext_font_family<'a>(wcfg: &'a crate::widgets_extra::ExtWidgetConfig, fallback: &'a str) -> &'a str {
    let custom = wcfg.custom_font.trim();
    if !custom.is_empty() {
        return custom;
    }
    use crate::widgets_extra::ExtFontStyle;
    match wcfg.font_style {
        ExtFontStyle::DefaultSans => fallback,
        ExtFontStyle::EditorialSerif => "Georgia",
        ExtFontStyle::CondensedBold => "Bahnschrift",
        ExtFontStyle::CyberMono => "Consolas",
        ExtFontStyle::CalligraphyScript => "Segoe Script",
        ExtFontStyle::GeometricBold => "Trebuchet MS",
    }
}

#[inline]
fn resolve_kinetic_accent(
    match_wp: bool,
    use_custom: bool,
    custom_rgb: u32,
    fallback_rgb: u32,
    cfg: &AppConfig,
) -> D2D1_COLOR_F {
    if match_wp {
        let wp_acc = active_kinetic_wp_tint()
            .unwrap_or_else(|| crate::theme::resolve_palette_for(cfg, true))
            .accent;
        crate::theme::rgb_to_d2d(wp_acc, 1.0)
    } else if use_custom {
        rgba_u32(custom_rgb, 1.0)
    } else {
        rgba_u32(fallback_rgb, 1.0)
    }
}

#[inline]
fn resolve_kinetic_text(
    match_wp: bool,
    use_custom: bool,
    custom_rgb: u32,
    fallback: D2D1_COLOR_F,
) -> D2D1_COLOR_F {
    if match_wp {
        if let Some(wp) = active_kinetic_wp_tint() {
            let fb_luma = 0.299 * fallback.r + 0.587 * fallback.g + 0.114 * fallback.b;
            return if fb_luma < 0.45 {
                blend_d2d_with_rgb(fallback, wp.accent_deep, 0.32)
            } else {
                blend_d2d_with_rgb(fallback, wp.accent_light, 0.24)
            };
        }
        return fallback;
    }
    if use_custom {
        let c = rgba_u32(custom_rgb, fallback.a);
        let fb_luma = 0.299 * fallback.r + 0.587 * fallback.g + 0.114 * fallback.b;
        let c_luma = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
        // Contrast guard: never allow invisible white-on-cream or black-on-obsidian!
        if fb_luma < 0.42 && c_luma > 0.72 {
            // Light hardware surface expects dark ink — darken bright user tint while keeping hue
            D2D1_COLOR_F {
                r: (c.r * 0.28).clamp(0.08, 0.34),
                g: (c.g * 0.28).clamp(0.08, 0.34),
                b: (c.b * 0.28).clamp(0.08, 0.34),
                a: fallback.a,
            }
        } else if fb_luma > 0.62 && c_luma < 0.22 {
            // Dark hardware surface expects luminous ink — lift near-black tint
            D2D1_COLOR_F {
                r: (0.65 + c.r * 0.35).min(0.98),
                g: (0.65 + c.g * 0.35).min(0.98),
                b: (0.65 + c.b * 0.35).min(0.98),
                a: fallback.a,
            }
        } else {
            c
        }
    } else {
        fallback
    }
}

unsafe fn begin_xf(
    rt: &ID2D1RenderTarget,
    slot: usize,
    tr: ClockElemTransform,
    rc: D2D_RECT_F,
    s: f32,
    boxes: &mut Option<&mut [ClockElemBox]>,
) -> ElemXfGuard {
    begin_elem_xf_slot(rt, slot, tr, (rc.left, rc.top, rc.right, rc.bottom), s, boxes)
}

unsafe fn with_rounded_clip<F: FnOnce(&ID2D1RenderTarget)>(
    rt: &ID2D1RenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    draw: F,
) {
    if let Ok(factory) = rt.GetFactory() {
        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };
        if let Ok(geo) = factory.CreateRoundedRectangleGeometry(&rr) {
            if let Ok(layer) = rt.CreateLayer(None) {
                let geom: ID2D1Geometry = geo.into();
                let params = D2D1_LAYER_PARAMETERS {
                    contentBounds: rect,
                    geometricMask: std::mem::ManuallyDrop::new(Some(geom)),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: Default::default(),
                };
                rt.PushLayer(&params, &layer);
                draw(rt);
                rt.PopLayer();
                drop(std::mem::ManuallyDrop::into_inner(params.geometricMask));
                drop(std::mem::ManuallyDrop::into_inner(params.opacityBrush));
                return;
            }
        }
    }
    rt.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    draw(rt);
    rt.PopAxisAlignedClip();
}

unsafe fn with_circle_clip<F: FnOnce(&ID2D1RenderTarget)>(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    draw: F,
) {
    let rect = D2D_RECT_F {
        left: cx - r,
        top: cy - r,
        right: cx + r,
        bottom: cy + r,
    };
    if let Ok(factory) = rt.GetFactory() {
        let ell = D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: r,
            radiusY: r,
        };
        if let Ok(geo) = factory.CreateEllipseGeometry(&ell) {
            if let Ok(layer) = rt.CreateLayer(None) {
                let geom: ID2D1Geometry = geo.into();
                let params = D2D1_LAYER_PARAMETERS {
                    contentBounds: rect,
                    geometricMask: std::mem::ManuallyDrop::new(Some(geom)),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: Default::default(),
                };
                rt.PushLayer(&params, &layer);
                draw(rt);
                rt.PopLayer();
                drop(std::mem::ManuallyDrop::into_inner(params.geometricMask));
                drop(std::mem::ManuallyDrop::into_inner(params.opacityBrush));
                return;
            }
        }
    }
    rt.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    draw(rt);
    rt.PopAxisAlignedClip();
}

/// Fallback dark glass chassis used only if an external Plus plate PNG is unavailable.
unsafe fn draw_fallback_chassis(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    rad: f32,
    c0: D2D1_COLOR_F,
    c1: D2D1_COLOR_F,
    rim_col: D2D1_COLOR_F,
    s: f32,
) {
    let (c0, c1, rim_col) = if let Some(wp) = active_kinetic_wp_tint() {
        let luma = 0.299 * c0.r + 0.587 * c0.g + 0.114 * c0.b;
        if luma > 0.52 {
            (
                blend_d2d_with_rgb(c0, wp.accent_light, 0.26),
                blend_d2d_with_rgb(c1, wp.accent_light, 0.30),
                blend_d2d_with_rgb(rim_col, wp.accent, 0.48),
            )
        } else {
            (
                blend_d2d_with_rgb(c0, wp.glass_top, 0.42),
                blend_d2d_with_rgb(c1, wp.accent_deep, 0.40),
                blend_d2d_with_rgb(rim_col, wp.accent_light, 0.55),
            )
        }
    } else {
        (c0, c1, rim_col)
    };
    let rr = D2D1_ROUNDED_RECT { rect: rc, radiusX: rad, radiusY: rad };
    if let Some(gb) = grad_v(rt, rc.top, rc.bottom, c0, c1) {
        rt.FillRoundedRectangle(&rr, &gb);
    }
    if let Some(br_rim) = solid(rt, rim_col) {
        rt.DrawRoundedRectangle(&rr, &br_rim, 1.15 * s, None);
    }
}

/// Draws live sloshing liquid waves + luminous meniscus + rising translucent bubbles + glass specular glaze
/// clipped cleanly inside a borosilicate glass cylinder vial!
#[allow(clippy::too_many_arguments)]
unsafe fn draw_borosilicate_fluid_fill(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    rad: f32,
    pct: f32,
    liq_top: D2D1_COLOR_F,
    liq_bot: D2D1_COLOR_F,
    t: f32,
    phase: f32,
    s: f32,
    draw_ruler_ticks: bool,
) {
    let w = (rc.right - rc.left).max(1.0);
    let h = (rc.bottom - rc.top).max(1.0);
    let frac = (pct / 100.0).clamp(0.06, 0.96);
    let surface_y = rc.bottom - h * frac;

    with_rounded_clip(rt, rc, rad, |rt| {
        if let Ok(factory) = rt.GetFactory() {
            // Back sloshing wave layer (parallax depth)
            if let Ok(geo_b) = factory.CreatePathGeometry() {
                if let Ok(sink) = geo_b.Open() {
                    let n = 22usize;
                    let amp = (2.6 * s).min(h * 0.05);
                    for i in 0..=n {
                        let u = i as f32 / n as f32;
                        let px = rc.left + u * w;
                        let py = surface_y - 1.5 * s + (u * TAU * 1.15 - t * 2.1 + phase + 1.8).sin() * amp;
                        if i == 0 {
                            sink.BeginFigure(Vector2 { X: px, Y: py }, D2D1_FIGURE_BEGIN_FILLED);
                        } else {
                            sink.AddLine(Vector2 { X: px, Y: py });
                        }
                    }
                    sink.AddLine(Vector2 { X: rc.right, Y: rc.bottom + 2.0 });
                    sink.AddLine(Vector2 { X: rc.left, Y: rc.bottom + 2.0 });
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    let _ = sink.Close();
                    if let Some(br_b) = solid(rt, D2D1_COLOR_F { a: 0.48, ..liq_top }) {
                        rt.FillGeometry(&geo_b, &br_b, None);
                    }
                }
            }
            // Front primary sloshing liquid body
            if let Ok(geo_f) = factory.CreatePathGeometry() {
                if let Ok(sink) = geo_f.Open() {
                    let n = 24usize;
                    let amp = (3.4 * s).min(h * 0.065);
                    for i in 0..=n {
                        let u = i as f32 / n as f32;
                        let px = rc.left + u * w;
                        let py = surface_y
                            + (u * TAU * 1.1 + t * 2.7 + phase).sin() * amp
                            + (u * TAU * 2.2 - t * 3.8 + phase).cos() * amp * 0.25;
                        if i == 0 {
                            sink.BeginFigure(Vector2 { X: px, Y: py }, D2D1_FIGURE_BEGIN_FILLED);
                        } else {
                            sink.AddLine(Vector2 { X: px, Y: py });
                        }
                    }
                    sink.AddLine(Vector2 { X: rc.right, Y: rc.bottom + 2.0 });
                    sink.AddLine(Vector2 { X: rc.left, Y: rc.bottom + 2.0 });
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    let _ = sink.Close();
                    if let Some(gl) = grad_v(rt, surface_y, rc.bottom, liq_top, liq_bot) {
                        rt.FillGeometry(&geo_f, &gl, None);
                    }
                }
            }
            // Luminous surface meniscus rim highlight
            if let Ok(geo_m) = factory.CreatePathGeometry() {
                if let Ok(sink) = geo_m.Open() {
                    let n = 24usize;
                    let amp = (3.4 * s).min(h * 0.065);
                    for i in 0..=n {
                        let u = i as f32 / n as f32;
                        let px = rc.left + u * w;
                        let py = surface_y
                            + (u * TAU * 1.1 + t * 2.7 + phase).sin() * amp
                            + (u * TAU * 2.2 - t * 3.8 + phase).cos() * amp * 0.25;
                        if i == 0 {
                            sink.BeginFigure(Vector2 { X: px, Y: py }, D2D1_FIGURE_BEGIN_HOLLOW);
                        } else {
                            sink.AddLine(Vector2 { X: px, Y: py });
                        }
                    }
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    let _ = sink.Close();
                    if let Some(br_m) = solid(rt, rgba_u32(0xFFFFFF, 0.72)) {
                        rt.DrawGeometry(&geo_m, &br_m, 1.3 * s, None);
                    }
                }
            }
        }

        // Rising bioluminescent micro-bubbles inside fluid column
        if let Some(br_bub) = solid(rt, rgba_u32(0xFFFFFF, 0.56)) {
            let liq_h = (rc.bottom - surface_y).max(6.0 * s);
            for i in 0..7usize {
                let seed = i as f32 * 1.41 + phase;
                let rise = (t * (0.34 + (i % 3) as f32 * 0.14) + seed).fract();
                let bx = rc.left
                    + w * (0.20 + ((i as f32 * 0.37 + phase * 0.2).fract()) * 0.60)
                    + (t * 2.8 + seed).sin() * 2.2 * s;
                let by = rc.bottom - rise * (liq_h - 3.0 * s);
                let br = (1.1 + (i % 3) as f32 * 0.65) * s * (1.0 - rise * 0.3);
                if by > surface_y + 2.0 * s {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by }, radiusX: br, radiusY: br },
                        &br_bub,
                    );
                }
            }
        }

        // Layer 3: Specular cylindrical borosilicate glass reflection + etched millimeter ruler ticks OVER fluid!
        if let Some(gs) = grad_lin(
            rt,
            rc.left,
            rc.top,
            rc.left + w * 0.34,
            rc.top,
            rgba_u32(0xFFFFFF, 0.0),
            rgba_u32(0xFFFFFF, 0.24),
        ) {
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: rc.left + w * 0.08,
                    top: rc.top,
                    right: rc.left + w * 0.22,
                    bottom: rc.bottom,
                },
                &gs,
            );
        }
        if let Some(br_spec_r) = solid(rt, rgba_u32(0xFFFFFF, 0.14)) {
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: rc.right - w * 0.11,
                    top: rc.top,
                    right: rc.right - w * 0.06,
                    bottom: rc.bottom,
                },
                &br_spec_r,
            );
        }
        if draw_ruler_ticks {
            if let Some(br_tk) = solid(rt, rgba_u32(0xFFFFFF, 0.30)) {
                for k in 1..8usize {
                    let ty = rc.top + (k as f32 / 10.0) * h;
                    let tw = if k % 2 == 0 { 5.0 * s } else { 3.0 * s };
                    rt.DrawLine(
                        Vector2 { X: rc.right - tw - 2.5 * s, Y: ty },
                        Vector2 { X: rc.right - 2.5 * s, Y: ty },
                        &br_tk,
                        0.85 * s,
                        None,
                    );
                }
            }
        }
    });
}

/// Draws a live scrolling phosphor CRT waveform trace inside any recessed glass oscilloscope bay.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_phosphor_trace(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    level: f32,
    col: D2D1_COLOR_F,
    t: f32,
    phase: f32,
    s: f32,
    stroke: Option<&ID2D1StrokeStyle>,
) {
    let w = (rc.right - rc.left).max(1.0);
    let h = (rc.bottom - rc.top).max(1.0);
    let mid_y = (rc.top + rc.bottom) * 0.5;
    let amp = (h * 0.34) * (0.28 + level.clamp(0.0, 1.0) * 0.72);

    if let Ok(factory) = rt.GetFactory() {
        if let Ok(geo) = factory.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                let n = 44usize;
                let mut tip_y = mid_y;
                for i in 0..=n {
                    let u = i as f32 / n as f32;
                    let px = rc.left + u * w;
                    let wave = (u * TAU * 3.0 - t * 3.8 + phase).sin() * 0.56
                        + (u * TAU * 5.8 - t * 6.4 + phase * 1.4).sin() * 0.28
                        + (u * TAU * 1.4 - t * 2.0).cos() * 0.16;
                    let py = (mid_y + wave * amp).clamp(rc.top + 2.0 * s, rc.bottom - 2.0 * s);
                    if i == 0 {
                        sink.BeginFigure(Vector2 { X: px, Y: py }, D2D1_FIGURE_BEGIN_HOLLOW);
                    } else {
                        sink.AddLine(Vector2 { X: px, Y: py });
                    }
                    tip_y = py;
                }
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                let _ = sink.Close();
                if let Some(br_g) = solid(rt, D2D1_COLOR_F { a: 0.28, ..col }) {
                    rt.DrawGeometry(&geo, &br_g, 4.4 * s, stroke);
                }
                if let Some(br_c) = solid(rt, col) {
                    rt.DrawGeometry(&geo, &br_c, 1.55 * s, stroke);
                }
                if let Some(br_tip) = solid(rt, rgba_u32(0xFFFFFF, 0.94)) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: rc.right - 2.5 * s, Y: tip_y },
                            radiusX: 2.3 * s,
                            radiusY: 2.3 * s,
                        },
                        &br_tip,
                    );
                }
            }
        }
    }
}

/// Draws a live spring-damped crimson cockpit needle inside a photorealistic recessed sunray sapphire dial.
unsafe fn draw_cockpit_needle(
    rt: &ID2D1RenderTarget,
    cx: f32,
    cy: f32,
    r: f32,
    pct: f32,
    t: f32,
    phase: f32,
    s: f32,
    stroke: Option<&ID2D1StrokeStyle>,
) {
    let frac = (pct / 100.0).clamp(0.0, 1.0);
    let flutter = ((t * 5.2 + phase).sin() * 0.012 + (t * 11.7 + phase).cos() * 0.005) * (0.3 + frac);
    let sweep = (frac + flutter).clamp(0.0, 1.0);
    // Exact sweep matching Porsche/Leica dial ticks (from 7:30 -> 4:30 = 135° .. 405°)
    let ang = (135.0 + sweep * 270.0).to_radians();
    let nx = cx + ang.cos() * (r * 0.86);
    let ny = cy + ang.sin() * (r * 0.86);
    let tx = cx - ang.cos() * (r * 0.22);
    let ty = cy - ang.sin() * (r * 0.22);

    // Subtle cast drop shadow beneath needle
    if let Some(br_sh) = solid(rt, rgba_u32(0x000000, 0.45)) {
        rt.DrawLine(
            Vector2 { X: tx + 1.5 * s, Y: ty + 2.0 * s },
            Vector2 { X: nx + 1.5 * s, Y: ny + 2.0 * s },
            &br_sh,
            2.6 * s,
            stroke,
        );
    }
    // Glowing orange-red aerospace needle
    if let Some(br_glow) = solid(rt, rgba_u32(0xFF4518, 0.32)) {
        rt.DrawLine(Vector2 { X: tx, Y: ty }, Vector2 { X: nx, Y: ny }, &br_glow, 4.6 * s, stroke);
    }
    if let Some(br_n) = solid(rt, rgba_u32(0xFF5328, 0.98)) {
        rt.DrawLine(Vector2 { X: tx, Y: ty }, Vector2 { X: nx, Y: ny }, &br_n, 2.2 * s, stroke);
    }
    // Brushed metallic center boss cap
    if let Some(br_cap) = solid(rt, rgba_u32(0x475569, 1.0)) {
        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 5.2 * s, radiusY: 5.2 * s }, &br_cap);
    }
    if let Some(br_hi) = solid(rt, rgba_u32(0xE2E8F0, 0.92)) {
        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx - 0.8 * s, Y: cy - 0.8 * s }, radiusX: 2.6 * s, radiusY: 2.6 * s }, &br_hi);
    }
}

/// Draws flowing 3-layer iridescent aurora silk ribbons + rising sparkles inside a clipped glass stadium.
unsafe fn draw_aurora_ribbons_interior(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    rad: f32,
    accent: D2D1_COLOR_F,
    audio_e: f32,
    playing: bool,
    t: f32,
    s: f32,
) {
    let w = (rc.right - rc.left).max(1.0);
    let h = (rc.bottom - rc.top).max(1.0);
    with_rounded_clip(rt, rc, rad, |rt| {
        let wp_opt = active_kinetic_wp_tint();
        let (bg_top, bg_bot, wave_a, wave_c) = if let Some(wp) = wp_opt {
            let sec_rgb = if wp.swatches[1] != 0 {
                wp.swatches[1]
            } else {
                crate::theme::rgb_to_u32(wp.accent_light)
            };
            (
                blend_d2d_with_rgb(rgba_u32(0x0B1324, 0.90), wp.glass_top, 0.44),
                blend_d2d_with_rgb(rgba_u32(0x060A15, 0.95), wp.accent_deep, 0.42),
                rgba_u32(sec_rgb, 0.56),
                crate::theme::rgb_to_d2d(wp.accent_light, 0.58),
            )
        } else {
            (
                rgba_u32(0x0B1324, 0.90),
                rgba_u32(0x060A15, 0.95),
                rgba_u32(0xA855F7, 0.50),
                rgba_u32(0x34D399, 0.56),
            )
        };
        if let Some(bg) = grad_v(rt, rc.top, rc.bottom, bg_top, bg_bot) {
            rt.FillRectangle(&rc, &bg);
        }
        if let Ok(factory) = rt.GetFactory() {
            let layers = [
                (0.56f32, 1.8f32, 0.0f32, wave_a, 22.0f32),
                (0.64f32, 2.5f32, 2.1f32, accent, 18.0f32),
                (0.72f32, 3.2f32, 4.3f32, wave_c, 15.0f32),
            ];
            for (y_base_f, spd, ph, col, base_amp) in layers {
                if let Ok(geo) = factory.CreatePathGeometry() {
                    if let Ok(sink) = geo.Open() {
                        let n = 36usize;
                        let base_y = rc.top + h * y_base_f;
                        let amp = (base_amp * 0.45 + audio_e * base_amp) * s;
                        for i in 0..=n {
                            let u = i as f32 / n as f32;
                            let px = rc.left + u * w;
                            let env = (u * PI).sin();
                            let py = base_y
                                + (u * TAU * 1.5 - t * spd + ph).sin() * amp * env
                                + (u * TAU * 2.8 + t * spd * 0.6).cos() * amp * 0.30 * env;
                            if i == 0 {
                                sink.BeginFigure(Vector2 { X: px, Y: py }, D2D1_FIGURE_BEGIN_FILLED);
                            } else {
                                sink.AddLine(Vector2 { X: px, Y: py });
                            }
                        }
                        sink.AddLine(Vector2 { X: rc.right, Y: rc.bottom + 2.0 });
                        sink.AddLine(Vector2 { X: rc.left, Y: rc.bottom + 2.0 });
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        let _ = sink.Close();
                        if let Some(br) = solid(rt, D2D1_COLOR_F { a: (col.a * 0.68).min(0.65), ..col }) {
                            rt.FillGeometry(&geo, &br, None);
                        }
                    }
                }
            }
        }
        if playing {
            if let Some(br_sp) = solid(rt, rgba_u32(0xFFFFFF, 0.45)) {
                for i in 0..8usize {
                    let seed = i as f32 * 1.37;
                    let rise = (t * (0.34 + (i % 3) as f32 * 0.12) + seed).fract();
                    let sx = rc.left + w * (0.14 + ((i as f32 * 0.29).fract()) * 0.72);
                    let sy = rc.bottom - rise * h * 0.78;
                    let sr = (1.1 + audio_e * 1.5) * s * (1.0 - rise);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: sr, radiusY: sr }, &br_sp);
                }
            }
        }
    });
}

// ============================================================================
// 5. CORE WIDGET 1 — LIVING KINETIC CLOCKS (3 PHOTOREALISTIC HARDWARE DECKS)
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_kinetic_clock(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    variant: KineticClockVariant,
    mut out_boxes: Option<&mut [ClockElemBox; 8]>,
    fx_viz: Option<&VizSnapshot>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 8];
    }
    let (lw, lh) = variant.logical_size_for_seconds(cfg.dt_show_seconds);
    let w = lw * s;
    let h = lh * s;
    let t = kinetic_time_secs(cfg.widgets_live_material, fx_viz);
    let st = GetLocalTime();
    let (h_disp, ampm) = if cfg.widgets_24h {
        (st.wHour as u32, "")
    } else {
        let h12 = match st.wHour % 12 {
            0 => 12,
            v => v as u32,
        };
        (h12, if st.wHour >= 12 { "PM" } else { "AM" })
    };
    let wd_str = crate::i18n::tr_weekday_short(st.wDayOfWeek);
    let mo_str = crate::i18n::tr_month_short(st.wMonth as u32);
    let date_line = match (cfg.dt_show_weekday, cfg.dt_show_date) {
        (true, true) => format!("{}  •  {} {}", wd_str.to_uppercase(), mo_str.to_uppercase(), st.wDay),
        (true, false) => wd_str.to_uppercase(),
        (false, true) => format!("{} {}", mo_str.to_uppercase(), st.wDay),
        (false, false) => String::new(),
    };

    let card_rc = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);

    let tr_card = cfg.dt_elem_transforms[ClockElemId::Card.idx()];
    let tr_clk = cfg.dt_elem_transforms[ClockElemId::Clock.idx()];
    let tr_date = cfg.dt_elem_transforms[ClockElemId::Date.idx()];
    let card_prev = begin_xf(rt, ClockElemId::Card.idx(), tr_card, card_rc, s, &mut boxes_slice);

    let _wp_guard = bind_kinetic_wp_tint(cfg.dt_match_wallpaper, cfg);
    let default_acc_rgb = match variant {
        KineticClockVariant::SplitFlap => 0xC84B2F,
        KineticClockVariant::LiquidOrb => 0x38BDF8,
        KineticClockVariant::NixieGlow => 0xFF7B1C,
    };
    let accent = resolve_kinetic_accent(
        cfg.dt_match_wallpaper,
        cfg.dt_use_custom_color,
        cfg.dt_accent_rgb,
        default_acc_rgb,
        cfg,
    );
    let custom_digits = cfg.dt_use_custom_color && !cfg.dt_match_wallpaper;
    let font_sub = pick_font(
        &cfg.dt_elem_fonts[ClockElemId::Date.idx()],
        pick_font(&cfg.dt_font_sub, "Segoe UI"),
    );

    match variant {
        // --------------------------------------------------------------------
        // A. BRUSHED TITANIUM 3D MECHANICAL SPLIT-FLAP CLOCK
        // --------------------------------------------------------------------
        KineticClockVariant::SplitFlap => {
            if cfg.dt_show_plate && tr_card.visible {
                if !draw_plate(rt, KineticPlate::ClockFlipChassis, card_rc, 1.0) {
                    draw_fallback_chassis(rt, card_rc, 16.0 * s, rgba_u32(0xB8B2A6, 0.96), rgba_u32(0x888276, 0.98), rgba_u32(0xFFFFFF, 0.24), s);
                }
            }

            // Exact measured split-flap bay rectangles from `clock_flip_chassis.png`:
            // x: [0.104..0.342], [0.359..0.597], [0.615..0.853], y: [0.102..0.710]
            let bays_rc = sub_rect(x, y, w, h, 0.104, 0.102, 0.853, 0.710);
            let clk_prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, bays_rc, s, &mut boxes_slice);
            if cfg.dt_show_clock && tr_clk.visible {
                let frac = t.fract();
                let fold_p = if cfg.widgets_live_material && frac < 0.42 {
                    let p = frac / 0.42;
                    p * p
                } else {
                    1.0
                };
                let sec_cur = (st.wSecond as u32 + (t.floor() as u32 % 60)) % 60;
                let sec_prev = (sec_cur + 59) % 60;
                let bays: [(f32, f32, String, String, bool, bool); 3] = [
                    (0.109, 0.337, format!("{:02}", h_disp), format!("{:02}", h_disp), false, false),
                    (0.364, 0.592, format!("{:02}", st.wMinute), format!("{:02}", st.wMinute), sec_cur == 0 && fold_p < 1.0, false),
                    (0.620, 0.848, format!("{:02}", sec_cur), format!("{:02}", sec_prev), fold_p < 1.0, true),
                ];
                let font_clk = pick_font(&cfg.dt_elem_fonts[ClockElemId::Clock.idx()], pick_font(&cfg.dt_font_clock, "Bahnschrift"));
                let fs_px = 46.0 * elem_fs(tr_clk) * s;

                for (u0, u1, cur_s, prev_s, flipping, is_sec) in bays {
                    if is_sec && !cfg.dt_show_seconds {
                        continue;
                    }
                    let card_box = sub_rect(x, y, w, h, u0, 0.125, u1, 0.688);
                    let fx0 = card_box.left;
                    let fx1 = card_box.right;
                    let fy0 = card_box.top;
                    let fy1 = card_box.bottom;
                    let card_h = fy1 - fy0;
                    let mid_y = (fy0 + fy1) * 0.5;
                    let frad = 6.0 * s;

                    // Tactile cream tiles for HH/MM, terracotta-orange accent tile for SS
                    let (tile_top, tile_bot, digit_col) = if is_sec {
                        let a_top = D2D1_COLOR_F { r: (accent.r * 1.08).min(1.0), g: (accent.g * 1.05).min(1.0), b: (accent.b * 1.05).min(1.0), a: 1.0 };
                        let a_bot = D2D1_COLOR_F { r: accent.r * 0.80, g: accent.g * 0.78, b: accent.b * 0.76, a: 1.0 };
                        let d_base = if custom_digits { rgba_u32(cfg.dt_digits_rgb, 0.98) } else { rgba_u32(0xFAF4EA, 0.98) };
                        (a_top, a_bot, elem_col(tr_clk, d_base))
                    } else {
                        let d_base = if custom_digits { rgba_u32(cfg.dt_digits_rgb, 0.96) } else { rgba_u32(0x1E2229, 0.96) };
                        (rgba_u32(0xF6F2E9, 1.0), rgba_u32(0xE6DFD2, 1.0), elem_col(tr_clk, d_base))
                    };

                    let rr_c = D2D1_ROUNDED_RECT { rect: card_box, radiusX: frad, radiusY: frad };
                    if let Some(gc) = grad_v(rt, fy0, fy1, tile_top, tile_bot) {
                        rt.FillRoundedRectangle(&rr_c, &gc);
                    }

                    if let (Some(tf), Some(br_t)) = (
                        make_tf_1line(dw, custom_fonts, font_clk, fs_px, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, digit_col),
                    ) {
                        if flipping && fold_p < 0.5 {
                            rt.PushAxisAlignedClip(&D2D_RECT_F { left: fx0, top: fy0, right: fx1, bottom: mid_y }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            draw_txt(rt, &cur_s, &tf, card_box, &br_t);
                            rt.PopAxisAlignedClip();

                            rt.PushAxisAlignedClip(&D2D_RECT_F { left: fx0, top: mid_y, right: fx1, bottom: fy1 }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            draw_txt(rt, &prev_s, &tf, card_box, &br_t);
                            rt.PopAxisAlignedClip();

                            // Foreshortened folding upper leaf
                            let sy = (fold_p * PI).cos().abs().max(0.08);
                            let flap_top = mid_y - (card_h * 0.5) * sy;
                            let flap_rc = D2D_RECT_F { left: fx0, top: flap_top, right: fx1, bottom: mid_y };
                            let f_shade = 0.80 + 0.20 * sy;
                            let fl_top = D2D1_COLOR_F { r: tile_top.r * f_shade, g: tile_top.g * f_shade, b: tile_top.b * f_shade, a: 1.0 };
                            let fl_bot = D2D1_COLOR_F { r: tile_bot.r * 0.82, g: tile_bot.g * 0.82, b: tile_bot.b * 0.82, a: 1.0 };
                            if let Some(g_fl) = grad_v(rt, flap_top, mid_y, fl_top, fl_bot) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: flap_rc, radiusX: frad * sy, radiusY: frad * sy }, &g_fl);
                            }
                            let mut saved_xf = Matrix3x2::identity();
                            rt.GetTransform(&mut saved_xf);
                            let fold_m = Matrix3x2::translation(0.0, -mid_y)
                                * Matrix3x2::scale(1.0, sy)
                                * Matrix3x2::translation(0.0, mid_y);
                            rt.PushAxisAlignedClip(&flap_rc, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            rt.SetTransform(&(fold_m * saved_xf));
                            draw_txt(rt, &prev_s, &tf, card_box, &br_t);
                            rt.SetTransform(&saved_xf);
                            rt.PopAxisAlignedClip();

                            // Cast drop shadow onto lower half
                            if let Some(g_sh) = grad_v(rt, mid_y, mid_y + 18.0 * s, rgba_u32(0x000000, 0.42 * (1.0 - sy)), rgba_u32(0x000000, 0.0)) {
                                rt.FillRectangle(&D2D_RECT_F { left: fx0, top: mid_y, right: fx1, bottom: mid_y + 18.0 * s }, &g_sh);
                            }
                        } else if flipping && fold_p < 1.0 {
                            rt.PushAxisAlignedClip(&D2D_RECT_F { left: fx0, top: fy0, right: fx1, bottom: mid_y }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            draw_txt(rt, &cur_s, &tf, card_box, &br_t);
                            rt.PopAxisAlignedClip();

                            rt.PushAxisAlignedClip(&D2D_RECT_F { left: fx0, top: mid_y, right: fx1, bottom: fy1 }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            draw_txt(rt, &prev_s, &tf, card_box, &br_t);
                            rt.PopAxisAlignedClip();

                            let sy = ((fold_p - 0.5) * PI).sin().clamp(0.08, 1.0);
                            let flap_bot = mid_y + (card_h * 0.5) * sy;
                            let flap_rc = D2D_RECT_F { left: fx0, top: mid_y, right: fx1, bottom: flap_bot };
                            if let Some(g_fl) = grad_v(rt, mid_y, flap_bot, tile_top, tile_bot) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: flap_rc, radiusX: frad * sy, radiusY: frad * sy }, &g_fl);
                            }
                            let mut saved_xf = Matrix3x2::identity();
                            rt.GetTransform(&mut saved_xf);
                            let fold_m = Matrix3x2::translation(0.0, -mid_y)
                                * Matrix3x2::scale(1.0, sy)
                                * Matrix3x2::translation(0.0, mid_y);
                            rt.PushAxisAlignedClip(&flap_rc, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            rt.SetTransform(&(fold_m * saved_xf));
                            draw_txt(rt, &cur_s, &tf, card_box, &br_t);
                            rt.SetTransform(&saved_xf);
                            rt.PopAxisAlignedClip();
                        } else {
                            draw_txt(rt, &cur_s, &tf, card_box, &br_t);
                        }
                    }

                    // Crisp mechanical split groove + metallic hinge pins
                    if let Some(br_slot) = solid(rt, rgba_u32(0x14171D, 0.88)) {
                        rt.FillRectangle(&D2D_RECT_F { left: fx0, top: mid_y - 1.1 * s, right: fx1, bottom: mid_y + 1.1 * s }, &br_slot);
                    }
                    if let Some(br_pin) = solid(rt, rgba_u32(0x3B404A, 0.92)) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: fx0 - 1.0 * s, top: mid_y - 6.0 * s, right: fx0 + 3.2 * s, bottom: mid_y + 6.0 * s }, radiusX: 1.4 * s, radiusY: 1.4 * s }, &br_pin);
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: fx1 - 3.2 * s, top: mid_y - 6.0 * s, right: fx1 + 1.0 * s, bottom: mid_y + 6.0 * s }, radiusX: 1.4 * s, radiusY: 1.4 * s }, &br_pin);
                    }
                }

                if cfg.dt_show_ampm && !ampm.is_empty() {
                    if let (Some(tf_a), Some(br_a)) = (
                        make_tf_1line(dw, custom_fonts, "Segoe UI", 7.8 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, rgba_u32(0x646A75, 0.90)),
                    ) {
                        draw_txt(rt, ampm, &tf_a, sub_rect(x, y, w, h, 0.118, 0.132, 0.300, 0.228), &br_a);
                    }
                }
            }
            end_elem_xf_slot(rt, clk_prev);

            // Recessed cream paper date tape (`0.115..0.851, y = 0.728..0.923`)
            if !date_line.is_empty() {
                let drc = sub_rect(x, y, w, h, 0.125, 0.728, 0.842, 0.916);
                let prev = begin_xf(rt, ClockElemId::Date.idx(), tr_date, drc, s, &mut boxes_slice);
                if tr_date.visible {
                    let date_base = if custom_digits { rgba_u32(cfg.dt_digits_rgb, 0.92) } else { rgba_u32(0x2A2D34, 0.94) };
                    if let (Some(tf), Some(br)) = (
                        make_tf_1line(dw, custom_fonts, font_sub, 11.8 * elem_fs(tr_date) * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_date, date_base)),
                    ) {
                        draw_txt(rt, &date_line, &tf, drc, &br);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
        }

        // --------------------------------------------------------------------
        // B. MIDNIGHT PLANETARIUM ORRERY ANALOG CLOCK (60 FPS SWEEP + PLANETS)
        // --------------------------------------------------------------------
        KineticClockVariant::LiquidOrb => {
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let r = w.min(h) * 0.48;
            let stroke = round_stroke(rt);

            if cfg.dt_show_plate && tr_card.visible {
                if !draw_plate(rt, KineticPlate::LunarPlanetariumOrrery, card_rc, 1.0) {
                    if let Some(rg) = grad_rad(rt, cx, cy, r, r, rgba_u32(0x162238, 0.96), rgba_u32(0x070B14, 0.98)) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r }, &rg);
                    }
                }
            }

            let clk_prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, card_rc, s, &mut boxes_slice);
            if cfg.dt_show_clock && tr_clk.visible {
                // Live 60fps luminous orbiting celestial beads along the concentric brass astrolabe rings!
                let planets = [
                    (0.56f32, 0.52f32, 0.4f32, 3.3f32, rgba_u32(0xF59E0B, 0.98)),
                    (0.68f32, -0.34f32, 2.3f32, 3.8f32, rgba_u32(0x38BDF8, 0.98)),
                    (0.79f32, 0.22f32, 4.1f32, 2.9f32, rgba_u32(0xFDE68A, 0.95)),
                ];
                for (rf, spd, ph, pr, pcol) in planets {
                    let a = t * spd + ph;
                    let px = cx + a.cos() * r * rf;
                    let py = cy + a.sin() * r * rf;
                    if let Some(rg) = grad_rad(rt, px, py, pr * 2.6 * s, pr * 2.6 * s, D2D1_COLOR_F { a: 0.48, ..pcol }, D2D1_COLOR_F { a: 0.0, ..pcol }) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: pr * 2.6 * s, radiusY: pr * 2.6 * s }, &rg);
                    }
                    if let Some(br_p) = solid(rt, pcol) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: pr * s, radiusY: pr * s }, &br_p);
                    }
                }

                // Smooth 60 FPS sweeping champagne-gold & luminous cyan clock hands over the moon orb!
                let sec_f = (st.wSecond as f32 + t.fract()) % 60.0;
                let min_f = st.wMinute as f32 + sec_f / 60.0;
                let hr_f = (st.wHour % 12) as f32 + min_f / 60.0;
                let sec_a = (sec_f / 60.0) * TAU - FRAC_PI_2;
                let min_a = (min_f / 60.0) * TAU - FRAC_PI_2;
                let hr_a = (hr_f / 12.0) * TAU - FRAC_PI_2;

                // Subtle drop shadow beneath hands for 3D depth above porcelain moon
                if let Some(br_sh) = solid(rt, rgba_u32(0x000000, 0.55)) {
                    rt.DrawLine(Vector2 { X: cx + 1.5 * s, Y: cy + 2.0 * s }, Vector2 { X: cx + hr_a.cos() * r * 0.44 + 1.5 * s, Y: cy + hr_a.sin() * r * 0.44 + 2.0 * s }, &br_sh, 4.8 * s, stroke.as_ref());
                    rt.DrawLine(Vector2 { X: cx + 1.5 * s, Y: cy + 2.0 * s }, Vector2 { X: cx + min_a.cos() * r * 0.68 + 1.5 * s, Y: cy + min_a.sin() * r * 0.68 + 2.0 * s }, &br_sh, 3.2 * s, stroke.as_ref());
                }
                let hand_base = if custom_digits { rgba_u32(cfg.dt_digits_rgb, 0.96) } else { rgba_u32(0xFDE68A, 0.96) };
                let hand_col = elem_col(tr_clk, hand_base);
                if let Some(br_h) = solid(rt, hand_col) {
                    rt.DrawLine(Vector2 { X: cx, Y: cy }, Vector2 { X: cx + hr_a.cos() * r * 0.44, Y: cy + hr_a.sin() * r * 0.44 }, &br_h, 4.2 * s, stroke.as_ref());
                    rt.DrawLine(Vector2 { X: cx, Y: cy }, Vector2 { X: cx + min_a.cos() * r * 0.68, Y: cy + min_a.sin() * r * 0.68 }, &br_h, 2.7 * s, stroke.as_ref());
                }
                if cfg.dt_show_seconds {
                    if let Some(br_s) = solid(rt, accent) {
                        rt.DrawLine(
                            Vector2 { X: cx - sec_a.cos() * r * 0.16, Y: cy - sec_a.sin() * r * 0.16 },
                            Vector2 { X: cx + sec_a.cos() * r * 0.78, Y: cy + sec_a.sin() * r * 0.78 },
                            &br_s,
                            1.4 * s,
                            stroke.as_ref(),
                        );
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx + sec_a.cos() * r * 0.78, Y: cy + sec_a.sin() * r * 0.78 }, radiusX: 3.0 * s, radiusY: 3.0 * s }, &br_s);
                    }
                }
                if let Some(br_c) = solid(rt, rgba_u32(0xD4A359, 1.0)) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 5.2 * s, radiusY: 5.2 * s }, &br_c);
                }
                if let Some(br_c2) = solid(rt, rgba_u32(0x0B0F1A, 1.0)) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 2.0 * s, radiusY: 2.0 * s }, &br_c2);
                }
            }
            end_elem_xf_slot(rt, clk_prev);
        }

        // --------------------------------------------------------------------
        // C. AMBER NIXIE CHRONO — PHOTOREALISTIC 6-TUBE (HH:MM:SS) / 4-TUBE (HH:MM)
        //    BLOWN-GLASS NIXIE TUBES ON HAND-OILED WALNUT & BRUSHED COPPER PLINTH
        // --------------------------------------------------------------------
        KineticClockVariant::NixieGlow => {
            let show_sec = cfg.dt_show_seconds;
            let base_w_px: f32 = if show_sec { 1434.0 } else { 988.0 };
            let base_h_px: f32 = 548.0;
            let base_plate = if show_sec {
                KineticPlate::ClockAmberNixieBase6
            } else {
                KineticPlate::ClockAmberNixieBase4
            };

            let mut base_blitted = false;
            if cfg.dt_show_plate && tr_card.visible {
                base_blitted = draw_plate(rt, base_plate, card_rc, 1.0);
                if !base_blitted {
                    let plinth_fb = sub_rect(x, y, w, h, 0.015, 0.66, 0.985, 0.98);
                    draw_fallback_chassis(
                        rt,
                        plinth_fb,
                        8.0 * s,
                        rgba_u32(0x472C1B, 0.98),
                        rgba_u32(0x1E1109, 0.98),
                        rgba_u32(0xD4A359, 0.45),
                        s,
                    );
                }
            }

            // Exact pixel-aligned Nixie vacuum tube slots (148x356 native tubes at y=14)
            let slot_xs_6: [f32; 6] = [109.0, 286.0, 554.0, 731.0, 999.0, 1176.0];
            let slot_xs_4: [f32; 4] = [109.0, 286.0, 554.0, 731.0];
            let active_slots: &[f32] = if show_sec { &slot_xs_6 } else { &slot_xs_4 };
            let first_u = active_slots[0] / base_w_px;
            let last_u = (active_slots[active_slots.len() - 1] + 148.0) / base_w_px;
            let tubes_rc = sub_rect(x, y, w, h, first_u, 14.0 / base_h_px, last_u, 370.0 / base_h_px);
            let clk_prev = begin_xf(rt, ClockElemId::Clock.idx(), tr_clk, tubes_rc, s, &mut boxes_slice);

            if cfg.dt_show_clock && tr_clk.visible {
                let digits = [
                    ((h_disp / 10) % 10) as u8,
                    (h_disp % 10) as u8,
                    ((st.wMinute / 10) % 10) as u8,
                    (st.wMinute % 10) as u8,
                    ((st.wSecond / 10) % 10) as u8,
                    (st.wSecond % 10) as u8,
                ];
                let glow_col = elem_col(tr_clk, accent);
                let has_custom_tint = cfg.dt_use_custom_color || cfg.dt_match_wallpaper || tr_clk.color_rgb.is_some();
                let core_col = if custom_digits {
                    rgba_u32(cfg.dt_digits_rgb, 0.94)
                } else {
                    rgba_u32(0xFFF6DB, 0.94)
                };
                let font_clk = pick_font(
                    &cfg.dt_elem_fonts[ClockElemId::Clock.idx()],
                    pick_font(&cfg.dt_font_clock, "Bahnschrift"),
                );

                for (i, &sx_px) in active_slots.iter().enumerate() {
                    let u0 = sx_px / base_w_px;
                    let u1 = (sx_px + 148.0) / base_w_px;
                    let trc = sub_rect(x, y, w, h, u0, 14.0 / base_h_px, u1, 370.0 / base_h_px);
                    let tcx = (trc.left + trc.right) * 0.5;
                    let tcy = trc.top + (trc.bottom - trc.top) * 0.54;
                    let tw = trc.right - trc.left;
                    let th = trc.bottom - trc.top;

                    // Authentic subtle 60Hz ionized neon cathode breath per vacuum tube
                    let flicker = 0.92
                        + 0.05 * (t * 4.2 + i as f32 * 1.15).sin()
                        + 0.03 * (t * 16.5 + i as f32 * 2.4).cos();

                    // Warm ionized ambient aura cast around the tube envelope
                    if let Some(rg) = grad_rad(
                        rt,
                        tcx,
                        tcy,
                        tw * 0.62,
                        th * 0.42,
                        D2D1_COLOR_F {
                            r: glow_col.r,
                            g: glow_col.g * 0.58,
                            b: glow_col.b * 0.16,
                            a: 0.24 * flicker,
                        },
                        D2D1_COLOR_F { r: glow_col.r, g: 0.0, b: 0.0, a: 0.0 },
                    ) {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 { X: tcx, Y: tcy },
                                radiusX: tw * 0.62,
                                radiusY: th * 0.42,
                            },
                            &rg,
                        );
                    }

                    let d_idx = (digits[i].min(9)) as f32;
                    let src_digit = D2D_RECT_F {
                        left: d_idx * 148.0,
                        top: 0.0,
                        right: (d_idx + 1.0) * 148.0,
                        bottom: 356.0,
                    };
                    let blitted = draw_plate_subrect(
                        rt,
                        KineticPlate::ClockAmberNixieDigits10,
                        trc,
                        src_digit,
                        1.0,
                    );
                    if blitted {
                        // Subtle living cathode filament shimmer (and user custom accent/wallpaper tint glaze)
                        let aura_a = if has_custom_tint { 0.34 * flicker } else { 0.12 * flicker };
                        if let Some(rg_in) = grad_rad(
                            rt,
                            tcx,
                            tcy,
                            tw * 0.44,
                            th * 0.34,
                            D2D1_COLOR_F {
                                r: glow_col.r,
                                g: (glow_col.g * 0.78).min(1.0),
                                b: (glow_col.b * 0.42).min(1.0),
                                a: aura_a,
                            },
                            D2D1_COLOR_F { r: glow_col.r, g: 0.0, b: 0.0, a: 0.0 },
                        ) {
                            rt.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: Vector2 { X: tcx, Y: tcy },
                                    radiusX: tw * 0.44,
                                    radiusY: th * 0.34,
                                },
                                &rg_in,
                            );
                        }
                    } else {
                        // Graceful vector fallback for Free builds without Plus\Widgets PNG plates
                        let fs_px = 42.0 * elem_fs(tr_clk) * s;
                        let d_str = digits[i].to_string();
                        if let (Some(tf_m), Some(br_m)) = (
                            make_tf_1line(dw, custom_fonts, font_clk, fs_px, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, D2D1_COLOR_F { a: 0.94 * flicker, ..glow_col }),
                        ) {
                            draw_txt(rt, &d_str, &tf_m, trc, &br_m);
                        }
                        if let (Some(tf_c), Some(br_c)) = (
                            make_tf_1line(dw, custom_fonts, font_clk, fs_px * 0.94, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, D2D1_COLOR_F { a: core_col.a * flicker, ..core_col }),
                        ) {
                            draw_txt(rt, &d_str, &tf_c, trc, &br_c);
                        }
                    }
                }

                // Live breathing neon pulse overlaid onto the real glass colon bulbs (HH:MM and MM:SS)
                let colon_pulse = 0.22 + 0.38 * (t * PI).sin().abs();
                let colon_xs_6: [f32; 2] = [494.0 / base_w_px, 939.0 / base_w_px];
                let colon_xs_4: [f32; 1] = [494.0 / base_w_px];
                let colon_us: &[f32] = if show_sec { &colon_xs_6 } else { &colon_xs_4 };
                for &cu in colon_us {
                    let cx_b = x + w * cu;
                    for cv in [202.0 / base_h_px, 261.0 / base_h_px] {
                        let cy_b = y + h * cv;
                        if let Some(rg) = grad_rad(
                            rt,
                            cx_b,
                            cy_b,
                            8.5 * s,
                            8.5 * s,
                            D2D1_COLOR_F {
                                r: glow_col.r,
                                g: (glow_col.g * 0.72).min(1.0),
                                b: (glow_col.b * 0.25).min(1.0),
                                a: colon_pulse,
                            },
                            D2D1_COLOR_F { a: 0.0, ..glow_col },
                        ) {
                            rt.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: Vector2 { X: cx_b, Y: cy_b },
                                    radiusX: 8.5 * s,
                                    radiusY: 8.5 * s,
                                },
                                &rg,
                            );
                        }
                    }
                }
            }
            end_elem_xf_slot(rt, clk_prev);

            // Engraved espresso-walnut lettering centered cleanly on the brushed copper nameplate
            if !date_line.is_empty() {
                let (du0, du1) = if show_sec {
                    (568.0 / base_w_px, 866.0 / base_w_px)
                } else {
                    (346.0 / base_w_px, 642.0 / base_w_px)
                };
                let drc = sub_rect(x, y, w, h, du0, 424.0 / base_h_px, du1, 466.0 / base_h_px);
                let prev = begin_xf(rt, ClockElemId::Date.idx(), tr_date, drc, s, &mut boxes_slice);
                if tr_date.visible {
                    let p_base = if custom_digits {
                        rgba_u32(cfg.dt_digits_rgb, 0.92)
                    } else if base_blitted {
                        rgba_u32(0x2A180E, 0.94)
                    } else {
                        rgba_u32(0xE8C88A, 0.90)
                    };
                    let plate_font = pick_font(
                        &cfg.dt_elem_fonts[ClockElemId::Date.idx()],
                        pick_font(&cfg.dt_font_sub, "Bahnschrift"),
                    );
                    if let (Some(tf), Some(br)) = (
                        make_tf_1line(
                            dw,
                            custom_fonts,
                            plate_font,
                            8.6 * elem_fs(tr_date) * s,
                            DWRITE_FONT_WEIGHT_SEMI_BOLD,
                            DWRITE_TEXT_ALIGNMENT_CENTER,
                        ),
                        solid(rt, elem_col(tr_date, p_base)),
                    ) {
                        draw_txt(rt, &date_line, &tf, drc, &br);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
        }
    }

    end_elem_xf_slot(rt, card_prev);
}

// ============================================================================
// 6. CORE WIDGET 2 — LIVING KINETIC MUSIC DECKS (3 PHOTOREALISTIC HARDWARE DECKS)
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_kinetic_music(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    variant: KineticMusicVariant,
    snap: &MediaSnapshot,
    cover_bmp: Option<&ID2D1Bitmap>,
    bands: &[f32; 12],
    hovered: WidgetHitZone,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
    fx_viz: Option<&VizSnapshot>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 6];
    }
    let (lw, lh) = variant.logical_size();
    let w = lw * s;
    let h = lh * s;
    let t = kinetic_time_secs(cfg.widgets_live_material, fx_viz);
    let playing = snap.is_playing;
    let raw_t = snap.title.trim();
    let is_idle_title = raw_t.is_empty() || (!playing && raw_t.eq_ignore_ascii_case("Autumn Sanctuary"));
    let title = if is_idle_title { "No Track Playing" } else { raw_t };
    let artist = if is_idle_title || snap.artist.trim().is_empty() {
        "Play music from any app"
    } else {
        snap.artist.trim()
    };
    let stroke = round_stroke(rt);
    let m_fs = (cfg.music_font_scale_pct as f32 / 100.0).clamp(0.75, 1.35);
    let font_m_title = pick_font(
        &cfg.music_elem_fonts[1],
        pick_font(&cfg.music_font_title, "Segoe UI Variable Display"),
    );
    let font_m_artist = pick_font(
        &cfg.music_elem_fonts[2],
        pick_font(&cfg.music_font_artist, "Segoe UI"),
    );

    let tr_cov = cfg.music_elem_transforms[0];
    let tr_title = cfg.music_elem_transforms[1];
    let tr_artist = cfg.music_elem_transforms[2];
    let tr_ctrl = cfg.music_elem_transforms[3];
    let tr_viz = cfg.music_elem_transforms[4];
    let tr_card = cfg.music_elem_transforms[5];

    let card_rc = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let card_prev = begin_xf(rt, 5, tr_card, card_rc, s, &mut boxes_slice);

    let _wp_guard = bind_kinetic_wp_tint(cfg.music_match_wallpaper, cfg);
    let default_m_acc = match variant {
        KineticMusicVariant::VinylTurntable => 0xC85535,
        KineticMusicVariant::CassetteDeck => 0xD95F36,
        KineticMusicVariant::AuroraWave => 0x38BDF8,
    };
    let accent = resolve_kinetic_accent(
        cfg.music_match_wallpaper,
        cfg.music_use_custom_color,
        cfg.music_accent_rgb,
        default_m_acc,
        cfg,
    );
    let m_txt = |fallback: D2D1_COLOR_F| {
        resolve_kinetic_text(cfg.music_match_wallpaper, cfg.music_use_custom_color, cfg.music_text_rgb, fallback)
    };

    let raw_e: f32 = bands.iter().copied().sum::<f32>() / 12.0;
    let audio_e = if playing && raw_e < 0.03 {
        0.42 + 0.28 * (t * 4.2).sin().abs()
    } else if playing {
        raw_e.clamp(0.14, 1.0)
    } else {
        0.04
    };

    let draw_controls = |rt: &ID2D1RenderTarget, boxes: &mut Option<&mut [ClockElemBox]>, dark_on_light: bool| {
        if !cfg.music_show_controls {
            return;
        }
        let btns = variant.button_layout_3();
        let (min_x, min_y, max_x, max_y) = btns.iter().fold(
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
            |(x0, y0, x1, y1), &(bx, by, br)| {
                (x0.min(bx - br), y0.min(by - br), x1.max(bx + br), y1.max(by + br))
            },
        );
        let ctrl_rc = D2D_RECT_F {
            left: x + (min_x - 3.0) * s,
            top: y + (min_y - 3.0) * s,
            right: x + (max_x + 3.0) * s,
            bottom: y + (max_y + 3.0) * s,
        };
        let prev = begin_xf(rt, 3, tr_ctrl, ctrl_rc, s, boxes);
        if tr_ctrl.visible {
            if variant == KineticMusicVariant::VinylTurntable {
                // 1. Sculpted twin brushed-aluminum Prev/Next micro-rocker cleanly inset on the cream panel ABOVE Play!
                let rocker_rc = D2D_RECT_F {
                    left: x + 249.5 * s,
                    top: y + 119.5 * s,
                    right: x + 288.5 * s,
                    bottom: y + 134.5 * s,
                };
                if let Some(br_well) = solid(rt, rgba_u32(0x1E1B16, 0.34)) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: rocker_rc.left - 1.0 * s,
                                top: rocker_rc.top - 0.8 * s,
                                right: rocker_rc.right + 1.0 * s,
                                bottom: rocker_rc.bottom + 1.4 * s,
                            },
                            radiusX: 7.5 * s,
                            radiusY: 7.5 * s,
                        },
                        &br_well,
                    );
                }
                let mid_x = (rocker_rc.left + rocker_rc.right) * 0.5;
                for (sub_rc, hz, glyph) in [
                    (
                        D2D_RECT_F { left: rocker_rc.left, top: rocker_rc.top, right: mid_x - 0.6 * s, bottom: rocker_rc.bottom },
                        WidgetHitZone::MusicPrev,
                        "⏮",
                    ),
                    (
                        D2D_RECT_F { left: mid_x + 0.6 * s, top: rocker_rc.top, right: rocker_rc.right, bottom: rocker_rc.bottom },
                        WidgetHitZone::MusicNext,
                        "⏭",
                    ),
                ] {
                    let hov = hovered == hz;
                    let prs = is_zone_pressed(hz);
                    let cap_rc = draw_tactile_button(
                        rt,
                        sub_rc,
                        6.2 * s,
                        rgba_u32(0xE8E2D5, 0.98),
                        rgba_u32(0xC5BDB0, 0.98),
                        if hov { rgba_u32(0xC85535, 0.82) } else { rgba_u32(0xFFFFFF, 0.68) },
                        hov,
                        prs,
                        s,
                    );
                    if let (Some(tf_g), Some(br_g)) = (
                        make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 8.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_ctrl, if hov { rgba_u32(0xA63D22, 0.98) } else { rgba_u32(0x2B2823, 0.92) })),
                    ) {
                        draw_txt(rt, glyph, &tf_g, cap_rc, &br_g);
                    }
                }

                // 2. Dead-centered Play/Pause glyph & physical push-button depression on the real circular aluminum cap!
                let (pcx, pcy, prad) = (x + btns[1].0 * s, y + btns[1].1 * s, btns[1].2 * s);
                let hov = hovered == WidgetHitZone::MusicPlayPause;
                let prs = is_zone_pressed(WidgetHitZone::MusicPlayPause);
                let dy = if prs { 1.6 * s } else { 0.0 };
                let r_eff = if prs { prad * 0.94 } else { prad };
                if prs {
                    if let Some(br_in) = solid(rt, rgba_u32(0x181613, 0.30)) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: pcy + dy }, radiusX: r_eff, radiusY: r_eff }, &br_in);
                    }
                    if let Some(br_rim) = solid(rt, rgba_u32(0x000000, 0.45)) {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: pcy + dy }, radiusX: r_eff, radiusY: r_eff }, &br_rim, 1.3 * s, None);
                    }
                } else if hov {
                    if let Some(br_h) = solid(rt, D2D1_COLOR_F { a: 0.24, ..accent }) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: pcy }, radiusX: prad, radiusY: prad }, &br_h);
                    }
                    if let Some(br_hr) = solid(rt, D2D1_COLOR_F { a: 0.72, ..accent }) {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: pcx, Y: pcy }, radiusX: prad, radiusY: prad }, &br_hr, 1.2 * s, None);
                    }
                }
                if let (Some(tf_g), Some(br_g)) = (
                    make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 12.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                    solid(rt, elem_col(tr_ctrl, rgba_u32(0x23201C, 0.94))),
                ) {
                    let g_off_x = if playing { 0.0 } else { 1.0 * s };
                    draw_txt(
                        rt,
                        if playing { "⏸" } else { "▶" },
                        &tf_g,
                        D2D_RECT_F { left: pcx - r_eff + g_off_x, top: pcy + dy - r_eff, right: pcx + r_eff + g_off_x, bottom: pcy + dy + r_eff },
                        &br_g,
                    );
                }
            } else {
                for ((b_lx, b_ly, b_lr), hz, glyph, is_play) in [
                    (btns[0], WidgetHitZone::MusicPrev, "⏮", false),
                    (btns[1], WidgetHitZone::MusicPlayPause, if playing { "⏸" } else { "▶" }, true),
                    (btns[2], WidgetHitZone::MusicNext, "⏭", false),
                ] {
                    let bx = x + b_lx * s;
                    let by = y + b_ly * s;
                    let br_rad = b_lr * s;
                    let hov = hovered == hz;
                    let prs = is_zone_pressed(hz);
                    let dy = if prs { 1.6 * s } else if hov { -0.4 * s } else { 0.0 };
                    let r_eff = if prs { br_rad * 0.94 } else { br_rad };
                    let fill = if dark_on_light {
                        if is_play {
                            if prs { rgba_u32(0x1E2229, 0.24) } else if hov { rgba_u32(0xC85535, 0.28) } else { rgba_u32(0x000000, 0.0) }
                        } else if prs {
                            rgba_u32(0x1E2229, 0.26)
                        } else if hov {
                            rgba_u32(0x1E2229, 0.14)
                        } else {
                            rgba_u32(0x1E2229, 0.06)
                        }
                    } else if is_play {
                        if prs { rgba_u32(0xFFFFFF, 0.18) } else if hov { rgba_u32(0xFFFFFF, 0.36) } else { rgba_u32(0xFFFFFF, 0.24) }
                    } else if prs {
                        rgba_u32(0x06080E, 0.68)
                    } else if hov {
                        rgba_u32(0xFFFFFF, 0.18)
                    } else {
                        rgba_u32(0x0B0E14, 0.44)
                    };
                    if fill.a > 0.01 {
                        if let Some(br_f) = solid(rt, fill) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by + dy }, radiusX: r_eff, radiusY: r_eff }, &br_f);
                        }
                    }
                    if prs {
                        if let Some(br_in) = solid(rt, rgba_u32(0x000000, 0.42)) {
                            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by + dy }, radiusX: r_eff, radiusY: r_eff }, &br_in, 1.3 * s, None);
                        }
                    }
                    let glyph_col = if dark_on_light {
                        elem_col(tr_ctrl, rgba_u32(0x27272A, 0.94))
                    } else {
                        elem_col(tr_ctrl, rgba_u32(0xF8FAFC, 0.96))
                    };
                    if let (Some(tf_g), Some(br_g)) = (
                        make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", (if is_play { 12.5 } else { 9.0 }) * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, glyph_col),
                    ) {
                        draw_txt(
                            rt,
                            glyph,
                            &tf_g,
                            D2D_RECT_F { left: bx - r_eff, top: by + dy - r_eff, right: bx + r_eff, bottom: by + dy + r_eff },
                            &br_g,
                        );
                    }
                }
            }
        }
        end_elem_xf_slot(rt, prev);
    };

    match variant {
        // --------------------------------------------------------------------
        // A. MID-CENTURY WALNUT VINYL TURNTABLE (33⅓ RPM + REAL CHROME TONEARM!)
        // --------------------------------------------------------------------
        KineticMusicVariant::VinylTurntable => {
            if cfg.music_show_plate && tr_card.visible {
                if !draw_plate(rt, KineticPlate::MusicVinylChassis, card_rc, 1.0) {
                    draw_fallback_chassis(rt, card_rc, 14.0 * s, rgba_u32(0x452A18, 0.98), rgba_u32(0x2B190E, 0.98), rgba_u32(0xFFFFFF, 0.16), s);
                }
            }

            // Exact measured recessed turntable platter center (`0.3545, 0.5409`, `r = 0.244 * w`)
            let vcx = x + w * 0.3545;
            let vcy = y + h * 0.5409;
            let vr = (w * 0.244).min(h * 0.332);
            let spin_deg = if playing { (t * 200.0) % 360.0 } else { 18.0 };
            let cov_rc = D2D_RECT_F { left: vcx - vr, top: vcy - vr, right: vcx + vr, bottom: vcy + vr };
            let cov_prev = begin_xf(rt, 0, tr_cov, cov_rc, s, &mut boxes_slice);
            if cfg.music_show_cover && tr_cov.visible {
                // Deep black vinyl record disc + realistic concentric satin micro-grooves
                if let Some(br_v) = solid(rt, rgba_u32(0x0E1014, 0.99)) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: vr, radiusY: vr }, &br_v);
                }
                if let Some(br_gr) = solid(rt, rgba_u32(0xFFFFFF, 0.085)) {
                    for g in 0..8usize {
                        let gr = vr * (0.46 + g as f32 * 0.068);
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: gr, radiusY: gr }, &br_gr, 0.75 * s, None);
                    }
                }
                // Rotating diagonal vinyl satin light sheen
                let sa = spin_deg.to_radians() * 0.25 + 0.6;
                with_circle_clip(rt, vcx, vcy, vr, |rt| {
                    if let Some(gl) = grad_lin(
                        rt,
                        vcx - sa.cos() * vr,
                        vcy - sa.sin() * vr,
                        vcx + sa.cos() * vr,
                        vcy + sa.sin() * vr,
                        rgba_u32(0xFFFFFF, 0.0),
                        rgba_u32(0xFFFFFF, 0.22),
                    ) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: vr, radiusY: vr }, &gl);
                    }
                });

                // Rotating terracotta center record label (or real circular album artwork!)
                let lbl_r = vr * 0.38;
                let mut cur_xf = Matrix3x2::identity();
                rt.GetTransform(&mut cur_xf);
                let rot_m = Matrix3x2::translation(-vcx, -vcy)
                    * Matrix3x2::rotation(spin_deg)
                    * Matrix3x2::translation(vcx, vcy);
                rt.SetTransform(&(rot_m * cur_xf));
                with_circle_clip(rt, vcx, vcy, lbl_r, |rt| {
                    if let Some(bmp) = cover_bmp {
                        let dst = D2D_RECT_F { left: vcx - lbl_r, top: vcy - lbl_r, right: vcx + lbl_r, bottom: vcy + lbl_r };
                        rt.DrawBitmap(bmp, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                    } else if let Some(gl) = grad_v(rt, vcy - lbl_r, vcy + lbl_r, accent, rgba_u32(0x8C3520, 1.0)) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: lbl_r, radiusY: lbl_r }, &gl);
                        // Refined vintage LP record label inner ring + subtle ivory side marker dot
                        if let Some(br_ring) = solid(rt, rgba_u32(0xFAF4E8, 0.36)) {
                            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: lbl_r * 0.76, radiusY: lbl_r * 0.76 }, &br_ring, 0.9 * s, None);
                            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: lbl_r * 0.44, radiusY: lbl_r * 0.44 }, &br_ring, 0.7 * s, None);
                        }
                        if let Some(br_st) = solid(rt, rgba_u32(0xFAF4E8, 0.76)) {
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: vcx - lbl_r * 0.42,
                                        top: vcy - lbl_r * 0.64,
                                        right: vcx + lbl_r * 0.42,
                                        bottom: vcy - lbl_r * 0.50,
                                    },
                                    radiusX: 1.4 * s,
                                    radiusY: 1.4 * s,
                                },
                                &br_st,
                            );
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy + lbl_r * 0.56 }, radiusX: 2.0 * s, radiusY: 2.0 * s }, &br_st);
                        }
                    }
                });
                rt.SetTransform(&cur_xf);
                // Center steel spindle
                if let Some(br_sp) = solid(rt, rgba_u32(0xCBD5E1, 0.96)) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: vcx, Y: vcy }, radiusX: 3.4 * s, radiusY: 3.4 * s }, &br_sp);
                }

                // Articulated Chrome Tonearm pivoting right from the REAL Nano Banana chrome turret (`0.6561, 0.2669`)!
                let piv_x = x + w * 0.6561;
                let piv_y = y + h * 0.2669;
                // Playing: swings diagonally onto the grooved vinyl (~114°); Paused: parks cleanly beside the platter (~88°)
                let arm_deg = if playing {
                    114.0 + (t * 2.8).sin() * 1.1
                } else {
                    88.0
                };
                let arm_a = arm_deg.to_radians();
                let arm_len = vr * 1.18;
                let elbow_x = piv_x + arm_a.cos() * (arm_len * 0.80);
                let elbow_y = piv_y + arm_a.sin() * (arm_len * 0.80);
                let head_a = arm_a + 0.34;
                let tip_x = elbow_x + head_a.cos() * (arm_len * 0.26);
                let tip_y = elbow_y + head_a.sin() * (arm_len * 0.26);

                // Cast shadow on wood/vinyl
                if let Some(br_sh) = solid(rt, rgba_u32(0x000000, 0.42)) {
                    rt.DrawLine(Vector2 { X: piv_x + 2.5 * s, Y: piv_y + 3.5 * s }, Vector2 { X: elbow_x + 2.5 * s, Y: elbow_y + 3.5 * s }, &br_sh, 4.0 * s, stroke.as_ref());
                    rt.DrawLine(Vector2 { X: elbow_x + 2.5 * s, Y: elbow_y + 3.5 * s }, Vector2 { X: tip_x + 2.5 * s, Y: tip_y + 3.5 * s }, &br_sh, 5.2 * s, stroke.as_ref());
                }
                // Brushed chrome tubular arm shaft
                if let Some(br_arm) = solid(rt, rgba_u32(0xE5E7EB, 0.98)) {
                    rt.DrawLine(Vector2 { X: piv_x, Y: piv_y }, Vector2 { X: elbow_x, Y: elbow_y }, &br_arm, 3.2 * s, stroke.as_ref());
                }
                if let Some(br_head) = solid(rt, rgba_u32(0x27272A, 0.98)) {
                    rt.DrawLine(Vector2 { X: elbow_x, Y: elbow_y }, Vector2 { X: tip_x, Y: tip_y }, &br_head, 5.6 * s, stroke.as_ref());
                }
                if let Some(br_tip) = solid(rt, if playing { rgba_u32(0xF59E0B, 1.0) } else { rgba_u32(0x94A3B8, 0.9) }) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: tip_x, Y: tip_y }, radiusX: 2.2 * s, radiusY: 2.2 * s }, &br_tip);
                }
            }
            end_elem_xf_slot(rt, cov_prev);

            // Live animated glowing level indicator inside the right cream vertical slider slot (`x = 0.855, y = 0.16..0.48`)
            let viz_rc = sub_rect(x, y, w, h, 0.815, 0.16, 0.905, 0.49);
            let viz_prev = begin_xf(rt, 4, tr_viz, viz_rc, s, &mut boxes_slice);
            if cfg.music_show_viz && tr_viz.visible {
                let sl_y = viz_rc.bottom - (viz_rc.bottom - viz_rc.top) * (0.28 + audio_e * 0.65);
                if let Some(br_kn) = solid(rt, accent) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: x + w * 0.822,
                                top: sl_y - 3.5 * s,
                                right: x + w * 0.878,
                                bottom: sl_y + 3.5 * s,
                            },
                            radiusX: 2.5 * s,
                            radiusY: 2.5 * s,
                        },
                        &br_kn,
                    );
                }
            }
            end_elem_xf_slot(rt, viz_prev);

            // Authentic mid-century satin-brass & inlaid roasted-walnut Hi-Fi nameplate flush along the top deck
            // (u=0.068..0.602, v=0.036..0.154 -> 100% clear of the chrome platter rim AND chrome tonearm turret!)
            if cfg.music_show_title || cfg.music_show_artist {
                let bar_rc = sub_rect(x, y, w, h, 0.068, 0.038, 0.602, 0.154);
                let bar_rr = D2D1_ROUNDED_RECT { rect: bar_rc, radiusX: 3.5 * s, radiusY: 3.5 * s };
                if let Some(br_sh) = solid(rt, rgba_u32(0x000000, 0.34)) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: bar_rc.left, top: bar_rc.top + 1.4 * s, right: bar_rc.right, bottom: bar_rc.bottom + 1.8 * s },
                            radiusX: 3.5 * s,
                            radiusY: 3.5 * s,
                        },
                        &br_sh,
                    );
                }
                if let Some(g_pl) = grad_v(rt, bar_rc.top, bar_rc.bottom, rgba_u32(0x26170E, 0.94), rgba_u32(0x160D08, 0.96)) {
                    rt.FillRoundedRectangle(&bar_rr, &g_pl);
                }
                if let Some(br_rim) = solid(rt, rgba_u32(0xD8B476, 0.56)) {
                    rt.DrawRoundedRectangle(&bar_rr, &br_rim, 0.9 * s, None);
                    // Tiny milled satin-brass Hi-Fi nameplate mounting pins
                    let mid_y = (bar_rc.top + bar_rc.bottom) * 0.5;
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bar_rc.left + 5.0 * s, Y: mid_y }, radiusX: 1.3 * s, radiusY: 1.3 * s }, &br_rim);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bar_rc.right - 5.0 * s, Y: mid_y }, radiusX: 1.3 * s, radiusY: 1.3 * s }, &br_rim);
                }
                let vinyl_title_font = pick_font(&cfg.music_elem_fonts[1], pick_font(&cfg.music_font_title, "Bahnschrift"));
                let vinyl_art_font = pick_font(&cfg.music_elem_fonts[2], pick_font(&cfg.music_font_artist, "Segoe UI"));
                if cfg.music_show_title {
                    let rc = D2D_RECT_F { left: bar_rc.left + 11.0 * s, top: bar_rc.top + 1.0 * s, right: bar_rc.right - 11.0 * s, bottom: bar_rc.top + 14.5 * s };
                    let prev = begin_xf(rt, 1, tr_title, rc, s, &mut boxes_slice);
                    if tr_title.visible {
                        if let (Some(tf), Some(br)) = (
                            make_tf_1line(dw, custom_fonts, vinyl_title_font, 9.8 * m_fs * elem_fs(tr_title) * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            solid(rt, elem_col(tr_title, m_txt(rgba_u32(0xFAF3E3, 0.98)))),
                        ) {
                            draw_txt(rt, title, &tf, rc, &br);
                        }
                    }
                    end_elem_xf_slot(rt, prev);
                }
                if cfg.music_show_artist {
                    let rc = D2D_RECT_F { left: bar_rc.left + 11.0 * s, top: bar_rc.top + 13.0 * s, right: bar_rc.right - 11.0 * s, bottom: bar_rc.bottom - 1.0 * s };
                    let prev = begin_xf(rt, 2, tr_artist, rc, s, &mut boxes_slice);
                    if tr_artist.visible {
                        if let (Some(tf), Some(br)) = (
                            make_tf_1line(dw, custom_fonts, vinyl_art_font, 7.8 * m_fs * elem_fs(tr_artist) * s, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING),
                            solid(rt, elem_col(tr_artist, m_txt(rgba_u32(0xDFBC80, 0.90)))),
                        ) {
                            draw_txt(rt, artist, &tf, rc, &br);
                        }
                    }
                    end_elem_xf_slot(rt, prev);
                }
            }
            draw_controls(rt, &mut boxes_slice, true);
        }

        // --------------------------------------------------------------------
        // B. CLEAR-SHELL POLYCARBONATE CASSETTE DECK + COPPER COILS + LIVE VU!
        // --------------------------------------------------------------------
        KineticMusicVariant::CassetteDeck => {
            if cfg.music_show_plate && tr_card.visible {
                if !draw_plate(rt, KineticPlate::MusicCassetteChassis, card_rc, 1.0) {
                    draw_fallback_chassis(rt, card_rc, 14.0 * s, rgba_u32(0x202632, 0.95), rgba_u32(0x11151E, 0.98), rgba_u32(0xFFFFFF, 0.18), s);
                }
            }

            // Crisp live Track Title, Artist & "SIDE A" printed directly on the REAL blank ivory cassette paper label!
            if cfg.music_show_title {
                let rc = sub_rect(x, y, w, h, 0.175, 0.178, 0.74, 0.255);
                let prev = begin_xf(rt, 1, tr_title, rc, s, &mut boxes_slice);
                if tr_title.visible {
                    if let (Some(tf), Some(br)) = (
                        make_tf_1line(dw, custom_fonts, font_m_title, 12.0 * m_fs * elem_fs(tr_title) * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_title, m_txt(rgba_u32(0x18181B, 0.96)))),
                    ) {
                        draw_txt(rt, title, &tf, rc, &br);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.music_show_artist {
                let rc = sub_rect(x, y, w, h, 0.175, 0.244, 0.74, 0.304);
                let prev = begin_xf(rt, 2, tr_artist, rc, s, &mut boxes_slice);
                if tr_artist.visible {
                    let cass_art_font = pick_font(&cfg.music_elem_fonts[2], pick_font(&cfg.music_font_artist, "Consolas"));
                    if let (Some(tf), Some(br)) = (
                        make_tf_1line(dw, custom_fonts, cass_art_font, 8.8 * m_fs * elem_fs(tr_artist) * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_artist, m_txt(rgba_u32(0x52525B, 0.92)))),
                    ) {
                        draw_txt(rt, artist, &tf, rc, &br);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if let (Some(tf_a), Some(br_a)) = (
                make_tf_1line(dw, custom_fonts, "Consolas", 8.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                solid(rt, rgba_u32(0x18181B, 0.78)),
            ) {
                draw_txt(rt, "SIDE A", &tf_a, sub_rect(x, y, w, h, 0.68, 0.184, 0.838, 0.285), &br_a);
            }

            // Coupled 60 FPS Spinning Spoked Cassette Spools inside exact measured dark wells (`0.3268, 0.4427` & `0.6718, 0.4427`)!
            let spools_rc = sub_rect(x, y, w, h, 0.24, 0.35, 0.76, 0.54);
            let cov_prev = begin_xf(rt, 0, tr_cov, spools_rc, s, &mut boxes_slice);
            if cfg.music_show_cover && tr_cov.visible {
                let sp_y = y + h * 0.448;
                let sp_r = w * 0.058;
                let spin_l = if playing { -t * 2.5 } else { 0.35 };
                let spin_r = if playing { -t * 3.2 } else { 0.95 };
                for (su, ang) in [(0.3268f32, spin_l), (0.6718f32, spin_r)] {
                    let scx = x + w * su;
                    if let Some(br_ring) = solid(rt, rgba_u32(0xF1ECE1, 0.94)) {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: scx, Y: sp_y }, radiusX: sp_r, radiusY: sp_r }, &br_ring, 2.2 * s, None);
                    }
                    if let Some(br_t) = solid(rt, rgba_u32(0xFAF6EE, 0.96)) {
                        for k in 0..6 {
                            let a = ang + k as f32 * (TAU / 6.0);
                            rt.DrawLine(
                                Vector2 { X: scx + a.cos() * (sp_r * 0.45), Y: sp_y + a.sin() * (sp_r * 0.45) },
                                Vector2 { X: scx + a.cos() * (sp_r * 0.96), Y: sp_y + a.sin() * (sp_r * 0.96) },
                                &br_t,
                                2.3 * s,
                                None,
                            );
                        }
                    }
                    if let Some(br_ax) = solid(rt, rgba_u32(0x18181B, 0.96)) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: scx, Y: sp_y }, radiusX: sp_r * 0.36, radiusY: sp_r * 0.36 }, &br_ax);
                    }
                }
            }
            end_elem_xf_slot(rt, cov_prev);

            // Live WASAPI Audio-Reactive Dual Analog Stereo VU Needles inside exact warm backlit amber windows (`y=0.745..0.940`)!
            let vu_all_rc = sub_rect(x, y, w, h, 0.155, 0.745, 0.846, 0.940);
            let viz_prev = begin_xf(rt, 4, tr_viz, vu_all_rc, s, &mut boxes_slice);
            if cfg.music_show_viz && tr_viz.visible {
                let left_e = if playing {
                    (bands[0..6].iter().sum::<f32>() / 6.0 + audio_e * 0.45 + (t * 7.5).sin().abs() * 0.25 * audio_e).clamp(0.08, 0.96)
                } else { 0.08 };
                let right_e = if playing {
                    (bands[6..12].iter().sum::<f32>() / 6.0 + audio_e * 0.42 + (t * 6.3 + 1.1).sin().abs() * 0.25 * audio_e).clamp(0.08, 0.96)
                } else { 0.08 };

                for (u0, u1, lvl, tag) in [(0.172f32, 0.464f32, left_e, "VU L"), (0.536f32, 0.828f32, right_e, "VU R")] {
                    let vrc = sub_rect(x, y, w, h, u0, 0.755, u1, 0.928);
                    let ncx = (vrc.left + vrc.right) * 0.5;
                    let ncy = vrc.bottom + 14.0 * s;
                    let nr = (vrc.bottom - vrc.top) * 1.12;

                    // Crisp dark vintage dB scale ticks + red overload zone on warm cream paper
                    for k in 0..=10 {
                        let u = k as f32 / 10.0;
                        let a = (-132.0 + u * 84.0).to_radians();
                        let col = if u > 0.72 { rgba_u32(0xC83220, 0.95) } else { rgba_u32(0x2E261E, 0.78) };
                        if let Some(br_t) = solid(rt, col) {
                            let len = if k % 2 == 0 { 5.2 * s } else { 3.2 * s };
                            rt.DrawLine(
                                Vector2 { X: ncx + a.cos() * (nr - len), Y: ncy + a.sin() * (nr - len) },
                                Vector2 { X: ncx + a.cos() * nr, Y: ncy + a.sin() * nr },
                                &br_t,
                                if k % 2 == 0 { 1.2 * s } else { 0.85 * s },
                                None,
                            );
                        }
                    }
                    if let (Some(tf_v), Some(br_v)) = (
                        make_tf_1line(dw, custom_fonts, "Consolas", 8.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, rgba_u32(0x403324, 0.78)),
                    ) {
                        draw_txt(rt, tag, &tf_v, D2D_RECT_F { left: vrc.left, top: vrc.bottom - 13.0 * s, right: vrc.right, bottom: vrc.bottom - 2.0 * s }, &br_v);
                    }
                    // Swinging analog VU needle clipped strictly inside glass window
                    let na = (-130.0 + lvl * 80.0).to_radians();
                    with_rounded_clip(rt, vrc, 4.0 * s, |rt| {
                        if let Some(br_n) = solid(rt, rgba_u32(0xB91C1C, 0.96)) {
                            rt.DrawLine(
                                Vector2 { X: ncx, Y: ncy },
                                Vector2 { X: ncx + na.cos() * (nr + 3.0 * s), Y: ncy + na.sin() * (nr + 3.0 * s) },
                                &br_n,
                                1.65 * s,
                                stroke.as_ref(),
                            );
                        }
                    });
                }
            }
            end_elem_xf_slot(rt, viz_prev);
            draw_controls(rt, &mut boxes_slice, false);
        }

        // --------------------------------------------------------------------
        // C. SCULPTED PRISM CRYSTAL AURORA CAPSULE MUSIC BAR
        // --------------------------------------------------------------------
        KineticMusicVariant::AuroraWave => {
            // Layer 1: Live 3-layer iridescent aurora ribbons inside the smooth inner stadium cavity
            let inner_rc = D2D_RECT_F {
                left: x + 15.0 * s,
                top: y + 14.0 * s,
                right: x + w - 15.0 * s,
                bottom: y + h - 14.0 * s,
            };
            let inner_rad = (inner_rc.bottom - inner_rc.top) * 0.49;
            let viz_prev = begin_xf(rt, 4, tr_viz, inner_rc, s, &mut boxes_slice);
            if cfg.music_show_viz && tr_viz.visible {
                draw_aurora_ribbons_interior(rt, inner_rc, inner_rad, accent, audio_e, playing, t, s);
            }
            end_elem_xf_slot(rt, viz_prev);

            // Layer 2: Sculpted Crystal Prism Glass Bezel framing the aurora interior (UNDER crisp foreground UI!)
            if cfg.music_show_plate && tr_card.visible {
                let _ = draw_plate(rt, KineticPlate::MusicAuroraShell, card_rc, 0.72);
            }

            // Layer 3: Floating Iridescent Album Art Squircle + Razor-Sharp Track Info + Frosted Glass Controls ON TOP!
            let art_s = 78.0 * s;
            let ax0 = x + 42.0 * s;
            let ay0 = y + (h - art_s) * 0.5;
            let art_rc = D2D_RECT_F { left: ax0, top: ay0, right: ax0 + art_s, bottom: ay0 + art_s };
            let cov_prev = begin_xf(rt, 0, tr_cov, art_rc, s, &mut boxes_slice);
            if cfg.music_show_cover && tr_cov.visible {
                with_rounded_clip(rt, art_rc, 16.0 * s, |rt| {
                    if let Some(bmp) = cover_bmp {
                        rt.DrawBitmap(bmp, Some(&art_rc), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                    } else if let Some(gl) = grad_lin(rt, ax0, ay0, ax0 + art_s, ay0 + art_s, rgba_u32(0x38BDF8, 0.92), rgba_u32(0xC084FC, 0.92)) {
                        rt.FillRectangle(&art_rc, &gl);
                        if let (Some(tf_n), Some(br_n)) = (
                            make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 30.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, rgba_u32(0xFFFFFF, 0.96)),
                        ) {
                            draw_txt(rt, "♪", &tf_n, art_rc, &br_n);
                        }
                    }
                });
                if let Some(br_r) = solid(rt, rgba_u32(0xFFFFFF, 0.48)) {
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: art_rc, radiusX: 16.0 * s, radiusY: 16.0 * s }, &br_r, 1.2 * s, None);
                }
            }
            end_elem_xf_slot(rt, cov_prev);

            let rx0 = x + 136.0 * s;
            let rx1 = x + w - 38.0 * s;
            if cfg.music_show_title {
                let rc = D2D_RECT_F { left: rx0, top: y + 32.0 * s, right: rx1, bottom: y + 58.0 * s };
                let prev = begin_xf(rt, 1, tr_title, rc, s, &mut boxes_slice);
                if tr_title.visible {
                    if let (Some(tf), Some(br)) = (
                        make_tf_1line(dw, custom_fonts, font_m_title, 15.0 * m_fs * elem_fs(tr_title) * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_title, m_txt(rgba_u32(0xFFFFFF, 0.99)))),
                    ) {
                        draw_txt(rt, title, &tf, rc, &br);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.music_show_artist {
                let rc = D2D_RECT_F { left: rx0, top: y + 58.0 * s, right: rx1, bottom: y + 78.0 * s };
                let prev = begin_xf(rt, 2, tr_artist, rc, s, &mut boxes_slice);
                if tr_artist.visible {
                    if let (Some(tf), Some(br)) = (
                        make_tf_1line(dw, custom_fonts, font_m_artist, 11.0 * m_fs * elem_fs(tr_artist) * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_artist, m_txt(rgba_u32(0xE2E8F0, 0.92)))),
                    ) {
                        draw_txt(rt, artist, &tf, rc, &br);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            draw_controls(rt, &mut boxes_slice, false);
        }
    }

    end_elem_xf_slot(rt, card_prev);
}

// ============================================================================
// 7. CORE WIDGET 3 — LIVING KINETIC SYSTEM VITALS (BOROSILICATE / COCKPIT / CORE)
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_kinetic_vitals(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    variant: KineticVitalsVariant,
    cpu_pct: f32,
    gpu_pct: f32,
    ram_pct: f32,
    temp_c: f32,
    hovered: WidgetHitZone,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
    fx_viz: Option<&VizSnapshot>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 6];
    }
    let (lw, lh) = variant.logical_size(cfg.vitals_show_buttons);
    let w = lw * s;
    let h = lh * s;
    let t = kinetic_time_secs(cfg.widgets_live_material, fx_viz);
    let stroke = round_stroke(rt);

    let tr_cpu = cfg.vitals_elem_transforms[0];
    let tr_ram = cfg.vitals_elem_transforms[1];
    let tr_card = cfg.vitals_elem_transforms[5];

    let card_rc = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let card_prev = begin_xf(rt, 5, tr_card, card_rc, s, &mut boxes_slice);

    let v_fs = (cfg.vitals_font_scale_pct as f32 / 100.0).clamp(0.75, 1.35);
    let v_lbl_font = pick_font(&cfg.vitals_font_lbl, "Segoe UI");
    let v_mono_font = pick_font(&cfg.vitals_font_lbl, "Consolas");
    let _wp_guard = bind_kinetic_wp_tint(cfg.vitals_match_wallpaper, cfg);
    let v_acc = resolve_kinetic_accent(
        cfg.vitals_match_wallpaper,
        cfg.vitals_use_custom_color,
        cfg.vitals_accent_rgb,
        variant.accent_rgb(),
        cfg,
    );
    let v_txt = |fallback: D2D1_COLOR_F| {
        resolve_kinetic_text(cfg.vitals_match_wallpaper, cfg.vitals_use_custom_color, cfg.vitals_text_rgb, fallback)
    };
    let custom_v_acc = cfg.vitals_match_wallpaper || cfg.vitals_use_custom_color;

    match variant {
        // --------------------------------------------------------------------
        // A. CHAMFERED BRUSHED-ALUMINUM BOROSILICATE LAB VITALS TANKS
        // --------------------------------------------------------------------
        KineticVitalsVariant::LiquidTank => {
            if cfg.vitals_show_plate && tr_card.visible {
                if !draw_plate(rt, KineticPlate::VitalsLabTanks, card_rc, 1.0) {
                    draw_fallback_chassis(rt, card_rc, 14.0 * s, rgba_u32(0xCBD5E1, 0.96), rgba_u32(0x94A3B8, 0.98), rgba_u32(0xFFFFFF, 0.30), s);
                }
            }
            let cpu_top = if custom_v_acc { v_acc } else { rgba_u32(0x38BDF8, 0.94) };
            let cpu_bot = D2D1_COLOR_F { r: cpu_top.r * 0.62, g: cpu_top.g * 0.68, b: cpu_top.b * 0.78, a: 0.98 };
            for (slot, show, tr, u0, u1, val, top_lbl, c0, c1, ph) in [
                (0usize, cfg.vitals_show_cpu, tr_cpu, 0.140f32, 0.356f32, cpu_pct, format!("CPU {:.0}°C", temp_c), cpu_top, cpu_bot, 0.0f32),
                (1usize, cfg.vitals_show_ram, tr_ram, 0.484f32, 0.702f32, ram_pct, "RAM".to_string(), rgba_u32(0x34D399, 0.94), rgba_u32(0x059669, 0.98), 2.2f32),
            ] {
                if !show { continue; }
                let vrc = sub_rect(x, y, w, h, u0, 0.228, u1, 0.752);
                let prev = begin_xf(rt, slot, tr, vrc, s, &mut boxes_slice);
                if tr.visible {
                    draw_borosilicate_fluid_fill(rt, vrc, 6.0 * s, val, elem_col(tr, c0), c1, t, ph, s, true);
                    if let (Some(tf_l), Some(br_l)) = (
                        make_tf_1line(dw, custom_fonts, v_lbl_font, 9.6 * v_fs * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, v_txt(rgba_u32(0xF8FAFC, 0.94))),
                    ) {
                        draw_txt(rt, &top_lbl, &tf_l, D2D_RECT_F { left: vrc.left, top: vrc.top + 5.0 * s, right: vrc.right, bottom: vrc.top + 22.0 * s }, &br_l);
                    }
                    if let (Some(tf_v), Some(br_v)) = (
                        make_tf_1line(dw, custom_fonts, pick_font(&cfg.vitals_elem_fonts[slot], "Segoe UI Variable Display"), 16.5 * v_fs * elem_fs(tr) * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, v_txt(rgba_u32(0xFFFFFF, 0.98))),
                    ) {
                        draw_txt(rt, &format!("{:.0}%", val), &tf_v, D2D_RECT_F { left: vrc.left, top: vrc.bottom - 28.0 * s, right: vrc.right, bottom: vrc.bottom - 5.0 * s }, &br_v);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.vitals_show_buttons {
                for (hz, cy_f, glyph) in [
                    (WidgetHitZone::VitalsShutdown, 0.365f32, "⏻"),
                    (WidgetHitZone::VitalsSleep, 0.655f32, "☾"),
                ] {
                    let bx = x + w * 0.858;
                    let by = y + h * cy_f;
                    let is_h = hovered == hz;
                    if is_h {
                        if let Some(br_h) = solid(rt, D2D1_COLOR_F { a: 0.72, ..v_acc }) {
                            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by }, radiusX: 16.5 * s, radiusY: 16.5 * s }, &br_h, 2.2 * s, None);
                        }
                    }
                    if let (Some(tf_i), Some(br_i)) = (
                        make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 11.5 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, if is_h { v_acc } else { rgba_u32(0x334155, 0.78) }),
                    ) {
                        draw_txt(rt, glyph, &tf_i, D2D_RECT_F { left: bx - 14.0 * s, top: by - 14.0 * s, right: bx + 14.0 * s, bottom: by + 14.0 * s }, &br_i);
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // B. RECESSED GUNMETAL CHRONOMETER COCKPIT POD
        // --------------------------------------------------------------------
        KineticVitalsVariant::Tachometer => {
            if cfg.vitals_show_plate && tr_card.visible {
                if !draw_plate(rt, KineticPlate::VitalsCockpitCluster, card_rc, 1.0) {
                    draw_fallback_chassis(rt, card_rc, 16.0 * s, rgba_u32(0x2D323A, 0.98), rgba_u32(0x181B20, 0.98), rgba_u32(0xFFFFFF, 0.16), s);
                }
            }
            for (slot, show, tr, cu, val, lbl, ph) in [
                (0usize, cfg.vitals_show_cpu, tr_cpu, 0.2698f32, cpu_pct, "CPU", 0.0f32),
                (1usize, cfg.vitals_show_ram, tr_ram, 0.7281f32, ram_pct, "RAM", 1.7f32),
            ] {
                if !show { continue; }
                let cx = x + w * cu;
                let cy = y + h * 0.4621;
                let r = w * 0.137;
                let drc = D2D_RECT_F { left: cx - r, top: cy - r, right: cx + r, bottom: cy + r };
                let prev = begin_xf(rt, slot, tr, drc, s, &mut boxes_slice);
                if tr.visible {
                    draw_cockpit_needle(rt, cx, cy, r, val, t, ph, s, stroke.as_ref());
                    if let (Some(tf_v), Some(br_v)) = (
                        make_tf_1line(dw, custom_fonts, v_mono_font, 8.0 * v_fs * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr, v_txt(rgba_u32(0xE2E8F0, 0.92)))),
                    ) {
                        draw_txt(rt, &format!("{} {:.0}%", lbl, val), &tf_v, D2D_RECT_F { left: cx - r * 0.56, top: cy + r * 0.44, right: cx + r * 0.56, bottom: cy + r * 0.78 }, &br_v);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.vitals_show_bars {
                let gpu_rc = sub_rect(x, y, w, h, 0.162, 0.800, 0.840, 0.888);
                let trace_col = if custom_v_acc { v_acc } else { rgba_u32(0x34D399, 0.96) };
                if let (Some(tf_g), Some(br_g)) = (
                    make_tf_1line(dw, custom_fonts, v_mono_font, 8.5 * v_fs * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                    solid(rt, trace_col),
                ) {
                    draw_txt(rt, &format!("GPU {:.0}%", gpu_pct), &tf_g, D2D_RECT_F { left: gpu_rc.left + 4.0 * s, top: gpu_rc.top, right: gpu_rc.left + 62.0 * s, bottom: gpu_rc.bottom }, &br_g);
                }
                let wave_rc = D2D_RECT_F { left: gpu_rc.left + 60.0 * s, top: gpu_rc.top, right: gpu_rc.right - 3.0 * s, bottom: gpu_rc.bottom };
                draw_phosphor_trace(rt, wave_rc, gpu_pct / 100.0, trace_col, t, 0.5, s, stroke.as_ref());
            }
        }

        // --------------------------------------------------------------------
        // C. CUTAWAY DARK TITANIUM PLASMA & DUAL-BEAM TELEMETRY CORE
        // --------------------------------------------------------------------
        KineticVitalsVariant::Oscilloscope => {
            if cfg.vitals_show_plate && tr_card.visible {
                if !draw_plate(rt, KineticPlate::PowerPlasmaCore, card_rc, 1.0) {
                    draw_fallback_chassis(rt, card_rc, 14.0 * s, rgba_u32(0x262B32, 0.98), rgba_u32(0x16191F, 0.98), rgba_u32(0x22C55E, 0.30), s);
                }
            }
            let scope_col = if custom_v_acc { v_acc } else { rgba_u32(0x34D399, 0.96) };
            if cfg.vitals_show_bars {
                let scope_rc = sub_rect(x, y, w, h, 0.158, 0.186, 0.560, 0.486);
                if cfg.vitals_show_cpu {
                    draw_phosphor_trace(rt, scope_rc, cpu_pct / 100.0, scope_col, t, 0.0, s, stroke.as_ref());
                }
                if cfg.vitals_show_ram {
                    draw_phosphor_trace(rt, scope_rc, ram_pct / 100.0, rgba_u32(0x38BDF8, 0.92), t, 2.3, s, stroke.as_ref());
                }
            }
            if cfg.vitals_show_cpu {
                let rc = sub_rect(x, y, w, h, 0.14, 0.59, 0.60, 0.72);
                let prev = begin_xf(rt, 0, tr_cpu, rc, s, &mut boxes_slice);
                if tr_cpu.visible {
                    if let (Some(tf_h), Some(br_h)) = (
                        make_tf_1line(dw, custom_fonts, v_mono_font, 11.2 * v_fs * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_cpu, scope_col)),
                    ) {
                        draw_txt(rt, &format!("CPU {:2.0}%  •  {:2.0}°C", cpu_pct, temp_c), &tf_h, rc, &br_h);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.vitals_show_ram {
                let rc = sub_rect(x, y, w, h, 0.14, 0.72, 0.60, 0.85);
                let prev = begin_xf(rt, 1, tr_ram, rc, s, &mut boxes_slice);
                if tr_ram.visible {
                    if let (Some(tf_r), Some(br_r)) = (
                        make_tf_1line(dw, custom_fonts, v_mono_font, 11.2 * v_fs * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, elem_col(tr_ram, v_txt(rgba_u32(0x38BDF8, 0.96)))),
                    ) {
                        draw_txt(rt, &format!("RAM {:2.0}%  •  GPU {:2.0}%", ram_pct, gpu_pct), &tf_r, rc, &br_r);
                    }
                }
                end_elem_xf_slot(rt, prev);
            }
            if cfg.vitals_show_cpu {
                let v0 = sub_rect(x, y, w, h, 0.686, 0.192, 0.776, 0.752);
                let v0_bot = D2D1_COLOR_F { r: scope_col.r * 0.55, g: scope_col.g * 0.65, b: scope_col.b * 0.60, a: 0.98 };
                draw_borosilicate_fluid_fill(rt, v0, 4.0 * s, cpu_pct, scope_col, v0_bot, t, 0.0, s, false);
            }
            if cfg.vitals_show_ram {
                let v1 = sub_rect(x, y, w, h, 0.818, 0.192, 0.910, 0.752);
                draw_borosilicate_fluid_fill(rt, v1, 4.0 * s, ram_pct, rgba_u32(0x38BDF8, 0.94), rgba_u32(0x0284C7, 0.98), t, 2.0, s, false);
            }
            if let (Some(tf_b), Some(br_b)) = (
                make_tf_1line(dw, custom_fonts, v_mono_font, 8.5 * v_fs * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                solid(rt, v_txt(rgba_u32(0xE2E8F0, 0.88))),
            ) {
                if cfg.vitals_show_cpu {
                    draw_txt(rt, "CPU", &tf_b, sub_rect(x, y, w, h, 0.66, 0.81, 0.80, 0.92), &br_b);
                }
                if cfg.vitals_show_ram {
                    draw_txt(rt, "RAM", &tf_b, sub_rect(x, y, w, h, 0.80, 0.81, 0.93, 0.92), &br_b);
                }
            }
        }
    }

    end_elem_xf_slot(rt, card_prev);
}

// ============================================================================
// 8. CORE WIDGET 4 — LIVING KINETIC CONTROL CENTER (TACTILE CERAMIC CONSOLE!)
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_kinetic_cc(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    cfg: &AppConfig,
    variant: KineticCcVariant,
    cc: &CcSnapshot,
    scroll_y: f32,
    hovered: WidgetHitZone,
    bright_t_override: Option<f32>,
    vol_t_override: Option<(f32, bool)>,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
    fx_viz: Option<&VizSnapshot>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 6];
    }
    let w = 388.0 * s;
    let h = 298.0 * s;
    let t = kinetic_time_secs(cfg.widgets_live_material, fx_viz);

    let tr_tiles = cfg.cc_elem_transforms[0];
    let tr_card = cfg.cc_elem_transforms[5];
    let card_rc = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let card_prev = begin_xf(rt, 5, tr_card, card_rc, s, &mut boxes_slice);

    let _wp_guard = bind_kinetic_wp_tint(cfg.cc_match_wallpaper, cfg);
    let ceramic = variant == KineticCcVariant::BentoCockpit;
    let accent = resolve_kinetic_accent(
        cfg.cc_match_wallpaper,
        cfg.cc_use_custom_color,
        cfg.cc_accent_rgb,
        if ceramic { 0xE06238 } else { 0x38BDF8 },
        cfg,
    );
    let cc_txt = |fallback: D2D1_COLOR_F| {
        resolve_kinetic_text(cfg.cc_match_wallpaper, cfg.cc_use_custom_color, cfg.cc_text_rgb, fallback)
    };
    let cc_fs = (cfg.cc_font_scale_pct as f32 / 100.0).clamp(0.75, 1.35);
    let font_cc_lbl = pick_font(&cfg.cc_elem_fonts[0], pick_font(&cfg.cc_font_label, "Segoe UI"));
    let font_cc_val = pick_font(&cfg.cc_elem_fonts[1], pick_font(&cfg.cc_font_val, "Consolas"));

    let _ = scroll_y; // Kinetic Control Center is a fixed 6-switch cockpit — never scroll tiles off-card!
    if cfg.cc_show_plate && tr_card.visible {
        if ceramic {
            // Warm Dieter Rams Matte Cream Stoneware Console Shell with subtle recessed bezel border & seam
            let rr = D2D1_ROUNDED_RECT { rect: card_rc, radiusX: 20.0 * s, radiusY: 20.0 * s };
            let (st_top, st_bot, st_in) = if let Some(wp) = active_kinetic_wp_tint() {
                (
                    blend_d2d_with_rgb(rgba_u32(0xF0EAD8, 0.99), wp.accent_light, 0.26),
                    blend_d2d_with_rgb(rgba_u32(0xDDD4BE, 0.99), wp.accent_light, 0.30),
                    blend_d2d_with_rgb(rgba_u32(0xB8AF9B, 0.65), wp.accent, 0.45),
                )
            } else {
                (rgba_u32(0xF0EAD8, 0.99), rgba_u32(0xDDD4BE, 0.99), rgba_u32(0xB8AF9B, 0.65))
            };
            if let Some(g) = grad_v(rt, y, y + h, st_top, st_bot) {
                rt.FillRoundedRectangle(&rr, &g);
            }
            if let Some(br_in) = solid(rt, st_in) {
                let inner_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + 7.0 * s, top: y + 7.0 * s, right: x + w - 7.0 * s, bottom: y + h - 7.0 * s },
                    radiusX: 14.0 * s,
                    radiusY: 14.0 * s,
                };
                rt.DrawRoundedRectangle(&inner_rr, &br_in, 1.1 * s, None);
                // Recessed stoneware divider groove between rocker switches & faders
                rt.DrawLine(Vector2 { X: x + 14.0 * s, Y: y + 192.5 * s }, Vector2 { X: x + w - 14.0 * s, Y: y + 192.5 * s }, &br_in, 1.0 * s, None);
            }
            if let Some(br_hi) = solid(rt, rgba_u32(0xFFFFFF, 0.72)) {
                rt.DrawLine(Vector2 { X: x + 14.0 * s, Y: y + 193.7 * s }, Vector2 { X: x + w - 14.0 * s, Y: y + 193.7 * s }, &br_hi, 1.0 * s, None);
                rt.DrawRoundedRectangle(&rr, &br_hi, 1.2 * s, None);
            }
        } else {
            draw_aurora_ribbons_interior(rt, card_rc, 22.0 * s, accent, 0.45, true, t, s);
            if let Some(br_rim) = solid(rt, rgba_u32(0xFFFFFF, 0.28)) {
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: card_rc, radiusX: 22.0 * s, radiusY: 22.0 * s }, &br_rim, 1.4 * s, None);
            }
        }
    }

    // 6 Interactive Clickable Hardware Rocker Switches — strictly contained inside card_rc (zero top clipping!)
    let tiles_rc = D2D_RECT_F { left: x + 10.0 * s, top: y + 10.0 * s, right: x + w - 10.0 * s, bottom: y + 189.0 * s };
    let tiles_prev = begin_xf(rt, 0, tr_tiles, tiles_rc, s, &mut boxes_slice);
    if cfg.cc_show_tiles && tr_tiles.visible {
        rt.PushAxisAlignedClip(&tiles_rc, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let tile_specs = [
            (0usize, "Wi-Fi", cc.wifi_on),
            (1, "Bluetooth", cc.bt_on),
            (2, "Airplane", cc.air_on),
            (3, "Night", cc.night_on),
            (4, "Saver", cc.saver_on),
            (5, "Hotspot", cc.hot_on),
        ];
        let col_xs = [16.0f32, 138.0, 260.0];
        let row_ys = [14.0f32, 102.0];
        let tw = 112.0 * s;
        let th = 82.0 * s;
        for (idx, lbl, snap_on) in tile_specs {
            let col = idx % 3;
            let row = idx / 3;
            let tx = x + col_xs[col] * s;
            let ty = y + row_ys[row] * s;
            let hov = matches!(hovered, WidgetHitZone::CcTile(hi, _) if hi == idx);
            let pressed = is_zone_pressed(WidgetHitZone::CcTile(idx, false))
                || is_zone_pressed(WidgetHitZone::CcTile(idx, true));
            let anim = kinetic_cc_switch_anim_state(idx);
            let on = anim.map(|(opt_on, _)| opt_on).unwrap_or(snap_on);
            // Mechanical snap impulse (peaks mid-throw around t=0.35 and settles cleanly to 0 at t=1.0)
            let snap_k = anim
                .map(|(_, p)| {
                    if p < 1.0 {
                        (p * PI).sin() * (1.0 - p * 0.45)
                    } else {
                        0.0
                    }
                })
                .unwrap_or(0.0);
            let flash_k = anim
                .map(|(_, p)| if p < 0.75 { 1.0 - p / 0.75 } else { 0.0 })
                .unwrap_or(0.0);

            if ceramic {
                // Molded stoneware switch recess pocket + physically depressing 3D Rocker Switch!
                let sw_w = 50.0 * s;
                let sw_h = 62.0 * s;
                let base_rc = D2D_RECT_F {
                    left: tx + (tw - sw_w) * 0.5,
                    top: ty + 1.0 * s,
                    right: tx + (tw + sw_w) * 0.5,
                    bottom: ty + 1.0 * s + sw_h,
                };
                // Recessed housing well shadow so the rocker visibly sits inside the ceramic panel
                let well_rc = D2D_RECT_F {
                    left: base_rc.left - 2.0 * s,
                    top: base_rc.top - 1.5 * s,
                    right: base_rc.right + 2.0 * s,
                    bottom: base_rc.bottom + 2.5 * s,
                };
                if let Some(br_well) = solid(rt, rgba_u32(0x302920, if pressed { 0.34 } else { 0.22 })) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: well_rc, radiusX: 9.0 * s, radiusY: 9.0 * s }, &br_well);
                }
                if let Some(br_lip) = solid(rt, rgba_u32(0xFFFDF8, 0.75)) {
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: well_rc, radiusX: 9.0 * s, radiusY: 9.0 * s }, &br_lip, 1.0 * s, None);
                }

                // Physical thumb press & mechanical pivot travel!
                let depress_px = (if pressed { 2.8 } else { 0.0 } + snap_k * 2.2) * s;
                let inset_x = (if pressed { 1.6 } else { 0.0 } + snap_k * 1.1) * s;
                let inset_y = (if pressed { 1.8 } else { 0.0 } + snap_k * 1.5) * s;
                let sw_rc = D2D_RECT_F {
                    left: base_rc.left + inset_x,
                    top: base_rc.top + depress_px + inset_y * 0.35,
                    right: base_rc.right - inset_x,
                    bottom: base_rc.bottom + depress_px * 0.55 - inset_y * 0.45,
                };
                // Directional underside cast shadow shrinks sharply when depressed into the well
                if !pressed {
                    let sh_rc = D2D_RECT_F {
                        left: sw_rc.left + 1.0 * s,
                        top: sw_rc.top + 3.0 * s,
                        right: sw_rc.right + 1.0 * s,
                        bottom: sw_rc.bottom + 3.6 * s,
                    };
                    if let Some(br_sh) = solid(rt, rgba_u32(0x1E1812, 0.24)) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sh_rc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_sh);
                    }
                }

                let drawn = draw_plate(
                    rt,
                    if on { KineticPlate::CcSwitchOn } else { KineticPlate::CcSwitchOff },
                    sw_rc,
                    1.0,
                );
                if !drawn {
                    if let Some(br_f) = solid(rt, if on { accent } else { rgba_u32(0xE8E1CF, 1.0) }) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sw_rc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_f);
                    }
                }
                // Tactile press-down shadow glaze (thumb shading + recessed bevel compression)
                if pressed || snap_k > 0.04 {
                    let shade_a = (if pressed { 0.20 } else { 0.0 } + snap_k * 0.14).min(0.30);
                    if let Some(br_p) = solid(rt, rgba_u32(0x140E08, shade_a)) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sw_rc, radiusX: 7.5 * s, radiusY: 7.5 * s }, &br_p);
                    }
                }
                // Warm LED ignition bloom when switched ON (intensifies briefly on click snap!)
                if on {
                    let led_x = (sw_rc.left + sw_rc.right) * 0.5;
                    let led_y = sw_rc.top + (sw_rc.bottom - sw_rc.top) * 0.30;
                    let halo_r = (8.5 + flash_k * 6.0) * s;
                    if let Some(rg) = grad_rad(
                        rt,
                        led_x,
                        led_y,
                        halo_r,
                        halo_r,
                        rgba_u32(0xFFB347, 0.42 + flash_k * 0.36),
                        rgba_u32(0xE06238, 0.0),
                    ) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: led_x, Y: led_y }, radiusX: halo_r, radiusY: halo_r }, &rg);
                    }
                }
                if pressed || hov || flash_k > 0.05 {
                    let rim_col = if pressed {
                        rgba_u32(0xD94E26, 0.92)
                    } else if flash_k > 0.05 {
                        rgba_u32(0xF59E0B, 0.72 * flash_k + 0.25)
                    } else {
                        rgba_u32(0xE06238, 0.58)
                    };
                    if let Some(br_h) = solid(rt, rim_col) {
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sw_rc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_h, if pressed { 2.0 * s } else { 1.6 * s }, None);
                    }
                }
                if cfg.cc_show_labels {
                    if let (Some(tf_l), Some(br_l)) = (
                        make_tf_1line(dw, custom_fonts, font_cc_lbl, 9.8 * cc_fs * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_tiles, if pressed || on { rgba_u32(0x1E1A15, 0.98) } else { cc_txt(rgba_u32(0x3C362E, 0.90)) })),
                    ) {
                        draw_txt(rt, lbl, &tf_l, D2D_RECT_F { left: tx, top: ty + 64.5 * s, right: tx + tw, bottom: ty + th }, &br_l);
                    }
                }
            } else {
                // Prism Glass Console — 3D tactile frosted-glass hardware keycaps with real travel skirt!
                let base_depth = 3.4 * s;
                let travel = (if pressed { 2.8 } else { 0.0 } + snap_k * 2.0).min(3.0) * s;
                let cap_inset = (if pressed { 1.0 } else { 0.0 } + snap_k * 0.7) * s;
                // Bottom recessed plinth skirt (physically compresses as keycap presses down!)
                let skirt_rc = D2D_RECT_F {
                    left: tx + cap_inset,
                    top: ty + base_depth,
                    right: tx + tw - cap_inset,
                    bottom: ty + th,
                };
                let skirt_rr = D2D1_ROUNDED_RECT { rect: skirt_rc, radiusX: 14.0 * s, radiusY: 14.0 * s };
                if let Some(br_sk) = solid(
                    rt,
                    if on {
                        D2D1_COLOR_F { r: accent.r * 0.45, g: accent.g * 0.45, b: accent.b * 0.55, a: 0.78 }
                    } else {
                        rgba_u32(0x060912, 0.56)
                    },
                ) {
                    rt.FillRoundedRectangle(&skirt_rr, &br_sk);
                }

                // Elevated tactile keycap face that physically sinks down on click!
                let trc = D2D_RECT_F {
                    left: tx + cap_inset,
                    top: ty + travel,
                    right: tx + tw - cap_inset,
                    bottom: ty + th - base_depth + travel,
                };
                let trr = D2D1_ROUNDED_RECT { rect: trc, radiusX: 14.0 * s, radiusY: 14.0 * s };
                let breath = 0.88 + 0.12 * (t * 2.4).sin();
                let top_col = if on {
                    D2D1_COLOR_F {
                        r: (accent.r + 0.14).min(1.0),
                        g: (accent.g + 0.14).min(1.0),
                        b: (accent.b + 0.14).min(1.0),
                        a: (0.80 * breath + flash_k * 0.16).min(0.96),
                    }
                } else if pressed {
                    rgba_u32(0xFFFFFF, 0.22)
                } else if hov {
                    rgba_u32(0xFFFFFF, 0.18)
                } else {
                    rgba_u32(0xFFFFFF, 0.11)
                };
                let bot_col = if on {
                    D2D1_COLOR_F { r: accent.r * 0.72, g: accent.g * 0.72, b: accent.b * 0.82, a: 0.74 * breath }
                } else if pressed {
                    rgba_u32(0x0B1220, 0.48)
                } else {
                    rgba_u32(0x0D1526, 0.34)
                };
                if let Some(g) = grad_v(rt, trc.top, trc.bottom, top_col, bot_col) {
                    rt.FillRoundedRectangle(&trr, &g);
                }
                // Crisp top glass specular highlight edge (dims when pressed inward)
                if !pressed {
                    if let Some(br_sp) = solid(rt, rgba_u32(0xFFFFFF, if on { 0.42 } else { 0.22 })) {
                        rt.DrawLine(
                            Vector2 { X: trc.left + 12.0 * s, Y: trc.top + 1.0 * s },
                            Vector2 { X: trc.right - 12.0 * s, Y: trc.top + 1.0 * s },
                            &br_sp,
                            1.1 * s,
                            None,
                        );
                    }
                }
                if let Some(br_r) = solid(
                    rt,
                    rgba_u32(0xFFFFFF, if pressed { 0.70 } else if on || hov { 0.48 } else { 0.20 }),
                ) {
                    rt.DrawRoundedRectangle(&trr, &br_r, if pressed { 1.5 * s } else { 1.0 * s }, None);
                }

                // Glowing hardware indicator LED dot in top-right corner
                let led_pt = Vector2 { X: trc.right - 12.0 * s, Y: trc.top + 11.0 * s };
                if on {
                    if let Some(rg) = grad_rad(rt, led_pt.X, led_pt.Y, 7.0 * s, 7.0 * s, rgba_u32(0xFFFFFF, 0.65 + flash_k * 0.30), rgba_u32(0xFFFFFF, 0.0)) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: led_pt, radiusX: 7.0 * s, radiusY: 7.0 * s }, &rg);
                    }
                }
                if let Some(br_led) = solid(rt, if on { rgba_u32(0xFFFFFF, 0.96) } else { rgba_u32(0xFFFFFF, 0.22) }) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: led_pt, radiusX: 2.5 * s, radiusY: 2.5 * s }, &br_led);
                }

                // Crisp pure-Direct2D vector icon + label (zero emoji fallback boxes!)
                let draw_cc_vec_icon = |icx: f32, icy: f32, isz: f32, br_i: &ID2D1SolidColorBrush| {
                    let sw_i = 1.65 * s;
                    match idx {
                        0 => {
                            // Wi-Fi: dot + 3 concentric upper arcs
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icx, Y: icy + isz * 0.38 }, radiusX: 1.6 * s, radiusY: 1.6 * s }, br_i);
                            for k in 1..=3 {
                                let rad = isz * (0.28 * k as f32);
                                let segs = 12usize;
                                let a0 = -2.356f32; // -135 deg
                                let a1 = -0.785f32; // -45 deg
                                for j in 0..segs {
                                    let t0 = a0 + (a1 - a0) * (j as f32 / segs as f32);
                                    let t1 = a0 + (a1 - a0) * ((j + 1) as f32 / segs as f32);
                                    rt.DrawLine(
                                        Vector2 { X: icx + t0.cos() * rad, Y: icy + isz * 0.36 + t0.sin() * rad },
                                        Vector2 { X: icx + t1.cos() * rad, Y: icy + isz * 0.36 + t1.sin() * rad },
                                        br_i,
                                        sw_i,
                                        None,
                                    );
                                }
                            }
                        }
                        1 => {
                            // Bluetooth geometric rune
                            let r = isz * 0.56;
                            let pts = [
                                Vector2 { X: icx - r * 0.48, Y: icy - r * 0.36 },
                                Vector2 { X: icx + r * 0.48, Y: icy + r * 0.36 },
                                Vector2 { X: icx, Y: icy + r * 0.78 },
                                Vector2 { X: icx, Y: icy - r * 0.78 },
                                Vector2 { X: icx + r * 0.48, Y: icy - r * 0.36 },
                                Vector2 { X: icx - r * 0.48, Y: icy + r * 0.36 },
                            ];
                            for w2 in pts.windows(2) {
                                rt.DrawLine(w2[0], w2[1], br_i, sw_i, None);
                            }
                        }
                        2 => {
                            // Airplane crisp silhouette lines
                            let r = isz * 0.55;
                            rt.DrawLine(Vector2 { X: icx, Y: icy - r * 0.85 }, Vector2 { X: icx, Y: icy + r * 0.80 }, br_i, 2.0 * s, None);
                            rt.DrawLine(Vector2 { X: icx - r * 0.82, Y: icy + r * 0.08 }, Vector2 { X: icx, Y: icy - r * 0.30 }, br_i, 2.0 * s, None);
                            rt.DrawLine(Vector2 { X: icx + r * 0.82, Y: icy + r * 0.08 }, Vector2 { X: icx, Y: icy - r * 0.30 }, br_i, 2.0 * s, None);
                            rt.DrawLine(Vector2 { X: icx - r * 0.38, Y: icy + r * 0.68 }, Vector2 { X: icx + r * 0.38, Y: icy + r * 0.68 }, br_i, 1.5 * s, None);
                        }
                        3 => {
                            // Night Light crescent moon + star dot
                            let r = isz * 0.48;
                            let segs = 18usize;
                            let a0 = 0.55f32;
                            let a1 = 4.55f32;
                            for j in 0..segs {
                                let t0 = a0 + (a1 - a0) * (j as f32 / segs as f32);
                                let t1 = a0 + (a1 - a0) * ((j + 1) as f32 / segs as f32);
                                rt.DrawLine(
                                    Vector2 { X: icx + t0.cos() * r, Y: icy + t0.sin() * r },
                                    Vector2 { X: icx + t1.cos() * r, Y: icy + t1.sin() * r },
                                    br_i,
                                    2.1 * s,
                                    None,
                                );
                            }
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icx + r * 0.62, Y: icy - r * 0.55 }, radiusX: 1.5 * s, radiusY: 1.5 * s }, br_i);
                        }
                        4 => {
                            // Energy Saver lightning bolt
                            let r = isz * 0.56;
                            let pts = [
                                Vector2 { X: icx + r * 0.16, Y: icy - r * 0.82 },
                                Vector2 { X: icx - r * 0.44, Y: icy + r * 0.06 },
                                Vector2 { X: icx + r * 0.06, Y: icy + r * 0.06 },
                                Vector2 { X: icx - r * 0.16, Y: icy + r * 0.82 },
                                Vector2 { X: icx + r * 0.46, Y: icy - r * 0.06 },
                                Vector2 { X: icx - r * 0.04, Y: icy - r * 0.06 },
                                Vector2 { X: icx + r * 0.16, Y: icy - r * 0.82 },
                            ];
                            for w2 in pts.windows(2) {
                                rt.DrawLine(w2[0], w2[1], br_i, sw_i, None);
                            }
                        }
                        _ => {
                            // Mobile Hotspot broadcast rings + transmitter core
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: icx, Y: icy }, radiusX: 2.2 * s, radiusY: 2.2 * s }, br_i);
                            for k in 1..=2 {
                                let r = isz * (0.30 * k as f32);
                                for (a0, a1) in [(-0.85f32, 0.85f32), (2.29f32, 3.99f32)] {
                                    let segs = 10usize;
                                    for j in 0..segs {
                                        let t0 = a0 + (a1 - a0) * (j as f32 / segs as f32);
                                        let t1 = a0 + (a1 - a0) * ((j + 1) as f32 / segs as f32);
                                        rt.DrawLine(
                                            Vector2 { X: icx + t0.cos() * r, Y: icy + t0.sin() * r },
                                            Vector2 { X: icx + t1.cos() * r, Y: icy + t1.sin() * r },
                                            br_i,
                                            1.55 * s,
                                            None,
                                        );
                                    }
                                }
                            }
                        }
                    }
                };
                if cfg.cc_show_labels {
                    if let Some(br_s) = solid(rt, elem_col(tr_tiles, cc_txt(rgba_u32(0xFFFFFF, if on { 0.99 } else { 0.86 })))) {
                        draw_cc_vec_icon((trc.left + trc.right) * 0.5, trc.top + 27.5 * s, 14.5 * s, &br_s);
                    }
                    let lbl_rc = D2D_RECT_F { left: trc.left + 4.0 * s, top: trc.top + 46.0 * s, right: trc.right - 4.0 * s, bottom: trc.bottom - 6.0 * s };
                    if let (Some(tf_l), Some(br_l)) = (
                        make_tf_1line(dw, custom_fonts, font_cc_lbl, 10.4 * cc_fs * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, elem_col(tr_tiles, cc_txt(rgba_u32(0xFFFFFF, if on { 0.98 } else { 0.88 })))),
                    ) {
                        draw_txt(rt, lbl, &tf_l, lbl_rc, &br_l);
                    }
                } else if let Some(br_s) = solid(rt, elem_col(tr_tiles, cc_txt(rgba_u32(0xFFFFFF, 0.96)))) {
                    draw_cc_vec_icon((trc.left + trc.right) * 0.5, (trc.top + trc.bottom) * 0.5, 18.0 * s, &br_s);
                }
            }
        }
        rt.PopAxisAlignedClip();
    }
    end_elem_xf_slot(rt, tiles_prev);

    // Brightness & Volume Sliders — balanced margins (205..239 & 247..281) aligned 1:1 with hit_test!
    let bright_v = bright_t_override.unwrap_or(cc.bright_pct as f32 / 100.0).clamp(0.05, 1.0);
    let (vol_v, muted) = vol_t_override.unwrap_or((cc.vol_pct as f32 / 100.0, cc.vol_muted));
    for (slot, show, sy, val, is_vol, pct_txt) in [
        (1usize, cfg.cc_show_bright, y + 205.0 * s, bright_v, false, format!("{:.0}%", bright_v * 100.0)),
        (2usize, cfg.cc_show_vol, y + 247.0 * s, if muted { 0.0 } else { vol_v.clamp(0.0, 1.0) }, true, if muted { "Mute".to_string() } else { format!("{:.0}%", vol_v * 100.0) }),
    ] {
        if !show { continue; }
        let src = D2D_RECT_F { left: x + 16.0 * s, top: sy, right: x + w - 14.0 * s, bottom: sy + 34.0 * s };
        let tr = cfg.cc_elem_transforms[slot];
        let prev = begin_xf(rt, slot, tr, src, s, &mut boxes_slice);
        if tr.visible {
            let icon_rc = D2D_RECT_F { left: x + 20.0 * s, top: sy + 2.0 * s, right: x + 48.0 * s, bottom: sy + 32.0 * s };
            let gx0 = x + 54.0 * s;
            let gx1 = x + 328.0 * s;
            let gcy = sy + 17.0 * s;
            let val_rc = D2D_RECT_F { left: x + 332.0 * s, top: sy, right: x + w - 12.0 * s, bottom: sy + 34.0 * s };
            let icon_glyph = if is_vol {
                if muted { "🔇" } else { "🔊" }
            } else {
                "☀"
            };
            let mute_hov = is_vol && hovered == WidgetHitZone::CcMuteBtn;
            if ceramic {
                if mute_hov || (is_vol && muted) {
                    if let Some(br_mb) = solid(rt, if muted { D2D1_COLOR_F { a: 0.24, ..accent } } else { rgba_u32(0x322E28, 0.12) }) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: icon_rc, radiusX: 7.0 * s, radiusY: 7.0 * s }, &br_mb);
                    }
                }
                if let (Some(tf_ic), Some(br_ic)) = (
                    make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 13.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                    solid(rt, if is_vol && muted { accent } else { cc_txt(rgba_u32(0x322E28, 0.92)) }),
                ) {
                    draw_txt(rt, icon_glyph, &tf_ic, icon_rc, &br_ic);
                }
                if let Some(br_tk) = solid(rt, rgba_u32(0x787166, 0.78)) {
                    for k in 0..=10 {
                        let tx = gx0 + (k as f32 / 10.0) * (gx1 - gx0);
                        let th = if k % 5 == 0 { 6.0 * s } else { 4.0 * s };
                        rt.DrawLine(Vector2 { X: tx, Y: gcy - 4.0 * s - th }, Vector2 { X: tx, Y: gcy - 4.0 * s }, &br_tk, 1.0 * s, None);
                        rt.DrawLine(Vector2 { X: tx, Y: gcy + 4.0 * s }, Vector2 { X: tx, Y: gcy + 4.0 * s + th }, &br_tk, 1.0 * s, None);
                    }
                }
                if let Some(br_sl) = solid(rt, rgba_u32(0x3A3630, 0.92)) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: gx0, top: gcy - 2.4 * s, right: gx1, bottom: gcy + 2.4 * s }, radiusX: 2.0 * s, radiusY: 2.0 * s }, &br_sl);
                }
                let kx = gx0 + val * (gx1 - gx0);
                if let Some(br_act) = solid(rt, accent) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: gx0, top: gcy - 1.8 * s, right: kx.max(gx0 + 2.0 * s), bottom: gcy + 1.8 * s }, radiusX: 1.5 * s, radiusY: 1.5 * s }, &br_act);
                }
                let kw = 18.0 * s;
                let kh = 30.0 * s;
                let krc = D2D_RECT_F { left: kx - kw * 0.5, top: gcy - kh * 0.5, right: kx + kw * 0.5, bottom: gcy + kh * 0.5 };
                if !draw_plate(rt, KineticPlate::CcSliderKnob, krc, 1.0) {
                    if let Some(br_k) = solid(rt, rgba_u32(0x94A3B8, 1.0)) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: krc, radiusX: 3.0 * s, radiusY: 3.0 * s }, &br_k);
                    }
                }
                if let (Some(tf_p), Some(br_p)) = (
                    make_tf_1line(dw, custom_fonts, font_cc_val, 10.0 * cc_fs * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                    solid(rt, elem_col(tr, cc_txt(rgba_u32(0x322E28, 0.90)))),
                ) {
                    draw_txt(rt, &pct_txt, &tf_p, val_rc, &br_p);
                }
            } else {
                // Prism Glass translucent slider aligned to exact hit-test bounds
                if let Some(br_ib) = solid(rt, if is_vol && muted { D2D1_COLOR_F { a: 0.45, ..accent } } else if mute_hov { rgba_u32(0xFFFFFF, 0.22) } else { rgba_u32(0xFFFFFF, 0.10) }) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: icon_rc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_ib);
                }
                if let (Some(tf_ic), Some(br_ic)) = (
                    make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 12.5 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                    solid(rt, cc_txt(rgba_u32(0xFFFFFF, 0.96))),
                ) {
                    draw_txt(rt, icon_glyph, &tf_ic, icon_rc, &br_ic);
                }
                let bar_rc = D2D_RECT_F { left: gx0, top: sy + 5.0 * s, right: gx1, bottom: sy + 29.0 * s };
                let srr = D2D1_ROUNDED_RECT { rect: bar_rc, radiusX: 11.0 * s, radiusY: 11.0 * s };
                if let Some(br_bg) = solid(rt, rgba_u32(0xFFFFFF, 0.11)) {
                    rt.FillRoundedRectangle(&srr, &br_bg);
                }
                let fw = ((gx1 - gx0) * val).max(10.0 * s);
                with_rounded_clip(rt, bar_rc, 11.0 * s, |rt| {
                    if let Some(g) = grad_lin(rt, gx0, sy, gx0 + fw, sy, rgba_u32(0x6366F1, 0.85), accent) {
                        rt.FillRectangle(&D2D_RECT_F { left: gx0, top: bar_rc.top, right: gx0 + fw, bottom: bar_rc.bottom }, &g);
                    }
                });
                if let (Some(tf_p), Some(br_p)) = (
                    make_tf_1line(dw, custom_fonts, font_cc_val, 10.2 * cc_fs * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                    solid(rt, elem_col(tr, cc_txt(rgba_u32(0xFFFFFF, 0.95)))),
                ) {
                    draw_txt(rt, &pct_txt, &tf_p, val_rc, &br_p);
                }
            }
        }
        end_elem_xf_slot(rt, prev);
    }

    end_elem_xf_slot(rt, card_prev);
}

// ============================================================================
// 9. CORE WIDGET 5 — LIVING KINETIC APP LAUNCHERS (STONEWARE / PRISM AURORA)
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_kinetic_apps(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    base_x: f32,
    base_y: f32,
    s: f32,
    cfg: &AppConfig,
    variant: KineticAppsVariant,
    tiles: &[AppTileDrawItem<'_>],
    mut out_boxes: Option<&mut [ClockElemBox; 5]>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 5];
    }
    if tiles.is_empty() {
        return;
    }
    let t = kinetic_time_secs(cfg.widgets_live_material, None);
    let _wp_guard = bind_kinetic_wp_tint(cfg.apps_match_wallpaper, cfg);
    let stone = variant == KineticAppsVariant::HoloDock;
    let accent = resolve_kinetic_accent(
        cfg.apps_match_wallpaper,
        cfg.apps_use_custom_color,
        cfg.apps_accent_rgb,
        if stone { 0xE06238 } else { 0xA855F7 },
        cfg,
    );
    let apps_txt = |fallback: D2D1_COLOR_F| {
        resolve_kinetic_text(cfg.apps_match_wallpaper, cfg.apps_use_custom_color, cfg.apps_text_rgb, fallback)
    };
    let a_fs = (cfg.apps_font_scale_pct as f32 / 100.0).clamp(0.75, 1.35);
    let font_a_lbl = pick_font(&cfg.apps_elem_fonts[0], pick_font(&cfg.apps_font_label, "Segoe UI"));

    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for item in tiles {
        min_x = min_x.min(item.rel_x);
        min_y = min_y.min(item.rel_y);
        max_x = max_x.max(item.rel_x + 64.0);
        max_y = max_y.max(item.rel_y + 92.0);
    }
    let is_multi_row = (max_y - min_y) > 105.0;
    let pad_x = if stone { 18.0 } else if is_multi_row { 24.0 } else { 20.0 };
    let pad_top = if stone { 14.0 } else if is_multi_row { 20.0 } else { 14.0 };
    let pad_bot = if stone { 10.0 } else if is_multi_row { 18.0 } else { 10.0 };
    let card_rc = D2D_RECT_F {
        left: base_x + (min_x - pad_x) * s,
        top: base_y + (min_y - pad_top) * s,
        right: base_x + (max_x + pad_x) * s,
        bottom: base_y + (max_y + pad_bot) * s,
    };
    let mut slice_opt = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let tr_card = cfg.apps_elem_transforms[4];
    let card_prev = begin_xf(rt, 4, tr_card, card_rc, s, &mut slice_opt);

    if cfg.apps_show_plate && tr_card.visible {
        if stone {
            // Warm cream stoneware dock tray
            let rr = D2D1_ROUNDED_RECT { rect: card_rc, radiusX: 20.0 * s, radiusY: 20.0 * s };
            let (st_top, st_bot) = if let Some(wp) = active_kinetic_wp_tint() {
                (
                    blend_d2d_with_rgb(rgba_u32(0xEFE9D8, 0.98), wp.accent_light, 0.26),
                    blend_d2d_with_rgb(rgba_u32(0xDDD3BC, 0.98), wp.accent_light, 0.30),
                )
            } else {
                (rgba_u32(0xEFE9D8, 0.98), rgba_u32(0xDDD3BC, 0.98))
            };
            if let Some(g) = grad_v(rt, card_rc.top, card_rc.bottom, st_top, st_bot) {
                rt.FillRoundedRectangle(&rr, &g);
            }
            if let Some(br_b) = solid(rt, rgba_u32(0xFFFFFF, 0.65)) {
                rt.DrawRoundedRectangle(&rr, &br_b, 1.2 * s, None);
            }
        } else if is_multi_row {
            // Multi-row Crystal Prism Beveled Glass Housing (never stretches 1-row pill over 2+ rows!)
            let rad = 22.0 * s;
            draw_aurora_ribbons_interior(rt, card_rc, rad, accent, 0.44, true, t, s);
            let outer_rr = D2D1_ROUNDED_RECT { rect: card_rc, radiusX: rad, radiusY: rad };
            if let Some(br_o) = solid(rt, rgba_u32(0xE2E8F0, 0.42)) {
                rt.DrawRoundedRectangle(&outer_rr, &br_o, 2.2 * s, None);
            }
            let inner_rc = D2D_RECT_F {
                left: card_rc.left + 4.5 * s,
                top: card_rc.top + 4.5 * s,
                right: card_rc.right - 4.5 * s,
                bottom: card_rc.bottom - 4.5 * s,
            };
            let inner_rr = D2D1_ROUNDED_RECT { rect: inner_rc, radiusX: 18.0 * s, radiusY: 18.0 * s };
            if let Some(br_i) = solid(rt, rgba_u32(0xFFFFFF, 0.24)) {
                rt.DrawRoundedRectangle(&inner_rr, &br_i, 1.0 * s, None);
            }
            if let Some(br_hi) = solid(rt, rgba_u32(0xFFFFFF, 0.48)) {
                rt.DrawLine(
                    Vector2 { X: card_rc.left + 26.0 * s, Y: card_rc.top + 1.4 * s },
                    Vector2 { X: card_rc.right - 26.0 * s, Y: card_rc.top + 1.4 * s },
                    &br_hi,
                    1.4 * s,
                    None,
                );
            }
        } else {
            // Single-row Sculpted Crystal Prism Aurora Glass Shelf
            let rad = ((card_rc.bottom - card_rc.top) * 0.45).min(46.0 * s);
            draw_aurora_ribbons_interior(rt, card_rc, rad, accent, 0.48, true, t, s);
            let _ = draw_plate(rt, KineticPlate::MusicAuroraShell, card_rc, 0.65);
        }
    }

    let tr_tiles = cfg.apps_elem_transforms[0];
    let tiles_rc = D2D_RECT_F {
        left: base_x + min_x * s,
        top: base_y + min_y * s,
        right: base_x + max_x * s,
        bottom: base_y + max_y * s,
    };
    let tiles_prev = begin_xf(rt, 0, tr_tiles, tiles_rc, s, &mut slice_opt);
    if tr_tiles.visible {
        for (idx, item) in tiles.iter().enumerate() {
            let bob = if cfg.widgets_live_material {
                (t * 2.1 + idx as f32 * 0.85).sin() * 2.2 * s
            } else {
                0.0
            };
            let lift = if item.hovered { -3.5 * s } else { 0.0 };
            let ax = base_x + item.rel_x * s;
            let ay = base_y + item.rel_y * s + bob + lift;
            let cx = ax + 32.0 * s;
            let cy = ay + 32.0 * s;
            let tile_rc = D2D_RECT_F { left: ax + 4.0 * s, top: ay + 4.0 * s, right: ax + 60.0 * s, bottom: ay + 60.0 * s };
            let trr = D2D1_ROUNDED_RECT { rect: tile_rc, radiusX: 14.0 * s, radiusY: 14.0 * s };

            if cfg.apps_show_tiles {
                if stone {
                    if let Some(br_sh) = solid(rt, rgba_u32(0x52493D, 0.25)) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: tile_rc.left, top: tile_rc.top + 3.0 * s, right: tile_rc.right, bottom: tile_rc.bottom + 3.5 * s }, radiusX: 14.0 * s, radiusY: 14.0 * s }, &br_sh);
                    }
                    if let Some(g) = grad_v(
                        rt,
                        tile_rc.top,
                        tile_rc.bottom,
                        if item.hovered { accent } else { rgba_u32(0xFAF6EC, 0.99) },
                        if item.hovered { D2D1_COLOR_F { r: accent.r * 0.78, g: accent.g * 0.72, b: accent.b * 0.68, a: 0.99 } } else { rgba_u32(0xE6DEC9, 0.99) },
                    ) {
                        rt.FillRoundedRectangle(&trr, &g);
                    }
                    if let Some(br_r) = solid(rt, rgba_u32(0xFFFFFF, 0.72)) {
                        rt.DrawRoundedRectangle(&trr, &br_r, 1.0 * s, None);
                    }
                } else {
                    if let Some(g) = grad_v(rt, tile_rc.top, tile_rc.bottom, rgba_u32(0xFFFFFF, 0.18), rgba_u32(0xFFFFFF, 0.06)) {
                        rt.FillRoundedRectangle(&trr, &g);
                    }
                    if let Some(br_r) = solid(rt, if item.hovered { accent } else { rgba_u32(0xFFFFFF, 0.34) }) {
                        rt.DrawRoundedRectangle(&trr, &br_r, if item.hovered { 1.7 * s } else { 1.0 * s }, None);
                    }
                }
            }

            if let Some(bmp) = item.bmp {
                let ic = 32.0 * s;
                let dst = D2D_RECT_F { left: cx - ic * 0.5, top: cy - ic * 0.5, right: cx + ic * 0.5, bottom: cy + ic * 0.5 };
                rt.DrawBitmap(bmp, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            } else if item.is_add_tile {
                if let (Some(tf), Some(br)) = (make_tf_1line(dw, custom_fonts, "Segoe UI", 22.0 * s, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if stone { rgba_u32(0x322E28, 0.90) } else { accent })) {
                    draw_txt(rt, "+", &tf, tile_rc, &br);
                }
            } else {
                let glyph = item.label.chars().next().unwrap_or('A').to_uppercase().to_string();
                let gcol = if stone {
                    if item.hovered { rgba_u32(0xFFFFFF, 0.98) } else { apps_txt(rgba_u32(0x2E2A24, 0.92)) }
                } else {
                    apps_txt(rgba_u32(0xFFFFFF, 0.95))
                };
                if let (Some(tf), Some(br)) = (
                    make_tf_1line(dw, custom_fonts, "Segoe UI Variable Display", 20.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                    solid(rt, gcol),
                ) {
                    draw_txt(rt, &glyph, &tf, tile_rc, &br);
                }
            }
            if cfg.apps_show_labels {
                if let (Some(tf_l), Some(br_l)) = (
                    make_tf_1line(dw, custom_fonts, font_a_lbl, 10.0 * a_fs * elem_fs(tr_tiles) * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                    solid(rt, elem_col(tr_tiles, if stone { apps_txt(rgba_u32(0x322E28, 0.92)) } else { apps_txt(rgba_u32(0xF8FAFC, 0.94)) })),
                ) {
                    draw_txt(rt, item.label, &tf_l, D2D_RECT_F { left: ax - 4.0 * s, top: ay + 64.0 * s, right: ax + 68.0 * s, bottom: ay + 84.0 * s }, &br_l);
                }
            }
            if cfg.apps_show_dots && !item.is_add_tile {
                let dy = if cfg.apps_show_labels { ay + 86.0 * s } else { ay + 68.0 * s };
                let dr = if item.hovered { 3.0 * s } else { 2.2 * s };
                if let Some(br_d) = solid(rt, accent) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: dy }, radiusX: dr, radiusY: dr }, &br_d);
                }
            }
        }
    }
    end_elem_xf_slot(rt, tiles_prev);

    end_elem_xf_slot(rt, card_prev);
}

// ============================================================================
// 10. ALL 17 EXTENDED WIDGETS — 3 DISTINCT HARDWARE THEMES & FULL INTERACTIVITY
//     Theme 1: Studio Hardware (LivingWorld)
//     Theme 2: Warm Stoneware  (LiquidTank)
//     Theme 3: Dark Cockpit    (Oscilloscope)
// ============================================================================

/// Draws a tactile physical 3D keycap/pill button with elevated cast shadow, top specular rim,
/// hover sheen, and authentic depressed mechanical socket physics when `pressed` is true.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_tactile_button(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    rad: f32,
    top_col: D2D1_COLOR_F,
    bot_col: D2D1_COLOR_F,
    rim_col: D2D1_COLOR_F,
    hovered: bool,
    pressed: bool,
    s: f32,
) -> D2D_RECT_F {
    let inset = if pressed { 0.7 * s } else { 0.0 };
    let dy = if pressed { 1.8 * s } else if hovered { -0.4 * s } else { 0.0 };
    let brc = D2D_RECT_F {
        left: rc.left + inset,
        top: rc.top + dy + inset * 0.5,
        right: rc.right - inset,
        bottom: rc.bottom + dy - inset * 0.5,
    };
    let rr = D2D1_ROUNDED_RECT { rect: brc, radiusX: rad, radiusY: rad };

    if !pressed {
        // Elevated drop shadow beneath mechanical keycap
        let sh_rc = D2D_RECT_F {
            left: brc.left,
            top: brc.top + 2.2 * s,
            right: brc.right,
            bottom: brc.bottom + 2.6 * s,
        };
        if let Some(br_sh) = solid(rt, rgba_u32(0x000000, 0.30)) {
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sh_rc, radiusX: rad, radiusY: rad }, &br_sh);
        }
    } else {
        // Recessed socket halo when physically pushed down
        if let Some(br_sk) = solid(rt, rgba_u32(0x000000, 0.38)) {
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc, radiusX: rad, radiusY: rad }, &br_sk);
        }
    }

    let shade = if pressed { 0.84 } else if hovered { 1.07 } else { 1.0 };
    let c0 = D2D1_COLOR_F {
        r: (top_col.r * shade).min(1.0),
        g: (top_col.g * shade).min(1.0),
        b: (top_col.b * shade).min(1.0),
        a: top_col.a,
    };
    let c1 = D2D1_COLOR_F {
        r: (bot_col.r * shade).min(1.0),
        g: (bot_col.g * shade).min(1.0),
        b: (bot_col.b * shade).min(1.0),
        a: bot_col.a,
    };
    if let Some(g) = grad_v(rt, brc.top, brc.bottom, if pressed { c1 } else { c0 }, if pressed { c0 } else { c1 }) {
        rt.FillRoundedRectangle(&rr, &g);
    }
    if pressed {
        // Top inner shadow lip showing physical travel into socket
        let inner_sh = D2D_RECT_F {
            left: brc.left + 1.0 * s,
            top: brc.top,
            right: brc.right - 1.0 * s,
            bottom: (brc.top + 4.5 * s).min(brc.bottom),
        };
        if let Some(g_in) = grad_v(rt, inner_sh.top, inner_sh.bottom, rgba_u32(0x000000, 0.34), rgba_u32(0x000000, 0.0)) {
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: inner_sh, radiusX: rad * 0.7, radiusY: rad * 0.7 }, &g_in);
        }
    }
    if let Some(br_r) = solid(rt, if pressed { rgba_u32(0x000000, 0.32) } else { rim_col }) {
        rt.DrawRoundedRectangle(&rr, &br_r, if hovered { 1.25 * s } else { 0.95 * s }, None);
    }
    brc
}

unsafe fn draw_stoneware_slab(rt: &ID2D1RenderTarget, rc: D2D_RECT_F, rad: f32, s: f32) {
    let rr = D2D1_ROUNDED_RECT { rect: rc, radiusX: rad, radiusY: rad };
    if let Some(br_sh) = solid(rt, rgba_u32(0x1C1610, 0.24)) {
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: rc.left, top: rc.top + 3.0 * s, right: rc.right, bottom: rc.bottom + 3.5 * s },
                radiusX: rad,
                radiusY: rad,
            },
            &br_sh,
        );
    }
    let (st_top, st_bot, st_in) = if let Some(wp) = active_kinetic_wp_tint() {
        (
            blend_d2d_with_rgb(rgba_u32(0xF5EFE0, 0.99), wp.accent_light, 0.26),
            blend_d2d_with_rgb(rgba_u32(0xDCD1B8, 0.99), wp.accent_light, 0.30),
            blend_d2d_with_rgb(rgba_u32(0xB4A994, 0.62), wp.accent, 0.48),
        )
    } else {
        (rgba_u32(0xF5EFE0, 0.99), rgba_u32(0xDCD1B8, 0.99), rgba_u32(0xB4A994, 0.62))
    };
    if let Some(g) = grad_v(rt, rc.top, rc.bottom, st_top, st_bot) {
        rt.FillRoundedRectangle(&rr, &g);
    }
    if let Some(br_in) = solid(rt, st_in) {
        let in_rc = D2D_RECT_F {
            left: rc.left + 6.0 * s,
            top: rc.top + 6.0 * s,
            right: rc.right - 6.0 * s,
            bottom: rc.bottom - 6.0 * s,
        };
        let in_r = (rad - 5.0 * s).max(4.0 * s);
        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: in_rc, radiusX: in_r, radiusY: in_r }, &br_in, 1.0 * s, None);
    }
    if let Some(br_hi) = solid(rt, rgba_u32(0xFFFFFF, 0.78)) {
        rt.DrawRoundedRectangle(&rr, &br_hi, 1.3 * s, None);
    }
}

unsafe fn draw_cockpit_slab(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    rad: f32,
    accent: D2D1_COLOR_F,
    s: f32,
) {
    let rr = D2D1_ROUNDED_RECT { rect: rc, radiusX: rad, radiusY: rad };
    let (cp_top, cp_bot, cp_in, cp_rim) = if let Some(wp) = active_kinetic_wp_tint() {
        (
            blend_d2d_with_rgb(rgba_u32(0x252B35, 0.99), wp.glass_top, 0.42),
            blend_d2d_with_rgb(rgba_u32(0x13171F, 0.99), wp.accent_deep, 0.38),
            blend_d2d_with_rgb(rgba_u32(0x090C12, 0.75), wp.glass_top, 0.28),
            crate::theme::rgb_to_d2d(wp.accent_light, 0.32),
        )
    } else {
        (
            rgba_u32(0x252B35, 0.99),
            rgba_u32(0x13171F, 0.99),
            rgba_u32(0x090C12, 0.75),
            rgba_u32(0xFFFFFF, 0.16),
        )
    };
    if let Some(g) = grad_v(rt, rc.top, rc.bottom, cp_top, cp_bot) {
        rt.FillRoundedRectangle(&rr, &g);
    }
    let in_rc = D2D_RECT_F {
        left: rc.left + 5.0 * s,
        top: rc.top + 5.0 * s,
        right: rc.right - 5.0 * s,
        bottom: rc.bottom - 5.0 * s,
    };
    let in_r = (rad - 4.0 * s).max(4.0 * s);
    if let Some(br_in) = solid(rt, cp_in) {
        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: in_rc, radiusX: in_r, radiusY: in_r }, &br_in);
    }
    if let Some(br_acc) = solid(rt, D2D1_COLOR_F { a: 0.36, ..accent }) {
        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: in_rc, radiusX: in_r, radiusY: in_r }, &br_acc, 0.9 * s, None);
    }
    if let Some(br_rim) = solid(rt, cp_rim) {
        rt.DrawRoundedRectangle(&rr, &br_rim, 1.15 * s, None);
    }
    // 4 machined micro titanium corner bolts
    if let Some(br_b) = solid(rt, rgba_u32(0x64748B, 0.65)) {
        let inset = 11.0 * s;
        for (bx, by) in [
            (rc.left + inset, rc.top + inset),
            (rc.right - inset, rc.top + inset),
            (rc.left + inset, rc.bottom - inset),
            (rc.right - inset, rc.bottom - inset),
        ] {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by }, radiusX: 1.8 * s, radiusY: 1.8 * s }, &br_b);
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_year_matrix_grid(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    day_of_yr: u32,
    total_days: u32,
    elapsed_col: D2D1_COLOR_F,
    today_col: D2D1_COLOR_F,
    future_col: D2D1_COLOR_F,
    t: f32,
    s: f32,
) {
    let cols = 25usize;
    let rows = 15usize;
    let cell_w = (rc.right - rc.left) / cols as f32;
    let cell_h = (rc.bottom - rc.top) / rows as f32;
    let dot_r = (cell_w.min(cell_h) * 0.30).clamp(1.3 * s, 3.2 * s);
    let br_el = solid(rt, elapsed_col);
    let br_ft = solid(rt, future_col);
    let br_td = solid(rt, today_col);
    let pulse = 1.0 + 0.25 * (t * 3.4).sin();

    for d in 1..=total_days {
        let idx = (d - 1) as usize;
        let col = idx % cols;
        let row = idx / cols;
        if row >= rows {
            break;
        }
        let cx = rc.left + (col as f32 + 0.5) * cell_w;
        let cy = rc.top + (row as f32 + 0.5) * cell_h;
        if d == day_of_yr {
            if let Some(rg) = grad_rad(rt, cx, cy, dot_r * 3.2 * pulse, dot_r * 3.2 * pulse, D2D1_COLOR_F { a: 0.55, ..today_col }, D2D1_COLOR_F { a: 0.0, ..today_col }) {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: dot_r * 3.2 * pulse, radiusY: dot_r * 3.2 * pulse }, &rg);
            }
            if let Some(ref br) = br_td {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: dot_r * 1.25, radiusY: dot_r * 1.25 }, br);
            }
        } else if d < day_of_yr {
            if let Some(ref br) = br_el {
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: dot_r, radiusY: dot_r }, br);
            }
        } else if let Some(ref br) = br_ft {
            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: dot_r * 0.85, radiusY: dot_r * 0.85 }, br);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_ext_kinetic_widget(
    rt: &ID2D1RenderTarget,
    dw: &IDWriteFactory,
    custom_fonts: Option<&IDWriteFontCollection>,
    x: f32,
    y: f32,
    s: f32,
    id: ExtWidgetId,
    cfg: &AppConfig,
    variant: KineticExtVariant,
    rt_state: &ExtRuntimeState,
    cc_snap: &CcSnapshot,
    hovered: WidgetHitZone,
    mut out_boxes: Option<&mut [ClockElemBox; 6]>,
    fx_viz: Option<&VizSnapshot>,
) {
    if let Some(boxes) = out_boxes.as_deref_mut() {
        *boxes = [ClockElemBox::default(); 6];
    }
    let wcfg = &cfg.ext_widgets[id.idx()];
    let (lw, lh) = variant.logical_size(id, wcfg.compact_mode);
    let w = lw * s;
    let h = lh * s;
    let t = kinetic_time_secs(cfg.widgets_live_material, fx_viz);
    let stroke = round_stroke(rt);

    let tr_card = wcfg.elem_transforms[5];
    let card_rc = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
    let mut boxes_slice = out_boxes.as_deref_mut().map(|b| &mut b[..]);
    let card_prev = begin_xf(rt, 5, tr_card, card_rc, s, &mut boxes_slice);

    let _wp_guard = bind_kinetic_wp_tint(wcfg.match_wallpaper, cfg);
    let default_acc = match variant {
        KineticExtVariant::LivingWorld => 0x38BDF8,
        KineticExtVariant::LiquidTank => 0xC85535,
        KineticExtVariant::Oscilloscope => 0x34D399,
    };
    let accent = resolve_kinetic_accent(
        wcfg.match_wallpaper,
        wcfg.use_custom_color,
        wcfg.accent_rgb,
        default_acc,
        cfg,
    );
    let ext_txt = |fallback: D2D1_COLOR_F| {
        resolve_kinetic_text(wcfg.match_wallpaper, wcfg.use_custom_color, wcfg.text_rgb, fallback)
    };
    let fs_mul = (wcfg.font_scale_pct as f32 / 100.0).clamp(0.75, 1.35);
    let f_disp = ext_font_family(wcfg, "Segoe UI Variable Display");
    let f_ui = ext_font_family(wcfg, "Segoe UI");
    let f_mono = ext_font_family(wcfg, "Consolas");
    let is_btn_hov = |idx: u8| matches!(hovered, WidgetHitZone::ExtBtn(eid, bi) if eid == id && bi == idx);
    let is_btn_prs = |idx: u8| is_zone_pressed(WidgetHitZone::ExtBtn(id, idx));

    match id {
        // --------------------------------------------------------------------
        // 1. WEATHER — 3 DISTINCT THEMES:
        //    Studio: Rain Window Portal | Stoneware: Golden Alpine Pill | Cockpit: Barometric Sky Radar
        // --------------------------------------------------------------------
        ExtWidgetId::Weather => {
            let wx = &rt_state.weather[(wcfg.mode_idx as usize).min(rt_state.weather.len() - 1)];
            let cond_l = wx.condition.to_ascii_lowercase();
            let is_rain = cond_l.contains("rain") || cond_l.contains("drizzle") || cond_l.contains("shower") || cond_l.contains("storm");
            let is_snow = cond_l.contains("snow") || cond_l.contains("sleet") || cond_l.contains("blizzard");
            let is_night = !is_rain && !is_snow && cond_l.contains("night");
            let use_f = wcfg.feats[0];
            let disp_t = if use_f { wx.temp_c * 9.0 / 5.0 + 32.0 } else { wx.temp_c };
            let hi_t = if use_f { wx.high_c * 9.0 / 5.0 + 32.0 } else { wx.high_c };
            let lo_t = if use_f { wx.low_c * 9.0 / 5.0 + 32.0 } else { wx.low_c };
            let unit = if use_f { "°F" } else { "°C" };

            let draw_wx_particles = |rt: &ID2D1RenderTarget, clip_rc: D2D_RECT_F, rad: f32| {
                with_rounded_clip(rt, clip_rc, rad, |rt| {
                    let cw = (clip_rc.right - clip_rc.left).max(20.0);
                    let ch = (clip_rc.bottom - clip_rc.top).max(20.0);
                    if is_rain {
                        if let Some(br_rn) = solid(rt, rgba_u32(0xE0F2FE, 0.44)) {
                            for i in 0..22usize {
                                let seed = i as f32 * 1.73;
                                let fall = (t * (1.5 + (i % 4) as f32 * 0.32) + seed).fract();
                                let rx0 = clip_rc.left + ((i as f32 * 37.0 + t * 14.0) % cw);
                                let ry0 = clip_rc.top - 10.0 * s + fall * ch;
                                let len = (10.0 + (i % 3) as f32 * 5.0) * s;
                                rt.DrawLine(Vector2 { X: rx0, Y: ry0 }, Vector2 { X: rx0 - len * 0.24, Y: ry0 + len }, &br_rn, 1.0 * s, stroke.as_ref());
                            }
                        }
                    } else if is_snow {
                        for i in 0..22usize {
                            let seed = i as f32 * 2.13;
                            let fall = (t * (0.28 + (i % 4) as f32 * 0.08) + seed).fract();
                            let sx = clip_rc.left + ((i as f32 * 41.0) % cw) + (t * 1.8 + seed).sin() * 8.0 * s;
                            let sy = clip_rc.top + fall * ch;
                            if let Some(br_sn) = solid(rt, rgba_u32(0xFFFFFF, 0.65)) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 1.8 * s, radiusY: 1.8 * s }, &br_sn);
                            }
                        }
                    } else if is_night {
                        for i in 0..18usize {
                            let tw = 0.30 + 0.70 * ((t * (1.8 + (i % 4) as f32 * 0.5) + i as f32 * 1.9).sin().abs());
                            let sx = clip_rc.left + ((i as f32 * 53.0) % cw);
                            let sy = clip_rc.top + ((i as f32 * 29.0) % (ch * 0.55));
                            if let Some(br_st) = solid(rt, rgba_u32(0xE0E7FF, tw * 0.85)) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: sx, Y: sy }, radiusX: 1.4 * s, radiusY: 1.4 * s }, &br_st);
                            }
                        }
                    } else {
                        let pulse = 0.78 + 0.22 * (t * 1.6).sin();
                        let scx = (clip_rc.left + clip_rc.right) * 0.50;
                        let scy = (clip_rc.top + clip_rc.bottom) * 0.48;
                        if let Some(rg) = grad_rad(rt, scx, scy, 76.0 * s, 46.0 * s, rgba_u32(0xFEF3C7, 0.28 * pulse), rgba_u32(0xF59E0B, 0.0)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: scx, Y: scy }, radiusX: 76.0 * s, radiusY: 46.0 * s }, &rg);
                        }
                    }
                });
            };

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::WeatherRainPortal, card_rc, 1.0) {
                            draw_fallback_chassis(rt, card_rc, 22.0 * s, rgba_u32(0x182B44, 0.96), rgba_u32(0x0B1320, 0.98), rgba_u32(0xFFFFFF, 0.28), s);
                        }
                    }
                    let inner_rc = D2D_RECT_F { left: x + 22.0 * s, top: y + 18.0 * s, right: x + w - 22.0 * s, bottom: y + h - 18.0 * s };
                    draw_wx_particles(rt, inner_rc, 18.0 * s);
                    // Soft atmospheric radial depth vignette behind etched rain-glass typography (no boxy popup!)
                    if let Some(rg) = grad_rad(
                        rt,
                        x + w * 0.50,
                        y + h * 0.54,
                        w * 0.40,
                        h * 0.34,
                        rgba_u32(0x050B14, 0.44),
                        rgba_u32(0x050B14, 0.0),
                    ) {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE { point: Vector2 { X: x + w * 0.50, Y: y + h * 0.54 }, radiusX: w * 0.40, radiusY: h * 0.34 },
                            &rg,
                        );
                    }
                    let temp_rc = sub_rect(x, y, w, h, 0.14, 0.24, 0.86, 0.64);
                    let temp_str = format!("{:.0}{}", disp_t, unit);
                    let wx_disp_font = ext_font_family(wcfg, "Bahnschrift");
                    if let Some(tf_t) = make_tf_1line(dw, custom_fonts, wx_disp_font, 43.0 * fs_mul * s, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_CENTER) {
                        if let Some(br_sh) = solid(rt, rgba_u32(0x030712, 0.62)) {
                            draw_txt(rt, &temp_str, &tf_t, D2D_RECT_F { left: temp_rc.left, top: temp_rc.top + 1.8 * s, right: temp_rc.right, bottom: temp_rc.bottom + 1.8 * s }, &br_sh);
                        }
                        if let Some(br_t) = solid(rt, ext_txt(rgba_u32(0xF8FBFF, 0.96))) {
                            draw_txt(rt, &temp_str, &tf_t, temp_rc, &br_t);
                        }
                    }
                    if wcfg.show_footer {
                        let foot_rc = sub_rect(x, y, w, h, 0.12, 0.67, 0.88, 0.83);
                        let foot_s = format!("{}  ·  {}  ·  H:{:.0}° L:{:.0}°", wx.city, wx.condition, hi_t, lo_t);
                        if let Some(tf_f) = make_tf_1line(dw, custom_fonts, f_ui, 10.4 * fs_mul * s, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER) {
                            if let Some(br_sh) = solid(rt, rgba_u32(0x030712, 0.68)) {
                                draw_txt(rt, &foot_s, &tf_f, D2D_RECT_F { left: foot_rc.left, top: foot_rc.top + 1.1 * s, right: foot_rc.right, bottom: foot_rc.bottom + 1.1 * s }, &br_sh);
                            }
                            if let Some(br_f) = solid(rt, ext_txt(rgba_u32(0xE2EEFA, 0.92))) {
                                draw_txt(rt, &foot_s, &tf_f, foot_rc, &br_f);
                            }
                        }
                    }
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::WeatherSunnyPill, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 28.0 * s, s);
                        }
                    }
                    let inner_rc = D2D_RECT_F { left: x + 22.0 * s, top: y + 18.0 * s, right: x + w - 22.0 * s, bottom: y + h - 18.0 * s };
                    draw_wx_particles(rt, inner_rc, 22.0 * s);
                    // Seamless transparent warm-horizon gradient scrim inside the glass capsule (never blocks the peaks!)
                    let scrim_clip = sub_rect(x, y, w, h, 0.08, 0.10, 0.92, 0.91);
                    let scrim_rad = (scrim_clip.bottom - scrim_clip.top) * 0.48;
                    with_rounded_clip(rt, scrim_clip, scrim_rad, |rt| {
                        let fade_rc = sub_rect(x, y, w, h, 0.08, 0.56, 0.92, 0.92);
                        if let Some(g_sc) = grad_v(rt, fade_rc.top, fade_rc.bottom, rgba_u32(0x1E1308, 0.0), rgba_u32(0x1A1006, 0.68)) {
                            rt.FillRectangle(&fade_rc, &g_sc);
                        }
                    });
                    let wx_disp_font = ext_font_family(wcfg, "Bahnschrift");
                    let temp_rc = sub_rect(x, y, w, h, 0.145, 0.62, 0.46, 0.87);
                    let temp_str = format!("{:.0}{}", disp_t, unit);
                    if let Some(tf_t) = make_tf_1line(dw, custom_fonts, wx_disp_font, 29.0 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING) {
                        if let Some(br_sh) = solid(rt, rgba_u32(0x1A0F05, 0.62)) {
                            draw_txt(rt, &temp_str, &tf_t, D2D_RECT_F { left: temp_rc.left, top: temp_rc.top + 1.4 * s, right: temp_rc.right, bottom: temp_rc.bottom + 1.4 * s }, &br_sh);
                        }
                        if let Some(br_t) = solid(rt, ext_txt(rgba_u32(0xFFFDF5, 0.98))) {
                            draw_txt(rt, &temp_str, &tf_t, temp_rc, &br_t);
                        }
                    }
                    if wcfg.show_footer {
                        let c_rc = sub_rect(x, y, w, h, 0.42, 0.64, 0.86, 0.77);
                        let m_rc = sub_rect(x, y, w, h, 0.42, 0.755, 0.86, 0.865);
                        let c_str = format!("{} · {}", wx.city, wx.condition);
                        let m_str = format!("H:{:.0}°  L:{:.0}°  ·  {}% RH", hi_t, lo_t, wx.humidity);
                        if let Some(tf_s) = make_tf_1line(dw, custom_fonts, f_ui, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING) {
                            if let Some(br_sh) = solid(rt, rgba_u32(0x1A0F05, 0.65)) {
                                draw_txt(rt, &c_str, &tf_s, D2D_RECT_F { left: c_rc.left, top: c_rc.top + 1.0 * s, right: c_rc.right, bottom: c_rc.bottom + 1.0 * s }, &br_sh);
                            }
                            if let Some(br_s) = solid(rt, ext_txt(rgba_u32(0xFEF6DC, 0.96))) {
                                draw_txt(rt, &c_str, &tf_s, c_rc, &br_s);
                            }
                        }
                        if let Some(tf_m) = make_tf_1line(dw, custom_fonts, f_ui, 8.8 * fs_mul * s, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_TRAILING) {
                            if let Some(br_sh) = solid(rt, rgba_u32(0x1A0F05, 0.60)) {
                                draw_txt(rt, &m_str, &tf_m, D2D_RECT_F { left: m_rc.left, top: m_rc.top + 1.0 * s, right: m_rc.right, bottom: m_rc.bottom + 1.0 * s }, &br_sh);
                            }
                            if let Some(br_m) = solid(rt, rgba_u32(0xFDE68A, 0.90)) {
                                draw_txt(rt, &m_str, &tf_m, m_rc, &br_m);
                            }
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    // BESPOKE BRUSHED GUNMETAL-TITANIUM & SATIN-BRASS BAROMETER CONSOLE!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::WeatherBrassBarometer, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 18.0 * s, accent, s);
                        }
                    }
                    // Left circular sapphire barometer dial (exact plate center u=0.232, v=0.500, r=h*0.350)
                    let rcx = x + w * 0.232;
                    let rcy = y + h * 0.500;
                    let rr = h * 0.350;
                    // Subtle live weather particles + calibrated satin-brass scale ticks inside sapphire bezel
                    draw_wx_particles(rt, D2D_RECT_F { left: rcx - rr, top: rcy - rr, right: rcx + rr, bottom: rcy + rr }, rr);
                    if let Some(br_tk) = solid(rt, rgba_u32(0xE8C88A, 0.45)) {
                        for k in 0..=12 {
                            let u = k as f32 / 12.0;
                            let a = (135.0 + u * 270.0).to_radians();
                            let r0 = if k % 3 == 0 { rr * 0.74 } else { rr * 0.82 };
                            rt.DrawLine(
                                Vector2 { X: rcx + a.cos() * r0, Y: rcy + a.sin() * r0 },
                                Vector2 { X: rcx + a.cos() * (rr * 0.92), Y: rcy + a.sin() * (rr * 0.92) },
                                &br_tk,
                                if k % 3 == 0 { 1.3 * s } else { 0.8 * s },
                                None,
                            );
                        }
                    }
                    // Calibrated barometer/temperature pointer needle
                    let baro_pct = ((wx.temp_c + 10.0) / 50.0 * 100.0).clamp(12.0, 92.0);
                    draw_cockpit_needle(rt, rcx, rcy, rr * 0.88, baro_pct, t, 0.5, s, stroke.as_ref());
                    if let (Some(tf_bp), Some(br_bp)) = (
                        make_tf_1line(dw, custom_fonts, f_mono, 7.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                        solid(rt, rgba_u32(0xD8B878, 0.82)),
                    ) {
                        draw_txt(rt, &format!("{}% RH", wx.humidity), &tf_bp, D2D_RECT_F { left: rcx - rr * 0.7, top: rcy + rr * 0.34, right: rcx + rr * 0.7, bottom: rcy + rr * 0.68 }, &br_bp);
                    }
                    // Right dark recessed OLED bay (u=0.468..0.922, v=0.165..0.830)
                    let bay = sub_rect(x, y, w, h, 0.482, 0.175, 0.912, 0.825);
                    let wx_disp_font = ext_font_family(wcfg, "Bahnschrift");
                    if let (Some(tf_t), Some(br_t)) = (
                        make_tf_1line(dw, custom_fonts, wx_disp_font, 35.0 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                        solid(rt, ext_txt(rgba_u32(0xF8FAFC, 0.98))),
                    ) {
                        draw_txt(rt, &format!("{:.0}{}", disp_t, unit), &tf_t, D2D_RECT_F { left: bay.left + 4.0 * s, top: bay.top + 14.0 * s, right: bay.right - 4.0 * s, bottom: bay.top + 60.0 * s }, &br_t);
                    }
                    if wcfg.show_footer {
                        let city_col = if wcfg.use_custom_color || wcfg.match_wallpaper { accent } else { rgba_u32(0xE8C88A, 0.96) };
                        if let (Some(tf_c), Some(br_c)) = (
                            make_tf_1line(dw, custom_fonts, f_ui, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            solid(rt, city_col),
                        ) {
                            draw_txt(rt, &format!("{} · {}", wx.city, wx.condition), &tf_c, D2D_RECT_F { left: bay.left + 4.0 * s, top: bay.top + 58.0 * s, right: bay.right - 4.0 * s, bottom: bay.top + 78.0 * s }, &br_c);
                        }
                        if let (Some(tf_m), Some(br_m)) = (
                            make_tf_1line(dw, custom_fonts, f_mono, 8.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            solid(rt, rgba_u32(0x94A3B8, 0.92)),
                        ) {
                            draw_txt(rt, &format!("WIND {:.0}km/h · UV {}", wx.wind_kmh, wx.uv_index), &tf_m, D2D_RECT_F { left: bay.left + 4.0 * s, top: bay.top + 78.0 * s, right: bay.right - 4.0 * s, bottom: bay.top + 96.0 * s }, &br_m);
                            draw_txt(rt, &format!("H:{:.0}°  L:{:.0}°", hi_t, lo_t), &tf_m, D2D_RECT_F { left: bay.left + 4.0 * s, top: bay.top + 95.0 * s, right: bay.right - 4.0 * s, bottom: bay.bottom }, &br_m);
                        }
                    }
                }
            }
            // Whisper-clean translucent etched-glass City & °C/°F micro-chips harmonized with each plate!
            let (py_top, py_bot, city_x0, city_x1, unit_x0, unit_x1) = if variant == KineticExtVariant::Oscilloscope {
                (31.0, 47.0, lw - 116.0, lw - 68.0, lw - 64.0, lw - 30.0)
            } else {
                (21.0, 37.0, lw - 124.0, lw - 76.0, lw - 72.0, lw - 36.0)
            };
            for (bi, rc_p, lbl) in [
                (1u8, D2D_RECT_F { left: x + city_x0 * s, top: y + py_top * s, right: x + city_x1 * s, bottom: y + py_bot * s }, "City"),
                (0u8, D2D_RECT_F { left: x + unit_x0 * s, top: y + py_top * s, right: x + unit_x1 * s, bottom: y + py_bot * s }, unit),
            ] {
                let hov = is_btn_hov(bi);
                let prs = is_btn_prs(bi);
                let dy = if prs { 1.2 * s } else { 0.0 };
                let rcp = D2D_RECT_F { left: rc_p.left, top: rc_p.top + dy, right: rc_p.right, bottom: rc_p.bottom + dy };
                let (fill_c, rim_c, txt_c) = match variant {
                    KineticExtVariant::LivingWorld => (
                        if prs { rgba_u32(0x060D18, 0.56) } else if hov { rgba_u32(0xFFFFFF, 0.22) } else { rgba_u32(0x091322, 0.28) },
                        if hov { rgba_u32(0xFFFFFF, 0.56) } else { rgba_u32(0xE2EEFA, 0.26) },
                        rgba_u32(0xF8FBFF, 0.92),
                    ),
                    KineticExtVariant::LiquidTank => (
                        if prs { rgba_u32(0x2B1A0A, 0.54) } else if hov { rgba_u32(0xFEF3C7, 0.28) } else { rgba_u32(0x26180B, 0.24) },
                        if hov { rgba_u32(0xFEF3C7, 0.62) } else { rgba_u32(0xFEF3C7, 0.34) },
                        rgba_u32(0xFFFDF5, 0.94),
                    ),
                    KineticExtVariant::Oscilloscope => (
                        if prs { rgba_u32(0x06090F, 0.85) } else if hov { D2D1_COLOR_F { a: 0.34, ..accent } } else { rgba_u32(0x1E2633, 0.62) },
                        if hov { rgba_u32(0xE8C88A, 0.80) } else { rgba_u32(0xE8C88A, 0.36) },
                        rgba_u32(0xF1E5C8, 0.94),
                    ),
                };
                let prr = D2D1_ROUNDED_RECT { rect: rcp, radiusX: 7.5 * s, radiusY: 7.5 * s };
                if let Some(br_p) = solid(rt, fill_c) {
                    rt.FillRoundedRectangle(&prr, &br_p);
                }
                if let Some(br_r) = solid(rt, rim_c) {
                    rt.DrawRoundedRectangle(&prr, &br_r, 0.85 * s, None);
                }
                if let (Some(tf_p), Some(br_t)) = (
                    make_tf_1line(dw, custom_fonts, f_ui, 8.2 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                    solid(rt, txt_c),
                ) {
                    draw_txt(rt, lbl, &tf_p, rcp, &br_t);
                }
            }
        }

        // --------------------------------------------------------------------
        // 2. POMODORO — 3 DISTINCT THEMES:
        //    Studio: Brass Hourglass | Stoneware: Soy Candle + Keycaps | Cockpit: Gunmetal Stopwatch Pod
        // --------------------------------------------------------------------
        ExtWidgetId::Pomodoro => {
            let total = if rt_state.pomo_break { 5 * 60 } else { 25 * 60 } as f32;
            let rem_frac = (rt_state.pomo_rem_secs as f32 / total.max(1.0)).clamp(0.05, 0.98);
            let pouring = rt_state.pomo_running || !cfg.widgets_live_material;
            let mm = rt_state.pomo_rem_secs / 60;
            let ss = rt_state.pomo_rem_secs % 60;
            let st_lbl = if rt_state.pomo_break { "BREAK" } else if rt_state.pomo_running { "FOCUS" } else { "PAUSED" };
            let layout = pomodoro_button_layout(wcfg);

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::FocusHourglassStoneware, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, h * 0.49, s);
                        }
                    }
                    let hcx = x + w * 0.2587;
                    let hy0 = y + h * 0.2569;
                    let hy1 = y + h * 0.7639;
                    let hmid = (hy0 + hy1) * 0.5;
                    let hh = (hy1 - hy0) * 0.5;
                    let hw = w * 0.052;
                    let sand_col = if rt_state.pomo_break { rgba_u32(0x10B981, 0.94) } else { rgba_u32(0xD4A45A, 0.96) };

                    if let Ok(factory) = rt.GetFactory() {
                        if let Ok(top_s) = factory.CreatePathGeometry() {
                            if let Ok(sink) = top_s.Open() {
                                let sh = (hh * 0.78) * rem_frac.sqrt();
                                let sw = hw * 0.88 * rem_frac.sqrt();
                                sink.BeginFigure(Vector2 { X: hcx - sw, Y: hmid - sh - 1.5 * s }, D2D1_FIGURE_BEGIN_FILLED);
                                sink.AddLine(Vector2 { X: hcx + sw, Y: hmid - sh - 1.5 * s });
                                sink.AddLine(Vector2 { X: hcx, Y: hmid - 1.0 * s });
                                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                let _ = sink.Close();
                                if let Some(br_s) = solid(rt, sand_col) {
                                    rt.FillGeometry(&top_s, &br_s, None);
                                }
                            }
                        }
                        let bot_frac = (1.0 - rem_frac).clamp(0.10, 0.94);
                        let pile_top = hy1 - (hh * 0.80) * bot_frac.sqrt();
                        if let Ok(bot_s) = factory.CreatePathGeometry() {
                            if let Ok(sink) = bot_s.Open() {
                                let sw = hw * 0.92 * bot_frac.sqrt().max(0.48);
                                sink.BeginFigure(Vector2 { X: hcx, Y: pile_top }, D2D1_FIGURE_BEGIN_FILLED);
                                sink.AddLine(Vector2 { X: hcx + sw, Y: hy1 - 1.0 * s });
                                sink.AddLine(Vector2 { X: hcx - sw, Y: hy1 - 1.0 * s });
                                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                let _ = sink.Close();
                                if let Some(br_s) = solid(rt, sand_col) {
                                    rt.FillGeometry(&bot_s, &br_s, None);
                                }
                            }
                        }
                        if pouring {
                            if let Some(br_st) = solid(rt, sand_col) {
                                rt.DrawLine(Vector2 { X: hcx, Y: hmid - 1.0 * s }, Vector2 { X: hcx, Y: pile_top }, &br_st, 1.5 * s, stroke.as_ref());
                            }
                            if let Some(br_gr) = solid(rt, rgba_u32(0xFFFBEB, 0.95)) {
                                for k in 0..7usize {
                                    let drop = (t * 2.5 + k as f32 * 0.14).fract();
                                    let gy = hmid + drop * (pile_top - hmid).max(4.0 * s);
                                    let gx = hcx + (t * 9.0 + k as f32 * 2.1).sin() * 0.9 * s;
                                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: gx, Y: gy }, radiusX: 1.1 * s, radiusY: 1.1 * s }, &br_gr);
                                }
                            }
                        }
                    }
                    let pomo_disp = ext_font_family(wcfg, "Bahnschrift");
                    if wcfg.show_primary {
                        let lcd_rc = sub_rect(x, y, w, h, 0.460, 0.250, 0.842, 0.435);
                        if let (Some(tf_t), Some(br_t)) = (
                            make_tf_1line(dw, custom_fonts, pomo_disp, 28.5 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, ext_txt(rgba_u32(0x3A2C1E, 0.96))),
                        ) {
                            draw_txt(rt, &format!("{:02}:{:02}", mm, ss), &tf_t, lcd_rc, &br_t);
                        }
                        // Hairline horological LCD rule beneath digits
                        if let Some(br_ln) = solid(rt, rgba_u32(0x78614A, 0.24)) {
                            let ly = y + h * 0.440;
                            rt.DrawLine(Vector2 { X: x + w * 0.520, Y: ly }, Vector2 { X: x + w * 0.782, Y: ly }, &br_ln, 0.8 * s, None);
                        }
                        let sub_lbl = if rt_state.pomo_break { "BREAK · 5M" } else if rt_state.pomo_running { "FOCUS · 25M" } else { "PAUSED · 25M" };
                        if let (Some(tf_s), Some(br_s)) = (
                            make_tf_1line(dw, custom_fonts, f_ui, 8.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, ext_txt(rgba_u32(0x6E563F, 0.92))),
                        ) {
                            draw_txt(rt, sub_lbl, &tf_s, sub_rect(x, y, w, h, 0.460, 0.448, 0.842, 0.542), &br_s);
                        }
                    }
                    // Tactile mechanical socket depression on the sculpted stoneware amber Start/Pause & matte Reset pills!
                    for (bi, (opt_rect, lbl, is_prim)) in [
                        (layout.start_btn, if rt_state.pomo_running { "Pause" } else { "Start" }, true),
                        (layout.reset_btn, "Reset", false),
                    ].into_iter().enumerate() {
                        let Some((lx0, ly0, lx1, ly1)) = opt_rect else { continue; };
                        let brc = D2D_RECT_F { left: x + lx0 * s, top: y + ly0 * s, right: x + lx1 * s, bottom: y + ly1 * s };
                        let hov = is_btn_hov(bi as u8);
                        let prs = is_btn_prs(bi as u8);
                        let rad = (brc.bottom - brc.top) * 0.48;
                        let dy = if prs { 1.8 * s } else { 0.0 };
                        let eff_rc = D2D_RECT_F { left: brc.left, top: brc.top + dy, right: brc.right, bottom: brc.bottom + dy };
                        if prs {
                            // Physical press-into-socket inner shadow + darkened translucent glaze over sculpted stoneware pill
                            if let Some(br_p) = solid(rt, rgba_u32(0x2A1D10, 0.28)) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: brc, radiusX: rad, radiusY: rad }, &br_p);
                            }
                            let top_lip = D2D_RECT_F { left: brc.left + 2.0 * s, top: brc.top + 0.5 * s, right: brc.right - 2.0 * s, bottom: brc.top + 6.0 * s };
                            if let Some(g_in) = grad_v(rt, top_lip.top, top_lip.bottom, rgba_u32(0x1E1208, 0.44), rgba_u32(0x1E1208, 0.0)) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: top_lip, radiusX: rad * 0.7, radiusY: rad * 0.7 }, &g_in);
                            }
                        } else if hov {
                            let h_col = if is_prim { rgba_u32(0xFFFBEB, 0.24) } else { rgba_u32(0xFFFFFF, 0.20) };
                            if let Some(br_h) = solid(rt, h_col) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: brc, radiusX: rad, radiusY: rad }, &br_h);
                            }
                            if let Some(br_r) = solid(rt, if is_prim { rgba_u32(0xF59E0B, 0.65) } else { rgba_u32(0xFFFFFF, 0.55) }) {
                                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: brc, radiusX: rad, radiusY: rad }, &br_r, 1.1 * s, None);
                            }
                        }
                        if let (Some(tf_b), Some(br_b)) = (
                            make_tf_1line(dw, custom_fonts, f_ui, 9.8 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, if prs { rgba_u32(0x281C11, 0.98) } else { rgba_u32(0x3B2D1F, 0.96) }),
                        ) {
                            draw_txt(rt, lbl, &tf_b, eff_rc, &br_b);
                        }
                    }
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::FocusCandleStoneware, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 16.0 * s, s);
                        }
                    }
                    let wcx = x + w * 0.2857;
                    let wcy = y + h * 0.378;
                    let sway = (t * 4.8).sin() * 1.6 * s + (t * 11.3).cos() * 0.6 * s;
                    let pulse = 0.88 + 0.12 * (t * 6.4).sin();
                    let flame_h = (22.0 * s) * (0.85 + 0.15 * rem_frac) * pulse;
                    if pouring {
                        if let Some(rg) = grad_rad(rt, wcx + sway * 0.5, wcy - flame_h * 0.4, 54.0 * s * pulse, 44.0 * s * pulse, rgba_u32(0xF59E0B, 0.36 * pulse), rgba_u32(0xF59E0B, 0.0)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: wcx + sway * 0.5, Y: wcy - flame_h * 0.4 }, radiusX: 54.0 * s * pulse, radiusY: 44.0 * s * pulse }, &rg);
                        }
                        if let Some(gf) = grad_v(rt, wcy - flame_h, wcy + 2.0 * s, rgba_u32(0xF59E0B, 0.92), rgba_u32(0xFFFBEB, 0.98)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: wcx + sway * 0.45, Y: wcy - flame_h * 0.46 }, radiusX: 4.8 * s * pulse, radiusY: flame_h * 0.54 }, &gf);
                        }
                        if let Some(br_in) = solid(rt, rgba_u32(0xFFFFFF, 0.96)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: wcx + sway * 0.25, Y: wcy - flame_h * 0.30 }, radiusX: 2.1 * s, radiusY: flame_h * 0.30 }, &br_in);
                        }
                    }
                    let dcx = x + w * 0.7413;
                    let dcy = y + h * 0.4375;
                    let dr = w * 0.106;
                    // Precision radial countdown ring nestled right inside the brushed-steel timer bezel!
                    let arc_r = dr * 0.98;
                    if let Some(br_tr) = solid(rt, rgba_u32(0x786A58, 0.24)) {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: dcx, Y: dcy }, radiusX: arc_r, radiusY: arc_r }, &br_tr, 2.2 * s, None);
                    }
                    if let Some(br_ac) = solid(rt, accent) {
                        let steps = (rem_frac * 36.0).round() as usize;
                        for k in 0..steps.max(1) {
                            let a0 = -FRAC_PI_2 + (k as f32 / 36.0) * TAU;
                            let a1 = -FRAC_PI_2 + ((k + 1) as f32 / 36.0) * TAU;
                            rt.DrawLine(
                                Vector2 { X: dcx + a0.cos() * arc_r, Y: dcy + a0.sin() * arc_r },
                                Vector2 { X: dcx + a1.cos() * arc_r, Y: dcy + a1.sin() * arc_r },
                                &br_ac,
                                2.4 * s,
                                stroke.as_ref(),
                            );
                        }
                    }
                    if wcfg.show_primary {
                        let pomo_disp = ext_font_family(wcfg, "Bahnschrift");
                        if let (Some(tf_t), Some(br_t)) = (
                            make_tf_1line(dw, custom_fonts, pomo_disp, 18.2 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, ext_txt(rgba_u32(0x2E261E, 0.96))),
                        ) {
                            draw_txt(rt, &format!("{:02}:{:02}", mm, ss), &tf_t, D2D_RECT_F { left: dcx - dr, top: dcy - dr * 0.46, right: dcx + dr, bottom: dcy + dr * 0.16 }, &br_t);
                        }
                        if let (Some(tf_s), Some(br_s)) = (
                            make_tf_1line(dw, custom_fonts, f_ui, 7.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, ext_txt(rgba_u32(0x6E6050, 0.92))),
                        ) {
                            draw_txt(rt, st_lbl, &tf_s, D2D_RECT_F { left: dcx - dr, top: dcy + dr * 0.14, right: dcx + dr, bottom: dcy + dr * 0.56 }, &br_s);
                        }
                    }
                    // Clean matte stoneware recess backing cleanly housing the two sculpted 3D tactile keycaps!
                    let housing_rc = sub_rect(x, y, w, h, 0.548, 0.708, 0.916, 0.892);
                    if let Some(br_hs) = solid(rt, rgba_u32(0xEAE2D2, 0.99)) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: housing_rc, radiusX: 11.0 * s, radiusY: 11.0 * s }, &br_hs);
                    }
                    // Sculpted 3D beveled ceramic keycaps with real mechanical push-down physics!
                    for (bi, (opt_rect, lbl, is_prim)) in [
                        (layout.start_btn, if rt_state.pomo_running { "Pause" } else { "Start" }, true),
                        (layout.reset_btn, "Reset", false),
                    ].into_iter().enumerate() {
                        let Some((lx0, ly0, lx1, ly1)) = opt_rect else { continue; };
                        let brc = D2D_RECT_F { left: x + lx0 * s, top: y + ly0 * s, right: x + lx1 * s, bottom: y + ly1 * s };
                        let hov = is_btn_hov(bi as u8);
                        let prs = is_btn_prs(bi as u8);
                        let (c_top, c_bot, rim) = if is_prim {
                            (
                                D2D1_COLOR_F { r: (accent.r * 1.08).min(1.0), g: (accent.g * 1.05).min(1.0), b: (accent.b * 1.02).min(1.0), a: 0.99 },
                                D2D1_COLOR_F { r: accent.r * 0.78, g: accent.g * 0.74, b: accent.b * 0.70, a: 0.99 },
                                rgba_u32(0xFFF3DC, 0.58),
                            )
                        } else {
                            (rgba_u32(0xEFE8D8, 0.99), rgba_u32(0xD2C8B2, 0.99), rgba_u32(0xFFFFFF, 0.76))
                        };
                        let cap_rc = draw_tactile_button(rt, brc, 9.0 * s, c_top, c_bot, rim, hov, prs, s);
                        if let (Some(tf_b), Some(br_b)) = (
                            make_tf_1line(dw, custom_fonts, f_ui, 9.4 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, if is_prim { rgba_u32(0xFFFDF5, 0.98) } else { rgba_u32(0x362E24, 0.94) }),
                        ) {
                            draw_txt(rt, lbl, &tf_b, cap_rc, &br_b);
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    // GUNMETAL CHRONOMETER STOPWATCH POD (Minutes Dial + Live 60fps Seconds Dial + Machined Aerospace Triggers!)
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsCockpitCluster, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    let min_pct = (mm as f32 / (if rt_state.pomo_break { 5.0 } else { 25.0 }) * 100.0).clamp(0.0, 100.0);
                    let sec_pct = ((ss as f32 + if pouring { 1.0 - t.fract() } else { 0.0 }) / 60.0 * 100.0).clamp(0.0, 100.0);
                    draw_cockpit_needle(rt, x + w * 0.2698, y + h * 0.4621, w * 0.137, min_pct, t, 0.1, s, stroke.as_ref());
                    draw_cockpit_needle(rt, x + w * 0.7281, y + h * 0.4621, w * 0.137, sec_pct, t, 1.4, s, stroke.as_ref());
                    if wcfg.show_primary {
                        let pomo_disp = ext_font_family(wcfg, "Bahnschrift");
                        if let (Some(tf_d), Some(br_d)) = (
                            make_tf_1line(dw, custom_fonts, f_mono, 8.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, ext_txt(rgba_u32(0xE2E8F0, 0.94))),
                        ) {
                            draw_txt(rt, &format!("{:02}m", mm), &tf_d, sub_rect(x, y, w, h, 0.18, 0.56, 0.36, 0.68), &br_d);
                            draw_txt(rt, &format!("{:02}s", ss), &tf_d, sub_rect(x, y, w, h, 0.64, 0.56, 0.82, 0.68), &br_d);
                        }
                        if let (Some(tf_t), Some(br_t)) = (
                            make_tf_1line(dw, custom_fonts, pomo_disp, 12.2 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            solid(rt, accent),
                        ) {
                            draw_txt(rt, &format!("{:02}:{:02}  {}", mm, ss, st_lbl), &tf_t, sub_rect(x, y, w, h, 0.165, 0.786, 0.505, 0.902), &br_t);
                        }
                    }
                    for (bi, (opt_rect, lbl, is_prim)) in [
                        (layout.start_btn, if rt_state.pomo_running { "Pause" } else { "Start" }, true),
                        (layout.reset_btn, "Reset", false),
                    ].into_iter().enumerate() {
                        let Some((lx0, ly0, lx1, ly1)) = opt_rect else { continue; };
                        let brc = D2D_RECT_F { left: x + lx0 * s, top: y + ly0 * s, right: x + lx1 * s, bottom: y + ly1 * s };
                        let hov = is_btn_hov(bi as u8);
                        let prs = is_btn_prs(bi as u8);
                        let (c_top, c_bot, rim) = if is_prim {
                            (
                                D2D1_COLOR_F { r: accent.r * 0.72, g: accent.g * 0.72, b: accent.b * 0.72, a: 0.96 },
                                D2D1_COLOR_F { r: accent.r * 0.42, g: accent.g * 0.42, b: accent.b * 0.42, a: 0.98 },
                                D2D1_COLOR_F { a: 0.78, ..accent },
                            )
                        } else {
                            (rgba_u32(0x333C4A, 0.95), rgba_u32(0x1E242E, 0.98), rgba_u32(0x94A3B8, 0.44))
                        };
                        let cap_rc = draw_tactile_button(rt, brc, 5.0 * s, c_top, c_bot, rim, hov, prs, s);
                        if let (Some(tf_b), Some(br_b)) = (
                            make_tf_1line(dw, custom_fonts, f_mono, 8.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, rgba_u32(0xF8FAFC, 0.96)),
                        ) {
                            draw_txt(rt, lbl, &tf_b, cap_rc, &br_b);
                        }
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 3. POWER & BATTERY — 3 DISTINCT THEMES:
        //    Studio: Plasma Energy Core | Stoneware: Aluminum Borosilicate Tanks | Cockpit: Gunmetal Battery Dials
        // --------------------------------------------------------------------
        ExtWidgetId::PowerDevices => {
            let (batt_pct, charging, has_batt) = query_system_power();
            let pct = (batt_pct as f32).clamp(1.0, 100.0);
            let status_txt = if !has_batt {
                "Desktop • AC Power"
            } else if charging && batt_pct >= 99 {
                "Plugged In • Full"
            } else if charging {
                "Plugged In • Charging"
            } else {
                "On Battery"
            };
            let d0 = rt_state.drives.first().map(|d| (format!("{}:", d.letter), d.pct)).unwrap_or_else(|| ("C:".to_string(), 56.0));
            let d1 = rt_state.drives.get(1).map(|d| (format!("{}:", d.letter), d.pct)).unwrap_or_else(|| ("D:".to_string(), 74.0));
            let liq_col = if charging { rgba_u32(0x22C55E, 0.96) } else if pct <= 20.0 { rgba_u32(0xEF4444, 0.96) } else { accent };

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::PowerPlasmaCore, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    let brc = sub_rect(x, y, w, h, 0.156, 0.184, 0.562, 0.488);
                    with_rounded_clip(rt, brc, 6.0 * s, |rt| {
                        let bw = (brc.right - brc.left) * (pct / 100.0).clamp(0.08, 1.0);
                        if let Some(gb) = grad_lin(rt, brc.left, brc.top, brc.left + bw, brc.top, D2D1_COLOR_F { r: liq_col.r * 0.35, g: liq_col.g * 0.45, b: liq_col.b * 0.35, a: 0.78 }, D2D1_COLOR_F { a: 0.90, ..liq_col }) {
                            rt.FillRectangle(&D2D_RECT_F { left: brc.left, top: brc.top, right: brc.left + bw, bottom: brc.bottom }, &gb);
                        }
                        draw_phosphor_trace(rt, D2D_RECT_F { left: brc.left, top: brc.top + 6.0 * s, right: brc.left + bw, bottom: brc.bottom - 6.0 * s }, 0.85, rgba_u32(0xBBF7D0, 0.92), t * 1.4, 0.0, s, stroke.as_ref());
                        if let Some(br_gl) = solid(rt, rgba_u32(0xFFFFFF, 0.24)) {
                            rt.FillRectangle(&D2D_RECT_F { left: brc.left, top: brc.top + 4.0 * s, right: brc.right, bottom: brc.top + 9.0 * s }, &br_gl);
                        }
                    });
                    if wcfg.show_primary {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0xFFFFFF, 0.95)))) {
                            draw_txt(rt, if has_batt { "BATTERY" } else { "POWER" }, &tf_h, D2D_RECT_F { left: brc.left + 14.0 * s, top: brc.top + 4.0 * s, right: brc.right, bottom: brc.top + 18.0 * s }, &br_h);
                        }
                        if let (Some(tf_p), Some(br_p)) = (make_tf_1line(dw, custom_fonts, f_disp, 17.5 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, ext_txt(rgba_u32(0xFFFFFF, 0.98)))) {
                            draw_txt(rt, &format!("{:.0}%", pct), &tf_p, D2D_RECT_F { left: brc.left, top: brc.bottom - 24.0 * s, right: brc.right - 6.0 * s, bottom: brc.bottom - 3.0 * s }, &br_p);
                        }
                        if let (Some(tf_s), Some(br_s)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.2 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, if charging { rgba_u32(0x4ADE80, 0.95) } else { ext_txt(rgba_u32(0xCBD5E1, 0.90)) })) {
                            draw_txt(rt, status_txt, &tf_s, sub_rect(x, y, w, h, 0.14, 0.62, 0.62, 0.78), &br_s);
                        }
                    }
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.686, 0.192, 0.776, 0.752), 4.0 * s, d0.1, rgba_u32(0x2DD4BF, 0.94), rgba_u32(0x0D9488, 0.98), t, 0.4, s, false);
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.818, 0.192, 0.910, 0.752), 4.0 * s, d1.1, rgba_u32(0x38BDF8, 0.94), rgba_u32(0x0284C7, 0.98), t, 2.2, s, false);
                    if wcfg.show_primary {
                        if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xE2E8F0, 0.90)))) {
                            draw_txt(rt, &format!("{}{:.0}%", d0.0, d0.1), &tf_d, sub_rect(x, y, w, h, 0.65, 0.81, 0.80, 0.93), &br_d);
                            draw_txt(rt, &format!("{}{:.0}%", d1.0, d1.1), &tf_d, sub_rect(x, y, w, h, 0.79, 0.81, 0.95, 0.93), &br_d);
                        }
                    }
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsLabTanks, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 16.0 * s, s);
                        }
                    }
                    let v0 = sub_rect(x, y, w, h, 0.140, 0.228, 0.356, 0.752);
                    let v1 = sub_rect(x, y, w, h, 0.484, 0.228, 0.702, 0.752);
                    draw_borosilicate_fluid_fill(rt, v0, 6.0 * s, pct, liq_col, rgba_u32(0x059669, 0.98), t, 0.2, s, true);
                    draw_borosilicate_fluid_fill(rt, v1, 6.0 * s, d0.1, rgba_u32(0xF59E0B, 0.94), rgba_u32(0xB45309, 0.98), t, 2.1, s, true);
                    if wcfg.show_primary {
                        if let (Some(tf_l), Some(br_l)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xF8FAFC, 0.95)))) {
                            draw_txt(rt, if has_batt { "BATTERY" } else { "AC PWR" }, &tf_l, D2D_RECT_F { left: v0.left, top: v0.top + 5.0 * s, right: v0.right, bottom: v0.top + 20.0 * s }, &br_l);
                            draw_txt(rt, &d0.0, &tf_l, D2D_RECT_F { left: v1.left, top: v1.top + 5.0 * s, right: v1.right, bottom: v1.top + 20.0 * s }, &br_l);
                        }
                        if let (Some(tf_v), Some(br_v)) = (make_tf_1line(dw, custom_fonts, f_disp, 16.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xFFFFFF, 0.98)))) {
                            draw_txt(rt, &format!("{:.0}%", pct), &tf_v, D2D_RECT_F { left: v0.left, top: v0.bottom - 26.0 * s, right: v0.right, bottom: v0.bottom - 4.0 * s }, &br_v);
                            draw_txt(rt, &format!("{:.0}%", d0.1), &tf_v, D2D_RECT_F { left: v1.left, top: v1.bottom - 26.0 * s, right: v1.right, bottom: v1.bottom - 4.0 * s }, &br_v);
                        }
                        for (bcy, txt) in [
                            (y + h * 0.365, if charging { "CHG" } else { "BAT" }),
                            (y + h * 0.655, if has_batt { "DC" } else { "AC" }),
                        ] {
                            let bcx = x + w * 0.858;
                            let br = 15.0 * s;
                            if let Some(gb) = grad_v(rt, bcy - br, bcy + br, rgba_u32(0xE2E8F0, 0.99), rgba_u32(0xBCC6D4, 0.99)) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br, radiusY: br }, &gb);
                            }
                            if let Some(br_r) = solid(rt, rgba_u32(0x64748B, 0.62)) {
                                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br, radiusY: br }, &br_r, 1.0 * s, None);
                            }
                            if let (Some(tf_b), Some(br_b)) = (make_tf_1line(dw, custom_fonts, f_mono, 7.6 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0x1E293B, 0.92))) {
                                draw_txt(rt, txt, &tf_b, D2D_RECT_F { left: bcx - br, top: bcy - 8.0 * s, right: bcx + br, bottom: bcy + 8.0 * s }, &br_b);
                            }
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsCockpitCluster, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    draw_cockpit_needle(rt, x + w * 0.2698, y + h * 0.4621, w * 0.137, pct, t, 0.1, s, stroke.as_ref());
                    draw_cockpit_needle(rt, x + w * 0.7281, y + h * 0.4621, w * 0.137, d0.1, t, 1.8, s, stroke.as_ref());
                    if wcfg.show_primary {
                        if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xE2E8F0, 0.92)))) {
                            draw_txt(rt, &format!("BAT {:.0}%", pct), &tf_d, sub_rect(x, y, w, h, 0.17, 0.56, 0.37, 0.67), &br_d);
                            draw_txt(rt, &format!("{} {:.0}%", d0.0, d0.1), &tf_d, sub_rect(x, y, w, h, 0.63, 0.56, 0.83, 0.67), &br_d);
                        }
                        let bar = sub_rect(x, y, w, h, 0.162, 0.800, 0.840, 0.888);
                        if let (Some(tf_s), Some(br_s)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, liq_col)) {
                            draw_txt(rt, status_txt, &tf_s, D2D_RECT_F { left: bar.left + 4.0 * s, top: bar.top, right: bar.left + 132.0 * s, bottom: bar.bottom }, &br_s);
                        }
                        draw_phosphor_trace(rt, D2D_RECT_F { left: bar.left + 132.0 * s, top: bar.top, right: bar.right - 3.0 * s, bottom: bar.bottom }, pct / 100.0, liq_col, t, 0.4, s, stroke.as_ref());
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 4. GPU — 3 DISTINCT THEMES:
        //    Studio: Cockpit Pod | Stoneware: Borosilicate Thermal Vials | Cockpit: Cutaway Plasma Scope
        // --------------------------------------------------------------------
        ExtWidgetId::Gpu => {
            let load = rt_state.gpu_load_pct.clamp(0.0, 100.0);
            let temp = rt_state.gpu_temp_c.clamp(25.0, 100.0);
            let temp_pct = ((temp - 25.0) / 70.0 * 100.0).clamp(5.0, 100.0);
            let vram_pct = if rt_state.vram_total_mb > 1.0 {
                (rt_state.vram_used_mb / rt_state.vram_total_mb * 100.0).clamp(5.0, 100.0)
            } else { 42.0 };

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsCockpitCluster, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    draw_cockpit_needle(rt, x + w * 0.2698, y + h * 0.4621, w * 0.137, load, t, 0.2, s, stroke.as_ref());
                    draw_cockpit_needle(rt, x + w * 0.7281, y + h * 0.4621, w * 0.137, temp_pct, t, 1.9, s, stroke.as_ref());
                    if wcfg.show_primary {
                        if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.8 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xE2E8F0, 0.92)))) {
                            draw_txt(rt, &format!("{:.0}%", load), &tf_d, sub_rect(x, y, w, h, 0.18, 0.56, 0.36, 0.67), &br_d);
                            draw_txt(rt, &format!("{:.0}°C", temp), &tf_d, sub_rect(x, y, w, h, 0.64, 0.56, 0.82, 0.67), &br_d);
                        }
                        let gpu_rc = sub_rect(x, y, w, h, 0.162, 0.800, 0.840, 0.888);
                        if let (Some(tf_g), Some(br_g)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, accent)) {
                            draw_txt(rt, &format!("GPU {:.0}°C", temp), &tf_g, D2D_RECT_F { left: gpu_rc.left + 4.0 * s, top: gpu_rc.top, right: gpu_rc.left + 64.0 * s, bottom: gpu_rc.bottom }, &br_g);
                        }
                        draw_phosphor_trace(rt, D2D_RECT_F { left: gpu_rc.left + 62.0 * s, top: gpu_rc.top, right: gpu_rc.right - 3.0 * s, bottom: gpu_rc.bottom }, load / 100.0, accent, t, 0.4, s, stroke.as_ref());
                    }
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsLabTanks, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 16.0 * s, s);
                        }
                    }
                    let v0 = sub_rect(x, y, w, h, 0.140, 0.228, 0.356, 0.752);
                    let v1 = sub_rect(x, y, w, h, 0.484, 0.228, 0.702, 0.752);
                    draw_borosilicate_fluid_fill(rt, v0, 6.0 * s, load, rgba_u32(0xF59E0B, 0.94), rgba_u32(0xB45309, 0.98), t, 0.3, s, true);
                    draw_borosilicate_fluid_fill(rt, v1, 6.0 * s, temp_pct, rgba_u32(0xEF4444, 0.94), rgba_u32(0x991B1B, 0.98), t, 1.9, s, true);
                    if wcfg.show_primary {
                        if let (Some(tf_l), Some(br_l)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xF8FAFC, 0.95)))) {
                            draw_txt(rt, "GPU LOAD", &tf_l, D2D_RECT_F { left: v0.left, top: v0.top + 5.0 * s, right: v0.right, bottom: v0.top + 20.0 * s }, &br_l);
                            draw_txt(rt, "THERMAL", &tf_l, D2D_RECT_F { left: v1.left, top: v1.top + 5.0 * s, right: v1.right, bottom: v1.top + 20.0 * s }, &br_l);
                        }
                        if let (Some(tf_v), Some(br_v)) = (make_tf_1line(dw, custom_fonts, f_disp, 15.5 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xFFFFFF, 0.98)))) {
                            draw_txt(rt, &format!("{:.0}%", load), &tf_v, D2D_RECT_F { left: v0.left, top: v0.bottom - 26.0 * s, right: v0.right, bottom: v0.bottom - 4.0 * s }, &br_v);
                            draw_txt(rt, &format!("{:.0}°C", temp), &tf_v, D2D_RECT_F { left: v1.left, top: v1.bottom - 26.0 * s, right: v1.right, bottom: v1.bottom - 4.0 * s }, &br_v);
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::PowerPlasmaCore, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    let scope = sub_rect(x, y, w, h, 0.158, 0.186, 0.560, 0.486);
                    draw_phosphor_trace(rt, scope, load / 100.0, accent, t, 0.0, s, stroke.as_ref());
                    draw_phosphor_trace(rt, scope, temp_pct / 100.0, rgba_u32(0xF97316, 0.90), t, 1.8, s, stroke.as_ref());
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.686, 0.192, 0.776, 0.752), 4.0 * s, temp_pct, rgba_u32(0xF97316, 0.94), rgba_u32(0xC2410C, 0.98), t, 0.4, s, false);
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.818, 0.192, 0.910, 0.752), 4.0 * s, vram_pct, rgba_u32(0xA855F7, 0.94), rgba_u32(0x6B21A8, 0.98), t, 2.0, s, false);
                    if wcfg.show_primary {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_mono, 11.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, accent)) {
                            draw_txt(rt, &format!("GPU {:2.0}%  •  {:2.0}°C", load, temp), &tf_h, sub_rect(x, y, w, h, 0.14, 0.59, 0.60, 0.72), &br_h);
                        }
                        if let (Some(tf_r), Some(br_r)) = (make_tf_1line(dw, custom_fonts, f_mono, 10.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0xCBD5E1, 0.94)))) {
                            draw_txt(rt, &format!("VRAM {:.1}/{:.0} GB", rt_state.vram_used_mb / 1024.0, (rt_state.vram_total_mb / 1024.0).max(1.0)), &tf_r, sub_rect(x, y, w, h, 0.14, 0.72, 0.60, 0.85), &br_r);
                        }
                        if let (Some(tf_b), Some(br_b)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xE2E8F0, 0.88))) {
                            draw_txt(rt, "TMP", &tf_b, sub_rect(x, y, w, h, 0.66, 0.81, 0.80, 0.92), &br_b);
                            draw_txt(rt, "VRM", &tf_b, sub_rect(x, y, w, h, 0.80, 0.81, 0.93, 0.92), &br_b);
                        }
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 5. NETWORK — 3 DISTINCT THEMES:
        //    Studio: Cockpit Speed Dials | Stoneware: Dual Traffic Vials | Cockpit: Dual-Beam Oscilloscope
        // --------------------------------------------------------------------
        ExtWidgetId::Network => {
            let mbps = wcfg.feats[2];
            let (dn, up, u_lbl) = if mbps {
                (rt_state.down_bps * 8.0 / 1_000_000.0, rt_state.up_bps * 8.0 / 1_000_000.0, "Mbps")
            } else {
                (rt_state.down_bps / 1_048_576.0, rt_state.up_bps / 1_048_576.0, "MB/s")
            };
            let dn_pct = (dn / (if mbps { 500.0 } else { 60.0 }) * 100.0).clamp(8.0, 96.0);
            let up_pct = (up / (if mbps { 200.0 } else { 25.0 }) * 100.0).clamp(6.0, 96.0);

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsCockpitCluster, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    draw_cockpit_needle(rt, x + w * 0.2698, y + h * 0.4621, w * 0.137, dn_pct, t, 0.3, s, stroke.as_ref());
                    draw_cockpit_needle(rt, x + w * 0.7281, y + h * 0.4621, w * 0.137, up_pct, t, 1.6, s, stroke.as_ref());
                    if wcfg.show_primary {
                        if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0x38BDF8, 0.95))) {
                            draw_txt(rt, &format!("↓{:.1}", dn), &tf_d, sub_rect(x, y, w, h, 0.17, 0.56, 0.37, 0.67), &br_d);
                        }
                        if let (Some(tf_u), Some(br_u)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xF59E0B, 0.95))) {
                            draw_txt(rt, &format!("↑{:.1}", up), &tf_u, sub_rect(x, y, w, h, 0.63, 0.56, 0.83, 0.67), &br_u);
                        }
                        let net_rc = sub_rect(x, y, w, h, 0.162, 0.800, 0.840, 0.888);
                        if let (Some(tf_n), Some(br_n)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, rgba_u32(0x38BDF8, 0.95))) {
                            draw_txt(rt, u_lbl, &tf_n, D2D_RECT_F { left: net_rc.left + 4.0 * s, top: net_rc.top, right: net_rc.left + 42.0 * s, bottom: net_rc.bottom }, &br_n);
                        }
                        let wr = D2D_RECT_F { left: net_rc.left + 40.0 * s, top: net_rc.top, right: net_rc.right - 3.0 * s, bottom: net_rc.bottom };
                        draw_phosphor_trace(rt, wr, (dn_pct / 100.0).clamp(0.18, 0.95), rgba_u32(0x38BDF8, 0.96), t, 0.0, s, stroke.as_ref());
                        draw_phosphor_trace(rt, wr, (up_pct / 100.0).clamp(0.12, 0.85), rgba_u32(0xF59E0B, 0.92), t, 1.9, s, stroke.as_ref());
                    }
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsLabTanks, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 16.0 * s, s);
                        }
                    }
                    let v0 = sub_rect(x, y, w, h, 0.140, 0.228, 0.356, 0.752);
                    let v1 = sub_rect(x, y, w, h, 0.484, 0.228, 0.702, 0.752);
                    draw_borosilicate_fluid_fill(rt, v0, 6.0 * s, dn_pct, rgba_u32(0x38BDF8, 0.94), rgba_u32(0x0369A1, 0.98), t, 0.2, s, true);
                    draw_borosilicate_fluid_fill(rt, v1, 6.0 * s, up_pct, rgba_u32(0xF59E0B, 0.94), rgba_u32(0xB45309, 0.98), t, 2.3, s, true);
                    if wcfg.show_primary {
                        if let (Some(tf_l), Some(br_l)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xF8FAFC, 0.95)))) {
                            draw_txt(rt, "DOWN", &tf_l, D2D_RECT_F { left: v0.left, top: v0.top + 5.0 * s, right: v0.right, bottom: v0.top + 20.0 * s }, &br_l);
                            draw_txt(rt, "UP", &tf_l, D2D_RECT_F { left: v1.left, top: v1.top + 5.0 * s, right: v1.right, bottom: v1.top + 20.0 * s }, &br_l);
                        }
                        if let (Some(tf_v), Some(br_v)) = (make_tf_1line(dw, custom_fonts, f_disp, 14.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xFFFFFF, 0.98)))) {
                            draw_txt(rt, &format!("{:.1}", dn), &tf_v, D2D_RECT_F { left: v0.left, top: v0.bottom - 26.0 * s, right: v0.right, bottom: v0.bottom - 4.0 * s }, &br_v);
                            draw_txt(rt, &format!("{:.1}", up), &tf_v, D2D_RECT_F { left: v1.left, top: v1.bottom - 26.0 * s, right: v1.right, bottom: v1.bottom - 4.0 * s }, &br_v);
                        }
                        let ping_s = format!("{}ms", rt_state.ping_ms);
                        for (bcy, txt) in [(y + h * 0.365, u_lbl), (y + h * 0.655, ping_s.as_str())] {
                            let bcx = x + w * 0.858;
                            let br = 15.0 * s;
                            if let Some(gb) = grad_v(rt, bcy - br, bcy + br, rgba_u32(0xE2E8F0, 0.99), rgba_u32(0xBCC6D4, 0.99)) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br, radiusY: br }, &gb);
                            }
                            if let Some(br_r) = solid(rt, rgba_u32(0x64748B, 0.62)) {
                                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br, radiusY: br }, &br_r, 1.0 * s, None);
                            }
                            if let (Some(tf_u), Some(br_u)) = (make_tf_1line(dw, custom_fonts, f_mono, 7.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0x1E293B, 0.92))) {
                                draw_txt(rt, txt, &tf_u, D2D_RECT_F { left: bcx - br, top: bcy - 8.0 * s, right: bcx + br, bottom: bcy + 8.0 * s }, &br_u);
                            }
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::PowerPlasmaCore, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    let scope = sub_rect(x, y, w, h, 0.158, 0.186, 0.560, 0.486);
                    draw_phosphor_trace(rt, scope, dn_pct / 100.0, rgba_u32(0x38BDF8, 0.96), t, 0.0, s, stroke.as_ref());
                    draw_phosphor_trace(rt, scope, up_pct / 100.0, rgba_u32(0xF59E0B, 0.92), t, 2.2, s, stroke.as_ref());
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.686, 0.192, 0.776, 0.752), 4.0 * s, dn_pct, rgba_u32(0x38BDF8, 0.94), rgba_u32(0x0284C7, 0.98), t, 0.1, s, false);
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.818, 0.192, 0.910, 0.752), 4.0 * s, up_pct, rgba_u32(0xF59E0B, 0.94), rgba_u32(0xB45309, 0.98), t, 2.0, s, false);
                    if wcfg.show_primary {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_mono, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, rgba_u32(0x38BDF8, 0.96))) {
                            draw_txt(rt, &format!("↓ {:.1} {}", dn, u_lbl), &tf_h, sub_rect(x, y, w, h, 0.14, 0.59, 0.60, 0.72), &br_h);
                        }
                        if let (Some(tf_r), Some(br_r)) = (make_tf_1line(dw, custom_fonts, f_mono, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, rgba_u32(0xF59E0B, 0.96))) {
                            draw_txt(rt, &format!("↑ {:.1} {}  • {}ms", up, u_lbl, rt_state.ping_ms), &tf_r, sub_rect(x, y, w, h, 0.14, 0.72, 0.60, 0.85), &br_r);
                        }
                        if let (Some(tf_b), Some(br_b)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xE2E8F0, 0.88))) {
                            draw_txt(rt, "DN", &tf_b, sub_rect(x, y, w, h, 0.66, 0.81, 0.80, 0.92), &br_b);
                            draw_txt(rt, "UP", &tf_b, sub_rect(x, y, w, h, 0.80, 0.81, 0.93, 0.92), &br_b);
                        }
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 6. DRIVES — 3 DISTINCT THEMES:
        //    Studio: Aluminum Borosilicate Vials | Stoneware: Ceramic Gauge Rack | Cockpit: Titanium Storage Core
        // --------------------------------------------------------------------
        ExtWidgetId::Drives => {
            let d0 = rt_state.drives.first().map(|d| (format!("{}:", d.letter), d.pct, d.used_gb, d.total_gb)).unwrap_or_else(|| ("C:".to_string(), 56.0, 268.0, 476.0));
            let d1 = rt_state.drives.get(1).map(|d| (format!("{}:", d.letter), d.pct, d.used_gb, d.total_gb)).unwrap_or_else(|| ("D:".to_string(), 74.0, 740.0, 1000.0));

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsLabTanks, card_rc, 1.0) {
                            draw_fallback_chassis(rt, card_rc, 14.0 * s, rgba_u32(0xCBD5E1, 0.96), rgba_u32(0x94A3B8, 0.98), rgba_u32(0xFFFFFF, 0.30), s);
                        }
                    }
                    for (u0, u1, lbl, pct, c0, c1, ph) in [
                        (0.140f32, 0.356f32, d0.0.as_str(), d0.1, rgba_u32(0x38BDF8, 0.94), rgba_u32(0x0284C7, 0.98), 0.3f32),
                        (0.484f32, 0.702f32, d1.0.as_str(), d1.1, rgba_u32(0xA855F7, 0.94), rgba_u32(0x7E22CE, 0.98), 2.1f32),
                    ] {
                        let vrc = sub_rect(x, y, w, h, u0, 0.228, u1, 0.752);
                        draw_borosilicate_fluid_fill(rt, vrc, 6.0 * s, pct, c0, c1, t, ph, s, true);
                        if wcfg.show_primary {
                            if let (Some(tf_l), Some(br_l)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.5 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xF8FAFC, 0.94)))) {
                                draw_txt(rt, lbl, &tf_l, D2D_RECT_F { left: vrc.left, top: vrc.top + 6.0 * s, right: vrc.right, bottom: vrc.top + 22.0 * s }, &br_l);
                            }
                            if let (Some(tf_v), Some(br_v)) = (make_tf_1line(dw, custom_fonts, f_disp, 16.5 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xFFFFFF, 0.98)))) {
                                draw_txt(rt, &format!("{:.0}%", pct), &tf_v, D2D_RECT_F { left: vrc.left, top: vrc.bottom - 28.0 * s, right: vrc.right, bottom: vrc.bottom - 5.0 * s }, &br_v);
                            }
                        }
                    }
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        draw_stoneware_slab(rt, card_rc, 20.0 * s, s);
                    }
                    if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_ui, 11.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0x2E2A24, 0.94)))) {
                        draw_txt(rt, "STORAGE DRIVES", &tf_h, D2D_RECT_F { left: x + 20.0 * s, top: y + 14.0 * s, right: x + w - 20.0 * s, bottom: y + 34.0 * s }, &br_h);
                    }
                    for (idx, (lbl, pct, used, tot, col)) in [
                        (d0.0.as_str(), d0.1, d0.2, d0.3, accent),
                        (d1.0.as_str(), d1.1, d1.2, d1.3, rgba_u32(0x4D7C5B, 0.96)),
                    ].into_iter().enumerate() {
                        let ry = y + (46.0 + idx as f32 * 66.0) * s;
                        let box_rc = D2D_RECT_F { left: x + 18.0 * s, top: ry, right: x + w - 18.0 * s, bottom: ry + 56.0 * s };
                        if let Some(br_b) = solid(rt, rgba_u32(0xFAF6EC, 0.94)) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: box_rc, radiusX: 12.0 * s, radiusY: 12.0 * s }, &br_b);
                        }
                        if wcfg.show_primary {
                            if let (Some(tf_l), Some(br_l)) = (make_tf_1line(dw, custom_fonts, f_disp, 12.5 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0x2E2A24, 0.96)))) {
                                draw_txt(rt, &format!("Local Disk ({})", lbl), &tf_l, D2D_RECT_F { left: box_rc.left + 12.0 * s, top: box_rc.top + 6.0 * s, right: box_rc.right - 84.0 * s, bottom: box_rc.top + 26.0 * s }, &br_l);
                            }
                            if let (Some(tf_g), Some(br_g)) = (make_tf_1line(dw, custom_fonts, f_mono, 9.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, rgba_u32(0x6E6558, 0.92))) {
                                draw_txt(rt, &format!("{:.0}/{:.0} GB", used, tot), &tf_g, D2D_RECT_F { left: box_rc.right - 110.0 * s, top: box_rc.top + 6.0 * s, right: box_rc.right - 12.0 * s, bottom: box_rc.top + 26.0 * s }, &br_g);
                            }
                        }
                        let tr_rc = D2D_RECT_F { left: box_rc.left + 12.0 * s, top: box_rc.top + 33.0 * s, right: box_rc.right - 52.0 * s, bottom: box_rc.top + 43.0 * s };
                        if let Some(br_t) = solid(rt, rgba_u32(0xDDD3BC, 0.95)) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: tr_rc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &br_t);
                        }
                        let fw = (tr_rc.right - tr_rc.left) * (pct / 100.0).clamp(0.05, 1.0);
                        if let Some(br_f) = solid(rt, col) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: tr_rc.left, top: tr_rc.top, right: tr_rc.left + fw, bottom: tr_rc.bottom }, radiusX: 5.0 * s, radiusY: 5.0 * s }, &br_f);
                        }
                        if wcfg.show_primary {
                            if let (Some(tf_p), Some(br_p)) = (make_tf_1line(dw, custom_fonts, f_mono, 10.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, col)) {
                                draw_txt(rt, &format!("{:.0}%", pct), &tf_p, D2D_RECT_F { left: tr_rc.right + 4.0 * s, top: box_rc.top + 28.0 * s, right: box_rc.right - 12.0 * s, bottom: box_rc.top + 48.0 * s }, &br_p);
                            }
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::PowerPlasmaCore, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    let scope = sub_rect(x, y, w, h, 0.158, 0.186, 0.560, 0.486);
                    draw_phosphor_trace(rt, scope, d0.1 / 100.0, rgba_u32(0x2DD4BF, 0.96), t, 0.2, s, stroke.as_ref());
                    draw_phosphor_trace(rt, scope, d1.1 / 100.0, rgba_u32(0x38BDF8, 0.90), t, 2.4, s, stroke.as_ref());
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.686, 0.192, 0.776, 0.752), 4.0 * s, d0.1, rgba_u32(0x2DD4BF, 0.94), rgba_u32(0x0D9488, 0.98), t, 0.4, s, false);
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.818, 0.192, 0.910, 0.752), 4.0 * s, d1.1, rgba_u32(0x38BDF8, 0.94), rgba_u32(0x0284C7, 0.98), t, 2.2, s, false);
                    if wcfg.show_primary {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_mono, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, rgba_u32(0x2DD4BF, 0.96))) {
                            draw_txt(rt, &format!("{} {:.0}/{:.0} GB", d0.0, d0.2, d0.3), &tf_h, sub_rect(x, y, w, h, 0.14, 0.59, 0.61, 0.72), &br_h);
                        }
                        if let (Some(tf_r), Some(br_r)) = (make_tf_1line(dw, custom_fonts, f_mono, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, rgba_u32(0x38BDF8, 0.96))) {
                            draw_txt(rt, &format!("{} {:.0}/{:.0} GB", d1.0, d1.2, d1.3), &tf_r, sub_rect(x, y, w, h, 0.14, 0.72, 0.61, 0.85), &br_r);
                        }
                        if let (Some(tf_b), Some(br_b)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xE2E8F0, 0.90))) {
                            draw_txt(rt, &d0.0, &tf_b, sub_rect(x, y, w, h, 0.66, 0.81, 0.80, 0.92), &br_b);
                            draw_txt(rt, &d1.0, &tf_b, sub_rect(x, y, w, h, 0.80, 0.81, 0.93, 0.92), &br_b);
                        }
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 7. LUNAR DIAL — 3 BESPOKE COLLECTOR MEDALLIONS & REAL PHASE NAMES!
        //    Studio: Midnight Brass Orrery | Stoneware: Ivory Astrolabe | Cockpit: Obsidian Eclipse Bezel
        // --------------------------------------------------------------------
        ExtWidgetId::LunarDial => {
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let r = w.min(h) * 0.48;
            let st_l = GetLocalTime();
            let base_phase = lunar_phase_0_to_1(st_l.wYear as i32, st_l.wMonth as u32, st_l.wDay as u32);
            let phase = (base_phase + (wcfg.mode_idx as f32) * 0.18).fract();
            let phase_lbl = lunar_phase_name(phase);

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::LunarPlanetariumOrrery, card_rc, 1.0) {
                            if let Some(rg) = grad_rad(rt, cx, cy, r, r, rgba_u32(0x131B36, 0.98), rgba_u32(0x060914, 0.99)) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r }, &rg);
                            }
                        }
                    }
                    let mr = r * 0.22;
                    let sh_off = if phase <= 0.5 {
                        -(phase / 0.5) * (mr * 2.08)
                    } else {
                        ((1.0 - phase) / 0.5) * (mr * 2.08)
                    };
                    with_circle_clip(rt, cx, cy, mr, |rt| {
                        if let Some(br_sh) = solid(rt, rgba_u32(0x090D1A, 0.82)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx + sh_off, Y: cy }, radiusX: mr * 1.02, radiusY: mr * 1.02 }, &br_sh);
                        }
                    });
                    if wcfg.show_icon {
                        for (rf, spd, ph, pr, col) in [
                            (0.45f32, 0.65f32, 0.2f32, 3.0f32, rgba_u32(0xF59E0B, 0.98)),
                            (0.60f32, -0.40f32, 2.0f32, 3.8f32, accent),
                            (0.75f32, 0.24f32, 4.4f32, 2.8f32, rgba_u32(0xE0E7FF, 0.95)),
                        ] {
                            let a = t * spd + ph;
                            let px = cx + a.cos() * r * rf;
                            let py = cy + a.sin() * r * rf;
                            if let Some(rg) = grad_rad(rt, px, py, pr * 2.5 * s, pr * 2.5 * s, D2D1_COLOR_F { a: 0.45, ..col }, D2D1_COLOR_F { a: 0.0, ..col }) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: pr * 2.5 * s, radiusY: pr * 2.5 * s }, &rg);
                            }
                            if let Some(br_p) = solid(rt, col) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: pr * s, radiusY: pr * s }, &br_p);
                            }
                        }
                    }
                    if wcfg.show_footer {
                        let prc = sub_rect(x, y, w, h, 0.17, 0.78, 0.83, 0.895);
                        if let Some(br_bg) = solid(rt, rgba_u32(0x090F1E, 0.84)) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: prc, radiusX: 8.5 * s, radiusY: 8.5 * s }, &br_bg);
                        }
                        if let Some(br_bd) = solid(rt, rgba_u32(0xD8B476, 0.56)) {
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: prc, radiusX: 8.5 * s, radiusY: 8.5 * s }, &br_bd, 0.85 * s, None);
                        }
                        if let (Some(tf_p), Some(br_p)) = (
                            make_tf_1line(dw, custom_fonts, f_ui, 8.8 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, ext_txt(rgba_u32(0xF6DFB0, 0.96))),
                        ) {
                            draw_txt(rt, phase_lbl, &tf_p, prc, &br_p);
                        }
                    }
                }
                KineticExtVariant::LiquidTank => {
                    // CARVED WARM-IVORY PORCELAIN & ROSE-BRASS ASTROLABE MEDALLION!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::LunarIvoryAstrolabe, card_rc, 1.0) {
                            if let Some(rg) = grad_rad(rt, cx - r * 0.2, cy - r * 0.2, r * 1.15, r * 1.15, rgba_u32(0xF5EFE0, 0.99), rgba_u32(0xD8CCB3, 0.99)) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r }, &rg);
                            }
                        }
                    }
                    // Porcelain moon disc + live astronomical terminator strictly inside center bronze well (r = w*0.202)
                    let mr = w.min(h) * 0.198;
                    if let Some(gm) = grad_rad(rt, cx - mr * 0.25, cy - mr * 0.25, mr * 1.25, mr * 1.25, rgba_u32(0xFFFDF5, 0.98), rgba_u32(0xE8D8B5, 0.96)) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: mr, radiusY: mr }, &gm);
                    }
                    with_circle_clip(rt, cx, cy, mr, |rt| {
                        let sh_off = if phase <= 0.5 {
                            -(phase / 0.5) * (mr * 2.08)
                        } else {
                            ((1.0 - phase) / 0.5) * (mr * 2.08)
                        };
                        if let Some(br_sh) = solid(rt, rgba_u32(0x2B2219, 0.90)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx + sh_off, Y: cy }, radiusX: mr * 1.02, radiusY: mr * 1.02 }, &br_sh);
                        }
                    });
                    if wcfg.show_icon {
                        for (rf, spd, ph, col) in [
                            (0.32f32, 0.50f32, 0.5f32, accent),
                            (0.41f32, -0.30f32, 2.6f32, rgba_u32(0xC9985A, 0.96)),
                        ] {
                            let a = t * spd + ph;
                            let px = cx + a.cos() * w.min(h) * rf;
                            let py = cy + a.sin() * w.min(h) * rf;
                            if let Some(br_p) = solid(rt, col) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: 3.1 * s, radiusY: 3.1 * s }, &br_p);
                            }
                        }
                    }
                    if wcfg.show_footer {
                        // Sculpted ivory porcelain plaque cartouche cleanly framing the phase name over the rose-brass rings!
                        let cart_rc = sub_rect(x, y, w, h, 0.19, 0.785, 0.81, 0.895);
                        if let Some(br_bg) = solid(rt, rgba_u32(0xF6EFE0, 0.95)) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cart_rc, radiusX: 8.5 * s, radiusY: 8.5 * s }, &br_bg);
                        }
                        if let Some(br_bd) = solid(rt, rgba_u32(0xC29664, 0.72)) {
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cart_rc, radiusX: 8.5 * s, radiusY: 8.5 * s }, &br_bd, 0.9 * s, None);
                        }
                        if let (Some(tf_p), Some(br_p)) = (
                            make_tf_1line(dw, custom_fonts, f_ui, 8.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, ext_txt(rgba_u32(0x3B2D1F, 0.96))),
                        ) {
                            draw_txt(rt, phase_lbl, &tf_p, cart_rc, &br_p);
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    // KNURLED TITANIUM & FORGED-CARBON ECLIPSE BEZEL!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::LunarObsidianEclipse, card_rc, 1.0) {
                            if let Some(rg) = grad_rad(rt, cx, cy, r, r, rgba_u32(0x141D2B, 0.99), rgba_u32(0x070A12, 0.99)) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r }, &rg);
                            }
                        }
                    }
                    // Luminous silver-ice eclipse disc + corona inside deep sapphire center well (r = w*0.215)
                    let mr = w.min(h) * 0.210;
                    if let Some(rg_cor) = grad_rad(rt, cx, cy, mr * 1.24, mr * 1.24, D2D1_COLOR_F { a: 0.34, ..accent }, D2D1_COLOR_F { a: 0.0, ..accent }) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: mr * 1.24, radiusY: mr * 1.24 }, &rg_cor);
                    }
                    if let Some(gm) = grad_rad(rt, cx - mr * 0.2, cy - mr * 0.2, mr * 1.2, mr * 1.2, rgba_u32(0xF8FAFC, 0.98), rgba_u32(0x94A3B8, 0.94)) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: mr, radiusY: mr }, &gm);
                    }
                    with_circle_clip(rt, cx, cy, mr, |rt| {
                        let sh_off = if phase <= 0.5 {
                            -(phase / 0.5) * (mr * 2.08)
                        } else {
                            ((1.0 - phase) / 0.5) * (mr * 2.08)
                        };
                        if let Some(br_sh) = solid(rt, rgba_u32(0x060B14, 0.93)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx + sh_off, Y: cy }, radiusX: mr * 1.02, radiusY: mr * 1.02 }, &br_sh);
                        }
                    });
                    if wcfg.show_icon {
                        let a = t * 0.65;
                        let px = cx + a.cos() * w.min(h) * 0.34;
                        let py = cy + a.sin() * w.min(h) * 0.34;
                        if let Some(rg) = grad_rad(rt, px, py, 7.5 * s, 7.5 * s, D2D1_COLOR_F { a: 0.50, ..accent }, D2D1_COLOR_F { a: 0.0, ..accent }) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: 7.5 * s, radiusY: 7.5 * s }, &rg);
                        }
                        if let Some(br_p) = solid(rt, rgba_u32(0xF8FAFC, 0.98)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: px, Y: py }, radiusX: 2.7 * s, radiusY: 2.7 * s }, &br_p);
                        }
                    }
                    if wcfg.show_footer {
                        let arc_rc = sub_rect(x, y, w, h, 0.19, 0.785, 0.81, 0.895);
                        if let Some(br_bg) = solid(rt, rgba_u32(0x0A0F1A, 0.88)) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: arc_rc, radiusX: 8.5 * s, radiusY: 8.5 * s }, &br_bg);
                        }
                        if let Some(br_bd) = solid(rt, rgba_u32(0x94A3B8, 0.45)) {
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: arc_rc, radiusX: 8.5 * s, radiusY: 8.5 * s }, &br_bd, 0.85 * s, None);
                        }
                        if let (Some(tf_p), Some(br_p)) = (
                            make_tf_1line(dw, custom_fonts, f_ui, 8.6 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                            solid(rt, ext_txt(rgba_u32(0xEEF2F8, 0.96))),
                        ) {
                            draw_txt(rt, phase_lbl, &tf_p, arc_rc, &br_p);
                        }
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 8. GREETING — 3 DISTINCT THEMES:
        //    Studio: Bioluminescent Aquarium | Stoneware: Matcha Study Journal | Cockpit: Smoked Prism Night Deck
        // --------------------------------------------------------------------
        ExtWidgetId::Greeting => {
            let st_now = GetLocalTime();
            let g_lbl = format!("{}, {}", crate::i18n::tr_greeting(st_now.wHour), rt_state.user_name);
            let (q_txt, _) = quote_for_category(wcfg.mode_idx, rt_state.quote_idx);

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::AmbientAquariumWorld, card_rc, 1.0) {
                            draw_fallback_chassis(rt, card_rc, 18.0 * s, rgba_u32(0x14455A, 0.96), rgba_u32(0x091F2E, 0.98), rgba_u32(0x38BDF8, 0.35), s);
                        }
                    }
                    let inner = D2D_RECT_F { left: x + 14.0 * s, top: y + 14.0 * s, right: x + w - 14.0 * s, bottom: y + h - 14.0 * s };
                    with_rounded_clip(rt, inner, 12.0 * s, |rt| {
                        let p1 = 0.72 + 0.28 * (t * 2.1).sin();
                        if let Some(rg1) = grad_rad(rt, x + w * 0.36, y + h * 0.52, 38.0 * s * p1, 34.0 * s * p1, rgba_u32(0xC084FC, 0.28 * p1), rgba_u32(0x38BDF8, 0.0)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + w * 0.36, Y: y + h * 0.52 }, radiusX: 38.0 * s * p1, radiusY: 34.0 * s * p1 }, &rg1);
                        }
                        if let Some(br_b) = solid(rt, rgba_u32(0xE0F2FE, 0.52)) {
                            for i in 0..10usize {
                                let seed = i as f32 * 1.63;
                                let rise = (t * (0.22 + (i % 3) as f32 * 0.08) + seed).fract();
                                let bx = inner.left + ((i as f32 * 33.0) % (w - 36.0 * s)) + (t * 1.9 + seed).sin() * 4.0 * s;
                                let by = inner.bottom - rise * (h - 28.0 * s);
                                let br = (1.2 + (i % 3) as f32 * 0.8) * s;
                                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bx, Y: by }, radiusX: br, radiusY: br }, &br_b, 0.9 * s, None);
                            }
                        }
                    });
                    if wcfg.show_header || wcfg.show_primary {
                        let pill_rc = sub_rect(x, y, w, h, 0.08, 0.64, 0.92, 0.90);
                        if let Some(br_p) = solid(rt, rgba_u32(0x071A26, 0.70)) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: pill_rc, radiusX: 10.0 * s, radiusY: 10.0 * s }, &br_p);
                        }
                        if wcfg.show_header {
                            if let (Some(tf_g), Some(br_g)) = (make_tf_1line(dw, custom_fonts, f_disp, 12.8 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0xFFFFFF, 0.98)))) {
                                draw_txt(rt, &g_lbl, &tf_g, D2D_RECT_F { left: pill_rc.left + 10.0 * s, top: pill_rc.top + 3.0 * s, right: pill_rc.right - 10.0 * s, bottom: pill_rc.top + 23.0 * s }, &br_g);
                            }
                        }
                        if wcfg.show_primary {
                            if let (Some(tf_q), Some(br_q)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.4 * fs_mul * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, rgba_u32(0xBAE6FD, 0.94))) {
                                draw_txt(rt, q_txt, &tf_q, D2D_RECT_F { left: pill_rc.left + 10.0 * s, top: pill_rc.top + 23.0 * s, right: pill_rc.right - 10.0 * s, bottom: pill_rc.bottom - 3.0 * s }, &br_q);
                            }
                        }
                    }
                }
                KineticExtVariant::LiquidTank => {
                    // WARM CERAMIC MATCHA STUDY JOURNAL
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::NotesCeramicDesk, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 18.0 * s, s);
                        }
                    }
                    let card_in = sub_rect(x, y, w, h, 0.148, 0.235, 0.564, 0.760);
                    if wcfg.show_header {
                        if let (Some(tf_g), Some(br_g)) = (make_tf_1line(dw, custom_fonts, f_disp, 11.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, accent)) {
                            draw_txt(rt, &g_lbl, &tf_g, D2D_RECT_F { left: card_in.left + 4.0 * s, top: card_in.top + 8.0 * s, right: card_in.right - 4.0 * s, bottom: card_in.top + 28.0 * s }, &br_g);
                        }
                    }
                    if wcfg.show_primary {
                        // Wrap quote cleanly across 3 short lines on the cream index card
                        let words: Vec<&str> = q_txt.split_whitespace().collect();
                        let mut lines: Vec<String> = Vec::new();
                        let mut cur = String::new();
                        for wd in words {
                            if cur.len() + wd.len() + 1 > 21 && !cur.is_empty() {
                                lines.push(cur);
                                cur = wd.to_string();
                                if lines.len() >= 3 { break; }
                            } else {
                                if !cur.is_empty() { cur.push(' '); }
                                cur.push_str(wd);
                            }
                        }
                        if !cur.is_empty() && lines.len() < 4 { lines.push(cur); }
                        if let (Some(tf_q), Some(br_q)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.2 * fs_mul * s, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0x2E2A24, 0.94)))) {
                            for (li, ln) in lines.iter().take(4).enumerate() {
                                let ly = card_in.top + (34.0 + li as f32 * 16.0) * s;
                                draw_txt(rt, ln, &tf_q, D2D_RECT_F { left: card_in.left + 4.0 * s, top: ly, right: card_in.right - 4.0 * s, bottom: ly + 16.0 * s }, &br_q);
                            }
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    // SMOKED PRISM AURORA NIGHT DECK
                    let inner = D2D_RECT_F { left: x + 12.0 * s, top: y + 12.0 * s, right: x + w - 12.0 * s, bottom: y + h - 12.0 * s };
                    draw_aurora_ribbons_interior(rt, inner, 26.0 * s, accent, 0.36, true, t, s);
                    if wcfg.show_plate && tr_card.visible {
                        let _ = draw_plate(rt, KineticPlate::MusicAuroraShell, card_rc, 0.68);
                    }
                    if wcfg.show_header {
                        if let (Some(tf_g), Some(br_g)) = (make_tf_1line(dw, custom_fonts, f_disp, 17.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xFFFFFF, 0.99)))) {
                            draw_txt(rt, &g_lbl, &tf_g, sub_rect(x, y, w, h, 0.12, 0.28, 0.88, 0.48), &br_g);
                        }
                    }
                    if wcfg.show_primary {
                        if let (Some(tf_q), Some(br_q)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xE2E8F0, 0.92))) {
                            draw_txt(rt, q_txt, &tf_q, sub_rect(x, y, w, h, 0.12, 0.52, 0.88, 0.72), &br_q);
                        }
                    }
                }
            }
            if wcfg.feats[4] {
                let brc = D2D_RECT_F { left: x + (lw - 46.0) * s, top: y + 18.0 * s, right: x + (lw - 18.0) * s, bottom: y + 42.0 * s };
                if let Some(br_b) = solid(rt, if is_btn_hov(0) { accent } else { rgba_u32(0x0B101A, 0.56) }) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: brc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_b);
                }
                if let (Some(tf_b), Some(br_t)) = (make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 11.5 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xFFFFFF, 0.95))) {
                    draw_txt(rt, "↻", &tf_b, brc, &br_t);
                }
            }
        }

        // --------------------------------------------------------------------
        // 9. YEAR MATRIX — 3 BESPOKE NANO BANANA 3D HARDWARE BOARDS!
        //    Studio: Swiss Aluminum Perpetual Board | Stoneware: Japanese Walnut Pegboard | Cockpit: Titanium LED Matrix
        // --------------------------------------------------------------------
        ExtWidgetId::YearMatrix => {
            let st_y = GetLocalTime();
            let yr = st_y.wYear as i32;
            let (day_of_yr, total_days) = day_of_year_info(yr, st_y.wMonth as u32, st_y.wDay as u32);
            let pct = (day_of_yr as f32 / total_days.max(1) as f32) * 100.0;
            let days_left = total_days.saturating_sub(day_of_yr);
            let metric_txt = if wcfg.mode_idx % 2 == 1 {
                format!("{} · {}d left", yr, days_left)
            } else {
                format!("{} · {:.1}%", yr, pct)
            };

            match variant {
                KineticExtVariant::LivingWorld => {
                    // SWISS BRUSHED SILVER ALUMINUM PERPETUAL CALENDAR BOARD!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::YearPerpetualBoard, card_rc, 1.0) {
                            draw_fallback_chassis(rt, card_rc, 18.0 * s, rgba_u32(0xCBD5E1, 0.96), rgba_u32(0x94A3B8, 0.98), rgba_u32(0xFFFFFF, 0.35), s);
                        }
                    }
                    // Top dark anodized header channel (u=0.11..0.89, v=0.11..0.24)
                    if wcfg.show_header {
                        let hdr_rc = sub_rect(x, y, w, h, 0.135, 0.118, 0.865, 0.236);
                        if let (Some(tf_h), Some(br_h)) = (
                            make_tf_1line(dw, custom_fonts, ext_font_family(wcfg, "Bahnschrift"), 11.4 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            solid(rt, ext_txt(rgba_u32(0xF8FAFC, 0.98))),
                        ) {
                            draw_txt(rt, &metric_txt, &tf_h, hdr_rc, &br_h);
                        }
                        if let (Some(tf_r), Some(br_r)) = (
                            make_tf_1line(dw, custom_fonts, f_mono, 8.8 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                            solid(rt, accent),
                        ) {
                            draw_txt(rt, &format!("DAY {}/{}", day_of_yr, total_days), &tf_r, hdr_rc, &br_r);
                        }
                    }
                    // Lower recessed dark matrix bay (u=0.105..0.895, v=0.315..0.875)
                    let grid_rc = sub_rect(x, y, w, h, 0.125, 0.335, 0.875, 0.855);
                    draw_year_matrix_grid(rt, grid_rc, day_of_yr, total_days, accent, rgba_u32(0xFFFFFF, 0.99), rgba_u32(0x94A3B8, 0.28), t, s);
                }
                KineticExtVariant::LiquidTank => {
                    // JAPANESE SPECKLED STONEWARE & INLAID WALNUT PEGBOARD TRAY!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::YearCeramicPegboard, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 20.0 * s, s);
                        }
                    }
                    // Top speckled stoneware ceramic header (u=0.08..0.92, v=0.04..0.22)
                    if wcfg.show_header {
                        let hdr_rc = sub_rect(x, y, w, h, 0.115, 0.075, 0.885, 0.215);
                        if let (Some(tf_h), Some(br_h)) = (
                            make_tf_1line(dw, custom_fonts, ext_font_family(wcfg, "Bahnschrift"), 12.2 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            solid(rt, ext_txt(rgba_u32(0x362C22, 0.96))),
                        ) {
                            draw_txt(rt, &metric_txt, &tf_h, hdr_rc, &br_h);
                        }
                        if let (Some(tf_r), Some(br_r)) = (
                            make_tf_1line(dw, custom_fonts, f_mono, 8.8 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                            solid(rt, accent),
                        ) {
                            draw_txt(rt, &format!("DAY {}/{}", day_of_yr, total_days), &tf_r, hdr_rc, &br_r);
                        }
                    }
                    // Walnut-framed ivory linen pegboard bay (u=0.115..0.885, v=0.34..0.86)
                    let grid_rc = sub_rect(x, y, w, h, 0.132, 0.365, 0.868, 0.840);
                    draw_year_matrix_grid(rt, grid_rc, day_of_yr, total_days, accent, rgba_u32(0x2E2218, 0.98), rgba_u32(0xB8AD98, 0.56), t, s);
                }
                KineticExtVariant::Oscilloscope => {
                    // CNC GUNMETAL TITANIUM & BRASS-BOLT SMOKED-GLASS LED CONSOLE!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::YearTitaniumLedMatrix, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 18.0 * s, accent, s);
                        }
                    }
                    // Top smoked glass status rail (u=0.12..0.88, v=0.11..0.23)
                    if wcfg.show_header {
                        let hdr_rc = sub_rect(x, y, w, h, 0.145, 0.118, 0.855, 0.228);
                        if let (Some(tf_h), Some(br_h)) = (
                            make_tf_1line(dw, custom_fonts, f_mono, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING),
                            solid(rt, accent),
                        ) {
                            draw_txt(rt, &metric_txt, &tf_h, hdr_rc, &br_h);
                        }
                        if let (Some(tf_r), Some(br_r)) = (
                            make_tf_1line(dw, custom_fonts, f_mono, 8.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING),
                            solid(rt, ext_txt(rgba_u32(0xE8C88A, 0.92))),
                        ) {
                            draw_txt(rt, &format!("D{:03}/{}", day_of_yr, total_days), &tf_r, hdr_rc, &br_r);
                        }
                    }
                    // Lower smoked glass LED matrix bay (u=0.115..0.885, v=0.31..0.87)
                    let grid_rc = sub_rect(x, y, w, h, 0.135, 0.335, 0.865, 0.850);
                    draw_year_matrix_grid(rt, grid_rc, day_of_yr, total_days, accent, rgba_u32(0xF8FAFC, 0.99), rgba_u32(0x475569, 0.50), t, s);
                }
            }
        }

        // --------------------------------------------------------------------
        // 10. NOTES — 3 DISTINCT THEMES + LIVE INLINE TYPING, + ADD & CLEAR!
        //    Studio: Matcha Desk Card | Stoneware: Warm Task Board | Cockpit: Dark Titanium Terminal
        // --------------------------------------------------------------------
        ExtWidgetId::Notes => {
            let title_base = if cfg.notes_title.trim().is_empty() { "NOTES" } else { cfg.notes_title.trim() };
            let done_cnt = cfg.notes_items.iter().filter(|(d, _)| *d).count();
            let total_cnt = cfg.notes_items.len();
            let hdr_str = if wcfg.feats[2] && wcfg.show_footer {
                format!("{} ({}/{})", title_base, done_cnt, total_cnt)
            } else {
                title_base.to_string()
            };
            let hdr = hdr_str.as_str();
            let show_cb = wcfg.feats[0] && wcfg.mode_idx != 1;
            let defaults = [(false, "Morning coffee"), (false, "Reply to messages"), (false, "Pick up groceries"), (false, "Evening walk")];
            let caret = if rt_state.note_focused && ((t * 2.0) as i32 % 2 == 0) { "|" } else { "" };

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::NotesCeramicDesk, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 16.0 * s, s);
                        }
                    }
                    let card_in = sub_rect(x, y, w, h, 0.148, 0.235, 0.564, 0.760);
                    if wcfg.show_header {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_ui, 7.8 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0x2E2A24, 0.95)))) {
                            draw_txt(rt, hdr, &tf_h, D2D_RECT_F { left: card_in.left + 4.0 * s, top: card_in.top + 1.0 * s, right: card_in.right - 50.0 * s, bottom: card_in.top + 18.0 * s }, &br_h);
                        }
                    }
                    if wcfg.feats[3] {
                        for (bi, rc_b, lbl) in [
                            (4u8, D2D_RECT_F { left: card_in.right - 46.0 * s, top: card_in.top + 1.0 * s, right: card_in.right - 25.0 * s, bottom: card_in.top + 17.0 * s }, if rt_state.note_focused { "✓" } else { "+" }),
                            (5u8, D2D_RECT_F { left: card_in.right - 23.0 * s, top: card_in.top + 1.0 * s, right: card_in.right - 1.0 * s, bottom: card_in.top + 17.0 * s }, "Clr"),
                        ] {
                            let is_plus = bi == 4;
                            let act = (is_plus && rt_state.note_focused) || is_btn_hov(bi);
                            let bg = if act {
                                accent
                            } else if is_plus {
                                D2D1_COLOR_F { a: 0.92, ..accent }
                            } else {
                                rgba_u32(0xDDD3BC, 0.94)
                            };
                            if let Some(br_b) = solid(rt, bg) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc_b, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_b);
                            }
                            if let (Some(tf_b), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 7.8 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if act || is_plus { rgba_u32(0xFFFFFF, 0.99) } else { rgba_u32(0x3B3328, 0.94) })) {
                                draw_txt(rt, lbl, &tf_b, rc_b, &br_t);
                            }
                        }
                    }
                    let mut start_row = 0usize;
                    if rt_state.note_focused && rt_state.editing_note_row.is_none() {
                        let ry = card_in.top + 20.0 * s;
                        let irc = D2D_RECT_F { left: card_in.left + 2.0 * s, top: ry, right: card_in.right - 2.0 * s, bottom: ry + 18.0 * s };
                        if let Some(br_in) = solid(rt, rgba_u32(0xFFFFFF, 0.96)) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: irc, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_in);
                        }
                        if let Some(br_r) = solid(rt, accent) {
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: irc, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_r, 1.1 * s, None);
                        }
                        let draft_disp = if rt_state.note_draft.is_empty() { format!("{}New task...", caret) } else { format!("{}{}", rt_state.note_draft, caret) };
                        if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_ui, 8.2 * s, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, rgba_u32(0x2E2A24, 0.96))) {
                            draw_txt(rt, &draft_disp, &tf_d, D2D_RECT_F { left: irc.left + 4.0 * s, top: irc.top, right: irc.right - 3.0 * s, bottom: irc.bottom }, &br_d);
                        }
                        start_row = 1;
                    }
                    for i in 0..(4 - start_row) {
                        let ry = card_in.top + (20.0 + (i + start_row) as f32 * 20.0) * s;
                        let is_edit = rt_state.note_focused && rt_state.editing_note_row == Some(i);
                        let (done, line_s): (bool, String) = if is_edit {
                            (false, format!("{}{}", rt_state.note_draft, caret))
                        } else if cfg.notes_items.is_empty() {
                            (defaults[i].0, defaults[i].1.to_string())
                        } else if let Some((d, txt)) = cfg.notes_items.get(i) {
                            (*d, txt.clone())
                        } else {
                            continue;
                        };
                        let txt_left = if show_cb {
                            if wcfg.mode_idx == 3 {
                                if let (Some(tf_num), Some(br_num)) = (make_tf_1line(dw, custom_fonts, f_ui, 7.6 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if done { rgba_u32(0x8C8375, 0.78) } else { accent })) {
                                    draw_txt(rt, &format!("{}", i + 1), &tf_num, D2D_RECT_F { left: card_in.left + 2.0 * s, top: ry, right: card_in.left + 13.0 * s, bottom: ry + 17.0 * s }, &br_num);
                                }
                            } else if let Some(br_b) = solid(rt, if done || is_btn_hov(i as u8) { rgba_u32(0xC85535, 0.94) } else { rgba_u32(0x8C8375, 0.72) }) {
                                let rad = if wcfg.mode_idx == 2 || wcfg.feats[4] { 3.5 * s } else { 1.5 * s };
                                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: card_in.left + 4.0 * s, top: ry + 4.0 * s, right: card_in.left + 11.0 * s, bottom: ry + 11.0 * s }, radiusX: rad, radiusY: rad }, &br_b, 1.0 * s, None);
                                if done {
                                    rt.FillRectangle(&D2D_RECT_F { left: card_in.left + 5.5 * s, top: ry + 5.5 * s, right: card_in.left + 9.5 * s, bottom: ry + 9.5 * s }, &br_b);
                                }
                            }
                            card_in.left + 15.0 * s
                        } else {
                            card_in.left + 4.0 * s
                        };
                        let txt_r = card_in.right - 15.0 * s;
                        if let (Some(tf_n), Some(br_n)) = (make_tf_1line(dw, custom_fonts, f_ui, 8.4 * fs_mul * s, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, if is_edit { accent } else if done { rgba_u32(0x8C8375, 0.78) } else { ext_txt(rgba_u32(0x2E2A24, 0.94)) })) {
                            draw_txt(rt, &line_s, &tf_n, D2D_RECT_F { left: txt_left, top: ry, right: txt_r, bottom: ry + 17.0 * s }, &br_n);
                            if done && wcfg.feats[1] {
                                let mid_y = ry + 8.8 * s;
                                let sr = (txt_left + line_s.len() as f32 * 3.8 * s).min(txt_r);
                                rt.FillRectangle(&D2D_RECT_F { left: txt_left, top: mid_y, right: sr, bottom: mid_y + 0.9 * s }, &br_n);
                            }
                        }
                        if let (Some(tf_e), Some(br_e)) = (make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 7.6 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_btn_hov(10 + i as u8) { accent } else { rgba_u32(0x8C8375, 0.68) })) {
                            draw_txt(rt, "✎", &tf_e, D2D_RECT_F { left: txt_r, top: ry, right: card_in.right - 1.0 * s, bottom: ry + 17.0 * s }, &br_e);
                        }
                    }
                }
                KineticExtVariant::LiquidTank | KineticExtVariant::Oscilloscope => {
                    let dark = variant == KineticExtVariant::Oscilloscope;
                    if wcfg.show_plate && tr_card.visible {
                        if dark {
                            draw_cockpit_slab(rt, card_rc, 18.0 * s, accent, s);
                        } else {
                            draw_stoneware_slab(rt, card_rc, 18.0 * s, s);
                        }
                    }
                    let fg_main = if dark { ext_txt(rgba_u32(0xF1F5F9, 0.96)) } else { ext_txt(rgba_u32(0x2E2A24, 0.96)) };
                    let fg_dim = if dark { rgba_u32(0x94A3B8, 0.78) } else { rgba_u32(0x8C8375, 0.80) };
                    let row_bg = if dark { rgba_u32(0x1E2530, 0.90) } else { rgba_u32(0xFAF6EC, 0.95) };
                    if wcfg.show_header {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, if dark { f_mono } else { f_disp }, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, if dark { accent } else { fg_main })) {
                            draw_txt(rt, hdr, &tf_h, D2D_RECT_F { left: x + 16.0 * s, top: y + 12.0 * s, right: x + w - 118.0 * s, bottom: y + 36.0 * s }, &br_h);
                        }
                    }
                    if wcfg.feats[3] {
                        for (bi, rc_b, lbl) in [
                            (4u8, D2D_RECT_F { left: x + (lw - 112.0) * s, top: y + 13.0 * s, right: x + (lw - 60.0) * s, bottom: y + 34.0 * s }, if rt_state.note_focused { "Save" } else { "+ Add" }),
                            (5u8, D2D_RECT_F { left: x + (lw - 56.0) * s, top: y + 13.0 * s, right: x + (lw - 14.0) * s, bottom: y + 34.0 * s }, "Clear"),
                        ] {
                            let act = (bi == 4 && rt_state.note_focused) || is_btn_hov(bi);
                            let bg = if act { accent } else if dark { rgba_u32(0xFFFFFF, 0.10) } else { rgba_u32(0xE6DEC9, 0.96) };
                            if let Some(br_b) = solid(rt, bg) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc_b, radiusX: 7.0 * s, radiusY: 7.0 * s }, &br_b);
                            }
                            if let (Some(tf_b), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 8.6 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if act { rgba_u32(0xFFFFFF, 0.98) } else { fg_main })) {
                                draw_txt(rt, lbl, &tf_b, rc_b, &br_t);
                            }
                        }
                    }
                    let mut start_row = 0usize;
                    if rt_state.note_focused && rt_state.editing_note_row.is_none() {
                        let ry = y + 44.0 * s;
                        let irc = D2D_RECT_F { left: x + 14.0 * s, top: ry, right: x + w - 14.0 * s, bottom: ry + 29.0 * s };
                        if let Some(br_f) = solid(rt, if dark { rgba_u32(0x0E1622, 0.96) } else { rgba_u32(0xFFFFFF, 0.98) }) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: irc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_f);
                        }
                        if let Some(br_r) = solid(rt, accent) {
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: irc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_r, 1.3 * s, None);
                        }
                        let draft_disp = if rt_state.note_draft.is_empty() { format!("{}Type a note and press Enter...", caret) } else { format!("{}{}", rt_state.note_draft, caret) };
                        if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.0 * fs_mul * s, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, fg_main)) {
                            draw_txt(rt, &draft_disp, &tf_d, D2D_RECT_F { left: irc.left + 10.0 * s, top: irc.top, right: irc.right - 8.0 * s, bottom: irc.bottom }, &br_d);
                        }
                        start_row = 1;
                    }
                    for i in 0..(4 - start_row) {
                        let ry = y + (44.0 + (i + start_row) as f32 * 33.0) * s;
                        let is_edit = rt_state.note_focused && rt_state.editing_note_row == Some(i);
                        let (done, line_s): (bool, String) = if is_edit {
                            (false, format!("{}{}", rt_state.note_draft, caret))
                        } else if cfg.notes_items.is_empty() {
                            (defaults[i].0, defaults[i].1.to_string())
                        } else if let Some((d, txt)) = cfg.notes_items.get(i) {
                            (*d, txt.clone())
                        } else {
                            continue;
                        };
                        let rrc = D2D_RECT_F { left: x + 14.0 * s, top: ry, right: x + w - 14.0 * s, bottom: ry + 28.0 * s };
                        if let Some(br_r) = solid(rt, row_bg) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rrc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_r);
                        }
                        if is_edit || is_btn_hov(i as u8) || is_btn_hov(10 + i as u8) {
                            if let Some(br_o) = solid(rt, accent) {
                                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rrc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_o, 1.1 * s, None);
                            }
                        }
                        let txt_left = if show_cb {
                            let cbx = rrc.left + 14.0 * s;
                            let cby = (rrc.top + rrc.bottom) * 0.5;
                            if wcfg.mode_idx == 3 {
                                if let (Some(tf_num), Some(br_num)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if done { fg_dim } else { accent })) {
                                    draw_txt(rt, &format!("{}", i + 1), &tf_num, D2D_RECT_F { left: rrc.left + 5.0 * s, top: rrc.top, right: rrc.left + 23.0 * s, bottom: rrc.bottom }, &br_num);
                                }
                            } else if let Some(br_c) = solid(rt, if done { accent } else { fg_dim }) {
                                if wcfg.mode_idx == 2 || wcfg.feats[4] {
                                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cbx - 5.5 * s, top: cby - 5.5 * s, right: cbx + 5.5 * s, bottom: cby + 5.5 * s }, radiusX: 5.5 * s, radiusY: 5.5 * s }, &br_c, 1.3 * s, None);
                                    if done {
                                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cbx, Y: cby }, radiusX: 3.3 * s, radiusY: 3.3 * s }, &br_c);
                                    } else if let Some(tf_p) = make_tf_1line(dw, custom_fonts, f_ui, 8.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
                                        draw_txt(rt, "!", &tf_p, D2D_RECT_F { left: cbx - 5.0 * s, top: cby - 6.0 * s, right: cbx + 5.0 * s, bottom: cby + 6.0 * s }, &br_c);
                                    }
                                } else {
                                    rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cbx, Y: cby }, radiusX: 5.5 * s, radiusY: 5.5 * s }, &br_c, 1.3 * s, None);
                                    if done {
                                        rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cbx, Y: cby }, radiusX: 3.3 * s, radiusY: 3.3 * s }, &br_c);
                                    }
                                }
                            }
                            rrc.left + 26.0 * s
                        } else {
                            rrc.left + 10.0 * s
                        };
                        let txt_r = rrc.right - 24.0 * s;
                        if let (Some(tf_n), Some(br_n)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.2 * fs_mul * s, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, if is_edit { accent } else if done { fg_dim } else { fg_main })) {
                            draw_txt(rt, &line_s, &tf_n, D2D_RECT_F { left: txt_left, top: rrc.top, right: txt_r, bottom: rrc.bottom }, &br_n);
                            if done && wcfg.feats[1] {
                                let mid_y = (rrc.top + rrc.bottom) * 0.52;
                                let sr = (txt_left + line_s.len() as f32 * 5.2 * s).min(txt_r);
                                rt.FillRectangle(&D2D_RECT_F { left: txt_left, top: mid_y, right: sr, bottom: mid_y + 1.0 * s }, &br_n);
                            }
                        }
                        if let (Some(tf_e), Some(br_e)) = (make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 9.0 * s, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_btn_hov(10 + i as u8) { accent } else { fg_dim })) {
                            draw_txt(rt, "✎", &tf_e, D2D_RECT_F { left: rrc.right - 24.0 * s, top: rrc.top, right: rrc.right - 4.0 * s, bottom: rrc.bottom }, &br_e);
                        }
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 11. CLIPBOARD — 3 DISTINCT THEMES + CLICK TO COPY + COPIED FLASH!
        //    Studio: Matcha Desk Card | Stoneware: Ceramic Paste Tray | Cockpit: Dark Titanium Buffer
        // --------------------------------------------------------------------
        ExtWidgetId::Clipboard => {
            let copied_idx = rt_state.clip_copied_flash.map(|(idx, _)| idx);
            let format_clip = |i: usize, empty_lbl: &str| -> String {
                if let Some((c, len)) = rt_state.clip_items.get(i) {
                    let disp = if wcfg.feats[4] && c.len() >= 20 && !c.contains(' ') {
                        "••••••••••••••••".to_string()
                    } else {
                        c.clone()
                    };
                    if wcfg.feats[2] && wcfg.show_footer {
                        format!("{} ({}c)", disp, len)
                    } else {
                        disp
                    }
                } else {
                    empty_lbl.to_string()
                }
            };
            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::NotesCeramicDesk, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 16.0 * s, s);
                        }
                    }
                    let card_in = sub_rect(x, y, w, h, 0.148, 0.235, 0.564, 0.760);
                    if wcfg.show_header {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_ui, 8.8 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0x2E2A24, 0.95)))) {
                            draw_txt(rt, "CLIPBOARD", &tf_h, D2D_RECT_F { left: card_in.left + 4.0 * s, top: card_in.top + 1.0 * s, right: card_in.right - 34.0 * s, bottom: card_in.top + 18.0 * s }, &br_h);
                        }
                    }
                    if wcfg.feats[3] {
                        let cb = D2D_RECT_F { left: card_in.right - 32.0 * s, top: card_in.top + 1.0 * s, right: card_in.right - 1.0 * s, bottom: card_in.top + 17.0 * s };
                        if let Some(br_b) = solid(rt, if is_btn_hov(4) { accent } else { rgba_u32(0xDDD3BC, 0.92) }) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cb, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_b);
                        }
                        if let (Some(tf_b), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 7.6 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_btn_hov(4) { rgba_u32(0xFFFFFF, 0.98) } else { rgba_u32(0x3B3328, 0.92) })) {
                            draw_txt(rt, "Clr", &tf_b, cb, &br_t);
                        }
                    }
                    for i in 0..3usize {
                        let ry = card_in.top + (22.0 + i as f32 * 24.0) * s;
                        let rrc = D2D_RECT_F { left: card_in.left + 2.0 * s, top: ry, right: card_in.right - 2.0 * s, bottom: ry + 20.0 * s };
                        let is_copied = copied_idx == Some(i);
                        if is_copied {
                            if let Some(br_bg) = solid(rt, rgba_u32(0x16A34A, 0.94)) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rrc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &br_bg);
                            }
                        } else if is_btn_hov(i as u8) {
                            if let Some(br_bg) = solid(rt, rgba_u32(0xE6DEC9, 0.72)) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rrc, radiusX: 5.0 * s, radiusY: 5.0 * s }, &br_bg);
                            }
                        }
                        let line = if is_copied {
                            "✓ Copied!".to_string()
                        } else {
                            format_clip(i, "Empty slot")
                        };
                        let col = if is_copied { rgba_u32(0xFFFFFF, 0.99) } else if is_btn_hov(i as u8) { accent } else { ext_txt(rgba_u32(0x2E2A24, 0.92)) };
                        if let (Some(tf_n), Some(br_n)) = (make_tf_1line(dw, custom_fonts, f_ui, 8.6 * fs_mul * s, if is_copied { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_MEDIUM }, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, col)) {
                            draw_txt(rt, &line, &tf_n, D2D_RECT_F { left: rrc.left + 4.0 * s, top: rrc.top, right: rrc.right - 4.0 * s, bottom: rrc.bottom }, &br_n);
                        }
                    }
                }
                KineticExtVariant::LiquidTank | KineticExtVariant::Oscilloscope => {
                    let dark = variant == KineticExtVariant::Oscilloscope;
                    if wcfg.show_plate && tr_card.visible {
                        if dark { draw_cockpit_slab(rt, card_rc, 18.0 * s, accent, s); } else { draw_stoneware_slab(rt, card_rc, 18.0 * s, s); }
                    }
                    let fg_main = if dark { ext_txt(rgba_u32(0xF1F5F9, 0.96)) } else { ext_txt(rgba_u32(0x2E2A24, 0.96)) };
                    let row_bg = if dark { rgba_u32(0x1E2530, 0.92) } else { rgba_u32(0xFAF6EC, 0.96) };
                    if wcfg.show_header {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, if dark { f_mono } else { f_disp }, 11.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, if dark { accent } else { fg_main })) {
                            draw_txt(rt, "CLIPBOARD", &tf_h, D2D_RECT_F { left: x + 16.0 * s, top: y + 12.0 * s, right: x + w - 74.0 * s, bottom: y + 36.0 * s }, &br_h);
                        }
                    }
                    if wcfg.feats[3] {
                        let cb = D2D_RECT_F { left: x + (lw - 64.0) * s, top: y + 13.0 * s, right: x + (lw - 14.0) * s, bottom: y + 34.0 * s };
                        if let Some(br_b) = solid(rt, if is_btn_hov(4) { accent } else if dark { rgba_u32(0xFFFFFF, 0.10) } else { rgba_u32(0xE6DEC9, 0.96) }) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cb, radiusX: 7.0 * s, radiusY: 7.0 * s }, &br_b);
                        }
                        if let (Some(tf_b), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 8.6 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_btn_hov(4) { rgba_u32(0xFFFFFF, 0.98) } else { fg_main })) {
                            draw_txt(rt, "Clear", &tf_b, cb, &br_t);
                        }
                    }
                    for i in 0..3usize {
                        let ry = y + (46.0 + i as f32 * 42.0) * s;
                        let rrc = D2D_RECT_F { left: x + 14.0 * s, top: ry, right: x + w - 14.0 * s, bottom: ry + 36.0 * s };
                        let is_copied = copied_idx == Some(i);
                        if let Some(br_r) = solid(rt, if is_copied { rgba_u32(0x16A34A, 0.92) } else { row_bg }) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rrc, radiusX: 9.0 * s, radiusY: 9.0 * s }, &br_r);
                        }
                        if is_btn_hov(i as u8) || is_copied {
                            if let Some(br_o) = solid(rt, if is_copied { rgba_u32(0x86EFAC, 0.95) } else { accent }) {
                                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rrc, radiusX: 9.0 * s, radiusY: 9.0 * s }, &br_o, 1.2 * s, None);
                            }
                        }
                        let txt = if is_copied {
                            "✓ Copied to clipboard!".to_string()
                        } else {
                            format_clip(i, "Copy text to save here")
                        };
                        let tcol = if is_copied { rgba_u32(0xFFFFFF, 0.99) } else { fg_main };
                        if let (Some(tf_c), Some(br_c)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.2 * fs_mul * s, if is_copied { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_MEDIUM }, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, tcol)) {
                            draw_txt(rt, &txt, &tf_c, D2D_RECT_F { left: rrc.left + 12.0 * s, top: rrc.top, right: rrc.right - 12.0 * s, bottom: rrc.bottom }, &br_c);
                        }
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 12. WORLD CLOCK — 3 BESPOKE HARDWARE CONSOLES (ALL 3-COLUMN HORIZONTAL!):
        //    Studio: Brushed-Titanium 3-Dial GMT Console | Stoneware: Mechanical 3-City Split-Flap | Cockpit: 6-Tube Blown-Glass Nixie
        // --------------------------------------------------------------------
        ExtWidgetId::WorldClock => {
            let slots = resolve_world_clock_slots(cfg);
            let st_utc = windows::Win32::System::SystemInformation::GetSystemTime();
            let utc_min = st_utc.wHour as i32 * 60 + st_utc.wMinute as i32;
            let sec_f = (st_utc.wSecond as f32 + t.fract()) % 60.0;
            let use_24 = wcfg.feats[0];

            match variant {
                KineticExtVariant::LivingWorld => {
                    // BESPOKE 3-DIAL BRUSHED-TITANIUM AVIATION GMT DESK CONSOLE!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::WorldClockGmtConsole, card_rc, 1.0) {
                            draw_fallback_chassis(rt, card_rc, 16.0 * s, rgba_u32(0xB8BFC8, 0.96), rgba_u32(0x88919C, 0.98), rgba_u32(0xFFFFFF, 0.30), s);
                        }
                    }
                    let sec_a = (sec_f / 60.0) * TAU - FRAC_PI_2;
                    // Exact measured watch bezel centers from `world_clock_gmt_console.png`
                    let dial_us = [0.180f32, 0.491f32, 0.803f32];
                    let cy = y + h * 0.455;
                    let cr = h * 0.258;
                    for (i, (slot, du)) in slots.iter().take(3).zip(dial_us.into_iter()).enumerate() {
                        let cx = x + w * du;
                        let total_m = (utc_min + slot.offset_mins).rem_euclid(24 * 60);
                        let hr = (total_m / 60) as f32;
                        let mn = (total_m % 60) as f32;
                        let min_a = ((mn + sec_f / 60.0) / 60.0) * TAU - FRAC_PI_2;
                        let hr_a = (((hr % 12.0) + mn / 60.0) / 12.0) * TAU - FRAC_PI_2;
                        let hov = is_btn_hov(10 + i as u8);
                        if hov {
                            if let Some(br_h) = solid(rt, D2D1_COLOR_F { a: 0.78, ..accent }) {
                                rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: cr * 1.06, radiusY: cr * 1.06 }, &br_h, 1.8 * s, None);
                            }
                        }
                        // Crisp horological watch hand cast shadows
                        if let Some(br_sh) = solid(rt, rgba_u32(0x000000, 0.46)) {
                            rt.DrawLine(Vector2 { X: cx + 1.0 * s, Y: cy + 1.4 * s }, Vector2 { X: cx + hr_a.cos() * cr * 0.48 + 1.0 * s, Y: cy + hr_a.sin() * cr * 0.48 + 1.4 * s }, &br_sh, 3.0 * s, stroke.as_ref());
                            rt.DrawLine(Vector2 { X: cx + 1.0 * s, Y: cy + 1.4 * s }, Vector2 { X: cx + min_a.cos() * cr * 0.72 + 1.0 * s, Y: cy + min_a.sin() * cr * 0.72 + 1.4 * s }, &br_sh, 2.0 * s, stroke.as_ref());
                        }
                        // Luminous brushed-rhodium hour & minute hands + sweeping amber/accent GMT second hand
                        if let Some(br_h) = solid(rt, rgba_u32(0xF8FAFC, 0.98)) {
                            rt.DrawLine(Vector2 { X: cx, Y: cy }, Vector2 { X: cx + hr_a.cos() * cr * 0.48, Y: cy + hr_a.sin() * cr * 0.48 }, &br_h, 2.6 * s, stroke.as_ref());
                            rt.DrawLine(Vector2 { X: cx, Y: cy }, Vector2 { X: cx + min_a.cos() * cr * 0.72, Y: cy + min_a.sin() * cr * 0.72 }, &br_h, 1.7 * s, stroke.as_ref());
                        }
                        let sec_col = if wcfg.use_custom_color || wcfg.match_wallpaper { accent } else { rgba_u32(0xF97316, 0.98) };
                        if let Some(br_s) = solid(rt, sec_col) {
                            rt.DrawLine(
                                Vector2 { X: cx - sec_a.cos() * cr * 0.16, Y: cy - sec_a.sin() * cr * 0.16 },
                                Vector2 { X: cx + sec_a.cos() * cr * 0.80, Y: cy + sec_a.sin() * cr * 0.80 },
                                &br_s,
                                1.15 * s,
                                stroke.as_ref(),
                            );
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 2.6 * s, radiusY: 2.6 * s }, &br_s);
                        }
                        if let Some(br_c) = solid(rt, rgba_u32(0x1E293B, 1.0)) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 1.1 * s, radiusY: 1.1 * s }, &br_c);
                        }
                        // Crisp etched brushed-silver city name centered directly on the brushed lower titanium rail!
                        if wcfg.show_footer {
                            let nrc = D2D_RECT_F {
                                left: cx - w * 0.148,
                                top: y + h * 0.805,
                                right: cx + w * 0.148,
                                bottom: y + h * 0.916,
                            };
                            let c_up = slot.name.to_uppercase();
                            if let Some(tf_c) = make_tf_1line(dw, custom_fonts, f_ui, 9.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER) {
                                if let Some(br_sh) = solid(rt, rgba_u32(0x090C12, 0.76)) {
                                    draw_txt(rt, &c_up, &tf_c, D2D_RECT_F { left: nrc.left, top: nrc.top + 0.9 * s, right: nrc.right, bottom: nrc.bottom + 0.9 * s }, &br_sh);
                                }
                                if let Some(br_c) = solid(rt, if hov { sec_col } else { ext_txt(rgba_u32(0xEEF3F8, 0.96)) }) {
                                    draw_txt(rt, &c_up, &tf_c, nrc, &br_c);
                                }
                            }
                        }
                    }
                }
                KineticExtVariant::LiquidTank => {
                    // BRUSHED TITANIUM 3-CITY MECHANICAL SPLIT-FLAP BOARD!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::ClockFlipChassis, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 16.0 * s, s);
                        }
                    }
                    let bays: [(f32, f32, bool); 3] = [(0.109, 0.337, false), (0.364, 0.592, false), (0.620, 0.848, true)];
                    let flip_font = ext_font_family(wcfg, "Bahnschrift");
                    for (i, (slot, (u0, u1, is_acc))) in slots.iter().take(3).zip(bays.into_iter()).enumerate() {
                        let total_m = (utc_min + slot.offset_mins).rem_euclid(24 * 60);
                        let hr24 = (total_m / 60) as u32;
                        let mn = (total_m % 60) as u32;
                        let h_str = if use_24 { format!("{:02}:{:02}", hr24, mn) } else { let h12 = if hr24 % 12 == 0 { 12 } else { hr24 % 12 }; format!("{:02}:{:02}", h12, mn) };
                        let brc = sub_rect(x, y, w, h, u0, 0.135, u1, 0.680);
                        let mid_y = (brc.top + brc.bottom) * 0.5;
                        let hov = is_btn_hov(10 + i as u8);
                        let (t_top, t_bot, d_col) = if is_acc || hov {
                            (accent, D2D1_COLOR_F { r: accent.r * 0.78, g: accent.g * 0.76, b: accent.b * 0.74, a: 1.0 }, rgba_u32(0xFAF4EA, 0.98))
                        } else {
                            (rgba_u32(0xF6F2E9, 1.0), rgba_u32(0xE6DFD2, 1.0), ext_txt(rgba_u32(0x1E2229, 0.96)))
                        };
                        if let Some(gc) = grad_v(rt, brc.top, brc.bottom, t_top, t_bot) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: brc, radiusX: 5.5 * s, radiusY: 5.5 * s }, &gc);
                        }
                        if let (Some(tf_t), Some(br_t)) = (make_tf_1line(dw, custom_fonts, flip_font, 22.5 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, d_col)) {
                            draw_txt(rt, &h_str, &tf_t, brc, &br_t);
                        }
                        if let Some(br_sl) = solid(rt, rgba_u32(0x14171D, 0.78)) {
                            rt.FillRectangle(&D2D_RECT_F { left: brc.left, top: mid_y - 0.9 * s, right: brc.right, bottom: mid_y + 0.9 * s }, &br_sl);
                        }
                        if let Some(br_pin) = solid(rt, rgba_u32(0x3B404A, 0.90)) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: brc.left - 0.8 * s, top: mid_y - 4.5 * s, right: brc.left + 2.4 * s, bottom: mid_y + 4.5 * s }, radiusX: 1.0 * s, radiusY: 1.0 * s }, &br_pin);
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: brc.right - 2.4 * s, top: mid_y - 4.5 * s, right: brc.right + 0.8 * s, bottom: mid_y + 4.5 * s }, radiusX: 1.0 * s, radiusY: 1.0 * s }, &br_pin);
                        }
                        if wcfg.show_footer {
                            if let (Some(tf_c), Some(br_c)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0x252930, 0.96)))) {
                                draw_txt(rt, &slot.name.to_uppercase(), &tf_c, sub_rect(x, y, w, h, u0, 0.735, u1, 0.918), &br_c);
                            }
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    // OILED WALNUT & 6-TUBE BLOWN-GLASS NIXIE WORLD CLOCK!
                    // Each city's HH sits strictly INSIDE Tube A and MM strictly INSIDE Tube B with a glowing neon ':' between!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::ClockNixieChassis, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    // Exact measured 6 glass tube horizontal spans from `clock_nixie_chassis.png`
                    let city_tubes: [((f32, f32), (f32, f32), f32); 3] = [
                        ((0.070, 0.183), (0.216, 0.328), 0.1995),
                        ((0.370, 0.484), (0.516, 0.629), 0.5000),
                        ((0.671, 0.784), (0.817, 0.929), 0.8005),
                    ];
                    let glow_col = if wcfg.use_custom_color || wcfg.match_wallpaper { accent } else { rgba_u32(0xFF7B1C, 1.0) };
                    let nixie_font = ext_font_family(wcfg, "Bahnschrift");
                    let colon_a = 0.45 + 0.55 * (t * PI).sin().abs();

                    for (i, (slot, (t_hr, t_mn, colon_u))) in slots.iter().take(3).zip(city_tubes.into_iter()).enumerate() {
                        let total_m = (utc_min + slot.offset_mins).rem_euclid(24 * 60);
                        let hr24 = (total_m / 60) as u32;
                        let mn = (total_m % 60) as u32;
                        let h_disp = if use_24 { hr24 } else if hr24 % 12 == 0 { 12 } else { hr24 % 12 };
                        let pair_strs = [format!("{:02}", h_disp), format!("{:02}", mn)];

                        for (ti, ((u0, u1), d_str)) in [t_hr, t_mn].into_iter().zip(pair_strs.into_iter()).enumerate() {
                            let trc = sub_rect(x, y, w, h, u0, 0.15, u1, 0.60);
                            let tcx = (trc.left + trc.right) * 0.5;
                            let tcy = (trc.top + trc.bottom) * 0.52;
                            let tw = trc.right - trc.left;
                            let th = trc.bottom - trc.top;
                            let flicker = 0.89 + 0.07 * (t * 4.5 + (i * 2 + ti) as f32 * 1.1).sin()
                                + 0.04 * (t * 16.7 + (i * 2 + ti) as f32 * 2.3).cos();

                            // Ionized orange-amber plasma glow inside each blown-glass vacuum dome
                            if let Some(rg) = grad_rad(
                                rt,
                                tcx,
                                tcy,
                                tw * 0.58,
                                th * 0.52,
                                D2D1_COLOR_F { r: glow_col.r, g: glow_col.g * 0.52, b: glow_col.b * 0.14, a: 0.58 * flicker },
                                D2D1_COLOR_F { r: glow_col.r, g: 0.0, b: 0.0, a: 0.0 },
                            ) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: tcx, Y: tcy }, radiusX: tw * 0.55, radiusY: th * 0.52 }, &rg);
                            }

                            let fs_px = 18.2 * fs_mul * s;
                            // 3-layer glowing Nixie cathode filament digits strictly inside the tube glass!
                            if let (Some(tf_g), Some(br_o)) = (
                                make_tf_1line(dw, custom_fonts, nixie_font, fs_px * 1.06, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                                solid(rt, D2D1_COLOR_F { r: glow_col.r, g: glow_col.g * 0.48, b: glow_col.b * 0.10, a: 0.52 * flicker }),
                            ) {
                                draw_txt(rt, &d_str, &tf_g, trc, &br_o);
                            }
                            if let (Some(tf_m), Some(br_m)) = (
                                make_tf_1line(dw, custom_fonts, nixie_font, fs_px, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                                solid(rt, D2D1_COLOR_F { r: glow_col.r, g: (glow_col.g * 0.84).min(1.0), b: (glow_col.b * 0.52).min(1.0), a: 0.94 * flicker }),
                            ) {
                                draw_txt(rt, &d_str, &tf_m, trc, &br_m);
                            }
                            if let (Some(tf_c), Some(br_c)) = (
                                make_tf_1line(dw, custom_fonts, nixie_font, fs_px * 0.94, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_TEXT_ALIGNMENT_CENTER),
                                solid(rt, rgba_u32(0xFFF6DB, 0.94 * flicker)),
                            ) {
                                draw_txt(rt, &d_str, &tf_c, trc, &br_c);
                            }
                            // Subtle vertical glass specular glaze over cathode filament
                            if let Some(br_gl) = solid(rt, rgba_u32(0xFFFFFF, 0.16)) {
                                rt.FillRoundedRectangle(
                                    &D2D1_ROUNDED_RECT {
                                        rect: D2D_RECT_F {
                                            left: trc.left + tw * 0.16,
                                            top: trc.top + th * 0.05,
                                            right: trc.left + tw * 0.25,
                                            bottom: trc.bottom - th * 0.08,
                                        },
                                        radiusX: 1.6 * s,
                                        radiusY: 1.6 * s,
                                    },
                                    &br_gl,
                                );
                            }
                        }

                        // Glowing neon colon separator bulbs cleanly nestled between Tube A & Tube B
                        let ccx = x + w * colon_u;
                        for cv in [0.33f32, 0.45f32] {
                            let ccy = y + h * cv;
                            if let Some(rg) = grad_rad(rt, ccx, ccy, 4.2 * s, 4.2 * s, D2D1_COLOR_F { a: 0.56 * colon_a, ..glow_col }, D2D1_COLOR_F { a: 0.0, ..glow_col }) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ccx, Y: ccy }, radiusX: 4.2 * s, radiusY: 4.2 * s }, &rg);
                            }
                            if let Some(br_d) = solid(rt, rgba_u32(0xFFF3C4, 0.92 * colon_a)) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: ccx, Y: ccy }, radiusX: 1.5 * s, radiusY: 1.5 * s }, &br_d);
                            }
                        }

                        if wcfg.show_footer {
                            let lbl_rc = sub_rect(x, y, w, h, t_hr.0, 0.675, t_mn.1, 0.810);
                            if let (Some(tf_l), Some(br_l)) = (
                                make_tf_1line(dw, custom_fonts, f_ui, 8.8 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER),
                                solid(rt, if is_btn_hov(10 + i as u8) { glow_col } else { ext_txt(rgba_u32(0xE8C88A, 0.94)) }),
                            ) {
                                draw_txt(rt, &slot.name.to_uppercase(), &tf_l, lbl_rc, &br_l);
                            }
                        }
                    }
                }
            }
            // Subtle etched hardware Pack & 12H/24H micro-chips (Oscilloscope placed bottom-LEFT clear of brass toggles!)
            let (py_top, py_bot, pk_x0, pk_x1, fm_x0, fm_x1) = match variant {
                KineticExtVariant::LivingWorld => (7.0, 21.0, lw - 102.0, lw - 60.0, lw - 56.0, lw - 20.0),
                KineticExtVariant::LiquidTank => (6.0, 20.0, lw - 106.0, lw - 64.0, lw - 60.0, lw - 26.0),
                KineticExtVariant::Oscilloscope => (lh - 22.0, lh - 8.0, 18.0, 58.0, 62.0, 96.0),
            };
            for (bi, rc_p, lbl) in [
                (1u8, D2D_RECT_F { left: x + pk_x0 * s, top: y + py_top * s, right: x + pk_x1 * s, bottom: y + py_bot * s }, "Pack"),
                (0u8, D2D_RECT_F { left: x + fm_x0 * s, top: y + py_top * s, right: x + fm_x1 * s, bottom: y + py_bot * s }, if use_24 { "24H" } else { "12H" }),
            ] {
                let hov = is_btn_hov(bi);
                let prs = is_btn_prs(bi);
                let dy = if prs { 1.1 * s } else { 0.0 };
                let rcp = D2D_RECT_F { left: rc_p.left, top: rc_p.top + dy, right: rc_p.right, bottom: rc_p.bottom + dy };
                let (bg_c, rim_c, tx_c) = if variant == KineticExtVariant::Oscilloscope {
                    (
                        if prs { rgba_u32(0x160C06, 0.90) } else if hov { rgba_u32(0xFF7B1C, 0.44) } else { rgba_u32(0x1F120A, 0.74) },
                        if hov { rgba_u32(0xF6D59B, 0.85) } else { rgba_u32(0xD4A359, 0.45) },
                        rgba_u32(0xF6DFB0, 0.96),
                    )
                } else {
                    (
                        if prs { rgba_u32(0x0E121A, 0.86) } else if hov { accent } else { rgba_u32(0x1E232C, 0.72) },
                        if hov { rgba_u32(0xFFFFFF, 0.55) } else { rgba_u32(0xFFFFFF, 0.24) },
                        rgba_u32(0xF8FAFC, 0.95),
                    )
                };
                let prr = D2D1_ROUNDED_RECT { rect: rcp, radiusX: 5.5 * s, radiusY: 5.5 * s };
                if let Some(br_p) = solid(rt, bg_c) {
                    rt.FillRoundedRectangle(&prr, &br_p);
                }
                if let Some(br_r) = solid(rt, rim_c) {
                    rt.DrawRoundedRectangle(&prr, &br_r, 0.8 * s, None);
                }
                if let (Some(tf_p), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_mono, 7.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, tx_c)) {
                    draw_txt(rt, lbl, &tf_p, rcp, &br_t);
                }
            }
        }

        // --------------------------------------------------------------------
        // 13. AUDIO SWITCHER — 3 DISTINCT THEMES + FIXED HOVER + LIVE VOLUME + MUTE!
        //    Studio: Prism Capsule | Stoneware: Ceramic Rocker + Metal Knob | Cockpit: Titanium Mixer Scope
        // --------------------------------------------------------------------
        ExtWidgetId::AudioSwitcher => {
            let outs_cnt = cc_snap.audio_outputs.len();
            let layout = audio_switcher_layout(wcfg, outs_cnt);
            let dev0_opt = ExtRuntimeState::audio_slot_device(cc_snap, rt_state.audio_output_page, 0);
            let dev1_opt = ExtRuntimeState::audio_slot_device(cc_snap, rt_state.audio_output_page, 1);
            let dev0 = dev0_opt.map(|d| d.name.as_str()).unwrap_or("Speakers");
            let dev1 = dev1_opt.map(|d| d.name.as_str()).unwrap_or("Headphones");
            let act0 = dev0_opt.map(|d| d.is_default).unwrap_or(rt_state.active_audio_out == 0);
            let act1 = dev1_opt.map(|d| d.is_default).unwrap_or(rt_state.active_audio_out == 1);
            let vol_pct = cc_snap.vol_pct;
            let vol_muted = cc_snap.vol_muted;
            let vf = if vol_muted { 0.0 } else { (vol_pct as f32 / 100.0).clamp(0.0, 1.0) };

            let is_light = variant == KineticExtVariant::LiquidTank;
            match variant {
                KineticExtVariant::LivingWorld => {
                    let inner = D2D_RECT_F { left: x + 14.0 * s, top: y + 12.0 * s, right: x + w - 14.0 * s, bottom: y + h - 12.0 * s };
                    draw_aurora_ribbons_interior(rt, inner, (inner.bottom - inner.top) * 0.48, accent, 0.45, !vol_muted, t, s);
                    if wcfg.show_plate && tr_card.visible {
                        let _ = draw_plate(rt, KineticPlate::MusicAuroraShell, card_rc, 0.70);
                    }
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        draw_stoneware_slab(rt, card_rc, 20.0 * s, s);
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    if wcfg.show_plate && tr_card.visible {
                        draw_cockpit_slab(rt, card_rc, 18.0 * s, accent, s);
                    }
                }
            }

            let hdr_col = if is_light { ext_txt(rgba_u32(0x322E28, 0.94)) } else { ext_txt(rgba_u32(0xBAE6FD, 0.98)) };
            if wcfg.show_header {
                if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, if variant == KineticExtVariant::Oscilloscope { f_mono } else { f_ui }, 10.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, hdr_col)) {
                    let title = if vol_muted { "AUDIO • MUTED".to_string() } else { format!("AUDIO OUTPUT • {}%", vol_pct) };
                    draw_txt(rt, &title, &tf_h, D2D_RECT_F { left: x + layout.x0 * s, top: y + 22.0 * s, right: x + (lw - 102.0) * s, bottom: y + 42.0 * s }, &br_h);
                }
                if variant == KineticExtVariant::Oscilloscope {
                    draw_phosphor_trace(rt, D2D_RECT_F { left: x + (lw - 106.0) * s, top: y + 20.0 * s, right: x + layout.x1 * s, bottom: y + 44.0 * s }, if vol_muted { 0.05 } else { vf.max(0.25) }, accent, t, 0.3, s, stroke.as_ref());
                } else if let Some(br_eq) = solid(rt, accent) {
                    for k in 0..8usize {
                        let lv = if vol_muted { 0.12 } else { 0.25 + 0.75 * (t * (4.2 + k as f32 * 0.7) + k as f32 * 0.9).sin().abs() * vf.max(0.25) };
                        let bh = 14.0 * s * lv;
                        let bx = x + (lw - 94.0) * s + k as f32 * 6.0 * s;
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx, top: y + 40.0 * s - bh, right: bx + 3.5 * s, bottom: y + 40.0 * s }, radiusX: 1.5 * s, radiusY: 1.5 * s }, &br_eq);
                    }
                }
            }

            // Clickable Output Buttons (exact hover IDs: 3 and 4!)
            for (btn_id, opt_r, name, act) in [
                (3u8, layout.dev_btn_0, dev0, act0),
                (4u8, layout.dev_btn_1, dev1, act1),
            ] {
                let Some((lx0, ly0, lx1, ly1)) = opt_r else { continue; };
                let drc = D2D_RECT_F { left: x + lx0 * s, top: y + ly0 * s, right: x + lx1 * s, bottom: y + ly1 * s };
                let hov = is_btn_hov(btn_id);
                let bg = if is_light {
                    if act { accent } else if hov { rgba_u32(0xE6DEC9, 0.99) } else { rgba_u32(0xFAF6EC, 0.98) }
                } else if act {
                    D2D1_COLOR_F { a: 0.44, ..accent }
                } else if hov {
                    rgba_u32(0xFFFFFF, 0.22)
                } else {
                    rgba_u32(0xFFFFFF, 0.11)
                };
                if let Some(br_f) = solid(rt, bg) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: drc, radiusX: 10.0 * s, radiusY: 10.0 * s }, &br_f);
                }
                if let Some(br_b) = solid(rt, if is_light { rgba_u32(0xB8AF9B, 0.72) } else { rgba_u32(0xFFFFFF, if act { 0.58 } else { 0.22 }) }) {
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: drc, radiusX: 10.0 * s, radiusY: 10.0 * s }, &br_b, 1.0 * s, None);
                }
                let tcol = if is_light {
                    if act { rgba_u32(0xFFFBEB, 0.99) } else { ext_txt(rgba_u32(0x2E2A24, 0.95)) }
                } else {
                    ext_txt(rgba_u32(0xFFFFFF, 0.99))
                };
                if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.8 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, tcol)) {
                    draw_txt(rt, name, &tf_d, D2D_RECT_F { left: drc.left + 8.0 * s, top: drc.top, right: drc.right - 8.0 * s, bottom: drc.bottom }, &br_d);
                }
            }
            if let Some((lx0, ly0, lx1, ly1)) = layout.dev_cycle_btn {
                let crc = D2D_RECT_F { left: x + lx0 * s, top: y + ly0 * s, right: x + lx1 * s, bottom: y + ly1 * s };
                if let Some(br_c) = solid(rt, if is_btn_hov(6) { accent } else if is_light { rgba_u32(0xE6DEC9, 0.96) } else { rgba_u32(0xFFFFFF, 0.14) }) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: crc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_c);
                }
                if let (Some(tf_c), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 11.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_light && !is_btn_hov(6) { rgba_u32(0x2E2A24, 0.94) } else { rgba_u32(0xFFFFFF, 0.96) })) {
                    draw_txt(rt, "›", &tf_c, crc, &br_t);
                }
            }
            // Live Mute Button (btn 1) & Live Volume Slider (btn 7)
            if wcfg.show_footer {
                if let Some((mx0, my0, mx1, my1)) = layout.vol_mute_btn {
                    let mrc = D2D_RECT_F { left: x + mx0 * s, top: y + my0 * s, right: x + mx1 * s, bottom: y + my1 * s };
                    let m_bg = if vol_muted { D2D1_COLOR_F { a: 0.42, ..accent } } else if is_btn_hov(1) { rgba_u32(0xFFFFFF, 0.22) } else if is_light { rgba_u32(0xE6DEC9, 0.90) } else { rgba_u32(0xFFFFFF, 0.10) };
                    if let Some(br_m) = solid(rt, m_bg) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: mrc, radiusX: 6.0 * s, radiusY: 6.0 * s }, &br_m);
                    }
                    if let (Some(tf_m), Some(br_t)) = (make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 11.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_light && !vol_muted { rgba_u32(0x2E2A24, 0.92) } else { rgba_u32(0xFFFFFF, 0.96) })) {
                        draw_txt(rt, if vol_muted { "🔇" } else { "🔊" }, &tf_m, mrc, &br_t);
                    }
                }
                if let Some((lx0, ly0, lx1, ly1)) = layout.slider_track {
                    let trc = D2D_RECT_F { left: x + lx0 * s, top: y + ly0 * s, right: x + lx1 * s, bottom: y + ly1 * s };
                    let track_col = if is_light { rgba_u32(0x3A3630, 0.88) } else { rgba_u32(0xFFFFFF, 0.22) };
                    if let Some(br_t) = solid(rt, track_col) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: trc, radiusX: 3.5 * s, radiusY: 3.5 * s }, &br_t);
                    }
                    let kx = trc.left + (trc.right - trc.left) * vf;
                    if let Some(br_v) = solid(rt, accent) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: trc.left, top: trc.top, right: kx.max(trc.left + 4.0 * s), bottom: trc.bottom }, radiusX: 3.5 * s, radiusY: 3.5 * s }, &br_v);
                    }
                    if is_light {
                        // Photorealistic knurled metallic knob on Warm Stoneware fader!
                        let gcy = (trc.top + trc.bottom) * 0.5;
                        let krc = D2D_RECT_F { left: kx - 8.0 * s, top: gcy - 12.0 * s, right: kx + 8.0 * s, bottom: gcy + 12.0 * s };
                        let _ = draw_plate(rt, KineticPlate::CcSliderKnob, krc, 1.0);
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 14. SEARCH BAR — FULLY FIXED LIVE TYPING, FOCUS GLOW, ENGINE PILL & GO BUTTON!
        //    Studio: Prism Aurora Bar | Stoneware: Ceramic Keycap Bar | Cockpit: Titanium Command Bar
        // --------------------------------------------------------------------
        ExtWidgetId::SearchBar => {
            let eng = search_engine_name(wcfg.mode_idx);
            let focused = rt_state.search_focused;
            let caret = if focused && ((t * 2.0) as i32 % 2 == 0) { "|" } else { "" };
            let is_light = variant == KineticExtVariant::LiquidTank;

            match variant {
                KineticExtVariant::LivingWorld => {
                    let inner = D2D_RECT_F { left: x + 12.0 * s, top: y + 10.0 * s, right: x + w - 12.0 * s, bottom: y + h - 10.0 * s };
                    draw_aurora_ribbons_interior(rt, inner, (inner.bottom - inner.top) * 0.48, accent, if focused { 0.55 } else { 0.28 }, true, t, s);
                    if wcfg.show_plate && tr_card.visible {
                        let _ = draw_plate(rt, KineticPlate::MusicAuroraShell, card_rc, 0.72);
                    }
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        draw_stoneware_slab(rt, card_rc, h * 0.48, s);
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    if wcfg.show_plate && tr_card.visible {
                        draw_cockpit_slab(rt, card_rc, 20.0 * s, accent, s);
                    }
                }
            }

            // Focus glow border around the inner search bay when active!
            let bay_x0 = x + (if wcfg.feats[0] { 120.0 } else { 26.0 }) * s;
            let bay_x1 = x + (if wcfg.feats[3] { lw - 60.0 } else { lw - 24.0 }) * s;
            let bay_rc = D2D_RECT_F { left: bay_x0, top: y + 25.0 * s, right: bay_x1, bottom: y + 67.0 * s };
            let bay_rr = D2D1_ROUNDED_RECT { rect: bay_rc, radiusX: 16.0 * s, radiusY: 16.0 * s };
            let bay_bg = if is_light {
                if focused { rgba_u32(0xFFFFFF, 0.98) } else { rgba_u32(0xFAF6EC, 0.94) }
            } else if focused {
                rgba_u32(0x09111E, 0.78)
            } else {
                rgba_u32(0x09111E, 0.44)
            };
            if let Some(br_b) = solid(rt, bay_bg) {
                rt.FillRoundedRectangle(&bay_rr, &br_b);
            }
            if focused || is_btn_hov(0) {
                if let Some(br_f) = solid(rt, if focused { accent } else { D2D1_COLOR_F { a: 0.55, ..accent } }) {
                    rt.DrawRoundedRectangle(&bay_rr, &br_f, if focused { 1.8 * s } else { 1.1 * s }, None);
                }
            }

            // 1. Clickable Search Engine Pill (lx = 22..114 -> ExtBtn(SearchBar, 1))
            if wcfg.feats[0] {
                let erc = D2D_RECT_F { left: x + 22.0 * s, top: y + 26.0 * s, right: x + 114.0 * s, bottom: y + 66.0 * s };
                let err = D2D1_ROUNDED_RECT { rect: erc, radiusX: 16.0 * s, radiusY: 16.0 * s };
                let e_hov = is_btn_hov(1);
                let e_bg = if is_light {
                    if e_hov { D2D1_COLOR_F { r: (accent.r * 1.1).min(1.0), g: (accent.g * 1.1).min(1.0), b: (accent.b * 1.1).min(1.0), a: 0.99 } } else { accent }
                } else if e_hov {
                    D2D1_COLOR_F { a: 0.52, ..accent }
                } else {
                    rgba_u32(0xFFFFFF, 0.16)
                };
                if let Some(br_e) = solid(rt, e_bg) {
                    rt.FillRoundedRectangle(&err, &br_e);
                }
                if let (Some(tf_e), Some(br_et)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.6 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xFFFFFF, 0.98))) {
                    draw_txt(rt, &format!("{} ▾", eng), &tf_e, D2D_RECT_F { left: erc.left + 4.0 * s, top: erc.top, right: erc.right - 4.0 * s, bottom: erc.bottom }, &br_et);
                }
            }

            // 2. Live Query Text / Blinking Caret / Placeholder
            if wcfg.show_primary || !rt_state.search_query.is_empty() || focused {
                let disp = if !rt_state.search_query.is_empty() {
                    format!("{}{}", rt_state.search_query, caret)
                } else if focused {
                    format!("{}Type to search {}...", caret, eng)
                } else {
                    format!("Search {}...", eng)
                };
                let is_ph = rt_state.search_query.is_empty();
                let tcol = if is_light {
                    if is_ph && !focused { rgba_u32(0x787166, 0.88) } else { ext_txt(rgba_u32(0x1E2229, 0.98)) }
                } else if is_ph && !focused {
                    rgba_u32(0xCBD5E1, 0.86)
                } else {
                    ext_txt(rgba_u32(0xFFFFFF, 0.99))
                };
                if let (Some(tf_q), Some(br_q)) = (
                    make_tf_1line(dw, custom_fonts, if variant == KineticExtVariant::Oscilloscope { f_mono } else { f_ui }, 12.2 * fs_mul * s, if is_ph { DWRITE_FONT_WEIGHT_MEDIUM } else { DWRITE_FONT_WEIGHT_SEMI_BOLD }, DWRITE_TEXT_ALIGNMENT_LEADING),
                    solid(rt, tcol),
                ) {
                    draw_txt(rt, &disp, &tf_q, D2D_RECT_F { left: bay_rc.left + 12.0 * s, top: bay_rc.top, right: bay_rc.right - 10.0 * s, bottom: bay_rc.bottom }, &br_q);
                }
            }

            // 3. Clickable Go Arrow Pill (lx = lw-54..lw-20 -> ExtBtn(SearchBar, 2))
            if wcfg.feats[3] {
                let grc = D2D_RECT_F { left: x + (lw - 54.0) * s, top: y + 26.0 * s, right: x + (lw - 20.0) * s, bottom: y + 66.0 * s };
                let g_act = is_btn_hov(2) || !rt_state.search_query.is_empty();
                let g_bg = if g_act { accent } else if is_light { rgba_u32(0xE6DEC9, 0.96) } else { rgba_u32(0xFFFFFF, 0.16) };
                if let Some(br_g) = solid(rt, g_bg) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: grc, radiusX: 16.0 * s, radiusY: 16.0 * s }, &br_g);
                }
                if let (Some(tf_g), Some(br_gt)) = (make_tf_1line(dw, custom_fonts, "Segoe UI Symbol", 13.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_light && !g_act { rgba_u32(0x2E2A24, 0.92) } else { rgba_u32(0xFFFFFF, 0.98) })) {
                    draw_txt(rt, "→", &tf_g, grc, &br_gt);
                }
            }
        }

        // --------------------------------------------------------------------
        // 15. CALENDAR — 3 DISTINCT THEMES + CLICKABLE ◀ / TODAY / ▶ NAV BUTTONS!
        //    Studio: Warm Stoneware Calendar | Stoneware: Matcha Desk Pinned Card | Cockpit: Dark Titanium Calendar
        // --------------------------------------------------------------------
        ExtWidgetId::Calendar => {
            let yr = rt_state.cal_year;
            let mo = rt_state.cal_month.clamp(1, 12);
            let st_now = GetLocalTime();
            let first_wd = first_weekday_of_month_pub(yr, mo) as usize;
            let days_n = days_in_month_pub(yr, mo);

            match variant {
                KineticExtVariant::LiquidTank => {
                    // CERAMIC MATCHA DESK PINNED CARD CALENDAR!
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::NotesCeramicDesk, card_rc, 1.0) {
                            draw_stoneware_slab(rt, card_rc, 18.0 * s, s);
                        }
                    }
                    let cin = sub_rect(x, y, w, h, 0.145, 0.228, 0.568, 0.770);
                    let cw = cin.right - cin.left;
                    if wcfg.show_header {
                        let short_title = format!("{} {}", crate::i18n::tr_month_short(mo), yr);
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_ui, 8.4 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0x28241E, 0.96)))) {
                            draw_txt(rt, &short_title, &tf_h, D2D_RECT_F { left: cin.left + 3.0 * s, top: cin.top + 1.0 * s, right: cin.right - 52.0 * s, bottom: cin.top + 18.0 * s }, &br_h);
                        }
                    }
                    if wcfg.feats[2] {
                        for (bi, dx0, dx1, lbl) in [(0u8, 52.0, 35.0, "◀"), (1u8, 34.0, 17.0, "•"), (2u8, 16.0, 0.0, "▶")] {
                            let brc = D2D_RECT_F { left: cin.right - dx0 * s, top: cin.top + 1.0 * s, right: cin.right - dx1 * s, bottom: cin.top + 17.0 * s };
                            if is_btn_hov(bi) {
                                if let Some(br_b) = solid(rt, accent) {
                                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: brc, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_b);
                                }
                            }
                            if let (Some(tf_b), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 7.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_btn_hov(bi) { rgba_u32(0xFFFFFF, 0.98) } else { accent })) {
                                draw_txt(rt, lbl, &tf_b, brc, &br_t);
                            }
                        }
                    }
                    let col_w = cw / 7.0;
                    for d in 0..7usize {
                        if let (Some(tf_w), Some(br_w)) = (make_tf_1line(dw, custom_fonts, f_ui, 6.8 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, accent)) {
                            draw_txt(rt, crate::i18n::tr_weekday_1char(d), &tf_w, D2D_RECT_F { left: cin.left + d as f32 * col_w, top: cin.top + 19.0 * s, right: cin.left + (d + 1) as f32 * col_w, bottom: cin.top + 30.0 * s }, &br_w);
                        }
                    }
                    let row_h = (cin.bottom - (cin.top + 32.0 * s)) / 6.0;
                    for day in 1..=days_n {
                        let cell = first_wd + (day as usize - 1);
                        let cx = cin.left + ((cell % 7) as f32 + 0.5) * col_w;
                        let cy = cin.top + 32.0 * s + ((cell / 7) as f32 + 0.5) * row_h;
                        let is_today = yr == st_now.wYear as i32 && mo == st_now.wMonth as u32 && day == st_now.wDay as u32;
                        if is_today {
                            if let Some(br_t) = solid(rt, accent) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 6.5 * s, radiusY: 6.5 * s }, &br_t);
                            }
                        }
                        if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_ui, 7.4 * s, if is_today { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_SEMI_BOLD }, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_today { rgba_u32(0xFFFFFF, 0.99) } else { ext_txt(rgba_u32(0x36312A, 0.92)) })) {
                            draw_txt(rt, &day.to_string(), &tf_d, D2D_RECT_F { left: cx - col_w * 0.5, top: cy - 7.0 * s, right: cx + col_w * 0.5, bottom: cy + 7.0 * s }, &br_d);
                        }
                    }
                }
                KineticExtVariant::LivingWorld | KineticExtVariant::Oscilloscope => {
                    let dark = variant == KineticExtVariant::Oscilloscope;
                    if wcfg.show_plate && tr_card.visible {
                        if dark { draw_cockpit_slab(rt, card_rc, 18.0 * s, accent, s); } else { draw_stoneware_slab(rt, card_rc, 20.0 * s, s); }
                    }
                    let title = format!("{} {}", crate::i18n::tr_month(mo), yr);
                    let fg_main = if dark { ext_txt(rgba_u32(0xF8FAFC, 0.96)) } else { ext_txt(rgba_u32(0x28241E, 0.96)) };
                    let hi_col = if dark { accent } else if wcfg.use_custom_color || wcfg.match_wallpaper { accent } else { rgba_u32(0xC85535, 0.96) };
                    if wcfg.show_header {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, if dark { f_mono } else { f_disp }, 13.8 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, fg_main)) {
                            draw_txt(rt, &title, &tf_h, D2D_RECT_F { left: x + 18.0 * s, top: y + 12.0 * s, right: x + (lw - 94.0) * s, bottom: y + 36.0 * s }, &br_h);
                        }
                    }
                    if wcfg.feats[2] {
                        for (bi, lx0, lx1, lbl) in [
                            (0u8, lw - 92.0, lw - 66.0, "◀"),
                            (1u8, lw - 63.0, lw - 35.0, "●"),
                            (2u8, lw - 32.0, lw - 12.0, "▶"),
                        ] {
                            let brc = D2D_RECT_F { left: x + lx0 * s, top: y + 14.0 * s, right: x + lx1 * s, bottom: y + 34.0 * s };
                            let hov = is_btn_hov(bi);
                            let bg = if hov { hi_col } else if dark { rgba_u32(0xFFFFFF, 0.09) } else { rgba_u32(0xE6DEC9, 0.96) };
                            if let Some(br_b) = solid(rt, bg) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: brc, radiusX: 6.0 * s, radiusY: 6.0 * s }, &br_b);
                            }
                            if let (Some(tf_b), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 8.4 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if hov { rgba_u32(0xFFFFFF, 0.98) } else { fg_main })) {
                                draw_txt(rt, lbl, &tf_b, brc, &br_t);
                            }
                        }
                    }
                    let col_w = (w - 30.0 * s) / 7.0;
                    for d in 0..7usize {
                        if let (Some(tf_w), Some(br_w)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.5 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, hi_col)) {
                            draw_txt(rt, crate::i18n::tr_weekday_1char(d), &tf_w, D2D_RECT_F { left: x + 15.0 * s + d as f32 * col_w, top: y + 39.0 * s, right: x + 15.0 * s + (d + 1) as f32 * col_w, bottom: y + 55.0 * s }, &br_w);
                        }
                    }
                    let row_h = (h - 68.0 * s) / 6.0;
                    for day in 1..=days_n {
                        let cell = first_wd + (day as usize - 1);
                        let cx = x + 15.0 * s + ((cell % 7) as f32 + 0.5) * col_w;
                        let cy = y + 58.0 * s + ((cell / 7) as f32 + 0.5) * row_h;
                        let is_today = yr == st_now.wYear as i32 && mo == st_now.wMonth as u32 && day == st_now.wDay as u32;
                        if is_today {
                            let pulse = 1.0 + 0.08 * (t * 3.0).sin();
                            if let Some(br_t) = solid(rt, hi_col) {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: 10.5 * s * pulse, radiusY: 10.5 * s * pulse }, &br_t);
                            }
                        }
                        if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.2 * fs_mul * s, if is_today { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_SEMI_BOLD }, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_today { rgba_u32(0xFFFFFF, 0.99) } else { fg_main })) {
                            draw_txt(rt, &day.to_string(), &tf_d, D2D_RECT_F { left: cx - col_w * 0.5, top: cy - 10.0 * s, right: cx + col_w * 0.5, bottom: cy + 10.0 * s }, &br_d);
                        }
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 16. PROCESSES — 3 DISTINCT THEMES + CLICKABLE × END-TASK & TASKMGR!
        //    Studio: Cutaway Titanium Rack | Stoneware: Ceramic Task Monitor | Cockpit: Gunmetal Process Radar
        // --------------------------------------------------------------------
        ExtWidgetId::Processes => {
            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::PowerPlasmaCore, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    let src = sub_rect(x, y, w, h, 0.13, 0.17, 0.62, 0.85);
                    if wcfg.show_header {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_mono, 9.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, rgba_u32(0x34D399, 0.96))) {
                            draw_txt(rt, "PROCESSES", &tf_h, D2D_RECT_F { left: src.left, top: src.top, right: src.right - 50.0 * s, bottom: src.top + 16.0 * s }, &br_h);
                        }
                    }
                    let tm_rc = D2D_RECT_F { left: src.right - 46.0 * s, top: src.top, right: src.right, bottom: src.top + 16.0 * s };
                    if let Some(br_tm) = solid(rt, if is_btn_hov(4) { accent } else { rgba_u32(0xFFFFFF, 0.12) }) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: tm_rc, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_tm);
                    }
                    if let (Some(tf_tm), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_mono, 7.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xFFFFFF, 0.95))) {
                        draw_txt(rt, "TaskMgr", &tf_tm, tm_rc, &br_t);
                    }
                    let show_kill = wcfg.feats[2];
                    for (i, pr) in rt_state.top_procs.iter().take(4).enumerate() {
                        let ry = src.top + (20.0 + i as f32 * 24.0) * s;
                        let mem_r = if show_kill { src.right - 22.0 * s } else { src.right };
                        if let (Some(tf_p), Some(br_p)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.8 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0xF1F5F9, 0.94)))) {
                            draw_txt(rt, &pr.name, &tf_p, D2D_RECT_F { left: src.left, top: ry, right: mem_r - 36.0 * s, bottom: ry + 20.0 * s }, &br_p);
                        }
                        if let (Some(tf_m), Some(br_m)) = (make_tf_1line(dw, custom_fonts, f_mono, 9.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, accent)) {
                            draw_txt(rt, &format!("{:.0}M", pr.mem_mb), &tf_m, D2D_RECT_F { left: mem_r - 40.0 * s, top: ry, right: mem_r - 2.0 * s, bottom: ry + 20.0 * s }, &br_m);
                        }
                        if show_kill {
                            let krc = D2D_RECT_F { left: src.right - 18.0 * s, top: ry + 2.0 * s, right: src.right, bottom: ry + 18.0 * s };
                            if let Some(br_k) = solid(rt, if is_btn_hov(i as u8) { rgba_u32(0xEF4444, 0.94) } else { rgba_u32(0xFFFFFF, 0.10) }) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: krc, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_k);
                            }
                            if let (Some(tf_x), Some(br_x)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xFFFFFF, 0.95))) {
                                draw_txt(rt, "×", &tf_x, krc, &br_x);
                            }
                        }
                    }
                    let p0 = rt_state.top_procs.first().map(|p| (p.mem_mb / 12.0).clamp(15.0, 95.0)).unwrap_or(55.0);
                    let p1 = rt_state.top_procs.get(1).map(|p| (p.mem_mb / 12.0).clamp(15.0, 95.0)).unwrap_or(38.0);
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.686, 0.184, 0.776, 0.778), 4.0 * s, p0, rgba_u32(0x38BDF8, 0.94), rgba_u32(0x0284C7, 0.98), t, 0.2, s, false);
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.818, 0.184, 0.910, 0.778), 4.0 * s, p1, rgba_u32(0x34D399, 0.94), rgba_u32(0x059669, 0.98), t, 1.8, s, false);
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        draw_stoneware_slab(rt, card_rc, 18.0 * s, s);
                    }
                    if wcfg.show_header {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_disp, 11.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0x2E2A24, 0.96)))) {
                            draw_txt(rt, "ACTIVE APPS", &tf_h, D2D_RECT_F { left: x + 16.0 * s, top: y + 12.0 * s, right: x + w - 80.0 * s, bottom: y + 36.0 * s }, &br_h);
                        }
                    }
                    let tm_rc = D2D_RECT_F { left: x + (lw - 70.0) * s, top: y + 13.0 * s, right: x + (lw - 14.0) * s, bottom: y + 34.0 * s };
                    if let Some(br_tm) = solid(rt, if is_btn_hov(4) { accent } else { rgba_u32(0xE6DEC9, 0.96) }) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: tm_rc, radiusX: 7.0 * s, radiusY: 7.0 * s }, &br_tm);
                    }
                    if let (Some(tf_tm), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 8.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_btn_hov(4) { rgba_u32(0xFFFFFF, 0.98) } else { rgba_u32(0x2E2A24, 0.94) })) {
                        draw_txt(rt, "TaskMgr", &tf_tm, tm_rc, &br_t);
                    }
                    let show_kill = wcfg.feats[2];
                    for (i, pr) in rt_state.top_procs.iter().take(4).enumerate() {
                        let ry = y + (44.0 + i as f32 * 33.0) * s;
                        let rrc = D2D_RECT_F { left: x + 14.0 * s, top: ry, right: x + w - 14.0 * s, bottom: ry + 28.0 * s };
                        if let Some(br_r) = solid(rt, rgba_u32(0xFAF6EC, 0.96)) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rrc, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_r);
                        }
                        let bar_w = (rrc.right - rrc.left) * (pr.mem_mb / 1200.0).clamp(0.08, 0.85);
                        if let Some(br_bar) = solid(rt, D2D1_COLOR_F { a: 0.16, ..accent }) {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: rrc.left, top: rrc.top, right: rrc.left + bar_w, bottom: rrc.bottom }, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_bar);
                        }
                        let mr = if show_kill { rrc.right - 28.0 * s } else { rrc.right - 8.0 * s };
                        if let (Some(tf_p), Some(br_p)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.2 * fs_mul * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0x2E2A24, 0.96)))) {
                            draw_txt(rt, &pr.name, &tf_p, D2D_RECT_F { left: rrc.left + 10.0 * s, top: rrc.top, right: mr - 48.0 * s, bottom: rrc.bottom }, &br_p);
                        }
                        if let (Some(tf_m), Some(br_m)) = (make_tf_1line(dw, custom_fonts, f_mono, 9.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING), solid(rt, accent)) {
                            draw_txt(rt, &format!("{:.0} MB", pr.mem_mb), &tf_m, D2D_RECT_F { left: mr - 54.0 * s, top: rrc.top, right: mr - 4.0 * s, bottom: rrc.bottom }, &br_m);
                        }
                        if show_kill {
                            let krc = D2D_RECT_F { left: rrc.right - 24.0 * s, top: rrc.top + 4.0 * s, right: rrc.right - 4.0 * s, bottom: rrc.bottom - 4.0 * s };
                            if let Some(br_k) = solid(rt, if is_btn_hov(i as u8) { rgba_u32(0xDC2626, 0.94) } else { rgba_u32(0xE6DEC9, 0.96) }) {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: krc, radiusX: 6.0 * s, radiusY: 6.0 * s }, &br_k);
                            }
                            if let (Some(tf_x), Some(br_x)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.0 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_btn_hov(i as u8) { rgba_u32(0xFFFFFF, 0.98) } else { rgba_u32(0x6E6558, 0.92) })) {
                                draw_txt(rt, "×", &tf_x, krc, &br_x);
                            }
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsCockpitCluster, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    let p0 = rt_state.top_procs.first();
                    let p1 = rt_state.top_procs.get(1);
                    let pct0 = p0.map(|p| (p.mem_mb / 12.0).clamp(12.0, 96.0)).unwrap_or(52.0);
                    let pct1 = p1.map(|p| (p.mem_mb / 12.0).clamp(10.0, 96.0)).unwrap_or(34.0);
                    draw_cockpit_needle(rt, x + w * 0.2698, y + h * 0.4621, w * 0.137, pct0, t, 0.2, s, stroke.as_ref());
                    draw_cockpit_needle(rt, x + w * 0.7281, y + h * 0.4621, w * 0.137, pct1, t, 1.7, s, stroke.as_ref());
                    if let (Some(tf_d), Some(br_d)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xE2E8F0, 0.92)))) {
                        draw_txt(rt, &format!("{:.0}M", p0.map(|p| p.mem_mb).unwrap_or(0.0)), &tf_d, sub_rect(x, y, w, h, 0.18, 0.56, 0.36, 0.67), &br_d);
                        draw_txt(rt, &format!("{:.0}M", p1.map(|p| p.mem_mb).unwrap_or(0.0)), &tf_d, sub_rect(x, y, w, h, 0.64, 0.56, 0.82, 0.67), &br_d);
                    }
                    let bar = sub_rect(x, y, w, h, 0.162, 0.796, 0.840, 0.896);
                    let sum_lbl = format!(
                        "#1 {} • #2 {}",
                        p0.map(|p| p.name.as_str()).unwrap_or("Idle"),
                        p1.map(|p| p.name.as_str()).unwrap_or("Idle"),
                    );
                    if let (Some(tf_s), Some(br_s)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, accent)) {
                        draw_txt(rt, &sum_lbl, &tf_s, D2D_RECT_F { left: bar.left + 4.0 * s, top: bar.top, right: bar.right - 52.0 * s, bottom: bar.bottom }, &br_s);
                    }
                    let tm_rc = D2D_RECT_F { left: bar.right - 50.0 * s, top: bar.top + 1.0 * s, right: bar.right - 2.0 * s, bottom: bar.bottom - 1.0 * s };
                    if let Some(br_tm) = solid(rt, if is_btn_hov(4) { accent } else { rgba_u32(0xFFFFFF, 0.14) }) {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: tm_rc, radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_tm);
                    }
                    if let (Some(tf_tm), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_mono, 7.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xFFFFFF, 0.96))) {
                        draw_txt(rt, "TaskMgr", &tf_tm, tm_rc, &br_t);
                    }
                }
            }
        }

        // --------------------------------------------------------------------
        // 17. RECYCLE BIN — 3 DISTINCT THEMES + CLICKABLE EMPTY BUTTON!
        //    Studio: Borosilicate Bin Vials | Stoneware: Ceramic Bin Console | Cockpit: Titanium Purge Core
        // --------------------------------------------------------------------
        ExtWidgetId::RecycleBin => {
            let fill_pct = ((rt_state.bin_bytes as f32 / (256.0 * 1024.0 * 1024.0)) * 100.0).clamp(10.0, 96.0);
            let mb = rt_state.bin_bytes as f64 / (1024.0 * 1024.0);
            let items_pct = (rt_state.bin_items as f32 * 4.0).clamp(10.0, 95.0);

            match variant {
                KineticExtVariant::LivingWorld => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::VitalsLabTanks, card_rc, 1.0) {
                            draw_fallback_chassis(rt, card_rc, 14.0 * s, rgba_u32(0xCBD5E1, 0.96), rgba_u32(0x94A3B8, 0.98), rgba_u32(0xFFFFFF, 0.30), s);
                        }
                    }
                    let v0 = sub_rect(x, y, w, h, 0.140, 0.222, 0.356, 0.785);
                    let v1 = sub_rect(x, y, w, h, 0.484, 0.222, 0.702, 0.785);
                    draw_borosilicate_fluid_fill(rt, v0, 6.0 * s, fill_pct, rgba_u32(0xF59E0B, 0.94), rgba_u32(0xD97706, 0.98), t, 0.5, s, true);
                    draw_borosilicate_fluid_fill(rt, v1, 6.0 * s, items_pct, rgba_u32(0x94A3B8, 0.90), rgba_u32(0x475569, 0.96), t, 2.0, s, true);
                    if wcfg.show_primary {
                        if let (Some(tf_v), Some(br_v)) = (make_tf_1line(dw, custom_fonts, f_disp, 12.5 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xFFFFFF, 0.98)))) {
                            draw_txt(rt, &format!("{:.0}MB", mb), &tf_v, D2D_RECT_F { left: v0.left, top: v0.bottom - 26.0 * s, right: v0.right, bottom: v0.bottom - 6.0 * s }, &br_v);
                            draw_txt(rt, &format!("{}", rt_state.bin_items), &tf_v, D2D_RECT_F { left: v1.left, top: v1.bottom - 26.0 * s, right: v1.right, bottom: v1.bottom - 6.0 * s }, &br_v);
                        }
                        if let (Some(tf_l), Some(br_l)) = (make_tf_1line(dw, custom_fonts, f_ui, 9.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0xF8FAFC, 0.94)))) {
                            draw_txt(rt, "BIN", &tf_l, D2D_RECT_F { left: v0.left, top: v0.top + 6.0 * s, right: v0.right, bottom: v0.top + 20.0 * s }, &br_l);
                            draw_txt(rt, "FILES", &tf_l, D2D_RECT_F { left: v1.left, top: v1.top + 6.0 * s, right: v1.right, bottom: v1.top + 20.0 * s }, &br_l);
                        }
                    }
                    // Opaque anodized metallic button caps with tactile mechanical push-down feedback!
                    if wcfg.feats[2] {
                        let bcx = x + w * 0.858;
                        let prs = is_btn_prs(1);
                        let bcy = y + h * 0.365 + if prs { 1.4 * s } else { 0.0 };
                        let br = if prs { 14.4 * s } else { 15.2 * s };
                        let (c_top, c_bot) = if prs {
                            (rgba_u32(0x991B1B, 0.99), rgba_u32(0x7F1D1D, 0.99))
                        } else if is_btn_hov(1) {
                            (rgba_u32(0xEF4444, 0.99), rgba_u32(0xB91C1C, 0.99))
                        } else {
                            (rgba_u32(0xDC2626, 0.99), rgba_u32(0x991B1B, 0.99))
                        };
                        if let Some(gb) = grad_v(rt, bcy - br, bcy + br, c_top, c_bot) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br, radiusY: br }, &gb);
                        }
                        if let Some(br_r) = solid(rt, if prs { rgba_u32(0x000000, 0.45) } else { rgba_u32(0xFCA5A5, 0.72) }) {
                            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br, radiusY: br }, &br_r, 1.1 * s, None);
                        }
                        if let (Some(tf_e), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 7.6 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xFFFFFF, 0.99))) {
                            draw_txt(rt, "Empty", &tf_e, D2D_RECT_F { left: bcx - br, top: bcy - 9.0 * s, right: bcx + br, bottom: bcy + 9.0 * s }, &br_t);
                        }
                    }
                    if wcfg.feats[3] {
                        let bcx = x + w * 0.858;
                        let prs = is_btn_prs(0);
                        let bcy = y + h * 0.655 + if prs { 1.4 * s } else { 0.0 };
                        let br = if prs { 14.4 * s } else { 15.2 * s };
                        let (c_top, c_bot) = if prs {
                            (rgba_u32(0x94A3B8, 0.99), rgba_u32(0x64748B, 0.99))
                        } else if is_btn_hov(0) {
                            (accent, D2D1_COLOR_F { r: accent.r * 0.78, g: accent.g * 0.78, b: accent.b * 0.78, a: 0.99 })
                        } else {
                            (rgba_u32(0xE2E8F0, 0.99), rgba_u32(0xBCC6D4, 0.99))
                        };
                        if let Some(gb) = grad_v(rt, bcy - br, bcy + br, c_top, c_bot) {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br, radiusY: br }, &gb);
                        }
                        if let Some(br_r) = solid(rt, if prs { rgba_u32(0x000000, 0.45) } else { rgba_u32(0x64748B, 0.65) }) {
                            rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: bcx, Y: bcy }, radiusX: br, radiusY: br }, &br_r, 1.1 * s, None);
                        }
                        if let (Some(tf_o), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 7.8 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, if is_btn_hov(0) && !prs { rgba_u32(0xFFFFFF, 0.99) } else { rgba_u32(0x1E293B, 0.94) })) {
                            draw_txt(rt, "Open", &tf_o, D2D_RECT_F { left: bcx - br, top: bcy - 9.0 * s, right: bcx + br, bottom: bcy + 9.0 * s }, &br_t);
                        }
                    }
                }
                KineticExtVariant::LiquidTank => {
                    if wcfg.show_plate && tr_card.visible {
                        draw_stoneware_slab(rt, card_rc, 20.0 * s, s);
                    }
                    let rcx = x + 66.0 * s;
                    let rcy = y + h * 0.52;
                    let rr = 42.0 * s;
                    if let Some(br_tk) = solid(rt, rgba_u32(0xDDD3BC, 0.95)) {
                        rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: rcx, Y: rcy }, radiusX: rr, radiusY: rr }, &br_tk, 8.0 * s, None);
                    }
                    if let Some(br_ac) = solid(rt, accent) {
                        let steps = ((fill_pct / 100.0) * 32.0).round() as usize;
                        for k in 0..steps.max(1) {
                            let a0 = -FRAC_PI_2 + (k as f32 / 32.0) * TAU;
                            let a1 = -FRAC_PI_2 + ((k + 1) as f32 / 32.0) * TAU;
                            rt.DrawLine(Vector2 { X: rcx + a0.cos() * rr, Y: rcy + a0.sin() * rr }, Vector2 { X: rcx + a1.cos() * rr, Y: rcy + a1.sin() * rr }, &br_ac, 8.0 * s, stroke.as_ref());
                        }
                    }
                    if wcfg.show_primary {
                        if let (Some(tf_n), Some(br_n)) = (make_tf_1line(dw, custom_fonts, f_disp, 17.5 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, ext_txt(rgba_u32(0x2E2A24, 0.96)))) {
                            draw_txt(rt, &format!("{}", rt_state.bin_items), &tf_n, D2D_RECT_F { left: rcx - 34.0 * s, top: rcy - 18.0 * s, right: rcx + 34.0 * s, bottom: rcy + 4.0 * s }, &br_n);
                        }
                        if let (Some(tf_s), Some(br_s)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.8 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0x6E6558, 0.92))) {
                            draw_txt(rt, "FILES", &tf_s, D2D_RECT_F { left: rcx - 34.0 * s, top: rcy + 4.0 * s, right: rcx + 34.0 * s, bottom: rcy + 20.0 * s }, &br_s);
                        }
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_disp, 13.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, ext_txt(rgba_u32(0x2E2A24, 0.96)))) {
                            draw_txt(rt, "Recycle Bin", &tf_h, D2D_RECT_F { left: x + 124.0 * s, top: y + 36.0 * s, right: x + w - 16.0 * s, bottom: y + 58.0 * s }, &br_h);
                        }
                        if let (Some(tf_m), Some(br_m)) = (make_tf_1line(dw, custom_fonts, f_mono, 11.2 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, accent)) {
                            draw_txt(rt, &format!("{:.1} MB used", mb), &tf_m, D2D_RECT_F { left: x + 124.0 * s, top: y + 60.0 * s, right: x + w - 16.0 * s, bottom: y + 82.0 * s }, &br_m);
                        }
                    }
                    if wcfg.feats[2] {
                        let erc = D2D_RECT_F { left: x + (lw - 82.0) * s, top: y + h * 0.56, right: x + (lw - 16.0) * s, bottom: y + h * 0.76 };
                        let hov = is_btn_hov(1);
                        let prs = is_btn_prs(1);
                        let (c_top, c_bot) = if hov {
                            (rgba_u32(0xEF4444, 0.98), rgba_u32(0xB91C1C, 0.99))
                        } else {
                            (
                                D2D1_COLOR_F { r: (accent.r * 1.08).min(1.0), g: (accent.g * 1.05).min(1.0), b: (accent.b * 1.02).min(1.0), a: 0.99 },
                                D2D1_COLOR_F { r: accent.r * 0.78, g: accent.g * 0.74, b: accent.b * 0.70, a: 0.99 },
                            )
                        };
                        let cap_rc = draw_tactile_button(rt, erc, 10.0 * s, c_top, c_bot, rgba_u32(0xFFF3DC, 0.60), hov, prs, s);
                        if let (Some(tf_e), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_ui, 10.2 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xFFFBEB, 0.98))) {
                            draw_txt(rt, "Empty", &tf_e, cap_rc, &br_t);
                        }
                    }
                }
                KineticExtVariant::Oscilloscope => {
                    if wcfg.show_plate && tr_card.visible {
                        if !draw_plate(rt, KineticPlate::PowerPlasmaCore, card_rc, 1.0) {
                            draw_cockpit_slab(rt, card_rc, 16.0 * s, accent, s);
                        }
                    }
                    let brc = sub_rect(x, y, w, h, 0.156, 0.184, 0.562, 0.488);
                    draw_phosphor_trace(rt, brc, fill_pct / 100.0, rgba_u32(0xF59E0B, 0.96), t, 0.4, s, stroke.as_ref());
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.686, 0.192, 0.776, 0.752), 4.0 * s, fill_pct, rgba_u32(0xF59E0B, 0.94), rgba_u32(0xB45309, 0.98), t, 0.3, s, false);
                    draw_borosilicate_fluid_fill(rt, sub_rect(x, y, w, h, 0.818, 0.192, 0.910, 0.752), 4.0 * s, items_pct, accent, rgba_u32(0x059669, 0.98), t, 1.9, s, false);
                    if wcfg.show_primary {
                        if let (Some(tf_h), Some(br_h)) = (make_tf_1line(dw, custom_fonts, f_mono, 10.0 * fs_mul * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING), solid(rt, rgba_u32(0xF59E0B, 0.96))) {
                            draw_txt(rt, &format!("BIN {:.0}MB • {}f", mb, rt_state.bin_items), &tf_h, sub_rect(x, y, w, h, 0.14, 0.54, 0.61, 0.69), &br_h);
                        }
                    }
                    // Place EMPTY & OPEN cleanly inside the dark titanium lower-left bay with tactile depression!
                    if wcfg.feats[2] {
                        let erc = sub_rect(x, y, w, h, 0.14, 0.71, 0.37, 0.86);
                        let hov = is_btn_hov(1);
                        let prs = is_btn_prs(1);
                        let cap_rc = draw_tactile_button(
                            rt,
                            erc,
                            6.0 * s,
                            if hov { rgba_u32(0xEF4444, 0.96) } else { rgba_u32(0x1E293B, 0.94) },
                            if hov { rgba_u32(0xB91C1C, 0.98) } else { rgba_u32(0x0F172A, 0.96) },
                            rgba_u32(0xF59E0B, 0.78),
                            hov,
                            prs,
                            s,
                        );
                        if let (Some(tf_e), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.6 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xFFFFFF, 0.96))) {
                            draw_txt(rt, "EMPTY", &tf_e, cap_rc, &br_t);
                        }
                    }
                    if wcfg.feats[3] {
                        let orc = sub_rect(x, y, w, h, 0.40, 0.71, 0.60, 0.86);
                        let hov = is_btn_hov(0);
                        let prs = is_btn_prs(0);
                        let cap_rc = draw_tactile_button(
                            rt,
                            orc,
                            6.0 * s,
                            if hov { accent } else { rgba_u32(0x283242, 0.92) },
                            if hov { D2D1_COLOR_F { r: accent.r * 0.7, g: accent.g * 0.7, b: accent.b * 0.7, a: 0.96 } } else { rgba_u32(0x161D28, 0.96) },
                            rgba_u32(0x94A3B8, 0.45),
                            hov,
                            prs,
                            s,
                        );
                        if let (Some(tf_o), Some(br_t)) = (make_tf_1line(dw, custom_fonts, f_mono, 8.6 * s, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER), solid(rt, rgba_u32(0xE2E8F0, 0.94))) {
                            draw_txt(rt, "OPEN", &tf_o, cap_rc, &br_t);
                        }
                    }
                }
            }
        }
    }

    end_elem_xf_slot(rt, card_prev);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinetic_amber_nixie_chrono_renders_6_tube_and_4_tube_modes() {
        use windows::core::Interface;
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Direct2D::Common::{
            D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
        };
        use windows::Win32::Graphics::Direct2D::{
            D2D1CreateFactory, ID2D1Factory, D2D1_FACTORY_TYPE_SINGLE_THREADED,
            D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        };
        use windows::Win32::Graphics::DirectWrite::{
            DWriteCreateFactory, DWRITE_FACTORY_TYPE_SHARED,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };

        assert_eq!(KineticClockVariant::NixieGlow.label(), "Amber Nixie Chrono");
        let (w6, h6) = KineticClockVariant::NixieGlow.logical_size_for_seconds(true);
        let (w4, h4) = KineticClockVariant::NixieGlow.logical_size_for_seconds(false);
        assert!(w6 > w4 + 100.0 && (h6 - h4).abs() < 0.1);

        let fw = 560i32;
        let fh = 420i32;
        let render_pair = || -> Vec<u8> {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_MULTITHREADED,
                );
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
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.055, g: 0.063, b: 0.095, a: 1.0 }));

                // Top: 6-tube HH:MM:SS (scale 1.15)
                let mut c6 = AppConfig::default();
                c6.dt_style = crate::config::ClockStyle::KineticNixieGlow;
                c6.dt_show_seconds = true;
                draw_kinetic_clock(
                    &rt,
                    &dw,
                    None,
                    36.0,
                    18.0,
                    1.15,
                    &c6,
                    KineticClockVariant::NixieGlow,
                    None,
                    None,
                );
                // Bottom: 4-tube HH:MM (scale 1.15)
                let mut c4 = c6.clone();
                c4.dt_show_seconds = false;
                draw_kinetic_clock(
                    &rt,
                    &dw,
                    None,
                    36.0,
                    216.0,
                    1.15,
                    &c4,
                    KineticClockVariant::NixieGlow,
                    None,
                    None,
                );

                let _ = rt.EndDraw(None, None);
                evict_kinetic_rt(&rt);
                let px = std::slice::from_raw_parts(bits as *const u8, (fw * fh * 4) as usize)
                    .to_vec();
                SelectObject(hdc, old);
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(hdc);
                px
            }
        };
        let buf = render_pair();
        // Verify bright amber pixels exist in the 5th/6th-tube seconds zone (x ~ 370..505, y ~ 40..145)
        let mut warm_sec_px = 0usize;
        for y in 40..145usize {
            for x in 370..505usize {
                let off = (y * (fw as usize) + x) * 4;
                let (b, g, r) = (buf[off], buf[off + 1], buf[off + 2]);
                if r > 170 && g > 100 && r > b.saturating_add(35) {
                    warm_sec_px += 1;
                }
            }
        }
        assert!(
            warm_sec_px > 200,
            "6-tube Amber Nixie Chrono must render glowing seconds tubes (warm_sec_px={})",
            warm_sec_px
        );

        if let Ok(dir) = std::env::var("AUTUMN_VERIFY_4K_DIR") {
            let cw = fw as u32;
            let ch = fh as u32;
            let row_stride = (cw * 4) as usize;
            let img_size = buf.len() as u32;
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
                bmp.extend_from_slice(&buf[y * row_stride..(y + 1) * row_stride]);
            }
            let _ = std::fs::write(format!("{}\\13_amber_nixie_chrono_6_and_4.bmp", dir), bmp);
        }
    }
}
