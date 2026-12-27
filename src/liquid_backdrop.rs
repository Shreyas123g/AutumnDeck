use std::ffi::c_void;
use std::mem::size_of;
use std::sync::{mpsc, Arc, Condvar, Mutex, Once};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{h, s, w, GUID, HSTRING, IUnknown, Interface, PCWSTR, Result as WinResult};
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBackdropBrush, CompositionBrush, CompositionEffectSourceParameter,
    CompositionGeometricClip, CompositionRoundedRectangleGeometry, Compositor, SpriteVisual,
};
use windows::Win32::Foundation::{E_INVALIDARG, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::{CLSID_D2D1GaussianBlur, CLSID_D2D1Saturation};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_BORDER_COLOR,
    DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl, GRAPHICS_EFFECT_PROPERTY_MAPPING,
    GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_SINGLETHREADED};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    BeginDeferWindowPos, CreateWindowExW, DefWindowProcW, DeferWindowPos, DestroyWindow,
    DispatchMessageW, EndDeferWindowPos, GetMessageW, PostThreadMessageW, RegisterClassExW,
    SetWindowPos, ShowWindow, TranslateMessage, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOREDRAW,
    SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, WM_APP, WM_ERASEBKGND,
    WM_NCHITTEST, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_numerics::Vector2;

const ACRYLIC_BACKDROP_CLASS: PCWSTR = w!("AutumnDeckGlassAcrylicWnd");
const COMP_BACKDROP_CLASS: PCWSTR = w!("AutumnDeckCompGlassWnd");
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
const ACCENT_ENABLE_HOSTBACKDROP: u32 = 5;
const WCA_ACCENT_POLICY: u32 = 19;
const DWMWA_COLOR_NONE_U32: u32 = 0xFFFFFFFE;
const MAX_ACRYLIC_PILLS: usize = 4;
const WM_APP_COMP_WAKE: u32 = WM_APP + 77;

/// Controls which Windows 11 DWM / GPU Composition backdrop sits behind a glass dock/bar:
/// - `LiquidGlass { blur_sigma_x10, sat_pct }`: authentic Apple macOS Tahoe 26 / Sequoia 15 /
///   VisionOS real-time GPU `Windows.UI.Composition` `HostBackdropBrush -> D2D1GaussianBlur ->
///   D2D1Saturation` clipped with an anti-aliased `CompositionRoundedRectangleGeometry` at the
///   exact capsule radius (ZERO Windows 11 Acrylic milky luminosity washout, 100% live 60/120Hz!).
/// - `ClearBlur`: neutral low-alpha rounded DWM blur fallback (zero white Acrylic luminosity wash).
/// - `FrostedAcrylic`: hardware rounded-corner `ACCENT_ENABLE_ACRYLICBLURBEHIND` ramping smoothly
///   from light glass through rich satin frost for non-macOS themes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BackdropBlurStyle {
    LiquidGlass { blur_sigma_x10: u16, sat_pct: u16 },
    ClearBlur,
    FrostedAcrylic,
}

static REGISTER_ONCE: Once = Once::new();
static REGISTER_COMP_ONCE: Once = Once::new();

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> i32;

#[repr(C)]
struct DispatcherQueueOptions {
    dw_size: u32,
    thread_type: i32,
    apartment_type: i32,
}

type CreateDispatcherQueueControllerFn =
    unsafe extern "system" fn(DispatcherQueueOptions, *mut *mut c_void) -> windows::core::HRESULT;

unsafe extern "system" fn acrylic_backdrop_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    crate::diagnostics::guard_ffi(
        "liquid_backdrop::acrylic_backdrop_wnd_proc",
        || DefWindowProcW(hwnd, msg, wparam, lparam),
        || {
            // CRITICAL: Always return HTTRANSPARENT (-1) so backdrop blur windows can NEVER eat mouse clicks
            // over desktop icons, app title bars, or status bars!
            if msg == WM_NCHITTEST {
                return LRESULT(-1);
            }
            if msg == WM_ERASEBKGND {
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        },
    )
}

pub fn register_liquid_backdrop_class(hinst: HINSTANCE) {
    REGISTER_ONCE.call_once(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(acrylic_backdrop_wnd_proc),
            hInstance: hinst,
            lpszClassName: ACRYLIC_BACKDROP_CLASS,
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
    });
}

fn register_comp_backdrop_class(hinst: HINSTANCE) {
    REGISTER_COMP_ONCE.call_once(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(acrylic_backdrop_wnd_proc),
            hInstance: hinst,
            lpszClassName: COMP_BACKDROP_CLASS,
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
    });
}

// =================================================================================================
// Pure-Rust WinRT/COM D2D1 Effect Interop (ZERO Win2D / ZERO external DLLs!)
// Chains `HostBackdropBrush -> CLSID_D2D1GaussianBlur -> CLSID_D2D1Saturation` directly inside
// Windows 11's GPU `Windows.UI.Composition` compositor for authentic Apple CABackdropLayer optics.
// =================================================================================================

#[windows_core::implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct D2dGaussianBlurEffect {
    name: Mutex<HSTRING>,
    blur_sigma: f32,
    source: IGraphicsEffectSource,
}

impl IGraphicsEffectSource_Impl for D2dGaussianBlurEffect_Impl {}

impl IGraphicsEffect_Impl for D2dGaussianBlurEffect_Impl {
    fn Name(&self) -> WinResult<HSTRING> {
        Ok(self
            .name
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| HSTRING::from("GaussianBlur")))
    }

    fn SetName(&self, name: &HSTRING) -> WinResult<()> {
        if let Ok(mut g) = self.name.lock() {
            *g = name.clone();
        }
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for D2dGaussianBlurEffect_Impl {
    fn GetEffectId(&self) -> WinResult<GUID> {
        Ok(CLSID_D2D1GaussianBlur)
    }

    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> WinResult<()> {
        let prop = unsafe { name.to_string().unwrap_or_default() };
        let idx = match prop.as_str() {
            "BlurAmount" | "StandardDeviation" => 0u32,
            "Optimization" => 1u32,
            "BorderMode" => 2u32,
            _ => return Err(E_INVALIDARG.into()),
        };
        unsafe {
            if !index.is_null() {
                *index = idx;
            }
            if !mapping.is_null() {
                *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
            }
        }
        Ok(())
    }

    fn GetPropertyCount(&self) -> WinResult<u32> {
        Ok(3)
    }

    fn GetProperty(&self, index: u32) -> WinResult<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingle(self.blur_sigma)?.cast(),
            // D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED = 1
            1 => PropertyValue::CreateUInt32(1)?.cast(),
            // D2D1_BORDER_MODE_HARD = 1 (eliminates translucent border halo bleeding)
            2 => PropertyValue::CreateUInt32(1)?.cast(),
            _ => Err(E_INVALIDARG.into()),
        }
    }

    fn GetSource(&self, index: u32) -> WinResult<IGraphicsEffectSource> {
        if index == 0 {
            Ok(self.source.clone())
        } else {
            Err(E_INVALIDARG.into())
        }
    }

    fn GetSourceCount(&self) -> WinResult<u32> {
        Ok(1)
    }
}

