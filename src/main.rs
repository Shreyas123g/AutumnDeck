#![windows_subsystem = "windows"]

mod ai_depth;
mod catalog_submit;
mod config;
mod dcomp_surface;
mod declarative_skin;
mod desktop_widgets;
mod diagnostics;
mod dock_themes;
mod dot_matrix_widgets;
mod dynamic_notch;
mod flagship_widgets;
mod glass_menu;
mod global_menu;
mod horology_pbr;
mod horology_widgets;
mod i18n;
mod kinetic_widgets;
mod liquid_backdrop;
mod live_wallpaper_atlases;
mod live_wallpaper_bakers_hd;
mod live_wallpaper_cosmos;
mod live_wallpaper_geo_earth;
#[cfg(feature = "store-plus")]
mod live_wallpaper_plus;
mod live_wallpaper_shaders;
mod live_wallpaper_shaders_ext;
mod live_wallpaper_shaders_ext2;
mod live_wallpaper_stellarium;
mod mac_dock;
mod notch_convert;
mod notch_creator;
mod notch_extras;
mod notch_feeds;
mod notch_gpu_engine;
mod notch_gpu_shaders;
mod notch_plus_assets;
mod notch_plus_hud;
mod notch_plus_pbr;
mod notch_plus_skins;
mod notch_pro;
mod notch_utils;
mod online_catalog;
mod online_wallpapers;
#[cfg(feature = "store-plus")]
mod plus_packs;
mod rainmeter_skins;
mod realistic_pbr;
mod settings_ui;
mod smart_rules;
mod soundscapes;
mod spatial_photo_engine;
mod spotlight;
#[cfg(feature = "store-plus")]
mod store_addon;
mod suites;
mod system_media;
mod taskbar_hide;
mod taskbar_styler;
mod theme;
mod updater;
mod video_wallpaper;
mod widgets_extra;
mod widgets_phase2;
mod window_fx;

use std::fs;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, RECT, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateBitmap, CreateDIBSection, DeleteObject, EndPaint, FillRect, GetStockObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLACK_BRUSH, DIB_RGB_COLORS, HBITMAP, HBRUSH, HGDIOBJ,
    PAINTSTRUCT,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, OpenEventW, OpenProcess, ReleaseMutex, SetEvent,
    TerminateProcess, WaitForSingleObject, EVENT_ALL_ACCESS, INFINITE, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetAncestor,
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongW,
    GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible, KillTimer, PostMessageW,
    PostQuitMessage,
    RegisterClassExW, RegisterWindowMessageW, SendMessageTimeoutW, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage, GA_ROOT, GWL_EXSTYLE, GWL_STYLE,
    HICON, HMENU, HWND_TOP, ICONINFO, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG,
    SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_MINIMIZE, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_QUERYENDSESSION,
    WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_CHILD, WS_EX_TOOLWINDOW, WS_POPUP,
};

use config::{
    flush_pending_config_save, get_native_autohide, load_config, save_config_async,
    start_explorer_pref_watcher, to_wide, AppConfig, MacDockHideMode, PillMode, TaskbarMode,
};
use mac_dock::{MacDockAction, MacDockEngine};
use settings_ui::{SettingsCommand, SettingsController, StudioTab, WidgetPage};
use system_media::CcAction;
use taskbar_hide::{
    has_maximized_or_fullscreen_window, is_fullscreen_game_or_app_active,
    is_monitor_covered_for_desktop, is_shell_flyout_active, TaskbarEdge, TaskbarHider,
};
use taskbar_styler::TaskbarStyler;

const WM_APP_TRAY: u32 = WM_APP + 1;
const WM_APP_TOGGLE_HIDE: u32 = WM_APP + 10;
const WM_APP_FORCE_HIDE: u32 = WM_APP + 11;
const WM_APP_FORCE_SHOW: u32 = WM_APP + 12;
const WM_APP_OPEN_SETTINGS: u32 = WM_APP + 13;
const WM_APP_QUIT: u32 = WM_APP + 14;
const WM_APP_SCHED_EVAL: u32 = WM_APP + 15;
const WM_APP_TASKBAR_SHOW_EVT: u32 = WM_APP + 16;
const WM_APP_PILLS_READY: u32 = WM_APP + 17;
const WM_APP_PING: u32 = WM_APP + 18;
const WM_APP_WIDGET_CLOCK_24H: u32 = WM_APP + 19;
const WM_APP_ENSURE_WIDGETS_Z: u32 = WM_APP + 20;
const WM_APP_WIDGETS_SYNC: u32 = WM_APP + 21;
const WM_APP_MEDIA_REDRAW: u32 = WM_APP + 22;
const WM_APP_TAP_READY: u32 = WM_APP + 23;
const WM_APP_DEFERRED_INIT: u32 = WM_APP + 24;
const WM_APP_PALETTE_UPDATED: u32 = WM_APP + 25;
const WM_APP_EXPLORER_PREF_CHANGED: u32 = WM_APP + 26;
const WM_APP_MAC_DOCK_SYNC: u32 = WM_APP + 27;
const WM_APP_VIZ_WAKE: u32 = WM_APP + 28;
const WM_APP_EXPORT_LOGS: u32 = WM_APP + 29;
const WM_APP_OPEN_ONBOARDING: u32 = WM_APP + 30;
const WM_APP_DOCK_ICON_READY: u32 = WM_APP + 31;
const WM_APP_WP_STATE_CHANGED: u32 = WM_APP + 32;
const WM_APP_DUPLICATE_LAUNCH: u32 = WM_APP + 35;
const WM_APP_UPDATE_STATE: u32 = WM_APP + 36;
#[cfg(feature = "store-plus")]
const WM_APP_PLUS_STATE: u32 = WM_APP + 37;
const WM_APP_AI_DEPTH_STATE: u32 = WM_APP + 38;
const WM_APP_WIN_MIN_FX: u32 = WM_APP + 39;
const WM_APP_SPOTLIGHT_ACTION: u32 = WM_APP + 40;
const WM_APP_TRAY_OVERFLOW_FALLBACK: u32 = mac_dock::WM_APP_TRAY_OVERFLOW_FALLBACK;
const WM_APP_TRAY_OVERFLOW_DONE: u32 = mac_dock::WM_APP_TRAY_OVERFLOW_DONE;

const TIMER_SETTLE_HIDE: usize = 101;
const TIMER_EVAL_DEBOUNCE: usize = 102;
const TIMER_EDGE_PEEK: usize = 103;
const TIMER_ENSURE_TASKBAR: usize = 104;
const TIMER_PILL_SYNC: usize = 105;
const TIMER_PILL_RECHECK_1: usize = 106;
const TIMER_PILL_RECHECK_2: usize = 107;
const TIMER_WIDGETS_TICK: usize = 108;
const TIMER_VIZ_TICK: usize = 109;
const TIMER_BOOT_SETTLE: usize = 110;
const TIMER_PILL_RECHECK_3: usize = 111;
const TIMER_DOCK_TICK: usize = 112;
const TIMER_BOOT_WP: usize = 113;
const TIMER_DOCK_SYNC_DEBOUNCE: usize = 114;
const TIMER_CONFIG_SAVE_DEBOUNCE: usize = 115;
const TIMER_DISPLAY_SETTLE: usize = 116;
const TIMER_AUTO_UPDATE: usize = 117;
const TIMER_NOTCH_TICK: usize = 118;

static DOCK_SYNC_QUEUED: AtomicBool = AtomicBool::new(false);
static EVAL_SCHED_QUEUED: AtomicBool = AtomicBool::new(false);
static WIDGETS_Z_QUEUED: AtomicBool = AtomicBool::new(false);
static LAST_FG_LOC_EVAL_MS: AtomicU64 = AtomicU64::new(0);

const HOTKEY_TOGGLE_ID: i32 = 1;
const HOTKEY_EYEDROPPER_ID: i32 = 3;
const HOTKEY_PRIVACY_CLOAK_ID: i32 = 4;
const HOTKEY_SPOTLIGHT_ID: i32 = 5;
const VK_T: u32 = 0x54;
const VK_C: u32 = 0x43;
const VK_H: u32 = 0x48;
const VK_SPACE: u32 = 0x20;

const TRAY_ICON_ID: u32 = 1001;
const IDM_TRAY_TASKBAR_ENABLED: usize = 3000;
const IDM_TRAY_TOGGLE_NOW: usize = 3001;
const IDM_TRAY_MODE_SMART: usize = 3002;
const IDM_TRAY_MODE_HOVER: usize = 3003;
const IDM_TRAY_MODE_STEALTH: usize = 3004;
const IDM_TRAY_MODE_ALWAYS: usize = 3005;
const IDM_TRAY_PILL_SPLIT: usize = 3010;
const IDM_TRAY_PILL_UNIFIED: usize = 3011;
const IDM_TRAY_PILL_FULL: usize = 3012;
const IDM_TRAY_PILL_NATIVE: usize = 3013;
const IDM_TRAY_AMBER_RIM: usize = 3014;
const IDM_TRAY_DESKTOP_WIDGETS: usize = 3015;
const IDM_TRAY_WIDGETS_LOCK: usize = 3016;
const IDM_TRAY_SHOW_MUSIC: usize = 3017;
const IDM_TRAY_SHOW_CC: usize = 3018;
const IDM_TRAY_VIDEO_WALLPAPER: usize = 3019;
const IDM_TRAY_GAME_MODE: usize = 3020;
const IDM_TRAY_EXPORT_LOGS: usize = 3021;
const IDM_TRAY_ONBOARDING: usize = 3022;
const IDM_TRAY_APP_SETTINGS: usize = 3023;
const IDM_TRAY_NOTCH: usize = 3024;
const IDM_TRAY_WIDGETS_MON_BASE: usize = 3060;
const IDM_TRAY_SETTINGS: usize = 3008;
const IDM_TRAY_QUIT: usize = 3009;

const EVENT_OBJECT_SHOW: u32 = 0x8002;
const EVENT_OBJECT_HIDE: u32 = 0x8003;
const EVENT_OBJECT_REORDER: u32 = 0x8004;
const EVENT_OBJECT_LOCATIONCHANGE: u32 = 0x800B;
const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const EVENT_SYSTEM_MOVESIZEEND: u32 = 0x000B;
const EVENT_SYSTEM_MINIMIZESTART: u32 = 0x0016;
const EVENT_SYSTEM_MINIMIZEEND: u32 = 0x0017;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;
const WM_POWERBROADCAST_MSG: u32 = 0x0218;
const PBT_APMRESUMESUSPEND_WP: usize = 0x0007;
const PBT_APMRESUMEAUTOMATIC_WP: usize = 0x0012;
const WM_WTSSESSION_CHANGE_MSG: u32 = 0x02B1;
const WTS_CONSOLE_CONNECT_WP: usize = 0x1;
const WTS_REMOTE_CONNECT_WP: usize = 0x3;
const WTS_SESSION_UNLOCK_WP: usize = 0x8;
const NOTIFY_FOR_THIS_SESSION: u32 = 0;

fn register_wts_session_notification(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        let Ok(hmod) = LoadLibraryW(w!("wtsapi32.dll")) else {
            return false;
        };
        let Some(fp) = GetProcAddress(hmod, windows::core::s!("WTSRegisterSessionNotification")) else {
            return false;
        };
        let func: unsafe extern "system" fn(HWND, u32) -> i32 = std::mem::transmute(fp);
        func(hwnd, NOTIFY_FOR_THIS_SESSION) != 0
    }
}

fn unregister_wts_session_notification(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let Ok(hmod) = LoadLibraryW(w!("wtsapi32.dll")) else {
            return;
        };
        if let Some(fp) = GetProcAddress(hmod, windows::core::s!("WTSUnRegisterSessionNotification")) {
            let func: unsafe extern "system" fn(HWND) -> i32 = std::mem::transmute(fp);
            let _ = func(hwnd);
        }
    }
}

fn is_power_resume_event(wparam: usize) -> bool {
    matches!(wparam, PBT_APMRESUMESUSPEND_WP | PBT_APMRESUMEAUTOMATIC_WP)
}

fn is_session_unlock_or_connect_event(wparam: usize) -> bool {
    matches!(
        wparam,
        WTS_SESSION_UNLOCK_WP | WTS_CONSOLE_CONNECT_WP | WTS_REMOTE_CONNECT_WP
    )
}

struct AppState {
    hidden_hwnd: HWND,
    config: AppConfig,
    hider: TaskbarHider,
    styler: TaskbarStyler,
    mac_dock: MacDockEngine,
    notch: dynamic_notch::DynamicNotchEngine,
    spotlight: spotlight::SpotlightEngine,
    settings: SettingsController,
    widgets: desktop_widgets::DesktopWidgets,
    wallpaper: video_wallpaper::VideoWallpaperEngine,
    updater: updater::UpdateManager,
    #[cfg(feature = "store-plus")]
    plus: store_addon::PlusManager,
    soundscape: soundscapes::SoundscapeEngine,
    last_smart_decision: smart_rules::SmartRuleDecision,
    tray_icon: HICON,
    taskbar_created_msg: u32,
    peek_leave_ticks: u8,
    preview_hold_ticks: u8,
    boot_settle_ticks: u8,
    boot_wp_pending: bool,
    settle_hide_retries: u8,
    wts_registered: bool,
    viz_timer_ms: u32,
    dock_timer_ms: u32,
    notch_timer_ms: u32,
    dock_hi_res_timer: bool,
    game_mode_active: bool,
    on_battery_or_saver: bool,
    external_app_focused: bool,
    last_dock_reserves: Vec<(RECT, taskbar_hide::TaskbarEdge, i32)>,
    last_workarea_watchdog: Instant,
    shutting_down: bool,
    os_session_ending: bool,
    maintenance_ticks: u32,
    self_workarea_broadcast_until: Option<Instant>,
    mode_switch_settle_until: Option<Instant>,
    last_eval_recheck: Option<Instant>,
    last_applied_24h: bool,
    launch_tick: u64,
    last_open_update_check_epoch: u64,
    #[cfg(feature = "store-plus")]
    playlist_last_advance: Instant,
    #[cfg(feature = "store-plus")]
    playlist_shuffle_counter: u64,
    #[cfg(feature = "store-plus")]
    playlist_queued_next: Option<String>,
    started_silent_or_logon: bool,
    config_dirty: bool,
    clean_exit_event: HANDLE,
    hooks: [HWINEVENTHOOK; 5],
}

fn is_minimized_cli_flag(args: &[String]) -> bool {
    args.iter()
        .any(|a| a.eq_ignore_ascii_case("--minimized") || a.eq_ignore_ascii_case("--start-minimized"))
}

fn resolve_deferred_init_windows(
    minimized_cli: bool,
    open_onboarding_cli: bool,
    open_settings_cli: bool,
    onboarding_done: bool,
) -> (bool, bool) {
    if minimized_cli && !open_onboarding_cli && !open_settings_cli {
        return (false, false);
    }
    let open_onboarding = open_onboarding_cli || !onboarding_done;
    let open_settings = open_settings_cli && !open_onboarding;
    (open_onboarding, open_settings)
}

fn should_suppress_duplicate_popup(
    dup_minimized: bool,
    dup_open_settings: bool,
    dup_open_onboarding: bool,
    primary_start_minimized: bool,
    primary_silent_or_logon: bool,
    elapsed_since_start_ms: u64,
    os_uptime_ms: u64,
) -> bool {
    if dup_open_settings || dup_open_onboarding {
        return false;
    }
    if dup_minimized {
        return true;
    }
    primary_start_minimized
        && elapsed_since_start_ms < 25_000
        && (primary_silent_or_logon || os_uptime_ms < 120_000)
}

impl AppState {
    fn unhook_all(&mut self) {
        unsafe {
            for h in &mut self.hooks {
                if !h.0.is_null() {
                    let _ = UnhookWinEvent(*h);
                    *h = HWINEVENTHOOK::default();
                }
            }
        }
        if self.wts_registered {
            unregister_wts_session_notification(self.hidden_hwnd);
            self.wts_registered = false;
        }
    }
}

static mut GLOBAL_STATE_PTR: *mut AppState = null_mut();

impl Drop for AppState {
    fn drop(&mut self) {
        if self.os_session_ending {
            fast_os_session_shutdown(self);
        } else {
            restore_on_exit(self);
        }
        if !self.clean_exit_event.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.clean_exit_event);
            }
            self.clean_exit_event = HANDLE::default();
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn SetConsoleCtrlHandler(
        handler_routine: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
}

fn run_emergency_restore(allow_explorer_restart: bool) -> bool {
    let mut need_explorer = TaskbarStyler::emergency_restore_taskbar_surface();
    TaskbarHider::emergency_restore_windows_taskbar();
    if unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }
        .map(|hw| !hw.0.is_null() && !TaskbarHider::is_main_taskbar_visible())
        .unwrap_or(false)
    {
        need_explorer = true;
    }
    if allow_explorer_restart && need_explorer {
        TaskbarStyler::restart_shell_explorer_for_restore();
        return true;
    }
    false
}

unsafe extern "system" fn console_ctrl_handler(ctrl_type: u32) -> i32 {
    diagnostics::guard_ffi("console_ctrl_handler", || 0, || console_ctrl_handler_inner(ctrl_type))
}

unsafe fn console_ctrl_handler_inner(ctrl_type: u32) -> i32 {
    const CTRL_LOGOFF_EVENT: u32 = 5;
    const CTRL_SHUTDOWN_EVENT: u32 = 6;
    if matches!(ctrl_type, 0 | 1 | 2 | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT) {
        let is_os_exit = matches!(ctrl_type, CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT);
        if !GLOBAL_STATE_PTR.is_null() {
            let st = &mut *GLOBAL_STATE_PTR;
            if !st.clean_exit_event.0.is_null() {
                let _ = SetEvent(st.clean_exit_event);
            }
            if is_os_exit {
                st.os_session_ending = true;
                taskbar_hide::mark_os_session_ending();
            }
            let hw = st.hidden_hwnd;
            if !hw.0.is_null() {
                let _ = PostMessageW(Some(hw), WM_APP_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if !is_os_exit {
            run_emergency_restore(false);
        }
    }
    0
}

fn parse_watchdog_arg() -> Option<u32> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a.eq_ignore_ascii_case("--watchdog") {
            if let Some(pid_s) = args.next() {
                if let Ok(pid) = pid_s.parse::<u32>() {
                    return Some(pid);
                }
            }
        }
    }
    None
}

fn run_watchdog(ppid: u32) {
    let ev_name = format!("Local\\AutumnDeckCleanExit_{}", ppid);
    let ev_w = to_wide(&ev_name);
    unsafe {
        let h_clean = OpenEventW(EVENT_ALL_ACCESS, false, PCWSTR(ev_w.as_ptr())).unwrap_or_default();
        if let Ok(h_proc) = OpenProcess(PROCESS_SYNCHRONIZE, false, ppid) {
            if !h_proc.0.is_null() {
                let _ = WaitForSingleObject(h_proc, INFINITE);
                let _ = CloseHandle(h_proc);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(35));
        let clean = !h_clean.0.is_null() && WaitForSingleObject(h_clean, 0) == WAIT_OBJECT_0;
        if !h_clean.0.is_null() {
            let _ = CloseHandle(h_clean);
        }
        if !clean {
            let restarted = run_emergency_restore(true);
            let path = config::status_snapshot_path();
            let _ = fs::write(
                path,
                format!(
                    "tag=WATCHDOG_RESTORE ppid={} watchdog_pid={} explorer_restarted={}\r\n",
                    ppid,
                    std::process::id(),
                    restarted
                ),
            );
        }
    }
}

fn build_watchdog_target(exe_dir: &std::path::Path, ppid: u32, portable: bool) -> (std::path::PathBuf, Vec<String>) {
    let helper = exe_dir.join("AutumnWatchdog.exe");
    let ppid_s = ppid.to_string();
    if helper.is_file() {
        let args = if portable {
            vec!["--portable".to_string(), "--watch".to_string(), ppid_s]
        } else {
            vec!["--watch".to_string(), ppid_s]
        };
        (helper, args)
    } else {
        let self_exe = exe_dir.join("AutumnDeck.exe");
        let args = if portable {
            vec!["--portable".to_string(), "--watchdog".to_string(), ppid_s]
        } else {
            vec!["--watchdog".to_string(), ppid_s]
        };
        (self_exe, args)
    }
}

const WD_STATE_PENDING: u8 = 0;
const WD_STATE_COM_EXECUTING: u8 = 1;
const WD_STATE_COM_DONE: u8 = 2;
const WD_STATE_FALLBACK_CLAIMED: u8 = 3;

fn try_claim_watchdog_slot(gate: &std::sync::atomic::AtomicU8, from_com: bool) -> bool {
    let next = if from_com {
        WD_STATE_COM_EXECUTING
    } else {
        WD_STATE_FALLBACK_CLAIMED
    };
    gate.compare_exchange(WD_STATE_PENDING, next, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

fn is_explorer_desktop_responsive() -> bool {
    unsafe {
        let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null()) else {
            return false;
        };
        if progman.0.is_null() {
            return false;
        }
        let mut res = 0usize;
        SendMessageTimeoutW(
            progman,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            120,
            Some(&mut res),
        )
        .0 != 0
    }
}

fn launch_via_explorer_desktop_gated(
    exe: &std::path::Path,
    args: &str,
    work_dir: &std::path::Path,
    gate: &std::sync::atomic::AtomicU8,
) -> bool {
    use windows::core::{Interface, BSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoUninitialize, IServiceProvider, CLSCTX_LOCAL_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::{
        IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellView, IShellWindows,
        SID_STopLevelBrowser, ShellWindows, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH,
    };

    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        struct ComDrop(bool);
        impl Drop for ComDrop {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { CoUninitialize(); }
                }
            }
        }
        let _guard = ComDrop(com_ok);

        let Ok(shell_windows) =
            CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_LOCAL_SERVER)
        else {
            return false;
        };
        let empty = VARIANT::default();
        let mut desktop_hwnd = 0i32;
        let Ok(disp) = shell_windows.FindWindowSW(
            &empty,
            &empty,
            SWC_DESKTOP,
            &mut desktop_hwnd,
            SWFO_NEEDDISPATCH,
        ) else {
            return false;
        };
        let Ok(sp) = disp.cast::<IServiceProvider>() else {
            return false;
        };
        let Ok(browser) = sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) else {
            return false;
        };
        let Ok(view) = browser.QueryActiveShellView() else {
            return false;
        };
        let view_obj: IShellView = view;
        let Ok(folder_disp) = view_obj.GetItemObject::<windows::Win32::System::Com::IDispatch>(
            SVGIO_BACKGROUND,
        ) else {
            return false;
        };
        let Ok(folder_view) = folder_disp.cast::<IShellFolderViewDual>() else {
            return false;
        };
        let Ok(app_disp) = folder_view.Application() else {
            return false;
        };
        let Ok(shell_disp) = app_disp.cast::<IShellDispatch2>() else {
            return false;
        };

        if !try_claim_watchdog_slot(gate, true) {
            return false;
        }
        let file_b = BSTR::from(exe.to_string_lossy().as_ref());
        let args_v = VARIANT::from(BSTR::from(args));
        let dir_v = VARIANT::from(BSTR::from(work_dir.to_string_lossy().as_ref()));
        let op_v = VARIANT::from(BSTR::from("open"));
        let show_v = VARIANT::from(0i32); // SW_HIDE
        let ok = shell_disp
            .ShellExecute(&file_b, &args_v, &dir_v, &op_v, &show_v)
            .is_ok();
        if ok {
            gate.store(WD_STATE_COM_DONE, Ordering::Release);
        }
        ok
    }
}

fn should_use_explorer_com_for_watchdog(target: &std::path::Path, is_msix: bool) -> bool {
    !is_msix && !taskbar_styler::is_packaged_windowsapps_path(target)
}

fn spawn_detached_exe(
    exe: &std::path::Path,
    args: &[&str],
    work_dir: Option<&std::path::Path>,
    allow_breakaway: bool,
) {
    use std::os::windows::process::CommandExt;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x01000000;
    const DETACHED_PROCESS: u32 = 0x00000008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let base_flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
    if allow_breakaway {
        let mut cmd = std::process::Command::new(exe);
        cmd.args(args);
        if let Some(dir) = work_dir {
            cmd.current_dir(dir);
        }
        if cmd
            .creation_flags(CREATE_BREAKAWAY_FROM_JOB | base_flags)
            .spawn()
            .is_ok()
        {
            return;
        }
    }
    let mut fb = std::process::Command::new(exe);
    fb.args(args);
    if let Some(dir) = work_dir {
        fb.current_dir(dir);
    }
    let _ = fb.creation_flags(base_flags).spawn();
}

fn spawn_watchdog() -> HANDLE {
    let pid = std::process::id();
    let ev_name = format!("Local\\AutumnDeckCleanExit_{}", pid);
    let ev_w = to_wide(&ev_name);
    let h_ev = unsafe {
        CreateEventW(None, true, false, PCWSTR(ev_w.as_ptr())).unwrap_or_default()
    };
    let is_msix = config::is_msix_packaged();
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(exe_dir) = cur_exe.parent() {
            let (target_exe, arg_vec) =
                build_watchdog_target(exe_dir, pid, config::portable_cli_flag());
            let target = if target_exe.is_file() {
                target_exe
            } else {
                cur_exe.clone()
            };
            let args_joined = arg_vec.join(" ");
            let mut launched_by_explorer = false;
            // Launch AutumnWatchdog via Explorer Desktop Shell COM (`IShellDispatch2::ShellExecute`)
            // ONLY on unpackaged desktop installs (`Portable` / `Inno Setup`) when Explorer Desktop
            // responds cleanly. In Microsoft Store / MSIX (`WindowsApps`), Explorer lacks package
            // ACL rights on raw `C:\Program Files\WindowsApps\...` paths and pops up a misleading
            // "Windows cannot access the specified device, path, or file" error dialog — whereas
            // spawning directly via `CreateProcessW` inside our package token succeeds silently!
            if should_use_explorer_com_for_watchdog(&target, is_msix)
                && is_explorer_desktop_responsive()
            {
                use std::sync::{
                    atomic::AtomicU8,
                    mpsc,
                    Arc,
                };
                let gate = Arc::new(AtomicU8::new(WD_STATE_PENDING));
                let gate_bg = Arc::clone(&gate);
                let target_bg = target.clone();
                let args_bg = args_joined.clone();
                let dir_bg = exe_dir.to_path_buf();
                let (tx, rx) = mpsc::channel();
                let _ = std::thread::Builder::new()
                    .name("autumn-wd-com".to_string())
                    .spawn(move || {
                        let ok = launch_via_explorer_desktop_gated(
                            &target_bg,
                            &args_bg,
                            &dir_bg,
                            &gate_bg,
                        );
                        let _ = tx.send(ok);
                    });
                match rx.recv_timeout(Duration::from_millis(350)) {
                    Ok(true) => launched_by_explorer = true,
                    Ok(false) => {}
                    Err(_) => {
                        if !try_claim_watchdog_slot(&gate, false) {
                            // COM thread just entered ShellExecute; give it a brief window to finish.
                            if let Ok(true) = rx.recv_timeout(Duration::from_millis(350)) {
                                launched_by_explorer = true;
                            }
                        }
                    }
                }
            }
            if !launched_by_explorer {
                let arg_refs: Vec<&str> = arg_vec.iter().map(|s| s.as_str()).collect();
                let allow_breakaway = should_use_explorer_com_for_watchdog(&target, is_msix);
                let wd_dir = if allow_breakaway {
                    Some(exe_dir)
                } else {
                    None
                };
                spawn_detached_exe(&target, &arg_refs, wd_dir, allow_breakaway);
            }
            return h_ev;
        }
    }
    let ppid_s = pid.to_string();
    if config::portable_cli_flag() {
        TaskbarStyler::spawn_detached_self(&["--portable", "--watchdog", &ppid_s]);
    } else {
        TaskbarStyler::spawn_detached_self(&["--watchdog", &ppid_s]);
    }
    h_ev
}

fn is_instance_alive(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let mut res = 0usize;
    unsafe {
        if IsHungAppWindow(hwnd).as_bool() {
            return false;
        }
        SendMessageTimeoutW(
            hwnd,
            WM_APP_PING,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            100,
            Some(&mut res),
        )
        .0 != 0
            && res == 1
    }
}

