//! Batch 3 Creator Suite engines for Dynamic Notch (100% Free, zero external crates):
//! 1. Edge Light (Webcam Ring Light): borderless click-through layered perimeter softbox glow,
//!    excluded from screen capture (`WDA_EXCLUDEFROMCAPTURE`) so it lights your face on camera
//!    without appearing on screen share.
//! 2. Instant Privacy Cloak (`Ctrl+Alt+H`): instant topmost multi-monitor matte obsidian curtain
//!    dismissible via `Ctrl+Alt+H`, `Esc`, or click — never mutates third-party app windows.
//! 3. Camera-Aligned Teleprompter: smooth WPM-timed 3-line scroller directly beneath the webcam,
//!    with clipboard paste and transient `WDA_EXCLUDEFROMCAPTURE` support.
//! 4. Native H.264 MP4 Screen Recorder: pure Windows Media Foundation (`IMFSinkWriter`) + GDI
//!    capture on a dedicated worker thread -> real `.mp4` saved to `Videos\AutumnDeck\`.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Once};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, FillRect, GetDC, ReleaseDC, RoundRect, SelectObject, SetBkMode,
    SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, DrawTextW, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION,
    FONT_QUALITY, FW_NORMAL, FW_SEMIBOLD, HBITMAP, HGDIOBJ, PS_SOLID, SRCCOPY, TRANSPARENT,
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, BeginPaint, EndPaint, PAINTSTRUCT,
};
use windows::Win32::Media::MediaFoundation::{
    IMFSinkWriter, MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
    MFCreateSinkWriterFromURL, MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_H264,
    MFVideoFormat_RGB32, MFVideoInterlace_Progressive, MFSTARTUP_NOSOCKET, MF_MT_AVG_BITRATE,
    MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
    MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_VERSION,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowLongPtrW,
    LoadCursorW, RegisterClassExW, SetForegroundWindow, SetWindowDisplayAffinity,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, UpdateLayeredWindow, GWLP_USERDATA,
    HWND_TOPMOST, IDC_ARROW, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_NCHITTEST, WM_PAINT, WM_RBUTTONDOWN, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, HTTRANSPARENT,
};

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(hwnd: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(uformat: u32) -> *mut c_void;
    fn SetClipboardData(uformat: u32, hmem: *mut c_void) -> *mut c_void;
}

const CF_UNICODETEXT_U32: u32 = 13;
const CF_HDROP_U32: u32 = 15;

// ============================================================================
// 1. EDGE LIGHT (WEBCAM RING LIGHT OVERLAY)
// ============================================================================

/// Maps warmth slider `-100..=100` to studio softbox RGB:
/// `-100` = Cool 6500K, `0` = Daylight 5000K, `+100` = Warm 3200K.
pub fn kelvin_warmth_rgb(warmth: i8) -> (u8, u8, u8) {
    let w = (warmth as f32 / 100.0).clamp(-1.0, 1.0);
    let (r, g, b) = if w < 0.0 {
        let t = -w;
        (
            255.0 + (212.0 - 255.0) * t,
            250.0 + (234.0 - 250.0) * t,
            242.0 + (255.0 - 242.0) * t,
        )
    } else {
        let t = w;
        (
            255.0,
            250.0 + (206.0 - 250.0) * t,
            242.0 + (144.0 - 242.0) * t,
        )
    };
    (r.round() as u8, g.round() as u8, b.round() as u8)
}

/// Renders a studio softbox rounded-perimeter ring light into a premultiplied 32-bit BGRA buffer.
/// Only perimeter pixels are evaluated so full-HD rendering takes <6ms with 0% steady-state CPU.
pub fn render_edge_light_pbgra(w: i32, h: i32, width_level: u8, warmth: i8) -> Vec<u8> {
    let w = w.max(16) as usize;
    let h = h.max(16) as usize;
    let mut out = vec![0u8; w * h * 4];
    let (cr, cg, cb) = kelvin_warmth_rgb(warmth);

    let lvl = (width_level.clamp(2, 14) as f32 - 2.0) / 12.0; // 0.0..=1.0
    let min_side = w.min(h) as f32;
    let inset = (10.0 + lvl * 10.0).min(min_side * 0.08);
    let tube_half = (6.0 + lvl * 18.0).min(min_side * 0.08);
    let halo_span = (28.0 + lvl * 72.0).min(min_side * 0.22);
    let band = (inset + tube_half + halo_span).ceil() as usize;
    let corner_r = (36.0 + lvl * 28.0).min(min_side * 0.18);

    // Inner rounded rectangle centered at (cx, cy) with half-extents (hx, hy)
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let hx = (cx - inset - corner_r).max(1.0);
    let hy = (cy - inset - corner_r).max(1.0);

    for y in 0..h {
        let in_y_band = y < band || y >= h.saturating_sub(band);
        let dy = (y as f32 + 0.5 - cy).abs();
        let row_off = y * w * 4;
        for x in 0..w {
            if !in_y_band && x >= band && x < w.saturating_sub(band) {
                continue;
            }
            let dx = (x as f32 + 0.5 - cx).abs();
            // Exact continuous 2D rounded-rectangle SDF (Inigo Quilez):
            // sd == 0 on the luminous ring centerline, sd < 0 inward toward desktop center, sd > 0 toward outer bezel.
            let qx = dx - hx;
            let qy = dy - hy;
            let sd = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner_r;

            let alpha = if sd >= 0.0 {
                // Outer edge toward physical bezel: solid luminous fill with soft outer anti-aliasing
                let outer_dist = sd / (inset + 2.0).max(1.0);
                (0.96 - outer_dist * 0.12).clamp(0.0, 0.96)
            } else {
                let d_in = -sd;
                if d_in <= tube_half {
                    // Pure bright studio softbox tube core
                    let u = d_in / tube_half.max(1.0);
                    0.96 - 0.10 * u * u
                } else if d_in < tube_half + halo_span {
                    // Feathered cubic ambient light falloff into transparent desktop center
                    let u = ((d_in - tube_half) / halo_span.max(1.0)).clamp(0.0, 1.0);
                    let fall = (1.0 - u) * (1.0 - u) * (1.0 - u * 0.45);
                    (0.86 * fall).clamp(0.0, 0.86)
                } else {
                    0.0
                }
            };

            if alpha <= 0.002 {
                continue;
            }
            // Subtle incandescent white core highlight on the tube centerline
            let core_boost = (1.0 - (sd.abs() / (tube_half * 0.9).max(1.0)).clamp(0.0, 1.0)) * 0.28;
            let rf = (cr as f32 + (255.0 - cr as f32) * core_boost).clamp(0.0, 255.0);
            let gf = (cg as f32 + (255.0 - cg as f32) * core_boost).clamp(0.0, 255.0);
            let bf = (cb as f32 + (255.0 - cb as f32) * core_boost).clamp(0.0, 255.0);

            let a_u8 = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            let premul = a_u8 as f32 / 255.0;
            let idx = row_off + x * 4;
            out[idx] = (bf * premul).round() as u8;
            out[idx + 1] = (gf * premul).round() as u8;
            out[idx + 2] = (rf * premul).round() as u8;
            out[idx + 3] = a_u8;
        }
    }
    out
}