#[windows_core::implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct D2dSaturationEffect {
    name: Mutex<HSTRING>,
    saturation: f32,
    source: IGraphicsEffectSource,
}

impl IGraphicsEffectSource_Impl for D2dSaturationEffect_Impl {}

impl IGraphicsEffect_Impl for D2dSaturationEffect_Impl {
    fn Name(&self) -> WinResult<HSTRING> {
        Ok(self
            .name
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| HSTRING::from("Saturation")))
    }

    fn SetName(&self, name: &HSTRING) -> WinResult<()> {
        if let Ok(mut g) = self.name.lock() {
            *g = name.clone();
        }
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for D2dSaturationEffect_Impl {
    fn GetEffectId(&self) -> WinResult<GUID> {
        Ok(CLSID_D2D1Saturation)
    }

    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> WinResult<()> {
        let prop = unsafe { name.to_string().unwrap_or_default() };
        if prop == "Saturation" {
            unsafe {
                if !index.is_null() {
                    *index = 0;
                }
                if !mapping.is_null() {
                    *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
                }
            }
            Ok(())
        } else {
            Err(E_INVALIDARG.into())
        }
    }

    fn GetPropertyCount(&self) -> WinResult<u32> {
        Ok(1)
    }

    fn GetProperty(&self, index: u32) -> WinResult<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingle(self.saturation)?.cast(),
            _ => Err(E_INVALIDARG.into()),
        }
    }

    fn GetSource(&self, index: u32) -> WinResult<IGraphicsEffectSource> {
        if index == 0 {
            Ok(self.source.clone())
        } else {
            Err(E_INVALIDARG.into())
        }
    }

    fn GetSourceCount(&self) -> WinResult<u32> {
        Ok(1)
    }
}

fn build_liquid_glass_brush(
    compositor: &Compositor,
    host_backdrop: &CompositionBackdropBrush,
    blur_sigma_x10: u16,
    sat_pct: u16,
) -> WinResult<CompositionBrush> {
    let src_param = CompositionEffectSourceParameter::Create(h!("Backdrop"))?;
    let src_iface: IGraphicsEffectSource = src_param.cast()?;
    let sigma = (blur_sigma_x10 as f32 / 10.0).clamp(1.0, 48.0);
    let blur: IGraphicsEffect = D2dGaussianBlurEffect {
        name: Mutex::new(HSTRING::from("GaussianBlur")),
        blur_sigma: sigma,
        source: src_iface,
    }
    .into();

    let sat = (sat_pct as f32 / 100.0).clamp(0.0, 2.0);
    // Try chained GaussianBlur -> Saturation first (true Apple CABackdropLayer vibrancy!),
    // gracefully falling back to pure GaussianBlur if Saturation isn't supported on an older driver.
    let try_graph = |root_eff: &IGraphicsEffect| -> WinResult<CompositionBrush> {
        let factory = compositor.CreateEffectFactory(root_eff)?;
        let brush = factory.CreateBrush()?;
        brush.SetSourceParameter(h!("Backdrop"), host_backdrop)?;
        brush.cast()
    };

    if (sat - 1.0).abs() > 0.02 {
        if let Ok(blur_as_src) = blur.cast::<IGraphicsEffectSource>() {
            let sat_eff: IGraphicsEffect = D2dSaturationEffect {
                name: Mutex::new(HSTRING::from("Saturation")),
                saturation: sat,
                source: blur_as_src,
            }
            .into();
            if let Ok(br) = try_graph(&sat_eff) {
                return Ok(br);
            }
        }
    }
    try_graph(&blur)
}

enum CompCmd {
    Sync {
        owner_fg_raw: isize,
        pills: Vec<AcrylicPillRect>,
        blur_sigma_x10: u16,
        sat_pct: u16,
        ack: Option<Arc<(Mutex<Option<bool>>, Condvar)>>,
    },
    EnsureBehind {
        owner_fg_raw: isize,
    },
    Hide,
    Shutdown,
}

struct CompPillSlot {
    hwnd: HWND,
    _target: DesktopWindowTarget,
    visual: SpriteVisual,
    rounded_geo: CompositionRoundedRectangleGeometry,
    _clip: CompositionGeometricClip,
    shown: bool,
    last_rect: RECT,
    last_rad_x10: i32,
}

struct CompWorkerState {
    hinst: HINSTANCE,
    compositor: Compositor,
    desktop_interop: ICompositorDesktopInterop,
    host_backdrop: CompositionBackdropBrush,
    active_brush: Option<CompositionBrush>,
    brush_key: (u16, u16),
    slots: Vec<CompPillSlot>,
    last_owner_raw: isize,
}