fn main() {
    let cli_args: Vec<String> = std::env::args().collect();
    let minimized_on_start = is_minimized_cli_flag(&cli_args);
    let open_settings_on_start = cli_args.iter().any(|a| a.eq_ignore_ascii_case("--settings"));
    let open_onboarding_on_start = cli_args.iter().any(|a| a.eq_ignore_ascii_case("--onboarding"));
    if cli_args.iter().any(|a| a.eq_ignore_ascii_case("--portable")) {
        config::set_portable_cli_flag(true);
    }
    if let Some(ppid) = parse_watchdog_arg() {
        run_watchdog(ppid);
        return;
    }

    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        diagnostics::log_panic_report(info);
        if !diagnostics::is_inside_ffi_panic_guard() {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_emergency_restore(false);
            }));
        }
        prev_hook(info);
    }));
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), 1);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = OleInitialize(None);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    if let Some(exit_now) = handle_cli_ipc() {
        if exit_now {
            unsafe {
                CoUninitialize();
            }
            return;
        }
    }

    let mut mutex_handle = HANDLE::default();
    let mut owns_mutex = false;
    unsafe {
        if let Ok(hm) = CreateMutexW(None, true, w!("Global\\AutumnDeckV5Mutex")) {
            mutex_handle = hm;
            if GetLastError() != ERROR_ALREADY_EXISTS {
                owns_mutex = true;
            } else {
                // Wait cleanly if a closing instance is still finishing exit, instead of dying silently.
                for _ in 0..20 {
                    if let Ok(existing) = FindWindowW(w!("AutumnDeckHiddenWnd"), PCWSTR::null()) {
                        if !existing.0.is_null() && is_instance_alive(existing) {
                            if !minimized_on_start || open_settings_on_start || open_onboarding_on_start {
                                let dup_msg = if open_settings_on_start {
                                    WM_APP_OPEN_SETTINGS
                                } else if open_onboarding_on_start {
                                    WM_APP_OPEN_ONBOARDING
                                } else {
                                    WM_APP_DUPLICATE_LAUNCH
                                };
                                let _ = PostMessageW(Some(existing), dup_msg, WPARAM(0), LPARAM(0));
                            }
                            let _ = CloseHandle(mutex_handle);
                            CoUninitialize();
                            return;
                        }
                    }
                    let wr = WaitForSingleObject(mutex_handle, 45);
                    if wr == WAIT_OBJECT_0 || wr == WAIT_ABANDONED {
                        owns_mutex = true;
                        break;
                    }
                }
                if !owns_mutex {
                    if let Ok(existing) = FindWindowW(w!("AutumnDeckHiddenWnd"), PCWSTR::null()) {
                        if !existing.0.is_null() && is_instance_alive(existing) {
                            if !minimized_on_start || open_settings_on_start || open_onboarding_on_start {
                                let dup_msg = if open_settings_on_start {
                                    WM_APP_OPEN_SETTINGS
                                } else if open_onboarding_on_start {
                                    WM_APP_OPEN_ONBOARDING
                                } else {
                                    WM_APP_DUPLICATE_LAUNCH
                                };
                                let _ = PostMessageW(Some(existing), dup_msg, WPARAM(0), LPARAM(0));
                            }
                            let _ = CloseHandle(mutex_handle);
                            CoUninitialize();
                            return;
                        }
                    }
                }
            }
        }
    }

    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };

    register_hidden_class(hinst);
    taskbar_styler::register_styler_classes(hinst, global_wnd_proc);
    mac_dock::register_mac_dock_class(hinst, global_wnd_proc);
    dynamic_notch::register_notch_class(hinst, global_wnd_proc);
    settings_ui::register_settings_class(hinst, global_wnd_proc);

    let Ok(hidden_hwnd) = (unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("AutumnDeckHiddenWnd"),
            w!("AutumnDeckController"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst),
            None,
        )
    }) else {
        diagnostics::record_event("BOOT_ERR", "CreateWindowExW failed for hidden controller");
        unsafe {
            if !mutex_handle.0.is_null() {
                if owns_mutex {
                    let _ = ReleaseMutex(mutex_handle);
                }
                let _ = CloseHandle(mutex_handle);
            }
            CoUninitialize();
        }
        return;
    };

    config::migrate_legacy_appdata_if_needed();
    let mut config = load_config();
    i18n::set_active_language(config.app_language);
    config.app_launch_count = config.app_launch_count.saturating_add(1);
    if config::is_msix_packaged()
        && !config.store_review_dismissed
        && config.app_launch_count <= config::STORE_RATING_MIN_LAUNCHES
    {
        save_config_async(&config);
    }
    let mut hider = TaskbarHider::new();
    hider.include_secondary = config.secondary_display_enabled;
    let styler = TaskbarStyler::new(hinst, hidden_hwnd, WM_APP_PILLS_READY, WM_APP_TAP_READY);
    let mut mac_dock = MacDockEngine::new(hinst);
    mac_dock.set_notify_target(hidden_hwnd, WM_APP_DOCK_ICON_READY);
    let notch = dynamic_notch::DynamicNotchEngine::new(hinst);
    let mut settings = SettingsController::new(hinst);
    let updater = updater::UpdateManager::new(hidden_hwnd, WM_APP_UPDATE_STATE);
    settings.set_update_snapshot(updater.snapshot());
    #[cfg(feature = "store-plus")]
    let plus = {
        let p = store_addon::PlusManager::new(hidden_hwnd, WM_APP_PLUS_STATE);
        settings.set_plus_snapshot(p.snapshot());
        notch_gpu_engine::spawn_background_prewarm();
        p
    };
    let soundscape = soundscapes::SoundscapeEngine::new();
    system_media::set_auto_mute_ignore_apps(&config.soundscape_ignore_apps);
    let initial_smart_decision = smart_rules::evaluate_smart_rules(
        smart_rules::current_local_hour(),
        None,
        &config,
    );
    settings.sync_smart_rule_decision(initial_smart_decision);
    #[cfg(not(feature = "store-plus"))]
    sanitize_effective_widgets_config(false, &mut config);
    let widgets = desktop_widgets::DesktopWidgets::new(
        hinst,
        hidden_hwnd,
        WM_APP_WIDGET_CLOCK_24H,
        WM_APP_WIDGETS_SYNC,
        WM_APP_MEDIA_REDRAW,
        WM_APP_VIZ_WAKE,
        &config,
    );
    let mut wallpaper = video_wallpaper::VideoWallpaperEngine::new(hinst);
    wallpaper.set_palette_notify(hidden_hwnd, WM_APP_PALETTE_UPDATED);
    wallpaper.set_state_notify(hidden_hwnd, WM_APP_WP_STATE_CHANGED);
    wallpaper.set_ai_depth_notify(hidden_hwnd, WM_APP_AI_DEPTH_STATE);
    wallpaper.set_chameleon_sampling(config.any_match_wallpaper());
    let spotlight = spotlight::SpotlightEngine::new(hinst, hidden_hwnd, WM_APP_SPOTLIGHT_ACTION);
    let tray_icon = create_amber_pill_icon();
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };

    let clean_exit_event = spawn_watchdog();

    let initial_24h = config.w_clock.use_24h.unwrap_or(config.widgets_24h);
    let boot_tick = unsafe { GetTickCount64() };
    let mut boxed = Box::new(AppState {
        hidden_hwnd,
        config,
        hider,
        styler,
        mac_dock,
        notch,
        spotlight,
        settings,
        widgets,
        wallpaper,
        updater,
        #[cfg(feature = "store-plus")]
        plus,
        soundscape,
        last_smart_decision: initial_smart_decision,
        tray_icon,
        taskbar_created_msg,
        peek_leave_ticks: 0,
        preview_hold_ticks: 0,
        boot_settle_ticks: 8,
        boot_wp_pending: false,
        settle_hide_retries: 0,
        wts_registered: false,
        viz_timer_ms: 0,
        dock_timer_ms: 0,
        notch_timer_ms: 0,
        dock_hi_res_timer: false,
        game_mode_active: false,
        on_battery_or_saver: is_on_battery_or_power_saver(),
        external_app_focused: false,
        last_dock_reserves: Vec::new(),
        last_workarea_watchdog: Instant::now() - Duration::from_secs(60),
        shutting_down: false,
        os_session_ending: false,
        maintenance_ticks: 0,
        self_workarea_broadcast_until: None,
        mode_switch_settle_until: None,
        last_eval_recheck: None,
        last_applied_24h: initial_24h,
        launch_tick: boot_tick,
        last_open_update_check_epoch: 0,
        #[cfg(feature = "store-plus")]
        playlist_last_advance: Instant::now(),
        #[cfg(feature = "store-plus")]
        playlist_shuffle_counter: boot_tick ^ 0xA511_E9B3,
        #[cfg(feature = "store-plus")]
        playlist_queued_next: None,
        started_silent_or_logon: minimized_on_start || boot_tick < 120_000,
        config_dirty: false,
        clean_exit_event,
        hooks: [HWINEVENTHOOK::default(); 5],
    });
    diagnostics::record_event(
        "BOOT",
        &format!(
            "suite={} dock={} game_safe={} minimized_cli={} start_min={}",
            boxed.config.active_suite,
            boxed.config.mac_dock_enabled,
            boxed.config.game_mode_pause,
            minimized_on_start,
            boxed.config.start_minimized
        ),
    );

    unsafe {
        GLOBAL_STATE_PTR = &mut *boxed;
        let init_flags = (open_onboarding_on_start as usize)
            | ((open_settings_on_start as usize) << 1)
            | ((minimized_on_start as usize) << 2);
        let _ = PostMessageW(
            Some(hidden_hwnd),
            WM_APP_DEFERRED_INIT,
            WPARAM(init_flags),
            LPARAM(0),
        );
    }

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        boxed.unhook_all();
        boxed.spotlight.hide();
        let _ = UnregisterHotKey(Some(hidden_hwnd), HOTKEY_TOGGLE_ID);
        let _ = UnregisterHotKey(Some(hidden_hwnd), HOTKEY_EYEDROPPER_ID);
        let _ = UnregisterHotKey(Some(hidden_hwnd), HOTKEY_PRIVACY_CLOAK_ID);
        let _ = UnregisterHotKey(Some(hidden_hwnd), HOTKEY_SPOTLIGHT_ID);
        if !boxed.os_session_ending {
            remove_tray_icon(hidden_hwnd);
        }
        if !boxed.tray_icon.0.is_null() {
            let _ = DestroyIcon(boxed.tray_icon);
        }
        GLOBAL_STATE_PTR = null_mut();
        drop(boxed);
        if !mutex_handle.0.is_null() {
            if owns_mutex {
                let _ = ReleaseMutex(mutex_handle);
            }
            let _ = CloseHandle(mutex_handle);
        }
        crate::taskbar_styler::evict_all();
        crate::dock_themes::clear_luxury_hud_caches();
        crate::desktop_widgets::evict_tf_cache();
        crate::realistic_pbr::evict_all();
        crate::horology_pbr::evict_all();
        OleUninitialize();
        CoUninitialize();
        EXIT_CLEANUP_FINISHED.store(true, Ordering::SeqCst);
    }
}

static EXIT_CLEANUP_FINISHED: AtomicBool = AtomicBool::new(false);

fn handle_cli_ipc() -> Option<bool> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() <= 1 {
        return None;
    }
    let existing = unsafe { FindWindowW(w!("AutumnDeckHiddenWnd"), PCWSTR::null()) }.ok();
    for arg in &args[1..] {
        let low = arg.to_ascii_lowercase();
        if low == "--export-logs" {
            let silent = args[1..].iter().any(|a| a.eq_ignore_ascii_case("--silent"));
            if !silent {
                if let Some(hwnd) = existing {
                    if !hwnd.0.is_null() && is_instance_alive(hwnd) {
                        unsafe {
                            let _ = PostMessageW(Some(hwnd), WM_APP_EXPORT_LOGS, WPARAM(0), LPARAM(0));
                        }
                        return Some(true);
                    }
                }
            }
            let cfg = load_config();
            let _ = diagnostics::export_support_bundle(&cfg, false, !silent);
            return Some(true);
        }
        if low == "--repair-acl" {
            let _ = taskbar_styler::ensure_sibling_tap_dll_acl();
            return Some(true);
        }
        if low == "--replace" {
            if let Some(hwnd) = existing {
                if !hwnd.0.is_null() {
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_APP_QUIT, WPARAM(0), LPARAM(0));
                    }
                    for _ in 0..35 {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        let still =
                            unsafe { FindWindowW(w!("AutumnDeckHiddenWnd"), PCWSTR::null()) }
                                .ok()
                                .filter(|h| !h.0.is_null());
                        if still.is_none() {
                            break;
                        }
                    }
                }
            }
            // Continue normal startup so this (e.g. elevated) instance seamlessly takes over
            continue;
        }
        if low == "--uninstall-cleanup" {
            if let Some(hwnd) = existing {
                if !hwnd.0.is_null() {
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_APP_QUIT, WPARAM(0), LPARAM(0));
                    }
                    // Wait up to 3 seconds for clean exit & taskbar/workarea restoration
                    for _ in 0..30 {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        let still =
                            unsafe { FindWindowW(w!("AutumnDeckHiddenWnd"), PCWSTR::null()) }
                                .ok()
                                .filter(|h| !h.0.is_null());
                        if still.is_none() {
                            break;
                        }
                    }
                }
            }
            if !TaskbarHider::is_main_taskbar_visible() || TaskbarHider::is_main_taskbar_cloaked() {
                run_emergency_restore(false);
            }
            config::disable_startup_sync();
            let _ = fs::remove_file(config::status_snapshot_path());
            return Some(true);
        }
        if low == "--restore" {
            if let Some(hwnd) = existing {
                if !hwnd.0.is_null() && is_instance_alive(hwnd) {
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_APP_FORCE_SHOW, WPARAM(0), LPARAM(0));
                    }
                    return Some(true);
                }
            }
            let restarted = run_emergency_restore(true);
            let tray_vis = if TaskbarHider::is_main_taskbar_visible() { 1 } else { 0 };
            let path = config::status_snapshot_path();
            let _ = fs::write(
                path,
                format!(
                    "tag=EMERGENCY_RESTORE pid={} explorer_restarted={} tray_vis={}\r\n",
                    std::process::id(),
                    restarted,
                    tray_vis
                ),
            );
            return Some(true);
        }
        if low == "--restore-explorer" {
            if let Some(hwnd) = existing {
                if !hwnd.0.is_null() && is_instance_alive(hwnd) {
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_APP_QUIT, WPARAM(0), LPARAM(0));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(600));
                }
            }
            TaskbarStyler::restart_shell_explorer_for_restore();
            return Some(true);
        }
        let cmd_msg = match low.as_str() {
            "--toggle" => Some(WM_APP_TOGGLE_HIDE),
            "--hide" => Some(WM_APP_FORCE_HIDE),
            "--show" => Some(WM_APP_FORCE_SHOW),
            "--settings" => Some(WM_APP_OPEN_SETTINGS),
            "--onboarding" => Some(WM_APP_OPEN_ONBOARDING),
            "--quit" | "--exit" => Some(WM_APP_QUIT),
            _ => None,
        };
        if let Some(msg) = cmd_msg {
            if let Some(hwnd) = existing {
                if !hwnd.0.is_null() && (msg == WM_APP_QUIT || is_instance_alive(hwnd)) {
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0));
                    }
                    return Some(true);
                }
            }
            if msg == WM_APP_QUIT {
                run_emergency_restore(true);
                return Some(true);
            }
        }
    }
    None
}