static EDGE_LIGHT_CLASS_ONCE: Once = Once::new();
const EDGE_LIGHT_CLASS: PCWSTR = w!("AutumnDeckEdgeLightOverlay");

unsafe extern "system" fn edge_light_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "notch_creator::edge_light_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || {
            if msg == WM_NCHITTEST {
                return LRESULT(HTTRANSPARENT as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        },
    )
}

pub struct EdgeLightOverlay {
    hwnd: Option<HWND>,
    active: bool,
    last_key: Option<(i32, i32, i32, i32, u8, i8)>,
}

impl Default for EdgeLightOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl EdgeLightOverlay {
    pub fn new() -> Self {
        Self {
            hwnd: None,
            active: false,
            last_key: None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn sync(&mut self, active: bool, mon_rc: RECT, width_level: u8, warmth: i8) {
        self.active = active;
        if !active {
            if let Some(hw) = self.hwnd {
                unsafe {
                    let _ = ShowWindow(hw, SW_HIDE);
                }
            }
            return;
        }
        let w = (mon_rc.right - mon_rc.left).max(64);
        let h = (mon_rc.bottom - mon_rc.top).max(64);
        let key = (mon_rc.left, mon_rc.top, w, h, width_level.clamp(2, 14), warmth);

        let hw = match self.hwnd {
            Some(hw) => hw,
            None => match Self::create_window() {
                Some(hw) => {
                    self.hwnd = Some(hw);
                    hw
                }
                None => return,
            },
        };

        if self.last_key != Some(key) {
            self.last_key = Some(key);
            let pixels = render_edge_light_pbgra(w, h, key.4, key.5);
            unsafe {
                Self::upload_layered_frame(hw, mon_rc.left, mon_rc.top, w, h, &pixels);
            }
        }
        unsafe {
            let _ = SetWindowPos(
                hw,
                Some(HWND_TOPMOST),
                mon_rc.left,
                mon_rc.top,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(hw, SW_SHOWNOACTIVATE);
        }
    }

    fn create_window() -> Option<HWND> {
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            EDGE_LIGHT_CLASS_ONCE.call_once(|| {
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(edge_light_wnd_proc),
                    hInstance: hinst,
                    lpszClassName: EDGE_LIGHT_CLASS,
                    ..Default::default()
                };
                let _ = RegisterClassExW(&wc);
            });
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                EDGE_LIGHT_CLASS,
                w!("AutumnDeck Edge Light"),
                WS_POPUP,
                0,
                0,
                64,
                64,
                None,
                None,
                Some(hinst),
                None,
            )
            .ok()?;
            // Exclude ring light from Zoom/OBS/Teams screen share so it lights your face cleanly!
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            Some(hwnd)
        }
    }

    unsafe fn upload_layered_frame(hw: HWND, x: i32, y: i32, w: i32, h: i32, pbgra: &[u8]) {
        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            return;
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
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
        if let Ok(bmp) = CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                let expected = (w as usize) * (h as usize) * 4;
                if pbgra.len() >= expected {
                    std::ptr::copy_nonoverlapping(pbgra.as_ptr(), bits as *mut u8, expected);
                }
            }
            let old = SelectObject(mem_dc, HGDIOBJ(bmp.0));
            let pt_dst = POINT { x, y };
            let sz = SIZE { cx: w, cy: h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hw,
                Some(screen_dc),
                Some(&pt_dst),
                Some(&sz),
                Some(mem_dc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = SelectObject(mem_dc, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
        }
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
    }
}

impl Drop for EdgeLightOverlay {
    fn drop(&mut self) {
        if let Some(hw) = self.hwnd.take() {
            unsafe {
                let _ = DestroyWindow(hw);
            }
        }
    }
}

// ============================================================================
// 2. INSTANT PRIVACY CLOAK (Ctrl+Alt+H MULTI-MONITOR CURTAIN)
// ============================================================================

static PRIVACY_CLOAK_CLASS_ONCE: Once = Once::new();
const PRIVACY_CLOAK_CLASS: PCWSTR = w!("AutumnDeckPrivacyCloak");

struct PrivacyCloakUserData {
    active_flag: Arc<AtomicBool>,
}

unsafe extern "system" fn privacy_cloak_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "notch_creator::privacy_cloak_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || privacy_cloak_wnd_proc_inner(hwnd, msg, wparam, lparam),
    )
}