impl CompWorkerState {
    unsafe fn create_slot(&self) -> Option<CompPillSlot> {
        register_comp_backdrop_class(self.hinst);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE,
            COMP_BACKDROP_CLASS,
            w!("AutumnDeck Liquid Glass Blur"),
            WS_POPUP,
            0,
            0,
            16,
            16,
            None,
            None,
            Some(self.hinst),
            None,
        )
        .ok()?;
        if hwnd.0.is_null() {
            return None;
        }
        // CRITICAL Windows 11 DWM requirement:
        // Without `DWMWA_USE_HOSTBACKDROPBRUSH = TRUE` (attribute 17), DWM blocks Win32 HWNDs from
        // sampling the desktop behind them via `Compositor::CreateHostBackdropBrush()` and renders
        // PURE SOLID BLACK `(0, 0, 0)` inside the composition clip!
        let use_host_backdrop: i32 = 1;
        let mut host_backdrop_ok = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            (&use_host_backdrop as *const i32) as *const c_void,
            size_of::<i32>() as u32,
        )
        .is_ok();
        if !host_backdrop_ok {
            // Windows 10 (1803+) fallback: enable host backdrop via WCA ACCENT_ENABLE_HOSTBACKDROP (5)
            if let Some(swca) = GetModuleHandleW(w!("user32.dll"))
                .ok()
                .and_then(|m| GetProcAddress(m, s!("SetWindowCompositionAttribute")))
                .map(|addr| std::mem::transmute::<_, SetWindowCompositionAttributeFn>(addr))
            {
                let mut policy = AccentPolicy {
                    accent_state: ACCENT_ENABLE_HOSTBACKDROP,
                    accent_flags: 0,
                    gradient_color: 0,
                    animation_id: 0,
                };
                let mut data = WindowCompositionAttribData {
                    attrib: WCA_ACCENT_POLICY,
                    pv_data: (&mut policy as *mut AccentPolicy) as *mut c_void,
                    cb_data: size_of::<AccentPolicy>(),
                };
                host_backdrop_ok = swca(hwnd, &mut data) != 0;
            }
        }
        if !host_backdrop_ok {
            let _ = DestroyWindow(hwnd);
            return None;
        }
        // Extend glass sheet into client area & disable DWM border so zero dark window frame bleeds in
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&DWMWA_COLOR_NONE_U32 as *const u32) as *const c_void,
            4,
        );
        // Official Win32 Desktop Composition interop requires `isTopmost = true` for HostBackdropBrush
        let target = match self.desktop_interop.CreateDesktopWindowTarget(hwnd, true) {
            Ok(t) => t,
            Err(_) => {
                let _ = DestroyWindow(hwnd);
                return None;
            }
        };
        let Ok(visual) = self.compositor.CreateSpriteVisual() else {
            let _ = DestroyWindow(hwnd);
            return None;
        };
        let Ok(rounded_geo) = self.compositor.CreateRoundedRectangleGeometry() else {
            let _ = DestroyWindow(hwnd);
            return None;
        };
        let Ok(clip) = self.compositor.CreateGeometricClipWithGeometry(&rounded_geo) else {
            let _ = DestroyWindow(hwnd);
            return None;
        };
        let _ = visual.SetClip(&clip);
        let _ = visual.SetSize(Vector2 { X: 16.0, Y: 16.0 });
        if let Some(ref br) = self.active_brush {
            let _ = visual.SetBrush(br);
        }
        if target.SetRoot(&visual).is_err() {
            let _ = DestroyWindow(hwnd);
            return None;
        }
        Some(CompPillSlot {
            hwnd,
            _target: target,
            visual,
            rounded_geo,
            _clip: clip,
            shown: false,
            last_rect: RECT::default(),
            last_rad_x10: -1,
        })
    }

    unsafe fn handle_sync(
        &mut self,
        owner_fg_raw: isize,
        pills: &[AcrylicPillRect],
        blur_sigma_x10: u16,
        sat_pct: u16,
    ) -> bool {
        let count = pills.len().min(MAX_ACRYLIC_PILLS);
        if count == 0 || owner_fg_raw == 0 {
            self.hide_all();
            return false;
        }
        let owner_hw = HWND(owner_fg_raw as *mut c_void);

        let key = (blur_sigma_x10, sat_pct);
        let mut brush_updated = false;
        if self.active_brush.is_none() || self.brush_key != key {
            if let Ok(br) = build_liquid_glass_brush(
                &self.compositor,
                &self.host_backdrop,
                blur_sigma_x10,
                sat_pct,
            ) {
                self.active_brush = Some(br);
                self.brush_key = key;
                brush_updated = true;
            }
        }
        let Some(ref br) = self.active_brush else {
            self.hide_all();
            return false;
        };

        while self.slots.len() < count {
            if let Some(slot) = self.create_slot() {
                self.slots.push(slot);
            } else {
                break;
            }
        }
        let active = count.min(self.slots.len());
        if active == 0 {
            self.hide_all();
            return false;
        }
        for slot in &mut self.slots[active..] {
            if slot.shown {
                let _ = ShowWindow(slot.hwnd, SW_HIDE);
                slot.shown = false;
            }
        }

        let owner_changed = self.last_owner_raw != owner_fg_raw;
        for (i, pill) in pills[..active].iter().enumerate() {
            let slot = &mut self.slots[i];
            if brush_updated {
                let _ = slot.visual.SetBrush(br);
            }
            let rc = pill.screen_rect;
            let w = (rc.right - rc.left).max(4);
            let h = (rc.bottom - rc.top).max(4);
            let wf = w as f32;
            let hf = h as f32;
            let rad = if pill.rounded {
                let raw = if pill.radius_px > 0.5 {
                    pill.radius_px
                } else {
                    (wf.min(hf) * 0.36).clamp(8.0, 24.0)
                };
                raw.clamp(0.0, wf.min(hf) * 0.5)
            } else {
                0.0
            };
            let rad_x10 = (rad * 10.0).round() as i32;
            let size_changed = (slot.last_rect.right - slot.last_rect.left) != w
                || (slot.last_rect.bottom - slot.last_rect.top) != h;
            if size_changed || !slot.shown {
                let _ = slot.visual.SetSize(Vector2 { X: wf, Y: hf });
                let _ = slot.rounded_geo.SetSize(Vector2 { X: wf, Y: hf });
            }
            if rad_x10 != slot.last_rad_x10 || !slot.shown {
                let _ = slot
                    .rounded_geo
                    .SetCornerRadius(Vector2 { X: rad, Y: rad });
                slot.last_rad_x10 = rad_x10;
            }
            if !slot.shown || owner_changed || slot.last_rect != rc {
                let flags = if slot.shown && !owner_changed {
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING
                } else {
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOSENDCHANGING
                };
                let _ = SetWindowPos(slot.hwnd, Some(owner_hw), rc.left, rc.top, w, h, flags);
                slot.last_rect = rc;
                slot.shown = true;
            }
        }
        self.last_owner_raw = owner_fg_raw;
        true
    }

    unsafe fn ensure_behind(&mut self, owner_fg_raw: isize) {
        if owner_fg_raw == 0 {
            return;
        }
        let owner_hw = HWND(owner_fg_raw as *mut c_void);
        for slot in &self.slots {
            if slot.shown {
                let _ = SetWindowPos(
                    slot.hwnd,
                    Some(owner_hw),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
        self.last_owner_raw = owner_fg_raw;
    }

    unsafe fn hide_all(&mut self) {
        for slot in &mut self.slots {
            if slot.shown {
                let _ = ShowWindow(slot.hwnd, SW_HIDE);
                slot.shown = false;
            }
        }
    }

    unsafe fn destroy_all(&mut self) {
        self.hide_all();
        for slot in self.slots.drain(..) {
            let _ = DestroyWindow(slot.hwnd);
        }
    }
}

struct CompBackdropClient {
    tx: mpsc::Sender<CompCmd>,
    tid: u32,
    join: Option<JoinHandle<()>>,
}

impl CompBackdropClient {
    fn start(hinst: HINSTANCE) -> Option<Self> {
        let hinst_raw = hinst.0 as isize;
        let (tx, rx) = mpsc::channel::<CompCmd>();
        let (ready_tx, ready_rx) = mpsc::channel::<Option<u32>>();

        let join = thread::Builder::new()
            .name("AutumnMacGlassComp".to_string())
            .spawn(move || unsafe {
                let ro_ok = RoInitialize(RO_INIT_SINGLETHREADED).is_ok();
                let tid = GetCurrentThreadId();

                // Load CoreMessaging!CreateDispatcherQueueController on this dedicated worker thread
                // so WinRT Composition NEVER attaches hooks to the main Win32 Dock UI thread!
                let cm_mod = LoadLibraryW(w!("CoreMessaging.dll")).ok();
                let create_dq: Option<CreateDispatcherQueueControllerFn> = cm_mod
                    .and_then(|m| GetProcAddress(m, s!("CreateDispatcherQueueController")))
                    .map(|p| std::mem::transmute(p));

                let mut dq_raw: *mut c_void = std::ptr::null_mut();
                let dq_ok = if let Some(f) = create_dq {
                    let opts = DispatcherQueueOptions {
                        dw_size: size_of::<DispatcherQueueOptions>() as u32,
                        thread_type: 2,    // DQTYPE_THREAD_CURRENT
                        apartment_type: 2, // DQTAT_COM_STA
                    };
                    f(opts, &mut dq_raw).is_ok() && !dq_raw.is_null()
                } else {
                    false
                };
                // Keep COM ref alive for the lifetime of this worker thread
                let _dq_owner: Option<IUnknown> = if dq_ok {
                    Some(IUnknown::from_raw(dq_raw))
                } else {
                    None
                };

                let init_state = if dq_ok {
                    (|| -> Option<CompWorkerState> {
                        let compositor = Compositor::new().ok()?;
                        let desktop_interop: ICompositorDesktopInterop = compositor.cast().ok()?;
                        let host_backdrop = compositor.CreateHostBackdropBrush().ok()?;
                        // Smoke-test building a Liquid Glass effect brush right during init so
                        // unsupported OS builds fall back cleanly to SWCA on frame 0!
                        let init_brush =
                            build_liquid_glass_brush(&compositor, &host_backdrop, 140, 175).ok()?;
                        Some(CompWorkerState {
                            hinst: HINSTANCE(hinst_raw as *mut c_void),
                            compositor,
                            desktop_interop,
                            host_backdrop,
                            active_brush: Some(init_brush),
                            brush_key: (140, 175),
                            slots: Vec::new(),
                            last_owner_raw: 0,
                        })
                    })()
                } else {
                    None
                };

                let Some(mut state) = init_state else {
                    let _ = ready_tx.send(None);
                    if ro_ok {
                        RoUninitialize();
                    }
                    return;
                };

                // Ensure Win32 thread message queue exists BEFORE signaling readiness!
                let mut msg = MSG::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::PeekMessageW(
                    &mut msg,
                    None,
                    0,
                    0,
                    windows::Win32::UI::WindowsAndMessaging::PM_NOREMOVE,
                );
                let _ = ready_tx.send(Some(tid));

                let mut running = true;
                while running {
                    let gm = GetMessageW(&mut msg, None, 0, 0);
                    if gm.0 <= 0 {
                        break;
                    }
                    if msg.message == WM_APP_COMP_WAKE {
                        // Drain all queued commands, coalescing consecutive Sync commands so hover
                        // animations stay silky 120Hz with zero queue backlog!
                        let mut pending_sync: Option<(
                            isize,
                            Vec<AcrylicPillRect>,
                            u16,
                            u16,
                            Vec<Arc<(Mutex<Option<bool>>, Condvar)>>,
                        )> = None;
                        while let Ok(cmd) = rx.try_recv() {
                            match cmd {
                                CompCmd::Sync {
                                    owner_fg_raw,
                                    pills,
                                    blur_sigma_x10,
                                    sat_pct,
                                    ack,
                                } => {
                                    let mut acks = pending_sync
                                        .take()
                                        .map(|(_, _, _, _, a)| a)
                                        .unwrap_or_default();
                                    if let Some(a) = ack {
                                        acks.push(a);
                                    }
                                    pending_sync = Some((
                                        owner_fg_raw,
                                        pills,
                                        blur_sigma_x10,
                                        sat_pct,
                                        acks,
                                    ));
                                }
                                CompCmd::EnsureBehind { owner_fg_raw } => {
                                    if let Some((o, p, b, s, acks)) = pending_sync.take() {
                                        let ok = state.handle_sync(o, &p, b, s);
                                        for a in acks {
                                            if let Ok(mut done) = a.0.lock() {
                                                *done = Some(ok);
                                                a.1.notify_all();
                                            }
                                        }
                                    }
                                    state.ensure_behind(owner_fg_raw);
                                }
                                CompCmd::Hide => {
                                    if let Some((_, _, _, _, acks)) = pending_sync.take() {
                                        for a in acks {
                                            if let Ok(mut done) = a.0.lock() {
                                                *done = Some(false);
                                                a.1.notify_all();
                                            }
                                        }
                                    }
                                    state.hide_all();
                                }
                                CompCmd::Shutdown => {
                                    if let Some((_, _, _, _, acks)) = pending_sync.take() {
                                        for a in acks {
                                            if let Ok(mut done) = a.0.lock() {
                                                *done = Some(false);
                                                a.1.notify_all();
                                            }
                                        }
                                    }
                                    running = false;
                                    break;
                                }
                            }
                        }
                        if running {
                            if let Some((o, p, b, s, acks)) = pending_sync.take() {
                                let ok = state.handle_sync(o, &p, b, s);
                                for a in acks {
                                    if let Ok(mut done) = a.0.lock() {
                                        *done = Some(ok);
                                        a.1.notify_all();
                                    }
                                }
                            }
                        }
                    } else {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }

                state.destroy_all();
                drop(state);
                drop(_dq_owner);
                if ro_ok {
                    RoUninitialize();
                }
            })
            .ok()?;

        match ready_rx.recv_timeout(Duration::from_millis(1200)) {
            Ok(Some(tid)) => Some(Self {
                tx,
                tid,
                join: Some(join),
            }),
            _ => {
                // Never block the UI thread indefinitely if DispatcherQueue init stalled.
                let deadline = Instant::now() + Duration::from_millis(120);
                while !join.is_finished() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
                if join.is_finished() {
                    let _ = join.join();
                }
                None
            }
        }
    }

    fn wake(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.tid, WM_APP_COMP_WAKE, WPARAM(0), LPARAM(0));
        }
    }

    fn sync(
        &self,
        owner_fg_hwnd: HWND,
        pills: &[AcrylicPillRect],
        blur_sigma_x10: u16,
        sat_pct: u16,
        wait_frame_lock: bool,
    ) -> bool {
        let ack = if wait_frame_lock {
            Some(Arc::new((Mutex::new(None), Condvar::new())))
        } else {
            None
        };
        let ok = self
            .tx
            .send(CompCmd::Sync {
                owner_fg_raw: owner_fg_hwnd.0 as isize,
                pills: pills.to_vec(),
                blur_sigma_x10,
                sat_pct,
                ack: ack.clone(),
            })
            .is_ok();
        if !ok {
            return false;
        }
        self.wake();
        if let Some(a) = ack {
            if let Ok(guard) = a.0.lock() {
                if let Ok((res, _)) = a
                    .1
                    .wait_timeout_while(guard, Duration::from_millis(25), |done| done.is_none())
                {
                    if let Some(slot_ok) = *res {
                        return slot_ok;
                    }
                }
            }
        }
        true
    }

    fn ensure_behind(&self, owner_fg_hwnd: HWND) {
        if self
            .tx
            .send(CompCmd::EnsureBehind {
                owner_fg_raw: owner_fg_hwnd.0 as isize,
            })
            .is_ok()
        {
            self.wake();
        }
    }

    fn hide(&self) {
        if self.tx.send(CompCmd::Hide).is_ok() {
            self.wake();
        }
    }

    fn shutdown(&mut self) {
        let _ = self.tx.send(CompCmd::Shutdown);
        self.wake();
        if let Some(j) = self.join.take() {
            // Bounded wait prevents UI hangs (`APPLICATION_HANG_ENDTASK_HungThreadIsIdle`)
            // if DComp / DispatcherQueue teardown stalls during GPU reset or exit.
            let deadline = Instant::now() + Duration::from_millis(150);
            while !j.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(8));
            }
            if j.is_finished() {
                let _ = j.join();
            }
        }
    }
}