fn register_hidden_class(hinst: HINSTANCE) {
    unsafe {
        let mut wc = WNDCLASSEXW::default();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(global_wnd_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = w!("AutumnDeckHiddenWnd");
        let _ = RegisterClassExW(&wc);
    }
}

unsafe extern "system" fn win_event_proc(
    hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    thread: u32,
    time: u32,
) {
    diagnostics::guard_ffi("win_event_proc", || (), || {
        win_event_proc_inner(hook, event, hwnd, id_object, id_child, thread, time)
    });
}

unsafe fn win_event_proc_inner(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object != 0 || id_child != 0 || hwnd.0.is_null() || GLOBAL_STATE_PTR.is_null() {
        return;
    }
    let state = &*GLOBAL_STATE_PTR;
    if state.shutting_down {
        return;
    }
    let (is_glass, is_blur) = state.styler.is_glass_or_blur_hwnd(hwnd);
    if hwnd == state.hidden_hwnd
        || is_glass
        || is_blur
        || hwnd == state.settings.hwnd()
        || hwnd == state.widgets.hwnd()
        || state.mac_dock.owns_hwnd(hwnd)
    {
        return;
    }

    let eval_needed = (state.config.native_taskbar_active_enabled()
        && state.config.mode == TaskbarMode::SmartMaximize)
        || (state.config.dock_active_enabled()
            && state.config.mac_dock_hide == MacDockHideMode::SmartAutoHide)
        || (state.config.wallpaper_enabled && state.config.wallpaper_pause_maximized);
    let native_pill_active = state.config.native_taskbar_active_enabled()
        && (!state.hider.is_hidden || state.hider.peek_visible)
        && matches!(state.config.pill_mode, PillMode::SplitPills | PillMode::UnifiedPill);

    let post_dock_sync = || {
        if !DOCK_SYNC_QUEUED.swap(true, Ordering::AcqRel) {
            let _ = PostMessageW(
                Some(state.hidden_hwnd),
                WM_APP_MAC_DOCK_SYNC,
                WPARAM(0),
                LPARAM(0),
            );
        }
    };
    let post_sched_eval = || {
        if !EVAL_SCHED_QUEUED.swap(true, Ordering::AcqRel) {
            let _ = PostMessageW(
                Some(state.hidden_hwnd),
                WM_APP_SCHED_EVAL,
                WPARAM(0),
                LPARAM(0),
            );
        }
    };
    let post_widgets_z = || {
        if !WIDGETS_Z_QUEUED.swap(true, Ordering::AcqRel) {
            let _ = PostMessageW(
                Some(state.hidden_hwnd),
                WM_APP_ENSURE_WIDGETS_Z,
                WPARAM(0),
                LPARAM(0),
            );
        }
    };

    if event == EVENT_SYSTEM_FOREGROUND || event == EVENT_SYSTEM_MINIMIZESTART || event == EVENT_SYSTEM_MINIMIZEEND {
        if event == EVENT_SYSTEM_FOREGROUND {
            window_fx::track_active_window(hwnd, &state.config);
        }
        if event == EVENT_SYSTEM_FOREGROUND
            && state.config.taskbar_enabled
            && state.hider.is_hidden
            && !state.hider.peek_visible
            && !mac_dock::is_tray_overflow_active()
            && state.hider.handle_show_event(hwnd)
        {
            let _ = PostMessageW(
                Some(state.hidden_hwnd),
                WM_APP_TASKBAR_SHOW_EVT,
                WPARAM(hwnd.0 as usize),
                LPARAM(0),
            );
        }
        if event == EVENT_SYSTEM_MINIMIZESTART
            && state.config.dock_active_enabled()
            && state.config.dock_win_fx != config::WindowMinimizeFx::Off
            && state.config.dock_win_fx_on_minimize
            && state.config.dock_win_fx_hook_native
            && !hwnd.0.is_null()
            && !window_fx::should_skip_native_minimize_early(hwnd)
        {
            // Snapshot live onscreen rect immediately before Windows finishes moving hwnd to (-32000,-32000)
            let _ = window_fx::note_window_rect_if_visible(hwnd);
            let _ = PostMessageW(
                Some(state.hidden_hwnd),
                WM_APP_WIN_MIN_FX,
                WPARAM(hwnd.0 as usize),
                LPARAM(0),
            );
        }
        if state.config.dock_active_enabled() {
            post_dock_sync();
        }
        if state.config.widgets_enabled || state.config.any_custom_skin_enabled() {
            post_widgets_z();
        }
        if eval_needed {
            post_sched_eval();
        }
    }

    if event == EVENT_OBJECT_SHOW {
        if state.config.taskbar_enabled
            && state.hider.is_hidden
            && !state.hider.peek_visible
            && !mac_dock::is_tray_overflow_active()
            && state.hider.handle_show_event(hwnd)
        {
            let _ = PostMessageW(
                Some(state.hidden_hwnd),
                WM_APP_TASKBAR_SHOW_EVT,
                WPARAM(hwnd.0 as usize),
                LPARAM(0),
            );
            return;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let is_top_app_win = (style & WS_CHILD.0) == 0 && (ex & WS_EX_TOOLWINDOW.0) == 0;
        if is_top_app_win {
            if state.config.dock_active_enabled() {
                post_dock_sync();
            }
            if eval_needed || native_pill_active {
                post_sched_eval();
            }
        }
        return;
    }

    if event == EVENT_OBJECT_HIDE {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let is_top_app_win = (style & WS_CHILD.0) == 0 && (ex & WS_EX_TOOLWINDOW.0) == 0;
        if is_top_app_win {
            if state.config.dock_active_enabled() {
                post_dock_sync();
            }
            if eval_needed || native_pill_active {
                post_sched_eval();
            }
        }
        return;
    }

    if event == EVENT_OBJECT_REORDER {
        if state.config.taskbar_enabled
            && state.hider.is_hidden
            && !state.hider.peek_visible
            && !mac_dock::is_tray_overflow_active()
            && state.hider.handle_show_event(hwnd)
        {
            let _ = PostMessageW(
                Some(state.hidden_hwnd),
                WM_APP_TASKBAR_SHOW_EVT,
                WPARAM(hwnd.0 as usize),
                LPARAM(0),
            );
            return;
        }
        if native_pill_active {
            let tray_hw = state.styler.tracked_tray_hwnd();
            if !tray_hw.0.is_null() && (hwnd == tray_hw || GetAncestor(hwnd, GA_ROOT) == tray_hw) {
                post_sched_eval();
            }
        }
        return;
    }

    let in_mode_switch_settle = state
        .mode_switch_settle_until
        .map(|t| Instant::now() < t)
        .unwrap_or(false);

    if event == EVENT_OBJECT_LOCATIONCHANGE {
        let tray_hw = state.styler.tracked_tray_hwnd();
        let on_tray = state.config.native_taskbar_active_enabled()
            && (!state.hider.is_hidden || state.hider.peek_visible)
            && !tray_hw.0.is_null()
            && (hwnd == tray_hw || GetAncestor(hwnd, GA_ROOT) == tray_hw);
        if on_tray {
            if !in_mode_switch_settle {
                post_sched_eval();
            }
        } else if eval_needed && hwnd == GetForegroundWindow() {
            let now_ms = GetTickCount64();
            let prev = LAST_FG_LOC_EVAL_MS.load(Ordering::Relaxed);
            if now_ms.saturating_sub(prev) >= 240
                && LAST_FG_LOC_EVAL_MS
                    .compare_exchange(prev, now_ms, Ordering::AcqRel, Ordering::Relaxed)
                    .is_ok()
            {
                post_sched_eval();
            }
        }
        return;
    }

    if event == EVENT_SYSTEM_MOVESIZEEND {
        window_fx::track_active_window(hwnd, &state.config);
    }

    if !state.config.taskbar_enabled {
        if eval_needed {
            post_sched_eval();
        }
    } else if state.config.dock_active_enabled() {
        if eval_needed {
            post_sched_eval();
        }
    } else if state.config.mode == TaskbarMode::SmartMaximize {
        post_sched_eval();
    } else if (!state.hider.is_hidden || state.hider.peek_visible)
        && event != EVENT_SYSTEM_MOVESIZEEND
        && !in_mode_switch_settle
    {
        post_sched_eval();
    }
}

unsafe extern "system" fn global_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    diagnostics::guard_ffi(
        "global_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || global_wnd_proc_inner(hwnd, msg, wparam, lparam),
    )
}

unsafe fn global_wnd_proc_inner(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Never dereference GLOBAL_STATE_PTR as `&mut` during synchronous Win32 window-creation,
    // layout, or modal drag callbacks (CreateWindowExW / DestroyWindow / SetWindowPos /
    // DefWindowProcW(WM_NCLBUTTONDOWN HTCAPTION) modal move loop across multi-DPI monitors),
    // which would otherwise alias an active `&mut AppState` on the stack and cause UB/crashes!
    const WM_CREATE_MSG: u32 = 0x0001;
    const WM_SHOWWINDOW_MSG: u32 = 0x0018;
    const WM_GETMINMAXINFO_MSG: u32 = 0x0024;
    const WM_WINDOWPOSCHANGING_MSG: u32 = 0x0046;
    const WM_WINDOWPOSCHANGED_MSG: u32 = 0x0047;
    const WM_NCCREATE_MSG: u32 = 0x0081;
    const WM_NCDESTROY_MSG: u32 = 0x0082;
    const WM_NCCALCSIZE_MSG: u32 = 0x0083;
    const WM_NCLBUTTONDOWN_MSG: u32 = 0x00A1;
    const WM_SYSCOMMAND_MSG: u32 = 0x0112;
    const SC_SIZE_CMD: usize = 0xF000;
    const SC_MOVE_CMD: usize = 0xF010;
    if matches!(
        msg,
        WM_CREATE_MSG
            | WM_SHOWWINDOW_MSG
            | WM_GETMINMAXINFO_MSG
            | WM_WINDOWPOSCHANGING_MSG
            | WM_WINDOWPOSCHANGED_MSG
            | WM_NCCREATE_MSG
            | WM_NCDESTROY_MSG
            | WM_NCCALCSIZE_MSG
            | WM_NCLBUTTONDOWN_MSG
    ) || (msg == WM_SYSCOMMAND_MSG
        && matches!(wparam.0 & 0xFFF0, SC_MOVE_CMD | SC_SIZE_CMD))
    {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    thread_local! {
        static IN_GLOBAL_WNDPROC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if IN_GLOBAL_WNDPROC.with(|c| c.get()) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    struct GlobalWndProcGuard;
    impl Drop for GlobalWndProcGuard {
        fn drop(&mut self) {
            IN_GLOBAL_WNDPROC.with(|c| c.set(false));
        }
    }
    IN_GLOBAL_WNDPROC.with(|c| c.set(true));
    let _reentrancy_guard = GlobalWndProcGuard;

    if GLOBAL_STATE_PTR.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *GLOBAL_STATE_PTR;

    if !state.settings.hwnd().0.is_null() && hwnd == state.settings.hwnd() {
        const WM_ACTIVATE_MSG: u32 = 0x0006;
        const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
        const WM_MOUSEMOVE_MSG: u32 = 0x0200;
        const WM_LBUTTONDOWN_MSG: u32 = 0x0201;
        const WM_LBUTTONUP_MSG: u32 = 0x0202;
        const WM_SIZE_MSG: u32 = 0x0005;
        const WM_KILLFOCUS_MSG: u32 = 0x0008;
        const WM_KEYDOWN_MSG: u32 = 0x0100;

        let prev_pill = state.config.pill_mode;
        if let Some((res, cmd)) = state.settings.handle_message(
            hwnd,
            msg,
            wparam,
            lparam,
            &mut state.config,
            state.hider.is_hidden,
        ) {
            if matches!(cmd, SettingsCommand::None) {
                if matches!(
                    msg,
                    WM_MOUSEMOVE_MSG
                        | WM_MOUSELEAVE_MSG
                        | WM_LBUTTONDOWN_MSG
                        | WM_LBUTTONUP_MSG
                        | WM_SIZE_MSG
                        | WM_CLOSE
                        | WM_KILLFOCUS_MSG
                        | WM_KEYDOWN_MSG
                ) {
                    update_viz_timer(state);
                    if !state.settings.is_visible()
                        && state.settings.expire_soundscape_preview_if_needed()
                    {
                        sync_soundscape(state);
                    }
                }
            } else {
                handle_settings_command(state, cmd, prev_pill);
            }
            return res;
        }
        let res = DefWindowProcW(hwnd, msg, wparam, lparam);
        if msg == WM_ACTIVATE_MSG {
            update_viz_timer(state);
        }
        return res;
    }

    if hwnd != state.hidden_hwnd {
        if state.notch.owns_hwnd(hwnd) {
            match msg {
                0x0084 => {
                    let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                    let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    return state.notch.handle_nchittest(sx, sy);
                }
                0x0021 => {
                    return state.notch.handle_mouse_activate();
                }
                0x0215 => {
                    state.notch.handle_capture_changed();
                    return LRESULT(0);
                }
                0x0020 => return state.notch.handle_set_cursor(),
                0x0014 => return LRESULT(1),
                0x0100 => {
                    state.notch.handle_keydown(wparam.0 as u16);
                    update_notch_timer(state);
                    return LRESULT(0);
                }
                0x0102 => {
                    state.notch.handle_char(wparam.0 as u32);
                    update_notch_timer(state);
                    return LRESULT(0);
                }
                0x020C => {
                    let hi = ((wparam.0 >> 16) & 0xFFFF) as u16;
                    let act = state.notch.handle_xbutton_up(hi);
                    handle_notch_action(state, act);
                    update_notch_timer(state);
                    return LRESULT(1);
                }
                0x0200 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    let act = state.notch.handle_mouse_move(lx, ly, &state.config);
                    handle_notch_action(state, act);
                    update_notch_timer(state);
                    return LRESULT(0);
                }
                0x02A3 => {
                    state.notch.handle_mouse_leave();
                    update_notch_timer(state);
                    return LRESULT(0);
                }
                0x0201 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    let act = state.notch.handle_lbutton_down(lx, ly);
                    handle_notch_action(state, act);
                    update_notch_timer(state);
                    return LRESULT(0);
                }
                0x0202 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    let act = state.notch.handle_lbutton_up(lx, ly, &state.config);
                    handle_notch_action(state, act);
                    update_notch_timer(state);
                    return LRESULT(0);
                }
                0x0208 => {
                    let act = state.notch.handle_mbutton_up();
                    handle_notch_action(state, act);
                    update_notch_timer(state);
                    return LRESULT(0);
                }
                0x0205 => {
                    let act = state.notch.handle_rbutton_up();
                    handle_notch_action(state, act);
                    update_notch_timer(state);
                    return LRESULT(0);
                }
                0x020A => {
                    let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
                    let act = state.notch.handle_mouse_wheel(delta);
                    handle_notch_action(state, act);
                    update_notch_timer(state);
                    return LRESULT(0);
                }
                0x0010 => return LRESULT(0),
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
        if state.mac_dock.owns_hwnd(hwnd) {
            if msg == state.mac_dock.shell_hook_msg() && state.mac_dock.shell_hook_msg() != 0 {
                let needs_debounce = state.mac_dock.handle_shell_hook(
                    wparam.0 as u32,
                    HWND(lparam.0 as *mut std::ffi::c_void),
                    &state.config,
                );
                if needs_debounce {
                    let _ = SetTimer(Some(state.hidden_hwnd), TIMER_DOCK_SYNC_DEBOUNCE, 55, None);
                }
                update_dock_timer(state);
                return LRESULT(0);
            }
            match msg {
                0x0084 => {
                    let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                    let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    return state.mac_dock.handle_nchittest(hwnd, sx, sy);
                }
                0x0006 => {
                    // WM_ACTIVATE: dismiss Top Bar Control Center / Clock Popover when clicking outside
                    if (wparam.0 & 0xFFFF) == 0 {
                        state.mac_dock.handle_window_deactivate(hwnd);
                    }
                    return LRESULT(0);
                }
                0x0100 => {
                    let act = state.mac_dock.handle_popover_keydown(
                        hwnd,
                        wparam.0 as u16,
                        &state.config,
                    );
                    handle_dock_action(state, act);
                    return LRESULT(0);
                }
                0x0102 => {
                    state
                        .mac_dock
                        .handle_popover_char(hwnd, wparam.0 as u32, &state.config);
                    return LRESULT(0);
                }
                0x0021 => {
                    let m_msg = ((lparam.0 >> 16) & 0xFFFF) as u32;
                    if m_msg == 0x0204
                        || m_msg == 0x0205
                        || hwnd == state.mac_dock.popover_hwnd()
                    {
                        return LRESULT(1); // MA_ACTIVATE for menus & Top Bar Sub-UI Popover
                    }
                    return LRESULT(3); // WM_MOUSEACTIVATE -> MA_NOACTIVATE
                }
                0x0020 => return state.mac_dock.handle_set_cursor(hwnd),
                0x0014 => return LRESULT(1),
                0x0200 => {
                    let act = state.mac_dock.handle_mouse_move(hwnd, &state.config);
                    handle_dock_action(state, act);
                    update_dock_timer(state);
                    return LRESULT(0);
                }
                0x02A3 => {
                    state.mac_dock.handle_mouse_leave(hwnd, &state.config);
                    update_dock_timer(state);
                    return LRESULT(0);
                }
                0x0201 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    state.mac_dock.handle_lbutton_down(hwnd, lx, ly, &state.config);
                    update_dock_timer(state);
                    return LRESULT(0);
                }
                0x001F => {
                    // WM_CANCELMODE: clear any active dock press/drag so icons never stay stuck!
                    state.mac_dock.cancel_left_press();
                    update_dock_timer(state);
                    return LRESULT(0);
                }
                0x0215 => {
                    // WM_CAPTURECHANGED: only cancel when external capture loss occurs during an
                    // active drag (avoids synchronous re-entrancy inside SetCapture/ReleaseCapture).
                    if lparam.0 != hwnd.0 as isize && state.mac_dock.is_dragging_pin() {
                        state.mac_dock.cancel_left_press();
                        update_dock_timer(state);
                    }
                    return LRESULT(0);
                }
                0x0202 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    let act = state.mac_dock.handle_lbutton_up(hwnd, lx, ly, &mut state.config);
                    handle_dock_action(state, act);
                    update_dock_timer(state);
                    return LRESULT(0);
                }
                0x0208 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    let act = state.mac_dock.handle_mbutton_up(hwnd, lx, ly, &state.config);
                    handle_dock_action(state, act);
                    return LRESULT(0);
                }
                0x020A => {
                    let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
                    let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                    let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let act = state
                        .mac_dock
                        .handle_mouse_wheel(hwnd, delta, sx, sy, &mut state.config);
                    handle_dock_action(state, act);
                    return LRESULT(0);
                }
                0x0204 => {
                    state.mac_dock.cancel_left_press();
                    return LRESULT(0);
                }
                0x0205 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    let act = state.mac_dock.handle_rbutton_up(hwnd, lx, ly, &mut state.config);
                    handle_dock_action(state, act);
                    return LRESULT(0);
                }
                0x0233 => {
                    // WM_DROPFILES: drag-and-drop .exe/.lnk shortcuts directly onto dock to pin
                    let act = state
                        .mac_dock
                        .handle_drop_files(hwnd, wparam, &mut state.config);
                    handle_dock_action(state, act);
                    return LRESULT(0);
                }
                0x0010 => return LRESULT(0),
                0x007B => return LRESULT(0),
                m if m == WM_APP_TRAY_OVERFLOW_FALLBACK => {
                    if !state.shutting_down {
                        state.mac_dock.show_pending_tray_overflow_fallback(&state.config);
                    }
                    return LRESULT(0);
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
        if !state.mac_dock.thumb_hwnd().0.is_null() && hwnd == state.mac_dock.thumb_hwnd() {
            match msg {
                0x0010 => return LRESULT(0),
                0x0084 => return LRESULT(1), // HTCLIENT
                0x0021 => return LRESULT(3), // MA_NOACTIVATE
                0x0020 => return state.mac_dock.handle_thumb_set_cursor(),
                0x0014 => return LRESULT(1),
                0x000F => {
                    state.mac_dock.handle_thumb_paint(&state.config);
                    return LRESULT(0);
                }
                0x0200 => {
                    state.mac_dock.handle_thumb_mouse_move(&state.config);
                    return LRESULT(0);
                }
                0x02A3 => {
                    state.mac_dock.handle_thumb_mouse_leave(&state.config);
                    update_dock_timer(state);
                    return LRESULT(0);
                }
                0x0201 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    state.mac_dock.handle_thumb_lbutton_down(lx, ly);
                    return LRESULT(0);
                }
                0x0202 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    let act = state
                        .mac_dock
                        .handle_thumb_lbutton_up(lx, ly, &state.config);
                    handle_dock_action(state, act);
                    return LRESULT(0);
                }
                0x0208 => {
                    let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                    state
                        .mac_dock
                        .handle_thumb_mbutton_up(lx, ly, &state.config);
                    update_dock_timer(state);
                    return LRESULT(0);
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
        let (is_glass, is_blur) = state.styler.is_glass_or_blur_hwnd(hwnd);
        if is_glass || is_blur {
            match msg {
                0x0010 => return LRESULT(0),
                0x0084 => return LRESULT(-1), // WM_NCHITTEST -> HTTRANSPARENT
                0x0014 => return LRESULT(1),  // WM_ERASEBKGND -> prevent white/black flash
                0x000F if is_blur => {
                    // WM_PAINT on blur_hwnd with DwmExtendFrameIntoClientArea(-1): fill ARGB (0,0,0,0)
                    let mut ps = PAINTSTRUCT::default();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    if !hdc.0.is_null() {
                        let _ = FillRect(hdc, &ps.rcPaint, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                    }
                    let _ = EndPaint(hwnd, &ps);
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    if msg == state.taskbar_created_msg && state.taskbar_created_msg != 0 {
        if state.shutting_down {
            return LRESULT(0);
        }
        add_tray_icon(
            state.hidden_hwnd,
            state.tray_icon,
            state.hider.is_hidden,
            &state.config,
        );
        state.hider.clear_monitor_cache();
        state.styler.invalidate_cache();
        if state.config.wallpaper_enabled {
            state.wallpaper.on_explorer_restarted();
        }
        state.widgets.rebind_desktop_host();
        state.widgets.render();
        evaluate_mode_and_apply(state, true);
        if state.config.native_taskbar_active_enabled() {
            schedule_pill_rechecks(state.hidden_hwnd);
        }
        state.boot_settle_ticks = 16;
        let _ = SetTimer(Some(state.hidden_hwnd), TIMER_BOOT_SETTLE, 450, None);
        return LRESULT(0);
    }

    match msg {
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_TOGGLE_ID => {
            toggle_taskbar_manual(state);
            LRESULT(0)
        }
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_EYEDROPPER_ID => {
            if state.config.notch_enabled {
                state.notch.start_eyedropper_shortcut();
                update_notch_timer(state);
            }
            LRESULT(0)
        }
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_PRIVACY_CLOAK_ID => {
            let _ = state.notch.toggle_privacy_cloak();
            sync_studio_live(state);
            LRESULT(0)
        }
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_SPOTLIGHT_ID => {
            if state.config.spotlight_hotkey_enabled {
                let pal = theme::resolve_palette_for(&state.config, false);
                state.spotlight.toggle(&state.config, &pal);
            }
            LRESULT(0)
        }
        WM_APP_TOGGLE_HIDE => {
            toggle_taskbar_manual(state);
            LRESULT(0)
        }
        WM_APP_FORCE_HIDE => {
            state.config.mode = TaskbarMode::StealthHide;
            state.config.sync_dock_hide_from_mode();
            schedule_config_save(state);
            if state.hider.is_hidden
                && state.hider.peek_visible
                && state.config.native_taskbar_active_enabled()
                && state.config.mode == TaskbarMode::HoverReveal
            {
                state.hider.keep_peek_topmost(true);
            }
            evaluate_mode_and_apply(state, false);
            LRESULT(0)
        }
        WM_APP_FORCE_SHOW => {
            state.config.mode = TaskbarMode::AlwaysVisible;
            state.config.sync_dock_hide_from_mode();
            schedule_config_save(state);
            evaluate_mode_and_apply(state, true);
            LRESULT(0)
        }
        WM_APP_PING => LRESULT(if state.shutting_down { 0 } else { 1 }),
        WM_APP_OPEN_SETTINGS => {
            if !state.shutting_down {
                if state.boot_wp_pending {
                    let _ = PostMessageW(Some(state.hidden_hwnd), WM_TIMER, WPARAM(TIMER_BOOT_WP), LPARAM(0));
                } else if state.config.wallpaper_enabled {
                    if !state.wallpaper.is_paused_by_cover() && !state.wallpaper.is_visible_on_desktop() {
                        apply_sanitized_boot_wallpaper(state);
                    } else {
                        let _ = state.wallpaper.ensure_shader_surface_healthy();
                    }
                }
                sync_studio_live(state);
                state.settings.open(&state.config, state.hider.is_hidden);
                maybe_auto_check_updates_on_open(state, false);
            }
            LRESULT(0)
        }
        WM_APP_DUPLICATE_LAUNCH => {
            if !state.shutting_down {
                if state.boot_wp_pending {
                    let _ = PostMessageW(Some(state.hidden_hwnd), WM_TIMER, WPARAM(TIMER_BOOT_WP), LPARAM(0));
                } else if state.config.wallpaper_enabled {
                    if !state.wallpaper.is_paused_by_cover() && !state.wallpaper.is_visible_on_desktop() {
                        apply_sanitized_boot_wallpaper(state);
                    } else {
                        let _ = state.wallpaper.ensure_shader_surface_healthy();
                    }
                }
                let now_tick = unsafe { GetTickCount64() };
                let elapsed = now_tick.saturating_sub(state.launch_tick);
                let suppress = should_suppress_duplicate_popup(
                    false,
                    false,
                    false,
                    state.config.start_minimized,
                    state.started_silent_or_logon,
                    elapsed,
                    now_tick,
                );
                if suppress {
                    diagnostics::record_event("STARTUP", "suppressed_duplicate_settings_popup");
                } else {
                    sync_studio_live(state);
                    state.settings.open(&state.config, state.hider.is_hidden);
                    maybe_auto_check_updates_on_open(state, false);
                }
            }
            LRESULT(0)
        }
        WM_APP_OPEN_ONBOARDING => {
            if !state.shutting_down {
                sync_studio_live(state);
                state
                    .settings
                    .open_onboarding(&state.config, state.hider.is_hidden);
            }
            LRESULT(0)
        }
        WM_APP_EXPORT_LOGS => {
            if !state.shutting_down {
                if diagnostics::export_support_bundle(&state.config, state.game_mode_active, true)
                    .is_ok()
                {
                    state.settings.mark_diagnostics_exported();
                }
            }
            LRESULT(0)
        }
        WM_APP_QUIT => {
            shutdown_app(state);
            LRESULT(0)
        }
        WM_APP_TASKBAR_SHOW_EVT => {
            let target = HWND(wparam.0 as *mut _);
                if state.config.taskbar_enabled
                    && state.hider.is_hidden
                    && !state.hider.peek_visible
                    && !mac_dock::is_tray_overflow_active()
                {
                    let _ = state.hider.handle_show_event(target);
                    if state.hider.any_target_taskbar_visible() {
                        let _ = state.hider.settle_hidden(false);
                    }
                    state.styler.hide_overlays();
                    if state.config.dock_active_enabled() && !state.game_mode_active {
                        state.mac_dock.ensure_panes_topmost();
                        if state.config.notch_enabled {
                            state.notch.ensure_topmost();
                        }
                        // Multi-wave settle catches Win11 XAML re-shows 50-240ms after Start/Search/Win+N
                        state.settle_hide_retries = state.settle_hide_retries.max(2);
                        let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 85, None);
                    }
                }
                LRESULT(0)
            }
            WM_APP_PILLS_READY => {
                if state.config.native_taskbar_active_enabled()
                    && (!state.hider.is_hidden || state.hider.peek_visible)
                {
                    state.styler.apply_async_pills(&state.config);
                }
                LRESULT(0)
            }
            WM_APP_TAP_READY => {
                if !state.shutting_down {
                    let connected = wparam.0 != 0;
                    if state.config.native_taskbar_active_enabled()
                        && (!state.hider.is_hidden || state.hider.peek_visible)
                    {
                        if connected {
                            state.styler.on_tap_connected(&state.config);
                            schedule_pill_rechecks(state.hidden_hwnd);
                            write_status_snapshot("TAP_READY", state);
                        } else {
                            state.styler.sync_taskbar(&state.config, false);
                            write_status_snapshot("TAP_FALLBACK", state);
                        }
                    } else if connected {
                        state.styler.note_tap_ready();
                    }
                    sync_studio_live(state);
                }
                LRESULT(0)
            }
        WM_APP_DEFERRED_INIT => {
            if !state.shutting_down {
                // Execute all cross-process Shell / Taskbar / WinEvent / UI initialization ONLY
                // AFTER `GetMessageW` is actively pumping so Explorer / COM / DWM calls never
                // stall or deadlock an un-pumped STA startup thread!
                let cli_onboard = (wparam.0 & 1) != 0;
                let cli_settings = (wparam.0 & 2) != 0;
                let cli_minimized = (wparam.0 & 4) != 0;
                let (open_onboarding, open_settings) = resolve_deferred_init_windows(
                    cli_minimized,
                    cli_onboard,
                    cli_settings,
                    state.config.onboarding_done,
                );

                let _ = RegisterHotKey(
                    Some(state.hidden_hwnd),
                    HOTKEY_TOGGLE_ID,
                    HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0),
                    VK_T,
                );
                let _ = RegisterHotKey(
                    Some(state.hidden_hwnd),
                    HOTKEY_EYEDROPPER_ID,
                    HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0),
                    VK_C,
                );
                let _ = RegisterHotKey(
                    Some(state.hidden_hwnd),
                    HOTKEY_PRIVACY_CLOAK_ID,
                    HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0),
                    VK_H,
                );
                sync_spotlight_hotkey(state);
                let hook_show = SetWinEventHook(
                    EVENT_OBJECT_SHOW,
                    EVENT_OBJECT_REORDER,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                let hook_loc = SetWinEventHook(
                    EVENT_OBJECT_LOCATIONCHANGE,
                    EVENT_OBJECT_LOCATIONCHANGE,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                let hook_fg = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                let hook_move = SetWinEventHook(
                    EVENT_SYSTEM_MOVESIZEEND,
                    EVENT_SYSTEM_MOVESIZEEND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                let hook_min = SetWinEventHook(
                    EVENT_SYSTEM_MINIMIZESTART,
                    EVENT_SYSTEM_MINIMIZEEND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                state.hooks = [hook_show, hook_loc, hook_fg, hook_move, hook_min];
                let win_events_ok = !hook_show.0.is_null() && !hook_fg.0.is_null();
                state.mac_dock.set_win_event_hooks_active(win_events_ok);
                state.wts_registered = register_wts_session_notification(state.hidden_hwnd);

                if state.hider.main_taskbar_exists() {
                    add_tray_icon(
                        state.hidden_hwnd,
                        state.tray_icon,
                        state.hider.is_hidden,
                        &state.config,
                    );
                    evaluate_mode_and_apply(state, true);
                    write_status_snapshot("INIT", state);
                } else {
                    let _ = SetTimer(Some(state.hidden_hwnd), TIMER_ENSURE_TASKBAR, 600, None);
                }

                start_explorer_pref_watcher(state.hidden_hwnd, WM_APP_EXPLORER_PREF_CHANGED);

                let sm_arg = state.config.start_minimized;
                std::thread::spawn(move || {
                    config::upgrade_startup_to_fast_logon(sm_arg);
                    config::ensure_theme_folders_on_disk();
                    updater::cleanup_post_update_artifacts();
                });
                state.widgets.attach();
                state.widgets.apply_config(&state.config);
                state.wallpaper.attach();
                if state.config.wallpaper_enabled {
                    // On fresh Windows boot (<90s uptime), defer heavy MediaFoundation/DXVA video
                    // wallpaper initialization by 2.4s when starting silently so logon stays snappy;
                    // if the user explicitly launched/opened the app, start after 120ms immediately!
                    let wp_delay_ms = if !open_settings && GetTickCount64() < 90_000 { 2400 } else { 120 };
                    state.boot_wp_pending = true;
                    let _ = SetTimer(Some(state.hidden_hwnd), TIMER_BOOT_WP, wp_delay_ms, None);
                }

                if open_onboarding {
                    sync_studio_live(state);
                    state
                        .settings
                        .open_onboarding(&state.config, state.hider.is_hidden);
                } else if open_settings {
                    sync_studio_live(state);
                    state.settings.open(&state.config, state.hider.is_hidden);
                } else {
                    sync_studio_live(state);
                }

                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_EDGE_PEEK, 60, None);
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_PILL_SYNC, 5000, None);
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_WIDGETS_TICK, 400, None);
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_BOOT_SETTLE, 450, None);
                if config::is_msix_packaged() {
                    let restart_arg = if open_settings { "--settings" } else { "--minimized" };
                    updater::register_store_app_restart(restart_arg);
                }
                if state.config.auto_check_updates {
                    let _ = SetTimer(Some(state.hidden_hwnd), TIMER_AUTO_UPDATE, 2_500, None);
                }
                #[cfg(feature = "store-plus")]
                state.plus.refresh_async(state.settings.hwnd(), false);
                sync_soundscape(state);
                if state.config.notch_enabled {
                    sync_notch_snapshot(state);
                    state.notch.sync_config(&state.config);
                }
                update_viz_timer(state);
                update_dock_timer(state);
                update_notch_timer(state);
                write_status_snapshot("READY", state);
            }
            LRESULT(0)
        }
        WM_APP_VIZ_WAKE => {
            if !state.shutting_down {
                let was_off = state.viz_timer_ms == 0;
                if was_off {
                    state.widgets.reset_fx_clock();
                }
                update_viz_timer(state);
                if was_off && (state.widgets.wants_audio_viz_tick() || state.widgets.has_active_interactive_fx()) {
                    state.widgets.tick_fast();
                }
            }
            LRESULT(0)
        }
        WM_APP_SCHED_EVAL => {
            EVAL_SCHED_QUEUED.store(false, Ordering::Release);
            let _ = SetTimer(Some(state.hidden_hwnd), TIMER_EVAL_DEBOUNCE, 40, None);
            LRESULT(0)
        }
        WM_APP_WIDGET_CLOCK_24H => {
            let use_24h = wparam.0 != 0;
            state.config.set_clock_24h(use_24h);
            state.widgets.sync_cfg_snapshot(&state.config);
            schedule_config_save(state);
            sync_clock_24h_if_changed(state);
            state.settings.sync_from_config(&state.config);
            LRESULT(0)
        }
        WM_APP_ENSURE_WIDGETS_Z => {
            WIDGETS_Z_QUEUED.store(false, Ordering::Release);
            state.widgets.ensure_above_desktop();
            LRESULT(0)
        }
        WM_APP_WIN_MIN_FX => {
            let target = HWND(wparam.0 as *mut std::ffi::c_void);
            if !target.0.is_null() && state.config.dock_active_enabled() {
                if let Some((icon_rc, edge)) =
                    state.mac_dock.icon_rect_and_edge_for_window(target, &state.config)
                {
                    window_fx::trigger_native_minimize_fx(target, icon_rc, edge, &state.config);
                }
            }
            LRESULT(0)
        }
        WM_APP_WIDGETS_SYNC => {
            merge_widget_cfg_sync(&mut state.config, &state.widgets.cfg);
            state.widgets.sync_cfg_snapshot(&state.config);
            refresh_widget_cover_state(state);
            schedule_config_save(state);
            state.settings.sync_from_config(&state.config);
            if wparam.0 != 0 {
                sync_studio_live(state);
                match wparam.0 {
                    1 => state.settings.open_tab(
                        &state.config,
                        state.hider.is_hidden,
                        StudioTab::DesktopWidgets,
                        WidgetPage::CustomizeApps,
                    ),
                    2 => state.settings.open_tab(
                        &state.config,
                        state.hider.is_hidden,
                        StudioTab::DesktopWidgets,
                        WidgetPage::MusicFolders,
                    ),
                    3 => state.settings.open_tab(
                        &state.config,
                        state.hider.is_hidden,
                        StudioTab::DesktopWidgets,
                        WidgetPage::CustomizeControlCenter,
                    ),
                    4 => state.settings.open_tab(
                        &state.config,
                        state.hider.is_hidden,
                        StudioTab::Wallpaper,
                        WidgetPage::Gallery,
                    ),
                    5 => state.settings.open_tab(
                        &state.config,
                        state.hider.is_hidden,
                        StudioTab::DesktopWidgets,
                        WidgetPage::PickInstalledApp,
                    ),
                    n if (10..24).contains(&n) => {
                        if let Some(id) = crate::widgets_extra::ExtWidgetId::from_idx(n - 10) {
                            state.settings.open_tab(
                                &state.config,
                                state.hider.is_hidden,
                                StudioTab::DesktopWidgets,
                                WidgetPage::ExtFolders(id),
                            );
                        }
                    }
                    n if (30..30 + crate::config::RainmeterSkinId::COUNT).contains(&n) => {
                        if let Some(id) = crate::config::RainmeterSkinId::from_idx(n - 30) {
                            state.settings.open_custom_skin(
                                &state.config,
                                state.hider.is_hidden,
                                id,
                            );
                        }
                    }
                    _ => state.settings.open(&state.config, state.hider.is_hidden),
                }
                maybe_auto_check_updates_on_open(state, false);
                update_viz_timer(state);
            }
            LRESULT(0)
        }
        WM_APP_MEDIA_REDRAW => {
            state.widgets.on_media_update();
            sync_soundscape(state);
            if state.config.dock_active_enabled() {
                sync_dock_snapshots(state);
                update_dock_timer(state);
            }
            if state.config.notch_enabled {
                sync_notch_snapshot(state);
                state.notch.tick(&state.config, state.game_mode_active);
                update_notch_timer(state);
            }
            sync_studio_live(state);
            let sp_pal = theme::resolve_palette_for(&state.config, false);
            state.spotlight.sync_theme(&state.config, &sp_pal);
            update_viz_timer(state);
            LRESULT(0)
        }
        WM_APP_PALETTE_UPDATED => {
            if state.config.any_match_wallpaper() {
                state.widgets.apply_config(&state.config);
                // Redraw live wallpaper swatches/previews WITHOUT clobbering unsaved draft edits!
                state.settings.invalidate_redraw();
                if state.config.native_taskbar_active_enabled()
                    && (!state.hider.is_hidden || state.hider.peek_visible)
                    && state.config.tb_match_wallpaper
                {
                    state.styler.invalidate_style_only();
                    state.styler.sync_style_fast(&state.config);
                }
                if state.config.dock_active_enabled() && state.config.tb_match_wallpaper {
                    state.mac_dock.mark_dirty_paint();
                    state.mac_dock.tick(&state.config);
                }
                if state.config.notch_enabled && state.config.notch_match_wallpaper {
                    sync_notch_snapshot(state);
                    state.notch.mark_dirty();
                    state.notch.tick(&state.config, state.game_mode_active);
                    update_notch_timer(state);
                }
            }
            LRESULT(0)
        }
        WM_APP_EXPLORER_PREF_CHANGED => {
            state.settings.refresh_win_prefs();
            if state.config.dock_sync_win_pins {
                let win_pins = config::read_windows_taskbar_pins();
                if !win_pins.is_empty() {
                    let changed = win_pins.len() != state.config.mac_dock_pinned.len()
                        || win_pins.iter().zip(&state.config.mac_dock_pinned).any(|(a, b)| {
                            a.name != b.name || !a.path.eq_ignore_ascii_case(&b.path)
                        });
                    if changed {
                        state.config.mac_dock_pinned = win_pins;
                        state.mac_dock.clear_icon_cache();
                        schedule_config_save(state);
                    }
                }
            }
            if !state.hider.is_hidden {
                state.hider.clear_monitor_cache();
            } else {
                state.hider.refresh_geometry_cache();
            }
            state.styler.invalidate_for_layout_change();
            evaluate_mode_and_apply(state, true);
            if state.config.native_taskbar_active_enabled() {
                schedule_pill_rechecks(state.hidden_hwnd);
            }
            write_status_snapshot("PREF_CHANGED", state);
            LRESULT(0)
        }
        WM_APP_MAC_DOCK_SYNC => {
            DOCK_SYNC_QUEUED.store(false, Ordering::Release);
            if state.config.dock_active_enabled() {
                state.mac_dock.invalidate_windows();
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_DOCK_SYNC_DEBOUNCE, 55, None);
            }
            LRESULT(0)
        }
        WM_APP_DOCK_ICON_READY => {
            if !state.shutting_down && state.config.dock_active_enabled() {
                if state.mac_dock.apply_ready_icons() {
                    state.mac_dock.tick(&state.config);
                    update_dock_timer(state);
                }
            }
            LRESULT(0)
        }
        WM_APP_TRAY_OVERFLOW_FALLBACK => {
            if !state.shutting_down && state.config.dock_active_enabled() {
                state.mac_dock.show_pending_tray_overflow_fallback(&state.config);
            }
            LRESULT(0)
        }
        WM_APP_TRAY_OVERFLOW_DONE => {
            if !state.shutting_down && state.config.dock_active_enabled() {
                let dock_reserves = state.mac_dock.desired_work_area_reserves(&state.config);
                // Only touch Shell_TrayWnd or rcWork if Explorer actually drifted (never trigger
                // spurious workarea changes or maximized-window refits after closing `^` overflow!).
                let mut wa_changed = false;
                let tray_needed_rehide = state.hider.any_target_taskbar_visible();
                if tray_needed_rehide {
                    wa_changed |= state.hider.settle_hidden(dock_reserves.is_empty());
                }
                if !dock_reserves.is_empty() {
                    wa_changed |= TaskbarHider::apply_dock_work_area(&dock_reserves);
                    state.last_dock_reserves = dock_reserves;
                }
                if wa_changed {
                    state.self_workarea_broadcast_until =
                        Some(Instant::now() + Duration::from_millis(1200));
                }
                if !state.game_mode_active {
                    if wa_changed || tray_needed_rehide {
                        state.mac_dock.ensure_panes_topmost();
                    }
                    if state.config.notch_enabled {
                        state.notch.ensure_topmost();
                        state.notch.mark_dirty();
                    }
                }
                state.settle_hide_retries = state.settle_hide_retries.max(1);
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 120, None);
                state.mac_dock.mark_dirty_paint();
            }
            LRESULT(0)
        }
        WM_APP_WP_STATE_CHANGED => {
            if !state.shutting_down {
                let _ = state.wallpaper.drain_static_load_results();
                if let Some((old_p, new_p)) = state.wallpaper.take_cached_path_update() {
                    if state.config.wallpaper_path.eq_ignore_ascii_case(&old_p) {
                        state.config.wallpaper_path = new_p.clone();
                        schedule_config_save(state);
                    }
                    state.settings.sync_cached_wallpaper_path(&old_p, &new_p);
                }
                if state.wallpaper.is_visible_on_desktop() {
                    state.widgets.rebind_desktop_host();
                }
                sync_studio_live(state);
                write_status_snapshot("WALLPAPER", state);
                update_viz_timer(state);
            }
            LRESULT(0)
        }
        WM_APP_UPDATE_STATE => {
            if !state.shutting_down {
                let snap = state.updater.snapshot();
                if let Some(epoch) = state.updater.take_checked_epoch_update() {
                    state.config.last_update_check_epoch = epoch;
                    schedule_config_save(state);
                }
                state.settings.set_update_snapshot(snap.clone());
                diagnostics::record_event(
                    "UPDATE",
                    &format!(
                        "channel={} stage={:?} status={}",
                        snap.channel.channel_id(),
                        snap.stage,
                        snap.status_text
                    ),
                );
                if state.updater.take_quit_requested() {
                    shutdown_app(state);
                } else {
                    match state.updater.take_store_ui_phase() {
                        updater::STORE_PHASE_DOWNLOAD_TRY_SILENT => {
                            state
                                .updater
                                .run_store_download_on_ui_thread(state.settings.hwnd(), false);
                        }
                        updater::STORE_PHASE_DOWNLOAD_INTERACTIVE => {
                            state
                                .updater
                                .run_store_download_on_ui_thread(state.settings.hwnd(), true);
                        }
                        updater::STORE_PHASE_PREPARE_AND_DEPLOY => {
                            release_watchdog_for_store_update(state);
                            updater::register_store_app_restart("--settings");
                            state
                                .updater
                                .run_store_deploy_on_ui_thread(state.settings.hwnd());
                        }
                        updater::STORE_PHASE_REARM_WATCHDOG => {
                            rearm_watchdog_after_store_cancel(state);
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        #[cfg(feature = "store-plus")]
        WM_APP_PLUS_STATE => {
            if !state.shutting_down {
                let snap = state.plus.snapshot();
                state.settings.set_plus_snapshot(snap.clone());
                if snap.stage == store_addon::PlusStage::NotOwned {
                    sanitize_effective_widgets_config(false, &mut state.config);
                    state.widgets.apply_config(&state.config);
                } else if snap.is_unlocked() {
                    state.widgets.apply_config(&state.config);
                }
                sync_soundscape(state);
                diagnostics::record_event(
                    "PLUS",
                    &format!(
                        "channel={} stage={:?} owned={} price={:?}",
                        snap.channel.channel_id(),
                        snap.stage,
                        snap.is_unlocked(),
                        snap.formatted_price
                    ),
                );
            }
            LRESULT(0)
        }
        WM_APP_AI_DEPTH_STATE => {
            if !state.shutting_down {
                let _ = state.wallpaper.handle_ai_depth_event(wparam.0);
                state.settings.notify_ai_depth_state_changed();
                sync_studio_live(state);
            }
            LRESULT(0)
        }
        WM_APP_SPOTLIGHT_ACTION => {
            if !state.shutting_down {
                if let Some(act) = state.spotlight.take_pending_action() {
                    match act {
                        spotlight::SpotlightHostAction::OpenStudioTab(tab) => {
                            sync_studio_live(state);
                            state.settings.open_tab(
                                &state.config,
                                state.hider.is_hidden,
                                tab,
                                settings_ui::WidgetPage::Gallery,
                            );
                        }
                        spotlight::SpotlightHostAction::SetTheme(theme_idx) => {
                            state.config.spotlight_theme = theme_idx.min(6);
                            let sp_pal = theme::resolve_palette_for(&state.config, false);
                            state.spotlight.sync_theme(&state.config, &sp_pal);
                            schedule_config_save(state);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if state.shutting_down {
                return LRESULT(0);
            }
            match wparam.0 {
                TIMER_SETTLE_HIDE => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE);
                    if !state.config.taskbar_enabled {
                        state.settle_hide_retries = 0;
                    } else if mac_dock::is_tray_overflow_active() {
                        let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 240, None);
                    } else if state.hider.is_hidden && !state.hider.peek_visible {
                        let dock_reserves = if state.config.dock_active_enabled() {
                            state.mac_dock.desired_work_area_reserves(&state.config)
                        } else {
                            Vec::new()
                        };
                        let mut wa_changed = state.hider.settle_hidden(dock_reserves.is_empty());
                        if !dock_reserves.is_empty() {
                            wa_changed |= TaskbarHider::apply_dock_work_area(&dock_reserves);
                        }
                        if wa_changed {
                            state.self_workarea_broadcast_until =
                                Some(Instant::now() + Duration::from_millis(1200));
                        }
                        state.styler.hide_overlays();
                        if state.config.dock_active_enabled() && !state.game_mode_active {
                            state.mac_dock.ensure_panes_topmost();
                            if state.config.notch_enabled {
                                state.notch.ensure_topmost();
                            }
                        }
                        if state.settle_hide_retries > 0 {
                            state.settle_hide_retries -= 1;
                            let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 160, None);
                        }
                        write_status_snapshot("SETTLE", state);
                    } else {
                        state.settle_hide_retries = 0;
                    }
                }
                TIMER_EVAL_DEBOUNCE => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_EVAL_DEBOUNCE);
                    if !state.config.taskbar_enabled {
                        if state.config.widgets_enabled
                            || state.config.any_custom_skin_enabled()
                            || (state.config.wallpaper_enabled && state.config.wallpaper_pause_maximized)
                            || state.config.game_mode_pause
                        {
                            let game_fs = state.config.game_mode_pause
                                && is_fullscreen_game_or_app_active();
                            state.game_mode_active = game_fs;
                            refresh_widget_cover_state(state);
                            refresh_wallpaper_cover_state(state);
                            update_viz_timer(state);
                        }
                    } else if state.config.dock_active_enabled() {
                        if state.config.mac_dock_hide == MacDockHideMode::SmartAutoHide
                            || state.config.widgets_enabled
                            || state.config.any_custom_skin_enabled()
                            || (state.config.wallpaper_enabled
                                && state.config.wallpaper_pause_maximized)
                            || state.config.game_mode_pause
                        {
                            let game_fs = state.config.game_mode_pause
                                && is_fullscreen_game_or_app_active();
                            state.game_mode_active = game_fs;
                            refresh_widget_cover_state(state);
                            refresh_wallpaper_cover_state(state);
                            state.mac_dock.tick(&state.config);
                            update_dock_timer(state);
                            update_viz_timer(state);
                        }
                    } else if state.styler.bar_geometry_changed() {
                        if !state.hider.is_hidden {
                            state.hider.clear_monitor_cache();
                        } else {
                            state.hider.refresh_geometry_cache();
                        }
                        if state.config.mode != TaskbarMode::AlwaysVisible {
                            evaluate_mode_and_apply(state, true);
                        } else {
                            state.styler.sync_taskbar(&state.config, true);
                        }
                        schedule_pill_rechecks(state.hidden_hwnd);
                    } else if state.config.mode != TaskbarMode::AlwaysVisible {
                        if state.hider.is_hidden {
                            state.hider.refresh_geometry_cache();
                        }
                        evaluate_mode_and_apply(
                            state,
                            state.hider.is_hidden && !state.hider.peek_visible,
                        );
                        if !state.hider.is_hidden || state.hider.peek_visible {
                            schedule_pill_rechecks(state.hidden_hwnd);
                        }
                    } else {
                        if state.config.widgets_enabled
                            || state.config.any_custom_skin_enabled()
                            || (state.config.wallpaper_enabled && state.config.wallpaper_pause_maximized)
                            || state.config.game_mode_pause
                        {
                            let game_fs = state.config.game_mode_pause
                                && is_fullscreen_game_or_app_active();
                            state.game_mode_active = game_fs;
                            refresh_widget_cover_state(state);
                            refresh_wallpaper_cover_state(state);
                            update_viz_timer(state);
                        }
                        if !state.hider.is_hidden || state.hider.peek_visible {
                            state.styler.ensure_zorder_only(&state.config);
                            if matches!(
                                state.config.pill_mode,
                                PillMode::SplitPills | PillMode::UnifiedPill
                            ) {
                                let now = Instant::now();
                                if state
                                    .last_eval_recheck
                                    .map(|t| now.duration_since(t) >= Duration::from_millis(150))
                                    .unwrap_or(true)
                                {
                                    state.last_eval_recheck = Some(now);
                                    schedule_pill_rechecks(state.hidden_hwnd);
                                }
                            }
                        }
                    }
                }
                TIMER_EDGE_PEEK => {
                    if state.config.dock_active_enabled() {
                        if state.hider.is_hidden
                            && !state.hider.peek_visible
                            && !mac_dock::is_tray_overflow_active()
                            && state.mac_dock.is_active()
                            && TaskbarHider::is_main_taskbar_visible()
                        {
                            let _ = state.hider.settle_hidden(false);
                            if !state.game_mode_active {
                                state.mac_dock.ensure_panes_topmost();
                                if state.config.notch_enabled {
                                    state.notch.ensure_topmost();
                                }
                            }
                            state.settle_hide_retries = state.settle_hide_retries.max(1);
                            let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 110, None);
                        }
                        if state.dock_timer_ms == 0 {
                            state.mac_dock.tick_idle_poll(&state.config);
                            update_dock_timer(state);
                        }
                    } else if state.config.native_taskbar_active_enabled() {
                        step_edge_peek(state);
                    }
                }
                TIMER_DOCK_SYNC_DEBOUNCE => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_DOCK_SYNC_DEBOUNCE);
                    if state.config.dock_active_enabled() {
                        state.mac_dock.tick(&state.config);
                        update_dock_timer(state);
                    }
                }
                TIMER_DISPLAY_SETTLE => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_DISPLAY_SETTLE);
                    if !state.hider.is_hidden {
                        state.hider.clear_monitor_cache();
                    } else {
                        state.hider.refresh_geometry_cache();
                    }
                    state.styler.invalidate_for_layout_change();
                    state.wallpaper.handle_display_change();
                    if state.config.wallpaper_enabled {
                        state.wallpaper.ensure_shader_surface_healthy();
                    }
                    state.widgets.handle_display_change();
                    state.widgets.rebind_desktop_host();
                    state.widgets.render();
                    state.widgets.ensure_above_desktop();
                    refresh_widget_cover_state(state);
                    state.settings.refresh_monitors();
                    evaluate_mode_and_apply(state, true);
                    if state.config.notch_enabled {
                        sync_notch_snapshot(state);
                        state.notch.sync_config(&state.config);
                        update_notch_timer(state);
                    }
                    if state.config.native_taskbar_active_enabled() {
                        schedule_pill_rechecks(state.hidden_hwnd);
                    }
                    write_status_snapshot("DISPLAY_SETTLE", state);
                }
                TIMER_DOCK_TICK => {
                    if state.config.dock_active_enabled() {
                        state.mac_dock.tick(&state.config);
                    }
                    update_dock_timer(state);
                }
                TIMER_NOTCH_TICK => {
                    if state.config.notch_enabled {
                        // Zero-allocation 60fps band update (full snapshot syncs on media events & 1s cadence!)
                        let audio_active = state.widgets.is_audio_active();
                        let bands = if audio_active {
                            state.widgets.bands()
                        } else {
                            [0.0; 12]
                        };
                        state.notch.push_bands_fast(bands, audio_active);
                        if let Some((vol_pct, vol_muted, vol_seq)) = state.widgets.live_volume_fast() {
                            state.notch.push_live_volume_fast(vol_pct, vol_muted, vol_seq, &state.config);
                        }
                        if let Some((bright_pct, bright_seq)) = state.widgets.live_brightness_fast() {
                            state.notch.push_live_brightness_fast(bright_pct, bright_seq, &state.config);
                        }
                        state.notch.tick(&state.config, state.game_mode_active);
                    }
                    update_notch_timer(state);
                }
                TIMER_ENSURE_TASKBAR => {
                    if state.hider.main_taskbar_exists() {
                        let _ = KillTimer(Some(state.hidden_hwnd), TIMER_ENSURE_TASKBAR);
                        add_tray_icon(
                            state.hidden_hwnd,
                            state.tray_icon,
                            state.hider.is_hidden,
                            &state.config,
                        );
                        evaluate_mode_and_apply(state, true);
                        write_status_snapshot("INIT", state);
                    } else {
                        let _ = SetTimer(Some(state.hidden_hwnd), TIMER_ENSURE_TASKBAR, 1500, None);
                    }
                }
                TIMER_PILL_SYNC => {
                    if state.config.native_taskbar_active_enabled()
                        && (!state.hider.is_hidden || state.hider.peek_visible)
                    {
                        if state.styler.bar_geometry_changed() {
                            if !state.hider.is_hidden {
                                state.hider.clear_monitor_cache();
                            } else {
                                state.hider.refresh_geometry_cache();
                            }
                            state.styler.sync_taskbar(&state.config, true);
                            schedule_pill_rechecks(state.hidden_hwnd);
                        } else if matches!(
                            state.config.pill_mode,
                            PillMode::SplitPills | PillMode::UnifiedPill
                        ) {
                            state.styler.sync_taskbar(&state.config, false);
                        }
                    }
                }
                TIMER_PILL_RECHECK_1 => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_PILL_RECHECK_1);
                    if state.config.native_taskbar_active_enabled()
                        && (!state.hider.is_hidden || state.hider.peek_visible)
                    {
                        state.styler.request_pill_remeasure(&state.config, true);
                    }
                }
                TIMER_PILL_RECHECK_2 => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_PILL_RECHECK_2);
                    if state.config.native_taskbar_active_enabled()
                        && (!state.hider.is_hidden || state.hider.peek_visible)
                        && !state.styler.is_settled(&state.config)
                    {
                        state.styler.request_pill_remeasure(&state.config, true);
                    }
                }
                TIMER_PILL_RECHECK_3 => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_PILL_RECHECK_3);
                }
                TIMER_WIDGETS_TICK => {
                    state.maintenance_ticks = state.maintenance_ticks.wrapping_add(1);
                    if state.maintenance_ticks % 2 == 0 {
                        let prev_bat = state.on_battery_or_saver;
                        let prev_ext = state.external_app_focused;
                        state.on_battery_or_saver = is_on_battery_or_power_saver();
                        state.external_app_focused = is_external_app_focused();
                        if (prev_bat != state.on_battery_or_saver
                            || prev_ext != state.external_app_focused)
                            && state.config.dock_active_enabled()
                        {
                            update_dock_timer(state);
                        }
                        let game_fs =
                            state.config.game_mode_pause && is_fullscreen_game_or_app_active();
                        if game_fs != state.game_mode_active {
                            state.game_mode_active = game_fs;
                            diagnostics::record_event(
                                "GAME_MODE",
                                if game_fs { "enter_fullscreen_pause" } else { "exit_fullscreen_pause" },
                            );
                            if game_fs && state.hider.peek_visible {
                                let overlay_only = state.config.mode == TaskbarMode::HoverReveal;
                                state.hider.peek_hide(overlay_only);
                                state.styler.hide_overlays();
                            }
                            if state.config.dock_active_enabled() {
                                state.mac_dock.tick(&state.config);
                                update_dock_timer(state);
                            }
                        }
                        refresh_widget_cover_state(state);
                        refresh_wallpaper_cover_state(state);
                        tick_smart_rules_and_soundscape(state);
                        if state.maintenance_ticks % 24 == 0 {
                            ai_depth::maybe_unload_idle_session(60);
                        }
                    }
                    // Tick Spatial Living Playlist on the 1-second cadence (Microsoft Store Plus only).
                    #[cfg(feature = "store-plus")]
                    maybe_tick_spatial_playlist(state);
                    state.widgets.tick();
                    if state.config.notch_enabled {
                        state
                            .widgets
                            .poll_telemetry_for_notch(&state.config, state.notch.is_expanded());
                        sync_notch_snapshot(state);
                        if state.notch_timer_ms == 0 || state.notch.is_tick_stale(&state.config) {
                            state.notch.tick_idle_poll(&state.config, state.game_mode_active);
                            if state.notch_timer_ms > 0 {
                                // Re-arm 60 FPS timer if Windows dropped or starved WM_TIMER
                                state.notch_timer_ms = 0;
                            }
                        }
                        if !state.game_mode_active {
                            state.notch.ensure_topmost();
                        }
                        update_notch_timer(state);
                    } else {
                        state.widgets.set_notch_active(false, false);
                    }
                    if state.config.dock_active_enabled() {
                        sync_dock_snapshots(state);
                        let dock_active = state.mac_dock.is_active();
                        let tray_ov_active = mac_dock::is_tray_overflow_active();
                        if should_rehide_stray_native_taskbar(
                            state.config.dock_active_enabled(),
                            dock_active,
                            state.hider.peek_visible,
                            tray_ov_active,
                            state.hider.any_target_taskbar_visible(),
                        ) {
                            let reserves = state.mac_dock.peek_work_area_reserves(&state.config);
                            let expand_wa = !state.game_mode_active && reserves.is_empty();
                            let mut wa_mutated = if state.hider.is_hidden {
                                state.hider.settle_hidden(expand_wa)
                            } else {
                                state.hider.hide(expand_wa)
                            };
                            if !state.game_mode_active && !reserves.is_empty() {
                                wa_mutated |= TaskbarHider::apply_dock_work_area(&reserves);
                            }
                            if wa_mutated {
                                state.self_workarea_broadcast_until =
                                    Some(Instant::now() + Duration::from_millis(1200));
                            }
                            state.last_dock_reserves = reserves;
                            state.last_workarea_watchdog = Instant::now();
                            state.mac_dock.ensure_panes_topmost();
                            if state.config.notch_enabled && !state.game_mode_active {
                                state.notch.ensure_topmost();
                            }
                            diagnostics::record_event(
                                "DOCK",
                                "re-hid stray native Windows taskbar while Dock active",
                            );
                        } else if dock_active
                            && state.hider.is_hidden
                            && !state.hider.peek_visible
                            && !state.game_mode_active
                            && !tray_ov_active
                        {
                            let reserves = state.mac_dock.peek_work_area_reserves(&state.config);
                            let now_wa = Instant::now();
                            let reserves_changed = reserves != state.last_dock_reserves;
                            if should_run_workarea_watchdog(
                                reserves_changed,
                                state.last_workarea_watchdog,
                                now_wa,
                            ) {
                                let _ = TaskbarHider::apply_dock_work_area(&reserves);
                                state.last_dock_reserves = reserves;
                                state.last_workarea_watchdog = now_wa;
                            }
                        }
                    }
                    if state.settings.is_visible() {
                        state.settings.tick_preview_ext(state.widgets.telemetry_extended());
                        sync_studio_live(state);
                    }
                    sync_wallpaper_interactive_yield(state);
                    update_viz_timer(state);

                    if state.maintenance_ticks >= 75 {
                        state.maintenance_ticks = 0;
                        if state.config.wallpaper_enabled && !state.wallpaper.is_active() {
                            state.wallpaper.trim_gpu_memory();
                        }
                        // Only trim working set when animations & Studio are idle/covered so active
                        // rendering never suffers page-fault stutters every 30s.
                        if state.widgets.is_covered_trimmed()
                            || (!state.wallpaper.is_active()
                                && !state.widgets.has_active_interactive_fx()
                                && !state.widgets.wants_audio_viz_tick()
                                && !state.settings.is_visible())
                        {
                            config::trim_process_working_set();
                        }
                    }
                }
                TIMER_BOOT_WP => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_BOOT_WP);
                    state.boot_wp_pending = false;
                    if !state.shutting_down && state.config.wallpaper_enabled {
                        apply_sanitized_boot_wallpaper(state);
                    }
                }
                TIMER_VIZ_TICK => {
                    let widgets_uncovered =
                        state.config.widgets_enabled && !state.widgets.is_covered_by_maximized();
                    let wp_uncovered = state.config.wallpaper_enabled && state.wallpaper.is_active();
                    if state.game_mode_active
                        && !state.settings.is_visible()
                        && !widgets_uncovered
                        && !wp_uncovered
                    {
                        update_viz_timer(state);
                        return LRESULT(0);
                    }
                    let widgets_audio_on = state.widgets.wants_audio_viz_tick();
                    let widgets_fx = state.widgets.has_active_interactive_fx();
                    let audio_on = state.widgets.is_audio_active();
                    let tb_visible = state.config.native_taskbar_active_enabled()
                        && (!state.hider.is_hidden || state.hider.peek_visible);
                    let tb_fx_on = state.config.tb_show_fx
                        && state.config.tb_viz_style != config::TaskbarVizStyle::Off;
                    let tb_needs_audio = tb_visible && audio_on && tb_fx_on;
                    let tb_ambient_on = tb_visible
                        && tb_fx_on
                        && state.config.tb_ambient_anim
                        && state.config.tb_viz_style.is_ambient_live();
                    let tb_active_decay = tb_visible
                        && tb_fx_on
                        && (state.styler.is_viz_hover_active()
                            || (!tb_ambient_on && state.styler.has_viz_decay()));
                    let dock_vu_active = state.config.dock_active_enabled()
                        && state.config.mac_dock_hide != MacDockHideMode::StealthHide
                        && state.config.w_tray.audio_style
                            == config::TrayAudioMeterStyle::LiveVuEqualizer;
                    let wp_shader_audio = state.config.wallpaper_enabled
                        && state.config.wallpaper_theme.is_shader()
                        && state.config.wallpaper_audio_react
                        && state.wallpaper.is_active();
                    let bands = if tb_needs_audio
                        || tb_ambient_on
                        || tb_active_decay
                        || (audio_on
                            && (state.settings.is_visible() || dock_vu_active || wp_shader_audio))
                    {
                        state.widgets.bands()
                    } else {
                        [0.0; 12]
                    };
                    if widgets_audio_on || widgets_fx {
                        state.widgets.tick_fast();
                    }
                    if dock_vu_active {
                        state
                            .mac_dock
                            .sync_audio_bands(if audio_on { &bands } else { &[0.0; 12] });
                        update_dock_timer(state);
                    }
                    if state.config.notch_enabled && state.config.notch_show_visualizer && audio_on {
                        // Zero-allocation band push (full snapshot syncs on media events & 1s cadence,
                        // NEVER clone album-art Vec<u8> & clipboard strings at 60 FPS inside TIMER_VIZ_TICK!)
                        state.notch.push_bands_fast(bands, audio_on);
                        update_notch_timer(state);
                    }
                    if wp_shader_audio {
                        state
                            .wallpaper
                            .sync_audio_bands(if audio_on { &bands } else { &[0.0; 12] });
                    }
                    // Yield background Settings Studio CPU software preview ticks while the live Dynamic Notch
                    // is actively hovering/expanding/dragging (or expanded while cursor is outside Settings)
                    // so Win32 WM_PAINT never starves 60 FPS TIMER_NOTCH_TICK on the shared UI thread!
                    let notch_priority = state.config.notch_enabled
                        && (state.notch.is_actively_animating()
                            || (state.notch.is_expanded() && !state.settings.is_mouse_inside()));
                    if state.settings.is_visible() && !notch_priority {
                        state.settings.sync_audio_bands_only(if audio_on { bands } else { [0.0; 12] });
                    }
                    if tb_ambient_on || tb_needs_audio || tb_active_decay {
                        state.styler.tick_visualizer(&state.config, &bands);
                    }
                    if !notch_priority {
                        if state.settings.is_taskbar_themes_visible() {
                            state.settings.tick_taskbar_anim();
                        }
                        if state.settings.is_widgets_anim_visible() {
                            state.settings.tick_widgets_anim();
                        }
                    }
                    if state.settings.expire_soundscape_preview_if_needed() {
                        sync_soundscape(state);
                    }
                    if !notch_priority && state.settings.is_studio_preview_visible() {
                        state.settings.tick_studio_preview();
                    }
                    update_viz_timer(state);
                }
                TIMER_BOOT_SETTLE => {
                    // Self-heal Explorer/Progman host readiness during Windows bootup,
                    // short-circuiting immediately on tick 1 when Explorer & DWM are already settled.
                    // Never burn boot_settle_ticks while waiting for TIMER_BOOT_WP on cold logon!
                    if state.boot_settle_ticks == 0 || state.shutting_down {
                        let _ = KillTimer(Some(state.hidden_hwnd), TIMER_BOOT_SETTLE);
                    } else if state.boot_wp_pending {
                        // Wait cleanly for TIMER_BOOT_WP without consuming settle retries
                    } else {
                        state.boot_settle_ticks -= 1;
                        let taskbar_ok = state.hider.main_taskbar_exists();
                        let need_styler_check = state.config.native_taskbar_active_enabled()
                            && (!state.hider.is_hidden || state.hider.peek_visible)
                            && !mac_dock::is_any_tray_overflow_open();
                        let styler_ok = !need_styler_check || state.styler.is_settled(&state.config);
                        let widgets_ok = !(state.config.widgets_enabled
                            || state.config.any_custom_skin_enabled())
                            || state.widgets.has_desktop_host();
                        let wp_has_source = state.config.wallpaper_theme.is_shader()
                            || (!state.config.wallpaper_path.is_empty()
                                && std::path::Path::new(&state.config.wallpaper_path).exists());
                        let wp_ok = evaluate_boot_settle_wp_health(
                            state.config.wallpaper_enabled && wp_has_source,
                            state.boot_wp_pending,
                            state.wallpaper.is_paused_by_cover(),
                            state.wallpaper.is_visible_on_desktop(),
                            state.wallpaper.is_behind_defview(),
                            state.wallpaper.is_shader_surface_healthy(),
                        );

                        if should_short_circuit_boot_settle(taskbar_ok, styler_ok, widgets_ok, wp_ok) {
                            write_status_snapshot("BOOT_SETTLED", state);
                            let _ = KillTimer(Some(state.hidden_hwnd), TIMER_BOOT_SETTLE);
                            config::trim_process_working_set();
                        } else {
                            if taskbar_ok && !styler_ok && !state.styler.is_tap_connecting() {
                                let need_dwm_only = state.styler.tap_connected
                                    && !state.styler.has_dwm_refreshed(&state.config);
                                state.styler.sync_taskbar(&state.config, need_dwm_only);
                            }
                            if !widgets_ok {
                                state.widgets.rebind_desktop_host();
                            }
                            if !wp_ok && !state.boot_wp_pending {
                                if !state.wallpaper.is_visible_on_desktop()
                                    && !state.wallpaper.is_paused_by_cover()
                                {
                                    apply_sanitized_boot_wallpaper(state);
                                } else if !state.wallpaper.ensure_shader_surface_healthy() {
                                    state.wallpaper.place_behind_icons();
                                }
                            }
                        }
                    }
                }
                TIMER_CONFIG_SAVE_DEBOUNCE => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_CONFIG_SAVE_DEBOUNCE);
                    if state.config_dirty {
                        state.config_dirty = false;
                        save_config_async(&state.config);
                    }
                }
                TIMER_AUTO_UPDATE => {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_AUTO_UPDATE);
                    maybe_auto_check_updates_on_open(state, true);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            if state.shutting_down {
                return LRESULT(0);
            }
            if !state.hider.is_hidden {
                state.hider.clear_monitor_cache();
            } else {
                state.hider.refresh_geometry_cache();
            }
            state.styler.on_display_change();
            state.styler.invalidate_cache();
            state.last_dock_reserves.clear();
            state.last_workarea_watchdog = Instant::now() - Duration::from_secs(60);
            state.settings.refresh_monitors();
            state.settings.refresh_win_prefs();
            state.settings.invalidate_redraw();
            state.wallpaper.handle_display_change();
            if state.config.any_match_wallpaper() {
                let _ = theme::ensure_wallpaper_palette_for_config(&state.config, true);
            }
            state.widgets.handle_display_change();
            state.widgets.rebind_desktop_host();
            state.widgets.render();
            state.widgets.ensure_above_desktop();
            refresh_widget_cover_state(state);
            evaluate_mode_and_apply(state, true);
            if state.config.native_taskbar_active_enabled() {
                schedule_pill_rechecks(state.hidden_hwnd);
            }
            let _ = SetTimer(Some(state.hidden_hwnd), TIMER_DISPLAY_SETTLE, 900, None);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if state.shutting_down {
                return LRESULT(0);
            }
            const SPI_SETDESKWALLPAPER_WP: usize = 20;
            const SPI_SETWORKAREA_WP: usize = 47;
            let setting_name = if lparam.0 != 0 {
                PCWSTR(lparam.0 as *const u16).to_string().unwrap_or_default()
            } else {
                String::new()
            };
            let wp_or_theme_changed = wparam.0 == SPI_SETDESKWALLPAPER_WP
                || setting_name.eq_ignore_ascii_case("ImmersiveColorSet")
                || setting_name.eq_ignore_ascii_case("Wallpaper");
            let in_wa_quiet = state
                .self_workarea_broadcast_until
                .map(|t| Instant::now() < t)
                .unwrap_or(false);
            if in_wa_quiet
                && !wp_or_theme_changed
                && (wparam.0 == SPI_SETWORKAREA_WP
                    || setting_name.is_empty()
                    || setting_name.eq_ignore_ascii_case("TraySettings"))
            {
                return LRESULT(0);
            }
            if setting_name.eq_ignore_ascii_case("Environment")
                || setting_name.eq_ignore_ascii_case("intl")
                || setting_name.eq_ignore_ascii_case("Policy")
            {
                return LRESULT(0);
            }
            let is_relevant = wp_or_theme_changed
                || wparam.0 == SPI_SETWORKAREA_WP
                || setting_name.is_empty()
                || setting_name.eq_ignore_ascii_case("TraySettings")
                || setting_name.eq_ignore_ascii_case("UserPreferences");
            if !is_relevant {
                return LRESULT(0);
            }
            if !state.hider.is_hidden {
                state.hider.clear_monitor_cache();
            } else {
                state.hider.refresh_geometry_cache();
            }
            if wparam.0 == SPI_SETWORKAREA_WP || setting_name.is_empty() {
                state.last_dock_reserves.clear();
                state.last_workarea_watchdog = Instant::now() - Duration::from_secs(60);
            }
            state.styler.invalidate_for_layout_change();
            state.settings.refresh_win_prefs();
            if wp_or_theme_changed && state.config.any_match_wallpaper() {
                let _ = theme::ensure_wallpaper_palette_for_config(&state.config, true);
                state.widgets.invalidate_fg_cache();
                state.widgets.apply_config(&state.config);
                state.styler.invalidate_style_only();
                if state.config.dock_active_enabled() {
                    state.mac_dock.mark_dirty_paint();
                }
            }
            if wp_or_theme_changed {
                let sp_pal = theme::resolve_palette_for(&state.config, false);
                state.spotlight.sync_theme(&state.config, &sp_pal);
            }
            if state.hider.is_hidden
                && state.hider.peek_visible
                && state.config.native_taskbar_active_enabled()
                && state.config.mode == TaskbarMode::HoverReveal
            {
                state.hider.keep_peek_topmost(true);
            }
            evaluate_mode_and_apply(state, false);
            if state.config.native_taskbar_active_enabled() {
                schedule_pill_rechecks(state.hidden_hwnd);
            }
            LRESULT(0)
        }
        m if m == WM_POWERBROADCAST_MSG => {
            if !state.shutting_down && is_power_resume_event(wparam.0) {
                if state.config.taskbar_enabled
                    && state.hider.is_hidden
                    && !state.hider.peek_visible
                    && !mac_dock::is_tray_overflow_active()
                {
                    let _ = state.hider.settle_hidden(false);
                }
                if state.config.dock_active_enabled() && !state.game_mode_active {
                    state.mac_dock.ensure_panes_topmost();
                    if state.config.notch_enabled {
                        state.notch.ensure_topmost();
                    }
                    state.settle_hide_retries = state.settle_hide_retries.max(3);
                    let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 120, None);
                }
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_DISPLAY_SETTLE, 850, None);
                diagnostics::record_event("POWER", "resume_reconcile_taskbar_and_dock");
            }
            LRESULT(1)
        }
        m if m == WM_WTSSESSION_CHANGE_MSG => {
            if !state.shutting_down && is_session_unlock_or_connect_event(wparam.0) {
                if state.config.taskbar_enabled
                    && state.hider.is_hidden
                    && !state.hider.peek_visible
                    && !mac_dock::is_tray_overflow_active()
                {
                    let _ = state.hider.settle_hidden(false);
                }
                if state.config.dock_active_enabled() && !state.game_mode_active {
                    state.mac_dock.ensure_panes_topmost();
                    if state.config.notch_enabled {
                        state.notch.ensure_topmost();
                    }
                    state.settle_hide_retries = state.settle_hide_retries.max(3);
                    let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 120, None);
                }
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_DISPLAY_SETTLE, 700, None);
                #[cfg(feature = "store-plus")]
                if state.config.spatial_playlist_enabled
                    && state.config.spatial_playlist_interval_secs == 0
                {
                    let _ = advance_spatial_playlist(state, "session_unlock");
                }
                diagnostics::record_event("SESSION", "unlock_reconcile_taskbar_and_dock");
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let mouse_msg = (lparam.0 & 0xFFFF) as u32;
            match mouse_msg {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    if !mac_dock::is_tray_overflow_suppressing_tray_click() {
                        sync_studio_live(state);
                        state.settings.open(&state.config, state.hider.is_hidden);
                        maybe_auto_check_updates_on_open(state, false);
                    }
                }
                WM_RBUTTONUP => {
                    show_tray_menu(state);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                if is_os_session_ending_lparam(lparam.0) {
                    state.os_session_ending = true;
                    fast_os_session_shutdown(state);
                    unsafe {
                        PostQuitMessage(0);
                    }
                } else {
                    shutdown_app(state);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if hwnd == state.hidden_hwnd {
                shutdown_app(state);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if hwnd == state.hidden_hwnd {
                window_fx::shutdown();
                restore_on_exit(state);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn schedule_pill_rechecks(hwnd: HWND) {
    // Coalesce rapid taskbar icon reorder/open/close bursts into a snappy 60ms UIA remeasure
    // plus a 320ms settle recheck (after TAP v7's 260ms VisualState settle pass) if not settled.
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_PILL_RECHECK_3);
        let _ = SetTimer(Some(hwnd), TIMER_PILL_RECHECK_1, 60, None);
        let _ = SetTimer(Some(hwnd), TIMER_PILL_RECHECK_2, 320, None);
    }
}

fn should_short_circuit_boot_settle(
    taskbar_ok: bool,
    styler_ok: bool,
    widgets_ok: bool,
    wp_ok: bool,
) -> bool {
    taskbar_ok && styler_ok && widgets_ok && wp_ok
}

fn kill_pill_rechecks(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_PILL_RECHECK_1);
        let _ = KillTimer(Some(hwnd), TIMER_PILL_RECHECK_2);
        let _ = KillTimer(Some(hwnd), TIMER_PILL_RECHECK_3);
    }
}