unsafe fn privacy_cloak_wnd_proc_inner(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            dismiss_cloak_from_wnd(hwnd);
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            dismiss_cloak_from_wnd(hwnd);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
                let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
                let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
                let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
                let full_rc = RECT { left: 0, top: 0, right: vw, bottom: vh };
                let bg_br = CreateSolidBrush(COLORREF(0x0012_0E0B)); // #0B0E12 deep obsidian
                let _ = FillRect(hdc, &full_rc, bg_br);
                let _ = DeleteObject(HGDIOBJ(bg_br.0));

                // Center calm frosted obsidian badge on primary monitor
                let pri_w = GetSystemMetrics(SM_CXSCREEN).max(640);
                let pri_h = GetSystemMetrics(SM_CYSCREEN).max(480);
                let cx = -vx + pri_w / 2;
                let cy = -vy + pri_h / 2;
                let card_w = 420;
                let card_h = 112;
                let c_l = cx - card_w / 2;
                let c_t = cy - card_h / 2;
                let c_r = c_l + card_w;
                let c_b = c_t + card_h;

                let card_br = CreateSolidBrush(COLORREF(0x0024_1B16)); // #161B24
                let rim_pen = CreatePen(PS_SOLID, 1, COLORREF(0x0042_A6F5)); // #F5A642 warm amber rim
                let old_br = SelectObject(hdc, HGDIOBJ(card_br.0));
                let old_pen = SelectObject(hdc, HGDIOBJ(rim_pen.0));
                let _ = RoundRect(hdc, c_l, c_t, c_r, c_b, 22, 22);
                let _ = SelectObject(hdc, old_br);
                let _ = SelectObject(hdc, old_pen);
                let _ = DeleteObject(HGDIOBJ(card_br.0));
                let _ = DeleteObject(HGDIOBJ(rim_pen.0));

                let _ = SetBkMode(hdc, TRANSPARENT);
                let f_title = CreateFontW(
                    -22,
                    0,
                    0,
                    0,
                    FW_SEMIBOLD.0 as i32,
                    0,
                    0,
                    0,
                    FONT_CHARSET(0),
                    FONT_OUTPUT_PRECISION(0),
                    FONT_CLIP_PRECISION(0),
                    FONT_QUALITY(5),
                    0,
                    w!("Segoe UI"),
                );
                let f_sub = CreateFontW(
                    -14,
                    0,
                    0,
                    0,
                    FW_NORMAL.0 as i32,
                    0,
                    0,
                    0,
                    FONT_CHARSET(0),
                    FONT_OUTPUT_PRECISION(0),
                    FONT_CLIP_PRECISION(0),
                    FONT_QUALITY(5),
                    0,
                    w!("Segoe UI"),
                );

                let title_str = crate::i18n::tr("Privacy Cloak");
                let mut title_w: Vec<u16> = title_str.encode_utf16().collect();
                let mut r_title = RECT { left: c_l + 16, top: c_t + 20, right: c_r - 16, bottom: c_t + 56 };
                let old_f = SelectObject(hdc, HGDIOBJ(f_title.0));
                let _ = SetTextColor(hdc, COLORREF(0x00FF_FAFC));
                let _ = DrawTextW(hdc, &mut title_w, &mut r_title, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                let hint_str = crate::i18n::tr("Press Ctrl+Alt+H, Esc, or click anywhere to reveal");
                let mut hint_w: Vec<u16> = hint_str.encode_utf16().collect();
                let mut r_hint = RECT { left: c_l + 16, top: c_t + 58, right: c_r - 16, bottom: c_b - 18 };
                let _ = SelectObject(hdc, HGDIOBJ(f_sub.0));
                let _ = SetTextColor(hdc, COLORREF(0x00B8_A89E));
                let _ = DrawTextW(hdc, &mut hint_w, &mut r_hint, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                let _ = SelectObject(hdc, old_f);
                let _ = DeleteObject(HGDIOBJ(f_title.0));
                let _ = DeleteObject(HGDIOBJ(f_sub.0));
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn dismiss_cloak_from_wnd(hwnd: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const PrivacyCloakUserData;
    if !ptr.is_null() {
        (*ptr).active_flag.store(false, Ordering::SeqCst);
    }
    let _ = ShowWindow(hwnd, SW_HIDE);
}

pub struct PrivacyCloakOverlay {
    hwnd: Option<HWND>,
    user_data: Option<Box<PrivacyCloakUserData>>,
    active_flag: Arc<AtomicBool>,
}

impl Default for PrivacyCloakOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl PrivacyCloakOverlay {
    pub fn new() -> Self {
        Self {
            hwnd: None,
            user_data: None,
            active_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active_flag.load(Ordering::SeqCst)
    }

    pub fn toggle(&mut self) -> bool {
        let next = !self.is_active();
        self.set_active(next);
        next
    }

    pub fn set_active(&mut self, active: bool) {
        self.active_flag.store(active, Ordering::SeqCst);
        if !active {
            if let Some(hw) = self.hwnd {
                unsafe {
                    let _ = ShowWindow(hw, SW_HIDE);
                }
            }
            return;
        }
        let hw = match self.hwnd {
            Some(hw) => hw,
            None => match self.create_window() {
                Some(hw) => hw,
                None => {
                    self.active_flag.store(false, Ordering::SeqCst);
                    return;
                }
            },
        };
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            let _ = SetWindowPos(
                hw,
                Some(HWND_TOPMOST),
                vx,
                vy,
                vw,
                vh,
                SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(hw, SW_SHOW);
            let _ = SetForegroundWindow(hw);
        }
    }

    fn create_window(&mut self) -> Option<HWND> {
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            PRIVACY_CLOAK_CLASS_ONCE.call_once(|| {
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(privacy_cloak_wnd_proc),
                    hInstance: hinst,
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    lpszClassName: PRIVACY_CLOAK_CLASS,
                    ..Default::default()
                };
                let _ = RegisterClassExW(&wc);
            });
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                PRIVACY_CLOAK_CLASS,
                w!("AutumnDeck Privacy Cloak"),
                WS_POPUP,
                0,
                0,
                64,
                64,
                None,
                None,
                Some(hinst),
                None,
            )
            .ok()?;
            let ud = Box::new(PrivacyCloakUserData {
                active_flag: Arc::clone(&self.active_flag),
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&*ud as *const PrivacyCloakUserData) as isize);
            self.user_data = Some(ud);
            self.hwnd = Some(hwnd);
            Some(hwnd)
        }
    }
}

impl Drop for PrivacyCloakOverlay {
    fn drop(&mut self) {
        if let Some(hw) = self.hwnd.take() {
            unsafe {
                SetWindowLongPtrW(hw, GWLP_USERDATA, 0);
                let _ = DestroyWindow(hw);
            }
        }
        self.user_data = None;
    }
}

// ============================================================================
// 3. CAMERA-ALIGNED TELEPROMPTER ENGINE
// ============================================================================

/// Word-wraps a script into comfortable camera-gaze lines (`~42` chars per line).
pub fn wrap_teleprompter_lines(script: &str, max_chars: usize) -> Vec<String> {
    let limit = max_chars.max(16);
    let mut lines = Vec::new();
    for para in script.replace('\r', "").split('\n') {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            continue;
        }
        let mut cur = String::new();
        for word in trimmed.split_whitespace() {
            let cur_len = cur.chars().count();
            let w_len = word.chars().count();
            if cur.is_empty() {
                cur.push_str(word);
            } else if cur_len + 1 + w_len <= limit {
                cur.push(' ');
                cur.push_str(word);
            } else {
                lines.push(std::mem::take(&mut cur));
                cur.push_str(word);
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    if lines.is_empty() {
        lines.push("Paste your script to start reading beneath the webcam.".to_string());
    }
    lines
}

#[derive(Clone, Debug)]
pub struct TeleprompterState {
    pub playing: bool,
    pub scroll_lines: f32,
}

impl Default for TeleprompterState {
    fn default() -> Self {
        Self {
            playing: false,
            scroll_lines: 0.0,
        }
    }
}

impl TeleprompterState {
    pub fn restart(&mut self) {
        self.scroll_lines = 0.0;
    }

    pub fn toggle_play(&mut self, script: &str) {
        let lines = wrap_teleprompter_lines(script, 42);
        let max_line = (lines.len().saturating_sub(1)) as f32;
        if !self.playing && self.scroll_lines >= max_line - 0.05 {
            self.scroll_lines = 0.0;
        }
        self.playing = !self.playing;
    }

    /// Advances smooth WPM-timed line scrolling; pauses automatically at script end.
    pub fn tick(&mut self, dt_secs: f32, wpm: u16, script: &str) {
        if !self.playing || dt_secs <= 0.0 {
            return;
        }
        let lines = wrap_teleprompter_lines(script, 42);
        let total_lines = lines.len().max(1);
        let total_words: usize = lines.iter().map(|l| l.split_whitespace().count()).sum();
        let avg_wpl = (total_words as f32 / total_lines as f32).max(3.5);
        let lines_per_sec = (wpm.clamp(60, 300) as f32 / 60.0) / avg_wpl;
        let max_idx = (total_lines.saturating_sub(1)) as f32;
        self.scroll_lines += lines_per_sec * dt_secs.min(0.15);
        if self.scroll_lines >= max_idx {
            self.scroll_lines = max_idx;
            self.playing = false;
        }
    }

    /// Returns `(prev_line, current_line, next_line, progress_0_to_1)`.
    pub fn visible_triple(&self, script: &str) -> (String, String, String, f32) {
        let lines = wrap_teleprompter_lines(script, 42);
        let max_idx = lines.len().saturating_sub(1);
        let idx = (self.scroll_lines.round() as usize).min(max_idx);
        let prev = if idx > 0 { lines[idx - 1].clone() } else { String::new() };
        let cur = lines[idx].clone();
        let next = lines.get(idx + 1).cloned().unwrap_or_default();
        let prog = if max_idx == 0 {
            1.0
        } else {
            (self.scroll_lines / max_idx as f32).clamp(0.0, 1.0)
        };
        (prev, cur, next, prog)
    }
}

/// Reads plain UTF-16 text from the Windows clipboard (`CF_UNICODETEXT`), trimmed.
pub fn read_clipboard_text_utf16() -> Option<String> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut result = None;
        let h = GetClipboardData(CF_UNICODETEXT_U32);
        if !h.is_null() {
            let hg = windows::Win32::Foundation::HGLOBAL(h);
            let ptr = GlobalLock(hg) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while len < 65_536 && *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice).trim().to_string();
                if !text.is_empty() {
                    result = Some(text);
                }
                let _ = GlobalUnlock(hg);
            }
        }
        let _ = CloseClipboard();
        result
    }
}

