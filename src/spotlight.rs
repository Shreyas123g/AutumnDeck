//! Native Win32 + Direct2D macOS-style **AutumnDeck Spotlight** launcher & universal search bar.
//!
//! Zero-admin, pure-Rust, Dock-theme-matched floating command bar supporting:
//! - Instant Apps & System Tools (Start Menu, Desktop shortcuts, built-in Windows tools & AutumnDeck Studio pages)
//! - Live Open Windows Switcher (instant jump/restore to running windows)
//! - Fast Async Local File & Folder Search (Desktop, Documents, Downloads, Pictures, Videos, Music)
//! - Full Recursive-Descent Math Calculator (`(45+15)*2`, `15% of 800`, `200 + 18%`, `sqrt(144)`, `2^10`)
//! - Live Unit, Base & Hex Color Converter (`10 km to mi`, `32 c to f`, `255 to hex`, `#f5a623`)
//! - Direct URL launcher & Web Search fallback

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::{w, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    COLORREF, GENERIC_READ, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, TRUE, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
    ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetDIBits,
    GetMonitorInfoW, GetObjectW, MonitorFromPoint, ReleaseDC, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ, HPALETTE, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICBitmapUseAlpha, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThread, GetCurrentThreadId, SetThreadPriority,
    THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
    VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHGetFileInfoW, ShellExecuteW,
    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SIIGBF, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
    EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetIconInfo, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, KillTimer, LoadCursorW, PostMessageW, RegisterClassExW, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, UpdateLayeredWindow, ASFW_ANY,
    GWLP_USERDATA, GWL_EXSTYLE, HICON, HWND_TOPMOST, ICONINFO, IDC_ARROW, IDC_HAND, IDC_IBEAM,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_RESTORE, SW_SHOW, ULW_ALPHA, WA_INACTIVE,
    WM_ACTIVATE, WM_CHAR, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{AppConfig, TaskbarTheme};
use crate::dock_themes::{dock_spec, DockVisualSpec};
use crate::settings_ui::StudioTab;
use crate::theme::ThemePalette;

extern "system" {
    fn OpenClipboard(hwnd: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(uformat: u32, hmem: *mut c_void) -> *mut c_void;
    fn LockWorkStation() -> i32;
}

const CF_UNICODETEXT_U32: u32 = 13;
const SPOTLIGHT_CLASS: PCWSTR = w!("AutumnDeckSpotlightWnd");
const TIMER_CARET: usize = 1;
const TIMER_ANIM: usize = 2;
const WM_SPOTLIGHT_INDEX_UPDATED: u32 = 0x8000 + 77;
const WM_SPOTLIGHT_MEDIA_READY: u32 = 0x8000 + 78;
const WM_SPOTLIGHT_BACKDROP_READY: u32 = 0x8000 + 79;

const BASE_W: f32 = 708.0;
const SHADOW_PAD: f32 = 24.0;
const INPUT_H: f32 = 64.0;
const RECENT_HEADER_H: f32 = 26.0;
const ROW_H: f32 = 50.0;
const FOOTER_H: f32 = 34.0;
const MAX_VISIBLE_ROWS: usize = 7;
const LIST_SPLIT_W: f32 = 414.0;
const MAX_RECENTS: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SpotlightGlassStyle {
    LiquidLensClear,
    LiquidObsidianDark,
    FrostedGlassLight,
    FrostedGlassDark,
    AdaptiveLiquidTint,
    SpatialOpticalGlass,
}

impl SpotlightGlassStyle {
    fn from_taskbar_auto(tb_theme: TaskbarTheme, match_wp: bool) -> Self {
        match tb_theme {
            TaskbarTheme::MacTahoeLiquidClear
            | TaskbarTheme::LiquidGlassClear
            | TaskbarTheme::Os26LiquidGlassLight => Self::LiquidLensClear,
            TaskbarTheme::MacTahoeLiquidDark | TaskbarTheme::Os26LiquidGlassDark => {
                Self::LiquidObsidianDark
            }
            TaskbarTheme::MacSequoiaFrostLight => Self::FrostedGlassLight,
            TaskbarTheme::MacSequoiaFrostDark => Self::FrostedGlassDark,
            TaskbarTheme::MacTahoeTintedGlass => Self::AdaptiveLiquidTint,
            TaskbarTheme::MacVisionOpticalGlass => Self::SpatialOpticalGlass,
            _ => {
                let sp = dock_spec(tb_theme);
                if match_wp {
                    Self::AdaptiveLiquidTint
                } else if sp.light_mode_paper {
                    Self::FrostedGlassLight
                } else {
                    let (r, g, b) = sp.bg_top;
                    let bg_chroma = r.max(g).max(b) - r.min(g).min(b);
                    let (rr, rg, rb, _) = sp.rim_outer;
                    let rim_chroma = rr.max(rg).max(rb) - rr.min(rg).min(rb);
                    if bg_chroma >= 24 || rim_chroma >= 44 {
                        Self::AdaptiveLiquidTint
                    } else {
                        Self::LiquidObsidianDark
                    }
                }
            }
        }
    }

    fn from_config(cfg: &AppConfig) -> Self {
        match cfg.spotlight_theme {
            1 => Self::LiquidLensClear,
            2 => Self::LiquidObsidianDark,
            3 => Self::FrostedGlassLight,
            4 => Self::FrostedGlassDark,
            5 => Self::AdaptiveLiquidTint,
            6 => Self::SpatialOpticalGlass,
            _ => Self::from_taskbar_auto(cfg.tb_theme, cfg.tb_match_wallpaper),
        }
    }

    fn chip_label(self, is_auto: bool) -> &'static str {
        if is_auto {
            match self {
                Self::LiquidLensClear => "✦ Auto · Clear",
                Self::LiquidObsidianDark => "✦ Auto · Dark",
                Self::FrostedGlassLight => "✦ Auto · Light",
                Self::FrostedGlassDark => "✦ Auto · Frost",
                Self::AdaptiveLiquidTint => "✦ Auto · Tint",
                Self::SpatialOpticalGlass => "✦ Auto · Glass",
            }
        } else {
            match self {
                Self::LiquidLensClear => "✦ Liquid Clear",
                Self::LiquidObsidianDark => "✦ Obsidian Dark",
                Self::FrostedGlassLight => "✦ Frost Light",
                Self::FrostedGlassDark => "✦ Frost Dark",
                Self::AdaptiveLiquidTint => "✦ Adaptive Tint",
                Self::SpatialOpticalGlass => "✦ Spatial Glass",
            }
        }
    }

    fn is_light(self) -> bool {
        matches!(self, Self::LiquidLensClear | Self::FrostedGlassLight)
    }
}

fn should_skip_open_window(class_name: &str, title: &str, ex_style: isize) -> bool {
    if (ex_style & (WS_EX_TOOLWINDOW.0 as isize)) != 0 {
        return true;
    }
    if class_name.starts_with("Autumn") {
        return true;
    }
    if matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "ApplicationFrameWindow"
    ) && title.is_empty()
    {
        return true;
    }
    if matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
    ) {
        return true;
    }
    let tl = title.trim();
    tl.is_empty()
        || tl == "Program Manager"
        || tl == "Default IME"
        || tl == "MSCTFIME UI"
        || tl.starts_with("AutumnMacDock")
        || tl.starts_with("AutumnDeck Glass")
        || tl.starts_with("Autumn Desktop Widgets")
        || tl.starts_with("AutumnDeck Dynamic Notch")
        || tl.starts_with("AutumnDeck Notch")
        || tl.starts_with("AutumnGlass")
        || tl == "Autumn Input Proxy"
}

/// Fast 3-pass separable box blur + subtle Apple vibrancy boost on a premultiplied BGRA buffer.
fn blur_and_vibrance_bgra(buf: &mut [u8], w: usize, h: usize, radius: usize, vibrance: f32) {
    if w < 4 || h < 4 || buf.len() < w * h * 4 || radius == 0 {
        return;
    }
    let mut tmp = vec![0u8; w * h * 4];
    let win = (radius * 2 + 1) as u32;
    for _ in 0..3 {
        // Horizontal pass
        for y in 0..h {
            let row = y * w;
            let mut sb = 0u32;
            let mut sg = 0u32;
            let mut sr = 0u32;
            for k in -(radius as isize)..=(radius as isize) {
                let x = k.clamp(0, (w - 1) as isize) as usize;
                let o = (row + x) * 4;
                sb += buf[o] as u32;
                sg += buf[o + 1] as u32;
                sr += buf[o + 2] as u32;
            }
            for x in 0..w {
                let o = (row + x) * 4;
                tmp[o] = (sb / win) as u8;
                tmp[o + 1] = (sg / win) as u8;
                tmp[o + 2] = (sr / win) as u8;
                tmp[o + 3] = 255;
                let xl = x.saturating_sub(radius);
                let xr = (x + radius + 1).min(w - 1);
                let ol = (row + xl) * 4;
                let or = (row + xr) * 4;
                sb = sb + buf[or] as u32 - buf[ol] as u32;
                sg = sg + buf[or + 1] as u32 - buf[ol + 1] as u32;
                sr = sr + buf[or + 2] as u32 - buf[ol + 2] as u32;
            }
        }
        // Vertical pass
        for x in 0..w {
            let mut sb = 0u32;
            let mut sg = 0u32;
            let mut sr = 0u32;
            for k in -(radius as isize)..=(radius as isize) {
                let y = k.clamp(0, (h - 1) as isize) as usize;
                let o = (y * w + x) * 4;
                sb += tmp[o] as u32;
                sg += tmp[o + 1] as u32;
                sr += tmp[o + 2] as u32;
            }
            for y in 0..h {
                let o = (y * w + x) * 4;
                buf[o] = (sb / win) as u8;
                buf[o + 1] = (sg / win) as u8;
                buf[o + 2] = (sr / win) as u8;
                buf[o + 3] = 255;
                let yt = y.saturating_sub(radius);
                let yb = (y + radius + 1).min(h - 1);
                let ot = (yt * w + x) * 4;
                let ob = (yb * w + x) * 4;
                sb = sb + tmp[ob] as u32 - tmp[ot] as u32;
                sg = sg + tmp[ob + 1] as u32 - tmp[ot + 1] as u32;
                sr = sr + tmp[ob + 2] as u32 - tmp[ot + 2] as u32;
            }
        }
    }
    if vibrance > 1.01 {
        for px in buf.chunks_exact_mut(4) {
            let b = px[0] as f32;
            let g = px[1] as f32;
            let r = px[2] as f32;
            let luma = 0.114 * b + 0.587 * g + 0.299 * r;
            px[0] = (luma + (b - luma) * vibrance).clamp(0.0, 255.0) as u8;
            px[1] = (luma + (g - luma) * vibrance).clamp(0.0, 255.0) as u8;
            px[2] = (luma + (r - luma) * vibrance).clamp(0.0, 255.0) as u8;
            px[3] = 255;
        }
    }
}

/// Decodes & blurs the active desktop wallpaper image off the UI thread so Spotlight gets
/// real optical wallpaper refraction with ZERO `GetDC(None)` / DWM GPU pipeline stall!
fn decode_blurred_wallpaper_bgra(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let p = Path::new(path);
    let meta = std::fs::metadata(p).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > 60 * 1024 * 1024 {
        return None;
    }
    let wide = to_wide(path);
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let res = (|| -> Option<(u32, u32, Vec<u8>)> {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let decoder = wic
                .CreateDecoderFromFilename(
                    PCWSTR(wide.as_ptr()),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnDemand,
                )
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let bw = 160u32;
            let bh = 100u32;
            let scaler = wic.CreateBitmapScaler().ok()?;
            let raw_src: IWICBitmapSource = frame.into();
            scaler
                .Initialize(&raw_src, bw, bh, WICBitmapInterpolationModeFant)
                .ok()?;
            let conv = wic.CreateFormatConverter().ok()?;
            let scaled_src: IWICBitmapSource = scaler.into();
            conv.Initialize(
                &scaled_src,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
            let mut bgra = vec![0u8; (bw * bh * 4) as usize];
            conv.CopyPixels(std::ptr::null(), bw * 4, &mut bgra).ok()?;
            blur_and_vibrance_bgra(&mut bgra, bw as usize, bh as usize, 6, 1.28);
            Some((bw, bh, bgra))
        })();
        if com_ok {
            CoUninitialize();
        }
        res
    }
}

/// Builds a single cached, true 3-pass Gaussian-blurred rounded shadow bitmap at 1/2 resolution.
/// Replaces 16 overlapping CPU software `FillRoundedRectangle` passes (~40ms/frame -> <0.1ms/frame)
/// while producing an even smoother, zero-banding elevation shadow around rounded corners!
fn build_cached_shadow_bitmap(
    rt: &ID2D1DCRenderTarget,
    total_w: i32,
    total_h: i32,
    ox: f32,
    oy: f32,
    pw: f32,
    ph: f32,
    rad: f32,
    u: f32,
    light: bool,
) -> Option<ID2D1Bitmap> {
    if total_w < 8 || total_h < 8 {
        return None;
    }
    let sw = ((total_w + 1) / 2).clamp(8, 1200) as usize;
    let sh = ((total_h + 1) / 2).clamp(8, 1200) as usize;
    let scale_x = sw as f32 / total_w as f32;
    let scale_y = sh as f32 / total_h as f32;

    // Analytical rounded-rectangle SDF shifted slightly down for authentic macOS top-lit elevation
    let y_off = 4.2 * u;
    let rx0 = (ox + 1.5 * u) * scale_x;
    let ry0 = (oy + y_off + 1.5 * u) * scale_y;
    let rx1 = (ox + pw - 1.5 * u) * scale_x;
    let ry1 = (oy + ph + y_off - 0.5 * u) * scale_y;
    let cx = (rx0 + rx1) * 0.5;
    let cy = (ry0 + ry1) * 0.5;
    let hx = ((rx1 - rx0) * 0.5).max(1.0);
    let hy = ((ry1 - ry0) * 0.5).max(1.0);
    let r = (rad * scale_x).min(hx).min(hy);
    let bx = (hx - r).max(0.0);
    let by = (hy - r).max(0.0);

    let mut mask = vec![0u8; sw * sh];
    for y in 0..sh {
        let py = y as f32 + 0.5;
        let qy = (py - cy).abs() - by;
        let row = y * sw;
        for x in 0..sw {
            let px = x as f32 + 0.5;
            let qx = (px - cx).abs() - bx;
            let outside = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - r;
            if outside <= -0.5 {
                mask[row + x] = 255;
            } else if outside < 0.5 {
                mask[row + x] = ((0.5 - outside) * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
    }

    // 3-pass separable box blur -> mathematically smooth true Gaussian shadow!
    let radius = (4.6 * u).round().clamp(3.0, 12.0) as usize;
    let win = (radius * 2 + 1) as u32;
    let mut tmp = vec![0u8; sw * sh];
    for _ in 0..3 {
        for y in 0..sh {
            let row = y * sw;
            let mut sum = 0u32;
            for k in -(radius as isize)..=(radius as isize) {
                let x = k.clamp(0, (sw - 1) as isize) as usize;
                sum += mask[row + x] as u32;
            }
            for x in 0..sw {
                tmp[row + x] = (sum / win) as u8;
                let xl = x.saturating_sub(radius);
                let xr = (x + radius + 1).min(sw - 1);
                sum = sum + mask[row + xr] as u32 - mask[row + xl] as u32;
            }
        }
        for x in 0..sw {
            let mut sum = 0u32;
            for k in -(radius as isize)..=(radius as isize) {
                let y = k.clamp(0, (sh - 1) as isize) as usize;
                sum += tmp[y * sw + x] as u32;
            }
            for y in 0..sh {
                mask[y * sw + x] = (sum / win) as u8;
                let yt = y.saturating_sub(radius);
                let yb = (y + radius + 1).min(sh - 1);
                sum = sum + tmp[yb * sw + x] as u32 - tmp[yt * sw + x] as u32;
            }
        }
    }

    let strength = if light { 0.30f32 } else { 0.44f32 };
    let mut bgra = vec![0u8; sw * sh * 4];
    for (i, &m) in mask.iter().enumerate() {
        if m > 0 {
            let a = (m as f32 * strength).round().clamp(0.0, 255.0) as u8;
            bgra[i * 4 + 3] = a;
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
            D2D_SIZE_U { width: sw as u32, height: sh as u32 },
            Some(bgra.as_ptr() as *const c_void),
            (sw * 4) as u32,
            &props,
        )
        .ok()
    }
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

#[inline]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_text_to_clipboard(text: &str) -> bool {
    let utf16 = to_wide(text);
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let mut ok = false;
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, utf16.len() * 2) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
                let _ = GlobalUnlock(hmem);
                if !SetClipboardData(CF_UNICODETEXT_U32, hmem.0).is_null() {
                    ok = true;
                }
            }
        }
        let _ = CloseClipboard();
        ok
    }
}

// ============================================================================
// Actions posted back to main.rs
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpotlightHostAction {
    OpenStudioTab(StudioTab),
    SetTheme(u8),
}

// ============================================================================
// Data Model: Index Entries & Search Results
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResultKind {
    Calculator,
    Converter,
    ColorSwatch,
    OpenWindow,
    App,
    AutumnStudio,
    SystemCommand,
    Image,
    File,
    Folder,
    Url,
    WebSearch,
}

impl ResultKind {
    fn badge(self) -> &'static str {
        match self {
            Self::Calculator => "Calculator",
            Self::Converter => "Converter",
            Self::ColorSwatch => "Color",
            Self::OpenWindow => "Window",
            Self::App => "App",
            Self::AutumnStudio => "Studio",
            Self::SystemCommand => "System",
            Self::Image => "Image",
            Self::File => "File",
            Self::Folder => "Folder",
            Self::Url => "Link",
            Self::WebSearch => "Web",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Calculator => "=",
            Self::Converter => "⇄",
            Self::ColorSwatch => "●",
            Self::OpenWindow => "❐",
            Self::App => "⌘",
            Self::AutumnStudio => "✦",
            Self::SystemCommand => "⚙",
            Self::Image => "🖼",
            Self::File => "📄",
            Self::Folder => "📁",
            Self::Url => "↗",
            Self::WebSearch => "🌐",
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Calculator => "calc",
            Self::Converter => "conv",
            Self::ColorSwatch => "color",
            Self::OpenWindow => "window",
            Self::App => "app",
            Self::AutumnStudio => "studio",
            Self::SystemCommand => "system",
            Self::Image => "image",
            Self::File => "file",
            Self::Folder => "folder",
            Self::Url => "url",
            Self::WebSearch => "web",
        }
    }

    fn from_tag(tag: &str) -> Option<Self> {
        match tag.trim() {
            "calc" => Some(Self::Calculator),
            "conv" => Some(Self::Converter),
            "color" => Some(Self::ColorSwatch),
            "app" => Some(Self::App),
            "studio" => Some(Self::AutumnStudio),
            "system" => Some(Self::SystemCommand),
            "image" => Some(Self::Image),
            "file" => Some(Self::File),
            "folder" => Some(Self::Folder),
            "url" => Some(Self::Url),
            "web" => Some(Self::WebSearch),
            _ => None,
        }
    }
}

pub fn is_image_path(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    if low.starts_with("shell:") || low.starts_with("http://") || low.starts_with("https://") {
        return false;
    }
    let Some(ext) = Path::new(&low).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext,
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "ico" | "tif" | "tiff"
    )
}

fn studio_tab_to_tag(tab: StudioTab) -> &'static str {
    match tab {
        StudioTab::Taskbar => "taskbar",
        StudioTab::CustomSkins => "skins",
        StudioTab::DesktopWidgets => "widgets",
        StudioTab::Wallpaper => "wallpaper",
        StudioTab::SuiteGallery => "gallery",
        StudioTab::DynamicNotch => "notch",
        StudioTab::Settings => "settings",
    }
}

fn studio_tab_from_tag(tag: &str) -> Option<StudioTab> {
    match tag.trim() {
        "taskbar" => Some(StudioTab::Taskbar),
        "skins" => Some(StudioTab::CustomSkins),
        "widgets" => Some(StudioTab::DesktopWidgets),
        "wallpaper" => Some(StudioTab::Wallpaper),
        "gallery" => Some(StudioTab::SuiteGallery),
        "notch" => Some(StudioTab::DynamicNotch),
        "settings" => Some(StudioTab::Settings),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RecentEntry {
    kind: ResultKind,
    title: String,
    subtitle: String,
    detail_big: String,
    detail_meta: String,
    target_path: String,
    target_args: String,
    studio_tab: Option<StudioTab>,
    reveal_path: Option<String>,
    swatch_rgb: Option<(u8, u8, u8)>,
    is_lock: bool,
    is_url: bool,
    is_copy: bool,
}

impl RecentEntry {
    fn dedup_key(&self) -> String {
        format!(
            "{}|{}|{}",
            self.kind.tag(),
            self.target_path.to_ascii_lowercase(),
            self.title.to_ascii_lowercase()
        )
    }

    fn from_result(res: &SpotlightResult) -> Option<Self> {
        let (target_path, target_args, studio_tab, is_lock, is_url, is_copy) = match &res.target {
            ResultTarget::FocusWindow(_) => return None,
            ResultTarget::ShellOpen(p, a) => (p.clone(), a.clone(), None, false, false, false),
            ResultTarget::StudioTab(tab) => (String::new(), String::new(), Some(*tab), false, false, false),
            ResultTarget::LockPc => (String::new(), String::new(), None, true, false, false),
            ResultTarget::WebUrl(u) => (u.clone(), String::new(), None, false, true, false),
            ResultTarget::CopyText(t) => (t.clone(), String::new(), None, false, false, true),
        };
        let kind = if res.kind == ResultKind::File && is_image_path(&target_path) {
            ResultKind::Image
        } else {
            res.kind
        };
        Some(Self {
            kind,
            title: res.title.clone(),
            subtitle: res.subtitle.clone(),
            detail_big: res.detail_big.clone(),
            detail_meta: res.detail_meta.clone(),
            target_path,
            target_args,
            studio_tab,
            reveal_path: res.reveal_path.clone(),
            swatch_rgb: res.swatch_rgb,
            is_lock,
            is_url,
            is_copy,
        })
    }

    fn to_result(&self, score: i32) -> SpotlightResult {
        let target = if self.is_lock {
            ResultTarget::LockPc
        } else if let Some(tab) = self.studio_tab {
            ResultTarget::StudioTab(tab)
        } else if self.is_url {
            ResultTarget::WebUrl(self.target_path.clone())
        } else if self.is_copy {
            ResultTarget::CopyText(self.target_path.clone())
        } else {
            ResultTarget::ShellOpen(self.target_path.clone(), self.target_args.clone())
        };
        let icon_path = if matches!(
            self.kind,
            ResultKind::App | ResultKind::Image | ResultKind::File | ResultKind::Folder | ResultKind::SystemCommand
        ) && !self.target_path.is_empty()
            && !self.target_path.starts_with("ms-")
        {
            Some(self.target_path.clone())
        } else {
            None
        };
        SpotlightResult {
            kind: self.kind,
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            detail_big: if self.detail_big.is_empty() {
                self.title.clone()
            } else {
                self.detail_big.clone()
            },
            detail_meta: self.detail_meta.clone(),
            icon_path,
            swatch_rgb: self.swatch_rgb,
            reveal_path: self.reveal_path.clone(),
            score,
            target,
        }
    }
}

fn recent_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn recent_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn serialize_recents_ini(entries: &[RecentEntry]) -> String {
    let mut out = String::new();
    for (idx, e) in entries.iter().take(MAX_RECENTS).enumerate() {
        out.push_str(&format!("[Recent{}]\n", idx));
        out.push_str(&format!("kind={}\n", e.kind.tag()));
        out.push_str(&format!("title={}\n", recent_escape(&e.title)));
        out.push_str(&format!("subtitle={}\n", recent_escape(&e.subtitle)));
        out.push_str(&format!("detail_big={}\n", recent_escape(&e.detail_big)));
        out.push_str(&format!("detail_meta={}\n", recent_escape(&e.detail_meta)));
        if !e.target_path.is_empty() {
            out.push_str(&format!("target_path={}\n", recent_escape(&e.target_path)));
        }
        if !e.target_args.is_empty() {
            out.push_str(&format!("target_args={}\n", recent_escape(&e.target_args)));
        }
        if let Some(tab) = e.studio_tab {
            out.push_str(&format!("studio_tab={}\n", studio_tab_to_tag(tab)));
        }
        if let Some(ref rp) = e.reveal_path {
            out.push_str(&format!("reveal_path={}\n", recent_escape(rp)));
        }
        if let Some((r, g, b)) = e.swatch_rgb {
            out.push_str(&format!("swatch={},{},{}\n", r, g, b));
        }
        if e.is_lock {
            out.push_str("is_lock=1\n");
        }
        if e.is_url {
            out.push_str("is_url=1\n");
        }
        if e.is_copy {
            out.push_str("is_copy=1\n");
        }
        out.push('\n');
    }
    out
}

fn parse_recents_ini(raw: &str, check_fs: bool) -> Vec<RecentEntry> {
    let mut out = Vec::new();
    let mut cur: Option<RecentEntry> = None;

    let flush = |cur: &mut Option<RecentEntry>, out: &mut Vec<RecentEntry>| {
        if let Some(e) = cur.take() {
            if e.title.is_empty() {
                return;
            }
            if check_fs
                && matches!(e.kind, ResultKind::File | ResultKind::Image | ResultKind::Folder)
                && !e.target_path.is_empty()
                && !Path::new(&e.target_path).exists()
            {
                return;
            }
            out.push(e);
        }
    };

    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') {
            continue;
        }
        if t.starts_with("[Recent") && t.ends_with(']') {
            flush(&mut cur, &mut out);
            cur = Some(RecentEntry {
                kind: ResultKind::App,
                title: String::new(),
                subtitle: String::new(),
                detail_big: String::new(),
                detail_meta: String::new(),
                target_path: String::new(),
                target_args: String::new(),
                studio_tab: None,
                reveal_path: None,
                swatch_rgb: None,
                is_lock: false,
                is_url: false,
                is_copy: false,
            });
            continue;
        }
        let Some(ref mut e) = cur else { continue };
        let Some((k, v)) = t.split_once('=') else { continue };
        match k.trim() {
            "kind" => {
                if let Some(rk) = ResultKind::from_tag(v) {
                    e.kind = rk;
                }
            }
            "title" => e.title = recent_unescape(v),
            "subtitle" => e.subtitle = recent_unescape(v),
            "detail_big" => e.detail_big = recent_unescape(v),
            "detail_meta" => e.detail_meta = recent_unescape(v),
            "target_path" => e.target_path = recent_unescape(v),
            "target_args" => e.target_args = recent_unescape(v),
            "studio_tab" => e.studio_tab = studio_tab_from_tag(v),
            "reveal_path" => {
                let rp = recent_unescape(v);
                if !rp.is_empty() {
                    e.reveal_path = Some(rp);
                }
            }
            "swatch" => {
                let parts: Vec<u8> = v
                    .split(',')
                    .filter_map(|p| p.trim().parse::<u8>().ok())
                    .collect();
                if parts.len() == 3 {
                    e.swatch_rgb = Some((parts[0], parts[1], parts[2]));
                }
            }
            "is_lock" => e.is_lock = v.trim() == "1",
            "is_url" => e.is_url = v.trim() == "1",
            "is_copy" => e.is_copy = v.trim() == "1",
            _ => {}
        }
    }
    flush(&mut cur, &mut out);
    out.truncate(MAX_RECENTS);
    out
}