fn sync_dock_snapshots(state: &mut AppState) {
    state
        .widgets
        .set_dock_cc_active(state.mac_dock.is_control_center_popover_open());
    let cc = state.widgets.cc_snapshot();
    state.mac_dock.sync_tray_snapshot(&cc, &state.config);
    if state.mac_dock.is_control_center_popover_open() {
        let sessions = state.widgets.app_audio_sessions();
        state.mac_dock.sync_app_audio_sessions(sessions, &state.config);
    }
    if state.config.w_tray.audio_style == config::TrayAudioMeterStyle::LiveVuEqualizer
        || (state.config.tb_theme.supports_super_dock()
            && state.config.tb_show_fx
            && state.config.tb_viz_style != config::TaskbarVizStyle::Off)
    {
        let bands = if state.widgets.is_audio_active() {
            state.widgets.bands()
        } else {
            [0.0; 12]
        };
        state.mac_dock.sync_audio_bands(&bands);
    }
    let (cpu, ram, _) = state.widgets.telemetry();
    let ms = state.widgets.media_snapshot();
    let track = if ms.is_playing && !ms.title.is_empty() {
        if ms.artist.is_empty() {
            ms.title.clone()
        } else {
            format!("{} - {}", ms.title, ms.artist)
        }
    } else {
        String::new()
    };
    state.mac_dock.sync_telemetry_snapshot(
        (cpu.round() as i32).clamp(0, 100) as u8,
        (ram.round() as i32).clamp(0, 100) as u8,
        &track,
    );
    state
        .mac_dock
        .sync_media_status(&ms.title, &ms.artist, ms.is_playing, &state.config);
    if state.config.wallpaper_enabled
        && state.config.wallpaper_theme == config::LiveWallpaperTheme::SpatialPhotoStudio
    {
        let np = if state.config.spatial_photo_now_playing {
            track.as_str()
        } else {
            ""
        };
        state.wallpaper.set_spatial_now_playing(np);
    }
}