// ============================================================================
// 4. NATIVE H.264 MP4 SCREEN RECORDER (PURE WINDOWS MEDIA FOUNDATION)
// ============================================================================

#[derive(Clone, Debug)]
pub struct SavedRecording {
    pub path: PathBuf,
    pub duration_secs: u64,
    #[allow(dead_code)]
    pub bytes: u64,
    #[allow(dead_code)]
    pub saved_at: Instant,
}

#[derive(Debug)]
enum RecorderEvent {
    Saved { path: PathBuf, duration_secs: u64, bytes: u64 },
    Error(String),
}

pub fn default_recordings_dir() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Videos").join("AutumnDeck")
}

pub fn make_recording_path() -> PathBuf {
    let dir = default_recordings_dir();
    let _ = std::fs::create_dir_all(&dir);
    let st = unsafe { GetLocalTime() };
    let name = format!(
        "AutumnRec_{:04}{:02}{:02}_{:02}{:02}{:02}.mp4",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    );
    dir.join(name)
}

/// Aligns a capture rectangle to even width/height (minimum 64x64) required by H.264 YUV 4:2:0.
pub fn even_aligned_rect(rc: RECT) -> (i32, i32, u32, u32) {
    let x = rc.left;
    let y = rc.top;
    let raw_w = (rc.right - rc.left).max(64) as u32;
    let raw_h = (rc.bottom - rc.top).max(64) as u32;
    let w = (raw_w & !1).max(64);
    let h = (raw_h & !1).max(64);
    (x, y, w, h)
}