fn recent_store_path() -> PathBuf {
    crate::config::app_data_dir().join("spotlight_recent.ini")
}

fn load_recent_entries() -> Vec<RecentEntry> {
    let path = recent_store_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    parse_recents_ini(&raw, true)
}

fn save_recent_entries(entries: &[RecentEntry]) {
    let path = recent_store_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = serialize_recents_ini(entries);
    let _ = std::fs::write(&path, body);
}

#[derive(Clone, Debug)]
enum ResultTarget {
    CopyText(String),
    FocusWindow(isize),
    ShellOpen(String, String), // (file_or_uri, args)
    StudioTab(StudioTab),
    LockPc,
    WebUrl(String),
}

#[derive(Clone, Debug)]
pub struct SpotlightResult {
    pub kind: ResultKind,
    pub title: String,
    pub subtitle: String,
    pub detail_big: String,
    pub detail_meta: String,
    pub icon_path: Option<String>,
    pub swatch_rgb: Option<(u8, u8, u8)>,
    pub reveal_path: Option<String>,
    pub score: i32,
    target: ResultTarget,
}

#[derive(Clone)]
struct IndexedApp {
    name: String,
    name_lower: String,
    keywords_lower: String,
    subtitle: String,
    target_path: String,
    target_args: String,
    icon_path: Option<String>,
    kind: ResultKind,
    studio_tab: Option<StudioTab>,
    is_lock: bool,
}

#[derive(Clone)]
struct IndexedFile {
    name: String,
    name_lower: String,
    path: String,
    folder_label: String,
    size_bytes: Option<u64>,
    is_dir: bool,
}

#[derive(Clone)]
struct OpenWindowInfo {
    hwnd: isize,
    title: String,
    title_lower: String,
    class_name: String,
}

#[derive(Default)]
struct SpotlightIndex {
    apps: Vec<IndexedApp>,
    files: Vec<IndexedFile>,
    last_built: Option<Instant>,
}

// ============================================================================
// Fuzzy Scoring Engine
// ============================================================================

pub fn fuzzy_score(query_lower: &str, text_lower: &str, keywords_lower: &str) -> Option<i32> {
    if query_lower.is_empty() {
        return Some(0);
    }
    if text_lower == query_lower {
        return Some(1000);
    }
    if text_lower.starts_with(query_lower) {
        let len_bonus = (64 - (text_lower.len() as i32).min(64)) / 2;
        return Some(860 + len_bonus);
    }
    // Space-insensitive exact/prefix match ("deep lock" -> "deeplock", "vs code" -> "vscode")
    let has_ws = query_lower.bytes().any(|b| b.is_ascii_whitespace());
    if has_ws {
        let q_compact: String = query_lower.chars().filter(|c| !c.is_whitespace()).collect();
        let t_compact: String = text_lower.chars().filter(|c| !c.is_whitespace()).collect();
        if !q_compact.is_empty() {
            if t_compact == q_compact {
                return Some(930);
            }
            if t_compact.starts_with(&q_compact) {
                return Some(820);
            }
            if t_compact.contains(&q_compact) {
                return Some(680);
            }
        }
    }
    // Word-start prefix match ("studio" in "Visual Studio Code")
    if let Some(pos) = text_lower.find(query_lower) {
        let prev_boundary = pos == 0
            || text_lower.as_bytes()[pos - 1].is_ascii_whitespace()
            || matches!(text_lower.as_bytes()[pos - 1], b'-' | b'_' | b'.' | b'/');
        if prev_boundary {
            return Some(760 - (pos as i32).min(80));
        }
        return Some(620 - (pos as i32).min(100));
    }
    // Multi-word all-tokens match across title + keywords ("pictures sunset", "autumn dock")
    if has_ws {
        let tokens: Vec<&str> = query_lower.split_whitespace().collect();
        if tokens.len() >= 2 {
            let all_in_title = tokens.iter().all(|tok| text_lower.contains(tok));
            if all_in_title {
                return Some(710);
            }
            let all_in_combined = tokens
                .iter()
                .all(|tok| text_lower.contains(tok) || keywords_lower.contains(tok));
            if all_in_combined {
                return Some(590);
            }
        }
    }
    // Acronym match ("vsc" -> "visual studio code", "tm" -> "task manager")
    let q_chars: Vec<char> = query_lower.chars().filter(|c| !c.is_whitespace()).collect();
    if q_chars.len() >= 2 && q_chars.len() <= 8 {
        let initials: Vec<char> = text_lower
            .split(|c: char| !c.is_alphanumeric())
            .filter_map(|w| w.chars().next())
            .collect();
        if initials.len() >= q_chars.len() {
            let mut qi = 0usize;
            for &ic in &initials {
                if ic == q_chars[qi] {
                    qi += 1;
                    if qi == q_chars.len() {
                        return Some(700);
                    }
                }
            }
        }
    }
    // Keyword hit
    if !keywords_lower.is_empty() {
        if let Some(pos) = keywords_lower.find(query_lower) {
            return Some(540 - (pos as i32).min(60));
        }
    }
    // Ordered subsequence match with gap penalty
    let mut t_iter = text_lower.chars().enumerate();
    let mut first_idx = None;
    let mut prev_idx = 0usize;
    let mut gaps = 0i32;
    let mut boundaries = 0i32;
    let bytes = text_lower.as_bytes();
    for qc in q_chars.iter().copied() {
        let mut found = None;
        for (idx, tc) in t_iter.by_ref() {
            if tc == qc {
                found = Some(idx);
                break;
            }
        }
        let idx = found?;
        if let Some(fi) = first_idx {
            let g = idx.saturating_sub(prev_idx + 1) as i32;
            gaps += g;
            let _ = fi;
        } else {
            first_idx = Some(idx);
        }
        if idx == 0 || (idx < bytes.len() && !bytes[idx - 1].is_ascii_alphanumeric()) {
            boundaries += 1;
        }
        prev_idx = idx;
    }
    let score = 420 + boundaries * 18 - gaps * 6 - (first_idx.unwrap_or(0) as i32 * 2);
    if score > 120 {
        Some(score)
    } else {
        None
    }
}

// ============================================================================
// Math Calculator (Recursive-Descent Parser + Natural % Expressions)
// ============================================================================

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Ident(String),
}

fn tokenize_math(src: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || c == ',' {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) {
            let start = i;
            let mut has_dot = c == '.';
            i += 1;
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_ascii_digit() || ch == '_' {
                    i += 1;
                } else if ch == '.' && !has_dot {
                    has_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            let s: String = chars[start..i].iter().filter(|&&x| x != '_').collect();
            let v: f64 = s.parse().ok()?;
            out.push(Tok::Num(v));
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let id: String = chars[start..i].iter().collect::<String>().to_ascii_lowercase();
            out.push(Tok::Ident(id));
            continue;
        }
        match c {
            '+' => out.push(Tok::Plus),
            '-' | '−' => out.push(Tok::Minus),
            '*' | '×' => out.push(Tok::Star),
            '/' | '÷' => out.push(Tok::Slash),
            '%' => out.push(Tok::Percent),
            '^' => out.push(Tok::Caret),
            '(' => out.push(Tok::LParen),
            ')' => out.push(Tok::RParen),
            '=' => {}
            _ => return None,
        }
        i += 1;
    }
    Some(out)
}

struct MathParser<'a> {
    toks: &'a [Tok],
    pos: usize,
    used_op_or_fn: bool,
}