fn step_edge_peek(state: &mut AppState) {
    if state.preview_hold_ticks > 0 {
        state.preview_hold_ticks -= 1;
        if state.preview_hold_ticks == 0 && state.hider.peek_visible {
            let geoms = state.hider.all_edge_geometries();
            let mut pt = POINT::default();
            let hovering_bar = unsafe { GetCursorPos(&mut pt).is_ok() }
                && geoms
                    .iter()
                    .any(|&g| is_cursor_in_taskbar_zone(pt, g, 14));
            if !hovering_bar && !is_shell_flyout_active() {
                state.hider.peek_hide(true);
                state.styler.hide_overlays();
                update_viz_timer(state);
            }
        }
        return;
    }

    let can_peek = matches!(
        state.config.mode,
        TaskbarMode::SmartMaximize | TaskbarMode::HoverReveal
    );
    if !can_peek || !state.hider.is_hidden {
        state.peek_leave_ticks = 0;
        return;
    }

    // Fullscreen Game / Anti-Cheat Safe Mode: never pop up edge-peek taskbar over a game.
    if state.config.game_mode_pause
        && (state.game_mode_active || is_fullscreen_game_or_app_active())
    {
        if state.hider.peek_visible {
            let overlay_only = state.config.mode == TaskbarMode::HoverReveal;
            state.hider.peek_hide(overlay_only);
            state.styler.hide_overlays();
            update_viz_timer(state);
        }
        state.peek_leave_ticks = 0;
        return;
    }

    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt).is_err() } {
        return;
    }
    let geoms = state.hider.all_edge_geometries();
    let overlay_only = state.config.mode == TaskbarMode::HoverReveal;

    if !state.hider.peek_visible {
        if geoms.iter().any(|&g| is_cursor_on_peek_edge(pt, g)) {
            state.hider.peek_show(overlay_only);
            state.styler.invalidate_style_only();
            state.styler.sync_taskbar(&state.config, true);
            schedule_pill_rechecks(state.hidden_hwnd);
            state.peek_leave_ticks = 0;
            update_viz_timer(state);
        }
    } else if geoms
        .iter()
        .any(|&g| is_cursor_in_taskbar_zone(pt, g, 18))
        || is_shell_flyout_active()
    {
        state.hider.keep_peek_topmost(overlay_only);
        state.styler.ensure_zorder_only(&state.config);
        state.peek_leave_ticks = 0;
    } else {
        state.peek_leave_ticks = state.peek_leave_ticks.saturating_add(1);
        if state.peek_leave_ticks >= 6 {
            state.hider.peek_hide(overlay_only);
            state.styler.hide_overlays();
            state.peek_leave_ticks = 0;
            if !state.hidden_hwnd.0.is_null() {
                unsafe {
                    let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 140, None);
                }
            }
            update_viz_timer(state);
        }
    }
}

fn is_cursor_on_peek_edge(pt: POINT, geom: taskbar_hide::TaskbarEdgeGeometry) -> bool {
    let m = geom.mon_rect;
    match geom.edge {
        TaskbarEdge::Left => {
            pt.x >= m.left - 4
                && pt.x <= m.left + 8
                && pt.y >= m.top
                && pt.y <= m.bottom
        }
        TaskbarEdge::Right => {
            pt.x >= m.right - 8
                && pt.x <= m.right + 4
                && pt.y >= m.top
                && pt.y <= m.bottom
        }
        TaskbarEdge::Top => {
            pt.y >= m.top - 4
                && pt.y <= m.top + 8
                && pt.x >= m.left
                && pt.x <= m.right
        }
        TaskbarEdge::Bottom => {
            pt.y >= m.bottom - 8
                && pt.y <= m.bottom + 4
                && pt.x >= m.left
                && pt.x <= m.right
        }
    }
}

fn is_cursor_in_taskbar_zone(
    pt: POINT,
    geom: taskbar_hide::TaskbarEdgeGeometry,
    slack: i32,
) -> bool {
    let b = geom.bar_rect;
    let m = geom.mon_rect;
    let bw = (b.right - b.left).max(48);
    let bh = (b.bottom - b.top).max(48);
    let in_mon_x = pt.x >= m.left - slack && pt.x <= m.right + slack;
    let in_mon_y = pt.y >= m.top - slack && pt.y <= m.bottom + slack;
    match geom.edge {
        TaskbarEdge::Left => in_mon_y && pt.x >= m.left - 8 && pt.x <= m.left + bw + slack,
        TaskbarEdge::Right => in_mon_y && pt.x >= m.right - bw - slack && pt.x <= m.right + 8,
        TaskbarEdge::Top => in_mon_x && pt.y >= m.top - 8 && pt.y <= m.top + bh + slack,
        TaskbarEdge::Bottom => in_mon_x && pt.y >= m.bottom - bh - slack && pt.y <= m.bottom + 8,
    }
}

fn sync_clock_24h_if_changed(state: &mut AppState) {
    let cur = state.config.w_clock.use_24h.unwrap_or(state.config.widgets_24h);
    if cur != state.last_applied_24h {
        state.last_applied_24h = cur;
        state.config.set_clock_24h(cur);
        config::apply_win_clock_24h(cur);
        if state.config.dock_active_enabled() {
            state.mac_dock.force_clock_refresh(&state.config);
        }
    }
}

fn schedule_config_save(state: &mut AppState) {
    state.config_dirty = true;
    if !state.hidden_hwnd.0.is_null() {
        unsafe {
            let _ = SetTimer(Some(state.hidden_hwnd), TIMER_CONFIG_SAVE_DEBOUNCE, 250, None);
        }
    } else {
        state.config_dirty = false;
        save_config_async(&state.config);
    }
}

fn toggle_taskbar_manual(state: &mut AppState) {
    state.preview_hold_ticks = 0;
    if !state.config.taskbar_enabled {
        // Re-enable AutumnDeck Taskbar / Dock cleanly when the user explicitly triggers Ctrl+Alt+T
        state.config.taskbar_enabled = true;
        schedule_config_save(state);
        evaluate_mode_and_apply(state, true);
        state.settings.sync_from_config(&state.config);
        return;
    }
    if state.config.dock_active_enabled() {
        state.config.mac_dock_hide = if state.config.mac_dock_hide == MacDockHideMode::StealthHide {
            MacDockHideMode::AlwaysVisible
        } else {
            MacDockHideMode::StealthHide
        };
        state.config.sync_hide_mode_from_dock();
    } else {
        state.config.mode = if state.hider.is_hidden {
            TaskbarMode::AlwaysVisible
        } else {
            TaskbarMode::StealthHide
        };
        state.config.sync_dock_hide_from_mode();
    }
    schedule_config_save(state);
    evaluate_mode_and_apply(state, true);
    state.settings.sync_from_config(&state.config);
}

fn handle_settings_command(state: &mut AppState, cmd: SettingsCommand, prev_pill: PillMode) {
    match cmd {
        SettingsCommand::None => {}
        SettingsCommand::ModeChanged(mode) => {
            state.preview_hold_ticks = 0;
            state.config.mode = mode;
            state.config.sync_dock_hide_from_mode();
            schedule_config_save(state);
            evaluate_mode_and_apply(state, true);
            write_status_snapshot("MODE", state);
        }
        SettingsCommand::ToggleTaskbarNow => {
            toggle_taskbar_manual(state);
        }
        SettingsCommand::StylePreview => {
            if !state.config.taskbar_enabled {
                return;
            }
            if state.config.dock_active_enabled() {
                state.mac_dock.mark_dirty_paint();
                state.mac_dock.tick(&state.config);
            } else {
                if state.hider.is_hidden && state.config.mode != TaskbarMode::StealthHide {
                    state.hider.peek_show(true);
                    state.preview_hold_ticks = 30;
                }
                if !state.hider.is_hidden || state.hider.peek_visible {
                    state.styler.sync_style_fast(&state.config);
                }
            }
            return;
        }
        SettingsCommand::MacDockPreview => {
            if state.config.dock_active_enabled() {
                state.mac_dock.mark_dirty_paint();
                state.mac_dock.tick(&state.config);
            }
            return;
        }
        SettingsCommand::StyleUpdated => {
            schedule_config_save(state);
            let sp_pal = theme::resolve_palette_for(&state.config, false);
            state.spotlight.sync_theme(&state.config, &sp_pal);
            if !state.config.taskbar_enabled {
                evaluate_mode_and_apply(state, true);
                sync_studio_live(state);
                write_status_snapshot("TASKBAR_OFF", state);
                return;
            }
            if state.config.tb_match_wallpaper {
                if !state.wallpaper.resample_live_palette() {
                    let _ = theme::ensure_wallpaper_palette_for_config(&state.config, false);
                }
            }
            if !state.config.tb_show_fx
                || state.config.tb_viz_style == config::TaskbarVizStyle::Off
                || (!state.config.tb_viz_style.is_ambient_live() && !state.widgets.is_audio_active())
            {
                state.styler.clear_viz_energy();
            }
            let want_dock = state.config.dock_active_enabled();
            let switched_dock = want_dock != state.mac_dock.is_active();
            if switched_dock {
                state.mode_switch_settle_until =
                    Some(Instant::now() + Duration::from_millis(550));
                if !want_dock {
                    state.styler.invalidate_for_layout_change();
                }
                evaluate_mode_and_apply(state, true);
                if state.hider.is_hidden
                    && state.config.mode != TaskbarMode::StealthHide
                    && !want_dock
                {
                    state.hider.peek_show(true);
                    state.preview_hold_ticks = 30;
                    state.styler.sync_taskbar(&state.config, true);
                    schedule_pill_rechecks(state.hidden_hwnd);
                }
            } else if want_dock {
                // Full dock sync so switching between Dock themes (e.g., 3-Island -> HUD Deck -> Full Edge)
                // immediately rebuilds slots, updates layout metrics, and reconciles work-area reserves.
                evaluate_mode_and_apply(state, true);
            } else {
                if state.hider.is_hidden && state.config.mode != TaskbarMode::StealthHide {
                    state.hider.peek_show(true);
                    state.preview_hold_ticks = 30;
                }
                let shape_changed = state.config.pill_mode != prev_pill;
                if shape_changed {
                    state.styler.invalidate_cache();
                    if !state.hider.is_hidden || state.hider.peek_visible {
                        state.styler.sync_taskbar(&state.config, true);
                        schedule_pill_rechecks(state.hidden_hwnd);
                    }
                } else {
                    state.styler.invalidate_style_only();
                    if !state.hider.is_hidden || state.hider.peek_visible {
                        state.styler.sync_style_fast(&state.config);
                    }
                }
            }
            if state.config.show_apps
                && !state.config.apps_match_wallpaper
                && !state.config.apps_use_custom_color
            {
                state.widgets.apply_config(&state.config);
            }
            sync_studio_live(state);
            let sp_pal = theme::resolve_palette_for(&state.config, false);
            state.spotlight.sync_theme(&state.config, &sp_pal);
            update_viz_timer(state);
            update_dock_timer(state);
            update_tray_tooltip(state.hidden_hwnd, state.hider.is_hidden, &state.config);
            write_status_snapshot("STYLE", state);
        }
        SettingsCommand::LayoutPrefUpdated => {
            if !state.config.taskbar_enabled {
                write_status_snapshot("LAYOUT", state);
            } else if state.config.dock_active_enabled() {
                // Never peek-show the native Windows taskbar above the interactive Dock!
                // Explorer broadcasts WM_SETTINGCHANGE after registry pref writes, so re-assert
                // hidden state + Dock topmost instead.
                if state.hider.is_hidden && !mac_dock::is_tray_overflow_active() {
                    let _ = state.hider.settle_hidden(false);
                    if !state.game_mode_active {
                        state.mac_dock.ensure_panes_topmost();
                        if state.config.notch_enabled {
                            state.notch.ensure_topmost();
                        }
                    }
                    state.settle_hide_retries = state.settle_hide_retries.max(2);
                    unsafe {
                        let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 120, None);
                    }
                }
                write_status_snapshot("LAYOUT", state);
            } else {
                if state.hider.is_hidden && state.config.mode != TaskbarMode::StealthHide {
                    state.hider.peek_show(true);
                    state.preview_hold_ticks = 30;
                }
                state.styler.invalidate_for_layout_change();
                if !state.hider.is_hidden || state.hider.peek_visible {
                    state.styler.sync_taskbar(&state.config, true);
                    schedule_pill_rechecks(state.hidden_hwnd);
                }
                write_status_snapshot("LAYOUT", state);
            }
        }
        SettingsCommand::WidgetsConfigUpdated => {
            sync_clock_24h_if_changed(state);
            schedule_config_save(state);
            state.widgets.apply_config(&state.config);
            refresh_widget_cover_state(state);
            if state.config.dock_active_enabled() {
                state.mac_dock.force_clock_refresh(&state.config);
            }
            update_viz_timer(state);
            sync_studio_live(state);
            write_status_snapshot("WIDGETS", state);
        }
        SettingsCommand::WallpaperConfigUpdated => {
            unsafe {
                let _ = KillTimer(Some(state.hidden_hwnd), TIMER_BOOT_WP);
            }
            let prev_wp_enabled = state.wallpaper.is_enabled();
            let prev_wp_path = state.wallpaper.active_path().to_string();
            schedule_config_save(state);
            state.wallpaper.attach();
            state
                .wallpaper
                .set_chameleon_sampling(state.config.any_match_wallpaper());
            apply_wallpaper_with_smart_rules(state, true);
            if state.config.wallpaper_enabled {
                refresh_wallpaper_cover_state(state);
            }
            update_viz_timer(state);
            let wp_media_changed = prev_wp_enabled != state.wallpaper.is_enabled()
                || !prev_wp_path.eq_ignore_ascii_case(&state.config.wallpaper_path);
            if wp_media_changed {
                if state.config.any_match_wallpaper() && !state.wallpaper.is_static_loading() {
                    if !state.wallpaper.resample_live_palette() {
                        let _ = theme::ensure_wallpaper_palette_for_config(&state.config, true);
                    }
                    state.widgets.invalidate_fg_cache();
                    state.widgets.apply_config(&state.config);
                }
                if !state.hider.is_hidden || state.hider.peek_visible {
                    state.styler.invalidate_style_only();
                    state.styler.sync_style_fast(&state.config);
                }
                state.widgets.rebind_desktop_host();
            }
            if state.config.widgets_enabled {
                state.widgets.apply_config(&state.config);
            }
            sync_studio_live(state);
            write_status_snapshot("WALLPAPER", state);
        }
        #[cfg(feature = "store-plus")]
        SettingsCommand::SpatialPlaylistNext => {
            if !advance_spatial_playlist(state, "manual_next") {
                sync_studio_live(state);
            }
        }
        SettingsCommand::PreviewSpatialTransition => {
            schedule_config_save(state);
            apply_wallpaper_with_smart_rules(state, false);
            let _ = state
                .wallpaper
                .preview_spatial_transition(state.config.spatial_playlist_transition);
            sync_studio_live(state);
        }
        SettingsCommand::DownloadSpatialAiDepth => {
            schedule_config_save(state);
            let _ = ai_depth::start_background_model_download(
                state.hidden_hwnd,
                WM_APP_AI_DEPTH_STATE,
            );
            state.settings.notify_ai_depth_state_changed();
        }
        SettingsCommand::ResampleWallpaper => {
            schedule_config_save(state);
            state
                .wallpaper
                .set_chameleon_sampling(state.config.any_match_wallpaper());
            if !state.wallpaper.resample_live_palette() {
                let _ = theme::ensure_wallpaper_palette_for_config(&state.settings.draft_cfg, true);
            }
            if state.config.any_match_wallpaper() {
                state.widgets.invalidate_fg_cache();
                state.widgets.apply_config(&state.config);
            }
            if (!state.hider.is_hidden || state.hider.peek_visible) && state.config.tb_match_wallpaper {
                state.styler.invalidate_style_only();
                state.styler.sync_style_fast(&state.config);
            }
            if state.config.mac_dock_enabled && state.config.tb_match_wallpaper {
                state.mac_dock.mark_dirty_paint();
                state.mac_dock.tick(&state.config);
            }
            sync_studio_live(state);
        }
        SettingsCommand::StopExternalLively => {
            video_wallpaper::stop_external_lively();
            if state.config.wallpaper_enabled {
                state.wallpaper.apply_config(&state.config);
                state.widgets.rebind_desktop_host();
            }
            sync_studio_live(state);
        }
        SettingsCommand::ResetWallpaperSim => {
            state.wallpaper.reset_live_shader_sim();
        }
        SettingsCommand::MacDockUpdated => {
            sync_clock_24h_if_changed(state);
            sync_spotlight_hotkey(state);
            let sp_pal = theme::resolve_palette_for(&state.config, false);
            state.spotlight.sync_theme(&state.config, &sp_pal);
            schedule_config_save(state);
            evaluate_mode_and_apply(state, true);
            state.mac_dock.refresh_open_popover_for_config(&state.config);
            state.widgets.apply_config(&state.config);
            if state.config.notch_enabled {
                sync_notch_snapshot(state);
                state.notch.sync_config(&state.config);
                update_notch_timer(state);
            }
            sync_studio_live(state);
            write_status_snapshot("MAC_DOCK", state);
        }
        SettingsCommand::NotchUpdated => {
            schedule_config_save(state);
            state.wallpaper.set_chameleon_sampling(state.config.any_match_wallpaper());
            if state.config.notch_enabled {
                sync_notch_snapshot(state);
                state.notch.sync_config(&state.config);
            } else {
                state.notch.disable();
                state.widgets.set_notch_active(false, false);
            }
            update_notch_timer(state);
            update_viz_timer(state);
            sync_studio_live(state);
            write_status_snapshot("NOTCH", state);
        }
        SettingsCommand::NotchToggleEdgeLight => {
            let _ = state.notch.toggle_edge_light(&state.config);
            sync_studio_live(state);
        }
        SettingsCommand::NotchTogglePrivacyCloak => {
            let _ = state.notch.toggle_privacy_cloak();
            sync_studio_live(state);
        }
        SettingsCommand::NotchOpenTeleprompter => {
            if !state.config.notch_enabled {
                state.config.notch_enabled = true;
                schedule_config_save(state);
                sync_notch_snapshot(state);
                state.notch.sync_config(&state.config);
            }
            state.notch.open_teleprompter();
            update_notch_timer(state);
            sync_studio_live(state);
        }
        SettingsCommand::NotchStartRecFull => {
            if !state.config.notch_enabled {
                state.config.notch_enabled = true;
                schedule_config_save(state);
                sync_notch_snapshot(state);
                state.notch.sync_config(&state.config);
            }
            state.notch.start_recording_full(&state.config);
            update_notch_timer(state);
            sync_studio_live(state);
        }
        SettingsCommand::NotchStartRecArea => {
            if !state.config.notch_enabled {
                state.config.notch_enabled = true;
                schedule_config_save(state);
                sync_notch_snapshot(state);
                state.notch.sync_config(&state.config);
            }
            state.notch.start_recording_area();
            update_notch_timer(state);
            sync_studio_live(state);
        }
        SettingsCommand::NotchStopRec => {
            state.notch.stop_recording();
            sync_studio_live(state);
        }
        SettingsCommand::NotchTestAgentEvent => {
            if !state.config.notch_enabled {
                state.config.notch_enabled = true;
                schedule_config_save(state);
                sync_notch_snapshot(state);
                state.notch.sync_config(&state.config);
            }
            state.notch.trigger_test_agent_event();
            state.notch.tick(&state.config, state.game_mode_active);
            update_notch_timer(state);
            sync_studio_live(state);
        }
        SettingsCommand::NotchTestNotice => {
            if !state.config.notch_enabled {
                state.config.notch_enabled = true;
                schedule_config_save(state);
                sync_notch_snapshot(state);
                state.notch.sync_config(&state.config);
            }
            state.notch.trigger_test_notice();
            state.notch.tick(&state.config, state.game_mode_active);
            update_notch_timer(state);
            sync_studio_live(state);
        }
        SettingsCommand::NotchRequestNotifAccess => {
            notch_feeds::request_notification_access_async();
        }
        SettingsCommand::SuiteApplied => {
            schedule_config_save(state);
            let sp_pal = theme::resolve_palette_for(&state.config, false);
            state.spotlight.sync_theme(&state.config, &sp_pal);
            if state.wallpaper.is_enabled() != state.config.wallpaper_enabled
                || state.wallpaper.active_theme() != state.config.wallpaper_theme
            {
                unsafe {
                    let _ = KillTimer(Some(state.hidden_hwnd), TIMER_BOOT_WP);
                }
                state.wallpaper.attach();
                state
                    .wallpaper
                    .set_chameleon_sampling(state.config.any_match_wallpaper());
                apply_wallpaper_with_smart_rules(state, true);
                if state.config.wallpaper_enabled {
                    refresh_wallpaper_cover_state(state);
                }
            }
            if state.config.any_match_wallpaper() {
                if !state.wallpaper.resample_live_palette() {
                    let _ = theme::ensure_wallpaper_palette_for_config(&state.config, true);
                }
            }
            state.styler.invalidate_cache();
            evaluate_mode_and_apply(state, true);
            if state.config.dock_active_enabled() {
                state.mac_dock.mark_dirty_paint();
                state.mac_dock.tick(&state.config);
            }
            state.widgets.apply_config(&state.config);
            sync_studio_live(state);
            let sp_pal = theme::resolve_palette_for(&state.config, false);
            state.spotlight.sync_theme(&state.config, &sp_pal);
            update_viz_timer(state);
            update_tray_tooltip(state.hidden_hwnd, state.hider.is_hidden, &state.config);
            diagnostics::record_event(
                "SUITE",
                &format!(
                    "applied={} dock={}",
                    state.config.active_suite, state.config.mac_dock_enabled
                ),
            );
            write_status_snapshot("SUITE", state);
        }
        SettingsCommand::ConfigImported => {
            unsafe {
                let _ = KillTimer(Some(state.hidden_hwnd), TIMER_BOOT_WP);
            }
            schedule_config_save(state);
            state
                .wallpaper
                .set_chameleon_sampling(state.config.any_match_wallpaper());
            state.wallpaper.apply_config(&state.config);
            if state.config.any_match_wallpaper() {
                if !state.wallpaper.resample_live_palette() {
                    let _ = theme::ensure_wallpaper_palette_for_config(&state.config, true);
                }
            }
            state.styler.invalidate_cache();
            evaluate_mode_and_apply(state, true);
            if state.config.dock_active_enabled() {
                state.mac_dock.mark_dirty_paint();
                state.mac_dock.tick(&state.config);
            }
            state.widgets.apply_config(&state.config);
            state.widgets.rebind_desktop_host();
            sync_studio_live(state);
            let sp_pal = theme::resolve_palette_for(&state.config, false);
            state.spotlight.sync_theme(&state.config, &sp_pal);
            update_viz_timer(state);
            update_dock_timer(state);
            update_tray_tooltip(state.hidden_hwnd, state.hider.is_hidden, &state.config);
            diagnostics::record_event(
                "CONFIG_IMPORT",
                &format!(
                    "suite={} theme={} wp={}",
                    state.config.active_suite,
                    state.config.tb_theme.as_str(),
                    state.config.wallpaper_enabled
                ),
            );
            write_status_snapshot("IMPORT", state);
        }
        SettingsCommand::GameModeUpdated => {
            schedule_config_save(state);
            diagnostics::record_event(
                "GAME_MODE",
                if state.config.game_mode_pause { "enabled" } else { "disabled" },
            );
            if state.hider.is_hidden
                && state.hider.peek_visible
                && state.config.native_taskbar_active_enabled()
                && state.config.mode == TaskbarMode::HoverReveal
            {
                state.hider.keep_peek_topmost(true);
            }
            evaluate_mode_and_apply(state, false);
        }
        SettingsCommand::ExportDiagnostics => {
            if diagnostics::export_support_bundle(&state.config, state.game_mode_active, true)
                .is_ok()
            {
                state.settings.mark_diagnostics_exported();
            }
        }
        SettingsCommand::PortableModeUpdated => {
            std::thread::spawn(|| {
                config::ensure_theme_folders_on_disk();
            });
            schedule_config_save(state);
            state.wallpaper.apply_config(&state.config);
            sync_studio_live(state);
            diagnostics::record_event(
                "PORTABLE",
                &format!(
                    "portable={} dir={}",
                    config::is_portable_mode(),
                    diagnostics::sanitize_user_paths(&config::app_data_dir().to_string_lossy())
                ),
            );
            write_status_snapshot("PORTABLE_MODE", state);
        }
        SettingsCommand::OnboardingFinished => {
            schedule_config_save(state);
            diagnostics::record_event(
                "ONBOARDING",
                &format!("completed suite={}", state.config.active_suite),
            );
        }
        SettingsCommand::StoreReviewUpdated => {
            schedule_config_save(state);
            diagnostics::record_event(
                "STORE_REVIEW",
                &format!(
                    "dismissed={} launches={} msix={}",
                    state.config.store_review_dismissed,
                    state.config.app_launch_count,
                    config::is_msix_packaged()
                ),
            );
        }
        SettingsCommand::RefreshWeatherLocation => {
            state.widgets.trigger_weather_refresh();
            diagnostics::record_event("WEATHER", "manual_auto_locate_refresh");
        }
        SettingsCommand::SecondaryDisplayUpdated => {
            schedule_config_save(state);
            state
                .hider
                .set_include_secondary(state.config.secondary_display_enabled);
            state.styler.invalidate_cache();
            evaluate_mode_and_apply(state, true);
            apply_wallpaper_with_smart_rules(state, false);
            if state.config.dock_active_enabled() {
                state.mac_dock.mark_dirty_paint();
                state.mac_dock.tick(&state.config);
                update_dock_timer(state);
            }
            state.widgets.apply_config(&state.config);
            refresh_widget_cover_state(state);
            update_viz_timer(state);
            sync_studio_live(state);
            diagnostics::record_event(
                "DISPLAY",
                &format!(
                    "secondary={} sec_scene={} sec_dock={}",
                    state.config.secondary_display_enabled,
                    state.config.secondary_wallpaper_theme.as_str(),
                    state
                        .config
                        .secondary_dock_edge
                        .map(|e| e.as_str())
                        .unwrap_or("inherit"),
                ),
            );
            write_status_snapshot("SECONDARY_DISPLAY", state);
        }
        SettingsCommand::StudioAppearanceUpdated => {
            i18n::set_active_language(state.config.app_language);
            state.widgets.apply_config(&state.config);
            if state.config.dock_active_enabled() {
                state.mac_dock.force_clock_refresh(&state.config);
            }
            schedule_config_save(state);
            diagnostics::record_event(
                "STUDIO_UI",
                &format!(
                    "theme={} scale={} font={} lang={}",
                    state.config.studio_theme.as_str(),
                    state.config.studio_scale_pct,
                    state.config.studio_font_scale_pct,
                    state.config.app_language.code()
                ),
            );
        }
        SettingsCommand::AutoUpdatePrefUpdated => {
            schedule_config_save(state);
            diagnostics::record_event(
                "UPDATE",
                &format!("auto_check={}", state.config.auto_check_updates),
            );
        }
        SettingsCommand::TriggerUpdateAction => {
            state.updater.trigger_primary_action(state.settings.hwnd());
        }
        #[cfg(feature = "store-plus")]
        SettingsCommand::PurchasePlusAddon => {
            state.plus.start_purchase(state.settings.hwnd());
        }
        #[cfg(feature = "store-plus")]
        SettingsCommand::RestorePlusPurchases => {
            state.plus.refresh_async(state.settings.hwnd(), true);
        }
        #[cfg(feature = "store-plus")]
        SettingsCommand::ApplyPlusMakeoverPack => {
            unsafe {
                let _ = KillTimer(Some(state.hidden_hwnd), TIMER_BOOT_WP);
            }
            schedule_config_save(state);
            state.wallpaper.attach();
            state
                .wallpaper
                .set_chameleon_sampling(state.config.any_match_wallpaper());
            apply_wallpaper_with_smart_rules(state, true);
            if state.config.wallpaper_enabled {
                refresh_wallpaper_cover_state(state);
            }
            state.styler.invalidate_cache();
            evaluate_mode_and_apply(state, true);
            if state.config.dock_active_enabled() {
                state.mac_dock.clear_icon_cache();
                state.mac_dock.mark_dirty_paint();
                state.mac_dock.tick(&state.config);
                update_dock_timer(state);
            }
            state.widgets.apply_config(&state.config);
            state.widgets.rebind_desktop_host();
            sync_soundscape(state);
            sync_studio_live(state);
            let sp_pal = theme::resolve_palette_for(&state.config, false);
            state.spotlight.sync_theme(&state.config, &sp_pal);
            update_viz_timer(state);
            update_tray_tooltip(state.hidden_hwnd, state.hider.is_hidden, &state.config);
            diagnostics::record_event(
                "PLUS_PACK",
                &format!(
                    "applied={} theme={} soundscape={}",
                    state.config.active_suite,
                    state.config.wallpaper_theme.as_str(),
                    state.config.soundscape_track.as_str()
                ),
            );
            write_status_snapshot("PLUS_PACK", state);
        }
        #[cfg(all(feature = "store-plus", debug_assertions))]
        SettingsCommand::ToggleDevPlusOverride => {
            state.plus.toggle_dev_override();
        }
        SettingsCommand::SoundscapeUpdated => {
            schedule_config_save(state);
            sync_soundscape(state);
            diagnostics::record_event(
                "SOUNDSCAPE",
                &format!(
                    "track={} vol={} pause_media={}",
                    state.config.soundscape_track.as_str(),
                    state.config.soundscape_volume_pct,
                    state.config.soundscape_pause_on_media
                ),
            );
        }
        SettingsCommand::SoundscapePreviewUpdated => {
            sync_soundscape(state);
            update_viz_timer(state);
        }
        SettingsCommand::SmartRulesUpdated => {
            schedule_config_save(state);
            apply_wallpaper_with_smart_rules(state, false);
            diagnostics::record_event(
                "SMART_RULES",
                &format!(
                    "enabled={} day={}@{:02}h night={}@{:02}h focus_eco={}",
                    state.config.smart_rules_enabled,
                    state.config.smart_day_theme.as_str(),
                    state.config.smart_day_start_hour,
                    state.config.smart_night_theme.as_str(),
                    state.config.smart_night_start_hour,
                    state.config.smart_focus_eco_apps
                ),
            );
        }
        SettingsCommand::MinimizeStudio => {
            let studio_hw = state.settings.hwnd();
            if !studio_hw.0.is_null() {
                let handled = state.config.dock_active_enabled()
                    && state
                        .mac_dock
                        .icon_rect_and_edge_for_window(studio_hw, &state.config)
                        .is_some_and(|(ir, edge)| {
                            window_fx::trigger_minimize_fx(studio_hw, ir, edge, &state.config)
                        });
                if !handled {
                    unsafe {
                        let _ = ShowWindow(studio_hw, SW_MINIMIZE);
                    }
                }
            }
            return;
        }
        #[cfg(not(feature = "store-plus"))]
        SettingsCommand::RestartAsAdmin => {
            if let Ok(exe) = std::env::current_exe() {
                let exe_w = to_wide(&exe.to_string_lossy());
                let params_w = to_wide("--replace --settings");
                unsafe {
                    let _ = windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        w!("runas"),
                        PCWSTR(exe_w.as_ptr()),
                        PCWSTR(params_w.as_ptr()),
                        PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
            }
            return;
        }
        SettingsCommand::QuitApp => {
            shutdown_app(state);
            return;
        }
    }
    if state.settings.is_visible() && !state.settings.hwnd().0.is_null() {
        unsafe {
            let _ = SetWindowPos(
                state.settings.hwnd(),
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    state
        .wallpaper
        .set_chameleon_sampling(state.config.any_match_wallpaper());
    state.widgets.sync_cfg_snapshot(&state.config);
    update_viz_timer(state);
    update_dock_timer(state);
}

fn sync_spotlight_hotkey(state: &AppState) {
    unsafe {
        let _ = UnregisterHotKey(Some(state.hidden_hwnd), HOTKEY_SPOTLIGHT_ID);
        if state.config.spotlight_hotkey_enabled {
            let _ = RegisterHotKey(
                Some(state.hidden_hwnd),
                HOTKEY_SPOTLIGHT_ID,
                HOT_KEY_MODIFIERS(MOD_ALT.0 | MOD_NOREPEAT.0),
                VK_SPACE,
            );
        }
    }
}

fn handle_dock_action(state: &mut AppState, act: MacDockAction) {
    match act {
        MacDockAction::None => {}
        MacDockAction::OpenSpotlight => {
            let pal = theme::resolve_palette_for(&state.config, false);
            state.spotlight.toggle(&state.config, &pal);
        }
        MacDockAction::OpenSettingsDock => {
            sync_studio_live(state);
            state
                .settings
                .open_taskbar_customize(&state.config, state.hider.is_hidden);
        }
        MacDockAction::ConfigUpdated => {
            sync_clock_24h_if_changed(state);
            evaluate_mode_and_apply(state, true);
            state.widgets.apply_config(&state.config);
            state.settings.sync_from_config(&state.config);
            sync_studio_live(state);
        }
        MacDockAction::TraySetVolume(v) => {
            state.widgets.send_media_action(CcAction::SetVolume(v));
        }
        MacDockAction::TrayToggleMute => {
            state.widgets.send_media_action(CcAction::ToggleMute);
        }
        MacDockAction::TrayToggleWifi => {
            state.widgets.send_media_action(CcAction::ToggleWifi);
        }
        MacDockAction::TrayRefreshWifi => {
            state.widgets.send_media_action(CcAction::RefreshWifiList);
        }
        MacDockAction::TrayConnectWifi {
            ssid,
            profile_name,
            password,
            auth_kind,
        } => {
            state.widgets.send_media_action(CcAction::ConnectWifi {
                ssid,
                profile_name,
                password,
                auth_kind,
            });
        }
        MacDockAction::TrayDisconnectWifi => {
            state.widgets.send_media_action(CcAction::DisconnectWifi);
        }
        MacDockAction::TrayToggleBt => {
            state.widgets.send_media_action(CcAction::ToggleBt);
        }
        MacDockAction::TrayRefreshBt => {
            state.widgets.send_media_action(CcAction::RefreshBtList);
        }
        MacDockAction::TrayToggleBtDevice {
            name,
            address,
            connect,
        } => {
            state.widgets.send_media_action(CcAction::ToggleBtDevice {
                name,
                address,
                connect,
            });
        }
        MacDockAction::TrayToggleHotspot => {
            state.widgets.send_media_action(CcAction::ToggleHotspot);
        }
        MacDockAction::TrayToggleAirplane => {
            state.widgets.send_media_action(CcAction::ToggleAirplane);
        }
        MacDockAction::TrayToggleNightLight => {
            state.widgets.send_media_action(CcAction::ToggleNightLight);
        }
        MacDockAction::TrayToggleEnergySaver => {
            state.widgets.send_media_action(CcAction::ToggleEnergySaver);
        }
        MacDockAction::TrayToggleNearby => {
            state.widgets.send_media_action(CcAction::ToggleNearby);
        }
        MacDockAction::TrayToggleCaptions => {
            state.widgets.send_media_action(CcAction::ToggleCaptions);
        }
        MacDockAction::TrayToggleDnd => {
            state.widgets.send_media_action(CcAction::ToggleDnd);
        }
        MacDockAction::TrayToggleMicMute => {
            state.widgets.send_media_action(CcAction::ToggleMicMute);
        }
        MacDockAction::TrayToggleAccessibilityItem(idx) => {
            state
                .widgets
                .send_media_action(CcAction::ToggleAccessibilityItem(idx));
        }
        MacDockAction::TrayRefreshVpn => {
            state.widgets.send_media_action(CcAction::RefreshVpnList);
        }
        MacDockAction::TrayToggleVpn { name, connect } => {
            state
                .widgets
                .send_media_action(CcAction::ToggleVpn { name, connect });
        }
        MacDockAction::TraySetAppVolume { pid, pct } => {
            state
                .widgets
                .send_media_action(CcAction::SetAppVolume { pid, pct });
        }
        MacDockAction::TrayToggleAppMute(pid) => {
            state
                .widgets
                .send_media_action(CcAction::ToggleAppMute(pid));
        }
        MacDockAction::TrayOpenCast => {
            state.widgets.send_media_action(CcAction::OpenCast);
        }
        MacDockAction::TrayOpenProject => {
            state.widgets.send_media_action(CcAction::OpenProject);
        }
        MacDockAction::TraySetProjectTopology(topo) => {
            state
                .widgets
                .send_media_action(CcAction::SetProjectTopology(topo));
        }
        MacDockAction::TraySetAudioOutput(id) => {
            state.widgets.send_media_action(CcAction::SetAudioOutput(id));
        }
        MacDockAction::TraySetBrightness(v) => {
            state.widgets.send_media_action(CcAction::SetBrightness(v));
        }
        MacDockAction::MediaPrev => {
            state.widgets.send_media_action(CcAction::MediaPrev);
        }
        MacDockAction::MediaPlayPause => {
            state.widgets.send_media_action(CcAction::MediaPlayPause);
        }
        MacDockAction::MediaNext => {
            state.widgets.send_media_action(CcAction::MediaNext);
        }
        #[cfg(not(feature = "store-plus"))]
        MacDockAction::RestartAsAdmin => {
            if let Ok(exe) = std::env::current_exe() {
                let exe_w = to_wide(&exe.to_string_lossy());
                let params_w = to_wide("--replace --minimized");
                unsafe {
                    let _ = windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        w!("runas"),
                        PCWSTR(exe_w.as_ptr()),
                        PCWSTR(params_w.as_ptr()),
                        PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
            }
        }
    }
    let cc_open = state.mac_dock.is_control_center_popover_open();
    state.widgets.set_dock_cc_active(cc_open);
    if cc_open {
        let sessions = state.widgets.app_audio_sessions();
        state.mac_dock.sync_app_audio_sessions(sessions, &state.config);
    }
    update_dock_timer(state);
}

fn sync_notch_snapshot(state: &mut AppState) {
    let want_cc = state.config.notch_enabled
        && (state.config.notch_show_hud_alerts || state.notch.is_expanded());
    let want_tel = state.config.notch_enabled
        && (state.notch.is_expanded()
            || state.config.notch_idle_mode == config::NotchIdleMode::ClockAndVitals
            || (state.game_mode_active
                && state.config.notch_hide_fullscreen
                && state.config.notch_game_mode_style == 1));
    state.widgets.set_notch_active(want_cc, want_tel);

    let (cpu, gpu, ram, temp, bat) = state.widgets.telemetry_extended();
    let audio_active = state.widgets.is_audio_active();
    let bands = if audio_active {
        state.widgets.bands()
    } else {
        [0.0; 12]
    };
    let clean_top = state.config.is_clean_top_bar_active()
        && state.config.clean_top_bar_edge == config::CleanTopBarEdge::Top;
    let clean_top_floating = clean_top && state.config.resolved_clean_top_bar_floating();
    // Safe top-bar center budget so compact Notch never overlaps left Global Menu or right Tray
    let top_bar_safe_max_w = if clean_top { 248.0 } else { 0.0 };
    let clip_items: Vec<String> = state
        .widgets
        .ext_state
        .clip_items
        .iter()
        .take(4)
        .map(|(s, _)| s.clone())
        .collect();
    let w0 = &state.widgets.ext_state.weather[0];
    let weather_valid =
        state.widgets.ext_state.weather_live_loaded || w0.city != "Local Sky";
    let snap = dynamic_notch::NotchLiveSnapshot {
        media: state.widgets.media_snapshot(),
        timeline: state.widgets.media_timeline(),
        cc: state.widgets.cc_snapshot(),
        app_sessions: state.widgets.app_audio_sessions(),
        bands,
        audio_active,
        cpu_pct: cpu,
        gpu_pct: gpu,
        ram_pct: ram,
        temp_c: temp,
        bat_pct: bat,
        net_down_mbps: (state.widgets.ext_state.down_bps / 1_048_576.0).max(0.0),
        net_up_mbps: (state.widgets.ext_state.up_bps / 1_048_576.0).max(0.0),
        weather_temp_c: w0.temp_c,
        weather_cond: w0.condition.to_string(),
        weather_city: w0.city.clone(),
        weather_valid,
        pomo_running: state.widgets.ext_state.pomo_running,
        pomo_break: state.widgets.ext_state.pomo_break,
        pomo_rem_secs: state.widgets.ext_state.pomo_rem_secs,
        pomo_total_secs: state.widgets.ext_state.pomo_total_secs(&state.config),
        clip_items,
        palette: theme::resolve_palette_for(&state.config, state.config.notch_match_wallpaper),
        clean_top_bar_on: clean_top,
        clean_top_bar_floating: clean_top_floating,
        top_bar_safe_max_w,
        use_24h: state.config.w_clock.use_24h.unwrap_or(state.config.widgets_24h),
    };
    state.notch.push_snapshot(snap, &state.config);
}

fn update_notch_timer(state: &mut AppState) {
    let want_ms = if state.config.notch_enabled && !state.shutting_down {
        state.notch.desired_timer_ms(&state.config, 60)
    } else {
        0
    };
    if want_ms != state.notch_timer_ms {
        state.notch_timer_ms = want_ms;
        unsafe {
            if want_ms == 0 {
                let _ = KillTimer(Some(state.hidden_hwnd), TIMER_NOTCH_TICK);
            } else {
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_NOTCH_TICK, want_ms, None);
            }
        }
    }
    sync_hi_res_timer(state);
}

fn handle_notch_action(state: &mut AppState, act: dynamic_notch::NotchAction) {
    match act {
        dynamic_notch::NotchAction::None => {}
        dynamic_notch::NotchAction::SendCc(cc_act) => {
            state.widgets.send_media_action(cc_act);
        }
        dynamic_notch::NotchAction::PomodoroToggle => {
            state.widgets.ext_state.toggle_pomodoro();
            sync_notch_snapshot(state);
        }
        dynamic_notch::NotchAction::PomodoroReset => {
            state.widgets.ext_state.reset_pomodoro(&state.config);
            sync_notch_snapshot(state);
        }
        dynamic_notch::NotchAction::PomodoroCyclePreset => {
            state.widgets.ext_state.cycle_pomodoro_preset(&mut state.config);
            schedule_config_save(state);
            sync_notch_snapshot(state);
        }
        dynamic_notch::NotchAction::PomodoroStepMins(delta_mins) => {
            state
                .widgets
                .ext_state
                .adjust_pomodoro_minutes(&mut state.config, delta_mins);
            schedule_config_save(state);
            sync_notch_snapshot(state);
        }
        dynamic_notch::NotchAction::ToggleAgentGate => {
            state.config.notch_agent_gate_mode = (state.config.notch_agent_gate_mode + 1) % 3;
            schedule_config_save(state);
            sync_studio_live(state);
        }
        dynamic_notch::NotchAction::CopyClipboardText(_) => {}
        dynamic_notch::NotchAction::OpenStudioNotch => {
            sync_studio_live(state);
            state.settings.open_tab(
                &state.config,
                state.hider.is_hidden,
                StudioTab::DynamicNotch,
                WidgetPage::Gallery,
            );
            maybe_auto_check_updates_on_open(state, false);
            update_viz_timer(state);
        }
        dynamic_notch::NotchAction::UpdateCreatorConfig {
            edge_light_width,
            edge_light_warmth,
            teleprompter_wpm,
            teleprompter_hide_share,
            teleprompter_script,
        } => {
            if let Some(w) = edge_light_width {
                state.config.notch_edge_light_width = w.clamp(2, 14);
            }
            if let Some(t) = edge_light_warmth {
                state.config.notch_edge_light_warmth = t.clamp(-100, 100);
            }
            if let Some(wpm) = teleprompter_wpm {
                state.config.notch_teleprompter_wpm = wpm.clamp(60, 300);
            }
            if let Some(hs) = teleprompter_hide_share {
                state.config.notch_teleprompter_hide_share = hs;
            }
            if let Some(sc) = teleprompter_script {
                state.config.notch_teleprompter_script = sc;
            }
            schedule_config_save(state);
            sync_studio_live(state);
        }
    }
}

fn is_desktop_shell_class(class_name: &str) -> bool {
    let c = class_name.trim();
    [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
    ]
    .iter()
    .any(|expected| c.eq_ignore_ascii_case(expected))
}

fn is_on_battery_or_power_saver() -> bool {
    let mut pwr = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut pwr).is_ok() } {
        pwr.ACLineStatus == 0 || pwr.SystemStatusFlag != 0
    } else {
        false
    }
}

fn is_external_app_focused() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut fg_pid = 0u32;
        let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        if fg_pid == 0 || fg_pid == std::process::id() {
            return false;
        }
        let mut cls_buf = [0u16; 96];
        let n = GetClassNameW(fg, &mut cls_buf) as usize;
        let cls = String::from_utf16_lossy(&cls_buf[..n]);
        !is_desktop_shell_class(&cls)
    }
}