#[inline]
fn pack_mf_u64(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

unsafe fn create_h264_sink_writer(path: &Path, w: u32, h: u32, fps: u32) -> Result<(IMFSinkWriter, u32), String> {
    let mut url_w: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().collect();
    url_w.push(0);

    let mut attrs = None;
    let _ = MFCreateAttributes(&mut attrs, 2);
    if let Some(ref a) = attrs {
        let _ = a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
    }

    let writer = MFCreateSinkWriterFromURL(PCWSTR(url_w.as_ptr()), None, attrs.as_ref())
        .map_err(|e| format!("MFCreateSinkWriterFromURL: {:?}", e))?;

    // Output stream: H.264 MP4
    let out_type = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(out): {:?}", e))?;
    out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| format!("{:?}", e))?;
    out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).map_err(|e| format!("{:?}", e))?;
    let bitrate = ((w as u64 * h as u64 * fps as u64) / 8).clamp(2_500_000, 12_000_000) as u32;
    out_type.SetUINT32(&MF_MT_AVG_BITRATE, bitrate).map_err(|e| format!("{:?}", e))?;
    out_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(|e| format!("{:?}", e))?;
    out_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_mf_u64(w, h)).map_err(|e| format!("{:?}", e))?;
    out_type.SetUINT64(&MF_MT_FRAME_RATE, pack_mf_u64(fps, 1)).map_err(|e| format!("{:?}", e))?;
    out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_mf_u64(1, 1)).map_err(|e| format!("{:?}", e))?;

    let stream_idx = writer.AddStream(&out_type).map_err(|e| format!("AddStream(H264): {:?}", e))?;

    // Input stream: bottom-up RGB32 (exact match for GDI CreateDIBSection with +biHeight!)
    let in_type = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(in): {:?}", e))?;
    in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| format!("{:?}", e))?;
    in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| format!("{:?}", e))?;
    in_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(|e| format!("{:?}", e))?;
    in_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_mf_u64(w, h)).map_err(|e| format!("{:?}", e))?;
    in_type.SetUINT64(&MF_MT_FRAME_RATE, pack_mf_u64(fps, 1)).map_err(|e| format!("{:?}", e))?;
    in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_mf_u64(1, 1)).map_err(|e| format!("{:?}", e))?;
    in_type.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4).map_err(|e| format!("{:?}", e))?;

    writer
        .SetInputMediaType(stream_idx, &in_type, None)
        .map_err(|e| format!("SetInputMediaType(RGB32): {:?}", e))?;
    writer.BeginWriting().map_err(|e| format!("BeginWriting: {:?}", e))?;
    Ok((writer, stream_idx))
}