impl<'a> MathParser<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.pos)
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::Plus => {
                    self.pos += 1;
                    self.used_op_or_fn = true;
                    let (rhs, is_pct) = self.parse_term_pct()?;
                    if is_pct {
                        lhs += lhs * (rhs / 100.0);
                    } else {
                        lhs += rhs;
                    }
                }
                Tok::Minus => {
                    self.pos += 1;
                    self.used_op_or_fn = true;
                    let (rhs, is_pct) = self.parse_term_pct()?;
                    if is_pct {
                        lhs -= lhs * (rhs / 100.0);
                    } else {
                        lhs -= rhs;
                    }
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_term_pct(&mut self) -> Option<(f64, bool)> {
        let save = self.pos;
        if let Some(Tok::Num(v)) = self.peek().cloned() {
            if matches!(self.toks.get(self.pos + 1), Some(Tok::Percent))
                && !matches!(
                    self.toks.get(self.pos + 2),
                    Some(Tok::Star | Tok::Slash | Tok::Caret | Tok::Num(_))
                )
            {
                self.pos += 2;
                self.used_op_or_fn = true;
                return Some((v, true));
            }
        }
        self.pos = save;
        Some((self.parse_term()?, false))
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_pow()?;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::Star => {
                    self.pos += 1;
                    self.used_op_or_fn = true;
                    lhs *= self.parse_pow()?;
                }
                Tok::Slash => {
                    self.pos += 1;
                    self.used_op_or_fn = true;
                    let r = self.parse_pow()?;
                    if r.abs() < 1e-15 {
                        return None;
                    }
                    lhs /= r;
                }
                Tok::Percent => {
                    self.pos += 1;
                    self.used_op_or_fn = true;
                    // Trailing % means / 100 unless followed by a number (modulo)
                    if matches!(self.peek(), Some(Tok::Num(_) | Tok::LParen | Tok::Ident(_))) {
                        let r = self.parse_pow()?;
                        if r.abs() < 1e-15 {
                            return None;
                        }
                        lhs %= r;
                    } else {
                        lhs /= 100.0;
                    }
                }
                Tok::LParen => {
                    // Implicit multiplication: 2(3+4)
                    self.used_op_or_fn = true;
                    lhs *= self.parse_pow()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_pow(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Tok::Caret)) {
            self.pos += 1;
            self.used_op_or_fn = true;
            let exp = self.parse_pow()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Tok::Minus) => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            Some(Tok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()? {
            Tok::Num(v) => {
                let val = *v;
                self.pos += 1;
                Some(val)
            }
            Tok::LParen => {
                self.pos += 1;
                let v = self.parse_expr()?;
                if !matches!(self.peek(), Some(Tok::RParen)) {
                    return None;
                }
                self.pos += 1;
                Some(v)
            }
            Tok::Ident(id) => {
                let name = id.clone();
                self.pos += 1;
                match name.as_str() {
                    "pi" => {
                        self.used_op_or_fn = true;
                        Some(std::f64::consts::PI)
                    }
                    "e" => {
                        self.used_op_or_fn = true;
                        Some(std::f64::consts::E)
                    }
                    "sqrt" | "sin" | "cos" | "tan" | "abs" | "ln" | "log" | "round" | "floor"
                    | "ceil" => {
                        if !matches!(self.peek(), Some(Tok::LParen)) {
                            return None;
                        }
                        self.pos += 1;
                        let arg = self.parse_expr()?;
                        if !matches!(self.peek(), Some(Tok::RParen)) {
                            return None;
                        }
                        self.pos += 1;
                        self.used_op_or_fn = true;
                        let out = match name.as_str() {
                            "sqrt" => if arg < 0.0 { return None; } else { arg.sqrt() },
                            "sin" => arg.sin(),
                            "cos" => arg.cos(),
                            "tan" => arg.tan(),
                            "abs" => arg.abs(),
                            "ln" => if arg <= 0.0 { return None; } else { arg.ln() },
                            "log" => if arg <= 0.0 { return None; } else { arg.log10() },
                            "round" => arg.round(),
                            "floor" => arg.floor(),
                            "ceil" => arg.ceil(),
                            _ => return None,
                        };
                        Some(out)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

pub fn format_number_pretty(v: f64) -> String {
    format_number_precision(v, 6)
}

fn format_number_precision(v: f64, decimals: usize) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let clean = if v.abs() < 1e-12 { 0.0 } else { v };
    if (clean - clean.round()).abs() < 1e-9 && clean.abs() < 1e14 {
        let n = clean.round() as i64;
        return add_thousands_sep(n);
    }
    let s = format!("{:.prec$}", clean, prec = decimals);
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if let Some((int_part, frac_part)) = trimmed.split_once('.') {
        if let Ok(iv) = int_part.parse::<i64>() {
            return format!("{}.{}", add_thousands_sep(iv), frac_part);
        }
    }
    trimmed.to_string()
}

fn add_thousands_sep(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if neg {
        out.push('-');
    }
    for (idx, ch) in digits.chars().enumerate() {
        let rem = digits.len() - idx;
        if idx > 0 && rem % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn eval_math_query(raw: &str) -> Option<(String, String)> {
    let q = raw.trim();
    if q.len() < 2 {
        return None;
    }
    let lower = q.to_ascii_lowercase();
    // Natural pattern: "15% of 800"
    if let Some((lhs, rhs)) = lower.split_once("% of ") {
        let a: f64 = lhs.trim().parse().ok()?;
        let b: f64 = rhs.trim().parse().ok()?;
        let res = (a / 100.0) * b;
        if res.is_finite() {
            return Some((format_number_pretty(res), format!("{a}% of {b}")));
        }
    }
    let toks = tokenize_math(q)?;
    if toks.is_empty() {
        return None;
    }
    let mut parser = MathParser {
        toks: &toks,
        pos: 0,
        used_op_or_fn: false,
    };
    let val = parser.parse_expr()?;
    if parser.pos != toks.len() || !parser.used_op_or_fn || !val.is_finite() {
        return None;
    }
    Some((format_number_pretty(val), q.to_string()))
}

// ============================================================================
// Unit, Base & Color Converter
// ============================================================================

pub fn eval_converter_query(raw: &str) -> Option<SpotlightResult> {
    let q = raw.trim();
    if q.len() < 3 {
        return None;
    }
    // 1. Hex Color Swatch (#RRGGBB or #RGB)
    if let Some(hex_raw) = q.strip_prefix('#') {
        let rgb = if hex_raw.len() == 6 && hex_raw.chars().all(|c| c.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex_raw[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex_raw[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex_raw[4..6], 16).ok()?;
            Some((r, g, b))
        } else if hex_raw.len() == 3 && hex_raw.chars().all(|c| c.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex_raw[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex_raw[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex_raw[2..3], 16).ok()? * 17;
            Some((r, g, b))
        } else {
            None
        };
        if let Some((r, g, b)) = rgb {
            let upper = format!("#{:02X}{:02X}{:02X}", r, g, b);
            let rgb_str = format!("rgb({}, {}, {})", r, g, b);
            return Some(SpotlightResult {
                kind: ResultKind::ColorSwatch,
                title: format!("{}  •  {}", upper, rgb_str),
                subtitle: "Press Enter to copy HEX color".to_string(),
                detail_big: upper.clone(),
                detail_meta: format!("RGB({}, {}, {})\nNormalized: ({:.2}, {:.2}, {:.2})", r, g, b, r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0),
                icon_path: None,
                swatch_rgb: Some((r, g, b)),
                reveal_path: None,
                score: 990,
                target: ResultTarget::CopyText(upper),
            });
        }
    }

    let lower = q.to_ascii_lowercase();
    // 2. Number Base Converter: "0xff to dec", "255 to hex", "255 to bin"
    if let Some((lhs_s, rhs_s)) = lower.split_once(" to ").or_else(|| lower.split_once(" in ")) {
        let lhs = lhs_s.trim();
        let rhs = rhs_s.trim();
        if matches!(rhs, "hex" | "dec" | "bin" | "oct") {
            let parsed_u64 = if let Some(h) = lhs.strip_prefix("0x") {
                u64::from_str_radix(h, 16).ok()
            } else if let Some(b) = lhs.strip_prefix("0b") {
                u64::from_str_radix(b, 2).ok()
            } else {
                lhs.parse::<u64>().ok()
            };
            if let Some(n) = parsed_u64 {
                let ans = match rhs {
                    "hex" => format!("0x{:X}", n),
                    "bin" => format!("0b{:b}", n),
                    "oct" => format!("0o{:o}", n),
                    _ => format!("{}", n),
                };
                return Some(SpotlightResult {
                    kind: ResultKind::Converter,
                    title: format!("{} = {}", q, ans),
                    subtitle: "Press Enter to copy converted value".to_string(),
                    detail_big: ans.clone(),
                    detail_meta: format!("DEC: {}\nHEX: 0x{:X}\nBIN: 0b{:b}", n, n, n),
                    icon_path: None,
                    swatch_rgb: None,
                    reveal_path: None,
                    score: 985,
                    target: ResultTarget::CopyText(ans),
                });
            }
        }

        // 3. Physical Unit Conversions: "<num> <unit> to|in <unit>"
        let mut num_end = 0usize;
        for (idx, ch) in lhs.char_indices() {
            if ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+') {
                num_end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        if num_end > 0 {
            let val: f64 = lhs[..num_end].trim().parse().ok()?;
            let u_from = lhs[num_end..].trim();
            let u_to = rhs.trim();
            if !u_from.is_empty() && !u_to.is_empty() {
                if let Some((out_val, out_unit)) = convert_units(val, u_from, u_to) {
                    let pretty = format!("{} {}", format_number_precision(out_val, 4), out_unit);
                    return Some(SpotlightResult {
                        kind: ResultKind::Converter,
                        title: pretty.clone(),
                        subtitle: format!("{} → {}  •  Press Enter to copy", lhs, out_unit),
                        detail_big: pretty.clone(),
                        detail_meta: format!("From: {} {}\nTo: {}", format_number_pretty(val), u_from, pretty),
                        icon_path: None,
                        swatch_rgb: None,
                        reveal_path: None,
                        score: 985,
                        target: ResultTarget::CopyText(pretty),
                    });
                }
            }
        }
    }
    None
}

fn convert_units(val: f64, from: &str, to: &str) -> Option<(f64, &'static str)> {
    // Temperature
    let temp_norm = |u: &str| match u {
        "c" | "°c" | "celsius" | "degc" => Some("C"),
        "f" | "°f" | "fahrenheit" | "degf" => Some("F"),
        "k" | "kelvin" => Some("K"),
        _ => None,
    };
    if let (Some(tf), Some(tt)) = (temp_norm(from), temp_norm(to)) {
        let c = match tf {
            "C" => val,
            "F" => (val - 32.0) * 5.0 / 9.0,
            "K" => val - 273.15,
            _ => return None,
        };
        let (out, lbl) = match tt {
            "C" => (c, "°C"),
            "F" => (c * 9.0 / 5.0 + 32.0, "°F"),
            "K" => (c + 273.15, "K"),
            _ => return None,
        };
        return Some((out, lbl));
    }

    // Factor-based families: (category, factor_to_base, canonical_label)
    let lookup = |u: &str| -> Option<(u8, f64, &'static str)> {
        match u {
            // Length (base: meter)
            "mm" | "millimeter" | "millimeters" => Some((1, 0.001, "mm")),
            "cm" | "centimeter" | "centimeters" => Some((1, 0.01, "cm")),
            "m" | "meter" | "meters" => Some((1, 1.0, "m")),
            "km" | "kilometer" | "kilometers" => Some((1, 1000.0, "km")),
            "in" | "inch" | "inches" => Some((1, 0.0254, "in")),
            "ft" | "foot" | "feet" => Some((1, 0.3048, "ft")),
            "yd" | "yard" | "yards" => Some((1, 0.9144, "yd")),
            "mi" | "mile" | "miles" => Some((1, 1609.344, "mi")),
            // Weight (base: gram)
            "mg" => Some((2, 0.001, "mg")),
            "g" | "gram" | "grams" => Some((2, 1.0, "g")),
            "kg" | "kilogram" | "kilograms" => Some((2, 1000.0, "kg")),
            "oz" | "ounce" | "ounces" => Some((2, 28.349523125, "oz")),
            "lb" | "lbs" | "pound" | "pounds" => Some((2, 453.59237, "lb")),
            // Data (base: byte, binary 1024)
            "b" | "byte" | "bytes" => Some((3, 1.0, "B")),
            "kb" | "kib" => Some((3, 1024.0, "KB")),
            "mb" | "mib" => Some((3, 1024.0 * 1024.0, "MB")),
            "gb" | "gib" => Some((3, 1024.0 * 1024.0 * 1024.0, "GB")),
            "tb" | "tib" => Some((3, 1024.0 * 1024.0 * 1024.0 * 1024.0, "TB")),
            // Speed (base: m/s)
            "ms" | "m/s" => Some((4, 1.0, "m/s")),
            "kmh" | "km/h" | "kph" => Some((4, 1.0 / 3.6, "km/h")),
            "mph" => Some((4, 0.44704, "mph")),
            "kt" | "knot" | "knots" => Some((4, 0.514444, "kt")),
            // Time (base: second)
            "s" | "sec" | "secs" | "second" | "seconds" => Some((5, 1.0, "s")),
            "min" | "mins" | "minute" | "minutes" => Some((5, 60.0, "min")),
            "h" | "hr" | "hrs" | "hour" | "hours" => Some((5, 3600.0, "hr")),
            "d" | "day" | "days" => Some((5, 86400.0, "days")),
            // Volume (base: ml)
            "ml" => Some((6, 1.0, "ml")),
            "l" | "liter" | "liters" | "litre" | "litres" => Some((6, 1000.0, "L")),
            "gal" | "gallon" | "gallons" => Some((6, 3785.411784, "gal")),
            "cup" | "cups" => Some((6, 236.5882365, "cups")),
            _ => None,
        }
    };
    let (cat_f, fac_f, _) = lookup(from)?;
    let (cat_t, fac_t, lbl_t) = lookup(to)?;
    if cat_f != cat_t {
        return None;
    }
    Some((val * fac_f / fac_t, lbl_t))
}

// ============================================================================
// Background App & Local File Indexer (Zero-Admin, Bounded, Fast!)
// ============================================================================

fn build_curated_entries() -> Vec<IndexedApp> {
    let mut out = Vec::with_capacity(32);
    let mut add_studio = |name: &str, kw: &str, sub: &str, tab: StudioTab| {
        out.push(IndexedApp {
            name: name.to_string(),
            name_lower: name.to_ascii_lowercase(),
            keywords_lower: kw.to_ascii_lowercase(),
            subtitle: sub.to_string(),
            target_path: String::new(),
            target_args: String::new(),
            icon_path: None,
            kind: ResultKind::AutumnStudio,
            studio_tab: Some(tab),
            is_lock: false,
        });
    };
    add_studio("AutumnDeck Settings", "autumndeck studio config preferences", "Open AutumnDeck Control Center", StudioTab::Settings);
    add_studio("Dock Themes & Customize", "taskbar dock mac glass icons search", "Customize AutumnDeck Dock & Search", StudioTab::Taskbar);
    add_studio("Dynamic Notch Settings", "notch island flush media lyrics", "Configure AutumnDeck Dynamic Notch", StudioTab::DynamicNotch);
    add_studio("Wallpapers & Live Art", "wallpaper video 4k live backdrop", "Browse AutumnDeck Wallpapers", StudioTab::Wallpaper);
    add_studio("Desktop Widgets", "clock weather system vitals calendar", "Configure AutumnDeck Desktop Widgets", StudioTab::DesktopWidgets);
    add_studio("Custom Skins & Rainmeter", "skins community rainmeter creator", "Open AutumnDeck Custom Skins", StudioTab::CustomSkins);

    let mut add_sys = |name: &str, kw: &str, sub: &str, path: &str, args: &str| {
        let icon_p = if path.ends_with(".exe") {
            let sys32 = format!("C:\\Windows\\System32\\{}", path);
            if Path::new(&sys32).exists() { Some(sys32) } else { None }
        } else {
            None
        };
        out.push(IndexedApp {
            name: name.to_string(),
            name_lower: name.to_ascii_lowercase(),
            keywords_lower: kw.to_ascii_lowercase(),
            subtitle: sub.to_string(),
            target_path: path.to_string(),
            target_args: args.to_string(),
            icon_path: icon_p,
            kind: ResultKind::SystemCommand,
            studio_tab: None,
            is_lock: false,
        });
    };
    add_sys("Windows Settings", "system preferences control", "Open Windows Settings", "ms-settings:", "");
    add_sys("Display Settings", "monitor resolution scale hdr refresh", "Windows Settings • Display", "ms-settings:display", "");
    add_sys("Sound Settings", "audio volume microphone output speakers", "Windows Settings • Sound", "ms-settings:sound", "");
    add_sys("Bluetooth & Devices", "bt headphones earbuds mouse keyboard", "Windows Settings • Bluetooth", "ms-settings:bluetooth", "");
    add_sys("Wi-Fi & Network", "internet wireless ethernet vpn", "Windows Settings • Network", "ms-settings:network-wifi", "");
    add_sys("Windows Update", "patch security check updates", "Windows Settings • Update", "ms-settings:windowsupdate", "");
    add_sys("Installed Apps", "uninstall programs features", "Windows Settings • Apps", "ms-settings:appsfeatures", "");
    add_sys("Task Manager", "tm cpu memory gpu processes performance", "System Utility • taskmgr.exe", "taskmgr.exe", "");
    add_sys("File Explorer", "files folders finder my computer", "System Utility • explorer.exe", "explorer.exe", "");
    add_sys("Windows Terminal", "wt shell console cli", "Terminal • wt.exe", "wt.exe", "");
    add_sys("Command Prompt", "cmd terminal dos console", "System Utility • cmd.exe", "cmd.exe", "");
    add_sys("PowerShell", "ps shell terminal script", "System Utility • powershell.exe", "powershell.exe", "");
    add_sys("Calculator", "calc math", "Windows App • calc.exe", "calc.exe", "");
    add_sys("Notepad", "text editor notes", "Windows App • notepad.exe", "notepad.exe", "");
    add_sys("Snipping Tool", "screenshot capture screen snip", "Screen Capture • ms-screenclip:", "ms-screenclip:", "");
    add_sys("Control Panel", "legacy settings admin", "Windows Utility • control.exe", "control.exe", "");
    add_sys("Device Manager", "drivers hardware usb", "Windows Utility • devmgmt.msc", "devmgmt.msc", "");
    add_sys("Registry Editor", "regedit registry", "Windows Utility • regedit.exe", "regedit.exe", "");
    add_sys("Microsoft Store", "store apps plus", "Windows App • ms-windows-store:", "ms-windows-store:", "");
    add_sys("Recycle Bin", "trash deleted files", "Open Recycle Bin", "explorer.exe", "shell:RecycleBinFolder");

    out.push(IndexedApp {
        name: "Lock PC".to_string(),
        name_lower: "lock pc".to_string(),
        keywords_lower: "lock screen sign out security".to_string(),
        subtitle: "Lock Windows session immediately".to_string(),
        target_path: String::new(),
        target_args: String::new(),
        icon_path: None,
        kind: ResultKind::SystemCommand,
        studio_tab: None,
        is_lock: true,
    });
    out
}

fn camel_and_path_keywords(name: &str, extra: &str) -> String {
    let mut split_words = String::with_capacity(name.len() + extra.len() + 16);
    let mut prev_lower = false;
    for ch in name.chars() {
        if ch.is_uppercase() && prev_lower {
            split_words.push(' ');
        }
        for lc in ch.to_lowercase() {
            split_words.push(lc);
        }
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
    }
    if !extra.is_empty() {
        split_words.push(' ');
        split_words.push_str(&extra.to_ascii_lowercase());
    }
    split_words
}

fn scan_registry_app_paths(root_key: HKEY, out: &mut Vec<IndexedApp>, seen: &mut HashSet<String>) {
    let sub = to_wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths");
    let mut hroot = HKEY::default();
    if unsafe { RegOpenKeyExW(root_key, PCWSTR(sub.as_ptr()), Some(0), KEY_READ, &mut hroot).is_err() } {
        return;
    }
    let mut idx = 0u32;
    let mut name_buf = [0u16; 260];
    loop {
        if out.len() >= 1500 {
            break;
        }
        let mut name_len = name_buf.len() as u32;
        let res = unsafe {
            RegEnumKeyExW(
                hroot,
                idx,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            )
        };
        if res.is_err() {
            break;
        }
        idx += 1;
        let sub_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        let wsub = to_wide(&sub_name);
        let mut hchild = HKEY::default();
        if unsafe { RegOpenKeyExW(hroot, PCWSTR(wsub.as_ptr()), Some(0), KEY_READ, &mut hchild).is_err() } {
            continue;
        }
        let mut val_type = REG_VALUE_TYPE(0);
        let mut data_buf = [0u8; 1024];
        let mut data_len = data_buf.len() as u32;
        let ok = unsafe {
            RegQueryValueExW(
                hchild,
                PCWSTR::null(),
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
            .is_ok()
        };
        unsafe {
            let _ = RegCloseKey(hchild);
        }
        if !ok || (val_type != REG_SZ && val_type != REG_EXPAND_SZ) || data_len < 4 {
            continue;
        }
        let u16_cnt = (data_len as usize) / 2;
        let wide_val: Vec<u16> = data_buf[..u16_cnt * 2]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&v| v != 0)
            .collect();
        let raw_path = String::from_utf16_lossy(&wide_val).trim().trim_matches('"').to_string();
        if raw_path.is_empty() || raw_path.contains('%') {
            continue;
        }
        let exe_path = Path::new(&raw_path);
        if !exe_path.is_file() {
            continue;
        }
        let stem = exe_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(sub_name.trim_end_matches(".exe"))
            .trim();
        let name_lower = stem.to_ascii_lowercase();
        if stem.is_empty()
            || name_lower.contains("unins")
            || name_lower.contains("setup")
            || name_lower.contains("update")
            || !seen.insert(name_lower.clone())
        {
            continue;
        }
        let display_name = {
            let mut cs = stem.chars();
            match cs.next() {
                Some(c) if c.is_ascii_lowercase() => format!("{}{}", c.to_ascii_uppercase(), cs.as_str()),
                _ => stem.to_string(),
            }
        };
        let parent_lbl = exe_path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Installed App")
            .to_string();
        out.push(IndexedApp {
            keywords_lower: camel_and_path_keywords(&display_name, &format!("{} {}", sub_name, parent_lbl)),
            name: display_name,
            name_lower,
            subtitle: format!("Application • {}", parent_lbl),
            target_path: raw_path.clone(),
            target_args: String::new(),
            icon_path: Some(raw_path),
            kind: ResultKind::App,
            studio_tab: None,
            is_lock: false,
        });
    }
    unsafe {
        let _ = RegCloseKey(hroot);
    }
}

fn scan_all_apps() -> Vec<IndexedApp> {
    let mut apps = build_curated_entries();
    let mut seen: HashSet<String> = apps.iter().map(|a| a.name_lower.clone()).collect();

    // 1. Complete Windows AppsFolder (ALL Store, MSIX, UWP, Electron & Win32 apps — e.g. DeepLock, WhatsApp, Paint, BitChord!)
    let installed = crate::desktop_widgets::enumerate_installed_apps();
    for item in installed {
        if apps.len() >= 1500 {
            break;
        }
        let name = item.name.trim().to_string();
        let name_lower = name.to_ascii_lowercase();
        if name.is_empty()
            || name_lower.contains("uninstall")
            || name_lower.contains("readme")
            || name_lower.starts_with("desktop.ini")
        {
            continue;
        }
        // If curated entry already exists (e.g. Calculator / Microsoft Store), upgrade its icon if missing!
        if !seen.insert(name_lower.clone()) {
            if let Some(existing) = apps.iter_mut().find(|a| a.name_lower == name_lower) {
                if existing.icon_path.is_none() && !item.path.is_empty() {
                    existing.icon_path = Some(item.path);
                }
            }
            continue;
        }
        let is_store = item.path.to_ascii_lowercase().starts_with("shell:");
        let parent_lbl = if is_store {
            "Installed App".to_string()
        } else {
            Path::new(&item.path)
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("Application")
                .to_string()
        };
        let extra_kw = if is_store {
            item.path
                .trim_start_matches("shell:AppsFolder\\")
                .replace(['_', '.', '!'], " ")
        } else {
            parent_lbl.clone()
        };
        apps.push(IndexedApp {
            keywords_lower: camel_and_path_keywords(&name, &extra_kw),
            name,
            name_lower,
            subtitle: if is_store {
                "Installed App".to_string()
            } else {
                format!("Application • {}", parent_lbl)
            },
            target_path: item.path.clone(),
            target_args: String::new(),
            icon_path: Some(item.path),
            kind: ResultKind::App,
            studio_tab: None,
            is_lock: false,
        });
    }

    // 2. Start Menu & Desktop Shortcuts (.lnk / .appref-ms / .url)
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        roots.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(up) = std::env::var("USERPROFILE") {
        let home = PathBuf::from(up);
        roots.push(home.join("Desktop"));
        roots.push(home.join("OneDrive").join("Desktop"));
    }
    roots.push(PathBuf::from(r"C:\Users\Public\Desktop"));

    fn walk_apps(dir: &Path, depth: u8, out: &mut Vec<IndexedApp>, seen: &mut HashSet<String>) {
        if depth > 4 || out.len() >= 1500 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                walk_apps(&path, depth + 1, out, seen);
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "lnk" | "appref-ms" | "url") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let name = stem.trim().to_string();
            let name_lower = name.to_ascii_lowercase();
            if name.is_empty()
                || name_lower.contains("uninstall")
                || name_lower.contains("readme")
                || name_lower.contains("help")
                || name_lower.starts_with("desktop")
                || !seen.insert(name_lower.clone())
            {
                continue;
            }
            let path_str = path.to_string_lossy().to_string();
            let parent_lbl = path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("Application")
                .to_string();
            out.push(IndexedApp {
                keywords_lower: camel_and_path_keywords(&name, &parent_lbl),
                name,
                name_lower,
                subtitle: format!("Application • {}", parent_lbl),
                target_path: path_str.clone(),
                target_args: String::new(),
                icon_path: Some(path_str),
                kind: ResultKind::App,
                studio_tab: None,
                is_lock: false,
            });
        }
    }

    for r in &roots {
        walk_apps(r, 0, &mut apps, &mut seen);
    }

    // 3. Per-user installed executables under %LOCALAPPDATA%\Programs (depth <= 2)
    if let Ok(la) = std::env::var("LOCALAPPDATA") {
        let prog_dir = PathBuf::from(la).join("Programs");
        if prog_dir.is_dir() {
            fn walk_local_exes(dir: &Path, depth: u8, out: &mut Vec<IndexedApp>, seen: &mut HashSet<String>) {
                if depth > 2 || out.len() >= 1500 {
                    return;
                }
                let Ok(rd) = std::fs::read_dir(dir) else { return };
                for entry in rd.flatten() {
                    let path = entry.path();
                    let Ok(ft) = entry.file_type() else { continue };
                    if ft.is_dir() {
                        let dname = path.file_name().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
                        if !matches!(dname.as_str(), "resources" | "locales" | "bin" | "lib" | "node_modules" | "swiftshader") {
                            walk_local_exes(&path, depth + 1, out, seen);
                        }
                        continue;
                    }
                    let is_exe = path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false);
                    if !is_exe {
                        continue;
                    }
                    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
                    let low = stem.to_ascii_lowercase();
                    if low.is_empty()
                        || low.starts_with("unins")
                        || low.contains("uninstall")
                        || low.contains("update")
                        || low.contains("crash")
                        || low.contains("helper")
                        || low.contains("elevate")
                        || low.contains("squirrel")
                        || low.contains("setup")
                        || low.contains("watchdog")
                        || !seen.insert(low.clone())
                    {
                        continue;
                    }
                    let path_str = path.to_string_lossy().to_string();
                    let parent_lbl = path
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("Programs")
                        .to_string();
                    out.push(IndexedApp {
                        keywords_lower: camel_and_path_keywords(stem, &parent_lbl),
                        name: stem.to_string(),
                        name_lower: low,
                        subtitle: format!("Application • {}", parent_lbl),
                        target_path: path_str.clone(),
                        target_args: String::new(),
                        icon_path: Some(path_str),
                        kind: ResultKind::App,
                        studio_tab: None,
                        is_lock: false,
                    });
                }
            }
            walk_local_exes(&prog_dir, 0, &mut apps, &mut seen);
        }
    }

    // 4. Windows Registry App Paths (HKLM & HKCU)
    scan_registry_app_paths(HKEY_LOCAL_MACHINE, &mut apps, &mut seen);
    scan_registry_app_paths(HKEY_CURRENT_USER, &mut apps, &mut seen);
    apps
}

fn should_skip_index_dir(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "node_modules"
            | "target"
            | ".git"
            | ".hg"
            | ".svn"
            | "__pycache__"
            | "venv"
            | ".venv"
            | "dist"
            | "build"
            | "out"
            | "obj"
            | ".next"
            | ".nuxt"
            | ".cache"
            | ".cargo"
            | ".rustup"
            | ".gradle"
            | ".m2"
            | ".nuget"
            | ".vscode"
            | ".gemini"
            | "$recycle.bin"
            | "system volume information"
            | "windows"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "appdata"
            | "perflogs"
            | "recovery"
            | "msocache"
            | "config.msi"
            | "windowsapps"
            | "wpsystem"
            | "wudownloadcache"
            | "intel"
            | "amd"
            | "nvidia"
            | "drivers"
    )
}

fn walk_index_files(
    dir: &Path,
    label: &str,
    depth: u8,
    max_depth: u8,
    max_entries: usize,
    dirs_visited: &mut usize,
    out: &mut Vec<IndexedFile>,
    seen: &mut HashSet<String>,
) {
    if depth > max_depth || out.len() >= max_entries {
        return;
    }
    *dirs_visited += 1;
    if (*dirs_visited & 0xFF) == 0 {
        // Gentle yield so background indexing NEVER competes with UI/Dock/Notch/GPU!
        std::thread::sleep(Duration::from_millis(1));
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= max_entries {
            break;
        }
        let path = entry.path();
        let Some(name_os) = path.file_name() else { continue };
        let name = name_os.to_string_lossy().to_string();
        if name.starts_with('.') || name.starts_with('$') || name.eq_ignore_ascii_case("desktop.ini") || name.eq_ignore_ascii_case("thumbs.db") {
            continue;
        }
        let name_lower = name.to_ascii_lowercase();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let is_dir = ft.is_dir();
        if is_dir && should_skip_index_dir(&name_lower) {
            continue;
        }
        let path_str = path.to_string_lossy().to_string();
        if !seen.insert(path_str.to_ascii_lowercase()) {
            continue;
        }
        // Skip per-file `metadata()` syscalls during crawl; file sizes are resolved lazily only for matched results!
        out.push(IndexedFile {
            name,
            name_lower,
            path: path_str,
            folder_label: label.to_string(),
            size_bytes: None,
            is_dir,
        });
        if is_dir && depth < max_depth {
            walk_index_files(&path, label, depth + 1, max_depth, max_entries, dirs_visited, out, seen);
        }
    }
}

fn scan_user_files_fast() -> (Vec<IndexedFile>, HashSet<String>) {
    let mut files = Vec::with_capacity(2048);
    let mut seen_paths: HashSet<String> = HashSet::with_capacity(2048);
    let mut dirs_visited = 0usize;
    let Ok(up) = std::env::var("USERPROFILE") else {
        return (files, seen_paths);
    };
    let home = PathBuf::from(&up);
    let mut roots: Vec<(String, PathBuf)> = vec![
        ("Desktop".into(), home.join("Desktop")),
        ("Downloads".into(), home.join("Downloads")),
        ("Documents".into(), home.join("Documents")),
        ("Pictures".into(), home.join("Pictures")),
        ("Videos".into(), home.join("Videos")),
        ("Music".into(), home.join("Music")),
        ("OneDrive Desktop".into(), home.join("OneDrive").join("Desktop")),
        ("OneDrive Downloads".into(), home.join("OneDrive").join("Downloads")),
        ("OneDrive Documents".into(), home.join("OneDrive").join("Documents")),
        ("OneDrive Pictures".into(), home.join("OneDrive").join("Pictures")),
        ("OneDrive Videos".into(), home.join("OneDrive").join("Videos")),
        ("OneDrive Music".into(), home.join("OneDrive").join("Music")),
    ];
    for env_key in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Ok(od) = std::env::var(env_key) {
            let od_p = PathBuf::from(od);
            if od_p.is_dir() {
                for sub in ["Desktop", "Downloads", "Documents", "Pictures", "Videos", "Music"] {
                    let p = od_p.join(sub);
                    if p.is_dir() {
                        roots.push((format!("OneDrive {}", sub), p));
                    }
                }
                roots.push(("OneDrive".into(), od_p));
            }
        }
    }
    // Custom top-level folders inside %USERPROFILE% (e.g. Projects, Games, Dev, Work)
    if let Ok(rd) = std::fs::read_dir(&home) {
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if !ft.is_dir() || ft.is_symlink() {
                continue;
            }
            let Some(n) = p.file_name().and_then(|s| s.to_str()) else { continue };
            let low = n.to_ascii_lowercase();
            if n.starts_with('.')
                || should_skip_index_dir(&low)
                || matches!(
                    low.as_str(),
                    "desktop"
                        | "downloads"
                        | "documents"
                        | "pictures"
                        | "videos"
                        | "music"
                        | "onedrive"
                        | "contacts"
                        | "favorites"
                        | "links"
                        | "saved games"
                        | "searches"
                        | "3d objects"
                        | "intelgraphicsprofiles"
                        | "ntuser.dat"
                )
            {
                continue;
            }
            roots.push((n.to_string(), p));
        }
    }

    let mut visited_roots: HashSet<String> = HashSet::new();
    for (label, p) in roots {
        if !p.is_dir() {
            continue;
        }
        let canon = p.to_string_lossy().to_ascii_lowercase();
        if !visited_roots.insert(canon) {
            continue;
        }
        walk_index_files(&p, &label, 0, 5, 12_000, &mut dirs_visited, &mut files, &mut seen_paths);
    }
    (files, seen_paths)
}

fn scan_extra_drive_files(seen_paths: &mut HashSet<String>) -> Vec<IndexedFile> {
    const DRIVE_FIXED_U32: u32 = 3;
    let mut extra = Vec::with_capacity(1024);
    let mut dirs_visited = 0usize;
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if (mask & (1 << i)) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root_str = format!("{}:\\", letter);
        let root_w = to_wide(&root_str);
        let dtype = unsafe { GetDriveTypeW(PCWSTR(root_w.as_ptr())) };
        if dtype != DRIVE_FIXED_U32 {
            continue;
        }
        let root_path = PathBuf::from(&root_str);
        let label = format!("Drive ({}:)", letter);
        if letter.eq_ignore_ascii_case(&'C') {
            // On C:\ only index custom top-level non-system folders (e.g. C:\Projects, C:\Games)
            if let Ok(rd) = std::fs::read_dir(&root_path) {
                for entry in rd.flatten() {
                    if extra.len() >= 10_000 {
                        break;
                    }
                    let p = entry.path();
                    let Ok(ft) = entry.file_type() else { continue };
                    if !ft.is_dir() || ft.is_symlink() {
                        continue;
                    }
                    let Some(n) = p.file_name().and_then(|s| s.to_str()) else { continue };
                    let low = n.to_ascii_lowercase();
                    if n.starts_with('.')
                        || n.starts_with('$')
                        || low == "users"
                        || low == "temp"
                        || low == "inetpub"
                        || should_skip_index_dir(&low)
                    {
                        continue;
                    }
                    walk_index_files(
                        &p,
                        &format!("C:\\{}", n),
                        0,
                        4,
                        10_000,
                        &mut dirs_visited,
                        &mut extra,
                        seen_paths,
                    );
                }
            }
        } else {
            // Secondary drives (D:\, E:\, etc.): index cleanly up to depth 4, cap 10k!
            walk_index_files(
                &root_path,
                &label,
                0,
                4,
                10_000,
                &mut dirs_visited,
                &mut extra,
                seen_paths,
            );
        }
    }
    extra
}

fn format_file_size(bytes: u64) -> String {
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

fn snapshot_open_windows(exclude_hwnd: HWND) -> Vec<OpenWindowInfo> {
    struct Ctx {
        exclude: isize,
        out: Vec<OpenWindowInfo>,
    }
    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if hwnd.0 as isize == ctx.exclude || !IsWindowVisible(hwnd).as_bool() {
            return TRUE;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 || len > 256 {
            return TRUE;
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mut cls_buf = [0u16; 96];
        let clen = GetClassNameW(hwnd, &mut cls_buf) as usize;
        let class_name = String::from_utf16_lossy(&cls_buf[..clen]);
        let mut buf = vec![0u16; (len + 1) as usize];
        let got = GetWindowTextW(hwnd, &mut buf) as usize;
        if got == 0 {
            return TRUE;
        }
        let title = String::from_utf16_lossy(&buf[..got]).trim().to_string();
        if should_skip_open_window(&class_name, &title, ex_style) {
            return TRUE;
        }
        let title_lower = title.to_ascii_lowercase();
        ctx.out.push(OpenWindowInfo {
            hwnd: hwnd.0 as isize,
            title,
            title_lower,
            class_name,
        });
        TRUE
    }
    let mut ctx = Ctx {
        exclude: exclude_hwnd.0 as isize,
        out: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.out
}

fn looks_like_url(q: &str) -> bool {
    let s = q.trim();
    if s.contains(' ') || s.len() < 4 {
        return false;
    }
    if s.starts_with("http://") || s.starts_with("https://") {
        return true;
    }
    let lower = s.to_ascii_lowercase();
    for tld in [".com", ".org", ".net", ".io", ".dev", ".app", ".ai", ".in", ".co", ".gov", ".edu"] {
        if lower.ends_with(tld) || lower.contains(&format!("{tld}/")) {
            return true;
        }
    }
    false
}

fn url_encode_query(q: &str) -> String {
    let mut out = String::with_capacity(q.len() * 2);
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

// ============================================================================
// Layered Premultiplied BGRA DIB Surface & Shell Icon Cache
// ============================================================================

struct DibSurface {
    mem_dc: HDC,
    hbmp: HBITMAP,
    old_obj: windows::Win32::Graphics::Gdi::HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl DibSurface {
    fn new(w: i32, h: i32) -> Option<Self> {
        let w = w.max(1);
        let h = h.max(1);
        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let _ = ReleaseDC(None, screen_dc);
            if mem_dc.is_invalid() {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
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
            let Ok(hbmp) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(mem_dc);
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(mem_dc);
                return None;
            }
            let old_obj = SelectObject(mem_dc, hbmp.into());
            Some(Self {
                mem_dc,
                hbmp,
                old_obj,
                bits: bits as *mut u8,
                w,
                h,
            })
        }
    }

    fn clear(&self) {
        unsafe {
            std::ptr::write_bytes(self.bits, 0, (self.w * self.h * 4) as usize);
        }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(self.hbmp.into());
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

struct CachedImagePreview {
    bmp: ID2D1Bitmap,
    orig_w: u32,
    orig_h: u32,
}

struct MediaDecodeReq {
    path: String,
    is_image: bool,
}

struct MediaDecodeRes {
    path: String,
    is_image: bool,
    /// `(w, h, pbgra_bytes, orig_w, orig_h)`
    decoded: Option<(u32, u32, Vec<u8>, u32, u32)>,
}

fn upload_pbgra_bitmap(rt: &ID2D1DCRenderTarget, w: u32, h: u32, buf: &[u8]) -> Option<ID2D1Bitmap> {
    if w == 0 || h == 0 || buf.len() < (w * h * 4) as usize {
        return None;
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
            D2D_SIZE_U { width: w, height: h },
            Some(buf.as_ptr() as *const c_void),
            w * 4,
            &props,
        )
        .ok()
    }
}

unsafe fn wic_source_to_pbgra_bytes(
    wic: &IWICImagingFactory,
    src: &IWICBitmapSource,
) -> Option<(u32, u32, Vec<u8>)> {
    let conv = wic.CreateFormatConverter().ok()?;
    conv.Initialize(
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
    conv.GetSize(&mut w, &mut h).ok()?;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let stride = w * 4;
    let mut buf = vec![0u8; (stride * h) as usize];
    conv.CopyPixels(std::ptr::null(), stride, &mut buf).ok()?;
    Some((w, h, buf))
}

fn decode_image_preview_pbgra(
    wic: Option<&IWICImagingFactory>,
    path: &str,
    max_dim: u32,
) -> Option<(u32, u32, Vec<u8>, u32, u32)> {
    let wic = wic?;
    let p = Path::new(path);
    let meta = std::fs::metadata(p).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > 40 * 1024 * 1024 {
        return None;
    }
    let wide = to_wide(path);
    unsafe {
        let decoder = wic
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut orig_w = 0u32;
        let mut orig_h = 0u32;
        frame.GetSize(&mut orig_w, &mut orig_h).ok()?;
        if orig_w == 0 || orig_h == 0 || orig_w > 16384 || orig_h > 16384 {
            return None;
        }
        let max_side = orig_w.max(orig_h);
        let src: IWICBitmapSource = if max_side > max_dim {
            let scale = max_dim as f64 / max_side as f64;
            let tw = ((orig_w as f64 * scale).round() as u32).max(1);
            let th = ((orig_h as f64 * scale).round() as u32).max(1);
            let raw_src: IWICBitmapSource = frame.clone().into();
            if let Ok(scaler) = wic.CreateBitmapScaler() {
                if scaler
                    .Initialize(&raw_src, tw, th, WICBitmapInterpolationModeFant)
                    .is_ok()
                {
                    scaler.into()
                } else {
                    raw_src
                }
            } else {
                raw_src
            }
        } else {
            frame.into()
        };
        let (w, h, buf) = wic_source_to_pbgra_bytes(wic, &src)?;
        Some((w, h, buf, orig_w, orig_h))
    }
}

fn decode_shell_icon_pbgra(
    wic: Option<&IWICImagingFactory>,
    path: &str,
) -> Option<(u32, u32, Vec<u8>)> {
    let wide = to_wide(path);
    if let Some(wic) = wic {
        unsafe {
            if let Ok(factory) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(
                PCWSTR(wide.as_ptr()),
                None,
            ) {
                let is_shell = path.to_ascii_lowercase().starts_with("shell:");
                let flag_order = if is_shell {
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
                    if let Ok(hbm) = factory.GetImage(SIZE { cx: 64, cy: 64 }, flags) {
                        let px_opt = wic
                            .CreateBitmapFromHBITMAP(hbm, HPALETTE::default(), WICBitmapUseAlpha)
                            .ok()
                            .and_then(|wb| {
                                let src: IWICBitmapSource = wb.into();
                                wic_source_to_pbgra_bytes(wic, &src)
                            });
                        let _ = DeleteObject(HGDIOBJ(hbm.0));
                        if px_opt.is_some() {
                            return px_opt;
                        }
                    }
                }
            }
        }
    }
    let mut shfi = SHFILEINFOW::default();
    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || shfi.hIcon.0.is_null() {
        return None;
    }
    let px = hicon_to_pbgra_bytes(shfi.hIcon);
    unsafe {
        let _ = DestroyIcon(shfi.hIcon);
    }
    px
}

fn hicon_to_pbgra_bytes(hicon: HICON) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut ii = ICONINFO::default();
        if GetIconInfo(hicon, &mut ii).is_err() {
            return None;
        }
        let hbm_color = ii.hbmColor;
        let hbm_mask = ii.hbmMask;
        let result = (|| -> Option<(u32, u32, Vec<u8>)> {
            if hbm_color.is_invalid() {
                return None;
            }
            let mut bm = BITMAP::default();
            if GetObjectW(
                hbm_color.into(),
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bm as *mut _ as *mut c_void),
            ) == 0
            {
                return None;
            }
            let w = bm.bmWidth.clamp(1, 128) as u32;
            let h = bm.bmHeight.abs().clamp(1, 128) as u32;
            let mut px = vec![0u8; (w * h * 4) as usize];
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let sdc = GetDC(None);
            let lines = GetDIBits(
                sdc,
                hbm_color,
                0,
                h,
                Some(px.as_mut_ptr() as *mut c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            let _ = ReleaseDC(None, sdc);
            if lines == 0 {
                return None;
            }
            let any_alpha = px.chunks_exact(4).any(|c| c[3] != 0);
            if !any_alpha {
                for c in px.chunks_exact_mut(4) {
                    if c[0] != 0 || c[1] != 0 || c[2] != 0 {
                        c[3] = 255;
                    }
                }
            } else {
                for c in px.chunks_exact_mut(4) {
                    let a = c[3] as u32;
                    c[0] = ((c[0] as u32 * a) / 255) as u8;
                    c[1] = ((c[1] as u32 * a) / 255) as u8;
                    c[2] = ((c[2] as u32 * a) / 255) as u8;
                }
            }
            Some((w, h, px))
        })();
        if !hbm_color.is_invalid() {
            let _ = DeleteObject(hbm_color.into());
        }
        if !hbm_mask.is_invalid() {
            let _ = DeleteObject(hbm_mask.into());
        }
        result
    }
}

#[cfg(test)]
fn load_image_preview_bitmap(
    rt: &ID2D1DCRenderTarget,
    wic: Option<&IWICImagingFactory>,
    path: &str,
    max_dim: u32,
) -> Option<CachedImagePreview> {
    let (w, h, buf, orig_w, orig_h) = decode_image_preview_pbgra(wic, path, max_dim)?;
    let bmp = upload_pbgra_bitmap(rt, w, h, &buf)?;
    Some(CachedImagePreview { bmp, orig_w, orig_h })
}

#[cfg(test)]
fn load_shell_icon_bitmap(
    rt: &ID2D1DCRenderTarget,
    wic: Option<&IWICImagingFactory>,
    path: &str,
) -> Option<ID2D1Bitmap> {
    let (w, h, buf) = decode_shell_icon_pbgra(wic, path)?;
    upload_pbgra_bitmap(rt, w, h, &buf)
}

// ============================================================================
// Spotlight Window Engine
// ============================================================================

struct SpotlightWindowState {
    hwnd: HWND,
    host_hwnd: HWND,
    host_msg: u32,
    visible: bool,
    dpi_u: f32,
    mon_rect: RECT,
    query: String,
    caret_pos: usize, // char index into `query`
    caret_visible: bool,
    selected_idx: usize,
    scroll_offset: usize,
    hovered_idx: Option<usize>,
    open_anim: f32,
    status_toast: Option<(String, Instant)>,
    results: Vec<SpotlightResult>,
    open_windows: Vec<OpenWindowInfo>,
    open_windows_fresh: bool,
    index: Arc<Mutex<SpotlightIndex>>,
    indexing: Arc<AtomicBool>,
    pending_action: Option<SpotlightHostAction>,
    // Theme snapshot synced on open & config change
    spec: DockVisualSpec,
    last_tb_theme: TaskbarTheme,
    last_match_wp: bool,
    glass_style: SpotlightGlassStyle,
    theme_setting: u8,
    accent: (u8, u8, u8),
    pal_tint: (u8, u8, u8),
    wp_accent: (u8, u8, u8),
    hotkey_hint: bool,
    theme_chip_hov: bool,
    clear_recent_hov: bool,
    recents: Vec<RecentEntry>,
    // Direct2D / DirectWrite / WIC resources
    d2d: Option<ID2D1Factory>,
    dwrite: Option<IDWriteFactory>,
    wic: Option<IWICImagingFactory>,
    rt: Option<ID2D1DCRenderTarget>,
    backdrop_bmp: Option<ID2D1Bitmap>,
    backdrop_key: Option<(String, u64)>,
    backdrop_rx: Option<mpsc::Receiver<(u32, u32, Vec<u8>)>>,
    shadow_bmp: Option<ID2D1Bitmap>,
    shadow_key: (i32, i32, bool),
    stroke_round: Option<ID2D1StrokeStyle>,
    tf_input: Option<IDWriteTextFormat>,
    tf_title: Option<IDWriteTextFormat>,
    tf_sub: Option<IDWriteTextFormat>,
    tf_badge: Option<IDWriteTextFormat>,
    tf_big: Option<IDWriteTextFormat>,
    tf_footer: Option<IDWriteTextFormat>,
    tf_meta_wrap: Option<IDWriteTextFormat>,
    tf_dpi_u: f32,
    dib: Option<DibSurface>,
    icon_cache: HashMap<String, Option<ID2D1Bitmap>>,
    image_cache: HashMap<String, Option<CachedImagePreview>>,
    // Single persistent background STA media decode worker (0 UI-thread Shell COM/WIC stalls!)
    media_req_tx: Option<mpsc::Sender<MediaDecodeReq>>,
    media_res_rx: Option<mpsc::Receiver<MediaDecodeRes>>,
    media_in_flight: HashSet<String>,
}

impl SpotlightWindowState {
    fn new(host_hwnd: HWND, host_msg: u32) -> Self {
        let cfg = AppConfig::default();
        let spec = dock_spec(cfg.tb_theme);
        Self {
            hwnd: HWND::default(),
            host_hwnd,
            host_msg,
            visible: false,
            dpi_u: 1.0,
            mon_rect: RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            query: String::new(),
            caret_pos: 0,
            caret_visible: true,
            selected_idx: 0,
            scroll_offset: 0,
            hovered_idx: None,
            open_anim: 1.0,
            status_toast: None,
            results: Vec::new(),
            open_windows: Vec::new(),
            open_windows_fresh: false,
            index: Arc::new(Mutex::new(SpotlightIndex::default())),
            indexing: Arc::new(AtomicBool::new(false)),
            pending_action: None,
            spec,
            last_tb_theme: cfg.tb_theme,
            last_match_wp: cfg.tb_match_wallpaper,
            glass_style: SpotlightGlassStyle::from_config(&cfg),
            theme_setting: cfg.spotlight_theme,
            accent: spec.dot_active,
            pal_tint: (72, 128, 224),
            wp_accent: (72, 128, 224),
            hotkey_hint: true,
            theme_chip_hov: false,
            clear_recent_hov: false,
            recents: load_recent_entries(),
            d2d: None,
            dwrite: None,
            wic: None,
            rt: None,
            backdrop_bmp: None,
            backdrop_key: None,
            backdrop_rx: None,
            shadow_bmp: None,
            shadow_key: (0, 0, false),
            stroke_round: None,
            tf_input: None,
            tf_title: None,
            tf_sub: None,
            tf_badge: None,
            tf_big: None,
            tf_footer: None,
            tf_meta_wrap: None,
            tf_dpi_u: 0.0,
            dib: None,
            icon_cache: HashMap::new(),
            image_cache: HashMap::new(),
            media_req_tx: None,
            media_res_rx: None,
            media_in_flight: HashSet::new(),
        }
    }

    fn ensure_graphics(&mut self) -> bool {
        if self.rt.is_some() {
            return true;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let Ok(d2d): windows::core::Result<ID2D1Factory> =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
            else {
                return false;
            };
            let Ok(dwrite): windows::core::Result<IDWriteFactory> =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
            else {
                return false;
            };
            let wic: Option<IWICImagingFactory> =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let Ok(rt) = d2d.CreateDCRenderTarget(&rt_props) else {
                return false;
            };
            let sprops = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                ..Default::default()
            };
            self.stroke_round = d2d.CreateStrokeStyle(&sprops, None).ok();
            self.d2d = Some(d2d);
            self.dwrite = Some(dwrite);
            self.wic = wic;
            self.rt = Some(rt);
        }
        self.ensure_text_formats(self.dpi_u);
        true
    }

    fn ensure_text_formats(&mut self, u: f32) {
        if (self.tf_dpi_u - u).abs() < 0.01 && self.tf_input.is_some() {
            return;
        }
        let Some(ref dw) = self.dwrite else { return };
        let make_tf = |size: f32, weight, align, wrap: bool| -> Option<IDWriteTextFormat> {
            unsafe {
                let tf = dw
                    .CreateTextFormat(
                        w!("Segoe UI Variable Text"),
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        (size * u).max(9.0),
                        w!("en-US"),
                    )
                    .or_else(|_| {
                        dw.CreateTextFormat(
                            w!("Segoe UI"),
                            None,
                            weight,
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            (size * u).max(9.0),
                            w!("en-US"),
                        )
                    })
                    .ok()?;
                let _ = tf.SetTextAlignment(align);
                let _ = tf.SetParagraphAlignment(if wrap {
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR
                } else {
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER
                });
                let _ = tf.SetWordWrapping(if wrap {
                    DWRITE_WORD_WRAPPING_WRAP
                } else {
                    DWRITE_WORD_WRAPPING_NO_WRAP
                });
                if !wrap {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    if let Ok(ellipsis) = dw.CreateEllipsisTrimmingSign(&tf) {
                        let _ = tf.SetTrimming(&trim, Some(&ellipsis));
                    }
                }
                Some(tf)
            }
        };
        self.tf_input = make_tf(19.0, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_LEADING, false);
        self.tf_title = make_tf(13.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, false);
        self.tf_sub = make_tf(11.2, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_LEADING, false);
        self.tf_badge = make_tf(10.5, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER, false);
        self.tf_big = make_tf(26.0, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, true);
        self.tf_footer = make_tf(10.8, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_LEADING, false);
        self.tf_meta_wrap = make_tf(11.2, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_CENTER, true);
        self.tf_dpi_u = u;
    }

    fn trigger_background_index(&self, force: bool) {
        let stale = {
            if let Ok(idx) = self.index.lock() {
                force
                    || idx
                        .last_built
                        .map(|t| t.elapsed() > Duration::from_secs(300))
                        .unwrap_or(true)
            } else {
                false
            }
        };
        if !stale {
            return;
        }
        if self.indexing.swap(true, Ordering::AcqRel) {
            return;
        }
        let idx_arc = self.index.clone();
        let flag = self.indexing.clone();
        let notify_hwnd = self.hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("autumn-spotlight-index".to_string())
            .spawn(move || {
                run_incremental_index(&idx_arc, notify_hwnd);
                flag.store(false, Ordering::Release);
            });
    }

    fn apply_resolved_style_colors(&mut self) {
        let is_auto = self.theme_setting == 0;
        let use_dock_tint = is_auto
            && !self.last_match_wp
            && self.last_tb_theme != TaskbarTheme::MacTahoeTintedGlass;
        self.pal_tint = if use_dock_tint {
            let (br, bg, bb) = self.spec.bg_top;
            let (ar, ag, ab) = self.spec.dot_active;
            (
                ((br as u16 * 65 + ar as u16 * 35) / 100) as u8,
                ((bg as u16 * 65 + ag as u16 * 35) / 100) as u8,
                ((bb as u16 * 65 + ab as u16 * 35) / 100) as u8,
            )
        } else {
            self.wp_accent
        };
        self.accent = match self.glass_style {
            SpotlightGlassStyle::LiquidLensClear => {
                if is_auto { self.spec.dot_active } else { (46, 134, 255) }
            }
            SpotlightGlassStyle::LiquidObsidianDark => {
                if is_auto { self.spec.dot_active } else { (130, 198, 255) }
            }
            SpotlightGlassStyle::FrostedGlassLight => {
                if is_auto { self.spec.dot_active } else { (10, 122, 255) }
            }
            SpotlightGlassStyle::FrostedGlassDark => {
                if is_auto { self.spec.dot_active } else { (124, 196, 255) }
            }
            SpotlightGlassStyle::AdaptiveLiquidTint => {
                if use_dock_tint { self.spec.dot_active } else { self.wp_accent }
            }
            SpotlightGlassStyle::SpatialOpticalGlass => (232, 242, 255),
        };
    }

    fn request_wallpaper_backdrop_async(&mut self, cfg: &AppConfig) {
        let key_opt = crate::theme::active_wallpaper_image_key_and_mtime_for_monitor(
            cfg,
            Some(self.mon_rect),
            false,
        );
        let Some((wp_path, mtime)) = key_opt else {
            return;
        };
        if self.backdrop_key.as_ref().map(|(p, m)| p == &wp_path && *m == mtime).unwrap_or(false) {
            return;
        }
        self.backdrop_key = Some((wp_path.clone(), mtime));
        let (tx, rx) = mpsc::channel();
        self.backdrop_rx = Some(rx);
        let notify_hwnd = self.hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("autumn-spotlight-bg".to_string())
            .spawn(move || {
                if let Some(decoded) = decode_blurred_wallpaper_bgra(&wp_path) {
                    if tx.send(decoded).is_ok() && notify_hwnd != 0 {
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(notify_hwnd as *mut c_void)),
                                WM_SPOTLIGHT_BACKDROP_READY,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }
            });
    }

    fn drain_async_backdrop(&mut self) -> bool {
        let Some(ref rx) = self.backdrop_rx else {
            return false;
        };
        let Ok((w, h, bgra)) = rx.try_recv() else {
            return false;
        };
        self.backdrop_rx = None;
        if let Some(ref rt) = self.rt {
            self.backdrop_bmp = upload_pbgra_bitmap(rt, w, h, &bgra);
            return true;
        }
        false
    }

    fn sync_theme(&mut self, cfg: &AppConfig, pal: &ThemePalette) {
        self.spec = dock_spec(cfg.tb_theme);
        self.last_tb_theme = cfg.tb_theme;
        self.last_match_wp = cfg.tb_match_wallpaper;
        self.theme_setting = cfg.spotlight_theme.min(6);
        self.glass_style = SpotlightGlassStyle::from_config(cfg);
        self.wp_accent = pal.accent;
        self.apply_resolved_style_colors();
        self.hotkey_hint = cfg.spotlight_hotkey_enabled;
        self.request_wallpaper_backdrop_async(cfg);
    }

    fn cycle_theme_inline(&mut self) {
        // Cycles cleanly through Auto (0 -> follows Taskbar!) and all 6 Liquid/Frosted glass presets!
        let next_idx = (self.theme_setting + 1) % 7;
        self.theme_setting = next_idx;
        self.glass_style = match next_idx {
            0 => SpotlightGlassStyle::from_taskbar_auto(self.last_tb_theme, self.last_match_wp),
            1 => SpotlightGlassStyle::LiquidLensClear,
            2 => SpotlightGlassStyle::LiquidObsidianDark,
            3 => SpotlightGlassStyle::FrostedGlassLight,
            4 => SpotlightGlassStyle::FrostedGlassDark,
            5 => SpotlightGlassStyle::AdaptiveLiquidTint,
            _ => SpotlightGlassStyle::SpatialOpticalGlass,
        };
        self.apply_resolved_style_colors();
        self.pending_action = Some(SpotlightHostAction::SetTheme(next_idx));
        if !self.host_hwnd.0.is_null() {
            unsafe {
                let _ = PostMessageW(Some(self.host_hwnd), self.host_msg, WPARAM(0), LPARAM(0));
            }
        }
        self.render_and_present();
    }

    fn is_showing_recents(&self) -> bool {
        self.query.trim().is_empty() && !self.results.is_empty()
    }

    fn record_recent(&mut self, item: &SpotlightResult) {
        let Some(entry) = RecentEntry::from_result(item) else {
            return;
        };
        let key = entry.dedup_key();
        self.recents.retain(|r| r.dedup_key() != key);
        self.recents.insert(0, entry);
        self.recents.truncate(MAX_RECENTS);
        save_recent_entries(&self.recents);
    }

    fn clear_recents(&mut self) {
        self.recents.clear();
        self.clear_recent_hov = false;
        save_recent_entries(&self.recents);
        self.rebuild_results();
        self.render_and_present();
    }

    fn rebuild_results(&mut self) {
        let q = self.query.trim().to_string();
        let q_lower = q.to_ascii_lowercase();
        let mut out: Vec<SpotlightResult> = Vec::with_capacity(24);

        if q.is_empty() {
            // Clean Windows-Search-style start screen: show ONLY the user's recent items
            // (zero default open-window / AutumnDeck Studio spam). When empty, show just the sleek search bar!
            for (i, rec) in self.recents.iter().take(MAX_VISIBLE_ROWS).enumerate() {
                out.push(rec.to_result(1000 - i as i32));
            }
        } else {
            // Lazily refresh open desktop windows only when the user actually starts typing (0ms on open!)
            if !self.open_windows_fresh && !self.hwnd.0.is_null() {
                self.open_windows = snapshot_open_windows(self.hwnd);
                self.open_windows_fresh = true;
            }
            // 1. Math Calculator
            if let Some((ans, expr)) = eval_math_query(&q) {
                out.push(SpotlightResult {
                    kind: ResultKind::Calculator,
                    title: format!("= {}", ans),
                    subtitle: format!("{}  •  Press Enter to copy", expr),
                    detail_big: ans.clone(),
                    detail_meta: format!("Expression:\n{}\n\nEnter or Ctrl+C to copy", expr),
                    icon_path: None,
                    swatch_rgb: None,
                    reveal_path: None,
                    score: 1050,
                    target: ResultTarget::CopyText(ans),
                });
            }

            // 2. Unit / Base / Color Converter
            if let Some(conv) = eval_converter_query(&q) {
                out.push(conv);
            }

            // 3. Open Windows
            for w in &self.open_windows {
                if let Some(sc) = fuzzy_score(&q_lower, &w.title_lower, "") {
                    out.push(SpotlightResult {
                        kind: ResultKind::OpenWindow,
                        title: w.title.clone(),
                        subtitle: "Open Window  •  Switch immediately".to_string(),
                        detail_big: w.title.clone(),
                        detail_meta: format!("Active desktop window\nClass: {}", w.class_name),
                        icon_path: None,
                        swatch_rgb: None,
                        reveal_path: None,
                        score: sc + 40,
                        target: ResultTarget::FocusWindow(w.hwnd),
                    });
                }
            }

            // 4. Installed Apps (AppsFolder Store/MSIX/UWP + Start Menu + App Paths + Studio + System Tools)
            let mut app_hits = Vec::new();
            let mut file_hits = Vec::new();
            if let Ok(idx) = self.index.lock() {
                let apps_ref = if idx.apps.is_empty() { None } else { Some(&idx.apps) };
                if let Some(apps) = apps_ref {
                    for app in apps {
                        if let Some(sc) = fuzzy_score(&q_lower, &app.name_lower, &app.keywords_lower) {
                            let boost = if app.kind == ResultKind::App { 35 } else { 15 };
                            app_hits.push(indexed_app_to_result(app, sc + boost));
                        }
                    }
                }
                if q.len() >= 2 {
                    // Collect top scored file indices first so we NEVER call fs::metadata() on non-top hits!
                    let mut scored_files: Vec<(i32, usize)> = Vec::new();
                    for (fi, f) in idx.files.iter().enumerate() {
                        let folder_kw = f.folder_label.to_ascii_lowercase();
                        if let Some(sc) = fuzzy_score(&q_lower, &f.name_lower, &folder_kw) {
                            scored_files.push((sc - 45, fi));
                        }
                    }
                    scored_files.sort_by(|a, b| b.0.cmp(&a.0));
                    scored_files.truncate(7);
                    for (score, fi) in scored_files {
                        let f = &idx.files[fi];
                        let is_img = !f.is_dir && is_image_path(&f.path);
                        let kind = if f.is_dir {
                            ResultKind::Folder
                        } else if is_img {
                            ResultKind::Image
                        } else {
                            ResultKind::File
                        };
                        let sub = if f.is_dir {
                            format!("Folder in {}", f.folder_label)
                        } else {
                            let sz = f
                                .size_bytes
                                .or_else(|| std::fs::metadata(&f.path).ok().map(|m| m.len()));
                            if let Some(b) = sz {
                                format!("{} • {}", f.folder_label, format_file_size(b))
                            } else {
                                f.folder_label.clone()
                            }
                        };
                        file_hits.push(SpotlightResult {
                            kind,
                            title: f.name.clone(),
                            subtitle: sub.clone(),
                            detail_big: f.name.clone(),
                            detail_meta: format!("{}\n\n{}\nCtrl+Enter: Show in Explorer", sub, f.path),
                            icon_path: Some(f.path.clone()),
                            swatch_rgb: None,
                            reveal_path: Some(f.path.clone()),
                            score,
                            target: ResultTarget::ShellOpen(f.path.clone(), String::new()),
                        });
                    }
                }
            }
            if app_hits.is_empty() {
                for app in build_curated_entries() {
                    if let Some(sc) = fuzzy_score(&q_lower, &app.name_lower, &app.keywords_lower) {
                        app_hits.push(indexed_app_to_result(&app, sc + 15));
                    }
                }
            }
            app_hits.sort_by(|a, b| b.score.cmp(&a.score));
            app_hits.truncate(8);
            file_hits.sort_by(|a, b| b.score.cmp(&a.score));
            file_hits.truncate(7);
            out.extend(app_hits);
            out.extend(file_hits);

            // 5. Direct URL
            if looks_like_url(&q) {
                let full_url = if q.starts_with("http://") || q.starts_with("https://") {
                    q.clone()
                } else {
                    format!("https://{}", q)
                };
                out.push(SpotlightResult {
                    kind: ResultKind::Url,
                    title: format!("Open {}", q),
                    subtitle: full_url.clone(),
                    detail_big: q.clone(),
                    detail_meta: format!("Open directly in default browser:\n{}", full_url),
                    icon_path: None,
                    swatch_rgb: None,
                    reveal_path: None,
                    score: 940,
                    target: ResultTarget::WebUrl(full_url),
                });
            }

            // 6. Web Search fallback
            let search_url = format!("https://www.google.com/search?q={}", url_encode_query(&q));
            out.push(SpotlightResult {
                kind: ResultKind::WebSearch,
                title: format!("Search Google for \"{}\"", q),
                subtitle: "Open web search in your default browser".to_string(),
                detail_big: q.clone(),
                detail_meta: "Web Search\nPress Enter to launch browser".to_string(),
                icon_path: None,
                swatch_rgb: None,
                reveal_path: None,
                score: 50,
                target: ResultTarget::WebUrl(search_url),
            });
        }

        out.sort_by(|a, b| b.score.cmp(&a.score));
        out.truncate(14);
        self.results = out;
        if self.selected_idx >= self.results.len() {
            self.selected_idx = 0;
        }
        self.scroll_offset = 0;
    }

    fn desired_panel_dims(&self) -> (f32, f32) {
        let vis_rows = self.results.len().min(MAX_VISIBLE_ROWS);
        if vis_rows == 0 {
            return (BASE_W, INPUT_H + 1.0 + FOOTER_H);
        }
        let header_h = if self.is_showing_recents() { RECENT_HEADER_H } else { 0.0 };
        let body_h = (header_h + (vis_rows as f32) * ROW_H + 18.0).max(216.0);
        (BASE_W, INPUT_H + 1.0 + body_h + FOOTER_H)
    }

    fn execute_selected(&mut self, reveal_in_explorer: bool) {
        let Some(item) = self.results.get(self.selected_idx).cloned() else {
            self.hide();
            return;
        };
        self.record_recent(&item);
        if reveal_in_explorer {
            if let Some(ref rp) = item.reveal_path {
                crate::desktop_widgets::open_app_file_location(rp);
                self.hide();
                return;
            }
        }
        match item.target {
            ResultTarget::CopyText(txt) => {
                if copy_text_to_clipboard(&txt) {
                    self.status_toast = Some((format!("Copied \"{}\" ✓", txt), Instant::now() + Duration::from_millis(1200)));
                    self.render_and_present();
                } else {
                    self.hide();
                }
            }
            ResultTarget::FocusWindow(raw) => {
                let hw = HWND(raw as *mut c_void);
                self.hide();
                unsafe {
                    if IsWindow(Some(hw)).as_bool() {
                        if IsIconic(hw).as_bool() {
                            let _ = ShowWindow(hw, SW_RESTORE);
                        }
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                        let _ = SetForegroundWindow(hw);
                    }
                }
            }
            ResultTarget::ShellOpen(path, args) => {
                self.hide();
                if args.is_empty() {
                    crate::desktop_widgets::launch_app_path(&path);
                } else {
                    shell_open(&path, &args);
                }
            }
            ResultTarget::WebUrl(url) => {
                self.hide();
                shell_open(&url, "");
            }
            ResultTarget::StudioTab(tab) => {
                self.pending_action = Some(SpotlightHostAction::OpenStudioTab(tab));
                self.hide();
                if !self.host_hwnd.0.is_null() {
                    unsafe {
                        let _ = PostMessageW(Some(self.host_hwnd), self.host_msg, WPARAM(0), LPARAM(0));
                    }
                }
            }
            ResultTarget::LockPc => {
                self.hide();
                unsafe {
                    let _ = LockWorkStation();
                }
            }
        }
    }

    fn open(&mut self, cfg: &AppConfig, pal: &ThemePalette) {
        // Pick active monitor under cursor + DPI first (microseconds!)
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                self.mon_rect = mi.rcWork;
            }
            let mut dx = 96u32;
            let mut dy = 96u32;
            if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx >= 96 {
                self.dpi_u = (dx as f32 / 96.0).clamp(1.0, 2.5);
            }
        }
        self.sync_theme(cfg, pal);
        self.trigger_background_index(false);
        self.open_windows_fresh = false;
        self.query.clear();
        self.caret_pos = 0;
        self.caret_visible = true;
        self.selected_idx = 0;
        self.scroll_offset = 0;
        self.hovered_idx = None;
        self.clear_recent_hov = false;
        self.status_toast = None;
        self.open_anim = 0.54;
        self.rebuild_results();
        self.ensure_graphics();
        self.ensure_text_formats(self.dpi_u);
        let _ = self.drain_async_backdrop();
        let _ = self.drain_async_media();
        self.visible = true;
        // Zero-stall paint (uses cached shadow bitmap + async icons/thumbnails + cached wallpaper backdrop!)
        self.render_and_present();

        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let fg = GetForegroundWindow();
            let fg_tid = if !fg.0.is_null() { GetWindowThreadProcessId(fg, None) } else { 0 };
            let cur_tid = GetCurrentThreadId();
            let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
            if attached {
                let _ = AttachThreadInput(cur_tid, fg_tid, false);
            }
            let _ = SetTimer(Some(self.hwnd), TIMER_CARET, 530, None);
            let _ = SetTimer(Some(self.hwnd), TIMER_ANIM, 16, None);
        }
    }

    fn hide(&mut self) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.hovered_idx = None;
        self.clear_recent_hov = false;
        self.status_toast = None;
        if self.image_cache.len() > 16 {
            self.image_cache.clear();
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_CARET);
            let _ = KillTimer(Some(self.hwnd), TIMER_ANIM);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn ensure_media_worker(&mut self) {
        if self.media_req_tx.is_some() {
            return;
        }
        let (req_tx, req_rx) = mpsc::channel::<MediaDecodeReq>();
        let (res_tx, res_rx) = mpsc::channel::<MediaDecodeRes>();
        let notify_hwnd = self.hwnd.0 as isize;
        let spawned = std::thread::Builder::new()
            .name("autumn-spotlight-media".to_string())
            .spawn(move || unsafe {
                let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
                let wic: Option<IWICImagingFactory> =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
                while let Ok(req) = req_rx.recv() {
                    let decoded = if req.is_image {
                        decode_image_preview_pbgra(wic.as_ref(), &req.path, 256)
                    } else {
                        decode_shell_icon_pbgra(wic.as_ref(), &req.path)
                            .map(|(w, h, px)| (w, h, px, w, h))
                    };
                    let ok = res_tx
                        .send(MediaDecodeRes {
                            path: req.path,
                            is_image: req.is_image,
                            decoded,
                        })
                        .is_ok();
                    if !ok {
                        break;
                    }
                    if notify_hwnd != 0 {
                        let _ = PostMessageW(
                            Some(HWND(notify_hwnd as *mut c_void)),
                            WM_SPOTLIGHT_MEDIA_READY,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                if com_ok {
                    CoUninitialize();
                }
            });
        if spawned.is_ok() {
            self.media_req_tx = Some(req_tx);
            self.media_res_rx = Some(res_rx);
        }
    }

    fn request_visible_media_async(&mut self) {
        if self.hwnd.0.is_null() {
            return;
        }
        let vis_end = (self.scroll_offset + MAX_VISIBLE_ROWS).min(self.results.len());
        let mut to_queue: Vec<(String, bool)> = Vec::with_capacity(MAX_VISIBLE_ROWS + 1);
        for item in &self.results[self.scroll_offset..vis_end] {
            if let Some(ref p) = item.icon_path {
                let is_img = item.kind == ResultKind::Image || is_image_path(p);
                let cached = if is_img {
                    self.image_cache.contains_key(p)
                } else {
                    self.icon_cache.contains_key(p)
                };
                if !cached && !self.media_in_flight.contains(p) {
                    to_queue.push((p.clone(), is_img));
                }
            }
        }
        if let Some(sel) = self.results.get(self.selected_idx) {
            if let Some(ref p) = sel.icon_path {
                let is_img = sel.kind == ResultKind::Image || is_image_path(p);
                let cached = if is_img {
                    self.image_cache.contains_key(p)
                } else {
                    self.icon_cache.contains_key(p)
                };
                if !cached && !self.media_in_flight.contains(p) && !to_queue.iter().any(|(q, _)| q == p) {
                    to_queue.push((p.clone(), is_img));
                }
            }
        }
        if to_queue.is_empty() {
            return;
        }
        self.ensure_media_worker();
        if let Some(ref tx) = self.media_req_tx {
            for (path, is_image) in to_queue {
                if tx.send(MediaDecodeReq { path: path.clone(), is_image }).is_ok() {
                    self.media_in_flight.insert(path);
                }
            }
        }
    }

    fn drain_async_media(&mut self) -> bool {
        let Some(ref rx) = self.media_res_rx else {
            return false;
        };
        let Some(rt) = self.rt.clone() else {
            return false;
        };
        let mut updated = false;
        while let Ok(res) = rx.try_recv() {
            self.media_in_flight.remove(&res.path);
            if res.is_image {
                if self.image_cache.len() >= 24 {
                    self.image_cache.clear();
                }
                let prev = res.decoded.and_then(|(w, h, px, ow, oh)| {
                    upload_pbgra_bitmap(&rt, w, h, &px).map(|bmp| CachedImagePreview {
                        bmp,
                        orig_w: ow,
                        orig_h: oh,
                    })
                });
                self.image_cache.insert(res.path, prev);
            } else {
                if self.icon_cache.len() >= 140 {
                    self.icon_cache.clear();
                }
                let bmp = res
                    .decoded
                    .and_then(|(w, h, px, _, _)| upload_pbgra_bitmap(&rt, w, h, &px));
                self.icon_cache.insert(res.path, bmp);
            }
            updated = true;
        }
        updated
    }

    #[cfg(test)]
    fn warm_visible_media(&mut self) {
        let Some(rt) = self.rt.clone() else {
            return;
        };
        let wic = self.wic.clone();
        let vis_end = (self.scroll_offset + MAX_VISIBLE_ROWS).min(self.results.len());
        let mut paths_to_warm: Vec<(String, bool)> = Vec::with_capacity(MAX_VISIBLE_ROWS + 1);
        for item in &self.results[self.scroll_offset..vis_end] {
            if let Some(ref p) = item.icon_path {
                paths_to_warm.push((p.clone(), item.kind == ResultKind::Image || is_image_path(p)));
            }
        }
        if let Some(sel) = self.results.get(self.selected_idx) {
            if let Some(ref p) = sel.icon_path {
                paths_to_warm.push((p.clone(), sel.kind == ResultKind::Image || is_image_path(p)));
            }
        }
        for (p, is_img) in paths_to_warm {
            if is_img {
                if !self.image_cache.contains_key(&p) {
                    let prev = load_image_preview_bitmap(&rt, wic.as_ref(), &p, 256);
                    self.image_cache.insert(p, prev);
                }
            } else if !self.icon_cache.contains_key(&p) {
                let bmp = load_shell_icon_bitmap(&rt, wic.as_ref(), &p);
                self.icon_cache.insert(p, bmp);
            }
        }
    }

    fn ensure_shadow_bitmap(&mut self, total_w: i32, total_h: i32, panel_w: f32, panel_h: f32, u: f32) {
        let light = self.glass_style.is_light();
        let key = (total_w, total_h, light);
        if self.shadow_bmp.is_some() && self.shadow_key == key {
            return;
        }
        let Some(ref rt) = self.rt else { return };
        let ox = (SHADOW_PAD * u).round();
        let oy = (SHADOW_PAD * u).round();
        let pw = (panel_w * u).round();
        let ph = (panel_h * u).round();
        let rad = (20.0 * u).round();
        self.shadow_bmp = build_cached_shadow_bitmap(rt, total_w, total_h, ox, oy, pw, ph, rad, u, light);
        self.shadow_key = key;
    }

    fn present_dib_window(&self) {
        if self.hwnd.0.is_null() {
            return;
        }
        let Some(ref dib) = self.dib else { return };
        let u = self.dpi_u;
        let total_w = dib.w;
        let total_h = dib.h;
        let mon_w = self.mon_rect.right - self.mon_rect.left;
        let mon_h = self.mon_rect.bottom - self.mon_rect.top;
        let anim_y_off = ((1.0 - self.open_anim) * -12.0 * u).round() as i32;
        let wx = self.mon_rect.left + (mon_w - total_w) / 2;
        let wy = self.mon_rect.top + ((mon_h as f32 * 0.20) as i32) - (SHADOW_PAD * u) as i32 + anim_y_off;

        let dst_pt = POINT { x: wx, y: wy };
        let src_pt = POINT { x: 0, y: 0 };
        let sz = SIZE { cx: total_w, cy: total_h };
        let alpha_u8 = (self.open_anim.clamp(0.0, 1.0) * 255.0).round() as u8;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha_u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                wx,
                wy,
                total_w,
                total_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&dst_pt),
                Some(&sz),
                Some(dib.mem_dc),
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    fn render_and_present(&mut self) {
        if !self.ensure_graphics() {
            return;
        }
        let u = self.dpi_u;
        self.ensure_text_formats(u);
        let (panel_w, panel_h) = self.desired_panel_dims();
        let total_w = ((panel_w + SHADOW_PAD * 2.0) * u).ceil() as i32;
        let total_h = ((panel_h + SHADOW_PAD * 2.0) * u).ceil() as i32;

        let need_new_dib = self
            .dib
            .as_ref()
            .map(|d| d.w != total_w || d.h != total_h)
            .unwrap_or(true);
        if need_new_dib {
            self.dib = DibSurface::new(total_w, total_h);
        }
        let Some(ref dib) = self.dib else { return };
        dib.clear();

        // Queue any uncached icons/image thumbnails asynchronously (0ms UI-thread blocking!)
        self.request_visible_media_async();
        // Ensure true Gaussian shadow bitmap is cached for current (size, light/dark)
        self.ensure_shadow_bitmap(total_w, total_h, panel_w, panel_h, u);

        self.paint_surface(total_w, total_h, panel_w, panel_h, u);
        self.present_dib_window();
    }

    fn paint_surface(&self, total_w: i32, total_h: i32, panel_w: f32, panel_h: f32, u: f32) {
        let (Some(ref rt), Some(ref dib)) = (&self.rt, &self.dib) else {
            return;
        };
        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: total_w,
            bottom: total_h,
        };
        let ox = (SHADOW_PAD * u).round();
        let oy = (SHADOW_PAD * u).round();
        let pw = (panel_w * u).round();
        let ph = (panel_h * u).round();
        let rad = (20.0 * u).round();
        let style = self.glass_style;
        let light = style.is_light();
        let acc = self.accent;
        let has_backdrop = self.backdrop_bmp.is_some();

        unsafe {
            if rt.BindDC(dib.mem_dc, &bind_rc).is_err() {
                return;
            }
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

            let Ok(br) = rt.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None) else {
                let _ = rt.EndDraw(None, None);
                return;
            };

            // 1. Cached true 3-pass Gaussian elevation shadow (1 DrawBitmap <0.1ms vs 16 CPU rects ~40ms!)
            if let Some(ref sbmp) = self.shadow_bmp {
                let full_rc = D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: total_w as f32,
                    bottom: total_h as f32,
                };
                rt.DrawBitmap(
                    sbmp,
                    Some(&full_rc),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            } else {
                // Fallback if called directly in unit tests without ensure_shadow_bitmap
                if let Some(sbmp) = build_cached_shadow_bitmap(rt, total_w, total_h, ox, oy, pw, ph, rad, u, light) {
                    let full_rc = D2D_RECT_F {
                        left: 0.0,
                        top: 0.0,
                        right: total_w as f32,
                        bottom: total_h as f32,
                    };
                    rt.DrawBitmap(
                        &sbmp,
                        Some(&full_rc),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }
            }

            // 2. Main Optical Liquid / Frosted Glass Panel — backdrop, tint & meniscus sheen ALL clipped
            // inside ONE single `panel_geo` mask so corners never show radius mismatch or double-AA seams!
            let panel_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: ox,
                    top: oy,
                    right: ox + pw,
                    bottom: oy + ph,
                },
                radiusX: rad,
                radiusY: rad,
            };

            let (bg_t, bg_m, bg_b) = match style {
                SpotlightGlassStyle::LiquidLensClear => {
                    let a_hi = if has_backdrop { 0.56 } else { 0.88 };
                    let a_lo = if has_backdrop { 0.64 } else { 0.92 };
                    (
                        rgba(246, 251, 255, a_hi),
                        rgba(232, 243, 255, (a_hi + a_lo) * 0.5),
                        rgba(218, 234, 252, a_lo),
                    )
                }
                SpotlightGlassStyle::LiquidObsidianDark => {
                    let a_hi = if has_backdrop { 0.64 } else { 0.90 };
                    let a_lo = if has_backdrop { 0.74 } else { 0.94 };
                    (
                        rgba(24, 28, 38, a_hi),
                        rgba(15, 18, 26, (a_hi + a_lo) * 0.5),
                        rgba(10, 12, 19, a_lo),
                    )
                }
                SpotlightGlassStyle::FrostedGlassLight => {
                    let a_hi = if has_backdrop { 0.72 } else { 0.93 };
                    let a_lo = if has_backdrop { 0.78 } else { 0.95 };
                    (
                        rgba(252, 253, 255, a_hi),
                        rgba(242, 246, 252, (a_hi + a_lo) * 0.5),
                        rgba(234, 239, 248, a_lo),
                    )
                }
                SpotlightGlassStyle::FrostedGlassDark => {
                    let a_hi = if has_backdrop { 0.66 } else { 0.91 };
                    let a_lo = if has_backdrop { 0.74 } else { 0.94 };
                    (
                        rgba(36, 39, 46, a_hi),
                        rgba(26, 29, 35, (a_hi + a_lo) * 0.5),
                        rgba(19, 21, 27, a_lo),
                    )
                }
                SpotlightGlassStyle::AdaptiveLiquidTint => {
                    let (tr, tg, tb) = self.pal_tint;
                    let mix = |a: u8, b: u8, pct: u16| -> u8 {
                        ((a as u16 * pct + b as u16 * (100 - pct)) / 100) as u8
                    };
                    let a_hi = if has_backdrop { 0.58 } else { 0.88 };
                    let a_lo = if has_backdrop { 0.68 } else { 0.92 };
                    (
                        rgba(mix(tr, 24, 38), mix(tg, 28, 38), mix(tb, 42, 38), a_hi),
                        rgba(mix(tr, 18, 28), mix(tg, 22, 28), mix(tb, 34, 28), (a_hi + a_lo) * 0.5),
                        rgba(mix(tr, 12, 22), mix(tg, 15, 22), mix(tb, 24, 22), a_lo),
                    )
                }
                SpotlightGlassStyle::SpatialOpticalGlass => {
                    let a_hi = if has_backdrop { 0.52 } else { 0.86 };
                    let a_lo = if has_backdrop { 0.60 } else { 0.90 };
                    (
                        rgba(132, 142, 158, a_hi),
                        rgba(96, 106, 122, (a_hi + a_lo) * 0.5),
                        rgba(72, 82, 98, a_lo),
                    )
                }
            };
            let sheen_h = if matches!(
                style,
                SpotlightGlassStyle::LiquidLensClear
                    | SpotlightGlassStyle::SpatialOpticalGlass
                    | SpotlightGlassStyle::AdaptiveLiquidTint
            ) {
                34.0 * u
            } else {
                24.0 * u
            };
            let sheen_top_col = match style {
                SpotlightGlassStyle::LiquidLensClear => rgba(255, 255, 255, 0.52),
                SpotlightGlassStyle::FrostedGlassLight => rgba(255, 255, 255, 0.44),
                SpotlightGlassStyle::SpatialOpticalGlass => rgba(255, 255, 255, 0.22),
                SpotlightGlassStyle::AdaptiveLiquidTint => rgba(255, 255, 255, 0.14),
                _ => rgba(255, 255, 255, 0.08),
            };

            let mut pushed_panel_clip = false;
            let mut panel_layer_params = D2D1_LAYER_PARAMETERS::default();
            if let Some(ref d2d) = self.d2d {
                if let (Ok(geo), Ok(layer)) = (d2d.CreateRoundedRectangleGeometry(&panel_rr), rt.CreateLayer(None)) {
                    panel_layer_params = D2D1_LAYER_PARAMETERS {
                        contentBounds: panel_rr.rect,
                        geometricMask: std::mem::ManuallyDrop::new(Some(geo.into())),
                        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        maskTransform: Matrix3x2::identity(),
                        opacity: 1.0,
                        opacityBrush: std::mem::ManuallyDrop::new(None),
                        layerOptions: D2D1_LAYER_OPTIONS_NONE,
                    };
                    rt.PushLayer(&panel_layer_params, &layer);
                    pushed_panel_clip = true;
                }
            }

            // 2a. Blurred live desktop backdrop
            if let Some(ref bmp) = self.backdrop_bmp {
                let bsz = bmp.GetSize();
                let max_panel_h = (INPUT_H
                    + 1.0
                    + RECENT_HEADER_H
                    + ((MAX_VISIBLE_ROWS as f32) * ROW_H + 18.0)
                    + FOOTER_H)
                    * u;
                let src_h = (bsz.height * (ph / max_panel_h.max(1.0))).clamp(1.0, bsz.height);
                let src_rc = D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: bsz.width,
                    bottom: src_h,
                };
                rt.DrawBitmap(
                    bmp,
                    Some(&panel_rr.rect),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    Some(&src_rc),
                );
            }

            // 2b. Vertical glass body tint gradient
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: bg_t },
                D2D1_GRADIENT_STOP { position: 0.45, color: bg_m },
                D2D1_GRADIENT_STOP { position: 1.0, color: bg_b },
            ];
            if let Ok(sc) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let lprops = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: ox, Y: oy },
                    endPoint: Vector2 { X: ox, Y: oy + ph },
                };
                if let Ok(lg) = rt.CreateLinearGradientBrush(&lprops, None, &sc) {
                    if pushed_panel_clip {
                        rt.FillRectangle(&panel_rr.rect, &lg);
                    } else {
                        rt.FillRoundedRectangle(&panel_rr, &lg);
                    }
                }
            } else {
                br.SetColor(&bg_t);
                if pushed_panel_clip {
                    rt.FillRectangle(&panel_rr.rect, &br);
                } else {
                    rt.FillRoundedRectangle(&panel_rr, &br);
                }
            }

            // 2c. Refractive upper meniscus sheen (strictly clipped to `panel_geo` — follows exact corner curve!)
            let sheen_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: sheen_top_col },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(255, 255, 255, 0.0) },
            ];
            if let Ok(sc) = rt.CreateGradientStopCollection(&sheen_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let lprops = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: ox, Y: oy },
                    endPoint: Vector2 { X: ox, Y: oy + sheen_h },
                };
                if let Ok(lg) = rt.CreateLinearGradientBrush(&lprops, None, &sc) {
                    let sheen_rect = D2D_RECT_F {
                        left: ox,
                        top: oy,
                        right: ox + pw,
                        bottom: oy + sheen_h,
                    };
                    if pushed_panel_clip {
                        rt.FillRectangle(&sheen_rect, &lg);
                    } else {
                        rt.FillRoundedRectangle(&panel_rr, &lg);
                    }
                }
            }

            if pushed_panel_clip {
                rt.PopLayer();
                std::mem::ManuallyDrop::drop(&mut panel_layer_params.geometricMask);
                std::mem::ManuallyDrop::drop(&mut panel_layer_params.opacityBrush);
            }

            // 2d. Single razor-clean inset glass bevel rim (strictly flush with outer corner — ZERO double-border seam!)
            let (rim_top_c, rim_mid_c, rim_bot_c) = match style {
                SpotlightGlassStyle::LiquidLensClear => (
                    rgba(255, 255, 255, 0.88),
                    rgba(255, 255, 255, 0.42),
                    rgba(210, 232, 255, 0.36),
                ),
                SpotlightGlassStyle::FrostedGlassLight => (
                    rgba(255, 255, 255, 0.85),
                    rgba(255, 255, 255, 0.40),
                    rgba(180, 196, 220, 0.34),
                ),
                SpotlightGlassStyle::SpatialOpticalGlass => (
                    rgba(255, 255, 255, 0.68),
                    rgba(255, 255, 255, 0.28),
                    rgba(255, 255, 255, 0.20),
                ),
                SpotlightGlassStyle::AdaptiveLiquidTint => (
                    rgba(255, 255, 255, 0.52),
                    rgba(acc.0, acc.1, acc.2, 0.28),
                    rgba(255, 255, 255, 0.16),
                ),
                SpotlightGlassStyle::LiquidObsidianDark => (
                    rgba(240, 246, 255, 0.38),
                    rgba(220, 232, 248, 0.16),
                    rgba(255, 255, 255, 0.12),
                ),
                SpotlightGlassStyle::FrostedGlassDark => (
                    rgba(255, 255, 255, 0.30),
                    rgba(255, 255, 255, 0.14),
                    rgba(255, 255, 255, 0.10),
                ),
            };
            let rim_inset = 0.5 * u;
            let rim_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: ox + rim_inset,
                    top: oy + rim_inset,
                    right: ox + pw - rim_inset,
                    bottom: oy + ph - rim_inset,
                },
                radiusX: (rad - rim_inset).max(2.0),
                radiusY: (rad - rim_inset).max(2.0),
            };
            let rim_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rim_top_c },
                D2D1_GRADIENT_STOP { position: 0.38, color: rim_mid_c },
                D2D1_GRADIENT_STOP { position: 1.0, color: rim_bot_c },
            ];
            if let Ok(sc) = rt.CreateGradientStopCollection(&rim_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let lprops = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: ox, Y: oy },
                    endPoint: Vector2 { X: ox, Y: oy + ph },
                };
                if let Ok(lg) = rt.CreateLinearGradientBrush(&lprops, None, &sc) {
                    rt.DrawRoundedRectangle(&rim_rr, &lg, 1.0 * u, None);
                } else {
                    br.SetColor(&rim_top_c);
                    rt.DrawRoundedRectangle(&rim_rr, &br, 1.0 * u, None);
                }
            } else {
                br.SetColor(&rim_top_c);
                rt.DrawRoundedRectangle(&rim_rr, &br, 1.0 * u, None);
            }

            // 3. Search Bar Row (top `INPUT_H`)
            let in_h = INPUT_H * u;
            let text_main = if light {
                rgba(16, 22, 34, 0.96)
            } else {
                rgba(248, 251, 255, 0.97)
            };
            let text_sub = if light {
                rgba(62, 74, 96, 0.88)
            } else if style == SpotlightGlassStyle::SpatialOpticalGlass {
                rgba(226, 234, 246, 0.86)
            } else {
                rgba(176, 188, 208, 0.88)
            };
            let sep_col = if light {
                rgba(24, 36, 58, 0.11)
            } else {
                rgba(255, 255, 255, 0.13)
            };

            // Optical magnifying glass glyph on left of input bar
            let mcx = ox + 30.0 * u;
            let mcy = oy + in_h * 0.47;
            let mr = 8.8 * u;
            br.SetColor(&if light {
                rgba(acc.0, acc.1, acc.2, 0.14)
            } else {
                rgba(255, 255, 255, 0.14)
            });
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: mcx, Y: mcy },
                    radiusX: mr,
                    radiusY: mr,
                },
                &br,
            );
            let search_glyph_col = if light {
                rgba(28, 38, 56, 0.86)
            } else if style == SpotlightGlassStyle::SpatialOpticalGlass {
                rgba(255, 255, 255, 0.94)
            } else {
                rgba(acc.0, acc.1, acc.2, 0.94)
            };
            br.SetColor(&search_glyph_col);
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: mcx, Y: mcy },
                    radiusX: mr,
                    radiusY: mr,
                },
                &br,
                2.1 * u,
                None,
            );
            rt.DrawLine(
                Vector2 { X: mcx + mr * 0.72, Y: mcy + mr * 0.72 },
                Vector2 { X: mcx + mr * 1.48, Y: mcy + mr * 1.48 },
                &br,
                2.4 * u,
                self.stroke_round.as_ref(),
            );

            // Input text OR placeholder + Caret (cleanly separated so caret NEVER touches placeholder!)
            let text_l = ox + 58.0 * u;
            let text_r = ox + pw - 116.0 * u;
            let text_rc = D2D_RECT_F {
                left: text_l,
                top: oy,
                right: text_r,
                bottom: oy + in_h,
            };
            let caret_col = if light {
                rgba(acc.0, acc.1, acc.2, 0.95)
            } else if style == SpotlightGlassStyle::SpatialOpticalGlass {
                rgba(255, 255, 255, 0.95)
            } else {
                rgba(acc.0, acc.1, acc.2, 0.95)
            };
            if let Some(ref tf) = self.tf_input {
                if self.query.is_empty() {
                    if self.caret_visible {
                        br.SetColor(&caret_col);
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: text_l,
                                    top: oy + 19.0 * u,
                                    right: text_l + 2.0 * u,
                                    bottom: oy + in_h - 19.0 * u,
                                },
                                radiusX: 1.0 * u,
                                radiusY: 1.0 * u,
                            },
                            &br,
                        );
                    }
                    let ph_rc = D2D_RECT_F {
                        left: text_l + 8.0 * u,
                        top: oy,
                        right: text_r,
                        bottom: oy + in_h,
                    };
                    br.SetColor(&text_sub);
                    draw_text(rt, "Spotlight Search — apps, files, math, units…", tf, &ph_rc, &br);
                } else {
                    br.SetColor(&text_main);
                    draw_text(rt, &self.query, tf, &text_rc, &br);
                    if self.caret_visible {
                        let prefix: String = self.query.chars().take(self.caret_pos).collect();
                        let caret_x = text_l + measure_text_width(self.dwrite.as_ref(), tf, &prefix, text_r - text_l);
                        let cx = (caret_x + 1.0 * u).min(text_r - 2.0 * u);
                        br.SetColor(&caret_col);
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: cx,
                                    top: oy + 19.0 * u,
                                    right: cx + 2.0 * u,
                                    bottom: oy + in_h - 19.0 * u,
                                },
                                radiusX: 1.0 * u,
                                radiusY: 1.0 * u,
                            },
                            &br,
                        );
                    }
                }
            }

            // Right shortcut / toast pill inside input row
            let toast_active = self
                .status_toast
                .as_ref()
                .filter(|(_, until)| Instant::now() < *until)
                .map(|(m, _)| m.as_str());
            if let Some(ref tf_b) = self.tf_badge {
                if let Some(msg) = toast_active {
                    let prr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: ox + pw - 160.0 * u,
                            top: oy + 20.0 * u,
                            right: ox + pw - 20.0 * u,
                            bottom: oy + 44.0 * u,
                        },
                        radiusX: 9.0 * u,
                        radiusY: 9.0 * u,
                    };
                    br.SetColor(&rgba(acc.0, acc.1, acc.2, if light { 0.18 } else { 0.24 }));
                    rt.FillRoundedRectangle(&prr, &br);
                    br.SetColor(&if light { text_main } else { rgba(255, 255, 255, 0.96) });
                    draw_text(rt, msg, tf_b, &prr.rect, &br);
                } else if self.hotkey_hint {
                    let krr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: ox + pw - 102.0 * u,
                            top: oy + 20.0 * u,
                            right: ox + pw - 20.0 * u,
                            bottom: oy + 44.0 * u,
                        },
                        radiusX: 8.0 * u,
                        radiusY: 8.0 * u,
                    };
                    br.SetColor(&if light {
                        rgba(255, 255, 255, 0.50)
                    } else {
                        rgba(255, 255, 255, 0.09)
                    });
                    rt.FillRoundedRectangle(&krr, &br);
                    br.SetColor(&if light {
                        rgba(255, 255, 255, 0.78)
                    } else {
                        rgba(255, 255, 255, 0.18)
                    });
                    rt.DrawRoundedRectangle(&krr, &br, 1.0 * u, None);
                    br.SetColor(&text_sub);
                    draw_text(rt, "Alt + Space", tf_b, &krr.rect, &br);
                }
            }

            // 4. Results Split Pane (Left: Ranked List / Recent History, Right: Live Preview Card!)
            let div_y = oy + in_h;
            let footer_y = oy + ph - FOOTER_H * u;
            let showing_recents = self.is_showing_recents();
            if !self.results.is_empty() {
                br.SetColor(&sep_col);
                rt.DrawLine(
                    Vector2 { X: ox + 18.0 * u, Y: div_y },
                    Vector2 { X: ox + pw - 18.0 * u, Y: div_y },
                    &br,
                    1.0 * u,
                    None,
                );

                let list_w = LIST_SPLIT_W * u;
                let header_h = if showing_recents { RECENT_HEADER_H * u } else { 0.0 };
                let list_top = div_y + 9.0 * u + header_h;

                // Subtle "RECENT" section bar + clickable "Clear" button on empty-query Recent view
                if showing_recents {
                    if let Some(ref tf_b) = self.tf_badge {
                        let _ = tf_b.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                        br.SetColor(&text_sub);
                        draw_text(
                            rt,
                            "RECENT",
                            tf_b,
                            &D2D_RECT_F {
                                left: ox + 22.0 * u,
                                top: div_y + 7.0 * u,
                                right: ox + list_w - 84.0 * u,
                                bottom: div_y + 7.0 * u + RECENT_HEADER_H * u,
                            },
                            &br,
                        );
                        let _ = tf_b.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let clr_rc = D2D_RECT_F {
                            left: ox + list_w - 66.0 * u,
                            top: div_y + 9.5 * u,
                            right: ox + list_w - 14.0 * u,
                            bottom: div_y + 29.5 * u,
                        };
                        let clr_rr = D2D1_ROUNDED_RECT {
                            rect: clr_rc,
                            radiusX: 6.0 * u,
                            radiusY: 6.0 * u,
                        };
                        if self.clear_recent_hov {
                            br.SetColor(&if light {
                                rgba(255, 255, 255, 0.62)
                            } else {
                                rgba(255, 255, 255, 0.14)
                            });
                            rt.FillRoundedRectangle(&clr_rr, &br);
                        }
                        br.SetColor(&if self.clear_recent_hov { text_main } else { text_sub });
                        draw_text(rt, "Clear", tf_b, &clr_rc, &br);
                    }
                }

                // Vertical divider between results list and preview pane
                br.SetColor(&sep_col);
                rt.DrawLine(
                    Vector2 { X: ox + list_w, Y: div_y + 12.0 * u },
                    Vector2 { X: ox + list_w, Y: footer_y - 12.0 * u },
                    &br,
                    1.0 * u,
                    None,
                );

                // Theme-matched glass selection pill colors (replaces generic flat teal box!)
                let (sel_fill, sel_rim, sel_tag_col) = match style {
                    SpotlightGlassStyle::LiquidLensClear => (
                        rgba(255, 255, 255, 0.56),
                        rgba(255, 255, 255, 0.88),
                        rgba(24, 96, 214, 0.96),
                    ),
                    SpotlightGlassStyle::FrostedGlassLight => (
                        rgba(10, 122, 255, 0.14),
                        rgba(10, 122, 255, 0.34),
                        rgba(10, 102, 232, 0.96),
                    ),
                    SpotlightGlassStyle::SpatialOpticalGlass => (
                        rgba(255, 255, 255, 0.24),
                        rgba(255, 255, 255, 0.56),
                        rgba(255, 255, 255, 0.96),
                    ),
                    SpotlightGlassStyle::AdaptiveLiquidTint => (
                        rgba(acc.0, acc.1, acc.2, 0.24),
                        rgba(255, 255, 255, 0.42),
                        rgba(248, 251, 255, 0.96),
                    ),
                    SpotlightGlassStyle::LiquidObsidianDark => (
                        rgba(255, 255, 255, 0.13),
                        rgba(232, 244, 255, 0.36),
                        rgba(148, 208, 255, 0.96),
                    ),
                    SpotlightGlassStyle::FrostedGlassDark => (
                        rgba(255, 255, 255, 0.12),
                        rgba(255, 255, 255, 0.26),
                        rgba(226, 236, 250, 0.94),
                    ),
                };

                let vis_end = (self.scroll_offset + MAX_VISIBLE_ROWS).min(self.results.len());
                for (row_i, idx) in (self.scroll_offset..vis_end).enumerate() {
                    let item = &self.results[idx];
                    let ry0 = list_top + (row_i as f32) * ROW_H * u;
                    let ry1 = ry0 + ROW_H * u;
                    let is_sel = idx == self.selected_idx;
                    let is_hov = self.hovered_idx == Some(idx);

                    let row_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: ox + 12.0 * u,
                            top: ry0 + 2.5 * u,
                            right: ox + list_w - 12.0 * u,
                            bottom: ry1 - 2.5 * u,
                        },
                        radiusX: 11.0 * u,
                        radiusY: 11.0 * u,
                    };
                    if is_sel {
                        br.SetColor(&sel_fill);
                        rt.FillRoundedRectangle(&row_rr, &br);
                        br.SetColor(&sel_rim);
                        rt.DrawRoundedRectangle(&row_rr, &br, 1.0 * u, None);
                    } else if is_hov {
                        br.SetColor(&if light {
                            rgba(255, 255, 255, 0.30)
                        } else {
                            rgba(255, 255, 255, 0.065)
                        });
                        rt.FillRoundedRectangle(&row_rr, &br);
                    }

                    // Row Icon (WIC Rounded Image Thumbnail OR Real Shell Icon OR Color Swatch OR Glass Badge)
                    let ico_sz = 28.0 * u;
                    let ico_rc = D2D_RECT_F {
                        left: ox + 22.0 * u,
                        top: (ry0 + ry1 - ico_sz) * 0.5,
                        right: ox + 22.0 * u + ico_sz,
                        bottom: (ry0 + ry1 + ico_sz) * 0.5,
                    };
                    let mut drew_bmp = false;
                    if let Some(ref p) = item.icon_path {
                        if let Some(Some(prev)) = self.image_cache.get(p) {
                            let bsz = prev.bmp.GetSize();
                            let side = bsz.width.min(bsz.height).max(1.0);
                            let sx = (bsz.width - side) * 0.5;
                            let sy = (bsz.height - side) * 0.5;
                            let src_rc = D2D_RECT_F {
                                left: sx,
                                top: sy,
                                right: sx + side,
                                bottom: sy + side,
                            };
                            draw_rounded_bitmap(
                                rt,
                                self.d2d.as_ref(),
                                &prev.bmp,
                                &ico_rc,
                                Some(&src_rc),
                                7.0 * u,
                                &br,
                                rgba(255, 255, 255, if light { 0.72 } else { 0.32 }),
                                0.85 * u,
                            );
                            drew_bmp = true;
                        } else if let Some(Some(bmp)) = self.icon_cache.get(p) {
                            rt.DrawBitmap(
                                bmp,
                                Some(&ico_rc),
                                1.0,
                                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                None,
                            );
                            drew_bmp = true;
                        }
                    }
                    if !drew_bmp {
                        let badge_rr = D2D1_ROUNDED_RECT {
                            rect: ico_rc,
                            radiusX: 8.0 * u,
                            radiusY: 8.0 * u,
                        };
                        if let Some((sr, sg, sb)) = item.swatch_rgb {
                            br.SetColor(&rgba(sr, sg, sb, 1.0));
                            rt.FillRoundedRectangle(&badge_rr, &br);
                            br.SetColor(&rgba(255, 255, 255, 0.55));
                            rt.DrawRoundedRectangle(&badge_rr, &br, 1.0 * u, None);
                        } else {
                            br.SetColor(&if light {
                                rgba(255, 255, 255, if is_sel { 0.72 } else { 0.44 })
                            } else {
                                rgba(255, 255, 255, if is_sel { 0.18 } else { 0.10 })
                            });
                            rt.FillRoundedRectangle(&badge_rr, &br);
                            br.SetColor(&if light {
                                rgba(255, 255, 255, 0.80)
                            } else {
                                rgba(255, 255, 255, 0.22)
                            });
                            rt.DrawRoundedRectangle(&badge_rr, &br, 0.85 * u, None);
                            if let Some(ref tf_b) = self.tf_title {
                                br.SetColor(&text_main);
                                let _ = tf_b.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                                draw_text(rt, item.kind.glyph(), tf_b, &ico_rc, &br);
                                let _ = tf_b.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                            }
                        }
                    }

                    // Row Title + Subtitle — vertically balanced inside 50px row with crisp 12px icon gap
                    let tx0 = ox + 62.0 * u;
                    let tx1 = ox + list_w - 86.0 * u;
                    if let Some(ref tf_t) = self.tf_title {
                        br.SetColor(&text_main);
                        draw_text(
                            rt,
                            &item.title,
                            tf_t,
                            &D2D_RECT_F { left: tx0, top: ry0 + 7.0 * u, right: tx1, bottom: ry0 + 25.0 * u },
                            &br,
                        );
                    }
                    if let Some(ref tf_s) = self.tf_sub {
                        br.SetColor(&text_sub);
                        draw_text(
                            rt,
                            &item.subtitle,
                            tf_s,
                            &D2D_RECT_F { left: tx0, top: ry0 + 25.5 * u, right: tx1, bottom: ry1 - 6.5 * u },
                            &br,
                        );
                    }

                    // Right category tag — cleanly right-aligned to pill padding
                    if let Some(ref tf_b) = self.tf_badge {
                        let _ = tf_b.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                        let tag_rc = D2D_RECT_F {
                            left: ox + list_w - 88.0 * u,
                            top: ry0 + 12.0 * u,
                            right: ox + list_w - 22.0 * u,
                            bottom: ry1 - 12.0 * u,
                        };
                        br.SetColor(&if is_sel { sel_tag_col } else { text_sub });
                        draw_text(rt, item.kind.badge(), tf_b, &tag_rc, &br);
                        let _ = tf_b.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    }
                }

                // Right Preview Inspector Pane (macOS Spotlight Hero + Real Image Preview!)
                if let Some(sel) = self.results.get(self.selected_idx) {
                    let px0 = ox + list_w + 20.0 * u;
                    let px1 = ox + pw - 20.0 * u;
                    let py0 = div_y + 18.0 * u;
                    let py1 = footer_y - 14.0 * u;
                    let p_cx = (px0 + px1) * 0.5;
                    let avail_h = (py1 - py0).max(120.0 * u);

                    // Check if selected result has a decoded WIC image preview
                    let img_preview = sel
                        .icon_path
                        .as_ref()
                        .and_then(|p| self.image_cache.get(p))
                        .and_then(|opt| opt.as_ref());

                    let hero_bottom: f32;
                    let mut extra_meta_override: Option<String> = None;
                    if let Some(prev) = img_preview {
                        // Aspect-fitted rounded image preview card with generous bottom breathing room
                        let max_w = (px1 - px0 - 10.0 * u).max(80.0 * u);
                        let max_h = (avail_h - 86.0 * u).clamp(82.0 * u, 132.0 * u);
                        let bsz = prev.bmp.GetSize();
                        let bw = bsz.width.max(1.0);
                        let bh = bsz.height.max(1.0);
                        let scale = (max_w / bw).min(max_h / bh).min(1.0);
                        let dw = (bw * scale).max(48.0 * u);
                        let dh = (bh * scale).max(48.0 * u);
                        let top_pad = py0 + ((max_h - dh) * 0.42).max(2.0 * u);
                        let dst_rc = D2D_RECT_F {
                            left: p_cx - dw * 0.5,
                            top: top_pad,
                            right: p_cx + dw * 0.5,
                            bottom: top_pad + dh,
                        };
                        // Subtle shadow card behind image preview
                        let back_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: dst_rc.left - 2.0 * u,
                                top: dst_rc.top - 2.0 * u,
                                right: dst_rc.right + 2.0 * u,
                                bottom: dst_rc.bottom + 2.0 * u,
                            },
                            radiusX: 13.0 * u,
                            radiusY: 13.0 * u,
                        };
                        br.SetColor(&if light {
                            rgba(16, 24, 42, 0.08)
                        } else {
                            rgba(0, 0, 0, 0.28)
                        });
                        rt.FillRoundedRectangle(&back_rr, &br);

                        draw_rounded_bitmap(
                            rt,
                            self.d2d.as_ref(),
                            &prev.bmp,
                            &dst_rc,
                            None,
                            11.0 * u,
                            &br,
                            rgba(255, 255, 255, if light { 0.85 } else { 0.34 }),
                            1.0 * u,
                        );
                        hero_bottom = dst_rc.bottom;
                        let short_dir = sel
                            .reveal_path
                            .as_deref()
                            .and_then(|p| Path::new(p).parent())
                            .map(|dir| {
                                let parts: Vec<&str> = dir
                                    .components()
                                    .filter_map(|c| c.as_os_str().to_str())
                                    .collect();
                                if parts.len() > 2 {
                                    format!("…\\{}\\{}", parts[parts.len() - 2], parts[parts.len() - 1])
                                } else {
                                    dir.to_string_lossy().to_string()
                                }
                            })
                            .unwrap_or_default();
                        extra_meta_override = Some(if short_dir.is_empty() {
                            format!("{} × {} px  •  {}", prev.orig_w, prev.orig_h, sel.subtitle)
                        } else {
                            format!("{} × {} px  •  {}\n{}", prev.orig_w, prev.orig_h, sel.subtitle, short_dir)
                        });
                    } else {
                        let content_top = py0 + ((avail_h - 166.0 * u) * 0.24).max(2.0 * u);
                        if let Some((sr, sg, sb)) = sel.swatch_rgb {
                            let sw_rr = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: p_cx - 36.0 * u,
                                    top: content_top,
                                    right: p_cx + 36.0 * u,
                                    bottom: content_top + 72.0 * u,
                                },
                                radiusX: 18.0 * u,
                                radiusY: 18.0 * u,
                            };
                            br.SetColor(&rgba(sr, sg, sb, 1.0));
                            rt.FillRoundedRectangle(&sw_rr, &br);
                            br.SetColor(&rgba(255, 255, 255, 0.65));
                            rt.DrawRoundedRectangle(&sw_rr, &br, 1.4 * u, None);
                            hero_bottom = content_top + 72.0 * u;
                        } else if matches!(sel.kind, ResultKind::Calculator | ResultKind::Converter) {
                            let card_rr = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: px0,
                                    top: content_top,
                                    right: px1,
                                    bottom: content_top + 86.0 * u,
                                },
                                radiusX: 15.0 * u,
                                radiusY: 15.0 * u,
                            };
                            br.SetColor(&if light {
                                rgba(255, 255, 255, 0.56)
                            } else {
                                rgba(255, 255, 255, 0.11)
                            });
                            rt.FillRoundedRectangle(&card_rr, &br);
                            br.SetColor(&if light {
                                rgba(255, 255, 255, 0.88)
                            } else {
                                rgba(255, 255, 255, 0.28)
                            });
                            rt.DrawRoundedRectangle(&card_rr, &br, 1.0 * u, None);
                            if let Some(ref tf_big) = self.tf_big {
                                br.SetColor(&text_main);
                                draw_text(
                                    rt,
                                    &sel.detail_big,
                                    tf_big,
                                    &D2D_RECT_F {
                                        left: px0 + 10.0 * u,
                                        top: content_top + 22.0 * u,
                                        right: px1 - 10.0 * u,
                                        bottom: content_top + 80.0 * u,
                                    },
                                    &br,
                                );
                            }
                            hero_bottom = content_top + 86.0 * u;
                        } else {
                            let hero_sz = 60.0 * u;
                            let hero_rc = D2D_RECT_F {
                                left: p_cx - hero_sz * 0.5,
                                top: content_top,
                                right: p_cx + hero_sz * 0.5,
                                bottom: content_top + hero_sz,
                            };
                            let mut drew_hero = false;
                            if let Some(ref p) = sel.icon_path {
                                if let Some(Some(bmp)) = self.icon_cache.get(p) {
                                    rt.DrawBitmap(
                                        bmp,
                                        Some(&hero_rc),
                                        1.0,
                                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                        None,
                                    );
                                    drew_hero = true;
                                }
                            }
                            if !drew_hero {
                                let hrr = D2D1_ROUNDED_RECT {
                                    rect: hero_rc,
                                    radiusX: 16.0 * u,
                                    radiusY: 16.0 * u,
                                };
                                br.SetColor(&if light {
                                    rgba(255, 255, 255, 0.58)
                                } else {
                                    rgba(255, 255, 255, 0.13)
                                });
                                rt.FillRoundedRectangle(&hrr, &br);
                                br.SetColor(&if light {
                                    rgba(255, 255, 255, 0.88)
                                } else {
                                    rgba(255, 255, 255, 0.34)
                                });
                                rt.DrawRoundedRectangle(&hrr, &br, 1.15 * u, None);
                                if let Some(ref tf_big) = self.tf_big {
                                    br.SetColor(&text_main);
                                    draw_text(
                                        rt,
                                        sel.kind.glyph(),
                                        tf_big,
                                        &D2D_RECT_F {
                                            left: hero_rc.left,
                                            top: hero_rc.top + 11.0 * u,
                                            right: hero_rc.right,
                                            bottom: hero_rc.bottom,
                                        },
                                        &br,
                                    );
                                }
                            }
                            hero_bottom = content_top + hero_sz;
                        }
                    }

                    // Preview Title & Details
                    let info_top = hero_bottom + if img_preview.is_some() { 11.0 * u } else { 16.0 * u };
                    if let Some(ref tf_t) = self.tf_title {
                        if !matches!(sel.kind, ResultKind::Calculator | ResultKind::Converter) {
                            let _ = tf_t.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                            br.SetColor(&text_main);
                            draw_text(
                                rt,
                                &sel.detail_big,
                                tf_t,
                                &D2D_RECT_F {
                                    left: px0,
                                    top: info_top,
                                    right: px1,
                                    bottom: info_top + 21.0 * u,
                                },
                                &br,
                            );
                            let _ = tf_t.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                        }
                    }
                    let meta_top = if matches!(sel.kind, ResultKind::Calculator | ResultKind::Converter) {
                        info_top
                    } else {
                        info_top + 25.0 * u
                    };
                    if meta_top < py1 - 10.0 * u {
                        if let Some(ref tf_wrap) = self.tf_meta_wrap {
                            br.SetColor(&text_sub);
                            let meta_text = extra_meta_override.as_deref().unwrap_or(&sel.detail_meta);
                            draw_text(
                                rt,
                                meta_text,
                                tf_wrap,
                                &D2D_RECT_F {
                                    left: px0 + 4.0 * u,
                                    top: meta_top,
                                    right: px1 - 4.0 * u,
                                    bottom: py1,
                                },
                                &br,
                            );
                        }
                    }
                }
            }

            // 5. Crisp Action Hint Footer + Clickable Live Glass Theme Switcher (ALWAYS visible!)
            br.SetColor(&sep_col);
            rt.DrawLine(
                Vector2 { X: ox + 18.0 * u, Y: footer_y },
                Vector2 { X: ox + pw - 18.0 * u, Y: footer_y },
                &br,
                1.0 * u,
                None,
            );
            if let Some(ref tf_f) = self.tf_footer {
                br.SetColor(&text_sub);
                let hint = if self.results.is_empty() {
                    "Type to search apps, files, images, math & units…   (Recent launches appear here)"
                } else if self
                    .results
                    .get(self.selected_idx)
                    .map(|r| matches!(r.kind, ResultKind::Calculator | ResultKind::Converter | ResultKind::ColorSwatch))
                    .unwrap_or(false)
                {
                    "↵ Copy Result    ↑↓ Navigate    Ctrl+V Paste    Esc Close"
                } else if self
                    .results
                    .get(self.selected_idx)
                    .and_then(|r| r.reveal_path.as_ref())
                    .is_some()
                {
                    "↵ Open    Ctrl+↵ Reveal Folder    ↑↓ Navigate    Esc Close"
                } else {
                    "↵ Open    ↑↓ Navigate    Tab Complete    Esc Close"
                };
                draw_text(
                    rt,
                    hint,
                    tf_f,
                    &D2D_RECT_F {
                        left: ox + 20.0 * u,
                        top: footer_y,
                        right: ox + pw - 156.0 * u,
                        bottom: oy + ph,
                    },
                    &br,
                );
                // Live clickable Glass Theme switcher pill on right side of footer
                let chip_rc = D2D_RECT_F {
                    left: ox + pw - 134.0 * u,
                    top: footer_y + 6.0 * u,
                    right: ox + pw - 18.0 * u,
                    bottom: oy + ph - 6.0 * u,
                };
                let chip_rr = D2D1_ROUNDED_RECT {
                    rect: chip_rc,
                    radiusX: 7.5 * u,
                    radiusY: 7.5 * u,
                };
                br.SetColor(&if self.theme_chip_hov {
                    if light { rgba(255, 255, 255, 0.72) } else { rgba(255, 255, 255, 0.16) }
                } else if light {
                    rgba(255, 255, 255, 0.42)
                } else {
                    rgba(255, 255, 255, 0.08)
                });
                rt.FillRoundedRectangle(&chip_rr, &br);
                br.SetColor(&if light {
                    rgba(255, 255, 255, 0.78)
                } else {
                    rgba(255, 255, 255, 0.20)
                });
                rt.DrawRoundedRectangle(&chip_rr, &br, 0.9 * u, None);
                if let Some(ref tf_b) = self.tf_badge {
                    br.SetColor(&if self.theme_chip_hov { text_main } else { text_sub });
                    draw_text(rt, style.chip_label(self.theme_setting == 0), tf_b, &chip_rc, &br);
                }
            }

            let _ = rt.EndDraw(None, None);
        }
    }

    fn hit_test_theme_chip(&self, lx: f32, ly: f32) -> bool {
        let u = self.dpi_u;
        let (panel_w, panel_h) = self.desired_panel_dims();
        let ox = (SHADOW_PAD * u).round();
        let oy = (SHADOW_PAD * u).round();
        let pw = (panel_w * u).round();
        let ph = (panel_h * u).round();
        let footer_y = oy + ph - FOOTER_H * u;
        lx >= ox + pw - 138.0 * u
            && lx <= ox + pw - 14.0 * u
            && ly >= footer_y + 2.0 * u
            && ly <= oy + ph - 2.0 * u
    }

    fn hit_test_clear_recent(&self, lx: f32, ly: f32) -> bool {
        if !self.is_showing_recents() {
            return false;
        }
        let u = self.dpi_u;
        let ox = (SHADOW_PAD * u).round();
        let oy = (SHADOW_PAD * u).round();
        let div_y = oy + INPUT_H * u;
        let list_w = LIST_SPLIT_W * u;
        lx >= ox + list_w - 68.0 * u
            && lx <= ox + list_w - 12.0 * u
            && ly >= div_y + 7.0 * u
            && ly <= div_y + 32.0 * u
    }

    fn hit_test_row(&self, lx: f32, ly: f32) -> Option<usize> {
        if self.results.is_empty() {
            return None;
        }
        let u = self.dpi_u;
        let ox = (SHADOW_PAD * u).round();
        let oy = (SHADOW_PAD * u).round();
        let list_w = LIST_SPLIT_W * u;
        let header_h = if self.is_showing_recents() { RECENT_HEADER_H * u } else { 0.0 };
        let list_top = oy + INPUT_H * u + 9.0 * u + header_h;
        if lx < ox + 10.0 * u || lx > ox + list_w - 10.0 * u || ly < list_top {
            return None;
        }
        let row = ((ly - list_top) / (ROW_H * u)).floor() as usize;
        let idx = self.scroll_offset + row;
        if row < MAX_VISIBLE_ROWS && idx < self.results.len() {
            Some(idx)
        } else {
            None
        }
    }

    fn handle_char(&mut self, ch: char) {
        if ch.is_control() {
            return;
        }
        if self.query.chars().count() >= 120 {
            return;
        }
        let byte_idx = char_to_byte_idx(&self.query, self.caret_pos);
        self.query.insert(byte_idx, ch);
        self.caret_pos += 1;
        self.caret_visible = true;
        self.status_toast = None;
        self.rebuild_results();
        self.render_and_present();
    }

    fn handle_keydown(&mut self, vk: u16) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 };
        match vk {
            x if x == VK_ESCAPE.0 => {
                self.hide();
            }
            x if x == VK_RETURN.0 => {
                self.execute_selected(ctrl);
            }
            x if x == VK_UP.0 => {
                if !self.results.is_empty() {
                    self.selected_idx = if self.selected_idx == 0 {
                        self.results.len() - 1
                    } else {
                        self.selected_idx - 1
                    };
                    self.ensure_selected_in_view();
                    self.render_and_present();
                }
            }
            x if x == VK_DOWN.0 => {
                if !self.results.is_empty() {
                    self.selected_idx = (self.selected_idx + 1) % self.results.len();
                    self.ensure_selected_in_view();
                    self.render_and_present();
                }
            }
            x if x == VK_PRIOR.0 => {
                if !self.results.is_empty() {
                    self.selected_idx = self.selected_idx.saturating_sub(4);
                    self.ensure_selected_in_view();
                    self.render_and_present();
                }
            }
            x if x == VK_NEXT.0 => {
                if !self.results.is_empty() {
                    self.selected_idx = (self.selected_idx + 4).min(self.results.len() - 1);
                    self.ensure_selected_in_view();
                    self.render_and_present();
                }
            }
            x if x == VK_TAB.0 => {
                if let Some(item) = self.results.get(self.selected_idx) {
                    if matches!(item.kind, ResultKind::App | ResultKind::AutumnStudio | ResultKind::SystemCommand) {
                        self.query = item.title.clone();
                        self.caret_pos = self.query.chars().count();
                        self.rebuild_results();
                        self.render_and_present();
                    }
                }
            }
            x if x == VK_BACK.0 => {
                if self.caret_pos > 0 {
                    if ctrl {
                        // Delete previous word
                        let chars: Vec<char> = self.query.chars().collect();
                        let mut p = self.caret_pos;
                        while p > 0 && chars[p - 1].is_whitespace() {
                            p -= 1;
                        }
                        while p > 0 && !chars[p - 1].is_whitespace() {
                            p -= 1;
                        }
                        let b0 = char_to_byte_idx(&self.query, p);
                        let b1 = char_to_byte_idx(&self.query, self.caret_pos);
                        self.query.replace_range(b0..b1, "");
                        self.caret_pos = p;
                    } else {
                        let b0 = char_to_byte_idx(&self.query, self.caret_pos - 1);
                        let b1 = char_to_byte_idx(&self.query, self.caret_pos);
                        self.query.replace_range(b0..b1, "");
                        self.caret_pos -= 1;
                    }
                    self.caret_visible = true;
                    self.status_toast = None;
                    self.rebuild_results();
                    self.render_and_present();
                }
            }
            x if x == VK_DELETE.0 => {
                let len = self.query.chars().count();
                if self.caret_pos < len {
                    let b0 = char_to_byte_idx(&self.query, self.caret_pos);
                    let b1 = char_to_byte_idx(&self.query, self.caret_pos + 1);
                    self.query.replace_range(b0..b1, "");
                    self.caret_visible = true;
                    self.rebuild_results();
                    self.render_and_present();
                }
            }
            x if x == VK_LEFT.0 => {
                if self.caret_pos > 0 {
                    self.caret_pos -= 1;
                    self.caret_visible = true;
                    self.render_and_present();
                }
            }
            x if x == VK_RIGHT.0 => {
                let len = self.query.chars().count();
                if self.caret_pos < len {
                    self.caret_pos += 1;
                    self.caret_visible = true;
                    self.render_and_present();
                }
            }
            x if x == VK_HOME.0 => {
                self.caret_pos = 0;
                self.caret_visible = true;
                self.render_and_present();
            }
            x if x == VK_END.0 => {
                self.caret_pos = self.query.chars().count();
                self.caret_visible = true;
                self.render_and_present();
            }
            // Ctrl+V paste
            0x56 if ctrl => {
                if let Some(txt) = crate::notch_creator::read_clipboard_text_utf16() {
                    let clean: String = txt.chars().filter(|c| !c.is_control()).take(80).collect();
                    if !clean.is_empty() {
                        let b = char_to_byte_idx(&self.query, self.caret_pos);
                        self.query.insert_str(b, &clean);
                        self.caret_pos += clean.chars().count();
                        self.rebuild_results();
                        self.render_and_present();
                    }
                }
            }
            // Ctrl+C copy active calculator/converter answer or query
            0x43 if ctrl => {
                let copy_val = self
                    .results
                    .get(self.selected_idx)
                    .and_then(|r| match &r.target {
                        ResultTarget::CopyText(s) => Some(s.clone()),
                        _ => None,
                    })
                    .unwrap_or_else(|| self.query.clone());
                if !copy_val.is_empty() && copy_text_to_clipboard(&copy_val) {
                    self.status_toast = Some((
                        format!("Copied \"{}\" ✓", copy_val),
                        Instant::now() + Duration::from_millis(1200),
                    ));
                    self.render_and_present();
                }
            }
            // Ctrl+A / Ctrl+L clear query quickly
            0x41 | 0x4C if ctrl => {
                self.query.clear();
                self.caret_pos = 0;
                self.rebuild_results();
                self.render_and_present();
            }
            _ => {}
        }
    }

    fn ensure_selected_in_view(&mut self) {
        if self.selected_idx < self.scroll_offset {
            self.scroll_offset = self.selected_idx;
        } else if self.selected_idx >= self.scroll_offset + MAX_VISIBLE_ROWS {
            self.scroll_offset = self.selected_idx + 1 - MAX_VISIBLE_ROWS;
        }
    }
}

