use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

static MF_CALL_DEPTH: AtomicU32 = AtomicU32::new(0);
static WP_OS_EXIT: AtomicBool = AtomicBool::new(false);

struct MfCallGuard;

impl MfCallGuard {
    fn enter() -> Self {
        MF_CALL_DEPTH.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for MfCallGuard {
    fn drop(&mut self) {
        MF_CALL_DEPTH.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Balances `CoInitializeEx` / `CoUninitialize` cleanly on both UI and worker threads.
struct ComInitGuard {
    should_uninit: bool,
}

impl ComInitGuard {
    unsafe fn enter() -> Self {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // S_OK (0) or S_FALSE (1) incremented this thread's COM init count and require CoUninitialize.
        Self {
            should_uninit: hr.0 == 0 || hr.0 == 1,
        }
    }
}

impl Drop for ComInitGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

use windows::core::{implement, w, BOOL, BSTR, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, COLORREF, GENERIC_READ, HANDLE, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, RECT,
    SIZE, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11Multithread, ID3D11Resource, ID3D11Texture2D,
    ID3D11VideoDevice, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_IMMUTABLE,
    D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_UNSPECIFIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIDevice, IDXGIDevice3, IDXGIFactory1, IDXGIFactory2,
    IDXGISwapChain1, IDXGISwapChain2, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MWA_NO_ALT_ENTER,
    DXGI_PRESENT, DXGI_PRESENT_TEST, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_BACK_BUFFER,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint,
    EnumDisplayMonitors, EnumDisplaySettingsW, GetDIBits, GetMonitorInfoW, GetObjectW,
    InvalidateRect, MonitorFromPoint, RedrawWindow, SelectObject, SetStretchBltMode, StretchBlt,
    UpdateWindow, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DEVMODEW, DIB_RGB_COLORS,
    ENUM_CURRENT_SETTINGS, HALFTONE, HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW,
    SRCCOPY,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICBitmapTransformFlipHorizontal, WICBitmapTransformFlipVertical, WICBitmapTransformOptions,
    WICBitmapTransformRotate180, WICBitmapTransformRotate270, WICBitmapTransformRotate90,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFAttributes, IMFDXGIDeviceManager, IMFMediaEngine,
    IMFMediaEngineClassFactory, IMFMediaEngineNotify, IMFMediaEngineNotify_Impl,
    MFCreateAttributes, MFCreateDXGIDeviceManager, MFShutdown, MFStartup, MFVideoNormalizedRect,
    MF_API_VERSION, MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_DXGI_MANAGER,
    MF_MEDIA_ENGINE_EVENT_ENDED, MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY,
    MF_MEDIA_ENGINE_EVENT_LOADEDDATA, MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
};
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantClear, PropVariantToUInt16, PROPVARIANT,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_TERMINATE,
};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows, FindWindowExW, FindWindowW,
    GetLayeredWindowAttributes, GetParent, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, KillTimer, PostMessageW,
    RegisterClassExW, SendMessageTimeoutW, SetLayeredWindowAttributes, SetParent, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, GWL_EXSTYLE, GWL_STYLE,
    GW_HWNDNEXT, HWND_BOTTOM, HWND_TOP, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, SMTO_NORMAL,
    SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_SIZE,
    WM_TIMER, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use crate::config::{
    cache_wallpaper_locally, is_static_image_wallpaper_path, to_wide, AppConfig,
    LiveWallpaperTheme, WallpaperFpsCap,
};
use crate::live_wallpaper_shaders::{LiveShaderRenderer, LiveShaderStepConfig};

const WM_WP_EVENT: u32 = 0x8000 + 301;
const WM_WP_STATIC_READY: u32 = 0x8000 + 302;
const WM_WP_PUMP: u32 = 0x8000 + 303;
const TIMER_WP_FRAME: usize = 301;
const TIMER_WP_STATIC_RETRY: usize = 302;
const DXGI_STATUS_OCCLUDED_HR: i32 = 0x087A_0001u32 as i32;
const DXGI_ERROR_DEVICE_REMOVED_HR: i32 = 0x887A_0005u32 as i32;
const DXGI_ERROR_DEVICE_RESET_HR: i32 = 0x887A_0007u32 as i32;

#[inline]
pub(crate) fn is_dxgi_device_lost_hr(hr: i32) -> bool {
    hr == DXGI_ERROR_DEVICE_REMOVED_HR || hr == DXGI_ERROR_DEVICE_RESET_HR
}
const DXGI_ERROR_WAS_STILL_DRAWING_HR: i32 = 0x887A_000Au32 as i32;

/// Tracks whether live video wallpaper playback is using full D3D11/DXVA hardware decode
/// or fell back to CPU software decode / WARP software rendering.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VideoDecodeMode {
    Unknown,
    HardwareDxva,
    SoftwareCpu,
    WarpSoftware,
}

impl Default for VideoDecodeMode {
    fn default() -> Self {
        Self::Unknown
    }
}

impl VideoDecodeMode {
    pub fn is_software_fallback(&self) -> bool {
        matches!(self, Self::SoftwareCpu | Self::WarpSoftware)
    }

    pub fn badge_label(&self) -> &'static str {
        match self {
            Self::HardwareDxva => "DXVA HARDWARE",
            Self::SoftwareCpu => "CPU FALLBACK (NO DXVA)",
            Self::WarpSoftware => "WARP SOFTWARE GPU",
            Self::Unknown => "HARDWARE DECODER",
        }
    }

    pub fn warning_pill_text(&self) -> Option<&'static str> {
        match self {
            Self::SoftwareCpu => {
                Some("⚠ No DXVA HW decode — use H.264 MP4 or install HEVC/AV1 codec")
            }
            Self::WarpSoftware => {
                Some("⚠ WARP software GPU fallback — update display drivers for smooth FPS")
            }
            _ => None,
        }
    }
}

/// Pure double-buffered FIFO tracker for async `64x36` Chameleon staging texture readbacks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct AsyncPaletteSlots {
    in_flight: [bool; 2],
    smooth: [bool; 2],
    write_slot: usize,
}

impl AsyncPaletteSlots {
    fn acquire_write_slot(&self) -> Option<usize> {
        if !self.in_flight[self.write_slot] {
            Some(self.write_slot)
        } else {
            let alt = self.write_slot ^ 1;
            if !self.in_flight[alt] {
                Some(alt)
            } else {
                None
            }
        }
    }

    fn mark_submitted(&mut self, slot: usize, smooth: bool) {
        let s = slot & 1;
        self.in_flight[s] = true;
        self.smooth[s] = smooth;
        self.write_slot = s ^ 1;
    }

    /// Returns the oldest submitted slot `(slot_idx, smooth)` waiting for non-blocking `Map(DO_NOT_WAIT)`.
    fn oldest_in_flight(&self) -> Option<(usize, bool)> {
        if self.in_flight[self.write_slot] {
            Some((self.write_slot, self.smooth[self.write_slot]))
        } else {
            let alt = self.write_slot ^ 1;
            if self.in_flight[alt] {
                Some((alt, self.smooth[alt]))
            } else {
                None
            }
        }
    }

    fn mark_completed(&mut self, slot: usize) {
        self.in_flight[slot & 1] = false;
    }

    fn any_in_flight(&self) -> bool {
        self.in_flight[0] || self.in_flight[1]
    }

    fn reset(&mut self) {
        self.in_flight = [false, false];
        self.smooth = [false, false];
        self.write_slot = 0;
    }
}

fn query_primary_monitor_refresh_hz() -> u32 {
    unsafe {
        let mut dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm).as_bool()
            && dm.dmDisplayFrequency >= 24
            && dm.dmDisplayFrequency <= 360
        {
            return dm.dmDisplayFrequency;
        }
    }
    60
}

/// Computes the target pacer interval in microseconds matching monitor refresh rate & FPS cap.
fn compute_target_frame_interval_us(fps_cap: WallpaperFpsCap, monitor_hz: u32) -> u64 {
    let hz = monitor_hz.clamp(24, 240) as u64;
    match fps_cap {
        WallpaperFpsCap::Fps30 => 33_333,
        WallpaperFpsCap::Fps60 => 1_000_000 / hz.min(60),
    }
}

/// Computes the effective pacer interval honoring the user's explicit 60 / 30 FPS cap verbatim.
fn compute_effective_pacer_interval_us(
    fps_cap: WallpaperFpsCap,
    monitor_hz: u32,
    _interactive_yield: bool,
) -> u64 {
    compute_target_frame_interval_us(fps_cap, monitor_hz)
}

/// Computes how long a paused, maximized-covered video holds its `IMFMediaEngine` before
/// dropping ONLY the heavyweight Media Foundation decoder/surface pool while keeping the
/// warm D3D11 Flip-Model SwapChain & frozen last frame visible (zero blanking).
pub(crate) fn compute_cover_reclaim_delay_ms(
    trim_on_pause: bool,
    native_video_w: u32,
    native_video_h: u32,
) -> u64 {
    if trim_on_pause {
        4_000
    } else if native_video_w >= 2560 || native_video_h >= 1440 {
        // 4K / UHD videos hold 300-500 MB of MF/DXVA surfaces: auto-reclaim after 8s covered
        8_000
    } else {
        15_000
    }
}

/// Minimum interval between GPU `Present()` calls when a hard FPS cap is selected, with
/// generous scheduling-jitter tolerance so normal UI-thread wakeup drift on 60Hz/120Hz
/// displays never halves 60 FPS down to 30 FPS while still strictly enforcing the cap.
fn compute_min_present_interval_us(fps_cap: WallpaperFpsCap) -> u64 {
    match fps_cap {
        WallpaperFpsCap::Fps60 => 13_500,
        WallpaperFpsCap::Fps30 => 29_000,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StaticLoadState {
    Idle,
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PresentOutcome {
    Presented,
    Occluded,
    Failed,
}

struct StaticLoadRequest {
    gen: u64,
    path: String,
    target_w: u32,
    target_h: u32,
    wp_hwnd_raw: usize,
    notify_hwnd_raw: usize,
    notify_msg: u32,
    cache_locally: bool,
}

struct StaticLoadResult {
    gen: u64,
    req_path: String,
    cached_path: String,
    frame: Option<(Vec<u8>, u32, u32, Vec<u8>)>,
}

struct PendingStaticFrame {
    bgra: Vec<u8>,
    w: u32,
    h: u32,
}

#[implement(IMFMediaEngineNotify)]
struct WallpaperNotifyCallback {
    hwnd: HWND,
}

impl IMFMediaEngineNotify_Impl for WallpaperNotifyCallback_Impl {
    fn EventNotify(&self, event: u32, _param1: usize, _param2: u32) -> windows::core::Result<()> {
        if !self.hwnd.0.is_null() {
            let ev = event as i32;
            if ev == MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY.0
                || ev == MF_MEDIA_ENGINE_EVENT_LOADEDDATA.0
                || ev == MF_MEDIA_ENGINE_EVENT_ENDED.0
            {
                unsafe {
                    let _ = PostMessageW(Some(self.hwnd), WM_WP_EVENT, WPARAM(event as usize), LPARAM(0));
                }
            }
        }
        Ok(())
    }
}

enum HostPlacement {
    /// Win11 24H2/26H2 RaisedDesktop: `Progman` holds both `SHELLDLL_DefView` and a child `WorkerW`.
    /// `worker_split_ready` is true only once `Progman`'s child `WorkerW` exists so `SHELLDLL_DefView`
    /// is layered/transparent instead of painting the native Windows wallpaper opaquely on top.
    ProgmanChild {
        progman: HWND,
        after_defview: HWND,
        worker_split_ready: bool,
    },
    WorkerWChild(HWND),
    DesktopFallback,
}

unsafe fn find_toplevel_worker_behind_defview() -> Option<HWND> {
    let mut found_worker = HWND::default();
    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        crate::diagnostics::guard_ffi(
            "video_wallpaper::find_worker_enum_cb",
            || windows::core::BOOL(1),
            || {
                if let Ok(dv) = FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), PCWSTR::null()) {
                    if !dv.0.is_null() {
                        if let Ok(worker) = FindWindowExW(None, Some(hwnd), w!("WorkerW"), PCWSTR::null()) {
                            if !worker.0.is_null() {
                                *(lparam.0 as *mut HWND) = worker;
                                return windows::core::BOOL(0);
                            }
                        }
                    }
                }
                windows::core::BOOL(1)
            },
        )
    }
    let _ = EnumWindows(Some(enum_cb), LPARAM(&mut found_worker as *mut _ as isize));
    if found_worker.0.is_null() {
        None
    } else {
        Some(found_worker)
    }
}

unsafe fn find_worker_behind_defview() -> HostPlacement {
    let Ok(progman) = FindWindowW(w!("Progman"), w!("Program Manager")) else {
        return HostPlacement::DesktopFallback;
    };
    if progman.0.is_null() {
        return HostPlacement::DesktopFallback;
    }

    // 1. Win11 24H2/26H2 RaisedDesktop: Progman holds BOTH SHELLDLL_DefView and a child WorkerW
    // once 0x052C has split the desktop wallpaper composition layer.
    let defview = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null())
        .unwrap_or_default();
    let child_worker = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null())
        .unwrap_or_default();
    if !defview.0.is_null() && !child_worker.0.is_null() {
        return HostPlacement::ProgmanChild {
            progman,
            after_defview: defview,
            worker_split_ready: true,
        };
    }

    // 2. Pre-24H2 Windows: SHELLDLL_DefView in top-level WorkerW + trailing WorkerW sibling.
    if let Some(worker) = find_toplevel_worker_behind_defview() {
        return HostPlacement::WorkerWChild(worker);
    }

    // 3. Cold boot / fresh Explorer: spawn the WorkerW wallpaper layer before attaching.
    let mut result: usize = 0;
    let _ = SendMessageTimeoutW(
        progman,
        0x052C,
        WPARAM(0xD),
        LPARAM(0x1),
        SMTO_NORMAL,
        250,
        Some(&mut result),
    );

    let mut defview_after = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null())
        .unwrap_or_default();
    let mut worker_after = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null())
        .unwrap_or_default();
    // On fresh Windows 11 24H2/26H2 cold boot, Explorer can take ~50-200ms after `0x052C(0xD, 1)`
    // to materialize Progman's child `WorkerW`. Poll briefly before falling back to legacy `0x052C(0, 0)`.
    if !defview_after.0.is_null() && worker_after.0.is_null() && find_toplevel_worker_behind_defview().is_none() {
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(20));
            worker_after = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null())
                .unwrap_or_default();
            if !worker_after.0.is_null() || find_toplevel_worker_behind_defview().is_some() {
                break;
            }
        }
    }
    if !defview_after.0.is_null() && worker_after.0.is_null() && find_toplevel_worker_behind_defview().is_none() {
        // Retry with legacy 0x052C(0, 0) and poll if Explorer hasn't finalized the split yet.
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0),
            LPARAM(0),
            SMTO_NORMAL,
            250,
            Some(&mut result),
        );
        for _ in 0..8 {
            worker_after = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null())
                .unwrap_or_default();
            if !worker_after.0.is_null() || find_toplevel_worker_behind_defview().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        defview_after = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null())
            .unwrap_or_default();
    }

    if !defview_after.0.is_null() && !worker_after.0.is_null() {
        return HostPlacement::ProgmanChild {
            progman,
            after_defview: defview_after,
            worker_split_ready: true,
        };
    }
    if let Some(worker) = find_toplevel_worker_behind_defview() {
        return HostPlacement::WorkerWChild(worker);
    }
    if !defview_after.0.is_null() {
        return HostPlacement::ProgmanChild {
            progman,
            after_defview: defview_after,
            worker_split_ready: false,
        };
    }
    HostPlacement::DesktopFallback
}

pub fn pick_video_file(owner: HWND) -> Option<String> {
    let mut buf = vec![0u16; 520];
    let filter = to_wide(
        "All Wallpapers (*.mp4;*.mkv;*.webm;*.mov;*.avi;*.png;*.jpg;*.jpeg;*.webp;*.bmp)\0\
         *.mp4;*.mkv;*.webm;*.mov;*.avi;*.png;*.jpg;*.jpeg;*.webp;*.bmp\0\
         Video Files (*.mp4;*.mkv;*.webm;*.mov;*.avi)\0*.mp4;*.mkv;*.webm;*.mov;*.avi\0\
         Image Files (*.png;*.jpg;*.jpeg;*.webp;*.bmp)\0*.png;*.jpg;*.jpeg;*.webp;*.bmp\0\
         All Files (*.*)\0*.*\0",
    );
    let title = to_wide("Select Video or Image Wallpaper");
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
            return Some(s);
        }
    }
    None
}

pub fn pick_audio_file(owner: HWND) -> Option<String> {
    let mut buf = vec![0u16; 520];
    let filter = to_wide(
        "Audio & Music Files (*.mp3;*.wav;*.m4a;*.aac;*.flac;*.wma)\0\
         *.mp3;*.wav;*.m4a;*.aac;*.flac;*.wma\0\
         All Files (*.*)\0*.*\0",
    );
    let title = to_wide("Select Custom Ambient Music or Song (MP3 / WAV / M4A / FLAC)");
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
            return Some(s);
        }
    }
    None
}

/// Computes an aspect-fill center crop rectangle `(x, y, cw, ch)` inside `(src_w, src_h)`
/// matching the aspect ratio of `(dst_w, dst_h)`.
fn compute_aspect_fill_crop(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> (u32, u32, u32, u32) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return (0, 0, src_w.max(1), src_h.max(1));
    }
    let sa = src_w as f64 / src_h as f64;
    let da = dst_w as f64 / dst_h as f64;
    if (sa - da).abs() < 0.01 {
        (0, 0, src_w, src_h)
    } else if sa > da {
        let cw = ((src_h as f64 * da).round() as u32).clamp(1, src_w);
        let x = (src_w - cw) / 2;
        (x, 0, cw, src_h)
    } else {
        let ch = ((src_w as f64 / da).round() as u32).clamp(1, src_h);
        let y = (src_h - ch) / 2;
        (0, y, src_w, ch)
    }
}

/// Bilinear aspect-fill resampler from top-down BGRA source to top-down opaque BGRA destination.
fn resample_bgra_aspect_fill(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> Vec<u8> {
    let mut out = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return out;
    }
    if src.len() < (src_w as usize) * (src_h as usize) * 4 {
        return out;
    }
    let (cx, cy, cw, ch) = compute_aspect_fill_crop(src_w, src_h, dst_w, dst_h);
    let sx_scale = cw as f32 / dst_w as f32;
    let sy_scale = ch as f32 / dst_h as f32;
    let max_x = (src_w - 1) as f32;
    let max_y = (src_h - 1) as f32;

    for dy in 0..dst_h {
        let fy = (cy as f32 + (dy as f32 + 0.5) * sy_scale - 0.5).clamp(0.0, max_y);
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(src_h - 1);
        let wy = fy - y0 as f32;
        let wy0 = 1.0 - wy;
        let row0 = (y0 * src_w) as usize;
        let row1 = (y1 * src_w) as usize;
        let dst_row = (dy * dst_w) as usize;

        for dx in 0..dst_w {
            let fx = (cx as f32 + (dx as f32 + 0.5) * sx_scale - 0.5).clamp(0.0, max_x);
            let x0 = fx.floor() as u32;
            let x1 = (x0 + 1).min(src_w - 1);
            let wx = fx - x0 as f32;
            let wx0 = 1.0 - wx;

            let i00 = (row0 + x0 as usize) * 4;
            let i10 = (row0 + x1 as usize) * 4;
            let i01 = (row1 + x0 as usize) * 4;
            let i11 = (row1 + x1 as usize) * 4;
            let di = (dst_row + dx as usize) * 4;

            for c in 0..3 {
                let top = src[i00 + c] as f32 * wx0 + src[i10 + c] as f32 * wx;
                let bot = src[i01 + c] as f32 * wx0 + src[i11 + c] as f32 * wx;
                out[di + c] = (top * wy0 + bot * wy).round().clamp(0.0, 255.0) as u8;
            }
            out[di + 3] = 255;
        }
    }
    out
}

/// Maps EXIF orientation tag (1..=8) to WIC flip/rotate transform options.
/// WIC applies rotation before flip, so 5 (Transpose) = Rotate90 | FlipHorizontal
/// and 7 (Transverse) = Rotate270 | FlipHorizontal.
fn exif_orientation_to_wic_transform(orient: u16) -> Option<WICBitmapTransformOptions> {
    match orient {
        2 => Some(WICBitmapTransformFlipHorizontal),
        3 => Some(WICBitmapTransformRotate180),
        4 => Some(WICBitmapTransformFlipVertical),
        5 => Some(WICBitmapTransformOptions(
            WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0,
        )),
        6 => Some(WICBitmapTransformRotate90),
        7 => Some(WICBitmapTransformOptions(
            WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0,
        )),
        8 => Some(WICBitmapTransformRotate270),
        _ => None,
    }
}

/// Fast in-memory 64x36 BGRA downsample from an already-decoded wallpaper buffer so Chameleon
/// wallpaper palette matching never decodes the image file a second time via WIC.
fn downsample_bgra_for_palette(bgra: &[u8], w: u32, h: u32) -> Vec<u8> {
    resample_bgra_aspect_fill(bgra, w, h, 64, 36)
}

/// Decodes a static image file via WIC directly to an aspect-fill opaque BGRA buffer `(out_w, out_h)`.
/// Applies EXIF orientation when present and converts to `32bppBGRA` *before* clipping/scaling so
/// indexed PNGs, CMYK JPEGs, 16-bit images, and WebP files never fail `IWICBitmapScaler`.
fn decode_image_via_wic_bgra(path: &str, out_w: u32, out_h: u32) -> Option<Vec<u8>> {
    if out_w == 0 || out_h == 0 || !Path::new(path).is_file() {
        return None;
    }
    unsafe {
        let _com = ComInitGuard::enter();
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wide = to_wide(path);
        let dec = wic
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = dec.GetFrame(0).ok()?;

        // Apply EXIF orientation if present (portrait/rotated camera photos).
        let mut orient_opt: Option<WICBitmapTransformOptions> = None;
        if let Ok(reader) = frame.GetMetadataQueryReader() {
            for query in [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")] {
                let mut pv = PROPVARIANT::default();
                if reader.GetMetadataByName(query, &mut pv).is_ok() {
                    if let Ok(v) = PropVariantToUInt16(&pv) {
                        orient_opt = exif_orientation_to_wic_transform(v);
                    }
                    let _ = PropVariantClear(&mut pv);
                    if orient_opt.is_some() {
                        break;
                    }
                }
            }
        }

        let oriented_src: IWICBitmapSource = if let Some(xform) = orient_opt {
            if let Ok(rot) = wic.CreateBitmapFlipRotator() {
                if rot.Initialize(&frame, xform).is_ok() {
                    rot.cast().ok()?
                } else {
                    frame.cast().ok()?
                }
            } else {
                frame.cast().ok()?
            }
        } else {
            frame.cast().ok()?
        };

        // Convert to 32bppBGRA before clip/scale so IWICBitmapScaler supports every image format.
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &oriented_src,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let bgra_src: IWICBitmapSource = conv.cast().ok()?;

        let mut iw = 0u32;
        let mut ih = 0u32;
        bgra_src.GetSize(&mut iw, &mut ih).ok()?;
        if iw == 0 || ih == 0 {
            return None;
        }
        let (cx, cy, cw, ch) = compute_aspect_fill_crop(iw, ih, out_w, out_h);
        let clipped_src: IWICBitmapSource = if cx != 0 || cy != 0 || cw != iw || ch != ih {
            let clipper = wic.CreateBitmapClipper().ok()?;
            let rc = WICRect {
                X: cx as i32,
                Y: cy as i32,
                Width: cw as i32,
                Height: ch as i32,
            };
            clipper.Initialize(&bgra_src, &rc).ok()?;
            clipper.cast().ok()?
        } else {
            bgra_src
        };
        let final_src: IWICBitmapSource = if cw != out_w || ch != out_h {
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&clipped_src, out_w, out_h, WICBitmapInterpolationModeFant)
                .ok()?;
            scaler.cast().ok()?
        } else {
            clipped_src
        };
        let stride = out_w * 4;
        let mut buf = vec![0u8; (stride * out_h) as usize];
        final_src.CopyPixels(std::ptr::null(), stride, &mut buf).ok()?;
        for px in buf.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Some(buf)
    }
}

/// Decodes a static image into premultiplied `32bppBGRA` while strictly preserving its native
/// aspect ratio (zero center-cropping), downscaling only if larger than `max_w x max_h`.
/// Used for Online Catalog `696x246` skin previews and custom submission cover previews.
pub fn decode_image_aspect_fit_bgra(path: &str, max_w: u32, max_h: u32) -> Option<(u32, u32, Vec<u8>)> {
    if max_w == 0 || max_h == 0 || !Path::new(path).is_file() {
        return None;
    }
    unsafe {
        let _com = ComInitGuard::enter();
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wide = to_wide(path);
        let dec = wic
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = dec.GetFrame(0).ok()?;

        let mut orient_opt: Option<WICBitmapTransformOptions> = None;
        if let Ok(reader) = frame.GetMetadataQueryReader() {
            for query in [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")] {
                let mut pv = PROPVARIANT::default();
                if reader.GetMetadataByName(query, &mut pv).is_ok() {
                    if let Ok(v) = PropVariantToUInt16(&pv) {
                        orient_opt = exif_orientation_to_wic_transform(v);
                    }
                    let _ = PropVariantClear(&mut pv);
                    if orient_opt.is_some() {
                        break;
                    }
                }
            }
        }
        let oriented_src: IWICBitmapSource = if let Some(xform) = orient_opt {
            if let Ok(rot) = wic.CreateBitmapFlipRotator() {
                if rot.Initialize(&frame, xform).is_ok() {
                    rot.cast().ok()?
                } else {
                    frame.cast().ok()?
                }
            } else {
                frame.cast().ok()?
            }
        } else {
            frame.cast().ok()?
        };

        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &oriented_src,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let bgra_src: IWICBitmapSource = conv.cast().ok()?;

        let mut iw = 0u32;
        let mut ih = 0u32;
        bgra_src.GetSize(&mut iw, &mut ih).ok()?;
        if iw == 0 || ih == 0 {
            return None;
        }
        let (out_w, out_h) = if iw <= max_w && ih <= max_h {
            (iw, ih)
        } else {
            let sc = (max_w as f32 / iw as f32).min(max_h as f32 / ih as f32);
            (
                ((iw as f32 * sc).round() as u32).clamp(1, max_w),
                ((ih as f32 * sc).round() as u32).clamp(1, max_h),
            )
        };
        let final_src: IWICBitmapSource = if out_w != iw || out_h != ih {
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&bgra_src, out_w, out_h, WICBitmapInterpolationModeFant)
                .ok()?;
            scaler.cast().ok()?
        } else {
            bgra_src
        };
        let stride = out_w * 4;
        let mut buf = vec![0u8; (stride * out_h) as usize];
        final_src.CopyPixels(std::ptr::null(), stride, &mut buf).ok()?;
        for px in buf.chunks_exact_mut(4) {
            let a = px[3] as u32;
            if a < 255 {
                px[0] = ((px[0] as u32 * a) / 255) as u8;
                px[1] = ((px[1] as u32 * a) / 255) as u8;
                px[2] = ((px[2] as u32 * a) / 255) as u8;
            }
        }
        Some((out_w, out_h, buf))
    }
}

/// Decodes a Windows Shell thumbnail/image via `IShellItemImageFactory` into top-down BGRA pixels.
fn decode_via_shell_thumb_raw(path: &str, max_dim: i32, thumb_only: bool) -> Option<(Vec<u8>, u32, u32)> {
    if !Path::new(path).is_file() {
        return None;
    }
    unsafe {
        let _com = ComInitGuard::enter();
        let wide = to_wide(path);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let flags = if thumb_only {
            SIIGBF_BIGGERSIZEOK | SIIGBF_THUMBNAILONLY
        } else {
            SIIGBF_BIGGERSIZEOK
        };
        let hbmp = factory.GetImage(SIZE { cx: max_dim, cy: max_dim }, flags).ok()?;

        let mut bm = BITMAP::default();
        let got = GetObjectW(
            HGDIOBJ(hbmp.0),
            size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut c_void),
        );
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            return None;
        }
        let w = bm.bmWidth as u32;
        let h = bm.bmHeight as u32;
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w as i32;
        bi.bmiHeader.biHeight = -(h as i32); // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB.0;

        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let hdc = CreateCompatibleDC(None);
        let res = GetDIBits(
            hdc,
            hbmp,
            0,
            h,
            Some(bgra.as_mut_ptr() as *mut c_void),
            &mut bi,
            DIB_RGB_COLORS,
        );
        if !hdc.0.is_null() {
            let _ = DeleteDC(hdc);
        }
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        if res == 0 {
            return None;
        }
        Some((bgra, w, h))
    }
}