impl Drop for CompBackdropClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Screen-space rectangle for a live Windows 11 Hardware DWM / Composition pill/bar backdrop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AcrylicPillRect {
    pub screen_rect: RECT,
    pub rounded: bool,
    /// Exact corner radius in physical pixels (used by GPU `CompositionRoundedRectangleGeometry`
    /// for true macOS 20–26px continuous pill curves; `0.0` uses automatic pill/DWMWCP default).
    pub radius_px: f32,
}

impl AcrylicPillRect {
    #[inline]
    pub const fn new(screen_rect: RECT, rounded: bool) -> Self {
        Self {
            screen_rect,
            rounded,
            radius_px: 0.0,
        }
    }

    #[inline]
    pub const fn with_radius(screen_rect: RECT, rounded: bool, radius_px: f32) -> Self {
        Self {
            screen_rect,
            rounded,
            radius_px,
        }
    }
}

/// Shared function-pointer cache for `user32!SetWindowCompositionAttribute`.
/// Pure Win32 on the caller thread (zero WinRT dispatcher hooks on the main Dock thread!).
pub struct LiquidBackdropContext {
    swca_fn: Option<SetWindowCompositionAttributeFn>,
    resolved: bool,
}

impl Default for LiquidBackdropContext {
    fn default() -> Self {
        Self::new()
    }
}