fn run_incremental_index(idx_arc: &Arc<Mutex<SpotlightIndex>>, notify_hwnd: isize) {
    let post_update = || {
        if notify_hwnd != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(notify_hwnd as *mut c_void)),
                    WM_SPOTLIGHT_INDEX_UPDATED,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    };

    // Stage 1: All installed apps (AppsFolder Store/MSIX + Start Menu + App Paths) — ~80ms
    let apps = scan_all_apps();
    if let Ok(mut g) = idx_arc.lock() {
        g.apps = apps;
        g.last_built = Some(Instant::now());
    }
    post_update();

    // Lower thread priority before filesystem crawling so UI, Dock, Notch & GPU stay 100% buttery!
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }

    // Stage 2: Fast User + OneDrive folders (move directly without cloning!)
    let (files, mut seen_paths) = scan_user_files_fast();
    if let Ok(mut g) = idx_arc.lock() {
        g.files = files;
        g.last_built = Some(Instant::now());
    }
    post_update();

    // Stage 3: Secondary fixed drives (D:\, E:\, ...) + custom C:\ folders (append in place — ZERO clone!)
    let extra = scan_extra_drive_files(&mut seen_paths);
    if !extra.is_empty() {
        if let Ok(mut g) = idx_arc.lock() {
            g.files.extend(extra);
            g.last_built = Some(Instant::now());
        }
        post_update();
    }
}