/// Decodes a crisp aspect-fill BGRA thumbnail `(out_w x out_h, alpha = 255)` for either a static
/// image wallpaper or a video wallpaper. Safe to call from a background worker thread.
pub fn decode_wallpaper_thumbnail_bgra(path: &str, out_w: u32, out_h: u32) -> Option<Vec<u8>> {
    if out_w == 0 || out_h == 0 || path.is_empty() || !Path::new(path).is_file() {
        return None;
    }
    let max_dim = out_w.max(out_h).clamp(64, 1024) as i32;
    if is_static_image_wallpaper_path(path) {
        if let Some(bgra) = decode_image_via_wic_bgra(path, out_w, out_h) {
            return Some(bgra);
        }
        if let Some((raw, rw, rh)) = decode_via_shell_thumb_raw(path, max_dim, true) {
            return Some(resample_bgra_aspect_fill(&raw, rw, rh, out_w, out_h));
        }
        return None;
    }
    // Video file: fast Windows Shell thumbnail cache/extractor first
    if let Some((raw, rw, rh)) = decode_via_shell_thumb_raw(path, max_dim.max(256), true) {
        return Some(resample_bgra_aspect_fill(&raw, rw, rh, out_w, out_h));
    }
    // Fallback: check Lively companion thumbnail images in the same folder
    if let Some(parent) = Path::new(path).parent() {
        for candidate in ["thumbnail.jpg", "thumbnail.png", "preview.jpg", "preview.png"] {
            let cp = parent.join(candidate);
            if cp.is_file() {
                if let Some(s) = cp.to_str() {
                    if let Some(bgra) = decode_image_via_wic_bgra(s, out_w, out_h) {
                        return Some(bgra);
                    }
                }
            }
        }
    }
    None
}

/// RAII wrapper around a top-down 32-bit GDI DIBSection used for zero-GPU static image wallpapers
/// and zero-blanking frozen last video frames when Media Foundation memory is reclaimed.
/// Returns true when the BGRA image contains visible non-black pixel data (rejecting all-zero
/// uninitialized GPU surfaces or empty readbacks before tearing down the live swapchain).
fn is_non_blank_bgra(bgra: &[u8], w: u32, h: u32) -> bool {
    let Some(expected) = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)) else {
        return false;
    };
    if w == 0 || h == 0 || bgra.len() < expected {
        return false;
    }
    let sx = (w / 8).max(1) as usize;
    let sy = (h / 8).max(1) as usize;
    let mut y = sy / 2;
    while y < h as usize {
        let mut x = sx / 2;
        while x < w as usize {
            let off = (y * (w as usize) + x) * 4;
            let lum = bgra[off] as u32 + bgra[off + 1] as u32 + bgra[off + 2] as u32;
            if lum >= 12 {
                return true;
            }
            x += sx;
        }
        y += sy;
    }
    false
}

/// Promotes `backdrop_hwnd` to `WS_EX_LAYERED` (`LWA_ALPHA = 255`) so Windows 11 24H2/26H2
/// `RaisedDesktop` (`Progman`) allocates a dedicated DWM visual for the GDI backdrop that sorts
/// strictly in front of `Progman`'s layered child `WorkerW` (static Windows wallpaper) and behind
/// `SHELLDLL_DefView` (desktop icons).
unsafe fn ensure_backdrop_layered_opaque(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    let want_ex = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    if (ex & want_ex) != want_ex {
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | want_ex);
    }
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
}

struct StaticDib {
    hbmp: HBITMAP,
    w: i32,
    h: i32,
}

impl StaticDib {
    /// Builds a 24-bpp opaque top-down `BI_RGB` DIB section from 32-bpp BGRA pixels.
    /// Using 24-bpp eliminates `alpha = 0x00` transparency issues from DXVA/MF video readbacks
    /// on Windows 11 24H2/26H2 DWM redirection surfaces and reduces memory footprint by 25%.
    fn from_bgra_top_down(w: u32, h: u32, bgra: &[u8]) -> Option<Self> {
        let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        if w == 0 || h == 0 || bgra.len() < expected {
            return None;
        }
        let dst_stride = ((w as usize).checked_mul(3)? + 3) & !3;
        let total_dst = dst_stride.checked_mul(h as usize)?;
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w as i32;
        bi.bmiHeader.biHeight = -(h as i32); // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 24;
        bi.bmiHeader.biCompression = BI_RGB.0;

        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = unsafe {
            CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?
        };
        if hbmp.0.is_null() || bits.is_null() {
            if !hbmp.0.is_null() {
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(hbmp.0));
                }
            }
            return None;
        }
        unsafe {
            let dst = std::slice::from_raw_parts_mut(bits as *mut u8, total_dst);
            let w_us = w as usize;
            for row in 0..(h as usize) {
                let src_row = &bgra[row * w_us * 4..(row + 1) * w_us * 4];
                let dst_row = &mut dst[row * dst_stride..row * dst_stride + w_us * 3];
                for col in 0..w_us {
                    let si = col * 4;
                    let di = col * 3;
                    dst_row[di] = src_row[si];
                    dst_row[di + 1] = src_row[si + 1];
                    dst_row[di + 2] = src_row[si + 2];
                }
            }
        }
        Some(Self {
            hbmp,
            w: w as i32,
            h: h as i32,
        })
    }
}

impl Drop for StaticDib {
    fn drop(&mut self) {
        if !self.hbmp.0.is_null() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.hbmp.0));
            }
            self.hbmp = HBITMAP::default();
        }
    }
}

pub(crate) fn load_static_image_bgra(path: &str, target_w: u32, target_h: u32) -> Option<(Vec<u8>, u32, u32)> {
    let w = target_w.clamp(2, 3840);
    let h = target_h.clamp(2, 2160);
    if let Some(bgra) = decode_image_via_wic_bgra(path, w, h) {
        return Some((bgra, w, h));
    }
    let max_dim = w.max(h).min(1920) as i32;
    let (raw, rw, rh) = decode_via_shell_thumb_raw(path, max_dim, true)?;
    let bgra = resample_bgra_aspect_fill(&raw, rw, rh, w, h);
    Some((bgra, w, h))
}

unsafe fn find_progman_mpv_pids() -> Vec<u32> {
    let mut pids = Vec::new();
    if let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null()) {
        if !progman.0.is_null() {
            let mut cur = HWND::default();
            loop {
                cur = FindWindowExW(Some(progman), Some(cur), w!("mpv"), PCWSTR::null())
                    .unwrap_or_default();
                if cur.0.is_null() {
                    break;
                }
                let mut pid = 0u32;
                let _ = GetWindowThreadProcessId(cur, Some(&mut pid));
                if pid != 0 && !pids.contains(&pid) {
                    pids.push(pid);
                }
            }
        }
    }
    pids
}

const LIVELY_SCAN_TTL: std::time::Duration = std::time::Duration::from_millis(3000);
static LIVELY_SCAN_CACHE: std::sync::Mutex<(Option<std::time::Instant>, bool)> =
    std::sync::Mutex::new((None, false));

fn lively_running_cached_with<F: FnMut() -> bool>(
    cache: &std::sync::Mutex<(Option<std::time::Instant>, bool)>,
    now: std::time::Instant,
    ttl: std::time::Duration,
    mut scan_processes: F,
) -> bool {
    if let Ok(guard) = cache.lock() {
        if let (Some(ts), cached) = *guard {
            if now.saturating_duration_since(ts) < ttl {
                return cached;
            }
        }
    }
    let found = scan_processes();
    if let Ok(mut guard) = cache.lock() {
        *guard = (Some(now), found);
    }
    found
}