fn should_run_workarea_watchdog(
    reserves_changed: bool,
    last_check: Instant,
    now: Instant,
) -> bool {
    reserves_changed || now.duration_since(last_check) >= Duration::from_secs(15)
}

fn should_rehide_stray_native_taskbar(
    mac_dock_enabled: bool,
    dock_active: bool,
    peek_visible: bool,
    tray_overflow_active: bool,
    any_native_visible: bool,
) -> bool {
    mac_dock_enabled
        && dock_active
        && !peek_visible
        && !tray_overflow_active
        && any_native_visible
}

fn sync_wallpaper_interactive_yield(state: &mut AppState) {
    // Only yield `Auto` wallpaper pacing when the user explicitly selects `Eco` performance mode.
    // Never throttle playback while Studio is open, on Dock hover, or on normal battery so the
    // Live Wallpaper FPS Cap bar (60 / 30) responds immediately and video stays smooth!
    let yield_ui = state.config.performance_mode == config::PerformanceMode::Eco;
    state.wallpaper.set_interactive_yield(yield_ui);
}

fn set_dock_hi_res_timer(state: &mut AppState, enable: bool) {
    if state.dock_hi_res_timer == enable {
        return;
    }
    unsafe {
        if enable {
            if timeBeginPeriod(1) == 0 {
                state.dock_hi_res_timer = true;
            }
        } else {
            let _ = timeEndPeriod(1);
            state.dock_hi_res_timer = false;
        }
    }
}

fn sync_hi_res_timer(state: &mut AppState) {
    let need_hi_res = !state.shutting_down
        && ((state.dock_timer_ms > 0 && state.dock_timer_ms <= 20)
            || (state.notch_timer_ms > 0 && state.notch_timer_ms <= 20));
    set_dock_hi_res_timer(state, need_hi_res);
}

fn update_dock_timer(state: &mut AppState) {
    // Dock always runs at >= 60 FPS (default 60, up to 90/120 if chosen) regardless of
    // PerformanceMode, battery/power saver, or external app focus.
    let dock_fps = state.config.dock_anim_fps();
    let want_ms = if state.config.dock_active_enabled() {
        state.mac_dock.desired_timer_ms_with_fps(&state.config, dock_fps)
    } else {
        0
    };
    if want_ms != state.dock_timer_ms {
        state.dock_timer_ms = want_ms;
        unsafe {
            if want_ms == 0 {
                let _ = KillTimer(Some(state.hidden_hwnd), TIMER_DOCK_TICK);
            } else {
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_DOCK_TICK, want_ms, None);
            }
        }
    }
    sync_hi_res_timer(state);
    sync_wallpaper_interactive_yield(state);
}

#[allow(clippy::too_many_arguments)]
fn compute_viz_timer_ms(
    anim_fps: u32,
    game_mode_paused: bool,
    widgets_60fps: bool,
    tb_ambient: bool,
    tb_audio: bool,
    tb_decay: bool,
    widgets_audio: bool,
    settings_fast: bool,
    widgets_ambient_idle: bool,
    widgets_fx_30fps: bool,
    widgets_fx: bool,
    settings_anim: bool,
) -> u32 {
    if game_mode_paused {
        return 0;
    }
    let active_ms = AppConfig::anim_frame_ms_for(anim_fps);
    let widgets_active_non_idle = widgets_fx && !widgets_ambient_idle;
    if widgets_60fps
        || tb_audio
        || tb_decay
        || widgets_audio
        || widgets_fx_30fps
        || widgets_active_non_idle
        || tb_ambient
    {
        active_ms
    } else if widgets_ambient_idle {
        // Gentle idle ambient motion (snow/water/tourbillon with no cursor hover or audio):
        // throttle cleanly to ~15-30 FPS instead of burning full 60-120 FPS GPU while idle.
        (active_ms * 2).clamp(33, 66)
    } else if settings_fast {
        active_ms.max(16)
    } else if settings_anim {
        (active_ms * 2).clamp(45, 90)
    } else {
        0
    }
}

fn update_viz_timer(state: &mut AppState) {
    let settings_vis = state.settings.is_visible();
    let settings_anim = state.settings.is_taskbar_themes_visible()
        || state.settings.is_widgets_anim_visible()
        || state.settings.is_studio_preview_visible();
    let settings_fast = settings_anim && state.settings.wants_fast_30fps_anim();
    let tb_visible = state.config.native_taskbar_active_enabled()
        && (!state.hider.is_hidden || state.hider.peek_visible);
    let dock_vu_enabled = state.config.dock_active_enabled()
        && state.config.mac_dock_hide != MacDockHideMode::StealthHide
        && state.config.w_tray.audio_style == config::TrayAudioMeterStyle::LiveVuEqualizer;
    let tb_fx_on = state.config.tb_show_fx
        && state.config.tb_viz_style != config::TaskbarVizStyle::Off;
    let wp_shader_audio = state.config.wallpaper_enabled
        && state.config.wallpaper_theme.is_shader()
        && state.config.wallpaper_audio_react
        && state.wallpaper.is_active();
    let widgets_uncovered = (state.config.widgets_enabled
        || state.config.any_custom_skin_enabled()
        || state.config.any_secondary_custom_skin_enabled())
        && !state.widgets.is_covered_by_maximized();
    let game_blocks_all_viz = state.game_mode_active
        && !settings_vis
        && !widgets_uncovered
        && !wp_shader_audio;
    let notch_viz = state.config.notch_enabled
        && state.config.notch_show_visualizer
        && !state.game_mode_active;
    let viz_needed = (!state.game_mode_active && ((tb_visible && tb_fx_on) || dock_vu_enabled))
        || notch_viz
        || wp_shader_audio
        || (widgets_uncovered && state.widgets.wants_wasapi_loopback())
        || settings_vis;
    let eff_fps = state
        .config
        .effective_anim_fps(state.on_battery_or_saver, state.external_app_focused);
    state.widgets.set_viz_needed(viz_needed);
    state.widgets.set_anim_fps(eff_fps);

    let tb_ambient = tb_visible
        && tb_fx_on
        && state.config.tb_ambient_anim
        && state.config.tb_viz_style.is_ambient_live();
    let audio_on = state.widgets.is_audio_active();
    let wp_audio_on = wp_shader_audio && audio_on;
    if !wp_audio_on && state.wallpaper.is_active() {
        state.wallpaper.sync_audio_bands(&[0.0; 12]);
    }
    let tb_audio = (tb_visible && audio_on && tb_fx_on)
        || (dock_vu_enabled && audio_on)
        || wp_audio_on;
    let tb_decay = tb_visible
        && tb_fx_on
        && (state.styler.is_viz_hover_active()
            || (!tb_ambient && state.styler.has_viz_decay()));
    let widgets_audio = state.widgets.wants_audio_viz_tick();
    let widgets_60fps = state.widgets.wants_fast_60fps();
    let widgets_fx = state.widgets.has_active_interactive_fx();
    let widgets_ambient_idle = widgets_fx && state.widgets.ambient_idle_only();
    let widgets_fx_30fps = widgets_fx && state.widgets.wants_fast_30fps();

    let want_ms = compute_viz_timer_ms(
        eff_fps,
        game_blocks_all_viz,
        widgets_60fps,
        tb_ambient,
        tb_audio,
        tb_decay,
        widgets_audio,
        settings_fast,
        widgets_ambient_idle,
        widgets_fx_30fps,
        widgets_fx,
        settings_anim,
    );
    if want_ms != state.viz_timer_ms {
        let was_off = state.viz_timer_ms == 0;
        state.viz_timer_ms = want_ms;
        if want_ms > 0 && was_off {
            state.widgets.reset_fx_clock();
        }
        unsafe {
            if want_ms == 0 {
                let _ = KillTimer(Some(state.hidden_hwnd), TIMER_VIZ_TICK);
            } else {
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_VIZ_TICK, want_ms, None);
            }
        }
    }
}

/// Applies only desktop-widget-owned edits (dragged coordinates, widget interaction modes,
/// context bar toggles, inline notes/cities, and custom skin positions) so moving widgets
/// never overwrites active soundscapes, wallpapers, smart rules, taskbar, or Studio settings.
fn merge_widget_cfg_sync(dst: &mut AppConfig, w_cfg: &AppConfig) {
    dst.widgets_enabled = w_cfg.widgets_enabled;
    dst.widgets_locked = w_cfg.widgets_locked;
    dst.widgets_monitor_idx = w_cfg.widgets_monitor_idx;
    dst.widgets_24h = w_cfg.widgets_24h;
    dst.w_clock.use_24h = w_cfg.w_clock.use_24h;
    dst.dt_x = w_cfg.dt_x;
    dst.dt_y = w_cfg.dt_y;
    dst.apps = w_cfg.apps.clone();
    dst.apps_x = w_cfg.apps_x;
    dst.apps_y = w_cfg.apps_y;
    dst.apps_individual_move = w_cfg.apps_individual_move;
    dst.vitals_x = w_cfg.vitals_x;
    dst.vitals_y = w_cfg.vitals_y;
    dst.music_x = w_cfg.music_x;
    dst.music_y = w_cfg.music_y;
    dst.cc_x = w_cfg.cc_x;
    dst.cc_y = w_cfg.cc_y;
    for (d_ext, w_ext) in dst.ext_widgets.iter_mut().zip(w_cfg.ext_widgets.iter()) {
        d_ext.x = w_ext.x;
        d_ext.y = w_ext.y;
        d_ext.mode_idx = w_ext.mode_idx;
        d_ext.feats = w_ext.feats;
    }
    dst.notes_items = w_cfg.notes_items.clone();
    dst.world_clock_cities = w_cfg.world_clock_cities.clone();
    for (d_cs, w_cs) in dst.custom_skins.iter_mut().zip(w_cfg.custom_skins.iter()) {
        d_cs.pos = w_cs.pos;
        d_cs.enabled = w_cs.enabled;
    }
    for w_us in &w_cfg.user_skins {
        if let Some(d_us) = dst
            .user_skins
            .iter_mut()
            .find(|d| d.id.eq_ignore_ascii_case(&w_us.id))
        {
            d_us.pos = w_us.pos;
            d_us.enabled = w_us.enabled;
        }
    }
}

fn sync_soundscape(state: &mut AppState) {
    system_media::set_auto_mute_ignore_apps(&state.config.soundscape_ignore_apps);
    let eff_theme = if state.config.smart_rules_enabled {
        state
            .last_smart_decision
            .theme_override
            .unwrap_or(state.config.wallpaper_theme)
    } else {
        state.config.wallpaper_theme
    };
    let preview_track = if state.settings.is_visible() {
        state.settings.active_soundscape_preview().map(|(t, _)| t)
    } else {
        None
    };
    let media_playing = state.widgets.media_snapshot().is_playing;
    let suppressed = state.shutting_down
        || state.game_mode_active
        || (preview_track.is_none() && state.config.soundscape_pause_on_media && media_playing);
    #[cfg(feature = "store-plus")]
    let plus_owned = state.plus.snapshot().is_unlocked();
    #[cfg(not(feature = "store-plus"))]
    let plus_owned = false;
    let (track, volume_pct, plus_unlocked) = if let Some(pt) = preview_track {
        #[cfg(feature = "store-plus")]
        {
            (pt, state.config.soundscape_volume_pct.max(35), true)
        }
        #[cfg(not(feature = "store-plus"))]
        {
            (pt, state.config.soundscape_volume_pct.max(35), false)
        }
    } else {
        (
            state.config.soundscape_track,
            state.config.soundscape_volume_pct,
            plus_owned,
        )
    };
    state.soundscape.update_with_custom(
        track,
        eff_theme,
        &state.config.soundscape_custom_path,
        volume_pct,
        suppressed,
        plus_unlocked,
    );
}

fn sanitize_effective_wallpaper_config(state: &AppState, eff: &mut AppConfig) {
    // Multi-Monitor (Mirror, Ultrawide Span, Independent Monitor 2) & Spatial Transitions are 100% Free;
    // Plus-exclusive Living Art / 3D Worlds & Living Playlist folder auto-cycling require Store Plus.
    #[cfg(feature = "store-plus")]
    let plus_unlocked = state.plus.snapshot().is_unlocked();
    #[cfg(not(feature = "store-plus"))]
    let plus_unlocked = {
        let _ = state;
        false
    };
    if !plus_unlocked {
        if eff.wallpaper_theme.is_plus_only() {
            eff.wallpaper_theme = config::LiveWallpaperTheme::SpatialPhotoStudio;
        }
        if eff.secondary_wallpaper_theme.is_plus_only() {
            eff.secondary_wallpaper_theme = config::LiveWallpaperTheme::None;
        }
        eff.spatial_playlist_enabled = false;
    }
}

#[allow(dead_code)]
fn sanitize_effective_widgets_config(plus_unlocked: bool, eff: &mut AppConfig) {
    if !plus_unlocked {
        if eff.dt_style.is_plus_only() {
            eff.dt_style = config::ClockStyle::ExpressiveFlowerSageClay;
        }
        if eff.music_style.is_plus_only() {
            eff.music_style = config::MusicStyle::ExpressiveSageClayMusic;
        }
        if config::vitals_style_is_plus_only(eff.vitals_style) {
            eff.vitals_style = 18;
        }
        if config::cc_style_is_plus_only(eff.cc_tile_style) {
            eff.cc_tile_style = 18;
        }
        if config::apps_style_is_plus_only(eff.apps_tile_shape) {
            eff.apps_tile_shape = 17;
        }
        for ew in &mut eff.ext_widgets {
            if ew.theme.is_plus_only() {
                ew.theme = widgets_extra::ExtWidgetTheme::ExpressiveSageClay;
            }
        }
        if eff.notch_theme.is_plus_only() {
            eff.notch_theme = config::NotchTheme::ObsidianStudio;
        }
    }
}

/// Evaluates whether the wallpaper host is healthy on `TIMER_BOOT_SETTLE`.
/// Crucially never returns a false-positive `true` when wallpaper is enabled,
/// not paused by a maximized window, and still failed to render/present on desktop!
fn evaluate_boot_settle_wp_health(
    want_wallpaper: bool,
    boot_wp_pending: bool,
    paused_by_cover: bool,
    visible_on_desktop: bool,
    behind_defview: bool,
    shader_surface_healthy: bool,
) -> bool {
    if !want_wallpaper {
        return true;
    }
    if boot_wp_pending {
        return false;
    }
    if paused_by_cover {
        return true;
    }
    visible_on_desktop && behind_defview && shader_surface_healthy
}

fn apply_sanitized_boot_wallpaper(state: &mut AppState) {
    state.wallpaper.attach();
    let has_max = has_maximized_or_fullscreen_window();
    let decision = smart_rules::evaluate_smart_rules(
        smart_rules::current_local_hour(),
        smart_rules::foreground_process_exe_name().as_deref(),
        &state.config,
    );
    state.last_smart_decision = decision;
    state.settings.sync_smart_rule_decision(decision);
    let mut eff_wp_cfg = smart_rules::apply_runtime_smart_rules(&state.config, decision);
    sanitize_effective_wallpaper_config(state, &mut eff_wp_cfg);
    state.wallpaper.apply_config_for_boot(&eff_wp_cfg, has_max);
    sync_soundscape(state);
    if state.wallpaper.is_visible_on_desktop() {
        state.widgets.rebind_desktop_host();
    }
    // Keep cold-boot host settling alive until Win11 WorkerW split + shader surface are healthy!
    if !state.wallpaper.is_paused_by_cover()
        && (!state.wallpaper.is_visible_on_desktop()
            || !state.wallpaper.is_shader_surface_healthy()
            || !state.wallpaper.is_behind_defview())
    {
        state.boot_settle_ticks = state.boot_settle_ticks.max(16);
        unsafe {
            let _ = SetTimer(Some(state.hidden_hwnd), TIMER_BOOT_SETTLE, 450, None);
        }
    }
    sync_studio_live(state);
    write_status_snapshot("WALLPAPER", state);
    update_viz_timer(state);
}

fn apply_wallpaper_with_smart_rules(state: &mut AppState, force_static_refresh: bool) {
    let decision = smart_rules::evaluate_smart_rules(
        smart_rules::current_local_hour(),
        smart_rules::foreground_process_exe_name().as_deref(),
        &state.config,
    );
    state.last_smart_decision = decision;
    state.settings.sync_smart_rule_decision(decision);
    let mut eff = smart_rules::apply_runtime_smart_rules(&state.config, decision);
    sanitize_effective_wallpaper_config(state, &mut eff);
    state.wallpaper.apply_config_ex(&eff, force_static_refresh);
    if state.wallpaper.is_active() {
        state.widgets.ensure_above_desktop();
    }
    sync_soundscape(state);
}

#[cfg(feature = "store-plus")]
fn queue_and_prewarm_next_playlist_photo(state: &mut AppState, photos: &[String]) {
    if photos.len() <= 1 {
        state.playlist_queued_next = None;
        return;
    }
    state.playlist_shuffle_counter = state.playlist_shuffle_counter.wrapping_add(1);
    let tick_mix = unsafe { GetTickCount64() } ^ state.playlist_shuffle_counter.rotate_left(17);
    let upcoming = config::pick_next_playlist_photo(
        photos,
        &state.config.wallpaper_path,
        state.config.spatial_playlist_shuffle,
        tick_mix,
    );
    if let Some(ref p) = upcoming {
        let (dw, dh) = state.wallpaper.spatial_decode_dims();
        let _ = ai_depth::prewarm_cached_neural_depth_for_file(p.clone(), dw, dh);
    }
    state.playlist_queued_next = upcoming;
}