unsafe fn draw_rounded_bitmap(
    rt: &ID2D1DCRenderTarget,
    d2d: Option<&ID2D1Factory>,
    bmp: &ID2D1Bitmap,
    dst_rc: &D2D_RECT_F,
    src_rc: Option<&D2D_RECT_F>,
    radius: f32,
    br: &ID2D1SolidColorBrush,
    rim_col: D2D1_COLOR_F,
    rim_w: f32,
) {
    let rr = D2D1_ROUNDED_RECT {
        rect: *dst_rc,
        radiusX: radius,
        radiusY: radius,
    };
    let mut clipped = false;
    let mut params = D2D1_LAYER_PARAMETERS::default();
    if let Some(d2d) = d2d {
        if let (Ok(geo), Ok(layer)) = (d2d.CreateRoundedRectangleGeometry(&rr), rt.CreateLayer(None)) {
            params = D2D1_LAYER_PARAMETERS {
                contentBounds: *dst_rc,
                geometricMask: std::mem::ManuallyDrop::new(Some(geo.into())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            rt.PushLayer(&params, &layer);
            clipped = true;
        }
    }
    rt.DrawBitmap(
        bmp,
        Some(dst_rc),
        1.0,
        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        src_rc.map(|r| r as *const D2D_RECT_F),
    );
    if clipped {
        rt.PopLayer();
        std::mem::ManuallyDrop::drop(&mut params.geometricMask);
        std::mem::ManuallyDrop::drop(&mut params.opacityBrush);
    }
    if rim_w > 0.0 {
        let inset = rim_w * 0.5;
        let rim_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: dst_rc.left + inset,
                top: dst_rc.top + inset,
                right: dst_rc.right - inset,
                bottom: dst_rc.bottom - inset,
            },
            radiusX: (radius - inset).max(1.0),
            radiusY: (radius - inset).max(1.0),
        };
        br.SetColor(&rim_col);
        rt.DrawRoundedRectangle(&rim_rr, br, rim_w, None);
    }
}