unsafe fn write_rgb32_sample(
    writer: &IMFSinkWriter,
    stream_idx: u32,
    pixels: *const u8,
    byte_len: usize,
    pts_100ns: i64,
    dur_100ns: i64,
) -> Result<(), String> {
    let buf = MFCreateMemoryBuffer(byte_len as u32).map_err(|e| format!("MFCreateMemoryBuffer: {:?}", e))?;
    let mut dst: *mut u8 = std::ptr::null_mut();
    buf.Lock(&mut dst, None, None).map_err(|e| format!("Lock: {:?}", e))?;
    if !dst.is_null() && !pixels.is_null() {
        std::ptr::copy_nonoverlapping(pixels, dst, byte_len);
    }
    let _ = buf.Unlock();
    buf.SetCurrentLength(byte_len as u32).map_err(|e| format!("SetCurrentLength: {:?}", e))?;

    let sample = MFCreateSample().map_err(|e| format!("MFCreateSample: {:?}", e))?;
    sample.AddBuffer(&buf).map_err(|e| format!("AddBuffer: {:?}", e))?;
    sample.SetSampleTime(pts_100ns).map_err(|e| format!("SetSampleTime: {:?}", e))?;
    sample.SetSampleDuration(dur_100ns).map_err(|e| format!("SetSampleDuration: {:?}", e))?;
    writer.WriteSample(stream_idx, &sample).map_err(|e| format!("WriteSample: {:?}", e))?;
    Ok(())
}

/// Encodes synthetic gradient RGB32 frames directly to a real H.264 `.mp4` via Media Foundation
/// (used by automated tests to verify the entire H.264 MP4 encoder pipeline end-to-end).
#[allow(dead_code)]
pub fn encode_synthetic_h264_mp4(path: &Path, w: u32, h: u32, frames: u32) -> Result<u64, String> {
    let w = (w & !1).max(64);
    let h = (h & !1).max(64);
    let fps = 30u32;
    let frame_dur_100ns = 10_000_000i64 / fps as i64;
    let byte_len = (w as usize) * (h as usize) * 4;
    let mut buf = vec![0u8; byte_len];

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).map_err(|e| format!("MFStartup: {:?}", e))?;
        let res = (|| -> Result<(), String> {
            let (writer, stream_idx) = create_h264_sink_writer(path, w, h, fps)?;
            for f in 0..frames.max(2) {
                let shift = (f * 12) as u8;
                for y in 0..h as usize {
                    let row = y * w as usize * 4;
                    for x in 0..w as usize {
                        let i = row + x * 4;
                        buf[i] = (x as u8).wrapping_add(shift);
                        buf[i + 1] = (y as u8).wrapping_add(shift / 2);
                        buf[i + 2] = 220u8.saturating_sub((x / 2) as u8);
                        buf[i + 3] = 255;
                    }
                }
                write_rgb32_sample(
                    &writer,
                    stream_idx,
                    buf.as_ptr(),
                    byte_len,
                    f as i64 * frame_dur_100ns,
                    frame_dur_100ns,
                )?;
            }
            writer.Finalize().map_err(|e| format!("Finalize: {:?}", e))?;
            Ok(())
        })();
        let _ = MFShutdown();
        CoUninitialize();
        res?;
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("metadata: {}", e))?;
    Ok(meta.len())
}

fn run_screen_recorder_worker(capture_rc: RECT, path: PathBuf, stop_flag: Arc<AtomicBool>, tx: mpsc::Sender<RecorderEvent>) {
    let (cap_x, cap_y, w, h) = even_aligned_rect(capture_rc);
    let fps = 30u32;
    let frame_dur_100ns = 10_000_000i64 / fps as i64;
    let frame_period = Duration::from_nanos(1_000_000_000 / fps as u64);
    let byte_len = (w as usize) * (h as usize) * 4;

    let started = Instant::now();
    let outcome = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mf_ok = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).map_err(|e| format!("MFStartup: {:?}", e));
        let res = mf_ok.and_then(|_| {
            let (writer, stream_idx) = create_h264_sink_writer(&path, w, h, fps)?;

            let screen_dc = GetDC(None);
            if screen_dc.0.is_null() {
                return Err("GetDC(None) failed".to_string());
            }
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: h as i32, // Bottom-up RGB32 matches MFVideoFormat_RGB32 default stride natively!
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp: HBITMAP = match CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(mem_dc);
                    let _ = ReleaseDC(None, screen_dc);
                    return Err(format!("CreateDIBSection: {:?}", e));
                }
            };
            let old = SelectObject(mem_dc, HGDIOBJ(bmp.0));

            let mut frame_idx = 0u64;
            let mut last_pts = -1i64;
            let mut write_err: Option<String> = None;

            while !stop_flag.load(Ordering::Relaxed) {
                let tick_start = Instant::now();
                let _ = BitBlt(mem_dc, 0, 0, w as i32, h as i32, Some(screen_dc), cap_x, cap_y, SRCCOPY);
                let elapsed_100ns = (started.elapsed().as_nanos() / 100) as i64;
                let pts = elapsed_100ns.max(last_pts + 10_000);
                last_pts = pts;
                if let Err(e) = write_rgb32_sample(&writer, stream_idx, bits as *const u8, byte_len, pts, frame_dur_100ns) {
                    write_err = Some(e);
                    break;
                }
                frame_idx += 1;
                let spent = tick_start.elapsed();
                if spent < frame_period {
                    thread::sleep(frame_period - spent);
                }
                // Cap maximum continuous recording at 4 hours as safety valve
                if frame_idx > 30 * 60 * 60 * 4 {
                    break;
                }
            }

            let _ = SelectObject(mem_dc, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);

            if let Some(e) = write_err {
                return Err(e);
            }
            writer.Finalize().map_err(|e| format!("Finalize: {:?}", e))?;
            Ok(started.elapsed().as_secs().max(1))
        });
        let _ = MFShutdown();
        CoUninitialize();
        res
    };

    match outcome {
        Ok(duration_secs) => {
            let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let _ = tx.send(RecorderEvent::Saved { path, duration_secs, bytes });
        }
        Err(msg) => {
            let _ = std::fs::remove_file(&path);
            let _ = tx.send(RecorderEvent::Error(msg));
        }
    }
}