impl LiquidBackdropContext {
    pub fn new() -> Self {
        Self {
            swca_fn: None,
            resolved: false,
        }
    }

    pub fn ensure_init(&mut self) -> bool {
        if !self.resolved {
            self.resolved = true;
            self.swca_fn = unsafe {
                GetModuleHandleW(w!("user32.dll"))
                    .ok()
                    .and_then(|m| GetProcAddress(m, s!("SetWindowCompositionAttribute")))
                    .map(|addr| std::mem::transmute::<_, SetWindowCompositionAttributeFn>(addr))
            };
        }
        self.swca_fn.is_some()
    }

    fn apply_backdrop(&self, hwnd: HWND, abgr: u32, style: BackdropBlurStyle) {
        let Some(swca) = self.swca_fn else {
            return;
        };
        // CRITICAL Windows 11 DWM behavior: `ACCENT_ENABLE_ACRYLICBLURBEHIND` applies Fluent's
        // ~82% luminosity sheet colored by the RGB channels of `gradient_color` EVEN WHEN alpha==1!
        // Passing bright white RGB (e.g. 208,218,232) washes dark wallpapers into chalky white!
        // In `ClearBlur` / fallback `LiquidGlass`, force neutral dark `0x01_14181E` so Win11 never
        // injects a milky white luminosity sheet behind our Direct2D glass optics.
        let safe_abgr = match style {
            BackdropBlurStyle::ClearBlur | BackdropBlurStyle::LiquidGlass { .. } => {
                pack_abgr(20, 24, 30, 1)
            }
            BackdropBlurStyle::FrostedAcrylic => {
                let a = ((abgr >> 24) & 0xFF).clamp(1, 224);
                (a << 24) | (abgr & 0x00FF_FFFF)
            }
        };
        let mut p = AccentPolicy {
            accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
            accent_flags: 2,
            gradient_color: safe_abgr,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: (&mut p as *mut AccentPolicy) as *mut c_void,
            cb_data: size_of::<AccentPolicy>(),
        };
        unsafe {
            let _ = swca(hwnd, &mut data);
        }
    }
}

/// Pool of 1..4 native Windows 11 hardware-blur windows positioned directly behind a foreground
/// Direct2D glass dock, top bar, or popover window.
///
/// Automatically uses our dedicated-thread GPU `Windows.UI.Composition` `HostBackdropBrush ->
/// GaussianBlur -> Saturation` engine with exact floating-point `CompositionRoundedRectangleGeometry`
/// clipping for `BackdropBlurStyle::LiquidGlass` (zero Win11 Acrylic white luminosity washout!),
/// and falls back seamlessly to `SetWindowCompositionAttribute` for `FrostedAcrylic` / older OSes.
pub struct LiquidBackdropWindow {
    hwnds: Vec<HWND>,
    comp: Option<CompBackdropClient>,
    comp_attempted: bool,
    using_comp: bool,
    visible_count: usize,
    last_pills: Vec<AcrylicPillRect>,
    last_abgr: u32,
    last_style: BackdropBlurStyle,
    last_owner: HWND,
    live_active: bool,
    last_resize_at: Option<Instant>,
}

impl Default for LiquidBackdropWindow {
    fn default() -> Self {
        Self::new()
    }
}

/// Returns `true` only when the backdrop pill geometry is byte-for-byte identical to the
/// previous committed frame. Every 1px+ hover/magnification change updates immediately so the
/// hardware blur sides track the Direct2D glass shelf smoothly at full dock FPS (60/90/120 FPS).
pub(crate) fn should_defer_acrylic_motion_resize(
    _motion_active: bool,
    prev: &[AcrylicPillRect],
    next: &[AcrylicPillRect],
    _elapsed_since_resize: Option<Duration>,
) -> bool {
    prev.len() == next.len() && !prev.is_empty() && prev == next
}

impl LiquidBackdropWindow {
    pub fn new() -> Self {
        Self {
            hwnds: Vec::new(),
            comp: None,
            comp_attempted: false,
            using_comp: false,
            visible_count: 0,
            last_pills: Vec::new(),
            last_abgr: 0,
            last_style: BackdropBlurStyle::FrostedAcrylic,
            last_owner: HWND::default(),
            live_active: false,
            last_resize_at: None,
        }
    }

    #[allow(dead_code)]
    pub fn is_live_active(&self) -> bool {
        self.live_active && self.visible_count > 0
    }

    /// True when our real-time GPU `Windows.UI.Composition` Liquid Glass engine is actively
    /// compositing behind the window (zero Win11 Acrylic milky washout, exact corner radius).
    #[allow(dead_code)]
    pub fn is_gpu_liquid_glass_active(&self) -> bool {
        self.live_active && self.visible_count > 0 && self.using_comp
    }

    /// Returns `true` when any active backdrop pill is contracting or shifting inward compared
    /// to the last committed screen rectangles, so callers can shrink the blur window BEFORE
    /// `UpdateLayeredWindow` shrinks the foreground glass rim (eliminating frosted edge overhang).
    pub fn pills_contracting(&self, pills: &[AcrylicPillRect]) -> bool {
        let count = pills.len().min(MAX_ACRYLIC_PILLS);
        if !self.live_active || self.visible_count != count || self.last_pills.len() != count {
            return false;
        }
        self.last_pills.iter().zip(&pills[..count]).any(|(prev, next)| {
            next.screen_rect.left > prev.screen_rect.left
                || next.screen_rect.right < prev.screen_rect.right
                || next.screen_rect.top > prev.screen_rect.top
                || next.screen_rect.bottom < prev.screen_rect.bottom
        })
    }

