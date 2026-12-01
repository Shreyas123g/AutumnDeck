use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use windows::core::{w, Interface, PCSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, PROPERTYKEY, RECT,
    SIZE, SYSTEMTIME, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_REGULAR,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmFlush, DwmGetWindowAttribute, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail,
    DwmSetWindowAttribute, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DWMWCP_ROUND, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
    DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection, CreateRectRgn,
    DeleteDC, DeleteObject, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint,
    SelectObject, SetWindowRgn, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, HPALETTE, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICBitmapUseAlpha,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, WIN32_FIND_DATAW};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId, OpenProcess,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition,
    IUIAutomationInvokePattern, IUIAutomationTogglePattern, TreeScope_Element, TreeScope_Subtree,
    UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId,
    UIA_ClassNamePropertyId, UIA_ControlTypePropertyId, UIA_InvokePatternId, UIA_NamePropertyId,
    UIA_SplitButtonControlTypeId, UIA_TogglePatternId,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SendInput, SetCapture, TrackMouseEvent, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, TME_LEAVE, TRACKMOUSEEVENT,
    VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    BHID_SFUIObject, DragAcceptFiles, DragFinish, DragQueryFileW, DragQueryPoint, IContextMenu,
    IShellItem, IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName,
    SHEmptyRecycleBinW, SHGetFileInfoW, SHQueryRecycleBinW, ShellExecuteExW, ShellExecuteW,
    ShellLink, CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX, CMF_EXPLORE, CMF_NORMAL, GCS_VERBW,
    HDROP, SEE_MASK_INVOKEIDLIST, SEE_MASK_UNICODE, SHELLEXECUTEINFOW,
    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES, SHQUERYRBINFO,
    SIGDN_NORMALDISPLAY, SIIGBF, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, SLGP_RAWPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, BringWindowToTop, CheckMenuItem, CreatePopupMenu,
    CreateWindowExW, DeregisterShellHookWindow, DestroyIcon, DestroyMenu, DestroyWindow,
    EnumChildWindows, EnumWindows, FindWindowExW, FindWindowW, GetClassLongPtrW, GetClassNameW,
    GetCursorPos, GetDlgItem, GetForegroundWindow, GetLastActivePopup, GetMenuItemCount,
    GetMenuItemInfoW, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    LoadCursorW, PostMessageW, PrivateExtractIconsW, RegisterClassExW, RegisterShellHookWindow,
    RegisterWindowMessageW,
    SendMessageTimeoutW, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow, ShowWindowAsync,
    SwitchToThisWindow, TrackPopupMenu, UpdateLayeredWindow, ASFW_ANY, GCLP_HICON, GCLP_HICONSM,
    GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, GW_OWNER, HICON, HMENU, HWND_TOPMOST, ICON_BIG, ICON_SMALL2,
    IDC_ARROW, IDC_HAND, MENUITEMINFOW, MF_BYCOMMAND, MF_CHECKED, MF_GRAYED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MIIM_ID, MIIM_STRING, SC_CLOSE, SC_MAXIMIZE,
    SC_MINIMIZE, SC_RESTORE,
    SMTO_ABORTIFHUNG, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
    SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL, SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TPM_TOPALIGN, ULW_ALPHA,
    WM_APP, WM_CLOSE, WM_GETICON, WM_NULL, WM_SYSCOMMAND, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_SYSMENU,
};
use windows_core::BOOL;
use windows_numerics::Vector2;

use crate::config::{
    is_dock_spacer_pin, make_dock_spacer_pin, pick_dock_icon_file, read_windows_taskbar_pins,
    save_config, to_wide, AppConfig, AppShortcut, CleanTopBarEdge, CleanTopBarStyle,
    DockClockEngine, DockClockWheelAction, DockDividerStyle, DockIndicatorStyle,
    DockRunningLabelMode, DockSlotCardStyle, HudTelemetryContent, HudWingMode, HudWingShape,
    MacDockEdge, MacDockHideMode, StartBadgeStyle, TaskbarTheme, TrayAudioMeterStyle,
    TrayBatteryMeterStyle, TrayNetMeterStyle, DOCK_SPACER_PATH, MAX_PINNED_APPS,
};
use crate::desktop_widgets::{
    launch_app_path, load_app_bitmap_for_path, load_custom_icon_file_pbgra,
    trim_transparent_icon_pbgra, wic_src_to_d2d,
};
use crate::dock_themes::{
    bind_active_dock_backdrop_full, bind_active_dock_backdrop_wp, chamfer_geo,
    clean_acrylic_tint_abgr_for_cfg, dock_spec, draw_clean_top_bar, draw_custom_pill_backdrop,
    draw_d2d_text, draw_dock_clock_module, draw_dock_divider_styled, draw_dock_indicator_styled,
    draw_dock_shelf_and_art_with_ripple, draw_dock_slot_fx_styled, draw_dock_tooltip,
    draw_top_bar_popover, draw_unified_floating_tray_capsule, effective_dock_surface_luma,
    ensure_readable_ink, is_ambient_animated_cfg, is_dock_surface_transparent,
    layout_clean_top_bar_cfg, layout_top_bar_popover, resolve_shelf_spec,
    resolve_widget_spec,
    rgb_luma, rgba as dt_rgba, shade_rgb, top_bar_popover_dims, unpack_rgb,
    uses_inside_tile_pill_indicator, CleanTopBarItem, CleanTopBarRenderInfo,
    CleanTopBarSlot, DockArtLayer, DockBackdropCtx, DockLayoutKind, DockShelfShape,
    DockVisualSpec, TaskbarWidgetId, TopBarPopoverHit, TopBarPopoverInfo, TopBarPopoverKind,
    TopBarPopoverLayout,
};
#[cfg(test)]
use crate::dock_themes::layout_clean_top_bar;
use crate::liquid_backdrop::{
    AcrylicPillRect, BackdropBlurStyle, LiquidBackdropContext, LiquidBackdropWindow,
};
use crate::system_media::CcSnapshot;
use crate::taskbar_hide::{
    has_maximized_or_fullscreen_on_monitor, is_fullscreen_game_on_monitor,
};
use crate::taskbar_styler::effective_taskbar_palette;
use crate::theme::ThemePalette;

pub const MAC_DOCK_WND_CLASS: PCWSTR = w!("AutumnMacDockWnd");
pub const MAC_DOCK_THUMB_CLASS: PCWSTR = w!("AutumnDockThumbWnd");

const IDM_DOCK_FOCUS: usize = 4101;
const IDM_DOCK_NEW_INST: usize = 4102;
const IDM_DOCK_MINIMIZE: usize = 4103;
const IDM_DOCK_MAX_RESTORE: usize = 4104;
const IDM_DOCK_CLOSE_WIN: usize = 4105;
const IDM_DOCK_PIN_TOGGLE: usize = 4106;
const IDM_DOCK_START_PIN: usize = 4107;
const IDM_DOCK_RUN_ADMIN: usize = 4108;
const IDM_DOCK_OPEN_LOC: usize = 4109;
const IDM_DOCK_PROPERTIES: usize = 4110;
const IDM_DOCK_MORE_SHELL: usize = 4111;
const IDM_DOCK_EMPTY_TRASH: usize = 4112;
const IDM_DOCK_SETTINGS: usize = 4113;
const IDM_DOCK_WIN_TB_SETTINGS: usize = 4114;
const IDM_DOCK_EXIT_DOCK: usize = 4115;
const IDM_DOCK_TASKMGR: usize = 4116;
const IDM_DOCK_SHOW_DESKTOP: usize = 4117;
const IDM_DOCK_EXPLORER: usize = 4118;
const IDM_DOCK_RESTORE_ALL: usize = 4119;
const IDM_DOCK_EDGE_BOTTOM: usize = 4120;
const IDM_DOCK_EDGE_TOP: usize = 4126;
const IDM_DOCK_EDGE_LEFT: usize = 4121;
const IDM_DOCK_EDGE_RIGHT: usize = 4122;
const IDM_DOCK_HIDE_HOVER: usize = 4124;
const IDM_DOCK_HIDE_ALWAYS: usize = 4125;
const IDM_DOCK_HIDE_STEALTH: usize = 4134;
const IDM_DOCK_DATETIME: usize = 4127;
const IDM_DOCK_TRAY_VOL_MIXER: usize = 4128;
const IDM_DOCK_TRAY_SOUND: usize = 4129;
const IDM_DOCK_TRAY_NET: usize = 4130;
const IDM_DOCK_TRAY_POWER: usize = 4131;
const IDM_DOCK_TRAY_MUTE: usize = 4132;
const IDM_CLEAN_TOPBAR_TOGGLE: usize = 4170;
const IDM_CLEAN_TOPBAR_TOP: usize = 4171;
const IDM_CLEAN_TOPBAR_BOT: usize = 4172;
const IDM_CLEAN_TOPBAR_AUTO: usize = 4173;
const IDM_CLEAN_TOPBAR_FULL: usize = 4174;
const IDM_CLEAN_TOPBAR_FLOAT: usize = 4175;
const IDM_CLEAN_TOPBAR_DESK_ONLY: usize = 4176;
const IDM_CLEAN_TOPBAR_STACKED: usize = 4177;
const IDM_DOCK_ICON_SIZE_BASE: usize = 4180;
const DOCK_ICON_SIZE_PRESETS: [u8; 8] = [24, 32, 36, 44, 48, 64, 80, 96];
const IDM_DOCK_SYNC_WIN_PINS: usize = 4133;
const IDM_DOCK_CHANGE_ICON: usize = 4135;
const IDM_DOCK_RESET_ICON: usize = 4136;
const IDM_DOCK_ADD_SPACER: usize = 4137;
const IDM_DOCK_ADD_SPACER_BEFORE: usize = 4138;
const IDM_DOCK_ADD_SPACER_AFTER: usize = 4139;
const IDM_DOCK_REMOVE_SPACER: usize = 4158;
const IDM_DOCK_CLEAR_SPACERS: usize = 4159;

const IDM_WINX_APPS: usize = 4140;
const IDM_WINX_POWER: usize = 4141;
const IDM_WINX_EVENTVWR: usize = 4142;
const IDM_WINX_SYSTEM: usize = 4143;
const IDM_WINX_DEVMGMT: usize = 4144;
const IDM_WINX_NETWORK: usize = 4145;
const IDM_WINX_DISKMGMT: usize = 4146;
const IDM_WINX_COMPMGMT: usize = 4147;
const IDM_WINX_TERMINAL: usize = 4148;
const IDM_WINX_TERMINAL_ADMIN: usize = 4149;
const IDM_WINX_SETTINGS: usize = 4150;
const IDM_WINX_SEARCH: usize = 4151;
const IDM_WINX_RUN: usize = 4152;
const IDM_WINX_LOCK: usize = 4153;

const IDM_WIN_SWITCH_BASE: usize = 4200;

// Phase 6: Modular Per-Widget Context Menu Command IDs (4500..4799)
const IDM_W_RESET_ALL: usize = 4500;
const IDM_W_SHELF_LAYOUT_INHERIT: usize = 4501;
const IDM_W_SHELF_LAYOUT_BASE: usize = 4502;
const IDM_W_SHELF_SHAPE_INHERIT: usize = 4510;
const IDM_W_SHELF_SHAPE_BASE: usize = 4511;

const IDM_W_APPS_CARD_BASE: usize = 4520;
const IDM_W_APPS_IND_INHERIT: usize = 4530;
const IDM_W_APPS_IND_BASE: usize = 4531;
const IDM_W_APPS_DIV_BASE: usize = 4545;
const IDM_W_APPS_LBL_BASE: usize = 4555;
const IDM_W_APPS_BRAND_GLOW: usize = 4565;
const IDM_W_APPS_COUNT_BADGE: usize = 4566;
const IDM_W_APPS_RESET: usize = 4569;

const IDM_W_CLOCK_ENG_BASE: usize = 4570;
const IDM_W_CLOCK_SECONDS: usize = 4580;
const IDM_W_CLOCK_DATE: usize = 4581;
const IDM_W_CLOCK_24H_TOGGLE: usize = 4582;
const IDM_W_CLOCK_WHEEL_BASE: usize = 4585;
const IDM_W_CLOCK_RESET: usize = 4589;

const IDM_W_TRAY_AUD_BASE: usize = 4590;
const IDM_W_TRAY_BAT_BASE: usize = 4600;
const IDM_W_TRAY_NET_BASE: usize = 4610;
const IDM_W_TRAY_RESET: usize = 4619;

const IDM_W_HUD_MODE_BASE: usize = 4620;
const IDM_W_HUD_SHAPE_BASE: usize = 4625;
const IDM_W_HUD_CONTENT_BASE: usize = 4630;
const IDM_W_HUD_MARQUEE: usize = 4635;
const IDM_W_HUD_RESET: usize = 4639;

const IDM_W_UTIL_START_BASE: usize = 4640;
const IDM_W_UTIL_TOGGLE_START: usize = 4650;
const IDM_W_UTIL_TOGGLE_SEARCH: usize = 4651;
const IDM_W_UTIL_TOGGLE_TASKVIEW: usize = 4652;
const IDM_W_UTIL_TOGGLE_TRASH: usize = 4653;
const IDM_W_UTIL_TOGGLE_STUDIO: usize = 4654;
const IDM_W_UTIL_TOGGLE_SLIVER: usize = 4655;

const IDM_W_CLOCK_TIME: usize = 4660;
const IDM_W_CLOCK_WEEKDAY: usize = 4661;
const IDM_W_CLOCK_CARD_BASE: usize = 4670;
const IDM_W_TRAY_CARD_BASE: usize = 4680;
const IDM_W_TRAY_TOGGLE_HIDDEN: usize = 4690;
const IDM_W_TRAY_TOGGLE_ICONS: usize = 4691;
const IDM_W_TRAY_TOGGLE_NET: usize = 4692;
const IDM_W_TRAY_TOGGLE_AUDIO: usize = 4693;
const IDM_W_TRAY_TOGGLE_BATTERY: usize = 4694;
const IDM_W_TRAY_TOGGLE_EMOJI: usize = 4695;
const IDM_W_TRAY_TOGGLE_INPUT: usize = 4696;

const IDM_W_THEME_SHELF_BASE: usize = 5000;
const IDM_W_THEME_APPS_BASE: usize = 5100;
const IDM_W_THEME_CLOCK_BASE: usize = 5200;
const IDM_W_THEME_TRAY_BASE: usize = 5300;
const IDM_W_THEME_HUD_BASE: usize = 5400;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MacDockAction {
    None,
    OpenSettingsDock,
    ConfigUpdated,
    TraySetVolume(u8),
    TrayToggleMute,
    OpenWifiFlyout,
    OpenBluetoothFlyout,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
}

#[derive(Clone, PartialEq)]
struct WinEntry {
    hwnd: HWND,
    title: String,
    exe_path: String,
    aumid: String,
    icon_hwnd: HWND,
    is_iconic: bool,
}

#[derive(Clone, PartialEq)]
enum DockSlotKind {
    StartLauncher,
    SearchButton,
    TaskViewButton,
    ActiveAppChip {
        title: String,
    },
    PinnedApp {
        name: String,
        path: String,
        windows: Vec<WinEntry>,
    },
    UserSpacer {
        pin_idx: usize,
    },
    Divider,
    IslandGap,
    FlexSpacer,
    RunningApp {
        key: String,
        name: String,
        exe_path: String,
        windows: Vec<WinEntry>,
    },
    EndDivider,
    HiddenTrayChevron,
    EmojiButton,
    TrayStatusCluster,
    InputIndicator {
        tag: String,
    },
    ClockModule {
        time_str: String,
        date_str: String,
        hour24: u32,
        minute: u32,
        second: u32,
    },
    TrashBin {
        items: i64,
    },
    StudioLauncher,
    ShowDesktopSliver,
}

#[derive(Clone)]
struct DockLayoutSlot {
    slot_idx: usize,
    is_divider: bool,
    is_spacer: bool,
    center_x: f32,
    center_y: f32,
    icon_size: f32,
    slot_rect: D2D_RECT_F,
    hit_rect: D2D_RECT_F,
    label: String,
    inline_text: String,
    inline_alpha: f32,
    dot_count: usize,
    has_windows: bool,
    is_active: bool,
    is_flashing: bool,
}

struct DibSurface {
    w: i32,
    h: i32,
    mem_dc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
}

impl DibSurface {
    fn new() -> Self {
        Self {
            w: 0,
            h: 0,
            mem_dc: HDC::default(),
            hbmp: HBITMAP::default(),
            old_obj: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
        }
    }

    fn bits_mut(&mut self) -> &mut [u8] {
        if self.bits.is_null() || self.w <= 0 || self.h <= 0 {
            return &mut [];
        }
        let len = (self.w as usize).saturating_mul(self.h as usize).saturating_mul(4);
        unsafe { std::slice::from_raw_parts_mut(self.bits, len) }
    }

    fn ensure_size(&mut self, w: i32, h: i32) -> bool {
        if w <= 0 || h <= 0 {
            return false;
        }
        if self.w == w && self.h == h && !self.mem_dc.0.is_null() && !self.hbmp.0.is_null() {
            return true;
        }
        self.release();
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.0.is_null() {
                return false;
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
                let _ = DeleteDC(dc);
                return false;
            };
            if hbmp.0.is_null() {
                let _ = DeleteDC(dc);
                return false;
            }
            let old = SelectObject(dc, HGDIOBJ(hbmp.0));
            self.w = w;
            self.h = h;
            self.mem_dc = dc;
            self.hbmp = hbmp;
            self.old_obj = old;
            self.bits = bits as *mut u8;
        }
        true
    }

    fn release(&mut self) {
        unsafe {
            if !self.mem_dc.0.is_null() && !self.old_obj.0.is_null() {
                let _ = SelectObject(self.mem_dc, self.old_obj);
                self.old_obj = HGDIOBJ::default();
            }
            if !self.hbmp.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.hbmp.0));
                self.hbmp = HBITMAP::default();
            }
            if !self.mem_dc.0.is_null() {
                let _ = DeleteDC(self.mem_dc);
                self.mem_dc = HDC::default();
            }
        }
        self.w = 0;
        self.h = 0;
        self.bits = std::ptr::null_mut();
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        self.release();
    }
}

pub fn register_mac_dock_class(
    hinst: HINSTANCE,
    wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
) {
    unsafe {
        let mut wc = WNDCLASSEXW::default();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        wc.lpszClassName = MAC_DOCK_WND_CLASS;
        let _ = RegisterClassExW(&wc);

        let mut twc = WNDCLASSEXW::default();
        twc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        twc.lpfnWndProc = Some(wnd_proc);
        twc.hInstance = hinst;
        twc.hCursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        twc.lpszClassName = MAC_DOCK_THUMB_CLASS;
        let _ = RegisterClassExW(&twc);
    }
}

struct ThumbCard {
    win_hwnd: HWND,
    title: String,
    exe_path: String,
    aumid: String,
    icon_hwnd: HWND,
    is_iconic: bool,
    card_rect: D2D_RECT_F,
    thumb_rect: D2D_RECT_F,
    close_rect: D2D_RECT_F,
    thumb_id: isize,
}

struct DockThumbPopup {
    hinst: HINSTANCE,
    hwnd: HWND,
    visible: bool,
    slot_key: String,
    popup_rect: RECT,
    bridge_rect: RECT,
    cards: Vec<ThumbCard>,
    icon_cache: HashMap<isize, Option<ID2D1Bitmap>>,
    hovered_card: Option<usize>,
    hovered_close: Option<usize>,
    pressed_card: Option<usize>,
    pressed_close: Option<usize>,
    tracking_leave: bool,
    surface: DibSurface,
    dc_rt: Option<ID2D1DCRenderTarget>,
    d2d: Option<ID2D1Factory>,
    tf_title: Option<IDWriteTextFormat>,
    last_u: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThumbHoverAction {
    KeepStable,
    SwitchOrOpen,
    HideNow,
    ExpireGrace,
}

/// Computes the narrow cursor-travel corridor between a hovered dock slot and its DWM thumbnail
/// popup. Crucially, this corridor NEVER swallows sibling app icons inside the dock bar so sliding
/// horizontally from App A to App B always triggers an immediate preview switch.
fn compute_thumb_bridge_rect(
    anchor_screen: RECT,
    popup_rect: RECT,
    edge: MacDockEdge,
) -> RECT {
    match edge {
        MacDockEdge::Bottom => {
            let top = popup_rect.bottom - 2;
            let bottom = (anchor_screen.top + 4).max(top);
            RECT {
                left: anchor_screen.left.min(popup_rect.left) - 4,
                top,
                right: anchor_screen.right.max(popup_rect.right) + 4,
                bottom,
            }
        }
        MacDockEdge::Top => {
            let top = anchor_screen.bottom - 4;
            let bottom = (popup_rect.top + 2).max(top);
            RECT {
                left: anchor_screen.left.min(popup_rect.left) - 4,
                top,
                right: anchor_screen.right.max(popup_rect.right) + 4,
                bottom,
            }
        }
        MacDockEdge::Left => {
            let left = anchor_screen.right - 4;
            let right = (popup_rect.left + 2).max(left);
            RECT {
                left,
                top: anchor_screen.top.min(popup_rect.top) - 4,
                right,
                bottom: anchor_screen.bottom.max(popup_rect.bottom) + 4,
            }
        }
        MacDockEdge::Right => {
            let left = popup_rect.right - 2;
            let right = (anchor_screen.left + 4).max(left);
            RECT {
                left,
                top: anchor_screen.top.min(popup_rect.top) - 4,
                right,
                bottom: anchor_screen.bottom.max(popup_rect.bottom) + 4,
            }
        }
    }
}

/// Resolves the live thumbnail hover state transition.
/// Checks `in_thumb` first, then `in_band` BEFORE `in_bridge`, so moving the pointer directly from
/// one running app icon to an adjacent app icon on the dock immediately switches DWM thumbnails
/// without locking onto the previous app's preview.
fn decide_thumb_hover_action(
    in_thumb: bool,
    in_band: bool,
    in_bridge: bool,
    has_preview_target: bool,
    has_hovered_slot: bool,
) -> ThumbHoverAction {
    if in_thumb {
        ThumbHoverAction::KeepStable
    } else if in_band {
        if has_preview_target {
            ThumbHoverAction::SwitchOrOpen
        } else if in_bridge && !has_hovered_slot {
            ThumbHoverAction::KeepStable
        } else {
            ThumbHoverAction::HideNow
        }
    } else if in_bridge {
        ThumbHoverAction::KeepStable
    } else {
        ThumbHoverAction::ExpireGrace
    }
}

impl DockThumbPopup {
    fn new(hinst: HINSTANCE) -> Self {
        Self {
            hinst,
            hwnd: HWND::default(),
            visible: false,
            slot_key: String::new(),
            popup_rect: RECT::default(),
            bridge_rect: RECT::default(),
            cards: Vec::new(),
            icon_cache: HashMap::new(),
            hovered_card: None,
            hovered_close: None,
            pressed_card: None,
            pressed_close: None,
            tracking_leave: false,
            surface: DibSurface::new(),
            dc_rt: None,
            d2d: None,
            tf_title: None,
            last_u: 1.0,
        }
    }

    fn ensure_window(&mut self) -> bool {
        if !self.hwnd.0.is_null() && unsafe { IsWindow(Some(self.hwnd)).as_bool() } {
            return true;
        }
        unsafe {
            let Ok(hw) = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                MAC_DOCK_THUMB_CLASS,
                w!("AutumnDockThumbs"),
                WS_POPUP,
                0,
                0,
                200,
                140,
                None,
                None,
                Some(self.hinst),
                None,
            ) else {
                return false;
            };
            if hw.0.is_null() {
                return false;
            }
            self.hwnd = hw;
            self.visible = false;
            true
        }
    }

    fn ensure_graphics(&mut self, d2d_shared: Option<&ID2D1Factory>, dw_shared: Option<&IDWriteFactory>) -> bool {
        if self.d2d.is_none() {
            if let Some(f) = d2d_shared {
                self.d2d = Some(f.clone());
            } else {
                self.d2d = unsafe {
                    D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()
                };
            }
        }
        if self.tf_title.is_none() {
            if let Some(dw) = dw_shared {
                unsafe {
                    if let Ok(tf) = dw.CreateTextFormat(
                        w!("Segoe UI Variable Text"),
                        None,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        11.5,
                        w!("en-US"),
                    ) {
                        let _ = tf.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                        let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                        self.tf_title = Some(tf);
                    }
                }
            }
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
                self.dc_rt = unsafe { d2d.CreateDCRenderTarget(&props).ok() };
            }
        }
        self.d2d.is_some() && self.dc_rt.is_some()
    }

    fn unregister_thumbs(&mut self) {
        unsafe {
            for c in &mut self.cards {
                if c.thumb_id != 0 {
                    let _ = DwmUnregisterThumbnail(c.thumb_id);
                    c.thumb_id = 0;
                }
            }
        }
    }

    fn hide(&mut self) {
        self.unregister_thumbs();
        self.cards.clear();
        self.slot_key.clear();
        self.hovered_card = None;
        self.hovered_close = None;
        self.pressed_card = None;
        self.pressed_close = None;
        self.tracking_leave = false;
        if self.visible && !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        self.visible = false;
    }

    fn destroy(&mut self) {
        self.hide();
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
        self.icon_cache.clear();
        if let Some(ref rt) = self.dc_rt {
            crate::realistic_pbr::evict_rt(rt);
            crate::dock_themes::evict_luxury_hud_rt(rt);
        }
        self.dc_rt = None;
        self.tf_title = None;
        self.d2d = None;
        self.surface.release();
    }

    fn contains_point(&self, pt: POINT) -> bool {
        if !self.visible {
            return false;
        }
        pt.x >= self.popup_rect.left
            && pt.x <= self.popup_rect.right
            && pt.y >= self.popup_rect.top
            && pt.y <= self.popup_rect.bottom
    }

    fn in_bridge(&self, pt: POINT) -> bool {
        if !self.visible {
            return false;
        }
        pt.x >= self.bridge_rect.left
            && pt.x <= self.bridge_rect.right
            && pt.y >= self.bridge_rect.top
            && pt.y <= self.bridge_rect.bottom
    }

    #[allow(clippy::too_many_arguments)]
    fn show_for_slot(
        &mut self,
        slot_key: &str,
        windows: &[WinEntry],
        anchor_screen: RECT,
        shelf_screen: RECT,
        edge: MacDockEdge,
        mon_rect: RECT,
        theme: TaskbarTheme,
        u: f32,
    ) {
        if windows.is_empty() || !self.ensure_window() {
            self.hide();
            return;
        }
        let max_cards = windows.len().min(5);
        // Reuse existing live thumbnails if slot + windows + titles didn't change
        let same_set = self.visible
            && self.slot_key == slot_key
            && self.cards.len() == max_cards
            && (self.last_u - u).abs() < 0.01
            && self.cards.iter().zip(windows.iter().take(max_cards)).all(|(c, w)| {
                c.win_hwnd == w.hwnd && c.title == w.title && c.is_iconic == w.is_iconic
            });
        if same_set {
            // Keep bridge corridor synced smoothly in case dock slid
            self.bridge_rect = compute_thumb_bridge_rect(anchor_screen, self.popup_rect, edge);
            return;
        }

        self.unregister_thumbs();
        self.cards.clear();
        self.slot_key = slot_key.to_string();
        self.hovered_card = None;
        self.hovered_close = None;
        self.last_u = u;

        let is_vertical = matches!(edge, MacDockEdge::Left | MacDockEdge::Right);
        let mon_w = (mon_rect.right - mon_rect.left) as f32;
        let mon_h = (mon_rect.bottom - mon_rect.top) as f32;
        let pad = (8.0 * u).round();
        let gap = (8.0 * u).round();

        let (card_w, card_h, pw, ph) = if is_vertical {
            let max_h = (mon_h - 32.0 * u).max(150.0);
            let ch = ((max_h - pad * 2.0 - gap * (max_cards as f32 - 1.0)) / max_cards as f32)
                .clamp(92.0 * u, 134.0 * u)
                .round();
            let cw = (196.0 * u).round();
            (
                cw,
                ch,
                (cw + pad * 2.0).round() as i32,
                (ch * max_cards as f32 + gap * (max_cards as f32 - 1.0) + pad * 2.0).round() as i32,
            )
        } else {
            let max_w = (mon_w - 32.0 * u).max(200.0);
            let cw = ((max_w - pad * 2.0 - gap * (max_cards as f32 - 1.0)) / max_cards as f32)
                .clamp(136.0 * u, 202.0 * u)
                .round();
            let ch = (cw * 0.72).clamp(112.0 * u, 144.0 * u).round();
            (
                cw,
                ch,
                (cw * max_cards as f32 + gap * (max_cards as f32 - 1.0) + pad * 2.0).round() as i32,
                (ch + pad * 2.0).round() as i32,
            )
        };

        let anchor_cx = (anchor_screen.left + anchor_screen.right) / 2;
        let anchor_cy = (anchor_screen.top + anchor_screen.bottom) / 2;
        let margin = (8.0 * u).round() as i32;
        let (mut px, mut py) = match edge {
            MacDockEdge::Bottom => (anchor_cx - pw / 2, shelf_screen.top - ph - margin),
            MacDockEdge::Top => (anchor_cx - pw / 2, shelf_screen.bottom + margin),
            MacDockEdge::Left => (shelf_screen.right + margin, anchor_cy - ph / 2),
            MacDockEdge::Right => (shelf_screen.left - pw - margin, anchor_cy - ph / 2),
        };
        px = px.clamp(mon_rect.left + 6, (mon_rect.right - pw - 6).max(mon_rect.left + 6));
        py = py.clamp(mon_rect.top + 6, (mon_rect.bottom - ph - 6).max(mon_rect.top + 6));

        self.popup_rect = RECT {
            left: px,
            top: py,
            right: px + pw,
            bottom: py + ph,
        };
        self.bridge_rect = compute_thumb_bridge_rect(anchor_screen, self.popup_rect, edge);

        let spec = dock_spec(theme);
        unsafe {
            let corner_pref = match spec.shape {
                DockShelfShape::Chamfer | DockShelfShape::Tile => DWMWCP_DONOTROUND,
                _ => DWMWCP_ROUND,
            };
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner_pref as *const _) as *const _,
                size_of::<windows::Win32::Graphics::Dwm::DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                px,
                py,
                pw,
                ph,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.visible = true;

        let hdr_h = (26.0 * u).round();
        let card_pad = (6.0 * u).round();
        for (i, w) in windows.iter().take(max_cards).enumerate() {
            let (cx0, cy0) = if is_vertical {
                (pad, pad + i as f32 * (card_h + gap))
            } else {
                (pad + i as f32 * (card_w + gap), pad)
            };
            let card_rect = D2D_RECT_F {
                left: cx0,
                top: cy0,
                right: cx0 + card_w,
                bottom: cy0 + card_h,
            };
            let close_sz = (18.0 * u).round();
            let close_rect = D2D_RECT_F {
                left: card_rect.right - close_sz - 5.0 * u,
                top: card_rect.top + (hdr_h - close_sz) * 0.5,
                right: card_rect.right - 5.0 * u,
                bottom: card_rect.top + (hdr_h - close_sz) * 0.5 + close_sz,
            };
            let thumb_rect = D2D_RECT_F {
                left: card_rect.left + card_pad,
                top: card_rect.top + hdr_h + 2.0 * u,
                right: card_rect.right - card_pad,
                bottom: card_rect.bottom - card_pad,
            };

            let mut thumb_id = 0isize;
            unsafe {
                if let Ok(tid) = DwmRegisterThumbnail(self.hwnd, w.hwnd) {
                    let tw_box = (thumb_rect.right - thumb_rect.left).max(16.0);
                    let th_box = (thumb_rect.bottom - thumb_rect.top).max(16.0);
                    let (sw, sh) = match DwmQueryThumbnailSourceSize(tid) {
                        Ok(sz) if sz.cx > 0 && sz.cy > 0 => (sz.cx as f32, sz.cy as f32),
                        _ => (tw_box, th_box),
                    };
                    let scale = (tw_box / sw).min(th_box / sh);
                    let rw = (sw * scale).max(12.0);
                    let rh = (sh * scale).max(12.0);
                    let dx = thumb_rect.left + (tw_box - rw) * 0.5;
                    let dy = thumb_rect.top + (th_box - rh) * 0.5;
                    let props = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_RECTDESTINATION
                            | DWM_TNP_VISIBLE
                            | DWM_TNP_OPACITY
                            | DWM_TNP_SOURCECLIENTAREAONLY,
                        rcDestination: RECT {
                            left: dx.round() as i32,
                            top: dy.round() as i32,
                            right: (dx + rw).round() as i32,
                            bottom: (dy + rh).round() as i32,
                        },
                        rcSource: RECT::default(),
                        opacity: 255,
                        fVisible: BOOL(1),
                        fSourceClientAreaOnly: BOOL(0),
                    };
                    if DwmUpdateThumbnailProperties(tid, &props).is_ok() {
                        thumb_id = tid;
                    } else {
                        let _ = DwmUnregisterThumbnail(tid);
                    }
                }
            }

            self.cards.push(ThumbCard {
                win_hwnd: w.hwnd,
                title: w.title.clone(),
                exe_path: w.exe_path.clone(),
                aumid: w.aumid.clone(),
                icon_hwnd: w.icon_hwnd,
                is_iconic: w.is_iconic,
                card_rect,
                thumb_rect,
                close_rect,
                thumb_id,
            });
        }
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn hit_test_client(&self, lx: f32, ly: f32) -> (Option<usize>, Option<usize>) {
        let slop = 5.0 * self.last_u.max(1.0);
        for (i, c) in self.cards.iter().enumerate() {
            if lx >= c.close_rect.left - slop
                && lx <= c.close_rect.right + slop
                && ly >= c.close_rect.top - slop
                && ly <= c.close_rect.bottom + slop
            {
                return (Some(i), Some(i));
            }
            if lx >= c.card_rect.left
                && lx <= c.card_rect.right
                && ly >= c.card_rect.top
                && ly <= c.card_rect.bottom
            {
                return (Some(i), None);
            }
        }
        (None, None)
    }

    unsafe fn paint(
        &mut self,
        d2d_shared: Option<&ID2D1Factory>,
        dw_shared: Option<&IDWriteFactory>,
        wic_shared: Option<&IWICImagingFactory>,
        cfg: &AppConfig,
        pal: &ThemePalette,
    ) {
        if self.hwnd.0.is_null() {
            return;
        }
        let mut ps = PAINTSTRUCT::default();
        let hdc_win = BeginPaint(self.hwnd, &mut ps);
        if hdc_win.0.is_null() {
            return;
        }
        let cw = (self.popup_rect.right - self.popup_rect.left).max(16);
        let ch = (self.popup_rect.bottom - self.popup_rect.top).max(16);
        let u = self.last_u;
        let mut paint_ok = true;
        if self.ensure_graphics(d2d_shared, dw_shared) && self.surface.ensure_size(cw, ch) {
            if let Some(ref rt) = self.dc_rt {
                // Resolve per-card bitmaps on THIS popup's own dc_rt to prevent D2D cross-domain errors
                if self.icon_cache.len() > 48 {
                    self.icon_cache.clear();
                }
                let card_bmps: Vec<Option<ID2D1Bitmap>> = self
                    .cards
                    .iter()
                    .map(|c| {
                        let key = c.win_hwnd.0 as isize;
                        if let Some(cached) = self.icon_cache.get(&key) {
                            return cached.clone();
                        }
                        let b = if let Some(wic) = wic_shared {
                            let w_tmp = WinEntry {
                                hwnd: c.win_hwnd,
                                title: c.title.clone(),
                                exe_path: c.exe_path.clone(),
                                aumid: c.aumid.clone(),
                                icon_hwnd: c.icon_hwnd,
                                is_iconic: c.is_iconic,
                            };
                            load_window_bitmap(wic, rt, &w_tmp).or_else(|| {
                                if !c.aumid.is_empty() {
                                    load_app_bitmap_for_path(
                                        wic,
                                        rt,
                                        &format!("shell:AppsFolder\\{}", c.aumid),
                                        false,
                                    )
                                } else if !c.exe_path.is_empty() {
                                    load_app_bitmap_for_path(wic, rt, &c.exe_path, false)
                                } else {
                                    None
                                }
                            })
                        } else {
                            None
                        };
                        if b.is_some() {
                            self.icon_cache.insert(key, b.clone());
                        }
                        b
                    })
                    .collect();

                let rc = RECT {
                    left: 0,
                    top: 0,
                    right: cw,
                    bottom: ch,
                };
                if rt.BindDC(self.surface.mem_dc, &rc).is_ok() {
                    let spec = dock_spec(cfg.tb_theme);
                    rt.BeginDraw();
                    rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    rt.Clear(Some(&dt_rgba(spec.bg_bot.0, spec.bg_bot.1, spec.bg_bot.2, 1.0)));

                    if let Ok(br) = rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None) {
                        let full_r = D2D_RECT_F {
                            left: 0.5,
                            top: 0.5,
                            right: cw as f32 - 0.5,
                            bottom: ch as f32 - 0.5,
                        };
                        br.SetColor(&dt_rgba(spec.bg_mid.0, spec.bg_mid.1, spec.bg_mid.2, 0.98));
                        rt.FillRectangle(&full_r, &br);
                        br.SetColor(&dt_rgba(
                            spec.rim_outer.0,
                            spec.rim_outer.1,
                            spec.rim_outer.2,
                            0.85,
                        ));
                        rt.DrawRectangle(&full_r, &br, 1.3 * u, None);

                        let hdr_h = (26.0 * u).round();
                        for (i, c) in self.cards.iter().enumerate() {
                            let is_hov = self.hovered_card == Some(i);
                            let is_close_hov = self.hovered_close == Some(i);
                            let card_rad = match spec.shape {
                                DockShelfShape::Chamfer | DockShelfShape::Tile => 4.0 * u,
                                _ => 8.0 * u,
                            };
                            let c_rr = D2D1_ROUNDED_RECT {
                                rect: c.card_rect,
                                radiusX: card_rad,
                                radiusY: card_rad,
                            };
                            br.SetColor(&dt_rgba(
                                spec.bg_top.0,
                                spec.bg_top.1,
                                spec.bg_top.2,
                                if is_hov { 0.96 } else { 0.72 },
                            ));
                            rt.FillRoundedRectangle(&c_rr, &br);
                            br.SetColor(&dt_rgba(
                                spec.rim_outer.0,
                                spec.rim_outer.1,
                                spec.rim_outer.2,
                                if is_hov { 0.92 } else { 0.36 },
                            ));
                            rt.DrawRoundedRectangle(&c_rr, &br, if is_hov { 1.3 * u } else { 1.0 * u }, None);

                            let ico_sz = 14.0 * u;
                            let ico_r = D2D_RECT_F {
                                left: c.card_rect.left + 6.0 * u,
                                top: c.card_rect.top + (hdr_h - ico_sz) * 0.5,
                                right: c.card_rect.left + 6.0 * u + ico_sz,
                                bottom: c.card_rect.top + (hdr_h - ico_sz) * 0.5 + ico_sz,
                            };
                            if let Some(Some(ref bmp)) = card_bmps.get(i) {
                                rt.DrawBitmap(
                                    bmp,
                                    Some(&ico_r),
                                    1.0,
                                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                    None,
                                );
                            }

                            if let Some(ref tft) = self.tf_title {
                                br.SetColor(&rgba(
                                    pal.text_primary.0,
                                    pal.text_primary.1,
                                    pal.text_primary.2,
                                    0.95,
                                ));
                                let tr = D2D_RECT_F {
                                    left: ico_r.right + 5.0 * u,
                                    top: c.card_rect.top + 1.0 * u,
                                    right: c.close_rect.left - 4.0 * u,
                                    bottom: c.card_rect.top + hdr_h,
                                };
                                let title_txt = if c.is_iconic {
                                    format!("{} (Min)", c.title)
                                } else {
                                    c.title.clone()
                                };
                                let wt = to_wide(&truncate_title(&title_txt, 22));
                                let len = wt.len().saturating_sub(1);
                                rt.DrawText(
                                    &wt[..len],
                                    tft,
                                    &tr,
                                    &br,
                                    windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                                );
                            }

                            if is_close_hov {
                                br.SetColor(&rgba(222, 60, 62, 0.90));
                                let xrr = D2D1_ROUNDED_RECT {
                                    rect: c.close_rect,
                                    radiusX: 4.0 * u,
                                    radiusY: 4.0 * u,
                                };
                                rt.FillRoundedRectangle(&xrr, &br);
                            }
                            let x_pad = 5.0 * u;
                            br.SetColor(&if is_close_hov {
                                rgba(255, 255, 255, 0.98)
                            } else {
                                rgba(pal.text_muted.0, pal.text_muted.1, pal.text_muted.2, 0.85)
                            });
                            rt.DrawLine(
                                Vector2 { X: c.close_rect.left + x_pad, Y: c.close_rect.top + x_pad },
                                Vector2 { X: c.close_rect.right - x_pad, Y: c.close_rect.bottom - x_pad },
                                &br,
                                1.35 * u,
                                None,
                            );
                            rt.DrawLine(
                                Vector2 { X: c.close_rect.right - x_pad, Y: c.close_rect.top + x_pad },
                                Vector2 { X: c.close_rect.left + x_pad, Y: c.close_rect.bottom - x_pad },
                                &br,
                                1.35 * u,
                                None,
                            );

                            let matte_col = if spec.light_mode_paper {
                                rgba(226, 220, 206, 0.95)
                            } else {
                                dt_rgba(spec.bg_bot.0, spec.bg_bot.1, spec.bg_bot.2, 0.96)
                            };
                            br.SetColor(&matte_col);
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: c.thumb_rect,
                                    radiusX: 4.0 * u,
                                    radiusY: 4.0 * u,
                                },
                                &br,
                            );
                            if c.thumb_id == 0 {
                                if let Some(Some(ref bmp)) = card_bmps.get(i) {
                                    let f_sz = 38.0 * u;
                                    let cx = (c.thumb_rect.left + c.thumb_rect.right) * 0.5;
                                    let cy = (c.thumb_rect.top + c.thumb_rect.bottom) * 0.5;
                                    let f_r = D2D_RECT_F {
                                        left: cx - f_sz * 0.5,
                                        top: cy - f_sz * 0.5,
                                        right: cx + f_sz * 0.5,
                                        bottom: cy + f_sz * 0.5,
                                    };
                                    rt.DrawBitmap(
                                        bmp,
                                        Some(&f_r),
                                        0.92,
                                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                        None,
                                    );
                                }
                            }
                        }
                    }
                    if rt.EndDraw(None, None).is_err() {
                        paint_ok = false;
                    }
                }
            }
            if paint_ok {
                let _ = BitBlt(hdc_win, 0, 0, cw, ch, Some(self.surface.mem_dc), 0, 0, SRCCOPY);
            } else {
                if let Some(ref rt) = self.dc_rt {
                    crate::realistic_pbr::evict_rt(rt);
                    crate::dock_themes::evict_luxury_hud_rt(rt);
                }
                self.dc_rt = None;
                self.icon_cache.clear();
            }
        }
        let _ = EndPaint(self.hwnd, &ps);
    }
}

struct DockMonitorPane {
    is_primary: bool,
    mon_rect: RECT,
    hwnd: HWND,
    surface: DibSurface,
    dpi_u: f32,
    last_dock_span: f32,
    last_eff_shelf_cross: f32,
    last_canvas_span: i32,
    last_win_rect: RECT,
    canvas_rect: RECT,
    shelf_rect: RECT,
    layout: Vec<DockLayoutSlot>,
    island_rects_local: Vec<D2D_RECT_F>,
    island_rects_screen: Vec<RECT>,
    unified_tray_rect_local: Option<D2D_RECT_F>,
    hud_wing_local: Option<(D2D_RECT_F, String, String)>,
    backdrop_key: String,
    backdrop_mtime: u64,
    backdrop_size: (u32, u32),
    backdrop_checked_at: Option<Instant>,
    backdrop_bmp: Option<ID2D1Bitmap>,
    liquid_backdrop: LiquidBackdropWindow,
    // Paired Clean & Minimal macOS / Windhawk Status Menu Bar for this monitor
    top_hwnd: HWND,
    top_surface: DibSurface,
    top_backdrop: LiquidBackdropWindow,
    top_win_rect: RECT,
    top_last_win_rect: RECT,
    top_bar_local: D2D_RECT_F,
    top_slots: Vec<CleanTopBarSlot>,
    top_hovered: Option<CleanTopBarItem>,
    top_pressed: Option<CleanTopBarItem>,
    top_tracking_leave: bool,
    top_shown: bool,
    top_dirty: bool,
    top_last_sig: u64,
    cur_scales: HashMap<String, f32>,
    slot_expands: HashMap<String, f32>,
    hover_mix: f32,
    slide_t: f32,
    cursor_axis_norm: f32,
    click_ripple_axis: f32,
    click_ripple_t: f32,
    dock_inited: bool,
    hovered_idx: Option<usize>,
    pressed_idx: Option<usize>,
    cursor_in_dock: bool,
    tracking_leave: bool,
    last_inside_time: Option<Instant>,
    hover_entered_at: Option<Instant>,
    tooltip_shown_after_dwell: bool,
    dirty_paint: bool,
    motion_active: bool,
    window_shown: bool,
    last_hover_mouse_pt: POINT,
    smooth_cursor_rest: Option<f32>,
}

/// Picks the visually topmost dock slot at client coordinates `(lx, ly)`.
///
/// Mirrors the icon draw order (`draw_order` in `paint_pane`): when a magnified icon
/// (e.g. 200%–250% hover zoom) overlaps neighboring slots to its left or right, clicking
/// its left/right side MUST resolve to the front-most magnified icon rather than whichever
/// adjacent neighbor appears earlier in linear `0..N` order.
fn pick_topmost_dock_slot_hit(
    layout: &[DockLayoutSlot],
    hovered_idx: Option<usize>,
    lx: f32,
    ly: f32,
) -> Option<usize> {
    let mut best: Option<(usize, (u8, i32, i64))> = None;
    for (idx, item) in layout.iter().enumerate() {
        if item.is_divider || item.is_spacer {
            continue;
        }
        if lx < item.hit_rect.left
            || lx > item.hit_rect.right
            || ly < item.hit_rect.top
            || ly > item.hit_rect.bottom
        {
            continue;
        }
        let half = item.icon_size * 0.52;
        let in_visual_icon = lx >= item.center_x - half
            && lx <= item.center_x + half
            && ly >= item.center_y - half
            && ly <= item.center_y + half;
        let hov_tier = if hovered_idx == Some(item.slot_idx) {
            if in_visual_icon { 2u8 } else { 1u8 }
        } else {
            0u8
        };
        let sz_key = (item.icon_size * 100.0).round() as i32;
        let dx = lx - item.center_x;
        let dy = ly - item.center_y;
        let neg_dist_sq = -((dx * dx + dy * dy) * 100.0).round() as i64;
        let rank = (hov_tier, sz_key, neg_dist_sq);
        match best {
            None => best = Some((idx, rank)),
            Some((_, prev_rank)) if rank > prev_rank => best = Some((idx, rank)),
            _ => {}
        }
    }
    best.map(|(idx, _)| idx)
}

impl DockMonitorPane {
    fn new(mon_rect: RECT, is_primary: bool) -> Self {
        Self {
            is_primary,
            mon_rect,
            hwnd: HWND::default(),
            surface: DibSurface::new(),
            dpi_u: 1.0,
            last_dock_span: 320.0,
            last_eff_shelf_cross: 0.0,
            last_canvas_span: 0,
            last_win_rect: RECT::default(),
            canvas_rect: RECT::default(),
            shelf_rect: RECT::default(),
            layout: Vec::new(),
            island_rects_local: Vec::new(),
            island_rects_screen: Vec::new(),
            unified_tray_rect_local: None,
            hud_wing_local: None,
            backdrop_key: String::new(),
            backdrop_mtime: 0,
            backdrop_size: (0, 0),
            backdrop_checked_at: None,
            backdrop_bmp: None,
            liquid_backdrop: LiquidBackdropWindow::new(),
            top_hwnd: HWND::default(),
            top_surface: DibSurface::new(),
            top_backdrop: LiquidBackdropWindow::new(),
            top_win_rect: RECT::default(),
            top_last_win_rect: RECT::default(),
            top_bar_local: D2D_RECT_F::default(),
            top_slots: Vec::new(),
            top_hovered: None,
            top_pressed: None,
            top_tracking_leave: false,
            top_shown: false,
            top_dirty: true,
            top_last_sig: 0,
            cur_scales: HashMap::new(),
            slot_expands: HashMap::new(),
            hover_mix: 0.0,
            slide_t: 1.0,
            cursor_axis_norm: 0.5,
            click_ripple_axis: 0.5,
            click_ripple_t: 1.0,
            dock_inited: false,
            hovered_idx: None,
            pressed_idx: None,
            cursor_in_dock: false,
            tracking_leave: false,
            last_inside_time: None,
            hover_entered_at: None,
            tooltip_shown_after_dwell: false,
            dirty_paint: true,
            motion_active: false,
            window_shown: false,
            last_hover_mouse_pt: POINT { x: i32::MIN, y: i32::MIN },
            smooth_cursor_rest: None,
        }
    }

    fn ensure_window(&mut self, hinst: HINSTANCE, register_shell_hook: bool) -> bool {
        if !self.hwnd.0.is_null() && unsafe { IsWindow(Some(self.hwnd)).as_bool() } {
            if register_shell_hook {
                unsafe {
                    let _ = RegisterShellHookWindow(self.hwnd);
                }
            }
            return true;
        }
        unsafe {
            let Ok(hw) = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                MAC_DOCK_WND_CLASS,
                w!("AutumnMacDock"),
                WS_POPUP,
                self.mon_rect.left,
                self.mon_rect.top,
                64,
                64,
                None,
                None,
                Some(hinst),
                None,
            ) else {
                return false;
            };
            if hw.0.is_null() {
                return false;
            }
            if register_shell_hook {
                let _ = RegisterShellHookWindow(hw);
            }
            DragAcceptFiles(hw, true);
            self.hwnd = hw;
            self.window_shown = false;
            self.dock_inited = false;
            true
        }
    }

    fn update_dpi(&mut self) {
        unsafe {
            let dpi = if !self.hwnd.0.is_null() {
                GetDpiForWindow(self.hwnd).max(96) as f32
            } else {
                96.0
            };
            self.dpi_u = (dpi / 96.0).clamp(1.0, 2.5);
        }
    }

    fn ensure_top_window(&mut self, hinst: HINSTANCE) -> bool {
        if !self.top_hwnd.0.is_null() && unsafe { IsWindow(Some(self.top_hwnd)).as_bool() } {
            return true;
        }
        unsafe {
            let Ok(hw) = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                MAC_DOCK_WND_CLASS,
                w!("AutumnCleanTopBar"),
                WS_POPUP,
                self.mon_rect.left,
                self.mon_rect.top,
                64,
                32,
                None,
                None,
                Some(hinst),
                None,
            ) else {
                return false;
            };
            if hw.0.is_null() {
                return false;
            }
            self.top_hwnd = hw;
            self.top_shown = false;
            self.top_dirty = true;
            true
        }
    }

    fn hide_top_bar(&mut self) {
        self.top_backdrop.hide();
        if self.top_shown && !self.top_hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.top_hwnd, SW_HIDE);
            }
        }
        self.top_shown = false;
        self.top_last_win_rect = RECT::default();
        self.top_hovered = None;
        self.top_pressed = None;
        self.top_tracking_leave = false;
    }

    fn hit_top_bar_item(&self, lx: f32, ly: f32) -> Option<CleanTopBarItem> {
        for slot in &self.top_slots {
            if lx >= slot.rect.left
                && lx <= slot.rect.right
                && ly >= slot.rect.top
                && ly <= slot.rect.bottom
            {
                return Some(slot.item);
            }
        }
        None
    }

    fn destroy(&mut self, deregister_shell: bool) {
        self.liquid_backdrop.destroy();
        self.top_backdrop.destroy();
        if !self.top_hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.top_hwnd);
            }
            self.top_hwnd = HWND::default();
        }
        self.top_surface.release();
        self.top_slots.clear();
        self.top_shown = false;
        self.top_hovered = None;
        self.top_pressed = None;
        if !self.hwnd.0.is_null() {
            unsafe {
                if deregister_shell {
                    let _ = DeregisterShellHookWindow(self.hwnd);
                }
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
        self.window_shown = false;
        self.last_canvas_span = 0;
        self.last_win_rect = RECT::default();
        self.surface.release();
        self.layout.clear();
        self.island_rects_local.clear();
        self.island_rects_screen.clear();
        self.unified_tray_rect_local = None;
        self.hud_wing_local = None;
        self.backdrop_bmp = None;
        self.backdrop_key.clear();
        self.backdrop_checked_at = None;
        self.cur_scales.clear();
        self.slot_expands.clear();
        self.last_inside_time = None;
        self.hover_entered_at = None;
        self.tooltip_shown_after_dwell = false;
        self.hovered_idx = None;
        self.pressed_idx = None;
        self.cursor_in_dock = false;
        self.tracking_leave = false;
        self.hover_mix = 0.0;
    }

    fn hit_slot_at_client(&self, lx: f32, ly: f32) -> Option<usize> {
        pick_topmost_dock_slot_hit(&self.layout, self.hovered_idx, lx, ly)
    }

    fn is_point_in_dock_band(
        &self,
        pt: POINT,
        edge: MacDockEdge,
        layout: DockLayoutKind,
        hud_wing_h: f32,
        u: f32,
    ) -> bool {
        if self.shelf_rect.right <= self.shelf_rect.left
            || self.shelf_rect.bottom <= self.shelf_rect.top
        {
            return false;
        }
        // When already hovered inside the dock, any point over a lifted/magnified icon's live
        // hit_rect MUST stay inside the hover band (even at 200-250% magnification) so
        // WM_MOUSEMOVE (HTCLIENT) and is_point_in_dock_band NEVER fight and cause hover jitter!
        if self.cursor_in_dock {
            let lx = (pt.x - self.canvas_rect.left) as f32;
            let ly = (pt.y - self.canvas_rect.top) as f32;
            let hit_pad = 4.0 * u;
            for item in &self.layout {
                if !item.is_divider
                    && !item.is_spacer
                    && lx >= item.hit_rect.left - hit_pad
                    && lx <= item.hit_rect.right + hit_pad
                    && ly >= item.hit_rect.top - hit_pad
                    && ly <= item.hit_rect.bottom + hit_pad
                {
                    return true;
                }
            }
        }
        let slack = (8.0 * u).round() as i32;
        // Dynamically cover actual active magnified icon protrusion while hovered, while keeping
        // hover entry strictly tight (2px) so clicking app status bars never triggers premature hover!
        let active_protrusion = if self.cursor_in_dock {
            let mut max_p = 0.0f32;
            for item in &self.layout {
                if item.is_divider || item.is_spacer {
                    continue;
                }
                let p = match edge {
                    MacDockEdge::Bottom => {
                        self.shelf_rect.top as f32 - (self.canvas_rect.top as f32 + item.hit_rect.top)
                    }
                    MacDockEdge::Top => {
                        (self.canvas_rect.top as f32 + item.hit_rect.bottom) - self.shelf_rect.bottom as f32
                    }
                    MacDockEdge::Left => {
                        (self.canvas_rect.left as f32 + item.hit_rect.right) - self.shelf_rect.right as f32
                    }
                    MacDockEdge::Right => {
                        self.shelf_rect.left as f32 - (self.canvas_rect.left as f32 + item.hit_rect.left)
                    }
                };
                if p > max_p {
                    max_p = p;
                }
            }
            max_p.clamp(0.0, 220.0 * u)
        } else {
            0.0
        };
        let top_pad = (hud_wing_h
            + if self.cursor_in_dock {
                let base_pad = match layout {
                    DockLayoutKind::FishEyeShelf => 18.0 * u,
                    DockLayoutKind::MultiIslandBar | DockLayoutKind::IndependentOrbs => 16.0 * u,
                    _ => 8.0 * u,
                };
                base_pad.max(active_protrusion + 8.0 * u)
            } else {
                2.0 * u
            })
            .round() as i32;
        // Vertical docks sit directly beside app scrollbars and window edges, so keep their
        // entry hover band strictly tight (<=2px) while covering magnified icons once hovered.
        let v_slack = (2.0 * u).round().max(2.0) as i32;
        let v_pad = if self.cursor_in_dock {
            (2.0 * u).max(active_protrusion + 6.0 * u).round() as i32
        } else {
            (2.0 * u).round().max(2.0) as i32
        };
        if layout == DockLayoutKind::MultiIslandBar && self.island_rects_screen.len() >= 2 {
            return self.island_rects_screen.iter().any(|r| match edge {
                MacDockEdge::Bottom => {
                    pt.x >= r.left - slack
                        && pt.x <= r.right + slack
                        && pt.y >= r.top - top_pad
                        && pt.y <= self.mon_rect.bottom
                }
                MacDockEdge::Top => {
                    pt.x >= r.left - slack
                        && pt.x <= r.right + slack
                        && pt.y >= self.mon_rect.top
                        && pt.y <= r.bottom + top_pad
                }
                MacDockEdge::Left => {
                    pt.y >= r.top - v_slack
                        && pt.y <= r.bottom + v_slack
                        && pt.x >= self.mon_rect.left
                        && pt.x <= r.right + v_pad
                }
                MacDockEdge::Right => {
                    pt.y >= r.top - v_slack
                        && pt.y <= r.bottom + v_slack
                        && pt.x >= r.left - v_pad
                        && pt.x <= self.mon_rect.right
                }
            });
        }
        match edge {
            MacDockEdge::Bottom => {
                pt.x >= self.shelf_rect.left - slack
                    && pt.x <= self.shelf_rect.right + slack
                    && pt.y >= self.shelf_rect.top - top_pad
                    && pt.y <= self.mon_rect.bottom
            }
            MacDockEdge::Top => {
                pt.x >= self.shelf_rect.left - slack
                    && pt.x <= self.shelf_rect.right + slack
                    && pt.y >= self.mon_rect.top
                    && pt.y <= self.shelf_rect.bottom + top_pad
            }
            MacDockEdge::Left => {
                pt.y >= self.shelf_rect.top - v_slack
                    && pt.y <= self.shelf_rect.bottom + v_slack
                    && pt.x >= self.mon_rect.left
                    && pt.x <= self.shelf_rect.right + v_pad
            }
            MacDockEdge::Right => {
                pt.y >= self.shelf_rect.top - v_slack
                    && pt.y <= self.shelf_rect.bottom + v_slack
                    && pt.x >= self.shelf_rect.left - v_pad
                    && pt.x <= self.mon_rect.right
            }
        }
    }
}

struct DockIconReq {
    cache_key: String,
    custom_icon_path: String,
    app_name: String,
    app_path: String,
    target_exe: String,
    exe_path: String,
    aumid: String,
    hwnd_raw: isize,
    icon_hwnd_raw: isize,
    is_pinned: bool,
}

struct DockIconDecoded {
    cache_key: String,
    pbgra: Option<(u32, u32, Vec<u8>)>,
}

struct DockIconWorker {
    req_tx: mpsc::Sender<DockIconReq>,
    res_rx: mpsc::Receiver<DockIconDecoded>,
}

impl DockIconWorker {
    fn spawn(notify_hwnd: HWND, notify_msg: u32) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<DockIconReq>();
        let (res_tx, res_rx) = mpsc::channel::<DockIconDecoded>();
        let hwnd_raw = notify_hwnd.0 as isize;
        std::thread::spawn(move || unsafe {
            let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let wic_opt = CoCreateInstance::<_, IWICImagingFactory>(
                &CLSID_WICImagingFactory,
                None,
                CLSCTX_INPROC_SERVER,
            )
            .ok();
            while let Ok(req) = req_rx.recv() {
                let pbgra = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    wic_opt
                        .as_ref()
                        .and_then(|wic| decode_dock_icon_pbgra(wic, &req))
                }))
                .ok()
                .flatten();
                if res_tx
                    .send(DockIconDecoded {
                        cache_key: req.cache_key,
                        pbgra,
                    })
                    .is_err()
                {
                    break;
                }
                if hwnd_raw != 0 && notify_msg != 0 {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut c_void)),
                        notify_msg,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
            drop(wic_opt);
            if com_ok {
                CoUninitialize();
            }
        });
        Self { req_tx, res_rx }
    }
}

struct TopBarPopoverState {
    hwnd: HWND,
    surface: DibSurface,
    backdrop: LiquidBackdropWindow,
    visible: bool,
    kind: TopBarPopoverKind,
    win_rect: RECT,
    mon_rect: RECT,
    dpi_u: f32,
    layout: TopBarPopoverLayout,
    hovered: Option<TopBarPopoverHit>,
    dragging_vol: bool,
    tracking_leave: bool,
    cal_month_offset: i32,
    opened_at: Instant,
}

impl TopBarPopoverState {
    fn new() -> Self {
        Self {
            hwnd: HWND::default(),
            surface: DibSurface::new(),
            backdrop: LiquidBackdropWindow::new(),
            visible: false,
            kind: TopBarPopoverKind::ControlCenter,
            win_rect: RECT::default(),
            mon_rect: RECT::default(),
            dpi_u: 1.0,
            layout: layout_top_bar_popover(TopBarPopoverKind::ControlCenter, 1.0),
            hovered: None,
            dragging_vol: false,
            tracking_leave: false,
            cal_month_offset: 0,
            opened_at: Instant::now(),
        }
    }

    fn ensure_window(&mut self, hinst: HINSTANCE) -> bool {
        if !self.hwnd.0.is_null() && unsafe { IsWindow(Some(self.hwnd)).as_bool() } {
            return true;
        }
        unsafe {
            let Ok(hw) = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                MAC_DOCK_WND_CLASS,
                w!("AutumnTopBarPopover"),
                WS_POPUP,
                0,
                0,
                64,
                64,
                None,
                None,
                Some(hinst),
                None,
            ) else {
                return false;
            };
            if hw.0.is_null() {
                return false;
            }
            self.hwnd = hw;
            self.visible = false;
            true
        }
    }

    fn hit_at(&self, lx: f32, ly: f32) -> Option<TopBarPopoverHit> {
        for &(id, r) in &self.layout.hits {
            if lx >= r.left && lx <= r.right && ly >= r.top && ly <= r.bottom {
                return Some(id);
            }
        }
        None
    }

    fn hide(&mut self) {
        self.backdrop.hide();
        if self.visible && !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        self.visible = false;
        self.hovered = None;
        self.dragging_vol = false;
        self.tracking_leave = false;
    }

    fn destroy(&mut self) {
        self.hide();
        self.backdrop.destroy();
        self.surface.release();
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

#[derive(Clone, Debug)]
struct PinnedDragState {
    pane_hwnd: HWND,
    from_pin_idx: usize,
    to_pin_idx: usize,
    start_x: f32,
    start_y: f32,
    dragging: bool,
}

pub struct MacDockEngine {
    hinst: HINSTANCE,
    shell_hook_msg: u32,
    d2d: Option<ID2D1Factory>,
    dw: Option<IDWriteFactory>,
    wic: Option<IWICImagingFactory>,
    dc_rt: Option<ID2D1DCRenderTarget>,
    solid_brush: Option<ID2D1SolidColorBrush>,
    tf_tip: Option<IDWriteTextFormat>,
    tf_left: Option<IDWriteTextFormat>,
    tf_left_key: (u8, u16),
    tf_clock: Option<IDWriteTextFormat>,
    tf_clock_key: (u8, u8, u16),
    tf_clock_fit: Option<IDWriteTextFormat>,
    tf_clock_fit_key: (u8, u8, u16),
    tf_input: Option<IDWriteTextFormat>,
    tf_input_sub: Option<IDWriteTextFormat>,
    tf_mono: Option<IDWriteTextFormat>,
    tf_tray: Option<IDWriteTextFormat>,
    tf_tray_key: (u16, u16),
    tf_top_bold: Option<IDWriteTextFormat>,
    tf_top_reg: Option<IDWriteTextFormat>,
    liquid_ctx: LiquidBackdropContext,
    top_popover: TopBarPopoverState,
    icon_cache: HashMap<String, Option<ID2D1Bitmap>>,
    icon_placeholder_cache: HashMap<String, Option<ID2D1Bitmap>>,
    icon_in_flight: HashSet<String>,
    icon_worker: Option<DockIconWorker>,
    icon_notify_hwnd: HWND,
    icon_notify_msg: u32,
    lnk_target_cache: HashMap<String, String>,
    proc_cache: HashMap<u32, (String, String)>,
    hwnd_aumid_cache: HashMap<isize, String>,

    slots: Vec<DockSlotKind>,
    slot_keys: Vec<String>,
    panes: Vec<DockMonitorPane>,
    bounce_until: HashMap<String, Instant>,
    pop_until: HashMap<String, Instant>,
    last_app_click: HashMap<String, Instant>,
    flashing_hwnds: HashSet<isize>,
    pinned_drag: Option<PinnedDragState>,
    fg_app_title: String,
    fg_full_title: String,
    cpu_pct: u8,
    ram_pct: u8,
    media_track: String,
    media_title: String,
    media_artist: String,
    media_playing: bool,

    tray_vol_pct: u8,
    tray_vol_muted: bool,
    tray_wifi_on: bool,
    tray_wifi_name: String,
    tray_wifi_signal: u8,
    tray_bat_pct: Option<u8>,
    tray_bat_charging: bool,
    tray_bat_saver: bool,
    tray_input_tag: String,
    tray_snapshot_inited: bool,
    tray_bat_inited: bool,
    tray_anim: TrayAnimState,
    vol_osd_until: Option<Instant>,
    wheel_accum: i32,
    wheel_last_at: Option<Instant>,

    thumb_popup: DockThumbPopup,
    thumb_owner_hwnd: HWND,
    hover_dwell_pane: HWND,
    hover_dwell_key: String,
    hover_dwell_since: Option<Instant>,
    stable_group_order: Vec<String>,
    active_menu_target: (HWND, RECT),

    dock_anim_phase: f32,
    dock_viz: crate::taskbar_styler::VizSnapshot,
    dock_audio_bands: [f32; 12],
    menu_open: bool,

    trash_items: i64,
    trash_items_async: Arc<AtomicI64>,
    trash_poll_in_flight: Arc<AtomicBool>,
    last_trash_poll: Instant,
    last_ambient_paint: Instant,
    last_full_sync: Instant,
    last_idle_check: Instant,
    last_tick: Instant,
    last_clock_bucket: u32,
    telemetry_visible: bool,
    dirty_windows: bool,
    win_event_hooks_active: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TrayAnimState {
    pub vol_display: f32,
    pub vol_target: f32,
    pub vol_pulse_t: f32,
    pub vol_dir: i8,
    pub vol_badge_ttl: f32,
    pub mute_mix: f32,
    pub audio_vu: [f32; 4],

    pub net_pulse_t: f32,
    pub net_signal_display: f32,
    pub net_signal_target: f32,
    pub net_wave_phase: f32,

    pub bat_display: f32,
    pub bat_target: f32,
    pub bat_pulse_t: f32,
    pub bat_charge_phase: f32,
}

impl Default for TrayAnimState {
    fn default() -> Self {
        Self {
            vol_display: 0.5,
            vol_target: 0.5,
            vol_pulse_t: 1.0,
            vol_dir: 0,
            vol_badge_ttl: 0.0,
            mute_mix: 0.0,
            audio_vu: [0.0; 4],
            net_pulse_t: 1.0,
            net_signal_display: 0.85,
            net_signal_target: 0.85,
            net_wave_phase: 0.0,
            bat_display: 1.0,
            bat_target: 1.0,
            bat_pulse_t: 1.0,
            bat_charge_phase: 0.0,
        }
    }
}

impl TrayAnimState {
    pub fn seed_volume(&mut self, vol_pct: u8, muted: bool) {
        let lvl = if muted { 0.0 } else { (vol_pct as f32 / 100.0).clamp(0.0, 1.0) };
        self.vol_display = lvl;
        self.vol_target = lvl;
        self.mute_mix = if muted { 1.0 } else { 0.0 };
    }

    pub fn on_volume_change(
        &mut self,
        prev_pct: u8,
        new_pct: u8,
        prev_muted: bool,
        new_muted: bool,
        show_badge: bool,
    ) {
        self.vol_target = if new_muted {
            0.0
        } else {
            (new_pct as f32 / 100.0).clamp(0.0, 1.0)
        };
        self.vol_dir = if prev_muted != new_muted {
            0
        } else if new_pct > prev_pct {
            1
        } else {
            -1
        };
        self.vol_pulse_t = 0.0;
        if show_badge {
            self.vol_badge_ttl = 1.45;
        }
    }

    pub fn seed_net(&mut self, wifi_on: bool, signal_pct: u8) {
        let tgt = if wifi_on {
            (signal_pct as f32 / 100.0).clamp(0.18, 1.0)
        } else {
            0.0
        };
        self.net_signal_display = tgt;
        self.net_signal_target = tgt;
    }

    pub fn on_net_change(&mut self, wifi_on: bool, signal_pct: u8, trigger_pulse: bool) {
        self.net_signal_target = if wifi_on {
            (signal_pct as f32 / 100.0).clamp(0.18, 1.0)
        } else {
            0.0
        };
        if trigger_pulse {
            self.net_pulse_t = 0.0;
        }
    }

    pub fn seed_battery(&mut self, bat_pct: Option<u8>) {
        let lvl = bat_pct
            .map(|p| (p as f32 / 100.0).clamp(0.0, 1.0))
            .unwrap_or(1.0);
        self.bat_display = lvl;
        self.bat_target = lvl;
    }

    pub fn on_battery_change(&mut self, bat_pct: Option<u8>, trigger_pulse: bool) {
        self.bat_target = bat_pct
            .map(|p| (p as f32 / 100.0).clamp(0.0, 1.0))
            .unwrap_or(1.0);
        if trigger_pulse {
            self.bat_pulse_t = 0.0;
        }
    }

    pub fn update_audio_vu(&mut self, raw_bands: &[f32; 12]) {
        for g in 0..4 {
            let base = g * 3;
            let avg = (raw_bands[base].max(0.0)
                + raw_bands[base + 1].max(0.0)
                + raw_bands[base + 2].max(0.0))
                / 3.0;
            let tgt = avg.clamp(0.0, 1.0);
            if tgt > self.audio_vu[g] {
                self.audio_vu[g] = self.audio_vu[g] * 0.30 + tgt * 0.70;
            } else {
                let next = self.audio_vu[g] * 0.72 + tgt * 0.28;
                self.audio_vu[g] = if next < 0.008 { 0.0 } else { next };
            }
        }
    }

    pub fn has_audio_vu_energy(&self) -> bool {
        self.audio_vu.iter().any(|&v| v > 0.012)
    }

    pub fn is_active(
        &self,
        cfg: &AppConfig,
        muted: bool,
        bat_charging: bool,
        bat_low: bool,
    ) -> bool {
        let target_mute = if muted { 1.0 } else { 0.0 };
        let transient = self.vol_pulse_t < 0.995
            || self.vol_badge_ttl > 0.005
            || (self.vol_display - self.vol_target).abs() > 0.004
            || (self.mute_mix - target_mute).abs() > 0.004
            || self.net_pulse_t < 0.995
            || (self.net_signal_display - self.net_signal_target).abs() > 0.004
            || self.bat_pulse_t < 0.995
            || (self.bat_display - self.bat_target).abs() > 0.004;
        if transient {
            return true;
        }
        if cfg.w_tray.audio_style == TrayAudioMeterStyle::LiveVuEqualizer
            && self.has_audio_vu_energy()
        {
            return true;
        }
        cfg.tb_ambient_anim
            && cfg.w_tray.battery_style != TrayBatteryMeterStyle::Hidden
            && (bat_charging || bat_low)
    }

    pub fn step(
        &mut self,
        dt_raw: f32,
        muted: bool,
        bat_charging: bool,
        bat_low: bool,
        allow_ambient: bool,
    ) -> bool {
        let dt = dt_raw.clamp(0.004, 0.06);
        let lerp_fast = 1.0 - (-dt * 16.0).exp();
        let lerp_med = 1.0 - (-dt * 10.0).exp();
        let target_mute = if muted { 1.0 } else { 0.0 };
        let mut changed = false;

        let step_f = |cur: &mut f32, tgt: f32, k: f32| -> bool {
            let diff = tgt - *cur;
            if diff.abs() > 0.002 {
                *cur += diff * k;
                if (tgt - *cur).abs() <= 0.002 {
                    *cur = tgt;
                }
                true
            } else if (*cur - tgt).abs() > 0.0 {
                *cur = tgt;
                false
            } else {
                false
            }
        };

        changed |= step_f(&mut self.vol_display, self.vol_target, lerp_fast);
        changed |= step_f(&mut self.mute_mix, target_mute, lerp_fast);
        changed |= step_f(&mut self.net_signal_display, self.net_signal_target, lerp_med);
        changed |= step_f(&mut self.bat_display, self.bat_target, lerp_med);

        if self.vol_pulse_t < 1.0 {
            self.vol_pulse_t = (self.vol_pulse_t + dt * 2.15).min(1.0);
            changed = true;
        }
        if self.vol_badge_ttl > 0.0 {
            self.vol_badge_ttl = (self.vol_badge_ttl - dt).max(0.0);
            changed = true;
        }
        if self.net_pulse_t < 1.0 {
            self.net_pulse_t = (self.net_pulse_t + dt * 1.65).min(1.0);
            self.net_wave_phase = (self.net_wave_phase + dt * 6.0) % 628.3185;
            changed = true;
        }
        if self.bat_pulse_t < 1.0 {
            self.bat_pulse_t = (self.bat_pulse_t + dt * 1.65).min(1.0);
            changed = true;
        }
        if allow_ambient && (bat_charging || bat_low) {
            self.bat_charge_phase = (self.bat_charge_phase + dt * 2.8) % 628.3185;
            changed = true;
        }
        if self.has_audio_vu_energy() {
            changed = true;
        }
        changed
    }
}

/// Determines whether the bottom/side dock should run the continuous battery charging/low-battery
/// ambient shimmer. Returns `(actively_charging, bat_low)`.
/// Prevents 24/7 45-FPS idle dock repaints when:
/// - The Clean & Minimal Top Bar owns the system tray (so no `TrayStatusCluster` is on the dock), OR
/// - The laptop is sitting plugged in on AC at 99-100% full charge.
pub(crate) fn dock_tray_battery_shimmer_flags(
    has_tray_slot: bool,
    top_bar_active: bool,
    bat_charging: bool,
    bat_pct: Option<u8>,
) -> (bool, bool) {
    if !has_tray_slot || top_bar_active {
        return (false, false);
    }
    let actively_charging = bat_charging && bat_pct.unwrap_or(100) < 99;
    let bat_low = bat_pct.map(|p| p <= 20).unwrap_or(false) && !bat_charging;
    (actively_charging, bat_low)
}

fn compute_dock_timer_ms(
    fast_active: bool,
    hover_active: bool,
    thumb_vis: bool,
    ambient_idle: bool,
    anim_fps: u32,
) -> u32 {
    let frame_ms = AppConfig::anim_frame_ms_for(anim_fps);
    if fast_active || hover_active || ambient_idle {
        frame_ms
    } else if thumb_vis {
        (frame_ms * 2).clamp(40, 80)
    } else {
        0
    }
}

impl MacDockEngine {
    pub fn new(hinst: HINSTANCE) -> Self {
        let now = Instant::now();
        Self {
            hinst,
            shell_hook_msg: unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) },
            d2d: None,
            dw: None,
            wic: None,
            dc_rt: None,
            solid_brush: None,
            tf_tip: None,
            tf_left: None,
            tf_left_key: (0, 0),
            tf_clock: None,
            tf_clock_key: (0, 0, 0),
            tf_clock_fit: None,
            tf_clock_fit_key: (0, 0, 0),
            tf_input: None,
            tf_input_sub: None,
            tf_mono: None,
            tf_tray: None,
            tf_tray_key: (0, 0),
            tf_top_bold: None,
            tf_top_reg: None,
            liquid_ctx: LiquidBackdropContext::new(),
            top_popover: TopBarPopoverState::new(),
            icon_cache: HashMap::new(),
            icon_placeholder_cache: HashMap::new(),
            icon_in_flight: HashSet::new(),
            icon_worker: None,
            icon_notify_hwnd: HWND::default(),
            icon_notify_msg: 0,
            lnk_target_cache: HashMap::new(),
            proc_cache: HashMap::new(),
            hwnd_aumid_cache: HashMap::new(),
            slots: Vec::new(),
            slot_keys: Vec::new(),
            panes: Vec::new(),
            bounce_until: HashMap::new(),
            pop_until: HashMap::new(),
            last_app_click: HashMap::new(),
            flashing_hwnds: HashSet::new(),
            pinned_drag: None,
            fg_app_title: "Desktop".to_string(),
            fg_full_title: "Desktop".to_string(),
            cpu_pct: 12,
            ram_pct: 42,
            media_track: String::new(),
            media_title: String::new(),
            media_artist: String::new(),
            media_playing: false,
            tray_vol_pct: 50,
            tray_vol_muted: false,
            tray_wifi_on: true,
            tray_wifi_name: "Wi-Fi".to_string(),
            tray_wifi_signal: 85,
            tray_bat_pct: None,
            tray_bat_charging: false,
            tray_bat_saver: false,
            tray_input_tag: "ENG".to_string(),
            tray_snapshot_inited: false,
            tray_bat_inited: false,
            tray_anim: TrayAnimState::default(),
            vol_osd_until: None,
            wheel_accum: 0,
            wheel_last_at: None,
            thumb_popup: DockThumbPopup::new(hinst),
            thumb_owner_hwnd: HWND::default(),
            hover_dwell_pane: HWND::default(),
            hover_dwell_key: String::new(),
            hover_dwell_since: None,
            stable_group_order: Vec::new(),
            active_menu_target: (
                HWND::default(),
                RECT { left: 0, top: 0, right: 1920, bottom: 1200 },
            ),
            dock_anim_phase: 0.0,
            dock_viz: crate::taskbar_styler::VizSnapshot::default(),
            dock_audio_bands: [0.0; 12],
            menu_open: false,
            trash_items: 0,
            trash_items_async: Arc::new(AtomicI64::new(0)),
            trash_poll_in_flight: Arc::new(AtomicBool::new(false)),
            last_trash_poll: now - Duration::from_secs(60),
            last_ambient_paint: now - Duration::from_secs(1),
            last_full_sync: now - Duration::from_secs(60),
            last_idle_check: now - Duration::from_secs(60),
            last_tick: now,
            last_clock_bucket: u32::MAX,
            telemetry_visible: false,
            dirty_windows: true,
            win_event_hooks_active: false,
        }
    }

    pub fn set_win_event_hooks_active(&mut self, active: bool) {
        self.win_event_hooks_active = active;
    }

    /// Fallback `EnumWindows` reconciliation interval:
    /// - `30 s` when both `SHELLHOOK` and `WinEvent` hooks are registered and healthy (event-driven sync).
    /// - `4 s` safety fallback only if OS hooks could not be registered.
    pub fn fallback_full_sync_interval(&self) -> Duration {
        if self.shell_hook_msg != 0 && self.win_event_hooks_active {
            Duration::from_secs(30)
        } else {
            Duration::from_secs(4)
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.panes.first().map(|p| p.hwnd).unwrap_or_default()
    }

    pub fn owns_hwnd(&self, hwnd: HWND) -> bool {
        !hwnd.0.is_null()
            && (hwnd == self.top_popover.hwnd
                || self.panes.iter().any(|p| p.hwnd == hwnd || p.top_hwnd == hwnd))
    }

    pub fn popover_hwnd(&self) -> HWND {
        self.top_popover.hwnd
    }

    pub fn hide_top_popover(&mut self) {
        self.top_popover.hide();
    }

    pub fn handle_window_deactivate(&mut self, hwnd: HWND) {
        if !hwnd.0.is_null() && hwnd == self.top_popover.hwnd && self.top_popover.visible {
            // Brief grace window right after open prevents immediate flicker
            if self.top_popover.opened_at.elapsed() >= Duration::from_millis(120) {
                self.top_popover.hide();
            }
        }
    }

    fn pane_idx_for_top_hwnd(&self, hwnd: HWND) -> Option<usize> {
        if hwnd.0.is_null() {
            return None;
        }
        self.panes.iter().position(|p| p.top_hwnd == hwnd)
    }

    pub fn thumb_hwnd(&self) -> HWND {
        self.thumb_popup.hwnd
    }

    pub fn shell_hook_msg(&self) -> u32 {
        self.shell_hook_msg
    }

    pub fn is_active(&self) -> bool {
        self.panes.iter().any(|p| !p.hwnd.0.is_null())
    }

    /// Re-asserts `HWND_TOPMOST` on visible dock and top-bar panes so a spontaneously re-shown
    /// Windows taskbar can never leave the dock trapped behind normal windows or shell chrome.
    pub fn ensure_panes_topmost(&mut self) {
        unsafe {
            for pane in &mut self.panes {
                if pane.window_shown && !pane.hwnd.0.is_null() {
                    let _ = SetWindowPos(
                        pane.hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                    pane.liquid_backdrop.ensure_behind(pane.hwnd);
                }
                if pane.top_shown && !pane.top_hwnd.0.is_null() {
                    let _ = SetWindowPos(
                        pane.top_hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                    pane.top_backdrop.ensure_behind(pane.top_hwnd);
                }
            }
        }
    }

    pub fn peek_work_area_reserves(
        &self,
        cfg: &AppConfig,
    ) -> Vec<(RECT, crate::taskbar_hide::TaskbarEdge, i32)> {
        let want_top_bar = cfg.is_clean_top_bar_active() && !cfg.clean_top_bar_desktop_only;
        let want_dock = cfg.mac_dock_enabled
            && cfg.mac_dock_hide == MacDockHideMode::AlwaysVisible
            && !cfg.is_dock_all_elements_off();
        if (!want_top_bar && !want_dock) || self.panes.is_empty() {
            return Vec::new();
        }
        let dock_edge = match cfg.mac_dock_edge {
            MacDockEdge::Bottom => crate::taskbar_hide::TaskbarEdge::Bottom,
            MacDockEdge::Top => crate::taskbar_hide::TaskbarEdge::Top,
            MacDockEdge::Left => crate::taskbar_hide::TaskbarEdge::Left,
            MacDockEdge::Right => crate::taskbar_hide::TaskbarEdge::Right,
        };
        let top_edge = match cfg.clean_top_bar_edge {
            CleanTopBarEdge::Top => crate::taskbar_hide::TaskbarEdge::Top,
            CleanTopBarEdge::Bottom | CleanTopBarEdge::BottomStacked => {
                crate::taskbar_hide::TaskbarEdge::Bottom
            }
        };
        let stacked_bottom = cfg.is_bottom_stacked_top_bar();
        let floating_top = cfg.resolved_clean_top_bar_floating();
        let mut out = Vec::with_capacity(self.panes.len() * 2);
        for pane in &self.panes {
            let u = pane.dpi_u.max(0.75);
            let top_h = if want_top_bar {
                if floating_top {
                    (36.0 * u).ceil() as i32
                } else {
                    (30.0 * u).ceil() as i32
                }
            } else {
                0
            };
            if want_top_bar && !(want_dock && stacked_bottom) {
                out.push((pane.mon_rect, top_edge, top_h));
            }
            if want_dock {
                let (spec, is_vertical, _base_sz, shelf_cross, edge_gap, hud_wing_h) =
                    dock_cross_metrics(cfg, u);
                let eff_shelf = if pane.last_eff_shelf_cross > 16.0 {
                    pane.last_eff_shelf_cross
                } else {
                    shelf_cross
                };
                let extra = if spec.layout == DockLayoutKind::IndependentOrbs {
                    (8.0 * u).ceil() as i32
                } else if spec.layout != DockLayoutKind::FullEdgeTaskbar {
                    (4.0 * u).ceil() as i32
                } else {
                    0
                };
                let mon_cross = if is_vertical {
                    (pane.mon_rect.right - pane.mon_rect.left).max(320)
                } else {
                    (pane.mon_rect.bottom - pane.mon_rect.top).max(320)
                };
                if want_top_bar && stacked_bottom {
                    let max_combined =
                        ((mon_cross as f32 * 0.28).round() as i32).max((86.0 * u) as i32);
                    let combined =
                        (top_h + (edge_gap + eff_shelf + hud_wing_h).ceil() as i32 + extra)
                            .min(max_combined);
                    out.push((pane.mon_rect, dock_edge, combined));
                } else {
                    let max_reserve =
                        ((mon_cross as f32 * 0.22).round() as i32).max((56.0 * u) as i32);
                    let reserve_px = ((edge_gap + eff_shelf + hud_wing_h).ceil() as i32 + extra)
                        .min(max_reserve);
                    out.push((pane.mon_rect, dock_edge, reserve_px));
                }
            }
        }
        out
    }

    pub fn desired_work_area_reserves(
        &mut self,
        cfg: &AppConfig,
    ) -> Vec<(RECT, crate::taskbar_hide::TaskbarEdge, i32)> {
        let want_top_bar = cfg.is_clean_top_bar_active() && !cfg.clean_top_bar_desktop_only;
        let want_dock = cfg.mac_dock_enabled
            && cfg.mac_dock_hide == MacDockHideMode::AlwaysVisible
            && !cfg.is_dock_all_elements_off();
        if !want_top_bar && !want_dock {
            return Vec::new();
        }
        self.reconcile_monitors(true, cfg.secondary_display_enabled);
        for pane in &mut self.panes {
            pane.update_dpi();
        }
        self.peek_work_area_reserves(cfg)
    }

    pub fn set_notify_target(&mut self, hwnd: HWND, icon_ready_msg: u32) {
        self.icon_notify_hwnd = hwnd;
        self.icon_notify_msg = icon_ready_msg;
    }

    /// Executes the Tier-2 hidden tray fallback popup strictly on the UI thread owning `dhw`.
    /// Win32 `TrackPopupMenu` silently fails when called from a background thread for an HWND
    /// owned by the main UI thread.
    pub fn show_pending_tray_overflow_fallback(&mut self, cfg: &AppConfig) {
        let Some(req) = take_pending_tray_overflow_fallback() else {
            return;
        };
        if self.menu_open {
            return;
        }
        let menu_theme = self.glass_menu_theme(cfg);
        let dhw = unsafe {
            let candidate = HWND(req.dock_hwnd as *mut c_void);
            if !candidate.0.is_null() && IsWindow(Some(candidate)).as_bool() {
                candidate
            } else {
                let fallback = self.menu_hwnd();
                if !fallback.0.is_null() && IsWindow(Some(fallback)).as_bool() {
                    fallback
                } else {
                    self.icon_notify_hwnd
                }
            }
        };
        if dhw.0.is_null() {
            return;
        }
        self.menu_open = true;
        unsafe {
            let prev_fg = force_foreground_for_menu(dhw);
            let mut keep_focus = false;
            if let Ok(menu) = CreatePopupMenu() {
                let hdr = to_wide("Hidden Tray Icons (None Active)");
                let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(hdr.as_ptr()));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                let retry_txt = to_wide("Retry Native Hidden Icons (Win + B)");
                let _ = AppendMenuW(menu, MF_STRING, 1, PCWSTR(retry_txt.as_ptr()));
                let open_cfg = to_wide("Open Windows Taskbar Tray Settings...");
                let _ = AppendMenuW(menu, MF_STRING, 2, PCWSTR(open_cfg.as_ptr()));

                let cx = (req.anchor_rect.left + req.anchor_rect.right) / 2;
                let cy = match req.edge {
                    MacDockEdge::Bottom => req.anchor_rect.top - 4,
                    MacDockEdge::Top => req.anchor_rect.bottom + 4,
                    _ => (req.anchor_rect.top + req.anchor_rect.bottom) / 2,
                };
                let mut mon_rc = RECT {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1080,
                };
                let hmon = MonitorFromPoint(POINT { x: cx, y: cy }, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    mon_rc = mi.rcMonitor;
                }
                let chosen = crate::glass_menu::track_hmenu_as_glass(
                    self.hinst,
                    dhw,
                    menu,
                    POINT { x: cx, y: cy },
                    req.edge,
                    mon_rc,
                    menu_theme,
                );
                let _ = DestroyMenu(menu);
                match chosen {
                    1 => {
                        keep_focus = true;
                        retry_hidden_tray_overflow_win_b(
                            self.hinst,
                            req.anchor_rect,
                            req.edge,
                            menu_theme,
                        );
                    }
                    2 => {
                        keep_focus = true;
                        let verb = to_wide("open");
                        let uri = to_wide("ms-settings:taskbar");
                        let _ = ShellExecuteW(
                            None,
                            PCWSTR(verb.as_ptr()),
                            PCWSTR(uri.as_ptr()),
                            PCWSTR::null(),
                            PCWSTR::null(),
                            SW_SHOWNORMAL,
                        );
                    }
                    _ => {}
                }
            }
            if !keep_focus {
                restore_prev_fg(dhw, prev_fg);
            }
        }
        self.menu_open = false;
        self.mark_dirty_paint();
    }

    pub fn apply_ready_icons(&mut self) -> bool {
        let mut decoded = Vec::new();
        if let Some(ref worker) = self.icon_worker {
            while let Ok(item) = worker.res_rx.try_recv() {
                decoded.push(item);
            }
        }
        if decoded.is_empty() {
            return false;
        }
        let mut any = false;
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        for item in decoded {
            self.icon_in_flight.remove(&item.cache_key);
            self.icon_placeholder_cache.remove(&item.cache_key);
            let bmp = item.pbgra.and_then(|(w, h, buf)| {
                self.dc_rt.as_ref().and_then(|rt| unsafe {
                    rt.CreateBitmap(
                        D2D_SIZE_U { width: w, height: h },
                        Some(buf.as_ptr() as *const c_void),
                        w * 4,
                        &props,
                    )
                    .ok()
                })
            });
            if self.icon_cache.len() > 128 {
                self.icon_cache.clear();
            }
            self.icon_cache.insert(item.cache_key, bmp);
            any = true;
        }
        if any {
            self.mark_dirty_paint();
        }
        any
    }

    pub fn invalidate_windows(&mut self) {
        self.dirty_windows = true;
    }

    pub fn clear_icon_cache(&mut self) {
        self.icon_cache.clear();
        self.icon_placeholder_cache.clear();
        self.icon_in_flight.clear();
        self.lnk_target_cache.clear();
        self.proc_cache.clear();
        self.hwnd_aumid_cache.clear();
    }

    fn evict_icon_cache_for_app(&mut self, candidates: &[&str]) {
        let needles: Vec<String> = candidates
            .iter()
            .map(|c| c.trim().to_ascii_lowercase())
            .filter(|c| !c.is_empty())
            .collect();
        if needles.is_empty() {
            return;
        }
        let matches_app = |k: &String| -> bool {
            let kl = k.to_ascii_lowercase();
            let base = kl.split("|ci:").next().unwrap_or(kl.as_str());
            let stripped = base
                .strip_prefix("p:")
                .or_else(|| base.strip_prefix("a:"))
                .or_else(|| base.strip_prefix("e:"))
                .unwrap_or(base);
            needles.iter().any(|n| {
                stripped == n.as_str()
                    || kl.contains(n.as_str())
                    || (n.len() >= 4 && stripped.contains(n.as_str()))
            })
        };
        self.icon_cache.retain(|k, _| !matches_app(k));
        self.icon_placeholder_cache.retain(|k, _| !matches_app(k));
        self.icon_in_flight.retain(|k| !matches_app(k));
    }

    pub fn mark_dirty_paint(&mut self) {
        for pane in &mut self.panes {
            pane.dirty_paint = true;
            pane.top_dirty = true;
        }
    }

    pub fn cancel_left_press(&mut self) {
        if let Some(drag) = self.pinned_drag.take() {
            if drag.dragging {
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
        }
        for pane in &mut self.panes {
            if pane.pressed_idx.take().is_some() {
                pane.dirty_paint = true;
            }
            if pane.top_pressed.take().is_some() {
                pane.top_dirty = true;
            }
        }
    }

    fn pane_idx_for_hwnd(&self, hwnd: HWND) -> Option<usize> {
        if hwnd.0.is_null() {
            return None;
        }
        self.panes.iter().position(|p| p.hwnd == hwnd)
    }

    fn menu_hwnd(&self) -> HWND {
        if !self.active_menu_target.0.0.is_null() {
            self.active_menu_target.0
        } else {
            self.hwnd()
        }
    }

    fn menu_mon_rect(&self) -> RECT {
        if self.active_menu_target.1.right > self.active_menu_target.1.left {
            self.active_menu_target.1
        } else {
            self.panes.first().map(|p| p.mon_rect).unwrap_or(RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1200,
            })
        }
    }

    pub fn sync_tray_snapshot(&mut self, cc: &CcSnapshot) {
        let osd_active = self
            .vol_osd_until
            .map(|t| t > Instant::now())
            .unwrap_or(false);
        let prev_vol = self.tray_vol_pct;
        let prev_muted = self.tray_vol_muted;
        let prev_wifi = self.tray_wifi_on;
        let prev_sig = self.tray_wifi_signal;
        let next_pct = if osd_active { self.tray_vol_pct } else { cc.vol_pct };
        let vol_changed = prev_vol != next_pct || prev_muted != cc.vol_muted;
        let net_changed = prev_wifi != cc.wifi_on
            || self.tray_wifi_name != cc.wifi_name
            || (prev_sig as i16 - cc.wifi_signal as i16).abs() >= 12;
        let live_input_tag = query_active_input_lang_tag(&self.panes);
        let input_changed = live_input_tag != self.tray_input_tag;
        if input_changed {
            self.tray_input_tag = live_input_tag.clone();
            for s in &mut self.slots {
                if let DockSlotKind::InputIndicator { tag } = s {
                    *tag = live_input_tag.clone();
                }
            }
        }
        let changed = vol_changed
            || net_changed
            || input_changed
            || self.tray_wifi_signal != cc.wifi_signal
            || self.tray_bat_saver != cc.saver_on;
        self.tray_vol_pct = next_pct;
        self.tray_vol_muted = cc.vol_muted;
        self.tray_wifi_on = cc.wifi_on;
        self.tray_wifi_name = cc.wifi_name.clone();
        self.tray_wifi_signal = cc.wifi_signal;
        self.tray_bat_saver = cc.saver_on;

        if !self.tray_snapshot_inited {
            self.tray_snapshot_inited = true;
            self.tray_anim.seed_volume(self.tray_vol_pct, self.tray_vol_muted);
            self.tray_anim.seed_net(self.tray_wifi_on, self.tray_wifi_signal);
        } else {
            if vol_changed {
                self.tray_anim.on_volume_change(
                    prev_vol,
                    self.tray_vol_pct,
                    prev_muted,
                    self.tray_vol_muted,
                    true,
                );
            }
            if net_changed || self.tray_wifi_signal != prev_sig {
                self.tray_anim.on_net_change(
                    self.tray_wifi_on,
                    self.tray_wifi_signal,
                    net_changed,
                );
            }
        }
        if changed {
            self.mark_dirty_paint();
        }
    }

    pub fn sync_audio_bands(&mut self, raw_bands: &[f32; 12]) {
        self.dock_audio_bands = *raw_bands;
        let had = self.tray_anim.has_audio_vu_energy() || self.dock_viz.has_energy();
        let raw_active = raw_bands.iter().any(|&v| v.is_finite() && v > 0.008);
        self.tray_anim.update_audio_vu(raw_bands);
        if had || raw_active || self.tray_anim.has_audio_vu_energy() {
            self.mark_dirty_paint();
        }
    }

    pub fn sync_telemetry_snapshot(&mut self, cpu_pct: u8, ram_pct: u8, media_track: &str) {
        let clean_m = media_track.trim();
        if self.cpu_pct != cpu_pct || self.ram_pct != ram_pct || self.media_track != clean_m {
            self.cpu_pct = cpu_pct;
            self.ram_pct = ram_pct;
            self.media_track = clean_m.to_string();
            if self.telemetry_visible {
                self.mark_dirty_paint();
            }
        }
    }

    pub fn sync_media_status(&mut self, title: &str, artist: &str, is_playing: bool, cfg: &AppConfig) {
        let t = title.trim();
        let a = artist.trim();
        if self.media_title != t || self.media_artist != a || self.media_playing != is_playing {
            self.media_title = t.to_string();
            self.media_artist = a.to_string();
            self.media_playing = is_playing;
            if self.top_popover.visible && self.top_popover.kind == TopBarPopoverKind::ControlCenter {
                self.render_top_popover(cfg);
            }
        }
    }

    fn dock_tray_shimmer_state(&self, cfg: &AppConfig) -> (bool, bool) {
        let has_tray_slot = self
            .slots
            .iter()
            .any(|s| matches!(s, DockSlotKind::TrayStatusCluster));
        dock_tray_battery_shimmer_flags(
            has_tray_slot,
            cfg.is_clean_top_bar_active(),
            self.tray_bat_charging,
            self.tray_bat_pct,
        )
    }

    pub fn tick_idle_poll(&mut self, cfg: &AppConfig) {
        if !cfg.mac_dock_enabled {
            return;
        }
        let now = Instant::now();
        let (bat_chg, bat_low) = self.dock_tray_shimmer_state(cfg);
        let tray_anim_active =
            self.tray_anim
                .is_active(cfg, self.tray_vol_muted, bat_chg, bat_low);
        if self.panes.is_empty()
            || self.dirty_windows
            || self.menu_open
            || self.hover_dwell_since.is_some()
            || !self.bounce_until.is_empty()
            || !self.pop_until.is_empty()
            || !self.flashing_hwnds.is_empty()
            || self.vol_osd_until.is_some()
            || tray_anim_active
            || self.panes
                .iter()
                .any(|p| p.dirty_paint || p.motion_active || p.cursor_in_dock || !p.dock_inited)
        {
            self.tick(cfg);
            return;
        }
        let cur_bucket = clock_bucket(cfg);
        let clock_changed = cur_bucket != self.last_clock_bucket;
        let full_due = now.duration_since(self.last_full_sync) >= self.fallback_full_sync_interval();

        if cfg.mac_dock_hide == MacDockHideMode::StealthHide {
            if self.panes.iter().any(|p| p.window_shown || p.slide_t > 0.005) {
                self.tick(cfg);
            }
            return;
        }

        if cfg.mac_dock_hide == MacDockHideMode::AlwaysVisible {
            if self.panes.iter().all(|p| p.window_shown) {
                if !clock_changed && !full_due {
                    return;
                }
                if clock_changed && !full_due {
                    self.update_clock_slot_only(cfg, cur_bucket);
                    return;
                }
            }
            self.tick(cfg);
            return;
        }

        // Auto-hide / Hover-reveal: wake immediately on screen-edge hit, otherwise throttle hidden checks
        let mut pt = POINT::default();
        let got_cursor = unsafe { GetCursorPos(&mut pt).is_ok() };
        let on_edge = got_cursor
            && self.panes.iter().any(|p| {
                is_point_on_dock_reveal_edge(
                    pt,
                    p.mon_rect,
                    p.shelf_rect,
                    cfg.mac_dock_edge,
                    p.dpi_u,
                )
            });
        let any_shown = self.panes.iter().any(|p| p.window_shown);
        if on_edge
            || any_shown
            || clock_changed && any_shown
            || now.duration_since(self.last_idle_check) >= Duration::from_millis(240)
            || full_due
        {
            self.last_idle_check = now;
            self.tick(cfg);
        }
    }

    pub fn force_clock_refresh(&mut self, cfg: &AppConfig) {
        if !self.is_active() {
            return;
        }
        let bucket = clock_bucket(cfg);
        self.update_clock_slot_only(cfg, bucket);
    }

    fn update_clock_slot_only(&mut self, cfg: &AppConfig, bucket: u32) {
        self.last_clock_bucket = bucket;
        let (time_str, date_str, hour24, minute, second) = format_dock_clock(cfg);
        let mut updated = false;
        for slot in &mut self.slots {
            if let DockSlotKind::ClockModule {
                time_str: ref mut ts,
                date_str: ref mut ds,
                hour24: ref mut h,
                minute: ref mut m,
                second: ref mut s,
            } = slot
            {
                *ts = time_str.clone();
                *ds = date_str.clone();
                *h = hour24;
                *m = minute;
                *s = second;
                updated = true;
            }
        }
        if updated {
            self.mark_dirty_paint();
            self.tick_panes_only(cfg);
        }
    }

    fn tick_panes_only(&mut self, cfg: &AppConfig) {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.004, 0.05);
        self.last_tick = now;
        let mut pt = POINT::default();
        let got_cursor = unsafe { GetCursorPos(&mut pt).is_ok() };
        let mut panes = std::mem::take(&mut self.panes);
        for pane in &mut panes {
            self.tick_pane(pane, cfg, pt, got_cursor, dt, now);
        }
        self.panes = panes;
    }

    pub fn handle_shell_hook(&mut self, hook_code: u32, hwnd: HWND, cfg: &AppConfig) -> bool {
        const HSHELL_WINDOWDESTROYED: u32 = 2;
        const HSHELL_WINDOWACTIVATED: u32 = 4;
        const HSHELL_RUDEAPPACTIVATED: u32 = 0x8004;
        const HSHELL_FLASH: u32 = 0x8006;

        let raw = hwnd.0 as isize;
        if raw != 0 {
            if hook_code == HSHELL_FLASH {
                // Intentionally ignore HSHELL_FLASH yellow light halos (keeps dock clean & 0% idle CPU)
            } else if hook_code == HSHELL_WINDOWACTIVATED
                || hook_code == HSHELL_RUDEAPPACTIVATED
                || hook_code == HSHELL_WINDOWDESTROYED
            {
                self.flashing_hwnds.remove(&raw);
                if hook_code == HSHELL_WINDOWDESTROYED {
                    self.hwnd_aumid_cache.remove(&raw);
                }
            }
        }
        self.dirty_windows = true;
        self.mark_dirty_paint();
        // Coalesce bursts of shell events during app launch so we never synchronously re-enum
        // and repaint 10+ times while a new app's UI thread is starting up.
        if self.last_full_sync.elapsed() >= Duration::from_millis(65) {
            self.tick(cfg);
            false
        } else {
            true
        }
    }

    #[cfg(test)]
    pub fn desired_timer_ms(&self, cfg: &AppConfig) -> u32 {
        self.desired_timer_ms_with_fps(cfg, cfg.anim_fps)
    }

    pub fn desired_timer_ms_with_fps(&self, cfg: &AppConfig, effective_fps: u32) -> u32 {
        if !cfg.mac_dock_enabled || !self.is_active() {
            return 0;
        }
        let now = Instant::now();
        let bouncing = self.bounce_until.values().any(|&t| t > now)
            || self.pop_until.values().any(|&t| t > now);
        let osd_active = self.vol_osd_until.map(|t| t > now).unwrap_or(false);
        let any_shown = self.panes.iter().any(|p| p.window_shown && p.slide_t > 0.25);
        let (bat_chg, bat_low) = self.dock_tray_shimmer_state(cfg);
        let tray_reactive = any_shown
            && self.tray_anim.is_active(
                cfg,
                self.tray_vol_muted,
                bat_chg,
                bat_low,
            );
        let mut fast_16 = bouncing
            || osd_active
            || tray_reactive
            || (any_shown
                && cfg.tb_show_fx
                && cfg.tb_viz_style != crate::config::TaskbarVizStyle::Off
                && self.dock_viz.has_energy());
        let mut slow_33 = self.hover_dwell_since.is_some()
            && cfg.tb_hover_react
            && !self.thumb_popup.visible;
        let ambient_live = is_ambient_animated_cfg(cfg);
        let ambient_idle = any_shown && (ambient_live || !self.flashing_hwnds.is_empty());
        for p in &self.panes {
            if p.motion_active
                || p.dirty_paint
                || p.click_ripple_t < 0.995
                || (p.slide_t > 0.008 && p.slide_t < 0.992)
            {
                fast_16 = true;
            } else if p.cursor_in_dock && cfg.tb_hover_react {
                if (p.hover_mix > 0.006 && p.hover_mix < 0.994) || ambient_live {
                    slow_33 = true;
                }
            }
        }
        compute_dock_timer_ms(
            fast_16,
            slow_33,
            self.thumb_popup.visible,
            ambient_idle,
            effective_fps,
        )
    }

    fn ensure_graphics(&mut self) -> bool {
        unsafe {
            if self.d2d.is_none() {
                self.d2d = D2D1CreateFactory::<ID2D1Factory>(
                    D2D1_FACTORY_TYPE_SINGLE_THREADED,
                    None,
                )
                .ok();
            }
            if self.dw.is_none() {
                self.dw = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED).ok();
            }
            if self.wic.is_none() {
                self.wic =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
            }
            if self.tf_tip.is_none() {
                if let Some(ref dw) = self.dw {
                    if let Ok(tf) = dw.CreateTextFormat(
                        w!("Segoe UI Variable Text"),
                        None,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        12.0,
                        w!("en-US"),
                    ) {
                        let _ = tf.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        self.tf_tip = Some(tf);
                    }
                    if let Ok(tfl) = dw.CreateTextFormat(
                        w!("Segoe UI Variable Text"),
                        None,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        12.0,
                        w!("en-US"),
                    ) {
                        let _ = tfl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                        let _ = tfl.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let _ = tfl.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                        self.tf_left = Some(tfl);
                    }
                    if let Ok(tfm) = dw.CreateTextFormat(
                        w!("Consolas"),
                        None,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        11.5,
                        w!("en-US"),
                    ) {
                        let _ = tfm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = tfm.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let _ = tfm.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                        self.tf_mono = Some(tfm);
                    }
                    if let Ok(tfb) = dw.CreateTextFormat(
                        w!("Segoe UI Variable Text"),
                        None,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        12.5,
                        w!("en-US"),
                    ) {
                        let _ = tfb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = tfb.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let _ = tfb.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                        self.tf_top_bold = Some(tfb);
                    }
                    if let Ok(tfr) = dw.CreateTextFormat(
                        w!("Segoe UI Variable Text"),
                        None,
                        DWRITE_FONT_WEIGHT_REGULAR,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        12.5,
                        w!("en-US"),
                    ) {
                        let _ = tfr.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = tfr.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        let _ = tfr.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                        self.tf_top_reg = Some(tfr);
                    }
                }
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
            self.d2d.is_some() && self.dc_rt.is_some()
        }
    }

    fn reconcile_monitors(&mut self, ensure_windows: bool, include_secondary: bool) {
        let mut infos = crate::taskbar_hide::TaskbarHider::query_all_monitors();
        if infos.is_empty() {
            infos.push(windows::Win32::Graphics::Gdi::MONITORINFO {
                cbSize: size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32,
                rcMonitor: RECT { left: 0, top: 0, right: 1920, bottom: 1200 },
                rcWork: RECT { left: 0, top: 0, right: 1920, bottom: 1200 },
                dwFlags: 1,
            });
        }
        infos.sort_by_key(|m| {
            let is_primary = (m.dwFlags & 1) != 0;
            (!is_primary, m.rcMonitor.left, m.rcMonitor.top)
        });
        if !include_secondary && infos.len() > 1 {
            infos.truncate(1);
        }
        let mut old = std::mem::take(&mut self.panes);
        let mut next = Vec::with_capacity(infos.len());
        for (idx, mi) in infos.into_iter().enumerate() {
            let is_primary = idx == 0;
            let existing_pos = old
                .iter()
                .position(|p| p.mon_rect == mi.rcMonitor)
                .or_else(|| if idx == 0 && !old.is_empty() { Some(0) } else { None });
            let mut pane = if let Some(pos) = existing_pos {
                old.swap_remove(pos)
            } else {
                DockMonitorPane::new(mi.rcMonitor, is_primary)
            };
            let prev_rect = pane.mon_rect;
            pane.is_primary = is_primary;
            pane.mon_rect = mi.rcMonitor;
            if prev_rect != mi.rcMonitor {
                pane.dirty_paint = true;
            }
            if ensure_windows {
                pane.ensure_window(self.hinst, is_primary);
                pane.update_dpi();
            }
            next.push(pane);
        }
        for mut unused in old {
            if self.thumb_owner_hwnd == unused.hwnd {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
            }
            if self.hover_dwell_pane == unused.hwnd {
                self.hover_dwell_pane = HWND::default();
                self.hover_dwell_since = None;
                self.hover_dwell_key.clear();
            }
            let was_prim = unused.is_primary;
            unused.destroy(was_prim);
        }
        self.panes = next;
    }

    pub fn disable(&mut self) {
        TRAY_OVERFLOW_ABORT.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(drag) = self.pinned_drag.take() {
            if drag.dragging {
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
        }
        self.top_popover.destroy();
        self.thumb_popup.destroy();
        self.thumb_owner_hwnd = HWND::default();
        self.hover_dwell_pane = HWND::default();
        for mut pane in self.panes.drain(..) {
            let was_prim = pane.is_primary;
            pane.destroy(was_prim);
        }
        self.icon_cache.clear();
        self.proc_cache.clear();
        self.solid_brush = None;
        if let Some(ref rt) = self.dc_rt {
            crate::realistic_pbr::evict_rt(rt);
            crate::dock_themes::evict_luxury_hud_rt(rt);
        }
        self.dc_rt = None;
        self.slots.clear();
        self.slot_keys.clear();
        self.bounce_until.clear();
        self.pop_until.clear();
        self.last_app_click.clear();
        self.flashing_hwnds.clear();
        self.vol_osd_until = None;
        self.hover_dwell_since = None;
        self.hover_dwell_key.clear();
        self.stable_group_order.clear();
    }

    pub fn cleanup(&mut self) {
        self.icon_worker = None;
        self.icon_in_flight.clear();
        self.disable();
        self.lnk_target_cache.clear();
        self.tf_tip = None;
        self.tf_left = None;
        self.tf_left_key = (0, 0);
        self.tf_clock = None;
        self.tf_clock_key = (0, 0, 0);
        self.tf_clock_fit = None;
        self.tf_clock_fit_key = (0, 0, 0);
        self.tf_input = None;
        self.tf_input_sub = None;
        self.tf_mono = None;
        self.tf_tray = None;
        self.tf_tray_key = (0, 0);
        self.tf_top_bold = None;
        self.tf_top_reg = None;
        self.d2d = None;
        self.dw = None;
        self.wic = None;
    }

    pub fn sync(&mut self, cfg: &AppConfig) {
        if !cfg.mac_dock_enabled {
            if self.is_active() {
                self.disable();
            }
            return;
        }
        TRAY_OVERFLOW_ABORT.store(false, std::sync::atomic::Ordering::SeqCst);
        self.reconcile_monitors(true, cfg.secondary_display_enabled);
        self.dirty_windows = true;
        self.mark_dirty_paint();
        self.tick(cfg);
    }

    fn poll_trash_count(&mut self) {
        self.trash_items = self.trash_items_async.load(Ordering::Relaxed);
        if self.last_trash_poll.elapsed() < Duration::from_secs(8) {
            return;
        }
        if self
            .trash_poll_in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        self.last_trash_poll = Instant::now();
        let target = Arc::clone(&self.trash_items_async);
        let flag = Arc::clone(&self.trash_poll_in_flight);
        let _ = std::thread::Builder::new()
            .name("autumn-trash-poll".into())
            .spawn(move || {
                unsafe {
                    let mut rbi = SHQUERYRBINFO {
                        cbSize: size_of::<SHQUERYRBINFO>() as u32,
                        ..Default::default()
                    };
                    if SHQueryRecycleBinW(PCWSTR::null(), &mut rbi).is_ok() {
                        target.store(rbi.i64NumItems.max(0), Ordering::Relaxed);
                    }
                }
                flag.store(false, Ordering::Release);
            });
    }

    fn resolve_shortcut_target(&mut self, lnk_path: &str) -> String {
        let low = lnk_path.to_ascii_lowercase();
        if let Some(cached) = self.lnk_target_cache.get(&low) {
            return cached.clone();
        }
        let mut target = String::new();
        if low.ends_with(".lnk") {
            unsafe {
                if let Ok(link) = CoCreateInstance::<_, IShellLinkW>(
                    &ShellLink,
                    None,
                    CLSCTX_INPROC_SERVER,
                ) {
                    if let Ok(pf) = link.cast::<IPersistFile>() {
                        let wpath = to_wide(lnk_path);
                        if pf.Load(PCWSTR(wpath.as_ptr()), STGM_READ).is_ok() {
                            let mut buf = [0u16; 520];
                            let mut fd = WIN32_FIND_DATAW::default();
                            if link.GetPath(&mut buf, &mut fd, SLGP_RAWPATH.0 as u32).is_ok() {
                                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                                target = String::from_utf16_lossy(&buf[..end]).trim().to_string();
                            }
                            if target.is_empty()
                                || target.to_ascii_lowercase().contains("\\windowsapps\\")
                            {
                                if let Ok(ps) = link.cast::<IPropertyStore>() {
                                    const PKEY_AUMID: PROPERTYKEY = PROPERTYKEY {
                                        fmtid: windows::core::GUID::from_u128(
                                            0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3,
                                        ),
                                        pid: 5,
                                    };
                                    if let Ok(mut pv) = ps.GetValue(&PKEY_AUMID) {
                                        if let Ok(pw) = PropVariantToStringAlloc(&pv) {
                                            if !pw.is_null() {
                                                let aumid = pw
                                                    .to_string()
                                                    .unwrap_or_default()
                                                    .trim()
                                                    .to_string();
                                                CoTaskMemFree(Some(pw.0 as *const c_void));
                                                if !aumid.is_empty() {
                                                    target = format!("shell:AppsFolder\\{}", aumid);
                                                }
                                            }
                                        }
                                        let _ = PropVariantClear(&mut pv);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else {
            target = lnk_path.trim().to_string();
        }
        self.lnk_target_cache.insert(low, target.clone());
        target
    }

    fn rebuild_slots(&mut self, cfg: &AppConfig) -> bool {
        self.dirty_windows = false;
        self.last_full_sync = Instant::now();
        self.last_clock_bucket = clock_bucket(cfg);
        self.telemetry_visible = cfg.w_hud.mode == HudWingMode::AlwaysEnabled
            || (cfg.w_hud.mode == HudWingMode::InheritTheme
                && resolve_shelf_spec(cfg).layout == DockLayoutKind::HudConsoleDeck)
            || cfg.w_tray.net_style == TrayNetMeterStyle::LiveThroughputText;
        self.poll_trash_count();

        let mut pwr = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut pwr).is_ok() } {
            let prev_bat = self.tray_bat_pct;
            let prev_chg = self.tray_bat_charging;
            if pwr.BatteryFlag != 128 && pwr.BatteryLifePercent <= 100 {
                self.tray_bat_pct = Some(pwr.BatteryLifePercent);
                self.tray_bat_charging = pwr.ACLineStatus == 1;
            } else {
                self.tray_bat_pct = None;
                self.tray_bat_charging = false;
            }
            if !self.tray_bat_inited {
                self.tray_bat_inited = true;
                self.tray_anim.seed_battery(self.tray_bat_pct);
            } else if prev_bat != self.tray_bat_pct || prev_chg != self.tray_bat_charging {
                self.tray_anim.on_battery_change(self.tray_bat_pct, true);
                self.mark_dirty_paint();
            }
            if pwr.SystemStatusFlag > 0 {
                self.tray_bat_saver = true;
            }
        }

        let running_wins = collect_running_windows(&mut self.proc_cache, &mut self.hwnd_aumid_cache);
        let fg_hwnd = unsafe { GetForegroundWindow() };
        let fg_raw = fg_hwnd.0 as isize;
        let alive_hwnds: HashSet<isize> = running_wins.iter().map(|w| w.hwnd.0 as isize).collect();
        self.flashing_hwnds
            .retain(|raw| *raw != fg_raw && alive_hwnds.contains(raw));
        self.hwnd_aumid_cache.retain(|raw, _| alive_hwnds.contains(raw));

        let mut fg_name = String::new();
        for w in &running_wins {
            if w.hwnd == fg_hwnd {
                let p = pretty_app_name(&w.exe_path, &w.title, &w.aumid);
                let wt = w.title.trim();
                fg_name = if !wt.is_empty() && !wt.eq_ignore_ascii_case(&p) {
                    format!("{} - {}", p, wt)
                } else {
                    p
                };
                break;
            }
        }
        if fg_name.is_empty() {
            fg_name = "Desktop".to_string();
        }
        self.fg_full_title = fg_name.clone();
        self.fg_app_title = truncate_title(&fg_name, 22);

        let mut pinned_slots: Vec<DockSlotKind> = Vec::with_capacity(cfg.mac_dock_pinned.len());
        let mut matched_win_hwnds: HashSet<isize> = HashSet::new();

        for (pin_idx, app) in cfg.mac_dock_pinned.iter().enumerate() {
            if is_dock_spacer_pin(app) {
                pinned_slots.push(DockSlotKind::UserSpacer { pin_idx });
                continue;
            }
            let target_exe = self.resolve_shortcut_target(&app.path);
            let mut attached: Vec<WinEntry> = Vec::new();
            for w in &running_wins {
                if window_matches_pinned(&app.name, &app.path, &target_exe, w) {
                    let wkey = canonical_exe_name(&w.exe_path);
                    // For Windows File Explorer, never attach invisible/desktop shell frames
                    if wkey == "explorer.exe" && !is_explorer_folder_window(w.hwnd) {
                        continue;
                    }
                    attached.push(w.clone());
                    matched_win_hwnds.insert(w.hwnd.0 as isize);
                }
            }
            if !attached.is_empty() {
                let key = format!("pin:{}", app.path.to_ascii_lowercase());
                self.bounce_until.remove(&key);
                attached.sort_by_key(|w| w.hwnd.0 as usize);
            }
            pinned_slots.push(DockSlotKind::PinnedApp {
                name: app.name.clone(),
                path: app.path.clone(),
                windows: attached,
            });
        }

        // Group remaining running (opened & not pinned) windows on the right side of divider
        let mut group_order: Vec<String> = Vec::new();
        let mut groups: HashMap<String, (String, String, Vec<WinEntry>)> = HashMap::new();
        for w in running_wins {
            if matched_win_hwnds.contains(&(w.hwnd.0 as isize)) {
                continue;
            }
            let exe_name = canonical_exe_name(&w.exe_path);
            if exe_name == "explorer.exe" && !is_explorer_folder_window(w.hwnd) {
                continue;
            }
            let exe_low = w.exe_path.to_ascii_lowercase();
            let group_key = if !w.aumid.is_empty()
                && (w.exe_path.is_empty()
                    || exe_low.starts_with("shell:")
                    || exe_low.contains("\\windowsapps\\")
                    || exe_name == "applicationframehost.exe")
            {
                format!("aumid:{}", w.aumid.to_ascii_lowercase())
            } else if !w.exe_path.is_empty() {
                exe_low
            } else {
                format!("hwnd:{}", w.hwnd.0 as isize)
            };
            if let Some(entry) = groups.get_mut(&group_key) {
                entry.2.push(w);
            } else {
                let disp = pretty_app_name(&w.exe_path, &w.title, &w.aumid);
                let launch = if !w.aumid.is_empty()
                    && (w.exe_path.is_empty()
                        || w.exe_path.to_ascii_lowercase().contains("\\windowsapps\\")
                        || w.exe_path.to_ascii_lowercase().starts_with("shell:"))
                {
                    format!("shell:AppsFolder\\{}", w.aumid)
                } else {
                    w.exe_path.clone()
                };
                group_order.push(group_key.clone());
                groups.insert(group_key, (disp, launch, vec![w]));
            }
        }

        self.stable_group_order.retain(|k| groups.contains_key(k));
        for k in group_order {
            if !self.stable_group_order.contains(&k) {
                self.stable_group_order.push(k);
            }
        }
        let mut running_slots: Vec<DockSlotKind> = Vec::with_capacity(self.stable_group_order.len());
        for k in &self.stable_group_order {
            if let Some((name, exe_path, mut windows)) = groups.remove(k) {
                windows.sort_by_key(|w| w.hwnd.0 as usize);
                running_slots.push(DockSlotKind::RunningApp {
                    key: k.clone(),
                    name,
                    exe_path,
                    windows,
                });
            }
        }

        if !cfg.w_apps.show_icons && !cfg.w_apps.show_cards && !cfg.w_apps.show_indicators {
            pinned_slots.clear();
            running_slots.clear();
        }

        let spec = resolve_shelf_spec(cfg);
        let (time_str, date_str, hour24, minute, second) = format_dock_clock(cfg);
        let clock_slot = DockSlotKind::ClockModule {
            time_str,
            date_str,
            hour24,
            minute,
            second,
        };
        let is_vertical = matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
        let show_div = cfg.w_apps.show_separators;
        // 3-state Bar / Top Bar layout:
        // - Bar OFF (`!cfg.is_dock_bar_on()`): full all-in-one bottom dock (apps + `^` + tray + clock + trash + studio), no Top Bar.
        // - Bar ON + Top Bar ON (`cfg.is_clean_top_bar_active()`): Top Menu Bar + clean macOS bottom dock (apps + trash + studio only).
        // - Bar ON + Top Bar OFF (`cfg.is_dock_bar_on() && !cfg.is_clean_top_bar_active()`): no Top Bar, clean macOS bottom dock
        //   with ONLY `^` Show Hidden Icons moved onto the dock (no clock, no Wi-Fi/audio/battery tray cluster).
        let bar_mode = cfg.is_dock_bar_on();
        let top_bar_active = cfg.is_clean_top_bar_active();
        let show_clock = !cfg.w_clock.is_all_elements_off() && !bar_mode;
        let show_tray = cfg.w_tray.is_status_icons_any_on() && !bar_mode;
        let show_emoji = cfg.w_tray.show_emoji && (!bar_mode || !top_bar_active);
        let show_input = cfg.w_tray.show_input && (!bar_mode || !top_bar_active);
        if show_input {
            self.tray_input_tag = query_active_input_lang_tag(&self.panes);
        }
        let input_tag = self.tray_input_tag.clone();
        let show_hidden_tray = cfg.w_tray.show_hidden_chevron
            && if bar_mode {
                !top_bar_active && !cfg.is_dock_all_elements_off()
            } else {
                show_tray || !cfg.is_dock_all_elements_off()
            };
        let show_sliver = cfg.w_util.show_desktop_sliver && !cfg.w_util.is_all_elements_off();
        let has_tray_or_clock = show_hidden_tray || show_emoji || show_tray || show_input || show_clock;
        let has_right_cluster = has_tray_or_clock
            || cfg.w_util.show_trash
            || cfg.w_util.show_studio
            || show_sliver;
        let append_tray_clock = |dst: &mut Vec<DockSlotKind>| {
            if show_hidden_tray {
                dst.push(DockSlotKind::HiddenTrayChevron);
            }
            if show_emoji {
                dst.push(DockSlotKind::EmojiButton);
            }
            if show_tray {
                dst.push(DockSlotKind::TrayStatusCluster);
            }
            if show_input {
                dst.push(DockSlotKind::InputIndicator {
                    tag: input_tag.clone(),
                });
            }
            if show_clock {
                dst.push(clock_slot.clone());
            }
        };
        let mut new_slots: Vec<DockSlotKind> =
            Vec::with_capacity(pinned_slots.len() + running_slots.len() + 12);

        match spec.layout {
            DockLayoutKind::MultiIslandBar => {
                if cfg.tb_theme.is_clean_minimal() || cfg.tb_theme.supports_super_dock() {
                    // Authentic Windhawk 2-Island layout (`LiquidGlass2.png` & `DockLike.png`):
                    // Island 1: [Start + Pinned & Active Apps]  |  Island 2: [Unified Tray + Clock]
                    if cfg.w_util.show_start {
                        new_slots.push(DockSlotKind::StartLauncher);
                    }
                    let has_pinned = !pinned_slots.is_empty();
                    new_slots.extend(pinned_slots);
                    if !running_slots.is_empty() {
                        if show_div && has_pinned {
                            new_slots.push(DockSlotKind::Divider);
                        }
                        new_slots.extend(running_slots);
                    }
                    if has_tray_or_clock || cfg.w_util.show_trash || cfg.w_util.show_studio {
                        if !new_slots.is_empty() {
                            new_slots.push(DockSlotKind::IslandGap);
                        }
                        append_tray_clock(&mut new_slots);
                        if cfg.w_util.show_trash {
                            new_slots.push(DockSlotKind::TrashBin {
                                items: self.trash_items,
                            });
                        }
                        if cfg.w_util.show_studio {
                            new_slots.push(DockSlotKind::StudioLauncher);
                        }
                    }
                } else {
                    // Island 1: System Navigation Trio + Live Active App Status
                    if cfg.w_util.show_start {
                        new_slots.push(DockSlotKind::StartLauncher);
                    }
                    if cfg.w_util.show_search {
                        new_slots.push(DockSlotKind::SearchButton);
                    }
                    if cfg.w_util.show_taskview {
                        new_slots.push(DockSlotKind::TaskViewButton);
                    }
                    if !is_vertical && cfg.w_hud.show_active_app {
                        new_slots.push(DockSlotKind::ActiveAppChip {
                            title: truncate_title(&self.fg_app_title, 15),
                        });
                    }
                    if !pinned_slots.is_empty() || !running_slots.is_empty() {
                        if !new_slots.is_empty() {
                            new_slots.push(DockSlotKind::IslandGap);
                        }
                        // Island 2: Pinned & Active Windows Hub
                        let has_pinned = !pinned_slots.is_empty();
                        new_slots.extend(pinned_slots);
                        if !running_slots.is_empty() {
                            if show_div && has_pinned {
                                new_slots.push(DockSlotKind::Divider);
                            }
                            new_slots.extend(running_slots);
                        }
                    }
                    if has_tray_or_clock || cfg.w_util.show_trash || cfg.w_util.show_studio {
                        if !new_slots.is_empty() {
                            new_slots.push(DockSlotKind::IslandGap);
                        }
                        // Island 3: Hidden Tray Chevron + Optional Keys + Windows Tray + Clock + Trash + Studio
                        append_tray_clock(&mut new_slots);
                        if cfg.w_util.show_trash {
                            new_slots.push(DockSlotKind::TrashBin {
                                items: self.trash_items,
                            });
                        }
                        if cfg.w_util.show_studio {
                            new_slots.push(DockSlotKind::StudioLauncher);
                        }
                    }
                }
            }
            DockLayoutKind::FullEdgeTaskbar => {
                // Edge-to-edge Windows 11 taskbar supporting both Center (default) and Left alignment
                // while keeping System Tray + Clock pinned flush to the right monitor corner.
                let mut apps_group: Vec<DockSlotKind> =
                    Vec::with_capacity(pinned_slots.len() + running_slots.len() + 4);
                if cfg.w_util.show_start {
                    apps_group.push(DockSlotKind::StartLauncher);
                }
                if cfg.w_util.show_search {
                    apps_group.push(DockSlotKind::SearchButton);
                }
                if cfg.w_util.show_taskview {
                    apps_group.push(DockSlotKind::TaskViewButton);
                }
                let has_pinned = !pinned_slots.is_empty();
                apps_group.extend(pinned_slots);
                if !running_slots.is_empty() {
                    if show_div && has_pinned {
                        apps_group.push(DockSlotKind::Divider);
                    }
                    apps_group.extend(running_slots);
                }
                let has_apps = !apps_group.is_empty();
                if has_apps && !cfg.mac_dock_align_left {
                    new_slots.push(DockSlotKind::FlexSpacer);
                }
                new_slots.extend(apps_group);
                if has_apps {
                    new_slots.push(DockSlotKind::FlexSpacer);
                    if has_right_cluster && show_div {
                        new_slots.push(DockSlotKind::EndDivider);
                    }
                }
                if cfg.w_util.show_trash {
                    new_slots.push(DockSlotKind::TrashBin {
                        items: self.trash_items,
                    });
                }
                if cfg.w_util.show_studio {
                    new_slots.push(DockSlotKind::StudioLauncher);
                }
                append_tray_clock(&mut new_slots);
                if show_sliver {
                    new_slots.push(DockSlotKind::ShowDesktopSliver);
                }
            }
            DockLayoutKind::IndependentOrbs => {
                // Barless standalone tiles/bubbles floating directly over desktop + unified right tray capsule
                if cfg.w_util.show_start {
                    new_slots.push(DockSlotKind::StartLauncher);
                }
                let has_pinned = !pinned_slots.is_empty();
                new_slots.extend(pinned_slots);
                if !running_slots.is_empty() {
                    if show_div && has_pinned && !cfg.tb_theme.is_clean_minimal() {
                        new_slots.push(DockSlotKind::Divider);
                    }
                    new_slots.extend(running_slots);
                }
                if !new_slots.is_empty() && has_right_cluster {
                    if cfg.tb_theme.is_clean_minimal() || show_div {
                        new_slots.push(DockSlotKind::EndDivider);
                    }
                }
                append_tray_clock(&mut new_slots);
                if cfg.w_util.show_trash {
                    new_slots.push(DockSlotKind::TrashBin {
                        items: self.trash_items,
                    });
                }
                if cfg.w_util.show_studio {
                    new_slots.push(DockSlotKind::StudioLauncher);
                }
            }
            DockLayoutKind::InlineMorphRail => {
                if cfg.w_util.show_start {
                    new_slots.push(DockSlotKind::StartLauncher);
                }
                if cfg.w_util.show_search {
                    new_slots.push(DockSlotKind::SearchButton);
                }
                let has_pinned = !pinned_slots.is_empty();
                new_slots.extend(pinned_slots);
                if !running_slots.is_empty() {
                    if show_div && has_pinned {
                        new_slots.push(DockSlotKind::Divider);
                    }
                    new_slots.extend(running_slots);
                }
                if show_div && !new_slots.is_empty() && has_right_cluster {
                    new_slots.push(DockSlotKind::EndDivider);
                }
                append_tray_clock(&mut new_slots);
                if cfg.w_util.show_trash {
                    new_slots.push(DockSlotKind::TrashBin {
                        items: self.trash_items,
                    });
                }
                if cfg.w_util.show_studio {
                    new_slots.push(DockSlotKind::StudioLauncher);
                }
            }
            DockLayoutKind::HudConsoleDeck => {
                if cfg.w_util.show_start {
                    new_slots.push(DockSlotKind::StartLauncher);
                }
                if cfg.w_util.show_search {
                    new_slots.push(DockSlotKind::SearchButton);
                }
                if cfg.w_util.show_taskview {
                    new_slots.push(DockSlotKind::TaskViewButton);
                }
                let has_pinned = !pinned_slots.is_empty();
                new_slots.extend(pinned_slots);
                if !running_slots.is_empty() {
                    if show_div && has_pinned {
                        new_slots.push(DockSlotKind::Divider);
                    }
                    new_slots.extend(running_slots);
                }
                if show_div && !new_slots.is_empty() && has_right_cluster {
                    new_slots.push(DockSlotKind::EndDivider);
                }
                append_tray_clock(&mut new_slots);
                if cfg.w_util.show_trash {
                    new_slots.push(DockSlotKind::TrashBin {
                        items: self.trash_items,
                    });
                }
                if cfg.w_util.show_studio {
                    new_slots.push(DockSlotKind::StudioLauncher);
                }
                if show_sliver {
                    new_slots.push(DockSlotKind::ShowDesktopSliver);
                }
            }
            DockLayoutKind::FishEyeShelf => {
                if cfg.w_util.show_start {
                    new_slots.push(DockSlotKind::StartLauncher);
                }
                let has_pinned = !pinned_slots.is_empty();
                new_slots.extend(pinned_slots);
                if !running_slots.is_empty() {
                    if show_div && has_pinned {
                        new_slots.push(DockSlotKind::Divider);
                    }
                    new_slots.extend(running_slots);
                }
                if show_div && !new_slots.is_empty() && has_right_cluster {
                    new_slots.push(DockSlotKind::EndDivider);
                }
                append_tray_clock(&mut new_slots);
                if cfg.w_util.show_trash {
                    new_slots.push(DockSlotKind::TrashBin {
                        items: self.trash_items,
                    });
                }
                if cfg.w_util.show_studio {
                    new_slots.push(DockSlotKind::StudioLauncher);
                }
            }
        }
        let changed = self.slots != new_slots;
        if changed || self.slot_keys.len() != new_slots.len() {
            self.slot_keys = build_unique_slot_keys(&new_slots);
            // Keep per-pane animation state maps strictly bounded under heavy app open/close churn
            let max_entries = self.slot_keys.len() + 24;
            for p in &mut self.panes {
                if p.cur_scales.len() > max_entries {
                    p.cur_scales.retain(|k, _| self.slot_keys.iter().any(|sk| sk == k));
                }
                if p.slot_expands.len() > max_entries {
                    p.slot_expands.retain(|k, _| self.slot_keys.iter().any(|sk| sk == k));
                }
            }
        }
        self.slots = new_slots;
        changed
    }

    pub fn tick(&mut self, cfg: &AppConfig) {
        if !cfg.mac_dock_enabled {
            return;
        }
        if self.panes.is_empty() {
            self.reconcile_monitors(true, cfg.secondary_display_enabled);
            if self.panes.is_empty() {
                return;
            }
        }
        self.telemetry_visible = cfg.w_hud.mode == HudWingMode::AlwaysEnabled
            || (cfg.w_hud.mode == HudWingMode::InheritTheme
                && resolve_shelf_spec(cfg).layout == DockLayoutKind::HudConsoleDeck)
            || cfg.w_tray.net_style == TrayNetMeterStyle::LiveThroughputText;
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.004, 0.05);
        self.last_tick = now;
        let has_flashes = !self.flashing_hwnds.is_empty();
        let any_hover = cfg.tb_hover_react && self.panes.iter().any(|p| p.hover_mix > 0.01);
        let ambient_live = is_ambient_animated_cfg(cfg);
        let dock_fx_enabled = cfg.tb_show_fx
            && cfg.tb_viz_style != crate::config::TaskbarVizStyle::Off;
        if dock_fx_enabled {
            let allow_amb = cfg.tb_ambient_anim && cfg.tb_viz_style.is_ambient_live();
            self.dock_viz
                .update_from_raw(&self.dock_audio_bands, dt, allow_amb);
            let (hx, hy, hin, bw, bh) = self
                .panes
                .iter()
                .find(|p| p.window_shown && p.hover_mix > 0.01)
                .map(|p| {
                    let w = (p.shelf_rect.right - p.shelf_rect.left).max(40) as f32;
                    let h = (p.shelf_rect.bottom - p.shelf_rect.top).max(24) as f32;
                    (p.cursor_axis_norm, 0.5f32, p.cursor_in_dock, w, h)
                })
                .unwrap_or((0.5, 0.5, false, 640.0, 56.0));
            self.dock_viz.step_hover_physics(
                cfg.tb_viz_style,
                dt,
                hx,
                hy,
                hin,
                cfg.tb_hover_react,
                bw,
                bh,
            );
            if self.dock_viz.has_energy() || allow_amb {
                let min_gap = Duration::from_millis(
                    cfg.anim_frame_ms().saturating_sub(2).max(6) as u64,
                );
                if now.duration_since(self.last_ambient_paint) >= min_gap {
                    self.last_ambient_paint = now;
                    for pane in &mut self.panes {
                        if pane.window_shown && pane.slide_t > 0.25 {
                            pane.dirty_paint = true;
                        }
                    }
                }
            }
        } else if self.dock_viz.has_energy() {
            self.dock_viz = crate::taskbar_styler::VizSnapshot::default();
        }
        if any_hover || ambient_live || has_flashes {
            self.dock_anim_phase = (self.dock_anim_phase + dt * 1.45) % 628.3185;
            if ambient_live || has_flashes {
                let min_gap = Duration::from_millis(
                    cfg.anim_frame_ms().saturating_sub(2).max(6) as u64,
                );
                if now.duration_since(self.last_ambient_paint) >= min_gap {
                    self.last_ambient_paint = now;
                    for pane in &mut self.panes {
                        if pane.window_shown && pane.slide_t > 0.25 {
                            pane.dirty_paint = true;
                        }
                    }
                }
            }
        }
        if let Some(until) = self.vol_osd_until {
            if until <= now {
                self.vol_osd_until = None;
                self.mark_dirty_paint();
            }
        }
        let (bat_chg, bat_low) = self.dock_tray_shimmer_state(cfg);
        if self.tray_anim.step(
            dt,
            self.tray_vol_muted,
            bat_chg,
            bat_low,
            cfg.tb_ambient_anim && cfg.w_tray.battery_style != TrayBatteryMeterStyle::Hidden,
        ) {
            for pane in &mut self.panes {
                if pane.window_shown && pane.slide_t > 0.25 {
                    pane.dirty_paint = true;
                }
            }
        }

        let cur_bucket = clock_bucket(cfg);
        if self.dirty_windows
            || now.duration_since(self.last_full_sync) >= self.fallback_full_sync_interval()
        {
            let was_dirty = self.dirty_windows;
            self.reconcile_monitors(true, cfg.secondary_display_enabled);
            let slots_changed = self.rebuild_slots(cfg);
            if was_dirty || slots_changed {
                self.mark_dirty_paint();
            }
        } else if cur_bucket != self.last_clock_bucket {
            self.last_clock_bucket = cur_bucket;
            let (time_str, date_str, hour24, minute, second) = format_dock_clock(cfg);
            for slot in &mut self.slots {
                if let DockSlotKind::ClockModule {
                    time_str: ref mut ts,
                    date_str: ref mut ds,
                    hour24: ref mut h,
                    minute: ref mut m,
                    second: ref mut s,
                } = slot
                {
                    *ts = time_str.clone();
                    *ds = date_str.clone();
                    *h = hour24;
                    *m = minute;
                    *s = second;
                }
            }
            self.mark_dirty_paint();
        }

        let mut pt = POINT::default();
        let got_cursor = unsafe { GetCursorPos(&mut pt).is_ok() };

        // Purge expired bounce/pop timers cleanly after panes have sampled them on previous frames
        let mut panes = std::mem::take(&mut self.panes);
        for pane in &mut panes {
            self.tick_pane(pane, cfg, pt, got_cursor, dt, now);
            self.tick_top_bar_pane(pane, cfg, pt, got_cursor);
        }
        self.panes = panes;
        self.bounce_until.retain(|_, &mut t| t > now);
        self.pop_until.retain(|_, &mut t| t > now);
    }

    fn tick_pane(
        &mut self,
        pane: &mut DockMonitorPane,
        cfg: &AppConfig,
        pt: POINT,
        got_cursor: bool,
        dt: f32,
        now: Instant,
    ) {
        if pane.hwnd.0.is_null() {
            return;
        }
        pane.update_dpi();
        let u = pane.dpi_u;
        let (spec, is_vertical, base_sz, shelf_cross, edge_gap, hud_wing_h) =
            dock_cross_metrics(cfg, u);
        let user_gap = (cfg.w_shelf.icon_gap_px.min(24) as f32) * u;
        let gap = if cfg.tb_theme.is_clean_minimal() {
            user_gap
        } else {
            match spec.layout {
                DockLayoutKind::IndependentOrbs => (user_gap + 4.0 * u).max(2.0 * u),
                DockLayoutKind::HudConsoleDeck => (user_gap + 2.0 * u).max(1.0 * u),
                _ => user_gap,
            }
        };
        let frame_pad = (cfg.w_shelf.frame_pad_px.min(20) as f32) * u;
        let pad_span = match spec.layout {
            DockLayoutKind::IndependentOrbs => frame_pad + 4.0 * u,
            DockLayoutKind::FullEdgeTaskbar => frame_pad + 3.0 * u,
            _ => (frame_pad + 2.5 * u).max(2.0 * u),
        };
        let right_pad_span = if spec.layout == DockLayoutKind::FullEdgeTaskbar {
            2.0 * u
        } else if spec.layout == DockLayoutKind::HudConsoleDeck {
            (frame_pad + 10.0 * u).max(8.0 * u)
        } else {
            pad_span
        };
        let mon_w = (pane.mon_rect.right - pane.mon_rect.left) as f32;
        let mon_h = (pane.mon_rect.bottom - pane.mon_rect.top) as f32;
        let mon_cross = if is_vertical { mon_w } else { mon_h };
        let max_scale = dock_safe_max_scale(cfg, &spec, base_sz, mon_cross, u);
        let (inline_pill_w, inline_title_chars, inline_short_chars) =
            dock_inline_label_metrics(cfg.w_apps.label_font_size_px, u);
        let mag_radius = base_sz * 3.05;

        let docked_open = pane.window_shown && pane.slide_t >= 0.12;
        let stacked_bottom = cfg.is_bottom_stacked_top_bar();
        let stacked_lift_px = stacked_bottom_bar_lift_px(cfg, u);
        let in_band = got_cursor
            && docked_open
            && pane.is_point_in_dock_band(pt, cfg.mac_dock_edge, spec.layout, hud_wing_h, u);
        let in_stacked_bar = stacked_bottom
            && (self.top_popover.visible
                || (got_cursor
                    && (pane.top_shown || docked_open)
                    && pt.x >= pane.mon_rect.left
                    && pt.x <= pane.mon_rect.right
                    && pt.y >= pane.mon_rect.bottom - stacked_lift_px - (10.0 * u).round() as i32
                    && pt.y <= pane.mon_rect.bottom));
        let thumb_owned = self.thumb_owner_hwnd == pane.hwnd;
        let in_thumb = thumb_owned && got_cursor && docked_open && self.thumb_popup.contains_point(pt);
        let in_bridge = thumb_owned && got_cursor && docked_open && self.thumb_popup.in_bridge(pt);
        if got_cursor {
            let was_in = pane.cursor_in_dock;
            pane.cursor_in_dock = in_band;
            if in_band {
                if !was_in || pane.hover_entered_at.is_none() {
                    pane.hover_entered_at = Some(now);
                    pane.tooltip_shown_after_dwell = false;
                }
            } else {
                pane.hover_entered_at = None;
                pane.tooltip_shown_after_dwell = false;
            }
            if in_band || in_thumb || in_bridge || in_stacked_bar {
                pane.last_inside_time = Some(now);
            }
        }

        let game_fs = cfg.game_mode_pause && is_fullscreen_game_on_monitor(pane.mon_rect);
        let on_edge = !game_fs
            && got_cursor
            && is_point_on_dock_reveal_edge(
                pt,
                pane.mon_rect,
                pane.shelf_rect,
                cfg.mac_dock_edge,
                u,
            );
        let want_visible = if game_fs {
            false
        } else {
            match cfg.mac_dock_hide {
                MacDockHideMode::AlwaysVisible => true,
                MacDockHideMode::StealthHide => false,
                MacDockHideMode::HoverReveal => {
                    self.menu_open
                        || on_edge
                        || (docked_open && (in_band || in_thumb || in_bridge || in_stacked_bar))
                }
                MacDockHideMode::SmartAutoHide => {
                    !has_maximized_or_fullscreen_on_monitor(pane.mon_rect)
                        || self.menu_open
                        || on_edge
                        || (docked_open && (in_band || in_thumb || in_bridge || in_stacked_bar))
                }
            }
        };

        let mut lerping = false;
        let target_slide = if want_visible { 1.0 } else { 0.0 };
        if !pane.dock_inited || game_fs {
            pane.slide_t = target_slide;
            pane.dock_inited = true;
            if game_fs {
                pane.dirty_paint = false;
            }
        } else if (pane.slide_t - target_slide).abs() > 0.002 {
            let k = 1.0 - (-dt * 14.0).exp();
            pane.slide_t += (target_slide - pane.slide_t) * k;
            if (pane.slide_t - target_slide).abs() < 0.006 {
                pane.slide_t = target_slide;
            }
            pane.dirty_paint = true;
            lerping = true;
        } else {
            pane.slide_t = target_slide;
        }

        if pane.slide_t <= 0.005 && !want_visible {
            if thumb_owned {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
            }
            if self.hover_dwell_pane == pane.hwnd {
                self.hover_dwell_pane = HWND::default();
                self.hover_dwell_since = None;
                self.hover_dwell_key.clear();
            }
            if pane.window_shown {
                pane.liquid_backdrop.hide();
                unsafe {
                    let _ = ShowWindow(pane.hwnd, SW_HIDE);
                }
                pane.window_shown = false;
            }
            pane.hover_mix = 0.0;
            pane.hovered_idx = None;
            pane.hover_entered_at = None;
            pane.tooltip_shown_after_dwell = false;
            pane.motion_active = false;
            return;
        }

        let target_hover = if cfg.tb_hover_react
            && (pane.cursor_in_dock || in_thumb || in_bridge)
            && pane.slide_t > 0.45
        {
            1.0
        } else {
            0.0
        };
        if (pane.hover_mix - target_hover).abs() > 0.003 {
            let k = 1.0 - (-dt * 14.5).exp();
            pane.hover_mix += (target_hover - pane.hover_mix) * k;
            if (pane.hover_mix - target_hover).abs() < 0.005 {
                pane.hover_mix = target_hover;
            }
            pane.dirty_paint = true;
            lerping = true;
        } else {
            pane.hover_mix = target_hover;
        }

        // Vertical dock tooltip dwell guard: brief 110ms dwell prevents tooltips from flashing
        // over active apps when a user briefly passes near the right/left screen edge.
        if is_vertical && pane.cursor_in_dock && !self.menu_open && cfg.tb_hover_react {
            if !pane.tooltip_shown_after_dwell {
                if vertical_tooltip_ready(cfg.mac_dock_edge, pane.cursor_in_dock, pane.hover_entered_at, now) {
                    pane.tooltip_shown_after_dwell = true;
                    pane.dirty_paint = true;
                } else {
                    lerping = true;
                }
            }
        } else if !is_vertical {
            pane.tooltip_shown_after_dwell = pane.cursor_in_dock;
        }

        if pane.click_ripple_t < 1.0 {
            pane.click_ripple_t = (pane.click_ripple_t + dt * 1.25).min(1.0);
            pane.dirty_paint = true;
            lerping = true;
        }

        let mon_span = if is_vertical { mon_h } else { mon_w };
        let headroom = base_sz * (max_scale - 1.0) * 1.24 + hud_wing_h + 52.0 * u;
        let tip_extra = (cfg.w_apps.label_font_size_px.clamp(10, 20) as f32 - 12.0).max(0.0);
        let tip_cross = if is_vertical {
            (164.0 + tip_extra * 14.0) * u
        } else {
            (42.0 + tip_extra * 1.6) * u
        };

        let fg_hwnd = unsafe { GetForegroundWindow() };
        let divider_w = 10.0 * u;
        let air_gap = 18.0 * u;
        let island_gap_w = pad_span + air_gap + pad_span;

        let base_slot_width = |s: &DockSlotKind| -> (f32, bool, bool) {
            match s {
                DockSlotKind::Divider | DockSlotKind::EndDivider => (divider_w, true, false),
                DockSlotKind::IslandGap => (island_gap_w, false, true),
                DockSlotKind::FlexSpacer => (8.0 * u, false, true),
                DockSlotKind::UserSpacer { .. } => {
                    ((base_sz * 0.56).clamp(16.0 * u, 48.0 * u), false, false)
                }
                DockSlotKind::SearchButton | DockSlotKind::TaskViewButton => {
                    (base_sz * 0.86, false, false)
                }
                DockSlotKind::HiddenTrayChevron => {
                    if is_vertical {
                        (26.0 * u, false, false)
                    } else {
                        let base_chv = if spec.layout == DockLayoutKind::IndependentOrbs {
                            28.0
                        } else {
                            26.0
                        };
                        (base_chv * dock_clock_icon_scale(cfg) * u, false, false)
                    }
                }
                DockSlotKind::EmojiButton => {
                    if is_vertical {
                        (base_sz.min(34.0 * u).max(28.0 * u), false, false)
                    } else {
                        ((28.0 * dock_clock_icon_scale(cfg)).clamp(22.0, 68.0) * u, false, false)
                    }
                }
                DockSlotKind::InputIndicator { .. } => {
                    if is_vertical {
                        (base_sz.min(36.0 * u).max(28.0 * u), false, false)
                    } else {
                        let sc = dock_clock_icon_scale(cfg)
                            * (cfg.w_clock.font_scale_pct.clamp(75, 135) as f32 / 100.0);
                        ((42.0 * sc).clamp(32.0, 96.0) * u, false, false)
                    }
                }
                DockSlotKind::TrayStatusCluster => {
                    let span = tray_cluster_slot_span_cfg(
                        is_vertical,
                        base_sz,
                        self.tray_bat_pct.is_some(),
                        cfg,
                        u,
                    );
                    (span, false, false)
                }
                DockSlotKind::ActiveAppChip { .. } => {
                    if is_vertical {
                        (base_sz, false, false)
                    } else {
                        let extra_lbl =
                            (cfg.w_apps.label_font_size_px.clamp(10, 20) as f32 - 12.0).max(0.0)
                                * 6.0;
                        ((114.0 + extra_lbl) * u, false, false)
                    }
                }
                DockSlotKind::ClockModule { .. } => {
                    if is_vertical {
                        (base_sz, false, false)
                    } else {
                        (dock_clock_slot_span(cfg, u), false, false)
                    }
                }
                DockSlotKind::ShowDesktopSliver => {
                    if is_vertical { (12.0 * u, false, false) } else { (10.0 * u, false, false) }
                }
                DockSlotKind::PinnedApp { windows, .. }
                | DockSlotKind::RunningApp { windows, .. } => {
                    let is_act = windows.iter().any(|w| w.hwnd == fg_hwnd);
                    let want_wide = !is_vertical
                        && !windows.is_empty()
                        && match cfg.w_apps.label_mode {
                            DockRunningLabelMode::AllRunningApps => true,
                            DockRunningLabelMode::ActiveAppOnly => is_act,
                            DockRunningLabelMode::IconOnly | DockRunningLabelMode::HoverExpandMorph => false,
                            DockRunningLabelMode::InheritTheme => {
                                spec.layout == DockLayoutKind::FullEdgeTaskbar
                                    && !cfg.tb_theme.is_clean_minimal()
                                    && !cfg.tb_theme.supports_super_dock()
                            }
                        };
                    if want_wide {
                        (inline_pill_w.max(base_sz * 1.45), false, false)
                    } else {
                        (base_sz, false, false)
                    }
                }
                _ => (base_sz, false, false),
            }
        };

        // Helper closure check: add normal inter-slot gap only between adjacent real/divider items
        let has_gap_after = |idx: usize, slots: &[DockSlotKind]| -> bool {
            let Some(next) = slots.get(idx + 1) else {
                return false;
            };
            !matches!(
                slots[idx],
                DockSlotKind::IslandGap | DockSlotKind::FlexSpacer
            ) && !matches!(next, DockSlotKind::IslandGap | DockSlotKind::FlexSpacer)
        };

        // Step 1: Compute resting centers centered around 0
        let split_gap_idx = if spec.layout == DockLayoutKind::MultiIslandBar {
            self.slots
                .iter()
                .rposition(|s| matches!(s, DockSlotKind::IslandGap))
        } else {
            None
        };
        let split_tray_right_active = cfg.mac_dock_split_tray_right
            && spec.layout == DockLayoutKind::MultiIslandBar
            && !is_vertical
            && !cfg.is_dock_bar_on()
            && split_gap_idx.is_some();
        let split_corner_margin = (cfg.w_shelf.edge_margin_px.max(6) as f32) * u;
        let floating_left_align = !is_vertical
            && spec.layout != DockLayoutKind::FullEdgeTaskbar
            && !split_tray_right_active
            && cfg.mac_dock_align_left;
        let floating_centered = spec.layout != DockLayoutKind::FullEdgeTaskbar
            && !split_tray_right_active
            && !floating_left_align;

        let mut rest_widths = Vec::with_capacity(self.slots.len());
        let mut rest_is_div = Vec::with_capacity(self.slots.len());
        let mut rest_is_sp = Vec::with_capacity(self.slots.len());
        let mut rest_total = pad_span + right_pad_span;
        let mut flex_indices: Vec<usize> = Vec::with_capacity(2);
        for (idx, s) in self.slots.iter().enumerate() {
            let (w, is_d, is_s) = base_slot_width(s);
            if matches!(s, DockSlotKind::FlexSpacer) {
                flex_indices.push(idx);
            }
            rest_widths.push(w);
            rest_is_div.push(is_d);
            rest_is_sp.push(is_s);
            rest_total += w;
            if has_gap_after(idx, &self.slots) {
                rest_total += gap;
            }
        }
        if flex_indices.len() == 1 {
            let fi = flex_indices[0];
            let extra = (mon_span - rest_total).max(0.0);
            rest_widths[fi] += extra;
            rest_total += extra;
        } else if flex_indices.len() >= 2 {
            let fl = flex_indices[0];
            let fr = *flex_indices.last().unwrap();
            let mut apps_w = 0.0f32;
            for i in (fl + 1)..fr {
                apps_w += rest_widths[i];
                if i + 1 < fr && has_gap_after(i, &self.slots) {
                    apps_w += gap;
                }
            }
            let mut right_w = 0.0f32;
            for i in (fr + 1)..self.slots.len() {
                right_w += rest_widths[i];
                if has_gap_after(i, &self.slots) {
                    right_w += gap;
                }
            }
            let min_flex = 4.0 * u;
            let avail = (mon_span - pad_span - right_pad_span - apps_w - right_w)
                .max(min_flex * 2.0);
            let ideal_left = ((mon_span - apps_w) * 0.5 - pad_span).max(min_flex);
            let max_left = (avail - min_flex).max(min_flex);
            let left_w = ideal_left.clamp(min_flex, max_left);
            let right_flex_w = (avail - left_w).max(min_flex);
            rest_total = rest_total - rest_widths[fl] - rest_widths[fr] + left_w + right_flex_w;
            rest_widths[fl] = left_w;
            rest_widths[fr] = right_flex_w;
        }
        let max_mon_span = if spec.layout == DockLayoutKind::FullEdgeTaskbar {
            mon_span
        } else if split_tray_right_active || floating_left_align {
            (mon_span - split_corner_margin * 2.0).max(64.0)
        } else {
            mon_span - 16.0 * u
        };
        let mut rest_fit_widths = rest_widths.clone();
        let mut rest_fit_total = rest_total;
        if rest_fit_total > max_mon_span {
            rest_fit_total = compress_wide_app_slots_for_span(
                &self.slots,
                &mut rest_fit_widths,
                base_sz,
                rest_fit_total,
                max_mon_span,
            );
            // When oversized Clock/Tray/Input modules (`96px`) force app icons to shrink,
            // trim excess module scale above a comfortable floor before shrinking all apps equally.
            if rest_fit_total > max_mon_span {
                let mut overflow = rest_fit_total - max_mon_span;
                for (i, s) in self.slots.iter().enumerate() {
                    if overflow <= 0.5 {
                        break;
                    }
                    let floor_w = match s {
                        DockSlotKind::ClockModule { .. } => (136.0 * u * 1.28).min(rest_fit_widths[i]),
                        DockSlotKind::TrayStatusCluster => (96.0 * u * 1.25).min(rest_fit_widths[i]),
                        _ => continue,
                    };
                    let avail = (rest_fit_widths[i] - floor_w).max(0.0);
                    let take = avail.min(overflow);
                    if take > 0.01 {
                        rest_fit_widths[i] -= take;
                        rest_fit_total -= take;
                        overflow -= take;
                    }
                }
            }
        }
        let (rest_fit_k, base_spare_span, eff_shelf_cross) = compute_static_rest_fit_metrics(
            rest_fit_total,
            max_mon_span,
            shelf_cross,
            base_sz,
            u,
        );
        pane.last_eff_shelf_cross = eff_shelf_cross;
        let eff_max_scale = if rest_fit_k < 0.999 {
            dock_safe_max_scale(cfg, &spec, (base_sz * rest_fit_k).max(20.0 * u), mon_cross, u)
        } else {
            max_scale
        };
        let flex_slack: f32 = flex_indices
            .iter()
            .map(|&fi| (rest_fit_widths[fi] - 6.0 * u).max(0.0) * rest_fit_k)
            .sum();
        let hover_spare_span = base_spare_span + flex_slack;

        let mon_w_i = (pane.mon_rect.right - pane.mon_rect.left).max(64);
        let mon_h_i = (pane.mon_rect.bottom - pane.mon_rect.top).max(64);
        let mon_span_i = if is_vertical { mon_h_i } else { mon_w_i };
        let canvas_cross = (edge_gap + shelf_cross + headroom + tip_cross).round() as i32;
        let canvas_span = if floating_centered {
            let extra_margin = if is_vertical { 140.0 * u } else { 220.0 * u };
            let raw = ((rest_fit_total * max_scale.max(1.0) + extra_margin).ceil() as i32)
                .clamp(448.min(mon_span_i), mon_span_i);
            let bucket = (((raw + 127) / 128) * 128).min(mon_span_i);
            let kept = if pane.last_canvas_span >= bucket && pane.last_canvas_span <= bucket + 256 {
                pane.last_canvas_span.min(mon_span_i)
            } else {
                bucket
            };
            pane.last_canvas_span = kept;
            kept
        } else {
            pane.last_canvas_span = mon_span_i;
            mon_span_i
        };
        let canvas_w = if is_vertical { canvas_cross } else { canvas_span };
        let canvas_h = if is_vertical { canvas_span } else { canvas_cross };
        let canvas_l = match cfg.mac_dock_edge {
            MacDockEdge::Right => pane.mon_rect.right - canvas_w,
            MacDockEdge::Left => pane.mon_rect.left,
            MacDockEdge::Bottom | MacDockEdge::Top => {
                if floating_centered {
                    pane.mon_rect.left + (mon_w_i - canvas_w) / 2
                } else {
                    pane.mon_rect.left
                }
            }
        };
        let canvas_t = match cfg.mac_dock_edge {
            MacDockEdge::Bottom => pane.mon_rect.bottom - canvas_h - stacked_lift_px,
            MacDockEdge::Top => pane.mon_rect.top,
            MacDockEdge::Left | MacDockEdge::Right => {
                if floating_centered {
                    pane.mon_rect.top + (mon_h_i - canvas_h) / 2
                } else {
                    pane.mon_rect.top
                }
            }
        };
        pane.canvas_rect = RECT {
            left: canvas_l,
            top: canvas_t,
            right: canvas_l + canvas_w,
            bottom: canvas_t + canvas_h,
        };

        let mut rest_centers = Vec::with_capacity(self.slots.len());
        if let (true, Some(sgi)) = (split_tray_right_active, split_gap_idx) {
            let mut apps_r_w = 0.0f32;
            for i in 0..sgi {
                apps_r_w += rest_fit_widths[i];
                if i + 1 < sgi && has_gap_after(i, &self.slots) {
                    apps_r_w += gap;
                }
            }
            let mut tray_r_w = 0.0f32;
            for i in (sgi + 1)..self.slots.len() {
                tray_r_w += rest_fit_widths[i];
                if has_gap_after(i, &self.slots) {
                    tray_r_w += gap;
                }
            }
            let k = rest_fit_k.max(0.1);
            let apps_isl_px = (apps_r_w + pad_span * 2.0) * k;
            let tray_isl_px = (tray_r_w + pad_span * 2.0) * k;
            let min_air_px = 14.0 * u;
            let tray_left_px =
                (mon_span - split_corner_margin - tray_isl_px).max(split_corner_margin);
            let max_apps_left_px =
                (tray_left_px - min_air_px - apps_isl_px).max(split_corner_margin);
            let apps_left_px = if cfg.mac_dock_align_left {
                split_corner_margin
            } else {
                ((mon_span - apps_isl_px) * 0.5).clamp(split_corner_margin, max_apps_left_px)
            };
            let mut cur_r = (apps_left_px - mon_span * 0.5) / k + pad_span;
            let tray_cur_r = (tray_left_px - mon_span * 0.5) / k + pad_span;
            for (idx, &w) in rest_fit_widths.iter().enumerate() {
                if idx == sgi {
                    rest_centers.push((cur_r + tray_cur_r) * 0.5);
                    cur_r = tray_cur_r;
                    continue;
                }
                rest_centers.push(cur_r + w * 0.5);
                cur_r += w;
                if has_gap_after(idx, &self.slots) {
                    cur_r += gap;
                }
            }
        } else {
            let mut cursor_r = if floating_left_align {
                (split_corner_margin - mon_span * 0.5) / rest_fit_k.max(0.1) + pad_span
            } else {
                -rest_fit_total * 0.5 + pad_span
            };
            for (idx, &w) in rest_fit_widths.iter().enumerate() {
                rest_centers.push(cursor_r + w * 0.5);
                cursor_r += w;
                if has_gap_after(idx, &self.slots) {
                    cursor_r += gap;
                }
            }
        }

        // Pointer in canvas space and static rest space (never divided by oscillating
        // `last_dock_span`, so a stationary cursor never creates a wave feedback loop!).
        let dock_center_axis = if is_vertical {
            pane.mon_rect.top as f32 + mon_h * 0.5
        } else {
            pane.mon_rect.left as f32 + mon_w * 0.5
        };
        let cursor_axis_raw = if is_vertical { pt.y as f32 } else { pt.x as f32 };
        let cursor_local_main = if is_vertical {
            (pt.y - pane.canvas_rect.top) as f32
        } else {
            (pt.x - pane.canvas_rect.left) as f32
        };
        let mouse_rel = cursor_axis_raw - dock_center_axis;
        let raw_cursor_rest = mouse_rel / rest_fit_k.max(0.1);
        // Smooth cursor axis with a tiny 1.5px deadzone while hovering so high-DPI mouse sensor
        // micro-noise never causes FishEye magnification waves to tremble/jitter while stationary.
        let cursor_rest = if pane.cursor_in_dock {
            match pane.smooth_cursor_rest {
                Some(prev) => {
                    let diff = raw_cursor_rest - prev;
                    if diff.abs() <= 1.5 * u {
                        prev
                    } else {
                        let k_c = 1.0 - (-dt * 34.0).exp();
                        let next = prev + diff * k_c;
                        let settled = if (raw_cursor_rest - next).abs() < 0.35 * u {
                            raw_cursor_rest
                        } else {
                            pane.dirty_paint = true;
                            lerping = true;
                            next
                        };
                        pane.smooth_cursor_rest = Some(settled);
                        settled
                    }
                }
                None => {
                    pane.smooth_cursor_rest = Some(raw_cursor_rest);
                    raw_cursor_rest
                }
            }
        } else {
            if pane.hover_mix <= 0.01 {
                pane.smooth_cursor_rest = None;
            }
            pane.smooth_cursor_rest.unwrap_or(raw_cursor_rest)
        };

        // Precompute hovered index cleanly for non-fisheye layouts using live slot spans
        // with small boundary hysteresis for the active hovered slot to prevent seam flicker.
        let prev_layout_matches = pane.layout.len() == self.slots.len();
        let mut non_wave_hover: Option<usize> = None;
        if spec.layout != DockLayoutKind::FishEyeShelf && pane.cursor_in_dock {
            if prev_layout_matches {
                if let Some(prev_h) = pane.hovered_idx {
                    if let Some(prev) = pane.layout.get(prev_h) {
                        if !prev.is_divider && !prev.is_spacer {
                            let hyst = gap * 0.45 + 1.5 * u;
                            let (lo, hi) = if is_vertical {
                                (prev.slot_rect.top - hyst, prev.slot_rect.bottom + hyst)
                            } else {
                                (prev.slot_rect.left - hyst, prev.slot_rect.right + hyst)
                            };
                            if cursor_local_main >= lo && cursor_local_main <= hi {
                                non_wave_hover = Some(prev_h);
                            }
                        }
                    }
                }
                if non_wave_hover.is_none() {
                    for (idx, prev) in pane.layout.iter().enumerate() {
                        if prev.is_divider || prev.is_spacer {
                            continue;
                        }
                        let (lo, hi) = if is_vertical {
                            (prev.slot_rect.top - gap * 0.45, prev.slot_rect.bottom + gap * 0.45)
                        } else {
                            (prev.slot_rect.left - gap * 0.45, prev.slot_rect.right + gap * 0.45)
                        };
                        if cursor_local_main >= lo && cursor_local_main <= hi {
                            non_wave_hover = Some(idx);
                            break;
                        }
                    }
                }
            }
            if non_wave_hover.is_none() {
                let mut best: Option<(usize, f32)> = None;
                for idx in 0..self.slots.len() {
                    if rest_is_div[idx] || rest_is_sp[idx] {
                        continue;
                    }
                    let d = (rest_centers[idx] - cursor_rest).abs();
                    if d < rest_fit_widths[idx] * 0.60 + gap * 0.5 {
                        match best {
                            None => best = Some((idx, d)),
                            Some((_, bd)) if d < bd => best = Some((idx, d)),
                            _ => {}
                        }
                    }
                }
                non_wave_hover = best.map(|(i, _)| i);
            }
        }

        // Step 2: Compute smoothed scale, inline expansion, bounce & layout slots
        // Keep per-pane animation state maps strictly bounded even across rapid app open/close churn.
        let max_anim_entries = self.slot_keys.len() + 16;
        if pane.cur_scales.len() > max_anim_entries {
            pane.cur_scales
                .retain(|k, _| self.slot_keys.iter().any(|sk| sk == k));
        }
        if pane.slot_expands.len() > max_anim_entries {
            pane.slot_expands
                .retain(|k, _| self.slot_keys.iter().any(|sk| sk == k));
        }
        let mut slot_widths = Vec::with_capacity(self.slots.len());
        let mut slot_delta_ws = Vec::with_capacity(self.slots.len());
        let mut slot_sm_scales = Vec::with_capacity(self.slots.len());
        let mut slot_steady_wides = Vec::with_capacity(self.slots.len());
        let mut icon_sizes = Vec::with_capacity(self.slots.len());
        let mut inline_alphas = Vec::with_capacity(self.slots.len());
        let mut lifts = Vec::with_capacity(self.slots.len());
        let mut best_wave_hover: Option<(usize, f32)> = None;
        let mut want_extra_span = 0.0f32;

        for (idx, s) in self.slots.iter().enumerate() {
            if rest_is_div[idx] || rest_is_sp[idx] {
                let rw = if matches!(s, DockSlotKind::FlexSpacer) {
                    8.0 * u
                } else {
                    rest_fit_widths[idx]
                };
                slot_widths.push(rw);
                slot_delta_ws.push(0.0);
                slot_sm_scales.push(1.0);
                slot_steady_wides.push(true);
                icon_sizes.push(rw);
                inline_alphas.push(0.0);
                lifts.push(0.0);
                continue;
            }
            let id_key: &str = self
                .slot_keys
                .get(idx)
                .map(String::as_str)
                .unwrap_or("");
            let rw = rest_fit_widths[idx];
            let is_hov = if spec.layout == DockLayoutKind::FishEyeShelf {
                let d = (rest_centers[idx] - cursor_rest).abs();
                if pane.cursor_in_dock && d < (base_sz * 0.85).max(rw * 0.55) {
                    match best_wave_hover {
                        None => best_wave_hover = Some((idx, d)),
                        Some((_, bd)) if d < bd => best_wave_hover = Some((idx, d)),
                        _ => {}
                    }
                }
                false
            } else {
                non_wave_hover == Some(idx)
            };

            let in_unified_clean_tray = spec.layout == DockLayoutKind::IndependentOrbs
                && cfg.tb_theme.is_clean_minimal()
                && cfg.w_tray.card_style == DockSlotCardStyle::InheritTheme
                && cfg.w_clock.card_style == DockSlotCardStyle::InheritTheme
                && matches!(
                    s,
                    DockSlotKind::HiddenTrayChevron
                        | DockSlotKind::EmojiButton
                        | DockSlotKind::TrayStatusCluster
                        | DockSlotKind::InputIndicator { .. }
                        | DockSlotKind::ClockModule { .. }
                        | DockSlotKind::TrashBin { .. }
                        | DockSlotKind::StudioLauncher
                );
            let steady_wide = in_unified_clean_tray
                || matches!(
                    s,
                    DockSlotKind::ClockModule { .. }
                        | DockSlotKind::TrayStatusCluster
                        | DockSlotKind::HiddenTrayChevron
                        | DockSlotKind::EmojiButton
                        | DockSlotKind::InputIndicator { .. }
                        | DockSlotKind::UserSpacer { .. }
                );
            let tgt_s = if steady_wide || cfg.dock_hover_anim == crate::config::DockHoverAnim::Off {
                1.0
            } else {
                let raw_s = match spec.layout {
                    DockLayoutKind::FishEyeShelf => {
                        let d = (rest_centers[idx] - cursor_rest).abs();
                        if pane.hover_mix > 0.01 && eff_max_scale > 1.005 && d < mag_radius {
                            let c = (std::f32::consts::FRAC_PI_2 * (d / mag_radius)).cos();
                            1.0 + pane.hover_mix * (eff_max_scale - 1.0) * c * c
                        } else {
                            1.0
                        }
                    }
                    DockLayoutKind::IndependentOrbs | DockLayoutKind::MultiIslandBar => {
                        let wave_r = base_sz * 2.55;
                        let d = (rest_centers[idx] - cursor_rest).abs();
                        if pane.hover_mix > 0.01 && eff_max_scale > 1.005 && d < wave_r {
                            let c = (std::f32::consts::FRAC_PI_2 * (d / wave_r)).cos();
                            1.0 + pane.hover_mix * (eff_max_scale - 1.0) * c * c
                        } else {
                            1.0
                        }
                    }
                    DockLayoutKind::HudConsoleDeck => {
                        if is_hov && eff_max_scale > 1.005 { eff_max_scale } else { 1.0 }
                    }
                    DockLayoutKind::FullEdgeTaskbar => {
                        let allow_wave = cfg.w_apps.label_mode != DockRunningLabelMode::AllRunningApps;
                        if allow_wave {
                            let wave_r = base_sz * 1.95;
                            let d = (rest_centers[idx] - cursor_rest).abs();
                            if pane.hover_mix > 0.01 && eff_max_scale > 1.005 && d < wave_r {
                                let c = (std::f32::consts::FRAC_PI_2 * (d / wave_r)).cos();
                                1.0 + pane.hover_mix * (eff_max_scale - 1.0) * c * c
                            } else {
                                1.0
                            }
                        } else if is_hov && eff_max_scale > 1.005 {
                            eff_max_scale
                        } else {
                            1.0
                        }
                    }
                    DockLayoutKind::InlineMorphRail => {
                        if is_hov && eff_max_scale > 1.005 {
                            eff_max_scale
                        } else {
                            1.0
                        }
                    }
                };
                match cfg.dock_hover_anim {
                    crate::config::DockHoverAnim::ClassicWave => raw_s,
                    crate::config::DockHoverAnim::SpringLift => {
                        // Pop Up: pure vertical elevator jump on hovered icon only (minimal zoom)
                        if is_hov && pane.hover_mix > 0.01 {
                            1.0 + 0.06 * pane.hover_mix
                        } else {
                            1.0
                        }
                    }
                    crate::config::DockHoverAnim::TiltPop => {
                        // Tilt: gentle focus zoom on hovered icon + real 2D rotation wobble
                        if is_hov && pane.hover_mix > 0.01 {
                            1.0 + 0.12 * pane.hover_mix
                        } else {
                            1.0
                        }
                    }
                    crate::config::DockHoverAnim::RippleGlow => {
                        // Glow Ring: icons stay flat & anchored while luminous concentric rings pulse
                        1.0
                    }
                    crate::config::DockHoverAnim::SubtleScale => {
                        // Spotlight: crisp focus on hovered icon while neighbors dim
                        if is_hov && pane.hover_mix > 0.01 {
                            1.0 + 0.08 * pane.hover_mix
                        } else {
                            1.0
                        }
                    }
                    crate::config::DockHoverAnim::Off => 1.0,
                }
            };

            let prev_s = pane.cur_scales.get(id_key).copied().unwrap_or(1.0);
            let k_s = 1.0 - (-dt * 20.0).exp();
            let mut sm_s = prev_s + (tgt_s - prev_s) * k_s;
            if (sm_s - tgt_s).abs() < 0.004 {
                sm_s = tgt_s;
            } else {
                pane.dirty_paint = true;
                lerping = true;
            }
            if pane.pressed_idx == Some(idx) {
                sm_s *= if spec.layout == DockLayoutKind::FishEyeShelf {
                    0.92
                } else {
                    0.95
                };
            }
            if (sm_s - 1.0).abs() < 0.0005 {
                if !id_key.is_empty() {
                    pane.cur_scales.remove(id_key);
                }
            } else if !id_key.is_empty() {
                if let Some(v) = pane.cur_scales.get_mut(id_key) {
                    *v = sm_s;
                } else {
                    pane.cur_scales.insert(id_key.to_string(), sm_s);
                }
            }

            // Inline horizontal label expansion for InlineMorphRail or HoverExpandMorph override
            let morph_capable = !is_vertical
                && cfg.tb_hover_react
                && (cfg.w_apps.label_mode == DockRunningLabelMode::HoverExpandMorph
                    || (cfg.w_apps.label_mode == DockRunningLabelMode::InheritTheme
                        && spec.layout == DockLayoutKind::InlineMorphRail))
                && matches!(
                    s,
                    DockSlotKind::StartLauncher
                        | DockSlotKind::PinnedApp { .. }
                        | DockSlotKind::RunningApp { .. }
                        | DockSlotKind::TrashBin { .. }
                        | DockSlotKind::StudioLauncher
                );
            let tgt_ex = if morph_capable && is_hov { 1.0 } else { 0.0 };
            let prev_ex = pane.slot_expands.get(id_key).copied().unwrap_or(0.0);
            let k_ex = 1.0 - (-dt * 16.0).exp();
            let mut sm_ex = prev_ex + (tgt_ex - prev_ex) * k_ex;
            if (sm_ex - tgt_ex).abs() < 0.004 {
                sm_ex = tgt_ex;
            } else {
                pane.dirty_paint = true;
                lerping = true;
            }
            if sm_ex <= 0.0005 {
                if !id_key.is_empty() {
                    pane.slot_expands.remove(id_key);
                }
            } else if !id_key.is_empty() {
                if let Some(v) = pane.slot_expands.get_mut(id_key) {
                    *v = sm_ex;
                } else {
                    pane.slot_expands.insert(id_key.to_string(), sm_ex);
                }
            }

            let mut lift_px = match spec.layout {
                DockLayoutKind::FishEyeShelf if !steady_wide => {
                    (sm_s - 1.0).max(0.0)
                        * base_sz
                        * if spec.mechanical_lift { 0.56 } else { 0.44 }
                }
                DockLayoutKind::IndependentOrbs if !steady_wide => {
                    let mag_lift = (sm_s - 1.0).max(0.0) * base_sz * 0.42;
                    let wave = if cfg.tb_theme == TaskbarTheme::BiolumAbyssDock {
                        ((self.dock_anim_phase * 1.15 + idx as f32 * 0.85).sin() * 0.5 + 0.5)
                            * 5.0
                            * u
                    } else {
                        0.0
                    };
                    wave + mag_lift
                }
                DockLayoutKind::MultiIslandBar if !steady_wide => {
                    (sm_s - 1.0).max(0.0) * base_sz * 0.30
                }
                DockLayoutKind::FullEdgeTaskbar if !steady_wide => {
                    (sm_s - 1.0).max(0.0) * base_sz * 0.38
                }
                _ => 0.0,
            };
            if !steady_wide {
                match cfg.dock_hover_anim {
                    crate::config::DockHoverAnim::ClassicWave => {}
                    crate::config::DockHoverAnim::SpringLift => {
                        // Pure high vertical elevator jump for hovered icon only
                        lift_px = if is_hov {
                            17.0 * u * pane.hover_mix
                        } else {
                            0.0
                        };
                    }
                    crate::config::DockHoverAnim::TiltPop => {
                        lift_px = if is_hov {
                            5.0 * u * pane.hover_mix
                        } else {
                            0.0
                        };
                        if is_hov && pane.hover_mix > 0.05 {
                            pane.dirty_paint = true;
                        }
                    }
                    crate::config::DockHoverAnim::RippleGlow => {
                        lift_px = 0.0;
                        if is_hov && pane.hover_mix > 0.05 {
                            pane.dirty_paint = true;
                        }
                    }
                    crate::config::DockHoverAnim::SubtleScale | crate::config::DockHoverAnim::Off => {
                        lift_px = 0.0;
                    }
                }
                if cfg.tb_ambient_anim {
                    match cfg.dock_idle_anim {
                        crate::config::DockIdleAnim::FloatingWave => {
                            lift_px += ((self.dock_anim_phase * 1.85 + idx as f32 * 0.78).sin() * 0.5 + 0.5)
                                * 4.6
                                * u;
                        }
                        crate::config::DockIdleAnim::BreathingGlow => {
                            lift_px += ((self.dock_anim_phase * 1.2).sin() * 0.5 + 0.5) * 1.2 * u;
                        }
                        _ => {}
                    }
                }
            }

            if cfg.mac_dock_bounce && cfg.dock_click_anim != crate::config::DockClickAnim::Off {
                if let Some(&until) = self.bounce_until.get(id_key) {
                    if until > now {
                        let rem = (until - now).as_secs_f32();
                        let t_el = (2.4 - rem).max(0.0);
                        let env = (rem / 2.4).clamp(0.0, 1.0);
                        let amp = match cfg.dock_click_anim {
                            crate::config::DockClickAnim::SpringBounce => (t_el * 8.2).sin().abs() * 19.0 * u * env,
                            crate::config::DockClickAnim::PulseRipple => (t_el * 4.5).sin().abs() * 3.5 * u * env,
                            crate::config::DockClickAnim::SquashPop => (t_el * 11.0).sin().abs() * 10.0 * u * env,
                            crate::config::DockClickAnim::DoubleHop => {
                                let cyc = t_el % 1.05;
                                if cyc < 0.24 {
                                    (cyc / 0.24 * std::f32::consts::PI).sin() * 18.0 * u * env
                                } else if (0.30..0.54).contains(&cyc) {
                                    ((cyc - 0.30) / 0.24 * std::f32::consts::PI).sin() * 15.0 * u * env
                                } else {
                                    0.0
                                }
                            }
                            crate::config::DockClickAnim::Off => 0.0,
                        };
                        lift_px += amp;
                        pane.dirty_paint = true;
                    }
                }
                if let Some(&until) = self.pop_until.get(id_key) {
                    if until > now {
                        let rem = (until - now).as_secs_f32();
                        let prog = (1.0 - rem / 0.18).clamp(0.0, 1.0);
                        let pop_h = match cfg.dock_click_anim {
                            crate::config::DockClickAnim::SquashPop => 8.0 * u,
                            crate::config::DockClickAnim::DoubleHop => 14.0 * u,
                            crate::config::DockClickAnim::PulseRipple => 2.0 * u,
                            _ => 8.0 * u,
                        };
                        lift_px += (prog * std::f32::consts::PI).sin() * pop_h;
                        pane.dirty_paint = true;
                    }
                }
            }

            let label_scale_t =
                ((cfg.w_apps.label_font_size_px.clamp(10, 20) as f32 - 10.0) / 10.0).clamp(0.0, 1.0);
            let expand_extra = (88.0 + label_scale_t * 54.0) * u * sm_ex;
            let delta_w = rw * (sm_s - 1.0) + expand_extra;
            if delta_w > 0.0 {
                want_extra_span += delta_w;
            }
            let ico_sz = if matches!(
                s,
                DockSlotKind::HiddenTrayChevron
                    | DockSlotKind::EmojiButton
                    | DockSlotKind::InputIndicator { .. }
            ) {
                (base_sz * 0.50).clamp(15.0 * u, 20.0 * u)
            } else if !is_vertical && rw > base_sz * 1.35 {
                (base_sz * 0.68).clamp(20.0 * u, 52.0 * u)
            } else if spec.layout == DockLayoutKind::InlineMorphRail && !is_vertical {
                base_sz * 0.86
            } else {
                base_sz * sm_s
            };
            let label_alpha = if sm_ex > 0.03 {
                sm_ex
            } else if !is_vertical && rw > base_sz * 1.35 {
                1.0
            } else {
                0.0
            };

            slot_widths.push(rw);
            slot_delta_ws.push(delta_w);
            slot_sm_scales.push(sm_s);
            slot_steady_wides.push(steady_wide);
            icon_sizes.push(ico_sz);
            inline_alphas.push(label_alpha);
            lifts.push(lift_px);
        }

        // Budget horizontal hover width expansion strictly inside available spare monitor span
        // so hovering on crowded docks (e.g. 19+ icons on 1280px) NEVER overflows `max_mon_span`
        // and NEVER shrinks/jitters non-hovered icons or shifts the shelf height!
        let expand_budget =
            compute_hover_expand_budget(want_extra_span, hover_spare_span, rest_fit_k);
        let mut used_fixed_without_flex = pad_span + right_pad_span;
        for (idx, s) in self.slots.iter().enumerate() {
            if !rest_is_div[idx] && !rest_is_sp[idx] {
                let dw = slot_delta_ws[idx];
                let budgeted_w = if dw > 0.0 {
                    slot_widths[idx] + dw * expand_budget
                } else {
                    (slot_widths[idx] + dw).max(slot_widths[idx] * 0.85)
                };
                slot_widths[idx] = budgeted_w;
                if expand_budget < 0.999 && !slot_steady_wides[idx] {
                    let sm_s = slot_sm_scales[idx];
                    let rw = rest_fit_widths[idx];
                    let is_square_ico = !matches!(
                        s,
                        DockSlotKind::HiddenTrayChevron
                            | DockSlotKind::EmojiButton
                            | DockSlotKind::InputIndicator { .. }
                    ) && !(!is_vertical && rw > base_sz * 1.35)
                        && !(spec.layout == DockLayoutKind::InlineMorphRail && !is_vertical);
                    if is_square_ico {
                        let vis_floor = if sm_s > 1.0 { 0.88 } else { 1.0 };
                        let eff_ico_s = 1.0 + (sm_s - 1.0) * (vis_floor + (1.0 - vis_floor) * expand_budget);
                        icon_sizes[idx] = base_sz * eff_ico_s;
                    }
                }
            }
            if !matches!(s, DockSlotKind::FlexSpacer) {
                used_fixed_without_flex += slot_widths[idx];
            }
            if has_gap_after(idx, &self.slots) {
                used_fixed_without_flex += gap;
            }
        }

        if flex_indices.len() == 1 {
            let fi = flex_indices[0];
            slot_widths[fi] = (mon_span - used_fixed_without_flex).max(6.0 * u);
        } else if flex_indices.len() >= 2 {
            let fl = flex_indices[0];
            let fr = *flex_indices.last().unwrap();
            let mut live_apps_w = 0.0f32;
            for i in (fl + 1)..fr {
                live_apps_w += slot_widths[i];
                if i + 1 < fr && has_gap_after(i, &self.slots) {
                    live_apps_w += gap;
                }
            }
            let mut live_right_w = 0.0f32;
            for i in (fr + 1)..self.slots.len() {
                live_right_w += slot_widths[i];
                if has_gap_after(i, &self.slots) {
                    live_right_w += gap;
                }
            }
            let min_flex = 4.0 * u;
            let avail = (mon_span - pad_span - right_pad_span - live_apps_w - live_right_w)
                .max(min_flex * 2.0);
            let ideal_left = ((mon_span - live_apps_w) * 0.5 - pad_span).max(min_flex);
            let max_left = (avail - min_flex).max(min_flex);
            let left_w = ideal_left.clamp(min_flex, max_left);
            let right_flex_w = (avail - left_w).max(min_flex);
            slot_widths[fl] = left_w;
            slot_widths[fr] = right_flex_w;
        }

        let new_hov = if spec.layout == DockLayoutKind::FishEyeShelf {
            best_wave_hover.map(|(i, _)| i)
        } else {
            non_wave_hover
        };
        if new_hov != pane.hovered_idx {
            pane.hovered_idx = new_hov;
            pane.dirty_paint = true;
        }

        let mut dock_span = pad_span + right_pad_span;
        for (idx, &w) in slot_widths.iter().enumerate() {
            dock_span += w;
            if has_gap_after(idx, &self.slots) {
                dock_span += gap;
            }
        }
        // Keep `fit_k` locked to static `rest_fit_k` (never dropping below it during hover,
        // with only a floating-point safety guard if rounding nudges `dock_span * rest_fit_k`
        // slightly above `max_mon_span`).
        let mut fit_k = if dock_span * rest_fit_k > max_mon_span + 0.5 && dock_span > 1.0 {
            (max_mon_span / dock_span).min(rest_fit_k)
        } else {
            rest_fit_k
        };
        if let (true, Some(sgi)) = (split_tray_right_active, split_gap_idx) {
            let mut apps_w0 = 0.0f32;
            for i in 0..sgi {
                apps_w0 += slot_widths[i];
                if i + 1 < sgi && has_gap_after(i, &self.slots) {
                    apps_w0 += gap;
                }
            }
            let mut tray_w0 = 0.0f32;
            for i in (sgi + 1)..self.slots.len() {
                tray_w0 += slot_widths[i];
                if has_gap_after(i, &self.slots) {
                    tray_w0 += gap;
                }
            }
            let min_air_px = 14.0 * u;
            let max_pair_px = (mon_span - split_corner_margin * 2.0 - min_air_px).max(64.0 * u);
            let pair_unscaled = (apps_w0 + tray_w0 + pad_span * 4.0).max(1.0);
            if pair_unscaled * fit_k > max_pair_px {
                fit_k = (max_pair_px / pair_unscaled).clamp(0.45, fit_k);
            }
        }
        dock_span *= fit_k;

        let slide_s = smoothstep01(pane.slide_t);
        let slide_out = (1.0 - slide_s) * (eff_shelf_cross + edge_gap + hud_wing_h + 12.0 * u);

        // Compute outer shelf local rect inside canvas
        let mut shelf_rect_f = match cfg.mac_dock_edge {
            MacDockEdge::Bottom => {
                let sb = canvas_h as f32 - edge_gap + slide_out;
                let st = sb - eff_shelf_cross;
                let (left, right) = if floating_left_align {
                    let l = split_corner_margin;
                    (l, (l + dock_span).min(mon_span - split_corner_margin))
                } else {
                    let cx = canvas_w as f32 * 0.5;
                    (cx - dock_span * 0.5, cx + dock_span * 0.5)
                };
                D2D_RECT_F {
                    left,
                    top: st,
                    right,
                    bottom: sb,
                }
            }
            MacDockEdge::Top => {
                let st = edge_gap - slide_out;
                let sb = st + eff_shelf_cross;
                let (left, right) = if floating_left_align {
                    let l = split_corner_margin;
                    (l, (l + dock_span).min(mon_span - split_corner_margin))
                } else {
                    let cx = canvas_w as f32 * 0.5;
                    (cx - dock_span * 0.5, cx + dock_span * 0.5)
                };
                D2D_RECT_F {
                    left,
                    top: st,
                    right,
                    bottom: sb,
                }
            }
            MacDockEdge::Left => {
                let cy = canvas_h as f32 * 0.5;
                let sl = edge_gap - slide_out;
                let sr = sl + eff_shelf_cross;
                D2D_RECT_F {
                    left: sl,
                    top: cy - dock_span * 0.5,
                    right: sr,
                    bottom: cy + dock_span * 0.5,
                }
            }
            MacDockEdge::Right => {
                let cy = canvas_h as f32 * 0.5;
                let sr = canvas_w as f32 - edge_gap + slide_out;
                let sl = sr - eff_shelf_cross;
                D2D_RECT_F {
                    left: sl,
                    top: cy - dock_span * 0.5,
                    right: sr,
                    bottom: cy + dock_span * 0.5,
                }
            }
        };

        // True Windows 11 Split-Pill Right-Edge Tray Pinning:
        // Pins the Tray + Clock island flush to the right monitor corner while aligning the
        // Apps island Center or Left (leaving pure click-through transparent space in between).
        if let (true, Some(sgi)) = (split_tray_right_active, split_gap_idx) {
            let mut apps_live_slots_w = 0.0f32;
            for i in 0..sgi {
                apps_live_slots_w += slot_widths[i];
                if i + 1 < sgi && has_gap_after(i, &self.slots) {
                    apps_live_slots_w += gap;
                }
            }
            let mut tray_live_slots_w = 0.0f32;
            for i in (sgi + 1)..self.slots.len() {
                tray_live_slots_w += slot_widths[i];
                if has_gap_after(i, &self.slots) {
                    tray_live_slots_w += gap;
                }
            }
            let apps_live_px = (apps_live_slots_w + pad_span * 2.0) * fit_k;
            let tray_live_px = (tray_live_slots_w + pad_span * 2.0) * fit_k;
            let min_air_px = 14.0 * u;
            let tray_left_px =
                (mon_span - split_corner_margin - tray_live_px).max(split_corner_margin);
            let max_apps_left_px =
                (tray_left_px - min_air_px - apps_live_px).max(split_corner_margin);
            let apps_left_px = if cfg.mac_dock_align_left {
                split_corner_margin
            } else {
                ((mon_span - apps_live_px) * 0.5).clamp(split_corner_margin, max_apps_left_px)
            };
            let air_gap_px = (tray_left_px - (apps_left_px + apps_live_px)).max(min_air_px);
            slot_widths[sgi] = (air_gap_px / fit_k.max(0.1)) + pad_span * 2.0;
            shelf_rect_f.left = apps_left_px;
            shelf_rect_f.right = (tray_left_px + tray_live_px).min(mon_span - split_corner_margin);
            dock_span = (shelf_rect_f.right - shelf_rect_f.left).max(0.0);
        }
        pane.last_dock_span = dock_span;

        let mut layout = Vec::with_capacity(self.slots.len());
        let mut span_pos = if is_vertical {
            shelf_rect_f.top + pad_span * fit_k
        } else {
            shelf_rect_f.left + pad_span * fit_k
        };
        let cross_bias = match spec.layout {
            DockLayoutKind::FishEyeShelf => 2.0 * u,
            DockLayoutKind::IndependentOrbs => 3.0 * u,
            _ => 0.0,
        };
        let base_center_cross = match cfg.mac_dock_edge {
            MacDockEdge::Bottom => (shelf_rect_f.top + shelf_rect_f.bottom) * 0.5 - cross_bias,
            MacDockEdge::Top => (shelf_rect_f.top + shelf_rect_f.bottom) * 0.5 + cross_bias,
            MacDockEdge::Left => (shelf_rect_f.left + shelf_rect_f.right) * 0.5 + cross_bias,
            MacDockEdge::Right => (shelf_rect_f.left + shelf_rect_f.right) * 0.5 - cross_bias,
        };
        let slot_cross = (eff_shelf_cross - 10.0 * u).max(base_sz * fit_k.min(1.0));

        for (idx, s) in self.slots.iter().enumerate() {
            let w = slot_widths[idx] * fit_k;
            let is_div = rest_is_div[idx];
            let is_sp = rest_is_sp[idx];
            let ico_cap = if !is_div && !is_sp && !slot_steady_wides[idx] {
                let mag_extra = (icon_sizes[idx] / base_sz.max(1.0) - 1.0).clamp(0.0, 1.50);
                let cap_mul = 1.30 + 1.15 * (mag_extra / 1.50);
                w * cap_mul
            } else {
                w
            };
            let ico_sz = (icon_sizes[idx] * fit_k).min(ico_cap);
            let lift = lifts[idx] * if fit_k < 0.999 { (0.62 + 0.38 * fit_k).clamp(0.55, 1.0) } else { 1.0 };

            let (slot_rect, rest_cx, rest_cy) = match cfg.mac_dock_edge {
                MacDockEdge::Bottom => {
                    let cy = base_center_cross - lift;
                    (
                        D2D_RECT_F {
                            left: span_pos,
                            top: cy - slot_cross * 0.5,
                            right: span_pos + w,
                            bottom: cy + slot_cross * 0.5,
                        },
                        span_pos + w * 0.5,
                        cy,
                    )
                }
                MacDockEdge::Top => {
                    let cy = base_center_cross + lift;
                    (
                        D2D_RECT_F {
                            left: span_pos,
                            top: cy - slot_cross * 0.5,
                            right: span_pos + w,
                            bottom: cy + slot_cross * 0.5,
                        },
                        span_pos + w * 0.5,
                        cy,
                    )
                }
                MacDockEdge::Left => {
                    let cx = base_center_cross + lift;
                    (
                        D2D_RECT_F {
                            left: cx - slot_cross * 0.5,
                            top: span_pos,
                            right: cx + slot_cross * 0.5,
                            bottom: span_pos + w,
                        },
                        cx,
                        span_pos + w * 0.5,
                    )
                }
                MacDockEdge::Right => {
                    let cx = base_center_cross - lift;
                    (
                        D2D_RECT_F {
                            left: cx - slot_cross * 0.5,
                            top: span_pos,
                            right: cx + slot_cross * 0.5,
                            bottom: span_pos + w,
                        },
                        cx,
                        span_pos + w * 0.5,
                    )
                }
            };

            // Anchor icon cleanly on left edge ONLY for app/utility pills showing horizontal inline text;
            // tray & clock modules (`^`, Emoji, Tray, Input, Clock) always stay strictly centered in `slot_rect`.
            let is_centered_sys_slot = matches!(
                s,
                DockSlotKind::HiddenTrayChevron
                    | DockSlotKind::EmojiButton
                    | DockSlotKind::TrayStatusCluster
                    | DockSlotKind::InputIndicator { .. }
                    | DockSlotKind::ClockModule { .. }
            );
            let cx = if !is_vertical && !is_div && !is_sp && !is_centered_sys_slot && w > ico_sz * 1.28 {
                let left_cx = slot_rect.left + 8.0 * u + ico_sz * 0.5;
                let t_left = ((w - ico_sz * 1.1) / (26.0 * u)).clamp(0.0, 1.0);
                rest_cx * (1.0 - t_left) + left_cx * t_left
            } else {
                rest_cx
            };
            let cy = rest_cy;

            let pad_hit = 2.0 * u;
            let hit_rect = D2D_RECT_F {
                left: slot_rect.left.min(cx - ico_sz * 0.5) - pad_hit,
                top: slot_rect.top.min(cy - ico_sz * 0.5) - pad_hit,
                right: slot_rect.right.max(cx + ico_sz * 0.5) + pad_hit,
                bottom: slot_rect.bottom.max(cy + ico_sz * 0.5) + pad_hit,
            };
            let (label, dot_count, is_active) = match s {
                DockSlotKind::TrayStatusCluster => {
                    let bat_txt = match self.tray_bat_pct {
                        Some(p) => {
                            if self.tray_bat_charging {
                                format!(" • Bat {}% ⚡", p)
                            } else {
                                format!(" • Bat {}%", p)
                            }
                        }
                        None => String::new(),
                    };
                    let vol_txt = if self.tray_vol_muted {
                        "Muted".to_string()
                    } else {
                        format!("Vol {}%", self.tray_vol_pct)
                    };
                    let net_txt = if self.tray_wifi_on {
                        format!("{} ({}%)", self.tray_wifi_name, self.tray_wifi_signal)
                    } else {
                        "Wi-Fi Off".to_string()
                    };
                    (format!("{} • {}{} (Scroll: Vol)", net_txt, vol_txt, bat_txt), 0, false)
                }
                _ => slot_meta(s, fg_hwnd),
            };
            let inline_text = match s {
                DockSlotKind::StartLauncher => "Start".to_string(),
                DockSlotKind::SearchButton => "Search".to_string(),
                DockSlotKind::TaskViewButton => "Desktops".to_string(),
                DockSlotKind::StudioLauncher => "Studio".to_string(),
                DockSlotKind::TrashBin { .. } => "Trash".to_string(),
                DockSlotKind::PinnedApp { name, windows, .. }
                | DockSlotKind::RunningApp { name, windows, .. } => {
                    if let Some(w0) = windows.first() {
                        if !w0.title.trim().is_empty()
                            && (spec.layout == DockLayoutKind::FullEdgeTaskbar
                                || matches!(
                                    cfg.w_apps.label_mode,
                                    DockRunningLabelMode::AllRunningApps
                                        | DockRunningLabelMode::ActiveAppOnly
                                ))
                        {
                            truncate_title(&w0.title, inline_title_chars)
                        } else {
                            truncate_title(name, inline_short_chars)
                        }
                    } else {
                        truncate_title(name, inline_short_chars)
                    }
                }
                _ => label.clone(),
            };
            let has_windows = dot_count > 0 || matches!(s, DockSlotKind::ActiveAppChip { .. });
            let is_flashing = match s {
                DockSlotKind::PinnedApp { windows, .. }
                | DockSlotKind::RunningApp { windows, .. } => windows
                    .iter()
                    .any(|w| self.flashing_hwnds.contains(&(w.hwnd.0 as isize))),
                _ => false,
            };

            layout.push(DockLayoutSlot {
                slot_idx: idx,
                is_divider: is_div,
                is_spacer: is_sp,
                center_x: cx,
                center_y: cy,
                icon_size: ico_sz,
                slot_rect,
                hit_rect,
                label,
                inline_text,
                inline_alpha: inline_alphas[idx],
                dot_count,
                has_windows,
                is_active,
                is_flashing,
            });
            span_pos += w;
            if has_gap_after(idx, &self.slots) {
                span_pos += gap * fit_k;
            }
        }
        pane.layout = layout;

        // Build island shelf rectangles, unified Clean & Minimal floating tray capsule, and HUD wing
        pane.island_rects_local.clear();
        pane.island_rects_screen.clear();
        pane.unified_tray_rect_local = None;
        pane.hud_wing_local = None;

        if spec.layout == DockLayoutKind::MultiIslandBar {
            let mut run_lo: Option<f32> = None;
            let mut run_hi = 0.0f32;
            let flush_island = |lo: f32, hi: f32, out_local: &mut Vec<D2D_RECT_F>| {
                let pad = pad_span * fit_k;
                let ir = if is_vertical {
                    D2D_RECT_F {
                        left: shelf_rect_f.left,
                        top: (lo - pad).max(shelf_rect_f.top),
                        right: shelf_rect_f.right,
                        bottom: (hi + pad).min(shelf_rect_f.bottom),
                    }
                } else {
                    D2D_RECT_F {
                        left: (lo - pad).max(shelf_rect_f.left),
                        top: shelf_rect_f.top,
                        right: (hi + pad).min(shelf_rect_f.right),
                        bottom: shelf_rect_f.bottom,
                    }
                };
                out_local.push(ir);
            };
            for item in &pane.layout {
                if item.is_spacer {
                    if let Some(lo) = run_lo.take() {
                        flush_island(lo, run_hi, &mut pane.island_rects_local);
                    }
                    continue;
                }
                let (lo_v, hi_v) = if is_vertical {
                    (item.slot_rect.top, item.slot_rect.bottom)
                } else {
                    (item.slot_rect.left, item.slot_rect.right)
                };
                run_lo = Some(match run_lo {
                    None => lo_v,
                    Some(prev) => prev.min(lo_v),
                });
                run_hi = run_hi.max(hi_v);
            }
            if let Some(lo) = run_lo {
                flush_island(lo, run_hi, &mut pane.island_rects_local);
            }
            if let (Some(first), Some(last)) = (
                pane.island_rects_local.first().copied(),
                pane.island_rects_local.last().copied(),
            ) {
                shelf_rect_f = D2D_RECT_F {
                    left: first.left.min(last.left),
                    top: first.top.min(last.top),
                    right: first.right.max(last.right),
                    bottom: first.bottom.max(last.bottom),
                };
            }
        } else if spec.layout != DockLayoutKind::IndependentOrbs && !cfg.w_shelf.is_all_elements_off() {
            pane.island_rects_local.push(shelf_rect_f);
        }

        // Unify right-side system tray + clock + utility slots into ONE sleek Windhawk/macOS floating capsule
        // on barless Clean & Minimal `IndependentOrbs` themes (only when the Top Bar is disabled)
        if spec.layout == DockLayoutKind::IndependentOrbs
            && cfg.tb_theme.is_clean_minimal()
            && !cfg.is_clean_top_bar_active()
            && cfg.w_tray.card_style == DockSlotCardStyle::InheritTheme
            && cfg.w_clock.card_style == DockSlotCardStyle::InheritTheme
        {
            let mut u_lo: Option<f32> = None;
            let mut u_hi = 0.0f32;
            for item in &pane.layout {
                let Some(slot) = self.slots.get(item.slot_idx) else {
                    continue;
                };
                if matches!(
                    slot,
                    DockSlotKind::HiddenTrayChevron
                        | DockSlotKind::EmojiButton
                        | DockSlotKind::TrayStatusCluster
                        | DockSlotKind::InputIndicator { .. }
                        | DockSlotKind::ClockModule { .. }
                        | DockSlotKind::TrashBin { .. }
                        | DockSlotKind::StudioLauncher
                ) {
                    let (lo_v, hi_v) = if is_vertical {
                        (item.slot_rect.top, item.slot_rect.bottom)
                    } else {
                        (item.slot_rect.left, item.slot_rect.right)
                    };
                    u_lo = Some(match u_lo {
                        None => lo_v,
                        Some(p) => p.min(lo_v),
                    });
                    u_hi = u_hi.max(hi_v);
                }
            }
            if let Some(lo) = u_lo {
                let cap_pad = 8.0 * u;
                let cap_half_cross = (base_sz * 0.58).max(20.0 * u);
                let ur = if is_vertical {
                    D2D_RECT_F {
                        left: base_center_cross - cap_half_cross,
                        top: lo - cap_pad,
                        right: base_center_cross + cap_half_cross,
                        bottom: u_hi + cap_pad,
                    }
                } else {
                    D2D_RECT_F {
                        left: lo - cap_pad,
                        top: base_center_cross - cap_half_cross,
                        right: u_hi + cap_pad,
                        bottom: base_center_cross + cap_half_cross,
                    }
                };
                pane.unified_tray_rect_local = Some(ur);
            }
        }

        for r in &pane.island_rects_local {
            pane.island_rects_screen.push(RECT {
                left: pane.canvas_rect.left + r.left.round() as i32,
                top: pane.canvas_rect.top + r.top.round() as i32,
                right: pane.canvas_rect.left + r.right.round() as i32,
                bottom: pane.canvas_rect.top + r.bottom.round() as i32,
            });
        }

        if hud_wing_h > 0.5 && !is_vertical {
            let w_ratio = (cfg.w_hud.width_pct.clamp(40, 95) as f32) / 100.0;
            let wing_w = (dock_span * w_ratio)
                .clamp(240.0 * u, 520.0 * u)
                .min((dock_span - 24.0 * u).max(160.0 * u));
            let cx = (shelf_rect_f.left + shelf_rect_f.right) * 0.5;
            let wing_r = match cfg.mac_dock_edge {
                MacDockEdge::Top => D2D_RECT_F {
                    left: cx - wing_w * 0.5,
                    top: shelf_rect_f.bottom - 1.0 * u,
                    right: cx + wing_w * 0.5,
                    bottom: shelf_rect_f.bottom + hud_wing_h - 1.0 * u,
                },
                _ => D2D_RECT_F {
                    left: cx - wing_w * 0.5,
                    top: shelf_rect_f.top - hud_wing_h + 1.0 * u,
                    right: cx + wing_w * 0.5,
                    bottom: shelf_rect_f.top + 1.0 * u,
                },
            };
            let (hud_theme, _) = resolve_widget_spec(cfg, TaskbarWidgetId::HudWing);
            let default_tag = match hud_theme {
                TaskbarTheme::CyberpunkHudDock => "NET.HUD",
                TaskbarTheme::TerminalPhosphorDock => "TTY0",
                TaskbarTheme::SolsticeAstrolabeDock => "ORBIT",
                TaskbarTheme::VaporwaveHorizonDock => "SYS.84",
                TaskbarTheme::ObsidianEmberDock => "FORGE",
                _ => "DECK",
            };
            let tag = if !cfg.w_hud.custom_prefix.trim().is_empty() {
                cfg.w_hud.custom_prefix.trim()
            } else {
                default_tag
            };
            let raw_title = if self.fg_full_title.trim().is_empty() {
                "DESKTOP".to_string()
            } else {
                self.fg_full_title.clone()
            };
            let active_lbl = if cfg.w_hud.marquee_ticker && raw_title.chars().count() > 22 {
                let padded = format!("{}   •   ", raw_title);
                let chars: Vec<char> = padded.chars().collect();
                let n = chars.len().max(1);
                let offset = ((self.dock_anim_phase * 2.8) as usize) % n;
                (0..24).map(|i| chars[(offset + i) % n]).collect::<String>()
            } else {
                truncate_title(&raw_title, 24)
            };
            let wing_line = match cfg.w_hud.content {
                HudTelemetryContent::ActiveWindowTitle => {
                    format!("{}  //  ACTIVE: {}", tag, active_lbl)
                }
                HudTelemetryContent::TitleAndCpuRam => {
                    format!(
                        "{}  //  {}  [CPU {}% | RAM {}%]",
                        tag,
                        truncate_title(&active_lbl, 16),
                        self.cpu_pct,
                        self.ram_pct
                    )
                }
                HudTelemetryContent::TitleAndMediaTrack => {
                    if !self.media_track.is_empty() {
                        format!(
                            "{}  //  ♫ {}  •  {}",
                            tag,
                            truncate_title(&self.media_track, 16),
                            truncate_title(&active_lbl, 12)
                        )
                    } else {
                        format!(
                            "{}  //  {}  [CPU {}% | RAM {}%]",
                            tag,
                            truncate_title(&active_lbl, 16),
                            self.cpu_pct,
                            self.ram_pct
                        )
                    }
                }
            };
            pane.hud_wing_local = Some((wing_r, tag.to_string(), wing_line));
        }

        pane.shelf_rect = RECT {
            left: pane.canvas_rect.left + shelf_rect_f.left.round() as i32,
            top: pane.canvas_rect.top + shelf_rect_f.top.round() as i32,
            right: pane.canvas_rect.left + shelf_rect_f.right.round() as i32,
            bottom: pane.canvas_rect.top + shelf_rect_f.bottom.round() as i32,
        };

        pane.motion_active = lerping;

        if pane.last_dock_span > 1.0 {
            pane.cursor_axis_norm =
                ((mouse_rel + pane.last_dock_span * 0.5) / pane.last_dock_span).clamp(0.0, 1.0);
        }

        // Update Live DWM Thumbnail Hover Popup BEFORE rendering so the pane paints at most once per tick
        let was_thumb_vis = self.thumb_popup.visible;
        let was_thumb_key = if was_thumb_vis {
            Some(self.thumb_popup.slot_key.clone())
        } else {
            None
        };
        if !cfg.tb_hover_react || self.menu_open || !pane.window_shown || pane.slide_t < 0.70 {
            if self.thumb_owner_hwnd == pane.hwnd {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
            }
            if self.hover_dwell_pane == pane.hwnd {
                self.hover_dwell_pane = HWND::default();
                self.hover_dwell_since = None;
                self.hover_dwell_key.clear();
            }
        } else {
            let mut preview_target: Option<(String, Vec<WinEntry>, RECT)> = None;
            if in_band {
                if let Some(hidx) = pane.hovered_idx {
                    if let (Some(slot), Some(item)) =
                        (self.slots.get(hidx).cloned(), pane.layout.get(hidx).cloned())
                    {
                        match &slot {
                            DockSlotKind::PinnedApp { windows, .. }
                            | DockSlotKind::RunningApp { windows, .. }
                                if !windows.is_empty() =>
                            {
                                let key = self
                                    .slot_keys
                                    .get(hidx)
                                    .cloned()
                                    .unwrap_or_else(|| slot_id_key(&slot));
                                let anchor = RECT {
                                    left: pane.canvas_rect.left + item.slot_rect.left.round() as i32,
                                    top: pane.canvas_rect.top + item.slot_rect.top.round() as i32,
                                    right: pane.canvas_rect.left + item.slot_rect.right.round() as i32,
                                    bottom: pane.canvas_rect.top + item.slot_rect.bottom.round() as i32,
                                };
                                preview_target = Some((key, windows.clone(), anchor));
                            }
                            _ => {}
                        }
                    }
                }
            }
            match decide_thumb_hover_action(
                in_thumb,
                in_band,
                in_bridge,
                preview_target.is_some(),
                pane.hovered_idx.is_some(),
            ) {
                ThumbHoverAction::KeepStable => {
                    // Cursor is inside the thumbnail popup itself, or crossing the open corridor
                    // between the dock and the popup without hovering a different dock slot.
                }
                ThumbHoverAction::SwitchOrOpen => {
                    if let Some((key, windows, anchor)) = preview_target {
                        if self.hover_dwell_key != key || self.hover_dwell_pane != pane.hwnd {
                            self.hover_dwell_pane = pane.hwnd;
                            self.hover_dwell_key = key.clone();
                            self.hover_dwell_since = Some(now);
                        }
                        let ready = (self.thumb_popup.visible && self.thumb_owner_hwnd == pane.hwnd)
                            || self
                                .hover_dwell_since
                                .map(|t| now.duration_since(t) >= Duration::from_millis(160))
                                .unwrap_or(false);
                        if ready {
                            self.open_thumb_popup_for_pane(pane, &key, &windows, anchor, cfg);
                        }
                    }
                }
                ThumbHoverAction::HideNow => {
                    if self.hover_dwell_pane == pane.hwnd {
                        self.hover_dwell_pane = HWND::default();
                        self.hover_dwell_key.clear();
                        self.hover_dwell_since = None;
                    }
                    if self.thumb_owner_hwnd == pane.hwnd {
                        self.thumb_popup.hide();
                        self.thumb_owner_hwnd = HWND::default();
                    }
                }
                ThumbHoverAction::ExpireGrace => {
                    let expired = (!self.thumb_popup.visible && !in_band)
                        || pane
                            .last_inside_time
                            .map(|t| now.duration_since(t) > Duration::from_millis(180))
                            .unwrap_or(true);
                    if expired {
                        if self.hover_dwell_pane == pane.hwnd {
                            self.hover_dwell_pane = HWND::default();
                            self.hover_dwell_key.clear();
                            self.hover_dwell_since = None;
                        }
                        if self.thumb_owner_hwnd == pane.hwnd {
                            self.thumb_popup.hide();
                            self.thumb_owner_hwnd = HWND::default();
                        }
                    }
                }
            }
        }
        let now_thumb_key = if self.thumb_popup.visible {
            Some(self.thumb_popup.slot_key.as_str())
        } else {
            None
        };
        if was_thumb_vis != self.thumb_popup.visible || was_thumb_key.as_deref() != now_thumb_key {
            pane.dirty_paint = true;
        }

        let live_ambient_pane =
            is_ambient_animated_cfg(cfg) && pane.window_shown && pane.slide_t > 0.25;
        if pane.dirty_paint
            || !pane.window_shown
            || live_ambient_pane
            || (pane.click_ripple_t < 0.999)
        {
            self.render_pane(pane, cfg, shelf_rect_f);
            pane.dirty_paint = false;
        }
    }

    fn open_thumb_popup_for_pane(
        &mut self,
        pane: &DockMonitorPane,
        key: &str,
        windows: &[WinEntry],
        anchor: RECT,
        cfg: &AppConfig,
    ) {
        let wing_top_s = pane
            .hud_wing_local
            .as_ref()
            .map(|(r, _, _)| pane.canvas_rect.top + r.top.round() as i32)
            .unwrap_or(pane.shelf_rect.top);
        let wing_bot_s = pane
            .hud_wing_local
            .as_ref()
            .map(|(r, _, _)| pane.canvas_rect.top + r.bottom.round() as i32)
            .unwrap_or(pane.shelf_rect.bottom);
        let eff_shelf = RECT {
            left: pane.shelf_rect.left,
            top: pane.shelf_rect.top.min(wing_top_s),
            right: pane.shelf_rect.right,
            bottom: pane.shelf_rect.bottom.max(wing_bot_s),
        };
        self.thumb_owner_hwnd = pane.hwnd;
        self.thumb_popup.show_for_slot(
            key,
            windows,
            anchor,
            eff_shelf,
            cfg.mac_dock_edge,
            pane.mon_rect,
            cfg.tb_theme,
            pane.dpi_u,
        );
    }

    pub fn handle_nchittest(&self, hwnd: HWND, sx: i32, sy: i32) -> LRESULT {
        if !hwnd.0.is_null() && hwnd == self.top_popover.hwnd {
            if !self.top_popover.visible {
                return LRESULT(-1);
            }
            let lx = (sx - self.top_popover.win_rect.left) as f32;
            let ly = (sy - self.top_popover.win_rect.top) as f32;
            let pr = self.top_popover.layout.panel_r;
            if lx >= pr.left && lx <= pr.right && ly >= pr.top && ly <= pr.bottom {
                return LRESULT(1);
            }
            return LRESULT(-1);
        }
        if let Some(pi) = self.pane_idx_for_top_hwnd(hwnd) {
            let pane = &self.panes[pi];
            if !pane.top_shown {
                return LRESULT(-1);
            }
            let lx = (sx - pane.top_win_rect.left) as f32;
            let ly = (sy - pane.top_win_rect.top) as f32;
            let br = pane.top_bar_local;
            if lx >= br.left && lx <= br.right && ly >= br.top && ly <= br.bottom {
                return LRESULT(1); // HTCLIENT
            }
            return LRESULT(-1); // HTTRANSPARENT on floating shadow margin
        }
        let Some(pidx) = self.pane_idx_for_hwnd(hwnd) else {
            return LRESULT(-1);
        };
        let pane = &self.panes[pidx];
        if !pane.window_shown || pane.slide_t < 0.15 {
            return LRESULT(-1);
        }
        for r in &pane.island_rects_screen {
            if sx >= r.left && sx <= r.right && sy >= r.top && sy <= r.bottom {
                return LRESULT(1); // HTCLIENT
            }
        }
        let lx = (sx - pane.canvas_rect.left) as f32;
        let ly = (sy - pane.canvas_rect.top) as f32;
        if let Some((wr, _, _)) = &pane.hud_wing_local {
            if lx >= wr.left && lx <= wr.right && ly >= wr.top && ly <= wr.bottom {
                return LRESULT(1);
            }
        }
        for item in &pane.layout {
            if !item.is_divider
                && !item.is_spacer
                && lx >= item.hit_rect.left
                && lx <= item.hit_rect.right
                && ly >= item.hit_rect.top
                && ly <= item.hit_rect.bottom
            {
                return LRESULT(1);
            }
        }
        LRESULT(-1) // HTTRANSPARENT
    }

    pub fn handle_set_cursor(&self, hwnd: HWND) -> LRESULT {
        if !hwnd.0.is_null() && hwnd == self.top_popover.hwnd {
            let cur = if self.top_popover.hovered.is_some() || self.top_popover.dragging_vol {
                IDC_HAND
            } else {
                IDC_ARROW
            };
            unsafe {
                let _ = SetCursor(LoadCursorW(None, cur).ok());
            }
            return LRESULT(1);
        }
        if let Some(pi) = self.pane_idx_for_top_hwnd(hwnd) {
            let hovered = self.panes[pi].top_hovered.is_some();
            unsafe {
                let cur = if hovered { IDC_HAND } else { IDC_ARROW };
                let _ = SetCursor(LoadCursorW(None, cur).ok());
            }
            return LRESULT(1);
        }
        let hovered = self
            .pane_idx_for_hwnd(hwnd)
            .and_then(|pi| self.panes[pi].hovered_idx)
            .is_some();
        unsafe {
            let cur = if hovered { IDC_HAND } else { IDC_ARROW };
            let _ = SetCursor(LoadCursorW(None, cur).ok());
        }
        LRESULT(1)
    }

    pub fn handle_mouse_move(&mut self, hwnd: HWND, cfg: &AppConfig) -> MacDockAction {
        if !hwnd.0.is_null() && hwnd == self.top_popover.hwnd {
            if !self.top_popover.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    if TrackMouseEvent(&mut tme).is_ok() {
                        self.top_popover.tracking_leave = true;
                    }
                }
            }
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt).is_ok() } {
                let lx = (pt.x - self.top_popover.win_rect.left) as f32;
                let ly = (pt.y - self.top_popover.win_rect.top) as f32;
                if self.top_popover.dragging_vol {
                    let tr = self.top_popover.layout.vol_track_r;
                    let w = (tr.right - tr.left).max(8.0);
                    let frac = ((lx - tr.left) / w).clamp(0.0, 1.0);
                    let pct = (frac * 100.0).round() as u8;
                    if pct != self.tray_vol_pct || self.tray_vol_muted {
                        self.tray_vol_pct = pct;
                        if pct > 0 {
                            self.tray_vol_muted = false;
                        }
                        self.render_top_popover(cfg);
                        self.mark_dirty_paint();
                        return MacDockAction::TraySetVolume(pct);
                    }
                    return MacDockAction::None;
                }
                let next_hov = self.top_popover.hit_at(lx, ly);
                if next_hov != self.top_popover.hovered {
                    self.top_popover.hovered = next_hov;
                    self.render_top_popover(cfg);
                }
            }
            return MacDockAction::None;
        }
        if let Some(pi) = self.pane_idx_for_top_hwnd(hwnd) {
            if !self.panes[pi].top_tracking_leave && !hwnd.0.is_null() {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    if TrackMouseEvent(&mut tme).is_ok() {
                        self.panes[pi].top_tracking_leave = true;
                    }
                }
            }
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt).is_ok() } {
                let lx = (pt.x - self.panes[pi].top_win_rect.left) as f32;
                let ly = (pt.y - self.panes[pi].top_win_rect.top) as f32;
                let next_hov = self.panes[pi].hit_top_bar_item(lx, ly);
                if next_hov != self.panes[pi].top_hovered {
                    self.panes[pi].top_hovered = next_hov;
                    self.panes[pi].top_dirty = true;
                    let mut pane = self.panes.remove(pi);
                    self.render_top_bar_pane(&mut pane, cfg);
                    self.panes.insert(pi, pane);
                }
            }
            return MacDockAction::None;
        }
        let Some(pi) = self.pane_idx_for_hwnd(hwnd) else {
            return MacDockAction::None;
        };
        if !self.panes[pi].tracking_leave && !hwnd.0.is_null() {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                if TrackMouseEvent(&mut tme).is_ok() {
                    self.panes[pi].tracking_leave = true;
                }
            }
        }
        let mut hover_pt = POINT::default();
        let got_hover_pt = unsafe { GetCursorPos(&mut hover_pt).is_ok() };
        let (spec_mm, _, _, _, _, hud_wing_mm) = dock_cross_metrics(cfg, self.panes[pi].dpi_u);
        let in_live_band = got_hover_pt
            && self.panes[pi].is_point_in_dock_band(
                hover_pt,
                cfg.mac_dock_edge,
                spec_mm.layout,
                hud_wing_mm,
                self.panes[pi].dpi_u,
            );
        let was_in = self.panes[pi].cursor_in_dock;
        if in_live_band || !was_in {
            self.panes[pi].cursor_in_dock = in_live_band || self.panes[pi].hit_slot_at_client(
                (hover_pt.x - self.panes[pi].canvas_rect.left) as f32,
                (hover_pt.y - self.panes[pi].canvas_rect.top) as f32,
            ).is_some();
        }
        let now = Instant::now();
        if self.panes[pi].cursor_in_dock {
            if !was_in || self.panes[pi].hover_entered_at.is_none() {
                self.panes[pi].hover_entered_at = Some(now);
                self.panes[pi].tooltip_shown_after_dwell = false;
            }
            self.panes[pi].last_inside_time = Some(now);
        }
        let moved_enough = !was_in
            || !got_hover_pt
            || (hover_pt.x - self.panes[pi].last_hover_mouse_pt.x).abs() >= 2
            || (hover_pt.y - self.panes[pi].last_hover_mouse_pt.y).abs() >= 2;
        if got_hover_pt && moved_enough {
            self.panes[pi].last_hover_mouse_pt = hover_pt;
        }
        if (!was_in && self.panes[pi].cursor_in_dock) || (cfg.tb_hover_react && moved_enough) {
            self.panes[pi].dirty_paint = true;
        }
        if !was_in && !self.panes[pi].window_shown {
            self.tick(cfg);
        }
        if let Some(ref mut drag) = self.pinned_drag {
            if drag.pane_hwnd == hwnd {
                let mut pt = POINT::default();
                if unsafe { GetCursorPos(&mut pt).is_ok() } {
                    let lx = (pt.x - self.panes[pi].canvas_rect.left) as f32;
                    let ly = (pt.y - self.panes[pi].canvas_rect.top) as f32;
                    let is_vertical =
                        matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
                    let u = self.panes[pi].dpi_u.max(0.75);
                    let dist = ((lx - drag.start_x).hypot(ly - drag.start_y)).abs();
                    if !drag.dragging && dist >= 8.0 * u {
                        drag.dragging = true;
                        self.thumb_popup.hide();
                        self.thumb_owner_hwnd = HWND::default();
                        unsafe {
                            let _ = SetCapture(hwnd);
                        }
                    }
                    if drag.dragging {
                        let cursor_axis = if is_vertical { ly } else { lx };
                        let next_to = compute_drag_reorder_target(
                            &self.panes[pi].layout,
                            &self.slots,
                            cfg.mac_dock_pinned.len(),
                            is_vertical,
                            cursor_axis,
                        );
                        if next_to != drag.to_pin_idx {
                            drag.to_pin_idx = next_to;
                            self.panes[pi].dirty_paint = true;
                            self.tick(cfg);
                        }
                    }
                }
            }
        }
        MacDockAction::None
    }

    pub fn handle_mouse_leave(&mut self, hwnd: HWND, cfg: &AppConfig) {
        if !hwnd.0.is_null() && hwnd == self.top_popover.hwnd {
            self.top_popover.tracking_leave = false;
            self.top_popover.dragging_vol = false;
            if self.top_popover.hovered.take().is_some() {
                self.render_top_popover(cfg);
            }
            return;
        }
        if let Some(pi) = self.pane_idx_for_top_hwnd(hwnd) {
            self.panes[pi].top_tracking_leave = false;
            if self.panes[pi].top_hovered.take().is_some()
                || self.panes[pi].top_pressed.take().is_some()
            {
                self.panes[pi].top_dirty = true;
                let mut pane = self.panes.remove(pi);
                self.render_top_bar_pane(&mut pane, cfg);
                self.panes.insert(pi, pane);
            }
            return;
        }
        let Some(pi) = self.pane_idx_for_hwnd(hwnd) else {
            return;
        };
        self.panes[pi].tracking_leave = false;
        self.panes[pi].pressed_idx = None;
        let mut pt = POINT::default();
        let got = unsafe { GetCursorPos(&mut pt).is_ok() };
        let dpi_u = self.panes[pi].dpi_u;
        let (spec, _is_vertical, _, _, _, hud_wing_h) = dock_cross_metrics(cfg, dpi_u);
        let in_band = got
            && self.panes[pi].window_shown
            && self.panes[pi].slide_t >= 0.12
            && self.panes[pi].is_point_in_dock_band(pt, cfg.mac_dock_edge, spec.layout, hud_wing_h, dpi_u);
        let thumb_owned = self.thumb_owner_hwnd == hwnd;
        let in_thumb = thumb_owned && got && self.thumb_popup.contains_point(pt);
        let in_bridge = thumb_owned && got && self.thumb_popup.in_bridge(pt);
        if !in_band {
            self.panes[pi].cursor_in_dock = false;
            self.panes[pi].hover_entered_at = None;
            self.panes[pi].tooltip_shown_after_dwell = false;
            if !in_thumb && !in_bridge {
                self.panes[pi].hovered_idx = None;
            }
            self.panes[pi].dirty_paint = true;
        }
    }

    pub fn handle_thumb_set_cursor(&self) -> LRESULT {
        unsafe {
            let cur = if self.thumb_popup.hovered_card.is_some() {
                IDC_HAND
            } else {
                IDC_ARROW
            };
            let _ = SetCursor(LoadCursorW(None, cur).ok());
        }
        LRESULT(1)
    }

    pub fn handle_thumb_paint(&mut self, cfg: &AppConfig) {
        let pal = effective_taskbar_palette(cfg);
        unsafe {
            self.thumb_popup.paint(
                self.d2d.as_ref(),
                self.dw.as_ref(),
                self.wic.as_ref(),
                cfg,
                &pal,
            );
        }
    }

    pub fn handle_thumb_mouse_move(&mut self, cfg: &AppConfig) {
        if !self.thumb_popup.tracking_leave && !self.thumb_popup.hwnd.0.is_null() {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.thumb_popup.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                if TrackMouseEvent(&mut tme).is_ok() {
                    self.thumb_popup.tracking_leave = true;
                }
            }
        }
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt).is_ok() } {
            if let Some(pi) = self.pane_idx_for_hwnd(self.thumb_owner_hwnd) {
                self.panes[pi].last_inside_time = Some(Instant::now());
            }
            let lx = (pt.x - self.thumb_popup.popup_rect.left) as f32;
            let ly = (pt.y - self.thumb_popup.popup_rect.top) as f32;
            let (hc, hx) = self.thumb_popup.hit_test_client(lx, ly);
            if hc != self.thumb_popup.hovered_card || hx != self.thumb_popup.hovered_close {
                self.thumb_popup.hovered_card = hc;
                self.thumb_popup.hovered_close = hx;
                unsafe {
                    let _ = InvalidateRect(Some(self.thumb_popup.hwnd), None, false);
                }
            }
        }
        let _ = cfg;
    }

    pub fn handle_thumb_mouse_leave(&mut self, cfg: &AppConfig) {
        self.thumb_popup.tracking_leave = false;
        self.thumb_popup.hovered_card = None;
        self.thumb_popup.hovered_close = None;
        if !self.thumb_popup.hwnd.0.is_null() {
            unsafe {
                let _ = InvalidateRect(Some(self.thumb_popup.hwnd), None, false);
            }
        }
        self.tick(cfg);
    }

    pub fn handle_thumb_lbutton_down(&mut self, lx: f32, ly: f32) {
        let (hc, hx) = self.thumb_popup.hit_test_client(lx, ly);
        self.thumb_popup.pressed_card = hc;
        self.thumb_popup.pressed_close = hx;
    }

    pub fn handle_thumb_lbutton_up(&mut self, lx: f32, ly: f32, cfg: &AppConfig) -> MacDockAction {
        let (pc, px) = (
            self.thumb_popup.pressed_card.take(),
            self.thumb_popup.pressed_close.take(),
        );
        let (hc, hx) = self.thumb_popup.hit_test_client(lx, ly);
        let close_idx = hx.or_else(|| if hc.is_some() && hc == px { px } else { None });
        if let Some(ci) = close_idx {
            if let Some(card) = self.thumb_popup.cards.get(ci) {
                let target_hwnd = card.win_hwnd;
                self.flashing_hwnds.remove(&(target_hwnd.0 as isize));
                let closed_ok = close_window_gracefully(target_hwnd);
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                if !closed_ok {
                    // Target is an elevated Administrator window (e.g. Task Manager) protected by
                    // Windows UIPI; bring it forward so the user can interact with or close it directly.
                    bring_window_to_front(target_hwnd);
                }
                self.dirty_windows = true;
                self.mark_dirty_paint();
                self.tick(cfg);
            }
            return MacDockAction::None;
        }
        if let Some(ci) = hc.or(pc) {
            if let Some(card) = self.thumb_popup.cards.get(ci) {
                let target_hwnd = card.win_hwnd;
                self.flashing_hwnds.remove(&(target_hwnd.0 as isize));
                let s_key = self.thumb_popup.slot_key.clone();
                if !s_key.is_empty() {
                    self.last_app_click.insert(s_key, Instant::now());
                }
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                bring_window_to_front(target_hwnd);
                self.dirty_windows = true;
                self.mark_dirty_paint();
            }
        }
        MacDockAction::None
    }

    pub fn handle_thumb_mbutton_up(&mut self, lx: f32, ly: f32, cfg: &AppConfig) {
        let (hc, _) = self.thumb_popup.hit_test_client(lx, ly);
        if let Some(ci) = hc {
            if let Some(card) = self.thumb_popup.cards.get(ci) {
                let target_hwnd = card.win_hwnd;
                self.flashing_hwnds.remove(&(target_hwnd.0 as isize));
                let _ = close_window_gracefully(target_hwnd);
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                self.dirty_windows = true;
                self.mark_dirty_paint();
                self.tick(cfg);
            }
        }
    }

    pub fn handle_lbutton_down(&mut self, hwnd: HWND, lx: f32, ly: f32, cfg: &AppConfig) {
        if !hwnd.0.is_null() && hwnd == self.top_popover.hwnd {
            let hit = self.top_popover.hit_at(lx, ly);
            self.top_popover.hovered = hit;
            if hit == Some(TopBarPopoverHit::VolumeTrack) {
                self.top_popover.dragging_vol = true;
                let tr = self.top_popover.layout.vol_track_r;
                let w = (tr.right - tr.left).max(8.0);
                let pct = (((lx - tr.left) / w).clamp(0.0, 1.0) * 100.0).round() as u8;
                self.tray_vol_pct = pct;
                if pct > 0 {
                    self.tray_vol_muted = false;
                }
                self.render_top_popover(cfg);
            }
            return;
        }
        if let Some(pi) = self.pane_idx_for_top_hwnd(hwnd) {
            let hit = self.panes[pi].hit_top_bar_item(lx, ly);
            self.panes[pi].top_pressed = hit;
            self.panes[pi].top_hovered = hit;
            self.panes[pi].top_dirty = true;
            let mut pane = self.panes.remove(pi);
            self.render_top_bar_pane(&mut pane, cfg);
            self.panes.insert(pi, pane);
            return;
        }
        let Some(pi) = self.pane_idx_for_hwnd(hwnd) else {
            return;
        };
        let hit = self.panes[pi].hit_slot_at_client(lx, ly);
        self.panes[pi].pressed_idx = hit;
        self.pinned_drag = hit.and_then(|sidx| {
            let pin_idx = match self.slots.get(sidx)? {
                DockSlotKind::UserSpacer { pin_idx } if *pin_idx < cfg.mac_dock_pinned.len() => {
                    *pin_idx
                }
                DockSlotKind::PinnedApp { path, .. } => {
                    let low = path.to_ascii_lowercase();
                    cfg.mac_dock_pinned
                        .iter()
                        .position(|a| !is_dock_spacer_pin(a) && a.path.to_ascii_lowercase() == low)
                        .or_else(|| {
                            self.slots
                                .iter()
                                .take(sidx)
                                .filter(|s| is_pinned_slot_kind(s))
                                .count()
                                .checked_sub(0)
                                .filter(|&i| i < cfg.mac_dock_pinned.len())
                        })?
                }
                _ => return None,
            };
            Some(PinnedDragState {
                pane_hwnd: hwnd,
                from_pin_idx: pin_idx,
                to_pin_idx: pin_idx,
                start_x: lx,
                start_y: ly,
                dragging: false,
            })
        });
        // Interactive PBR material impulse ripple at click location (water splash, sonar, glint, droplet)
        self.panes[pi].click_ripple_axis = self.panes[pi].cursor_axis_norm;
        self.panes[pi].click_ripple_t = 0.0;
        self.panes[pi].dirty_paint = true;
        if hit.is_some() {
            self.tick(cfg);
        }
    }

    pub fn handle_lbutton_up(&mut self, hwnd: HWND, lx: f32, ly: f32, cfg: &mut AppConfig) -> MacDockAction {
        if !hwnd.0.is_null() && hwnd == self.top_popover.hwnd {
            let was_drag = self.top_popover.dragging_vol;
            self.top_popover.dragging_vol = false;
            if was_drag {
                let tr = self.top_popover.layout.vol_track_r;
                let w = (tr.right - tr.left).max(8.0);
                let pct = (((lx - tr.left) / w).clamp(0.0, 1.0) * 100.0).round() as u8;
                self.tray_vol_pct = pct;
                if pct > 0 {
                    self.tray_vol_muted = false;
                }
                self.render_top_popover(cfg);
                self.mark_dirty_paint();
                return MacDockAction::TraySetVolume(pct);
            }
            let Some(hit) = self.top_popover.hit_at(lx, ly) else {
                return MacDockAction::None;
            };
            match hit {
                TopBarPopoverHit::WifiRow => {
                    self.top_popover.hide();
                    unsafe {
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                    }
                    return MacDockAction::OpenWifiFlyout;
                }
                TopBarPopoverHit::BluetoothRow => {
                    self.top_popover.hide();
                    unsafe {
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                    }
                    return MacDockAction::OpenBluetoothFlyout;
                }
                TopBarPopoverHit::StudioRow => {
                    self.top_popover.hide();
                    return MacDockAction::OpenSettingsDock;
                }
                TopBarPopoverHit::ToggleDesktopOnly => {
                    cfg.clean_top_bar_desktop_only = !cfg.clean_top_bar_desktop_only;
                    save_config(cfg);
                    self.render_top_popover(cfg);
                    return MacDockAction::ConfigUpdated;
                }
                TopBarPopoverHit::ToggleBarEdge => {
                    cfg.set_clean_top_bar_edge(cfg.clean_top_bar_edge.toggle());
                    save_config(cfg);
                    self.top_popover.hide();
                    return MacDockAction::ConfigUpdated;
                }
                TopBarPopoverHit::ToggleMute => {
                    self.tray_vol_muted = !self.tray_vol_muted;
                    self.render_top_popover(cfg);
                    self.mark_dirty_paint();
                    return MacDockAction::TrayToggleMute;
                }
                TopBarPopoverHit::VolumeTrack => {
                    let tr = self.top_popover.layout.vol_track_r;
                    let w = (tr.right - tr.left).max(8.0);
                    let pct = (((lx - tr.left) / w).clamp(0.0, 1.0) * 100.0).round() as u8;
                    self.tray_vol_pct = pct;
                    if pct > 0 {
                        self.tray_vol_muted = false;
                    }
                    self.render_top_popover(cfg);
                    self.mark_dirty_paint();
                    return MacDockAction::TraySetVolume(pct);
                }
                TopBarPopoverHit::VolumePreset(pct) => {
                    self.tray_vol_pct = pct;
                    self.tray_vol_muted = pct == 0;
                    self.render_top_popover(cfg);
                    self.mark_dirty_paint();
                    return if pct == 0 {
                        MacDockAction::TrayToggleMute
                    } else {
                        MacDockAction::TraySetVolume(pct)
                    };
                }
                TopBarPopoverHit::MediaPrev => {
                    return MacDockAction::MediaPrev;
                }
                TopBarPopoverHit::MediaPlayPause => {
                    self.media_playing = !self.media_playing;
                    self.render_top_popover(cfg);
                    return MacDockAction::MediaPlayPause;
                }
                TopBarPopoverHit::MediaNext => {
                    return MacDockAction::MediaNext;
                }
                TopBarPopoverHit::BatteryRow => {
                    self.top_popover.hide();
                    launch_app_path("ms-settings:powersleep");
                    return MacDockAction::None;
                }
                TopBarPopoverHit::OpenSoundSettings => {
                    self.top_popover.hide();
                    launch_app_path("ms-settings:sound");
                    return MacDockAction::None;
                }
                TopBarPopoverHit::OpenWifiSettings => {
                    self.top_popover.hide();
                    launch_app_path("ms-settings:network-wifi");
                    return MacDockAction::None;
                }
                TopBarPopoverHit::OpenQuickSettings => {
                    self.top_popover.hide();
                    send_win_chord(0x41);
                    return MacDockAction::None;
                }
                TopBarPopoverHit::CalPrevMonth => {
                    self.top_popover.cal_month_offset =
                        (self.top_popover.cal_month_offset - 1).clamp(-120, 120);
                    self.render_top_popover(cfg);
                    return MacDockAction::None;
                }
                TopBarPopoverHit::CalNextMonth => {
                    self.top_popover.cal_month_offset =
                        (self.top_popover.cal_month_offset + 1).clamp(-120, 120);
                    self.render_top_popover(cfg);
                    return MacDockAction::None;
                }
                TopBarPopoverHit::CalToday => {
                    self.top_popover.cal_month_offset = 0;
                    self.render_top_popover(cfg);
                    return MacDockAction::None;
                }
                TopBarPopoverHit::OpenNotifications => {
                    self.top_popover.hide();
                    send_win_chord(0x4E);
                    return MacDockAction::None;
                }
            }
        }
        if let Some(pi) = self.pane_idx_for_top_hwnd(hwnd) {
            let clicked = self.panes[pi].hit_top_bar_item(lx, ly);
            let pressed = self.panes[pi].top_pressed.take();
            self.panes[pi].top_dirty = true;
            let mut pane = self.panes.remove(pi);
            self.render_top_bar_pane(&mut pane, cfg);
            let mon_rc = pane.mon_rect;
            let top_rc = pane.top_win_rect;
            let bar_loc = pane.top_bar_local;
            let slot_rect_opt = clicked.and_then(|it| {
                pane.top_slots.iter().find(|s| s.item == it).map(|s| s.rect)
            });
            self.panes.insert(pi, pane);

            let Some(item) = clicked else {
                return MacDockAction::None;
            };
            if pressed.is_some() && pressed != Some(item) {
                return MacDockAction::None;
            }
            match item {
                CleanTopBarItem::StartLogo => {
                    send_win_chord(0);
                    return MacDockAction::None;
                }
                CleanTopBarItem::ActiveApp => {
                    // Focus / switch overview or open menu
                    send_win_chord(0x09); // Win+Tab
                    return MacDockAction::None;
                }
                CleanTopBarItem::MenuFiles => {
                    launch_app_path("explorer.exe");
                    return MacDockAction::None;
                }
                CleanTopBarItem::MenuWindows => {
                    send_win_chord(0x09); // Win+Tab Task View
                    return MacDockAction::None;
                }
                CleanTopBarItem::MenuStudio => {
                    return MacDockAction::OpenSettingsDock;
                }
                CleanTopBarItem::MenuDock => {
                    self.active_menu_target = (hwnd, mon_rc);
                    let at_bot = cfg.clean_top_bar_edge.is_bottom();
                    let anchor_x = slot_rect_opt
                        .map(|r| top_rc.left + ((r.left + r.right) * 0.5).round() as i32)
                        .unwrap_or(top_rc.left + lx.round() as i32);
                    let anchor_y = if at_bot {
                        top_rc.top + bar_loc.top.round() as i32 - 4
                    } else {
                        top_rc.top + bar_loc.bottom.round() as i32 + 4
                    };
                    return self.show_empty_dock_menu(POINT { x: anchor_x, y: anchor_y }, cfg);
                }
                CleanTopBarItem::HiddenTray => {
                    let anchor_rc = slot_rect_opt
                        .map(|r| RECT {
                            left: top_rc.left + r.left.round() as i32,
                            top: top_rc.top + r.top.round() as i32,
                            right: top_rc.left + r.right.round() as i32,
                            bottom: top_rc.top + r.bottom.round() as i32,
                        })
                        .unwrap_or(RECT {
                            left: top_rc.left + lx.round() as i32 - 12,
                            top: top_rc.top + bar_loc.top.round() as i32,
                            right: top_rc.left + lx.round() as i32 + 12,
                            bottom: top_rc.top + bar_loc.bottom.round() as i32,
                        });
                    let edge_for_popup = if cfg.clean_top_bar_edge.is_bottom() {
                        MacDockEdge::Bottom
                    } else {
                        MacDockEdge::Top
                    };
                    toggle_hidden_tray_overflow(
                        self.hinst,
                        hwnd,
                        self.icon_notify_hwnd,
                        anchor_rc,
                        edge_for_popup,
                        self.glass_menu_theme(cfg),
                    );
                    return MacDockAction::None;
                }
                CleanTopBarItem::Volume
                | CleanTopBarItem::Wifi
                | CleanTopBarItem::Battery
                | CleanTopBarItem::ControlCenter => {
                    let pop_kind = match item {
                        CleanTopBarItem::Volume => TopBarPopoverKind::Volume,
                        CleanTopBarItem::Wifi => TopBarPopoverKind::Wifi,
                        CleanTopBarItem::Battery => TopBarPopoverKind::Battery,
                        _ => TopBarPopoverKind::ControlCenter,
                    };
                    let anchor_x = slot_rect_opt
                        .map(|r| top_rc.left + ((r.left + r.right) * 0.5).round() as i32)
                        .unwrap_or(top_rc.left + lx.round() as i32);
                    let bar_screen = RECT {
                        left: top_rc.left + bar_loc.left.round() as i32,
                        top: top_rc.top + bar_loc.top.round() as i32,
                        right: top_rc.left + bar_loc.right.round() as i32,
                        bottom: top_rc.top + bar_loc.bottom.round() as i32,
                    };
                    self.open_or_toggle_top_popover(
                        pop_kind,
                        anchor_x,
                        bar_screen,
                        mon_rc,
                        self.panes[pi].dpi_u,
                        cfg,
                    );
                    return MacDockAction::None;
                }
                CleanTopBarItem::Search => {
                    self.top_popover.hide();
                    send_win_chord(0x53); // Win+S Spotlight / Windows Search
                    return MacDockAction::None;
                }
                CleanTopBarItem::Clock => {
                    let anchor_x = slot_rect_opt
                        .map(|r| top_rc.left + ((r.left + r.right) * 0.5).round() as i32)
                        .unwrap_or(top_rc.left + lx.round() as i32);
                    let bar_screen = RECT {
                        left: top_rc.left + bar_loc.left.round() as i32,
                        top: top_rc.top + bar_loc.top.round() as i32,
                        right: top_rc.left + bar_loc.right.round() as i32,
                        bottom: top_rc.top + bar_loc.bottom.round() as i32,
                    };
                    self.open_or_toggle_top_popover(
                        TopBarPopoverKind::ClockCalendar,
                        anchor_x,
                        bar_screen,
                        mon_rc,
                        self.panes[pi].dpi_u,
                        cfg,
                    );
                    return MacDockAction::None;
                }
            }
        }
        let Some(pi) = self.pane_idx_for_hwnd(hwnd) else {
            self.cancel_left_press();
            return MacDockAction::None;
        };
        if let Some(drag) = self.pinned_drag.take() {
            if drag.dragging {
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.panes[pi].pressed_idx = None;
                self.panes[pi].dirty_paint = true;
                let is_vertical =
                    matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
                let cursor_axis = if is_vertical { ly } else { lx };
                let final_to = compute_drag_reorder_target(
                    &self.panes[pi].layout,
                    &self.slots,
                    cfg.mac_dock_pinned.len(),
                    is_vertical,
                    cursor_axis,
                );
                if reorder_pinned_app(&mut cfg.mac_dock_pinned, drag.from_pin_idx, final_to) {
                    cfg.dock_sync_win_pins = false;
                    save_config(cfg);
                    self.dirty_windows = true;
                    self.mark_dirty_paint();
                    return MacDockAction::ConfigUpdated;
                }
                return MacDockAction::None;
            }
        }
        let clicked = self.panes[pi].hit_slot_at_client(lx, ly);
        let pressed = self.panes[pi].pressed_idx.take();
        self.panes[pi].dirty_paint = true;
        // If dock magnification shifted slots by a few pixels between mouse-down and mouse-up,
        // fall back cleanly to `pressed` so fast clicks on dock icons are never dropped.
        let Some(idx) = clicked.or(pressed) else {
            return MacDockAction::None;
        };
        let Some(slot) = self.slots.get(idx).cloned() else {
            return MacDockAction::None;
        };
        let shift_held = unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 };
        let ctrl_held = unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 };
        let id_key = slot_id_key(&slot);
        match slot {
            DockSlotKind::StartLauncher => {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                if cfg.mac_dock_bounce {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                }
                trigger_start_menu();
                MacDockAction::None
            }
            DockSlotKind::SearchButton => {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                if cfg.mac_dock_bounce {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                }
                send_win_chord(0x53); // Win+S Search
                MacDockAction::None
            }
            DockSlotKind::TaskViewButton | DockSlotKind::ActiveAppChip { .. } => {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                if cfg.mac_dock_bounce {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                }
                send_win_chord(0x09); // Win+Tab Task View
                MacDockAction::None
            }
            DockSlotKind::HiddenTrayChevron => {
                self.thumb_popup.hide();
                self.top_popover.hide();
                self.thumb_owner_hwnd = HWND::default();
                self.panes[pi].hovered_idx = None;
                self.mark_dirty_paint();
                if cfg.mac_dock_bounce {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                }
                let anchor_rc = self.slot_screen_rect(pi, idx);
                toggle_hidden_tray_overflow(
                    self.hinst,
                    self.panes[pi].hwnd,
                    self.icon_notify_hwnd,
                    anchor_rc,
                    cfg.mac_dock_edge,
                    self.glass_menu_theme(cfg),
                );
                MacDockAction::None
            }
            DockSlotKind::EmojiButton => {
                self.thumb_popup.hide();
                self.top_popover.hide();
                self.thumb_owner_hwnd = HWND::default();
                self.panes[pi].hovered_idx = None;
                self.mark_dirty_paint();
                if cfg.mac_dock_bounce {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                }
                let anchor_rc = self.slot_screen_rect(pi, idx);
                toggle_anchored_emoji_panel(anchor_rc, cfg.mac_dock_edge);
                MacDockAction::None
            }
            DockSlotKind::InputIndicator { .. } => {
                self.thumb_popup.hide();
                self.top_popover.hide();
                self.thumb_owner_hwnd = HWND::default();
                self.panes[pi].hovered_idx = None;
                self.mark_dirty_paint();
                if cfg.mac_dock_bounce {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                }
                let anchor_rc = self.slot_screen_rect(pi, idx);
                self.show_input_language_menu(pi, anchor_rc, cfg);
                MacDockAction::None
            }
            DockSlotKind::TrayStatusCluster => {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                self.panes[pi].hovered_idx = None;
                self.mark_dirty_paint();
                if cfg.mac_dock_bounce {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                }
                let anchor_rc = self.slot_screen_rect(pi, idx);
                let mon_rc = self.panes[pi].mon_rect;
                let dpi_u = self.panes[pi].dpi_u;
                self.open_or_toggle_dock_popover(
                    TopBarPopoverKind::ControlCenter,
                    anchor_rc,
                    cfg.mac_dock_edge,
                    mon_rc,
                    dpi_u,
                    cfg,
                );
                MacDockAction::None
            }
            DockSlotKind::ClockModule { .. } => {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                self.panes[pi].hovered_idx = None;
                self.mark_dirty_paint();
                if cfg.mac_dock_bounce {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                }
                let anchor_rc = self.slot_screen_rect(pi, idx);
                let mon_rc = self.panes[pi].mon_rect;
                let dpi_u = self.panes[pi].dpi_u;
                self.open_or_toggle_dock_popover(
                    TopBarPopoverKind::ClockCalendar,
                    anchor_rc,
                    cfg.mac_dock_edge,
                    mon_rc,
                    dpi_u,
                    cfg,
                );
                MacDockAction::None
            }
            DockSlotKind::ShowDesktopSliver => {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                if cfg.mac_dock_bounce {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                }
                send_win_chord(0x44); // Win+D Show Desktop
                MacDockAction::None
            }
            DockSlotKind::StudioLauncher => {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                self.pop_until
                    .insert(id_key, Instant::now() + Duration::from_millis(180));
                MacDockAction::OpenSettingsDock
            }
            DockSlotKind::TrashBin { .. } => {
                self.thumb_popup.hide();
                self.thumb_owner_hwnd = HWND::default();
                self.pop_until
                    .insert(id_key, Instant::now() + Duration::from_millis(180));
                launch_app_path("shell:RecycleBinFolder");
                MacDockAction::None
            }
            DockSlotKind::PinnedApp { path, windows, .. } => {
                for w in &windows {
                    self.flashing_hwnds.remove(&(w.hwnd.0 as isize));
                }
                if self.last_app_click.len() > 64 {
                    self.last_app_click.clear();
                }
                let within_dblclk = self
                    .last_app_click
                    .get(&id_key)
                    .map(|t| t.elapsed() < Duration::from_millis(650))
                    .unwrap_or(false);
                self.last_app_click.insert(id_key.clone(), Instant::now());
                let target = if !path.is_empty() {
                    path.clone()
                } else {
                    windows.first().map(|w| w.exe_path.clone()).unwrap_or_default()
                };
                if ctrl_held && shift_held && !target.is_empty() {
                    let resolved = self.resolve_shortcut_target(&target);
                    let run_t = if !resolved.is_empty() { resolved } else { target };
                    unsafe { run_as_admin(&run_t); }
                } else if shift_held && !target.is_empty() {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                    launch_app_path(&target);
                } else if windows.is_empty() {
                    if !within_dblclk {
                        if cfg.mac_dock_bounce {
                            self.bounce_until
                                .insert(id_key, Instant::now() + Duration::from_millis(2400));
                        }
                        launch_app_path(&path);
                    }
                } else if windows.len() >= 2 {
                    if within_dblclk
                        || (self.thumb_popup.visible
                            && self.thumb_owner_hwnd == hwnd
                            && self.thumb_popup.slot_key == id_key)
                    {
                        self.thumb_popup.hide();
                        self.thumb_owner_hwnd = HWND::default();
                        activate_or_toggle_windows(&windows);
                    } else if let Some(item) = self.panes[pi].layout.iter().find(|it| it.slot_idx == idx).cloned() {
                        let pane = self.panes[pi].mon_rect;
                        let _ = pane;
                        let anchor = RECT {
                            left: self.panes[pi].canvas_rect.left + item.slot_rect.left.round() as i32,
                            top: self.panes[pi].canvas_rect.top + item.slot_rect.top.round() as i32,
                            right: self.panes[pi].canvas_rect.left + item.slot_rect.right.round() as i32,
                            bottom: self.panes[pi].canvas_rect.top + item.slot_rect.bottom.round() as i32,
                        };
                        let panes = std::mem::take(&mut self.panes);
                        self.open_thumb_popup_for_pane(&panes[pi], &id_key, &windows, anchor, cfg);
                        self.panes = panes;
                    } else {
                        activate_or_toggle_windows(&windows);
                    }
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                    self.dirty_windows = true;
                } else {
                    self.thumb_popup.hide();
                    self.thumb_owner_hwnd = HWND::default();
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                    activate_or_toggle_windows(&windows);
                    self.dirty_windows = true;
                }
                MacDockAction::None
            }
            DockSlotKind::RunningApp { exe_path, windows, .. } => {
                for w in &windows {
                    self.flashing_hwnds.remove(&(w.hwnd.0 as isize));
                }
                if self.last_app_click.len() > 64 {
                    self.last_app_click.clear();
                }
                let within_dblclk = self
                    .last_app_click
                    .get(&id_key)
                    .map(|t| t.elapsed() < Duration::from_millis(650))
                    .unwrap_or(false);
                self.last_app_click.insert(id_key.clone(), Instant::now());
                let target = running_launch_target(&exe_path, &windows);
                if ctrl_held && shift_held && !target.is_empty() {
                    unsafe { run_as_admin(&target); }
                } else if shift_held && !target.is_empty() {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                    launch_app_path(&target);
                } else if windows.len() >= 2 {
                    if within_dblclk
                        || (self.thumb_popup.visible
                            && self.thumb_owner_hwnd == hwnd
                            && self.thumb_popup.slot_key == id_key)
                    {
                        self.thumb_popup.hide();
                        self.thumb_owner_hwnd = HWND::default();
                        activate_or_toggle_windows(&windows);
                    } else if let Some(item) = self.panes[pi].layout.iter().find(|it| it.slot_idx == idx).cloned() {
                        let anchor = RECT {
                            left: self.panes[pi].canvas_rect.left + item.slot_rect.left.round() as i32,
                            top: self.panes[pi].canvas_rect.top + item.slot_rect.top.round() as i32,
                            right: self.panes[pi].canvas_rect.left + item.slot_rect.right.round() as i32,
                            bottom: self.panes[pi].canvas_rect.top + item.slot_rect.bottom.round() as i32,
                        };
                        let panes = std::mem::take(&mut self.panes);
                        self.open_thumb_popup_for_pane(&panes[pi], &id_key, &windows, anchor, cfg);
                        self.panes = panes;
                    } else {
                        activate_or_toggle_windows(&windows);
                    }
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                    self.dirty_windows = true;
                } else {
                    self.thumb_popup.hide();
                    self.thumb_owner_hwnd = HWND::default();
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                    activate_or_toggle_windows(&windows);
                    self.dirty_windows = true;
                }
                MacDockAction::None
            }
            DockSlotKind::UserSpacer { .. }
            | DockSlotKind::Divider
            | DockSlotKind::EndDivider
            | DockSlotKind::IslandGap
            | DockSlotKind::FlexSpacer => MacDockAction::None,
        }
    }

    pub fn handle_mbutton_up(&mut self, hwnd: HWND, lx: f32, ly: f32, cfg: &AppConfig) -> MacDockAction {
        let Some(pi) = self.pane_idx_for_hwnd(hwnd) else {
            return MacDockAction::None;
        };
        let Some(idx) = self.panes[pi].hit_slot_at_client(lx, ly) else {
            return MacDockAction::None;
        };
        let Some(slot) = self.slots.get(idx).cloned() else {
            return MacDockAction::None;
        };
        let id_key = slot_id_key(&slot);
        match slot {
            DockSlotKind::PinnedApp { path, windows, .. } => {
                if cfg.w_apps.middle_click_action == 1 && !windows.is_empty() {
                    if let Some(w) = windows.first() {
                        let _ = close_window_gracefully(w.hwnd);
                        self.dirty_windows = true;
                        self.mark_dirty_paint();
                    }
                    return MacDockAction::None;
                }
                if cfg.w_apps.middle_click_action == 2 && !windows.is_empty() {
                    for w in &windows {
                        unsafe {
                            let _ = ShowWindow(w.hwnd, SW_MINIMIZE);
                        }
                    }
                    self.dirty_windows = true;
                    self.mark_dirty_paint();
                    return MacDockAction::None;
                }
                let target = if !path.is_empty() {
                    path
                } else {
                    windows.first().map(|w| w.exe_path.clone()).unwrap_or_default()
                };
                if !target.is_empty() {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                    launch_app_path(&target);
                    self.mark_dirty_paint();
                }
                MacDockAction::None
            }
            DockSlotKind::RunningApp { exe_path, windows, .. } => {
                if cfg.w_apps.middle_click_action == 1 && !windows.is_empty() {
                    if let Some(w) = windows.first() {
                        let _ = close_window_gracefully(w.hwnd);
                        self.dirty_windows = true;
                        self.mark_dirty_paint();
                    }
                    return MacDockAction::None;
                }
                if cfg.w_apps.middle_click_action == 2 && !windows.is_empty() {
                    for w in &windows {
                        unsafe {
                            let _ = ShowWindow(w.hwnd, SW_MINIMIZE);
                        }
                    }
                    self.dirty_windows = true;
                    self.mark_dirty_paint();
                    return MacDockAction::None;
                }
                let target = running_launch_target(&exe_path, &windows);
                if !target.is_empty() {
                    self.pop_until
                        .insert(id_key, Instant::now() + Duration::from_millis(180));
                    launch_app_path(&target);
                    self.mark_dirty_paint();
                }
                MacDockAction::None
            }
            DockSlotKind::TrayStatusCluster => {
                let prev_muted = self.tray_vol_muted;
                self.tray_vol_muted = !self.tray_vol_muted;
                self.tray_anim.on_volume_change(
                    self.tray_vol_pct,
                    self.tray_vol_pct,
                    prev_muted,
                    self.tray_vol_muted,
                    true,
                );
                self.vol_osd_until = Some(Instant::now() + Duration::from_millis(1450));
                self.mark_dirty_paint();
                MacDockAction::TrayToggleMute
            }
            _ => MacDockAction::None,
        }
    }

    pub fn handle_mouse_wheel(
        &mut self,
        hwnd: HWND,
        delta: i16,
        sx: i32,
        sy: i32,
        cfg: &mut AppConfig,
    ) -> MacDockAction {
        if let Some(pi) = self.pane_idx_for_top_hwnd(hwnd) {
            if !self.panes[pi].top_shown {
                return MacDockAction::None;
            }
            let now = Instant::now();
            let stale = self
                .wheel_last_at
                .map(|t| now.duration_since(t) > Duration::from_millis(450))
                .unwrap_or(true);
            let d = delta as i32;
            if stale || (self.wheel_accum != 0 && self.wheel_accum.signum() != d.signum()) {
                self.wheel_accum = 0;
            }
            self.wheel_last_at = Some(now);
            self.wheel_accum = (self.wheel_accum + d).clamp(-360, 360);
            if self.wheel_accum.abs() < 120 {
                return MacDockAction::None;
            }
            let notches = (self.wheel_accum / 120).clamp(-2, 2);
            self.wheel_accum %= 120;
            let unit = cfg.w_tray.wheel_step_pct.clamp(1, 10) as i32;
            let prev_v = self.tray_vol_pct;
            let prev_m = self.tray_vol_muted;
            let next_v = (self.tray_vol_pct as i32 + notches * unit).clamp(0, 100) as u8;
            self.tray_vol_pct = next_v;
            if next_v > 0 {
                self.tray_vol_muted = false;
            }
            self.tray_anim.on_volume_change(
                prev_v,
                next_v,
                prev_m,
                self.tray_vol_muted,
                cfg.w_tray.show_osd_on_scroll,
            );
            self.mark_dirty_paint();
            return MacDockAction::TraySetVolume(next_v);
        }
        let Some(pi) = self.pane_idx_for_hwnd(hwnd) else {
            return MacDockAction::None;
        };
        if !self.panes[pi].window_shown {
            return MacDockAction::None;
        }
        let lx = (sx - self.panes[pi].canvas_rect.left) as f32;
        let ly = (sy - self.panes[pi].canvas_rect.top) as f32;
        let Some(idx) = self.panes[pi].hit_slot_at_client(lx, ly) else {
            return MacDockAction::None;
        };
        let Some(slot) = self.slots.get(idx).cloned() else {
            return MacDockAction::None;
        };
        let now = Instant::now();
        let stale = self
            .wheel_last_at
            .map(|t| now.duration_since(t) > Duration::from_millis(450))
            .unwrap_or(true);
        let d = delta as i32;
        if stale || (self.wheel_accum != 0 && self.wheel_accum.signum() != d.signum()) {
            self.wheel_accum = 0;
        }
        self.wheel_last_at = Some(now);
        self.wheel_accum = (self.wheel_accum + d).clamp(-360, 360);
        if self.wheel_accum.abs() < 120 {
            return MacDockAction::None;
        }
        let notches = (self.wheel_accum / 120).clamp(-2, 2);
        self.wheel_accum %= 120;
        match slot {
            DockSlotKind::TrayStatusCluster => {
                let unit = cfg.w_tray.wheel_step_pct.clamp(1, 10) as i32;
                let prev_v = self.tray_vol_pct;
                let prev_m = self.tray_vol_muted;
                let next_v = (self.tray_vol_pct as i32 + notches * unit).clamp(0, 100) as u8;
                self.tray_vol_pct = next_v;
                if next_v > 0 {
                    self.tray_vol_muted = false;
                }
                self.tray_anim.on_volume_change(
                    prev_v,
                    next_v,
                    prev_m,
                    self.tray_vol_muted,
                    cfg.w_tray.show_osd_on_scroll,
                );
                if cfg.w_tray.show_osd_on_scroll {
                    self.vol_osd_until = Some(Instant::now() + Duration::from_millis(1450));
                }
                self.mark_dirty_paint();
                return MacDockAction::TraySetVolume(next_v);
            }
            DockSlotKind::ClockModule { .. } => match cfg.w_clock.wheel_action {
                DockClockWheelAction::AdjustVolume => {
                    let unit = cfg.w_tray.wheel_step_pct.clamp(1, 10) as i32;
                    let prev_v = self.tray_vol_pct;
                    let prev_m = self.tray_vol_muted;
                    let next_v = (self.tray_vol_pct as i32 + notches * unit).clamp(0, 100) as u8;
                    self.tray_vol_pct = next_v;
                    if next_v > 0 {
                        self.tray_vol_muted = false;
                    }
                    self.tray_anim.on_volume_change(
                        prev_v,
                        next_v,
                        prev_m,
                        self.tray_vol_muted,
                        cfg.w_tray.show_osd_on_scroll,
                    );
                    if cfg.w_tray.show_osd_on_scroll {
                        self.vol_osd_until = Some(Instant::now() + Duration::from_millis(1450));
                    }
                    self.mark_dirty_paint();
                    return MacDockAction::TraySetVolume(next_v);
                }
                DockClockWheelAction::CycleTimezoneOffset => {
                    let next_tz = (cfg.w_clock.tz_offset_half_hours as i32 + notches).clamp(-24, 28) as i8;
                    cfg.w_clock.tz_offset_half_hours = next_tz;
                    save_config(cfg);
                    self.dirty_windows = true;
                    self.mark_dirty_paint();
                    return MacDockAction::ConfigUpdated;
                }
                DockClockWheelAction::None => {}
            },
            DockSlotKind::PinnedApp { windows, .. }
            | DockSlotKind::RunningApp { windows, .. } => {
                if cfg.w_apps.wheel_action == 0 && !windows.is_empty() {
                    activate_or_toggle_windows(&windows);
                }
            }
            _ => {}
        }
        MacDockAction::None
    }

    pub fn handle_rbutton_up(&mut self, hwnd: HWND, lx: f32, ly: f32, cfg: &mut AppConfig) -> MacDockAction {
        if let Some(pi) = self.pane_idx_for_top_hwnd(hwnd) {
            let mon_rc = self.panes[pi].mon_rect;
            let top_rc = self.panes[pi].top_win_rect;
            let bar_loc = self.panes[pi].top_bar_local;
            let hit_item = self.panes[pi].hit_top_bar_item(lx, ly);
            self.active_menu_target = (hwnd, mon_rc);
            let at_bot = cfg.clean_top_bar_edge.is_bottom();
            let popup_pt = POINT {
                x: top_rc.left + lx.round() as i32,
                y: if at_bot {
                    top_rc.top + bar_loc.top.round() as i32 - 4
                } else {
                    top_rc.top + bar_loc.bottom.round() as i32 + 4
                },
            };
            if hit_item == Some(CleanTopBarItem::StartLogo) {
                return self.show_start_winx_menu(popup_pt, cfg);
            }
            return self.show_empty_dock_menu(popup_pt, cfg);
        }
        let Some(pi) = self.pane_idx_for_hwnd(hwnd) else {
            return MacDockAction::None;
        };
        let mut pt = POINT {
            x: lx.round() as i32,
            y: ly.round() as i32,
        };
        if unsafe { ClientToScreen(hwnd, &mut pt) }.as_bool() == false {
            if unsafe { GetCursorPos(&mut pt).is_err() } {
                return MacDockAction::None;
            }
        }
        let client_x = (pt.x - self.panes[pi].canvas_rect.left) as f32;
        let client_y = (pt.y - self.panes[pi].canvas_rect.top) as f32;
        let hit = self.panes[pi].hit_slot_at_client(client_x, client_y);
        self.active_menu_target = (hwnd, self.panes[pi].mon_rect);

        // Hide hover tooltip and thumbnail preview immediately and anchor menu outside shelf & wing
        self.thumb_popup.hide();
        self.thumb_owner_hwnd = HWND::default();
        self.menu_open = true;
        self.panes[pi].dirty_paint = true;
        self.tick(cfg);
        let wing_top_s = self.panes[pi]
            .hud_wing_local
            .as_ref()
            .map(|(r, _, _)| self.panes[pi].canvas_rect.top + r.top.round() as i32)
            .unwrap_or(self.panes[pi].shelf_rect.top);
        let wing_bot_s = self.panes[pi]
            .hud_wing_local
            .as_ref()
            .map(|(r, _, _)| self.panes[pi].canvas_rect.top + r.bottom.round() as i32)
            .unwrap_or(self.panes[pi].shelf_rect.bottom);
        let popup_pt = match cfg.mac_dock_edge {
            MacDockEdge::Bottom => POINT {
                x: pt.x,
                y: self.panes[pi].shelf_rect.top.min(wing_top_s) - 4,
            },
            MacDockEdge::Top => POINT {
                x: pt.x,
                y: self.panes[pi].shelf_rect.bottom.max(wing_bot_s) + 4,
            },
            MacDockEdge::Left => POINT {
                x: self.panes[pi].shelf_rect.right + 4,
                y: pt.y,
            },
            MacDockEdge::Right => POINT {
                x: self.panes[pi].shelf_rect.left - 4,
                y: pt.y,
            },
        };

        let Some(idx) = hit else {
            return self.show_empty_dock_menu(popup_pt, cfg);
        };
        let Some(slot) = self.slots.get(idx).cloned() else {
            self.menu_open = false;
            return MacDockAction::None;
        };
        match slot {
            DockSlotKind::StartLauncher => self.show_start_winx_menu(popup_pt, cfg),
            DockSlotKind::HiddenTrayChevron
            | DockSlotKind::EmojiButton
            | DockSlotKind::TrayStatusCluster
            | DockSlotKind::InputIndicator { .. } => {
                self.show_tray_menu(popup_pt, cfg)
            }
            DockSlotKind::ClockModule { .. } => self.show_clock_menu(popup_pt, cfg),
            DockSlotKind::SearchButton
            | DockSlotKind::TaskViewButton
            | DockSlotKind::StudioLauncher
            | DockSlotKind::ActiveAppChip { .. }
            | DockSlotKind::ShowDesktopSliver => self.show_empty_dock_menu(popup_pt, cfg),
            DockSlotKind::TrashBin { items } => self.show_trash_menu(popup_pt, items > 0, cfg),
            DockSlotKind::UserSpacer { pin_idx } => self.show_spacer_menu(popup_pt, pin_idx, cfg),
            DockSlotKind::PinnedApp {
                name,
                path,
                windows,
                ..
            } => {
                let pin_idx = cfg
                    .mac_dock_pinned
                    .iter()
                    .position(|a| !is_dock_spacer_pin(a) && a.path.eq_ignore_ascii_case(&path));
                self.show_app_menu(popup_pt, &name, &path, &windows, true, pin_idx, cfg)
            }
            DockSlotKind::RunningApp {
                name,
                exe_path,
                windows,
                ..
            } => self.show_app_menu(popup_pt, &name, &exe_path, &windows, false, None, cfg),
            DockSlotKind::Divider
            | DockSlotKind::EndDivider
            | DockSlotKind::IslandGap
            | DockSlotKind::FlexSpacer => self.show_empty_dock_menu(popup_pt, cfg),
        }
    }

    pub fn handle_drop_files(
        &mut self,
        hwnd: HWND,
        wparam: WPARAM,
        cfg: &mut AppConfig,
    ) -> MacDockAction {
        let hdrop = HDROP(wparam.0 as *mut c_void);
        if hdrop.0.is_null() {
            return MacDockAction::None;
        }
        let mut drop_pt = POINT::default();
        let mut raw_paths: Vec<String> = Vec::new();
        unsafe {
            let _ = DragQueryPoint(hdrop, &mut drop_pt);
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            for i in 0..count.min(MAX_PINNED_APPS as u32) {
                let len = DragQueryFileW(hdrop, i, None);
                if len == 0 {
                    continue;
                }
                let mut buf = vec![0u16; (len as usize) + 1];
                let got = DragQueryFileW(hdrop, i, Some(&mut buf));
                if got > 0 {
                    let s = String::from_utf16_lossy(&buf[..got as usize]).trim().to_string();
                    if !s.is_empty() {
                        raw_paths.push(s);
                    }
                }
            }
            DragFinish(hdrop);
        }
        if raw_paths.is_empty() {
            return MacDockAction::None;
        }

        // Normalize dropped .lnk files that point to Store/UWP AUMIDs while preserving normal .lnk/.exe paths
        let normalized: Vec<(String, String)> = raw_paths
            .into_iter()
            .filter(|p| is_pinnable_drop_path(p))
            .map(|p| {
                let disp_name = derive_dropped_pin_name(&p);
                let effective = if p.to_ascii_lowercase().ends_with(".lnk") {
                    let resolved = self.resolve_shortcut_target(&p);
                    if resolved.to_ascii_lowercase().starts_with("shell:appsfolder\\") {
                        resolved
                    } else {
                        p
                    }
                } else {
                    p
                };
                (disp_name, effective)
            })
            .collect();

        let is_vertical = matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
        let drop_axis = if is_vertical {
            drop_pt.y as f32
        } else {
            drop_pt.x as f32
        };
        let insert_at = self
            .pane_idx_for_hwnd(hwnd)
            .map(|pi| {
                compute_drop_pin_insert_index(
                    &self.panes[pi].layout,
                    &self.slots,
                    cfg.mac_dock_pinned.len(),
                    is_vertical,
                    drop_axis,
                )
            })
            .unwrap_or(cfg.mac_dock_pinned.len());

        if pin_dropped_items_at(cfg, &normalized, insert_at) {
            cfg.dock_sync_win_pins = false;
            save_config(cfg);
            self.clear_icon_cache();
            self.dirty_windows = true;
            self.mark_dirty_paint();
            return MacDockAction::ConfigUpdated;
        }
        MacDockAction::None
    }

    fn slot_screen_rect(&self, pi: usize, idx: usize) -> RECT {
        let Some(pane) = self.panes.get(pi) else {
            return RECT::default();
        };
        let canvas_rc = pane.canvas_rect;
        pane.layout
            .iter()
            .find(|it| it.slot_idx == idx)
            .map(|it| RECT {
                left: canvas_rc.left + it.slot_rect.left.round() as i32,
                top: canvas_rc.top + it.slot_rect.top.round() as i32,
                right: canvas_rc.left + it.slot_rect.right.round() as i32,
                bottom: canvas_rc.top + it.slot_rect.bottom.round() as i32,
            })
            .unwrap_or(canvas_rc)
    }

    fn show_input_language_menu(&mut self, pi: usize, anchor_rc: RECT, cfg: &AppConfig) {
        let target_fg = unsafe { GetForegroundWindow() };
        let layouts = enumerate_installed_keyboard_layouts();
        let active_hkl = query_active_hkl_for_window(&self.panes, target_fg);

        self.menu_open = true;
        let (menu_hw, menu_mon, dpi_u) = self
            .panes
            .get(pi)
            .map(|p| (p.hwnd, p.mon_rect, p.dpi_u))
            .unwrap_or_else(|| (self.menu_hwnd(), self.menu_mon_rect(), 1.0));
        let half_est_w = (128.0 * dpi_u).round() as i32;
        let anchor_cx = (anchor_rc.left + anchor_rc.right) / 2;
        let popup_pt = match cfg.mac_dock_edge {
            MacDockEdge::Bottom => POINT {
                x: (anchor_cx - half_est_w).max(menu_mon.left + 8),
                y: anchor_rc.top - (8.0 * dpi_u).round() as i32,
            },
            MacDockEdge::Top => POINT {
                x: (anchor_cx - half_est_w).max(menu_mon.left + 8),
                y: anchor_rc.bottom + (8.0 * dpi_u).round() as i32,
            },
            MacDockEdge::Left => POINT {
                x: anchor_rc.right + (8.0 * dpi_u).round() as i32,
                y: (anchor_rc.top + anchor_rc.bottom) / 2,
            },
            MacDockEdge::Right => POINT {
                x: anchor_rc.left - (8.0 * dpi_u).round() as i32,
                y: (anchor_rc.top + anchor_rc.bottom) / 2,
            },
        };

        let mut keep_focus = false;
        let (chosen, prev_fg) = unsafe {
            let prev_fg = force_foreground_for_menu(menu_hw);
            let Ok(hmenu) = CreatePopupMenu() else {
                self.menu_open = false;
                restore_prev_fg(menu_hw, prev_fg);
                return;
            };
            let hdr = to_wide("Keyboard & Input");
            let _ = AppendMenuW(hmenu, MF_STRING | MF_GRAYED, 0, PCWSTR(hdr.as_ptr()));
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            for (i, lay) in layouts.iter().enumerate() {
                let tag = lay.badge_tag().replace('\n', " ");
                let lbl = to_wide(&format!("{}  —  {}", tag, lay.display_name));
                let flags = if lay.hkl == active_hkl
                    || (active_hkl == 0 && i == 0)
                    || ((lay.hkl & 0xFFFF) == (active_hkl & 0xFFFF) && layouts.len() == 1)
                {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING | MF_UNCHECKED
                };
                let _ = AppendMenuW(hmenu, flags, 1000 + i, PCWSTR(lbl.as_ptr()));
            }
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let w_cycle = to_wide("Switch Next Layout (Win+Space)");
            let _ = AppendMenuW(hmenu, MF_STRING, 2001, PCWSTR(w_cycle.as_ptr()));
            let w_kbd = to_wide("Touch Keyboard");
            let _ = AppendMenuW(hmenu, MF_STRING, 2002, PCWSTR(w_kbd.as_ptr()));
            let w_set = to_wide("Language & Keyboard Settings...");
            let _ = AppendMenuW(hmenu, MF_STRING, 2003, PCWSTR(w_set.as_ptr()));

            let cmd = self.track_glass_hmenu(menu_hw, hmenu, popup_pt, cfg, menu_mon);
            let _ = DestroyMenu(hmenu);
            (cmd, prev_fg)
        };
        self.menu_open = false;

        if chosen >= 1000 && chosen < 1000 + layouts.len() {
            let lay = &layouts[chosen - 1000];
            apply_keyboard_layout_to_window(target_fg, lay.hkl);
            let new_tag = lay.badge_tag();
            self.tray_input_tag = new_tag.clone();
            for s in &mut self.slots {
                if let DockSlotKind::InputIndicator { tag } = s {
                    *tag = new_tag.clone();
                }
            }
            self.dirty_windows = true;
            self.mark_dirty_paint();
        } else if chosen == 2001 {
            if !target_fg.0.is_null() && unsafe { IsWindow(Some(target_fg)).as_bool() } {
                unsafe {
                    let _ = SetForegroundWindow(target_fg);
                }
            }
            send_win_chord(0x20);
            keep_focus = true;
            self.dirty_windows = true;
            self.mark_dirty_paint();
        } else if chosen == 2002 {
            keep_focus = true;
            launch_app_path("TabTip.exe");
        } else if chosen == 2003 {
            keep_focus = true;
            launch_app_path("ms-settings:regionlanguage");
        }
        if !keep_focus {
            unsafe {
                restore_prev_fg(menu_hw, prev_fg);
            }
        }
    }

    fn glass_menu_theme(&self, cfg: &AppConfig) -> crate::glass_menu::GlassMenuTheme {
        compute_dock_glass_menu_theme(cfg)
    }

    unsafe fn track_glass_hmenu(
        &self,
        menu_hw: HWND,
        hmenu: HMENU,
        pt: POINT,
        cfg: &AppConfig,
        menu_mon: RECT,
    ) -> usize {
        crate::glass_menu::track_hmenu_as_glass(
            self.hinst,
            menu_hw,
            hmenu,
            pt,
            cfg.mac_dock_edge,
            menu_mon,
            self.glass_menu_theme(cfg),
        )
    }

    fn show_start_winx_menu(&mut self, pt: POINT, cfg: &mut AppConfig) -> MacDockAction {
        self.menu_open = true;
        let (menu_hw, menu_mon) = (self.menu_hwnd(), self.menu_mon_rect());
        let mut action = MacDockAction::None;
        let mut keep_focus = false;
        unsafe {
            let prev_fg = force_foreground_for_menu(menu_hw);
            if let Ok(hmenu) = CreatePopupMenu() {
                add_menu_item(hmenu, IDM_WINX_APPS, "Installed Apps");
                add_menu_item(hmenu, IDM_WINX_POWER, "Power Options");
                add_menu_item(hmenu, IDM_WINX_EVENTVWR, "Event Viewer");
                add_menu_item(hmenu, IDM_WINX_SYSTEM, "System");
                add_menu_item(hmenu, IDM_WINX_DEVMGMT, "Device Manager");
                add_menu_item(hmenu, IDM_WINX_NETWORK, "Network Connections");
                add_menu_item(hmenu, IDM_WINX_DISKMGMT, "Disk Management");
                add_menu_item(hmenu, IDM_WINX_COMPMGMT, "Computer Management");
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                add_menu_item(hmenu, IDM_WINX_TERMINAL, "Terminal");
                add_menu_item(hmenu, IDM_WINX_TERMINAL_ADMIN, "Terminal (Admin)");
                add_menu_item(hmenu, IDM_DOCK_TASKMGR, "Task Manager");
                add_menu_item(hmenu, IDM_WINX_SETTINGS, "Settings");
                add_menu_item(hmenu, IDM_DOCK_EXPLORER, "File Explorer");
                add_menu_item(hmenu, IDM_WINX_SEARCH, "Search");
                add_menu_item(hmenu, IDM_WINX_RUN, "Run...");
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                add_menu_item(hmenu, IDM_DOCK_SHOW_DESKTOP, "Desktop");
                add_menu_item(hmenu, IDM_WINX_LOCK, "Lock Screen");
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                append_clean_top_bar_quick_toggle(hmenu, cfg);
                append_dock_icon_size_submenu(hmenu, cfg);
                append_widget_customize_submenu(hmenu, TaskbarWidgetId::Utilities, cfg);
                append_widget_customize_submenu(hmenu, TaskbarWidgetId::ShelfFrame, cfg);
                add_menu_item(hmenu, IDM_DOCK_SYNC_WIN_PINS, "Sync Pins from Windows Taskbar");
                add_menu_item(hmenu, IDM_DOCK_SETTINGS, "Customize Dock Theme...");
                add_menu_item(hmenu, IDM_DOCK_EXIT_DOCK, "Switch to Standard Taskbar Theme");

                let cmd = self.track_glass_hmenu(menu_hw, hmenu, pt, cfg, menu_mon);
                let _ = DestroyMenu(hmenu);
                if let Some(w_act) = self.handle_widget_menu_cmd(cmd, cfg) {
                    action = w_act;
                } else {
                match cmd {
                    IDM_WINX_APPS => { keep_focus = true; launch_app_path("ms-settings:appsfeatures"); }
                    IDM_WINX_POWER => { keep_focus = true; launch_app_path("ms-settings:powersleep"); }
                    IDM_WINX_EVENTVWR => { keep_focus = true; launch_app_path("eventvwr.msc"); }
                    IDM_WINX_SYSTEM => { keep_focus = true; launch_app_path("ms-settings:about"); }
                    IDM_WINX_DEVMGMT => { keep_focus = true; launch_app_path("devmgmt.msc"); }
                    IDM_WINX_NETWORK => { keep_focus = true; launch_app_path("ms-settings:network"); }
                    IDM_WINX_DISKMGMT => { keep_focus = true; launch_app_path("diskmgmt.msc"); }
                    IDM_WINX_COMPMGMT => { keep_focus = true; launch_app_path("compmgmt.msc"); }
                    IDM_WINX_TERMINAL => { keep_focus = true; launch_app_path("wt.exe"); }
                    IDM_WINX_TERMINAL_ADMIN => { keep_focus = true; run_as_admin("wt.exe"); }
                    IDM_DOCK_TASKMGR => { keep_focus = true; launch_app_path("taskmgr.exe"); }
                    IDM_WINX_SETTINGS => { keep_focus = true; launch_app_path("ms-settings:"); }
                    IDM_DOCK_EXPLORER => { keep_focus = true; launch_app_path("explorer.exe"); }
                    IDM_WINX_SEARCH => { keep_focus = true; send_win_chord(0x53); }
                    IDM_WINX_RUN => { keep_focus = true; send_win_chord(0x52); }
                    IDM_DOCK_SHOW_DESKTOP => { keep_focus = true; send_win_chord(0x44); }
                    IDM_WINX_LOCK => {
                        let verb = to_wide("open");
                        let file = to_wide("rundll32.exe");
                        let args = to_wide("user32.dll,LockWorkStation");
                        let _ = ShellExecuteW(
                            None,
                            PCWSTR(verb.as_ptr()),
                            PCWSTR(file.as_ptr()),
                            PCWSTR(args.as_ptr()),
                            PCWSTR::null(),
                            SW_SHOWNORMAL,
                        );
                    }
                    IDM_DOCK_ADD_SPACER => {
                        if cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                            cfg.mac_dock_pinned.push(make_dock_spacer_pin());
                            cfg.dock_sync_win_pins = false;
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                    }
                    IDM_DOCK_SYNC_WIN_PINS => {
                        let win_pins = read_windows_taskbar_pins();
                        if !win_pins.is_empty() {
                            cfg.mac_dock_pinned = win_pins;
                        }
                        cfg.dock_sync_win_pins = true;
                        self.clear_icon_cache();
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_SETTINGS => { keep_focus = true; action = MacDockAction::OpenSettingsDock; }
                    IDM_DOCK_EXIT_DOCK => {
                        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    _ => {}
                }
                }
            }
            if !keep_focus {
                restore_prev_fg(menu_hw, prev_fg);
            }
        }
        self.menu_open = false;
        self.dirty_windows = true;
        self.mark_dirty_paint();
        action
    }

    fn show_empty_dock_menu(&mut self, pt: POINT, cfg: &mut AppConfig) -> MacDockAction {
        self.menu_open = true;
        let (menu_hw, menu_mon) = (self.menu_hwnd(), self.menu_mon_rect());
        let mut action = MacDockAction::None;
        let mut keep_focus = false;
        unsafe {
            let prev_fg = force_foreground_for_menu(menu_hw);
            if let Ok(hmenu) = CreatePopupMenu() {
                add_menu_item(hmenu, IDM_DOCK_TASKMGR, "Task Manager");
                add_menu_item(hmenu, IDM_DOCK_SHOW_DESKTOP, "Show Desktop");
                add_menu_item(hmenu, IDM_DOCK_EXPLORER, "File Explorer");
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());

                if cfg.is_dock_bar_on() {
                    add_menu_item(
                        hmenu,
                        IDM_CLEAN_TOPBAR_TOGGLE,
                        if cfg.clean_top_bar_enabled {
                            "Hide Top Bar (Show ^ on Dock)"
                        } else {
                            "Show Top Bar"
                        },
                    );
                    add_checked_item(
                        hmenu,
                        IDM_CLEAN_TOPBAR_DESK_ONLY,
                        "Top Bar: Desktop Only (Hide in Apps)",
                        cfg.clean_top_bar_desktop_only,
                    );
                    if let Ok(tb_sub) = CreatePopupMenu() {
                        add_checked_item(
                            tb_sub,
                            IDM_CLEAN_TOPBAR_TOP,
                            "Position: Top of Screen (Up)",
                            cfg.clean_top_bar_edge == CleanTopBarEdge::Top,
                        );
                        add_checked_item(
                            tb_sub,
                            IDM_CLEAN_TOPBAR_BOT,
                            "Position: Bottom of Screen (Swap Dock Top)",
                            cfg.clean_top_bar_edge == CleanTopBarEdge::Bottom,
                        );
                        add_checked_item(
                            tb_sub,
                            IDM_CLEAN_TOPBAR_STACKED,
                            "Position: Locked Below Bottom Dock",
                            cfg.clean_top_bar_edge == CleanTopBarEdge::BottomStacked,
                        );
                        let _ = AppendMenuW(tb_sub, MF_SEPARATOR, 0, PCWSTR::null());
                        add_checked_item(
                            tb_sub,
                            IDM_CLEAN_TOPBAR_AUTO,
                            "Style: Auto (Match Theme)",
                            cfg.clean_top_bar_style == CleanTopBarStyle::Auto,
                        );
                        add_checked_item(
                            tb_sub,
                            IDM_CLEAN_TOPBAR_FULL,
                            "Style: Full-Width macOS Bar",
                            cfg.clean_top_bar_style == CleanTopBarStyle::FullWidth,
                        );
                        add_checked_item(
                            tb_sub,
                            IDM_CLEAN_TOPBAR_FLOAT,
                            "Style: Floating Glass Pill",
                            cfg.clean_top_bar_style == CleanTopBarStyle::Floating,
                        );
                        let lbl = to_wide("Menu Bar Position & Style");
                        let _ = AppendMenuW(hmenu, MF_POPUP, tb_sub.0 as usize, PCWSTR(lbl.as_ptr()));
                    }
                    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                }

                append_dock_icon_size_submenu(hmenu, cfg);

                if let Ok(edge_sub) = CreatePopupMenu() {
                    add_checked_item(edge_sub, IDM_DOCK_EDGE_BOTTOM, "Bottom Edge", cfg.mac_dock_edge == MacDockEdge::Bottom);
                    add_checked_item(edge_sub, IDM_DOCK_EDGE_TOP, "Top Edge", cfg.mac_dock_edge == MacDockEdge::Top);
                    add_checked_item(edge_sub, IDM_DOCK_EDGE_LEFT, "Left Edge", cfg.mac_dock_edge == MacDockEdge::Left);
                    add_checked_item(edge_sub, IDM_DOCK_EDGE_RIGHT, "Right Edge", cfg.mac_dock_edge == MacDockEdge::Right);
                    let lbl = to_wide("Dock Position");
                    let _ = AppendMenuW(hmenu, MF_POPUP, edge_sub.0 as usize, PCWSTR(lbl.as_ptr()));
                }
                if let Ok(hide_sub) = CreatePopupMenu() {
                    add_checked_item(hide_sub, IDM_DOCK_HIDE_ALWAYS, "Always Visible", cfg.mac_dock_hide == MacDockHideMode::AlwaysVisible);
                    add_checked_item(hide_sub, IDM_DOCK_HIDE_HOVER, "Edge Hover Reveal", cfg.mac_dock_hide == MacDockHideMode::HoverReveal);
                    add_checked_item(hide_sub, IDM_DOCK_HIDE_STEALTH, "Full Stealth Hide (Ctrl+Alt+T)", cfg.mac_dock_hide == MacDockHideMode::StealthHide);
                    let lbl = to_wide("Auto-Hide Behavior");
                    let _ = AppendMenuW(hmenu, MF_POPUP, hide_sub.0 as usize, PCWSTR(lbl.as_ptr()));
                }

                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                append_widget_customize_submenu(hmenu, TaskbarWidgetId::ShelfFrame, cfg);
                append_widget_customize_submenu(hmenu, TaskbarWidgetId::HudWing, cfg);
                append_widget_customize_submenu(hmenu, TaskbarWidgetId::Utilities, cfg);
                add_menu_item(hmenu, IDM_W_RESET_ALL, "Reset All Widgets to Theme Default");
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                if cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                    add_menu_item(hmenu, IDM_DOCK_ADD_SPACER, "Add Dock Spacer");
                }
                add_menu_item(hmenu, IDM_DOCK_SYNC_WIN_PINS, "Sync Pins from Windows Taskbar");
                add_menu_item(hmenu, IDM_DOCK_SETTINGS, "Customize Dock Theme...");
                add_menu_item(hmenu, IDM_DOCK_WIN_TB_SETTINGS, "Windows Taskbar Settings...");
                add_menu_item(hmenu, IDM_DOCK_EXIT_DOCK, "Switch to Standard Taskbar Theme");

                let cmd = self.track_glass_hmenu(menu_hw, hmenu, pt, cfg, menu_mon);
                let _ = DestroyMenu(hmenu);
                if let Some(w_act) = self.handle_widget_menu_cmd(cmd, cfg) {
                    action = w_act;
                } else {
                match cmd {
                    IDM_DOCK_TASKMGR => { keep_focus = true; launch_app_path("taskmgr.exe"); }
                    IDM_DOCK_SHOW_DESKTOP => { keep_focus = true; send_win_chord(0x44); }
                    IDM_DOCK_EXPLORER => { keep_focus = true; launch_app_path("explorer.exe"); }
                    IDM_CLEAN_TOPBAR_TOGGLE => {
                        if cfg.is_dock_bar_on() {
                            cfg.clean_top_bar_enabled = !cfg.clean_top_bar_enabled;
                            if cfg.clean_top_bar_enabled {
                                cfg.set_clean_top_bar_edge(cfg.clean_top_bar_edge);
                            }
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                    }
                    IDM_CLEAN_TOPBAR_TOP => {
                        cfg.clean_top_bar_enabled = true;
                        cfg.set_clean_top_bar_edge(CleanTopBarEdge::Top);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_CLEAN_TOPBAR_BOT => {
                        cfg.clean_top_bar_enabled = true;
                        cfg.set_clean_top_bar_edge(CleanTopBarEdge::Bottom);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_CLEAN_TOPBAR_STACKED => {
                        cfg.clean_top_bar_enabled = true;
                        cfg.set_clean_top_bar_edge(CleanTopBarEdge::BottomStacked);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_CLEAN_TOPBAR_AUTO => {
                        cfg.clean_top_bar_style = CleanTopBarStyle::Auto;
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_CLEAN_TOPBAR_FULL => {
                        cfg.clean_top_bar_style = CleanTopBarStyle::FullWidth;
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_CLEAN_TOPBAR_FLOAT => {
                        cfg.clean_top_bar_style = CleanTopBarStyle::Floating;
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_CLEAN_TOPBAR_DESK_ONLY => {
                        cfg.clean_top_bar_desktop_only = !cfg.clean_top_bar_desktop_only;
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_EDGE_BOTTOM => {
                        cfg.set_mac_dock_edge_smart(MacDockEdge::Bottom);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_EDGE_TOP => {
                        cfg.set_mac_dock_edge_smart(MacDockEdge::Top);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_EDGE_LEFT => {
                        cfg.set_mac_dock_edge_smart(MacDockEdge::Left);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_EDGE_RIGHT => {
                        cfg.set_mac_dock_edge_smart(MacDockEdge::Right);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_HIDE_HOVER => {
                        cfg.mac_dock_hide = MacDockHideMode::HoverReveal;
                        cfg.sync_hide_mode_from_dock();
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_HIDE_ALWAYS => {
                        cfg.mac_dock_hide = MacDockHideMode::AlwaysVisible;
                        cfg.sync_hide_mode_from_dock();
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_HIDE_STEALTH => {
                        cfg.mac_dock_hide = MacDockHideMode::StealthHide;
                        cfg.sync_hide_mode_from_dock();
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_ADD_SPACER => {
                        if cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                            cfg.mac_dock_pinned.push(make_dock_spacer_pin());
                            cfg.dock_sync_win_pins = false;
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                    }
                    IDM_DOCK_SYNC_WIN_PINS => {
                        let win_pins = read_windows_taskbar_pins();
                        if !win_pins.is_empty() {
                            cfg.mac_dock_pinned = win_pins;
                        }
                        cfg.dock_sync_win_pins = true;
                        self.clear_icon_cache();
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_SETTINGS => { keep_focus = true; action = MacDockAction::OpenSettingsDock; }
                    IDM_DOCK_WIN_TB_SETTINGS => { keep_focus = true; launch_app_path("ms-settings:taskbar"); }
                    IDM_DOCK_EXIT_DOCK => {
                        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    _ => {}
                }
                }
            }
            if !keep_focus {
                restore_prev_fg(menu_hw, prev_fg);
            }
        }
        self.menu_open = false;
        self.dirty_windows = true;
        self.mark_dirty_paint();
        action
    }

    fn show_tray_menu(&mut self, pt: POINT, cfg: &mut AppConfig) -> MacDockAction {
        self.menu_open = true;
        let (menu_hw, menu_mon) = (self.menu_hwnd(), self.menu_mon_rect());
        let mut action = MacDockAction::None;
        let mut keep_focus = false;
        unsafe {
            let prev_fg = force_foreground_for_menu(menu_hw);
            if let Ok(hmenu) = CreatePopupMenu() {
                add_menu_item(
                    hmenu,
                    IDM_DOCK_TRAY_MUTE,
                    if self.tray_vol_muted {
                        "Unmute Master Volume"
                    } else {
                        "Mute Master Volume"
                    },
                );
                add_menu_item(hmenu, IDM_DOCK_TRAY_VOL_MIXER, "Open Volume Mixer...");
                add_menu_item(hmenu, IDM_DOCK_TRAY_SOUND, "Sound Settings...");
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                add_menu_item(hmenu, IDM_DOCK_TRAY_NET, "Network & Internet Settings...");
                if self.tray_bat_pct.is_some() {
                    add_menu_item(hmenu, IDM_DOCK_TRAY_POWER, "Power & Battery Settings...");
                }
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                append_clean_top_bar_quick_toggle(hmenu, cfg);
                append_dock_icon_size_submenu(hmenu, cfg);
                append_widget_customize_submenu(hmenu, TaskbarWidgetId::SystemTray, cfg);
                add_menu_item(hmenu, IDM_DOCK_TASKMGR, "Task Manager");
                add_menu_item(hmenu, IDM_DOCK_SETTINGS, "Customize Dock Theme...");
                add_menu_item(hmenu, IDM_DOCK_EXIT_DOCK, "Switch to Standard Taskbar Theme");
                let cmd = self.track_glass_hmenu(menu_hw, hmenu, pt, cfg, menu_mon);
                let _ = DestroyMenu(hmenu);
                if let Some(w_act) = self.handle_widget_menu_cmd(cmd, cfg) {
                    action = w_act;
                } else {
                match cmd {
                    IDM_DOCK_TRAY_MUTE => {
                        let prev_m = self.tray_vol_muted;
                        self.tray_vol_muted = !self.tray_vol_muted;
                        self.tray_anim.on_volume_change(
                            self.tray_vol_pct,
                            self.tray_vol_pct,
                            prev_m,
                            self.tray_vol_muted,
                            true,
                        );
                        self.vol_osd_until = Some(Instant::now() + Duration::from_millis(1450));
                        action = MacDockAction::TrayToggleMute;
                    }
                    IDM_DOCK_TRAY_VOL_MIXER => {
                        keep_focus = true;
                        launch_app_path("ms-settings:apps-volume");
                    }
                    IDM_DOCK_TRAY_SOUND => {
                        keep_focus = true;
                        launch_app_path("ms-settings:sound");
                    }
                    IDM_DOCK_TRAY_NET => {
                        keep_focus = true;
                        launch_app_path("ms-settings:network");
                    }
                    IDM_DOCK_TRAY_POWER => {
                        keep_focus = true;
                        launch_app_path("ms-settings:powersleep");
                    }
                    IDM_DOCK_TASKMGR => {
                        keep_focus = true;
                        launch_app_path("taskmgr.exe");
                    }
                    IDM_DOCK_SETTINGS => {
                        keep_focus = true;
                        action = MacDockAction::OpenSettingsDock;
                    }
                    IDM_DOCK_EXIT_DOCK => {
                        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    _ => {}
                }
                }
            }
            if !keep_focus {
                restore_prev_fg(menu_hw, prev_fg);
            }
        }
        self.menu_open = false;
        self.dirty_windows = true;
        self.mark_dirty_paint();
        action
    }

    fn show_clock_menu(&mut self, pt: POINT, cfg: &mut AppConfig) -> MacDockAction {
        self.menu_open = true;
        let (menu_hw, menu_mon) = (self.menu_hwnd(), self.menu_mon_rect());
        let mut action = MacDockAction::None;
        let mut keep_focus = false;
        unsafe {
            let prev_fg = force_foreground_for_menu(menu_hw);
            if let Ok(hmenu) = CreatePopupMenu() {
                add_menu_item(hmenu, IDM_DOCK_DATETIME, "Adjust Date and Time...");
                add_menu_item(hmenu, IDM_DOCK_SHOW_DESKTOP, "Show Desktop");
                add_menu_item(hmenu, IDM_DOCK_TASKMGR, "Task Manager");
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                append_clean_top_bar_quick_toggle(hmenu, cfg);
                append_dock_icon_size_submenu(hmenu, cfg);
                append_widget_customize_submenu(hmenu, TaskbarWidgetId::Clock, cfg);
                add_menu_item(hmenu, IDM_DOCK_SYNC_WIN_PINS, "Sync Pins from Windows Taskbar");
                add_menu_item(hmenu, IDM_DOCK_SETTINGS, "Customize Dock Theme...");
                add_menu_item(hmenu, IDM_DOCK_EXIT_DOCK, "Switch to Standard Taskbar Theme");
                let cmd = self.track_glass_hmenu(menu_hw, hmenu, pt, cfg, menu_mon);
                let _ = DestroyMenu(hmenu);
                if let Some(w_act) = self.handle_widget_menu_cmd(cmd, cfg) {
                    action = w_act;
                } else {
                match cmd {
                    IDM_DOCK_DATETIME => {
                        keep_focus = true;
                        launch_app_path("ms-settings:dateandtime");
                    }
                    IDM_DOCK_SHOW_DESKTOP => {
                        keep_focus = true;
                        send_win_chord(0x44);
                    }
                    IDM_DOCK_TASKMGR => {
                        keep_focus = true;
                        launch_app_path("taskmgr.exe");
                    }
                    IDM_DOCK_ADD_SPACER => {
                        if cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                            cfg.mac_dock_pinned.push(make_dock_spacer_pin());
                            cfg.dock_sync_win_pins = false;
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                    }
                    IDM_DOCK_SYNC_WIN_PINS => {
                        let win_pins = read_windows_taskbar_pins();
                        if !win_pins.is_empty() {
                            cfg.mac_dock_pinned = win_pins;
                        }
                        cfg.dock_sync_win_pins = true;
                        self.clear_icon_cache();
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_SETTINGS => {
                        keep_focus = true;
                        action = MacDockAction::OpenSettingsDock;
                    }
                    IDM_DOCK_EXIT_DOCK => {
                        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    _ => {}
                }
                }
            }
            if !keep_focus {
                restore_prev_fg(menu_hw, prev_fg);
            }
        }
        self.menu_open = false;
        self.dirty_windows = true;
        self.mark_dirty_paint();
        action
    }

    fn show_trash_menu(
        &mut self,
        pt: POINT,
        has_items: bool,
        cfg: &mut AppConfig,
    ) -> MacDockAction {
        self.menu_open = true;
        let (menu_hw, menu_mon) = (self.menu_hwnd(), self.menu_mon_rect());
        let mut action = MacDockAction::None;
        let mut keep_focus = false;
        unsafe {
            let prev_fg = force_foreground_for_menu(menu_hw);
            if let Ok(hmenu) = CreatePopupMenu() {
                add_menu_item(hmenu, IDM_DOCK_FOCUS, "Open Recycle Bin");
                if has_items {
                    add_menu_item(hmenu, IDM_DOCK_EMPTY_TRASH, "Empty Recycle Bin");
                } else {
                    add_grayed_item(hmenu, IDM_DOCK_EMPTY_TRASH, "Empty Recycle Bin");
                }
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                append_clean_top_bar_quick_toggle(hmenu, cfg);
                append_dock_icon_size_submenu(hmenu, cfg);
                append_widget_customize_submenu(hmenu, TaskbarWidgetId::Utilities, cfg);
                add_menu_item(hmenu, IDM_DOCK_TASKMGR, "Task Manager");
                add_menu_item(hmenu, IDM_DOCK_SETTINGS, "Customize Dock Theme...");
                add_menu_item(hmenu, IDM_DOCK_EXIT_DOCK, "Switch to Standard Taskbar Theme");
                let cmd = self.track_glass_hmenu(menu_hw, hmenu, pt, cfg, menu_mon);
                let _ = DestroyMenu(hmenu);
                if let Some(w_act) = self.handle_widget_menu_cmd(cmd, cfg) {
                    action = w_act;
                } else {
                match cmd {
                    IDM_DOCK_FOCUS => { keep_focus = true; launch_app_path("shell:RecycleBinFolder"); }
                    IDM_DOCK_EMPTY_TRASH => {
                        let _ = SHEmptyRecycleBinW(Some(menu_hw), PCWSTR::null(), 0);
                        self.last_trash_poll = Instant::now() - Duration::from_secs(60);
                    }
                    IDM_DOCK_TASKMGR => { keep_focus = true; launch_app_path("taskmgr.exe"); }
                    IDM_DOCK_ADD_SPACER => {
                        if cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                            cfg.mac_dock_pinned.push(make_dock_spacer_pin());
                            cfg.dock_sync_win_pins = false;
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                    }
                    IDM_DOCK_SYNC_WIN_PINS => {
                        let win_pins = read_windows_taskbar_pins();
                        if !win_pins.is_empty() {
                            cfg.mac_dock_pinned = win_pins;
                        }
                        cfg.dock_sync_win_pins = true;
                        self.clear_icon_cache();
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    IDM_DOCK_SETTINGS => { keep_focus = true; action = MacDockAction::OpenSettingsDock; }
                    IDM_DOCK_EXIT_DOCK => {
                        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
                        save_config(cfg);
                        action = MacDockAction::ConfigUpdated;
                    }
                    _ => {}
                }
                }
            }
            if !keep_focus {
                restore_prev_fg(menu_hw, prev_fg);
            }
        }
        self.menu_open = false;
        self.dirty_windows = true;
        self.mark_dirty_paint();
        action
    }

    fn show_spacer_menu(
        &mut self,
        pt: POINT,
        pin_idx: usize,
        cfg: &mut AppConfig,
    ) -> MacDockAction {
        self.menu_open = true;
        let (menu_hw, menu_mon) = (self.menu_hwnd(), self.menu_mon_rect());
        let mut action = MacDockAction::None;
        let mut keep_focus = false;
        unsafe {
            let prev_fg = force_foreground_for_menu(menu_hw);
            if let Ok(hmenu) = CreatePopupMenu() {
                let hdr_w = to_wide("Dock Spacer");
                let _ = AppendMenuW(hmenu, MF_STRING | MF_GRAYED, 0, PCWSTR(hdr_w.as_ptr()));
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                add_menu_item(hmenu, IDM_DOCK_REMOVE_SPACER, "Remove Spacer");
                if cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                    add_menu_item(hmenu, IDM_DOCK_ADD_SPACER_AFTER, "Add Another Spacer");
                }
                let spacer_count = cfg
                    .mac_dock_pinned
                    .iter()
                    .filter(|a| is_dock_spacer_pin(a))
                    .count();
                if spacer_count > 1 {
                    add_menu_item(hmenu, IDM_DOCK_CLEAR_SPACERS, "Remove All Spacers");
                }
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                add_menu_item(hmenu, IDM_DOCK_SETTINGS, "Customize Dock Theme...");

                let cmd = self.track_glass_hmenu(menu_hw, hmenu, pt, cfg, menu_mon);
                let _ = DestroyMenu(hmenu);
                match cmd {
                    IDM_DOCK_REMOVE_SPACER => {
                        if pin_idx < cfg.mac_dock_pinned.len()
                            && is_dock_spacer_pin(&cfg.mac_dock_pinned[pin_idx])
                        {
                            cfg.mac_dock_pinned.remove(pin_idx);
                            cfg.dock_sync_win_pins = false;
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                    }
                    IDM_DOCK_ADD_SPACER_AFTER => {
                        if cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                            let ins = (pin_idx + 1).min(cfg.mac_dock_pinned.len());
                            cfg.mac_dock_pinned.insert(ins, make_dock_spacer_pin());
                            cfg.dock_sync_win_pins = false;
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                    }
                    IDM_DOCK_CLEAR_SPACERS => {
                        let prev = cfg.mac_dock_pinned.len();
                        cfg.mac_dock_pinned.retain(|a| !is_dock_spacer_pin(a));
                        if cfg.mac_dock_pinned.len() != prev {
                            cfg.dock_sync_win_pins = false;
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                    }
                    IDM_DOCK_SETTINGS => {
                        keep_focus = true;
                        action = MacDockAction::OpenSettingsDock;
                    }
                    _ => {}
                }
            }
            if !keep_focus {
                restore_prev_fg(menu_hw, prev_fg);
            }
        }
        self.menu_open = false;
        self.dirty_windows = true;
        self.mark_dirty_paint();
        action
    }

    fn show_app_menu(
        &mut self,
        pt: POINT,
        name: &str,
        launch_target: &str,
        windows: &[WinEntry],
        is_pinned: bool,
        pinned_idx: Option<usize>,
        cfg: &mut AppConfig,
    ) -> MacDockAction {
        self.menu_open = true;
        let (menu_hw, menu_mon) = (self.menu_hwnd(), self.menu_mon_rect());
        let mut action = MacDockAction::None;
        let mut keep_focus = false;

        let resolved_initial = if !launch_target.is_empty() {
            self.resolve_shortcut_target(launch_target)
        } else {
            String::new()
        };
        let w0_aumid = windows.first().map(|w| w.aumid.as_str()).unwrap_or("");
        let w0_exe = windows.first().map(|w| w.exe_path.as_str()).unwrap_or("");
        let start_lnk = find_start_menu_shortcut_for_app(name);
        let targets = resolve_app_menu_targets(
            launch_target,
            &resolved_initial,
            w0_exe,
            w0_aumid,
            start_lnk.as_deref(),
        );
        let effective_target = targets.launch_target.clone();
        let resolved = if !effective_target.is_empty()
            && !effective_target.to_ascii_lowercase().starts_with("shell:appsfolder\\")
        {
            self.resolve_shortcut_target(&effective_target)
        } else {
            resolved_initial.clone()
        };
        let has_admin = targets.admin_target.is_some();
        let has_open_loc = targets.open_loc_target.is_some();
        let has_shell_item = !targets.shell_item_target.is_empty();
        let start_label = if targets.start_shortcut_exists {
            "Unpin from Start Menu"
        } else {
            "Pin to Start"
        };

        unsafe {
            let prev_fg = force_foreground_for_menu(menu_hw);
            if let Ok(hmenu) = CreatePopupMenu() {
                // Subtle glass header showing the app name
                let hdr_w = to_wide(name);
                let _ = AppendMenuW(hmenu, MF_STRING | MF_GRAYED, 0, PCWSTR(hdr_w.as_ptr()));
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());

                if !windows.is_empty() {
                    if windows.len() > 1 {
                        for (wi, w) in windows.iter().take(8).enumerate() {
                            let clean_t = truncate_title(&w.title, 34);
                            add_menu_item(hmenu, IDM_WIN_SWITCH_BASE + wi, &clean_t);
                        }
                        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                        add_menu_item(hmenu, IDM_DOCK_RESTORE_ALL, "Restore All Windows");
                        add_menu_item(hmenu, IDM_DOCK_MINIMIZE, "Minimize All Windows");
                        add_menu_item(hmenu, IDM_DOCK_CLOSE_WIN, &format!("Close all {} windows", windows.len()));
                    } else if let Some(first) = windows.first() {
                        add_menu_item(hmenu, IDM_DOCK_FOCUS, &format!("Focus {}", name));
                        if first.is_iconic {
                            add_menu_item(hmenu, IDM_DOCK_MAX_RESTORE, "Restore Window");
                        } else {
                            let is_zoomed = IsZoomed(first.hwnd).as_bool();
                            add_menu_item(
                                hmenu,
                                IDM_DOCK_MAX_RESTORE,
                                if is_zoomed { "Restore Size" } else { "Maximize Window" },
                            );
                            add_menu_item(hmenu, IDM_DOCK_MINIMIZE, "Minimize Window");
                        }
                        add_menu_item(hmenu, IDM_DOCK_CLOSE_WIN, "Close Window");
                    }
                    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                    if !effective_target.is_empty() {
                        add_menu_item(hmenu, IDM_DOCK_NEW_INST, &format!("Open new {}", name));
                    }
                } else if !effective_target.is_empty() {
                    add_menu_item(hmenu, IDM_DOCK_NEW_INST, &format!("Open {}", name));
                }

                if has_admin {
                    add_menu_item(hmenu, IDM_DOCK_RUN_ADMIN, "Run as administrator");
                }
                if has_open_loc {
                    add_menu_item(hmenu, IDM_DOCK_OPEN_LOC, "Open file location");
                }

                let custom_icon_mkey = canonical_match_key(name, &effective_target, &resolved);
                let custom_icon_candidates: [&str; 6] = [
                    launch_target,
                    effective_target.as_str(),
                    resolved.as_str(),
                    w0_aumid,
                    w0_exe,
                    custom_icon_mkey.as_str(),
                ];
                let has_custom_icon = custom_icon_candidates
                    .iter()
                    .any(|&k| cfg.get_dock_custom_icon(k).is_some());
                let custom_icon_store_key = if !custom_icon_mkey.is_empty() {
                    custom_icon_mkey.clone()
                } else if !effective_target.is_empty() {
                    effective_target.clone()
                } else if !w0_aumid.is_empty() {
                    w0_aumid.to_string()
                } else if !w0_exe.is_empty() {
                    w0_exe.to_string()
                } else {
                    name.to_string()
                };

                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                add_menu_item(
                    hmenu,
                    IDM_DOCK_PIN_TOGGLE,
                    if is_pinned {
                        "Unpin from Taskbar"
                    } else {
                        "Pin to Taskbar"
                    },
                );
                if pinned_idx.is_some() && cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                    add_menu_item(hmenu, IDM_DOCK_ADD_SPACER_BEFORE, "Add Spacer Before");
                    add_menu_item(hmenu, IDM_DOCK_ADD_SPACER_AFTER, "Add Spacer After");
                }
                add_menu_item(hmenu, IDM_DOCK_CHANGE_ICON, "Change Icon...");
                if has_custom_icon {
                    add_menu_item(hmenu, IDM_DOCK_RESET_ICON, "Reset Custom Icon");
                }
                if has_shell_item || !effective_target.is_empty() {
                    add_menu_item(hmenu, IDM_DOCK_START_PIN, start_label);
                }
                if has_shell_item {
                    add_menu_item(hmenu, IDM_DOCK_PROPERTIES, "Properties");
                    add_menu_item(hmenu, IDM_DOCK_MORE_SHELL, "More Windows Options...");
                }

                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                append_clean_top_bar_quick_toggle(hmenu, cfg);
                append_dock_icon_size_submenu(hmenu, cfg);
                append_widget_customize_submenu(hmenu, TaskbarWidgetId::AppDock, cfg);
                add_menu_item(hmenu, IDM_DOCK_TASKMGR, "Task Manager");
                add_menu_item(hmenu, IDM_DOCK_SETTINGS, "Customize Dock Theme...");
                add_menu_item(hmenu, IDM_DOCK_EXIT_DOCK, "Switch to Standard Taskbar Theme");

                let cmd = self.track_glass_hmenu(menu_hw, hmenu, pt, cfg, menu_mon);
                let _ = DestroyMenu(hmenu);

                if let Some(w_act) = self.handle_widget_menu_cmd(cmd, cfg) {
                    action = w_act;
                } else if cmd >= IDM_WIN_SWITCH_BASE && cmd < IDM_WIN_SWITCH_BASE + windows.len() {
                    let w = &windows[cmd - IDM_WIN_SWITCH_BASE];
                    keep_focus = true;
                    bring_window_to_front(w.hwnd);
                } else {
                    match cmd {
                        IDM_DOCK_FOCUS => {
                            if let Some(w) = windows.first() {
                                keep_focus = true;
                                bring_window_to_front(w.hwnd);
                            }
                        }
                        IDM_DOCK_NEW_INST => {
                            if !effective_target.is_empty() {
                                keep_focus = true;
                                launch_app_path(&effective_target);
                            }
                        }
                        IDM_DOCK_RESTORE_ALL => {
                            keep_focus = true;
                            for w in windows {
                                bring_window_to_front(w.hwnd);
                            }
                        }
                        IDM_DOCK_MAX_RESTORE => {
                            if let Some(w) = windows.first() {
                                keep_focus = true;
                                if w.is_iconic || IsZoomed(w.hwnd).as_bool() {
                                    let _ = ShowWindowAsync(w.hwnd, SW_RESTORE);
                                    let _ = PostMessageW(
                                        Some(w.hwnd),
                                        WM_SYSCOMMAND,
                                        WPARAM(SC_RESTORE as usize),
                                        LPARAM(0),
                                    );
                                } else {
                                    let _ = ShowWindowAsync(w.hwnd, SW_MAXIMIZE);
                                    let _ = PostMessageW(
                                        Some(w.hwnd),
                                        WM_SYSCOMMAND,
                                        WPARAM(SC_MAXIMIZE as usize),
                                        LPARAM(0),
                                    );
                                }
                                bring_window_to_front(w.hwnd);
                            }
                        }
                        IDM_DOCK_MINIMIZE => {
                            for w in windows {
                                let _ = ShowWindowAsync(w.hwnd, SW_MINIMIZE);
                                let _ = PostMessageW(
                                    Some(w.hwnd),
                                    WM_SYSCOMMAND,
                                    WPARAM(SC_MINIMIZE as usize),
                                    LPARAM(0),
                                );
                            }
                        }
                        IDM_DOCK_CLOSE_WIN => {
                            for w in windows {
                                let _ = close_window_gracefully(w.hwnd);
                            }
                        }
                        IDM_DOCK_RUN_ADMIN => {
                            if let Some(ref adm) = targets.admin_target {
                                keep_focus = true;
                                run_as_admin(adm);
                            }
                        }
                        IDM_DOCK_OPEN_LOC => {
                            if let Some(ref loc) = targets.open_loc_target {
                                keep_focus = true;
                                open_file_location(loc);
                            }
                        }
                        IDM_DOCK_START_PIN => {
                            let ok_shell = if has_shell_item {
                                invoke_shell_start_verb(HWND::default(), &targets.shell_item_target)
                            } else {
                                false
                            };
                            if !ok_shell && !effective_target.is_empty() {
                                toggle_start_programs_shortcut(
                                    name,
                                    &effective_target,
                                    start_lnk.as_deref(),
                                );
                            }
                        }
                        IDM_DOCK_PROPERTIES => {
                            if has_shell_item {
                                keep_focus = true;
                                show_properties_dialog(&targets.shell_item_target);
                            }
                        }
                        IDM_DOCK_MORE_SHELL => {
                            if has_shell_item {
                                keep_focus = true;
                                show_native_shell_context_menu(
                                    menu_hw,
                                    &targets.shell_item_target,
                                    pt,
                                    cfg.mac_dock_edge,
                                    menu_mon,
                                );
                            }
                        }
                        IDM_DOCK_CHANGE_ICON => {
                            if let Some(picked) = pick_dock_icon_file(menu_hw) {
                                let picked_str = picked.to_string_lossy().to_string();
                                for &cand in &custom_icon_candidates {
                                    if !cand.trim().is_empty() {
                                        cfg.clear_dock_custom_icon(cand);
                                    }
                                }
                                cfg.set_dock_custom_icon(&custom_icon_store_key, &picked_str);
                                self.evict_icon_cache_for_app(&custom_icon_candidates);
                                save_config(cfg);
                                action = MacDockAction::ConfigUpdated;
                            }
                        }
                        IDM_DOCK_RESET_ICON => {
                            for &cand in &custom_icon_candidates {
                                if !cand.trim().is_empty() {
                                    cfg.clear_dock_custom_icon(cand);
                                }
                            }
                            self.evict_icon_cache_for_app(&custom_icon_candidates);
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                        IDM_DOCK_ADD_SPACER_BEFORE => {
                            if let Some(idx) = pinned_idx {
                                if cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                                    let ins = idx.min(cfg.mac_dock_pinned.len());
                                    cfg.mac_dock_pinned.insert(ins, make_dock_spacer_pin());
                                    cfg.dock_sync_win_pins = false;
                                    save_config(cfg);
                                    action = MacDockAction::ConfigUpdated;
                                }
                            }
                        }
                        IDM_DOCK_ADD_SPACER_AFTER => {
                            if let Some(idx) = pinned_idx {
                                if cfg.mac_dock_pinned.len() < MAX_PINNED_APPS {
                                    let ins = (idx + 1).min(cfg.mac_dock_pinned.len());
                                    cfg.mac_dock_pinned.insert(ins, make_dock_spacer_pin());
                                    cfg.dock_sync_win_pins = false;
                                    save_config(cfg);
                                    action = MacDockAction::ConfigUpdated;
                                }
                            }
                        }
                        IDM_DOCK_PIN_TOGGLE => {
                            if is_pinned {
                                let low = launch_target.to_ascii_lowercase();
                                cfg.mac_dock_pinned
                                    .retain(|a| a.path.to_ascii_lowercase() != low);
                            } else if !targets.pin_target.is_empty()
                                && cfg.mac_dock_pinned.len() < MAX_PINNED_APPS
                            {
                                let low = targets.pin_target.to_ascii_lowercase();
                                if !cfg.mac_dock_pinned.iter().any(|a| a.path.to_ascii_lowercase() == low) {
                                    cfg.mac_dock_pinned.push(AppShortcut {
                                        name: name.to_string(),
                                        path: targets.pin_target.clone(),
                                        offset_x: 0,
                                        offset_y: 0,
                                    });
                                }
                            }
                            cfg.dock_sync_win_pins = false;
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                        IDM_DOCK_TASKMGR => {
                            keep_focus = true;
                            launch_app_path("taskmgr.exe");
                        }
                        IDM_DOCK_SETTINGS => {
                            keep_focus = true;
                            action = MacDockAction::OpenSettingsDock;
                        }
                        IDM_DOCK_EXIT_DOCK => {
                            cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
                            save_config(cfg);
                            action = MacDockAction::ConfigUpdated;
                        }
                        _ => {}
                    }
                }
            }
            if !keep_focus {
                restore_prev_fg(menu_hw, prev_fg);
            }
        }
        self.menu_open = false;
        self.dirty_windows = true;
        self.mark_dirty_paint();
        action
    }

    fn handle_widget_menu_cmd(&mut self, cmd: usize, cfg: &mut AppConfig) -> Option<MacDockAction> {
        if cmd == IDM_CLEAN_TOPBAR_TOGGLE {
            if cfg.is_dock_bar_on() {
                cfg.clean_top_bar_enabled = !cfg.clean_top_bar_enabled;
                if cfg.clean_top_bar_enabled {
                    cfg.set_clean_top_bar_edge(cfg.clean_top_bar_edge);
                }
                save_config(cfg);
                self.dirty_windows = true;
                self.mark_dirty_paint();
                return Some(MacDockAction::ConfigUpdated);
            }
            return Some(MacDockAction::None);
        }
        if (IDM_DOCK_ICON_SIZE_BASE..IDM_DOCK_ICON_SIZE_BASE + DOCK_ICON_SIZE_PRESETS.len())
            .contains(&cmd)
        {
            let px = DOCK_ICON_SIZE_PRESETS[cmd - IDM_DOCK_ICON_SIZE_BASE];
            cfg.mac_dock_icon_size = px.clamp(24, 96);
            save_config(cfg);
            self.dirty_windows = true;
            self.mark_dirty_paint();
            return Some(MacDockAction::ConfigUpdated);
        }
        if !(4500..4800).contains(&cmd) {
            return None;
        }
        match cmd {
            IDM_W_RESET_ALL => cfg.reset_dock_widget_overrides(),
            IDM_W_SHELF_LAYOUT_INHERIT => cfg.w_shelf.layout_override = None,
            c if (IDM_W_SHELF_LAYOUT_BASE..IDM_W_SHELF_LAYOUT_BASE + DockLayoutKind::ALL.len()).contains(&c) => {
                cfg.w_shelf.layout_override = Some(DockLayoutKind::ALL[c - IDM_W_SHELF_LAYOUT_BASE]);
            }
            IDM_W_SHELF_SHAPE_INHERIT => cfg.w_shelf.shape_override = None,
            c if (IDM_W_SHELF_SHAPE_BASE..IDM_W_SHELF_SHAPE_BASE + DockShelfShape::ALL.len()).contains(&c) => {
                cfg.w_shelf.shape_override = Some(DockShelfShape::ALL[c - IDM_W_SHELF_SHAPE_BASE]);
            }
            c if (IDM_W_APPS_CARD_BASE..IDM_W_APPS_CARD_BASE + DockSlotCardStyle::ALL.len()).contains(&c) => {
                cfg.w_apps.card_style = DockSlotCardStyle::ALL[c - IDM_W_APPS_CARD_BASE];
            }
            IDM_W_APPS_IND_INHERIT => cfg.w_apps.indicator_override = None,
            c if (IDM_W_APPS_IND_BASE..IDM_W_APPS_IND_BASE + DockIndicatorStyle::ALL.len()).contains(&c) => {
                cfg.w_apps.indicator_override = Some(DockIndicatorStyle::ALL[c - IDM_W_APPS_IND_BASE]);
            }
            c if (IDM_W_APPS_DIV_BASE..IDM_W_APPS_DIV_BASE + DockDividerStyle::ALL.len()).contains(&c) => {
                cfg.w_apps.divider_style = DockDividerStyle::ALL[c - IDM_W_APPS_DIV_BASE];
            }
            c if (IDM_W_APPS_LBL_BASE..IDM_W_APPS_LBL_BASE + DockRunningLabelMode::ALL.len()).contains(&c) => {
                cfg.w_apps.label_mode = DockRunningLabelMode::ALL[c - IDM_W_APPS_LBL_BASE];
            }
            IDM_W_APPS_BRAND_GLOW => cfg.w_apps.per_app_brand_glow = !cfg.w_apps.per_app_brand_glow,
            IDM_W_APPS_COUNT_BADGE => cfg.w_apps.show_window_count_badge = !cfg.w_apps.show_window_count_badge,
            IDM_W_APPS_RESET => cfg.w_apps = Default::default(),

            c if (IDM_W_CLOCK_ENG_BASE..IDM_W_CLOCK_ENG_BASE + DockClockEngine::ALL.len()).contains(&c) => {
                cfg.w_clock.engine = DockClockEngine::ALL[c - IDM_W_CLOCK_ENG_BASE];
            }
            c if (IDM_W_CLOCK_CARD_BASE..IDM_W_CLOCK_CARD_BASE + DockSlotCardStyle::ALL.len()).contains(&c) => {
                cfg.w_clock.card_style = DockSlotCardStyle::ALL[c - IDM_W_CLOCK_CARD_BASE];
            }
            IDM_W_CLOCK_TIME => cfg.w_clock.show_time = !cfg.w_clock.show_time,
            IDM_W_CLOCK_SECONDS => cfg.w_clock.show_seconds = !cfg.w_clock.show_seconds,
            IDM_W_CLOCK_DATE => cfg.w_clock.show_date = !cfg.w_clock.show_date,
            IDM_W_CLOCK_WEEKDAY => cfg.w_clock.show_weekday = !cfg.w_clock.show_weekday,
            IDM_W_CLOCK_24H_TOGGLE => {
                let cur = cfg.w_clock.use_24h.unwrap_or(cfg.widgets_24h);
                cfg.set_clock_24h(!cur);
            }
            c if (IDM_W_CLOCK_WHEEL_BASE..IDM_W_CLOCK_WHEEL_BASE + DockClockWheelAction::ALL.len()).contains(&c) => {
                cfg.w_clock.wheel_action = DockClockWheelAction::ALL[c - IDM_W_CLOCK_WHEEL_BASE];
            }
            IDM_W_CLOCK_RESET => cfg.w_clock = Default::default(),

            c if (IDM_W_TRAY_CARD_BASE..IDM_W_TRAY_CARD_BASE + DockSlotCardStyle::ALL.len()).contains(&c) => {
                cfg.w_tray.card_style = DockSlotCardStyle::ALL[c - IDM_W_TRAY_CARD_BASE];
            }
            IDM_W_TRAY_TOGGLE_HIDDEN => cfg.w_tray.show_hidden_chevron = !cfg.w_tray.show_hidden_chevron,
            IDM_W_TRAY_TOGGLE_ICONS => {
                let next = !cfg.w_tray.is_status_icons_any_on();
                cfg.w_tray.set_status_icons_on(next);
            }
            IDM_W_TRAY_TOGGLE_NET => cfg.w_tray.show_net = !cfg.w_tray.show_net,
            IDM_W_TRAY_TOGGLE_AUDIO => cfg.w_tray.show_audio = !cfg.w_tray.show_audio,
            IDM_W_TRAY_TOGGLE_BATTERY => cfg.w_tray.show_battery = !cfg.w_tray.show_battery,
            IDM_W_TRAY_TOGGLE_EMOJI => cfg.w_tray.show_emoji = !cfg.w_tray.show_emoji,
            IDM_W_TRAY_TOGGLE_INPUT => cfg.w_tray.show_input = !cfg.w_tray.show_input,
            c if (IDM_W_TRAY_AUD_BASE..IDM_W_TRAY_AUD_BASE + TrayAudioMeterStyle::ALL.len()).contains(&c) => {
                cfg.w_tray.audio_style = TrayAudioMeterStyle::ALL[c - IDM_W_TRAY_AUD_BASE];
            }
            c if (IDM_W_TRAY_BAT_BASE..IDM_W_TRAY_BAT_BASE + TrayBatteryMeterStyle::ALL.len()).contains(&c) => {
                cfg.w_tray.battery_style = TrayBatteryMeterStyle::ALL[c - IDM_W_TRAY_BAT_BASE];
            }
            c if (IDM_W_TRAY_NET_BASE..IDM_W_TRAY_NET_BASE + TrayNetMeterStyle::ALL.len()).contains(&c) => {
                cfg.w_tray.net_style = TrayNetMeterStyle::ALL[c - IDM_W_TRAY_NET_BASE];
            }
            IDM_W_TRAY_RESET => cfg.w_tray = Default::default(),

            c if (IDM_W_HUD_MODE_BASE..IDM_W_HUD_MODE_BASE + HudWingMode::ALL.len()).contains(&c) => {
                cfg.w_hud.mode = HudWingMode::ALL[c - IDM_W_HUD_MODE_BASE];
            }
            c if (IDM_W_HUD_SHAPE_BASE..IDM_W_HUD_SHAPE_BASE + HudWingShape::ALL.len()).contains(&c) => {
                cfg.w_hud.shape = HudWingShape::ALL[c - IDM_W_HUD_SHAPE_BASE];
            }
            c if (IDM_W_HUD_CONTENT_BASE..IDM_W_HUD_CONTENT_BASE + HudTelemetryContent::ALL.len()).contains(&c) => {
                cfg.w_hud.content = HudTelemetryContent::ALL[c - IDM_W_HUD_CONTENT_BASE];
            }
            IDM_W_HUD_MARQUEE => cfg.w_hud.marquee_ticker = !cfg.w_hud.marquee_ticker,
            IDM_W_HUD_RESET => cfg.w_hud = Default::default(),

            c if (IDM_W_UTIL_START_BASE..IDM_W_UTIL_START_BASE + StartBadgeStyle::ALL.len()).contains(&c) => {
                cfg.w_util.start_style = StartBadgeStyle::ALL[c - IDM_W_UTIL_START_BASE];
            }
            IDM_W_UTIL_TOGGLE_START => cfg.w_util.show_start = !cfg.w_util.show_start,
            IDM_W_UTIL_TOGGLE_SEARCH => cfg.w_util.show_search = !cfg.w_util.show_search,
            IDM_W_UTIL_TOGGLE_TASKVIEW => cfg.w_util.show_taskview = !cfg.w_util.show_taskview,
            IDM_W_UTIL_TOGGLE_TRASH => cfg.w_util.show_trash = !cfg.w_util.show_trash,
            IDM_W_UTIL_TOGGLE_STUDIO => cfg.w_util.show_studio = !cfg.w_util.show_studio,
            IDM_W_UTIL_TOGGLE_SLIVER => cfg.w_util.show_desktop_sliver = !cfg.w_util.show_desktop_sliver,

            c if (IDM_W_THEME_SHELF_BASE..=IDM_W_THEME_SHELF_BASE + TaskbarTheme::VIRTUAL_DOCK_THEMES.len()).contains(&c) => {
                let off = c - IDM_W_THEME_SHELF_BASE;
                cfg.w_shelf.theme_override = if off == 0 { None } else { Some(TaskbarTheme::VIRTUAL_DOCK_THEMES[off - 1]) };
            }
            c if (IDM_W_THEME_APPS_BASE..=IDM_W_THEME_APPS_BASE + TaskbarTheme::VIRTUAL_DOCK_THEMES.len()).contains(&c) => {
                let off = c - IDM_W_THEME_APPS_BASE;
                cfg.w_apps.theme_override = if off == 0 { None } else { Some(TaskbarTheme::VIRTUAL_DOCK_THEMES[off - 1]) };
            }
            c if (IDM_W_THEME_CLOCK_BASE..=IDM_W_THEME_CLOCK_BASE + TaskbarTheme::VIRTUAL_DOCK_THEMES.len()).contains(&c) => {
                let off = c - IDM_W_THEME_CLOCK_BASE;
                cfg.w_clock.theme_override = if off == 0 { None } else { Some(TaskbarTheme::VIRTUAL_DOCK_THEMES[off - 1]) };
            }
            c if (IDM_W_THEME_TRAY_BASE..=IDM_W_THEME_TRAY_BASE + TaskbarTheme::VIRTUAL_DOCK_THEMES.len()).contains(&c) => {
                let off = c - IDM_W_THEME_TRAY_BASE;
                cfg.w_tray.theme_override = if off == 0 { None } else { Some(TaskbarTheme::VIRTUAL_DOCK_THEMES[off - 1]) };
            }
            c if (IDM_W_THEME_HUD_BASE..=IDM_W_THEME_HUD_BASE + TaskbarTheme::VIRTUAL_DOCK_THEMES.len()).contains(&c) => {
                let off = c - IDM_W_THEME_HUD_BASE;
                cfg.w_hud.theme_override = if off == 0 { None } else { Some(TaskbarTheme::VIRTUAL_DOCK_THEMES[off - 1]) };
            }
            _ => return None,
        }
        save_config(cfg);
        self.dirty_windows = true;
        self.mark_dirty_paint();
        Some(MacDockAction::ConfigUpdated)
    }

    fn resolve_icon_bitmap(&mut self, slot_idx: usize, cfg: &AppConfig) -> Option<ID2D1Bitmap> {
        let Some(slot) = self.slots.get(slot_idx).cloned() else {
            return None;
        };
        let target_exe = match &slot {
            DockSlotKind::PinnedApp { path, .. } if !path.is_empty() => {
                self.resolve_shortcut_target(path)
            }
            _ => String::new(),
        };
        let custom_icon_path = match &slot {
            DockSlotKind::PinnedApp { name, path, windows, .. } => {
                let mkey = canonical_match_key(name, path, &target_exe);
                let w0_aumid = windows.first().map(|w| w.aumid.as_str()).unwrap_or("");
                let w0_exe = windows.first().map(|w| w.exe_path.as_str()).unwrap_or("");
                resolve_custom_icon_for_candidates(
                    cfg,
                    &[path.as_str(), target_exe.as_str(), w0_aumid, w0_exe, mkey.as_str()],
                )
            }
            DockSlotKind::RunningApp { name, exe_path, windows, .. } => {
                let mkey = canonical_match_key(name, exe_path, exe_path);
                let w0_aumid = windows.first().map(|w| w.aumid.as_str()).unwrap_or("");
                let w0_exe = windows.first().map(|w| w.exe_path.as_str()).unwrap_or("");
                resolve_custom_icon_for_candidates(
                    cfg,
                    &[w0_aumid, exe_path.as_str(), w0_exe, mkey.as_str()],
                )
            }
            _ => String::new(),
        };
        let base_cache_key = match &slot {
            DockSlotKind::PinnedApp { path, windows, .. } => {
                if !path.is_empty() {
                    format!("p:{}", path.to_ascii_lowercase())
                } else if let Some(w) = windows.first() {
                    if !w.aumid.is_empty() {
                        format!("a:{}", w.aumid.to_ascii_lowercase())
                    } else {
                        format!("e:{}", w.exe_path.to_ascii_lowercase())
                    }
                } else {
                    return None;
                }
            }
            DockSlotKind::RunningApp { exe_path, windows, .. } => {
                if let Some(w) = windows.first().filter(|w| !w.aumid.is_empty()) {
                    format!("a:{}", w.aumid.to_ascii_lowercase())
                } else if !exe_path.is_empty() {
                    format!("e:{}", exe_path.to_ascii_lowercase())
                } else if let Some(w) = windows.first() {
                    format!("h:{}", w.hwnd.0 as isize)
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        let cache_key = if custom_icon_path.is_empty() {
            base_cache_key
        } else {
            format!("{}|ci:{}", base_cache_key, custom_icon_path.to_ascii_lowercase())
        };

        if let Some(cached) = self.icon_cache.get(&cache_key) {
            return cached.clone();
        }
        if self.icon_cache.len() > 72 {
            self.icon_cache.clear();
            self.icon_in_flight.clear();
        }

        // Non-blocking async path: never stall the UI thread on SHCreateItemFromParsingName /
        // IShellItemImageFactory / WM_GETICON when an app is launching for the first time!
        if !self.icon_notify_hwnd.0.is_null() && self.icon_notify_msg != 0 {
            if !self.icon_in_flight.contains(&cache_key) {
                let req = match &slot {
                    DockSlotKind::PinnedApp { name, path, windows, .. } => {
                        let w0 = windows.first();
                        Some(DockIconReq {
                            cache_key: cache_key.clone(),
                            custom_icon_path: custom_icon_path.clone(),
                            app_name: name.clone(),
                            app_path: path.clone(),
                            target_exe: target_exe.clone(),
                            exe_path: w0.map(|w| w.exe_path.clone()).unwrap_or_default(),
                            aumid: w0.map(|w| w.aumid.clone()).unwrap_or_default(),
                            hwnd_raw: w0.map(|w| w.hwnd.0 as isize).unwrap_or(0),
                            icon_hwnd_raw: w0.map(|w| w.icon_hwnd.0 as isize).unwrap_or(0),
                            is_pinned: true,
                        })
                    }
                    DockSlotKind::RunningApp { name, exe_path, windows, .. } => {
                        let w0 = windows.first();
                        Some(DockIconReq {
                            cache_key: cache_key.clone(),
                            custom_icon_path: custom_icon_path.clone(),
                            app_name: name.clone(),
                            app_path: String::new(),
                            target_exe: String::new(),
                            exe_path: w0.map(|w| w.exe_path.clone()).unwrap_or_else(|| exe_path.clone()),
                            aumid: w0.map(|w| w.aumid.clone()).unwrap_or_default(),
                            hwnd_raw: w0.map(|w| w.hwnd.0 as isize).unwrap_or(0),
                            icon_hwnd_raw: w0.map(|w| w.icon_hwnd.0 as isize).unwrap_or(0),
                            is_pinned: false,
                        })
                    }
                    _ => None,
                };
                if let Some(req) = req {
                    let worker = self.icon_worker.get_or_insert_with(|| {
                        DockIconWorker::spawn(self.icon_notify_hwnd, self.icon_notify_msg)
                    });
                    match worker.req_tx.send(req) {
                        Ok(()) => {
                            self.icon_in_flight.insert(cache_key.clone());
                        }
                        Err(send_err) => {
                            // Auto-respawn the icon worker if it ever exited so dock icons never
                            // get permanently stuck as grey fallback squares.
                            self.icon_in_flight.clear();
                            let fresh = DockIconWorker::spawn(self.icon_notify_hwnd, self.icon_notify_msg);
                            let retry_ok = fresh.req_tx.send(send_err.0).is_ok();
                            self.icon_worker = Some(fresh);
                            if retry_ok {
                                self.icon_in_flight.insert(cache_key.clone());
                            }
                        }
                    }
                }
            }
            // Optional 0ms non-blocking instant placeholder from kernel class HICON (cached per key
            // so we never allocate fresh WIC + ID2D1Bitmap objects on every dock paint frame).
            if custom_icon_path.is_empty() {
                if let Some(ph) = self.icon_placeholder_cache.get(&cache_key) {
                    return ph.clone();
                }
                if self.icon_placeholder_cache.len() >= 32 {
                    self.icon_placeholder_cache.clear();
                }
                if let (Some(wic), Some(rt)) = (self.wic.as_ref(), self.dc_rt.as_ref()) {
                    let w0 = match &slot {
                        DockSlotKind::PinnedApp { windows, .. }
                        | DockSlotKind::RunningApp { windows, .. } => windows.first(),
                        _ => None,
                    };
                    if let Some(w) = w0 {
                        let ph_bmp = unsafe {
                            let hico_raw = GetClassLongPtrW(w.hwnd, GCLP_HICON);
                            if hico_raw != 0 {
                                hicon_to_d2d(wic, rt, HICON(hico_raw as *mut c_void))
                            } else {
                                None
                            }
                        };
                        self.icon_placeholder_cache.insert(cache_key, ph_bmp.clone());
                        return ph_bmp;
                    }
                }
            }
            return None;
        }

        let (wic, rt) = match (self.wic.as_ref(), self.dc_rt.as_ref()) {
            (Some(w), Some(r)) => (w, r),
            _ => return None,
        };

        let bmp = unsafe {
            if !custom_icon_path.is_empty() {
                if let Some((w, h, px)) = load_custom_icon_file_pbgra(wic, &custom_icon_path) {
                    let props = D2D1_BITMAP_PROPERTIES {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                    };
                    if let Ok(b) = rt.CreateBitmap(
                        D2D_SIZE_U { width: w, height: h },
                        Some(px.as_ptr() as *const c_void),
                        w * 4,
                        &props,
                    ) {
                        self.icon_cache.insert(cache_key, Some(b.clone()));
                        return Some(b);
                    }
                }
            }
            match &slot {
                DockSlotKind::PinnedApp { name, path, windows, .. } => {
                    let mkey = canonical_match_key(name, path, &target_exe);
                    let mut b: Option<ID2D1Bitmap> = None;
                    if let Some(w) = windows.first() {
                        b = load_window_bitmap(wic, rt, w);
                    }
                    if b.is_none() && path.to_ascii_lowercase().starts_with("shell:") {
                        b = load_app_bitmap_for_path(wic, rt, path, false);
                    }
                    if b.is_none() && !target_exe.is_empty() {
                        let low_t = target_exe.to_ascii_lowercase();
                        if low_t.starts_with("shell:") {
                            b = load_app_bitmap_for_path(wic, rt, &target_exe, false);
                        } else if !low_t.ends_with("wt.exe")
                            && !low_t.contains("\\windowsapps\\")
                            && Path::new(&target_exe).exists()
                        {
                            b = load_app_bitmap_for_path(wic, rt, &target_exe, false);
                        }
                    }
                    if b.is_none() {
                        let direct_exe = match mkey.as_str() {
                            "explorer.exe" => Some(r"C:\Windows\explorer.exe"),
                            "msedge.exe" => [
                                r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                                r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
                            ]
                            .into_iter()
                            .find(|p| Path::new(p).exists()),
                            "windowsterminal.exe" => {
                                Some(r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App")
                            }
                            _ => None,
                        };
                        if let Some(de) = direct_exe {
                            b = load_app_bitmap_for_path(wic, rt, de, false);
                        }
                    }
                    if b.is_none() {
                        b = load_app_bitmap_for_path(wic, rt, path, false);
                    }
                    b
                }
                DockSlotKind::RunningApp { exe_path, windows, .. } => {
                    let mut b = if let Some(w) = windows.first() {
                        load_window_bitmap(wic, rt, w)
                    } else {
                        None
                    };
                    if b.is_none() && !exe_path.is_empty() {
                        b = load_app_bitmap_for_path(wic, rt, exe_path, false);
                    }
                    b
                }
                _ => None,
            }
        };

        self.icon_cache.insert(cache_key, bmp.clone());
        bmp
    }

    fn ensure_pane_backdrop(&mut self, pane: &mut DockMonitorPane, cfg: &AppConfig) {
        if !cfg.tb_theme.is_clean_minimal() && !cfg.is_clean_top_bar_active() {
            return;
        }
        let Some(ref rt) = self.dc_rt else {
            return;
        };
        let mon_w = (pane.mon_rect.right - pane.mon_rect.left).max(64) as u32;
        let mon_h = (pane.mon_rect.bottom - pane.mon_rect.top).max(64) as u32;
        let bw = (mon_w / 3).clamp(320, 640);
        let bh = (mon_h / 3).clamp(180, 360);
        let now = Instant::now();
        let need_check = pane.backdrop_size != (bw, bh)
            || pane
                .backdrop_checked_at
                .map(|t| now.duration_since(t) >= Duration::from_secs(4))
                .unwrap_or(true);
        if !need_check {
            return;
        }
        pane.backdrop_checked_at = Some(now);
        let Some((key, mtime)) = crate::theme::active_wallpaper_image_key_and_mtime(cfg) else {
            return;
        };
        if pane.backdrop_key == key
            && pane.backdrop_mtime == mtime
            && pane.backdrop_size == (bw, bh)
        {
            return;
        }
        // Cache key unconditionally so an undecodable/video wallpaper never loops on the UI thread
        pane.backdrop_key = key.clone();
        pane.backdrop_mtime = mtime;
        pane.backdrop_size = (bw, bh);
        if let Some(bgra) = crate::theme::decode_blurred_wallpaper_bgra(&key, bw, bh, 8) {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let bmp = unsafe {
                rt.CreateBitmap(
                    D2D_SIZE_U {
                        width: bw,
                        height: bh,
                    },
                    Some(bgra.as_ptr() as *const c_void),
                    bw * 4,
                    &props,
                )
                .ok()
            };
            if bmp.is_some() {
                pane.backdrop_bmp = bmp;
            }
        }
    }

    /// Returns `true` when the Clean & Minimal Top Menu Bar should temporarily hide on `pane`:
    /// - Always hides on fullscreen games/videos
    /// - When `clean_top_bar_desktop_only` is ON: hides whenever any normal app window is focused on this monitor
    /// - When `clean_top_bar_desktop_only` is OFF: smartly dodges whenever an active floating (non-maximized)
    ///   app window's title bar is parked inside the Top Bar strip so you can always grab & move it!
    fn should_hide_top_bar_for_apps(
        &self,
        pane: &DockMonitorPane,
        cfg: &AppConfig,
        bar_h_px: i32,
        pt: POINT,
        got_cursor: bool,
    ) -> bool {
        if cfg.game_mode_pause && is_fullscreen_game_on_monitor(pane.mon_rect) {
            return true;
        }
        if self.menu_open || self.top_popover.visible {
            return false;
        }
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() || unsafe { !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() } {
            return false;
        }
        let mut fg_pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        }
        if fg_pid == unsafe { GetCurrentProcessId() } {
            // Keep bar visible while interacting with AutumnDeck Studio / Dock / Top Bar itself
            return false;
        }
        let mut cls_buf = [0u16; 64];
        let clen = unsafe { GetClassNameW(fg, &mut cls_buf) }.max(0) as usize;
        let cls = String::from_utf16_lossy(&cls_buf[..clen]);
        if matches!(
            cls.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
        ) {
            return false;
        }
        let mut vis_rc = RECT::default();
        let got_vis = unsafe {
            DwmGetWindowAttribute(
                fg,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut vis_rc as *mut RECT) as *mut _,
                size_of::<RECT>() as u32,
            )
            .is_ok()
        };
        if !got_vis && unsafe { GetWindowRect(fg, &mut vis_rc).is_err() } {
            return false;
        }
        let mon = pane.mon_rect;
        let overlap_w = vis_rc.right.min(mon.right) - vis_rc.left.max(mon.left);
        let overlap_h = vis_rc.bottom.min(mon.bottom) - vis_rc.top.max(mon.top);
        if overlap_w < 80 || overlap_h < 60 {
            return false;
        }
        if cfg.clean_top_bar_desktop_only {
            return true;
        }
        // Smart Titlebar Dodge: if ANY active window's actual visible frame (floating OR a
        // maximized UWP/borderless app such as Windows Settings that snaps to y=0) intrudes
        // behind the Top Bar strip, step the bar aside automatically so its title bar, search
        // bar, and close/maximize buttons are NEVER trapped! Apps that respect the reserved
        // work area (vis_rc.top >= mon.top + bar_h_px - 4) keep the Top Bar visible above them.
        let at_bot = cfg.clean_top_bar_edge.is_bottom();
        let traps_titlebar = if at_bot {
            vis_rc.bottom > mon.bottom - bar_h_px + 4 && vis_rc.bottom <= mon.bottom + 16
        } else {
            vis_rc.top >= mon.top - 16 && vis_rc.top < mon.top + bar_h_px - 4
        };
        if traps_titlebar {
            let cursor_in_bar = got_cursor
                && pane.top_shown
                && pt.x >= pane.top_win_rect.left
                && pt.x <= pane.top_win_rect.right
                && pt.y >= pane.top_win_rect.top
                && pt.y <= pane.top_win_rect.bottom
                && pane.top_hovered.is_some();
            if !cursor_in_bar {
                return true;
            }
        }
        false
    }

    fn top_bar_app_name(&self) -> String {
        let raw = self.fg_full_title.trim();
        let base = raw.split(" - ").next().unwrap_or(raw).trim();
        if base.is_empty() {
            "Desktop".to_string()
        } else {
            truncate_title(base, 20)
        }
    }

    fn tick_top_bar_pane(
        &mut self,
        pane: &mut DockMonitorPane,
        cfg: &AppConfig,
        pt: POINT,
        got_cursor: bool,
    ) {
        let u = pane.dpi_u;
        let floating = cfg.resolved_clean_top_bar_floating();
        let bar_h_dip = cfg.top_bar_height_px.clamp(24, 42) as f32;
        let bar_reserve_px = if floating {
            ((bar_h_dip + 6.0) * u).round() as i32
        } else {
            (bar_h_dip * u).round() as i32
        };
        let stacked_bottom = cfg.is_bottom_stacked_top_bar();
        let hide_for_locked_dock = stacked_bottom
            && cfg.mac_dock_hide != MacDockHideMode::AlwaysVisible
            && !self.top_popover.visible
            && (!pane.window_shown || pane.slide_t <= 0.05);
        let skip_app_dodge = stacked_bottom && cfg.mac_dock_hide != MacDockHideMode::AlwaysVisible;
        if !cfg.is_clean_top_bar_active()
            || hide_for_locked_dock
            || (!skip_app_dodge
                && self.should_hide_top_bar_for_apps(pane, cfg, bar_reserve_px, pt, got_cursor))
        {
            pane.hide_top_bar();
            return;
        }
        if !pane.ensure_top_window(self.hinst) {
            return;
        }
        let at_bottom = cfg.clean_top_bar_edge.is_bottom();
        let mon_w = (pane.mon_rect.right - pane.mon_rect.left).max(320);
        let bar_h = (bar_h_dip * u).round();
        let ch = if floating {
            ((bar_h_dip + 16.0) * u).round() as i32
        } else {
            ((bar_h_dip + 6.0) * u).round() as i32
        };
        let win_rect = if at_bottom {
            RECT {
                left: pane.mon_rect.left,
                top: pane.mon_rect.bottom - ch,
                right: pane.mon_rect.right,
                bottom: pane.mon_rect.bottom,
            }
        } else {
            RECT {
                left: pane.mon_rect.left,
                top: pane.mon_rect.top,
                right: pane.mon_rect.right,
                bottom: pane.mon_rect.top + ch,
            }
        };
        let bar_local = if floating {
            let pad_x = (10.0 * u).round();
            let edge_gap = (5.0 * u).round();
            let top_y = if at_bottom {
                (ch as f32 - edge_gap - bar_h).max(2.0 * u)
            } else {
                edge_gap
            };
            D2D_RECT_F {
                left: pad_x,
                top: top_y,
                right: (mon_w as f32 - pad_x).max(pad_x + 200.0 * u),
                bottom: top_y + bar_h,
            }
        } else {
            let top_y = if at_bottom { (ch as f32 - bar_h).max(0.0) } else { 0.0 };
            D2D_RECT_F {
                left: 0.0,
                top: top_y,
                right: mon_w as f32,
                bottom: top_y + bar_h,
            }
        };

        let clock_label = format_top_bar_clock(cfg);
        let fg_app = self.top_bar_app_name();
        let net_is_wifi = !self.tray_wifi_name.eq_ignore_ascii_case("ethernet");
        let info_for_layout = CleanTopBarRenderInfo {
            fg_app_name: &fg_app,
            clock_label: &clock_label,
            vol_pct: self.tray_vol_pct,
            vol_muted: self.tray_vol_muted,
            net_connected: self.tray_wifi_on,
            net_wifi: net_is_wifi,
            net_strength: self.tray_wifi_signal,
            bat_pct: self.tray_bat_pct,
            bat_charging: self.tray_bat_charging,
            bat_saver: self.tray_bat_saver,
            hovered: pane.top_hovered,
            pressed: pane.top_pressed,
            floating,
            at_bottom,
        };
        let slots = layout_clean_top_bar_cfg(bar_local, &info_for_layout, cfg, u);

        // Update hover state when cursor is over this monitor's Top Bar
        let next_hov = if got_cursor
            && pt.x >= win_rect.left
            && pt.x <= win_rect.right
            && pt.y >= win_rect.top
            && pt.y <= win_rect.bottom
        {
            let lx = (pt.x - win_rect.left) as f32;
            let ly = (pt.y - win_rect.top) as f32;
            slots
                .iter()
                .find(|s| {
                    lx >= s.rect.left
                        && lx <= s.rect.right
                        && ly >= s.rect.top
                        && ly <= s.rect.bottom
                })
                .map(|s| s.item)
        } else {
            None
        };

        // Compact state hash so idle Top Bar performs 0 redraws (0% CPU)
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (cfg.tb_theme as u32).hash(&mut h);
        cfg.clean_top_bar_edge.as_str().hash(&mut h);
        cfg.clean_top_bar_style.as_str().hash(&mut h);
        cfg.clean_top_bar_desktop_only.hash(&mut h);
        cfg.top_bar_height_px.hash(&mut h);
        cfg.top_bar_opacity_pct.hash(&mut h);
        cfg.top_bar_custom_bg_rgb.hash(&mut h);
        cfg.top_bar_custom_text_rgb.hash(&mut h);
        cfg.top_bar_show_app_menu.hash(&mut h);
        cfg.top_bar_show_hidden.hash(&mut h);
        cfg.top_bar_show_sound.hash(&mut h);
        cfg.top_bar_show_wifi.hash(&mut h);
        cfg.top_bar_show_battery.hash(&mut h);
        cfg.top_bar_show_search.hash(&mut h);
        cfg.top_bar_show_cc.hash(&mut h);
        cfg.top_bar_show_clock.hash(&mut h);
        cfg.w_clock.show_time.hash(&mut h);
        cfg.w_clock.show_date.hash(&mut h);
        cfg.w_clock.show_seconds.hash(&mut h);
        cfg.w_clock.use_24h.hash(&mut h);
        cfg.w_tray.show_audio.hash(&mut h);
        cfg.w_tray.show_net.hash(&mut h);
        cfg.w_tray.show_battery.hash(&mut h);
        cfg.w_tray.show_hidden_chevron.hash(&mut h);
        cfg.tb_match_wallpaper.hash(&mut h);
        if cfg.tb_match_wallpaper {
            let wp_pal = effective_taskbar_palette(cfg);
            wp_pal.accent.hash(&mut h);
            wp_pal.accent_light.hash(&mut h);
            wp_pal.glass_top.hash(&mut h);
            wp_pal.rim.hash(&mut h);
        }
        cfg.tint_alpha.hash(&mut h);
        cfg.w_apps.label_font_size_px.hash(&mut h);
        clock_label.hash(&mut h);
        fg_app.hash(&mut h);
        self.tray_vol_pct.hash(&mut h);
        self.tray_vol_muted.hash(&mut h);
        self.tray_wifi_on.hash(&mut h);
        self.tray_wifi_signal.hash(&mut h);
        self.tray_bat_pct.hash(&mut h);
        self.tray_bat_charging.hash(&mut h);
        self.tray_bat_saver.hash(&mut h);
        (next_hov.map(|x| x as u8)).hash(&mut h);
        (pane.top_pressed.map(|x| x as u8)).hash(&mut h);
        win_rect.left.hash(&mut h);
        win_rect.top.hash(&mut h);
        win_rect.right.hash(&mut h);
        win_rect.bottom.hash(&mut h);
        let sig = h.finish();

        pane.top_win_rect = win_rect;
        pane.top_bar_local = bar_local;
        pane.top_slots = slots;
        pane.top_hovered = next_hov;

        if pane.top_dirty || !pane.top_shown || pane.top_last_sig != sig {
            pane.top_last_sig = sig;
            pane.top_dirty = false;
            self.render_top_bar_pane(pane, cfg);
        }
    }

    fn render_top_bar_pane(&mut self, pane: &mut DockMonitorPane, cfg: &AppConfig) {
        if pane.top_hwnd.0.is_null() || !self.ensure_graphics() {
            return;
        }
        self.ensure_label_text_format(cfg, pane.dpi_u);
        let cw = (pane.top_win_rect.right - pane.top_win_rect.left).max(16);
        let ch = (pane.top_win_rect.bottom - pane.top_win_rect.top).max(16);
        if !pane.top_surface.ensure_size(cw, ch) {
            return;
        }
        self.ensure_pane_backdrop(pane, cfg);

        let u = pane.dpi_u;
        let floating = cfg.resolved_clean_top_bar_floating();
        let at_bottom = cfg.clean_top_bar_edge.is_bottom();
        let bar_r = pane.top_bar_local;
        let inset = if floating { 1 } else { 0 };
        let screen_bar = RECT {
            left: pane.top_win_rect.left + bar_r.left.round() as i32 + inset,
            top: pane.top_win_rect.top + bar_r.top.round() as i32 + inset,
            right: (pane.top_win_rect.left + bar_r.right.round() as i32 - inset).max(pane.top_win_rect.left + 8),
            bottom: (pane.top_win_rect.top + bar_r.bottom.round() as i32 - inset).max(pane.top_win_rect.top + 8),
        };
        let abgr = clean_acrylic_tint_abgr_for_cfg(cfg, true, cfg.tint_alpha, 100);
        let live_hw_blur = pane.top_backdrop.sync_pills(
            self.hinst,
            &mut self.liquid_ctx,
            pane.top_hwnd,
            &[AcrylicPillRect {
                screen_rect: screen_bar,
                rounded: floating,
            }],
            abgr,
            true,
        );

        let pal = effective_taskbar_palette(cfg);
        if self.solid_brush.is_none() {
            if let Some(ref rt) = self.dc_rt {
                self.solid_brush =
                    unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None).ok() };
            }
        }
        let clock_label = format_top_bar_clock(cfg);
        let fg_app = self.top_bar_app_name();
        let net_is_wifi = !self.tray_wifi_name.eq_ignore_ascii_case("ethernet");
        let info = CleanTopBarRenderInfo {
            fg_app_name: &fg_app,
            clock_label: &clock_label,
            vol_pct: self.tray_vol_pct,
            vol_muted: self.tray_vol_muted,
            net_connected: self.tray_wifi_on,
            net_wifi: net_is_wifi,
            net_strength: self.tray_wifi_signal,
            bat_pct: self.tray_bat_pct,
            bat_charging: self.tray_bat_charging,
            bat_saver: self.tray_bat_saver,
            hovered: pane.top_hovered,
            pressed: pane.top_pressed,
            floating,
            at_bottom,
        };

        let ok = unsafe {
            self.paint_top_bar_surface(pane, cw, ch, &info, cfg, &pal, u, live_hw_blur)
        };
        if !ok {
            return;
        }
        unsafe {
            let dst_pt = POINT {
                x: pane.top_win_rect.left,
                y: pane.top_win_rect.top,
            };
            let size = SIZE { cx: cw, cy: ch };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                pane.top_hwnd,
                None,
                Some(&dst_pt),
                Some(&size),
                Some(pane.top_surface.mem_dc),
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            // CRITICAL: Only invoke SetWindowPos when newly shown or resized/moved!
            // Avoiding SetWindowPos on normal text/hover repaints eliminates app-switch DWM stalls.
            if !pane.top_shown || pane.top_last_win_rect != pane.top_win_rect {
                let _ = SetWindowPos(
                    pane.top_hwnd,
                    Some(HWND_TOPMOST),
                    pane.top_win_rect.left,
                    pane.top_win_rect.top,
                    cw,
                    ch,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                pane.top_shown = true;
                pane.top_last_win_rect = pane.top_win_rect;
                if live_hw_blur {
                    pane.top_backdrop.ensure_behind(pane.top_hwnd);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open_or_toggle_dock_popover(
        &mut self,
        kind: TopBarPopoverKind,
        anchor_rc: RECT,
        edge: MacDockEdge,
        mon_rect: RECT,
        u: f32,
        cfg: &AppConfig,
    ) {
        if self.top_popover.visible && self.top_popover.kind == kind {
            self.top_popover.hide();
            return;
        }
        if !self.top_popover.ensure_window(self.hinst) {
            return;
        }
        let (cw_dip, ch_dip, pad_dip) = top_bar_popover_dims(kind);
        let cw = (cw_dip * u).round() as i32;
        let ch = (ch_dip * u).round() as i32;
        let pad_px = (pad_dip * u).round() as i32;
        let vis_w = (cw - pad_px * 2).max(64);
        let vis_h = (ch - pad_px * 2).max(64);
        let (vis_x, vis_y) = compute_tray_overflow_pos(anchor_rc, edge, mon_rect, vis_w, vis_h);
        let left = (vis_x - pad_px).clamp(
            mon_rect.left,
            (mon_rect.right - cw).max(mon_rect.left),
        );
        let top = (vis_y - pad_px).clamp(
            mon_rect.top,
            (mon_rect.bottom - ch).max(mon_rect.top),
        );
        self.top_popover.kind = kind;
        self.top_popover.mon_rect = mon_rect;
        self.top_popover.dpi_u = u;
        self.top_popover.win_rect = RECT {
            left,
            top,
            right: left + cw,
            bottom: top + ch,
        };
        self.top_popover.layout = layout_top_bar_popover(kind, u);
        self.top_popover.hovered = None;
        self.top_popover.dragging_vol = false;
        if kind == TopBarPopoverKind::ClockCalendar {
            self.top_popover.cal_month_offset = 0;
        }
        self.top_popover.opened_at = Instant::now();
        self.top_popover.visible = true;
        self.render_top_popover(cfg);
        unsafe {
            let _ = SetWindowPos(
                self.top_popover.hwnd,
                Some(HWND_TOPMOST),
                left,
                top,
                cw,
                ch,
                SWP_SHOWWINDOW,
            );
            let _ = SetForegroundWindow(self.top_popover.hwnd);
            self.top_popover.backdrop.ensure_behind(self.top_popover.hwnd);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open_or_toggle_top_popover(
        &mut self,
        kind: TopBarPopoverKind,
        anchor_x: i32,
        bar_screen: RECT,
        mon_rect: RECT,
        u: f32,
        cfg: &AppConfig,
    ) {
        if self.top_popover.visible && self.top_popover.kind == kind {
            self.top_popover.hide();
            return;
        }
        if !self.top_popover.ensure_window(self.hinst) {
            return;
        }
        let (cw_dip, ch_dip, pad_dip) = top_bar_popover_dims(kind);
        let cw = (cw_dip * u).round() as i32;
        let ch = (ch_dip * u).round() as i32;
        let pad_px = (pad_dip * u).round() as i32;
        let gap = (4.0 * u).round() as i32;
        let at_bot = cfg.clean_top_bar_edge.is_bottom();
        let left = (anchor_x - cw / 2).clamp(mon_rect.left + 4, (mon_rect.right - cw - 4).max(mon_rect.left));
        let top = if at_bot {
            (bar_screen.top - ch + pad_px - gap).max(mon_rect.top + 4)
        } else {
            (bar_screen.bottom - pad_px + gap).min((mon_rect.bottom - ch - 4).max(mon_rect.top))
        };
        self.top_popover.kind = kind;
        self.top_popover.mon_rect = mon_rect;
        self.top_popover.dpi_u = u;
        self.top_popover.win_rect = RECT {
            left,
            top,
            right: left + cw,
            bottom: top + ch,
        };
        self.top_popover.layout = layout_top_bar_popover(kind, u);
        self.top_popover.hovered = None;
        self.top_popover.dragging_vol = false;
        if kind == TopBarPopoverKind::ClockCalendar {
            self.top_popover.cal_month_offset = 0;
        }
        self.top_popover.opened_at = Instant::now();
        self.top_popover.visible = true;
        self.render_top_popover(cfg);
        unsafe {
            let _ = SetWindowPos(
                self.top_popover.hwnd,
                Some(HWND_TOPMOST),
                left,
                top,
                cw,
                ch,
                SWP_SHOWWINDOW,
            );
            let _ = SetForegroundWindow(self.top_popover.hwnd);
            self.top_popover.backdrop.ensure_behind(self.top_popover.hwnd);
        }
    }

    fn render_top_popover(&mut self, cfg: &AppConfig) {
        if !self.top_popover.visible || self.top_popover.hwnd.0.is_null() || !self.ensure_graphics() {
            return;
        }
        self.ensure_label_text_format(cfg, self.top_popover.dpi_u);
        let cw = (self.top_popover.win_rect.right - self.top_popover.win_rect.left).max(16);
        let ch = (self.top_popover.win_rect.bottom - self.top_popover.win_rect.top).max(16);
        if !self.top_popover.surface.ensure_size(cw, ch) {
            return;
        }
        let u = self.top_popover.dpi_u;
        let pr = self.top_popover.layout.panel_r;
        let screen_panel = RECT {
            left: self.top_popover.win_rect.left + pr.left.round() as i32 + 2,
            top: self.top_popover.win_rect.top + pr.top.round() as i32 + 2,
            right: (self.top_popover.win_rect.left + pr.right.round() as i32 - 2).max(self.top_popover.win_rect.left + 8),
            bottom: (self.top_popover.win_rect.top + pr.bottom.round() as i32 - 2).max(self.top_popover.win_rect.top + 8),
        };
        let abgr = clean_acrylic_tint_abgr_for_cfg(cfg, true, cfg.tint_alpha, 100);
        let live_hw = self.top_popover.backdrop.sync_pills(
            self.hinst,
            &mut self.liquid_ctx,
            self.top_popover.hwnd,
            &[AcrylicPillRect {
                screen_rect: screen_panel,
                rounded: true,
            }],
            abgr,
            true,
        );

        let st: SYSTEMTIME = unsafe { GetLocalTime() };
        let days = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        let months = [
            "January", "February", "March", "April", "May", "June",
            "July", "August", "September", "October", "November", "December",
        ];
        let time_big = if cfg.widgets_24h {
            format!("{:02}:{:02}", st.wHour, st.wMinute)
        } else {
            let pm = st.wHour >= 12;
            let h12 = match st.wHour % 12 { 0 => 12, h => h };
            format!("{}:{:02} {}", h12, st.wMinute, if pm { "PM" } else { "AM" })
        };
        let date_full = format!(
            "{}, {} {}, {}",
            days[(st.wDayOfWeek as usize).min(6)],
            months[st.wMonth.saturating_sub(1).min(11) as usize],
            st.wDay,
            st.wYear
        );
        let cur_abs_m = (st.wYear as i32) * 12 + (st.wMonth.saturating_sub(1) as i32);
        let view_abs_m = (cur_abs_m + self.top_popover.cal_month_offset).max(12);
        let view_year = view_abs_m / 12;
        let view_month = ((view_abs_m % 12) + 1) as u32;
        let is_current_month = self.top_popover.cal_month_offset == 0;
        let view_month_title = format!(
            "{} {}",
            months[view_month.saturating_sub(1).min(11) as usize],
            view_year
        );
        let info = TopBarPopoverInfo {
            kind: self.top_popover.kind,
            wifi_on: self.tray_wifi_on,
            wifi_name: &self.tray_wifi_name,
            wifi_signal: self.tray_wifi_signal,
            vol_pct: self.tray_vol_pct,
            vol_muted: self.tray_vol_muted,
            bat_pct: self.tray_bat_pct,
            bat_charging: self.tray_bat_charging,
            bat_saver: self.tray_bat_saver,
            desktop_only: cfg.clean_top_bar_desktop_only,
            bar_at_bottom: cfg.clean_top_bar_edge.is_bottom(),
            media_title: &self.media_title,
            media_artist: &self.media_artist,
            media_playing: self.media_playing,
            time_big: &time_big,
            date_full: &date_full,
            view_month_title: &view_month_title,
            year: view_year,
            month: view_month,
            today: st.wDay as u32,
            is_current_month,
            hovered: self.top_popover.hovered,
        };

        if self.solid_brush.is_none() {
            if let Some(ref rt) = self.dc_rt {
                self.solid_brush =
                    unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None).ok() };
            }
        }
        let Some(ref rt) = self.dc_rt else {
            return;
        };
        let rc = RECT { left: 0, top: 0, right: cw, bottom: ch };
        unsafe {
            if rt.BindDC(self.top_popover.surface.mem_dc, &rc).is_err() {
                return;
            }
            rt.BeginDraw();
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let fallback_ctx = self.panes.iter().find(|p| p.mon_rect == self.top_popover.mon_rect).and_then(|p| {
                p.backdrop_bmp.as_ref().map(|bmp| DockBackdropCtx {
                    bmp: bmp.clone(),
                    bmp_w: p.backdrop_size.0.max(1) as f32,
                    bmp_h: p.backdrop_size.1.max(1) as f32,
                    mon_left: p.mon_rect.left as f32,
                    mon_top: p.mon_rect.top as f32,
                    mon_w: (p.mon_rect.right - p.mon_rect.left).max(1) as f32,
                    mon_h: (p.mon_rect.bottom - p.mon_rect.top).max(1) as f32,
                    canvas_left: self.top_popover.win_rect.left as f32,
                    canvas_top: self.top_popover.win_rect.top as f32,
                })
            });
            let _guard = bind_active_dock_backdrop_full(fallback_ctx, live_hw, cfg.tint_alpha, 100);
            let use_mono_lead = self.tf_left_key.0 > 13 && self.tf_mono.is_some();
            if use_mono_lead {
                if let Some(ref tfm) = self.tf_mono {
                    let _ = tfm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                }
            }
            if let (Some(br), Some(tf_b), Some(tf_r), Some(tf_l)) = (
                self.solid_brush.clone(),
                self.tf_top_bold.as_ref().or(self.tf_tip.as_ref()),
                self.tf_top_reg.as_ref().or(self.tf_tip.as_ref()),
                if use_mono_lead {
                    self.tf_mono.as_ref()
                } else {
                    self.tf_left.as_ref().or(self.tf_tip.as_ref())
                },
            ) {
                draw_top_bar_popover(
                    rt,
                    self.d2d.as_ref(),
                    &br,
                    tf_b,
                    tf_r,
                    tf_l,
                    &self.top_popover.layout,
                    &info,
                    cfg,
                    u,
                );
            }
            if use_mono_lead {
                if let Some(ref tfm) = self.tf_mono {
                    let _ = tfm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                }
            }
            if rt.EndDraw(None, None).is_err() {
                return;
            }
            let dst_pt = POINT { x: self.top_popover.win_rect.left, y: self.top_popover.win_rect.top };
            let size = SIZE { cx: cw, cy: ch };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                self.top_popover.hwnd,
                None,
                Some(&dst_pt),
                Some(&size),
                Some(self.top_popover.surface.mem_dc),
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn paint_top_bar_surface(
        &self,
        pane: &DockMonitorPane,
        cw: i32,
        ch: i32,
        info: &CleanTopBarRenderInfo<'_>,
        cfg: &AppConfig,
        pal: &ThemePalette,
        u: f32,
        live_hw_blur: bool,
    ) -> bool {
        let Some(ref rt) = self.dc_rt else {
            return false;
        };
        let rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        if rt.BindDC(pane.top_surface.mem_dc, &rc).is_err() {
            return false;
        }
        rt.BeginDraw();
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        rt.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));

        let backdrop_ctx = pane.backdrop_bmp.as_ref().map(|bmp| DockBackdropCtx {
            bmp: bmp.clone(),
            bmp_w: pane.backdrop_size.0.max(1) as f32,
            bmp_h: pane.backdrop_size.1.max(1) as f32,
            mon_left: pane.mon_rect.left as f32,
            mon_top: pane.mon_rect.top as f32,
            mon_w: (pane.mon_rect.right - pane.mon_rect.left).max(1) as f32,
            mon_h: (pane.mon_rect.bottom - pane.mon_rect.top).max(1) as f32,
            canvas_left: pane.top_win_rect.left as f32,
            canvas_top: pane.top_win_rect.top as f32,
        });
        let _guard = bind_active_dock_backdrop_full(backdrop_ctx, live_hw_blur, cfg.tint_alpha, 100);

        let br_opt = self
            .solid_brush
            .clone()
            .or_else(|| rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None).ok());
        if let (Some(br), Some(tf_b), Some(tf_r)) = (
            br_opt,
            self.tf_top_bold.as_ref().or(self.tf_tip.as_ref()),
            self.tf_top_reg.as_ref().or(self.tf_tip.as_ref()),
        ) {
            draw_clean_top_bar(
                rt,
                self.d2d.as_ref(),
                &br,
                tf_b,
                tf_r,
                pane.top_bar_local,
                &pane.top_slots,
                info,
                cfg,
                pal,
                u,
            );
        }
        rt.EndDraw(None, None).is_ok()
    }

    fn ensure_label_text_format(&mut self, cfg: &AppConfig, u: f32) {
        let size_px = cfg.w_apps.label_font_size_px.clamp(10, 20);
        let dpi_q100 = (u.clamp(0.75, 3.0) * 100.0).round() as u16;
        let key = (size_px, dpi_q100);
        let clock_key = (
            cfg.mac_dock_icon_size.clamp(24, 96),
            cfg.w_clock.font_scale_pct.clamp(75, 135),
            dpi_q100,
        );
        let labels_ready = self.tf_left.is_some() && self.tf_tip.is_some() && self.tf_left_key == key;
        let clock_ready = self.tf_clock.is_some() && self.tf_clock_key == clock_key;
        if labels_ready && clock_ready {
            return;
        }
        let Some(ref dw) = self.dw else {
            return;
        };
        let dpi_f = dpi_q100 as f32 / 100.0;
        let eff_px = (size_px as f32 * dpi_f).clamp(10.0, 52.0);
        let mono_px = (11.5 * dpi_f).clamp(10.0, 32.0);
        let clock_px = dock_clock_font_px(cfg, dpi_f);
        let top_px = (12.5 * dpi_f).clamp(10.5, 34.0);
        unsafe {
            if !labels_ready {
                if let Ok(tft) = dw.CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    eff_px,
                    w!("en-US"),
                ) {
                    let _ = tft.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = tft.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let _ = tft.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    self.tf_tip = Some(tft);
                }
                if let Ok(tfl) = dw.CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    eff_px,
                    w!("en-US"),
                ) {
                    let _ = tfl.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = tfl.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let _ = tfl.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    self.tf_left = Some(tfl);
                }
                if let Ok(tfm) = dw.CreateTextFormat(
                    w!("Consolas"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    mono_px,
                    w!("en-US"),
                ) {
                    let _ = tfm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = tfm.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let _ = tfm.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    self.tf_mono = Some(tfm);
                }
                if let Ok(tfb) = dw.CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    top_px,
                    w!("en-US"),
                ) {
                    let _ = tfb.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = tfb.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let _ = tfb.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    self.tf_top_bold = Some(tfb);
                }
                if let Ok(tfr) = dw.CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    top_px,
                    w!("en-US"),
                ) {
                    let _ = tfr.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = tfr.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let _ = tfr.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    self.tf_top_reg = Some(tfr);
                }
                self.tf_left_key = key;
            }
            if !clock_ready {
                if let Ok(tfc) = dw.CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    clock_px,
                    w!("en-US"),
                ) {
                    let _ = tfc.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = tfc.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let _ = tfc.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    self.tf_clock = Some(tfc);
                }
                let input_px = (clock_px * 0.88).clamp(8.5, 28.0);
                if let Ok(tfi) = dw.CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    input_px,
                    w!("en-US"),
                ) {
                    let _ = tfi.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = tfi.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let _ = tfi.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    self.tf_input = Some(tfi);
                }
                let input_sub_px = (clock_px * 0.72).clamp(7.5, 22.0);
                if let Ok(tfis) = dw.CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    DWRITE_FONT_WEIGHT_REGULAR,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    input_sub_px,
                    w!("en-US"),
                ) {
                    let _ = tfis.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = tfis.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let _ = tfis.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    self.tf_input_sub = Some(tfis);
                }
                self.tf_clock_key = clock_key;
            }
        }
    }

    fn ensure_tray_text_format(
        &mut self,
        slot_w: f32,
        slot_h: f32,
        vis_count: usize,
        is_vertical: bool,
        u: f32,
    ) {
        let Some(ref dw) = self.dw else {
            return;
        };
        let col_w = if is_vertical {
            slot_w
        } else {
            slot_w / (vis_count.max(1) as f32)
        };
        let max_w_px = (col_w - 4.0 * u).max(10.0) / 2.35;
        let max_h_px = if is_vertical {
            (slot_h / (vis_count.max(1) as f32)) * 0.40
        } else {
            slot_h * 0.26
        };
        let tray_px = max_w_px.min(max_h_px).clamp(8.5 * u, 13.5 * u);
        let key = ((tray_px * 10.0).round() as u16, (u * 100.0).round() as u16);
        if self.tf_tray.is_some() && self.tf_tray_key == key {
            return;
        }
        unsafe {
            if let Ok(tf) = dw.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                tray_px,
                w!("en-US"),
            ) {
                let _ = tf.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                self.tf_tray = Some(tf);
                self.tf_tray_key = key;
            }
        }
    }

    fn ensure_clock_text_format_for_fit(
        &mut self,
        cfg: &AppConfig,
        dpi_f: f32,
        fit_icon_sz: u8,
    ) -> bool {
        let clamped_fit = fit_icon_sz.clamp(24, 96);
        if clamped_fit >= cfg.mac_dock_icon_size.clamp(24, 96) {
            return false;
        }
        let Some(ref dw) = self.dw else {
            return false;
        };
        let key = (
            clamped_fit,
            cfg.w_clock.font_scale_pct.clamp(75, 135),
            (dpi_f * 100.0).round() as u16,
        );
        if self.tf_clock_fit.is_some() && self.tf_clock_fit_key == key {
            return true;
        }
        let mut fit_cfg = cfg.clone();
        fit_cfg.mac_dock_icon_size = clamped_fit;
        let clock_px = dock_clock_font_px(&fit_cfg, dpi_f);
        unsafe {
            if let Ok(tfc) = dw.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                clock_px,
                w!("en-US"),
            ) {
                let _ = tfc.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = tfc.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = tfc.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                self.tf_clock_fit = Some(tfc);
                self.tf_clock_fit_key = key;
                return true;
            }
        }
        false
    }

    fn render_pane(&mut self, pane: &mut DockMonitorPane, cfg: &AppConfig, shelf_r: D2D_RECT_F) {
        if !self.ensure_graphics() {
            return;
        }
        self.ensure_label_text_format(cfg, pane.dpi_u);
        let is_vert_pre = matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
        let base_clock_h = ((cfg.mac_dock_icon_size.clamp(24, 96) as f32) * pane.dpi_u).max(16.0);
        let full_clk_w_pre = dock_clock_slot_span(cfg, pane.dpi_u).max(16.0);
        for item in &pane.layout {
            match &self.slots[item.slot_idx] {
                DockSlotKind::TrayStatusCluster => {
                    let rw_t = (item.slot_rect.right - item.slot_rect.left).max(16.0);
                    let rh_t = (item.slot_rect.bottom - item.slot_rect.top).max(16.0);
                    let t_cnt = usize::from(cfg.w_tray.eff_show_audio())
                        + usize::from(cfg.w_tray.eff_show_net())
                        + usize::from(self.tray_bat_pct.filter(|_| cfg.w_tray.eff_show_battery()).is_some());
                    self.ensure_tray_text_format(rw_t, rh_t, t_cnt.max(1), is_vert_pre, pane.dpi_u);
                }
                DockSlotKind::ClockModule { .. } if !is_vert_pre => {
                    let slot_w = (item.slot_rect.right - item.slot_rect.left).max(16.0);
                    let slot_h = (item.slot_rect.bottom - item.slot_rect.top).max(16.0);
                    let clk_fit = (slot_w / full_clk_w_pre).min(slot_h / base_clock_h).clamp(0.35, 1.0);
                    if clk_fit < 0.96 {
                        let fit_sz = ((cfg.mac_dock_icon_size.clamp(24, 96) as f32) * clk_fit)
                            .round()
                            .clamp(24.0, 96.0) as u8;
                        self.ensure_clock_text_format_for_fit(cfg, pane.dpi_u, fit_sz);
                    }
                }
                _ => {}
            }
        }
        let cw = (pane.canvas_rect.right - pane.canvas_rect.left).max(4);
        let ch = (pane.canvas_rect.bottom - pane.canvas_rect.top).max(4);
        if !pane.surface.ensure_size(cw, ch) {
            return;
        }

        self.ensure_pane_backdrop(pane, cfg);

        // Synchronize native Windows 11 hardware DWM Acrylic strictly bounded to the visible
        // Clean & Minimal glass shelf/islands (100% click-through, never black, never oversized!)
        let u = pane.dpi_u;
        let acrylic_pills = collect_dock_acrylic_pills(pane, cfg, u);
        let shelf_card_pct = cfg.w_shelf.glass_alpha_pct.min(100);
        // Smooth macOS outer dock card hardware blur continuum:
        //    0%:     Card hidden (pure floating icons)
        //   1..=20%: Crystal clear transparent glass (no DWM frost — sharp wallpaper shows right through!)
        //  21..=100%: Rounded hardware Gaussian blur (`ACCENT_ENABLE_ACRYLICBLURBEHIND`) ramping seamlessly
        //             from alpha=1 (zero milky washout, authentic macOS glass) up to rich frosted satin!
        let live_hw_blur = if !acrylic_pills.is_empty()
            && !cfg.is_dock_all_elements_off()
            && shelf_card_pct > 20
        {
            let blur_style = match cfg.surface_mode {
                crate::config::SurfaceMode::Blur if shelf_card_pct <= 55 => {
                    BackdropBlurStyle::ClearBlur
                }
                _ if shelf_card_pct <= 28 => BackdropBlurStyle::ClearBlur,
                _ => BackdropBlurStyle::FrostedAcrylic,
            };
            let eff_tint = if cfg.tint_alpha == 0 {
                if cfg.surface_mode == crate::config::SurfaceMode::Acrylic {
                    44
                } else {
                    14
                }
            } else {
                cfg.tint_alpha
            };
            let abgr = clean_acrylic_tint_abgr_for_cfg(cfg, false, eff_tint, shelf_card_pct);
            pane.liquid_backdrop.sync_pills_styled(
                self.hinst,
                &mut self.liquid_ctx,
                pane.hwnd,
                &acrylic_pills,
                abgr,
                blur_style,
                true,
                pane.motion_active,
            )
        } else {
            pane.liquid_backdrop.hide();
            false
        };

        let bitmaps: Vec<Option<ID2D1Bitmap>> = (0..self.slots.len())
            .map(|i| self.resolve_icon_bitmap(i, cfg))
            .collect();
        let pal = effective_taskbar_palette(cfg);

        if self.solid_brush.is_none() {
            if let Some(ref rt) = self.dc_rt {
                self.solid_brush = unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None).ok() };
            }
        }
        let ok = unsafe {
            self.paint_pane_surface(
                pane,
                cw,
                ch,
                shelf_r,
                &bitmaps,
                cfg,
                &pal,
                u,
                live_hw_blur,
            )
        };
        if !ok {
            if let Some(ref rt) = self.dc_rt {
                crate::realistic_pbr::evict_rt(rt);
                crate::dock_themes::evict_luxury_hud_rt(rt);
            }
            pane.backdrop_bmp = None;
            self.solid_brush = None;
            self.dc_rt = None;
            self.icon_cache.clear();
            self.icon_placeholder_cache.clear();
            return;
        }

        unsafe {
            let dst_pt = POINT {
                x: pane.canvas_rect.left,
                y: pane.canvas_rect.top,
            };
            let size = SIZE { cx: cw, cy: ch };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                pane.hwnd,
                None,
                Some(&dst_pt),
                Some(&size),
                Some(pane.surface.mem_dc),
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            if !pane.window_shown {
                let _ = SetWindowPos(
                    pane.hwnd,
                    Some(HWND_TOPMOST),
                    pane.canvas_rect.left,
                    pane.canvas_rect.top,
                    cw,
                    ch,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                pane.window_shown = true;
                pane.last_win_rect = pane.canvas_rect;
                if live_hw_blur {
                    pane.liquid_backdrop.ensure_behind(pane.hwnd);
                }
            } else if pane.last_win_rect != pane.canvas_rect {
                let _ = SetWindowPos(
                    pane.hwnd,
                    Some(HWND_TOPMOST),
                    pane.canvas_rect.left,
                    pane.canvas_rect.top,
                    cw,
                    ch,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
                pane.last_win_rect = pane.canvas_rect;
                if live_hw_blur {
                    pane.liquid_backdrop.ensure_behind(pane.hwnd);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn paint_pane_surface(
        &self,
        pane: &DockMonitorPane,
        cw: i32,
        ch: i32,
        shelf_r: D2D_RECT_F,
        bitmaps: &[Option<ID2D1Bitmap>],
        cfg: &AppConfig,
        pal: &ThemePalette,
        u: f32,
        live_hw_blur: bool,
    ) -> bool {
        let Some(ref rt) = self.dc_rt else {
            return false;
        };
        let rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        if rt.BindDC(pane.surface.mem_dc, &rc).is_err() {
            return false;
        }
        rt.BeginDraw();
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        rt.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
        if cfg.is_dock_all_elements_off() {
            return rt.EndDraw(None, None).is_ok();
        }

        let backdrop_ctx = pane.backdrop_bmp.as_ref().map(|bmp| DockBackdropCtx {
            bmp: bmp.clone(),
            bmp_w: pane.backdrop_size.0.max(1) as f32,
            bmp_h: pane.backdrop_size.1.max(1) as f32,
            mon_left: pane.mon_rect.left as f32,
            mon_top: pane.mon_rect.top as f32,
            mon_w: (pane.mon_rect.right - pane.mon_rect.left).max(1) as f32,
            mon_h: (pane.mon_rect.bottom - pane.mon_rect.top).max(1) as f32,
            canvas_left: pane.canvas_rect.left as f32,
            canvas_top: pane.canvas_rect.top as f32,
        });
        let wp_tint = if cfg.tb_match_wallpaper {
            let prof = crate::theme::resolve_wallpaper_profile(cfg);
            Some((
                prof.primary_accent,
                prof.secondary_accent,
                prof.edge_zone_rgb(cfg.mac_dock_edge),
            ))
        } else {
            None
        };
        let _backdrop_guard = bind_active_dock_backdrop_wp(
            backdrop_ctx,
            live_hw_blur,
            cfg.tint_alpha,
            cfg.w_apps.card_opacity_pct,
            wp_tint,
        );

        let br_opt = self
            .solid_brush
            .clone()
            .or_else(|| rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None).ok());
        if let Some(br) = br_opt {
            let is_vertical = matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
            let spec = resolve_shelf_spec(cfg);

            // Render stepped HUD console telemetry wing attached to shelf
            if let Some((wing_r, ref _tag, ref wing_text)) = pane.hud_wing_local {
                let (_, hud_spec) = resolve_widget_spec(cfg, TaskbarWidgetId::HudWing);
                let wing_alpha = (cfg.w_hud.plate_alpha_pct.clamp(50, 100) as f32) / 100.0;
                let use_chamfer = match cfg.w_hud.shape {
                    HudWingShape::ChamferTech => true,
                    HudWingShape::RoundedCapsule | HudWingShape::MinimalUnderline => false,
                    HudWingShape::InheritTheme => hud_spec.shape == DockShelfShape::Chamfer,
                };
                if cfg.w_hud.shape == HudWingShape::MinimalUnderline {
                    let bg_rr = D2D1_ROUNDED_RECT {
                        rect: wing_r,
                        radiusX: 3.0 * u,
                        radiusY: 3.0 * u,
                    };
                    br.SetColor(&dt_rgba(
                        hud_spec.bg_bot.0,
                        hud_spec.bg_bot.1,
                        hud_spec.bg_bot.2,
                        wing_alpha * 0.72,
                    ));
                    rt.FillRoundedRectangle(&bg_rr, &br);
                    br.SetColor(&dt_rgba(
                        hud_spec.dot_active.0,
                        hud_spec.dot_active.1,
                        hud_spec.dot_active.2,
                        0.94,
                    ));
                    rt.DrawLine(
                        Vector2 {
                            X: wing_r.left + 8.0 * u,
                            Y: wing_r.bottom - 1.2 * u,
                        },
                        Vector2 {
                            X: wing_r.right - 8.0 * u,
                            Y: wing_r.bottom - 1.2 * u,
                        },
                        &br,
                        1.8 * u,
                        None,
                    );
                } else {
                    let filled = if use_chamfer {
                        if let Some(f) = self.d2d.as_ref() {
                            if let Some(geo) = chamfer_geo(f, wing_r, 8.0 * u) {
                                br.SetColor(&dt_rgba(
                                    hud_spec.bg_bot.0,
                                    hud_spec.bg_bot.1,
                                    hud_spec.bg_bot.2,
                                    wing_alpha,
                                ));
                                rt.FillGeometry(&geo, &br, None);
                                br.SetColor(&dt_rgba(
                                    hud_spec.rim_outer.0,
                                    hud_spec.rim_outer.1,
                                    hud_spec.rim_outer.2,
                                    0.90,
                                ));
                                rt.DrawGeometry(&geo, &br, 1.25 * u, None);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if !filled {
                        let rad_w = if cfg.w_hud.shape == HudWingShape::RoundedCapsule {
                            9.0 * u
                        } else {
                            4.0 * u
                        };
                        let rr = D2D1_ROUNDED_RECT {
                            rect: wing_r,
                            radiusX: rad_w,
                            radiusY: rad_w,
                        };
                        br.SetColor(&dt_rgba(
                            hud_spec.bg_bot.0,
                            hud_spec.bg_bot.1,
                            hud_spec.bg_bot.2,
                            wing_alpha,
                        ));
                        rt.FillRoundedRectangle(&rr, &br);
                        br.SetColor(&dt_rgba(
                            hud_spec.rim_outer.0,
                            hud_spec.rim_outer.1,
                            hud_spec.rim_outer.2,
                            0.88,
                        ));
                        rt.DrawRoundedRectangle(&rr, &br, 1.2 * u, None);
                    }
                }
                let pulse = 0.65 + 0.35 * (self.dock_anim_phase * 2.2).sin().abs();
                br.SetColor(&dt_rgba(
                    hud_spec.dot_active.0,
                    hud_spec.dot_active.1,
                    hud_spec.dot_active.2,
                    pulse,
                ));
                let dot_cx = wing_r.left + 12.0 * u;
                let dot_cy = (wing_r.top + wing_r.bottom) * 0.5;
                rt.FillEllipse(
                    &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                        point: Vector2 { X: dot_cx, Y: dot_cy },
                        radiusX: 2.6 * u,
                        radiusY: 2.6 * u,
                    },
                    &br,
                );
                if let Some(ref tfm) = self.tf_mono {
                    br.SetColor(&rgba(pal.text_primary.0, pal.text_primary.1, pal.text_primary.2, 0.96));
                    let text_r = D2D_RECT_F {
                        left: wing_r.left + 19.0 * u,
                        top: wing_r.top,
                        right: wing_r.right - 12.0 * u,
                        bottom: wing_r.bottom,
                    };
                    let _ = tfm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    draw_d2d_text(rt, wing_text, tfm, &text_r, &br);
                    let _ = tfm.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                }
            }

            // Render island shelves (empty list for barless IndependentOrbs)
            let click_ripple = if pane.click_ripple_t < 1.0 {
                Some((pane.click_ripple_axis, pane.click_ripple_t))
            } else {
                None
            };
            let multi_island_tray_tinted = spec.layout == DockLayoutKind::MultiIslandBar
                && pane.island_rects_local.len() >= 2
                && cfg.w_tray.card_style == DockSlotCardStyle::InheritTheme
                && cfg.w_tray.custom_bg_rgb.is_some();
            let dock_fx_enabled = cfg.tb_show_fx
                && cfg.tb_viz_style != crate::config::TaskbarVizStyle::Off;
            let vu_tricolor = crate::taskbar_styler::is_vu_tricolor_active(cfg);
            let anchor_min = matches!(cfg.mac_dock_edge, MacDockEdge::Top | MacDockEdge::Left);
            for (island_idx, &island_r) in pane.island_rects_local.iter().enumerate() {
                if multi_island_tray_tinted && island_idx + 1 == pane.island_rects_local.len() {
                    let mut tray_cfg = cfg.clone();
                    tray_cfg.w_shelf.custom_bg_rgb = cfg.w_tray.custom_bg_rgb;
                    draw_dock_shelf_and_art_with_ripple(
                        rt,
                        self.d2d.as_ref(),
                        &br,
                        island_r,
                        &tray_cfg,
                        pal,
                        self.dock_anim_phase,
                        pane.hover_mix,
                        pane.cursor_axis_norm,
                        is_vertical,
                        u,
                        false,
                        click_ripple,
                    );
                } else {
                    draw_dock_shelf_and_art_with_ripple(
                        rt,
                        self.d2d.as_ref(),
                        &br,
                        island_r,
                        cfg,
                        pal,
                        self.dock_anim_phase,
                        pane.hover_mix,
                        pane.cursor_axis_norm,
                        is_vertical,
                        u,
                        false,
                        click_ripple,
                    );
                }
                if dock_fx_enabled {
                    let iw = (island_r.right - island_r.left).max(1.0);
                    let ih = (island_r.bottom - island_r.top).max(1.0);
                    let fx_rad = if spec.layout == DockLayoutKind::FullEdgeTaskbar {
                        0.0
                    } else {
                        match spec.shape {
                            DockShelfShape::Pill => {
                                (cfg.corner_radius as f32 * u)
                                    .clamp(0.0, 32.0 * u)
                                    .min(iw.min(ih) * 0.48)
                            }
                            DockShelfShape::Tile => (cfg.corner_radius as f32 * u)
                                .clamp(2.0 * u, 12.0 * u)
                                .min(iw.min(ih) * 0.34),
                            DockShelfShape::Chamfer => 6.0 * u,
                            DockShelfShape::FloatingZero => 0.0,
                        }
                    };
                    crate::taskbar_styler::draw_taskbar_viz_in_rect_themed(
                        rt,
                        self.d2d.as_ref(),
                        island_r.left,
                        island_r.top,
                        island_r.right,
                        island_r.bottom,
                        (island_r.left, island_r.top, iw, ih),
                        fx_rad,
                        u,
                        is_vertical,
                        anchor_min,
                        cfg.tb_viz_style,
                        cfg.tb_viz_opacity,
                        cfg.tb_viz_mirror,
                        vu_tricolor,
                        pal,
                        &self.dock_viz,
                    );
                }
            }

            // Render ONE unified photorealistic floating tray+clock capsule for barless Clean & Minimal docks
            if let Some(u_rect) = pane.unified_tray_rect_local {
                let any_tray_hov = pane.hovered_idx.and_then(|hi| self.slots.get(hi)).map(|s| {
                    matches!(
                        s,
                        DockSlotKind::HiddenTrayChevron
                            | DockSlotKind::EmojiButton
                            | DockSlotKind::TrayStatusCluster
                            | DockSlotKind::InputIndicator { .. }
                            | DockSlotKind::ClockModule { .. }
                            | DockSlotKind::TrashBin { .. }
                            | DockSlotKind::StudioLauncher
                    )
                }).unwrap_or(false);
                draw_unified_floating_tray_capsule(
                    rt,
                    self.d2d.as_ref(),
                    &br,
                    u_rect,
                    cfg.tb_theme,
                    cfg,
                    pal,
                    any_tray_hov,
                    u,
                    false,
                );
            }

            let (util_theme, util_spec) = resolve_widget_spec(cfg, TaskbarWidgetId::Utilities);
            let (_, tray_spec) = resolve_widget_spec(cfg, TaskbarWidgetId::SystemTray);
            let wp_edge_rgb =
                crate::theme::resolve_wallpaper_profile(cfg).edge_zone_rgb(cfg.mac_dock_edge);

            // Dedicated custom background pill wrapping right-side tray icons (`^`, Emoji, Wi-Fi, Volume, Battery, ENG)
            // on unified-shelf docks when `card_style == InheritTheme` and user sets `w_tray.custom_bg_rgb`.
            // (Skip when MultiIslandBar already tinted Island 1 directly with `w_tray.custom_bg_rgb`!)
            let has_custom_tray_pill = pane.unified_tray_rect_local.is_none()
                && !multi_island_tray_tinted
                && cfg.w_tray.card_style == DockSlotCardStyle::InheritTheme
                && cfg.w_tray.custom_bg_rgb.is_some();
            if has_custom_tray_pill {
                if let Some(tray_bg_rgb) = cfg.w_tray.custom_bg_rgb {
                    let mut tray_union: Option<D2D_RECT_F> = None;
                    let mut tray_hov = false;
                    for it in &pane.layout {
                        if let Some(sl) = self.slots.get(it.slot_idx) {
                            if matches!(
                                sl,
                                DockSlotKind::HiddenTrayChevron
                                    | DockSlotKind::EmojiButton
                                    | DockSlotKind::TrayStatusCluster
                                    | DockSlotKind::InputIndicator { .. }
                            ) {
                                if pane.hovered_idx == Some(it.slot_idx) {
                                    tray_hov = true;
                                }
                                tray_union = Some(match tray_union {
                                    Some(acc) => D2D_RECT_F {
                                        left: acc.left.min(it.slot_rect.left),
                                        top: acc.top.min(it.slot_rect.top),
                                        right: acc.right.max(it.slot_rect.right),
                                        bottom: acc.bottom.max(it.slot_rect.bottom),
                                    },
                                    None => it.slot_rect,
                                });
                            }
                        }
                    }
                    if let Some(ur) = tray_union {
                        let mid_y = (ur.top + ur.bottom) * 0.5;
                        let ur_h = (ur.bottom - ur.top).max(16.0 * u);
                        let ph = if is_vertical {
                            ur_h
                        } else {
                            (ur_h * 0.80).clamp(24.0 * u, ur_h)
                        };
                        let pill_r = D2D_RECT_F {
                            left: ur.left - 2.0 * u,
                            top: mid_y - ph * 0.5,
                            right: ur.right + 2.0 * u,
                            bottom: mid_y + ph * 0.5,
                        };
                        let rad = ((pill_r.bottom - pill_r.top).min(pill_r.right - pill_r.left)
                            * 0.42)
                            .clamp(6.0 * u, 16.0 * u);
                        draw_custom_pill_backdrop(
                            rt,
                            &br,
                            pill_r,
                            rad,
                            tray_bg_rgb,
                            0.88,
                            tray_hov,
                            false,
                            u,
                        );
                    }
                }
            }

            // Auto-contrast protection for shelf text, right-side tray glyphs, and utility glyphs:
            // dark charcoal glyphs NEVER disappear over dark wallpapers / low glass opacity, and
            // light glyphs NEVER disappear over bright custom pill backgrounds!
            let shelf_bg_luma = effective_dock_surface_luma(
                cfg,
                &spec,
                cfg.w_shelf.custom_bg_rgb,
                wp_edge_rgb,
                false,
            );
            let tray_bg_luma = effective_dock_surface_luma(
                cfg,
                &tray_spec,
                cfg.w_tray.custom_bg_rgb.or(cfg.w_shelf.custom_bg_rgb),
                wp_edge_rgb,
                has_custom_tray_pill || (pane.unified_tray_rect_local.is_some() && cfg.w_tray.custom_bg_rgb.is_some()),
            );
            let util_bg_luma = effective_dock_surface_luma(
                cfg,
                &util_spec,
                cfg.w_util.custom_bg_rgb.or(cfg.w_shelf.custom_bg_rgb),
                wp_edge_rgb,
                cfg.w_util.custom_bg_rgb.is_some(),
            );
            let (shelf_fg, _) = if let Some(rgb) = cfg.w_apps.custom_font_rgb {
                let c = unpack_rgb(rgb);
                (c, c)
            } else {
                ensure_readable_ink(pal.text_primary, pal.text_muted, shelf_bg_luma, false)
            };
            let (tray_fg, tray_muted) = if let Some(rgb) = cfg.w_tray.custom_icon_rgb {
                let c = unpack_rgb(rgb);
                (c, c)
            } else {
                ensure_readable_ink(pal.text_primary, pal.text_muted, tray_bg_luma, false)
            };
            let tray_accent = if let Some(rgb) = cfg.w_tray.custom_icon_rgb {
                unpack_rgb(rgb)
            } else if cfg.w_tray.custom_accent_rgb.is_some() {
                tray_spec.dot_active
            } else {
                ensure_readable_ink(tray_spec.dot_active, tray_spec.dot_active, tray_bg_luma, false).0
            };
            let (util_fg, _) = if let Some(rgb) = cfg.w_util.custom_icon_rgb {
                let c = unpack_rgb(rgb);
                (c, c)
            } else {
                ensure_readable_ink(pal.text_primary, pal.text_muted, util_bg_luma, false)
            };
            let util_dark_ink = if cfg.w_util.custom_icon_rgb.is_some() {
                rgb_luma(util_fg) < 0.45
            } else if cfg.w_util.custom_bg_rgb.is_some() {
                util_bg_luma > 0.54
            } else {
                match util_theme {
                    TaskbarTheme::OneUiLightChips => true,
                    TaskbarTheme::OneUiDarkChips => false,
                    _ => rgb_luma(util_fg) < 0.45,
                }
            };

            let draw_start_plate = (util_spec.shape != DockShelfShape::FloatingZero
                && !util_theme.is_clean_minimal())
                || util_theme == TaskbarTheme::InvisibleGhostDock;
            let draw_util_plate = (util_spec.shape != DockShelfShape::FloatingZero
                && !util_theme.is_clean_minimal())
                || util_theme == TaskbarTheme::InvisibleGhostDock;
            let inside_pill_ind = uses_inside_tile_pill_indicator(cfg.tb_theme);
            let clean_padded = cfg.tb_theme.uses_icon_pads();
            let (ico_shift_x, ico_shift_y) = if inside_pill_ind {
                match cfg.mac_dock_edge {
                    MacDockEdge::Bottom => (0.0, -2.6 * u),
                    MacDockEdge::Top => (0.0, 2.6 * u),
                    MacDockEdge::Left => (2.6 * u, 0.0),
                    MacDockEdge::Right => (-2.6 * u, 0.0),
                }
            } else {
                (0.0, 0.0)
            };

            // Render slots (dividers, custom containers, icons, inline labels, clock, indicator dots),
            // drawing magnified / hovered icons last so zoomed apps cleanly overlap unhovered neighbors.
            let mut draw_order: Vec<usize> = (0..pane.layout.len()).collect();
            let base_ref_sz = dock_cross_metrics(cfg, u).2;
            draw_order.sort_by_key(|&ord| {
                let it = &pane.layout[ord];
                let slot_ref_w = (it.slot_rect.right - it.slot_rect.left)
                    .min(it.slot_rect.bottom - it.slot_rect.top)
                    .max(1.0);
                let is_hov = pane.hovered_idx == Some(it.slot_idx);
                let is_sys = it.is_divider
                    || it.is_spacer
                    || self.slots.get(it.slot_idx).is_some_and(|sl| {
                        matches!(
                            sl,
                            DockSlotKind::ClockModule { .. }
                                | DockSlotKind::TrayStatusCluster
                                | DockSlotKind::HiddenTrayChevron
                                | DockSlotKind::EmojiButton
                                | DockSlotKind::InputIndicator { .. }
                                | DockSlotKind::UserSpacer { .. }
                        )
                    });
                let tier = if is_sys {
                    0u8
                } else if is_hov {
                    2u8
                } else if it.icon_size > slot_ref_w.min(base_ref_sz) * 1.04 {
                    1u8
                } else {
                    0u8
                };
                (tier, (it.icon_size * 100.0) as i32, ord)
            });
            // Idle shelf overlays: Breath (pulsing rim halo) and Light Sweep (moving glass glint)
            if cfg.tb_ambient_anim && shelf_r.right > shelf_r.left && shelf_r.bottom > shelf_r.top {
                match cfg.dock_idle_anim {
                    crate::config::DockIdleAnim::BreathingGlow => {
                        let pulse = (self.dock_anim_phase * 1.45).sin() * 0.5 + 0.5;
                        let rad = ((shelf_r.bottom - shelf_r.top).min(shelf_r.right - shelf_r.left) * 0.45)
                            .clamp(6.0 * u, 22.0 * u);
                        br.SetColor(&rgba(
                            pal.accent_light.0,
                            pal.accent_light.1,
                            pal.accent_light.2,
                            0.10 + pulse * 0.24,
                        ));
                        rt.DrawRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: shelf_r,
                                radiusX: rad,
                                radiusY: rad,
                            },
                            &br,
                            (1.4 + pulse * 1.1) * u,
                            None,
                        );
                    }
                    crate::config::DockIdleAnim::AuroraSweep => {
                        let sw_w = (shelf_r.right - shelf_r.left).max(1.0);
                        let sw_h = (shelf_r.bottom - shelf_r.top).max(1.0);
                        let t = (self.dock_anim_phase * 0.34).rem_euclid(1.0);
                        let band_w = (sw_w * 0.18).clamp(32.0 * u, 110.0 * u);
                        let cx_sw = shelf_r.left - band_w + t * (sw_w + band_w * 2.0);
                        rt.PushAxisAlignedClip(&shelf_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        let sheen_r = D2D_RECT_F {
                            left: cx_sw - band_w * 0.5,
                            top: shelf_r.top,
                            right: cx_sw + band_w * 0.5,
                            bottom: shelf_r.bottom,
                        };
                        let alpha_sw = if spec.light_mode_paper { 0.16 } else { 0.13 };
                        br.SetColor(&rgba(
                            pal.accent_light.0,
                            pal.accent_light.1,
                            pal.accent_light.2,
                            alpha_sw,
                        ));
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: sheen_r,
                                radiusX: sw_h * 0.35,
                                radiusY: sw_h * 0.35,
                            },
                            &br,
                        );
                        rt.PopAxisAlignedClip();
                    }
                    _ => {}
                }
            }

            let draw_now = Instant::now();
            for &ord in &draw_order {
                let item = &pane.layout[ord];
                if item.is_spacer {
                    continue;
                }
                let Some(slot) = self.slots.get(item.slot_idx) else {
                    continue;
                };
                if item.is_divider {
                    draw_dock_divider_styled(
                        rt,
                        &br,
                        item.center_x,
                        item.center_y,
                        shelf_r,
                        cfg,
                        is_vertical,
                        u,
                    );
                    continue;
                }

                let sz = item.icon_size;
                let dest = if !pane.motion_active {
                    let s_r = sz.round().max(1.0);
                    let dl = (item.center_x - s_r * 0.5).round();
                    let dt = (item.center_y - s_r * 0.5).round();
                    D2D_RECT_F {
                        left: dl,
                        top: dt,
                        right: dl + s_r,
                        bottom: dt + s_r,
                    }
                } else {
                    D2D_RECT_F {
                        left: item.center_x - sz * 0.5,
                        top: item.center_y - sz * 0.5,
                        right: item.center_x + sz * 0.5,
                        bottom: item.center_y + sz * 0.5,
                    }
                };
                let is_hov = pane.hovered_idx == Some(item.slot_idx);
                let in_unified_tray = pane.unified_tray_rect_local.is_some()
                    && matches!(
                        slot,
                        DockSlotKind::HiddenTrayChevron
                            | DockSlotKind::EmojiButton
                            | DockSlotKind::TrayStatusCluster
                            | DockSlotKind::InputIndicator { .. }
                            | DockSlotKind::ClockModule { .. }
                            | DockSlotKind::TrashBin { .. }
                            | DockSlotKind::StudioLauncher
                    );
                let slot_widget_id = match slot {
                    DockSlotKind::PinnedApp { .. } | DockSlotKind::RunningApp { .. } => {
                        TaskbarWidgetId::AppDock
                    }
                    DockSlotKind::ClockModule { .. } => TaskbarWidgetId::Clock,
                    DockSlotKind::HiddenTrayChevron
                    | DockSlotKind::EmojiButton
                    | DockSlotKind::TrayStatusCluster
                    | DockSlotKind::InputIndicator { .. } => TaskbarWidgetId::SystemTray,
                    _ => TaskbarWidgetId::Utilities,
                };
                let brand_rgb = resolve_slot_brand_rgb(slot, cfg);

                if matches!(slot, DockSlotKind::UserSpacer { .. }) {
                    // User dock spacers stay completely invisible at rest across all 90 dock themes
                    // (never drawing orb rings or app cards); subtle hover/drag handle is drawn below.
                } else if in_unified_tray {
                    if is_hov {
                        let hr = D2D_RECT_F {
                            left: item.slot_rect.left + 1.0 * u,
                            top: item.slot_rect.top + 3.0 * u,
                            right: item.slot_rect.right - 1.0 * u,
                            bottom: item.slot_rect.bottom - 3.0 * u,
                        };
                        let h_rad = ((hr.bottom - hr.top) * 0.42).min(12.0 * u);
                        br.SetColor(&if spec.light_mode_paper {
                            rgba(0, 0, 0, 0.08)
                        } else {
                            rgba(255, 255, 255, 0.12)
                        });
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: hr,
                                radiusX: h_rad,
                                radiusY: h_rad,
                            },
                            &br,
                        );
                    }
                } else {
                    draw_dock_slot_fx_styled(
                        rt,
                        self.d2d.as_ref(),
                        &br,
                        item.slot_rect,
                        item.center_x,
                        item.center_y,
                        sz,
                        shelf_r,
                        cfg,
                        slot_widget_id,
                        brand_rgb,
                        is_hov,
                        item.is_active,
                        item.has_windows,
                        item.is_flashing,
                        is_vertical,
                        self.dock_anim_phase,
                        item.slot_idx,
                        u,
                    );
                }

                let draw_inline_text = |text: &str, alpha: f32| {
                    if alpha > 0.04 && !text.is_empty() {
                        if let Some(ref tfl) = self.tf_left {
                            br.SetColor(&rgba(
                                shelf_fg.0,
                                shelf_fg.1,
                                shelf_fg.2,
                                alpha * if item.is_active || is_hov { 0.98 } else { 0.88 },
                            ));
                            let tr = D2D_RECT_F {
                                left: dest.right + 6.0 * u,
                                top: item.slot_rect.top,
                                right: item.slot_rect.right - 7.0 * u,
                                bottom: item.slot_rect.bottom,
                            };
                            if tr.right > tr.left + 12.0 * u {
                                draw_d2d_text(rt, text, tfl, &tr, &br);
                            }
                        }
                    }
                };

                let is_app_anim_slot = matches!(
                    slot,
                    DockSlotKind::PinnedApp { .. }
                        | DockSlotKind::RunningApp { .. }
                        | DockSlotKind::StartLauncher
                        | DockSlotKind::TrashBin { .. }
                        | DockSlotKind::StudioLauncher
                );
                let anim_id_key = self
                    .slot_keys
                    .get(item.slot_idx)
                    .map(String::as_str)
                    .unwrap_or("");
                let mut click_ring_t: Option<f32> = None;
                let mut click_squash: Option<(f32, f32)> = None;
                if is_app_anim_slot
                    && cfg.mac_dock_bounce
                    && cfg.dock_click_anim != crate::config::DockClickAnim::Off
                {
                    let active_el = self
                        .bounce_until
                        .get(anim_id_key)
                        .and_then(|&u_end| {
                            if u_end > draw_now {
                                let rem = (u_end - draw_now).as_secs_f32();
                                Some(((2.4 - rem).max(0.0), (rem / 2.4).clamp(0.0, 1.0)))
                            } else {
                                None
                            }
                        })
                        .or_else(|| {
                            self.pop_until.get(anim_id_key).and_then(|&u_end| {
                                if u_end > draw_now {
                                    let rem = (u_end - draw_now).as_secs_f32();
                                    Some(((0.18 - rem).max(0.0), (rem / 0.18).clamp(0.0, 1.0)))
                                } else {
                                    None
                                }
                            })
                        });
                    if let Some((t_el, env)) = active_el {
                        match cfg.dock_click_anim {
                            crate::config::DockClickAnim::PulseRipple => {
                                click_ring_t = Some((t_el * 2.1).fract());
                            }
                            crate::config::DockClickAnim::SquashPop => {
                                let wv = (t_el * 14.0).sin() * env;
                                click_squash = Some((1.0 + wv * 0.24, 1.0 - wv * 0.20));
                            }
                            _ => {}
                        }
                    }
                }

                // Distinct hover background effects per DockHoverAnim mode
                if is_app_anim_slot && !in_unified_tray {
                    match cfg.dock_hover_anim {
                        crate::config::DockHoverAnim::SpringLift if is_hov && pane.hover_mix > 0.05 => {
                            // Crisp ground shadow left on the shelf beneath the popped-up icon
                            let sh_y = if is_vertical {
                                item.center_y
                            } else if cfg.mac_dock_edge == MacDockEdge::Top {
                                shelf_r.top + (shelf_r.bottom - shelf_r.top) * 0.36
                            } else {
                                shelf_r.bottom - 7.0 * u
                            };
                            br.SetColor(&rgba(0, 0, 0, 0.34 * pane.hover_mix));
                            rt.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: Vector2 { X: item.center_x, Y: sh_y },
                                    radiusX: sz * 0.36,
                                    radiusY: (3.2 * u).max(2.0),
                                },
                                &br,
                            );
                        }
                        crate::config::DockHoverAnim::RippleGlow if is_hov && pane.hover_mix > 0.05 => {
                            // Anchored flat icon surrounded by dual expanding luminous rings
                            let (ar, ag, ab) = brand_rgb.unwrap_or(pal.accent_light);
                            let r1 = (self.dock_anim_phase * 1.15).fract();
                            let r2 = (self.dock_anim_phase * 1.15 + 0.5).fract();
                            br.SetColor(&rgba(ar, ag, ab, 0.22 * pane.hover_mix));
                            rt.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: Vector2 { X: item.center_x, Y: item.center_y },
                                    radiusX: sz * 0.62,
                                    radiusY: sz * 0.62,
                                },
                                &br,
                            );
                            for rp in [r1, r2] {
                                let rad = sz * (0.42 + rp * 0.36);
                                let a = (1.0 - rp) * 0.82 * pane.hover_mix;
                                br.SetColor(&rgba(ar, ag, ab, a));
                                rt.DrawEllipse(
                                    &D2D1_ELLIPSE {
                                        point: Vector2 { X: item.center_x, Y: item.center_y },
                                        radiusX: rad,
                                        radiusY: rad,
                                    },
                                    &br,
                                    (1.8 * u).max(1.2),
                                    None,
                                );
                            }
                        }
                        crate::config::DockHoverAnim::SubtleScale if is_hov && pane.hover_mix > 0.05 => {
                            // Cinema spotlight focus frame around the active icon
                            let (ar, ag, ab) = pal.accent_light;
                            let spot_r = D2D_RECT_F {
                                left: dest.left - 3.0 * u,
                                top: dest.top - 3.0 * u,
                                right: dest.right + 3.0 * u,
                                bottom: dest.bottom + 3.0 * u,
                            };
                            let rad = (sz * 0.28).clamp(6.0 * u, 14.0 * u);
                            br.SetColor(&rgba(ar, ag, ab, 0.20 * pane.hover_mix));
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT { rect: spot_r, radiusX: rad, radiusY: rad },
                                &br,
                            );
                            br.SetColor(&rgba(255, 255, 255, 0.62 * pane.hover_mix));
                            rt.DrawRoundedRectangle(
                                &D2D1_ROUNDED_RECT { rect: spot_r, radiusX: rad, radiusY: rad },
                                &br,
                                1.25 * u,
                                None,
                            );
                        }
                        _ => {}
                    }
                    if let Some(rp) = click_ring_t {
                        let (ar, ag, ab) = brand_rgb.unwrap_or(pal.accent_light);
                        let rad = sz * (0.46 + rp * 0.56);
                        br.SetColor(&rgba(ar, ag, ab, (1.0 - rp) * 0.88));
                        rt.DrawEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 { X: item.center_x, Y: item.center_y },
                                radiusX: rad,
                                radiusY: rad,
                            },
                            &br,
                            (2.1 * u).max(1.4),
                            None,
                        );
                    }
                }

                // Apply real 2D icon transform (Tilt rotation or Click Squash-and-Stretch)
                let mut icon_xf_pushed = false;
                if is_app_anim_slot && !in_unified_tray {
                    let mut xf = windows_numerics::Matrix3x2::identity();
                    if cfg.dock_hover_anim == crate::config::DockHoverAnim::TiltPop
                        && is_hov
                        && pane.hover_mix > 0.05
                    {
                        let deg = (self.dock_anim_phase * 7.2).sin() * 13.5 * pane.hover_mix;
                        xf = xf
                            * windows_numerics::Matrix3x2::rotation_around(
                                deg,
                                Vector2 { X: item.center_x, Y: item.center_y },
                            );
                        icon_xf_pushed = true;
                    }
                    if let Some((sx_c, sy_c)) = click_squash {
                        let t0 = windows_numerics::Matrix3x2::translation(
                            -item.center_x,
                            -item.center_y,
                        );
                        let sc_m = windows_numerics::Matrix3x2 {
                            M11: sx_c,
                            M12: 0.0,
                            M21: 0.0,
                            M22: sy_c,
                            M31: 0.0,
                            M32: 0.0,
                        };
                        let t1 = windows_numerics::Matrix3x2::translation(
                            item.center_x,
                            item.center_y,
                        );
                        xf = xf * t0 * sc_m * t1;
                        icon_xf_pushed = true;
                    }
                    if icon_xf_pushed {
                        rt.SetTransform(&xf);
                    }
                }
                let spotlight_ico_alpha = if is_app_anim_slot
                    && cfg.dock_hover_anim == crate::config::DockHoverAnim::SubtleScale
                    && pane.hover_mix > 0.05
                    && pane.hovered_idx.is_some()
                    && !is_hov
                {
                    (1.0 - 0.52 * pane.hover_mix).clamp(0.42, 1.0)
                } else {
                    1.0
                };

                match slot {
                    DockSlotKind::StartLauncher => {
                        let start_dest = if clean_padded {
                            let s_pad = sz * 0.06;
                            D2D_RECT_F {
                                left: dest.left + s_pad,
                                top: dest.top + s_pad,
                                right: dest.right - s_pad,
                                bottom: dest.bottom - s_pad,
                            }
                        } else {
                            dest
                        };
                        draw_start_badge(
                            rt,
                            &br,
                            start_dest,
                            cfg.w_util.custom_icon_rgb.map(unpack_rgb).unwrap_or(util_spec.dot_active),
                            util_spec.art == DockArtLayer::PhosphorCrt,
                            cfg.w_util.start_style,
                            draw_start_plate,
                            u,
                        );
                        draw_inline_text(&item.inline_text, item.inline_alpha);
                    }
                    DockSlotKind::SearchButton => {
                        draw_search_badge(rt, &br, dest, util_fg, util_spec.dot_active, u);
                        draw_inline_text(&item.inline_text, item.inline_alpha);
                    }
                    DockSlotKind::TaskViewButton => {
                        draw_taskview_badge(rt, &br, dest, util_fg, util_spec.dot_active, u);
                        draw_inline_text(&item.inline_text, item.inline_alpha);
                    }
                    DockSlotKind::HiddenTrayChevron => {
                        draw_hidden_tray_chevron_badge(
                            rt,
                            &br,
                            item.slot_rect,
                            tray_fg,
                            tray_accent,
                            is_hov,
                            cfg.mac_dock_edge,
                            u,
                        );
                    }
                    DockSlotKind::EmojiButton => {
                        draw_emoji_key_badge(
                            rt,
                            &br,
                            item.slot_rect,
                            tray_fg,
                            tray_accent,
                            is_hov,
                            u,
                        );
                    }
                    DockSlotKind::InputIndicator { tag } => {
                        draw_input_indicator_badge(
                            rt,
                            &br,
                            self.tf_input.as_ref().or(self.tf_clock.as_ref()).or(self.tf_mono.as_ref()),
                            self.tf_input_sub.as_ref().or(self.tf_mono.as_ref()),
                            item.slot_rect,
                            tag,
                            tray_fg,
                            tray_accent,
                            is_hov,
                            u,
                        );
                    }
                    DockSlotKind::TrayStatusCluster => {
                        let show_osd = self
                            .vol_osd_until
                            .map(|t| t > Instant::now())
                            .unwrap_or(false)
                            || self.tray_anim.vol_badge_ttl > 0.01;
                        draw_tray_cluster(
                            rt,
                            self.d2d.as_ref(),
                            &br,
                            self.tf_tray.as_ref().or(self.tf_mono.as_ref()),
                            item.slot_rect,
                            self.tray_vol_pct,
                            self.tray_vol_muted,
                            self.tray_wifi_on,
                            self.tray_wifi_signal,
                            self.tray_bat_pct,
                            self.tray_bat_charging,
                            show_osd,
                            is_hov,
                            tray_fg,
                            tray_muted,
                            tray_accent,
                            cfg,
                            &self.tray_anim,
                            self.dock_anim_phase,
                            is_vertical,
                            u,
                        );
                    }
                    DockSlotKind::ActiveAppChip { title } => {
                        let pulse = 0.68 + 0.32 * (self.dock_anim_phase * 2.0).sin().abs();
                        br.SetColor(&dt_rgba(spec.dot_active.0, spec.dot_active.1, spec.dot_active.2, pulse));
                        let dcx = item.slot_rect.left + 12.0 * u;
                        let dcy = (item.slot_rect.top + item.slot_rect.bottom) * 0.5;
                        rt.FillEllipse(
                            &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                                point: Vector2 { X: dcx, Y: dcy },
                                radiusX: 3.4 * u,
                                radiusY: 3.4 * u,
                            },
                            &br,
                        );
                        if let Some(ref tfl) = self.tf_left {
                            br.SetColor(&rgba(shelf_fg.0, shelf_fg.1, shelf_fg.2, 0.94));
                            let tr = D2D_RECT_F {
                                left: item.slot_rect.left + 21.0 * u,
                                top: item.slot_rect.top,
                                right: item.slot_rect.right - 7.0 * u,
                                bottom: item.slot_rect.bottom,
                            };
                            draw_d2d_text(rt, title, tfl, &tr, &br);
                        }
                    }
                    DockSlotKind::TrashBin { items } => {
                        let t_dest = if in_unified_tray || clean_padded {
                            let tp = sz * 0.14;
                            D2D_RECT_F {
                                left: dest.left + tp,
                                top: dest.top + tp,
                                right: dest.right - tp,
                                bottom: dest.bottom - tp,
                            }
                        } else {
                            dest
                        };
                        draw_trash_badge(rt, &br, t_dest, *items > 0, util_dark_ink, u);
                        draw_inline_text(&item.inline_text, item.inline_alpha);
                    }
                    DockSlotKind::StudioLauncher => {
                        let st_dest = if in_unified_tray || clean_padded {
                            let sp = sz * 0.14;
                            D2D_RECT_F {
                                left: dest.left + sp,
                                top: dest.top + sp,
                                right: dest.right - sp,
                                bottom: dest.bottom - sp,
                            }
                        } else {
                            dest
                        };
                        draw_studio_badge(
                            rt,
                            &br,
                            st_dest,
                            cfg.w_util.custom_icon_rgb.map(unpack_rgb).unwrap_or(pal.accent),
                            draw_util_plate,
                            util_dark_ink,
                            u,
                        );
                        draw_inline_text(&item.inline_text, item.inline_alpha);
                    }
                    DockSlotKind::ClockModule {
                        time_str,
                        date_str,
                        hour24,
                        minute,
                        second,
                    } => {
                        let slot_w = (item.slot_rect.right - item.slot_rect.left).max(16.0);
                        let slot_h = (item.slot_rect.bottom - item.slot_rect.top).max(16.0);
                        let full_clk_w = dock_clock_slot_span(cfg, u).max(16.0);
                        let full_clk_h = ((cfg.mac_dock_icon_size.clamp(24, 96) as f32) * u).max(16.0);
                        let clk_fit = (slot_w / full_clk_w).min(slot_h / full_clk_h).clamp(0.35, 1.0);
                        let fit_sz = ((cfg.mac_dock_icon_size.clamp(24, 96) as f32) * clk_fit)
                            .round()
                            .clamp(24.0, 96.0) as u8;
                        let use_fit = clk_fit < 0.96
                            && !is_vertical
                            && self.tf_clock_fit.is_some()
                            && self.tf_clock_fit_key.0 == fit_sz;
                        let fit_cfg_owned = if use_fit {
                            let mut c = cfg.clone();
                            c.mac_dock_icon_size = fit_sz;
                            Some(c)
                        } else {
                            None
                        };
                        let eff_clk_cfg = fit_cfg_owned.as_ref().unwrap_or(cfg);
                        let clock_tf = if use_fit {
                            self.tf_clock_fit.as_ref().or(self.tf_clock.as_ref()).or(self.tf_mono.as_ref())
                        } else {
                            self.tf_clock.as_ref().or(self.tf_mono.as_ref())
                        };
                        rt.PushAxisAlignedClip(&item.slot_rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        draw_dock_clock_module(
                            rt,
                            &br,
                            clock_tf,
                            item.slot_rect,
                            eff_clk_cfg,
                            pal,
                            time_str,
                            date_str,
                            *hour24,
                            *minute,
                            *second,
                            self.dock_anim_phase,
                            is_vertical,
                            u,
                        );
                        rt.PopAxisAlignedClip();
                    }
                    DockSlotKind::ShowDesktopSliver => {
                        br.SetColor(&rgba(
                            pal.rim.0,
                            pal.rim.1,
                            pal.rim.2,
                            if is_hov { 0.85 } else { 0.36 },
                        ));
                        if is_vertical {
                            rt.DrawLine(
                                Vector2 { X: item.slot_rect.left + 3.0 * u, Y: item.slot_rect.top + 1.0 * u },
                                Vector2 { X: item.slot_rect.right - 3.0 * u, Y: item.slot_rect.top + 1.0 * u },
                                &br,
                                1.1 * u,
                                None,
                            );
                        } else {
                            rt.DrawLine(
                                Vector2 { X: item.slot_rect.left + 1.5 * u, Y: item.slot_rect.top + 4.0 * u },
                                Vector2 { X: item.slot_rect.left + 1.5 * u, Y: item.slot_rect.bottom - 4.0 * u },
                                &br,
                                1.2 * u,
                                None,
                            );
                        }
                        if is_hov {
                            br.SetColor(&rgba(pal.accent_light.0, pal.accent_light.1, pal.accent_light.2, 0.22));
                            rt.FillRectangle(&item.slot_rect, &br);
                        }
                    }
                    DockSlotKind::PinnedApp { .. } | DockSlotKind::RunningApp { .. } => {
                        if cfg.w_apps.show_icons {
                            let inset_frac = (cfg.w_apps.icon_inset_pct.min(22) as f32) / 100.0;
                            let pad_i = if clean_padded {
                                sz * (inset_frac + 0.025).min(0.24)
                            } else {
                                sz * inset_frac
                            };
                            let (sx_o, sy_o) = if inside_pill_ind && item.dot_count > 0 {
                                (ico_shift_x, ico_shift_y)
                            } else {
                                (0.0, 0.0)
                            };
                            let ico_r = D2D_RECT_F {
                                left: dest.left + pad_i + sx_o,
                                top: dest.top + pad_i + sy_o,
                                right: dest.right - pad_i + sx_o,
                                bottom: dest.bottom - pad_i + sy_o,
                            };
                            if let Some(Some(bmp)) = bitmaps.get(item.slot_idx) {
                                rt.DrawBitmap(
                                    bmp,
                                    Some(&ico_r),
                                    spotlight_ico_alpha,
                                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                    None,
                                );
                            } else {
                                draw_fallback_badge(rt, &br, ico_r, u);
                            }
                            draw_inline_text(&item.inline_text, item.inline_alpha);
                        }
                    }
                    DockSlotKind::UserSpacer { pin_idx } => {
                        let is_dragging_me = self
                            .pinned_drag
                            .as_ref()
                            .is_some_and(|d| d.dragging && d.from_pin_idx == *pin_idx);
                        if is_hov || is_dragging_me {
                            let sr = item.slot_rect;
                            let pad_x = if is_vertical { 6.0 * u } else { 3.0 * u };
                            let pad_y = if is_vertical { 3.0 * u } else { 6.0 * u };
                            let pill = D2D_RECT_F {
                                left: (sr.left + pad_x).min(sr.right - 2.0 * u),
                                top: (sr.top + pad_y).min(sr.bottom - 2.0 * u),
                                right: (sr.right - pad_x).max(sr.left + 2.0 * u),
                                bottom: (sr.bottom - pad_y).max(sr.top + 2.0 * u),
                            };
                            let rad = ((pill.right - pill.left).min(pill.bottom - pill.top) * 0.45)
                                .clamp(3.0 * u, 10.0 * u);
                            let rr = D2D1_ROUNDED_RECT {
                                rect: pill,
                                radiusX: rad,
                                radiusY: rad,
                            };
                            let (fill_c, stroke_c, dot_c) = if spec.light_mode_paper {
                                (
                                    rgba(0, 0, 0, if is_dragging_me { 0.14 } else { 0.07 }),
                                    rgba(0, 0, 0, if is_dragging_me { 0.34 } else { 0.22 }),
                                    rgba(0, 0, 0, 0.45),
                                )
                            } else {
                                (
                                    rgba(255, 255, 255, if is_dragging_me { 0.16 } else { 0.08 }),
                                    rgba(255, 255, 255, if is_dragging_me { 0.40 } else { 0.24 }),
                                    rgba(255, 255, 255, 0.55),
                                )
                            };
                            br.SetColor(&fill_c);
                            rt.FillRoundedRectangle(&rr, &br);
                            br.SetColor(&stroke_c);
                            rt.DrawRoundedRectangle(&rr, &br, 1.0 * u, None);
                            br.SetColor(&dot_c);
                            let dot_r = (1.5 * u).max(1.2);
                            let step = 4.6 * u;
                            for k in [-1.0f32, 0.0, 1.0] {
                                let cx = if is_vertical {
                                    item.center_x + k * step
                                } else {
                                    item.center_x
                                };
                                let cy = if is_vertical {
                                    item.center_y
                                } else {
                                    item.center_y + k * step
                                };
                                rt.FillEllipse(
                                    &D2D1_ELLIPSE {
                                        point: Vector2 { X: cx, Y: cy },
                                        radiusX: dot_r,
                                        radiusY: dot_r,
                                    },
                                    &br,
                                );
                            }
                        }
                    }
                    DockSlotKind::Divider
                    | DockSlotKind::EndDivider
                    | DockSlotKind::IslandGap
                    | DockSlotKind::FlexSpacer => {}
                }
                if icon_xf_pushed {
                    rt.SetTransform(&windows_numerics::Matrix3x2::identity());
                }

                if cfg.mac_dock_dots
                    && cfg.w_apps.show_indicators
                    && item.dot_count > 0
                    && !matches!(slot, DockSlotKind::ActiveAppChip { .. })
                {
                    draw_dock_indicator_styled(
                        rt,
                        &br,
                        cfg,
                        brand_rgb,
                        item.slot_idx,
                        item.center_x,
                        item.center_y,
                        item.slot_rect,
                        shelf_r,
                        cfg.mac_dock_edge,
                        item.dot_count,
                        item.is_active,
                        u,
                    );
                }
            }

            // Drag-to-reorder insertion marker bar while dragging a pinned app along the rail
            if let Some(ref drag) = self.pinned_drag {
                if drag.dragging && drag.pane_hwnd == pane.hwnd {
                    let pinned_items: Vec<&DockLayoutSlot> = pane
                        .layout
                        .iter()
                        .filter(|it| self.slots.get(it.slot_idx).is_some_and(is_pinned_slot_kind))
                        .collect();
                    if !pinned_items.is_empty() {
                        let is_vert_drag = matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
                        let target_idx = drag.to_pin_idx.min(pinned_items.len().saturating_sub(1));
                        let target_it = pinned_items[target_idx];
                        let after = drag.to_pin_idx > drag.from_pin_idx;
                        br.SetColor(&rgba(255, 199, 82, 0.95));
                        let marker = if is_vert_drag {
                            let my = if after {
                                target_it.slot_rect.bottom + 1.5 * u
                            } else {
                                target_it.slot_rect.top - 1.5 * u
                            };
                            D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: shelf_r.left + 8.0 * u,
                                    top: my - 1.6 * u,
                                    right: shelf_r.right - 8.0 * u,
                                    bottom: my + 1.6 * u,
                                },
                                radiusX: 1.6 * u,
                                radiusY: 1.6 * u,
                            }
                        } else {
                            let mx = if after {
                                target_it.slot_rect.right + 1.5 * u
                            } else {
                                target_it.slot_rect.left - 1.5 * u
                            };
                            D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: mx - 1.6 * u,
                                    top: shelf_r.top + 8.0 * u,
                                    right: mx + 1.6 * u,
                                    bottom: shelf_r.bottom - 8.0 * u,
                                },
                                radiusX: 1.6 * u,
                                radiusY: 1.6 * u,
                            }
                        };
                        rt.FillRoundedRectangle(&marker, &br);
                    }
                }
            }

            // Sleek floating tooltip pill (skipped when label is already shown inline, menu is open,
            // or a vertical dock's brief hover dwell has not elapsed yet)
            let is_vert_edge = matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
            if pane.hover_mix > 0.25
                && !self.menu_open
                && !is_tray_overflow_active()
                && (!is_vert_edge || (pane.cursor_in_dock && pane.tooltip_shown_after_dwell))
            {
                if let Some(hidx) = pane.hovered_idx {
                    if let Some(hitem) = pane
                        .layout
                        .iter()
                        .find(|it| it.slot_idx == hidx && !it.is_divider && !it.is_spacer)
                    {
                        if hitem.inline_alpha < 0.45
                            && !(self.thumb_popup.visible
                                && self.thumb_owner_hwnd == pane.hwnd
                                && hitem.has_windows)
                            && !hitem.label.trim().is_empty()
                        {
                            self.draw_tooltip_pill_for_pane(
                                pane,
                                rt,
                                &br,
                                hitem,
                                shelf_r,
                                cfg,
                                cw as f32,
                                ch as f32,
                                u,
                            );
                        }
                    }
                }
            }
        }

        rt.EndDraw(None, None).is_ok()
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_tooltip_pill_for_pane(
        &self,
        pane: &DockMonitorPane,
        rt: &ID2D1DCRenderTarget,
        br: &ID2D1SolidColorBrush,
        item: &DockLayoutSlot,
        shelf_r: D2D_RECT_F,
        cfg: &AppConfig,
        cw: f32,
        ch: f32,
        u: f32,
    ) {
        let Some(ref tf) = self.tf_tip else {
            return;
        };
        let edge = cfg.mac_dock_edge;
        let fs = if self.tf_left_key.0 == 0 {
            12.0
        } else {
            self.tf_left_key.0.clamp(10, 20) as f32
        };
        let char_w = (fs * 0.60) * u;
        let pad_x = (16.0 + (fs - 10.0) * 0.9) * u;
        let max_tip_w = (186.0 + (fs - 10.0) * 11.0) * u;
        let label_w = (item.label.chars().count().clamp(4, 28) as f32 * char_w + pad_x).min(max_tip_w);
        let tip_h = (fs + 13.0) * u;
        let top_margin = 4.0 * u;
        let wing_top_l = pane.hud_wing_local.as_ref().map(|(r, _, _)| r.top).unwrap_or(shelf_r.top);
        let wing_bot_l = pane.hud_wing_local.as_ref().map(|(r, _, _)| r.bottom).unwrap_or(shelf_r.bottom);
        let tip_rect = match edge {
            MacDockEdge::Bottom => {
                let x = (item.center_x - label_w * 0.5).clamp(4.0 * u, (cw - label_w - 4.0 * u).max(4.0 * u));
                let y = (item.center_y - item.icon_size * 0.5 - tip_h - 10.0 * u)
                    .min(shelf_r.top.min(wing_top_l) - tip_h - 8.0 * u)
                    .max(top_margin);
                D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + label_w,
                    bottom: y + tip_h,
                }
            }
            MacDockEdge::Top => {
                let x = (item.center_x - label_w * 0.5).clamp(4.0 * u, (cw - label_w - 4.0 * u).max(4.0 * u));
                let y = (item.center_y + item.icon_size * 0.5 + 10.0 * u)
                    .max(shelf_r.bottom.max(wing_bot_l) + 8.0 * u)
                    .min((ch - tip_h - 4.0 * u).max(4.0 * u));
                D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + label_w,
                    bottom: y + tip_h,
                }
            }
            MacDockEdge::Left => {
                let x = (item.center_x + item.icon_size * 0.5 + 10.0 * u)
                    .max(shelf_r.right + 8.0 * u)
                    .min((cw - label_w - 4.0 * u).max(4.0 * u));
                let y = (item.center_y - tip_h * 0.5).clamp(4.0 * u, (ch - tip_h - 4.0 * u).max(4.0 * u));
                D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + label_w,
                    bottom: y + tip_h,
                }
            }
            MacDockEdge::Right => {
                let x = (item.center_x - item.icon_size * 0.5 - label_w - 10.0 * u)
                    .min(shelf_r.left - label_w - 8.0 * u)
                    .max(4.0 * u);
                let y = (item.center_y - tip_h * 0.5).clamp(4.0 * u, (ch - tip_h - 4.0 * u).max(4.0 * u));
                D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + label_w,
                    bottom: y + tip_h,
                }
            }
        };
        draw_dock_tooltip(rt, br, tf, cfg, &item.label, tip_rect, u);
    }
}

fn resolve_slot_brand_rgb(slot: &DockSlotKind, cfg: &AppConfig) -> Option<(u8, u8, u8)> {
    if let Some(rgb) = cfg.w_apps.custom_glow_rgb {
        return Some(unpack_rgb(rgb));
    }
    if !cfg.w_apps.per_app_brand_glow {
        return None;
    }
    let key = match slot {
        DockSlotKind::PinnedApp { name, path, .. } => {
            format!("{} {}", name.to_ascii_lowercase(), path.to_ascii_lowercase())
        }
        DockSlotKind::RunningApp { name, exe_path, .. } => {
            format!("{} {}", name.to_ascii_lowercase(), exe_path.to_ascii_lowercase())
        }
        _ => return None,
    };
    if key.contains("explorer") {
        Some((255, 198, 56))
    } else if key.contains("edge") {
        Some((0, 218, 245))
    } else if key.contains("whatsapp") {
        Some((42, 224, 112))
    } else if key.contains("outlook") || key.contains("olk") {
        Some((52, 156, 255))
    } else if key.contains("paint") {
        Some((72, 186, 255))
    } else if key.contains("winstore") || key.contains("windowsstore") || key.contains("store") {
        Some((255, 168, 58))
    } else if key.contains("terminal") || key.contains("wt.exe") || key.contains("powershell") || key.contains("cmd") {
        Some((178, 134, 255))
    } else if key.contains("taskmgr") || key.contains("task manager") {
        Some((64, 212, 255))
    } else if key.contains("settings") || key.contains("immersivecontrolpanel") {
        Some((124, 196, 255))
    } else if key.contains("spotify") {
        Some((30, 215, 96))
    } else if key.contains("discord") {
        Some((114, 137, 255))
    } else if key.contains("chrome") {
        Some((255, 118, 88))
    } else {
        let mut h = 2166136261u32;
        for b in key.bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(16777619);
        }
        let palette = [
            (74, 212, 255),
            (255, 114, 182),
            (94, 242, 178),
            (255, 184, 72),
            (168, 132, 255),
            (86, 238, 232),
        ];
        Some(palette[(h as usize) % palette.len()])
    }
}

fn clock_bucket(cfg: &AppConfig) -> u32 {
    let st: SYSTEMTIME = unsafe { GetLocalTime() };
    if cfg.w_clock.show_seconds {
        (st.wDay as u32) * 86400
            + (st.wHour as u32) * 3600
            + (st.wMinute as u32) * 60
            + (st.wSecond as u32)
    } else {
        (st.wDay as u32) * 1440 + (st.wHour as u32) * 60 + (st.wMinute as u32)
    }
}

fn format_top_bar_clock(cfg: &AppConfig) -> String {
    let st: SYSTEMTIME = unsafe { GetLocalTime() };
    let days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let dow = days[(st.wDayOfWeek as usize).min(6)];
    let mon = months[st.wMonth.saturating_sub(1).min(11) as usize];
    let use_24h = cfg.w_clock.use_24h.unwrap_or(cfg.widgets_24h);
    let time_part = if use_24h {
        if cfg.w_clock.show_seconds {
            format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
        } else {
            format!("{:02}:{:02}", st.wHour, st.wMinute)
        }
    } else {
        let pm = st.wHour >= 12;
        let h12 = match st.wHour % 12 {
            0 => 12,
            h => h,
        };
        if cfg.w_clock.show_seconds {
            format!("{}:{:02}:{:02} {}", h12, st.wMinute, st.wSecond, if pm { "PM" } else { "AM" })
        } else {
            format!("{}:{:02} {}", h12, st.wMinute, if pm { "PM" } else { "AM" })
        }
    };
    if cfg.w_clock.show_date {
        format!("{} {} {:02}  {}", dow, mon, st.wDay, time_part)
    } else {
        time_part
    }
}

/// Collects strictly bounded screen-space Windows 11 DWM Acrylic/Blur backdrop rectangles for
/// ANY Super-Taskbar / Virtual Dock theme when `SurfaceMode::Blur` or `SurfaceMode::Acrylic` is
/// selected (inset by 2px so native `DWMWCP_ROUND` sits 100% inside the anti-aliased rim,
/// NEVER pokes out, and NEVER extends above the dock!).
fn collect_dock_acrylic_pills(
    pane: &DockMonitorPane,
    cfg: &AppConfig,
    u: f32,
) -> Vec<AcrylicPillRect> {
    if !matches!(
        cfg.surface_mode,
        crate::config::SurfaceMode::Blur | crate::config::SurfaceMode::Acrylic
    ) {
        return Vec::new();
    }
    let spec = resolve_shelf_spec(cfg);
    let theme = cfg.tb_theme;
    let mut out = Vec::with_capacity(4);
    if spec.shape == DockShelfShape::FloatingZero || spec.layout == DockLayoutKind::IndependentOrbs {
        // Barless floating-tile themes only blur the unified right tray capsule when present
        if let Some(ur) = pane.unified_tray_rect_local {
            if matches!(
                theme,
                TaskbarTheme::SquircleFrosted
                    | TaskbarTheme::BubblesDark
                    | TaskbarTheme::BubblesLight
                    | TaskbarTheme::PillsDetached
                    | TaskbarTheme::BorderlessGhost
            ) {
                let ins = (2.0 * u).round() as i32;
                let r = RECT {
                    left: pane.canvas_rect.left + ur.left.round() as i32 + ins,
                    top: pane.canvas_rect.top + ur.top.round() as i32 + ins,
                    right: pane.canvas_rect.left + ur.right.round() as i32 - ins,
                    bottom: pane.canvas_rect.top + ur.bottom.round() as i32 - ins,
                };
                if r.right - r.left >= 12 && r.bottom - r.top >= 12 {
                    out.push(AcrylicPillRect {
                        screen_rect: r,
                        rounded: true,
                    });
                }
            }
        }
        return out;
    }

    let rounded = spec.layout != DockLayoutKind::FullEdgeTaskbar;
    let ins = if rounded { (2.0 * u).round() as i32 } else { 0 };
    for &ir in &pane.island_rects_screen {
        let r = RECT {
            left: ir.left + ins,
            top: ir.top + ins,
            right: ir.right - ins,
            bottom: ir.bottom - ins,
        };
        if r.right - r.left >= 12 && r.bottom - r.top >= 12 {
            out.push(AcrylicPillRect {
                screen_rect: r,
                rounded,
            });
        }
    }
    out
}

fn format_dock_clock(cfg: &AppConfig) -> (String, String, u32, u32, u32) {
    let st: SYSTEMTIME = unsafe { GetLocalTime() };
    let total_mins = (st.wHour as i32) * 60
        + (st.wMinute as i32)
        + (cfg.w_clock.tz_offset_half_hours as i32) * 30;
    let wrapped_mins = total_mins.rem_euclid(24 * 60);
    let h24 = (wrapped_mins / 60) as u32;
    let minute = (wrapped_mins % 60) as u32;
    let second = st.wSecond as u32;

    let use_24h = cfg.w_clock.use_24h.unwrap_or(cfg.widgets_24h);
    let time_str = if use_24h {
        if cfg.w_clock.show_seconds {
            format!("{:02}:{:02}:{:02}", h24, minute, second)
        } else {
            format!("{:02}:{:02}", h24, minute)
        }
    } else {
        let h12 = match h24 % 12 {
            0 => 12,
            v => v,
        };
        let ampm = if h24 >= 12 { "PM" } else { "AM" };
        if cfg.w_clock.show_seconds {
            format!("{}:{:02}:{:02} {}", h12, minute, second, ampm)
        } else {
            format!("{}:{:02} {}", h12, minute, ampm)
        }
    };

    let dow = match st.wDayOfWeek {
        0 => "Sun",
        1 => "Mon",
        2 => "Tue",
        3 => "Wed",
        4 => "Thu",
        5 => "Fri",
        _ => "Sat",
    };
    let date_str = if !cfg.w_clock.show_date {
        String::new()
    } else if cfg.w_clock.show_weekday {
        format!("{} {:02}/{:02}", dow, st.wMonth, st.wDay)
    } else {
        format!("{:02}/{:02}", st.wMonth, st.wDay)
    };
    (time_str, date_str, h24, minute, second)
}

fn build_unique_slot_keys(slots: &[DockSlotKind]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::with_capacity(slots.len());
    slots
        .iter()
        .map(|s| {
            let base = slot_id_key(s);
            let n = seen.entry(base.clone()).or_insert(0);
            *n += 1;
            if *n == 1 {
                base
            } else {
                format!("{}#{}", base, *n)
            }
        })
        .collect()
}

fn slot_id_key(s: &DockSlotKind) -> String {
    match s {
        DockSlotKind::StartLauncher => "sys:start".to_string(),
        DockSlotKind::SearchButton => "sys:search".to_string(),
        DockSlotKind::TaskViewButton => "sys:taskview".to_string(),
        DockSlotKind::HiddenTrayChevron => "sys:hidden_tray".to_string(),
        DockSlotKind::EmojiButton => "sys:emoji".to_string(),
        DockSlotKind::TrayStatusCluster => "sys:tray".to_string(),
        DockSlotKind::InputIndicator { .. } => "sys:input".to_string(),
        DockSlotKind::ActiveAppChip { .. } => "sys:active".to_string(),
        DockSlotKind::TrashBin { .. } => "sys:trash".to_string(),
        DockSlotKind::StudioLauncher => "sys:studio".to_string(),
        DockSlotKind::ClockModule { .. } => "sys:clock".to_string(),
        DockSlotKind::ShowDesktopSliver => "sys:show_desktop".to_string(),
        DockSlotKind::Divider => "sys:div1".to_string(),
        DockSlotKind::EndDivider => "sys:div2".to_string(),
        DockSlotKind::IslandGap => "sys:island_gap".to_string(),
        DockSlotKind::FlexSpacer => "sys:flex_spacer".to_string(),
        DockSlotKind::PinnedApp { path, .. } => format!("pin:{}", path.to_ascii_lowercase()),
        DockSlotKind::UserSpacer { pin_idx } => format!("spacer:{}", pin_idx),
        DockSlotKind::RunningApp { key, .. } => format!("run:{}", key),
    }
}

fn slot_meta(s: &DockSlotKind, fg_hwnd: HWND) -> (String, usize, bool) {
    match s {
        DockSlotKind::StartLauncher => ("Start / Apps".to_string(), 0, false),
        DockSlotKind::SearchButton => ("Search Windows".to_string(), 0, false),
        DockSlotKind::TaskViewButton => ("Task View / Desktops".to_string(), 0, false),
        DockSlotKind::HiddenTrayChevron => ("Show Hidden Icons".to_string(), 0, false),
        DockSlotKind::EmojiButton => ("Emoji & Symbols".to_string(), 0, false),
        DockSlotKind::TrayStatusCluster => ("Quick Settings & Volume".to_string(), 0, false),
        DockSlotKind::InputIndicator { tag } => {
            (format!("Input Language: {}", tag.replace('\n', " ")), 0, false)
        }
        DockSlotKind::ActiveAppChip { title } => (title.clone(), 0, true),
        DockSlotKind::TrashBin { items } => (
            if *items > 0 {
                format!("Trash ({} items)", items)
            } else {
                "Trash (Empty)".to_string()
            },
            0,
            false,
        ),
        DockSlotKind::StudioLauncher => ("Autumn Studio".to_string(), 0, false),
        DockSlotKind::ClockModule { time_str, date_str, .. } => {
            (format!("{} • {}", time_str, date_str), 0, false)
        }
        DockSlotKind::ShowDesktopSliver => ("Show Desktop".to_string(), 0, false),
        DockSlotKind::PinnedApp { name, windows, .. } => {
            let active = windows.iter().any(|w| w.hwnd == fg_hwnd);
            (name.clone(), windows.len(), active)
        }
        DockSlotKind::UserSpacer { .. } => ("Dock Spacer (Drag or Right-Click)".to_string(), 0, false),
        DockSlotKind::RunningApp { name, windows, .. } => {
            let active = windows.iter().any(|w| w.hwnd == fg_hwnd);
            (name.clone(), windows.len(), active)
        }
        DockSlotKind::Divider
        | DockSlotKind::EndDivider
        | DockSlotKind::IslandGap
        | DockSlotKind::FlexSpacer => (String::new(), 0, false),
    }
}

fn canonical_exe_name(path: &str) -> String {
    Path::new(path.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn normalize_exe_alias(exe: &str) -> String {
    match exe {
        "wt.exe" => "windowsterminal.exe".to_string(),
        other => other.to_string(),
    }
}

fn running_launch_target(exe_path: &str, windows: &[WinEntry]) -> String {
    if let Some(w) = windows.first().filter(|w| !w.aumid.is_empty()) {
        let low = exe_path.to_ascii_lowercase();
        if exe_path.is_empty()
            || low.starts_with("shell:")
            || low.contains("\\windowsapps\\")
            || canonical_exe_name(exe_path) == "applicationframehost.exe"
        {
            return format!("shell:AppsFolder\\{}", w.aumid);
        }
    }
    if !exe_path.is_empty() {
        exe_path.to_string()
    } else {
        windows.first().map(|w| w.exe_path.clone()).unwrap_or_default()
    }
}

fn aumid_from_pin_path(path: &str) -> String {
    let t = path.trim();
    if t.len() > 17 && t[..17].eq_ignore_ascii_case("shell:appsfolder\\") {
        t[17..].trim().to_string()
    } else if t.eq_ignore_ascii_case("ms-settings:") {
        "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".to_string()
    } else {
        String::new()
    }
}

fn aumid_family(aumid: &str) -> String {
    aumid
        .split('!')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn window_matches_pinned(pin_name: &str, pin_path: &str, target_exe: &str, w: &WinEntry) -> bool {
    let pin_aumid = aumid_from_pin_path(pin_path);
    let wkey = normalize_exe_alias(&canonical_exe_name(&w.exe_path));
    if !pin_aumid.is_empty() {
        if !w.aumid.is_empty() {
            if pin_aumid.eq_ignore_ascii_case(&w.aumid) {
                return true;
            }
            let pf = aumid_family(&pin_aumid);
            if !pf.is_empty() && pf == aumid_family(&w.aumid) {
                return true;
            }
        }
        let pf = aumid_family(&pin_aumid);
        let mapped_match = match wkey.as_str() {
            "mspaint.exe" => pf.starts_with("microsoft.paint_"),
            "olk.exe" | "outlook.exe" => pf.starts_with("microsoft.outlookforwindows_"),
            "whatsapp.exe" => pf.starts_with("5319275a.whatsappdesktop_"),
            "windowsterminal.exe" => pf.starts_with("microsoft.windowsterminal_"),
            "systemsettings.exe" => pf.starts_with("windows.immersivecontrolpanel_"),
            "winstore.app.exe" => pf.starts_with("microsoft.windowsstore_"),
            "calculatorapp.exe" => pf.starts_with("microsoft.windowscalculator_"),
            _ => false,
        };
        if mapped_match {
            return true;
        }
    }
    let match_key = canonical_match_key(pin_name, pin_path, target_exe);
    !match_key.is_empty() && !wkey.is_empty() && wkey == match_key
}

fn canonical_match_key(name: &str, path: &str, resolved_target: &str) -> String {
    let tgt = normalize_exe_alias(&canonical_exe_name(resolved_target));
    if !tgt.is_empty() && tgt.ends_with(".exe") {
        return tgt;
    }
    let direct = normalize_exe_alias(&canonical_exe_name(path));
    if !direct.is_empty() && direct.ends_with(".exe") {
        return direct;
    }
    let low = name.trim().to_ascii_lowercase();
    let plow = path.trim().to_ascii_lowercase();
    if low.contains("explorer") || plow.contains("explorer") {
        "explorer.exe".to_string()
    } else if low.contains("edge") || plow.contains("edge") {
        "msedge.exe".to_string()
    } else if low.contains("chrome") {
        "chrome.exe".to_string()
    } else if low.contains("firefox") {
        "firefox.exe".to_string()
    } else if low.contains("terminal") || plow.ends_with("wt.exe") {
        "windowsterminal.exe".to_string()
    } else if low.contains("settings") || plow == "ms-settings:" {
        "systemsettings.exe".to_string()
    } else if low.contains("code") {
        "code.exe".to_string()
    } else {
        low
    }
}

fn shell_display_name(parsing_path: &str) -> Option<String> {
    if parsing_path.is_empty() {
        return None;
    }
    unsafe {
        let wide = to_wide(parsing_path);
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let pw = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = pw.to_string().ok();
        CoTaskMemFree(Some(pw.0 as *const c_void));
        s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    }
}

fn pretty_app_name(exe_path: &str, title: &str, aumid: &str) -> String {
    let exe = canonical_exe_name(exe_path);
    match exe.as_str() {
        "explorer.exe" => return "File Explorer".to_string(),
        "msedge.exe" => return "Microsoft Edge".to_string(),
        "chrome.exe" => return "Google Chrome".to_string(),
        "windowsterminal.exe" | "wt.exe" => return "Terminal".to_string(),
        "systemsettings.exe" => return "Settings".to_string(),
        "winstore.app.exe" => return "Microsoft Store".to_string(),
        "calculatorapp.exe" => return "Calculator".to_string(),
        "mspaint.exe" => return "Paint".to_string(),
        "code.exe" => return "VS Code".to_string(),
        "whatsapp.exe" => return "WhatsApp".to_string(),
        "olk.exe" | "outlook.exe" => return "Outlook".to_string(),
        _ => {}
    }
    let low_exe = exe_path.to_ascii_lowercase();
    if !aumid.is_empty()
        && (exe_path.is_empty()
            || low_exe.starts_with("shell:")
            || low_exe.contains("\\windowsapps\\")
            || exe == "applicationframehost.exe")
    {
        if let Some(disp) = shell_display_name(&format!("shell:AppsFolder\\{}", aumid)) {
            return disp;
        }
    }
    if !exe_path.is_empty() && !low_exe.starts_with("shell:") && exe != "applicationframehost.exe" {
        if let Some(stem) = Path::new(exe_path).file_stem().and_then(|s| s.to_str()) {
            if !stem.is_empty() {
                let mut chars = stem.chars();
                if let Some(c) = chars.next() {
                    return format!("{}{}", c.to_uppercase(), chars.as_str());
                }
            }
        }
    }
    let t = title.trim();
    if t.chars().count() > 26 {
        t.chars().take(24).collect::<String>() + ".."
    } else if !t.is_empty() {
        t.to_string()
    } else {
        "App".to_string()
    }
}

fn is_explorer_folder_window(hwnd: HWND) -> bool {
    let mut cls = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut cls) };
    if len <= 0 {
        return false;
    }
    let c = String::from_utf16_lossy(&cls[..len as usize]);
    c == "CabinetWClass"
}

fn query_process_exe(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(hproc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 520];
        let mut sz = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            hproc,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut sz,
        )
        .is_ok();
        let _ = CloseHandle(hproc);
        if ok && sz > 0 {
            String::from_utf16_lossy(&buf[..sz as usize])
        } else {
            String::new()
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetApplicationUserModelId(
        hprocess: HANDLE,
        application_user_model_id_length: *mut u32,
        application_user_model_id: PWSTR,
    ) -> u32;
}

fn query_process_aumid(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(hproc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let rc = GetApplicationUserModelId(hproc, &mut len, PWSTR(buf.as_mut_ptr()));
        let _ = CloseHandle(hproc);
        if rc == 0 && len > 1 {
            let s_len = (len as usize).saturating_sub(1).min(buf.len());
            String::from_utf16_lossy(&buf[..s_len]).trim().to_string()
        } else {
            String::new()
        }
    }
}

fn query_window_aumid(hwnd: HWND) -> String {
    const PKEY_AUMID: PROPERTYKEY = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
        pid: 5,
    };
    unsafe {
        let Ok(ps) = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd) else {
            return String::new();
        };
        let Ok(mut pv) = ps.GetValue(&PKEY_AUMID) else {
            return String::new();
        };
        let aumid = if let Ok(pw) = PropVariantToStringAlloc(&pv) {
            let s = pw.to_string().unwrap_or_default().trim().to_string();
            CoTaskMemFree(Some(pw.0 as *const c_void));
            s
        } else {
            String::new()
        };
        let _ = PropVariantClear(&mut pv);
        aumid
    }
}

fn resolve_uwp_child(frame_hwnd: HWND, frame_pid: u32) -> Option<(HWND, u32, String)> {
    struct Ctx {
        frame_pid: u32,
        found: Option<(HWND, u32, String)>,
    }
    unsafe extern "system" fn child_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp.0 as *mut Ctx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 && pid != ctx.frame_pid {
            let exe = query_process_exe(pid);
            if !exe.is_empty() {
                ctx.found = Some((hwnd, pid, exe));
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut ctx = Ctx {
        frame_pid,
        found: None,
    };
    unsafe {
        let _ = EnumChildWindows(
            Some(frame_hwnd),
            Some(child_cb),
            LPARAM((&mut ctx as *mut Ctx) as isize),
        );
    }
    ctx.found
}

fn collect_running_windows(
    proc_cache: &mut HashMap<u32, (String, String)>,
    hwnd_aumid_cache: &mut HashMap<isize, String>,
) -> Vec<WinEntry> {
    if proc_cache.len() > 128 {
        proc_cache.clear();
    }
    if hwnd_aumid_cache.len() > 256 {
        hwnd_aumid_cache.clear();
    }
    let mut out = Vec::new();
    unsafe {
        struct EnumCtx<'a> {
            own_pid: u32,
            proc_cache: &'a mut HashMap<u32, (String, String)>,
            hwnd_aumid_cache: &'a mut HashMap<isize, String>,
            out: &'a mut Vec<WinEntry>,
        }
        unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
            let ctx = &mut *(lp.0 as *mut EnumCtx<'_>);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            const WS_EX_TOOLWINDOW_FLAG: u32 = 0x0000_0080;
            const WS_EX_APPWINDOW_FLAG: u32 = 0x0004_0000;
            const WS_EX_NOACTIVATE_FLAG: u32 = 0x0800_0000;
            if (ex & WS_EX_TOOLWINDOW_FLAG) != 0 {
                return BOOL(1);
            }
            if (ex & WS_EX_NOACTIVATE_FLAG) != 0 && (ex & WS_EX_APPWINDOW_FLAG) == 0 {
                return BOOL(1);
            }
            let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
            if !owner.0.is_null() && (ex & WS_EX_APPWINDOW_FLAG) == 0 {
                return BOOL(1);
            }
            let mut cloaked = 0u32;
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut c_void,
                size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked != 0
            {
                return BOOL(1);
            }
            if !IsIconic(hwnd).as_bool() {
                let mut rc = RECT::default();
                if GetWindowRect(hwnd, &mut rc).is_err()
                    || (rc.right - rc.left) <= 2
                    || (rc.bottom - rc.top) <= 2
                {
                    return BOOL(1);
                }
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == ctx.own_pid {
                return BOOL(1);
            }
            let mut cls_buf = [0u16; 96];
            let cls_len = GetClassNameW(hwnd, &mut cls_buf);
            let cls = if cls_len > 0 {
                String::from_utf16_lossy(&cls_buf[..cls_len as usize])
            } else {
                String::new()
            };
            if matches!(
                cls.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "Windows.UI.Core.CoreWindow"
                    | "ApplicationManager_DesktopShellWindow"
                    | "ForegroundStaging"
            ) {
                return BOOL(1);
            }
            let tlen = GetWindowTextLengthW(hwnd);
            if tlen <= 0 {
                return BOOL(1);
            }
            let mut tbuf = vec![0u16; (tlen as usize).saturating_add(2)];
            let got = GetWindowTextW(hwnd, &mut tbuf);
            let title = if got > 0 {
                String::from_utf16_lossy(&tbuf[..got as usize]).trim().to_string()
            } else {
                String::new()
            };
            if title.is_empty() {
                return BOOL(1);
            }

            let (mut exe_path, mut aumid) = if let Some((c_exe, c_aum)) = ctx.proc_cache.get(&pid) {
                (c_exe.clone(), c_aum.clone())
            } else {
                let p_exe = query_process_exe(pid);
                let p_aum = query_process_aumid(pid);
                if !p_exe.is_empty() || !p_aum.is_empty() {
                    ctx.proc_cache.insert(pid, (p_exe.clone(), p_aum.clone()));
                }
                (p_exe, p_aum)
            };
            let hw_raw = hwnd.0 as isize;
            let mut icon_hwnd = hwnd;
            if canonical_exe_name(&exe_path) == "applicationframehost.exe" {
                let win_aum = if let Some(cached) = ctx.hwnd_aumid_cache.get(&hw_raw) {
                    cached.clone()
                } else {
                    let q = query_window_aumid(hwnd);
                    ctx.hwnd_aumid_cache.insert(hw_raw, q.clone());
                    q
                };
                if !win_aum.is_empty() {
                    aumid = win_aum;
                }
                if let Some((child_hw, child_pid, child_exe)) = resolve_uwp_child(hwnd, pid) {
                    exe_path = child_exe;
                    icon_hwnd = child_hw;
                    if aumid.is_empty() {
                        aumid = query_process_aumid(child_pid);
                    }
                } else if !aumid.is_empty() {
                    exe_path = format!("shell:AppsFolder\\{}", aumid);
                } else if title.eq_ignore_ascii_case("settings") {
                    exe_path = r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe".to_string();
                    aumid = "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".to_string();
                } else {
                    exe_path = String::new();
                }
            } else if aumid.is_empty() {
                aumid = if let Some(cached) = ctx.hwnd_aumid_cache.get(&hw_raw) {
                    cached.clone()
                } else {
                    let q = query_window_aumid(hwnd);
                    ctx.hwnd_aumid_cache.insert(hw_raw, q.clone());
                    q
                };
            }
            if canonical_exe_name(&exe_path) == "textinputhost.exe" {
                return BOOL(1);
            }

            ctx.out.push(WinEntry {
                hwnd,
                title,
                exe_path,
                aumid,
                icon_hwnd,
                is_iconic: IsIconic(hwnd).as_bool(),
            });
            BOOL(1)
        }
        let mut ctx = EnumCtx {
            own_pid: std::process::id(),
            proc_cache,
            hwnd_aumid_cache,
            out: &mut out,
        };
        let _ = EnumWindows(Some(cb), LPARAM((&mut ctx as *mut EnumCtx<'_>) as isize));
    }
    out
}

unsafe fn load_window_bitmap(
    wic: &IWICImagingFactory,
    rt: &ID2D1DCRenderTarget,
    win: &WinEntry,
) -> Option<ID2D1Bitmap> {
    // 0. Packaged / Microsoft Store / UWP apps render official high-res logos via shell:AppsFolder\<AUMID>
    if !win.aumid.is_empty() {
        let uri = format!("shell:AppsFolder\\{}", win.aumid);
        if let Some(bmp) = load_app_bitmap_for_path(wic, rt, &uri, false) {
            return Some(bmp);
        }
    }

    // 1. Try crisp full-bleed PE icon for standard Win32 executables first (avoids Windows Shell's
    //    256x256 translucent box around legacy 32x32/48x48 icons like ColorConsole & portable tools)
    let low_exe = win.exe_path.to_ascii_lowercase();
    if low_exe.starts_with("shell:") {
        if let Some(bmp) = load_app_bitmap_for_path(wic, rt, &win.exe_path, false) {
            return Some(bmp);
        }
    } else if !is_uwp_or_pwa_host(&win.exe_path, "") {
        if let Some(hicon) = extract_pe_icon_hicon(&win.exe_path, 0) {
            let bmp = hicon_to_d2d(wic, rt, hicon);
            let _ = DestroyIcon(hicon);
            if bmp.is_some() {
                return bmp;
            }
        }
        let wide = to_wide(&win.exe_path);
        if let Ok(factory) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(
            PCWSTR(wide.as_ptr()),
            None,
        ) {
            for flags in [SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK, SIIGBF_BIGGERSIZEOK] {
                if let Ok(hbm) = factory.GetImage(SIZE { cx: 128, cy: 128 }, flags) {
                    let bmp = wic
                        .CreateBitmapFromHBITMAP(hbm, HPALETTE::default(), WICBitmapUseAlpha)
                        .ok()
                        .and_then(|wb| {
                            let src: IWICBitmapSource = wb.into();
                            wic_src_to_d2d(wic, rt, &src, false)
                        });
                    let _ = DeleteObject(HGDIOBJ(hbm.0));
                    if bmp.is_some() {
                        return bmp;
                    }
                }
            }
        }
    }

    // 2. Try runtime HICON (handles Electron / custom-branded windows cleanly)
    let targets: &[(HWND, bool)] = &[
        (win.hwnd, true),
        (win.icon_hwnd, win.icon_hwnd != win.hwnd && !win.icon_hwnd.0.is_null()),
    ];
    for &(target_hw, run) in targets {
        if !run || target_hw.0.is_null() {
            continue;
        }
        for idx in [GCLP_HICON, GCLP_HICONSM] {
            let hico_raw = GetClassLongPtrW(target_hw, idx);
            if hico_raw != 0 {
                let hicon = HICON(hico_raw as *mut c_void);
                if let Some(bmp) = hicon_to_d2d(wic, rt, hicon) {
                    return Some(bmp);
                }
            }
        }
        for flag in [ICON_BIG, ICON_SMALL2] {
            let mut hico_raw = 0usize;
            let ok = SendMessageTimeoutW(
                target_hw,
                WM_GETICON,
                WPARAM(flag as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                15,
                Some(&mut hico_raw),
            );
            if ok.0 != 0 && hico_raw != 0 {
                let hicon = HICON(hico_raw as *mut c_void);
                if let Some(bmp) = hicon_to_d2d(wic, rt, hicon) {
                    return Some(bmp);
                }
            }
        }
    }

    // 3. Final fallback via SHGetFileInfoW / shell item on exe path
    if !win.exe_path.is_empty() && !low_exe.starts_with("shell:") {
        let wide = to_wide(&win.exe_path);
        let mut shfi = SHFILEINFOW::default();
        if SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
        ) != 0
            && !shfi.hIcon.is_invalid()
        {
            let bmp = hicon_to_d2d(wic, rt, shfi.hIcon);
            let _ = DestroyIcon(shfi.hIcon);
            if bmp.is_some() {
                return bmp;
            }
        }
        if let Ok(factory) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(
            PCWSTR(wide.as_ptr()),
            None,
        ) {
            if let Ok(hbm) = factory.GetImage(SIZE { cx: 128, cy: 128 }, SIIGBF(0)) {
                let bmp = wic
                    .CreateBitmapFromHBITMAP(hbm, HPALETTE::default(), WICBitmapUseAlpha)
                    .ok()
                    .and_then(|wb| {
                        let src: IWICBitmapSource = wb.into();
                        wic_src_to_d2d(wic, rt, &src, false)
                    });
                let _ = DeleteObject(HGDIOBJ(hbm.0));
                if bmp.is_some() {
                    return bmp;
                }
            }
        }
    }
    None
}

fn resolve_custom_icon_for_candidates(cfg: &AppConfig, candidates: &[&str]) -> String {
    for &c in candidates {
        if let Some(p) = cfg.get_dock_custom_icon(c) {
            if !p.is_empty() && Path::new(p).exists() {
                return p.to_string();
            }
        }
    }
    String::new()
}

unsafe fn wic_src_to_pbgra(
    wic: &IWICImagingFactory,
    src: &IWICBitmapSource,
) -> Option<(u32, u32, Vec<u8>)> {
    let converter = wic.CreateFormatConverter().ok()?;
    converter
        .Initialize(
            src,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
    let mut w = 0u32;
    let mut h = 0u32;
    if converter.GetSize(&mut w, &mut h).is_err() || w == 0 || h == 0 || w > 512 || h > 512 {
        return None;
    }
    let stride = w * 4;
    let mut buf = vec![0u8; (stride * h) as usize];
    converter.CopyPixels(std::ptr::null(), stride, &mut buf).ok()?;
    Some(trim_transparent_icon_pbgra(w, h, buf))
}

fn is_uwp_or_pwa_host(exe_path: &str, aumid: &str) -> bool {
    let low_exe = exe_path.to_ascii_lowercase();
    let low_aumid = aumid.to_ascii_lowercase();
    low_exe.is_empty()
        || low_exe.starts_with("shell:")
        || low_exe.contains("\\windowsapps\\")
        || low_exe.ends_with("\\wt.exe")
        || low_exe.ends_with("\\applicationframehost.exe")
        || low_exe.ends_with("_proxy.exe")
        || low_exe.ends_with("\\wwahost.exe")
        || low_exe.ends_with("\\systemsettings.exe")
        || low_aumid.contains("_crx_")
        || (low_aumid.contains('!') && low_aumid.contains('_'))
}

fn expand_windows_env_vars(raw: &str) -> String {
    if !raw.contains('%') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(rel_end) = raw[i + 1..].find('%') {
                let var = &raw[i + 1..i + 1 + rel_end];
                if !var.is_empty() {
                    if let Ok(val) = std::env::var(var) {
                        out.push_str(&val);
                        i += rel_end + 2;
                        continue;
                    }
                }
            }
        }
        if let Some(ch) = raw[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn is_pe_icon_container(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    if low.starts_with("shell:") || low.contains("\\windowsapps\\") {
        return false;
    }
    matches!(
        Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("exe" | "dll" | "ico" | "cpl" | "icl" | "mun" | "scr")
    )
}

unsafe fn extract_pe_icon_hicon(path: &str, icon_index: i32) -> Option<HICON> {
    if !is_pe_icon_container(path) || !Path::new(path).exists() {
        return None;
    }
    let wide = to_wide(path);
    if wide.len() > 260 {
        return None;
    }
    let mut path_buf = [0u16; 260];
    path_buf[..wide.len()].copy_from_slice(&wide);
    let mut icons = [HICON::default(); 1];
    let mut icon_id = 0u32;
    let extracted = PrivateExtractIconsW(
        &path_buf,
        icon_index,
        256,
        256,
        Some(&mut icons),
        Some(&mut icon_id),
        0,
    );
    if extracted != 0 && extracted != u32::MAX && !icons[0].is_invalid() {
        Some(icons[0])
    } else {
        None
    }
}

unsafe fn extract_pe_icon_pbgra(
    wic: &IWICImagingFactory,
    path: &str,
    icon_index: i32,
) -> Option<(u32, u32, Vec<u8>)> {
    let hicon = extract_pe_icon_hicon(path, icon_index)?;
    let res = wic
        .CreateBitmapFromHICON(hicon)
        .ok()
        .and_then(|wb| {
            let src: IWICBitmapSource = wb.into();
            wic_src_to_pbgra(wic, &src)
        });
    let _ = DestroyIcon(hicon);
    res
}

unsafe fn extract_lnk_pe_icon_pbgra(
    wic: &IWICImagingFactory,
    lnk_path: &str,
) -> Option<(u32, u32, Vec<u8>)> {
    if !lnk_path.to_ascii_lowercase().ends_with(".lnk") || !Path::new(lnk_path).exists() {
        return None;
    }
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let pf: IPersistFile = link.cast().ok()?;
    let wide = to_wide(lnk_path);
    pf.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;

    let mut ico_buf = [0u16; 260];
    let mut ico_idx = 0i32;
    if link.GetIconLocation(&mut ico_buf, &mut ico_idx).is_ok() {
        let len = ico_buf.iter().position(|&c| c == 0).unwrap_or(ico_buf.len());
        let raw_ico = String::from_utf16_lossy(&ico_buf[..len]).trim().to_string();
        if !raw_ico.is_empty() {
            let expanded = expand_windows_env_vars(&raw_ico);
            if let Some(px) = extract_pe_icon_pbgra(wic, &expanded, ico_idx) {
                return Some(px);
            }
        }
    }

    let mut tgt_buf = [0u16; 260];
    let mut fd = WIN32_FIND_DATAW::default();
    if link
        .GetPath(&mut tgt_buf, &mut fd, SLGP_RAWPATH.0 as u32)
        .is_ok()
    {
        let len = tgt_buf.iter().position(|&c| c == 0).unwrap_or(tgt_buf.len());
        let raw_tgt = String::from_utf16_lossy(&tgt_buf[..len]).trim().to_string();
        if !raw_tgt.is_empty() {
            let expanded = expand_windows_env_vars(&raw_tgt);
            if let Some(px) = extract_pe_icon_pbgra(wic, &expanded, 0) {
                return Some(px);
            }
        }
    }
    None
}

unsafe fn shell_path_to_pbgra(
    wic: &IWICImagingFactory,
    parsing_path: &str,
) -> Option<(u32, u32, Vec<u8>)> {
    if parsing_path.is_empty() {
        return None;
    }
    let low_p = parsing_path.to_ascii_lowercase();
    if low_p.ends_with(".lnk") {
        if let Some(px) = extract_lnk_pe_icon_pbgra(wic, parsing_path) {
            return Some(px);
        }
    } else if is_pe_icon_container(parsing_path) {
        if let Some(px) = extract_pe_icon_pbgra(wic, parsing_path, 0) {
            return Some(px);
        }
    }
    let wide = to_wide(parsing_path);
    if let Ok(factory) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(
        PCWSTR(wide.as_ptr()),
        None,
    ) {
        let is_shell_uri = parsing_path.to_ascii_lowercase().starts_with("shell:");
        let flag_order = if is_shell_uri {
            [
                SIIGBF_BIGGERSIZEOK,
                SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
                SIIGBF(0),
            ]
        } else {
            [
                SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
                SIIGBF_BIGGERSIZEOK,
                SIIGBF(0),
            ]
        };
        for flags in flag_order {
            if let Ok(hbm) = factory.GetImage(SIZE { cx: 256, cy: 256 }, flags) {
                let res = wic
                    .CreateBitmapFromHBITMAP(hbm, HPALETTE::default(), WICBitmapUseAlpha)
                    .ok()
                    .and_then(|wb| {
                        let src: IWICBitmapSource = wb.into();
                        wic_src_to_pbgra(wic, &src)
                    });
                let _ = DeleteObject(HGDIOBJ(hbm.0));
                if res.is_some() {
                    return res;
                }
            }
        }
    }
    if !parsing_path.to_ascii_lowercase().starts_with("shell:") {
        let mut shfi = SHFILEINFOW::default();
        if SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
        ) != 0
            && !shfi.hIcon.is_invalid()
        {
            let res = wic
                .CreateBitmapFromHICON(shfi.hIcon)
                .ok()
                .and_then(|wb| {
                    let src: IWICBitmapSource = wb.into();
                    wic_src_to_pbgra(wic, &src)
                });
            let _ = DestroyIcon(shfi.hIcon);
            if res.is_some() {
                return res;
            }
        }
    }
    None
}

unsafe fn decode_dock_icon_pbgra(
    wic: &IWICImagingFactory,
    req: &DockIconReq,
) -> Option<(u32, u32, Vec<u8>)> {
    // 0. User-chosen custom icon override (.ico/.png/.jpg/.bmp/.webp/.exe)
    if !req.custom_icon_path.is_empty() {
        if let Some(px) = load_custom_icon_file_pbgra(wic, &req.custom_icon_path) {
            return Some(px);
        }
    }
    // 1. Standard Win32 desktop executable / .lnk PE icon FIRST (prevents Firefox & ColorConsole
    //    from getting shrunk inside a 256x256 Start-tile or SHIL_JUMBO translucent box via AUMID)
    let win32_exe = if !req.exe_path.is_empty() {
        req.exe_path.as_str()
    } else {
        req.target_exe.as_str()
    };
    if !is_uwp_or_pwa_host(win32_exe, &req.aumid) {
        if req.is_pinned && req.app_path.to_ascii_lowercase().ends_with(".lnk") {
            if let Some(px) = extract_lnk_pe_icon_pbgra(wic, &req.app_path) {
                return Some(px);
            }
        }
        if let Some(px) = extract_pe_icon_pbgra(wic, win32_exe, 0) {
            return Some(px);
        }
    }
    // 2. Official Store/UWP/PWA AppsFolder logo via AUMID
    if !req.aumid.is_empty() {
        let uri = format!("shell:AppsFolder\\{}", req.aumid);
        if let Some(px) = shell_path_to_pbgra(wic, &uri) {
            return Some(px);
        }
    }
    // 3. High-res exe shell icon (non-WindowsApps)
    let low_exe = req.exe_path.to_ascii_lowercase();
    if low_exe.starts_with("shell:") {
        if let Some(px) = shell_path_to_pbgra(wic, &req.exe_path) {
            return Some(px);
        }
    } else if !req.exe_path.is_empty() && !low_exe.contains("\\windowsapps\\") {
        if let Some(px) = shell_path_to_pbgra(wic, &req.exe_path) {
            return Some(px);
        }
    }
    // 3. Runtime HICON from window class or short 15ms WM_GETICON off-thread
    let hw1 = HWND(req.hwnd_raw as *mut c_void);
    let hw2 = HWND(req.icon_hwnd_raw as *mut c_void);
    for &(hw, active) in &[(hw1, !hw1.0.is_null()), (hw2, !hw2.0.is_null() && hw2 != hw1)] {
        if !active || !IsWindow(Some(hw)).as_bool() {
            continue;
        }
        for idx in [GCLP_HICON, GCLP_HICONSM] {
            let hico_raw = GetClassLongPtrW(hw, idx);
            if hico_raw != 0 {
                if let Ok(wb) = wic.CreateBitmapFromHICON(HICON(hico_raw as *mut c_void)) {
                    let src: IWICBitmapSource = wb.into();
                    if let Some(px) = wic_src_to_pbgra(wic, &src) {
                        return Some(px);
                    }
                }
            }
        }
        for flag in [ICON_BIG, ICON_SMALL2] {
            let mut hico_raw = 0usize;
            let ok = SendMessageTimeoutW(
                hw,
                WM_GETICON,
                WPARAM(flag as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                15,
                Some(&mut hico_raw),
            );
            if ok.0 != 0 && hico_raw != 0 {
                if let Ok(wb) = wic.CreateBitmapFromHICON(HICON(hico_raw as *mut c_void)) {
                    let src: IWICBitmapSource = wb.into();
                    if let Some(px) = wic_src_to_pbgra(wic, &src) {
                        return Some(px);
                    }
                }
            }
        }
    }
    // 4. Pinned shortcut / target / canonical fallbacks
    if req.is_pinned {
        if req.app_path.to_ascii_lowercase().starts_with("shell:") {
            if let Some(px) = shell_path_to_pbgra(wic, &req.app_path) {
                return Some(px);
            }
        }
        if !req.target_exe.is_empty() {
            let low_t = req.target_exe.to_ascii_lowercase();
            if low_t.starts_with("shell:") {
                if let Some(px) = shell_path_to_pbgra(wic, &req.target_exe) {
                    return Some(px);
                }
            } else if !low_t.ends_with("wt.exe")
                && !low_t.contains("\\windowsapps\\")
                && Path::new(&req.target_exe).exists()
            {
                if let Some(px) = shell_path_to_pbgra(wic, &req.target_exe) {
                    return Some(px);
                }
            }
        }
        let mkey = canonical_match_key(&req.app_name, &req.app_path, &req.target_exe);
        let direct_exe = match mkey.as_str() {
            "explorer.exe" => Some(r"C:\Windows\explorer.exe"),
            "msedge.exe" => [
                r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            ]
            .into_iter()
            .find(|p| Path::new(p).exists()),
            "windowsterminal.exe" => {
                Some(r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App")
            }
            _ => None,
        };
        if let Some(de) = direct_exe {
            if let Some(px) = shell_path_to_pbgra(wic, de) {
                return Some(px);
            }
        }
        if let Some(px) = shell_path_to_pbgra(wic, &req.app_path) {
            return Some(px);
        }
    } else if !req.exe_path.is_empty() {
        if let Some(px) = shell_path_to_pbgra(wic, &req.exe_path) {
            return Some(px);
        }
    }
    None
}

unsafe fn hicon_to_d2d(
    wic: &IWICImagingFactory,
    rt: &ID2D1DCRenderTarget,
    hicon: HICON,
) -> Option<ID2D1Bitmap> {
    let wb = wic.CreateBitmapFromHICON(hicon).ok()?;
    let src: IWICBitmapSource = wb.into();
    wic_src_to_d2d(wic, rt, &src, false)
}

fn is_pinnable_drop_path(path: &str) -> bool {
    let t = path.trim();
    if t.is_empty() {
        return false;
    }
    let low = t.to_ascii_lowercase();
    if low.starts_with("shell:appsfolder\\") {
        return true;
    }
    matches!(
        Path::new(t)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("exe" | "lnk" | "url" | "appref-ms" | "bat" | "cmd" | "msc")
    )
}

fn derive_dropped_pin_name(path: &str) -> String {
    let t = path.trim();
    if t.len() > 17 && t[..17].eq_ignore_ascii_case("shell:appsfolder\\") {
        let aumid = &t[17..];
        let base = aumid
            .split('!')
            .next()
            .unwrap_or(aumid)
            .split('_')
            .next()
            .unwrap_or(aumid);
        let tail = base.rsplit('.').next().unwrap_or(base).trim();
        if !tail.is_empty() {
            return tail.to_string();
        }
    }
    let stem = Path::new(t)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(t)
        .trim();
    if stem.is_empty() {
        "App".to_string()
    } else {
        let mut chars = stem.chars();
        match chars.next() {
            Some(c) if c.is_ascii_lowercase() && stem.chars().all(|ch| !ch.is_ascii_uppercase()) => {
                format!("{}{}", c.to_ascii_uppercase(), chars.as_str())
            }
            _ => stem.to_string(),
        }
    }
}

fn is_pinned_slot_kind(s: &DockSlotKind) -> bool {
    matches!(
        s,
        DockSlotKind::PinnedApp { .. } | DockSlotKind::UserSpacer { .. }
    )
}

fn compute_drop_pin_insert_index(
    layout: &[DockLayoutSlot],
    slots: &[DockSlotKind],
    pinned_len: usize,
    is_vertical: bool,
    drop_axis: f32,
) -> usize {
    let mut pin_idx = 0usize;
    for it in layout {
        if slots.get(it.slot_idx).is_some_and(is_pinned_slot_kind) {
            let center = if is_vertical { it.center_y } else { it.center_x };
            if drop_axis < center {
                return pin_idx.min(pinned_len);
            }
            pin_idx += 1;
        }
    }
    pinned_len
}

fn compute_drag_reorder_target(
    layout: &[DockLayoutSlot],
    slots: &[DockSlotKind],
    pinned_len: usize,
    is_vertical: bool,
    cursor_axis: f32,
) -> usize {
    if pinned_len <= 1 {
        return 0;
    }
    let mut centers: Vec<f32> = Vec::with_capacity(pinned_len);
    for it in layout {
        if slots.get(it.slot_idx).is_some_and(is_pinned_slot_kind) {
            centers.push(if is_vertical { it.center_y } else { it.center_x });
        }
    }
    if centers.is_empty() {
        return 0;
    }
    let mut best_idx = 0usize;
    let mut best_dist = f32::MAX;
    for (i, &c) in centers.iter().enumerate() {
        let d = (cursor_axis - c).abs();
        if d < best_dist {
            best_dist = d;
            best_idx = i;
        }
    }
    best_idx.min(pinned_len.saturating_sub(1))
}

fn reorder_pinned_app(pinned: &mut Vec<AppShortcut>, from_idx: usize, to_idx: usize) -> bool {
    if from_idx >= pinned.len() || to_idx >= pinned.len() || from_idx == to_idx {
        return false;
    }
    let item = pinned.remove(from_idx);
    pinned.insert(to_idx, item);
    true
}

fn pin_dropped_items_at(
    cfg: &mut AppConfig,
    items: &[(String, String)],
    insert_at: usize,
) -> bool {
    let mut changed = false;
    let mut pos = insert_at.min(cfg.mac_dock_pinned.len());
    for (name, path) in items {
        if cfg.mac_dock_pinned.len() >= MAX_PINNED_APPS {
            break;
        }
        let target = path.trim();
        if target.is_empty() {
            continue;
        }
        let low = target.to_ascii_lowercase();
        if !low.eq_ignore_ascii_case(DOCK_SPACER_PATH)
            && cfg
                .mac_dock_pinned
                .iter()
                .any(|a| a.path.to_ascii_lowercase() == low)
        {
            continue;
        }
        let clean_name = if name.trim().is_empty() {
            derive_dropped_pin_name(target)
        } else {
            name.trim().to_string()
        };
        cfg.mac_dock_pinned.insert(
            pos.min(cfg.mac_dock_pinned.len()),
            AppShortcut {
                name: clean_name,
                path: target.to_string(),
                offset_x: 0,
                offset_y: 0,
            },
        );
        pos += 1;
        changed = true;
    }
    changed
}

fn dock_inline_label_metrics(label_font_size_px: u8, u: f32) -> (f32, usize, usize) {
    let px = label_font_size_px.clamp(10, 20) as f32;
    let t = (px - 10.0) / 10.0;
    let pill_w = (136.0 + t * 84.0) * u;
    let title_chars = (14.0 + t * 14.0).round() as usize;
    let short_chars = (12.0 + t * 10.0).round() as usize;
    (pill_w, title_chars, short_chars)
}

fn compute_static_rest_fit_metrics(
    rest_fit_total: f32,
    max_mon_span: f32,
    shelf_cross: f32,
    base_sz: f32,
    u: f32,
) -> (f32, f32, f32) {
    let rest_fit_k = if rest_fit_total > max_mon_span && rest_fit_total > 1.0 {
        max_mon_span / rest_fit_total
    } else {
        1.0
    };
    let hover_spare_span = (max_mon_span - rest_fit_total * rest_fit_k).max(0.0);
    let eff_shelf_cross = if rest_fit_k < 1.0 {
        ((shelf_cross - base_sz) + base_sz * rest_fit_k.max(0.45)).max(36.0 * u)
    } else {
        shelf_cross
    };
    (rest_fit_k, hover_spare_span, eff_shelf_cross)
}

fn compute_hover_expand_budget(
    want_extra_span: f32,
    hover_spare_span: f32,
    rest_fit_k: f32,
) -> f32 {
    if want_extra_span <= 0.001 {
        1.0
    } else {
        let avail_unscaled = hover_spare_span / rest_fit_k.max(0.1);
        (avail_unscaled / want_extra_span).clamp(0.0, 1.0)
    }
}

fn dock_safe_max_scale(
    cfg: &AppConfig,
    spec: &DockVisualSpec,
    base_sz: f32,
    mon_cross: f32,
    u: f32,
) -> f32 {
    if !cfg.tb_hover_react || cfg.mac_dock_mag_pct <= 102 {
        return 1.0;
    }
    let user_mag = (cfg.mac_dock_mag_pct as f32 / 100.0).clamp(1.0, 2.50);
    let delta = user_mag - 1.0;
    let raw_scale = match spec.layout {
        DockLayoutKind::FishEyeShelf => user_mag,
        DockLayoutKind::IndependentOrbs => (1.0 + delta * 0.90).clamp(1.0, 2.35),
        DockLayoutKind::MultiIslandBar => (1.0 + delta * 0.85).clamp(1.0, 2.28),
        DockLayoutKind::HudConsoleDeck => (1.0 + delta * 0.60).clamp(1.0, 1.90),
        DockLayoutKind::FullEdgeTaskbar => (1.0 + delta * 0.85).clamp(1.0, 2.28),
        DockLayoutKind::InlineMorphRail => (1.0 + delta * 0.55).clamp(1.0, 1.82),
    };
    let max_visual_ico = (mon_cross * 0.34).min(240.0 * u).max(base_sz);
    let cross_cap = (max_visual_ico / base_sz.max(1.0)).clamp(1.0, 2.50);
    raw_scale.min(cross_cap)
}

pub(crate) fn dock_clock_icon_scale(cfg: &AppConfig) -> f32 {
    (cfg.mac_dock_icon_size.clamp(24, 96) as f32 / 36.0).clamp(0.75, 2.25)
}

pub(crate) fn dock_clock_font_px(cfg: &AppConfig, dpi_u: f32) -> f32 {
    let base_pt = 11.5
        * dock_clock_icon_scale(cfg)
        * (cfg.w_clock.font_scale_pct.clamp(75, 135) as f32 / 100.0);
    (base_pt * dpi_u).clamp(8.5, 42.0)
}

fn dock_clock_slot_span(cfg: &AppConfig, u: f32) -> f32 {
    let use_24h = cfg.w_clock.use_24h.unwrap_or(cfg.widgets_24h);
    let base_clk = match cfg.w_clock.engine {
        DockClockEngine::SingleLinePill => {
            if use_24h {
                134.0 * u
            } else {
                152.0 * u
            }
        }
        DockClockEngine::AnalogChronograph => 98.0 * u,
        DockClockEngine::TerminalMatrix => 88.0 * u,
        _ => 82.0 * u,
    };
    let sec_extra = if cfg.w_clock.show_seconds { 14.0 * u } else { 0.0 };
    let scale = dock_clock_icon_scale(cfg)
        * (cfg.w_clock.font_scale_pct.clamp(75, 135) as f32 / 100.0);
    (base_clk + sec_extra) * scale
}

fn compress_wide_app_slots_for_span(
    slots: &[DockSlotKind],
    slot_widths: &mut [f32],
    base_sz: f32,
    dock_span: f32,
    max_mon_span: f32,
) -> f32 {
    if dock_span <= max_mon_span {
        return dock_span;
    }
    let excess = dock_span - max_mon_span;
    let min_w = base_sz.max(16.0);
    let mut total_slack = 0.0f32;
    for (slot, &w) in slots.iter().zip(slot_widths.iter()) {
        if matches!(
            slot,
            DockSlotKind::PinnedApp { .. } | DockSlotKind::RunningApp { .. }
        ) && w > min_w + 0.5
        {
            total_slack += w - min_w;
        }
    }
    if total_slack <= 0.5 {
        return dock_span;
    }
    let trim_ratio = (excess / total_slack).clamp(0.0, 1.0);
    let mut saved = 0.0f32;
    for (slot, w) in slots.iter().zip(slot_widths.iter_mut()) {
        if matches!(
            slot,
            DockSlotKind::PinnedApp { .. } | DockSlotKind::RunningApp { .. }
        ) && *w > min_w + 0.5
        {
            let cut = (*w - min_w) * trim_ratio;
            *w -= cut;
            saved += cut;
        }
    }
    (dock_span - saved).max(0.0)
}

fn stacked_bottom_bar_lift_px(cfg: &AppConfig, u: f32) -> i32 {
    if !cfg.is_bottom_stacked_top_bar() {
        return 0;
    }
    if cfg.resolved_clean_top_bar_floating() {
        (36.0 * u).round() as i32
    } else {
        (30.0 * u).round() as i32
    }
}

fn dock_cross_metrics(cfg: &AppConfig, u: f32) -> (DockVisualSpec, bool, f32, f32, f32, f32) {
    let spec = resolve_shelf_spec(cfg);
    let is_vertical = matches!(cfg.mac_dock_edge, MacDockEdge::Left | MacDockEdge::Right);
    let base_sz = (cfg.mac_dock_icon_size as f32).clamp(24.0, 96.0) * u;
    let frame_pad = (cfg.w_shelf.frame_pad_px.min(20) as f32) * u;
    let edge_margin = (cfg.w_shelf.edge_margin_px.min(32) as f32) * u;
    let shelf_cross = if matches!(
        cfg.tb_theme,
        TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark
    ) {
        base_sz + (frame_pad * 2.0 + 2.0 * u)
    } else {
        match spec.layout {
            DockLayoutKind::FullEdgeTaskbar => (base_sz + frame_pad * 2.0).max(36.0 * u),
            DockLayoutKind::HudConsoleDeck => base_sz + (frame_pad * 2.0 + 8.0 * u),
            DockLayoutKind::IndependentOrbs => base_sz + (frame_pad * 2.0 + 12.0 * u),
            _ => base_sz + (frame_pad * 2.0 + 2.0 * u),
        }
    };
    let edge_gap = match spec.layout {
        DockLayoutKind::FullEdgeTaskbar => 0.0,
        DockLayoutKind::IndependentOrbs => edge_margin + 4.0 * u,
        _ => edge_margin,
    };
    let want_hud_wing = !is_vertical
        && cfg.w_hud.show_telemetry
        && match cfg.w_hud.mode {
            HudWingMode::AlwaysEnabled => true,
            HudWingMode::Hidden => false,
            HudWingMode::InheritTheme => spec.layout == DockLayoutKind::HudConsoleDeck,
        };
    let hud_wing_h = if want_hud_wing { 19.0 * u } else { 0.0 };
    (spec, is_vertical, base_sz, shelf_cross, edge_gap, hud_wing_h)
}

/// Authentic macOS Dock activation: left-clicking or double-clicking any app icon ALWAYS
/// opens, restores, or focuses the app (cycling between multiple windows if present) and
/// NEVER minimizes it! (Minimizing remains available via right-click -> Minimize, middle-click
/// action, or the window's own `-` button.)
fn activate_or_toggle_windows(windows: &[WinEntry]) {
    if windows.is_empty() {
        return;
    }
    let fg = unsafe { GetForegroundWindow() };
    if windows.len() == 1 {
        bring_window_to_front(windows[0].hwnd);
        return;
    }
    // Cycle among multiple open windows of the same app
    if let Some(pos) = windows.iter().position(|w| w.hwnd == fg) {
        let next = &windows[(pos + 1) % windows.len()];
        bring_window_to_front(next.hwnd);
    } else {
        let target = windows.iter().find(|w| !w.is_iconic).unwrap_or(&windows[0]);
        bring_window_to_front(target.hwnd);
    }
}

/// Gracefully closes a window like clicking its native title-bar `×` button.
/// Uses `WM_SYSCOMMAND(SC_CLOSE)` first (required by UWP / WinUI 3 / Electron hosts such as
/// Settings, WhatsApp, Explorer, and Antigravity), falling back to `WM_CLOSE`.
/// Returns `false` if Windows UIPI rejects the message (e.g., an elevated Administrator window
/// like Task Manager when AutumnDeck runs as a standard user).
fn close_window_gracefully(hwnd: HWND) -> bool {
    unsafe {
        if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if (style & WS_SYSMENU.0) != 0 {
            if PostMessageW(
                Some(hwnd),
                WM_SYSCOMMAND,
                WPARAM(SC_CLOSE as usize),
                LPARAM(0),
            )
            .is_ok()
            {
                return true;
            }
        }
        PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
    }
}

fn bring_window_to_front(hwnd: HWND) {
    unsafe {
        if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        // Only restore minimized windows; never pass SW_SHOWNORMAL to a zoomed window!
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            if IsIconic(hwnd).as_bool() {
                let _ = PostMessageW(
                    Some(hwnd),
                    WM_SYSCOMMAND,
                    WPARAM(SC_RESTORE as usize),
                    LPARAM(0),
                );
            }
        }
        let popup = GetLastActivePopup(hwnd);
        let target = if !popup.0.is_null()
            && IsWindow(Some(popup)).as_bool()
            && IsWindowVisible(popup).as_bool()
        {
            popup
        } else {
            hwnd
        };
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let fg = GetForegroundWindow();
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let tgt_tid = GetWindowThreadProcessId(target, None);
        let cur_tid = GetCurrentThreadId();
        if cur_tid != 0 && fg_tid != 0 && fg_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, fg_tid, true);
        }
        if cur_tid != 0 && tgt_tid != 0 && tgt_tid != cur_tid && tgt_tid != fg_tid {
            let _ = AttachThreadInput(cur_tid, tgt_tid, true);
        }
        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);
        if cur_tid != 0 && tgt_tid != 0 && tgt_tid != cur_tid && tgt_tid != fg_tid {
            let _ = AttachThreadInput(cur_tid, tgt_tid, false);
        }
        if cur_tid != 0 && fg_tid != 0 && fg_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
        // Official Windows Alt+Tab activation fallback: reliably restores minimized windows and
        // activates UWP/Electron/background apps even from our WS_EX_NOACTIVATE dock & thumb popup!
        if IsIconic(hwnd).as_bool() || GetForegroundWindow() != target {
            SwitchToThisWindow(target, true);
        }
    }
}

fn trigger_start_menu() {
    let seq = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_LWIN,
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_LWIN,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&seq, size_of::<INPUT>() as i32);
    }
}

const VERTICAL_TOOLTIP_DWELL_MS: u64 = 110;

#[inline]
fn vertical_tooltip_ready(
    edge: MacDockEdge,
    cursor_in_dock: bool,
    hover_entered_at: Option<Instant>,
    now: Instant,
) -> bool {
    if !matches!(edge, MacDockEdge::Left | MacDockEdge::Right) {
        return true;
    }
    cursor_in_dock
        && hover_entered_at
            .is_some_and(|at| now.duration_since(at) >= Duration::from_millis(VERTICAL_TOOLTIP_DWELL_MS))
}

/// Checks whether the cursor touches the screen edge to wake an auto-hidden dock.
/// On vertical left/right edges, uses a tight 2px edge strip and stays clear of window top/bottom
/// corner chrome (e.g. maximized Close `×` button) so app edge clicks never trigger the dock.
fn is_point_on_dock_reveal_edge(
    pt: POINT,
    mon: RECT,
    shelf: RECT,
    edge: MacDockEdge,
    u: f32,
) -> bool {
    match edge {
        MacDockEdge::Bottom | MacDockEdge::Top => {
            let m = (4.0 * u).round().max(4.0) as i32;
            is_point_on_screen_edge(pt, mon, edge, m)
        }
        MacDockEdge::Left | MacDockEdge::Right => {
            let m = (2.0 * u).round().max(2.0) as i32;
            if !is_point_on_screen_edge(pt, mon, edge, m) {
                return false;
            }
            let corner_guard = (44.0 * u).round() as i32;
            let (min_y, max_y) = if shelf.bottom > shelf.top + 40 {
                (
                    shelf.top.max(mon.top + corner_guard),
                    shelf.bottom.min(mon.bottom - corner_guard),
                )
            } else {
                (mon.top + corner_guard, mon.bottom - corner_guard)
            };
            pt.y >= min_y && pt.y <= max_y
        }
    }
}

fn is_point_on_screen_edge(pt: POINT, mon: RECT, edge: MacDockEdge, margin: i32) -> bool {
    let m = margin.max(2);
    match edge {
        MacDockEdge::Bottom => pt.y >= mon.bottom - m && pt.x >= mon.left && pt.x <= mon.right,
        MacDockEdge::Top => pt.y <= mon.top + m && pt.x >= mon.left && pt.x <= mon.right,
        MacDockEdge::Left => pt.x <= mon.left + m && pt.y >= mon.top && pt.y <= mon.bottom,
        MacDockEdge::Right => pt.x >= mon.right - m && pt.y >= mon.top && pt.y <= mon.bottom,
    }
}

#[inline]
fn smoothstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

fn truncate_title(s: &str, max_chars: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= max_chars {
        t.to_string()
    } else {
        t.chars().take(max_chars.saturating_sub(2)).collect::<String>() + ".."
    }
}

unsafe fn force_foreground_for_menu(hwnd: HWND) -> HWND {
    let prev_fg = GetForegroundWindow();
    let _ = AllowSetForegroundWindow(ASFW_ANY);
    if !SetForegroundWindow(hwnd).as_bool() && !prev_fg.0.is_null() {
        let fg_tid = GetWindowThreadProcessId(prev_fg, None);
        let cur_tid = GetCurrentThreadId();
        if fg_tid != 0 && cur_tid != 0 && fg_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, fg_tid, true);
            let _ = SetForegroundWindow(hwnd);
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
    }
    prev_fg
}

unsafe fn restore_prev_fg(dock_hwnd: HWND, prev_fg: HWND) {
    if !prev_fg.0.is_null() && prev_fg != dock_hwnd && IsWindow(Some(prev_fg)).as_bool() {
        let fg_tid = GetWindowThreadProcessId(prev_fg, None);
        let cur_tid = GetCurrentThreadId();
        if fg_tid != 0 && cur_tid != 0 && fg_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, fg_tid, true);
            let _ = SetForegroundWindow(prev_fg);
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        } else {
            let _ = SetForegroundWindow(prev_fg);
        }
    }
}

unsafe fn track_dock_popup(
    hwnd: HWND,
    hmenu: HMENU,
    pt: POINT,
    edge: MacDockEdge,
    mon: RECT,
) -> usize {
    let h_flag = match edge {
        MacDockEdge::Right => TPM_RIGHTALIGN,
        MacDockEdge::Left => TPM_LEFTALIGN,
        MacDockEdge::Bottom | MacDockEdge::Top => {
            if pt.x > mon.right - 260 {
                TPM_RIGHTALIGN
            } else {
                TPM_LEFTALIGN
            }
        }
    };
    let v_flag = match edge {
        MacDockEdge::Bottom => {
            if pt.y < mon.top + 340 {
                TPM_TOPALIGN
            } else {
                TPM_BOTTOMALIGN
            }
        }
        MacDockEdge::Top => {
            if pt.y > mon.bottom - 340 {
                TPM_BOTTOMALIGN
            } else {
                TPM_TOPALIGN
            }
        }
        MacDockEdge::Left | MacDockEdge::Right => {
            if pt.y > mon.bottom - 360 {
                TPM_BOTTOMALIGN
            } else {
                TPM_TOPALIGN
            }
        }
    };
    let cmd = TrackPopupMenu(
        hmenu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | h_flag | v_flag,
        pt.x,
        pt.y,
        Some(0),
        hwnd,
        None,
    );
    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    cmd.0 as usize
}

unsafe fn is_hwnd_cloaked(hw: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let ok = DwmGetWindowAttribute(
        hw,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut c_void,
        size_of::<u32>() as u32,
    )
    .is_ok();
    ok && cloaked != 0
}

unsafe fn is_overflow_actually_open(hw: HWND) -> bool {
    if hw.0.is_null() || !IsWindow(Some(hw)).as_bool() || !IsWindowVisible(hw).as_bool() {
        return false;
    }
    if is_hwnd_cloaked(hw) {
        return false;
    }
    let mut rc = RECT::default();
    if GetWindowRect(hw, &mut rc).is_err() {
        return false;
    }
    (rc.right - rc.left) > 30 && (rc.bottom - rc.top) > 25
}

unsafe fn find_tray_overflow_hwnd(only_open: bool) -> HWND {
    for cls in [
        w!("TopLevelWindowForOverflowXamlIsland"),
        w!("NotifyIconOverflowWindow"),
    ] {
        if let Ok(hw) = FindWindowW(cls, PCWSTR::null()) {
            if !hw.0.is_null() && (!only_open || is_overflow_actually_open(hw)) {
                return hw;
            }
        }
    }
    HWND::default()
}

pub fn compute_tray_overflow_pos(
    anchor_rect: RECT,
    edge: MacDockEdge,
    mon_rc: RECT,
    ov_w: i32,
    ov_h: i32,
) -> (i32, i32) {
    let cx = (anchor_rect.left + anchor_rect.right) / 2;
    let cy = (anchor_rect.top + anchor_rect.bottom) / 2;
    let (raw_x, raw_y) = match edge {
        MacDockEdge::Bottom => (cx - ov_w / 2, anchor_rect.top - ov_h - 10),
        MacDockEdge::Top => (cx - ov_w / 2, anchor_rect.bottom + 10),
        MacDockEdge::Left => (anchor_rect.right + 10, cy - ov_h / 2),
        MacDockEdge::Right => (anchor_rect.left - ov_w - 10, cy - ov_h / 2),
    };
    let min_x = mon_rc.left + 8;
    let max_x = (mon_rc.right - ov_w - 8).max(min_x);
    let min_y = mon_rc.top + 8;
    let max_y = (mon_rc.bottom - ov_h - 8).max(min_y);
    (raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y))
}

static TRAY_OVERFLOW_SUMMONING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static TRAY_OVERFLOW_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static TRAY_OVERFLOW_ABORT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static TRAY_TEMP_RGN_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn is_tray_overflow_active() -> bool {
    TRAY_OVERFLOW_SUMMONING.load(std::sync::atomic::Ordering::SeqCst)
        || TRAY_OVERFLOW_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn is_any_tray_overflow_open() -> bool {
    if is_tray_overflow_active() {
        return true;
    }
    unsafe { !find_tray_overflow_hwnd(true).0.is_null() }
}

/// Clips `Shell_TrayWnd` to an empty 0x0 region instead of adding `WS_EX_LAYERED` + `LWA_ALPHA=0`.
/// Mutating `WS_EX_LAYERED` on Windows 11's DirectComposition/XAML `Shell_TrayWnd` forces a GDI
/// redirection surface that flashes/sticks as an opaque white bar across the bottom of the screen.
/// `SetWindowRgn(0,0,0,0)` works cross-process without altering `GWL_EXSTYLE` or XAML composition.
unsafe fn set_tray_region_hidden(tray: HWND, hide: bool) {
    if tray.0.is_null() {
        return;
    }
    if hide {
        let rgn = CreateRectRgn(0, 0, 0, 0);
        if !rgn.is_invalid() {
            if SetWindowRgn(tray, Some(rgn), false) != 0 {
                TRAY_TEMP_RGN_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
            } else {
                let _ = DeleteObject(HGDIOBJ(rgn.0));
            }
        }
    } else if TRAY_TEMP_RGN_ACTIVE.swap(false, std::sync::atomic::Ordering::SeqCst) {
        let _ = SetWindowRgn(tray, None, false);
    }
}

pub fn restore_tray_cloak_and_alpha() {
    TRAY_OVERFLOW_ABORT.store(true, std::sync::atomic::Ordering::SeqCst);
    TRAY_OVERFLOW_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    TRAY_TEMP_RGN_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    unsafe {
        if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            if !tray.0.is_null() {
                let _ = SetWindowRgn(tray, None, true);
            }
        }
    }
}

unsafe fn sync_rehide_tray_window(tray: HWND, was_tray_hidden: bool) {
    if tray.0.is_null() {
        return;
    }
    if was_tray_hidden && !TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst) {
        // Use SetWindowPos(..., SWP_HIDEWINDOW | SWP_NOSENDCHANGING) instead of ShowWindow(SW_HIDE)
        // so Explorer's AppBar manager never mutates rcWork or triggers maximized-window reflows.
        let _ = SetWindowPos(
            tray,
            None,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE
                | SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_NOOWNERZORDER
                | SWP_NOSENDCHANGING
                | SWP_HIDEWINDOW,
        );
        let _ = SendMessageTimeoutW(tray, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 50, None);
        for _ in 0..10 {
            if !IsWindowVisible(tray).as_bool() {
                break;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        let _ = DwmFlush();
        std::thread::sleep(Duration::from_millis(12));
    }
    // Restore normal full region only AFTER Shell_TrayWnd is confirmed hidden so zero frames flash.
    set_tray_region_hidden(tray, false);
}

pub const WM_APP_TRAY_OVERFLOW_FALLBACK: u32 = WM_APP + 33;
pub const WM_APP_TRAY_OVERFLOW_DONE: u32 = WM_APP + 34;

static TRAY_OVERFLOW_LAST_CLICK_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
const TRAY_OVERFLOW_DEBOUNCE_MS: u64 = 450;

/// Returns `true` while a Show Hidden Icons (`^`) summon is active or within `1200ms` of a `^`
/// click, so `WM_APP_TRAY` can ignore any stray Win+B / UIA click on AutumnDeck's own tray icon.
pub fn is_tray_overflow_suppressing_tray_click() -> bool {
    if TRAY_OVERFLOW_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
        || TRAY_OVERFLOW_SUMMONING.load(std::sync::atomic::Ordering::SeqCst)
    {
        return true;
    }
    let prev_ms = TRAY_OVERFLOW_LAST_CLICK_MS.load(std::sync::atomic::Ordering::SeqCst);
    if prev_ms == 0 {
        return false;
    }
    let now_ms = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    now_ms.saturating_sub(prev_ms) < 1200
}

fn should_accept_tray_overflow_click(now_ms: u64, prev_ms: u64) -> bool {
    prev_ms == 0 || now_ms.saturating_sub(prev_ms) >= TRAY_OVERFLOW_DEBOUNCE_MS
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TrayOverflowFallbackReq {
    dock_hwnd: isize,
    anchor_rect: RECT,
    edge: MacDockEdge,
}

static PENDING_TRAY_FALLBACK: std::sync::Mutex<Option<TrayOverflowFallbackReq>> =
    std::sync::Mutex::new(None);

fn store_tray_overflow_fallback(req: TrayOverflowFallbackReq) {
    if let Ok(mut slot) = PENDING_TRAY_FALLBACK.lock() {
        *slot = Some(req);
    }
}

fn take_pending_tray_overflow_fallback() -> Option<TrayOverflowFallbackReq> {
    PENDING_TRAY_FALLBACK.lock().ok().and_then(|mut s| s.take())
}

unsafe fn enqueue_tray_overflow_fallback(
    dock_hwnd: HWND,
    notify_hwnd: HWND,
    anchor_rect: RECT,
    edge: MacDockEdge,
) -> bool {
    let post_target = if !dock_hwnd.0.is_null() && IsWindow(Some(dock_hwnd)).as_bool() {
        dock_hwnd
    } else if !notify_hwnd.0.is_null() && IsWindow(Some(notify_hwnd)).as_bool() {
        notify_hwnd
    } else {
        return false;
    };
    store_tray_overflow_fallback(TrayOverflowFallbackReq {
        dock_hwnd: dock_hwnd.0 as isize,
        anchor_rect,
        edge,
    });
    PostMessageW(
        Some(post_target),
        WM_APP_TRAY_OVERFLOW_FALLBACK,
        WPARAM(0),
        LPARAM(0),
    )
    .is_ok()
}

/// Scores a UIA `Button` candidate inside `Shell_TrayWnd` / `TrayNotifyWnd` for being the
/// "Show Hidden Icons" chevron without depending on English-only strings.
///
/// Priority tiers:
/// - `100`: Locale-independent AutomationId / XAML ClassName (`Chevron`, `Overflow`, `Hidden`, classic ID `1502`).
/// - `80`: Multilingual localized accessible Name match (EN/DE/FR/ES/PT/IT/NL/PL/CS/TR/RU/UK/JA/KO/ZH/AR/HI/SV/NO/DA).
/// - `60`: Locale-independent Win11 XAML structural match (`AutomationId == "SystemTrayIcon"` with `TogglePattern`,
///         excluding clock/control-center/input/notification/show-desktop buttons).
/// - `40`: Locale-independent Win10 / ExplorerPatcher / StartAllBack classic `TrayNotifyWnd` `Button` child.
fn score_tray_chevron_candidate(
    aid: &str,
    class_name: &str,
    name: &str,
    has_toggle_pattern: bool,
    in_tray_notify: bool,
) -> u8 {
    let aid_l = aid.trim().to_lowercase();
    let cls_l = class_name.trim().to_lowercase();
    let name_l = name.trim().to_lowercase();

    // Tier 1: Locale-independent AutomationId or XAML/Win32 ClassName markers
    if cls_l.contains("chevron")
        || cls_l.contains("overflow")
        || aid_l.contains("chevron")
        || aid_l.contains("overflow")
        || aid_l.contains("hidden")
        || aid_l == "1502"
    {
        return 100;
    }

    // Tier 2: Multilingual localized Name markers for "Show hidden icons" / overflow
    const LOCALIZED_HINTS: &[&str] = &[
        "hidden",
        "overflow",
        "chevron",
        "ausgeblendete",
        "masqu",
        "cach",
        "ocult",
        "nascost",
        "verborgen",
        "ukryt",
        "skryt",
        "gizli",
        "скрыт",
        "прихован",
        "隠れ",
        "オーバーフロー",
        "숨겨진",
        "隐藏",
        "隱藏",
        "المخفية",
        "छिपे",
        "dolda",
        "skjult",
    ];
    if LOCALIZED_HINTS.iter().any(|h| name_l.contains(h)) {
        return 80;
    }

    // Exclude well-known non-chevron taskbar / tray buttons before structural fallbacks
    const EXCLUDED_TOKENS: &[&str] = &[
        "clock",
        "controlcenter",
        "quicksettings",
        "notification",
        "inputindicator",
        "language",
        "keyboard",
        "showdesktop",
        "startbutton",
        "searchbutton",
        "taskview",
        "widget",
        "copilot",
        "chat",
        "volume",
        "network",
        "battery",
        "trayclock",
        "trayshowdesktop",
        "autumndeck",
        "autumn",
        "taskbarhider",
    ];
    let is_excluded = EXCLUDED_TOKENS
        .iter()
        .any(|t| aid_l.contains(t) || cls_l.contains(t) || name_l.contains(t));
    if is_excluded {
        return 0;
    }

    // Tier 3: Windows 11 22H2–26H2 XAML tray chevron exposes AutomationId="SystemTrayIcon" + TogglePattern,
    // whereas pinned third-party tray app icons only expose InvokePattern.
    if aid_l == "systemtrayicon" && has_toggle_pattern {
        return 60;
    }

    // Tier 4: Classic Win10 / ExplorerPatcher / StartAllBack chevron is a Win32 Button inside TrayNotifyWnd.
    if in_tray_notify && cls_l == "button" {
        return 40;
    }

    0
}

fn is_explorer_tray_class(class_name: &str) -> bool {
    let cls = class_name.trim();
    [
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "TrayNotifyWnd",
        "ReBarWindow32",
        "TopLevelWindowForOverflowXamlIsland",
        "NotifyIconOverflowWindow",
        "Windows.UI.Core.CoreWindow",
    ]
    .iter()
    .any(|expected| cls.eq_ignore_ascii_case(expected))
}

unsafe fn try_chevron_in_root(
    uia: &IUIAutomation,
    btn_cond: &IUIAutomationCondition,
    cache_req: &IUIAutomationCacheRequest,
    root_hwnd: HWND,
    in_tray_notify: bool,
) -> bool {
    if root_hwnd.0.is_null() {
        return false;
    }
    let Ok(root) = uia.ElementFromHandle(root_hwnd) else {
        return false;
    };
    let Ok(arr) = root.FindAllBuildCache(TreeScope_Subtree, btn_cond, cache_req) else {
        return false;
    };
    let count = arr.Length().unwrap_or(0).min(100);
    let mut candidates = Vec::new();
    for i in 0..count {
        let Ok(el) = arr.GetElement(i) else { continue };
        let name = el
            .CachedName()
            .map(|b| b.to_string())
            .unwrap_or_default();
        let aid = el
            .CachedAutomationId()
            .map(|b| b.to_string())
            .unwrap_or_default();
        let cls = el
            .CachedClassName()
            .map(|b| b.to_string())
            .unwrap_or_default();
        let tog = el
            .GetCachedPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
            .or_else(|_| el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId))
            .ok();
        let score = score_tray_chevron_candidate(&aid, &cls, &name, tog.is_some(), in_tray_notify);
        if score > 0 {
            candidates.push((score, el, tog));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    for (_score, el, tog) in candidates {
        // Grant Explorer foreground permission BEFORE Toggle()/Invoke() so Win11's XAML overflow
        // flyout is allowed to activate instead of immediately light-dismissing.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if let Some(tog_pat) = tog {
            if tog_pat.Toggle().is_ok() {
                return true;
            }
        }
        if let Ok(inv) = el
            .GetCachedPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            .or_else(|_| el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId))
        {
            if inv.Invoke().is_ok() {
                return true;
            }
        }
    }
    false
}

unsafe fn trigger_tray_chevron_uia(tray: HWND) -> bool {
    let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    else {
        return false;
    };
    let Ok(btn_cond) = uia.CreatePropertyCondition(
        UIA_ControlTypePropertyId,
        &VARIANT::from(UIA_ButtonControlTypeId.0),
    ) else {
        return false;
    };
    let Ok(cache_req) = uia.CreateCacheRequest() else {
        return false;
    };
    let _ = cache_req.AddProperty(UIA_NamePropertyId);
    let _ = cache_req.AddProperty(UIA_AutomationIdPropertyId);
    let _ = cache_req.AddProperty(UIA_ClassNamePropertyId);
    let _ = cache_req.AddPattern(UIA_TogglePatternId);
    let _ = cache_req.AddPattern(UIA_InvokePatternId);
    let _ = cache_req.SetTreeScope(TreeScope_Element);

    // Search the compact TrayNotifyWnd child subtree first (~5 buttons) before falling back to full tray.
    if let Ok(notify) = FindWindowExW(Some(tray), None, w!("TrayNotifyWnd"), PCWSTR::null()) {
        if !notify.0.is_null() && try_chevron_in_root(&uia, &btn_cond, &cache_req, notify, true) {
            return true;
        }
    }
    try_chevron_in_root(&uia, &btn_cond, &cache_req, tray, false)
}

unsafe fn trigger_tray_chevron_bm_click(tray: HWND) -> HWND {
    let Ok(notify) = FindWindowExW(Some(tray), None, w!("TrayNotifyWnd"), PCWSTR::null()) else {
        return HWND::default();
    };
    if notify.0.is_null() {
        return HWND::default();
    }
    // Control ID 1502 is the standard Win32 Notification Chevron inside TrayNotifyWnd
    // (Win10, ExplorerPatcher, StartAllBack); fall back to first child Button if remapped.
    let btn = GetDlgItem(Some(notify), 1502)
        .ok()
        .filter(|h| !h.0.is_null())
        .or_else(|| {
            FindWindowExW(Some(notify), None, w!("Button"), PCWSTR::null())
                .ok()
                .filter(|h| !h.0.is_null())
        });
    let Some(btn) = btn else {
        return HWND::default();
    };
    let _ = AllowSetForegroundWindow(ASFW_ANY);
    const BM_CLICK_MSG: u32 = 0x00F5;
    let _ = SendMessageTimeoutW(
        btn,
        BM_CLICK_MSG,
        WPARAM(0),
        LPARAM(0),
        SMTO_ABORTIFHUNG,
        120,
        None,
    );
    for _ in 0..10 {
        if TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
        let ov = find_tray_overflow_hwnd(true);
        if !ov.0.is_null() {
            return ov;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    HWND::default()
}

unsafe fn trigger_tray_chevron_win_b(tray: HWND) -> HWND {
    if tray.0.is_null() {
        return HWND::default();
    }
    let mut tray_pid: u32 = 0;
    let _ = GetWindowThreadProcessId(tray, Some(&mut tray_pid));
    if tray_pid == 0 {
        return HWND::default();
    }

    let _ = AllowSetForegroundWindow(ASFW_ANY);
    send_win_chord(0x42); // Win+B focuses Windows' Notification Chevron in any OS language

    let mut focused_tray = false;
    for _ in 0..6 {
        if TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst) {
            return HWND::default();
        }
        std::thread::sleep(Duration::from_millis(20));
        let ov = find_tray_overflow_hwnd(true);
        if !ov.0.is_null() {
            return ov;
        }
        let fg = GetForegroundWindow();
        if !fg.0.is_null() {
            let mut fg_pid: u32 = 0;
            let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
            if fg_pid == tray_pid {
                let mut cls_buf = [0u16; 128];
                let n = GetClassNameW(fg, &mut cls_buf) as usize;
                let cls = String::from_utf16_lossy(&cls_buf[..n]);
                if is_explorer_tray_class(&cls) {
                    focused_tray = true;
                    break;
                }
            }
        }
    }

    // Only press Enter when focus verifiably landed on Explorer's overflow chevron button
    // (NEVER when Win+B landed on AutumnDeck's own system tray icon or another app's icon!).
    if focused_tray {
        let focused_is_safe_chevron = (|| -> bool {
            let Ok(uia) =
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            else {
                return false;
            };
            let Ok(el) = uia.GetFocusedElement() else {
                return false;
            };
            let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
            let aid = el
                .CurrentAutomationId()
                .map(|b| b.to_string())
                .unwrap_or_default();
            let cls = el
                .CurrentClassName()
                .map(|b| b.to_string())
                .unwrap_or_default();
            let has_tog = el
                .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                .is_ok();
            score_tray_chevron_candidate(&aid, &cls, &name, has_tog, true) > 0
        })();
        if !focused_is_safe_chevron {
            return HWND::default();
        }
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        send_single_key(VK_RETURN.0);
        for _ in 0..14 {
            if TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let ov = find_tray_overflow_hwnd(true);
            if !ov.0.is_null() {
                return ov;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    HWND::default()
}

/// Wakes a hidden `Shell_TrayWnd` clipped to a `0x0` region using `SWP_NOSENDCHANGING` so
/// Explorer's AppBar manager NEVER shrinks `rcWork` or shoves/resizes maximized applications.
unsafe fn wake_hidden_tray_for_overflow(tray: HWND) {
    let _ = AllowSetForegroundWindow(ASFW_ANY);
    set_tray_region_hidden(tray, true);
    let _ = DwmFlush();
    let _ = SetWindowPos(
        tray,
        None,
        0,
        0,
        0,
        0,
        SWP_NOACTIVATE
            | SWP_NOMOVE
            | SWP_NOSIZE
            | SWP_NOZORDER
            | SWP_NOOWNERZORDER
            | SWP_NOSENDCHANGING
            | SWP_SHOWWINDOW,
    );
    set_tray_region_hidden(tray, true);
    let _ = SendMessageTimeoutW(
        tray,
        WM_NULL,
        WPARAM(0),
        LPARAM(0),
        SMTO_ABORTIFHUNG,
        60,
        None,
    );
}

pub(crate) fn resolve_tray_overflow_surface_colors(
    theme: crate::glass_menu::GlassMenuTheme,
) -> ((u8, u8, u8), (u8, u8, u8), (u8, u8, u8), bool) {
    let bg = theme.bg_rgb.unwrap_or(if theme.is_light {
        (248, 250, 254)
    } else {
        (24, 28, 36)
    });
    let rim = theme.rim_rgb.unwrap_or(if theme.is_light {
        (194, 206, 224)
    } else {
        (96, 108, 128)
    });
    let fg = if theme.is_light {
        (20, 24, 34)
    } else {
        (244, 247, 252)
    };
    (bg, rim, fg, theme.is_light)
}

unsafe fn apply_dock_theme_to_tray_overflow(ov: HWND, _theme: crate::glass_menu::GlassMenuTheme) {
    use windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE;

    if ov.0.is_null() || !IsWindow(Some(ov)).as_bool() {
        return;
    }
    // Keep Explorer's native overflow window matching Windows' system theme and rounded corners
    // without touching DWMWA_BORDER_COLOR or calling InvalidateRect on a WS_EX_NOREDIRECTIONBITMAP
    // XAML Island (which causes DWM/DComp to drop into an unclipped #000000 fallback rect).
    let dark_mode: u32 = if crate::config::windows_system_uses_light_theme() { 0 } else { 1 };
    let _ = DwmSetWindowAttribute(
        ov,
        DWMWINDOWATTRIBUTE(20), // DWMWA_USE_IMMERSIVE_DARK_MODE
        (&dark_mode as *const u32) as *const c_void,
        size_of::<u32>() as u32,
    );
    let corner_default = 0u32; // DWMWCP_DEFAULT: keep XAML overflow host borderless without adding an outer frame ring
    let _ = DwmSetWindowAttribute(
        ov,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        (&corner_default as *const u32) as *const c_void,
        size_of::<u32>() as u32,
    );
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TrayCutoutWell {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: HWND, hdc_blt: HDC, n_flags: u32) -> BOOL;
}

const PW_RENDERFULLCONTENT_FLAG: u32 = 0x0000_0002;

/// Computes tight local physical-pixel icon cutout wells inside `ov_rc` for each
/// UIA-discovered native tray button rectangle. Sized tightly to Windows 11's 16x16
/// logical px tray glyphs so dark native button padding never leaks around icons.
pub(crate) fn compute_tray_overflow_cutout_wells(
    ov_rc: RECT,
    btn_rects: &[RECT],
    u: f32,
) -> Vec<TrayCutoutWell> {
    let ov_w = (ov_rc.right - ov_rc.left) as f32;
    let ov_h = (ov_rc.bottom - ov_rc.top) as f32;
    if ov_w < 16.0 || ov_h < 16.0 {
        return Vec::new();
    }
    let scale = u.clamp(1.0, 4.0);
    let mut wells: Vec<TrayCutoutWell> = Vec::with_capacity(btn_rects.len().min(32));
    for &b in btn_rects {
        if b.right <= b.left || b.bottom <= b.top {
            continue;
        }
        if b.right <= ov_rc.left + 2
            || b.left >= ov_rc.right - 2
            || b.bottom <= ov_rc.top + 2
            || b.top >= ov_rc.bottom - 2
        {
            continue;
        }
        let bw = (b.right - b.left) as f32;
        let bh = (b.bottom - b.top) as f32;
        if bw < 14.0 * scale || bh < 14.0 * scale || bw > 76.0 * scale || bh > 76.0 * scale {
            continue;
        }
        let cx = ((b.left + b.right) as f32) * 0.5 - ov_rc.left as f32;
        let cy = ((b.top + b.bottom) as f32) * 0.5 - ov_rc.top as f32;
        if cx < 4.0 * scale || cx > ov_w - 4.0 * scale || cy < 4.0 * scale || cy > ov_h - 4.0 * scale {
            continue;
        }
        let dup = wells.iter().any(|w| {
            let wcx = (w.left + w.right) * 0.5;
            let wcy = (w.top + w.bottom) * 0.5;
            (cx - wcx).abs() < 10.0 * scale && (cy - wcy).abs() < 10.0 * scale
        });
        if dup {
            continue;
        }
        // Windows 11 tray icons are 16x16 DIP centered inside ~40x40 DIP button cells.
        // Fit tightly around the icon glyph (~18.5 DIP) so the native dark box stays covered.
        let side = (18.5 * scale)
            .clamp(16.0 * scale, 22.0 * scale)
            .min((bw.min(bh) - 2.0 * scale).max(12.0 * scale));
        let half = side * 0.5;
        let left = (cx - half).max(2.0 * scale);
        let top = (cy - half).max(2.0 * scale);
        let right = (cx + half).min(ov_w - 2.0 * scale);
        let bottom = (cy + half).min(ov_h - 2.0 * scale);
        if right > left + 10.0 * scale && bottom > top + 10.0 * scale {
            wells.push(TrayCutoutWell {
                left,
                top,
                right,
                bottom,
            });
        }
    }
    wells.sort_by_key(|w| (w.top.round() as i32, w.left.round() as i32));
    wells
}

/// Renders premultiplied BGRA pixels for our front glass bar with icon-only transparent cutouts.
/// When `captured_ov_bgra` contains a live `PrintWindow` capture of Explorer's overflow island,
/// masks strictly around each icon's actual non-background glyph pixels so ZERO black/dark native
/// background boxes appear around icons (and automatically dark-tints white-outline monochrome
/// dark-mode tray icons when rendered on a light glass theme).
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_tray_overflow_front_bits_with_capture(
    bits: &mut [u8],
    captured_ov_bgra: Option<&[u8]>,
    w: i32,
    h: i32,
    wells: &[TrayCutoutWell],
    bg: (u8, u8, u8),
    rim: (u8, u8, u8),
    is_light: bool,
    u: f32,
) {
    if w <= 0 || h <= 0 || bits.len() < (w as usize) * (h as usize) * 4 {
        return;
    }
    let scale = u.clamp(1.0, 4.0);
    let wf = w as f32;
    let hf = h as f32;
    let outer_rad = (8.0 * scale).min(wf * 0.25).min(hf * 0.25);
    let fill_a: f32 = if wells.is_empty() { 236.0 } else { 250.0 };
    let rim_a: f32 = 228.0;
    let well_rad_base = 3.5 * scale;
    let px_count = (w as usize) * (h as usize);

    // Optional per-pixel glyph mask derived from captured Explorer overflow surface:
    // mask_cov[p] == 0   -> cover with our glass surface (100% hides native dark box)
    // mask_cov[p] == 255 -> transparent hole showing live native icon pixel
    // mono_ink[p] > 0    -> paint dark ink on light glass for dark-mode white monochrome icons
    let mut mask_cov: Vec<u8> = Vec::new();
    let mut mono_ink: Vec<u8> = Vec::new();
    let mut pixel_masked_well = vec![false; wells.len()];

    if let Some(cap) = captured_ov_bgra.filter(|c| c.len() >= px_count * 4) {
        mask_cov.resize(px_count, 0);
        mono_ink.resize(px_count, 0);
        let sample_px = |sx: i32, sy: i32| -> (u8, u8, u8) {
            let x = sx.clamp(0, w - 1);
            let y = sy.clamp(0, h - 1);
            let o = ((y * w + x) * 4) as usize;
            (cap[o + 2], cap[o + 1], cap[o])
        };
        let min_fg_pixels = (5.0 * scale * scale).round().max(4.0) as usize;
        let sample_half = (13.0 * scale).round() as i32;
        let icon_half = (10.5 * scale).round() as i32;

        for (wi, well) in wells.iter().enumerate() {
            let cx = ((well.left + well.right) * 0.5).round() as i32;
            let cy = ((well.top + well.bottom) * 0.5).round() as i32;
            let sx0 = (cx - sample_half).max(1);
            let sy0 = (cy - sample_half).max(1);
            let sx1 = (cx + sample_half).min(w - 2);
            let sy1 = (cy + sample_half).min(h - 2);
            if sx1 <= sx0 + 4 || sy1 <= sy0 + 4 {
                continue;
            }
            // Estimate native cell background RGB from the 4 outer corners around the 16x16 icon
            let c0 = sample_px(sx0, sy0);
            let c1 = sample_px(sx1, sy0);
            let c2 = sample_px(sx0, sy1);
            let c3 = sample_px(sx1, sy1);
            let mut rs = [c0.0, c1.0, c2.0, c3.0];
            let mut gs = [c0.1, c1.1, c2.1, c3.1];
            let mut bs = [c0.2, c1.2, c2.2, c3.2];
            rs.sort_unstable();
            gs.sort_unstable();
            bs.sort_unstable();
            let nb = (
                ((rs[1] as u16 + rs[2] as u16) / 2) as u8,
                ((gs[1] as u16 + gs[2] as u16) / 2) as u8,
                ((bs[1] as u16 + bs[2] as u16) / 2) as u8,
            );
            let nb_luma = rgb_luma(nb);

            let ix0 = (cx - icon_half).max(1);
            let iy0 = (cy - icon_half).max(1);
            let ix1 = (cx + icon_half).min(w - 2);
            let iy1 = (cy + icon_half).min(h - 2);

            let mut fg_cnt = 0usize;
            let mut fg_luma_sum = 0.0f32;
            let mut fg_sat_sum = 0.0f32;
            for py in iy0..=iy1 {
                for px in ix0..=ix1 {
                    let (r, g, b) = sample_px(px, py);
                    let diff = r.abs_diff(nb.0).max(g.abs_diff(nb.1)).max(b.abs_diff(nb.2));
                    if diff >= 18 {
                        fg_cnt += 1;
                        fg_luma_sum += rgb_luma((r, g, b));
                        let cmax = r.max(g).max(b) as f32;
                        let cmin = r.min(g).min(b) as f32;
                        fg_sat_sum += (cmax - cmin) / 255.0;
                    }
                }
            }
            if fg_cnt < min_fg_pixels {
                continue;
            }
            pixel_masked_well[wi] = true;
            let avg_luma = fg_luma_sum / fg_cnt as f32;
            let avg_sat = fg_sat_sum / fg_cnt as f32;
            let is_white_mono_on_light =
                is_light && nb_luma < 0.36 && avg_luma > 0.70 && avg_sat < 0.16;

            for py in iy0..=iy1 {
                for px in ix0..=ix1 {
                    let (r, g, b) = sample_px(px, py);
                    let diff = r.abs_diff(nb.0).max(g.abs_diff(nb.1)).max(b.abs_diff(nb.2));
                    if diff < 12 {
                        continue;
                    }
                    let idx = (py * w + px) as usize;
                    if is_white_mono_on_light {
                        let pl = rgb_luma((r, g, b));
                        let strength = ((pl - nb_luma) / (1.0 - nb_luma).max(0.15)).clamp(0.0, 1.0);
                        let ink = (strength * 245.0).round().clamp(0.0, 245.0) as u8;
                        if ink > mono_ink[idx] {
                            mono_ink[idx] = ink;
                        }
                    } else if diff >= 22 {
                        mask_cov[idx] = 255;
                    } else {
                        let soft = (((diff - 12) as f32 / 10.0) * 255.0).round().clamp(0.0, 255.0) as u8;
                        if soft > mask_cov[idx] {
                            mask_cov[idx] = soft;
                        }
                    }
                }
            }
        }
    }

    // Precompute fallback geometric wells once (skip any well already cleanly pixel-masked)
    struct PreWell {
        l: f32,
        t: f32,
        r: f32,
        b: f32,
        rad: f32,
        y_min: f32,
        y_max: f32,
    }
    let pad = 1.5 * scale;
    let fallback_wells: Vec<PreWell> = wells
        .iter()
        .enumerate()
        .filter(|&(wi, _)| !pixel_masked_well[wi])
        .map(|(_, well)| {
            let wrad = well_rad_base
                .min((well.right - well.left) * 0.28)
                .min((well.bottom - well.top) * 0.28);
            PreWell {
                l: well.left,
                t: well.top,
                r: well.right,
                b: well.bottom,
                rad: wrad,
                y_min: well.top - pad,
                y_max: well.bottom + pad,
            }
        })
        .collect();

    #[inline]
    fn rbox_sdf(px: f32, py: f32, l: f32, t: f32, r: f32, b: f32, rad: f32) -> f32 {
        let cx = (l + r) * 0.5;
        let cy = (t + b) * 0.5;
        let hx = ((r - l) * 0.5 - rad).max(0.0);
        let hy = ((b - t) * 0.5 - rad).max(0.0);
        let qx = (px - cx).abs() - hx;
        let qy = (py - cy).abs() - hy;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
    }

    let has_pixel_mask = !mask_cov.is_empty();
    let aa = 0.8 * scale;
    let mut row_wells: Vec<usize> = Vec::with_capacity(fallback_wells.len());

    for y in 0..h {
        let py = y as f32 + 0.5;
        let dy = (outer_rad - py).max(py - (hf - outer_rad)).max(0.0);
        let grad_t = py / hf.max(1.0);
        let sheen = 7.0 - 12.0 * grad_t;
        let fb_r = (bg.0 as f32 + sheen).clamp(0.0, 255.0);
        let fb_g = (bg.1 as f32 + sheen).clamp(0.0, 255.0);
        let fb_b = (bg.2 as f32 + sheen * 1.05).clamp(0.0, 255.0);

        row_wells.clear();
        for (fi, fw) in fallback_wells.iter().enumerate() {
            if py >= fw.y_min && py <= fw.y_max {
                row_wells.push(fi);
            }
        }
        let row_base = (y * w) as usize;

        for x in 0..w {
            let px = x as f32 + 0.5;
            let dx = (outer_rad - px).max(px - (wf - outer_rad)).max(0.0);
            let dist = dx.hypot(dy) - outer_rad;
            let p_idx = row_base + x as usize;
            let off = p_idx * 4;

            if dist > 0.6 * scale {
                bits[off] = 0;
                bits[off + 1] = 0;
                bits[off + 2] = 0;
                bits[off + 3] = 0;
                continue;
            }

            if has_pixel_mask {
                let mcov = mask_cov[p_idx];
                if mcov == 255 {
                    bits[off] = 0;
                    bits[off + 1] = 0;
                    bits[off + 2] = 0;
                    bits[off + 3] = 0;
                    continue;
                }
                let mink = mono_ink[p_idx];
                if mink > 0 {
                    let outer_cov = ((0.6 * scale - dist) / (1.1 * scale)).clamp(0.0, 1.0);
                    let t = mink as f32 / 255.0;
                    let cr = fb_r * (1.0 - t) + 24.0 * t;
                    let cg = fb_g * (1.0 - t) + 30.0 * t;
                    let cb = fb_b * (1.0 - t) + 42.0 * t;
                    let ca = fill_a * outer_cov;
                    let af = (ca / 255.0).clamp(0.0, 1.0);
                    bits[off] = (cb * af).round().clamp(0.0, 255.0) as u8;
                    bits[off + 1] = (cg * af).round().clamp(0.0, 255.0) as u8;
                    bits[off + 2] = (cr * af).round().clamp(0.0, 255.0) as u8;
                    bits[off + 3] = ca.round().clamp(0.0, 255.0) as u8;
                    continue;
                }
            }

            // Fallback tight icon-only cutout when PrintWindow capture wasn't available for this cell
            let mut min_wd = f32::MAX;
            for &fi in &row_wells {
                let fw = &fallback_wells[fi];
                if px >= fw.l - pad && px <= fw.r + pad {
                    let wd = rbox_sdf(px, py, fw.l, fw.t, fw.r, fw.b, fw.rad);
                    if wd < min_wd {
                        min_wd = wd;
                    }
                }
            }

            if min_wd <= -aa {
                bits[off] = 0;
                bits[off + 1] = 0;
                bits[off + 2] = 0;
                bits[off + 3] = 0;
                continue;
            }

            let outer_cov = ((0.6 * scale - dist) / (1.1 * scale)).clamp(0.0, 1.0);
            let rim_mix = if dist > -1.35 * scale {
                ((dist + 1.35 * scale) / (1.35 * scale)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cr = fb_r + (rim.0 as f32 - fb_r) * rim_mix;
            let cg = fb_g + (rim.1 as f32 - fb_g) * rim_mix;
            let cb = fb_b + (rim.2 as f32 - fb_b) * rim_mix;
            let mut ca = (fill_a + (rim_a - fill_a) * rim_mix) * outer_cov;

            if has_pixel_mask {
                let mcov = mask_cov[p_idx];
                if mcov > 0 {
                    ca *= 1.0 - (mcov as f32 / 255.0);
                }
            }
            if min_wd < aa {
                let hole_cov = ((min_wd + aa) / (2.0 * aa)).clamp(0.0, 1.0);
                ca *= hole_cov;
            }

            let af = (ca / 255.0).clamp(0.0, 1.0);
            bits[off] = (cb * af).round().clamp(0.0, 255.0) as u8;
            bits[off + 1] = (cg * af).round().clamp(0.0, 255.0) as u8;
            bits[off + 2] = (cr * af).round().clamp(0.0, 255.0) as u8;
            bits[off + 3] = ca.round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Renders premultiplied BGRA pixels for our front glass bar with anti-aliased tight icon-only
/// transparent cutouts (fallback entry point when no live `PrintWindow` capture is supplied).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn render_tray_overflow_front_bits(
    bits: &mut [u8],
    w: i32,
    h: i32,
    wells: &[TrayCutoutWell],
    bg: (u8, u8, u8),
    rim: (u8, u8, u8),
    is_light: bool,
    u: f32,
) {
    render_tray_overflow_front_bits_with_capture(bits, None, w, h, wells, bg, rim, is_light, u);
}

struct TrayOverflowUia {
    uia: IUIAutomation,
    cond: IUIAutomationCondition,
    cache: IUIAutomationCacheRequest,
}

impl TrayOverflowUia {
    unsafe fn new() -> Option<Self> {
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let btn_c = uia
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_ButtonControlTypeId.0),
            )
            .ok()?;
        let cond = uia
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_SplitButtonControlTypeId.0),
            )
            .ok()
            .and_then(|sp_c| uia.CreateOrCondition(&btn_c, &sp_c).ok())
            .unwrap_or(btn_c);
        let cache = uia.CreateCacheRequest().ok()?;
        let _ = cache.AddProperty(UIA_BoundingRectanglePropertyId);
        let _ = cache.SetTreeScope(TreeScope_Element);
        Some(Self { uia, cond, cache })
    }

    unsafe fn query_icon_rects(&self, ov: HWND) -> Vec<RECT> {
        let Ok(root) = self.uia.ElementFromHandle(ov) else {
            return Vec::new();
        };
        let Ok(arr) = root.FindAllBuildCache(TreeScope_Subtree, &self.cond, &self.cache) else {
            return Vec::new();
        };
        let cnt = arr.Length().unwrap_or(0).min(64);
        let mut out = Vec::with_capacity(cnt as usize);
        for i in 0..cnt {
            if let Ok(el) = arr.GetElement(i) {
                if let Ok(r) = el.CachedBoundingRectangle() {
                    if r.right > r.left && r.bottom > r.top {
                        out.push(r);
                    }
                }
            }
        }
        out
    }
}

/// Computes reveal opacity (`0` or `255`) for the front live-cutout overflow bar.
/// Shows immediately at full opacity as soon as UIA discovers stable icon wells (`<= 24ms` max)
/// so the bare dark Windows flyout never flashes on initial open.
pub(crate) fn tray_overflow_fade_alpha(
    elapsed_ms: u64,
    stable_frames: u32,
    has_wells: bool,
    ready_ms: Option<u64>,
) -> u8 {
    if !has_wells {
        return 0;
    }
    if ready_ms.is_some() || stable_frames >= 2 || elapsed_ms >= 24 {
        255
    } else {
        0
    }
}

/// Keeps the front live-cutout bar visible as long as Explorer's overflow island itself remains
/// genuinely open (including during right-click `#32768` context menus and transient UIA empty
/// polls), hiding immediately when Explorer closes or cloaks its overflow window.
#[allow(clippy::too_many_arguments)]
pub(crate) fn should_hide_tray_overflow_overlay(
    ov_open: bool,
    _had_fg: bool,
    _fg_is_ov: bool,
    _lost_fg_ticks: u32,
    _popup_menu_open: bool,
    _wells_count: usize,
    _had_wells: bool,
    _elapsed_ms: u64,
) -> bool {
    !ov_open
}

unsafe fn has_visible_win32_popup_menu() -> bool {
    if let Ok(hw) = FindWindowW(w!("#32768"), PCWSTR::null()) {
        if !hw.0.is_null() && IsWindowVisible(hw).as_bool() {
            return true;
        }
    }
    false
}

struct TrayOverflowBackdrop {
    hwnd: HWND,
    uia: Option<TrayOverflowUia>,
    dib: DibSurface,
    capture_dib: DibSurface,
    last_rc: RECT,
    last_wells: Vec<TrayCutoutWell>,
    last_theme_key: Option<((u8, u8, u8), (u8, u8, u8), bool)>,
    last_uia_poll: Instant,
    opened_at: Instant,
    ready_ms: Option<u64>,
    stable_frames: u32,
    uia_empty_polls: u8,
    had_wells: bool,
    had_fg: bool,
    lost_fg_ticks: u32,
    last_fade_alpha: u8,
    visible: bool,
    dismissed: bool,
}

impl TrayOverflowBackdrop {
    unsafe fn create_hidden(hinst: HINSTANCE) -> Self {
        use std::sync::Once;
        use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, WS_EX_TRANSPARENT};
        static REG: Once = Once::new();
        const CLS: PCWSTR = w!("AutumnTrayOverflowBackdropWnd");
        unsafe extern "system" fn backdrop_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        REG.call_once(|| {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(backdrop_wnd_proc),
                hInstance: hinst,
                lpszClassName: CLS,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
        });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            CLS,
            w!("AutumnTrayBackdrop"),
            WS_POPUP,
            0,
            0,
            16,
            16,
            None,
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default();
        let now = Instant::now();
        Self {
            hwnd,
            uia: TrayOverflowUia::new(),
            dib: DibSurface::new(),
            capture_dib: DibSurface::new(),
            last_rc: RECT::default(),
            last_wells: Vec::new(),
            last_theme_key: None,
            last_uia_poll: now - Duration::from_secs(1),
            opened_at: now,
            ready_ms: None,
            stable_frames: 0,
            uia_empty_polls: 0,
            had_wells: false,
            had_fg: false,
            lost_fg_ticks: 0,
            last_fade_alpha: 0,
            visible: false,
            dismissed: false,
        }
    }

    unsafe fn hide_immediately(&mut self) {
        if self.visible && !self.hwnd.0.is_null() {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            self.visible = false;
            self.last_fade_alpha = 0;
        }
        self.dismissed = true;
    }

    unsafe fn sync_frame(&mut self, ov: HWND, theme: crate::glass_menu::GlassMenuTheme) {
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, HWND_TOP, MSG, PM_REMOVE, PeekMessageW, SW_SHOWNA, TranslateMessage,
        };
        if self.dismissed || self.hwnd.0.is_null() || ov.0.is_null() || !IsWindow(Some(ov)).as_bool() {
            self.hide_immediately();
            return;
        }
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, Some(self.hwnd), 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let ov_open = is_overflow_actually_open(ov);
        let popup_open = has_visible_win32_popup_menu();
        let fg = GetForegroundWindow();
        let fg_is_ov = fg == ov;
        if fg_is_ov {
            self.had_fg = true;
            self.lost_fg_ticks = 0;
        } else {
            self.lost_fg_ticks = self.lost_fg_ticks.saturating_add(1);
        }
        let elapsed_ms = self.opened_at.elapsed().as_millis() as u64;

        let mut win_rc = RECT::default();
        if !ov_open
            || GetWindowRect(ov, &mut win_rc).is_err()
            || win_rc.right <= win_rc.left
            || win_rc.bottom <= win_rc.top
        {
            self.hide_immediately();
            return;
        }
        let mut ext_rc = RECT::default();
        let rc = if DwmGetWindowAttribute(
            ov,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut ext_rc as *mut RECT) as *mut c_void,
            size_of::<RECT>() as u32,
        )
        .is_ok()
            && ext_rc.right > ext_rc.left + 16
            && ext_rc.bottom > ext_rc.top + 16
            && ext_rc.left >= win_rc.left - 4
            && ext_rc.top >= win_rc.top - 4
            && ext_rc.right <= win_rc.right + 4
            && ext_rc.bottom <= win_rc.bottom + 4
        {
            ext_rc
        } else {
            win_rc
        };
        let w = (rc.right - rc.left).max(16);
        let h = (rc.bottom - rc.top).max(16);
        let dpi_raw = GetDpiForWindow(ov);
        let u = if dpi_raw >= 96 {
            (dpi_raw as f32 / 96.0).clamp(1.0, 4.0)
        } else {
            1.0
        };

        let size_changed = rc != self.last_rc;
        // Poll UIA aggressively (6-16ms) until icons settle on open so the bar snaps on
        // immediately alongside Explorer, then back off to 350ms steady-state polling for low CPU.
        let poll_interval_ms = if self.ready_ms.is_none() || self.last_wells.is_empty() {
            6
        } else if elapsed_ms < 320 {
            16
        } else {
            350
        };
        let should_poll_uia = size_changed
            || self.last_uia_poll.elapsed() >= Duration::from_millis(poll_interval_ms);
        let next_wells = if should_poll_uia {
            self.last_uia_poll = Instant::now();
            if self.uia.is_none() {
                self.uia = TrayOverflowUia::new();
            }
            let wells = if let Some(ref uia_ctx) = self.uia {
                let raw_btns = uia_ctx.query_icon_rects(ov);
                compute_tray_overflow_cutout_wells(rc, &raw_btns, u)
            } else {
                Vec::new()
            };
            if wells.is_empty() {
                self.uia_empty_polls = self.uia_empty_polls.saturating_add(1);
                let retried = if self.uia_empty_polls == 4
                    || self.uia_empty_polls == 8
                    || self.uia_empty_polls == 16
                {
                    self.uia = TrayOverflowUia::new();
                    if let Some(ref uia_ctx) = self.uia {
                        let raw_btns = uia_ctx.query_icon_rects(ov);
                        compute_tray_overflow_cutout_wells(rc, &raw_btns, u)
                    } else {
                        wells
                    }
                } else {
                    wells
                };
                if retried.is_empty() && self.had_wells && !self.last_wells.is_empty() && !size_changed {
                    self.last_wells.clone()
                } else {
                    if !retried.is_empty() {
                        self.uia_empty_polls = 0;
                    }
                    retried
                }
            } else {
                self.uia_empty_polls = 0;
                wells
            }
        } else {
            self.last_wells.clone()
        };

        if !next_wells.is_empty() {
            self.had_wells = true;
        }
        if should_hide_tray_overflow_overlay(
            ov_open,
            self.had_fg,
            fg_is_ov,
            self.lost_fg_ticks,
            popup_open,
            next_wells.len(),
            self.had_wells,
            elapsed_ms,
        ) {
            self.hide_immediately();
            return;
        }

        let wells_changed = next_wells != self.last_wells;
        if next_wells.is_empty() {
            self.stable_frames = 0;
        } else if !size_changed && !wells_changed {
            self.stable_frames = self.stable_frames.saturating_add(1);
        } else {
            self.stable_frames = 1;
        }
        if self.ready_ms.is_none()
            && !next_wells.is_empty()
            && (self.stable_frames >= 2 || elapsed_ms >= 24)
        {
            self.ready_ms = Some(elapsed_ms);
        }
        let fade_alpha = tray_overflow_fade_alpha(
            elapsed_ms,
            self.stable_frames,
            !next_wells.is_empty(),
            self.ready_ms,
        );
        if fade_alpha == 0 {
            self.last_rc = rc;
            self.last_wells = next_wells;
            return;
        }

        let (bg, rim, _, is_light) = resolve_tray_overflow_surface_colors(theme);
        let tkey = (bg, rim, is_light);
        let theme_changed = self.last_theme_key != Some(tkey);
        let need_redraw = size_changed
            || wells_changed
            || theme_changed
            || !self.visible
            || self.last_fade_alpha == 0;
        let need_ulw = need_redraw || fade_alpha != self.last_fade_alpha;

        if need_redraw {
            self.last_rc = rc;
            self.last_wells = next_wells;
            self.last_theme_key = Some(tkey);
            if self.dib.ensure_size(w, h) {
                // Capture Explorer's XAML overflow surface once per layout change so we can mask
                // strictly around each icon's true glyph pixels (zero black boxes around icons!).
                let cap_ok = !self.last_wells.is_empty()
                    && self.capture_dib.ensure_size(w, h)
                    && {
                        self.capture_dib.bits_mut().fill(0);
                        PrintWindow(ov, self.capture_dib.mem_dc, PW_RENDERFULLCONTENT_FLAG).as_bool()
                    };
                let cap_slice = if cap_ok {
                    Some(self.capture_dib.bits_mut() as &[u8])
                } else {
                    None
                };
                render_tray_overflow_front_bits_with_capture(
                    self.dib.bits_mut(),
                    cap_slice,
                    w,
                    h,
                    &self.last_wells,
                    bg,
                    rim,
                    is_light,
                    u,
                );
            }
        }

        if need_ulw {
            let dst = POINT { x: rc.left, y: rc.top };
            let sz = SIZE { cx: w, cy: h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: fade_alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let ulw_ok = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&dst),
                Some(&sz),
                Some(self.dib.mem_dc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .is_ok();
            self.last_fade_alpha = if ulw_ok { fade_alpha } else { 0 };
        }

        // Live-cutout front overlay sits immediately ABOVE `ov` (`GW_HWNDPREV` boundary) so it
        // stays strictly below any Windows tooltip or context menu spawned above `ov`.
        // Walk past `self.hwnd` so even if `self.hwnd` spawned just above `ov` in Z-order,
        // `SetWindowPos(..., SWP_SHOWWINDOW)` always executes cleanly.
        let mut cand = GetWindow(ov, GW_HWNDPREV).unwrap_or_default();
        let directly_above_ov = cand == self.hwnd;
        for _ in 0..8 {
            if cand.0.is_null() || cand != self.hwnd {
                break;
            }
            cand = GetWindow(cand, GW_HWNDPREV).unwrap_or_default();
        }
        let is_vis_now = IsWindowVisible(self.hwnd).as_bool();
        if !directly_above_ov || !self.visible || !is_vis_now {
            let ov_topmost = (GetWindowLongW(ov, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0;
            let insert_after = if !cand.0.is_null() && cand != ov {
                cand
            } else if ov_topmost {
                HWND_TOPMOST
            } else {
                HWND_TOP
            };
            let swp_ok = SetWindowPos(
                self.hwnd,
                Some(insert_after),
                rc.left,
                rc.top,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            )
            .is_ok();
            let prev_now = GetWindow(ov, GW_HWNDPREV).unwrap_or_default();
            let stuck_below_ov = !popup_open && prev_now != self.hwnd;
            if !swp_ok || !IsWindowVisible(self.hwnd).as_bool() || stuck_below_ov {
                let fallback_after = if ov_topmost { HWND_TOPMOST } else { HWND_TOP };
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(fallback_after),
                    rc.left,
                    rc.top,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                );
                let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            }
            self.visible = IsWindowVisible(self.hwnd).as_bool();
        } else if size_changed {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                rc.left,
                rc.top,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
        }
    }
}

impl Drop for TrayOverflowBackdrop {
    fn drop(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

unsafe fn anchor_and_monitor_tray_overflow(
    hinst: HINSTANCE,
    ov: HWND,
    tray: HWND,
    was_tray_hidden: bool,
    saved_wa: &[(RECT, RECT)],
    anchor_rect: RECT,
    edge: MacDockEdge,
    menu_theme: crate::glass_menu::GlassMenuTheme,
) {
    let mut backdrop = TrayOverflowBackdrop::create_hidden(hinst);
    let position_ov = |target_ov: HWND, activate_show: bool| {
        let mut ov_rc = RECT::default();
        if GetWindowRect(target_ov, &mut ov_rc).is_ok() {
            let ov_w = (ov_rc.right - ov_rc.left).max(100);
            let ov_h = (ov_rc.bottom - ov_rc.top).max(60);
            let cx = (anchor_rect.left + anchor_rect.right) / 2;
            let cy = (anchor_rect.top + anchor_rect.bottom) / 2;
            let mut mon_rc = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            };
            let hmon = MonitorFromPoint(POINT { x: cx, y: cy }, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                mon_rc = mi.rcMonitor;
            }
            let (tx, ty) = compute_tray_overflow_pos(anchor_rect, edge, mon_rc, ov_w, ov_h);
            if activate_show || ov_rc.left != tx || ov_rc.top != ty {
                let flags = if activate_show {
                    SWP_NOSIZE | SWP_SHOWWINDOW
                } else {
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER
                };
                let insert_after = if activate_show { Some(HWND_TOPMOST) } else { None };
                let _ = SetWindowPos(target_ov, insert_after, tx, ty, 0, 0, flags);
            }
        }
    };
    apply_dock_theme_to_tray_overflow(ov, menu_theme);
    position_ov(ov, true);
    if was_tray_hidden {
        let _ = crate::taskbar_hide::TaskbarHider::restore_work_areas_and_refit(saved_wa);
    }
    let _ = AllowSetForegroundWindow(ASFW_ANY);
    let _ = SetForegroundWindow(ov);

    // Keep Shell_TrayWnd clipped to 0x0 while overflow is open so Explorer does not
    // auto-dismiss its owned XAML island; capture layout immediately (6ms) and stay visible
    // until Explorer closes/unloads the overflow island.
    TRAY_OVERFLOW_SUMMONING.store(false, std::sync::atomic::Ordering::SeqCst);
    let wait_start = Instant::now();
    let mut settled_reanchor = false;
    while !backdrop.dismissed
        && is_overflow_actually_open(ov)
        && wait_start.elapsed() < Duration::from_secs(30)
        && !TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst)
    {
        if !settled_reanchor && wait_start.elapsed() >= Duration::from_millis(32) {
            settled_reanchor = true;
            position_ov(ov, false);
            if was_tray_hidden {
                let _ = crate::taskbar_hide::TaskbarHider::restore_work_areas_and_refit(saved_wa);
            }
        }
        backdrop.sync_frame(ov, menu_theme);
        if backdrop.dismissed {
            break;
        }
        let step_ms = if backdrop.ready_ms.is_none() {
            6
        } else if wait_start.elapsed() < Duration::from_millis(320) {
            16
        } else {
            45
        };
        std::thread::sleep(Duration::from_millis(step_ms));
    }
    backdrop.hide_immediately();
    drop(backdrop);

    // If a right-click tray context menu (#32768) opened right as the overflow dismissed,
    // wait quietly (with our front overlay ALREADY hidden!) until the menu finishes so we
    // never dismiss a Shell-owned context menu while re-hiding Shell_TrayWnd.
    if was_tray_hidden {
        let menu_wait = Instant::now();
        while has_visible_win32_popup_menu()
            && menu_wait.elapsed() < Duration::from_secs(15)
            && !TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst)
        {
            std::thread::sleep(Duration::from_millis(40));
        }
        sync_rehide_tray_window(tray, true);
        let _ = crate::taskbar_hide::TaskbarHider::restore_work_areas_and_refit(saved_wa);
    }
    TRAY_OVERFLOW_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
}

fn retry_hidden_tray_overflow_win_b(
    hinst: HINSTANCE,
    anchor_rect: RECT,
    edge: MacDockEdge,
    menu_theme: crate::glass_menu::GlassMenuTheme,
) {
    if TRAY_OVERFLOW_SUMMONING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    TRAY_OVERFLOW_ABORT.store(false, std::sync::atomic::Ordering::SeqCst);
    let hinst_raw = hinst.0 as isize;
    std::thread::spawn(move || unsafe {
        struct BusyGuard;
        impl Drop for BusyGuard {
            fn drop(&mut self) {
                TRAY_OVERFLOW_SUMMONING.store(false, std::sync::atomic::Ordering::SeqCst);
                TRAY_OVERFLOW_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _guard = BusyGuard;

        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let tray = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
        let was_tray_hidden = !tray.0.is_null() && !IsWindowVisible(tray).as_bool();
        let saved_wa = if was_tray_hidden {
            crate::taskbar_hide::TaskbarHider::snapshot_work_areas()
        } else {
            Vec::new()
        };
        TRAY_OVERFLOW_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);

        if was_tray_hidden {
            wake_hidden_tray_for_overflow(tray);
            let _ = crate::taskbar_hide::TaskbarHider::restore_work_areas_and_refit(&saved_wa);
            std::thread::sleep(Duration::from_millis(60));
        }
        let ov = trigger_tray_chevron_win_b(tray);
        if !ov.0.is_null() {
            anchor_and_monitor_tray_overflow(
                HINSTANCE(hinst_raw as *mut c_void),
                ov,
                tray,
                was_tray_hidden,
                &saved_wa,
                anchor_rect,
                edge,
                menu_theme,
            );
        } else {
            sync_rehide_tray_window(tray, was_tray_hidden);
            if was_tray_hidden {
                let _ = crate::taskbar_hide::TaskbarHider::restore_work_areas_and_refit(&saved_wa);
            }
            TRAY_OVERFLOW_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        if com_ok {
            CoUninitialize();
        }
    });
}

fn toggle_hidden_tray_overflow(
    hinst: HINSTANCE,
    dock_hwnd: HWND,
    notify_hwnd: HWND,
    anchor_rect: RECT,
    edge: MacDockEdge,
    menu_theme: crate::glass_menu::GlassMenuTheme,
) {
    // Debounce accidental double-clicks on `^` so click #2 never fights click #1's XAML wake/dismiss.
    let now_ms = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    let prev_ms = TRAY_OVERFLOW_LAST_CLICK_MS.load(std::sync::atomic::Ordering::SeqCst);
    if !should_accept_tray_overflow_click(now_ms, prev_ms) {
        return;
    }
    TRAY_OVERFLOW_LAST_CLICK_MS.store(now_ms, std::sync::atomic::Ordering::SeqCst);

    unsafe {
        let vis_ov = find_tray_overflow_hwnd(true);
        if !vis_ov.0.is_null() {
            let _ = ShowWindow(vis_ov, SW_HIDE);
            let _ = PostMessageW(Some(vis_ov), WM_NULL, WPARAM(0), LPARAM(0));
            return;
        }
    }
    if TRAY_OVERFLOW_SUMMONING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    TRAY_OVERFLOW_ABORT.store(false, std::sync::atomic::Ordering::SeqCst);
    let hinst_raw = hinst.0 as isize;
    let dock_raw = dock_hwnd.0 as isize;
    let notify_raw = notify_hwnd.0 as isize;
    std::thread::spawn(move || unsafe {
        struct BusyGuard {
            notify_raw: isize,
        }
        impl Drop for BusyGuard {
            fn drop(&mut self) {
                TRAY_OVERFLOW_SUMMONING.store(false, std::sync::atomic::Ordering::SeqCst);
                TRAY_OVERFLOW_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
                let nhw = HWND(self.notify_raw as *mut c_void);
                if !nhw.0.is_null() && unsafe { IsWindow(Some(nhw)).as_bool() } {
                    let _ = unsafe {
                        PostMessageW(Some(nhw), WM_APP_TRAY_OVERFLOW_DONE, WPARAM(0), LPARAM(0))
                    };
                }
            }
        }
        let _guard = BusyGuard { notify_raw };

        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let tray = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
        let was_tray_hidden = !tray.0.is_null() && !IsWindowVisible(tray).as_bool();
        let saved_wa = if was_tray_hidden {
            crate::taskbar_hide::TaskbarHider::snapshot_work_areas()
        } else {
            Vec::new()
        };
        TRAY_OVERFLOW_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);

        // 1. Grant foreground handoff BEFORE waking or invoking Explorer so Win11's XAML
        // overflow island is permitted to activate cleanly.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if was_tray_hidden {
            wake_hidden_tray_for_overflow(tray);
            // Explorer asynchronously re-asserts its native AppBar work area when Shell_TrayWnd
            // wakes: immediately restore the dock's reserved work area so maximized apps never jump!
            let _ = crate::taskbar_hide::TaskbarHider::restore_work_areas_and_refit(&saved_wa);
        }

        let mut ov = HWND::default();
        if !tray.0.is_null() {
            // Up to 350ms cumulative wake budget (35 + 95 + 220ms) for cold Win11 XAML islands.
            let wake_delays: &[u64] = if was_tray_hidden {
                &[35, 95, 220]
            } else {
                &[0, 120]
            };
            let mut uia_attempts = 0u32;
            for &delay_ms in wake_delays {
                if TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                if delay_ms > 0 {
                    std::thread::sleep(Duration::from_millis(delay_ms));
                }
                // Catch a late-opening flyout before issuing another Toggle().
                ov = find_tray_overflow_hwnd(true);
                if !ov.0.is_null() {
                    break;
                }
                if trigger_tray_chevron_uia(tray) {
                    uia_attempts += 1;
                    for _ in 0..46 {
                        if TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst) {
                            break;
                        }
                        ov = find_tray_overflow_hwnd(true);
                        if !ov.0.is_null() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(6));
                    }
                    if !ov.0.is_null() || uia_attempts >= 2 {
                        break;
                    }
                }
            }
            if ov.0.is_null() && !TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst) {
                ov = trigger_tray_chevron_bm_click(tray);
            }
            if ov.0.is_null() && !TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst) {
                ov = trigger_tray_chevron_win_b(tray);
            }
        }

        if !ov.0.is_null() {
            anchor_and_monitor_tray_overflow(
                HINSTANCE(hinst_raw as *mut c_void),
                ov,
                tray,
                was_tray_hidden,
                &saved_wa,
                anchor_rect,
                edge,
                menu_theme,
            );
        } else {
            sync_rehide_tray_window(tray, was_tray_hidden);
            if was_tray_hidden {
                let _ = crate::taskbar_hide::TaskbarHider::restore_work_areas_and_refit(&saved_wa);
            }
            TRAY_OVERFLOW_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
            // Tier 2 fallback: marshal back to the UI thread owning `dhw` so CreatePopupMenu +
            // TrackPopupMenu always executes on the window's owning thread.
            if !TRAY_OVERFLOW_ABORT.load(std::sync::atomic::Ordering::SeqCst) {
                let dhw = HWND(dock_raw as *mut c_void);
                let nhw = HWND(notify_raw as *mut c_void);
                let _ = enqueue_tray_overflow_fallback(dhw, nhw, anchor_rect, edge);
            }
        }
        if com_ok {
            CoUninitialize();
        }
    });
}

fn send_single_key(vk: u16) {
    let seq = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&seq, size_of::<INPUT>() as i32);
    }
}

fn send_win_chord(vk_byte: u16) {
    let seq = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_LWIN,
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk_byte),
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk_byte),
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_LWIN,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&seq, size_of::<INPUT>() as i32);
    }
}

/// Computes the right-click GlassMenu color theme matching the active dock surface (Issue #5):
/// - Transparent / barless dock -> crisp white background with black text.
/// - Custom dock background color -> exact matching color with auto black/white text by luminance.
/// - Wallpaper-matched dock -> live wallpaper glass surface with auto black/white text.
/// - Standard theme dock -> theme shelf color with auto black/white text.
pub(crate) fn compute_dock_glass_menu_theme(cfg: &AppConfig) -> crate::glass_menu::GlassMenuTheme {
    let pal = effective_taskbar_palette(cfg);
    let spec = resolve_shelf_spec(cfg);
    let font_size_px = cfg.w_apps.label_font_size_px.clamp(10, 20) as f32;
    let custom_font_rgb = cfg
        .w_apps
        .custom_font_rgb
        .or(cfg.w_clock.custom_text_rgb)
        .or(cfg.w_tray.custom_icon_rgb)
        .map(unpack_rgb);
    if is_dock_surface_transparent(cfg) {
        let rim = if cfg.amber_border && cfg.tb_theme == TaskbarTheme::AutumnCrystal {
            Some((spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2))
        } else {
            Some((188, 198, 214))
        };
        let font_rgb = custom_font_rgb.filter(|&c| rgb_luma(c) < 0.72);
        return crate::glass_menu::GlassMenuTheme {
            is_light: true,
            accent_rgb: pal.accent,
            bg_rgb: Some((250, 251, 254)),
            rim_rgb: rim,
            font_rgb,
            font_size_px,
        };
    }
    let bg_rgb = if let Some(hex) = cfg.w_shelf.custom_bg_rgb {
        unpack_rgb(hex)
    } else if cfg.tb_match_wallpaper {
        let prof = crate::theme::resolve_wallpaper_profile(cfg);
        prof.glass_gradient_for_edge(cfg.mac_dock_edge, spec.light_mode_paper).1
    } else if spec.light_mode_paper {
        (244, 247, 252)
    } else {
        spec.bg_mid
    };
    let bg_luma = rgb_luma(bg_rgb);
    let is_light = bg_luma > 0.54;
    let rim_rgb = if cfg.amber_border && cfg.tb_theme == TaskbarTheme::AutumnCrystal {
        Some((spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2))
    } else {
        Some(shade_rgb(bg_rgb, if is_light { -34 } else { 42 }))
    };
    let font_rgb = custom_font_rgb.filter(|&c| (rgb_luma(c) - bg_luma).abs() > 0.22);
    crate::glass_menu::GlassMenuTheme {
        is_light,
        accent_rgb: pal.accent,
        bg_rgb: Some(bg_rgb),
        rim_rgb,
        font_rgb,
        font_size_px,
    }
}

static EMOJI_PANEL_SUMMONING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static EMOJI_PANEL_LAST_CLICK_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

unsafe fn find_visible_process_flyout_hwnd(target_exe_lower: &str, max_w: i32, max_h: i32) -> HWND {
    struct SearchCtx<'a> {
        exe_lower: &'a str,
        max_w: i32,
        max_h: i32,
        found: HWND,
    }
    unsafe extern "system" fn enum_cb(hw: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut SearchCtx<'_>);
        if !IsWindowVisible(hw).as_bool() || is_hwnd_cloaked(hw) {
            return BOOL(1);
        }
        let mut rc = RECT::default();
        if GetWindowRect(hw, &mut rc).is_err() {
            return BOOL(1);
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w < 160 || h < 140 || w > ctx.max_w || h > ctx.max_h {
            return BOOL(1);
        }
        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hw, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }
        if let Ok(hp) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0u16; 260];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                hp,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok();
            let _ = CloseHandle(hp);
            if ok && len > 0 {
                let path = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
                if path.ends_with(ctx.exe_lower) {
                    ctx.found = hw;
                    return BOOL(0);
                }
            }
        }
        BOOL(1)
    }
    let mut ctx = SearchCtx {
        exe_lower: target_exe_lower,
        max_w,
        max_h,
        found: HWND::default(),
    };
    let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut _ as isize));
    ctx.found
}

/// Summons (or toggles closed) the native Windows 11 Emoji & Symbols picker (`Win+.`) and
/// repositions it cleanly anchored to the dock's Emoji button (`anchor_rect`), matching `^` Hidden Icons.
fn toggle_anchored_emoji_panel(anchor_rect: RECT, edge: MacDockEdge) {
    let now_ms = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    let prev_ms = EMOJI_PANEL_LAST_CLICK_MS.load(Ordering::SeqCst);
    if prev_ms != 0 && now_ms.saturating_sub(prev_ms) < 400 {
        return;
    }
    EMOJI_PANEL_LAST_CLICK_MS.store(now_ms, Ordering::SeqCst);
    if EMOJI_PANEL_SUMMONING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || unsafe {
        struct EmojiGuard;
        impl Drop for EmojiGuard {
            fn drop(&mut self) {
                EMOJI_PANEL_SUMMONING.store(false, Ordering::SeqCst);
            }
        }
        let _guard = EmojiGuard;

        let cx = (anchor_rect.left + anchor_rect.right) / 2;
        let cy = (anchor_rect.top + anchor_rect.bottom) / 2;
        let mut mon_rc = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let hmon = MonitorFromPoint(POINT { x: cx, y: cy }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            mon_rc = mi.rcMonitor;
        }
        let max_w = (((mon_rc.right - mon_rc.left) as f32) * 0.85) as i32;
        let max_h = (((mon_rc.bottom - mon_rc.top) as f32) * 0.85) as i32;

        // If Emoji picker is already visible, dismiss it cleanly on second click.
        let existing = find_visible_process_flyout_hwnd("textinputhost.exe", max_w, max_h);
        if !existing.0.is_null() {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            send_win_chord(0xBE);
            return;
        }

        let _ = AllowSetForegroundWindow(ASFW_ANY);
        send_win_chord(0xBE); // Win+. Windows Emoji & Symbols Picker

        let mut target = HWND::default();
        for _ in 0..35 {
            std::thread::sleep(Duration::from_millis(20));
            let hw = find_visible_process_flyout_hwnd("textinputhost.exe", max_w, max_h);
            if !hw.0.is_null() {
                target = hw;
                break;
            }
        }
        if !target.0.is_null() {
            let anchor_once = |hw: HWND| {
                let mut rc = RECT::default();
                if GetWindowRect(hw, &mut rc).is_ok() {
                    let w = (rc.right - rc.left).max(200);
                    let h = (rc.bottom - rc.top).max(200);
                    let (tx, ty) = compute_tray_overflow_pos(anchor_rect, edge, mon_rc, w, h);
                    let _ = SetWindowPos(
                        hw,
                        Some(HWND_TOPMOST),
                        tx,
                        ty,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            };
            anchor_once(target);
            std::thread::sleep(Duration::from_millis(45));
            if IsWindowVisible(target).as_bool() && !is_hwnd_cloaked(target) {
                anchor_once(target);
            }
            std::thread::sleep(Duration::from_millis(75));
            if IsWindowVisible(target).as_bool() && !is_hwnd_cloaked(target) {
                anchor_once(target);
            }
        }
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct InstalledKeyboardLayout {
    hkl: isize,
    lang_code: String,
    region_code: String,
    display_name: String,
}

impl InstalledKeyboardLayout {
    fn badge_tag(&self) -> String {
        if self.region_code.is_empty() {
            self.lang_code.clone()
        } else {
            format!("{}\n{}", self.lang_code, self.region_code)
        }
    }
}

#[cfg(not(test))]
unsafe fn locale_info_string(lcid: u32, lctype: u32) -> String {
    use windows::Win32::Globalization::GetLocaleInfoW;
    let mut buf = [0u16; 96];
    let n = GetLocaleInfoW(lcid, lctype, Some(&mut buf));
    if n > 1 {
        String::from_utf16_lossy(&buf[..(n as usize - 1)])
            .trim()
            .to_string()
    } else {
        String::new()
    }
}

fn format_lang_tag_from_lcid(lang_id: u32) -> (String, String, String) {
    #[cfg(not(test))]
    unsafe {
        use windows::Win32::Globalization::{
            LOCALE_SABBREVLANGNAME, LOCALE_SISO3166CTRYNAME, LOCALE_SISO639LANGNAME2,
            LOCALE_SLOCALIZEDDISPLAYNAME,
        };
        if lang_id != 0 {
            let mut lang = locale_info_string(lang_id, LOCALE_SISO639LANGNAME2)
                .to_ascii_uppercase();
            if lang.is_empty() {
                lang = locale_info_string(lang_id, LOCALE_SABBREVLANGNAME)
                    .to_ascii_uppercase();
            }
            let lang3: String = if lang.is_empty() {
                "ENG".to_string()
            } else {
                lang.chars().take(3).collect()
            };
            let region: String = locale_info_string(lang_id, LOCALE_SISO3166CTRYNAME)
                .to_ascii_uppercase()
                .chars()
                .take(2)
                .collect();
            let loc_name = locale_info_string(lang_id, LOCALE_SLOCALIZEDDISPLAYNAME);
            let display = if loc_name.is_empty() {
                if region.is_empty() {
                    lang3.clone()
                } else {
                    format!("{} ({})", lang3, region)
                }
            } else if region.is_empty() {
                format!("{} — {}", lang3, loc_name)
            } else {
                format!("{} ({}) — {}", lang3, region, loc_name)
            };
            return (lang3, region, display);
        }
    }
    #[cfg(test)]
    let _ = lang_id;
    ("ENG".to_string(), "US".to_string(), "ENG (US) — English (United States)".to_string())
}

fn query_active_hkl_for_window(panes: &[DockMonitorPane], fg: HWND) -> isize {
    #[cfg(not(test))]
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList};
        let is_own_pane = panes.iter().any(|p| p.hwnd == fg || p.top_hwnd == fg);
        let tid = if !fg.0.is_null() && !is_own_pane {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let hkl = GetKeyboardLayout(tid);
        if (hkl.0 as usize & 0xFFFF) != 0 {
            return hkl.0 as isize;
        }
        let hkl0 = GetKeyboardLayout(0);
        if (hkl0.0 as usize & 0xFFFF) != 0 {
            return hkl0.0 as isize;
        }
        let mut list = [windows::Win32::UI::Input::KeyboardAndMouse::HKL::default(); 16];
        let count = GetKeyboardLayoutList(Some(&mut list));
        if count > 0 {
            return list[0].0 as isize;
        }
    }
    #[cfg(test)]
    let _ = (panes, fg);
    0x0409_0409
}

fn enumerate_installed_keyboard_layouts() -> Vec<InstalledKeyboardLayout> {
    #[cfg(not(test))]
    unsafe {
        use windows::Win32::Globalization::GetUserDefaultUILanguage;
        use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList;
        let mut list = [windows::Win32::UI::Input::KeyboardAndMouse::HKL::default(); 32];
        let count = GetKeyboardLayoutList(Some(&mut list)).clamp(0, list.len() as i32) as usize;
        let mut out = Vec::with_capacity(count.max(1));
        let mut seen = HashSet::new();
        for &hkl in &list[..count] {
            let raw = hkl.0 as isize;
            if raw == 0 || !seen.insert(raw) {
                continue;
            }
            let lang_id = (raw as usize & 0xFFFF) as u32;
            let (lang_code, region_code, display_name) = format_lang_tag_from_lcid(lang_id);
            out.push(InstalledKeyboardLayout {
                hkl: raw,
                lang_code,
                region_code,
                display_name,
            });
        }
        if !out.is_empty() {
            return out;
        }
        let ui_lang = GetUserDefaultUILanguage() as u32;
        let (lang_code, region_code, display_name) = format_lang_tag_from_lcid(ui_lang);
        return vec![InstalledKeyboardLayout {
            hkl: ui_lang as isize,
            lang_code,
            region_code,
            display_name,
        }];
    }
    #[cfg(test)]
    vec![InstalledKeyboardLayout {
        hkl: 0x0409_0409,
        lang_code: "ENG".to_string(),
        region_code: "US".to_string(),
        display_name: "ENG (US) — English (United States)".to_string(),
    }]
}

fn apply_keyboard_layout_to_window(target_fg: HWND, hkl_raw: isize) {
    #[cfg(not(test))]
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            ActivateKeyboardLayout, HKL, KLF_SETFORPROCESS,
        };
        use windows::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, GUITHREADINFO};
        const WM_INPUTLANGCHANGEREQUEST_MSG: u32 = 0x0050;
        let _ = ActivateKeyboardLayout(HKL(hkl_raw as *mut c_void), KLF_SETFORPROCESS);
        if !target_fg.0.is_null() && IsWindow(Some(target_fg)).as_bool() {
            let _ = PostMessageW(
                Some(target_fg),
                WM_INPUTLANGCHANGEREQUEST_MSG,
                WPARAM(0),
                LPARAM(hkl_raw),
            );
            let tid = GetWindowThreadProcessId(target_fg, None);
            if tid != 0 {
                let mut gti = GUITHREADINFO {
                    cbSize: size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                if GetGUIThreadInfo(tid, &mut gti).is_ok()
                    && !gti.hwndFocus.0.is_null()
                    && gti.hwndFocus != target_fg
                {
                    let _ = PostMessageW(
                        Some(gti.hwndFocus),
                        WM_INPUTLANGCHANGEREQUEST_MSG,
                        WPARAM(0),
                        LPARAM(hkl_raw),
                    );
                }
            }
            let _ = SetForegroundWindow(target_fg);
        }
    }
    #[cfg(test)]
    let _ = (target_fg, hkl_raw);
}

fn query_active_input_lang_tag(panes: &[DockMonitorPane]) -> String {
    #[cfg(not(test))]
    unsafe {
        use windows::Win32::Globalization::GetUserDefaultUILanguage;
        let fg = GetForegroundWindow();
        let hkl = query_active_hkl_for_window(panes, fg);
        let mut lang_id = (hkl as usize & 0xFFFF) as u32;
        if lang_id == 0 {
            lang_id = GetUserDefaultUILanguage() as u32;
        }
        let (lang3, region, _) = format_lang_tag_from_lcid(lang_id);
        if region.is_empty() {
            lang3
        } else {
            format!("{}\n{}", lang3, region)
        }
    }
    #[cfg(test)]
    {
        let _ = panes;
        "ENG\nUS".to_string()
    }
}

unsafe fn draw_emoji_key_badge(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    fg: (u8, u8, u8),
    accent: (u8, u8, u8),
    hovered: bool,
    u: f32,
) {
    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let span = (rect.right - rect.left).min(rect.bottom - rect.top);
    let r = (span * 0.27).clamp(5.8 * u, 19.0 * u);
    let sw = (r * 0.17).clamp(1.35 * u, 2.8 * u);
    let col = if hovered { accent } else { fg };
    br.SetColor(&rgba(col.0, col.1, col.2, if hovered { 0.98 } else { 0.88 }));
    rt.DrawEllipse(
        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: r,
            radiusY: r,
        },
        br,
        sw,
        None,
    );
    // Eyes
    let eye_r = (r * 0.14).max(1.05 * u);
    for dx in [-0.34f32, 0.34f32] {
        rt.FillEllipse(
            &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                point: Vector2 { X: cx + dx * r, Y: cy - 0.18 * r },
                radiusX: eye_r,
                radiusY: eye_r,
            },
            br,
        );
    }
    // Smile polyline
    let smile_pts = [
        Vector2 { X: cx - 0.42 * r, Y: cy + 0.18 * r },
        Vector2 { X: cx - 0.18 * r, Y: cy + 0.42 * r },
        Vector2 { X: cx + 0.18 * r, Y: cy + 0.42 * r },
        Vector2 { X: cx + 0.42 * r, Y: cy + 0.18 * r },
    ];
    for pair in smile_pts.windows(2) {
        rt.DrawLine(pair[0], pair[1], br, sw * 0.94, None);
    }
}

unsafe fn draw_input_indicator_badge(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    tf_main: Option<&IDWriteTextFormat>,
    tf_sub: Option<&IDWriteTextFormat>,
    rect: D2D_RECT_F,
    tag: &str,
    fg: (u8, u8, u8),
    accent: (u8, u8, u8),
    hovered: bool,
    u: f32,
) {
    let col = if hovered { accent } else { fg };
    if hovered {
        let h_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: rect.left + 1.0 * u,
                top: rect.top + 3.0 * u,
                right: rect.right - 1.0 * u,
                bottom: rect.bottom - 3.0 * u,
            },
            radiusX: 7.0 * u,
            radiusY: 7.0 * u,
        };
        br.SetColor(&rgba(accent.0, accent.1, accent.2, 0.18));
        rt.FillRoundedRectangle(&h_rr, br);
    }
    let Some(fmt_main) = tf_main else {
        return;
    };
    let clean = tag.trim();
    let (line1, line2) = if let Some((a, b)) = clean.split_once('\n') {
        let l1 = if a.trim().is_empty() { "ENG" } else { a.trim() };
        (l1, b.trim())
    } else if clean.is_empty() {
        ("ENG", "")
    } else {
        (clean, "")
    };
    let pad_x = 1.0 * u;
    let h = (rect.bottom - rect.top).max(16.0 * u);
    if !line2.is_empty() && h >= 26.0 * u {
        let mid_y = rect.top + h * 0.52;
        let top_r = D2D_RECT_F {
            left: rect.left + pad_x,
            top: rect.top + 2.0 * u,
            right: rect.right - pad_x,
            bottom: mid_y + 1.0 * u,
        };
        let bot_r = D2D_RECT_F {
            left: rect.left + pad_x,
            top: mid_y - 1.0 * u,
            right: rect.right - pad_x,
            bottom: rect.bottom - 2.0 * u,
        };
        br.SetColor(&rgba(col.0, col.1, col.2, if hovered { 1.0 } else { 0.96 }));
        draw_d2d_text(rt, line1, fmt_main, &top_r, br);
        br.SetColor(&rgba(col.0, col.1, col.2, if hovered { 0.92 } else { 0.78 }));
        draw_d2d_text(rt, line2, tf_sub.unwrap_or(fmt_main), &bot_r, br);
    } else {
        let tr = D2D_RECT_F {
            left: rect.left + pad_x,
            top: rect.top + 1.0 * u,
            right: rect.right - pad_x,
            bottom: rect.bottom - 1.0 * u,
        };
        br.SetColor(&rgba(col.0, col.1, col.2, if hovered { 1.0 } else { 0.95 }));
        draw_d2d_text(rt, line1, fmt_main, &tr, br);
    }
}

unsafe fn run_as_admin(target: &str) {
    let verb = to_wide("runas");
    let file = to_wide(target);
    let _ = ShellExecuteW(
        None,
        PCWSTR(verb.as_ptr()),
        PCWSTR(file.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
}

unsafe fn open_file_location(target: &str) {
    let verb = to_wide("open");
    let exp = to_wide("explorer.exe");
    let args = to_wide(&format!("/select,\"{}\"", target));
    let _ = ShellExecuteW(
        None,
        PCWSTR(verb.as_ptr()),
        PCWSTR(exp.as_ptr()),
        PCWSTR(args.as_ptr()),
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AppMenuTargets {
    launch_target: String,
    pin_target: String,
    shell_item_target: String,
    open_loc_target: Option<String>,
    admin_target: Option<String>,
    start_shortcut_exists: bool,
}

fn is_browser_proxy_or_host_exe(path: &str) -> bool {
    let fname = Path::new(path.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        fname.as_str(),
        "msedge_proxy.exe"
            | "chrome_proxy.exe"
            | "brave_proxy.exe"
            | "vivaldi_proxy.exe"
            | "opera_proxy.exe"
            | "applicationframehost.exe"
            | "wwahost.exe"
    )
}

fn is_uwp_or_pwa_aumid(aumid: &str) -> bool {
    let t = aumid.trim();
    if t.is_empty() {
        return false;
    }
    let low = t.to_ascii_lowercase();
    low.contains("_crx_")
        || low.contains('!')
        || low.starts_with("msedge.")
        || low.starts_with("chrome.")
}

fn resolve_app_menu_targets(
    launch_target: &str,
    resolved_lnk: &str,
    w0_exe: &str,
    w0_aumid: &str,
    start_lnk: Option<&Path>,
) -> AppMenuTargets {
    let lt = launch_target.trim();
    let res = resolved_lnk.trim();
    let exe = w0_exe.trim();
    let aumid = w0_aumid.trim();
    let lt_low = lt.to_ascii_lowercase();
    let exe_low = exe.to_ascii_lowercase();

    let start_lnk_str = start_lnk
        .filter(|p| p.exists())
        .map(|p| p.to_string_lossy().to_string());

    let is_apps_folder = lt_low.starts_with("shell:appsfolder\\");
    let is_windows_apps = lt_low.contains("\\windowsapps\\") || exe_low.contains("\\windowsapps\\");
    let is_proxy = is_browser_proxy_or_host_exe(lt) || is_browser_proxy_or_host_exe(exe);
    let is_pwa_or_uwp = is_apps_folder
        || is_windows_apps
        || is_proxy
        || is_uwp_or_pwa_aumid(aumid);

    let apps_folder_str = if is_apps_folder {
        Some(lt.to_string())
    } else if !aumid.is_empty() {
        Some(format!("shell:AppsFolder\\{}", aumid))
    } else {
        None
    };

    let launch_best = if is_pwa_or_uwp {
        if lt_low.ends_with(".lnk") && Path::new(lt).exists() {
            lt.to_string()
        } else if let Some(ref af) = apps_folder_str {
            af.clone()
        } else if let Some(ref sl) = start_lnk_str {
            sl.clone()
        } else if !lt.is_empty() {
            lt.to_string()
        } else {
            exe.to_string()
        }
    } else if !lt.is_empty() {
        lt.to_string()
    } else if !exe.is_empty() {
        exe.to_string()
    } else if let Some(ref af) = apps_folder_str {
        af.clone()
    } else {
        String::new()
    };

    let pin_target = if is_pwa_or_uwp {
        if let Some(ref sl) = start_lnk_str {
            if lt_low.ends_with(".lnk") && Path::new(lt).exists() {
                lt.to_string()
            } else if let Some(ref af) = apps_folder_str {
                af.clone()
            } else {
                sl.clone()
            }
        } else {
            launch_best.clone()
        }
    } else {
        launch_best.clone()
    };

    // Real disk file suitable for Explorer `/select` or elevation (never WindowsApps or proxy stubs)
    let real_disk_file = |p: &str| -> bool {
        let t = p.trim();
        if t.is_empty() {
            return false;
        }
        let low = t.to_ascii_lowercase();
        !low.starts_with("shell:")
            && !low.contains("\\windowsapps\\")
            && !is_browser_proxy_or_host_exe(t)
            && Path::new(t).exists()
    };

    let shell_item_target = if is_pwa_or_uwp {
        if lt_low.ends_with(".lnk") && Path::new(lt).exists() {
            lt.to_string()
        } else if let Some(ref sl) = start_lnk_str {
            sl.clone()
        } else if let Some(ref af) = apps_folder_str {
            af.clone()
        } else if real_disk_file(res) {
            res.to_string()
        } else {
            String::new()
        }
    } else if real_disk_file(lt) {
        lt.to_string()
    } else if real_disk_file(res) {
        res.to_string()
    } else if real_disk_file(exe) {
        exe.to_string()
    } else if let Some(ref sl) = start_lnk_str {
        sl.clone()
    } else if let Some(ref af) = apps_folder_str {
        af.clone()
    } else {
        String::new()
    };

    let open_loc_target = if is_pwa_or_uwp {
        if lt_low.ends_with(".lnk") && Path::new(lt).exists() {
            Some(lt.to_string())
        } else {
            start_lnk_str.clone()
        }
    } else if real_disk_file(res) {
        Some(res.to_string())
    } else if real_disk_file(lt) {
        Some(lt.to_string())
    } else if real_disk_file(exe) {
        Some(exe.to_string())
    } else {
        start_lnk_str.clone()
    };

    let is_elevatable_ext = |p: &str| -> bool {
        matches!(
            Path::new(p)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .as_deref(),
            Some("exe" | "lnk" | "bat" | "cmd" | "msc" | "msi")
        )
    };
    let admin_target = if is_pwa_or_uwp {
        None
    } else if real_disk_file(res) && is_elevatable_ext(res) {
        Some(res.to_string())
    } else if real_disk_file(lt) && is_elevatable_ext(lt) {
        Some(lt.to_string())
    } else if real_disk_file(exe) && is_elevatable_ext(exe) {
        Some(exe.to_string())
    } else {
        None
    };

    AppMenuTargets {
        launch_target: launch_best,
        pin_target,
        shell_item_target,
        open_loc_target,
        admin_target,
        start_shortcut_exists: start_lnk_str.is_some(),
    }
}

unsafe fn show_properties_dialog(target: &str) {
    let t = target.trim();
    if t.is_empty() {
        return;
    }
    if t.to_ascii_lowercase().starts_with("shell:appsfolder\\") {
        let wpath = to_wide(t);
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wpath.as_ptr()), None) {
            if let Ok(cm) = item.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) {
                if let Ok(hmenu) = CreatePopupMenu() {
                    let _ = cm.QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_NORMAL | CMF_EXPLORE);
                    let verb_a = b"properties\0";
                    let verb_w = to_wide("properties");
                    let ici = CMINVOKECOMMANDINFOEX {
                        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                        fMask: SEE_MASK_UNICODE,
                        hwnd: HWND::default(),
                        lpVerb: PCSTR(verb_a.as_ptr()),
                        lpVerbW: PCWSTR(verb_w.as_ptr()),
                        nShow: SW_SHOWNORMAL.0,
                        ..Default::default()
                    };
                    let _ = cm.InvokeCommand(
                        &ici as *const CMINVOKECOMMANDINFOEX as *const CMINVOKECOMMANDINFO,
                    );
                    let _ = DestroyMenu(hmenu);
                    return;
                }
            }
        }
    }
    let verb = to_wide("properties");
    let file = to_wide(t);
    // Do NOT pass SEE_MASK_FLAG_NO_UI or a topmost toolwindow HWND so Windows always displays
    // the native Properties sheet visibly in front of normal windows.
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        hwnd: HWND::default(),
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    let _ = ShellExecuteExW(&mut sei);
}

unsafe fn find_context_menu_start_cmd(
    cm: &IContextMenu,
    hmenu: HMENU,
) -> Option<(u32, &'static str)> {
    let count = GetMenuItemCount(Some(hmenu)).max(0) as u32;
    for pos in 0..count {
        let mut tbuf = [0u16; 128];
        let mut mii = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_ID | MIIM_STRING,
            dwTypeData: windows::core::PWSTR(tbuf.as_mut_ptr()),
            cch: tbuf.len() as u32,
            ..Default::default()
        };
        if GetMenuItemInfoW(hmenu, pos, true, &mut mii).is_err() || mii.wID == 0 {
            continue;
        }
        let id = mii.wID;
        let offset = id.saturating_sub(1);
        let mut vbuf = [0u16; 96];
        if cm
            .GetCommandString(
                offset as usize,
                GCS_VERBW,
                None,
                windows::core::PSTR(vbuf.as_mut_ptr() as *mut u8),
                vbuf.len() as u32,
            )
            .is_ok()
        {
            let end = vbuf.iter().position(|&c| c == 0).unwrap_or(0);
            let verb = String::from_utf16_lossy(&vbuf[..end]).to_ascii_lowercase();
            if verb == "pintostartscreen" {
                return Some((id, "pintostartscreen"));
            }
            if verb == "unpinfromstart" {
                return Some((id, "unpinfromstart"));
            }
        }
        let txt_end = tbuf.iter().position(|&c| c == 0).unwrap_or(0);
        let clean: String = String::from_utf16_lossy(&tbuf[..txt_end])
            .chars()
            .filter(|&c| c != '&')
            .collect::<String>()
            .to_ascii_lowercase();
        if clean.contains("unpin from start") {
            return Some((id, "unpinfromstart"));
        }
        if clean.contains("pin to start") {
            return Some((id, "pintostartscreen"));
        }
    }
    None
}

unsafe fn invoke_shell_start_verb(hwnd: HWND, target: &str) -> bool {
    let wpath = to_wide(target);
    let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wpath.as_ptr()), None) else {
        return false;
    };
    let Ok(cm) = item.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) else {
        return false;
    };
    let Ok(hmenu) = CreatePopupMenu() else {
        return false;
    };
    let _ = cm.QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_NORMAL | CMF_EXPLORE);
    let res = if let Some((id, _)) = find_context_menu_start_cmd(&cm, hmenu) {
        let off = (id - 1) as usize;
        let ici = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: SEE_MASK_UNICODE,
            hwnd,
            lpVerb: PCSTR(off as *const u8),
            lpVerbW: PCWSTR(off as *const u16),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        cm.InvokeCommand(&ici as *const CMINVOKECOMMANDINFOEX as *const CMINVOKECOMMANDINFO)
            .is_ok()
    } else {
        false
    };
    let _ = DestroyMenu(hmenu);
    res
}

unsafe fn show_native_shell_context_menu(
    hwnd: HWND,
    target: &str,
    pt: POINT,
    edge: MacDockEdge,
    mon: RECT,
) {
    let wpath = to_wide(target);
    let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wpath.as_ptr()), None) else {
        return;
    };
    let Ok(cm) = item.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) else {
        return;
    };
    let Ok(hmenu) = CreatePopupMenu() else {
        return;
    };
    if cm
        .QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_NORMAL | CMF_EXPLORE)
        .is_ok()
    {
        let cmd = track_dock_popup(hwnd, hmenu, pt, edge, mon);
        if cmd >= 1 {
            let off = cmd - 1;
            let ici = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: SEE_MASK_UNICODE,
                hwnd,
                lpVerb: PCSTR(off as *const u8),
                lpVerbW: PCWSTR(off as *const u16),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            let _ = cm.InvokeCommand(&ici as *const CMINVOKECOMMANDINFOEX as *const CMINVOKECOMMANDINFO);
        }
    }
    let _ = DestroyMenu(hmenu);
}

fn start_programs_lnk_path(name: &str) -> Option<std::path::PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let clean: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(
        std::path::PathBuf::from(appdata)
            .join(r"Microsoft\Windows\Start Menu\Programs")
            .join(format!("{}.lnk", trimmed)),
    )
}

fn find_start_menu_shortcut_for_app(name: &str) -> Option<std::path::PathBuf> {
    let clean: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return None;
    }
    let want_file = format!("{}.lnk", trimmed).to_ascii_lowercase();
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        roots.push(std::path::PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(progdata) = std::env::var_os("ProgramData") {
        roots.push(std::path::PathBuf::from(progdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    for root in &roots {
        let direct = root.join(format!("{}.lnk", trimmed));
        if direct.exists() {
            return Some(direct);
        }
        // Check 1-level subfolders (e.g., Chrome Apps, Edge Apps, Microsoft, Accessories)
        if let Ok(entries) = std::fs::read_dir(root) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.is_file() {
                    if p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.to_ascii_lowercase() == want_file)
                    {
                        return Some(p);
                    }
                } else if p.is_dir() {
                    let sub = p.join(format!("{}.lnk", trimmed));
                    if sub.exists() {
                        return Some(sub);
                    }
                }
            }
        }
    }
    None
}

fn toggle_start_programs_shortcut(
    name: &str,
    target: &str,
    existing_lnk: Option<&Path>,
) {
    if let Some(ex) = existing_lnk {
        if ex.exists() && std::fs::remove_file(ex).is_ok() {
            return;
        }
    }
    let Some(lnk_path) = start_programs_lnk_path(name) else {
        return;
    };
    if lnk_path.exists() {
        let _ = std::fs::remove_file(&lnk_path);
        return;
    }
    unsafe {
        if let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) {
            if target.to_ascii_lowercase().starts_with("shell:appsfolder\\") {
                let w_exp = to_wide("explorer.exe");
                let w_args = to_wide(target);
                let _ = link.SetPath(PCWSTR(w_exp.as_ptr()));
                let _ = link.SetArguments(PCWSTR(w_args.as_ptr()));
            } else {
                let w_tgt = to_wide(target);
                let _ = link.SetPath(PCWSTR(w_tgt.as_ptr()));
            }
            if let Ok(pf) = link.cast::<IPersistFile>() {
                if let Some(s) = lnk_path.to_str() {
                    let w_lnk = to_wide(s);
                    let _ = pf.Save(PCWSTR(w_lnk.as_ptr()), true);
                }
            }
        }
    }
}

unsafe fn add_menu_item(hmenu: HMENU, id: usize, label: &str) {
    let w = to_wide(label);
    let _ = AppendMenuW(hmenu, MF_STRING, id, PCWSTR(w.as_ptr()));
}

unsafe fn add_checked_item(hmenu: HMENU, id: usize, label: &str, checked: bool) {
    add_menu_item(hmenu, id, label);
    let _ = CheckMenuItem(
        hmenu,
        id as u32,
        MF_BYCOMMAND.0 | if checked { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
    );
}

unsafe fn add_grayed_item(hmenu: HMENU, id: usize, label: &str) {
    let w = to_wide(label);
    let _ = AppendMenuW(hmenu, MF_STRING | MF_GRAYED, id, PCWSTR(w.as_ptr()));
}

unsafe fn add_theme_override_submenu(
    parent: HMENU,
    base_id: usize,
    current: Option<TaskbarTheme>,
    title: &str,
) {
    let Ok(sub) = CreatePopupMenu() else {
        return;
    };
    add_checked_item(sub, base_id, "Match Global Theme (Default)", current.is_none());
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
    for (idx, &t) in TaskbarTheme::VIRTUAL_DOCK_THEMES.iter().enumerate() {
        add_checked_item(sub, base_id + 1 + idx, t.label(), current == Some(t));
    }
    let w = to_wide(title);
    let _ = AppendMenuW(parent, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
}

unsafe fn append_clean_top_bar_quick_toggle(parent: HMENU, cfg: &AppConfig) {
    if !cfg.mac_dock_enabled {
        return;
    }
    add_menu_item(
        parent,
        IDM_CLEAN_TOPBAR_TOGGLE,
        if cfg.clean_top_bar_enabled {
            "Hide Top Bar (Dock Only)"
        } else {
            "Show Top Bar"
        },
    );
}

unsafe fn append_dock_icon_size_submenu(parent: HMENU, cfg: &AppConfig) {
    let Ok(sub) = CreatePopupMenu() else {
        return;
    };
    let cur = cfg.mac_dock_icon_size.clamp(24, 96);
    for (idx, &px) in DOCK_ICON_SIZE_PRESETS.iter().enumerate() {
        let label = match px {
            24 => "Mini (24 px)",
            32 => "Compact (32 px)",
            36 => "Medium (36 px)",
            44 => "Large (44 px)",
            48 => "macOS (48 px)",
            64 => "XL (64 px)",
            80 => "XXL (80 px)",
            96 => "Ultra Max (96 px)",
            _ => "Custom",
        };
        add_checked_item(sub, IDM_DOCK_ICON_SIZE_BASE + idx, label, cur == px);
    }
    let title = format!("Icon Size ({} px)", cur);
    let w = to_wide(&title);
    let _ = AppendMenuW(parent, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
}

unsafe fn append_widget_customize_submenu(
    parent: HMENU,
    widget: TaskbarWidgetId,
    cfg: &AppConfig,
) {
    let Ok(sub) = CreatePopupMenu() else {
        return;
    };
    let menu_title = match widget {
        TaskbarWidgetId::ShelfFrame => {
            add_theme_override_submenu(sub, IDM_W_THEME_SHELF_BASE, cfg.w_shelf.theme_override, "Shelf Theme Override");
            if let Ok(l_sub) = CreatePopupMenu() {
                add_checked_item(l_sub, IDM_W_SHELF_LAYOUT_INHERIT, "Theme Default", cfg.w_shelf.layout_override.is_none());
                for (i, &k) in DockLayoutKind::ALL.iter().enumerate() {
                    add_checked_item(l_sub, IDM_W_SHELF_LAYOUT_BASE + i, k.label(), cfg.w_shelf.layout_override == Some(k));
                }
                let w = to_wide("Layout Architecture");
                let _ = AppendMenuW(sub, MF_POPUP, l_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            if let Ok(s_sub) = CreatePopupMenu() {
                add_checked_item(s_sub, IDM_W_SHELF_SHAPE_INHERIT, "Theme Default", cfg.w_shelf.shape_override.is_none());
                for (i, &sh) in DockShelfShape::ALL.iter().enumerate() {
                    add_checked_item(s_sub, IDM_W_SHELF_SHAPE_BASE + i, sh.label(), cfg.w_shelf.shape_override == Some(sh));
                }
                let w = to_wide("Shelf Geometry");
                let _ = AppendMenuW(sub, MF_POPUP, s_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            "Customize Shelf & Frame"
        }
        TaskbarWidgetId::AppDock => {
            add_theme_override_submenu(sub, IDM_W_THEME_APPS_BASE, cfg.w_apps.theme_override, "App Dock Theme Override");
            if let Ok(c_sub) = CreatePopupMenu() {
                for (i, &cs) in DockSlotCardStyle::ALL.iter().enumerate() {
                    add_checked_item(c_sub, IDM_W_APPS_CARD_BASE + i, cs.label(), cfg.w_apps.card_style == cs);
                }
                let w = to_wide("Slot Card Style");
                let _ = AppendMenuW(sub, MF_POPUP, c_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            if let Ok(i_sub) = CreatePopupMenu() {
                add_checked_item(i_sub, IDM_W_APPS_IND_INHERIT, "Theme Default", cfg.w_apps.indicator_override.is_none());
                for (i, &ind) in DockIndicatorStyle::ALL.iter().enumerate() {
                    add_checked_item(i_sub, IDM_W_APPS_IND_BASE + i, ind.label(), cfg.w_apps.indicator_override == Some(ind));
                }
                let w = to_wide("Running Indicator Style");
                let _ = AppendMenuW(sub, MF_POPUP, i_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            if let Ok(d_sub) = CreatePopupMenu() {
                for (i, &dv) in DockDividerStyle::ALL.iter().enumerate() {
                    add_checked_item(d_sub, IDM_W_APPS_DIV_BASE + i, dv.label(), cfg.w_apps.divider_style == dv);
                }
                let w = to_wide("Divider Style");
                let _ = AppendMenuW(sub, MF_POPUP, d_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            if let Ok(lb_sub) = CreatePopupMenu() {
                for (i, &lm) in DockRunningLabelMode::ALL.iter().enumerate() {
                    add_checked_item(lb_sub, IDM_W_APPS_LBL_BASE + i, lm.label(), cfg.w_apps.label_mode == lm);
                }
                let w = to_wide("Window Title Labels");
                let _ = AppendMenuW(sub, MF_POPUP, lb_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            add_checked_item(sub, IDM_W_APPS_BRAND_GLOW, "Per-App Dynamic Brand Glow", cfg.w_apps.per_app_brand_glow);
            add_checked_item(sub, IDM_W_APPS_COUNT_BADGE, "Multi-Window Count Badge", cfg.w_apps.show_window_count_badge);
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            add_menu_item(sub, IDM_W_APPS_RESET, "Reset App Dock Widget");
            "Customize App Dock Widget"
        }
        TaskbarWidgetId::Clock => {
            add_theme_override_submenu(sub, IDM_W_THEME_CLOCK_BASE, cfg.w_clock.theme_override, "Clock Theme Override");
            if let Ok(c_sub) = CreatePopupMenu() {
                for (i, &cs) in DockSlotCardStyle::ALL.iter().enumerate() {
                    add_checked_item(c_sub, IDM_W_CLOCK_CARD_BASE + i, cs.label(), cfg.w_clock.card_style == cs);
                }
                let w = to_wide("Clock Card Style");
                let _ = AppendMenuW(sub, MF_POPUP, c_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            for (i, &eng) in DockClockEngine::ALL.iter().enumerate() {
                add_checked_item(sub, IDM_W_CLOCK_ENG_BASE + i, eng.label(), cfg.w_clock.engine == eng);
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            add_checked_item(sub, IDM_W_CLOCK_TIME, "Show Clock Time", cfg.w_clock.show_time);
            add_checked_item(sub, IDM_W_CLOCK_SECONDS, "Show Seconds", cfg.w_clock.show_seconds);
            add_checked_item(sub, IDM_W_CLOCK_DATE, "Show Date Line", cfg.w_clock.show_date);
            add_checked_item(sub, IDM_W_CLOCK_WEEKDAY, "Show Weekday Name", cfg.w_clock.show_weekday);
            add_checked_item(
                sub,
                IDM_W_CLOCK_24H_TOGGLE,
                "24-Hour Time Format",
                cfg.w_clock.use_24h.unwrap_or(cfg.widgets_24h),
            );
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            for (i, &wa) in DockClockWheelAction::ALL.iter().enumerate() {
                add_checked_item(sub, IDM_W_CLOCK_WHEEL_BASE + i, wa.label(), cfg.w_clock.wheel_action == wa);
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            add_menu_item(sub, IDM_W_CLOCK_RESET, "Reset Clock Widget");
            "Customize Clock Widget"
        }
        TaskbarWidgetId::SystemTray => {
            add_theme_override_submenu(sub, IDM_W_THEME_TRAY_BASE, cfg.w_tray.theme_override, "Tray Theme Override");
            if let Ok(c_sub) = CreatePopupMenu() {
                for (i, &cs) in DockSlotCardStyle::ALL.iter().enumerate() {
                    add_checked_item(c_sub, IDM_W_TRAY_CARD_BASE + i, cs.label(), cfg.w_tray.card_style == cs);
                }
                let w = to_wide("Tray & Hidden Card Style");
                let _ = AppendMenuW(sub, MF_POPUP, c_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            add_checked_item(sub, IDM_W_TRAY_TOGGLE_HIDDEN, "Show Hidden Icons (^)", cfg.w_tray.show_hidden_chevron);
            add_checked_item(sub, IDM_W_TRAY_TOGGLE_ICONS, "Show Tray Status Icons", cfg.w_tray.is_status_icons_any_on());
            add_checked_item(sub, IDM_W_TRAY_TOGGLE_NET, "Show Wi-Fi / Network", cfg.w_tray.show_net);
            add_checked_item(sub, IDM_W_TRAY_TOGGLE_AUDIO, "Show Volume / Audio", cfg.w_tray.show_audio);
            add_checked_item(sub, IDM_W_TRAY_TOGGLE_BATTERY, "Show Battery Gauge", cfg.w_tray.show_battery);
            add_checked_item(sub, IDM_W_TRAY_TOGGLE_EMOJI, "Show Emoji Button (Win + .)", cfg.w_tray.show_emoji);
            add_checked_item(sub, IDM_W_TRAY_TOGGLE_INPUT, "Show Input Indicator (ENG)", cfg.w_tray.show_input);
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            if let Ok(a_sub) = CreatePopupMenu() {
                for (i, &st) in TrayAudioMeterStyle::ALL.iter().enumerate() {
                    add_checked_item(a_sub, IDM_W_TRAY_AUD_BASE + i, st.label(), cfg.w_tray.audio_style == st);
                }
                let w = to_wide("Audio / Volume Meter");
                let _ = AppendMenuW(sub, MF_POPUP, a_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            if let Ok(b_sub) = CreatePopupMenu() {
                for (i, &st) in TrayBatteryMeterStyle::ALL.iter().enumerate() {
                    add_checked_item(b_sub, IDM_W_TRAY_BAT_BASE + i, st.label(), cfg.w_tray.battery_style == st);
                }
                let w = to_wide("Battery Gauge Style");
                let _ = AppendMenuW(sub, MF_POPUP, b_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            if let Ok(n_sub) = CreatePopupMenu() {
                for (i, &st) in TrayNetMeterStyle::ALL.iter().enumerate() {
                    add_checked_item(n_sub, IDM_W_TRAY_NET_BASE + i, st.label(), cfg.w_tray.net_style == st);
                }
                let w = to_wide("Network Indicator Style");
                let _ = AppendMenuW(sub, MF_POPUP, n_sub.0 as usize, PCWSTR(w.as_ptr()));
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            add_menu_item(sub, IDM_W_TRAY_RESET, "Reset System Tray Widget");
            "Customize System Tray Widget"
        }
        TaskbarWidgetId::HudWing => {
            add_theme_override_submenu(sub, IDM_W_THEME_HUD_BASE, cfg.w_hud.theme_override, "HUD Wing Theme Override");
            for (i, &m) in HudWingMode::ALL.iter().enumerate() {
                add_checked_item(sub, IDM_W_HUD_MODE_BASE + i, m.label(), cfg.w_hud.mode == m);
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            for (i, &sh) in HudWingShape::ALL.iter().enumerate() {
                add_checked_item(sub, IDM_W_HUD_SHAPE_BASE + i, sh.label(), cfg.w_hud.shape == sh);
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            for (i, &ct) in HudTelemetryContent::ALL.iter().enumerate() {
                add_checked_item(sub, IDM_W_HUD_CONTENT_BASE + i, ct.label(), cfg.w_hud.content == ct);
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            add_checked_item(sub, IDM_W_HUD_MARQUEE, "Smooth Marquee Title Ticker", cfg.w_hud.marquee_ticker);
            add_menu_item(sub, IDM_W_HUD_RESET, "Reset HUD Wing Widget");
            "Customize HUD Telemetry Wing"
        }
        TaskbarWidgetId::Utilities => {
            for (i, &sb) in StartBadgeStyle::ALL.iter().enumerate() {
                add_checked_item(sub, IDM_W_UTIL_START_BASE + i, sb.label(), cfg.w_util.start_style == sb);
            }
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            add_checked_item(sub, IDM_W_UTIL_TOGGLE_START, "Show Start Button", cfg.w_util.show_start);
            add_checked_item(sub, IDM_W_UTIL_TOGGLE_SEARCH, "Show Search Button", cfg.w_util.show_search);
            add_checked_item(sub, IDM_W_UTIL_TOGGLE_TASKVIEW, "Show Task View Button", cfg.w_util.show_taskview);
            add_checked_item(sub, IDM_W_UTIL_TOGGLE_TRASH, "Show Recycle Bin", cfg.w_util.show_trash);
            add_checked_item(sub, IDM_W_UTIL_TOGGLE_STUDIO, "Show Studio Customizer Button", cfg.w_util.show_studio);
            add_checked_item(sub, IDM_W_UTIL_TOGGLE_SLIVER, "Show Desktop Edge Sliver", cfg.w_util.show_desktop_sliver);
            "Customize Launcher & Utilities"
        }
    };
    let w = to_wide(menu_title);
    let _ = AppendMenuW(parent, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
}

unsafe fn draw_start_badge(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    accent: (u8, u8, u8),
    is_crt: bool,
    style: StartBadgeStyle,
    draw_plate: bool,
    u: f32,
) {
    let w = rect.right - rect.left;
    let eff_crt = style == StartBadgeStyle::TerminalPrompt
        || (style == StartBadgeStyle::InheritTheme && is_crt);
    if draw_plate {
        let pad = w * 0.10;
        let plate = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: rect.left + pad,
                top: rect.top + pad,
                right: rect.right - pad,
                bottom: rect.bottom - pad,
            },
            radiusX: w * 0.22,
            radiusY: w * 0.22,
        };
        if eff_crt {
            br.SetColor(&rgba(10, 32, 18, 0.94));
            rt.FillRoundedRectangle(&plate, br);
            br.SetColor(&rgba(84, 255, 140, 0.72));
        } else {
            br.SetColor(&rgba(34, 48, 74, 0.92));
            rt.FillRoundedRectangle(&plate, br);
            br.SetColor(&rgba(accent.0, accent.1, accent.2, 0.62));
        }
        rt.DrawRoundedRectangle(&plate, br, 1.0 * u, None);
    }

    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;

    match style {
        StartBadgeStyle::CyberHexCore => {
            let r_out = w * 0.25;
            let r_in = w * 0.11;
            br.SetColor(&rgba(accent.0, accent.1, accent.2, 0.95));
            rt.DrawEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r_out,
                    radiusY: r_out,
                },
                br,
                1.5 * u,
                None,
            );
            rt.FillEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r_in,
                    radiusY: r_in,
                },
                br,
            );
        }
        StartBadgeStyle::TerminalPrompt => {
            let s = w * 0.16;
            br.SetColor(&rgba(98, 255, 152, 0.96));
            rt.DrawLine(
                Vector2 { X: cx - s, Y: cy - s * 0.75 },
                Vector2 { X: cx - s * 0.1, Y: cy },
                br,
                1.8 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx - s, Y: cy + s * 0.75 },
                Vector2 { X: cx - s * 0.1, Y: cy },
                br,
                1.8 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx + s * 0.15, Y: cy + s * 0.75 },
                Vector2 { X: cx + s * 1.05, Y: cy + s * 0.75 },
                br,
                1.8 * u,
                None,
            );
        }
        StartBadgeStyle::AquaOrb => {
            let r_orb = w * 0.24;
            br.SetColor(&rgba(accent.0, accent.1, accent.2, 0.88));
            rt.FillEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r_orb,
                    radiusY: r_orb,
                },
                br,
            );
            br.SetColor(&rgba(255, 255, 255, 0.68));
            rt.FillEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: Vector2 { X: cx - r_orb * 0.28, Y: cy - r_orb * 0.28 },
                    radiusX: r_orb * 0.36,
                    radiusY: r_orb * 0.24,
                },
                br,
            );
        }
        StartBadgeStyle::InheritTheme | StartBadgeStyle::Windows11Grid => {
            let tile_s = w * 0.24;
            let off = tile_s * 0.58;
            let cols = if eff_crt {
                [(78u8, 246u8, 128u8), (118, 255, 162), (62, 212, 108), (94, 242, 138)]
            } else {
                [(78u8, 196u8, 255u8), (122, 218, 255), (46, 154, 244), (92, 188, 252)]
            };
            for (idx, (ox, oy)) in [(-off, -off), (off, -off), (-off, off), (off, off)]
                .into_iter()
                .enumerate()
            {
                let (cr, cg, cb) = cols[idx];
                br.SetColor(&rgba(cr, cg, cb, 0.98));
                let t_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: cx + ox - tile_s * 0.5,
                        top: cy + oy - tile_s * 0.5,
                        right: cx + ox + tile_s * 0.5,
                        bottom: cy + oy + tile_s * 0.5,
                    },
                    radiusX: 1.2 * u,
                    radiusY: 1.2 * u,
                };
                rt.FillRoundedRectangle(&t_rr, br);
            }
        }
    }
}

unsafe fn draw_trash_badge(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    has_items: bool,
    dark_ink: bool,
    u: f32,
) {
    let w = rect.right - rect.left;
    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let bw = w * 0.54;
    let bh = w * 0.58;

    if has_items {
        let p_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: cx - bw * 0.34,
                top: cy - bh * 0.42,
                right: cx + bw * 0.28,
                bottom: cy + bh * 0.08,
            },
            radiusX: 2.0 * u,
            radiusY: 2.0 * u,
        };
        br.SetColor(&if dark_ink { rgba(52, 48, 42, 0.85) } else { rgba(244, 248, 255, 0.88) });
        rt.FillRoundedRectangle(&p_rr, br);
    }

    let bin_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - bw * 0.5,
            top: cy - bh * 0.30,
            right: cx + bw * 0.5,
            bottom: cy + bh * 0.54,
        },
        radiusX: 4.5 * u,
        radiusY: 4.5 * u,
    };
    br.SetColor(&if dark_ink { rgba(68, 64, 58, 0.28) } else { rgba(186, 198, 214, 0.34) });
    rt.FillRoundedRectangle(&bin_rr, br);
    br.SetColor(&if dark_ink { rgba(34, 32, 28, 0.88) } else { rgba(232, 240, 250, 0.78) });
    rt.DrawRoundedRectangle(&bin_rr, br, 1.3 * u, None);

    let rim_rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - bw * 0.56,
            top: cy - bh * 0.36,
            right: cx + bw * 0.56,
            bottom: cy - bh * 0.20,
        },
        radiusX: 3.0 * u,
        radiusY: 3.0 * u,
    };
    br.SetColor(&if dark_ink { rgba(38, 36, 32, 0.90) } else { rgba(220, 232, 246, 0.85) });
    rt.FillRoundedRectangle(&rim_rr, br);

    br.SetColor(&if dark_ink { rgba(34, 32, 28, 0.55) } else { rgba(245, 250, 255, 0.42) });
    for rx in [-bw * 0.20, 0.0, bw * 0.20] {
        rt.DrawLine(
            Vector2 { X: cx + rx, Y: cy - bh * 0.08 },
            Vector2 { X: cx + rx, Y: cy + bh * 0.36 },
            br,
            1.1 * u,
            None,
        );
    }
}

unsafe fn draw_studio_badge(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    accent: (u8, u8, u8),
    draw_plate: bool,
    dark_ink: bool,
    u: f32,
) {
    let w = rect.right - rect.left;
    if draw_plate {
        let pad = w * 0.10;
        let plate = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: rect.left + pad,
                top: rect.top + pad,
                right: rect.right - pad,
                bottom: rect.bottom - pad,
            },
            radiusX: w * 0.22,
            radiusY: w * 0.22,
        };
        br.SetColor(&rgba(34, 24, 18, 0.94));
        rt.FillRoundedRectangle(&plate, br);
        br.SetColor(&rgba(accent.0, accent.1, accent.2, 0.72));
        rt.DrawRoundedRectangle(&plate, br, 1.2 * u, None);
    }

    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let pill = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - w * 0.21,
            top: cy - w * 0.22,
            right: cx + w * 0.01,
            bottom: cy + w * 0.22,
        },
        radiusX: 3.0 * u,
        radiusY: 3.0 * u,
    };
    br.SetColor(&rgba(245, 172, 72, 0.96));
    rt.FillRoundedRectangle(&pill, br);

    let bar2 = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx + w * 0.07,
            top: cy - w * 0.14,
            right: cx + w * 0.21,
            bottom: cy + w * 0.14,
        },
        radiusX: 2.5 * u,
        radiusY: 2.5 * u,
    };
    if !draw_plate && dark_ink {
        br.SetColor(&rgba(34, 42, 58, 0.90));
    } else {
        br.SetColor(&rgba(255, 242, 220, 0.90));
    }
    rt.FillRoundedRectangle(&bar2, br);
}

unsafe fn draw_fallback_badge(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    u: f32,
) {
    let w = rect.right - rect.left;
    let pad = w * 0.12;
    let rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: rect.left + pad,
            top: rect.top + pad,
            right: rect.right - pad,
            bottom: rect.bottom - pad,
        },
        radiusX: w * 0.20,
        radiusY: w * 0.20,
    };
    br.SetColor(&rgba(130, 168, 214, 0.75));
    rt.FillRoundedRectangle(&rr, br);
    br.SetColor(&rgba(235, 245, 255, 0.85));
    rt.DrawRoundedRectangle(&rr, br, 1.0 * u, None);
}

unsafe fn draw_search_badge(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    fg_col: (u8, u8, u8),
    accent_col: (u8, u8, u8),
    u: f32,
) {
    let w = rect.right - rect.left;
    let cx = (rect.left + rect.right) * 0.5 - w * 0.06;
    let cy = (rect.top + rect.bottom) * 0.5 - w * 0.06;
    let r = (w * 0.22).max(4.5 * u);
    br.SetColor(&rgba(accent_col.0, accent_col.1, accent_col.2, 0.16));
    rt.FillEllipse(
        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: r,
            radiusY: r,
        },
        br,
    );
    br.SetColor(&rgba(fg_col.0, fg_col.1, fg_col.2, 0.92));
    rt.DrawEllipse(
        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: r,
            radiusY: r,
        },
        br,
        1.7 * u,
        None,
    );
    let d0 = r * 0.72;
    let d1 = r * 1.48;
    rt.DrawLine(
        Vector2 { X: cx + d0, Y: cy + d0 },
        Vector2 { X: cx + d1, Y: cy + d1 },
        br,
        2.1 * u,
        None,
    );
}

unsafe fn draw_taskview_badge(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    fg_col: (u8, u8, u8),
    accent_col: (u8, u8, u8),
    u: f32,
) {
    let w = rect.right - rect.left;
    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let bw = (w * 0.42).max(8.0 * u);
    let bh = (w * 0.32).max(6.5 * u);
    let back = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - bw * 0.65,
            top: cy - bh * 0.70,
            right: cx + bw * 0.35,
            bottom: cy + bh * 0.30,
        },
        radiusX: 2.2 * u,
        radiusY: 2.2 * u,
    };
    br.SetColor(&rgba(accent_col.0, accent_col.1, accent_col.2, 0.45));
    rt.FillRoundedRectangle(&back, br);
    br.SetColor(&rgba(accent_col.0, accent_col.1, accent_col.2, 0.85));
    rt.DrawRoundedRectangle(&back, br, 1.2 * u, None);

    let front = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - bw * 0.32,
            top: cy - bh * 0.25,
            right: cx + bw * 0.68,
            bottom: cy + bh * 0.75,
        },
        radiusX: 2.2 * u,
        radiusY: 2.2 * u,
    };
    br.SetColor(&rgba(fg_col.0, fg_col.1, fg_col.2, 0.94));
    rt.DrawRoundedRectangle(&front, br, 1.45 * u, None);
}

unsafe fn draw_hidden_tray_chevron_badge(
    rt: &ID2D1DCRenderTarget,
    br: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    fg_col: (u8, u8, u8),
    accent_col: (u8, u8, u8),
    is_hov: bool,
    edge: MacDockEdge,
    base_u: f32,
) {
    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let span = (rect.right - rect.left).min(rect.bottom - rect.top);
    let u = base_u * (span / (26.0 * base_u.max(0.5))).clamp(0.78, 2.15);
    let col = if is_hov { accent_col } else { fg_col };
    if is_hov {
        br.SetColor(&rgba(accent_col.0, accent_col.1, accent_col.2, 0.22));
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - 8.0 * u,
                    top: cy - 8.0 * u,
                    right: cx + 8.0 * u,
                    bottom: cy + 8.0 * u,
                },
                radiusX: 5.0 * u,
                radiusY: 5.0 * u,
            },
            br,
        );
    }
    br.SetColor(&rgba(col.0, col.1, col.2, if is_hov { 0.98 } else { 0.84 }));
    let arm = 4.4 * u;
    let lift = 2.2 * u;
    let (p0, apex, p1) = match edge {
        MacDockEdge::Bottom => (
            Vector2 { X: cx - arm, Y: cy + lift },
            Vector2 { X: cx, Y: cy - lift },
            Vector2 { X: cx + arm, Y: cy + lift },
        ),
        MacDockEdge::Top => (
            Vector2 { X: cx - arm, Y: cy - lift },
            Vector2 { X: cx, Y: cy + lift },
            Vector2 { X: cx + arm, Y: cy - lift },
        ),
        MacDockEdge::Left => (
            Vector2 { X: cx - lift, Y: cy - arm },
            Vector2 { X: cx + lift, Y: cy },
            Vector2 { X: cx - lift, Y: cy + arm },
        ),
        MacDockEdge::Right => (
            Vector2 { X: cx + lift, Y: cy - arm },
            Vector2 { X: cx - lift, Y: cy },
            Vector2 { X: cx + lift, Y: cy + arm },
        ),
    };
    let w_st = (1.75 * u).min(3.2 * base_u);
    rt.DrawLine(p0, apex, br, w_st, None);
    rt.DrawLine(apex, p1, br, w_st, None);
}

unsafe fn draw_d2d_arc(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    cx: f32,
    cy: f32,
    r: f32,
    start_deg: f32,
    sweep_deg: f32,
    stroke_w: f32,
    br: &ID2D1SolidColorBrush,
) {
    if r <= 0.5 || sweep_deg <= 1.0 {
        return;
    }
    if sweep_deg >= 359.0 {
        rt.DrawEllipse(
            &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: r,
                radiusY: r,
            },
            br,
            stroke_w,
            None,
        );
        return;
    }
    if let Some(factory) = d2d {
        let a0 = (start_deg - 90.0).to_radians();
        let a1 = (start_deg + sweep_deg - 90.0).to_radians();
        let p0 = Vector2 { X: cx + r * a0.cos(), Y: cy + r * a0.sin() };
        let p1 = Vector2 { X: cx + r * a1.cos(), Y: cy + r * a1.sin() };
        if let Ok(geo) = factory.CreatePathGeometry() {
            if let Ok(sink) = geo.Open() {
                sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: p1,
                    size: D2D_SIZE_F { width: r, height: r },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if sweep_deg > 180.0 {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    rt.DrawGeometry(&geo, br, stroke_w, None);
                    return;
                }
            }
        }
    }
    // Segmented polyline fallback when factory is absent
    let steps = ((sweep_deg / 18.0).ceil() as usize).clamp(4, 24);
    let mut prev = {
        let a0 = (start_deg - 90.0).to_radians();
        Vector2 { X: cx + r * a0.cos(), Y: cy + r * a0.sin() }
    };
    for s in 1..=steps {
        let a = (start_deg + sweep_deg * (s as f32 / steps as f32) - 90.0).to_radians();
        let cur = Vector2 { X: cx + r * a.cos(), Y: cy + r * a.sin() };
        rt.DrawLine(prev, cur, br, stroke_w, None);
        prev = cur;
    }
}

unsafe fn draw_charge_bolt(
    rt: &ID2D1DCRenderTarget,
    cx: f32,
    cy: f32,
    scale: f32,
    br: &ID2D1SolidColorBrush,
) {
    let p0 = Vector2 { X: cx + 0.9 * scale, Y: cy - 3.6 * scale };
    let p1 = Vector2 { X: cx - 1.5 * scale, Y: cy + 0.2 * scale };
    let p2 = Vector2 { X: cx + 1.3 * scale, Y: cy + 0.2 * scale };
    let p3 = Vector2 { X: cx - 0.9 * scale, Y: cy + 3.6 * scale };
    let sw = (1.15 * scale).max(1.0);
    rt.DrawLine(p0, p1, br, sw, None);
    rt.DrawLine(p1, p2, br, sw, None);
    rt.DrawLine(p2, p3, br, sw, None);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_tray_cluster(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    br: &ID2D1SolidColorBrush,
    tf_mono: Option<&IDWriteTextFormat>,
    rect: D2D_RECT_F,
    vol_pct: u8,
    vol_muted: bool,
    wifi_on: bool,
    wifi_signal: u8,
    bat_pct: Option<u8>,
    bat_charging: bool,
    show_vol_osd: bool,
    hovered: bool,
    fg_col: (u8, u8, u8),
    muted_col: (u8, u8, u8),
    accent_col: (u8, u8, u8),
    cfg: &AppConfig,
    anim: &TrayAnimState,
    anim_phase: f32,
    is_vertical: bool,
    base_u: f32,
) {
    let show_net_cnt = usize::from(cfg.w_tray.eff_show_net());
    let show_audio_cnt = usize::from(cfg.w_tray.eff_show_audio());
    let show_bat_cnt = usize::from(bat_pct.filter(|_| cfg.w_tray.eff_show_battery()).is_some());
    let vis_count = (show_net_cnt + show_audio_cnt + show_bat_cnt).max(1);
    let rw = (rect.right - rect.left).max(16.0);
    let rh = (rect.bottom - rect.top).max(16.0);
    let bu = base_u.max(0.5);
    let tray_scale = if is_vertical {
        let ref_h = match vis_count { 3 => 66.0, 2 => 44.0, _ => 36.0 };
        ((rw / (36.0 * bu)).min(rh / (ref_h * bu))).clamp(0.78, 2.05)
    } else {
        let ref_w = match vis_count { 3 => 82.0, 2 => 58.0, _ => 36.0 };
        ((rw / (ref_w * bu)).min(rh / (34.0 * bu))).clamp(0.78, 2.05)
    };
    let u = base_u * tray_scale;
    // Dynamic audio color reflects mute / low / normal / high volume cleanly
    let vol_ratio = anim.vol_display.clamp(0.0, 1.0);
    let audio_col: (u8, u8, u8) = if vol_muted || vol_pct == 0 {
        (238, 86, 86)
    } else if vol_pct <= 30 {
        (110, 212, 245)
    } else if vol_pct >= 80 {
        (255, 186, 72)
    } else {
        accent_col
    };

    // Reactive directional pulse helper for volume up/down/mute across ALL audio styles
    let draw_vol_pulse_ring = |vx: f32, vy: f32| {
        if anim.vol_pulse_t < 0.995 {
            let t = anim.vol_pulse_t.clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            let fade = (1.0 - t).powf(1.35);
            let (rad, pcol) = if anim.vol_dir > 0 {
                // Volume Up: expanding bright outward pulse ring
                ((4.6 + ease * 7.8) * u, audio_col)
            } else if anim.vol_dir < 0 {
                // Volume Down: contracting inward ripple ring to visually signal reduction
                ((12.4 - ease * 7.6) * u, (124, 218, 255))
            } else {
                // Mute toggle: sharp burst ring
                ((4.2 + ease * 8.2) * u, if vol_muted { (242, 84, 84) } else { accent_col })
            };
            br.SetColor(&rgba(pcol.0, pcol.1, pcol.2, 0.78 * fade));
            rt.DrawEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: Vector2 { X: vx, Y: vy },
                    radiusX: rad,
                    radiusY: rad,
                },
                br,
                (1.65 - 0.55 * ease) * u,
                None,
            );
        }
    };

    let draw_wifi = |wx: f32, wy: f32| {
        // State-change / activity ripple for ALL visible network styles
        if anim.net_pulse_t < 0.995 {
            let t = anim.net_pulse_t.clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            let fade = (1.0 - t).powf(1.4);
            let rcol = if wifi_on { accent_col } else { (236, 86, 86) };
            let r_rad = (4.0 + ease * 8.0) * u;
            br.SetColor(&rgba(rcol.0, rcol.1, rcol.2, 0.72 * fade));
            rt.DrawEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: Vector2 { X: wx, Y: wy },
                    radiusX: r_rad,
                    radiusY: r_rad,
                },
                br,
                1.4 * u,
                None,
            );
        }

        match cfg.w_tray.net_style {
            TrayNetMeterStyle::Hidden => {}
            TrayNetMeterStyle::MinimalDot => {
                let col = if wifi_on { accent_col } else { (236, 84, 84) };
                let sig = anim.net_signal_display.clamp(0.0, 1.0);
                let breath = if wifi_on {
                    0.5 + 0.5 * (anim_phase * 1.8 + anim.net_wave_phase).sin()
                } else {
                    0.0
                };
                // Outer signal ring proportional to Wi-Fi signal strength
                let ring_r = 5.8 * u;
                br.SetColor(&rgba(muted_col.0, muted_col.1, muted_col.2, 0.28));
                rt.DrawEllipse(
                    &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                        point: Vector2 { X: wx, Y: wy },
                        radiusX: ring_r,
                        radiusY: ring_r,
                    },
                    br,
                    1.2 * u,
                    None,
                );
                if wifi_on {
                    br.SetColor(&rgba(col.0, col.1, col.2, 0.85));
                    draw_d2d_arc(rt, d2d, wx, wy, ring_r, 0.0, sig * 360.0, 1.45 * u, br);
                    let halo_r = (3.4 + sig * 2.1 + breath * 0.7) * u;
                    br.SetColor(&rgba(col.0, col.1, col.2, 0.22 + 0.14 * breath));
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: Vector2 { X: wx, Y: wy },
                            radiusX: halo_r,
                            radiusY: halo_r,
                        },
                        br,
                    );
                    br.SetColor(&rgba(col.0, col.1, col.2, 0.96));
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: Vector2 { X: wx, Y: wy },
                            radiusX: 2.5 * u,
                            radiusY: 2.5 * u,
                        },
                        br,
                    );
                } else {
                    br.SetColor(&rgba(col.0, col.1, col.2, 0.26));
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: Vector2 { X: wx, Y: wy },
                            radiusX: 4.6 * u,
                            radiusY: 4.6 * u,
                        },
                        br,
                    );
                    br.SetColor(&rgba(col.0, col.1, col.2, 0.95));
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: Vector2 { X: wx, Y: wy },
                            radiusX: 2.3 * u,
                            radiusY: 2.3 * u,
                        },
                        br,
                    );
                    rt.DrawLine(
                        Vector2 { X: wx - 4.4 * u, Y: wy - 4.4 * u },
                        Vector2 { X: wx + 4.4 * u, Y: wy + 4.4 * u },
                        br,
                        1.35 * u,
                        None,
                    );
                }
            }
            TrayNetMeterStyle::LiveThroughputText => {
                if let Some(tfm) = tf_mono {
                    let s = if wifi_on {
                        if wifi_signal > 0 {
                            format!("{}%", wifi_signal)
                        } else {
                            "ON".to_string()
                        }
                    } else {
                        "OFF".to_string()
                    };
                    let col = if wifi_on { accent_col } else { (236, 84, 84) };
                    br.SetColor(&rgba(col.0, col.1, col.2, 0.95));
                    draw_d2d_text(
                        rt,
                        &s,
                        tfm,
                        &D2D_RECT_F {
                            left: wx - 14.0 * u,
                            top: wy - 9.5 * u,
                            right: wx + 14.0 * u,
                            bottom: wy + 6.5 * u,
                        },
                        br,
                    );
                    // Animated micro signal strength bar underneath
                    let bw = 15.0 * u;
                    let by = wy + 6.2 * u;
                    br.SetColor(&rgba(muted_col.0, muted_col.1, muted_col.2, 0.30));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: wx - bw * 0.5,
                                top: by,
                                right: wx + bw * 0.5,
                                bottom: by + 2.0 * u,
                            },
                            radiusX: 1.0 * u,
                            radiusY: 1.0 * u,
                        },
                        br,
                    );
                    if wifi_on && anim.net_signal_display > 0.02 {
                        let pulse_a = if anim.net_pulse_t < 1.0 { 1.0 } else { 0.88 };
                        br.SetColor(&rgba(col.0, col.1, col.2, pulse_a));
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: wx - bw * 0.5,
                                    top: by,
                                    right: wx - bw * 0.5 + bw * anim.net_signal_display,
                                    bottom: by + 2.0 * u,
                                },
                                radiusX: 1.0 * u,
                                radiusY: 1.0 * u,
                            },
                            br,
                        );
                    }
                }
            }
            TrayNetMeterStyle::SignalBars => {
                let sig = anim.net_signal_display.clamp(0.0, 1.0);
                let wave_boost = if anim.net_pulse_t < 1.0 {
                    (1.0 - anim.net_pulse_t) * 1.8
                } else {
                    0.0
                };
                for i in 0..3 {
                    let thresh = (i as f32) * 0.33;
                    let bar_fill = ((sig - thresh) / 0.33).clamp(0.0, 1.0);
                    let wave_lift = if wifi_on && wave_boost > 0.01 {
                        ((anim.net_wave_phase - i as f32 * 0.9).sin().max(0.0)) * wave_boost * u
                    } else {
                        0.0
                    };
                    let bh = (3.6 + i as f32 * 3.1) * u + wave_lift;
                    let bx = wx - 5.2 * u + i as f32 * 4.1 * u;
                    let col = if wifi_on && bar_fill > 0.15 {
                        if wave_boost > 0.1 { accent_col } else { fg_col }
                    } else {
                        muted_col
                    };
                    let alpha = if wifi_on {
                        0.28 + 0.68 * bar_fill
                    } else {
                        0.38
                    };
                    br.SetColor(&rgba(col.0, col.1, col.2, alpha));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: bx,
                                top: wy + 5.2 * u - bh,
                                right: bx + 2.5 * u,
                                bottom: wy + 5.2 * u,
                            },
                            radiusX: 0.9 * u,
                            radiusY: 0.9 * u,
                        },
                        br,
                    );
                }
                if !wifi_on {
                    br.SetColor(&rgba(236, 84, 84, 0.95));
                    rt.DrawLine(
                        Vector2 { X: wx - 5.5 * u, Y: wy - 4.5 * u },
                        Vector2 { X: wx + 5.5 * u, Y: wy + 5.0 * u },
                        br,
                        1.35 * u,
                        None,
                    );
                }
            }
        }
    };

    let draw_speaker = |vx: f32, vy: f32| {
        draw_vol_pulse_ring(vx, vy);
        // Subtle directional pop/squeeze impulse when volume increases or decreases
        let bump = if anim.vol_pulse_t < 0.65 {
            let k = (anim.vol_pulse_t / 0.65 * std::f32::consts::PI).sin();
            if anim.vol_dir > 0 {
                1.0 + 0.14 * k
            } else if anim.vol_dir < 0 {
                1.0 - 0.12 * k
            } else {
                1.0 + 0.08 * k
            }
        } else {
            1.0
        };

        match cfg.w_tray.audio_style {
            TrayAudioMeterStyle::LiveVuEqualizer => {
                let has_live_vu = anim.has_audio_vu_energy() && !vol_muted;
                let pulse_wave = if anim.vol_pulse_t < 1.0 {
                    (1.0 - anim.vol_pulse_t) * 0.45
                } else {
                    0.0
                };
                for b_i in 0..4 {
                    let level = if vol_muted {
                        0.08
                    } else if has_live_vu {
                        (anim.audio_vu[b_i] * (0.35 + 0.65 * vol_ratio) + pulse_wave * 0.25)
                            .clamp(0.10, 1.0)
                    } else {
                        // Clean proportional staircase level meter reacting directly to volume adjustments
                        let bar_pos = (b_i as f32 + 1.0) / 4.0;
                        let lit = ((vol_ratio - (b_i as f32) * 0.24) / 0.28).clamp(0.0, 1.0);
                        let dir_ripple = if anim.vol_pulse_t < 1.0 {
                            let phase = if anim.vol_dir >= 0 {
                                anim.vol_pulse_t * 4.5 - b_i as f32 * 0.65
                            } else {
                                anim.vol_pulse_t * 4.5 - (3 - b_i) as f32 * 0.65
                            };
                            phase.sin().max(0.0) * pulse_wave
                        } else {
                            0.0
                        };
                        (0.12 + bar_pos * 0.78 * lit + dir_ripple).clamp(0.10, 1.0)
                    };
                    let bh = (2.2 + level * 9.8) * u * bump;
                    let bx = vx - 6.0 * u + b_i as f32 * 3.4 * u;
                    let col = if vol_muted {
                        (236, 84, 84)
                    } else if b_i % 2 == 0 {
                        audio_col
                    } else {
                        fg_col
                    };
                    let alpha = if vol_muted { 0.65 } else { 0.45 + 0.52 * level };
                    br.SetColor(&rgba(col.0, col.1, col.2, alpha));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: bx,
                                top: vy + 5.2 * u - bh,
                                right: bx + 2.2 * u,
                                bottom: vy + 5.2 * u,
                            },
                            radiusX: 0.9 * u,
                            radiusY: 0.9 * u,
                        },
                        br,
                    );
                }
            }
            TrayAudioMeterStyle::VolumePercentText => {
                if let Some(tfm) = tf_mono {
                    let txt = if vol_muted {
                        "MUTE".to_string()
                    } else {
                        format!("{}%", vol_pct)
                    };
                    let col = if vol_muted || anim.vol_pulse_t < 0.9 {
                        audio_col
                    } else {
                        fg_col
                    };
                    br.SetColor(&rgba(col.0, col.1, col.2, 0.96));
                    draw_d2d_text(
                        rt,
                        &txt,
                        tfm,
                        &D2D_RECT_F {
                            left: vx - 14.0 * u,
                            top: vy - 9.5 * u,
                            right: vx + 14.0 * u,
                            bottom: vy + 6.5 * u,
                        },
                        br,
                    );
                    // Animated proportional volume micro-bar underneath text
                    let bw = 16.0 * u;
                    let by = vy + 6.2 * u;
                    br.SetColor(&rgba(muted_col.0, muted_col.1, muted_col.2, 0.32));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: vx - bw * 0.5,
                                top: by,
                                right: vx + bw * 0.5,
                                bottom: by + 2.2 * u,
                            },
                            radiusX: 1.1 * u,
                            radiusY: 1.1 * u,
                        },
                        br,
                    );
                    if !vol_muted && vol_ratio > 0.01 {
                        br.SetColor(&rgba(audio_col.0, audio_col.1, audio_col.2, 0.95));
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: vx - bw * 0.5,
                                    top: by,
                                    right: vx - bw * 0.5 + bw * vol_ratio,
                                    bottom: by + 2.2 * u,
                                },
                                radiusX: 1.1 * u,
                                radiusY: 1.1 * u,
                            },
                            br,
                        );
                    }
                }
            }
            TrayAudioMeterStyle::RadialArc => {
                // True circular dial gauge sweeping smoothly with vol_display + glowing tip + center cue
                let r_d = 5.8 * u * bump;
                br.SetColor(&rgba(muted_col.0, muted_col.1, muted_col.2, 0.32));
                rt.DrawEllipse(
                    &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                        point: Vector2 { X: vx, Y: vy },
                        radiusX: r_d,
                        radiusY: r_d,
                    },
                    br,
                    1.55 * u,
                    None,
                );
                if !vol_muted && vol_ratio > 0.01 {
                    let sweep = (vol_ratio * 360.0).clamp(4.0, 360.0);
                    br.SetColor(&rgba(audio_col.0, audio_col.1, audio_col.2, 0.96));
                    draw_d2d_arc(rt, d2d, vx, vy, r_d, 0.0, sweep, 2.0 * u, br);
                    // Leading-edge glowing tip dot on the arc
                    let tip_rad = (sweep - 90.0).to_radians();
                    let tx = vx + r_d * tip_rad.cos();
                    let ty = vy + r_d * tip_rad.sin();
                    br.SetColor(&rgba(fg_col.0, fg_col.1, fg_col.2, 0.96));
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: Vector2 { X: tx, Y: ty },
                            radiusX: 1.45 * u,
                            radiusY: 1.45 * u,
                        },
                        br,
                    );
                    // Soft inner energy glow scaling with level
                    br.SetColor(&rgba(audio_col.0, audio_col.1, audio_col.2, 0.25 + 0.35 * vol_ratio));
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: Vector2 { X: vx, Y: vy },
                            radiusX: (1.5 + 1.5 * vol_ratio) * u,
                            radiusY: (1.5 + 1.5 * vol_ratio) * u,
                        },
                        br,
                    );
                } else {
                    // Muted: crisp coral center X inside the dial
                    br.SetColor(&rgba(238, 86, 86, 0.96));
                    rt.DrawLine(
                        Vector2 { X: vx - 2.6 * u, Y: vy - 2.6 * u },
                        Vector2 { X: vx + 2.6 * u, Y: vy + 2.6 * u },
                        br,
                        1.45 * u,
                        None,
                    );
                    rt.DrawLine(
                        Vector2 { X: vx + 2.6 * u, Y: vy - 2.6 * u },
                        Vector2 { X: vx - 2.6 * u, Y: vy + 2.6 * u },
                        br,
                        1.45 * u,
                        None,
                    );
                }
            }
            TrayAudioMeterStyle::SpeakerGlyph => {
                let s = bump;
                br.SetColor(&rgba(fg_col.0, fg_col.1, fg_col.2, if vol_muted { 0.52 } else { 0.95 }));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: vx - 6.2 * u * s,
                        top: vy - 2.5 * u * s,
                        right: vx - 2.8 * u * s,
                        bottom: vy + 2.5 * u * s,
                    },
                    br,
                );
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: vx - 3.0 * u * s,
                        top: vy - 4.6 * u * s,
                        right: vx - 0.8 * u * s,
                        bottom: vy + 4.6 * u * s,
                    },
                    br,
                );
                if vol_muted || vol_ratio < 0.01 {
                    br.SetColor(&rgba(238, 86, 86, 0.96));
                    let xoff = if anim.vol_pulse_t < 0.5 {
                        (anim.vol_pulse_t * 28.0).sin() * 1.2 * u
                    } else {
                        0.0
                    };
                    rt.DrawLine(
                        Vector2 { X: vx + 1.4 * u + xoff, Y: vy - 2.8 * u },
                        Vector2 { X: vx + 6.2 * u + xoff, Y: vy + 2.8 * u },
                        br,
                        1.45 * u,
                        None,
                    );
                    rt.DrawLine(
                        Vector2 { X: vx + 6.2 * u + xoff, Y: vy - 2.8 * u },
                        Vector2 { X: vx + 1.4 * u + xoff, Y: vy + 2.8 * u },
                        br,
                        1.45 * u,
                        None,
                    );
                } else {
                    // 3 progressive curved acoustic arcs reacting smoothly to volume up/down!
                    let wave_shift = if anim.vol_pulse_t < 1.0 {
                        let k = (1.0 - anim.vol_pulse_t) * 1.4 * u;
                        if anim.vol_dir > 0 { k } else if anim.vol_dir < 0 { -k * 0.7 } else { 0.0 }
                    } else {
                        0.0
                    };
                    for (wi, (thresh, base_r)) in [(0.02f32, 3.2f32), (0.34, 5.4), (0.68, 7.6)]
                        .into_iter()
                        .enumerate()
                    {
                        let seg_alpha = ((vol_ratio - thresh) / 0.24).clamp(0.0, 1.0);
                        if seg_alpha > 0.05 {
                            let rad = (base_r * u + wave_shift * (0.45 + wi as f32 * 0.25)).max(1.8 * u);
                            br.SetColor(&rgba(audio_col.0, audio_col.1, audio_col.2, 0.25 + 0.72 * seg_alpha));
                            draw_d2d_arc(
                                rt,
                                d2d,
                                vx - 1.2 * u,
                                vy,
                                rad,
                                42.0,
                                96.0,
                                1.35 * u,
                                br,
                            );
                        }
                    }
                }
            }
        }
    };

    let draw_battery = |bx: f32, by: f32, pct: u8| {
        let bat_ratio = anim.bat_display.clamp(0.0, 1.0);
        let bat_low = pct <= 20 && !bat_charging;
        let charge_pulse = if bat_charging {
            0.5 + 0.5 * anim.bat_charge_phase.sin()
        } else {
            0.0
        };
        let low_pulse = if bat_low {
            0.5 + 0.5 * (anim.bat_charge_phase * 1.6).sin()
        } else {
            0.0
        };
        let bat_col: (u8, u8, u8) = if bat_charging {
            (74, 228, 134)
        } else if bat_low {
            (246, 94, 72)
        } else {
            accent_col
        };

        // Plug/unplug or battery step transition ripple
        if anim.bat_pulse_t < 0.995 {
            let t = anim.bat_pulse_t.clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            let fade = (1.0 - t).powf(1.4);
            let r_rad = (4.2 + ease * 8.0) * u;
            br.SetColor(&rgba(bat_col.0, bat_col.1, bat_col.2, 0.75 * fade));
            rt.DrawEllipse(
                &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                    point: Vector2 { X: bx, Y: by },
                    radiusX: r_rad,
                    radiusY: r_rad,
                },
                br,
                1.45 * u,
                None,
            );
        }

        match cfg.w_tray.battery_style {
            TrayBatteryMeterStyle::Hidden => {}
            TrayBatteryMeterStyle::RadialRingGauge => {
                // True proportional circular arc gauge + charging bolt & shimmer + low-battery pulse
                let r_b = 5.8 * u;
                if bat_charging || bat_low {
                    let halo_a = if bat_charging {
                        0.12 + 0.18 * charge_pulse
                    } else {
                        0.14 + 0.24 * low_pulse
                    };
                    br.SetColor(&rgba(bat_col.0, bat_col.1, bat_col.2, halo_a));
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: Vector2 { X: bx, Y: by },
                            radiusX: (r_b + 1.6 * u),
                            radiusY: (r_b + 1.6 * u),
                        },
                        br,
                    );
                }
                br.SetColor(&rgba(muted_col.0, muted_col.1, muted_col.2, 0.32));
                rt.DrawEllipse(
                    &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                        point: Vector2 { X: bx, Y: by },
                        radiusX: r_b,
                        radiusY: r_b,
                    },
                    br,
                    1.55 * u,
                    None,
                );
                let sweep = (bat_ratio * 360.0).clamp(6.0, 360.0);
                br.SetColor(&rgba(bat_col.0, bat_col.1, bat_col.2, if bat_low { 0.65 + 0.35 * low_pulse } else { 0.95 }));
                draw_d2d_arc(rt, d2d, bx, by, r_b, 0.0, sweep, 2.0 * u, br);
                if bat_charging {
                    // Traveling shimmer highlight along the charging arc + crisp lightning bolt in center
                    let shim_deg = (anim.bat_charge_phase.to_degrees() * 1.4) % sweep.max(10.0);
                    br.SetColor(&rgba(216, 255, 232, 0.85 * (0.4 + 0.6 * charge_pulse)));
                    draw_d2d_arc(rt, d2d, bx, by, r_b, shim_deg, 28.0f32.min(sweep), 2.1 * u, br);
                    br.SetColor(&rgba(244, 255, 248, 0.95));
                    draw_charge_bolt(rt, bx, by, 0.95 * u, br);
                } else {
                    let dot_r = (1.6 + 1.2 * bat_ratio) * u;
                    br.SetColor(&rgba(bat_col.0, bat_col.1, bat_col.2, 0.88));
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: Vector2 { X: bx, Y: by },
                            radiusX: dot_r,
                            radiusY: dot_r,
                        },
                        br,
                    );
                }
            }
            TrayBatteryMeterStyle::PercentOnly => {
                if let Some(tfm) = tf_mono {
                    let s = if bat_charging {
                        format!("{}⚡", pct)
                    } else {
                        format!("{}%", pct)
                    };
                    let fill_col = if bat_charging {
                        rgba(74, 228, 134, 0.82 + 0.18 * charge_pulse)
                    } else if bat_low {
                        rgba(246, 94, 72, 0.68 + 0.32 * low_pulse)
                    } else {
                        rgba(fg_col.0, fg_col.1, fg_col.2, 0.94)
                    };
                    br.SetColor(&fill_col);
                    draw_d2d_text(
                        rt,
                        &s,
                        tfm,
                        &D2D_RECT_F {
                            left: bx - 15.0 * u,
                            top: by - 9.5 * u,
                            right: bx + 15.0 * u,
                            bottom: by + 6.5 * u,
                        },
                        br,
                    );
                    // Animated proportional battery micro-bar underneath
                    let bw = 16.0 * u;
                    let bar_y = by + 6.2 * u;
                    br.SetColor(&rgba(muted_col.0, muted_col.1, muted_col.2, 0.30));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: bx - bw * 0.5,
                                top: bar_y,
                                right: bx + bw * 0.5,
                                bottom: bar_y + 2.1 * u,
                            },
                            radiusX: 1.0 * u,
                            radiusY: 1.0 * u,
                        },
                        br,
                    );
                    let fw = (bw * bat_ratio).max(2.0 * u);
                    br.SetColor(&rgba(bat_col.0, bat_col.1, bat_col.2, 0.94));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: bx - bw * 0.5,
                                top: bar_y,
                                right: bx - bw * 0.5 + fw,
                                bottom: bar_y + 2.1 * u,
                            },
                            radiusX: 1.0 * u,
                            radiusY: 1.0 * u,
                        },
                        br,
                    );
                }
            }
            TrayBatteryMeterStyle::HorizontalCell => {
                let bw = 15.6 * u;
                let bh = 9.0 * u;
                let bx_body = bx - 1.2 * u;
                let b_rect = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bx_body - bw * 0.5,
                        top: by - bh * 0.5,
                        right: bx_body + bw * 0.5,
                        bottom: by + bh * 0.5,
                    },
                    radiusX: 2.0 * u,
                    radiusY: 2.0 * u,
                };
                br.SetColor(&rgba(
                    if bat_low { 246 } else { fg_col.0 },
                    if bat_low { 94 } else { fg_col.1 },
                    if bat_low { 72 } else { fg_col.2 },
                    if bat_low { 0.65 + 0.35 * low_pulse } else { 0.88 },
                ));
                rt.DrawRoundedRectangle(&b_rect, br, 1.15 * u, None);
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: b_rect.rect.right + 0.8 * u,
                        top: by - 2.0 * u,
                        right: b_rect.rect.right + 2.4 * u,
                        bottom: by + 2.0 * u,
                    },
                    br,
                );
                let pad = 1.9 * u;
                let inner_w = bw - pad * 2.0;
                let fw = (inner_w * bat_ratio).max(2.0 * u);
                let fill_alpha = if bat_low {
                    0.62 + 0.36 * low_pulse
                } else {
                    0.92
                };
                br.SetColor(&rgba(bat_col.0, bat_col.1, bat_col.2, fill_alpha));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: b_rect.rect.left + pad,
                            top: b_rect.rect.top + pad,
                            right: b_rect.rect.left + pad + fw,
                            bottom: b_rect.rect.bottom - pad,
                        },
                        radiusX: 0.9 * u,
                        radiusY: 0.9 * u,
                    },
                    br,
                );
                if bat_charging {
                    // Animated shimmer highlight gliding across the green charge bar + lightning bolt
                    let sweep_t = (anim.bat_charge_phase * 0.45).fract();
                    let shim_w = (fw * 0.35).clamp(2.2 * u, 4.8 * u);
                    let shim_x = b_rect.rect.left + pad + (fw - shim_w).max(0.0) * sweep_t;
                    br.SetColor(&rgba(232, 255, 240, 0.55 * (0.4 + 0.6 * charge_pulse)));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: shim_x,
                                top: b_rect.rect.top + pad,
                                right: (shim_x + shim_w).min(b_rect.rect.left + pad + fw),
                                bottom: b_rect.rect.bottom - pad,
                            },
                            radiusX: 0.8 * u,
                            radiusY: 0.8 * u,
                        },
                        br,
                    );
                    br.SetColor(&rgba(255, 255, 255, 0.95));
                    draw_charge_bolt(rt, bx_body, by, 0.85 * u, br);
                }
            }
        }
    };

    let show_net = cfg.w_tray.eff_show_net();
    let show_audio = cfg.w_tray.eff_show_audio();
    let visible_bat = bat_pct.filter(|_| cfg.w_tray.eff_show_battery());
    if !show_net && !show_audio && visible_bat.is_none() {
        return;
    }
    if show_audio {
        let pts = tray_cluster_item_centers(rect, is_vertical, show_net, visible_bat.is_some());
        if let Some((wx, wy)) = pts.wifi {
            draw_wifi(wx, wy);
        }
        draw_speaker(pts.speaker.0, pts.speaker.1);
        if let (Some((bx, by)), Some(bpct)) = (pts.battery, visible_bat) {
            draw_battery(bx, by, bpct);
        }
    } else {
        let w = (rect.right - rect.left).max(16.0);
        let h = (rect.bottom - rect.top).max(16.0);
        let cx = (rect.left + rect.right) * 0.5;
        let cy = (rect.top + rect.bottom) * 0.5;
        match (show_net, visible_bat) {
            (true, Some(bpct)) => {
                if is_vertical {
                    draw_wifi(cx, rect.top + h * 0.30);
                    draw_battery(cx, rect.top + h * 0.70, bpct);
                } else {
                    draw_wifi(rect.left + w * 0.30, cy);
                    draw_battery(rect.left + w * 0.72, cy, bpct);
                }
            }
            (true, None) => draw_wifi(cx, cy),
            (false, Some(bpct)) => draw_battery(cx, cy, bpct),
            (false, None) => {}
        }
    }

    // Non-destructive live volume badge + animated bar overlay during volume adjustment
    // (preserves all animated tray indicators underneath while clearly showing exact % / MUTE)
    if show_audio && show_vol_osd && (anim.vol_badge_ttl > 0.01 || hovered) {
        let pts = tray_cluster_item_centers(rect, is_vertical, show_net, visible_bat.is_some());
        let fade = if anim.vol_badge_ttl > 0.01 {
            (anim.vol_badge_ttl / 0.28).clamp(0.0, 1.0)
        } else {
            0.92
        };
        if let Some(tfm) = tf_mono {
            let txt = if vol_muted {
                "MUTE".to_string()
            } else if is_vertical {
                format!("{}%", vol_pct)
            } else {
                format!("VOL {}%", vol_pct)
            };
            let pill_h = if is_vertical { 17.0 * u } else { 15.0 * u };
            let pill_rc = if is_vertical {
                let py = (pts.speaker.1 + 7.5 * u).min(rect.bottom - pill_h - 1.0 * u);
                D2D_RECT_F {
                    left: rect.left + 2.0 * u,
                    top: py,
                    right: rect.right - 2.0 * u,
                    bottom: py + pill_h,
                }
            } else {
                D2D_RECT_F {
                    left: rect.left + 2.5 * u,
                    top: rect.bottom - pill_h - 1.0 * u,
                    right: rect.right - 2.5 * u,
                    bottom: rect.bottom - 1.0 * u,
                }
            };
            br.SetColor(&rgba(12, 16, 22, 0.94 * fade));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: pill_rc, radiusX: 4.5 * u, radiusY: 4.5 * u },
                br,
            );
            br.SetColor(&rgba(audio_col.0, audio_col.1, audio_col.2, 0.55 * fade));
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: pill_rc, radiusX: 4.5 * u, radiusY: 4.5 * u },
                br,
                0.9 * u,
                None,
            );
            br.SetColor(&rgba(248, 252, 255, 0.96 * fade));
            draw_d2d_text(
                rt,
                &txt,
                tfm,
                &D2D_RECT_F {
                    left: pill_rc.left + 1.5 * u,
                    top: pill_rc.top,
                    right: pill_rc.right - 1.5 * u,
                    bottom: pill_rc.bottom - 3.0 * u,
                },
                br,
            );
            let bar_bg = D2D_RECT_F {
                left: pill_rc.left + 3.5 * u,
                top: pill_rc.bottom - 3.6 * u,
                right: pill_rc.right - 3.5 * u,
                bottom: pill_rc.bottom - 1.4 * u,
            };
            br.SetColor(&rgba(muted_col.0, muted_col.1, muted_col.2, 0.35 * fade));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: bar_bg, radiusX: 1.1 * u, radiusY: 1.1 * u },
                br,
            );
            if !vol_muted && vol_ratio > 0.01 {
                let bar_fg = D2D_RECT_F {
                    left: bar_bg.left,
                    top: bar_bg.top,
                    right: bar_bg.left + (bar_bg.right - bar_bg.left) * vol_ratio,
                    bottom: bar_bg.bottom,
                };
                br.SetColor(&rgba(audio_col.0, audio_col.1, audio_col.2, 0.96 * fade));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: bar_fg, radiusX: 1.1 * u, radiusY: 1.1 * u },
                    br,
                );
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TrayClusterPoints {
    wifi: Option<(f32, f32)>,
    speaker: (f32, f32),
    battery: Option<(f32, f32)>,
}

fn tray_cluster_slot_span_cfg(
    is_vertical: bool,
    base_sz: f32,
    has_battery: bool,
    cfg: &AppConfig,
    u: f32,
) -> f32 {
    let show_net = cfg.w_tray.eff_show_net();
    let show_audio = cfg.w_tray.eff_show_audio();
    let show_bat = has_battery && cfg.w_tray.eff_show_battery();
    let count = usize::from(show_audio) + usize::from(show_net) + usize::from(show_bat);
    if count == 0 {
        return 0.0;
    }
    let text_slots = usize::from(
        show_audio && cfg.w_tray.audio_style == crate::config::TrayAudioMeterStyle::VolumePercentText,
    ) + usize::from(
        show_net && cfg.w_tray.net_style == crate::config::TrayNetMeterStyle::LiveThroughputText,
    ) + usize::from(
        show_bat && cfg.w_tray.battery_style == crate::config::TrayBatteryMeterStyle::PercentOnly,
    );
    let s = (base_sz / (36.0 * u.max(0.5))).clamp(0.78, 2.05);
    if is_vertical {
        let bonus = (text_slots as f32) * 4.0 * u * s;
        match count {
            3 => (base_sz * 1.48).max(66.0 * u) + bonus,
            2 => base_sz.max(44.0 * u) + bonus,
            _ => base_sz + bonus,
        }
    } else {
        let bonus = (text_slots as f32) * 10.0 * u * s;
        match count {
            3 => 82.0 * u * s + bonus,
            2 => 58.0 * u * s + bonus,
            _ => (base_sz.clamp(30.0 * u, 76.0 * u) + bonus)
                .max(if text_slots > 0 { 42.0 * u * s } else { 0.0 }),
        }
    }
}

#[allow(dead_code)]
fn tray_cluster_slot_span(
    is_vertical: bool,
    base_sz: f32,
    has_battery: bool,
    net_style: TrayNetMeterStyle,
    bat_style: TrayBatteryMeterStyle,
    u: f32,
) -> f32 {
    let show_net = net_style != TrayNetMeterStyle::Hidden;
    let show_bat = has_battery && bat_style != TrayBatteryMeterStyle::Hidden;
    let count = 1 + usize::from(show_net) + usize::from(show_bat);
    if is_vertical {
        match count {
            3 => (base_sz * 1.48).max(66.0 * u),
            2 => base_sz.max(44.0 * u),
            _ => base_sz,
        }
    } else {
        match count {
            3 => 82.0 * u,
            2 => 58.0 * u,
            _ => base_sz.min(44.0 * u).max(34.0 * u),
        }
    }
}

fn tray_cluster_item_centers(
    rect: D2D_RECT_F,
    is_vertical: bool,
    show_net: bool,
    show_bat: bool,
) -> TrayClusterPoints {
    let w = (rect.right - rect.left).max(16.0);
    let h = (rect.bottom - rect.top).max(16.0);
    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    if is_vertical {
        match (show_net, show_bat) {
            (true, true) => TrayClusterPoints {
                wifi: Some((cx, rect.top + h * 0.21)),
                speaker: (cx, rect.top + h * 0.50),
                battery: Some((cx, rect.top + h * 0.79)),
            },
            (true, false) => TrayClusterPoints {
                wifi: Some((cx, rect.top + h * 0.30)),
                speaker: (cx, rect.top + h * 0.70),
                battery: None,
            },
            (false, true) => TrayClusterPoints {
                wifi: None,
                speaker: (cx, rect.top + h * 0.30),
                battery: Some((cx, rect.top + h * 0.70)),
            },
            (false, false) => TrayClusterPoints {
                wifi: None,
                speaker: (cx, cy),
                battery: None,
            },
        }
    } else {
        match (show_net, show_bat) {
            (true, true) => TrayClusterPoints {
                wifi: Some((rect.left + w * 0.20, cy)),
                speaker: (rect.left + w * 0.49, cy),
                battery: Some((rect.left + w * 0.79, cy)),
            },
            (true, false) => TrayClusterPoints {
                wifi: Some((rect.left + w * 0.30, cy)),
                speaker: (rect.left + w * 0.72, cy),
                battery: None,
            },
            (false, true) => TrayClusterPoints {
                wifi: None,
                speaker: (rect.left + w * 0.30, cy),
                battery: Some((rect.left + w * 0.72, cy)),
            },
            (false, false) => TrayClusterPoints {
                wifi: None,
                speaker: (cx, cy),
                battery: None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock_themes::bind_active_dock_backdrop_ex;

    #[test]
    fn dock_monitor_pane_hit_and_band_on_secondary_display() {
        let sec_mon = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        let mut pane = DockMonitorPane::new(sec_mon, false);
        pane.shelf_rect = RECT { left: -1200, top: 1012, right: -720, bottom: 1072 };

        assert!(pane.is_point_in_dock_band(
            POINT { x: -960, y: 1050 },
            MacDockEdge::Bottom,
            DockLayoutKind::FishEyeShelf,
            0.0,
            1.0
        ));
        assert!(!pane.is_point_in_dock_band(
            POINT { x: 400, y: 1050 },
            MacDockEdge::Bottom,
            DockLayoutKind::FishEyeShelf,
            0.0,
            1.0
        ));
    }

    #[test]
    fn tray_overflow_position_clamps_for_all_four_edges_and_secondary_monitor() {
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let ov_w = 220;
        let ov_h = 140;

        // Bottom edge dock near right corner -> opens above anchor & clamps inside right edge
        let (bx, by) = compute_tray_overflow_pos(
            RECT { left: 1850, top: 1020, right: 1880, bottom: 1070 },
            MacDockEdge::Bottom,
            mon,
            ov_w,
            ov_h,
        );
        assert!(bx + ov_w <= mon.right - 8 && bx >= mon.left + 8);
        assert!(by + ov_h < 1020);

        // Top edge dock -> opens below anchor
        let (tx, ty) = compute_tray_overflow_pos(
            RECT { left: 900, top: 8, right: 930, bottom: 56 },
            MacDockEdge::Top,
            mon,
            ov_w,
            ov_h,
        );
        assert!(tx >= mon.left + 8 && tx + ov_w <= mon.right - 8);
        assert!(ty > 56);

        // Left edge dock -> opens to the right of anchor
        let (lx, ly) = compute_tray_overflow_pos(
            RECT { left: 6, top: 500, right: 56, bottom: 530 },
            MacDockEdge::Left,
            mon,
            ov_w,
            ov_h,
        );
        assert!(lx > 56);
        assert!(ly >= mon.top + 8 && ly + ov_h <= mon.bottom - 8);

        // Right edge dock on negative-X secondary monitor -> opens to the left of anchor & stays on secondary monitor
        let sec = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        let (rx, ry) = compute_tray_overflow_pos(
            RECT { left: -56, top: 980, right: -6, bottom: 1010 },
            MacDockEdge::Right,
            sec,
            ov_w,
            ov_h,
        );
        assert!(rx + ov_w < -56 && rx >= sec.left + 8);
        assert!(ry + ov_h <= sec.bottom - 8 && ry >= sec.top + 8);
    }

    #[test]
    fn dock_cross_metrics_independent_orbs_has_indicator_clearance() {
        let mut cfg = AppConfig::default();
        cfg.tb_theme = TaskbarTheme::InvisibleGhostDock;
        cfg.mac_dock_icon_size = 34;
        let (spec, _vert, base_sz, shelf_cross, edge_gap, _wing) = dock_cross_metrics(&cfg, 1.0);
        assert_eq!(spec.layout, DockLayoutKind::IndependentOrbs);
        assert!(edge_gap >= 10.0);
        assert!(shelf_cross >= base_sz + 20.0);
    }

    #[test]
    fn thumb_bridge_corridor_never_swallows_adjacent_dock_icons() {
        let anchor_a = RECT { left: 900, top: 1020, right: 944, bottom: 1064 };
        let popup_a = RECT { left: 720, top: 860, right: 1124, bottom: 1004 };
        let br = compute_thumb_bridge_rect(anchor_a, popup_a, MacDockEdge::Bottom);
        // Point in the open air gap between App A and its popup is inside the bridge
        let gap_pt = POINT { x: 922, y: 1012 };
        assert!(
            gap_pt.x >= br.left && gap_pt.x <= br.right && gap_pt.y >= br.top && gap_pt.y <= br.bottom,
            "Air-gap point between hovered icon and popup must stay in bridge corridor"
        );
        // Center of adjacent App B icon right next to App A must NOT be swallowed by bridge_rect
        let adj_app_b = POINT { x: 970, y: 1042 };
        assert!(
            !(adj_app_b.x >= br.left && adj_app_b.x <= br.right && adj_app_b.y >= br.top && adj_app_b.y <= br.bottom),
            "Adjacent dock icon center must not be locked inside previous app's bridge_rect"
        );

        // Verify Top / Left / Right edges similarly exclude adjacent icon centers
        let top_a = RECT { left: 900, top: 12, right: 944, bottom: 56 };
        let top_p = RECT { left: 720, top: 70, right: 1124, bottom: 214 };
        let br_top = compute_thumb_bridge_rect(top_a, top_p, MacDockEdge::Top);
        assert!(br_top.top >= top_a.bottom - 4 && br_top.bottom >= top_p.top);
        assert!(34 < br_top.top, "Adjacent top-dock icon center must remain above bridge");

        let left_a = RECT { left: 12, top: 500, right: 56, bottom: 544 };
        let left_p = RECT { left: 70, top: 380, right: 270, bottom: 660 };
        let br_left = compute_thumb_bridge_rect(left_a, left_p, MacDockEdge::Left);
        assert!(br_left.left >= left_a.right - 4 && br_left.right >= left_p.left);
        assert!(34 < br_left.left, "Adjacent left-dock icon center must remain left of bridge");

        let right_a = RECT { left: 1864, top: 500, right: 1908, bottom: 544 };
        let right_p = RECT { left: 1650, top: 380, right: 1850, bottom: 660 };
        let br_right = compute_thumb_bridge_rect(right_a, right_p, MacDockEdge::Right);
        assert!(br_right.right <= right_a.left + 4 && br_right.left <= right_p.right);
        assert!(1886 > br_right.right, "Adjacent right-dock icon center must remain right of bridge");
    }

    #[test]
    fn thumb_hover_switches_immediately_app_to_app_even_in_bridge_rim() {
        // Cursor directly inside popup -> keep stable
        assert_eq!(
            decide_thumb_hover_action(true, false, false, false, false),
            ThumbHoverAction::KeepStable
        );
        // Cursor moves from App A onto adjacent App B inside dock (even if inside bridge rim!)
        assert_eq!(
            decide_thumb_hover_action(false, true, true, true, true),
            ThumbHoverAction::SwitchOrOpen
        );
        // Cursor moves from App A onto adjacent App B outside bridge
        assert_eq!(
            decide_thumb_hover_action(false, true, false, true, true),
            ThumbHoverAction::SwitchOrOpen
        );
        // Cursor moves from App A onto a non-running slot (Start/Search/pinned closed app)
        assert_eq!(
            decide_thumb_hover_action(false, true, true, false, true),
            ThumbHoverAction::HideNow
        );
        // Cursor crosses empty dock rim inside bridge heading straight up to popup -> keep stable
        assert_eq!(
            decide_thumb_hover_action(false, true, true, false, false),
            ThumbHoverAction::KeepStable
        );
        // Cursor in open air gap strictly between dock and popup -> keep stable
        assert_eq!(
            decide_thumb_hover_action(false, false, true, false, false),
            ThumbHoverAction::KeepStable
        );
        // Cursor moved completely off dock & popup -> expire after grace period
        assert_eq!(
            decide_thumb_hover_action(false, false, false, false, false),
            ThumbHoverAction::ExpireGrace
        );
    }

    #[test]
    fn vertical_tray_cluster_shows_battery_with_balanced_three_item_layout() {
        let span3_v = tray_cluster_slot_span(
            true,
            44.0,
            true,
            TrayNetMeterStyle::SignalBars,
            TrayBatteryMeterStyle::HorizontalCell,
            1.0,
        );
        let span2_v = tray_cluster_slot_span(
            true,
            44.0,
            false,
            TrayNetMeterStyle::SignalBars,
            TrayBatteryMeterStyle::HorizontalCell,
            1.0,
        );
        let span_hidden_bat_v = tray_cluster_slot_span(
            true,
            44.0,
            true,
            TrayNetMeterStyle::SignalBars,
            TrayBatteryMeterStyle::Hidden,
            1.0,
        );
        assert!(span3_v >= 66.0, "Vertical tray with battery must allocate >=66px height, got {span3_v}");
        assert!(span3_v > span2_v, "3-item vertical tray span must exceed 2-item vertical span");
        assert!((span2_v - span_hidden_bat_v).abs() < 0.01);

        let v_rect = D2D_RECT_F {
            left: 8.0,
            top: 400.0,
            right: 52.0,
            bottom: 400.0 + span3_v,
        };
        let v_pts = tray_cluster_item_centers(v_rect, true, true, true);
        let wifi = v_pts.wifi.expect("Vertical 3-item tray must include Wi-Fi center");
        let bat = v_pts.battery.expect("Vertical 3-item tray must include Battery center");
        assert!((wifi.0 - 30.0).abs() < 0.01 && (v_pts.speaker.0 - 30.0).abs() < 0.01 && (bat.0 - 30.0).abs() < 0.01);
        assert!(wifi.1 < v_pts.speaker.1 && v_pts.speaker.1 < bat.1);
        assert!(
            (v_pts.speaker.1 - wifi.1) >= 16.0 && (bat.1 - v_pts.speaker.1) >= 16.0,
            "Vertical tray icons must have >=16px center-to-center spacing"
        );
        assert!(wifi.1 - v_rect.top >= 10.0 && v_rect.bottom - bat.1 >= 10.0);

        // Hidden network still keeps battery visible in vertical dock
        let v_pts_no_net = tray_cluster_item_centers(v_rect, true, false, true);
        assert!(v_pts_no_net.wifi.is_none());
        let bat2 = v_pts_no_net.battery.expect("Battery must remain visible when net meter is hidden");
        assert!(v_pts_no_net.speaker.1 < bat2.1);

        // Horizontal mode preserves 3-item (82px) & 2-item (58px) layout
        let span3_h = tray_cluster_slot_span(
            false,
            44.0,
            true,
            TrayNetMeterStyle::SignalBars,
            TrayBatteryMeterStyle::HorizontalCell,
            1.0,
        );
        let span2_h = tray_cluster_slot_span(
            false,
            44.0,
            false,
            TrayNetMeterStyle::SignalBars,
            TrayBatteryMeterStyle::HorizontalCell,
            1.0,
        );
        assert!((span3_h - 82.0).abs() < 0.01);
        assert!((span2_h - 58.0).abs() < 0.01);
        let h_rect = D2D_RECT_F { left: 100.0, top: 10.0, right: 100.0 + span3_h, bottom: 54.0 };
        let h_pts = tray_cluster_item_centers(h_rect, false, true, true);
        let hw = h_pts.wifi.unwrap();
        let hb = h_pts.battery.unwrap();
        assert!(hw.0 < h_pts.speaker.0 && h_pts.speaker.0 < hb.0);
    }

    #[test]
    fn dock_timer_cadence_drops_to_idle_and_obeys_anim_fps() {
        // Active spring/slide/bounce/ambient motion obeys max(8, 1000 / anim_fps)
        assert_eq!(compute_dock_timer_ms(true, false, false, false, 45), 22);
        assert_eq!(compute_dock_timer_ms(true, true, true, true, 24), 41);
        assert_eq!(compute_dock_timer_ms(false, true, false, false, 30), 33);
        assert_eq!(compute_dock_timer_ms(false, false, false, true, 60), 16);
        assert_eq!(compute_dock_timer_ms(false, false, false, true, 90), 11);
        assert_eq!(compute_dock_timer_ms(false, false, false, true, 120), 8);
        // Thumbnail popup polls calmly at 2x frame interval clamped 40..=80ms
        assert_eq!(compute_dock_timer_ms(false, false, true, false, 45), 44);
        assert_eq!(compute_dock_timer_ms(false, false, true, false, 24), 80);
        assert_eq!(compute_dock_timer_ms(false, false, true, false, 120), 40);
        // Settled static/tactile dock drops completely to 0ms (0% idle CPU)
        assert_eq!(compute_dock_timer_ms(false, false, false, false, 45), 0);
        assert_eq!(compute_dock_timer_ms(false, false, false, false, 120), 0);

        // Disabled dock engine always reports 0ms timer even on ambient themes
        let eng = MacDockEngine::new(HINSTANCE::default());
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::OceanTideDock);
        assert_eq!(eng.desired_timer_ms(&cfg), 0);

        // Vertical dock with marquee_ticker enabled does not falsely trigger ambient animation
        let mut vert_cfg = AppConfig::default();
        vert_cfg.apply_taskbar_theme_preset(TaskbarTheme::SaddleLeatherDock);
        vert_cfg.mac_dock_edge = MacDockEdge::Left;
        vert_cfg.w_hud.marquee_ticker = true;
        assert!(
            !crate::dock_themes::is_ambient_animated_cfg(&vert_cfg),
            "Static vertical dock must not run ambient animation just because marquee_ticker is true"
        );
    }

    #[test]
    fn reactive_tray_animations_all_styles_and_idle_settling() {
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::RealisticWaterDock);
        cfg.tb_ambient_anim = true;

        let mut anim = TrayAnimState::default();
        anim.seed_volume(70, false);
        anim.seed_net(true, 90);
        anim.seed_battery(Some(75));
        assert!(
            !anim.is_active(&cfg, false, false, false),
            "Freshly seeded tray must be idle (0% CPU) with no spurious startup animation"
        );

        // 1. Reducing volume triggers directional -1 animation, smooth glide, and live badge
        anim.on_volume_change(70, 40, false, false, true);
        assert_eq!(anim.vol_dir, -1);
        assert_eq!(anim.vol_pulse_t, 0.0);
        assert!(anim.vol_badge_ttl > 1.0);
        assert!(anim.is_active(&cfg, false, false, false));
        let moved = anim.step(0.022, false, false, false, true);
        assert!(moved);
        assert!(anim.vol_display < 0.70 && anim.vol_display > 0.40);
        assert!(anim.vol_pulse_t > 0.0 && anim.vol_pulse_t < 1.0);

        // Increasing volume flips direction to +1; mute toggle sets direction to 0
        anim.on_volume_change(40, 82, false, false, true);
        assert_eq!(anim.vol_dir, 1);
        anim.on_volume_change(82, 82, false, true, true);
        assert_eq!(anim.vol_dir, 0);
        assert!(anim.is_active(&cfg, true, false, false));

        // 2. Network & Battery transitions trigger ripples and settle back to exact idle
        anim.on_net_change(false, 0, true);
        assert_eq!(anim.net_pulse_t, 0.0);
        anim.on_battery_change(Some(74), true);
        assert_eq!(anim.bat_pulse_t, 0.0);

        // Run ~2.5s of frames (at 45 FPS = 0.022s) -> all transients settle cleanly to 0% idle
        for _ in 0..120 {
            anim.step(0.022, true, false, false, true);
        }
        assert!(
            !anim.is_active(&cfg, true, false, false),
            "Settled tray must drop back to idle once transient volume/net/bat pulses finish"
        );

        // Charging and low-battery states keep gentle ambient shimmer active when enabled
        assert!(anim.is_active(&cfg, false, true, false));
        assert!(anim.is_active(&cfg, false, false, true));
        // LiveVuEqualizer wakes up on real audio bands and settles when audio stops
        cfg.w_tray.audio_style = TrayAudioMeterStyle::LiveVuEqualizer;
        anim.update_audio_vu(&[0.8; 12]);
        assert!(anim.is_active(&cfg, false, false, false));
        for _ in 0..25 {
            anim.update_audio_vu(&[0.0; 12]);
        }
        assert!(!anim.has_audio_vu_energy());

        // 3. Direct2D smoke test across ALL Audio × Net × Battery styles (horizontal + vertical)
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics(), "Direct2D graphics must initialize for tray render test");
        let mut surf = DibSurface::new();
        assert!(surf.ensure_size(120, 120));
        let rc = RECT { left: 0, top: 0, right: 120, bottom: 120 };
        let rt = eng.dc_rt.as_ref().unwrap();
        let br = unsafe { rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None).unwrap() };
        unsafe {
            assert!(rt.BindDC(surf.mem_dc, &rc).is_ok());
            rt.BeginDraw();
            for &aud in &TrayAudioMeterStyle::ALL {
                for &net in &TrayNetMeterStyle::ALL {
                    for &bat in &TrayBatteryMeterStyle::ALL {
                        cfg.w_tray.audio_style = aud;
                        cfg.w_tray.net_style = net;
                        cfg.w_tray.battery_style = bat;
                        anim.on_volume_change(75, 42, false, false, true);
                        anim.step(0.05, false, true, false, true);
                        for is_vert in [false, true] {
                            let slot_rc = if is_vert {
                                D2D_RECT_F { left: 8.0, top: 8.0, right: 56.0, bottom: 92.0 }
                            } else {
                                D2D_RECT_F { left: 8.0, top: 8.0, right: 94.0, bottom: 52.0 }
                            };
                            draw_tray_cluster(
                                rt,
                                eng.d2d.as_ref(),
                                &br,
                                eng.tf_mono.as_ref(),
                                slot_rc,
                                42,
                                false,
                                true,
                                78,
                                Some(86),
                                true,
                                true,
                                true,
                                (244, 250, 255),
                                (165, 190, 210),
                                (0, 224, 240),
                                &cfg,
                                &anim,
                                1.2,
                                is_vert,
                                1.0,
                            );
                        }
                    }
                }
            }
            assert!(rt.EndDraw(None, None).is_ok());
        }
        surf.release();
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn vertical_dock_hover_band_and_tooltip_dwell_stay_strictly_tight() {
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mut right_pane = DockMonitorPane::new(mon, true);
        right_pane.shelf_rect = RECT { left: 1852, top: 140, right: 1914, bottom: 940 };

        // 1. Right-edge FishEye dock: cursor 10px left of shelf (app scrollbar zone) MUST NOT hover
        assert!(!right_pane.is_point_in_dock_band(
            POINT { x: 1842, y: 540 },
            MacDockEdge::Right,
            DockLayoutKind::FishEyeShelf,
            0.0,
            1.0
        ));
        // Cursor 6px above or below vertical shelf ends MUST NOT hover
        assert!(!right_pane.is_point_in_dock_band(
            POINT { x: 1880, y: 132 },
            MacDockEdge::Right,
            DockLayoutKind::FishEyeShelf,
            0.0,
            1.0
        ));
        // Cursor directly on shelf or within 2px of shelf left edge MUST hover
        assert!(right_pane.is_point_in_dock_band(
            POINT { x: 1850, y: 540 },
            MacDockEdge::Right,
            DockLayoutKind::FishEyeShelf,
            0.0,
            1.0
        ));
        assert!(right_pane.is_point_in_dock_band(
            POINT { x: 1880, y: 540 },
            MacDockEdge::Right,
            DockLayoutKind::FishEyeShelf,
            0.0,
            1.0
        ));

        // 2. Left-edge dock: 12px right of shelf MUST NOT hover; within 2px MUST hover
        let mut left_pane = DockMonitorPane::new(mon, true);
        left_pane.shelf_rect = RECT { left: 6, top: 140, right: 68, bottom: 940 };
        assert!(!left_pane.is_point_in_dock_band(
            POINT { x: 80, y: 540 },
            MacDockEdge::Left,
            DockLayoutKind::FishEyeShelf,
            0.0,
            1.0
        ));
        assert!(left_pane.is_point_in_dock_band(
            POINT { x: 70, y: 540 },
            MacDockEdge::Left,
            DockLayoutKind::FishEyeShelf,
            0.0,
            1.0
        ));

        // 3. Auto-hide reveal on right edge ignores top-right maximized window Close (×) corner
        assert!(!is_point_on_dock_reveal_edge(
            POINT { x: 1919, y: 10 },
            mon,
            right_pane.shelf_rect,
            MacDockEdge::Right,
            1.0
        ));
        // And ignores points 4px away from right edge
        assert!(!is_point_on_dock_reveal_edge(
            POINT { x: 1915, y: 540 },
            mon,
            right_pane.shelf_rect,
            MacDockEdge::Right,
            1.0
        ));
        // Only triggers within 2px of right edge inside vertical dock span
        assert!(is_point_on_dock_reveal_edge(
            POINT { x: 1919, y: 540 },
            mon,
            right_pane.shelf_rect,
            MacDockEdge::Right,
            1.0
        ));

        // 4. Vertical tooltip dwell guard blocks brief cursor grazes (<110ms) and allows intentional hover
        let t0 = Instant::now();
        assert!(!vertical_tooltip_ready(
            MacDockEdge::Right,
            true,
            Some(t0),
            t0 + Duration::from_millis(40)
        ));
        assert!(vertical_tooltip_ready(
            MacDockEdge::Right,
            true,
            Some(t0),
            t0 + Duration::from_millis(120)
        ));
        assert!(!vertical_tooltip_ready(
            MacDockEdge::Right,
            false,
            Some(t0),
            t0 + Duration::from_millis(200)
        ));
        // Horizontal bottom dock remains immediate
        assert!(vertical_tooltip_ready(
            MacDockEdge::Bottom,
            true,
            Some(t0),
            t0 + Duration::from_millis(10)
        ));
    }

    #[test]
    fn live_dock_photorealistic_render_verification() {
        use std::f32::consts::FRAC_PI_2;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        let rt = eng.dc_rt.as_ref().unwrap().clone();
        eng.tray_vol_pct = 74;
        eng.tray_wifi_on = true;
        eng.tray_wifi_signal = 86;
        eng.tray_bat_pct = Some(82);
        eng.tray_bat_charging = false;

        // Build colorful miniature app icon bitmaps (Explorer, Spotify, WhatsApp, Chrome, Code, Settings)
        let make_icon_bmp = |kind: usize| -> Option<ID2D1Bitmap> {
            let sz = 64u32;
            let mut px = vec![0u8; (sz * sz * 4) as usize];
            for y in 0..sz {
                for x in 0..sz {
                    let fx = (x as f32 + 0.5) / sz as f32 * 2.0 - 1.0;
                    let fy = (y as f32 + 0.5) / sz as f32 * 2.0 - 1.0;
                    let r2 = fx * fx + fy * fy;
                    let (r, g, b, a) = match kind % 6 {
                        0 => {
                            // Golden File Explorer folder
                            let in_body = fx.abs() < 0.84 && fy > -0.45 && fy < 0.72;
                            let in_tab = fx > -0.84 && fx < -0.06 && fy > -0.72 && fy <= -0.42;
                            if in_body || in_tab {
                                if fy > 0.30 && fx.abs() < 0.36 && fy < 0.62 {
                                    (36u8, 128u8, 224u8, 255u8)
                                } else if in_tab {
                                    (230, 174, 42, 255)
                                } else {
                                    (252, 204, 68, 255)
                                }
                            } else {
                                (0, 0, 0, 0)
                            }
                        }
                        1 => {
                            // Emerald Spotify orb
                            if r2 < 0.78 {
                                let stripe = ((fy + 0.28).abs() < 0.06
                                    || (fy - 0.02).abs() < 0.06
                                    || (fy - 0.30).abs() < 0.06)
                                    && fx.abs() < 0.48;
                                if stripe { (14, 34, 20, 255) } else { (38, 212, 102, 255) }
                            } else {
                                (0, 0, 0, 0)
                            }
                        }
                        2 => {
                            // Chrome vivid tri-color ring
                            if r2 < 0.14 {
                                (48, 134, 246, 255)
                            } else if r2 < 0.22 {
                                (252, 252, 255, 255)
                            } else if r2 < 0.78 {
                                let ang = fy.atan2(fx);
                                if ang < -0.52 && ang > -2.62 {
                                    (236, 72, 58, 255)
                                } else if ang >= -0.52 && ang < 1.57 {
                                    (248, 198, 48, 255)
                                } else {
                                    (54, 184, 96, 255)
                                }
                            } else {
                                (0, 0, 0, 0)
                            }
                        }
                        3 => {
                            // WhatsApp bright green badge
                            if r2 < 0.76 {
                                let ring = r2 > 0.30 && r2 < 0.46;
                                if ring { (252, 255, 252, 255) } else { (42, 210, 96, 255) }
                            } else {
                                (0, 0, 0, 0)
                            }
                        }
                        4 => {
                            // VS Code blue rounded tile
                            if fx.abs() < 0.78 && fy.abs() < 0.78 {
                                let diag = (fx - fy).abs() < 0.14 || (fx + fy).abs() < 0.14;
                                if diag && fx.abs() < 0.48 { (244, 250, 255, 255) } else { (34, 146, 242, 255) }
                            } else {
                                (0, 0, 0, 0)
                            }
                        }
                        _ => {
                            // Settings slate gear
                            if r2 < 0.76 && r2 > 0.18 {
                                (168, 178, 196, 255)
                            } else if r2 <= 0.18 {
                                (42, 118, 214, 255)
                            } else {
                                (0, 0, 0, 0)
                            }
                        }
                    };
                    let idx = ((y * sz + x) * 4) as usize;
                    px[idx] = b;
                    px[idx + 1] = g;
                    px[idx + 2] = r;
                    px[idx + 3] = a;
                }
            }
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            unsafe {
                rt.CreateBitmap(
                    D2D_SIZE_U { width: sz, height: sz },
                    Some(px.as_ptr() as *const c_void),
                    sz * 4,
                    &props,
                )
                .ok()
            }
        };

        let icons: Vec<Option<ID2D1Bitmap>> = (0..6).map(make_icon_bmp).collect();
        let dump_dir = std::env::var("AUTUMN_LIVE_DOCK_DUMP_DIR").ok();
        let themes = [
            (TaskbarTheme::Os26LiquidGlassDark, "live_1_os26_dark", (8u8, 28u8, 52u8), (28, 78, 118)),
            (TaskbarTheme::Os26LiquidGlassLight, "live_2_os26_light", (94, 156, 218), (186, 218, 246)),
            (TaskbarTheme::MatterTilesDark, "live_3_matter_dark", (232, 74, 184), (176, 118, 238)),
            (TaskbarTheme::MatterTilesLight, "live_4_matter_light", (232, 74, 184), (176, 118, 238)),
            (TaskbarTheme::LiquidGlassClear, "live_5_liquid_clear", (92, 134, 42), (168, 156, 122)),
            (TaskbarTheme::BubblesDark, "live_6_bubbles_dark", (58, 28, 18), (164, 96, 48)),
            (TaskbarTheme::OneUiLightChips, "live_7_oneui_light", (22, 34, 44), (62, 86, 98)),
            (TaskbarTheme::DockLikeDark, "live_8_docklike_dark", (12, 48, 146), (26, 102, 216)),
            (TaskbarTheme::BorderlessGhost, "live_9_borderless_ghost", (92, 64, 38), (52, 88, 42)),
        ];

        let cw = 1120i32;
        let ch = 220i32;
        for &(th, name, c0, c1) in &themes {
            let mut cfg = AppConfig::default();
            cfg.apply_taskbar_theme_preset(th);
            cfg.mac_dock_icon_size = 44;
            cfg.mac_dock_mag_pct = 155;
            cfg.clean_top_bar_enabled = true;
            cfg.clean_top_bar_edge = CleanTopBarEdge::Top;
            let spec = resolve_shelf_spec(&cfg);
            let pal = effective_taskbar_palette(&cfg);

            // Build scenic textured wallpaper + Gaussian-blurred monitor backdrop
            let bw = 560u32;
            let bh = 220u32;
            let mut wp_sharp = vec![0u8; (cw as usize) * (ch as usize) * 4];
            for y in 0..ch as usize {
                let fy = y as f32 / ch as f32;
                for x in 0..cw as usize {
                    let fx = x as f32 / cw as f32;
                    let wave = ((fx * 9.0 + fy * 3.5).sin() * 0.5 + 0.5) * 0.35
                        + ((fx * 23.0 - fy * 11.0).cos() * 0.5 + 0.5) * 0.12;
                    let t = (fx * 0.65 + fy * 0.35 + wave * 0.45).clamp(0.0, 1.0);
                    let r = (c0.0 as f32 * (1.0 - t) + c1.0 as f32 * t).clamp(0.0, 255.0) as u8;
                    let g = (c0.1 as f32 * (1.0 - t) + c1.1 as f32 * t).clamp(0.0, 255.0) as u8;
                    let b = (c0.2 as f32 * (1.0 - t) + c1.2 as f32 * t).clamp(0.0, 255.0) as u8;
                    let i = (y * cw as usize + x) * 4;
                    wp_sharp[i] = b;
                    wp_sharp[i + 1] = g;
                    wp_sharp[i + 2] = r;
                    wp_sharp[i + 3] = 255;
                }
            }
            let mut wp_blur = vec![0u8; (bw * bh * 4) as usize];
            for y in 0..bh as usize {
                for x in 0..bw as usize {
                    let sx = (x * 2).min(cw as usize - 1);
                    let si = (y * cw as usize + sx) * 4;
                    let di = (y * bw as usize + x) * 4;
                    wp_blur[di..di + 4].copy_from_slice(&wp_sharp[si..si + 4]);
                }
            }
            crate::theme::apply_macos_frosted_blur_bgra(&mut wp_blur, bw as usize, bh as usize, 8);
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let blur_bmp = unsafe {
                rt.CreateBitmap(
                    D2D_SIZE_U { width: bw, height: bh },
                    Some(wp_blur.as_ptr() as *const c_void),
                    bw * 4,
                    &props,
                )
                .ok()
            };

            // Pure Mac Dock mode slots (Start + 6 apps | Trash + Studio — Tray & Clock now live in Top Bar!)
            let mut slots = Vec::new();
            slots.push(DockSlotKind::StartLauncher);
            let names = ["Explorer", "Spotify", "Chrome", "WhatsApp", "VS Code", "Settings"];
            for (i, &nm) in names.iter().enumerate() {
                let running = i == 0 || i == 2 || i == 3 || i == 4;
                let wins = if running {
                    vec![WinEntry {
                        hwnd: HWND((0x1000 + i) as *mut c_void),
                        icon_hwnd: HWND((0x1000 + i) as *mut c_void),
                        title: nm.to_string(),
                        exe_path: String::new(),
                        aumid: String::new(),
                        is_iconic: false,
                    }]
                } else {
                    Vec::new()
                };
                slots.push(DockSlotKind::PinnedApp {
                    name: nm.to_string(),
                    path: format!("C:\\Demo\\{}.exe", nm),
                    windows: wins,
                });
            }
            if spec.layout == DockLayoutKind::MultiIslandBar {
                slots.push(DockSlotKind::IslandGap);
            } else {
                slots.push(DockSlotKind::EndDivider);
            }
            slots.push(DockSlotKind::TrashBin { items: 2 });
            slots.push(DockSlotKind::StudioLauncher);
            eng.slots = slots;
            eng.slot_keys = build_unique_slot_keys(&eng.slots);

            // Layout slots with simulated live hover over Chrome (slot 3)
            let mut pane = DockMonitorPane::new(RECT { left: 0, top: 0, right: cw, bottom: ch }, true);
            pane.canvas_rect = RECT { left: 0, top: 0, right: cw, bottom: ch };
            pane.backdrop_bmp = blur_bmp;
            pane.backdrop_size = (bw, bh);
            pane.hover_mix = 1.0;
            pane.hovered_idx = Some(3);
            pane.cursor_axis_norm = 0.36;
            assert!(pane.surface.ensure_size(cw, ch));

            // Prepare paired Top Menu Bar surface & slots
            let top_floating = cfg.resolved_clean_top_bar_floating();
            let top_ch = if top_floating { 46i32 } else { 36i32 };
            pane.top_win_rect = RECT { left: 0, top: 0, right: cw, bottom: top_ch };
            pane.top_bar_local = if top_floating {
                D2D_RECT_F { left: 10.0, top: 5.0, right: cw as f32 - 10.0, bottom: 35.0 }
            } else {
                D2D_RECT_F { left: 0.0, top: 0.0, right: cw as f32, bottom: 30.0 }
            };
            assert!(pane.top_surface.ensure_size(cw, top_ch));
            let top_info = CleanTopBarRenderInfo {
                fg_app_name: "Chrome",
                clock_label: "Thu Nov 26  8:15 PM",
                vol_pct: 74,
                vol_muted: false,
                net_connected: true,
                net_wifi: true,
                net_strength: 92,
                bat_pct: Some(86),
                bat_charging: true,
                bat_saver: false,
                hovered: Some(CleanTopBarItem::ControlCenter),
                pressed: None,
                floating: top_floating,
                at_bottom: false,
            };
            pane.top_slots = layout_clean_top_bar(pane.top_bar_local, &top_info, 1.0);
            let top_ok = unsafe {
                eng.paint_top_bar_surface(&pane, cw, top_ch, &top_info, &cfg, &pal, 1.0, false)
            };
            assert!(top_ok, "Clean Top Bar paint failed for {:?}", th);

            let (_, _, base_sz, shelf_cross, edge_gap, _) = dock_cross_metrics(&cfg, 1.0);
            let gap = match th {
                TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark => 5.5,
                TaskbarTheme::OneUiLightChips | TaskbarTheme::OneUiDarkChips => 6.0,
                TaskbarTheme::BubblesDark | TaskbarTheme::BubblesLight => 7.0,
                _ if th.is_independent_tile_dock() => 6.0,
                _ => 6.5,
            };
            let pad_span = if matches!(th, TaskbarTheme::Os26LiquidGlassLight | TaskbarTheme::Os26LiquidGlassDark) {
                8.0
            } else {
                12.0
            };
            let hover_idx = 3usize;
            let mut widths = Vec::new();
            let mut sizes = Vec::new();
            let mut lifts = Vec::new();
            for (idx, s) in eng.slots.iter().enumerate() {
                let (rw, is_app) = match s {
                    DockSlotKind::EndDivider => (12.0, false),
                    DockSlotKind::IslandGap => (38.0, false),
                    DockSlotKind::UserSpacer { .. } => (base_sz * 0.56, false),
                    DockSlotKind::HiddenTrayChevron => (20.0, false),
                    DockSlotKind::EmojiButton => (28.0, false),
                    DockSlotKind::InputIndicator { .. } => (36.0, false),
                    DockSlotKind::TrayStatusCluster => (82.0, false),
                    DockSlotKind::ClockModule { .. } => (82.0, false),
                    DockSlotKind::TrashBin { .. } | DockSlotKind::StudioLauncher => {
                        (base_sz, spec.layout != DockLayoutKind::IndependentOrbs)
                    }
                    _ => (base_sz, true),
                };
                let scale = if is_app {
                    let d = (idx as f32 - hover_idx as f32).abs();
                    if d < 2.2 {
                        let c = (FRAC_PI_2 * (d / 2.2)).cos();
                        let max_s = match spec.layout {
                            DockLayoutKind::FishEyeShelf => 1.48,
                            DockLayoutKind::IndependentOrbs => 1.32,
                            _ => 1.24,
                        };
                        1.0 + (max_s - 1.0) * c * c
                    } else {
                        1.0
                    }
                } else {
                    1.0
                };
                widths.push(rw * scale);
                sizes.push(if matches!(
                    s,
                    DockSlotKind::HiddenTrayChevron
                        | DockSlotKind::EmojiButton
                        | DockSlotKind::InputIndicator { .. }
                ) {
                    18.0
                } else {
                    base_sz * scale
                });
                lifts.push((scale - 1.0).max(0.0) * base_sz * 0.42);
            }
            let total_w: f32 = pad_span * 2.0
                + widths.iter().sum::<f32>()
                + (widths.len().saturating_sub(1) as f32) * gap;
            let sb = ch as f32 - edge_gap - 6.0;
            let st = sb - shelf_cross;
            let shelf_r = D2D_RECT_F {
                left: (cw as f32 - total_w) * 0.5,
                top: st,
                right: (cw as f32 + total_w) * 0.5,
                bottom: sb,
            };
            let base_cy = (st + sb) * 0.5 - 2.0;
            let slot_cross = (shelf_cross - 10.0).max(base_sz);
            let mut sx = shelf_r.left + pad_span;
            for (idx, s) in eng.slots.iter().enumerate() {
                let w = widths[idx];
                let cy = base_cy - lifts[idx];
                let slot_r = D2D_RECT_F {
                    left: sx,
                    top: cy - slot_cross * 0.5,
                    right: sx + w,
                    bottom: cy + slot_cross * 0.5,
                };
                let (dot_count, is_act) = match s {
                    DockSlotKind::PinnedApp { windows, .. } => (windows.len(), idx == hover_idx),
                    _ => (0, false),
                };
                pane.layout.push(DockLayoutSlot {
                    slot_idx: idx,
                    is_divider: matches!(s, DockSlotKind::EndDivider),
                    is_spacer: matches!(s, DockSlotKind::IslandGap),
                    center_x: sx + w * 0.5,
                    center_y: cy,
                    icon_size: sizes[idx],
                    slot_rect: slot_r,
                    hit_rect: slot_r,
                    label: String::new(),
                    inline_text: String::new(),
                    inline_alpha: 0.0,
                    dot_count,
                    has_windows: dot_count > 0,
                    is_active: is_act,
                    is_flashing: false,
                });
                sx += w + gap;
            }
            if spec.layout == DockLayoutKind::MultiIslandBar {
                let mut lo: Option<f32> = None;
                let mut hi = 0.0f32;
                for it in &pane.layout {
                    if it.is_spacer {
                        if let Some(l) = lo.take() {
                            pane.island_rects_local.push(D2D_RECT_F {
                                left: l - pad_span,
                                top: st,
                                right: hi + pad_span,
                                bottom: sb,
                            });
                        }
                        continue;
                    }
                    lo = Some(lo.map_or(it.slot_rect.left, |p| p.min(it.slot_rect.left)));
                    hi = hi.max(it.slot_rect.right);
                }
                if let Some(l) = lo {
                    pane.island_rects_local.push(D2D_RECT_F {
                        left: l - pad_span,
                        top: st,
                        right: hi + pad_span,
                        bottom: sb,
                    });
                }
            } else if spec.layout != DockLayoutKind::IndependentOrbs {
                pane.island_rects_local.push(shelf_r);
            } else if !cfg.is_clean_top_bar_active() {
                let mut u_lo: Option<f32> = None;
                let mut u_hi = 0.0f32;
                for it in &pane.layout {
                    if matches!(
                        eng.slots[it.slot_idx],
                        DockSlotKind::HiddenTrayChevron
                            | DockSlotKind::EmojiButton
                            | DockSlotKind::TrayStatusCluster
                            | DockSlotKind::InputIndicator { .. }
                            | DockSlotKind::ClockModule { .. }
                            | DockSlotKind::TrashBin { .. }
                            | DockSlotKind::StudioLauncher
                    ) {
                        u_lo = Some(u_lo.map_or(it.slot_rect.left, |p| p.min(it.slot_rect.left)));
                        u_hi = u_hi.max(it.slot_rect.right);
                    }
                }
                if let Some(l) = u_lo {
                    let hc = base_sz * 0.58;
                    pane.unified_tray_rect_local = Some(D2D_RECT_F {
                        left: l - 8.0,
                        top: base_cy - hc,
                        right: u_hi + 8.0,
                        bottom: base_cy + hc,
                    });
                }
            }

            let bitmaps: Vec<Option<ID2D1Bitmap>> = eng
                .slots
                .iter()
                .enumerate()
                .map(|(i, s)| match s {
                    DockSlotKind::PinnedApp { .. } => icons[(i.saturating_sub(1)) % icons.len()].clone(),
                    _ => None,
                })
                .collect();

            let ok = unsafe {
                eng.paint_pane_surface(&pane, cw, ch, shelf_r, &bitmaps, &cfg, &pal, 1.0, false)
            };
            assert!(ok, "Live dock paint failed for {:?}", th);

            if let Some(ref d) = dump_dir {
                let p = std::path::PathBuf::from(d);
                let _ = std::fs::create_dir_all(&p);
                // Composite premultiplied ARGB Top Bar + Pure Bottom Dock over sharp scenic wallpaper!
                let mut out = wp_sharp.clone();
                if !pane.top_surface.hbmp.0.is_null() {
                    let mut top_src = vec![0u8; (cw as usize) * (top_ch as usize) * 4];
                    let mut bi = BITMAPINFO::default();
                    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                    bi.bmiHeader.biWidth = cw;
                    bi.bmiHeader.biHeight = -top_ch;
                    bi.bmiHeader.biPlanes = 1;
                    bi.bmiHeader.biBitCount = 32;
                    bi.bmiHeader.biCompression = BI_RGB.0;
                    unsafe {
                        let _ = windows::Win32::Graphics::Gdi::GetDIBits(
                            pane.top_surface.mem_dc,
                            pane.top_surface.hbmp,
                            0,
                            top_ch as u32,
                            Some(top_src.as_mut_ptr() as *mut c_void),
                            &mut bi,
                            DIB_RGB_COLORS,
                        );
                    }
                    for i in (0..top_src.len()).step_by(4) {
                        let a = top_src[i + 3] as f32 / 255.0;
                        let inv = 1.0 - a;
                        out[i] = (top_src[i] as f32 + out[i] as f32 * inv).clamp(0.0, 255.0) as u8;
                        out[i + 1] = (top_src[i + 1] as f32 + out[i + 1] as f32 * inv).clamp(0.0, 255.0) as u8;
                        out[i + 2] = (top_src[i + 2] as f32 + out[i + 2] as f32 * inv).clamp(0.0, 255.0) as u8;
                        out[i + 3] = 255;
                    }
                }
                if !pane.surface.hbmp.0.is_null() {
                    let mut src = vec![0u8; (cw as usize) * (ch as usize) * 4];
                    let mut bi = BITMAPINFO::default();
                    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                    bi.bmiHeader.biWidth = cw;
                    bi.bmiHeader.biHeight = -ch;
                    bi.bmiHeader.biPlanes = 1;
                    bi.bmiHeader.biBitCount = 32;
                    bi.bmiHeader.biCompression = BI_RGB.0;
                    unsafe {
                        let _ = windows::Win32::Graphics::Gdi::GetDIBits(
                            pane.surface.mem_dc,
                            pane.surface.hbmp,
                            0,
                            ch as u32,
                            Some(src.as_mut_ptr() as *mut c_void),
                            &mut bi,
                            DIB_RGB_COLORS,
                        );
                    }
                    for i in (0..out.len()).step_by(4) {
                        let a = src[i + 3] as f32 / 255.0;
                        let inv = 1.0 - a;
                        out[i] = (src[i] as f32 + out[i] as f32 * inv).clamp(0.0, 255.0) as u8;
                        out[i + 1] = (src[i + 1] as f32 + out[i + 1] as f32 * inv).clamp(0.0, 255.0) as u8;
                        out[i + 2] = (src[i + 2] as f32 + out[i + 2] as f32 * inv).clamp(0.0, 255.0) as u8;
                        out[i + 3] = 255;
                    }
                }
                let row_bytes = (cw as usize) * 4;
                let img_bytes = row_bytes * (ch as usize);
                let file_size = 54 + img_bytes;
                let mut bmp_file = Vec::with_capacity(file_size);
                bmp_file.extend_from_slice(b"BM");
                bmp_file.extend_from_slice(&(file_size as u32).to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&54u32.to_le_bytes());
                bmp_file.extend_from_slice(&40u32.to_le_bytes());
                bmp_file.extend_from_slice(&(cw as i32).to_le_bytes());
                bmp_file.extend_from_slice(&(-(ch as i32)).to_le_bytes());
                bmp_file.extend_from_slice(&1u16.to_le_bytes());
                bmp_file.extend_from_slice(&32u16.to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&(img_bytes as u32).to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&out);
                let _ = std::fs::write(p.join(format!("{}.bmp", name)), &bmp_file);
            }
            pane.top_surface.release();
            pane.surface.release();
        }

        // Also verify & dump macOS Top Bar Sub-UI Popovers (Control Center Dark, Control Center Light, Clock & Calendar)
        let popover_cases = [
            ("popover_control_center_dark", TaskbarTheme::Os26LiquidGlassDark, TopBarPopoverKind::ControlCenter),
            ("popover_control_center_light", TaskbarTheme::Os26LiquidGlassLight, TopBarPopoverKind::ControlCenter),
            ("popover_clock_calendar", TaskbarTheme::LiquidGlassClear, TopBarPopoverKind::ClockCalendar),
        ];
        for (pname, ptheme, pkind) in popover_cases {
            let mut pcfg = AppConfig::default();
            pcfg.apply_taskbar_theme_preset(ptheme);
            pcfg.clean_top_bar_enabled = true;
            let (pw_f, ph_f, _pad) = top_bar_popover_dims(pkind);
            let pw = pw_f.round() as i32;
            let ph = ph_f.round() as i32;
            let layout = layout_top_bar_popover(pkind, 1.0);
            assert!(layout.panel_r.right > layout.panel_r.left);
            let mut surf = DibSurface::new();
            assert!(surf.ensure_size(pw, ph));
            let info = TopBarPopoverInfo {
                kind: pkind,
                wifi_on: true,
                wifi_name: "Home Wi-Fi 6E",
                wifi_signal: 88,
                vol_pct: 68,
                vol_muted: false,
                bat_pct: Some(84),
                bat_charging: true,
                bat_saver: false,
                desktop_only: false,
                bar_at_bottom: false,
                time_big: "9:41 PM",
                date_full: "Thursday, November 26, 2026",
                year: 2026,
                month: 11,
                today: 26,
                is_current_month: true,
                media_title: "Midnight Horizon",
                media_artist: "Ambient Sessions",
                media_playing: true,
                view_month_title: "November 2026",
                hovered: Some(if pkind == TopBarPopoverKind::ControlCenter {
                    TopBarPopoverHit::WifiRow
                } else {
                    TopBarPopoverHit::OpenNotifications
                }),
            };
            let ok = unsafe {
                let Some(ref rt) = eng.dc_rt else {
                    panic!("dc_rt missing");
                };
                let rc = RECT { left: 0, top: 0, right: pw, bottom: ph };
                assert!(rt.BindDC(surf.mem_dc, &rc).is_ok());
                rt.BeginDraw();
                rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
                let _guard = bind_active_dock_backdrop_ex(None, false);
                if let (Ok(br), Some(tf_b), Some(tf_r), Some(tf_l)) = (
                    rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None),
                    eng.tf_top_bold.as_ref().or(eng.tf_tip.as_ref()),
                    eng.tf_top_reg.as_ref().or(eng.tf_tip.as_ref()),
                    eng.tf_left.as_ref().or(eng.tf_tip.as_ref()),
                ) {
                    draw_top_bar_popover(
                        rt,
                        eng.d2d.as_ref(),
                        &br,
                        tf_b,
                        tf_r,
                        tf_l,
                        &layout,
                        &info,
                        &pcfg,
                        1.0,
                    );
                }
                rt.EndDraw(None, None).is_ok()
            };
            assert!(ok, "Popover paint failed for {}", pname);

            if let Some(ref d) = dump_dir {
                let p = std::path::PathBuf::from(d);
                let _ = std::fs::create_dir_all(&p);
                let mut src = vec![0u8; (pw as usize) * (ph as usize) * 4];
                let mut bi = BITMAPINFO::default();
                bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                bi.bmiHeader.biWidth = pw;
                bi.bmiHeader.biHeight = -ph;
                bi.bmiHeader.biPlanes = 1;
                bi.bmiHeader.biBitCount = 32;
                bi.bmiHeader.biCompression = BI_RGB.0;
                unsafe {
                    let _ = windows::Win32::Graphics::Gdi::GetDIBits(
                        surf.mem_dc,
                        surf.hbmp,
                        0,
                        ph as u32,
                        Some(src.as_mut_ptr() as *mut c_void),
                        &mut bi,
                        DIB_RGB_COLORS,
                    );
                }
                // Composite over colorful scenic wallpaper crop so glass frosting is clearly visible
                let mut out = vec![0u8; (pw as usize) * (ph as usize) * 4];
                for y in 0..(ph as usize) {
                    for x in 0..(pw as usize) {
                        let fx = x as f32 / (pw.max(1) as f32);
                        let fy = y as f32 / (ph.max(1) as f32);
                        let bg_r = (32.0 + fx * 64.0 + (1.0 - fy) * 58.0 + ((fx * 8.0).sin() * 26.0))
                            .clamp(12.0, 235.0);
                        let bg_g = (68.0 + (1.0 - fx) * 78.0 + fy * 44.0 + ((fy * 6.0).cos() * 24.0))
                            .clamp(18.0, 240.0);
                        let bg_b = (128.0 + fx * 86.0 + (1.0 - fy) * 42.0).clamp(32.0, 248.0);
                        let idx = (y * (pw as usize) + x) * 4;
                        let a = src[idx + 3] as f32 / 255.0;
                        let inv = 1.0 - a;
                        out[idx] = (src[idx] as f32 + bg_b * inv).clamp(0.0, 255.0) as u8;
                        out[idx + 1] = (src[idx + 1] as f32 + bg_g * inv).clamp(0.0, 255.0) as u8;
                        out[idx + 2] = (src[idx + 2] as f32 + bg_r * inv).clamp(0.0, 255.0) as u8;
                        out[idx + 3] = 255;
                    }
                }
                let img_bytes = (pw as usize) * (ph as usize) * 4;
                let file_size = 54 + img_bytes;
                let mut bmp_file = Vec::with_capacity(file_size);
                bmp_file.extend_from_slice(b"BM");
                bmp_file.extend_from_slice(&(file_size as u32).to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&54u32.to_le_bytes());
                bmp_file.extend_from_slice(&40u32.to_le_bytes());
                bmp_file.extend_from_slice(&pw.to_le_bytes());
                bmp_file.extend_from_slice(&(-ph).to_le_bytes());
                bmp_file.extend_from_slice(&1u16.to_le_bytes());
                bmp_file.extend_from_slice(&32u16.to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&(img_bytes as u32).to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&0u32.to_le_bytes());
                bmp_file.extend_from_slice(&out);
                let _ = std::fs::write(p.join(format!("{}.bmp", pname)), &bmp_file);
            }
            surf.release();
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn clean_top_bar_config_pure_dock_and_smart_edge_swap() {
        let mut cfg = AppConfig::default();
        assert!(cfg.clean_top_bar_enabled, "Clean Top Bar must default ON");
        assert_eq!(cfg.clean_top_bar_edge, CleanTopBarEdge::Top, "Clean Top Bar must default Top");
        assert_eq!(cfg.clean_top_bar_style, CleanTopBarStyle::Auto);

        // Must stay OFF for non-Clean & Minimal themes
        cfg.apply_taskbar_theme_preset(TaskbarTheme::CupertinoDock);
        assert!(!cfg.is_clean_top_bar_active());
        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
        assert!(!cfg.is_clean_top_bar_active());

        // Must be active for all 20 Clean & Minimal themes
        for &th in &TaskbarTheme::CLEAN_MINIMAL_FOLDER {
            cfg.apply_taskbar_theme_preset(th);
            assert!(
                cfg.is_clean_top_bar_active(),
                "Clean Top Bar must be active for {:?}",
                th
            );
        }

        // Smart edge swap prevents Top Bar & Bottom Dock colliding on same horizontal edge
        cfg.apply_taskbar_theme_preset(TaskbarTheme::Os26LiquidGlassDark);
        cfg.mac_dock_edge = MacDockEdge::Bottom;
        cfg.set_clean_top_bar_edge(CleanTopBarEdge::Bottom);
        assert_eq!(cfg.clean_top_bar_edge, CleanTopBarEdge::Bottom);
        assert_eq!(cfg.mac_dock_edge, MacDockEdge::Top);

        cfg.set_mac_dock_edge_smart(MacDockEdge::Bottom);
        assert_eq!(cfg.mac_dock_edge, MacDockEdge::Bottom);
        assert_eq!(cfg.clean_top_bar_edge, CleanTopBarEdge::Top);

        // Left/Right dock keeps Top Bar edge untouched
        cfg.set_mac_dock_edge_smart(MacDockEdge::Left);
        assert_eq!(cfg.mac_dock_edge, MacDockEdge::Left);
        assert_eq!(cfg.clean_top_bar_edge, CleanTopBarEdge::Top);

        // 3-State Bar / Top Bar verification:
        // State 2: Bar ON + Top Bar ON -> pure bottom dock (NO ^, NO tray, NO clock)
        cfg.mac_dock_edge = MacDockEdge::Bottom;
        cfg.dock_bar_enabled = true;
        cfg.clean_top_bar_enabled = true;
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        eng.rebuild_slots(&cfg);
        assert!(
            !eng.slots.iter().any(|s| matches!(
                s,
                DockSlotKind::HiddenTrayChevron
                    | DockSlotKind::ClockModule { .. }
                    | DockSlotKind::TrayStatusCluster
            )),
            "Bar ON + Top Bar ON must move ^, clock & tray to Top Bar"
        );

        // State 3: Bar ON + Top Bar OFF -> clean bottom dock moving ONLY ^ Show Hidden Icons
        cfg.clean_top_bar_enabled = false;
        eng.rebuild_slots(&cfg);
        assert!(
            eng.slots
                .iter()
                .any(|s| matches!(s, DockSlotKind::HiddenTrayChevron)),
            "Bar ON + Top Bar OFF must move Show Hidden Icons (^) onto bottom dock"
        );
        assert!(
            !eng.slots.iter().any(|s| matches!(
                s,
                DockSlotKind::ClockModule { .. } | DockSlotKind::TrayStatusCluster
            )),
            "Bar ON + Top Bar OFF must NOT move clock or tray cluster back onto bottom dock"
        );

        // State 1: Bar OFF -> full all-in-one bottom dock (^ + tray + clock)
        cfg.dock_bar_enabled = false;
        eng.rebuild_slots(&cfg);
        assert!(
            eng.slots
                .iter()
                .any(|s| matches!(s, DockSlotKind::HiddenTrayChevron)),
            "Bar OFF must show HiddenTrayChevron on bottom dock"
        );
        assert!(
            eng.slots
                .iter()
                .any(|s| matches!(s, DockSlotKind::ClockModule { .. })),
            "Bar OFF must show Clock on bottom dock"
        );
        assert!(
            eng.slots
                .iter()
                .any(|s| matches!(s, DockSlotKind::TrayStatusCluster)),
            "Bar OFF must show Tray status on bottom dock"
        );

        // Config round-trip persistence (including dock_bar_enabled & Desktop Only mode)
        assert!(!cfg.clean_top_bar_desktop_only, "Desktop Only must default OFF");
        cfg.dock_bar_enabled = true;
        cfg.clean_top_bar_enabled = false;
        cfg.clean_top_bar_edge = CleanTopBarEdge::Bottom;
        cfg.clean_top_bar_style = CleanTopBarStyle::Floating;
        cfg.clean_top_bar_desktop_only = true;
        let saved = crate::config::serialize_config_ini(&cfg);
        let loaded = crate::config::parse_config_ini(&saved).expect("config ini must parse");
        assert!(loaded.dock_bar_enabled);
        assert!(!loaded.clean_top_bar_enabled);
        assert_eq!(loaded.clean_top_bar_edge, CleanTopBarEdge::Bottom);
        assert_eq!(loaded.clean_top_bar_style, CleanTopBarStyle::Floating);
        assert!(loaded.clean_top_bar_desktop_only);

        // Acrylic pill bounds MUST strictly match visible glass islands (never canvas headroom above dock)
        let mut p = DockMonitorPane::new(RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, true);
        p.canvas_rect = RECT { left: 500, top: 930, right: 1420, bottom: 1080 };
        p.island_rects_screen = vec![
            RECT { left: 600, top: 1010, right: 1200, bottom: 1072 },
            RECT { left: 1220, top: 1010, right: 1320, bottom: 1072 },
        ];
        let mut acrylic_cfg = AppConfig::default();
        acrylic_cfg.apply_taskbar_theme_preset(TaskbarTheme::LiquidGlassClear);
        let pills = collect_dock_acrylic_pills(&p, &acrylic_cfg, 1.0);
        assert_eq!(pills.len(), 2);
        for (pill, island) in pills.iter().zip(p.island_rects_screen.iter()) {
            assert!(
                pill.screen_rect.top >= island.top && pill.screen_rect.bottom <= island.bottom,
                "Acrylic pill must NEVER extend above dock shelf (would block clicks above dock!)"
            );
            assert!(pill.screen_rect.left >= island.left && pill.screen_rect.right <= island.right);
        }

        // Control Center & Clock Calendar popovers must expose valid non-overlapping hit targets
        let cc_lay = layout_top_bar_popover(TopBarPopoverKind::ControlCenter, 1.0);
        assert!(cc_lay.vol_track_r.right > cc_lay.vol_track_r.left);
        assert!(cc_lay.hits.iter().any(|(h, _)| *h == TopBarPopoverHit::ToggleDesktopOnly));
        assert!(cc_lay.hits.iter().any(|(h, _)| *h == TopBarPopoverHit::VolumeTrack));
        let wifi_pt = cc_lay
            .hits
            .iter()
            .find(|(h, _)| *h == TopBarPopoverHit::WifiRow)
            .map(|(_, r)| ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5))
            .expect("WifiRow hit rect");
        let bt_pt = cc_lay
            .hits
            .iter()
            .find(|(h, _)| *h == TopBarPopoverHit::BluetoothRow)
            .map(|(_, r)| ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5))
            .expect("BluetoothRow hit rect");
        let clk_lay = layout_top_bar_popover(TopBarPopoverKind::ClockCalendar, 1.0);
        assert!(clk_lay.hits.iter().any(|(h, _)| *h == TopBarPopoverHit::OpenNotifications));

        // Verify WifiRow & BluetoothRow route to Quick Settings flyouts (not full Settings)
        unsafe extern "system" fn test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
        ) -> LRESULT {
            unsafe { windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wp, lp) }
        }
        let hmod: HINSTANCE = unsafe {
            windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .map(|m| HINSTANCE(m.0))
                .unwrap_or_default()
        };
        register_mac_dock_class(hmod, test_wnd_proc);
        let mut fake_pop_cfg = AppConfig::default();
        fake_pop_cfg.apply_taskbar_theme_preset(TaskbarTheme::Os26LiquidGlassDark);
        let mut pop_eng = MacDockEngine::new(hmod);
        assert!(pop_eng.top_popover.ensure_window(hmod));
        pop_eng.top_popover.kind = TopBarPopoverKind::ControlCenter;
        pop_eng.top_popover.layout = cc_lay;
        pop_eng.top_popover.visible = true;
        let pop_hw = pop_eng.top_popover.hwnd;
        assert_eq!(
            pop_eng.handle_lbutton_up(pop_hw, wifi_pt.0, wifi_pt.1, &mut fake_pop_cfg),
            MacDockAction::OpenWifiFlyout
        );
        pop_eng.top_popover.visible = true;
        assert_eq!(
            pop_eng.handle_lbutton_up(pop_hw, bt_pt.0, bt_pt.1, &mut fake_pop_cfg),
            MacDockAction::OpenBluetoothFlyout
        );
        pop_eng.disable();

        // Multi-edge work area reserve preserves BOTH Top Bar and Bottom Dock simultaneously
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let r_top = crate::taskbar_hide::TaskbarHider::apply_edge_reserve(
            mon,
            crate::taskbar_hide::TaskbarEdge::Top,
            30,
        );
        let r_both = crate::taskbar_hide::TaskbarHider::apply_edge_reserve(
            r_top,
            crate::taskbar_hide::TaskbarEdge::Bottom,
            68,
        );
        assert_eq!(r_both, RECT { left: 0, top: 30, right: 1920, bottom: 1012 });
    }

    #[test]
    fn tray_chevron_locale_independent_scoring_and_exclusions() {
        // Tier 1 (100): Locale-independent AutomationId / XAML ClassName / classic ID 1502
        assert_eq!(
            score_tray_chevron_candidate("", "SystemTray.ChevronIconView", "", true, false),
            100
        );
        assert_eq!(
            score_tray_chevron_candidate("ShowHiddenIcons", "Button", "", true, false),
            100
        );
        assert_eq!(
            score_tray_chevron_candidate("OverflowButton", "ToggleButton", "", true, false),
            100
        );
        assert_eq!(
            score_tray_chevron_candidate("1502", "Button", "Неизвестно", false, true),
            100
        );

        // Tier 2 (80): Non-English localized names (DE / FR / ES / RU / JA / KO / ZH)
        for localized in [
            "Show hidden icons",
            "Ausgeblendete Symbole einblenden",
            "Afficher les icônes cachées",
            "Mostrar iconos ocultos",
            "Отображать скрытые значки",
            "隠れているインジケーターを表示します",
            "숨겨진 아이콘 표시",
            "显示隐藏的图标",
            "顯示隱藏的圖示",
        ] {
            assert_eq!(
                score_tray_chevron_candidate("SystemTrayIcon", "Button", localized, true, false),
                80,
                "Expected localized hint match for `{}`",
                localized
            );
        }

        // Tier 3 (60): Locale-independent Win11 XAML ToggleButton with unknown-language Name
        assert_eq!(
            score_tray_chevron_candidate("SystemTrayIcon", "Button", "Εμφάνιση εικονιδίων", true, false),
            60
        );
        // Ordinary pinned tray icon (Invoke-only, no TogglePattern) must NOT match Tier 3
        assert_eq!(
            score_tray_chevron_candidate("SystemTrayIcon", "Button", "OneDrive", false, false),
            0
        );

        // Tier 4 (40): Win10 / ExplorerPatcher / StartAllBack classic TrayNotifyWnd Button
        assert_eq!(
            score_tray_chevron_candidate("", "Button", "Εικονίδια", false, true),
            40
        );
        // Same generic Button outside TrayNotifyWnd must NOT match
        assert_eq!(
            score_tray_chevron_candidate("", "Button", "Εικονίδια", false, false),
            0
        );

        // Known non-chevron buttons must always score 0
        for (aid, cls, name) in [
            ("ClockButton", "SystemTray.OmniButton", "12:00 PM"),
            ("ControlCenterButton", "SystemTray.OmniButton", "Network, Volume, Battery"),
            ("NotificationCenterButton", "Button", "Notifications"),
            ("InputIndicatorButton", "Button", "ENG"),
            ("ShowDesktopButton", "TrayShowDesktopButtonWClass", "Show desktop"),
            ("StartButton", "ToggleButton", "Start"),
        ] {
            assert_eq!(
                score_tray_chevron_candidate(aid, cls, name, true, true),
                0,
                "Non-chevron button `{}` must be excluded",
                aid
            );
        }

        // Explorer tray class guard for Win+B -> Enter fallback
        assert!(is_explorer_tray_class("Shell_TrayWnd"));
        assert!(is_explorer_tray_class("TrayNotifyWnd"));
        assert!(is_explorer_tray_class("TopLevelWindowForOverflowXamlIsland"));
        assert!(is_explorer_tray_class("NotifyIconOverflowWindow"));
        assert!(is_explorer_tray_class("Windows.UI.Core.CoreWindow"));
        assert!(!is_explorer_tray_class("Notepad"));
        assert!(!is_explorer_tray_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn tray_overflow_fallback_queue_roundtrip_and_ui_thread_marshal() {
        assert_eq!(WM_APP_TRAY_OVERFLOW_FALLBACK, WM_APP + 33);
        // Drain any leftover state
        let _ = take_pending_tray_overflow_fallback();

        let req = TrayOverflowFallbackReq {
            dock_hwnd: 0x1234,
            anchor_rect: RECT {
                left: 100,
                top: 980,
                right: 126,
                bottom: 1020,
            },
            edge: MacDockEdge::Bottom,
        };
        store_tray_overflow_fallback(req);
        assert_eq!(take_pending_tray_overflow_fallback(), Some(req));
        // Consumed on first take so a duplicate message never pops twice
        assert_eq!(take_pending_tray_overflow_fallback(), None);

        // Null HWNDs safely refuse to enqueue/post without calling cross-thread TrackPopupMenu
        let posted = unsafe {
            enqueue_tray_overflow_fallback(
                HWND::default(),
                HWND::default(),
                req.anchor_rect,
                MacDockEdge::Bottom,
            )
        };
        assert!(!posted);
        assert_eq!(take_pending_tray_overflow_fallback(), None);
    }

    #[test]
    fn clean_minimal_bottom_dock_keeps_reachable_hidden_tray_chevron_when_top_bar_off() {
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        for &th in &TaskbarTheme::CLEAN_MINIMAL_FOLDER {
            let mut cfg = AppConfig::default();
            cfg.apply_taskbar_theme_preset(th);
            cfg.mac_dock_edge = MacDockEdge::Bottom;

            // With Top Bar ON (Pure Mac Dock mode), chevron lives in Top Bar instead of bottom dock
            cfg.clean_top_bar_enabled = true;
            eng.rebuild_slots(&cfg);
            assert!(
                !eng.slots
                    .iter()
                    .any(|s| matches!(s, DockSlotKind::HiddenTrayChevron)),
                "Pure Mac bottom dock for {:?} should defer chevron to Top Bar when Top Bar is ON",
                th
            );

            // With Top Bar OFF, bottom dock MUST include HiddenTrayChevron
            cfg.clean_top_bar_enabled = false;
            eng.rebuild_slots(&cfg);
            assert!(
                eng.slots
                    .iter()
                    .any(|s| matches!(s, DockSlotKind::HiddenTrayChevron)),
                "Clean & Minimal bottom dock for {:?} must include HiddenTrayChevron when Top Bar is OFF",
                th
            );

            // Even if audio/net/battery/emoji/input tray elements are hidden while the dock stays active,
            // HiddenTrayChevron MUST stay reachable on Clean & Minimal bottom docks
            cfg.w_tray.show_audio = false;
            cfg.w_tray.show_net = false;
            cfg.w_tray.show_battery = false;
            cfg.w_tray.show_emoji = false;
            cfg.w_tray.show_input = false;
            assert!(cfg.w_tray.is_all_elements_off());
            assert!(!cfg.is_dock_all_elements_off());
            eng.rebuild_slots(&cfg);
            assert!(
                eng.slots
                    .iter()
                    .any(|s| matches!(s, DockSlotKind::HiddenTrayChevron)),
                "Clean & Minimal bottom dock for {:?} must keep HiddenTrayChevron reachable even when tray meters are hidden",
                th
            );

            // When ALL dock elements are toggled OFF, zero chevron should be emitted
            cfg.w_shelf.show_plate = false;
            cfg.w_shelf.show_rim = false;
            cfg.w_shelf.show_art = false;
            cfg.w_apps.show_icons = false;
            cfg.w_apps.show_cards = false;
            cfg.w_apps.show_indicators = false;
            cfg.w_apps.show_separators = false;
            cfg.w_clock.show_time = false;
            cfg.w_clock.show_date = false;
            cfg.w_hud.show_telemetry = false;
            cfg.w_hud.show_active_app = false;
            cfg.w_util.show_start = false;
            cfg.w_util.show_search = false;
            cfg.w_util.show_taskview = false;
            cfg.w_util.show_trash = false;
            cfg.w_util.show_studio = false;
            assert!(cfg.is_dock_all_elements_off());
            eng.rebuild_slots(&cfg);
            assert!(
                !eng.slots
                    .iter()
                    .any(|s| matches!(s, DockSlotKind::HiddenTrayChevron)),
                "Clean & Minimal dock for {:?} must emit zero chevron when all dock elements are OFF",
                th
            );
        }
    }

    #[test]
    fn fallback_enum_windows_sync_extends_to_30s_with_hooks() {
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        eng.shell_hook_msg = 0xC123;
        eng.set_win_event_hooks_active(false);
        assert_eq!(eng.fallback_full_sync_interval(), Duration::from_secs(4));

        eng.set_win_event_hooks_active(true);
        assert_eq!(eng.fallback_full_sync_interval(), Duration::from_secs(30));

        // If SHELLHOOK registration failed, stay on 4s safety interval even if WinEvent is active
        eng.shell_hook_msg = 0;
        assert_eq!(eng.fallback_full_sync_interval(), Duration::from_secs(4));

        // Eco effective FPS throttles ambient dock timer cadence cleanly
        assert!(
            compute_dock_timer_ms(false, false, false, true, 18)
                >= compute_dock_timer_ms(false, false, false, true, 60)
        );
        assert!(compute_dock_timer_ms(false, false, false, true, 18) >= 50);
    }

    #[test]
    fn dock_48px_macos_max_icons_sliders_card_opacity_and_no_clip_clock() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.mac_dock_icon_size, 36, "Default startup dock icon size must be medium 36 px");
        assert_eq!(cfg.w_apps.card_opacity_pct, 100);
        cfg.apply_taskbar_theme_preset(TaskbarTheme::Os26LiquidGlassLight);
        cfg.mac_dock_icon_size = 48;
        cfg.mac_dock_mag_pct = 155;
        cfg.w_apps.label_font_size_px = 18;

        // Oversized legacy values clamp strictly to 96px max in dock_cross_metrics (and 96px itself renders full 96px!)
        let mut over_cfg = cfg.clone();
        over_cfg.mac_dock_icon_size = 96;
        let (_, _, base_96, _, _, _) = dock_cross_metrics(&over_cfg, 1.0);
        assert!((base_96 - 96.0).abs() < 0.01);
        over_cfg.mac_dock_icon_size = 140;
        let (_, _, over_base, _, _, _) = dock_cross_metrics(&over_cfg, 1.0);
        assert!((over_base - 96.0).abs() < 0.01);

        let (spec, is_vert, base_sz, shelf_cross, edge_gap, _wing) = dock_cross_metrics(&cfg, 1.0);
        assert!(!is_vert);
        assert!((base_sz - 48.0).abs() < 0.01);
        assert!(
            shelf_cross >= base_sz + 8.0 && shelf_cross <= 64.0,
            "OS26 48px shelf_cross must match tight sleek proportions: {}",
            shelf_cross
        );
        // Padding & edge-offset sliders tighten shelf_cross & edge_gap smoothly down to 0 px!
        let mut tight_cfg = cfg.clone();
        tight_cfg.w_shelf.frame_pad_px = 0;
        tight_cfg.w_shelf.edge_margin_px = 0;
        let (_, _, _, tight_cross, tight_gap, _) = dock_cross_metrics(&tight_cfg, 1.0);
        assert!(tight_cross < shelf_cross, "frame_pad_px=0 must reduce dock pill frame padding");
        assert!(tight_gap.abs() < 0.01, "edge_margin_px=0 must pull floating dock flush to screen edge");
        assert!(edge_gap >= 0.0);

        // Magnification slider: 100..=102% turns magnification OFF (1.0) on ALL themes; 116% and 155% scale smoothly even at 48px on 720p/1080p!
        let mut off_cfg = cfg.clone();
        off_cfg.mac_dock_mag_pct = 100;
        assert!((dock_safe_max_scale(&off_cfg, &spec, base_sz, 1080.0, 1.0) - 1.0).abs() < 0.001);
        let mut mid_cfg = cfg.clone();
        mid_cfg.mac_dock_mag_pct = 116;
        let mag_116 = dock_safe_max_scale(&mid_cfg, &spec, base_sz, 800.0, 1.0);
        let mag_155 = dock_safe_max_scale(&cfg, &spec, base_sz, 800.0, 1.0);
        assert!((mag_116 - 1.16).abs() < 0.01, "Expected 1.16x at 116%, got {}", mag_116);
        assert!(mag_155 > 1.50, "Expected ~1.55x at 155% even on 800px laptop height, got {}", mag_155);

        // MultiIslandBar & IndependentOrbs also respond to magnification slider smoothly (and turn OFF at 100%)
        let mut isl_cfg = cfg.clone();
        isl_cfg.apply_taskbar_theme_preset(TaskbarTheme::LiquidGlassClear);
        let isl_spec = resolve_shelf_spec(&isl_cfg);
        isl_cfg.mac_dock_mag_pct = 100;
        assert!((dock_safe_max_scale(&isl_cfg, &isl_spec, 36.0, 1080.0, 1.0) - 1.0).abs() < 0.001);
        isl_cfg.mac_dock_mag_pct = 160;
        assert!(dock_safe_max_scale(&isl_cfg, &isl_spec, 36.0, 1080.0, 1.0) > 1.40);

        // Independent Icon Box / Card Opacity thread-local binding (0% transparent .. 100% opaque)
        assert!((crate::dock_themes::active_dock_card_alpha() - 1.0).abs() < 0.001);
        {
            let _g0 = bind_active_dock_backdrop_full(None, false, 128, 0);
            assert!(crate::dock_themes::active_dock_card_alpha() <= 0.001);
        }
        assert!((crate::dock_themes::active_dock_card_alpha() - 1.0).abs() < 0.001);
        {
            let _g40 = bind_active_dock_backdrop_full(None, false, 128, 40);
            assert!((crate::dock_themes::active_dock_card_alpha() - 0.40).abs() < 0.001);
        }

        // Dock Glass Opacity scaling: exact preset at default, near-transparent at 0, rich frost at 255
        let preset_tint = TaskbarTheme::Os26LiquidGlassLight.preview_preset().2;
        let a_def = crate::dock_themes::scale_dock_theme_alpha(
            TaskbarTheme::Os26LiquidGlassLight,
            0.32,
            preset_tint,
            0.04,
            0.96,
        );
        let a_zero = crate::dock_themes::scale_dock_theme_alpha(
            TaskbarTheme::Os26LiquidGlassLight,
            0.32,
            0,
            0.04,
            0.96,
        );
        let a_full = crate::dock_themes::scale_dock_theme_alpha(
            TaskbarTheme::Os26LiquidGlassLight,
            0.32,
            255,
            0.04,
            0.96,
        );
        assert!((a_def - 0.32).abs() < 0.001);
        assert!((a_zero - 0.04).abs() < 0.001);
        assert!((a_full - 0.96).abs() < 0.001);
        let abgr_lo = crate::dock_themes::clean_acrylic_tint_abgr_with_alpha(
            TaskbarTheme::Os26LiquidGlassLight,
            false,
            0,
        );
        let abgr_hi = crate::dock_themes::clean_acrylic_tint_abgr_with_alpha(
            TaskbarTheme::Os26LiquidGlassLight,
            false,
            255,
        );
        assert!((abgr_lo >> 24) < (abgr_hi >> 24));

        // New continuous macOS shelf opacity ramp (`clean_acrylic_tint_abgr_for_cfg`):
        // starts crystal-clear at 21% (zero milky wash) and ramps monotonically to 100%,
        // and dynamically shifts RGB when Match Wallpaper is active.
        let mut shelf_cfg = AppConfig::default();
        shelf_cfg.apply_taskbar_theme_preset(TaskbarTheme::Os26LiquidGlassLight);
        let a21 = clean_acrylic_tint_abgr_for_cfg(&shelf_cfg, false, shelf_cfg.tint_alpha, 21) >> 24;
        let a50 = clean_acrylic_tint_abgr_for_cfg(&shelf_cfg, false, shelf_cfg.tint_alpha, 50) >> 24;
        let a75 = clean_acrylic_tint_abgr_for_cfg(&shelf_cfg, false, shelf_cfg.tint_alpha, 75) >> 24;
        let a100 = clean_acrylic_tint_abgr_for_cfg(&shelf_cfg, false, shelf_cfg.tint_alpha, 100) >> 24;
        assert!(a21 <= 3, "21% crystal blur must start near alpha=1 (got {})", a21);
        assert!(a21 < a50 && a50 < a75 && a75 < a100, "Shelf DWM frost must ramp monotonically: {} < {} < {} < {}", a21, a50, a75, a100);
        // Non-compounding resolve_shelf_spec: changing w_shelf.glass_alpha_pct must not alter spec.bg_alpha_bias
        shelf_cfg.w_shelf.glass_alpha_pct = 100;
        let bias_100 = resolve_shelf_spec(&shelf_cfg).bg_alpha_bias;
        shelf_cfg.w_shelf.glass_alpha_pct = 25;
        let bias_25 = resolve_shelf_spec(&shelf_cfg).bg_alpha_bias;
        assert!((bias_100 - bias_25).abs() < 0.0001, "resolve_shelf_spec must not double-multiply glass_alpha_pct");

        // SingleLinePill clock gives generous width in both 12h and 24h modes so date never clips!
        let mut clk_cfg = AppConfig::default();
        clk_cfg.w_clock.engine = DockClockEngine::SingleLinePill;
        clk_cfg.set_clock_24h(false);
        assert!((dock_clock_slot_span(&clk_cfg, 1.0) - 152.0).abs() < 0.01);
        clk_cfg.set_clock_24h(true);
        assert!((dock_clock_slot_span(&clk_cfg, 1.0) - 134.0).abs() < 0.01);

        // Wide-app-first overflow compression shrinks labeled open-app pills before touching Clock or Tray!
        let mut ov_slots = vec![DockSlotKind::StartLauncher];
        let mut ov_widths = vec![36.0f32];
        for i in 0..8 {
            ov_slots.push(DockSlotKind::RunningApp {
                key: format!("app_{}", i),
                name: format!("App {}", i),
                exe_path: format!(r"C:\Apps\a{}.exe", i),
                windows: Vec::new(),
            });
            ov_widths.push(164.0);
        }
        ov_slots.push(DockSlotKind::TrayStatusCluster);
        ov_widths.push(110.0);
        ov_slots.push(DockSlotKind::ClockModule {
            time_str: "2:51 AM".into(),
            date_str: "Sat 11/28".into(),
            hour24: 2,
            minute: 51,
            second: 0,
        });
        ov_widths.push(152.0);
        let raw_span: f32 = ov_widths.iter().sum();
        assert!(raw_span > 1280.0);
        let new_span = compress_wide_app_slots_for_span(&ov_slots, &mut ov_widths, 36.0, raw_span, 1280.0);
        assert!((new_span - 1280.0).abs() < 0.5, "Overflow must fit cleanly inside 1280px: {}", new_span);
        assert!((ov_widths[ov_widths.len() - 1] - 152.0).abs() < 0.01, "ClockModule must keep full 152px width!");
        assert!((ov_widths[ov_widths.len() - 2] - 110.0).abs() < 0.01, "TrayStatusCluster must keep full 110px width!");
        assert!(ov_widths[1] < 164.0 && ov_widths[1] >= 36.0, "Wide app pills must absorb overflow cleanly");

        // Bar OFF disables Top Bar automatically; turning Bar back ON restores it; double-click debounce works
        cfg.dock_bar_enabled = false;
        cfg.clean_top_bar_enabled = true;
        assert!(!cfg.is_dock_bar_on());
        assert!(!cfg.is_clean_top_bar_active());
        cfg.dock_bar_enabled = true;
        assert!(cfg.is_dock_bar_on());
        assert!(cfg.is_clean_top_bar_active());
        assert!(should_accept_tray_overflow_click(1_000, 0));
        assert!(!should_accept_tray_overflow_click(1_200, 1_000), "Double-click within 450ms must debounce");
        assert!(should_accept_tray_overflow_click(1_500, 1_000), "Click after 450ms must be accepted");

        // Dynamic inline window pill width & truncation + DPI-aware tf_tip & tf_left font sizes
        let (pw10, tc10, sc10) = dock_inline_label_metrics(10, 1.0);
        let (pw18, tc18, sc18) = dock_inline_label_metrics(18, 1.0);
        let (pw20, tc20, sc20) = dock_inline_label_metrics(20, 1.0);
        assert!((pw10 - 136.0).abs() < 0.01 && tc10 == 14 && sc10 == 12);
        assert!(pw18 > 195.0 && pw18 < 220.0 && tc18 >= 24 && sc18 >= 19);
        assert!((pw20 - 220.0).abs() < 0.01 && tc20 == 28 && sc20 == 22);

        // Context menu command handler toggles Top Bar and sets quick Icon Size preset (48 px)
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.ensure_label_text_format(&cfg, 1.5);
        assert_eq!(eng.tf_left_key, (18, 150));
        let tip_fs = unsafe { eng.tf_tip.as_ref().unwrap().GetFontSize() };
        let left_fs = unsafe { eng.tf_left.as_ref().unwrap().GetFontSize() };
        assert!((tip_fs - 27.0).abs() < 0.1 && (left_fs - 27.0).abs() < 0.1);

        assert!(cfg.clean_top_bar_enabled);
        let act_tb = eng.handle_widget_menu_cmd(IDM_CLEAN_TOPBAR_TOGGLE, &mut cfg);
        assert!(matches!(act_tb, Some(MacDockAction::ConfigUpdated)));
        assert!(!cfg.clean_top_bar_enabled);
        let idx_48 = DOCK_ICON_SIZE_PRESETS
            .iter()
            .position(|&p| p == 48)
            .expect("48px macOS max preset must exist");
        cfg.mac_dock_icon_size = 36;
        let act_sz = eng.handle_widget_menu_cmd(IDM_DOCK_ICON_SIZE_BASE + idx_48, &mut cfg);
        assert!(matches!(act_sz, Some(MacDockAction::ConfigUpdated)));
        assert_eq!(cfg.mac_dock_icon_size, 48);
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn dock_32_pin_drop_insert_drag_reorder_and_uwp_aumid_name() {
        assert!(is_pinnable_drop_path(r"C:\Tools\code.exe"));
        assert!(is_pinnable_drop_path(r"C:\Users\Demo\Desktop\Slack.lnk"));
        assert!(is_pinnable_drop_path(
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        ));
        assert!(!is_pinnable_drop_path(r"C:\Users\Demo\Documents\readme.txt"));
        assert_eq!(
            derive_dropped_pin_name(r"C:\Windows\notepad.exe"),
            "Notepad"
        );
        assert_eq!(
            derive_dropped_pin_name(
                r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
            ),
            "WindowsCalculator"
        );

        let mut cfg = AppConfig::default();
        cfg.mac_dock_pinned = vec![
            AppShortcut {
                name: "First".into(),
                path: r"C:\Apps\first.exe".into(),
                offset_x: 0,
                offset_y: 0,
            },
            AppShortcut {
                name: "Third".into(),
                path: r"C:\Apps\third.exe".into(),
                offset_x: 0,
                offset_y: 0,
            },
        ];

        // Drop insert at index 1 places Second between First and Third, ignores duplicate First
        let inserted = pin_dropped_items_at(
            &mut cfg,
            &[
                ("Second".into(), r"C:\Apps\second.exe".into()),
                ("First".into(), r"c:\apps\first.exe".into()),
                (
                    "".into(),
                    r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into(),
                ),
            ],
            1,
        );
        assert!(inserted);
        assert_eq!(cfg.mac_dock_pinned.len(), 4);
        assert_eq!(cfg.mac_dock_pinned[0].name, "First");
        assert_eq!(cfg.mac_dock_pinned[1].name, "Second");
        assert_eq!(cfg.mac_dock_pinned[2].name, "WindowsTerminal");
        assert_eq!(cfg.mac_dock_pinned[3].name, "Third");

        // Drag-to-reorder moves Third (3) to slot 0 cleanly
        assert!(reorder_pinned_app(&mut cfg.mac_dock_pinned, 3, 0));
        assert_eq!(cfg.mac_dock_pinned[0].name, "Third");
        assert_eq!(cfg.mac_dock_pinned[1].name, "First");
        assert!(!reorder_pinned_app(&mut cfg.mac_dock_pinned, 1, 1));
        assert!(!reorder_pinned_app(&mut cfg.mac_dock_pinned, 99, 0));

        // Respects MAX_PINNED_APPS (32) cap cleanly
        let extra: Vec<(String, String)> = (0..40)
            .map(|i| (format!("Extra{}", i), format!(r"C:\Apps\extra_{}.exe", i)))
            .collect();
        let tail_idx = cfg.mac_dock_pinned.len();
        assert!(pin_dropped_items_at(&mut cfg, &extra, tail_idx));
        assert_eq!(cfg.mac_dock_pinned.len(), MAX_PINNED_APPS);
        assert_eq!(MAX_PINNED_APPS, 32);
    }

    #[test]
    fn dock_tray_battery_shimmer_skips_when_top_bar_owns_tray_or_full_charge() {
        // Clean & Minimal Top Bar active: bottom dock does not render tray -> 0% idle CPU
        assert_eq!(
            dock_tray_battery_shimmer_flags(true, true, true, Some(60)),
            (false, false)
        );
        // No tray cluster slot on dock -> 0% idle CPU
        assert_eq!(
            dock_tray_battery_shimmer_flags(false, false, true, Some(60)),
            (false, false)
        );
        // Laptop plugged in at 100% / 99% -> not actively charging -> 0% idle CPU
        assert_eq!(
            dock_tray_battery_shimmer_flags(true, false, true, Some(100)),
            (false, false)
        );
        assert_eq!(
            dock_tray_battery_shimmer_flags(true, false, true, Some(99)),
            (false, false)
        );
        // Actively charging (<99%) or low battery (<=20%) with tray on dock -> shimmer allowed
        assert_eq!(
            dock_tray_battery_shimmer_flags(true, false, true, Some(72)),
            (true, false)
        );
        assert_eq!(
            dock_tray_battery_shimmer_flags(true, false, false, Some(15)),
            (false, true)
        );
    }

    #[test]
    fn app_menu_targets_handle_pwa_uwp_and_win32_cleanly() {
        // 1. Browser PWA (e.g., Gemini via Edge proxy) prefers shell:AppsFolder AUMID over naked msedge_proxy.exe
        // and hides broken "Run as administrator"
        let pwa = resolve_app_menu_targets(
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge_proxy.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge_proxy.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge_proxy.exe",
            "MSEdge._crx_ddfnpmnamnaccaknhgcnglfcnhgljgdd",
            None,
        );
        assert_eq!(
            pwa.launch_target,
            "shell:AppsFolder\\MSEdge._crx_ddfnpmnamnaccaknhgcnglfcnhgljgdd"
        );
        assert_eq!(pwa.pin_target, pwa.launch_target);
        assert_eq!(pwa.shell_item_target, pwa.launch_target);
        assert!(pwa.admin_target.is_none(), "PWAs must not show broken Run as administrator");
        assert!(pwa.open_loc_target.is_none(), "PWAs without .lnk must not open msedge_proxy.exe");

        // 2. Store/UWP app inside WindowsApps prefers shell:AppsFolder AUMID
        let uwp = resolve_app_menu_targets(
            r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.24.0_x64\WhatsApp.exe",
            "",
            r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.24.0_x64\WhatsApp.exe",
            "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App",
            None,
        );
        assert_eq!(
            uwp.launch_target,
            "shell:AppsFolder\\5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"
        );
        assert!(uwp.admin_target.is_none());
        assert!(uwp.open_loc_target.is_none());

        // 3. Standard Win32 executable on disk supports all actions (using real notepad.exe)
        let notepad = r"C:\Windows\System32\notepad.exe";
        if Path::new(notepad).exists() {
            let win32 = resolve_app_menu_targets(notepad, notepad, notepad, "", None);
            assert_eq!(win32.launch_target, notepad);
            assert_eq!(win32.admin_target.as_deref(), Some(notepad));
            assert_eq!(win32.open_loc_target.as_deref(), Some(notepad));
            assert_eq!(win32.shell_item_target, notepad);
        }
    }

    #[test]
    fn tray_chevron_candidate_excludes_autumndeck_own_tray_icon() {
        // Regression for Bug 5: AutumnDeck's own system tray icon must NEVER score as the
        // Show Hidden Icons chevron (even inside TrayNotifyWnd with cls="Button").
        assert_eq!(
            score_tray_chevron_candidate("", "Button", "AutumnDeck Desktop Suite", false, true),
            0
        );
        assert_eq!(
            score_tray_chevron_candidate("SystemTrayIcon", "SystemTray.NormalButton", "AutumnDeck", true, true),
            0
        );
        // Genuine Windows 11/10 overflow chevron must still score high
        assert!(
            score_tray_chevron_candidate("SystemTrayIcon", "SystemTray.ChevronIconView", "Show hidden icons", true, true)
                >= 80
        );
    }

    #[test]
    fn super_dock_unlocks_live_crystal_and_os_docks_with_centered_unified_pill() {
        for &th in TaskbarTheme::LIVE_FOLDER
            .iter()
            .chain(TaskbarTheme::OS_DOCKS_FOLDER.iter())
        {
            assert!(
                th.supports_super_dock(),
                "{:?} must support Super-Dock mode",
                th
            );
        }
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
        assert!(!cfg.mac_dock_enabled, "AutumnCrystal defaults to Native Taskbar");
        cfg.pill_mode = crate::config::PillMode::UnifiedPill;
        cfg.set_super_dock_mode(true);
        assert!(cfg.mac_dock_enabled, "Super-Dock mode must activate MacDockEngine");
        assert!(!cfg.dock_bar_enabled, "Super-Dock defaults to all-in-one centered bar (Clock + Tray + ^)");

        let spec = crate::dock_themes::resolve_shelf_spec(&cfg);
        assert_eq!(
            spec.layout,
            DockLayoutKind::FishEyeShelf,
            "UnifiedPill in Super-Dock must use single centered capsule including tray & clock"
        );
        cfg.pill_mode = crate::config::PillMode::SplitPills;
        assert_eq!(
            crate::dock_themes::resolve_shelf_spec(&cfg).layout,
            DockLayoutKind::MultiIslandBar
        );

        let mut eng = MacDockEngine::new(HINSTANCE::default());
        eng.rebuild_slots(&cfg);
        assert!(eng.slots.iter().any(|s| matches!(s, DockSlotKind::ClockModule { .. })));
        assert!(eng.slots.iter().any(|s| matches!(s, DockSlotKind::TrayStatusCluster)));

        // Persistence round-trip keeps Super-Dock enabled for Live & Crystal / OS Docks
        let ini = crate::config::serialize_config_ini(&cfg);
        let parsed = crate::config::parse_config_ini(&ini).expect("parse ini");
        assert!(parsed.mac_dock_enabled);
        assert_eq!(parsed.tb_theme, TaskbarTheme::AutumnCrystal);
    }

    #[test]
    fn bottom_stacked_top_bar_stacks_below_bottom_dock_and_combines_work_area_reserve() {
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::Os26LiquidGlassLight);
        cfg.dock_bar_enabled = true;
        cfg.clean_top_bar_enabled = true;
        cfg.mac_dock_hide = MacDockHideMode::AlwaysVisible;
        cfg.set_clean_top_bar_edge(CleanTopBarEdge::BottomStacked);
        assert_eq!(cfg.clean_top_bar_edge, CleanTopBarEdge::BottomStacked);
        assert_eq!(
            cfg.mac_dock_edge,
            MacDockEdge::Bottom,
            "BottomStacked must keep the dock locked directly above the bottom status bar"
        );
        assert!(cfg.is_bottom_stacked_top_bar());
        assert!(cfg.clean_top_bar_edge.is_bottom());
        let lift = stacked_bottom_bar_lift_px(&cfg, 1.0);
        assert!((30..=36).contains(&lift), "Stacked lift at 100% DPI must be 30..=36px (got {})", lift);

        // Work-area reserves must emit ONE combined Bottom reserve instead of overlapping two
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        eng.panes.push(DockMonitorPane::new(
            RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            true,
        ));
        let stacked_res = eng.peek_work_area_reserves(&cfg);
        assert_eq!(stacked_res.len(), 1, "BottomStacked must emit one combined bottom reserve");
        assert_eq!(stacked_res[0].1, crate::taskbar_hide::TaskbarEdge::Bottom);

        cfg.set_clean_top_bar_edge(CleanTopBarEdge::Top);
        let split_res = eng.peek_work_area_reserves(&cfg);
        assert_eq!(split_res.len(), 2);
        let dock_only_h = split_res
            .iter()
            .find(|r| r.1 == crate::taskbar_hide::TaskbarEdge::Bottom)
            .unwrap()
            .2;
        assert!(
            stacked_res[0].2 > dock_only_h,
            "Combined BottomStacked reserve ({}) must exceed dock-only reserve ({})",
            stacked_res[0].2,
            dock_only_h
        );

        // INI round-trip
        cfg.set_clean_top_bar_edge(CleanTopBarEdge::BottomStacked);
        let saved = crate::config::serialize_config_ini(&cfg);
        let loaded = crate::config::parse_config_ini(&saved).expect("parse ini");
        assert_eq!(loaded.clean_top_bar_edge, CleanTopBarEdge::BottomStacked);
    }

    #[test]
    fn pe_icon_extraction_and_uwp_classifier_handle_win32_and_store_apps() {
        assert!(!is_uwp_or_pwa_host(
            r"C:\Program Files\Mozilla Firefox\firefox.exe",
            "308046B0AF4A39CB"
        ));
        assert!(!is_uwp_or_pwa_host(r"D:\Portable\ColorConsole.exe", ""));
        assert!(is_uwp_or_pwa_host(
            r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1.0\wt.exe",
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"
        ));
        assert!(is_uwp_or_pwa_host(
            r"C:\Windows\System32\ApplicationFrameHost.exe",
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        ));
        assert!(is_uwp_or_pwa_host(
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge_proxy.exe",
            "MSEdge._crx_abcdef"
        ));
        let expanded = expand_windows_env_vars(r"%SystemRoot%\System32\cmd.exe");
        assert!(
            !expanded.contains('%') && expanded.to_ascii_lowercase().ends_with(r"\system32\cmd.exe"),
            "Env vars in .lnk icon paths must expand cleanly (got {})",
            expanded
        );
        unsafe {
            let hicon = extract_pe_icon_hicon(r"C:\Windows\System32\cmd.exe", 0);
            assert!(hicon.is_some(), "PrivateExtractIconsW must extract cmd.exe icon cleanly");
            if let Some(hi) = hicon {
                let _ = DestroyIcon(hi);
            }
        }
    }

    #[test]
    fn dock_tray_chevron_emoji_input_clock_toggles_and_individual_card_split() {
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::PillsDetached);
        cfg.dock_bar_enabled = false;
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        eng.panes.push(DockMonitorPane::new(
            RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            true,
        ));
        eng.panes[0].hwnd = HWND(1 as *mut c_void);
        eng.panes[0].window_shown = true;
        eng.panes[0].canvas_rect = RECT { left: 260, top: 960, right: 1660, bottom: 1080 };

        // 1. Default PillsDetached: HiddenTrayChevron, Emoji & Input all enabled by default; unified capsule enabled
        eng.rebuild_slots(&cfg);
        assert!(eng.slots.iter().any(|s| matches!(s, DockSlotKind::HiddenTrayChevron)));
        assert!(eng.slots.iter().any(|s| matches!(s, DockSlotKind::EmojiButton)));
        assert!(eng.slots.iter().any(|s| matches!(s, DockSlotKind::InputIndicator { .. })));
        eng.tick_panes_only(&cfg);
        assert!(
            eng.panes[0].unified_tray_rect_local.is_some(),
            "Default InheritTheme PillsDetached should keep unified right tray capsule"
        );

        // 2. Toggle Show Hidden (^), Clock Weekday, enable Emoji & Input + set FlatTile card_style
        cfg.w_tray.show_hidden_chevron = false;
        cfg.w_tray.show_emoji = true;
        cfg.w_tray.show_input = true;
        cfg.w_tray.card_style = DockSlotCardStyle::FlatTile;
        cfg.w_clock.card_style = DockSlotCardStyle::FlatTile;
        cfg.w_clock.show_weekday = false;
        let (t, d, _, _, _) = format_dock_clock(&cfg);
        assert!(!t.is_empty());
        assert_eq!(d.len(), 5, "Date without weekday must format as MM/DD (got {})", d);
        eng.rebuild_slots(&cfg);
        assert!(
            !eng.slots.iter().any(|s| matches!(s, DockSlotKind::HiddenTrayChevron)),
            "Disabling show_hidden_chevron must hide HiddenTrayChevron"
        );
        assert!(eng.slots.iter().any(|s| matches!(s, DockSlotKind::EmojiButton)));
        assert!(eng.slots.iter().any(|s| matches!(s, DockSlotKind::InputIndicator { .. })));

        // 3. Explicit card_style splits out of unified right tray capsule so every slot gets individual tiles
        eng.tick_panes_only(&cfg);
        assert!(
            eng.panes[0].unified_tray_rect_local.is_none(),
            "Individual tray/clock card_style must suppress unified wrapper"
        );
    }

    #[test]
    fn dock_clock_scales_with_base_icon_size_clean_tray_tooltips_and_inferno_super_dock() {
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::Os26LiquidGlassDark);
        cfg.mac_dock_icon_size = 36;
        cfg.w_apps.label_font_size_px = 12;

        let mut eng = MacDockEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.ensure_label_text_format(&cfg, 1.0);
        let clk_fs_36 = unsafe { eng.tf_clock.as_ref().expect("tf_clock").GetFontSize() };
        let clk_w_36 = dock_clock_slot_span(&cfg, 1.0);

        // Changing App Name Font Size changes app/tooltip text, NOT Date & Time clock font size
        cfg.w_apps.label_font_size_px = 20;
        eng.ensure_label_text_format(&cfg, 1.0);
        let clk_fs_after_app_font = unsafe { eng.tf_clock.as_ref().expect("tf_clock").GetFontSize() };
        let tip_fs_after_app_font = unsafe { eng.tf_tip.as_ref().expect("tf_tip").GetFontSize() };
        assert!((tip_fs_after_app_font - 20.0).abs() < 0.05);
        assert!(
            (clk_fs_after_app_font - clk_fs_36).abs() < 0.01,
            "Date & Time font size must ignore App Name Font Size"
        );

        // Changing Base Icon Size scales Date & Time font size and slot width proportionally
        let small_cfg = {
            let mut c = cfg.clone();
            c.mac_dock_icon_size = 24;
            c
        };
        eng.ensure_label_text_format(&small_cfg, 1.0);
        let clk_fs_24 = unsafe { eng.tf_clock.as_ref().expect("tf_clock").GetFontSize() };
        assert!(clk_fs_24 < clk_fs_36, "24px dock must scale clock down ({} vs {})", clk_fs_24, clk_fs_36);

        cfg.mac_dock_icon_size = 72;
        eng.ensure_label_text_format(&cfg, 1.0);
        let clk_fs_72 = unsafe { eng.tf_clock.as_ref().expect("tf_clock").GetFontSize() };
        let clk_w_72 = dock_clock_slot_span(&cfg, 1.0);
        assert!(clk_fs_72 > clk_fs_36 * 1.8, "72px dock must scale clock up ({} vs {})", clk_fs_72, clk_fs_36);
        assert!(clk_w_72 > clk_w_36 * 1.8, "72px dock must widen clock slot ({} vs {})", clk_w_72, clk_w_36);

        // Tray hover tooltips on Emoji & Input Language omit keyboard shortcut hints
        let emoji_tip = slot_meta(&DockSlotKind::EmojiButton, HWND::default()).0;
        let input_tip = slot_meta(&DockSlotKind::InputIndicator { tag: "ENG".to_string() }, HWND::default()).0;
        assert_eq!(emoji_tip, "Emoji & Symbols");
        assert_eq!(input_tip, "Input Language: ENG");
        assert!(!emoji_tip.contains("Win +") && !input_tip.contains("Win +"));

        // Hearth Inferno & all Interactive/Kinetic/Music native folders unlock centered Super-Dock
        for &th in TaskbarTheme::INTERACTIVE_FOLDER
            .iter()
            .chain(TaskbarTheme::KINETIC_FOLDER.iter())
            .chain(TaskbarTheme::MUSIC_FOLDER.iter())
        {
            assert!(th.supports_super_dock(), "{:?} must unlock Super-Dock", th);
        }
        let mut inf_cfg = AppConfig::default();
        inf_cfg.apply_taskbar_theme_preset(TaskbarTheme::HoverInferno);
        inf_cfg.pill_mode = crate::config::PillMode::UnifiedPill;
        inf_cfg.set_super_dock_mode(true);
        assert!(inf_cfg.mac_dock_enabled);
        let spec = crate::dock_themes::resolve_shelf_spec(&inf_cfg);
        assert_eq!(spec.layout, DockLayoutKind::FishEyeShelf);
        assert_eq!(spec.indicator, crate::config::DockIndicatorStyle::EmberSpark);
        assert_eq!(spec.dot_active, (255, 118, 34));
    }

    #[test]
    fn max_icon_size_96_keeps_all_tray_slots_centered_scaled_and_non_overlapping() {
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::Os26LiquidGlassLight);
        cfg.dock_bar_enabled = false;
        cfg.mac_dock_enabled = true;
        cfg.mac_dock_icon_size = 96;
        cfg.w_tray.show_hidden_chevron = true;
        cfg.w_tray.show_emoji = true;
        cfg.w_tray.show_input = true;

        let mut eng = MacDockEngine::new(HINSTANCE::default());
        eng.tray_bat_pct = Some(85);
        eng.panes.push(DockMonitorPane::new(
            RECT { left: 0, top: 0, right: 2560, bottom: 1440 },
            true,
        ));
        eng.panes[0].hwnd = HWND(1 as *mut c_void);
        eng.panes[0].window_shown = true;
        eng.panes[0].canvas_rect = RECT { left: 80, top: 1260, right: 2480, bottom: 1440 };
        eng.rebuild_slots(&cfg);
        eng.tick_panes_only(&cfg);

        let layout = &eng.panes[0].layout;
        assert!(!layout.is_empty());

        for win in layout.windows(2) {
            assert!(
                win[0].slot_rect.right <= win[1].slot_rect.left + 0.05,
                "Adjacent dock slots must never overlap at 96px: {:?} vs {:?}",
                win[0].slot_rect,
                win[1].slot_rect
            );
        }

        let mut saw_chevron = false;
        let mut saw_emoji = false;
        let mut saw_tray = false;
        let mut saw_input = false;
        let mut saw_clock = false;

        for item in layout {
            let slot = &eng.slots[item.slot_idx];
            let slot_w = item.slot_rect.right - item.slot_rect.left;
            let mid_x = (item.slot_rect.left + item.slot_rect.right) * 0.5;
            match slot {
                DockSlotKind::HiddenTrayChevron => {
                    saw_chevron = true;
                    assert!((item.center_x - mid_x).abs() < 0.5, "Chevron center_x drifted");
                    assert!(slot_w >= 50.0, "96px chevron width must scale up (got {})", slot_w);
                }
                DockSlotKind::EmojiButton => {
                    saw_emoji = true;
                    assert!((item.center_x - mid_x).abs() < 0.5, "Emoji center_x drifted");
                    assert!(slot_w >= 55.0, "96px emoji width must scale up (got {})", slot_w);
                }
                DockSlotKind::TrayStatusCluster => {
                    saw_tray = true;
                    assert!((item.center_x - mid_x).abs() < 0.5, "Tray center_x drifted");
                    assert!(slot_w >= 150.0, "96px tray cluster width must scale up (got {})", slot_w);
                }
                DockSlotKind::InputIndicator { .. } => {
                    saw_input = true;
                    assert!((item.center_x - mid_x).abs() < 0.5, "Input center_x drifted");
                    assert!(slot_w >= 70.0, "96px input width must scale up (got {})", slot_w);
                }
                DockSlotKind::ClockModule { .. } => {
                    saw_clock = true;
                    assert!((item.center_x - mid_x).abs() < 0.5, "Clock center_x drifted");
                    assert!(slot_w >= 170.0, "96px clock width must scale up (got {})", slot_w);
                }
                _ => {}
            }
        }
        assert!(saw_chevron && saw_emoji && saw_tray && saw_input && saw_clock);
    }

    #[test]
    fn issue3_dock_like_light_crowded_hover_converges_without_jitter_or_shrinking_others() {
        // 1. Static rest-fit helper is continuous (no discontinuous 0.96 jump) & budgets crowded expansion
        let (k_hi, spare_hi, cross_hi) = compute_static_rest_fit_metrics(1200.0, 1264.0, 52.0, 36.0, 1.0);
        let (k_mid, spare_mid, cross_mid) = compute_static_rest_fit_metrics(1310.0, 1264.0, 52.0, 36.0, 1.0);
        let (k_lo, spare_lo, cross_lo) = compute_static_rest_fit_metrics(1330.0, 1264.0, 52.0, 36.0, 1.0);
        assert!((k_hi - 1.0).abs() < 1e-5 && spare_hi > 60.0);
        assert!(k_mid > 0.96 && k_lo < 0.96);
        assert!((cross_mid - cross_lo).abs() < 1.5, "eff_shelf_cross must transition continuously across 0.96");
        assert!(cross_hi >= cross_mid && cross_mid >= cross_lo);
        assert_eq!(spare_mid, 0.0);
        assert_eq!(spare_lo, 0.0);
        assert_eq!(compute_hover_expand_budget(40.0, 0.0, k_lo), 0.0);
        assert_eq!(compute_hover_expand_budget(40.0, 80.0, 1.0), 1.0);
        assert!((compute_hover_expand_budget(80.0, 40.0, 1.0) - 0.5).abs() < 1e-5);

        // 2. Live multi-frame tick_pane simulation matching Issue #3:
        //    DockLikeLight (MultiIslandBar) on a 1280px screen with 19 pinned apps + full tray + clock
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::DockLikeLight);
        cfg.dock_bar_enabled = false;
        cfg.clean_top_bar_enabled = false;
        cfg.mac_dock_icon_size = 40;
        cfg.mac_dock_mag_pct = 155;
        cfg.tb_hover_react = true;
        cfg.w_tray.show_emoji = true;
        cfg.w_tray.show_input = true;
        cfg.mac_dock_pinned = (0..19)
            .map(|i| crate::config::AppShortcut {
                name: format!("App{}", i),
                path: format!(r"C:\Windows\System32\app{}.exe", i),
                offset_x: 0,
                offset_y: 0,
            })
            .collect();

        let mut eng = MacDockEngine::new(HINSTANCE::default());
        eng.rebuild_slots(&cfg);
        let mut pane = DockMonitorPane::new(
            RECT { left: 0, top: 0, right: 1280, bottom: 720 },
            true,
        );
        pane.hwnd = HWND(1 as *mut c_void);
        pane.dpi_u = 1.0;
        pane.window_shown = true;
        pane.dock_inited = true;
        pane.slide_t = 1.0;

        let base_t = Instant::now();
        // Settle resting layout (cursor outside dock)
        eng.tick_pane(&mut pane, &cfg, POINT { x: 640, y: 100 }, true, 0.016, base_t);
        let rest_shelf = pane.shelf_rect;
        let rest_h = rest_shelf.bottom - rest_shelf.top;
        let far_right_idx = eng
            .slots
            .iter()
            .position(|s| matches!(s, DockSlotKind::ClockModule { .. }))
            .expect("clock slot");
        let rest_clock_rect = pane.layout[far_right_idx].slot_rect;
        let rest_app0_rect = pane.layout[1].slot_rect;
        let rest_app15_rect = pane.layout[16].slot_rect;

        // Place stationary cursor directly on App 4 (`layout[5]`) and step 40 frames (640ms)
        let target_x = pane.canvas_rect.left + pane.layout[5].center_x.round() as i32;
        let target_y = pane.canvas_rect.top + pane.layout[5].center_y.round() as i32;
        let pt_hover = POINT { x: target_x, y: target_y };

        let mut prev_span = pane.last_dock_span;
        let mut settled_layout: Option<Vec<DockLayoutSlot>> = None;
        for f in 1..=40u64 {
            eng.tick_pane(
                &mut pane,
                &cfg,
                pt_hover,
                true,
                0.016,
                base_t + Duration::from_millis(f * 16),
            );
            // Shelf height must NEVER jump during hover!
            assert_eq!(
                pane.shelf_rect.bottom - pane.shelf_rect.top,
                rest_h,
                "Shelf height jumped on frame {} during hover",
                f
            );
            // Dock span must NEVER exceed max_mon_span (1280 - 16 = 1264)
            assert!(
                pane.last_dock_span <= 1264.6,
                "Dock span overflowed monitor width: {}",
                pane.last_dock_span
            );
            // Far-away icons (App 15 & Clock) must NOT shrink or jitter when hovering App 4 on a crowded dock!
            assert!(
                (pane.layout[16].slot_rect.left - rest_app15_rect.left).abs() < 0.5
                    && (pane.layout[16].slot_rect.right - rest_app15_rect.right).abs() < 0.5,
                "Far non-hovered App 15 shifted/shrank on frame {}: {:?} vs {:?}",
                f,
                pane.layout[16].slot_rect,
                rest_app15_rect
            );
            assert!(
                (pane.layout[far_right_idx].slot_rect.left - rest_clock_rect.left).abs() < 0.5,
                "Clock slot shifted on frame {}",
                f
            );
            assert!(
                (pane.layout[1].slot_rect.left - rest_app0_rect.left).abs() < 0.5,
                "Non-hovered App 0 shifted on frame {}",
                f
            );
            // After 25 frames (~400ms) with stationary cursor, every single icon must be 100% settled (zero jitter!)
            if f == 25 {
                settled_layout = Some(pane.layout.clone());
                prev_span = pane.last_dock_span;
            } else if f > 25 {
                let ref_lay = settled_layout.as_ref().unwrap();
                assert!(
                    (pane.last_dock_span - prev_span).abs() < 0.01,
                    "Dock span kept oscillating after settling on frame {}",
                    f
                );
                for (i, (cur, prev)) in pane.layout.iter().zip(ref_lay.iter()).enumerate() {
                    assert!(
                        (cur.center_x - prev.center_x).abs() < 0.05
                            && (cur.center_y - prev.center_y).abs() < 0.05
                            && (cur.icon_size - prev.icon_size).abs() < 0.05,
                        "Slot {} kept jittering on frame {} with stationary cursor",
                        i,
                        f
                    );
                }
            }
        }
        // Hovered icon itself must still respond visually (larger icon_size + upward lift)
        assert!(
            pane.layout[5].icon_size > pane.layout[16].icon_size + 1.5,
            "Hovered icon must still visually scale up cleanly in place ({} vs {})",
            pane.layout[5].icon_size,
            pane.layout[16].icon_size
        );
        // Lifted-icon top headroom hysteresis holds cursor_in_dock on MultiIslandBar
        assert!(pane.is_point_in_dock_band(
            POINT { x: target_x, y: pane.shelf_rect.top - 12 },
            MacDockEdge::Bottom,
            DockLayoutKind::MultiIslandBar,
            0.0,
            1.0
        ));
    }

    #[test]
    fn issue3_padua_2560x1440_150dpi_185mag_docklike_light_no_jitter_and_unique_keys() {
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::DockLikeLight);
        cfg.dock_bar_enabled = false;
        cfg.clean_top_bar_enabled = false;
        cfg.mac_dock_icon_size = 41;
        cfg.mac_dock_mag_pct = 185;
        cfg.w_shelf.frame_pad_px = 3;
        cfg.w_shelf.icon_gap_px = 9;
        cfg.tb_hover_react = true;
        cfg.w_tray.show_emoji = true;
        cfg.w_tray.show_input = true;
        // Include an intentional duplicate pinned shortcut to prove slot_keys remain unique!
        cfg.mac_dock_pinned = (0..15)
            .map(|i| crate::config::AppShortcut {
                name: format!("App{}", i),
                path: if i == 14 {
                    r"C:\Windows\System32\app2.exe".to_string()
                } else {
                    format!(r"C:\Windows\System32\app{}.exe", i)
                },
                offset_x: 0,
                offset_y: 0,
            })
            .collect();

        let mut eng = MacDockEngine::new(HINSTANCE::default());
        eng.rebuild_slots(&cfg);
        let uniq: std::collections::HashSet<&str> = eng.slot_keys.iter().map(String::as_str).collect();
        assert_eq!(uniq.len(), eng.slot_keys.len(), "slot_keys must never collide");

        let mut pane = DockMonitorPane::new(
            RECT { left: 0, top: 0, right: 2560, bottom: 1440 },
            true,
        );
        pane.hwnd = HWND(1 as *mut c_void);
        pane.dpi_u = 1.5;
        pane.window_shown = true;
        pane.dock_inited = true;
        pane.slide_t = 1.0;

        let t0 = Instant::now();
        eng.tick_pane(&mut pane, &cfg, POINT { x: 1280, y: 200 }, true, 0.016, t0);
        let hov_x = pane.layout[7].center_x.round() as i32 + pane.canvas_rect.left;
        let hov_y = (pane.shelf_rect.top + pane.shelf_rect.bottom) / 2;

        let mut baseline = None;
        for f in 0..55 {
            let t = t0 + Duration::from_millis(16 * (f as u64 + 1));
            eng.tick_pane(&mut pane, &cfg, POINT { x: hov_x, y: hov_y }, true, 0.016, t);
            assert!(pane.cursor_in_dock);
            if f == 30 {
                baseline = Some((pane.last_dock_span, pane.layout.clone()));
            } else if f > 30 {
                let (ref_span, ref_lay) = baseline.as_ref().unwrap();
                assert!((pane.last_dock_span - *ref_span).abs() < 0.01);
                assert!(!pane.motion_active, "motion_active must clear after settling on frame {}", f);
                for (i, (c, r)) in pane.layout.iter().zip(ref_lay.iter()).enumerate() {
                    assert!(
                        (c.center_x - r.center_x).abs() < 0.02
                            && (c.center_y - r.center_y).abs() < 0.02
                            && (c.icon_size - r.icon_size).abs() < 0.02,
                        "Padua config slot {} drifted on frame {}: ({},{},{}) vs ({},{},{})",
                        i, f, c.center_x, c.center_y, c.icon_size, r.center_x, r.center_y, r.icon_size
                    );
                }
            }
        }
    }

    #[test]
    fn unified_autumn_crystal_clear_glass_and_universal_blur_fx() {
        // 1. AutumnCrystal uses true clear crystal glass (CleanFrost, low bg_alpha_bias, non-animated, #F5A642 rim)
        let spec = crate::dock_themes::dock_spec(TaskbarTheme::AutumnCrystal);
        assert_eq!(spec.art, crate::config::DockArtLayer::CleanFrost);
        assert!(spec.bg_alpha_bias < 0.20, "AutumnCrystal must be clear crystal, not dark opaque");
        assert!(!spec.ambient_animated);
        assert_eq!((spec.rim_outer.0, spec.rim_outer.1, spec.rim_outer.2), (245, 166, 66));

        // 2. AutumnCrystal defaults to ClearTint -> 0 hardware DWM blur pills; switching to Blur/Acrylic unlocks hardware blur!
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
        cfg.set_super_dock_mode(true);
        let mut pane = DockMonitorPane::new(RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, true);
        pane.island_rects_screen = vec![RECT { left: 600, top: 1010, right: 1320, bottom: 1072 }];
        assert!(
            collect_dock_acrylic_pills(&pane, &cfg, 1.0).is_empty(),
            "ClearTint must keep AutumnCrystal 100% clear without DWM frost"
        );
        cfg.surface_mode = crate::config::SurfaceMode::Acrylic;
        assert_eq!(
            collect_dock_acrylic_pills(&pane, &cfg, 1.0).len(),
            1,
            "Switching AutumnCrystal to Acrylic must activate hardware DWM blur"
        );

        // 3. Clean & Minimal theme unlocks Live Taskbar FX ambient animation & respects ClearTint disabling DWM blur!
        let mut clean = AppConfig::default();
        clean.apply_taskbar_theme_preset(TaskbarTheme::Os26LiquidGlassLight);
        assert_eq!(collect_dock_acrylic_pills(&pane, &clean, 1.0).len(), 1);
        clean.surface_mode = crate::config::SurfaceMode::ClearTint;
        assert!(
            collect_dock_acrylic_pills(&pane, &clean, 1.0).is_empty(),
            "Clean theme switched to Clear Glass must turn off DWM blur"
        );
        clean.tb_viz_style = crate::config::TaskbarVizStyle::AuroraFlow;
        assert!(
            crate::dock_themes::is_ambient_animated_cfg(&clean),
            "Live Taskbar FX must animate on Clean & Minimal themes too"
        );
    }

    #[test]
    fn windows11_full_bar_center_vs_left_and_split_tray_right_pinning() {
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
        cfg.set_super_dock_mode(true);
        cfg.mac_dock_pinned = (0..5)
            .map(|i| crate::config::AppShortcut {
                name: format!("App{}", i),
                path: format!(r"C:\Windows\System32\app{}.exe", i),
                offset_x: 0,
                offset_y: 0,
            })
            .collect();

        // Part A: Full Bar Center Alignment vs Left Alignment
        cfg.pill_mode = crate::config::PillMode::FullBar;
        cfg.mac_dock_align_left = false;
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        eng.rebuild_slots(&cfg);
        assert!(
            matches!(eng.slots.first(), Some(DockSlotKind::FlexSpacer)),
            "Full Bar Center mode must lead with a FlexSpacer"
        );

        let mut pane = DockMonitorPane::new(RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, true);
        pane.hwnd = HWND(1 as *mut c_void);
        pane.dpi_u = 1.0;
        pane.window_shown = true;
        pane.dock_inited = true;
        pane.slide_t = 1.0;
        let t0 = Instant::now();
        eng.tick_pane(&mut pane, &cfg, POINT { x: 960, y: 200 }, true, 0.016, t0);

        let first_app = pane
            .layout
            .iter()
            .find(|it| matches!(eng.slots[it.slot_idx], DockSlotKind::StartLauncher))
            .expect("StartLauncher slot");
        let last_app = pane
            .layout
            .iter()
            .rev()
            .find(|it| matches!(eng.slots[it.slot_idx], DockSlotKind::PinnedApp { .. }))
            .expect("PinnedApp slot");
        let apps_center = (first_app.slot_rect.left + last_app.slot_rect.right) * 0.5;
        assert!(
            (apps_center - 960.0).abs() < 2.0,
            "Full Bar Center mode must center apps around 960px, got {}",
            apps_center
        );
        let clock_slot = pane
            .layout
            .iter()
            .find(|it| matches!(eng.slots[it.slot_idx], DockSlotKind::ClockModule { .. }))
            .expect("ClockModule slot");
        assert!(
            clock_slot.slot_rect.right > 1860.0,
            "Right tray & clock must stay pinned flush right ({})",
            clock_slot.slot_rect.right
        );

        // Switch Full Bar to Left alignment -> Start icon shifts near left monitor edge!
        cfg.mac_dock_align_left = true;
        eng.rebuild_slots(&cfg);
        eng.tick_pane(&mut pane, &cfg, POINT { x: 960, y: 200 }, true, 0.016, t0);
        let first_left = pane
            .layout
            .iter()
            .find(|it| matches!(eng.slots[it.slot_idx], DockSlotKind::StartLauncher))
            .expect("StartLauncher left");
        assert!(
            first_left.slot_rect.left < 40.0,
            "Full Bar Left mode must anchor Start near left edge, got {}",
            first_left.slot_rect.left
        );

        // Part B: Split Pills Right-Edge Tray Pinning (Apps Centered + Tray Flush Right!)
        cfg.pill_mode = crate::config::PillMode::SplitPills;
        cfg.mac_dock_align_left = false;
        cfg.mac_dock_split_tray_right = true;
        eng.rebuild_slots(&cfg);
        eng.tick_pane(&mut pane, &cfg, POINT { x: 960, y: 200 }, true, 0.016, t0);
        assert_eq!(pane.island_rects_screen.len(), 2, "Split Pills must produce 2 islands");
        let apps_isl = pane.island_rects_screen[0];
        let tray_isl = pane.island_rects_screen[1];
        let apps_isl_cx = (apps_isl.left + apps_isl.right) as f32 * 0.5;
        assert!(
            (apps_isl_cx - 960.0).abs() < 3.0,
            "Split Pills centered apps island must center near 960px, got {}",
            apps_isl_cx
        );
        assert!(
            tray_isl.right >= 1900 && tray_isl.right <= 1920,
            "Split Pills right-pinned tray island must sit flush right, got {:?}",
            tray_isl
        );
        assert!(
            tray_isl.left > apps_isl.right + 100,
            "Split Pills must keep clear open gap between centered apps and right tray"
        );
        // Hovering in empty transparent gap between islands must NOT trigger cursor_in_dock!
        let mid_gap_x = (apps_isl.right + tray_isl.left) / 2;
        assert!(
            !pane.is_point_in_dock_band(
                POINT { x: mid_gap_x, y: (apps_isl.top + apps_isl.bottom) / 2 },
                MacDockEdge::Bottom,
                DockLayoutKind::MultiIslandBar,
                0.0,
                1.0
            ),
            "Transparent gap between split islands must not trigger dock hover band"
        );

        // Left-aligned Split Pills pins Apps left AND Tray right!
        cfg.mac_dock_align_left = true;
        eng.tick_pane(&mut pane, &cfg, POINT { x: 960, y: 200 }, true, 0.016, t0);
        assert!(pane.island_rects_screen[0].left <= 20, "Left Split Pills must pin Apps flush left");
        assert!(pane.island_rects_screen[1].right >= 1900, "Left Split Pills must keep Tray flush right");

        // Part C: Unified Pill (FishEyeShelf) also honors Center Icons ON vs Left OFF!
        cfg.pill_mode = crate::config::PillMode::UnifiedPill;
        cfg.mac_dock_split_tray_right = false;
        cfg.mac_dock_align_left = false;
        eng.rebuild_slots(&cfg);
        eng.tick_pane(&mut pane, &cfg, POINT { x: 960, y: 200 }, true, 0.016, t0);
        let uni_cx = (pane.shelf_rect.left + pane.shelf_rect.right) as f32 * 0.5;
        assert!(
            (uni_cx - 960.0).abs() < 4.0,
            "Unified Pill with Center Icons ON must center near 960px, got {}",
            uni_cx
        );
        cfg.mac_dock_align_left = true;
        eng.tick_pane(&mut pane, &cfg, POINT { x: 960, y: 200 }, true, 0.016, t0);
        assert!(
            pane.shelf_rect.left <= 24,
            "Unified Pill with Center Icons OFF must align flush left, got {}",
            pane.shelf_rect.left
        );

        // Part D: INI roundtrip persistence for new alignment & split-tray flags
        cfg.mac_dock_split_tray_right = true;
        let ini = crate::config::serialize_config_ini(&cfg);
        let parsed = crate::config::parse_config_ini(&ini).expect("parse INI");
        assert!(parsed.mac_dock_align_left);
        assert!(parsed.mac_dock_split_tray_right);
    }

    #[test]
    fn issue1_and_issue5_tooltip_wcag_and_dock_matched_glass_menu_colors() {
        use crate::dock_themes::{resolve_dock_tooltip_colors, wcag_contrast_ratio};

        // 1. Reproduce user's screenshot: AutumnCrystal + light sky blue Main Pill + BLACK Font Color
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
        cfg.set_super_dock_mode(true);
        cfg.w_shelf.custom_bg_rgb = Some(0x6BA4FF); // sky blue pill
        cfg.w_apps.custom_font_rgb = Some(0x0F131A); // dark/black font
        let (tbg, _, tfg) = resolve_dock_tooltip_colors(&cfg);
        assert_eq!((tbg.0, tbg.1, tbg.2), (0x6B, 0xA4, 0xFF));
        assert!(
            wcag_contrast_ratio((tfg.0, tfg.1, tfg.2), (tbg.0, tbg.1, tbg.2)) >= 4.5,
            "Sky-blue dock tooltip with black font must stay WCAG readable"
        );
        let gm_sky = compute_dock_glass_menu_theme(&cfg);
        assert!(gm_sky.is_light, "Light sky-blue dock right-click menu must use black text");
        assert_eq!(gm_sky.bg_rgb, Some((0x6B, 0xA4, 0xFF)));

        // 2. Dark dock + BLACK custom font -> tooltip MUST auto-flip to white ink (NEVER invisible dark-on-dark box!)
        cfg.w_shelf.custom_bg_rgb = Some(0x123B24); // Issue #5 dark green dock!
        cfg.w_apps.custom_font_rgb = Some(0x0A0A0A); // pitch black font
        let (tbg_dg, _, tfg_dg) = resolve_dock_tooltip_colors(&cfg);
        assert_eq!((tbg_dg.0, tbg_dg.1, tbg_dg.2), (0x12, 0x3B, 0x24));
        assert!(
            wcag_contrast_ratio((tfg_dg.0, tfg_dg.1, tfg_dg.2), (tbg_dg.0, tbg_dg.1, tbg_dg.2)) >= 4.5,
            "Dark-green tooltip MUST auto-contrast text even when user chose black font!"
        );
        let gm_green = compute_dock_glass_menu_theme(&cfg);
        assert!(!gm_green.is_light, "Issue #5: Dark green dock menu must use white text");
        assert_eq!(gm_green.bg_rgb, Some((0x12, 0x3B, 0x24)));

        // 3. Issue #5: Transparent AutumnCrystal dock -> crisp WHITE background with BLACK text!
        cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
        cfg.set_super_dock_mode(true);
        cfg.w_shelf.custom_bg_rgb = None;
        let gm_trans = compute_dock_glass_menu_theme(&cfg);
        assert!(gm_trans.is_light, "Issue #5: Transparent dock menu must use black text");
        assert_eq!(
            gm_trans.bg_rgb,
            Some((250, 251, 254)),
            "Issue #5: Transparent dock menu must use white background"
        );
        let (tbg_tr, _, tfg_tr) = resolve_dock_tooltip_colors(&cfg);
        assert!(
            wcag_contrast_ratio((tfg_tr.0, tfg_tr.1, tfg_tr.2), (tbg_tr.0, tbg_tr.1, tbg_tr.2)) >= 7.0
        );
    }

    #[test]
    fn dock_flyout_anchoring_and_input_indicator_two_line_badge() {
        // 1. Verify InputIndicator width scales with icon_size + font_scale_pct and formats 2-line tag cleanly
        let (l3, reg, disp) = format_lang_tag_from_lcid(0x0409);
        assert_eq!(l3, "ENG");
        assert!(!disp.is_empty());
        let layouts = enumerate_installed_keyboard_layouts();
        assert!(!layouts.is_empty());
        assert!(!layouts[0].badge_tag().is_empty());
        let meta = slot_meta(
            &DockSlotKind::InputIndicator {
                tag: format!("{}\n{}", l3, reg),
            },
            HWND::default(),
        );
        assert!(meta.0.contains("ENG") && !meta.0.contains('\n'));

        // 2. Verify compute_tray_overflow_pos anchors Emoji / SystemTray / Input / Clock cleanly
        //    on all 4 dock edges AND negative-coordinate secondary monitors!
        let monitors = [
            RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            RECT { left: -1920, top: 0, right: 0, bottom: 1080 },
            RECT { left: 0, top: -1440, right: 2560, bottom: 0 },
            RECT { left: 0, top: 0, right: 3840, bottom: 2160 },
        ];
        for mon in monitors {
            for edge in [MacDockEdge::Bottom, MacDockEdge::Top, MacDockEdge::Left, MacDockEdge::Right] {
                let anchor = match edge {
                    MacDockEdge::Bottom => RECT {
                        left: mon.left + 900,
                        top: mon.bottom - 58,
                        right: mon.left + 948,
                        bottom: mon.bottom - 10,
                    },
                    MacDockEdge::Top => RECT {
                        left: mon.left + 900,
                        top: mon.top + 10,
                        right: mon.left + 948,
                        bottom: mon.top + 58,
                    },
                    MacDockEdge::Left => RECT {
                        left: mon.left + 10,
                        top: mon.top + 480,
                        right: mon.left + 58,
                        bottom: mon.top + 528,
                    },
                    MacDockEdge::Right => RECT {
                        left: mon.right - 58,
                        top: mon.top + 480,
                        right: mon.right - 10,
                        bottom: mon.top + 528,
                    },
                };
                for (pw, ph) in [(320, 310), (288, 296), (360, 420), (240, 220)] {
                    let (px, py) = compute_tray_overflow_pos(anchor, edge, mon, pw, ph);
                    assert!(
                        px >= mon.left && px + pw <= mon.right,
                        "Flyout X out of monitor bounds on {:?} {:?}: px={} pw={}",
                        edge, mon, px, pw
                    );
                    assert!(
                        py >= mon.top && py + ph <= mon.bottom,
                        "Flyout Y out of monitor bounds on {:?} {:?}: py={} ph={}",
                        edge, mon, py, ph
                    );
                }
            }
        }
    }

    #[test]
    fn heavy_stability_stress_all_82_themes_shapes_surfaces_edges_and_500_churn_frames() {
        use crate::dock_themes::{resolve_dock_tooltip_colors, wcag_contrast_ratio};
        use windows::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS};

        let proc_h = unsafe { GetCurrentProcess() };
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        let mut pane = DockMonitorPane::new(RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, true);
        pane.hwnd = HWND(1 as *mut c_void);
        pane.window_shown = true;
        pane.dock_inited = true;
        pane.slide_t = 1.0;

        // Run 2 identical full passes (90 themes + 500 churn frames each!) and compare steady-state
        // handle counts after Pass 1 vs Pass 2 so any true per-iteration GDI/USER leak is caught
        // immediately while excluding one-time Win32 WIC/DWrite/GDI static DLL cache init.
        let mut gdi_p1 = 0u32;
        let mut user_p1 = 0u32;
        let mut total_checks = 0usize;

        let t0 = Instant::now();
        let shapes = [
            crate::config::PillMode::SplitPills,
            crate::config::PillMode::UnifiedPill,
            crate::config::PillMode::FullBar,
        ];
        let surfaces = [
            crate::config::SurfaceMode::ClearTint,
            crate::config::SurfaceMode::Acrylic,
            crate::config::SurfaceMode::Blur,
        ];
        let edges = [
            MacDockEdge::Bottom,
            MacDockEdge::Top,
            MacDockEdge::Left,
            MacDockEdge::Right,
        ];
        let dpis = [1.0f32, 1.25, 1.5, 2.0];
        let test_colors = [None, Some(0x123B24), Some(0x6BA4FF), Some(0x0A0A0A), Some(0xFAFAFA)];

        for pass in 0..2u32 {
            total_checks = 0;
            for (ti, &theme) in TaskbarTheme::ALL.iter().enumerate() {
                let mut cfg = AppConfig::default();
                cfg.apply_taskbar_theme_preset(theme);
                if theme.supports_super_dock() {
                    cfg.set_super_dock_mode(true);
                }
                cfg.dock_bar_enabled = false;
                cfg.clean_top_bar_enabled = false;
                cfg.w_tray.show_emoji = true;
                cfg.w_tray.show_input = true;
                cfg.pill_mode = shapes[ti % shapes.len()];
                cfg.surface_mode = surfaces[ti % surfaces.len()];
                cfg.mac_dock_edge = edges[ti % edges.len()];
                cfg.mac_dock_align_left = (ti % 2) == 1;
                cfg.mac_dock_split_tray_right = (ti % 3) == 0;
                cfg.w_shelf.custom_bg_rgb = test_colors[ti % test_colors.len()];
                cfg.w_apps.custom_font_rgb = test_colors[(ti + 2) % test_colors.len()];
                pane.dpi_u = dpis[ti % dpis.len()];

                eng.rebuild_slots(&cfg);
                let uniq: HashSet<&str> = eng.slot_keys.iter().map(String::as_str).collect();
                assert_eq!(uniq.len(), eng.slot_keys.len(), "Duplicate slot_key on {:?}", theme);

                eng.tick_pane(
                    &mut pane,
                    &cfg,
                    POINT { x: 960, y: 1040 },
                    true,
                    0.016,
                    t0 + Duration::from_millis(16 * ((pass as u64) * 1000 + ti as u64 + 1)),
                );
                for slot in &pane.layout {
                    assert!(
                        slot.center_x.is_finite()
                            && slot.center_y.is_finite()
                            && slot.icon_size.is_finite()
                            && slot.slot_rect.left.is_finite()
                            && slot.slot_rect.right.is_finite()
                            && slot.slot_rect.top.is_finite()
                            && slot.slot_rect.bottom.is_finite(),
                        "Non-finite layout value on {:?}",
                        theme
                    );
                }
                let _ = collect_dock_acrylic_pills(&pane, &cfg, pane.dpi_u);
                let (tbg, _, tfg) = resolve_dock_tooltip_colors(&cfg);
                let cr = wcag_contrast_ratio((tfg.0, tfg.1, tfg.2), (tbg.0, tbg.1, tbg.2));
                assert!(
                    cr >= 4.5,
                    "Tooltip contrast {:.2} < 4.5 on {:?} (bg={:?}, fg={:?})",
                    cr, theme, tbg, tfg
                );
                let gm = compute_dock_glass_menu_theme(&cfg);
                assert!(gm.bg_rgb.is_some());
                total_checks += 1;
            }
            assert_eq!(total_checks, TaskbarTheme::ALL.len());

            // Phase 2: 500 high-churn frames with extreme pin counts (0..=32), unicode/duplicate apps,
            //          185% hover sweeps, and cache bound verification!
            let mut churn_cfg = AppConfig::default();
            churn_cfg.apply_taskbar_theme_preset(TaskbarTheme::AutumnCrystal);
            churn_cfg.set_super_dock_mode(true);
            churn_cfg.pill_mode = crate::config::PillMode::SplitPills;
            churn_cfg.mac_dock_split_tray_right = true;
            churn_cfg.mac_dock_mag_pct = 185;
            churn_cfg.w_tray.show_emoji = true;
            churn_cfg.w_tray.show_input = true;
            pane.dpi_u = 1.5;
            pane.mon_rect = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };

            for frame in 0..500u32 {
                if frame % 10 == 0 {
                    let pin_n = ((frame / 10) % 33) as usize;
                    churn_cfg.mac_dock_pinned = (0..pin_n)
                        .map(|k| crate::config::AppShortcut {
                            name: if k % 5 == 0 {
                                format!("🚀 超長アプリ名_Stress_{}_VeryLongTitle_0123456789", k)
                            } else if k % 7 == 0 {
                                "   ".to_string()
                            } else {
                                format!("App{}", k)
                            },
                            path: if k % 4 == 0 {
                                r"C:\Windows\System32\dup_app.exe".to_string()
                            } else {
                                format!(r"C:\NonExistent\Dir_{}\app_{}.exe", frame, k)
                            },
                            offset_x: 0,
                            offset_y: 0,
                        })
                        .collect();
                    churn_cfg.mac_dock_icon_size = 24 + ((frame / 10) % 73) as u8;
                    churn_cfg.mac_dock_align_left = (frame / 10) % 2 == 1;
                    eng.rebuild_slots(&churn_cfg);
                    let uniq: HashSet<&str> = eng.slot_keys.iter().map(String::as_str).collect();
                    assert_eq!(uniq.len(), eng.slot_keys.len());
                }
                let mx = ((frame as i32 * 37) % 2560).max(0);
                let my = if frame % 3 == 0 { 1405 } else { 700 };
                eng.tick_pane(
                    &mut pane,
                    &churn_cfg,
                    POINT { x: mx, y: my },
                    true,
                    0.016,
                    t0 + Duration::from_millis(16 * ((pass as u64) * 1000 + frame as u64 + 100)),
                );
                assert!(
                    pane.cur_scales.len() <= eng.slots.len() + 32,
                    "cur_scales grew unboundedly: {} vs slots {}",
                    pane.cur_scales.len(),
                    eng.slots.len()
                );
                assert!(
                    pane.slot_expands.len() <= eng.slots.len() + 32,
                    "slot_expands grew unboundedly: {} vs slots {}",
                    pane.slot_expands.len(),
                    eng.slots.len()
                );
            }

            if pass == 0 {
                gdi_p1 = unsafe { GetGuiResources(proc_h, GR_GDIOBJECTS) };
                user_p1 = unsafe { GetGuiResources(proc_h, GR_USEROBJECTS) };
            }
        }

        eng.cleanup();
        let gdi_end = unsafe { GetGuiResources(proc_h, GR_GDIOBJECTS) };
        let user_end = unsafe { GetGuiResources(proc_h, GR_USEROBJECTS) };
        let gdi_delta = gdi_end.saturating_sub(gdi_p1);
        let user_delta = user_end.saturating_sub(user_p1);
        eprintln!(
            "[STABILITY_DOCK] passes=2 themes_per_pass={} churn_frames_total=1000 elapsed_ms={} gdi_p1->p2={}->{} (+{}) user_p1->p2={}->{} (+{})",
            total_checks,
            t0.elapsed().as_millis(),
            gdi_p1,
            gdi_end,
            gdi_delta,
            user_p1,
            user_end,
            user_delta
        );
        assert!(
            gdi_delta <= 25 && user_delta <= 25,
            "GUI handle leak detected across steady-state Pass 1 -> Pass 2! GDI +{}, USER +{}",
            gdi_delta,
            user_delta
        );
    }

    #[test]
    fn user_spacers_allow_multiple_inserts_and_reorder() {
        let mut cfg = AppConfig::default();
        cfg.mac_dock_pinned.clear();
        let inserted = pin_dropped_items_at(
            &mut cfg,
            &[
                ("AppA".to_string(), r"C:\Apps\AppA.exe".to_string()),
                ("Spacer".to_string(), DOCK_SPACER_PATH.to_string()),
                ("Spacer".to_string(), DOCK_SPACER_PATH.to_string()),
                ("AppB".to_string(), r"C:\Apps\AppB.exe".to_string()),
            ],
            0,
        );
        assert!(inserted);
        assert_eq!(cfg.mac_dock_pinned.len(), 4);
        assert!(!is_dock_spacer_pin(&cfg.mac_dock_pinned[0]));
        assert!(is_dock_spacer_pin(&cfg.mac_dock_pinned[1]));
        assert!(is_dock_spacer_pin(&cfg.mac_dock_pinned[2]));
        assert!(!is_dock_spacer_pin(&cfg.mac_dock_pinned[3]));

        // Duplicate regular app path must still be ignored, while another spacer is allowed
        assert!(!pin_dropped_items_at(
            &mut cfg,
            &[("AppA".to_string(), r"C:\Apps\AppA.exe".to_string())],
            1,
        ));
        assert!(pin_dropped_items_at(
            &mut cfg,
            &[(String::new(), DOCK_SPACER_PATH.to_string())],
            4,
        ));
        assert_eq!(cfg.mac_dock_pinned.len(), 5);
        assert!(is_dock_spacer_pin(&cfg.mac_dock_pinned[4]));

        // Reorder first spacer after AppB
        assert!(reorder_pinned_app(&mut cfg.mac_dock_pinned, 1, 3));
        assert_eq!(cfg.mac_dock_pinned[0].name, "AppA");
        assert!(is_dock_spacer_pin(&cfg.mac_dock_pinned[1]));
        assert_eq!(cfg.mac_dock_pinned[2].name, "AppB");
        assert!(is_dock_spacer_pin(&cfg.mac_dock_pinned[3]));
    }

    #[test]
    fn hover_magnification_supports_250_pct_and_band_includes_elevated_hit_rect() {
        let mut cfg = AppConfig::default();
        cfg.tb_hover_react = true;
        cfg.mac_dock_mag_pct = 250;
        let mut spec = resolve_shelf_spec(&cfg);
        spec.layout = DockLayoutKind::FishEyeShelf;
        let max_scale = dock_safe_max_scale(&cfg, &spec, 44.0, 1440.0, 1.0);
        assert!(
            (max_scale - 2.50).abs() < 0.01,
            "FishEyeShelf at 250% must reach 2.50x headroom, got {}",
            max_scale
        );

        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mut pane = DockMonitorPane::new(mon, true);
        pane.canvas_rect = RECT { left: 0, top: 880, right: 1920, bottom: 1080 };
        pane.shelf_rect = RECT { left: 660, top: 1012, right: 1260, bottom: 1072 };
        pane.layout.push(DockLayoutSlot {
            slot_idx: 0,
            is_divider: false,
            is_spacer: false,
            center_x: 985.0,
            center_y: 76.0,
            icon_size: 110.0,
            slot_rect: D2D_RECT_F { left: 930.0, top: 21.0, right: 1040.0, bottom: 131.0 },
            hit_rect: D2D_RECT_F { left: 930.0, top: 20.0, right: 1040.0, bottom: 132.0 },
            label: "Explorer".to_string(),
            inline_text: String::new(),
            inline_alpha: 0.0,
            dot_count: 1,
            has_windows: true,
            is_active: true,
            is_flashing: false,
        });

        let elevated_pt = POINT { x: 985, y: 920 };
        pane.cursor_in_dock = false;
        assert!(
            !pane.is_point_in_dock_band(elevated_pt, MacDockEdge::Bottom, DockLayoutKind::FishEyeShelf, 0.0, 1.0),
            "Entry above idle dock shelf must stay outside hover band"
        );
        pane.cursor_in_dock = true;
        assert!(
            pane.is_point_in_dock_band(elevated_pt, MacDockEdge::Bottom, DockLayoutKind::FishEyeShelf, 0.0, 1.0),
            "Hovered magnified icon hit_rect must remain in band to prevent hover jitter"
        );
        assert!(
            !pane.is_point_in_dock_band(POINT { x: 100, y: 200 }, MacDockEdge::Bottom, DockLayoutKind::FishEyeShelf, 0.0, 1.0),
            "Far-away screen point must stay outside band"
        );
    }

    #[test]
    fn overflow_popup_theme_tracks_dock_surface_color() {
        let mut dark_cfg = AppConfig::default();
        dark_cfg.w_shelf.custom_bg_rgb = Some(0x142A1C);
        let dark_theme = compute_dock_glass_menu_theme(&dark_cfg);
        assert_eq!(dark_theme.bg_rgb, Some((0x14, 0x2A, 0x1C)));
        assert!(!dark_theme.is_light);

        let mut light_cfg = AppConfig::default();
        light_cfg.w_shelf.custom_bg_rgb = Some(0xF2F5FA);
        let light_theme = compute_dock_glass_menu_theme(&light_cfg);
        assert_eq!(light_theme.bg_rgb, Some((0xF2, 0xF5, 0xFA)));
        assert!(light_theme.is_light);
    }

    #[test]
    fn dock_96px_250mag_keeps_tray_clock_crisp_and_scales_hovered_apps_cleanly() {
        let mut cfg = AppConfig::default();
        cfg.apply_taskbar_theme_preset(TaskbarTheme::DockLikeLight);
        cfg.dock_bar_enabled = false;
        cfg.clean_top_bar_enabled = false;
        cfg.mac_dock_enabled = true;
        cfg.mac_dock_icon_size = 96;
        cfg.mac_dock_mag_pct = 250;
        cfg.tb_hover_react = true;
        cfg.w_tray.show_hidden_chevron = true;
        cfg.w_tray.show_net = true;
        cfg.w_tray.show_audio = true;
        cfg.w_tray.show_battery = true;
        cfg.w_tray.net_style = crate::config::TrayNetMeterStyle::LiveThroughputText;
        cfg.w_tray.audio_style = crate::config::TrayAudioMeterStyle::VolumePercentText;
        cfg.w_tray.battery_style = crate::config::TrayBatteryMeterStyle::PercentOnly;
        cfg.mac_dock_pinned = (0..17)
            .map(|i| crate::config::AppShortcut {
                name: format!("App{}", i),
                path: format!(r"C:\Windows\System32\app{}.exe", i),
                offset_x: 0,
                offset_y: 0,
            })
            .collect();

        // 1. Text-mode tray cluster reserves wider span than icon-only mode when uncrowded
        let mut icon_only_cfg = cfg.clone();
        icon_only_cfg.w_tray.net_style = crate::config::TrayNetMeterStyle::SignalBars;
        icon_only_cfg.w_tray.audio_style = crate::config::TrayAudioMeterStyle::SpeakerGlyph;
        icon_only_cfg.w_tray.battery_style = crate::config::TrayBatteryMeterStyle::HorizontalCell;
        let span_text = tray_cluster_slot_span_cfg(false, 54.0, true, &cfg, 1.5);
        let span_icon = tray_cluster_slot_span_cfg(false, 54.0, true, &icon_only_cfg, 1.5);
        assert!(
            span_text > span_icon + 20.0,
            "Text tray widgets must reserve extra horizontal column width ({} vs {})",
            span_text,
            span_icon
        );

        // 2. Crowded 1920x1200 @ 150% DPI (1280 logical px) simulation matching user config
        let mut eng = MacDockEngine::new(HINSTANCE::default());
        assert!(eng.ensure_graphics());
        eng.tray_bat_pct = Some(66);
        eng.tray_vol_pct = 46;
        eng.rebuild_slots(&cfg);
        let mut pane = DockMonitorPane::new(RECT { left: 0, top: 0, right: 1920, bottom: 1200 }, true);
        pane.hwnd = HWND(1 as *mut c_void);
        pane.dpi_u = 1.5;
        pane.window_shown = true;
        pane.dock_inited = true;
        pane.slide_t = 1.0;

        let t0 = Instant::now();
        eng.tick_pane(&mut pane, &cfg, POINT { x: 960, y: 100 }, true, 0.016, t0);
        let eff_u = pane.dpi_u;
        let max_expected_span = 1920.0 - 16.0 * eff_u + 1.0;
        assert!(
            pane.last_dock_span <= max_expected_span,
            "last_dock_span {} exceeded max_expected_span {} (dpi_u={})",
            pane.last_dock_span,
            max_expected_span,
            eff_u
        );

        // Tray font must scale to fit TrayStatusCluster without using giant Clock font!
        let tray_idx = eng
            .slots
            .iter()
            .position(|s| matches!(s, DockSlotKind::TrayStatusCluster))
            .expect("tray slot");
        let clk_idx = eng
            .slots
            .iter()
            .position(|s| matches!(s, DockSlotKind::ClockModule { .. }))
            .expect("clock slot");
        let tray_r = pane.layout[tray_idx].slot_rect;
        let clk_r = pane.layout[clk_idx].slot_rect;
        assert!(
            tray_r.right <= clk_r.left + 0.05,
            "Tray slot must never overlap Clock slot ({:?} vs {:?})",
            tray_r,
            clk_r
        );
        eng.ensure_tray_text_format(
            tray_r.right - tray_r.left,
            tray_r.bottom - tray_r.top,
            3,
            false,
            1.5,
        );
        let tray_fs = unsafe { eng.tf_tray.as_ref().expect("tf_tray").GetFontSize() };
        assert!(
            tray_fs >= 12.0 && tray_fs <= 21.0,
            "Tray text font must stay bounded at 96px/150%DPI (got {})",
            tray_fs
        );

        // Hover at 250% max magnification must pop hovered icon substantially above 1.24x
        let app_rest_w = pane.layout[3].slot_rect.right - pane.layout[3].slot_rect.left;
        let rest_ico = pane.layout[3].icon_size;
        assert!(
            rest_ico >= 58.0,
            "Trimming excess Clock/Tray bloat must preserve generous app icon size (got {})",
            rest_ico
        );
        let hov_pt = POINT {
            x: pane.canvas_rect.left + pane.layout[3].center_x.round() as i32,
            y: (pane.shelf_rect.top + pane.shelf_rect.bottom) / 2,
        };
        for f in 1..=35 {
            eng.tick_pane(
                &mut pane,
                &cfg,
                hov_pt,
                true,
                0.016,
                t0 + Duration::from_millis(f * 16),
            );
        }
        assert!(
            pane.layout[3].icon_size > app_rest_w * 1.45,
            "250% max mag must zoom hovered icon well past 1.24x cap ({} vs base {})",
            pane.layout[3].icon_size,
            app_rest_w
        );

        // Quick Settings ControlCenter dims & layout provide ample space for full text
        let (cc_w, cc_h, _pad) = crate::dock_themes::top_bar_popover_dims(TopBarPopoverKind::ControlCenter);
        assert!(cc_w >= 360.0 && cc_h >= 320.0);

        // 3. Super Taskbar (Hearth Inferno FullEdgeTaskbar) at 96px + 250% max mag must zoom cleanly
        //    even when crowded on 1920x1200@150%, AND reserve work-area matching shrunk shelf height!
        let mut st_cfg = cfg.clone();
        st_cfg.apply_taskbar_theme_preset(TaskbarTheme::HoverInferno);
        st_cfg.mac_dock_enabled = true;
        st_cfg.mac_dock_hide = MacDockHideMode::AlwaysVisible;
        st_cfg.pill_mode = crate::config::PillMode::FullBar;
        st_cfg.mac_dock_icon_size = 96;
        st_cfg.mac_dock_mag_pct = 250;
        st_cfg.tb_hover_react = true;
        st_cfg.w_apps.label_mode = crate::config::DockRunningLabelMode::IconOnly;
        eng.rebuild_slots(&st_cfg);
        let mut st_pane = DockMonitorPane::new(RECT { left: 0, top: 0, right: 1920, bottom: 1200 }, true);
        st_pane.hwnd = HWND(1 as *mut c_void);
        st_pane.dpi_u = 1.5;
        st_pane.window_shown = true;
        st_pane.dock_inited = true;
        st_pane.slide_t = 1.0;
        eng.tick_pane(&mut st_pane, &st_cfg, POINT { x: 960, y: 100 }, true, 0.016, t0);
        let app_i = eng
            .slots
            .iter()
            .position(|s| matches!(s, DockSlotKind::PinnedApp { .. }))
            .expect("pinned app");
        let st_rest_w = st_pane.layout[app_i].slot_rect.right - st_pane.layout[app_i].slot_rect.left;
        let st_rest_ico = st_pane.layout[app_i].icon_size;
        let st_hov_pt = POINT {
            x: st_pane.canvas_rect.left + st_pane.layout[app_i].center_x.round() as i32,
            y: (st_pane.shelf_rect.top + st_pane.shelf_rect.bottom) / 2,
        };
        for f in 1..=35 {
            eng.tick_pane(
                &mut st_pane,
                &st_cfg,
                st_hov_pt,
                true,
                0.016,
                t0 + Duration::from_millis(f * 16),
            );
        }
        assert!(
            st_pane.layout[app_i].icon_size >= st_rest_ico * 1.75
                && st_pane.layout[app_i].icon_size > st_rest_w * 1.70,
            "Hearth Inferno Super Taskbar at 96px + 250% must zoom cleanly (got {} vs rest_ico={} rest_w={})",
            st_pane.layout[app_i].icon_size,
            st_rest_ico,
            st_rest_w
        );
        eng.panes.push(st_pane);
        let res_st = eng.peek_work_area_reserves(&st_cfg);
        assert_eq!(res_st.len(), 1);
        assert!(
            res_st[0].2 < 130,
            "Crowded Super Taskbar reserve ({}) must match shrunk eff_shelf_cross, leaving no dead wallpaper gap",
            res_st[0].2
        );
        eng.panes.clear();
    }

    #[test]
    fn tray_overflow_front_cutout_wells_and_live_transparent_holes() {
        let ov_rc = RECT {
            left: 1000,
            top: 900,
            right: 1220, // 220px wide (5 columns * 40px + 10px margin each side)
            bottom: 1000, // 100px tall (2 rows * 40px + 10px margin each side)
        };
        let mut btn_rects = Vec::new();
        // Add container noise + offscreen noise + duplicate inner child that must be ignored
        btn_rects.push(ov_rc);
        btn_rects.push(RECT { left: 950, top: 910, right: 990, bottom: 950 });
        for idx in 0..9 {
            let col = idx % 5;
            let row = idx / 5;
            let l = 1010 + col * 40;
            let t = 910 + row * 40;
            btn_rects.push(RECT {
                left: l,
                top: t,
                right: l + 40,
                bottom: t + 40,
            });
        }
        // Nested child duplicate inside icon 0
        btn_rects.push(RECT {
            left: 1014,
            top: 914,
            right: 1046,
            bottom: 946,
        });

        let wells = compute_tray_overflow_cutout_wells(ov_rc, &btn_rects, 1.0);
        assert_eq!(wells.len(), 9, "Must produce 9 unique icon cutout wells");
        assert!(wells[0].left >= 12.0 && wells[0].right <= 48.0);
        assert!((wells[0].right - wells[0].left - (wells[0].bottom - wells[0].top)).abs() < 0.5);

        let w = ov_rc.right - ov_rc.left;
        let h = ov_rc.bottom - ov_rc.top;
        let mut bits = vec![0u8; (w as usize) * (h as usize) * 4];
        render_tray_overflow_front_bits(
            &mut bits,
            w,
            h,
            &wells,
            (238, 244, 252),
            (180, 198, 224),
            true,
            1.0,
        );

        let px_alpha = |x: i32, y: i32| -> u8 {
            bits[((y * w + x) * 4 + 3) as usize]
        };

        // Center of every live cutout well must be 100% transparent (alpha == 0)
        for (idx, well) in wells.iter().enumerate() {
            let cx = ((well.left + well.right) * 0.5).round() as i32;
            let cy = ((well.top + well.bottom) * 0.5).round() as i32;
            assert_eq!(
                px_alpha(cx, cy),
                0,
                "Center of live icon well {} ({}, {}) must be transparent",
                idx,
                cx,
                cy
            );
        }

        // Divider between icon 0 and icon 1 (`x = 50, y = 30`) and unused 10th slot (`x = 190, y = 70`)
        // must be cleanly covered by our front glass bar (high opacity!)
        assert!(
            px_alpha(50, 30) >= 220,
            "Divider between icon wells must be opaque glass (got {})",
            px_alpha(50, 30)
        );
        assert!(
            px_alpha(190, 70) >= 220,
            "Unused trailing empty slot must be cleanly covered by front bar (got {})",
            px_alpha(190, 70)
        );
        // Outer rounded corner pixel (0, 0) must stay transparent
        assert_eq!(px_alpha(0, 0), 0);
    }

    #[test]
    fn tray_overflow_fade_sync_and_instant_dismiss_on_menu_or_unload() {
        // 1. Immediate reveal once icon wells are discovered and confirm-stable (<= 24ms max);
        //    stay hidden when UIA has not yet populated buttons.
        assert_eq!(tray_overflow_fade_alpha(0, 1, true, None), 0);
        assert_eq!(tray_overflow_fade_alpha(6, 2, true, None), 255);
        assert_eq!(tray_overflow_fade_alpha(24, 1, true, None), 255);
        assert_eq!(tray_overflow_fade_alpha(120, 2, false, None), 0);
        assert_eq!(tray_overflow_fade_alpha(8, 2, true, Some(8)), 255);

        // 2. Keep overlay visible while Explorer overflow window remains open, including across
        //    right-click #32768 context menus or transient UIA empty polls during XAML relayout.
        assert!(!should_hide_tray_overflow_overlay(true, true, true, 0, false, 11, true, 500));
        assert!(!should_hide_tray_overflow_overlay(true, true, false, 5, false, 11, true, 500));
        assert!(!should_hide_tray_overflow_overlay(true, true, false, 5, true, 11, true, 500));
        assert!(!should_hide_tray_overflow_overlay(true, true, true, 0, false, 0, true, 500));

        // 3. Dismiss instantly when Explorer closes or cloaks its overflow window.
        assert!(should_hide_tray_overflow_overlay(false, true, false, 1, false, 11, true, 500));
        assert!(should_hide_tray_overflow_overlay(false, true, false, 1, false, 0, true, 500));
    }

    #[test]
    fn magnified_icon_side_click_hits_topmost_hovered_app_not_neighbor() {
        let make_slot = |idx: usize, cx: f32, cy: f32, ico: f32| DockLayoutSlot {
            slot_idx: idx,
            is_divider: false,
            is_spacer: false,
            center_x: cx,
            center_y: cy,
            icon_size: ico,
            slot_rect: D2D_RECT_F {
                left: cx - 22.0,
                top: cy - 22.0,
                right: cx + 22.0,
                bottom: cy + 22.0,
            },
            hit_rect: D2D_RECT_F {
                left: cx - ico * 0.5 - 2.0,
                top: cy - ico * 0.5 - 2.0,
                right: cx + ico * 0.5 + 2.0,
                bottom: cy + ico * 0.5 + 2.0,
            },
            label: format!("App{}", idx),
            inline_text: String::new(),
            inline_alpha: 0.0,
            dot_count: 1,
            has_windows: true,
            is_active: false,
            is_flashing: false,
        };
        // Calculator (idx 0, base 40px) | CapCut (idx 1, hovered 250% = 100px!) | IDM (idx 2, base 40px)
        let layout = vec![
            make_slot(0, 100.0, 80.0, 40.0),
            make_slot(1, 148.0, 62.0, 100.0),
            make_slot(2, 196.0, 80.0, 40.0),
        ];
        // Left side of CapCut overlaps Calculator's hit_rect (x=112, y=80) -> MUST hit CapCut (idx 1)
        assert_eq!(pick_topmost_dock_slot_hit(&layout, Some(1), 112.0, 80.0), Some(1));
        // Right side of CapCut overlaps IDM's hit_rect (x=184, y=80) -> MUST hit CapCut (idx 1)
        assert_eq!(pick_topmost_dock_slot_hit(&layout, Some(1), 184.0, 80.0), Some(1));
        // Far left strictly on Calculator (x=86, y=80) -> hits Calculator (idx 0)
        assert_eq!(pick_topmost_dock_slot_hit(&layout, Some(1), 86.0, 80.0), Some(0));
    }

    #[test]
    fn tray_overflow_pixel_capture_eliminates_dark_box_and_tints_white_mono_icons() {
        let w = 100;
        let h = 60;
        let ov_rc = RECT { left: 0, top: 0, right: w, bottom: h };
        let btns = [
            RECT { left: 10, top: 10, right: 50, bottom: 50 }, // cell 0: colorful blue icon
            RECT { left: 50, top: 10, right: 90, bottom: 50 }, // cell 1: white monochrome icon
        ];
        let wells = compute_tray_overflow_cutout_wells(ov_rc, &btns, 1.0);
        assert_eq!(wells.len(), 2);
        // Tight icon-only fallback width (~18.5px, NOT ~32px black box)
        assert!((wells[0].right - wells[0].left) <= 22.0);

        // Build synthetic dark-mode Explorer capture (#242424 native background)
        let mut cap = vec![0u8; (w * h * 4) as usize];
        for p in cap.chunks_exact_mut(4) {
            p[0] = 36;
            p[1] = 36;
            p[2] = 36;
            p[3] = 255;
        }
        // Cell 0 center (30,30): 8x8 blue Bluetooth icon
        for y in 26..34 {
            for x in 26..34 {
                let o = ((y * w + x) * 4) as usize;
                cap[o] = 240;
                cap[o + 1] = 120;
                cap[o + 2] = 20;
            }
        }
        // Cell 1 center (70,30): 8x8 white monochrome USB icon
        for y in 26..34 {
            for x in 66..74 {
                let o = ((y * w + x) * 4) as usize;
                cap[o] = 245;
                cap[o + 1] = 245;
                cap[o + 2] = 245;
            }
        }

        let mut out = vec![0u8; (w * h * 4) as usize];
        render_tray_overflow_front_bits_with_capture(
            &mut out,
            Some(&cap),
            w,
            h,
            &wells,
            (244, 247, 252),
            (196, 206, 224),
            true,
            1.0,
        );
        let px = |x: i32, y: i32| -> (u8, u8, u8, u8) {
            let o = ((y * w + x) * 4) as usize;
            (out[o + 2], out[o + 1], out[o], out[o + 3])
        };
        // Cell 0 dark padding right beside icon (x=21, y=30) MUST be covered by white glass (NOT transparent black box!)
        assert!(px(21, 30).3 >= 230, "Dark cell padding around icon must be covered by glass");
        // Cell 0 colorful icon center (x=30, y=30) MUST be transparent so live icon shines through
        assert_eq!(px(30, 30).3, 0, "Colorful icon glyph must punch transparent hole");
        // Cell 1 white monochrome icon on light glass MUST be tinted dark ink on our front surface
        let (mr, mg, mb, ma) = px(70, 30);
        assert!(ma >= 220 && mr < 90 && mg < 90 && mb < 100, "White mono icon on light glass must render crisp dark ink");
    }

    #[test]
    fn dock_glass_menu_theme_propagates_font_color_and_size() {
        let mut cfg = AppConfig::default();
        cfg.w_apps.label_font_size_px = 16;
        cfg.w_apps.custom_font_rgb = Some(0xF5D061);
        cfg.w_shelf.custom_bg_rgb = Some(0x142A1E); // dark green dock
        let th = compute_dock_glass_menu_theme(&cfg);
        assert_eq!(th.bg_rgb, Some((0x14, 0x2A, 0x1E)));
        assert_eq!(th.font_rgb, Some((0xF5, 0xD0, 0x61)));
        assert_eq!(th.font_size_px, 16.0);
    }
}