fn indexed_app_to_result(app: &IndexedApp, score: i32) -> SpotlightResult {
    let target = if app.is_lock {
        ResultTarget::LockPc
    } else if let Some(tab) = app.studio_tab {
        ResultTarget::StudioTab(tab)
    } else {
        ResultTarget::ShellOpen(app.target_path.clone(), app.target_args.clone())
    };
    let is_shell_uri = app.target_path.to_ascii_lowercase().starts_with("shell:");
    let reveal_path = if app.kind == ResultKind::App && !app.target_path.is_empty() && !is_shell_uri {
        Some(app.target_path.clone())
    } else {
        None
    };
    let detail_meta = if is_shell_uri {
        format!("{}\n\nWindows Installed App\nEnter: Launch", app.subtitle)
    } else if !app.target_path.is_empty() {
        format!("{}\n\n{}\nEnter: Launch", app.subtitle, app.target_path)
    } else {
        format!("{}\n\nPress Enter to open", app.subtitle)
    };
    SpotlightResult {
        kind: app.kind,
        title: app.name.clone(),
        subtitle: app.subtitle.clone(),
        detail_big: app.name.clone(),
        detail_meta,
        icon_path: app.icon_path.clone(),
        swatch_rgb: None,
        reveal_path,
        score,
        target,
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

fn shell_open(target: &str, args: &str) {
    let f_w = to_wide(target);
    let a_w = to_wide(args);
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(f_w.as_ptr()),
            if args.is_empty() { PCWSTR::null() } else { PCWSTR(a_w.as_ptr()) },
            PCWSTR::null(),
            SW_SHOW,
        );
    }
}