    fn create_pill_hwnd(hinst: HINSTANCE) -> HWND {
        register_liquid_backdrop_class(hinst);
        unsafe {
            let hw = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                ACRYLIC_BACKDROP_CLASS,
                w!("AutumnDeck Glass Blur"),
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
            if !hw.0.is_null() {
                let margins = MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                };
                let _ = DwmExtendFrameIntoClientArea(hw, &margins);
                let _ = DwmSetWindowAttribute(
                    hw,
                    DWMWA_BORDER_COLOR,
                    (&DWMWA_COLOR_NONE_U32 as *const u32) as *const c_void,
                    4,
                );
            }
            hw
        }
    }

    fn hide_swca_hwnds(&self) {
        for &hw in &self.hwnds {
            if !hw.0.is_null() {
                unsafe {
                    let _ = ShowWindow(hw, SW_HIDE);
                }
            }
        }
    }

    /// Synchronizes 1..4 real-time Windows 11 hardware blur windows directly behind `owner_fg_hwnd`.
    #[allow(clippy::too_many_arguments)]
    pub fn sync_pills(
        &mut self,
        hinst: HINSTANCE,
        ctx: &mut LiquidBackdropContext,
        owner_fg_hwnd: HWND,
        pills: &[AcrylicPillRect],
        abgr_tint: u32,
        want_visible: bool,
    ) -> bool {
        self.sync_pills_ex(hinst, ctx, owner_fg_hwnd, pills, abgr_tint, want_visible, false)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync_pills_ex(
        &mut self,
        hinst: HINSTANCE,
        ctx: &mut LiquidBackdropContext,
        owner_fg_hwnd: HWND,
        pills: &[AcrylicPillRect],
        abgr_tint: u32,
        want_visible: bool,
        motion_active: bool,
    ) -> bool {
        self.sync_pills_styled(
            hinst,
            ctx,
            owner_fg_hwnd,
            pills,
            abgr_tint,
            BackdropBlurStyle::FrostedAcrylic,
            want_visible,
            motion_active,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync_pills_styled(
        &mut self,
        hinst: HINSTANCE,
        ctx: &mut LiquidBackdropContext,
        owner_fg_hwnd: HWND,
        pills: &[AcrylicPillRect],
        abgr_tint: u32,
        blur_style: BackdropBlurStyle,
        want_visible: bool,
        motion_active: bool,
    ) -> bool {
        let count = pills.len().min(MAX_ACRYLIC_PILLS);
        if !want_visible || count == 0 || owner_fg_hwnd.0.is_null() {
            self.hide();
            return false;
        }
        let slice = &pills[..count];

        // 1. Real-time GPU Windows.UI.Composition Liquid Glass path (`HostBackdropBrush ->
        //    GaussianBlur -> Saturation` + exact floating-point `CompositionRoundedRectangleGeometry`)
        if let BackdropBlurStyle::LiquidGlass {
            blur_sigma_x10,
            sat_pct,
        } = blur_style
        {
            if !self.comp_attempted {
                self.comp_attempted = true;
                self.comp = CompBackdropClient::start(hinst);
            }
            if let Some(ref comp) = self.comp {
                if !self.using_comp {
                    self.hide_swca_hwnds();
                }
                let unchanged = self.live_active
                    && self.using_comp
                    && self.visible_count == count
                    && self.last_owner == owner_fg_hwnd
                    && self.last_style == blur_style
                    && self.last_pills.as_slice() == slice;
                if !unchanged {
                    // Frame-lock when showing/contracting or changing layout so glass rim & GPU
                    // blur never separate across VSync frames.
                    let wait_lock = !self.using_comp || !self.live_active || !motion_active || self.pills_contracting(slice);
                    if !comp.sync(owner_fg_hwnd, slice, blur_sigma_x10, sat_pct, wait_lock) {
                        // Worker exited unexpectedly; drop cleanly and fall through to SWCA
                        self.comp = None;
                        self.using_comp = false;
                    } else {
                        self.last_pills.clear();
                        self.last_pills.extend_from_slice(slice);
                        self.visible_count = count;
                        self.last_abgr = abgr_tint;
                        self.last_style = blur_style;
                        self.last_owner = owner_fg_hwnd;
                        self.using_comp = true;
                        self.live_active = true;
                        self.last_resize_at = Some(Instant::now());
                        return true;
                    }
                } else {
                    return true;
                }
            }
        }

        // 2. Classic Win32 SetWindowCompositionAttribute path (or graceful OS fallback)
        if self.using_comp {
            if let Some(ref comp) = self.comp {
                comp.hide();
            }
            self.using_comp = false;
            self.live_active = false;
        }
        if !ctx.ensure_init() {
            self.hide();
            return false;
        }
        let prev_pool = self.hwnds.len();
        while self.hwnds.len() < count {
            let hw = Self::create_pill_hwnd(hinst);
            if hw.0.is_null() {
                break;
            }
            self.hwnds.push(hw);
        }
        let active = count.min(self.hwnds.len());
        if active == 0 {
            self.hide();
            return false;
        }

        // Hide any surplus pooled HWNDs
        for &hw in &self.hwnds[active..] {
            if !hw.0.is_null() {
                unsafe {
                    let _ = ShowWindow(hw, SW_HIDE);
                }
            }
        }

        let slice = &pills[..active];
        let grew = self.hwnds.len() > prev_pool;
        let need_accent =
            grew || self.last_abgr != abgr_tint || self.last_style != blur_style || !self.live_active;
        let structural_change =
            grew || self.visible_count != active || self.last_owner != owner_fg_hwnd || !self.live_active;
        let defer_resize = !structural_change
            && should_defer_acrylic_motion_resize(
                motion_active,
                self.last_pills.as_slice(),
                slice,
                self.last_resize_at.map(|t| t.elapsed()),
            );
        let need_layout = structural_change || (!defer_resize && self.last_pills.as_slice() != slice);

        let mut move_ops: [(HWND, RECT, bool); MAX_ACRYLIC_PILLS] =
            [(HWND::default(), RECT::default(), false); MAX_ACRYLIC_PILLS];
        let mut move_count = 0usize;

        for (i, pill) in slice.iter().enumerate() {
            let hw = self.hwnds[i];
            let prev_pill = self.last_pills.get(i).copied();
            if grew || prev_pill.map(|p| p.rounded) != Some(pill.rounded) || !self.live_active {
                let pref = if pill.rounded {
                    DWMWCP_ROUND
                } else {
                    DWMWCP_DONOTROUND
                };
                unsafe {
                    let _ = DwmSetWindowAttribute(
                        hw,
                        DWMWA_WINDOW_CORNER_PREFERENCE,
                        (&pref as *const _) as *const c_void,
                        size_of::<u32>() as u32,
                    );
                }
            }
            if need_accent {
                ctx.apply_backdrop(hw, abgr_tint, blur_style);
            }
            if need_layout && (structural_change || prev_pill != Some(*pill)) {
                let was_shown = i < self.visible_count && self.last_owner == owner_fg_hwnd;
                move_ops[move_count] = (hw, pill.screen_rect, was_shown);
                move_count += 1;
            }
        }

        if move_count == 1 {
            let (hw, rc, was_shown) = move_ops[0];
            let w = (rc.right - rc.left).max(4);
            let h = (rc.bottom - rc.top).max(4);
            let flags = if was_shown {
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING | SWP_NOREDRAW
            } else {
                SWP_NOACTIVATE | SWP_SHOWWINDOW
            };
            unsafe {
                let _ = SetWindowPos(hw, Some(owner_fg_hwnd), rc.left, rc.top, w, h, flags);
            }
        } else if move_count > 1 {
            unsafe {
                let mut committed = false;
                if let Ok(mut hdwp) = BeginDeferWindowPos(move_count as i32) {
                    let mut ok = !hdwp.is_invalid();
                    for &(hw, rc, was_shown) in &move_ops[..move_count] {
                        if !ok {
                            break;
                        }
                        let w = (rc.right - rc.left).max(4);
                        let h = (rc.bottom - rc.top).max(4);
                        let flags = if was_shown {
                            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING | SWP_NOREDRAW
                        } else {
                            SWP_NOACTIVATE | SWP_SHOWWINDOW
                        };
                        match DeferWindowPos(
                            hdwp,
                            hw,
                            Some(owner_fg_hwnd),
                            rc.left,
                            rc.top,
                            w,
                            h,
                            flags,
                        ) {
                            Ok(next) if !next.is_invalid() => hdwp = next,
                            _ => {
                                ok = false;
                                break;
                            }
                        }
                    }
                    if ok && EndDeferWindowPos(hdwp).is_ok() {
                        committed = true;
                    }
                }
                if !committed {
                    for &(hw, rc, was_shown) in &move_ops[..move_count] {
                        let w = (rc.right - rc.left).max(4);
                        let h = (rc.bottom - rc.top).max(4);
                        let flags = if was_shown {
                            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING | SWP_NOREDRAW
                        } else {
                            SWP_NOACTIVATE | SWP_SHOWWINDOW
                        };
                        let _ = SetWindowPos(hw, Some(owner_fg_hwnd), rc.left, rc.top, w, h, flags);
                    }
                }
            }
        }

        self.visible_count = active;
        if need_layout {
            self.last_pills.clear();
            self.last_pills.extend_from_slice(slice);
            self.last_resize_at = Some(Instant::now());
        }
        self.last_abgr = abgr_tint;
        self.last_style = blur_style;
        self.last_owner = owner_fg_hwnd;
        self.live_active = true;
        true
    }

    /// Ensures the blur windows sit strictly beneath `owner_fg_hwnd`.
    pub fn ensure_behind(&mut self, owner_fg_hwnd: HWND) {
        if self.visible_count == 0 || owner_fg_hwnd.0.is_null() {
            return;
        }
        if self.using_comp {
            if let Some(ref comp) = self.comp {
                comp.ensure_behind(owner_fg_hwnd);
            }
            self.last_owner = owner_fg_hwnd;
            return;
        }
        for &hw in &self.hwnds[..self.visible_count] {
            if !hw.0.is_null() {
                unsafe {
                    let _ = SetWindowPos(
                        hw,
                        Some(owner_fg_hwnd),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                }
            }
        }
        self.last_owner = owner_fg_hwnd;
    }

    pub fn hide(&mut self) {
        if self.using_comp {
            if let Some(ref comp) = self.comp {
                comp.hide();
            }
        }
        if self.visible_count > 0 {
            self.hide_swca_hwnds();
        }
        self.visible_count = 0;
        self.live_active = false;
    }

    pub fn destroy(&mut self) {
        self.hide();
        if let Some(mut comp) = self.comp.take() {
            comp.shutdown();
        }
        self.comp_attempted = false;
        self.using_comp = false;
        for hw in self.hwnds.drain(..) {
            if !hw.0.is_null() {
                unsafe {
                    let _ = DestroyWindow(hw);
                }
            }
        }
        self.last_pills.clear();
        self.last_abgr = 0;
        self.last_owner = HWND::default();
    }
}

impl Drop for LiquidBackdropWindow {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// Packs `(r, g, b, alpha)` into Windows `SetWindowCompositionAttribute` `AABBGGRR` byte order.
#[inline]
pub const fn pack_abgr(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((a as u32) << 24) | ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;

    #[test]
    fn dwm_acrylic_backdrop_is_click_through_and_initializes_cleanly() {
        let hinst = unsafe {
            GetModuleHandleW(None)
                .map(|m| HINSTANCE(m.0))
                .unwrap_or_default()
        };
        let mut ctx = LiquidBackdropContext::new();
        assert!(
            ctx.ensure_init(),
            "user32!SetWindowCompositionAttribute must resolve on Windows 11"
        );
        let ht = unsafe {
            acrylic_backdrop_wnd_proc(HWND::default(), WM_NCHITTEST, WPARAM(0), LPARAM(0))
        };
        assert_eq!(ht, LRESULT(-1), "Acrylic backdrop window MUST always return HTTRANSPARENT");

        let mut win = LiquidBackdropWindow::new();
        let owner = LiquidBackdropWindow::create_pill_hwnd(hinst);
        assert!(!owner.0.is_null());
        let pills = [AcrylicPillRect::new(
            RECT {
                left: -4000,
                top: -4000,
                right: -3600,
                bottom: -3960,
            },
            true,
        )];
        let ok = win.sync_pills(hinst, &mut ctx, owner, &pills, pack_abgr(240, 246, 255, 28), true);
        assert!(ok);
        assert!(win.is_live_active());
        let ok_clear = win.sync_pills_styled(
            hinst,
            &mut ctx,
            owner,
            &pills,
            pack_abgr(228, 234, 244, 16),
            BackdropBlurStyle::ClearBlur,
            true,
            false,
        );
        assert!(ok_clear);
        assert_eq!(win.last_style, BackdropBlurStyle::ClearBlur);
        win.destroy();
        unsafe {
            let _ = DestroyWindow(owner);
        }
        assert!(!win.is_live_active());
    }

    #[test]
    fn gpu_composition_liquid_glass_initializes_clips_and_resizes_cleanly() {
        let hinst = unsafe {
            GetModuleHandleW(None)
                .map(|m| HINSTANCE(m.0))
                .unwrap_or_default()
        };
        let mut ctx = LiquidBackdropContext::new();
        let owner = LiquidBackdropWindow::create_pill_hwnd(hinst);
        assert!(!owner.0.is_null());

        let mut win = LiquidBackdropWindow::new();
        let pills = [AcrylicPillRect::with_radius(
            RECT {
                left: -3800,
                top: -3900,
                right: -3160,
                bottom: -3836,
            },
            true,
            24.0,
        )];
        let style = BackdropBlurStyle::LiquidGlass {
            blur_sigma_x10: 120,
            sat_pct: 185,
        };
        let ok = win.sync_pills_styled(
            hinst,
            &mut ctx,
            owner,
            &pills,
            pack_abgr(20, 24, 30, 1),
            style,
            true,
            false,
        );
        assert!(ok, "LiquidGlass backdrop sync must succeed");
        assert!(win.is_live_active());
        assert!(
            win.is_gpu_liquid_glass_active(),
            "Windows 11 GPU Windows.UI.Composition HostBackdropBrush + GaussianBlur + Saturation must activate cleanly!"
        );

        // Explicitly verify BOTH D2D1GaussianBlur AND chained D2D1GaussianBlur -> D2D1Saturation
        // compile cleanly through Windows.UI.Composition CreateEffectFactory with zero silent fallback!
        unsafe {
            let ro_ok = RoInitialize(RO_INIT_SINGLETHREADED).is_ok();
            let cm_mod = LoadLibraryW(w!("CoreMessaging.dll")).ok();
            let create_dq: Option<CreateDispatcherQueueControllerFn> = cm_mod
                .and_then(|m| GetProcAddress(m, s!("CreateDispatcherQueueController")))
                .map(|p| std::mem::transmute(p));
            let mut dq_raw: *mut c_void = std::ptr::null_mut();
            let _dq_owner: Option<IUnknown> = create_dq.and_then(|f| {
                let opts = DispatcherQueueOptions {
                    dw_size: size_of::<DispatcherQueueOptions>() as u32,
                    thread_type: 2,
                    apartment_type: 2,
                };
                if f(opts, &mut dq_raw).is_ok() && !dq_raw.is_null() {
                    Some(IUnknown::from_raw(dq_raw))
                } else {
                    None
                }
            });
            if let Ok(comp) = Compositor::new() {
                let hb = comp.CreateHostBackdropBrush().expect("CreateHostBackdropBrush");
                let src_p = CompositionEffectSourceParameter::Create(h!("Backdrop")).unwrap();
                let src_i: IGraphicsEffectSource = src_p.cast().unwrap();
                let blur_e: IGraphicsEffect = D2dGaussianBlurEffect {
                    name: Mutex::new(HSTRING::from("GaussianBlur")),
                    blur_sigma: 10.0,
                    source: src_i,
                }
                .into();
                let blur_fac = comp.CreateEffectFactory(&blur_e).expect("GaussianBlur CreateEffectFactory");
                let blur_br = blur_fac.CreateBrush().expect("GaussianBlur CreateBrush");
                blur_br.SetSourceParameter(h!("Backdrop"), &hb).expect("GaussianBlur SetSourceParameter");

                let blur_as_src: IGraphicsEffectSource = blur_e.cast().unwrap();
                let sat_e: IGraphicsEffect = D2dSaturationEffect {
                    name: Mutex::new(HSTRING::from("Saturation")),
                    saturation: 1.75,
                    source: blur_as_src,
                }
                .into();
                let sat_fac = comp.CreateEffectFactory(&sat_e).expect("Saturation CreateEffectFactory");
                let sat_br = sat_fac.CreateBrush().expect("Saturation CreateBrush");
                sat_br.SetSourceParameter(h!("Backdrop"), &hb).expect("Saturation SetSourceParameter");
            }
            if ro_ok {
                RoUninitialize();
            }
        }

        // Switch blur/vibrancy parameters live (Tahoe Clear -> Sequoia Light -> VisionOS)
        for (sigma, sat, rad) in [(200u16, 172u16, 22.0f32), (220, 160, 26.0), (140, 175, 24.0)] {
            let p2 = [AcrylicPillRect::with_radius(
                RECT {
                    left: -3810,
                    top: -3900,
                    right: -3150,
                    bottom: -3836,
                },
                true,
                rad,
            )];
            assert!(win.sync_pills_styled(
                hinst,
                &mut ctx,
                owner,
                &p2,
                pack_abgr(20, 24, 30, 1),
                BackdropBlurStyle::LiquidGlass {
                    blur_sigma_x10: sigma,
                    sat_pct: sat,
                },
                true,
                true,
            ));
        }

        // Smooth transition back to SWCA FrostedAcrylic and clean destroy
        assert!(win.sync_pills_styled(
            hinst,
            &mut ctx,
            owner,
            &pills,
            pack_abgr(24, 28, 36, 48),
            BackdropBlurStyle::FrostedAcrylic,
            true,
            false,
        ));
        assert!(!win.is_gpu_liquid_glass_active());
        win.destroy();
        unsafe {
            let _ = DestroyWindow(owner);
        }
        assert!(!win.is_live_active());
    }

    #[test]
    fn acrylic_motion_resize_tracks_every_1px_frame_and_detects_contraction() {
        let p0 = [AcrylicPillRect::new(
            RECT { left: 100, top: 900, right: 700, bottom: 964 },
            true,
        )];
        let p_small = [AcrylicPillRect::new(
            RECT { left: 99, top: 900, right: 701, bottom: 964 },
            true,
        )];
        let p_big = [AcrylicPillRect::new(
            RECT { left: 80, top: 900, right: 720, bottom: 964 },
            true,
        )];

        assert!(should_defer_acrylic_motion_resize(
            true,
            &p0,
            &p0,
            Some(Duration::from_millis(16)),
        ));
        assert!(!should_defer_acrylic_motion_resize(
            true,
            &p0,
            &p_small,
            Some(Duration::from_millis(8)),
        ));
        assert!(!should_defer_acrylic_motion_resize(
            true,
            &p0,
            &p_big,
            Some(Duration::from_millis(16)),
        ));
        assert!(!should_defer_acrylic_motion_resize(
            false,
            &p0,
            &p_small,
            Some(Duration::from_millis(5)),
        ));

        let hinst = unsafe {
            GetModuleHandleW(None)
                .map(|m| HINSTANCE(m.0))
                .unwrap_or_default()
        };
        let mut ctx = LiquidBackdropContext::new();
        let owner = LiquidBackdropWindow::create_pill_hwnd(hinst);
        let mut win = LiquidBackdropWindow::new();
        let start_pill = [AcrylicPillRect::new(
            RECT { left: -3800, top: -3900, right: -3200, bottom: -3840 },
            true,
        )];
        assert!(win.sync_pills_styled(
            hinst,
            &mut ctx,
            owner,
            &start_pill,
            pack_abgr(240, 246, 255, 28),
            BackdropBlurStyle::FrostedAcrylic,
            true,
            true,
        ));
        let expanded = [AcrylicPillRect::new(
            RECT { left: -3810, top: -3900, right: -3190, bottom: -3840 },
            true,
        )];
        assert!(!win.pills_contracting(&expanded));
        assert!(win.sync_pills_styled(
            hinst,
            &mut ctx,
            owner,
            &expanded,
            pack_abgr(240, 246, 255, 28),
            BackdropBlurStyle::FrostedAcrylic,
            true,
            true,
        ));
        let contracted = [AcrylicPillRect::new(
            RECT { left: -3808, top: -3900, right: -3192, bottom: -3840 },
            true,
        )];
        assert!(win.pills_contracting(&contracted));

        let t_bench = Instant::now();
        for step in 0..60i32 {
            let delta = if step < 30 { step } else { 60 - step };
            let cur = [AcrylicPillRect::new(
                RECT {
                    left: -3800 - delta,
                    top: -3900,
                    right: -3200 + delta,
                    bottom: -3840,
                },
                true,
            )];
            assert!(win.sync_pills_styled(
                hinst,
                &mut ctx,
                owner,
                &cur,
                pack_abgr(240, 246, 255, 28),
                BackdropBlurStyle::FrostedAcrylic,
                true,
                true,
            ));
        }
        let elapsed_ms = t_bench.elapsed().as_secs_f64() * 1000.0;
        assert!(
            elapsed_ms < 500.0,
            "60 synchronous Acrylic resizes should complete rapidly without stalling UI (took {:.2} ms)",
            elapsed_ms
        );

        win.destroy();
        unsafe {
            let _ = DestroyWindow(owner);
        }
    }
}