#[cfg(feature = "store-plus")]
fn advance_spatial_playlist(state: &mut AppState, reason: &str) -> bool {
    if !state.plus.snapshot().is_unlocked() {
        return false;
    }
    if !state.config.wallpaper_enabled
        || state.config.wallpaper_theme != config::LiveWallpaperTheme::SpatialPhotoStudio
    {
        return false;
    }
    let folder = state.config.spatial_playlist_folder.trim().to_string();
    if folder.is_empty() {
        return false;
    }
    let photos = config::scan_spatial_playlist_photos(&folder);
    // Prefer the pre-warmed queued photo if it is still in the folder and differs from current!
    let prewarmed_valid = state.playlist_queued_next.take().filter(|cand| {
        !cand.eq_ignore_ascii_case(state.config.wallpaper_path.trim())
            && photos.iter().any(|p| p.eq_ignore_ascii_case(cand))
    });
    let next_path = if let Some(p) = prewarmed_valid {
        p
    } else {
        state.playlist_shuffle_counter = state.playlist_shuffle_counter.wrapping_add(1);
        let tick_mix = unsafe { GetTickCount64() } ^ state.playlist_shuffle_counter.rotate_left(17);
        let Some(p) = config::pick_next_playlist_photo(
            &photos,
            &state.config.wallpaper_path,
            state.config.spatial_playlist_shuffle,
            tick_mix,
        ) else {
            return false;
        };
        p
    };
    if next_path.eq_ignore_ascii_case(state.config.wallpaper_path.trim()) && photos.len() <= 1 {
        state.playlist_last_advance = Instant::now();
        return false;
    }
    state.config.save_spatial_photo_profile();
    state.config.wallpaper_path = next_path.clone();
    state.config.load_spatial_photo_profile_for(&next_path);
    state.playlist_last_advance = Instant::now();
    schedule_config_save(state);
    state.settings.sync_from_config(&state.config);
    apply_wallpaper_with_smart_rules(state, true);
    refresh_wallpaper_cover_state(state);
    if state.config.any_match_wallpaper() && !state.wallpaper.is_static_loading() {
        if !state.wallpaper.resample_live_palette() {
            let _ = theme::ensure_wallpaper_palette_for_config(&state.config, true);
        }
        state.widgets.invalidate_fg_cache();
        state.widgets.apply_config(&state.config);
    }
    // Pre-warm the *next* upcoming photo's depth map in the background so Frame 1 of the next
    // switch (even on 5s/15s/30s intervals!) has its cutout cached on disk!
    queue_and_prewarm_next_playlist_photo(state, &photos);
    sync_studio_live(state);
    diagnostics::record_event(
        "PLAYLIST",
        &format!(
            "advance={} photos={} next={}",
            reason,
            photos.len(),
            std::path::Path::new(&next_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("photo")
        ),
    );
    true
}

#[cfg(feature = "store-plus")]
fn maybe_tick_spatial_playlist(state: &mut AppState) {
    if !state.config.spatial_playlist_enabled
        || state.config.spatial_playlist_folder.trim().is_empty()
        || !state.config.wallpaper_enabled
        || state.config.wallpaper_theme != config::LiveWallpaperTheme::SpatialPhotoStudio
        || !state.plus.snapshot().is_unlocked()
    {
        return;
    }
    if state.playlist_queued_next.is_none() {
        let photos =
            config::scan_spatial_playlist_photos(state.config.spatial_playlist_folder.trim());
        queue_and_prewarm_next_playlist_photo(state, &photos);
    }
    let interval_secs =
        config::normalize_spatial_playlist_interval_secs(state.config.spatial_playlist_interval_secs)
            as u64;
    if interval_secs == 0 {
        return;
    }
    if state.playlist_last_advance.elapsed().as_secs() >= interval_secs {
        let _ = advance_spatial_playlist(state, "timer_interval");
    }
}

fn tick_smart_rules_and_soundscape(state: &mut AppState) {
    let fg_exe = if state.config.smart_rules_enabled && state.config.smart_focus_eco_apps {
        smart_rules::foreground_process_exe_name()
    } else {
        None
    };
    let decision = smart_rules::evaluate_smart_rules(
        smart_rules::current_local_hour(),
        fg_exe.as_deref(),
        &state.config,
    );
    if decision != state.last_smart_decision {
        state.last_smart_decision = decision;
        state.settings.sync_smart_rule_decision(decision);
        if state.config.wallpaper_enabled {
            let eff = smart_rules::apply_runtime_smart_rules(&state.config, decision);
            state.wallpaper.apply_config(&eff);
        }
    }
    sync_soundscape(state);
}

fn sync_studio_live(state: &mut AppState) {
    if !state.settings.is_visible() && !state.settings.onboarding_active {
        return;
    }
    let (w_city, w_temp, w_cond) = state.widgets.local_weather_summary();
    state.settings.sync_weather_preview(w_city, w_temp, w_cond);
    if !state.settings.is_visible() {
        return;
    }
    let lively = if state.settings.is_wallpaper_tab_visible() {
        video_wallpaper::is_lively_running()
    } else {
        false
    };
    state.settings.sync_tap_fallback_status(state.styler.is_tap_fallback_active(&state.config));
    state.settings.sync_notch_creator_live(
        state.notch.is_edge_light_active(),
        state.notch.is_recording(),
        state.notch.is_agent_server_listening(),
    );
    state
        .settings
        .sync_wallpaper_decode_mode(state.wallpaper.decode_mode());
    let wp_status_str = state.wallpaper.status_text_display();
    state.settings.sync_live_state(
        state.widgets.media_snapshot(),
        state.widgets.cc_snapshot(),
        state.widgets.bands(),
        &wp_status_str,
        lively,
    );
}

fn refresh_widget_cover_state(state: &mut AppState) {
    let (pri_rc, sec_rects) = state.widgets.active_monitor_rects();
    let pri_max = state.config.widgets_pause_covered && is_monitor_covered_for_desktop(pri_rc);
    let pri_fs =
        state.config.game_mode_pause && taskbar_hide::is_fullscreen_game_on_monitor(pri_rc);
    let pri_cov = pri_max || pri_fs;
    let sec_cov: Vec<(RECT, bool)> = sec_rects
        .into_iter()
        .map(|rc| {
            let smax =
                state.config.secondary_pause_covered && is_monitor_covered_for_desktop(rc);
            let sfs =
                state.config.game_mode_pause && taskbar_hide::is_fullscreen_game_on_monitor(rc);
            (rc, smax || sfs)
        })
        .collect();
    state.widgets.set_covered_per_monitor(pri_cov, &sec_cov);
}

fn refresh_wallpaper_cover_state(state: &mut AppState) {
    if !state.config.wallpaper_enabled {
        return;
    }
    let pri_rc = state.wallpaper.primary_mon_rect();
    let pri_max = is_monitor_covered_for_desktop(pri_rc);
    let pri_fs =
        state.config.game_mode_pause && taskbar_hide::is_fullscreen_game_on_monitor(pri_rc);
    let pause_pri = (pri_max && state.config.wallpaper_pause_maximized) || pri_fs;
    let sec_rects = state.wallpaper.secondary_mon_rects();
    let pause_sec: Vec<bool> = sec_rects
        .iter()
        .map(|&rc| {
            let smax = is_monitor_covered_for_desktop(rc);
            let sfs =
                state.config.game_mode_pause && taskbar_hide::is_fullscreen_game_on_monitor(rc);
            (smax && state.config.wallpaper_pause_maximized && state.config.secondary_pause_covered)
                || sfs
        })
        .collect();
    let prev_act = state.wallpaper.is_active();
    state
        .wallpaper
        .update_pause_for_monitors(pause_pri, &pause_sec);
    if prev_act != state.wallpaper.is_active() {
        if state.wallpaper.is_active() {
            state.widgets.rebind_desktop_host();
        }
        sync_studio_live(state);
        write_status_snapshot("WALLPAPER", state);
        update_viz_timer(state);
    }
}

fn evaluate_mode_and_apply(state: &mut AppState, force_style: bool) {
    let _ = state
        .hider
        .set_include_secondary(state.config.secondary_display_enabled);
    let has_max = has_maximized_or_fullscreen_window();
    state.game_mode_active = state.config.game_mode_pause && is_fullscreen_game_or_app_active();
    refresh_widget_cover_state(state);
    refresh_wallpaper_cover_state(state);

    if !state.config.taskbar_enabled {
        unsafe {
            let _ = KillTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE);
        }
        kill_pill_rechecks(state.hidden_hwnd);
        mac_dock::restore_tray_cloak_and_alpha();
        let was_dock = state.mac_dock.is_active();
        if was_dock {
            state.mac_dock.disable();
            state.last_dock_reserves.clear();
            state.last_workarea_watchdog = Instant::now() - Duration::from_secs(60);
        }
        TaskbarHider::uncloak_taskbar_windows();
        let restore_wa = !get_native_autohide();
        if was_dock
            || state.hider.is_hidden
            || (state.hider.main_taskbar_exists()
                && (!TaskbarHider::is_main_taskbar_visible()
                    || TaskbarHider::is_main_taskbar_cloaked()))
        {
            state.self_workarea_broadcast_until =
                Some(Instant::now() + Duration::from_millis(1200));
            state.mode_switch_settle_until =
                Some(Instant::now() + Duration::from_millis(550));
            let _ = state.hider.show(restore_wa);
        }
        state.styler.restore_default();
        write_status_snapshot("TASKBAR_OFF", state);
        state
            .settings
            .sync_status_only(&state.config, state.hider.is_hidden);
        update_viz_timer(state);
        update_dock_timer(state);
        update_tray_tooltip(state.hidden_hwnd, state.hider.is_hidden, &state.config);
        return;
    }

    if state.config.dock_active_enabled() {
        unsafe {
            let _ = KillTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE);
        }
        kill_pill_rechecks(state.hidden_hwnd);
        let dock_reserves = state.mac_dock.desired_work_area_reserves(&state.config);
        let expand_wa = dock_reserves.is_empty();
        let was_visible_tb = !state.hider.is_hidden;
        let mut wa_mutated = false;
        state.styler.hide_overlays();
        state.styler.deactivate_tap_for_dock();
        if was_visible_tb {
            state.self_workarea_broadcast_until =
                Some(Instant::now() + Duration::from_millis(1200));
            state.mode_switch_settle_until =
                Some(Instant::now() + Duration::from_millis(550));
            wa_mutated |= state.hider.hide(expand_wa);
            state.settle_hide_retries = state.settle_hide_retries.max(2);
            unsafe {
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 140, None);
            }
        } else if state.hider.peek_visible {
            state.hider.peek_hide(false);
        } else if (force_style || state.hider.any_target_taskbar_visible())
            && !mac_dock::is_tray_overflow_active()
        {
            wa_mutated |= state.hider.settle_hidden(expand_wa);
        }
        sync_dock_snapshots(state);
        state.mac_dock.sync(&state.config);
        if !state.game_mode_active {
            state.mac_dock.ensure_panes_topmost();
            if state.config.notch_enabled {
                state.notch.ensure_topmost();
            }
        }
        // Avoid duplicate SPI_SETWORKAREA pass when hide(true) already expanded full work area.
        if !expand_wa || !was_visible_tb {
            wa_mutated |= TaskbarHider::apply_dock_work_area(&dock_reserves);
        }
        state.last_dock_reserves = dock_reserves;
        state.last_workarea_watchdog = Instant::now();
        if wa_mutated {
            state.self_workarea_broadcast_until =
                Some(Instant::now() + Duration::from_millis(1200));
        }
        if state.settings.is_visible() && !state.settings.hwnd().0.is_null() {
            unsafe {
                let _ = SetWindowPos(
                    state.settings.hwnd(),
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        write_status_snapshot("MAC_DOCK", state);
        state
            .settings
            .sync_status_only(&state.config, state.hider.is_hidden);
        update_viz_timer(state);
        update_dock_timer(state);
        update_tray_tooltip(state.hidden_hwnd, state.hider.is_hidden, &state.config);
        return;
    }

    let should_hide = match state.config.mode {
        TaskbarMode::StealthHide | TaskbarMode::HoverReveal => true,
        TaskbarMode::AlwaysVisible => false,
        TaskbarMode::SmartMaximize => has_max,
    };

    let restore_wa_on_show = !get_native_autohide();
    let switched_from_dock = state.mac_dock.is_active();
    if switched_from_dock {
        state.self_workarea_broadcast_until =
            Some(Instant::now() + Duration::from_millis(1200));
        state.mode_switch_settle_until =
            Some(Instant::now() + Duration::from_millis(550));
        state.mac_dock.disable();
        state.last_dock_reserves.clear();
        state.last_workarea_watchdog = Instant::now() - Duration::from_secs(60);
        // Avoid double WorkArea bounce + double refit_maximized_windows() when hider.show()
        // is immediately going to restore native taskbar WorkArea below.
        if should_hide || !restore_wa_on_show {
            let _ = TaskbarHider::apply_dock_work_area(&[]);
        }
    }

    if should_hide {
        if !state.hider.is_hidden {
            unsafe {
                let _ = KillTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE);
            }
            state.styler.hide_overlays();
            if state.hider.hide(true) {
                state.self_workarea_broadcast_until =
                    Some(Instant::now() + Duration::from_millis(1200));
            }
            unsafe {
                let _ = SetTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE, 140, None);
            }
            write_status_snapshot("HIDE", state);
        } else if state.config.mode == TaskbarMode::StealthHide && state.hider.peek_visible {
            state.hider.peek_hide(false);
            state.styler.hide_overlays();
            write_status_snapshot("STEALTH", state);
        } else if state.hider.peek_visible {
            state.styler.sync_taskbar(&state.config, force_style);
        } else {
            state.styler.hide_overlays();
            if force_style && state.hider.settle_hidden(true) {
                state.self_workarea_broadcast_until =
                    Some(Instant::now() + Duration::from_millis(1200));
            }
        }
    } else {
        let was_hidden = state.hider.is_hidden || !TaskbarHider::is_main_taskbar_visible();
        if was_hidden {
            unsafe {
                let _ = KillTimer(Some(state.hidden_hwnd), TIMER_SETTLE_HIDE);
            }
            state.mode_switch_settle_until =
                Some(Instant::now() + Duration::from_millis(550));
            if restore_wa_on_show {
                state.self_workarea_broadcast_until =
                    Some(Instant::now() + Duration::from_millis(1200));
            }
            let _ = state.hider.show(restore_wa_on_show);
            state.styler.invalidate_for_layout_change();
        }
        state.styler.sync_taskbar(&state.config, force_style);
        if was_hidden {
            schedule_pill_rechecks(state.hidden_hwnd);
        }
        write_status_snapshot("SHOW", state);
    }

    state
        .settings
        .sync_status_only(&state.config, state.hider.is_hidden);
    update_viz_timer(state);
    update_dock_timer(state);
    update_tray_tooltip(state.hidden_hwnd, state.hider.is_hidden, &state.config);
}

fn show_tray_menu(state: &mut AppState) {
    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };
        add_check_item(
            hmenu,
            IDM_TRAY_TASKBAR_ENABLED,
            if state.config.mac_dock_enabled {
                "AutumnDeck Dock Enabled"
            } else {
                "AutumnDeck Taskbar Enabled"
            },
            state.config.taskbar_enabled,
        );
        let toggle_lbl = if state.hider.is_hidden {
            "Show Windows Taskbar Now (Ctrl+Alt+T)"
        } else {
            "Hide Windows Taskbar Now (Ctrl+Alt+T)"
        };
        add_str_item(hmenu, IDM_TRAY_TOGGLE_NOW, toggle_lbl);
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());

        for (id, mode) in [
            (IDM_TRAY_MODE_SMART, TaskbarMode::SmartMaximize),
            (IDM_TRAY_MODE_HOVER, TaskbarMode::HoverReveal),
            (IDM_TRAY_MODE_STEALTH, TaskbarMode::StealthHide),
            (IDM_TRAY_MODE_ALWAYS, TaskbarMode::AlwaysVisible),
        ] {
            add_check_item(hmenu, id, mode.label(), state.config.mode == mode);
        }

        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        add_check_item(
            hmenu,
            IDM_TRAY_PILL_SPLIT,
            "Shape: Crystal Split Pills",
            state.config.pill_mode == PillMode::SplitPills,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_PILL_UNIFIED,
            "Shape: Crystal Unified Capsule",
            state.config.pill_mode == PillMode::UnifiedPill,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_PILL_FULL,
            "Shape: Full Crystal Bar",
            state.config.pill_mode == PillMode::FullBar,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_PILL_NATIVE,
            "Shape: Windows Default",
            state.config.pill_mode == PillMode::NativeDefault,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_AMBER_RIM,
            "Amber Crystal Glow Rim (#F5A642)",
            state.config.amber_border,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_DESKTOP_WIDGETS,
            "Desktop Widgets Engine",
            state.widgets.is_visible(),
        );
        add_check_item(
            hmenu,
            IDM_TRAY_SHOW_MUSIC,
            "  NowPlaying Music Bar",
            state.config.show_music,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_SHOW_CC,
            "  Quick Control Center",
            state.config.show_cc,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_WIDGETS_LOCK,
            "Lock Desktop Widget Positions",
            state.config.widgets_locked,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_WIDGETS_MON_BASE,
            "Extend to Secondary Display",
            state.config.secondary_display_enabled,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_VIDEO_WALLPAPER,
            "Video Wallpaper Engine",
            state.config.wallpaper_enabled,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_NOTCH,
            "Dynamic Notch (Top Island)",
            state.config.notch_enabled,
        );
        add_check_item(
            hmenu,
            IDM_TRAY_GAME_MODE,
            "Fullscreen Game Safe Mode (Auto-Pause)",
            state.config.game_mode_pause,
        );

        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        add_str_item(hmenu, IDM_TRAY_SETTINGS, "Open AutumnDeck Studio...");
        add_str_item(hmenu, IDM_TRAY_APP_SETTINGS, "App Settings (Startup && Backup)...");
        add_str_item(hmenu, IDM_TRAY_ONBOARDING, "Run Welcome Setup Wizard...");
        add_str_item(hmenu, IDM_TRAY_EXPORT_LOGS, "Export Support Bundle (Diagnostics)...");
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        add_str_item(hmenu, IDM_TRAY_QUIT, "Restore Default Taskbar && Exit");

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(state.hidden_hwnd);
        let picked = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
            pt.x,
            pt.y,
            Some(0),
            state.hidden_hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);

        let prev_pill = state.config.pill_mode;
        match picked.0 as usize {
            IDM_TRAY_TASKBAR_ENABLED => {
                state.config.taskbar_enabled = !state.config.taskbar_enabled;
                handle_settings_command(state, SettingsCommand::StyleUpdated, prev_pill);
                state.settings.sync_from_config(&state.config);
            }
            IDM_TRAY_TOGGLE_NOW => toggle_taskbar_manual(state),
            IDM_TRAY_MODE_SMART => handle_settings_command(
                state,
                SettingsCommand::ModeChanged(TaskbarMode::SmartMaximize),
                prev_pill,
            ),
            IDM_TRAY_MODE_HOVER => handle_settings_command(
                state,
                SettingsCommand::ModeChanged(TaskbarMode::HoverReveal),
                prev_pill,
            ),
            IDM_TRAY_MODE_STEALTH => handle_settings_command(
                state,
                SettingsCommand::ModeChanged(TaskbarMode::StealthHide),
                prev_pill,
            ),
            IDM_TRAY_MODE_ALWAYS => handle_settings_command(
                state,
                SettingsCommand::ModeChanged(TaskbarMode::AlwaysVisible),
                prev_pill,
            ),
            IDM_TRAY_PILL_SPLIT => {
                state.config.pill_mode = PillMode::SplitPills;
                handle_settings_command(state, SettingsCommand::StyleUpdated, prev_pill);
            }
            IDM_TRAY_PILL_UNIFIED => {
                state.config.pill_mode = PillMode::UnifiedPill;
                handle_settings_command(state, SettingsCommand::StyleUpdated, prev_pill);
            }
            IDM_TRAY_PILL_FULL => {
                state.config.pill_mode = PillMode::FullBar;
                handle_settings_command(state, SettingsCommand::StyleUpdated, prev_pill);
            }
            IDM_TRAY_PILL_NATIVE => {
                state.config.pill_mode = PillMode::NativeDefault;
                handle_settings_command(state, SettingsCommand::StyleUpdated, prev_pill);
            }
            IDM_TRAY_AMBER_RIM => {
                state.config.amber_border = !state.config.amber_border;
                handle_settings_command(state, SettingsCommand::StyleUpdated, prev_pill);
            }
            IDM_TRAY_DESKTOP_WIDGETS => {
                let vis = !state.widgets.is_visible();
                state.config.widgets_enabled = vis;
                schedule_config_save(state);
                state.widgets.apply_config(&state.config);
                state.settings.sync_from_config(&state.config);
            }
            IDM_TRAY_SHOW_MUSIC => {
                state.config.show_music = !state.config.show_music;
                schedule_config_save(state);
                state.widgets.apply_config(&state.config);
                state.settings.sync_from_config(&state.config);
            }
            IDM_TRAY_SHOW_CC => {
                state.config.show_cc = !state.config.show_cc;
                schedule_config_save(state);
                state.widgets.apply_config(&state.config);
                state.settings.sync_from_config(&state.config);
            }
            IDM_TRAY_WIDGETS_LOCK => {
                state.config.widgets_locked = !state.config.widgets_locked;
                schedule_config_save(state);
                state.widgets.apply_config(&state.config);
                state.settings.sync_from_config(&state.config);
            }
            IDM_TRAY_WIDGETS_MON_BASE => {
                state.config.secondary_display_enabled = !state.config.secondary_display_enabled;
                schedule_config_save(state);
                let _ = state
                    .hider
                    .set_include_secondary(state.config.secondary_display_enabled);
                state.styler.invalidate_cache();
                evaluate_mode_and_apply(state, true);
                state.wallpaper.apply_config(&state.config);
                state.widgets.apply_config(&state.config);
                refresh_widget_cover_state(state);
                state.settings.sync_from_config(&state.config);
            }
            IDM_TRAY_VIDEO_WALLPAPER => {
                state.config.wallpaper_enabled = !state.config.wallpaper_enabled;
                if state.config.wallpaper_enabled
                    && state.config.wallpaper_theme == config::LiveWallpaperTheme::None
                    && state.config.wallpaper_path.is_empty()
                {
                    state.config.wallpaper_theme = config::LiveWallpaperTheme::AutumnShrinePond;
                }
                handle_settings_command(state, SettingsCommand::WallpaperConfigUpdated, prev_pill);
                state.settings.sync_from_config(&state.config);
            }
            IDM_TRAY_NOTCH => {
                state.config.notch_enabled = !state.config.notch_enabled;
                handle_settings_command(state, SettingsCommand::NotchUpdated, prev_pill);
                state.settings.sync_from_config(&state.config);
            }
            IDM_TRAY_GAME_MODE => {
                state.config.game_mode_pause = !state.config.game_mode_pause;
                handle_settings_command(state, SettingsCommand::GameModeUpdated, prev_pill);
                state.settings.sync_from_config(&state.config);
            }
            IDM_TRAY_SETTINGS => {
                #[cfg(feature = "store-plus")]
                notch_gpu_engine::spawn_background_prewarm();
                sync_studio_live(state);
                state.settings.open(&state.config, state.hider.is_hidden);
                maybe_auto_check_updates_on_open(state, false);
            }
            IDM_TRAY_APP_SETTINGS => {
                sync_studio_live(state);
                state.settings.open_tab(
                    &state.config,
                    state.hider.is_hidden,
                    StudioTab::Settings,
                    WidgetPage::Gallery,
                );
                maybe_auto_check_updates_on_open(state, false);
            }
            IDM_TRAY_ONBOARDING => {
                sync_studio_live(state);
                state
                    .settings
                    .open_onboarding(&state.config, state.hider.is_hidden);
            }
            IDM_TRAY_EXPORT_LOGS => {
                handle_settings_command(state, SettingsCommand::ExportDiagnostics, prev_pill);
            }
            IDM_TRAY_QUIT => shutdown_app(state),
            _ => {}
        }
    }
}

unsafe fn add_str_item(hmenu: HMENU, id: usize, label: &str) {
    let translated = i18n::tr(label);
    let w = to_wide(&translated);
    let _ = AppendMenuW(hmenu, MF_STRING, id, PCWSTR(w.as_ptr()));
}

unsafe fn add_check_item(hmenu: HMENU, id: usize, label: &str, checked: bool) {
    let translated = i18n::tr(label);
    let w = to_wide(&translated);
    let fl = if checked {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING | MF_UNCHECKED
    };
    let _ = AppendMenuW(hmenu, fl, id, PCWSTR(w.as_ptr()));
}

fn maybe_auto_check_updates_on_open(state: &mut AppState, force_now: bool) {
    if state.shutting_down || !state.config.auto_check_updates {
        return;
    }
    let snap = state.updater.snapshot();
    if snap.is_busy() || snap.stage == updater::UpdateStage::Available {
        return;
    }
    let now = config::unix_epoch_secs();
    if !force_now
        && !updater::should_run_open_update_check(
            state.config.auto_check_updates,
            state.last_open_update_check_epoch,
            now,
        )
    {
        return;
    }
    state.last_open_update_check_epoch = now;
    state.updater.start_check(state.settings.hwnd(), true);
}

/// Signals `AutumnWatchdog.exe` to exit cleanly right before Microsoft Store begins MSIX
/// package deployment so no helper process inside `WindowsApps` holds locks or triggers a
/// Store "Paused" state.
fn release_watchdog_for_store_update(state: &mut AppState) {
    if !state.clean_exit_event.0.is_null() {
        unsafe {
            let _ = SetEvent(state.clean_exit_event);
            let _ = CloseHandle(state.clean_exit_event);
        }
        state.clean_exit_event = HANDLE::default();
        std::thread::sleep(Duration::from_millis(60));
    }
}

fn rearm_watchdog_after_store_cancel(state: &mut AppState) {
    if !state.shutting_down && state.clean_exit_event.0.is_null() {
        state.clean_exit_event = spawn_watchdog();
    }
}

fn is_os_session_ending_lparam(lparam: isize) -> bool {
    const ENDSESSION_CLOSEAPP_FLAG: u32 = 0x0000_0001;
    const ENDSESSION_LOGOFF_FLAG: u32 = 0x8000_0000;
    let flags = lparam as u32;
    (flags & ENDSESSION_CLOSEAPP_FLAG) == 0 || (flags & ENDSESSION_LOGOFF_FLAG) != 0
}

fn fast_os_session_shutdown(state: &mut AppState) {
    if state.shutting_down {
        return;
    }
    state.shutting_down = true;
    state.os_session_ending = true;
    state.soundscape.signal_stop();
    set_dock_hi_res_timer(state, false);
    if state.config_dirty {
        state.config_dirty = false;
        flush_pending_config_save(&state.config);
    }
    state.unhook_all();
    if !state.clean_exit_event.0.is_null() {
        unsafe {
            let _ = SetEvent(state.clean_exit_event);
        }
    }
    taskbar_hide::mark_os_session_ending();
    state.styler.clear_shared_tap_only();
    state.widgets.prepare_os_shutdown();
    state.wallpaper.stop_for_os_exit();
    state.notch.disable();
    state.mac_dock.disable();
    state.styler.hide_overlays();
    state.settings.cleanup();
    state.notch.cleanup();
    state.mac_dock.cleanup();
    state.widgets.cleanup();
    crate::taskbar_styler::evict_all();
    crate::dock_themes::clear_luxury_hud_caches();
    crate::desktop_widgets::evict_tf_cache();
    crate::realistic_pbr::evict_all();
    crate::horology_pbr::evict_all();
}

fn restore_on_exit(state: &mut AppState) {
    if state.os_session_ending {
        fast_os_session_shutdown(state);
        return;
    }
    if state.shutting_down {
        return;
    }
    state.shutting_down = true;
    state.soundscape.signal_stop();
    set_dock_hi_res_timer(state, false);
    if state.config_dirty {
        state.config_dirty = false;
        flush_pending_config_save(&state.config);
    }
    state.unhook_all();
    // Restore Windows taskbar, workarea, and native surface IMMEDIATELY before slow COM/thread teardown
    state.notch.disable();
    mac_dock::restore_tray_cloak_and_alpha();
    state.mac_dock.disable();
    state.styler.hide_overlays();
    TaskbarHider::uncloak_taskbar_windows();
    if state.config.mac_dock_enabled
        || state.hider.is_hidden
        || (state.hider.main_taskbar_exists()
            && (!TaskbarHider::is_main_taskbar_visible() || TaskbarHider::is_main_taskbar_cloaked()))
    {
        state.hider.show(!get_native_autohide());
    }
    state.styler.cleanup();
    if state.styler.needs_explorer_restart()
        || (state.hider.main_taskbar_exists()
            && (!TaskbarHider::is_main_taskbar_visible() || TaskbarHider::is_main_taskbar_cloaked()))
    {
        TaskbarStyler::spawn_background_restore_explorer();
    }
    remove_tray_icon(state.hidden_hwnd);
    write_status_snapshot("EXIT", state);
    // Taskbar, work area, config, and tray icon are now 100% restored: signal the clean-exit
    // event BEFORE arming the 4s GPU/MediaFoundation teardown fail-safe so `AutumnWatchdog`
    // never misclassifies a slow driver teardown as a crash and restarts `explorer.exe`.
    if !state.clean_exit_event.0.is_null() {
        unsafe {
            let _ = SetEvent(state.clean_exit_event);
        }
    }
    // Arm a 4-second fail-safe watchdog before COM/MediaFoundation/D3D11 teardown so a wedged
    // GPU driver (e.g. stuck MFShutdown / DXVA IRP) can never leave a headless zombie process.
    // Uses TerminateProcess only if main-thread cleanup did NOT finish, avoiding concurrent
    // CRT/LdrShutdownProcess races against D2D/D3D10Warp ThreadPool destruction (0xc000000d).
    EXIT_CLEANUP_FINISHED.store(false, Ordering::SeqCst);
    let _ = std::thread::Builder::new()
        .name("autumn-exit-watchdog".to_string())
        .spawn(|| {
            std::thread::sleep(Duration::from_secs(4));
            if !EXIT_CLEANUP_FINISHED.load(Ordering::SeqCst) {
                unsafe {
                    let _ = TerminateProcess(GetCurrentProcess(), 0);
                }
            }
        });
    state.settings.cleanup();
    state.notch.cleanup();
    state.mac_dock.cleanup();
    state.widgets.cleanup();
    state.wallpaper.cleanup();
    state.soundscape.stop();
    crate::taskbar_styler::evict_all();
    crate::dock_themes::clear_luxury_hud_caches();
    crate::desktop_widgets::evict_tf_cache();
    crate::realistic_pbr::evict_all();
    crate::horology_pbr::evict_all();
}