fn scan_lively_processes() -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                let name = String::from_utf16_lossy(&pe.szExeFile[..end]).to_ascii_lowercase();
                if name == "lively.exe" || name == "lively.watchdog.exe" {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

pub fn is_lively_running() -> bool {
    unsafe {
        if !find_progman_mpv_pids().is_empty() {
            return true;
        }
    }
    lively_running_cached_with(
        &LIVELY_SCAN_CACHE,
        std::time::Instant::now(),
        LIVELY_SCAN_TTL,
        scan_lively_processes,
    )
}

#[cfg(test)]
mod lively_cache_tests {
    use super::lively_running_cached_with;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    #[test]
    fn skips_redundant_process_snapshots_within_ttl() {
        let cache = Mutex::new((None, false));
        let ttl = Duration::from_millis(3000);
        let t0 = Instant::now();
        let mut calls = 0u32;

        let r1 = lively_running_cached_with(&cache, t0, ttl, || {
            calls += 1;
            true
        });
        let r2 = lively_running_cached_with(&cache, t0 + Duration::from_millis(1500), ttl, || {
            calls += 1;
            false
        });
        let r3 = lively_running_cached_with(&cache, t0 + Duration::from_millis(3000), ttl, || {
            calls += 1;
            false
        });

        assert!(r1);
        assert!(r2);
        assert!(!r3);
        assert_eq!(calls, 2);
    }
}

pub fn stop_external_lively() {
    unsafe {
        let mut extra_pids = find_progman_mpv_pids();
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return;
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut to_kill = Vec::new();
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                let name = String::from_utf16_lossy(&pe.szExeFile[..end]).to_ascii_lowercase();
                if matches!(
                    name.as_str(),
                    "lively.watchdog.exe" | "lively.exe" | "lively.player.mpv.exe"
                ) {
                    to_kill.push((name, pe.th32ProcessID));
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        for p in extra_pids.drain(..) {
            to_kill.push(("mpv.exe".to_string(), p));
        }
        // Stop watchdog first so it doesn't respawn Lively or mpv
        to_kill.sort_by_key(|(n, _)| if n.contains("watchdog") { 0 } else if n.contains("lively") { 1 } else { 2 });
        for (_, pid) in to_kill {
            if let Ok(hp) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(hp, 0);
                let _ = CloseHandle(hp);
            }
        }
    }
}

struct SecWallpaperPane {
    mon_rect: RECT,
    backdrop_hwnd: HWND,
    video_hwnd: HWND,
    swap_chain: Option<IDXGISwapChain1>,
    swap_chain_flags: DXGI_SWAP_CHAIN_FLAG,
    swap_chain_buffers: u32,
    swap_chain_has_frame: bool,
    has_presented_frame: bool,
    paused_by_cover: bool,
    cached_crop: Option<(i32, i32, u32, u32, MFVideoNormalizedRect)>,
}

impl SecWallpaperPane {
    fn dims(&self) -> (i32, i32) {
        (
            (self.mon_rect.right - self.mon_rect.left).max(2),
            (self.mon_rect.bottom - self.mon_rect.top).max(2),
        )
    }

    fn swap_dims(&self) -> (u32, u32) {
        let (w, h) = self.dims();
        swap_dims_for(w, h)
    }

    fn drop_swap_chain(&mut self) {
        self.swap_chain = None;
        self.swap_chain_has_frame = false;
        self.swap_chain_flags = DXGI_SWAP_CHAIN_FLAG(0);
        self.swap_chain_buffers = 2;
    }
}

pub(crate) fn swap_dims_for(screen_w: i32, screen_h: i32) -> (u32, u32) {
    let w = screen_w.max(2) as f32;
    let h = screen_h.max(2) as f32;
    // Native 1:1 physical pixel resolution up to 8K UHD (7680x4320) for razor-sharp 4K/8K wallpapers
    let scale = (7680.0f32 / w.max(h)).min(1.0);
    let sw = (((w * scale).round() as u32).max(2)) & !1;
    let sh = (((h * scale).round() as u32).max(2)) & !1;
    (sw.max(2), sh.max(2))
}

pub(crate) fn compute_aspect_crop_norm(
    vw: u32,
    vh: u32,
    dst_w: i32,
    dst_h: i32,
) -> MFVideoNormalizedRect {
    if vw == 0 || vh == 0 || dst_w <= 0 || dst_h <= 0 {
        return MFVideoNormalizedRect {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        };
    }
    let va = vw as f32 / vh as f32;
    let ma = dst_w as f32 / dst_h as f32;
    if (va - ma).abs() < 0.01 {
        MFVideoNormalizedRect {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        }
    } else if va > ma {
        let keep = (ma / va).clamp(0.1, 1.0);
        let pad = (1.0 - keep) * 0.5;
        MFVideoNormalizedRect {
            left: pad,
            top: 0.0,
            right: 1.0 - pad,
            bottom: 1.0,
        }
    } else {
        let keep = (va / ma).clamp(0.1, 1.0);
        let pad = (1.0 - keep) * 0.5;
        MFVideoNormalizedRect {
            left: 0.0,
            top: pad,
            right: 1.0,
            bottom: 1.0 - pad,
        }
    }
}

pub(crate) fn compute_cover_crop_src_rect(
    src_w: i32,
    src_h: i32,
    dst_w: i32,
    dst_h: i32,
) -> (i32, i32, i32, i32) {
    if src_w <= 1 || src_h <= 1 || dst_w <= 1 || dst_h <= 1 {
        return (0, 0, src_w.max(1), src_h.max(1));
    }
    let sa = src_w as f32 / src_h as f32;
    let da = dst_w as f32 / dst_h as f32;
    if (sa - da).abs() < 0.01 {
        (0, 0, src_w, src_h)
    } else if sa > da {
        let crop_w = ((src_h as f32 * da).round() as i32).clamp(1, src_w);
        ((src_w - crop_w) / 2, 0, crop_w, src_h)
    } else {
        let crop_h = ((src_w as f32 / da).round() as i32).clamp(1, src_h);
        (0, (src_h - crop_h) / 2, src_w, crop_h)
    }
}

pub(crate) fn host_relative_rect(mon: RECT, host_screen_rect: Option<RECT>) -> (i32, i32, i32, i32) {
    let w = (mon.right - mon.left).max(2);
    let h = (mon.bottom - mon.top).max(2);
    if let Some(hrc) = host_screen_rect {
        (mon.left - hrc.left, mon.top - hrc.top, w, h)
    } else {
        (mon.left, mon.top, w, h)
    }
}

fn resample_bgra_cover(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let dw = dw.max(2);
    let dh = dh.max(2);
    let mut out = vec![0u8; (dw as usize) * (dh as usize) * 4];
    if sw == 0 || sh == 0 || src.len() < (sw as usize) * (sh as usize) * 4 {
        return out;
    }
    let (sx0, sy0, cw, ch) = compute_cover_crop_src_rect(sw as i32, sh as i32, dw as i32, dh as i32);
    let sw_i = sw as i32;
    let sh_i = sh as i32;
    for y in 0..dh {
        let sy = (sy0 + (((y as f32 + 0.5) * ch as f32) / dh as f32).floor() as i32).clamp(0, sh_i - 1);
        let row_src = (sy as usize) * (sw as usize) * 4;
        let row_dst = (y as usize) * (dw as usize) * 4;
        for x in 0..dw {
            let sx = (sx0 + (((x as f32 + 0.5) * cw as f32) / dw as f32).floor() as i32).clamp(0, sw_i - 1);
            let si = row_src + (sx as usize) * 4;
            let di = row_dst + (x as usize) * 4;
            out[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    out
}

fn enumerate_display_monitors() -> Vec<(bool, RECT)> {
    let mut out: Vec<(bool, RECT)> = Vec::new();
    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rc: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let vec = &mut *(lparam.0 as *mut Vec<(bool, RECT)>);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let r = mi.rcMonitor;
            if r.right > r.left && r.bottom > r.top {
                let is_primary = (mi.dwFlags & 1) != 0;
                vec.push((is_primary, r));
            }
        }
        BOOL(1)
    }
    unsafe {
        let ptr = (&mut out as *mut Vec<(bool, RECT)>) as isize;
        let _ = EnumDisplayMonitors(None, None, Some(enum_proc), LPARAM(ptr));
    }
    out.sort_by_key(|(is_p, _)| !*is_p);
    out
}

pub struct VideoWallpaperEngine {
    hinst: HINSTANCE,
    /// Persistent pure-GDI backdrop window behind SHELLDLL_DefView: hosts static fallback DIBs
    /// and captured last video frames when Media Foundation is paused/trimmed so the wallpaper
    /// NEVER blanks or closes when an app maximizes.
    hwnd: HWND,
    /// Non-layered sibling HWND in `Progman`/`WorkerW` dedicated to the DXGI Flip-Model SwapChain
    /// for both active video playback and zero-CPU/zero-GPU static image wallpapers.
    video_hwnd: HWND,
    sec_panes: Vec<SecWallpaperPane>,
    secondary_enabled: bool,
    wallpaper_span_monitors: bool,
    screen_rect: RECT,
    backdrop_dib: Option<StaticDib>,
    static_mode: bool,
    static_load_gen: u64,
    static_load_state: StaticLoadState,
    static_req_tx: Option<mpsc::Sender<StaticLoadRequest>>,
    static_res_rx: Option<mpsc::Receiver<StaticLoadResult>>,
    pending_static_frame: Option<PendingStaticFrame>,
    static_needs_represent: bool,
    static_retry_ticks: u8,
    static_retry_timer_on: bool,
    worker_split_ready: bool,
    last_static_palette_bgra: Option<(String, Vec<u8>)>,
    cached_path_update: Option<(String, String)>,
    mf_started: bool,
    d3d_device: Option<ID3D11Device>,
    device_has_video_support: bool,
    decode_mode: VideoDecodeMode,
    adapter_name: String,
    dxgi_mgr: Option<IMFDXGIDeviceManager>,
    swap_chain: Option<IDXGISwapChain1>,
    swap_chain_flags: DXGI_SWAP_CHAIN_FLAG,
    swap_chain_buffers: u32,
    frame_latency_waitable: HANDLE,
    engine: Option<IMFMediaEngine>,
    _cb: Option<IMFMediaEngineNotify>,
    timer_on: bool,
    pacer_stop: Option<Arc<AtomicBool>>,
    pacer_interval_us: Arc<AtomicU64>,
    pump_queued: Arc<AtomicBool>,
    monitor_hz: u32,
    fps_cap: WallpaperFpsCap,
    interactive_yield: bool,
    native_video_size: (u32, u32),
    last_presented_at: Option<Instant>,
    enabled: bool,
    active_path: String,
    mute: bool,
    volume_pct: u8,
    pause_when_covered: bool,
    trim_on_pause: bool,
    paused_by_cover: bool,
    primary_paused_by_cover: bool,
    pending_cover_pause: bool,
    pause_trimmed: bool,
    pause_started_at: Option<Instant>,
    trimmed_initial: bool,
    has_presented_frame: bool,
    swap_chain_has_frame: bool,
    hosted_behind_defview: bool,
    screen_w: i32,
    screen_h: i32,
    sample_dirty: bool,
    chameleon_enabled: bool,
    initial_settle_done: bool,
    player_started_at: Option<Instant>,
    last_palette_sample: Option<Instant>,
    sample_rt_tex: Option<ID3D11Texture2D>,
    sample_st_tex: [Option<ID3D11Texture2D>; 2],
    palette_slots: AsyncPaletteSlots,
    notify_hwnd: HWND,
    notify_msg: u32,
    state_notify_hwnd: HWND,
    state_notify_msg: u32,
    frame_count: u32,
    pending_resume_sec: f64,
    backdrop_paint_count: u32,
    cached_crop: Option<(i32, i32, MFVideoNormalizedRect)>,
    end_poll_ticks: u8,
    shader_renderer: Option<LiveShaderRenderer>,
    secondary_shader_renderer: Option<LiveShaderRenderer>,
    active_theme: LiveWallpaperTheme,
    secondary_active_theme: LiveWallpaperTheme,
    secondary_theme_variant: u8,
    secondary_active_path: String,
    theme_variant: u8,
    theme_speed_pct: u8,
    mouse_react: bool,
    audio_react: bool,
    cosmos_show_info_hud: bool,
    cosmos_show_scale_ruler: bool,
    last_cosmos_jump_seq: u32,
    spatial_ctrl: crate::spatial_photo_engine::SpatialUserControls,
    spatial_use_24h: bool,
    spatial_now_playing: String,
    ai_depth_notify_hwnd: HWND,
    ai_depth_notify_msg: u32,
    audio_bands: [f32; 4],
    last_shader_tick: Option<Instant>,
    last_host_verify: Option<Instant>,
    shader_err: bool,
    last_device_reset: Option<Instant>,
}

static mut GLOBAL_WP_PTR: *mut VideoWallpaperEngine = std::ptr::null_mut();

impl VideoWallpaperEngine {
    pub fn new(hinst: HINSTANCE) -> Self {
        Self::register_class(hinst);
        let monitor_hz = query_primary_monitor_refresh_hz();
        let initial_us = compute_target_frame_interval_us(WallpaperFpsCap::Fps60, monitor_hz);
        Self {
            hinst,
            hwnd: HWND::default(),
            video_hwnd: HWND::default(),
            sec_panes: Vec::new(),
            secondary_enabled: true,
            wallpaper_span_monitors: false,
            screen_rect: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1200,
            },
            backdrop_dib: None,
            static_mode: false,
            static_load_gen: 0,
            static_load_state: StaticLoadState::Idle,
            static_req_tx: None,
            static_res_rx: None,
            pending_static_frame: None,
            static_needs_represent: false,
            static_retry_ticks: 0,
            static_retry_timer_on: false,
            worker_split_ready: false,
            last_static_palette_bgra: None,
            cached_path_update: None,
            mf_started: false,
            d3d_device: None,
            device_has_video_support: false,
            decode_mode: VideoDecodeMode::Unknown,
            adapter_name: String::new(),
            dxgi_mgr: None,
            swap_chain: None,
            swap_chain_flags: DXGI_SWAP_CHAIN_FLAG(0),
            swap_chain_buffers: 2,
            frame_latency_waitable: HANDLE::default(),
            engine: None,
            _cb: None,
            timer_on: false,
            pacer_stop: None,
            pacer_interval_us: Arc::new(AtomicU64::new(initial_us)),
            pump_queued: Arc::new(AtomicBool::new(false)),
            monitor_hz,
            fps_cap: WallpaperFpsCap::Fps60,
            interactive_yield: false,
            native_video_size: (0, 0),
            last_presented_at: None,
            enabled: false,
            active_path: String::new(),
            mute: true,
            volume_pct: 0,
            pause_when_covered: true,
            trim_on_pause: false,
            paused_by_cover: false,
            primary_paused_by_cover: false,
            pending_cover_pause: false,
            pause_trimmed: false,
            pause_started_at: None,
            trimmed_initial: false,
            has_presented_frame: false,
            swap_chain_has_frame: false,
            hosted_behind_defview: false,
            screen_w: 1920,
            screen_h: 1200,
            sample_dirty: false,
            chameleon_enabled: false,
            initial_settle_done: false,
            player_started_at: None,
            last_palette_sample: None,
            sample_rt_tex: None,
            sample_st_tex: [None, None],
            palette_slots: AsyncPaletteSlots::default(),
            notify_hwnd: HWND::default(),
            notify_msg: 0,
            state_notify_hwnd: HWND::default(),
            state_notify_msg: 0,
            frame_count: 0,
            pending_resume_sec: 0.0,
            backdrop_paint_count: 0,
            cached_crop: None,
            end_poll_ticks: 0,
            shader_renderer: None,
            secondary_shader_renderer: None,
            active_theme: LiveWallpaperTheme::None,
            secondary_active_theme: LiveWallpaperTheme::None,
            secondary_theme_variant: 0,
            secondary_active_path: String::new(),
            theme_variant: 0,
            theme_speed_pct: 100,
            mouse_react: true,
            audio_react: true,
            cosmos_show_info_hud: true,
            cosmos_show_scale_ruler: true,
            last_cosmos_jump_seq: 0,
            spatial_ctrl: crate::spatial_photo_engine::SpatialUserControls::default(),
            spatial_use_24h: false,
            spatial_now_playing: String::new(),
            ai_depth_notify_hwnd: HWND::default(),
            ai_depth_notify_msg: 0,
            audio_bands: [0.0; 4],
            last_shader_tick: None,
            last_host_verify: None,
            shader_err: false,
            last_device_reset: None,
        }
    }

    pub fn decode_mode(&self) -> VideoDecodeMode {
        if self.static_mode || self.active_theme.is_shader() || !self.enabled {
            VideoDecodeMode::Unknown
        } else {
            self.decode_mode
        }
    }

    pub fn sync_audio_bands(&mut self, bands: &[f32; 12]) {
        let bass = (bands[0] + bands[1] + bands[2]) / 3.0;
        let mid = (bands[3] + bands[4] + bands[5] + bands[6]) / 4.0;
        let treble = (bands[7] + bands[8] + bands[9] + bands[10] + bands[11]) / 5.0;
        let energy = bands.iter().copied().sum::<f32>() / 12.0;
        self.audio_bands = [
            bass.clamp(0.0, 1.5),
            mid.clamp(0.0, 1.5),
            treble.clamp(0.0, 1.5),
            energy.clamp(0.0, 1.5),
        ];
    }

    pub fn reset_live_shader_sim(&mut self) {
        if !self.active_theme.is_shader() {
            return;
        }
        if let Some(ref dev) = self.d3d_device {
            if let Some(ref mut sr) = self.shader_renderer {
                sr.reset_simulation(dev);
            }
            if let Some(ref mut sec_sr) = self.secondary_shader_renderer {
                sec_sr.reset_simulation(dev);
            }
        }
        self.last_shader_tick = Some(Instant::now());
        self.pump_frame(true);
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn set_palette_notify(&mut self, hwnd: HWND, msg: u32) {
        self.notify_hwnd = hwnd;
        self.notify_msg = msg;
    }

    pub fn set_state_notify(&mut self, hwnd: HWND, msg: u32) {
        self.state_notify_hwnd = hwnd;
        self.state_notify_msg = msg;
    }

    pub fn set_ai_depth_notify(&mut self, hwnd: HWND, msg: u32) {
        self.ai_depth_notify_hwnd = hwnd;
        self.ai_depth_notify_msg = msg;
        if let Some(ref mut sr) = self.shader_renderer {
            sr.set_spatial_ai_notify(hwnd, msg);
        }
        if let Some(ref mut ssr) = self.secondary_shader_renderer {
            ssr.set_spatial_ai_notify(hwnd, msg);
        }
    }

    pub fn set_spatial_now_playing(&mut self, text: &str) {
        let trimmed = text.trim();
        if self.spatial_now_playing == trimmed {
            return;
        }
        self.spatial_now_playing.clear();
        self.spatial_now_playing.push_str(trimmed);
        if let Some(ref mut sr) = self.shader_renderer {
            sr.set_spatial_now_playing(&self.spatial_now_playing);
        }
        if let Some(ref mut ssr) = self.secondary_shader_renderer {
            ssr.set_spatial_now_playing(&self.spatial_now_playing);
        }
        if self.enabled && self.active_theme == LiveWallpaperTheme::SpatialPhotoStudio && !self.paused_by_cover {
            self.pump_shader_frame(true);
        }
    }

    /// Handles asynchronous AI Depth completion events:
    /// - `wparam == 1`: optional 26 MB Depth Anything V2 model download just finished & warmed up
    /// - `wparam == 2`: background neural depth map for the active Spatial photo just finished
    pub fn handle_ai_depth_event(&mut self, wparam: usize) -> bool {
        if !self.enabled || self.active_theme != LiveWallpaperTheme::SpatialPhotoStudio {
            let _ = crate::ai_depth::take_completed_neural_depth();
            return false;
        }
        if wparam == 2 {
            let Some(completed) = crate::ai_depth::take_completed_neural_depth() else {
                return false;
            };
            let Some(dev) = self.d3d_device.clone() else {
                return false;
            };
            let mut applied = false;
            if let Some(ref mut sr) = self.shader_renderer {
                applied |= sr.apply_completed_neural_depth(&dev, &completed);
            }
            if let Some(ref mut ssr) = self.secondary_shader_renderer {
                applied |= ssr.apply_completed_neural_depth(&dev, &completed);
            }
            if applied {
                self.sample_dirty = true;
                self.pump_frame(true);
            }
            return applied;
        }
        if wparam == 1 && self.spatial_ctrl.ai_depth_enabled && crate::ai_depth::is_model_installed() {
            let p = self.active_path.clone();
            self.sync_shader_custom_backdrop_ex(&p, true);
            self.sample_dirty = true;
            self.pump_frame(true);
            return true;
        }
        false
    }

    fn post_state_notify(&self) {
        if !self.state_notify_hwnd.0.is_null() && self.state_notify_msg != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(self.state_notify_hwnd),
                    self.state_notify_msg,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }

    pub fn take_cached_path_update(&mut self) -> Option<(String, String)> {
        self.cached_path_update.take()
    }

    pub fn is_static_loading(&self) -> bool {
        self.enabled && self.static_mode && self.static_load_state == StaticLoadState::Loading
    }

    pub fn set_chameleon_sampling(&mut self, enabled: bool) {
        if self.chameleon_enabled == enabled {
            return;
        }
        self.chameleon_enabled = enabled;
        if enabled {
            if self.last_palette_sample.is_none() {
                self.sample_dirty = true;
            }
        } else {
            self.last_palette_sample = None;
            self.clear_sample_textures();
        }
    }

    fn clear_sample_textures(&mut self) {
        self.sample_rt_tex = None;
        self.sample_st_tex = [None, None];
        self.palette_slots.reset();
    }

    pub fn is_in_mf_call(&self) -> bool {
        MF_CALL_DEPTH.load(Ordering::Acquire) > 0
    }

    pub fn resample_live_palette(&mut self) -> bool {
        if self.static_mode {
            if let Some((ref key, ref pal_bgra)) = self.last_static_palette_bgra {
                if key.eq_ignore_ascii_case(&self.active_path) && pal_bgra.len() == 64 * 36 * 4 {
                    let changed =
                        crate::theme::update_extracted_palette_from_bgra(key, pal_bgra, 64, 36);
                    self.last_palette_sample = Some(Instant::now());
                    return changed || true;
                }
            }
            return false;
        }
        // Drain any already-finished GPU staging readback first without stalling, then enqueue
        // a fresh non-blocking copy so the UI thread never blocks on GPU->CPU Map().
        let drained = self.poll_async_palette_readback();
        if self.active_theme.is_shader() {
            if self.has_presented_frame {
                let _ = self.enqueue_async_shader_palette_sample(false);
                self.last_palette_sample = Some(Instant::now());
            }
            return drained;
        }
        if let Some(eng) = self.engine.clone() {
            if self.has_presented_frame {
                let _ = self.enqueue_async_palette_sample(&eng, false);
                self.last_palette_sample = Some(Instant::now());
            }
        }
        drained
    }

    pub fn is_behind_defview(&self) -> bool {
        if !self.hosted_behind_defview || self.hwnd.0.is_null() {
            return false;
        }
        unsafe {
            if !IsWindow(Some(self.hwnd)).as_bool() {
                return false;
            }
            let Ok(parent) = GetParent(self.hwnd) else {
                return false;
            };
            if parent.0.is_null() {
                return false;
            }
            if let Ok(progman) = FindWindowW(w!("Progman"), w!("Program Manager")) {
                if parent == progman {
                    let defview = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null())
                        .unwrap_or_default();
                    let worker = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null())
                        .unwrap_or_default();
                    if defview.0.is_null() || worker.0.is_null() {
                        return false;
                    }
                    let top_wp = if !self.video_hwnd.0.is_null()
                        && IsWindow(Some(self.video_hwnd)).as_bool()
                        && IsWindowVisible(self.video_hwnd).as_bool()
                    {
                        self.video_hwnd
                    } else {
                        self.hwnd
                    };
                    return GetWindow(defview, GW_HWNDNEXT).unwrap_or_default() == top_wp;
                }
            }
            true
        }
    }

    /// True when the active live shader / Spatial Photo 3D surface is genuinely presented,
    /// visible, and seated directly behind `SHELLDLL_DefView` AFTER Win11 `WorkerW` has split.
    pub fn is_shader_surface_healthy(&self) -> bool {
        if !self.enabled || !self.active_theme.is_shader() {
            return true;
        }
        if !self.worker_split_ready || !self.has_presented_frame || !self.swap_chain_has_frame {
            return false;
        }
        if self.video_hwnd.0.is_null() || self.swap_chain.is_none() {
            return false;
        }
        unsafe {
            IsWindow(Some(self.video_hwnd)).as_bool()
                && IsWindowVisible(self.video_hwnd).as_bool()
                && self.is_behind_defview()
        }
    }

    /// Cold-boot & Explorer self-healer for live shader / Spatial Photo 3D wallpapers:
    /// if Explorer split `WorkerW` after initial startup (common on Win11 24H2/26H2 cold boot)
    /// or `video_hwnd` got hidden/buried behind `WorkerW`, re-seats it cleanly behind
    /// `SHELLDLL_DefView`, recreates the Flip-Model swap chain when reparented/newly split
    /// (preserving `shader_renderer` & `spatial_analysis`), and presents immediately.
    pub fn ensure_shader_surface_healthy(&mut self) -> bool {
        if !self.enabled || !self.active_theme.is_shader() {
            return true;
        }
        if self.is_shader_surface_healthy() {
            return true;
        }
        self.last_host_verify = Some(Instant::now());
        self.ensure_window();
        let was_split = self.worker_split_ready;
        let reparented = self.place_behind_icons_tracked();
        let newly_split = !was_split && self.worker_split_ready;
        if newly_split || reparented || self.swap_chain.is_none() {
            // Rebind Flip-Model swap chain cleanly to the newly-split/reparented child HWND
            // without discarding `d3d_device`, `shader_renderer`, or cached AI depth!
            self.drop_swap_chain();
            for pane in &mut self.sec_panes {
                pane.drop_swap_chain();
            }
            self.swap_chain_has_frame = false;
            self.has_presented_frame = false;
            let _ = self.ensure_d3d_device_and_swap_chain();
            self.place_behind_icons();
        }
        unsafe {
            if !self.video_hwnd.0.is_null() && IsWindow(Some(self.video_hwnd)).as_bool() {
                let _ = ShowWindow(self.video_hwnd, SW_SHOW);
            }
        }
        if !self.paused_by_cover {
            self.pump_shader_frame(true);
            self.set_frame_timer(true);
        }
        self.is_shader_surface_healthy()
    }

    /// True when the active static wallpaper surface is genuinely presented, visible, and attached
    /// behind `SHELLDLL_DefView` (no occluded/detached/missing HWND).
    fn is_static_surface_healthy(&self) -> bool {
        if !self.enabled || !self.static_mode || self.static_load_state != StaticLoadState::Ready {
            return false;
        }
        if self.static_needs_represent || !self.worker_split_ready || self.hwnd.0.is_null() {
            return false;
        }
        unsafe {
            if !IsWindow(Some(self.hwnd)).as_bool() {
                return false;
            }
            let dxgi_ok = self.swap_chain_has_frame
                && self.swap_chain.is_some()
                && !self.video_hwnd.0.is_null()
                && IsWindow(Some(self.video_hwnd)).as_bool()
                && IsWindowVisible(self.video_hwnd).as_bool();
            let dib_ok = self.backdrop_dib.is_some() && IsWindowVisible(self.hwnd).as_bool();
            (dxgi_ok || dib_ok) && self.is_behind_defview()
        }
    }

    /// Returns `(has_backdrop_dib, backdrop_hwnd_valid, backdrop_visible, backdrop_layered, video_visible, lwa_alpha, backdrop_paint_count)`.
    pub fn diagnostic_flags(&self) -> (bool, bool, bool, bool, bool, u8, u32) {
        unsafe {
            let bvalid = !self.hwnd.0.is_null() && IsWindow(Some(self.hwnd)).as_bool();
            let bvis = bvalid && IsWindowVisible(self.hwnd).as_bool();
            let blay = bvalid
                && (GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) & (WS_EX_LAYERED.0 as isize)) != 0;
            let mut lwa_alpha = 0u8;
            if blay {
                let mut key = COLORREF(0);
                let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
                if GetLayeredWindowAttributes(self.hwnd, Some(&mut key), Some(&mut lwa_alpha), Some(&mut flags)).is_err() {
                    lwa_alpha = 0;
                }
            }
            let vvis = !self.video_hwnd.0.is_null() && IsWindowVisible(self.video_hwnd).as_bool();
            (
                self.backdrop_dib.is_some(),
                bvalid,
                bvis,
                blay,
                vvis,
                lwa_alpha,
                self.backdrop_paint_count,
            )
        }
    }

    fn register_class(hinst: HINSTANCE) {
        unsafe {
            let mut wc = WNDCLASSEXW::default();
            wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(wp_wnd_proc);
            wc.hInstance = hinst;
            wc.lpszClassName = w!("AutumnVideoWallpaperWnd");
            let _ = RegisterClassExW(&wc);

            let mut sc = WNDCLASSEXW::default();
            sc.cbSize = size_of::<WNDCLASSEXW>() as u32;
            sc.lpfnWndProc = Some(wp_surface_wnd_proc);
            sc.hInstance = hinst;
            sc.lpszClassName = w!("AutumnVideoWallpaperSurface");
            let _ = RegisterClassExW(&sc);

            let mut sec_wc = WNDCLASSEXW::default();
            sec_wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
            sec_wc.lpfnWndProc = Some(wp_wnd_proc);
            sec_wc.hInstance = hinst;
            sec_wc.lpszClassName = w!("AutumnSecWallpaperWnd");
            let _ = RegisterClassExW(&sec_wc);
        }
    }

    pub fn attach(&mut self) {
        unsafe {
            GLOBAL_WP_PTR = self as *mut _;
            if !self.hwnd.0.is_null() {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, self as *mut _ as isize);
            }
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn active_theme(&self) -> LiveWallpaperTheme {
        self.active_theme
    }

    pub fn active_path(&self) -> &str {
        &self.active_path
    }

    /// True only while actively decoding & presenting animated video or GPU shader frames.
    pub fn is_active(&self) -> bool {
        self.enabled
            && !self.paused_by_cover
            && ((self.active_theme.is_shader() && self.shader_renderer.is_some())
                || (!self.static_mode && self.engine.is_some()))
    }

    /// True whenever a wallpaper surface (live video, live shader, held paused frame, or static image)
    /// is hosted on the desktop behind `SHELLDLL_DefView`.
    pub fn is_visible_on_desktop(&self) -> bool {
        if !self.enabled || self.hwnd.0.is_null() {
            return false;
        }
        if self.active_theme.is_shader() {
            return self.has_presented_frame || self.swap_chain_has_frame;
        }
        if self.static_mode {
            return self.static_load_state == StaticLoadState::Ready
                && (self.backdrop_dib.is_some()
                    || self.has_presented_frame
                    || self.swap_chain_has_frame);
        }
        self.backdrop_dib.is_some()
            || self.has_presented_frame
            || self.swap_chain_has_frame
            || self.engine.is_some()
    }

    pub fn status_text(&self) -> &'static str {
        if !self.enabled {
            "Engine Disabled"
        } else if self.active_theme.is_shader() {
            if self.shader_err {
                "Shader Init Failed — Check GPU"
            } else if self.paused_by_cover {
                "Paused — Holding Frame (0% GPU)"
            } else if self.shader_renderer.is_some() {
                "Active • Live 3D"
            } else {
                "Loading Live Wallpaper..."
            }
        } else if self.active_path.is_empty() || !Path::new(&self.active_path).exists() {
            "No Wallpaper File Found"
        } else if self.static_mode {
            match self.static_load_state {
                StaticLoadState::Loading => "Loading Static Image...",
                StaticLoadState::Failed => "Image Load Failed — Check File",
                StaticLoadState::Ready
                    if self.has_presented_frame
                        || self.swap_chain_has_frame
                        || self.backdrop_dib.is_some() =>
                {
                    if self.static_needs_represent {
                        "Active (Static Image • Syncing)"
                    } else {
                        "Active (Static Image • 0% GPU)"
                    }
                }
                StaticLoadState::Idle | StaticLoadState::Ready => "Static Surface Not Presented",
            }
        } else if self.paused_by_cover {
            if self.pause_trimmed {
                "Paused — RAM Reclaimed (SwapChain)"
            } else {
                "Paused — Holding Frame (Instant)"
            }
        } else if self.engine.is_none() {
            "Initializing..."
        } else {
            match self.decode_mode {
                VideoDecodeMode::WarpSoftware => "Playing (WARP Software Fallback — Low FPS)",
                VideoDecodeMode::SoftwareCpu => "Playing (CPU Software Decode — No DXVA)",
                VideoDecodeMode::HardwareDxva | VideoDecodeMode::Unknown => {
                    "Playing (DXVA Hardware • D3D11 Flip)"
                }
            }
        }
    }

    pub fn status_text_display(&self) -> String {
        if self.enabled
            && self.active_theme == LiveWallpaperTheme::SpatialPhotoStudio
            && !self.shader_err
            && !self.paused_by_cover
        {
            if let Some(lbl) = self
                .shader_renderer
                .as_ref()
                .and_then(|sr| sr.spatial_detected_label())
            {
                return format!("Active • Spatial 3D ({})", lbl);
            }
        }
        self.status_text().to_string()
    }

    pub fn apply_config(&mut self, cfg: &AppConfig) {
        self.apply_config_ex(cfg, false);
    }

    fn sync_pacer_cadence(&mut self) {
        let interval_us = compute_effective_pacer_interval_us(
            self.fps_cap,
            self.monitor_hz,
            self.interactive_yield,
        );
        self.pacer_interval_us.store(interval_us, Ordering::Release);
    }

    pub fn set_interactive_yield(&mut self, yield_ui: bool) {
        if self.interactive_yield != yield_ui {
            self.interactive_yield = yield_ui;
            self.sync_pacer_cadence();
        }
    }

    /// Applies wallpaper configuration. When `force_static_refresh` is true (e.g., user explicitly
    /// clicked Apply), re-verifies or re-presents the static image even if the path did not change.
    pub fn apply_config_ex(&mut self, cfg: &AppConfig, force_static_refresh: bool) {
        let want_shader = cfg.wallpaper_enabled && cfg.wallpaper_theme.is_shader();
        let want_enabled = want_shader
            || (cfg.wallpaper_enabled
                && !cfg.wallpaper_path.is_empty()
                && Path::new(&cfg.wallpaper_path).exists());
        let path_changed = !self.active_path.eq_ignore_ascii_case(&cfg.wallpaper_path);
        let theme_changed = self.active_theme != cfg.wallpaper_theme;
        let variant_changed = self.theme_variant != cfg.wallpaper_theme_variant.min(1);
        let sec_variant_changed =
            self.secondary_theme_variant != cfg.secondary_wallpaper_variant.min(1);
        let was_enabled = self.enabled;
        let prev_pause_max = self.pause_when_covered;
        let want_span = cfg.wallpaper_span_monitors && !cfg.secondary_wallpaper_off;
        let span_changed = self.wallpaper_span_monitors != want_span;
        let want_sec_enabled = (cfg.secondary_display_enabled || want_span) && !cfg.secondary_wallpaper_off;
        let sec_changed = self.secondary_enabled != want_sec_enabled;
        let sec_path_changed = !self
            .secondary_active_path
            .eq_ignore_ascii_case(&cfg.secondary_wallpaper_path);
        self.wallpaper_span_monitors = want_span;
        self.secondary_enabled = want_sec_enabled;
        self.secondary_active_path = cfg.secondary_wallpaper_path.clone();
        self.enabled = want_enabled;
        self.mute = cfg.wallpaper_mute;
        self.volume_pct = cfg.wallpaper_volume_pct;
        self.pause_when_covered = cfg.wallpaper_pause_maximized;
        self.trim_on_pause = cfg.wallpaper_trim_memory;
        self.theme_variant = cfg.wallpaper_theme_variant.min(1);
        self.secondary_theme_variant = cfg.secondary_wallpaper_variant.min(1);
        self.theme_speed_pct = cfg.wallpaper_theme_speed_pct.clamp(25, 200);
        self.mouse_react = cfg.wallpaper_mouse_react;
        self.audio_react = cfg.wallpaper_audio_react;
        let cosmos_changed = self.cosmos_show_info_hud != cfg.cosmos_show_info_hud
            || self.cosmos_show_scale_ruler != cfg.cosmos_show_scale_ruler
            || self.last_cosmos_jump_seq != cfg.cosmos_jump_seq;
        self.cosmos_show_info_hud = cfg.cosmos_show_info_hud;
        self.cosmos_show_scale_ruler = cfg.cosmos_show_scale_ruler;
        let next_spatial = crate::spatial_photo_engine::SpatialUserControls::from_app_config(cfg);
        let spatial_ai_toggled = self.spatial_ctrl.ai_depth_enabled != next_spatial.ai_depth_enabled;
        let spatial_changed =
            self.spatial_ctrl != next_spatial || self.spatial_use_24h != cfg.widgets_24h;
        self.spatial_ctrl = next_spatial;
        self.spatial_use_24h = cfg.widgets_24h;
        let pending_jump = if self.last_cosmos_jump_seq != cfg.cosmos_jump_seq {
            self.last_cosmos_jump_seq = cfg.cosmos_jump_seq;
            if (cfg.cosmos_jump_epoch as usize) < 7 {
                Some(cfg.cosmos_jump_epoch)
            } else {
                None
            }
        } else {
            None
        };
        let prev_fps_cap = self.fps_cap;
        self.fps_cap = cfg.wallpaper_fps_cap;
        if prev_fps_cap != self.fps_cap {
            self.last_presented_at = None;
        }
        self.sync_pacer_cadence();

        let want_sec_theme = if want_span {
            None
        } else {
            resolve_secondary_shader_theme_ex(
                want_sec_enabled,
                cfg.wallpaper_theme,
                cfg.secondary_wallpaper_theme,
                &cfg.wallpaper_path,
                &cfg.secondary_wallpaper_path,
            )
        };
        let sec_theme_changed =
            self.secondary_active_theme != want_sec_theme.unwrap_or(LiveWallpaperTheme::None);

        if !want_enabled {
            self.pending_resume_sec = 0.0;
            self.active_theme = LiveWallpaperTheme::None;
            self.secondary_active_theme = LiveWallpaperTheme::None;
            self.shader_renderer = None;
            self.secondary_shader_renderer = None;
            self.shader_err = false;
            self.stop_player();
            self.active_path = cfg.wallpaper_path.clone();
            return;
        }

        if want_shader {
            let need_init = theme_changed
                || !was_enabled
                || self.static_mode
                || self.shader_renderer.is_none()
                || self.shader_err;
            self.active_path = cfg.wallpaper_path.clone();
            if need_init {
                self.start_shader_theme(cfg);
                if let Some(ref mut sr) = self.shader_renderer {
                    sr.set_cosmos_options(self.cosmos_show_info_hud, self.cosmos_show_scale_ruler, pending_jump);
                }
                if let Some(ref mut ssr) = self.secondary_shader_renderer {
                    ssr.set_cosmos_options(self.cosmos_show_info_hud, self.cosmos_show_scale_ruler, pending_jump);
                }
            } else {
                if sec_changed || span_changed || sec_theme_changed {
                    self.ensure_window();
                    let _ = self.ensure_video_child_window();
                }
                self.sync_secondary_shader_renderer(cfg);
                if let Some(ref mut sr) = self.shader_renderer {
                    sr.set_cosmos_options(self.cosmos_show_info_hud, self.cosmos_show_scale_ruler, pending_jump);
                    sr.set_spatial_ai_notify(self.ai_depth_notify_hwnd, self.ai_depth_notify_msg);
                    sr.set_spatial_options(self.spatial_ctrl, self.spatial_use_24h);
                    sr.set_spatial_now_playing(&self.spatial_now_playing);
                }
                if let Some(ref mut ssr) = self.secondary_shader_renderer {
                    ssr.set_cosmos_options(self.cosmos_show_info_hud, self.cosmos_show_scale_ruler, pending_jump);
                    ssr.set_spatial_ai_notify(self.ai_depth_notify_hwnd, self.ai_depth_notify_msg);
                    ssr.set_spatial_options(self.spatial_ctrl, self.spatial_use_24h);
                    ssr.set_spatial_now_playing(&self.spatial_now_playing);
                }
                if cfg.wallpaper_theme.uses_custom_photo_backdrop() && (path_changed || spatial_ai_toggled) {
                    self.sync_shader_custom_backdrop_ex(&cfg.wallpaper_path, spatial_ai_toggled);
                }
                if self.secondary_active_theme.uses_custom_photo_backdrop()
                    && (sec_path_changed || sec_theme_changed || sec_changed || spatial_ai_toggled)
                {
                    let sec_p = if !cfg.secondary_wallpaper_path.is_empty() {
                        cfg.secondary_wallpaper_path.clone()
                    } else {
                        cfg.wallpaper_path.clone()
                    };
                    self.sync_secondary_custom_backdrop(&sec_p, spatial_ai_toggled);
                }
                if prev_pause_max && !self.pause_when_covered && self.paused_by_cover {
                    self.update_pause_for_cover(false);
                }
                if variant_changed
                    || sec_variant_changed
                    || cosmos_changed
                    || spatial_changed
                    || path_changed
                    || sec_path_changed
                    || sec_theme_changed
                    || sec_changed
                    || span_changed
                    || force_static_refresh
                {
                    self.sample_dirty = true;
                    self.pump_frame(true);
                }
            }
            return;
        }

        if self.active_theme.is_shader()
            || self.shader_renderer.is_some()
            || self.secondary_shader_renderer.is_some()
        {
            self.active_theme = LiveWallpaperTheme::None;
            self.secondary_active_theme = LiveWallpaperTheme::None;
            self.shader_renderer = None;
            self.secondary_shader_renderer = None;
            self.shader_err = false;
            self.set_frame_timer(false);
        }

        let want_static = is_static_image_wallpaper_path(&cfg.wallpaper_path);
        if want_static {
            let needs_reload = path_changed
                || !was_enabled
                || !self.static_mode
                || self.static_load_state == StaticLoadState::Failed
                || self.static_load_state == StaticLoadState::Idle
                || (force_static_refresh && !self.is_static_surface_healthy())
                || (!self.swap_chain_has_frame
                    && self.backdrop_dib.is_none()
                    && self.static_load_state != StaticLoadState::Loading);
            if needs_reload || sec_changed {
                self.pending_resume_sec = 0.0;
                self.active_path = cfg.wallpaper_path.clone();
                self.start_static_image(&cfg.wallpaper_path);
            } else if force_static_refresh {
                // Already healthy on the same photo: ensure desktop z-order & visibility stay locked.
                self.place_behind_icons();
                if self.static_needs_represent {
                    self.retry_static_represent();
                }
            }
            return;
        }

        if path_changed
            || !was_enabled
            || self.static_mode
            || (self.engine.is_none() && (!self.paused_by_cover || !self.pause_trimmed))
        {
            if path_changed {
                self.pending_resume_sec = 0.0;
                self.backdrop_dib = None;
            }
            self.static_load_gen = self.static_load_gen.wrapping_add(1);
            self.static_load_state = StaticLoadState::Idle;
            self.pending_static_frame = None;
            self.static_needs_represent = false;
            self.set_static_retry_timer(false);
            self.paused_by_cover = false;
            self.pause_trimmed = false;
            self.pending_cover_pause = false;
            self.pause_started_at = None;
            self.static_mode = false;
            self.active_path = cfg.wallpaper_path.clone();
            self.start_player(&cfg.wallpaper_path);
        } else {
            if sec_changed {
                self.ensure_window();
            }
            if prev_pause_max && !self.pause_when_covered && self.paused_by_cover {
                self.update_pause_for_cover(false);
            }
            if let Some(ref eng) = self.engine {
                let _mf = MfCallGuard::enter();
                unsafe {
                    let _ = eng.SetMuted(self.mute || self.volume_pct == 0);
                    let _ = eng.SetVolume((self.volume_pct as f64 / 100.0).clamp(0.0, 1.0));
                }
            }
        }
    }

    /// Boot-time wallpaper setup:
    /// - Static images decode off-thread and present onto the desktop Flip-Model surface (0% GPU).
    /// - Videos covered by a maximized app with `wallpaper_pause_maximized` show a lightweight
    ///   poster frame on `backdrop_hwnd` while deferring heavyweight MediaFoundation/D3D11 decode
    ///   allocation until the desktop is uncovered — zero blanking AND low boot RAM!
    pub fn apply_config_for_boot(&mut self, cfg: &AppConfig, covered_by_maximized: bool) {
        if cfg.wallpaper_enabled && cfg.wallpaper_theme.is_shader() {
            self.apply_config(cfg);
            if covered_by_maximized && cfg.wallpaper_pause_maximized {
                self.update_pause_for_cover(true);
            }
            return;
        }
        let want_enabled =
            cfg.wallpaper_enabled && !cfg.wallpaper_path.is_empty() && Path::new(&cfg.wallpaper_path).exists();
        if want_enabled
            && !is_static_image_wallpaper_path(&cfg.wallpaper_path)
            && cfg.wallpaper_pause_maximized
            && covered_by_maximized
            && self.engine.is_none()
        {
            self.enabled = true;
            self.static_mode = false;
            self.mute = cfg.wallpaper_mute;
            self.volume_pct = cfg.wallpaper_volume_pct;
            self.fps_cap = cfg.wallpaper_fps_cap;
            self.sync_pacer_cadence();
            self.pause_when_covered = true;
            self.trim_on_pause = cfg.wallpaper_trim_memory;
            self.paused_by_cover = true;
            self.pause_trimmed = true;
            self.active_path = cfg.wallpaper_path.clone();
            self.show_video_poster_backdrop(&cfg.wallpaper_path);
            return;
        }
        self.apply_config(cfg);
        if !self.static_mode {
            self.update_pause_for_cover(covered_by_maximized && cfg.wallpaper_pause_maximized);
        }
    }

    fn show_video_poster_backdrop(&mut self, video_path: &str) {
        self.ensure_window();
        if !self.swap_chain_has_frame && self.backdrop_dib.is_none() {
            let (sw, sh) = self.swap_dims();
            if let Some(bgra) = decode_wallpaper_thumbnail_bgra(video_path, sw, sh) {
                if is_non_blank_bgra(&bgra, sw, sh) {
                    if !matches!(
                        self.present_bgra_to_swap_chain(&bgra, sw, sh),
                        PresentOutcome::Failed
                    ) {
                        self.backdrop_dib = None;
                        self.trim_gpu_memory();
                        return;
                    }
                    self.destroy_video_surface();
                    self.backdrop_dib = StaticDib::from_bgra_top_down(sw, sh, &bgra);
                    self.has_presented_frame = self.backdrop_dib.is_some();
                }
            }
        }
        self.place_behind_icons();
        self.paint_backdrop_now();
    }

    fn paint_backdrop_now(&mut self) {
        if self.hwnd.0.is_null() {
            return;
        }
        unsafe {
            let paint_one = |hw: HWND, has_dib: bool| {
                if hw.0.is_null() || !IsWindow(Some(hw)).as_bool() {
                    return;
                }
                if has_dib {
                    ensure_backdrop_layered_opaque(hw);
                    let _ = ShowWindow(hw, SW_SHOW);
                    let _ = InvalidateRect(Some(hw), None, false);
                    let _ = RedrawWindow(
                        Some(hw),
                        None,
                        None,
                        RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE | RDW_FRAME,
                    );
                    let _ = UpdateWindow(hw);
                } else if IsWindowVisible(hw).as_bool() {
                    let _ = ShowWindow(hw, SW_HIDE);
                }
            };
            let has_dib = self.backdrop_dib.is_some();
            paint_one(self.hwnd, has_dib);
            for pane in &self.sec_panes {
                paint_one(pane.backdrop_hwnd, has_dib);
            }
        }
    }

    fn drop_swap_chain(&mut self) {
        self.swap_chain = None;
        self.swap_chain_has_frame = false;
        self.swap_chain_flags = DXGI_SWAP_CHAIN_FLAG(0);
        self.swap_chain_buffers = 2;
        if !self.frame_latency_waitable.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.frame_latency_waitable);
            }
            self.frame_latency_waitable = HANDLE::default();
        }
        for pane in &mut self.sec_panes {
            pane.drop_swap_chain();
        }
    }

    fn destroy_video_surface(&mut self) {
        self.drop_swap_chain();
        let reentrant = self.is_in_mf_call();
        let destroy_vid = |hw: &mut HWND| {
            if !hw.0.is_null() {
                unsafe {
                    let _ = ShowWindow(*hw, SW_HIDE);
                    if !reentrant {
                        if let Ok(p) = GetParent(*hw) {
                            if !p.0.is_null() {
                                let _ = SetParent(*hw, None);
                            }
                        }
                        let _ = DestroyWindow(*hw);
                    }
                }
                *hw = HWND::default();
            }
        };
        destroy_vid(&mut self.video_hwnd);
        for pane in &mut self.sec_panes {
            destroy_vid(&mut pane.video_hwnd);
            pane.has_presented_frame = false;
        }
    }

    fn set_static_retry_timer(&mut self, run: bool) {
        if self.hwnd.0.is_null() {
            self.static_retry_timer_on = false;
            return;
        }
        unsafe {
            if run && !self.static_retry_timer_on {
                let _ = SetTimer(Some(self.hwnd), TIMER_WP_STATIC_RETRY, 350, None);
                self.static_retry_timer_on = true;
            } else if !run && self.static_retry_timer_on {
                let _ = KillTimer(Some(self.hwnd), TIMER_WP_STATIC_RETRY);
                self.static_retry_timer_on = false;
            }
        }
    }

    fn ensure_static_worker(&mut self) {
        if self.static_req_tx.is_some() {
            return;
        }
        let (req_tx, req_rx) = mpsc::channel::<StaticLoadRequest>();
        let (res_tx, res_rx) = mpsc::channel::<StaticLoadResult>();
        let _ = std::thread::Builder::new()
            .name("autumn-static-wp".to_string())
            .spawn(move || {
                while let Ok(mut req) = req_rx.recv() {
                    // Coalesce rapid wallpaper clicks: always decode only the latest request.
                    while let Ok(newer) = req_rx.try_recv() {
                        req = newer;
                    }
                    // Decode first so corrupt/unreadable files are never copied into the local cache.
                    let frame = load_static_image_bgra(&req.path, req.target_w, req.target_h)
                        .map(|(bgra, dw, dh)| {
                            let pal_bgra = downsample_bgra_for_palette(&bgra, dw, dh);
                            (bgra, dw, dh, pal_bgra)
                        });
                    let cached_path = if frame.is_some() && req.cache_locally {
                        cache_wallpaper_locally(&req.path)
                    } else {
                        req.path.clone()
                    };
                    let wp_hwnd_raw = req.wp_hwnd_raw;
                    let notify_hwnd_raw = req.notify_hwnd_raw;
                    let notify_msg = req.notify_msg;
                    let send_res = res_tx.send(StaticLoadResult {
                        gen: req.gen,
                        req_path: req.path,
                        cached_path,
                        frame,
                    });
                    if send_res.is_err() {
                        break;
                    }
                    unsafe {
                        if wp_hwnd_raw != 0 {
                            let _ = PostMessageW(
                                Some(HWND(wp_hwnd_raw as *mut c_void)),
                                WM_WP_STATIC_READY,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        } else if notify_hwnd_raw != 0 && notify_msg != 0 {
                            let _ = PostMessageW(
                                Some(HWND(notify_hwnd_raw as *mut c_void)),
                                notify_msg,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }
            });
        self.static_req_tx = Some(req_tx);
        self.static_res_rx = Some(res_rx);
    }

    fn start_static_image(&mut self, img_path: &str) {
        let had_video = self.engine.is_some()
            || self.dxgi_mgr.is_some()
            || self.mf_started
            || self.device_has_video_support;
        self.release_video_decoder_only();
        if had_video {
            // Switching Video -> Static Image: drop the Media Foundation-shared swapchain & D3D11
            // device so DXVA driver heaps are reclaimed immediately with zero async lock contention,
            // while static mode creates a lightweight non-DXVA BGRA-only device on demand.
            self.drop_swap_chain();
            self.trim_gpu_memory();
            self.d3d_device = None;
            self.device_has_video_support = false;
            self.decode_mode = VideoDecodeMode::Unknown;
        }
        self.static_mode = true;
        self.paused_by_cover = false;
        self.pause_trimmed = false;
        self.pending_cover_pause = false;
        self.pause_started_at = None;
        self.pending_static_frame = None;
        self.static_needs_represent = false;
        self.static_retry_ticks = 0;
        self.set_static_retry_timer(false);
        self.ensure_window();

        self.static_load_gen = self.static_load_gen.wrapping_add(1);
        self.static_load_state = StaticLoadState::Loading;
        let (sw, sh) = self.swap_dims();
        self.ensure_static_worker();
        let req = StaticLoadRequest {
            gen: self.static_load_gen,
            path: img_path.to_string(),
            target_w: sw,
            target_h: sh,
            wp_hwnd_raw: self.hwnd.0 as usize,
            notify_hwnd_raw: self.state_notify_hwnd.0 as usize,
            notify_msg: self.state_notify_msg,
            cache_locally: true,
        };
        if let Some(ref tx) = self.static_req_tx {
            if tx.send(req).is_err() {
                // Worker exited unexpectedly; respawn once and retry.
                self.static_req_tx = None;
                self.static_res_rx = None;
                self.ensure_static_worker();
                if let Some(ref tx2) = self.static_req_tx {
                    let retry_req = StaticLoadRequest {
                        gen: self.static_load_gen,
                        path: img_path.to_string(),
                        target_w: sw,
                        target_h: sh,
                        wp_hwnd_raw: self.hwnd.0 as usize,
                        notify_hwnd_raw: self.state_notify_hwnd.0 as usize,
                        notify_msg: self.state_notify_msg,
                        cache_locally: true,
                    };
                    if tx2.send(retry_req).is_err() {
                        self.static_load_state = StaticLoadState::Failed;
                        self.post_state_notify();
                    }
                }
            }
        }
    }

    fn present_static_bgra_frame(&mut self, bgra: Vec<u8>, dw: u32, dh: u32) {
        self.ensure_window();
        // Present static image wallpapers onto the non-layered `video_hwnd` DXGI Flip-Model
        // SwapChain (Win11 24H2/26H2 RaisedDesktop requires a non-layered child in `Progman`),
        // keeping `D3D11_CREATE_DEVICE_BGRA_SUPPORT` only (no DXVA/MF heap) + 2-buffer Flip-Discard.
        self.dxgi_mgr = None;
        self.clear_sample_textures();

        match self.present_bgra_to_swap_chain(&bgra, dw, dh) {
            PresentOutcome::Presented => {
                self.backdrop_dib = None;
                self.paint_backdrop_now();
                self.static_load_state = StaticLoadState::Ready;
                if !self.worker_split_ready {
                    self.static_needs_represent = true;
                    self.pending_static_frame = Some(PendingStaticFrame { bgra, w: dw, h: dh });
                    self.static_retry_ticks = 0;
                    self.set_static_retry_timer(true);
                } else {
                    self.static_needs_represent = false;
                    self.pending_static_frame = None;
                    self.set_static_retry_timer(false);
                    self.trim_gpu_memory();
                }
                crate::config::trim_process_working_set();
            }
            PresentOutcome::Occluded => {
                self.backdrop_dib = None;
                self.paint_backdrop_now();
                self.static_load_state = StaticLoadState::Ready;
                self.static_needs_represent = true;
                self.pending_static_frame = Some(PendingStaticFrame { bgra, w: dw, h: dh });
                self.static_retry_ticks = 0;
                self.set_static_retry_timer(true);
            }
            PresentOutcome::Failed => {
                self.destroy_video_surface();
                self.trim_gpu_memory();
                self.d3d_device = None;
                self.device_has_video_support = false;
                self.decode_mode = VideoDecodeMode::Unknown;
                self.backdrop_dib = StaticDib::from_bgra_top_down(dw, dh, &bgra);
                self.has_presented_frame = self.backdrop_dib.is_some();
                self.static_needs_represent = false;
                self.pending_static_frame = None;
                self.set_static_retry_timer(false);
                if self.backdrop_dib.is_some() {
                    self.static_load_state = StaticLoadState::Ready;
                    self.place_behind_icons();
                    self.paint_backdrop_now();
                } else {
                    self.static_load_state = StaticLoadState::Failed;
                }
                crate::config::trim_process_working_set();
            }
        }
    }

    /// Drains any completed background static image decode and presents it on the UI thread.
    /// Returns `true` when a matching load result was processed.
    pub fn drain_static_load_results(&mut self) -> bool {
        let mut latest: Option<StaticLoadResult> = None;
        if let Some(ref rx) = self.static_res_rx {
            while let Ok(res) = rx.try_recv() {
                if res.gen == self.static_load_gen {
                    latest = Some(res);
                }
            }
        }
        let Some(res) = latest else {
            return false;
        };
        if !self.enabled || !self.static_mode {
            return false;
        }
        if !res.cached_path.is_empty()
            && !res.cached_path.eq_ignore_ascii_case(&res.req_path)
            && Path::new(&res.cached_path).is_file()
        {
            self.active_path = res.cached_path.clone();
            self.cached_path_update = Some((res.req_path.clone(), res.cached_path.clone()));
        }
        match res.frame {
            Some((bgra, dw, dh, pal_bgra)) => {
                self.present_static_bgra_frame(bgra, dw, dh);
                let pal_key = self.active_path.clone();
                self.last_static_palette_bgra = Some((pal_key.clone(), pal_bgra.clone()));
                if self.chameleon_enabled {
                    let changed =
                        crate::theme::update_extracted_palette_from_bgra(&pal_key, &pal_bgra, 64, 36);
                    self.last_palette_sample = Some(Instant::now());
                    if changed && !self.notify_hwnd.0.is_null() && self.notify_msg != 0 {
                        unsafe {
                            let _ = PostMessageW(
                                Some(self.notify_hwnd),
                                self.notify_msg,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }
            }
            None => {
                self.static_load_state = StaticLoadState::Failed;
                self.pending_static_frame = None;
                self.static_needs_represent = false;
                self.set_static_retry_timer(false);
                self.backdrop_dib = None;
                self.has_presented_frame = false;
                self.destroy_video_surface();
                self.paint_backdrop_now();
            }
        }
        self.post_state_notify();
        true
    }

    fn retry_static_represent(&mut self) {
        if !self.enabled || !self.static_mode || WP_OS_EXIT.load(Ordering::Acquire) {
            self.set_static_retry_timer(false);
            self.pending_static_frame = None;
            self.static_needs_represent = false;
            return;
        }
        self.static_retry_ticks = self.static_retry_ticks.saturating_add(1);
        if !self.worker_split_ready {
            self.place_behind_icons();
        }
        // Lightweight GDI StaticDib path: once Progman has split WorkerW, repaint and stop timer.
        if self.backdrop_dib.is_some() && self.pending_static_frame.is_none() {
            self.paint_backdrop_now();
            if self.worker_split_ready || self.static_retry_ticks >= 40 {
                self.static_needs_represent = !self.worker_split_ready;
                self.set_static_retry_timer(false);
                self.post_state_notify();
            }
            return;
        }
        // Lightweight occlusion probe before uploading anything to GPU.
        if self.static_needs_represent && self.worker_split_ready {
            if let Some(ref sc) = self.swap_chain {
                let hr = unsafe { sc.Present(0, DXGI_PRESENT_TEST) };
                if hr.0 == DXGI_STATUS_OCCLUDED_HR {
                    if self.static_retry_ticks >= 80 {
                        // Desktop remained covered for ~28s: pause timer until desktop uncovers.
                        self.set_static_retry_timer(false);
                    }
                    return;
                }
            }
        }
        if let Some(frame) = self.pending_static_frame.take() {
            match self.present_bgra_to_swap_chain(&frame.bgra, frame.w, frame.h) {
                PresentOutcome::Presented if self.worker_split_ready => {
                    self.static_needs_represent = false;
                    self.set_static_retry_timer(false);
                    self.trim_gpu_memory();
                    self.post_state_notify();
                }
                PresentOutcome::Presented | PresentOutcome::Occluded => {
                    self.pending_static_frame = Some(frame);
                    if self.static_retry_ticks >= 80 {
                        self.set_static_retry_timer(false);
                    }
                }
                PresentOutcome::Failed => {
                    self.destroy_video_surface();
                    self.backdrop_dib = StaticDib::from_bgra_top_down(frame.w, frame.h, &frame.bgra);
                    self.has_presented_frame = self.backdrop_dib.is_some();
                    self.static_needs_represent = false;
                    self.set_static_retry_timer(false);
                    if self.backdrop_dib.is_some() {
                        self.static_load_state = StaticLoadState::Ready;
                        self.place_behind_icons();
                        self.paint_backdrop_now();
                    } else {
                        self.static_load_state = StaticLoadState::Failed;
                    }
                    self.post_state_notify();
                }
            }
        } else if self.static_needs_represent && !self.active_path.is_empty() {
            let path = self.active_path.clone();
            self.start_static_image(&path);
        } else {
            self.set_static_retry_timer(false);
        }
    }

    /// Re-attaches and re-presents after Windows Explorer (`TaskbarCreated`) restarts `Progman`.
    pub fn on_explorer_restarted(&mut self) {
        if !self.enabled {
            return;
        }
        if self.active_theme.is_shader() {
            self.place_behind_icons();
            if self.shader_renderer.is_some() && !self.paused_by_cover {
                self.pump_frame(true);
            }
            return;
        }
        if self.static_mode {
            // Flip-Model swapchain parented to the old Progman cannot survive Explorer restart:
            // recreate swapchain and re-present asynchronously against the fresh Progman/WorkerW.
            self.destroy_video_surface();
            let path = self.active_path.clone();
            if !path.is_empty() && Path::new(&path).is_file() {
                self.start_static_image(&path);
            }
        } else {
            self.place_behind_icons();
            if self.engine.is_some() && !self.paused_by_cover {
                self.pump_frame(true);
            }
        }
    }

    fn ensure_window(&mut self) {
        let mut mons = enumerate_display_monitors();
        if mons.is_empty() {
            let mut mon = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1200,
            };
            unsafe {
                let hmon = MonitorFromPoint(
                    windows::Win32::Foundation::POINT { x: 0, y: 0 },
                    MONITOR_DEFAULTTOPRIMARY,
                );
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    mon = mi.rcMonitor;
                }
            }
            mons.push((true, mon));
        }

        let primary_rect = mons[0].1;
        self.screen_rect = primary_rect;
        self.screen_w = (primary_rect.right - primary_rect.left).max(2);
        self.screen_h = (primary_rect.bottom - primary_rect.top).max(2);

        let sec_rects: Vec<RECT> = if self.secondary_enabled {
            mons.iter().skip(1).map(|(_, r)| *r).collect()
        } else {
            Vec::new()
        };

        unsafe {
            if self.hwnd.0.is_null() || !IsWindow(Some(self.hwnd)).as_bool() {
                self.hwnd = HWND::default();
                // Create `backdrop_hwnd` unowned (`WS_POPUP`) with `WS_EX_LAYERED` first so Win32
                // never rejects `CreateWindowExW(WS_CHILD | WS_EX_LAYERED)` across process
                // boundaries (`explorer.exe`'s `Progman`), then reparent in `place_behind_icons()`.
                if let Ok(hwnd) = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    w!("AutumnVideoWallpaperWnd"),
                    w!("Autumn Video Wallpaper"),
                    WS_POPUP | WS_CLIPSIBLINGS,
                    primary_rect.left,
                    primary_rect.top,
                    self.screen_w,
                    self.screen_h,
                    None,
                    None,
                    Some(self.hinst),
                    None,
                ) {
                    self.hwnd = hwnd;
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut _ as isize);
                    ensure_backdrop_layered_opaque(hwnd);
                    GLOBAL_WP_PTR = self as *mut _;
                }
            }

            // Reconcile secondary monitor panes (`sec_panes`) cleanly
            let mut next_panes: Vec<SecWallpaperPane> = Vec::with_capacity(sec_rects.len());
            let mut old_panes = std::mem::take(&mut self.sec_panes);
            for mon in sec_rects {
                let (mw, mh) = (
                    (mon.right - mon.left).max(2),
                    (mon.bottom - mon.top).max(2),
                );
                if let Some(pos) = old_panes.iter().position(|p| {
                    p.mon_rect == mon
                        && !p.backdrop_hwnd.0.is_null()
                        && IsWindow(Some(p.backdrop_hwnd)).as_bool()
                }) {
                    let mut p = old_panes.swap_remove(pos);
                    p.cached_crop = None;
                    next_panes.push(p);
                } else {
                    let mut bd_hw = HWND::default();
                    if let Ok(hwnd) = CreateWindowExW(
                        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                        w!("AutumnSecWallpaperWnd"),
                        w!("Autumn Video Wallpaper"),
                        WS_POPUP | WS_CLIPSIBLINGS,
                        mon.left,
                        mon.top,
                        mw,
                        mh,
                        None,
                        None,
                        Some(self.hinst),
                        None,
                    ) {
                        bd_hw = hwnd;
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut _ as isize);
                        ensure_backdrop_layered_opaque(hwnd);
                    }
                    next_panes.push(SecWallpaperPane {
                        mon_rect: mon,
                        backdrop_hwnd: bd_hw,
                        video_hwnd: HWND::default(),
                        swap_chain: None,
                        swap_chain_flags: DXGI_SWAP_CHAIN_FLAG(0),
                        swap_chain_buffers: 2,
                        swap_chain_has_frame: false,
                        has_presented_frame: false,
                        paused_by_cover: false,
                        cached_crop: None,
                    });
                }
            }
            for mut unused in old_panes {
                unused.drop_swap_chain();
                for hw in [unused.video_hwnd, unused.backdrop_hwnd] {
                    if !hw.0.is_null() && IsWindow(Some(hw)).as_bool() {
                        let _ = ShowWindow(hw, SW_HIDE);
                        if !self.is_in_mf_call() {
                            if let Ok(p) = GetParent(hw) {
                                if !p.0.is_null() {
                                    let _ = SetParent(hw, None);
                                }
                            }
                            let _ = DestroyWindow(hw);
                        }
                    }
                }
            }
            self.sec_panes = next_panes;
            self.place_behind_icons();
        }
    }

    pub fn place_behind_icons(&mut self) {
        let _ = self.place_behind_icons_tracked();
    }

    /// Places primary and secondary `video_hwnd` and `backdrop_hwnd` behind `SHELLDLL_DefView`.
    /// Returns `true` when `video_hwnd` was reparented to a different host HWND.
    fn place_behind_icons_tracked(&mut self) -> bool {
        if self.hwnd.0.is_null() || !self.enabled {
            return false;
        }
        let mut need_repump = false;
        let mut video_reparented = false;
        unsafe {
            let placement = find_worker_behind_defview();
            self.hosted_behind_defview = !matches!(placement, HostPlacement::DesktopFallback);
            self.worker_split_ready = match placement {
                HostPlacement::ProgmanChild { worker_split_ready, .. } => worker_split_ready,
                HostPlacement::WorkerWChild(_) => true,
                HostPlacement::DesktopFallback => false,
            };
            let show_backdrop = self.backdrop_dib.is_some();
            let bd_child_style = ((WS_CHILD.0 | WS_CLIPSIBLINGS.0)
                | if show_backdrop { WS_VISIBLE.0 } else { 0 }) as isize;

            let host_hw_opt = match placement {
                HostPlacement::ProgmanChild { progman, .. } => Some(progman),
                HostPlacement::WorkerWChild(worker) => Some(worker),
                HostPlacement::DesktopFallback => None,
            };
            let host_screen_rect = host_hw_opt.and_then(|hw| {
                let mut r = RECT::default();
                if GetWindowRect(hw, &mut r).is_ok() {
                    Some(r)
                } else {
                    None
                }
            });

            let mut seat_pair = |vid_hw: HWND,
                                 bd_hw: HWND,
                                 mon: RECT,
                                 vid_has_frame: bool,
                                 track_primary: bool| {
                let (rx, ry, rw, rh) = host_relative_rect(mon, host_screen_rect);
                let has_video = !vid_hw.0.is_null() && IsWindow(Some(vid_hw)).as_bool();
                let show_video = has_video && vid_has_frame;
                let vid_child_style = ((WS_CHILD.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0)
                    | if show_video { WS_VISIBLE.0 } else { 0 }) as isize;
                let cur_parent = if !bd_hw.0.is_null() {
                    GetParent(bd_hw).unwrap_or_default()
                } else {
                    HWND::default()
                };

                match placement {
                    HostPlacement::ProgmanChild {
                        progman,
                        after_defview,
                        ..
                    } => {
                        if has_video {
                            let cur_v_style = GetWindowLongPtrW(vid_hw, GWL_STYLE);
                            let mut vflags = SWP_NOACTIVATE;
                            if (cur_v_style & (WS_CHILD.0 as isize)) == 0 {
                                let _ = SetWindowLongPtrW(vid_hw, GWL_STYLE, vid_child_style);
                                vflags |= SWP_FRAMECHANGED;
                            }
                            if GetParent(vid_hw).unwrap_or_default() != progman {
                                let _ = SetParent(vid_hw, Some(progman));
                                need_repump = true;
                                if track_primary {
                                    video_reparented = true;
                                }
                            }
                            if show_video {
                                vflags |= SWP_SHOWWINDOW;
                            }
                            if track_primary
                                && GetWindow(after_defview, GW_HWNDNEXT).unwrap_or_default()
                                    != vid_hw
                            {
                                need_repump = true;
                            }
                            let _ = SetWindowPos(
                                vid_hw,
                                Some(after_defview),
                                rx,
                                ry,
                                rw,
                                rh,
                                vflags,
                            );
                        }
                        if !bd_hw.0.is_null() && IsWindow(Some(bd_hw)).as_bool() {
                            let mut style_flags = SWP_NOACTIVATE;
                            if cur_parent != progman {
                                let _ = SetParent(bd_hw, Some(progman));
                                need_repump = true;
                            }
                            let cur_style = GetWindowLongPtrW(bd_hw, GWL_STYLE);
                            if (cur_style & (WS_CHILD.0 as isize)) == 0 {
                                let _ = SetWindowLongPtrW(bd_hw, GWL_STYLE, bd_child_style);
                                style_flags |= SWP_FRAMECHANGED;
                            }
                            ensure_backdrop_layered_opaque(bd_hw);
                            if show_backdrop {
                                style_flags |= SWP_SHOWWINDOW;
                            }
                            let insert_after = if has_video { vid_hw } else { after_defview };
                            let _ = SetWindowPos(
                                bd_hw,
                                Some(insert_after),
                                rx,
                                ry,
                                rw,
                                rh,
                                style_flags,
                            );
                        }
                    }
                    HostPlacement::WorkerWChild(worker) => {
                        if has_video {
                            let cur_v_style = GetWindowLongPtrW(vid_hw, GWL_STYLE);
                            let mut vflags = SWP_NOACTIVATE;
                            if (cur_v_style & (WS_CHILD.0 as isize)) == 0 {
                                let _ = SetWindowLongPtrW(vid_hw, GWL_STYLE, vid_child_style);
                                vflags |= SWP_FRAMECHANGED;
                            }
                            if GetParent(vid_hw).unwrap_or_default() != worker {
                                let _ = SetParent(vid_hw, Some(worker));
                                need_repump = true;
                                if track_primary {
                                    video_reparented = true;
                                }
                            }
                            if show_video {
                                vflags |= SWP_SHOWWINDOW;
                            }
                            let _ = SetWindowPos(vid_hw, Some(HWND_TOP), rx, ry, rw, rh, vflags);
                        }
                        if !bd_hw.0.is_null() && IsWindow(Some(bd_hw)).as_bool() {
                            let mut style_flags = SWP_NOACTIVATE;
                            if cur_parent != worker {
                                let _ = SetParent(bd_hw, Some(worker));
                                need_repump = true;
                            }
                            let cur_style = GetWindowLongPtrW(bd_hw, GWL_STYLE);
                            if (cur_style & (WS_CHILD.0 as isize)) == 0 {
                                let _ = SetWindowLongPtrW(bd_hw, GWL_STYLE, bd_child_style);
                                style_flags |= SWP_FRAMECHANGED;
                            }
                            ensure_backdrop_layered_opaque(bd_hw);
                            if show_backdrop {
                                style_flags |= SWP_SHOWWINDOW;
                            }
                            let insert_after = if has_video { vid_hw } else { HWND_TOP };
                            let _ = SetWindowPos(
                                bd_hw,
                                Some(insert_after),
                                rx,
                                ry,
                                rw,
                                rh,
                                style_flags,
                            );
                        }
                    }
                    HostPlacement::DesktopFallback => {
                        if has_video {
                            let mut vflags = SWP_NOACTIVATE;
                            if show_video {
                                vflags |= SWP_SHOWWINDOW;
                            }
                            let _ =
                                SetWindowPos(vid_hw, Some(HWND_BOTTOM), rx, ry, rw, rh, vflags);
                        }
                        if !bd_hw.0.is_null() && IsWindow(Some(bd_hw)).as_bool() {
                            ensure_backdrop_layered_opaque(bd_hw);
                            let mut flags = SWP_NOACTIVATE;
                            if show_backdrop {
                                flags |= SWP_SHOWWINDOW;
                            }
                            let _ =
                                SetWindowPos(bd_hw, Some(HWND_BOTTOM), rx, ry, rw, rh, flags);
                        }
                    }
                }
                if !bd_hw.0.is_null() && IsWindow(Some(bd_hw)).as_bool() {
                    if show_backdrop && !IsWindowVisible(bd_hw).as_bool() {
                        let _ = ShowWindow(bd_hw, SW_SHOW);
                    } else if !show_backdrop && IsWindowVisible(bd_hw).as_bool() {
                        let _ = ShowWindow(bd_hw, SW_HIDE);
                    }
                }
                if show_video && !IsWindowVisible(vid_hw).as_bool() {
                    let _ = ShowWindow(vid_hw, SW_SHOW);
                }
            };

            let primary_has_frame = self.has_presented_frame || self.swap_chain_has_frame;
            seat_pair(
                self.video_hwnd,
                self.hwnd,
                self.screen_rect,
                primary_has_frame,
                true,
            );
            for pane in &self.sec_panes {
                let sec_has_frame = pane.has_presented_frame || pane.swap_chain_has_frame;
                seat_pair(
                    pane.video_hwnd,
                    pane.backdrop_hwnd,
                    pane.mon_rect,
                    sec_has_frame,
                    false,
                );
            }
        }
        if need_repump && !self.static_mode && self.engine.is_some() && !self.paused_by_cover {
            self.pump_frame(true);
        }
        video_reparented
    }

    fn ensure_video_child_window(&mut self) -> bool {
        if self.hwnd.0.is_null() {
            return false;
        }
        unsafe {
            let placement = find_worker_behind_defview();
            let (parent_opt, style) = match placement {
                HostPlacement::ProgmanChild { progman, .. } => {
                    (Some(progman), WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN)
                }
                HostPlacement::WorkerWChild(worker) => {
                    (Some(worker), WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN)
                }
                HostPlacement::DesktopFallback => {
                    (None, WS_POPUP | WS_CLIPSIBLINGS | WS_CLIPCHILDREN)
                }
            };
            let host_rc = parent_opt.and_then(|hw| {
                let mut r = RECT::default();
                if GetWindowRect(hw, &mut r).is_ok() {
                    Some(r)
                } else {
                    None
                }
            });

            let mut need_place = false;
            if self.video_hwnd.0.is_null() || !IsWindow(Some(self.video_hwnd)).as_bool() {
                self.video_hwnd = HWND::default();
                let (rx, ry, rw, rh) = host_relative_rect(self.screen_rect, host_rc);
                let Ok(vid) = CreateWindowExW(
                    WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    w!("AutumnVideoWallpaperSurface"),
                    w!("Autumn Video Surface"),
                    style,
                    rx,
                    ry,
                    rw,
                    rh,
                    parent_opt,
                    None,
                    Some(self.hinst),
                    None,
                ) else {
                    return false;
                };
                self.video_hwnd = vid;
                need_place = true;
            }

            for pane in &mut self.sec_panes {
                if pane.video_hwnd.0.is_null() || !IsWindow(Some(pane.video_hwnd)).as_bool() {
                    pane.video_hwnd = HWND::default();
                    let (rx, ry, rw, rh) = host_relative_rect(pane.mon_rect, host_rc);
                    if let Ok(vid) = CreateWindowExW(
                        WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                        w!("AutumnVideoWallpaperSurface"),
                        w!("Autumn Video Surface"),
                        style,
                        rx,
                        ry,
                        rw,
                        rh,
                        parent_opt,
                        None,
                        Some(self.hinst),
                        None,
                    ) {
                        pane.video_hwnd = vid;
                        need_place = true;
                    }
                }
            }

            if self.place_behind_icons_tracked() {
                // SwapChain HWND was reparented (e.g. Explorer restart): recreate swapchains cleanly.
                self.drop_swap_chain();
                for pane in &mut self.sec_panes {
                    pane.drop_swap_chain();
                }
            } else if need_place {
                self.place_behind_icons();
            }
            true
        }
    }

    fn create_swap_chain_on_hwnd(
        dev: &ID3D11Device,
        target_hwnd: HWND,
        sw: u32,
        sh: u32,
        static_mode: bool,
        use_waitable: bool,
    ) -> Option<(IDXGISwapChain1, DXGI_SWAP_CHAIN_FLAG, u32, HANDLE)> {
        if target_hwnd.0.is_null() {
            return None;
        }
        unsafe {
            let dxgi_dev = dev.cast::<IDXGIDevice>().ok()?;
            let adapter = dxgi_dev.GetAdapter().ok()?;
            let factory = adapter.GetParent::<IDXGIFactory2>().ok()?;
            let candidates = if static_mode || !use_waitable {
                vec![
                    (2u32, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_SWAP_CHAIN_FLAG(0)),
                    (2u32, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_SWAP_CHAIN_FLAG(0)),
                ]
            } else {
                vec![
                    (
                        3u32,
                        DXGI_SWAP_EFFECT_FLIP_DISCARD,
                        DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
                    ),
                    (3u32, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_SWAP_CHAIN_FLAG(0)),
                    (
                        2u32,
                        DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                        DXGI_SWAP_CHAIN_FLAG(0),
                    ),
                ]
            };
            for (buf_count, swap_effect, sc_flag) in candidates {
                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: sw.max(2),
                    Height: sh.max(2),
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    Stereo: BOOL(0),
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT | DXGI_USAGE_BACK_BUFFER,
                    BufferCount: buf_count,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: swap_effect,
                    AlphaMode: DXGI_ALPHA_MODE_UNSPECIFIED,
                    Flags: sc_flag.0 as u32,
                };
                if let Ok(sc) = factory.CreateSwapChainForHwnd(dev, target_hwnd, &desc, None, None) {
                    let _ = factory.MakeWindowAssociation(target_hwnd, DXGI_MWA_NO_ALT_ENTER);
                    let mut waitable_out = HANDLE::default();
                    if sc_flag == DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT {
                        if let Ok(sc2) = sc.cast::<IDXGISwapChain2>() {
                            let _ = sc2.SetMaximumFrameLatency(2);
                            let waitable = sc2.GetFrameLatencyWaitableObject();
                            if !waitable.is_invalid() && !waitable.0.is_null() {
                                waitable_out = waitable;
                            }
                        }
                    }
                    return Some((sc, sc_flag, buf_count, waitable_out));
                }
            }
        }
        None
    }

    fn create_swap_chain_for_size(&mut self, sw: u32, sh: u32) -> bool {
        if self.video_hwnd.0.is_null() {
            return false;
        }
        self.drop_swap_chain();
        if let Some(ref dev) = self.d3d_device {
            if let Some((sc, flags, bufs, waitable)) =
                Self::create_swap_chain_on_hwnd(dev, self.video_hwnd, sw, sh, self.static_mode, true)
            {
                self.swap_chain_flags = flags;
                self.swap_chain_buffers = bufs;
                self.frame_latency_waitable = waitable;
                self.swap_chain = Some(sc);
                return true;
            }
        }
        false
    }

    fn ensure_d3d_device_and_swap_chain(&mut self) -> bool {
        if self.hwnd.0.is_null() || !self.ensure_video_child_window() {
            return false;
        }
        unsafe {
            // If a static image created a non-VIDEO_SUPPORT device earlier and we are now starting
            // live video playback, recreate the device with VIDEO_SUPPORT so DXVA hardware decode works.
            let need_video_upgrade = !self.static_mode
                && !self.active_theme.is_shader()
                && self.d3d_device.is_some()
                && !self.device_has_video_support
                && self.decode_mode == VideoDecodeMode::Unknown;
            let device_lost = self
                .d3d_device
                .as_ref()
                .is_some_and(|dev| dev.GetDeviceRemovedReason().is_err());
            if device_lost || need_video_upgrade {
                self.drop_swap_chain();
                self.shader_renderer = None;
                self.secondary_shader_renderer = None;
                self.secondary_active_theme = LiveWallpaperTheme::None;
                self.dxgi_mgr = None;
                self.clear_sample_textures();
                self.d3d_device = None;
                self.device_has_video_support = false;
                self.decode_mode = VideoDecodeMode::Unknown;
            }

            if self.d3d_device.is_none() {
                let mut dev_opt: Option<ID3D11Device> = None;
                let mut chosen_adapter: Option<IDXGIAdapter> = None;
                self.adapter_name.clear();
                if let Ok(fac) = CreateDXGIFactory1::<IDXGIFactory1>() {
                    let mut idx = 0u32;
                    while let Ok(ad1) = fac.EnumAdapters1(idx) {
                        if let Ok(desc) = ad1.GetDesc1() {
                            let is_sw = (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0;
                            if !is_sw {
                                let end = desc
                                    .Description
                                    .iter()
                                    .position(|&c| c == 0)
                                    .unwrap_or(desc.Description.len());
                                self.adapter_name =
                                    String::from_utf16_lossy(&desc.Description[..end]);
                                chosen_adapter = ad1.cast::<IDXGIAdapter>().ok();
                                break;
                            }
                        }
                        idx += 1;
                        if idx >= 8 {
                            break;
                        }
                    }
                }

                let primary_flags = if self.static_mode {
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT
                } else {
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT
                };
                let (drv_type, adapter_ref) = if let Some(ref ad) = chosen_adapter {
                    (D3D_DRIVER_TYPE_UNKNOWN, Some(ad))
                } else {
                    (D3D_DRIVER_TYPE_HARDWARE, None)
                };

                let mut used_video_flags = primary_flags
                    == (D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT);
                let mut used_warp = false;
                let mut res = D3D11CreateDevice(
                    adapter_ref,
                    drv_type,
                    HMODULE::default(),
                    primary_flags,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut dev_opt),
                    None,
                    None,
                );
                if res.is_err() && used_video_flags {
                    used_video_flags = false;
                    res = D3D11CreateDevice(
                        adapter_ref,
                        drv_type,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut dev_opt),
                        None,
                        None,
                    );
                }
                if res.is_err() {
                    used_video_flags = false;
                    used_warp = true;
                    self.adapter_name = "Microsoft Basic Render Driver (WARP)".to_string();
                    res = D3D11CreateDevice(
                        None,
                        D3D_DRIVER_TYPE_WARP,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut dev_opt),
                        None,
                        None,
                    );
                }
                if res.is_err() {
                    return false;
                }
                let mut has_video_dev = false;
                if let Some(ref dev) = dev_opt {
                    if let Ok(mt) = dev.cast::<ID3D11Multithread>() {
                        let _ = mt.SetMultithreadProtected(true);
                    }
                    if let Ok(dxgi3) = dev.cast::<IDXGIDevice3>() {
                        let _ = dxgi3.SetMaximumFrameLatency(2);
                    }
                    has_video_dev = used_video_flags && dev.cast::<ID3D11VideoDevice>().is_ok();
                }
                self.device_has_video_support = has_video_dev;
                self.decode_mode = if self.static_mode {
                    VideoDecodeMode::Unknown
                } else if used_warp {
                    VideoDecodeMode::WarpSoftware
                } else if has_video_dev {
                    VideoDecodeMode::HardwareDxva
                } else {
                    VideoDecodeMode::SoftwareCpu
                };
                self.d3d_device = dev_opt;
            }

            if self.swap_chain.is_none() {
                let (sw, sh) = self.swap_dims();
                let _ = self.create_swap_chain_for_size(sw, sh);
            }
        }
        self.d3d_device.is_some() && self.swap_chain.is_some()
    }

    fn ensure_dxgi(&mut self) -> bool {
        if !self.ensure_d3d_device_and_swap_chain() {
            return false;
        }
        unsafe {
            if self.dxgi_mgr.is_none() {
                if let Some(ref dev) = self.d3d_device {
                    let mut reset_token = 0u32;
                    let mut mgr_opt: Option<IMFDXGIDeviceManager> = None;
                    if MFCreateDXGIDeviceManager(&mut reset_token, &mut mgr_opt).is_ok() {
                        if let Some(ref mgr) = mgr_opt {
                            if let Ok(unk) = dev.cast::<windows::core::IUnknown>() {
                                if mgr.ResetDevice(&unk, reset_token).is_ok() {
                                    self.dxgi_mgr = mgr_opt;
                                } else if self.decode_mode == VideoDecodeMode::HardwareDxva {
                                    self.decode_mode = VideoDecodeMode::SoftwareCpu;
                                }
                            }
                        }
                    } else if self.decode_mode == VideoDecodeMode::HardwareDxva {
                        self.decode_mode = VideoDecodeMode::SoftwareCpu;
                    }
                }
            }
        }
        self.d3d_device.is_some() && self.dxgi_mgr.is_some() && self.swap_chain.is_some()
    }

    /// Presents a top-down 32-bpp opaque BGRA image directly onto the Win11-proven
    /// `video_hwnd` Flip-Model DXGI SwapChain (both buffers) with zero Media Foundation
    /// commit and 0% CPU/GPU usage after upload.
    /// Always re-presents AFTER `video_hwnd` is visible and seated behind `SHELLDLL_DefView`,
    /// explicitly distinguishing `S_OK` vs `DXGI_STATUS_OCCLUDED` vs device/swapchain errors.
    fn present_bgra_to_swap_chain(&mut self, bgra: &[u8], w: u32, h: u32) -> PresentOutcome {
        let valid_len = (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
            .is_some_and(|n| n > 0 && bgra.len() >= n);
        if !valid_len {
            return PresentOutcome::Failed;
        }

        for attempt in 0..2 {
            if attempt > 0 {
                self.drop_swap_chain();
                self.dxgi_mgr = None;
                self.clear_sample_textures();
                self.d3d_device = None;
                self.device_has_video_support = false;
                self.decode_mode = VideoDecodeMode::Unknown;
            }
            if !self.ensure_d3d_device_and_swap_chain() {
                continue;
            }
            // Verify swapchain buffer size matches `(w, h)` so D3D11 `CopyResource` never silently drops.
            let mut need_recreate_sc = false;
            if let Some(ref sc) = self.swap_chain {
                unsafe {
                    if let Ok(sc_desc) = sc.GetDesc1() {
                        if sc_desc.Width != w || sc_desc.Height != h {
                            let resized = sc
                                .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, self.swap_chain_flags)
                                .is_ok();
                            let verified = resized
                                && sc
                                    .GetDesc1()
                                    .map(|d| d.Width == w && d.Height == h)
                                    .unwrap_or(false);
                            if !verified {
                                need_recreate_sc = true;
                            }
                        }
                    } else {
                        need_recreate_sc = true;
                    }
                }
            }
            if need_recreate_sc {
                self.drop_swap_chain();
                if !self.create_swap_chain_for_size(w, h) {
                    continue;
                }
            }

            let (Some(dev), Some(mut sc)) = (self.d3d_device.clone(), self.swap_chain.clone()) else {
                continue;
            };

            let src_res_opt = unsafe {
                let tex_desc = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_IMMUTABLE,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    CPUAccessFlags: 0,
                    MiscFlags: 0,
                };
                let init_data = D3D11_SUBRESOURCE_DATA {
                    pSysMem: bgra.as_ptr() as *const c_void,
                    SysMemPitch: w * 4,
                    SysMemSlicePitch: 0,
                };
                let mut tex_opt: Option<ID3D11Texture2D> = None;
                if dev
                    .CreateTexture2D(&tex_desc, Some(&init_data), Some(&mut tex_opt))
                    .is_ok()
                {
                    tex_opt.and_then(|t| t.cast::<ID3D11Resource>().ok())
                } else {
                    None
                }
            };
            let Some(src_res) = src_res_opt else {
                continue;
            };
            let Ok(ctx) = (unsafe { dev.GetImmediateContext() }) else {
                continue;
            };

            let was_visible = unsafe {
                !self.video_hwnd.0.is_null() && IsWindowVisible(self.video_hwnd).as_bool()
            };

            // Pass 1 (pre-show prime): if `video_hwnd` is hidden, fill buffers first so showing it
            // never flashes a black frame.
            let waitable_h = self.frame_latency_waitable;
            let prime_count = self.swap_chain_buffers.clamp(2, 3);
            if !was_visible {
                unsafe {
                    for _ in 0..prime_count {
                        if let Ok(back_buf) = sc.GetBuffer::<ID3D11Texture2D>(0) {
                            if let Ok(dst_res) = back_buf.cast::<ID3D11Resource>() {
                                ctx.CopyResource(&dst_res, &src_res);
                                if !waitable_h.0.is_null() {
                                    let _ = WaitForSingleObject(waitable_h, 32);
                                }
                                let _ = sc.Present(0, DXGI_PRESENT(0));
                            }
                        }
                    }
                }
            }

            // Ensure `video_hwnd` is seated behind `SHELLDLL_DefView` and VISIBLE before final Flip.
            self.swap_chain_has_frame = true;
            self.has_presented_frame = true;
            let reparented = self.place_behind_icons_tracked();
            unsafe {
                if !self.video_hwnd.0.is_null() && !IsWindowVisible(self.video_hwnd).as_bool() {
                    let _ = ShowWindow(self.video_hwnd, SW_SHOW);
                }
            }
            if reparented {
                // Flip-Model swapchain parent changed: recreate on the visible parented HWND.
                self.drop_swap_chain();
                if !self.create_swap_chain_for_size(w, h) {
                    continue;
                }
                let Some(fresh_sc) = self.swap_chain.clone() else {
                    continue;
                };
                sc = fresh_sc;
            }

            // Pass 2 (authoritative visible Flip-Model commit): present buffers while
            // `video_hwnd` is visible and inspect exact HRESULT (`S_OK` vs `DXGI_STATUS_OCCLUDED`).
            let waitable_h2 = self.frame_latency_waitable;
            let mut presented_ok = false;
            let mut saw_occluded = false;
            let mut saw_error = false;
            let pass2_count = self.swap_chain_buffers.clamp(2, 3);
            unsafe {
                for _ in 0..pass2_count {
                    let Ok(back_buf) = sc.GetBuffer::<ID3D11Texture2D>(0) else {
                        saw_error = true;
                        break;
                    };
                    let Ok(dst_res) = back_buf.cast::<ID3D11Resource>() else {
                        saw_error = true;
                        break;
                    };
                    ctx.CopyResource(&dst_res, &src_res);
                    if !waitable_h2.0.is_null() {
                        let _ = WaitForSingleObject(waitable_h2, 32);
                    }
                    let hr = sc.Present(0, DXGI_PRESENT(0));
                    if hr.0 == 0 {
                        presented_ok = true;
                    } else if hr.0 == DXGI_STATUS_OCCLUDED_HR {
                        saw_occluded = true;
                    } else {
                        saw_error = true;
                        break;
                    }
                }
            }
            if saw_error {
                self.swap_chain_has_frame = false;
                self.has_presented_frame = false;
                continue;
            }
            if presented_ok {
                self.present_bgra_on_sec_panes(bgra, w, h);
                return PresentOutcome::Presented;
            }
            if saw_occluded {
                self.present_bgra_on_sec_panes(bgra, w, h);
                return PresentOutcome::Occluded;
            }
        }

        self.swap_chain_has_frame = false;
        self.has_presented_frame = false;
        PresentOutcome::Failed
    }

    fn present_bgra_on_sec_panes(&mut self, bgra: &[u8], w: u32, h: u32) {
        if self.sec_panes.is_empty() {
            return;
        }
        let Some(dev) = self.d3d_device.clone() else {
            return;
        };
        let Ok(ctx) = (unsafe { dev.GetImmediateContext() }) else {
            return;
        };
        let mut any_new_show = false;
        for pane in &mut self.sec_panes {
            if pane.video_hwnd.0.is_null() || unsafe { !IsWindow(Some(pane.video_hwnd)).as_bool() } {
                continue;
            }
            let (pw, ph) = pane.swap_dims();
            let mut need_create = pane.swap_chain.is_none();
            if let Some(ref sc) = pane.swap_chain {
                if let Ok(desc) = unsafe { sc.GetDesc1() } {
                    if desc.Width != pw || desc.Height != ph {
                        if unsafe {
                            sc.ResizeBuffers(0, pw, ph, DXGI_FORMAT_UNKNOWN, pane.swap_chain_flags)
                        }
                        .is_err()
                        {
                            need_create = true;
                        }
                    }
                } else {
                    need_create = true;
                }
            }
            if need_create {
                pane.drop_swap_chain();
                if let Some((sc, fl, bc, _)) =
                    Self::create_swap_chain_on_hwnd(&dev, pane.video_hwnd, pw, ph, true, false)
                {
                    pane.swap_chain_flags = fl;
                    pane.swap_chain_buffers = bc;
                    pane.swap_chain = Some(sc);
                }
            }
            let Some(ref sc) = pane.swap_chain else {
                continue;
            };
            let cropped = resample_bgra_cover(bgra, w, h, pw, ph);
            let tex_desc = D3D11_TEXTURE2D_DESC {
                Width: pw,
                Height: ph,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let init_data = D3D11_SUBRESOURCE_DATA {
                pSysMem: cropped.as_ptr() as *const c_void,
                SysMemPitch: pw * 4,
                SysMemSlicePitch: 0,
            };
            let mut tex_opt: Option<ID3D11Texture2D> = None;
            let src_res_opt = unsafe {
                if dev
                    .CreateTexture2D(&tex_desc, Some(&init_data), Some(&mut tex_opt))
                    .is_ok()
                {
                    tex_opt.and_then(|t| t.cast::<ID3D11Resource>().ok())
                } else {
                    None
                }
            };
            let Some(src_res) = src_res_opt else {
                continue;
            };
            unsafe {
                for _ in 0..pane.swap_chain_buffers.clamp(2, 3) {
                    if let Ok(back_buf) = sc.GetBuffer::<ID3D11Texture2D>(0) {
                        if let Ok(dst_res) = back_buf.cast::<ID3D11Resource>() {
                            ctx.CopyResource(&dst_res, &src_res);
                            let _ = sc.Present(0, DXGI_PRESENT(0));
                        }
                    }
                }
            }
            pane.swap_chain_has_frame = true;
            if !pane.has_presented_frame {
                pane.has_presented_frame = true;
                any_new_show = true;
            }
        }
        if any_new_show {
            self.place_behind_icons();
        }
    }

    fn swap_dims(&self) -> (u32, u32) {
        swap_dims_for(self.screen_w, self.screen_h)
    }

    pub fn trim_gpu_memory(&self) {
        unsafe {
            if let Some(ref dev) = self.d3d_device {
                if let Ok(ctx) = dev.GetImmediateContext() {
                    ctx.ClearState();
                    ctx.Flush();
                }
                if let Ok(dxgi3) = dev.cast::<IDXGIDevice3>() {
                    dxgi3.Trim();
                }
            }
        }
    }

    /// Starts or stops the dedicated VSync-aligned frame pacer thread.
    /// Instead of a fixed 33ms low-priority `WM_TIMER` (which starves behind UI repaints and
    /// quantizes to 31–47ms), the pacer synchronizes with `DwmFlush()` and posts coalesced
    /// `WM_WP_PUMP` messages matching monitor refresh / `wallpaper_fps_cap` cadence.
    fn set_frame_timer(&mut self, run: bool) {
        if self.hwnd.0.is_null() {
            if let Some(stop) = self.pacer_stop.take() {
                stop.store(true, Ordering::Release);
            }
            self.timer_on = false;
            self.pump_queued.store(false, Ordering::Release);
            return;
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_WP_FRAME);
        }
        if run {
            self.sync_pacer_cadence();
            if self.timer_on && self.pacer_stop.is_some() {
                return;
            }
            let stop = Arc::new(AtomicBool::new(false));
            let stop_c = stop.clone();
            let interval_us = self.pacer_interval_us.clone();
            let pump_queued = self.pump_queued.clone();
            pump_queued.store(false, Ordering::Release);
            let hwnd_raw = self.hwnd.0 as usize;
            let spawned = std::thread::Builder::new()
                .name("autumn-wp-pacer".to_string())
                .spawn(move || {
                    let mut last_post = Instant::now() - Duration::from_millis(50);
                    while !stop_c.load(Ordering::Acquire) && !WP_OS_EXIT.load(Ordering::Acquire) {
                        let hw = HWND(hwnd_raw as *mut c_void);
                        unsafe {
                            if hw.0.is_null() || !IsWindow(Some(hw)).as_bool() {
                                break;
                            }
                        }
                        let target_us = interval_us.load(Ordering::Acquire).clamp(8_000, 33_333);
                        let dwm_ok = unsafe { DwmFlush().is_ok() };
                        if !dwm_ok {
                            std::thread::sleep(Duration::from_micros(target_us));
                        }
                        if stop_c.load(Ordering::Acquire) || WP_OS_EXIT.load(Ordering::Acquire) {
                            break;
                        }
                        // Allow 1.5ms VSync phase lead so 60Hz VSync (~16.6ms) never skips
                        // every other tick when target_us == 16_666us.
                        if last_post.elapsed().as_micros() as u64 + 1_500 >= target_us {
                            last_post = Instant::now();
                            if !pump_queued.swap(true, Ordering::AcqRel) {
                                unsafe {
                                    let _ = PostMessageW(
                                        Some(hw),
                                        WM_WP_PUMP,
                                        WPARAM(0),
                                        LPARAM(0),
                                    );
                                }
                            }
                        }
                    }
                })
                .is_ok();
            if spawned {
                self.pacer_stop = Some(stop);
                self.timer_on = true;
            } else {
                // Fallback if OS thread creation fails
                let ms = (self.pacer_interval_us.load(Ordering::Acquire) / 1000).clamp(16, 33) as u32;
                unsafe {
                    let _ = SetTimer(Some(self.hwnd), TIMER_WP_FRAME, ms, None);
                }
                self.timer_on = true;
            }
        } else {
            if let Some(stop) = self.pacer_stop.take() {
                stop.store(true, Ordering::Release);
            }
            self.pump_queued.store(false, Ordering::Release);
            self.timer_on = false;
        }
    }

    /// Reads a D3D11 BGRA texture (`sw x sh`) to CPU memory via a temporary staging texture,
    /// returning `Some(bgra)` only if the frame contains visible non-black pixels.
    unsafe fn readback_texture_bgra(
        dev: &ID3D11Device,
        src_tex: &ID3D11Texture2D,
        sw: u32,
        sh: u32,
    ) -> Option<Vec<u8>> {
        let st_desc = D3D11_TEXTURE2D_DESC {
            Width: sw,
            Height: sh,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut st_tex_opt: Option<ID3D11Texture2D> = None;
        if dev.CreateTexture2D(&st_desc, None, Some(&mut st_tex_opt)).is_err() {
            return None;
        }
        let st_tex = st_tex_opt?;
        let ctx = dev.GetImmediateContext().ok()?;
        let rt_res = src_tex.cast::<ID3D11Resource>().ok()?;
        let st_res = st_tex.cast::<ID3D11Resource>().ok()?;
        ctx.CopyResource(&st_res, &rt_res);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        if ctx.Map(&st_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_err() {
            return None;
        }
        let row_bytes = (sw * 4) as usize;
        let mut bgra = vec![0u8; row_bytes * (sh as usize)];
        let pitch = mapped.RowPitch as usize;
        let src_ptr = mapped.pData as *const u8;
        let mut ok = false;
        if !src_ptr.is_null() && pitch >= row_bytes {
            for row in 0..(sh as usize) {
                let s_slice = std::slice::from_raw_parts(src_ptr.add(row * pitch), row_bytes);
                bgra[row * row_bytes..(row + 1) * row_bytes].copy_from_slice(s_slice);
            }
            ok = true;
        }
        ctx.Unmap(&st_res, 0);
        if ok && is_non_blank_bgra(&bgra, sw, sh) {
            Some(bgra)
        } else {
            None
        }
    }

    /// Captures the exact currently decoded frame into an opaque 24-bpp GDI DIB (~6.6 MB) on
    /// `backdrop_hwnd`, dropping temporary D3D11 textures immediately.
    /// Uses a 3-tier fallback (live `TransferVideoFrame` -> live DXGI backbuffer copy -> full-res
    /// Shell/WIC poster decode) and validates non-blank pixels so the wallpaper NEVER blanks.
    fn capture_current_frame_to_backdrop(&mut self, eng: &IMFMediaEngine) -> bool {
        let (sw, sh) = self.swap_dims();
        // Tier 1: Direct live `TransferVideoFrame` while decoder is still hot
        if let Some(dev) = self.d3d_device.clone() {
            let _mf = MfCallGuard::enter();
            unsafe {
                if eng.HasVideo().as_bool() {
                    let rt_desc = D3D11_TEXTURE2D_DESC {
                        Width: sw,
                        Height: sh,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                        CPUAccessFlags: 0,
                        MiscFlags: 0,
                    };
                    let mut rt_tex_opt: Option<ID3D11Texture2D> = None;
                    if dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_tex_opt)).is_ok() {
                        if let Some(rt_tex) = rt_tex_opt {
                            let crop = self.compute_crop_rect(eng);
                            let dst = RECT {
                                left: 0,
                                top: 0,
                                right: sw as i32,
                                bottom: sh as i32,
                            };
                            if eng.TransferVideoFrame(&rt_tex, Some(&crop), &dst, None).is_ok() {
                                if let Some(bgra) = Self::readback_texture_bgra(&dev, &rt_tex, sw, sh) {
                                    if let Some(dib) = StaticDib::from_bgra_top_down(sw, sh, &bgra) {
                                        self.backdrop_dib = Some(dib);
                                        return true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // Tier 2: Read directly from the currently presented DXGI swapchain backbuffer
            if let Some(sc) = self.swap_chain.clone() {
                unsafe {
                    if let Ok(back_buf) = sc.GetBuffer::<ID3D11Texture2D>(0) {
                        if let Some(bgra) = Self::readback_texture_bgra(&dev, &back_buf, sw, sh) {
                            if let Some(dib) = StaticDib::from_bgra_top_down(sw, sh, &bgra) {
                                self.backdrop_dib = Some(dib);
                                return true;
                            }
                        }
                    }
                }
            }
        }
        // Tier 3: Full-resolution Shell/MF poster frame fallback
        if !self.active_path.is_empty() {
            if let Some(bgra) = decode_wallpaper_thumbnail_bgra(&self.active_path, sw, sh) {
                if is_non_blank_bgra(&bgra, sw, sh) {
                    if let Some(dib) = StaticDib::from_bgra_top_down(sw, sh, &bgra) {
                        self.backdrop_dib = Some(dib);
                        return true;
                    }
                }
            }
        }
        self.backdrop_dib.is_some()
    }

    fn start_player(&mut self, video_path: &str) {
        self.trimmed_initial = false;
        self.static_mode = false;
        self.monitor_hz = query_primary_monitor_refresh_hz();
        self.sync_pacer_cadence();
        self.last_presented_at = None;
        self.ensure_window();
        if !self.mf_started {
            self.mf_started = unsafe { MFStartup(MF_API_VERSION, 0).is_ok() };
        }
        if !self.ensure_dxgi() {
            self.post_state_notify();
            return;
        }
        if let Some(eng) = self.engine.clone() {
            self.set_frame_timer(false);
            self.paused_by_cover = false;
            self.pending_cover_pause = false;
            self.pause_trimmed = false;
            self.pause_started_at = None;
            self.has_presented_frame = false;
            self.sample_dirty = true;
            self.palette_slots.reset();
            self.player_started_at = Some(Instant::now());
            let reuse_ok = {
                let _mf = MfCallGuard::enter();
                unsafe {
                    let _ = eng.Pause();
                    let _ = eng.SetLoop(true);
                    let _ = eng.SetAutoPlay(true);
                    let _ = eng.SetMuted(self.mute || self.volume_pct == 0);
                    let _ = eng.SetVolume((self.volume_pct as f64 / 100.0).clamp(0.0, 1.0));
                    let bstr = BSTR::from(video_path);
                    eng.SetSource(&bstr).is_ok() && {
                        let _ = eng.Load();
                        let _ = eng.Play();
                        true
                    }
                }
            };
            if reuse_ok {
                self.cached_crop = None;
                self.native_video_size = (0, 0);
                self.end_poll_ticks = 0;
                self.place_behind_icons();
                self.set_frame_timer(true);
                self.post_state_notify();
                return;
            }
        }
        self.stop_player_only();
        unsafe {
            let mut attrs_opt: Option<IMFAttributes> = None;
            if MFCreateAttributes(&mut attrs_opt, 4).is_err() {
                return;
            }
            let Some(attrs) = attrs_opt else {
                return;
            };
            let cb: IMFMediaEngineNotify = WallpaperNotifyCallback { hwnd: self.hwnd }.into();
            if attrs.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &cb).is_err() {
                return;
            }
            if let Some(ref mgr) = self.dxgi_mgr {
                let _ = attrs.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, mgr);
            }
            let _ = attrs.SetUINT32(
                &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
                DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
            );
            // Use standard Media Engine mode (0) so Media Foundation decodes prerecorded MP4/WebM
            // videos cleanly via DXVA hardware decode with zero stalls; periodic `trim_gpu_memory()`
            // on loop boundaries & every 240 frames + full pipeline reclaim while covered prevents
            // DXVA driver heap accumulation.
            let eng_opt: Option<IMFMediaEngine> = {
                let _mf = MfCallGuard::enter();
                CoCreateInstance::<_, IMFMediaEngineClassFactory>(
                    &CLSID_MFMediaEngineClassFactory,
                    None,
                    CLSCTX_INPROC_SERVER,
                )
                .ok()
                .and_then(|factory| factory.CreateInstance(0, &attrs).ok())
                .map(|eng| {
                    let _ = eng.SetLoop(true);
                    let _ = eng.SetAutoPlay(true);
                    let _ = eng.SetMuted(self.mute || self.volume_pct == 0);
                    let _ = eng.SetVolume((self.volume_pct as f64 / 100.0).clamp(0.0, 1.0));
                    let bstr = BSTR::from(video_path);
                    let _ = eng.SetSource(&bstr);
                    let _ = eng.Load();
                    let _ = eng.Play();
                    eng
                })
            };
            let Some(eng) = eng_opt else {
                return;
            };

            self._cb = Some(cb);
            self.engine = Some(eng);
            self.paused_by_cover = false;
            self.pending_cover_pause = false;
            self.pause_trimmed = false;
            self.pause_started_at = None;
            self.sample_dirty = true;
            self.palette_slots.reset();
            self.initial_settle_done = false;
            self.player_started_at = Some(Instant::now());
            self.last_palette_sample = None;
            self.last_presented_at = None;
            self.place_behind_icons();
            self.set_frame_timer(true);
            self.post_state_notify();
        }
    }

    fn stop_player_only(&mut self) {
        self.set_frame_timer(false);
        if let Some(eng) = self.engine.take() {
            unsafe {
                let _ = eng.Shutdown();
            }
        }
        self._cb = None;
        self.paused_by_cover = false;
        self.pending_cover_pause = false;
        self.pause_trimmed = false;
        self.pause_started_at = None;
        self.has_presented_frame = false;
        self.cached_crop = None;
        self.native_video_size = (0, 0);
        self.end_poll_ticks = 0;
        self.initial_settle_done = false;
        self.player_started_at = None;
        self.last_palette_sample = None;
        self.last_presented_at = None;
        self.palette_slots.reset();
    }

    /// Reclaims heavyweight Media Foundation & DXVA decoder commit (~300+ MB) while keeping the
    /// warm D3D11 device + Flip-Model DXGI `swap_chain` + `video_hwnd` alive on screen holding its
    /// last presented frame — zero GPU readback stall, zero GDI copy, and fast resume.
    fn release_media_engine_keep_swapchain(&mut self) {
        self.set_frame_timer(false);
        if let Some(eng) = self.engine.take() {
            unsafe {
                let _ = eng.Shutdown();
            }
        }
        self._cb = None;
        self.clear_sample_textures();
        self.dxgi_mgr = None;
        self.cached_crop = None;
        self.native_video_size = (0, 0);
        self.end_poll_ticks = 0;
        self.pending_cover_pause = false;
        self.has_presented_frame = false;
        self.trim_gpu_memory();
        crate::config::trim_process_working_set();
    }

    /// Releases the heavyweight video pipeline (IMFMediaEngine, DXGI SwapChain, D3D11 device,
    /// staging textures, `video_hwnd`, and Media Foundation runtime) while KEEPING `backdrop_hwnd`
    /// and its `backdrop_dib` alive & visible so the desktop wallpaper NEVER closes or goes blank.
    fn release_video_pipeline_keep_backdrop(&mut self) {
        self.set_frame_timer(false);
        if let Some(eng) = self.engine.take() {
            unsafe {
                let _ = eng.Shutdown();
            }
        }
        self._cb = None;
        self.clear_sample_textures();
        self.cached_crop = None;
        self.native_video_size = (0, 0);
        self.end_poll_ticks = 0;
        self.drop_swap_chain();
        self.shader_renderer = None;
        self.secondary_shader_renderer = None;
        self.secondary_active_theme = LiveWallpaperTheme::None;
        self.dxgi_mgr = None;
        self.trim_gpu_memory();
        self.d3d_device = None;
        self.device_has_video_support = false;
        self.decode_mode = VideoDecodeMode::Unknown;
        if self.mf_started && !self.is_in_mf_call() {
            unsafe {
                let _ = MFShutdown();
            }
            self.mf_started = false;
        }
        if !self.video_hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.video_hwnd, SW_HIDE);
                if !self.is_in_mf_call() {
                    if let Ok(p) = GetParent(self.video_hwnd) {
                        if !p.0.is_null() {
                            let _ = SetParent(self.video_hwnd, None);
                        }
                    }
                    let _ = DestroyWindow(self.video_hwnd);
                    self.video_hwnd = HWND::default();
                }
            }
        }
        let reentrant = self.is_in_mf_call();
        for pane in &mut self.sec_panes {
            if !pane.video_hwnd.0.is_null() {
                unsafe {
                    let _ = ShowWindow(pane.video_hwnd, SW_HIDE);
                    if !reentrant {
                        if let Ok(p) = GetParent(pane.video_hwnd) {
                            if !p.0.is_null() {
                                let _ = SetParent(pane.video_hwnd, None);
                            }
                        }
                        let _ = DestroyWindow(pane.video_hwnd);
                        pane.video_hwnd = HWND::default();
                    }
                }
            }
            pane.has_presented_frame = false;
        }
        self.has_presented_frame = false;
        self.pending_cover_pause = false;
        // Now that the sibling video surface is gone, ensure the layered backdrop sits right behind
        // SHELLDLL_DefView and is freshly painted on Windows 11 24H2/26H2.
        if self.backdrop_dib.is_some() {
            self.place_behind_icons();
            self.paint_backdrop_now();
        }
        crate::config::trim_process_working_set();
    }

    /// Tears down Media Foundation decoder/timers while keeping the D3D11 device,
    /// `video_hwnd`, and Flip-Model DXGI SwapChain ready for static image presentation.
    fn release_video_decoder_only(&mut self) {
        self.stop_player_only();
        self.clear_sample_textures();
        self.dxgi_mgr = None;
        if self.mf_started && !self.is_in_mf_call() {
            unsafe {
                let _ = MFShutdown();
            }
            self.mf_started = false;
        }
        self.trim_gpu_memory();
    }

    fn release_backend_resources(&mut self) {
        self.static_load_gen = self.static_load_gen.wrapping_add(1);
        self.static_load_state = StaticLoadState::Idle;
        self.pending_static_frame = None;
        self.static_needs_represent = false;
        self.set_static_retry_timer(false);
        self.release_video_pipeline_keep_backdrop();
        self.backdrop_dib = None;
        self.static_mode = false;
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                if !self.is_in_mf_call() {
                    if let Ok(p) = GetParent(self.hwnd) {
                        if !p.0.is_null() {
                            let _ = SetParent(self.hwnd, None);
                        }
                    }
                    let _ = DestroyWindow(self.hwnd);
                    self.hwnd = HWND::default();
                }
            }
        }
        crate::config::trim_process_working_set();
    }

    pub fn stop_player(&mut self) {
        self.stop_player_only();
        self.release_backend_resources();
    }

    /// Returns the primary display bounds currently tracked by the wallpaper engine.
    pub fn primary_mon_rect(&self) -> RECT {
        self.screen_rect
    }

    /// Returns the screen bounds of all active secondary wallpaper panes in deterministic order.
    pub fn secondary_mon_rects(&self) -> Vec<RECT> {
        self.sec_panes.iter().map(|p| p.mon_rect).collect()
    }

    /// Per-monitor cover/fullscreen pause: each display pauses independently so focusing or
    /// maximizing an app/game on Monitor 1 NEVER freezes Live Wallpaper on an uncovered Monitor 2.
    /// Only stops the shared frame timer / decoder when *every* active wallpaper display is covered.
    pub fn update_pause_for_monitors(&mut self, pause_primary: bool, pause_sec: &[bool]) {
        if !self.enabled {
            return;
        }
        let prev_pri = self.primary_paused_by_cover;
        self.primary_paused_by_cover = pause_primary;
        let mut any_pane_resumed = prev_pri && !pause_primary;
        for (i, pane) in self.sec_panes.iter_mut().enumerate() {
            let next_p = pause_sec.get(i).copied().unwrap_or(pause_primary);
            if pane.paused_by_cover && !next_p {
                any_pane_resumed = true;
            }
            pane.paused_by_cover = next_p;
        }
        let all_paused = compute_all_monitors_paused(
            self.primary_paused_by_cover,
            &self.sec_panes.iter().map(|p| p.paused_by_cover).collect::<Vec<_>>(),
        );
        self.update_pause_for_cover_global(all_paused);
        if any_pane_resumed && !all_paused && !self.paused_by_cover {
            self.pump_frame(true);
        }
    }

    /// Pauses/resumes video playback when all active desktop displays are covered.
    /// Never blanks or closes the desktop wallpaper: captures the last video frame to the GDI
    /// `backdrop_hwnd` before reclaiming Media Foundation / DXVA / D3D11 commit memory.
    /// In static mode, when the desktop uncovers (`!should_pause`), immediately retries any
    /// occluded Flip-Model present so photos applied while covered snap into view immediately.
    pub fn is_paused_by_cover(&self) -> bool {
        self.paused_by_cover
    }

    pub fn update_pause_for_cover(&mut self, should_pause: bool) {
        let sec_flags = vec![should_pause; self.sec_panes.len()];
        self.update_pause_for_monitors(should_pause, &sec_flags);
    }

    fn update_pause_for_cover_global(&mut self, should_pause: bool) {
        if !self.enabled {
            return;
        }
        if self.active_theme.is_shader() {
            if should_pause && !self.paused_by_cover {
                if !self.has_presented_frame
                    && self
                        .player_started_at
                        .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
                {
                    self.pending_cover_pause = true;
                    return;
                }
                self.pending_cover_pause = false;
                self.paused_by_cover = true;
                self.pause_started_at = Some(Instant::now());
                self.set_frame_timer(false);
                self.trim_gpu_memory();
            } else if !should_pause && self.paused_by_cover {
                self.pending_cover_pause = false;
                self.paused_by_cover = false;
                self.pause_started_at = None;
                self.last_shader_tick = Some(Instant::now());
                self.set_frame_timer(true);
                self.pump_frame(true);
            }
            return;
        }
        if self.static_mode {
            if !should_pause && (self.static_needs_represent || !self.worker_split_ready) {
                self.static_retry_ticks = 0;
                self.retry_static_represent();
            }
            return;
        }
        if self.engine.is_none() {
            if !should_pause && !self.active_path.is_empty() && Path::new(&self.active_path).exists() {
                let path = self.active_path.clone();
                self.paused_by_cover = false;
                self.pause_trimmed = false;
                self.pause_started_at = None;
                self.start_player(&path);
            }
            return;
        }
        let Some(eng) = self.engine.clone() else {
            return;
        };
        if should_pause && !self.paused_by_cover {
            // If playback was just started and Frame #1 hasn't presented to `video_hwnd` yet,
            // wait up to 3s for Frame #1 so the DXGI SwapChain holds the real frame instead of
            // pausing before `video_hwnd` is shown (e.g., booting while maximized).
            if !self.has_presented_frame
                && self
                    .player_started_at
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(3))
            {
                self.pending_cover_pause = true;
                return;
            }
            self.pending_cover_pause = false;
            self.paused_by_cover = true;
            self.pause_trimmed = false;
            self.pause_started_at = Some(Instant::now());
            self.set_frame_timer(false);
            {
                let _mf = MfCallGuard::enter();
                unsafe {
                    let _ = eng.Pause();
                }
            }
            self.trim_gpu_memory();
        } else if should_pause && self.paused_by_cover {
            let has_frozen_swapchain = self.swap_chain.is_some() && self.swap_chain_has_frame;
            let reclaim_delay_ms = compute_cover_reclaim_delay_ms(
                self.trim_on_pause,
                self.native_video_size.0,
                self.native_video_size.1,
            );
            // Automatically reclaim heavyweight IMFMediaEngine decoder/surface commit (~300-500 MB
            // on 4K videos) once covered for `reclaim_delay_ms`, whenever the Flip-Model SwapChain
            // already holds the exact frozen last frame (zero blanking, zero flash), or when the
            // user explicitly enabled `trim_on_pause` via the backdrop fallback.
            if (has_frozen_swapchain || self.trim_on_pause)
                && !self.pause_trimmed
                && self
                    .pause_started_at
                    .is_some_and(|at| at.elapsed() >= Duration::from_millis(reclaim_delay_ms))
            {
                self.pause_trimmed = true;
                {
                    let _mf = MfCallGuard::enter();
                    let cur_t = unsafe { eng.GetCurrentTime() };
                    if cur_t.is_finite() && cur_t > 0.1 {
                        self.pending_resume_sec = cur_t;
                    }
                }
                if has_frozen_swapchain {
                    // Drop IMFMediaEngine decoder/demuxer (~300-500 MB) while keeping the
                    // Flip-Model DXGI SwapChain & `video_hwnd` alive on screen with its exact
                    // frozen frame (Win11 24H2/26H2 RaisedDesktop safe, zero blanking).
                    drop(eng);
                    self.release_media_engine_keep_swapchain();
                } else {
                    if self.backdrop_dib.is_none() {
                        let _ = self.capture_current_frame_to_backdrop(&eng);
                    }
                    if self.backdrop_dib.is_some() {
                        drop(eng);
                        self.release_video_pipeline_keep_backdrop();
                    }
                }
            }
        } else if !should_pause {
            self.pending_cover_pause = false;
            if self.paused_by_cover {
                self.paused_by_cover = false;
                self.pause_trimmed = false;
                self.pause_started_at = None;
                {
                    let _mf = MfCallGuard::enter();
                    unsafe {
                        let _ = eng.Play();
                    }
                }
                self.set_frame_timer(true);
                self.pump_frame(true);
            }
        }
    }

    pub fn handle_display_change(&mut self) {
        if !self.enabled {
            return;
        }
        self.monitor_hz = query_primary_monitor_refresh_hz();
        self.sync_pacer_cadence();
        self.ensure_window();
        if self.static_mode {
            let path = self.active_path.clone();
            if !path.is_empty() && Path::new(&path).is_file() {
                // Re-decode and re-present asynchronously for the new monitor resolution.
                self.start_static_image(&path);
            }
            return;
        }
        let _ = self.ensure_video_child_window();
        let (sw, sh) = self.swap_dims();
        if let Some(ref sc) = self.swap_chain {
            unsafe {
                let _ = sc.ResizeBuffers(
                    0,
                    sw,
                    sh,
                    DXGI_FORMAT_UNKNOWN,
                    self.swap_chain_flags,
                );
            }
        }
        for pane in &mut self.sec_panes {
            pane.cached_crop = None;
            let (pw, ph) = pane.swap_dims();
            if let Some(ref sc) = pane.swap_chain {
                unsafe {
                    let _ = sc.ResizeBuffers(
                        0,
                        pw,
                        ph,
                        DXGI_FORMAT_UNKNOWN,
                        pane.swap_chain_flags,
                    );
                }
            }
        }
        self.pump_frame(true);
    }

    fn compute_crop_rect(&mut self, eng: &IMFMediaEngine) -> MFVideoNormalizedRect {
        if let Some((cw, ch, rect)) = self.cached_crop {
            if cw == self.screen_w && ch == self.screen_h {
                return rect;
            }
        }
        let mut vw = 0u32;
        let mut vh = 0u32;
        unsafe {
            if eng.GetNativeVideoSize(Some(&mut vw), Some(&mut vh)).is_ok()
                && vw > 0
                && vh > 0
                && self.screen_w > 0
                && self.screen_h > 0
            {
                self.native_video_size = (vw, vh);
                let va = vw as f32 / vh as f32;
                let ma = self.screen_w as f32 / self.screen_h as f32;
                let rect = if (va - ma).abs() < 0.01 {
                    MFVideoNormalizedRect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 }
                } else if va > ma {
                    let keep = (ma / va).clamp(0.1, 1.0);
                    let pad = (1.0 - keep) * 0.5;
                    MFVideoNormalizedRect { left: pad, top: 0.0, right: 1.0 - pad, bottom: 1.0 }
                } else {
                    let keep = (va / ma).clamp(0.1, 1.0);
                    let pad = (1.0 - keep) * 0.5;
                    MFVideoNormalizedRect { left: 0.0, top: pad, right: 1.0, bottom: 1.0 - pad }
                };
                self.cached_crop = Some((self.screen_w, self.screen_h, rect));
                return rect;
            }
        }
        MFVideoNormalizedRect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 }
    }

    fn start_shader_theme(&mut self, cfg: &AppConfig) {
        self.release_video_decoder_only();
        self.static_load_gen = self.static_load_gen.wrapping_add(1);
        self.static_load_state = StaticLoadState::Idle;
        self.pending_static_frame = None;
        self.static_needs_represent = false;
        self.set_static_retry_timer(false);
        self.backdrop_dib = None;
        self.static_mode = false;
        self.paused_by_cover = false;
        self.pause_trimmed = false;
        self.pending_cover_pause = false;
        self.pause_started_at = None;
        self.has_presented_frame = false;
        self.swap_chain_has_frame = false;
        self.active_theme = cfg.wallpaper_theme;
        self.shader_err = false;
        self.sample_dirty = true;
        self.initial_settle_done = false;
        self.player_started_at = Some(Instant::now());
        self.last_shader_tick = Some(Instant::now());
        self.monitor_hz = query_primary_monitor_refresh_hz();
        self.sync_pacer_cadence();

        self.ensure_window();
        if let Some(ref dev) = self.d3d_device {
            if unsafe { dev.GetDeviceRemovedReason().is_err() } {
                self.clear_sample_textures();
                self.drop_swap_chain();
                for pane in &mut self.sec_panes {
                    pane.drop_swap_chain();
                }
                self.shader_renderer = None;
                self.secondary_shader_renderer = None;
                self.d3d_device = None;
                self.device_has_video_support = false;
            }
        }
        if !self.ensure_d3d_device_and_swap_chain() {
            self.shader_err = true;
            return;
        }
        let Some(dev) = self.d3d_device.clone() else {
            self.shader_err = true;
            return;
        };
        if self.shader_renderer.is_none() {
            match LiveShaderRenderer::new(&dev) {
                Ok(sr) => self.shader_renderer = Some(sr),
                Err(_) => {
                    self.shader_err = true;
                    return;
                }
            }
        }
        if let Some(ref mut sr) = self.shader_renderer {
            sr.set_spatial_ai_notify(self.ai_depth_notify_hwnd, self.ai_depth_notify_msg);
            sr.set_spatial_options(self.spatial_ctrl, self.spatial_use_24h);
            sr.set_spatial_now_playing(&self.spatial_now_playing);
            if sr.ensure_theme(&dev, cfg.wallpaper_theme, self.theme_variant).is_err() {
                self.shader_err = true;
                return;
            }
            sr.set_cosmos_options(self.cosmos_show_info_hud, self.cosmos_show_scale_ruler, None);
        }
        if cfg.wallpaper_theme.uses_custom_photo_backdrop() {
            self.sync_shader_custom_backdrop(&cfg.wallpaper_path);
        } else if let Some(ref mut sr) = self.shader_renderer {
            sr.clear_custom_backdrop();
        }
        self.sync_secondary_shader_renderer(cfg);
        self.place_behind_icons();
        self.pump_shader_frame(true);
        self.set_frame_timer(true);
    }

    fn sync_secondary_shader_renderer(&mut self, cfg: &AppConfig) {
        let want_sec = if self.wallpaper_span_monitors {
            None
        } else {
            resolve_secondary_shader_theme_ex(
                self.secondary_enabled && !self.sec_panes.is_empty(),
                self.active_theme,
                cfg.secondary_wallpaper_theme,
                &cfg.wallpaper_path,
                &cfg.secondary_wallpaper_path,
            )
        };
        let Some(sec_theme) = want_sec else {
            self.secondary_shader_renderer = None;
            self.secondary_active_theme = LiveWallpaperTheme::None;
            return;
        };
        let Some(dev) = self.d3d_device.clone() else {
            self.secondary_shader_renderer = None;
            self.secondary_active_theme = LiveWallpaperTheme::None;
            return;
        };
        let created = if self.secondary_shader_renderer.is_none() {
            match LiveShaderRenderer::new(&dev) {
                Ok(sr) => {
                    self.secondary_shader_renderer = Some(sr);
                    true
                }
                Err(_) => {
                    self.secondary_active_theme = LiveWallpaperTheme::None;
                    return;
                }
            }
        } else {
            false
        };
        if created || self.secondary_active_theme != sec_theme {
            if let Some(ref mut sec_sr) = self.secondary_shader_renderer {
                sec_sr.set_spatial_ai_notify(self.ai_depth_notify_hwnd, self.ai_depth_notify_msg);
                sec_sr.set_spatial_options(self.spatial_ctrl, self.spatial_use_24h);
                sec_sr.set_spatial_now_playing(&self.spatial_now_playing);
                if sec_sr
                    .ensure_theme(&dev, sec_theme, self.secondary_theme_variant)
                    .is_err()
                {
                    self.secondary_shader_renderer = None;
                    self.secondary_active_theme = LiveWallpaperTheme::None;
                    return;
                }
            }
            self.secondary_active_theme = sec_theme;
            if sec_theme.uses_custom_photo_backdrop() {
                let sec_p = if !cfg.secondary_wallpaper_path.is_empty() {
                    cfg.secondary_wallpaper_path.clone()
                } else {
                    cfg.wallpaper_path.clone()
                };
                self.sync_secondary_custom_backdrop(&sec_p, false);
            }
        }
    }

    fn sync_secondary_custom_backdrop(&mut self, path: &str, force_reload: bool) {
        if self.secondary_active_theme != LiveWallpaperTheme::SpatialPhotoStudio
            && !self.secondary_active_theme.uses_custom_photo_backdrop()
        {
            return;
        }
        let (pw, ph) = self
            .sec_panes
            .first()
            .map(|p| p.swap_dims())
            .unwrap_or_else(|| self.swap_dims());
        let (max_w, max_h) = (pw.clamp(1080, 3840), ph.clamp(1080, 3840));
        let (Some(dev), Some(ref mut ssr)) = (self.d3d_device.clone(), &mut self.secondary_shader_renderer)
        else {
            return;
        };
        if is_static_image_wallpaper_path(path) && Path::new(path).is_file() {
            if !force_reload && ssr.custom_backdrop_path().eq_ignore_ascii_case(path) {
                return;
            }
            if let Some((bgra, w, h)) = load_static_image_bgra(path, max_w, max_h) {
                ssr.set_custom_backdrop_bgra(&dev, path, &bgra, w, h);
                return;
            }
        }
        if self.secondary_active_theme == LiveWallpaperTheme::SpatialPhotoStudio {
            if let Some(win_wp) = crate::spatial_photo_engine::detect_windows_current_wallpaper_path() {
                if !force_reload && ssr.custom_backdrop_path().eq_ignore_ascii_case(&win_wp) {
                    return;
                }
                if let Some((bgra, w, h)) = load_static_image_bgra(&win_wp, max_w, max_h) {
                    ssr.set_custom_backdrop_bgra(&dev, &win_wp, &bgra, w, h);
                }
            }
        }
    }

    fn sync_shader_custom_backdrop(&mut self, path: &str) {
        self.sync_shader_custom_backdrop_ex(path, false);
    }

    /// Returns the exact BGRA decode dimensions used for Spatial Photo 3D so background AI Depth
    /// pre-warming computes a bit-identical content hash for instant cache hits on Frame 1.
    #[cfg_attr(not(feature = "store-plus"), allow(dead_code))]
    pub fn spatial_decode_dims(&self) -> (u32, u32) {
        let (sw, sh) = self.swap_dims();
        (sw.clamp(1280, 3840), sh.clamp(720, 2160))
    }

    /// Replays the chosen Spatial Photo 3D transition effect immediately live on desktop.
    pub fn preview_spatial_transition(&mut self, style: u8) -> bool {
        let Some(dev) = self.d3d_device.clone() else {
            return false;
        };
        let mut triggered = false;
        if let Some(ref mut sr) = self.shader_renderer {
            if sr.trigger_spatial_transition_preview(&dev, style) {
                triggered = true;
            }
        }
        if let Some(ref mut ssr) = self.secondary_shader_renderer {
            if ssr.trigger_spatial_transition_preview(&dev, style) {
                triggered = true;
            }
        }
        if triggered {
            self.pump_frame(true);
        }
        triggered
    }

    fn sync_shader_custom_backdrop_ex(&mut self, path: &str, force_reload: bool) {
        let (sw, sh) = self.swap_dims();
        let is_spatial = self.active_theme == LiveWallpaperTheme::SpatialPhotoStudio;
        let (max_w, max_h) = if is_spatial {
            (sw.clamp(1280, 3840), sh.clamp(720, 2160))
        } else {
            (sw.min(1920), sh.min(1200))
        };
        let (Some(dev), Some(ref mut sr)) = (self.d3d_device.clone(), &mut self.shader_renderer) else {
            return;
        };
        let sec_sr = &mut self.secondary_shader_renderer;
        let sec_spatial = self.secondary_active_theme == LiveWallpaperTheme::SpatialPhotoStudio
            && self.secondary_active_path.trim().is_empty();
        if is_static_image_wallpaper_path(path) && Path::new(path).is_file() {
            let need_pri = force_reload || !sr.custom_backdrop_path().eq_ignore_ascii_case(path);
            let need_sec = sec_spatial
                && sec_sr
                    .as_ref()
                    .map(|s| force_reload || !s.custom_backdrop_path().eq_ignore_ascii_case(path))
                    .unwrap_or(false);
            if !need_pri && !need_sec {
                return;
            }
            if let Some((bgra, w, h)) = load_static_image_bgra(path, max_w, max_h) {
                if need_pri {
                    sr.set_custom_backdrop_bgra(&dev, path, &bgra, w, h);
                }
                if need_sec {
                    if let Some(ref mut ssr) = *sec_sr {
                        ssr.set_custom_backdrop_bgra(&dev, path, &bgra, w, h);
                    }
                }
                return;
            }
        }
        // For Spatial Photo 3D, if the user hasn't picked a custom photo yet, bring their current
        // Windows desktop wallpaper to life automatically (zero blank black screen!).
        if is_spatial {
            if let Some(win_wp) = crate::spatial_photo_engine::detect_windows_current_wallpaper_path() {
                let need_pri = force_reload || !sr.custom_backdrop_path().eq_ignore_ascii_case(&win_wp);
                let need_sec = sec_spatial
                    && sec_sr
                        .as_ref()
                        .map(|s| force_reload || !s.custom_backdrop_path().eq_ignore_ascii_case(&win_wp))
                        .unwrap_or(false);
                if !need_pri && !need_sec {
                    return;
                }
                if let Some((bgra, w, h)) = load_static_image_bgra(&win_wp, max_w, max_h) {
                    if need_pri {
                        sr.set_custom_backdrop_bgra(&dev, &win_wp, &bgra, w, h);
                    }
                    if need_sec {
                        if let Some(ref mut ssr) = *sec_sr {
                            ssr.set_custom_backdrop_bgra(&dev, &win_wp, &bgra, w, h);
                        }
                    }
                    return;
                }
            }
            if force_reload {
                let (fw, fh) = (1280u32, 720u32);
                let fallback =
                    crate::spatial_photo_engine::synthesize_fallback_twilight_photo_bgra(fw, fh);
                sr.set_custom_backdrop_bgra(&dev, "__spatial_fallback__", &fallback, fw, fh);
                if sec_spatial {
                    if let Some(ref mut ssr) = *sec_sr {
                        ssr.set_custom_backdrop_bgra(&dev, "__spatial_fallback__", &fallback, fw, fh);
                    }
                }
            }
            return;
        }
        sr.clear_custom_backdrop();
    }

    fn enqueue_async_shader_palette_sample(&mut self, smooth: bool) -> bool {
        const SW: u32 = 64;
        const SH: u32 = 36;
        if !self.ensure_sample_textures(SW, SH) {
            return false;
        }
        let Some(slot) = self.palette_slots.acquire_write_slot() else {
            return false;
        };
        let (Some(dev), Some(rt_tex), Some(st_tex), Some(ref mut sr)) = (
            self.d3d_device.clone(),
            self.sample_rt_tex.clone(),
            self.sample_st_tex[slot].clone(),
            &mut self.shader_renderer,
        ) else {
            return false;
        };
        sr.set_display_span([0.0, 0.0, 1.0, 1.0], None);
        if sr.render_display_only(&dev, &rt_tex, SW, SH).is_err() {
            return false;
        }
        unsafe {
            let Ok(ctx) = dev.GetImmediateContext() else {
                return false;
            };
            let (Ok(rt_res), Ok(st_res)) = (
                rt_tex.cast::<ID3D11Resource>(),
                st_tex.cast::<ID3D11Resource>(),
            ) else {
                return false;
            };
            ctx.CopyResource(&st_res, &rt_res);
        }
        self.palette_slots.mark_submitted(slot, smooth);
        true
    }

    fn pump_shader_frame(&mut self, force_current: bool) {
        if self.chameleon_enabled && self.palette_slots.any_in_flight() {
            if self.poll_async_palette_readback()
                && !self.notify_hwnd.0.is_null()
                && self.notify_msg != 0
            {
                unsafe {
                    let _ = PostMessageW(
                        Some(self.notify_hwnd),
                        self.notify_msg,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }

        // Cold-boot & Explorer self-healing guard: if Win11 24H2/26H2 finished splitting `WorkerW`
        // after startup or DWM buried/hid `video_hwnd`, re-seat & rebind cleanly with zero manual toggle!
        let verify_interval = if !self.worker_split_ready || !self.is_behind_defview() {
            Duration::from_millis(450)
        } else {
            Duration::from_millis(2500)
        };
        let due_verify = self
            .last_host_verify
            .map(|t| t.elapsed() >= verify_interval)
            .unwrap_or(true);
        if due_verify {
            self.last_host_verify = Some(Instant::now());
            if !self.is_shader_surface_healthy() && self.has_presented_frame {
                let was_split = self.worker_split_ready;
                let reparented = self.place_behind_icons_tracked();
                if (!was_split && self.worker_split_ready) || reparented {
                    self.drop_swap_chain();
                    for pane in &mut self.sec_panes {
                        pane.drop_swap_chain();
                    }
                    self.swap_chain_has_frame = false;
                    self.has_presented_frame = false;
                    let _ = self.ensure_d3d_device_and_swap_chain();
                    self.place_behind_icons();
                } else {
                    unsafe {
                        if !self.video_hwnd.0.is_null()
                            && IsWindow(Some(self.video_hwnd)).as_bool()
                            && !IsWindowVisible(self.video_hwnd).as_bool()
                        {
                            let _ = ShowWindow(self.video_hwnd, SW_SHOW);
                        }
                    }
                }
            }
        }

        if !force_current {
            let min_us = compute_min_present_interval_us(self.fps_cap);
            if min_us > 0 {
                if let Some(last) = self.last_presented_at {
                    if (last.elapsed().as_micros() as u64) < min_us {
                        return;
                    }
                }
            }
        }

        let now = Instant::now();
        let dt = self
            .last_shader_tick
            .map(|t| now.duration_since(t).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(0.004, 0.05);
        self.last_shader_tick = Some(now);

        let (sw, sh) = self.swap_dims();
        let step_cfg = LiveShaderStepConfig {
            theme: self.active_theme,
            variant: self.theme_variant,
            speed_pct: self.theme_speed_pct,
            mouse_react: self.mouse_react,
            audio_react: self.audio_react,
            audio_bands: self.audio_bands,
        };
        let waitable_h = self.frame_latency_waitable;
        let mon_rect = self.screen_rect;
        let mouse_react = self.mouse_react;

        let sec_active_theme = self.secondary_active_theme;
        let span_active = self.wallpaper_span_monitors && !self.sec_panes.is_empty();
        let (input_rect, primary_span_uv, sec_span_uvs, span_virt_dims) = if span_active {
            let sec_rects: Vec<RECT> = self.sec_panes.iter().map(|p| p.mon_rect).collect();
            let (vrect, p_uv, s_uvs) = compute_virtual_span_layout(mon_rect, &sec_rects);
            let vw = (vrect.right - vrect.left).max(1) as u32;
            let vh = (vrect.bottom - vrect.top).max(1) as u32;
            (vrect, p_uv, s_uvs, Some((vw, vh)))
        } else {
            (mon_rect, [0.0, 0.0, 1.0, 1.0], Vec::new(), None)
        };

        let presented = {
            let (Some(dev), Some(sc), Some(ref mut sr)) = (
                self.d3d_device.clone(),
                self.swap_chain.clone(),
                &mut self.shader_renderer,
            ) else {
                return;
            };
            let sec_sr_opt = &mut self.secondary_shader_renderer;
            let skip_primary = self.primary_paused_by_cover && !force_current;
            let mut primary_ok = false;
            let mut any_presented = false;
            let mut device_lost = false;
            if !skip_primary {
                sr.poll_desktop_input(input_rect, dt, mouse_react);
                sr.set_display_span(primary_span_uv, span_virt_dims);
                match unsafe { sc.GetBuffer::<ID3D11Texture2D>(0) } {
                    Err(_) => {
                        device_lost = unsafe { dev.GetDeviceRemovedReason().is_err() };
                    }
                    Ok(back_buf) => {
                        if sr
                            .step_and_render(&dev, &back_buf, sw, sh, dt, step_cfg)
                            .is_err()
                        {
                            device_lost = unsafe { dev.GetDeviceRemovedReason().is_err() };
                        } else {
                            let ready = if !waitable_h.0.is_null() {
                                let wait_ms = if force_current { 16 } else { 4 };
                                unsafe { WaitForSingleObject(waitable_h, wait_ms) == WAIT_OBJECT_0 }
                            } else {
                                true
                            };
                            if ready {
                                let present_hr = unsafe { sc.Present(0, DXGI_PRESENT(0)) };
                                primary_ok = present_hr.is_ok();
                                any_presented |= primary_ok;
                                device_lost = is_dxgi_device_lost_hr(present_hr.0);
                            }
                        }
                    }
                }
            }
            if !device_lost && !self.sec_panes.is_empty() && (primary_ok || skip_primary) {
                let sec_step_cfg = LiveShaderStepConfig {
                    theme: sec_active_theme,
                    variant: self.secondary_theme_variant,
                    ..step_cfg
                };
                let mut primary_sim_stepped = primary_ok;
                for (pane_idx, pane) in self.sec_panes.iter_mut().enumerate() {
                    if pane.paused_by_cover && !force_current {
                        continue;
                    }
                    if pane.video_hwnd.0.is_null()
                        || unsafe { !IsWindow(Some(pane.video_hwnd)).as_bool() }
                    {
                        continue;
                    }
                    let (pw, ph) = pane.swap_dims();
                    if pane.swap_chain.is_none() {
                        if let Some((ssc, fl, bc, _)) = Self::create_swap_chain_on_hwnd(
                            &dev,
                            pane.video_hwnd,
                            pw,
                            ph,
                            false,
                            false,
                        ) {
                            pane.swap_chain_flags = fl;
                            pane.swap_chain_buffers = bc;
                            pane.swap_chain = Some(ssc);
                        }
                    }
                    if let Some(ref sec_sc) = pane.swap_chain {
                        if let Ok(sec_bb) = unsafe { sec_sc.GetBuffer::<ID3D11Texture2D>(0) } {
                            let pane_span_uv = if span_active {
                                sec_span_uvs
                                    .get(pane_idx)
                                    .copied()
                                    .unwrap_or([0.0, 0.0, 1.0, 1.0])
                            } else {
                                [0.0, 0.0, 1.0, 1.0]
                            };
                            let rendered = if let (false, true, Some(ref mut sec_sr)) = (
                                span_active,
                                sec_active_theme.is_shader(),
                                sec_sr_opt.as_mut(),
                            ) {
                                sec_sr.set_display_span([0.0, 0.0, 1.0, 1.0], None);
                                sec_sr.poll_desktop_input(pane.mon_rect, dt, mouse_react);
                                sec_sr
                                    .step_and_render(&dev, &sec_bb, pw, ph, dt, sec_step_cfg)
                                    .is_ok()
                            } else if !primary_sim_stepped {
                                // Primary monitor is covered/paused while this mirrored/spanned secondary
                                // monitor is uncovered: step the simulation directly onto this pane!
                                sr.poll_desktop_input(
                                    if span_active { input_rect } else { pane.mon_rect },
                                    dt,
                                    mouse_react,
                                );
                                sr.set_display_span(pane_span_uv, span_virt_dims);
                                let ok = sr
                                    .step_and_render(&dev, &sec_bb, pw, ph, dt, step_cfg)
                                    .is_ok();
                                primary_sim_stepped = ok;
                                ok
                            } else {
                                sr.set_display_span(pane_span_uv, span_virt_dims);
                                sr.render_display_only(&dev, &sec_bb, pw, ph).is_ok()
                            };
                            if rendered {
                                let sec_hr = unsafe { sec_sc.Present(0, DXGI_PRESENT(0)) };
                                if is_dxgi_device_lost_hr(sec_hr.0) {
                                    device_lost = true;
                                    break;
                                }
                                if sec_hr.is_ok() {
                                    pane.swap_chain_has_frame = true;
                                    pane.has_presented_frame = true;
                                    any_presented = true;
                                    unsafe {
                                        if !IsWindowVisible(pane.video_hwnd).as_bool() {
                                            let _ = ShowWindow(pane.video_hwnd, SW_SHOW);
                                        }
                                    }
                                }
                            } else if unsafe { dev.GetDeviceRemovedReason().is_err() } {
                                device_lost = true;
                                break;
                            }
                        }
                    }
                }
            }
            (any_presented, device_lost)
        };

        if presented.1 {
            self.recover_shader_device_lost();
            return;
        }
        let presented = presented.0;

        if presented {
            self.last_presented_at = Some(Instant::now());
            self.swap_chain_has_frame = true;
            if !self.has_presented_frame {
                self.has_presented_frame = true;
                self.place_behind_icons();
                unsafe {
                    if !self.video_hwnd.0.is_null() {
                        let _ = ShowWindow(self.video_hwnd, SW_SHOW);
                    }
                }
            }
            if self.pending_cover_pause && !self.paused_by_cover {
                self.pending_cover_pause = false;
                self.update_pause_for_cover(true);
                return;
            }
            if self.chameleon_enabled {
                let do_initial = self.sample_dirty;
                let do_periodic = !do_initial
                    && self
                        .last_palette_sample
                        .map(|t| now.duration_since(t) >= Duration::from_millis(2400))
                        .unwrap_or(true);
                if do_initial || do_periodic {
                    if self.enqueue_async_shader_palette_sample(!do_initial) {
                        self.sample_dirty = false;
                        self.initial_settle_done = true;
                        self.last_palette_sample = Some(now);
                    }
                }
            }
            self.frame_count = self.frame_count.wrapping_add(1);
        }
    }

    /// Recovers gracefully from a Windows GPU driver reset (`DXGI_ERROR_DEVICE_REMOVED` /
    /// `DXGI_ERROR_DEVICE_RESET` / TDR) during live shader rendering with a 2-second cooldown.
    fn recover_shader_device_lost(&mut self) {
        let now = Instant::now();
        if self
            .last_device_reset
            .map(|t| now.duration_since(t) < Duration::from_secs(2))
            .unwrap_or(false)
        {
            return;
        }
        self.last_device_reset = Some(now);
        self.clear_sample_textures();
        self.drop_swap_chain();
        for pane in &mut self.sec_panes {
            pane.drop_swap_chain();
        }
        self.shader_renderer = None;
        self.secondary_shader_renderer = None;
        self.d3d_device = None;
        self.device_has_video_support = false;
        self.has_presented_frame = false;
        self.swap_chain_has_frame = false;
        if !self.active_theme.is_shader() {
            return;
        }
        if !self.ensure_d3d_device_and_swap_chain() {
            return;
        }
        let Some(dev) = self.d3d_device.clone() else {
            return;
        };
        if let Ok(mut sr) = LiveShaderRenderer::new(&dev) {
            sr.set_spatial_ai_notify(self.ai_depth_notify_hwnd, self.ai_depth_notify_msg);
            sr.set_spatial_options(self.spatial_ctrl, self.spatial_use_24h);
            sr.set_spatial_now_playing(&self.spatial_now_playing);
            if sr.ensure_theme(&dev, self.active_theme, self.theme_variant).is_ok() {
                sr.set_cosmos_options(self.cosmos_show_info_hud, self.cosmos_show_scale_ruler, None);
                self.shader_renderer = Some(sr);
                self.shader_err = false;
                if self.active_theme.uses_custom_photo_backdrop() {
                    let p = self.active_path.clone();
                    self.sync_shader_custom_backdrop(&p);
                }
            }
        }
        if self.secondary_active_theme.is_shader() && self.secondary_enabled && !self.sec_panes.is_empty() {
            if let Ok(mut sec_sr) = LiveShaderRenderer::new(&dev) {
                sec_sr.set_spatial_ai_notify(self.ai_depth_notify_hwnd, self.ai_depth_notify_msg);
                sec_sr.set_spatial_options(self.spatial_ctrl, self.spatial_use_24h);
                sec_sr.set_spatial_now_playing(&self.spatial_now_playing);
                if sec_sr
                    .ensure_theme(&dev, self.secondary_active_theme, self.secondary_theme_variant)
                    .is_ok()
                {
                    sec_sr.set_cosmos_options(
                        self.cosmos_show_info_hud,
                        self.cosmos_show_scale_ruler,
                        None,
                    );
                    self.secondary_shader_renderer = Some(sec_sr);
                    if self.secondary_active_theme.uses_custom_photo_backdrop() {
                        let sec_p = if !self.secondary_active_path.is_empty() {
                            self.secondary_active_path.clone()
                        } else {
                            self.active_path.clone()
                        };
                        self.sync_secondary_custom_backdrop(&sec_p, true);
                    }
                }
            }
        }
    }

    /// Presents a newly decoded GPU frame cleanly. When `OnVideoStreamTick` indicates
    /// no new frame is ready (including during loop seek/rewind), skips `Present`
    /// so the previous front-buffer frame stays visible with 0ms black flash.
    fn pump_frame(&mut self, force_current: bool) {
        if self.active_theme.is_shader() {
            self.pump_shader_frame(force_current);
            return;
        }
        if self.is_in_mf_call() {
            return;
        }
        // Drain any completed async GPU->CPU Chameleon readback first (non-blocking DO_NOT_WAIT).
        if self.chameleon_enabled && self.palette_slots.any_in_flight() {
            if self.poll_async_palette_readback()
                && !self.notify_hwnd.0.is_null()
                && self.notify_msg != 0
            {
                unsafe {
                    let _ = PostMessageW(
                        Some(self.notify_hwnd),
                        self.notify_msg,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }

        // Enforce user FPS Cap cleanly (30 / 60 FPS) without skipping forced frames.
        if !force_current {
            let min_us = compute_min_present_interval_us(self.fps_cap);
            if min_us > 0 {
                if let Some(last) = self.last_presented_at {
                    if (last.elapsed().as_micros() as u64) < min_us {
                        return;
                    }
                }
            }
        }

        let (sw, sh) = self.swap_dims();
        let crop = match (self.engine.clone(), self.swap_chain.as_ref()) {
            (Some(eng), Some(_)) => self.compute_crop_rect(&eng),
            _ => return,
        };
        let waitable_h = self.frame_latency_waitable;
        let presented = {
            let (Some(ref eng), Some(ref sc)) = (&self.engine, &self.swap_chain) else {
                return;
            };
            let _mf = MfCallGuard::enter();
            unsafe {
                if !eng.HasVideo().as_bool() {
                    return;
                }
                let new_frame = matches!(eng.OnVideoStreamTick(), Ok(pts) if pts != i64::MIN);
                if new_frame {
                    self.end_poll_ticks = 0;
                } else if !force_current {
                    // Check IsEnded() every 4 idle ticks (~65–130ms) instead of 30 (~1s) so
                    // loops restart seamlessly even if MF's ENDED callback arrives late.
                    self.end_poll_ticks = self.end_poll_ticks.wrapping_add(1);
                    if self.end_poll_ticks >= 4 {
                        self.end_poll_ticks = 0;
                        if eng.IsEnded().as_bool() {
                            let _ = eng.SetCurrentTime(0.0);
                            let _ = eng.Play();
                            self.trim_gpu_memory();
                        }
                    }
                    return;
                }
                let skip_primary = self.primary_paused_by_cover && !force_current;
                let mut any_ok = false;
                if !skip_primary {
                    let Ok(back_buf) = sc.GetBuffer::<ID3D11Texture2D>(0) else {
                        return;
                    };
                    let dst = RECT {
                        left: 0,
                        top: 0,
                        right: sw as i32,
                        bottom: sh as i32,
                    };
                    if eng.TransferVideoFrame(&back_buf, Some(&crop), &dst, None).is_err() {
                        return;
                    }
                    // Wait strictly 1:1 right before Present() so the waitable swapchain semaphore
                    // can never leak if TransferVideoFrame returns an error on a seek frame.
                    if !waitable_h.0.is_null() {
                        let wait_ms = if force_current { 16 } else { 4 };
                        if WaitForSingleObject(waitable_h, wait_ms) != WAIT_OBJECT_0 {
                            return;
                        }
                    }
                    any_ok = sc.Present(0, DXGI_PRESENT(0)).is_ok();
                }
                if (any_ok || skip_primary) && !self.sec_panes.is_empty() {
                    let mut vw = self.native_video_size.0;
                    let mut vh = self.native_video_size.1;
                    if vw == 0 || vh == 0 {
                        let _ = eng.GetNativeVideoSize(Some(&mut vw), Some(&mut vh));
                        if vw > 0 && vh > 0 {
                            self.native_video_size = (vw, vh);
                        }
                    }
                    if let Some(ref dev) = self.d3d_device {
                        for pane in &mut self.sec_panes {
                            if pane.paused_by_cover && !force_current {
                                continue;
                            }
                            if pane.video_hwnd.0.is_null()
                                || !IsWindow(Some(pane.video_hwnd)).as_bool()
                            {
                                continue;
                            }
                            let (pw, ph) = pane.swap_dims();
                            if pane.swap_chain.is_none() {
                                if let Some((ssc, fl, bc, _)) = Self::create_swap_chain_on_hwnd(
                                    dev,
                                    pane.video_hwnd,
                                    pw,
                                    ph,
                                    false,
                                    false,
                                ) {
                                    pane.swap_chain_flags = fl;
                                    pane.swap_chain_buffers = bc;
                                    pane.swap_chain = Some(ssc);
                                }
                            }
                            if let Some(ref sec_sc) = pane.swap_chain {
                                if let Ok(sec_bb) = sec_sc.GetBuffer::<ID3D11Texture2D>(0) {
                                    let sec_crop = if let Some((cw, ch, tv_w, tv_h, cr)) =
                                        pane.cached_crop
                                    {
                                        if cw == pw as i32
                                            && ch == ph as i32
                                            && tv_w == vw
                                            && tv_h == vh
                                        {
                                            cr
                                        } else {
                                            let cr2 = compute_aspect_crop_norm(
                                                vw,
                                                vh,
                                                pw as i32,
                                                ph as i32,
                                            );
                                            pane.cached_crop =
                                                Some((pw as i32, ph as i32, vw, vh, cr2));
                                            cr2
                                        }
                                    } else {
                                        let cr2 =
                                            compute_aspect_crop_norm(vw, vh, pw as i32, ph as i32);
                                        pane.cached_crop =
                                            Some((pw as i32, ph as i32, vw, vh, cr2));
                                        cr2
                                    };
                                    let sec_dst = RECT {
                                        left: 0,
                                        top: 0,
                                        right: pw as i32,
                                        bottom: ph as i32,
                                    };
                                    if eng
                                        .TransferVideoFrame(&sec_bb, Some(&sec_crop), &sec_dst, None)
                                        .is_ok()
                                    {
                                        if sec_sc.Present(0, DXGI_PRESENT(0)).is_ok() {
                                            pane.swap_chain_has_frame = true;
                                            pane.has_presented_frame = true;
                                            any_ok = true;
                                            if !IsWindowVisible(pane.video_hwnd).as_bool() {
                                                let _ = ShowWindow(pane.video_hwnd, SW_SHOW);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                any_ok
            }
        };
        if presented {
            self.last_presented_at = Some(Instant::now());
            self.swap_chain_has_frame = true;
            if !self.has_presented_frame {
                self.has_presented_frame = true;
                self.place_behind_icons();
                unsafe {
                    if !self.video_hwnd.0.is_null() {
                        let _ = ShowWindow(self.video_hwnd, SW_SHOW);
                    }
                }
            }
            if self.pending_cover_pause && !self.paused_by_cover {
                self.pending_cover_pause = false;
                self.update_pause_for_cover(true);
                return;
            }
            if self.chameleon_enabled {
                let now = Instant::now();
                let do_initial = self.sample_dirty;
                let do_settle = !do_initial
                    && !self.initial_settle_done
                    && self
                        .player_started_at
                        .map(|t| now.duration_since(t) >= Duration::from_millis(950))
                        .unwrap_or(false);
                let do_periodic = !do_initial
                    && !do_settle
                    && self
                        .last_palette_sample
                        .map(|t| now.duration_since(t) >= Duration::from_millis(2200))
                        .unwrap_or(true);

                if do_initial || do_settle || do_periodic {
                    if let Some(eng) = self.engine.clone() {
                        if self.enqueue_async_palette_sample(&eng, !do_initial) {
                            self.sample_dirty = false;
                            if do_settle {
                                self.initial_settle_done = true;
                            }
                            self.last_palette_sample = Some(now);
                        }
                    }
                }
            }
            if !self.trimmed_initial || (self.frame_count > 0 && self.frame_count % 240 == 0) {
                self.trimmed_initial = true;
                self.trim_gpu_memory();
            }
            self.frame_count = self.frame_count.wrapping_add(1);
        }
    }

    fn ensure_sample_textures(&mut self, sw: u32, sh: u32) -> bool {
        if self.sample_rt_tex.is_some()
            && self.sample_st_tex[0].is_some()
            && self.sample_st_tex[1].is_some()
        {
            return true;
        }
        let Some(ref dev) = self.d3d_device else {
            return false;
        };
        unsafe {
            let rt_desc = D3D11_TEXTURE2D_DESC {
                Width: sw,
                Height: sh,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            if self.sample_rt_tex.is_none() {
                let mut rt_tex_opt: Option<ID3D11Texture2D> = None;
                if dev.CreateTexture2D(&rt_desc, None, Some(&mut rt_tex_opt)).is_err() {
                    return false;
                }
                self.sample_rt_tex = rt_tex_opt;
            }
            let st_desc = D3D11_TEXTURE2D_DESC {
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..rt_desc
            };
            for slot in 0..2 {
                if self.sample_st_tex[slot].is_none() {
                    let mut st_tex_opt: Option<ID3D11Texture2D> = None;
                    if dev.CreateTexture2D(&st_desc, None, Some(&mut st_tex_opt)).is_err() {
                        return false;
                    }
                    self.sample_st_tex[slot] = st_tex_opt;
                }
            }
            self.sample_rt_tex.is_some()
                && self.sample_st_tex[0].is_some()
                && self.sample_st_tex[1].is_some()
        }
    }

    /// Submits an asynchronous `64x36` GPU copy into the next free double-buffered staging slot
    /// without calling `Map()`, avoiding any synchronous GPU pipeline flush.
    fn enqueue_async_palette_sample(&mut self, eng: &IMFMediaEngine, smooth: bool) -> bool {
        const SW: u32 = 64;
        const SH: u32 = 36;
        if !self.ensure_sample_textures(SW, SH) {
            return false;
        }
        let Some(slot) = self.palette_slots.acquire_write_slot() else {
            return false;
        };
        let _mf = MfCallGuard::enter();
        let crop = self.compute_crop_rect(eng);
        let (Some(ref dev), Some(ref rt_tex), Some(ref st_tex)) = (
            &self.d3d_device,
            &self.sample_rt_tex,
            &self.sample_st_tex[slot],
        ) else {
            return false;
        };
        unsafe {
            let Ok(ctx) = dev.GetImmediateContext() else {
                return false;
            };
            let dst = RECT {
                left: 0,
                top: 0,
                right: SW as i32,
                bottom: SH as i32,
            };
            if eng.TransferVideoFrame(rt_tex, Some(&crop), &dst, None).is_err() {
                return false;
            }
            let Ok(rt_res) = rt_tex.cast::<ID3D11Resource>() else {
                return false;
            };
            let Ok(st_res) = st_tex.cast::<ID3D11Resource>() else {
                return false;
            };
            ctx.CopyResource(&st_res, &rt_res);
        }
        self.palette_slots.mark_submitted(slot, smooth);
        true
    }

    /// Polls the oldest in-flight double-buffered staging texture with `D3D11_MAP_FLAG_DO_NOT_WAIT`.
    /// Returns `true` only when the GPU copy completed and updated the Chameleon palette;
    /// returns `false` immediately on `DXGI_ERROR_WAS_STILL_DRAWING` with zero stall.
    fn poll_async_palette_readback(&mut self) -> bool {
        const SW: u32 = 64;
        const SH: u32 = 36;
        let Some((slot, smooth)) = self.palette_slots.oldest_in_flight() else {
            return false;
        };
        let (Some(ref dev), Some(ref st_tex)) = (&self.d3d_device, &self.sample_st_tex[slot])
        else {
            self.palette_slots.mark_completed(slot);
            return false;
        };
        unsafe {
            let Ok(ctx) = dev.GetImmediateContext() else {
                return false;
            };
            let Ok(st_res) = st_tex.cast::<ID3D11Resource>() else {
                self.palette_slots.mark_completed(slot);
                return false;
            };
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if let Err(err) = ctx.Map(
                &st_res,
                0,
                D3D11_MAP_READ,
                D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                Some(&mut mapped),
            ) {
                if err.code().0 != DXGI_ERROR_WAS_STILL_DRAWING_HR {
                    self.palette_slots.mark_completed(slot);
                }
                return false;
            }

            let row_bytes = (SW * 4) as usize;
            let mut bgra = vec![0u8; row_bytes * (SH as usize)];
            let pitch = mapped.RowPitch as usize;
            let src_ptr = mapped.pData as *const u8;
            if !src_ptr.is_null() && pitch >= row_bytes {
                for row in 0..(SH as usize) {
                    let s_slice = std::slice::from_raw_parts(src_ptr.add(row * pitch), row_bytes);
                    bgra[row * row_bytes..(row + 1) * row_bytes].copy_from_slice(s_slice);
                }
            }
            ctx.Unmap(&st_res, 0);
            self.palette_slots.mark_completed(slot);
            if smooth {
                crate::theme::update_extracted_live_frame_from_bgra(&self.active_path, &bgra, SW, SH)
            } else {
                crate::theme::update_extracted_palette_from_bgra(&self.active_path, &bgra, SW, SH)
            }
        }
    }

    pub fn cleanup(&mut self) {
        self.set_frame_timer(false);
        self.set_static_retry_timer(false);
        self.static_load_gen = self.static_load_gen.wrapping_add(1);
        self.static_load_state = StaticLoadState::Idle;
        self.static_req_tx = None;
        self.static_res_rx = None;
        self.pending_static_frame = None;
        self.static_needs_represent = false;
        self.last_static_palette_bgra = None;
        self.cached_path_update = None;
        self.enabled = false;
        let reentrant_mf = self.is_in_mf_call();
        unsafe {
            if GLOBAL_WP_PTR == self as *mut _ {
                GLOBAL_WP_PTR = std::ptr::null_mut();
            }
            if !self.video_hwnd.0.is_null() {
                let _ = ShowWindow(self.video_hwnd, SW_HIDE);
                if reentrant_mf {
                    let _ = SetParent(self.video_hwnd, None);
                } else {
                    if let Ok(p) = GetParent(self.video_hwnd) {
                        if !p.0.is_null() {
                            let _ = SetParent(self.video_hwnd, None);
                        }
                    }
                    let _ = DestroyWindow(self.video_hwnd);
                }
                self.video_hwnd = HWND::default();
            }
            if !self.hwnd.0.is_null() {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                if reentrant_mf {
                    // Detach from Progman immediately so Explorer never holds a frozen child HWND.
                    let _ = SetParent(self.hwnd, None);
                } else {
                    let _ = DestroyWindow(self.hwnd);
                }
                self.hwnd = HWND::default();
            }
            for mut pane in std::mem::take(&mut self.sec_panes) {
                for hw in [pane.video_hwnd, pane.backdrop_hwnd] {
                    if !hw.0.is_null() {
                        let _ = ShowWindow(hw, SW_HIDE);
                        if reentrant_mf {
                            let _ = SetParent(hw, None);
                        } else {
                            if let Ok(p) = GetParent(hw) {
                                if !p.0.is_null() {
                                    let _ = SetParent(hw, None);
                                }
                            }
                            let _ = DestroyWindow(hw);
                        }
                    }
                }
                if reentrant_mf {
                    if let Some(sc) = pane.swap_chain.take() {
                        std::mem::forget(sc);
                    }
                } else {
                    pane.drop_swap_chain();
                }
            }
        }
        self.backdrop_dib = None;
        self.static_mode = false;
        self.clear_sample_textures();
        self.has_presented_frame = false;
        self.swap_chain_has_frame = false;
        self.pending_cover_pause = false;
        if reentrant_mf {
            // Entered re-entrantly via combase STA PeekMessageW while an outer IMFMediaEngine
            // call still holds its CriticalSection down-stack: skip eng.Shutdown()/MFShutdown()
            // and forget active COM/D3D handles so exit never self-deadlocks or UAFs on unwind.
            if let Some(eng) = self.engine.take() {
                std::mem::forget(eng);
            }
            if let Some(cb) = self._cb.take() {
                std::mem::forget(cb);
            }
            if let Some(sc) = self.swap_chain.take() {
                std::mem::forget(sc);
            }
            self.frame_latency_waitable = HANDLE::default();
            if let Some(mgr) = self.dxgi_mgr.take() {
                std::mem::forget(mgr);
            }
            if let Some(dev) = self.d3d_device.take() {
                std::mem::forget(dev);
            }
            self.mf_started = false;
            return;
        }
        self.stop_player_only();
        self.drop_swap_chain();
        self.shader_renderer = None;
        self.secondary_shader_renderer = None;
        self.secondary_active_theme = LiveWallpaperTheme::None;
        self.dxgi_mgr = None;
        self.trim_gpu_memory();
        self.d3d_device = None;
        self.device_has_video_support = false;
        self.decode_mode = VideoDecodeMode::Unknown;
        unsafe {
            if self.mf_started {
                let _ = MFShutdown();
                self.mf_started = false;
            }
        }
    }

    /// Non-blocking stop for OS logoff/shutdown (`WM_ENDSESSION`): skips synchronous
    /// `MFShutdown()` and `DestroyWindow` cross-process messages against `WorkerW` / `explorer.exe`.
    pub fn stop_for_os_exit(&mut self) {
        WP_OS_EXIT.store(true, Ordering::Release);
        if let Some(stop) = self.pacer_stop.take() {
            stop.store(true, Ordering::Release);
        }
        self.mf_started = false;
        self.static_req_tx = None;
        self.static_res_rx = None;
        self.pending_static_frame = None;
        self.engine = None;
        self.drop_swap_chain();
        self.d3d_device = None;
        self.backdrop_dib = None;
        let vid_hw = self.video_hwnd;
        self.video_hwnd = HWND::default();
        let mut hide_list = vec![vid_hw, self.hwnd];
        for mut pane in std::mem::take(&mut self.sec_panes) {
            hide_list.push(pane.video_hwnd);
            hide_list.push(pane.backdrop_hwnd);
            if let Some(sc) = pane.swap_chain.take() {
                std::mem::forget(sc);
            }
        }
        unsafe {
            for hw in hide_list {
                if !hw.0.is_null() {
                    let _ = KillTimer(Some(hw), TIMER_WP_FRAME);
                    let _ = KillTimer(Some(hw), TIMER_WP_STATIC_RETRY);
                    let _ = SetWindowPos(
                        hw,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_HIDEWINDOW
                            | SWP_NOACTIVATE
                            | SWP_NOMOVE
                            | SWP_NOSIZE
                            | SWP_NOZORDER
                            | SWP_ASYNCWINDOWPOS,
                    );
                }
            }
            if GLOBAL_WP_PTR == self as *mut _ {
                GLOBAL_WP_PTR = std::ptr::null_mut();
            }
        }
    }
}

impl Drop for VideoWallpaperEngine {
    fn drop(&mut self) {
        if !WP_OS_EXIT.load(Ordering::Acquire) {
            self.cleanup();
        }
    }
}

unsafe extern "system" fn wp_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "wp_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || wp_wnd_proc_inner(hwnd, msg, wparam, lparam),
    )
}

unsafe fn wp_wnd_proc_inner(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Re-entrancy guard: DestroyWindow / SetParent / CreateWindowExW on primary or secondary
    // monitor panes synchronously re-enters wp_wnd_proc (WM_DESTROY, WM_SIZE, etc.) while
    // `&mut VideoWallpaperEngine` is already borrowed on the stack.
    thread_local! {
        static IN_WP_WNDPROC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    struct WpReentryReset;
    impl Drop for WpReentryReset {
        fn drop(&mut self) {
            IN_WP_WNDPROC.with(|c| c.set(false));
        }
    }
    if IN_WP_WNDPROC.with(|c| c.get()) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut VideoWallpaperEngine;
    let wp = if !ptr.is_null() {
        &mut *ptr
    } else if !GLOBAL_WP_PTR.is_null() {
        &mut *GLOBAL_WP_PTR
    } else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    IN_WP_WNDPROC.with(|c| c.set(true));
    let _reentry_guard = WpReentryReset;

    match msg {
        WM_WP_PUMP => {
            wp.pump_queued.store(false, Ordering::Release);
            if wp.enabled && !wp.paused_by_cover && !WP_OS_EXIT.load(Ordering::Acquire) {
                wp.pump_frame(false);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_WP_FRAME => {
            if wp.enabled && !wp.paused_by_cover && !WP_OS_EXIT.load(Ordering::Acquire) {
                wp.pump_frame(false);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_WP_STATIC_RETRY => {
            if !WP_OS_EXIT.load(Ordering::Acquire) {
                wp.retry_static_represent();
            }
            LRESULT(0)
        }
        WM_WP_STATIC_READY => {
            if !WP_OS_EXIT.load(Ordering::Acquire) {
                let _ = wp.drain_static_load_results();
            }
            LRESULT(0)
        }
        WM_WP_EVENT => {
            if WP_OS_EXIT.load(Ordering::Acquire) || wp.is_in_mf_call() {
                return LRESULT(0);
            }
            let ev = wparam.0 as i32;
            if ev == MF_MEDIA_ENGINE_EVENT_ENDED.0 {
                if let Some(eng) = wp.engine.clone() {
                    let _mf = MfCallGuard::enter();
                    let _ = eng.SetCurrentTime(0.0);
                    let _ = eng.Play();
                }
                wp.trim_gpu_memory();
            } else if ev == MF_MEDIA_ENGINE_EVENT_LOADEDDATA.0 {
                if wp.enabled && !wp.paused_by_cover {
                    if let Some(eng) = wp.engine.clone() {
                        let _mf = MfCallGuard::enter();
                        if wp.pending_resume_sec > 0.1 {
                            let sec = wp.pending_resume_sec;
                            wp.pending_resume_sec = 0.0;
                            let _ = eng.SetCurrentTime(sec);
                        }
                        let _ = eng.SetMuted(wp.mute || wp.volume_pct == 0);
                        let _ = eng.SetVolume((wp.volume_pct as f64 / 100.0).clamp(0.0, 1.0));
                        let _ = eng.Play();
                    }
                }
            } else if ev == MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY.0 {
                if wp.enabled && !wp.paused_by_cover {
                    if let Some(eng) = wp.engine.clone() {
                        let _mf = MfCallGuard::enter();
                        if wp.pending_resume_sec > 0.1 {
                            let sec = wp.pending_resume_sec;
                            wp.pending_resume_sec = 0.0;
                            let _ = eng.SetCurrentTime(sec);
                        }
                        let _ = eng.SetMuted(wp.mute || wp.volume_pct == 0);
                        let _ = eng.SetVolume((wp.volume_pct as f64 / 100.0).clamp(0.0, 1.0));
                        let _ = eng.Play();
                    }
                    wp.pump_frame(true);
                }
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if !wp.static_mode {
                wp.pump_frame(true);
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            // Only handle WM_DISPLAYCHANGE on primary `wp.hwnd` — secondary `AutumnSecWallpaperWnd`
            // panes may be destroyed inside `ensure_window()` during display topology changes.
            if hwnd == wp.hwnd && !WP_OS_EXIT.load(Ordering::Acquire) {
                wp.handle_display_change();
            }
            LRESULT(0)
        }
        0x000F => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                if let Some(ref dib) = wp.backdrop_dib {
                    let mem_dc = CreateCompatibleDC(Some(hdc));
                    if !mem_dc.0.is_null() {
                        let old = SelectObject(mem_dc, HGDIOBJ(dib.hbmp.0));
                        let (dst_w, dst_h) = wp
                            .sec_panes
                            .iter()
                            .find(|p| p.backdrop_hwnd == hwnd)
                            .map(|p| p.dims())
                            .unwrap_or((wp.screen_w.max(1), wp.screen_h.max(1)));
                        let (sx, sy, sw, sh) =
                            compute_cover_crop_src_rect(dib.w, dib.h, dst_w, dst_h);
                        let painted = if sx == 0 && sy == 0 && sw == dst_w && sh == dst_h && dib.w == sw && dib.h == sh {
                            BitBlt(hdc, 0, 0, dst_w, dst_h, Some(mem_dc), 0, 0, SRCCOPY).is_ok()
                        } else {
                            let _ = SetStretchBltMode(hdc, HALFTONE);
                            StretchBlt(
                                hdc,
                                0,
                                0,
                                dst_w,
                                dst_h,
                                Some(mem_dc),
                                sx,
                                sy,
                                sw,
                                sh,
                                SRCCOPY,
                            )
                            .as_bool()
                        };
                        if painted {
                            wp.backdrop_paint_count = wp.backdrop_paint_count.saturating_add(1);
                        }
                        let _ = SelectObject(mem_dc, old);
                        let _ = DeleteDC(mem_dc);
                    }
                }
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        0x0010 => LRESULT(0),
        0x0002 => {
            if hwnd == wp.hwnd {
                if let Some(stop) = wp.pacer_stop.take() {
                    stop.store(true, Ordering::Release);
                }
                wp.pump_queued.store(false, Ordering::Release);
                wp.timer_on = false;
                wp.static_retry_timer_on = false;
                wp.video_hwnd = HWND::default();
                wp.hwnd = HWND::default();
            } else {
                for pane in &mut wp.sec_panes {
                    if pane.backdrop_hwnd == hwnd {
                        pane.backdrop_hwnd = HWND::default();
                    }
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn wp_surface_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "wp_surface_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || match msg {
            0x000F => {
                let mut ps = PAINTSTRUCT::default();
                let _ = BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            0x0010 => LRESULT(0),
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        },
    )
}

/// Returns `true` only when EVERY active wallpaper display (Primary + all secondary panes) is
/// covered/paused, so an app or game on Monitor 1 never freezes an uncovered Monitor 2.
pub fn compute_all_monitors_paused(primary_paused: bool, sec_paused: &[bool]) -> bool {
    primary_paused && sec_paused.iter().all(|&p| p)
}

/// Resolves whether secondary displays should allocate an independent 3D shader renderer
/// or mirror Display 1 (`None` = mirror Display 1 at zero extra GPU simulation cost).
/// Computes the virtual desktop bounding rect and exact normalized UV sub-rectangles
/// `[u0, v0, du, dv]` for Primary + every Secondary monitor so Ultrawide Span stretches
/// a single Spatial Photo 3D or Live Shader seamlessly across arbitrary multi-monitor layouts.
pub fn compute_virtual_span_layout(
    primary: RECT,
    secondaries: &[RECT],
) -> (RECT, [f32; 4], Vec<[f32; 4]>) {
    let mut vx0 = primary.left;
    let mut vy0 = primary.top;
    let mut vx1 = primary.right;
    let mut vy1 = primary.bottom;
    for r in secondaries {
        vx0 = vx0.min(r.left);
        vy0 = vy0.min(r.top);
        vx1 = vx1.max(r.right);
        vy1 = vy1.max(r.bottom);
    }
    let vw = (vx1 - vx0).max(1) as f32;
    let vh = (vy1 - vy0).max(1) as f32;
    let to_uv = |r: RECT| -> [f32; 4] {
        [
            (r.left - vx0) as f32 / vw,
            (r.top - vy0) as f32 / vh,
            (r.right - r.left).max(1) as f32 / vw,
            (r.bottom - r.top).max(1) as f32 / vh,
        ]
    };
    let primary_uv = to_uv(primary);
    let sec_uvs = secondaries.iter().copied().map(to_uv).collect();
    (
        RECT {
            left: vx0,
            top: vy0,
            right: vx1,
            bottom: vy1,
        },
        primary_uv,
        sec_uvs,
    )
}

pub fn resolve_secondary_shader_theme(
    secondary_enabled: bool,
    primary_theme: LiveWallpaperTheme,
    secondary_theme: LiveWallpaperTheme,
) -> Option<LiveWallpaperTheme> {
    if secondary_enabled && secondary_theme.is_shader() && secondary_theme != primary_theme {
        Some(secondary_theme)
    } else {
        None
    }
}

/// Extended resolver that ALSO allows Display 2+ to run an independent `SpatialPhotoStudio`
/// instance when the user selects a distinct 4K photo for Monitor 2.
pub fn resolve_secondary_shader_theme_ex(
    secondary_enabled: bool,
    primary_theme: LiveWallpaperTheme,
    secondary_theme: LiveWallpaperTheme,
    primary_photo_path: &str,
    secondary_photo_path: &str,
) -> Option<LiveWallpaperTheme> {
    if !secondary_enabled || !secondary_theme.is_shader() {
        return None;
    }
    if secondary_theme != primary_theme {
        return Some(secondary_theme);
    }
    if secondary_theme.uses_custom_photo_backdrop()
        && !secondary_photo_path.is_empty()
        && !secondary_photo_path.eq_ignore_ascii_case(primary_photo_path)
    {
        return Some(secondary_theme);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mf_call_guard_tracks_nested_reentrancy() {
        assert_eq!(MF_CALL_DEPTH.load(Ordering::Acquire), 0);
        {
            let _outer = MfCallGuard::enter();
            assert_eq!(MF_CALL_DEPTH.load(Ordering::Acquire), 1);
            {
                let _inner = MfCallGuard::enter();
                assert_eq!(MF_CALL_DEPTH.load(Ordering::Acquire), 2);
            }
            assert_eq!(MF_CALL_DEPTH.load(Ordering::Acquire), 1);
        }
        assert_eq!(MF_CALL_DEPTH.load(Ordering::Acquire), 0);
    }

    #[test]
    fn phase3_aspect_crop_static_image_dib_and_thumbnail_decode() {
        // 1. Media-type classifiers distinguish video vs static image formats cleanly
        assert!(crate::config::is_static_image_wallpaper_path("C:\\wp\\sunset.png"));
        assert!(crate::config::is_static_image_wallpaper_path("C:\\wp\\coast.JPG"));
        assert!(crate::config::is_static_image_wallpaper_path("C:\\wp\\forest.webp"));
        assert!(crate::config::is_video_wallpaper_path("C:\\wp\\rain.mp4"));
        assert!(!crate::config::is_static_image_wallpaper_path("C:\\wp\\rain.mp4"));
        assert!(crate::config::is_supported_wallpaper_path("C:\\wp\\forest.webp"));

        // 2. Aspect-fill crop preserves target ratio without distortion
        let (x, y, cw, ch) = compute_aspect_fill_crop(1920, 1080, 1920, 1200);
        assert_eq!(y, 0);
        assert_eq!(ch, 1080);
        assert_eq!(cw, 1728);
        assert_eq!(x, 96);

        // 3. Create a real 16x12 24-bit BMP in TEMP and verify WIC thumbnail + StaticDib decode
        let tmp = std::env::temp_dir().join("autumn_phase3_test_wp.bmp");
        let w = 16u32;
        let h = 12u32;
        let row_stride = w * 3;
        let img_bytes = row_stride * h;
        let file_size = 54 + img_bytes;
        let mut bmp = Vec::with_capacity(file_size as usize);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&file_size.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(w as i32).to_le_bytes());
        bmp.extend_from_slice(&(h as i32).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&24u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&img_bytes.to_le_bytes());
        bmp.extend_from_slice(&2835u32.to_le_bytes());
        bmp.extend_from_slice(&2835u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..(w * h) {
            bmp.extend_from_slice(&[40u8, 120u8, 220u8]); // BGR warm amber
        }
        std::fs::write(&tmp, &bmp).expect("write test bmp");

        let path_str = tmp.to_string_lossy().to_string();
        let thumb = decode_wallpaper_thumbnail_bgra(&path_str, 48, 32)
            .expect("WIC thumbnail decode must succeed on BMP");
        assert_eq!(thumb.len(), 48 * 32 * 4);
        assert_eq!(thumb[3], 255, "Thumbnail pixels must be opaque BGRA");
        assert!(thumb[2] > 180 && thumb[0] < 80, "Decoded BGR color must preserve warm amber");

        let (bgra_img, iw, ih) =
            load_static_image_bgra(&path_str, 64, 48).expect("Static image BGRA decode must succeed");
        assert_eq!((iw, ih), (64, 48));
        assert!(is_non_blank_bgra(&bgra_img, iw, ih));
        let dib = StaticDib::from_bgra_top_down(iw, ih, &bgra_img).expect("StaticDib load must succeed");
        assert_eq!(dib.w, 64);
        assert_eq!(dib.h, 48);
        drop(dib);

        // 4. Status text reflects honest static image states (never false Active when unpresented)
        let mut eng = VideoWallpaperEngine::new(HINSTANCE::default());
        assert!(!eng.trim_on_pause, "Reclaim RAM When Covered must default OFF");
        eng.enabled = true;
        eng.active_path = path_str.clone();
        eng.static_mode = true;
        eng.static_load_state = StaticLoadState::Loading;
        assert_eq!(eng.status_text(), "Loading Static Image...");
        eng.static_load_state = StaticLoadState::Failed;
        assert_eq!(eng.status_text(), "Image Load Failed — Check File");
        eng.static_load_state = StaticLoadState::Ready;
        eng.has_presented_frame = false;
        assert_eq!(eng.status_text(), "Static Surface Not Presented");
        eng.has_presented_frame = true;
        assert_eq!(eng.status_text(), "Active (Static Image • 0% GPU)");
        eng.static_needs_represent = true;
        assert_eq!(eng.status_text(), "Active (Static Image • Syncing)");
        eng.static_needs_represent = false;
        assert!(!eng.is_active(), "Static image should report is_active=false (0 video animation)");

        eng.static_mode = false;
        eng.paused_by_cover = true;
        eng.pause_trimmed = true;
        assert_eq!(eng.status_text(), "Paused — RAM Reclaimed (SwapChain)");

        // 5. Blank-frame rejection & opaque 24-bpp StaticDib conversion (even when alpha=0x00 from MF)
        let black = vec![0u8; 32 * 24 * 4];
        assert!(!is_non_blank_bgra(&black, 32, 24), "All-zero frame must be rejected");
        let mut mf_zero_alpha = vec![0u8; 13 * 9 * 4];
        for px in mf_zero_alpha.chunks_exact_mut(4) {
            px[0] = 35;
            px[1] = 110;
            px[2] = 210;
            px[3] = 0; // Media Foundation TransferVideoFrame often writes alpha=0x00
        }
        assert!(is_non_blank_bgra(&mf_zero_alpha, 13, 9), "Visible RGB with alpha=0x00 must be accepted");
        let dib24 = StaticDib::from_bgra_top_down(13, 9, &mf_zero_alpha)
            .expect("24-bpp StaticDib must handle non-4-aligned odd width");
        assert_eq!((dib24.w, dib24.h), (13, 9));
        drop(dib24);

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn static_image_exif_async_error_states_and_single_pass_palette() {
        // 1. EXIF orientation mappings
        assert!(exif_orientation_to_wic_transform(1).is_none());
        assert_eq!(exif_orientation_to_wic_transform(3), Some(WICBitmapTransformRotate180));
        assert_eq!(exif_orientation_to_wic_transform(6), Some(WICBitmapTransformRotate90));
        assert_eq!(exif_orientation_to_wic_transform(8), Some(WICBitmapTransformRotate270));
        assert!(exif_orientation_to_wic_transform(5).is_some());
        assert!(exif_orientation_to_wic_transform(7).is_some());

        // 2. Corrupt image file must fail cleanly (never false "Active")
        let corrupt = std::env::temp_dir().join("autumn_corrupt_wp_test.jpg");
        std::fs::write(&corrupt, b"not a valid jpeg payload 12345").expect("write corrupt test file");
        let corrupt_str = corrupt.to_string_lossy().to_string();
        assert!(
            load_static_image_bgra(&corrupt_str, 320, 180).is_none(),
            "Corrupt JPEG must return None"
        );

        let mut eng = VideoWallpaperEngine::new(HINSTANCE::default());
        let mut cfg = AppConfig::default();
        cfg.wallpaper_enabled = true;
        cfg.wallpaper_path = corrupt_str.clone();
        eng.apply_config_ex(&cfg, true);
        assert!(eng.is_static_loading(), "apply_config_ex must enqueue async decode without blocking");
        assert_eq!(eng.status_text(), "Loading Static Image...");

        let deadline = Instant::now() + Duration::from_secs(4);
        let mut drained = false;
        while Instant::now() < deadline {
            if eng.drain_static_load_results() {
                drained = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(drained, "Background worker must deliver failure result");
        assert_eq!(eng.status_text(), "Image Load Failed — Check File");
        assert!(
            !eng.is_visible_on_desktop(),
            "Failed static image must not report visible on desktop"
        );

        // 3. Valid BMP transitions from Failed -> Loading -> Ready and populates single-pass 64x36 palette
        let valid = std::env::temp_dir().join("autumn_valid_static_wp_test.bmp");
        let (w, h) = (32u32, 24u32);
        let img_bytes = w * 3 * h;
        let file_size = 54 + img_bytes;
        let mut bmp = Vec::with_capacity(file_size as usize);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&file_size.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(w as i32).to_le_bytes());
        bmp.extend_from_slice(&(h as i32).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&24u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&img_bytes.to_le_bytes());
        bmp.extend_from_slice(&2835u32.to_le_bytes());
        bmp.extend_from_slice(&2835u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..(w * h) {
            bmp.extend_from_slice(&[210u8, 140u8, 45u8]); // vivid cobalt-cerulean BGR
        }
        std::fs::write(&valid, &bmp).expect("write valid bmp");
        let valid_str = valid.to_string_lossy().to_string();

        // Dispatch with cache_locally=false directly via worker check using load_static_image_bgra + downsample
        let (bgra, dw, dh) = load_static_image_bgra(&valid_str, 160, 100)
            .expect("Valid BMP must decode via WIC");
        let pal_bgra = downsample_bgra_for_palette(&bgra, dw, dh);
        assert_eq!(pal_bgra.len(), 64 * 36 * 4);
        eng.static_mode = true;
        eng.active_path = valid_str.clone();
        eng.last_static_palette_bgra = Some((valid_str.clone(), pal_bgra));
        assert!(
            eng.resample_live_palette(),
            "Static mode resample_live_palette must work immediately from in-memory 64x36 buffer"
        );

        // 4. Turning wallpaper OFF cleans up static state cleanly
        cfg.wallpaper_enabled = false;
        eng.apply_config(&cfg);
        assert_eq!(eng.status_text(), "Engine Disabled");
        assert!(!eng.is_visible_on_desktop());

        // 5. Real user photo smoke test if cached locally (read-only)
        if let Ok(appdata) = std::env::var("APPDATA") {
            let real_jpg = std::path::PathBuf::from(appdata)
                .join("AutumnDeck")
                .join("wallpapers")
                .join("1720350943337.jpg");
            if real_jpg.is_file() {
                let p = real_jpg.to_string_lossy().to_string();
                let (bgra, rw, rh) =
                    load_static_image_bgra(&p, 640, 400).expect("Real 1720350943337.jpg must decode");
                assert_eq!((rw, rh), (640, 400));
                assert!(is_non_blank_bgra(&bgra, rw, rh));
                let pal = downsample_bgra_for_palette(&bgra, rw, rh);
                assert_eq!(pal.len(), 64 * 36 * 4);
            }
        }

        eng.cleanup();
        let _ = std::fs::remove_file(&corrupt);
        let _ = std::fs::remove_file(&valid);
    }

    #[test]
    fn video_fps_pacing_async_palette_slots_and_decode_telemetry() {
        // 1. Adaptive frame pacer cadence & minimum present guard (60 FPS default, Auto removed)
        assert_eq!(WallpaperFpsCap::default(), WallpaperFpsCap::Fps60);
        assert_eq!(WallpaperFpsCap::from_str("auto"), WallpaperFpsCap::Fps60);
        assert_eq!(compute_target_frame_interval_us(WallpaperFpsCap::Fps60, 144), 16_666);
        assert_eq!(compute_target_frame_interval_us(WallpaperFpsCap::Fps60, 60), 16_666);
        assert_eq!(compute_target_frame_interval_us(WallpaperFpsCap::Fps60, 30), 33_333);
        assert_eq!(compute_target_frame_interval_us(WallpaperFpsCap::Fps30, 144), 33_333);
        assert_eq!(compute_min_present_interval_us(WallpaperFpsCap::Fps60), 13_500);
        assert_eq!(compute_min_present_interval_us(WallpaperFpsCap::Fps30), 29_000);

        // 2. Double-buffered async staging slot FIFO lifecycle
        let mut slots = AsyncPaletteSlots::default();
        assert!(!slots.any_in_flight());
        assert_eq!(slots.oldest_in_flight(), None);
        assert_eq!(slots.acquire_write_slot(), Some(0));

        slots.mark_submitted(0, false);
        assert!(slots.any_in_flight());
        assert_eq!(slots.oldest_in_flight(), Some((0, false)));
        assert_eq!(slots.acquire_write_slot(), Some(1));

        slots.mark_submitted(1, true);
        assert_eq!(slots.acquire_write_slot(), None, "Both staging slots busy");
        assert_eq!(
            slots.oldest_in_flight(),
            Some((0, false)),
            "FIFO must drain slot 0 before slot 1"
        );

        slots.mark_completed(0);
        assert_eq!(slots.oldest_in_flight(), Some((1, true)));
        assert_eq!(slots.acquire_write_slot(), Some(0));

        slots.mark_completed(1);
        assert!(!slots.any_in_flight());
        assert_eq!(slots.oldest_in_flight(), None);

        // 3. Hardware DXVA vs software/WARP decode mode telemetry
        assert!(!VideoDecodeMode::Unknown.is_software_fallback());
        assert!(!VideoDecodeMode::HardwareDxva.is_software_fallback());
        assert!(VideoDecodeMode::SoftwareCpu.is_software_fallback());
        assert!(VideoDecodeMode::WarpSoftware.is_software_fallback());
        assert!(VideoDecodeMode::HardwareDxva.warning_pill_text().is_none());
        assert!(VideoDecodeMode::SoftwareCpu.warning_pill_text().is_some());
        assert!(VideoDecodeMode::WarpSoftware.warning_pill_text().is_some());

        let mut eng = VideoWallpaperEngine::new(HINSTANCE::default());
        eng.decode_mode = VideoDecodeMode::SoftwareCpu;
        assert_eq!(
            eng.decode_mode(),
            VideoDecodeMode::Unknown,
            "Disabled engine must report Unknown decode mode"
        );
        eng.enabled = true;
        eng.static_mode = true;
        assert_eq!(
            eng.decode_mode(),
            VideoDecodeMode::Unknown,
            "Static image mode must not trigger software video decode warnings"
        );
        eng.static_mode = false;
        assert_eq!(eng.decode_mode(), VideoDecodeMode::SoftwareCpu);

        // 4. Persisted WallpaperFpsCap INI roundtrip
        for cap in [WallpaperFpsCap::Fps60, WallpaperFpsCap::Fps30] {
            let mut cfg = AppConfig::default();
            cfg.wallpaper_fps_cap = cap;
            let ini = crate::config::serialize_config_ini(&cfg);
            let parsed = crate::config::parse_config_ini(&ini).expect("parse config ini");
            assert_eq!(parsed.wallpaper_fps_cap, cap);
        }

        // 5. 4K covered auto-reclaim delay and explicit FPS cap cadence
        assert_eq!(compute_cover_reclaim_delay_ms(true, 1920, 1080), 4_000);
        assert_eq!(compute_cover_reclaim_delay_ms(false, 3840, 2160), 8_000);
        assert_eq!(compute_cover_reclaim_delay_ms(false, 2560, 1440), 8_000);
        assert_eq!(compute_cover_reclaim_delay_ms(false, 1920, 1080), 15_000);
        assert_eq!(
            compute_effective_pacer_interval_us(WallpaperFpsCap::Fps60, 60, false),
            16_666
        );
        assert_eq!(
            compute_effective_pacer_interval_us(WallpaperFpsCap::Fps60, 60, true),
            16_666,
            "Explicit 60 FPS cap must never be overridden down to 30 FPS"
        );
        assert_eq!(
            compute_effective_pacer_interval_us(WallpaperFpsCap::Fps30, 60, true),
            33_333
        );
    }

    #[test]
    fn multi_monitor_wallpaper_coords_and_aspect_crop() {
        // Negative extended virtual desktop origin (e.g. TV arranged above/left of laptop in Windows Settings)
        let host_rc = RECT {
            left: -1280,
            top: -720,
            right: 1920,
            bottom: 1200,
        };
        let tv_mon = RECT {
            left: -1280,
            top: -720,
            right: 0,
            bottom: 0,
        };
        let laptop_mon = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1200,
        };
        assert_eq!(host_relative_rect(tv_mon, Some(host_rc)), (0, 0, 1280, 720));
        assert_eq!(host_relative_rect(laptop_mon, Some(host_rc)), (1280, 720, 1920, 1200));

        // 16:9 TV (`1280x720`) vs 16:10 laptop (`1920x1200`) receiving a 16:9 1920x1080 video:
        let norm_tv = compute_aspect_crop_norm(1920, 1080, 1280, 720);
        assert!((norm_tv.left - 0.0).abs() < 0.001 && (norm_tv.right - 1.0).abs() < 0.001);
        let norm_laptop = compute_aspect_crop_norm(1920, 1080, 1920, 1200);
        assert!(norm_laptop.left > 0.04 && norm_laptop.right < 0.96);

        // Cover-crop resample produces exact target BGRA buffer size without distortion
        let src = vec![42u8; 64 * 40 * 4];
        let (sx, sy, cw, ch) = compute_cover_crop_src_rect(1920, 1200, 1280, 720);
        assert_eq!((sx, sw_check(cw)), (0, 1920));
        assert!(sy > 40 && ch < 1200);
        let resampled = resample_bgra_cover(&src, 64, 40, 32, 18);
        assert_eq!(resampled.len(), 32 * 18 * 4);
        assert_eq!(&resampled[0..4], &[42, 42, 42, 42]);
    }

    fn sw_check(w: i32) -> i32 {
        w
    }

    #[test]
    fn secondary_shader_theme_resolution_mirrors_or_splits_cleanly() {
        // Mirror when secondary_theme is None
        assert_eq!(
            resolve_secondary_shader_theme(
                true,
                LiveWallpaperTheme::MidnightKonbiniWindow,
                LiveWallpaperTheme::None
            ),
            None
        );
        // Mirror when secondary_display_enabled is false
        assert_eq!(
            resolve_secondary_shader_theme(
                false,
                LiveWallpaperTheme::MidnightKonbiniWindow,
                LiveWallpaperTheme::LiveNightEarthGlobe
            ),
            None
        );
        // Mirror when secondary matches primary (avoid double GPU work)
        assert_eq!(
            resolve_secondary_shader_theme(
                true,
                LiveWallpaperTheme::LiveNightEarthGlobe,
                LiveWallpaperTheme::LiveNightEarthGlobe
            ),
            None
        );
        // Independent 3D world when distinct shader selected and secondary display enabled
        assert_eq!(
            resolve_secondary_shader_theme(
                true,
                LiveWallpaperTheme::MidnightKonbiniWindow,
                LiveWallpaperTheme::LiveNightEarthGlobe
            ),
            Some(LiveWallpaperTheme::LiveNightEarthGlobe)
        );
    }

    #[test]
    fn high_stability_dxgi_device_lost_detection_and_degenerate_geometry() {
        assert!(is_dxgi_device_lost_hr(DXGI_ERROR_DEVICE_REMOVED_HR));
        assert!(is_dxgi_device_lost_hr(DXGI_ERROR_DEVICE_RESET_HR));
        assert!(!is_dxgi_device_lost_hr(0));
        assert!(!is_dxgi_device_lost_hr(DXGI_STATUS_OCCLUDED_HR));

        // Zero / negative / extreme crop rects never divide-by-zero or panic
        for &(sw, sh, dw, dh) in &[
            (0, 0, 1920, 1080),
            (1920, 1080, 0, 0),
            (-10, 1080, 1920, -5),
            (7680, 4320, 1080, 1920),
            (1, 1, 3840, 2160),
        ] {
            let (_, _, cw, ch) = compute_cover_crop_src_rect(sw, sh, dw, dh);
            assert!(cw >= 1 && ch >= 1);
        }

        for cap in [
            WallpaperFpsCap::Fps30,
            WallpaperFpsCap::Fps60,
        ] {
            for hz in [0u32, 24, 60, 120, 144, 240, 500] {
                let us = compute_target_frame_interval_us(cap, hz);
                assert!(us > 0 && us <= 100_000);
            }
        }
    }

    #[test]
    fn per_monitor_cover_pause_isolates_uncovered_secondary_display() {
        // Monitor 1 fullscreen game or maximized browser MUST NOT pause uncovered Monitor 2!
        assert!(!compute_all_monitors_paused(true, &[false]));
        assert!(!compute_all_monitors_paused(false, &[true]));
        assert!(!compute_all_monitors_paused(true, &[true, false]));
        // Only pause shared frame timer when EVERY monitor is covered
        assert!(compute_all_monitors_paused(true, &[true]));
        assert!(compute_all_monitors_paused(true, &[true, true]));
        assert!(compute_all_monitors_paused(true, &[]));
        assert!(!compute_all_monitors_paused(false, &[]));

        // Secondary Spatial Photo 3D with distinct 4K photo gets its own independent shader renderer
        assert_eq!(
            resolve_secondary_shader_theme_ex(
                true,
                LiveWallpaperTheme::SpatialPhotoStudio,
                LiveWallpaperTheme::SpatialPhotoStudio,
                r"C:\Walls\landscape.jpg",
                r"C:\Walls\portrait_m2.jpg",
            ),
            Some(LiveWallpaperTheme::SpatialPhotoStudio)
        );
        // Same photo on both monitors mirrors at zero extra GPU cost
        assert_eq!(
            resolve_secondary_shader_theme_ex(
                true,
                LiveWallpaperTheme::SpatialPhotoStudio,
                LiveWallpaperTheme::SpatialPhotoStudio,
                r"C:\Walls\landscape.jpg",
                r"C:\Walls\landscape.jpg",
            ),
            None
        );
    }

    #[test]
    fn ultrawide_span_layout_handles_dual_left_and_mixed_portrait_monitors() {
        // 1. Standard dual side-by-side 1920x1080
        let m1 = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let m2 = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let (vr, p_uv, s_uvs) = compute_virtual_span_layout(m1, &[m2]);
        assert_eq!((vr.left, vr.top, vr.right, vr.bottom), (0, 0, 3840, 1080));
        assert!((p_uv[0] - 0.0).abs() < 1e-5 && (p_uv[2] - 0.5).abs() < 1e-5);
        assert!((s_uvs[0][0] - 0.5).abs() < 1e-5 && (s_uvs[0][2] - 0.5).abs() < 1e-5);
        assert!((p_uv[0] + p_uv[2] - s_uvs[0][0]).abs() < 1e-5, "Zero bezel seam discontinuity");

        // 2. Left-placed secondary with negative X coordinates + right vertical portrait monitor
        let left_m = RECT { left: -1920, top: 200, right: 0, bottom: 1280 };
        let port_m = RECT { left: 1920, top: 0, right: 3000, bottom: 1920 };
        let (vr2, p2, s2) = compute_virtual_span_layout(m1, &[left_m, port_m]);
        assert_eq!((vr2.left, vr2.top, vr2.right, vr2.bottom), (-1920, 0, 3000, 1920));
        // Left monitor starts at u=0.0, Primary starts exactly where Left ends, Portrait starts where Primary ends
        assert!((s2[0][0] - 0.0).abs() < 1e-5);
        assert!((s2[0][0] + s2[0][2] - p2[0]).abs() < 1e-5);
        assert!((p2[0] + p2[2] - s2[1][0]).abs() < 1e-5);
        assert!((s2[1][0] + s2[1][2] - 1.0).abs() < 1e-5);
    }
}