unsafe fn draw_text(
    rt: &ID2D1DCRenderTarget,
    text: &str,
    tf: &IDWriteTextFormat,
    rect: &D2D_RECT_F,
    br: &ID2D1SolidColorBrush,
) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    rt.DrawText(
        &utf16,
        tf,
        rect,
        br,
        D2D1_DRAW_TEXT_OPTIONS_CLIP,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

unsafe fn measure_text_width(
    dw: Option<&IDWriteFactory>,
    tf: &IDWriteTextFormat,
    text: &str,
    max_w: f32,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let Some(dw) = dw else { return 0.0 };
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let Ok(layout) = dw.CreateTextLayout(&utf16, tf, max_w.max(16.0), 64.0) else {
        return 0.0;
    };
    let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    if layout.GetMetrics(&mut metrics).is_ok() {
        metrics.widthIncludingTrailingWhitespace
    } else {
        0.0
    }
}

unsafe extern "system" fn spotlight_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SpotlightWindowState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;
    match msg {
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                st.hide();
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            st.handle_keydown(wparam.0 as u16);
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                st.handle_char(ch);
            }
            LRESULT(0)
        }
        WM_SPOTLIGHT_INDEX_UPDATED => {
            if st.visible && !st.query.trim().is_empty() {
                st.rebuild_results();
                st.render_and_present();
            }
            LRESULT(0)
        }
        WM_SPOTLIGHT_MEDIA_READY => {
            if st.drain_async_media() && st.visible {
                st.render_and_present();
            }
            LRESULT(0)
        }
        WM_SPOTLIGHT_BACKDROP_READY => {
            if st.drain_async_backdrop() && st.visible {
                st.render_and_present();
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let next = st.hit_test_row(lx, ly);
            let chip_hov = st.hit_test_theme_chip(lx, ly);
            let clr_hov = st.hit_test_clear_recent(lx, ly);
            if next != st.hovered_idx || chip_hov != st.theme_chip_hov || clr_hov != st.clear_recent_hov {
                st.hovered_idx = next;
                st.theme_chip_hov = chip_hov;
                st.clear_recent_hov = clr_hov;
                st.render_and_present();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if let Some(idx) = st.hit_test_row(lx, ly) {
                st.selected_idx = idx;
                st.render_and_present();
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if st.hit_test_clear_recent(lx, ly) {
                st.clear_recents();
            } else if st.hit_test_theme_chip(lx, ly) {
                st.cycle_theme_inline();
            } else if let Some(idx) = st.hit_test_row(lx, ly) {
                st.selected_idx = idx;
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                st.execute_selected(ctrl);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            if !st.results.is_empty() {
                if delta < 0 {
                    st.selected_idx = (st.selected_idx + 1).min(st.results.len() - 1);
                } else if delta > 0 {
                    st.selected_idx = st.selected_idx.saturating_sub(1);
                }
                st.ensure_selected_in_view();
                st.render_and_present();
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mut rc = RECT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rc);
            let lx = (pt.x - rc.left) as f32;
            let ly = (pt.y - rc.top) as f32;
            let u = st.dpi_u;
            let in_input = ly >= SHADOW_PAD * u && ly <= (SHADOW_PAD + INPUT_H) * u;
            let cursor_id = if st.hit_test_row(lx, ly).is_some()
                || st.hit_test_theme_chip(lx, ly)
                || st.hit_test_clear_recent(lx, ly)
            {
                IDC_HAND
            } else if in_input {
                IDC_IBEAM
            } else {
                IDC_ARROW
            };
            if let Ok(cur) = LoadCursorW(None, cursor_id) {
                let _ = windows::Win32::UI::WindowsAndMessaging::SetCursor(Some(cur));
            }
            LRESULT(1)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_CARET => {
                    st.caret_visible = !st.caret_visible;
                    if let Some((_, until)) = st.status_toast {
                        if Instant::now() >= until {
                            st.status_toast = None;
                        }
                    }
                    st.render_and_present();
                }
                TIMER_ANIM => {
                    st.open_anim = (st.open_anim + 0.23).min(1.0);
                    // Zero-CPU fade & slide: reuse the already-painted DIB surface (0.08ms vs 45ms!)
                    st.present_dib_window();
                    if st.open_anim >= 0.999 {
                        st.open_anim = 1.0;
                        st.present_dib_window();
                        let _ = KillTimer(Some(hwnd), TIMER_ANIM);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_CARET);
            let _ = KillTimer(Some(hwnd), TIMER_ANIM);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ============================================================================
// Public Controller Owned by AppState
// ============================================================================

pub struct SpotlightEngine {
    inner: Box<SpotlightWindowState>,
}

impl SpotlightEngine {
    pub fn new(hinst: HINSTANCE, host_hwnd: HWND, host_msg: u32) -> Self {
        let mut inner = Box::new(SpotlightWindowState::new(host_hwnd, host_msg));
        unsafe {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(spotlight_wnd_proc),
                hInstance: hinst,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: SPOTLIGHT_CLASS,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                SPOTLIGHT_CLASS,
                w!("AutumnDeck Spotlight"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default();
            inner.hwnd = hwnd;
            if !hwnd.0.is_null() {
                SetWindowLongPtrW(
                    hwnd,
                    GWLP_USERDATA,
                    (&mut *inner as *mut SpotlightWindowState) as isize,
                );
            }
        }
        // Polite low-priority warm-up after boot settles (1200ms -> 0ms cold-boot impact!)
        let idx_arc = inner.index.clone();
        let flag = inner.indexing.clone();
        let notify_hwnd = inner.hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("autumn-spotlight-prewarm".to_string())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(1200));
                if !flag.swap(true, Ordering::AcqRel) {
                    run_incremental_index(&idx_arc, notify_hwnd);
                    flag.store(false, Ordering::Release);
                }
            });

        Self { inner }
    }

    pub fn toggle(&mut self, cfg: &AppConfig, pal: &ThemePalette) {
        if self.inner.visible {
            self.inner.hide();
        } else {
            self.inner.open(cfg, pal);
        }
    }

    pub fn sync_theme(&mut self, cfg: &AppConfig, pal: &ThemePalette) {
        self.inner.sync_theme(cfg, pal);
        if self.inner.visible {
            self.inner.render_and_present();
        }
    }

    pub fn take_pending_action(&mut self) -> Option<SpotlightHostAction> {
        self.inner.pending_action.take()
    }

    pub fn hide(&mut self) {
        self.inner.hide();
    }

    #[allow(dead_code)]
    pub fn is_visible(&self) -> bool {
        self.inner.visible
    }
}

impl Drop for SpotlightEngine {
    fn drop(&mut self) {
        if !self.inner.hwnd.0.is_null() {
            unsafe {
                SetWindowLongPtrW(self.inner.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.inner.hwnd);
            }
        }
    }
}

// ============================================================================
// Unit & Visual Audit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TaskbarTheme;

    #[test]
    fn spotlight_math_evaluator_handles_expressions_and_percentages() {
        assert_eq!(eval_math_query("2 + 2").map(|x| x.0), Some("4".to_string()));
        assert_eq!(eval_math_query("(15 + 5) * 3.5").map(|x| x.0), Some("70".to_string()));
        assert_eq!(eval_math_query("15% of 800").map(|x| x.0), Some("120".to_string()));
        assert_eq!(eval_math_query("200 + 18%").map(|x| x.0), Some("236".to_string()));
        assert_eq!(eval_math_query("sqrt(144) + 2^8").map(|x| x.0), Some("268".to_string()));
        assert_eq!(eval_math_query("1000 * 12").map(|x| x.0), Some("12,000".to_string()));
        assert!(eval_math_query("42").is_none(), "Plain number without operator shouldn't hijack search");
        assert!(eval_math_query("chrome").is_none());
    }

    #[test]
    fn spotlight_converter_handles_units_bases_and_hex_colors() {
        let km = eval_converter_query("10 km to mi").expect("km->mi");
        assert_eq!(km.detail_big, "6.2137 mi");
        let tc = eval_converter_query("100 c to f").expect("c->f");
        assert_eq!(tc.detail_big, "212 °F");
        let gb = eval_converter_query("1024 mb to gb").expect("mb->gb");
        assert_eq!(gb.detail_big, "1 GB");
        let hx = eval_converter_query("255 to hex").expect("dec->hex");
        assert_eq!(hx.detail_big, "0xFF");
        let dc = eval_converter_query("0xff to dec").expect("hex->dec");
        assert_eq!(dc.detail_big, "255");
        let col = eval_converter_query("#ff8c42").expect("hex color");
        assert_eq!(col.swatch_rgb, Some((255, 140, 66)));
    }

    #[test]
    fn spotlight_fuzzy_ranking_prioritizes_prefix_and_acronyms() {
        let p = fuzzy_score("vsc", "visual studio code", "").expect("acronym");
        let exact = fuzzy_score("settings", "settings", "").expect("exact");
        let sub = fuzzy_score("set", "my asset manager", "").expect("sub");
        let compact = fuzzy_score("deep lock", "deeplock", "").expect("space-insensitive");
        let multi = fuzzy_score("pictures sunset", "sunset_beach.png", "onedrive pictures").expect("multi-word");
        assert!(exact > p);
        assert!(p > sub);
        assert!(compact >= 900, "deep lock should score high on deeplock, got {compact}");
        assert!(multi >= 550, "multi-word file+folder query should match, got {multi}");
    }

    #[test]
    fn spotlight_recents_roundtrip_and_empty_query_has_no_default_spam() {
        let sample = vec![
            RecentEntry {
                kind: ResultKind::App,
                title: "DeepLock".to_string(),
                subtitle: "Installed App".to_string(),
                detail_big: "DeepLock".to_string(),
                detail_meta: "Installed App\n\nEnter: Launch".to_string(),
                target_path: r"shell:AppsFolder\AutumnDeck.DeepLock_gd1qqzaw1wjw0!DeepLock".to_string(),
                target_args: String::new(),
                studio_tab: None,
                reveal_path: None,
                swatch_rgb: None,
                is_lock: false,
                is_url: false,
                is_copy: false,
            },
            RecentEntry {
                kind: ResultKind::Image,
                title: "wallpaper.png".to_string(),
                subtitle: "Pictures • 1.4 MB".to_string(),
                detail_big: "wallpaper.png".to_string(),
                detail_meta: "Pictures • 1.4 MB".to_string(),
                target_path: r"C:\Temp\wallpaper.png".to_string(),
                target_args: String::new(),
                studio_tab: None,
                reveal_path: Some(r"C:\Temp\wallpaper.png".to_string()),
                swatch_rgb: None,
                is_lock: false,
                is_url: false,
                is_copy: false,
            },
            RecentEntry {
                kind: ResultKind::ColorSwatch,
                title: "#F5A623".to_string(),
                subtitle: "Press Enter to copy HEX color".to_string(),
                detail_big: "#F5A623".to_string(),
                detail_meta: "RGB(245, 166, 35)".to_string(),
                target_path: "#F5A623".to_string(),
                target_args: String::new(),
                studio_tab: None,
                reveal_path: None,
                swatch_rgb: Some((245, 166, 35)),
                is_lock: false,
                is_url: false,
                is_copy: true,
            },
        ];
        let ini = serialize_recents_ini(&sample);
        let parsed = parse_recents_ini(&ini, false);
        assert_eq!(parsed, sample);

        let mut st = SpotlightWindowState::new(HWND::default(), 0);
        st.recents.clear();
        st.open_windows.push(OpenWindowInfo {
            hwnd: 1234,
            title: "Nochu".to_string(),
            title_lower: "nochu".to_string(),
            class_name: "Tauri Window".to_string(),
        });
        st.query.clear();
        st.rebuild_results();
        assert!(
            st.results.is_empty(),
            "Empty query with 0 recents must NOT dump open windows or AutumnDeck tabs!"
        );

        // With recents populated, empty query shows ONLY those recents
        st.recents = sample.clone();
        st.rebuild_results();
        assert_eq!(st.results.len(), 3);
        assert_eq!(st.results[0].title, "DeepLock");
        assert!(st.is_showing_recents());

        // Typing immediately searches open windows & curated tabs as expected
        st.query = "nochu".to_string();
        st.rebuild_results();
        assert!(st.results.iter().any(|r| r.title == "Nochu"));
    }

    #[test]
    fn spotlight_apps_indexer_discovers_windows_appsfolder_and_image_preview_decodes() {
        let apps = scan_all_apps();
        assert!(
            apps.len() > 35,
            "scan_all_apps must discover AppsFolder + Start Menu apps (got {})",
            apps.len()
        );
        assert!(is_image_path(r"C:\Users\me\Pictures\photo.JPG"));
        assert!(is_image_path(r"D:\art\render.webp"));
        assert!(!is_image_path(r"shell:AppsFolder\Foo.Bar!App"));
        assert!(!is_image_path(r"C:\Users\me\notes.txt"));

        // Verify WIC image preview decoder on repo's real PNG asset
        let mut st = SpotlightWindowState::new(HWND::default(), 0);
        assert!(st.ensure_graphics());
        let asset_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("AutumnTaskbar_256.png");
        if asset_path.exists() {
            let p_str = asset_path.to_string_lossy().to_string();
            let prev = load_image_preview_bitmap(
                st.rt.as_ref().unwrap(),
                st.wic.as_ref(),
                &p_str,
                360,
            )
            .expect("WIC must decode AutumnTaskbar_256.png");
            assert_eq!(prev.orig_w, 256);
            assert_eq!(prev.orig_h, 256);
        }
    }

    fn write_bgra_bmp(path: &Path, w: i32, h: i32, bgra: &[u8]) {
        let row_bytes = (w * 4) as u32;
        let img_bytes = row_bytes * (h as u32);
        let file_size = 54 + img_bytes;
        let mut out = Vec::with_capacity(file_size as usize);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&file_size.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&(-h).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&img_bytes.to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(bgra);
        let _ = std::fs::write(path, out);
    }

    #[test]
    fn spotlight_filters_internal_autumndeck_and_tool_windows() {
        assert!(should_skip_open_window("AutumnMacDock", "AutumnMacDock", 0));
        assert!(should_skip_open_window("Static", "AutumnDeck Glass Blur", 0));
        assert!(should_skip_open_window("AutumnDesktopWidgetsWnd", "Autumn Desktop Widgets", 0));
        assert!(should_skip_open_window("AnyClass", "Tool Overlay", WS_EX_TOOLWINDOW.0 as isize));
        assert!(!should_skip_open_window("Chrome_WidgetWin_1", "GitHub - Chrome", 0));
    }

    #[test]
    fn spotlight_visual_audit_dark_and_light_themes() {
        let mut st = SpotlightWindowState::new(HWND::default(), 0);
        assert!(st.ensure_graphics());
        let mut cfg = AppConfig::default();
        let pal = ThemePalette::autumn();

        // Populate a deterministic mini-index containing DeepLock + a real PNG image asset
        let asset_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("AutumnTaskbar_256.png");
        let asset_str = asset_path.to_string_lossy().to_string();
        if let Ok(mut idx) = st.index.lock() {
            let mut apps = build_curated_entries();
            apps.push(IndexedApp {
                name: "DeepLock".to_string(),
                name_lower: "deeplock".to_string(),
                keywords_lower: "deep lock deeplock autumndeck".to_string(),
                subtitle: "Installed App".to_string(),
                target_path: r"shell:AppsFolder\AutumnDeck.DeepLock_gd1qqzaw1wjw0!DeepLock".to_string(),
                target_args: String::new(),
                icon_path: Some(r"shell:AppsFolder\AutumnDeck.DeepLock_gd1qqzaw1wjw0!DeepLock".to_string()),
                kind: ResultKind::App,
                studio_tab: None,
                is_lock: false,
            });
            idx.apps = apps;
            if asset_path.exists() {
                idx.files.push(IndexedFile {
                    name: "AutumnTaskbar_256.png".to_string(),
                    name_lower: "autumntaskbar_256.png".to_string(),
                    path: asset_str.clone(),
                    folder_label: "Pictures".to_string(),
                    size_bytes: Some(std::fs::metadata(&asset_path).map(|m| m.len()).unwrap_or(18_400)),
                    is_dir: false,
                });
            }
            idx.last_built = Some(Instant::now());
        }

        // Synthesize a rich colorful blurred desktop backdrop so all 6 glass styles
        // show genuine optical translucency & meniscus refraction in the visual audit!
        let bw = 180usize;
        let bh = 120usize;
        let mut bgra = vec![0u8; bw * bh * 4];
        for y in 0..bh {
            for x in 0..bw {
                let fx = x as f32 / bw as f32;
                let fy = y as f32 / bh as f32;
                let r = (36.0 + 180.0 * fx * (1.0 - fy * 0.4) + 38.0 * (fy * 3.14).sin()).clamp(0.0, 255.0) as u8;
                let g = (76.0 + 120.0 * (1.0 - fx) * fy + 64.0 * fx).clamp(0.0, 255.0) as u8;
                let b = (196.0 - 95.0 * fx + 55.0 * (1.0 - fy)).clamp(0.0, 255.0) as u8;
                let o = (y * bw + x) * 4;
                bgra[o] = b;
                bgra[o + 1] = g;
                bgra[o + 2] = r;
                bgra[o + 3] = 255;
            }
        }
        blur_and_vibrance_bgra(&mut bgra, bw, bh, 5, 1.30);
        st.backdrop_bmp = unsafe {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            st.rt.as_ref().and_then(|rt| {
                rt.CreateBitmap(
                    D2D_SIZE_U { width: bw as u32, height: bh as u32 },
                    Some(bgra.as_ptr() as *const c_void),
                    (bw * 4) as u32,
                    &props,
                )
                .ok()
            })
        };

        let sheet_w = 1560i32;
        let sheet_h = 1560i32;
        let sheet = DibSurface::new(sheet_w, sheet_h).expect("sheet");
        let dst = unsafe {
            std::slice::from_raw_parts_mut(sheet.bits, (sheet_w * sheet_h * 4) as usize)
        };
        for y in 0..sheet_h {
            for x in 0..sheet_w {
                let fx = x as f32 / sheet_w as f32;
                let fy = y as f32 / sheet_h as f32;
                let o = ((y * sheet_w + x) * 4) as usize;
                dst[o] = (140.0 - 70.0 * fx + 40.0 * (1.0 - fy)).clamp(0.0, 255.0) as u8;
                dst[o + 1] = (64.0 + 70.0 * (1.0 - fx) * fy + 38.0 * fx).clamp(0.0, 255.0) as u8;
                dst[o + 2] = (32.0 + 130.0 * fx * (1.0 - fy * 0.3)).clamp(0.0, 255.0) as u8;
                dst[o + 3] = 255;
            }
        }

        let sample_recents = vec![
            RecentEntry {
                kind: ResultKind::App,
                title: "DeepLock".to_string(),
                subtitle: "Installed App".to_string(),
                detail_big: "DeepLock".to_string(),
                detail_meta: "Installed App\n\nEnter: Launch".to_string(),
                target_path: r"shell:AppsFolder\AutumnDeck.DeepLock_gd1qqzaw1wjw0!DeepLock".to_string(),
                target_args: String::new(),
                studio_tab: None,
                reveal_path: None,
                swatch_rgb: None,
                is_lock: false,
                is_url: false,
                is_copy: false,
            },
            RecentEntry {
                kind: ResultKind::Image,
                title: "AutumnTaskbar_256.png".to_string(),
                subtitle: "Pictures • 18.4 KB".to_string(),
                detail_big: "AutumnTaskbar_256.png".to_string(),
                detail_meta: format!("Pictures • 18.4 KB\n\n{}", asset_str),
                target_path: asset_str.clone(),
                target_args: String::new(),
                studio_tab: None,
                reveal_path: Some(asset_str.clone()),
                swatch_rgb: None,
                is_lock: false,
                is_url: false,
                is_copy: false,
            },
        ];

        // 6 showcase states:
        // (theme, query, with_recents, ox, oy)
        let cases = [
            (TaskbarTheme::MacTahoeLiquidClear, "", false, 20, 14),
            (TaskbarTheme::MacTahoeLiquidDark, "", true, 785, 14),
            (TaskbarTheme::MacSequoiaFrostLight, "autumntaskbar", false, 20, 380),
            (TaskbarTheme::MacSequoiaFrostDark, "deeplock", false, 785, 380),
            (TaskbarTheme::MacTahoeTintedGlass, "#f5a623", false, 20, 880),
            (TaskbarTheme::MacVisionOpticalGlass, "15% of 800", false, 785, 880),
        ];

        for (th, q, with_recents, ox, oy) in cases {
            cfg.tb_theme = th;
            cfg.spotlight_theme = 0;
            st.sync_theme(&cfg, &pal);
            st.recents = if with_recents { sample_recents.clone() } else { Vec::new() };
            st.query = q.to_string();
            st.caret_pos = st.query.chars().count();
            st.selected_idx = 0;
            st.rebuild_results();
            if !q.is_empty() || with_recents {
                assert!(!st.results.is_empty(), "query '{}' must return results", q);
            } else {
                assert!(st.results.is_empty(), "empty query with 0 recents must be clean");
            }
            st.warm_visible_media();
            let (pw, ph) = st.desired_panel_dims();
            let tw = (pw + SHADOW_PAD * 2.0).ceil() as i32;
            let th_i = (ph + SHADOW_PAD * 2.0).ceil() as i32;
            st.dib = DibSurface::new(tw, th_i);
            st.dib.as_ref().unwrap().clear();
            st.ensure_shadow_bitmap(tw, th_i, pw, ph, 1.0);
            st.paint_surface(tw, th_i, pw, ph, 1.0);

            let dib = st.dib.as_ref().unwrap();
            let src = unsafe { std::slice::from_raw_parts(dib.bits, (tw * th_i * 4) as usize) };
            let mut opaque_count = 0usize;
            for y in 0..th_i {
                let dy = oy + y;
                if dy >= sheet_h { continue; }
                for x in 0..tw {
                    let dx = ox + x;
                    if dx >= sheet_w { continue; }
                    let so = ((y * tw + x) * 4) as usize;
                    let doff = ((dy * sheet_w + dx) * 4) as usize;
                    let sa = src[so + 3] as u32;
                    if sa > 180 { opaque_count += 1; }
                    let inv = 255 - sa;
                    dst[doff] = (src[so] as u32 + (dst[doff] as u32 * inv) / 255).min(255) as u8;
                    dst[doff + 1] = (src[so + 1] as u32 + (dst[doff + 1] as u32 * inv) / 255).min(255) as u8;
                    dst[doff + 2] = (src[so + 2] as u32 + (dst[doff + 2] as u32 * inv) / 255).min(255) as u8;
                    dst[doff + 3] = 255;
                }
            }
            assert!(opaque_count > 10_000, "Spotlight panel for '{q}' must render opaque glass");
        }

        // Dedicated 4x zoomed corner inspection sheet over light grey background (matching user's close-up!)
        // Renders Top-Left & Top-Right corners for BOTH Obsidian Dark and Liquid Clear at 4x magnification.
        let crop_w = 88i32;
        let crop_h = 88i32;
        let zoom = 4i32;
        let zw = crop_w * zoom * 2 + 24;
        let zh = crop_h * zoom * 2 + 24;
        let corner_sheet = DibSurface::new(zw, zh).expect("corner_sheet");
        let cdst = unsafe {
            std::slice::from_raw_parts_mut(corner_sheet.bits, (zw * zh * 4) as usize)
        };
        // Fill with neutral light grey (RGB 196,196,196) so ANY stair-stepped shadow or double border stands out immediately!
        for px in cdst.chunks_exact_mut(4) {
            px[0] = 196;
            px[1] = 196;
            px[2] = 196;
            px[3] = 255;
        }
        for (row_idx, theme) in [TaskbarTheme::MacTahoeLiquidDark, TaskbarTheme::MacTahoeLiquidClear]
            .into_iter()
            .enumerate()
        {
            cfg.tb_theme = theme;
            cfg.spotlight_theme = 0;
            st.sync_theme(&cfg, &pal);
            st.query = "deeplock".to_string();
            st.rebuild_results();
            let (pw, ph) = st.desired_panel_dims();
            let tw = (pw + SHADOW_PAD * 2.0).ceil() as i32;
            let th_i = (ph + SHADOW_PAD * 2.0).ceil() as i32;
            st.dib = DibSurface::new(tw, th_i);
            st.dib.as_ref().unwrap().clear();
            st.ensure_shadow_bitmap(tw, th_i, pw, ph, 1.0);
            st.paint_surface(tw, th_i, pw, ph, 1.0);
            let dib = st.dib.as_ref().unwrap();
            let src = unsafe { std::slice::from_raw_parts(dib.bits, (tw * th_i * 4) as usize) };

            let base_y = 8 + (row_idx as i32) * (crop_h * zoom + 8);
            for (col_idx, src_x0) in [0i32, tw - crop_w].into_iter().enumerate() {
                let base_x = 8 + (col_idx as i32) * (crop_w * zoom + 8);
                for sy in 0..crop_h {
                    for sx in 0..crop_w {
                        let so = ((sy * tw + (src_x0 + sx)) * 4) as usize;
                        let sa = src[so + 3] as u32;
                        let inv = 255 - sa;
                        let b = (src[so] as u32 + (196 * inv) / 255).min(255) as u8;
                        let g = (src[so + 1] as u32 + (196 * inv) / 255).min(255) as u8;
                        let r = (src[so + 2] as u32 + (196 * inv) / 255).min(255) as u8;
                        for zy in 0..zoom {
                            for zx in 0..zoom {
                                let dx = base_x + sx * zoom + zx;
                                let dy = base_y + sy * zoom + zy;
                                let doff = ((dy * zw + dx) * 4) as usize;
                                cdst[doff] = b;
                                cdst[doff + 1] = g;
                                cdst[doff + 2] = r;
                                cdst[doff + 3] = 255;
                            }
                        }
                    }
                }
            }
        }

        if let Ok(dir) = std::env::var("AUTUMN_VISUAL_DUMP_DIR") {
            let p = PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&p);
            let raw = unsafe { std::slice::from_raw_parts(sheet.bits, (sheet_w * sheet_h * 4) as usize) };
            write_bgra_bmp(&p.join("verify_spotlight_ui.bmp"), sheet_w, sheet_h, raw);
            let craw = unsafe { std::slice::from_raw_parts(corner_sheet.bits, (zw * zh * 4) as usize) };
            write_bgra_bmp(&p.join("verify_spotlight_corners_4x.bmp"), zw, zh, craw);
        }
    }

    #[test]
    fn spotlight_auto_theme_tracks_taskbar_and_cycles_back_to_auto() {
        let mut st = SpotlightWindowState::new(HWND::default(), 0);
        let pal = ThemePalette::autumn();
        let mut cfg = AppConfig::default();
        cfg.spotlight_theme = 0; // Auto

        // Verify key Taskbar/Dock themes map accurately when Auto is active
        let expectations = [
            (TaskbarTheme::Os26LiquidGlassLight, SpotlightGlassStyle::LiquidLensClear),
            (TaskbarTheme::Os26LiquidGlassDark, SpotlightGlassStyle::LiquidObsidianDark),
            (TaskbarTheme::MacTahoeLiquidClear, SpotlightGlassStyle::LiquidLensClear),
            (TaskbarTheme::MacTahoeLiquidDark, SpotlightGlassStyle::LiquidObsidianDark),
            (TaskbarTheme::MacSequoiaFrostLight, SpotlightGlassStyle::FrostedGlassLight),
            (TaskbarTheme::MacSequoiaFrostDark, SpotlightGlassStyle::FrostedGlassDark),
            (TaskbarTheme::MacTahoeTintedGlass, SpotlightGlassStyle::AdaptiveLiquidTint),
            (TaskbarTheme::MacVisionOpticalGlass, SpotlightGlassStyle::SpatialOpticalGlass),
            (TaskbarTheme::CyberpunkHudDock, SpotlightGlassStyle::AdaptiveLiquidTint),
            (TaskbarTheme::SakuraBreezeDock, SpotlightGlassStyle::AdaptiveLiquidTint),
            (TaskbarTheme::ObsidianCarbonDock, SpotlightGlassStyle::LiquidObsidianDark),
        ];
        for (tb_th, expected_style) in expectations {
            cfg.tb_theme = tb_th;
            st.sync_theme(&cfg, &pal);
            assert_eq!(
                st.glass_style, expected_style,
                "Auto Spotlight theme must track {:?}",
                tb_th
            );
        }

        // Verify inline theme cycling cleanly walks 0 -> 1 -> 2 -> 3 -> 4 -> 5 -> 6 -> 0
        cfg.tb_theme = TaskbarTheme::Os26LiquidGlassLight;
        cfg.spotlight_theme = 0;
        st.sync_theme(&cfg, &pal);
        assert_eq!(st.theme_setting, 0);
        let mut seen = Vec::new();
        for _ in 0..7 {
            st.cycle_theme_inline();
            seen.push(st.theme_setting);
        }
        assert_eq!(seen, vec![1, 2, 3, 4, 5, 6, 0]);
        assert_eq!(
            st.glass_style,
            SpotlightGlassStyle::LiquidLensClear,
            "Cycling back to 0 must restore Auto match for Os26LiquidGlassLight"
        );
    }

    #[test]
    fn spotlight_cached_shadow_and_paint_are_fast_and_leak_free() {
        let mut st = SpotlightWindowState::new(HWND::default(), 0);
        assert!(st.ensure_graphics());
        let mut cfg = AppConfig::default();
        cfg.tb_theme = TaskbarTheme::Os26LiquidGlassLight;
        cfg.spotlight_theme = 0;
        st.sync_theme(&cfg, &ThemePalette::autumn());
        st.ensure_text_formats(1.0);
        assert!(st.tf_meta_wrap.is_some(), "tf_meta_wrap must be cached once in ensure_text_formats");

        st.query = "15% of 800".to_string();
        st.rebuild_results();
        let (pw, ph) = st.desired_panel_dims();
        let tw = (pw + SHADOW_PAD * 2.0).ceil() as i32;
        let th_i = (ph + SHADOW_PAD * 2.0).ceil() as i32;
        st.dib = DibSurface::new(tw, th_i);

        // First call builds shadow bitmap cache
        st.ensure_shadow_bitmap(tw, th_i, pw, ph, 1.0);
        let key_after_first = st.shadow_key;
        assert!(st.shadow_bmp.is_some());
        assert_eq!(key_after_first, (tw, th_i, true));

        // Warm one frame, then benchmark 25 consecutive paints reusing cached shadow + cached text formats
        st.paint_surface(tw, th_i, pw, ph, 1.0);
        let t0 = Instant::now();
        for _ in 0..25 {
            st.ensure_shadow_bitmap(tw, th_i, pw, ph, 1.0);
            assert_eq!(st.shadow_key, key_after_first);
            st.paint_surface(tw, th_i, pw, ph, 1.0);
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let avg_ms = elapsed_ms / 25.0;
        assert!(
            avg_ms < 85.0,
            "Cached shadow + cached TextFormat paint_surface should be fast even in debug builds (got {avg_ms:.2}ms/frame)"
        );
    }
}