fn shutdown_app(state: &mut AppState) {
    let reentrant_mf = state.wallpaper.is_in_mf_call();
    restore_on_exit(state);
    if !state.hidden_hwnd.0.is_null() {
        unsafe {
            let _ = DestroyWindow(state.hidden_hwnd);
        }
    }
    if reentrant_mf {
        // Invoked re-entrantly inside combase's STA modal PeekMessage loop under an active
        // IMFMediaEngine call; returning up into torn-down MF/COM frames would deadlock or UAF.
        // Terminate cleanly after full cleanup rather than running CRT LdrShutdownProcess destructors.
        EXIT_CLEANUP_FINISHED.store(true, Ordering::SeqCst);
        unsafe {
            let _ = TerminateProcess(GetCurrentProcess(), 0);
        }
    }
}

fn add_tray_icon(hwnd: HWND, icon: HICON, hidden: bool, cfg: &AppConfig) {
    let mut nid = build_nid(hwnd, icon, hidden, cfg);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &mut nid);
    }
}

fn update_tray_tooltip(hwnd: HWND, hidden: bool, cfg: &AppConfig) {
    let mut nid = build_nid(hwnd, HICON::default(), hidden, cfg);
    nid.uFlags = NIF_TIP;
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &mut nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &mut nid);
    }
}

fn build_nid(hwnd: HWND, icon: HICON, hidden: bool, cfg: &AppConfig) -> NOTIFYICONDATAW {
    let tip = format!(
        "AutumnDeck Studio • {} • {}",
        cfg.pill_mode.label(),
        if hidden { "Hidden" } else { "Visible" }
    );
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: icon,
        ..Default::default()
    };
    let wtip = to_wide(&tip);
    let copy_len = wtip.len().min(nid.szTip.len() - 1);
    nid.szTip[..copy_len].copy_from_slice(&wtip[..copy_len]);
    nid
}

fn create_amber_pill_icon() -> HICON {
    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 16,
                biHeight: -16,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits_ptr: *mut std::ffi::c_void = null_mut();
        let Ok(hbm_color) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
        else {
            return HICON::default();
        };
        if !bits_ptr.is_null() {
            let px = std::slice::from_raw_parts_mut(bits_ptr as *mut u32, 256);
            for y in 0..16i32 {
                for x in 0..16i32 {
                    let inside = x >= 4 && x <= 11 && y >= 1 && y <= 14;
                    let border = inside && (x == 4 || x == 11 || y == 1 || y == 14);
                    let pip = x >= 6 && x <= 9 && (y == 4 || y == 8 || y == 11);
                    let argb = if border {
                        0xFFF5AC48u32
                    } else if pip {
                        0xFFFFF3DCu32
                    } else if inside {
                        0xEE181310u32
                    } else {
                        0x00000000u32
                    };
                    px[(y * 16 + x) as usize] = argb;
                }
            }
        }
        let mask_words = [0u16; 16];
        let hbm_mask: HBITMAP = CreateBitmap(16, 16, 1, 1, Some(mask_words.as_ptr() as *const _));
        let ii = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&ii).unwrap_or_default();
        let _ = DeleteObject(HGDIOBJ(hbm_color.0));
        let _ = DeleteObject(HGDIOBJ(hbm_mask.0));
        icon
    }
}

fn write_status_snapshot(tag: &str, state: &AppState) {
    static LAST_STATUS_WRITE: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let force_tag = matches!(tag, "INIT" | "EXIT" | "BOOT" | "BOOT_SETTLED")
        || (tag == "WALLPAPER" && !state.wallpaper.is_static_loading());
    if !force_tag {
        if let Ok(mut guard) = LAST_STATUS_WRITE.lock() {
            let now = Instant::now();
            if let Some(prev) = *guard {
                if now.duration_since(prev) < Duration::from_millis(350) {
                    return;
                }
            }
            *guard = Some(now);
        }
    }
    let path: PathBuf = config::status_snapshot_path();
    let monitors = TaskbarHider::query_all_monitors();
    let tray_vis = unsafe {
        FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
            .map(|h| {
                if !h.0.is_null() && IsWindowVisible(h).as_bool() {
                    1
                } else {
                    0
                }
            })
            .unwrap_or(0)
    };
    let work_str = monitors
        .first()
        .map(|m| {
            format!(
                "({},{},{},{})",
                m.rcWork.left, m.rcWork.top, m.rcWork.right, m.rcWork.bottom
            )
        })
        .unwrap_or_else(|| "(0,0,0,0)".to_string());

    let (wp_bd, wp_bvalid, wp_bvis, wp_blay, wp_vvis, wp_lwa, wp_paint) = state.wallpaper.diagnostic_flags();
    let tap_diag = state.styler.tap_diag_snapshot();
    let tap_hr_str = tap_diag
        .last_hr
        .map(|h| format!("0x{:08X}", h as u32))
        .unwrap_or_else(|| "none".to_string());
    let tap_mode_str = if tap_diag.last_stage_mode.is_empty() {
        "none"
    } else {
        tap_diag.last_stage_mode.as_str()
    };
    let wp_gpu_str = if state.wallpaper.adapter_name().is_empty() {
        "none"
    } else {
        state.wallpaper.adapter_name()
    };
    let content = format!(
        "tag={} hidden={} peek={} mode={} pill={} surface={} alpha={} amber={} tap={} tap_tried={} tap_hr={} tap_mode={} tap_wnds={} tap_hidden={} pills={} bar={} work={} tray_vis={} widgets={} widgets_gpu={} wp={} wp_active={} wp_decode={:?} wp_gpu={} wp_fps={} wp_bd={} wp_hw={} wp_bvis={} wp_lay={} wp_lwa={} wp_paint={} wp_vvis={} pid={}\r\n",
        tag,
        state.hider.is_hidden,
        state.hider.peek_visible,
        state.config.mode.as_str(),
        state.config.pill_mode.as_str(),
        state.config.surface_mode.as_str(),
        state.config.tint_alpha,
        state.config.amber_border,
        state.styler.tap_connected,
        tap_diag.attempted,
        tap_hr_str,
        tap_mode_str,
        tap_diag.last_wnd_count,
        tap_diag.last_hidden_count,
        state.styler.last_pill_count,
        state.styler.last_bar_rect_str,
        work_str,
        tray_vis,
        state.widgets.is_visible(),
        state.widgets.gpu_backend_label(),
        state.config.wallpaper_enabled,
        state.wallpaper.is_active(),
        state.wallpaper.decode_mode(),
        wp_gpu_str,
        state.config.wallpaper_fps_cap.as_str(),
        wp_bd,
        wp_bvalid,
        wp_bvis,
        wp_blay,
        wp_lwa,
        wp_paint,
        wp_vvis,
        std::process::id(),
    );
    let _ = fs::write(path, content);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endsession_lparam_distinguishes_os_shutdown_from_single_app_restart() {
        assert!(is_os_session_ending_lparam(0));
        assert!(is_os_session_ending_lparam(0x4000_0000)); // ENDSESSION_CRITICAL
        assert!(is_os_session_ending_lparam(0x8000_0000u32 as isize)); // ENDSESSION_LOGOFF
        assert!(is_os_session_ending_lparam(0x8000_0001u32 as isize)); // CLOSEAPP + LOGOFF
        assert!(!is_os_session_ending_lparam(0x0000_0001)); // pure ENDSESSION_CLOSEAPP
    }

    #[test]
    fn boot_settle_short_circuits_immediately_when_ready() {
        assert!(should_short_circuit_boot_settle(true, true, true, true));
        assert!(!should_short_circuit_boot_settle(false, true, true, true));
        assert!(!should_short_circuit_boot_settle(true, false, true, true));
        assert!(!should_short_circuit_boot_settle(true, true, false, true));
        assert!(!should_short_circuit_boot_settle(true, true, true, false));
    }

    #[test]
    fn viz_timer_cadence_scales_dynamically_with_anim_fps() {
        // Default 45 FPS -> 22ms; 24 Eco -> 41ms; 30 Standard -> 33ms; 60 -> 16ms; 90 -> 11ms; 120 -> 8ms
        assert_eq!(
            compute_viz_timer_ms(45, false, false, false, false, false, true, false, false, true, true, false),
            22
        );
        assert_eq!(
            compute_viz_timer_ms(24, false, false, false, false, false, true, false, false, true, true, false),
            41
        );
        assert_eq!(
            compute_viz_timer_ms(30, false, false, false, true, false, false, false, false, false, false, false),
            33
        );
        assert_eq!(
            compute_viz_timer_ms(60, false, true, false, false, false, true, false, false, true, true, false),
            16
        );
        assert_eq!(
            compute_viz_timer_ms(90, false, false, true, false, false, false, false, false, false, false, false),
            11
        );
        // Ambient-only idle motion (no hover/drag/audio) throttles cleanly to 33..=66ms (~15-30 FPS)
        assert_eq!(
            compute_viz_timer_ms(120, false, false, false, false, false, false, false, true, false, true, false),
            33
        );
        assert_eq!(
            compute_viz_timer_ms(30, false, false, false, false, false, false, false, true, false, true, false),
            66
        );
        // Fullscreen game mode silences visualizer timer completely (0ms)
        assert_eq!(
            compute_viz_timer_ms(45, true, false, true, true, true, true, false, false, true, true, false),
            0
        );
        // Idle desktop with no active animations stops timer completely (0ms)
        assert_eq!(
            compute_viz_timer_ms(45, false, false, false, false, false, false, false, false, false, false, false),
            0
        );
        // Unhovered Studio preview runs calmly at 2x frame interval (clamped 45..=90ms)
        assert_eq!(
            compute_viz_timer_ms(45, false, false, false, false, false, false, false, false, false, false, true),
            45
        );
        assert_eq!(
            compute_viz_timer_ms(24, false, false, false, false, false, false, false, false, false, false, true),
            82
        );
        // Hovered Studio preview wakes to max(16, active_ms)
        assert_eq!(
            compute_viz_timer_ms(45, false, false, false, false, false, false, true, false, false, false, true),
            22
        );
        assert_eq!(
            compute_viz_timer_ms(120, false, false, false, false, false, false, true, false, false, false, true),
            16
        );
        // Live Wallpaper Audio React alone (with taskbar & dock VU both off) drives active_ms (60/45 FPS)
        assert_eq!(
            compute_viz_timer_ms(45, false, false, true, false, false, false, false, false, false, false, false),
            22
        );
    }

    #[test]
    fn performance_mode_auto_throttles_and_workarea_watchdog_skips_redundant_calls() {
        use crate::config::{parse_config_ini, serialize_config_ini, PerformanceMode};

        // 1. PerformanceMode defaults to Balanced and round-trips through config.ini
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.performance_mode, PerformanceMode::Balanced);
        cfg.set_anim_fps(60);

        // Smooth always keeps full 60 FPS
        cfg.performance_mode = PerformanceMode::Smooth;
        assert_eq!(cfg.effective_anim_fps(false, false), 60);
        assert_eq!(cfg.effective_anim_fps(true, false), 60);
        assert_eq!(cfg.effective_anim_fps(false, true), 60);

        // Balanced runs 60 FPS on AC + desktop/Studio, auto-throttles to <=20 FPS on Battery or external app focus
        cfg.performance_mode = PerformanceMode::Balanced;
        assert_eq!(cfg.effective_anim_fps(false, false), 60);
        assert_eq!(cfg.effective_anim_fps(true, false), 20);
        assert_eq!(cfg.effective_anim_fps(false, true), 20);
        assert_eq!(cfg.effective_anim_fps(true, true), 20);

        // Eco always caps global effective_anim_fps at <=18 FPS, while dock stays >= 60 FPS
        cfg.performance_mode = PerformanceMode::Eco;
        assert_eq!(cfg.effective_anim_fps(false, false), 18);
        assert_eq!(cfg.effective_anim_fps(true, true), 18);
        assert_eq!(cfg.dock_anim_fps(), 60);
        cfg.set_anim_fps(24);
        assert_eq!(cfg.dock_anim_fps(), 60);
        cfg.set_anim_fps(90);
        assert_eq!(cfg.dock_anim_fps(), 90);
        cfg.set_anim_fps(60);

        for mode in [PerformanceMode::Smooth, PerformanceMode::Balanced, PerformanceMode::Eco] {
            cfg.performance_mode = mode;
            let ini = serialize_config_ini(&cfg);
            let parsed = parse_config_ini(&ini).expect("parse performance_mode ini");
            assert_eq!(parsed.performance_mode, mode);
        }

        // 2. Desktop shell class detection for focus-based Balanced throttling
        assert!(is_desktop_shell_class("Progman"));
        assert!(is_desktop_shell_class("WorkerW"));
        assert!(is_desktop_shell_class("Shell_TrayWnd"));
        assert!(!is_desktop_shell_class("Chrome_WidgetWin_1"));
        assert!(!is_desktop_shell_class("Notepad"));

        // 3. Work-area watchdog skips redundant calls when reserves match within 15s
        let now = Instant::now();
        assert!(!should_run_workarea_watchdog(false, now - Duration::from_secs(3), now));
        assert!(should_run_workarea_watchdog(true, now - Duration::from_secs(1), now));
        assert!(should_run_workarea_watchdog(false, now - Duration::from_secs(16), now));
    }

    #[test]
    fn watchdog_target_prefers_helper_binary_and_falls_back_cleanly() {
        let dir = std::env::temp_dir().join(format!("autumndeck_wd_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::create_dir_all(&dir);

        // Without AutumnWatchdog.exe beside AutumnDeck.exe, falls back to self --watchdog
        let (exe_fb, args_fb) = build_watchdog_target(&dir, 4242, false);
        assert_eq!(exe_fb, dir.join("AutumnDeck.exe"));
        assert_eq!(args_fb, vec!["--watchdog", "4242"]);

        let (exe_fb_p, args_fb_p) = build_watchdog_target(&dir, 4242, true);
        assert_eq!(exe_fb_p, dir.join("AutumnDeck.exe"));
        assert_eq!(args_fb_p, vec!["--portable", "--watchdog", "4242"]);

        // When AutumnWatchdog.exe exists beside AutumnDeck.exe, uses isolated helper binary
        let helper = dir.join("AutumnWatchdog.exe");
        let _ = fs::write(&helper, b"");
        let (exe_h, args_h) = build_watchdog_target(&dir, 9876, false);
        assert_eq!(exe_h, helper);
        assert_eq!(args_h, vec!["--watch", "9876"]);

        let (exe_hp, args_hp) = build_watchdog_target(&dir, 9876, true);
        assert_eq!(exe_hp, helper);
        assert_eq!(args_hp, vec!["--portable", "--watch", "9876"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn issue2_stray_native_taskbar_watchdog_guard_behaves_correctly() {
        // When Dock is active and Explorer spontaneously shows Shell_TrayWnd, watchdog must re-hide it
        assert!(should_rehide_stray_native_taskbar(true, true, false, false, true));
        // Must NOT re-hide when native taskbar is already hidden
        assert!(!should_rehide_stray_native_taskbar(true, true, false, false, false));
        // Must NOT interfere while hidden-tray overflow (`^`) is actively summoning/open
        assert!(!should_rehide_stray_native_taskbar(true, true, false, true, true));
        // Must NOT re-hide during intentional peek or native taskbar mode or inactive dock
        assert!(!should_rehide_stray_native_taskbar(true, true, true, false, true));
        assert!(!should_rehide_stray_native_taskbar(false, true, false, false, true));
        assert!(!should_rehide_stray_native_taskbar(true, false, false, false, true));
    }

    #[test]
    fn watchdog_launch_gate_allows_only_one_launcher_under_timeout_race() {
        use std::sync::atomic::AtomicU8;
        let g1 = AtomicU8::new(WD_STATE_PENDING);
        assert!(try_claim_watchdog_slot(&g1, true));
        assert!(!try_claim_watchdog_slot(&g1, false));

        let g2 = AtomicU8::new(WD_STATE_PENDING);
        assert!(try_claim_watchdog_slot(&g2, false));
        assert!(!try_claim_watchdog_slot(&g2, true));
    }

    #[test]
    fn watchdog_skips_explorer_com_in_msix_and_windowsapps() {
        use std::path::Path;
        let store_wd = Path::new(
            r"C:\Program Files\WindowsApps\AutumnDeck.AutumnDeck_1.7.0.0_x64__gd1qqzaw1wjw0\AutumnWatchdog.exe",
        );
        assert!(
            !should_use_explorer_com_for_watchdog(store_wd, false),
            "WindowsApps path must NEVER be passed to Explorer COM ShellExecute"
        );
        assert!(
            !should_use_explorer_com_for_watchdog(Path::new(r"C:\Temp\AutumnWatchdog.exe"), true),
            "MSIX packaged runtime must spawn watchdog directly without Explorer COM"
        );
        assert!(
            should_use_explorer_com_for_watchdog(
                Path::new(r"C:\Program Files\AutumnDeck\AutumnDeck.exe"),
                false
            ),
            "Unpackaged install keeps Explorer COM detached watchdog launch"
        );
    }

    #[test]
    fn issue16_minimized_cli_and_duplicate_startup_suppression() {
        assert!(is_minimized_cli_flag(&[
            "AutumnDeck.exe".into(),
            "--minimized".into()
        ]));
        assert!(is_minimized_cli_flag(&[
            "AutumnDeck.exe".into(),
            "--start-minimized".into()
        ]));
        assert!(!is_minimized_cli_flag(&["AutumnDeck.exe".into()]));

        // --minimized keeps both Onboarding & Settings suppressed even before onboarding finishes
        assert_eq!(resolve_deferred_init_windows(true, false, false, false), (false, false));
        // Normal first run opens Onboarding; explicit --settings opens Settings when onboarding_done=true
        assert_eq!(resolve_deferred_init_windows(false, false, false, false), (true, false));
        assert_eq!(resolve_deferred_init_windows(false, false, true, true), (false, true));
        assert_eq!(resolve_deferred_init_windows(false, false, false, true), (false, false));

        // Duplicate instance with --minimized never pops Settings
        assert!(should_suppress_duplicate_popup(true, false, false, false, false, 60_000, 300_000));
        // Explicit --settings or --onboarding ALWAYS opens Studio
        assert!(!should_suppress_duplicate_popup(true, true, false, true, true, 1_000, 10_000));
        // Dual logon launch within 25s (MSIX or legacy Run + Task) suppresses popup when start_minimized=true
        assert!(should_suppress_duplicate_popup(false, false, false, true, true, 3_000, 15_000));
        // Manual relaunch >25s later still opens Studio Settings normally
        assert!(!should_suppress_duplicate_popup(false, false, false, true, false, 35_000, 500_000));
    }

    #[test]
    fn widget_drag_sync_preserves_soundscapes_and_smart_rules() {
        let mut live_cfg = AppConfig::default();
        live_cfg.soundscape_track = crate::soundscapes::SoundscapeTrack::RainOnGlass;
        live_cfg.soundscape_volume_pct = 72;
        live_cfg.soundscape_pause_on_media = false;
        live_cfg.soundscape_custom_path = r"C:\Music\lofi.mp3".to_string();
        live_cfg.smart_rules_enabled = true;
        live_cfg.wallpaper_theme = config::LiveWallpaperTheme::AnimeGirlLofiRainRoom;

        // Simulate stale widgets.cfg taken before user enabled Soundscapes, after user drags widgets
        let mut stale_widget_cfg = AppConfig::default();
        stale_widget_cfg.soundscape_track = crate::soundscapes::SoundscapeTrack::Off;
        stale_widget_cfg.dt_x = 640;
        stale_widget_cfg.dt_y = 280;
        stale_widget_cfg.music_x = 910;
        stale_widget_cfg.music_y = 420;
        stale_widget_cfg.ext_widgets[0].x = 120;
        stale_widget_cfg.ext_widgets[0].y = 510;
        stale_widget_cfg.custom_skins[0].pos = (333, 222);
        let mut live_us = config::UserSkinConfig::default_for("editorial-ink-weather", "Editorial Ink Weather");
        live_us.scale_pct = 115;
        live_us.color_rgb = Some(0x62E6A6);
        live_cfg.user_skins.push(live_us);
        let mut dragged_us = config::UserSkinConfig::default_for("editorial-ink-weather", "Editorial Ink Weather");
        dragged_us.pos = (742, 318);
        dragged_us.enabled = true;
        stale_widget_cfg.user_skins.push(dragged_us);

        merge_widget_cfg_sync(&mut live_cfg, &stale_widget_cfg);

        assert_eq!((live_cfg.dt_x, live_cfg.dt_y), (640, 280));
        assert_eq!((live_cfg.music_x, live_cfg.music_y), (910, 420));
        assert_eq!((live_cfg.ext_widgets[0].x, live_cfg.ext_widgets[0].y), (120, 510));
        assert_eq!(live_cfg.custom_skins[0].pos, (333, 222));
        assert_eq!(live_cfg.user_skins[0].pos, (742, 318));
        assert_eq!(live_cfg.user_skins[0].scale_pct, 115);
        assert_eq!(live_cfg.user_skins[0].color_rgb, Some(0x62E6A6));
        assert_eq!(
            live_cfg.soundscape_track,
            crate::soundscapes::SoundscapeTrack::RainOnGlass,
            "Dragging widgets must NEVER stop or reset active soundscape tracks"
        );
        assert_eq!(live_cfg.soundscape_volume_pct, 72);
        assert!(!live_cfg.soundscape_pause_on_media);
        assert_eq!(live_cfg.soundscape_custom_path, r"C:\Music\lofi.mp3");
        assert!(live_cfg.smart_rules_enabled);
        assert_eq!(live_cfg.wallpaper_theme, config::LiveWallpaperTheme::AnimeGirlLofiRainRoom);
    }

    #[test]
    fn high_stability_dock_taskbar_and_recovery_guards() {
        // Sleep/wake & session unlock event matchers
        assert!(is_power_resume_event(PBT_APMRESUMESUSPEND_WP));
        assert!(is_power_resume_event(PBT_APMRESUMEAUTOMATIC_WP));
        assert!(!is_power_resume_event(0x0004)); // PBT_APMSUSPEND
        assert!(!is_power_resume_event(0x000A)); // PBT_APMPOWERSTATUSCHANGE

        assert!(is_session_unlock_or_connect_event(WTS_SESSION_UNLOCK_WP));
        assert!(is_session_unlock_or_connect_event(WTS_CONSOLE_CONNECT_WP));
        assert!(is_session_unlock_or_connect_event(WTS_REMOTE_CONNECT_WP));
        assert!(!is_session_unlock_or_connect_event(0x7)); // WTS_SESSION_LOCK
        assert!(!is_session_unlock_or_connect_event(0x6)); // WTS_SESSION_LOGOFF

        // 200-iteration interleaved widget drag + soundscape + smart-rule stress check
        let mut live = AppConfig::default();
        live.mac_dock_enabled = true;
        live.soundscape_track = crate::soundscapes::SoundscapeTrack::LofiRainRhodes;
        live.soundscape_volume_pct = 58;
        live.smart_rules_enabled = true;
        for step in 0..200i32 {
            let mut w_cfg = AppConfig::default();
            w_cfg.soundscape_track = crate::soundscapes::SoundscapeTrack::Off;
            w_cfg.smart_rules_enabled = false;
            w_cfg.mac_dock_enabled = false;
            w_cfg.dt_x = 100 + step;
            w_cfg.dt_y = 80 + (step % 50);
            w_cfg.music_x = 400 + step;
            w_cfg.music_y = 220 + (step % 40);
            merge_widget_cfg_sync(&mut live, &w_cfg);
            assert_eq!(live.dt_x, 100 + step);
            assert_eq!(live.music_x, 400 + step);
            assert!(live.mac_dock_enabled);
            assert!(live.smart_rules_enabled);
            assert_eq!(
                live.soundscape_track,
                crate::soundscapes::SoundscapeTrack::LofiRainRhodes
            );
            assert_eq!(live.soundscape_volume_pct, 58);
        }
    }

    #[test]
    fn heavy_boot_and_stability_endurance_suite() {
        use std::sync::{Arc, Barrier};
        use std::sync::atomic::AtomicU8;

        // 1. Exhaustive 64-state Cold-Boot Wallpaper Health Matrix:
        //    NEVER allow a false-positive `wp_ok == true` when wallpaper is enabled,
        //    not paused by cover, and still failed to render/present on desktop!
        for mask in 0u8..64 {
            let want_wp = (mask & 1) != 0;
            let boot_pending = (mask & 2) != 0;
            let paused_cover = (mask & 4) != 0;
            let visible = (mask & 8) != 0;
            let behind = (mask & 16) != 0;
            let healthy = (mask & 32) != 0;
            let ok = evaluate_boot_settle_wp_health(
                want_wp,
                boot_pending,
                paused_cover,
                visible,
                behind,
                healthy,
            );
            let expected = if !want_wp {
                true
            } else if boot_pending {
                false
            } else if paused_cover {
                true
            } else {
                visible && behind && healthy
            };
            assert_eq!(
                ok, expected,
                "Cold-boot health mismatch for mask={:06b} (want={} pend={} pause={} vis={} defview={} surf={})",
                mask, want_wp, boot_pending, paused_cover, visible, behind, healthy
            );
            if want_wp && !paused_cover && !visible {
                assert!(
                    !should_short_circuit_boot_settle(true, true, true, ok),
                    "Boot settle must NEVER short-circuit when wallpaper hasn't presented yet!"
                );
            }
        }

        // 2. Taskbar/Dock Master Toggle (`taskbar_enabled`) State Machine + 300-cycle Churn & INI Roundtrip
        let mut cfg = AppConfig::default();
        assert!(cfg.taskbar_enabled, "taskbar_enabled must default ON for clean backwards compatibility");
        assert_eq!(cfg.dock_active_enabled(), cfg.mac_dock_enabled);
        assert_eq!(cfg.native_taskbar_active_enabled(), !cfg.mac_dock_enabled);

        for cycle in 0..300u32 {
            cfg.mac_dock_enabled = (cycle & 1) == 0;
            cfg.taskbar_enabled = (cycle % 3) != 0;
            if !cfg.taskbar_enabled {
                assert!(!cfg.dock_active_enabled());
                assert!(!cfg.native_taskbar_active_enabled());
                assert!(
                    !should_rehide_stray_native_taskbar(
                        cfg.dock_active_enabled(),
                        true,
                        false,
                        false,
                        true
                    ),
                    "Stray taskbar watchdog must NEVER re-hide Windows taskbar when taskbar_enabled=false"
                );
            } else {
                assert_eq!(cfg.dock_active_enabled(), cfg.mac_dock_enabled);
                assert_eq!(cfg.native_taskbar_active_enabled(), !cfg.mac_dock_enabled);
            }
            if cycle % 30 == 0 {
                let ini = config::serialize_config_ini(&cfg);
                let parsed = config::parse_config_ini(&ini).expect("INI roundtrip must succeed");
                assert_eq!(parsed.taskbar_enabled, cfg.taskbar_enabled);
                assert_eq!(parsed.mac_dock_enabled, cfg.mac_dock_enabled);
                assert_eq!(parsed.spatial_playlist_transition, cfg.spatial_playlist_transition);
            }
        }
        // Legacy INI missing `taskbar_enabled` must cleanly default to `true`
        let base_ini = config::serialize_config_ini(&AppConfig::default());
        let legacy_ini: String = base_ini
            .lines()
            .filter(|l| !l.starts_with("taskbar_enabled="))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        let legacy_parsed = config::parse_config_ini(&legacy_ini).expect("Legacy INI must parse");
        assert!(legacy_parsed.taskbar_enabled, "Legacy INI without taskbar_enabled must default to true");

        // Widget drag merge must NEVER clobber `taskbar_enabled=false`
        let mut live_off = AppConfig::default();
        live_off.taskbar_enabled = false;
        let mut widget_snap = AppConfig::default();
        widget_snap.taskbar_enabled = true;
        widget_snap.dt_x = 512;
        merge_widget_cfg_sync(&mut live_off, &widget_snap);
        assert!(!live_off.taskbar_enabled, "Widget drag sync must preserve taskbar_enabled=false");
        assert_eq!(live_off.dt_x, 512);

        // 3. Multi-threaded Watchdog Launch Gate Contention (16 threads x 20 rounds = 320 races)
        for _ in 0..20 {
            let gate = Arc::new(AtomicU8::new(WD_STATE_PENDING));
            let barrier = Arc::new(Barrier::new(16));
            let mut handles = Vec::with_capacity(16);
            for tid in 0..16 {
                let g = Arc::clone(&gate);
                let b = Arc::clone(&barrier);
                handles.push(std::thread::spawn(move || {
                    b.wait();
                    try_claim_watchdog_slot(&g, (tid & 1) == 0)
                }));
            }
            let winners: usize = handles
                .into_iter()
                .map(|h| if h.join().unwrap() { 1 } else { 0 })
                .sum();
            assert_eq!(winners, 1, "Exactly one thread must win watchdog launch gate under race");
        }

        // 4. Cold-Boot / Logon / Sleep-Wake / Viz-Timer Cadence Stress (500 cycles)
        for step in 0..500u32 {
            let fps = [24u32, 30, 45, 60, 90, 120][(step as usize) % 6];
            let game = (step % 7) == 0;
            let ms = compute_viz_timer_ms(
                fps,
                game,
                (step & 1) != 0,
                (step & 2) != 0,
                (step & 4) != 0,
                false,
                (step & 8) != 0,
                false,
                (step & 16) != 0,
                false,
                (step & 32) != 0,
                (step & 64) != 0,
            );
            if game {
                assert_eq!(ms, 0, "Game mode must silence viz timer");
            } else if ms > 0 {
                assert!((8..=90).contains(&ms), "Unexpected viz timer cadence {}ms for fps={}", ms, fps);
            }
        }

        // 5. Hostile Boot INI Fuzzing (BOM, out-of-range transitions, negative coords, truncated lines)
        let hostile_cases = [
            "\u{FEFF}taskbar_enabled=false\nspatial_playlist_transition=999\nspatial_playlist_interval_secs=999999\n",
            "taskbar_enabled=invalid_bool\nmac_dock_enabled=true\nwallpaper_enabled=true\n",
            "taskbar_enabled=0\nwidgets_monitor_idx=255\ndt_x=-999999\ndt_y=999999\n",
            "taskbar_enabled=1\nspatial_playlist_transition=1\nmode=StealthHide\n",
        ];
        for raw in hostile_cases {
            let combined = format!("{}\n{}", base_ini, raw);
            let p = config::parse_config_ini(&combined).expect("Hostile INI must never panic or fail");
            assert!(p.spatial_playlist_transition <= 8);
            let re = config::serialize_config_ini(&p);
            let p2 = config::parse_config_ini(&re).expect("Re-serialized hostile INI must parse");
            assert_eq!(p.taskbar_enabled, p2.taskbar_enabled);
            assert_eq!(p.spatial_playlist_transition, p2.spatial_playlist_transition);
        }
    }
}