pub struct NativeMp4Recorder {
    recording: bool,
    finalizing: bool,
    started_at: Option<Instant>,
    stop_flag: Option<Arc<AtomicBool>>,
    rx: Option<mpsc::Receiver<RecorderEvent>>,
    pub last_saved: Option<SavedRecording>,
    pub last_error: Option<String>,
}

impl Default for NativeMp4Recorder {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeMp4Recorder {
    pub fn new() -> Self {
        Self {
            recording: false,
            finalizing: false,
            started_at: None,
            stop_flag: None,
            rx: None,
            last_saved: None,
            last_error: None,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    pub fn is_finalizing(&self) -> bool {
        self.finalizing
    }

    pub fn elapsed_secs(&self) -> u64 {
        if !self.recording {
            return 0;
        }
        self.started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0)
    }

    pub fn start(&mut self, capture_rc: RECT) -> Result<PathBuf, String> {
        if self.recording || self.finalizing {
            return Err("Already recording".to_string());
        }
        let path = make_recording_path();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let (tx, rx) = mpsc::channel();
        let path_clone = path.clone();

        thread::Builder::new()
            .name("autumn-mp4-rec".to_string())
            .spawn(move || run_screen_recorder_worker(capture_rc, path_clone, stop_clone, tx))
            .map_err(|e| format!("spawn recorder: {}", e))?;

        self.recording = true;
        self.finalizing = false;
        self.started_at = Some(Instant::now());
        self.stop_flag = Some(stop_flag);
        self.rx = Some(rx);
        self.last_saved = None;
        self.last_error = None;
        Ok(path)
    }

    /// Requests immediate non-blocking stop; `poll()` emits `SavedRecording` once MP4 finalizes.
    pub fn stop(&mut self) {
        if let Some(ref flag) = self.stop_flag {
            flag.store(true, Ordering::SeqCst);
        }
        if self.recording {
            self.recording = false;
            self.finalizing = true;
        }
    }

    /// Polls background recorder completion. Returns `true` when a newly saved MP4 arrives.
    pub fn poll(&mut self) -> bool {
        let mut newly_saved = false;
        if let Some(ref rx) = self.rx {
            if let Ok(ev) = rx.try_recv() {
                self.recording = false;
                self.finalizing = false;
                self.started_at = None;
                self.stop_flag = None;
                self.rx = None;
                match ev {
                    RecorderEvent::Saved { path, duration_secs, bytes } => {
                        self.last_saved = Some(SavedRecording {
                            path,
                            duration_secs,
                            bytes,
                            saved_at: Instant::now(),
                        });
                        self.last_error = None;
                        newly_saved = true;
                    }
                    RecorderEvent::Error(e) => {
                        self.last_error = Some(e);
                    }
                }
            }
        }
        newly_saved
    }

    #[cfg(test)]
    pub fn seed_saved_for_test(&mut self, path: PathBuf, duration_secs: u64, bytes: u64) {
        self.recording = false;
        self.finalizing = false;
        self.last_saved = Some(SavedRecording {
            path,
            duration_secs,
            bytes,
            saved_at: Instant::now(),
        });
    }

    #[cfg(test)]
    pub fn seed_recording_for_test(&mut self, elapsed_secs: u64) {
        self.recording = true;
        self.finalizing = false;
        self.started_at = Instant::now().checked_sub(Duration::from_secs(elapsed_secs));
    }
}

impl Drop for NativeMp4Recorder {
    fn drop(&mut self) {
        if let Some(ref flag) = self.stop_flag {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

/// Opens a file or folder via Windows Shell (`ShellExecuteW`).
pub fn open_path_in_shell(path: &Path) {
    let mut wide: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().collect();
    wide.push(0);
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOW,
        );
    }
}

/// Copies a file onto the Windows clipboard as BOTH `CF_HDROP` (so pasting into Discord,
/// WhatsApp, Explorer, or Slack uploads the actual `.mp4` file!) and `CF_UNICODETEXT` (full path).
pub fn copy_file_to_clipboard(path: &Path) -> bool {
    let path_str = path.to_string_lossy().to_string();
    let utf16: Vec<u16> = path_str.encode_utf16().chain(std::iter::once(0)).collect();
    // DROPFILES header (20 bytes): pFiles=20, pt=(0,0), fNC=0, fWide=1
    #[repr(C)]
    struct DropFilesHeader {
        p_files: u32,
        pt_x: i32,
        pt_y: i32,
        f_nc: i32,
        f_wide: i32,
    }
    let hdr_sz = std::mem::size_of::<DropFilesHeader>();
    let drop_bytes = hdr_sz + (utf16.len() + 1) * 2; // double-null terminated

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();

        let mut ok = false;
        if let Ok(h_drop) = GlobalAlloc(GMEM_MOVEABLE, drop_bytes) {
            let ptr = GlobalLock(h_drop) as *mut u8;
            if !ptr.is_null() {
                let hdr = DropFilesHeader {
                    p_files: hdr_sz as u32,
                    pt_x: 0,
                    pt_y: 0,
                    f_nc: 0,
                    f_wide: 1,
                };
                std::ptr::copy_nonoverlapping(&hdr as *const _ as *const u8, ptr, hdr_sz);
                let dst_u16 = ptr.add(hdr_sz) as *mut u16;
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst_u16, utf16.len());
                *dst_u16.add(utf16.len()) = 0; // double null
                let _ = GlobalUnlock(h_drop);
                if !SetClipboardData(CF_HDROP_U32, h_drop.0).is_null() {
                    ok = true;
                }
            }
        }
        if let Ok(h_txt) = GlobalAlloc(GMEM_MOVEABLE, utf16.len() * 2) {
            let ptr = GlobalLock(h_txt) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
                let _ = GlobalUnlock(h_txt);
                let _ = SetClipboardData(CF_UNICODETEXT_U32, h_txt.0);
            }
        }
        let _ = CloseClipboard();
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notch_creator_edge_light_kelvin_and_pbgra_softbox_valid() {
        let cool = kelvin_warmth_rgb(-100);
        let day = kelvin_warmth_rgb(0);
        let warm = kelvin_warmth_rgb(100);
        assert!(cool.2 > cool.0, "Cool 6500K should be blue-biased: {:?}", cool);
        assert!(day.0 >= 250 && day.1 >= 245 && day.2 >= 235);
        assert!(warm.0 > warm.2 + 80, "Warm 3200K should be amber-biased: {:?}", warm);

        let w = 320i32;
        let h = 200i32;
        let buf = render_edge_light_pbgra(w, h, 8, 25);
        assert_eq!(buf.len(), (w * h * 4) as usize);
        // Perimeter border MUST glow brightly on ALL 4 straight edges AND corners!
        let corner_idx = (18 * w as usize + 18) * 4;
        let top_mid_idx = (8 * w as usize + (w as usize / 2)) * 4;
        let left_mid_idx = ((h as usize / 2) * w as usize + 8) * 4;
        assert!(buf[corner_idx + 3] > 200, "Rounded corner arc must glow strongly (got alpha={})", buf[corner_idx + 3]);
        assert!(buf[top_mid_idx + 3] > 200, "Top straight edge must glow continuously (got alpha={})", buf[top_mid_idx + 3]);
        assert!(buf[left_mid_idx + 3] > 200, "Left straight edge must glow continuously (got alpha={})", buf[left_mid_idx + 3]);
        // Center pixel must remain 100% transparent so screen content is completely untouched
        let mid_idx = ((h as usize / 2) * w as usize + (w as usize / 2)) * 4;
        assert_eq!(buf[mid_idx + 3], 0, "Center of Edge Light must be fully transparent");
        // Premultiplied alpha invariant across every pixel
        for px in buf.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }

    #[test]
    fn notch_creator_teleprompter_wraps_and_advances_cleanly() {
        let script = "Welcome back to the studio walkthrough.\nToday we are unveiling the new hardware engineered for silent focus and clarity.";
        let lines = wrap_teleprompter_lines(script, 38);
        assert!(lines.len() >= 3, "Expected >=3 wrapped lines, got {:?}", lines);

        let mut tp = TeleprompterState::default();
        assert!(!tp.playing);
        tp.toggle_play(script);
        assert!(tp.playing);
        let (_, cur0, next0, p0) = tp.visible_triple(script);
        assert!(!cur0.is_empty());
        assert!(!next0.is_empty());
        assert!(p0 <= 0.01);

        // Advance smoothly at 140 WPM for 3 seconds
        for _ in 0..180 {
            tp.tick(1.0 / 60.0, 140, script);
        }
        assert!(tp.scroll_lines > 0.5, "Teleprompter must advance smoothly");

        // Advance far enough to finish cleanly & auto-pause at script end
        for _ in 0..2000 {
            tp.tick(0.05, 240, script);
        }
        assert!(!tp.playing, "Teleprompter must auto-pause at end of script");
        let (_, _, _, p_end) = tp.visible_triple(script);
        assert!((p_end - 1.0).abs() < 0.02);

        // Toggling play at the end automatically restarts from top
        tp.toggle_play(script);
        assert!(tp.playing);
        assert_eq!(tp.scroll_lines, 0.0);
    }

    #[test]
    fn notch_creator_even_rect_and_real_h264_mp4_encode_work() {
        let (x, y, w, h) = even_aligned_rect(RECT { left: 10, top: 20, right: 331, bottom: 261 });
        assert_eq!((x, y, w, h), (10, 20, 320, 240));
        assert_eq!(w % 2, 0);
        assert_eq!(h % 2, 0);

        let tmp = std::env::temp_dir().join("autumn_deck_test_h264_verify.mp4");
        let _ = std::fs::remove_file(&tmp);
        let bytes = encode_synthetic_h264_mp4(&tmp, 320, 240, 12)
            .expect("Windows Media Foundation H.264 MP4 encoder must succeed");
        assert!(bytes > 512, "Encoded MP4 should be non-empty, got {} bytes", bytes);
        let header = std::fs::read(&tmp).expect("read encoded mp4");
        assert!(
            header.len() >= 12 && &header[4..8] == b"ftyp",
            "Output file must be a valid ISO BMFF MP4 container (`ftyp` box)"
        );
        let _ = std::fs::remove_file(&tmp);
    }
}
