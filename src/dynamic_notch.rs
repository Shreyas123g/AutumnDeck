//! Native Rust + Direct2D Dynamic Notch / Dynamic Island for AutumnDeck (100% Free).
//!
//! Combines the best ideas from Boring Notch, Atoll, Droppy, MewNotch, QNotch, NotchDrop, and
//! Alcove — engineered clean-room in native Rust + Direct2D + Win32 OLE:
//! - 3 physical silhouettes (MacBook Flush Notch with concave ear fillets, Floating Island Pill,
//!   Slim Edge Lip) & 6 bespoke Direct2D themes + Match Wallpaper & Custom Accent.
//! - Apple/Droppy motion physics: hero-morphing album art (compact ear -> expanded card), pause
//!   shrink/dim bounce, track-change Sneak Peek bloom, magnetic pre-hover widen, sliding spring
//!   tab indicator, scrolling song title marquee, and radial album-art ambient glow.
//! - Crisp custom Direct2D vector icons throughout (zero ASCII button labels).
//! - 5-tab expanded deck:
//!   0. Media (SMTC live timeline + interactive scrub seek, 12-bar WASAPI EQ, Volume, Audio Switcher)
//!   1. Drop Shelf (Win32 OLE drag-in & drag-out, real WIC/Shell file thumbnails, clipboard image
//!      paste, and built-in Wi-Fi Phone-to-PC QR Code Drop server!)
//!   2. Tools (Pomodoro, 4 Quick Switches, 1-Click Screen Eyedropper Color Picker, Snip Screenshot,
//!      Inline Quick Calculator & Unit Converter / Scratchpad, Clipboard History)
//!   3. Calendar & Weather (Mini Month Calendar + Live Weather + Bluetooth Devices)
//!   4. Vitals (CPU, GPU, RAM, Temp, Live Net Speed, Battery & Clock)
//! - Game Mode choice: Hide Completely OR QNotch-style click-through 1-line Telemetry Strip.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::rc::Rc;
use std::sync::Once;
use std::time::{Duration, Instant};

use windows::core::{implement, w, PCWSTR, Result as WinResult};
use windows::Win32::Foundation::{
    COLORREF, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, E_FAIL, HGLOBAL,
    HINSTANCE, HWND, LPARAM, LRESULT, POINT, POINTL, RECT, SIZE, S_OK, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1LinearGradientBrush,
    ID2D1PathGeometry, ID2D1RadialGradientBrush, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_BRUSH_PROPERTIES,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
    D2D1_BITMAP_PROPERTIES, D2D1_BRUSH_PROPERTIES,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_EXTEND_MODE_WRAP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW,
    MonitorFromPoint, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl, RegisterDragDrop,
    ReleaseStgMedium, RevokeDragDrop, CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY,
    DROPEFFECT_LINK, DROPEFFECT_NONE,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_CAPITAL, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON, VK_SHIFT,
};
use windows::Win32::UI::Shell::{
    BHID_DataObject, DragQueryFileW, IShellItem, SHCreateItemFromParsingName, ShellExecuteW, HDROP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetCursorPos, GetWindowLongPtrW, LoadCursorW,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetWindowDisplayAffinity, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, UpdateLayeredWindow, GWL_EXSTYLE, HWND_TOPMOST, IDC_ARROW,
    IDC_CROSS, IDC_HAND, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNORMAL, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use crate::notch_convert::{
    available_targets_for, available_targets_for_batch, converted_output_dir, ConvertJobState,
    ConvertTarget, ConverterRunner, MissingTool,
};
use crate::notch_extras::{
    capture_external_foreground, execute_phone_mouse_or_lock, is_window_topmost,
    load_quick_snippets, poll_privacy_sensors, save_quick_snippets, spawn_bt_battery_poll,
    spawn_image_file_ocr, toggle_default_mic_mute, toggle_window_always_on_top, BtBatteryDevice,
    PrivacySensorState, QuickSnippet, VoiceMemoRecorder,
};
use crate::notch_creator::{
    copy_file_to_clipboard, kelvin_warmth_rgb, open_path_in_shell, read_clipboard_text_utf16,
    EdgeLightOverlay, NativeMp4Recorder, PrivacyCloakOverlay, TeleprompterState,
};
use crate::notch_feeds::{
    active_foreground_exe_lower, focus_agent_ide_window, match_per_app_rule,
    request_notification_access_async, sample_agent_hook_curl, snapshot_agent_integrations,
    toggle_agent_integration, upgrade_legacy_installed_hooks, ActiveRenderExport, AgentFeedEvent,
    AgentGateDecision, AgentGateMode, AgentHookMessage, AgentHookServer, AgentIntegrationKind,
    AgentIntegrationSnapshot, AgentLiveSession, AgentStatusKind, NightLightGuardState,
    NoticeAccessStatus, NotificationMirrorEngine, PendingAgentGate, PerAppNotchRule,
    RenderExportWatcher, AGENT_HOOK_PORT,
};
use crate::notch_plus_hud::{
    draw_plus_alert_hud, draw_plus_compact_live_hud, draw_plus_meter_hud,
    draw_plus_slim_telemetry, draw_plus_sneak_peek_hud, plus_hud_split_x, PlusAlertDrawCtx,
    PlusAlertKind, PlusCompactLiveKind, PlusMeterKind,
};
use crate::notch_plus_skins::{
    draw_plus_art_frame, draw_plus_compact_resting, draw_plus_control_pill,
    draw_plus_expanded_backdrop, draw_plus_media_left_instrument, draw_plus_notch_shell,
    draw_plus_play_disc, draw_plus_scrubber, draw_plus_theme_preview, draw_plus_transport_key,
    draw_plus_under_glass_glare, draw_plus_visualizer, draw_plus_volume_bar,
    plus_expanded_content_insets_for_tab, plus_expanded_media_layout, plus_has_thick_bezel,
    plus_notch_accent, plus_notch_ink_palette, plus_uses_live_refraction,
    reset_last_shell_used_gpu, PlusSkinAnimState,
};
use crate::notch_pro::{
    enumerate_monitor_full_rects, parse_natural_reminder, spawn_notch_refracted_backdrop,
    suppress_native_win_osd_if_visible, LyricsEngine, LyricsTrackData, ReminderEngine,
};
use windows_numerics::Vector2;

use crate::config::{
    enumerate_connected_monitors, AppConfig, NotchIdleMode, NotchShape, NotchTheme,
};
use crate::i18n::{active_dwrite_locale, tr, tr_month, tr_weekday_short};
use crate::notch_utils::{
    calendar_month_layout, create_pbgra_d2d_bitmap, eval_quick_calc, sample_screen_pixel,
    save_clipboard_image_to_temp, set_keep_awake,
    spawn_screen_drag_snip_to_qr, spawn_screen_region_picker, spawn_shelf_thumbnail_bgra,
    ActiveDownloadInfo, PhoneDropEvent, PhoneDropServer, SharedShelfFile, SnipQrServer,
};
use crate::system_media::{
    shorten_audio_device_name, CcAction, CcSnapshot, MediaSnapshot, MediaTimeline,
    PerAppAudioSession,
};
use crate::taskbar_hide::{has_maximized_or_fullscreen_on_monitor, is_fullscreen_game_on_monitor};
use crate::theme::ThemePalette;
use crate::widgets_extra::write_clipboard_text_pub;

/// Resolves `(prev_line, primary_line, next_line)` for the Dynamic Notch Live Lyrics view.
/// When synced lyrics are already loaded (`found == true`) and playback is still in an instrumental
/// intro before the first LRC timestamp (`cur_l == None`), shows a pulsing musical indicator instead
/// of falsely claiming `"No synced lyrics found for this track"`.
fn resolve_lyrics_display_triple<'a>(
    active_lyrics: Option<&'a LyricsTrackData>,
    live_pos: f32,
    is_loading: bool,
    aurora_phase: f32,
) -> (Option<&'a str>, String, Option<&'a str>) {
    let has_loaded_lyrics = active_lyrics.is_some_and(|d| d.found);
    let (prev_l, cur_l, next_l) = active_lyrics
        .map(|d| d.lines_triple_at(live_pos))
        .unwrap_or((None, None, None));
    let primary_txt = if let Some(c) = cur_l {
        c.to_string()
    } else if has_loaded_lyrics {
        let pulse_step = ((aurora_phase * 2.2) as usize) % 3;
        match pulse_step {
            0 => "♪  •  ·  ·".to_string(),
            1 => "♪  ·  •  ·".to_string(),
            _ => "♪  ·  ·  •".to_string(),
        }
    } else if is_loading {
        tr("Finding synced lyrics…").into_owned()
    } else {
        tr("No synced lyrics found for this track").into_owned()
    };
    (prev_l, primary_txt, next_l)
}

pub const NOTCH_WND_CLASS: PCWSTR = w!("AutumnDeckDynamicNotchWnd");
const MAX_SHELF_ITEMS: usize = 8;
const CANVAS_BASE_W: f32 = 580.0;
const CANVAS_BASE_H: f32 = 304.0;
const MK_LBUTTON_FLAG: u32 = 0x0001;

static REGISTER_NOTCH_ONCE: Once = Once::new();

#[inline]
fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

#[inline]
fn pt2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

pub fn register_notch_class(
    hinst: HINSTANCE,
    wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
) {
    REGISTER_NOTCH_ONCE.call_once(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            lpszClassName: NOTCH_WND_CLASS,
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
    });
}

/// Active tab inside the clean 5-space Dynamic Notch deck (Media, Shelf, Convert, Tools, Cal).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NotchTab {
    #[default]
    Media = 0,
    Shelf = 1,
    Convert = 2,
    Tools = 3,
    Calendar = 4,
}

impl NotchTab {
    pub const ALL: [NotchTab; 5] = [
        NotchTab::Media,
        NotchTab::Shelf,
        NotchTab::Convert,
        NotchTab::Tools,
        NotchTab::Calendar,
    ];

    pub const fn idx(self) -> usize {
        self as usize
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Media => "Now",
            Self::Shelf => "Shelf",
            Self::Convert => "Convert",
            Self::Tools => "Tools",
            Self::Calendar => "Cal",
        }
    }

    pub fn step(self, delta: i32) -> Self {
        let n = Self::ALL.len() as i32;
        let next = (self as i32 + delta).rem_euclid(n) as usize;
        Self::ALL[next]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotchHudAlert {
    pub kind: NotchHudKind,
    pub label: String,
    pub value_text: String,
    pub progress: Option<f32>,
    pub accent_rgb: (u8, u8, u8),
    pub expires_at: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotchHudKind {
    Volume,
    Muted,
    Brightness,
    CapsLock,
    Power,
    ShelfDropped,
    ColorPicked,
    Reminder,
    Notification,
    AgentEvent,
    AgentGate,
    NightLightGuard,
    RenderComplete,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShelfClipCategory {
    File,
    Link,
    Color,
    Code,
    Text,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ShelfFilterTab {
    All,
    Pinned,
    Links,
    Colors,
    Code,
    Snippets,
}

impl ShelfFilterTab {
    const ALL: [ShelfFilterTab; 6] = [
        ShelfFilterTab::All,
        ShelfFilterTab::Pinned,
        ShelfFilterTab::Links,
        ShelfFilterTab::Colors,
        ShelfFilterTab::Code,
        ShelfFilterTab::Snippets,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Pinned => "Pin",
            Self::Links => "Links",
            Self::Colors => "Colors",
            Self::Code => "Code",
            Self::Snippets => "Snips",
        }
    }
}

fn parse_hex_color_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let t = s.trim();
    let hex = t.strip_prefix('#')?;
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        return Some((r, g, b));
    }
    if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
        return Some((r, g, b));
    }
    None
}

fn classify_text_clip(trimmed: &str) -> (ShelfClipCategory, Option<(u8, u8, u8)>) {
    if let Some(rgb) = parse_hex_color_rgb(trimmed) {
        return (ShelfClipCategory::Color, Some(rgb));
    }
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("www.")
    {
        return (ShelfClipCategory::Link, None);
    }
    let looks_code = trimmed.contains("=>")
        || trimmed.contains("::")
        || trimmed.contains("fn ")
        || trimmed.contains("const ")
        || trimmed.contains("let ")
        || trimmed.contains("import ")
        || trimmed.contains("def ")
        || trimmed.contains("SELECT ")
        || (trimmed.contains('{') && trimmed.contains('}'))
        || (trimmed.contains('(') && trimmed.contains(';') && trimmed.len() <= 240);
    if looks_code {
        return (ShelfClipCategory::Code, None);
    }
    (ShelfClipCategory::Text, None)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfItem {
    pub is_file: bool,
    pub pinned: bool,
    pub category: ShelfClipCategory,
    pub color_rgb: Option<(u8, u8, u8)>,
    pub display_name: String,
    pub subtitle: String,
    pub ext_badge: String,
    pub payload: String,
    pub ocr_text: Option<String>,
}

impl ShelfItem {
    pub fn from_file_path(path: &str) -> Self {
        let p = Path::new(path);
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(path)
            .to_string();
        let is_dir = p.is_dir();
        let ext = if is_dir {
            "DIR".to_string()
        } else {
            p.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.chars().take(4).collect::<String>().to_ascii_uppercase())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "FILE".to_string())
        };
        let sub = if is_dir {
            "Folder".to_string()
        } else if let Ok(meta) = std::fs::metadata(p) {
            format_byte_size(meta.len())
        } else {
            "File".to_string()
        };
        Self {
            is_file: true,
            pinned: false,
            category: ShelfClipCategory::File,
            color_rgb: None,
            display_name: name,
            subtitle: sub,
            ext_badge: ext,
            payload: path.to_string(),
            ocr_text: None,
        }
    }

    pub fn from_text(raw: &str) -> Self {
        let trimmed = raw.trim();
        let (cat, color_rgb) = classify_text_clip(trimmed);
        let first_line = trimmed
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or(trimmed)
            .trim();
        let display = first_line.chars().take(34).collect::<String>();
        let (sub, badge) = match cat {
            ShelfClipCategory::Color => ("Color".to_string(), "HEX"),
            ShelfClipCategory::Link => ("Link".to_string(), "URL"),
            ShelfClipCategory::Code => ("Code".to_string(), "CODE"),
            _ => (format!("{} chars", trimmed.chars().count()), "TXT"),
        };
        Self {
            is_file: false,
            pinned: false,
            category: cat,
            color_rgb,
            display_name: display,
            subtitle: sub,
            ext_badge: badge.to_string(),
            payload: trimmed.to_string(),
            ocr_text: None,
        }
    }

    fn matches_filter(&self, tab: ShelfFilterTab) -> bool {
        match tab {
            ShelfFilterTab::All => true,
            ShelfFilterTab::Pinned => self.pinned,
            ShelfFilterTab::Links => self.category == ShelfClipCategory::Link,
            ShelfFilterTab::Colors => self.category == ShelfClipCategory::Color,
            ShelfFilterTab::Code => self.category == ShelfClipCategory::Code,
            ShelfFilterTab::Snippets => false,
        }
    }

    fn matches_search(&self, query: &str) -> bool {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return true;
        }
        self.display_name.to_ascii_lowercase().contains(&q)
            || self.payload.to_ascii_lowercase().contains(&q)
            || self
                .ocr_text
                .as_deref()
                .map(|t| t.to_ascii_lowercase().contains(&q))
                .unwrap_or(false)
    }
}

fn format_byte_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn format_mm_ss(secs: f32) -> String {
    let s = secs.max(0.0).floor() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[derive(Clone, Debug)]
pub enum NotchAction {
    None,
    SendCc(CcAction),
    PomodoroToggle,
    PomodoroReset,
    PomodoroCyclePreset,
    PomodoroStepMins(i16),
    ToggleAgentGate,
    CopyClipboardText(#[allow(dead_code)] String),
    OpenStudioNotch,
    UpdateCreatorConfig {
        edge_light_width: Option<u8>,
        edge_light_warmth: Option<i8>,
        teleprompter_wpm: Option<u16>,
        teleprompter_hide_share: Option<bool>,
        teleprompter_script: Option<String>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum ToolsSubView {
    #[default]
    Controls,
    Mixer,
    Studio,
    Teleprompter,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum CalSubView {
    #[default]
    Overview,
    Notices,
    Agents,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NotchHit {
    None,
    Body,
    Tab(NotchTab),
    CaffeinateToggle,
    PinToggle,
    FocusMediaArt,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    SeekBar,
    VolMute,
    VolSlider,
    AudioOutputCycle,
    AppMute(usize),
    AppVolSlider(usize),
    ShelfItem(usize),
    ShelfOpen(usize),
    ShelfCopy(usize),
    ShelfPin(usize),
    ShelfRemove(usize),
    ShelfFilter(ShelfFilterTab),
    ShelfSearchInput,
    ShelfSearchClear,
    ShelfSnippetCopy(usize),
    ShelfSnippetDelete(usize),
    ShelfSnippetAddClip,
    ShelfAddClip,
    ShelfPhoneQrToggle,
    ShelfOpenPhoneFolder,
    ShelfClearAll,
    ConvertPickFile,
    ConvertUseShelf(usize),
    ConvertTarget(usize),
    ConvertPagePrev,
    ConvertPageNext,
    ConvertInstallTool(MissingTool),
    ConvertClearFile,
    ConvertOpenOutput,
    ConvertOpenFolder,
    ConvertResetStatus,
    PomoToggle,
    PomoReset,
    PomoPreset,
    PomoStepMins(i16),
    ToolEyedropper,
    ToolMicMute,
    ToolPinTop,
    QuickWifi,
    QuickBt,
    QuickNight,
    QuickSaver,
    CalcInput,
    CalcCopyResult,
    PickedSwatch(usize),
    CalPrevMonth,
    CalNextMonth,
    CalToday,
    CalSetView(CalSubView),
    NoticeDismiss(u32),
    NoticeClearAll,
    NoticeRequestAccess,
    AgentFocusWindow(usize),
    AgentToggleIntegration(u8),
    AgentToggleGate,
    AgentGateAllow,
    AgentGateDeny,
    AgentGateFocus,
    #[allow(dead_code)]
    AgentCopyHookCmd,
    #[allow(dead_code)]
    AgentSendTestEvent,
    AgentClearAll,
    ToolSnipQr,
    SnipQrClose,
    SnipQrOpenFile,
    SnipQrCopyOcr,
    SnipDecodedOpen,
    SnipDecodedCopy,
    SnipTogglePhoneQr,
    ToolsToggleMixer,
    ToolsSetView(ToolsSubView),
    CreatorEdgeLightToggle,
    CreatorEdgeLightTemp(i8),
    CreatorEdgeLightWidth(i8),
    CreatorPrivacyCloak,
    CreatorTeleprompterOpen,
    CreatorTeleprompterPlayPause,
    CreatorTeleprompterWpm(i16),
    CreatorTeleprompterHideShare,
    CreatorTeleprompterRestart,
    CreatorTeleprompterPaste,
    CreatorRecFull,
    CreatorRecArea,
    CreatorRecStop,
    CreatorRecCopy,
    CreatorRecOpen,
    CreatorRecDismiss,
    CreatorVoiceMemoStart,
    CreatorVoiceMemoStop,
    CreatorVoiceMemoCopy,
    CreatorVoiceMemoOpen,
    CreatorVoiceMemoDismiss,
    MediaLyricsToggle,
    MediaMixerToggle,
    LiveBubble,
    ReminderQuick15m,
    HudActionPrimary,
    HudActionSecondary,
}

struct NotchHitRect {
    zone: NotchHit,
    rect: D2D_RECT_F,
}

struct DibSurface {
    mem_dc: HDC,
    hbmp: HBITMAP,
    old: HGDIOBJ,
    #[allow(dead_code)]
    bits: *mut c_void,
    w: i32,
    h: i32,
}

impl DibSurface {
    fn new(w: i32, h: i32) -> Option<Self> {
        let w = w.max(1);
        let h = h.max(1);
        unsafe {
            let mem_dc = CreateCompatibleDC(None);
            if mem_dc.0.is_null() {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(hbmp) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(mem_dc);
                return None;
            };
            let old = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
            Some(Self { mem_dc, hbmp, old, bits, w, h })
        }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_dc.0.is_null() {
                if !self.old.0.is_null() {
                    let _ = SelectObject(self.mem_dc, self.old);
                }
                if !self.hbmp.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(self.hbmp.0));
                }
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}

// =================================================================================================
// Native Win32 OLE Drag-and-Drop (`IDropTarget` drag-in + `IDropSource` drag-out)
// =================================================================================================

#[derive(Default)]
struct SharedDropQueue {
    dragging_over: bool,
    dropped_items: Vec<ShelfItem>,
}

#[implement(IDropTarget)]
struct NotchDropTarget {
    shared: Rc<RefCell<SharedDropQueue>>,
}

impl IDropTarget_Impl for NotchDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: windows::core::Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        let can_accept = pdataobj.as_ref().is_some_and(data_object_has_supported_format);
        if let Ok(mut q) = self.shared.try_borrow_mut() {
            q.dragging_over = can_accept;
        }
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = if can_accept { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
            }
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        let can_accept = self
            .shared
            .try_borrow()
            .map(|q| q.dragging_over)
            .unwrap_or(false);
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = if can_accept { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> WinResult<()> {
        if let Ok(mut q) = self.shared.try_borrow_mut() {
            q.dragging_over = false;
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: windows::core::Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        let mut items = Vec::new();
        if let Some(obj) = pdataobj.as_ref() {
            items = extract_shelf_items_from_data_object(obj);
        }
        let accepted = !items.is_empty();
        if let Ok(mut q) = self.shared.try_borrow_mut() {
            q.dragging_over = false;
            q.dropped_items.extend(items);
        }
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = if accepted { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
            }
        }
        Ok(())
    }
}

#[implement(IDropSource)]
struct NotchDropSource;

impl IDropSource_Impl for NotchDropSource_Impl {
    fn QueryContinueDrag(
        &self,
        fescapepressed: windows::core::BOOL,
        grfkeystate: MODIFIERKEYS_FLAGS,
    ) -> windows::core::HRESULT {
        if fescapepressed.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if (grfkeystate.0 & MK_LBUTTON_FLAG) == 0 {
            return DRAGDROP_S_DROP;
        }
        S_OK
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> windows::core::HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

fn data_object_has_supported_format(obj: &IDataObject) -> bool {
    let hdrop_fmt = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let text_fmt = FORMATETC {
        cfFormat: CF_UNICODETEXT.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe { obj.QueryGetData(&hdrop_fmt).is_ok() || obj.QueryGetData(&text_fmt).is_ok() }
}

fn extract_shelf_items_from_data_object(obj: &IDataObject) -> Vec<ShelfItem> {
    let mut out = Vec::new();
    let hdrop_fmt = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        if let Ok(mut stg) = obj.GetData(&hdrop_fmt) {
            let hglobal = stg.u.hGlobal;
            if !hglobal.0.is_null() {
                let hdrop = HDROP(hglobal.0);
                let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
                for idx in 0..count.min(MAX_SHELF_ITEMS as u32) {
                    let len = DragQueryFileW(hdrop, idx, None) as usize;
                    if len > 0 {
                        let mut buf = vec![0u16; len + 1];
                        let copied = DragQueryFileW(hdrop, idx, Some(&mut buf)) as usize;
                        if copied > 0 {
                            let path = String::from_utf16_lossy(&buf[..copied]);
                            if !path.trim().is_empty() {
                                out.push(ShelfItem::from_file_path(&path));
                            }
                        }
                    }
                }
            }
            ReleaseStgMedium(&mut stg);
        }
    }
    if !out.is_empty() {
        return out;
    }

    let text_fmt = FORMATETC {
        cfFormat: CF_UNICODETEXT.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        if let Ok(mut stg) = obj.GetData(&text_fmt) {
            let hglobal = stg.u.hGlobal;
            if !hglobal.0.is_null() {
                let ptr = GlobalLock(HGLOBAL(hglobal.0)) as *const u16;
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while len < 2048 && *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    let txt = String::from_utf16_lossy(slice);
                    if !txt.trim().is_empty() {
                        out.push(ShelfItem::from_text(&txt));
                    }
                    let _ = GlobalUnlock(HGLOBAL(hglobal.0));
                }
            }
            ReleaseStgMedium(&mut stg);
        }
    }
    out
}

fn start_file_drag_out(path: &str) -> bool {
    if !Path::new(path).exists() {
        return false;
    }
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let Ok(item): WinResult<IShellItem> =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)
        else {
            return false;
        };
        let Ok(data_obj): WinResult<IDataObject> = item.BindToHandler(None, &BHID_DataObject)
        else {
            return false;
        };
        let drop_src: IDropSource = NotchDropSource.into();
        let mut effect = DROPEFFECT_NONE;
        let hr = DoDragDrop(
            &data_obj,
            &drop_src,
            DROPEFFECT_COPY | DROPEFFECT_LINK,
            &mut effect,
        );
        hr != E_FAIL
    }
}

// =================================================================================================
// Live Snapshot Passed From AppState
// =================================================================================================

#[derive(Clone)]
pub struct NotchLiveSnapshot {
    pub media: MediaSnapshot,
    pub timeline: MediaTimeline,
    pub cc: CcSnapshot,
    pub app_sessions: Vec<PerAppAudioSession>,
    pub bands: [f32; 12],
    pub audio_active: bool,
    pub cpu_pct: f32,
    pub gpu_pct: f32,
    pub ram_pct: f32,
    pub temp_c: f32,
    pub bat_pct: f32,
    pub net_down_mbps: f32,
    pub net_up_mbps: f32,
    pub weather_temp_c: f32,
    pub weather_cond: String,
    pub weather_city: String,
    pub weather_valid: bool,
    pub pomo_running: bool,
    pub pomo_break: bool,
    pub pomo_rem_secs: u32,
    pub pomo_total_secs: u32,
    pub clip_items: Vec<String>,
    pub palette: ThemePalette,
    pub clean_top_bar_on: bool,
    pub clean_top_bar_floating: bool,
    pub top_bar_safe_max_w: f32,
    pub use_24h: bool,
}

impl Default for NotchLiveSnapshot {
    fn default() -> Self {
        Self {
            media: MediaSnapshot::default(),
            timeline: MediaTimeline::default(),
            cc: CcSnapshot::default(),
            app_sessions: Vec::new(),
            bands: [0.0; 12],
            audio_active: false,
            cpu_pct: 0.0,
            gpu_pct: 0.0,
            ram_pct: 0.0,
            temp_c: 0.0,
            bat_pct: 0.0,
            net_down_mbps: 0.0,
            net_up_mbps: 0.0,
            weather_temp_c: 22.0,
            weather_cond: String::new(),
            weather_city: String::new(),
            weather_valid: false,
            pomo_running: false,
            pomo_break: false,
            pomo_rem_secs: 25 * 60,
            pomo_total_secs: 25 * 60,
            clip_items: Vec::new(),
            palette: ThemePalette::autumn(),
            clean_top_bar_on: false,
            clean_top_bar_floating: false,
            top_bar_safe_max_w: 0.0,
            use_24h: false,
        }
    }
}

// =================================================================================================
// DynamicNotchEngine
// =================================================================================================

pub struct DynamicNotchEngine {
    hinst: HINSTANCE,
    hwnd: HWND,
    window_shown: bool,
    click_through: bool,
    drag_drop_registered: bool,
    drop_queue: Rc<RefCell<SharedDropQueue>>,

    // Direct2D / DirectWrite / WIC resources
    d2d: Option<ID2D1Factory>,
    dw: Option<IDWriteFactory>,
    wic: Option<IWICImagingFactory>,
    dc_rt: Option<ID2D1DCRenderTarget>,
    dib: Option<DibSurface>,
    dib_bound: bool,
    tf_title: Option<IDWriteTextFormat>,
    tf_sub: Option<IDWriteTextFormat>,
    tf_sub_sm: Option<IDWriteTextFormat>,
    tf_micro: Option<IDWriteTextFormat>,
    tf_badge: Option<IDWriteTextFormat>,
    tf_num: Option<IDWriteTextFormat>,
    tf_hero: Option<IDWriteTextFormat>,
    tf_lyr_active: Option<IDWriteTextFormat>,
    tf_locale: String,
    tf_scale_key: i32,

    // Cached album cover & async file thumbnails
    cover_seq: u64,
    cover_bmp: Option<ID2D1Bitmap>,
    cover_accent_rgb: (u8, u8, u8),
    shelf_thumbs: HashMap<String, ID2D1Bitmap>,
    shelf_thumb_rxs: Vec<(String, std::sync::mpsc::Receiver<Option<(u32, u32, Vec<u8>)>>)>,
    snip_preview_bmp: Option<ID2D1Bitmap>,
    refract_bmp: Option<ID2D1Bitmap>,
    refract_rx: Option<std::sync::mpsc::Receiver<Option<(u32, u32, Vec<u8>)>>>,
    refract_key: (String, u64, i32, i32),
    last_refract_check: Instant,

    // Geometry / Monitor placement
    mon_rect: RECT,
    dpi_u: f32,
    canvas_x: i32,
    canvas_y: i32,
    canvas_w: i32,
    canvas_h: i32,
    current_pill_rect: D2D_RECT_F,
    hit_rects: Vec<NotchHitRect>,

    // Apple / Droppy Spring Physics & Motion State
    expand_t: f32,
    expand_v: f32,
    pre_hover_t: f32,
    hud_t: f32,
    sneak_t: f32,
    slim_t: f32,
    tab_slide_t: f32,
    tab_slide_v: f32,
    art_play_scale: f32,
    art_play_v: f32,
    btn_bounce: f32,
    marquee_phase: f32,
    aurora_phase: f32,
    album_spin: f32,
    smooth_bands: [f32; 12],
    last_tick: Instant,
    hover_enter_at: Option<Instant>,
    hover_leave_at: Option<Instant>,

    // Interactive State
    expanded_target: bool,
    pinned_open: bool,
    mouse_inside: bool,
    active_tab: NotchTab,
    hovered_hit: NotchHit,
    pressed_hit: NotchHit,
    dragging_volume: bool,
    dragging_seek: bool,
    dragging_app_vol: Option<usize>,
    seek_preview_frac: Option<f32>,
    pending_shelf_drag: Option<(usize, POINT)>,
    shelf_items: Vec<ShelfItem>,
    shelf_filter: ShelfFilterTab,
    shelf_search: String,
    shelf_search_focused: bool,
    shelf_ocr_rxs: Vec<(String, std::sync::mpsc::Receiver<Option<String>>)>,
    snippets: Vec<QuickSnippet>,
    snippet_copied_idx: Option<(usize, Instant)>,
    last_ingested_clip: String,
    clip_flash: Option<(usize, Instant)>,

    // Power Utilities State (Phone QR Drop, Snip-to-QR, File Converter, Eyedropper, Inline Calc/Notes, Calendar Offset, Caffeinate, Downloads)
    converter: ConverterRunner,
    convert_sources: Vec<std::path::PathBuf>,
    convert_page: usize,
    convert_targets: Vec<ConvertTarget>,
    convert_prompt_tool: Option<MissingTool>,
    convert_last_added_out: Option<std::path::PathBuf>,
    privacy: PrivacySensorState,
    last_privacy_poll: Instant,
    bt_devices: Vec<BtBatteryDevice>,
    bt_poll_rx: Option<std::sync::mpsc::Receiver<Vec<BtBatteryDevice>>>,
    last_bt_poll: Instant,
    bt_low_notified: std::collections::HashSet<String>,
    last_external_hwnd: isize,
    last_external_title: String,
    pinned_top_hwnd: isize,
    voice_memo: VoiceMemoRecorder,
    memo_copied_at: Option<Instant>,
    phone_drop: Option<PhoneDropServer>,
    phone_drop_count: u32,
    snip_qr: Option<SnipQrServer>,
    snip_qr_rx: Option<std::sync::mpsc::Receiver<Option<SnipQrServer>>>,
    snip_qr_last_dl: u32,
    snip_show_phone_qr: bool,
    qr_copied_at: Option<Instant>,
    tools_subview: ToolsSubView,
    edge_light: EdgeLightOverlay,
    privacy_cloak: PrivacyCloakOverlay,
    teleprompter: TeleprompterState,
    recorder: NativeMp4Recorder,
    rec_region_rx: Option<std::sync::mpsc::Receiver<Option<RECT>>>,
    rec_copied_at: Option<Instant>,
    capture_excluded_applied: bool,
    cal_subview: CalSubView,
    notice_mirror: NotificationMirrorEngine,
    agent_server: Option<AgentHookServer>,
    agent_events: Vec<AgentFeedEvent>,
    agent_session: Option<AgentLiveSession>,
    pending_agent_gate: Option<PendingAgentGate>,
    agent_gate_mode: AgentGateMode,
    agent_hook_copied_at: Option<Instant>,
    agent_integ: AgentIntegrationSnapshot,
    night_light_guard: NightLightGuardState,
    render_watcher: RenderExportWatcher,
    last_completed_render: Option<ActiveRenderExport>,
    last_hud_notice_id: u32,
    last_hud_agent_hint: String,
    slim_by_app_rule: bool,
    eyedropper_active: bool,
    eyedropper_rgb: (u8, u8, u8),
    eyedropper_arm_at: Option<Instant>,
    picked_swatches: Vec<(u8, u8, u8)>,
    calc_input: String,
    calc_focused: bool,
    calc_copied_at: Option<Instant>,
    cal_month_offset: i32,
    keep_awake: bool,
    // Live Downloads + Privacy Sensors persistent single background worker (0 UI-thread COM stalls, 0 thread churn!)
    active_download: Option<ActiveDownloadInfo>,
    env_req_tx: Option<std::sync::mpsc::Sender<()>>,
    env_res_rx: Option<std::sync::mpsc::Receiver<(PrivacySensorState, Option<ActiveDownloadInfo>)>>,
    env_poll_in_flight: bool,
    last_env_poll: Instant,
    last_agent_pulse_paint: Instant,
    prev_dirty_rc: Option<RECT>,
    prev_lbutton_down: bool,

    // Fullscreen / Maximized Guard State
    hidden_by_fullscreen: bool,
    game_slim_strip_active: bool,
    dodged_by_maximized: bool,
    last_window_check: Instant,

    // Transient HUD & Track Sneak-Peek Watchers
    hud_alert: Option<NotchHudAlert>,
    hud_progress_display: f32,
    hud_progress_inited: bool,
    sneak_peek_until: Option<Instant>,
    shelf_flash_until: Option<Instant>,
    vol_drag_hold_until: Option<Instant>,
    last_vol_seq: u32,
    last_bright_seq: u32,
    expanded_at: Instant,
    rearm_hover_after_leave: bool,
    last_osd_suppress: Instant,
    prev_track_key: String,
    prev_vol: Option<u8>,
    prev_muted: Option<bool>,
    prev_bright: Option<u8>,
    prev_caps: Option<bool>,
    prev_ac_online: Option<u8>,
    prev_low_bat: bool,
    hud_baseline_inited: bool,

    snap: NotchLiveSnapshot,
    dirty: bool,
    last_clock_sec: u32,

    // Lean Native Pro Engines (Synced Lyrics, Reminders, Multi-Monitor Mirrors)
    lyrics_engine: LyricsEngine,
    lyrics_view: bool,
    media_mixer_view: bool,
    reminders: ReminderEngine,
    wave_amp: f32,
    skin_anim: PlusSkinAnimState,
    secondary_mirrors: Vec<(HWND, i32, i32)>,
    live_bubble_rect: Option<D2D_RECT_F>,
    live_bubble_target_tab: NotchTab,
    ocr_copied_at: Option<Instant>,
    activatable_ex: bool,
}

impl DynamicNotchEngine {
    pub fn new(hinst: HINSTANCE) -> Self {
        Self {
            hinst,
            hwnd: HWND::default(),
            window_shown: false,
            click_through: false,
            drag_drop_registered: false,
            drop_queue: Rc::new(RefCell::new(SharedDropQueue::default())),

            d2d: None,
            dw: None,
            wic: None,
            dc_rt: None,
            dib: None,
            dib_bound: false,
            tf_title: None,
            tf_sub: None,
            tf_sub_sm: None,
            tf_micro: None,
            tf_badge: None,
            tf_num: None,
            tf_hero: None,
            tf_lyr_active: None,
            tf_locale: String::new(),
            tf_scale_key: 0,

            cover_seq: 0,
            cover_bmp: None,
            cover_accent_rgb: (238, 168, 86),
            shelf_thumbs: HashMap::new(),
            shelf_thumb_rxs: Vec::new(),
            snip_preview_bmp: None,
            refract_bmp: None,
            refract_rx: None,
            refract_key: (String::new(), 0, 0, 0),
            last_refract_check: Instant::now() - Duration::from_secs(10),

            mon_rect: RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            dpi_u: 1.0,
            canvas_x: 0,
            canvas_y: 0,
            canvas_w: 580,
            canvas_h: 304,
            current_pill_rect: D2D_RECT_F::default(),
            hit_rects: Vec::new(),

            expand_t: 0.0,
            expand_v: 0.0,
            pre_hover_t: 0.0,
            hud_t: 0.0,
            sneak_t: 0.0,
            slim_t: 0.0,
            tab_slide_t: 0.0,
            tab_slide_v: 0.0,
            art_play_scale: 1.0,
            art_play_v: 0.0,
            btn_bounce: 0.0,
            marquee_phase: 0.0,
            aurora_phase: 0.0,
            album_spin: 0.0,
            smooth_bands: [0.0; 12],
            last_tick: Instant::now(),
            hover_enter_at: None,
            hover_leave_at: None,

            expanded_target: false,
            pinned_open: false,
            mouse_inside: false,
            active_tab: NotchTab::Media,
            hovered_hit: NotchHit::None,
            pressed_hit: NotchHit::None,
            dragging_volume: false,
            dragging_seek: false,
            dragging_app_vol: None,
            seek_preview_frac: None,
            pending_shelf_drag: None,
            shelf_items: Vec::new(),
            shelf_filter: ShelfFilterTab::All,
            shelf_search: String::new(),
            shelf_search_focused: false,
            shelf_ocr_rxs: Vec::new(),
            snippets: load_quick_snippets(),
            snippet_copied_idx: None,
            last_ingested_clip: String::new(),
            clip_flash: None,

            converter: ConverterRunner::new(),
            convert_sources: Vec::new(),
            convert_page: 0,
            convert_targets: Vec::new(),
            convert_prompt_tool: None,
            convert_last_added_out: None,
            privacy: PrivacySensorState::default(),
            last_privacy_poll: Instant::now() - Duration::from_secs(10),
            bt_devices: Vec::new(),
            bt_poll_rx: None,
            last_bt_poll: Instant::now() - Duration::from_secs(24),
            bt_low_notified: std::collections::HashSet::new(),
            last_external_hwnd: 0,
            last_external_title: String::new(),
            pinned_top_hwnd: 0,
            voice_memo: VoiceMemoRecorder::new(),
            memo_copied_at: None,
            phone_drop: None,
            phone_drop_count: 0,
            snip_qr: None,
            snip_qr_rx: None,
            snip_qr_last_dl: 0,
            snip_show_phone_qr: false,
            qr_copied_at: None,
            tools_subview: ToolsSubView::Controls,
            edge_light: EdgeLightOverlay::new(),
            privacy_cloak: PrivacyCloakOverlay::new(),
            teleprompter: TeleprompterState::default(),
            recorder: NativeMp4Recorder::new(),
            rec_region_rx: None,
            rec_copied_at: None,
            capture_excluded_applied: false,
            cal_subview: CalSubView::Overview,
            notice_mirror: NotificationMirrorEngine::new(),
            agent_server: None,
            agent_events: Vec::new(),
            agent_session: None,
            pending_agent_gate: None,
            agent_gate_mode: AgentGateMode::FollowApp,
            agent_hook_copied_at: None,
            agent_integ: AgentIntegrationSnapshot::default(),
            night_light_guard: NightLightGuardState::default(),
            render_watcher: RenderExportWatcher::new(),
            last_completed_render: None,
            last_hud_notice_id: 0,
            last_hud_agent_hint: String::new(),
            slim_by_app_rule: false,
            eyedropper_active: false,
            eyedropper_rgb: (245, 166, 66),
            eyedropper_arm_at: None,
            picked_swatches: Vec::new(),
            calc_input: String::new(),
            calc_focused: false,
            calc_copied_at: None,
            cal_month_offset: 0,
            keep_awake: false,
            active_download: None,
            env_req_tx: None,
            env_res_rx: None,
            env_poll_in_flight: false,
            last_env_poll: Instant::now() - Duration::from_secs(10),
            last_agent_pulse_paint: Instant::now(),
            prev_dirty_rc: None,
            prev_lbutton_down: false,

            hidden_by_fullscreen: false,
            game_slim_strip_active: false,
            dodged_by_maximized: false,
            last_window_check: Instant::now() - Duration::from_secs(5),

            hud_alert: None,
            hud_progress_display: 0.0,
            hud_progress_inited: false,
            sneak_peek_until: None,
            shelf_flash_until: None,
            vol_drag_hold_until: None,
            last_vol_seq: 0,
            last_bright_seq: 0,
            expanded_at: Instant::now() - Duration::from_secs(10),
            rearm_hover_after_leave: false,
            last_osd_suppress: Instant::now() - Duration::from_secs(10),
            prev_track_key: String::new(),
            prev_vol: None,
            prev_muted: None,
            prev_bright: None,
            prev_caps: None,
            prev_ac_online: None,
            prev_low_bat: false,
            hud_baseline_inited: false,

            snap: NotchLiveSnapshot::default(),
            dirty: true,
            last_clock_sec: 99,

            lyrics_engine: LyricsEngine::new(),
            lyrics_view: false,
            media_mixer_view: false,
            reminders: ReminderEngine::new(),
            wave_amp: 0.0,
            skin_anim: PlusSkinAnimState::default(),
            secondary_mirrors: Vec::new(),
            live_bubble_rect: None,
            live_bubble_target_tab: NotchTab::Tools,
            ocr_copied_at: None,
            activatable_ex: false,
        }
    }

    pub fn start_eyedropper_shortcut(&mut self) {
        self.eyedropper_active = true;
        self.eyedropper_arm_at = Some(Instant::now());
        self.expanded_target = false;
        self.set_calc_focused(false);
        self.dirty = true;
    }

    pub fn toggle_privacy_cloak(&mut self) -> bool {
        let on = self.privacy_cloak.toggle();
        if on {
            self.expanded_target = false;
            self.pinned_open = false;
        }
        self.dirty = true;
        on
    }

    pub fn toggle_edge_light(&mut self, cfg: &AppConfig) -> bool {
        let next = !self.edge_light.is_active();
        let mon_rc = if self.mon_rect.right > self.mon_rect.left {
            self.mon_rect
        } else {
            self.resolve_target_monitor(cfg).0
        };
        self.edge_light.sync(next, mon_rc, cfg.notch_edge_light_width, cfg.notch_edge_light_warmth);
        self.dirty = true;
        next
    }

    pub fn is_edge_light_active(&self) -> bool {
        self.edge_light.is_active()
    }

    #[allow(dead_code)]
    pub fn is_privacy_cloak_active(&self) -> bool {
        self.privacy_cloak.is_active()
    }

    pub fn is_recording(&self) -> bool {
        self.recorder.is_recording() || self.recorder.is_finalizing()
    }

    pub fn open_teleprompter(&mut self) {
        self.active_tab = NotchTab::Tools;
        self.tools_subview = ToolsSubView::Teleprompter;
        self.expanded_target = true;
        self.pinned_open = true;
        self.expanded_at = Instant::now();
        self.dirty = true;
    }

    pub fn start_recording_full(&mut self, cfg: &AppConfig) {
        if self.recorder.is_recording() || self.recorder.is_finalizing() {
            return;
        }
        let mon_rc = if self.mon_rect.right > self.mon_rect.left {
            self.mon_rect
        } else {
            self.resolve_target_monitor(cfg).0
        };
        if self.recorder.start(mon_rc).is_ok() {
            self.expanded_target = false;
            self.pinned_open = false;
            self.hover_leave_at = None;
            self.dirty = true;
        }
    }

    fn hide_temporarily_for_screen_capture(&mut self) {
        self.expanded_target = false;
        self.pinned_open = false;
        self.expand_t = 0.0;
        self.expand_v = 0.0;
        self.pre_hover_t = 0.0;
        self.hover_enter_at = None;
        self.hover_leave_at = None;
        self.mouse_inside = false;
        self.hovered_hit = NotchHit::None;
        self.pressed_hit = NotchHit::None;
        self.rearm_hover_after_leave = true;
        self.set_calc_focused(false);
        self.set_shelf_search_focused(false);
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                for &(mhw, _, _) in &self.secondary_mirrors {
                    if !mhw.0.is_null() {
                        let _ = ShowWindow(mhw, SW_HIDE);
                    }
                }
            }
        }
        self.window_shown = false;
        self.dirty = true;
    }

    pub fn start_recording_area(&mut self) {
        if self.recorder.is_recording() || self.recorder.is_finalizing() || self.rec_region_rx.is_some() {
            return;
        }
        self.hide_temporarily_for_screen_capture();
        self.rec_region_rx = Some(spawn_screen_region_picker());
    }

    pub fn stop_recording(&mut self) {
        self.recorder.stop();
        self.dirty = true;
    }

    pub fn is_agent_server_listening(&self) -> bool {
        self.agent_server.is_some()
    }

    pub fn trigger_test_agent_event(&mut self) {
        let gate = PendingAgentGate::synthetic(
            "Antigravity",
            "TaskbarHider",
            "run_command",
            "cargo test --offline --bin AutumnDeck",
            "Antigravity",
        );
        if self.expanded_target || self.pinned_open {
            self.expanded_target = false;
            self.pinned_open = false;
            self.hover_leave_at = None;
            self.hover_enter_at = None;
        }
        self.receive_agent_gate(gate);
    }

    fn receive_agent_gate(&mut self, gate: PendingAgentGate) {
        if let Some(mut old) = self.pending_agent_gate.take() {
            old.resolve(AgentGateDecision::Allow);
        }
        let header = if gate.project.is_empty() {
            gate.agent.clone()
        } else {
            format!("{} · {}", gate.agent, gate.project)
        };
        let cmd = gate.command.clone();
        let expires = gate.expires_at;
        self.last_hud_agent_hint = if gate.window_hint.trim().is_empty() {
            gate.agent.clone()
        } else {
            gate.window_hint.clone()
        };
        self.upsert_agent_session(
            gate.agent.clone(),
            gate.project.clone(),
            gate.command.clone(),
            gate.window_hint.clone(),
            false,
        );
        self.pending_agent_gate = Some(gate);
        if !(self.expanded_target && self.active_tab == NotchTab::Calendar && self.cal_subview == CalSubView::Agents) {
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::AgentGate,
                label: header,
                value_text: cmd,
                progress: Some(1.0),
                accent_rgb: AgentStatusKind::Approval.accent_rgb(),
                expires_at: expires,
            });
        }
        self.dirty = true;
    }

    fn resolve_pending_agent_gate(&mut self, decision: AgentGateDecision) {
        let Some(mut gate) = self.pending_agent_gate.take() else {
            return;
        };
        gate.resolve(decision);
        if self.hud_alert.as_ref().map(|a| a.kind) == Some(NotchHudKind::AgentGate) {
            self.hud_alert = None;
            self.hud_progress_inited = false;
        }
        let status = if decision == AgentGateDecision::Allow {
            AgentStatusKind::Running
        } else {
            AgentStatusKind::Error
        };
        let verb = if decision == AgentGateDecision::Allow {
            "Allowed"
        } else {
            "Denied"
        };
        let msg = if gate.project.is_empty() {
            format!("{}: {}", verb, gate.command)
        } else {
            format!("{} · {}: {}", gate.project, verb, gate.command)
        };
        self.agent_events.insert(
            0,
            AgentFeedEvent {
                agent: gate.agent.clone(),
                status,
                message: msg.chars().take(80).collect(),
                window_hint: gate.window_hint.clone(),
                time_label: format_local_clock(self.snap.use_24h),
                received_at: Instant::now(),
            },
        );
        if self.agent_events.len() > 12 {
            self.agent_events.truncate(12);
        }
        if decision == AgentGateDecision::Deny {
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::AgentEvent,
                label: format!("{} · {}", gate.agent, tr("Command Denied")),
                value_text: String::new(),
                progress: None,
                accent_rgb: AgentStatusKind::Error.accent_rgb(),
                expires_at: Instant::now() + Duration::from_secs(3),
            });
        }
        self.dirty = true;
    }

    fn upsert_agent_session(
        &mut self,
        agent: String,
        project: String,
        activity: String,
        window_hint: String,
        reset_timer: bool,
    ) {
        let now = Instant::now();
        if !reset_timer {
            if let Some(ref mut sess) = self.agent_session {
                if sess.agent == agent {
                    if !project.is_empty() {
                        sess.project = project;
                    }
                    if !activity.is_empty() {
                        sess.activity = activity;
                    }
                    if !window_hint.is_empty() {
                        sess.window_hint = window_hint;
                    }
                    sess.last_update = now;
                    self.dirty = true;
                    return;
                }
            }
        }
        self.agent_session = Some(AgentLiveSession {
            agent,
            project,
            activity,
            window_hint,
            started_at: now,
            last_update: now,
        });
        self.dirty = true;
    }

    fn handle_agent_hook_message(&mut self, msg: AgentHookMessage) {
        match msg {
            AgentHookMessage::Event(ev) => {
                if ev.status == AgentStatusKind::Running {
                    self.upsert_agent_session(
                        ev.agent.clone(),
                        String::new(),
                        ev.message.clone(),
                        ev.window_hint.clone(),
                        false,
                    );
                } else if matches!(ev.status, AgentStatusKind::Done | AgentStatusKind::Error) {
                    self.agent_session = None;
                }
                self.push_agent_event(ev);
            }
            AgentHookMessage::SessionStart {
                agent,
                project,
                activity,
                window_hint,
            } => {
                self.upsert_agent_session(agent, project, activity, window_hint, true);
            }
            AgentHookMessage::SessionUpdate {
                agent,
                project,
                activity,
                window_hint,
            } => {
                self.upsert_agent_session(agent, project, activity, window_hint, false);
            }
            AgentHookMessage::SessionEnd {
                agent,
                project,
                summary,
                window_hint,
            } => {
                let elapsed_str = self
                    .agent_session
                    .take()
                    .filter(|s| s.agent == agent)
                    .map(|s| {
                        let secs = s.started_at.elapsed().as_secs();
                        if secs >= 60 {
                            format!("{}m {:02}s", secs / 60, secs % 60)
                        } else {
                            format!("{}s", secs.max(1))
                        }
                    });
                let msg = match (project.is_empty(), elapsed_str) {
                    (false, Some(el)) => format!("{} · Finished in {}", project, el),
                    (true, Some(el)) => format!("Finished in {} — ready for review", el),
                    (false, None) => format!("{} · {}", project, summary),
                    (true, None) => summary,
                };
                self.push_agent_event(AgentFeedEvent {
                    agent,
                    status: AgentStatusKind::Done,
                    message: msg.chars().take(80).collect(),
                    window_hint,
                    time_label: format_local_clock(self.snap.use_24h),
                    received_at: Instant::now(),
                });
            }
            AgentHookMessage::GateRequest(gate) => {
                self.receive_agent_gate(gate);
            }
        }
    }

    fn push_agent_event(&mut self, ev: AgentFeedEvent) {
        let is_approval = ev.status == AgentStatusKind::Approval;
        let is_done = ev.status == AgentStatusKind::Done;
        let acc = ev.status.accent_rgb();
        let label = format!("{} · {}", ev.agent, ev.message);
        self.last_hud_agent_hint = if ev.window_hint.trim().is_empty() {
            ev.agent.clone()
        } else {
            ev.window_hint.clone()
        };
        self.agent_events.insert(0, ev);
        if self.agent_events.len() > 12 {
            self.agent_events.truncate(12);
        }
        // Never clobber an active interactive Allow/Deny gate with a passive status toast!
        if self.pending_agent_gate.is_none() {
            let vtag = if is_approval {
                "APPROVAL".to_string()
            } else if is_done {
                "DONE".to_string()
            } else {
                String::new()
            };
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::AgentEvent,
                label,
                value_text: vtag,
                progress: None,
                accent_rgb: acc,
                expires_at: Instant::now() + Duration::from_secs(if is_approval || is_done { 8 } else { 4 }),
            });
        }
        self.dirty = true;
    }

    #[allow(dead_code)]
    pub fn trigger_test_notice(&mut self) {
        let n = self.notice_mirror.push_synthetic(
            "Discord",
            "Alex Chen",
            "Ready to review the new UI shaders?",
        );
        if self.expanded_target || self.pinned_open {
            self.expanded_target = false;
            self.pinned_open = false;
            self.hover_leave_at = None;
            self.hover_enter_at = None;
        }
        self.last_hud_notice_id = n.id;
        self.trigger_hud(NotchHudAlert {
            kind: NotchHudKind::Notification,
            label: n.title,
            value_text: n.body,
            progress: None,
            accent_rgb: (116, 134, 248),
            expires_at: Instant::now() + Duration::from_secs(7),
        });
        self.dirty = true;
    }

    fn set_calc_focused(&mut self, focus: bool) {
        self.calc_focused = focus;
        if focus {
            self.shelf_search_focused = false;
        }
        self.set_activatable(self.calc_focused || self.shelf_search_focused);
    }

    fn set_shelf_search_focused(&mut self, focus: bool) {
        self.shelf_search_focused = focus;
        if focus {
            self.calc_focused = false;
        }
        self.set_activatable(self.calc_focused || self.shelf_search_focused);
    }

    /// Toggles `WS_EX_NOACTIVATE` ONLY when the user clicks the inline Quick Calc / Reminder box,
    /// so typing works on the very first click while normal notch clicks NEVER steal focus from apps or games!
    fn set_activatable(&mut self, allow: bool) {
        if self.activatable_ex == allow || self.hwnd.0.is_null() {
            return;
        }
        self.activatable_ex = allow;
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let next = if allow {
                ex & !WS_EX_NOACTIVATE.0
            } else {
                ex | WS_EX_NOACTIVATE.0
            };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next as isize);
        }
    }

    fn destroy_secondary_mirrors(&mut self) {
        unsafe {
            for (hw, _, _) in self.secondary_mirrors.drain(..) {
                if !hw.0.is_null() {
                    let _ = DestroyWindow(hw);
                }
            }
        }
    }

    fn sync_secondary_mirrors(&mut self, cfg: &AppConfig) {
        if !cfg.notch_enabled || !cfg.notch_all_monitors {
            self.destroy_secondary_mirrors();
            return;
        }
        let all_mons = enumerate_monitor_full_rects();
        let wanted: Vec<(i32, i32)> = all_mons
            .into_iter()
            .filter(|(rc, _)| *rc != self.mon_rect)
            .map(|(rc, _)| {
                let cx = rc.left + ((rc.right - rc.left) - self.canvas_w) / 2;
                (cx, rc.top)
            })
            .collect();
        if self.secondary_mirrors.len() == wanted.len()
            && self
                .secondary_mirrors
                .iter()
                .zip(wanted.iter())
                .all(|((_, ax, ay), (bx, by))| ax == bx && ay == by)
        {
            return;
        }
        self.destroy_secondary_mirrors();
        unsafe {
            for (cx, cy) in wanted {
                if let Ok(hw) = CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TOPMOST
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE
                        | WS_EX_TRANSPARENT,
                    NOTCH_WND_CLASS,
                    w!("AutumnDeck Notch Mirror"),
                    WS_POPUP,
                    cx,
                    cy,
                    self.canvas_w,
                    self.canvas_h,
                    None,
                    None,
                    Some(self.hinst),
                    None,
                ) {
                    let _ = SetWindowPos(
                        hw,
                        Some(HWND_TOPMOST),
                        cx,
                        cy,
                        self.canvas_w,
                        self.canvas_h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    self.secondary_mirrors.push((hw, cx, cy));
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn owns_hwnd(&self, hwnd: HWND) -> bool {
        !self.hwnd.0.is_null() && self.hwnd == hwnd
    }

    #[allow(dead_code)]
    pub fn is_active(&self) -> bool {
        self.window_shown && !self.hwnd.0.is_null()
    }

    /// Returns `true` ONLY while an actively visible, foreground-interactive mode on the
    /// CURRENT tab requires keeping the expanded Notch open (so opening Phone QR or Snip QR
    /// on Shelf never locks the Notch open after switching to Media, Tools, or Cal!).
    fn is_blocking_auto_collapse(&self) -> bool {
        let dragging_over = self
            .drop_queue
            .try_borrow()
            .map(|q| q.dragging_over)
            .unwrap_or(false);
        let actively_dragging =
            self.dragging_volume || self.dragging_seek || self.dragging_app_vol.is_some();
        let qr_visible = self.active_tab == NotchTab::Shelf
            && (self.phone_drop.is_some() || self.snip_qr.is_some());
        let calc_visible = self.active_tab == NotchTab::Tools
            && self.tools_subview == ToolsSubView::Controls
            && self.calc_focused;
        let search_visible = self.active_tab == NotchTab::Shelf && self.shelf_search_focused;
        let teleprompter_visible = self.active_tab == NotchTab::Tools
            && self.tools_subview == ToolsSubView::Teleprompter
            && self.teleprompter.playing;
        let convert_busy = self.active_tab == NotchTab::Convert
            && (self.converter.is_picker_open() || self.converter.is_busy());
        self.pinned_open
            || dragging_over
            || actively_dragging
            || qr_visible
            || calc_visible
            || search_visible
            || teleprompter_visible
            || convert_busy
    }

    fn set_convert_source(&mut self, path: std::path::PathBuf) {
        self.set_convert_sources(vec![path]);
    }

    fn set_convert_sources(&mut self, paths: Vec<std::path::PathBuf>) {
        if paths.is_empty() {
            self.convert_sources.clear();
            self.convert_targets.clear();
            self.convert_page = 0;
        } else if paths.len() == 1 {
            self.convert_targets = available_targets_for(&paths[0], &self.converter.caps);
            self.convert_sources = paths;
            self.convert_page = 0;
        } else {
            self.convert_targets = available_targets_for_batch(&paths, &self.converter.caps);
            self.convert_sources = paths;
            self.convert_page = 0;
        }
        self.convert_prompt_tool = None;
        self.convert_last_added_out = None;
        self.converter.reset_state();
        self.dirty = true;
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded_target || self.expand_t > 0.05 || self.eyedropper_active
    }

    /// True while the live Notch is actively hovering, spring-expanding/collapsing, switching tabs,
    /// animating a HUD alert/sneak-peek, or dragging a slider. Used by `main.rs` to yield background
    /// Settings Studio CPU software preview repaints so Win32 `WM_PAINT` never starves `TIMER_NOTCH_TICK`.
    pub fn is_actively_animating(&self) -> bool {
        self.mouse_inside
            || (self.expand_t > 0.005 && self.expand_t < 0.995)
            || (self.tab_slide_t - self.active_tab.idx() as f32).abs() > 0.01
            || (self.pre_hover_t > 0.01 && self.pre_hover_t < 0.99)
            || (self.hud_t > 0.01 && self.hud_t < 0.99)
            || (self.sneak_t > 0.01 && self.sneak_t < 0.99)
            || (self.slim_t > 0.01 && self.slim_t < 0.99)
            || self.dragging_seek
            || self.dragging_volume
            || self.dragging_app_vol.is_some()
    }

    /// Returns `true` if the Notch is supposed to be ticking at 60 FPS but hasn't ticked for >350ms,
    /// allowing `main.rs`'s 1s watchdog to automatically re-arm `TIMER_NOTCH_TICK` so it never freezes.
    pub fn is_tick_stale(&self, cfg: &AppConfig) -> bool {
        cfg.notch_enabled
            && !self.hidden_by_fullscreen
            && self.last_tick.elapsed() >= Duration::from_millis(350)
    }

    #[allow(dead_code)]
    pub fn shelf_count(&self) -> usize {
        self.shelf_items.len()
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn ensure_topmost(&self) {
        if self.window_shown && !self.hwnd.0.is_null() && !self.hidden_by_fullscreen {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                for &(mhw, _, _) in &self.secondary_mirrors {
                    if !mhw.0.is_null() {
                        let _ = SetWindowPos(
                            mhw,
                            Some(HWND_TOPMOST),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                }
            }
        }
    }

    pub fn cleanup(&mut self) {
        // Hide and destroy visible Notch windows FIRST (<0.1ms) so exiting AutumnDeck vanishes the Notch instantaneously!
        self.window_shown = false;
        self.expanded_target = false;
        self.pinned_open = false;
        self.destroy_secondary_mirrors();
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            if self.capture_excluded_applied && !self.hwnd.0.is_null() {
                self.capture_excluded_applied = false;
                let _ = SetWindowDisplayAffinity(self.hwnd, WDA_NONE);
            }
            if self.drag_drop_registered && !self.hwnd.0.is_null() {
                let _ = RevokeDragDrop(self.hwnd);
                self.drag_drop_registered = false;
            }
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
                self.hwnd = HWND::default();
            }
        }
        if self.keep_awake {
            self.keep_awake = false;
            set_keep_awake(false);
        }
        self.edge_light.sync(false, self.mon_rect, 6, 0);
        self.privacy_cloak.set_active(false);
        self.recorder.stop();
        self.voice_memo.stop();
        self.rec_region_rx = None;
        if let Some(mut g) = self.pending_agent_gate.take() {
            g.resolve(AgentGateDecision::Allow);
        }
        self.agent_session = None;
        if let Some(mut srv) = self.agent_server.take() {
            srv.stop();
        }
        self.notice_mirror.stop();
        self.env_req_tx = None;
        self.env_res_rx = None;
        self.env_poll_in_flight = false;
        if let Some(mut srv) = self.phone_drop.take() {
            srv.stop();
        }
        if let Some(mut srv) = self.snip_qr.take() {
            srv.stop();
        }
        self.snip_qr_rx = None;
        self.dib = None;
        self.dib_bound = false;
        self.prev_dirty_rc = None;
        self.cover_bmp = None;
        self.shelf_thumbs.clear();
        if let Some(ref rt) = self.dc_rt {
            crate::notch_plus_skins::evict_plus_skin_rt(rt);
        }
        self.dc_rt = None;
    }

    pub fn disable(&mut self) {
        // Hide visible Notch window & mirrors IMMEDIATELY before tearing down background servers/recorders!
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        self.window_shown = false;
        self.destroy_secondary_mirrors();
        if self.keep_awake {
            self.keep_awake = false;
            set_keep_awake(false);
        }
        self.edge_light.sync(false, self.mon_rect, 6, 0);
        self.privacy_cloak.set_active(false);
        self.recorder.stop();
        self.voice_memo.stop();
        self.rec_region_rx = None;
        if let Some(mut g) = self.pending_agent_gate.take() {
            g.resolve(AgentGateDecision::Allow);
        }
        self.agent_session = None;
        if let Some(mut srv) = self.agent_server.take() {
            srv.stop();
        }
        self.notice_mirror.stop();
        self.env_req_tx = None;
        self.env_res_rx = None;
        self.env_poll_in_flight = false;
        if self.capture_excluded_applied && !self.hwnd.0.is_null() {
            self.capture_excluded_applied = false;
            unsafe { let _ = SetWindowDisplayAffinity(self.hwnd, WDA_NONE); }
        }
        if let Some(mut srv) = self.phone_drop.take() {
            srv.stop();
        }
        if let Some(mut srv) = self.snip_qr.take() {
            srv.stop();
        }
        self.snip_qr_rx = None;
        self.expanded_target = false;
        self.pinned_open = false;
        self.eyedropper_active = false;
        self.set_calc_focused(false);
        self.set_shelf_search_focused(false);
        self.mouse_inside = false;
        self.hover_enter_at = None;
        self.hover_leave_at = None;
        self.hud_alert = None;
        self.sneak_peek_until = None;
    }

    fn ensure_graphics(&mut self) -> bool {
        unsafe {
            if self.d2d.is_none() {
                self.d2d = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok();
            }
            if self.dw.is_none() {
                self.dw = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok();
            }
            if self.wic.is_none() {
                self.wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
            }
            if self.dc_rt.is_none() {
                if let Some(ref d2d) = self.d2d {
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
                    self.dc_rt = d2d.CreateDCRenderTarget(&props).ok();
                }
            }
        }
        self.d2d.is_some() && self.dw.is_some() && self.dc_rt.is_some()
    }

    fn ensure_text_formats(&mut self, scale: f32) {
        let locale_w = active_dwrite_locale();
        let locale_s = unsafe { locale_w.to_string().unwrap_or_default() };
        let scale_key = (scale * 100.0).round() as i32;
        if self.tf_title.is_some() && self.tf_locale == locale_s && self.tf_scale_key == scale_key {
            return;
        }
        let Some(ref dw) = self.dw else { return };
        let make = |weight, size: f32, align| -> Option<IDWriteTextFormat> {
            unsafe {
                let tf = dw
                    .CreateTextFormat(
                        w!("Segoe UI Variable Display"),
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        (size * scale).max(7.0),
                        locale_w,
                    )
                    .or_else(|_| {
                        dw.CreateTextFormat(
                            w!("Segoe UI"),
                            None,
                            weight,
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            (size * scale).max(7.0),
                            locale_w,
                        )
                    })
                    .ok()?;
                let _ = tf.SetTextAlignment(align);
                let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                if let Ok(ellipsis) = dw.CreateEllipsisTrimmingSign(&tf) {
                    let _ = tf.SetTrimming(&trim, Some(&ellipsis));
                }
                Some(tf)
            }
        };
        self.tf_title = make(DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.5, DWRITE_TEXT_ALIGNMENT_LEADING);
        self.tf_sub = make(DWRITE_FONT_WEIGHT_MEDIUM, 11.2, DWRITE_TEXT_ALIGNMENT_LEADING);
        self.tf_sub_sm = make(DWRITE_FONT_WEIGHT_MEDIUM, 9.6, DWRITE_TEXT_ALIGNMENT_LEADING);
        self.tf_micro = make(DWRITE_FONT_WEIGHT_SEMI_BOLD, 10.4, DWRITE_TEXT_ALIGNMENT_CENTER);
        self.tf_badge = make(DWRITE_FONT_WEIGHT_BOLD, 9.3, DWRITE_TEXT_ALIGNMENT_CENTER);
        self.tf_num = make(DWRITE_FONT_WEIGHT_BOLD, 15.0, DWRITE_TEXT_ALIGNMENT_TRAILING);
        self.tf_hero = make(DWRITE_FONT_WEIGHT_SEMI_BOLD, 19.0, DWRITE_TEXT_ALIGNMENT_CENTER);
        self.tf_lyr_active = make(DWRITE_FONT_WEIGHT_SEMI_BOLD, 14.5, DWRITE_TEXT_ALIGNMENT_CENTER);
        self.tf_locale = locale_s;
        self.tf_scale_key = scale_key;
    }

    fn ensure_window(&mut self) -> bool {
        if !self.hwnd.0.is_null() {
            return true;
        }
        unsafe {
            let Ok(hw) = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                NOTCH_WND_CLASS,
                w!("AutumnDeck Dynamic Notch"),
                WS_POPUP,
                self.canvas_x,
                self.canvas_y,
                self.canvas_w,
                self.canvas_h,
                None,
                None,
                Some(self.hinst),
                None,
            ) else {
                return false;
            };
            self.hwnd = hw;
            self.click_through = false;
            let target: IDropTarget = NotchDropTarget {
                shared: Rc::clone(&self.drop_queue),
            }
            .into();
            if RegisterDragDrop(hw, &target).is_ok() {
                self.drag_drop_registered = true;
            }
            true
        }
    }

    fn set_click_through(&mut self, enable: bool) {
        if self.click_through == enable || self.hwnd.0.is_null() {
            return;
        }
        self.click_through = enable;
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let next = if enable {
                ex | WS_EX_TRANSPARENT.0
            } else {
                ex & !WS_EX_TRANSPARENT.0
            };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next as isize);
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    fn resolve_target_monitor(&self, cfg: &AppConfig) -> (RECT, f32) {
        let mons = enumerate_connected_monitors();
        let chosen = if cfg.notch_monitor == 1 {
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
            }
            let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let mon_rect = if unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
                mi.rcMonitor
            } else {
                mons.first()
                    .map(|m| m.rect)
                    .unwrap_or(RECT { left: 0, top: 0, right: 1920, bottom: 1080 })
            };
            let mut dx = 96u32;
            let mut dy = 96u32;
            let _ = unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
            return (mon_rect, (dx as f32 / 96.0).clamp(1.0, 2.5));
        } else if cfg.notch_monitor >= 2 {
            let idx = (cfg.notch_monitor - 2) as usize;
            mons.get(idx).or_else(|| mons.first())
        } else {
            mons.iter().find(|m| m.is_primary).or_else(|| mons.first())
        };
        let mon_rect = chosen
            .map(|m| m.rect)
            .unwrap_or(RECT { left: 0, top: 0, right: 1920, bottom: 1080 });
        let center_pt = POINT {
            x: (mon_rect.left + mon_rect.right) / 2,
            y: (mon_rect.top + mon_rect.bottom) / 2,
        };
        let hmon = unsafe { MonitorFromPoint(center_pt, MONITOR_DEFAULTTONEAREST) };
        let mut dx = 96u32;
        let mut dy = 96u32;
        let _ = unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
        (mon_rect, (dx as f32 / 96.0).clamp(1.0, 2.5))
    }

    /// Zero-allocation 60fps audio band push used by `TIMER_NOTCH_TICK` so animation frames never
    /// clone snapshots or contend on WinRT/WASAPI mutexes.
    pub fn push_bands_fast(&mut self, bands: [f32; 12], audio_active: bool) {
        self.snap.bands = bands;
        self.snap.audio_active = audio_active;
    }

    pub fn push_snapshot(&mut self, snap: NotchLiveSnapshot, cfg: &AppConfig) {
        // Track-Change "Sneak Peek" trigger (Boring Notch / Atoll style!)
        let track_key = format!("{}|{}", snap.media.title, snap.media.artist);
        if cfg.notch_enabled && cfg.notch_sneak_peek && snap.media.is_playing {
            if !self.prev_track_key.is_empty()
                && self.prev_track_key != track_key
                && snap.media.title != "Autumn Sanctuary"
                && !self.is_expanded()
            {
                self.sneak_peek_until = Some(Instant::now() + Duration::from_millis(2650));
                self.marquee_phase = 0.0;
                self.dirty = true;
            }
        }
        self.prev_track_key = track_key;

        if cfg.notch_enabled && cfg.notch_live_lyrics && (snap.media.is_playing || self.lyrics_view) {
            self.lyrics_engine.request_for_track_with_duration(
                &snap.media.artist,
                &snap.media.title,
                snap.timeline.duration_secs,
                true,
            );
        }

        if cfg.notch_enabled && cfg.notch_show_hud_alerts {
            self.detect_hud_events(&snap);
        } else if !cfg.notch_enabled {
            self.hud_alert = None;
            self.hud_progress_inited = false;
        } else if self.hud_alert.as_ref().map(|a| {
            matches!(
                a.kind,
                NotchHudKind::Volume
                    | NotchHudKind::Muted
                    | NotchHudKind::Brightness
                    | NotchHudKind::CapsLock
                    | NotchHudKind::Power
            )
        }).unwrap_or(false) {
            // Only suppress hardware OSDs when `System HUD Alerts` is off; keep Live Feed toasts
            // (AI Agents, Notifications, Night Light Guard, Render Complete, Reminders) alive!
            self.hud_alert = None;
            self.hud_progress_inited = false;
        }

        // Preserve user's live slider value while dragging or during the 280ms settle hold so stale 400ms
        // background snapshots never snap the slider thumb backward!
        let hold_vol = self.dragging_volume
            || self
                .vol_drag_hold_until
                .map(|until| Instant::now() < until)
                .unwrap_or(false);
        let kept_vol = self.snap.cc.vol_pct;
        let kept_muted = self.snap.cc.vol_muted;

        let media_changed = self.snap.media.title != snap.media.title
            || self.snap.media.artist != snap.media.artist
            || self.snap.media.is_playing != snap.media.is_playing
            || self.snap.media.cover_seq != snap.media.cover_seq
            || (self.snap.timeline.duration_secs - snap.timeline.duration_secs).abs() >= 0.5
            || (self.snap.timeline.position_secs - snap.timeline.position_secs).abs() >= 1.0;
        let cc_changed = (!hold_vol && (self.snap.cc.vol_pct != snap.cc.vol_pct || self.snap.cc.vol_muted != snap.cc.vol_muted))
            || self.snap.cc.bright_pct != snap.cc.bright_pct
            || self.snap.cc.wifi_on != snap.cc.wifi_on
            || self.snap.cc.bt_on != snap.cc.bt_on
            || self.snap.cc.night_on != snap.cc.night_on
            || self.snap.cc.saver_on != snap.cc.saver_on
            || self.snap.cc.audio_outputs != snap.cc.audio_outputs
            || self.snap.cc.bt_devices != snap.cc.bt_devices;
        let state_changed = self.snap.pomo_running != snap.pomo_running
            || self.snap.pomo_rem_secs != snap.pomo_rem_secs
            || self.snap.pomo_total_secs != snap.pomo_total_secs
            || self.snap.pomo_break != snap.pomo_break
            || self.snap.app_sessions != snap.app_sessions
            || (self.snap.cpu_pct - snap.cpu_pct).abs() >= 1.0
            || (self.snap.gpu_pct - snap.gpu_pct).abs() >= 1.0
            || (self.snap.ram_pct - snap.ram_pct).abs() >= 1.0
            || (self.snap.temp_c - snap.temp_c).abs() >= 1.0
            || (self.snap.net_down_mbps - snap.net_down_mbps).abs() >= 0.1
            || self.snap.weather_valid != snap.weather_valid
            || (self.snap.weather_temp_c - snap.weather_temp_c).abs() >= 0.5
            || self.snap.clip_items != snap.clip_items
            || self.snap.clean_top_bar_on != snap.clean_top_bar_on
            || self.snap.clean_top_bar_floating != snap.clean_top_bar_floating
            || self.snap.use_24h != snap.use_24h;

        self.snap = snap;
        if hold_vol {
            self.snap.cc.vol_pct = kept_vol;
            self.snap.cc.vol_muted = kept_muted;
        }
        // Silently catalog newly copied clipboard text/URLs/#HEX/Code into Smart Clipboard history
        // WITHOUT flashing the resting pill (so At Rest stays pure!).
        if let Some(top_clip) = self.snap.clip_items.first().cloned() {
            let trimmed = top_clip.trim();
            if !trimmed.is_empty() && trimmed != self.last_ingested_clip {
                self.last_ingested_clip = trimmed.to_string();
                if !self.shelf_items.iter().any(|x| x.payload == trimmed) {
                    self.shelf_items.insert(0, ShelfItem::from_text(trimmed));
                    while self.shelf_items.len() > MAX_SHELF_ITEMS {
                        if let Some(pos) = self.shelf_items.iter().rposition(|x| !x.pinned) {
                            let old = self.shelf_items.remove(pos);
                            self.shelf_thumbs.remove(&old.payload);
                        } else {
                            break;
                        }
                    }
                    self.dirty = true;
                }
            }
        }
        if media_changed || cc_changed || state_changed {
            self.dirty = true;
        }
    }

    /// 0ms event-driven volume path fed directly from WASAPI `IAudioEndpointVolumeCallback` on every 60 FPS frame!
    /// Eliminates the old ~850ms polling lag so keyboard Volume Up/Down/Mute keys feel instant and silky smooth.
    pub fn push_live_volume_fast(&mut self, vol_pct: u8, vol_muted: bool, vol_seq: u32, cfg: &AppConfig) {
        if vol_seq == self.last_vol_seq {
            return;
        }
        let first_sync = self.last_vol_seq == 0 && !self.hud_baseline_inited;
        self.last_vol_seq = vol_seq;

        let hold_vol = self.dragging_volume
            || self
                .vol_drag_hold_until
                .map(|until| Instant::now() < until)
                .unwrap_or(false);
        if hold_vol {
            self.prev_vol = Some(vol_pct);
            self.prev_muted = Some(vol_muted);
            return;
        }

        let prev_v = self.prev_vol.unwrap_or(self.snap.cc.vol_pct);
        let prev_m = self.prev_muted.unwrap_or(self.snap.cc.vol_muted);
        let changed = vol_pct != prev_v || vol_muted != prev_m;
        self.snap.cc.vol_pct = vol_pct;
        self.snap.cc.vol_muted = vol_muted;
        self.prev_vol = Some(vol_pct);
        self.prev_muted = Some(vol_muted);

        if first_sync || !changed {
            return;
        }
        self.dirty = true;

        if cfg.notch_enabled && cfg.notch_show_hud_alerts {
            let now = Instant::now();
            let ttl = Duration::from_millis(1650);
            let target_prog = if vol_muted { 0.0 } else { vol_pct as f32 / 100.0 };
            if !self.hud_progress_inited {
                self.hud_progress_display = prev_v as f32 / 100.0;
                self.hud_progress_inited = true;
            }
            self.trigger_hud(NotchHudAlert {
                kind: if vol_muted { NotchHudKind::Muted } else { NotchHudKind::Volume },
                label: if vol_muted {
                    tr("Audio Muted").into_owned()
                } else {
                    tr("Volume").into_owned()
                },
                value_text: if vol_muted {
                    "MUTE".to_string()
                } else {
                    format!("{}%", vol_pct)
                },
                progress: Some(target_prog),
                accent_rgb: if vol_muted { (242, 92, 92) } else { (118, 206, 255) },
                expires_at: now + ttl,
            });
            if cfg.notch_hide_win_osd {
                suppress_native_win_osd_if_visible();
                self.last_osd_suppress = now;
            }
        }
    }

    /// Ultra-fast hardware brightness path fed directly from the persistent `\\.\LCD` IOCTL watcher
    /// on every 60 FPS tick — eliminates the old multi-second polling delay so Fn+Brightness keys feel instant!
    pub fn push_live_brightness_fast(&mut self, bright_pct: u8, bright_seq: u32, cfg: &AppConfig) {
        if bright_seq == self.last_bright_seq {
            return;
        }
        let first_sync = self.last_bright_seq == 0 && !self.hud_baseline_inited;
        self.last_bright_seq = bright_seq;

        let prev_b = self.prev_bright.unwrap_or(self.snap.cc.bright_pct);
        let changed = bright_pct != prev_b;
        self.snap.cc.bright_pct = bright_pct;
        self.prev_bright = Some(bright_pct);

        if first_sync || !changed {
            return;
        }
        self.dirty = true;

        if cfg.notch_enabled && cfg.notch_show_hud_alerts {
            let now = Instant::now();
            let ttl = Duration::from_millis(1650);
            let target_prog = bright_pct as f32 / 100.0;
            if !self.hud_progress_inited {
                self.hud_progress_display = prev_b as f32 / 100.0;
                self.hud_progress_inited = true;
            }
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::Brightness,
                label: tr("Brightness").into_owned(),
                value_text: format!("{}%", bright_pct),
                progress: Some(target_prog),
                accent_rgb: (248, 198, 92),
                expires_at: now + ttl,
            });
            if cfg.notch_hide_win_osd {
                suppress_native_win_osd_if_visible();
                self.last_osd_suppress = now;
            }
        }
    }

    fn detect_hud_events(&mut self, snap: &NotchLiveSnapshot) {
        let caps_on = unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 };
        let mut pwr = SYSTEM_POWER_STATUS::default();
        let (ac_online, bat_pct) = if unsafe { GetSystemPowerStatus(&mut pwr).is_ok() } {
            (pwr.ACLineStatus, pwr.BatteryLifePercent)
        } else {
            (255u8, 255u8)
        };

        if !self.hud_baseline_inited {
            self.prev_vol = Some(snap.cc.vol_pct);
            self.prev_muted = Some(snap.cc.vol_muted);
            self.prev_bright = Some(snap.cc.bright_pct);
            self.prev_caps = Some(caps_on);
            self.prev_ac_online = Some(ac_online);
            self.prev_low_bat = ac_online == 0 && bat_pct <= 15;
            self.hud_baseline_inited = true;
            return;
        }

        let now = Instant::now();
        let ttl = Duration::from_millis(1850);

        if self.prev_muted != Some(snap.cc.vol_muted) {
            self.prev_muted = Some(snap.cc.vol_muted);
            self.prev_vol = Some(snap.cc.vol_pct);
            self.trigger_hud(NotchHudAlert {
                kind: if snap.cc.vol_muted {
                    NotchHudKind::Muted
                } else {
                    NotchHudKind::Volume
                },
                label: if snap.cc.vol_muted {
                    tr("Audio Muted").into_owned()
                } else {
                    tr("Volume").into_owned()
                },
                value_text: if snap.cc.vol_muted {
                    "MUTE".to_string()
                } else {
                    format!("{}%", snap.cc.vol_pct)
                },
                progress: Some(if snap.cc.vol_muted {
                    0.0
                } else {
                    snap.cc.vol_pct as f32 / 100.0
                }),
                accent_rgb: if snap.cc.vol_muted {
                    (242, 92, 92)
                } else {
                    (118, 206, 255)
                },
                expires_at: now + ttl,
            });
            return;
        }

        if self.prev_vol != Some(snap.cc.vol_pct) {
            self.prev_vol = Some(snap.cc.vol_pct);
            if !self.dragging_volume {
                self.trigger_hud(NotchHudAlert {
                    kind: NotchHudKind::Volume,
                    label: tr("Volume").into_owned(),
                    value_text: format!("{}%", snap.cc.vol_pct),
                    progress: Some(snap.cc.vol_pct as f32 / 100.0),
                    accent_rgb: (118, 206, 255),
                    expires_at: now + ttl,
                });
                return;
            }
        }

        if self.prev_bright != Some(snap.cc.bright_pct) {
            self.prev_bright = Some(snap.cc.bright_pct);
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::Brightness,
                label: tr("Brightness").into_owned(),
                value_text: format!("{}%", snap.cc.bright_pct),
                progress: Some(snap.cc.bright_pct as f32 / 100.0),
                accent_rgb: (248, 198, 92),
                expires_at: now + ttl,
            });
            return;
        }

        if self.prev_caps != Some(caps_on) {
            self.prev_caps = Some(caps_on);
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::CapsLock,
                label: "Caps Lock".to_string(),
                value_text: if caps_on { "ON" } else { "OFF" }.to_string(),
                progress: None,
                accent_rgb: if caps_on { (255, 168, 76) } else { (156, 166, 184) },
                expires_at: now + Duration::from_millis(1400),
            });
            return;
        }

        if ac_online != 255 && self.prev_ac_online != Some(ac_online) {
            self.prev_ac_online = Some(ac_online);
            let plugged = ac_online == 1;
            let pct_txt = if bat_pct <= 100 {
                format!("{}%", bat_pct)
            } else if plugged {
                "AC".to_string()
            } else {
                "BAT".to_string()
            };
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::Power,
                label: if plugged {
                    tr("Charging").into_owned()
                } else {
                    tr("On Battery").into_owned()
                },
                value_text: pct_txt,
                progress: if bat_pct <= 100 {
                    Some(bat_pct as f32 / 100.0)
                } else {
                    None
                },
                accent_rgb: if plugged { (98, 224, 146) } else { (244, 186, 86) },
                expires_at: now + Duration::from_millis(2000),
            });
            return;
        }

        let low_now = ac_online == 0 && bat_pct <= 15;
        if low_now && !self.prev_low_bat {
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::Power,
                label: tr("Low Battery").into_owned(),
                value_text: format!("{}%", bat_pct),
                progress: Some(bat_pct as f32 / 100.0),
                accent_rgb: (248, 86, 86),
                expires_at: now + Duration::from_millis(2600),
            });
        }
        self.prev_low_bat = low_now;
    }

    #[inline]
    const fn is_interactive_hud_kind(kind: NotchHudKind) -> bool {
        matches!(
            kind,
            NotchHudKind::AgentGate
                | NotchHudKind::AgentEvent
                | NotchHudKind::Notification
                | NotchHudKind::Reminder
                | NotchHudKind::NightLightGuard
                | NotchHudKind::RenderComplete
        )
    }

    /// True while a compact interactive popup/alert with action buttons (`Open`, `Allow`, `Deny`,
    /// `Focus`, `Dismiss`, `Turn Off`, `Snooze`, `Done`) is displayed so hovering the cursor onto
    /// the popup to click its button does NOT slam the full expanded Notch open over it.
    #[inline]
    fn blocks_hover_auto_expand(&self) -> bool {
        self.pending_agent_gate.is_some()
            || self
                .hud_alert
                .as_ref()
                .map(|a| Self::is_interactive_hud_kind(a.kind))
                .unwrap_or(false)
            || matches!(
                self.hovered_hit,
                NotchHit::HudActionPrimary
                    | NotchHit::HudActionSecondary
                    | NotchHit::AgentGateAllow
                    | NotchHit::AgentGateDeny
                    | NotchHit::AgentGateFocus
                    | NotchHit::CreatorRecStop
            )
    }

    pub fn trigger_hud(&mut self, alert: NotchHudAlert) {
        if Self::is_interactive_hud_kind(alert.kind) {
            self.hover_enter_at = None;
        }
        if let Some(p) = alert.progress {
            let switching_unrelated = self
                .hud_alert
                .as_ref()
                .map(|prev| {
                    let is_vol_pair = matches!(prev.kind, NotchHudKind::Volume | NotchHudKind::Muted)
                        && matches!(alert.kind, NotchHudKind::Volume | NotchHudKind::Muted);
                    prev.kind != alert.kind && !is_vol_pair
                })
                .unwrap_or(false);
            if !self.hud_progress_inited || switching_unrelated {
                self.hud_progress_display = p.clamp(0.0, 1.0);
                self.hud_progress_inited = true;
            }
        }
        self.hud_alert = Some(alert);
        self.ensure_topmost();
        self.dirty = true;
    }

    pub fn add_shelf_item(&mut self, item: ShelfItem) {
        if item.payload.trim().is_empty() {
            return;
        }
        // Decode file/image thumbnails asynchronously off the UI thread (zero OneDrive/Shell freezes!)
        if item.is_file && !self.shelf_thumbs.contains_key(&item.payload) {
            let already_pending = self.shelf_thumb_rxs.iter().any(|(p, _)| p == &item.payload);
            if !already_pending {
                let rx = spawn_shelf_thumbnail_bgra(item.payload.clone());
                self.shelf_thumb_rxs.push((item.payload.clone(), rx));
            }
        }
        // Index dropped/pasted screenshots & images with Windows.Media.Ocr asynchronously so Shelf Search finds text inside images!
        if item.is_file && item.ocr_text.is_none() {
            let ext_lo = Path::new(&item.payload)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(ext_lo.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "tif" | "tiff") {
                let already_ocr = self.shelf_ocr_rxs.iter().any(|(p, _)| p == &item.payload);
                if !already_ocr && Path::new(&item.payload).is_file() {
                    let rx = spawn_image_file_ocr(item.payload.clone());
                    self.shelf_ocr_rxs.push((item.payload.clone(), rx));
                }
            }
        }
        if let Some(pos) = self.shelf_items.iter().position(|x| x.payload == item.payload) {
            let existing = self.shelf_items.remove(pos);
            self.shelf_items.insert(0, existing);
        } else {
            self.shelf_items.insert(0, item);
            if self.shelf_items.len() > MAX_SHELF_ITEMS {
                for old in self.shelf_items.drain(MAX_SHELF_ITEMS..) {
                    self.shelf_thumbs.remove(&old.payload);
                }
            }
        }
        self.shelf_flash_until = Some(Instant::now() + Duration::from_secs(3));
        self.sync_phone_drop_shared_files();
        self.dirty = true;
    }

    fn sync_phone_drop_shared_files(&self) {
        let Some(ref srv) = self.phone_drop else {
            return;
        };
        let files: Vec<SharedShelfFile> = self
            .shelf_items
            .iter()
            .filter(|x| x.is_file)
            .filter_map(|x| {
                let meta = std::fs::metadata(&x.payload).ok()?;
                if !meta.is_file() {
                    return None;
                }
                let name = std::path::Path::new(&x.payload)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&x.display_name)
                    .to_string();
                Some(SharedShelfFile {
                    name,
                    path: x.payload.clone(),
                    size_bytes: meta.len(),
                })
            })
            .collect();
        srv.set_shared_files(files);
    }

    fn drain_drop_and_phone_queues(&mut self, cfg: &AppConfig) -> bool {
        let mut changed = false;
        // 1. Drain OLE Drop Target queue
        let (dragging_over, dropped) = {
            let Ok(mut q) = self.drop_queue.try_borrow_mut() else {
                return false;
            };
            let items = std::mem::take(&mut q.dropped_items);
            (q.dragging_over, items)
        };
        if dragging_over {
            if self.active_tab != NotchTab::Convert {
                self.active_tab = NotchTab::Shelf;
            }
            self.expanded_target = true;
            self.expanded_at = Instant::now();
            self.hover_leave_at = None;
            changed = true;
        }
        if !dropped.is_empty() {
            let count = dropped.len();
            let on_convert = self.active_tab == NotchTab::Convert;
            let mut dropped_files: Vec<std::path::PathBuf> = Vec::new();
            for item in dropped {
                if item.is_file {
                    dropped_files.push(std::path::PathBuf::from(&item.payload));
                }
                self.add_shelf_item(item);
            }
            if on_convert {
                if !dropped_files.is_empty() {
                    self.set_convert_sources(dropped_files);
                }
                self.active_tab = NotchTab::Convert;
            } else {
                self.active_tab = NotchTab::Shelf;
            }
            self.expanded_target = true;
            self.expanded_at = Instant::now();
            if cfg.notch_show_hud_alerts && !on_convert {
                self.trigger_hud(NotchHudAlert {
                    kind: NotchHudKind::ShelfDropped,
                    label: tr("Saved to Shelf").into_owned(),
                    value_text: format!("+{}", count),
                    progress: None,
                    accent_rgb: (116, 224, 166),
                    expires_at: Instant::now() + Duration::from_millis(1600),
                });
            }
            changed = true;
        }

        // 1b. Poll async File Converter file picker & conversion completion
        if let Some(picked) = self.converter.take_picked_files() {
            self.set_convert_sources(picked);
            self.active_tab = NotchTab::Convert;
            self.expanded_target = true;
            self.expanded_at = Instant::now();
            changed = true;
        }
        match self.converter.snapshot_state() {
            ConvertJobState::Running { .. } | ConvertJobState::Installing { .. } => {
                changed = true;
            }
            ConvertJobState::Done { output_path, .. } => {
                if self.convert_last_added_out.as_ref() != Some(&output_path) {
                    self.convert_last_added_out = Some(output_path.clone());
                    self.converter.refresh_caps();
                    if self.convert_sources.len() == 1 {
                        self.convert_targets = available_targets_for(&self.convert_sources[0], &self.converter.caps);
                    } else if self.convert_sources.len() > 1 {
                        self.convert_targets = available_targets_for_batch(&self.convert_sources, &self.converter.caps);
                    }
                    if output_path.is_file() {
                        self.add_shelf_item(ShelfItem::from_file_path(&output_path.to_string_lossy()));
                    }
                    self.convert_prompt_tool = None;
                    changed = true;
                }
            }
            _ => {}
        }

        // 2. Drain Wi-Fi Phone-to-PC Drop & Remote Server queue
        if let Some(ref srv) = self.phone_drop {
            let events = srv.poll_events();
            if !events.is_empty() {
                let mut drop_n = 0u32;
                for ev in events {
                    match ev {
                        PhoneDropEvent::FileReceived(p) => {
                            drop_n = drop_n.saturating_add(1);
                            self.add_shelf_item(ShelfItem::from_file_path(&p));
                        }
                        PhoneDropEvent::TextReceived(t) => {
                            drop_n = drop_n.saturating_add(1);
                            self.add_shelf_item(ShelfItem::from_text(&t));
                        }
                        PhoneDropEvent::Remote(cmd) => {
                            execute_phone_mouse_or_lock(cmd);
                        }
                    }
                }
                if drop_n > 0 {
                    self.phone_drop_count = self.phone_drop_count.saturating_add(drop_n);
                    if cfg.notch_show_hud_alerts {
                        self.trigger_hud(NotchHudAlert {
                            kind: NotchHudKind::ShelfDropped,
                            label: tr("Phone Drop Received").into_owned(),
                            value_text: format!("+{}", drop_n),
                            progress: None,
                            accent_rgb: (104, 212, 255),
                            expires_at: Instant::now() + Duration::from_millis(2000),
                        });
                    }
                    changed = true;
                }
            }
        }

        // 3. Poll pending Screen Drag Snip / QR Scanner completion
        let mut finished_snip: Option<Option<SnipQrServer>> = None;
        if let Some(ref rx) = self.snip_qr_rx {
            match rx.try_recv() {
                Ok(res) => finished_snip = Some(res),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => finished_snip = Some(None),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(opt_srv) = finished_snip {
            self.snip_qr_rx = None;
            changed = true;
            if let Some(srv) = opt_srv {
                if let Some(mut pd) = self.phone_drop.take() {
                    pd.stop();
                }
                if let Some(mut prev) = self.snip_qr.take() {
                    prev.stop();
                }
                self.snip_preview_bmp = None;
                if let (Some((pw, ph, ref px)), Some(ref rt)) = (&srv.preview_bgra, &self.dc_rt) {
                    self.snip_preview_bmp = create_pbgra_d2d_bitmap(rt, *pw, *ph, px);
                }
                self.add_shelf_item(ShelfItem::from_file_path(&srv.file_path));
                self.snip_qr_last_dl = 0;
                self.snip_show_phone_qr = false;
                self.snip_qr = Some(srv);
                self.active_tab = NotchTab::Shelf;
                self.expanded_target = true;
                self.expanded_at = Instant::now();
                self.hover_leave_at = None;
            }
        }
        if let Some(ref srv) = self.snip_qr {
            let dl = srv.download_count();
            if dl != self.snip_qr_last_dl {
                self.snip_qr_last_dl = dl;
                changed = true;
            }
        }

        // 4. Drain background Shelf thumbnail decodes (upload raw PBGRA to D2D in <0.1ms!)
        if !self.shelf_thumb_rxs.is_empty() {
            let rt_opt = self.dc_rt.clone();
            let mut keep = Vec::with_capacity(self.shelf_thumb_rxs.len());
            for (path, rx) in self.shelf_thumb_rxs.drain(..) {
                match rx.try_recv() {
                    Ok(Some((w, h, px))) => {
                        if let Some(ref rt) = rt_opt {
                            if let Some(bmp) = create_pbgra_d2d_bitmap(rt, w, h, &px) {
                                self.shelf_thumbs.insert(path, bmp);
                                changed = true;
                            }
                        }
                    }
                    Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        keep.push((path, rx));
                    }
                }
            }
            self.shelf_thumb_rxs = keep;
        }

        // 4b. Drain background Shelf image OCR completions
        if !self.shelf_ocr_rxs.is_empty() {
            let mut keep = Vec::with_capacity(self.shelf_ocr_rxs.len());
            for (path, rx) in self.shelf_ocr_rxs.drain(..) {
                match rx.try_recv() {
                    Ok(Some(text)) => {
                        if let Some(it) = self.shelf_items.iter_mut().find(|x| x.payload == path) {
                            it.ocr_text = Some(text);
                            changed = true;
                        }
                    }
                    Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        keep.push((path, rx));
                    }
                }
            }
            self.shelf_ocr_rxs = keep;
        }

        // 4c. Drain non-blocking Bluetooth device battery poll
        if let Some(ref rx) = self.bt_poll_rx {
            match rx.try_recv() {
                Ok(devs) => {
                    self.bt_poll_rx = None;
                    for d in &devs {
                        if d.battery_pct <= 20 && !self.bt_low_notified.contains(&d.name) {
                            self.bt_low_notified.insert(d.name.clone());
                            if cfg.notch_show_hud_alerts {
                                self.trigger_hud(NotchHudAlert {
                                    kind: NotchHudKind::Power,
                                    label: format!("{} · Low", d.name),
                                    value_text: format!("{}%", d.battery_pct),
                                    progress: Some(d.battery_pct as f32 / 100.0),
                                    accent_rgb: (245, 166, 66),
                                    expires_at: Instant::now() + Duration::from_millis(2600),
                                });
                            }
                        } else if d.battery_pct >= 30 {
                            self.bt_low_notified.remove(&d.name);
                        }
                    }
                    if devs != self.bt_devices {
                        self.bt_devices = devs;
                        changed = true;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.bt_poll_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // 5. Drain persistent background Environment worker (Privacy Sensors + Active Downloads)
        if let Some(ref rx) = self.env_res_rx {
            while let Ok((next_priv, dl)) = rx.try_recv() {
                self.env_poll_in_flight = false;
                if next_priv != self.privacy {
                    self.privacy = next_priv;
                    changed = true;
                }
                if dl != self.active_download {
                    self.active_download = dl;
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn sync_config(&mut self, cfg: &AppConfig) {
        if !cfg.notch_enabled {
            self.disable();
            return;
        }
        if !self.ensure_graphics() {
            return;
        }
        let (mon_rect, dpi_u) = self.resolve_target_monitor(cfg);
        let scale = (cfg.notch_scale_pct.clamp(80, 130) as f32 / 100.0) * dpi_u;
        let cw = (CANVAS_BASE_W * scale).ceil() as i32;
        let ch = (CANVAS_BASE_H * scale).ceil() as i32;
        let cx = mon_rect.left + ((mon_rect.right - mon_rect.left) - cw) / 2;
        let cy = mon_rect.top;
        let geom_changed = self.mon_rect != mon_rect
            || (self.dpi_u - dpi_u).abs() > 0.01
            || self.canvas_w != cw
            || self.canvas_h != ch
            || self.canvas_x != cx
            || self.canvas_y != cy;
        self.mon_rect = mon_rect;
        self.dpi_u = dpi_u;
        self.canvas_w = cw;
        self.canvas_h = ch;
        self.canvas_x = cx;
        self.canvas_y = cy;

        if !self.ensure_window() {
            return;
        }
        self.sync_secondary_mirrors(cfg);
        if geom_changed || self.dib.is_none() {
            self.dib = DibSurface::new(cw, ch);
            self.dib_bound = false;
            self.prev_dirty_rc = None;
            self.dirty = true;
        }
        self.dirty = true;
        self.tick(cfg, false);
    }

    pub fn desired_timer_ms(&self, cfg: &AppConfig, _dock_fps: u32) -> u32 {
        if !cfg.notch_enabled || self.hwnd.0.is_null() {
            return 0;
        }
        if self.hidden_by_fullscreen && !self.game_slim_strip_active {
            return 0;
        }
        // Locked permanent 60 FPS (16ms, paired with timeBeginPeriod(1) in main.rs)
        // for instant top-edge wake, zero-latency hover/expand springs, and smooth EQ.
        16
    }

    fn should_be_slim_now(&self, cfg: &AppConfig) -> bool {
        if self.expanded_target
            || self.pinned_open
            || self.eyedropper_active
            || self.recorder.is_recording()
            || self.recorder.is_finalizing()
            || self.voice_memo.is_recording()
            || self.hud_alert.is_some()
            || self.sneak_peek_until.is_some()
            || self.mouse_inside
        {
            return false;
        }
        let dragging_over = self
            .drop_queue
            .try_borrow()
            .map(|q| q.dragging_over)
            .unwrap_or(false);
        if dragging_over {
            return false;
        }
        if cfg.notch_shape == NotchShape::SlimEdge || self.slim_by_app_rule {
            return true;
        }
        cfg.notch_dodge_maximized && !self.snap.clean_top_bar_on && self.dodged_by_maximized
    }

    pub fn tick_idle_poll(&mut self, cfg: &AppConfig, global_game_mode: bool) {
        if !cfg.notch_enabled {
            return;
        }
        self.tick(cfg, global_game_mode);
    }

    fn step_hud_progress_smooth(&mut self, dt: f32) -> bool {
        let Some(target_p) = self.hud_alert.as_ref().and_then(|a| a.progress) else {
            return false;
        };
        let tp = target_p.clamp(0.0, 1.0);
        let diff = tp - self.hud_progress_display;
        if diff.abs() > 0.0025 {
            self.hud_progress_display += diff * (dt * 24.0).min(1.0);
            true
        } else {
            self.hud_progress_display = tp;
            false
        }
    }

    pub fn tick(&mut self, cfg: &AppConfig, global_game_mode: bool) {
        if !cfg.notch_enabled {
            self.disable();
            return;
        }
        if !self.ensure_graphics() || !self.ensure_window() {
            return;
        }

        if cfg.notch_monitor == 1 && !self.expanded_target && !self.pinned_open && !self.eyedropper_active {
            let (mon_rect, dpi_u) = self.resolve_target_monitor(cfg);
            if mon_rect != self.mon_rect || (dpi_u - self.dpi_u).abs() > 0.01 {
                self.sync_config(cfg);
                return;
            }
        }

        let now = Instant::now();
        let dt = now
            .duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_tick = now;

        if self.lyrics_engine.poll() {
            self.dirty = true;
        }
        if let Some(due_lbl) = self.reminders.tick() {
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::Reminder,
                label: tr("Reminder").into_owned(),
                value_text: due_lbl,
                progress: None,
                accent_rgb: (248, 182, 74),
                expires_at: now + Duration::from_secs(30),
            });
            self.dirty = true;
        }

        // Smooth wave-progress amplitude (ripples while playing, flattens cleanly when paused)
        let target_wave = if self.snap.media.is_playing { 1.0 } else { 0.0 };
        if step_lerp(&mut self.wave_amp, target_wave, dt * 8.0) {
            self.dirty = true;
        }

        if let Some(at) = self.ocr_copied_at {
            if now.duration_since(at) >= Duration::from_millis(1400) {
                self.ocr_copied_at = None;
                self.dirty = true;
            }
        }
        if let Some(at) = self.qr_copied_at {
            if now.duration_since(at) >= Duration::from_millis(1400) {
                self.qr_copied_at = None;
                self.dirty = true;
            }
        }
        if let Some(at) = self.rec_copied_at {
            if now.duration_since(at) >= Duration::from_millis(1600) {
                self.rec_copied_at = None;
                self.dirty = true;
            }
        }
        if let Some(at) = self.memo_copied_at {
            if now.duration_since(at) >= Duration::from_millis(1600) {
                self.memo_copied_at = None;
                self.dirty = true;
            }
        }
        if let Some((_, at)) = self.snippet_copied_idx {
            if now.duration_since(at) >= Duration::from_millis(1200) {
                self.snippet_copied_idx = None;
                self.dirty = true;
            }
        }
        if let Some(at) = self.agent_hook_copied_at {
            if now.duration_since(at) >= Duration::from_millis(1600) {
                self.agent_hook_copied_at = None;
                self.dirty = true;
            }
        }

        // Batch 4 Live Feeds: Interactive Code Island AI Agent Server (127.0.0.1:47831), Notifications Mirror, Render Watcher
        self.agent_gate_mode = AgentGateMode::from_u8(cfg.notch_agent_gate_mode);
        if cfg.notch_agent_feed {
            if self.agent_server.is_none() {
                upgrade_legacy_installed_hooks();
                self.agent_server = AgentHookServer::start(AGENT_HOOK_PORT);
            }
            if let Some(ref srv) = self.agent_server {
                srv.set_gate_mode(self.agent_gate_mode);
                let msgs = srv.try_drain_messages();
                for m in msgs {
                    self.handle_agent_hook_message(m);
                }
            }
        } else if let Some(mut srv) = self.agent_server.take() {
            srv.stop();
            self.agent_session = None;
            if let Some(mut g) = self.pending_agent_gate.take() {
                g.resolve(AgentGateDecision::Allow);
            }
        }
        // Expire stale live agent sessions (5m safety net) and timed-out pending gates
        if let Some(ref sess) = self.agent_session {
            if sess.last_update.elapsed() >= Duration::from_secs(300) {
                self.agent_session = None;
                self.dirty = true;
            } else if now.duration_since(self.last_agent_pulse_paint) >= Duration::from_millis(80) {
                self.last_agent_pulse_paint = now;
                self.dirty = true;
            }
        } else if (self.privacy.cam_active || self.privacy.mic_active)
            && now.duration_since(self.last_agent_pulse_paint) >= Duration::from_millis(125)
        {
            self.last_agent_pulse_paint = now;
            self.dirty = true;
        }
        if let Some(ref gate) = self.pending_agent_gate {
            if now >= gate.expires_at {
                if let Some(mut g) = self.pending_agent_gate.take() {
                    g.resolve(AgentGateDecision::Allow);
                }
                if self.hud_alert.as_ref().map(|a| a.kind) == Some(NotchHudKind::AgentGate) {
                    self.hud_alert = None;
                }
                self.dirty = true;
            } else {
                self.dirty = true;
            }
        }
        if let Some(fresh_notice) = self.notice_mirror.tick(cfg.notch_mirror_notifications) {
            self.last_hud_notice_id = fresh_notice.id;
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::Notification,
                label: fresh_notice.title,
                value_text: fresh_notice.body,
                progress: None,
                accent_rgb: (116, 134, 248),
                expires_at: now + Duration::from_secs(6),
            });
            self.dirty = true;
        }
        let (rw_changed, rw_done) = self
            .render_watcher
            .tick(&cfg.notch_render_watch_dir, self.recorder.is_recording());
        if rw_changed {
            self.dirty = true;
        }
        if let Some(done) = rw_done {
            let label = format!("{} · {}", tr("Export Complete"), done.file_name);
            let sz_txt = format_byte_size(done.bytes);
            self.last_completed_render = Some(done);
            self.trigger_hud(NotchHudAlert {
                kind: NotchHudKind::RenderComplete,
                label,
                value_text: sz_txt,
                progress: None,
                accent_rgb: (54, 214, 136),
                expires_at: now + Duration::from_secs(8),
            });
            self.dirty = true;
        }

        // Batch 3 Creator Suite live ticks (Edge Light sync, Rec Area picker, MP4 finalize poll, Teleprompter scroll)
        if self.edge_light.is_active() {
            self.edge_light.sync(true, self.mon_rect, cfg.notch_edge_light_width, cfg.notch_edge_light_warmth);
        }
        if let Some(ref rx) = self.rec_region_rx {
            match rx.try_recv() {
                Ok(opt_rc) => {
                    self.rec_region_rx = None;
                    if let Some(rc) = opt_rc {
                        if self.recorder.start(rc).is_ok() {
                            self.expanded_target = false;
                            self.pinned_open = false;
                        }
                    }
                    self.dirty = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.rec_region_rx = None;
                    self.dirty = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.recorder.poll() {
            // MP4 finished writing! Open Creator Studio cleanly so user can Copy or Open immediately.
            self.active_tab = NotchTab::Tools;
            self.tools_subview = ToolsSubView::Studio;
            self.expanded_target = true;
            self.expanded_at = now;
            self.hover_leave_at = None;
            self.dirty = true;
        }
        if self.voice_memo.poll() {
            if let Some(ref saved) = self.voice_memo.last_saved.clone() {
                self.add_shelf_item(ShelfItem::from_file_path(&saved.path.to_string_lossy()));
            }
            self.active_tab = NotchTab::Tools;
            self.tools_subview = ToolsSubView::Studio;
            self.expanded_target = true;
            self.expanded_at = now;
            self.hover_leave_at = None;
            self.dirty = true;
        }
        if self.voice_memo.is_recording() {
            self.dirty = true;
        }
        if self.expanded_target
            && self.active_tab == NotchTab::Tools
            && self.tools_subview == ToolsSubView::Teleprompter
            && self.teleprompter.playing
        {
            self.teleprompter.tick(dt, cfg.notch_teleprompter_wpm, &cfg.notch_teleprompter_script);
            self.dirty = true;
        }

        // Per-tick stuck-drag safety watchdog: if LBUTTON was released outside our window or missed WM_CAPTURECHANGED,
        // release capture and clear drag state immediately so hover/collapse/fullscreen never freeze!
        let lbtn_down_now = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
        if !lbtn_down_now && (self.dragging_volume || self.dragging_seek || self.dragging_app_vol.is_some()) {
            self.dragging_volume = false;
            self.dragging_seek = false;
            self.seek_preview_frac = None;
            self.dragging_app_vol = None;
            self.pressed_hit = NotchHit::None;
            if !self.hwnd.0.is_null() {
                unsafe { let _ = ReleaseCapture(); }
            }
            self.dirty = true;
        }

        // 0. Live Screen Eyedropper mode polling (works anywhere on any monitor!)
        if self.eyedropper_active {
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt).is_ok() } {
                let rgb = sample_screen_pixel(pt.x, pt.y);
                if rgb != self.eyedropper_rgb {
                    self.eyedropper_rgb = rgb;
                    self.dirty = true;
                }
            }
            let armed = self
                .eyedropper_arm_at
                .map(|t| now.duration_since(t) >= Duration::from_millis(240))
                .unwrap_or(true);
            let esc_down = unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 };
            let rbtn_down = unsafe { (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0 };
            let lbtn_down = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
            if esc_down || rbtn_down {
                self.eyedropper_active = false;
                self.dirty = true;
            } else if armed && lbtn_down {
                let (r, g, b) = self.eyedropper_rgb;
                let hex = format!("#{:02X}{:02X}{:02X}", r, g, b);
                write_clipboard_text_pub(&hex);
                self.picked_swatches.retain(|&c| c != (r, g, b));
                self.picked_swatches.insert(0, (r, g, b));
                if self.picked_swatches.len() > 5 {
                    self.picked_swatches.truncate(5);
                }
                self.eyedropper_active = false;
                self.trigger_hud(NotchHudAlert {
                    kind: NotchHudKind::ColorPicked,
                    label: tr("Copied Color").into_owned(),
                    value_text: hex,
                    progress: None,
                    accent_rgb: (r, g, b),
                    expires_at: now + Duration::from_millis(2200),
                });
                self.dirty = true;
            }
        }

        // 1. Check Fullscreen Game Mode + Maximized Dodge (throttled to 550ms & skipped while expanded/dragging
        // or while Show Hidden Icons (`^`) is open / settling from close!)
        if !self.expanded_target
            && !self.dragging_volume
            && !self.dragging_seek
            && self.dragging_app_vol.is_none()
            && !crate::mac_dock::tray_overflow_recently_closed(500)
            && now.duration_since(self.last_window_check) >= Duration::from_millis(550)
        {
            self.last_window_check = now;
            let fg_exe = active_foreground_exe_lower().unwrap_or_default();
            let app_rule = match_per_app_rule(&cfg.notch_per_app_rules, &fg_exe);
            let want_slim_rule = app_rule == Some(PerAppNotchRule::Slim);
            if want_slim_rule != self.slim_by_app_rule {
                self.slim_by_app_rule = want_slim_rule;
                self.dirty = true;
            }
            if let Some(creative_app) = self.night_light_guard.evaluate(
                cfg.notch_night_light_guard,
                self.snap.cc.night_on,
                &fg_exe,
            ) {
                self.trigger_hud(NotchHudAlert {
                    kind: NotchHudKind::NightLightGuard,
                    label: format!("{} {}", tr("Night Light On in"), creative_app),
                    value_text: creative_app.to_string(),
                    progress: None,
                    accent_rgb: (248, 174, 68),
                    expires_at: now + Duration::from_secs(14),
                });
            }

            let fs = cfg.notch_hide_fullscreen
                && (global_game_mode || is_fullscreen_game_on_monitor(self.mon_rect));
            let want_game_slim = app_rule != Some(PerAppNotchRule::Keep)
                && app_rule != Some(PerAppNotchRule::Hide)
                && fs
                && cfg.notch_game_mode_style == 1;
            let want_hide_completely = app_rule == Some(PerAppNotchRule::Hide)
                || (app_rule != Some(PerAppNotchRule::Keep) && fs && cfg.notch_game_mode_style == 0);

            if want_hide_completely != self.hidden_by_fullscreen || want_game_slim != self.game_slim_strip_active {
                self.hidden_by_fullscreen = want_hide_completely;
                self.game_slim_strip_active = want_game_slim;
                self.dirty = true;
                if want_hide_completely {
                    self.expanded_target = false;
                    self.pinned_open = false;
                    self.set_click_through(true);
                    if self.window_shown {
                        unsafe {
                            let _ = ShowWindow(self.hwnd, SW_HIDE);
                            for &(mhw, _, _) in &self.secondary_mirrors {
                                let _ = ShowWindow(mhw, SW_HIDE);
                            }
                        }
                        self.window_shown = false;
                    }
                    return;
                } else if want_game_slim {
                    self.expanded_target = false;
                    self.pinned_open = false;
                    self.set_click_through(true); // 100% click-through during games!
                } else {
                    self.set_click_through(false);
                }
            }
            let max_cov = cfg.notch_dodge_maximized
                && app_rule != Some(PerAppNotchRule::Keep)
                && !self.snap.clean_top_bar_on
                && has_maximized_or_fullscreen_on_monitor(self.mon_rect);
            if max_cov != self.dodged_by_maximized {
                self.dodged_by_maximized = max_cov;
                self.dirty = true;
            }
        }

        if self.hidden_by_fullscreen {
            return;
        }

        // 1b. Persistent single-thread background poll for Privacy Sensors + Active Downloads
        // (eliminates UI-thread cross-apartment COM/Registry stalls and per-2.5s OS thread churn!)
        if !self.env_poll_in_flight && now.duration_since(self.last_env_poll) >= Duration::from_millis(1500) {
            self.last_env_poll = now;
            if self.env_req_tx.is_none() {
                let (req_tx, req_rx) = std::sync::mpsc::channel::<()>();
                let (res_tx, res_rx) = std::sync::mpsc::channel::<(PrivacySensorState, Option<ActiveDownloadInfo>)>();
                if std::thread::Builder::new()
                    .name("autumn-notch-env".to_string())
                    .spawn(move || {
                        while req_rx.recv().is_ok() {
                            let priv_s = poll_privacy_sensors();
                            let dl = crate::notch_utils::poll_active_downloads();
                            if res_tx.send((priv_s, dl)).is_err() {
                                break;
                            }
                        }
                    })
                    .is_ok()
                {
                    self.env_req_tx = Some(req_tx);
                    self.env_res_rx = Some(res_rx);
                }
            }
            if let Some(ref tx) = self.env_req_tx {
                if tx.send(()).is_ok() {
                    self.env_poll_in_flight = true;
                } else {
                    self.env_req_tx = None;
                    self.env_res_rx = None;
                }
            }
        }
        if now.duration_since(self.last_privacy_poll) >= Duration::from_millis(1800) {
            self.last_privacy_poll = now;
            if let Some((hw, title)) = capture_external_foreground(std::process::id()) {
                self.last_external_hwnd = hw;
                self.last_external_title = title;
            }
            if self.pinned_top_hwnd != 0 && !is_window_topmost(self.pinned_top_hwnd) {
                self.pinned_top_hwnd = 0;
                self.dirty = true;
            }
        }
        if self.bt_poll_rx.is_none() && now.duration_since(self.last_bt_poll) >= Duration::from_secs(25) {
            self.last_bt_poll = now;
            self.bt_poll_rx = Some(spawn_bt_battery_poll());
        }

        // 1c. Non-blocking Refractive Liquid Glass backdrop refresh (0ms UI-thread I/O!)
        if (cfg.notch_theme == NotchTheme::LiquidGlass || plus_uses_live_refraction(cfg.notch_theme))
            && cfg.notch_liquid_refraction
        {
            if let Some(ref rx) = self.refract_rx {
                if let Ok(opt) = rx.try_recv() {
                    self.refract_rx = None;
                    if let (Some((rw, rh, px)), Some(ref rt)) = (opt, &self.dc_rt) {
                        self.refract_bmp = create_pbgra_d2d_bitmap(rt, rw, rh, &px);
                        self.dirty = true;
                    }
                }
            } else if now.duration_since(self.last_refract_check) >= Duration::from_secs(3) {
                self.last_refract_check = now;
                if let Some((wp_path, mtime)) = crate::theme::active_wallpaper_image_key_and_mtime_for_monitor(
                    cfg,
                    Some(self.mon_rect),
                    cfg.notch_all_monitors,
                ) {
                    let mw = (self.mon_rect.right - self.mon_rect.left).max(640);
                    let mh = (self.mon_rect.bottom - self.mon_rect.top).max(480);
                    let key = (wp_path.clone(), mtime, mw, mh);
                    if key != self.refract_key || self.refract_bmp.is_none() {
                        self.refract_key = key;
                        self.refract_rx = Some(spawn_notch_refracted_backdrop(
                            wp_path,
                            mw as u32,
                            mh as u32,
                            self.canvas_w.max(300) as u32,
                            self.canvas_h.max(160) as u32,
                        ));
                    }
                }
            }
        }

        // 2. Drain OLE Drop & Phone-Drop Server queues
        if self.drain_drop_and_phone_queues(cfg) {
            self.dirty = true;
        }

        // Keep Notch completely hidden and non-expanding while Scan Screen QR or Rec Area drag overlay is active!
        if self.snip_qr_rx.is_some() || self.rec_region_rx.is_some() {
            if self.window_shown && !self.hwnd.0.is_null() {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                    for &(mhw, _, _) in &self.secondary_mirrors {
                        if !mhw.0.is_null() {
                            let _ = ShowWindow(mhw, SW_HIDE);
                        }
                    }
                }
                self.window_shown = false;
            }
            self.expanded_target = false;
            self.hover_enter_at = None;
            return;
        }

        // 3. Expire transient alerts, sneak-peek, shelf flash, volume drag guard, and copy flashes
        if let Some(until) = self.vol_drag_hold_until {
            if now >= until {
                self.vol_drag_hold_until = None;
            }
        }
        if let Some(until) = self.shelf_flash_until {
            if now >= until {
                self.shelf_flash_until = None;
                self.dirty = true;
            }
        }
        let hold_popup_while_hovered = self.mouse_inside && !self.expanded_target;
        if let Some(ref mut alert) = self.hud_alert {
            if hold_popup_while_hovered
                && Self::is_interactive_hud_kind(alert.kind)
                && alert.kind != NotchHudKind::AgentGate
            {
                let min_until = now + Duration::from_millis(900);
                if alert.expires_at < min_until {
                    alert.expires_at = min_until;
                }
            }
            if now >= alert.expires_at {
                self.hud_alert = None;
                self.hud_progress_inited = false;
                self.dirty = true;
            } else {
                // Smooth 60 FPS bar glide for Volume / Brightness HUD alerts!
                let suppress_needed = cfg.notch_hide_win_osd
                    && cfg.notch_show_hud_alerts
                    && matches!(alert.kind, NotchHudKind::Volume | NotchHudKind::Muted | NotchHudKind::Brightness)
                    && now.duration_since(self.last_osd_suppress) >= Duration::from_millis(48);
                if self.step_hud_progress_smooth(dt) {
                    self.dirty = true;
                }
                if suppress_needed {
                    suppress_native_win_osd_if_visible();
                    self.last_osd_suppress = now;
                }
            }
        }
        if let Some(until) = self.sneak_peek_until {
            if now >= until {
                self.sneak_peek_until = None;
                self.dirty = true;
            }
        }
        if let Some((_, at)) = self.clip_flash {
            if now.duration_since(at) >= Duration::from_millis(900) {
                self.clip_flash = None;
                self.dirty = true;
            }
        }
        if let Some(at) = self.calc_copied_at {
            if now.duration_since(at) >= Duration::from_millis(950) {
                self.calc_copied_at = None;
                self.dirty = true;
            }
        }

        // 4. Hover dwell / collapse timers + live cursor check (skip when click-through game telemetry active)
        if !self.game_slim_strip_active && !self.eyedropper_active {
            let mut cur_pt = POINT::default();
            if unsafe { GetCursorPos(&mut cur_pt).is_ok() } {
                let lx = (cur_pt.x - self.canvas_x) as f32;
                let ly = (cur_pt.y - self.canvas_y) as f32;
                let pad = if self.expanded_target { 12.0 } else { 6.0 } * self.effective_scale(cfg);
                let in_pill_live = lx >= self.current_pill_rect.left - pad
                    && lx <= self.current_pill_rect.right + pad
                    && ly >= (self.current_pill_rect.top - pad).max(-2.0)
                    && ly <= self.current_pill_rect.bottom + pad;
                let in_bubble_live = self
                    .live_bubble_rect
                    .map(|br| {
                        lx >= br.left - pad
                            && lx <= br.right + pad
                            && ly >= (br.top - pad).max(-2.0)
                            && ly <= br.bottom + pad
                    })
                    .unwrap_or(false);
                let inside_live = in_pill_live || in_bubble_live;
                let top_edge_wake = (cur_pt.y - self.mon_rect.top) <= 3
                    && lx >= self.current_pill_rect.left - 18.0
                    && lx <= self.current_pill_rect.right + 18.0;
                if inside_live || top_edge_wake {
                    self.hover_leave_at = None;
                    if !self.mouse_inside {
                        self.mouse_inside = true;
                        self.dirty = true;
                    }
                    if self.blocks_hover_auto_expand() {
                        self.hover_enter_at = None;
                    } else if !self.rearm_hover_after_leave
                        && cfg.notch_hover_expand
                        && !self.expanded_target
                        && self.hover_enter_at.is_none()
                    {
                        self.hover_enter_at = Some(now);
                    }
                } else {
                    self.rearm_hover_after_leave = false;
                    // Clicking anywhere outside an unpinned expanded Notch dismisses it immediately (even with QR/Calc open!)
                    if lbtn_down_now && !self.prev_lbutton_down && self.expanded_target && !self.pinned_open {
                        self.expanded_target = false;
                        self.hover_leave_at = None;
                        self.hover_enter_at = None;
                        self.set_calc_focused(false);
                        self.set_shelf_search_focused(false);
                        self.dirty = true;
                    }
                    let actively_dragging =
                        self.dragging_volume || self.dragging_seek || self.dragging_app_vol.is_some();
                    if self.mouse_inside && !actively_dragging {
                        self.mouse_inside = false;
                        self.hovered_hit = NotchHit::None;
                        self.hover_enter_at = None;
                        self.dirty = true;
                    }
                    // Bulletproof auto-close: ALWAYS arm collapse timer whenever cursor is outside an unpinned
                    // expanded Notch unless a foreground mode on the ACTIVE tab is holding it open!
                    if self.expanded_target
                        && !self.is_blocking_auto_collapse()
                        && self.hover_leave_at.is_none()
                    {
                        if now.duration_since(self.expanded_at) >= Duration::from_millis(320) {
                            self.hover_leave_at = Some(now);
                        }
                    }
                }
            }
            self.prev_lbutton_down = lbtn_down_now;

            if self.blocks_hover_auto_expand() {
                self.hover_enter_at = None;
            } else if let Some(enter_at) = self.hover_enter_at {
                let dwell = Duration::from_millis(cfg.notch_hover_delay_ms.min(400) as u64);
                if cfg.notch_hover_expand && now.duration_since(enter_at) >= dwell {
                    self.hover_enter_at = None;
                    self.expanded_target = true;
                    self.expanded_at = now;
                    self.dirty = true;
                }
            }
            if let Some(leave_at) = self.hover_leave_at {
                if !self.is_blocking_auto_collapse()
                    && now.duration_since(leave_at) >= Duration::from_millis(240)
                {
                    self.hover_leave_at = None;
                    self.expanded_target = false;
                    self.dirty = true;
                }
            }
        }

        // 5. Critically-damped spring physics (expand, tab indicator, album pause-bounce, pre-hover, sneak-peek, HUD, slim)
        let dragging_over = self
            .drop_queue
            .try_borrow()
            .map(|q| q.dragging_over)
            .unwrap_or(false);
        let target_exp = if !self.game_slim_strip_active
            && (self.expanded_target || self.pinned_open || dragging_over)
        {
            1.0
        } else {
            0.0
        };
        let (ne, nv) = step_spring(self.expand_t, self.expand_v, target_exp, dt, 260.0, 26.5, 0.0, 1.06);
        if (ne - self.expand_t).abs() > 0.0004 || nv.abs() > 0.002 {
            self.expand_t = ne;
            self.expand_v = nv;
            self.dirty = true;
        } else {
            self.expand_t = target_exp;
            self.expand_v = 0.0;
        }

        let target_tab = self.active_tab.idx() as f32;
        let max_tab = (NotchTab::ALL.len().saturating_sub(1)) as f32;
        let (nt, ntv) = step_spring(self.tab_slide_t, self.tab_slide_v, target_tab, dt, 310.0, 29.0, 0.0, max_tab);
        if (nt - self.tab_slide_t).abs() > 0.001 || ntv.abs() > 0.005 {
            self.tab_slide_t = nt;
            self.tab_slide_v = ntv;
            self.dirty = true;
        } else {
            self.tab_slide_t = target_tab;
            self.tab_slide_v = 0.0;
        }

        let target_art = if self.snap.media.is_playing { 1.0 } else { 0.86 };
        let (na, nav) = step_spring(self.art_play_scale, self.art_play_v, target_art, dt, 240.0, 22.0, 0.78, 1.06);
        if (na - self.art_play_scale).abs() > 0.0008 || nav.abs() > 0.003 {
            self.art_play_scale = na;
            self.art_play_v = nav;
            self.dirty = true;
        } else {
            self.art_play_scale = target_art;
            self.art_play_v = 0.0;
        }

        if self.btn_bounce > 0.005 {
            self.btn_bounce = (self.btn_bounce - dt * 6.5).max(0.0);
            self.dirty = true;
        }

        let target_pre = if self.mouse_inside && !self.expanded_target && !self.game_slim_strip_active {
            1.0
        } else {
            0.0
        };
        if step_lerp(&mut self.pre_hover_t, target_pre, dt * 14.0) {
            self.dirty = true;
        }
        let target_hud = if self.hud_alert.is_some() && self.expand_t < 0.25 { 1.0 } else { 0.0 };
        if step_lerp(&mut self.hud_t, target_hud, dt * 12.5) {
            self.dirty = true;
        }
        let target_sneak = if self.sneak_peek_until.is_some()
            && self.expand_t < 0.25
            && self.hud_alert.is_none()
            && !self.game_slim_strip_active
        {
            1.0
        } else {
            0.0
        };
        if step_lerp(&mut self.sneak_t, target_sneak, dt * 10.5) {
            self.dirty = true;
        }
        let target_slim = if self.should_be_slim_now(cfg) { 1.0 } else { 0.0 };
        if step_lerp(&mut self.slim_t, target_slim, dt * 11.5) {
            self.dirty = true;
        }

        // 6. Smooth WASAPI audio bands + aurora phase + album spin + title marquee
        let mut any_band_moved = false;
        let show_music_anim = cfg.notch_show_visualizer
            && (self.snap.audio_active || self.snap.media.is_playing)
            && !self.game_slim_strip_active;
        for i in 0..12 {
            let raw = if show_music_anim && self.snap.audio_active {
                self.snap.bands[i].clamp(0.0, 1.0)
            } else if show_music_anim && self.snap.media.is_playing {
                let p = self.aurora_phase * 2.4 + i as f32 * 0.65;
                (0.16 + 0.14 * (p.sin() * 0.5 + 0.5)).clamp(0.05, 0.45)
            } else {
                0.0
            };
            let rate = if raw > self.smooth_bands[i] { 24.0 } else { 11.0 };
            let next = self.smooth_bands[i] + (raw - self.smooth_bands[i]) * (dt * rate).min(1.0);
            if (next - self.smooth_bands[i]).abs() > 0.004 {
                any_band_moved = true;
            }
            self.smooth_bands[i] = if next < 0.003 { 0.0 } else { next };
        }
        if any_band_moved {
            self.dirty = true;
        }
        if self.snap.media.is_playing
            || self.recorder.is_recording()
            || self.recorder.is_finalizing()
            || (cfg.notch_pet_mode != 0 && self.expand_t < 0.08)
        {
            self.aurora_phase = (self.aurora_phase + dt * 1.45) % std::f32::consts::TAU;
            if self.snap.media.is_playing {
                self.album_spin = (self.album_spin + dt * 0.9) % std::f32::consts::TAU;
                self.marquee_phase = (self.marquee_phase + dt * 22.0) % 1000.0;
            }
            if !self.game_slim_strip_active && !self.should_be_slim_now(cfg) {
                self.dirty = true;
            }
        } else if cfg.notch_theme == NotchTheme::ChromaLiquidMetal
            && !self.game_slim_strip_active
            && !self.should_be_slim_now(cfg)
        {
            let prev = self.aurora_phase;
            self.aurora_phase = (self.aurora_phase + dt * 1.15) % std::f32::consts::TAU;
            let cadence = if self.mouse_inside || self.expand_t > 0.5 { 0.048 } else { 0.075 };
            if (self.aurora_phase / cadence).floor() != (prev / cadence).floor() {
                self.dirty = true;
            }
        }
        // Smart 60 FPS / Intel UHD Low-GPU Pacing for all 8 AutumnDeck Plus animated luxury skins:
        // - Full 60 FPS whenever playing audio, hovering, expanding/collapsing, dragging, or showing HUD alerts!
        // - Calm ~20 FPS (expanded idle) / ~12 FPS (compact idle) when untouched & silent so Intel UHD iGPUs stay at ~1-2% GPU!
        if cfg.notch_theme.is_plus_only() && !self.game_slim_strip_active && !self.should_be_slim_now(cfg) {
            let bass_now = (self.smooth_bands[0] + self.smooth_bands[1] + self.smooth_bands[2]) / 3.0;
            self.skin_anim.step(
                dt,
                self.snap.cpu_pct,
                bass_now,
                self.mouse_inside,
                self.snap.media.is_playing || self.snap.audio_active,
            );
            let active_motion = self.snap.media.is_playing
                || self.snap.audio_active
                || self.mouse_inside
                || self.pre_hover_t > 0.01
                || (self.expand_t > 0.005 && self.expand_t < 0.995)
                || self.hud_t > 0.01
                || self.sneak_t > 0.01
                || self.dragging_seek
                || self.dragging_volume;
            if active_motion {
                self.dirty = true;
            } else {
                // Smooth low-power idle cadence (~20 FPS expanded / ~16 FPS compact): keeps Solaris gears &
                // Sakura ripples visibly fluid while lean HYBRID_FAST shaders stay <1% GPU on Intel UHD!
                let cadence = if self.expand_t > 0.5 { 0.048 } else { 0.064 };
                if (self.skin_anim.time / cadence).floor() != ((self.skin_anim.time - dt).max(0.0) / cadence).floor() {
                    self.dirty = true;
                }
            }
        }

        // Minute rollover check
        let st = unsafe { GetLocalTime() };
        let key = st.wHour as u32 * 60 + st.wMinute as u32;
        if key != self.last_clock_sec {
            self.last_clock_sec = key;
            if cfg.notch_idle_mode == NotchIdleMode::ClockAndVitals
                || self.game_slim_strip_active
                || self.is_expanded()
            {
                self.dirty = true;
            }
        }

        // 7. Decode album art if sequence changed
        if self.snap.media.cover_seq != self.cover_seq
            || (self.cover_bmp.is_none() && self.snap.media.cover_bytes.is_some())
        {
            self.cover_seq = self.snap.media.cover_seq;
            self.decode_cover_bitmap();
            self.dirty = true;
        }

        if self.dirty {
            self.dirty = false;
            self.render_and_present(cfg);
        }
    }

    fn effective_scale(&self, cfg: &AppConfig) -> f32 {
        (cfg.notch_scale_pct.clamp(80, 130) as f32 / 100.0) * self.dpi_u
    }

    fn decode_cover_bitmap(&mut self) {
        self.cover_bmp = None;
        let Some(ref bytes) = self.snap.media.cover_bytes else { return };
        if bytes.is_empty() {
            return;
        }
        let (Some(ref wic), Some(ref rt)) = (&self.wic, &self.dc_rt) else { return };
        unsafe {
            let Ok(stream) = wic.CreateStream() else { return };
            if stream.InitializeFromMemory(bytes.as_slice()).is_err() {
                return;
            }
            let Ok(decoder) =
                wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            else {
                return;
            };
            let Ok(frame) = decoder.GetFrame(0) else { return };
            let mut fw = 0u32;
            let mut fh = 0u32;
            let src: IWICBitmapSource = if frame.GetSize(&mut fw, &mut fh).is_ok() && fw.max(fh) > 160
            {
                let max_s = fw.max(fh) as f32;
                let sw = ((fw as f32 * 160.0 / max_s).round() as u32).clamp(1, 160);
                let sh = ((fh as f32 * 160.0 / max_s).round() as u32).clamp(1, 160);
                if let Ok(scaler) = wic.CreateBitmapScaler() {
                    let raw_src: IWICBitmapSource = frame.clone().into();
                    if scaler
                        .Initialize(&raw_src, sw, sh, WICBitmapInterpolationModeFant)
                        .is_ok()
                    {
                        scaler.into()
                    } else {
                        frame.into()
                    }
                } else {
                    frame.into()
                }
            } else {
                frame.into()
            };
            let Ok(conv) = wic.CreateFormatConverter() else { return };
            if conv
                .Initialize(
                    &src,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .is_err()
            {
                return;
            }
            let mut cw = 0u32;
            let mut ch = 0u32;
            if conv.GetSize(&mut cw, &mut ch).is_ok() && cw > 0 && ch > 0 {
                let stride = cw * 4;
                let mut px = vec![0u8; (stride * ch) as usize];
                if conv.CopyPixels(std::ptr::null(), stride, &mut px).is_ok() {
                    self.cover_accent_rgb = sample_vibrant_bgra(&px);
                }
            }
            let wic_src: IWICBitmapSource = conv.into();
            if let Ok(bmp) = rt.CreateBitmapFromWicBitmap(&wic_src, None) {
                self.cover_bmp = Some(bmp);
            }
        }
    }

    pub fn compute_pill_rect(&self, cfg: &AppConfig) -> (D2D_RECT_F, f32, bool) {
        let s = self.effective_scale(cfg);
        let canvas_wf = self.canvas_w as f32;

        // Nano Banana Concept 01: Obsidian Hardware Strip (100% real click-through telemetry during fullscreen!)
        if self.game_slim_strip_active {
            let w = (368.0 * s).min(canvas_wf - 16.0 * s);
            let h = 26.0 * s;
            let left = (canvas_wf - w) * 0.5;
            return (
                D2D_RECT_F {
                    left,
                    top: 4.0 * s,
                    right: left + w,
                    bottom: 4.0 * s + h,
                },
                h * 0.5,
                false,
            );
        }

        // Special Eyedropper live loupe pill
        if self.eyedropper_active {
            let w = (336.0 * s).min(canvas_wf - 20.0 * s);
            let h = 48.0 * s;
            let left = (canvas_wf - w) * 0.5;
            return (
                D2D_RECT_F {
                    left,
                    top: 8.0 * s,
                    right: left + w,
                    bottom: 8.0 * s + h,
                },
                h * 0.5,
                false,
            );
        }

        let is_rec_live = self.recorder.is_recording() || self.recorder.is_finalizing();
        let is_render_live = !is_rec_live && self.render_watcher.active.is_some();
        let is_agent_live = !is_rec_live && !is_render_live && self.agent_session.is_some();
        let has_live_activity = is_rec_live
            || is_render_live
            || is_agent_live
            || self.snap.media.is_playing
            || self.snap.pomo_running
            || self.active_download.is_some()
            || self.shelf_flash_until.is_some();

        let bar_h_dip = cfg.top_bar_height_px.clamp(24, 42) as f32;
        let mut compact_w = if is_rec_live {
            218.0 * s
        } else if is_render_live {
            262.0 * s
        } else if is_agent_live {
            if self.snap.clean_top_bar_on {
                232.0 * s
            } else {
                268.0 * s
            }
        } else if self.snap.clean_top_bar_on {
            if cfg.notch_idle_mode == NotchIdleMode::MinimalBar && !has_live_activity {
                134.0 * s
            } else if cfg.notch_theme.is_plus_only() {
                238.0 * s
            } else if self.snap.media.is_playing {
                198.0 * s
            } else if has_live_activity {
                188.0 * s
            } else if cfg.notch_idle_mode == NotchIdleMode::ClockAndVitals {
                182.0 * s
            } else if cfg.notch_idle_mode == NotchIdleMode::SmartActivity
                && cfg.notch_show_weather
                && self.snap.weather_valid
            {
                184.0 * s
            } else {
                134.0 * s
            }
        } else if has_live_activity {
            if cfg.notch_theme.is_plus_only() { 262.0 * s } else { 246.0 * s }
        } else if cfg.notch_idle_mode == NotchIdleMode::MinimalBar {
            if cfg.notch_theme.is_plus_only() { 156.0 * s } else { 138.0 * s }
        } else if cfg.notch_theme.is_plus_only() {
            258.0 * s
        } else if cfg.notch_idle_mode == NotchIdleMode::ClockAndVitals {
            218.0 * s
        } else if cfg.notch_show_weather && self.snap.weather_valid {
            212.0 * s
        } else {
            168.0 * s
        };
        compact_w += self.pre_hover_t * 12.0 * s; // Magnetic pre-hover bloom

        let compact_h = if self.snap.clean_top_bar_on {
            if cfg.notch_shape == NotchShape::FlushNotch {
                // Match Clean Top Bar height EXACTLY — never protrude below the top bar!
                (bar_h_dip * self.dpi_u).round()
            } else if cfg.notch_theme.is_plus_only() {
                // Fit strictly INSIDE the Clean Top Bar (1px top/bottom inset — zero overflow!)
                ((bar_h_dip - 2.0).max(22.0) * self.dpi_u).round()
            } else {
                // Floating Island nestles centered inside the Clean Top Bar cleanly!
                ((bar_h_dip - 4.0).clamp(20.0, 34.0) * self.dpi_u).round()
            }
        } else if cfg.notch_theme.is_plus_only() {
            // Sculptural luxury watch / optical crystal Compact pill height (~44px matching Nano Banana!)
            44.0 * s
        } else {
            34.0 * s
        };
        if self.snap.clean_top_bar_on && self.snap.top_bar_safe_max_w > 120.0 {
            compact_w = compact_w.min(self.snap.top_bar_safe_max_w * self.dpi_u);
        }

        let sneak_w = (318.0 * s).min(canvas_wf - 24.0 * s);
        let sneak_h = 52.0 * s;

        let hud_kind = self.hud_alert.as_ref().map(|a| a.kind);
        let is_gate_hud = hud_kind == Some(NotchHudKind::AgentGate);
        let wide_hud = matches!(
            hud_kind,
            Some(
                NotchHudKind::Notification
                    | NotchHudKind::AgentEvent
                    | NotchHudKind::NightLightGuard
                    | NotchHudKind::RenderComplete
            )
        );
        let is_power_hud = hud_kind == Some(NotchHudKind::Power);
        let is_meter_hud = matches!(
            hud_kind,
            Some(NotchHudKind::Volume | NotchHudKind::Muted | NotchHudKind::Brightness | NotchHudKind::Power)
        );
        let hud_w = (if is_gate_hud {
            456.0
        } else if wide_hud {
            378.0
        } else if cfg.notch_theme.is_plus_only() && is_power_hud {
            338.0
        } else if cfg.notch_theme.is_plus_only() && is_meter_hud {
            316.0
        } else {
            296.0
        } * s)
            .min(canvas_wf - 16.0 * s);
        let hud_h = (if is_gate_hud {
            58.0
        } else if wide_hud {
            48.0
        } else if cfg.notch_theme.is_plus_only() && is_meter_hud {
            46.0
        } else {
            44.0
        }) * s;

        // Whisper-thin curved matte-black hairline lip (fixes boxy Image #2!)
        let slim_w = 112.0 * s;
        let slim_h = 5.5 * s;

        // Sleeker, calmer Apple-proportioned expanded hub — and authentic low-slung luxury bar
        // (552x198, ~2.79:1) for Edition I flagship skins matching Nano Banana Sheet 1!
        let sleek_luxury_media = matches!(
            cfg.notch_theme,
            NotchTheme::SolarisTourbillon
                | NotchTheme::AetherLiquidPrism
                | NotchTheme::CyberneticOledFlux
                | NotchTheme::CelestialBiolume
        ) && self.active_tab == NotchTab::Media
            && !(self.lyrics_view && cfg.notch_live_lyrics)
            && !self.media_mixer_view;
        let exp_w = (if sleek_luxury_media { 552.0 } else { 488.0 } * s).min(canvas_wf - 16.0 * s);
        let exp_h = if sleek_luxury_media { 198.0 } else { 228.0 } * s;

        let rest_w = lerp(compact_w, slim_w, self.slim_t);
        let rest_h = lerp(compact_h, slim_h, self.slim_t);

        let snk_w = lerp(rest_w, sneak_w, self.sneak_t);
        let snk_h = lerp(rest_h, sneak_h, self.sneak_t);

        let mid_w = lerp(snk_w, hud_w, self.hud_t);
        let mid_h = lerp(snk_h, hud_h, self.hud_t);

        let w = lerp(mid_w, exp_w, self.expand_t).max(slim_w * 0.8);
        let h = lerp(mid_h, exp_h, self.expand_t).max(slim_h);

        let alert_drop_t = self.hud_t.max(self.sneak_t).clamp(0.0, 1.0);
        let drop_below_top_bar = self.snap.clean_top_bar_on && alert_drop_t > 0.04 && self.expand_t < 0.35;
        let is_flush = (cfg.notch_shape == NotchShape::FlushNotch && !drop_below_top_bar)
            || (self.slim_t > 0.5 && self.expand_t < 0.2 && self.sneak_t < 0.2 && self.hud_t < 0.2);
        let top_bar_y = if self.snap.clean_top_bar_on && self.snap.clean_top_bar_floating {
            (5.0 * self.dpi_u).round()
        } else {
            0.0
        };
        let rest_top = if is_flush {
            top_bar_y
        } else if self.snap.clean_top_bar_on {
            // Vertically centered strictly inside the Clean Top Bar so the pill NEVER protrudes below it!
            let bar_h_px = (bar_h_dip * self.dpi_u).round();
            top_bar_y + ((bar_h_px - rest_h) * 0.5).max(0.0).floor()
        } else if cfg.notch_pet_mode != 0 {
            16.0 * s // Extra headroom so the Resting Pixel Pet perches cleanly on the pill roof!
        } else {
            8.0 * s
        };
        let top_y = if is_flush {
            top_bar_y
        } else if self.snap.clean_top_bar_on {
            // Smoothly glide HUD / Sneak-Peek / Expanded pills cleanly BELOW the Clean Top Bar
            // so rich live toasts (AI Agents, Notifications, Volume) are never clipped or hidden!
            let clear_y = top_bar_y + (bar_h_dip + 6.0) * self.dpi_u;
            let drop_amt = self.expand_t.max(alert_drop_t).clamp(0.0, 1.0);
            lerp(rest_top, clear_y, drop_amt)
        } else {
            lerp(rest_top, 10.0 * s, self.expand_t)
        };
        let left = (canvas_wf - w) * 0.5;
        let rect = D2D_RECT_F {
            left,
            top: top_y,
            right: left + w,
            bottom: top_y + h,
        };
        let radius = if is_flush {
            lerp(14.0 * s, 26.0 * s, self.expand_t).min(h * 0.48)
        } else {
            lerp(h * 0.5, 26.0 * s, self.expand_t).min(h * 0.5)
        };
        (rect, radius, is_flush)
    }

    fn render_and_present(&mut self, cfg: &AppConfig) {
        if self.snip_qr_rx.is_some() || self.rec_region_rx.is_some() {
            return;
        }
        // Transient WDA_EXCLUDEFROMCAPTURE: ONLY active while Teleprompter is open with Hide-in-Share ON!
        // Restores WDA_NONE immediately everywhere else so normal Notch screenshots & recordings stay 100% visible.
        let want_excl = self.expand_t > 0.20
            && self.active_tab == NotchTab::Tools
            && self.tools_subview == ToolsSubView::Teleprompter
            && cfg.notch_teleprompter_hide_share;
        if want_excl != self.capture_excluded_applied && !self.hwnd.0.is_null() {
            self.capture_excluded_applied = want_excl;
            unsafe {
                let _ = SetWindowDisplayAffinity(
                    self.hwnd,
                    if want_excl { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE },
                );
            }
        }

        let s = self.effective_scale(cfg);
        self.ensure_text_formats(s);
        let (pill_r, pill_rad, is_flush) = self.compute_pill_rect(cfg);
        self.current_pill_rect = pill_r;
        self.hit_rects.clear();

        let (Some(d2d), Some(rt), Some((mem_dc, dib_w, dib_h))) = (
            self.d2d.clone(),
            self.dc_rt.clone(),
            self.dib.as_ref().map(|d| (d.mem_dc, d.w, d.h)),
        ) else {
            return;
        };

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: dib_w,
            bottom: dib_h,
        };
        let margin = (20.0 * s).ceil() as i32;
        let has_live_bubble = self.compute_secondary_live_activity().is_some()
            && self.expand_t < 0.08
            && self.slim_t < 0.55
            && self.hud_t < 0.08
            && self.sneak_t < 0.08
            && !self.game_slim_strip_active
            && !self.eyedropper_active
            && !self.snap.clean_top_bar_on;
        let bubble_extra = if has_live_bubble { (44.0 * s).ceil() as i32 } else { 0 };
        let cur_rc = RECT {
            left: (pill_r.left.floor() as i32 - margin).clamp(0, dib_w),
            top: (pill_r.top.floor() as i32 - margin).clamp(0, dib_h),
            right: (pill_r.right.ceil() as i32 + margin + bubble_extra).clamp(0, dib_w),
            bottom: (pill_r.bottom.ceil() as i32 + margin).clamp(0, dib_h),
        };
        let steady_same_rect = false;
        self.prev_dirty_rc = Some(cur_rc);
        self.live_bubble_rect = None;

        unsafe {
            // BindDC ONLY ONCE per DIB allocation/resize; auto-recover if D2D target was lost!
            if !self.dib_bound {
                if rt.BindDC(mem_dc, &bind_rc).is_err() {
                    crate::notch_plus_skins::evict_plus_skin_rt(&rt);
                    self.dc_rt = None;
                    self.cover_bmp = None;
                    self.snip_preview_bmp = None;
                    self.refract_bmp = None;
                    self.shelf_thumbs.clear();
                    self.dib_bound = false;
                    self.prev_dirty_rc = None;
                    self.dirty = true;
                    return;
                }
                self.dib_bound = true;
            }
            rt.BeginDraw();
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            // When stationary in compact mode, clip tightly for max speed; during ANY morph/collapse,
            // clear the ENTIRE DIB cleanly so zero ghost pixels can EVER remain outside the pill!
            if steady_same_rect {
                let clip_f = D2D_RECT_F {
                    left: cur_rc.left as f32,
                    top: cur_rc.top as f32,
                    right: cur_rc.right as f32,
                    bottom: cur_rc.bottom as f32,
                };
                rt.PushAxisAlignedClip(&clip_f, windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED);
            }
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let accent = resolve_notch_accent(
                cfg,
                &self.snap.palette,
                self.cover_accent_rgb,
                self.snap.media.is_playing,
            );
            let bass = (self.smooth_bands[0] + self.smooth_bands[1] + self.smooth_bands[2]) / 3.0;
            let dragging_over = self
                .drop_queue
                .try_borrow()
                .map(|q| q.dragging_over)
                .unwrap_or(false);

            if self.game_slim_strip_active {
                if cfg.notch_theme.is_plus_only() {
                    self.skin_anim.hud_blend = 1.0;
                    self.skin_anim.hud_kind = 4.0;
                    self.skin_anim.hud_progress = (self.snap.gpu_pct / 100.0).clamp(0.0, 1.0);
                    self.skin_anim.hud_split_x = 0.0;
                    draw_notch_shell_with_backdrop(
                        &d2d,
                        &rt,
                        pill_r,
                        pill_rad,
                        false,
                        s,
                        cfg.notch_theme,
                        accent,
                        None,
                        &self.snap.palette,
                        cfg.notch_match_wallpaper,
                        self.aurora_phase,
                        bass,
                        false,
                        false,
                        false,
                        None,
                        (dib_w as f32, dib_h as f32),
                        cfg.notch_liquid_refraction,
                        Some(&self.skin_anim),
                    );
                    let clk = format_local_clock(true);
                    let _ = draw_plus_slim_telemetry(
                        &d2d,
                        &rt,
                        pill_r,
                        s,
                        cfg.notch_theme,
                        self.snap.cpu_pct,
                        self.snap.gpu_pct,
                        self.snap.ram_pct,
                        self.snap.temp_c,
                        &clk,
                        self.tf_badge.as_ref(),
                        self.aurora_phase,
                    );
                } else {
                    self.draw_game_slim_telemetry(&rt, pill_r, s, accent);
                }
            } else if self.eyedropper_active {
                draw_notch_shell(
                    &d2d,
                    &rt,
                    pill_r,
                    pill_rad,
                    false,
                    s,
                    NotchTheme::ObsidianStudio,
                    self.eyedropper_rgb,
                    &self.snap.palette,
                    false,
                    self.aurora_phase,
                    0.4,
                    true,
                    false,
                    false,
                );
                self.draw_eyedropper_loupe(&rt, pill_r, s);
            } else {
                let is_slim_now = self.slim_t > 0.65 && self.expand_t < 0.08 && self.hud_t < 0.08 && self.sneak_t < 0.08;
                let merged_in_top_bar = self.snap.clean_top_bar_on
                    && is_flush
                    && self.expand_t < 0.06
                    && self.hud_t < 0.04
                    && self.sneak_t < 0.04
                    && !dragging_over
                    && !is_slim_now;
                let refract_ref = if (cfg.notch_theme == NotchTheme::LiquidGlass
                    || plus_uses_live_refraction(cfg.notch_theme))
                    && cfg.notch_liquid_refraction
                {
                    self.refract_bmp.as_ref()
                } else {
                    None
                };
                self.skin_anim.is_media_tab = self.active_tab == NotchTab::Media
                    && !(self.lyrics_view && cfg.notch_live_lyrics)
                    && !self.media_mixer_view;
                self.skin_anim.bands = self.smooth_bands;
                // Drive clean GPU HUD Viewport Chassis whenever a transient HUD alert, Sneak-Peek,
                // compact live text overlay, or Fullscreen Slim Telemetry strip is active on Plus skins!
                let active_compact_live = self.expand_t < 0.35
                    && self.slim_t < 0.50
                    && (self.recorder.is_recording()
                        || self.recorder.is_finalizing()
                        || self.render_watcher.active.is_some()
                        || self.agent_session.is_some()
                        || self.snap.media.is_playing
                        || self.active_download.is_some()
                        || self.snap.pomo_running
                        || (self.shelf_flash_until.is_some() && !self.shelf_items.is_empty()));
                let hud_alert_kind = self.hud_alert.as_ref().map(|a| a.kind);
                let is_gate_now = hud_alert_kind == Some(NotchHudKind::AgentGate) && self.hud_t > 0.05;
                let hud_blend_raw = if self.expand_t > 0.35 {
                    0.0
                } else if self.hud_t > 0.02 {
                    self.hud_t.clamp(0.0, 1.0)
                } else if self.sneak_t > 0.02 {
                    self.sneak_t.clamp(0.0, 1.0)
                } else if active_compact_live {
                    1.0
                } else {
                    0.0
                };
                self.skin_anim.hud_blend = hud_blend_raw;
                self.skin_anim.hud_kind = if self.hud_t > 0.02 {
                    if matches!(
                        hud_alert_kind,
                        Some(NotchHudKind::Volume | NotchHudKind::Muted | NotchHudKind::Brightness | NotchHudKind::Power)
                    ) {
                        1.0
                    } else {
                        0.0
                    }
                } else if self.sneak_t > 0.02 {
                    2.0
                } else if self.recorder.is_recording() || self.snap.pomo_running {
                    3.0
                } else {
                    0.0
                };
                self.skin_anim.hud_progress = if self.hud_progress_inited {
                    self.hud_progress_display.clamp(0.0, 1.0)
                } else {
                    self.hud_alert.as_ref().and_then(|a| a.progress).unwrap_or(0.0).clamp(0.0, 1.0)
                };
                let compact_bar_tight = (pill_r.bottom - pill_r.top) < 34.0 * s;
                let has_left_bay_live = self.hud_t > 0.02
                    || self.sneak_t > 0.02
                    || (active_compact_live && !self.snap.media.is_playing && !compact_bar_tight);
                self.skin_anim.hud_split_x = if has_left_bay_live {
                    plus_hud_split_x(cfg.notch_theme, is_gate_now, false)
                } else {
                    0.0
                };
                let accent_override = if cfg.notch_custom_accent_rgb.is_some() || cfg.notch_match_wallpaper {
                    Some(accent)
                } else {
                    None
                };
                draw_notch_shell_with_backdrop(
                    &d2d,
                    &rt,
                    pill_r,
                    pill_rad,
                    is_flush,
                    s,
                    cfg.notch_theme,
                    accent,
                    accent_override,
                    &self.snap.palette,
                    cfg.notch_match_wallpaper,
                    self.aurora_phase,
                    bass,
                    dragging_over,
                    is_slim_now,
                    merged_in_top_bar,
                    refract_ref,
                    (dib_w as f32, dib_h as f32),
                    cfg.notch_liquid_refraction,
                    Some(&self.skin_anim),
                );

                // Detachable Live Satellite Bubble beside the closed pill when 2+ live activities run!
                if has_live_bubble {
                    if let Some((b_icon, b_tab, b_col, b_prog)) = self.compute_secondary_live_activity() {
                        let b_sz = (pill_r.bottom - pill_r.top).clamp(26.0 * s, 32.0 * s);
                        let b_l = pill_r.right + 7.0 * s;
                        let b_t = (pill_r.top + pill_r.bottom - b_sz) * 0.5;
                        let b_r = D2D_RECT_F {
                            left: b_l,
                            top: b_t,
                            right: b_l + b_sz,
                            bottom: b_t + b_sz,
                        };
                        if b_r.right <= dib_w as f32 - 4.0 * s {
                            draw_notch_shell(
                                &d2d,
                                &rt,
                                b_r,
                                b_sz * 0.5,
                                false,
                                s,
                                cfg.notch_theme,
                                b_col,
                                &self.snap.palette,
                                cfg.notch_match_wallpaper,
                                self.aurora_phase,
                                bass,
                                false,
                                false,
                                false,
                            );
                            let bcx = (b_r.left + b_r.right) * 0.5;
                            let bcy = (b_r.top + b_r.bottom) * 0.5;
                            if let Ok(br_b) = rt.CreateSolidColorBrush(&rgba(b_col.0, b_col.1, b_col.2, 0.96), None) {
                                draw_vec_icon(&rt, b_icon, bcx, bcy, 5.4 * s, &br_b, s);
                                if let Some(p) = b_prog {
                                    let p_cl = p.clamp(0.05, 1.0);
                                    let r_arc = b_sz * 0.5 - 2.2 * s;
                                    let segs = ((p_cl * 20.0).ceil() as usize).max(2);
                                    let mut prev = pt2(bcx, bcy - r_arc);
                                    for k in 1..=segs {
                                        let ang = -std::f32::consts::FRAC_PI_2 + (k as f32 / 20.0) * std::f32::consts::TAU;
                                        let cur = pt2(bcx + r_arc * ang.cos(), bcy + r_arc * ang.sin());
                                        rt.DrawLine(prev, cur, &br_b, 1.8 * s, None);
                                        prev = cur;
                                    }
                                }
                            }
                            self.live_bubble_rect = Some(b_r);
                            self.live_bubble_target_tab = b_tab;
                            self.hit_rects.push(NotchHitRect { zone: NotchHit::LiveBubble, rect: b_r });
                        }
                    }
                }

                // Hero-morphing album art: smoothly interpolates from compact ear to expanded Now card!
                // NEVER draw over the full-card Lyrics View!
                let hero_art_active = self.snap.media.is_playing
                    && !self.recorder.is_recording()
                    && !self.recorder.is_finalizing()
                    && self.render_watcher.active.is_none()
                    && self.active_tab == NotchTab::Media
                    && !(self.lyrics_view && cfg.notch_live_lyrics)
                    && !self.media_mixer_view
                    && self.hud_t < 0.15
                    && self.slim_t < 0.55;

                // Strict inner-pill clip so NO expanded/compact control can EVER bleed outside the
                // animated pill silhouette during spring expand/collapse!
                let content_clip = D2D_RECT_F {
                    left: (pill_r.left + 2.0 * s).min(pill_r.right),
                    top: (pill_r.top + if is_flush { 0.0 } else { 2.0 * s }).min(pill_r.bottom),
                    right: (pill_r.right - 2.0 * s).max(pill_r.left),
                    bottom: (pill_r.bottom - 2.0 * s).max(pill_r.top),
                };
                rt.PushAxisAlignedClip(&content_clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

                if self.expand_t > 0.52 {
                    let content_alpha = ((self.expand_t - 0.52) / 0.44).clamp(0.0, 1.0);
                    self.draw_expanded_content(
                        &rt,
                        pill_r,
                        s,
                        cfg,
                        accent,
                        content_alpha,
                        dragging_over,
                        hero_art_active,
                    );
                } else if self.slim_t < 0.65 {
                    let compact_alpha = (1.0 - self.expand_t * 2.2).clamp(0.0, 1.0)
                        * (1.0 - self.slim_t * 1.4).clamp(0.0, 1.0);
                    if compact_alpha > 0.02 {
                        if let Some(alert) = self.hud_alert.clone() {
                            if self.hud_t > 0.15 {
                                self.draw_hud_alert_content(
                                    &d2d,
                                    &rt,
                                    pill_r,
                                    s,
                                    cfg,
                                    accent_override,
                                    &alert,
                                    compact_alpha * self.hud_t,
                                );
                            } else {
                                self.draw_compact_content(
                                    &rt,
                                    pill_r,
                                    s,
                                    cfg,
                                    accent,
                                    compact_alpha,
                                    hero_art_active,
                                );
                            }
                        } else if self.sneak_t > 0.20 {
                            self.draw_sneak_peek_content(
                                &d2d,
                                &rt,
                                pill_r,
                                s,
                                cfg,
                                accent,
                                compact_alpha * self.sneak_t,
                            );
                        } else {
                            self.draw_compact_content(
                                &rt,
                                pill_r,
                                s,
                                cfg,
                                accent,
                                compact_alpha,
                                hero_art_active,
                            );
                        }
                    }
                }

                // Draw the continuously hero-morphed Album Art on top during morph & expanded Now
                if hero_art_active {
                    let compact_h_now = (pill_r.bottom - pill_r.top).min(36.0 * s);
                    let compact_sz = (compact_h_now - 10.0 * s).clamp(16.0 * s, 22.0 * s);
                    let compact_l = pill_r.left + 13.0 * s;
                    let compact_t = pill_r.top + (compact_h_now - compact_sz) * 0.5;
                    let has_thick_bezel = matches!(
                        cfg.notch_theme,
                        NotchTheme::HorologyTitanium
                            | NotchTheme::ChronoLcd
                            | NotchTheme::KineticAurora
                            | NotchTheme::ChromaLiquidMetal
                    ) || plus_has_thick_bezel(cfg.notch_theme);
                    let is_media_bay = self.active_tab == NotchTab::Media
                        && !(self.lyrics_view && cfg.notch_live_lyrics)
                        && !self.media_mixer_view;
                    let (left_extra, _) = plus_expanded_content_insets_for_tab(cfg.notch_theme, is_media_bay, s);
                    let (media_extra_l, exp_box) = plus_expanded_media_layout(cfg.notch_theme, s);
                    let exp_sz = exp_box * self.art_play_scale;
                    let exp_pad = (exp_box - exp_sz) * 0.5;
                    let exp_l = pill_r.left
                        + if has_thick_bezel { 20.0 * s } else { 18.0 * s }
                        + left_extra
                        + media_extra_l
                        + exp_pad;
                    let sleek_bar = (pill_r.bottom - pill_r.top) <= 206.0 * s && is_media_bay;
                    let is_framed_e1 = matches!(
                        cfg.notch_theme,
                        NotchTheme::SolarisTourbillon
                            | NotchTheme::AetherLiquidPrism
                            | NotchTheme::CyberneticOledFlux
                            | NotchTheme::CelestialBiolume
                    );
                    let exp_t = pill_r.top + if sleek_bar { 46.0 * s } else if is_framed_e1 { 54.0 * s } else if has_thick_bezel { 50.0 * s } else { 48.0 * s } + exp_pad;

                    let t = self.expand_t.clamp(0.0, 1.0);
                    let al = lerp(compact_l, exp_l, t);
                    let at = lerp(compact_t, exp_t, t);
                    let asz = lerp(compact_sz, exp_sz, t);
                    let target_arad = if is_framed_e1 { 10.5 * s } else { 16.0 * s };
                    let arad = lerp(5.5 * s, target_arad, t);
                    let art_alpha = if self.snap.media.is_playing { 1.0 } else { 0.80 }
                        * (1.0 - self.slim_t * 1.6).clamp(0.0, 1.0);
                    let art_rect = D2D_RECT_F {
                        left: al,
                        top: at,
                        right: al + asz,
                        bottom: at + asz,
                    };
                    draw_album_art_thumb(
                        &rt,
                        self.cover_bmp.as_ref(),
                        art_rect,
                        arad,
                        accent,
                        art_alpha,
                        self.album_spin,
                    );
                    if cfg.notch_theme.is_plus_only() && t > 0.35 {
                        draw_plus_art_frame(&rt, art_rect, arad, s, cfg.notch_theme, art_alpha * ((t - 0.35) / 0.65).clamp(0.0, 1.0));
                    }
                }
                rt.PopAxisAlignedClip();

                // Optional Resting Pixel Pet perched cleanly on the idle/compact pill roof (Nano Banana Sheet D #04!)
                if cfg.notch_pet_mode != 0
                    && self.expand_t < 0.08
                    && self.slim_t < 0.45
                    && self.hud_t < 0.15
                    && self.sneak_t < 0.15
                    && !self.game_slim_strip_active
                    && !self.eyedropper_active
                    && !self.snap.clean_top_bar_on
                {
                    let pet_alpha = (1.0 - self.expand_t * 10.0).clamp(0.0, 1.0);
                    draw_resting_pixel_pet(
                        &rt,
                        pill_r,
                        is_flush,
                        s,
                        cfg.notch_pet_mode,
                        self.aurora_phase,
                        self.snap.media.is_playing || self.mouse_inside,
                        pet_alpha,
                    );
                }
            }

            if steady_same_rect {
                rt.PopAxisAlignedClip();
            }
            if rt.EndDraw(None, None).is_err() {
                // Full D2DERR_RECREATE_TARGET recovery: recreate render target & bitmaps next tick (never freeze!)
                crate::notch_plus_skins::evict_plus_skin_rt(&rt);
                self.dc_rt = None;
                self.cover_bmp = None;
                self.snip_preview_bmp = None;
                self.refract_bmp = None;
                self.shelf_thumbs.clear();
                self.dib_bound = false;
                self.prev_dirty_rc = None;
                self.dirty = true;
                return;
            }

            if !self.hwnd.0.is_null() {
                let dst_pt = POINT {
                    x: self.canvas_x,
                    y: self.canvas_y,
                };
                let src_pt = POINT { x: 0, y: 0 };
                let sz = SIZE {
                    cx: dib_w,
                    cy: dib_h,
                };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                // Always present full layered surface (0.15ms on 580x304) — eliminates DWM partial-rect freeze bugs!
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    None,
                    Some(&dst_pt),
                    Some(&sz),
                    Some(mem_dc),
                    Some(&src_pt),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );

                if !self.window_shown {
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOPMOST),
                        self.canvas_x,
                        self.canvas_y,
                        self.canvas_w,
                        self.canvas_h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    for &(mhw, mx, my) in &self.secondary_mirrors {
                        if !mhw.0.is_null() {
                            let _ = SetWindowPos(
                                mhw,
                                Some(HWND_TOPMOST),
                                mx,
                                my,
                                self.canvas_w,
                                self.canvas_h,
                                SWP_NOACTIVATE | SWP_SHOWWINDOW,
                            );
                        }
                    }
                    self.window_shown = true;
                }
                // Multi-Monitor All Displays Mirror (zero duplicate D2D rendering!)
                for &(mhw, mx, my) in &self.secondary_mirrors {
                    let mdst = POINT { x: mx, y: my };
                    let _ = UpdateLayeredWindow(
                        mhw,
                        None,
                        Some(&mdst),
                        Some(&sz),
                        Some(mem_dc),
                        Some(&src_pt),
                        COLORREF(0),
                        Some(&blend),
                        ULW_ALPHA,
                    );
                }
            }
        }
    }

    /// Returns a secondary live activity `(icon, jump_tab, accent_rgb, optional_progress)` for the
    /// detached Live Bubble beside the closed pill when 2+ live activities are running at once!
    fn compute_secondary_live_activity(&self) -> Option<(VecIcon, NotchTab, (u8, u8, u8), Option<f32>)> {
        let mut acts: Vec<(VecIcon, NotchTab, (u8, u8, u8), Option<f32>)> = Vec::new();
        if self.snap.media.is_playing {
            let dur = self.snap.timeline.duration_secs;
            let p = if dur > 0.5 {
                Some((self.snap.timeline.live_position_secs(true) / dur).clamp(0.0, 1.0))
            } else {
                None
            };
            acts.push((VecIcon::MusicNote, NotchTab::Media, self.cover_accent_rgb, p));
        }
        if self.active_download.is_some() {
            acts.push((VecIcon::Download, NotchTab::Shelf, (104, 206, 255), None));
        }
        if self.snap.pomo_running {
            let total = self.snap.pomo_total_secs.max(60) as f32;
            let prog = (1.0 - self.snap.pomo_rem_secs as f32 / total).clamp(0.05, 1.0);
            acts.push((VecIcon::Clock, NotchTab::Tools, (245, 176, 76), Some(prog)));
        }
        if self.reminders.next_active().is_some() {
            acts.push((VecIcon::CalendarIcon, NotchTab::Calendar, (248, 198, 92), None));
        }
        if acts.len() >= 2 {
            Some(acts[1])
        } else {
            None
        }
    }

    /// Nano Banana Concept 01: Obsidian Hardware Strip — 100% real hardware telemetry (CPU · GPU · Temp · RAM · Clock)
    /// with color-coded horizontal micro-load bars, subtle satin glass top sheen, and zero fake timer FPS zigzags!
    fn draw_game_slim_telemetry(
        &self,
        rt: &ID2D1DCRenderTarget,
        r: D2D_RECT_F,
        s: f32,
        _accent: (u8, u8, u8),
    ) {
        let h = (r.bottom - r.top).max(18.0 * s);
        let rad = h * 0.5;
        let cy = (r.top + r.bottom) * 0.5;
        let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad };

        let temp_c = self.snap.temp_c;
        let dot_col = if temp_c >= 88.0 {
            rgba(255, 86, 78, 1.0)
        } else if temp_c >= 76.0 {
            rgba(248, 186, 74, 1.0)
        } else {
            rgba(68, 224, 146, 1.0)
        };
        let dot_glow = if temp_c >= 88.0 {
            rgba(255, 86, 78, 0.24)
        } else if temp_c >= 76.0 {
            rgba(248, 186, 74, 0.24)
        } else {
            rgba(68, 224, 146, 0.24)
        };
        let cpu_frac = (self.snap.cpu_pct / 100.0).clamp(0.06, 1.0);
        let gpu_frac = (self.snap.gpu_pct / 100.0).clamp(0.06, 1.0);
        let cpu_bar_col = if self.snap.cpu_pct >= 88.0 {
            rgba(255, 92, 82, 0.94)
        } else if self.snap.cpu_pct >= 70.0 {
            rgba(248, 188, 76, 0.94)
        } else {
            rgba(226, 232, 244, 0.88)
        };
        let gpu_bar_col = if temp_c >= 84.0 || self.snap.gpu_pct >= 92.0 {
            rgba(255, 102, 82, 0.95)
        } else {
            rgba(245, 174, 78, 0.94)
        };

        if let (
            Ok(br_bg),
            Ok(br_sheen),
            Ok(br_rim_out),
            Ok(br_rim_in),
            Ok(br_div),
            Ok(br_lbl),
            Ok(br_val),
            Ok(br_temp),
            Ok(br_trk),
            Ok(br_cpu_fill),
            Ok(br_gpu_fill),
            Ok(br_dot),
            Ok(br_glow),
        ) = unsafe {
            (
                rt.CreateSolidColorBrush(&rgba(10, 12, 18, 0.92), None),
                rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.055), None),
                rt.CreateSolidColorBrush(&rgba(224, 232, 248, 0.26), None),
                rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.09), None),
                rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.14), None),
                rt.CreateSolidColorBrush(&rgba(156, 168, 190, 0.84), None),
                rt.CreateSolidColorBrush(&rgba(246, 248, 255, 0.97), None),
                rt.CreateSolidColorBrush(&rgba(246, 182, 88, 0.96), None),
                rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.14), None),
                rt.CreateSolidColorBrush(&cpu_bar_col, None),
                rt.CreateSolidColorBrush(&gpu_bar_col, None),
                rt.CreateSolidColorBrush(&dot_col, None),
                rt.CreateSolidColorBrush(&dot_glow, None),
            )
        } {
            unsafe {
                // Satin Obsidian capsule + subtle upper crystal highlight + machined hairline double rim
                rt.FillRoundedRectangle(&rr, &br_bg);
                let sheen_r = D2D_RECT_F {
                    left: r.left + 8.0 * s,
                    top: r.top + 1.2 * s,
                    right: r.right - 8.0 * s,
                    bottom: r.top + h * 0.44,
                };
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: sheen_r, radiusX: h * 0.25, radiusY: h * 0.25 },
                    &br_sheen,
                );
                rt.DrawRoundedRectangle(&rr, &br_rim_out, 1.0 * s, None);
                let inner_r = D2D_RECT_F {
                    left: r.left + 1.5 * s,
                    top: r.top + 1.5 * s,
                    right: r.right - 1.5 * s,
                    bottom: r.bottom - 1.5 * s,
                };
                rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: inner_r, radiusX: (rad - 1.5 * s).max(2.0), radiusY: (rad - 1.5 * s).max(2.0) },
                    &br_rim_in,
                    0.6 * s,
                    None,
                );

                // Glowing live emerald/thermal status dot
                let dot_x = r.left + 14.0 * s;
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dot_x, cy), radiusX: 5.4 * s, radiusY: 5.4 * s }, &br_glow);
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dot_x, cy), radiusX: 2.9 * s, radiusY: 2.9 * s }, &br_dot);
            }

            let draw_micro_bar = |x0: f32, x1: f32, frac: f32, br_fill: &ID2D1SolidColorBrush| {
                let bh = 3.8 * s;
                let trk = D2D_RECT_F { left: x0, top: cy - bh * 0.5, right: x1, bottom: cy + bh * 0.5 };
                let fw = ((x1 - x0) * frac.clamp(0.06, 1.0)).max(bh);
                let fil = D2D_RECT_F { left: x0, top: cy - bh * 0.5, right: (x0 + fw).min(x1), bottom: cy + bh * 0.5 };
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: trk, radiusX: bh * 0.5, radiusY: bh * 0.5 }, &br_trk);
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: fil, radiusX: bh * 0.5, radiusY: bh * 0.5 }, br_fill);
                }
            };
            let draw_div = |dx: f32| {
                unsafe {
                    rt.DrawLine(pt2(dx, cy - 5.5 * s), pt2(dx, cy + 5.5 * s), &br_div, 0.85 * s, None);
                }
            };

            let w_tot = (r.right - r.left).max(260.0 * s);
            let u = w_tot / 368.0; // Proportional layout so every column aligns symmetrically at any scale

            if let Some(ref tf) = self.tf_badge {
                // Segment 1: CPU {pct}% [micro-bar]
                let cpu_lbl_r = D2D_RECT_F { left: r.left + 22.0 * u, top: r.top, right: r.left + 49.0 * u, bottom: r.bottom };
                let cpu_val_r = D2D_RECT_F { left: r.left + 47.0 * u, top: r.top, right: r.left + 78.0 * u, bottom: r.bottom };
                draw_d2d_text(rt, "CPU", tf, cpu_lbl_r, &br_lbl);
                draw_d2d_text(rt, &format!("{}%", self.snap.cpu_pct.round() as i32), tf, cpu_val_r, &br_val);
                draw_micro_bar(r.left + 80.0 * u, r.left + 108.0 * u, cpu_frac, &br_cpu_fill);

                draw_div(r.left + 115.0 * u);

                // Segment 2: GPU {pct}% · {temp}°C [amber micro-bar]
                let gpu_lbl_r = D2D_RECT_F { left: r.left + 121.0 * u, top: r.top, right: r.left + 148.0 * u, bottom: r.bottom };
                let gpu_val_r = D2D_RECT_F { left: r.left + 146.0 * u, top: r.top, right: r.left + 177.0 * u, bottom: r.bottom };
                draw_d2d_text(rt, "GPU", tf, gpu_lbl_r, &br_lbl);
                draw_d2d_text(rt, &format!("{}%", self.snap.gpu_pct.round() as i32), tf, gpu_val_r, &br_val);
                if temp_c > 1.0 {
                    let tmp_r = D2D_RECT_F { left: r.left + 177.0 * u, top: r.top, right: r.left + 214.0 * u, bottom: r.bottom };
                    draw_d2d_text(rt, &format!("{}°C", temp_c.round() as i32), tf, tmp_r, &br_temp);
                    draw_micro_bar(r.left + 216.0 * u, r.left + 244.0 * u, gpu_frac, &br_gpu_fill);
                } else {
                    draw_micro_bar(r.left + 182.0 * u, r.left + 240.0 * u, gpu_frac, &br_gpu_fill);
                }

                draw_div(r.left + 251.0 * u);

                // Segment 3: RAM {pct}%
                let ram_lbl_r = D2D_RECT_F { left: r.left + 256.0 * u, top: r.top, right: r.left + 284.0 * u, bottom: r.bottom };
                let ram_val_r = D2D_RECT_F { left: r.left + 282.0 * u, top: r.top, right: r.left + 313.0 * u, bottom: r.bottom };
                draw_d2d_text(rt, "RAM", tf, ram_lbl_r, &br_lbl);
                draw_d2d_text(rt, &format!("{}%", self.snap.ram_pct.round() as i32), tf, ram_val_r, &br_val);

                draw_div(r.left + 318.0 * u);

                // Segment 4: Quiet dimmed 24h clock
                let clk_r = D2D_RECT_F { left: r.left + 321.0 * u, top: r.top, right: r.right - 7.0 * u, bottom: r.bottom };
                draw_d2d_text(rt, &format_local_clock(true), tf, clk_r, &br_lbl);
            }
        }
    }

    fn draw_eyedropper_loupe(&self, rt: &ID2D1DCRenderTarget, r: D2D_RECT_F, s: f32) {
        let (cr, cg, cb) = self.eyedropper_rgb;
        let hex = format!("#{:02X}{:02X}{:02X}", cr, cg, cb);
        let rgb_s = format!("rgb({}, {}, {})", cr, cg, cb);
        let cy = (r.top + r.bottom) * 0.5;
        if let (Ok(br_sw), Ok(br_rim), Ok(br_txt), Ok(br_sub)) = unsafe {
            (
                rt.CreateSolidColorBrush(&rgba(cr, cg, cb, 1.0), None),
                rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.85), None),
                rt.CreateSolidColorBrush(&rgba(248, 250, 255, 0.98), None),
                rt.CreateSolidColorBrush(&rgba(176, 188, 210, 0.92), None),
            )
        } {
            let sw_r = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: r.left + 14.0 * s,
                    top: cy - 13.0 * s,
                    right: r.left + 40.0 * s,
                    bottom: cy + 13.0 * s,
                },
                radiusX: 7.0 * s,
                radiusY: 7.0 * s,
            };
            unsafe {
                rt.FillRoundedRectangle(&sw_r, &br_sw);
                rt.DrawRoundedRectangle(&sw_r, &br_rim, 1.4 * s, None);
            }
            if let Some(ref tf) = self.tf_title {
                draw_d2d_text(
                    rt,
                    &hex,
                    tf,
                    D2D_RECT_F {
                        left: r.left + 48.0 * s,
                        top: r.top + 4.0 * s,
                        right: r.left + 140.0 * s,
                        bottom: cy + 3.0 * s,
                    },
                    &br_txt,
                );
            }
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(
                    rt,
                    &rgb_s,
                    tf,
                    D2D_RECT_F {
                        left: r.left + 48.0 * s,
                        top: cy + 1.0 * s,
                        right: r.left + 170.0 * s,
                        bottom: r.bottom - 4.0 * s,
                    },
                    &br_sub,
                );
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(
                    rt,
                    &tr("Click to Copy • Esc Cancel"),
                    tf,
                    D2D_RECT_F {
                        left: r.left + 162.0 * s,
                        top: r.top,
                        right: r.right - 12.0 * s,
                        bottom: r.bottom,
                    },
                    &br_sub,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sneak_peek_content(
        &self,
        d2d: &ID2D1Factory,
        rt: &ID2D1DCRenderTarget,
        r: D2D_RECT_F,
        s: f32,
        cfg: &AppConfig,
        accent: (u8, u8, u8),
        alpha: f32,
    ) {
        if cfg.notch_theme.is_plus_only()
            && draw_plus_sneak_peek_hud(
                d2d,
                rt,
                r,
                s,
                cfg.notch_theme,
                self.cover_bmp.as_ref(),
                &self.snap.media.title,
                &self.snap.media.artist,
                &self.smooth_bands,
                &self.skin_anim,
                self.tf_sub.as_ref(),
                self.tf_sub_sm.as_ref(),
                alpha,
            )
        {
            return;
        }
        let (txt_col, sub_col, _, _, _) = notch_ink_palette(cfg.notch_theme, alpha);
        let acc_col = rgba(accent.0, accent.1, accent.2, alpha);
        let Ok(br_txt) = (unsafe { rt.CreateSolidColorBrush(&txt_col, None) }) else { return };
        let Ok(br_sub) = (unsafe { rt.CreateSolidColorBrush(&sub_col, None) }) else { return };
        let Ok(br_acc) = (unsafe { rt.CreateSolidColorBrush(&acc_col, None) }) else { return };

        let cy = (r.top + r.bottom) * 0.5;
        let art_sz = 34.0 * s;
        let art_r = D2D_RECT_F {
            left: r.left + 14.0 * s,
            top: cy - art_sz * 0.5,
            right: r.left + 14.0 * s + art_sz,
            bottom: cy + art_sz * 0.5,
        };
        draw_album_art_thumb(rt, self.cover_bmp.as_ref(), art_r, 8.0 * s, accent, alpha, self.album_spin);

        if let Some(ref tf) = self.tf_sub {
            draw_d2d_text(
                rt,
                &self.snap.media.title,
                tf,
                D2D_RECT_F {
                    left: art_r.right + 10.0 * s,
                    top: r.top + 6.0 * s,
                    right: r.right - 56.0 * s,
                    bottom: cy + 2.0 * s,
                },
                &br_txt,
            );
        }
        if let Some(ref tf) = self.tf_sub_sm {
            draw_d2d_text(
                rt,
                &self.snap.media.artist,
                tf,
                D2D_RECT_F {
                    left: art_r.right + 10.0 * s,
                    top: cy + 1.0 * s,
                    right: r.right - 56.0 * s,
                    bottom: r.bottom - 6.0 * s,
                },
                &br_sub,
            );
        }
        draw_compact_eq_bars(rt, r.right - 48.0 * s, cy, 20.0 * s, s, &self.smooth_bands, &br_acc);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_compact_content(
        &mut self,
        rt: &ID2D1DCRenderTarget,
        r: D2D_RECT_F,
        s: f32,
        cfg: &AppConfig,
        accent: (u8, u8, u8),
        alpha: f32,
        skip_hero_art: bool,
    ) {
        self.draw_compact_content_inner(rt, r, s, cfg, accent, alpha, skip_hero_art);
        // Always render live Camera/Mic privacy indicators cleanly inside the compact pill
        // regardless of active Plus skin, media, timer, or idle mode!
        self.draw_privacy_dots(rt, r, s, alpha, cfg.notch_shape);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_compact_content_inner(
        &mut self,
        rt: &ID2D1DCRenderTarget,
        r: D2D_RECT_F,
        s: f32,
        cfg: &AppConfig,
        accent: (u8, u8, u8),
        alpha: f32,
        skip_hero_art: bool,
    ) {
        let (txt_col, sub_col, _, _, _) = notch_ink_palette(cfg.notch_theme, alpha);
        let acc_col = rgba(accent.0, accent.1, accent.2, alpha);

        let Ok(br_txt) = (unsafe { rt.CreateSolidColorBrush(&txt_col, None) }) else { return };
        let Ok(br_sub) = (unsafe { rt.CreateSolidColorBrush(&sub_col, None) }) else { return };
        let Ok(br_acc) = (unsafe { rt.CreateSolidColorBrush(&acc_col, None) }) else { return };

        let cy = (r.top + r.bottom) * 0.5;
        let pad_x = 12.0 * s;
        let cx = (r.left + r.right) * 0.5;

        // Batch 3 Flagship Plus Skins: Bespoke Compact Live States (`REC`, `Exporting`, `AI Agent`,
        // `Focus / Pomodoro`, `Download`, `Drop Shelf`) inside each skin's clean GPU HUD viewport (Kits 01–04!)
        if cfg.notch_theme.is_plus_only() {
            if let Some(ref d2d) = self.d2d {
                if self.recorder.is_recording() || self.recorder.is_finalizing() {
                    let secs = self.recorder.elapsed_secs();
                    let time_txt = format!("{:02}:{:02}", secs / 60, secs % 60);
                    let saved = tr("Saved!");
                    if let Some(stop_opt) = draw_plus_compact_live_hud(
                        d2d,
                        rt,
                        r,
                        s,
                        cfg.notch_theme,
                        PlusCompactLiveKind::Recording {
                            finalizing: self.recorder.is_finalizing(),
                            hovered_stop: self.hovered_hit == NotchHit::CreatorRecStop,
                        },
                        &time_txt,
                        &saved,
                        self.tf_sub.as_ref(),
                        self.tf_sub_sm.as_ref(),
                        self.tf_micro.as_ref(),
                        self.tf_badge.as_ref(),
                        self.aurora_phase,
                        alpha,
                    ) {
                        if let Some(sr) = stop_opt {
                            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorRecStop, rect: sr });
                        }
                        return;
                    }
                } else if let Some(ref exp) = self.render_watcher.active {
                    let pct = (exp.progress_est * 100.0).round().clamp(0.0, 100.0) as u8;
                    let fname_short: String = exp.file_name.chars().take(18).collect();
                    let msg = format!("{} {} · {}%", tr("Exporting"), fname_short, pct);
                    if draw_plus_compact_live_hud(
                        d2d,
                        rt,
                        r,
                        s,
                        cfg.notch_theme,
                        PlusCompactLiveKind::Exporting { progress_pct: pct },
                        &msg,
                        "",
                        self.tf_sub.as_ref(),
                        self.tf_sub_sm.as_ref(),
                        self.tf_micro.as_ref(),
                        self.tf_badge.as_ref(),
                        self.aurora_phase,
                        alpha,
                    )
                    .is_some()
                    {
                        return;
                    }
                } else if let Some(ref sess) = self.agent_session {
                    let el = sess.started_at.elapsed().as_secs();
                    let el_txt = format!("{}:{:02}", el / 60, el % 60);
                    let label_txt = if self.pending_agent_gate.is_some() {
                        format!("{} · {}", sess.agent, tr("Approve?"))
                    } else if !sess.activity.is_empty() {
                        format!("{} · {}", sess.agent, sess.activity)
                    } else if !sess.project.is_empty() {
                        format!("{} · {}", sess.agent, sess.project)
                    } else {
                        sess.agent.clone()
                    };
                    if draw_plus_compact_live_hud(
                        d2d,
                        rt,
                        r,
                        s,
                        cfg.notch_theme,
                        PlusCompactLiveKind::AgentSession {
                            pending_gate: self.pending_agent_gate.is_some(),
                        },
                        &label_txt,
                        &el_txt,
                        self.tf_sub.as_ref(),
                        self.tf_sub_sm.as_ref(),
                        self.tf_micro.as_ref(),
                        self.tf_badge.as_ref(),
                        self.aurora_phase,
                        alpha,
                    )
                    .is_some()
                    {
                        return;
                    }
                } else if !self.snap.media.is_playing {
                    if let Some(ref dl) = self.active_download {
                        let msg = format!(
                            "{} · {}",
                            dl.file_name.chars().take(16).collect::<String>(),
                            format_byte_size(dl.bytes)
                        );
                        if draw_plus_compact_live_hud(
                            d2d,
                            rt,
                            r,
                            s,
                            cfg.notch_theme,
                            PlusCompactLiveKind::Download,
                            &msg,
                            "",
                            self.tf_sub.as_ref(),
                            self.tf_sub_sm.as_ref(),
                            self.tf_micro.as_ref(),
                            self.tf_badge.as_ref(),
                            self.aurora_phase,
                            alpha,
                        )
                        .is_some()
                        {
                            return;
                        }
                    } else if self.snap.pomo_running {
                        let lbl = if self.snap.pomo_break { "Break" } else { "Focus Session" };
                        let mm = self.snap.pomo_rem_secs / 60;
                        let ss = self.snap.pomo_rem_secs % 60;
                        let timer_s = format!("{:02}:{:02}", mm, ss);
                        let total = if self.snap.pomo_break { 300.0 } else { 1500.0 };
                        let pct = ((self.snap.pomo_rem_secs as f32 / total) * 100.0).clamp(5.0, 100.0) as u8;
                        if draw_plus_compact_live_hud(
                            d2d,
                            rt,
                            r,
                            s,
                            cfg.notch_theme,
                            PlusCompactLiveKind::FocusTimer {
                                is_break: self.snap.pomo_break,
                                progress: pct,
                            },
                            lbl,
                            &timer_s,
                            self.tf_sub.as_ref(),
                            self.tf_sub_sm.as_ref(),
                            self.tf_micro.as_ref(),
                            self.tf_badge.as_ref(),
                            self.aurora_phase,
                            alpha,
                        )
                        .is_some()
                        {
                            return;
                        }
                    } else if self.shelf_flash_until.is_some() && !self.shelf_items.is_empty() {
                        let msg = format!("{} · {}", tr("Drop Shelf"), self.shelf_items.len());
                        if draw_plus_compact_live_hud(
                            d2d,
                            rt,
                            r,
                            s,
                            cfg.notch_theme,
                            PlusCompactLiveKind::ShelfFlash,
                            &msg,
                            "",
                            self.tf_sub.as_ref(),
                            self.tf_sub_sm.as_ref(),
                            self.tf_micro.as_ref(),
                            self.tf_badge.as_ref(),
                            self.aurora_phase,
                            alpha,
                        )
                        .is_some()
                        {
                            return;
                        }
                    }
                }
            }
        }

        // Nano Banana Sheet C #03: Live Screen Recorder Compact Pill (`● REC  01:24  |||  [■]`)
        if self.recorder.is_recording() || self.recorder.is_finalizing() {
            let pulse = 0.55 + 0.45 * (self.aurora_phase * 2.2).sin();
            if let (Ok(br_red), Ok(br_glow), Ok(br_btn_bg)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&rgba(255, 62, 58, alpha), None),
                    rt.CreateSolidColorBrush(&rgba(255, 62, 58, alpha * 0.32 * pulse), None),
                    rt.CreateSolidColorBrush(
                        &if self.hovered_hit == NotchHit::CreatorRecStop {
                            rgba(255, 62, 58, alpha * 0.34)
                        } else {
                            rgba(255, 62, 58, alpha * 0.18)
                        },
                        None,
                    ),
                )
            } {
                // Pulsing crimson recording LED
                let dot_x = r.left + pad_x + 6.0 * s;
                unsafe {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dot_x, cy), radiusX: 6.5 * s, radiusY: 6.5 * s }, &br_glow);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dot_x, cy), radiusX: 3.6 * s, radiusY: 3.6 * s }, &br_red);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(
                        rt,
                        "REC",
                        tf,
                        D2D_RECT_F { left: dot_x + 7.0 * s, top: r.top, right: dot_x + 38.0 * s, bottom: r.bottom },
                        &br_red,
                    );
                }
                let secs = self.recorder.elapsed_secs();
                let time_txt = if self.recorder.is_finalizing() {
                    tr("Saved!").into_owned()
                } else {
                    format!("{:02}:{:02}", secs / 60, secs % 60)
                };
                if let Some(ref tf) = self.tf_micro {
                    draw_d2d_text(
                        rt,
                        &time_txt,
                        tf,
                        D2D_RECT_F { left: dot_x + 38.0 * s, top: r.top, right: r.right - pad_x - 48.0 * s, bottom: r.bottom },
                        &br_txt,
                    );
                }
                // Mini subtle 4-bar waveform pulse beside Stop button
                let wf_x = r.right - pad_x - 46.0 * s;
                for i in 0..4 {
                    let lv = ((self.aurora_phase * 2.4 + i as f32 * 1.1).sin() * 0.5 + 0.5).clamp(0.25, 1.0);
                    let bh = 10.5 * s * lv;
                    let bx = wf_x + i as f32 * 4.0 * s;
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bx, top: cy - bh * 0.5, right: bx + 2.0 * s, bottom: cy + bh * 0.5 },
                                radiusX: 1.0 * s,
                                radiusY: 1.0 * s,
                            },
                            &br_sub,
                        );
                    }
                }
                // Clickable crimson Stop Square [■] right on the compact pill!
                let stop_sz = 20.0 * s;
                let stop_r = D2D_RECT_F {
                    left: r.right - pad_x - stop_sz,
                    top: cy - stop_sz * 0.5,
                    right: r.right - pad_x,
                    bottom: cy + stop_sz * 0.5,
                };
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: stop_r, radiusX: 6.5 * s, radiusY: 6.5 * s }, &br_btn_bg);
                    let sq = 4.2 * s;
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: (stop_r.left + stop_r.right) * 0.5 - sq, top: cy - sq, right: (stop_r.left + stop_r.right) * 0.5 + sq, bottom: cy + sq },
                            radiusX: 1.6 * s,
                            radiusY: 1.6 * s,
                        },
                        &br_red,
                    );
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorRecStop, rect: stop_r });
            }
            return;
        }

        // v2.2.9 Live Quick Voice Memo Compact Pill (`● MEMO  00:14  ||||  [■]`)
        if self.voice_memo.is_recording() {
            let pulse = 0.55 + 0.45 * (self.aurora_phase * 2.5).sin();
            if let (Ok(br_amb), Ok(br_glow), Ok(br_btn_bg)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&rgba(255, 138, 62, alpha), None),
                    rt.CreateSolidColorBrush(&rgba(255, 138, 62, alpha * 0.34 * pulse), None),
                    rt.CreateSolidColorBrush(
                        &if self.hovered_hit == NotchHit::CreatorVoiceMemoStop {
                            rgba(255, 86, 72, alpha * 0.36)
                        } else {
                            rgba(255, 86, 72, alpha * 0.20)
                        },
                        None,
                    ),
                )
            } {
                let dot_x = r.left + pad_x + 6.0 * s;
                unsafe {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dot_x, cy), radiusX: 6.4 * s, radiusY: 6.4 * s }, &br_glow);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dot_x, cy), radiusX: 3.5 * s, radiusY: 3.5 * s }, &br_amb);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(
                        rt,
                        "MEMO",
                        tf,
                        D2D_RECT_F { left: dot_x + 7.0 * s, top: r.top, right: dot_x + 44.0 * s, bottom: r.bottom },
                        &br_amb,
                    );
                }
                let secs = self.voice_memo.elapsed_secs();
                let time_txt = format!("{:02}:{:02}", secs / 60, secs % 60);
                if let Some(ref tf) = self.tf_micro {
                    draw_d2d_text(
                        rt,
                        &time_txt,
                        tf,
                        D2D_RECT_F { left: dot_x + 44.0 * s, top: r.top, right: r.right - pad_x - 48.0 * s, bottom: r.bottom },
                        &br_txt,
                    );
                }
                let wf_x = r.right - pad_x - 46.0 * s;
                for i in 0..4 {
                    let lv = ((self.aurora_phase * 3.0 + i as f32 * 1.25).sin() * 0.5 + 0.5).clamp(0.25, 1.0);
                    let bh = 10.5 * s * lv;
                    let bx = wf_x + i as f32 * 4.0 * s;
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bx, top: cy - bh * 0.5, right: bx + 2.0 * s, bottom: cy + bh * 0.5 },
                                radiusX: 1.0 * s,
                                radiusY: 1.0 * s,
                            },
                            &br_amb,
                        );
                    }
                }
                let stop_sz = 20.0 * s;
                let stop_r = D2D_RECT_F {
                    left: r.right - pad_x - stop_sz,
                    top: cy - stop_sz * 0.5,
                    right: r.right - pad_x,
                    bottom: cy + stop_sz * 0.5,
                };
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: stop_r, radiusX: 6.5 * s, radiusY: 6.5 * s }, &br_btn_bg);
                    let sq = 4.2 * s;
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: (stop_r.left + stop_r.right) * 0.5 - sq, top: cy - sq, right: (stop_r.left + stop_r.right) * 0.5 + sq, bottom: cy + sq },
                            radiusX: 1.6 * s,
                            radiusY: 1.6 * s,
                        },
                        &br_amb,
                    );
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorVoiceMemoStop, rect: stop_r });
            }
            return;
        }

        // Nano Banana Sheet D #03 Bottom: Live Render / Export Folder Progress Pill (`Exporting FinalCut.mp4 · 68%`)
        if let Some(ref exp) = self.render_watcher.active {
            if let (Ok(br_em), Ok(br_trk)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&rgba(54, 214, 136, alpha), None),
                    rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha * 0.14), None),
                )
            } {
                // Emerald clapper/export glyph pill
                let ico_r = D2D_RECT_F { left: r.left + pad_x, top: cy - 8.5 * s, right: r.left + pad_x + 17.0 * s, bottom: cy + 8.5 * s };
                if let Ok(br_bg) = unsafe { rt.CreateSolidColorBrush(&rgba(54, 214, 136, alpha * 0.18), None) } {
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: ico_r, radiusX: 5.0 * s, radiusY: 5.0 * s }, &br_bg);
                    }
                }
                draw_vec_icon(rt, VecIcon::Download, (ico_r.left + ico_r.right) * 0.5, cy, 5.0 * s, &br_em, s);
                let pct = (exp.progress_est * 100.0).round() as u32;
                let fname_short: String = exp.file_name.chars().take(18).collect();
                let msg = format!("{} {} · {}%", tr("Exporting"), fname_short, pct);
                if let Some(ref tf) = self.tf_sub_sm {
                    draw_d2d_text(
                        rt,
                        &msg,
                        tf,
                        D2D_RECT_F { left: ico_r.right + 7.0 * s, top: r.top + 3.0 * s, right: r.right - pad_x, bottom: r.bottom - 9.0 * s },
                        &br_txt,
                    );
                }
                // Sleek emerald progress track near lower edge
                let bar_l = ico_r.right + 7.0 * s;
                let bar_r = r.right - pad_x;
                let bar_y = r.bottom - 6.5 * s;
                let bar_h = 3.2 * s;
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bar_l, top: bar_y - bar_h * 0.5, right: bar_r, bottom: bar_y + bar_h * 0.5 }, radiusX: bar_h * 0.5, radiusY: bar_h * 0.5 },
                        &br_trk,
                    );
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bar_l, top: bar_y - bar_h * 0.5, right: bar_l + (bar_r - bar_l) * exp.progress_est.clamp(0.08, 1.0), bottom: bar_y + bar_h * 0.5 }, radiusX: bar_h * 0.5, radiusY: bar_h * 0.5 },
                        &br_em,
                    );
                }
            }
            return;
        }

        // Code Island: Persistent Live AI Coding Agent Compact Pill (`● Antigravity · cargo test   0:24`)
        if let Some(ref sess) = self.agent_session {
            let pulse = 0.52 + 0.48 * (self.aurora_phase * 2.4).sin();
            let (or, og, ob) = if self.pending_agent_gate.is_some() {
                (248u8, 166u8, 66u8)
            } else {
                (138u8, 152u8, 255u8)
            };
            if let (Ok(br_orb), Ok(br_halo)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&rgba(or, og, ob, alpha), None),
                    rt.CreateSolidColorBrush(&rgba(or, og, ob, alpha * 0.34 * pulse), None),
                )
            } {
                let dot_x = r.left + pad_x + 5.0 * s;
                unsafe {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dot_x, cy), radiusX: 6.4 * s, radiusY: 6.4 * s }, &br_halo);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dot_x, cy), radiusX: 3.4 * s, radiusY: 3.4 * s }, &br_orb);
                }
                let el = sess.started_at.elapsed().as_secs();
                let el_txt = format!("{}:{:02}", el / 60, el % 60);
                let time_w = 34.0 * s;
                let label_txt = if self.pending_agent_gate.is_some() {
                    format!("{} · {}", sess.agent, tr("Approve?"))
                } else if !sess.activity.is_empty() {
                    format!("{} · {}", sess.agent, sess.activity)
                } else if !sess.project.is_empty() {
                    format!("{} · {}", sess.agent, sess.project)
                } else {
                    sess.agent.clone()
                };
                if let Some(ref tf) = self.tf_sub_sm {
                    draw_d2d_text(
                        rt,
                        &label_txt,
                        tf,
                        D2D_RECT_F {
                            left: dot_x + 9.0 * s,
                            top: r.top,
                            right: (r.right - pad_x - time_w - 4.0 * s).max(dot_x + 28.0 * s),
                            bottom: r.bottom,
                        },
                        &br_txt,
                    );
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(
                        rt,
                        &el_txt,
                        tf,
                        D2D_RECT_F {
                            left: r.right - pad_x - time_w,
                            top: r.top,
                            right: r.right - pad_x,
                            bottom: r.bottom,
                        },
                        &br_orb,
                    );
                }
            }
            return;
        }

        if self.snap.media.is_playing {
            let art_sz = ((r.bottom - r.top) - 10.0 * s).clamp(15.0 * s, 22.0 * s);
            let art_r = D2D_RECT_F {
                left: r.left + pad_x,
                top: cy - art_sz * 0.5,
                right: r.left + pad_x + art_sz,
                bottom: cy + art_sz * 0.5,
            };
            if !skip_hero_art {
                draw_album_art_thumb(rt, self.cover_bmp.as_ref(), art_r, 5.5 * s, accent, alpha, self.album_spin);
            }
            let eq_w = if cfg.notch_show_visualizer {
                if cfg.notch_theme.is_plus_only() { 54.0 * s } else { 40.0 * s }
            } else {
                0.0
            };
            let txt_r = D2D_RECT_F {
                left: art_r.right + 8.0 * s,
                top: r.top + 2.0 * s,
                right: (r.right - pad_x - eq_w - 6.0 * s).max(art_r.right + 16.0 * s),
                bottom: r.bottom - 2.0 * s,
            };
            if txt_r.right > txt_r.left + 26.0 * s {
                if let Some(ref tf) = self.tf_sub {
                    draw_d2d_text(rt, &self.snap.media.title, tf, txt_r, &br_txt);
                }
            }
            if cfg.notch_show_visualizer {
                let mut handled = false;
                if cfg.notch_theme.is_plus_only() {
                    handled = draw_plus_visualizer(
                        rt,
                        r.right - pad_x - 50.0 * s,
                        r.right - pad_x,
                        cy,
                        ((r.bottom - r.top) * 0.56).max(9.0 * s),
                        s,
                        cfg.notch_theme,
                        &self.smooth_bands,
                        &self.skin_anim,
                        alpha,
                    );
                }
                if !handled {
                    draw_compact_eq_bars(
                        rt,
                        r.right - pad_x - 34.0 * s,
                        cy,
                        ((r.bottom - r.top) * 0.54).max(8.0 * s),
                        s,
                        &self.smooth_bands,
                        &br_acc,
                    );
                }
            }
        } else if let Some(ref dl) = self.active_download {
            draw_vec_icon(rt, VecIcon::Download, r.left + pad_x + 7.0 * s, cy, 6.2 * s, &br_acc, s);
            let msg = format!("{} · {}", dl.file_name.chars().take(16).collect::<String>(), format_byte_size(dl.bytes));
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(
                    rt,
                    &msg,
                    tf,
                    D2D_RECT_F { left: r.left + pad_x + 18.0 * s, top: r.top, right: r.right - pad_x, bottom: r.bottom },
                    &br_txt,
                );
            }
        } else if self.snap.pomo_running {
            draw_vec_icon(rt, VecIcon::Clock, r.left + pad_x + 8.0 * s, cy, 6.6 * s, &br_acc, s);
            let lbl = if self.snap.pomo_break { "BREAK" } else { "FOCUS" };
            let mm = self.snap.pomo_rem_secs / 60;
            let ss = self.snap.pomo_rem_secs % 60;
            let timer_s = format!("{:02}:{:02}", mm, ss);
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(
                    rt,
                    lbl,
                    tf,
                    D2D_RECT_F {
                        left: r.left + pad_x + 18.0 * s,
                        top: r.top,
                        right: cx + 6.0 * s,
                        bottom: r.bottom,
                    },
                    &br_sub,
                );
            }
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(
                    rt,
                    &timer_s,
                    tf,
                    D2D_RECT_F { left: cx, top: r.top, right: r.right - pad_x, bottom: r.bottom },
                    &br_txt,
                );
            }
        } else if self.shelf_flash_until.is_some() && !self.shelf_items.is_empty() {
            draw_vec_icon(rt, VecIcon::TrayDrop, r.left + pad_x + 8.0 * s, cy, 6.6 * s, &br_acc, s);
            let msg = format!("{} · {}", tr("Drop Shelf"), self.shelf_items.len());
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(
                    rt,
                    &msg,
                    tf,
                    D2D_RECT_F { left: r.left + pad_x + 18.0 * s, top: r.top, right: r.right - pad_x, bottom: r.bottom },
                    &br_txt,
                );
            }
        } else if cfg.notch_theme.is_plus_only() {
            // AutumnDeck Plus Flagship Compact Pill Micro-Instruments (matches Nano Banana sheets
            // and honors At Rest: Smart / Clock / Minimal + Weather at Rest!)
            if let Some(ref d2d) = self.d2d {
                let compact_lbl = if cfg.notch_idle_mode == NotchIdleMode::ClockAndVitals {
                    format_local_clock(self.snap.use_24h)
                } else if cfg.notch_show_weather && self.snap.weather_valid {
                    if self.snap.clean_top_bar_on {
                        format!("{}°C", self.snap.weather_temp_c.round() as i32)
                    } else {
                        format!("{} · {}°C", format_local_clock(self.snap.use_24h), self.snap.weather_temp_c.round() as i32)
                    }
                } else {
                    format_local_clock(self.snap.use_24h)
                };
                if draw_plus_compact_resting(
                    d2d,
                    rt,
                    r,
                    s,
                    cfg.notch_theme,
                    cfg.notch_idle_mode,
                    &self.skin_anim,
                    &self.smooth_bands,
                    self.snap.cpu_pct,
                    &compact_lbl,
                    self.tf_sub.as_ref(),
                    self.tf_micro.as_ref(),
                    alpha,
                ) {
                    return;
                }
            }
        } else if cfg.notch_idle_mode == NotchIdleMode::ClockAndVitals {
            // Works cleanly BOTH standalone (Time · Weather/CPU%) AND merged inside Clean Top Bar (CPU% · Weather/Time)!
            let priv_pad = ((if self.privacy.cam_active { 10.0 } else { 0.0 })
                + (if self.privacy.mic_active { 10.0 } else { 0.0 }))
                * s;
            let left_str = if self.snap.clean_top_bar_on {
                format!("CPU {}%", self.snap.cpu_pct.round() as i32)
            } else {
                format_local_clock(self.snap.use_24h)
            };
            let right_str = if cfg.notch_show_weather && self.snap.weather_valid {
                format!("{}°C", self.snap.weather_temp_c.round() as i32)
            } else if self.snap.clean_top_bar_on {
                format_local_clock(self.snap.use_24h)
            } else {
                format!("CPU {}%", self.snap.cpu_pct.round() as i32)
            };
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(
                    rt,
                    &left_str,
                    tf,
                    D2D_RECT_F { left: r.left + pad_x, top: r.top, right: cx + 8.0 * s, bottom: r.bottom },
                    &br_txt,
                );
            }
            if cfg.notch_show_weather && self.snap.weather_valid {
                draw_vec_icon(rt, VecIcon::Weather, r.right - pad_x - priv_pad - 42.0 * s, cy, 5.8 * s, &br_acc, s);
            }
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(
                    rt,
                    &right_str,
                    tf,
                    D2D_RECT_F { left: cx + 4.0 * s, top: r.top, right: r.right - pad_x - priv_pad + 2.0 * s, bottom: r.bottom },
                    &br_acc,
                );
            }
        } else if cfg.notch_idle_mode == NotchIdleMode::SmartActivity
            && cfg.notch_show_weather
            && self.snap.weather_valid
        {
            let priv_pad = ((if self.privacy.cam_active { 10.0 } else { 0.0 })
                + (if self.privacy.mic_active { 10.0 } else { 0.0 }))
                * s;
            draw_vec_icon(rt, VecIcon::Weather, r.left + pad_x + 8.0 * s, cy, 6.4 * s, &br_acc, s);
            let w_txt = format!("{}°C", self.snap.weather_temp_c.round() as i32);
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(
                    rt,
                    &w_txt,
                    tf,
                    D2D_RECT_F { left: r.left + pad_x + 20.0 * s, top: r.top, right: cx + 4.0 * s, bottom: r.bottom },
                    &br_txt,
                );
            }
            if self.snap.clean_top_bar_on {
                // Clean Top Bar already shows the clock on the right -> show city or subtle sensor dot!
                let city_s = if !self.snap.weather_city.is_empty() {
                    self.snap.weather_city.chars().take(10).collect::<String>()
                } else {
                    String::new()
                };
                if let Some(ref tf) = self.tf_micro {
                    draw_d2d_text(
                        rt,
                        &city_s,
                        tf,
                        D2D_RECT_F { left: cx - 2.0 * s, top: r.top, right: r.right - pad_x - priv_pad, bottom: r.bottom },
                        &br_sub,
                    );
                }
            } else {
                let clk = format_local_clock(self.snap.use_24h);
                if let Some(ref tf) = self.tf_micro {
                    draw_d2d_text(
                        rt,
                        &clk,
                        tf,
                        D2D_RECT_F { left: cx - 4.0 * s, top: r.top, right: r.right - pad_x - priv_pad, bottom: r.bottom },
                        &br_sub,
                    );
                }
            }
        } else {
            // Pure serene minimal hardware surface (zero fake dots, zero smudges)
            if self.keep_awake {
                draw_vec_icon(rt, VecIcon::Coffee, cx, cy, 5.2 * s, &br_acc, s);
            }
        }
    }

    /// Live Camera (emerald green) & Microphone (amber / crimson-muted) hardware privacy dots on the compact pill.
    fn draw_privacy_dots(
        &self,
        rt: &ID2D1DCRenderTarget,
        r: D2D_RECT_F,
        s: f32,
        alpha: f32,
        shape: NotchShape,
    ) {
        if !self.privacy.cam_active && !self.privacy.mic_active {
            return;
        }
        // Keep well clear of MacBook Notch's concave top-right ear fillet and curved borders
        let mut dx = r.right
            - if shape == NotchShape::FlushNotch {
                15.0 * s
            } else {
                11.5 * s
            };
        let dy = (r.top + r.bottom) * 0.5;
        let pulse = 0.72 + 0.28 * (self.aurora_phase * 2.0).sin();
        let br_back = unsafe { rt.CreateSolidColorBrush(&rgba(10, 12, 16, alpha * 0.72), None) }.ok();
        if self.privacy.cam_active {
            if let (Ok(br_g), Ok(br_c)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&rgba(46, 229, 138, alpha * 0.38 * pulse), None),
                    rt.CreateSolidColorBrush(&rgba(46, 229, 138, alpha), None),
                )
            } {
                unsafe {
                    if let Some(ref bk) = br_back {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dx, dy), radiusX: 4.5 * s, radiusY: 4.5 * s }, bk);
                    }
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dx, dy), radiusX: 6.2 * s, radiusY: 6.2 * s }, &br_g);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dx, dy), radiusX: 3.1 * s, radiusY: 3.1 * s }, &br_c);
                }
            }
            dx -= 10.5 * s;
        }
        if self.privacy.mic_active {
            let (mr, mg, mb) = if self.privacy.mic_muted {
                (255u8, 69u8, 58u8)
            } else {
                (255u8, 159u8, 56u8)
            };
            if let (Ok(br_g), Ok(br_m)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&rgba(mr, mg, mb, alpha * 0.38 * pulse), None),
                    rt.CreateSolidColorBrush(&rgba(mr, mg, mb, alpha), None),
                )
            } {
                unsafe {
                    if let Some(ref bk) = br_back {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dx, dy), radiusX: 4.5 * s, radiusY: 4.5 * s }, bk);
                    }
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dx, dy), radiusX: 6.2 * s, radiusY: 6.2 * s }, &br_g);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(dx, dy), radiusX: 3.1 * s, radiusY: 3.1 * s }, &br_m);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_hud_alert_content(
        &mut self,
        d2d: &ID2D1Factory,
        rt: &ID2D1DCRenderTarget,
        r: D2D_RECT_F,
        s: f32,
        cfg: &AppConfig,
        accent_override: Option<(u8, u8, u8)>,
        alert: &NotchHudAlert,
        alpha: f32,
    ) {
        // Batch 1 Flagship Plus Skins: Bespoke Material-Matched Volume, Muted, Brightness & Charging HUDs (Kits 01–04!)
        if cfg.notch_theme.is_plus_only() {
            let meter_kind = match alert.kind {
                NotchHudKind::Volume => Some(PlusMeterKind::Volume),
                NotchHudKind::Muted => Some(PlusMeterKind::Muted),
                NotchHudKind::Brightness => Some(PlusMeterKind::Brightness),
                NotchHudKind::Power => Some(PlusMeterKind::PowerCharging),
                _ => None,
            };
            if let Some(mk) = meter_kind {
                let p = if mk == PlusMeterKind::PowerCharging {
                    alert.progress.unwrap_or(1.0).clamp(0.0, 1.0)
                } else if self.hud_progress_inited {
                    self.hud_progress_display.clamp(0.0, 1.0)
                } else {
                    alert.progress.unwrap_or(0.0).clamp(0.0, 1.0)
                };
                let bat_pct = (p * 100.0).round() as u8;
                let val_str = if mk == PlusMeterKind::PowerCharging && !alert.label.is_empty() {
                    if alert.value_text.contains('%') && alert.value_text.len() <= 5 {
                        format!("{} · {}", alert.value_text, alert.label)
                    } else if !alert.value_text.is_empty() {
                        alert.value_text.clone()
                    } else {
                        format!("{}% · {}", bat_pct, alert.label)
                    }
                } else {
                    alert.value_text.clone()
                };
                if draw_plus_meter_hud(
                    d2d,
                    rt,
                    r,
                    s,
                    cfg.notch_theme,
                    mk,
                    p,
                    &val_str,
                    accent_override,
                    self.tf_micro.as_ref(),
                    self.aurora_phase,
                    alpha,
                ) {
                    return;
                }
            }

            // Batch 2 Flagship Plus Skins: Bespoke Tactile AI Gates, Agent Events, Notifications,
            // Reminders, Night Light Guard, Render Complete & System Alerts (Kits 01–04!)
            let plus_alert_kind = match alert.kind {
                NotchHudKind::AgentGate => Some(PlusAlertKind::AgentGate),
                NotchHudKind::AgentEvent => Some(PlusAlertKind::AgentEvent),
                NotchHudKind::Notification => Some(PlusAlertKind::Notification),
                NotchHudKind::Reminder => Some(PlusAlertKind::Reminder),
                NotchHudKind::NightLightGuard => Some(PlusAlertKind::NightLightGuard),
                NotchHudKind::RenderComplete => Some(PlusAlertKind::RenderComplete),
                NotchHudKind::CapsLock => Some(PlusAlertKind::CapsLock),
                NotchHudKind::ShelfDropped => Some(PlusAlertKind::ShelfDropped),
                NotchHudKind::ColorPicked => Some(PlusAlertKind::ColorPicked),
                _ => None,
            };
            if let Some(pak) = plus_alert_kind {
                let gate_frac = if pak == PlusAlertKind::AgentGate {
                    self.pending_agent_gate.as_ref().map(|gate| {
                        let total = gate.expires_at.saturating_duration_since(gate.created_at).as_secs_f32().max(1.0);
                        let rem = gate.expires_at.saturating_duration_since(Instant::now()).as_secs_f32();
                        (rem / total).clamp(0.02, 1.0)
                    })
                } else {
                    None
                };
                let hover_slot = match self.hovered_hit {
                    NotchHit::AgentGateAllow | NotchHit::HudActionPrimary => 1,
                    NotchHit::AgentGateDeny | NotchHit::HudActionSecondary => 2,
                    NotchHit::AgentGateFocus => 3,
                    _ => 0,
                };
                let (p_txt, s_txt, t_txt): (String, String, String) = match pak {
                    PlusAlertKind::AgentGate => (
                        format!("✓ {}", tr("Allow")),
                        format!("✕ {}", tr("Deny")),
                        tr("Focus").into_owned(),
                    ),
                    PlusAlertKind::AgentEvent => (format!("{} ›", tr("Open")), String::new(), String::new()),
                    PlusAlertKind::Notification => (tr("Open").into_owned(), tr("Dismiss").into_owned(), String::new()),
                    PlusAlertKind::Reminder => (tr("Snooze 5m").into_owned(), tr("Done").into_owned(), String::new()),
                    PlusAlertKind::NightLightGuard => (tr("Turn Off").into_owned(), String::new(), String::new()),
                    PlusAlertKind::RenderComplete => (tr("Open").into_owned(), String::new(), String::new()),
                    _ => (String::new(), String::new(), String::new()),
                };
                let ctx = PlusAlertDrawCtx {
                    kind: pak,
                    label: &alert.label,
                    value_text: &alert.value_text,
                    accent_rgb: alert.accent_rgb,
                    gate_frac,
                    hover_slot,
                    txt_primary: &p_txt,
                    txt_secondary: &s_txt,
                    txt_tertiary: &t_txt,
                    tf_sub: self.tf_sub.as_ref(),
                    tf_sub_sm: self.tf_sub_sm.as_ref(),
                    tf_micro: self.tf_micro.as_ref(),
                    tf_badge: self.tf_badge.as_ref(),
                    phase: self.aurora_phase,
                    alpha,
                };
                if let Some(hits) = draw_plus_alert_hud(d2d, rt, r, s, cfg.notch_theme, &ctx) {
                    if pak == PlusAlertKind::AgentGate {
                        if let Some(rect) = hits.primary {
                            self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentGateAllow, rect });
                        }
                        if let Some(rect) = hits.secondary {
                            self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentGateDeny, rect });
                        }
                        if let Some(rect) = hits.tertiary {
                            self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentGateFocus, rect });
                        }
                    } else {
                        if let Some(rect) = hits.primary {
                            self.hit_rects.push(NotchHitRect { zone: NotchHit::HudActionPrimary, rect });
                        }
                        if let Some(rect) = hits.secondary {
                            self.hit_rects.push(NotchHitRect { zone: NotchHit::HudActionSecondary, rect });
                        }
                    }
                    return;
                }
            }
        }

        let light = cfg.notch_theme.is_light_surface();
        let (txt_col, sub_col, _, _, _) = notch_ink_palette(cfg.notch_theme, alpha);
        let acc = rgba(alert.accent_rgb.0, alert.accent_rgb.1, alert.accent_rgb.2, alpha);
        let track = if light { rgba(28, 30, 36, alpha * 0.16) } else { rgba(255, 255, 255, alpha * 0.16) };

        let Ok(br_txt) = (unsafe { rt.CreateSolidColorBrush(&txt_col, None) }) else { return };
        let Ok(br_sub) = (unsafe { rt.CreateSolidColorBrush(&sub_col, None) }) else { return };
        let Ok(br_acc) = (unsafe { rt.CreateSolidColorBrush(&acc, None) }) else { return };
        let Ok(br_trk) = (unsafe { rt.CreateSolidColorBrush(&track, None) }) else { return };

        let pad = 16.0 * s;
        let cy = (r.top + r.bottom) * 0.5;

        // Nano Banana Sheet D #01: Windows Notification Toast HUD (`App Badge | Title + Body | Open | Dismiss`)
        if alert.kind == NotchHudKind::Notification {
            let av_sz = 26.0 * s;
            let av_r = D2D_RECT_F { left: r.left + 12.0 * s, top: cy - av_sz * 0.5, right: r.left + 12.0 * s + av_sz, bottom: cy + av_sz * 0.5 };
            unsafe {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: av_r, radiusX: 7.5 * s, radiusY: 7.5 * s }, &br_acc);
            }
            let init_ch: String = alert.label.chars().next().unwrap_or('N').to_uppercase().collect();
            if let (Some(ref tf), Ok(br_w)) = (&self.tf_micro, unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha), None) }) {
                draw_d2d_text(rt, &init_ch, tf, av_r, &br_w);
            }
            let b2_w = 54.0 * s;
            let b1_w = 46.0 * s;
            let bh = 22.0 * s;
            let b2 = D2D_RECT_F { left: r.right - 12.0 * s - b2_w, top: cy - bh * 0.5, right: r.right - 12.0 * s, bottom: cy + bh * 0.5 };
            let b1 = D2D_RECT_F { left: b2.left - 5.0 * s - b1_w, top: cy - bh * 0.5, right: b2.left - 5.0 * s, bottom: cy + bh * 0.5 };
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(rt, &alert.label, tf, D2D_RECT_F { left: av_r.right + 9.0 * s, top: r.top + 6.0 * s, right: b1.left - 6.0 * s, bottom: cy + 1.0 * s }, &br_txt);
            }
            let body_col = if light { rgba(104, 66, 84, alpha * 0.92) } else { rgba(176, 186, 206, alpha * 0.90) };
            if let (Some(ref tf), Ok(br_sub_n)) = (&self.tf_sub_sm, unsafe { rt.CreateSolidColorBrush(&body_col, None) }) {
                draw_d2d_text(rt, &alert.value_text, tf, D2D_RECT_F { left: av_r.right + 9.0 * s, top: cy, right: b1.left - 6.0 * s, bottom: r.bottom - 5.0 * s }, &br_sub_n);
            }
            unsafe {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b1, radiusX: 6.5 * s, radiusY: 6.5 * s }, &br_trk);
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b2, radiusX: 6.5 * s, radiusY: 6.5 * s }, &br_trk);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Open"), tf, b1, &br_txt);
                draw_d2d_text(rt, &tr("Dismiss"), tf, b2, &br_txt);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::HudActionPrimary, rect: b1 });
            self.hit_rects.push(NotchHitRect { zone: NotchHit::HudActionSecondary, rect: b2 });
            return;
        }

        // Code Island Interactive Gate HUD (clean unified theme pill — zero double-border clash!)
        if alert.kind == NotchHudKind::AgentGate {
            let hud_rad = ((r.bottom - r.top) * 0.5).min(24.0 * s);
            let tint_c = rgba(248, 166, 66, alpha * if light { 0.08 } else { 0.09 });
            let pulse = 0.55 + 0.45 * (self.aurora_phase * 2.8).sin();
            if let (Ok(br_tint), Ok(br_halo)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&tint_c, None),
                    rt.CreateSolidColorBrush(&rgba(248, 166, 66, alpha * 0.28 * pulse), None),
                )
            } {
                unsafe {
                    let inner = D2D_RECT_F {
                        left: r.left + 1.5 * s,
                        top: r.top + 1.5 * s,
                        right: r.right - 1.5 * s,
                        bottom: r.bottom - 1.5 * s,
                    };
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: inner, radiusX: (hud_rad - 1.5 * s).max(4.0), radiusY: (hud_rad - 1.5 * s).max(4.0) },
                        &br_tint,
                    );
                    let orb_x = r.left + 19.0 * s;
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(orb_x, cy), radiusX: 7.5 * s, radiusY: 7.5 * s }, &br_halo);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(orb_x, cy), radiusX: 3.8 * s, radiusY: 3.8 * s }, &br_acc);
                }
            }

            let bh = 26.0 * s;
            let b_rad = bh * 0.5;
            let focus_w = 50.0 * s;
            let deny_w = 58.0 * s;
            let allow_w = 64.0 * s;
            let gap = 5.0 * s;
            let b_focus = D2D_RECT_F {
                left: r.right - 11.0 * s - focus_w,
                top: cy - bh * 0.5,
                right: r.right - 11.0 * s,
                bottom: cy + bh * 0.5,
            };
            let b_deny = D2D_RECT_F {
                left: b_focus.left - gap - deny_w,
                top: cy - bh * 0.5,
                right: b_focus.left - gap,
                bottom: cy + bh * 0.5,
            };
            let b_allow = D2D_RECT_F {
                left: b_deny.left - gap - allow_w,
                top: cy - bh * 0.5,
                right: b_deny.left - gap,
                bottom: cy + bh * 0.5,
            };

            let tx_l = r.left + 32.0 * s;
            let tx_r = (b_allow.left - 8.0 * s).max(tx_l + 60.0 * s);
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(
                    rt,
                    &alert.label,
                    tf,
                    D2D_RECT_F { left: tx_l, top: r.top + 6.0 * s, right: tx_r, bottom: cy - 1.0 * s },
                    &br_sub,
                );
            }
            let cmd_line = format!("$ {}", alert.value_text);
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(
                    rt,
                    &cmd_line,
                    tf,
                    D2D_RECT_F { left: tx_l, top: cy - 2.0 * s, right: tx_r, bottom: r.bottom - 7.0 * s },
                    &br_txt,
                );
            }

            if let Some(ref gate) = self.pending_agent_gate {
                let total = gate.expires_at.saturating_duration_since(gate.created_at).as_secs_f32().max(1.0);
                let rem = gate.expires_at.saturating_duration_since(Instant::now()).as_secs_f32();
                let frac = (rem / total).clamp(0.02, 1.0);
                let bar_y = r.bottom - 4.0 * s;
                if let Ok(br_cd) = unsafe { rt.CreateSolidColorBrush(&rgba(248, 166, 66, alpha * 0.52), None) } {
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: tx_l,
                                    top: bar_y - 1.1 * s,
                                    right: tx_l + (tx_r - tx_l) * frac,
                                    bottom: bar_y + 1.1 * s,
                                },
                                radiusX: 1.1 * s,
                                radiusY: 1.1 * s,
                            },
                            &br_cd,
                        );
                    }
                }
            }

            let allow_bg = if self.hovered_hit == NotchHit::AgentGateAllow {
                rgba(44, 212, 126, alpha)
            } else {
                rgba(28, 184, 104, alpha)
            };
            let deny_bg = if self.hovered_hit == NotchHit::AgentGateDeny {
                rgba(239, 68, 68, alpha * if light { 0.22 } else { 0.30 })
            } else {
                rgba(239, 68, 68, alpha * if light { 0.12 } else { 0.18 })
            };
            let deny_fg = if light { rgba(185, 28, 28, alpha) } else { rgba(255, 138, 134, alpha) };
            let focus_bg = if light {
                rgba(24, 28, 40, alpha * if self.hovered_hit == NotchHit::AgentGateFocus { 0.14 } else { 0.08 })
            } else {
                rgba(255, 255, 255, alpha * if self.hovered_hit == NotchHit::AgentGateFocus { 0.18 } else { 0.11 })
            };

            if let (Ok(br_ok), Ok(br_wh), Ok(br_dn), Ok(br_dn_fg), Ok(br_fo)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&allow_bg, None),
                    rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha), None),
                    rt.CreateSolidColorBrush(&deny_bg, None),
                    rt.CreateSolidColorBrush(&deny_fg, None),
                    rt.CreateSolidColorBrush(&focus_bg, None),
                )
            } {
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b_allow, radiusX: b_rad, radiusY: b_rad }, &br_ok);
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b_deny, radiusX: b_rad, radiusY: b_rad }, &br_dn);
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b_deny, radiusX: b_rad, radiusY: b_rad }, &br_dn_fg, 0.85 * s, None);
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b_focus, radiusX: b_rad, radiusY: b_rad }, &br_fo);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &format!("✓ {}", tr("Allow")), tf, b_allow, &br_wh);
                    draw_d2d_text(rt, &format!("✕ {}", tr("Deny")), tf, b_deny, &br_dn_fg);
                    draw_d2d_text(rt, &tr("Focus"), tf, b_focus, &br_txt);
                }
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentGateAllow, rect: b_allow });
            self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentGateDeny, rect: b_deny });
            self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentGateFocus, rect: b_focus });
            return;
        }

        // Sleek AI Coding Agent Status Capsule (clean theme-native glass, zero double-outline clash!)
        if alert.kind == NotchHudKind::AgentEvent {
            let show_cta = alert.value_text == "APPROVAL" || alert.value_text == "DONE";
            let orb_x = r.left + 19.0 * s;
            let pulse = 0.65 + 0.35 * (self.aurora_phase * 2.4).sin();
            if let Ok(br_halo) = unsafe {
                rt.CreateSolidColorBrush(
                    &rgba(alert.accent_rgb.0, alert.accent_rgb.1, alert.accent_rgb.2, alpha * 0.24 * pulse),
                    None,
                )
            } {
                unsafe {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(orb_x, cy), radiusX: 7.2 * s, radiusY: 7.2 * s }, &br_halo);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(orb_x, cy), radiusX: 3.6 * s, radiusY: 3.6 * s }, &br_acc);
                }
            }
            let cta_w = if show_cta { 68.0 * s } else { 0.0 };
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(
                    rt,
                    &alert.label,
                    tf,
                    D2D_RECT_F {
                        left: orb_x + 12.0 * s,
                        top: r.top,
                        right: r.right - 10.0 * s - cta_w - if show_cta { 8.0 * s } else { 0.0 },
                        bottom: r.bottom,
                    },
                    &br_txt,
                );
            }
            if show_cta {
                let bh = 22.0 * s;
                let brad = bh * 0.5;
                let btn = D2D_RECT_F {
                    left: r.right - 9.0 * s - cta_w,
                    top: cy - bh * 0.5,
                    right: r.right - 9.0 * s,
                    bottom: cy + bh * 0.5,
                };
                let hov = self.hovered_hit == NotchHit::HudActionPrimary;
                let (ar, ag, ab) = alert.accent_rgb;
                let btn_bg = if light {
                    rgba(ar, ag, ab, alpha * if hov { 0.22 } else { 0.14 })
                } else {
                    rgba(ar, ag, ab, alpha * if hov { 0.30 } else { 0.20 })
                };
                let btn_rim = rgba(ar, ag, ab, alpha * if hov { 0.72 } else { 0.45 });
                let btn_fg = if light {
                    rgba(ar.saturating_sub(42), ag.saturating_sub(42), ab.saturating_sub(42), alpha)
                } else {
                    rgba(255, 255, 255, alpha * 0.96)
                };
                if let (Ok(br_bg), Ok(br_rm), Ok(br_fg)) = unsafe {
                    (
                        rt.CreateSolidColorBrush(&btn_bg, None),
                        rt.CreateSolidColorBrush(&btn_rim, None),
                        rt.CreateSolidColorBrush(&btn_fg, None),
                    )
                } {
                    let brr = D2D1_ROUNDED_RECT { rect: btn, radiusX: brad, radiusY: brad };
                    unsafe {
                        rt.FillRoundedRectangle(&brr, &br_bg);
                        rt.DrawRoundedRectangle(&brr, &br_rm, 0.85 * s, None);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &format!("{} ›", tr("Open")), tf, btn, &br_fg);
                    }
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::HudActionPrimary, rect: btn });
            }
            return;
        }

        // Nano Banana Sheet D #03 Top: Night Light Guard (`☀ Night Light On in Photoshop  [Turn Off]`)
        if alert.kind == NotchHudKind::NightLightGuard {
            let hud_rad = ((r.bottom - r.top) * 0.5).min(24.0 * s);
            let aura_c = if light { rgba(248, 174, 68, alpha * 0.22) } else { rgba(248, 174, 68, alpha * 0.14) };
            let rim_c = if light { rgba(226, 128, 22, alpha * 0.95) } else { acc };
            if let (Ok(br_aura), Ok(br_rim)) = unsafe {
                (rt.CreateSolidColorBrush(&aura_c, None), rt.CreateSolidColorBrush(&rim_c, None))
            } {
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: hud_rad, radiusY: hud_rad }, &br_aura);
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: r.left + 1.0, top: r.top + 1.0, right: r.right - 1.0, bottom: r.bottom - 1.0 }, radiusX: hud_rad, radiusY: hud_rad }, &br_rim, (if light { 1.4 } else { 1.1 }) * s, None);
                }
            }
            draw_vec_icon(rt, VecIcon::Sun, r.left + 21.0 * s, cy, 7.6 * s, &br_acc, s);
            let cta_w = 68.0 * s;
            let bh = 24.0 * s;
            let btn = D2D_RECT_F { left: r.right - 12.0 * s - cta_w, top: cy - bh * 0.5, right: r.right - 12.0 * s, bottom: cy + bh * 0.5 };
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(rt, &alert.label, tf, D2D_RECT_F { left: r.left + 36.0 * s, top: r.top, right: btn.left - 8.0 * s, bottom: r.bottom }, &br_txt);
            }
            let (btn_bg, btn_fg) = if light {
                (rgba(34, 20, 30, alpha * 0.94), rgba(255, 255, 255, alpha))
            } else {
                (rgba(248, 250, 255, alpha * 0.96), rgba(14, 16, 22, alpha))
            };
            if let (Ok(br_w), Ok(br_ink)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&btn_bg, None),
                    rt.CreateSolidColorBrush(&btn_fg, None),
                )
            } {
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: btn, radiusX: 7.5 * s, radiusY: 7.5 * s }, &br_w);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &tr("Turn Off"), tf, btn, &br_ink);
                }
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::HudActionPrimary, rect: btn });
            return;
        }

        // Nano Banana Sheet D #03 Bottom: Render / Export Complete (`✓ Export Complete · FinalCut.mp4  [Open]`)
        if alert.kind == NotchHudKind::RenderComplete {
            draw_vec_icon(rt, VecIcon::Download, r.left + 21.0 * s, cy, 7.0 * s, &br_acc, s);
            let cta_w = 56.0 * s;
            let bh = 24.0 * s;
            let btn = D2D_RECT_F { left: r.right - 12.0 * s - cta_w, top: cy - bh * 0.5, right: r.right - 12.0 * s, bottom: cy + bh * 0.5 };
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(rt, &alert.label, tf, D2D_RECT_F { left: r.left + 36.0 * s, top: r.top, right: btn.left - 8.0 * s, bottom: r.bottom }, &br_txt);
            }
            if let Ok(br_ink) = unsafe { rt.CreateSolidColorBrush(&rgba(14, 16, 22, alpha), None) } {
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: btn, radiusX: 7.5 * s, radiusY: 7.5 * s }, &br_acc);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &tr("Open"), tf, btn, &br_ink);
                }
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::HudActionPrimary, rect: btn });
            return;
        }

        let icon = match alert.kind {
            NotchHudKind::Volume => VecIcon::Speaker(2, false),
            NotchHudKind::Muted => VecIcon::Speaker(0, true),
            NotchHudKind::Brightness => VecIcon::Sun,
            NotchHudKind::Power => VecIcon::Bolt,
            NotchHudKind::ShelfDropped => VecIcon::TrayDrop,
            NotchHudKind::ColorPicked => VecIcon::Eyedropper,
            _ => VecIcon::Clock,
        };
        draw_vec_icon(rt, icon, r.left + pad + 7.0 * s, cy, 7.5 * s, &br_acc, s);

        // Interactive action pills for ringing Reminder (`Snooze` / `Done`)
        if alert.kind == NotchHudKind::Reminder {
            let b2_w = 50.0 * s;
            let b1_w = 64.0 * s;
            let bh = 22.0 * s;
            let b2 = D2D_RECT_F { left: r.right - pad - b2_w, top: cy - bh * 0.5, right: r.right - pad, bottom: cy + bh * 0.5 };
            let b1 = D2D_RECT_F { left: b2.left - 5.0 * s - b1_w, top: cy - bh * 0.5, right: b2.left - 5.0 * s, bottom: cy + bh * 0.5 };
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(
                    rt,
                    &alert.value_text,
                    tf,
                    D2D_RECT_F { left: r.left + pad + 20.0 * s, top: r.top, right: b1.left - 6.0 * s, bottom: r.bottom },
                    &br_txt,
                );
            }
            unsafe {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b1, radiusX: 6.5 * s, radiusY: 6.5 * s }, &br_acc);
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b2, radiusX: 6.5 * s, radiusY: 6.5 * s }, &br_trk);
            }
            if let (Some(ref tf), Ok(br_dark)) = (&self.tf_badge, unsafe { rt.CreateSolidColorBrush(&rgba(14, 16, 20, alpha), None) }) {
                draw_d2d_text(rt, &tr("Snooze 5m"), tf, b1, &br_dark);
                draw_d2d_text(rt, &tr("Done"), tf, b2, &br_txt);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::HudActionPrimary, rect: b1 });
            self.hit_rects.push(NotchHitRect { zone: NotchHit::HudActionSecondary, rect: b2 });
            return;
        }

        if let Some(ref tf) = self.tf_sub {
            draw_d2d_text(
                rt,
                &alert.label,
                tf,
                D2D_RECT_F {
                    left: r.left + pad + 20.0 * s,
                    top: r.top,
                    right: if alert.progress.is_some() { r.left + 124.0 * s } else { r.right - pad - 76.0 * s },
                    bottom: r.bottom,
                },
                &br_txt,
            );
        }

        if let Some(p) = alert.progress {
            let p = if self.hud_progress_inited {
                self.hud_progress_display.clamp(0.0, 1.0)
            } else {
                p.clamp(0.0, 1.0)
            };
            let bar_l = r.left + 118.0 * s;
            let bar_r = r.right - pad - 48.0 * s;
            let bar_h = 6.5 * s;
            if bar_r > bar_l + 20.0 * s {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: bar_l,
                                top: cy - bar_h * 0.5,
                                right: bar_r,
                                bottom: cy + bar_h * 0.5,
                            },
                            radiusX: bar_h * 0.5,
                            radiusY: bar_h * 0.5,
                        },
                        &br_trk,
                    );
                }
                let fill_w = (bar_r - bar_l) * p;
                if fill_w > 2.0 * s {
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: bar_l,
                                    top: cy - bar_h * 0.5,
                                    right: bar_l + fill_w,
                                    bottom: cy + bar_h * 0.5,
                                },
                                radiusX: bar_h * 0.5,
                                radiusY: bar_h * 0.5,
                            },
                            &br_acc,
                        );
                    }
                }
            }
        }

        if let Some(ref tf) = self.tf_micro {
            draw_d2d_text(
                rt,
                &alert.value_text,
                tf,
                D2D_RECT_F {
                    left: r.right - pad - if alert.progress.is_some() { 54.0 } else { 78.0 } * s,
                    top: r.top,
                    right: r.right - pad + 4.0 * s,
                    bottom: r.bottom,
                },
                &br_acc,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_expanded_content(
        &mut self,
        rt: &ID2D1DCRenderTarget,
        r: D2D_RECT_F,
        s: f32,
        cfg: &AppConfig,
        accent: (u8, u8, u8),
        alpha: f32,
        dragging_over: bool,
        hero_art_drawn_externally: bool,
    ) {
        // Adaptive per-material surface ink & card hierarchy (tuned for all 8 luxury materials)
        let light = cfg.notch_theme.is_light_surface();
        let (txt_col, sub_col, card_col, card_hov, rim_col) = notch_ink_palette(cfg.notch_theme, alpha);
        let acc_col = rgba(accent.0, accent.1, accent.2, alpha);
        let pill_on = if light { rgba(accent.0, accent.1, accent.2, alpha * 0.20) } else { rgba(accent.0, accent.1, accent.2, alpha * 0.22) };

        let Ok(br_txt) = (unsafe { rt.CreateSolidColorBrush(&txt_col, None) }) else { return };
        let Ok(br_sub) = (unsafe { rt.CreateSolidColorBrush(&sub_col, None) }) else { return };
        let Ok(br_acc) = (unsafe { rt.CreateSolidColorBrush(&acc_col, None) }) else { return };
        let Ok(br_card) = (unsafe { rt.CreateSolidColorBrush(&card_col, None) }) else { return };
        let Ok(br_hov) = (unsafe { rt.CreateSolidColorBrush(&card_hov, None) }) else { return };
        let Ok(br_on) = (unsafe { rt.CreateSolidColorBrush(&pill_on, None) }) else { return };
        let Ok(br_rim) = (unsafe { rt.CreateSolidColorBrush(&rim_col, None) }) else { return };

        // Nano Banana Sheet B #04 — Living Aurora Audio Backdrop: flowing dual-hue silk light ribbons
        // reacting smoothly to album art color & live audio energy!
        let inner_bloom_r = D2D_RECT_F {
            left: r.left + 5.0 * s,
            top: r.top + 5.0 * s,
            right: r.right - 5.0 * s,
            bottom: r.bottom - 5.0 * s,
        };
        // AutumnDeck Plus bespoke expanded interior animations (replace generic aurora ribbons!)
        if cfg.notch_theme.is_plus_only() {
            if let Some(ref d2d) = self.d2d {
                draw_plus_expanded_backdrop(
                    d2d,
                    rt,
                    r,
                    s,
                    cfg.notch_theme,
                    &self.skin_anim,
                    &self.smooth_bands,
                    alpha,
                );
            }
        } else if self.active_tab == NotchTab::Media && (self.snap.media.is_playing || !self.snap.media.title.is_empty()) {
            let (gx, gy, gr) = if self.lyrics_view && cfg.notch_live_lyrics {
                ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.56, 210.0 * s)
            } else {
                (r.left + 92.0 * s, r.top + 104.0 * s, 185.0 * s)
            };
            if let Some(rad_br) = create_radial_glow(
                rt,
                gx,
                gy,
                gr,
                rgba(accent.0, accent.1, accent.2, alpha * if light { 0.14 } else { 0.24 }),
                rgba(accent.0, accent.1, accent.2, 0.0),
            ) {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: inner_bloom_r, radiusX: 22.0 * s, radiusY: 22.0 * s },
                        &rad_br,
                    );
                }
            }
            // Flowing dual-hue aurora silk ribbons behind Now Playing (Nano Banana Sheet B #04!)
            if !light {
                if let Some(ref d2d) = self.d2d {
                    let bass = (self.smooth_bands[0] + self.smooth_bands[1] + self.smooth_bands[2]) / 3.0;
                    draw_living_aurora_ribbons(
                        d2d,
                        rt,
                        inner_bloom_r,
                        s,
                        accent,
                        self.aurora_phase,
                        bass,
                        alpha * if self.snap.media.is_playing { 1.0 } else { 0.45 },
                    );
                }
            }
        } else if self.active_tab == NotchTab::Shelf
            && self.snip_qr.as_ref().and_then(|s| s.decoded_qr.as_ref()).is_some()
            && !self.snip_show_phone_qr
        {
            if let Some(rad_br) = create_radial_glow(
                rt,
                r.left + 88.0 * s,
                r.top + 102.0 * s,
                160.0 * s,
                rgba(52, 211, 153, alpha * 0.16),
                rgba(52, 211, 153, 0.0),
            ) {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: inner_bloom_r, radiusX: 22.0 * s, radiusY: 22.0 * s },
                        &rad_br,
                    );
                }
            }
        }

        // Respect thick CNC bezel inset cleanly on Titanium / Field Aluminum / Walnut / Chroma Metal & Plus skins
        let has_thick_bezel = matches!(
            cfg.notch_theme,
            NotchTheme::HorologyTitanium
                | NotchTheme::ChronoLcd
                | NotchTheme::KineticAurora
                | NotchTheme::ChromaLiquidMetal
        ) || plus_has_thick_bezel(cfg.notch_theme);
        let pad = if has_thick_bezel { 20.0 * s } else { 18.0 * s };
        let is_media_bay = self.active_tab == NotchTab::Media
            && !(self.lyrics_view && cfg.notch_live_lyrics)
            && !self.media_mixer_view;
        let (left_extra, right_extra) = plus_expanded_content_insets_for_tab(cfg.notch_theme, is_media_bay, s);
        let sleek_watch = (r.bottom - r.top) <= 206.0 * s;
        let is_framed_crystal = matches!(
            cfg.notch_theme,
            NotchTheme::SolarisTourbillon
                | NotchTheme::AetherLiquidPrism
                | NotchTheme::CyberneticOledFlux
                | NotchTheme::CelestialBiolume
        );
        let tab_top = r.top + if is_framed_crystal { 16.0 * s } else if has_thick_bezel { 12.0 * s } else { 11.0 * s };
        let tab_h = if sleek_watch { 22.0 * s } else { 24.0 * s };

        // Nano Banana Concept 1 Top Bar: ONE centered whisper-subtle translucent segmented pill (5 spaces: Now · Shelf · Convert · Tools · Cal)
        let tab_icons = [
            (NotchTab::Media, VecIcon::MusicNote),
            (NotchTab::Shelf, VecIcon::TrayDrop),
            (NotchTab::Convert, VecIcon::ConvertArrows),
            (NotchTab::Tools, VecIcon::Sliders),
            (NotchTab::Calendar, VecIcon::CalendarIcon),
        ];
        let seg_slot_w = if left_extra > 80.0 * s { 31.0 * s } else { 34.0 * s };
        let seg_pad = 3.0 * s;
        let seg_total_w = seg_slot_w * 5.0 + seg_pad * 2.0;
        let seg_l = ((r.left + left_extra) + (r.right - right_extra) - seg_total_w) * 0.5;
        let seg_r = D2D_RECT_F {
            left: seg_l,
            top: tab_top,
            right: seg_l + seg_total_w,
            bottom: tab_top + tab_h,
        };
        let seg_rr = D2D1_ROUNDED_RECT { rect: seg_r, radiusX: tab_h * 0.5, radiusY: tab_h * 0.5 };
        if cfg.notch_theme.is_plus_only() {
            draw_plus_control_pill(rt, seg_r, tab_h * 0.5, s, cfg.notch_theme, false, false, alpha);
        } else {
            unsafe {
                rt.FillRoundedRectangle(&seg_rr, &br_card);
                rt.DrawRoundedRectangle(&seg_rr, &br_rim, 0.8 * s, None);
            }
        }
        // Smooth spring-sliding active frosted glass highlight inside the segmented capsule!
        let slide_idx = self.tab_slide_t.clamp(0.0, 4.0);
        let act_x = seg_l + seg_pad + slide_idx * seg_slot_w;
        let act_r = D2D_RECT_F {
            left: act_x,
            top: tab_top + 2.5 * s,
            right: act_x + seg_slot_w,
            bottom: tab_top + tab_h - 2.5 * s,
        };
        let act_rr = D2D1_ROUNDED_RECT { rect: act_r, radiusX: (tab_h - 5.0 * s) * 0.5, radiusY: (tab_h - 5.0 * s) * 0.5 };
        let seg_hi_col = if light { rgba(255, 255, 255, alpha * 0.72) } else { rgba(255, 255, 255, alpha * 0.17) };
        if let Ok(br_seg_act) = unsafe { rt.CreateSolidColorBrush(&seg_hi_col, None) } {
            unsafe {
                rt.FillRoundedRectangle(&act_rr, &br_seg_act);
            }
        }
        for (i, (tab, icon)) in tab_icons.into_iter().enumerate() {
            let is_cur = self.active_tab == tab;
            let hz = NotchHit::Tab(tab);
            let sx0 = seg_l + seg_pad + i as f32 * seg_slot_w;
            let sr = D2D_RECT_F { left: sx0, top: tab_top, right: sx0 + seg_slot_w, bottom: tab_top + tab_h };
            if !is_cur && self.hovered_hit == hz {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: sx0 + 1.0 * s, top: tab_top + 2.5 * s, right: sx0 + seg_slot_w - 1.0 * s, bottom: tab_top + tab_h - 2.5 * s },
                            radiusX: (tab_h - 5.0 * s) * 0.5,
                            radiusY: (tab_h - 5.0 * s) * 0.5,
                        },
                        &br_card,
                    );
                }
            }
            draw_vec_icon(
                rt,
                icon,
                (sr.left + sr.right) * 0.5,
                (sr.top + sr.bottom) * 0.5,
                5.2 * s,
                if is_cur { &br_txt } else { &br_sub },
                s,
            );
            let show_dot = (!is_cur && tab == NotchTab::Shelf && !self.shelf_items.is_empty())
                || (!is_cur && tab == NotchTab::Convert && self.converter.is_busy());
            if show_dot {
                unsafe {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: pt2(sr.right - 6.0 * s, sr.top + 6.0 * s), radiusX: 2.2 * s, radiusY: 2.2 * s },
                        &br_acc,
                    );
                }
            }
            self.hit_rects.push(NotchHitRect { zone: hz, rect: sr });
        }

        // Far-Left: Whisper-quiet active section label (or hover tooltip for Pin!)
        let sec_lbl = if self.hovered_hit == NotchHit::PinToggle {
            if self.pinned_open { tr("Unpin Notch").into_owned() } else { tr("Pin Open").into_owned() }
        } else if self.active_tab == NotchTab::Shelf && !self.shelf_items.is_empty() {
            format!("{} · {}", tr(self.active_tab.label()), self.shelf_items.len())
        } else {
            tr(self.active_tab.label()).into_owned()
        };
        if let Some(ref tf) = self.tf_sub_sm {
            draw_d2d_text(
                rt,
                &sec_lbl,
                tf,
                D2D_RECT_F { left: r.left + pad + left_extra, top: tab_top, right: seg_l - 8.0 * s, bottom: tab_top + tab_h },
                &br_sub,
            );
        }

        // Far-Right: Clean minimal Battery + Pin only (Keep Awake moved into Tools -> Controls as a labeled tile!)
        let mut rx = r.right - pad - right_extra;
        let btn_w = 24.0 * s;

        let pin_r = D2D_RECT_F { left: rx - btn_w, top: tab_top, right: rx, bottom: tab_top + tab_h };
        let pin_rr = D2D1_ROUNDED_RECT { rect: pin_r, radiusX: tab_h * 0.5, radiusY: tab_h * 0.5 };
        unsafe {
            if self.pinned_open {
                rt.FillRoundedRectangle(&pin_rr, &br_on);
            } else if self.hovered_hit == NotchHit::PinToggle {
                rt.FillRoundedRectangle(&pin_rr, &br_hov);
            }
        }
        draw_vec_icon(
            rt,
            VecIcon::Pin(self.pinned_open),
            (pin_r.left + pin_r.right) * 0.5,
            (pin_r.top + pin_r.bottom) * 0.5,
            5.2 * s,
            if self.pinned_open { &br_acc } else { &br_sub },
            s,
        );
        self.hit_rects.push(NotchHitRect { zone: NotchHit::PinToggle, rect: pin_r });
        rx -= btn_w + 6.0 * s;

        // Live Camera (green) / Mic (amber or crimson-muted) privacy indicator dots in expanded header too!
        if self.privacy.cam_active || self.privacy.mic_active {
            let pcy = tab_top + tab_h * 0.5;
            let pulse = 0.72 + 0.28 * (self.aurora_phase * 2.0).sin();
            if self.privacy.cam_active && (rx - seg_r.right) >= 14.0 * s {
                let px = rx - 6.0 * s;
                if let (Ok(br_g), Ok(br_c)) = unsafe {
                    (
                        rt.CreateSolidColorBrush(&rgba(46, 229, 138, alpha * 0.34 * pulse), None),
                        rt.CreateSolidColorBrush(&rgba(46, 229, 138, alpha), None),
                    )
                } {
                    unsafe {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(px, pcy), radiusX: 5.5 * s, radiusY: 5.5 * s }, &br_g);
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(px, pcy), radiusX: 2.9 * s, radiusY: 2.9 * s }, &br_c);
                    }
                }
                rx -= 13.0 * s;
            }
            if self.privacy.mic_active && (rx - seg_r.right) >= 14.0 * s {
                let px = rx - 6.0 * s;
                let (mr, mg, mb) = if self.privacy.mic_muted {
                    (255u8, 69u8, 58u8)
                } else {
                    (255u8, 159u8, 56u8)
                };
                if let (Ok(br_g), Ok(br_m)) = unsafe {
                    (
                        rt.CreateSolidColorBrush(&rgba(mr, mg, mb, alpha * 0.34 * pulse), None),
                        rt.CreateSolidColorBrush(&rgba(mr, mg, mb, alpha), None),
                    )
                } {
                    unsafe {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(px, pcy), radiusX: 5.5 * s, radiusY: 5.5 * s }, &br_g);
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(px, pcy), radiusX: 2.9 * s, radiusY: 2.9 * s }, &br_m);
                    }
                }
                rx -= 13.0 * s;
            }
        }

        // Quiet micro battery text when on battery (< 100%) or laptop battery present
        if self.snap.bat_pct > 0.0 && (rx - seg_r.right) >= 44.0 * s {
            let bat_w = 42.0 * s;
            let bat_r = D2D_RECT_F { left: rx - bat_w, top: tab_top, right: rx, bottom: tab_top + tab_h };
            let bcol = if self.snap.bat_pct <= 20.0 { rgba(255, 92, 82, alpha) } else { rgba(142, 226, 174, alpha * 0.85) };
            if let Ok(br_b) = unsafe { rt.CreateSolidColorBrush(&bcol, None) } {
                let by = (bat_r.top + bat_r.bottom) * 0.5;
                unsafe {
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: bat_r.left + 1.0 * s, top: by - 4.0 * s, right: bat_r.left + 14.0 * s, bottom: by + 4.0 * s },
                            radiusX: 2.0 * s,
                            radiusY: 2.0 * s,
                        },
                        &br_sub,
                        0.9 * s,
                        None,
                    );
                    let fill_w = (9.5 * s * (self.snap.bat_pct / 100.0).clamp(0.1, 1.0)).max(2.0 * s);
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: bat_r.left + 2.8 * s, top: by - 2.3 * s, right: bat_r.left + 2.8 * s + fill_w, bottom: by + 2.3 * s },
                            radiusX: 1.0 * s,
                            radiusY: 1.0 * s,
                        },
                        &br_b,
                    );
                }
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(
                    rt,
                    &format!("{}%", self.snap.bat_pct.round() as i32),
                    tf,
                    D2D_RECT_F { left: bat_r.left + 15.0 * s, top: bat_r.top, right: bat_r.right, bottom: bat_r.bottom },
                    &br_sub,
                );
            }
        }

        let body_r = D2D_RECT_F {
            left: r.left + pad + left_extra,
            top: tab_top + tab_h + if sleek_watch { 8.0 * s } else if is_framed_crystal { 10.0 * s } else if has_thick_bezel { 14.0 * s } else { 13.0 * s },
            right: r.right - pad - right_extra,
            bottom: r.bottom - if is_framed_crystal { 17.0 * s } else if has_thick_bezel { 15.0 * s } else { 13.0 * s },
        };

        match self.active_tab {
            NotchTab::Media => self.draw_tab_media(
                rt,
                body_r,
                s,
                cfg,
                accent,
                alpha,
                hero_art_drawn_externally,
                &br_txt,
                &br_sub,
                &br_acc,
                &br_card,
                &br_hov,
                &br_on,
                &br_rim,
            ),
            NotchTab::Shelf => self.draw_tab_shelf(
                rt,
                body_r,
                s,
                accent,
                alpha,
                dragging_over,
                &br_txt,
                &br_sub,
                &br_acc,
                &br_card,
                &br_hov,
                &br_on,
                &br_rim,
            ),
            NotchTab::Convert => self.draw_tab_convert(
                rt,
                body_r,
                s,
                accent,
                alpha,
                dragging_over,
                &br_txt,
                &br_sub,
                &br_acc,
                &br_card,
                &br_hov,
                &br_on,
                &br_rim,
            ),
            NotchTab::Tools => self.draw_tab_tools(
                rt, body_r, s, cfg, accent, alpha, &br_txt, &br_sub, &br_acc, &br_card, &br_hov, &br_on, &br_rim,
            ),
            NotchTab::Calendar => self.draw_tab_calendar(
                rt, body_r, s, alpha, &br_txt, &br_sub, &br_acc, &br_card, &br_hov, &br_on, &br_rim,
            ),
        }
        if cfg.notch_theme.is_plus_only() {
            draw_plus_under_glass_glare(rt, r, 26.0 * s, s, cfg.notch_theme, is_media_bay, alpha);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_media(
        &mut self,
        rt: &ID2D1DCRenderTarget,
        b: D2D_RECT_F,
        s: f32,
        cfg: &AppConfig,
        accent: (u8, u8, u8),
        alpha: f32,
        hero_art_drawn_externally: bool,
        br_txt: &ID2D1SolidColorBrush,
        br_sub: &ID2D1SolidColorBrush,
        br_acc: &ID2D1SolidColorBrush,
        br_card: &ID2D1SolidColorBrush,
        br_hov: &ID2D1SolidColorBrush,
        br_on: &ID2D1SolidColorBrush,
        br_rim: &ID2D1SolidColorBrush,
    ) {
        let has_media = self.snap.media.is_playing
            || (self.snap.media.title != "Autumn Sanctuary" && !self.snap.media.title.trim().is_empty());

        // Full-Width Per-App Volume Mixer Deck (1-click from Media tab — works both playing & idle!)
        if self.media_mixer_view {
            let mix_card = D2D_RECT_F { left: b.left, top: b.top, right: b.right, bottom: b.bottom };
            let mix_rr = D2D1_ROUNDED_RECT { rect: mix_card, radiusX: 14.0 * s, radiusY: 14.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&mix_rr, br_card);
                rt.DrawRoundedRectangle(&mix_rr, br_rim, 0.85 * s, None);
            }
            let hdr_top = mix_card.top + 7.0 * s;
            let hdr_bot = mix_card.top + 27.0 * s;
            let hdr_title = if self.snap.app_sessions.is_empty() {
                tr("Per-App Volume Mixer").into_owned()
            } else {
                format!("{}  ·  {}", tr("Per-App Volume Mixer"), self.snap.app_sessions.len())
            };
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(
                    rt,
                    &hdr_title,
                    tf,
                    D2D_RECT_F { left: mix_card.left + 14.0 * s, top: hdr_top, right: mix_card.right - 78.0 * s, bottom: hdr_bot },
                    br_txt,
                );
            }
            let back_r = D2D_RECT_F { left: mix_card.right - 70.0 * s, top: hdr_top, right: mix_card.right - 10.0 * s, bottom: hdr_bot };
            let back_rr = D2D1_ROUNDED_RECT { rect: back_r, radiusX: 10.0 * s, radiusY: 10.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&back_rr, if self.hovered_hit == NotchHit::MediaMixerToggle { br_hov } else { br_on });
                rt.DrawRoundedRectangle(&back_rr, br_acc, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                let back_lbl = if has_media { tr("Player") } else { tr("Back") };
                draw_d2d_text(rt, &back_lbl, tf, back_r, br_txt);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::MediaMixerToggle, rect: back_r });

            let foot_h = 22.0 * s;
            let foot_y = mix_card.bottom - foot_h - 7.0 * s;
            let list_top = hdr_bot + 6.0 * s;
            let list_bot = foot_y - 7.0 * s;
            if self.snap.app_sessions.is_empty() {
                if let Some(ref tf) = self.tf_sub_sm {
                    draw_d2d_text(
                        rt,
                        &tr("No active app audio streams yet — play music, video, or voice chat to mix volumes here."),
                        tf,
                        D2D_RECT_F { left: mix_card.left + 16.0 * s, top: list_top + 6.0 * s, right: mix_card.right - 16.0 * s, bottom: list_bot - 6.0 * s },
                        br_sub,
                    );
                }
            } else {
                let show_n = self.snap.app_sessions.len().min(4);
                let gap_y = 5.0 * s;
                let slots_n = show_n.max(3) as f32;
                let row_h = (((list_bot - list_top) - gap_y * (slots_n - 1.0)) / slots_n).max(20.0 * s);
                for i in 0..show_n {
                    let sess = self.snap.app_sessions[i].clone();
                    let ry0 = list_top + i as f32 * (row_h + gap_y);
                    let ry1 = ry0 + row_h;
                    let rcy = (ry0 + ry1) * 0.5;
                    let pill_r = D2D_RECT_F { left: mix_card.left + 10.0 * s, top: ry0, right: mix_card.right - 10.0 * s, bottom: ry1 };
                    let pill_rr = D2D1_ROUNDED_RECT { rect: pill_r, radiusX: 9.0 * s, radiusY: 9.0 * s };
                    unsafe {
                        rt.FillRoundedRectangle(&pill_rr, br_card);
                        rt.DrawRoundedRectangle(&pill_rr, if sess.active_sound { br_acc } else { br_rim }, 0.75 * s, None);
                    }
                    let m_r = D2D_RECT_F { left: pill_r.left + 4.0 * s, top: ry0 + 1.0 * s, right: pill_r.left + 26.0 * s, bottom: ry1 - 1.0 * s };
                    let hz_m = NotchHit::AppMute(i);
                    let lvl = if sess.vol_pct == 0 { 0 } else if sess.vol_pct < 50 { 1 } else { 2 };
                    draw_vec_icon(
                        rt,
                        VecIcon::Speaker(lvl, sess.muted),
                        (m_r.left + m_r.right) * 0.5,
                        rcy,
                        4.8 * s,
                        if sess.muted { br_acc } else if sess.active_sound { br_txt } else { br_sub },
                        s,
                    );
                    self.hit_rects.push(NotchHitRect { zone: hz_m, rect: m_r });

                    // Subtle live-sound indicator dot
                    if sess.active_sound && !sess.muted {
                        unsafe {
                            rt.FillEllipse(
                                &D2D1_ELLIPSE { point: pt2(m_r.right + 3.0 * s, rcy), radiusX: 2.3 * s, radiusY: 2.3 * s },
                                br_acc,
                            );
                        }
                    }
                    let name_l = m_r.right + if sess.active_sound && !sess.muted { 9.0 * s } else { 3.0 * s };
                    let name_r = (pill_r.left + 132.0 * s).min(pill_r.right - 110.0 * s);
                    if let Some(ref tf) = self.tf_sub_sm {
                        draw_d2d_text(
                            rt,
                            &sess.name,
                            tf,
                            D2D_RECT_F { left: name_l, top: ry0, right: name_r, bottom: ry1 },
                            if sess.active_sound { br_txt } else { br_sub },
                        );
                    }
                    let sl_r = D2D_RECT_F { left: name_r + 8.0 * s, top: ry0, right: pill_r.right - 38.0 * s, bottom: ry1 };
                    let trk_h = 4.8 * s;
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: sl_r.left, top: rcy - trk_h * 0.5, right: sl_r.right, bottom: rcy + trk_h * 0.5 },
                                radiusX: trk_h * 0.5,
                                radiusY: trk_h * 0.5,
                            },
                            br_card,
                        );
                    }
                    let frac = if sess.muted { 0.0 } else { sess.vol_pct as f32 / 100.0 };
                    let fx = sl_r.left + (sl_r.right - sl_r.left) * frac;
                    if fx > sl_r.left + 2.0 * s {
                        unsafe {
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F { left: sl_r.left, top: rcy - trk_h * 0.5, right: fx, bottom: rcy + trk_h * 0.5 },
                                    radiusX: trk_h * 0.5,
                                    radiusY: trk_h * 0.5,
                                },
                                if sess.active_sound { br_acc } else { br_txt },
                            );
                        }
                    }
                    unsafe {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE { point: pt2(fx.clamp(sl_r.left + 4.5 * s, sl_r.right - 4.5 * s), rcy), radiusX: 5.0 * s, radiusY: 5.0 * s },
                            if sess.active_sound { br_acc } else { br_txt },
                        );
                    }
                    self.hit_rects.push(NotchHitRect { zone: NotchHit::AppVolSlider(i), rect: sl_r });
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(
                            rt,
                            &format!("{}%", sess.vol_pct),
                            tf,
                            D2D_RECT_F { left: sl_r.right + 2.0 * s, top: ry0, right: pill_r.right - 4.0 * s, bottom: ry1 },
                            br_sub,
                        );
                    }
                }
            }

            // Master Volume footer bar right inside Mixer card
            let m_mute_r = D2D_RECT_F { left: mix_card.left + 10.0 * s, top: foot_y, right: mix_card.left + 32.0 * s, bottom: foot_y + foot_h };
            let spk_lvl = if self.snap.cc.vol_pct == 0 { 0 } else if self.snap.cc.vol_pct < 50 { 1 } else { 2 };
            draw_vec_icon(
                rt,
                VecIcon::Speaker(spk_lvl, self.snap.cc.vol_muted),
                (m_mute_r.left + m_mute_r.right) * 0.5,
                (m_mute_r.top + m_mute_r.bottom) * 0.5,
                5.2 * s,
                if self.snap.cc.vol_muted { br_acc } else { br_sub },
                s,
            );
            self.hit_rects.push(NotchHitRect { zone: NotchHit::VolMute, rect: m_mute_r });
            let master_lbl_r = D2D_RECT_F { left: m_mute_r.right + 2.0 * s, top: foot_y, right: m_mute_r.right + 48.0 * s, bottom: foot_y + foot_h };
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Master"), tf, master_lbl_r, br_sub);
            }
            let out_w = if self.snap.cc.audio_outputs.is_empty() { 0.0 } else { 126.0 * s };
            let m_sl_r = D2D_RECT_F {
                left: master_lbl_r.right + 4.0 * s,
                top: foot_y,
                right: mix_card.right - 10.0 * s - out_w - 36.0 * s,
                bottom: foot_y + foot_h,
            };
            let mcy = (foot_y + foot_y + foot_h) * 0.5;
            let trk_h = 5.0 * s;
            unsafe {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: m_sl_r.left, top: mcy - trk_h * 0.5, right: m_sl_r.right, bottom: mcy + trk_h * 0.5 }, radiusX: trk_h * 0.5, radiusY: trk_h * 0.5 },
                    br_card,
                );
            }
            let mfrac = if self.snap.cc.vol_muted { 0.0 } else { self.snap.cc.vol_pct as f32 / 100.0 };
            let mfx = m_sl_r.left + (m_sl_r.right - m_sl_r.left) * mfrac;
            if mfx > m_sl_r.left + 2.0 * s {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: m_sl_r.left, top: mcy - trk_h * 0.5, right: mfx, bottom: mcy + trk_h * 0.5 }, radiusX: trk_h * 0.5, radiusY: trk_h * 0.5 },
                        br_txt,
                    );
                }
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::VolSlider, rect: m_sl_r });
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &format!("{}%", self.snap.cc.vol_pct), tf, D2D_RECT_F { left: m_sl_r.right + 2.0 * s, top: foot_y, right: m_sl_r.right + 34.0 * s, bottom: foot_y + foot_h }, br_sub);
            }
            if out_w > 0.0 {
                let out_r = D2D_RECT_F { left: mix_card.right - 10.0 * s - out_w, top: foot_y, right: mix_card.right - 10.0 * s, bottom: foot_y + foot_h };
                let out_rr = D2D1_ROUNDED_RECT { rect: out_r, radiusX: foot_h * 0.5, radiusY: foot_h * 0.5 };
                unsafe {
                    rt.FillRoundedRectangle(&out_rr, if self.hovered_hit == NotchHit::AudioOutputCycle { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&out_rr, br_rim, 0.75 * s, None);
                }
                let dev_lbl = self
                    .snap
                    .cc
                    .audio_outputs
                    .iter()
                    .find(|d| d.is_default)
                    .or_else(|| self.snap.cc.audio_outputs.first())
                    .map(|d| shorten_audio_device_name(&d.name))
                    .unwrap_or_else(|| tr("Audio").into_owned());
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &dev_lbl, tf, D2D_RECT_F { left: out_r.left + 8.0 * s, top: out_r.top, right: out_r.right - 6.0 * s, bottom: out_r.bottom }, br_txt);
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::AudioOutputCycle, rect: out_r });
            }
            return;
        }

        // Calm Apple StandBy Hero Card when no media is playing
        if !has_media {
            let act_y = b.bottom - 34.0 * s;
            let hero_r = D2D_RECT_F {
                left: b.left,
                top: b.top + 2.0 * s,
                right: b.right,
                bottom: act_y - 10.0 * s,
            };
            let hero_rr = D2D1_ROUNDED_RECT { rect: hero_r, radiusX: 14.0 * s, radiusY: 14.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&hero_rr, br_card);
                rt.DrawRoundedRectangle(&hero_rr, br_rim, 0.8 * s, None);
            }
            let mid_x = (hero_r.left + hero_r.right) * 0.5;
            let mid_y = (hero_r.top + hero_r.bottom) * 0.5;
            unsafe {
                rt.DrawLine(
                    pt2(mid_x, hero_r.top + 18.0 * s),
                    pt2(mid_x, hero_r.bottom - 18.0 * s),
                    br_rim,
                    0.9 * s,
                    None,
                );
            }

            let clk = format_local_clock(self.snap.use_24h);
            let date_str = format_local_date_short();
            if let Some(ref tf) = self.tf_hero {
                draw_d2d_text(
                    rt,
                    &clk,
                    tf,
                    D2D_RECT_F { left: hero_r.left + 8.0 * s, top: mid_y - 26.0 * s, right: mid_x - 8.0 * s, bottom: mid_y + 4.0 * s },
                    br_txt,
                );
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(
                    rt,
                    &date_str,
                    tf,
                    D2D_RECT_F { left: hero_r.left + 8.0 * s, top: mid_y + 6.0 * s, right: mid_x - 8.0 * s, bottom: mid_y + 24.0 * s },
                    br_sub,
                );
            }

            if let Some(ref dl) = self.active_download {
                let dl_top = dl.file_name.chars().take(20).collect::<String>();
                let dl_sub = format_byte_size(dl.bytes);
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(
                        rt,
                        &dl_top,
                        tf,
                        D2D_RECT_F { left: mid_x + 8.0 * s, top: mid_y - 18.0 * s, right: hero_r.right - 8.0 * s, bottom: mid_y + 2.0 * s },
                        br_acc,
                    );
                    draw_d2d_text(
                        rt,
                        &dl_sub,
                        tf,
                        D2D_RECT_F { left: mid_x + 8.0 * s, top: mid_y + 4.0 * s, right: hero_r.right - 8.0 * s, bottom: mid_y + 22.0 * s },
                        br_sub,
                    );
                }
            } else if self.snap.weather_valid {
                let temp = format!("{}°C", self.snap.weather_temp_c.round() as i32);
                let place = format!("{} · {}", self.snap.weather_cond, self.snap.weather_city);
                if let Some(ref tf) = self.tf_hero {
                    draw_d2d_text(
                        rt,
                        &temp,
                        tf,
                        D2D_RECT_F { left: mid_x + 8.0 * s, top: mid_y - 26.0 * s, right: hero_r.right - 8.0 * s, bottom: mid_y + 4.0 * s },
                        br_acc,
                    );
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(
                        rt,
                        &place,
                        tf,
                        D2D_RECT_F { left: mid_x + 8.0 * s, top: mid_y + 6.0 * s, right: hero_r.right - 8.0 * s, bottom: mid_y + 24.0 * s },
                        br_sub,
                    );
                }
            } else {
                draw_vec_icon(rt, VecIcon::MusicNote, (mid_x + hero_r.right) * 0.5, mid_y - 10.0 * s, 8.0 * s, br_acc, s);
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(
                        rt,
                        &tr("Play any audio or music track"),
                        tf,
                        D2D_RECT_F { left: mid_x + 8.0 * s, top: mid_y + 4.0 * s, right: hero_r.right - 8.0 * s, bottom: mid_y + 24.0 * s },
                        br_sub,
                    );
                }
            }

            // Sleek unified bottom quick-action capsule bar (includes 1-click Per-App Audio Mixer!)
            let gap = 7.0 * s;
            let pills = [
                (NotchHit::MediaMixerToggle, VecIcon::Speaker(2, false), tr("App Mixer").into_owned()),
                (NotchHit::ToolSnipQr, VecIcon::CameraSnip, tr("Scan QR").into_owned()),
                (NotchHit::ToolEyedropper, VecIcon::Eyedropper, tr("Color").into_owned()),
                (NotchHit::ShelfPhoneQrToggle, VecIcon::QrCode, tr("QR Drop").into_owned()),
            ];
            let pw = ((b.right - b.left) - gap * (pills.len() as f32 - 1.0)) / (pills.len() as f32);
            for (i, (hz, ico, lbl)) in pills.into_iter().enumerate() {
                let pr = D2D_RECT_F {
                    left: b.left + i as f32 * (pw + gap),
                    top: act_y,
                    right: b.left + i as f32 * (pw + gap) + pw,
                    bottom: b.bottom - 1.0 * s,
                };
                let prr = D2D1_ROUNDED_RECT { rect: pr, radiusX: 11.0 * s, radiusY: 11.0 * s };
                unsafe {
                    rt.FillRoundedRectangle(&prr, if self.hovered_hit == hz { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&prr, br_rim, 0.8 * s, None);
                }
                draw_vec_icon(rt, ico, pr.left + 17.0 * s, (pr.top + pr.bottom) * 0.5, 5.6 * s, br_acc, s);
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(
                        rt,
                        &lbl,
                        tf,
                        D2D_RECT_F { left: pr.left + 25.0 * s, top: pr.top, right: pr.right - 6.0 * s, bottom: pr.bottom },
                        br_txt,
                    );
                }
                self.hit_rects.push(NotchHitRect { zone: hz, rect: pr });
            }
            return;
        }

        // Apple Music-Style Ambient 3-Line Centered Live Synced Lyrics View (Nano Banana Concept 2 Bottom-Left!)
        if self.lyrics_view && cfg.notch_live_lyrics {
            let live_pos = self.snap.timeline.live_position_secs(self.snap.media.is_playing);
            let lyr_card = D2D_RECT_F { left: b.left, top: b.top, right: b.right, bottom: b.bottom };
            let lyr_rr = D2D1_ROUNDED_RECT { rect: lyr_card, radiusX: 14.0 * s, radiusY: 14.0 * s };
            if let Some(bg_g) = create_horizontal_gradient(
                rt,
                lyr_card.left,
                lyr_card.right,
                rgba(accent.0 / 3, accent.1 / 3, accent.2 / 3, alpha * 0.34),
                rgba(24, 28, 38, alpha * 0.55),
            ) {
                unsafe { rt.FillRoundedRectangle(&lyr_rr, &bg_g); }
            }
            unsafe { rt.DrawRoundedRectangle(&lyr_rr, br_rim, 0.85 * s, None); }

            // Subtle header inside card: Track · Artist + quiet Player toggle pill
            let hdr_r = D2D_RECT_F { left: lyr_card.left + 14.0 * s, top: lyr_card.top + 8.0 * s, right: lyr_card.right - 74.0 * s, bottom: lyr_card.top + 26.0 * s };
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(rt, &format!("{} · {}", self.snap.media.title, self.snap.media.artist), tf, hdr_r, br_sub);
            }
            let back_r = D2D_RECT_F { left: lyr_card.right - 68.0 * s, top: lyr_card.top + 7.0 * s, right: lyr_card.right - 10.0 * s, bottom: lyr_card.top + 27.0 * s };
            let back_rr = D2D1_ROUNDED_RECT { rect: back_r, radiusX: 10.0 * s, radiusY: 10.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&back_rr, if self.hovered_hit == NotchHit::MediaLyricsToggle { br_hov } else { br_card });
                rt.DrawRoundedRectangle(&back_rr, br_rim, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Player"), tf, back_r, br_txt);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::MediaLyricsToggle, rect: back_r });

            // 3 centered Apple Music lyrics lines (dim prev, glowing white current, muted next)
            let (prev_l, primary_txt, next_l) = resolve_lyrics_display_triple(
                self.lyrics_engine.active_data(),
                live_pos,
                self.lyrics_engine.is_loading(),
                self.aurora_phase,
            );
            let ly_mid = (lyr_card.top + 28.0 * s + lyr_card.bottom - 34.0 * s) * 0.5;
            if let (Some(p), Some(ref tf), Ok(br_dim)) = (
                prev_l,
                &self.tf_micro,
                unsafe { rt.CreateSolidColorBrush(&rgba(210, 218, 232, alpha * 0.42), None) },
            ) {
                draw_d2d_text(
                    rt,
                    p,
                    tf,
                    D2D_RECT_F { left: lyr_card.left + 16.0 * s, top: ly_mid - 36.0 * s, right: lyr_card.right - 16.0 * s, bottom: ly_mid - 16.0 * s },
                    &br_dim,
                );
            }
            if let Some(ref tf) = self.tf_lyr_active {
                draw_d2d_text(
                    rt,
                    &primary_txt,
                    tf,
                    D2D_RECT_F { left: lyr_card.left + 16.0 * s, top: ly_mid - 14.0 * s, right: lyr_card.right - 16.0 * s, bottom: ly_mid + 14.0 * s },
                    br_txt,
                );
            }
            if let (Some(nx), Some(ref tf), Ok(br_nxt)) = (
                next_l,
                &self.tf_micro,
                unsafe { rt.CreateSolidColorBrush(&rgba(218, 224, 238, alpha * 0.56), None) },
            ) {
                draw_d2d_text(
                    rt,
                    nx,
                    tf,
                    D2D_RECT_F { left: lyr_card.left + 16.0 * s, top: ly_mid + 16.0 * s, right: lyr_card.right - 16.0 * s, bottom: ly_mid + 36.0 * s },
                    &br_nxt,
                );
            }

            // Minimal centered transport at bottom of Lyrics card
            let foot_cy = lyr_card.bottom - 18.0 * s;
            let cx = (lyr_card.left + lyr_card.right) * 0.5;
            for (hz, icon, bx) in [
                (NotchHit::MediaPrev, VecIcon::PrevTrack, cx - 50.0 * s),
                (NotchHit::MediaPlayPause, if self.snap.media.is_playing { VecIcon::Pause } else { VecIcon::Play }, cx - 15.0 * s),
                (NotchHit::MediaNext, VecIcon::NextTrack, cx + 20.0 * s),
            ] {
                let br = D2D_RECT_F { left: bx, top: foot_cy - 13.0 * s, right: bx + 30.0 * s, bottom: foot_cy + 13.0 * s };
                if self.hovered_hit == hz {
                    unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: 13.0 * s, radiusY: 13.0 * s }, br_hov); }
                }
                draw_vec_icon(rt, icon, (br.left + br.right) * 0.5, foot_cy, 6.8 * s, br_txt, s);
                self.hit_rects.push(NotchHitRect { zone: hz, rect: br });
            }
            return;
        }

        // Nano Banana Concept 1 Luxury Now Playing Hero Layout + Plus Skin Left-Wing Live Instruments!
        if cfg.notch_theme.is_plus_only() {
            if let Some(ref d2d) = self.d2d {
                draw_plus_media_left_instrument(
                    d2d,
                    rt,
                    b,
                    s,
                    cfg.notch_theme,
                    &self.skin_anim,
                    self.snap.cpu_pct,
                    alpha,
                );
            }
        }
        let (media_extra_l, art_box) = plus_expanded_media_layout(cfg.notch_theme, s);
        let art_left = b.left + media_extra_l;
        let art_hit = D2D_RECT_F { left: art_left, top: b.top, right: art_left + art_box, bottom: b.top + art_box };
        if !hero_art_drawn_externally {
            let scaled = art_box * self.art_play_scale;
            let off = (art_box - scaled) * 0.5;
            let art_r = D2D_RECT_F {
                left: art_left + off,
                top: b.top + off,
                right: art_left + off + scaled,
                bottom: b.top + off + scaled,
            };
            let art_rad = if matches!(
                cfg.notch_theme,
                NotchTheme::SolarisTourbillon
                    | NotchTheme::AetherLiquidPrism
                    | NotchTheme::CyberneticOledFlux
                    | NotchTheme::CelestialBiolume
            ) {
                10.5 * s
            } else {
                16.0 * s
            };
            draw_album_art_thumb(
                rt,
                self.cover_bmp.as_ref(),
                art_r,
                art_rad,
                accent,
                alpha * if self.snap.media.is_playing { 1.0 } else { 0.80 },
                self.album_spin,
            );
            if cfg.notch_theme.is_plus_only() {
                draw_plus_art_frame(rt, art_r, art_rad, s, cfg.notch_theme, alpha);
            }
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::FocusMediaArt, rect: art_hit });

        let info_l = art_left + art_box + if media_extra_l > 0.0 { 14.0 * s } else { 18.0 * s };
        let wave_w = if cfg.notch_show_visualizer
            && (self.snap.media.is_playing || cfg.notch_theme.is_plus_only())
            && cfg.notch_theme != NotchTheme::CelestialBiolume
        {
            if cfg.notch_theme == NotchTheme::CyberneticOledFlux {
                76.0 * s
            } else if cfg.notch_theme.is_plus_only() {
                62.0 * s
            } else {
                40.0 * s
            }
        } else {
            0.0
        };
        let title_r = D2D_RECT_F {
            left: info_l,
            top: b.top + 1.0 * s,
            right: b.right - wave_w - 4.0 * s,
            bottom: b.top + 23.0 * s,
        };
        if let Some(ref tf) = self.tf_title {
            let title_disp = marquee_slice(&self.snap.media.title, 40, self.marquee_phase, self.snap.media.is_playing);
            draw_d2d_text(rt, &title_disp, tf, title_r, br_txt);
        }
        if let Some(ref tf) = self.tf_sub {
            draw_d2d_text(
                rt,
                &self.snap.media.artist,
                tf,
                D2D_RECT_F {
                    left: info_l,
                    top: b.top + 23.0 * s,
                    right: b.right - wave_w - 4.0 * s,
                    bottom: b.top + 40.0 * s,
                },
                br_sub,
            );
        }
        if cfg.notch_show_visualizer && (self.snap.media.is_playing || cfg.notch_theme.is_plus_only()) {
            let mut handled = false;
            if cfg.notch_theme.is_plus_only() {
                let viz_span = if cfg.notch_theme == NotchTheme::CyberneticOledFlux { 72.0 * s } else { 58.0 * s };
                handled = draw_plus_visualizer(
                    rt,
                    b.right - viz_span,
                    b.right - 2.0 * s,
                    b.top + 19.0 * s,
                    22.0 * s,
                    s,
                    cfg.notch_theme,
                    &self.smooth_bands,
                    &self.skin_anim,
                    alpha,
                );
            }
            if !handled && self.snap.media.is_playing {
                draw_compact_eq_bars(
                    rt,
                    b.right - 34.0 * s,
                    b.top + 19.0 * s,
                    18.0 * s,
                    s,
                    &self.smooth_bands,
                    br_acc,
                );
            }
        }

        // Ultra-clean timeline scrub rail right under artist
        let seek_y = b.top + 45.0 * s;
        let seek_h = 15.0 * s;
        let dur = self.snap.timeline.duration_secs;
        let live_pos = self.snap.timeline.live_position_secs(self.snap.media.is_playing);
        let seek_frac = self.seek_preview_frac.unwrap_or_else(|| {
            if dur > 0.5 { (live_pos / dur).clamp(0.0, 1.0) } else if self.snap.media.is_playing { 1.0 } else { 0.0 }
        });
        let pos_lbl = if dur > 0.5 { format_mm_ss(seek_frac * dur) } else if self.snap.media.is_playing { "LIVE".to_string() } else { "0:00".to_string() };
        let dur_lbl = if dur > 0.5 { format_mm_ss(dur) } else { String::new() };
        let seek_l = info_l + 32.0 * s;
        let seek_r_edge = if dur > 0.5 { b.right - 32.0 * s } else { b.right - 2.0 * s };

        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(
                rt,
                &pos_lbl,
                tf,
                D2D_RECT_F { left: info_l - 2.0 * s, top: seek_y, right: seek_l - 4.0 * s, bottom: seek_y + seek_h },
                if dur <= 0.5 && self.snap.media.is_playing { br_acc } else { br_sub },
            );
            if !dur_lbl.is_empty() {
                draw_d2d_text(
                    rt,
                    &dur_lbl,
                    tf,
                    D2D_RECT_F { left: seek_r_edge + 4.0 * s, top: seek_y, right: b.right + 2.0 * s, bottom: seek_y + seek_h },
                    br_sub,
                );
            }
        }
        let seek_r = D2D_RECT_F { left: seek_l, top: seek_y, right: seek_r_edge, bottom: seek_y + seek_h };
        let sk_cy = (seek_r.top + seek_r.bottom) * 0.5;
        let sk_h = if self.hovered_hit == NotchHit::SeekBar || self.dragging_seek { 4.8 * s } else { 3.2 * s };
        let sk_x = seek_r.left + (seek_r.right - seek_r.left) * seek_frac;

        let mut plus_scrubber_drawn = false;
        if cfg.notch_theme.is_plus_only() {
            if let Some(ref d2d) = self.d2d {
                let acc_ovr = if cfg.notch_custom_accent_rgb.is_some() || cfg.notch_match_wallpaper {
                    Some(accent)
                } else {
                    None
                };
                plus_scrubber_drawn = draw_plus_scrubber(
                    d2d,
                    rt,
                    seek_r,
                    seek_frac,
                    dur,
                    self.hovered_hit == NotchHit::SeekBar || self.dragging_seek,
                    s,
                    cfg.notch_theme,
                    cfg.notch_progress_style,
                    acc_ovr,
                    &self.skin_anim,
                    alpha,
                );
            }
        }
        if !plus_scrubber_drawn {
        match cfg.notch_progress_style {
            0 => {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: sk_x.max(seek_r.left), top: sk_cy - 1.5 * s, right: seek_r.right, bottom: sk_cy + 1.5 * s },
                            radiusX: 1.5 * s,
                            radiusY: 1.5 * s,
                        },
                        br_card,
                    );
                }
                let played_w = (sk_x - seek_r.left).max(0.0);
                if played_w > 2.0 * s {
                    let segs = ((played_w / (4.0 * s)).ceil() as usize).clamp(4, 56);
                    let amp = 2.4 * s * self.wave_amp;
                    let mut prev = pt2(seek_r.left, sk_cy);
                    for k in 1..=segs {
                        let t = k as f32 / segs as f32;
                        let px = seek_r.left + played_w * t;
                        let env = (t * std::f32::consts::PI).sin().sqrt();
                        let py = sk_cy + (px * 0.24 / s - self.aurora_phase * 4.5).sin() * amp * env;
                        let cur = pt2(px, py);
                        unsafe {
                            rt.DrawLine(prev, cur, if dur > 0.5 { br_acc } else { br_txt }, 2.2 * s, None);
                        }
                        prev = cur;
                    }
                }
            }
            1 => {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: seek_r.left, top: sk_cy - 1.6 * s, right: seek_r.right, bottom: sk_cy + 1.6 * s },
                            radiusX: 1.6 * s,
                            radiusY: 1.6 * s,
                        },
                        br_card,
                    );
                }
                if sk_x > seek_r.left + 2.0 * s {
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: seek_r.left, top: sk_cy - 2.0 * s, right: sk_x, bottom: sk_cy + 2.0 * s },
                                radiusX: 2.0 * s,
                                radiusY: 2.0 * s,
                            },
                            br_acc,
                        );
                    }
                    if self.snap.media.is_playing {
                        for k in 1..=3 {
                            let sx = (sk_x - k as f32 * 5.2 * s).max(seek_r.left);
                            let sy = sk_cy + ((self.aurora_phase * 5.0 + k as f32 * 2.1).sin() * 2.6 * s);
                            unsafe {
                                rt.FillEllipse(
                                    &D2D1_ELLIPSE { point: pt2(sx, sy), radiusX: (1.6 - k as f32 * 0.3) * s, radiusY: (1.6 - k as f32 * 0.3) * s },
                                    br_txt,
                                );
                            }
                        }
                    }
                }
            }
            2 => {
                let bar_count = 34usize;
                let total_w = (seek_r.right - seek_r.left).max(12.0);
                let step = total_w / bar_count as f32;
                let bw = (step * 0.56).clamp(1.6 * s, 3.0 * s);
                for k in 0..bar_count {
                    let frac_k = k as f32 / bar_count as f32;
                    let seed = ((k as f32 * 1.37).sin().abs() * 0.65 + (k as f32 * 0.43).cos().abs() * 0.35).clamp(0.22, 1.0);
                    let bh = (3.5 + seed * 8.0) * s;
                    let bx = seek_r.left + k as f32 * step;
                    let played = frac_k <= seek_frac;
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bx, top: sk_cy - bh * 0.5, right: bx + bw, bottom: sk_cy + bh * 0.5 },
                                radiusX: bw * 0.5,
                                radiusY: bw * 0.5,
                            },
                            if played { br_acc } else { br_card },
                        );
                    }
                }
            }
            _ => {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: seek_r.left, top: sk_cy - sk_h * 0.5, right: seek_r.right, bottom: sk_cy + sk_h * 0.5 },
                            radiusX: sk_h * 0.5,
                            radiusY: sk_h * 0.5,
                        },
                        br_card,
                    );
                }
                if sk_x > seek_r.left + 2.0 * s {
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: seek_r.left, top: sk_cy - sk_h * 0.5, right: sk_x, bottom: sk_cy + sk_h * 0.5 },
                                radiusX: sk_h * 0.5,
                                radiusY: sk_h * 0.5,
                            },
                            if dur > 0.5 { br_txt } else { br_acc },
                        );
                    }
                }
            }
        }
        if dur > 0.5 && cfg.notch_progress_style != 2 {
            let knob_r = if self.hovered_hit == NotchHit::SeekBar { 4.6 * s } else { 3.5 * s };
            unsafe {
                rt.FillEllipse(
                    &D2D1_ELLIPSE { point: pt2(sk_x.clamp(seek_r.left + 3.0 * s, seek_r.right - 3.0 * s), sk_cy), radiusX: knob_r, radiusY: knob_r },
                    br_txt,
                );
            }
        }
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::SeekBar, rect: seek_r });

        // Signature Nano Banana Concept 1 Transport Row:
        // Borderless crisp Prev/Next flanking a pure-white circular Play/Pause hero disc + whisper-clean Lyrics pill!
        let has_live_lyric = cfg.notch_live_lyrics
            && self
                .lyrics_engine
                .active_data()
                .and_then(|d| d.lines_at(live_pos).0)
                .is_some();
        let lyr_w = if cfg.notch_live_lyrics { 52.0 * s } else { 0.0 };
        let body_h = (b.bottom - b.top).max(100.0);
        let ctrl_cy = b.top + if body_h < 152.0 * s { 72.0 * s } else { 82.0 * s };
        if cfg.notch_live_lyrics {
            let lyr_btn = D2D_RECT_F {
                left: b.right - lyr_w,
                top: ctrl_cy - 11.0 * s,
                right: b.right,
                bottom: ctrl_cy + 11.0 * s,
            };
            let lyr_rr = D2D1_ROUNDED_RECT { rect: lyr_btn, radiusX: 11.0 * s, radiusY: 11.0 * s };
            if cfg.notch_theme.is_plus_only() {
                draw_plus_control_pill(
                    rt,
                    lyr_btn,
                    11.0 * s,
                    s,
                    cfg.notch_theme,
                    has_live_lyric,
                    self.hovered_hit == NotchHit::MediaLyricsToggle,
                    alpha,
                );
            } else {
                unsafe {
                    rt.FillRoundedRectangle(
                        &lyr_rr,
                        if self.hovered_hit == NotchHit::MediaLyricsToggle { br_hov } else if has_live_lyric { br_on } else { br_card },
                    );
                    rt.DrawRoundedRectangle(&lyr_rr, if has_live_lyric { br_acc } else { br_rim }, 0.8 * s, None);
                }
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Lyrics"), tf, lyr_btn, if has_live_lyric { br_txt } else { br_sub });
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::MediaLyricsToggle, rect: lyr_btn });
        }

        let ctrl_right = if lyr_w > 0.0 { b.right - lyr_w - 8.0 * s } else { b.right };
        let ctrl_cx = (info_l + ctrl_right) * 0.5;
        let bounce_s = 1.0 + self.btn_bounce * 0.09;

        // Prev track
        let prev_r = D2D_RECT_F { left: ctrl_cx - 60.0 * s, top: ctrl_cy - 16.0 * s, right: ctrl_cx - 26.0 * s, bottom: ctrl_cy + 16.0 * s };
        if cfg.notch_theme.is_plus_only() {
            draw_plus_transport_key(
                rt,
                prev_r,
                s,
                cfg.notch_theme,
                self.hovered_hit == NotchHit::MediaPrev,
                self.pressed_hit == NotchHit::MediaPrev,
                alpha,
            );
        } else if self.hovered_hit == NotchHit::MediaPrev || self.pressed_hit == NotchHit::MediaPrev {
            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: prev_r, radiusX: 16.0 * s, radiusY: 16.0 * s }, br_hov); }
        }
        let prev_br = if cfg.notch_theme == NotchTheme::SolarisTourbillon { br_acc } else { br_txt };
        draw_vec_icon(rt, VecIcon::PrevTrack, (prev_r.left + prev_r.right) * 0.5, ctrl_cy, 7.2 * s, prev_br, s);
        self.hit_rects.push(NotchHitRect { zone: NotchHit::MediaPrev, rect: prev_r });

        // Circular Play/Pause hero button (bespoke sculpted hardware/glass disc on Plus skins!)
        let play_r_rad = 16.5 * s * bounce_s;
        let play_r = D2D_RECT_F { left: ctrl_cx - play_r_rad, top: ctrl_cy - play_r_rad, right: ctrl_cx + play_r_rad, bottom: ctrl_cy + play_r_rad };
        let disc_a = if self.pressed_hit == NotchHit::MediaPlayPause { 0.82 } else if self.hovered_hit == NotchHit::MediaPlayPause { 1.0 } else { 0.95 };
        let plus_glyph = if cfg.notch_theme.is_plus_only() {
            draw_plus_play_disc(
                rt,
                ctrl_cx,
                ctrl_cy,
                play_r_rad,
                s,
                cfg.notch_theme,
                self.hovered_hit == NotchHit::MediaPlayPause,
                self.pressed_hit == NotchHit::MediaPlayPause,
                alpha,
            )
        } else {
            None
        };
        if let Some(glyph_col) = plus_glyph {
            if let Ok(br_ink) = unsafe { rt.CreateSolidColorBrush(&glyph_col, None) } {
                let p_ico = if self.snap.media.is_playing { VecIcon::Pause } else { VecIcon::Play };
                let p_sz = if matches!(
                    cfg.notch_theme,
                    NotchTheme::SolarisTourbillon
                        | NotchTheme::AetherLiquidPrism
                        | NotchTheme::CelestialBiolume
                ) {
                    9.2 * s
                } else {
                    7.6 * s
                };
                draw_vec_icon(rt, p_ico, ctrl_cx + if self.snap.media.is_playing { 0.0 } else { 1.0 * s }, ctrl_cy, p_sz, &br_ink, s);
            }
        } else {
            let (disc_col, glyph_col) = match cfg.notch_theme {
                NotchTheme::SakuraRoseFrost => (rgba(54, 28, 44, alpha * disc_a), rgba(255, 248, 250, alpha)),
                NotchTheme::HorologyTitanium => (rgba(28, 26, 22, alpha * disc_a), rgba(244, 236, 222, alpha)),
                NotchTheme::ChronoLcd => (rgba(24, 27, 32, alpha * disc_a), rgba(250, 252, 255, alpha)),
                _ => (rgba(248, 250, 255, alpha * disc_a), rgba(10, 12, 16, alpha)),
            };
            if let (Ok(br_disc), Ok(br_ink)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&disc_col, None),
                    rt.CreateSolidColorBrush(&glyph_col, None),
                )
            } {
                unsafe {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(ctrl_cx, ctrl_cy), radiusX: play_r_rad, radiusY: play_r_rad }, &br_disc);
                }
                let p_ico = if self.snap.media.is_playing { VecIcon::Pause } else { VecIcon::Play };
                draw_vec_icon(rt, p_ico, ctrl_cx + if self.snap.media.is_playing { 0.0 } else { 0.9 * s }, ctrl_cy, 7.6 * s, &br_ink, s);
            }
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::MediaPlayPause, rect: play_r });

        // Next track
        let next_r = D2D_RECT_F { left: ctrl_cx + 26.0 * s, top: ctrl_cy - 16.0 * s, right: ctrl_cx + 60.0 * s, bottom: ctrl_cy + 16.0 * s };
        if cfg.notch_theme.is_plus_only() {
            draw_plus_transport_key(
                rt,
                next_r,
                s,
                cfg.notch_theme,
                self.hovered_hit == NotchHit::MediaNext,
                self.pressed_hit == NotchHit::MediaNext,
                alpha,
            );
        } else if self.hovered_hit == NotchHit::MediaNext || self.pressed_hit == NotchHit::MediaNext {
            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: next_r, radiusX: 16.0 * s, radiusY: 16.0 * s }, br_hov); }
        }
        let next_br = if cfg.notch_theme == NotchTheme::SolarisTourbillon { br_acc } else { br_txt };
        draw_vec_icon(rt, VecIcon::NextTrack, (next_r.left + next_r.right) * 0.5, ctrl_cy, 7.2 * s, next_br, s);
        self.hit_rects.push(NotchHitRect { zone: NotchHit::MediaNext, rect: next_r });

        // Whisper-clean live lyric line softly tucked above the bottom bar
        if let Some(line) = self.lyrics_engine.active_data().and_then(|d| d.lines_at(live_pos).0) {
            if cfg.notch_live_lyrics {
                if let Some(ref tf) = self.tf_micro {
                    draw_d2d_text(
                        rt,
                        line,
                        tf,
                        D2D_RECT_F { left: b.left + 6.0 * s, top: b.top + 104.0 * s, right: b.right - 6.0 * s, bottom: b.top + 122.0 * s },
                        br_acc,
                    );
                }
            }
        }

        // Bottom Quiet Apple Control Row: Volume Mute + Tactile Pill Slider + 1-Click Mixer Pill + Audio Output Pill
        let foot_y = b.bottom - 24.0 * s;
        let foot_h = 22.0 * s;
        let out_pill_w = if self.snap.cc.audio_outputs.is_empty() {
            0.0
        } else if (b.right - b.left) < 340.0 * s {
            116.0 * s
        } else {
            132.0 * s
        };
        let mix_pill_w = 50.0 * s;
        let mute_r = D2D_RECT_F { left: b.left, top: foot_y, right: b.left + 24.0 * s, bottom: foot_y + foot_h };
        if self.hovered_hit == NotchHit::VolMute || self.snap.cc.vol_muted {
            unsafe {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: mute_r, radiusX: 8.0 * s, radiusY: 8.0 * s },
                    if self.snap.cc.vol_muted { br_on } else { br_hov },
                );
            }
        }
        let spk_lvl = if self.snap.cc.vol_pct == 0 { 0 } else if self.snap.cc.vol_pct < 50 { 1 } else { 2 };
        draw_vec_icon(
            rt,
            VecIcon::Speaker(spk_lvl, self.snap.cc.vol_muted),
            (mute_r.left + mute_r.right) * 0.5,
            (mute_r.top + mute_r.bottom) * 0.5,
            5.8 * s,
            if self.snap.cc.vol_muted { br_acc } else { br_sub },
            s,
        );
        self.hit_rects.push(NotchHitRect { zone: NotchHit::VolMute, rect: mute_r });

        let vol_pct_w = 34.0 * s;
        let right_pills_w = mix_pill_w + if out_pill_w > 0.0 { out_pill_w + 6.0 * s } else { 0.0 };
        let slider_r = D2D_RECT_F {
            left: mute_r.right + 6.0 * s,
            top: foot_y,
            right: (b.right - right_pills_w - vol_pct_w - 8.0 * s).max(mute_r.right + 48.0 * s),
            bottom: foot_y + foot_h,
        };
        let scy = (slider_r.top + slider_r.bottom) * 0.5;
        let trk_h = 5.4 * s;
        let frac = if self.snap.cc.vol_muted { 0.0 } else { self.snap.cc.vol_pct as f32 / 100.0 };
        let mut plus_vol_drawn = false;
        if cfg.notch_theme.is_plus_only() {
            let acc_ovr = if cfg.notch_custom_accent_rgb.is_some() || cfg.notch_match_wallpaper {
                Some(accent)
            } else {
                None
            };
            plus_vol_drawn = draw_plus_volume_bar(rt, slider_r, frac, s, cfg.notch_theme, acc_ovr, alpha);
        }
        if !plus_vol_drawn {
            unsafe {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: slider_r.left, top: scy - trk_h * 0.5, right: slider_r.right, bottom: scy + trk_h * 0.5 },
                        radiusX: trk_h * 0.5,
                        radiusY: trk_h * 0.5,
                    },
                    br_card,
                );
            }
            let fill_x = slider_r.left + (slider_r.right - slider_r.left) * frac;
            if fill_x > slider_r.left + 2.0 * s {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: slider_r.left, top: scy - trk_h * 0.5, right: fill_x, bottom: scy + trk_h * 0.5 },
                            radiusX: trk_h * 0.5,
                            radiusY: trk_h * 0.5,
                        },
                        br_txt,
                    );
                }
            }
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::VolSlider, rect: slider_r });
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(
                rt,
                &format!("{}%", self.snap.cc.vol_pct),
                tf,
                D2D_RECT_F { left: slider_r.right + 2.0 * s, top: foot_y, right: slider_r.right + vol_pct_w, bottom: foot_y + foot_h },
                br_sub,
            );
        }

        // 1-Click Per-App Volume Mixer pill directly on the Media Audio Row!
        let mix_r = D2D_RECT_F {
            left: b.right - right_pills_w,
            top: foot_y,
            right: b.right - right_pills_w + mix_pill_w,
            bottom: foot_y + foot_h,
        };
        let mix_rr = D2D1_ROUNDED_RECT { rect: mix_r, radiusX: foot_h * 0.5, radiusY: foot_h * 0.5 };
        let has_apps = !self.snap.app_sessions.is_empty();
        if cfg.notch_theme.is_plus_only() {
            draw_plus_control_pill(
                rt,
                mix_r,
                foot_h * 0.5,
                s,
                cfg.notch_theme,
                false,
                self.hovered_hit == NotchHit::MediaMixerToggle,
                alpha,
            );
        } else {
            unsafe {
                rt.FillRoundedRectangle(
                    &mix_rr,
                    if self.hovered_hit == NotchHit::MediaMixerToggle { br_hov } else { br_card },
                );
                rt.DrawRoundedRectangle(&mix_rr, if has_apps { br_acc } else { br_rim }, 0.75 * s, None);
            }
        }
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(rt, &tr("Mixer"), tf, mix_r, if has_apps { br_txt } else { br_sub });
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::MediaMixerToggle, rect: mix_r });

        if out_pill_w > 0.0 {
            let out_r = D2D_RECT_F { left: b.right - out_pill_w, top: foot_y, right: b.right, bottom: foot_y + foot_h };
            let out_rr = D2D1_ROUNDED_RECT { rect: out_r, radiusX: foot_h * 0.5, radiusY: foot_h * 0.5 };
            let hz = NotchHit::AudioOutputCycle;
            if cfg.notch_theme.is_plus_only() {
                draw_plus_control_pill(
                    rt,
                    out_r,
                    foot_h * 0.5,
                    s,
                    cfg.notch_theme,
                    false,
                    self.hovered_hit == hz,
                    alpha,
                );
            } else {
                unsafe {
                    rt.FillRoundedRectangle(&out_rr, if self.hovered_hit == hz { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&out_rr, br_rim, 0.75 * s, None);
                }
            }
            let cur_dev = self
                .snap
                .cc
                .audio_outputs
                .iter()
                .find(|d| d.is_default)
                .or_else(|| self.snap.cc.audio_outputs.first());
            let dev_lbl = cur_dev
                .map(|d| shorten_audio_device_name(&d.name))
                .unwrap_or_else(|| tr("Audio").into_owned());
            draw_vec_icon(rt, VecIcon::Speaker(2, false), out_r.left + 13.0 * s, scy, 4.6 * s, br_acc, s);
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(
                    rt,
                    &dev_lbl,
                    tf,
                    D2D_RECT_F { left: out_r.left + 21.0 * s, top: out_r.top, right: out_r.right - 6.0 * s, bottom: out_r.bottom },
                    br_txt,
                );
            }
            self.hit_rects.push(NotchHitRect { zone: hz, rect: out_r });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_shelf(
        &mut self,
        rt: &ID2D1DCRenderTarget,
        b: D2D_RECT_F,
        s: f32,
        accent: (u8, u8, u8),
        alpha: f32,
        dragging_over: bool,
        br_txt: &ID2D1SolidColorBrush,
        br_sub: &ID2D1SolidColorBrush,
        br_acc: &ID2D1SolidColorBrush,
        br_card: &ID2D1SolidColorBrush,
        br_hov: &ID2D1SolidColorBrush,
        br_on: &ID2D1SolidColorBrush,
        br_rim: &ID2D1SolidColorBrush,
    ) {
        let foot_h = 28.0 * s;
        let list_r = D2D_RECT_F {
            left: b.left,
            top: b.top,
            right: b.right,
            bottom: b.bottom - foot_h - 9.0 * s,
        };

        // 1. INSTANT SCREEN-QR DECODED RESULT CARD (Nano Banana Concept 2 Top-Left!)
        if let Some(ref snip_srv) = self.snip_qr {
            if let (Some(ref decoded), false) = (&snip_srv.decoded_qr, self.snip_show_phone_qr) {
                let res_rr = D2D1_ROUNDED_RECT { rect: list_r, radiusX: 14.0 * s, radiusY: 14.0 * s };
                unsafe {
                    rt.FillRoundedRectangle(&res_rr, br_card);
                    rt.DrawRoundedRectangle(&res_rr, br_rim, 0.9 * s, None);
                }

                // Left inside card: rounded preview thumbnail of the scanned QR + glowing emerald checkmark badge!
                let th_sz = 62.0 * s;
                let th_r = D2D_RECT_F {
                    left: list_r.left + 14.0 * s,
                    top: list_r.top + 12.0 * s,
                    right: list_r.left + 14.0 * s + th_sz,
                    bottom: list_r.top + 12.0 * s + th_sz,
                };
                let th_rr = D2D1_ROUNDED_RECT { rect: th_r, radiusX: 10.0 * s, radiusY: 10.0 * s };
                if let Some(ref pbmp) = self.snip_preview_bmp {
                    draw_album_art_thumb(rt, Some(pbmp), th_r, 10.0 * s, (52, 211, 153), alpha, 0.0);
                } else {
                    if let Ok(br_w) = unsafe { rt.CreateSolidColorBrush(&rgba(245, 248, 255, alpha * 0.95), None) } {
                        unsafe { rt.FillRoundedRectangle(&th_rr, &br_w); }
                    }
                    if let Ok(br_k) = unsafe { rt.CreateSolidColorBrush(&rgba(14, 16, 22, alpha), None) } {
                        draw_vec_icon(rt, VecIcon::QrCode, (th_r.left + th_r.right) * 0.5, (th_r.top + th_r.bottom) * 0.5, 16.0 * s, &br_k, s);
                    }
                }
                // Emerald green verified checkmark badge on top-left corner of QR preview
                let bx = th_r.left + 2.0 * s;
                let by = th_r.top + 2.0 * s;
                if let (Ok(br_ok), Ok(br_chk)) = unsafe {
                    (
                        rt.CreateSolidColorBrush(&rgba(46, 204, 138, alpha), None),
                        rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha), None),
                    )
                } {
                    unsafe {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(bx, by), radiusX: 8.5 * s, radiusY: 8.5 * s }, &br_ok);
                        rt.DrawLine(pt2(bx - 3.6 * s, by + 0.2 * s), pt2(bx - 1.0 * s, by + 3.0 * s), &br_chk, 1.8 * s, None);
                        rt.DrawLine(pt2(bx - 1.0 * s, by + 3.0 * s), pt2(bx + 3.8 * s, by - 2.6 * s), &br_chk, 1.8 * s, None);
                    }
                }

                // Right inside card: Emerald "QR Code Decoded" eyebrow + crisp decoded URL / text payload!
                let tx_l = th_r.right + 16.0 * s;
                let tx_r = list_r.right - 14.0 * s;
                if let (Some(ref tf), Ok(br_em)) = (&self.tf_sub_sm, unsafe { rt.CreateSolidColorBrush(&rgba(76, 224, 158, alpha), None) }) {
                    draw_d2d_text(
                        rt,
                        &tr("QR Code Decoded"),
                        tf,
                        D2D_RECT_F { left: tx_l, top: list_r.top + 14.0 * s, right: tx_r, bottom: list_r.top + 30.0 * s },
                        &br_em,
                    );
                }
                if let Some(ref tf) = self.tf_title {
                    draw_d2d_text(
                        rt,
                        decoded,
                        tf,
                        D2D_RECT_F { left: tx_l, top: list_r.top + 32.0 * s, right: tx_r, bottom: list_r.top + 60.0 * s },
                        br_txt,
                    );
                }

                // Signature Nano Banana Concept 2 Dual Pills inside card: [Open Link (Pure White)] [Copy (Glass)]
                let is_url = decoded.trim().starts_with("http://")
                    || decoded.trim().starts_with("https://")
                    || decoded.trim().starts_with("www.");
                let pill_y = list_r.bottom - 38.0 * s;
                let pill_h = 28.0 * s;
                let half_w = ((list_r.right - list_r.left) - 38.0 * s) * 0.5;
                let p1_r = D2D_RECT_F { left: list_r.left + 14.0 * s, top: pill_y, right: list_r.left + 14.0 * s + half_w, bottom: pill_y + pill_h };
                let p2_r = D2D_RECT_F { left: p1_r.right + 10.0 * s, top: pill_y, right: list_r.right - 14.0 * s, bottom: pill_y + pill_h };
                let p1_rr = D2D1_ROUNDED_RECT { rect: p1_r, radiusX: pill_h * 0.5, radiusY: pill_h * 0.5 };
                let p2_rr = D2D1_ROUNDED_RECT { rect: p2_r, radiusX: pill_h * 0.5, radiusY: pill_h * 0.5 };

                if let (Ok(br_white), Ok(br_ink)) = unsafe {
                    (
                        rt.CreateSolidColorBrush(&rgba(248, 250, 255, if self.hovered_hit == NotchHit::SnipDecodedOpen { alpha } else { alpha * 0.94 }), None),
                        rt.CreateSolidColorBrush(&rgba(12, 14, 18, alpha), None),
                    )
                } {
                    unsafe { rt.FillRoundedRectangle(&p1_rr, &br_white); }
                    let p1_lbl = if is_url { tr("Open Link") } else { tr("Copy Text") };
                    if let Some(ref tf) = self.tf_micro {
                        draw_d2d_text(rt, &p1_lbl, tf, p1_r, &br_ink);
                    }
                }
                unsafe {
                    rt.FillRoundedRectangle(&p2_rr, if self.hovered_hit == NotchHit::SnipDecodedCopy { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&p2_rr, br_rim, 0.9 * s, None);
                }
                let p2_lbl = if self.qr_copied_at.is_some() { tr("Copied!") } else { tr("Copy") };
                if let Some(ref tf) = self.tf_micro {
                    draw_d2d_text(rt, &p2_lbl, tf, p2_r, if self.qr_copied_at.is_some() { br_acc } else { br_txt });
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::SnipDecodedOpen, rect: p1_r });
                self.hit_rects.push(NotchHitRect { zone: NotchHit::SnipDecodedCopy, rect: p2_r });

                // Quiet footer strip: [Scan Again] [Share to Phone] [Close]
                let fy = b.bottom - foot_h;
                let b1 = D2D_RECT_F { left: b.left, top: fy, right: b.left + 136.0 * s, bottom: b.bottom };
                let b2 = D2D_RECT_F { left: b1.right + 8.0 * s, top: fy, right: b.right - 88.0 * s, bottom: b.bottom };
                let b3 = D2D_RECT_F { left: b.right - 80.0 * s, top: fy, right: b.right, bottom: b.bottom };
                for (hz, rr_rect, lbl, is_sub) in [
                    (NotchHit::ToolSnipQr, b1, tr("Scan Again"), false),
                    (NotchHit::SnipTogglePhoneQr, b2, tr("Share to Phone"), false),
                    (NotchHit::SnipQrClose, b3, tr("Close QR"), true),
                ] {
                    let rr = D2D1_ROUNDED_RECT { rect: rr_rect, radiusX: foot_h * 0.5, radiusY: foot_h * 0.5 };
                    unsafe {
                        rt.FillRoundedRectangle(&rr, if self.hovered_hit == hz { br_hov } else { br_card });
                        rt.DrawRoundedRectangle(&rr, br_rim, 0.75 * s, None);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &lbl, tf, rr_rect, if is_sub { br_sub } else { br_txt });
                    }
                    self.hit_rects.push(NotchHitRect { zone: hz, rect: rr_rect });
                }
                return;
            }

            // 2. SHARE SNIP TO PHONE QR VIEW (shown when no QR was in the snip OR user clicked "Share to Phone")
            let qr_box = (list_r.bottom - list_r.top - 4.0 * s).min(126.0 * s);
            let qr_r = D2D_RECT_F {
                left: list_r.left + 4.0 * s,
                top: list_r.top + ((list_r.bottom - list_r.top) - qr_box) * 0.5,
                right: list_r.left + 4.0 * s + qr_box,
                bottom: list_r.top + ((list_r.bottom - list_r.top) + qr_box) * 0.5,
            };
            if let (Ok(br_white), Ok(br_blk)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha), None),
                    rt.CreateSolidColorBrush(&rgba(12, 14, 18, alpha), None),
                )
            } {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: qr_r, radiusX: 11.0 * s, radiusY: 11.0 * s },
                        &br_white,
                    );
                }
                let quiet = 8.0 * s;
                let inner = qr_box - quiet * 2.0;
                let cell = inner / snip_srv.qr.size as f32;
                for y in 0..snip_srv.qr.size {
                    for x in 0..snip_srv.qr.size {
                        if snip_srv.qr.get(x, y) {
                            let mx = qr_r.left + quiet + x as f32 * cell;
                            let my = qr_r.top + quiet + y as f32 * cell;
                            unsafe {
                                rt.FillRectangle(
                                    &D2D_RECT_F { left: mx, top: my, right: mx + cell + 0.3, bottom: my + cell + 0.3 },
                                    &br_blk,
                                );
                            }
                        }
                    }
                }
            }
            let tx_l = qr_r.right + 16.0 * s;
            let hdr_txt = if snip_srv.decoded_qr.is_some() {
                tr("Share Snip to Phone")
            } else {
                tr("No QR detected · Share to Phone")
            };
            if let Some(ref tf) = self.tf_title {
                draw_d2d_text(rt, &hdr_txt, tf, D2D_RECT_F { left: tx_l, top: list_r.top + 8.0 * s, right: list_r.right, bottom: list_r.top + 32.0 * s }, br_txt);
            }
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(rt, &snip_srv.url, tf, D2D_RECT_F { left: tx_l, top: list_r.top + 34.0 * s, right: list_r.right, bottom: list_r.top + 54.0 * s }, br_acc);
            }
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(rt, &tr("Scan with phone camera (same Wi-Fi)"), tf, D2D_RECT_F { left: tx_l, top: list_r.top + 58.0 * s, right: list_r.right, bottom: list_r.top + 76.0 * s }, br_sub);
                let meta = format!("{} × {} px • {} • {} saved", snip_srv.width, snip_srv.height, tr("Copied!"), snip_srv.download_count());
                draw_d2d_text(rt, &meta, tf, D2D_RECT_F { left: tx_l, top: list_r.top + 80.0 * s, right: list_r.right, bottom: list_r.top + 98.0 * s }, br_sub);
            }

            let fy = b.bottom - foot_h;
            let has_ocr = snip_srv.ocr_text.as_ref().map(|t| !t.is_empty()).unwrap_or(false);
            let new_r = D2D_RECT_F { left: b.left, top: fy, right: b.left + if has_ocr { 112.0 } else { 142.0 } * s, bottom: b.bottom };
            let mut next_x = new_r.right + 7.0 * s;
            if has_ocr {
                let ocr_r = D2D_RECT_F { left: next_x, top: fy, right: next_x + 124.0 * s, bottom: b.bottom };
                let ocr_rr = D2D1_ROUNDED_RECT { rect: ocr_r, radiusX: foot_h * 0.5, radiusY: foot_h * 0.5 };
                unsafe {
                    rt.FillRoundedRectangle(&ocr_rr, if self.hovered_hit == NotchHit::SnipQrCopyOcr { br_hov } else { br_on });
                    rt.DrawRoundedRectangle(&ocr_rr, br_acc, 0.85 * s, None);
                }
                let ocr_lbl = if self.ocr_copied_at.is_some() { tr("Copied!").into_owned() } else { tr("Copy Text (OCR)").into_owned() };
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &ocr_lbl, tf, ocr_r, br_acc);
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::SnipQrCopyOcr, rect: ocr_r });
                next_x = ocr_r.right + 7.0 * s;
            }
            let cls_w = if has_ocr { 84.0 } else { 104.0 } * s;
            let cls_r = D2D_RECT_F { left: b.right - cls_w, top: fy, right: b.right, bottom: b.bottom };
            let opn_r = D2D_RECT_F { left: next_x, top: fy, right: (cls_r.left - 7.0 * s).max(next_x + 48.0 * s), bottom: b.bottom };
            for (hz, rr_rect, fill_on) in [
                (NotchHit::ToolSnipQr, new_r, true),
                (NotchHit::SnipQrOpenFile, opn_r, false),
                (NotchHit::SnipQrClose, cls_r, false),
            ] {
                let rr = D2D1_ROUNDED_RECT { rect: rr_rect, radiusX: foot_h * 0.5, radiusY: foot_h * 0.5 };
                unsafe {
                    rt.FillRoundedRectangle(&rr, if self.hovered_hit == hz { br_hov } else if fill_on { br_on } else { br_card });
                    rt.DrawRoundedRectangle(&rr, br_rim, 0.75 * s, None);
                }
            }
            draw_vec_icon(rt, VecIcon::CameraSnip, new_r.left + 15.0 * s, (new_r.top + new_r.bottom) * 0.5, 5.2 * s, br_acc, s);
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Scan Again"), tf, D2D_RECT_F { left: new_r.left + 19.0 * s, top: new_r.top, right: new_r.right - 4.0 * s, bottom: new_r.bottom }, br_txt);
                draw_d2d_text(rt, &tr("Open"), tf, opn_r, br_txt);
                draw_d2d_text(rt, &tr("Close QR"), tf, cls_r, br_sub);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolSnipQr, rect: new_r });
            self.hit_rects.push(NotchHitRect { zone: NotchHit::SnipQrOpenFile, rect: opn_r });
            self.hit_rects.push(NotchHitRect { zone: NotchHit::SnipQrClose, rect: cls_r });
            return;
        }

        // 3. WI-FI PHONE DROP SERVER QR MODE
        if let Some(ref srv) = self.phone_drop {
            let qr_box = (list_r.bottom - list_r.top - 4.0 * s).min(126.0 * s);
            let qr_r = D2D_RECT_F {
                left: list_r.left + 4.0 * s,
                top: list_r.top + ((list_r.bottom - list_r.top) - qr_box) * 0.5,
                right: list_r.left + 4.0 * s + qr_box,
                bottom: list_r.top + ((list_r.bottom - list_r.top) + qr_box) * 0.5,
            };
            if let (Ok(br_white), Ok(br_blk)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha), None),
                    rt.CreateSolidColorBrush(&rgba(12, 14, 18, alpha), None),
                )
            } {
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: qr_r, radiusX: 11.0 * s, radiusY: 11.0 * s },
                        &br_white,
                    );
                }
                let quiet = 8.0 * s;
                let inner = qr_box - quiet * 2.0;
                let cell = inner / srv.qr.size as f32;
                for y in 0..srv.qr.size {
                    for x in 0..srv.qr.size {
                        if srv.qr.get(x, y) {
                            let mx = qr_r.left + quiet + x as f32 * cell;
                            let my = qr_r.top + quiet + y as f32 * cell;
                            unsafe {
                                rt.FillRectangle(
                                    &D2D_RECT_F { left: mx, top: my, right: mx + cell + 0.3, bottom: my + cell + 0.3 },
                                    &br_blk,
                                );
                            }
                        }
                    }
                }
            }
            let tx_l = qr_r.right + 16.0 * s;
            if let Some(ref tf) = self.tf_title {
                draw_d2d_text(rt, &tr("Wi-Fi File Share"), tf, D2D_RECT_F { left: tx_l, top: list_r.top + 6.0 * s, right: list_r.right, bottom: list_r.top + 28.0 * s }, br_txt);
            }
            if let Some(ref tf) = self.tf_sub {
                draw_d2d_text(rt, &srv.url, tf, D2D_RECT_F { left: tx_l, top: list_r.top + 30.0 * s, right: list_r.right, bottom: list_r.top + 48.0 * s }, br_acc);
            }
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(rt, &tr("Drop Files & PC Remote • Same Wi-Fi"), tf, D2D_RECT_F { left: tx_l, top: list_r.top + 52.0 * s, right: list_r.right, bottom: list_r.top + 68.0 * s }, br_sub);
                let pc_cnt = srv.shared_file_count();
                let recv = format!("↓ {} {} • ↑ {} PC", self.phone_drop_count, tr("received"), pc_cnt);
                draw_d2d_text(rt, &recv, tf, D2D_RECT_F { left: tx_l, top: list_r.top + 70.0 * s, right: list_r.right, bottom: list_r.top + 86.0 * s }, br_sub);
            }
            let open_r = D2D_RECT_F {
                left: tx_l,
                top: list_r.top + 92.0 * s,
                right: (tx_l + 108.0 * s).min(list_r.right - 4.0 * s),
                bottom: (list_r.top + 114.0 * s).min(list_r.bottom - 2.0 * s),
            };
            let open_rr = D2D1_ROUNDED_RECT { rect: open_r, radiusX: 9.0 * s, radiusY: 9.0 * s };
            unsafe {
                rt.FillRoundedRectangle(
                    &open_rr,
                    if self.hovered_hit == NotchHit::ShelfOpenPhoneFolder { br_hov } else { br_card },
                );
                rt.DrawRoundedRectangle(&open_rr, br_rim, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Open Folder"), tf, open_r, br_txt);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ShelfOpenPhoneFolder, rect: open_r });
        } else if dragging_over {
            // Airy Apple AirDrop Glass Landing Zone while actively dragging files over!
            let drop_rr = D2D1_ROUNDED_RECT { rect: list_r, radiusX: 14.0 * s, radiusY: 14.0 * s };
            let fill_col = rgba(accent.0, accent.1, accent.2, alpha * 0.20);
            if let Ok(br_zone) = unsafe { rt.CreateSolidColorBrush(&fill_col, None) } {
                unsafe {
                    rt.FillRoundedRectangle(&drop_rr, &br_zone);
                    rt.DrawRoundedRectangle(&drop_rr, br_acc, 1.6 * s, None);
                }
            }
            let mid_y = (list_r.top + list_r.bottom) * 0.5;
            draw_vec_icon(rt, VecIcon::TrayDrop, (list_r.left + list_r.right) * 0.5, mid_y - 20.0 * s, 13.0 * s, br_acc, s);
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(rt, &tr("Release to Park in Drop Shelf"), tf, D2D_RECT_F { left: list_r.left + 12.0 * s, top: mid_y + 2.0 * s, right: list_r.right - 12.0 * s, bottom: mid_y + 22.0 * s }, br_acc);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Drag items back out into any app anytime"), tf, D2D_RECT_F { left: list_r.left + 12.0 * s, top: mid_y + 23.0 * s, right: list_r.right - 12.0 * s, bottom: mid_y + 41.0 * s }, br_sub);
            }
        } else {
            // v2.2.9 Smart Clipboard + Quick Snippets + Live OCR Search Bar!
            let cat_h = 21.0 * s;
            let cat_gap = 6.0 * s;
            let total_w = list_r.right - list_r.left;
            let bar_w = (total_w * 0.62).clamp(256.0 * s, 292.0 * s);
            let bar_r = D2D_RECT_F { left: list_r.left, top: list_r.top, right: list_r.left + bar_w, bottom: list_r.top + cat_h };
            let bar_rr = D2D1_ROUNDED_RECT { rect: bar_r, radiusX: cat_h * 0.5, radiusY: cat_h * 0.5 };
            unsafe {
                rt.FillRoundedRectangle(&bar_rr, br_card);
                rt.DrawRoundedRectangle(&bar_rr, br_rim, 0.7 * s, None);
            }
            let tab_w = (bar_w - 4.0 * s) / ShelfFilterTab::ALL.len() as f32;
            for (ti, &ftab) in ShelfFilterTab::ALL.iter().enumerate() {
                let tx0 = bar_r.left + 2.0 * s + ti as f32 * tab_w;
                let tr_rect = D2D_RECT_F { left: tx0, top: bar_r.top + 2.0 * s, right: tx0 + tab_w, bottom: bar_r.bottom - 2.0 * s };
                let fhz = NotchHit::ShelfFilter(ftab);
                let is_sel = self.shelf_filter == ftab;
                if is_sel || self.hovered_hit == fhz {
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: tr_rect, radiusX: (cat_h - 4.0 * s) * 0.5, radiusY: (cat_h - 4.0 * s) * 0.5 },
                            if is_sel { br_on } else { br_hov },
                        );
                    }
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &tr(ftab.label()), tf, tr_rect, if is_sel { br_txt } else { br_sub });
                }
                self.hit_rects.push(NotchHitRect { zone: fhz, rect: tr_rect });
            }

            // Inline Search & OCR Filter Pill on top-right
            let search_r = D2D_RECT_F {
                left: bar_r.right + 7.0 * s,
                top: list_r.top,
                right: list_r.right,
                bottom: list_r.top + cat_h,
            };
            let search_rr = D2D1_ROUNDED_RECT { rect: search_r, radiusX: cat_h * 0.5, radiusY: cat_h * 0.5 };
            unsafe {
                rt.FillRoundedRectangle(&search_rr, if self.shelf_search_focused { br_hov } else { br_card });
                rt.DrawRoundedRectangle(
                    &search_rr,
                    if self.shelf_search_focused { br_acc } else { br_rim },
                    if self.shelf_search_focused { 0.95 * s } else { 0.7 * s },
                    None,
                );
            }
            let scy = (search_r.top + search_r.bottom) * 0.5;
            draw_vec_icon(
                rt,
                VecIcon::Search,
                search_r.left + 11.0 * s,
                scy,
                4.2 * s,
                if self.shelf_search_focused { br_acc } else { br_sub },
                s,
            );
            let has_q = !self.shelf_search.is_empty();
            let clr_q_w = if has_q { 18.0 * s } else { 4.0 * s };
            let q_disp = if !has_q && !self.shelf_search_focused {
                tr("Search / OCR...").into_owned()
            } else if self.shelf_search_focused {
                format!("{}|", self.shelf_search)
            } else {
                self.shelf_search.clone()
            };
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(
                    rt,
                    &q_disp,
                    tf,
                    D2D_RECT_F { left: search_r.left + 19.0 * s, top: search_r.top, right: search_r.right - clr_q_w, bottom: search_r.bottom },
                    if !has_q && !self.shelf_search_focused { br_sub } else { br_txt },
                );
            }
            if has_q {
                let cq_r = D2D_RECT_F { left: search_r.right - 18.0 * s, top: search_r.top + 1.0 * s, right: search_r.right - 2.0 * s, bottom: search_r.bottom - 1.0 * s };
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, "×", tf, cq_r, br_sub);
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::ShelfSearchClear, rect: cq_r });
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ShelfSearchInput, rect: search_r });

            let cards_r = D2D_RECT_F { left: list_r.left, top: bar_r.bottom + cat_gap, right: list_r.right, bottom: list_r.bottom };

            if self.shelf_filter == ShelfFilterTab::Snippets {
                // 1-Click Persistent Quick Snippets & Prompts View
                let q = self.shelf_search.trim().to_ascii_lowercase();
                let matching: Vec<usize> = self
                    .snippets
                    .iter()
                    .enumerate()
                    .filter(|(_, sn)| {
                        q.is_empty()
                            || sn.title.to_ascii_lowercase().contains(&q)
                            || sn.body.to_ascii_lowercase().contains(&q)
                    })
                    .map(|(i, _)| i)
                    .collect();
                if matching.is_empty() {
                    let empty_rr = D2D1_ROUNDED_RECT { rect: cards_r, radiusX: 12.0 * s, radiusY: 12.0 * s };
                    unsafe {
                        rt.FillRoundedRectangle(&empty_rr, br_card);
                        rt.DrawRoundedRectangle(&empty_rr, br_rim, 0.8 * s, None);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &tr("No snippets yet · Copy text and click + Save Clip"), tf, cards_r, br_sub);
                    }
                } else {
                    let gap = 9.0 * s;
                    let card_w = ((cards_r.right - cards_r.left) - gap * 2.0) / 3.0;
                    for (slot, &idx) in matching.iter().take(3).enumerate() {
                        let sn = &self.snippets[idx];
                        let cx0 = cards_r.left + slot as f32 * (card_w + gap);
                        let card_r = D2D_RECT_F { left: cx0, top: cards_r.top, right: cx0 + card_w, bottom: cards_r.bottom };
                        let card_rr = D2D1_ROUNDED_RECT { rect: card_r, radiusX: 12.0 * s, radiusY: 12.0 * s };
                        let chz = NotchHit::ShelfSnippetCopy(idx);
                        let dhz = NotchHit::ShelfSnippetDelete(idx);
                        let copied = self.snippet_copied_idx.map(|(i, _)| i == idx).unwrap_or(false);
                        unsafe {
                            rt.FillRoundedRectangle(&card_rr, if self.hovered_hit == chz { br_hov } else { br_card });
                            rt.DrawRoundedRectangle(&card_rr, if copied { br_acc } else { br_rim }, 0.8 * s, None);
                        }
                        let del_r = D2D_RECT_F { left: card_r.right - 21.0 * s, top: card_r.top + 4.0 * s, right: card_r.right - 4.0 * s, bottom: card_r.top + 21.0 * s };
                        if self.hovered_hit == dhz {
                            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: del_r, radiusX: 8.5 * s, radiusY: 8.5 * s }, br_hov); }
                        }
                        if let Some(ref tf) = self.tf_badge {
                            draw_d2d_text(rt, "×", tf, del_r, br_sub);
                        }
                        if let Some(ref tf) = self.tf_micro {
                            draw_d2d_text(
                                rt,
                                &sn.title,
                                tf,
                                D2D_RECT_F { left: card_r.left + 8.0 * s, top: card_r.top + 6.0 * s, right: del_r.left - 2.0 * s, bottom: card_r.top + 24.0 * s },
                                br_txt,
                            );
                        }
                        let preview_one = sn.body.replace('\n', " ");
                        let preview: String = if preview_one.chars().count() > 42 {
                            format!("{}…", preview_one.chars().take(41).collect::<String>())
                        } else {
                            preview_one
                        };
                        if let Some(ref tf) = self.tf_badge {
                            draw_d2d_text(
                                rt,
                                &preview,
                                tf,
                                D2D_RECT_F { left: card_r.left + 8.0 * s, top: card_r.top + 27.0 * s, right: card_r.right - 8.0 * s, bottom: card_r.bottom - 26.0 * s },
                                br_sub,
                            );
                        }
                        let cpy_r = D2D_RECT_F { left: card_r.left + 10.0 * s, top: card_r.bottom - 22.0 * s, right: card_r.right - 10.0 * s, bottom: card_r.bottom - 5.0 * s };
                        unsafe {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cpy_r, radiusX: 6.0 * s, radiusY: 6.0 * s }, if copied { br_on } else if self.hovered_hit == chz { br_hov } else { br_card });
                        }
                        if let Some(ref tf) = self.tf_badge {
                            let cpy_lbl = if copied { tr("Copied!") } else { tr("Copy") };
                            draw_d2d_text(rt, &cpy_lbl, tf, cpy_r, if copied { br_acc } else { br_txt });
                        }
                        self.hit_rects.push(NotchHitRect { zone: dhz, rect: del_r });
                        self.hit_rects.push(NotchHitRect { zone: chz, rect: card_r });
                    }
                }
            } else if self.shelf_items.is_empty() {
                let drop_rr = D2D1_ROUNDED_RECT { rect: cards_r, radiusX: 12.0 * s, radiusY: 12.0 * s };
                let fill_col = rgba(255, 255, 255, alpha * 0.045);
                if let Ok(br_zone) = unsafe { rt.CreateSolidColorBrush(&fill_col, None) } {
                    unsafe {
                        rt.FillRoundedRectangle(&drop_rr, &br_zone);
                        rt.DrawRoundedRectangle(&drop_rr, br_rim, 0.9 * s, None);
                    }
                }
                let mid_y = (cards_r.top + cards_r.bottom) * 0.5;
                draw_vec_icon(rt, VecIcon::TrayDrop, (cards_r.left + cards_r.right) * 0.5, mid_y - 16.0 * s, 11.5 * s, br_sub, s);
                if let Some(ref tf) = self.tf_micro {
                    draw_d2d_text(rt, &tr("Drag files, screenshots, or links here"), tf, D2D_RECT_F { left: cards_r.left + 12.0 * s, top: mid_y + 1.0 * s, right: cards_r.right - 12.0 * s, bottom: mid_y + 20.0 * s }, br_txt);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &tr("Screenshots auto-index OCR · Switch to Snips for saved prompts"), tf, D2D_RECT_F { left: cards_r.left + 12.0 * s, top: mid_y + 20.0 * s, right: cards_r.right - 12.0 * s, bottom: mid_y + 37.0 * s }, br_sub);
                }
            } else {
                // Sort pinned items first while keeping real indices into `self.shelf_items` for hit zones!
                let mut filtered: Vec<usize> = self
                    .shelf_items
                    .iter()
                    .enumerate()
                    .filter(|(_, it)| it.matches_filter(self.shelf_filter) && it.matches_search(&self.shelf_search))
                    .map(|(i, _)| i)
                    .collect();
                filtered.sort_by_key(|&i| if self.shelf_items[i].pinned { 0u8 } else { 1u8 });

                if filtered.is_empty() {
                    let empty_rr = D2D1_ROUNDED_RECT { rect: cards_r, radiusX: 12.0 * s, radiusY: 12.0 * s };
                    unsafe {
                        rt.FillRoundedRectangle(&empty_rr, br_card);
                        rt.DrawRoundedRectangle(&empty_rr, br_rim, 0.8 * s, None);
                    }
                    let emp_msg = if self.shelf_search.trim().is_empty() {
                        tr("No items in this category")
                    } else {
                        tr("No matching clips or screenshot OCR")
                    };
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &emp_msg, tf, cards_r, br_sub);
                    }
                } else {
                    let gap = 9.0 * s;
                    let card_w = ((cards_r.right - cards_r.left) - gap * 2.0) / 3.0;
                    for (slot, &idx) in filtered.iter().take(3).enumerate() {
                        let item = &self.shelf_items[idx];
                        let cx0 = cards_r.left + slot as f32 * (card_w + gap);
                        let card_r = D2D_RECT_F { left: cx0, top: cards_r.top, right: cx0 + card_w, bottom: cards_r.bottom };
                        let card_rr = D2D1_ROUNDED_RECT { rect: card_r, radiusX: 12.0 * s, radiusY: 12.0 * s };
                        let hz = NotchHit::ShelfItem(idx);
                        unsafe {
                            rt.FillRoundedRectangle(&card_rr, if self.hovered_hit == hz { br_hov } else { br_card });
                            rt.DrawRoundedRectangle(&card_rr, if item.pinned { br_acc } else { br_rim }, 0.8 * s, None);
                        }

                        // Gold Pin toggle on top-left corner + Close micro-button on top-right corner
                        let pin_r = D2D_RECT_F { left: card_r.left + 4.0 * s, top: card_r.top + 4.0 * s, right: card_r.left + 21.0 * s, bottom: card_r.top + 21.0 * s };
                        let phz = NotchHit::ShelfPin(idx);
                        if self.hovered_hit == phz || item.pinned {
                            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: pin_r, radiusX: 8.5 * s, radiusY: 8.5 * s }, if item.pinned { br_on } else { br_hov }); }
                        }
                        draw_vec_icon(rt, VecIcon::Pin(item.pinned), (pin_r.left + pin_r.right) * 0.5, (pin_r.top + pin_r.bottom) * 0.5, 4.4 * s, if item.pinned { br_acc } else { br_sub }, s);

                        let rem_r = D2D_RECT_F { left: card_r.right - 21.0 * s, top: card_r.top + 4.0 * s, right: card_r.right - 4.0 * s, bottom: card_r.top + 21.0 * s };
                        let rhz = NotchHit::ShelfRemove(idx);
                        if self.hovered_hit == rhz {
                            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rem_r, radiusX: 8.5 * s, radiusY: 8.5 * s }, br_hov); }
                        }
                        if let Some(ref tf) = self.tf_badge {
                            draw_d2d_text(rt, "×", tf, rem_r, br_sub);
                        }

                        // Visual center preview: Real Color Swatch square for `#HEX`, WIC thumbnail for files, or sleek category chip!
                        let th_w = 46.0 * s;
                        let th_h = 36.0 * s;
                        let th_l = (card_r.left + card_r.right - th_w) * 0.5;
                        let th_r = D2D_RECT_F { left: th_l, top: card_r.top + 10.0 * s, right: th_l + th_w, bottom: card_r.top + 10.0 * s + th_h };
                        if let Some((cr, cg, cb)) = item.color_rgb {
                            let sw_rr = D2D1_ROUNDED_RECT { rect: th_r, radiusX: 9.0 * s, radiusY: 9.0 * s };
                            if let Ok(br_sw) = unsafe { rt.CreateSolidColorBrush(&rgba(cr, cg, cb, alpha), None) } {
                                unsafe {
                                    rt.FillRoundedRectangle(&sw_rr, &br_sw);
                                    rt.DrawRoundedRectangle(&sw_rr, br_rim, 0.9 * s, None);
                                }
                            }
                        } else if let Some(bmp) = self.shelf_thumbs.get(&item.payload) {
                            draw_album_art_thumb(rt, Some(bmp), th_r, 8.0 * s, accent, alpha, 0.0);
                        } else {
                            let th_rr = D2D1_ROUNDED_RECT { rect: th_r, radiusX: 9.0 * s, radiusY: 9.0 * s };
                            unsafe {
                                rt.FillRoundedRectangle(&th_rr, br_on);
                                rt.DrawRoundedRectangle(&th_rr, br_rim, 0.75 * s, None);
                            }
                            if let Some(ref tf) = self.tf_badge {
                                draw_d2d_text(rt, &item.ext_badge, tf, th_r, br_acc);
                            }
                        }
                        if item.ocr_text.is_some() {
                            let ocr_b = D2D_RECT_F { left: th_r.right - 22.0 * s, top: th_r.bottom - 12.0 * s, right: th_r.right + 4.0 * s, bottom: th_r.bottom + 1.0 * s };
                            unsafe {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: ocr_b, radiusX: 4.5 * s, radiusY: 4.5 * s }, br_on);
                                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: ocr_b, radiusX: 4.5 * s, radiusY: 4.5 * s }, br_acc, 0.65 * s, None);
                            }
                            if let Some(ref tf) = self.tf_badge {
                                draw_d2d_text(rt, "OCR", tf, ocr_b, br_acc);
                            }
                        }

                        // Title centered below preview
                        if let Some(ref tf) = self.tf_badge {
                            draw_d2d_text(
                                rt,
                                &item.display_name,
                                tf,
                                D2D_RECT_F { left: card_r.left + 7.0 * s, top: th_r.bottom + 5.0 * s, right: card_r.right - 7.0 * s, bottom: th_r.bottom + 21.0 * s },
                                br_txt,
                            );
                        }

                        // Clean bottom micro-action split: [Open] [Copy]
                        let act_y0 = card_r.bottom - 22.0 * s;
                        let act_y1 = card_r.bottom - 5.0 * s;
                        if item.is_file {
                            let mid = (card_r.left + card_r.right) * 0.5;
                            let open_r = D2D_RECT_F { left: card_r.left + 7.0 * s, top: act_y0, right: mid - 2.5 * s, bottom: act_y1 };
                            let cpy_r = D2D_RECT_F { left: mid + 2.5 * s, top: act_y0, right: card_r.right - 7.0 * s, bottom: act_y1 };
                            let ohz = NotchHit::ShelfOpen(idx);
                            let chz = NotchHit::ShelfCopy(idx);
                            unsafe {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: open_r, radiusX: 6.0 * s, radiusY: 6.0 * s }, if self.hovered_hit == ohz { br_hov } else { br_card });
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cpy_r, radiusX: 6.0 * s, radiusY: 6.0 * s }, if self.hovered_hit == chz { br_hov } else { br_card });
                            }
                            if let Some(ref tf) = self.tf_badge {
                                draw_d2d_text(rt, &tr("Open"), tf, open_r, br_txt);
                                draw_d2d_text(rt, &tr("Copy"), tf, cpy_r, br_sub);
                            }
                            self.hit_rects.push(NotchHitRect { zone: ohz, rect: open_r });
                            self.hit_rects.push(NotchHitRect { zone: chz, rect: cpy_r });
                        } else {
                            let cpy_r = D2D_RECT_F { left: card_r.left + 10.0 * s, top: act_y0, right: card_r.right - 10.0 * s, bottom: act_y1 };
                            let chz = NotchHit::ShelfCopy(idx);
                            unsafe {
                                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: cpy_r, radiusX: 6.0 * s, radiusY: 6.0 * s }, if self.hovered_hit == chz { br_hov } else { br_card });
                            }
                            if let Some(ref tf) = self.tf_badge {
                                draw_d2d_text(rt, &tr("Copy"), tf, cpy_r, br_txt);
                            }
                            self.hit_rects.push(NotchHitRect { zone: chz, rect: cpy_r });
                        }
                        self.hit_rects.push(NotchHitRect { zone: phz, rect: pin_r });
                        self.hit_rects.push(NotchHitRect { zone: rhz, rect: rem_r });
                        self.hit_rects.push(NotchHitRect { zone: hz, rect: card_r });
                    }
                }
            }
        }

        // Sleek Footer: [Scan Screen QR] | [Phone QR & Remote] | [+ Paste / + Save Clip] | [Clear]
        let fy = b.bottom - foot_h;
        let in_snips = self.shelf_filter == ShelfFilterTab::Snippets;
        let show_clear = !self.shelf_items.is_empty() && !in_snips;
        let clr_w = if show_clear { 64.0 * s } else { 0.0 };
        let gap = 7.0 * s;
        let avail_w = (b.right - b.left) - clr_w - if show_clear { gap } else { 0.0 };
        let w_scan = avail_w * 0.37;
        let w_qr = avail_w * 0.35;
        let scan_r = D2D_RECT_F { left: b.left, top: fy, right: b.left + w_scan, bottom: b.bottom };
        let qr_r = D2D_RECT_F { left: scan_r.right + gap, top: fy, right: scan_r.right + gap + w_qr, bottom: b.bottom };
        let add_r = D2D_RECT_F { left: qr_r.right + gap, top: fy, right: b.left + avail_w, bottom: b.bottom };
        let qr_on = self.phone_drop.is_some();
        let add_hz = if in_snips { NotchHit::ShelfSnippetAddClip } else { NotchHit::ShelfAddClip };

        for (hz, rr_rect, is_acc) in [
            (NotchHit::ToolSnipQr, scan_r, true),
            (NotchHit::ShelfPhoneQrToggle, qr_r, qr_on),
            (add_hz, add_r, in_snips),
        ] {
            let rr = D2D1_ROUNDED_RECT { rect: rr_rect, radiusX: foot_h * 0.5, radiusY: foot_h * 0.5 };
            unsafe {
                rt.FillRoundedRectangle(&rr, if self.hovered_hit == hz { br_hov } else if is_acc { br_on } else { br_card });
                rt.DrawRoundedRectangle(&rr, if is_acc { br_acc } else { br_rim }, 0.8 * s, None);
            }
        }
        draw_vec_icon(rt, VecIcon::CameraSnip, scan_r.left + 15.0 * s, (fy + b.bottom) * 0.5, 5.2 * s, br_acc, s);
        draw_vec_icon(rt, VecIcon::QrCode, qr_r.left + 15.0 * s, (fy + b.bottom) * 0.5, 5.2 * s, if qr_on { br_acc } else { br_txt }, s);
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(rt, &tr("Scan Screen QR"), tf, D2D_RECT_F { left: scan_r.left + 21.0 * s, top: fy, right: scan_r.right - 4.0 * s, bottom: b.bottom }, br_txt);
            let qr_lbl = if qr_on { tr("Close Remote") } else { tr("Phone QR / Remote") };
            draw_d2d_text(rt, &qr_lbl, tf, D2D_RECT_F { left: qr_r.left + 21.0 * s, top: fy, right: qr_r.right - 4.0 * s, bottom: b.bottom }, if qr_on { br_acc } else { br_txt });
            let add_lbl = if in_snips { tr("+ Save Clip") } else { tr("+ Paste Img / Clip") };
            draw_d2d_text(rt, &add_lbl, tf, add_r, if in_snips { br_acc } else { br_sub });
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolSnipQr, rect: scan_r });
        self.hit_rects.push(NotchHitRect { zone: NotchHit::ShelfPhoneQrToggle, rect: qr_r });
        self.hit_rects.push(NotchHitRect { zone: add_hz, rect: add_r });

        if show_clear {
            let clr_r = D2D_RECT_F { left: b.right - clr_w, top: fy, right: b.right, bottom: b.bottom };
            let clr_rr = D2D1_ROUNDED_RECT { rect: clr_r, radiusX: foot_h * 0.5, radiusY: foot_h * 0.5 };
            unsafe {
                rt.FillRoundedRectangle(&clr_rr, if self.hovered_hit == NotchHit::ShelfClearAll { br_hov } else { br_card });
                rt.DrawRoundedRectangle(&clr_rr, br_rim, 0.75 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Clear All"), tf, clr_r, br_sub);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ShelfClearAll, rect: clr_r });
        }
    }

    /// Dedicated Offline + Auto-Detect Multi-Format File Converter Tab (`NotchTab::Convert`).
    #[allow(clippy::too_many_arguments)]
    fn draw_tab_convert(
        &mut self,
        rt: &ID2D1DCRenderTarget,
        b: D2D_RECT_F,
        s: f32,
        accent: (u8, u8, u8),
        alpha: f32,
        dragging_over: bool,
        br_txt: &ID2D1SolidColorBrush,
        br_sub: &ID2D1SolidColorBrush,
        br_acc: &ID2D1SolidColorBrush,
        br_card: &ID2D1SolidColorBrush,
        br_hov: &ID2D1SolidColorBrush,
        br_on: &ID2D1SolidColorBrush,
        br_rim: &ID2D1SolidColorBrush,
    ) {
        let foot_h = 26.0 * s;
        let main_r = D2D_RECT_F {
            left: b.left,
            top: b.top,
            right: b.right,
            bottom: b.bottom - foot_h - 8.0 * s,
        };
        let is_light = unsafe { br_txt.GetColor().r < 0.5 };
        let job_state = self.converter.snapshot_state();

        if dragging_over || self.convert_sources.is_empty() {
            // Clean landing zone: Drop file or Pick File (+ 1-click Shelf file chips if available!)
            let shelf_files: Vec<(usize, String, String)> = self
                .shelf_items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.is_file)
                .take(3)
                .map(|(i, it)| (i, it.ext_badge.clone(), it.display_name.clone()))
                .collect();
            let quick_h = if !dragging_over && !shelf_files.is_empty() { 26.0 * s } else { 0.0 };
            let drop_r = D2D_RECT_F {
                left: main_r.left,
                top: main_r.top,
                right: main_r.right,
                bottom: main_r.bottom - if quick_h > 0.0 { quick_h + 7.0 * s } else { 0.0 },
            };
            let drop_rr = D2D1_ROUNDED_RECT { rect: drop_r, radiusX: 14.0 * s, radiusY: 14.0 * s };
            let fill_c = if dragging_over {
                rgba(accent.0, accent.1, accent.2, alpha * 0.22)
            } else {
                unsafe { br_card.GetColor() }
            };
            if let Ok(br_zone) = unsafe { rt.CreateSolidColorBrush(&fill_c, None) } {
                unsafe {
                    rt.FillRoundedRectangle(&drop_rr, &br_zone);
                    rt.DrawRoundedRectangle(
                        &drop_rr,
                        if dragging_over { br_acc } else { br_rim },
                        if dragging_over { 1.6 * s } else { 0.9 * s },
                        None,
                    );
                }
            }

            let cy = (drop_r.top + drop_r.bottom) * 0.5;
            let pick_w = 104.0 * s;
            let pick_h = 28.0 * s;
            let pick_r = D2D_RECT_F {
                left: drop_r.right - 14.0 * s - pick_w,
                top: cy - pick_h * 0.5,
                right: drop_r.right - 14.0 * s,
                bottom: cy + pick_h * 0.5,
            };
            let ico_x = drop_r.left + 26.0 * s;
            draw_vec_icon(rt, VecIcon::ConvertArrows, ico_x, cy, 10.5 * s, br_acc, s);
            let title = if dragging_over {
                tr("Drop File to Convert Instantly")
            } else {
                tr("Drop any file here to convert")
            };
            let sub = tr("Images · PDF · Docs · YAML/SRT · Video/Audio · Batch");
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(
                    rt,
                    &title,
                    tf,
                    D2D_RECT_F { left: drop_r.left + 46.0 * s, top: cy - 17.0 * s, right: pick_r.left - 8.0 * s, bottom: cy + 2.0 * s },
                    if dragging_over { br_acc } else { br_txt },
                );
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(
                    rt,
                    &sub,
                    tf,
                    D2D_RECT_F { left: drop_r.left + 46.0 * s, top: cy + 2.0 * s, right: pick_r.left - 8.0 * s, bottom: cy + 19.0 * s },
                    br_sub,
                );
            }
            let pick_rr = D2D1_ROUNDED_RECT { rect: pick_r, radiusX: pick_h * 0.5, radiusY: pick_h * 0.5 };
            unsafe {
                rt.FillRoundedRectangle(&pick_rr, if self.hovered_hit == NotchHit::ConvertPickFile { br_hov } else { br_on });
                rt.DrawRoundedRectangle(&pick_rr, br_acc, 0.9 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Pick File"), tf, pick_r, br_txt);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ConvertPickFile, rect: pick_r });

            // Quick 1-click Shelf file chips right below landing card!
            if quick_h > 0.0 {
                let qy = drop_r.bottom + 7.0 * s;
                let lbl_w = 72.0 * s;
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(
                        rt,
                        &tr("From Shelf:"),
                        tf,
                        D2D_RECT_F { left: main_r.left, top: qy, right: main_r.left + lbl_w, bottom: qy + quick_h },
                        br_sub,
                    );
                }
                let gap = 6.0 * s;
                let avail = (main_r.right - (main_r.left + lbl_w)).max(60.0 * s);
                let cnt = shelf_files.len().max(1) as f32;
                let cw = (avail - gap * (cnt - 1.0)) / cnt;
                for (slot, (idx, ext, name)) in shelf_files.into_iter().enumerate() {
                    let cx0 = main_r.left + lbl_w + slot as f32 * (cw + gap);
                    let cr = D2D_RECT_F { left: cx0, top: qy, right: cx0 + cw, bottom: qy + quick_h };
                    let hz = NotchHit::ConvertUseShelf(idx);
                    let crr = D2D1_ROUNDED_RECT { rect: cr, radiusX: quick_h * 0.5, radiusY: quick_h * 0.5 };
                    unsafe {
                        rt.FillRoundedRectangle(&crr, if self.hovered_hit == hz { br_hov } else { br_card });
                        rt.DrawRoundedRectangle(&crr, br_rim, 0.75 * s, None);
                    }
                    let chip_txt = format!("{} · {}", ext, name);
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(
                            rt,
                            &chip_txt,
                            tf,
                            D2D_RECT_F { left: cr.left + 8.0 * s, top: cr.top, right: cr.right - 8.0 * s, bottom: cr.bottom },
                            br_txt,
                        );
                    }
                    self.hit_rects.push(NotchHitRect { zone: hz, rect: cr });
                }
            }
        } else if !self.convert_sources.is_empty() {
            // Active file(s) selected: Source header strip + valid target format grid / live status!
            let card_rr = D2D1_ROUNDED_RECT { rect: main_r, radiusX: 14.0 * s, radiusY: 14.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&card_rr, br_card);
                rt.DrawRoundedRectangle(&card_rr, br_rim, 0.85 * s, None);
            }

            let pad_in = 10.0 * s;
            let hdr_h = 26.0 * s;
            let hdr_y = main_r.top + 8.0 * s;
            let is_batch = self.convert_sources.len() > 1;
            let ext_badge = if is_batch {
                format!("{}x", self.convert_sources.len())
            } else {
                self.convert_sources[0]
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("FILE")
                    .to_ascii_uppercase()
            };
            let title_str = if is_batch {
                let total_b: u64 = self
                    .convert_sources
                    .iter()
                    .filter_map(|p| std::fs::metadata(p).ok().map(|m| m.len()))
                    .sum();
                if total_b > 0 {
                    format!("{} files · {}", self.convert_sources.len(), format_byte_size(total_b))
                } else {
                    format!("{} files selected", self.convert_sources.len())
                }
            } else {
                let src_path = &self.convert_sources[0];
                let fname = src_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("File");
                let sz_str = std::fs::metadata(src_path)
                    .map(|m| format_byte_size(m.len()))
                    .unwrap_or_default();
                if sz_str.is_empty() {
                    fname.to_string()
                } else {
                    format!("{} · {}", fname, sz_str)
                }
            };

            let bdg_r = D2D_RECT_F { left: main_r.left + pad_in, top: hdr_y + 2.0 * s, right: main_r.left + pad_in + 46.0 * s, bottom: hdr_y + hdr_h - 2.0 * s };
            let bdg_rr = D2D1_ROUNDED_RECT { rect: bdg_r, radiusX: 7.0 * s, radiusY: 7.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&bdg_rr, br_on);
                rt.DrawRoundedRectangle(&bdg_rr, br_acc, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &ext_badge, tf, bdg_r, br_acc);
            }

            let clr_r = D2D_RECT_F { left: main_r.right - pad_in - 22.0 * s, top: hdr_y + 2.0 * s, right: main_r.right - pad_in, bottom: hdr_y + hdr_h - 2.0 * s };
            let chg_r = D2D_RECT_F { left: clr_r.left - 62.0 * s, top: hdr_y + 2.0 * s, right: clr_r.left - 5.0 * s, bottom: hdr_y + hdr_h - 2.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: chg_r, radiusX: 8.0 * s, radiusY: 8.0 * s }, if self.hovered_hit == NotchHit::ConvertPickFile { br_hov } else { br_card });
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: chg_r, radiusX: 8.0 * s, radiusY: 8.0 * s }, br_rim, 0.7 * s, None);
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: clr_r, radiusX: 8.0 * s, radiusY: 8.0 * s }, if self.hovered_hit == NotchHit::ConvertClearFile { br_hov } else { br_card });
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Change"), tf, chg_r, br_sub);
                draw_d2d_text(rt, "×", tf, clr_r, br_sub);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ConvertPickFile, rect: chg_r });
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ConvertClearFile, rect: clr_r });

            let total_pages = (self.convert_targets.len().max(1) + 7) / 8;
            if self.convert_page >= total_pages {
                self.convert_page = total_pages.saturating_sub(1);
            }
            let show_pager = total_pages > 1
                && matches!(job_state, ConvertJobState::Idle)
                && self.convert_prompt_tool.is_none();
            let mut title_right = chg_r.left - 6.0 * s;
            if show_pager {
                let next_r = D2D_RECT_F { left: chg_r.left - 24.0 * s, top: hdr_y + 2.0 * s, right: chg_r.left - 5.0 * s, bottom: hdr_y + hdr_h - 2.0 * s };
                let pg_lbl_r = D2D_RECT_F { left: next_r.left - 24.0 * s, top: hdr_y + 2.0 * s, right: next_r.left, bottom: hdr_y + hdr_h - 2.0 * s };
                let prev_r = D2D_RECT_F { left: pg_lbl_r.left - 19.0 * s, top: hdr_y + 2.0 * s, right: pg_lbl_r.left, bottom: hdr_y + hdr_h - 2.0 * s };
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: prev_r, radiusX: 7.0 * s, radiusY: 7.0 * s }, if self.hovered_hit == NotchHit::ConvertPagePrev { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: prev_r, radiusX: 7.0 * s, radiusY: 7.0 * s }, br_rim, 0.7 * s, None);
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: next_r, radiusX: 7.0 * s, radiusY: 7.0 * s }, if self.hovered_hit == NotchHit::ConvertPageNext { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: next_r, radiusX: 7.0 * s, radiusY: 7.0 * s }, br_rim, 0.7 * s, None);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, "‹", tf, prev_r, br_txt);
                    draw_d2d_text(rt, &format!("{}/{}", self.convert_page + 1, total_pages), tf, pg_lbl_r, br_sub);
                    draw_d2d_text(rt, "›", tf, next_r, br_txt);
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::ConvertPagePrev, rect: prev_r });
                self.hit_rects.push(NotchHitRect { zone: NotchHit::ConvertPageNext, rect: next_r });
                title_right = prev_r.left - 6.0 * s;
            }

            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(
                    rt,
                    &title_str,
                    tf,
                    D2D_RECT_F { left: bdg_r.right + 8.0 * s, top: hdr_y, right: title_right, bottom: hdr_y + hdr_h },
                    br_txt,
                );
            }

            let inner_r = D2D_RECT_F {
                left: main_r.left + pad_in,
                top: hdr_y + hdr_h + 7.0 * s,
                right: main_r.right - pad_in,
                bottom: main_r.bottom - 9.0 * s,
            };

            match job_state {
                ConvertJobState::Running { target_label } => {
                    let msg = format!("{} {}...", tr("Converting to"), target_label);
                    if let Some(ref tf) = self.tf_micro {
                        draw_d2d_text(
                            rt,
                            &msg,
                            tf,
                            D2D_RECT_F { left: inner_r.left, top: inner_r.top + 8.0 * s, right: inner_r.right, bottom: inner_r.top + 30.0 * s },
                            br_txt,
                        );
                    }
                    let bar_y = inner_r.top + 42.0 * s;
                    let bar_h = 6.0 * s;
                    let bar_w = (inner_r.right - inner_r.left).max(40.0 * s);
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: inner_r.left, top: bar_y, right: inner_r.right, bottom: bar_y + bar_h }, radiusX: bar_h * 0.5, radiusY: bar_h * 0.5 },
                            br_card,
                        );
                    }
                    let slide = ((self.aurora_phase * 0.85).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                    let seg_w = bar_w * 0.34;
                    let sx0 = inner_r.left + (bar_w - seg_w) * slide;
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: sx0, top: bar_y, right: sx0 + seg_w, bottom: bar_y + bar_h }, radiusX: bar_h * 0.5, radiusY: bar_h * 0.5 },
                            br_acc,
                        );
                    }
                }
                ConvertJobState::Installing { detail, .. } => {
                    if let Some(ref tf) = self.tf_micro {
                        draw_d2d_text(
                            rt,
                            &detail,
                            tf,
                            D2D_RECT_F { left: inner_r.left, top: inner_r.top + 8.0 * s, right: inner_r.right, bottom: inner_r.top + 30.0 * s },
                            br_acc,
                        );
                    }
                    let bar_y = inner_r.top + 42.0 * s;
                    let bar_h = 6.0 * s;
                    let bar_w = (inner_r.right - inner_r.left).max(40.0 * s);
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: inner_r.left, top: bar_y, right: inner_r.right, bottom: bar_y + bar_h }, radiusX: bar_h * 0.5, radiusY: bar_h * 0.5 },
                            br_card,
                        );
                    }
                    let slide = ((self.aurora_phase * 0.65).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                    let seg_w = bar_w * 0.30;
                    let sx0 = inner_r.left + (bar_w - seg_w) * slide;
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: sx0, top: bar_y, right: sx0 + seg_w, bottom: bar_y + bar_h }, radiusX: bar_h * 0.5, radiusY: bar_h * 0.5 },
                            br_acc,
                        );
                    }
                }
                ConvertJobState::Done { summary, .. } => {
                    let ok_bg = rgba(34, 197, 94, alpha * if is_light { 0.16 } else { 0.20 });
                    let ok_fg = if is_light { rgba(18, 128, 62, alpha) } else { rgba(110, 240, 162, alpha) };
                    if let (Ok(br_ok_bg), Ok(br_ok_fg)) = unsafe {
                        (rt.CreateSolidColorBrush(&ok_bg, None), rt.CreateSolidColorBrush(&ok_fg, None))
                    } {
                        let ok_r = D2D_RECT_F { left: inner_r.left, top: inner_r.top, right: inner_r.right, bottom: inner_r.bottom - 32.0 * s };
                        unsafe {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: ok_r, radiusX: 10.0 * s, radiusY: 10.0 * s }, &br_ok_bg);
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: ok_r, radiusX: 10.0 * s, radiusY: 10.0 * s }, &br_ok_fg, 0.9 * s, None);
                        }
                        if let Some(ref tf) = self.tf_micro {
                            draw_d2d_text(rt, &summary, tf, ok_r, &br_ok_fg);
                        }
                    }
                    let by = inner_r.bottom - 26.0 * s;
                    let gap = 7.0 * s;
                    let bw = ((inner_r.right - inner_r.left) - gap * 2.0) / 3.0;
                    for (i, (hz, lbl, prim)) in [
                        (NotchHit::ConvertOpenOutput, tr("Open File"), true),
                        (NotchHit::ConvertOpenFolder, tr("Show in Folder"), false),
                        (NotchHit::ConvertResetStatus, tr("Convert Again"), false),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let bx = inner_r.left + i as f32 * (bw + gap);
                        let br = D2D_RECT_F { left: bx, top: by, right: bx + bw, bottom: inner_r.bottom };
                        let brr = D2D1_ROUNDED_RECT { rect: br, radiusX: 11.0 * s, radiusY: 11.0 * s };
                        unsafe {
                            rt.FillRoundedRectangle(&brr, if self.hovered_hit == hz { br_hov } else if prim { br_on } else { br_card });
                            rt.DrawRoundedRectangle(&brr, if prim { br_acc } else { br_rim }, 0.8 * s, None);
                        }
                        if let Some(ref tf) = self.tf_badge {
                            draw_d2d_text(rt, &lbl, tf, br, if prim { br_txt } else { br_sub });
                        }
                        self.hit_rects.push(NotchHitRect { zone: hz, rect: br });
                    }
                }
                ConvertJobState::Error { message } => {
                    let er_bg = rgba(239, 68, 68, alpha * if is_light { 0.14 } else { 0.20 });
                    let er_fg = if is_light { rgba(185, 28, 28, alpha) } else { rgba(255, 146, 142, alpha) };
                    if let (Ok(br_eb), Ok(br_ef)) = unsafe {
                        (rt.CreateSolidColorBrush(&er_bg, None), rt.CreateSolidColorBrush(&er_fg, None))
                    } {
                        let er_r = D2D_RECT_F { left: inner_r.left, top: inner_r.top, right: inner_r.right, bottom: inner_r.bottom - 30.0 * s };
                        unsafe {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: er_r, radiusX: 10.0 * s, radiusY: 10.0 * s }, &br_eb);
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: er_r, radiusX: 10.0 * s, radiusY: 10.0 * s }, &br_ef, 0.85 * s, None);
                        }
                        if let Some(ref tf) = self.tf_badge {
                            draw_d2d_text(rt, &message, tf, er_r, &br_ef);
                        }
                    }
                    let back_r = D2D_RECT_F { left: inner_r.left, top: inner_r.bottom - 24.0 * s, right: inner_r.right, bottom: inner_r.bottom };
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: back_r, radiusX: 10.0 * s, radiusY: 10.0 * s }, if self.hovered_hit == NotchHit::ConvertResetStatus { br_hov } else { br_card });
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: back_r, radiusX: 10.0 * s, radiusY: 10.0 * s }, br_rim, 0.8 * s, None);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &tr("Back to Formats"), tf, back_r, br_txt);
                    }
                    self.hit_rects.push(NotchHitRect { zone: NotchHit::ConvertResetStatus, rect: back_r });
                }
                ConvertJobState::Idle => {
                    if let Some(tool) = self.convert_prompt_tool {
                        // 1-click installer prompt for optional local power engine (FFmpeg or LibreOffice)
                        let desc = match tool {
                            MissingTool::Ffmpeg => tr("Install free local FFmpeg to unlock Video, Audio, GIF & WebP"),
                            MissingTool::LibreOffice => tr("Install free LibreOffice (or MS Office) for Office documents"),
                        };
                        if let Some(ref tf) = self.tf_badge {
                            draw_d2d_text(
                                rt,
                                &desc,
                                tf,
                                D2D_RECT_F { left: inner_r.left, top: inner_r.top + 4.0 * s, right: inner_r.right, bottom: inner_r.top + 28.0 * s },
                                br_txt,
                            );
                        }
                        let by = inner_r.bottom - 28.0 * s;
                        let inst_r = D2D_RECT_F { left: inner_r.left, top: by, right: inner_r.right - 92.0 * s, bottom: inner_r.bottom };
                        let back_r = D2D_RECT_F { left: inst_r.right + 8.0 * s, top: by, right: inner_r.right, bottom: inner_r.bottom };
                        let ihz = NotchHit::ConvertInstallTool(tool);
                        unsafe {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: inst_r, radiusX: 12.0 * s, radiusY: 12.0 * s }, if self.hovered_hit == ihz { br_hov } else { br_on });
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: inst_r, radiusX: 12.0 * s, radiusY: 12.0 * s }, br_acc, 0.95 * s, None);
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: back_r, radiusX: 12.0 * s, radiusY: 12.0 * s }, if self.hovered_hit == NotchHit::ConvertResetStatus { br_hov } else { br_card });
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: back_r, radiusX: 12.0 * s, radiusY: 12.0 * s }, br_rim, 0.8 * s, None);
                        }
                        let inst_lbl = format!("{} {} (Free)", tr("Install"), tool.display_name());
                        if let Some(ref tf) = self.tf_badge {
                            draw_d2d_text(rt, &inst_lbl, tf, inst_r, br_txt);
                            draw_d2d_text(rt, &tr("Back"), tf, back_r, br_sub);
                        }
                        self.hit_rects.push(NotchHitRect { zone: ihz, rect: inst_r });
                        self.hit_rects.push(NotchHitRect { zone: NotchHit::ConvertResetStatus, rect: back_r });
                    } else {
                        // Crisp paginated 2x4 grid of ONLY valid target format pills for this file/batch!
                        let cols = 4usize;
                        let rows = 2usize;
                        let page_cap = cols * rows;
                        let start_idx = self.convert_page * page_cap;
                        let gap_x = 7.0 * s;
                        let gap_y = 7.0 * s;
                        let cell_w = ((inner_r.right - inner_r.left) - gap_x * (cols as f32 - 1.0)) / cols as f32;
                        let cell_h = ((inner_r.bottom - inner_r.top) - gap_y * (rows as f32 - 1.0)) / rows as f32;
                        for (slot, tgt) in self.convert_targets.iter().skip(start_idx).take(page_cap).enumerate() {
                            let global_idx = start_idx + slot;
                            let c = slot % cols;
                            let r_i = slot / cols;
                            let x0 = inner_r.left + c as f32 * (cell_w + gap_x);
                            let y0 = inner_r.top + r_i as f32 * (cell_h + gap_y);
                            let pr = D2D_RECT_F { left: x0, top: y0, right: x0 + cell_w, bottom: y0 + cell_h };
                            let prr = D2D1_ROUNDED_RECT { rect: pr, radiusX: 10.0 * s, radiusY: 10.0 * s };
                            let hz = NotchHit::ConvertTarget(global_idx);
                            let ready = tgt.needs_tool.is_none();
                            unsafe {
                                rt.FillRoundedRectangle(
                                    &prr,
                                    if self.hovered_hit == hz {
                                        br_hov
                                    } else if ready && global_idx == 0 {
                                        br_on
                                    } else {
                                        br_card
                                    },
                                );
                                rt.DrawRoundedRectangle(
                                    &prr,
                                    if ready && global_idx == 0 { br_acc } else { br_rim },
                                    if ready && global_idx == 0 { 0.9 * s } else { 0.75 * s },
                                    None,
                                );
                            }
                            let lbl = if ready {
                                format!("→ {}", tgt.label)
                            } else {
                                format!("→ {} +", tgt.label)
                            };
                            if let Some(ref tf) = self.tf_badge {
                                draw_d2d_text(rt, &lbl, tf, pr, if ready { br_txt } else { br_sub });
                            }
                            self.hit_rects.push(NotchHitRect { zone: hz, rect: pr });
                        }
                    }
                }
            }
        }

        // Bottom quiet footer: Local engines summary + [Pick File] + [Converted Folder]
        let fy = b.bottom - foot_h;
        let f_dir_w = 112.0 * s;
        let f_dir_r = D2D_RECT_F { left: b.right - f_dir_w, top: fy, right: b.right, bottom: b.bottom };
        let f_dir_rr = D2D1_ROUNDED_RECT { rect: f_dir_r, radiusX: foot_h * 0.5, radiusY: foot_h * 0.5 };
        unsafe {
            rt.FillRoundedRectangle(&f_dir_rr, if self.hovered_hit == NotchHit::ConvertOpenFolder { br_hov } else { br_card });
            rt.DrawRoundedRectangle(&f_dir_rr, br_rim, 0.75 * s, None);
        }
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(rt, &tr("Output Folder"), tf, f_dir_r, br_txt);
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::ConvertOpenFolder, rect: f_dir_r });

        let eng_txt = format!("Offline · {}", self.converter.caps.summary_badges());
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(
                rt,
                &eng_txt,
                tf,
                D2D_RECT_F { left: b.left + 2.0 * s, top: fy, right: f_dir_r.left - 8.0 * s, bottom: b.bottom },
                br_sub,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_tools(
        &mut self,
        rt: &ID2D1DCRenderTarget,
        b: D2D_RECT_F,
        s: f32,
        cfg: &AppConfig,
        accent: (u8, u8, u8),
        alpha: f32,
        br_txt: &ID2D1SolidColorBrush,
        br_sub: &ID2D1SolidColorBrush,
        br_acc: &ID2D1SolidColorBrush,
        br_card: &ID2D1SolidColorBrush,
        br_hov: &ID2D1SolidColorBrush,
        br_on: &ID2D1SolidColorBrush,
        br_rim: &ID2D1SolidColorBrush,
    ) {
        let light = cfg.notch_theme.is_light_surface();

        // BATCH 3A: FULL-WIDTH CAMERA-ALIGNED TELEPROMPTER (Nano Banana Sheet C #01!)
        if self.tools_subview == ToolsSubView::Teleprompter {
            let ctrl_h = 28.0 * s;
            let stage_r = D2D_RECT_F { left: b.left, top: b.top, right: b.right, bottom: b.bottom - ctrl_h - 8.0 * s };
            let stage_rr = D2D1_ROUNDED_RECT { rect: stage_r, radiusX: 14.0 * s, radiusY: 14.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&stage_rr, br_card);
                rt.DrawRoundedRectangle(&stage_rr, br_rim, 0.9 * s, None);
            }

            let (prev_line, cur_line, next_line, prog) = self.teleprompter.visible_triple(&cfg.notch_teleprompter_script);
            let st_h = stage_r.bottom - stage_r.top;
            let cy = stage_r.top + st_h * 0.50;
            let pad_x = 18.0 * s;
            let dim_col = if light { rgba(108, 72, 90, alpha * 0.45) } else { rgba(190, 198, 214, alpha * 0.44) };
            if let Ok(br_dim) = unsafe { rt.CreateSolidColorBrush(&dim_col, None) } {
                if let Some(ref tf) = self.tf_micro {
                    if !prev_line.is_empty() {
                        draw_d2d_text(
                            rt,
                            &prev_line,
                            tf,
                            D2D_RECT_F { left: stage_r.left + pad_x, top: stage_r.top + 10.0 * s, right: stage_r.right - pad_x, bottom: cy - 16.0 * s },
                            &br_dim,
                        );
                    }
                    if !next_line.is_empty() {
                        draw_d2d_text(
                            rt,
                            &next_line,
                            tf,
                            D2D_RECT_F { left: stage_r.left + pad_x, top: cy + 16.0 * s, right: stage_r.right - pad_x, bottom: stage_r.bottom - 12.0 * s },
                            &br_dim,
                        );
                    }
                }
            }
            if let Some(ref tf) = self.tf_lyr_active {
                draw_d2d_text(
                    rt,
                    &cur_line,
                    tf,
                    D2D_RECT_F { left: stage_r.left + pad_x, top: cy - 18.0 * s, right: stage_r.right - pad_x, bottom: cy + 18.0 * s },
                    br_txt,
                );
            }
            // Subtle progress hairline along bottom of script box
            let bar_l = stage_r.left + 16.0 * s;
            let bar_r = stage_r.right - 16.0 * s;
            let bar_y = stage_r.bottom - 6.0 * s;
            unsafe {
                rt.DrawLine(pt2(bar_l, bar_y), pt2(bar_r, bar_y), br_rim, 2.0 * s, None);
                rt.DrawLine(pt2(bar_l, bar_y), pt2(bar_l + (bar_r - bar_l) * prog, bar_y), br_acc, 2.2 * s, None);
            }

            // Sleek floating control bar underneath: [ ← ] [ ▶/⏸ ] [ −  140 WPM  + ] [ Share-Safe ] [ ↺ ] [ Paste Script ]
            let fy = b.bottom - ctrl_h;
            let mut x = b.left;
            let gap = 5.0 * s;
            let draw_tp_btn = |rt: &ID2D1DCRenderTarget, rect: D2D_RECT_F, lbl: &str, active: bool, hovered: bool| {
                let rr = D2D1_ROUNDED_RECT { rect, radiusX: 9.0 * s, radiusY: 9.0 * s };
                unsafe {
                    rt.FillRoundedRectangle(&rr, if active { br_on } else if hovered { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&rr, if active { br_acc } else { br_rim }, 0.85 * s, None);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, lbl, tf, rect, if active { br_acc } else { br_txt });
                }
            };

            let back_r = D2D_RECT_F { left: x, top: fy, right: x + 36.0 * s, bottom: b.bottom };
            draw_tp_btn(rt, back_r, "←", false, self.hovered_hit == NotchHit::ToolsSetView(ToolsSubView::Studio));
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolsSetView(ToolsSubView::Studio), rect: back_r });
            x = back_r.right + gap;

            let play_r = D2D_RECT_F { left: x, top: fy, right: x + 56.0 * s, bottom: b.bottom };
            draw_tp_btn(rt, play_r, if self.teleprompter.playing { "❚❚" } else { "▶" }, self.teleprompter.playing, self.hovered_hit == NotchHit::CreatorTeleprompterPlayPause);
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorTeleprompterPlayPause, rect: play_r });
            x = play_r.right + gap;

            let slow_r = D2D_RECT_F { left: x, top: fy, right: x + 26.0 * s, bottom: b.bottom };
            draw_tp_btn(rt, slow_r, "−", false, self.hovered_hit == NotchHit::CreatorTeleprompterWpm(-20));
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorTeleprompterWpm(-20), rect: slow_r });
            x = slow_r.right + 3.0 * s;

            let wpm_r = D2D_RECT_F { left: x, top: fy, right: x + 64.0 * s, bottom: b.bottom };
            unsafe {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: wpm_r, radiusX: 9.0 * s, radiusY: 9.0 * s }, br_card);
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: wpm_r, radiusX: 9.0 * s, radiusY: 9.0 * s }, br_rim, 0.75 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &format!("{} WPM", cfg.notch_teleprompter_wpm), tf, wpm_r, br_txt);
            }
            x = wpm_r.right + 3.0 * s;

            let fast_r = D2D_RECT_F { left: x, top: fy, right: x + 26.0 * s, bottom: b.bottom };
            draw_tp_btn(rt, fast_r, "+", false, self.hovered_hit == NotchHit::CreatorTeleprompterWpm(20));
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorTeleprompterWpm(20), rect: fast_r });
            x = fast_r.right + gap;

            let rst_r = D2D_RECT_F { left: x, top: fy, right: x + 28.0 * s, bottom: b.bottom };
            draw_tp_btn(rt, rst_r, "↺", false, self.hovered_hit == NotchHit::CreatorTeleprompterRestart);
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorTeleprompterRestart, rect: rst_r });
            x = rst_r.right + gap;

            let hide_r = D2D_RECT_F { left: x, top: fy, right: x + 84.0 * s, bottom: b.bottom };
            let hide_lbl = if cfg.notch_teleprompter_hide_share { tr("Share-Safe") } else { tr("Visible") };
            draw_tp_btn(rt, hide_r, &hide_lbl, cfg.notch_teleprompter_hide_share, self.hovered_hit == NotchHit::CreatorTeleprompterHideShare);
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorTeleprompterHideShare, rect: hide_r });
            x = hide_r.right + gap;

            let paste_r = D2D_RECT_F { left: x, top: fy, right: b.right, bottom: b.bottom };
            draw_tp_btn(rt, paste_r, &tr("Paste Script"), false, self.hovered_hit == NotchHit::CreatorTeleprompterPaste);
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorTeleprompterPaste, rect: paste_r });
            return;
        }

        // BATCH 3B: CREATOR SUITE 2x2 BENTO (Edge Light · H.264 MP4 Recorder · Teleprompter · Privacy Cloak)
        if self.tools_subview == ToolsSubView::Studio {
            let hdr_h = 22.0 * s;
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(rt, &tr("Studio Tools"), tf, D2D_RECT_F { left: b.left + 2.0 * s, top: b.top, right: b.right - 178.0 * s, bottom: b.top + hdr_h }, br_sub);
            }
            // Segmented sub-view pill: [ Controls | Mixer | Studio ]
            let tabs = [
                (ToolsSubView::Controls, tr("Controls")),
                (ToolsSubView::Mixer, tr("Mixer")),
                (ToolsSubView::Studio, tr("Studio")),
            ];
            let seg_w = 56.0 * s;
            let seg_gap = 4.0 * s;
            let mut sx = b.right - (seg_w * 3.0 + seg_gap * 2.0);
            for (sv, lbl) in tabs {
                let sr = D2D_RECT_F { left: sx, top: b.top, right: sx + seg_w, bottom: b.top + hdr_h };
                let srr = D2D1_ROUNDED_RECT { rect: sr, radiusX: 11.0 * s, radiusY: 11.0 * s };
                let act = self.tools_subview == sv;
                let hz = NotchHit::ToolsSetView(sv);
                unsafe {
                    rt.FillRoundedRectangle(&srr, if act { br_on } else if self.hovered_hit == hz { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&srr, if act { br_acc } else { br_rim }, 0.8 * s, None);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &lbl, tf, sr, if act { br_acc } else { br_sub });
                }
                self.hit_rects.push(NotchHitRect { zone: hz, rect: sr });
                sx += seg_w + seg_gap;
            }

            let grid_t = b.top + hdr_h + 7.0 * s;
            let col_gap = 8.0 * s;
            let row_gap = 8.0 * s;
            let cw = ((b.right - b.left) - col_gap) * 0.5;
            let ch = ((b.bottom - grid_t) - row_gap) * 0.5;

            // CARD 1 (Top-Left): EDGE LIGHT (Webcam Ring Light — Nano Banana Sheet C #02!)
            let c1 = D2D_RECT_F { left: b.left, top: grid_t, right: b.left + cw, bottom: grid_t + ch };
            let c1_rr = D2D1_ROUNDED_RECT { rect: c1, radiusX: 13.0 * s, radiusY: 13.0 * s };
            let el_on = self.edge_light.is_active();
            let (kr, kg, kb) = kelvin_warmth_rgb(cfg.notch_edge_light_warmth);
            unsafe {
                rt.FillRoundedRectangle(&c1_rr, if el_on { br_on } else { br_card });
                rt.DrawRoundedRectangle(&c1_rr, if el_on { br_acc } else { br_rim }, 0.85 * s, None);
            }
            // Top half toggles Edge Light on/off + live Kelvin preview strip
            let el_top = D2D_RECT_F { left: c1.left + 8.0 * s, top: c1.top + 5.0 * s, right: c1.right - 8.0 * s, bottom: c1.top + 30.0 * s };
            if let Ok(br_k) = unsafe { rt.CreateSolidColorBrush(&rgba(kr, kg, kb, alpha), None) } {
                let sw = D2D_RECT_F { left: el_top.left, top: el_top.top + 5.0 * s, right: el_top.left + 14.0 * s, bottom: el_top.top + 19.0 * s };
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sw, radiusX: 5.0 * s, radiusY: 5.0 * s }, &br_k);
                }
            }
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(rt, &tr("Edge Light"), tf, D2D_RECT_F { left: el_top.left + 20.0 * s, top: el_top.top, right: el_top.right - 42.0 * s, bottom: el_top.bottom }, br_txt);
            }
            let el_badge = D2D_RECT_F { left: el_top.right - 38.0 * s, top: el_top.top + 3.0 * s, right: el_top.right, bottom: el_top.bottom - 3.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: el_badge, radiusX: 8.0 * s, radiusY: 8.0 * s }, if el_on { br_acc } else { br_card });
            }
            if let (Some(ref tf), Ok(br_ink)) = (&self.tf_badge, unsafe { rt.CreateSolidColorBrush(&rgba(16, 18, 24, alpha), None) }) {
                draw_d2d_text(rt, if el_on { "ON" } else { "OFF" }, tf, el_badge, if el_on { &br_ink } else { br_sub });
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorEdgeLightToggle, rect: el_top });

            // Bottom half: [ Cool ] [ Day ] [ Warm ] + [ − ] [ + ] thickness stepper
            let row_b_t = c1.bottom - 26.0 * s;
            let row_b_b = c1.bottom - 5.0 * s;
            let mut ex = c1.left + 8.0 * s;
            for (lbl, temp_val, is_sel) in [
                (tr("Cool"), -80i8, cfg.notch_edge_light_warmth <= -30),
                (tr("Day"), 0i8, cfg.notch_edge_light_warmth > -30 && cfg.notch_edge_light_warmth < 30),
                (tr("Warm"), 80i8, cfg.notch_edge_light_warmth >= 30),
            ] {
                let chip = D2D_RECT_F { left: ex, top: row_b_t, right: ex + 44.0 * s, bottom: row_b_b };
                let hz = NotchHit::CreatorEdgeLightTemp(temp_val);
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: chip, radiusX: 6.5 * s, radiusY: 6.5 * s }, if is_sel { br_on } else if self.hovered_hit == hz { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: chip, radiusX: 6.5 * s, radiusY: 6.5 * s }, if is_sel { br_acc } else { br_rim }, 0.75 * s, None);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &lbl, tf, chip, if is_sel { br_acc } else { br_sub });
                }
                self.hit_rects.push(NotchHitRect { zone: hz, rect: chip });
                ex += 47.0 * s;
            }
            let wm_r = D2D_RECT_F { left: c1.right - 52.0 * s, top: row_b_t, right: c1.right - 31.0 * s, bottom: row_b_b };
            let wp_r = D2D_RECT_F { left: c1.right - 28.0 * s, top: row_b_t, right: c1.right - 7.0 * s, bottom: row_b_b };
            for (r_btn, sym, d) in [(wm_r, "−", -2i8), (wp_r, "+", 2i8)] {
                let hz = NotchHit::CreatorEdgeLightWidth(d);
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r_btn, radiusX: 6.5 * s, radiusY: 6.5 * s }, if self.hovered_hit == hz { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r_btn, radiusX: 6.5 * s, radiusY: 6.5 * s }, br_rim, 0.75 * s, None);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, sym, tf, r_btn, br_txt);
                }
                self.hit_rects.push(NotchHitRect { zone: hz, rect: r_btn });
            }

            // CARD 2 (Top-Right): NATIVE H.264 MP4 SCREEN RECORDER + QUICK VOICE MEMO (WAV)
            let c2 = D2D_RECT_F { left: c1.right + col_gap, top: grid_t, right: b.right, bottom: grid_t + ch };
            let c2_rr = D2D1_ROUNDED_RECT { rect: c2, radiusX: 13.0 * s, radiusY: 13.0 * s };
            let rec_on = self.recorder.is_recording();
            let memo_on = self.voice_memo.is_recording();
            unsafe {
                rt.FillRoundedRectangle(&c2_rr, br_card);
                rt.DrawRoundedRectangle(&c2_rr, if rec_on || memo_on { br_acc } else { br_rim }, 0.85 * s, None);
            }
            let r2_top = D2D_RECT_F { left: c2.left + 10.0 * s, top: c2.top + 5.0 * s, right: c2.right - 10.0 * s, bottom: c2.top + 28.0 * s };
            if memo_on {
                let secs = self.voice_memo.elapsed_secs();
                if let Ok(br_amb) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 138, 62, alpha), None) } {
                    unsafe {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(r2_top.left + 5.0 * s, (r2_top.top + r2_top.bottom) * 0.5), radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_amb);
                    }
                    if let Some(ref tf) = self.tf_micro {
                        draw_d2d_text(rt, &format!("MEMO  {:02}:{:02}", secs / 60, secs % 60), tf, D2D_RECT_F { left: r2_top.left + 14.0 * s, top: r2_top.top, right: r2_top.right, bottom: r2_top.bottom }, &br_amb);
                    }
                    let stop_r = D2D_RECT_F { left: c2.left + 10.0 * s, top: c2.bottom - 28.0 * s, right: c2.right - 10.0 * s, bottom: c2.bottom - 6.0 * s };
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: stop_r, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_amb);
                    }
                    if let (Some(ref tf), Ok(br_w)) = (&self.tf_badge, unsafe { rt.CreateSolidColorBrush(&rgba(16, 18, 24, alpha), None) }) {
                        draw_d2d_text(rt, &format!("■  {}", tr("Stop Memo")), tf, stop_r, &br_w);
                    }
                    self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorVoiceMemoStop, rect: stop_r });
                }
            } else if rec_on {
                let secs = self.recorder.elapsed_secs();
                if let Ok(br_red) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 62, 58, alpha), None) } {
                    unsafe {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(r2_top.left + 5.0 * s, (r2_top.top + r2_top.bottom) * 0.5), radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_red);
                    }
                    if let Some(ref tf) = self.tf_micro {
                        draw_d2d_text(rt, &format!("REC  {:02}:{:02}", secs / 60, secs % 60), tf, D2D_RECT_F { left: r2_top.left + 14.0 * s, top: r2_top.top, right: r2_top.right, bottom: r2_top.bottom }, &br_red);
                    }
                    let stop_r = D2D_RECT_F { left: c2.left + 10.0 * s, top: c2.bottom - 28.0 * s, right: c2.right - 10.0 * s, bottom: c2.bottom - 6.0 * s };
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: stop_r, radiusX: 8.0 * s, radiusY: 8.0 * s }, &br_red);
                    }
                    if let (Some(ref tf), Ok(br_w)) = (&self.tf_badge, unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha), None) }) {
                        draw_d2d_text(rt, &format!("■  {}", tr("Stop Rec")), tf, stop_r, &br_w);
                    }
                    self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorRecStop, rect: stop_r });
                }
            } else if let Some(ref saved) = self.voice_memo.last_saved {
                let back_r = D2D_RECT_F {
                    left: r2_top.right - 48.0 * s,
                    top: r2_top.top + 2.0 * s,
                    right: r2_top.right,
                    bottom: r2_top.bottom - 2.0 * s,
                };
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: back_r, radiusX: 6.5 * s, radiusY: 6.5 * s },
                        if self.hovered_hit == NotchHit::CreatorVoiceMemoDismiss { br_hov } else { br_card },
                    );
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: back_r, radiusX: 6.5 * s, radiusY: 6.5 * s },
                        br_rim,
                        0.75 * s,
                        None,
                    );
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &format!("← {}", tr("Back")), tf, back_r, br_sub);
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorVoiceMemoDismiss, rect: back_r });

                if let Ok(br_em) = unsafe { rt.CreateSolidColorBrush(&rgba(52, 211, 130, alpha), None) } {
                    unsafe {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(r2_top.left + 5.0 * s, (r2_top.top + r2_top.bottom) * 0.5), radiusX: 3.6 * s, radiusY: 3.6 * s }, &br_em);
                    }
                }
                let saved_lbl = format!("{} · WAV ({}s)", tr("Memo Saved"), saved.duration_secs);
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &saved_lbl, tf, D2D_RECT_F { left: r2_top.left + 13.0 * s, top: r2_top.top, right: back_r.left - 4.0 * s, bottom: r2_top.bottom }, br_txt);
                }
                let by0 = c2.bottom - 27.0 * s;
                let by1 = c2.bottom - 5.0 * s;
                let bw = ((c2.right - c2.left - 24.0 * s) - 8.0 * s) / 3.0;
                let copy_lbl = if self.memo_copied_at.is_some() { tr("Copied!") } else { tr("Copy") };
                for (i, (hz, lbl, hi)) in [
                    (NotchHit::CreatorVoiceMemoCopy, copy_lbl, self.memo_copied_at.is_some()),
                    (NotchHit::CreatorVoiceMemoOpen, tr("Open"), true),
                    (NotchHit::CreatorVoiceMemoStart, tr("New Memo"), false),
                ].into_iter().enumerate() {
                    let br = D2D_RECT_F { left: c2.left + 10.0 * s + i as f32 * (bw + 4.0 * s), top: by0, right: c2.left + 10.0 * s + i as f32 * (bw + 4.0 * s) + bw, bottom: by1 };
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: 7.0 * s, radiusY: 7.0 * s }, if hi { br_on } else if self.hovered_hit == hz { br_hov } else { br_card });
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: 7.0 * s, radiusY: 7.0 * s }, if hi { br_acc } else { br_rim }, 0.75 * s, None);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &lbl, tf, br, if hi { br_acc } else { br_txt });
                    }
                    self.hit_rects.push(NotchHitRect { zone: hz, rect: br });
                }
            } else if let Some(ref err_msg) = self.voice_memo.last_error {
                let back_r = D2D_RECT_F {
                    left: r2_top.right - 48.0 * s,
                    top: r2_top.top + 2.0 * s,
                    right: r2_top.right,
                    bottom: r2_top.bottom - 2.0 * s,
                };
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: back_r, radiusX: 6.5 * s, radiusY: 6.5 * s },
                        if self.hovered_hit == NotchHit::CreatorVoiceMemoDismiss { br_hov } else { br_card },
                    );
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: back_r, radiusX: 6.5 * s, radiusY: 6.5 * s },
                        br_rim,
                        0.75 * s,
                        None,
                    );
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &format!("← {}", tr("Back")), tf, back_r, br_sub);
                    draw_d2d_text(rt, err_msg, tf, D2D_RECT_F { left: c2.left + 10.0 * s, top: c2.bottom - 26.0 * s, right: c2.right - 10.0 * s, bottom: c2.bottom - 5.0 * s }, br_sub);
                }
                if let Some(ref tf) = self.tf_micro {
                    draw_d2d_text(rt, &tr("Voice Memo Error"), tf, D2D_RECT_F { left: r2_top.left, top: r2_top.top, right: back_r.left - 4.0 * s, bottom: r2_top.bottom }, br_txt);
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorVoiceMemoDismiss, rect: back_r });
            } else if let Some(ref saved) = self.recorder.last_saved {
                // Saved Confirmation: "Recording Saved · MP4  [← Back]" + "[Copy] [Open] [Rec Full]"
                let back_r = D2D_RECT_F {
                    left: r2_top.right - 48.0 * s,
                    top: r2_top.top + 2.0 * s,
                    right: r2_top.right,
                    bottom: r2_top.bottom - 2.0 * s,
                };
                unsafe {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: back_r, radiusX: 6.5 * s, radiusY: 6.5 * s },
                        if self.hovered_hit == NotchHit::CreatorRecDismiss { br_hov } else { br_card },
                    );
                    rt.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: back_r, radiusX: 6.5 * s, radiusY: 6.5 * s },
                        br_rim,
                        0.75 * s,
                        None,
                    );
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &format!("← {}", tr("Back")), tf, back_r, br_sub);
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorRecDismiss, rect: back_r });

                if let Ok(br_em) = unsafe { rt.CreateSolidColorBrush(&rgba(52, 211, 130, alpha), None) } {
                    unsafe {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(r2_top.left + 5.0 * s, (r2_top.top + r2_top.bottom) * 0.5), radiusX: 3.6 * s, radiusY: 3.6 * s }, &br_em);
                    }
                }
                let saved_lbl = format!("{} · MP4 ({}s)", tr("Recording Saved"), saved.duration_secs);
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &saved_lbl, tf, D2D_RECT_F { left: r2_top.left + 13.0 * s, top: r2_top.top, right: back_r.left - 4.0 * s, bottom: r2_top.bottom }, br_txt);
                }
                let by0 = c2.bottom - 27.0 * s;
                let by1 = c2.bottom - 5.0 * s;
                let bw = ((c2.right - c2.left - 24.0 * s) - 8.0 * s) / 3.0;
                let copy_lbl = if self.rec_copied_at.is_some() { tr("Copied!") } else { tr("Copy") };
                for (i, (hz, lbl, hi)) in [
                    (NotchHit::CreatorRecCopy, copy_lbl, self.rec_copied_at.is_some()),
                    (NotchHit::CreatorRecOpen, tr("Open"), true),
                    (NotchHit::CreatorRecFull, tr("Rec Full"), false),
                ].into_iter().enumerate() {
                    let br = D2D_RECT_F { left: c2.left + 10.0 * s + i as f32 * (bw + 4.0 * s), top: by0, right: c2.left + 10.0 * s + i as f32 * (bw + 4.0 * s) + bw, bottom: by1 };
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: 7.0 * s, radiusY: 7.0 * s }, if hi { br_on } else if self.hovered_hit == hz { br_hov } else { br_card });
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: 7.0 * s, radiusY: 7.0 * s }, if hi { br_acc } else { br_rim }, 0.75 * s, None);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &lbl, tf, br, if hi { br_acc } else { br_txt });
                    }
                    self.hit_rects.push(NotchHitRect { zone: hz, rect: br });
                }
            } else {
                if let Some(ref tf) = self.tf_micro {
                    draw_d2d_text(rt, &tr("Screen & Voice Recorder"), tf, r2_top, br_txt);
                }
                let by0 = c2.bottom - 27.0 * s;
                let by1 = c2.bottom - 5.0 * s;
                let bw = ((c2.right - c2.left - 20.0 * s) - 10.0 * s) / 3.0;
                let rf_r = D2D_RECT_F { left: c2.left + 10.0 * s, top: by0, right: c2.left + 10.0 * s + bw, bottom: by1 };
                let ra_r = D2D_RECT_F { left: rf_r.right + 5.0 * s, top: by0, right: rf_r.right + 5.0 * s + bw, bottom: by1 };
                let vm_r = D2D_RECT_F { left: ra_r.right + 5.0 * s, top: by0, right: c2.right - 10.0 * s, bottom: by1 };
                if let Ok(br_red_bg) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 62, 58, alpha * 0.18), None) } {
                    if let Ok(br_red) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 86, 82, alpha), None) } {
                        unsafe {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rf_r, radiusX: 7.5 * s, radiusY: 7.5 * s }, if self.hovered_hit == NotchHit::CreatorRecFull { br_hov } else { &br_red_bg });
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rf_r, radiusX: 7.5 * s, radiusY: 7.5 * s }, &br_red, 0.8 * s, None);
                        }
                        if let Some(ref tf) = self.tf_badge {
                            draw_d2d_text(rt, &format!("● {}", tr("Full")), tf, rf_r, &br_red);
                        }
                    }
                }
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: ra_r, radiusX: 7.5 * s, radiusY: 7.5 * s }, if self.hovered_hit == NotchHit::CreatorRecArea { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: ra_r, radiusX: 7.5 * s, radiusY: 7.5 * s }, br_rim, 0.8 * s, None);
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: vm_r, radiusX: 7.5 * s, radiusY: 7.5 * s }, if self.hovered_hit == NotchHit::CreatorVoiceMemoStart { br_hov } else { br_on });
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: vm_r, radiusX: 7.5 * s, radiusY: 7.5 * s }, br_acc, 0.8 * s, None);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &tr("Area"), tf, ra_r, br_txt);
                    draw_d2d_text(rt, &tr("Memo"), tf, D2D_RECT_F { left: vm_r.left + 12.0 * s, top: vm_r.top, right: vm_r.right - 2.0 * s, bottom: vm_r.bottom }, br_acc);
                }
                draw_vec_icon(rt, VecIcon::Mic(false), vm_r.left + 11.0 * s, (vm_r.top + vm_r.bottom) * 0.5, 4.2 * s, br_acc, s);
                self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorRecFull, rect: rf_r });
                self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorRecArea, rect: ra_r });
                self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorVoiceMemoStart, rect: vm_r });
            }

            // CARD 3 (Bottom-Left): CAMERA-ALIGNED TELEPROMPTER LAUNCHER
            let c3 = D2D_RECT_F { left: b.left, top: c1.bottom + row_gap, right: b.left + cw, bottom: b.bottom };
            let c3_rr = D2D1_ROUNDED_RECT { rect: c3, radiusX: 13.0 * s, radiusY: 13.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&c3_rr, if self.hovered_hit == NotchHit::CreatorTeleprompterOpen { br_hov } else { br_card });
                rt.DrawRoundedRectangle(&c3_rr, br_rim, 0.85 * s, None);
            }
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(rt, &tr("Teleprompter"), tf, D2D_RECT_F { left: c3.left + 12.0 * s, top: c3.top + 8.0 * s, right: c3.right - 72.0 * s, bottom: c3.top + 28.0 * s }, br_txt);
            }
            let wpm_chip = D2D_RECT_F { left: c3.right - 68.0 * s, top: c3.top + 9.0 * s, right: c3.right - 10.0 * s, bottom: c3.top + 27.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: wpm_chip, radiusX: 7.0 * s, radiusY: 7.0 * s }, br_on);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &format!("{} WPM", cfg.notch_teleprompter_wpm), tf, wpm_chip, br_acc);
            }
            let raw_snip = cfg.notch_teleprompter_script.replace('\n', " ");
            let snippet = if raw_snip.chars().count() > 30 {
                format!("{}…", raw_snip.chars().take(29).collect::<String>().trim_end())
            } else {
                raw_snip
            };
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(rt, &snippet, tf, D2D_RECT_F { left: c3.left + 12.0 * s, top: c3.top + 31.0 * s, right: c3.right - 12.0 * s, bottom: c3.bottom - 8.0 * s }, br_sub);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorTeleprompterOpen, rect: c3 });

            // CARD 4 (Bottom-Right): INSTANT PRIVACY CLOAK (Ctrl+Alt+H)
            let c4 = D2D_RECT_F { left: c3.right + col_gap, top: c1.bottom + row_gap, right: b.right, bottom: b.bottom };
            let c4_rr = D2D1_ROUNDED_RECT { rect: c4, radiusX: 13.0 * s, radiusY: 13.0 * s };
            let cloak_on = self.privacy_cloak.is_active();
            unsafe {
                rt.FillRoundedRectangle(&c4_rr, if cloak_on { br_on } else if self.hovered_hit == NotchHit::CreatorPrivacyCloak { br_hov } else { br_card });
                rt.DrawRoundedRectangle(&c4_rr, if cloak_on { br_acc } else { br_rim }, 0.85 * s, None);
            }
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(rt, &tr("Privacy Cloak"), tf, D2D_RECT_F { left: c4.left + 12.0 * s, top: c4.top + 8.0 * s, right: c4.right - 80.0 * s, bottom: c4.top + 28.0 * s }, br_txt);
            }
            let hk_chip = D2D_RECT_F { left: c4.right - 76.0 * s, top: c4.top + 9.0 * s, right: c4.right - 10.0 * s, bottom: c4.top + 27.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: hk_chip, radiusX: 7.0 * s, radiusY: 7.0 * s }, br_card);
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: hk_chip, radiusX: 7.0 * s, radiusY: 7.0 * s }, br_rim, 0.75 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, "Ctrl+Alt+H", tf, hk_chip, br_acc);
            }
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(rt, &tr("Instant dark cloak across all displays"), tf, D2D_RECT_F { left: c4.left + 12.0 * s, top: c4.top + 31.0 * s, right: c4.right - 12.0 * s, bottom: c4.bottom - 8.0 * s }, br_sub);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CreatorPrivacyCloak, rect: c4 });
            return;
        }

        // Nano Banana Concept 1 Bottom + Concept 2 Bottom-Right:
        // Calm Apple Bento Grid — Left: Sculpted Pomodoro Ring + Calc/Remind | Right: Control Center OR Per-App Mixer!
        let col_gap = 10.0 * s;
        let left_w = 186.0 * s;
        let calc_h = 34.0 * s;
        let pomo_r = D2D_RECT_F { left: b.left, top: b.top, right: b.left + left_w, bottom: b.bottom - calc_h - 8.0 * s };
        let pomo_rr = D2D1_ROUNDED_RECT { rect: pomo_r, radiusX: 14.0 * s, radiusY: 14.0 * s };
        unsafe {
            rt.FillRoundedRectangle(&pomo_rr, br_card);
            rt.DrawRoundedRectangle(&pomo_rr, br_rim, 0.85 * s, None);
        }

        // Sculpted Circular Focus Ring with clear bottom controls bar (Reset + [- | 25m | +])
        let ctrl_h = 20.0 * s;
        let ctrl_y = pomo_r.bottom - ctrl_h - 6.0 * s;
        let ring_cx = (pomo_r.left + pomo_r.right) * 0.5;
        let ring_cy = pomo_r.top + (ctrl_y - pomo_r.top - 4.0 * s) * 0.5 + 1.0 * s;
        let ring_rad = ((ctrl_y - pomo_r.top - 12.0 * s) * 0.5).clamp(24.0 * s, 36.0 * s);
        let trk_col = if light { rgba(112, 62, 86, alpha * 0.16) } else { rgba(255, 255, 255, alpha * 0.11) };
        if let Ok(br_trk) = unsafe { rt.CreateSolidColorBrush(&trk_col, None) } {
            unsafe {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: pt2(ring_cx, ring_cy), radiusX: ring_rad, radiusY: ring_rad }, &br_trk, 3.4 * s, None);
            }
        }
        let total_pomo = self.snap.pomo_total_secs.max(60) as f32;
        let prog = (1.0 - (self.snap.pomo_rem_secs as f32 / total_pomo)).clamp(0.06, 1.0);
        let segs = ((prog * 44.0).ceil() as usize).max(3);
        let mut prev_pt = pt2(ring_cx, ring_cy - ring_rad);
        for k in 1..=segs {
            let ang = -std::f32::consts::FRAC_PI_2 + (k as f32 / segs as f32) * prog * std::f32::consts::TAU;
            let cur_pt = pt2(ring_cx + ang.cos() * ring_rad, ring_cy + ang.sin() * ring_rad);
            unsafe {
                rt.DrawLine(prev_pt, cur_pt, if self.snap.pomo_running { br_acc } else { br_txt }, 3.4 * s, None);
            }
            prev_pt = cur_pt;
        }
        let mm = self.snap.pomo_rem_secs / 60;
        let ss = self.snap.pomo_rem_secs % 60;
        if let Some(ref tf) = self.tf_hero {
            draw_d2d_text(
                rt,
                &format!("{:02}:{:02}", mm, ss),
                tf,
                D2D_RECT_F { left: ring_cx - 46.0 * s, top: ring_cy - 16.0 * s, right: ring_cx + 46.0 * s, bottom: ring_cy + 6.0 * s },
                br_txt,
            );
        }
        let p_sub = if self.snap.pomo_break {
            tr("Break Time")
        } else if self.snap.pomo_running {
            tr("Focus Session")
        } else {
            tr("Start")
        };
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(
                rt,
                &p_sub,
                tf,
                D2D_RECT_F { left: ring_cx - 46.0 * s, top: ring_cy + 5.0 * s, right: ring_cx + 46.0 * s, bottom: ring_cy + 19.0 * s },
                if self.snap.pomo_running { br_acc } else { br_sub },
            );
        }
        let ring_hit = D2D_RECT_F {
            left: (ring_cx - ring_rad - 4.0 * s).max(pomo_r.left + 4.0 * s),
            top: (ring_cy - ring_rad - 4.0 * s).max(pomo_r.top + 3.0 * s),
            right: (ring_cx + ring_rad + 4.0 * s).min(pomo_r.right - 4.0 * s),
            bottom: (ring_cy + ring_rad + 2.0 * s).min(ctrl_y - 3.0 * s),
        };
        self.hit_rects.push(NotchHitRect { zone: NotchHit::PomoToggle, rect: ring_hit });

        // Tactile bottom controls: [ Reset ] on the left + [ − | 25m | + ] duration stepper on the right
        let ctrl_b = pomo_r.bottom - 6.0 * s;
        let rst_r = D2D_RECT_F { left: pomo_r.left + 7.0 * s, top: ctrl_y, right: pomo_r.left + 55.0 * s, bottom: ctrl_b };
        let step_r = D2D_RECT_F { left: pomo_r.right - 115.0 * s, top: ctrl_y, right: pomo_r.right - 7.0 * s, bottom: ctrl_b };
        let dec_r = D2D_RECT_F { left: step_r.left, top: ctrl_y, right: step_r.left + 29.0 * s, bottom: ctrl_b };
        let mid_r = D2D_RECT_F { left: dec_r.right, top: ctrl_y, right: step_r.right - 29.0 * s, bottom: ctrl_b };
        let inc_r = D2D_RECT_F { left: mid_r.right, top: ctrl_y, right: step_r.right, bottom: ctrl_b };
        let focus_mins = (self.snap.pomo_total_secs / 60).clamp(1, 180);
        let pill_bg_col = if light { rgba(255, 255, 255, alpha * 0.55) } else { rgba(255, 255, 255, alpha * 0.06) };
        let br_pill = unsafe { rt.CreateSolidColorBrush(&pill_bg_col, None).ok() };
        unsafe {
            let rst_rr = D2D1_ROUNDED_RECT { rect: rst_r, radiusX: 7.0 * s, radiusY: 7.0 * s };
            if self.hovered_hit == NotchHit::PomoReset {
                rt.FillRoundedRectangle(&rst_rr, br_hov);
            } else if let Some(ref bp) = br_pill {
                rt.FillRoundedRectangle(&rst_rr, bp);
            }
            rt.DrawRoundedRectangle(&rst_rr, br_rim, 0.75 * s, None);

            let step_rr = D2D1_ROUNDED_RECT { rect: step_r, radiusX: 7.0 * s, radiusY: 7.0 * s };
            if let Some(ref bp) = br_pill {
                rt.FillRoundedRectangle(&step_rr, bp);
            }
            for (hz, rr) in [
                (NotchHit::PomoStepMins(-5), dec_r),
                (NotchHit::PomoPreset, mid_r),
                (NotchHit::PomoStepMins(5), inc_r),
            ] {
                if self.hovered_hit == hz {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rr, radiusX: 6.0 * s, radiusY: 6.0 * s }, br_hov);
                }
            }
            rt.DrawRoundedRectangle(&step_rr, br_rim, 0.75 * s, None);
            rt.DrawLine(pt2(dec_r.right, ctrl_y + 3.0 * s), pt2(dec_r.right, ctrl_b - 3.0 * s), br_rim, 0.7 * s, None);
            rt.DrawLine(pt2(inc_r.left, ctrl_y + 3.0 * s), pt2(inc_r.left, ctrl_b - 3.0 * s), br_rim, 0.7 * s, None);
        }
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(rt, &tr("Reset"), tf, rst_r, if self.hovered_hit == NotchHit::PomoReset { br_txt } else { br_sub });
            draw_d2d_text(rt, "−", tf, dec_r, br_txt);
            draw_d2d_text(rt, &format!("{}m", focus_mins), tf, mid_r, br_txt);
            draw_d2d_text(rt, "+", tf, inc_r, br_txt);
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::PomoReset, rect: rst_r });
        self.hit_rects.push(NotchHitRect { zone: NotchHit::PomoStepMins(-5), rect: dec_r });
        self.hit_rects.push(NotchHitRect { zone: NotchHit::PomoPreset, rect: mid_r });
        self.hit_rects.push(NotchHitRect { zone: NotchHit::PomoStepMins(5), rect: inc_r });

        // Bottom-Left: Inline Quick Calc & Natural-Language Reminders (`245*18` or `20m tea`)
        let calc_y = pomo_r.bottom + 8.0 * s;
        let calc_r = D2D_RECT_F { left: b.left, top: calc_y, right: b.left + left_w, bottom: b.bottom };
        let calc_rr = D2D1_ROUNDED_RECT { rect: calc_r, radiusX: 11.0 * s, radiusY: 11.0 * s };
        unsafe {
            rt.FillRoundedRectangle(&calc_rr, if self.calc_focused { br_hov } else { br_card });
            rt.DrawRoundedRectangle(&calc_rr, if self.calc_focused { br_acc } else { br_rim }, if self.calc_focused { 1.0 * s } else { 0.8 * s }, None);
        }
        let calc_res = eval_quick_calc(&self.calc_input);
        let rem_preview = if calc_res.is_none() && !self.calc_input.trim().is_empty() {
            parse_natural_reminder(&self.calc_input, crate::notch_pro::now_unix_secs())
        } else {
            None
        };
        let has_res = calc_res.is_some() || rem_preview.is_some() || self.calc_copied_at.is_some();
        let res_w = if has_res { 64.0 * s } else { 0.0 };
        let caret = if self.calc_focused { "|" } else { "" };
        let shown_calc = if self.calc_input.is_empty() && !self.calc_focused {
            "$49 in INR · 3pm EST".to_string()
        } else {
            format!("{}{}", self.calc_input, caret)
        };
        if let Some(ref tf) = self.tf_sub_sm {
            draw_d2d_text(
                rt,
                &shown_calc,
                tf,
                D2D_RECT_F { left: calc_r.left + 10.0 * s, top: calc_r.top, right: calc_r.right - res_w - 6.0 * s, bottom: calc_r.bottom },
                if self.calc_input.is_empty() && !self.calc_focused { br_sub } else { br_txt },
            );
        }
        if has_res {
            let res_r = D2D_RECT_F { left: calc_r.right - res_w - 4.0 * s, top: calc_r.top + 4.0 * s, right: calc_r.right - 4.0 * s, bottom: calc_r.bottom - 4.0 * s };
            let res_rr = D2D1_ROUNDED_RECT { rect: res_r, radiusX: 8.0 * s, radiusY: 8.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&res_rr, br_on);
                rt.DrawRoundedRectangle(&res_rr, br_acc, 0.85 * s, None);
            }
            let rtxt = if self.calc_copied_at.is_some() {
                tr("Saved!").into_owned()
            } else if let Some(ref val) = calc_res {
                format!("={}", val)
            } else {
                format!("+{}", tr("Remind"))
            };
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &rtxt, tf, res_r, br_txt);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::CalcCopyResult, rect: res_r });
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::CalcInput, rect: calc_r });

        // RIGHT COLUMN: Toggle between Control Center Bento (Concept 1), Per-App Volume Mixer (Concept 2), and Studio Tools (Batch 3)!
        let r_l = b.left + left_w + col_gap;
        if self.tools_subview == ToolsSubView::Mixer {
            // Concept 2 Bottom-Right: Silky Per-App Volume Mixer with circular thumb handles!
            let hdr_h = 22.0 * s;
            if let Some(ref tf) = self.tf_sub_sm {
                draw_d2d_text(rt, &tr("Per-App Volume"), tf, D2D_RECT_F { left: r_l + 2.0 * s, top: b.top, right: b.right - 118.0 * s, bottom: b.top + hdr_h }, br_sub);
            }
            let back_r = D2D_RECT_F { left: b.right - 114.0 * s, top: b.top, right: b.right - 58.0 * s, bottom: b.top + hdr_h };
            let back_rr = D2D1_ROUNDED_RECT { rect: back_r, radiusX: 11.0 * s, radiusY: 11.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&back_rr, if self.hovered_hit == NotchHit::ToolsToggleMixer { br_hov } else { br_card });
                rt.DrawRoundedRectangle(&back_rr, br_rim, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Controls"), tf, back_r, br_txt);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolsToggleMixer, rect: back_r });

            let stu_r = D2D_RECT_F { left: b.right - 54.0 * s, top: b.top, right: b.right, bottom: b.top + hdr_h };
            let stu_rr = D2D1_ROUNDED_RECT { rect: stu_r, radiusX: 11.0 * s, radiusY: 11.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&stu_rr, if self.hovered_hit == NotchHit::ToolsSetView(ToolsSubView::Studio) { br_hov } else { br_on });
                rt.DrawRoundedRectangle(&stu_rr, br_acc, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Studio"), tf, stu_r, br_acc);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolsSetView(ToolsSubView::Studio), rect: stu_r });

            let rows_top = b.top + hdr_h + 7.0 * s;
            let bot_sw_h = 30.0 * s;
            let rows_bot = b.bottom - bot_sw_h - 8.0 * s;
            if self.snap.app_sessions.is_empty() {
                let emp_r = D2D_RECT_F { left: r_l, top: rows_top, right: b.right, bottom: rows_bot };
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: emp_r, radiusX: 12.0 * s, radiusY: 12.0 * s }, br_card);
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: emp_r, radiusX: 12.0 * s, radiusY: 12.0 * s }, br_rim, 0.8 * s, None);
                }
                if let Some(ref tf) = self.tf_sub_sm {
                    draw_d2d_text(rt, &tr("Per-App Volume Mixer • Play any app audio to control here"), tf, D2D_RECT_F { left: emp_r.left + 12.0 * s, top: emp_r.top + 8.0 * s, right: emp_r.right - 12.0 * s, bottom: emp_r.bottom - 8.0 * s }, br_sub);
                }
            } else {
                let show_n = self.snap.app_sessions.len().min(3);
                let gap_y = 6.0 * s;
                let row_h = ((rows_bot - rows_top) - gap_y * 2.0) / 3.0;
                for i in 0..show_n {
                    let sess = self.snap.app_sessions[i].clone();
                    let ry0 = rows_top + i as f32 * (row_h + gap_y);
                    let ry1 = ry0 + row_h;
                    let rcy = (ry0 + ry1) * 0.5;
                    let pill_r = D2D_RECT_F { left: r_l, top: ry0, right: b.right, bottom: ry1 };
                    let pill_rr = D2D1_ROUNDED_RECT { rect: pill_r, radiusX: 10.0 * s, radiusY: 10.0 * s };
                    unsafe {
                        rt.FillRoundedRectangle(&pill_rr, br_card);
                        rt.DrawRoundedRectangle(&pill_rr, br_rim, 0.75 * s, None);
                    }
                    let m_r = D2D_RECT_F { left: pill_r.left + 5.0 * s, top: ry0 + 2.0 * s, right: pill_r.left + 25.0 * s, bottom: ry1 - 2.0 * s };
                    let hz_m = NotchHit::AppMute(i);
                    let lvl = if sess.vol_pct == 0 { 0 } else if sess.vol_pct < 50 { 1 } else { 2 };
                    draw_vec_icon(rt, VecIcon::Speaker(lvl, sess.muted), (m_r.left + m_r.right) * 0.5, rcy, 4.8 * s, if sess.muted { br_acc } else if sess.active_sound { br_txt } else { br_sub }, s);
                    self.hit_rects.push(NotchHitRect { zone: hz_m, rect: m_r });

                    let name_r = pill_r.left + 96.0 * s;
                    if let Some(ref tf) = self.tf_sub_sm {
                        draw_d2d_text(rt, &sess.name, tf, D2D_RECT_F { left: m_r.right + 2.0 * s, top: ry0, right: name_r, bottom: ry1 }, if sess.active_sound { br_txt } else { br_sub });
                    }
                    let sl_r = D2D_RECT_F { left: name_r + 6.0 * s, top: ry0, right: pill_r.right - 34.0 * s, bottom: ry1 };
                    let trk_h = 4.6 * s;
                    unsafe {
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: sl_r.left, top: rcy - trk_h * 0.5, right: sl_r.right, bottom: rcy + trk_h * 0.5 }, radiusX: trk_h * 0.5, radiusY: trk_h * 0.5 },
                            br_card,
                        );
                    }
                    let frac = if sess.muted { 0.0 } else { sess.vol_pct as f32 / 100.0 };
                    let fx = sl_r.left + (sl_r.right - sl_r.left) * frac;
                    if fx > sl_r.left + 2.0 * s {
                        unsafe {
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: sl_r.left, top: rcy - trk_h * 0.5, right: fx, bottom: rcy + trk_h * 0.5 }, radiusX: trk_h * 0.5, radiusY: trk_h * 0.5 },
                                if sess.active_sound { br_acc } else { br_txt },
                            );
                        }
                    }
                    // Concept 2 tactile circular slider knob!
                    unsafe {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE { point: pt2(fx.clamp(sl_r.left + 4.0 * s, sl_r.right - 4.0 * s), rcy), radiusX: 5.2 * s, radiusY: 5.2 * s },
                            if sess.active_sound { br_acc } else { br_txt },
                        );
                    }
                    self.hit_rects.push(NotchHitRect { zone: NotchHit::AppVolSlider(i), rect: sl_r });
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &format!("{}%", sess.vol_pct), tf, D2D_RECT_F { left: sl_r.right + 2.0 * s, top: ry0, right: pill_r.right - 4.0 * s, bottom: ry1 }, br_sub);
                    }
                }
            }

            // Bottom quick toggles for Night Light & Battery Saver inside Mixer deck
            let sw_y = b.bottom - bot_sw_h;
            let hw = ((b.right - r_l) - 8.0 * s) * 0.5;
            for (i, (hz, ico, lbl, on)) in [
                (NotchHit::QuickNight, VecIcon::Moon, tr("Night Light"), self.snap.cc.night_on),
                (NotchHit::QuickSaver, VecIcon::Bolt, tr("Energy Saver"), self.snap.cc.saver_on),
            ].into_iter().enumerate() {
                let sr = D2D_RECT_F { left: r_l + i as f32 * (hw + 8.0 * s), top: sw_y, right: r_l + i as f32 * (hw + 8.0 * s) + hw, bottom: b.bottom };
                let srr = D2D1_ROUNDED_RECT { rect: sr, radiusX: 10.0 * s, radiusY: 10.0 * s };
                unsafe {
                    rt.FillRoundedRectangle(&srr, if on { br_on } else if self.hovered_hit == hz { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&srr, if on { br_acc } else { br_rim }, 0.8 * s, None);
                }
                draw_vec_icon(rt, ico, sr.left + 16.0 * s, (sr.top + sr.bottom) * 0.5, 5.2 * s, if on { br_acc } else { br_sub }, s);
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &lbl, tf, D2D_RECT_F { left: sr.left + 22.0 * s, top: sr.top, right: sr.right - 4.0 * s, bottom: sr.bottom }, if on { br_txt } else { br_sub });
                }
                self.hit_rects.push(NotchHitRect { zone: hz, rect: sr });
            }
        } else {
            // Concept 1 Bottom-Right: Apple Control Center Bento (Thick Pill Volume + Wi-Fi/BT Glass Tiles + QR/Color Split!)
            // 1. Top Control Center Volume Bar + 1-Click Global Mic Mute + Mixer & Studio pills
            let vol_h = 34.0 * s;
            let mic_btn_w = 34.0 * s;
            let mix_btn_w = 44.0 * s;
            let stu_btn_w = 48.0 * s;
            let vol_box = D2D_RECT_F { left: r_l, top: b.top, right: b.right - mic_btn_w - mix_btn_w - stu_btn_w - 15.0 * s, bottom: b.top + vol_h };
            let vol_rr = D2D1_ROUNDED_RECT { rect: vol_box, radiusX: 12.0 * s, radiusY: 12.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&vol_rr, br_card);
                rt.DrawRoundedRectangle(&vol_rr, br_rim, 0.8 * s, None);
            }
            let inner_v = D2D_RECT_F { left: vol_box.left + 6.0 * s, top: vol_box.top + 6.0 * s, right: vol_box.right - 6.0 * s, bottom: vol_box.bottom - 6.0 * s };
            let iv_h = inner_v.bottom - inner_v.top;
            let iv_rr = D2D1_ROUNDED_RECT { rect: inner_v, radiusX: iv_h * 0.5, radiusY: iv_h * 0.5 };
            unsafe { rt.FillRoundedRectangle(&iv_rr, br_card); }
            let vfrac = if self.snap.cc.vol_muted { 0.0 } else { (self.snap.cc.vol_pct as f32 / 100.0).clamp(0.14, 1.0) };
            let fill_r = D2D_RECT_F { left: inner_v.left, top: inner_v.top, right: inner_v.left + (inner_v.right - inner_v.left) * vfrac, bottom: inner_v.bottom };
            let (vfill_c, vink_c) = if light {
                (rgba(64, 30, 48, alpha * 0.90), rgba(255, 244, 249, alpha))
            } else {
                (rgba(236, 240, 248, alpha * 0.88), rgba(18, 22, 28, alpha))
            };
            if let (Ok(br_vfill), Ok(br_vink)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&vfill_c, None),
                    rt.CreateSolidColorBrush(&vink_c, None),
                )
            } {
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: fill_r, radiusX: iv_h * 0.5, radiusY: iv_h * 0.5 }, &br_vfill);
                }
                let lvl = if self.snap.cc.vol_pct == 0 { 0 } else if self.snap.cc.vol_pct < 50 { 1 } else { 2 };
                draw_vec_icon(rt, VecIcon::Speaker(lvl, self.snap.cc.vol_muted), inner_v.left + 12.0 * s, (inner_v.top + inner_v.bottom) * 0.5, 5.2 * s, &br_vink, s);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::VolSlider, rect: inner_v });

            let mic_r = D2D_RECT_F { left: vol_box.right + 5.0 * s, top: b.top, right: vol_box.right + 5.0 * s + mic_btn_w, bottom: b.top + vol_h };
            let mic_rr = D2D1_ROUNDED_RECT { rect: mic_r, radiusX: 11.0 * s, radiusY: 11.0 * s };
            if self.privacy.mic_muted {
                if let (Ok(br_mb), Ok(br_mf)) = unsafe {
                    (
                        rt.CreateSolidColorBrush(&rgba(255, 69, 58, alpha * 0.22), None),
                        rt.CreateSolidColorBrush(&rgba(255, 96, 88, alpha), None),
                    )
                } {
                    unsafe {
                        rt.FillRoundedRectangle(&mic_rr, if self.hovered_hit == NotchHit::ToolMicMute { br_hov } else { &br_mb });
                        rt.DrawRoundedRectangle(&mic_rr, &br_mf, 0.85 * s, None);
                    }
                    draw_vec_icon(rt, VecIcon::Mic(true), (mic_r.left + mic_r.right) * 0.5, (mic_r.top + mic_r.bottom) * 0.5, 5.5 * s, &br_mf, s);
                }
            } else {
                unsafe {
                    rt.FillRoundedRectangle(&mic_rr, if self.hovered_hit == NotchHit::ToolMicMute { br_hov } else if self.privacy.mic_active { br_on } else { br_card });
                    rt.DrawRoundedRectangle(&mic_rr, if self.privacy.mic_active { br_acc } else { br_rim }, 0.8 * s, None);
                }
                draw_vec_icon(rt, VecIcon::Mic(false), (mic_r.left + mic_r.right) * 0.5, (mic_r.top + mic_r.bottom) * 0.5, 5.5 * s, if self.privacy.mic_active { br_acc } else { br_txt }, s);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolMicMute, rect: mic_r });

            let mix_r = D2D_RECT_F { left: mic_r.right + 5.0 * s, top: b.top, right: mic_r.right + 5.0 * s + mix_btn_w, bottom: b.top + vol_h };
            let mix_rr = D2D1_ROUNDED_RECT { rect: mix_r, radiusX: 11.0 * s, radiusY: 11.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&mix_rr, if self.hovered_hit == NotchHit::ToolsToggleMixer { br_hov } else { br_card });
                rt.DrawRoundedRectangle(&mix_rr, br_rim, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Mixer"), tf, mix_r, br_sub);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolsToggleMixer, rect: mix_r });

            let stu_r = D2D_RECT_F { left: b.right - stu_btn_w, top: b.top, right: b.right, bottom: b.top + vol_h };
            let stu_rr = D2D1_ROUNDED_RECT { rect: stu_r, radiusX: 11.0 * s, radiusY: 11.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&stu_rr, if self.hovered_hit == NotchHit::ToolsSetView(ToolsSubView::Studio) { br_hov } else { br_on });
                rt.DrawRoundedRectangle(&stu_rr, br_acc, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Studio"), tf, stu_r, br_acc);
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolsSetView(ToolsSubView::Studio), rect: stu_r });

            // 2. Middle: Four crisp Apple Glass Quick Tiles (Wi-Fi | BT + Battery % | Awake | Pin Top)
            let mid_y = vol_box.bottom + 8.0 * s;
            let bot_h = 46.0 * s;
            let mid_bot = b.bottom - bot_h - 8.0 * s;
            let t_gap = 6.0 * s;
            let tile_w = ((b.right - r_l) - t_gap * 3.0) / 4.0;
            let bt_lbl = if let Some(dev) = self.bt_devices.first() {
                format!("BT {}%", dev.battery_pct)
            } else {
                tr("Bluetooth").into_owned()
            };
            let pin_top_on = self.pinned_top_hwnd != 0 && is_window_topmost(self.pinned_top_hwnd);
            for (i, (hz, ico, lbl, on)) in [
                (NotchHit::QuickWifi, VecIcon::Wifi, tr("Wi-Fi").into_owned(), self.snap.cc.wifi_on),
                (NotchHit::QuickBt, VecIcon::Bluetooth, bt_lbl, self.snap.cc.bt_on || !self.bt_devices.is_empty()),
                (NotchHit::CaffeinateToggle, VecIcon::Coffee, tr("Awake").into_owned(), self.keep_awake),
                (NotchHit::ToolPinTop, VecIcon::Pin(pin_top_on), tr("Pin Top").into_owned(), pin_top_on),
            ].into_iter().enumerate() {
                let tr_r = D2D_RECT_F { left: r_l + i as f32 * (tile_w + t_gap), top: mid_y, right: r_l + i as f32 * (tile_w + t_gap) + tile_w, bottom: mid_bot };
                let tr_rr = D2D1_ROUNDED_RECT { rect: tr_r, radiusX: 13.0 * s, radiusY: 13.0 * s };
                unsafe {
                    rt.FillRoundedRectangle(&tr_rr, if on { br_on } else if self.hovered_hit == hz { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&tr_rr, if on { br_acc } else { br_rim }, 0.85 * s, None);
                }
                let tcx = (tr_r.left + tr_r.right) * 0.5;
                let tcy = (tr_r.top + tr_r.bottom) * 0.5;
                draw_vec_icon(rt, ico, tcx, tcy - 8.0 * s, 6.4 * s, if on { br_txt } else { br_sub }, s);
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &lbl, tf, D2D_RECT_F { left: tr_r.left + 2.0 * s, top: tcy + 5.0 * s, right: tr_r.right - 2.0 * s, bottom: tr_r.bottom - 4.0 * s }, if on { br_txt } else { br_sub });
                }
                self.hit_rects.push(NotchHitRect { zone: hz, rect: tr_r });
            }

            // 3. Bottom: Unified Split Action Capsule (`Scan QR` | `Color Picker`) — Concept 1 Bottom-Right!
            let cap_r = D2D_RECT_F { left: r_l, top: b.bottom - bot_h, right: b.right, bottom: b.bottom };
            let cap_rr = D2D1_ROUNDED_RECT { rect: cap_r, radiusX: 13.0 * s, radiusY: 13.0 * s };
            unsafe {
                rt.FillRoundedRectangle(&cap_rr, br_card);
                rt.DrawRoundedRectangle(&cap_rr, br_rim, 0.85 * s, None);
            }
            let cap_mid = (cap_r.left + cap_r.right) * 0.5;
            let qr_half = D2D_RECT_F { left: cap_r.left, top: cap_r.top, right: cap_mid, bottom: cap_r.bottom };
            let eye_half = D2D_RECT_F { left: cap_mid, top: cap_r.top, right: cap_r.right, bottom: cap_r.bottom };
            if self.hovered_hit == NotchHit::ToolSnipQr {
                unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: qr_half, radiusX: 12.0 * s, radiusY: 12.0 * s }, br_hov); }
            }
            if self.hovered_hit == NotchHit::ToolEyedropper {
                unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: eye_half, radiusX: 12.0 * s, radiusY: 12.0 * s }, br_hov); }
            }
            unsafe {
                rt.DrawLine(pt2(cap_mid, cap_r.top + 10.0 * s), pt2(cap_mid, cap_r.bottom - 10.0 * s), br_rim, 0.9 * s, None);
            }
            let cap_cy = (cap_r.top + cap_r.bottom) * 0.5;
            draw_vec_icon(rt, VecIcon::CameraSnip, (qr_half.left + qr_half.right) * 0.5, cap_cy - 7.0 * s, 6.2 * s, br_txt, s);
            draw_vec_icon(rt, VecIcon::Eyedropper, (eye_half.left + eye_half.right) * 0.5, cap_cy - 7.0 * s, 6.2 * s, br_acc, s);
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr("Scan QR"), tf, D2D_RECT_F { left: qr_half.left + 4.0 * s, top: cap_cy + 4.0 * s, right: qr_half.right - 4.0 * s, bottom: cap_r.bottom - 3.0 * s }, br_sub);
                draw_d2d_text(rt, &tr("Color Picker"), tf, D2D_RECT_F { left: eye_half.left + 4.0 * s, top: cap_cy + 4.0 * s, right: eye_half.right - 4.0 * s, bottom: cap_r.bottom - 3.0 * s }, br_sub);
            }
            // Show recent picked swatch dots cleanly on far-right of Color Picker half if any exist
            for (i, &(sr, sg, sb)) in self.picked_swatches.iter().take(3).enumerate() {
                let sx = eye_half.right - 10.0 * s - i as f32 * 11.0 * s;
                let sy = cap_r.top + 9.0 * s;
                if let Ok(br_sw) = unsafe { rt.CreateSolidColorBrush(&rgba(sr, sg, sb, alpha), None) } {
                    unsafe {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(sx, sy), radiusX: 3.6 * s, radiusY: 3.6 * s }, &br_sw);
                    }
                }
                self.hit_rects.push(NotchHitRect {
                    zone: NotchHit::PickedSwatch(i),
                    rect: D2D_RECT_F { left: sx - 5.0 * s, top: sy - 5.0 * s, right: sx + 5.0 * s, bottom: sy + 5.0 * s },
                });
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolSnipQr, rect: qr_half });
            self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolEyedropper, rect: eye_half });
        }
        let _ = accent;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_calendar(
        &mut self,
        rt: &ID2D1DCRenderTarget,
        b: D2D_RECT_F,
        s: f32,
        alpha: f32,
        br_txt: &ID2D1SolidColorBrush,
        br_sub: &ID2D1SolidColorBrush,
        br_acc: &ID2D1SolidColorBrush,
        br_card: &ID2D1SolidColorBrush,
        br_hov: &ID2D1SolidColorBrush,
        br_on: &ID2D1SolidColorBrush,
        br_rim: &ID2D1SolidColorBrush,
    ) {
        // Sleek compact sub-view header: [ Overview | Notices | AI Agents ]
        let hdr_h = 20.0 * s;
        let seg_gap = 5.0 * s;
        let n_cnt = self.notice_mirror.items.len();
        let a_cnt = self.agent_events.len();
        let notices_lbl = if n_cnt > 0 { format!("{} · {}", tr("Notices"), n_cnt) } else { tr("Notices").into_owned() };
        let agents_lbl = if a_cnt > 0 { format!("{} · {}", tr("AI Agents"), a_cnt) } else { tr("AI Agents").into_owned() };
        let seg_w = 88.0 * s;
        let mut sx = b.left;
        for (sv, lbl) in [
            (CalSubView::Overview, tr("Overview").into_owned()),
            (CalSubView::Notices, notices_lbl),
            (CalSubView::Agents, agents_lbl),
        ] {
            let sr = D2D_RECT_F { left: sx, top: b.top, right: sx + seg_w, bottom: b.top + hdr_h };
            let srr = D2D1_ROUNDED_RECT { rect: sr, radiusX: 10.0 * s, radiusY: 10.0 * s };
            let act = self.cal_subview == sv;
            let hz = NotchHit::CalSetView(sv);
            unsafe {
                rt.FillRoundedRectangle(&srr, if act { br_on } else if self.hovered_hit == hz { br_hov } else { br_card });
                rt.DrawRoundedRectangle(&srr, if act { br_acc } else { br_rim }, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &lbl, tf, sr, if act { br_acc } else { br_sub });
            }
            self.hit_rects.push(NotchHitRect { zone: hz, rect: sr });
            sx += seg_w + seg_gap;
        }

        let area_top = b.top + hdr_h + 6.0 * s;

        // BATCH 4A: WINDOWS NOTIFICATIONS MIRROR FEED (Nano Banana Sheet D #01 Bottom!)
        if self.cal_subview == CalSubView::Notices {
            if !self.notice_mirror.items.is_empty() {
                let clr_r = D2D_RECT_F { left: b.right - 66.0 * s, top: b.top, right: b.right, bottom: b.top + hdr_h };
                unsafe {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: clr_r, radiusX: 10.0 * s, radiusY: 10.0 * s }, if self.hovered_hit == NotchHit::NoticeClearAll { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: clr_r, radiusX: 10.0 * s, radiusY: 10.0 * s }, br_rim, 0.75 * s, None);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &tr("Clear All"), tf, clr_r, br_sub);
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::NoticeClearAll, rect: clr_r });
            }

            let box_r = D2D_RECT_F { left: b.left, top: area_top, right: b.right, bottom: b.bottom };
            unsafe {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: box_r, radiusX: 14.0 * s, radiusY: 14.0 * s }, br_card);
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: box_r, radiusX: 14.0 * s, radiusY: 14.0 * s }, br_rim, 0.85 * s, None);
            }
            if self.notice_mirror.items.is_empty() {
                let msg = match self.notice_mirror.status {
                    NoticeAccessStatus::Denied | NoticeAccessStatus::Unavailable => tr("Enable Notification Access in Windows Settings to mirror alerts here"),
                    _ => tr("No recent Windows notifications"),
                };
                if let Some(ref tf) = self.tf_sub_sm {
                    draw_d2d_text(rt, &msg, tf, D2D_RECT_F { left: box_r.left + 16.0 * s, top: box_r.top + 22.0 * s, right: box_r.right - 16.0 * s, bottom: box_r.bottom - 44.0 * s }, br_sub);
                }
                if self.notice_mirror.status != NoticeAccessStatus::Allowed {
                    let btn_w = 156.0 * s;
                    let bx = (box_r.left + box_r.right - btn_w) * 0.5;
                    let btn_r = D2D_RECT_F { left: bx, top: box_r.bottom - 38.0 * s, right: bx + btn_w, bottom: box_r.bottom - 12.0 * s };
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: btn_r, radiusX: 9.0 * s, radiusY: 9.0 * s }, if self.hovered_hit == NotchHit::NoticeRequestAccess { br_hov } else { br_on });
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: btn_r, radiusX: 9.0 * s, radiusY: 9.0 * s }, br_acc, 0.85 * s, None);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &tr("Enable in Windows"), tf, btn_r, br_acc);
                    }
                    self.hit_rects.push(NotchHitRect { zone: NotchHit::NoticeRequestAccess, rect: btn_r });
                }
            } else {
                let show = self.notice_mirror.items.len().min(3);
                let row_h = (box_r.bottom - box_r.top - 12.0 * s) / 3.0;
                const BADGE_PAL: [(u8, u8, u8); 4] = [(96, 114, 246), (58, 206, 128), (244, 166, 68), (228, 108, 158)];
                for i in 0..show {
                    let item = self.notice_mirror.items[i].clone();
                    let ry0 = box_r.top + 6.0 * s + i as f32 * row_h;
                    let ry1 = ry0 + row_h;
                    let rcy = (ry0 + ry1) * 0.5;
                    if i > 0 {
                        unsafe { rt.DrawLine(pt2(box_r.left + 14.0 * s, ry0), pt2(box_r.right - 14.0 * s, ry0), br_rim, 0.7 * s, None); }
                    }
                    let (br_r, br_g, br_b) = BADGE_PAL[i % BADGE_PAL.len()];
                    let av_sz = 26.0 * s;
                    let av_r = D2D_RECT_F { left: box_r.left + 12.0 * s, top: rcy - av_sz * 0.5, right: box_r.left + 12.0 * s + av_sz, bottom: rcy + av_sz * 0.5 };
                    if let (Ok(br_av), Ok(br_w)) = unsafe {
                        (
                            rt.CreateSolidColorBrush(&rgba(br_r, br_g, br_b, alpha), None),
                            rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha), None),
                        )
                    } {
                        unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: av_r, radiusX: 7.5 * s, radiusY: 7.5 * s }, &br_av); }
                        let ch: String = item.app_name.chars().next().unwrap_or('W').to_uppercase().collect();
                        if let Some(ref tf) = self.tf_micro {
                            draw_d2d_text(rt, &ch, tf, av_r, &br_w);
                        }
                    }
                    let dis_r = D2D_RECT_F { left: box_r.right - 28.0 * s, top: rcy - 10.0 * s, right: box_r.right - 8.0 * s, bottom: rcy + 10.0 * s };
                    let time_r = D2D_RECT_F { left: dis_r.left - 50.0 * s, top: ry0 + 2.0 * s, right: dis_r.left - 4.0 * s, bottom: ry1 - 2.0 * s };
                    if let Some(ref tf) = self.tf_sub {
                        draw_d2d_text(rt, &item.title, tf, D2D_RECT_F { left: av_r.right + 10.0 * s, top: ry0 + 3.0 * s, right: time_r.left - 6.0 * s, bottom: rcy + 1.0 * s }, br_txt);
                    }
                    let sub_line = if item.body.is_empty() { item.app_name.clone() } else { item.body.clone() };
                    if let Some(ref tf) = self.tf_sub_sm {
                        draw_d2d_text(rt, &sub_line, tf, D2D_RECT_F { left: av_r.right + 10.0 * s, top: rcy, right: time_r.left - 6.0 * s, bottom: ry1 - 3.0 * s }, br_sub);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &item.time_label, tf, time_r, br_sub);
                        let hz = NotchHit::NoticeDismiss(item.id);
                        if self.hovered_hit == hz {
                            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: dis_r, radiusX: 6.0 * s, radiusY: 6.0 * s }, br_hov); }
                        }
                        draw_d2d_text(rt, "×", tf, dis_r, br_sub);
                        self.hit_rects.push(NotchHitRect { zone: hz, rect: dis_r });
                    }
                }
            }
            return;
        }

        // AI AGENTS — Clean Native Toggle Switch UI + Live Status Cards
        if self.cal_subview == CalSubView::Agents {
            let is_light_surface = unsafe { br_txt.GetColor().r < 0.5 };
            let has_live = self.pending_agent_gate.is_some()
                || self.agent_session.is_some()
                || !self.agent_events.is_empty();

            // Header right: clean [ Follow App / Risky Only / Ask All ] pill (+ Clear pill only when alerts exist)
            let clear_w = if !self.agent_events.is_empty() || self.agent_session.is_some() { 54.0 * s } else { 0.0 };
            let gate_r_end = if clear_w > 0.0 { b.right - clear_w - 6.0 * s } else { b.right };
            let gate_r = D2D_RECT_F { left: gate_r_end - 88.0 * s, top: b.top, right: gate_r_end, bottom: b.top + hdr_h };
            let gate_rr = D2D1_ROUNDED_RECT { rect: gate_r, radiusX: 9.0 * s, radiusY: 9.0 * s };
            let gate_active = self.agent_gate_mode != AgentGateMode::FollowApp;
            unsafe {
                rt.FillRoundedRectangle(
                    &gate_rr,
                    if gate_active { br_on } else if self.hovered_hit == NotchHit::AgentToggleGate { br_hov } else { br_card },
                );
                rt.DrawRoundedRectangle(&gate_rr, if gate_active { br_acc } else { br_rim }, 0.8 * s, None);
            }
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &tr(self.agent_gate_mode.label()), tf, gate_r, if gate_active { br_acc } else { br_txt });
            }
            self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentToggleGate, rect: gate_r });

            if clear_w > 0.0 {
                let clr_r = D2D_RECT_F { left: b.right - clear_w, top: b.top, right: b.right, bottom: b.top + hdr_h };
                let clr_rr = D2D1_ROUNDED_RECT { rect: clr_r, radiusX: 9.0 * s, radiusY: 9.0 * s };
                unsafe {
                    rt.FillRoundedRectangle(&clr_rr, if self.hovered_hit == NotchHit::AgentClearAll { br_hov } else { br_card });
                    rt.DrawRoundedRectangle(&clr_rr, br_rim, 0.8 * s, None);
                }
                if let Some(ref tf) = self.tf_badge {
                    draw_d2d_text(rt, &tr("Clear"), tf, clr_r, br_sub);
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentClearAll, rect: clr_r });
            }

            let list_r = D2D_RECT_F { left: b.left, top: area_top, right: b.right, bottom: b.bottom };
            let sw_on_col = if is_light_surface { rgba(24, 158, 92, alpha) } else { rgba(48, 206, 124, alpha) };
            let sw_off_col = if is_light_surface { rgba(20, 24, 34, alpha * 0.16) } else { rgba(255, 255, 255, alpha * 0.18) };
            let br_sw_on = unsafe { rt.CreateSolidColorBrush(&sw_on_col, None).ok() };
            let br_sw_off = unsafe { rt.CreateSolidColorBrush(&sw_off_col, None).ok() };
            let br_knob = unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha * 0.98), None).ok() };

            let draw_agent_toggle_grid = |grid_r: D2D_RECT_F, compact: bool, hit_rects: &mut Vec<NotchHitRect>| {
                let col_gap = 8.0 * s;
                let row_gap = if compact { 6.0 * s } else { 8.0 * s };
                let cw = ((grid_r.right - grid_r.left) - col_gap) * 0.5;
                let ch = ((grid_r.bottom - grid_r.top) - row_gap) * 0.5;
                for idx in 0..4u8 {
                    let col = (idx % 2) as f32;
                    let row = (idx / 2) as f32;
                    let x0 = grid_r.left + col * (cw + col_gap);
                    let y0 = grid_r.top + row * (ch + row_gap);
                    let cr = D2D_RECT_F { left: x0, top: y0, right: x0 + cw, bottom: y0 + ch };
                    let rr = D2D1_ROUNDED_RECT { rect: cr, radiusX: 12.0 * s, radiusY: 12.0 * s };
                    let kind = AgentIntegrationKind::from_index(idx);
                    let conn = self.agent_integ.connected[idx as usize];
                    let hz = NotchHit::AgentToggleIntegration(idx);
                    let hov = self.hovered_hit == hz;
                    unsafe {
                        rt.FillRoundedRectangle(&rr, if hov { br_hov } else { br_card });
                        rt.DrawRoundedRectangle(
                            &rr,
                            if conn {
                                br_sw_on.as_ref().unwrap_or(br_acc)
                            } else if hov {
                                br_acc
                            } else {
                                br_rim
                            },
                            if conn { 0.95 * s } else { 0.8 * s },
                            None,
                        );
                    }
                    let mid_y = (cr.top + cr.bottom) * 0.5;
                    // Status dot
                    if let Some(b_dot) = if conn { br_sw_on.as_ref() } else { br_sw_off.as_ref() } {
                        unsafe {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cr.left + 15.0 * s, mid_y), radiusX: 3.4 * s, radiusY: 3.4 * s }, b_dot);
                        }
                    }
                    // Label (+ subtle Active/Off sublabel when spacious)
                    let sw_w = 34.0 * s;
                    let sw_h = 19.0 * s;
                    let sw_r = D2D_RECT_F {
                        left: cr.right - 12.0 * s - sw_w,
                        top: mid_y - sw_h * 0.5,
                        right: cr.right - 12.0 * s,
                        bottom: mid_y + sw_h * 0.5,
                    };
                    let txt_r = sw_r.left - 8.0 * s;
                    if !compact && ch >= 44.0 * s {
                        if let Some(ref tf) = self.tf_sub {
                            draw_d2d_text(rt, kind.display_name(), tf, D2D_RECT_F { left: cr.left + 26.0 * s, top: cr.top + 8.0 * s, right: txt_r, bottom: mid_y + 2.0 * s }, br_txt);
                        }
                        if let Some(ref tf) = self.tf_sub_sm {
                            let st_lbl = if conn { tr("Connected") } else { tr("Off") };
                            draw_d2d_text(
                                rt,
                                &st_lbl,
                                tf,
                                D2D_RECT_F { left: cr.left + 26.0 * s, top: mid_y, right: txt_r, bottom: cr.bottom - 7.0 * s },
                                if conn { br_sw_on.as_ref().unwrap_or(br_sub) } else { br_sub },
                            );
                        }
                    } else if let Some(ref tf) = self.tf_sub {
                        draw_d2d_text(rt, kind.display_name(), tf, D2D_RECT_F { left: cr.left + 26.0 * s, top: cr.top, right: txt_r, bottom: cr.bottom }, br_txt);
                    }
                    // Native iOS/macOS toggle switch
                    let srad = sw_h * 0.5;
                    if let Some(trk) = if conn { br_sw_on.as_ref() } else { br_sw_off.as_ref() } {
                        unsafe {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sw_r, radiusX: srad, radiusY: srad }, trk);
                        }
                    }
                    if let Some(ref kn) = br_knob {
                        let kx = if conn { sw_r.right - srad } else { sw_r.left + srad };
                        unsafe {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(kx, mid_y), radiusX: srad - 2.3 * s, radiusY: srad - 2.3 * s }, kn);
                        }
                    }
                    hit_rects.push(NotchHitRect { zone: hz, rect: cr });
                }
            };

            if let Some(ref gate) = self.pending_agent_gate {
                // Pinned Interactive Allow / Deny / Focus Gate Card
                let card = list_r;
                let aura_c = rgba(248, 166, 66, alpha * if is_light_surface { 0.12 } else { 0.11 });
                let rim_c = if is_light_surface { rgba(226, 128, 22, alpha * 0.72) } else { rgba(248, 166, 66, alpha * 0.78) };
                if let (Ok(br_glow), Ok(br_ea)) = unsafe {
                    (rt.CreateSolidColorBrush(&aura_c, None), rt.CreateSolidColorBrush(&rim_c, None))
                } {
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: card, radiusX: 13.0 * s, radiusY: 13.0 * s }, &br_glow);
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: card, radiusX: 13.0 * s, radiusY: 13.0 * s }, &br_ea, 1.0 * s, None);
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(card.left + 16.0 * s, card.top + 22.0 * s), radiusX: 4.2 * s, radiusY: 4.2 * s }, &br_ea);
                    }
                }
                let hdr_txt = if gate.project.is_empty() {
                    format!("{} · {}", gate.agent, tr("Approve command?"))
                } else {
                    format!("{} · {} — {}", gate.agent, gate.project, tr("Approve command?"))
                };
                if let Some(ref tf) = self.tf_sub_sm {
                    draw_d2d_text(rt, &hdr_txt, tf, D2D_RECT_F { left: card.left + 28.0 * s, top: card.top + 11.0 * s, right: card.right - 12.0 * s, bottom: card.top + 31.0 * s }, br_sub);
                }
                if let Some(ref tf) = self.tf_sub {
                    draw_d2d_text(rt, &format!("$ {}", gate.command), tf, D2D_RECT_F { left: card.left + 14.0 * s, top: card.top + 36.0 * s, right: card.right - 14.0 * s, bottom: card.top + 62.0 * s }, br_txt);
                }
                let by0 = card.bottom - 38.0 * s;
                let by1 = card.bottom - 10.0 * s;
                let brad = (by1 - by0) * 0.5;
                let gap_x = 8.0 * s;
                let b_allow = D2D_RECT_F { left: card.left + 12.0 * s, top: by0, right: card.left + 148.0 * s, bottom: by1 };
                let b_deny = D2D_RECT_F { left: b_allow.right + gap_x, top: by0, right: b_allow.right + gap_x + 124.0 * s, bottom: by1 };
                let b_focus = D2D_RECT_F { left: b_deny.right + gap_x, top: by0, right: card.right - 12.0 * s, bottom: by1 };
                let ok_bg = rgba(28, 184, 104, alpha);
                let dn_bg = rgba(239, 68, 68, alpha * if is_light_surface { 0.12 } else { 0.20 });
                let dn_fg = if is_light_surface { rgba(185, 28, 28, alpha) } else { rgba(255, 138, 134, alpha) };
                if let (Ok(br_ok), Ok(br_wh), Ok(br_dn), Ok(br_dn_fg)) = unsafe {
                    (
                        rt.CreateSolidColorBrush(&ok_bg, None),
                        rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha), None),
                        rt.CreateSolidColorBrush(&dn_bg, None),
                        rt.CreateSolidColorBrush(&dn_fg, None),
                    )
                } {
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b_allow, radiusX: brad, radiusY: brad }, &br_ok);
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b_deny, radiusX: brad, radiusY: brad }, &br_dn);
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b_deny, radiusX: brad, radiusY: brad }, &br_dn_fg, 0.9 * s, None);
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b_focus, radiusX: brad, radiusY: brad }, if self.hovered_hit == NotchHit::AgentGateFocus { br_hov } else { br_card });
                        rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b_focus, radiusX: brad, radiusY: brad }, br_rim, 0.85 * s, None);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &format!("✓ {}", tr("Allow")), tf, b_allow, &br_wh);
                        draw_d2d_text(rt, &format!("✕ {}", tr("Deny")), tf, b_deny, &br_dn_fg);
                        draw_d2d_text(rt, &tr("Focus Window"), tf, b_focus, br_txt);
                    }
                }
                self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentGateAllow, rect: b_allow });
                self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentGateDeny, rect: b_deny });
                self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentGateFocus, rect: b_focus });
            } else if !has_live {
                // Default resting view: spacious, clean 2×2 Toggle Switch Grid!
                let mut local_hits = Vec::with_capacity(4);
                draw_agent_toggle_grid(list_r, false, &mut local_hits);
                self.hit_rects.extend(local_hits);
            } else {
                // Live activity view: live status card(s) on top + compact 2×2 toggles always reachable underneath
                let gap_y = 7.0 * s;
                let row_h = ((list_r.bottom - list_r.top) - gap_y) * 0.5;
                let mut slot = 0usize;
                if let Some(ref sess) = self.agent_session {
                    let ry0 = list_r.top;
                    let ry1 = ry0 + row_h;
                    let rcy = (ry0 + ry1) * 0.5;
                    let card = D2D_RECT_F { left: list_r.left, top: ry0, right: list_r.right, bottom: ry1 };
                    let (ar, ag, ab) = AgentStatusKind::Running.accent_rgb();
                    if let (Ok(br_ea), Ok(br_glow)) = unsafe {
                        (
                            rt.CreateSolidColorBrush(&rgba(ar, ag, ab, alpha), None),
                            rt.CreateSolidColorBrush(&rgba(ar, ag, ab, alpha * 0.13), None),
                        )
                    } {
                        unsafe {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: card, radiusX: 12.0 * s, radiusY: 12.0 * s }, &br_glow);
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: card, radiusX: 12.0 * s, radiusY: 12.0 * s }, &br_ea, 0.9 * s, None);
                            rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(card.left + 18.0 * s, rcy), radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_ea);
                        }
                    }
                    let el = sess.started_at.elapsed().as_secs();
                    let el_str = format!("{}:{:02}", el / 60, el % 60);
                    let desc = if sess.project.is_empty() {
                        format!("{} · {}", sess.agent, sess.activity)
                    } else {
                        format!("{} ({}) · {}", sess.agent, sess.project, sess.activity)
                    };
                    if let Some(ref tf) = self.tf_sub {
                        draw_d2d_text(rt, &desc, tf, D2D_RECT_F { left: card.left + 32.0 * s, top: ry0, right: card.right - 56.0 * s, bottom: ry1 }, br_txt);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &el_str, tf, D2D_RECT_F { left: card.right - 52.0 * s, top: ry0, right: card.right - 10.0 * s, bottom: ry1 }, br_acc);
                    }
                    slot = 1;
                }
                let max_ev = (2usize).saturating_sub(slot);
                let show = self.agent_events.len().min(max_ev);
                for i in 0..show {
                    let ev = self.agent_events[i].clone();
                    let row_idx = slot + i;
                    let ry0 = list_r.top + row_idx as f32 * (row_h + gap_y);
                    let ry1 = ry0 + row_h;
                    let rcy = (ry0 + ry1) * 0.5;
                    let card = D2D_RECT_F { left: list_r.left, top: ry0, right: list_r.right, bottom: ry1 };
                    let (ar, ag, ab) = ev.status.accent_rgb();
                    let is_app = ev.status == AgentStatusKind::Approval;
                    let show_focus = matches!(ev.status, AgentStatusKind::Approval | AgentStatusKind::Done);
                    if let (Ok(br_ea), Ok(br_glow)) = unsafe {
                        (
                            rt.CreateSolidColorBrush(&rgba(ar, ag, ab, alpha), None),
                            rt.CreateSolidColorBrush(&rgba(ar, ag, ab, alpha * 0.12), None),
                        )
                    } {
                        unsafe {
                            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: card, radiusX: 12.0 * s, radiusY: 12.0 * s }, if is_app { &br_glow } else { br_card });
                            rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: card, radiusX: 12.0 * s, radiusY: 12.0 * s }, if is_app { &br_ea } else { br_rim }, 0.9 * s, None);
                            rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(card.left + 18.0 * s, rcy), radiusX: 4.0 * s, radiusY: 4.0 * s }, &br_ea);
                        }
                    }
                    let btn_w = if show_focus { 68.0 * s } else { 44.0 * s };
                    if let Some(ref tf) = self.tf_sub {
                        draw_d2d_text(
                            rt,
                            &format!("{} · {}", ev.agent, ev.message),
                            tf,
                            D2D_RECT_F { left: card.left + 32.0 * s, top: ry0, right: card.right - btn_w - 14.0 * s, bottom: ry1 },
                            br_txt,
                        );
                    }
                    if show_focus {
                        let bh = 24.0 * s;
                        let brad = bh * 0.5;
                        let btn = D2D_RECT_F { left: card.right - btn_w - 10.0 * s, top: rcy - bh * 0.5, right: card.right - 10.0 * s, bottom: rcy + bh * 0.5 };
                        let btn_bg = rgba(ar, ag, ab, alpha * if is_light_surface { 0.14 } else { 0.22 });
                        let btn_rim = rgba(ar, ag, ab, alpha * 0.52);
                        let btn_fg = if is_light_surface {
                            rgba(ar.saturating_sub(42), ag.saturating_sub(42), ab.saturating_sub(42), alpha)
                        } else {
                            rgba(255, 255, 255, alpha * 0.96)
                        };
                        if let (Ok(br_bg), Ok(br_rm), Ok(br_fg)) = unsafe {
                            (
                                rt.CreateSolidColorBrush(&btn_bg, None),
                                rt.CreateSolidColorBrush(&btn_rim, None),
                                rt.CreateSolidColorBrush(&btn_fg, None),
                            )
                        } {
                            let brr = D2D1_ROUNDED_RECT { rect: btn, radiusX: brad, radiusY: brad };
                            unsafe {
                                rt.FillRoundedRectangle(&brr, &br_bg);
                                rt.DrawRoundedRectangle(&brr, &br_rm, 0.85 * s, None);
                            }
                            if let Some(ref tf) = self.tf_badge {
                                draw_d2d_text(rt, &format!("{} ›", tr("Open")), tf, btn, &br_fg);
                            }
                        }
                        self.hit_rects.push(NotchHitRect { zone: NotchHit::AgentFocusWindow(i), rect: btn });
                    } else if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &ev.time_label, tf, D2D_RECT_F { left: card.right - btn_w - 8.0 * s, top: ry0, right: card.right - 8.0 * s, bottom: ry1 }, br_sub);
                    }
                }
                if slot + show == 1 {
                    let bot_r = D2D_RECT_F { left: list_r.left, top: list_r.top + row_h + gap_y, right: list_r.right, bottom: list_r.bottom };
                    let mut local_hits = Vec::with_capacity(4);
                    draw_agent_toggle_grid(bot_r, true, &mut local_hits);
                    self.hit_rects.extend(local_hits);
                }
            }
            return;
        }

        // OVERVIEW (Mini Calendar + Weather + Vitals + Quick Reminder / Scan QR)
        let st = unsafe { GetLocalTime() };
        let base_total = (st.wYear as i32) * 12 + (st.wMonth as i32 - 1) + self.cal_month_offset;
        let view_y = base_total.div_euclid(12);
        let view_m = (base_total.rem_euclid(12) + 1) as u32;
        let is_cur_month = view_y == st.wYear as i32 && view_m == st.wMonth as u32;
        let (first_wd, days_in_month) = calendar_month_layout(view_y, view_m);

        // Left Bento Card: Crisp Glass Mini Month Calendar
        let cal_r = D2D_RECT_F { left: b.left, top: area_top, right: b.left + 238.0 * s, bottom: b.bottom };
        let cal_rr = D2D1_ROUNDED_RECT { rect: cal_r, radiusX: 14.0 * s, radiusY: 14.0 * s };
        unsafe {
            rt.FillRoundedRectangle(&cal_rr, br_card);
            rt.DrawRoundedRectangle(&cal_rr, br_rim, 0.85 * s, None);
        }
        let prev_r = D2D_RECT_F { left: cal_r.left + 8.0 * s, top: cal_r.top + 6.0 * s, right: cal_r.left + 28.0 * s, bottom: cal_r.top + 26.0 * s };
        let next_r = D2D_RECT_F { left: cal_r.right - 28.0 * s, top: cal_r.top + 6.0 * s, right: cal_r.right - 8.0 * s, bottom: cal_r.top + 26.0 * s };
        let title_r = D2D_RECT_F { left: prev_r.right + 4.0 * s, top: cal_r.top + 6.0 * s, right: next_r.left - 4.0 * s, bottom: cal_r.top + 26.0 * s };
        if self.hovered_hit == NotchHit::CalPrevMonth {
            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: prev_r, radiusX: 7.0 * s, radiusY: 7.0 * s }, br_hov); }
        }
        if self.hovered_hit == NotchHit::CalNextMonth {
            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: next_r, radiusX: 7.0 * s, radiusY: 7.0 * s }, br_hov); }
        }
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(rt, "‹", tf, prev_r, br_sub);
            draw_d2d_text(rt, "›", tf, next_r, br_sub);
        }
        if let Some(ref tf) = self.tf_micro {
            draw_d2d_text(rt, &format!("{} {}", tr_month(view_m), view_y), tf, title_r, br_txt);
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::CalPrevMonth, rect: prev_r });
        self.hit_rects.push(NotchHitRect { zone: NotchHit::CalNextMonth, rect: next_r });
        self.hit_rects.push(NotchHitRect { zone: NotchHit::CalToday, rect: title_r });

        let grid_l = cal_r.left + 8.0 * s;
        let cell_w = (cal_r.right - cal_r.left - 16.0 * s) / 7.0;
        let wd_y = cal_r.top + 28.0 * s;
        for wd in 0..7u16 {
            let wr = D2D_RECT_F { left: grid_l + wd as f32 * cell_w, top: wd_y, right: grid_l + (wd + 1) as f32 * cell_w, bottom: wd_y + 15.0 * s };
            if let Some(ref tf) = self.tf_badge {
                let s2: String = tr_weekday_short(wd).chars().take(2).collect();
                draw_d2d_text(rt, &s2, tf, wr, br_sub);
            }
        }
        let days_top = wd_y + 15.0 * s;
        let cell_h = ((cal_r.bottom - days_top - 5.0 * s) / 6.0).max(12.5 * s);
        for d in 1..=days_in_month {
            let slot = first_wd + (d - 1);
            let col = (slot % 7) as f32;
            let row = (slot / 7) as f32;
            let dr = D2D_RECT_F {
                left: grid_l + col * cell_w + 2.0 * s,
                top: days_top + row * cell_h + 1.0 * s,
                right: grid_l + (col + 1.0) * cell_w - 2.0 * s,
                bottom: days_top + (row + 1.0) * cell_h - 1.0 * s,
            };
            let is_today = is_cur_month && d == st.wDay as u32;
            if is_today {
                if let (Ok(br_w), Ok(br_ink)) = unsafe {
                    (
                        rt.CreateSolidColorBrush(&rgba(248, 250, 255, alpha * 0.94), None),
                        rt.CreateSolidColorBrush(&rgba(12, 14, 18, alpha), None),
                    )
                } {
                    unsafe {
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: dr, radiusX: 7.0 * s, radiusY: 7.0 * s }, &br_w);
                    }
                    if let Some(ref tf) = self.tf_badge {
                        draw_d2d_text(rt, &d.to_string(), tf, dr, &br_ink);
                    }
                }
            } else if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, &d.to_string(), tf, dr, br_txt);
            }
        }

        // Right Column: Weather Card + Vitals Card + Unified Bottom Split Pill
        let right_l = cal_r.right + 10.0 * s;
        let w_r = D2D_RECT_F { left: right_l, top: area_top, right: b.right, bottom: area_top + 40.0 * s };
        let w_rr = D2D1_ROUNDED_RECT { rect: w_r, radiusX: 12.0 * s, radiusY: 12.0 * s };
        unsafe {
            rt.FillRoundedRectangle(&w_rr, br_card);
            rt.DrawRoundedRectangle(&w_rr, br_rim, 0.85 * s, None);
        }
        draw_vec_icon(rt, VecIcon::Weather, w_r.left + 20.0 * s, w_r.top + 20.0 * s, 8.2 * s, br_acc, s);
        let temp_txt = if self.snap.weather_valid { format!("{}°C", self.snap.weather_temp_c.round() as i32) } else { "—°C".to_string() };
        let cond_txt = if self.snap.weather_valid && !self.snap.weather_cond.is_empty() { self.snap.weather_cond.clone() } else { tr("Local Weather").into_owned() };
        let city_txt = if self.snap.weather_valid && !self.snap.weather_city.is_empty() { self.snap.weather_city.clone() } else { format_local_clock(self.snap.use_24h) };
        if let Some(ref tf) = self.tf_sub {
            draw_d2d_text(rt, &cond_txt, tf, D2D_RECT_F { left: w_r.left + 36.0 * s, top: w_r.top + 3.0 * s, right: w_r.right - 56.0 * s, bottom: w_r.top + 20.0 * s }, br_txt);
        }
        if let Some(ref tf) = self.tf_sub_sm {
            draw_d2d_text(rt, &city_txt, tf, D2D_RECT_F { left: w_r.left + 36.0 * s, top: w_r.top + 20.0 * s, right: w_r.right - 56.0 * s, bottom: w_r.bottom - 3.0 * s }, br_sub);
        }
        if let Some(ref tf) = self.tf_num {
            draw_d2d_text(rt, &temp_txt, tf, D2D_RECT_F { left: w_r.right - 58.0 * s, top: w_r.top + 4.0 * s, right: w_r.right - 10.0 * s, bottom: w_r.bottom - 4.0 * s }, br_acc);
        }

        let vit_r = D2D_RECT_F { left: right_l, top: w_r.bottom + 6.0 * s, right: b.right, bottom: w_r.bottom + 60.0 * s };
        let vit_rr = D2D1_ROUNDED_RECT { rect: vit_r, radiusX: 13.0 * s, radiusY: 13.0 * s };
        unsafe {
            rt.FillRoundedRectangle(&vit_rr, br_card);
            rt.DrawRoundedRectangle(&vit_rr, br_rim, 0.85 * s, None);
        }
        let stats = [
            ("CPU", format!("{}%", self.snap.cpu_pct.round() as i32)),
            ("GPU", format!("{}%", self.snap.gpu_pct.round() as i32)),
            ("RAM", format!("{}%", self.snap.ram_pct.round() as i32)),
            ("TEMP", if self.snap.temp_c > 1.0 { format!("{}°", self.snap.temp_c.round() as i32) } else { "—".to_string() }),
        ];
        let sw = (vit_r.right - vit_r.left - 12.0 * s) / 4.0;
        for (i, (lbl, val)) in stats.iter().enumerate() {
            let x0 = vit_r.left + 6.0 * s + i as f32 * sw;
            if let Some(ref tf) = self.tf_badge {
                draw_d2d_text(rt, lbl, tf, D2D_RECT_F { left: x0, top: vit_r.top + 5.0 * s, right: x0 + sw, bottom: vit_r.top + 19.0 * s }, br_sub);
            }
            if let Some(ref tf) = self.tf_micro {
                draw_d2d_text(rt, val, tf, D2D_RECT_F { left: x0, top: vit_r.top + 19.0 * s, right: x0 + sw, bottom: vit_r.top + 36.0 * s }, br_txt);
            }
        }
        let net_txt = format!("↓ {:.1}  ↑ {:.1} MB/s", self.snap.net_down_mbps, self.snap.net_up_mbps);
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(rt, &net_txt, tf, D2D_RECT_F { left: vit_r.left + 8.0 * s, top: vit_r.bottom - 18.0 * s, right: vit_r.right - 8.0 * s, bottom: vit_r.bottom - 4.0 * s }, br_sub);
        }

        // Bottom unified split capsule: [+15m Break | Scan QR]
        let bot_top = vit_r.bottom + 8.0 * s;
        let cap_r = D2D_RECT_F { left: right_l, top: bot_top, right: b.right, bottom: b.bottom };
        let cap_rr = D2D1_ROUNDED_RECT { rect: cap_r, radiusX: 13.0 * s, radiusY: 13.0 * s };
        unsafe {
            rt.FillRoundedRectangle(&cap_rr, br_card);
            rt.DrawRoundedRectangle(&cap_rr, br_rim, 0.85 * s, None);
        }
        let mid = (cap_r.left + cap_r.right) * 0.5;
        let rem_r = D2D_RECT_F { left: cap_r.left, top: cap_r.top, right: mid, bottom: cap_r.bottom };
        let sq_r = D2D_RECT_F { left: mid, top: cap_r.top, right: cap_r.right, bottom: cap_r.bottom };
        let has_rem = self.reminders.next_active().is_some();
        if has_rem || self.hovered_hit == NotchHit::ReminderQuick15m {
            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rem_r, radiusX: 12.0 * s, radiusY: 12.0 * s }, if has_rem { br_on } else { br_hov }); }
        }
        if self.hovered_hit == NotchHit::ToolSnipQr {
            unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: sq_r, radiusX: 12.0 * s, radiusY: 12.0 * s }, br_hov); }
        }
        unsafe { rt.DrawLine(pt2(mid, cap_r.top + 8.0 * s), pt2(mid, cap_r.bottom - 8.0 * s), br_rim, 0.85 * s, None); }
        let cy = (cap_r.top + cap_r.bottom) * 0.5;
        draw_vec_icon(rt, VecIcon::Clock, rem_r.left + 14.0 * s, cy, 5.2 * s, br_acc, s);
        let rem_lbl = if let Some(nr) = self.reminders.next_active() {
            nr.remaining_text(crate::notch_pro::now_unix_secs())
        } else {
            format!("+15m {}", tr("Break"))
        };
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(rt, &rem_lbl, tf, D2D_RECT_F { left: rem_r.left + 22.0 * s, top: rem_r.top, right: rem_r.right - 4.0 * s, bottom: rem_r.bottom }, br_txt);
        }
        draw_vec_icon(rt, VecIcon::CameraSnip, sq_r.left + 14.0 * s, cy, 5.2 * s, br_txt, s);
        if let Some(ref tf) = self.tf_badge {
            draw_d2d_text(rt, &tr("Scan QR"), tf, D2D_RECT_F { left: sq_r.left + 22.0 * s, top: sq_r.top, right: sq_r.right - 4.0 * s, bottom: sq_r.bottom }, br_txt);
        }
        self.hit_rects.push(NotchHitRect { zone: NotchHit::ReminderQuick15m, rect: rem_r });
        self.hit_rects.push(NotchHitRect { zone: NotchHit::ToolSnipQr, rect: sq_r });
    }

    // =============================================================================================
    // Win32 Message & Gesture Handlers
    // =============================================================================================

    pub fn handle_nchittest(&self, screen_x: i32, screen_y: i32) -> LRESULT {
        if self.hidden_by_fullscreen || self.game_slim_strip_active || !self.window_shown {
            return LRESULT(-1);
        }
        let lx = (screen_x - self.canvas_x) as f32;
        let ly = (screen_y - self.canvas_y) as f32;
        let r = self.current_pill_rect;
        let hit_pad = 3.0 * self.dpi_u;
        let in_pill = lx >= r.left - hit_pad
            && lx <= r.right + hit_pad
            && ly >= (r.top - hit_pad).max(0.0)
            && ly <= r.bottom + hit_pad;
        let in_bubble = self
            .live_bubble_rect
            .map(|br| {
                lx >= br.left - hit_pad
                    && lx <= br.right + hit_pad
                    && ly >= (br.top - hit_pad).max(0.0)
                    && ly <= br.bottom + hit_pad
            })
            .unwrap_or(false);
        if in_pill || in_bubble {
            LRESULT(1)
        } else {
            LRESULT(-1)
        }
    }

    pub fn handle_set_cursor(&self) -> LRESULT {
        let cur_id = if self.eyedropper_active {
            IDC_CROSS
        } else if self.hovered_hit != NotchHit::None && self.hovered_hit != NotchHit::Body {
            IDC_HAND
        } else {
            IDC_ARROW
        };
        unsafe {
            if let Ok(c) = LoadCursorW(None, cur_id) {
                SetCursor(Some(c));
            }
        }
        LRESULT(1)
    }

    fn hit_test_local(&self, lx: f32, ly: f32) -> NotchHit {
        for hr in &self.hit_rects {
            if lx >= hr.rect.left && lx <= hr.rect.right && ly >= hr.rect.top && ly <= hr.rect.bottom {
                return hr.zone;
            }
        }
        let r = self.current_pill_rect;
        if lx >= r.left && lx <= r.right && ly >= r.top && ly <= r.bottom {
            NotchHit::Body
        } else {
            NotchHit::None
        }
    }

    pub fn handle_mouse_activate(&mut self) -> LRESULT {
        let mut pt = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pt) };
        let lx = (pt.x - self.canvas_x) as f32;
        let ly = (pt.y - self.canvas_y) as f32;
        self.handle_mouse_activate_at(lx, ly)
    }

    pub fn handle_mouse_activate_at(&mut self, lx: f32, ly: f32) -> LRESULT {
        let hit = self.hit_test_local(lx, ly);
        if hit == NotchHit::CalcInput {
            self.set_calc_focused(true);
            self.expanded_target = true;
            self.hover_leave_at = None;
            self.dirty = true;
            LRESULT(1) // MA_ACTIVATE — allows immediate typing on first click!
        } else if hit == NotchHit::ShelfSearchInput {
            self.set_shelf_search_focused(true);
            self.expanded_target = true;
            self.hover_leave_at = None;
            self.dirty = true;
            LRESULT(1)
        } else {
            if self.calc_focused && hit != NotchHit::CalcCopyResult {
                self.set_calc_focused(false);
                self.dirty = true;
            }
            if self.shelf_search_focused && hit != NotchHit::ShelfSearchClear {
                self.set_shelf_search_focused(false);
                self.dirty = true;
            }
            LRESULT(3) // MA_NOACTIVATE — never steal focus from apps or games!
        }
    }

    pub fn handle_capture_changed(&mut self) {
        self.dragging_volume = false;
        self.dragging_seek = false;
        self.seek_preview_frac = None;
        self.dragging_app_vol = None;
        self.pending_shelf_drag = None;
        self.pressed_hit = NotchHit::None;
        self.dirty = true;
    }

    pub fn handle_mouse_move(&mut self, lx: f32, ly: f32, cfg: &AppConfig) -> NotchAction {
        let pr = self.current_pill_rect;
        if pr.right > pr.left + 4.0 && pr.bottom > pr.top + 4.0 {
            self.skin_anim.set_hover(
                (lx - pr.left) / (pr.right - pr.left),
                (ly - pr.top) / (pr.bottom - pr.top),
            );
        }
        if !self.mouse_inside {
            self.mouse_inside = true;
            self.hover_leave_at = None;
            if !self.rearm_hover_after_leave
                && !self.blocks_hover_auto_expand()
                && cfg.notch_hover_expand
                && !self.expanded_target
            {
                self.hover_enter_at = Some(Instant::now());
            }
            unsafe {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }
            self.dirty = true;
        }

        if self.dragging_volume {
            if unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) == 0 } {
                self.dragging_volume = false;
                if !self.hwnd.0.is_null() {
                    unsafe { let _ = ReleaseCapture(); }
                }
            } else if let Some(sr) = self.find_hit_rect(NotchHit::VolSlider) {
                let frac = ((lx - sr.left) / (sr.right - sr.left).max(1.0)).clamp(0.0, 1.0);
                let vol = (frac * 100.0).round() as u8;
                if vol != self.snap.cc.vol_pct {
                    self.snap.cc.vol_pct = vol;
                    self.snap.cc.vol_muted = false;
                    self.dirty = true;
                    return NotchAction::SendCc(CcAction::SetVolume(vol));
                }
            }
            return NotchAction::None;
        }

        if self.dragging_seek {
            if unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) == 0 } {
                self.dragging_seek = false;
                if !self.hwnd.0.is_null() {
                    unsafe { let _ = ReleaseCapture(); }
                }
                let frac = self.seek_preview_frac.take();
                if let Some(f) = frac {
                    if self.snap.timeline.duration_secs > 0.5 {
                        let secs = (f * self.snap.timeline.duration_secs).round() as u32;
                        return NotchAction::SendCc(CcAction::MediaSeek(secs));
                    }
                }
            } else if let Some(sr) = self.find_hit_rect(NotchHit::SeekBar) {
                let frac = ((lx - sr.left) / (sr.right - sr.left).max(1.0)).clamp(0.0, 1.0);
                self.seek_preview_frac = Some(frac);
                self.dirty = true;
            }
            return NotchAction::None;
        }

        if let Some(app_idx) = self.dragging_app_vol {
            if unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) == 0 } {
                self.dragging_app_vol = None;
                if !self.hwnd.0.is_null() {
                    unsafe { let _ = ReleaseCapture(); }
                }
            } else if let Some(sr) = self.find_hit_rect(NotchHit::AppVolSlider(app_idx)) {
                let frac = ((lx - sr.left) / (sr.right - sr.left).max(1.0)).clamp(0.0, 1.0);
                let pct = (frac * 100.0).round() as u8;
                if let Some(sess) = self.snap.app_sessions.get_mut(app_idx) {
                    if sess.vol_pct != pct {
                        sess.vol_pct = pct;
                        if pct > 0 {
                            sess.muted = false;
                        }
                        let pid = sess.pid;
                        self.dirty = true;
                        return NotchAction::SendCc(CcAction::SetAppVolume { pid, pct });
                    }
                }
            }
            return NotchAction::None;
        }

        if let Some((idx, start_pt)) = self.pending_shelf_drag {
            let mut cur_pt = POINT::default();
            let _ = unsafe { GetCursorPos(&mut cur_pt) };
            if (cur_pt.x - start_pt.x).abs() > 6 || (cur_pt.y - start_pt.y).abs() > 6 {
                self.pending_shelf_drag = None;
                self.pressed_hit = NotchHit::None;
                if let Some(item) = self.shelf_items.get(idx).cloned() {
                    if item.is_file {
                        let _ = start_file_drag_out(&item.payload);
                        self.dirty = true;
                    }
                }
            }
        }

        let next_hit = self.hit_test_local(lx, ly);
        if next_hit != self.hovered_hit {
            self.hovered_hit = next_hit;
            self.dirty = true;
        }
        NotchAction::None
    }

    pub fn handle_mouse_leave(&mut self) {
        self.mouse_inside = false;
        self.hovered_hit = NotchHit::None;
        self.hover_enter_at = None;
        if self.expanded_target
            && !self.pinned_open
            && !self.calc_focused
            && !self.shelf_search_focused
            && self.phone_drop.is_none()
            && self.snip_qr.is_none()
        {
            self.hover_leave_at = Some(Instant::now());
        }
        self.dirty = true;
    }

    pub fn handle_lbutton_down(&mut self, lx: f32, ly: f32) -> NotchAction {
        let pr = self.current_pill_rect;
        if pr.right > pr.left + 4.0 && pr.bottom > pr.top + 4.0 {
            self.skin_anim.trigger_impulse(
                (lx - pr.left) / (pr.right - pr.left),
                (ly - pr.top) / (pr.bottom - pr.top),
            );
        }
        let hit = self.hit_test_local(lx, ly);
        self.pressed_hit = hit;
        if hit == NotchHit::CalcInput {
            self.set_calc_focused(true);
        } else if hit == NotchHit::ShelfSearchInput {
            self.set_shelf_search_focused(true);
        } else {
            if hit != NotchHit::CalcCopyResult && self.calc_focused {
                self.set_calc_focused(false);
            }
            if hit != NotchHit::ShelfSearchClear && self.shelf_search_focused {
                self.set_shelf_search_focused(false);
            }
        }
        self.dirty = true;

        if hit == NotchHit::VolSlider {
            self.dragging_volume = true;
            if !self.hwnd.0.is_null() {
                unsafe { let _ = SetCapture(self.hwnd); }
            }
            if let Some(sr) = self.find_hit_rect(NotchHit::VolSlider) {
                let frac = ((lx - sr.left) / (sr.right - sr.left).max(1.0)).clamp(0.0, 1.0);
                let vol = (frac * 100.0).round() as u8;
                self.snap.cc.vol_pct = vol;
                self.snap.cc.vol_muted = false;
                return NotchAction::SendCc(CcAction::SetVolume(vol));
            }
        }
        if hit == NotchHit::SeekBar && self.snap.timeline.duration_secs > 0.5 {
            self.dragging_seek = true;
            if !self.hwnd.0.is_null() {
                unsafe { let _ = SetCapture(self.hwnd); }
            }
            if let Some(sr) = self.find_hit_rect(NotchHit::SeekBar) {
                let frac = ((lx - sr.left) / (sr.right - sr.left).max(1.0)).clamp(0.0, 1.0);
                self.seek_preview_frac = Some(frac);
            }
        }
        if let NotchHit::AppVolSlider(app_idx) = hit {
            self.dragging_app_vol = Some(app_idx);
            if !self.hwnd.0.is_null() {
                unsafe { let _ = SetCapture(self.hwnd); }
            }
            if let Some(sr) = self.find_hit_rect(NotchHit::AppVolSlider(app_idx)) {
                let frac = ((lx - sr.left) / (sr.right - sr.left).max(1.0)).clamp(0.0, 1.0);
                let pct = (frac * 100.0).round() as u8;
                if let Some(sess) = self.snap.app_sessions.get_mut(app_idx) {
                    sess.vol_pct = pct;
                    if pct > 0 {
                        sess.muted = false;
                    }
                    let pid = sess.pid;
                    return NotchAction::SendCc(CcAction::SetAppVolume { pid, pct });
                }
            }
        }
        if let NotchHit::ShelfItem(idx) = hit {
            let mut pt = POINT::default();
            let _ = unsafe { GetCursorPos(&mut pt) };
            self.pending_shelf_drag = Some((idx, pt));
        }
        NotchAction::None
    }

    pub fn handle_lbutton_up(&mut self, lx: f32, ly: f32, cfg: &AppConfig) -> NotchAction {
        let was_dragging_vol = self.dragging_volume;
        let was_dragging_slider = self.dragging_volume || self.dragging_seek || self.dragging_app_vol.is_some();
        self.dragging_volume = false;
        self.dragging_app_vol = None;
        self.pending_shelf_drag = None;
        if was_dragging_vol {
            self.vol_drag_hold_until = Some(Instant::now() + Duration::from_millis(280));
        }
        if was_dragging_slider && !self.hwnd.0.is_null() {
            unsafe { let _ = ReleaseCapture(); }
        }
        if self.dragging_seek {
            self.dragging_seek = false;
            if let Some(f) = self.seek_preview_frac.take() {
                if self.snap.timeline.duration_secs > 0.5 {
                    let secs = (f * self.snap.timeline.duration_secs).round() as u32;
                    self.snap.timeline.position_secs = secs as f32;
                    self.snap.timeline.updated_at = Instant::now();
                    self.dirty = true;
                    return NotchAction::SendCc(CcAction::MediaSeek(secs));
                }
            }
        }

        let hit = self.hit_test_local(lx, ly);
        let prev_press = self.pressed_hit;
        self.pressed_hit = NotchHit::None;
        self.dirty = true;

        // Allow clicks when pointer started on this button OR shifted slightly from Body during spring settle.
        if hit == NotchHit::None
            || (prev_press != NotchHit::None && prev_press != NotchHit::Body && prev_press != hit)
        {
            return NotchAction::None;
        }

        // Clicking the compact or mid-opening pill ALWAYS commits to expanding it (never slams shut while hover-opening!).
        if self.expand_t < 0.35 && hit == NotchHit::Body {
            self.expanded_target = true;
            self.expanded_at = Instant::now();
            self.hover_enter_at = None;
            self.hover_leave_at = None;
            return NotchAction::None;
        }

        match hit {
            NotchHit::Tab(tab) => {
                self.active_tab = tab;
                if tab != NotchTab::Tools {
                    self.set_calc_focused(false);
                }
                if tab != NotchTab::Shelf {
                    self.set_shelf_search_focused(false);
                }
                NotchAction::None
            }
            NotchHit::PinToggle => {
                self.pinned_open = !self.pinned_open;
                if self.pinned_open {
                    self.expanded_target = true;
                }
                NotchAction::None
            }
            NotchHit::CaffeinateToggle => {
                self.keep_awake = !self.keep_awake;
                set_keep_awake(self.keep_awake);
                NotchAction::None
            }
            NotchHit::FocusMediaArt => NotchAction::SendCc(CcAction::FocusMediaWindow),
            NotchHit::MediaPrev => {
                self.btn_bounce = 1.0;
                NotchAction::SendCc(CcAction::MediaPrev)
            }
            NotchHit::MediaPlayPause => {
                self.btn_bounce = 1.0;
                NotchAction::SendCc(CcAction::MediaPlayPause)
            }
            NotchHit::MediaNext => {
                self.btn_bounce = 1.0;
                NotchAction::SendCc(CcAction::MediaNext)
            }
            NotchHit::VolMute => NotchAction::SendCc(CcAction::ToggleMute),
            NotchHit::AudioOutputCycle => {
                let devs = &self.snap.cc.audio_outputs;
                if devs.len() >= 2 {
                    let cur = devs.iter().position(|d| d.is_default).unwrap_or(0);
                    let next = (cur + 1) % devs.len();
                    NotchAction::SendCc(CcAction::SetAudioOutput(devs[next].id.clone()))
                } else {
                    NotchAction::None
                }
            }
            NotchHit::AppMute(i) => self
                .snap
                .app_sessions
                .get(i)
                .map(|s| NotchAction::SendCc(CcAction::ToggleAppMute(s.pid)))
                .unwrap_or(NotchAction::None),
            NotchHit::ShelfOpen(idx) => {
                if let Some(item) = self.shelf_items.get(idx) {
                    if item.is_file {
                        let wpath: Vec<u16> = item.payload.encode_utf16().chain(std::iter::once(0)).collect();
                        unsafe {
                            let _ = ShellExecuteW(None, w!("open"), PCWSTR(wpath.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                        }
                    }
                }
                NotchAction::None
            }
            NotchHit::ShelfCopy(idx) => {
                if let Some(item) = self.shelf_items.get(idx).cloned() {
                    write_clipboard_text_pub(&item.payload);
                    return NotchAction::CopyClipboardText(item.payload);
                }
                NotchAction::None
            }
            NotchHit::ShelfPin(idx) => {
                if let Some(item) = self.shelf_items.get_mut(idx) {
                    item.pinned = !item.pinned;
                }
                NotchAction::None
            }
            NotchHit::ShelfFilter(ftab) => {
                self.shelf_filter = ftab;
                NotchAction::None
            }
            NotchHit::ShelfSearchInput => {
                self.set_shelf_search_focused(true);
                self.expanded_target = true;
                if !self.hwnd.0.is_null() {
                    unsafe {
                        let _ = SetForegroundWindow(self.hwnd);
                    }
                }
                NotchAction::None
            }
            NotchHit::ShelfSearchClear => {
                self.shelf_search.clear();
                NotchAction::None
            }
            NotchHit::ShelfSnippetCopy(idx) => {
                if let Some(sn) = self.snippets.get(idx).cloned() {
                    write_clipboard_text_pub(&sn.body);
                    self.snippet_copied_idx = Some((idx, Instant::now()));
                    return NotchAction::CopyClipboardText(sn.body);
                }
                NotchAction::None
            }
            NotchHit::ShelfSnippetDelete(idx) => {
                if idx < self.snippets.len() {
                    self.snippets.remove(idx);
                    save_quick_snippets(&self.snippets);
                }
                NotchAction::None
            }
            NotchHit::ShelfSnippetAddClip => {
                let mut saved_ok = false;
                if let Some(txt) = crate::widgets_extra::read_clipboard_text_pub() {
                    let trimmed = txt.trim();
                    if !trimmed.is_empty() {
                        let first_line = trimmed
                            .lines()
                            .find(|l| !l.trim().is_empty())
                            .unwrap_or(trimmed)
                            .trim();
                        let title: String = first_line.chars().take(20).collect();
                        self.snippets.insert(0, QuickSnippet {
                            title,
                            body: trimmed.to_string(),
                        });
                        self.snippets.truncate(16);
                        save_quick_snippets(&self.snippets);
                        saved_ok = true;
                    }
                }
                if cfg.notch_show_hud_alerts {
                    self.trigger_hud(NotchHudAlert {
                        kind: NotchHudKind::ShelfDropped,
                        label: if saved_ok { tr("Snippet Saved").into_owned() } else { tr("Copy text first").into_owned() },
                        value_text: if saved_ok { "Snips".into() } else { String::new() },
                        progress: None,
                        accent_rgb: if saved_ok { (46, 229, 138) } else { (245, 166, 66) },
                        expires_at: Instant::now() + Duration::from_millis(1500),
                    });
                }
                NotchAction::None
            }
            NotchHit::ShelfRemove(idx) => {
                if idx < self.shelf_items.len() {
                    let removed = self.shelf_items.remove(idx);
                    self.shelf_thumbs.remove(&removed.payload);
                    self.sync_phone_drop_shared_files();
                }
                NotchAction::None
            }
            NotchHit::ShelfAddClip => {
                // Check clipboard screenshot image FIRST, then fall back to text!
                if let Some(img_path) = save_clipboard_image_to_temp() {
                    self.add_shelf_item(ShelfItem::from_file_path(&img_path));
                } else if let Some(txt) = crate::widgets_extra::read_clipboard_text_pub() {
                    if !txt.trim().is_empty() {
                        self.add_shelf_item(ShelfItem::from_text(&txt));
                    }
                }
                NotchAction::None
            }
            NotchHit::ShelfPhoneQrToggle => {
                if let Some(mut srv) = self.phone_drop.take() {
                    srv.stop();
                } else {
                    self.phone_drop = PhoneDropServer::start();
                    self.phone_drop_count = 0;
                    self.sync_phone_drop_shared_files();
                    self.active_tab = NotchTab::Shelf;
                    self.expanded_target = true;
                }
                NotchAction::None
            }
            NotchHit::ShelfOpenPhoneFolder => {
                let dir = self
                    .phone_drop
                    .as_ref()
                    .map(|s| s.save_dir.clone())
                    .unwrap_or_else(crate::notch_utils::phone_drop_save_dir);
                let dir_str = dir.to_string_lossy().into_owned();
                std::thread::spawn(move || {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(&dir_str)
                        .spawn();
                });
                NotchAction::None
            }
            NotchHit::ShelfClearAll => {
                // Keep pinned items safe when clearing non-pinned clips!
                let any_unpinned = self.shelf_items.iter().any(|x| !x.pinned);
                if any_unpinned {
                    self.shelf_items.retain(|x| x.pinned);
                } else {
                    self.shelf_items.clear();
                }
                let kept: std::collections::HashSet<String> =
                    self.shelf_items.iter().map(|x| x.payload.clone()).collect();
                self.shelf_thumbs.retain(|k, _| kept.contains(k));
                self.shelf_flash_until = None;
                self.sync_phone_drop_shared_files();
                NotchAction::None
            }
            NotchHit::ConvertPickFile => {
                self.converter.launch_file_picker();
                NotchAction::None
            }
            NotchHit::ConvertUseShelf(idx) => {
                if let Some(it) = self.shelf_items.get(idx) {
                    if it.is_file {
                        let p = std::path::PathBuf::from(&it.payload);
                        self.set_convert_source(p);
                    }
                }
                NotchAction::None
            }
            NotchHit::ConvertTarget(idx) => {
                if !self.convert_sources.is_empty() {
                    if let Some(tgt) = self.convert_targets.get(idx).cloned() {
                        if let Some(tool) = tgt.needs_tool {
                            self.convert_prompt_tool = Some(tool);
                        } else {
                            self.convert_prompt_tool = None;
                            self.convert_last_added_out = None;
                            self.converter.start_convert_batch(self.convert_sources.clone(), tgt);
                        }
                    }
                }
                NotchAction::None
            }
            NotchHit::ConvertPagePrev => {
                if self.convert_page > 0 {
                    self.convert_page -= 1;
                }
                NotchAction::None
            }
            NotchHit::ConvertPageNext => {
                let total_pages = (self.convert_targets.len().max(1) + 7) / 8;
                if self.convert_page + 1 < total_pages {
                    self.convert_page += 1;
                }
                NotchAction::None
            }
            NotchHit::ConvertInstallTool(tool) => {
                self.convert_last_added_out = None;
                self.converter.start_install_tool(tool);
                NotchAction::None
            }
            NotchHit::ConvertClearFile => {
                self.convert_sources.clear();
                self.convert_page = 0;
                self.convert_targets.clear();
                self.convert_prompt_tool = None;
                self.converter.reset_state();
                NotchAction::None
            }
            NotchHit::ConvertOpenOutput => {
                if let ConvertJobState::Done { output_path, .. } = self.converter.snapshot_state() {
                    open_path_in_shell(&output_path);
                }
                NotchAction::None
            }
            NotchHit::ConvertOpenFolder => {
                let target = match self.converter.snapshot_state() {
                    ConvertJobState::Done { output_path, .. } if output_path.is_dir() => output_path,
                    ConvertJobState::Done { output_path, .. } => {
                        output_path.parent().map(|p| p.to_path_buf()).unwrap_or_else(converted_output_dir)
                    }
                    _ => converted_output_dir(),
                };
                let dir_str = target.to_string_lossy().into_owned();
                std::thread::spawn(move || {
                    let _ = std::process::Command::new("explorer.exe").arg(&dir_str).spawn();
                });
                NotchAction::None
            }
            NotchHit::ConvertResetStatus => {
                self.convert_prompt_tool = None;
                self.converter.reset_state();
                NotchAction::None
            }
            NotchHit::PomoToggle => NotchAction::PomodoroToggle,
            NotchHit::PomoReset => NotchAction::PomodoroReset,
            NotchHit::PomoPreset => NotchAction::PomodoroCyclePreset,
            NotchHit::PomoStepMins(dm) => NotchAction::PomodoroStepMins(dm),
            NotchHit::ToolEyedropper => {
                self.eyedropper_active = true;
                self.eyedropper_arm_at = Some(Instant::now());
                self.expanded_target = false;
                self.set_calc_focused(false);
                NotchAction::None
            }
            NotchHit::ToolMicMute => {
                if let Some(muted) = toggle_default_mic_mute() {
                    self.privacy.mic_muted = muted;
                    if cfg.notch_show_hud_alerts {
                        self.trigger_hud(NotchHudAlert {
                            kind: NotchHudKind::Muted,
                            label: if muted { tr("Mic Muted").into_owned() } else { tr("Mic Live").into_owned() },
                            value_text: if muted { "OFF".into() } else { "ON".into() },
                            progress: None,
                            accent_rgb: if muted { (255, 69, 58) } else { (46, 229, 138) },
                            expires_at: Instant::now() + Duration::from_millis(1600),
                        });
                    }
                }
                NotchAction::None
            }
            NotchHit::ToolPinTop => {
                let mut target_hw = if self.pinned_top_hwnd != 0 && is_window_topmost(self.pinned_top_hwnd) {
                    self.pinned_top_hwnd
                } else {
                    self.last_external_hwnd
                };
                if target_hw == 0 {
                    if let Some((hw, title)) = capture_external_foreground(std::process::id()) {
                        self.last_external_hwnd = hw;
                        self.last_external_title = title;
                        target_hw = hw;
                    }
                }
                if let Some((now_top, title)) = toggle_window_always_on_top(target_hw) {
                    self.pinned_top_hwnd = if now_top { target_hw } else { 0 };
                    let short_t: String = title.chars().take(24).collect();
                    if cfg.notch_show_hud_alerts {
                        self.trigger_hud(NotchHudAlert {
                            kind: NotchHudKind::ShelfDropped,
                            label: if now_top { tr("Pinned On Top").into_owned() } else { tr("Unpinned Window").into_owned() },
                            value_text: short_t,
                            progress: None,
                            accent_rgb: if now_top { (245, 166, 66) } else { (150, 164, 186) },
                            expires_at: Instant::now() + Duration::from_millis(1800),
                        });
                    }
                } else if cfg.notch_show_hud_alerts {
                    self.trigger_hud(NotchHudAlert {
                        kind: NotchHudKind::ShelfDropped,
                        label: tr("Click an app first").into_owned(),
                        value_text: String::new(),
                        progress: None,
                        accent_rgb: (245, 166, 66),
                        expires_at: Instant::now() + Duration::from_millis(1600),
                    });
                }
                NotchAction::None
            }
            NotchHit::ToolSnipQr => {
                if let Some(mut prev) = self.snip_qr.take() {
                    prev.stop();
                }
                self.hide_temporarily_for_screen_capture();
                self.snip_qr_rx = Some(spawn_screen_drag_snip_to_qr());
                NotchAction::None
            }
            NotchHit::SnipQrClose => {
                if let Some(mut srv) = self.snip_qr.take() {
                    srv.stop();
                }
                self.snip_preview_bmp = None;
                self.snip_show_phone_qr = false;
                NotchAction::None
            }
            NotchHit::SnipTogglePhoneQr => {
                self.snip_show_phone_qr = !self.snip_show_phone_qr;
                NotchAction::None
            }
            NotchHit::SnipDecodedOpen => {
                if let Some(ref srv) = self.snip_qr {
                    if let Some(ref payload) = srv.decoded_qr {
                        let trimmed = payload.trim();
                        let url_to_open = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                            Some(trimmed.to_string())
                        } else if trimmed.starts_with("www.") {
                            Some(format!("https://{}", trimmed))
                        } else {
                            None
                        };
                        if let Some(u) = url_to_open {
                            let wu: Vec<u16> = u.encode_utf16().chain(std::iter::once(0)).collect();
                            unsafe {
                                let _ = ShellExecuteW(
                                    None,
                                    w!("open"),
                                    PCWSTR(wu.as_ptr()),
                                    PCWSTR::null(),
                                    PCWSTR::null(),
                                    SW_SHOWNORMAL,
                                );
                            }
                            self.expanded_target = false;
                        } else {
                            write_clipboard_text_pub(trimmed);
                            self.qr_copied_at = Some(Instant::now());
                            return NotchAction::CopyClipboardText(trimmed.to_string());
                        }
                    }
                }
                NotchAction::None
            }
            NotchHit::SnipDecodedCopy => {
                if let Some(ref srv) = self.snip_qr {
                    if let Some(ref payload) = srv.decoded_qr {
                        let txt = payload.clone();
                        write_clipboard_text_pub(&txt);
                        self.qr_copied_at = Some(Instant::now());
                        return NotchAction::CopyClipboardText(txt);
                    }
                }
                NotchAction::None
            }
            NotchHit::ToolsToggleMixer => {
                self.tools_subview = if self.tools_subview == ToolsSubView::Mixer {
                    ToolsSubView::Controls
                } else {
                    ToolsSubView::Mixer
                };
                NotchAction::None
            }
            NotchHit::ToolsSetView(sv) => {
                self.tools_subview = sv;
                if sv != ToolsSubView::Controls {
                    self.set_calc_focused(false);
                }
                NotchAction::None
            }
            NotchHit::CreatorEdgeLightToggle => {
                let _ = self.toggle_edge_light(cfg);
                NotchAction::None
            }
            NotchHit::CreatorEdgeLightTemp(warmth) => {
                let w = warmth.clamp(-100, 100);
                if self.edge_light.is_active() {
                    self.edge_light.sync(true, self.mon_rect, cfg.notch_edge_light_width, w);
                }
                NotchAction::UpdateCreatorConfig {
                    edge_light_width: None,
                    edge_light_warmth: Some(w),
                    teleprompter_wpm: None,
                    teleprompter_hide_share: None,
                    teleprompter_script: None,
                }
            }
            NotchHit::CreatorEdgeLightWidth(delta) => {
                let next_w = (cfg.notch_edge_light_width as i16 + delta as i16).clamp(2, 14) as u8;
                if self.edge_light.is_active() {
                    self.edge_light.sync(true, self.mon_rect, next_w, cfg.notch_edge_light_warmth);
                }
                NotchAction::UpdateCreatorConfig {
                    edge_light_width: Some(next_w),
                    edge_light_warmth: None,
                    teleprompter_wpm: None,
                    teleprompter_hide_share: None,
                    teleprompter_script: None,
                }
            }
            NotchHit::CreatorPrivacyCloak => {
                let _ = self.toggle_privacy_cloak();
                NotchAction::None
            }
            NotchHit::CreatorTeleprompterOpen => {
                self.tools_subview = ToolsSubView::Teleprompter;
                self.pinned_open = true;
                NotchAction::None
            }
            NotchHit::CreatorTeleprompterPlayPause => {
                self.teleprompter.toggle_play(&cfg.notch_teleprompter_script);
                NotchAction::None
            }
            NotchHit::CreatorTeleprompterWpm(delta) => {
                let next_wpm = (cfg.notch_teleprompter_wpm as i32 + delta as i32).clamp(60, 300) as u16;
                NotchAction::UpdateCreatorConfig {
                    edge_light_width: None,
                    edge_light_warmth: None,
                    teleprompter_wpm: Some(next_wpm),
                    teleprompter_hide_share: None,
                    teleprompter_script: None,
                }
            }
            NotchHit::CreatorTeleprompterHideShare => {
                NotchAction::UpdateCreatorConfig {
                    edge_light_width: None,
                    edge_light_warmth: None,
                    teleprompter_wpm: None,
                    teleprompter_hide_share: Some(!cfg.notch_teleprompter_hide_share),
                    teleprompter_script: None,
                }
            }
            NotchHit::CreatorTeleprompterRestart => {
                self.teleprompter.restart();
                NotchAction::None
            }
            NotchHit::CreatorTeleprompterPaste => {
                if let Some(txt) = read_clipboard_text_utf16() {
                    self.teleprompter.restart();
                    return NotchAction::UpdateCreatorConfig {
                        edge_light_width: None,
                        edge_light_warmth: None,
                        teleprompter_wpm: None,
                        teleprompter_hide_share: None,
                        teleprompter_script: Some(txt),
                    };
                }
                NotchAction::None
            }
            NotchHit::CreatorRecFull => {
                self.voice_memo.last_saved = None;
                self.start_recording_full(cfg);
                NotchAction::None
            }
            NotchHit::CreatorRecArea => {
                self.voice_memo.last_saved = None;
                self.start_recording_area();
                NotchAction::None
            }
            NotchHit::CreatorRecStop => {
                self.stop_recording();
                NotchAction::None
            }
            NotchHit::CreatorRecCopy => {
                if let Some(ref saved) = self.recorder.last_saved {
                    let _ = copy_file_to_clipboard(&saved.path);
                    self.rec_copied_at = Some(Instant::now());
                }
                NotchAction::None
            }
            NotchHit::CreatorRecOpen => {
                if let Some(ref saved) = self.recorder.last_saved {
                    open_path_in_shell(&saved.path);
                }
                NotchAction::None
            }
            NotchHit::CreatorRecDismiss => {
                self.recorder.last_saved = None;
                self.rec_copied_at = None;
                NotchAction::None
            }
            NotchHit::CreatorVoiceMemoStart => {
                self.recorder.last_saved = None;
                self.voice_memo.last_saved = None;
                self.voice_memo.last_error = None;
                if let Err(e) = self.voice_memo.start() {
                    self.voice_memo.last_error = Some(e);
                } else {
                    self.expanded_target = false;
                    self.pinned_open = false;
                }
                NotchAction::None
            }
            NotchHit::CreatorVoiceMemoStop => {
                self.voice_memo.stop();
                NotchAction::None
            }
            NotchHit::CreatorVoiceMemoCopy => {
                if let Some(ref saved) = self.voice_memo.last_saved {
                    let _ = copy_file_to_clipboard(&saved.path);
                    self.memo_copied_at = Some(Instant::now());
                }
                NotchAction::None
            }
            NotchHit::CreatorVoiceMemoOpen => {
                if let Some(ref saved) = self.voice_memo.last_saved {
                    open_path_in_shell(&saved.path);
                }
                NotchAction::None
            }
            NotchHit::CreatorVoiceMemoDismiss => {
                self.voice_memo.last_saved = None;
                self.voice_memo.last_error = None;
                self.memo_copied_at = None;
                NotchAction::None
            }
            NotchHit::SnipQrOpenFile => {
                if let Some(ref srv) = self.snip_qr {
                    let path = srv.file_path.clone();
                    let wpath: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                    unsafe {
                        let _ = ShellExecuteW(
                            None,
                            w!("open"),
                            PCWSTR(wpath.as_ptr()),
                            PCWSTR::null(),
                            PCWSTR::null(),
                            SW_SHOWNORMAL,
                        );
                    }
                }
                NotchAction::None
            }
            NotchHit::QuickWifi => NotchAction::SendCc(CcAction::ToggleWifi),
            NotchHit::QuickBt => NotchAction::SendCc(CcAction::ToggleBt),
            NotchHit::QuickNight => NotchAction::SendCc(CcAction::ToggleNightLight),
            NotchHit::QuickSaver => NotchAction::SendCc(CcAction::ToggleEnergySaver),
            NotchHit::CalcInput => {
                self.set_calc_focused(true);
                self.expanded_target = true;
                if !self.hwnd.0.is_null() {
                    unsafe {
                        let _ = SetForegroundWindow(self.hwnd);
                    }
                }
                NotchAction::None
            }
            NotchHit::CalcCopyResult => {
                if let Some(val) = eval_quick_calc(&self.calc_input) {
                    write_clipboard_text_pub(&val);
                    self.calc_copied_at = Some(Instant::now());
                    return NotchAction::CopyClipboardText(val);
                } else if self.reminders.add_natural(&self.calc_input).is_some() {
                    self.calc_input.clear();
                    self.calc_copied_at = Some(Instant::now());
                }
                NotchAction::None
            }
            NotchHit::PickedSwatch(i) => {
                if let Some(&(r, g, b)) = self.picked_swatches.get(i) {
                    let hex = format!("#{:02X}{:02X}{:02X}", r, g, b);
                    write_clipboard_text_pub(&hex);
                    self.trigger_hud(NotchHudAlert {
                        kind: NotchHudKind::ColorPicked,
                        label: tr("Copied Color").into_owned(),
                        value_text: hex.clone(),
                        progress: None,
                        accent_rgb: (r, g, b),
                        expires_at: Instant::now() + Duration::from_millis(1600),
                    });
                    return NotchAction::CopyClipboardText(hex);
                }
                NotchAction::None
            }
            NotchHit::CalPrevMonth => {
                self.cal_month_offset -= 1;
                NotchAction::None
            }
            NotchHit::CalNextMonth => {
                self.cal_month_offset += 1;
                NotchAction::None
            }
            NotchHit::CalToday => {
                self.cal_month_offset = 0;
                NotchAction::None
            }
            NotchHit::SnipQrCopyOcr => {
                if let Some(ref srv) = self.snip_qr {
                    if let Some(ref txt) = srv.ocr_text {
                        write_clipboard_text_pub(txt);
                        self.ocr_copied_at = Some(Instant::now());
                        return NotchAction::CopyClipboardText(txt.clone());
                    }
                }
                NotchAction::None
            }
            NotchHit::MediaLyricsToggle => {
                self.lyrics_view = !self.lyrics_view;
                if self.lyrics_view {
                    self.media_mixer_view = false;
                    self.lyrics_engine.request_for_track_with_duration(
                        &self.snap.media.artist,
                        &self.snap.media.title,
                        self.snap.timeline.duration_secs,
                        true,
                    );
                }
                NotchAction::None
            }
            NotchHit::MediaMixerToggle => {
                self.media_mixer_view = !self.media_mixer_view;
                if self.media_mixer_view {
                    self.lyrics_view = false;
                }
                NotchAction::None
            }
            NotchHit::LiveBubble => {
                self.active_tab = self.live_bubble_target_tab;
                self.expanded_target = true;
                self.expanded_at = Instant::now();
                self.hover_leave_at = None;
                NotchAction::None
            }
            NotchHit::ReminderQuick15m => {
                let _ = self.reminders.add_quick_minutes(15, &tr("Break"));
                NotchAction::None
            }
            NotchHit::CalSetView(sv) => {
                self.cal_subview = sv;
                if sv == CalSubView::Agents {
                    self.agent_integ = snapshot_agent_integrations();
                }
                NotchAction::None
            }
            NotchHit::NoticeDismiss(id) => {
                self.notice_mirror.dismiss(id);
                NotchAction::None
            }
            NotchHit::NoticeClearAll => {
                self.notice_mirror.clear_all();
                NotchAction::None
            }
            NotchHit::NoticeRequestAccess => {
                request_notification_access_async();
                NotchAction::None
            }
            NotchHit::AgentFocusWindow(idx) => {
                if let Some(ev) = self.agent_events.get(idx) {
                    let hint = if ev.window_hint.trim().is_empty() {
                        ev.agent.as_str()
                    } else {
                        ev.window_hint.as_str()
                    };
                    let _ = focus_agent_ide_window(hint);
                }
                NotchAction::None
            }
            NotchHit::AgentToggleIntegration(idx) => {
                let kind = AgentIntegrationKind::from_index(idx);
                if toggle_agent_integration(kind).is_ok() {
                    self.agent_integ = snapshot_agent_integrations();
                    self.dirty = true;
                }
                NotchAction::None
            }
            NotchHit::AgentToggleGate => {
                self.agent_gate_mode = self.agent_gate_mode.next();
                if let Some(ref srv) = self.agent_server {
                    srv.set_gate_mode(self.agent_gate_mode);
                }
                NotchAction::ToggleAgentGate
            }
            NotchHit::AgentGateAllow => {
                self.resolve_pending_agent_gate(AgentGateDecision::Allow);
                self.hover_enter_at = None;
                self.rearm_hover_after_leave = true;
                NotchAction::None
            }
            NotchHit::AgentGateDeny => {
                self.resolve_pending_agent_gate(AgentGateDecision::Deny);
                self.hover_enter_at = None;
                self.rearm_hover_after_leave = true;
                NotchAction::None
            }
            NotchHit::AgentGateFocus => {
                let hint = self
                    .pending_agent_gate
                    .as_ref()
                    .map(|g| {
                        if g.window_hint.trim().is_empty() {
                            g.agent.clone()
                        } else {
                            g.window_hint.clone()
                        }
                    })
                    .unwrap_or_else(|| self.last_hud_agent_hint.clone());
                let _ = focus_agent_ide_window(&hint);
                self.hover_enter_at = None;
                self.rearm_hover_after_leave = true;
                NotchAction::None
            }
            NotchHit::AgentCopyHookCmd => {
                write_clipboard_text_pub(sample_agent_hook_curl());
                self.agent_hook_copied_at = Some(Instant::now());
                NotchAction::None
            }
            NotchHit::AgentSendTestEvent => {
                self.trigger_test_agent_event();
                NotchAction::None
            }
            NotchHit::AgentClearAll => {
                self.agent_events.clear();
                self.agent_session = None;
                NotchAction::None
            }
            NotchHit::HudActionPrimary => {
                if let Some(alert) = self.hud_alert.take() {
                    self.hover_enter_at = None;
                    match alert.kind {
                        NotchHudKind::Reminder => {
                            self.reminders.snooze_ringing(5);
                            self.rearm_hover_after_leave = true;
                        }
                        NotchHudKind::Notification => {
                            self.active_tab = NotchTab::Calendar;
                            self.cal_subview = CalSubView::Notices;
                            self.expanded_target = true;
                            self.expanded_at = Instant::now();
                        }
                        NotchHudKind::AgentEvent => {
                            let _ = focus_agent_ide_window(&self.last_hud_agent_hint);
                            self.rearm_hover_after_leave = true;
                        }
                        NotchHudKind::NightLightGuard => {
                            self.rearm_hover_after_leave = true;
                            return NotchAction::SendCc(CcAction::ToggleNightLight);
                        }
                        NotchHudKind::RenderComplete => {
                            self.rearm_hover_after_leave = true;
                            if let Some(ref done) = self.last_completed_render {
                                open_path_in_shell(&done.path);
                            }
                        }
                        _ => {
                            self.rearm_hover_after_leave = true;
                        }
                    }
                }
                NotchAction::None
            }
            NotchHit::HudActionSecondary => {
                if let Some(alert) = self.hud_alert.take() {
                    self.hover_enter_at = None;
                    self.rearm_hover_after_leave = true;
                    match alert.kind {
                        NotchHudKind::Reminder => {
                            self.reminders.dismiss_ringing();
                        }
                        NotchHudKind::Notification => {
                            self.notice_mirror.dismiss(self.last_hud_notice_id);
                        }
                        _ => {}
                    }
                }
                NotchAction::None
            }
            _ => NotchAction::None,
        }
    }

    pub fn handle_keydown(&mut self, vk: u16) {
        if self.shelf_search_focused {
            match vk {
                0x08 => {
                    self.shelf_search.pop();
                    self.dirty = true;
                }
                0x0D => {
                    self.set_shelf_search_focused(false);
                    self.dirty = true;
                }
                0x1B => {
                    if !self.shelf_search.is_empty() {
                        self.shelf_search.clear();
                    } else {
                        self.set_shelf_search_focused(false);
                    }
                    self.dirty = true;
                }
                _ => {}
            }
            return;
        }
        if !self.calc_focused {
            return;
        }
        match vk {
            0x08 => {
                self.calc_input.pop();
                self.dirty = true;
            }
            0x0D => {
                if let Some(val) = eval_quick_calc(&self.calc_input) {
                    write_clipboard_text_pub(&val);
                    self.calc_copied_at = Some(Instant::now());
                    self.dirty = true;
                } else if self.reminders.add_natural(&self.calc_input).is_some() {
                    self.calc_input.clear();
                    self.calc_copied_at = Some(Instant::now());
                    self.dirty = true;
                }
            }
            0x1B => {
                self.set_calc_focused(false);
                self.dirty = true;
            }
            _ => {}
        }
    }

    pub fn handle_char(&mut self, ch_u32: u32) {
        if self.shelf_search_focused {
            if let Some(ch) = char::from_u32(ch_u32) {
                if !ch.is_control() && self.shelf_search.chars().count() < 36 {
                    self.shelf_search.push(ch);
                    self.dirty = true;
                }
            }
            return;
        }
        if !self.calc_focused {
            return;
        }
        if let Some(ch) = char::from_u32(ch_u32) {
            if !ch.is_control() && self.calc_input.chars().count() < 48 {
                self.calc_input.push(ch);
                self.dirty = true;
            }
        }
    }

    pub fn handle_mbutton_up(&mut self) -> NotchAction {
        self.btn_bounce = 1.0;
        NotchAction::SendCc(CcAction::MediaPlayPause)
    }

    pub fn handle_xbutton_up(&mut self, wparam_hi: u16) -> NotchAction {
        self.btn_bounce = 1.0;
        if wparam_hi == 1 {
            NotchAction::SendCc(CcAction::MediaPrev)
        } else {
            NotchAction::SendCc(CcAction::MediaNext)
        }
    }

    pub fn handle_rbutton_up(&mut self) -> NotchAction {
        self.expanded_target = false;
        self.pinned_open = false;
        self.set_calc_focused(false);
        self.set_shelf_search_focused(false);
        self.dirty = true;
        NotchAction::OpenStudioNotch
    }

    pub fn handle_mouse_wheel(&mut self, delta: i16) -> NotchAction {
        let shift = unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
        let ctrl = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
        if shift {
            self.btn_bounce = 1.0;
            return if delta > 0 {
                NotchAction::SendCc(CcAction::MediaNext)
            } else {
                NotchAction::SendCc(CcAction::MediaPrev)
            };
        }
        if ctrl && self.is_expanded() {
            self.active_tab = self.active_tab.step(if delta > 0 { -1 } else { 1 });
            if self.active_tab != NotchTab::Tools {
                self.set_calc_focused(false);
            }
            self.dirty = true;
            return NotchAction::None;
        }
        if self.is_expanded()
            && self.active_tab == NotchTab::Tools
            && self.tools_subview == ToolsSubView::Controls
            && matches!(
                self.hovered_hit,
                NotchHit::PomoToggle
                    | NotchHit::PomoReset
                    | NotchHit::PomoPreset
                    | NotchHit::PomoStepMins(_)
            )
        {
            self.btn_bounce = 1.0;
            self.dirty = true;
            return NotchAction::PomodoroStepMins(if delta > 0 { 1 } else { -1 });
        }
        let step: i16 = if delta > 0 { 4 } else { -4 };
        let next = (self.snap.cc.vol_pct as i16 + step).clamp(0, 100) as u8;
        self.snap.cc.vol_pct = next;
        self.snap.cc.vol_muted = false;
        self.dirty = true;
        NotchAction::SendCc(CcAction::SetVolume(next))
    }

    fn find_hit_rect(&self, target: NotchHit) -> Option<D2D_RECT_F> {
        self.hit_rects.iter().find(|h| h.zone == target).map(|h| h.rect)
    }
}

impl Drop for DynamicNotchEngine {
    fn drop(&mut self) {
        self.cleanup();
    }
}

// =================================================================================================
// Crisp Custom Direct2D Vector Icon Renderer (Zero ASCII Glyphs!)
// =================================================================================================

#[derive(Clone, Copy)]
enum VecIcon {
    PrevTrack,
    Play,
    Pause,
    NextTrack,
    Speaker(u8, bool),
    Sun,
    Wifi,
    Bluetooth,
    Moon,
    Bolt,
    Pin(bool),
    TrayDrop,
    QrCode,
    Eyedropper,
    CameraSnip,
    Weather,
    Clock,
    MusicNote,
    Sliders,
    CalendarIcon,
    Coffee,
    Download,
    ConvertArrows,
    Mic(bool),
    Search,
}

fn draw_vec_icon(
    rt: &ID2D1DCRenderTarget,
    icon: VecIcon,
    cx: f32,
    cy: f32,
    r: f32,
    br: &ID2D1SolidColorBrush,
    s: f32,
) {
    let sw = (1.45 * s).max(1.1);
    unsafe {
        match icon {
            VecIcon::Play => {
                // Crisp filled equilateral play triangle (drawn with thick tapered strokes / lines)
                let x0 = cx - r * 0.45;
                let x1 = cx + r * 0.65;
                let steps = 7;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let x = lerp(x0, x1, t);
                    let half_h = r * 0.72 * (1.0 - t);
                    rt.DrawLine(pt2(x, cy - half_h), pt2(x, cy + half_h), br, (1.7 * s).max(1.2), None);
                }
            }
            VecIcon::Pause => {
                let bw = (r * 0.34).max(2.0 * s);
                let bh = r * 1.38;
                let gap = r * 0.28;
                for dx in [-gap - bw * 0.5, gap + bw * 0.5] {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: cx + dx - bw * 0.5,
                                top: cy - bh * 0.5,
                                right: cx + dx + bw * 0.5,
                                bottom: cy + bh * 0.5,
                            },
                            radiusX: bw * 0.45,
                            radiusY: bw * 0.45,
                        },
                        br,
                    );
                }
            }
            VecIcon::PrevTrack => {
                let bar_x = cx - r * 0.62;
                rt.DrawLine(pt2(bar_x, cy - r * 0.62), pt2(bar_x, cy + r * 0.62), br, (1.8 * s).max(1.3), None);
                let x0 = cx + r * 0.62;
                let x1 = cx - r * 0.32;
                for i in 0..=6 {
                    let t = i as f32 / 6.0;
                    let x = lerp(x0, x1, t);
                    let hh = r * 0.60 * (1.0 - t);
                    rt.DrawLine(pt2(x, cy - hh), pt2(x, cy + hh), br, (1.5 * s).max(1.1), None);
                }
            }
            VecIcon::NextTrack => {
                let bar_x = cx + r * 0.62;
                rt.DrawLine(pt2(bar_x, cy - r * 0.62), pt2(bar_x, cy + r * 0.62), br, (1.8 * s).max(1.3), None);
                let x0 = cx - r * 0.62;
                let x1 = cx + r * 0.32;
                for i in 0..=6 {
                    let t = i as f32 / 6.0;
                    let x = lerp(x0, x1, t);
                    let hh = r * 0.60 * (1.0 - t);
                    rt.DrawLine(pt2(x, cy - hh), pt2(x, cy + hh), br, (1.5 * s).max(1.1), None);
                }
            }
            VecIcon::Speaker(lvl, muted) => {
                // Speaker body + flared cone
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cx - r * 0.85,
                            top: cy - r * 0.34,
                            right: cx - r * 0.36,
                            bottom: cy + r * 0.34,
                        },
                        radiusX: 1.0 * s,
                        radiusY: 1.0 * s,
                    },
                    br,
                );
                for i in 0..=4 {
                    let t = i as f32 / 4.0;
                    let x = lerp(cx - r * 0.36, cx + r * 0.08, t);
                    let hh = lerp(r * 0.34, r * 0.72, t);
                    rt.DrawLine(pt2(x, cy - hh), pt2(x, cy + hh), br, (1.4 * s).max(1.1), None);
                }
                if muted {
                    rt.DrawLine(pt2(cx + r * 0.25, cy - r * 0.42), pt2(cx + r * 0.85, cy + r * 0.42), br, sw, None);
                    rt.DrawLine(pt2(cx + r * 0.85, cy - r * 0.42), pt2(cx + r * 0.25, cy + r * 0.42), br, sw, None);
                } else {
                    if lvl >= 1 {
                        rt.DrawLine(pt2(cx + r * 0.38, cy - r * 0.30), pt2(cx + r * 0.48, cy), br, sw * 0.85, None);
                        rt.DrawLine(pt2(cx + r * 0.48, cy), pt2(cx + r * 0.38, cy + r * 0.30), br, sw * 0.85, None);
                    }
                    if lvl >= 2 {
                        rt.DrawLine(pt2(cx + r * 0.68, cy - r * 0.56), pt2(cx + r * 0.84, cy), br, sw * 0.85, None);
                        rt.DrawLine(pt2(cx + r * 0.84, cy), pt2(cx + r * 0.68, cy + r * 0.56), br, sw * 0.85, None);
                    }
                }
            }
            VecIcon::Sun => {
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx, cy), radiusX: r * 0.40, radiusY: r * 0.40 }, br);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    rt.DrawLine(
                        pt2(cx + a.cos() * r * 0.60, cy + a.sin() * r * 0.60),
                        pt2(cx + a.cos() * r * 0.92, cy + a.sin() * r * 0.92),
                        br,
                        sw * 0.85,
                        None,
                    );
                }
            }
            VecIcon::Wifi => {
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx, cy + r * 0.58), radiusX: 1.5 * s, radiusY: 1.5 * s }, br);
                for (rad, y_off) in [(r * 0.45, r * 0.24), (r * 0.82, -r * 0.08)] {
                    rt.DrawLine(pt2(cx - rad, cy + y_off + rad * 0.25), pt2(cx, cy + y_off - rad * 0.25), br, sw * 0.9, None);
                    rt.DrawLine(pt2(cx, cy + y_off - rad * 0.25), pt2(cx + rad, cy + y_off + rad * 0.25), br, sw * 0.9, None);
                }
            }
            VecIcon::Bluetooth => {
                rt.DrawLine(pt2(cx, cy - r * 0.80), pt2(cx, cy + r * 0.80), br, sw, None);
                rt.DrawLine(pt2(cx, cy - r * 0.80), pt2(cx + r * 0.52, cy - r * 0.35), br, sw, None);
                rt.DrawLine(pt2(cx + r * 0.52, cy - r * 0.35), pt2(cx - r * 0.48, cy + r * 0.38), br, sw, None);
                rt.DrawLine(pt2(cx - r * 0.48, cy - r * 0.38), pt2(cx + r * 0.52, cy + r * 0.35), br, sw, None);
                rt.DrawLine(pt2(cx + r * 0.52, cy + r * 0.35), pt2(cx, cy + r * 0.80), br, sw, None);
            }
            VecIcon::Moon => {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: pt2(cx, cy), radiusX: r * 0.65, radiusY: r * 0.65 }, br, sw, None);
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx - r * 0.16, cy), radiusX: r * 0.36, radiusY: r * 0.50 }, br);
            }
            VecIcon::Bolt => {
                rt.DrawLine(pt2(cx + r * 0.16, cy - r * 0.82), pt2(cx - r * 0.42, cy + r * 0.06), br, sw * 1.1, None);
                rt.DrawLine(pt2(cx - r * 0.42, cy + r * 0.06), pt2(cx + r * 0.32, cy + r * 0.06), br, sw * 1.1, None);
                rt.DrawLine(pt2(cx + r * 0.32, cy + r * 0.06), pt2(cx - r * 0.16, cy + r * 0.82), br, sw * 1.1, None);
            }
            VecIcon::Pin(pinned) => {
                if pinned {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx, cy - r * 0.25), radiusX: r * 0.42, radiusY: r * 0.42 }, br);
                } else {
                    rt.DrawEllipse(&D2D1_ELLIPSE { point: pt2(cx, cy - r * 0.25), radiusX: r * 0.42, radiusY: r * 0.42 }, br, sw, None);
                }
                rt.DrawLine(pt2(cx, cy + r * 0.18), pt2(cx, cy + r * 0.85), br, sw, None);
            }
            VecIcon::TrayDrop => {
                rt.DrawLine(pt2(cx, cy - r * 0.72), pt2(cx, cy + r * 0.25), br, sw, None);
                rt.DrawLine(pt2(cx - r * 0.36, cy - r * 0.06), pt2(cx, cy + r * 0.30), br, sw, None);
                rt.DrawLine(pt2(cx + r * 0.36, cy - r * 0.06), pt2(cx, cy + r * 0.30), br, sw, None);
                rt.DrawLine(pt2(cx - r * 0.72, cy + r * 0.30), pt2(cx - r * 0.72, cy + r * 0.68), br, sw, None);
                rt.DrawLine(pt2(cx - r * 0.72, cy + r * 0.68), pt2(cx + r * 0.72, cy + r * 0.68), br, sw, None);
                rt.DrawLine(pt2(cx + r * 0.72, cy + r * 0.68), pt2(cx + r * 0.72, cy + r * 0.30), br, sw, None);
            }
            VecIcon::QrCode => {
                let b = r * 0.56;
                for (dx, dy) in [(-b, -b), (r * 0.08, -b), (-b, r * 0.08)] {
                    rt.DrawRectangle(&D2D_RECT_F { left: cx + dx, top: cy + dy, right: cx + dx + b, bottom: cy + dy + b }, br, sw * 0.85, None);
                }
                rt.FillRectangle(&D2D_RECT_F { left: cx + r * 0.14, top: cy + r * 0.14, right: cx + r * 0.58, bottom: cy + r * 0.58 }, br);
            }
            VecIcon::Eyedropper => {
                rt.DrawLine(pt2(cx - r * 0.62, cy + r * 0.62), pt2(cx + r * 0.42, cy - r * 0.42), br, sw * 1.15, None);
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx + r * 0.48, cy - r * 0.48), radiusX: r * 0.30, radiusY: r * 0.30 }, br);
                rt.DrawLine(pt2(cx - r * 0.06, cy - r * 0.32), pt2(cx + r * 0.32, cy + r * 0.06), br, sw, None);
            }
            VecIcon::CameraSnip => {
                let d = r * 0.68;
                let leg = r * 0.36;
                rt.DrawLine(pt2(cx - d, cy - d), pt2(cx - d + leg, cy - d), br, sw, None);
                rt.DrawLine(pt2(cx - d, cy - d), pt2(cx - d, cy - d + leg), br, sw, None);
                rt.DrawLine(pt2(cx + d, cy - d), pt2(cx + d - leg, cy - d), br, sw, None);
                rt.DrawLine(pt2(cx + d, cy - d), pt2(cx + d, cy - d + leg), br, sw, None);
                rt.DrawLine(pt2(cx - d, cy + d), pt2(cx - d + leg, cy + d), br, sw, None);
                rt.DrawLine(pt2(cx - d, cy + d), pt2(cx - d, cy + d - leg), br, sw, None);
                rt.DrawLine(pt2(cx + d, cy + d), pt2(cx + d - leg, cy + d), br, sw, None);
                rt.DrawLine(pt2(cx + d, cy + d), pt2(cx + d, cy + d - leg), br, sw, None);
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx, cy), radiusX: r * 0.22, radiusY: r * 0.22 }, br);
            }
            VecIcon::Weather => {
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx - r * 0.28, cy - r * 0.24), radiusX: r * 0.38, radiusY: r * 0.38 }, br);
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cx - r * 0.66,
                            top: cy - r * 0.04,
                            right: cx + r * 0.74,
                            bottom: cy + r * 0.56,
                        },
                        radiusX: r * 0.30,
                        radiusY: r * 0.30,
                    },
                    br,
                );
            }
            VecIcon::Clock => {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: pt2(cx, cy), radiusX: r * 0.74, radiusY: r * 0.74 }, br, sw, None);
                rt.DrawLine(pt2(cx, cy), pt2(cx, cy - r * 0.42), br, sw * 0.9, None);
                rt.DrawLine(pt2(cx, cy), pt2(cx + r * 0.34, cy + r * 0.16), br, sw * 0.9, None);
            }
            VecIcon::MusicNote => {
                rt.DrawLine(pt2(cx - r * 0.18, cy + r * 0.46), pt2(cx - r * 0.18, cy - r * 0.62), br, sw, None);
                rt.DrawLine(pt2(cx + r * 0.56, cy + r * 0.28), pt2(cx + r * 0.56, cy - r * 0.76), br, sw, None);
                rt.DrawLine(pt2(cx - r * 0.18, cy - r * 0.62), pt2(cx + r * 0.56, cy - r * 0.76), br, sw * 1.2, None);
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx - r * 0.42, cy + r * 0.50), radiusX: r * 0.28, radiusY: r * 0.22 }, br);
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx + r * 0.32, cy + r * 0.34), radiusX: r * 0.28, radiusY: r * 0.22 }, br);
            }
            VecIcon::Sliders => {
                for (dy, kx) in [(-r * 0.44, -r * 0.22), (0.0, r * 0.26), (r * 0.44, -r * 0.08)] {
                    rt.DrawLine(pt2(cx - r * 0.72, cy + dy), pt2(cx + r * 0.72, cy + dy), br, sw * 0.85, None);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(cx + kx, cy + dy), radiusX: r * 0.20, radiusY: r * 0.20 }, br);
                }
            }
            VecIcon::CalendarIcon => {
                rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: cx - r * 0.72, top: cy - r * 0.56, right: cx + r * 0.72, bottom: cy + r * 0.72 },
                        radiusX: r * 0.22,
                        radiusY: r * 0.22,
                    },
                    br,
                    sw * 0.9,
                    None,
                );
                rt.DrawLine(pt2(cx - r * 0.70, cy - r * 0.16), pt2(cx + r * 0.70, cy - r * 0.16), br, sw * 0.85, None);
                rt.DrawLine(pt2(cx - r * 0.34, cy - r * 0.78), pt2(cx - r * 0.34, cy - r * 0.40), br, sw * 0.9, None);
                rt.DrawLine(pt2(cx + r * 0.34, cy - r * 0.78), pt2(cx + r * 0.34, cy - r * 0.40), br, sw * 0.9, None);
            }
            VecIcon::Coffee => {
                rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: cx - r * 0.64, top: cy - r * 0.34, right: cx + r * 0.36, bottom: cy + r * 0.56 },
                        radiusX: r * 0.24,
                        radiusY: r * 0.24,
                    },
                    br,
                    sw * 0.95,
                    None,
                );
                rt.DrawEllipse(&D2D1_ELLIPSE { point: pt2(cx + r * 0.50, cy + r * 0.06), radiusX: r * 0.20, radiusY: r * 0.24 }, br, sw * 0.85, None);
                rt.DrawLine(pt2(cx - r * 0.72, cy + r * 0.72), pt2(cx + r * 0.48, cy + r * 0.72), br, sw * 0.85, None);
            }
            VecIcon::Download => {
                rt.DrawLine(pt2(cx, cy - r * 0.70), pt2(cx, cy + r * 0.30), br, sw, None);
                rt.DrawLine(pt2(cx - r * 0.36, cy - r * 0.02), pt2(cx, cy + r * 0.34), br, sw, None);
                rt.DrawLine(pt2(cx + r * 0.36, cy - r * 0.02), pt2(cx, cy + r * 0.34), br, sw, None);
                rt.DrawLine(pt2(cx - r * 0.64, cy + r * 0.66), pt2(cx + r * 0.64, cy + r * 0.66), br, sw, None);
            }
            VecIcon::ConvertArrows => {
                // Crisp bi-directional horizontal swap/convert arrows (→ on top, ← on bottom)
                let y1 = cy - r * 0.34;
                let y2 = cy + r * 0.34;
                rt.DrawLine(pt2(cx - r * 0.66, y1), pt2(cx + r * 0.62, y1), br, sw, None);
                rt.DrawLine(pt2(cx + r * 0.28, y1 - r * 0.30), pt2(cx + r * 0.66, y1), br, sw, None);
                rt.DrawLine(pt2(cx + r * 0.28, y1 + r * 0.30), pt2(cx + r * 0.66, y1), br, sw, None);
                rt.DrawLine(pt2(cx + r * 0.66, y2), pt2(cx - r * 0.62, y2), br, sw, None);
                rt.DrawLine(pt2(cx - r * 0.28, y2 - r * 0.30), pt2(cx - r * 0.66, y2), br, sw, None);
                rt.DrawLine(pt2(cx - r * 0.28, y2 + r * 0.30), pt2(cx - r * 0.66, y2), br, sw, None);
            }
            VecIcon::Mic(muted) => {
                // Crisp condenser capsule + cradle + stem (+ slash when muted)
                let cap = D2D_RECT_F {
                    left: cx - r * 0.30,
                    top: cy - r * 0.78,
                    right: cx + r * 0.30,
                    bottom: cy + r * 0.14,
                };
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: cap, radiusX: r * 0.30, radiusY: r * 0.30 },
                    br,
                );
                rt.DrawLine(pt2(cx - r * 0.54, cy - r * 0.08), pt2(cx - r * 0.54, cy + r * 0.24), br, sw * 0.9, None);
                rt.DrawLine(pt2(cx + r * 0.54, cy - r * 0.08), pt2(cx + r * 0.54, cy + r * 0.24), br, sw * 0.9, None);
                rt.DrawLine(pt2(cx - r * 0.54, cy + r * 0.24), pt2(cx, cy + r * 0.48), br, sw * 0.9, None);
                rt.DrawLine(pt2(cx + r * 0.54, cy + r * 0.24), pt2(cx, cy + r * 0.48), br, sw * 0.9, None);
                rt.DrawLine(pt2(cx, cy + r * 0.48), pt2(cx, cy + r * 0.80), br, sw * 0.9, None);
                rt.DrawLine(pt2(cx - r * 0.36, cy + r * 0.80), pt2(cx + r * 0.36, cy + r * 0.80), br, sw * 0.9, None);
                if muted {
                    rt.DrawLine(pt2(cx - r * 0.72, cy - r * 0.72), pt2(cx + r * 0.72, cy + r * 0.72), br, sw * 1.15, None);
                }
            }
            VecIcon::Search => {
                rt.DrawEllipse(
                    &D2D1_ELLIPSE { point: pt2(cx - r * 0.16, cy - r * 0.16), radiusX: r * 0.52, radiusY: r * 0.52 },
                    br,
                    sw * 0.95,
                    None,
                );
                rt.DrawLine(pt2(cx + r * 0.24, cy + r * 0.24), pt2(cx + r * 0.76, cy + r * 0.76), br, sw * 1.05, None);
            }
        }
    }
}

fn draw_compact_eq_bars(
    rt: &ID2D1DCRenderTarget,
    x0: f32,
    cy: f32,
    max_bh: f32,
    s: f32,
    bands: &[f32; 12],
    br: &ID2D1SolidColorBrush,
) {
    let bar_w = 3.2 * s;
    let gap = 3.0 * s;
    for i in 0..6 {
        let level = ((bands[i * 2] + bands[i * 2 + 1]) * 0.5).clamp(0.08, 1.0);
        let bh = (max_bh * (0.22 + 0.78 * level)).max(3.0 * s);
        let bx = x0 + i as f32 * (bar_w + gap);
        unsafe {
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bx,
                        top: cy - bh * 0.5,
                        right: bx + bar_w,
                        bottom: cy + bh * 0.5,
                    },
                    radiusX: bar_w * 0.5,
                    radiusY: bar_w * 0.5,
                },
                br,
            );
        }
    }
}

fn marquee_slice(text: &str, max_chars: usize, phase: f32, playing: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars || !playing {
        return text.to_string();
    }
    let sep = [' ', ' ', '·', ' ', ' '];
    let mut ring = chars;
    ring.extend_from_slice(&sep);
    let offset = ((phase * 0.16) as usize) % ring.len();
    let mut out = String::with_capacity(max_chars + 4);
    for i in 0..max_chars {
        out.push(ring[(offset + i) % ring.len()]);
    }
    out
}

// =================================================================================================
// Shared Direct2D Theme Shell Renderer (Live Desktop + Studio Preview Cards)
// =================================================================================================

fn resolve_notch_accent(
    cfg: &AppConfig,
    pal: &ThemePalette,
    cover_rgb: (u8, u8, u8),
    media_playing: bool,
) -> (u8, u8, u8) {
    if let Some(hex) = cfg.notch_custom_accent_rgb {
        return (((hex >> 16) & 0xFF) as u8, ((hex >> 8) & 0xFF) as u8, (hex & 0xFF) as u8);
    }
    if cfg.notch_match_wallpaper {
        return pal.accent;
    }
    if cfg.notch_theme.is_plus_only() {
        return plus_notch_accent(cfg.notch_theme, cover_rgb, media_playing);
    }
    match cfg.notch_theme {
        NotchTheme::ObsidianStudio => if media_playing { cover_rgb } else { (246, 186, 98) },
        NotchTheme::LiquidGlass => if media_playing { cover_rgb } else { (114, 224, 255) },
        NotchTheme::DotMatrix => (255, 58, 48),
        NotchTheme::HorologyTitanium => (166, 118, 44),
        NotchTheme::ChronoLcd => (244, 78, 24),
        NotchTheme::KineticAurora => (238, 196, 118),
        NotchTheme::ChromaLiquidMetal => if media_playing { cover_rgb } else { (132, 228, 255) },
        NotchTheme::SakuraRoseFrost => (168, 56, 98),
        _ => (246, 186, 98),
    }
}

/// Returns `(txt, sub, card, card_hover, rim)` colors tailored to each Notch material (8 Free + 8 Plus).
fn notch_ink_palette(
    theme: NotchTheme,
    alpha: f32,
) -> (D2D1_COLOR_F, D2D1_COLOR_F, D2D1_COLOR_F, D2D1_COLOR_F, D2D1_COLOR_F) {
    if theme.is_plus_only() {
        return plus_notch_ink_palette(theme, alpha);
    }
    match theme {
        NotchTheme::SakuraRoseFrost => (
            rgba(46, 22, 36, alpha),
            rgba(110, 72, 92, alpha * 0.90),
            rgba(255, 255, 255, alpha * 0.44),
            rgba(255, 255, 255, alpha * 0.72),
            rgba(154, 96, 122, alpha * 0.24),
        ),
        NotchTheme::HorologyTitanium => (
            rgba(22, 21, 19, alpha),
            rgba(74, 70, 62, alpha * 0.92),
            rgba(255, 252, 246, alpha * 0.36),
            rgba(255, 252, 246, alpha * 0.62),
            rgba(46, 42, 36, alpha * 0.22),
        ),
        NotchTheme::ChronoLcd => (
            rgba(18, 22, 28, alpha),
            rgba(84, 92, 106, alpha * 0.92),
            rgba(255, 255, 255, alpha * 0.56),
            rgba(255, 255, 255, alpha * 0.84),
            rgba(36, 44, 56, alpha * 0.18),
        ),
        NotchTheme::KineticAurora => (
            rgba(252, 244, 230, alpha),
            rgba(206, 182, 148, alpha * 0.90),
            rgba(255, 242, 222, alpha * 0.09),
            rgba(255, 242, 222, alpha * 0.17),
            rgba(234, 196, 120, alpha * 0.28),
        ),
        NotchTheme::LiquidGlass => (
            rgba(250, 253, 255, alpha),
            rgba(208, 232, 250, alpha * 0.92),
            rgba(255, 255, 255, alpha * 0.14),
            rgba(255, 255, 255, alpha * 0.24),
            rgba(218, 242, 255, alpha * 0.34),
        ),
        NotchTheme::ChromaLiquidMetal => (
            rgba(248, 250, 255, alpha),
            rgba(196, 210, 244, alpha * 0.90),
            rgba(255, 255, 255, alpha * 0.10),
            rgba(255, 255, 255, alpha * 0.19),
            rgba(178, 222, 255, alpha * 0.28),
        ),
        NotchTheme::DotMatrix => (
            rgba(248, 248, 250, alpha),
            rgba(166, 170, 182, alpha * 0.90),
            rgba(255, 255, 255, alpha * 0.068),
            rgba(255, 255, 255, alpha * 0.14),
            rgba(255, 255, 255, alpha * 0.13),
        ),
        NotchTheme::ObsidianStudio | _ => (
            rgba(250, 248, 244, alpha),
            rgba(174, 168, 160, alpha * 0.88),
            rgba(255, 255, 255, alpha * 0.058),
            rgba(255, 255, 255, alpha * 0.13),
            rgba(246, 206, 138, alpha * 0.16),
        ),
    }
}

fn build_flush_notch_geometry(
    d2d: &ID2D1Factory,
    r: D2D_RECT_F,
    bottom_rad: f32,
    ear_rad: f32,
) -> Option<ID2D1PathGeometry> {
    build_flush_notch_path(d2d, r, bottom_rad, ear_rad, true)
}

fn build_flush_notch_stroke_geometry(
    d2d: &ID2D1Factory,
    r: D2D_RECT_F,
    bottom_rad: f32,
    ear_rad: f32,
) -> Option<ID2D1PathGeometry> {
    build_flush_notch_path(d2d, r, bottom_rad, ear_rad, false)
}

fn build_flush_notch_path(
    d2d: &ID2D1Factory,
    r: D2D_RECT_F,
    bottom_rad: f32,
    ear_rad: f32,
    closed: bool,
) -> Option<ID2D1PathGeometry> {
    let geo = unsafe { d2d.CreatePathGeometry().ok()? };
    let sink = unsafe { geo.Open().ok()? };
    let w = (r.right - r.left).max(4.0);
    let h = (r.bottom - r.top).max(4.0);
    let br = bottom_rad.min(w * 0.44).min(h * 0.72);
    let ear = ear_rad.min(h * 0.45).min(14.0);

    unsafe {
        sink.BeginFigure(pt2(r.left - ear, r.top), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt2(r.left - ear * 0.25, r.top),
            point2: pt2(r.left, r.top + ear * 0.25),
            point3: pt2(r.left, r.top + ear),
        });
        sink.AddLine(pt2(r.left, r.bottom - br));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt2(r.left, r.bottom - br * 0.447715),
            point2: pt2(r.left + br * 0.447715, r.bottom),
            point3: pt2(r.left + br, r.bottom),
        });
        sink.AddLine(pt2(r.right - br, r.bottom));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt2(r.right - br * 0.447715, r.bottom),
            point2: pt2(r.right, r.bottom - br * 0.447715),
            point3: pt2(r.right, r.bottom - br),
        });
        sink.AddLine(pt2(r.right, r.top + ear));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt2(r.right, r.top + ear * 0.25),
            point2: pt2(r.right + ear * 0.25, r.top),
            point3: pt2(r.right + ear, r.top),
        });
        sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
        let _ = sink.Close();
    }
    Some(geo)
}

/// Concentric open-top inner screen geometry for Flush Notch shells (uniform machined bezel even around top ears!).
fn build_flush_inner_geometry(
    d2d: &ID2D1Factory,
    r: D2D_RECT_F,
    bottom_rad: f32,
    ear_rad: f32,
    closed: bool,
) -> Option<ID2D1PathGeometry> {
    build_flush_notch_path(d2d, r, bottom_rad, ear_rad, closed)
}

fn create_multi_stop_horiz_gradient(
    rt: &ID2D1DCRenderTarget,
    x0: f32,
    x1: f32,
    stops: &[(f32, D2D1_COLOR_F)],
) -> Option<ID2D1LinearGradientBrush> {
    let d2d_stops: Vec<D2D1_GRADIENT_STOP> = stops
        .iter()
        .map(|&(pos, col)| D2D1_GRADIENT_STOP { position: pos, color: col })
        .collect();
    unsafe {
        let coll = rt
            .CreateGradientStopCollection(&d2d_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            .ok()?;
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: pt2(x0, 0.0),
            endPoint: pt2(x1, 0.0),
        };
        rt.CreateLinearGradientBrush(&props, Some(&D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: windows_numerics::Matrix3x2::identity() }), &coll).ok()
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_notch_shell(
    d2d: &ID2D1Factory,
    rt: &ID2D1DCRenderTarget,
    r: D2D_RECT_F,
    rad: f32,
    is_flush: bool,
    s: f32,
    theme: NotchTheme,
    accent: (u8, u8, u8),
    pal: &ThemePalette,
    match_wp: bool,
    aurora_phase: f32,
    bass: f32,
    dragging_over: bool,
    is_slim_lip: bool,
    merged_in_top_bar: bool,
) {
    draw_notch_shell_with_backdrop(
        d2d,
        rt,
        r,
        rad,
        is_flush,
        s,
        theme,
        accent,
        None,
        pal,
        match_wp,
        aurora_phase,
        bass,
        dragging_over,
        is_slim_lip,
        merged_in_top_bar,
        None,
        (0.0, 0.0),
        true,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_notch_shell_with_backdrop(
    d2d: &ID2D1Factory,
    rt: &ID2D1DCRenderTarget,
    r: D2D_RECT_F,
    rad: f32,
    is_flush: bool,
    s: f32,
    theme: NotchTheme,
    accent: (u8, u8, u8),
    accent_override: Option<(u8, u8, u8)>,
    pal: &ThemePalette,
    _match_wp: bool,
    aurora_phase: f32,
    bass: f32,
    dragging_over: bool,
    is_slim_lip: bool,
    merged_in_top_bar: bool,
    refract_bmp: Option<&ID2D1Bitmap>,
    refract_canvas: (f32, f32),
    refract_enabled: bool,
    skin_anim: Option<&PlusSkinAnimState>,
) {
    reset_last_shell_used_gpu();
    // Dedicated Apple-grade Hairline Slim Edge Lip (pure matte lip, zero dots!)
    if is_slim_lip {
        let lip_geo = build_flush_notch_geometry(d2d, r, (r.bottom - r.top) * 0.85, 5.0 * s);
        if let Some(grad) = create_vertical_gradient(rt, r.top, r.bottom, rgba(6, 7, 10, 0.96), rgba(14, 16, 22, 0.95)) {
            unsafe {
                if let Some(ref geo) = lip_geo {
                    rt.FillGeometry(geo, &grad, None);
                } else {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &grad);
                }
            }
        }
        if let Some(stroke_geo) = build_flush_notch_stroke_geometry(d2d, r, (r.bottom - r.top) * 0.85, 5.0 * s) {
            if let Ok(br_sheen) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.14), None) } {
                unsafe {
                    rt.DrawGeometry(&stroke_geo, &br_sheen, 0.75 * s, None);
                }
            }
        }
        return;
    }

    let eff_rad = if merged_in_top_bar { rad.min(10.5 * s) } else { rad };
    let ear_r = if merged_in_top_bar { 11.5 * s } else { 9.0 * s };
    let flush_geo = if is_flush { build_flush_notch_geometry(d2d, r, eff_rad, ear_r) } else { None };
    let stroke_r = if merged_in_top_bar {
        D2D_RECT_F {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: (r.bottom - 0.5 * s).max(r.top + 1.0),
        }
    } else {
        r
    };
    let flush_stroke = if is_flush { build_flush_notch_stroke_geometry(d2d, stroke_r, eff_rad, ear_r) } else { None };
    let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: eff_rad, radiusY: eff_rad };

    // Soft elevation shadow ONLY when NOT merged flush inside the Clean Top Bar!
    // Skip the generic rounded-rect shadow for chamfered cut-crystal Glacier floating shell so shadow never pokes past crystal facets.
    if !merged_in_top_bar && !(theme == NotchTheme::GlacierCryoCrystal && !is_flush) {
        let sh_col = if dragging_over {
            rgba(accent.0, accent.1, accent.2, 0.34)
        } else {
            rgba(0, 0, 0, 0.38)
        };
        if let Ok(br_sh) = unsafe { rt.CreateSolidColorBrush(&sh_col, None) } {
            if is_flush {
                let sh_r = D2D_RECT_F {
                    left: r.left - 1.0 * s,
                    top: r.top,
                    right: r.right + 1.0 * s,
                    bottom: r.bottom + 3.5 * s,
                };
                if let Some(sh_geo) = build_flush_notch_geometry(d2d, sh_r, eff_rad + 1.5 * s, ear_r) {
                    unsafe {
                        rt.FillGeometry(&sh_geo, &br_sh, None);
                    }
                }
            } else {
                // Sleek tight rim shadow for Plus floating pills (zero ugly grey double-chin on light wallpapers!)
                let is_plus_cmp = theme.is_plus_only() && (r.bottom - r.top) <= 68.0 * s;
                let sr = if is_plus_cmp {
                    D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: r.left - 0.5 * s,
                            top: r.top + 1.5 * s,
                            right: r.right + 0.5 * s,
                            bottom: r.bottom + 2.2 * s,
                        },
                        radiusX: eff_rad + 0.8 * s,
                        radiusY: eff_rad + 0.8 * s,
                    }
                } else {
                    D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: r.left - 1.5 * s,
                            top: r.top + 3.0 * s,
                            right: r.right + 1.5 * s,
                            bottom: r.bottom + 4.5 * s,
                        },
                        radiusX: eff_rad + 2.0 * s,
                        radiusY: eff_rad + 2.0 * s,
                    }
                };
                unsafe {
                    rt.FillRoundedRectangle(&sr, &br_sh);
                }
            }
        }
    }

    let fill_shell = |br: &windows::Win32::Graphics::Direct2D::ID2D1Brush| unsafe {
        if let Some(ref geo) = flush_geo {
            rt.FillGeometry(geo, br, None);
        } else {
            rt.FillRoundedRectangle(&rr, br);
        }
    };
    let stroke_shell = |br: &windows::Win32::Graphics::Direct2D::ID2D1Brush, w: f32| unsafe {
        if let Some(ref geo) = flush_stroke {
            rt.DrawGeometry(geo, br, w, None);
        } else {
            rt.DrawRoundedRectangle(&rr, br, w, None);
        }
    };

    let h = (r.bottom - r.top).max(1.0);
    let w_px = (r.right - r.left).max(1.0);
    let _bezel_t = if merged_in_top_bar {
        1.6 * s
    } else if h > 80.0 * s {
        4.2 * s
    } else {
        2.8 * s
    };

    // Helper for inner screen fill & stroke — concentric open-top MacBook curve when flush, rounded rect when floating!
    let make_inner = |inset: f32| -> (D2D_RECT_F, f32, Option<ID2D1PathGeometry>, Option<ID2D1PathGeometry>, D2D1_ROUNDED_RECT) {
        let ir = D2D_RECT_F {
            left: r.left + inset,
            top: r.top + if is_flush { 0.0 } else { inset },
            right: r.right - inset,
            bottom: r.bottom - inset,
        };
        let irad = (eff_rad - inset).max(5.0 * s);
        let iear = (ear_r - inset * 0.45).max(3.0 * s);
        let ifill = if is_flush { build_flush_inner_geometry(d2d, ir, irad, iear, true) } else { None };
        let istroke = if is_flush { build_flush_inner_geometry(d2d, ir, irad, iear, false) } else { None };
        let irr = D2D1_ROUNDED_RECT { rect: ir, radiusX: irad, radiusY: irad };
        (ir, irad, ifill, istroke, irr)
    };

    // AutumnDeck Plus 7 Flagship Animated Luxury Skins — ALWAYS render full Flush / Floating theme
    // artwork even when merged inside Clean Top Bar (only outer drop shadow is suppressed above)!
    if theme.is_plus_only() {
        let preview_anim;
        let anim_ref = match skin_anim {
            Some(a) => a,
            None => {
                preview_anim = PlusSkinAnimState::for_preview(aurora_phase);
                &preview_anim
            }
        };
        draw_plus_notch_shell(
            d2d,
            rt,
            r,
            eff_rad,
            ear_r,
            is_flush,
            s,
            theme,
            accent,
            accent_override,
            pal,
            anim_ref,
            refract_bmp,
            refract_canvas,
            refract_enabled,
            flush_geo.as_ref(),
            flush_stroke.as_ref(),
        );
        if dragging_over {
            if let Ok(br_drop) = unsafe { rt.CreateSolidColorBrush(&rgba(accent.0, accent.1, accent.2, 0.90), None) } {
                stroke_shell(&br_drop.into(), 1.8 * s);
            }
        }
        return;
    }

    match theme {
        // 1. OBSIDIAN SILK — Glossy piano-black OLED with liquid champagne-gold rim & warm silk luster
        NotchTheme::ObsidianStudio => {
            if let Some(grad) = create_vertical_gradient(rt, r.top, r.bottom, rgba(6, 7, 10, 0.98), rgba(14, 13, 16, 0.99)) {
                fill_shell(&grad.into());
            }
            if let Some(gold_top) = create_vertical_gradient(
                rt,
                r.top,
                r.top + (h * 0.38).min(34.0 * s),
                rgba(255, 228, 178, 0.13),
                rgba(255, 228, 178, 0.0),
            ) {
                fill_shell(&gold_top.into());
            }
            if let Some(silk) = create_radial_glow(
                rt,
                r.right - w_px * 0.24,
                r.bottom - 1.0 * s,
                (w_px * 0.42).max(58.0 * s),
                rgba(246, 188, 102, 0.22 + bass * 0.10),
                rgba(246, 188, 102, 0.0),
            ) {
                fill_shell(&silk.into());
            }
            if let Some(rim_grad) = create_multi_stop_horiz_gradient(
                rt,
                r.left,
                r.right,
                &[
                    (0.0, rgba(246, 198, 118, 0.46)),
                    (0.28, rgba(255, 240, 210, 0.26)),
                    (0.62, rgba(248, 190, 96, 0.72)),
                    (0.86, rgba(255, 232, 186, 0.44)),
                    (1.0, rgba(238, 174, 82, 0.56)),
                ],
            ) {
                stroke_shell(&rim_grad.into(), 1.35 * s);
            }
        }

        // 2. LIQUID GLASS — Ultra-optical thick crystal collar with live meniscus refraction,
        // double wet Fresnel specular rims, subtle chromatic caustics & smoked floating inner deck!
        NotchTheme::LiquidGlass => {
            // (a) Outer optical glass base: real refracted wallpaper colors at full vibrancy!
            if let (true, Some(bmp)) = (refract_enabled, refract_bmp) {
                let bsz = unsafe { bmp.GetSize() };
                if bsz.width > 1.0 && bsz.height > 1.0 {
                    let (cw, ch) = if refract_canvas.0 > 10.0 && refract_canvas.1 > 10.0 {
                        refract_canvas
                    } else {
                        (r.right - r.left, r.bottom - r.top)
                    };
                    let ox = if refract_canvas.0 > 10.0 { 0.0 } else { r.left };
                    let oy = if refract_canvas.1 > 10.0 { 0.0 } else { r.top };
                    let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                        extendModeX: D2D1_EXTEND_MODE_CLAMP,
                        extendModeY: D2D1_EXTEND_MODE_CLAMP,
                        interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    };
                    let b_props = D2D1_BRUSH_PROPERTIES {
                        opacity: 0.99,
                        transform: windows_numerics::Matrix3x2 {
                            M11: cw / bsz.width,
                            M12: 0.0,
                            M21: 0.0,
                            M22: ch / bsz.height,
                            M31: ox,
                            M32: oy,
                        },
                    };
                    if let Ok(br_bmp) = unsafe { rt.CreateBitmapBrush(bmp, Some(&bb_props), Some(&b_props)) } {
                        fill_shell(&br_bmp.into());
                    }
                }
                // Whisper-thin neutral crystal tint so real coral/amber/cobalt/emerald wallpapers shine straight through
                if let Some(tint_g) = create_vertical_gradient(
                    rt,
                    r.top,
                    r.bottom,
                    rgba(18, 22, 34, 0.14),
                    rgba(10, 12, 22, 0.24),
                ) {
                    fill_shell(&tint_g.into());
                }
            } else {
                // Studio preview / no-wallpaper fallback: rich obsidian-indigo crystal with subtle flowing prism ribbons
                if let Some(grad) = create_vertical_gradient(
                    rt,
                    r.top,
                    r.bottom,
                    rgba(26, 28, 48, 0.90),
                    rgba(12, 14, 28, 0.94),
                ) {
                    fill_shell(&grad.into());
                }
                if let Some(rib_warm) = create_radial_glow(
                    rt,
                    r.left + w_px * 0.24,
                    r.top + h * 0.22,
                    (w_px * 0.42).max(60.0 * s),
                    rgba(255, 118, 92, 0.34),
                    rgba(255, 118, 92, 0.0),
                ) {
                    fill_shell(&rib_warm.into());
                }
                if let Some(rib_gold) = create_radial_glow(
                    rt,
                    r.left + w_px * 0.56,
                    r.bottom - h * 0.08,
                    (w_px * 0.32).max(46.0 * s),
                    rgba(255, 198, 108, 0.26),
                    rgba(255, 198, 108, 0.0),
                ) {
                    fill_shell(&rib_gold.into());
                }
                if let Some(rib_cool) = create_radial_glow(
                    rt,
                    r.right - w_px * 0.18,
                    r.top + h * 0.62,
                    (w_px * 0.38).max(52.0 * s),
                    rgba(88, 152, 255, 0.36),
                    rgba(88, 152, 255, 0.0),
                ) {
                    fill_shell(&rib_cool.into());
                }
            }

            // (b) Wet curved-glass upper meniscus highlight + subtle lower optical bounce reflection
            let top_band_h = (h * 0.24).clamp(5.0 * s, 18.0 * s);
            if let Some(sheen_g) = create_vertical_gradient(
                rt,
                r.top,
                r.top + top_band_h,
                rgba(255, 255, 255, 0.48),
                rgba(255, 255, 255, 0.0),
            ) {
                fill_shell(&sheen_g.into());
            }
            let bot_band_h = (h * 0.20).clamp(4.0 * s, 14.0 * s);
            if let Some(bounce_g) = create_vertical_gradient(
                rt,
                r.bottom - bot_band_h,
                r.bottom,
                rgba(255, 255, 255, 0.0),
                rgba(228, 240, 255, 0.28),
            ) {
                fill_shell(&bounce_g.into());
            }

            // Subtle opposing optical dispersion caustics breathing with bass along the outer glass bevel
            let shimmer = 0.20 + bass * 0.09 + 0.03 * aurora_phase.sin();
            if let Some(caustic_l) = create_radial_glow(
                rt,
                r.left + w_px * 0.08,
                r.bottom - h * 0.20,
                (w_px * 0.26).max(40.0 * s),
                rgba(255, 166, 128, shimmer * 0.72),
                rgba(255, 166, 128, 0.0),
            ) {
                fill_shell(&caustic_l.into());
            }
            if let Some(caustic_r) = create_radial_glow(
                rt,
                r.right - w_px * 0.10,
                r.top + h * 0.28,
                (w_px * 0.26).max(40.0 * s),
                rgba(136, 212, 255, shimmer * 0.85),
                rgba(136, 212, 255, 0.0),
            ) {
                fill_shell(&caustic_r.into());
            }

            // (c) Floating recessed smoked-crystal inner deck capsule — matches the Ultra-Optical
            // Liquid Glass close-up so the vivid refracted collar wraps all around crisp white UI!
            if !merged_in_top_bar && h > 30.0 * s {
                let inset = if h > 80.0 * s { 9.0 * s } else { 4.2 * s };
                let (ir, _irad, ifill, istroke, inner_rr) = make_inner(inset);
                if let Some(inner_bg) = create_vertical_gradient(
                    rt,
                    ir.top,
                    ir.bottom,
                    rgba(10, 12, 22, 0.68),
                    rgba(6, 8, 15, 0.78),
                ) {
                    unsafe {
                        if let Some(ref g) = ifill {
                            rt.FillGeometry(g, &inner_bg, None);
                        } else {
                            rt.FillRoundedRectangle(&inner_rr, &inner_bg);
                        }
                    }
                }
                // Delicate top-lit inner bevel catchlight on the smoked floating capsule
                if let Some(in_rim) = create_vertical_gradient(
                    rt,
                    ir.top,
                    ir.bottom,
                    rgba(255, 255, 255, 0.26),
                    rgba(210, 230, 255, 0.09),
                ) {
                    unsafe {
                        if let Some(ref g) = istroke {
                            rt.DrawGeometry(g, &in_rim, 0.90 * s, None);
                        } else {
                            rt.DrawRoundedRectangle(&inner_rr, &in_rim, 0.90 * s, None);
                        }
                    }
                }
            }

            // (d) Double razor-sharp wet Fresnel outer rim (soft thickness glow + crisp specular edge)
            if let Some(thick_rim) = create_multi_stop_horiz_gradient(
                rt,
                r.left,
                r.right,
                &[
                    (0.0, rgba(255, 255, 255, 0.24)),
                    (0.28, rgba(255, 200, 178, 0.20)),
                    (0.54, rgba(220, 240, 255, 0.26)),
                    (0.80, rgba(164, 214, 255, 0.22)),
                    (1.0, rgba(255, 255, 255, 0.26)),
                ],
            ) {
                stroke_shell(&thick_rim.into(), 2.6 * s);
            }
            if let Some(glass_rim) = create_multi_stop_horiz_gradient(
                rt,
                r.left,
                r.right,
                &[
                    (0.0, rgba(255, 255, 255, 0.95)),
                    (0.18, rgba(255, 224, 210, 0.84)),
                    (0.42, rgba(255, 255, 255, 0.78)),
                    (0.68, rgba(176, 226, 255, 0.88)),
                    (0.86, rgba(232, 222, 255, 0.84)),
                    (1.0, rgba(255, 255, 255, 0.96)),
                ],
            ) {
                stroke_shell(&glass_rim.into(), 1.25 * s);
            }
        }

        // 3. CERAMIC MATRIX — Matte graphite architectural ceramic + bold perforated dot grid + crimson LED orb
        NotchTheme::DotMatrix => {
            if let Some(grad) = create_vertical_gradient(rt, r.top, r.bottom, rgba(54, 57, 64, 0.98), rgba(32, 34, 39, 0.99)) {
                fill_shell(&grad.into());
            }
            // High-contrast 6x6 recessed ceramic perforation tile (dark dimple + subtle lower catchlight)
            let mut tile = [0u8; 6 * 6 * 4];
            for &(px, py, r_c, g_c, b_c, a_c) in &[
                (2usize, 2usize, 6u8, 7u8, 9u8, 172u8),
                (3, 2, 6, 7, 9, 156),
                (2, 3, 6, 7, 9, 156),
                (3, 3, 10, 11, 14, 138),
                (3, 4, 210, 214, 224, 34),
                (4, 3, 210, 214, 224, 28),
            ] {
                let off = (py * 6 + px) * 4;
                tile[off] = ((b_c as u16 * a_c as u16) / 255) as u8;
                tile[off + 1] = ((g_c as u16 * a_c as u16) / 255) as u8;
                tile[off + 2] = ((r_c as u16 * a_c as u16) / 255) as u8;
                tile[off + 3] = a_c;
            }
            let bprops = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            if let Ok(tile_bmp) = unsafe {
                rt.CreateBitmap(D2D_SIZE_U { width: 6, height: 6 }, Some(tile.as_ptr() as *const c_void), 6 * 4, &bprops)
            } {
                let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                    extendModeX: D2D1_EXTEND_MODE_WRAP,
                    extendModeY: D2D1_EXTEND_MODE_WRAP,
                    interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                };
                if let Ok(br_tile) = unsafe { rt.CreateBitmapBrush(&tile_bmp, Some(&bb_props), None) } {
                    fill_shell(&br_tile.into());
                }
            }
            // Signature Nothing-style glowing crimson status dot nestled on left inner flank
            let led_x = r.left + 8.5 * s;
            let led_y = r.top + (h * 0.5).min(18.0 * s);
            if let Some(led_glow) = create_radial_glow(
                rt,
                led_x,
                led_y,
                14.0 * s,
                rgba(255, 52, 46, 0.50),
                rgba(255, 52, 46, 0.0),
            ) {
                fill_shell(&led_glow.into());
            }
            if let Ok(br_led) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 62, 54, 0.98), None) } {
                unsafe {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(led_x, led_y), radiusX: 2.3 * s, radiusY: 2.3 * s }, &br_led);
                }
            }
            let (_, _, _, istroke, inner_rr) = make_inner(2.4 * s);
            if let Ok(br_groove) = unsafe { rt.CreateSolidColorBrush(&rgba(12, 13, 16, 0.65), None) } {
                unsafe {
                    if let Some(ref g) = istroke { rt.DrawGeometry(g, &br_groove, 1.1 * s, None); } else { rt.DrawRoundedRectangle(&inner_rr, &br_groove, 1.1 * s, None); }
                }
            }
            if let Ok(br_rim) = unsafe { rt.CreateSolidColorBrush(&rgba(162, 168, 182, 0.42), None) } {
                stroke_shell(&br_rim.into(), 1.2 * s);
            }
        }

        // 4. BRUSHED TITANIUM — Full-body Grade-5 satin champagne-titanium metal with horizontal brushed grain!
        NotchTheme::HorologyTitanium => {
            if let Some(ti_grad) = create_multi_stop_horiz_gradient(
                rt,
                r.left,
                r.right,
                &[
                    (0.0, rgba(196, 189, 175, 0.98)),
                    (0.22, rgba(226, 220, 208, 0.98)),
                    (0.48, rgba(176, 169, 155, 0.98)),
                    (0.76, rgba(232, 226, 214, 0.98)),
                    (1.0, rgba(184, 177, 163, 0.98)),
                ],
            ) {
                fill_shell(&ti_grad.into());
            }
            // Procedural 64x8 horizontal brushed titanium hairline micro-grain
            let mut grain = [0u8; 64 * 8 * 4];
            for y in 0..8usize {
                let row_delta: i32 = match y {
                    0 => 22,
                    1 => -18,
                    2 => 10,
                    3 => -24,
                    4 => 18,
                    5 => -10,
                    6 => 24,
                    _ => -16,
                };
                for x in 0..64usize {
                    let streak = (((x * 13 + y * 29) % 19) as i32 - 9) * 2 + row_delta;
                    let off = (y * 64 + x) * 4;
                    if streak >= 0 {
                        let a = (streak as u8).min(38);
                        grain[off] = a;
                        grain[off + 1] = a;
                        grain[off + 2] = a;
                        grain[off + 3] = a;
                    } else {
                        let a = ((-streak) as u8).min(32);
                        grain[off] = 0;
                        grain[off + 1] = 0;
                        grain[off + 2] = 0;
                        grain[off + 3] = a;
                    }
                }
            }
            let bprops = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            if let Ok(grain_bmp) = unsafe {
                rt.CreateBitmap(D2D_SIZE_U { width: 64, height: 8 }, Some(grain.as_ptr() as *const c_void), 64 * 4, &bprops)
            } {
                let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                    extendModeX: D2D1_EXTEND_MODE_WRAP,
                    extendModeY: D2D1_EXTEND_MODE_WRAP,
                    interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                };
                if let Ok(br_g) = unsafe { rt.CreateBitmapBrush(&grain_bmp, Some(&bb_props), None) } {
                    fill_shell(&br_g.into());
                }
            }
            if let Some(v_metal) = create_vertical_gradient(
                rt,
                r.top,
                r.bottom,
                rgba(255, 252, 246, 0.24),
                rgba(76, 70, 60, 0.20),
            ) {
                fill_shell(&v_metal.into());
            }
            let (_, _, _, istroke, inner_rr) = make_inner(3.0 * s);
            if let Ok(br_groove) = unsafe { rt.CreateSolidColorBrush(&rgba(86, 80, 68, 0.42), None) } {
                unsafe {
                    if let Some(ref g) = istroke { rt.DrawGeometry(g, &br_groove, 1.0 * s, None); } else { rt.DrawRoundedRectangle(&inner_rr, &br_groove, 1.0 * s, None); }
                }
            }
            if let Some(chamfer) = create_multi_stop_horiz_gradient(
                rt,
                r.left,
                r.right,
                &[
                    (0.0, rgba(255, 250, 240, 0.85)),
                    (0.50, rgba(164, 152, 134, 0.72)),
                    (1.0, rgba(255, 248, 236, 0.85)),
                ],
            ) {
                stroke_shell(&chamfer.into(), 1.45 * s);
            }
        }

        // 5. FIELD ALUMINUM — Matte bead-blasted light silver aluminum (OP-1 / Dieter Rams) + international-orange stud!
        NotchTheme::ChronoLcd => {
            if let Some(alu_grad) = create_vertical_gradient(
                rt,
                r.top,
                r.bottom,
                rgba(238, 241, 246, 0.98),
                rgba(208, 214, 224, 0.99),
            ) {
                fill_shell(&alu_grad.into());
            }
            // Subtle bead-blasted matte aluminum micro-grain (16x16 fine anodized speckle)
            let mut bead = [0u8; 16 * 16 * 4];
            for y in 0..16usize {
                for x in 0..16usize {
                    let hsh = ((x * 73 ^ y * 151) + x * 19 + y * 37) & 31;
                    let off = (y * 16 + x) * 4;
                    if hsh < 7 {
                        let a = 12u8;
                        bead[off] = a;
                        bead[off + 1] = a;
                        bead[off + 2] = a;
                        bead[off + 3] = a;
                    } else if hsh > 25 {
                        bead[off + 3] = 10;
                    }
                }
            }
            let bprops = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            if let Ok(bead_bmp) = unsafe {
                rt.CreateBitmap(D2D_SIZE_U { width: 16, height: 16 }, Some(bead.as_ptr() as *const c_void), 16 * 4, &bprops)
            } {
                let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                    extendModeX: D2D1_EXTEND_MODE_WRAP,
                    extendModeY: D2D1_EXTEND_MODE_WRAP,
                    interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                };
                if let Ok(br_b) = unsafe { rt.CreateBitmapBrush(&bead_bmp, Some(&bb_props), None) } {
                    fill_shell(&br_b.into());
                }
            }
            // Precision recessed inner chassis line + signature Dieter Rams international-orange hardware stud!
            let (_, _, _, istroke, inner_rr) = make_inner(2.8 * s);
            if let Ok(br_in) = unsafe { rt.CreateSolidColorBrush(&rgba(136, 144, 158, 0.36), None) } {
                unsafe {
                    if let Some(ref g) = istroke { rt.DrawGeometry(g, &br_in, 0.9 * s, None); } else { rt.DrawRoundedRectangle(&inner_rr, &br_in, 0.9 * s, None); }
                }
            }
            let stud_x = r.left + 7.5 * s;
            let stud_y = r.top + (h * 0.5).min(18.0 * s);
            if let (Ok(br_ring), Ok(br_org)) = unsafe {
                (
                    rt.CreateSolidColorBrush(&rgba(92, 100, 114, 0.42), None),
                    rt.CreateSolidColorBrush(&rgba(255, 84, 28, 0.98), None),
                )
            } {
                unsafe {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(stud_x, stud_y), radiusX: 3.2 * s, radiusY: 3.2 * s }, &br_ring);
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(stud_x, stud_y), radiusX: 2.3 * s, radiusY: 2.3 * s }, &br_org);
                }
            }
            // Machined silver corner micro-screws on expanded body
            if h > 68.0 * s {
                if let Ok(br_sc) = unsafe { rt.CreateSolidColorBrush(&rgba(118, 126, 140, 0.55), None) } {
                    for &(sx, sy) in &[
                        (r.left + 9.0 * s, r.bottom - 9.0 * s),
                        (r.right - 9.0 * s, r.bottom - 9.0 * s),
                    ] {
                        unsafe {
                            rt.FillEllipse(&D2D1_ELLIPSE { point: pt2(sx, sy), radiusX: 1.8 * s, radiusY: 1.8 * s }, &br_sc);
                        }
                    }
                }
            }
            if let Ok(br_edge) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.92), None) } {
                stroke_shell(&br_edge.into(), 1.35 * s);
            }
        }

        // 6. WALNUT & BRASS HI-FI — Full-body rich espresso-walnut hardwood + organic woodgrain + inlaid brushed brass!
        NotchTheme::KineticAurora => {
            if let Some(wood_grad) = create_multi_stop_horiz_gradient(
                rt,
                r.left,
                r.right,
                &[
                    (0.0, rgba(102, 66, 40, 0.98)),
                    (0.26, rgba(78, 49, 29, 0.98)),
                    (0.56, rgba(114, 74, 44, 0.98)),
                    (0.82, rgba(72, 44, 26, 0.98)),
                    (1.0, rgba(96, 61, 37, 0.98)),
                ],
            ) {
                fill_shell(&wood_grad.into());
            }
            // Procedural 64x16 organic walnut hardwood grain texture tiled across entire shell!
            let mut wood = [0u8; 64 * 16 * 4];
            for y in 0..16usize {
                for x in 0..64usize {
                    let wave = ((x as f32 * 0.14).sin() * 1.4 + (y as f32 * 0.95)).sin();
                    let fine = (y as f32 * 2.1 + (x as f32 * 0.08).cos() * 2.0).sin();
                    let v = wave * 0.65 + fine * 0.35;
                    let off = (y * 64 + x) * 4;
                    if v > 0.18 {
                        let a = ((v - 0.18) * 58.0).clamp(0.0, 44.0) as u8;
                        wood[off] = ((78u16 * a as u16) / 255) as u8;
                        wood[off + 1] = ((124u16 * a as u16) / 255) as u8;
                        wood[off + 2] = ((176u16 * a as u16) / 255) as u8;
                        wood[off + 3] = a;
                    } else if v < -0.18 {
                        let a = ((-v - 0.18) * 76.0).clamp(0.0, 64.0) as u8;
                        wood[off] = ((12u16 * a as u16) / 255) as u8;
                        wood[off + 1] = ((18u16 * a as u16) / 255) as u8;
                        wood[off + 2] = ((28u16 * a as u16) / 255) as u8;
                        wood[off + 3] = a;
                    }
                }
            }
            let bprops = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            if let Ok(wood_bmp) = unsafe {
                rt.CreateBitmap(D2D_SIZE_U { width: 64, height: 16 }, Some(wood.as_ptr() as *const c_void), 64 * 4, &bprops)
            } {
                let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                    extendModeX: D2D1_EXTEND_MODE_WRAP,
                    extendModeY: D2D1_EXTEND_MODE_WRAP,
                    interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                };
                if let Ok(br_w) = unsafe { rt.CreateBitmapBrush(&wood_bmp, Some(&bb_props), None) } {
                    fill_shell(&br_w.into());
                }
            }
            // Subtle warm satin wood varnish depth shading
            if let Some(varnish) = create_vertical_gradient(
                rt,
                r.top,
                r.bottom,
                rgba(255, 212, 162, 0.14),
                rgba(24, 12, 6, 0.34),
            ) {
                fill_shell(&varnish.into());
            }
            // Inlaid gleaming brushed-brass outer rim + inner hairline brass pinstripe!
            if let Some(brass_out) = create_multi_stop_horiz_gradient(
                rt,
                r.left,
                r.right,
                &[
                    (0.0, rgba(236, 198, 122, 0.94)),
                    (0.32, rgba(178, 138, 72, 0.90)),
                    (0.68, rgba(248, 218, 148, 0.96)),
                    (1.0, rgba(188, 146, 78, 0.92)),
                ],
            ) {
                stroke_shell(&brass_out.into(), 1.8 * s);
            }
            let (_, _, _, istroke, inner_rr) = make_inner(3.6 * s);
            if let Ok(br_in_brass) = unsafe { rt.CreateSolidColorBrush(&rgba(232, 194, 118, 0.56), None) } {
                unsafe {
                    if let Some(ref g) = istroke { rt.DrawGeometry(g, &br_in_brass, 0.85 * s, None); } else { rt.DrawRoundedRectangle(&inner_rr, &br_in_brass, 0.85 * s, None); }
                }
            }
        }

        // 7. CHROMA METAL — Full-body iridescent violet/indigo/teal liquid-mercury aurora with holographic sheen!
        NotchTheme::ChromaLiquidMetal => {
            if let Some(chroma_body) = create_multi_stop_horiz_gradient(
                rt,
                r.left,
                r.right,
                &[
                    (0.0, rgba(66, 36, 126, 0.97)),
                    (0.28, rgba(32, 68, 132, 0.97)),
                    (0.56, rgba(24, 96, 126, 0.97)),
                    (0.82, rgba(78, 42, 138, 0.97)),
                    (1.0, rgba(56, 34, 118, 0.97)),
                ],
            ) {
                fill_shell(&chroma_body.into());
            }
            // Sweeping liquid-mercury cyan & magenta specular highlights
            let shift = (aurora_phase * 0.55).sin() * w_px * 0.12;
            if let Some(cyan_glow) = create_radial_glow(
                rt,
                r.left + w_px * 0.30 + shift,
                r.top + h * 0.25,
                (w_px * 0.42).max(60.0 * s),
                rgba(104, 232, 255, 0.36),
                rgba(104, 232, 255, 0.0),
            ) {
                fill_shell(&cyan_glow.into());
            }
            if let Some(mag_glow) = create_radial_glow(
                rt,
                r.right - w_px * 0.24 - shift,
                r.bottom - h * 0.20,
                (w_px * 0.40).max(58.0 * s),
                rgba(224, 118, 255, 0.34),
                rgba(224, 118, 255, 0.0),
            ) {
                fill_shell(&mag_glow.into());
            }
            if let Some(chrome_top) = create_vertical_gradient(
                rt,
                r.top,
                r.top + (h * 0.44).min(48.0 * s),
                rgba(244, 248, 255, 0.24),
                rgba(244, 248, 255, 0.0),
            ) {
                fill_shell(&chrome_top.into());
            }
            if let Some(rim) = create_multi_stop_horiz_gradient(
                rt,
                r.left,
                r.right,
                &[
                    (0.0, rgba(146, 234, 255, 0.94)),
                    (0.28, rgba(255, 255, 255, 0.92)),
                    (0.56, rgba(224, 162, 255, 0.92)),
                    (0.82, rgba(132, 238, 246, 0.94)),
                    (1.0, rgba(240, 232, 255, 0.92)),
                ],
            ) {
                stroke_shell(&rim.into(), 1.65 * s);
            }
            let (_, _, _, istroke, inner_rr) = make_inner(2.4 * s);
            if let Ok(br_in_sh) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.24), None) } {
                unsafe {
                    if let Some(ref g) = istroke { rt.DrawGeometry(g, &br_in_sh, 0.8 * s, None); } else { rt.DrawRoundedRectangle(&inner_rr, &br_in_sh, 0.8 * s, None); }
                }
            }
        }

        // 8. SAKURA FROST — Pearlescent blush rose-quartz frosted glass + pearl rim + plum ink
        NotchTheme::SakuraRoseFrost => {
            if let Some(rose) = create_vertical_gradient(
                rt,
                r.top,
                r.bottom,
                rgba(252, 236, 243, 0.95),
                rgba(238, 210, 224, 0.97),
            ) {
                fill_shell(&rose.into());
            }
            if let Some(blush) = create_radial_glow(
                rt,
                r.left + w_px * 0.24,
                r.top + h * 0.28,
                (w_px * 0.46).max(60.0 * s),
                rgba(255, 255, 255, 0.48),
                rgba(244, 198, 214, 0.0),
            ) {
                fill_shell(&blush.into());
            }
            let (_, _, _, istroke, inner_rr) = make_inner(2.4 * s);
            if let Ok(br_pearl) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.90), None) } {
                stroke_shell(&br_pearl.into(), 1.45 * s);
            }
            if let Ok(br_in_pearl) = unsafe { rt.CreateSolidColorBrush(&rgba(218, 168, 190, 0.48), None) } {
                unsafe {
                    if let Some(ref g) = istroke { rt.DrawGeometry(g, &br_in_pearl, 0.85 * s, None); } else { rt.DrawRoundedRectangle(&inner_rr, &br_in_pearl, 0.85 * s, None); }
                }
            }
        }
        _ => {}
    }

    if dragging_over {
        if let Ok(br_drop) = unsafe { rt.CreateSolidColorBrush(&rgba(accent.0, accent.1, accent.2, 0.90), None) } {
            stroke_shell(&br_drop.into(), 1.8 * s);
        }
    }
}

pub fn draw_notch_theme_preview(
    d2d: &ID2D1Factory,
    rt: &ID2D1DCRenderTarget,
    tf_label: &IDWriteTextFormat,
    card_r: D2D_RECT_F,
    u: f32,
    theme: NotchTheme,
    shape: NotchShape,
    pal: &ThemePalette,
    match_wp: bool,
    custom_accent: Option<u32>,
    phase: f32,
) {
    let stage_rr = D2D1_ROUNDED_RECT { rect: card_r, radiusX: 8.0 * u, radiusY: 8.0 * u };
    if theme.is_plus_only() {
        draw_plus_theme_preview(d2d, rt, tf_label, card_r, u, theme, shape, pal, match_wp, custom_accent, phase);
        return;
    }
    // Tailored atmospheric studio stage per material so all 8 gallery cards feel bespoke!
    let (bg_l, bg_r, glow_c) = match theme {
        NotchTheme::ObsidianStudio => (rgba(32, 26, 20, 0.98), rgba(56, 40, 26, 0.98), rgba(246, 186, 98, 0.22)),
        NotchTheme::LiquidGlass => (rgba(22, 18, 38, 0.98), rgba(58, 32, 48, 0.98), rgba(255, 134, 102, 0.28)),
        NotchTheme::DotMatrix => (rgba(20, 22, 26, 0.98), rgba(38, 24, 28, 0.98), rgba(255, 62, 54, 0.18)),
        NotchTheme::HorologyTitanium => (rgba(28, 30, 34, 0.98), rgba(46, 42, 36, 0.98), rgba(224, 210, 184, 0.18)),
        NotchTheme::ChronoLcd => (rgba(32, 38, 46, 0.98), rgba(52, 58, 68, 0.98), rgba(255, 96, 40, 0.20)),
        NotchTheme::KineticAurora => (rgba(26, 20, 16, 0.98), rgba(48, 34, 22, 0.98), rgba(238, 194, 114, 0.22)),
        NotchTheme::ChromaLiquidMetal => (rgba(22, 18, 48, 0.98), rgba(18, 46, 72, 0.98), rgba(164, 128, 255, 0.26)),
        NotchTheme::SakuraRoseFrost => (rgba(56, 36, 48, 0.98), rgba(84, 52, 68, 0.98), rgba(255, 204, 224, 0.24)),
        _ => (rgba(32, 26, 20, 0.98), rgba(56, 40, 26, 0.98), rgba(246, 186, 98, 0.22)),
    };
    if let Some(bg_grad) = create_horizontal_gradient(rt, card_r.left, card_r.right, bg_l, bg_r) {
        unsafe { rt.FillRoundedRectangle(&stage_rr, &bg_grad); }
    }
    if let Some(v_glow) = create_vertical_gradient(rt, card_r.top, card_r.bottom, rgba(255, 255, 255, 0.06), glow_c) {
        unsafe { rt.FillRoundedRectangle(&stage_rr, &v_glow); }
    }
    let cx_st = (card_r.left + card_r.right) * 0.5;
    let is_flush = shape == NotchShape::FlushNotch || shape == NotchShape::SlimEdge;
    let pw = (card_r.right - card_r.left) * 0.82;
    let ph = 35.0 * u;
    let px = (card_r.left + card_r.right - pw) * 0.5;
    let py = if is_flush { card_r.top + 5.0 * u } else { card_r.top + 10.0 * u };
    let pill_r = D2D_RECT_F { left: px, top: py, right: px + pw, bottom: py + ph };
    let mut tmp_cfg = AppConfig::default();
    tmp_cfg.notch_theme = theme;
    tmp_cfg.notch_shape = shape;
    tmp_cfg.notch_match_wallpaper = match_wp;
    tmp_cfg.notch_custom_accent_rgb = custom_accent;
    let accent = resolve_notch_accent(&tmp_cfg, pal, (242, 168, 86), false);

    if let Ok(br_edge) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, 0.20), None) } {
        unsafe {
            rt.DrawLine(
                Vector2 { X: card_r.left + 8.0 * u, Y: card_r.top + 5.0 * u },
                Vector2 { X: card_r.right - 8.0 * u, Y: card_r.top + 5.0 * u },
                &br_edge,
                1.0 * u,
                None,
            );
        }
    }

    draw_notch_shell(
        d2d,
        rt,
        pill_r,
        if is_flush { 13.5 * u } else { ph * 0.5 },
        is_flush,
        u,
        theme,
        accent,
        pal,
        match_wp,
        phase,
        0.48,
        false,
        false,
        false,
    );

    let acc = rgba(accent.0, accent.1, accent.2, 1.0);
    let (txt, _, _, _, _) = notch_ink_palette(theme, 0.96);
    if let (Ok(br_acc), Ok(br_txt)) = unsafe {
        (rt.CreateSolidColorBrush(&acc, None), rt.CreateSolidColorBrush(&txt, None))
    } {
        let cy = (pill_r.top + pill_r.bottom) * 0.5;
        let art_sz = 17.0 * u;
        let art_left_off = match theme {
            NotchTheme::DotMatrix | NotchTheme::ChronoLcd => 15.0 * u,
            _ => 10.0 * u,
        };
        let art_r = D2D_RECT_F {
            left: pill_r.left + art_left_off,
            top: cy - art_sz * 0.5,
            right: pill_r.left + art_left_off + art_sz,
            bottom: cy + art_sz * 0.5,
        };
        draw_album_art_thumb(rt, None, art_r, 4.5 * u, accent, 1.0, phase);
        for i in 0..4 {
            let lv = ((phase * 2.5 + i as f32 * 0.9).sin() * 0.5 + 0.5).clamp(0.28, 1.0);
            let bh = 13.5 * u * lv;
            let bx = pill_r.right - 31.0 * u + i as f32 * 4.8 * u;
            unsafe {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: bx, top: cy - bh * 0.5, right: bx + 2.6 * u, bottom: cy + bh * 0.5 },
                        radiusX: 1.3 * u,
                        radiusY: 1.3 * u,
                    },
                    &br_acc,
                );
            }
        }
        let preview_txt = match theme {
            NotchTheme::ObsidianStudio => "Obsidian Silk",
            NotchTheme::LiquidGlass => "Liquid Glass",
            NotchTheme::DotMatrix => "02:14 · REC",
            NotchTheme::HorologyTitanium => "TITANIUM · G5",
            NotchTheme::ChronoLcd => "FIELD · 98%",
            NotchTheme::KineticAurora => "WALNUT · HI-FI",
            NotchTheme::ChromaLiquidMetal => "CHROMA · FX",
            NotchTheme::SakuraRoseFrost => "Blossom Drift",
            _ => theme.label(),
        };
        draw_d2d_text(
            rt,
            preview_txt,
            tf_label,
            D2D_RECT_F { left: art_r.right + 6.0 * u, top: pill_r.top, right: pill_r.right - 35.0 * u, bottom: pill_r.bottom },
            &br_txt,
        );
    }

    if shape == NotchShape::SlimEdge {
        let lip_w = 56.0 * u;
        let lip_r = D2D_RECT_F {
            left: cx_st - lip_w * 0.5,
            top: card_r.bottom - 8.5 * u,
            right: cx_st + lip_w * 0.5,
            bottom: card_r.bottom - 3.0 * u,
        };
        draw_notch_shell(d2d, rt, lip_r, 3.0 * u, true, u, theme, accent, pal, match_wp, phase, 0.3, false, true, false);
    }
}

/// Renders the optional Resting Pixel Pet right inside the Studio Customize live preview stage.
pub fn draw_notch_preview_pet(
    rt: &ID2D1DCRenderTarget,
    card_r: D2D_RECT_F,
    u: f32,
    shape: NotchShape,
    pet_mode: u8,
    phase: f32,
) {
    if pet_mode == 0 {
        return;
    }
    let is_flush = shape == NotchShape::FlushNotch || shape == NotchShape::SlimEdge;
    let pw = (card_r.right - card_r.left) * 0.82;
    let ph = 35.0 * u;
    let px = (card_r.left + card_r.right - pw) * 0.5;
    let py = if is_flush { card_r.top + 5.0 * u } else { card_r.top + 10.0 * u };
    let pill_r = D2D_RECT_F { left: px, top: py, right: px + pw, bottom: py + ph };
    draw_resting_pixel_pet(rt, pill_r, is_flush, u * 1.15, pet_mode, phase, false, 1.0);
}

// =================================================================================================
// Batch 2 Luxury Renderers: Living Aurora Silk Ribbons & Resting Pixel Pet
// =================================================================================================

/// Renders Nano Banana Sheet B #04 ("Living Aurora Audio Backdrop"): two slow-drifting harmonic
/// translucent silk ribbons reacting subtly to album art color and bass energy.
#[allow(clippy::too_many_arguments)]
fn draw_living_aurora_ribbons(
    d2d: &ID2D1Factory,
    rt: &ID2D1DCRenderTarget,
    r: D2D_RECT_F,
    s: f32,
    accent: (u8, u8, u8),
    phase: f32,
    bass: f32,
    alpha: f32,
) {
    let w = (r.right - r.left).max(40.0);
    let h = (r.bottom - r.top).max(40.0);
    let amp = (10.0 + bass * 11.0) * s;
    let c2 = hsl_to_rgb(((phase * 14.0) + 258.0) % 360.0, 0.72, 0.62);

    let ribbons = [
        (r.top + h * 0.56, 0.0f32, 26.0 * s, accent, 0.14 * alpha),
        (r.top + h * 0.44, 2.2f32, 22.0 * s, c2, 0.12 * alpha),
    ];
    for (base_y, p_off, thick, rgb, a) in ribbons {
        let Ok(geo) = (unsafe { d2d.CreatePathGeometry() }) else { continue };
        let Ok(sink) = (unsafe { geo.Open() }) else { continue };
        let w1 = (phase * 0.9 + p_off).sin() * amp;
        let w2 = (phase * 1.15 + p_off + 1.8).cos() * amp;
        let x0 = r.left + 4.0 * s;
        let x3 = r.right - 4.0 * s;
        let x1 = x0 + w * 0.34;
        let x2 = x0 + w * 0.68;
        unsafe {
            sink.BeginFigure(pt2(x0, base_y + w1 * 0.4), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt2(x1, base_y - w1 - thick * 0.45),
                point2: pt2(x2, base_y + w2 - thick * 0.55),
                point3: pt2(x3, base_y - w2 * 0.3),
            });
            sink.AddLine(pt2(x3, base_y - w2 * 0.3 + thick * 0.75));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt2(x2, base_y + w2 + thick * 0.50),
                point2: pt2(x1, base_y - w1 + thick * 0.42),
                point3: pt2(x0, base_y + w1 * 0.4 + thick * 0.65),
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
        }
        if let Some(grad) = create_multi_stop_horiz_gradient(
            rt,
            x0,
            x3,
            &[
                (0.0, rgba(rgb.0, rgb.1, rgb.2, 0.0)),
                (0.32, rgba(rgb.0, rgb.1, rgb.2, a)),
                (0.68, rgba(rgb.0, rgb.1, rgb.2, a * 1.15)),
                (1.0, rgba(rgb.0, rgb.1, rgb.2, 0.0)),
            ],
        ) {
            unsafe {
                rt.FillGeometry(&geo, &grad, None);
            }
        }
    }
}

/// Renders Nano Banana Sheet D #04 ("Optional Resting Pixel Pet"): crisp pixel-art sleeping/perched
/// Calico Cat (1), Golden Shiba Dog (2), or Cream Bunny (3) with gentle breathing bob & floating "z"s!
#[allow(clippy::too_many_arguments)]
fn draw_resting_pixel_pet(
    rt: &ID2D1DCRenderTarget,
    pill_r: D2D_RECT_F,
    is_flush: bool,
    s: f32,
    pet_mode: u8,
    phase: f32,
    awake: bool,
    alpha: f32,
) {
    // 14x9 crisp integer pixel-art sprites:
    // '.' = empty, 'W' = white/cream body, 'A' = amber/gold patch, 'D' = dark outline/eye, 'P' = soft pink ear/nose
    const CAT_SLEEP: [&str; 9] = [
        "........D..D..",
        ".......DWDDWD.",
        "..AAAA.DWWWWWD",
        ".AAWWWWDWWDWDD",
        "AAWWWWWWWWPPWD",
        "WWWWAAWWWWWWWD",
        "WWWWWWWWWWWWDD",
        ".DDDDDDDDDDDD.",
        "..............",
    ];
    const DOG_SLEEP: [&str; 9] = [
        ".......DD..DD.",
        "......DAA..AAD",
        "..AAAA.DAAAAAD",
        ".AAWWWWDAAWADD",
        "AAAWWWWWWWDDWD",
        "AAWWWWWAAWWWWD",
        "WWWWWWWWWWWWDD",
        ".DDDDDDDDDDDD.",
        "..............",
    ];
    const BUNNY_SLEEP: [&str; 9] = [
        ".......DP..DP.",
        ".......DW..DW.",
        "..WWWW.DWWWWWD",
        ".WWWWWWWDWWDWD",
        "WWWWWWWWWWPPWD",
        "WWWWWWWWWWWWWD",
        "WWWWWWWWWWWWDD",
        ".DDDDDDDDDDDD.",
        "..............",
    ];

    let grid = match pet_mode {
        1 => &CAT_SLEEP,
        2 => &DOG_SLEEP,
        3 => &BUNNY_SLEEP,
        _ => return,
    };

    let px_sz = (1.85 * s).clamp(1.5, 3.0);
    let pet_w = 14.0 * px_sz;
    let pet_h = 8.0 * px_sz;
    let bob = if awake {
        (phase * 3.2).sin().abs() * -1.4 * s
    } else {
        (phase * 1.1).sin() * 0.55 * s
    };
    // On Floating Island, perch right on the pill's top-left roof; on Flush Notch (y=0), sit cleanly beside the left shoulder (never overlapping album art)!
    let ox = if is_flush {
        (pill_r.left - pet_w - 8.0 * s).max(2.0 * s)
    } else {
        pill_r.left + 14.0 * s
    };
    let oy = if is_flush {
        (pill_r.bottom - pet_h - 4.0 * s).max(pill_r.top + 2.0 * s) + bob * 0.45
    } else {
        (pill_r.top - pet_h + 2.2 * s + bob).max(1.0)
    };

    let (w_col, a_col) = match pet_mode {
        2 => (rgba(252, 236, 206, alpha), rgba(226, 152, 64, alpha)),
        3 => (rgba(252, 246, 240, alpha), rgba(236, 224, 214, alpha)),
        _ => (rgba(250, 248, 245, alpha), rgba(238, 156, 64, alpha)),
    };
    let d_col = rgba(32, 26, 30, alpha * 0.94);
    let p_col = rgba(246, 162, 178, alpha);
    let z_col = rgba(228, 236, 255, alpha * 0.72);

    let (Ok(br_w), Ok(br_a), Ok(br_d), Ok(br_p), Ok(br_z)) = (unsafe {
        (
            rt.CreateSolidColorBrush(&w_col, None),
            rt.CreateSolidColorBrush(&a_col, None),
            rt.CreateSolidColorBrush(&d_col, None),
            rt.CreateSolidColorBrush(&p_col, None),
            rt.CreateSolidColorBrush(&z_col, None),
        )
    }) else {
        return;
    };

    for (ry, row) in grid.iter().enumerate() {
        for (rx, ch) in row.bytes().enumerate() {
            let br = match ch {
                b'W' => &br_w,
                b'A' => &br_a,
                b'D' => &br_d,
                b'P' => &br_p,
                _ => continue,
            };
            let x0 = (ox + rx as f32 * px_sz).round();
            let y0 = (oy + ry as f32 * px_sz).round();
            unsafe {
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: x0,
                        top: y0,
                        right: x0 + px_sz.ceil(),
                        bottom: y0 + px_sz.ceil(),
                    },
                    br,
                );
            }
        }
    }

    // Tiny animated floating pixel "z" sleep particles when resting calmly on the roof!
    if !awake && !is_flush {
        let drift = (phase * 0.7).sin() * 1.6 * s;
        for (k, (dx, dy, zsz)) in [(pet_w + 1.5 * s, -1.5 * s, 3.0 * s), (pet_w + 5.5 * s, -6.5 * s, 3.8 * s)]
            .into_iter()
            .enumerate()
        {
            let zx = ox + dx;
            let zy = (oy + dy + drift * (k as f32 * 0.6 + 0.5)).max(1.0);
            unsafe {
                rt.DrawLine(pt2(zx, zy), pt2(zx + zsz, zy), &br_z, 1.05 * s, None);
                rt.DrawLine(pt2(zx + zsz, zy), pt2(zx, zy + zsz), &br_z, 1.05 * s, None);
                rt.DrawLine(pt2(zx, zy + zsz), pt2(zx + zsz, zy + zsz), &br_z, 1.05 * s, None);
            }
        }
    }
}

// =================================================================================================
// Drawing & Math Helpers
// =================================================================================================

fn draw_album_art_thumb(
    rt: &ID2D1DCRenderTarget,
    bmp: Option<&ID2D1Bitmap>,
    r: D2D_RECT_F,
    rad: f32,
    accent: (u8, u8, u8),
    alpha: f32,
    spin: f32,
) {
    let w = (r.right - r.left).max(1.0);
    let h = (r.bottom - r.top).max(1.0);
    let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad };
    if let Some(b) = bmp {
        let sz = unsafe { b.GetSize() };
        if sz.width > 1.0 && sz.height > 1.0 {
            let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            let b_props = D2D1_BRUSH_PROPERTIES {
                opacity: alpha,
                transform: windows_numerics::Matrix3x2 {
                    M11: w / sz.width,
                    M12: 0.0,
                    M21: 0.0,
                    M22: h / sz.height,
                    M31: r.left,
                    M32: r.top,
                },
            };
            if let Ok(br_art) = unsafe { rt.CreateBitmapBrush(b, Some(&bb_props), Some(&b_props)) } {
                unsafe { rt.FillRoundedRectangle(&rr, &br_art); }
            } else {
                unsafe { rt.DrawBitmap(b, Some(&r), alpha, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None); }
            }
        }
        unsafe {
            if let Ok(br_rim) = rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha * 0.22), None) {
                rt.DrawRoundedRectangle(&rr, &br_rim, 0.9, None);
            }
        }
    } else {
        // Luxury smoked-glass placeholder with soft ambient radial tint + crisp music note (zero flat orange circles!)
        if let Some(bg_g) = create_vertical_gradient(
            rt,
            r.top,
            r.bottom,
            rgba(26, 30, 42, alpha),
            rgba(16, 19, 28, alpha),
        ) {
            unsafe { rt.FillRoundedRectangle(&rr, &bg_g); }
        }
        let cx = (r.left + r.right) * 0.5;
        let cy = (r.top + r.bottom) * 0.5;
        let shift_x = spin.cos() * w * 0.10;
        let shift_y = spin.sin() * h * 0.10;
        if let Some(glow) = create_radial_glow(
            rt,
            cx + shift_x,
            cy + shift_y,
            w.max(h) * 0.72,
            rgba(accent.0, accent.1, accent.2, alpha * 0.34),
            rgba(accent.0, accent.1, accent.2, 0.0),
        ) {
            unsafe { rt.FillRoundedRectangle(&rr, &glow); }
        }
        let icon_r = (w.min(h) * 0.25).clamp(3.6, 12.0);
        let s_est = (w.min(h) / 36.0).clamp(0.65, 1.35);
        if let Ok(br_note) = unsafe { rt.CreateSolidColorBrush(&rgba(accent.0, accent.1, accent.2, alpha * 0.95), None) } {
            draw_vec_icon(rt, VecIcon::MusicNote, cx, cy, icon_r, &br_note, s_est);
        }
        if let Ok(br_rim) = unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, alpha * 0.16), None) } {
            unsafe { rt.DrawRoundedRectangle(&rr, &br_rim, 0.9, None); }
        }
    }
}

fn draw_d2d_text(
    rt: &ID2D1DCRenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    br: &ID2D1SolidColorBrush,
) {
    if text.is_empty() || rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        rt.DrawText(
            &wide,
            tf,
            &rect,
            br,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

fn create_vertical_gradient(
    rt: &ID2D1DCRenderTarget,
    y0: f32,
    y1: f32,
    c0: D2D1_COLOR_F,
    c1: D2D1_COLOR_F,
) -> Option<ID2D1LinearGradientBrush> {
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: c0 },
        D2D1_GRADIENT_STOP { position: 1.0, color: c1 },
    ];
    unsafe {
        let col = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: pt2(0.0, y0),
            endPoint: pt2(0.0, y1),
        };
        let bp = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: windows_numerics::Matrix3x2::identity() };
        rt.CreateLinearGradientBrush(&props, Some(&bp), &col).ok()
    }
}

fn create_horizontal_gradient(
    rt: &ID2D1DCRenderTarget,
    x0: f32,
    x1: f32,
    c0: D2D1_COLOR_F,
    c1: D2D1_COLOR_F,
) -> Option<ID2D1LinearGradientBrush> {
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: c0 },
        D2D1_GRADIENT_STOP { position: 1.0, color: c1 },
    ];
    unsafe {
        let col = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: pt2(x0, 0.0),
            endPoint: pt2(x1, 0.0),
        };
        let bp = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: windows_numerics::Matrix3x2::identity() };
        rt.CreateLinearGradientBrush(&props, Some(&bp), &col).ok()
    }
}

fn create_radial_glow(
    rt: &ID2D1DCRenderTarget,
    cx: f32,
    cy: f32,
    radius: f32,
    c0: D2D1_COLOR_F,
    c1: D2D1_COLOR_F,
) -> Option<ID2D1RadialGradientBrush> {
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: c0 },
        D2D1_GRADIENT_STOP { position: 1.0, color: c1 },
    ];
    unsafe {
        let col = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
        let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: pt2(cx, cy),
            gradientOriginOffset: pt2(0.0, 0.0),
            radiusX: radius,
            radiusY: radius * 0.72,
        };
        let bp = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: windows_numerics::Matrix3x2::identity() };
        rt.CreateRadialGradientBrush(&props, Some(&bp), &col).ok()
    }
}

fn step_spring(
    x: f32,
    v: f32,
    target: f32,
    dt: f32,
    stiffness: f32,
    damping: f32,
    lo: f32,
    hi: f32,
) -> (f32, f32) {
    let force = (target - x) * stiffness;
    let acc = force - v * damping;
    let nv = v + acc * dt;
    let nx = (x + nv * dt).clamp(lo, hi);
    (nx, nv)
}

fn step_lerp(cur: &mut f32, target: f32, k: f32) -> bool {
    let next = *cur + (target - *cur) * k.clamp(0.0, 1.0);
    if (next - *cur).abs() > 0.002 {
        *cur = next;
        true
    } else if (*cur - target).abs() > 0.0001 {
        *cur = target;
        true
    } else {
        false
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn format_local_clock(use_24h: bool) -> String {
    let st = unsafe { GetLocalTime() };
    if use_24h {
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    } else {
        let h12 = match st.wHour % 12 {
            0 => 12,
            h => h,
        };
        let ampm = if st.wHour >= 12 { "PM" } else { "AM" };
        format!("{}:{:02} {}", h12, st.wMinute, ampm)
    }
}

fn format_local_date_short() -> String {
    let st = unsafe { GetLocalTime() };
    const WDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let wd = WDAYS.get(st.wDayOfWeek as usize).copied().unwrap_or("Day");
    let mo = MONTHS.get(st.wMonth.saturating_sub(1) as usize).copied().unwrap_or("Mon");
    format!("{}, {} {}", wd, mo, st.wDay)
}

fn sample_vibrant_bgra(px: &[u8]) -> (u8, u8, u8) {
    let mut best = (238u8, 174u8, 92u8);
    let mut best_score = 0.0f32;
    for chunk in px.chunks_exact(4).step_by(19) {
        let (b, g, r, a) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        if a < 180 {
            continue;
        }
        let maxc = r.max(g).max(b) as f32;
        let minc = r.min(g).min(b) as f32;
        let sat = if maxc > 1.0 { (maxc - minc) / maxc } else { 0.0 };
        let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
        let score = sat * (1.0 - (lum - 0.55).abs() * 1.4);
        if score > best_score && lum > 0.25 && lum < 0.88 {
            best_score = score;
            best = (r.max(80), g.max(80), b.max(80));
        }
    }
    best
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        ((r + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).clamp(0.0, 255.0) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notch_spring_converges_cleanly_without_nan() {
        let mut x = 0.0f32;
        let mut v = 0.0f32;
        for _ in 0..90 {
            let (nx, nv) = step_spring(x, v, 1.0, 0.016, 260.0, 26.5, 0.0, 1.06);
            assert!(nx.is_finite() && nv.is_finite());
            x = nx;
            v = nv;
        }
        assert!((x - 1.0).abs() < 0.02, "expected spring to settle near 1.0, got {}", x);
    }

    #[test]
    fn notch_shelf_deduplicates_and_caps_at_max() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        for i in 0..12 {
            eng.add_shelf_item(ShelfItem::from_text(&format!("https://example.com/{}", i)));
        }
        assert_eq!(eng.shelf_count(), MAX_SHELF_ITEMS);
        let target = eng.shelf_items[3].clone();
        eng.add_shelf_item(target.clone());
        assert_eq!(eng.shelf_count(), MAX_SHELF_ITEMS);
        assert_eq!(eng.shelf_items[0].payload, target.payload);
    }

    #[test]
    fn notch_respects_clean_top_bar_safe_width_and_slim_dodge() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        eng.canvas_w = 580;
        eng.canvas_h = 304;
        eng.dpi_u = 1.0;
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FlushNotch;
        cfg.notch_dodge_maximized = true;

        eng.snap.clean_top_bar_on = true;
        eng.snap.top_bar_safe_max_w = 160.0;
        eng.snap.media.is_playing = true;
        let (r, _, is_flush) = eng.compute_pill_rect(&cfg);
        assert!(is_flush);
        assert!((r.right - r.left) <= 160.5);

        eng.snap.clean_top_bar_on = false;
        eng.dodged_by_maximized = true;
        assert!(eng.should_be_slim_now(&cfg));
        eng.slim_t = 1.0;
        let (slim_r, _, _) = eng.compute_pill_rect(&cfg);
        assert!((slim_r.bottom - slim_r.top) <= 8.0);
    }

    #[test]
    fn notch_permanent_60fps_timer_and_fullscreen_pause() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        eng.hwnd = HWND(1 as *mut c_void);
        eng.art_play_scale = 0.86;
        eng.dirty = false;
        // All 6 themes must stay locked at permanent 60 FPS (16ms) while visible
        for &theme in &NotchTheme::ALL {
            cfg.notch_theme = theme;
            assert_eq!(eng.desired_timer_ms(&cfg, 60), 16, "Theme {:?} must run at permanent 60 FPS", theme);
        }
        // Fullscreen game hide pauses timer cleanly
        eng.hidden_by_fullscreen = true;
        assert_eq!(eng.desired_timer_ms(&cfg, 60), 0);
        eng.hidden_by_fullscreen = false;
        cfg.notch_enabled = false;
        assert_eq!(eng.desired_timer_ms(&cfg, 60), 0);
        eng.hwnd = HWND::default();
    }

    #[test]
    fn notch_all_six_themes_and_three_shapes_render_preview_offscreen() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.ensure_text_formats(1.0);
        let dib = DibSurface::new(320, 120).expect("dib");
        let rt = eng.dc_rt.as_ref().expect("rt");
        let d2d = eng.d2d.as_ref().expect("d2d");
        let tf = eng.tf_micro.as_ref().expect("tf");
        let bind_rc = RECT { left: 0, top: 0, right: 320, bottom: 120 };
        let pal = ThemePalette::autumn();
        for &theme in &NotchTheme::ALL {
            for &shape in &NotchShape::ALL {
                unsafe {
                    rt.BindDC(dib.mem_dc, &bind_rc).expect("BindDC");
                    rt.BeginDraw();
                    rt.Clear(Some(&rgba(16, 18, 24, 1.0)));
                    draw_notch_theme_preview(
                        d2d,
                        rt,
                        tf,
                        D2D_RECT_F { left: 10.0, top: 10.0, right: 310.0, bottom: 110.0 },
                        1.0,
                        theme,
                        shape,
                        &pal,
                        true,
                        None,
                        0.75,
                    );
                    rt.EndDraw(None, None).expect("EndDraw");
                }
            }
        }
    }

    #[test]
    fn notch_v3_luxury_skins_clean_ux_and_heavy_performance_stress() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.canvas_w = 580;
        eng.canvas_h = 304;
        eng.dpi_u = 1.0;
        eng.ensure_text_formats(1.0);
        eng.snap.media.title = "Midnight City (Extended Mix)".to_string();
        eng.snap.media.artist = "M83 · Reddit r/desktops".to_string();
        eng.snap.media.is_playing = true;
        eng.snap.timeline = MediaTimeline {
            position_secs: 92.0,
            duration_secs: 243.0,
            can_seek: true,
            updated_at: Instant::now(),
        };
        eng.snap.audio_active = true;
        eng.smooth_bands = [0.65, 0.85, 0.72, 0.55, 0.90, 0.60, 0.45, 0.78, 0.52, 0.40, 0.35, 0.28];
        eng.snap.cc.vol_pct = 68;
        eng.snap.cc.wifi_on = true;
        eng.snap.cc.bt_on = true;
        eng.snap.cc.audio_outputs = vec![
            crate::system_media::AudioOutputDevice {
                id: "dev1".to_string(),
                name: "Sony WH-1000XM5 Stereo".to_string(),
                is_default: true,
            },
            crate::system_media::AudioOutputDevice {
                id: "dev2".to_string(),
                name: "Realtek Speakers".to_string(),
                is_default: false,
            },
        ];
        eng.snap.app_sessions = vec![
            PerAppAudioSession { pid: 101, name: "Microsoft Edge".to_string(), vol_pct: 84, muted: false, active_sound: true },
            PerAppAudioSession { pid: 102, name: "Spotify".to_string(), vol_pct: 62, muted: false, active_sound: false },
            PerAppAudioSession { pid: 103, name: "Discord".to_string(), vol_pct: 100, muted: true, active_sound: false },
        ];
        eng.snap.cc.bt_devices = vec![
            crate::system_media::BtDeviceItem {
                name: "Sony WH-1000XM5".to_string(),
                address: 1,
                connected: true,
                kind: crate::system_media::BtDeviceKind::Audio,
                battery_pct: Some(82),
            },
        ];
        eng.snap.weather_valid = true;
        eng.snap.weather_temp_c = 26.0;
        eng.snap.weather_cond = "Partly Cloudy".to_string();
        eng.snap.weather_city = "Bengaluru".to_string();
        eng.snap.cpu_pct = 34.0;
        eng.snap.gpu_pct = 48.0;
        eng.snap.ram_pct = 62.0;
        eng.snap.temp_c = 56.0;
        eng.snap.bat_pct = 84.0;
        eng.snap.net_down_mbps = 14.2;
        eng.snap.net_up_mbps = 2.6;
        eng.keep_awake = true;
        eng.snap.clip_items = vec!["https://github.com/Shreyas123g/AutumnDeck".to_string()];
        eng.calc_input = "245 * 18".to_string();
        eng.picked_swatches = vec![(245, 166, 66), (104, 212, 255), (255, 69, 58)];
        eng.add_shelf_item(ShelfItem::from_file_path(r"C:\Users\demo\AutumnDeck_Showcase.png"));
        eng.add_shelf_item(ShelfItem::from_text("https://github.com/Shreyas123g/AutumnDeck"));
        eng.phone_drop = PhoneDropServer::start();

        // 1. Render visual audit showcase covering ALL 6 Nano Banana Luxury Skins + Clean Top Bar + Slim Lip + 4 Clean Tabs!
        let sheet_w = 1060i32;
        let sheet_h = 840i32;
        let mut sheet_bits: *mut c_void = std::ptr::null_mut();
        let mem_dc = unsafe { CreateCompatibleDC(None) };
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: sheet_w,
                biHeight: -sheet_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let hbmp = unsafe {
            CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut sheet_bits, None, 0).expect("dib")
        };
        let old = unsafe { SelectObject(mem_dc, HGDIOBJ(hbmp.0)) };
        let rt = eng.dc_rt.clone().expect("rt");
        let d2d = eng.d2d.clone().expect("d2d");
        let bind_rc = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
        let cases = [
            (NotchTab::Media, NotchTheme::ObsidianStudio, NotchShape::FlushNotch, 20.0f32, 16.0f32, false),
            (NotchTab::Shelf, NotchTheme::LiquidGlass, NotchShape::FloatingIsland, 540.0, 16.0, true),
            (NotchTab::Tools, NotchTheme::HorologyTitanium, NotchShape::FloatingIsland, 20.0, 266.0, false),
            (NotchTab::Calendar, NotchTheme::KineticAurora, NotchShape::FloatingIsland, 540.0, 266.0, false),
            (NotchTab::Media, NotchTheme::ChronoLcd, NotchShape::FloatingIsland, 20.0, 516.0, false),
            (NotchTab::Tools, NotchTheme::DotMatrix, NotchShape::FlushNotch, 540.0, 516.0, false),
        ];
        unsafe {
            rt.BindDC(mem_dc, &bind_rc).expect("BindDC");
            rt.BeginDraw();
            rt.Clear(Some(&rgba(18, 22, 32, 1.0)));
            for (tab, theme, shape, ox, oy, keep_qr) in cases {
                let mut cfg = AppConfig::default();
                cfg.notch_enabled = true;
                cfg.notch_theme = theme;
                cfg.notch_shape = shape;
                if !keep_qr && tab == NotchTab::Shelf {
                    if let Some(mut s) = eng.phone_drop.take() {
                        s.stop();
                    }
                }
                eng.active_tab = tab;
                eng.tab_slide_t = tab.idx() as f32;
                eng.expand_t = 1.0;
                eng.expanded_target = true;
                let r = D2D_RECT_F { left: ox, top: oy, right: ox + 488.0, bottom: oy + 228.0 };
                let accent = resolve_notch_accent(&cfg, &eng.snap.palette, eng.cover_accent_rgb, true);
                draw_notch_shell(
                    &d2d, &rt, r, 26.0, shape == NotchShape::FlushNotch, 1.0,
                    theme, accent, &eng.snap.palette, false, 1.2, 0.75, false, false, false,
                );
                eng.draw_expanded_content(&rt, r, 1.0, &cfg, accent, 1.0, false, false);
                assert!(!eng.hit_rects.is_empty());
            }

            // Bottom showcase strip (y = 766..832):
            // Left: Simulated Clean Top Bar + Seamless Flush Notch (proves ZERO overhang / ZERO neon top bar!)
            let topbar_r = D2D_RECT_F { left: 20.0, top: 774.0, right: 508.0, bottom: 806.0 };
            if let Ok(br_tb) = rt.CreateSolidColorBrush(&rgba(86, 124, 128, 0.55), None) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: topbar_r, radiusX: 6.0, radiusY: 6.0 }, &br_tb);
            }
            let mut cfg_tb = AppConfig::default();
            cfg_tb.notch_theme = NotchTheme::ObsidianStudio;
            cfg_tb.notch_shape = NotchShape::FlushNotch;
            eng.snap.clean_top_bar_on = true;
            let flush_r = D2D_RECT_F { left: 168.0, top: 774.0, right: 360.0, bottom: 806.0 };
            draw_notch_shell(&d2d, &rt, flush_r, 14.0, true, 1.0, NotchTheme::ObsidianStudio, (240, 178, 96), &eng.snap.palette, false, 0.5, 0.6, false, false, true);
            eng.draw_compact_content(&rt, flush_r, 1.0, &cfg_tb, (240, 178, 96), 1.0, false);

            // Right: Simulated Dark Browser Title Bar + Whisper-Thin Hairline Slim Lip (proves Image #2 fixed!)
            let brow_r = D2D_RECT_F { left: 540.0, top: 774.0, right: 1028.0, bottom: 816.0 };
            if let Ok(br_brow) = rt.CreateSolidColorBrush(&rgba(34, 36, 40, 1.0), None) {
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: brow_r, radiusX: 6.0, radiusY: 6.0 }, &br_brow);
            }
            let lip_r = D2D_RECT_F { left: 728.0, top: 774.0, right: 840.0, bottom: 779.5 };
            draw_notch_shell(&d2d, &rt, lip_r, 4.0, true, 1.0, NotchTheme::ObsidianStudio, (245, 176, 88), &eng.snap.palette, false, 0.5, 0.6, false, true, false);

            rt.EndDraw(None, None).expect("EndDraw");
        }
        if let Some(mut srv) = eng.phone_drop.take() {
            srv.stop();
        }
        eng.keep_awake = false;
        set_keep_awake(false);

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let out_path = p.join("verify_notch_v3_luxury.bmp");
            let px_bytes = (sheet_w * sheet_h * 4) as usize;
            let raw = unsafe { std::slice::from_raw_parts(sheet_bits as *const u8, px_bytes) };
            let mut bmp_file = Vec::with_capacity(54 + px_bytes);
            let file_sz = (54 + px_bytes) as u32;
            bmp_file.extend_from_slice(b"BM");
            bmp_file.extend_from_slice(&file_sz.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&54u32.to_le_bytes());
            bmp_file.extend_from_slice(&40u32.to_le_bytes());
            bmp_file.extend_from_slice(&sheet_w.to_le_bytes());
            bmp_file.extend_from_slice(&(-sheet_h).to_le_bytes());
            bmp_file.extend_from_slice(&1u16.to_le_bytes());
            bmp_file.extend_from_slice(&32u16.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&(px_bytes as u32).to_le_bytes());
            bmp_file.extend_from_slice(&[0u8; 16]);
            bmp_file.extend_from_slice(raw);
            let _ = std::fs::write(out_path, bmp_file);
        }

        // 2. Heavy 1,200-Frame Performance, Latency & Stability Stress Test across all 6 skins, 3 shapes, 4 tabs!
        // Uses single BindDC + tight dirty-rect clip (matching live render_and_present hot path!)
        let stress_dib = DibSurface::new(580, 304).expect("stress dib");
        let stress_bind = RECT { left: 0, top: 0, right: 580, bottom: 304 };
        unsafe {
            rt.BindDC(stress_dib.mem_dc, &stress_bind).expect("stress BindDC");
        }
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        // Pre-warm one-time HLSL DXBC compilation across the 8 Plus skins before timing steady-state 60 FPS frames
        // (in production, disk shader_cache/*.dxbc loads in ~1ms on repeat launch).
        for th in NotchTheme::PLUS_ALL {
            unsafe {
                rt.BeginDraw();
                draw_notch_shell(
                    &d2d, &rt,
                    D2D_RECT_F { left: 10.0, top: 8.0, right: 570.0, bottom: 232.0 },
                    32.0, false, 1.0, th, (240, 190, 100), &eng.snap.palette, false, 0.5, 0.4, false, false, false,
                );
                let _ = rt.EndDraw(None, None);
            }
        }
        let t_start = Instant::now();
        let frames = 1200usize;
        let mut t_shell_ns = 0u128;
        let mut t_content_ns = 0u128;
        let mut t_enddraw_ns = 0u128;
        let mut t_compact_ns = 0u128;
        let mut n_compact = 0usize;
        let mut t_expanded_ns = 0u128;
        let mut n_expanded = 0usize;
        let mut t_theme_ns = [0u128; NotchTheme::ALL.len()];
        for f in 0..frames {
            let theme_idx = f % NotchTheme::ALL.len();
            cfg.notch_theme = NotchTheme::ALL[theme_idx];
            cfg.notch_shape = NotchShape::ALL[(f / 6) % NotchShape::ALL.len()];
            eng.active_tab = NotchTab::ALL[(f / 18) % NotchTab::ALL.len()];
            // Realistic mix: 65% compact 60fps audio/idle, 25% expanded interactive, 10% slim lip
            let phase_m = f % 40;
            eng.expand_t = if phase_m < 10 { 1.0 } else { 0.0 };
            eng.slim_t = if phase_m >= 36 { 1.0 } else { 0.0 };
            eng.snap.clean_top_bar_on = (f / 40) % 2 == 0;
            let bands = [((f as f32 * 0.17).sin() * 0.5 + 0.5); 12];
            eng.push_bands_fast(bands, true);
            eng.aurora_phase += 0.04;
            let (pill_r, pill_rad, is_flush) = eng.compute_pill_rect(&cfg);
            assert!(pill_r.left.is_finite() && pill_r.right.is_finite() && pill_r.right > pill_r.left);
            assert!(pill_r.top.is_finite() && pill_r.bottom.is_finite() && pill_r.bottom > pill_r.top);
            let accent = resolve_notch_accent(&cfg, &eng.snap.palette, eng.cover_accent_rgb, true);
            let clip_f = D2D_RECT_F {
                left: (pill_r.left - 16.0).clamp(0.0, 580.0),
                top: (pill_r.top - 16.0).clamp(0.0, 304.0),
                right: (pill_r.right + 16.0).clamp(0.0, 580.0),
                bottom: (pill_r.bottom + 16.0).clamp(0.0, 304.0),
            };
            unsafe {
                let tf0 = Instant::now();
                rt.BeginDraw();
                rt.PushAxisAlignedClip(&clip_f, windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED);
                rt.Clear(Some(&rgba(0, 0, 0, 0.0)));
                let ts0 = Instant::now();
                let merged_now = eng.snap.clean_top_bar_on && is_flush && eng.expand_t < 0.06 && eng.slim_t <= 0.65;
                draw_notch_shell(
                    &d2d, &rt, pill_r, pill_rad, is_flush, 1.0, cfg.notch_theme, accent,
                    &eng.snap.palette, false, eng.aurora_phase, 0.5, false, eng.slim_t > 0.65 && eng.expand_t < 0.08, merged_now,
                );
                let ts1 = Instant::now();
                if eng.expand_t > 0.34 {
                    eng.draw_expanded_content(&rt, pill_r, 1.0, &cfg, accent, 1.0, false, false);
                } else if eng.slim_t < 0.65 {
                    eng.draw_compact_content(&rt, pill_r, 1.0, &cfg, accent, 1.0, false);
                }
                let tc1 = Instant::now();
                rt.PopAxisAlignedClip();
                rt.EndDraw(None, None).expect("stress EndDraw");
                let te1 = Instant::now();
                t_shell_ns += ts1.duration_since(ts0).as_nanos();
                t_content_ns += tc1.duration_since(ts1).as_nanos();
                t_enddraw_ns += te1.duration_since(tc1).as_nanos();
                let fns = te1.duration_since(tf0).as_nanos();
                t_theme_ns[theme_idx] += fns;
                if eng.expand_t > 0.34 {
                    t_expanded_ns += fns;
                    n_expanded += 1;
                } else {
                    t_compact_ns += fns;
                    n_compact += 1;
                }
            }
        }
        let elapsed_ms = t_start.elapsed().as_secs_f64() * 1000.0;
        let avg_ms = elapsed_ms / frames as f64;
        let per_theme = (frames / NotchTheme::ALL.len()).max(1) as f64;
        let theme_ms: Vec<String> = t_theme_ns
            .iter()
            .map(|&ns| format!("{:.2}", ns as f64 / 1e6 / per_theme))
            .collect();
        println!(
            "Dynamic Notch v3 heavy stress: {} frames in {:.1}ms (avg {:.3}ms/frame) | shell={:.2}ms content={:.2}ms enddraw={:.2}ms | compact={:.2}ms expanded={:.2}ms | themes=[{}]",
            frames,
            elapsed_ms,
            avg_ms,
            t_shell_ns as f64 / 1e6 / frames as f64,
            t_content_ns as f64 / 1e6 / frames as f64,
            t_enddraw_ns as f64 / 1e6 / frames as f64,
            t_compact_ns as f64 / 1e6 / n_compact.max(1) as f64,
            t_expanded_ns as f64 / 1e6 / n_expanded.max(1) as f64,
            theme_ms.join(","),
        );
        let max_avg_ms = if cfg!(debug_assertions) { 6.0 } else { 4.0 };
        assert!(
            avg_ms < max_avg_ms,
            "Dynamic Notch D2D render must stay comfortably under {:.1}ms/frame (got {:.3}ms/frame)",
            max_avg_ms,
            avg_ms
        );

        unsafe {
            let _ = SelectObject(mem_dc, old);
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            let _ = DeleteDC(mem_dc);
        }
    }

    #[test]
    fn notch_collapse_from_tools_leaves_zero_ghost_pixels_outside_pill() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.canvas_w = 580;
        eng.canvas_h = 304;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(580, 304);
        eng.dib_bound = false;
        eng.active_tab = NotchTab::Tools;
        eng.snap.pomo_rem_secs = 15 * 60;
        eng.snap.clip_items = vec!["40".to_string()];

        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_theme = NotchTheme::ObsidianStudio;
        cfg.notch_shape = NotchShape::FlushNotch;

        // Exercise exact live collapse sequence: Tools expanded -> shrinking -> compact -> slim lip
        let steps: &[(f32, f32)] = &[
            (1.0, 0.0),
            (0.85, 0.0),
            (0.62, 0.0),
            (0.54, 0.0),
            (0.45, 0.0),
            (0.35, 0.0),
            (0.20, 0.0),
            (0.05, 0.0),
            (0.0, 0.0),
            (0.0, 0.5),
            (0.0, 1.0),
            (0.0, 1.0), // steady-state slim lip frame
        ];
        for &(exp_t, slm_t) in steps {
            eng.expand_t = exp_t;
            eng.slim_t = slm_t;
            eng.render_and_present(&cfg);

            let dib = eng.dib.as_ref().expect("dib");
            let px = unsafe {
                std::slice::from_raw_parts(dib.bits as *const u8, (dib.w * dib.h * 4) as usize)
            };
            let safe_y_start = (eng.current_pill_rect.bottom.ceil() as i32 + 10).clamp(0, dib.h);
            let mut ghost_count = 0usize;
            for y in safe_y_start..dib.h {
                for x in 0..dib.w {
                    let a = px[((y * dib.w + x) * 4 + 3) as usize];
                    if a != 0 {
                        ghost_count += 1;
                    }
                }
            }
            assert_eq!(
                ghost_count, 0,
                "Ghost pixels ({}) leaked below pill_r.bottom={:.1} at expand_t={:.2}, slim_t={:.2}",
                ghost_count, eng.current_pill_rect.bottom, exp_t, slm_t
            );
        }
    }

    fn write_bgra_bmp(path: &std::path::Path, w: i32, h: i32, raw: &[u8]) {
        let px_bytes = (w * h * 4) as usize;
        let mut bmp = Vec::with_capacity(54 + px_bytes);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&((54 + px_bytes) as u32).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&w.to_le_bytes());
        bmp.extend_from_slice(&(-h).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&(px_bytes as u32).to_le_bytes());
        bmp.extend_from_slice(&[0u8; 16]);
        bmp.extend_from_slice(&raw[..px_bytes]);
        let _ = std::fs::write(path, bmp);
    }

    fn create_test_cover_bitmap(rt: &ID2D1DCRenderTarget) -> ID2D1Bitmap {
        let w = 64u32;
        let h = 64u32;
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                // Rich sunset-to-violet gradient album cover (premultiplied BGRA)
                let fx = x as f32 / (w - 1) as f32;
                let fy = y as f32 / (h - 1) as f32;
                let r = (242.0 * (1.0 - fy) + 88.0 * fy) as u8;
                let g = (138.0 * (1.0 - fx) + 64.0 * fx) as u8;
                let b = (92.0 * (1.0 - fy) + 215.0 * fy) as u8;
                px[off] = b;
                px[off + 1] = g;
                px[off + 2] = r;
                px[off + 3] = 255;
            }
        }
        let bprops = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as *const c_void), w * 4, &bprops)
                .expect("create_test_cover_bitmap")
        }
    }

    #[test]
    fn notch_v4_pro_visual_showcase_and_verification() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.ensure_text_formats(1.0);
        eng.canvas_w = 580;
        eng.canvas_h = 304;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(580, 304);
        eng.dib_bound = false;

        // Seed realistic live state (including real colorful album art bitmap!)
        let rt_init = eng.dc_rt.as_ref().expect("dc_rt").clone();
        eng.cover_bmp = Some(create_test_cover_bitmap(&rt_init));
        eng.cover_accent_rgb = (245, 166, 86);
        eng.snap.media.is_playing = true;
        eng.snap.media.title = "Midnight City".to_string();
        eng.snap.media.artist = "M83 · Hurry Up, We're Dreaming".to_string();
        eng.snap.timeline.can_seek = true;
        eng.snap.timeline.duration_secs = 243.0;
        eng.snap.timeline.position_secs = 74.0;
        eng.snap.cc.vol_pct = 68;
        eng.snap.cc.wifi_on = true;
        eng.snap.cc.bt_on = true;
        eng.snap.cc.audio_outputs = vec![
            crate::system_media::AudioOutputDevice { id: "d1".into(), name: "AirPods Pro".into(), is_default: true },
            crate::system_media::AudioOutputDevice { id: "d2".into(), name: "Speakers".into(), is_default: false },
        ];
        eng.snap.app_sessions = vec![
            PerAppAudioSession { pid: 101, name: "Spotify".into(), vol_pct: 82, muted: false, active_sound: true },
            PerAppAudioSession { pid: 102, name: "Discord".into(), vol_pct: 60, muted: false, active_sound: false },
            PerAppAudioSession { pid: 103, name: "Edge".into(), vol_pct: 45, muted: true, active_sound: false },
        ];
        eng.snap.weather_valid = true;
        eng.snap.weather_temp_c = 24.0;
        eng.snap.weather_cond = "Clear".to_string();
        eng.snap.weather_city = "Bengaluru".to_string();
        eng.snap.cpu_pct = 28.0;
        eng.snap.gpu_pct = 46.0;
        eng.snap.ram_pct = 51.0;
        eng.snap.temp_c = 56.0;
        eng.snap.net_down_mbps = 14.2;
        eng.snap.net_up_mbps = 2.6;
        eng.snap.pomo_rem_secs = 18 * 60 + 24;
        eng.snap.pomo_break = false;
        eng.calc_input = "245 * 18".to_string();
        eng.picked_swatches = vec![(245, 166, 66), (104, 212, 255), (255, 69, 58)];
        eng.smooth_bands = [0.42, 0.78, 0.91, 0.65, 0.54, 0.88, 0.72, 0.49, 0.61, 0.84, 0.55, 0.36];
        eng.snap.audio_active = true;
        eng.wave_amp = 1.0;
        eng.aurora_phase = 1.4;
        eng.lyrics_engine.seed_for_test(
            "M83 · Hurry Up, We're Dreaming",
            "Midnight City",
            "[01:08.00]Waiting in a car\n[01:12.00]Waiting for a ride in the dark\n[01:18.00]The night city grows\n[01:24.00]Look at the horizon glow\n",
        );
        eng.reminders.add_natural("20m Brew coffee").unwrap();

        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_live_lyrics = true;
        cfg.notch_progress_style = 0;

        let cols = 2i32;
        let rows = 4i32;
        let cell_w = 580i32;
        let cell_h = 304i32;
        let sheet_w = cols * cell_w;
        let sheet_h = rows * cell_h;
        let sheet_dib = DibSurface::new(sheet_w, sheet_h).expect("sheet dib");
        let rt = eng.dc_rt.as_ref().expect("dc_rt").clone();
        let d2d = eng.d2d.as_ref().expect("d2d").clone();

        // 8 panels exercising REAL `render_and_present` across ALL Batch 1 & Batch 2 Nano Banana designs!
        let panels: &[(&str, NotchTab, NotchTheme, NotchShape, u8)] = &[
            ("1. Obsidian Silk: Living Aurora Audio Backdrop + Play Disc", NotchTab::Media, NotchTheme::ObsidianStudio, NotchShape::FlushNotch, 0),
            ("2. Refractive Liquid Glass: Blurred Wallpaper + 3-Line Lyrics", NotchTab::Media, NotchTheme::LiquidGlass, NotchShape::FlushNotch, 1),
            ("3. Chroma Liquid Metal: Decoded Screen-QR (Emerald Check)", NotchTab::Shelf, NotchTheme::ChromaLiquidMetal, NotchShape::FloatingIsland, 2),
            ("4. Smart Clipboard Tray: All/Pinned/Links/Colors/Code", NotchTab::Shelf, NotchTheme::ObsidianStudio, NotchShape::FloatingIsland, 3),
            ("5. Sakura Rose Frost: Light Pearl Glass + Plum Typography", NotchTab::Media, NotchTheme::SakuraRoseFrost, NotchShape::FloatingIsland, 4),
            ("6. Tools: Focus Ring + Control Center Bento", NotchTab::Tools, NotchTheme::DotMatrix, NotchShape::FlushNotch, 5),
            ("7. Tools: Per-App Volume Mixer (Knobs + Switches)", NotchTab::Tools, NotchTheme::HorologyTitanium, NotchShape::FloatingIsland, 6),
            ("8. Resting Calico Pixel Pet + Obsidian Hardware Strip HUD", NotchTab::Media, NotchTheme::ObsidianStudio, NotchShape::FloatingIsland, 7),
        ];

        // Synthesize a realistic pastel-aurora refracted desktop backdrop for Panel 2 (Refractive Liquid Glass!)
        let refract_demo_bmp = {
            let (rw, rh) = (160u32, 84u32);
            let mut src = vec![0u8; (rw * rh * 4) as usize];
            for y in 0..rh {
                let fy = y as f32 / (rh - 1) as f32;
                for x in 0..rw {
                    let fx = x as f32 / (rw - 1) as f32;
                    let r = (128.0 + 110.0 * fx + 30.0 * (1.0 - fy)).clamp(0.0, 255.0) as u8;
                    let g = (145.0 + 75.0 * (1.0 - fx) + 25.0 * fy).clamp(0.0, 255.0) as u8;
                    let b = (225.0 - 45.0 * fx + 25.0 * (1.0 - fy)).clamp(0.0, 255.0) as u8;
                    let off = ((y * rw + x) * 4) as usize;
                    src[off] = b;
                    src[off + 1] = g;
                    src[off + 2] = r;
                    src[off + 3] = 255;
                }
            }
            let refracted = crate::notch_pro::apply_optical_glass_refraction_bgra(rw, rh, &src);
            crate::notch_utils::create_pbgra_d2d_bitmap(&rt_init, rw, rh, &refracted)
        };

        // Build a real QR bitmap preview for Panel 3 so the Decoded Screen-QR card renders a crisp scanned QR!
        let qr_demo_bmp = {
            let qm = crate::notch_utils::QrMatrix::encode_bytes(b"https://autumndeck.app").expect("qr");
            let side = 64u32;
            let mut px = vec![255u8; (side * side * 4) as usize];
            let quiet = 4i32;
            let span = (side as i32 - quiet * 2).max(1) as f32;
            for py in 0..side {
                for pxx in 0..side {
                    let gx = ((pxx as i32 - quiet) as f32 * qm.size as f32 / span).floor() as isize;
                    let gy = ((py as i32 - quiet) as f32 * qm.size as f32 / span).floor() as isize;
                    let dark = gx >= 0 && gy >= 0 && (gx as usize) < qm.size && (gy as usize) < qm.size && qm.get(gx as usize, gy as usize);
                    let off = ((py * side + pxx) * 4) as usize;
                    let v = if dark { 18u8 } else { 248u8 };
                    px[off] = v;
                    px[off + 1] = v;
                    px[off + 2] = v;
                    px[off + 3] = 255;
                }
            }
            crate::notch_utils::create_pbgra_d2d_bitmap(&rt_init, side, side, &px)
        };

        for (idx, &(title, tab, theme, shape, mode)) in panels.iter().enumerate() {
            cfg.notch_theme = theme;
            cfg.notch_shape = shape;
            cfg.notch_liquid_refraction = mode == 1;
            cfg.notch_pet_mode = if mode == 7 { 1 } else { 0 };
            cfg.notch_idle_mode = if mode == 7 { NotchIdleMode::MinimalBar } else { NotchIdleMode::SmartActivity };
            eng.active_tab = tab;
            eng.tab_slide_t = tab.idx() as f32;
            eng.lyrics_view = mode == 1;
            eng.tools_subview = if mode == 6 { ToolsSubView::Mixer } else { ToolsSubView::Controls };
            eng.snip_show_phone_qr = false;
            eng.shelf_filter = ShelfFilterTab::All;
            eng.hud_alert = None;
            eng.hud_t = 0.0;
            eng.sneak_t = 0.0;
            eng.slim_t = 0.0;
            eng.game_slim_strip_active = false;
            eng.snap.clean_top_bar_on = false;
            eng.snap.pomo_running = mode == 5;
            eng.snap.media.is_playing = mode != 7;
            eng.snap.audio_active = mode != 7;
            eng.snap.media.title = if mode == 4 { "Blossom Drift".to_string() } else { "Midnight City".to_string() };
            eng.snap.media.artist = if mode == 4 { "Yumi · Rose Quartz Sessions".to_string() } else { "M83 · Hurry Up, We're Dreaming".to_string() };
            eng.expand_t = if mode <= 6 { 1.0 } else { 0.0 };
            eng.expanded_target = mode <= 6;
            eng.refract_bmp = if mode == 1 { refract_demo_bmp.clone() } else { None };
            if let Some(mut s) = eng.snip_qr.take() { s.stop(); }
            eng.snip_preview_bmp = None;
            eng.shelf_items.clear();

            if mode == 2 {
                if let Some(mut srv) = SnipQrServer::start(vec![0x89, 0x50, 0x4E, 0x47], r"C:\Temp\snip.png".into(), 640, 360) {
                    srv.decoded_qr = Some("https://autumndeck.app".into());
                    srv.ocr_text = Some("AutumnDeck Notch — Ready".into());
                    eng.snip_qr = Some(srv);
                    eng.snip_preview_bmp = qr_demo_bmp.clone();
                }
            } else if mode == 3 {
                let mut pinned_clip = ShelfItem::from_text("https://autumndeck.app");
                pinned_clip.pinned = true;
                let color_clip = ShelfItem::from_text("#F5A642");
                let code_clip = ShelfItem::from_text("const spi = () => 42;");
                eng.shelf_items = vec![pinned_clip, color_clip, code_clip];
            }

            // Clear DIB with crisp dark slate backdrop, then call REAL `render_and_present`!
            eng.dib_bound = false;
            eng.render_and_present(&cfg);

            // Copy rendered 580x304 DIB over a dark slate cell backdrop + panel title caption
            let dib = eng.dib.as_ref().expect("dib");
            let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
            let col = (idx as i32) % cols;
            let row = (idx as i32) / cols;
            let dst_x = col * cell_w;
            let dst_y = row * cell_h;
            let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sheet_w * sheet_h * 4) as usize) };
            for y in 0..cell_h {
                for x in 0..cell_w {
                    let s_off = ((y * cell_w + x) * 4) as usize;
                    let d_off = (((dst_y + y) * sheet_w + (dst_x + x)) * 4) as usize;
                    let sa = src_px[s_off + 3] as u32;
                    let inv = 255 - sa;
                    // Composite premultiplied BGRA over crisp #181D29 slate background
                    dst_px[d_off] = (src_px[s_off] as u32 + (41 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 1] = (src_px[s_off + 1] as u32 + (29 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 2] = (src_px[s_off + 2] as u32 + (24 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 3] = 255;
                }
            }

            // On Panel 8, also render the Nano Banana Obsidian Hardware Strip (real CPU · GPU · Temp · RAM · Clock!)
            if mode == 7 {
                let sheet_bind = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
                unsafe {
                    rt.BindDC(sheet_dib.mem_dc, &sheet_bind).expect("sheet BindDC");
                    rt.BeginDraw();
                    let g_r = D2D_RECT_F {
                        left: dst_x as f32 + 104.0,
                        top: dst_y as f32 + 124.0,
                        right: dst_x as f32 + 476.0,
                        bottom: dst_y as f32 + 150.0,
                    };
                    eng.draw_game_slim_telemetry(&rt, g_r, 1.0, (245, 166, 86));
                    rt.EndDraw(None, None).expect("game hud EndDraw");
                }
            }

            // Caption footer on each cell
            let sheet_bind = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
            unsafe {
                rt.BindDC(sheet_dib.mem_dc, &sheet_bind).expect("sheet caption BindDC");
                rt.BeginDraw();
                if let (Some(ref tf), Ok(br_lbl)) = (&eng.tf_sub_sm, rt.CreateSolidColorBrush(&rgba(215, 224, 242, 0.92), None)) {
                    draw_d2d_text(
                        &rt,
                        title,
                        tf,
                        D2D_RECT_F {
                            left: dst_x as f32 + 16.0,
                            top: (dst_y + cell_h) as f32 - 30.0,
                            right: (dst_x + cell_w) as f32 - 16.0,
                            bottom: (dst_y + cell_h) as f32 - 8.0,
                        },
                        &br_lbl,
                    );
                }
                rt.EndDraw(None, None).expect("caption EndDraw");
            }
            if let Some(mut s) = eng.snip_qr.take() { s.stop(); }
        }

        // Also render a Clean Top Bar Merge showcase for ALL 8 skins!
        let tb_w = 560i32;
        let tb_h = 440i32;
        let tb_dib = DibSurface::new(tb_w, tb_h).expect("tb dib");
        let tb_bind = RECT { left: 0, top: 0, right: tb_w, bottom: tb_h };
        eng.snap.media.is_playing = true;
        eng.snap.clean_top_bar_on = true;
        unsafe {
            rt.BindDC(tb_dib.mem_dc, &tb_bind).expect("tb BindDC");
            rt.BeginDraw();
            rt.Clear(Some(&rgba(22, 28, 40, 1.0)));
            for (i, &theme) in NotchTheme::FREE_ALL.iter().enumerate() {
                let ry = 12.0 + i as f32 * 52.0;
                let bar_r = D2D_RECT_F { left: 16.0, top: ry, right: tb_w as f32 - 16.0, bottom: ry + 32.0 };
                if let Ok(br_bar) = rt.CreateSolidColorBrush(&rgba(88, 126, 134, 0.52), None) {
                    rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar_r, radiusX: 6.0, radiusY: 6.0 }, &br_bar);
                }
                cfg.notch_theme = theme;
                cfg.notch_shape = NotchShape::FlushNotch;
                let nr = D2D_RECT_F { left: 184.0, top: ry, right: 376.0, bottom: ry + 32.0 };
                let acc = resolve_notch_accent(&cfg, &eng.snap.palette, eng.cover_accent_rgb, true);
                draw_notch_shell(&d2d, &rt, nr, 12.0, true, 1.0, theme, acc, &eng.snap.palette, false, 1.2, 0.5, false, false, true);
                eng.draw_compact_content(&rt, nr, 1.0, &cfg, acc, 1.0, false);
                if let (Some(ref tf), Ok(br_lbl)) = (&eng.tf_micro, rt.CreateSolidColorBrush(&rgba(235, 240, 250, 0.92), None)) {
                    draw_d2d_text(&rt, theme.label(), tf, D2D_RECT_F { left: 26.0, top: ry, right: 170.0, bottom: ry + 32.0 }, &br_lbl);
                }
            }
            rt.EndDraw(None, None).expect("tb EndDraw");
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let raw_sheet = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, (sheet_w * sheet_h * 4) as usize) };
            write_bgra_bmp(&p.join("verify_notch_v4_pro.bmp"), sheet_w, sheet_h, raw_sheet);
            let raw_tb = unsafe { std::slice::from_raw_parts(tb_dib.bits as *const u8, (tb_w * tb_h * 4) as usize) };
            write_bgra_bmp(&p.join("verify_notch_topbar_merge.bmp"), tb_w, tb_h, raw_tb);
        }
    }

    #[test]
    fn notch_live_interactions_click_hover_drag_calc_lyrics_ocr_work() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.ensure_text_formats(1.0);
        eng.canvas_w = 580;
        eng.canvas_h = 304;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(580, 304);
        eng.dib_bound = false;

        let rt = eng.dc_rt.as_ref().expect("rt").clone();
        eng.cover_bmp = Some(create_test_cover_bitmap(&rt));
        eng.snap.media.is_playing = true;
        eng.snap.media.title = "Midnight City".into();
        eng.snap.media.artist = "M83".into();
        eng.snap.timeline.can_seek = true;
        eng.snap.timeline.duration_secs = 240.0;
        eng.snap.timeline.position_secs = 74.0;
        eng.snap.cc.vol_pct = 50;
        eng.lyrics_engine.seed_for_test("M83", "Midnight City", "[01:12.00]Waiting for a ride in the dark\n");

        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_hover_expand = true;
        cfg.notch_live_lyrics = true;

        // 1. Hover-expand race: clicking pill while opening (expand_t < 0.35 && expanded_target == true) MUST stay open!
        eng.expanded_target = true;
        eng.expand_t = 0.18;
        eng.render_and_present(&cfg);
        let cx = (eng.current_pill_rect.left + eng.current_pill_rect.right) * 0.5;
        let cy = (eng.current_pill_rect.top + eng.current_pill_rect.bottom) * 0.5;
        let _ = eng.handle_lbutton_down(cx, cy);
        let _ = eng.handle_lbutton_up(cx, cy, &cfg);
        assert!(eng.expanded_target, "Clicking pill mid-hover-expand must never slam it shut!");

        // 2. Full Media Expanded: Lyrics View MUST hide Hero Album Art (no overlap!)
        eng.expand_t = 1.0;
        eng.expanded_target = true;
        eng.active_tab = NotchTab::Media;
        eng.lyrics_view = false;
        eng.render_and_present(&cfg);
        assert!(eng.find_hit_rect(NotchHit::FocusMediaArt).is_some(), "Normal Media view shows album art");
        let lyr_btn = eng.find_hit_rect(NotchHit::MediaLyricsToggle).expect("Lyrics toggle pill must exist");
        let lx = (lyr_btn.left + lyr_btn.right) * 0.5;
        let ly = (lyr_btn.top + lyr_btn.bottom) * 0.5;
        let _ = eng.handle_lbutton_down(lx, ly);
        let _ = eng.handle_lbutton_up(lx, ly, &cfg);
        assert!(eng.lyrics_view, "Clicking Lyrics toggle enables lyrics view");
        eng.render_and_present(&cfg);
        assert!(eng.find_hit_rect(NotchHit::FocusMediaArt).is_none(), "Lyrics view must NOT paint Hero Album Art on top!");
        eng.lyrics_view = false;
        eng.render_and_present(&cfg);

        // 3. Spring-drift click recovery: mousedown on Body + mouseup on MediaPlayPause still triggers MediaPlayPause!
        let pp_r = eng.find_hit_rect(NotchHit::MediaPlayPause).expect("PlayPause hit rect");
        let ppx = (pp_r.left + pp_r.right) * 0.5;
        let ppy = (pp_r.top + pp_r.bottom) * 0.5;
        eng.pressed_hit = NotchHit::Body;
        let act = eng.handle_lbutton_up(ppx, ppy, &cfg);
        assert!(matches!(act, NotchAction::SendCc(CcAction::MediaPlayPause)));

        // 4. Slider drag + WM_CAPTURECHANGED cleanup
        let vs_r = eng.find_hit_rect(NotchHit::VolSlider).expect("VolSlider hit rect");
        let act_v = eng.handle_lbutton_down(vs_r.left + (vs_r.right - vs_r.left) * 0.8, (vs_r.top + vs_r.bottom) * 0.5);
        assert!(eng.dragging_volume);
        assert!(matches!(act_v, NotchAction::SendCc(CcAction::SetVolume(v)) if v >= 75 && v <= 85));
        eng.handle_capture_changed();
        assert!(!eng.dragging_volume && !eng.dragging_seek && eng.dragging_app_vol.is_none());

        // 5. Tools Tab: WM_MOUSEACTIVATE returns MA_NOACTIVATE for normal clicks, MA_ACTIVATE ONLY for CalcInput!
        eng.active_tab = NotchTab::Tools;
        eng.render_and_present(&cfg);
        let tab_r = eng.find_hit_rect(NotchHit::Tab(NotchTab::Media)).expect("Media tab rect");
        assert_eq!(
            eng.handle_mouse_activate_at((tab_r.left + tab_r.right) * 0.5, (tab_r.top + tab_r.bottom) * 0.5),
            LRESULT(3),
            "Normal Notch clicks must return MA_NOACTIVATE"
        );
        let calc_r = eng.find_hit_rect(NotchHit::CalcInput).expect("CalcInput hit rect");
        assert_eq!(
            eng.handle_mouse_activate_at((calc_r.left + calc_r.right) * 0.5, (calc_r.top + calc_r.bottom) * 0.5),
            LRESULT(1),
            "Clicking CalcInput must return MA_ACTIVATE on first click!"
        );
        assert!(eng.calc_focused);
        for ch in "245*18".chars() {
            eng.handle_char(ch as u32);
        }
        assert_eq!(eval_quick_calc(&eng.calc_input).as_deref(), Some("4410"));
        eng.handle_keydown(0x0D); // Enter copies result
        assert!(eng.calc_copied_at.is_some());
        eng.calc_input.clear();
        for ch in "20m tea".chars() {
            eng.handle_char(ch as u32);
        }
        eng.handle_keydown(0x0D); // Enter creates natural reminder
        assert!(eng.calc_input.is_empty());
        assert_eq!(eng.reminders.items.len(), 1);
        eng.handle_keydown(0x1B); // Esc blurs calc input
        assert!(!eng.calc_focused);

        // 6. Idle Media Home -> clicking Phone QR Drop switches active_tab to Shelf and starts server!
        eng.snap.media.is_playing = false;
        eng.snap.audio_active = false;
        eng.snap.media.title.clear();
        eng.snap.media.artist.clear();
        eng.active_tab = NotchTab::Media;
        eng.render_and_present(&cfg);
        let qr_r = eng.find_hit_rect(NotchHit::ShelfPhoneQrToggle).expect("Idle Home Phone QR Drop pill");
        let qx = (qr_r.left + qr_r.right) * 0.5;
        let qy = (qr_r.top + qr_r.bottom) * 0.5;
        let _ = eng.handle_lbutton_down(qx, qy);
        let _ = eng.handle_lbutton_up(qx, qy, &cfg);
        assert_eq!(eng.active_tab, NotchTab::Shelf, "Phone QR Drop from Idle Home must jump to Shelf tab!");
        assert!(eng.phone_drop.is_some());
        if let Some(mut srv) = eng.phone_drop.take() {
            srv.stop();
        }

        // 6b. Reminder HUD Alert: hides satellite bubble + Snooze 5m snoozes & closes HUD cleanly!
        eng.snap.media.title = "Midnight City".into();
        eng.snap.media.artist = "M83".into();
        eng.snap.media.is_playing = true;
        eng.snap.audio_active = true;
        eng.snap.pomo_running = true;
        eng.expand_t = 0.0;
        eng.expanded_target = false;
        eng.hud_t = 1.0;
        eng.hud_alert = Some(NotchHudAlert {
            kind: NotchHudKind::Reminder,
            label: "Reminder".into(),
            value_text: "Brew tea".into(),
            progress: None,
            accent_rgb: (255, 196, 86),
            expires_at: Instant::now() + Duration::from_secs(10),
        });
        eng.render_and_present(&cfg);
        assert!(eng.live_bubble_rect.is_none(), "HUD Alert must not render stray satellite bubble beside it!");
        let snz_r = eng.find_hit_rect(NotchHit::HudActionPrimary).expect("Reminder HUD Snooze 5m pill");
        let _ = eng.handle_lbutton_down((snz_r.left + snz_r.right) * 0.5, (snz_r.top + snz_r.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((snz_r.left + snz_r.right) * 0.5, (snz_r.top + snz_r.bottom) * 0.5, &cfg);
        assert!(eng.hud_alert.is_none(), "Clicking Snooze 5m must dismiss HUD cleanly");
        eng.hud_t = 0.0;

        // 7. Live Satellite Bubble: present when Media + Pomodoro both run, inside nchittest, jumps to Tools on click!
        eng.snap.media.is_playing = true;
        eng.snap.audio_active = true;
        eng.snap.pomo_running = true;
        eng.snap.pomo_rem_secs = 600;
        eng.snap.pomo_break = false;
        eng.expand_t = 0.0;
        eng.expanded_target = false;
        eng.active_tab = NotchTab::Media;
        eng.window_shown = true;
        eng.render_and_present(&cfg);
        let br = eng.live_bubble_rect.expect("Satellite bubble must render when 2+ live activities run");
        let bx = (br.left + br.right) * 0.5;
        let by = (br.top + br.bottom) * 0.5;
        assert_eq!(eng.handle_nchittest(bx as i32, by as i32), LRESULT(1), "Satellite bubble must be hittable!");
        let _ = eng.handle_lbutton_down(bx, by);
        let _ = eng.handle_lbutton_up(bx, by, &cfg);
        assert!(eng.expanded_target);
        assert_eq!(eng.active_tab, NotchTab::Tools);

        // 8. True Rounded Album Art Corners Verification: outer corner pixel (0,0) stays untouched (transparent)!
        let art_dib = DibSurface::new(48, 48).expect("art dib");
        let art_bind = RECT { left: 0, top: 0, right: 48, bottom: 48 };
        unsafe {
            rt.BindDC(art_dib.mem_dc, &art_bind).expect("art BindDC");
            rt.BeginDraw();
            rt.Clear(Some(&rgba(0, 0, 0, 0.0)));
            draw_album_art_thumb(
                &rt,
                eng.cover_bmp.as_ref(),
                D2D_RECT_F { left: 0.0, top: 0.0, right: 48.0, bottom: 48.0 },
                12.0,
                (245, 166, 86),
                1.0,
                0.0,
            );
            rt.EndDraw(None, None).expect("art EndDraw");
        }
        let art_px = unsafe { std::slice::from_raw_parts(art_dib.bits as *const u8, 48 * 48 * 4) };
        assert_eq!(art_px[3], 0, "Real album art corner (0,0) must be rounded (transparent), not a sharp square!");
        let center_off = (24 * 48 + 24) * 4;
        assert!(art_px[center_off + 3] > 240, "Real album art center must be opaque!");

        // 9. Screen-QR Decoded Card -> Copy -> Toggle Share to Phone -> Close QR!
        eng.expand_t = 1.0;
        eng.expanded_target = true;
        eng.active_tab = NotchTab::Shelf;
        eng.snip_show_phone_qr = false;
        let mut demo_srv = SnipQrServer::start(vec![0x89, 0x50, 0x4E, 0x47], r"C:\Temp\qr_snip.png".into(), 220, 220)
            .expect("start demo SnipQrServer");
        demo_srv.decoded_qr = Some("https://autumndeck.app".into());
        eng.snip_qr = Some(demo_srv);
        eng.render_and_present(&cfg);
        assert!(eng.find_hit_rect(NotchHit::SnipDecodedOpen).is_some(), "Decoded QR card must expose Open Link button");
        let copy_r = eng.find_hit_rect(NotchHit::SnipDecodedCopy).expect("Decoded QR Copy pill");
        let _ = eng.handle_lbutton_down((copy_r.left + copy_r.right) * 0.5, (copy_r.top + copy_r.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((copy_r.left + copy_r.right) * 0.5, (copy_r.top + copy_r.bottom) * 0.5, &cfg);
        assert!(eng.qr_copied_at.is_some(), "Clicking Copy on decoded QR must set qr_copied_at feedback");

        let tog_r = eng.find_hit_rect(NotchHit::SnipTogglePhoneQr).expect("Share to Phone toggle");
        let _ = eng.handle_lbutton_down((tog_r.left + tog_r.right) * 0.5, (tog_r.top + tog_r.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((tog_r.left + tog_r.right) * 0.5, (tog_r.top + tog_r.bottom) * 0.5, &cfg);
        assert!(eng.snip_show_phone_qr, "Share to Phone toggle must switch to LAN QR view");
        eng.render_and_present(&cfg);
        let cls_r = eng.find_hit_rect(NotchHit::SnipQrClose).expect("Close QR button");
        let _ = eng.handle_lbutton_down((cls_r.left + cls_r.right) * 0.5, (cls_r.top + cls_r.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((cls_r.left + cls_r.right) * 0.5, (cls_r.top + cls_r.bottom) * 0.5, &cfg);
        assert!(eng.snip_qr.is_none(), "Close QR must stop and clear SnipQrServer cleanly without blocking");

        // 10. Tools Bento (Control Center) <-> Per-App Volume Mixer toggle!
        eng.active_tab = NotchTab::Tools;
        eng.tools_subview = ToolsSubView::Controls;
        eng.snap.app_sessions = vec![
            PerAppAudioSession { pid: 201, name: "Spotify".into(), vol_pct: 80, muted: false, active_sound: true },
            PerAppAudioSession { pid: 202, name: "Edge".into(), vol_pct: 55, muted: false, active_sound: false },
        ];
        eng.render_and_present(&cfg);
        assert!(eng.find_hit_rect(NotchHit::VolSlider).is_some(), "Tools Control Center must render thick Volume pill");
        assert!(eng.find_hit_rect(NotchHit::QuickWifi).is_some(), "Tools Control Center must render Wi-Fi tile");
        assert!(eng.find_hit_rect(NotchHit::ToolSnipQr).is_some(), "Tools Control Center must render Scan QR capsule");
        let mix_r = eng.find_hit_rect(NotchHit::ToolsToggleMixer).expect("Tools Mixer toggle pill");
        let _ = eng.handle_lbutton_down((mix_r.left + mix_r.right) * 0.5, (mix_r.top + mix_r.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((mix_r.left + mix_r.right) * 0.5, (mix_r.top + mix_r.bottom) * 0.5, &cfg);
        assert_eq!(eng.tools_subview, ToolsSubView::Mixer, "Clicking Mixer toggle must switch right Bento card to Per-App Mixer");
        eng.render_and_present(&cfg);
        assert!(eng.find_hit_rect(NotchHit::AppVolSlider(0)).is_some(), "Per-App Mixer must expose app volume slider");
        assert!(eng.find_hit_rect(NotchHit::QuickNight).is_some(), "Per-App Mixer must expose Night Light switch");

        // 11. Zero-Freeze Tick Watchdog (`is_tick_stale`) verification!
        eng.window_shown = true;
        eng.last_tick = Instant::now();
        assert!(!eng.is_tick_stale(&cfg), "Fresh tick must not be flagged stale");
        eng.last_tick = Instant::now() - Duration::from_millis(500);
        assert!(eng.is_tick_stale(&cfg), "Stale tick (>350ms) must trigger main.rs watchdog auto-recovery");

        // 12. At Rest: Smart / Clock / Minimal MUST obey selection even with parked Drop Shelf items & Clean Top Bar ON!
        eng.expand_t = 0.0;
        eng.expanded_target = false;
        eng.snap.media.is_playing = false;
        eng.snap.audio_active = false;
        eng.snap.pomo_running = false;
        eng.shelf_items = vec![ShelfItem::from_text("https://autumndeck.app")];
        eng.shelf_flash_until = None; // After 3s flash expires, parked items must NEVER hijack At Rest!
        eng.snap.weather_valid = true;
        eng.snap.weather_temp_c = 24.0;
        eng.snap.clean_top_bar_on = true;
        cfg.notch_idle_mode = NotchIdleMode::MinimalBar;
        let (r_min, _, _) = eng.compute_pill_rect(&cfg);
        cfg.notch_idle_mode = NotchIdleMode::ClockAndVitals;
        let (r_clk, _, _) = eng.compute_pill_rect(&cfg);
        assert!(
            (r_clk.right - r_clk.left) > (r_min.right - r_min.left) + 20.0,
            "At Rest Clock must visibly expand beyond Minimal even when Clean Top Bar is ON and Shelf has parked items!"
        );
        eng.render_and_present(&cfg);

        // 13. 0ms WASAPI Live Volume + Smooth 60 FPS HUD Progress Glide!
        eng.hud_baseline_inited = true;
        eng.prev_vol = Some(40);
        eng.snap.cc.vol_pct = 40;
        eng.hud_alert = None;
        eng.hud_progress_inited = false;
        cfg.notch_show_hud_alerts = true;
        eng.push_live_volume_fast(84, false, 7, &cfg);
        assert_eq!(eng.snap.cc.vol_pct, 84);
        assert_eq!(eng.hud_alert.as_ref().map(|a| a.kind), Some(NotchHudKind::Volume));
        assert!(
            (eng.hud_progress_display - 0.40).abs() < 0.05,
            "Smooth HUD volume bar should start near previous 40% before gliding to 84%"
        );
        assert!(eng.step_hud_progress_smooth(0.016));
        assert!(
            eng.hud_progress_display > 0.48 && eng.hud_progress_display < 0.84,
            "HUD volume bar must glide smoothly toward 84% on 60fps tick (got {:.3})",
            eng.hud_progress_display
        );
        for _ in 0..20 {
            eng.step_hud_progress_smooth(0.016);
        }
        assert!(
            (eng.hud_progress_display - 0.84).abs() < 0.01,
            "HUD volume bar must converge cleanly to 84% (got {:.3})",
            eng.hud_progress_display
        );

        // 14. Batch 2 Smart Clipboard Categorized Tray: auto-classify Color/Link/Code, Pin, Filter & Pinned-Safe Clear!
        eng.expand_t = 1.0;
        eng.expanded_target = true;
        eng.active_tab = NotchTab::Shelf;
        eng.shelf_filter = ShelfFilterTab::All;
        eng.shelf_items = vec![
            ShelfItem::from_text("#F5A642"),
            ShelfItem::from_text("https://autumndeck.app"),
            ShelfItem::from_text("const x = () => 42;"),
        ];
        assert_eq!(eng.shelf_items[0].category, ShelfClipCategory::Color);
        assert_eq!(eng.shelf_items[0].color_rgb, Some((0xF5, 0xA6, 0x42)));
        assert_eq!(eng.shelf_items[1].category, ShelfClipCategory::Link);
        assert_eq!(eng.shelf_items[2].category, ShelfClipCategory::Code);
        eng.render_and_present(&cfg);
        let pin0 = eng.find_hit_rect(NotchHit::ShelfPin(0)).expect("Pin button on card 0");
        let _ = eng.handle_lbutton_down((pin0.left + pin0.right) * 0.5, (pin0.top + pin0.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((pin0.left + pin0.right) * 0.5, (pin0.top + pin0.bottom) * 0.5, &cfg);
        assert!(eng.shelf_items[0].pinned, "Clicking ShelfPin must pin item #0");
        let col_tab = eng.find_hit_rect(NotchHit::ShelfFilter(ShelfFilterTab::Colors)).expect("Colors category tab");
        let _ = eng.handle_lbutton_down((col_tab.left + col_tab.right) * 0.5, (col_tab.top + col_tab.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((col_tab.left + col_tab.right) * 0.5, (col_tab.top + col_tab.bottom) * 0.5, &cfg);
        assert_eq!(eng.shelf_filter, ShelfFilterTab::Colors);
        eng.render_and_present(&cfg);
        assert!(eng.find_hit_rect(NotchHit::ShelfItem(0)).is_some());
        assert!(eng.find_hit_rect(NotchHit::ShelfItem(1)).is_none(), "Colors filter must hide non-color items");
        let clr_btn = eng.find_hit_rect(NotchHit::ShelfClearAll).expect("Clear All button");
        let _ = eng.handle_lbutton_down((clr_btn.left + clr_btn.right) * 0.5, (clr_btn.top + clr_btn.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((clr_btn.left + clr_btn.right) * 0.5, (clr_btn.top + clr_btn.bottom) * 0.5, &cfg);
        assert_eq!(eng.shelf_items.len(), 1, "First Clear All must keep pinned items safe!");
        assert!(eng.shelf_items[0].pinned);

        // 15. Batch 2 New Luxury Skins & Resting Pixel Pet render cleanly!
        assert_eq!(NotchTheme::ALL.len(), 15);
        assert_eq!(NotchTheme::FREE_ALL.len(), 8);
        assert_eq!(NotchTheme::PLUS_ALL.len(), 7);
        assert!(NotchTheme::SakuraRoseFrost.is_light_surface());
        assert!(!NotchTheme::ChromaLiquidMetal.is_light_surface());
        cfg.notch_theme = NotchTheme::SakuraRoseFrost;
        cfg.notch_pet_mode = 1;
        eng.expand_t = 0.0;
        eng.expanded_target = false;
        eng.snap.clean_top_bar_on = false;
        eng.render_and_present(&cfg);

        // 16. Batch 3 Creator Suite: Studio Bento -> Edge Light warmth/width, Teleprompter Play/WPM/Share-Safe, Live REC compact Stop!
        cfg.notch_theme = NotchTheme::ObsidianStudio;
        cfg.notch_pet_mode = 0;
        eng.expand_t = 1.0;
        eng.expanded_target = true;
        eng.active_tab = NotchTab::Tools;
        eng.tools_subview = ToolsSubView::Studio;
        eng.render_and_present(&cfg);
        assert!(eng.find_hit_rect(NotchHit::CreatorEdgeLightToggle).is_some(), "Studio Bento must render Edge Light toggle");
        assert!(eng.find_hit_rect(NotchHit::CreatorRecFull).is_some(), "Studio Bento must render Rec Full");
        assert!(eng.find_hit_rect(NotchHit::CreatorRecArea).is_some(), "Studio Bento must render Rec Area");
        assert!(eng.find_hit_rect(NotchHit::CreatorPrivacyCloak).is_some(), "Studio Bento must render Privacy Cloak");
        let warm_r = eng.find_hit_rect(NotchHit::CreatorEdgeLightTemp(80)).expect("Warm chip");
        let _ = eng.handle_lbutton_down((warm_r.left + warm_r.right) * 0.5, (warm_r.top + warm_r.bottom) * 0.5);
        let act_w = eng.handle_lbutton_up((warm_r.left + warm_r.right) * 0.5, (warm_r.top + warm_r.bottom) * 0.5, &cfg);
        assert!(matches!(act_w, NotchAction::UpdateCreatorConfig { edge_light_warmth: Some(80), .. }));

        let tp_r = eng.find_hit_rect(NotchHit::CreatorTeleprompterOpen).expect("Teleprompter card");
        let _ = eng.handle_lbutton_down((tp_r.left + tp_r.right) * 0.5, (tp_r.top + tp_r.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((tp_r.left + tp_r.right) * 0.5, (tp_r.top + tp_r.bottom) * 0.5, &cfg);
        assert_eq!(eng.tools_subview, ToolsSubView::Teleprompter);
        eng.render_and_present(&cfg);
        let play_r = eng.find_hit_rect(NotchHit::CreatorTeleprompterPlayPause).expect("Teleprompter play button");
        let _ = eng.handle_lbutton_down((play_r.left + play_r.right) * 0.5, (play_r.top + play_r.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((play_r.left + play_r.right) * 0.5, (play_r.top + play_r.bottom) * 0.5, &cfg);
        assert!(eng.teleprompter.playing, "Teleprompter play button must start scrolling");
        let wpm_r = eng.find_hit_rect(NotchHit::CreatorTeleprompterWpm(20)).expect("Teleprompter WPM+");
        let _ = eng.handle_lbutton_down((wpm_r.left + wpm_r.right) * 0.5, (wpm_r.top + wpm_r.bottom) * 0.5);
        let act_wpm = eng.handle_lbutton_up((wpm_r.left + wpm_r.right) * 0.5, (wpm_r.top + wpm_r.bottom) * 0.5, &cfg);
        assert!(matches!(act_wpm, NotchAction::UpdateCreatorConfig { teleprompter_wpm: Some(160), .. }));

        // Live Screen Recorder Compact Pill (`● REC 01:24 ||| [■]`) clickable Stop!
        eng.expand_t = 0.0;
        eng.expanded_target = false;
        eng.recorder.seed_recording_for_test(84);
        eng.render_and_present(&cfg);
        let stop_r = eng.find_hit_rect(NotchHit::CreatorRecStop).expect("Compact REC pill must expose Stop button");
        let _ = eng.handle_lbutton_down((stop_r.left + stop_r.right) * 0.5, (stop_r.top + stop_r.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((stop_r.left + stop_r.right) * 0.5, (stop_r.top + stop_r.bottom) * 0.5, &cfg);
        assert!(!eng.recorder.is_recording(), "Clicking Stop square on compact REC pill must stop recording");

        // 17. Batch 4 Live Feeds & Smart Rules: Notices Dismiss, AI Agents Focus CTA, Night Light Guard Turn Off!
        eng.recorder = NativeMp4Recorder::new();
        eng.expand_t = 1.0;
        eng.expanded_target = true;
        eng.active_tab = NotchTab::Calendar;
        eng.cal_subview = CalSubView::Overview;
        eng.notice_mirror.push_synthetic("Discord", "Alex Chen", "Ready to review shaders?");
        eng.render_and_present(&cfg);
        let n_tab = eng.find_hit_rect(NotchHit::CalSetView(CalSubView::Notices)).expect("Notices sub-tab");
        let _ = eng.handle_lbutton_down((n_tab.left + n_tab.right) * 0.5, (n_tab.top + n_tab.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((n_tab.left + n_tab.right) * 0.5, (n_tab.top + n_tab.bottom) * 0.5, &cfg);
        assert_eq!(eng.cal_subview, CalSubView::Notices);
        eng.render_and_present(&cfg);
        let dis_btn = eng.find_hit_rect(NotchHit::NoticeDismiss(0)).expect("Notice dismiss button");
        let _ = eng.handle_lbutton_down((dis_btn.left + dis_btn.right) * 0.5, (dis_btn.top + dis_btn.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((dis_btn.left + dis_btn.right) * 0.5, (dis_btn.top + dis_btn.bottom) * 0.5, &cfg);
        assert!(eng.notice_mirror.items.is_empty(), "Dismiss must remove mirrored notice immediately");

        // Night Light Guard HUD -> clicking `Turn Off` emits `CcAction::ToggleNightLight`!
        eng.expand_t = 0.0;
        eng.expanded_target = false;
        eng.hud_t = 1.0;
        eng.trigger_hud(NotchHudAlert {
            kind: NotchHudKind::NightLightGuard,
            label: "Night Light On in Photoshop".into(),
            value_text: "Photoshop".into(),
            progress: None,
            accent_rgb: (248, 174, 68),
            expires_at: Instant::now() + Duration::from_secs(10),
        });
        eng.render_and_present(&cfg);
        let off_btn = eng.find_hit_rect(NotchHit::HudActionPrimary).expect("Night Light Turn Off button");
        let _ = eng.handle_lbutton_down((off_btn.left + off_btn.right) * 0.5, (off_btn.top + off_btn.bottom) * 0.5);
        let nl_act = eng.handle_lbutton_up((off_btn.left + off_btn.right) * 0.5, (off_btn.top + off_btn.bottom) * 0.5, &cfg);
        assert!(matches!(nl_act, NotchAction::SendCc(CcAction::ToggleNightLight)));

        // 18. Regression: Clean Top Bar + FlushNotch + SakuraRoseFrost AI Agent HUD must detach & drop BELOW
        // the Clean Top Bar, collapse an already-expanded Notch on Test Event, and survive `notch_show_hud_alerts=false`.
        cfg.notch_theme = NotchTheme::SakuraRoseFrost;
        cfg.notch_shape = NotchShape::FlushNotch;
        cfg.top_bar_height_px = 30;
        cfg.notch_show_hud_alerts = false;
        eng.snap.clean_top_bar_on = true;
        eng.snap.clean_top_bar_floating = false;
        eng.expanded_target = true;
        eng.pinned_open = true;
        eng.expand_t = 0.0;
        eng.trigger_test_agent_event();
        assert!(!eng.expanded_target && !eng.pinned_open, "Test Event must collapse expanded Notch so HUD pops up");
        eng.push_snapshot(eng.snap.clone(), &cfg);
        assert_eq!(
            eng.hud_alert.as_ref().map(|a| a.kind),
            Some(NotchHudKind::AgentGate),
            "Interactive AgentGate HUD must stay alive even when hardware System HUD Alerts toggle is OFF"
        );
        eng.hud_t = 1.0;
        let (hud_r, _, hud_flush) = eng.compute_pill_rect(&cfg);
        assert!(!hud_flush, "AgentGate HUD must detach into a rounded toast capsule below Clean Top Bar");
        assert!(
            hud_r.top >= 34.0,
            "AgentGate HUD must clear the 30px Clean Top Bar completely (got top={})",
            hud_r.top
        );
        eng.render_and_present(&cfg);
        let allow_r = eng.find_hit_rect(NotchHit::AgentGateAllow).expect("Allow CTA must be clickable");
        assert!(eng.find_hit_rect(NotchHit::AgentGateDeny).is_some(), "Deny CTA must be clickable");
        assert!(eng.find_hit_rect(NotchHit::AgentGateFocus).is_some(), "Focus CTA must be clickable");
        let ax = (allow_r.left + allow_r.right) * 0.5;
        let ay = (allow_r.top + allow_r.bottom) * 0.5;
        let _ = eng.handle_lbutton_down(ax, ay);
        let _ = eng.handle_lbutton_up(ax, ay, &cfg);
        assert!(eng.pending_agent_gate.is_none(), "Clicking Allow must resolve pending gate");
        assert!(eng.agent_session.is_some(), "Active AI agent session must remain live on compact pill after Allow");
    }

    #[test]
    fn notch_batch4_live_feeds_visual_showcase() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;

        let cell_w = 580i32;
        let cell_h = 304i32;
        eng.canvas_w = cell_w;
        eng.canvas_h = cell_h;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(cell_w, cell_h);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();

        let sheet_w = cell_w * 2;
        let sheet_h = cell_h * 2;
        let sheet_dib = DibSurface::new(sheet_w, sheet_h).expect("sheet dib");
        let rt = eng.dc_rt.as_ref().expect("dc_rt").clone();

        let panels: &[(&str, NotchTheme, NotchShape, u8)] = &[
            ("1. Code Island Gate (Sakura Frost Expanded Allow / Deny / Focus)", NotchTheme::SakuraRoseFrost, NotchShape::FlushNotch, 0),
            ("2. Code Island Live Dashboard (Dark Chroma + Active Session)", NotchTheme::ChromaLiquidMetal, NotchShape::FloatingIsland, 1),
            ("3. Detached AgentGate + AgentEvent Status Capsule (Light) + Compact Live Pill", NotchTheme::SakuraRoseFrost, NotchShape::FloatingIsland, 2),
            ("4. AI Agents Clean 2x2 Toggle Switch Grid (Sakura Frost)", NotchTheme::SakuraRoseFrost, NotchShape::FlushNotch, 3),
        ];

        for (idx, &(title, theme, shape, mode)) in panels.iter().enumerate() {
            cfg.notch_theme = theme;
            cfg.notch_shape = shape;
            eng.active_tab = NotchTab::Calendar;
            eng.tab_slide_t = NotchTab::Calendar.idx() as f32;
            eng.hud_alert = None;
            eng.hud_t = 0.0;
            eng.sneak_t = 0.0;
            eng.slim_t = 0.0;
            eng.snap.clean_top_bar_on = false;
            eng.snap.media.is_playing = false;
            eng.render_watcher.active = None;
            eng.notice_mirror = NotificationMirrorEngine::new();
            eng.agent_events.clear();
            eng.agent_session = None;
            eng.pending_agent_gate = None;

            match mode {
                0 => {
                    eng.cal_subview = CalSubView::Agents;
                    eng.pending_agent_gate = Some(PendingAgentGate::synthetic(
                        "Antigravity",
                        "TaskbarHider",
                        "run_command",
                        "cargo test --offline --bin AutumnDeck",
                        "Antigravity",
                    ));
                    eng.expand_t = 1.0;
                    eng.expanded_target = true;
                }
                1 => {
                    eng.cal_subview = CalSubView::Agents;
                    eng.agent_session = Some(AgentLiveSession {
                        agent: "Antigravity".into(),
                        project: "TaskbarHider".into(),
                        activity: "cargo test --offline".into(),
                        window_hint: "Antigravity".into(),
                        started_at: Instant::now() - Duration::from_secs(24),
                        last_update: Instant::now(),
                    });
                    eng.agent_events = vec![AgentFeedEvent {
                        agent: "Claude Code".into(),
                        status: AgentStatusKind::Done,
                        message: "TaskbarHider · Finished in 18s".into(),
                        window_hint: "Visual Studio Code".into(),
                        time_label: "02:30".into(),
                        received_at: Instant::now(),
                    }];
                    eng.expand_t = 1.0;
                    eng.expanded_target = true;
                }
                3 => {
                    eng.cal_subview = CalSubView::Agents;
                    eng.agent_integ.connected = [true, false, false, true];
                    eng.expand_t = 1.0;
                    eng.expanded_target = true;
                }
                _ => {
                    // Panel 3 top: Detached Interactive AgentGate HUD on SakuraRoseFrost!
                    eng.expand_t = 0.0;
                    eng.expanded_target = false;
                    eng.trigger_test_agent_event();
                    eng.hud_t = 1.0;
                }
            }

            eng.dib_bound = false;
            eng.render_and_present(&cfg);

            let dib = eng.dib.as_ref().expect("dib");
            let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
            let col = (idx as i32) % 2;
            let row = (idx as i32) / 2;
            let dst_x = col * cell_w;
            let dst_y = row * cell_h;
            let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sheet_w * sheet_h * 4) as usize) };
            for y in 0..cell_h {
                for x in 0..cell_w {
                    let s_off = ((y * cell_w + x) * 4) as usize;
                    let d_off = (((dst_y + y) * sheet_w + (dst_x + x)) * 4) as usize;
                    let sa = src_px[s_off + 3] as u32;
                    let inv = 255 - sa;
                    dst_px[d_off] = (src_px[s_off] as u32 + (36 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 1] = (src_px[s_off + 1] as u32 + (26 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 2] = (src_px[s_off + 2] as u32 + (22 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 3] = 255;
                }
            }

            // On Panel 3, also render BOTH the Redesigned AgentEvent Capsule (middle) AND the Compact Live AI Agent Pill (lower)!
            if mode == 2 {
                // Redesigned Sakura Frost AgentEvent Status Capsule (`● Antigravity · Finished in 18s  [Open ›]`) at y+84
                eng.pending_agent_gate = None;
                eng.hud_alert = Some(NotchHudAlert {
                    kind: NotchHudKind::AgentEvent,
                    label: "Antigravity · Finished in 18s".to_string(),
                    value_text: "DONE".to_string(),
                    progress: None,
                    accent_rgb: AgentStatusKind::Done.accent_rgb(),
                    expires_at: Instant::now() + Duration::from_secs(10),
                });
                eng.hud_t = 1.0;
                eng.dib_bound = false;
                eng.render_and_present(&cfg);
                let src2 = unsafe { std::slice::from_raw_parts(eng.dib.as_ref().unwrap().bits as *const u8, (cell_w * cell_h * 4) as usize) };
                for y in 0..84i32 {
                    let ty = y + 84;
                    if ty >= cell_h { break; }
                    for x in 0..cell_w {
                        let s_off = ((y * cell_w + x) * 4) as usize;
                        let sa = src2[s_off + 3] as u32;
                        if sa == 0 { continue; }
                        let inv = 255 - sa;
                        let d_off = (((dst_y + ty) * sheet_w + (dst_x + x)) * 4) as usize;
                        dst_px[d_off] = (src2[s_off] as u32 + (dst_px[d_off] as u32 * inv) / 255).min(255) as u8;
                        dst_px[d_off + 1] = (src2[s_off + 1] as u32 + (dst_px[d_off + 1] as u32 * inv) / 255).min(255) as u8;
                        dst_px[d_off + 2] = (src2[s_off + 2] as u32 + (dst_px[d_off + 2] as u32 * inv) / 255).min(255) as u8;
                    }
                }
                cfg.notch_theme = NotchTheme::ObsidianStudio;

                // Compact Persistent AI Agent Live Pill (`● Antigravity · cargo test  0:24`) at y+176
                eng.hud_alert = None;
                eng.hud_t = 0.0;
                eng.pending_agent_gate = None;
                eng.agent_session = Some(AgentLiveSession {
                    agent: "Antigravity".into(),
                    project: "TaskbarHider".into(),
                    activity: "cargo test --offline".into(),
                    window_hint: "Antigravity".into(),
                    started_at: Instant::now() - Duration::from_secs(24),
                    last_update: Instant::now(),
                });
                eng.dib_bound = false;
                eng.render_and_present(&cfg);
                let src3 = unsafe { std::slice::from_raw_parts(eng.dib.as_ref().unwrap().bits as *const u8, (cell_w * cell_h * 4) as usize) };
                for y in 0..64i32 {
                    let ty = y + 176;
                    if ty >= cell_h { break; }
                    for x in 0..cell_w {
                        let s_off = ((y * cell_w + x) * 4) as usize;
                        let sa = src3[s_off + 3] as u32;
                        if sa == 0 { continue; }
                        let inv = 255 - sa;
                        let d_off = (((dst_y + ty) * sheet_w + (dst_x + x)) * 4) as usize;
                        dst_px[d_off] = (src3[s_off] as u32 + (dst_px[d_off] as u32 * inv) / 255).min(255) as u8;
                        dst_px[d_off + 1] = (src3[s_off + 1] as u32 + (dst_px[d_off + 1] as u32 * inv) / 255).min(255) as u8;
                        dst_px[d_off + 2] = (src3[s_off + 2] as u32 + (dst_px[d_off + 2] as u32 * inv) / 255).min(255) as u8;
                    }
                }
            }

            let sheet_bind = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
            unsafe {
                rt.BindDC(sheet_dib.mem_dc, &sheet_bind).expect("BindDC");
                rt.BeginDraw();
                if let (Some(ref tf), Ok(br_lbl)) = (&eng.tf_sub_sm, rt.CreateSolidColorBrush(&rgba(215, 224, 242, 0.92), None)) {
                    draw_d2d_text(
                        &rt,
                        title,
                        tf,
                        D2D_RECT_F {
                            left: dst_x as f32 + 16.0,
                            top: (dst_y + cell_h) as f32 - 30.0,
                            right: (dst_x + cell_w) as f32 - 16.0,
                            bottom: (dst_y + cell_h) as f32 - 8.0,
                        },
                        &br_lbl,
                    );
                }
                rt.EndDraw(None, None).expect("EndDraw");
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let out_path = p.join("verify_notch_live_feeds.bmp");
            let px_bytes = (sheet_w * sheet_h * 4) as usize;
            let raw = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, px_bytes) };
            let mut bmp_file = Vec::with_capacity(54 + px_bytes);
            let file_sz = (54 + px_bytes) as u32;
            bmp_file.extend_from_slice(b"BM");
            bmp_file.extend_from_slice(&file_sz.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&54u32.to_le_bytes());
            bmp_file.extend_from_slice(&40u32.to_le_bytes());
            bmp_file.extend_from_slice(&sheet_w.to_le_bytes());
            bmp_file.extend_from_slice(&(-sheet_h).to_le_bytes());
            bmp_file.extend_from_slice(&1u16.to_le_bytes());
            bmp_file.extend_from_slice(&32u16.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&(px_bytes as u32).to_le_bytes());
            bmp_file.extend_from_slice(&[0u8; 16]);
            bmp_file.extend_from_slice(raw);
            let _ = std::fs::write(out_path, bmp_file);
        }
    }

    #[test]
    fn notch_batch3_creator_suite_visual_showcase() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_teleprompter_script = "Welcome back to the studio walkthrough.\nToday we are unveiling the new hardware engineered for silent focus and clarity.".to_string();
        cfg.notch_teleprompter_wpm = 140;
        cfg.notch_teleprompter_hide_share = true;
        cfg.notch_edge_light_warmth = 20;
        cfg.notch_edge_light_width = 8;

        let cell_w = 580i32;
        let cell_h = 304i32;
        eng.canvas_w = cell_w;
        eng.canvas_h = cell_h;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(cell_w, cell_h);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();

        let sheet_w = cell_w * 2;
        let sheet_h = cell_h * 2;
        let sheet_dib = DibSurface::new(sheet_w, sheet_h).expect("sheet dib");
        let rt = eng.dc_rt.as_ref().expect("dc_rt").clone();

        let panels: &[(&str, NotchTheme, NotchShape, u8)] = &[
            ("1. Camera-Aligned Teleprompter (140 WPM · Share-Safe)", NotchTheme::ObsidianStudio, NotchShape::FlushNotch, 0),
            ("2. Studio Tools Bento (Edge Light + MP4 Rec + Teleprompter + Cloak)", NotchTheme::ChromaLiquidMetal, NotchShape::FloatingIsland, 1),
            ("3. Live Recording Compact Pill (● REC 01:24) + Saved MP4 Bento", NotchTheme::ObsidianStudio, NotchShape::FloatingIsland, 2),
            ("4. Sakura Frost Studio Bento (Saved MP4: Copy / Open) + Edge Light Glow", NotchTheme::SakuraRoseFrost, NotchShape::FloatingIsland, 3),
        ];

        for (idx, &(title, theme, shape, mode)) in panels.iter().enumerate() {
            cfg.notch_theme = theme;
            cfg.notch_shape = shape;
            eng.active_tab = NotchTab::Tools;
            eng.tab_slide_t = NotchTab::Tools.idx() as f32;
            eng.hud_alert = None;
            eng.hud_t = 0.0;
            eng.sneak_t = 0.0;
            eng.slim_t = 0.0;
            eng.snap.clean_top_bar_on = false;
            eng.snap.media.is_playing = false;
            eng.recorder = NativeMp4Recorder::new();

            match mode {
                0 => {
                    eng.tools_subview = ToolsSubView::Teleprompter;
                    eng.teleprompter.playing = true;
                    eng.teleprompter.scroll_lines = 1.0;
                    eng.expand_t = 1.0;
                    eng.expanded_target = true;
                }
                1 => {
                    eng.tools_subview = ToolsSubView::Studio;
                    eng.expand_t = 1.0;
                    eng.expanded_target = true;
                }
                2 => {
                    eng.tools_subview = ToolsSubView::Studio;
                    eng.recorder.seed_recording_for_test(84);
                    eng.expand_t = 0.0;
                    eng.expanded_target = false;
                }
                _ => {
                    eng.tools_subview = ToolsSubView::Studio;
                    eng.recorder.seed_saved_for_test(std::path::PathBuf::from(r"C:\Videos\AutumnDeck\Demo.mp4"), 24, 4_200_000);
                    eng.expand_t = 1.0;
                    eng.expanded_target = true;
                }
            }

            eng.dib_bound = false;
            eng.render_and_present(&cfg);

            let dib = eng.dib.as_ref().expect("dib");
            let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
            let col = (idx as i32) % 2;
            let row = (idx as i32) / 2;
            let dst_x = col * cell_w;
            let dst_y = row * cell_h;
            let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sheet_w * sheet_h * 4) as usize) };

            // On Panel 3 (bottom-left), also composite a live mini Edge Light softbox halo frame in the lower half!
            let edge_preview = if mode == 2 {
                Some(crate::notch_creator::render_edge_light_pbgra(320, 172, 7, 25))
            } else {
                None
            };

            for y in 0..cell_h {
                for x in 0..cell_w {
                    let s_off = ((y * cell_w + x) * 4) as usize;
                    let d_off = (((dst_y + y) * sheet_w + (dst_x + x)) * 4) as usize;
                    let sa = src_px[s_off + 3] as u32;
                    let inv = 255 - sa;
                    let mut b = (src_px[s_off] as u32 + (36 * inv) / 255).min(255);
                    let mut g = (src_px[s_off + 1] as u32 + (26 * inv) / 255).min(255);
                    let mut r = (src_px[s_off + 2] as u32 + (22 * inv) / 255).min(255);
                    if let Some(ref ep) = edge_preview {
                        let ex = x - 130;
                        let ey = y - 82;
                        if ex >= 0 && ex < 320 && ey >= 0 && ey < 172 {
                            let eo = ((ey * 320 + ex) * 4) as usize;
                            let ea = ep[eo + 3] as u32;
                            let einv = 255 - ea;
                            b = (ep[eo] as u32 + (14 * einv) / 255).min(255);
                            g = (ep[eo + 1] as u32 + (14 * einv) / 255).min(255);
                            r = (ep[eo + 2] as u32 + (18 * einv) / 255).min(255);
                        }
                    }
                    dst_px[d_off] = b as u8;
                    dst_px[d_off + 1] = g as u8;
                    dst_px[d_off + 2] = r as u8;
                    dst_px[d_off + 3] = 255;
                }
            }

            let sheet_bind = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
            unsafe {
                rt.BindDC(sheet_dib.mem_dc, &sheet_bind).expect("BindDC");
                rt.BeginDraw();
                if let (Some(ref tf), Ok(br_lbl)) = (&eng.tf_sub_sm, rt.CreateSolidColorBrush(&rgba(215, 224, 242, 0.92), None)) {
                    draw_d2d_text(
                        &rt,
                        title,
                        tf,
                        D2D_RECT_F {
                            left: dst_x as f32 + 16.0,
                            top: (dst_y + cell_h) as f32 - 30.0,
                            right: (dst_x + cell_w) as f32 - 16.0,
                            bottom: (dst_y + cell_h) as f32 - 8.0,
                        },
                        &br_lbl,
                    );
                }
                rt.EndDraw(None, None).expect("EndDraw");
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let out_path = p.join("verify_notch_creator_suite.bmp");
            let px_bytes = (sheet_w * sheet_h * 4) as usize;
            let raw = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, px_bytes) };
            let mut bmp_file = Vec::with_capacity(54 + px_bytes);
            let file_sz = (54 + px_bytes) as u32;
            bmp_file.extend_from_slice(b"BM");
            bmp_file.extend_from_slice(&file_sz.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&54u32.to_le_bytes());
            bmp_file.extend_from_slice(&40u32.to_le_bytes());
            bmp_file.extend_from_slice(&sheet_w.to_le_bytes());
            bmp_file.extend_from_slice(&(-sheet_h).to_le_bytes());
            bmp_file.extend_from_slice(&1u16.to_le_bytes());
            bmp_file.extend_from_slice(&32u16.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&(px_bytes as u32).to_le_bytes());
            bmp_file.extend_from_slice(&[0u8; 16]);
            bmp_file.extend_from_slice(raw);
            let _ = std::fs::write(out_path, bmp_file);
        }
    }

    #[test]
    fn notch_convert_tab_and_autoclose_regression_and_visual_showcase() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;

        let cell_w = 580i32;
        let cell_h = 304i32;
        eng.canvas_w = cell_w;
        eng.canvas_h = cell_h;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(cell_w, cell_h);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();

        // 1. Bug #1 Regression: Phone QR open on Shelf keeps Shelf open, but switching to Media/Convert/Tools MUST NOT block auto-close!
        eng.active_tab = NotchTab::Shelf;
        eng.phone_drop = PhoneDropServer::start();
        if eng.phone_drop.is_some() {
            assert!(eng.is_blocking_auto_collapse(), "Phone QR visibly open on Shelf should stay open");
            eng.active_tab = NotchTab::Media;
            assert!(!eng.is_blocking_auto_collapse(), "Switching away from Shelf with Phone QR open must allow Notch to auto-close");
            eng.active_tab = NotchTab::Convert;
            assert!(!eng.is_blocking_auto_collapse(), "Convert tab idle must allow Notch to auto-close");
            if let Some(mut srv) = eng.phone_drop.take() { srv.stop(); }
        }

        // 2. Convert tab interactive test + 2x2 visual sheet across new luxury skins!
        let sheet_w = cell_w * 2;
        let sheet_h = cell_h * 2;
        let sheet_dib = DibSurface::new(sheet_w, sheet_h).expect("sheet dib");
        let rt = eng.dc_rt.as_ref().expect("dc_rt").clone();

        let panels: &[(&str, NotchTheme, NotchShape, u8)] = &[
            ("1. Convert Tab — Brushed Titanium (Image Target Pills)", NotchTheme::HorologyTitanium, NotchShape::FloatingIsland, 0),
            ("2. Convert Tab — Field Aluminum (Empty + Shelf Quick Pick)", NotchTheme::ChronoLcd, NotchShape::FlushNotch, 1),
            ("3. Convert Tab — Walnut & Brass (Completed Conversion Card)", NotchTheme::KineticAurora, NotchShape::FloatingIsland, 2),
            ("4. Convert Tab — Crystal Glass (Video + 1-Click FFmpeg Prompt)", NotchTheme::LiquidGlass, NotchShape::FloatingIsland, 3),
        ];

        for (idx, &(title, theme, shape, mode)) in panels.iter().enumerate() {
            cfg.notch_theme = theme;
            cfg.notch_shape = shape;
            eng.active_tab = NotchTab::Convert;
            eng.tab_slide_t = NotchTab::Convert.idx() as f32;
            eng.expand_t = 1.0;
            eng.expanded_target = true;
            eng.hud_alert = None;
            eng.hud_t = 0.0;
            eng.convert_prompt_tool = None;
            eng.converter.reset_state();
            eng.shelf_items.clear();

            match mode {
                0 => {
                    eng.set_convert_source(std::path::PathBuf::from(r"C:\Users\Demo\Desktop\Wallpaper_4K.png"));
                }
                1 => {
                    eng.convert_sources.clear();
                    eng.convert_page = 0;
                    eng.convert_targets.clear();
                    eng.shelf_items.push(ShelfItem::from_file_path(r"C:\Users\Demo\Quarterly_Report.xlsx"));
                    eng.shelf_items.push(ShelfItem::from_file_path(r"C:\Users\Demo\Banner.png"));
                }
                2 => {
                    eng.set_convert_source(std::path::PathBuf::from(r"C:\Users\Demo\Invoice_2026.docx"));
                    if let Ok(mut g) = eng.converter.state.lock() {
                        *g = ConvertJobState::Done {
                            output_path: std::path::PathBuf::from(r"C:\Users\Demo\Downloads\AutumnDeck Converted\Invoice_2026.pdf"),
                            summary: "Saved Invoice_2026.pdf".into(),
                        };
                    }
                }
                _ => {
                    eng.set_convert_source(std::path::PathBuf::from(r"C:\Users\Demo\ScreenRecording.mp4"));
                    eng.convert_prompt_tool = Some(MissingTool::Ffmpeg);
                }
            }

            eng.dib_bound = false;
            eng.render_and_present(&cfg);

            if mode == 0 {
                assert!(eng.find_hit_rect(NotchHit::ConvertTarget(0)).is_some(), "Target format pills must be clickable");
                assert!(eng.find_hit_rect(NotchHit::ConvertPickFile).is_some(), "Change button must be clickable");
            } else if mode == 1 {
                assert!(eng.find_hit_rect(NotchHit::ConvertUseShelf(0)).is_some(), "Shelf quick-pick chip must be clickable");
            } else if mode == 2 {
                assert!(eng.find_hit_rect(NotchHit::ConvertOpenOutput).is_some(), "Open File button must be clickable");
            } else {
                assert!(eng.find_hit_rect(NotchHit::ConvertInstallTool(MissingTool::Ffmpeg)).is_some(), "Install FFmpeg CTA must be clickable");
            }

            let dib = eng.dib.as_ref().expect("dib");
            let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
            let col = (idx as i32) % 2;
            let row = (idx as i32) / 2;
            let dst_x = col * cell_w;
            let dst_y = row * cell_h;
            let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sheet_w * sheet_h * 4) as usize) };
            for y in 0..cell_h {
                for x in 0..cell_w {
                    let s_off = ((y * cell_w + x) * 4) as usize;
                    let d_off = (((dst_y + y) * sheet_w + (dst_x + x)) * 4) as usize;
                    let sa = src_px[s_off + 3] as u32;
                    let inv = 255 - sa;
                    dst_px[d_off] = (src_px[s_off] as u32 + (40 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 1] = (src_px[s_off + 1] as u32 + (30 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 2] = (src_px[s_off + 2] as u32 + (24 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 3] = 255;
                }
            }

            let sheet_bind = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
            unsafe {
                rt.BindDC(sheet_dib.mem_dc, &sheet_bind).expect("BindDC");
                rt.BeginDraw();
                if let (Some(ref tf), Ok(br_lbl)) = (&eng.tf_sub_sm, rt.CreateSolidColorBrush(&rgba(215, 224, 242, 0.92), None)) {
                    draw_d2d_text(
                        &rt,
                        title,
                        tf,
                        D2D_RECT_F {
                            left: dst_x as f32 + 16.0,
                            top: (dst_y + cell_h) as f32 - 30.0,
                            right: (dst_x + cell_w) as f32 - 16.0,
                            bottom: (dst_y + cell_h) as f32 - 8.0,
                        },
                        &br_lbl,
                    );
                }
                rt.EndDraw(None, None).expect("EndDraw");
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let out_path = p.join("verify_notch_convert.bmp");
            let px_bytes = (sheet_w * sheet_h * 4) as usize;
            let raw = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, px_bytes) };
            let mut bmp_file = Vec::with_capacity(54 + px_bytes);
            let file_sz = (54 + px_bytes) as u32;
            bmp_file.extend_from_slice(b"BM");
            bmp_file.extend_from_slice(&file_sz.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&54u32.to_le_bytes());
            bmp_file.extend_from_slice(&40u32.to_le_bytes());
            bmp_file.extend_from_slice(&sheet_w.to_le_bytes());
            bmp_file.extend_from_slice(&(-sheet_h).to_le_bytes());
            bmp_file.extend_from_slice(&1u16.to_le_bytes());
            bmp_file.extend_from_slice(&32u16.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&(px_bytes as u32).to_le_bytes());
            bmp_file.extend_from_slice(&[0u8; 16]);
            bmp_file.extend_from_slice(raw);
            let _ = std::fs::write(out_path, bmp_file);
        }
    }

    #[test]
    fn notch_plus_skins_edition1_visual_audit() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FloatingIsland;
        cfg.notch_show_visualizer = true;
        cfg.notch_liquid_refraction = false;

        let cell_w = 580i32;
        let cell_h = 304i32;
        eng.canvas_w = cell_w;
        eng.canvas_h = cell_h;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(cell_w, cell_h);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();
        eng.snap.cpu_pct = 54.0;
        eng.snap.bat_pct = 86.0;
        eng.snap.clean_top_bar_on = false;
        let rt = eng.dc_rt.as_ref().expect("dc_rt").clone();
        eng.cover_bmp = Some(create_test_cover_bitmap(&rt));
        eng.smooth_bands = [0.78, 0.92, 0.68, 0.85, 0.62, 0.74, 0.88, 0.56, 0.64, 0.48, 0.52, 0.36];
        eng.skin_anim = PlusSkinAnimState::for_preview(1.65);

        // 2x4 visual audit sheet: Top half of each row = Compact Resting Pill, Bottom half = Expanded Now Playing!
        let sheet_w = cell_w * 2;
        let sheet_h = cell_h * 2 + 120;
        let sheet_dib = DibSurface::new(sheet_w, sheet_h).expect("sheet dib");
        let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sheet_w * sheet_h * 4) as usize) };
        for px in dst_px.chunks_exact_mut(4) {
            px[0] = 24;
            px[1] = 20;
            px[2] = 18;
            px[3] = 255;
        }

        let skins = [
            (NotchTheme::SolarisTourbillon, "01 / SOLARIS TOURBILLON", "SOLARIS · Track 04", "Chronos Horology"),
            (NotchTheme::AetherLiquidPrism, "02 / AETHER LIQUID PRISM", "AETHER // Harmonic Drift", "Optical Crystal"),
            (NotchTheme::CyberneticOledFlux, "03 / CYBERNETIC OLED FLUX", "FLUX-DECIBEL // System 02", "Synth Hardware"),
            (NotchTheme::CelestialBiolume, "04 / CELESTIAL BIOLUME", "CELESTIAL / Nebula Void", "Deep Space Audio"),
        ];

        for (idx, &(theme, hdr, title, artist)) in skins.iter().enumerate() {
            cfg.notch_theme = theme;
            let col = (idx as i32) % 2;
            let row = (idx as i32) / 2;
            let base_x = col * cell_w;
            let base_y = row * (cell_h + 60);

            // A) Render Compact Resting Pill (top strip of cell)
            eng.snap.media.is_playing = false;
            eng.expand_t = 0.0;
            eng.expanded_target = false;
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
            {
                let dib = eng.dib.as_ref().expect("dib");
                let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
                for y in 0..64i32 {
                    for x in 0..cell_w {
                        let so = ((y * cell_w + x) * 4) as usize;
                        let dy = base_y + 24 + y;
                        let dx = base_x + x;
                        let doff = ((dy * sheet_w + dx) * 4) as usize;
                        let sa = src_px[so + 3] as u32;
                        let inv = 255 - sa;
                        dst_px[doff] = (src_px[so] as u32 + (24 * inv) / 255).min(255) as u8;
                        dst_px[doff + 1] = (src_px[so + 1] as u32 + (20 * inv) / 255).min(255) as u8;
                        dst_px[doff + 2] = (src_px[so + 2] as u32 + (18 * inv) / 255).min(255) as u8;
                        dst_px[doff + 3] = 255;
                    }
                }
            }

            // B) Render Expanded Now Playing (lower main area of cell)
            eng.snap.media.is_playing = true;
            eng.snap.media.title = title.into();
            eng.snap.media.artist = artist.into();
            eng.snap.timeline.can_seek = true;
            eng.snap.timeline.duration_secs = 222.0;
            eng.snap.timeline.position_secs = 94.0;
            eng.snap.timeline.updated_at = Instant::now();
            eng.active_tab = NotchTab::Media;
            eng.tab_slide_t = 0.0;
            eng.expand_t = 1.0;
            eng.expanded_target = true;
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
            assert!(eng.find_hit_rect(NotchHit::MediaPlayPause).is_some(), "{hdr}: Play/Pause must be hit-testable");
            assert!(eng.find_hit_rect(NotchHit::SeekBar).is_some(), "{hdr}: SeekBar must be hit-testable");
            {
                let dib = eng.dib.as_ref().expect("dib");
                let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
                for y in 0..250i32 {
                    for x in 0..cell_w {
                        let so = ((y * cell_w + x) * 4) as usize;
                        let dy = base_y + 92 + y;
                        if dy >= sheet_h { continue; }
                        let dx = base_x + x;
                        let doff = ((dy * sheet_w + dx) * 4) as usize;
                        let sa = src_px[so + 3] as u32;
                        let inv = 255 - sa;
                        dst_px[doff] = (src_px[so] as u32 + (24 * inv) / 255).min(255) as u8;
                        dst_px[doff + 1] = (src_px[so + 1] as u32 + (20 * inv) / 255).min(255) as u8;
                        dst_px[doff + 2] = (src_px[so + 2] as u32 + (18 * inv) / 255).min(255) as u8;
                        dst_px[doff + 3] = 255;
                    }
                }
            }

            let sheet_bind = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
            unsafe {
                rt.BindDC(sheet_dib.mem_dc, &sheet_bind).expect("BindDC");
                rt.BeginDraw();
                if let (Some(ref tf), Ok(br_lbl)) = (&eng.tf_sub_sm, rt.CreateSolidColorBrush(&rgba(225, 232, 245, 0.92), None)) {
                    draw_d2d_text(
                        &rt,
                        hdr,
                        tf,
                        D2D_RECT_F {
                            left: base_x as f32 + 18.0,
                            top: base_y as f32 + 4.0,
                            right: (base_x + cell_w) as f32 - 18.0,
                            bottom: base_y as f32 + 24.0,
                        },
                        &br_lbl,
                    );
                }
                rt.EndDraw(None, None).expect("EndDraw");
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let raw = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, (sheet_w * sheet_h * 4) as usize) };
            write_bgra_bmp(&p.join("verify_plus_skins_edition1.bmp"), sheet_w, sheet_h, raw);
        }
    }

    #[test]
    fn notch_plus_skins_edition2_visual_audit() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FloatingIsland;
        cfg.notch_show_visualizer = true;
        cfg.notch_liquid_refraction = false;

        let cell_w = 580i32;
        let cell_h = 304i32;
        eng.canvas_w = cell_w;
        eng.canvas_h = cell_h;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(cell_w, cell_h);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();
        eng.snap.cpu_pct = 62.0;
        eng.snap.bat_pct = 86.0;
        eng.snap.clean_top_bar_on = false;
        let rt = eng.dc_rt.as_ref().expect("dc_rt").clone();
        eng.cover_bmp = Some(create_test_cover_bitmap(&rt));
        eng.smooth_bands = [0.78, 0.92, 0.68, 0.85, 0.62, 0.74, 0.88, 0.56, 0.64, 0.48, 0.52, 0.36];
        eng.skin_anim = PlusSkinAnimState::for_preview(1.95);

        let sheet_w = cell_w * 2;
        let sheet_h = cell_h * 2 + 120;
        let sheet_dib = DibSurface::new(sheet_w, sheet_h).expect("sheet dib");
        let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sheet_w * sheet_h * 4) as usize) };
        for px in dst_px.chunks_exact_mut(4) {
            px[0] = 24;
            px[1] = 20;
            px[2] = 18;
            px[3] = 255;
        }

        let skins = [
            (NotchTheme::MoltenGoldKintsugi, "05 / MOLTEN GOLD KINTSUGI", "Kintsugi Echoes", "Ryuichi Sakamoto"),
            (NotchTheme::GlacierCryoCrystal, "06 / GLACIER CRYO CRYSTAL", "Frozen Drift", "Glacial Ambient"),
            (NotchTheme::SakuraKoiPond, "07 / SAKURA KOI POND", "Haru No Oto", "Kyoto Ensemble"),
        ];

        for (idx, &(theme, hdr, title, artist)) in skins.iter().enumerate() {
            cfg.notch_theme = theme;
            let col = (idx as i32) % 2;
            let row = (idx as i32) / 2;
            let base_x = col * cell_w;
            let base_y = row * (cell_h + 60);

            // A) Compact Resting Pill
            eng.snap.media.is_playing = false;
            eng.expand_t = 0.0;
            eng.expanded_target = false;
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
            {
                let dib = eng.dib.as_ref().expect("dib");
                let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
                for y in 0..64i32 {
                    for x in 0..cell_w {
                        let so = ((y * cell_w + x) * 4) as usize;
                        let dy = base_y + 24 + y;
                        let dx = base_x + x;
                        let doff = ((dy * sheet_w + dx) * 4) as usize;
                        let sa = src_px[so + 3] as u32;
                        let inv = 255 - sa;
                        dst_px[doff] = (src_px[so] as u32 + (24 * inv) / 255).min(255) as u8;
                        dst_px[doff + 1] = (src_px[so + 1] as u32 + (20 * inv) / 255).min(255) as u8;
                        dst_px[doff + 2] = (src_px[so + 2] as u32 + (18 * inv) / 255).min(255) as u8;
                        dst_px[doff + 3] = 255;
                    }
                }
            }

            // B) Expanded Now Playing
            eng.snap.media.is_playing = true;
            eng.snap.media.title = title.into();
            eng.snap.media.artist = artist.into();
            eng.snap.timeline.can_seek = true;
            eng.snap.timeline.duration_secs = 222.0;
            eng.snap.timeline.position_secs = 94.0;
            eng.snap.timeline.updated_at = Instant::now();
            eng.active_tab = NotchTab::Media;
            eng.tab_slide_t = 0.0;
            eng.expand_t = 1.0;
            eng.expanded_target = true;
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
            assert!(eng.find_hit_rect(NotchHit::MediaPlayPause).is_some(), "{hdr}: Play/Pause must be hit-testable");
            assert!(eng.find_hit_rect(NotchHit::SeekBar).is_some(), "{hdr}: SeekBar must be hit-testable");
            {
                let dib = eng.dib.as_ref().expect("dib");
                let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
                for y in 0..250i32 {
                    for x in 0..cell_w {
                        let so = ((y * cell_w + x) * 4) as usize;
                        let dy = base_y + 92 + y;
                        if dy >= sheet_h { continue; }
                        let dx = base_x + x;
                        let doff = ((dy * sheet_w + dx) * 4) as usize;
                        let sa = src_px[so + 3] as u32;
                        let inv = 255 - sa;
                        dst_px[doff] = (src_px[so] as u32 + (24 * inv) / 255).min(255) as u8;
                        dst_px[doff + 1] = (src_px[so + 1] as u32 + (20 * inv) / 255).min(255) as u8;
                        dst_px[doff + 2] = (src_px[so + 2] as u32 + (18 * inv) / 255).min(255) as u8;
                        dst_px[doff + 3] = 255;
                    }
                }
            }

            let sheet_bind = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
            unsafe {
                rt.BindDC(sheet_dib.mem_dc, &sheet_bind).expect("BindDC");
                rt.BeginDraw();
                if let (Some(ref tf), Ok(br_lbl)) = (&eng.tf_sub_sm, rt.CreateSolidColorBrush(&rgba(225, 232, 245, 0.92), None)) {
                    draw_d2d_text(
                        &rt,
                        hdr,
                        tf,
                        D2D_RECT_F {
                            left: base_x as f32 + 18.0,
                            top: base_y as f32 + 4.0,
                            right: (base_x + cell_w) as f32 - 18.0,
                            bottom: base_y as f32 + 24.0,
                        },
                        &br_lbl,
                    );
                }
                rt.EndDraw(None, None).expect("EndDraw");
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let raw = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, (sheet_w * sheet_h * 4) as usize) };
            write_bgra_bmp(&p.join("verify_plus_skins_edition2.bmp"), sheet_w, sheet_h, raw);
        }
    }

    #[test]
    fn notch_plus_skins_flush_corners_and_ears_visual_audit() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FlushNotch;
        cfg.notch_show_visualizer = true;
        cfg.notch_liquid_refraction = false;

        let cell_w = 580i32;
        let cell_h = 304i32;
        eng.canvas_w = cell_w;
        eng.canvas_h = cell_h;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(cell_w, cell_h);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();
        eng.snap.cpu_pct = 54.0;
        eng.snap.bat_pct = 86.0;
        eng.snap.clean_top_bar_on = false;
        let rt = eng.dc_rt.as_ref().expect("dc_rt").clone();
        let d2d = eng.d2d.as_ref().expect("d2d").clone();
        eng.cover_bmp = Some(create_test_cover_bitmap(&rt));
        eng.smooth_bands = [0.78, 0.92, 0.68, 0.85, 0.62, 0.74, 0.88, 0.56, 0.64, 0.48, 0.52, 0.36];
        eng.skin_anim = PlusSkinAnimState::for_preview(1.85);

        let sheet_w = cell_w * 2;
        let row_h = 344i32;
        let sheet_h = row_h * 4;
        let sheet_dib = DibSurface::new(sheet_w, sheet_h).expect("sheet dib");
        let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sheet_w * sheet_h * 4) as usize) };
        for px in dst_px.chunks_exact_mut(4) {
            px[0] = 30;
            px[1] = 24;
            px[2] = 22;
            px[3] = 255;
        }

        let skins = [
            (NotchTheme::SolarisTourbillon, "01 / SOLARIS FLUSH"),
            (NotchTheme::AetherLiquidPrism, "02 / AETHER FLUSH"),
            (NotchTheme::CyberneticOledFlux, "03 / CYBERNETIC FLUSH"),
            (NotchTheme::CelestialBiolume, "04 / CELESTIAL FLUSH"),
            (NotchTheme::MoltenGoldKintsugi, "05 / KINTSUGI FLUSH"),
            (NotchTheme::GlacierCryoCrystal, "06 / GLACIER FLUSH"),
            (NotchTheme::SakuraKoiPond, "07 / SAKURA FLUSH"),
        ];

        for (idx, &(theme, hdr)) in skins.iter().enumerate() {
            cfg.notch_theme = theme;
            let col = (idx as i32) % 2;
            let row = (idx as i32) / 2;
            let base_x = col * cell_w;
            let base_y = row * row_h;

            // A) Studio Compact Flush Card Preview (exact match to Settings Studio cards!)
            let sheet_bind = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
            unsafe {
                rt.BindDC(sheet_dib.mem_dc, &sheet_bind).expect("BindDC");
                rt.BeginDraw();
                if let Some(ref tf) = eng.tf_sub_sm {
                    if let Ok(br_lbl) = rt.CreateSolidColorBrush(&rgba(232, 238, 248, 0.94), None) {
                        draw_d2d_text(
                            &rt,
                            hdr,
                            tf,
                            D2D_RECT_F {
                                left: base_x as f32 + 16.0,
                                top: base_y as f32 + 4.0,
                                right: base_x as f32 + 270.0,
                                bottom: base_y as f32 + 22.0,
                            },
                            &br_lbl,
                        );
                    }
                    let card_r = D2D_RECT_F {
                        left: base_x as f32 + 16.0,
                        top: base_y as f32 + 24.0,
                        right: base_x as f32 + 296.0,
                        bottom: base_y as f32 + 78.0,
                    };
                    draw_plus_theme_preview(
                        &d2d,
                        &rt,
                        tf,
                        card_r,
                        1.0,
                        theme,
                        NotchShape::FlushNotch,
                        &eng.snap.palette,
                        false,
                        None,
                        1.85,
                    );
                }
                rt.EndDraw(None, None).expect("EndDraw");
            }

            // B) Live Compact Flush (right half of top strip)
            eng.snap.media.is_playing = false;
            eng.expand_t = 0.0;
            eng.expanded_target = false;
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
            {
                let dib = eng.dib.as_ref().expect("dib");
                let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
                for y in 0..54i32 {
                    for x in 150..430i32 {
                        let so = ((y * cell_w + x) * 4) as usize;
                        let dy = base_y + 24 + y;
                        let dx = base_x + 300 + (x - 150);
                        if dx < sheet_w && dy < sheet_h {
                            let doff = ((dy * sheet_w + dx) * 4) as usize;
                            let sa = src_px[so + 3] as u32;
                            let inv = 255 - sa;
                            dst_px[doff] = (src_px[so] as u32 + (30 * inv) / 255).min(255) as u8;
                            dst_px[doff + 1] = (src_px[so + 1] as u32 + (24 * inv) / 255).min(255) as u8;
                            dst_px[doff + 2] = (src_px[so + 2] as u32 + (22 * inv) / 255).min(255) as u8;
                            dst_px[doff + 3] = 255;
                        }
                    }
                }
            }

            // C) Live Expanded Flush (exact match to live desktop MacBook Flush Notch!)
            eng.snap.media.is_playing = true;
            eng.snap.media.title = "Main Rang Sharbaton Ka".into();
            eng.snap.media.artist = "Chinmayi".into();
            eng.snap.timeline.can_seek = true;
            eng.snap.timeline.duration_secs = 222.0;
            eng.snap.timeline.position_secs = 94.0;
            eng.snap.timeline.updated_at = Instant::now();
            eng.active_tab = NotchTab::Media;
            eng.tab_slide_t = 0.0;
            eng.expand_t = 1.0;
            eng.expanded_target = true;
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
            {
                let pill = eng.current_pill_rect;
                let dib = eng.dib.as_ref().expect("dib");
                let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };

                // Verify BOTH concave MacBook top ears are solidly filled (ZERO empty ear gaps!)
                let lx = (pill.left.round() as i32 - 3).clamp(0, cell_w - 1);
                let rx = (pill.right.round() as i32 + 2).clamp(0, cell_w - 1);
                let ey = (pill.top.round() as i32 + 1).clamp(0, cell_h - 1);
                let la = src_px[((ey * cell_w + lx) * 4 + 3) as usize];
                let ra = src_px[((ey * cell_w + rx) * 4 + 3) as usize];
                assert!(la >= 160, "{hdr}: left concave flush ear must be filled (got alpha={la} at ({lx},{ey}))");
                assert!(ra >= 160, "{hdr}: right concave flush ear must be filled (got alpha={ra} at ({rx},{ey}))");

                // Verify top-left & bottom-left interior corners are solidly filled (no inward rounded gap!)
                let tlx = (pill.left.round() as i32 + 4).clamp(0, cell_w - 1);
                let tly = (pill.top.round() as i32 + 4).clamp(0, cell_h - 1);
                let tla = src_px[((tly * cell_w + tlx) * 4 + 3) as usize];
                assert!(tla >= 200, "{hdr}: top-left flush corner must be filled (got alpha={tla})");

                for y in 0..252i32 {
                    for x in 0..cell_w {
                        let so = ((y * cell_w + x) * 4) as usize;
                        let dy = base_y + 84 + y;
                        if dy >= sheet_h { continue; }
                        let dx = base_x + x;
                        let doff = ((dy * sheet_w + dx) * 4) as usize;
                        let sa = src_px[so + 3] as u32;
                        let inv = 255 - sa;
                        dst_px[doff] = (src_px[so] as u32 + (30 * inv) / 255).min(255) as u8;
                        dst_px[doff + 1] = (src_px[so + 1] as u32 + (24 * inv) / 255).min(255) as u8;
                        dst_px[doff + 2] = (src_px[so + 2] as u32 + (22 * inv) / 255).min(255) as u8;
                        dst_px[doff + 3] = 255;
                    }
                }
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let raw = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, (sheet_w * sheet_h * 4) as usize) };
            write_bgra_bmp(&p.join("verify_plus_flush_all7.bmp"), sheet_w, sheet_h, raw);
        }
    }

    #[test]
    fn notch_plus_skins_60fps_stress_and_multitab_audit() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_show_visualizer = true;
        cfg.notch_liquid_refraction = false;

        let cell_w = 580i32;
        let cell_h = 304i32;
        eng.canvas_w = cell_w;
        eng.canvas_h = cell_h;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(cell_w, cell_h);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();
        eng.snap.cpu_pct = 58.0;
        eng.snap.gpu_pct = 42.0;
        eng.snap.ram_pct = 64.0;
        eng.snap.temp_c = 51.0;
        eng.snap.bat_pct = 86.0;
        eng.snap.weather_valid = true;
        eng.snap.weather_temp_c = 25.0;
        eng.snap.weather_cond = "Clear Sky".into();
        eng.snap.weather_city = "Bengaluru".into();
        eng.snap.media.is_playing = true;
        eng.snap.media.title = "Chronos Suite".into();
        eng.snap.media.artist = "AutumnDeck".into();
        eng.smooth_bands = [0.72, 0.88, 0.64, 0.80, 0.58, 0.70, 0.84, 0.52, 0.60, 0.44, 0.48, 0.32];

        // Pre-warm one-time D3D11 device + 8 HLSL ps_5_0 shaders before timing steady-state 60 FPS frames
        // (in production, compiled DXBC loads from disk cache in ~1ms).
        for th in NotchTheme::PLUS_ALL {
            cfg.notch_theme = th;
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
        }

        // 1. 60 FPS Heavy Stress Loop across all 16 themes, both shapes, all 5 tabs, hover + click impulses!
        let tabs = [NotchTab::Media, NotchTab::Shelf, NotchTab::Convert, NotchTab::Tools, NotchTab::Calendar];
        let t0 = Instant::now();
        let total_frames = 96usize;
        for f in 0..total_frames {
            cfg.notch_theme = NotchTheme::ALL[f % NotchTheme::ALL.len()];
            cfg.notch_shape = if f % 2 == 0 { NotchShape::FloatingIsland } else { NotchShape::FlushNotch };
            eng.snap.clean_top_bar_on = f % 6 == 5;
            eng.expand_t = if f % 3 == 0 { 0.0 } else { 1.0 };
            eng.expanded_target = eng.expand_t > 0.5;
            eng.active_tab = tabs[f % tabs.len()];
            eng.tab_slide_t = eng.active_tab.idx() as f32;
            eng.skin_anim.step(1.0 / 60.0, 48.0 + (f % 40) as f32, 0.62, f % 2 == 0, true);
            eng.skin_anim.set_hover((f % 10) as f32 / 10.0, 0.48);
            if f % 8 == 0 {
                eng.skin_anim.trigger_impulse(0.55, 0.45);
            }
            assert!(eng.skin_anim.time.is_finite() && eng.skin_anim.gear_angle.is_finite() && eng.skin_anim.rpm_smooth.is_finite());
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
        }
        let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / total_frames as f64;
        eprintln!("Plus Skins 60 FPS steady-state GPU+D2D stress (96 frames): avg {avg_ms:.2}ms/frame");
        assert!(avg_ms < 25.0, "GPU D3D11 + D2D debug frame average too slow: {avg_ms:.2}ms");

        // 2. Multi-Tab Visual Sheet verifying Tools & Calendar tabs across 4 Plus skins (inside coherence!)
        eng.snap.clean_top_bar_on = false;
        cfg.notch_shape = NotchShape::FloatingIsland;
        eng.expand_t = 1.0;
        eng.expanded_target = true;
        eng.skin_anim = PlusSkinAnimState::for_preview(2.15);

        let sheet_w = cell_w * 2;
        let sheet_h = cell_h * 2;
        let sheet_dib = DibSurface::new(sheet_w, sheet_h).expect("sheet dib");
        let rt = eng.dc_rt.as_ref().expect("dc_rt").clone();
        let panels = [
            ("Tools Tab — Solaris Tourbillon", NotchTheme::SolarisTourbillon, NotchTab::Tools),
            ("Calendar Tab — Glacier Cryo Crystal", NotchTheme::GlacierCryoCrystal, NotchTab::Calendar),
            ("Tools Tab — Cybernetic OLED Flux", NotchTheme::CyberneticOledFlux, NotchTab::Tools),
            ("Calendar Tab — Sakura Koi Pond (Light)", NotchTheme::SakuraKoiPond, NotchTab::Calendar),
        ];

        for (idx, &(label, theme, tab)) in panels.iter().enumerate() {
            cfg.notch_theme = theme;
            eng.active_tab = tab;
            eng.tab_slide_t = tab.idx() as f32;
            eng.tools_subview = ToolsSubView::Controls;
            eng.cal_subview = CalSubView::Overview;
            eng.dib_bound = false;
            eng.render_and_present(&cfg);

            let dib = eng.dib.as_ref().expect("dib");
            let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
            let col = (idx as i32) % 2;
            let row = (idx as i32) / 2;
            let dst_x = col * cell_w;
            let dst_y = row * cell_h;
            let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sheet_w * sheet_h * 4) as usize) };
            for y in 0..cell_h {
                for x in 0..cell_w {
                    let so = ((y * cell_w + x) * 4) as usize;
                    let doff = (((dst_y + y) * sheet_w + (dst_x + x)) * 4) as usize;
                    let sa = src_px[so + 3] as u32;
                    let inv = 255 - sa;
                    dst_px[doff] = (src_px[so] as u32 + (24 * inv) / 255).min(255) as u8;
                    dst_px[doff + 1] = (src_px[so + 1] as u32 + (20 * inv) / 255).min(255) as u8;
                    dst_px[doff + 2] = (src_px[so + 2] as u32 + (18 * inv) / 255).min(255) as u8;
                    dst_px[doff + 3] = 255;
                }
            }
            let sheet_bind = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };
            unsafe {
                rt.BindDC(sheet_dib.mem_dc, &sheet_bind).expect("BindDC");
                rt.BeginDraw();
                if let (Some(ref tf), Ok(br_lbl)) = (&eng.tf_sub_sm, rt.CreateSolidColorBrush(&rgba(225, 232, 245, 0.92), None)) {
                    draw_d2d_text(
                        &rt,
                        label,
                        tf,
                        D2D_RECT_F {
                            left: dst_x as f32 + 16.0,
                            top: (dst_y + cell_h) as f32 - 30.0,
                            right: (dst_x + cell_w) as f32 - 16.0,
                            bottom: (dst_y + cell_h) as f32 - 8.0,
                        },
                        &br_lbl,
                    );
                }
                rt.EndDraw(None, None).expect("EndDraw");
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let raw = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, (sheet_w * sheet_h * 4) as usize) };
            write_bgra_bmp(&p.join("verify_plus_skins_multitab.bmp"), sheet_w, sheet_h, raw);
        }
    }

    #[test]
    fn notch_plus_skins_hidpi_closeup_audit() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FloatingIsland;
        cfg.notch_show_visualizer = true;
        cfg.notch_liquid_refraction = false;

        // Render at real 1.5x HiDPI live window resolution (~880×360px per skin!) with audio output pill
        let dpi = 1.5f32;
        let cell_w = 880i32;
        let cell_h = 372i32;
        eng.canvas_w = cell_w;
        eng.canvas_h = cell_h;
        eng.dpi_u = dpi;
        eng.dib = DibSurface::new(cell_w, cell_h);
        eng.dib_bound = false;
        eng.ensure_text_formats(dpi);
        eng.snap.palette = ThemePalette::autumn();
        eng.snap.cpu_pct = 64.0;
        eng.snap.bat_pct = 100.0;
        eng.snap.cc.vol_pct = 69;
        eng.snap.cc.audio_outputs = vec![
            crate::system_media::AudioOutputDevice { id: "d1".into(), name: "realme Buds Air7".into(), is_default: true },
        ];
        eng.snap.clean_top_bar_on = false;
        let rt = eng.dc_rt.as_ref().expect("dc_rt").clone();
        eng.cover_bmp = Some(create_test_cover_bitmap(&rt));
        eng.smooth_bands = [0.76, 0.94, 0.68, 0.88, 0.64, 0.78, 0.90, 0.58, 0.66, 0.50, 0.54, 0.38];
        eng.skin_anim = PlusSkinAnimState::for_preview(1.85);

        let sheets: [(&str, Vec<(NotchTheme, &str, &str)>); 2] = [
            (
                "verify_plus_skins_hidpi_e1.bmp",
                vec![
                    (NotchTheme::SolarisTourbillon, "SOLARIS • Track 04", "Chronos Horology"),
                    (NotchTheme::AetherLiquidPrism, "AETHER // Harmonic Drift", "Optical Crystal"),
                    (NotchTheme::CyberneticOledFlux, "FLUX-DECIBEL // System 02", "Synth Hardware"),
                    (NotchTheme::CelestialBiolume, "CELESTIAL / Nebula Void", "Deep Space Audio"),
                ],
            ),
            (
                "verify_plus_skins_hidpi_e2.bmp",
                vec![
                    (NotchTheme::MoltenGoldKintsugi, "Kintsugi Echoes", "Ryuichi Sakamoto"),
                    (NotchTheme::GlacierCryoCrystal, "Frozen Drift", "Glacial Ambient"),
                    (NotchTheme::SakuraKoiPond, "Haru No Oto", "Kyoto Ensemble"),
                ],
            ),
        ];

        for (fname, group) in sheets {
            let sw = cell_w * 2;
            let sh = cell_h * 2;
            let sheet_dib = DibSurface::new(sw, sh).expect("hidpi sheet dib");
            let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sw * sh * 4) as usize) };
            for px in dst_px.chunks_exact_mut(4) {
                px[0] = 22;
                px[1] = 18;
                px[2] = 16;
                px[3] = 255;
            }
            for (idx, (theme, title, artist)) in group.into_iter().enumerate() {
                cfg.notch_theme = theme;
                eng.snap.media.is_playing = true;
                eng.snap.media.title = title.into();
                eng.snap.media.artist = artist.into();
                eng.snap.timeline.can_seek = true;
                eng.snap.timeline.duration_secs = 222.0;
                eng.snap.timeline.position_secs = 94.0;
                eng.snap.timeline.updated_at = Instant::now();
                eng.active_tab = NotchTab::Media;
                eng.tab_slide_t = 0.0;
                eng.expand_t = 1.0;
                eng.expanded_target = true;
                eng.dib_bound = false;
                eng.render_and_present(&cfg);

                let dib = eng.dib.as_ref().expect("dib");
                let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
                let col = (idx as i32) % 2;
                let row = (idx as i32) / 2;
                let ox = col * cell_w;
                let oy = row * cell_h;
                for y in 0..cell_h {
                    for x in 0..cell_w {
                        let so = ((y * cell_w + x) * 4) as usize;
                        let doff = (((oy + y) * sw + (ox + x)) * 4) as usize;
                        let sa = src_px[so + 3] as u32;
                        let inv = 255 - sa;
                        dst_px[doff] = (src_px[so] as u32 + (22 * inv) / 255).min(255) as u8;
                        dst_px[doff + 1] = (src_px[so + 1] as u32 + (18 * inv) / 255).min(255) as u8;
                        dst_px[doff + 2] = (src_px[so + 2] as u32 + (16 * inv) / 255).min(255) as u8;
                        dst_px[doff + 3] = 255;
                    }
                }
            }
            if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
                let p = std::path::PathBuf::from(dir);
                let _ = std::fs::create_dir_all(&p);
                let raw = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, (sw * sh * 4) as usize) };
                write_bgra_bmp(&p.join(fname), sw, sh, raw);
            }
        }
        let info = crate::notch_gpu_engine::debug_gpu_backend_info().expect("D3D11 GPU shader engine must initialize");
        eprintln!("Dynamic Notch GPU HLSL backend: {} | compiled Plus shaders: {}/7", info.0, info.1);
        assert_eq!(info.1, 7, "All 7 Plus HLSL ps_5_0 shaders must compile and run on GPU!");
    }

    #[test]
    fn notch_topbar_fit_flush_plus_customization_and_fast_brightness() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.top_bar_height_px = 32;
        cfg.notch_scale_pct = 100;
        eng.canvas_w = 560;
        eng.canvas_h = 110;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(560, 110);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.clean_top_bar_on = true;
        eng.snap.clean_top_bar_floating = false;
        eng.snap.top_bar_safe_max_w = 340.0;
        eng.snap.palette = ThemePalette::autumn();
        eng.snap.cpu_pct = 38.0;
        eng.snap.weather_valid = true;
        eng.snap.weather_temp_c = 26.0;
        eng.smooth_bands = [0.64, 0.86, 0.54, 0.80, 0.62, 0.72, 0.84, 0.56, 0.48, 0.40, 0.34, 0.26];
        eng.skin_anim = PlusSkinAnimState::for_preview(1.6);

        // 1. Bug #1: NO Plus or Free skin may EVER protrude below Clean Top Bar (in Floating OR Flush!)
        for &th in &NotchTheme::ALL {
            cfg.notch_theme = th;
            for &sh in &[NotchShape::FloatingIsland, NotchShape::FlushNotch] {
                cfg.notch_shape = sh;
                eng.expand_t = 0.0;
                eng.hud_t = 0.0;
                eng.sneak_t = 0.0;
                eng.slim_t = 0.0;
                let (r, _, _) = eng.compute_pill_rect(&cfg);
                assert!(
                    r.top >= -0.5 && r.bottom <= (cfg.top_bar_height_px as f32) + 0.5,
                    "Theme {:?} ({:?}) overflowed Clean Top Bar ({}px): top={}, bottom={}",
                    th, sh, cfg.top_bar_height_px, r.top, r.bottom
                );
            }
        }

        // 2. Bug #2: MacBook Flush Notch + Clean Top Bar MUST render real rich Plus artwork (never blank!)
        cfg.notch_shape = NotchShape::FlushNotch;
        let mut dump_rows: Vec<(String, Vec<u8>)> = Vec::new();
        for &(th, shape, with_agent, label) in &[
            (NotchTheme::SolarisTourbillon, NotchShape::FloatingIsland, true, "Solaris Floating + AI Agent inside 32px Top Bar"),
            (NotchTheme::SolarisTourbillon, NotchShape::FlushNotch, false, "Solaris MacBook Flush inside 32px Top Bar"),
            (NotchTheme::CyberneticOledFlux, NotchShape::FlushNotch, false, "Cybernetic MacBook Flush inside 32px Top Bar"),
            (NotchTheme::CelestialBiolume, NotchShape::FlushNotch, false, "Celestial MacBook Flush inside 32px Top Bar"),
        ] {
            cfg.notch_theme = th;
            cfg.notch_shape = shape;
            eng.agent_session = if with_agent {
                Some(AgentLiveSession {
                    agent: "Antigravity".to_string(),
                    project: "TaskbarHider".to_string(),
                    activity: "Thinking...".to_string(),
                    window_hint: "Antigravity".to_string(),
                    started_at: Instant::now() - Duration::from_secs(8),
                    last_update: Instant::now(),
                })
            } else {
                None
            };
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
            let dib = eng.dib.as_ref().expect("dib");
            let px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (560 * 110 * 4) as usize) };
            // Verify interior pixels have real multi-color artwork (variance across interior scanline y=16)
            let mut distinct_buckets = std::collections::HashSet::new();
            for x in 180..380 {
                let o = (16 * 560 + x) * 4;
                if px[o + 3] > 180 {
                    distinct_buckets.insert((px[o] / 16, px[o + 1] / 16, px[o + 2] / 16));
                }
            }
            assert!(
                distinct_buckets.len() >= 6,
                "{} rendered flat/blank interior! Only {} color buckets found",
                label,
                distinct_buckets.len()
            );
            dump_rows.push((label.to_string(), px.to_vec()));
        }
        eng.agent_session = None;

        // Visual verification dump for Bugs #1 & #2 inside a simulated light 32px Clean Top Bar!
        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let row_h = 72i32;
            let sw = 560i32;
            let sh = row_h * dump_rows.len() as i32;
            let mut out = vec![0u8; (sw * sh * 4) as usize];
            for (ri, (_lbl, src)) in dump_rows.iter().enumerate() {
                let y0 = ri as i32 * row_h;
                for y in 0..row_h {
                    for x in 0..sw {
                        // Simulated light macOS Clean Top Bar (y=0..32) + dark app window below (y=32..72)
                        let (bg_b, bg_g, bg_r) = if y < 32 { (228u32, 212u32, 200u32) } else { (24u32, 20u32, 18u32) };
                        let so = ((y * sw + x) * 4) as usize;
                        let doff = (((y0 + y) * sw + x) * 4) as usize;
                        let sa = src[so + 3] as u32;
                        let inv = 255 - sa;
                        out[doff] = (src[so] as u32 + (bg_b * inv) / 255).min(255) as u8;
                        out[doff + 1] = (src[so + 1] as u32 + (bg_g * inv) / 255).min(255) as u8;
                        out[doff + 2] = (src[so + 2] as u32 + (bg_r * inv) / 255).min(255) as u8;
                        out[doff + 3] = 255;
                    }
                }
            }
            write_bgra_bmp(&p.join("verify_topbar_fit_and_flush.bmp"), sw, sh, &out);
        }

        // 3. Bug #3: Plus Customization — At Rest (Minimal vs Smart), Custom Accent & Progress styles 0..=3
        eng.snap.clean_top_bar_on = false;
        cfg.notch_theme = NotchTheme::SolarisTourbillon;
        cfg.notch_shape = NotchShape::FloatingIsland;
        cfg.notch_idle_mode = NotchIdleMode::SmartActivity;
        let (r_smart, _, _) = eng.compute_pill_rect(&cfg);
        cfg.notch_idle_mode = NotchIdleMode::MinimalBar;
        let (r_min, _, _) = eng.compute_pill_rect(&cfg);
        assert!(
            (r_min.right - r_min.left) < (r_smart.right - r_smart.left) - 40.0,
            "MinimalBar must visibly narrow Plus resting pill!"
        );
        cfg.notch_idle_mode = NotchIdleMode::ClockAndVitals;
        cfg.notch_custom_accent_rgb = Some(0x68D4FF);
        for ps in 0..=3u8 {
            cfg.notch_progress_style = ps;
            eng.expand_t = 1.0;
            eng.snap.media.is_playing = true;
            eng.dib_bound = false;
            eng.render_and_present(&cfg);
        }

        // 4. Bug #5: Instant Brightness HUD path fires immediately with exact percent & smooth progress!
        cfg.notch_show_hud_alerts = true;
        eng.hud_alert = None;
        eng.hud_baseline_inited = true;
        eng.prev_bright = Some(50);
        eng.push_live_brightness_fast(85, 42, &cfg);
        let hud = eng.hud_alert.as_ref().expect("Fast brightness push must immediately trigger HUD!");
        assert_eq!(hud.kind, NotchHudKind::Brightness);
        assert_eq!(hud.value_text, "85%");
        assert_eq!(eng.snap.cc.bright_pct, 85);
    }

    #[test]
    fn notch_plus_hud_batch1_visual_audit() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        eng.canvas_w = 420;
        eng.canvas_h = 84;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(420, 84);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();
        eng.skin_anim = PlusSkinAnimState::for_preview(1.85);
        eng.skin_anim.is_preview = false;

        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FloatingIsland;
        cfg.notch_scale_pct = 100;
        cfg.notch_custom_accent_rgb = None;
        cfg.notch_match_wallpaper = false;

        let states: [(NotchHudKind, &str, &str, Option<f32>, (u8, u8, u8)); 4] = [
            (NotchHudKind::Volume, "Volume", "76%", Some(0.76), (82, 198, 255)),
            (NotchHudKind::Muted, "Muted", "Muted", Some(0.0), (240, 88, 88)),
            (NotchHudKind::Brightness, "Brightness", "85%", Some(0.85), (255, 206, 86)),
            (NotchHudKind::Power, "Charging", "88%", Some(0.88), (64, 214, 128)),
        ];

        let cell_w = 380i32;
        let cell_h = 68i32;
        let cols = 4i32;
        let rows = NotchTheme::PLUS_ALL.len() as i32;
        let sw = cell_w * cols;
        let sh = cell_h * rows;
        let mut sheet = vec![0u8; (sw * sh * 4) as usize];
        for p in sheet.chunks_exact_mut(4) {
            p[0] = 22; p[1] = 17; p[2] = 14; p[3] = 255;
        }

        for (ri, &theme) in NotchTheme::PLUS_ALL.iter().enumerate() {
            cfg.notch_theme = theme;
            for (ci, &(kind, lbl, val, prog, acc)) in states.iter().enumerate() {
                eng.expand_t = 0.0;
                eng.slim_t = 0.0;
                eng.sneak_t = 0.0;
                eng.hud_t = 1.0;
                eng.hud_progress_inited = true;
                eng.hud_progress_display = prog.unwrap_or(0.0);
                eng.hud_alert = Some(NotchHudAlert {
                    kind,
                    label: lbl.to_string(),
                    value_text: val.to_string(),
                    progress: prog,
                    accent_rgb: acc,
                    expires_at: Instant::now() + Duration::from_secs(30),
                });
                eng.dib_bound = false;
                eng.render_and_present(&cfg);

                let dib = eng.dib.as_ref().expect("dib");
                let px = unsafe {
                    std::slice::from_raw_parts(dib.bits as *const u8, (dib.w * dib.h * 4) as usize)
                };
                // Verify rich rendered pixels (non-blank!)
                let mut non_zero = 0usize;
                for ch in px.chunks_exact(4) {
                    if ch[3] > 20 {
                        non_zero += 1;
                    }
                }
                assert!(
                    non_zero > 8000,
                    "Batch 1 Plus HUD {:?} / {:?} rendered too few pixels ({})",
                    theme,
                    kind,
                    non_zero
                );

                // Composite centered into contact sheet
                let x0 = ci as i32 * cell_w;
                let y0 = ri as i32 * cell_h;
                let src_x0 = ((dib.w - cell_w) / 2).max(0);
                for y in 0..cell_h.min(dib.h) {
                    for x in 0..cell_w.min(dib.w - src_x0) {
                        let so = ((y * dib.w + (src_x0 + x)) * 4) as usize;
                        let doff = (((y0 + y) * sw + (x0 + x)) * 4) as usize;
                        let sa = px[so + 3] as u32;
                        let inv = 255 - sa;
                        sheet[doff] = (px[so] as u32 + (sheet[doff] as u32 * inv) / 255).min(255) as u8;
                        sheet[doff + 1] = (px[so + 1] as u32 + (sheet[doff + 1] as u32 * inv) / 255).min(255) as u8;
                        sheet[doff + 2] = (px[so + 2] as u32 + (sheet[doff + 2] as u32 * inv) / 255).min(255) as u8;
                        sheet[doff + 3] = 255;
                    }
                }
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            write_bgra_bmp(&p.join("verify_plus_hud_batch1.bmp"), sw, sh, &sheet);
        }
    }

    #[test]
    fn notch_plus_hud_batch23_visual_audit() {
        let hinst: HINSTANCE = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().into() };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        eng.canvas_w = 500;
        eng.canvas_h = 84;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(500, 84);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();
        eng.snap.cpu_pct = 28.0;
        eng.snap.gpu_pct = 46.0;
        eng.snap.ram_pct = 54.0;
        eng.snap.temp_c = 61.0;
        eng.snap.media.title = "Harmonic Drift".to_string();
        eng.snap.media.artist = "AutumnDeck Plus".to_string();
        eng.smooth_bands = [0.46, 0.72, 0.88, 0.62, 0.94, 0.78, 0.56, 0.82, 0.68, 0.52, 0.44, 0.32];
        eng.skin_anim = PlusSkinAnimState::for_preview(1.95);
        eng.skin_anim.is_preview = false;

        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FloatingIsland;
        cfg.notch_scale_pct = 100;
        cfg.notch_custom_accent_rgb = None;
        cfg.notch_match_wallpaper = false;

        // 5 Columns x 7 Plus Skins = 35 live GPU+D2D pills!
        let cell_w = 476i32;
        let cell_h = 74i32;
        let cols = 5i32;
        let rows = NotchTheme::PLUS_ALL.len() as i32;
        let sw = cell_w * cols;
        let sh = cell_h * rows;
        let mut sheet = vec![0u8; (sw * sh * 4) as usize];
        for p in sheet.chunks_exact_mut(4) {
            p[0] = 22; p[1] = 17; p[2] = 14; p[3] = 255;
        }

        for (ri, &theme) in NotchTheme::PLUS_ALL.iter().enumerate() {
            cfg.notch_theme = theme;
            for ci in 0..5i32 {
                // Reset transient states between columns
                eng.expand_t = 0.0;
                eng.slim_t = 0.0;
                eng.sneak_t = 0.0;
                eng.hud_t = 0.0;
                eng.hud_alert = None;
                eng.agent_session = None;
                eng.pending_agent_gate = None;
                eng.snap.pomo_running = false;
                eng.snap.media.is_playing = false;
                eng.game_slim_strip_active = false;
                eng.hit_rects.clear();

                match ci {
                    0 => {
                        // Col 0: Live Compact AI Agent ("Antigravity · Thinking...  0:12")
                        eng.agent_session = Some(AgentLiveSession {
                            agent: "Antigravity".to_string(),
                            project: "AutumnDeck".to_string(),
                            activity: "Thinking...".to_string(),
                            window_hint: "Antigravity".to_string(),
                            started_at: Instant::now() - Duration::from_secs(12),
                            last_update: Instant::now(),
                        });
                    }
                    1 => {
                        // Col 1: Tactile AI Approval Gate ("Allow | Deny | Focus")
                        eng.hud_t = 1.0;
                        eng.pending_agent_gate = Some(PendingAgentGate::synthetic(
                            "Claude Code",
                            "AutumnDeck",
                            "Bash",
                            "cargo test --release",
                            "Claude Code",
                        ));
                        eng.hud_alert = Some(NotchHudAlert {
                            kind: NotchHudKind::AgentGate,
                            label: "Claude Code · Run command".to_string(),
                            value_text: "cargo test --release".to_string(),
                            progress: None,
                            accent_rgb: (248, 166, 66),
                            expires_at: Instant::now() + Duration::from_secs(30),
                        });
                    }
                    2 => {
                        // Col 2: Track Sneak-Peek
                        eng.sneak_t = 1.0;
                    }
                    3 => {
                        // Col 3: Focus Timer (even rows) / Export Complete Toast (odd rows)
                        if ri % 2 == 0 {
                            eng.snap.pomo_running = true;
                            eng.snap.pomo_break = false;
                            eng.snap.pomo_rem_secs = 24 * 60 + 18;
                        } else {
                            eng.hud_t = 1.0;
                            eng.hud_alert = Some(NotchHudAlert {
                                kind: NotchHudKind::RenderComplete,
                                label: "Export Complete · Showcase_4K.mp4".to_string(),
                                value_text: String::new(),
                                progress: None,
                                accent_rgb: (72, 224, 152),
                                expires_at: Instant::now() + Duration::from_secs(30),
                            });
                        }
                    }
                    _ => {
                        // Col 4: Fullscreen Slim Telemetry HUD
                        eng.game_slim_strip_active = true;
                    }
                }

                eng.dib_bound = false;
                eng.render_and_present(&cfg);

                // Verify interactive gate hit rects registered cleanly!
                if ci == 1 {
                    assert!(
                        eng.hit_rects.iter().any(|h| h.zone == NotchHit::AgentGateAllow)
                            && eng.hit_rects.iter().any(|h| h.zone == NotchHit::AgentGateDeny)
                            && eng.hit_rects.iter().any(|h| h.zone == NotchHit::AgentGateFocus),
                        "Plus AI Gate {:?} missing Allow/Deny/Focus hit rects!",
                        theme
                    );
                }

                let dib = eng.dib.as_ref().expect("dib");
                let px = unsafe {
                    std::slice::from_raw_parts(dib.bits as *const u8, (dib.w * dib.h * 4) as usize)
                };
                let non_zero = px.chunks_exact(4).filter(|c| c[3] > 20).count();
                assert!(
                    non_zero > 5500,
                    "Batch 2/3 Plus HUD {:?} col={} rendered too few pixels ({})",
                    theme,
                    ci,
                    non_zero
                );

                let x0 = ci * cell_w;
                let y0 = ri as i32 * cell_h;
                let src_x0 = ((dib.w - cell_w) / 2).max(0);
                for y in 0..cell_h.min(dib.h) {
                    for x in 0..cell_w.min(dib.w - src_x0) {
                        let so = ((y * dib.w + (src_x0 + x)) * 4) as usize;
                        let doff = (((y0 + y) * sw + (x0 + x)) * 4) as usize;
                        let sa = px[so + 3] as u32;
                        let inv = 255 - sa;
                        sheet[doff] = (px[so] as u32 + (sheet[doff] as u32 * inv) / 255).min(255) as u8;
                        sheet[doff + 1] = (px[so + 1] as u32 + (sheet[doff + 1] as u32 * inv) / 255).min(255) as u8;
                        sheet[doff + 2] = (px[so + 2] as u32 + (sheet[doff + 2] as u32 * inv) / 255).min(255) as u8;
                        sheet[doff + 3] = 255;
                    }
                }
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            write_bgra_bmp(&p.join("verify_plus_hud_batch23.bmp"), sw, sh, &sheet);
        }
    }

    #[test]
    fn notch_plus_hud_and_gpu_heavy_stability_stress() {
        let panics_before = crate::diagnostics::caught_ffi_panic_count();
        let hinst: HINSTANCE = unsafe {
            windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .unwrap()
                .into()
        };
        let mut eng = DynamicNotchEngine::new(hinst);
        assert!(eng.ensure_graphics());
        eng.canvas_w = 500;
        eng.canvas_h = 220;
        eng.dpi_u = 1.0;
        eng.dib = DibSurface::new(500, 220);
        eng.dib_bound = false;
        eng.ensure_text_formats(1.0);
        eng.snap.palette = ThemePalette::autumn();
        eng.snap.cpu_pct = 31.0;
        eng.snap.gpu_pct = 52.0;
        eng.snap.ram_pct = 60.0;
        eng.snap.temp_c = 64.0;
        eng.snap.media.title =
            "🎵 日本語トラック — Très Long Title with Emojis 🚀🔥🎧 and العربية".to_string();
        eng.snap.media.artist = "Sébastien & 音楽スタジオ".to_string();
        eng.snap.media.is_playing = true;
        eng.smooth_bands = [
            0.46, 0.72, 0.88, 0.62, 0.94, 0.78, 0.56, 0.82, 0.68, 0.52, 0.44, 0.32,
        ];
        eng.skin_anim = PlusSkinAnimState::for_preview(1.2);
        eng.skin_anim.is_preview = false;

        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_scale_pct = 100;

        let now = Instant::now();
        let mut frames = 0usize;
        for (ti, &theme) in NotchTheme::ALL.iter().enumerate() {
            cfg.notch_theme = theme;
            cfg.notch_shape = NotchShape::ALL[ti % NotchShape::ALL.len()];
            cfg.notch_idle_mode = NotchIdleMode::ALL[ti % NotchIdleMode::ALL.len()];
            // Cycle 8 distinct live HUD / state modes per theme (15 * 8 = 120 heavy renders)
            for mode in 0..8usize {
                eng.expand_t = if mode == 7 { 1.0 } else { 0.0 };
                eng.active_tab = if mode == 7 { NotchTab::Tools } else { NotchTab::Media };
                eng.slim_t = 0.0;
                eng.sneak_t = if mode == 6 { 1.0 } else { 0.0 };
                eng.hud_t = if mode < 6 { 1.0 } else { 0.0 };
                eng.game_slim_strip_active = mode == 5;
                eng.agent_session = if mode == 4 {
                    Some(AgentLiveSession {
                        agent: "Claude Code".to_string(),
                        project: "日本語Repo 🚀".to_string(),
                        activity: "Running cargo test…".to_string(),
                        window_hint: "Antigravity".to_string(),
                        started_at: now - Duration::from_secs(18),
                        last_update: now,
                    })
                } else {
                    None
                };
                eng.pending_agent_gate = None;
                eng.hud_alert = match mode {
                    0 => Some(NotchHudAlert {
                        kind: NotchHudKind::Volume,
                        label: "Volume".to_string(),
                        value_text: "64%".to_string(),
                        progress: Some(0.64),
                        accent_rgb: (245, 166, 66),
                        expires_at: now + Duration::from_secs(10),
                    }),
                    1 => Some(NotchHudAlert {
                        kind: NotchHudKind::Brightness,
                        label: "Brightness".to_string(),
                        value_text: "48%".to_string(),
                        progress: Some(0.48),
                        accent_rgb: (248, 198, 86),
                        expires_at: now + Duration::from_secs(10),
                    }),
                    2 => Some(NotchHudAlert {
                        kind: NotchHudKind::Power,
                        label: "Charging".to_string(),
                        value_text: "88%".to_string(),
                        progress: Some(0.88),
                        accent_rgb: (78, 214, 146),
                        expires_at: now + Duration::from_secs(10),
                    }),
                    3 => Some(NotchHudAlert {
                        kind: NotchHudKind::RenderComplete,
                        label: "Export Complete · Final_4K_日本語.mp4".to_string(),
                        value_text: String::new(),
                        progress: None,
                        accent_rgb: (72, 224, 152),
                        expires_at: now + Duration::from_secs(10),
                    }),
                    _ => None,
                };
                eng.dib_bound = false;
                eng.render_and_present(&cfg);
                frames += 1;
            }
            // Exercise GPU + PBR cache eviction mid-flight every 5 themes
            if ti % 5 == 4 {
                if let Some(ref rt) = eng.dc_rt {
                    #[cfg(feature = "store-plus")]
                    {
                        crate::notch_gpu_engine::evict_gpu_rt(rt);
                        crate::notch_plus_pbr::evict_rt(rt);
                    }
                    let _ = rt;
                }
            }
        }
        assert_eq!(frames, 120);
        assert_eq!(
            crate::diagnostics::caught_ffi_panic_count(),
            panics_before,
            "Zero FFI panics allowed during 120-frame Notch + GPU stress test"
        );
    }

    #[test]
    fn notch_interactive_hud_popup_blocks_hover_expand_and_keeps_open_clickable() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.ensure_text_formats(1.0);
        eng.canvas_w = 580;
        eng.canvas_h = 304;
        eng.dib = DibSurface::new(580, 304);
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_hover_expand = true;
        cfg.notch_hover_delay_ms = 120;
        cfg.notch_theme = NotchTheme::LiquidGlass;
        cfg.notch_shape = NotchShape::FloatingIsland;

        // 1. Trigger an Antigravity AgentEvent popup (`[Open ›]`) while compact
        eng.trigger_hud(NotchHudAlert {
            kind: NotchHudKind::AgentEvent,
            label: "Antigravity · Needs Input".to_string(),
            value_text: "APPROVAL".to_string(),
            progress: None,
            accent_rgb: (126, 152, 255),
            expires_at: Instant::now() + Duration::from_millis(200),
        });
        eng.hud_t = 1.0;
        eng.expand_t = 0.0;
        eng.expanded_target = false;
        eng.dib_bound = false;
        eng.render_and_present(&cfg);

        // Verify the Open CTA hit rect is present and hover-expand is blocked!
        let open_r = eng
            .find_hit_rect(NotchHit::HudActionPrimary)
            .expect("AgentEvent popup must expose clickable Open CTA");
        assert!(
            eng.blocks_hover_auto_expand(),
            "Active AgentEvent popup must suppress hover-to-expand"
        );

        // Simulate hovering inside the popup past notch_hover_delay_ms AND past original 200ms expiry
        eng.mouse_inside = true;
        eng.hover_enter_at = Some(Instant::now() - Duration::from_secs(2));
        let now = Instant::now();
        if let Some(ref mut a) = eng.hud_alert {
            a.expires_at = now - Duration::from_millis(10);
        }
        // Emulate tick's hover-hold + hover-expand guard
        if eng.mouse_inside && !eng.expanded_target {
            if let Some(ref mut a) = eng.hud_alert {
                if DynamicNotchEngine::is_interactive_hud_kind(a.kind) && a.kind != NotchHudKind::AgentGate {
                    a.expires_at = now + Duration::from_millis(900);
                }
            }
        }
        if eng.blocks_hover_auto_expand() {
            eng.hover_enter_at = None;
        }
        assert!(!eng.expanded_target, "Hovering an AgentEvent popup must NOT open full Notch");
        assert!(eng.hud_alert.is_some(), "Hovered interactive popup must stay alive until clicked or left");
        assert!(eng.hover_enter_at.is_none());

        // 2. Clicking the Open button dismisses the toast and arms rearm_hover_after_leave so cursor doesn't pop full Notch open!
        let ox = (open_r.left + open_r.right) * 0.5;
        let oy = (open_r.top + open_r.bottom) * 0.5;
        let _ = eng.handle_lbutton_down(ox, oy);
        let _ = eng.handle_lbutton_up(ox, oy, &cfg);
        assert!(eng.hud_alert.is_none(), "Clicking Open CTA must consume the HUD toast");
        assert!(!eng.expanded_target, "Clicking AgentEvent Open must focus IDE without expanding full Notch");
        assert!(
            eng.rearm_hover_after_leave,
            "After clicking compact HUD CTA, full-Notch hover-expand must wait until cursor leaves"
        );

        // 3. Passive Volume HUD must NOT block hover-expand
        eng.rearm_hover_after_leave = false;
        eng.hovered_hit = NotchHit::Body;
        eng.trigger_hud(NotchHudAlert {
            kind: NotchHudKind::Volume,
            label: "Volume".to_string(),
            value_text: "64%".to_string(),
            progress: Some(0.64),
            accent_rgb: (242, 168, 86),
            expires_at: Instant::now() + Duration::from_secs(2),
        });
        assert!(
            !eng.blocks_hover_auto_expand(),
            "Passive Volume/Brightness OSD must still allow hover-to-expand"
        );
    }

    #[test]
    fn notch_v229_features_and_converters_visual_showcase() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.ensure_text_formats(1.0);
        let cell_w = 580i32;
        let cell_h = 304i32;
        eng.canvas_w = cell_w;
        eng.canvas_h = cell_h;
        eng.dib = DibSurface::new(cell_w, cell_h);

        let sheet_w = cell_w * 2;
        let sheet_h = cell_h * 3;
        let sheet_dib = DibSurface::new(sheet_w, sheet_h).expect("sheet dib");
        unsafe {
            std::ptr::write_bytes(sheet_dib.bits as *mut u8, 22, (sheet_w * sheet_h * 4) as usize);
        }

        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FloatingIsland;

        let panels: [(NotchTheme, u8); 6] = [
            (NotchTheme::ObsidianStudio, 0), // Shelf: 6 tabs + Search + OCR badge
            (NotchTheme::LiquidGlass, 1),    // Shelf -> Snippets + Save Clip
            (NotchTheme::ObsidianStudio, 2), // Convert: Image with ‹ 1/2 › pagination
            (NotchTheme::SakuraRoseFrost, 3),// Convert: Multi-file 3x Batch (Light surface!)
            (NotchTheme::ObsidianStudio, 4), // Tools: Mic Mute + BT 85% + Pin Top + Currency Calc
            (NotchTheme::LiquidGlass, 5),    // Tools -> Studio (Screen & Voice Memo) + Compact Privacy check
        ];

        for (idx, (theme, mode)) in panels.into_iter().enumerate() {
            cfg.notch_theme = theme;
            eng.hud_alert = None;
            eng.hud_t = 0.0;
            eng.expand_t = 1.0;
            eng.expanded_target = true;
            eng.shelf_search.clear();
            eng.shelf_search_focused = false;
            eng.calc_input.clear();
            eng.calc_focused = false;
            eng.tools_subview = ToolsSubView::Controls;

            match mode {
                0 => {
                    eng.active_tab = NotchTab::Shelf;
                    eng.shelf_filter = ShelfFilterTab::All;
                    let mut shot = ShelfItem::from_file_path(r"C:\Users\Demo\Invoice_April.png");
                    shot.ocr_text = Some("Total Due $490.00 Invoice #8821".into());
                    eng.shelf_items = vec![
                        shot,
                        ShelfItem::from_text("#F5A642"),
                        ShelfItem::from_text("https://autumndeck.app/v229"),
                    ];
                    // Verify OCR text search finds screenshot even when filename doesn't contain "490"!
                    eng.shelf_search = "490".into();
                    eng.dib_bound = false;
                    eng.render_and_present(&cfg);
                    assert!(eng.find_hit_rect(NotchHit::ShelfSearchInput).is_some());
                    assert!(eng.find_hit_rect(NotchHit::ShelfSearchClear).is_some());
                    assert!(eng.find_hit_rect(NotchHit::ShelfItem(0)).is_some(), "OCR search must match screenshot");
                    assert!(eng.find_hit_rect(NotchHit::ShelfItem(1)).is_none(), "Search must filter out non-matching color");
                    // Render full unfiltered 3-card Shelf with OCR badge for visual showcase
                    eng.shelf_search.clear();
                }
                1 => {
                    eng.active_tab = NotchTab::Shelf;
                    eng.shelf_filter = ShelfFilterTab::Snippets;
                }
                2 => {
                    eng.active_tab = NotchTab::Convert;
                    eng.set_convert_source(std::path::PathBuf::from(r"C:\Users\Demo\Hero_Wallpaper_4K.png"));
                    assert!(eng.convert_targets.len() > 8, "PNG should expose >8 targets requiring pagination");
                    eng.dib_bound = false;
                    eng.render_and_present(&cfg);
                    let next_r = eng.find_hit_rect(NotchHit::ConvertPageNext).expect("Next page › button must render");
                    let _ = eng.handle_lbutton_down((next_r.left + next_r.right) * 0.5, (next_r.top + next_r.bottom) * 0.5);
                    let _ = eng.handle_lbutton_up((next_r.left + next_r.right) * 0.5, (next_r.top + next_r.bottom) * 0.5, &cfg);
                    assert_eq!(eng.convert_page, 1, "Clicking › must advance to page 2");
                    eng.dib_bound = false;
                    eng.render_and_present(&cfg);
                    assert!(eng.find_hit_rect(NotchHit::ConvertTarget(8)).is_some(), "Page 2 must expose target index 8");
                }
                3 => {
                    eng.active_tab = NotchTab::Convert;
                    eng.set_convert_sources(vec![
                        std::path::PathBuf::from(r"C:\Users\Demo\Slide_01.png"),
                        std::path::PathBuf::from(r"C:\Users\Demo\Slide_02.png"),
                        std::path::PathBuf::from(r"C:\Users\Demo\Slide_03.jpg"),
                    ]);
                    assert!(eng.convert_targets.len() >= 4, "3 images batch should expose Multi-Page PDF, ZIP, Batch JPG, Strip EXIF");
                }
                4 => {
                    eng.active_tab = NotchTab::Tools;
                    eng.tools_subview = ToolsSubView::Controls;
                    eng.privacy.mic_active = true;
                    eng.privacy.mic_muted = true;
                    eng.bt_devices = vec![BtBatteryDevice { name: "AirPods Pro".into(), battery_pct: 85 }];
                    eng.calc_input = "$49 in INR".into();
                }
                _ => {
                    // First verify compact pill with active Camera + Mic privacy dots renders cleanly
                    eng.expand_t = 0.0;
                    eng.expanded_target = false;
                    eng.privacy.cam_active = true;
                    eng.privacy.mic_active = true;
                    eng.privacy.mic_muted = false;
                    eng.dib_bound = false;
                    eng.render_and_present(&cfg);
                    // Then render Tools -> Studio with Screen + Voice Memo buttons for visual showcase
                    eng.expand_t = 1.0;
                    eng.expanded_target = true;
                    eng.active_tab = NotchTab::Tools;
                    eng.tools_subview = ToolsSubView::Studio;
                }
            }

            eng.dib_bound = false;
            eng.render_and_present(&cfg);

            match mode {
                1 => {
                    assert!(eng.find_hit_rect(NotchHit::ShelfSnippetCopy(0)).is_some());
                    assert!(eng.find_hit_rect(NotchHit::ShelfSnippetAddClip).is_some());
                }
                4 => {
                    assert!(eng.find_hit_rect(NotchHit::ToolMicMute).is_some());
                    assert!(eng.find_hit_rect(NotchHit::ToolPinTop).is_some());
                    assert!(eng.find_hit_rect(NotchHit::CalcCopyResult).is_some());
                }
                5 => {
                    assert!(eng.find_hit_rect(NotchHit::CreatorVoiceMemoStart).is_some());
                    assert!(eng.find_hit_rect(NotchHit::CreatorRecFull).is_some());
                    assert!(eng.find_hit_rect(NotchHit::CreatorRecArea).is_some());
                }
                _ => {}
            }

            let dib = eng.dib.as_ref().expect("dib");
            let src_px = unsafe { std::slice::from_raw_parts(dib.bits as *const u8, (cell_w * cell_h * 4) as usize) };
            let col = (idx as i32) % 2;
            let row = (idx as i32) / 2;
            let dst_x = col * cell_w;
            let dst_y = row * cell_h;
            let dst_px = unsafe { std::slice::from_raw_parts_mut(sheet_dib.bits as *mut u8, (sheet_w * sheet_h * 4) as usize) };
            for y in 0..cell_h {
                for x in 0..cell_w {
                    let s_off = ((y * cell_w + x) * 4) as usize;
                    let d_off = (((dst_y + y) * sheet_w + (dst_x + x)) * 4) as usize;
                    let sa = src_px[s_off + 3] as u32;
                    let inv = 255 - sa;
                    dst_px[d_off] = (src_px[s_off] as u32 + (32 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 1] = (src_px[s_off + 1] as u32 + (28 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 2] = (src_px[s_off + 2] as u32 + (42 * inv) / 255).min(255) as u8;
                    dst_px[d_off + 3] = 255;
                }
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let out_path = p.join("verify_notch_v229.bmp");
            let px_bytes = (sheet_w * sheet_h * 4) as usize;
            let raw = unsafe { std::slice::from_raw_parts(sheet_dib.bits as *const u8, px_bytes) };
            let mut bmp_file = Vec::with_capacity(54 + px_bytes);
            let file_sz = (54 + px_bytes) as u32;
            bmp_file.extend_from_slice(b"BM");
            bmp_file.extend_from_slice(&file_sz.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&54u32.to_le_bytes());
            bmp_file.extend_from_slice(&40u32.to_le_bytes());
            bmp_file.extend_from_slice(&sheet_w.to_le_bytes());
            bmp_file.extend_from_slice(&(-sheet_h).to_le_bytes());
            bmp_file.extend_from_slice(&1u16.to_le_bytes());
            bmp_file.extend_from_slice(&32u16.to_le_bytes());
            bmp_file.extend_from_slice(&0u32.to_le_bytes());
            bmp_file.extend_from_slice(&(px_bytes as u32).to_le_bytes());
            bmp_file.extend_from_slice(&[0u8; 16]);
            bmp_file.extend_from_slice(raw);
            let _ = std::fs::write(out_path, bmp_file);
        }
    }

    #[test]
    fn notch_scan_qr_hides_immediately_and_blocks_reexpand_until_done() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.ensure_text_formats(1.0);
        eng.canvas_w = 580;
        eng.canvas_h = 304;
        eng.dib = DibSurface::new(580, 304);
        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_hover_expand = true;

        // Start fully expanded and visible
        eng.window_shown = true;
        eng.expanded_target = true;
        eng.expand_t = 1.0;
        eng.pinned_open = true;

        // Simulate starting Scan Screen QR capture (use synthetic channel so no real fullscreen overlay blocks CI)
        let (tx, rx) = std::sync::mpsc::channel::<Option<SnipQrServer>>();
        eng.hide_temporarily_for_screen_capture();
        eng.snip_qr_rx = Some(rx);

        assert!(!eng.window_shown, "Notch must hide immediately when Scan Screen QR starts");
        assert!(!eng.expanded_target, "Notch must collapse immediately when Scan Screen QR starts");
        assert_eq!(eng.expand_t, 0.0, "expand_t must snap to 0.0 immediately so BitBlt never captures open Notch");
        assert!(eng.rearm_hover_after_leave, "hover-expand must rearm after leave");

        // Even if render_and_present is called while snip is active, Notch must stay hidden!
        eng.render_and_present(&cfg);
        assert!(!eng.window_shown, "render_and_present must NOT re-show Notch while snip overlay is active");

        // Cancelling snip (`None`) must clear snip_qr_rx and mark dirty so Notch restores immediately!
        let _ = tx.send(None);
        assert!(
            eng.drain_drop_and_phone_queues(&cfg),
            "Cancelling Scan Screen QR must still return changed=true so Notch restores immediately"
        );
        assert!(eng.snip_qr_rx.is_none());
    }

    #[test]
    fn lyrics_intro_before_first_timestamp_shows_music_indicator_not_not_found() {
        let mut engine = LyricsEngine::new();
        engine.seed_for_test(
            "Shreya Ghoshal",
            "Saiyaara",
            "[00:24.50]मैं तेरे कल में हूँ, आज में हूँ\n[00:29.00]मैं तेरी साँसों के साज़ में हूँ\n",
        );
        let data = engine.active_data();
        assert!(data.is_some_and(|d| d.found));

        // At 00:05 (instrumental intro before 00:24.50): must show musical intro indicator & next line, NEVER "No synced lyrics"!
        let (prev0, primary0, next0) = resolve_lyrics_display_triple(data, 5.0, false, 0.0);
        assert!(prev0.is_none());
        assert!(
            primary0.starts_with('♪'),
            "Instrumental intro with loaded synced lyrics must show musical pulse indicator, got: {:?}",
            primary0
        );
        assert!(!primary0.contains("No synced lyrics"));
        assert_eq!(next0, Some("मैं तेरे कल में हूँ, आज में हूँ"));

        // At 00:25 (vocals entered): must show exact first lyric line as primary and second line as next
        let (prev1, primary1, next1) = resolve_lyrics_display_triple(data, 25.0, false, 0.5);
        assert!(prev1.is_none());
        assert_eq!(primary1, "मैं तेरे कल में हूँ, आज में हूँ");
        assert_eq!(next1, Some("मैं तेरी साँसों के साज़ में हूँ"));

        // While loading with no cached track: shows loading copy
        let (_, loading_txt, _) = resolve_lyrics_display_triple(None, 0.0, true, 0.0);
        assert_eq!(loading_txt, tr("Finding synced lyrics…"));

        // Only when genuinely absent & not loading: shows not-found message
        let (_, absent_txt, _) = resolve_lyrics_display_triple(None, 0.0, false, 0.0);
        assert_eq!(absent_txt, tr("No synced lyrics found for this track"));
    }

    #[test]
    fn notch_is_actively_animating_tracks_hover_spring_hud_and_idle() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(!eng.is_actively_animating(), "Resting compact Notch must not claim active animation");

        eng.mouse_inside = true;
        assert!(eng.is_actively_animating(), "Hovered Notch must claim UI-thread priority");
        eng.mouse_inside = false;

        eng.expand_t = 0.42;
        assert!(eng.is_actively_animating(), "Mid-spring expand/collapse must claim UI-thread priority");
        eng.expand_t = 1.0;
        assert!(!eng.is_actively_animating(), "Settled expanded Notch without mouse must not falsely claim active spring");

        eng.hud_t = 0.5;
        assert!(eng.is_actively_animating(), "Fading HUD alert must claim UI-thread priority");
        eng.hud_t = 0.0;

        eng.dragging_seek = true;
        assert!(eng.is_actively_animating(), "Dragging seek bar must claim UI-thread priority");
        eng.dragging_seek = false;
        assert!(!eng.is_actively_animating());
    }

    #[test]
    fn notch_saved_recorder_and_memo_back_button_and_privacy_dots() {
        use crate::notch_creator::SavedRecording;
        use crate::notch_extras::SavedVoiceMemo;

        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.ensure_text_formats(1.0);
        let cw = 580i32;
        let ch = 304i32;
        eng.canvas_w = cw;
        eng.canvas_h = ch;
        eng.dib = DibSurface::new(cw, ch);

        let mut cfg = AppConfig::default();
        cfg.notch_enabled = true;
        cfg.notch_shape = NotchShape::FlushNotch;
        cfg.notch_theme = NotchTheme::ObsidianStudio;
        cfg.notch_idle_mode = NotchIdleMode::SmartActivity;
        cfg.notch_show_weather = true;
        eng.snap.weather_valid = true;
        eng.snap.weather_temp_c = 27.0;
        eng.snap.use_24h = true;

        // 1. Verify Snips tab hides Clear All even when shelf_items is non-empty
        eng.expand_t = 1.0;
        eng.expanded_target = true;
        eng.active_tab = NotchTab::Shelf;
        eng.shelf_items.push(ShelfItem::from_text("hello world"));
        eng.shelf_filter = ShelfFilterTab::Snippets;
        eng.dib_bound = false;
        eng.render_and_present(&cfg);
        assert!(
            eng.find_hit_rect(NotchHit::ShelfClearAll).is_none(),
            "Snips tab must hide Drop Shelf Clear All button"
        );
        assert!(eng.find_hit_rect(NotchHit::ShelfSnippetAddClip).is_some());

        // 2. Verify Recording Saved · MP4 exposes ← Back (CreatorRecDismiss) and returns to Full/Area/Memo!
        eng.active_tab = NotchTab::Tools;
        eng.tools_subview = ToolsSubView::Studio;
        eng.recorder.last_saved = Some(SavedRecording {
            path: std::path::PathBuf::from(r"C:\Temp\demo.mp4"),
            duration_secs: 3,
            bytes: 1_240_000,
            saved_at: Instant::now(),
        });
        eng.dib_bound = false;
        eng.render_and_present(&cfg);
        let rec_back = eng
            .find_hit_rect(NotchHit::CreatorRecDismiss)
            .expect("Recording Saved card must render a clickable ← Back button");
        let rec_snap: Vec<u8> = unsafe {
            std::slice::from_raw_parts(eng.dib.as_ref().unwrap().bits as *const u8, (cw * ch * 4) as usize).to_vec()
        };
        let _ = eng.handle_lbutton_down((rec_back.left + rec_back.right) * 0.5, (rec_back.top + rec_back.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((rec_back.left + rec_back.right) * 0.5, (rec_back.top + rec_back.bottom) * 0.5, &cfg);
        assert!(eng.recorder.last_saved.is_none(), "Clicking ← Back must clear recorder.last_saved");
        eng.dib_bound = false;
        eng.render_and_present(&cfg);
        assert!(eng.find_hit_rect(NotchHit::CreatorRecFull).is_some());
        assert!(eng.find_hit_rect(NotchHit::CreatorRecArea).is_some());
        assert!(eng.find_hit_rect(NotchHit::CreatorVoiceMemoStart).is_some());

        // 3. Verify Memo Saved · WAV exposes ← Back (CreatorVoiceMemoDismiss) and returns cleanly!
        eng.voice_memo.last_saved = Some(SavedVoiceMemo {
            path: std::path::PathBuf::from(r"C:\Temp\memo.wav"),
            duration_secs: 8,
            bytes: 384_044,
        });
        eng.dib_bound = false;
        eng.render_and_present(&cfg);
        let memo_back = eng
            .find_hit_rect(NotchHit::CreatorVoiceMemoDismiss)
            .expect("Memo Saved card must render a clickable ← Back button");
        let memo_snap: Vec<u8> = unsafe {
            std::slice::from_raw_parts(eng.dib.as_ref().unwrap().bits as *const u8, (cw * ch * 4) as usize).to_vec()
        };
        let _ = eng.handle_lbutton_down((memo_back.left + memo_back.right) * 0.5, (memo_back.top + memo_back.bottom) * 0.5);
        let _ = eng.handle_lbutton_up((memo_back.left + memo_back.right) * 0.5, (memo_back.top + memo_back.bottom) * 0.5, &cfg);
        assert!(eng.voice_memo.last_saved.is_none(), "Clicking ← Back must clear voice_memo.last_saved");

        // 4. Verify compact MacBook Notch renders vivid emerald Camera + amber Mic privacy dots cleanly!
        eng.expand_t = 0.0;
        eng.expanded_target = false;
        eng.privacy.cam_active = true;
        eng.privacy.mic_active = true;
        eng.privacy.mic_muted = false;
        eng.dib_bound = false;
        eng.render_and_present(&cfg);
        let compact_live: Vec<u8> = unsafe {
            std::slice::from_raw_parts(eng.dib.as_ref().unwrap().bits as *const u8, (cw * ch * 4) as usize).to_vec()
        };
        let mut green_px = 0usize;
        let mut amber_px = 0usize;
        for px in compact_live.chunks_exact(4) {
            let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
            if a > 200 && g > 180 && r < 110 && b < 160 {
                green_px += 1;
            }
            if a > 200 && r > 200 && g > 120 && b < 110 {
                amber_px += 1;
            }
        }
        assert!(green_px >= 12, "Compact Notch must render visible green Camera dot (got {green_px}px)");
        assert!(amber_px >= 12, "Compact Notch must render visible amber Mic dot (got {amber_px}px)");

        // 5. Verify muted Mic renders crimson dot
        eng.privacy.mic_muted = true;
        eng.dib_bound = false;
        eng.render_and_present(&cfg);
        let compact_muted: Vec<u8> = unsafe {
            std::slice::from_raw_parts(eng.dib.as_ref().unwrap().bits as *const u8, (cw * ch * 4) as usize).to_vec()
        };

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let sw = cw * 2;
            let sh = ch * 2;
            let sheet = DibSurface::new(sw, sh).expect("sheet");
            let dst = unsafe { std::slice::from_raw_parts_mut(sheet.bits as *mut u8, (sw * sh * 4) as usize) };
            for (idx, src) in [&compact_live, &compact_muted, &rec_snap, &memo_snap].into_iter().enumerate() {
                let ox = (idx as i32 % 2) * cw;
                let oy = (idx as i32 / 2) * ch;
                for y in 0..ch {
                    for x in 0..cw {
                        let so = ((y * cw + x) * 4) as usize;
                        let doff = (((oy + y) * sw + (ox + x)) * 4) as usize;
                        let sa = src[so + 3] as u32;
                        let inv = 255 - sa;
                        dst[doff] = (src[so] as u32 + (30 * inv) / 255).min(255) as u8;
                        dst[doff + 1] = (src[so + 1] as u32 + (28 * inv) / 255).min(255) as u8;
                        dst[doff + 2] = (src[so + 2] as u32 + (36 * inv) / 255).min(255) as u8;
                        dst[doff + 3] = 255;
                    }
                }
            }
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let px_bytes = (sw * sh * 4) as usize;
            let mut bmp = Vec::with_capacity(54 + px_bytes);
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&((54 + px_bytes) as u32).to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&54u32.to_le_bytes());
            bmp.extend_from_slice(&40u32.to_le_bytes());
            bmp.extend_from_slice(&sw.to_le_bytes());
            bmp.extend_from_slice(&(-sh).to_le_bytes());
            bmp.extend_from_slice(&1u16.to_le_bytes());
            bmp.extend_from_slice(&32u16.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&(px_bytes as u32).to_le_bytes());
            bmp.extend_from_slice(&[0u8; 16]);
            bmp.extend_from_slice(dst);
            let _ = std::fs::write(p.join("verify_notch_fixes_v229.bmp"), bmp);
        }
    }

    #[test]
    fn notch_free_8_themes_readme_showcase() {
        let mut eng = DynamicNotchEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.canvas_w = 580;
        eng.canvas_h = 304;
        eng.dpi_u = 1.0;
        eng.ensure_text_formats(1.0);
        eng.snap.media.title = "Midnight City (Extended Mix)".to_string();
        eng.snap.media.artist = "M83 · Now Playing".to_string();
        eng.snap.media.is_playing = true;
        eng.snap.timeline = MediaTimeline {
            position_secs: 92.0,
            duration_secs: 243.0,
            can_seek: true,
            updated_at: Instant::now(),
        };
        eng.snap.audio_active = true;
        eng.smooth_bands = [0.65, 0.85, 0.72, 0.55, 0.90, 0.60, 0.45, 0.78, 0.52, 0.40, 0.35, 0.28];
        eng.snap.cc.vol_pct = 68;
        eng.snap.cc.wifi_on = true;
        eng.snap.cc.bt_on = true;
        eng.snap.cc.audio_outputs = vec![
            crate::system_media::AudioOutputDevice {
                id: "dev1".to_string(),
                name: "WH-1000XM5 Stereo".to_string(),
                is_default: true,
            },
        ];
        eng.snap.weather_valid = true;
        eng.snap.weather_temp_c = 26.0;
        eng.snap.weather_cond = "Partly Cloudy".to_string();
        eng.snap.weather_city = "Bengaluru".to_string();
        eng.snap.cpu_pct = 34.0;
        eng.snap.gpu_pct = 48.0;
        eng.snap.ram_pct = 62.0;
        eng.snap.temp_c = 56.0;
        eng.snap.bat_pct = 84.0;
        eng.snap.net_down_mbps = 14.2;
        eng.snap.net_up_mbps = 2.6;
        eng.calc_input = "245 * 18".to_string();
        eng.bt_devices = vec![BtBatteryDevice { name: "AirPods Pro".into(), battery_pct: 85 }];
        eng.picked_swatches = vec![(245, 166, 66), (104, 212, 255), (255, 69, 58)];
        eng.shelf_items.push(ShelfItem::from_text("https://github.com/Shreyas123g/AutumnDeck"));
        eng.shelf_items.push(ShelfItem::from_text("#F5A642"));

        let sheet_w = 1080i32;
        let sheet_h = 1136i32;
        let sheet = DibSurface::new(sheet_w, sheet_h).expect("sheet");
        let rt = eng.dc_rt.clone().expect("rt");
        let d2d = eng.d2d.clone().expect("d2d");
        let tf_lbl = eng.tf_sub_sm.clone().expect("tf_sub_sm");
        let bind_rc = RECT { left: 0, top: 0, right: sheet_w, bottom: sheet_h };

        // All 8 Free Dynamic Notch themes in 2×4 showcase grid with clean labels underneath
        let cases = [
            (NotchTheme::ObsidianStudio,    NotchShape::FlushNotch,     NotchTab::Media,    "1. Obsidian Studio · Flush Notch"),
            (NotchTheme::LiquidGlass,       NotchShape::FloatingIsland, NotchTab::Media,    "2. Liquid Glass · Dynamic Island"),
            (NotchTheme::DotMatrix,         NotchShape::FlushNotch,     NotchTab::Tools,    "3. Dot Matrix · Flush Notch"),
            (NotchTheme::HorologyTitanium,  NotchShape::FloatingIsland, NotchTab::Tools,    "4. Horology Titanium · Island"),
            (NotchTheme::ChronoLcd,         NotchShape::FloatingIsland, NotchTab::Media,    "5. Chrono LCD · Retro Instrument"),
            (NotchTheme::KineticAurora,     NotchShape::FloatingIsland, NotchTab::Calendar, "6. Kinetic Aurora · Live Plasma"),
            (NotchTheme::ChromaLiquidMetal, NotchShape::FloatingIsland, NotchTab::Shelf,    "7. Chroma Liquid Metal · Chrome"),
            (NotchTheme::SakuraRoseFrost,   NotchShape::FloatingIsland, NotchTab::Media,    "8. Sakura Rose Frost · Light Glass"),
        ];

        unsafe {
            rt.BindDC(sheet.mem_dc, &bind_rc).expect("BindDC");
            rt.BeginDraw();
            rt.Clear(Some(&rgba(16, 19, 28, 1.0)));
            let br_lbl = rt.CreateSolidColorBrush(&rgba(226, 232, 242, 0.94), None).expect("br");

            for (idx, (theme, shape, tab, caption)) in cases.into_iter().enumerate() {
                let col = (idx % 2) as f32;
                let row = (idx / 2) as f32;
                let ox = 28.0 + col * 524.0;
                let oy = 22.0 + row * 278.0;
                let mut cfg = AppConfig::default();
                cfg.notch_enabled = true;
                cfg.notch_theme = theme;
                cfg.notch_shape = shape;
                eng.active_tab = tab;
                eng.tab_slide_t = tab.idx() as f32;
                eng.expand_t = 1.0;
                eng.expanded_target = true;
                eng.shelf_filter = ShelfFilterTab::All;
                eng.privacy.cam_active = idx == 0;
                eng.privacy.mic_active = idx == 0 || idx == 3;
                eng.privacy.mic_muted = idx == 3;
                let r = D2D_RECT_F { left: ox, top: oy, right: ox + 500.0, bottom: oy + 232.0 };
                let accent = resolve_notch_accent(&cfg, &eng.snap.palette, eng.cover_accent_rgb, true);
                draw_notch_shell(
                    &d2d, &rt, r, 26.0, shape == NotchShape::FlushNotch, 1.0,
                    theme, accent, &eng.snap.palette, false, 1.2, 0.75, false, false, false,
                );
                eng.draw_expanded_content(&rt, r, 1.0, &cfg, accent, 1.0, false, false);
                draw_d2d_text(
                    &rt,
                    caption,
                    &tf_lbl,
                    D2D_RECT_F { left: ox, top: oy + 238.0, right: ox + 500.0, bottom: oy + 262.0 },
                    &br_lbl,
                );
            }
            rt.EndDraw(None, None).expect("EndDraw");
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let px_bytes = (sheet_w * sheet_h * 4) as usize;
            let raw = unsafe { std::slice::from_raw_parts(sheet.bits as *const u8, px_bytes) };
            let mut bmp = Vec::with_capacity(54 + px_bytes);
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&((54 + px_bytes) as u32).to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&54u32.to_le_bytes());
            bmp.extend_from_slice(&40u32.to_le_bytes());
            bmp.extend_from_slice(&sheet_w.to_le_bytes());
            bmp.extend_from_slice(&(-sheet_h).to_le_bytes());
            bmp.extend_from_slice(&1u16.to_le_bytes());
            bmp.extend_from_slice(&32u16.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&(px_bytes as u32).to_le_bytes());
            bmp.extend_from_slice(&[0u8; 16]);
            bmp.extend_from_slice(raw);
            let _ = std::fs::write(p.join("themes_dynamic_notch_free.bmp"), bmp);
        }
    }
}
